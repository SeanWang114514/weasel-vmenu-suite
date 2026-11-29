// dict 页 —— 个人词库管理（对应 C# PagesDict.cs / 规格「词库」一节）
//
// 布局逐项照抄 C# LayoutDict（96dpi 逻辑坐标，这里统一走 sc()）；
// 文本输入用原生 EDIT 子控件（框架没有键盘事件接口，EN_CHANGE 经 WM_COMMAND 回来）；
// 基准截图里 C# 的 Label 透明底会露出卡片 BackColor(Bg)，这里同样画出浅灰底块。
use crate::gdi::{rect, Draw};
use crate::pages::data::{self, CharMap, DictEntry, Paths, DEFAULT_WEIGHT};
use crate::pages::dlg::{self, FieldSpec};
use crate::pages::ui::{self, Btn, BTN_DANGER_OUTLINE, BTN_PLAIN, BTN_PRIMARY};
use crate::pages::{Ctx, Page};
use crate::theme::*;
use crate::Fonts;
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, HFONT, InvalidateRect, ReleaseDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_WORD: u16 = 1201;
const ID_PY: u16 = 1202;
const ID_WT: u16 = 1203;
const ID_SEARCH: u16 = 1204;
const ID_SELWT: u16 = 1205;

const EN_SETFOCUS: u16 = 0x0100;
const EN_KILLFOCUS: u16 = 0x0200;
const EN_CHANGE: u16 = 0x0300;

const B_REFRESH: u32 = 1;
const B_WEIGHT: u32 = 2;
const B_DELETE: u32 = 3;
const B_ADD: u32 = 4;
const B_FAV: u32 = 5;
const B_OPEN: u32 = 6;

const TIP_IDLE: &str = "输入词语后自动标注拼音（可手动修改），权重越大排名越靠前。";
const TITLE: &str = "个人词库管理";
const SUBTITLE: &str = "雾凇拼音 · 你的加词在这里统一管理";

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn get_text(h: HWND) -> String {
    if h.0.is_null() {
        return String::new();
    }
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

fn set_text(h: HWND, s: &str) {
    if h.0.is_null() || get_text(h) == s {
        return;
    }
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(wide(s).as_ptr()));
    }
}

/// 拼音只允许小写字母 / ü / v / 空格 / 分词单引号，且首字符必须是字母
fn pinyin_ok(s: &str) -> bool {
    let mut it = s.chars();
    match it.next() {
        Some(c) if c.is_ascii_lowercase() || c == 'ü' || c == 'v' => {}
        _ => return false,
    }
    s.chars().all(|c| c.is_ascii_lowercase() || c == 'ü' || c == 'v' || c == '\'' || c == ' ')
}

/// 浅灰底标签（还原 C# Label 透明底露出的卡片 BackColor）
fn lbl(d: &Draw, r: RECT, s: &str, font: HFONT, c: Rgb) {
    d.fill(r, BG);
    d.text_left(r, s, font, c);
}

/// AutoSize 标签：宽度按文字量出来
fn lbl_auto(d: &Draw, x: i32, y: i32, h: i32, s: &str, font: HFONT, c: Rgb, pad: i32) {
    let w = d.text_width(s, font) + pad * 2;
    let r = rect(x, y, x + w, y + h);
    d.fill(r, BG);
    d.text_left(rect(x + pad, y, x + w - pad, y + h), s, font, c);
}

/// 批量导入一行：tab 优先；否则首段=词语、末段纯数字=权重、中间=拼音
fn parse_line(line: &str) -> (String, String, Option<i64>) {
    let tabs: Vec<&str> = line.split('\t').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if tabs.len() >= 2 {
        let weight = if tabs.len() >= 3 { tabs[2].parse::<i64>().ok().filter(|n| *n > 0) } else { None };
        return (tabs[0].to_string(), tabs[1].to_lowercase(), weight);
    }
    let toks: Vec<&str> = line.split_whitespace().collect();
    if toks.is_empty() {
        return (String::new(), String::new(), None);
    }
    let mut end = toks.len();
    let mut weight = None;
    if end > 1 {
        if let Ok(n) = toks[end - 1].parse::<i64>() {
            if n > 0 {
                weight = Some(n);
                end -= 1;
            }
        }
    }
    let py = if end > 1 { toks[1..end].join(" ").to_lowercase() } else { String::new() };
    (toks[0].to_string(), py, weight)
}

#[derive(Clone, Default)]
struct R {
    title: RECT,
    sub: RECT,
    badge: RECT,
    card_a: RECT,
    a_title: RECT,
    search: RECT,
    sel_lbl: RECT,
    selwt_lbl: RECT,
    selwt_f: RECT,
    card_b: RECT,
    b_title: RECT,
    word_lbl: RECT,
    py_lbl: RECT,
    wt_lbl: RECT,
    word_f: RECT,
    py_f: RECT,
    wt_f: RECT,
    tip: RECT,
    card_c: RECT,
    path_lbl: RECT,
    hint_lbl: RECT,
    empty: RECT,
}

pub struct DictPage {
    pub hwnd: HWND,
    pub dpi: i32,
    pub rime: PathBuf,
    pub fonts: Option<Fonts>,
    paths: Paths,
    charmap: Option<CharMap>,
    entries: Vec<DictEntry>,
    shown: Vec<usize>,
    sel: Option<usize>,
    sel_text: String,
    tip: String,
    tip_state: u8,
    badge: String,
    empty: Option<String>,
    vp: RECT,
    r: R,
    b_refresh: Btn,
    b_weight: Btn,
    b_delete: Btn,
    b_add: Btn,
    b_fav: Btn,
    b_open: Btn,
    lv: ui::ListView,
    e_word: HWND,
    e_py: HWND,
    e_wt: HWND,
    e_search: HWND,
    e_selwt: HWND,
    hover: u32,
    down: u32,
    focus: u16,
    visible: bool,
    edits_shown: bool,
    annotating: bool,
}

impl DictPage {
    pub fn new(rime: &Path) -> Self {
        Self {
            hwnd: HWND::default(),
            dpi: 96,
            rime: rime.to_path_buf(),
            fonts: None,
            paths: Paths::new(rime),
            charmap: None,
            entries: Vec::new(),
            shown: Vec::new(),
            sel: None,
            sel_text: "未选中".into(),
            tip: TIP_IDLE.into(),
            tip_state: 0,
            badge: "共 0 条".into(),
            empty: None,
            vp: RECT::default(),
            r: R::default(),
            b_refresh: Btn::new("", BTN_PLAIN, 0, 0, 0, 0, 0),
            b_weight: Btn::new("", BTN_PLAIN, 0, 0, 0, 0, 0),
            b_delete: Btn::new("", BTN_DANGER_OUTLINE, 0, 0, 0, 0, 0),
            b_add: Btn::new("", BTN_PRIMARY, 0, 0, 0, 0, 0),
            b_fav: Btn::new("", BTN_PLAIN, 0, 0, 0, 0, 0),
            b_open: Btn::new("", BTN_PLAIN, 0, 0, 0, 0, 0),
            lv: ui::ListView::new(&["词语", "拼音", "权重"], &[300, 240, 110], true, 20),
            e_word: HWND::default(),
            e_py: HWND::default(),
            e_wt: HWND::default(),
            e_search: HWND::default(),
            e_selwt: HWND::default(),
            hover: 0,
            down: 0,
            focus: 0,
            visible: false,
            edits_shown: false,
            annotating: false,
        }
    }

    fn handles(&self) -> [HWND; 5] {
        [self.e_word, self.e_py, self.e_wt, self.e_search, self.e_selwt]
    }

    fn make_edit(&self, id: u16, text: &str) -> HWND {
        let style: u32 = 0x4000_0000 | 0x0000_0080 | 0x0000_0004; // CHILD|ES_AUTOHSCROLL|ES_NOHIDESEL
        unsafe {
            let h = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("EDIT"),
                PCWSTR(wide(text).as_ptr()),
                WINDOW_STYLE(style),
                0,
                0,
                10,
                10,
                Some(self.hwnd),
                Some(HMENU(id as usize as *mut core::ffi::c_void)), // 子控件 id（WM_COMMAND 的 id / GetDlgCtrlID）
                Some(GetModuleHandleW(None).unwrap().into()),
                None,
            )
            .unwrap_or_default();
            if let Some(f) = self.fonts {
                SendMessageW(h, 0x0030, Some(WPARAM(f.ui.0 as usize)), Some(LPARAM(1))); // WM_SETFONT
            }
            h
        }
    }

    fn measure(&self, s: &str, font: HFONT) -> i32 {
        unsafe {
            let hdc = GetDC(Some(self.hwnd));
            let d = Draw::new(hdc);
            let w = d.text_width(s, font);
            let _ = ReleaseDC(Some(self.hwnd), hdc);
            w
        }
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn set_tip(&mut self, s: &str, ok: bool) {
        self.tip = s.to_string();
        self.tip_state = if ok { 1 } else { 2 };
        self.redraw();
    }

    fn ensure_charmap(&mut self) {
        if self.charmap.is_none() {
            self.charmap = Some(CharMap::load(&self.paths));
        }
    }

    /// 自动注音（有未知字就给提示）
    fn auto_pinyin_into(&mut self, word: &str) -> Option<String> {
        self.ensure_charmap();
        let (py, unknown) = match self.charmap.as_ref() {
            Some(cm) => cm.auto_pinyin(word),
            None => return None,
        };
        if unknown.is_empty() {
            Some(py)
        } else {
            let q: String = unknown.iter().map(|c| format!("“{}”", c)).collect();
            self.set_tip(&format!("{}在字表里没找到，请手动输入完整拼音。", q), false);
            None
        }
    }

    fn sync_sel(&mut self) {
        match self.sel {
            Some(i) if i < self.entries.len() => {
                let w = self.entries[i].word.clone();
                let wt = self.entries[i].weight.to_string();
                self.sel_text = format!("已选：{}", w);
                set_text(self.e_selwt, &wt);
            }
            _ => {
                self.sel = None;
                self.sel_text = "未选中".into();
                set_text(self.e_selwt, "");
            }
        }
    }

    /// 重新读词库文件 + 过滤 + 重建列表
    fn refresh(&mut self) {
        self.entries = data::read_mydict(&self.paths);
        let q = get_text(self.e_search).trim().to_lowercase();
        self.shown.clear();
        for (i, e) in self.entries.iter().enumerate() {
            if q.is_empty()
                || e.word.to_lowercase().contains(q.as_str())
                || e.pinyin.to_lowercase().contains(q.as_str())
            {
                self.shown.push(i);
            }
        }
        self.lv.rows = self
            .shown
            .iter()
            .map(|&i| {
                let e = &self.entries[i];
                vec![e.word.clone(), e.pinyin.clone(), e.weight.to_string()]
            })
            .collect();
        self.badge = format!("共 {} 条", self.entries.len());
        self.empty = if self.entries.is_empty() {
            Some("还没有加过词，在下方输入框加第一个吧".into())
        } else if self.shown.is_empty() {
            Some(format!("没有匹配「{}」的词", q))
        } else {
            None
        };
        self.lv.sel.clear();
        if let Some(s) = self.sel {
            match self.shown.iter().position(|&i| i == s) {
                Some(pos) => self.lv.sel = vec![pos],
                None => self.sel = None,
            }
        }
        self.sync_sel();
    }

    fn stat_chars(&self) -> usize {
        self.entries.iter().map(|e| e.word.chars().count()).sum()
    }

    // ---------------- 交互 ----------------

    fn btn_at(&self, x: i32, y: i32) -> Option<u32> {
        for b in [
            &self.b_refresh,
            &self.b_weight,
            &self.b_delete,
            &self.b_add,
            &self.b_fav,
            &self.b_open,
        ] {
            if b.hit(x, y) {
                return Some(b.id);
            }
        }
        None
    }

    fn fire(&mut self, id: u32, ctx: &mut Ctx) {
        match id {
            B_REFRESH => {
                self.refresh();
                let (n, c) = (self.entries.len(), self.stat_chars());
                self.set_tip("已刷新。", true);
                ctx.set_status(format!("词库已重新载入 · 共 {} 条 / {} 字", n, c), true);
            }
            B_ADD => self.act_add(ctx),
            B_FAV => self.act_fav(ctx),
            B_WEIGHT => self.act_weight(ctx),
            B_DELETE => self.act_delete(ctx),
            B_OPEN => self.act_open(),
            _ => {}
        }
    }

    fn act_add(&mut self, ctx: &mut Ctx) {
        let word = get_text(self.e_word).trim().to_string();
        if word.is_empty() {
            self.set_tip("请先输入词语。", false);
            return;
        }
        let mut py = get_text(self.e_py).trim().to_lowercase();
        if py.is_empty() {
            match self.auto_pinyin_into(&word) {
                Some(p) => {
                    py = p;
                    set_text(self.e_py, &py);
                }
                None => {
                    self.set_tip("拼音为空，请手动输入拼音（空格分隔）。", false);
                    return;
                }
            }
        }
        if !pinyin_ok(&py) {
            self.set_tip("拼音格式不对（只允许小写字母/空格/分词单引号）。", false);
            return;
        }
        let wts = get_text(self.e_wt).trim().to_string();
        let mut weight = DEFAULT_WEIGHT;
        if !wts.is_empty() {
            match wts.parse::<i64>() {
                Ok(n) if n > 0 => weight = n,
                _ => {
                    self.set_tip("权重无效，请输入正整数。", false);
                    return;
                }
            }
        }
        if let Some(e) = self.entries.iter().find(|e| e.word == word) {
            let msg = format!("“{}”已存在（{}），要再追加一条吗？", word, e.pinyin);
            if dlg::show(self.hwnd, self.dpi, "重复提醒", &msg, &[], "追加", true).is_none() {
                return;
            }
        }
        self.entries.push(DictEntry { word: word.clone(), pinyin: py, weight });
        data::save_mydict(&self.paths, &self.entries);
        self.refresh();
        set_text(self.e_word, "");
        set_text(self.e_py, "");
        set_text(self.e_wt, &DEFAULT_WEIGHT.to_string());
        let path = self.paths.mydict.display().to_string();
        self.set_tip(&format!("已加入 “{}”，保存在：{}", word, path), true);
        ctx.set_status(format!("已加入 “{}” · 记得重新部署后生效", word), true);
    }

    fn act_fav(&mut self, ctx: &mut Ctx) {
        let word = get_text(self.e_word).trim().to_string();
        if word.is_empty() || word.contains('\r') || word.contains('\n') {
            self.set_tip("常用语内容必须是单行，且不能为空。", false);
            return;
        }
        let favs = data::load_favorites(&self.paths);
        if let Some(f) = favs.iter().find(|f| f.word == word) {
            self.set_tip(&format!("“{}”已经在常用语里了（触发码：{}）。", word, f.key), false);
            return;
        }
        let key: String = word.chars().take(3).collect::<String>().to_lowercase();
        let mut favs = favs;
        favs.push(data::Fav { word: word.clone(), key: key.clone() });
        data::save_favorites(&self.paths, &favs);
        set_text(self.e_word, "");
        self.set_tip(&format!("已加入常用语，触发码：{}（打这三位编码即可上屏）。", key), true);
        ctx.set_status(format!("已加入常用语：{}", word), true);
    }

    fn act_weight(&mut self, ctx: &mut Ctx) {
        let Some(i) = self.sel else {
            self.set_tip("请先在列表中选中一个词。", false);
            return;
        };
        if i >= self.entries.len() {
            self.set_tip("请先在列表中选中一个词。", false);
            return;
        }
        let t = get_text(self.e_selwt).trim().to_string();
        let n = match t.parse::<i64>() {
            Ok(n) if n > 0 => n,
            _ => {
                self.set_tip("权重无效，请输入正整数。", false);
                return;
            }
        };
        let w = self.entries[i].word.clone();
        self.entries[i].weight = n;
        data::save_mydict(&self.paths, &self.entries);
        self.refresh();
        self.set_tip(&format!("“{}”权重已保存为 {}，重新部署输入法后生效。", w, n), true);
        ctx.set_status(format!("已更新 “{}” 的权重 · 记得重新部署后生效", w), true);
    }

    fn act_delete(&mut self, ctx: &mut Ctx) {
        let Some(i) = self.sel else {
            self.set_tip("请先在列表中选中一个词。", false);
            return;
        };
        if i >= self.entries.len() {
            self.set_tip("请先在列表中选中一个词。", false);
            return;
        }
        let w = self.entries[i].word.clone();
        let msg = format!("确定删除“{}”吗？", w);
        if dlg::show(self.hwnd, self.dpi, "删除确认", &msg, &[], "删除", true).is_none() {
            return;
        }
        self.entries.remove(i);
        self.sel = None;
        data::save_mydict(&self.paths, &self.entries);
        self.refresh();
        let path = self.paths.mydict.display().to_string();
        self.set_tip(&format!("已删除 “{}”，保存在：{}", w, path), true);
        ctx.set_status(format!("已删除 “{}” · 记得重新部署后生效", w), true);
    }

    fn act_open(&mut self) {
        let p = self.paths.mydict.clone();
        if !p.exists() {
            dlg::show(
                self.hwnd,
                self.dpi,
                "打开文件夹失败",
                &format!("找不到词库文件：{}", p.display()),
                &[],
                "好",
                false,
            );
            return;
        }
        let cmd = format!("/select,\"{}\"", p.display());
        let (op, file, params) = (wide("open"), wide("explorer.exe"), wide(&cmd));
        unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR(params.as_ptr()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    /// 批量导入：双击「加入词库」打开多行输入框（也可以直接填一个 .txt 路径）
    fn act_batch(&mut self, ctx: &mut Ctx) {
        let spec = [FieldSpec::new("每行一条：词语 [拼音] [权重]", "").multiline()];
        let Some(v) = dlg::show(
            self.hwnd,
            self.dpi,
            "批量导入",
            "每行一条，拼音留空会自动注音；已存在的词会跳过。也可以只填一个 .txt 文件路径。",
            &spec,
            "导入",
            true,
        ) else {
            return;
        };
        let mut text = v.first().cloned().unwrap_or_default();
        let t = text.trim().to_string();
        if !t.is_empty() && !t.contains('\n') && t.to_lowercase().ends_with(".txt") {
            if let Some(read) = data::read_text(Path::new(&t)) {
                text = read;
            }
        }
        let mut added = 0usize;
        let mut skipped = 0usize;
        self.ensure_charmap();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (w, mut py, wt) = parse_line(line);
            if w.is_empty() {
                continue;
            }
            if self.entries.iter().any(|e| e.word == w) {
                skipped += 1;
                continue;
            }
            if py.is_empty() {
                let (p, unknown) = match self.charmap.as_ref() {
                    Some(cm) => cm.auto_pinyin(&w),
                    None => (String::new(), vec![w.clone()]),
                };
                if !unknown.is_empty() {
                    skipped += 1;
                    continue;
                }
                py = p;
            }
            if !pinyin_ok(&py) {
                skipped += 1;
                continue;
            }
            self.entries.push(DictEntry { word: w, pinyin: py, weight: wt.unwrap_or(DEFAULT_WEIGHT) });
            added += 1;
        }
        if added > 0 {
            data::save_mydict(&self.paths, &self.entries);
            self.refresh();
        }
        self.set_tip(&format!("批量导入完成：新增 {} 条，跳过 {} 条。", added, skipped), added > 0);
        ctx.set_status(format!("已批量导入 {} 条 · 记得重新部署后生效", added), added > 0);
    }

    fn fill_from_row(&mut self, row: usize) {
        let Some(&i) = self.shown.get(row) else { return };
        let Some(e) = self.entries.get(i).cloned() else { return };
        set_text(self.e_word, &e.word);
        set_text(self.e_py, &e.pinyin);
        set_text(self.e_wt, &e.weight.to_string());
        self.set_tip(
            "已填入下方输入框，改完点「加入词库」会作为新词条追加；旧词条请在列表里删除。",
            true,
        );
    }

    fn place(&mut self) {
        let sc = |v: i32| ui::sc(v, self.dpi);
        let items = [
            (self.e_search, self.r.search),
            (self.e_selwt, self.r.selwt_f),
            (self.e_word, self.r.word_f),
            (self.e_py, self.r.py_f),
            (self.e_wt, self.r.wt_f),
        ];
        let eh = sc(24);
        for (h, f) in items {
            if h.0.is_null() {
                continue;
            }
            let x = f.left + sc(8);
            let y = f.top + (f.bottom - f.top - eh) / 2;
            let w = f.right - f.left - sc(16);
            unsafe {
                let _ = SetWindowPos(h, None, x, y, w, eh, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        let want = self.visible && self.fonts.is_some();
        if want != self.edits_shown {
            self.edits_shown = want;
            for h in self.handles() {
                if h.0.is_null() {
                    continue;
                }
                unsafe {
                    let _ = ShowWindow(h, if want { SW_SHOWNA } else { SW_HIDE });
                }
            }
        }
    }
}

impl Page for DictPage {
    fn build(&mut self, hwnd: HWND, dpi: i32, rime: &Path, fonts: &Fonts) {
        self.hwnd = hwnd;
        self.dpi = dpi;
        self.rime = rime.to_path_buf();
        self.fonts = Some(*fonts);
        if self.e_word.0.is_null() {
            self.e_word = self.make_edit(ID_WORD, "");
            self.e_py = self.make_edit(ID_PY, "");
            self.e_wt = self.make_edit(ID_WT, &DEFAULT_WEIGHT.to_string());
            self.e_search = self.make_edit(ID_SEARCH, "");
            self.e_selwt = self.make_edit(ID_SELWT, "");
        }
        self.refresh();
    }

    fn set_viewport(&mut self, vp: RECT) {
        self.vp = vp;
    }

    fn layout(&mut self, vp: RECT) {
        self.vp = vp;
        let Some(f) = self.fonts else { return };
        let dpi = self.dpi;
        let s = |v: i32| ui::sc(v, dpi);
        let w = (((vp.right - vp.left) * 96 + dpi / 2) / dpi).max(480);
        let h = (((vp.bottom - vp.top) * 96 + dpi / 2) / dpi).max(320);
        let cw = w - 24;
        let (ox, oy) = (vp.left, vp.top);
        let sr = |l: i32, t: i32, r: i32, b: i32| RECT {
            left: ox + s(l),
            top: oy + s(t),
            right: ox + s(r),
            bottom: oy + s(b),
        };

        // 页头：标题 + 副标题 + 右上徽标
        let tw = self.measure(TITLE, f.page);
        self.r.title = sr(12, 9, 12 + tw + 8, 31);
        self.r.sub = sr(12 + tw + 10, 12, 12 + tw + 10 + 280, 28);
        self.r.badge = sr(cw + 12 - 92, 9, cw + 12, 33);

        // 三张卡片的纵向节奏（照抄 LayoutDict）
        let (cap_h, card_b_h, card_c_h, gap) = (44, 124, 66, 12);
        let mut card_a_h = h - cap_h - card_b_h - card_c_h - gap * 2 - 12;
        if card_a_h < 160 {
            card_a_h = 160;
        }
        let card_a_t = cap_h;
        self.r.card_a = sr(12, card_a_t, 12 + cw, card_a_t + card_a_h);
        let add_t = card_a_t + card_a_h + gap;
        self.r.card_b = sr(12, add_t, 12 + cw, add_t + card_b_h);
        let path_t = add_t + card_b_h + gap;
        self.r.card_c = sr(12, path_t, 12 + cw, path_t + card_c_h);

        // 卡 A：搜索 + 刷新 + 列表 + 选中行
        self.r.a_title = sr(12 + 16, card_a_t + 11, 12 + cw, card_a_t + 30);
        let refresh_x = cw - 16 - 70;
        // 搜索框吃掉标题到「刷新」之间的全部空白（C# LayoutDict 里是 Dock=Fill，不是固定 190 宽）
        let tw = self.measure("已加词语", f.card);
        let search_x = 12 + 16 + tw + 36;
        self.r.search = sr(search_x, card_a_t + 9, 12 + refresh_x - 8, card_a_t + 37);
        self.b_refresh = Btn::new(
            "刷新",
            BTN_PLAIN,
            ox + s(12 + refresh_x),
            oy + s(card_a_t + 11),
            s(70),
            s(28),
            B_REFRESH,
        );
        let mut list_a_h = card_a_h - 122;
        let max_list = card_a_h - 70 - 50;
        if list_a_h > max_list {
            list_a_h = max_list;
        }
        if list_a_h < 36 {
            list_a_h = 36;
        }
        self.lv.area = sr(
            12 + 14,
            card_a_t + 48,
            12 + 14 + cw - 28,
            card_a_t + 48 + 22 + list_a_h,
        );
        let avail_col = cw - 28;
        let mut py_col = ((avail_col - 110) as f64 * 0.45) as i32;
        if py_col < 150 {
            py_col = 150;
        }
        let col0 = (avail_col - py_col - 110).max(120);
        self.lv.cols = vec![col0, py_col, 110];
        let mut row_y = 70 + list_a_h + 10;
        if row_y > card_a_h - 40 {
            row_y = card_a_h - 40;
        }
        self.r.sel_lbl = sr(12 + 16, card_a_t + row_y + 3, 12 + 16 + 200, card_a_t + row_y + 25);
        self.r.selwt_lbl = sr(12 + 228, card_a_t + row_y + 3, 12 + 228 + 44, card_a_t + row_y + 19);
        self.r.selwt_f = sr(12 + 276, card_a_t + row_y, 12 + 276 + 92, card_a_t + row_y + 28);
        self.b_weight = Btn::new(
            "更新权重",
            BTN_PLAIN,
            ox + s(12 + 376),
            oy + s(card_a_t + row_y - 1),
            s(100),
            s(30),
            B_WEIGHT,
        );
        self.b_delete = Btn::new(
            "删除所选",
            BTN_DANGER_OUTLINE,
            ox + s(12 + cw - 16 - 100),
            oy + s(card_a_t + row_y - 1),
            s(100),
            s(30),
            B_DELETE,
        );
        self.r.empty = sr(12 + 14, card_a_t + 132, 12 + cw - 14, card_a_t + 168);

        // 卡 B：添加新词
        self.r.b_title = sr(12 + 16, add_t + 11, 12 + cw, add_t + 30);
        let content_r = cw - 16;
        let b1_x = content_r - 108 - 8 - 108;
        let fields_r = b1_x - 14;
        let avail = fields_r - 16;
        let wt_w = 96;
        let mut rest = avail - wt_w - 20;
        if rest < 260 {
            rest = 260;
        }
        let py_w = (rest as f64 * 0.56) as i32;
        let word_w = rest - py_w;
        let (lbl_y, fld_y) = (add_t + 40, add_t + 58);
        self.r.word_lbl = sr(12 + 16, lbl_y, 12 + cw, lbl_y + 16);
        self.r.py_lbl = sr(12 + 16 + word_w + 10, lbl_y, 12 + cw, lbl_y + 16);
        self.r.wt_lbl = sr(12 + 16 + word_w + 10 + py_w + 10, lbl_y, 12 + cw, lbl_y + 16);
        self.r.word_f = sr(12 + 16, fld_y, 12 + 16 + word_w, fld_y + 30);
        self.r.py_f = sr(12 + 16 + word_w + 10, fld_y, 12 + 16 + word_w + 10 + py_w, fld_y + 30);
        self.r.wt_f = sr(
            12 + 16 + word_w + 10 + py_w + 10,
            fld_y,
            12 + 16 + word_w + 10 + py_w + 10 + wt_w,
            fld_y + 30,
        );
        self.b_add = Btn::new(
            "加入词库",
            BTN_PRIMARY,
            ox + s(12 + b1_x),
            oy + s(fld_y),
            s(108),
            s(30),
            B_ADD,
        );
        self.b_fav = Btn::new(
            "加入常用语",
            BTN_PLAIN,
            ox + s(12 + b1_x + 116),
            oy + s(fld_y),
            s(108),
            s(30),
            B_FAV,
        );
        self.r.tip = sr(12 + 16, add_t + 94, 12 + content_r, add_t + 116);

        // 卡 C：保存位置
        self.r.path_lbl = sr(12 + 16, path_t + 14, 12 + cw - 16 - 152, path_t + 32);
        self.r.hint_lbl = sr(12 + 16, path_t + 36, 12 + cw - 16 - 152, path_t + 54);
        self.b_open = Btn::new(
            "打开所在文件夹",
            BTN_PLAIN,
            ox + s(12 + cw - 16 - 136),
            oy + s(path_t + 18),
            s(136),
            s(30),
            B_OPEN,
        );

        self.place();
    }

    fn paint(&mut self, d: &Draw, _vp: RECT) {
        let Some(f) = self.fonts else { return };
        let dpi = self.dpi;
        let r = self.r.clone();

        // 页头
        d.text_left(r.title, TITLE, f.page, TEXT);
        d.text_left(r.sub, SUBTITLE, f.hint, SUB);
        // 徽标：基准截图里是白底 + 蓝字（C# 的圆角药丸没有落在画面上）
        d.fill(r.badge, (255, 255, 255));
        d.text_center(r.badge, &self.badge, f.hint, ACCENT);

        // 卡 A
        ui::card(d, r.card_a, dpi);
        lbl_auto(d, r.a_title.left, r.a_title.top, 19, "已加词语", f.card, TEXT, ui::sc(3, dpi));
        ui::paint_field(d, r.search, self.focus == ID_SEARCH, false, dpi);
        ui::paint_btn(d, &self.b_refresh, &f, dpi, self.hover == B_REFRESH, self.down == B_REFRESH);
        self.lv.paint(d, &f, dpi);
        // 子控件是原生 EDIT，占位提示要在控件存在后设置；每帧设一次可避免被重建丢失
        if !self.e_search.0.is_null() {
            let cue = wide("搜索词语或拼音");
            unsafe {
                SendMessageW(self.e_search, 0x1501, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
            }
        }
        if let Some(t) = self.empty.clone() {
            let a = self.lv.area;
            d.fill(
                rect(a.left, a.top + self.lv.header_h(dpi), a.right, a.bottom),
                (255, 255, 255),
            );
            d.text_center(r.empty, &t, f.hint, TERT);
        }
        lbl(d, r.sel_lbl, &self.sel_text, f.hint, SUB);
        lbl_auto(d, r.selwt_lbl.left, r.selwt_lbl.top, 16, "权重：", f.hint, SUB, ui::sc(3, dpi));
        ui::paint_field(d, r.selwt_f, self.focus == ID_SELWT, false, dpi);
        ui::paint_btn(d, &self.b_weight, &f, dpi, self.hover == B_WEIGHT, self.down == B_WEIGHT);
        ui::paint_btn(d, &self.b_delete, &f, dpi, self.hover == B_DELETE, self.down == B_DELETE);

        // 卡 B
        ui::card(d, r.card_b, dpi);
        lbl_auto(d, r.b_title.left, r.b_title.top, 19, "添加新词", f.card, TEXT, ui::sc(3, dpi));
        lbl_auto(d, r.word_lbl.left, r.word_lbl.top, 16, "词语 *", f.hint, SUB, ui::sc(3, dpi));
        lbl_auto(d, r.py_lbl.left, r.py_lbl.top, 16, "拼音（空格分隔）", f.hint, SUB, ui::sc(3, dpi));
        lbl_auto(d, r.wt_lbl.left, r.wt_lbl.top, 16, "权重", f.hint, SUB, ui::sc(3, dpi));
        ui::paint_field(d, r.word_f, self.focus == ID_WORD, false, dpi);
        ui::paint_field(d, r.py_f, self.focus == ID_PY, false, dpi);
        ui::paint_field(d, r.wt_f, self.focus == ID_WT, false, dpi);
        ui::paint_btn(d, &self.b_add, &f, dpi, self.hover == B_ADD, self.down == B_ADD);
        ui::paint_btn(d, &self.b_fav, &f, dpi, self.hover == B_FAV, self.down == B_FAV);
        lbl(
            d,
            r.tip,
            &self.tip,
            f.hint,
            match self.tip_state {
                1 => GREEN,
                2 => DANGER,
                _ => TERT,
            },
        );

        // 卡 C
        ui::card(d, r.card_c, dpi);
        let path_txt = format!("保存位置：{}", self.paths.mydict.display());
        lbl(d, r.path_lbl, &path_txt, f.hint, SUB);
        lbl(d, r.hint_lbl, "改完记得重新部署输入法（右键任务栏小狼毫图标 → 重新部署）", f.hint, TERT);
        ui::paint_btn(d, &self.b_open, &f, dpi, self.hover == B_OPEN, self.down == B_OPEN);
    }

    fn on_command(&mut self, id: u16, code: u16, _ctx: &mut Ctx) {
        match (id, code) {
            (ID_WORD, EN_CHANGE) => {
                if self.annotating {
                    return;
                }
                let w = get_text(self.e_word).trim().to_string();
                if w.is_empty() {
                    return;
                }
                self.annotating = true;
                if let Some(py) = self.auto_pinyin_into(&w) {
                    if get_text(self.e_py) != py {
                        set_text(self.e_py, &py);
                    }
                    self.set_tip("已自动标注拼音（可手动修改），权重越大排名越靠前。", true);
                }
                self.annotating = false;
            }
            (ID_SEARCH, EN_CHANGE) => {
                self.refresh();
                self.redraw();
            }
            (ID_SEARCH, EN_SETFOCUS) | (ID_WORD, EN_SETFOCUS) | (ID_PY, EN_SETFOCUS) => {
                self.focus = id;
                self.redraw();
            }
            (ID_WT, EN_SETFOCUS) | (ID_SELWT, EN_SETFOCUS) => {
                self.focus = id;
                self.redraw();
            }
            (_, EN_KILLFOCUS) => {
                if self.focus == id {
                    self.focus = 0;
                    self.redraw();
                }
            }
            _ => {}
        }
    }

    fn scrollable(&self) -> bool {
        false
    }

    fn set_visible(&mut self, v: bool) {
        self.visible = v;
        if v {
            self.refresh();
        }
        self.place();
        self.redraw();
    }

    fn on_show(&mut self, _ctx: &mut Ctx) {
        self.refresh();
        self.redraw();
    }

    fn on_lbutton_down(&mut self, x: i32, y: i32, _ctx: &mut Ctx) -> bool {
        if let Some(id) = self.btn_at(x, y) {
            self.down = id;
            self.redraw();
            return true;
        }
        if self.lv.row_at(x, y, self.dpi).is_some() {
            if let Some(row) = self.lv.click(x, y, self.dpi) {
                self.sel = self.shown.get(row).copied();
                self.sync_sel();
                self.redraw();
            }
            return true;
        }
        ui::hit(self.lv.area, x, y)
    }

    fn on_lbutton_up(&mut self, x: i32, y: i32, ctx: &mut Ctx) {
        let id = self.down;
        self.down = 0;
        if id != 0 && self.btn_at(x, y) == Some(id) {
            self.fire(id, ctx);
        }
        self.redraw();
    }

    fn on_dbl_click(&mut self, x: i32, y: i32, ctx: &mut Ctx) {
        if self.b_add.hit(x, y) {
            self.act_batch(ctx);
            self.redraw();
            return;
        }
        if let Some(row) = self.lv.row_at(x, y, self.dpi) {
            self.fill_from_row(row);
            self.redraw();
        }
    }

    fn on_mouse_move(&mut self, x: i32, y: i32, _ctx: &mut Ctx) {
        let h = self.btn_at(x, y).unwrap_or(0);
        if h != self.hover {
            self.hover = h;
            self.redraw();
        }
    }

    fn on_mouse_wheel(&mut self, x: i32, y: i32, delta: i32, _ctx: &mut Ctx) -> bool {
        if ui::hit(self.lv.area, x, y) && self.lv.wheel(delta, self.dpi) {
            self.redraw();
            return true;
        }
        false
    }
}