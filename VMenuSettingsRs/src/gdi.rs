// GDI 绘制助手
#![allow(dead_code)]
use crate::theme::{colorref, Rgb};
use windows::core::PCWSTR;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;

pub struct Draw {
    pub hdc: HDC,
}

pub fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}

impl Draw {
    pub fn new(hdc: HDC) -> Self {
        unsafe {
            SetBkMode(hdc, TRANSPARENT);
        }
        Self { hdc }
    }

    pub fn fill(&self, r: RECT, c: Rgb) {
        unsafe {
            let br = CreateSolidBrush(colorref(c));
            FillRect(self.hdc, &r, br);
            let _ = DeleteObject(br.into());
        }
    }

    pub fn hline(&self, x1: i32, x2: i32, y: i32, c: Rgb) {
        self.fill(rect(x1, y, x2, y + 1), c);
    }

    pub fn vline(&self, x: i32, y1: i32, y2: i32, c: Rgb) {
        self.fill(rect(x, y1, x + 1, y2), c);
    }

    /// 圆角矩形填充 + 描边
    pub fn round_rect(&self, r: RECT, radius: i32, fill: Rgb, stroke: Option<Rgb>) {
        unsafe {
            let br = if fill == (255, 255, 255) { GetStockObject(WHITE_BRUSH) } else { CreateSolidBrush(colorref(fill)).into() };
            let pen = match stroke {
                Some(c) => CreatePen(PS_SOLID, 1, colorref(c)),
                None => CreatePen(PS_NULL, 0, colorref(fill)),
            };
            let ob = SelectObject(self.hdc, br);
            let op = SelectObject(self.hdc, pen.into());
            let _ = RoundRect(self.hdc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
            SelectObject(self.hdc, ob);
            SelectObject(self.hdc, op);
            if fill != (255, 255, 255) {
                let _ = DeleteObject(br);
            }
            let _ = DeleteObject(pen.into());
        }
    }

    pub fn ellipse(&self, r: RECT, fill: Rgb) {
        unsafe {
            let br = CreateSolidBrush(colorref(fill));
            let ob = SelectObject(self.hdc, br.into());
            let op = SelectObject(self.hdc, GetStockObject(NULL_PEN));
            let _ = Ellipse(self.hdc, r.left, r.top, r.right, r.bottom);
            SelectObject(self.hdc, ob);
            SelectObject(self.hdc, op);
            let _ = DeleteObject(br.into());
        }
    }

    /// 实心圆（半径 r，圆心 cx,cy）
    pub fn dot(&self, cx: i32, cy: i32, rad: i32, fill: Rgb) {
        self.ellipse(rect(cx - rad, cy - rad, cx + rad, cy + rad), fill);
    }

    pub fn line(&self, x1: i32, y1: i32, x2: i32, y2: i32, c: Rgb) {
        unsafe {
            let pen = CreatePen(PS_SOLID, 1, colorref(c));
            let op = SelectObject(self.hdc, pen.into());
            let _ = MoveToEx(self.hdc, x1, y1, None);
            let _ = LineTo(self.hdc, x2, y2);
            SelectObject(self.hdc, op);
            let _ = DeleteObject(pen.into());
        }
    }

    pub fn text(&self, r: RECT, s: &str, font: HFONT, c: Rgb, flags: DRAW_TEXT_FORMAT) -> i32 {
        // 空串必须提前返回：DrawTextW 收到长度为 0 的 &mut vec![] 会让进程直接崩（0xC000041D）
        if s.is_empty() {
            return 0;
        }
        unsafe {
            let of = SelectObject(self.hdc, font.into());
            SetTextColor(self.hdc, colorref(c));
            let mut rc = r;
            let mut w: Vec<u16> = s.encode_utf16().collect();
            let n = DrawTextW(self.hdc, &mut w, &mut rc, flags);
            SelectObject(self.hdc, of);
            n
        }
    }

    /// 单行，垂直居中
    pub fn text_left(&self, r: RECT, s: &str, font: HFONT, c: Rgb) {
        self.text(r, s, font, c, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
    }

    pub fn text_right(&self, r: RECT, s: &str, font: HFONT, c: Rgb) {
        self.text(r, s, font, c, DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
    }

    pub fn text_center(&self, r: RECT, s: &str, font: HFONT, c: Rgb) {
        self.text(r, s, font, c, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
    }

    /// 自动换行（中文按字切）
    pub fn text_wrap(&self, r: RECT, s: &str, font: HFONT, c: Rgb) -> i32 {
        self.text(r, s, font, c, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX)
    }

    /// 文本宽度
    pub fn text_width(&self, s: &str, font: HFONT) -> i32 {
        unsafe {
            let of = SelectObject(self.hdc, font.into());
            let mut sz = windows::Win32::Foundation::SIZE::default();
            let mut w: Vec<u16> = s.encode_utf16().collect();
            let _ = GetTextExtentPoint32W(self.hdc, &w, &mut sz);
            SelectObject(self.hdc, of);
            w.clear();
            sz.cx
        }
    }

    pub fn push_clip(&self, r: RECT) {
        unsafe {
            let _ = IntersectClipRect(self.hdc, r.left, r.top, r.right, r.bottom);
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            let _ = SelectClipRgn(self.hdc, None);
        }
    }
}

pub fn make_font(px: i32, bold: bool, face: &str) -> HFONT {
    let mut name: Vec<u16> = face.encode_utf16().collect();
    name.push(0);
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            if bold { 700 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(name.as_ptr()),
        )
    }
}