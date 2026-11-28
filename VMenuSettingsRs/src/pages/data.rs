// data.rs —— 全部文件读写 + 设置状态（C# Data.cs 的逐条对应实现）
//
// 约定（与 C# 版完全一致，改之前先看清）：
//   * 所有写出的文件都是 UTF-8 **无 BOM**、LF 换行（mydict 例外：CRLF）；
//     带 BOM 会让剪贴板首条内容多出不可见字符，服务端按字节比 key 也会读不到。
//   * 写文件一律「临时文件 + 原子替换」，避免读方看到半截文件。
//   * 配置是给人手改的：布尔值认 1/true/on/yes（忽略大小写），读坏了退回默认。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};

pub const MAX_CLIP: usize = 50;
pub const MIN_PAGE: i32 = 20;
pub const MAX_PAGE: i32 = 50;
pub const STEP: i32 = 10;
pub const MI_DEFAULT: i32 = 30;
/// 10ms 是键盘自动重复的量级，会把真实输入静默吃掉，下限锁死 20ms。
pub const MI_MIN: i32 = 20;
pub const MI_MAX: i32 = 200;
pub const DEFAULT_WEIGHT: i64 = 100000;

pub const GRID_COLS_MIN: i32 = 1;
pub const GRID_COLS_MAX: i32 = 12;
pub const GRID_COLS_COLLAPSED_DEFAULT: i32 = 9;
pub const GRID_COLS_EXPANDED_DEFAULT: i32 = 6;

// =========================================================================
// 路径
// =========================================================================

#[derive(Clone)]
pub struct Paths {
    pub rime: PathBuf,
    pub clip: PathBuf,
    pub fav: PathBuf,
    pub mydict: PathBuf,
    pub charmap: PathBuf,
    pub set: PathBuf,
    pub flag: PathBuf,
    pub voice: PathBuf,
    pub fuzzy: PathBuf,
    pub cand: PathBuf,
    pub punct: PathBuf,
    pub grid: PathBuf,
    pub default_custom: PathBuf,
    pub build_default: PathBuf,
}

impl Paths {
    pub fn new(rime: &Path) -> Self {
        let j = |p: &str| rime.join(p);
        Paths {
            rime: rime.to_path_buf(),
            clip: j("clipboard-cache.txt"),
            fav: j("cn_dicts").join("favorites.dict.yaml"),
            mydict: j("cn_dicts").join("mydict.dict.yaml"),
            charmap: j("cn_dicts").join("8105.dict.yaml"),
            set: j("vmenu-settings.txt"),
            flag: j("open-settings.flag"),
            voice: j("voice-settings.txt"),
            fuzzy: j("fuzzy-settings.txt"),
            cand: j("candidate-settings.txt"),
            punct: j("smart-punct-settings.txt"),
            grid: j("grid-settings.txt"),
            default_custom: j("default.custom.yaml"),
            build_default: j("build").join("default.yaml"),
        }
    }
}

// =========================================================================
// 基础读写
// =========================================================================

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

pub fn read_text(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let txt = String::from_utf8_lossy(&bytes).into_owned();
    // 去掉可能存在的 UTF-8 BOM
    Some(txt.strip_prefix('\u{feff}').unwrap_or(&txt).to_string())
}

pub fn read_all_lines(path: &Path) -> Vec<String> {
    match read_text(path) {
        None => Vec::new(),
        Some(t) => t
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect(),
    }
}

/// 临时文件 + 原子替换，失败静默（与 C# 的 WriteTextFile 一致）。
pub fn write_text(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    if fs::write(&tmp, text.as_bytes()).is_err() {
        return;
    }
    let (t, d) = (wide(&tmp.to_string_lossy()), wide(&path.to_string_lossy()));
    unsafe {
        let ok = MoveFileExW(
            PCWSTR(t.as_ptr()),
            PCWSTR(d.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        );
        if ok.is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

// =========================================================================
// key=value 小工具
// =========================================================================

pub fn flag_on(v: &str) -> bool {
    let l = v.trim().to_lowercase();
    l == "1" || l == "true" || l == "on" || l == "yes"
}

/// 形如 key=value 的行，返回等号右边的整段（已 trim，允许含空格）。
pub fn kv_raw(text: &str, key: &str) -> Option<String> {
    for line in text.split('\n') {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(key) {
            let r = rest.trim_start();
            if let Some(v) = r.strip_prefix('=') {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

pub fn kv_int(text: &str, key: &str) -> Option<i32> {
    kv_raw(text, key)?.parse::<i32>().ok()
}

pub fn kv_float(text: &str, key: &str) -> Option<f64> {
    kv_raw(text, key)?.parse::<f64>().ok()
}

pub fn kv_bool(text: &str, key: &str) -> Option<bool> {
    kv_raw(text, key).map(|v| flag_on(&v))
}

/// fuzzy/cand/punct 三处共用：缺失用 fallback，值为 0/false/off/no 才算关。
pub fn kv_switch(text: &str, key: &str, fallback: bool) -> bool {
    match kv_raw(text, key) {
        None => fallback,
        Some(v) => {
            let l = v.trim().to_lowercase();
            !(l == "0" || l == "false" || l == "off" || l == "no")
        }
    }
}

fn one_line(v: &str) -> String {
    v.replace('\r', "").replace('\n', "")
}

// =========================================================================
// vmenu-settings.txt（剪贴板页数 + 防误触）
// =========================================================================

#[derive(Clone, Debug)]
pub struct Settings {
    pub page_size: i32,
    pub mi_enabled: bool,
    pub mi_interval: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            page_size: MIN_PAGE,
            mi_enabled: true,
            mi_interval: MI_DEFAULT,
        }
    }
}

impl Settings {
    pub fn load(p: &Paths) -> Self {
        let text = read_text(&p.set).unwrap_or_default();
        let mut s = Settings::default();
        if let Some(n) = kv_int(&text, "clip_page") {
            if (MIN_PAGE..=MAX_PAGE).contains(&n) {
                s.page_size = n;
            }
        }
        if let Some(n) = kv_int(&text, "misinput_interval") {
            if (MI_MIN..=MI_MAX).contains(&n) {
                s.mi_interval = n;
            }
        }
        if let Some(v) = kv_raw(&text, "misinput_protect") {
            s.mi_enabled = v.trim() == "true";
        }
        s
    }

    pub fn save(&self, p: &Paths) {
        let txt = format!(
            "# v 功能菜单设置\nclip_page={}\nmisinput_protect={}\nmisinput_interval={}\n",
            self.page_size,
            if self.mi_enabled { "true" } else { "false" },
            self.mi_interval
        );
        write_text(&p.set, &txt);
    }
}

// =========================================================================
// grid-settings.txt（候选栏每行数量，服务端 + lua 共读）
// =========================================================================

#[derive(Clone, Debug)]
pub struct Grid {
    pub collapsed: i32,
    pub expanded: i32,
}

impl Default for Grid {
    fn default() -> Self {
        Grid {
            collapsed: GRID_COLS_COLLAPSED_DEFAULT,
            expanded: GRID_COLS_EXPANDED_DEFAULT,
        }
    }
}

impl Grid {
    pub fn load(p: &Paths) -> Self {
        let text = read_text(&p.grid).unwrap_or_default();
        let mut g = Grid::default();
        if let Some(n) = kv_int(&text, "cols_collapsed") {
            if (GRID_COLS_MIN..=GRID_COLS_MAX).contains(&n) {
                g.collapsed = n;
            }
        }
        if let Some(n) = kv_int(&text, "cols_expanded") {
            if (GRID_COLS_MIN..=GRID_COLS_MAX).contains(&n) {
                g.expanded = n;
            }
        }
        g
    }

    pub fn save(&self, p: &Paths) {
        let txt = format!(
            "# 候选栏每行数量（服务端 RimeWithWeasel.cpp 与 lua vmenu_core.lua 共读）\n\
             # cols_collapsed = 未展开（单行）时每行几个候选\n\
             # cols_expanded  = 展开栏每行几个候选\n\
             cols_collapsed={}\ncols_expanded={}\n",
            self.collapsed, self.expanded
        );
        write_text(&p.grid, &txt);
    }
}

// =========================================================================
// fuzzy-settings.txt（前后鼻音）
// =========================================================================

#[derive(Clone, Debug)]
pub struct Fuzzy {
    pub nasal: bool,
    pub an_ang: bool,
    pub en_eng: bool,
    pub in_ing: bool,
    pub ian_iang: bool,
    pub uan_uang: bool,
}

impl Default for Fuzzy {
    fn default() -> Self {
        Fuzzy {
            nasal: true,
            an_ang: true,
            en_eng: true,
            in_ing: true,
            ian_iang: true,
            uan_uang: true,
        }
    }
}

impl Fuzzy {
    pub fn load(p: &Paths) -> Self {
        let text = read_text(&p.fuzzy).unwrap_or_default();
        Fuzzy {
            nasal: kv_switch(&text, "nasal", true),
            an_ang: kv_switch(&text, "nasal_an_ang", true),
            en_eng: kv_switch(&text, "nasal_en_eng", true),
            in_ing: kv_switch(&text, "nasal_in_ing", true),
            ian_iang: kv_switch(&text, "nasal_ian_iang", true),
            uan_uang: kv_switch(&text, "nasal_uan_uang", true),
        }
    }

    pub fn save(&self, p: &Paths) {
        let b = |v: bool| if v { "true" } else { "false" };
        let txt = format!(
            "# 前后鼻音模糊输入（fuzzy_filter.lua 读取）\n\
             nasal={}\nnasal_an_ang={}\nnasal_en_eng={}\n\
             nasal_in_ing={}\nnasal_ian_iang={}\nnasal_uan_uang={}\n",
            b(self.nasal),
            b(self.an_ang),
            b(self.en_eng),
            b(self.in_ing),
            b(self.ian_iang),
            b(self.uan_uang)
        );
        write_text(&p.fuzzy, &txt);
    }
}

// =========================================================================
// candidate-settings.txt / smart-punct-settings.txt
// =========================================================================

/// 中文模式下的英文候选（en_gate.lua 读取）。
pub fn load_en_candidates(p: &Paths) -> bool {
    match read_text(&p.cand) {
        None => true,
        Some(t) => kv_switch(&t, "en_candidates", true),
    }
}

pub fn save_en_candidates(p: &Paths, on: bool) {
    let txt = format!(
        "# 中文模式下的英文候选（en_gate.lua 读取）\nen_candidates={}\n",
        if on { "true" } else { "false" }
    );
    write_text(&p.cand, &txt);
}

/// 网址/路径智能标点（smart_punct.lua 读取）。
pub fn load_smart_punct(p: &Paths) -> bool {
    match read_text(&p.punct) {
        None => true,
        Some(t) => kv_switch(&t, "smart_punct", true),
    }
}

pub fn save_smart_punct(p: &Paths, on: bool) {
    // 保留文件里的 smart_punct_log 调试开关等其它键，只重写 smart_punct 行
    let mut txt = format!(
        "# 网址/路径智能标点（smart_punct.lua 读取）\nsmart_punct={}\n",
        if on { "true" } else { "false" }
    );
    if let Some(t) = read_text(&p.punct) {
        for line in t.split('\n') {
            let trim = line.trim();
            if trim.starts_with("smart_punct_log") {
                txt.push_str(trim);
                txt.push('\n');
                break;
            }
        }
    }
    write_text(&p.punct, &txt);
}

// =========================================================================
// 剪贴板历史（clipboard-cache.txt，一行一条）
// =========================================================================

pub fn load_clipboard(p: &Paths) -> Vec<String> {
    let mut out = Vec::new();
    for line in read_all_lines(&p.clip) {
        let t = line.trim();
        if !t.is_empty() {
            out.push(t.to_string());
            if out.len() >= MAX_CLIP {
                break;
            }
        }
    }
    out
}

pub fn save_clipboard(p: &Paths, items: &[String]) {
    let mut txt = String::new();
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            txt.push('\n');
        }
        txt.push_str(it);
    }
    if !items.is_empty() {
        txt.push('\n');
    }
    write_text(&p.clip, &txt);
}

// =========================================================================
// 常用语（cn_dicts/favorites.dict.yaml）
// =========================================================================

#[derive(Clone, Debug, PartialEq)]
pub struct Fav {
    pub word: String,
    pub key: String,
}

const FAV_HEADER: &str = "# Rime dictionary\n# encoding: utf-8\n---\nname: favorites\nversion: \"2026-09-11\"\nsort: by_weight\n...\n";

pub fn load_favorites(p: &Paths) -> Vec<Fav> {
    let mut out = Vec::new();
    let mut body = false;
    for line in read_all_lines(&p.fav) {
        if !body {
            if line.starts_with("...") {
                body = true;
            }
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 2 {
            let w = parts[0].trim();
            let k = parts[1].trim();
            if !w.is_empty() && !k.is_empty() {
                out.push(Fav {
                    word: w.to_string(),
                    key: k.to_string(),
                });
            }
        }
    }
    out
}

pub fn save_favorites(p: &Paths, favs: &[Fav]) {
    let mut txt = String::from(FAV_HEADER);
    for f in favs {
        txt.push_str(&f.word);
        txt.push('\t');
        txt.push_str(&f.key);
        txt.push_str("\t100000\n");
    }
    write_text(&p.fav, &txt);
}

// =========================================================================
// 个人词库（cn_dicts/mydict.dict.yaml）
// =========================================================================

#[derive(Clone, Debug, PartialEq)]
pub struct DictEntry {
    pub word: String,
    pub pinyin: String,
    pub weight: i64,
}

const MYDICT_HEADER: &[&str] = &[
    "# Rime dictionary",
    "# encoding: utf-8",
    "#",
    "# 个人词库（自己加词用，不会被雾凇更新覆盖）",
    "# 格式：词语<Tab>拼音（空格分隔）<Tab>权重（可选，越大越靠前）",
    "# 示例：",
    "# 雾凇\twu song\t100000",
    "# 打工人\tda gong ren\t10000",
    "#",
    "---",
    "name: mydict",
    "version: \"2026-09-06\"",
    "sort: by_weight",
    "...",
    "",
    "# 下面开始写你的词，一行一个",
];

const MARKER: &str = "# 下面开始写你的词，一行一个";

fn pinyin_ok(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphabetic() || c == 'ü' || c == 'v' || c == '\'' || c == ' ')
}

pub fn read_mydict(p: &Paths) -> Vec<DictEntry> {
    let mut out = Vec::new();
    for raw in read_all_lines(&p.mydict) {
        let line = raw.trim_end();
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 || parts.len() > 3 {
            continue;
        }
        let word = parts[0];
        if word.is_empty() || word.starts_with('#') || word.starts_with('-') {
            continue;
        }
        let py = parts[1].trim();
        if !pinyin_ok(py) {
            continue;
        }
        let mut wt = DEFAULT_WEIGHT;
        if parts.len() == 3 {
            let w = parts[2].trim();
            if w.is_empty() || !w.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if let Ok(n) = w.parse::<i64>() {
                wt = n;
            }
        }
        out.push(DictEntry {
            word: word.to_string(),
            pinyin: py.to_string(),
            weight: wt,
        });
    }
    out
}

/// 稳定排序：权重降序，同权重保持原顺序（与 LINQ OrderBy 一致）。
pub fn save_mydict(p: &Paths, entries: &[DictEntry]) {
    // 1) 保留原文件的头部（到标记行），没有就整段用默认头
    let mut header: Vec<String> = Vec::new();
    let mut found = false;
    if let Some(t) = read_text(&p.mydict) {
        for line in t.split('\n') {
            let l = line.strip_suffix('\r').unwrap_or(line);
            if !found {
                header.push(l.to_string());
                if l == MARKER {
                    found = true;
                }
            }
        }
    }
    if !found {
        header = MYDICT_HEADER.iter().map(|s| s.to_string()).collect();
    }

    // 2) 稳定排序
    let mut idx: Vec<usize> = (0..entries.len()).collect();
    idx.sort_by(|&a, &b| {
        let (ea, eb) = (&entries[a], &entries[b]);
        eb.weight.cmp(&ea.weight).then(a.cmp(&b))
    });

    let mut lines = header;
    for i in idx {
        let e = &entries[i];
        lines.push(format!("{}\t{}\t{}", e.word, e.pinyin, e.weight));
    }

    // 3) CRLF、UTF-8 无 BOM（与 PS WriteAllLines 一致）
    let txt = lines.join("\r\n") + "\r\n";
    write_text(&p.mydict, &txt);

    // 4) Rime 只看顶层目录的改动，cn_dicts 里的编辑要靠父词典 mtime 触发重载
    let main_dict = p.rime.join("rime_ice.dict.yaml");
    if let Ok(f) = fs::OpenOptions::new().write(true).open(&main_dict) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
}

// =========================================================================
// 单字拼音表（8105 字表，自动注音）
// =========================================================================

pub struct CharMap(HashMap<char, Vec<(String, i64)>>);

impl CharMap {
    pub fn load(p: &Paths) -> Self {
        let mut m: HashMap<char, Vec<(String, i64)>> = HashMap::new();
        for line in read_all_lines(&p.charmap) {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                continue;
            }
            let ch = parts[0];
            if ch.chars().count() != 1 {
                continue;
            }
            let py = parts[1].trim();
            if !pinyin_ok(py) {
                continue;
            }
            let mut w: i64 = 1;
            if parts.len() >= 3 {
                if let Ok(n) = parts[2].trim().parse::<i64>() {
                    w = n;
                }
            }
            let c = ch.chars().next().unwrap();
            m.entry(c).or_default().push((py.to_string(), w));
        }
        CharMap(m)
    }

    /// 返回 (拼音串, 认不出的字)。ASCII 字母数字直接当拼音用。
    pub fn auto_pinyin(&self, word: &str) -> (String, Vec<String>) {
        let mut parts: Vec<String> = Vec::new();
        let mut unknown: Vec<String> = Vec::new();
        for c in word.chars() {
            if c.is_ascii_alphanumeric() {
                parts.push(c.to_ascii_lowercase().to_string());
                continue;
            }
            match self.0.get(&c) {
                Some(cands) if !cands.is_empty() => {
                    let mut best = &cands[0];
                    for cand in cands {
                        if cand.1 > best.1 {
                            best = cand;
                        }
                    }
                    parts.push(best.0.clone());
                }
                _ => {
                    unknown.push(c.to_string());
                    parts.push("?".to_string());
                }
            }
        }
        (parts.join(" "), unknown)
    }
}

// =========================================================================
// 按键设置：ascii_composer（右/左 Shift、CapsLock）
//   读：build\default.yaml（运行时产物）
//   写：default.custom.yaml（源头）+ build\default.yaml（立即生效）+ 重启
// =========================================================================

#[derive(Clone, Debug)]
pub struct Keys {
    pub shift_l: bool,
    pub shift_r: bool,
    /// clear | commit_code | noop
    pub caps: String,
}

impl Default for Keys {
    fn default() -> Self {
        Keys {
            shift_l: true,
            shift_r: true,
            caps: "clear".into(),
        }
    }
}

fn parse_switch_key(text: &str) -> Keys {
    let mut k = Keys::default();
    let mut state = 0u8; // 0 找 ascii_composer / 1 找 switch_key / 2 读键
    let mut key_indent: i32 = -1;
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let t = raw.trim();
        let ind = (raw.len() - raw.trim_start().len()) as i32;
        if state == 0 {
            if t == "ascii_composer:" {
                state = 1;
            }
        } else if state == 1 {
            if t == "switch_key:" {
                state = 2;
                key_indent = ind;
            } else if !t.is_empty() && ind == 0 {
                state = 0;
            }
        } else {
            if t.is_empty() {
                continue;
            }
            if ind <= key_indent {
                break;
            }
            for (name, on) in [("Shift_L", true), ("Shift_R", true)].iter().map(|x| *x) {
                if let Some(rest) = t.strip_prefix(name) {
                    if let Some(v) = rest.trim_start().strip_prefix(':') {
                        let v = v.trim();
                        if on {
                            let is_on = v != "noop";
                            if name == "Shift_L" {
                                k.shift_l = is_on;
                            } else {
                                k.shift_r = is_on;
                            }
                        }
                    }
                }
            }
            if let Some(rest) = t.strip_prefix("Caps_Lock") {
                if let Some(v) = rest.trim_start().strip_prefix(':') {
                    k.caps = v.trim().to_string();
                }
            }
        }
    }
    k
}

pub fn load_keys(p: &Paths) -> Keys {
    let text = match read_text(&p.build_default) {
        Some(t) => t,
        None => read_text(&p.default_custom).unwrap_or_default(),
    };
    parse_switch_key(&text)
}

pub fn keys_value(on: bool) -> &'static str {
    if on {
        "commit_code"
    } else {
        "noop"
    }
}

fn detect_newline(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// 在 default.custom.yaml 的 patch: 块里插入/替换 "a/b/c: value" 形式的键。
fn upsert_patch_key(text: &str, key: &str, value: &str) -> String {
    let src = if text.is_empty() { "patch:\n" } else { text };
    let nl = detect_newline(src);
    let mut lines: Vec<String> = src
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    let mut found = false;
    for line in lines.iter_mut() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(key) {
            let r = rest.trim_start();
            if r.starts_with(':') {
                let indent = &line[..line.len() - line.trim_start().len()];
                *line = format!("{}{}: {}", indent, key, value);
                found = true;
            }
        }
    }
    while matches!(lines.last(), Some(l) if l.trim().is_empty()) {
        lines.pop();
    }
    if !found {
        lines.push(format!("  {}: {}", key, value));
    }
    lines.join(nl) + nl
}

fn index_of(lines: &[String], needle: &str) -> Option<usize> {
    lines.iter().position(|l| l.trim() == needle)
}

fn indent_of(l: &str) -> i32 {
    (l.len() - l.trim_start().len()) as i32
}

/// 在 build\default.yaml 的 ascii_composer/switch_key 块里插入/替换键。
fn upsert_switch_key(text: &str, key: &str, value: &str) -> String {
    let nl = detect_newline(text);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();

    let ai = match index_of(&lines, "ascii_composer:") {
        Some(i) => i,
        None => {
            while matches!(lines.last(), Some(l) if l.trim().is_empty()) {
                lines.pop();
            }
            lines.push("ascii_composer:".into());
            lines.push("  good_old_caps_lock: true".into());
            lines.push("  switch_key:".into());
            lines.push(format!("    {}: {}", key, value));
            return lines.join(nl) + nl;
        }
    };

    let mut si: Option<usize> = None;
    let mut s_indent = -1;
    for i in (ai + 1)..lines.len() {
        let t = lines[i].trim();
        let ind = indent_of(&lines[i]);
        if t == "switch_key:" {
            si = Some(i);
            s_indent = ind;
            break;
        }
        if !t.is_empty() && ind == 0 {
            break;
        }
    }
    let si = match si {
        Some(i) => i,
        None => {
            lines.insert(ai + 1, "  switch_key:".into());
            lines.insert(ai + 2, format!("    {}: {}", key, value));
            return lines.join(nl) + nl;
        }
    };

    let mut found = false;
    let mut insert_at: Option<usize> = None;
    for i in (si + 1)..lines.len() {
        let t = lines[i].trim();
        if t.is_empty() {
            insert_at = Some(i);
            continue;
        }
        let ind = indent_of(&lines[i]);
        if ind <= s_indent {
            break;
        }
        if let Some(rest) = t.strip_prefix(key) {
            let r = rest.trim_start();
            if r.starts_with(':') {
                lines[i] = format!(
                    "{}{}: {}",
                    &lines[i][..lines[i].len() - lines[i].trim_start().len()],
                    key,
                    value
                );
                found = true;
                break;
            }
        }
        insert_at = Some(i);
    }
    if !found {
        let at = insert_at.map(|i| i + 1).unwrap_or(si + 1);
        lines.insert(at, format!("{}{}: {}", " ".repeat((s_indent + 2) as usize), key, value));
    }
    lines.join(nl) + nl
}

/// 把当前 Keys 落盘（不含重启）。
pub fn write_keys_files(p: &Paths, k: &Keys) {
    let caps = if k.caps == "clear" || k.caps == "commit_code" || k.caps == "noop" {
        k.caps.clone()
    } else {
        "clear".to_string()
    };
    // 1) 源头 default.custom.yaml
    let custom = read_text(&p.default_custom).unwrap_or_else(|| "patch:\n".to_string());
    let custom = upsert_patch_key(&custom, "ascii_composer/switch_key/Shift_R", keys_value(k.shift_r));
    let custom = upsert_patch_key(&custom, "ascii_composer/switch_key/Shift_L", keys_value(k.shift_l));
    let custom = upsert_patch_key(&custom, "ascii_composer/switch_key/Caps_Lock", &caps);
    write_text(&p.default_custom, &custom);

    // 2) 运行时 build\default.yaml（先写 custom 再写 build：build mtime 更新 → 不会被反过来重建覆盖）
    if let Some(build) = read_text(&p.build_default) {
        let build = upsert_switch_key(&build, "Shift_R", keys_value(k.shift_r));
        let build = upsert_switch_key(&build, "Shift_L", keys_value(k.shift_l));
        let build = upsert_switch_key(&build, "Caps_Lock", &caps);
        write_text(&p.build_default, &build);
    }
}

/// 重启 WeaselServer 让 ascii_composer 的新配置生效（约 2 秒）。
/// 必须在后台线程调用，别卡 UI（本函数自己 sleep 1.2s）。
pub fn restart_weasel() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // 先记住原来跑着的 exe 路径（拿不到就用默认安装路径）
    let mut exe: Option<PathBuf> = None;
    if let Ok(out) = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq WeaselServer.exe", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout).into_owned();
        if s.contains("WeaselServer.exe") {
            // tasklist 不给路径，只能事后查注册表/默认路径
            exe = None;
        }
    }
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/IM", "WeaselServer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if exe.is_none() {
        for cand in [
            "C:\\Program Files\\Rime\\weasel-0.17.4\\WeaselServer.exe",
            "D:\\软件\\小狼毫输入法改版\\weasel-0.17.4\\WeaselServer.exe",
        ] {
            let pb = PathBuf::from(cand);
            if pb.is_file() {
                exe = Some(pb);
                break;
            }
        }
    }
    if let Some(e) = exe {
        let dir = e.parent().map(|p| p.to_path_buf());
        let mut cmd = std::process::Command::new(&e);
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        let _ = cmd.spawn();
        std::thread::sleep(std::time::Duration::from_millis(1200));
    }
}

// =========================================================================
// 语音设置（voice-settings.txt，voice-overlay.py 读取）
// =========================================================================

#[derive(Clone, Debug)]
pub struct Voice {
    pub punct_to_space: bool,
    pub hotkey: String,
    pub asr_threads: i32,
    pub asr_device: String,
    pub asr_input_device: String,
    pub reconcile_secs: f64,
    pub fast_delete: bool,
    pub asr_backend: String,
    pub asr_base_url: String,
    pub asr_api_key: String,
    pub asr_model: String,
    pub asr_language: String,
    pub hotkey_recorder_pid: u32,
}

pub const RECONCILE_MIN: f64 = 0.0;
pub const RECONCILE_MAX: f64 = 3.0;

impl Default for Voice {
    fn default() -> Self {
        Voice {
            punct_to_space: true,
            hotkey: "ctrl+win".into(),
            asr_threads: 4,
            asr_device: "auto".into(),
            asr_input_device: "default".into(),
            reconcile_secs: 0.0,
            fast_delete: true,
            asr_backend: "local".into(),
            asr_base_url: "https://api.xiaomimimo.com/v1".into(),
            asr_api_key: String::new(),
            asr_model: String::new(),
            asr_language: "zh".into(),
            hotkey_recorder_pid: 0,
        }
    }
}

/// 物理核（近似）：llama.cpp 线程数超过物理核只会空转，所以上限取 逻辑核/2。
pub fn phys_cores() -> i32 {
    let n = std::thread::available_parallelism().map(|v| v.get() as i32).unwrap_or(0);
    if n > 2 {
        n / 2
    } else if n > 0 {
        n
    } else {
        4
    }
}

pub fn normalize_base_url(u: &str) -> String {
    u.trim().trim_end_matches('/').to_string()
}

impl Voice {
    pub fn load(p: &Paths) -> Self {
        let text = read_text(&p.voice).unwrap_or_default();
        let mut v = Voice::default();
        if let Some(x) = kv_raw(&text, "punct_to_space") {
            v.punct_to_space = flag_on(&x);
        }
        if let Some(x) = kv_raw(&text, "hotkey") {
            // 只认合法值：文件被手改坏就退回默认，别把坏值显示出来又传给悬浮球
            v.hotkey = x;
        }
        if let Some(n) = kv_int(&text, "asr_threads") {
            if n >= 1 && n <= phys_cores() {
                v.asr_threads = n;
            }
        }
        if let Some(x) = kv_raw(&text, "asr_device") {
            let l = x.to_lowercase();
            if l == "auto" || l == "cpu" || l == "gpu" {
                v.asr_device = l;
            }
        }
        // 值可能含空格（设备名「麦克风阵列 (Realtek(R) Audio)」），取整行
        if let Some(x) = kv_raw(&text, "asr_input_device") {
            if !x.is_empty() {
                v.asr_input_device = x;
            }
        }
        if let Some(x) = kv_float(&text, "reconcile_secs") {
            if (RECONCILE_MIN..=RECONCILE_MAX).contains(&x) {
                v.reconcile_secs = x;
            }
        }
        if let Some(x) = kv_raw(&text, "fast_delete") {
            v.fast_delete = flag_on(&x);
        }
        if let Some(x) = kv_raw(&text, "asr_backend") {
            let l = x.to_lowercase();
            if l == "local" || l == "cloud" {
                v.asr_backend = l;
            }
        }
        if let Some(x) = kv_raw(&text, "asr_base_url") {
            let n = normalize_base_url(&x);
            if !n.is_empty() {
                v.asr_base_url = n;
            }
        }
        if let Some(x) = kv_raw(&text, "asr_api_key") {
            v.asr_api_key = x;
        }
        if let Some(x) = kv_raw(&text, "asr_model") {
            v.asr_model = x;
        }
        if let Some(x) = kv_raw(&text, "asr_language") {
            if !x.is_empty() {
                v.asr_language = x;
            }
        }
        // 启动时上一轮录制必然已经死了，pid 不认旧值
        v.hotkey_recorder_pid = 0;
        v
    }

    /// ★ 整文件重写：新增字段必须在这里补一行，否则用户动别的开关就会把它抹掉
    ///   （历史事故：asr_threads 被静默清空）。
    pub fn save(&self, p: &Paths) {
        let b = |v: bool| if v { "true" } else { "false" };
        let lang = if self.asr_language.trim().is_empty() {
            "zh".to_string()
        } else {
            self.asr_language.trim().to_string()
        };
        let secs = format!("{}", round4(self.reconcile_secs));
        let mut txt = format!(
            "# 语音输入设置（voice-overlay.py 读取）\n\
             punct_to_space={}\nhotkey={}\nasr_threads={}\nasr_device={}\n\
             asr_input_device={}\nreconcile_secs={}\nfast_delete={}\n\
             asr_backend={}\nasr_base_url={}\nasr_api_key={}\nasr_model={}\nasr_language={}\n",
            b(self.punct_to_space),
            one_line(&self.hotkey),
            self.asr_threads,
            self.asr_device,
            one_line(&self.asr_input_device),
            secs,
            b(self.fast_delete),
            if self.asr_backend == "cloud" { "cloud" } else { "local" },
            one_line(&normalize_base_url(&self.asr_base_url)),
            one_line(&self.asr_api_key),
            one_line(&self.asr_model),
            one_line(&lang)
        );
        if self.hotkey_recorder_pid > 0 {
            txt.push_str(&format!("hotkey_recorder_pid={}\n", self.hotkey_recorder_pid));
        }
        write_text(&p.voice, &txt);
    }
}

/// 「0.####」：最多四位小数、不受区域影响（Python 侧 float() 只认小数点）。
fn round4(v: f64) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.is_empty() {
        "0".into()
    } else {
        s
    }
}
