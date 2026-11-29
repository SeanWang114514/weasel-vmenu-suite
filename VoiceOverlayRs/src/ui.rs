// ui.rs —— 分层窗口胶囊（独立线程 + 60ms 渲染节拍）
// 规格见 docs/spec-ui.md 第 1/2/3/6 节；公共签名见 docs/api-contract.md。
#![allow(non_snake_case)]

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{
    GetDpiForSystem, SetProcessDpiAwareness, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, PROCESS_PER_MONITOR_DPI_AWARE,
};
use windows::Win32::UI::WindowsAndMessaging::*;

// ---------------- 公共类型（契约，勿改） ----------------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vis {
    Rec,
    Proc,
    Check,
    Bang,
    Copy,
}

pub struct UiOpts {
    pub force_canvas: bool,
    pub debug_opaque: bool,
    pub on_click: mpsc::Sender<()>,
    pub ready: mpsc::Sender<()>,
}

pub enum Cmd {
    Show { text: Option<String> },
    Hide,
    SetVis(Vis),
    SetLevel(f32),
    SetText(Option<String>),
    Toast { text: String, ms: u64 },
    Quit,
}

pub struct Ui {
    queue: Arc<Mutex<VecDeque<Cmd>>>,
    tid: Arc<AtomicU32>,
    vis: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

// ---------------- 几何 / 配色 常量（逻辑 px） ----------------
const DW: f32 = 100.0;
const DH: f32 = 46.0;
const DPAD: f32 = 12.0;
const DCX: f32 = 24.0;
const DCY: f32 = 23.0;
const DBADGE_R: f32 = 12.0;
const DBAR_X0: f32 = 46.0;
const DBAR_PITCH: f32 = 8.0;
const DBAR_W: f32 = 4.0;
const DNBAR: usize = 6;
const SS: u32 = 4;
const CAP_DY: f32 = 2.5;
const CAP_BLUR: f32 = 4.0;
const TEXT_PAD_R: f32 = 8.0;
const TEXT_MAX_W: f32 = 560.0;
const WIN_H_LOGIC: f32 = DH + 2.0 * DPAD; // 70

type Rgb = (u8, u8, u8);
const ACCENT: Rgb = (0, 122, 255);
const GREEN: Rgb = (52, 199, 89);
const WARN: Rgb = (255, 149, 0);
const BAR: Rgb = (10, 132, 255);
const BAR_IN: Rgb = (90, 200, 250);
const INK: Rgb = (28, 28, 30);
const WHITE: Rgb = (255, 255, 255);
const GRAD_BOT: Rgb = (242, 243, 247);
const SHADOW: Rgb = (15, 20, 40);
const MAGENTA: Rgb = (255, 0, 255);
const BLACK: Rgb = (0, 0, 0);

const WM_APP_WAKE: u32 = 0x8001; // WM_APP + 1
const TIMER_ID: usize = 1;
const DONE_TOAST_TEXT: &str = "已复制";

static CLASS_SEQ: AtomicUsize = AtomicUsize::new(0);

// ---------------- 小工具 ----------------
fn lerp3(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8 };
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

fn rr_inside(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let rmax = ((x1 - x0) * 0.5).min((y1 - y0) * 0.5).max(0.0);
    let r = r.min(rmax);
    let ix = x.clamp(x0 + r, x1 - r);
    let iy = y.clamp(y0 + r, y1 - r);
    let dx = x - ix;
    let dy = y - iy;
    dx * dx + dy * dy <= r * r
}

fn dist_pt_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let c1 = vx * wx + vy * wy;
    if c1 <= 0.0 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let c2 = vx * vx + vy * vy;
    if c2 <= c1 {
        return ((px - bx).powi(2) + (py - by).powi(2)).sqrt();
    }
    let t = c1 / c2;
    let dx = px - (ax + t * vx);
    let dy = py - (ay + t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn circle_inside(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> bool {
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
}

// ---------------- 画布（BGRA 预乘） ----------------
struct Canvas {
    w: i32,
    h: i32,
    k: f32,
    s: f32, // 超采样尺度 = k*SS，用于 snap 线宽
    buf: Vec<u8>,
}

impl Canvas {
    fn new(w: i32, h: i32, k: f32) -> Canvas {
        Canvas { w, h, k, s: k * SS as f32, buf: vec![0u8; (w.max(1) * h.max(1) * 4) as usize] }
    }
    fn from_buf(w: i32, h: i32, k: f32, buf: Vec<u8>) -> Canvas {
        Canvas { w, h, k, s: k * SS as f32, buf }
    }
    fn blend(&mut self, i: usize, c: Rgb, a: f32) {
        let sa = a.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        let da = self.buf[i + 3] as f32 / 255.0;
        let oa = sa + da * (1.0 - sa);
        let f = |d: u8, s: u8| -> u8 {
            let v = s as f32 * sa + d as f32 * (1.0 - sa);
            v.round().clamp(0.0, 255.0) as u8
        };
        let b = self.buf[i];
        let g = self.buf[i + 1];
        let r = self.buf[i + 2];
        self.buf[i] = f(b, c.2);
        self.buf[i + 1] = f(g, c.1);
        self.buf[i + 2] = f(r, c.0);
        self.buf[i + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    fn snap(&self, wlog: f32) -> f32 {
        let v = (wlog * self.s).round().max(1.0);
        v / self.s
    }
}

// 4x4 子采样覆盖率填充（inside 用逻辑坐标）
fn fill_bb<F: Fn(f32, f32) -> bool>(cv: &mut Canvas, bx0: f32, by0: f32, bx1: f32, by1: f32, inside: F, c: Rgb, a: f32) {
    let k = cv.k;
    let w = cv.w;
    let h = cv.h;
    let px0 = ((bx0 * k).floor() as i32).max(0);
    let py0 = ((by0 * k).floor() as i32).max(0);
    let px1 = ((bx1 * k).ceil() as i32).min(w);
    let py1 = ((by1 * k).ceil() as i32).min(h);
    for py in py0..py1 {
        for px in px0..px1 {
            let mut hit = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = (px as f32 + (sx as f32 + 0.5) * 0.25) / k;
                    let fy = (py as f32 + (sy as f32 + 0.5) * 0.25) / k;
                    if inside(fx, fy) {
                        hit += 1;
                    }
                }
            }
            if hit > 0 {
                let cov = hit as f32 / 16.0;
                cv.blend(((py * w + px) * 4) as usize, c, a * cov);
            }
        }
    }
}

fn fill_seg(cv: &mut Canvas, ax: f32, ay: f32, bx: f32, by: f32, w: f32, c: Rgb) {
    let half = w * 0.5;
    let (bx0, by0) = (ax.min(bx) - w, ay.min(by) - w);
    let (bx1, by1) = (ax.max(bx) + w, ay.max(by) + w);
    fill_bb(cv, bx0, by0, bx1, by1, |x, y| dist_pt_seg(x, y, ax, ay, bx, by) <= half, c, 1.0);
}

// 竖直渐变胶囊体（整窗高 lerp(#FFF→#F2F3F7)）
fn draw_body(cv: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) {
    let k = cv.k;
    let w = cv.w;
    let h = cv.h;
    let px0 = ((x0 * k).floor() as i32).max(0);
    let py0 = ((y0 * k).floor() as i32).max(0);
    let px1 = ((x1 * k).ceil() as i32).min(w);
    let py1 = ((y1 * k).ceil() as i32).min(h);
    for py in py0..py1 {
        for px in px0..px1 {
            let mut hit = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = (px as f32 + (sx as f32 + 0.5) * 0.25) / k;
                    let fy = (py as f32 + (sy as f32 + 0.5) * 0.25) / k;
                    if rr_inside(fx, fy, x0, y0, x1, y1, r) {
                        hit += 1;
                    }
                }
            }
            if hit > 0 {
                let cov = hit as f32 / 16.0;
                let ylog = (py as f32 + 0.5) / k;
                let t = (ylog / WIN_H_LOGIC).clamp(0.0, 1.0);
                let col = lerp3(WHITE, GRAD_BOT, t);
                cv.blend(((py * w + px) * 4) as usize, col, cov);
            }
        }
    }
}

fn box_blur(src: &[f32], w: i32, h: i32, r: i32) -> Vec<f32> {
    let n = (w * h) as usize;
    let mut tmp = vec![0f32; n];
    let mut out = vec![0f32; n];
    let win = (2 * r + 1) as f32;
    // 水平
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0f32;
            for d in -r..=r {
                let xx = (x + d).clamp(0, w - 1);
                s += src[(y * w + xx) as usize];
            }
            tmp[(y * w + x) as usize] = s / win;
        }
    }
    // 垂直
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0f32;
            for d in -r..=r {
                let yy = (y + d).clamp(0, h - 1);
                s += tmp[(yy * w + x) as usize];
            }
            out[(y * w + x) as usize] = s / win;
        }
    }
    out
}

fn draw_shadow(cv: &mut Canvas, dw: f32) {
    let k = cv.k;
    let w = cv.w;
    let h = cv.h;
    let n = (w * h) as usize;
    let x0 = DPAD + 2.0;
    let y0 = DPAD + 2.0 + CAP_DY;
    let x1 = DPAD + dw - 2.0;
    let y1 = DPAD + DH - 2.0 + CAP_DY;
    let r = (DH - 4.0) * 0.5;
    let mut sa = vec![0f32; n];
    for py in 0..h {
        for px in 0..w {
            let mut hit = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = (px as f32 + (sx as f32 + 0.5) * 0.25) / k;
                    let fy = (py as f32 + (sy as f32 + 0.5) * 0.25) / k;
                    if rr_inside(fx, fy, x0, y0, x1, y1, r) {
                        hit += 1;
                    }
                }
            }
            if hit > 0 {
                sa[(py * w + px) as usize] = (hit as f32 / 16.0) * (78.0 / 255.0);
            }
        }
    }
    let rad = ((CAP_BLUR * k).round() as i32).max(1);
    let mut b = sa;
    for _ in 0..3 {
        b = box_blur(&b, w, h, rad);
    }
    for i in 0..n {
        let a = b[i];
        if a > 0.0001 {
            cv.blend(i * 4, SHADOW, a);
        }
    }
}

fn draw_bars(cv: &mut Canvas, bars: Option<&[f32; DNBAR]>) {
    // 从未进入过 REC/PROC 时无声波条（与参考实现 _bars 初始为空等价）
    let Some(bars) = bars else { return };
    let mid = DPAD + DCY;
    for j in 0..DNBAR {
        let h = bars[j].max(DBAR_W);
        let x0 = DPAD + DBAR_X0 + j as f32 * DBAR_PITCH;
        let col = lerp3(BAR, BAR_IN, j as f32 / (DNBAR as f32 - 1.0));
        let y0 = mid - h * 0.5;
        let y1 = mid + h * 0.5;
        let radius = DBAR_W * 0.5;
        fill_bb(cv, x0 - 1.0, y0 - 1.0, x0 + DBAR_W + 1.0, y1 + 1.0, |x, y| rr_inside(x, y, x0, y0, x0 + DBAR_W, y1, radius), col, 1.0);
    }
}

fn draw_ring(cv: &mut Canvas, phase: f32) {
    let cx = DPAD + DCX;
    let cy = DPAD + DCY;
    let rr = DBADGE_R + 2.0 + 4.0 * phase;
    let a = (190.0 * (1.0 - phase)).round();
    if a > 4.0 {
        let sw = cv.snap(2.0);
        let alpha = a / 255.0;
        fill_bb(cv, cx - rr - 2.0, cy - rr - 2.0, cx + rr + 2.0, cy + rr + 2.0, |x, y| {
            let dx = x - cx;
            let dy = y - cy;
            let d = (dx * dx + dy * dy).sqrt();
            (d - rr).abs() <= sw * 0.5
        }, ACCENT, alpha);
    }
}

fn draw_glyph(cv: &mut Canvas, glyph: u8) {
    let cx = DPAD + DCX;
    let cy = DPAD + DCY;
    let col = WHITE;
    match glyph {
        0 => {
            // mic：胶囊头 + 下半弧 + 立柱 + 底座
            fill_bb(cv, cx - 5.0, cy - 9.0, cx + 5.0, cy + 3.0, |x, y| rr_inside(x, y, cx - 4.0, cy - 8.0, cx + 4.0, cy + 2.0, 4.0), col, 1.0);
            let w2 = cv.snap(2.0);
            let acy = cy + 1.5;
            fill_bb(cv, cx - 8.0, acy - 1.0, cx + 8.0, acy + 7.5, |x, y| {
                let dx = (x - cx) / 7.0;
                let dy = (y - acy) / 6.5;
                if dy < 0.0 {
                    return false;
                }
                let e = (dx * dx + dy * dy).sqrt();
                (e - 1.0).abs() * 6.5 <= w2 * 0.5
            }, col, 1.0);
            fill_seg(cv, cx, cy + 8.0, cx, cy + 10.0, w2, col);
            fill_seg(cv, cx - 4.0, cy + 11.0, cx + 4.0, cy + 11.0, w2, col);
            let cr = w2 * 0.5;
            fill_bb(cv, cx - 4.0 - w2, cy + 11.0 - w2, cx - 4.0 + w2, cy + 11.0 + w2, |x, y| circle_inside(x, y, cx - 4.0, cy + 11.0, cr), col, 1.0);
            fill_bb(cv, cx + 4.0 - w2, cy + 11.0 - w2, cx + 4.0 + w2, cy + 11.0 + w2, |x, y| circle_inside(x, y, cx + 4.0, cy + 11.0, cr), col, 1.0);
        }
        1 => {
            // check：折线 + 两端圆头
            let w = cv.snap(2.4);
            let p0 = (cx - 5.0, cy);
            let p1 = (cx - 1.5, cy + 4.0);
            let p2 = (cx + 5.5, cy - 5.0);
            fill_seg(cv, p0.0, p0.1, p1.0, p1.1, w, col);
            fill_seg(cv, p1.0, p1.1, p2.0, p2.1, w, col);
            let cr = w * 0.5;
            for p in [p0, p2] {
                fill_bb(cv, p.0 - w, p.1 - w, p.0 + w, p.1 + w, |x, y| circle_inside(x, y, p.0, p.1, cr), col, 1.0);
            }
        }
        2 => {
            // bang：竖线 + 下方点
            let w = cv.snap(2.4);
            fill_seg(cv, cx, cy - 6.0, cx, cy + 1.0, w, col);
            let cr = w * 0.5;
            fill_bb(cv, cx - w, cy - 6.0 - w, cx + w, cy - 6.0 + w, |x, y| circle_inside(x, y, cx, cy - 6.0, cr), col, 1.0);
            fill_bb(cv, cx - w, cy + 1.0 - w, cx + w, cy + 1.0 + w, |x, y| circle_inside(x, y, cx, cy + 1.0, cr), col, 1.0);
            fill_bb(cv, cx - 1.3, cy + 3.5, cx + 1.3, cy + 6.1, |x, y| {
                let dx = (x - cx) / 1.3;
                let dy = (y - (cy + 4.8)) / 1.3;
                dx * dx + dy * dy <= 1.0
            }, col, 1.0);
        }
        _ => {
            // copy：后描边圆角矩形 + 前实心圆角矩形
            let w = cv.snap(1.9);
            let (bx0, by0, bx1, by1, r) = (cx - 2.5, cy - 7.5, cx + 7.5, cy + 3.5, 1.8);
            let ri = (r - w).max(0.01);
            fill_bb(cv, bx0 - 1.0, by0 - 1.0, bx1 + 1.0, by1 + 1.0, |x, y| {
                rr_inside(x, y, bx0, by0, bx1, by1, r) && !rr_inside(x, y, bx0 + w, by0 + w, bx1 - w, by1 - w, ri)
            }, col, 1.0);
            fill_bb(cv, cx - 7.5, cy - 3.5, cx + 2.5, cy + 7.5, |x, y| rr_inside(x, y, cx - 7.5, cy - 3.5, cx + 2.5, cy + 7.5, 1.8), col, 1.0);
        }
    }
}

// ---------------- fit_text（规格 L790-819） ----------------
pub fn fit_text<F: FnMut(i32, &str) -> f64>(text: &str, max_w: f64, mut measure: F) -> (i32, String) {
    const SIZES: [i32; 5] = [15, 14, 13, 12, 11];
    if text.is_empty() {
        return (SIZES[0], String::new());
    }
    for &sz in SIZES.iter() {
        if measure(sz, text) <= max_w {
            return (sz, text.to_string());
        }
    }
    let size = SIZES[4];
    let ell = "…";
    let w_ell = measure(size, ell);
    if w_ell > max_w {
        return (size, String::new());
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let (mut lo, mut hi) = (0usize, n);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let sub: String = chars[..mid].iter().collect();
        if measure(size, &sub) + w_ell <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo < n {
        let mut out: String = chars[..lo].iter().collect();
        out.push('…');
        (size, out)
    } else {
        (size, text.to_string())
    }
}

// ---------------- Pill 渲染器 ----------------
struct Pill {
    k: f32,
    dw: f32,
    opaque: bool,
    w: i32,
    h: i32,
    font_state: bool,
    font_face: Option<String>,
    font_ok: bool,
    fonts: HashMap<i32, HFONT>,
    mhdc: HDC,
    mhbmp: HBITMAP,
    mold: HGDIOBJ,
    tfont_px: i32,
    tshown: String,
    cache: Option<((u8, Rgb, String), Vec<u8>)>,
}

unsafe fn make_dib(hdc: HDC, w: i32, h: i32) -> (HBITMAP, *mut u8) {
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = null_mut();
    match CreateDIBSection(Some(hdc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
        Ok(hb) => (hb, bits as *mut u8),
        Err(_) => (HBITMAP::default(), null_mut()),
    }
}

impl Pill {
    unsafe fn new(k: f32, opaque: bool) -> Pill {
        let screen = GetDC(None);
        let mhdc = CreateCompatibleDC(Some(screen));
        ReleaseDC(None, screen);
        let (mhbmp, _bits) = make_dib(mhdc, 1, 1);
        let mold = SelectObject(mhdc, mhbmp.into());
        let dw = DW;
        let w = ((dw + 2.0 * DPAD) * k).round() as i32;
        let h = ((DH + 2.0 * DPAD) * k).round() as i32;
        Pill {
            k,
            dw,
            opaque,
            w: w.max(1),
            h: h.max(1),
            font_state: false,
            font_face: None,
            font_ok: false,
            fonts: HashMap::new(),
            mhdc,
            mhbmp,
            mold,
            tfont_px: 0,
            tshown: String::new(),
            cache: None,
        }
    }

    fn set_width(&mut self, dw: f32) -> bool {
        let dw = dw.clamp(DW, TEXT_MAX_W);
        if (dw - self.dw).abs() < 0.5 {
            return false;
        }
        self.dw = dw;
        self.w = (((dw + 2.0 * DPAD) * self.k).round() as i32).max(1);
        self.h = (((DH + 2.0 * DPAD) * self.k).round() as i32).max(1);
        self.cache = None;
        true
    }

    unsafe fn font(&mut self, px: i32) -> HFONT {
        if let Some(f) = self.fonts.get(&px) {
            return *f;
        }
        let h = if let Some(face) = self.font_face.clone() {
            let fh = HSTRING::from(face);
            CreateFontW(
                -px,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_TT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                &fh,
            )
        } else {
            HFONT::default()
        };
        self.fonts.insert(px, h);
        h
    }

    unsafe fn ensure_font(&mut self) {
        if self.font_state {
            return;
        }
        self.font_state = true;
        let dir = std::env::var("WINDIR")
            .map(|w| format!("{}\\Fonts", w))
            .unwrap_or_else(|_| "C:\\Windows\\Fonts".to_string());
        let cands: [(&str, &str, &[&str]); 6] = [
            ("msyh.ttc", "Microsoft YaHei", &["yahei", "微软雅黑", "雅黑"]),
            ("msyh.ttf", "Microsoft YaHei", &["yahei", "微软雅黑", "雅黑"]),
            ("msyhl.ttc", "Microsoft YaHei Light", &["yahei", "微软雅黑", "雅黑"]),
            ("simhei.ttf", "SimHei", &["simhei", "黑体"]),
            ("simsun.ttc", "SimSun", &["simsun", "宋体"]),
            ("Deng.ttf", "DengXian", &["dengxian", "等线"]),
        ];
        for (file, face, tokens) in cands {
            let path = format!("{}\\{}", dir, file);
            if std::fs::metadata(&path).is_err() {
                continue;
            }
            let px = ((15.0 * self.k).round() as i32).max(1);
            let fh = HSTRING::from(face);
            let hf = CreateFontW(
                -px,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_TT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                &fh,
            );
            if hf.0.is_null() {
                crate::log!("font {} load failed: CreateFontW", path);
                continue;
            }
            let old = SelectObject(self.mhdc, hf.into());
            let mut buf = [0u16; 128];
            let n = GetTextFaceW(self.mhdc, Some(&mut buf));
            SelectObject(self.mhdc, old);
            let actual = if n > 0 {
                let cnt = (n as usize).min(buf.len());
                String::from_utf16_lossy(&buf[..cnt.saturating_sub(1)])
            } else {
                String::new()
            };
            let _ = DeleteObject(hf.into());
            let low = actual.to_lowercase();
            if tokens.iter().any(|t| low.contains(&t.to_lowercase()) || actual.contains(*t)) {
                self.font_face = Some(face.to_string());
                self.font_ok = true;
                return;
            } else {
                crate::log!("font {} load failed: face {}", path, actual);
            }
        }
        crate::log!("no CJK font found in {}, toast text disabled", dir);
        self.font_ok = false;
    }

    fn measure(&mut self, size: i32, text: &str) -> f64 {
        if !self.font_ok {
            return 1e18;
        }
        unsafe {
            let px = (((size as f32) * self.k).round() as i32).max(1);
            let font = self.font(px);
            if font.0.is_null() {
                return 1e18;
            }
            let old = SelectObject(self.mhdc, font.into());
            let v: Vec<u16> = text.encode_utf16().collect();
            let mut sz = SIZE { cx: 0, cy: 0 };
            let ok = GetTextExtentPoint32W(self.mhdc, &v, &mut sz);
            SelectObject(self.mhdc, old);
            if !ok.as_bool() {
                return 1e18;
            }
            sz.cx as f64 / self.k as f64
        }
    }

    fn text_layout(&mut self, text: &str) -> (i32, String, f32) {
        unsafe {
            self.ensure_font();
        }
        if !self.font_ok {
            return (0, String::new(), DW);
        }
        let max_w = (TEXT_MAX_W - DBAR_X0 - TEXT_PAD_R) as f64; // 506
        let (size, shown) = {
            let me = &mut *self;
            fit_text(text, max_w, |sz, t| me.measure(sz, t))
        };
        if shown.is_empty() {
            return (0, String::new(), DW);
        }
        let w = self.measure(size, &shown);
        let dw = (DBAR_X0 as f64 + TEXT_PAD_R as f64 + w).max(DW as f64) as f32;
        let px = (((size as f32) * self.k).round() as i32).max(1);
        (px, shown, dw)
    }

    fn build(&mut self, glyph: u8, badge: Rgb, text: String) -> Vec<u8> {
        let mut cv = Canvas::new(self.w, self.h, self.k);
        let dw = self.dw;
        if self.opaque {
            // 洋红整张不透明底
            for i in 0..(self.w * self.h) as usize {
                cv.buf[i * 4] = MAGENTA.2;
                cv.buf[i * 4 + 1] = MAGENTA.1;
                cv.buf[i * 4 + 2] = MAGENTA.0;
                cv.buf[i * 4 + 3] = 255;
            }
        } else {
            draw_shadow(&mut cv, dw);
        }
        // 胶囊体（渐变）
        let (x0, y0, x1, y1) = (DPAD + 2.0, DPAD + 2.0, DPAD + dw - 2.0, DPAD + DH - 2.0);
        let radius = (DH - 4.0) * 0.5;
        draw_body(&mut cv, x0, y0, x1, y1, radius);
        // 分层描边 (0,0,0,30)
        {
            let sw = cv.snap(0.7);
            let ri = (radius - sw).max(0.01);
            fill_bb(&mut cv, x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0, |x, y| {
                rr_inside(x, y, x0, y0, x1, y1, radius) && !rr_inside(x, y, x0 + sw, y0 + sw, x1 - sw, y1 - sw, ri)
            }, BLACK, 30.0 / 255.0);
        }
        // 徽章
        let (bcx, bcy) = (DPAD + DCX, DPAD + DCY);
        fill_bb(&mut cv, bcx - DBADGE_R, bcy - DBADGE_R, bcx + DBADGE_R, bcy + DBADGE_R, |x, y| circle_inside(x, y, bcx, bcy, DBADGE_R), badge, 1.0);
        // 图形
        draw_glyph(&mut cv, glyph);
        // 文本
        let has_text = !text.is_empty() && self.tfont_px > 0;
        if has_text {
            unsafe {
                self.draw_text(&mut cv);
            }
        }
        cv.buf
    }

    unsafe fn draw_text(&mut self, cv: &mut Canvas) {
        if self.tfont_px <= 0 || self.tshown.is_empty() {
            return;
        }
        let (hdc, hbm, bits) = {
            let screen = GetDC(None);
            let hdc = CreateCompatibleDC(Some(screen));
            ReleaseDC(None, screen);
            let (hb, bits) = make_dib(hdc, cv.w, cv.h);
            let old = SelectObject(hdc, hb.into());
            (hdc, (hb, old), bits)
        };
        let (hb, old) = hbm;
        if bits.is_null() {
            SelectObject(hdc, old);
            let _ = DeleteObject(hb.into());
            let _ = DeleteDC(hdc);
            return;
        }
        let font = self.font(self.tfont_px);
        if font.0.is_null() {
            SelectObject(hdc, old);
            let _ = DeleteObject(hb.into());
            let _ = DeleteDC(hdc);
            return;
        }
        let oldf = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(0x00FF_FFFF));
        let mut v: Vec<u16> = self.tshown.encode_utf16().collect();
        let left = (DPAD + DBAR_X0) * cv.k;
        let vc = (DPAD + DCY) * cv.k;
        let fp = self.tfont_px as f32;
        let mut rc = RECT { left: left as i32, top: (vc - fp * 2.0) as i32, right: cv.w, bottom: (vc + fp * 2.0) as i32 };
        DrawTextW(hdc, &mut v, &mut rc, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
        SelectObject(hdc, oldf);
        let n = (cv.w * cv.h) as usize;
        for i in 0..n {
            let m = *bits.add(i * 4); // B 通道覆盖度
            if m != 0 {
                cv.blend(i * 4, INK, m as f32 / 255.0);
            }
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(hb.into());
        let _ = DeleteDC(hdc);
    }

    fn base(&mut self, glyph: u8, badge: Rgb, text: String) -> Vec<u8> {
        let key = (glyph, badge, text.clone());
        if let Some((k, v)) = &self.cache {
            if *k == key {
                return v.clone();
            }
        }
        let v = self.build(glyph, badge, text);
        self.cache = Some((key, v.clone()));
        v
    }

    fn frame(&mut self, glyph: u8, badge: Rgb, bars: Option<&[f32; DNBAR]>, ring: bool, phase: f32, text: Option<&str>) -> Vec<u8> {
        // 与 Python `if text:` 等价：空串按“无文字”处理（此时仍画声波条）
        let has_text = matches!(text, Some(t) if !t.is_empty());
        match text {
            Some(t) => {
                let (px, shown, dw) = self.text_layout(t);
                self.tfont_px = px;
                self.tshown = shown;
                self.set_width(dw);
            }
            None => {
                self.tfont_px = 0;
                self.tshown.clear();
                self.set_width(DW);
            }
        }
        let key_text = self.tshown.clone();
        let base = self.base(glyph, badge, key_text);
        let mut cv = Canvas::from_buf(self.w, self.h, self.k, base);
        if !has_text {
            draw_bars(&mut cv, bars);
        }
        if ring {
            draw_ring(&mut cv, phase);
        }
        cv.buf
    }
}

impl Drop for Pill {
    fn drop(&mut self) {
        unsafe {
            for f in self.fonts.values() {
                let _ = DeleteObject((*f).into());
            }
            if !self.mhbmp.0.is_null() {
                SelectObject(self.mhdc, self.mold);
                let _ = DeleteObject(self.mhbmp.into());
            }
            let _ = DeleteDC(self.mhdc);
        }
    }
}

// ---------------- 分层窗口 ----------------
struct Win {
    hwnd: HWND,
    hdc: HDC,
    hbm: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_DESTROY | WM_CLOSE => LRESULT(0),
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

impl Win {
    unsafe fn create(w: i32, h: i32) -> Option<Win> {
        let hinst = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(e) => {
                crate::log!("pill render error: GetModuleHandleW {}", e.code().0);
                return None;
            }
        };
        let seq = CLASS_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut cn: Vec<u16> = format!("VoicePillWnd{}", seq).encode_utf16().collect();
        cn.push(0);
        let leaked: &'static [u16] = Box::leak(cn.into_boxed_slice());
        let cls = PCWSTR::from_raw(leaked.as_ptr());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: cls,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            crate::log!("pill render error: RegisterClassExW failed");
            return None;
        }
        let hwnd = match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            cls,
            windows::core::w!("voice-pill"),
            WS_POPUP,
            0,
            0,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                crate::log!("pill render error: CreateWindowExW failed: {}", e.code().0);
                return None;
            }
        };
        let screen = GetDC(None);
        let hdc = CreateCompatibleDC(Some(screen));
        ReleaseDC(None, screen);
        let (hbm, bits) = make_dib(hdc, w, h);
        let old = SelectObject(hdc, hbm.into());
        Some(Win { hwnd, hdc, hbm, old, bits, w, h })
    }

    unsafe fn resize(&mut self, w: i32, h: i32) {
        if !self.hbm.0.is_null() {
            SelectObject(self.hdc, self.old);
            let _ = DeleteObject(self.hbm.into());
        }
        let (hbm, bits) = make_dib(self.hdc, w, h);
        let old = SelectObject(self.hdc, hbm.into());
        self.hbm = hbm;
        self.old = old;
        self.bits = bits;
        self.w = w;
        self.h = h;
    }

    unsafe fn present(&mut self, buf: &[u8], x: i32, y: i32, w: i32, h: i32) -> bool {
        if w != self.w || h != self.h {
            self.resize(w, h);
        }
        if self.bits.is_null() {
            return false;
        }
        let n = (self.w * self.h * 4) as usize;
        if buf.len() < n {
            return false;
        }
        std::ptr::copy_nonoverlapping(buf.as_ptr(), self.bits, n);
        let pos = POINT { x, y };
        let size = SIZE { cx: self.w, cy: self.h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, self.w, self.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        match UpdateLayeredWindow(self.hwnd, None, Some(&pos), Some(&size), Some(self.hdc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA) {
            Ok(()) => true,
            Err(e) => {
                crate::log!("UpdateLayeredWindow failed: {}", e.code().0);
                false
            }
        }
    }

    unsafe fn hide(&self) {
        let _ = ShowWindow(self.hwnd, SW_HIDE);
    }

    unsafe fn destroy(&mut self) {
        let _ = DestroyWindow(self.hwnd);
        if !self.hbm.0.is_null() {
            SelectObject(self.hdc, self.old);
            let _ = DeleteObject(self.hbm.into());
        }
        let _ = DeleteDC(self.hdc);
    }
}

// ---------------- DPI / 工作区 ----------------
unsafe fn enable_dpi() -> String {
    if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() {
        return "pmv2".to_string();
    }
    match SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE) {
        Ok(()) => return "pm".to_string(),
        Err(e) => {
            if e.code().0 == -2147024891i32 {
                return "pm".to_string();
            }
        }
    }
    if SetProcessDPIAware().as_bool() {
        return "system".to_string();
    }
    String::new()
}

unsafe fn system_dpi() -> u32 {
    let dpi = GetDpiForSystem();
    if dpi != 0 {
        return dpi;
    }
    let hdc = GetDC(None);
    let mut d = 0i32;
    if !hdc.0.is_null() {
        d = GetDeviceCaps(Some(hdc), LOGPIXELSX);
    }
    ReleaseDC(None, hdc);
    if d == 0 {
        96
    } else {
        d as u32
    }
}

fn work_area() -> RECT {
    let mut wa = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut wa as *mut _ as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    wa
}

fn place(pill: &Pill) -> (RECT, i32, i32) {
    let wa = work_area();
    let k = pill.k;
    let x = wa.left + ((wa.right - wa.left - pill.w) / 2).max(0);
    let y = wa.bottom - (16.0 * k).round() as i32 - ((DPAD + DH) * k).round() as i32;
    (wa, x, y)
}

// ---------------- 线程状态 ----------------
struct St {
    pill: Pill,
    win: Win,
    vis: Vis,
    level: f32,
    text: Option<String>,
    bars: Option<[f32; DNBAR]>,
    ring: bool,
    phase: f32,
    visible: bool,
    dirty: bool,
    x: i32,
    y: i32,
    frames: u32,
    rendered: bool,
    toast_deadline: Option<Instant>,
    vis_atomic: Arc<AtomicBool>,
    t0: Instant,
}

fn apply_text(st: &mut St, text: Option<String>) {
    st.text = text.clone();
    match &text {
        Some(t) => {
            let (_px, _shown, dw) = st.pill.text_layout(t);
            let _ = st.pill.set_width(dw);
        }
        None => {
            let _ = st.pill.set_width(DW);
        }
    }
    st.dirty = true;
}

fn render(st: &mut St) {
    let (glyph, badge): (u8, Rgb) = match st.vis {
        Vis::Rec | Vis::Proc => (0, ACCENT),
        Vis::Check => (1, GREEN),
        Vis::Bang => (2, WARN),
        Vis::Copy => (3, ACCENT),
    };
    let text = st.text.clone();
    let t = Instant::now();
    let buf = st.pill.frame(glyph, badge, st.bars.as_ref(), st.ring, st.phase, text.as_deref());
    let _ = unsafe { st.win.present(&buf, st.x, st.y, st.pill.w, st.pill.h) };
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    st.frames += 1;
    if st.frames <= 2 || ms > 25.0 {
        crate::log!("pill frame {}: render+present {:.1}ms", st.frames, ms);
    }
    st.rendered = true;
    st.dirty = false;
}

fn do_show(st: &mut St) {
    let (wa, x, y) = place(&st.pill);
    st.x = x;
    st.y = y;
    st.visible = true;
    st.vis_atomic.store(true, Ordering::SeqCst);
    crate::log!("show wa=({},{},{},{}) geom={}x{}+{}+{} view=layered", wa.left, wa.top, wa.right, wa.bottom, st.pill.w, st.pill.h, x, y);
    render(st);
    crate::log!("show hwnd={} state-ok", st.win.hwnd.0 as isize);
}

fn handle_cmd(st: &mut St, c: Cmd) -> bool {
    match c {
        Cmd::Show { text } => {
            // Show 只负责显示；text 为 None 时保留当前文本（Python _show() 语义）
            if text.is_some() {
                apply_text(st, text);
            }
            do_show(st);
        }
        Cmd::Hide => {
            apply_text(st, None);
            st.visible = false;
            st.vis_atomic.store(false, Ordering::SeqCst);
            unsafe {
                st.win.hide();
            }
            st.dirty = true;
        }
        Cmd::SetVis(v) => {
            st.vis = v;
            st.dirty = true;
        }
        Cmd::SetLevel(l) => {
            st.level = l;
        }
        Cmd::SetText(t) => {
            apply_text(st, t);
            if st.visible {
                let (_wa, x, y) = place(&st.pill);
                st.x = x;
                st.y = y;
            }
        }
        Cmd::Toast { text, ms } => {
            apply_text(st, Some(text));
            st.toast_deadline = Some(Instant::now() + Duration::from_millis(ms));
            do_show(st);
        }
        Cmd::Quit => {
            return true;
        }
    }
    false
}

fn on_timer(st: &mut St, queue: &Arc<Mutex<VecDeque<Cmd>>>, now: Instant) -> bool {
    st.rendered = false;
    loop {
        let cmd = {
            match queue.lock() {
                Ok(mut q) => q.pop_front(),
                Err(_) => None,
            }
        };
        match cmd {
            Some(c) => {
                if handle_cmd(st, c) {
                    return true;
                }
            }
            None => break,
        }
    }
    let now_secs = now.duration_since(st.t0).as_secs_f64();
    match st.vis {
        Vis::Rec => {
            let lvl = (st.level * 600.0).min(40.0) as f64;
            let mut arr = [0f32; DNBAR];
            for j in 0..DNBAR {
                let hj = 7.0
                    + lvl * (0.30 + 0.55 * ((now_secs * 8.0 - j as f64 * 0.8).sin().abs()))
                    + 5.0 * (0.5 + 0.5 * (now_secs * 3.5 + j as f64 * 0.9).sin());
                arr[j] = hj.min(26.0) as f32;
            }
            st.bars = Some(arr);
            st.ring = true;
            st.phase = ((now_secs * 1.4) % 1.0) as f32;
        }
        Vis::Proc => {
            let mut arr = [0f32; DNBAR];
            for j in 0..DNBAR {
                let h = 7.0 + 14.0 * (0.5 + 0.5 * (now_secs * 7.0 - j as f64 * 0.7).sin());
                arr[j] = h as f32;
            }
            st.bars = Some(arr);
            st.ring = false;
            st.phase = 0.0;
        }
        _ => {
            st.ring = false;
            st.phase = 0.0;
        }
    }
    st.dirty = true;
    // Toast 到点隐藏
    if let Some(dl) = st.toast_deadline {
        if now >= dl {
            st.toast_deadline = None;
            apply_text(st, None);
            st.visible = false;
            st.vis_atomic.store(false, Ordering::SeqCst);
            unsafe {
                st.win.hide();
            }
            st.dirty = true;
        }
    }
    if st.visible && !st.rendered {
        render(st);
    }
    false
}

fn run_thread(queue: Arc<Mutex<VecDeque<Cmd>>>, vis_atomic: Arc<AtomicBool>, opts: UiOpts) {
    // Rust 版没有 Tk canvas 回退：force_canvas 一律忽略，日志恒为 view=layered
    let _ = opts.force_canvas;
    let mode = unsafe { enable_dpi() };
    let mode_log = if mode.is_empty() { "unaware" } else { mode.as_str() };
    let mut k = if mode.is_empty() { 1.0f32 } else { (unsafe { system_dpi() }) as f32 / 96.0 };
    if !(k > 0.0) {
        k = 1.0;
    }
    crate::log!("dpi mode={} scale={:.2}", mode_log, k);

    let pill = unsafe { Pill::new(k, opts.debug_opaque) };
    let pill_w = pill.w;
    let pill_h = pill.h;
    let win = match unsafe { Win::create(pill_w, pill_h) } {
        Some(w) => w,
        None => {
            let _ = opts.ready.send(());
            return;
        }
    };
    crate::log!("view=layered win={}x{} ss={}x supersample", pill_w, pill_h, SS);

    let hwnd = win.hwnd;
    unsafe {
        SetTimer(Some(hwnd), TIMER_ID, 60, None);
    }

    let mut st = St {
        pill,
        win,
        // 初始不进入 REC/PROC：参考实现初始 state=hidden，此时声波条列表为空
        vis: Vis::Check,
        level: 0.0,
        text: None,
        bars: None,
        ring: false,
        phase: 0.0,
        visible: false,
        dirty: true,
        x: 0,
        y: 0,
        frames: 0,
        rendered: false,
        toast_deadline: None,
        vis_atomic,
        t0: Instant::now(),
    };

    let _ = opts.ready.send(());

    let mut msg = MSG::default();
    loop {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if !ret.as_bool() {
            break;
        }
        match msg.message {
            WM_TIMER | WM_APP_WAKE => {
                let quit = on_timer(&mut st, &queue, Instant::now());
                if quit {
                    break;
                }
            }
            WM_LBUTTONDOWN => {
                if opts.on_click.send(()).is_err() {
                    crate::log!("pill click handler error: receiver dropped");
                }
            }
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
    unsafe {
        st.win.destroy();
    }
}

// ---------------- 公共入口 ----------------
pub fn start(opts: UiOpts) -> Ui {
    let queue: Arc<Mutex<VecDeque<Cmd>>> = Arc::new(Mutex::new(VecDeque::new()));
    let tid = Arc::new(AtomicU32::new(0));
    let vis = Arc::new(AtomicBool::new(false));
    let q2 = queue.clone();
    let tid2 = tid.clone();
    let vis2 = vis.clone();
    let thread = std::thread::Builder::new()
        .name("voice-overlay-ui".to_string())
        .spawn(move || {
            let cur = unsafe { GetCurrentThreadId() };
            tid2.store(cur, Ordering::SeqCst);
            run_thread(q2, vis2, opts);
        })
        .ok();
    Ui { queue, tid, vis, thread }
}

impl Ui {
    pub fn send(&self, c: Cmd) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(c);
        }
        let t = self.tid.load(Ordering::SeqCst);
        if t != 0 {
            unsafe {
                let _ = PostThreadMessageW(t, WM_APP_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn quit(&mut self) {
        self.send(Cmd::Quit);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }

    pub fn visible(&self) -> bool {
        self.vis.load(Ordering::Relaxed)
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        self.quit();
    }
}

pub fn toast_ms(n_chars: usize, base: Option<u64>) -> u64 {
    if let Some(b) = base {
        return b;
    }
    let n = n_chars as i64;
    (1600 + (n - 3).max(0) * 90).clamp(1600, 5000) as u64
}
