// dlg.rs —— Apple 风格模态对话框（替代 C# 的 AppleDialog）
#![allow(dead_code)]
use crate::gdi::{make_font, rect, Draw};
use crate::pages::ui::{self, Btn, BTN_PLAIN, BTN_PRIMARY};
use crate::theme::*;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct FieldSpec {
    pub label: String,
    pub value: String,
    pub multi: bool,
}

impl FieldSpec {
    pub fn new(label: &str, value: &str) -> FieldSpec {
        FieldSpec { label: label.to_string(), value: value.to_string(), multi: false }
    }
    pub fn multiline(mut self) -> FieldSpec {
        self.multi = true;
        self
    }
}

struct Dlg {
    hwnd: HWND,
    owner: HWND,
    dpi: i32,
    width: i32,
    message: String,
    fields: Vec<FieldSpec>,
    edits: Vec<HWND>,
    ok: Btn,
    cancel: Option<Btn>,
    hover: i32,
    down: i32,
    err: String,
    require_first: bool,
    done: bool,
    /// 确认类对话框（无输入框）：主按钮用红色（与 C# AppleDialog 的 kind=Danger 一致）
    danger: bool,
    result_ok: bool,
}

static mut DLG: *mut Dlg = std::ptr::null_mut();

fn dlg() -> &'static mut Dlg {
    unsafe { &mut *DLG }
}

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn make_edit(parent: HWND, dpi: i32, r: RECT, text: &str, multi: bool) -> HWND {
    let mut style: u32 = 0x4000_0000 | 0x1000_0000 | 0x0001_0000 | 0x0000_0080; // CHILD|VISIBLE|TABSTOP|ES_AUTOHSCROLL
    if multi {
        style = 0x4000_0000 | 0x1000_0000 | 0x0001_0000 | 0x0000_0044 | 0x0000_1000 | 0x0020_0000;
        // ES_MULTILINE|ES_AUTOVSCROLL|ES_WANTRETURN|WS_VSCROLL
    }
    unsafe {
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            PCWSTR(wide(text).as_ptr()),
            WINDOW_STYLE(style),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            Some(parent),
            None,
            Some(GetModuleHandleW(None).unwrap().into()),
            None,
        )
        .unwrap_or_default();
        let f = make_font(ui::sc(12, dpi), false, "Microsoft YaHei UI");
        SendMessageW(h, 0x0030, Some(WPARAM(f.0 as usize)), Some(LPARAM(1))); // WM_SETFONT
        h
    }
}

fn edit_text(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h);
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (n + 2) as usize];
        let got = GetWindowTextW(h, &mut buf);
        String::from_utf16_lossy(&buf[..got as usize])
    }
}

fn measure_msg(msg: &str, dpi: i32, w: i32) -> i32 {
    if msg.is_empty() {
        return 0;
    }
    unsafe {
        let hdc = GetDC(None);
        let f = make_font(ui::sc(12, dpi), false, "Microsoft YaHei UI");
        let of = SelectObject(hdc, f.into());
        let mut buf = wide(msg);
        let mut r = rect(0, 0, w, 0);
        DrawTextW(hdc, &mut buf, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(hdc, of);
        let _ = DeleteObject(f.into());
        ReleaseDC(None, hdc);
        (r.bottom - r.top).max(18)
    }
}

fn hit_test(d: &Dlg, x: i32, y: i32) -> i32 {
    if d.ok.hit(x, y) && d.ok.enabled {
        return d.ok.id as i32;
    }
    if let Some(c) = &d.cancel {
        if c.hit(x, y) {
            return c.id as i32;
        }
    }
    -1
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lp.0 as *const CREATESTRUCTW);
            DLG = cs.lpCreateParams as *mut Dlg;
            dlg().hwnd = hwnd;
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            unsafe {
                SetBkColor(HDC(wp.0 as *mut _), COLORREF(0x00FF_FFFF));
            }
            LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
        }
        WM_PAINT => {
            let d = dlg();
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let w = d.width;
            let h = client_h(hwnd);
            let mdc = CreateCompatibleDC(Some(hdc));
            let bmp = CreateCompatibleBitmap(hdc, w.max(1), h.max(1));
            let ob = SelectObject(mdc, bmp.into());
            let dr = Draw::new(mdc);
            let fonts = crate::Fonts::new(d.dpi);
            dr.fill(rect(0, 0, w, h), (255, 255, 255));
            let mut y = ui::sc(18, d.dpi);
            if !d.message.is_empty() {
                let mw = w - ui::sc(36, d.dpi);
                let mh = measure_msg(&d.message, d.dpi, mw);
                ui::text_para(&dr, rect(ui::sc(18, d.dpi), y, w - ui::sc(18, d.dpi), y + mh), &d.message, fonts.ui, TEXT);
                y += mh + ui::sc(10, d.dpi);
            }
            for i in 0..d.fields.len() {
                let f = &d.fields[i];
                if !f.label.is_empty() {
                    dr.text_left(
                        rect(ui::sc(18, d.dpi), y, w - ui::sc(18, d.dpi), y + ui::sc(16, d.dpi)),
                        &f.label,
                        fonts.hint,
                        SUB,
                    );
                    y += ui::sc(18, d.dpi);
                }
                let fh = if f.multi { ui::sc(88, d.dpi) } else { ui::sc(30, d.dpi) };
                let rr = rect(ui::sc(18, d.dpi), y, w - ui::sc(18, d.dpi), y + fh);
                ui::paint_field(&dr, rr, false, false, d.dpi);
                y += fh + ui::sc(10, d.dpi);
            }
            if !d.err.is_empty() {
                dr.text_left(rect(ui::sc(18, d.dpi), y, w, y + ui::sc(16, d.dpi)), &d.err, fonts.hint, DANGER);
            }
            let ok_kind = if d.danger { ui::BTN_DANGER } else { d.ok.kind };
            let mut ok_btn = d.ok.clone();
            ok_btn.kind = ok_kind;
            ui::paint_btn(&dr, &ok_btn, &fonts, d.dpi, d.hover == d.ok.id as i32, d.down == d.ok.id as i32);
            if let Some(c) = &d.cancel {
                ui::paint_btn(&dr, c, &fonts, d.dpi, d.hover == c.id as i32, d.down == c.id as i32);
            }
            let _ = windows::Win32::Graphics::Gdi::BitBlt(hdc, 0, 0, w, h, Some(mdc), 0, 0, SRCCOPY);
            SelectObject(mdc, ob);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mdc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lp.0 & 0xffff) as i16 as i32;
            let y = ((lp.0 >> 16) & 0xffff) as i16 as i32;
            let d = dlg();
            let h = hit_test(d, x, y);
            if h != d.hover {
                d.hover = h;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lp.0 & 0xffff) as i16 as i32;
            let y = ((lp.0 >> 16) & 0xffff) as i16 as i32;
            let d = dlg();
            d.down = hit_test(d, x, y);
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lp.0 & 0xffff) as i16 as i32;
            let y = ((lp.0 >> 16) & 0xffff) as i16 as i32;
            let d = dlg();
            let id = hit_test(d, x, y);
            d.down = -1;
            let ok_id = d.ok.id as i32;
            let cancel_id = d.cancel.as_ref().map(|c| c.id as i32).unwrap_or(-1);
            if id == ok_id {
                if d.require_first && !d.fields.is_empty() && edit_text(d.edits[0]).trim().is_empty() {
                    d.err = "这一项不能为空。".into();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                } else {
                    d.result_ok = true;
                    d.done = true;
                }
            } else if id == cancel_id && id >= 0 {
                d.done = true;
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            dlg().done = true;
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn client_h(hwnd: HWND) -> i32 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    r.bottom
}

pub fn show(
    owner: HWND,
    dpi: i32,
    title: &str,
    message: &str,
    fields: &[FieldSpec],
    ok_text: &str,
    with_cancel: bool,
) -> Option<Vec<String>> {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap();
        let cls = w!("VMenuRsDialog");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: cls,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let width = ui::sc(470, dpi);
        let mw = width - ui::sc(36, dpi);
        let msg_h = measure_msg(message, dpi, mw);
        let mut h = ui::sc(18, dpi);
        if msg_h > 0 {
            h += msg_h + ui::sc(10, dpi);
        }
        for f in fields {
            if !f.label.is_empty() {
                h += ui::sc(18, dpi);
            }
            h += if f.multi { ui::sc(88, dpi) } else { ui::sc(30, dpi) } + ui::sc(10, dpi);
        }
        if fields.is_empty() {
            h += 0;
        }
        let btn_y = h + ui::sc(6, dpi);
        let total_h = btn_y + ui::sc(30, dpi) + ui::sc(18, dpi);

        let mut st = Box::new(Dlg {
            hwnd: HWND::default(),
            owner,
            dpi,
            width,
            message: message.to_string(),
            fields: fields.to_vec_fallback(),
            edits: Vec::new(),
            ok: Btn::new(ok_text, BTN_PRIMARY, width - ui::sc(18, dpi) - ui::sc(86, dpi), btn_y, ui::sc(86, dpi), ui::sc(30, dpi), 1),
            cancel: if with_cancel {
                Some(Btn::new("取消", BTN_PLAIN, width - ui::sc(18, dpi) - ui::sc(86, dpi) * 2 - ui::sc(8, dpi), btn_y, ui::sc(86, dpi), ui::sc(30, dpi), 2))
            } else {
                None
            },
            hover: -1,
            down: -1,
            err: String::new(),
            require_first: !fields.is_empty(),
            done: false,
            danger: fields.is_empty(),
            result_ok: false,
        });
        let raw = &mut *st as *mut Dlg;

        let mut cr = rect(0, 0, width, total_h);
        let _ = AdjustWindowRectEx(&mut cr, WS_CAPTION | WS_SYSMENU, false, WINDOW_EX_STYLE::default());
        let outer_w = cr.right - cr.left;
        let outer_h = cr.bottom - cr.top;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            cls,
            PCWSTR(wide(title).as_ptr()),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            outer_w,
            outer_h,
            Some(owner),
            None,
            Some(hinst.into()),
            Some(raw as *const core::ffi::c_void),
        )
        .unwrap();

        // 建 EDIT 子控件
        let mut y = ui::sc(18, dpi);
        if msg_h > 0 {
            y += msg_h + ui::sc(10, dpi);
        }
        for f in st.fields.clone() {
            if !f.label.is_empty() {
                y += ui::sc(18, dpi);
            }
            let fh = if f.multi { ui::sc(88, dpi) } else { ui::sc(30, dpi) };
            let pad = ui::sc(7, dpi);
            let er = rect(ui::sc(18, dpi) + pad, y + pad, width - ui::sc(18, dpi) - pad, y + fh - pad);
            let e = make_edit(hwnd, dpi, er, &f.value.replace('\n', "\r\n"), f.multi);
            st.edits.push(e);
            y += fh + ui::sc(10, dpi);
        }

        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        if let Some(e) = st.edits.first() {
            let _ = SetFocus(Some(*e));
        }

        let mut msg = MSG::default();
        while !st.done {
            let gm = GetMessageW(&mut msg, None, 0, 0);
            if gm.0 == 0 || gm.0 == -1 {
                break;
            }
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }

        let vals: Vec<String> = st.edits.iter().map(|e| edit_text(*e)).collect();
        let ok = st.result_ok;
        let _ = DestroyWindow(hwnd);
        let _ = EnableWindow(owner, true);
        let _ = SetForegroundWindow(owner);
        drop(st);
        DLG = std::ptr::null_mut();
        if ok { Some(vals) } else { None }
    }
}

trait CloneFields {
    fn to_vec_fallback(&self) -> Vec<FieldSpec>;
}

impl CloneFields for [FieldSpec] {
    fn to_vec_fallback(&self) -> Vec<FieldSpec> {
        self.iter()
            .map(|f| FieldSpec { label: f.label.clone(), value: f.value.clone(), multi: f.multi })
            .collect()
    }
}