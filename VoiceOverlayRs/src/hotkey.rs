// 热键键表 / 解析 / 格式化 + 20ms 轮询状态机（**不装任何键盘钩子**）。
// 严格对齐 Python 参考实现 voice-overlay.py 第 1200-1605 行：
//   start = 所有键同按连续满 arm(0.15s)；
//   stop  = 按住期间**任意一个**键松开；
//   abort = 按住期间出现第三个非热键键（含系统组合）；abort 后必须**全部松开**才重新武装。
// 日志由 main 统一打印（本模块不写日志，只把事件/原因字符串交出去）。
// 签名见 docs/api-contract.md。

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::cfg;

pub const DEFAULT_HOTKEY: &str = "ctrl+win";

/// 长按确认时长（Python ARM_DELAY = 0.15，第 152 行）。
pub const ARM_DELAY: Duration = Duration::from_millis(150);
/// 轮询间隔（Python POLL_MS = 20，第 1519 行）：main 每 20ms 调一次 poll()。
pub const POLL_MS: u64 = 20;

// ---- 修饰键组：左右两侧合并成一组，按任意一侧都算数（第 1202-1212 行）----
const CTRL_VKS: [u32; 2] = [0xA2, 0xA3]; // LCONTROL, RCONTROL
const ALT_VKS: [u32; 2] = [0xA4, 0xA5]; // LMENU, RMENU
const SHIFT_VKS: [u32; 2] = [0xA0, 0xA1]; // LSHIFT, RSHIFT
const WIN_VKS: [u32; 2] = [0x5B, 0x5C]; // LWIN, RWIN

/// 修饰键组；数组顺序即规范化顺序 ctrl, alt, shift, win（第 1270 行）。
const MOD_GROUPS: [(&str, [u32; 2]); 4] = [
    ("ctrl", CTRL_VKS),
    ("alt", ALT_VKS),
    ("shift", SHIFT_VKS),
    ("win", WIN_VKS),
];

/// 第三键扫描必须跳过的 VK（第 1529 行 SCAN_SKIP）：
/// 0x10/0x11/0x12 = Shift/Ctrl/Alt 的通用码（按住任意一侧时也会置位，
/// 不排除会把自己按的 Ctrl 误判成第三键）；
/// 0xE7 = VK_PACKET（SendInput 注入 Unicode 时系统短暂置位，
/// 不排除会把流式上屏的文字误判成第三键、边说边自我 abort）。
const SCAN_SKIP: [u32; 4] = [0x10, 0x11, 0x12, 0xE7];

/// 非修饰键的可读名（token, VK），第 1219-1231 行。
const NAMED: [(&str, u32); 27] = [
    ("backspace", 0x08),
    ("tab", 0x09),
    ("enter", 0x0D),
    ("esc", 0x1B),
    ("space", 0x20),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("end", 0x23),
    ("home", 0x24),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("printscreen", 0x2C),
    ("insert", 0x2D),
    ("delete", 0x2E),
    ("semicolon", 0xBA),
    ("equals", 0xBB),
    ("comma", 0xBC),
    ("minus", 0xBD),
    ("period", 0xBE),
    ("slash", 0xBF),
    ("backquote", 0xC0),
    ("lbracket", 0xDB),
    ("backslash", 0xDC),
    ("rbracket", 0xDD),
    ("quote", 0xDE),
];
const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const LETTERS: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
    "q", "r", "s", "t", "u", "v", "w", "x", "y", "z",
];
const FKEYS: [&str; 24] = [
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13",
    "f14", "f15", "f16", "f17", "f18", "f19", "f20", "f21", "f22", "f23", "f24",
];

/// token -> VK；不认识返回 None（第 1235-1243 行，含 vk:0xNN 形式，1-2 位十六进制）。
pub fn token_to_vk(token: &str) -> Option<u32> {
    let t = token.trim().to_lowercase();
    if let Some((_, vk)) = NAMED.iter().find(|(n, _)| *n == t.as_str()) {
        return Some(*vk);
    }
    if let Some(i) = DIGITS.iter().position(|d| *d == t.as_str()) {
        return Some(0x30 + i as u32);
    }
    if let Some(i) = LETTERS.iter().position(|d| *d == t.as_str()) {
        return Some(0x41 + i as u32);
    }
    if let Some(i) = FKEYS.iter().position(|d| *d == t.as_str()) {
        return Some(0x70 + i as u32);
    }
    // vk:0xNN（Python 正则要求整体匹配、1-2 位、小写十六进制）
    if let Some(hex) = t.strip_prefix("vk:0x") {
        if (1..=2).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return u32::from_str_radix(hex, 16).ok();
        }
    }
    None
}

/// VK -> token；表内名，否则 vk:0xNN（大写十六进制，第 1246-1247 行）。
pub fn vk_to_token(vk: u32) -> String {
    if let Some((name, _)) = NAMED.iter().find(|(_, v)| *v == vk) {
        return (*name).to_string();
    }
    if (0x30..=0x39).contains(&vk) {
        return DIGITS[(vk - 0x30) as usize].to_string();
    }
    if (0x41..=0x5A).contains(&vk) {
        return LETTERS[(vk - 0x41) as usize].to_string();
    }
    if (0x70..=0x87).contains(&vk) {
        return FKEYS[(vk - 0x70) as usize].to_string();
    }
    format!("vk:0x{:02X}", vk)
}

/// 该 VK 属于哪个修饰键组（左右任一侧）。
fn mod_group_of(vk: u32) -> Option<[u32; 2]> {
    MOD_GROUPS
        .iter()
        .find(|(_, vks)| vks.contains(&vk))
        .map(|(_, vks)| *vks)
}

/// token 的显示名：显式显示名 -> 单字符大写 -> F1..F24 大写 -> 原样（第 1275-1287 行）。
fn token_display(t: &str) -> String {
    let disp = match t {
        "ctrl" => Some("Ctrl"),
        "alt" => Some("Alt"),
        "shift" => Some("Shift"),
        "win" => Some("Win"),
        "space" => Some("Space"),
        "enter" => Some("Enter"),
        "esc" => Some("Esc"),
        "tab" => Some("Tab"),
        _ => None,
    };
    if let Some(d) = disp {
        return d.to_string();
    }
    if t.chars().count() == 1 {
        return t.to_uppercase(); // a -> A
    }
    if FKEYS.iter().any(|f| *f == t) {
        return t.to_uppercase(); // f9 -> F9
    }
    t.to_string()
}

/// 单个 VK 的显示名：修饰键按组显示 Ctrl/Alt/Shift/Win，其余走 token 显示规则。
fn vk_display(vk: u32) -> String {
    if let Some(g) = mod_group_of(vk) {
        for (name, vks) in MOD_GROUPS.iter() {
            if *vks == g {
                return token_display(name);
            }
        }
    }
    token_display(&vk_to_token(vk))
}

/// 规范化后的 VK 列表 -> "Ctrl + Win" 风格显示（第 1275-1287 行）。
pub fn hotkey_label(vks: &[u32]) -> String {
    vks.iter()
        .map(|&vk| vk_display(vk))
        .collect::<Vec<_>>()
        .join(" + ")
}

/// 解析 "ctrl+alt+space" 之类，返回**已规范化**的 VK 列表（第 1250-1272 行）。
///
/// 规则：
/// 1. 按 '+' 切分，逐段 strip + lower，丢弃空段；
/// 2. 空 -> Err「快捷键是空的」；
/// 3. token 数 > 4 -> Err「最多 4 个键」；
/// 4. 重复 token -> Err「按键重复：x」；
/// 5. 不认识 -> Err「不认识这个按键：x」；
/// 6. 必须含 ctrl/alt/win 之一（只有 shift 会和正常打字冲突）；
/// 7. 恰好只有 win -> Err「单独按 Win 会弹出开始菜单」；
/// 8. 顺序：修饰键按 ctrl,alt,shift,win 在前（每组合并为一组，取左侧 VK 作代表），
///    其余按 VK 升序在后。
pub fn parse_hotkey(s: &str) -> Result<Vec<u32>, String> {
    let parts: Vec<String> = s
        .split('+')
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return Err("快捷键是空的".to_string());
    }
    if parts.len() > 4 {
        return Err("最多 4 个键".to_string());
    }
    let mut seen: Vec<&str> = Vec::new();
    for t in &parts {
        if seen.iter().any(|x| *x == t.as_str()) {
            return Err(format!("按键重复：{}", t));
        }
        seen.push(t.as_str());
        let is_mod = MOD_GROUPS.iter().any(|(n, _)| *n == t.as_str());
        if !is_mod && token_to_vk(t).is_none() {
            return Err(format!("不认识这个按键：{}", t));
        }
    }
    if !seen.iter().any(|t| matches!(*t, "ctrl" | "alt" | "win")) {
        return Err("至少要包含 Ctrl / Alt / Win 之一（只有 Shift 会和正常打字冲突）".to_string());
    }
    if seen.len() == 1 && seen[0] == "win" {
        return Err("单独按 Win 会弹出开始菜单，换一个组合".to_string());
    }
    // 规范化：修饰键按 ctrl,alt,shift,win 顺序在前（代表键取左侧 VK）
    let mut out: Vec<u32> = Vec::new();
    for (name, vks) in MOD_GROUPS.iter() {
        if seen.iter().any(|t| *t == *name) {
            out.push(vks[0]);
        }
    }
    // 其余按 VK 升序（稳定排序，与 Python sorted(key=token_to_vk) 一致）
    let mut rest: Vec<u32> = seen
        .iter()
        .filter(|t| !MOD_GROUPS.iter().any(|(n, _)| n == *t))
        .filter_map(|t| token_to_vk(t))
        .collect();
    rest.sort_by_key(|vk| *vk);
    out.extend(rest);
    Ok(out)
}

/// 默认热键的 VK 列表（"ctrl+win" -> [LCONTROL, LWIN]）。
pub fn default_keys() -> Vec<u32> {
    parse_hotkey(DEFAULT_HOTKEY).unwrap_or_else(|_| vec![0xA2, 0x5B])
}

/// 从 voice-settings.txt 读热键（第 1290-1305 行）。
/// 文件缺失 / 字段缺失 -> Ok(默认键)；字段存在但解析失败 -> Err(人类可读原因)，
/// main 负责打 "hotkey config invalid ({}), use default" 并回默认。
pub fn read_hotkey() -> Result<Vec<u32>, String> {
    match cfg::hotkey_raw() {
        None => Ok(default_keys()),
        Some(raw) => parse_hotkey(&raw),
    }
}

#[derive(Clone, Debug)]
pub enum ChordEvent {
    Start,
    Stop,
    Abort(String),
}

/// 长按式组合键检测器（第 1374-1515 行）。观察式：只读物理按键状态，不拦截任何按键。
pub struct HotkeyPoller {
    keys: Vec<u32>,                // 配置键（规范化后的 VK）
    groups: Vec<Vec<u32>>,         // 分组：修饰键左右合并，其余单键一组
    vks: Vec<u32>,                  // 展开去重后的所有热键 VK（轮询对象）
    down: Vec<bool>,               // 与 vks 平行：内部「按下」状态（Python 的 _down）
    last: Vec<bool>,               // 与 vks 平行：上一轮物理状态（Python 的 last 缓存）
    active: bool,                  // 已发 start，等待 stop/abort
    cancelled: bool,               // 第三键作废，等全部松开
    arm_deadline: Option<Instant>, // arm 定时器（Python 的 threading.Timer）
    paused: bool,                  // 录制中暂停检测
    queue: VecDeque<ChordEvent>,   // 待返回的边沿事件
    err: Option<String>,           // new()/set_keys() 收到的解析错误，供 main 打日志
}

impl HotkeyPoller {
    pub fn new(spec: Result<Vec<u32>, String>) -> Self {
        let mut p = Self {
            keys: default_keys(),
            groups: Vec::new(),
            vks: Vec::new(),
            down: Vec::new(),
            last: Vec::new(),
            active: false,
            cancelled: false,
            arm_deadline: None,
            paused: false,
            queue: VecDeque::new(),
            err: None,
        };
        p.set_keys(spec);
        p
    }

    /// 换键（第 1403-1434 行）：正在 active 时**先发 stop 收尾**；
    /// Err / 空表 -> 退回默认键，绝不罢工。重建 _down/last，cancel arm 定时器。
    pub fn set_keys(&mut self, spec: Result<Vec<u32>, String>) {
        let (keys, err) = match spec {
            Ok(k) if !k.is_empty() => (k, None),
            Ok(_) => (default_keys(), None),
            Err(e) => (default_keys(), Some(e)),
        };
        let groups: Vec<Vec<u32>> = keys
            .iter()
            .map(|&vk| {
                mod_group_of(vk)
                    .map(|g| g.to_vec())
                    .unwrap_or_else(|| vec![vk])
            })
            .collect();
        // 轮询对象：所有组内 VK 展开、去重（Python 的 _down 是 dict，天然去重）
        let mut vks: Vec<u32> = Vec::new();
        for g in &groups {
            for &vk in g {
                if !vks.contains(&vk) {
                    vks.push(vk);
                }
            }
        }
        let was_active = self.active;
        self.active = false;
        self.cancelled = false;
        self.arm_deadline = None;
        self.down = vec![false; vks.len()];
        self.last = vec![false; vks.len()]; // 等价于 Python reload 后的 last.clear()
        self.keys = keys;
        self.groups = groups;
        self.vks = vks;
        self.err = err;
        if was_active {
            self.queue.push_back(ChordEvent::Stop); // 换键时正在说话 -> 立刻收尾
        }
    }

    pub fn keys(&self) -> &[u32] {
        &self.keys
    }

    pub fn label(&self) -> String {
        hotkey_label(&self.keys)
    }

    /// new()/set_keys() 收到解析错误时保存的原因（main 打 "hotkey config invalid (...)"）。
    pub fn error(&self) -> Option<&str> {
        self.err.as_deref()
    }

    /// 录制器暂停开关：paused=true 时把内部按下状态全清（正在说话会收尾 stop），
    /// 期间不做任何检测（第 1577-1584 行）；resume 后重新采样。
    pub fn set_paused(&mut self, paused: bool) {
        if paused == self.paused {
            return;
        }
        if paused {
            let now = Instant::now();
            for i in 0..self.vks.len() {
                if self.down[i] {
                    let vk = self.vks[i];
                    self.on_key(vk, false, now);
                }
            }
            for v in self.last.iter_mut() {
                *v = false;
            }
            self.arm_deadline = None;
        }
        self.paused = paused;
    }

    /// 每 20ms 调一次：读一遍物理状态（状态翻转才送 on_key）-> 判 arm -> 扫第三键，
    /// 返回需要处理的边沿事件（可能 None）。生产路径只读 GetAsyncKeyState，不装钩子。
    pub fn poll(&mut self) -> Option<ChordEvent> {
        self.poll_at(Instant::now(), &key_down)
    }

    /// poll() 的可注入版本：假时钟 + 假键盘状态（仅供自检，不改语义）。
    fn poll_at(&mut self, now: Instant, key_state: &dyn Fn(u32) -> bool) -> Option<ChordEvent> {
        if self.paused {
            return self.queue.pop_front(); // 暂停期间不检测
        }
        // 1) 热键自身的键：物理状态翻转才进状态机（第 1586-1590 行）
        for i in 0..self.vks.len() {
            let vk = self.vks[i];
            let d = key_state(vk);
            if self.last[i] != d {
                self.last[i] = d;
                self.on_key(vk, d, now);
            }
        }
        // 2) arm 到点 -> start（第 1505-1510 行）
        if let Some(dl) = self.arm_deadline {
            if now >= dl {
                self.arm_deadline = None;
                if self.all_down() && !self.cancelled && !self.active {
                    self.active = true;
                    self.queue.push_back(ChordEvent::Start);
                }
            }
        }
        // 3) 第三键扫描：仅在所有键都按着时跑（平时零开销），每轮最多报一个
        if self.all_down() && self.phys_all_down() {
            for vk in 8u32..=255 {
                if SCAN_SKIP.contains(&vk) || self.vks.contains(&vk) {
                    continue;
                }
                if key_state(vk) {
                    self.on_key(vk, true, now);
                    break;
                }
            }
        }
        self.queue.pop_front()
    }

    // ---- 内部状态机 ----

    fn idx_of(&self, vk: u32) -> Option<usize> {
        self.vks.iter().position(|&v| v == vk)
    }

    fn is_down(&self, vk: u32) -> bool {
        self.idx_of(vk).map(|i| self.down[i]).unwrap_or(false)
    }

    fn last_down(&self, vk: u32) -> bool {
        self.idx_of(vk).map(|i| self.last[i]).unwrap_or(false)
    }

    /// 每组都至少有一个 VK 按下（组内左右任一侧），且 groups 非空。
    fn all_down(&self) -> bool {
        !self.groups.is_empty() && self.groups.iter().all(|g| g.iter().any(|&vk| self.is_down(vk)))
    }

    /// 同上，但看**物理**缓存（Python 的 _phys_all_down）。
    fn phys_all_down(&self) -> bool {
        !self.groups.is_empty()
            && self
                .groups
                .iter()
                .all(|g| g.iter().any(|&vk| self.last_down(vk)))
    }

    fn any_down(&self) -> bool {
        self.down.iter().any(|&d| d)
    }

    /// 单个 VK 的按下/松开边沿（第 1468-1503 行）。
    fn on_key(&mut self, vk: u32, down: bool, now: Instant) {
        if let Some(i) = self.idx_of(vk) {
            // ---- 热键自身的键 ----
            self.down[i] = down;
            let all_down = self.all_down();
            if self.active {
                if !all_down {
                    // 松开任意一个 -> 结束说话
                    self.active = false;
                    self.arm_deadline = None;
                    self.queue.push_back(ChordEvent::Stop);
                }
            } else if all_down && !self.cancelled {
                // 长按确认：arm 秒后所有键仍按下才发 start（每次翻转都重新计时）
                self.arm_deadline = Some(now + ARM_DELAY);
            } else if !all_down {
                // arm 内松开了 -> 只是误触，安静取消（不发任何事件）
                self.arm_deadline = None;
            }
            if !self.any_down() {
                self.cancelled = false; // 全部松开 -> 重新武装
            }
            return;
        }
        // ---- 第三个键 ----
        if down && self.all_down() && !self.cancelled {
            self.cancelled = true;
            self.arm_deadline = None;
            if self.active {
                self.active = false;
                let token = vk_to_token(vk);
                self.queue.push_back(ChordEvent::Abort(format!(
                    "chord aborted by third key: vk=0x{:02X} ({})",
                    vk, token
                )));
            }
        }
    }
}

/// 读一次物理按键状态（GetAsyncKeyState 最高位），**不装钩子**。
fn key_down(vk: u32) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        // GetAsyncKeyState(vkey: i32) -> i16；最高位 = 当前按下
        (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = vk;
        false
    }
}
// ---------------------------------------------------------------------------
// 自检：纯函数 + 伪时钟/伪键盘驱动的状态机（不碰真实 GetAsyncKeyState）。
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn label(s: &str) -> String {
        hotkey_label(&parse_hotkey(s).expect("应当解析成功"))
    }

    #[test]
    fn parse_and_label() {
        assert_eq!(parse_hotkey(DEFAULT_HOTKEY).unwrap(), vec![0xA2, 0x5B]);
        assert_eq!(default_keys(), vec![0xA2, 0x5B]);
        assert_eq!(hotkey_label(&default_keys()), "Ctrl + Win");
        assert_eq!(label("ctrl+win"), "Ctrl + Win");
        // 大小写无关、逐段 strip、空段丢弃
        assert_eq!(label(" Space + ALT + ctrl "), "Ctrl + Alt + Space");
        // 修饰键顺序固定 ctrl,alt,shift,win；其余按 VK 升序
        assert_eq!(label("win+alt+ctrl"), "Ctrl + Alt + Win");
        assert_eq!(parse_hotkey("ctrl+4+2").unwrap(), vec![0xA2, 0x32, 0x34]);
        assert_eq!(label("ctrl+f9"), "Ctrl + F9");
        assert_eq!(label("ctrl+vk:0x41"), "Ctrl + A");
        assert_eq!(label("ctrl+vk:0x91"), "Ctrl + vk:0x91");
        assert_eq!(label("ctrl+pageup"), "Ctrl + pageup");
        assert_eq!(label("ctrl+shift+alt+vk:0xba"), "Ctrl + Alt + Shift + semicolon");
    }

    #[test]
    fn parse_errors() {
        assert_eq!(parse_hotkey("").unwrap_err(), "快捷键是空的");
        assert_eq!(parse_hotkey("+ +").unwrap_err(), "快捷键是空的");
        assert_eq!(parse_hotkey("ctrl+a+b+c+d").unwrap_err(), "最多 4 个键");
        assert_eq!(parse_hotkey("ctrl+ctrl").unwrap_err(), "按键重复：ctrl");
        assert_eq!(parse_hotkey("ctrl+foo").unwrap_err(), "不认识这个按键：foo");
        assert_eq!(
            parse_hotkey("shift+a").unwrap_err(),
            "至少要包含 Ctrl / Alt / Win 之一（只有 Shift 会和正常打字冲突）"
        );
        assert_eq!(
            parse_hotkey("win").unwrap_err(),
            "单独按 Win 会弹出开始菜单，换一个组合"
        );
        assert!(parse_hotkey("ctrl+vk:0x100").is_err()); // 3 位十六进制不认
    }

    /// 伪时钟 + 伪键盘：tick(ms) 推进时间并跑一次 poll_at。
    struct Fake {
        p: HotkeyPoller,
        down: RefCell<Vec<u32>>,
        now: Instant,
    }

    impl Fake {
        fn new(keys: Vec<u32>) -> Self {
            Self {
                p: HotkeyPoller::new(Ok(keys)),
                down: RefCell::new(Vec::new()),
                now: Instant::now(),
            }
        }
        fn press(&self, vk: u32) {
            let mut d = self.down.borrow_mut();
            if !d.contains(&vk) {
                d.push(vk);
            }
        }
        fn release(&self, vk: u32) {
            self.down.borrow_mut().retain(|&v| v != vk);
        }
        fn tick(&mut self, ms: u64) -> Option<ChordEvent> {
            self.now += Duration::from_millis(ms);
            let d = &self.down;
            let now = self.now;
            self.p.poll_at(now, &|vk| d.borrow().contains(&vk))
        }
        fn tick_none(&mut self, ms: u64) {
            assert!(self.tick(ms).is_none(), "这一轮不应有事件");
        }
    }

    #[test]
    fn arm_start_stop() {
        let mut f = Fake::new(vec![0xA2, 0x5B]);
        f.press(0xA2);
        f.tick_none(20); // 只有 Ctrl：不武装
        f.press(0x5B);
        f.tick_none(20); // 全按下：arm 计时开始（t0+40，到点 t0+190）
        f.tick_none(120); // t0+160 < 到点
        assert!(matches!(f.tick(40), Some(ChordEvent::Start))); // t0+200 已到点
        // start 后松开任意一个 -> 立刻 stop（不要求全部松开）
        f.release(0xA2);
        assert!(matches!(f.tick(20), Some(ChordEvent::Stop)));
        f.release(0x5B);
        f.tick_none(20);
    }

    #[test]
    fn short_press_is_silent() {
        let mut f = Fake::new(vec![0xA2, 0x5B]);
        f.press(0xA2);
        f.press(0x5B);
        f.tick_none(20);
        f.tick_none(20);
        f.tick_none(100); // 未满 arm
        f.release(0xA2); // arm 内松开 -> 静默取消，不发任何事件
        f.tick_none(20);
        f.tick_none(300);
    }

    #[test]
    fn third_key_aborts_and_requires_full_release() {
        let mut f = Fake::new(vec![0xA2, 0x5B]);
        f.press(0xA2);
        f.press(0x5B);
        f.tick_none(20);
        f.tick_none(20);
        assert!(matches!(f.tick(200), Some(ChordEvent::Start)));
        f.press(0x44); // 'd'：Ctrl+Win+D 这类系统组合
        match f.tick(20) {
            Some(ChordEvent::Abort(msg)) => {
                assert_eq!(msg, "chord aborted by third key: vk=0x44 (d)")
            }
            other => panic!("应当 abort，实得 {:?}", other),
        }
        // 只松开一个键（Ctrl 始终没松）-> cancelled 仍是 true，重新按住也不会 start
        f.release(0x5B);
        f.tick_none(20);
        f.press(0x5B);
        f.tick_none(20);
        f.tick_none(300);
        // 全部松开（含第三键）-> 重新武装
        f.release(0xA2);
        f.release(0x5B);
        f.release(0x44);
        f.tick_none(20);
        f.press(0xA2);
        f.press(0x5B);
        f.tick_none(20);
        assert!(matches!(f.tick(300), Some(ChordEvent::Start)));
        f.release(0x5B);
        assert!(matches!(f.tick(20), Some(ChordEvent::Stop)));
    }

    #[test]
    fn scan_skips_generic_codes_packet_and_own_keys() {
        let mut f = Fake::new(vec![0xA2, 0x5B]);
        f.press(0xA2);
        f.press(0x5B);
        f.tick_none(20);
        f.tick_none(20);
        assert!(matches!(f.tick(200), Some(ChordEvent::Start)));
        // 通用修饰码 0x10/0x11/0x12、VK_PACKET 0xE7、自身热键另一侧 0xA3 都不算第三键
        for vk in [0x10u32, 0x11, 0x12, 0xE7, 0xA3] {
            f.press(vk);
        }
        f.tick_none(20);
        f.tick_none(20);
        f.release(0x5B);
        assert!(matches!(f.tick(20), Some(ChordEvent::Stop)));
    }

    #[test]
    fn pause_emits_one_stop_and_stops_detecting() {
        let mut f = Fake::new(vec![0xA2, 0x5B]);
        f.press(0xA2);
        f.press(0x5B);
        f.tick_none(20);
        f.tick_none(20);
        assert!(matches!(f.tick(200), Some(ChordEvent::Start)));
        // 录制中暂停：已触发态必须收尾一次 stop（否则录音会挂死）
        f.p.set_paused(true);
        assert!(matches!(f.tick(20), Some(ChordEvent::Stop)));
        f.tick_none(20); // 不重复
        f.tick_none(500); // 暂停期间不检测
        f.release(0xA2);
        f.release(0x5B);
        f.p.set_paused(false);
        f.tick_none(20);
        f.press(0xA2);
        f.press(0x5B);
        f.tick_none(20);
        assert!(matches!(f.tick(300), Some(ChordEvent::Start)));
    }

    #[test]
    fn set_keys_while_active_stops_and_invalid_falls_back() {
        let mut f = Fake::new(vec![0xA2, 0x5B]);
        f.press(0xA2);
        f.press(0x5B);
        f.tick_none(20);
        f.tick_none(20);
        assert!(matches!(f.tick(200), Some(ChordEvent::Start)));
        // 换键时正在说话 -> 先 stop 收尾
        f.p.set_keys(Ok(vec![0xA2, 0xA4]));
        assert!(matches!(f.tick(20), Some(ChordEvent::Stop)));
        assert_eq!(f.p.keys(), &[0xA2, 0xA4]);
        assert_eq!(f.p.label(), "Ctrl + Alt");
        // 非法配置 -> 退回默认键
        f.p.set_keys(Err("不认识这个按键：foo".to_string()));
        assert_eq!(f.p.keys(), &[0xA2, 0x5B]);
        assert_eq!(f.p.label(), "Ctrl + Win");
        assert_eq!(f.p.error(), Some("不认识这个按键：foo"));
        // 空表同样退回默认
        f.p.set_keys(Ok(Vec::new()));
        assert_eq!(f.p.keys(), &[0xA2, 0x5B]);
    }
}