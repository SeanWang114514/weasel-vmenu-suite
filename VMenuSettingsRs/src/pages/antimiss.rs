// antimiss.rs —— 防误触页（对应 C# PagesSetVoiceMi.cs 的 tab5：BuildMiCard/LayoutMi）
// 单卡片：启用开关 + 最小间隔输入框 + 蓝色滑杆 + 恢复推荐 + 说明 + 保存
#![allow(dead_code)]
use crate::gdi::{rect, Draw};
use crate::pages::{data, ui, Ctx, Page};
use crate::theme::*;
use crate::Fonts;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetDC, InvalidateRect, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

const ID_CHK: u32 = 300;
const ID_TRK: u32 = 301;
const ID_RESET: u32 = 302;
const ID_SAVE: u32 = 303;
const ID_FIELD: u32 = 304;

const T_TITLE: &str = "防误触（间隔太短的连续按键自动吞掉）";
const T_CHK: &str = "启用防误触";
const T_LBL: &str = "最小间隔（毫秒）：";
const T_RANGE: &str = "（范围 20 ~ 200 ms，推荐 30 ms）";
const T_RESET: &str = "↺ 恢复推荐";
const T_SAVE: &str = "保存";

pub struct AntiMissPage {
    pub hwnd: HWND,
    pub dpi: i32,
    pub rime: PathBuf,
    pub fonts: Option<Fonts>,
    vp: RECT,
    // 已保存值（状态行用）
    cur_en: bool,
    cur_iv: i32,
    // 未保存的编辑值
    en: bool,
    iv: i32,
    hover: u32,
    down: u32,
    dragging: bool,
}

impl AntiMissPage {
    pub fn new(rime: &Path) -> Self {
        let mut p = Self {
            hwnd: HWND::default(),
            dpi: 96,
            rime: rime.to_path_buf(),
            fonts: None,
            vp: RECT::default(),
            cur_en: true,
            cur_iv: data::MI_DEFAULT,
            en: true,
            iv: data::MI_DEFAULT,
            hover: 0,
            down: 0,
            dragging: false,
        };
        p.reload();
        p
    }

    fn sc(&self, v: i32) -> i32 {
        ui::sc(v, self.dpi)
    }
    fn inv(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
    fn paths(&self) -> data::Paths {
        data::Paths::new(&self.rime)
    }

    /// 从磁盘重读（C# UpdateMiControls）
    fn reload(&mut self) {
        let p = self.paths();
        let s = data::Settings::load(&p);
        let mut n = s.mi_interval;
        if n < data::MI_MIN {
            n = data::MI_MIN;
        }
        if n > data::MI_MAX {
            n = data::MI_MAX;
        }
        self.cur_en = s.mi_enabled;
        self.cur_iv = n;
        self.en = s.mi_enabled;
        self.iv = n;
    }

    /// 页面区域：横向占满客户区（与 C# pageHost 一致），纵向取框架视口
    fn page(&self) -> RECT {
        let mut c = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut c);
        }
        rect(0, self.vp.top, c.right.max(1), self.vp.bottom)
    }

    // 卡片内逻辑坐标 -> 客户区绝对坐标（卡片左上 = 客户区 (16,56)）
    /// 卡片左上角 = 客户区 (16, vp.top+16)（C# LayoutMi：卡片在页面 16,16，控件坐标相对卡片）
    fn rr(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        let top = self.vp.top + ui::sc(16, self.dpi);
        let s = |v: i32| ui::sc(v, self.dpi);
        let l = s(16) + s(x);
        rect(l, top + s(y), l + s(w), top + s(y) + s(h))
    }
    fn rw(&self, x: i32, y: i32, wp: i32, h: i32) -> RECT {
        let top = self.vp.top + ui::sc(16, self.dpi);
        let s = |v: i32| ui::sc(v, self.dpi);
        let l = s(16) + s(x);
        rect(l, top + s(y), l + wp, top + s(y) + s(h))
    }

    /// 卡片宽 = 客户宽 - 32（左右各 16，C# LayoutMi 的 cwm）
    fn cw(&self) -> i32 {
        let pg = self.page();
        ((pg.right - pg.left) - self.sc(32)).max(self.sc(240))
    }

    fn track(&self) -> RECT {
        let cw = self.cw();
        self.rw(18, 104, cw - self.sc(194), 45)
    }
    /// 轨道两端（对应 C# TrackBar 首/末刻度）
    fn ticks(&self) -> (i32, i32) {
        let r = self.track();
        (r.left + self.sc(13), r.right - self.sc(14))
    }
    fn track_frac(&self) -> f32 {
        let span = (data::MI_MAX - data::MI_MIN) as f32;
        ((self.iv - data::MI_MIN) as f32 / span).clamp(0.0, 1.0)
    }

    /// 自绘 C# 原生 TrackBar 外观：4px 轨、19 个刻度、蓝色拇指、无进度填充
    fn paint_track(&self, d: &Draw) {
        let s = |v: i32| self.sc(v);
        let r = self.track();
        let cy = r.top + s(10);
        let (x1, x2) = self.ticks();
        // 轨道：只画在首刻度右侧 ~6px 到末刻度右侧 ~5px（原生 TrackBar 观感）
        d.fill(rect(x1 + s(6), cy - s(2), x2 + s(5), cy + s(2)), (222, 222, 222));
        // 19 个刻度：1px 宽，深灰一行 + 浅灰收尾
        for i in 0..19 {
            let t = i as f32 / 18.0;
            let x = x1 + ((x2 - x1) as f32 * t) as i32;
            d.vline(x, cy + s(13), cy + s(15), (196, 196, 196));
            d.vline(x, cy + s(15), cy + s(16), (235, 235, 235));
        }
        // 拇指 11x19（原生 TrackBar 拇指比例），min 时中心 = 首刻度
        let f = self.track_frac();
        let cx = x1 + ((x2 - x1) as f32 * f) as i32;
        d.round_rect(rect(cx - s(5), cy - s(8), cx + s(6), cy + s(11)), s(3), (0, 120, 215), None);
    }

    fn btn(r: RECT, label: &str, kind: u8, id: u32) -> ui::Btn {
        ui::Btn::new(label, kind, r.left, r.top, r.right - r.left, r.bottom - r.top, id)
    }

    fn geo(&self) -> [RECT; 8] {
        let cw = self.cw();
        [
            self.rw(0, 0, cw, 240),            // 卡片本身（其余控件坐标是卡内相对）
            self.rw(18, 32, self.sc(120), 20), // 勾选行（宽度稍后按文字修正）
            self.rw(18, 70, self.sc(110), 20), // "最小间隔（毫秒）："
            self.rw(152, 66, 74, 30),          // 数字框
            self.rw(236, 70, self.sc(250), 20),// 范围提示
            self.rw(18, 104, cw - self.sc(194), 45), // trackbar
            self.rw(cw - self.sc(164), 116, 130, 30), // 恢复推荐
            self.rw(cw - self.sc(126), 200, 110, 30), // 保存
        ]
    }

    fn save(&mut self, ctx: &mut Ctx) {
        let p = self.paths();
        let v = self.iv.clamp(data::MI_MIN, data::MI_MAX);
        let mut s = data::Settings::load(&p); // 先读再改，保留 page_size
        s.mi_enabled = self.en;
        s.mi_interval = v;
        s.save(&p);
        self.cur_en = s.mi_enabled;
        self.cur_iv = v;
        self.iv = v;
        ctx.set_status(
            format!("防误触已保存：{} · {} ms", if self.cur_en { "启用" } else { "关闭" }, v),
            true,
        );
        self.inv();
    }
}

impl Page for AntiMissPage {
    fn build(&mut self, hwnd: HWND, dpi: i32, rime: &Path, fonts: &Fonts) {
        self.hwnd = hwnd;
        self.dpi = dpi;
        self.rime = rime.to_path_buf();
        self.fonts = Some(*fonts);
        self.reload();
    }
    fn set_viewport(&mut self, vp: RECT) {
        self.vp = vp;
    }
    fn layout(&mut self, vp: RECT) {
        self.vp = vp;
    }
    fn on_show(&mut self, _ctx: &mut Ctx) {
        self.reload();
    }

    fn paint(&mut self, d: &Draw, _vp: RECT) {
        let fonts = self.fonts.unwrap_or_else(|| Fonts::new(self.dpi));
        let s = |v: i32| self.sc(v);
        let pg = self.page();
        let g = self.geo();
        let hdc = unsafe { GetDC(None) };
        let dd = Draw::new(hdc);
        let tw_chk = dd.text_width(T_CHK, fonts.ui);
        let tw_lbl = dd.text_width(T_LBL, fonts.ui);
        let tw_range = dd.text_width(T_RANGE, fonts.hint);
        let tw_title = dd.text_width(T_TITLE, fonts.card);
        unsafe {
            ReleaseDC(None, hdc);
        }

        d.push_clip(pg);
        d.fill(pg, BG);
        // 卡片
        ui::card(d, g[0], self.dpi);
        // 标题（灰底条）
        let tr = rect(
            g[0].left + s(16),
            g[0].top + s(11),
            g[0].left + s(16) + tw_title + s(2),
            g[0].top + s(29),
        );
        d.fill(tr, BG);
        d.text_left(tr, T_TITLE, fonts.card, TEXT);

        // 勾选框（13x13，原生蓝）
        let row = rect(g[1].left, g[1].top, g[1].left + s(20) + tw_chk + s(4), g[1].top + s(20));
        d.fill(row, BG);
        let cb = rect(row.left, row.top + s(4), row.left + s(13), row.top + s(17));
        if self.en {
            d.round_rect(cb, 2, (0, 95, 184), None);
            let (x, y) = (cb.left, cb.top);
            d.line(x + s(3), y + s(7), x + s(6), y + s(10), (255, 255, 255));
            d.line(x + s(3), y + s(8), x + s(6), y + s(11), (255, 255, 255));
            d.line(x + s(6), y + s(10), x + s(10), y + s(4), (255, 255, 255));
            d.line(x + s(7), y + s(10), x + s(10), y + s(5), (255, 255, 255));
        } else {
            d.round_rect(cb, 2, (255, 255, 255), Some((170, 170, 176)));
        }
        d.text_left(rect(row.left + s(20), row.top, row.right, row.bottom), T_CHK, fonts.ui, TEXT);

        // 「最小间隔（毫秒）：」
        let lr = rect(g[2].left, g[2].top, g[2].left + tw_lbl + s(4), g[2].top + s(20));
        d.fill(lr, BG);
        d.text_left(lr, T_LBL, fonts.ui, TEXT);

        // 数字框（居中）
        ui::paint_field(d, g[3], false, false, self.dpi);
        d.text_center(g[3], &self.iv.to_string(), fonts.ui, TEXT);

        // 范围提示
        let rr = rect(g[4].left, g[4].top, g[4].left + tw_range + s(4), g[4].top + s(20));
        d.fill(rr, BG);
        d.text_left(rr, T_RANGE, fonts.hint, SUB);

        // 状态（右上）
        let cw = self.cw();
        let st_r = self.rw(cw - self.sc(268), 32, self.sc(252), 22);
        d.fill(st_r, BG);
        if self.cur_en {
            d.text_left(st_r, &format!("当前：启用 · {} ms", self.cur_iv), fonts.ui, GREEN);
        } else {
            d.text_left(st_r, &format!("当前：关闭 · {} ms", self.cur_iv), fonts.ui, TERT);
        }

        // trackbar
        self.paint_track(d);

        // 恢复推荐（白底描边 + Sym 字体，避免 ↺ 变成豆腐块）
        let br = g[6];
        // 注意：gdi::text 传空串会让 DrawTextW 的 cchText=0（当作 NUL 结尾字符串）→ 读野指针崩溃，
        // 所以按钮 label 给一个空格占位，文字我们自己用 Sym 字体画
        let b = Self::btn(br, " ", ui::BTN_PLAIN, ID_RESET);
        ui::paint_btn(d, &b, &fonts, self.dpi, self.hover == ID_RESET, self.down == ID_RESET);
        d.text_center(br, T_RESET, fonts.sym, TEXT);

        // 推荐说明（整块灰底）
        let rec = self.rw(18, 158, cw - self.sc(36), 40);
        d.fill(rec, BG);
        d.text_wrap(
            rec,
            "推荐 30 ms：人类最快打字约 300 ms/键、反应时间约 150 ms， 30 ms\n远在人类极限之下，只拦键盘抖动与手滑连击；点 ↺ 恢复推荐。",
            fonts.hint,
            REC_BLUE,
        );

        // 保存
        let b = Self::btn(g[7], T_SAVE, ui::BTN_PRIMARY, ID_SAVE);
        ui::paint_btn(d, &b, &fonts, self.dpi, self.hover == ID_SAVE, self.down == ID_SAVE);

        d.pop_clip();
    }

    fn on_mouse_move(&mut self, x: i32, y: i32, _ctx: &mut Ctx) {
        let g = self.geo();
        let cw = self.cw();
        let mut hov = 0u32;
        if ui::hit(rect(g[1].left, g[1].top, g[1].left + self.sc(260), g[1].top + self.sc(20)), x, y) {
            hov = ID_CHK;
        } else if ui::hit(g[6], x, y) {
            hov = ID_RESET;
        } else if ui::hit(g[7], x, y) {
            hov = ID_SAVE;
        } else if ui::hit(rect(self.track().left, self.track().top, self.track().right, self.track().bottom), x, y) {
            hov = ID_TRK;
        } else if ui::hit(g[3], x, y) {
            hov = ID_FIELD;
        }
        let _ = cw;
        if self.dragging {
            self.set_from_x(x);
        }
        if hov != self.hover {
            self.hover = hov;
            self.inv();
        }
    }

    fn on_lbutton_down(&mut self, x: i32, y: i32, ctx: &mut Ctx) -> bool {
        let g = self.geo();
        if ui::hit(rect(g[1].left, g[1].top, g[1].left + self.sc(260), g[1].top + self.sc(20)), x, y) {
            self.en = !self.en;
            self.down = ID_CHK;
            ctx.set_status("已切换「启用防误触」，点「保存」后生效", true);
            self.inv();
            return true;
        }
        if ui::hit(g[6], x, y) {
            self.down = ID_RESET;
            self.en = true;
            self.iv = data::MI_DEFAULT;
            ctx.set_status(format!("已恢复推荐：启用 · {} ms（点保存生效）", data::MI_DEFAULT), true);
            self.inv();
            return true;
        }
        if ui::hit(g[7], x, y) {
            self.down = ID_SAVE;
            self.save(ctx);
            return true;
        }
        let tr = self.track();
        if ui::hit(rect(tr.left, tr.top, tr.right, tr.bottom), x, y) {
            self.down = ID_TRK;
            self.dragging = true;
            self.set_from_x(x);
            return true;
        }
        false
    }

    fn on_lbutton_up(&mut self, _x: i32, _y: i32, _ctx: &mut Ctx) {
        self.dragging = false;
        if self.down != 0 {
            self.down = 0;
            self.inv();
        }
    }
}

impl AntiMissPage {
    /// 按鼠标 x 反算间隔值（吸附到 1 ms）
    fn set_from_x(&mut self, x: i32) {
        let (x1, x2) = self.ticks();
        if x2 <= x1 {
            return;
        }
        let f = ((x - x1) as f32 / (x2 - x1) as f32).clamp(0.0, 1.0);
        let v = data::MI_MIN + (f * (data::MI_MAX - data::MI_MIN) as f32).round() as i32;
        let v = v.clamp(data::MI_MIN, data::MI_MAX);
        if v != self.iv {
            self.iv = v;
            self.inv();
        }
    }
}
