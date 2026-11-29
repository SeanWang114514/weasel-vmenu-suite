// pages — 页面框架：Page trait + Ctx（页面与主框架之间唯一的交互面）
//
// 每个页面自己持有一份字体句柄（HFONT 是 Copy 的），paint 时不需要再借 App。
// 需要状态条文案 / 切页 / 关窗口时，写 Ctx 的字段即可，框架在事件返回后合并。

pub mod ui;
pub mod dlg;
pub mod data;
pub mod clipboard;
pub mod phrases;
pub mod dict;
pub mod settings;
pub mod voice;
pub mod antimiss;

use crate::gdi::Draw;
use crate::Fonts;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;

/// 页面回调能读写的全部框架状态。页面不许自己碰 App。
pub struct Ctx {
    pub hwnd: HWND,
    pub dpi: i32,
    pub rime: PathBuf,
    pub fonts: Fonts,
    /// 非空则框架把状态条改成这段文字
    pub status: String,
    pub status_ok: bool,
    /// 状态文字红色（错误）
    pub status_err: bool,
    pub quit: bool,
    pub tab_request: Option<usize>,
}

impl Ctx {
    pub fn set_status(&mut self, s: impl Into<String>, ok: bool) {
        self.status = s.into();
        self.status_ok = ok;
        self.status_err = false;
    }
    /// 红色错误提示（C# 里「请先选中…」这类）
    pub fn set_error(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_ok = false;
        self.status_err = true;
    }
    /// 便捷：按 DPI 缩放一个像素值
    pub fn sc(&self, v: i32) -> i32 {
        (v * self.dpi + 48) / 96
    }
}

pub trait Page {
    /// 建立窗口时调用一次：存 hwnd/dpi/rime/fonts（本版全部自绘，不建子控件）。
    fn build(&mut self, hwnd: HWND, dpi: i32, rime: &Path, fonts: &Fonts);
    /// 内容区（已按 DPI 缩放、已扣掉标签栏与状态条）。
    fn set_viewport(&mut self, vp: RECT);
    /// 计算所有控件坐标（视口变化或滚动后调用）。
    fn layout(&mut self, vp: RECT);
    fn paint(&mut self, d: &Draw, vp: RECT);
    fn on_command(&mut self, _id: u16, _code: u16, _ctx: &mut Ctx) {}
    fn draw_item(&mut self, _dis: &DRAWITEMSTRUCT, _ctx: &mut Ctx) {}
    fn scrollable(&self) -> bool {
        false
    }
    fn scroll_by(&mut self, _dy: i32, _vp: RECT) {}
    fn set_visible(&mut self, _v: bool) {}
    /// 切到本页（或从标记文件打开本页）时调用：重新读文件、刷新列表。
    fn on_show(&mut self, _ctx: &mut Ctx) {}
    /// 定时轮询（只有当前页每 1.5s 收到一次）：返回 true 表示内容变了、需要重绘。
    fn on_timer(&mut self, _ctx: &mut Ctx) -> bool {
        false
    }
    /// 返回 true 表示本页接住了这次点击（点在控件/列表/文本区上）；
    /// 返回 false 表示点在空白处，框架据此关闭设置窗口。
    fn on_lbutton_down(&mut self, _x: i32, _y: i32, _ctx: &mut Ctx) -> bool {
        false
    }
    fn on_lbutton_up(&mut self, _x: i32, _y: i32, _ctx: &mut Ctx) {}
    fn on_dbl_click(&mut self, _x: i32, _y: i32, _ctx: &mut Ctx) {}
    fn on_mouse_move(&mut self, _x: i32, _y: i32, _ctx: &mut Ctx) {}
    /// 返回 true 表示本页处理了滚轮（否则框架不滚）。
    fn on_mouse_wheel(&mut self, _x: i32, _y: i32, _delta: i32, _ctx: &mut Ctx) -> bool {
        false
    }
}