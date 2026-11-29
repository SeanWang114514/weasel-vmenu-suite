// settings.rs —— 设置与缓存页（对应 C# PagesSetVoiceMi.cs 的 tab3：设置与缓存）
// 结构：7 张卡片纵向堆叠（可滚动）+ 自绘 17px 滚动条；只允许改本文件。
#![allow(dead_code)]
use crate::gdi::{rect, Draw};
use crate::pages::{data, dlg, ui, Ctx, Page};
use crate::theme::*;
use crate::Fonts;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetDC, InvalidateRect, ReleaseDC, HFONT};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

// ---------------------------------------------------------------- 控件 id
const ID_CHK_FUZZY: u32 = 100;
const ID_P0: u32 = 101; // 101..105 逐对模糊
const ID_SHIFT_R: u32 = 110;
const ID_SHIFT_L: u32 = 111;
const ID_EN: u32 = 112;
const ID_PUNCT: u32 = 113;
const ID_PAGE_SAVE: u32 = 120;
const ID_GRID_SAVE: u32 = 121;
const ID_CLEAR_CLIP: u32 = 130;
const ID_CLEAR_FAV: u32 = 131;
const ID_NATIVE: u32 = 140;
const ID_F_PAGE: u32 = 200;
const ID_F_GC: u32 = 201;
const ID_F_GE: u32 = 202;
const ID_F_CAPS: u32 = 203;
const ID_TB_FILES: u32 = 210;

// ---------------------------------------------------------------- 文案（与 C# 逐字一致）
const T_FUZZY_CARD: &str = "前后鼻音模糊输入（总开关 + 逐对：an/ang、en/eng、in/ing、ian/iang、uan/uang）";
const T_KEYS_CARD: &str = "中英切换按键与英文候选（自定义）";
const T_PAGE_CARD: &str = "剪贴板列表默认显示条数";
const T_GRID_CARD: &str = "候选栏每行数量";
const T_CLEAR_CARD: &str = "缓存清理（二次确认）";
const T_FILES_CARD: &str = "文件位置（改动即时写入）";
const T_NATIVE_CARD: &str = "小狼毫原生设置";

const T_CHK_FUZZY: &str = "允许模糊输入（前鼻音当后鼻音打也能出词）";
const T_FZ_PAIR: &str = "逐对开关（关掉后这一对不再互相猜，其它对不受影响）：";
const T_FZ_HINT: &str = "开启时：只差前后鼻音的词照样上候选，排在精确匹配之后（例：输 yinda 先出「瘾大 因打」，再出「应 ying 答」）。\n关闭时：只显示与输入完全一致的词（输 yinda 不再出应答）。\n逐对开关单独控制对应的韵母对（总开关关闭时全部停用）；改动即时保存，下一次按键即生效，无需重启输入法。";
const FZ_PAIRS: [&str; 5] = ["an / ang", "en / eng", "in / ing", "ian / iang", "uan / uang"];
const FZ_PAIR_NAMES: [&str; 5] = ["an-ang", "en-eng", "in-ing", "ian-iang", "uan-uang"];

const T_SHIFT_R: &str = "右Shift 切换中英文（打到一半也能直接切过去）";
const T_SHIFT_L: &str = "左Shift 切换中英文";
const T_KEYS_CAPS: &str = "CapsLock 按下时：";
const T_EN: &str = "中文模式显示英文候选（打英文时候选里可直接选英文词）";
const T_PUNCT: &str = "网址/路径智能标点（。→. 、→\\ 打网址和 D:\\路径不用切英文）";
const T_KEYS_HINT: &str = "前三项按键改动会在保存时自动重启输入法服务（约 2 秒，正在打字请先停手）。\n英文候选开关即时生效：关闭后 hello / OK 这类纯英文词条不再出现在候选里，含中文的词条不受影响；输入法 v 菜单、剪贴板列表也不会被它误伤。\n智能标点即时生效：网址（www.a.com）里的 。 自动出 .、路径（D:\\软件）里自动出 : 和 \\，关掉即恢复原生标点。";

const T_PAGE: &str = "默认显示：";
const T_PAGE_HINT: &str = "20 条是下限、50 条是上限（超出部分自动丢弃最旧的）。\n在输入法剪贴板列表里按 m 键（或 + 键）每次多看 10 条，翻页用 - / = 或鼠标滚轮。";
const T_GC: &str = "未展开时每行：";
const T_GE: &str = "展开栏每行：";
const T_GRID_HINT: &str = "「未展开时每行」= 平时那条单行候选显示几个；\n「展开栏每行」= 按 ↓ 展开成多行网格后，每行显示几个（默认 6）。\n保存后即时生效，不用重启输入法；正在输入的候选栏会在下一次按键时按新列数排版。";
const T_CLEAR: &str = "清空剪贴板历史缓存：删除 clipboard-cache.txt 里的全部内容，不可恢复。";
const T_NATIVE: &str = "托盘图标右键菜单里的「输入法设置 (S)」打开的就是本窗口。\n小狼毫自带的设置对话框（配色 / 字体 / 候选窗口样式）用下面的按钮打开。";

const CAPS_TEXTS: [&str; 3] = ["清空输入", "切换中英文", "屏蔽"];
const CAPS_VALS: [&str; 3] = ["clear", "commit_code", "noop"];

#[derive(Default, Clone, Copy)]
struct Geo {
    cards: [RECT; 7],
    chk_fuzzy: RECT,
    lbl_fz_state: RECT,
    lbl_fz_pair: RECT,
    chk_pair: [RECT; 5],
    lbl_fz_hint: RECT,
    chk_sr: RECT,
    chk_sl: RECT,
    lbl_caps: RECT,
    fld_caps: RECT,
    chk_en: RECT,
    lbl_en_state: RECT,
    chk_punct: RECT,
    lbl_keys_hint: RECT,
    lbl_page: RECT,
    fld_page: RECT,
    btn_page: RECT,
    lbl_page_hint: RECT,
    lbl_gc: RECT,
    fld_gc: RECT,
    lbl_ge: RECT,
    fld_ge: RECT,
    btn_grid: RECT,
    lbl_grid_state: RECT,
    lbl_grid_hint: RECT,
    lbl_clear: RECT,
    btn_cc: RECT,
    btn_cf: RECT,
    tb_files: RECT,
    lbl_native: RECT,
    btn_native: RECT,
    cw: i32,
    content_h: i32,
}

pub struct SettingsPage {
    pub hwnd: HWND,
    pub dpi: i32,
    pub rime: PathBuf,
    pub fonts: Option<Fonts>,
    vp: RECT,
    scroll: i32,
    s: data::Settings,
    grid: data::Grid,
    fz: data::Fuzzy,
    en: bool,
    punct: bool,
    keys: data::Keys,
    page_sel: i32,
    col_sel: i32,
    row_sel: i32,
    open: u8, // 0 无 / 1 page / 2 折叠列 / 3 展开列 / 4 caps
    pop_hover: i32,
    hover: u32,
    down: u32,
    file_scroll: i32,
}

impl SettingsPage {
    pub fn new(rime: &Path) -> Self {
        let mut p = Self {
            hwnd: HWND::default(),
            dpi: 96,
            rime: rime.to_path_buf(),
            fonts: None,
            vp: RECT::default(),
            scroll: 0,
            s: data::Settings::default(),
            grid: data::Grid::default(),
            fz: data::Fuzzy::default(),
            en: true,
            punct: true,
            keys: data::Keys::default(),
            page_sel: data::MIN_PAGE,
            col_sel: data::GRID_COLS_COLLAPSED_DEFAULT,
            row_sel: data::GRID_COLS_EXPANDED_DEFAULT,
            open: 0,
            pop_hover: -1,
            hover: 0,
            down: 0,
            file_scroll: 0,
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

    /// 页面绘制区域：横向占满客户区（C# 的 pageHost 就是整宽），纵向取主框架给的视口
    fn page(&self) -> RECT {
        let mut c = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut c);
        }
        rect(0, self.vp.top, c.right.max(1), self.vp.bottom)
    }

    /// 从磁盘重读全部设置（对应 C# RefreshAll）
    fn reload(&mut self) {
        let p = self.paths();
        self.s = data::Settings::load(&p);
        self.grid = data::Grid::load(&p);
        self.fz = data::Fuzzy::load(&p);
        self.en = data::load_en_candidates(&p);
        self.punct = data::load_smart_punct(&p);
        self.keys = data::load_keys(&p);
        self.page_sel = self.s.page_size;
        self.col_sel = self.grid.collapsed;
        self.row_sel = self.grid.expanded;
    }

    fn file_lines(&self) -> Vec<String> {
        let p = self.paths();
        vec![
            format!("剪贴板历史：{}", p.clip.display()),
            format!("常用语：{}", p.fav.display()),
            format!("个人词库：{}", p.mydict.display()),
            format!("设置：{}", p.set.display()),
            format!("语音设置：{}", p.voice.display()),
            format!("模糊音设置：{}", p.fuzzy.display()),
            format!("英文候选设置：{}", p.cand.display()),
            format!("中英切换按键：{}", p.default_custom.display()),
            String::new(),
            "提示：改完这里的内容后无需重启输入法；输入法每次打开 v 菜单都会重新读取。".to_string(),
            "若在输入法里改了内容想在这里看到，点「重新载入」即可。".to_string(),
        ]
    }

    /// 计算所有控件矩形（客户区绝对坐标，已含滚动偏移）
    fn geo(&self) -> Geo {
        let dpi = self.dpi;
        let sc = |v: i32| ui::sc(v, dpi);
        let pg = self.page();
        let scroll = self.scroll;
        // C# 内容宽 = 客户宽 - 17(原生滚动条) - 32(左右各 16)
        let cw = ((pg.right - pg.left) - sc(17) - sc(32)).max(sc(240));
        let x0 = pg.left + sc(16);
        // 页面坐标 y=0 对应 C# 的 pageHost 顶部（= 框架 vp.top，即标签栏正下方）
        // 卡片在页面坐标 y=16 处 ⇒ 客户区 vp.top+16（与 C# 基准图一致）
        let py = pg.top;
        let yo = |v: i32| py + sc(v) - scroll;
        let rx = |x: i32| x0 + sc(x);
        let rw = |x: i32, y: i32, wp: i32, hh: i32| {
            rect(rx(x), yo(y), rx(x) + wp, yo(y) + sc(hh))
        };

        let fonts = self.fonts.unwrap_or_else(|| Fonts::new(dpi));
        let hdc = unsafe { GetDC(None) };
        let dd = Draw::new(hdc);
        let tw = |t: &str, f: HFONT| dd.text_width(t, f);

        let mut g = Geo::default();
        g.cw = cw;
        g.content_h = sc(1294);

        let tops = [6, 244, 524, 672, 852, 980, 1168];
        let hts = [216, 268, 136, 168, 116, 176, 110];
        for i in 0..7 {
            // 卡片按页面坐标 left=16；卡内控件坐标是「卡片相对」，故 rx 已含 16
            g.cards[i] = rw(0, tops[i], cw, hts[i]);
        }

        // 卡1 模糊音
        let c1 = tops[0];
        g.chk_fuzzy = rw(18, c1 + 34, tw(T_CHK_FUZZY, fonts.ui) + sc(26), 20);
        g.lbl_fz_state = rw(cw - sc(340), c1 + 36, sc(320), 20);
        g.lbl_fz_pair = rw(18, c1 + 64, tw(T_FZ_PAIR, fonts.hint) + sc(6), 20);
        for i in 0..5 {
            g.chk_pair[i] = rw(18 + i as i32 * 136, c1 + 86, tw(FZ_PAIRS[i], fonts.ui) + sc(26), 20);
        }
        g.lbl_fz_hint = rw(18, c1 + 116, cw - sc(36), 92);

        // 卡2 按键
        let c2 = tops[1];
        g.chk_sr = rw(18, c2 + 32, tw(T_SHIFT_R, fonts.ui) + sc(26), 20);
        g.chk_sl = rw(18, c2 + 60, tw(T_SHIFT_L, fonts.ui) + sc(26), 20);
        g.lbl_caps = rw(18, c2 + 94, tw(T_KEYS_CAPS, fonts.ui) + sc(6), 20);
        g.fld_caps = rw(150, c2 + 90, 160, 30);
        g.chk_en = rw(18, c2 + 132, tw(T_EN, fonts.ui) + sc(26), 20);
        g.lbl_en_state = rw(cw - sc(320), c2 + 134, sc(304), 20);
        g.chk_punct = rw(18, c2 + 160, tw(T_PUNCT, fonts.ui) + sc(26), 20);
        g.lbl_keys_hint = rw(18, c2 + 192, cw - sc(36), 64);

        // 卡3 默认条数
        let c3 = tops[2];
        g.lbl_page = rw(18, c3 + 36, tw(T_PAGE, fonts.ui) + sc(6), 20);
        g.fld_page = rw(90, c3 + 30, 92, 30);
        g.btn_page = rw(192, c3 + 30, 88, 30);
        g.lbl_page_hint = rw(18, c3 + 74, cw - sc(36), 56);

        // 卡4 网格列数
        let c4 = tops[3];
        g.lbl_gc = rw(18, c4 + 38, tw(T_GC, fonts.ui) + sc(6), 20);
        g.fld_gc = rw(130, c4 + 32, 92, 30);
        g.lbl_ge = rw(246, c4 + 38, tw(T_GE, fonts.ui) + sc(6), 20);
        g.fld_ge = rw(348, c4 + 32, 92, 30);
        g.btn_grid = rw(456, c4 + 32, 88, 30);
        g.lbl_grid_state = rw(18, c4 + 72, cw - sc(36), 20);
        g.lbl_grid_hint = rw(18, c4 + 98, cw - sc(36), 60);

        // 卡5 清理
        let c5 = tops[4];
        g.lbl_clear = rw(18, c5 + 34, cw - sc(36), 36);
        g.btn_cc = rw(18, c5 + 76, 170, 32);
        g.btn_cf = rw(200, c5 + 76, 170, 32);

        // 卡6 文件位置
        let c6 = tops[5];
        g.tb_files = rw(18, c6 + 32, sc(860), 134);

        // 卡7 原生设置
        let c7 = tops[6];
        g.lbl_native = rw(18, c7 + 34, cw - sc(36), 36);
        g.btn_native = rw(18, c7 + 74, 200, 32);

        unsafe {
            ReleaseDC(None, hdc);
        }
        g
    }

    // ------------------------------------------------------------ 绘制小工具
    /// 单行标签：先铺 BG 灰条（C# Label.BackColor = Theme.Bg），再画字
    fn lbl(&self, d: &Draw, r: RECT, text: &str, font: HFONT, c: Rgb) {
        d.fill(r, BG);
        d.text_left(r, text, font, c);
    }
    fn para(&self, d: &Draw, r: RECT, text: &str, font: HFONT, c: Rgb) {
        d.fill(r, BG);
        d.text_wrap(r, text, font, c);
    }
    /// 勾选框行：13x13 原生蓝底白勾 + 文字
    fn chk(&self, d: &Draw, fonts: &Fonts, row: RECT, checked: bool, enabled: bool, label: &str) {
        let s = |v: i32| self.sc(v);
        d.fill(row, BG);
        let cb = rect(row.left, row.top + s(4), row.left + s(13), row.top + s(17));
        if checked {
            let fill = if enabled { (0u8, 95u8, 184u8) } else { (198, 198, 204) };
            d.round_rect(cb, 2, fill, None);
            let w = (255, 255, 255);
            let x = cb.left;
            let y = cb.top;
            // 白勾（两像素粗，分两笔避免锯齿）
            d.line(x + s(3), y + s(7), x + s(6), y + s(10), w);
            d.line(x + s(3), y + s(8), x + s(6), y + s(11), w);
            d.line(x + s(6), y + s(10), x + s(10), y + s(4), w);
            d.line(x + s(7), y + s(10), x + s(10), y + s(5), w);
        } else {
            d.round_rect(cb, 2, (255, 255, 255), Some(if enabled { (170, 170, 176) } else { (212, 212, 217) }));
        }
        let tc = if enabled { TEXT } else { DIS_TEXT };
        d.text_left(rect(row.left + s(20), row.top, row.right, row.bottom), label, fonts.ui, tc);
    }
    /// 下拉框：白底圆角 + 右侧浅灰箭头区 + 深色小三角
    fn combo(&self, d: &Draw, fonts: &Fonts, r: RECT, text: &str) {
        let s = |v: i32| self.sc(v);
        ui::paint_field(d, r, false, false, self.dpi);
        let aw = s(22);
        let ar = rect(r.right - aw + s(1), r.top + s(2), r.right - s(1), r.bottom - s(2));
        d.round_rect(ar, s(6), (245, 245, 247), None);
        let cx = (ar.left + ar.right) / 2;
        let cy = (ar.top + ar.bottom) / 2;
        for i in 0..4 {
            d.hline(cx - s(4) + i, cx + s(4) - i, cy - s(2) + i, (90, 90, 95));
        }
        d.text_left(rect(r.left + s(10), r.top, r.right - aw, r.bottom), text, fonts.ui, TEXT);
    }

    fn btn(r: RECT, label: &str, kind: u8, id: u32) -> ui::Btn {
        ui::Btn::new(label, kind, r.left, r.top, r.right - r.left, r.bottom - r.top, id)
    }

    /// 下拉弹层矩形 + 选项
    fn popup(&self, g: &Geo) -> Option<(RECT, Vec<String>)> {
        if self.open == 0 {
            return None;
        }
        let (anchor, items): (RECT, Vec<String>) = match self.open {
            1 => (g.fld_page, (0..4).map(|i| (data::MIN_PAGE + i * data::STEP).to_string()).collect()),
            2 => (g.fld_gc, (1..=12).map(|v| v.to_string()).collect()),
            3 => (g.fld_ge, (1..=12).map(|v| v.to_string()).collect()),
            _ => (g.fld_caps, CAPS_TEXTS.iter().map(|v| v.to_string()).collect()),
        };
        let ih = self.sc(24);
        let h = ih * items.len() as i32 + self.sc(6);
        let mut top = anchor.bottom + self.sc(2);
        let lim = self.vp.bottom - self.sc(4);
        if top + h > lim {
            top = (anchor.top - h - self.sc(2)).max(self.vp.top + self.sc(2));
        }
        let r = rect(anchor.left, top, anchor.left + (anchor.right - anchor.left), top + h);
        Some((r, items))
    }

    fn paint_popup(&self, d: &Draw, fonts: &Fonts, g: &Geo) {
        let (r, items) = match self.popup(g) {
            Some(v) => v,
            None => return,
        };
        d.round_rect(r, self.sc(8), (255, 255, 255), Some((180, 180, 186)));
        let ih = self.sc(24);
        for (i, it) in items.iter().enumerate() {
            let ir = rect(r.left + self.sc(4), r.top + self.sc(3) + ih * i as i32, r.right - self.sc(4), r.top + self.sc(3) + ih * (i as i32 + 1));
            if self.pop_hover == i as i32 {
                d.round_rect(ir, self.sc(5), (232, 240, 254), None);
            }
            d.text_left(rect(ir.left + self.sc(8), ir.top, ir.right, ir.bottom), it, fonts.ui, TEXT);
        }
    }

    /// 右侧 17px 滚动条（Win10 观感）
    fn paint_bar(&self, d: &Draw, g: &Geo) {
        let pg = self.page();
        let view = pg.bottom - pg.top;
        if g.content_h <= view {
            return;
        }
        let w = self.sc(17);
        let x = pg.right - w;
        d.fill(rect(x, pg.top, pg.right, pg.bottom), (240, 240, 240));
        let ratio = view as f32 / g.content_h as f32;
        let th = ((view as f32) * ratio) as i32;
        let maxs = (g.content_h - view) as f32;
        let t = if maxs > 0.0 { (self.scroll as f32 / maxs).clamp(0.0, 1.0) } else { 0.0 };
        let ty = pg.top + (((view - th) as f32) * t) as i32;
        d.round_rect(rect(x + self.sc(3), ty + self.sc(2), pg.right - self.sc(3), ty + th - self.sc(2)), self.sc(4), (205, 205, 210), None);
    }

    // ------------------------------------------------------------ 行为
    fn apply_keys(&mut self, what: &str, ctx: &mut Ctx) {
        let p = self.paths();
        let k = self.keys.clone();
        data::write_keys_files(&p, &k); // 写盘很快，同步做
        ctx.set_status(format!("{} 已保存，正在重启输入法服务（约 2 秒）…", what), true);
        // 重启会 taskkill + spawn + sleep，必须后台线程（C# 同）
        std::thread::spawn(move || {
            data::restart_weasel();
        });
        self.inv();
    }

    fn save_page(&mut self, ctx: &mut Ctx) {
        let p = self.paths();
        let mut v = self.page_sel;
        if v < data::MIN_PAGE {
            v = data::MIN_PAGE;
        }
        if v > data::MAX_PAGE {
            v = data::MAX_PAGE;
        }
        let mut st = data::Settings::load(&p); // 先读再改，避免覆盖防误触字段
        st.page_size = v;
        st.save(&p);
        self.s = st;
        ctx.set_status(format!("默认显示条数已保存为 {} 条", v), true);
        self.inv();
    }

    fn save_grid(&mut self, ctx: &mut Ctx) {
        let p = self.paths();
        let cl = |v: i32| v.clamp(data::GRID_COLS_MIN, data::GRID_COLS_MAX);
        let c = cl(self.col_sel);
        let e = cl(self.row_sel);
        let gr = data::Grid { collapsed: c, expanded: e };
        gr.save(&p);
        self.grid = gr;
        self.col_sel = c;
        self.row_sel = e;
        ctx.set_status(format!("候选栏每行数量已保存：未展开 {} 个 / 展开 {} 个", c, e), true);
        self.inv();
    }

    fn act(&mut self, id: u32, ctx: &mut Ctx) {
        let p = self.paths();
        match id {
            ID_CHK_FUZZY => {
                self.fz.nasal = !self.fz.nasal;
                self.fz.save(&p);
                let on = self.fz.nasal;
                ctx.set_status(
                    format!("前后鼻音模糊已保存：{}（下一次按键生效）", if on { "开启" } else { "关闭" }),
                    true,
                );
                self.inv();
            }
            ID_P0..=105 => {
                let i = (id - ID_P0) as usize;
                let v = !match i {
                    0 => self.fz.an_ang,
                    1 => self.fz.en_eng,
                    2 => self.fz.in_ing,
                    3 => self.fz.ian_iang,
                    _ => self.fz.uan_uang,
                };
                match i {
                    0 => self.fz.an_ang = v,
                    1 => self.fz.en_eng = v,
                    2 => self.fz.in_ing = v,
                    3 => self.fz.ian_iang = v,
                    _ => self.fz.uan_uang = v,
                }
                self.fz.save(&p);
                ctx.set_status(
                    format!("「{}」模糊已保存：{}（下一次按键生效）", FZ_PAIR_NAMES[i], if v { "开" } else { "关" }),
                    true,
                );
                self.inv();
            }
            ID_SHIFT_R => {
                self.keys.shift_r = !self.keys.shift_r;
                self.apply_keys("右Shift 切换中英文", ctx);
            }
            ID_SHIFT_L => {
                self.keys.shift_l = !self.keys.shift_l;
                self.apply_keys("左Shift 切换中英文", ctx);
            }
            ID_EN => {
                self.en = !self.en;
                data::save_en_candidates(&p, self.en);
                ctx.set_status(
                    format!("英文候选已保存：{}（下一次按键生效）", if self.en { "显示" } else { "隐藏" }),
                    true,
                );
                self.inv();
            }
            ID_PUNCT => {
                self.punct = !self.punct;
                data::save_smart_punct(&p, self.punct);
                ctx.set_status(
                    format!("智能标点已保存：{}（1 秒内生效，不用重启）", if self.punct { "开" } else { "关" }),
                    true,
                );
                self.inv();
            }
            ID_PAGE_SAVE => self.save_page(ctx),
            ID_GRID_SAVE => self.save_grid(ctx),
            ID_CLEAR_CLIP => {
                let msg = "确定清理剪贴板历史缓存？\n\n这会删除 clipboard-cache.txt 的全部内容，不可恢复。";
                if dlg::show(self.hwnd, self.dpi, "清理缓存 · 二次确认", msg, &[], "确定", true).is_some() {
                    data::save_clipboard(&p, &[]);
                    ctx.set_status("剪贴板缓存已清理", true);
                    self.inv();
                }
            }
            ID_CLEAR_FAV => {
                let msg = "确定清空全部常用语？\n\n这会删除 favorites.dict.yaml 里的全部词条，不可恢复。";
                if dlg::show(self.hwnd, self.dpi, "清空常用语 · 二次确认", msg, &[], "确定", true).is_some() {
                    data::save_favorites(&p, &[]);
                    ctx.set_status("常用语已清空", true);
                    self.inv();
                }
            }
            ID_NATIVE => {
                let dir = r"C:\Program Files\Rime\weasel-0.17.4";
                let mut real = format!("{}\\WeaselDeployer.real.exe", dir);
                if !Path::new(&real).exists() {
                    real = format!("{}\\WeaselDeployer.exe", dir);
                }
                match Command::new(&real).spawn() {
                    Ok(_) => ctx.set_status("已打开小狼毫原生设置", true),
                    Err(_) => ctx.set_status(format!("打不开：{}", real), false),
                }
                self.inv();
            }
            _ => {}
        }
    }

    /// 命中测试：返回控件 id（0 表示空白）
    fn hit_id(&self, g: &Geo, x: i32, y: i32) -> u32 {
        let rows: [(RECT, u32); 13] = [
            (g.chk_fuzzy, ID_CHK_FUZZY),
            (g.chk_pair[0], ID_P0),
            (g.chk_pair[1], ID_P0 + 1),
            (g.chk_pair[2], ID_P0 + 2),
            (g.chk_pair[3], ID_P0 + 3),
            (g.chk_pair[4], ID_P0 + 4),
            (g.chk_sr, ID_SHIFT_R),
            (g.chk_sl, ID_SHIFT_L),
            (g.chk_en, ID_EN),
            (g.chk_punct, ID_PUNCT),
            (g.btn_page, ID_PAGE_SAVE),
            (g.btn_grid, ID_GRID_SAVE),
            (g.btn_cc, ID_CLEAR_CLIP),
        ];
        for (r, id) in rows {
            if ui::hit(r, x, y) {
                return id;
            }
        }
        let rows2: [(RECT, u32); 4] = [
            (g.btn_cf, ID_CLEAR_FAV),
            (g.btn_native, ID_NATIVE),
            (g.fld_caps, ID_F_CAPS),
            (g.fld_page, ID_F_PAGE),
        ];
        for (r, id) in rows2 {
            if ui::hit(r, x, y) {
                return id;
            }
        }
        if ui::hit(g.fld_gc, x, y) {
            return ID_F_GC;
        }
        if ui::hit(g.fld_ge, x, y) {
            return ID_F_GE;
        }
        if ui::hit(g.tb_files, x, y) {
            return ID_TB_FILES;
        }
        0
    }

    fn pick(&mut self, i: usize, ctx: &mut Ctx) {
        match self.open {
            1 => self.page_sel = data::MIN_PAGE + i as i32 * data::STEP,
            2 => self.col_sel = i as i32 + 1,
            3 => self.row_sel = i as i32 + 1,
            _ => {
                let v = CAPS_VALS[i.min(2)].to_string();
                if self.keys.caps != v {
                    self.keys.caps = v;
                    self.apply_keys("CapsLock 行为", ctx);
                }
            }
        }
        self.open = 0;
        self.inv();
    }
}

impl Page for SettingsPage {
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
        // 视口变小后滚动位置需要夹紧
        let g = self.geo();
        let view = (vp.bottom - vp.top).max(1);
        self.scroll = self.scroll.clamp(0, (g.content_h - view).max(0));
    }
    fn scrollable(&self) -> bool {
        true
    }
    fn scroll_by(&mut self, dy: i32, _vp: RECT) {
        let g = self.geo();
        let view = (self.vp.bottom - self.vp.top).max(1);
        self.scroll = (self.scroll + dy).clamp(0, (g.content_h - view).max(0));
    }
    fn on_show(&mut self, _ctx: &mut Ctx) {
        self.reload();
    }

    fn paint(&mut self, d: &Draw, _vp: RECT) {
        let g = self.geo();
        let fonts = self.fonts.unwrap_or_else(|| Fonts::new(self.dpi));
        let pg = self.page();
        d.push_clip(pg);
        d.fill(pg, BG);

        // 卡片 + 标题（标题带 BG 灰条）
        let titles: [(&str, Rgb); 7] = [
            (T_FUZZY_CARD, TEXT),
            (T_KEYS_CARD, TEXT),
            (T_PAGE_CARD, TEXT),
            (T_GRID_CARD, TEXT),
            (T_CLEAR_CARD, DANGER),
            (T_FILES_CARD, TEXT),
            (T_NATIVE_CARD, TEXT),
        ];
        for i in 0..7 {
            ui::card(d, g.cards[i], self.dpi);
            let (t, c) = titles[i];
            let tr = rect(
                g.cards[i].left + self.sc(16),
                g.cards[i].top + self.sc(11),
                g.cards[i].left + self.sc(16) + d.text_width(t, fonts.card) + self.sc(2),
                g.cards[i].top + self.sc(29),
            );
            d.fill(tr, BG);
            d.text_left(tr, t, fonts.card, c);
        }

        // ---- 卡1 模糊音
        self.chk(d, &fonts, g.chk_fuzzy, self.fz.nasal, true, T_CHK_FUZZY);
        let (st, sc_) = if self.fz.nasal {
            ("当前：开启（模糊词保留并显示真实拼音）", GREEN)
        } else {
            ("当前：关闭（只显示与输入完全一致的词）", TERT)
        };
        self.lbl(d, g.lbl_fz_state, st, fonts.ui, sc_);
        self.lbl(d, g.lbl_fz_pair, T_FZ_PAIR, fonts.hint, SUB);
        let pair_on = [self.fz.an_ang, self.fz.en_eng, self.fz.in_ing, self.fz.ian_iang, self.fz.uan_uang];
        for i in 0..5 {
            self.chk(d, &fonts, g.chk_pair[i], pair_on[i], self.fz.nasal, FZ_PAIRS[i]);
        }
        self.para(d, g.lbl_fz_hint, T_FZ_HINT, fonts.hint, SUB);

        // ---- 卡2 按键
        self.chk(d, &fonts, g.chk_sr, self.keys.shift_r, true, T_SHIFT_R);
        self.chk(d, &fonts, g.chk_sl, self.keys.shift_l, true, T_SHIFT_L);
        self.lbl(d, g.lbl_caps, T_KEYS_CAPS, fonts.ui, TEXT);
        let caps_i = match self.keys.caps.as_str() {
            "commit_code" => 1,
            "noop" => 2,
            _ => 0,
        };
        self.combo(d, &fonts, g.fld_caps, CAPS_TEXTS[caps_i]);
        self.chk(d, &fonts, g.chk_en, self.en, true, T_EN);
        let (est, esc) = if self.en { ("当前：显示英文候选", GREEN) } else { ("当前：隐藏英文候选", TERT) };
        self.lbl(d, g.lbl_en_state, est, fonts.ui, esc);
        self.chk(d, &fonts, g.chk_punct, self.punct, true, T_PUNCT);
        self.para(d, g.lbl_keys_hint, T_KEYS_HINT, fonts.hint, SUB);

        // ---- 卡3 默认条数
        self.lbl(d, g.lbl_page, T_PAGE, fonts.ui, TEXT);
        self.combo(d, &fonts, g.fld_page, &self.page_sel.to_string());
        let b = Self::btn(g.btn_page, "保存", ui::BTN_PRIMARY, ID_PAGE_SAVE);
        ui::paint_btn(d, &b, &fonts, self.dpi, self.hover == ID_PAGE_SAVE, self.down == ID_PAGE_SAVE);
        self.para(d, g.lbl_page_hint, T_PAGE_HINT, fonts.hint, SUB);

        // ---- 卡4 网格列数
        self.lbl(d, g.lbl_gc, T_GC, fonts.ui, TEXT);
        self.combo(d, &fonts, g.fld_gc, &self.col_sel.to_string());
        self.lbl(d, g.lbl_ge, T_GE, fonts.ui, TEXT);
        self.combo(d, &fonts, g.fld_ge, &self.row_sel.to_string());
        let b = Self::btn(g.btn_grid, "保存", ui::BTN_PRIMARY, ID_GRID_SAVE);
        ui::paint_btn(d, &b, &fonts, self.dpi, self.hover == ID_GRID_SAVE, self.down == ID_GRID_SAVE);
        self.lbl(
            d,
            g.lbl_grid_state,
            &format!("当前：未展开 {} 个 / 展开 {} 个", self.grid.collapsed, self.grid.expanded),
            fonts.hint,
            TERT,
        );
        self.para(d, g.lbl_grid_hint, T_GRID_HINT, fonts.hint, SUB);

        // ---- 卡5 清理
        self.para(d, g.lbl_clear, T_CLEAR, fonts.hint, SUB);
        let b = Self::btn(g.btn_cc, "清理剪贴板缓存", ui::BTN_DANGER, ID_CLEAR_CLIP);
        ui::paint_btn(d, &b, &fonts, self.dpi, self.hover == ID_CLEAR_CLIP, self.down == ID_CLEAR_CLIP);
        let b = Self::btn(g.btn_cf, "清空全部常用语", ui::BTN_DANGER, ID_CLEAR_FAV);
        ui::paint_btn(d, &b, &fonts, self.dpi, self.hover == ID_CLEAR_FAV, self.down == ID_CLEAR_FAV);

        // ---- 卡6 文件位置（只读多行，滚轮在框内滚动）
        ui::paint_field(d, g.tb_files, false, true, self.dpi);
        let lh = self.sc(16);
        let inner = rect(g.tb_files.left + self.sc(1), g.tb_files.top + self.sc(6), g.tb_files.right - self.sc(1), g.tb_files.bottom - self.sc(6));
        d.push_clip(inner);
        let lines = self.file_lines();
        let mut y = inner.top - self.file_scroll;
        for l in &lines {
            // 空行不调用 DrawTextW：gdi 传空串时 cchText=0 会被当成 NUL 结尾字符串而越界读
            if !l.is_empty() && y + lh > inner.top && y < inner.bottom {
                d.text_left(rect(inner.left + self.sc(9), y, inner.right - self.sc(4), y + lh), l, fonts.ui, SUB);
            }
            y += lh;
        }
        d.pop_clip();

        // ---- 卡7 原生设置
        self.para(d, g.lbl_native, T_NATIVE, fonts.hint, SUB);
        let b = Self::btn(g.btn_native, "打开小狼毫原生设置", ui::BTN_PRIMARY, ID_NATIVE);
        ui::paint_btn(d, &b, &fonts, self.dpi, self.hover == ID_NATIVE, self.down == ID_NATIVE);

        self.paint_popup(d, &fonts, &g);
        self.paint_bar(d, &g);
        d.pop_clip();
    }

    fn on_mouse_move(&mut self, x: i32, y: i32, _ctx: &mut Ctx) {
        let g = self.geo();
        let mut hov = 0u32;
        let ids = [
            ID_CHK_FUZZY,
            ID_P0,
            ID_P0 + 1,
            ID_P0 + 2,
            ID_P0 + 3,
            ID_P0 + 4,
            ID_SHIFT_R,
            ID_SHIFT_L,
            ID_EN,
            ID_PUNCT,
            ID_PAGE_SAVE,
            ID_GRID_SAVE,
            ID_CLEAR_CLIP,
            ID_CLEAR_FAV,
            ID_NATIVE,
            ID_F_CAPS,
            ID_F_PAGE,
            ID_F_GC,
            ID_F_GE,
        ];
        let rs: [RECT; 19] = [
            g.chk_fuzzy,
            g.chk_pair[0],
            g.chk_pair[1],
            g.chk_pair[2],
            g.chk_pair[3],
            g.chk_pair[4],
            g.chk_sr,
            g.chk_sl,
            g.chk_en,
            g.chk_punct,
            g.btn_page,
            g.btn_grid,
            g.btn_cc,
            g.btn_cf,
            g.btn_native,
            g.fld_caps,
            g.fld_page,
            g.fld_gc,
            g.fld_ge,
        ];
        for i in 0..ids.len() {
            if ui::hit(rs[i], x, y) {
                hov = ids[i];
                break;
            }
        }
        let mut ph = -1;
        if let Some((r, items)) = self.popup(&g) {
            let ih = self.sc(24);
            for i in 0..items.len() {
                let ir = rect(r.left, r.top + self.sc(3) + ih * i as i32, r.right, r.top + self.sc(3) + ih * (i as i32 + 1));
                if ui::hit(ir, x, y) {
                    ph = i as i32;
                }
            }
        }
        if hov != self.hover || ph != self.pop_hover {
            self.hover = hov;
            self.pop_hover = ph;
            self.inv();
        }
    }

    fn on_lbutton_down(&mut self, x: i32, y: i32, ctx: &mut Ctx) -> bool {
        let g = self.geo();
        // 弹层优先
        if let Some((r, items)) = self.popup(&g) {
            if ui::hit(r, x, y) {
                let ih = self.sc(24);
                for i in 0..items.len() {
                    let ir = rect(r.left, r.top + self.sc(3) + ih * i as i32, r.right, r.top + self.sc(3) + ih * (i as i32 + 1));
                    if ui::hit(ir, x, y) {
                        self.pick(i, ctx);
                        return true;
                    }
                }
                return true;
            }
            self.open = 0;
            self.inv();
            // 落回下方控件继续判断
        }
        let id = self.hit_id(&g, x, y);
        self.down = id;
        match id {
            ID_F_CAPS => self.open = 4,
            ID_F_PAGE => self.open = 1,
            ID_F_GC => self.open = 2,
            ID_F_GE => self.open = 3,
            0 => {}
            _ => self.act(id, ctx),
        }
        if id != 0 {
            self.inv();
            return true;
        }
        false
    }

    fn on_lbutton_up(&mut self, _x: i32, _y: i32, _ctx: &mut Ctx) {
        if self.down != 0 {
            self.down = 0;
            self.inv();
        }
    }

    fn on_mouse_wheel(&mut self, x: i32, y: i32, delta: i32, _ctx: &mut Ctx) -> bool {
        let g = self.geo();
        if ui::hit(g.tb_files, x, y) {
            let lh = self.sc(16);
            let view = g.tb_files.bottom - g.tb_files.top - self.sc(12);
            let total = self.file_lines().len() as i32 * lh;
            let step = if delta > 0 { -lh } else { lh };
            let mx = (total - view).max(0);
            self.file_scroll = (self.file_scroll + step).clamp(0, mx);
            self.inv();
            return true;
        }
        false
    }
}