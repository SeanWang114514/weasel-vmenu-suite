// voice-settings.txt 读取（RIME_DIR 由 main 通过 set_rime_dir 设定）。
//
// 语义严格对齐 Python 参考实现 voice-overlay.py：
//   - 文件位置：RIME_DIR/voice-settings.txt（第 365 行）
//   - 每行 key=value，读取一律「按前缀 startswith(key) 取第一个 '=' 右侧并 strip」（第 529-539 行）
//   - 文件缺失 / 字段缺失 / 非法值 -> 一律退回默认，绝不 panic、绝不罢工
// 签名见 docs/api-contract.md。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::SystemTime;

static RIME: OnceLock<PathBuf> = OnceLock::new();

/// 由 main 在启动时设定（OnceLock，重复设置忽略）。
pub fn set_rime_dir(p: PathBuf) {
    let _ = RIME.set(p);
}

/// 当前 RIME_DIR；未设置时退回 exe 所在目录（与 Python APP_DIR 兜底一致）。
pub fn rime_dir() -> PathBuf {
    RIME.get().cloned().unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .unwrap_or_default()
    })
}

/// voice-settings.txt 的完整路径。
pub fn settings_path() -> PathBuf {
    rime_dir().join("voice-settings.txt")
}

/// 整文件读成 UTF-8 字符串；读不到 / 非法 UTF-8 -> None（Python 侧只捕获 OSError，
/// Rust 侧再宽一点：非法编码也当作「没有这个值」，绝不 panic）。
fn read_text() -> Option<String> {
    std::fs::read_to_string(settings_path()).ok()
}

/// 一次性读出整张表：每行 key=value。
/// 同一 key 出现多次时**保留第一次**（与 Python「逐行扫描、第一个匹配就返回」一致）；
/// 没有 '=' 的行、空 key 的行一律忽略。
pub fn read_raw() -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let Some(text) = read_text() else {
        return map;
    };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue; // 非法行：忽略
        };
        let k = k.trim();
        if k.is_empty() {
            continue;
        }
        map.entry(k.to_string()).or_insert_with(|| v.trim().to_string());
    }
    map
}

/// 读某个字段的原始值。**每次调用都重新读盘**（Python 的 _voice_setting 就是每次
/// open 一次；reconcile_secs / asr_input_device 依赖这个热更新语义）。
///
/// 匹配规则与 Python 完全一致：先 line.strip() 再 startswith(key)，命中后取第一个
/// '=' 右侧并 strip —— 即**前缀匹配**（因此 "hotkey" 也会匹配到
/// "hotkey_recorder_pid" 行；需要精确语义时用 hotkey_raw()）。找不到 -> None。
pub fn get(key: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    let text = read_text()?;
    for line in text.lines() {
        if !line.trim().starts_with(key) {
            continue;
        }
        // 前缀命中但没有 '=' 的坏行：跳过继续找（Python 这里会抛 IndexError，Rust 不崩）
        if let Some((_, v)) = line.split_once('=') {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// 布尔字段：1/true/on/yes（大小写无关，先 strip）；缺失/非法 -> default。
pub fn get_flag(key: &str, default: bool) -> bool {
    match get(key) {
        None => default,
        Some(v) => matches!(
            v.trim().to_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        ),
    }
}

/// 浮点字段：解析失败 -> None（调用方自己决定默认值）。
pub fn get_float(key: &str) -> Option<f32> {
    get(key).and_then(|v| v.trim().parse::<f32>().ok())
}

/// 整数字段：解析失败 -> None。
pub fn get_int(key: &str) -> Option<i64> {
    get(key).and_then(|v| v.trim().parse::<i64>().ok())
}

/// reconcile_secs：只接受 0.0..=3.0（0 = 一口气投完），越界/非法/缺失 -> 0.0。
/// 每次替换前重读一次（热更新）。
pub fn reconcile_secs() -> f32 {
    const DEFAULT: f32 = 0.0;
    const MIN: f32 = 0.0;
    const MAX: f32 = 3.0;
    match get_float("reconcile_secs") {
        // NaN 两个比较都为 false -> 退回默认，与 Python 一致
        Some(v) if v >= MIN && v <= MAX => v,
        _ => DEFAULT,
    }
}

/// fast_delete：缺失/非法默认 **开**（快通道是默认行为）。
pub fn fast_delete_enabled() -> bool {
    get_flag("fast_delete", true)
}

/// voice-settings.txt 的修改时间；文件不存在 / 取不到 -> None。
pub fn settings_mtime() -> Option<SystemTime> {
    std::fs::metadata(settings_path())
        .ok()
        .and_then(|m| m.modified().ok())
}

// ---------------------------------------------------------------------------
// 以下为便利函数（契约允许「增加新公共函数」），供 main 精确读取热键字段用。
// ---------------------------------------------------------------------------

/// 按 Python 第 1295 行的正则（行首可选空白 + hotkey + 可选空白 + '=' + 值）读 hotkey 字段。
///
/// 与 get("hotkey") 的前缀匹配不同，这里要求 "hotkey" 之后必须是可选空白 + '='，
/// 因此 **不会** 把 hotkey_recorder_pid=1234 当成热键读走。
/// 文件缺失 / 没有该字段 / 值为空 -> None（调用方回默认）。
pub fn hotkey_raw() -> Option<String> {
    let text = read_text()?;
    for line in text.lines() {
        let s = line.trim_start(); // 正则行首的可选空白
        let Some(rest) = s.strip_prefix("hotkey") else {
            continue;
        };
        let rest = rest.trim_start(); // '=' 前的可选空白
        let Some(rest) = rest.strip_prefix('=') else {
            continue; // 必须是 '='，所以 hotkey_recorder_pid 不匹配
        };
        // 正则里的值至少要有一个字符；行尾空白被吃掉。
        if rest.is_empty() {
            continue;
        }
        return Some(rest.trim().to_string());
    }
    None
}
// ---------------------------------------------------------------------------
// 自检：真实写盘 -> 解析语义（前缀匹配 / 非法值退默认 / 文件缺失不 panic）。
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn write_settings(body: &str) {
        let dir = std::env::temp_dir().join("voice-overlay-rs-cfg-test");
        std::fs::create_dir_all(&dir).unwrap();
        set_rime_dir(dir); // OnceLock：之后的重复调用被忽略
        let mut f = std::fs::File::create(settings_path()).unwrap();
        f.write_all(body.as_bytes()).unwrap();
    }

    #[test]
    fn settings_parse_semantics() {
        let body = [
            "hotkey_recorder_pid=1234",
            "hotkey=ctrl+alt+space",
            "punct_to_space=on",
            "reconcile_secs=1.5",
            "fast_delete=0",
            "asr_threads=8",
            "asr_input_device=3|麦克风",
            "这一行没有等号，是坏行",
        ]
        .join("\n");
        write_settings(&body);
        // 前缀匹配：get("hotkey") 会命中第一行的 hotkey_recorder_pid（Python 的
        // _voice_setting 就是 startswith 语义，所以 read_hotkey 必须走 hotkey_raw）
        assert_eq!(get("hotkey").as_deref(), Some("1234"));
        assert_eq!(hotkey_raw().as_deref(), Some("ctrl+alt+space"));
        assert_eq!(get("hotkey_recorder_pid").as_deref(), Some("1234"));
        assert!(get_flag("punct_to_space", false));
        assert!(!get_flag("fast_delete", true));
        assert_eq!(reconcile_secs(), 1.5);
        assert_eq!(get_int("asr_threads"), Some(8));
        assert_eq!(get_float("reconcile_secs"), Some(1.5));
        assert_eq!(get("asr_input_device").as_deref(), Some("3|麦克风"));
        assert_eq!(
            read_raw().get("hotkey").map(|s| s.as_str()),
            Some("ctrl+alt+space")
        );
        assert!(settings_mtime().is_some());
        assert_eq!(get("nope"), None);

        // 越界 / 非法 / 负数 -> 0.0
        for bad in ["reconcile_secs=9.0", "reconcile_secs=abc", "reconcile_secs=-1"] {
            write_settings(bad);
            assert_eq!(reconcile_secs(), 0.0, "{}", bad);
        }
        // 字段缺失 -> 默认值
        write_settings("other=1");
        assert_eq!(reconcile_secs(), 0.0);
        assert!(fast_delete_enabled());
        assert_eq!(hotkey_raw(), None);
        assert_eq!(read_raw().len(), 1);

        // 文件缺失 -> 全部默认，绝不 panic
        std::fs::remove_file(settings_path()).unwrap();
        assert!(read_raw().is_empty());
        assert_eq!(get("hotkey"), None);
        assert_eq!(reconcile_secs(), 0.0);
        assert!(fast_delete_enabled());
        assert_eq!(hotkey_raw(), None);
        assert_eq!(settings_mtime(), None);
    }
}