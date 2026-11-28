// 主题常量：与 C# Ui.cs 的 Theme 一一对应
#![allow(dead_code)]

use windows::Win32::Foundation::COLORREF;

pub type Rgb = (u8, u8, u8);

pub const BG: Rgb = (245, 245, 247);
pub const CARD: Rgb = (255, 255, 255);
pub const STROKE: Rgb = (227, 227, 232);
pub const TEXT: Rgb = (29, 29, 31);
pub const SUB: Rgb = (110, 110, 115);
pub const TERT: Rgb = (161, 161, 166);
pub const ACCENT: Rgb = (0, 122, 255);
pub const ACCENT_H: Rgb = (30, 140, 255);
pub const ACCENT_P: Rgb = (0, 102, 225);
pub const DANGER: Rgb = (255, 59, 48);
pub const DANGER_H: Rgb = (255, 69, 58);
pub const DANGER_P: Rgb = (215, 0, 21);
pub const REC_BLUE: Rgb = (0, 113, 227);
pub const DANGER_TINT: Rgb = (255, 242, 241);
pub const DANGER_TINT_H: Rgb = (255, 229, 227);
pub const GREEN: Rgb = (52, 199, 89);
pub const OK_TEXT: Rgb = (34, 148, 66);
pub const SEL_ROW: Rgb = (214, 233, 255);
pub const ALT_ROW: Rgb = (247, 247, 249);
pub const F_BORDER: Rgb = (210, 210, 215);
pub const BTN_B: Rgb = (217, 217, 222);
pub const BTN_B_H: Rgb = (199, 199, 204);
pub const BTN_HOVER: Rgb = (250, 250, 251);
pub const BTN_PRESS: Rgb = (232, 232, 237);
pub const TAB_PILL: Rgb = (216, 216, 221);
pub const TAB_HOVER_BG: Rgb = (235, 235, 240);
pub const CARD_STROKE: Rgb = (222, 222, 228);
pub const CARD_SHADOW: Rgb = (238, 238, 242);
pub const WARN: Rgb = (255, 149, 0);
pub const DIS_FILL: Rgb = (233, 233, 236);
pub const DIS_TEXT: Rgb = (174, 174, 178);
pub const BADGE_BG: Rgb = (232, 241, 255);
pub const BADGE_BD: Rgb = (187, 217, 255);

pub fn colorref(c: Rgb) -> COLORREF {
    COLORREF((c.2 as u32) << 16 | (c.1 as u32) << 8 | c.0 as u32)
}

/// 线性混合（模拟半透明覆盖），t=0 取 a，t=1 取 b
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

// 字号（像素，96DPI 基准；运行时按 DPI 缩放）
pub const F_UI: i32 = 12; // 9pt
pub const F_HINT: i32 = 11; // 8.5pt
pub const F_CARD: i32 = 14; // 10.5pt bold
pub const F_PAGE: i32 = 15; // 11pt bold
pub const F_TAB: i32 = 12; // 9pt bold