// ui.rs —— 自绘控件工具箱（对应 C# Ui.cs 的视觉）
#![allow(dead_code)]
use crate::gdi::{rect, Draw};
use crate::theme::*;
use crate::Fonts;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK, HFONT,
};


pub const BTN_PLAIN: u8 = 0;
pub const BTN_PRIMARY: u8 = 1;
pub const BTN_DANGER: u8 = 2;
pub const BTN_DANGER_OUTLINE: u8 = 3;

pub const ROW_H: i32 = 24;
pub const INFO_H: i32 = 42;

pub fn sc(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}

/// 内容坐标 → 客户区坐标（含滚动偏移）
pub fn ofs(r: RECT, vp: RECT, scroll: i32) -> RECT {
    RECT {
        left: r.left + vp.left,
        top: r.top + vp.top - scroll,
        right: r.right + vp.left,
        bottom: r.bottom + vp.top - scroll,
    }
}

pub fn hit(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[derive(Clone)]
pub struct Btn {
    pub r: RECT,
    pub label: String,
    pub kind: u8,
    pub id: u32,
    pub enabled: bool,
}

impl Btn {
    pub fn new(label: &str, kind: u8, x: i32, y: i32, w: i32, h: i32, id: u32) -> Btn {
        Btn { r: rect(x, y, x + w, y + h), label: label.to_string(), kind, id, enabled: true }
    }
    pub fn hit(&self, x: i32, y: i32) -> bool {
        hit(self.r, x, y)
    }
}

pub fn paint_btn(d: &Draw, b: &Btn, fonts: &Fonts, dpi: i32, hover: bool, down: bool) {
    let r = b.r;
    let (fill, stroke, tc): (Rgb, Option<Rgb>, Rgb) = if !b.enabled {
        (DIS_FILL, None, DIS_TEXT)
    } else {
        match b.kind {
            BTN_PRIMARY => (
                if down { ACCENT_P } else if hover { ACCENT_H } else { ACCENT },
                None,
                (255, 255, 255),
            ),
            BTN_DANGER => (
                if down { DANGER_P } else if hover { DANGER_H } else { DANGER },
                None,
                (255, 255, 255),
            ),
            BTN_DANGER_OUTLINE => (
                if down { DANGER_TINT_H } else if hover { DANGER_TINT } else { (255, 255, 255) },
                Some(if down { DANGER_P } else { DANGER }),
                DANGER,
            ),
            _ => (
                if down { BTN_PRESS } else if hover { BTN_HOVER } else { (255, 255, 255) },
                Some(if down || hover { BTN_B_H } else { BTN_B }),
                TEXT,
            ),
        }
    };
    d.round_rect(r, sc(8, dpi), fill, stroke);
    let tr = rect(r.left + sc(4, dpi), r.top, r.right - sc(4, dpi), r.bottom - sc(1, dpi));
    d.text_center(tr, &b.label, fonts.ui, tc);
}

/// 白色圆角卡片（1px 投影 + 加深描边）
pub fn card(d: &Draw, r: RECT, dpi: i32) {
    let radius = sc(10, dpi);
    let shadow = rect(r.left, r.top + sc(1, dpi), r.right - sc(1, dpi), r.bottom);
    // 投影：只描一圈极淡的边
    d.round_rect(shadow, radius, (255, 255, 255), Some(CARD_SHADOW));
    d.round_rect(r, radius, (255, 255, 255), Some(CARD_STROKE));
}

/// 卡片 + 标题（标题画在左上，内容区从 y+sc(40) 开始）
pub fn card_titled(d: &Draw, r: RECT, title: &str, title_color: Rgb, fonts: &Fonts, dpi: i32) {
    card(d, r, dpi);
    d.text_left(
        rect(r.left + sc(16, dpi), r.top + sc(10, dpi), r.right, r.top + sc(32, dpi)),
        title,
        fonts.card,
        title_color,
    );
}

/// 勾选框（16x16 圆角 4，选中蓝底白勾）
pub fn check_box(x: i32, y: i32, dpi: i32) -> RECT {
    let s = sc(16, dpi);
    rect(x, y, x + s, y + s)
}

pub fn paint_check(d: &Draw, cb: RECT, checked: bool, hover: bool, fonts: &Fonts) {
    if checked {
        d.round_rect(cb, sc(4, 0) + 2, ACCENT, None);
        d.text_center(cb, "✓", fonts.sym, (255, 255, 255));
    } else {
        d.round_rect(cb, 2, (255, 255, 255), Some(if hover { BTN_B_H } else { F_BORDER }));
    }
}

/// 输入框外框（内部是真 EDIT 子控件，这里只画底）
pub fn paint_field(d: &Draw, r: RECT, focused: bool, readonly: bool, dpi: i32) {
    let fill = if readonly { BTN_HOVER } else { (255, 255, 255) };
    d.round_rect(r, sc(8, dpi), fill, Some(if focused { ACCENT } else { F_BORDER }));
}

/// 进度条 / 滑杆
pub fn paint_track(d: &Draw, r: RECT, frac: f32, dpi: i32) {
    let cy = (r.top + r.bottom) / 2;
    let th = sc(4, dpi).max(2);
    let track = rect(r.left, cy - th / 2, r.right, cy + th / 2);
    d.fill(track, (229, 229, 234));
    let tx = r.left + ((r.right - r.left) as f32 * frac.clamp(0.0, 1.0)) as i32;
    if tx > r.left {
        d.fill(rect(r.left, cy - th / 2, tx, cy + th / 2), ACCENT);
    }
    // 拇指
    let hw = sc(7, dpi);
    let hh = sc(9, dpi);
    d.round_rect(rect(tx - hw, cy - hh, tx + hw, cy + hh), sc(4, dpi), ACCENT, None);
}

/// 右侧细滚动条指示
pub fn paint_scroll(d: &Draw, area: RECT, content_h: i32, scroll: i32, dpi: i32) {
    let view_h = area.bottom - area.top;
    if content_h <= view_h || view_h <= 0 {
        return;
    }
    let w = sc(3, dpi).max(2);
    let x = area.right - w;
    d.fill(rect(x, area.top, x + w, area.bottom), (238, 238, 242));
    let ratio = view_h as f32 / content_h as f32;
    let thumb_h = ((view_h as f32) * ratio) as i32;
    let max_scroll = (content_h - view_h) as f32;
    let t = if max_scroll > 0.0 { (scroll as f32 / max_scroll).clamp(0.0, 1.0) } else { 0.0 };
    let ty = area.top + (((view_h - thumb_h) as f32) * t) as i32;
    d.fill(rect(x, ty, x + w, ty + thumb_h), (193, 193, 200));
}

/// 文本切片（按像素宽度截断，尾部加省略号）
pub fn ellipsize(d: &Draw, s: &str, font: HFONT, max_w: i32) -> String {
    if max_w <= 0 {
        return String::new();
    }
    if d.text_width(s, font) <= max_w {
        return s.to_string();
    }
    let ell = "…";
    let ew = d.text_width(ell, font);
    let mut out = String::new();
    let mut w = 0;
    for ch in s.chars() {
        let cw = d.text_width(&ch.to_string(), font);
        if w + cw + ew > max_w {
            break;
        }
        w += cw;
        out.push(ch);
    }
    out.push_str(ell);
    out
}

pub const TF_LEFT: u32 = 0;
pub const TF_RIGHT: u32 = 1;
pub const TF_CENTER: u32 = 2;

pub fn text_cell(d: &Draw, r: RECT, s: &str, font: HFONT, c: Rgb, align: u32) {
    let t = ellipsize(d, s, font, (r.right - r.left).max(0));
    let flags = match align {
        TF_RIGHT => DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        TF_CENTER => DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        _ => DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    };
    d.text(r, &t, font, c, flags);
}

/// 多行说明文字
pub fn text_para(d: &Draw, r: RECT, s: &str, font: HFONT, c: Rgb) -> i32 {
    d.text(r, s, font, c, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX)
}

/// 列表：表头 + 隔行底色 + 选中高亮
pub struct ListView {
    pub rows: Vec<Vec<String>>,
    pub cols: Vec<i32>, // 相对宽度（会按可用宽度等比缩放）
    pub headers: Vec<String>,
    pub sel: Vec<usize>,
    pub scroll: i32,
    pub area: RECT,
    pub single: bool,
    pub row_h: i32,
}

impl ListView {
    pub fn new(headers: &[&str], cols: &[i32], single: bool, row_h: i32) -> ListView {
        ListView {
            rows: Vec::new(),
            cols: cols.to_vec(),
            headers: headers.iter().map(|s| s.to_string()).collect(),
            sel: Vec::new(),
            scroll: 0,
            area: RECT::default(),
            single,
            row_h,
        }
    }

    pub fn header_h(&self, dpi: i32) -> i32 {
        sc(22, dpi)
    }

    pub fn col_x(&self, i: usize, dpi: i32) -> i32 {
        let total: i32 = self.cols.iter().sum();
        let avail = (self.area.right - self.area.left).max(1);
        let mut x = self.area.left;
        for k in 0..i {
            x += self.cols[k] * avail / total.max(1);
        }
        let _ = dpi;
        x
    }

    pub fn col_w(&self, i: usize) -> i32 {
        let total: i32 = self.cols.iter().sum();
        let avail = (self.area.right - self.area.left).max(1);
        self.cols[i] * avail / total.max(1)
    }

    pub fn content_h(&self, dpi: i32) -> i32 {
        self.header_h(dpi) + self.rows.len() as i32 * sc(self.row_h, dpi)
    }

    pub fn max_scroll(&self, dpi: i32) -> i32 {
        (self.content_h(dpi) - (self.area.bottom - self.area.top)).max(0)
    }

    pub fn paint(&self, d: &Draw, fonts: &Fonts, dpi: i32) {
        let a = self.area;
        if a.right - a.left < 8 || a.bottom - a.top < 8 {
            return;
        }
        d.push_clip(a);
        d.fill(a, (255, 255, 255));
        // 表头
        let hh = self.header_h(dpi);
        let hdr = rect(a.left, a.top, a.right, a.top + hh);
        for (i, h) in self.headers.iter().enumerate() {
            let x = self.col_x(i, dpi);
            let w = self.col_w(i);
            let pad = if i == 0 { sc(8, dpi) } else { sc(10, dpi) };
            text_cell(d, rect(x + pad, hdr.top, x + w - sc(4, dpi), hdr.bottom), h, fonts.hint, SUB, TF_LEFT);
        }
        d.hline(a.left, a.right, hdr.bottom - 1, STROKE);
        // 行
        let rh = sc(self.row_h, dpi);
        let y0 = a.top + hh - self.scroll;
        for (ri, row) in self.rows.iter().enumerate() {
            let ry = y0 + ri as i32 * rh;
            if ry + rh <= a.top + hh || ry >= a.bottom {
                continue;
            }
            let rr = rect(a.left, ry, a.right, ry + rh);
            let selected = self.sel.contains(&ri);
            if selected {
                d.fill(rr, SEL_ROW);
            } else if ri % 2 == 1 {
                d.fill(rr, ALT_ROW);
            }
            for (i, cell) in row.iter().enumerate() {
                if i >= self.cols.len() {
                    break;
                }
                let x = self.col_x(i, dpi);
                let w = self.col_w(i);
                let pad = if i == 0 { sc(8, dpi) } else { sc(10, dpi) };
                text_cell(d, rect(x + pad, rr.top, x + w - sc(4, dpi), rr.bottom), cell, fonts.ui, TEXT, TF_LEFT);
            }
        }
        if self.rows.is_empty() {
            let r = rect(a.left, a.top + hh, a.right, a.top + hh + rh * 5);
            d.text_center(r, "（空）", fonts.ui, TERT);
        }
        d.pop_clip();
        paint_scroll(d, rect(a.left, a.top + hh, a.right, a.bottom), self.content_h(dpi) - hh, self.scroll, dpi);
    }

    /// 命中行号（内容坐标）
    pub fn row_at(&self, x: i32, y: i32, dpi: i32) -> Option<usize> {
        if !hit(self.area, x, y) {
            return None;
        }
        let hh = self.header_h(dpi);
        if y < self.area.top + hh {
            return None;
        }
        let rh = sc(self.row_h, dpi);
        let idx = (y - (self.area.top + hh) + self.scroll) / rh;
        if idx >= 0 && (idx as usize) < self.rows.len() {
            Some(idx as usize)
        } else {
            None
        }
    }

    pub fn click(&mut self, x: i32, y: i32, dpi: i32) -> Option<usize> {
        let i = self.row_at(x, y, dpi)?;
        if self.single {
            self.sel = vec![i];
        } else if let Some(p) = self.sel.iter().position(|&v| v == i) {
            self.sel.remove(p);
        } else {
            self.sel.push(i);
        }
        Some(i)
    }

    pub fn wheel(&mut self, delta: i32, dpi: i32) -> bool {
        let step = if delta > 0 { -1 } else { 1 } * sc(60, dpi);
        let ns = (self.scroll + step).clamp(0, self.max_scroll(dpi));
        let changed = ns != self.scroll;
        self.scroll = ns;
        changed
    }

    pub fn first_sel(&self) -> Option<usize> {
        self.sel.first().copied()
    }
}