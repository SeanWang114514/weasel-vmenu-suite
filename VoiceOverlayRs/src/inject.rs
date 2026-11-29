// inject.rs：SendInput / 退格双通道 / 剪贴板 / 焦点判定（含 UIA）。
//
// 本模块是 Python 参考实现（D:/rime-sandbox/voice-overlay.py L1641–L2159、
// voice_overlay_focus.py、voice_overlay_uia.py）的等价移植：
//   * 数值、判定顺序、日志文本逐字照 docs/spec-ui.md 第 4 节；
//   * 纯决策（stream_round / reconcile_plan / 焦点判定 / pacing）与实机共用同一份；
//   * 不新增依赖（只用 windows 0.61 + std）。
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, PostMessageW,
    SendMessageTimeoutW, SystemParametersInfoW, GUITHREADINFO, SMTO_ABORTIFHUNG, SPI_GETWORKAREA,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_KEYDOWN, WM_KEYUP, WM_NULL,
};

// windows crate 没有绑定 GlobalFree（投递失败时必须释放内存），自己声明。
#[allow(non_snake_case)]
#[link(name = "kernel32")]
extern "system" {
    fn GlobalFree(h: *mut c_void) -> *mut c_void;
}

fn log_out(msg: String) {
    crate::log::out(msg);
}

// ============================================================= 常量
const VK_BACK: u8 = 0x08;
const BACKSPACE_SCAN_FALLBACK: u16 = 0x0E;

/// 慢通道每格：按住 BACKSPACE_HOLD + 松开后 BACKSPACE_GAP（实测 hold:gap = 12:12）。
const BACKSPACE_HOLD: f64 = 0.012;
const BACKSPACE_GAP: f64 = 0.012;
/// 慢通道每格下限（低于此值会静默丢退格）。
const BACKSPACE_FLOOR: f64 = BACKSPACE_HOLD + BACKSPACE_GAP; // 0.024
/// keybd_event 每格固定开销（实测一轮两次调用约 9ms）。
const BACKSPACE_OVERHEAD: f64 = 0.009;
/// 等修饰键松开的默认上限（秒）。
const MOD_RELEASE_WAIT: f64 = 120.0;

/// Ctrl 系列虚拟键（Python 的 CTRL_VKS：左右 Ctrl，不含泛化的 VK_CONTROL）。
const CTRL_VKS: [i32; 2] = [0xA2, 0xA3]; // VK_LCONTROL, VK_RCONTROL
/// Win 系列虚拟键（Python 的 WIN_VKS）。
const WIN_VKS: [i32; 2] = [0x5B, 0x5C]; // VK_LWIN, VK_RWIN

const CF_UNICODETEXT: u32 = 13;
const CLIP_RETRY: usize = 5;

/// UIA 焦点判定超时（参考实现 focused_verdict 默认 0.5s）。
const UIA_TIMEOUT_MS: u64 = 500;
/// 悬浮球提示文案（复制分支与 probe 输出共用）。
const TOAST_TEXT: &str = "已复制";

// UIA 属性 / ControlType 常量（windows crate 已有 Define 但这里只需这几个）
const UIA_P_VALUEISREADONLY: i32 = 30046;
const CT_EDIT: i32 = 50004;
const CT_DOCUMENT: i32 = 50030;
/// 结构容器：焦点在窗口/面板本身，交给类名表继续判。
const STRUCTURAL_CTS: [i32; 4] = [50033, 50032, 50026, 50025]; // Pane/Window/Group/Custom

const VT_I4: u16 = 3;
const VT_BOOL: u16 = 11;

// ============================================================= 公共类型
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict { Edit, NonEdit, Unknown }

impl Verdict {
    pub fn as_str(&self) -> &'static str {
        match self {
            Verdict::Edit => "edit",
            Verdict::NonEdit => "nonedit",
            Verdict::Unknown => "unknown",
        }
    }
}

#[derive(Clone)]
pub struct FocusFacts {
    pub fg: isize, pub focus: isize, pub caret: isize,
    pub fg_cls: String, pub focus_cls: String,
    pub verdict: Verdict, pub uia_ok: bool,
    pub uia_ct: String, pub uia_name: String,
}

// ============================================================= 名单（逐字照 voice_overlay_focus.py）
/// 顶层窗口类名 -> 绝无可编辑区（桌面 / 任务栏 / 终端 / 控制台）。
const NONEDIT_WINDOW_CLASSES: &[&str] = &[
    "#32769",
    "progman", "workerw",
    "chineseocrlitedesktop",
    "shell_traywnd", "shell_secondarytraywnd",
    "shell_dll_defview", "shelldll_defview", "tasklistthumbnailwnd",
    "toplevelwindowforoverflowxamlisland", "xamlislandwindow",
    "pathwindowclass", "dragwindow",
    "consolewindowclass", "pseudoconsolewindow", "conhost", "conhosticonsole",
    "cascadia_hosting_window_class",
];

/// 焦点控件类名 -> 绝无可编辑区（标准 Win32 死控件 + 实测命中的）。
/// 注意：Chrome_RenderWidgetHostHWND / Internet Explorer_Server 这类渲染/文档控件
/// 故意不收录 —— 它们在浏览器里恰恰是正文输入区。
const NONEDIT_FOCUS_CLASSES: &[&str] = &[
    "button", "static", "syslink", "toolbarwindow32", "rebarwindow32",
    "msctls_statusbar32", "msctls_progress32", "msctls_trackbar32",
    "scrollbar", "systabcontrol32", "systreeview32", "syslistview32",
    "systoolbar32", "listbox", "comboboxex32", "msctls_updown32",
    "tooltips_class32", "shell_traywnd", "shell_secondarytraywnd",
    "traynotifywnd", "shell_dll_defview", "shelldll_defview",
    "progman", "workerw", "directuihwnd", "tasklistthumbnailwnd",
    "toplevelwindowforoverflowxamlisland", "pathwindowclass", "dragwindow",
];

/// 顶层窗口类名 -> 这个窗口里默认有可编辑区（唯一走顶层类名的正判）。
const EDIT_WINDOW_CLASSES: &[&str] = &[
    "chrome_widgetwin_1", "chrome_widgetwin_0",
    "mozillawindowclass", "mozilla hidden window", "mozillahiddenwindow",
    "applicationsframewindow",
    "wechatmainwndforpc", "timwindowclass",
    "sunawtframe",
    "obsidianmainwnd", "claudedesktop", "fernflowerwndclass",
    "webview", "webview2", "msedgewebview2",
];

/// 焦点控件类名里的编辑类（正向，子串匹配）。
const EDIT_FOCUS_SUBSTRINGS: &[&str] = &[
    "edit", "richedit", "textbox", "textinput", "textfield", "textarea",
    "inputbox", "scintilla", "_wwg", "windowsforms10.edit", "msctls_edit",
    "editor", "monaco", "richtext", "webbrowser", "internet explorer_server",
    "htmlview", "docview", "tsfinput", "imeedit",
];

/// 自绘界面的正向 token（顶层窗口类名带版本号的变体，如 Qt5152QWindowIcon）。
const EDIT_CLASS_TOKENS: &[&str] = &[
    "chrome_widgetwin", "mozillawindowclass", "webview", "applicationframe",
    "claudedesktop", "obsidianmainwnd",
];

/// 快通道黑名单：UWP / XAML 岛不吃投递的键消息，直接退回慢通道。
const FAST_DELETE_BLOCK_CLASSES: &[&str] = &[
    "windows.ui.core.corewindow", "corewindow", "xamlislandwindow",
    "xamlislandwindowclass", "applicationframehost",
    "microsoft.ui.content.desktopchildsitebridge", "winuidesktopwin32windowclass",
    "windows.ui.composition.desktopwindowcontentbridge",
];

/// UIA ControlType 可读名（probe 输出 ControlType=%s(%s)）。
const CT_NAMES: &[(i32, &str)] = &[
    (50000, "Button"), (50001, "Calendar"), (50002, "CheckBox"), (50003, "ComboBox"),
    (50004, "Edit"), (50005, "Hyperlink"), (50006, "Image"), (50007, "ListItem"),
    (50008, "List"), (50009, "Menu"), (50010, "MenuBar"), (50011, "MenuItem"),
    (50012, "ProgressBar"), (50013, "RadioButton"), (50014, "ScrollBar"),
    (50015, "Slider"), (50016, "Spinner"), (50017, "StatusBar"), (50018, "Tab"),
    (50019, "TabItem"), (50020, "Text"), (50021, "ToolBar"), (50022, "ToolTip"),
    (50023, "Tree"), (50024, "TreeItem"), (50025, "Custom"), (50026, "Group"),
    (50027, "Thumb"), (50028, "DataGrid"), (50029, "DataItem"), (50030, "Document"),
    (50031, "SplitButton"), (50032, "Window"), (50033, "Pane"), (50034, "Header"),
    (50035, "HeaderItem"), (50036, "Table"), (50037, "TitleBar"), (50038, "Separator"),
    (50039, "SemanticZoom"), (50040, "AppBar"),
];

fn ct_name(ct: &str) -> &'static str {
    if let Ok(id) = ct.parse::<i32>() {
        for &(k, v) in CT_NAMES {
            if k == id {
                return v;
            }
        }
    }
    "?"
}

/// 会话级「投不出去」窗口类黑名单（Python 的 _FAST_BAD_CLASSES）。
static FAST_BAD_CLASSES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn bad_classes_contains(cls: &str) -> bool {
    match FAST_BAD_CLASSES.lock() {
        Ok(list) => list.iter().any(|c| c == cls),
        Err(_) => false,
    }
}

fn bad_classes_insert(cls: &str) {
    if let Ok(mut list) = FAST_BAD_CLASSES.lock() {
        if !list.iter().any(|c| c == cls) {
            list.push(cls.to_string());
        }
    }
}

// ============================================================= 小工具
/// Python 的 _low()：(name or "").strip().lower()
fn low(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Python %r 的等价形式（单引号字符串），保证日志文本与参考实现逐字一致。
fn py_repr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

fn sleep_secs(secs: f64) {
    if secs > 0.0 && secs.is_finite() {
        std::thread::sleep(Duration::from_secs_f64(secs));
    }
}

fn hwnd_raw(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

// ============================================================= 纯决策：焦点判定
/// 焦点判定（voice_overlay_focus.py 的 judge_focus_target，9 步顺序不可重排）。
pub fn judge_focus_target(
    fg_cls: &str,
    focus_cls: &str,
    focus_hwnd: isize,
    known_window_class: bool,
    uia: Option<Verdict>,
) -> Verdict {
    let focus_l = low(focus_cls);
    let fg_l = low(fg_cls);

    // 1. 顶层窗口类名命中「绝无可编辑区」-> NONEDIT（最高优先，防陈旧 hwndFocus）
    if known_window_class && NONEDIT_WINDOW_CLASSES.contains(&fg_l.as_str()) {
        return Verdict::NonEdit;
    }
    // 2. UIA 说能输入
    if uia == Some(Verdict::Edit) {
        return Verdict::Edit;
    }
    // 3. UIA 说收不了文字
    if uia == Some(Verdict::NonEdit) {
        return Verdict::NonEdit;
    }
    // 4. 拿不到焦点控件 -> UNKNOWN
    if focus_hwnd == 0 {
        return Verdict::Unknown;
    }
    // 5. 顶层窗口类名命中「自绘界面默认有可编辑区」
    if EDIT_WINDOW_CLASSES.contains(&fg_l.as_str()) {
        return Verdict::Edit;
    }
    // 6. 焦点控件类名含编辑子串
    for sub in EDIT_FOCUS_SUBSTRINGS.iter() {
        if focus_l.contains(sub) {
            return Verdict::Edit;
        }
    }
    // 7. 焦点控件类名命中死物名单
    if NONEDIT_FOCUS_CLASSES.contains(&focus_l.as_str()) {
        return Verdict::NonEdit;
    }
    // 8. 焦点控件类名命中白名单或正向 token
    if EDIT_WINDOW_CLASSES.contains(&focus_l.as_str()) {
        return Verdict::Edit;
    }
    for tok in EDIT_CLASS_TOKENS.iter() {
        if focus_l.contains(tok) {
            return Verdict::Edit;
        }
    }
    // 9. 其余 -> UNKNOWN（没有正向证据；复制与否交给 wants_copy）
    Verdict::Unknown
}

/// 最终策略：非输入框就复制（voice_overlay_focus.py 的 wants_copy）。
pub fn wants_copy(v: Verdict, uia_ok: bool) -> bool {
    match v { Verdict::NonEdit => true, Verdict::Unknown => uia_ok, Verdict::Edit => false }
}

/// UIA 的 (ControlType, ValueIsReadOnly) -> 判定（voice_overlay_uia.py 的 decide）。
pub fn uia_decide(control_type: Option<i32>, value_readonly: Option<bool>) -> Verdict {
    let Some(ct) = control_type else { return Verdict::Unknown };
    if ct == CT_EDIT {
        return Verdict::Edit;
    }
    if ct == CT_DOCUMENT {
        // 记事本的编辑区就是 Document：只读标志才是分水岭。
        return match value_readonly {
            Some(false) => Verdict::Edit,
            Some(true) => Verdict::NonEdit,
            None => Verdict::Unknown,
        };
    }
    if STRUCTURAL_CTS.contains(&ct) {
        return Verdict::Unknown;
    }
    Verdict::NonEdit
}

// ============================================================= 纯决策：pacing / 流式 / 对账
/// 慢通道 pacing：预算装得下时墙钟等于预算，装不下压到可靠下限。
pub fn backspace_pace(n: usize, budget: f64) -> (f64, f64) {
    if n == 0 {
        return (0.0, 0.0);
    }
    let budget = if budget.is_nan() { 0.0 } else { budget };
    let mut per = budget / n as f64 - BACKSPACE_OVERHEAD;
    if per < BACKSPACE_FLOOR {
        per = BACKSPACE_FLOOR;
    }
    let hold = per * (BACKSPACE_HOLD / BACKSPACE_FLOOR); // 即 per/2
    (hold, per - hold)
}

/// 快通道 pacing：没有每格下限，0 = 一口气投完。
pub fn fast_delete_pace(n: usize, budget: f64) -> f64 {
    if n == 0 {
        return 0.0;
    }
    let mut b = if budget.is_nan() { 0.0 } else { budget };
    if b < 0.0 {
        b = 0.0;
    }
    b / n as f64
}

/// 键消息 lParam：低 16 位重复计数 1，16-23 位 scan code；松开再加 30/31 位。
pub fn fast_delete_lparam(scan: u16, up: bool) -> isize {
    let mut lp: isize = 1 | ((scan as isize) << 16);
    if up {
        lp |= (1 << 30) | (1 << 31);
    }
    lp
}

/// 快通道是否允许对该窗口类投递（UWP / XAML 岛不吃投递键消息）。
pub fn fast_delete_class_ok(cls: &str) -> bool {
    !FAST_DELETE_BLOCK_CLASSES.contains(&low(cls).as_str())
}

/// 公共前缀长度（按字符 / code point，绝不能用字节）。
fn char_prefix_len(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// 流式双轮稳定前缀：返回本轮可下发的增量（None = 模型改写了已上屏内容）。
pub fn stream_step(prev: &str, cur: &str, emitted: &str) -> Option<String> {
    if prev.is_empty() {
        return Some(String::new()); // 首轮只播种，不下发
    }
    let stable_len = char_prefix_len(prev, cur);
    let stable: String = cur.chars().take(stable_len).collect();
    if stable.starts_with(emitted) {
        Some(stable.chars().skip(char_len(emitted)).collect())
    } else {
        None
    }
}

/// 改写冻结时的前向续发：小改写追加尾巴，大幅改写仍冻结。
pub fn stream_recover(partial: &str, emitted: &str) -> Option<String> {
    if emitted.is_empty() || partial.is_empty() {
        return None;
    }
    let emitted_len = char_len(emitted);
    let partial_len = char_len(partial);
    if partial_len <= emitted_len {
        return None;
    }
    let overlap = emitted_len.min(partial_len);
    let bad = emitted
        .chars()
        .zip(partial.chars())
        .take(overlap)
        .filter(|(a, b)| a != b)
        .count();
    if bad > std::cmp::max(4, emitted_len / 3) {
        return None;
    }
    Some(partial.chars().skip(emitted_len).collect())
}

/// 流式一轮决策：(增量, "stable" | "forward" | "deferred")。
pub fn stream_round(prev: &str, cur: &str, emitted: &str) -> (String, &'static str) {
    if let Some(delta) = stream_step(prev, cur, emitted) {
        return (delta, "stable");
    }
    match stream_recover(cur, emitted) {
        None => (String::new(), "deferred"),
        Some(delta) => (delta, "forward"),
    }
}

// ============================================================= 最终对账
pub enum Plan {
    None(String),
    Keep(String),
    Trim { trim: usize, insert: String },
    Rewrite { trim: usize, insert: String },
    KeepAll,
}

/// 最终对账：只删「真正变了」的那一截尾巴，再补新尾巴。
pub fn reconcile_plan(text: &str, emitted: &str) -> Plan {
    if emitted.is_empty() {
        return Plan::None(text.to_string());
    }
    if text.is_empty() {
        return Plan::KeepAll;
    }
    if text.starts_with(emitted) {
        return Plan::Keep(text[emitted.len()..].to_string());
    }
    let p = char_prefix_len(text, emitted);
    let emitted_len = char_len(emitted);
    let trim = emitted_len - p;
    if trim == 0 {
        // 理论到不了（已被 startswith 拦下），保留分支以防字符边界异常
        return Plan::Rewrite { trim: emitted_len, insert: text.to_string() };
    }
    Plan::Trim { trim, insert: text.chars().skip(p).collect() }
}

// ============================================================= Win32：窗口 / 焦点采集
fn window_class(hwnd: isize) -> String {
    if hwnd == 0 {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd_raw(hwnd), &mut buf) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

/// 前台窗口句柄（0 = 没有）。
pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// 采信 GetGUIThreadInfo 的焦点/前台/类名（不跑 UIA、不做判定；快通道与 focus_facts 共用）。
fn probe_window_focus() -> (isize, isize, isize, String, String) {
    let fg_hwnd = unsafe { GetForegroundWindow() };
    let fg = fg_hwnd.0 as isize;
    let fg_cls = window_class(fg);
    let mut focus = 0isize;
    let mut caret = 0isize;
    if fg != 0 {
        let tid = unsafe { GetWindowThreadProcessId(fg_hwnd, None) };
        if tid != 0 {
            let mut gti: GUITHREADINFO = unsafe { std::mem::zeroed() };
            gti.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            if unsafe { GetGUIThreadInfo(tid, &mut gti) }.is_ok() {
                focus = gti.hwndFocus.0 as isize;
                caret = gti.hwndCaret.0 as isize;
            }
        }
    }
    let focus_cls = window_class(focus);
    (fg, focus, caret, fg_cls, focus_cls)
}

/// UIA 采集结果。
#[derive(Clone, Default)]
struct UiaFacts {
    ct: Option<i32>,
    cls: String,
    name: String,
    readonly: Option<bool>,
}

/// probe 需要、但契约 FocusFacts 里没有的 UIA 附带事实（只在本模块内部流转）。
#[derive(Clone, Default)]
struct UiaExtra {
    /// UIA 失败原因（UIA 没工作：%s）
    err: String,
    /// UIA 焦点元素的 ClassName（class=%r）
    cls: String,
    /// UIA 自己的判定（edit/nonedit/unknown），空 = off
    state: String,
}

static UIA_EXTRA: Mutex<UiaExtra> = Mutex::new(UiaExtra {
    err: String::new(),
    cls: String::new(),
    state: String::new(),
});

fn set_uia_extra(err: String, cls: String, state: String) {
    if let Ok(mut e) = UIA_EXTRA.lock() {
        e.err = err;
        e.cls = cls;
        e.state = state;
    }
}

fn take_uia_extra() -> UiaExtra {
    match UIA_EXTRA.lock() {
        Ok(e) => e.clone(),
        Err(_) => UiaExtra::default(),
    }
}

// ============================================================= UIA（COM）
/// GetCurrentPropertyValue 的返回槽：自定义 VARIANT 布局（x64 共 24 字节）。
/// 为什么手写：windows crate 的 GetCurrentPropertyValue 被 feature Win32_System_Ole
/// 挡住，而 Cargo.toml 没开那个 feature；直接走 vtable 第 10 槽（与 Python 的
/// _vt(el, 10, ...) 完全一致）就不需要 Ole。
#[repr(C)]
#[derive(Clone, Copy)]
union RawVariantValue {
    ll_val: i64,
    l_val: i32,
    bstr_val: *mut c_void,
    punk_val: *mut c_void,
    _pad: [u8; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawVariant {
    vt: u16,
    r1: u16,
    r2: u16,
    r3: u16,
    val: RawVariantValue,
}

type GetCurrentPropertyValueFn =
    unsafe extern "system" fn(*mut c_void, i32, *mut RawVariant) -> i32;

/// 直接取 IUIAutomationElement vtable 第 10 槽读一个属性（HRESULT 语义）。
unsafe fn uia_raw_prop(el: *mut c_void, pid: i32) -> Option<RawVariant> {
    if el.is_null() {
        return None;
    }
    let vtable = *(el as *const *const usize);
    if vtable.is_null() {
        return None;
    }
    let slot = *vtable.add(10);
    if slot == 0 {
        return None;
    }
    let f: GetCurrentPropertyValueFn = std::mem::transmute::<usize, GetCurrentPropertyValueFn>(slot);
    let mut v: RawVariant = std::mem::zeroed();
    let hr = f(el, pid, &mut v);
    if hr < 0 {
        return None;
    }
    Some(v)
}

unsafe fn uia_raw_bool(el: *mut c_void, pid: i32) -> Option<bool> {
    let v = uia_raw_prop(el, pid)?;
    match v.vt {
        VT_BOOL => Some(v.val.l_val != 0),
        VT_I4 => Some(v.val.l_val != 0),
        _ => None,
    }
}

/// 读「值是否只读」（30046）：先按参考实现读属性，读不到再问 ValuePattern。
unsafe fn read_value_readonly(el: &IUIAutomationElement) -> Option<bool> {
    if let Some(v) = uia_raw_bool(el.as_raw(), UIA_P_VALUEISREADONLY) {
        return Some(v);
    }
    let pat: IUIAutomationValuePattern = el.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
    pat.CurrentIsReadOnly().ok().map(|b| b.as_bool())
}

fn uia_collect(err: &mut String) -> Option<UiaFacts> {
    let uia: IUIAutomation = match unsafe {
        CoCreateInstance(&CUIAutomation, None::<&windows::core::IUnknown>, CLSCTX_ALL)
    } {
        Ok(u) => u,
        Err(e) => {
            *err = format!("CoCreateInstance failed: {:#010x}", e.code().0 as u32);
            return None;
        }
    };
    let el = match unsafe { uia.GetFocusedElement() } {
        Ok(el) => el,
        Err(_) => {
            *err = "no focused element".to_string();
            return None;
        }
    };
    let ct = unsafe { el.CurrentControlType() }.ok().map(|v| v.0);
    if ct.is_none() && err.is_empty() {
        *err = "no ControlType".to_string();
    }
    let cls = unsafe { el.CurrentClassName() }
        .ok()
        .map(|b| String::from_utf16_lossy(&b))
        .unwrap_or_default();
    let name = unsafe { el.CurrentName() }
        .ok()
        .map(|b| String::from_utf16_lossy(&b))
        .unwrap_or_default();
    let readonly = unsafe { read_value_readonly(&el) };
    Some(UiaFacts { ct, cls, name, readonly })
}

/// 在独立线程里跑 UIA 并限时：目标进程卡住时绝不冻住调用方（Python 同做法）。
fn uia_focused(timeout: Duration) -> (Option<UiaFacts>, String) {
    let (tx, rx) = std::sync::mpsc::channel::<(Option<UiaFacts>, String)>();
    let spawned = std::thread::Builder::new()
        .name("uia-probe".to_string())
        .spawn(move || {
            let mut err = String::new();
            let facts = unsafe {
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                let inited = hr.0 >= 0;
                let facts = uia_collect(&mut err);
                if inited {
                    CoUninitialize();
                }
                facts
            };
            let _ = tx.send((facts, err));
        });
    if spawned.is_err() {
        return (None, "spawn failed".to_string());
    }
    match rx.recv_timeout(timeout) {
        Ok(v) => v,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            (None, format!("timeout>{}s", timeout.as_secs_f64()))
        }
        Err(_) => (None, "no focused element".to_string()),
    }
}

/// 采集前台/焦点事实 + UIA + 9 步判定（focus_facts + focus_target_state 的等价物）。
pub fn focus_facts() -> FocusFacts {
    let (fg, focus, caret, fg_cls, focus_cls) = probe_window_focus();
    let mut f = FocusFacts {
        fg, focus, caret,
        fg_cls: fg_cls.clone(),
        focus_cls: focus_cls.clone(),
        verdict: Verdict::Unknown,
        uia_ok: false,
        uia_ct: String::new(),
        uia_name: String::new(),
    };
    if fg == 0 {
        // 没有前台窗口：不做 UIA，判定恒 UNKNOWN（同参考实现）
        set_uia_extra(String::new(), String::new(), String::new());
        return f;
    }

    let (facts, err) = uia_focused(Duration::from_millis(UIA_TIMEOUT_MS));
    let mut uia_err = String::new();
    let mut uia_cls = String::new();
    let mut uia_state = String::new();
    let mut uia_verdict: Option<Verdict> = None;

    match facts {
        Some(uf) => {
            uia_cls = uf.cls.clone();
            if let Some(ct) = uf.ct {
                let d = uia_decide(Some(ct), uf.readonly);
                f.uia_ok = true;
                f.uia_ct = ct.to_string();
                f.uia_name = uf.name.chars().take(40).collect();
                uia_state = d.as_str().to_string();
                uia_verdict = Some(d);
            } else {
                uia_err = if err.is_empty() { "no focused element".to_string() } else { err };
            }
        }
        None => uia_err = err,
    }

    f.verdict = judge_focus_target(&fg_cls, &focus_cls, focus, !fg_cls.is_empty(), uia_verdict);
    set_uia_extra(uia_err, uia_cls, uia_state);
    f
}

// ============================================================= 修饰键护栏
fn key_down(vk: i32) -> bool {
    let st = unsafe { GetAsyncKeyState(vk) };
    ((st as u16) & 0x8000) != 0
}

fn modifiers_down() -> bool {
    CTRL_VKS.iter().chain(WIN_VKS.iter()).any(|&vk| key_down(vk))
}

/// 上屏前等 Ctrl/Win 全部松开（最多 timeout 秒）。超时返回 false（宁可放弃注入）。
pub fn wait_modifiers_up(timeout_secs: f64) -> bool {
    if !(timeout_secs > 0.0) {
        return false;
    }
    let deadline = Instant::now() + Duration::from_secs_f64(timeout_secs);
    while Instant::now() < deadline {
        if !modifiers_down() {
            return true;
        }
        sleep_secs(0.05);
    }
    false
}

/// 修饰键护栏的默认超时（供调用方使用）。
pub fn mod_release_wait() -> f64 {
    MOD_RELEASE_WAIT
}

// ============================================================= 上屏：SendInput
/// 逐 UTF-16 code unit 注入（不经过剪贴板 / 输入法）。
/// 一次 SendInput(2n) 必须整段成功，否则只记日志返回 false（部分投递不可安全重发）。
pub fn send_text(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let units: Vec<u16> = s.encode_utf16().collect();
    let n = units.len();
    let mut inputs: Vec<INPUT> = Vec::with_capacity(n * 2);
    for &unit in units.iter() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    let want = (n * 2) as u32;
    if sent != want {
        log_out(format!("SendInput partial: {}/{}", sent, want));
        return false;
    }
    true
}

// ============================================================= 退格：双通道
/// 退格键 scan code（MapVirtualKeyW；取不到用 0x0E）。
fn backspace_scan() -> u16 {
    static SCAN: OnceLock<u16> = OnceLock::new();
    *SCAN.get_or_init(|| {
        let sc = unsafe { MapVirtualKeyW(VK_BACK as u32, MAPVK_VK_TO_VSC) } as u16;
        if sc != 0 { sc } else { BACKSPACE_SCAN_FALLBACK }
    })
}

/// 快通道目标：前台窗口所属线程的焦点控件（拿不到 / 不可信返回 0）。
fn fast_delete_hwnd() -> isize {
    let (fg, focus, _caret, fg_cls, focus_cls) = probe_window_focus();
    let hwnd = if focus != 0 { focus } else { fg };
    let raw_cls = if !focus_cls.is_empty() { focus_cls } else { fg_cls };
    let cls = low(&raw_cls);
    if hwnd == 0 {
        return 0;
    }
    if !fast_delete_class_ok(&cls) {
        log_out(format!(
            "fast delete: {} 不吃投递键消息 -> 退回慢通道",
            py_repr(&cls)
        ));
        return 0;
    }
    if !cls.is_empty() && bad_classes_contains(&cls) {
        log_out(format!(
            "fast delete: {} 本次会话已判定投不出去 -> 退回慢通道",
            py_repr(&cls)
        ));
        return 0;
    }
    hwnd
}

/// 探活：同步发一条 WM_NULL，目标没卡死返回 true（不是队列栅栏）。
fn probe_target_alive(hwnd: isize) -> bool {
    let r = unsafe {
        SendMessageTimeoutW(
            hwnd_raw(hwnd),
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            2000,
            None,
        )
    };
    r.0 != 0
}

/// 快通道：把 n 组 VK_BACK 直接 Post 给目标窗口，返回真正投出去的键数。
fn post_backspaces(hwnd: isize, n: usize, budget: f64) -> usize {
    let per = fast_delete_pace(n, budget);
    let scan = backspace_scan();
    let target = hwnd_raw(hwnd);
    let t0 = Instant::now();
    let mut posted = 0usize;
    for i in 0..n {
        let down = unsafe {
            PostMessageW(
                Some(target),
                WM_KEYDOWN,
                WPARAM(VK_BACK as usize),
                LPARAM(fast_delete_lparam(scan, false)),
            )
        };
        if down.is_err() {
            log_out(format!(
                "fast delete: PostMessage(WM_KEYDOWN|WM_KEYUP) rejected at {}/{}",
                i, n
            ));
            break;
        }
        let up = unsafe {
            PostMessageW(
                Some(target),
                WM_KEYUP,
                WPARAM(VK_BACK as usize),
                LPARAM(fast_delete_lparam(scan, true)),
            )
        };
        if up.is_err() {
            log_out(format!(
                "fast delete: PostMessage(WM_KEYDOWN|WM_KEYUP) rejected at {}/{}",
                i, n
            ));
            break;
        }
        posted += 1;
        if per > 0.0 && i + 1 < n {
            sleep_secs(per);
        }
    }
    let dt = t0.elapsed().as_secs_f64() * 1000.0;
    if posted > 0 {
        let alive = probe_target_alive(hwnd);
        let cls = window_class(hwnd);
        let label = if cls.is_empty() { format!("{:#x}", hwnd) } else { cls };
        let tail = if alive { "" } else { " [target unresponsive]" };
        log_out(format!(
            "fast delete: {}/{} chars -> {} in {:.0}ms ({:.2}ms/键, budget {:.1}s){}",
            n,
            posted,
            label,
            dt,
            dt / (posted.max(1) as f64),
            budget,
            tail
        ));
    } else {
        let cls = low(&window_class(hwnd));
        if !cls.is_empty() {
            bad_classes_insert(&cls);
        }
        let raw = window_class(hwnd);
        let label = if raw.is_empty() { format!("{:#x}", hwnd) } else { raw };
        log_out(format!("fast delete: 一个都没投出去 ({}) -> 退回慢通道", label));
    }
    posted
}

/// 慢通道（兜底）：真实键盘注入 keybd_event，每格 >= 24ms。
fn send_backspaces_slow(n: usize, budget: f64) -> bool {
    let (hold, gap) = backspace_pace(n, budget);
    let scan = backspace_scan() as u8;
    let t0 = Instant::now();
    for _ in 0..n {
        unsafe { keybd_event(VK_BACK, scan, KEYBD_EVENT_FLAGS(0), 0) };
        if hold > 0.0 {
            sleep_secs(hold);
        }
        unsafe { keybd_event(VK_BACK, scan, KEYEVENTF_KEYUP, 0) };
        if gap > 0.0 {
            sleep_secs(gap);
        }
    }
    let dt = t0.elapsed().as_secs_f64() * 1000.0;
    log_out(format!(
        "slow delete: {} chars in {:.0}ms ({:.0}ms/键, budget {:.1}s)",
        n,
        dt,
        dt / (n.max(1) as f64),
        budget
    ));
    true
}

/// 退格 n 次：先快通道，投不全再用慢通道补差值（总数恒为 n）。
pub fn send_backspaces(n: usize, budget: Option<f64>) -> bool {
    if n == 0 {
        return true;
    }
    if modifiers_down() {
        log_out(format!("backspace skipped: modifiers still held (n={})", n));
        return false;
    }
    let budget = budget.unwrap_or_else(|| crate::cfg::reconcile_secs() as f64);
    if crate::cfg::fast_delete_enabled() {
        let hwnd = fast_delete_hwnd();
        if hwnd != 0 {
            let posted = post_backspaces(hwnd, n, budget);
            if posted >= n {
                return true;
            }
            if posted > 0 {
                // 投了一半：剩下的用慢通道补齐，绝不能拿 n 去补（会多吃用户文字）
                return send_backspaces_slow(n - posted, 0.0);
            }
            // 一个都没投出去 -> 整段退回慢通道
        }
    }
    send_backspaces_slow(n, budget)
}

// ============================================================= 剪贴板
fn open_clipboard_retry() -> bool {
    for attempt in 0..CLIP_RETRY {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        sleep_secs(0.03 * (attempt as f64 + 1.0));
    }
    false
}

/// 写剪贴板（CF_UNICODETEXT）。成功路径绝不 GlobalFree（所有权已交系统）。
pub fn set_clipboard_text(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    if !open_clipboard_retry() {
        log_out("clipboard: OpenClipboard busy, copy skipped".to_string());
        return false;
    }
    let result = (|| -> bool {
        if unsafe { EmptyClipboard() }.is_err() {
            log_out("clipboard: EmptyClipboard failed".to_string());
            return false;
        }
        let mut data: Vec<u16> = s.encode_utf16().collect();
        data.push(0); // 末尾 NUL
        let bytes = data.len() * 2;
        let h: HGLOBAL = match unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) } {
            Ok(h) => h,
            Err(_) => {
                log_out("clipboard: GlobalAlloc failed".to_string());
                return false;
            }
        };
        let p = unsafe { GlobalLock(h) };
        if p.is_null() {
            log_out("clipboard: GlobalLock failed".to_string());
            unsafe { GlobalFree(h.0) };
            return false;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, p as *mut u8, bytes);
        }
        let _ = unsafe { GlobalUnlock(h) };
        if unsafe { SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0))) }.is_err() {
            log_out("clipboard: SetClipboardData failed".to_string());
            unsafe { GlobalFree(h.0) };
            return false;
        }
        true
    })();
    unsafe { let _ = CloseClipboard(); }
    result
}

unsafe fn wstring_at(p: *const u16) -> String {
    let mut len = 0usize;
    while len < 1_000_000 && *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}

/// 读剪贴板文本（非文本内容返回空串）。
pub fn get_clipboard_text() -> String {
    // 本进程刚 SetClipboardData 又 CloseClipboard 之后，紧接着的 OpenClipboard 可能
    // 返回成功但剪贴板尚未真正释放，GetClipboardData 会报 ERROR_CLIPBOARD_NOT_OPEN(1418)；
    // 短暂退避重开即可读到。本函数只服务 --copy-text 校验，退避不影响注入/日志行为。
    for attempt in 0..CLIP_RETRY {
        if !open_clipboard_retry() {
            return String::new();
        }
        let gc = unsafe { GetClipboardData(CF_UNICODETEXT) };
        let mut out = String::new();
        let mut ok = false;
        match gc {
            Ok(h) => {
                if !h.0.is_null() {
                    let handle = HGLOBAL(h.0);
                    let p = unsafe { GlobalLock(handle) };
                    if !p.is_null() {
                        out = unsafe { wstring_at(p as *const u16) };
                        let _ = unsafe { GlobalUnlock(handle) };
                    }
                }
                ok = true; // 剪贴板确实是开的（哪怕是别的格式），不必再重试
            }
            Err(_) => {
                let not_open = unsafe { windows::Win32::Foundation::GetLastError() }.0 == 1418;
                if !not_open {
                    ok = true; // 其它失败（例如没有文本）→ 按空串处理，不重试
                }
            }
        }
        if ok {
            unsafe { let _ = CloseClipboard(); }
            return out;
        }
        unsafe { let _ = CloseClipboard(); }
        sleep_secs(0.03 * (attempt as f64 + 1.0));
    }
    String::new()
}

// ============================================================= CLI：--probe-focus 8 行
/// --probe-focus 的输出行（顺序稳定；UIA 焦点元素一行仅在拿到 ControlType 时出现）。
pub fn probe_focus_lines() -> Vec<String> {
    let f = focus_facts();
    let extra = take_uia_extra();
    let mut lines: Vec<String> = Vec::with_capacity(8);

    lines.push(format!(
        "前台窗口类名 : {}",
        if f.fg_cls.is_empty() { "?" } else { f.fg_cls.as_str() }
    ));
    lines.push(format!(
        "焦点控件类名 : {}",
        if f.focus_cls.is_empty() { "-" } else { f.focus_cls.as_str() }
    ));
    lines.push(format!("焦点控件句柄 : {}", f.focus));
    lines.push(format!("caret 句柄   : {}（只用于日志，不参与判定）", f.caret));

    let uia_state = if extra.state.is_empty() { "off" } else { extra.state.as_str() };
    let uia_suffix = if f.uia_ok {
        String::new()
    } else {
        let reason = if extra.err.is_empty() { "未启用" } else { extra.err.as_str() };
        format!("（UIA 没工作：{}）", reason)
    };
    lines.push(format!("UIA 判定     : {}{}", uia_state, uia_suffix));

    if !f.uia_ct.is_empty() {
        lines.push(format!(
            "UIA 焦点元素 : ControlType={}({}) class={} name={}",
            f.uia_ct,
            ct_name(&f.uia_ct),
            py_repr(&extra.cls),
            py_repr(&f.uia_name)
        ));
    }
    lines.push(format!("判定         : {}", f.verdict.as_str()));
    lines.push(format!(
        "本轮行为     : {}",
        if wants_copy(f.verdict, f.uia_ok) {
            format!("复制完整识别内容到剪贴板 + 悬浮球只显示「{}」", TOAST_TEXT)
        } else {
            "完整注入到焦点控件 + 悬浮球只显示绿色对勾".to_string()
        }
    ));
    lines
}

// ============================================================= CLI：--selftest
/// 模块自检：结构体尺寸、工作区、stream/reconcile 全用例、pacing、焦点名单、
/// wants_copy 四组、UIA decide。返回 false 表示有用例失败（已逐条写日志）。
pub fn selftest() -> bool {
    let mut pass = 0usize;
    let mut fails: Vec<String> = Vec::new();

    macro_rules! chk {
        ($cond:expr, $($arg:tt)*) => {
            if $cond { pass += 1; } else { fails.push(format!($($arg)*)); }
        };
    }

    // 1) SendInput 结构体尺寸（x64 应为 40）
    chk!(
        std::mem::size_of::<INPUT>() == 40,
        "INPUT size {} != 40",
        std::mem::size_of::<INPUT>()
    );

    // 2) 工作区读取正常（宽高 > 200）
    {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        let spi = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut rc as *mut RECT as *mut c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        chk!(spi.is_ok() && w > 200 && h > 200, "work area broken: {}x{}", w, h);
    }

    // 3) 流式双轮稳定前缀
    chk!(stream_step("", "今天天气", "").as_deref() == Some(""), "stream_step seed");
    chk!(stream_step("今天天", "今天天气真好", "").as_deref() == Some("今天天"), "stream_step append");
    chk!(stream_step("今天天气真好", "今天天气真好", "今天天").as_deref() == Some("气真好"), "stream_step stable tail");
    chk!(stream_step("今天天气真好", "今天天气真好", "今天天气真好").as_deref() == Some(""), "stream_step fully emitted");
    chk!(stream_step("今天天气", "明天天气", "今天天气").is_none(), "stream_step rewrite");
    chk!(stream_step("今天天气真好", "今天天", "今天天气真好").is_none(), "stream_step shrink");

    // 4) 改写冻结时的前向续发
    chk!(stream_recover("今天天气", "今天天气真好").is_none(), "recover shorter");
    chk!(stream_recover("今天天气真好", "今天天气真好").is_none(), "recover equal");
    chk!(stream_recover("今天天气真的好啊", "今天天气真好").as_deref() == Some("好啊"), "recover forward tail");
    chk!(
        stream_recover("完全换了另一句话在说别的内容", "今天天气真好还行吧").is_none(),
        "recover big rewrite"
    );

    // 5) 流式一轮决策
    chk!(stream_round("今天天", "今天天气真好", "") == ("今天天".to_string(), "stable"), "round stable 1");
    chk!(
        stream_round("今天天气真好", "今天天气真好", "今天天气真好") == (String::new(), "stable"),
        "round stable 2"
    );
    chk!(
        stream_round("今天天气", "明天天气", "今天天气") == (String::new(), "deferred"),
        "round deferred"
    );
    chk!(
        stream_round("今天天气真好", "今天天气真的好啊", "今天天气真好") == ("好啊".to_string(), "forward"),
        "round forward"
    );

    // 6) 最终对账决策
    match reconcile_plan("随便什么", "") {
        Plan::None(t) => chk!(t == "随便什么", "plan none payload"),
        _ => chk!(false, "plan none mode"),
    }
    match reconcile_plan("今天天气真好 我们去吧", "今天天气真好") {
        Plan::Keep(t) => chk!(t == " 我们去吧", "plan keep payload"),
        _ => chk!(false, "plan keep mode"),
    }
    match reconcile_plan("今天天气真好", "今天天气不错") {
        Plan::Trim { trim, insert } => chk!(trim == 2 && insert == "真好", "plan trim payload"),
        _ => chk!(false, "plan trim mode"),
    }
    chk!(matches!(reconcile_plan("", "今天天气真好"), Plan::KeepAll), "plan keep_all");
    match reconcile_plan("今天天气真好啊", "今天天气真不错") {
        Plan::Trim { trim, insert } => chk!(trim == 2 && insert == "好啊", "plan trim 2"),
        _ => chk!(false, "plan trim 2 mode"),
    }
    match reconcile_plan("今天天气", "今天天气真好") {
        Plan::Trim { trim, insert } => chk!(trim == 2 && insert.is_empty(), "plan trim shorter"),
        _ => chk!(false, "plan trim shorter mode"),
    }
    match reconcile_plan("你好世界", "今天天气真好") {
        Plan::Trim { trim, insert } => chk!(trim == 6 && insert == "你好世界", "plan trim full"),
        _ => chk!(false, "plan trim full mode"),
    }
    match reconcile_plan("今天天气真好我们去公园", "今天天气真好") {
        Plan::Keep(t) => chk!(t == "我们去公园", "plan keep long"),
        _ => chk!(false, "plan keep long mode"),
    }
    // 不变量：抹掉尾巴 trim 个再补 insert 必须恰好还原；事件数不比重写多
    for (old, new) in [
        ("今天天气不错", "今天天气真好"),
        ("今天天气真不错", "今天天气真好啊"),
        ("我们明天去公园散步吧", "我们明天去公园跑步吧"),
    ] {
        match reconcile_plan(new, old) {
            Plan::Trim { trim, insert } => {
                let old_chars: Vec<char> = old.chars().collect();
                let keep: String = old_chars[..old_chars.len() - trim].iter().collect();
                chk!(format!("{}{}", keep, insert) == new, "trim restore: {} -> {}", old, new);
                chk!(
                    trim + char_len(&insert) <= char_len(old) + char_len(new),
                    "trim heavier than rewrite"
                );
            }
            _ => chk!(false, "trim invariant mode: {} -> {}", old, new),
        }
    }
    // 退格数不随整句长度增长
    for n in [10usize, 40, 82, 126, 200] {
        let old: String = "甲".repeat(n);
        let mut new = "甲".repeat(n - 3);
        new.push_str("乙丙丁");
        match reconcile_plan(&new, &old) {
            Plan::Trim { trim, insert } => {
                chk!(trim == 3, "n={} 只该删 3 个字，实得 {}", n, trim);
                chk!(trim + char_len(&insert) == 6, "n={} 事件数应为 6", n);
            }
            _ => chk!(false, "n={} trim mode", n),
        }
    }

    // 7) 慢通道 pacing
    for n in [1usize, 3, 12, 24, 30] {
        let (h, g) = backspace_pace(n, 1.0);
        chk!((n as f64 * (h + g + BACKSPACE_OVERHEAD) - 1.0).abs() < 1e-9, "n={} 墙钟不是 1s", n);
        chk!(h > 0.0 && g > 0.0, "n={} 不能退化成 0 间隔", n);
    }
    for n in [31usize, 42, 46, 100] {
        let (h, g) = backspace_pace(n, 1.0);
        chk!((h + g - BACKSPACE_FLOOR).abs() < 1e-9, "n={} 应压到下限", n);
    }
    for n in [1usize, 5, 12, 31, 46, 200, 1000] {
        let (h, g) = backspace_pace(n, 1.0);
        chk!(h + g >= BACKSPACE_FLOOR - 1e-12, "n={} 低于可靠下限", n);
        chk!(h >= BACKSPACE_HOLD - 1e-12, "n={} 按住时间低于实测门槛", n);
    }
    {
        let (h, g) = backspace_pace(20, 2.0);
        chk!((20.0 * (h + g + BACKSPACE_OVERHEAD) - 2.0).abs() < 1e-9, "2s 预算墙钟不是 2s");
        chk!(backspace_pace(0, 1.0) == (0.0, 0.0), "backspace_pace(0) != (0,0)");
    }

    // 8) 快通道 pacing
    chk!(fast_delete_pace(46, 0.0) == 0.0, "0 秒必须一口气投完");
    chk!((fast_delete_pace(10, 1.0) - 0.1).abs() < 1e-12, "fast_delete_pace 10/1.0");
    chk!(fast_delete_pace(100, 3.0) == 0.03, "fast_delete_pace 100/3.0");
    chk!(fast_delete_pace(0, 1.0) == 0.0, "fast_delete_pace 0");
    chk!(fast_delete_pace(10, -5.0) == 0.0, "负数预算当 0");
    for n in [1usize, 12, 46, 1000] {
        chk!(fast_delete_pace(n, 0.1) <= 0.1 + 1e-12, "n={} 撞下限", n);
    }

    // 9) 键消息 lParam 位段 + 快通道黑名单
    chk!(fast_delete_lparam(0x0E, false) == 0x000E0001, "lparam down 0x0E");
    chk!(fast_delete_lparam(0x0E, true) == 0xC00E0001, "lparam up 0x0E");
    chk!(
        fast_delete_lparam(backspace_scan(), false) == (1 | ((backspace_scan() as isize) << 16)),
        "lparam scan code"
    );
    chk!(!fast_delete_class_ok("Windows.UI.Core.CoreWindow"), "blacklist corewindow");
    chk!(!fast_delete_class_ok("XamlIslandWindow"), "blacklist xamlisland");
    chk!(fast_delete_class_ok("RichEditD2DPT"), "allow richedit");
    chk!(fast_delete_class_ok("Chrome_WidgetWin_1"), "allow chrome");
    chk!(fast_delete_class_ok("TkChild"), "allow tkchild");
    chk!(fast_delete_class_ok(""), "allow empty class");

    // 10) 焦点判定（全部 focus_hwnd = 0x100）
    let focus_cases: [(&str, &str, Verdict); 17] = [
        ("Notepad", "RichEditD2DPT", Verdict::Edit),
        ("Chrome_WidgetWin_1", "Chrome_WidgetWin_1", Verdict::Edit),
        ("OpusApp", "_WwG", Verdict::Edit),
        ("#32770", "Button", Verdict::NonEdit),
        ("CabinetWClass", "DirectUIHWND", Verdict::NonEdit),
        ("Shell_TrayWnd", "Edit", Verdict::NonEdit),
        ("CASCADIA_HOSTING_WINDOW_CLASS", "Edit", Verdict::NonEdit),
        ("Progman", "Edit", Verdict::NonEdit),
        ("#32769", "Edit", Verdict::NonEdit),
        ("TkTopLevel", "TkChild", Verdict::Unknown),
        ("SomeCustomFrame", "SomeCustomFrame", Verdict::Unknown),
        ("Chrome_WidgetWin_0", "Chrome_WidgetWin_0", Verdict::Edit),
        ("ConsoleWindowClass", "ConsoleWindowClass", Verdict::NonEdit),
        ("WorkerW", "WorkerW", Verdict::NonEdit),
        ("Notepad", "NotepadTextBox", Verdict::Edit),
        ("mstsc", "TscShellContainerClass", Verdict::Unknown),
        ("#32768", "MenuItem", Verdict::Unknown),
    ];
    for (fg, focus, expect) in focus_cases {
        let got = judge_focus_target(fg, focus, 0x100, true, None);
        chk!(got == expect, "judge({}, {}) = {:?} != {:?}", fg, focus, got, expect);
    }
    // 拿不到焦点控件 -> UNKNOWN（第 4 步）
    chk!(judge_focus_target("Notepad", "Edit", 0, true, None) == Verdict::Unknown, "judge no focus hwnd");
    // UIA 压过类名三组
    chk!(
        judge_focus_target("Chrome_WidgetWin_1", "Chrome_WidgetWin_1", 0x100, true, Some(Verdict::NonEdit))
            == Verdict::NonEdit,
        "uia nonedit beats chrome"
    );
    chk!(
        judge_focus_target("SomeUnknownApp", "X", 0x100, true, Some(Verdict::Edit)) == Verdict::Edit,
        "uia edit"
    );
    chk!(
        judge_focus_target("Progman", "Edit", 0x100, true, Some(Verdict::Edit)) == Verdict::NonEdit,
        "fg nonedit window beats uia edit"
    );

    // 11) wants_copy 四组
    chk!(wants_copy(Verdict::NonEdit, false), "wants_copy nonedit !uia");
    chk!(wants_copy(Verdict::Unknown, true), "wants_copy unknown uia");
    chk!(!wants_copy(Verdict::Unknown, false), "wants_copy unknown !uia");
    chk!(!wants_copy(Verdict::Edit, true), "wants_copy edit uia");

    // 12) UIA decide
    chk!(uia_decide(Some(CT_EDIT), None) == Verdict::Edit, "decide edit");
    chk!(uia_decide(Some(CT_EDIT), Some(true)) == Verdict::Edit, "decide edit readonly");
    chk!(uia_decide(Some(CT_DOCUMENT), Some(false)) == Verdict::Edit, "decide document writable");
    chk!(uia_decide(Some(CT_DOCUMENT), Some(true)) == Verdict::NonEdit, "decide document readonly");
    chk!(uia_decide(Some(CT_DOCUMENT), None) == Verdict::Unknown, "decide document unknown");
    chk!(uia_decide(None, None) == Verdict::Unknown, "decide none");
    for ct in STRUCTURAL_CTS {
        chk!(uia_decide(Some(ct), None) == Verdict::Unknown, "decide structural {}", ct);
    }
    for ct in [50000i32, 50020, 50007, 50006, 50014, 50011, 50019, 50027, 50017] {
        chk!(uia_decide(Some(ct), None) == Verdict::NonEdit, "decide dead {}", ct);
    }

    // 13) 真空检查
    chk!(send_text(""), "send_text empty");
    chk!(send_backspaces(0, None), "send_backspaces 0");

    // 前端日志：真实焦点一轮（与参考实现 selftest 末尾一致）
    let f = focus_facts();
    log_out(format!(
        "focus selftest: fg={} focus={} state={}",
        if f.fg_cls.is_empty() { "?" } else { f.fg_cls.as_str() },
        if f.focus_cls.is_empty() { "-" } else { f.focus_cls.as_str() },
        f.verdict.as_str()
    ));

    if fails.is_empty() {
        log_out(format!("inject selftest OK ({} checks)", pass));
        true
    } else {
        for item in fails.iter() {
            log_out(format!("inject selftest FAIL: {}", item));
        }
        false
    }
}
