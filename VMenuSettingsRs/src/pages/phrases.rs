// phrases 页 —— 常用语（对应 C# PagesClipFav.cs 的常用语页 + LayoutFav）
//
// 结构：顶部说明行（共 N 条）→ 无标题卡片（3 列列表 + 右侧 7 个按钮 + 多行 hint）。
// 坐标一律以 viewport 左上角为原点，再换算成客户区坐标存盘，paint / 命中都用同一份。
use crate::gdi::{rect, Draw};
use crate::pages::data::{self, Fav, Paths};
use crate::pages::dlg::{self, FieldSpec};
use crate::pages::ui::{self, Btn, ListView, BTN_DANGER, BTN_DANGER_OUTLINE, BTN_PLAIN};
use crate::pages::{Ctx, Page};
use crate::theme::*;
use crate::Fonts;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::InvalidateRect;

const HINT: &str = "用法：\n· 打字时键入编码的前 3 位，内容就会出现在候选第 2 位（纯数字编码请按 v → f，输入完整编码后按回车）。\n\n· 双击某一条可以直接修改。\n\n· 输入法里按 v → 4 也能打开常用语列表。\n\n· 这里的改动立即生效（输入法直接读这个文件）。";

/// 按钮：文案 + 样式 + 卡片内 y（与 C# LayoutFav 一致，上移/下移之间多留 20）
const BTN_DEF: [(&str, u8, i32); 7] = [
    ("添加", BTN_PLAIN, 14),
    ("修改选中", BTN_PLAIN, 54),
    ("删除选中", BTN_DANGER_OUTLINE, 94),
    ("清空全部", BTN_DANGER, 134),
    ("重新载入", BTN_PLAIN, 174),
    ("上移", BTN_PLAIN, 226),
    ("下移", BTN_PLAIN, 266),
];

pub struct PhrasesPage {
    pub hwnd: HWND,
    pub dpi: i32,
    pub rime: PathBuf,
    pub fonts: Option<Fonts>,
    vp: RECT,
    paths: Option<Paths>,
    favs: Vec<Fav>,
    list: ListView,
    btns: Vec<Btn>,
    card: RECT,
    hint_r: RECT,
    info: String,
    hover: i32,
    down: i32,
    shown: bool,
}

impl PhrasesPage {
    pub fn new(rime: &Path) -> Self {
        Self {
            hwnd: HWND::default(),
            dpi: 96,
            rime: rime.to_path_buf(),
            fonts: None,
            vp: RECT::default(),
            paths: None,
            favs: Vec::new(),
            list: ListView::new(&["序", "内容", "编码"], &[52, 420, 260], false, 24),
            btns: Vec::new(),
            card: RECT::default(),
            hint_r: RECT::default(),
            info: String::new(),
            hover: -1,
            down: -1,
            shown: false,
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// 重新读文件 + 重建行（C# RefreshFavorites）
    fn refresh(&mut self) {
        if self.paths.is_none() {
            self.paths = Some(Paths::new(&self.rime));
        }
        if let Some(p) = &self.paths {
            self.favs = data::load_favorites(p);
        }
        // 空单元格会被 gdi::text 画崩（DrawTextW 空切片），这里兜个空格
        self.list.rows = self
            .favs
            .iter()
            .enumerate()
            .map(|(i, f)| {
                vec![
                    (i + 1).to_string(),
                    if f.word.is_empty() { " ".into() } else { f.word.clone() },
                    if f.key.is_empty() { " ".into() } else { f.key.clone() },
                ]
            })
            .collect();
        let n = self.list.rows.len();
        self.list.sel.retain(|&i| i < n);
        let ms = self.list.max_scroll(self.dpi).max(0);
        if self.list.scroll > ms {
            self.list.scroll = ms;
        }
        self.info = format!(
            "共 {} 条常用语。打字时键入编码前 3 位，内容会出现在候选第 2 位；纯数字编码请按 v → f，输入完整编码后按回车。",
            self.favs.len()
        );
    }

    fn persist(&self) {
        if let Some(p) = &self.paths {
            data::save_favorites(p, &self.favs);
        }
    }

    fn sel_min(&self) -> Option<usize> {
        self.list.sel.iter().copied().min()
    }

    /// 让第 i 行完整可见（C# EnsureVisible）
    fn ensure_visible(&mut self, i: usize) {
        let dpi = self.dpi;
        let rh = ui::sc(24, dpi);
        let view_h = (self.list.area.bottom - self.list.area.top) - self.list.header_h(dpi);
        let top = i as i32 * rh;
        if top < self.list.scroll {
            self.list.scroll = top;
        } else if top + rh > self.list.scroll + view_h {
            self.list.scroll = top + rh - view_h;
        }
        let ms = self.list.max_scroll(dpi).max(0);
        self.list.scroll = self.list.scroll.clamp(0, ms);
    }

    /// 添加 / 修改（C# EditFavorite）
    fn edit(&mut self, index: i32, ctx: &mut Ctx) {
        let mut v1 = String::new();
        let mut v2 = String::new();
        if index >= 0 && (index as usize) < self.favs.len() {
            v1 = self.favs[index as usize].word.clone();
            v2 = self.favs[index as usize].key.clone();
        }
        let title = if index >= 0 { "修改常用语" } else { "添加常用语" };
        let fields = [
            FieldSpec::new("内容（要上屏的文字）", &v1),
            FieldSpec::new("编码（拼音等，用于 vfav 搜索；可留空则与内容相同）", &v2),
        ];
        let r = dlg::show(self.hwnd, self.dpi, title, "", &fields, "保存", true);
        self.invalidate();
        let vals = match r {
            Some(v) => v,
            None => return,
        };
        let w = vals.get(0).map(|s| s.trim().to_string()).unwrap_or_default();
        let k0 = vals.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
        if w.is_empty() {
            ctx.set_status("内容不能为空。", false);
            return;
        }
        let k = if k0.is_empty() { w.clone() } else { k0 };
        if index >= 0 && (index as usize) < self.favs.len() {
            self.favs[index as usize] = Fav { word: w.clone(), key: k.clone() };
            ctx.set_status(format!("已修改：{}", w), true);
        } else {
            self.favs.push(Fav { word: w.clone(), key: k.clone() });
            ctx.set_status(format!("已添加：{}（编码 {}）", w, k), true);
        }
        self.persist();
        self.refresh();
        self.invalidate();
    }

    /// 确认框（复用 dlg::show 的空字段形态当 Confirm）
    fn confirm(&mut self, msg: &str, title: &str, ok: &str) -> bool {
        let r = dlg::show(self.hwnd, self.dpi, title, msg, &[], ok, true);
        self.invalidate();
        r.is_some()
    }

    fn move_row(&mut self, up: bool, ctx: &mut Ctx) {
        let i = match self.sel_min() {
            Some(i) => i,
            None => return,
        };
        if up {
            if i == 0 {
                return;
            }
            self.favs.swap(i - 1, i);
        } else {
            if i + 1 >= self.favs.len() {
                return;
            }
            self.favs.swap(i + 1, i);
        }
        self.persist();
        self.refresh();
        let ni = if up { i - 1 } else { i + 1 };
        self.list.sel = vec![ni];
        self.ensure_visible(ni);
        self.invalidate();
        ctx.set_status(if up { "已上移" } else { "已下移" }, true);
    }

    fn action(&mut self, i: usize, ctx: &mut Ctx) {
        match i {
            0 => self.edit(-1, ctx),
            1 => match self.sel_min() {
                None => ctx.set_status("请先选中要修改的条目", false),
                Some(t) => self.edit(t as i32, ctx),
            },
            2 => {
                if self.list.sel.is_empty() {
                    ctx.set_status("请先选中要删除的条目", false);
                    return;
                }
                let mut idx: Vec<usize> = self.list.sel.clone();
                idx.sort_unstable();
                idx.dedup();
                let n = idx.len();
                let msg = format!("确定删除选中的 {} 条常用语？此操作不可恢复。", n);
                if !self.confirm(&msg, "删除常用语", "删除") {
                    return;
                }
                let mut keep = Vec::with_capacity(self.favs.len());
                for (k, f) in self.favs.drain(..).enumerate() {
                    if idx.binary_search(&k).is_err() {
                        keep.push(f);
                    }
                }
                self.favs = keep;
                self.list.sel.clear();
                self.persist();
                self.refresh();
                self.invalidate();
                ctx.set_status(format!("已删除 {} 条常用语", n), true);
            }
            3 => {
                if self.favs.is_empty() {
                    ctx.set_status("常用语已经是空的", false);
                    return;
                }
                let msg = format!("确定清空全部 {} 条常用语？此操作不可恢复。", self.favs.len());
                if !self.confirm(&msg, "清空常用语", "清空") {
                    return;
                }
                self.favs.clear();
                self.list.sel.clear();
                self.persist();
                self.refresh();
                self.invalidate();
                ctx.set_status("常用语已全部清空", true);
            }
            4 => {
                self.refresh();
                self.invalidate();
                ctx.set_status("已重新载入", true);
            }
            5 => self.move_row(true, ctx),
            _ => self.move_row(false, ctx),
        }
    }
}

impl Page for PhrasesPage {
    fn build(&mut self, hwnd: HWND, dpi: i32, rime: &Path, fonts: &Fonts) {
        self.hwnd = hwnd;
        self.dpi = dpi;
        self.rime = rime.to_path_buf();
        self.fonts = Some(*fonts);
    }

    fn set_viewport(&mut self, vp: RECT) {
        self.vp = vp;
    }

    fn layout(&mut self, vp: RECT) {
        self.vp = vp;
        let dpi = self.dpi;
        let s = |v: i32| ui::sc(v, dpi);
        let w = (vp.right - vp.left).max(1);
        let h = (vp.bottom - vp.top).max(1);
        // 说明行 40（与 C# 的 ApplePage 顶部内边距一致）+ 卡片（左右 12、底部 12）
        let cw = (w - s(24)).max(1);
        let ch = (h - s(24)).max(1);
        let cx = vp.left + s(12);
        let cy = vp.top + s(40);
        self.card = rect(cx, cy, cx + cw, cy + ch);
        // 右侧按钮列 + 列表：btnX = cw-164，listW = btnX-12-14
        let btn_x = cw - s(164);
        let list_w = (btn_x - s(12) - s(14)).max(s(60));
        self.list.area = rect(cx + s(14), cy + s(14), cx + s(14) + list_w, cy + ch - s(14));
        let aw = (self.list.area.right - self.list.area.left).max(1);
        let mid = (aw - s(52) - s(260)).max(s(150));
        self.list.cols = vec![s(52), mid, s(260)];
        self.list.row_h = 24;
        self.btns = BTN_DEF
            .iter()
            .enumerate()
            .map(|(i, (lb, kind, y))| Btn::new(lb, *kind, cx + btn_x, cy + s(*y), s(150), s(26), (i + 1) as u32))
            .collect();
        let hint_h = (ch - s(326)).max(s(60));
        self.hint_r = rect(cx + btn_x, cy + s(312), cx + btn_x + s(150), cy + s(312) + hint_h);
    }

    fn paint(&mut self, d: &Draw, _vp: RECT) {
        let fonts = match self.fonts {
            Some(f) => f,
            None => return,
        };
        let dpi = self.dpi;
        let s = |v: i32| ui::sc(v, dpi);
        // 首帧可能早于 on_show，这里兜底刷新（只读文件，不需要窗口）
        if !self.shown {
            self.refresh();
            self.shown = true;
        }
        // 顶部说明行（C# Label 顶部内边距 13、12px 字，墨迹在页内 16..26）
        let ir = rect(self.vp.left + s(16), self.vp.top + s(11), (self.vp.right - s(16)).max(self.vp.left + s(17)), self.vp.top + s(31));
        if !self.info.is_empty() {
            let text = ui::ellipsize(d, &self.info, fonts.ui, (ir.right - ir.left).max(0));
            if !text.is_empty() {
                d.text_left(ir, &text, fonts.ui, SUB);
            }
        }
        // 无标题卡片
        ui::card(d, self.card, dpi);
        // 列表（自带表头 22：卡片内 14..36，行自 36 起）
        self.list.paint(d, &fonts, dpi);
        // 右侧 7 个按钮
        for (i, b) in self.btns.iter().enumerate() {
            ui::paint_btn(d, b, &fonts, dpi, self.hover == i as i32, self.down == i as i32);
        }
        // hint（固定 150 宽盒子，超出部分裁掉，与 C# Label 一致；C# Label 继承父容器 BackColor=BG，故有一块 BG 底）
        d.fill(self.hint_r, BG);
        d.push_clip(self.hint_r);
        ui::text_para(d, self.hint_r, HINT, fonts.hint, SUB);
        d.pop_clip();
    }

    fn on_show(&mut self, _ctx: &mut Ctx) {
        self.refresh();
        self.shown = true;
        self.invalidate();
    }

    fn on_lbutton_down(&mut self, x: i32, y: i32, _ctx: &mut Ctx) -> bool {
        for (i, b) in self.btns.iter().enumerate() {
            if b.hit(x, y) {
                self.down = i as i32;
                self.invalidate();
                return true;
            }
        }
        if self.list.click(x, y, self.dpi).is_some() {
            self.invalidate();
            return true;
        }
        ui::hit(self.list.area, x, y)
    }

    fn on_lbutton_up(&mut self, x: i32, y: i32, ctx: &mut Ctx) {
        let i = self.down;
        if i < 0 {
            return;
        }
        self.down = -1;
        self.invalidate();
        if self.btns[i as usize].hit(x, y) {
            self.action(i as usize, ctx);
        }
    }

    fn on_dbl_click(&mut self, x: i32, y: i32, ctx: &mut Ctx) {
        if let Some(i) = self.list.row_at(x, y, self.dpi) {
            self.edit(i as i32, ctx);
        }
    }

    fn on_mouse_move(&mut self, x: i32, y: i32, _ctx: &mut Ctx) {
        let mut hov = -1;
        for (i, b) in self.btns.iter().enumerate() {
            if b.hit(x, y) {
                hov = i as i32;
            }
        }
        if hov != self.hover {
            self.hover = hov;
            self.invalidate();
        }
    }

    fn on_mouse_wheel(&mut self, x: i32, y: i32, delta: i32, _ctx: &mut Ctx) -> bool {
        if ui::hit(self.list.area, x, y) {
            if self.list.wheel(delta, self.dpi) {
                self.invalidate();
            }
            return true;
        }
        false
    }
}