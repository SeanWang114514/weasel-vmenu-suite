#![allow(dead_code)]
// voice.rs —— 语音输入页（C# PagesSetVoiceMi.cs 的 Rust 重写）
//
// 8 张卡片纵向排布（可滚动），卡片坐标取自 C# LayoutVoice()。
// 框架不向页面转发键盘消息：文本输入用自建 WS_CHILD EDIT 子控件；
// 录制 / 网络 / 进程探测丢到后台线程，完成后 PostMessage(WM_COMMAND) 回主线程。
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW, HFONT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, TerminateProcess, PROCESS_TERMINATE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowTextLengthW, GetWindowTextW, PostMessageW, SendMessageW,
    SetWindowPos, SetWindowTextW, ShowWindow, SW_HIDE, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND,
};

use crate::gdi::{rect as mrect, Draw};
use crate::pages::data::{self, Paths, Voice};
use crate::pages::ui::{self, Btn, BTN_PLAIN, BTN_PRIMARY};
use crate::pages::{Ctx, Page};
use crate::theme::*;
use crate::Fonts;

// ===================== 常量 =====================

const ID_EDIT_BASE: u16 = 0x7C21;
const ID_EDIT_KEY: u16 = 0x7C22;
const ID_EDIT_MODEL: u16 = 0x7C23;
const ID_EDIT_PACE: u16 = 0x7C24;
const ID_NOTIFY: u16 = 0x7C40;
const NC_HOT: u16 = 1;
const NC_FETCH: u16 = 2;
const NC_OV: u16 = 3;
const NC_MIC: u16 = 9;

const EN_CHANGE: u16 = 0x0300;
const EN_KILLFOCUS: u16 = 0x0200;

const WM_SETFONT: u32 = 0x0030;
const EM_SETCUEBANNER: u32 = 0x1501;
const EM_SETPASSWORDCHAR: u32 = 0x00CC;

const BID_PACE_RESET: i32 = 501;
const BID_FETCH: i32 = 502;
const BID_MIC_REFRESH: i32 = 503;
const BID_OV_RESTART: i32 = 504;
const BID_OV_REFRESH: i32 = 505;
const BID_HOTKEY: i32 = 506;
const BID_HOT_RESET: i32 = 507;

const DEF_BASE_URL: &str = "https://api.xiaomimimo.com/v1";
const HOT_DEFAULT: &str = "ctrl+win";
/// 内容总高（逻辑像素）：最后一张卡片底边 1596+196，再留 16
const CONTENT_H: i32 = 1808;

// ===================== 小工具 =====================

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn wstr(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn fmt1(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r as i64)
    } else {
        format!("{:.1}", r)
    }
}

fn fmt_sec(v: f64) -> String {
    format!("{:.1}", v)
}

/// 与 C# ParsePace 一致：只认小数点，逗号不当千分位（"1,5" 解析失败）
fn parse_pace(s: &str) -> f64 {
    let t = s.trim().replace('秒', "");
    let t = t.trim();
    if t.is_empty() {
        return -1.0;
    }
    let (neg, body) = if let Some(r) = t.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = t.strip_prefix('+') {
        (false, r)
    } else {
        (false, t)
    };
    if body.is_empty() || body == "." {
        return -1.0;
    }
    let mut dot = false;
    for c in body.chars() {
        if c == '.' {
            if dot {
                return -1.0;
            }
            dot = true;
        } else if !c.is_ascii_digit() {
            return -1.0;
        }
    }
    match body.parse::<f64>() {
        Ok(v) => {
            if neg {
                -v
            } else {
                v
            }
        }
        Err(_) => -1.0,
    }
}

fn pace_tick(v: f64) -> i32 {
    let t = (v * 10.0).round() as i32;
    let lo = (data::RECONCILE_MIN * 10.0).round() as i32;
    let hi = (data::RECONCILE_MAX * 10.0).round() as i32;
    t.clamp(lo, hi)
}

// ===================== 快捷键（HotkeyKit.cs 的移植）=====================

const MOD_ORDER: [&str; 4] = ["ctrl", "alt", "shift", "win"];
const MOD_VKS: [[i32; 2]; 4] = [[0xA2, 0xA3], [0xA4, 0xA5], [0xA0, 0xA1], [0x5B, 0x5C]];

const LETTERS: [&str; 26] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z",
];
const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const FKEYS: [&str; 24] = [
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13", "f14", "f15",
    "f16", "f17", "f18", "f19", "f20", "f21", "f22", "f23", "f24",
];

fn vk_token(vk: i32) -> Option<&'static str> {
    let t = match vk {
        0x08 => "backspace",
        0x09 => "tab",
        0x0D => "enter",
        0x1B => "esc",
        0x20 => "space",
        0x21 => "pageup",
        0x22 => "pagedown",
        0x23 => "end",
        0x24 => "home",
        0x25 => "left",
        0x26 => "up",
        0x27 => "right",
        0x28 => "down",
        0x2C => "printscreen",
        0x2D => "insert",
        0x2E => "delete",
        0x30..=0x39 => DIGITS[(vk - 0x30) as usize],
        0x41..=0x5A => LETTERS[(vk - 0x41) as usize],
        0x70..=0x87 => FKEYS[(vk - 0x70) as usize],
        0xBA => "semicolon",
        0xBB => "equals",
        0xBC => "comma",
        0xBD => "minus",
        0xBE => "period",
        0xBF => "slash",
        0xC0 => "backquote",
        0xDB => "lbracket",
        0xDC => "backslash",
        0xDD => "rbracket",
        0xDE => "quote",
        _ => return None,
    };
    Some(t)
}

fn token_vk(t: &str) -> Option<i32> {
    for i in 0..4 {
        if MOD_ORDER[i] == t {
            return Some(MOD_VKS[i][0]);
        }
    }
    for vk in 8..256i32 {
        if vk_token(vk) == Some(t) {
            return Some(vk);
        }
    }
    None
}

fn key_down(vk: i32) -> bool {
    unsafe { ((GetAsyncKeyState(vk) as u16) & 0x8000) != 0 }
}

fn down_vks() -> Vec<i32> {
    let mut got = Vec::new();
    for vk in 8..256i32 {
        if vk == 0x10 || vk == 0x11 || vk == 0x12 || vk == 0xE7 {
            continue;
        }
        if key_down(vk) {
            got.push(vk);
        }
    }
    got
}

fn is_mod_vk(vk: i32) -> bool {
    MOD_VKS.iter().any(|m| m[0] == vk || m[1] == vk)
}

fn to_tokens(vks: &[i32]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in 0..4 {
        if vks.iter().any(|&v| v == MOD_VKS[i][0] || v == MOD_VKS[i][1]) {
            out.push(MOD_ORDER[i].to_string());
        }
    }
    let mut rest: Vec<i32> = vks.iter().copied().filter(|&v| !is_mod_vk(v)).collect();
    rest.sort();
    for vk in rest {
        match vk_token(vk) {
            Some(t) => out.push(t.to_string()),
            None => out.push(format!("vk:0x{:02X}", vk)),
        }
    }
    out
}

fn hk_test(tokens: &[String]) -> Option<String> {
    if tokens.is_empty() {
        return Some("快捷键是空的".into());
    }
    if tokens.len() > 4 {
        return Some("最多 4 个键".into());
    }
    let mut uniq = tokens.to_vec();
    uniq.sort();
    uniq.dedup();
    if uniq.len() != tokens.len() {
        return Some("按键重复".into());
    }
    for t in tokens {
        if token_vk(t).is_none() {
            return Some(format!("不认识这个按键：{}", t));
        }
    }
    let safe = tokens.iter().any(|t| t == "ctrl" || t == "alt" || t == "win");
    if !safe {
        return Some("至少要包含 Ctrl / Alt / Win 之一（只有 Shift 会和正常打字冲突）".into());
    }
    if tokens.len() == 1 && tokens[0] == "win" {
        return Some("单独按 Win 会弹出开始菜单，换一个组合".into());
    }
    None
}

fn hk_display_one(t: &str) -> String {
    match t {
        "ctrl" => "Ctrl".to_string(),
        "alt" => "Alt".to_string(),
        "shift" => "Shift".to_string(),
        "win" => "Win".to_string(),
        "space" => "空格".to_string(),
        "enter" => "回车".to_string(),
        "esc" => "Esc".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "退格".to_string(),
        "delete" => "Del".to_string(),
        "insert" => "Ins".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PgUp".to_string(),
        "pagedown" => "PgDn".to_string(),
        "left" => "←".to_string(),
        "up" => "↑".to_string(),
        "right" => "→".to_string(),
        "down" => "↓".to_string(),
        "printscreen" => "PrtSc".to_string(),
        "semicolon" => ";".to_string(),
        "equals" => "=".to_string(),
        "comma" => ",".to_string(),
        "minus" => "-".to_string(),
        "period" => ".".to_string(),
        "slash" => "/".to_string(),
        "backquote" => "\u{60}".to_string(),
        "lbracket" => "[".to_string(),
        "backslash" => "\\".to_string(),
        "rbracket" => "]".to_string(),
        "quote" => "'".to_string(),
        _ => {
            if t.len() == 1 {
                return t.to_uppercase();
            }
            let b = t.as_bytes();
            if b.len() >= 2 && b[0] == b'f' && b[1..].iter().all(|c| c.is_ascii_digit()) {
                return t.to_uppercase();
            }
            t.to_string()
        }
    }
}

fn hk_display(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|t| hk_display_one(t))
        .collect::<Vec<_>>()
        .join(" + ")
}

fn hk_risk(tokens: &[String]) -> Option<String> {
    let has_mod = tokens.iter().any(|t| t == "ctrl" || t == "alt");
    if !has_mod {
        return None;
    }
    let keys: Vec<String> = tokens
        .iter()
        .filter(|t| !MOD_ORDER.contains(&t.as_str()))
        .cloned()
        .collect();
    if tokens.iter().any(|t| t == "ctrl") && keys.iter().any(|k| k == "space") {
        return Some("Ctrl+空格 会和小狼毫的中英切换冲突，建议换一个组合".into());
    }
    for k in &keys {
        let b = k.as_bytes();
        if b.len() == 1 && ((b[0] as char).is_ascii_lowercase() || (b[0] as char).is_ascii_digit()) {
            return Some("按住期间目标软件也会收到这些按键，可能触发它自己的快捷键（复制/粘贴等）；更稳妥可选 F1~F12".into());
        }
    }
    None
}

fn hk_split(cfg: &str) -> Vec<String> {
    cfg.split('+')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect()
}

fn hk_from_config(cfg: &str) -> Vec<String> {
    let t = hk_split(cfg);
    if hk_test(&t).is_some() {
        return hk_split(HOT_DEFAULT);
    }
    t
}

// ===================== 共享状态（后台线程 <-> 页面）=====================

#[derive(Default, Clone)]
struct Gpu {
    name: String,
    has: bool,
    cuda: bool,
    usable: bool,
    vram_mb: i32,
}

#[derive(Default)]
struct Shared {
    hot_phase: u8,
    hot_got: Vec<i32>,
    hot_end: Option<Instant>,
    hot_res: Option<(u8, Vec<i32>)>,
    fetch: Option<Result<Vec<String>, String>>,
    ov_pids: Option<Vec<u32>>,
    ov_msg: Option<String>,
}

fn sh() -> &'static Mutex<Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Shared::default()))
}

fn post_notify(hwnd: HWND, code: u16) {
    let id = ID_NOTIFY as usize;
    unsafe {
        let _ = PostMessageW(
            Some(hwnd),
            WM_COMMAND,
            WPARAM(((code as usize) << 16) | id),
            LPARAM(0),
        );
    }
}

fn hwnd_from_usize(v: usize) -> HWND {
    HWND(v as *mut core::ffi::c_void)
}

// ---- 录制线程 ------------------------------------------------------------

fn spawn_hot_thread(hwnd: HWND) {
    let h = hwnd.0 as usize;
    std::thread::spawn(move || {
        let win = hwnd_from_usize(h);
        loop {
            let now = Instant::now();
            let down = down_vks();
            let mut notify = false;
            {
                let mut st = match sh().lock() {
                    Ok(v) => v,
                    Err(_) => return,
                };
                if st.hot_phase == 0 || st.hot_phase >= 3 {
                    return;
                }
                if st.hot_end.map_or(false, |d| now > d) {
                    st.hot_phase = 3;
                    st.hot_res = Some((3, st.hot_got.clone()));
                    notify = true;
                } else if down.iter().any(|&v| v == 0x1B) {
                    st.hot_phase = 3;
                    st.hot_res = Some((2, st.hot_got.clone()));
                    notify = true;
                } else if st.hot_phase == 1 {
                    if !down.is_empty() {
                        st.hot_got = down.clone();
                        st.hot_phase = 2;
                        notify = true;
                    }
                } else {
                    for v in &down {
                        if !st.hot_got.contains(v) {
                            st.hot_got.push(*v);
                            notify = true;
                        }
                    }
                    if st.hot_got.len() > 4 {
                        st.hot_got.truncate(4);
                    }
                    if down.is_empty() {
                        st.hot_phase = 3;
                        st.hot_res = Some((1, st.hot_got.clone()));
                        notify = true;
                    }
                }
            }
            if notify {
                post_notify(win, NC_HOT);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

// ---- GPU 探测（C# ProbeGpu 的三重检查）----------------------------------

fn probe_display() -> Gpu {
    let mut g = Gpu::default();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(None, i, &mut dd, 0).0 == 0 {
                break;
            }
            let s = wstr(&dd.DeviceString);
            if s.to_lowercase().contains("nvidia") {
                g.has = true;
                g.name = s;
                break;
            }
            i += 1;
            if i > 16 {
                break;
            }
        }
    }
    if g.has {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        g.cuda = Path::new(&windir).join("System32").join("nvcuda.dll").is_file();
        g.vram_mb = probe_vram();
    }
    g
}

fn probe_gpu_in(rime: &Path) -> Gpu {
    let mut g = probe_display();
    if g.has {
        let mut all = g.cuda;
        for n in [
            "ggml-cuda.dll",
            "cublas64_13.dll",
            "cublasLt64_13.dll",
            "cudart64_13.dll",
        ] {
            if !all {
                break;
            }
            if !rime.join("llama.cpp").join(n).is_file() {
                all = false;
            }
        }
        g.cuda = all;
        g.usable = all;
    }
    g
}

/// nvidia-smi 读显存：异步等 2 秒，超时 Kill（C# 注释里踩过的冻结坑）
fn probe_vram() -> i32 {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("nvidia-smi");
    cmd.args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let start = Instant::now();
    let mut done = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                done = true;
                break;
            }
            Ok(None) => {}
            Err(_) => break,
        }
        if start.elapsed() > Duration::from_millis(2000) {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    if !done {
        let _ = child.wait();
        return 0;
    }
    let out = {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut so) = child.stdout.take() {
            let _ = so.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).to_string()
    };
    out.lines()
        .next()
        .unwrap_or("")
        .trim()
        .parse::<i32>()
        .unwrap_or(0)
        .max(0)
}

// ---- 模型列表（curl.exe）----------------------------------------------

fn parse_model_ids(txt: &str) -> Vec<String> {
    let b: Vec<char> = txt.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i + 3 < b.len() {
        if b[i] == '"' && b[i + 1] == 'i' && b[i + 2] == 'd' && b[i + 3] == '"' {
            let mut j = i + 4;
            while j < b.len() && b[j].is_whitespace() {
                j += 1;
            }
            if j < b.len() && b[j] == ':' {
                j += 1;
                while j < b.len() && b[j].is_whitespace() {
                    j += 1;
                }
                if j < b.len() && b[j] == '"' {
                    j += 1;
                    let mut s = String::new();
                    while j < b.len() && b[j] != '"' {
                        if b[j] == '\\' && j + 1 < b.len() {
                            s.push(b[j + 1]);
                            j += 2;
                            continue;
                        }
                        s.push(b[j]);
                        j += 1;
                    }
                    if !s.is_empty() && !out.contains(&s) {
                        out.push(s);
                    }
                    i = j;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

fn squeeze(s: &str) -> String {
    let mut out = String::new();
    let mut sp = false;
    for c in s.chars() {
        if c.is_whitespace() {
            sp = true;
            continue;
        }
        if sp && !out.is_empty() {
            out.push(' ');
        }
        sp = false;
        out.push(c);
    }
    let mut o = out.trim().to_string();
    if o.chars().count() > 160 {
        o = o.chars().take(160).collect::<String>() + "…";
    }
    o
}

fn fetch_models(base: &str, key: &str) -> Result<Vec<String>, String> {
    use std::process::{Command, Stdio};
    let url = format!("{}/models", base.trim_end_matches('/'));
    let mut cmd = Command::new("curl.exe");
    cmd.args(["-sS", "--max-time", "15", "-A", "VMenuSettings/1.0", "-w", "\n%{http_code}"]);
    if !key.trim().is_empty() {
        cmd.arg("-H");
        cmd.arg(format!("Authorization: Bearer {}", key.trim()));
    }
    cmd.arg(&url);
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = match cmd.output() {
        Ok(o) => o,
        Err(e) => return Err(format!("没找到 curl.exe，无法联网获取（{}）", e)),
    };
    let raw = String::from_utf8_lossy(&out.stdout).to_string();
    let err_txt = String::from_utf8_lossy(&out.stderr).to_string();
    let exit = out.status.code().unwrap_or(-1);
    let (body, code) = match raw.rfind('\n') {
        Some(p) => (&raw[..p], raw[p + 1..].trim().to_string()),
        None => ("", raw.trim().to_string()),
    };
    let code_num: i32 = code.parse().unwrap_or(0);
    if exit == 28 {
        return Err("连接超时".into());
    }
    if exit == 6 {
        return Err("域名解析失败，检查地址拼写/网络".into());
    }
    if exit == 7 {
        return Err("连不上服务器，检查地址/端口/网络".into());
    }
    if code_num == 401 || code_num == 403 {
        return Err(format!(
            "密钥无效或没有权限（HTTP {}）｜{}",
            code_num,
            squeeze(body)
        ));
    }
    if code_num == 404 {
        return Err("地址不对（HTTP 404）：接口基址应该到 /v1 为止".into());
    }
    if exit != 0 && code_num == 0 {
        let e = squeeze(&err_txt);
        return Err(if e.is_empty() {
            format!("curl 退出码 {}，没拿到响应", exit)
        } else {
            e
        });
    }
    if code_num != 0 && !(200..300).contains(&code_num) {
        let detail = squeeze(body);
        return Err(format!(
            "HTTP {}{}",
            code_num,
            if detail.is_empty() {
                String::new()
            } else {
                format!("｜{}", detail)
            }
        ));
    }
    let ids = parse_model_ids(body);
    if ids.is_empty() {
        let detail = squeeze(body);
        return Err(format!(
            "返回里没有模型 id{}",
            if detail.is_empty() {
                String::new()
            } else {
                format!("｜{}", detail)
            }
        ));
    }
    Ok(ids)
}

// ---- PowerShell 辅助（进程查询 / 重启悬浮球）---------------------------

fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i + 2 < bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | bytes[i + 2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(T[(n >> 6) as usize & 63] as char);
        out.push(T[n as usize & 63] as char);
        i += 3;
    }
    if bytes.len() > i {
        let lo = if i + 1 < bytes.len() {
            (bytes[i + 1] as u32) << 8
        } else {
            0
        };
        let n = ((bytes[i] as u32) << 16) | lo;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if i + 1 < bytes.len() {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push('=');
    }
    out
}

fn run_ps(script: &str) -> Option<String> {
    use std::process::{Command, Stdio};
    let mut u: Vec<u8> = Vec::new();
    for w in script.encode_utf16() {
        u.extend_from_slice(&w.to_le_bytes());
    }
    let enc = b64(&u);
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &enc]);
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

const PS_QUERY: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$all = Get-CimInstance Win32_Process -Filter "Name='VoiceOverlay.exe' or Name='pythonw.exe'" -ErrorAction SilentlyContinue
foreach ($p in $all) {
  if ($p.Name -eq 'VoiceOverlay.exe' -or ($p.CommandLine -ne $null -and $p.CommandLine -like '*voice-overlay.py*')) {
    "" + $p.ProcessId + '|' + $p.ParentProcessId
  }
}
"#;

fn query_overlay() -> Vec<(u32, u32)> {
    let mut v = Vec::new();
    if let Some(out) = run_ps(PS_QUERY) {
        for line in out.lines() {
            let l = line.trim();
            if l.is_empty() || !l.contains('|') {
                continue;
            }
            let mut it = l.split('|');
            let p = it.next().unwrap_or("").trim().parse::<u32>().unwrap_or(0);
            let pp = it.next().unwrap_or("").trim().parse::<u32>().unwrap_or(0);
            if p > 0 {
                v.push((p, pp));
            }
        }
    }
    v
}

fn root_pids(all: &[(u32, u32)]) -> Vec<u32> {
    let set: Vec<u32> = all.iter().map(|p| p.0).collect();
    let mut roots: Vec<u32> = all.iter().filter(|p| !set.contains(&p.1)).map(|p| p.0).collect();
    if roots.is_empty() {
        roots = set;
    }
    roots
}

fn kill_pid(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = windows::Win32::Foundation::CloseHandle(h);
        }
    }
}

/// 找悬浮球程序：先看 rime 用户目录，再找本程序所在目录（及上一级）。
/// 常驻实例是 `VMenuSettings.exe --rime %APPDATA%\Rime` 启动的，程序本体却在
/// 安装目录（如 D:\rime-sandbox），只查 rime 目录必然找不到。
fn find_overlay(rime: &Path) -> Option<(PathBuf, bool)> {
    let mut dirs: Vec<PathBuf> = vec![rime.to_path_buf()];
    if let Ok(me) = std::env::current_exe() {
        if let Some(p) = me.parent() {
            dirs.push(p.to_path_buf());
            if let Some(up) = p.parent() {
                dirs.push(up.to_path_buf());
            }
        }
    }
    for d in dirs {
        let exe = d.join("VoiceOverlay.exe");
        if exe.is_file() {
            return Some((exe, true));
        }
        let py = d.join("voice-overlay.py");
        if py.is_file() {
            return Some((py, false));
        }
    }
    None
}
fn spawn_overlay(rime: &Path) -> Result<(), String> {
    use std::process::Command;
    let (prog, is_exe) = find_overlay(rime)
        .ok_or_else(|| "没找到悬浮球程序（VoiceOverlay.exe / voice-overlay.py）".to_string())?;
    let dir = prog.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| rime.to_path_buf());
    let quiet = |c: &mut Command| {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let _ = c;
    };
    let mut c = if is_exe {
        Command::new(&prog)
    } else {
        let mut c = Command::new("pythonw.exe");
        c.arg(&prog);
        c
    };
    c.current_dir(&dir);
    quiet(&mut c);
    c.spawn()
        .map_err(|e| format!("拉起 {} 失败：{}", prog.display(), e))?;
    Ok(())
}

/// 供 CLI 使用：--restart-overlay 的重启流程。返回进程退出码（0=成功）。
/// 严格对齐 C# OverlayProcess.Restart：先杀旧实例(最多 6s) → 启动 → 等日志出现
/// "overlay started" 且有进程存活(最多 20s)。失败打印原因到 stderr 并返回 1。
pub fn cli_restart_overlay(rime: &Path) -> i32 {
    match restart_overlay(rime) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("重启悬浮球：{}", e);
            1
        }
    }
}

/// console=False 的 GUI 进程没有控制台，eprintln 无处可去；失败时补一份日志，
/// 与 语音输入-悬浮球.bat 里提示的 voice-overlay-launch.log 对齐。
fn log_launch(rime: &Path, msg: &str) {
    use std::io::Write;
    let p = rime.join("voice-overlay-launch.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let now = unsafe {
            let st = windows::Win32::System::SystemInformation::GetLocalTime();
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
            )
        };
        let _ = writeln!(f, "[{}] {}", now, msg);
    }
}

fn restart_overlay(rime: &Path) -> Result<(), String> {
    // 1) 杀掉所有旧悬浮球进程，最多等 6 秒
    let start = Instant::now();
    loop {
        let all = query_overlay();
        if all.is_empty() {
            break;
        }
        for p in &all {
            kill_pid(p.0);
        }
        if start.elapsed() > Duration::from_secs(6) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if !query_overlay().is_empty() {
        let m = "旧悬浮球未退出，请关闭后再试。".to_string();
        log_launch(rime, &m);
        return Err(m);
    }

    // 2) 记录日志偏移，用于判定本次是否真的起了新实例。
    //    日志写在悬浮球程序自己的目录（它以后台进程的 cwd 运行），不是 rime 用户目录；
    //    程序在沙箱目录而 rime 在 %APPDATA% 时，查 rime 目录永远等不到 "overlay started"。
    let odir = find_overlay(rime)
        .and_then(|(p, _)| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| rime.to_path_buf());
    let log = odir.join("voice-overlay.log");
    let offset = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);

    // 3) 启动
    let mut child = spawn_overlay_child(rime)?;

    // 4) 最多等 20 秒确认就绪
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            let m = "悬浮球启动后退出，请检查 voice-overlay.log。".to_string();
            log_launch(rime, &m);
            return Err(m);
        }
        if has_new_startup(&log, offset) && !query_overlay().is_empty() {
            log_launch(rime, "overlay restarted ok");
            return Ok(());
        }
        if Instant::now() >= deadline {
            let m = "20 秒内未确认悬浮球就绪，请检查 voice-overlay.log。".to_string();
            log_launch(rime, &m);
            return Err(m);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// 只负责「启动」，返回子进程句柄以便判定 HasExited（C# Process.Start 的等价物）。
fn spawn_overlay_child(rime: &Path) -> Result<std::process::Child, String> {
    use std::process::Command;
    let (prog, is_exe) = find_overlay(rime).ok_or_else(|| {
        format!(
            "在 {} 中找不到 VoiceOverlay.exe / voice-overlay.py。",
            rime.display()
        )
    })?;
    let dir = prog.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| rime.to_path_buf());
    let quiet = |c: &mut Command| {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let _ = c;
    };
    if is_exe {
        let mut c = Command::new(&prog);
        c.current_dir(&dir);
        quiet(&mut c);
        return c
            .spawn()
            .map_err(|e| format!("拉起 {} 失败：{}", prog.display(), e));
    }
    // 在 PATH 里找 pythonw.exe（对齐 C#：逐个目录找，避免 python.exe 弹控制台）
    let pythonw = std::env::var("PATH")
        .unwrap_or_default()
        .split(';')
        .map(|d| d.trim().trim_matches('"'))
        .filter(|d| !d.is_empty())
        .map(|d| Path::new(d).join("pythonw.exe"))
        .find(|p| p.is_file());
    let pw = pythonw.ok_or_else(|| "没找到 VoiceOverlay.exe，也没装 pythonw.exe。".to_string())?;
    let mut c = Command::new(&pw);
    c.arg(&prog);
    c.current_dir(&dir);
    quiet(&mut c);
    c.spawn()
        .map_err(|e| format!("拉起 pythonw.exe 失败：{}", e))
}

/// 判断日志在 offset 之后是否出现了 "overlay started"（对齐 C# HasNewStartup）。
fn has_new_startup(path: &Path, offset: u64) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let seek_to = if len < offset { 0 } else { offset };
    if f.seek(SeekFrom::Start(seek_to)).is_err() {
        return false;
    }
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() {
        return false;
    }
    String::from_utf8_lossy(&buf).contains("overlay started")
}

fn spawn_overlay_thread(hwnd: HWND, rime: PathBuf) {
    let h = hwnd.0 as usize;
    std::thread::spawn(move || {
        let win = hwnd_from_usize(h);
        let start = Instant::now();
        loop {
            let all = query_overlay();
            if all.is_empty() {
                break;
            }
            for p in &all {
                kill_pid(p.0);
            }
            if start.elapsed() > Duration::from_secs(6) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let msg = match spawn_overlay(&rime) {
            Ok(()) => {
                let mut ok = false;
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(500));
                    if !query_overlay().is_empty() {
                        ok = true;
                        break;
                    }
                }
                if ok {
                    "悬浮球已重启（识别设备 / 线程数的新设置已生效）".to_string()
                } else {
                    "已拉起悬浮球，但 20 秒内没检测到进程".to_string()
                }
            }
            Err(e) => format!("重启悬浮球：{}", e),
        };
        let pids: Vec<u32> = root_pids(&query_overlay());
        if let Ok(mut st) = sh().lock() {
            st.ov_msg = Some(msg);
            st.ov_pids = Some(pids);
        }
        post_notify(win, NC_OV);
    });
}

fn spawn_query_overlay(hwnd: HWND) {
    let h = hwnd.0 as usize;
    std::thread::spawn(move || {
        let win = hwnd_from_usize(h);
        let pids = root_pids(&query_overlay());
        if let Ok(mut st) = sh().lock() {
            st.ov_pids = Some(pids);
        }
        post_notify(win, NC_OV);
    });
}

// ===================== 几何 =====================

#[derive(Default)]
struct Geo {
    punct: RECT,
    dev: RECT,
    cpu: RECT,
    pace: RECT,
    asr: RECT,
    mic: RECT,
    ovc: RECT,
    hot: RECT,
    chk_punct: RECT,
    lbl_punct_state: RECT,
    lbl_punct_hint: RECT,
    cmb_dev: RECT,
    lbl_dev_cur: RECT,
    lbl_dev_state: RECT,
    lbl_dev_hint: RECT,
    trk_cpu: RECT,
    lbl_cpu_cur: RECT,
    lbl_cpu_hint: RECT,
    trk_pace: RECT,
    tb_pace: RECT,
    lbl_pace_range: RECT,
    lbl_pace_cur: RECT,
    chk_fast: RECT,
    lbl_pace_hint: RECT,
    lbl_asr_way: RECT,
    cmb_backend: RECT,
    lbl_asr_state: RECT,
    lbl_asr_url: RECT,
    cmb_preset: RECT,
    tb_base: RECT,
    lbl_asr_key: RECT,
    tb_key: RECT,
    chk_show_key: RECT,
    lbl_asr_model: RECT,
    tb_model: RECT,
    lbl_asr_hint: RECT,
    cmb_mic: RECT,
    lbl_mic_cur: RECT,
    lbl_mic_hint: RECT,
    lbl_ov_state: RECT,
    lbl_ov_hint: RECT,
    lbl_hot_cur: RECT,
    lbl_hot_state: RECT,
    lbl_hot_hint: RECT,
    content_h: i32,
}

const DEV_ITEMS: [&str; 3] = ["自动（推荐）", "仅 CPU", "强制 GPU"];
const BACKEND_ITEMS: [&str; 2] = ["本地模型（Qwen3-ASR，离线）", "云端 ASR（OpenAI 协议）"];
const PRESET_ITEMS: [&str; 2] = ["小米 MiMo", "自定义 OpenAI"];

const HINT_PUNCT: &str = "勾选后：识别出的「今天天气真好，我们去散步吧。」→「今天天气真好 我们去散步吧」。\n数字里的小数点 / 千分位（3.14、1,000）不会被拆开。\n改动即时保存，下一次语音识别即生效（流式增量与最终结果同步生效），无需重启悬浮球。";
const HINT_PACE: &str = "识别出结果后，悬浮球要先删掉流式预览、再补上正文。\n默认 0.0 = 立刻替换：一口气删完再补，最快，而且一个字都不会少删。\n调大只是把这段节奏铺开（不随句子长短变，总时长就是这个秒数）。\n改动即时保存，下一次语音识别即生效，不用重启悬浮球。";
const HINT_ASR: &str = "本地：离线跑 Qwen3-ASR，免费、不联网，占 CPU/显存。\n云端：走 OpenAI 协议；小米 MiMo 用 {接口地址}/chat/completions，其它服务用 /audio/transcriptions（自动判断）。\n「获取模型列表」会读 {接口地址}/models，并把第一个模型设为默认。\n改完即时保存；云端参数下一次按住说话就生效，切回本地也不用手动改回来。";
const HINT_MIC: &str = "默认跟随 Windows 的默认设备。插了 USB 麦、开了蓝牙耳机后如果没声音，在这里选。\n改完即时保存，下一次按住说话就换设备，不用重启悬浮球。\n选中的设备按名字记住：换 USB 口导致编号变化也还能找到它。";
const HINT_OV: &str = "重启 = 关掉当前悬浮球再重新拉起（约 1~3 秒）。\n改过「识别设备 / 线程数」后必须重启才生效。\n标点转空格、快捷键热生效；没反应也可点这里恢复。";
const HINT_HOT: &str = "点「点击录制」后，直接在键盘上按下想要的组合（例如 Ctrl + Alt + 空格），松开即录入；按 Esc 或再点一次按钮取消。\n必须包含 Ctrl / Alt / Win 之一。按住期间目标软件也会收到这些按键，别选复制/粘贴这类会真执行的组合。\n改完立即保存并生效（悬浮球每 0.4 秒看一次配置，无需重启）；录制期间悬浮球会自动暂停检测。";

// ===================== 页面 =====================

pub struct VoicePage {
    hwnd: HWND,
    dpi: i32,
    rime: PathBuf,
    fonts: Option<Fonts>,
    v: Voice,
    vp: RECT,
    scroll: i32,
    visible: bool,
    loading: bool,
    g: Geo,
    ed_base: HWND,
    ed_key: HWND,
    ed_model: HWND,
    ed_pace: HWND,
    b_pace_reset: Btn,
    b_fetch: Btn,
    b_mic_refresh: Btn,
    b_ov_restart: Btn,
    b_ov_refresh: Btn,
    b_hotkey: Btn,
    b_hot_reset: Btn,
    hover: i32,
    down: i32,
    drag: u8,
    open: u8,
    items: Vec<String>,
    items_idx: Vec<i32>,
    show_key: bool,
    rec: bool,
    hot_btn_text: String,
    hot_msg: String,
    hot_col: Rgb,
    fetching: bool,
    ov_busy: bool,
    models: Vec<String>,
    asr_n: usize,
    asr_err: String,
    mic: Vec<(i32, String)>,
    gpu: Gpu,
    ov_pids: Vec<u32>,
}

impl VoicePage {
    pub fn new(rime: &Path) -> Self {
        Self {
            hwnd: HWND::default(),
            dpi: 96,
            rime: rime.to_path_buf(),
            fonts: None,
            v: Voice::default(),
            vp: RECT::default(),
            scroll: 0,
            visible: false,
            loading: false,
            g: Geo::default(),
            ed_base: HWND::default(),
            ed_key: HWND::default(),
            ed_model: HWND::default(),
            ed_pace: HWND::default(),
            b_pace_reset: Btn::new("↺ 恢复默认", BTN_PLAIN, 0, 0, 130, 30, BID_PACE_RESET as u32),
            b_fetch: Btn::new("↻ 获取模型列表", BTN_PLAIN, 0, 0, 150, 30, BID_FETCH as u32),
            b_mic_refresh: Btn::new("↻ 刷新设备", BTN_PLAIN, 0, 0, 120, 30, BID_MIC_REFRESH as u32),
            b_ov_restart: Btn::new("↻ 重启悬浮球", BTN_PRIMARY, 0, 0, 210, 38, BID_OV_RESTART as u32),
            b_ov_refresh: Btn::new("刷新状态", BTN_PLAIN, 0, 0, 110, 38, BID_OV_REFRESH as u32),
            b_hotkey: Btn::new("点击录制", BTN_PRIMARY, 0, 0, 330, 40, BID_HOTKEY as u32),
            b_hot_reset: Btn::new("↺ 恢复默认", BTN_PLAIN, 0, 0, 140, 34, BID_HOT_RESET as u32),
            hover: 0,
            down: 0,
            drag: 0,
            open: 0,
            items: Vec::new(),
            items_idx: Vec::new(),
            show_key: false,
            rec: false,
            hot_btn_text: String::new(),
            hot_msg: String::new(),
            hot_col: GREEN,
            fetching: false,
            ov_busy: false,
            models: Vec::new(),
            asr_n: 0,
            asr_err: String::new(),
            mic: Vec::new(),
            gpu: Gpu::default(),
            ov_pids: Vec::new(),
        }
    }

    fn sc(&self, v: i32) -> i32 {
        (v * self.dpi + 48) / 96
    }

    fn paths(&self) -> Paths {
        Paths::new(&self.rime)
    }

    fn save(&self) {
        self.v.save(&self.paths());
    }

    fn fonts(&self) -> Fonts {
        match self.fonts {
            Some(f) => f,
            None => Fonts {
                ui: HFONT::default(),
                hint: HFONT::default(),
                card: HFONT::default(),
                page: HFONT::default(),
                tab: HFONT::default(),
                sym: HFONT::default(),
            },
        }
    }

    fn cur_hot_disp(&self) -> String {
        hk_display(&hk_from_config(&self.v.hotkey))
    }

    fn hot_btn(&self) -> String {
        if self.rec {
            self.hot_btn_text.clone()
        } else {
            self.cur_hot_disp()
        }
    }

    fn punct_state(&self) -> (String, Rgb) {
        if self.v.punct_to_space {
            ("当前：标点 → 空格".to_string(), GREEN)
        } else {
            ("当前：保留标点".to_string(), TERT)
        }
    }

    fn dev_cur(&self) -> String {
        let label = if self.gpu.name.is_empty() {
            "未检测到 NVIDIA 显卡".to_string()
        } else {
            self.gpu.name.clone()
        };
        let vram = if self.gpu.vram_mb > 0 {
            format!("，显存 {} GB", fmt1(self.gpu.vram_mb as f64 / 1024.0))
        } else {
            String::new()
        };
        format!("显卡：{}{}", label, vram)
    }

    fn dev_state(&self) -> (String, Rgb) {
        if self.gpu_on() {
            return (
                "当前生效：GPU 加速（识别约快 2.3 倍，CPU 占用约 11%）".to_string(),
                GREEN,
            );
        }
        let why = if !self.gpu.has {
            "未检测到 NVIDIA 显卡"
        } else if !self.gpu.cuda {
            "缺少 CUDA 运行时（当前装的是 CPU 版包）"
        } else {
            "已手动选择 CPU"
        };
        (
            format!("当前生效：CPU（{}）", why),
            if self.v.asr_device == "cpu" { TERT } else { ACCENT },
        )
    }

    fn dev_hint(&self) -> String {
        if self.gpu.has && !self.gpu.cuda {
            format!(
                "检测到 N 卡（{}），但当前是 CPU 版安装包，未附带 CUDA 运行时。\n想用 GPU 加速请改装仓库 Release 里的 GPU 版安装包（约 1.75 GB），装好后这里会自动变成 GPU。\nCPU 版 / GPU 版功能完全一致，只有识别速度和 CPU 占用不同。",
                self.gpu.name
            )
        } else {
            "GPU 加速需要 NVIDIA 显卡 + 驱动 + 安装包自带 CUDA 运行时，三者齐全才生效。\n「自动」：能用 GPU 就用，用不了静默回落 CPU —— 推荐保持默认，不用管。\n实测（RTX 5060 Laptop / 同一段 6.2 秒语音）：GPU 0.19 秒、占用 11%；CPU 0.43 秒、占用 26%。\n改动即时保存，点下方「重启悬浮球」按钮后生效。".to_string()
        }
    }

    fn gpu_on(&self) -> bool {
        self.v.asr_device != "cpu" && self.gpu.usable
    }

    fn cpu_max(&self) -> i32 {
        data::phys_cores().max(1)
    }

    fn cpu_cur(&self) -> (String, Rgb) {
        let n = self.v.asr_threads.max(1).min(self.cpu_max());
        let est = if n <= 2 {
            "约 12%"
        } else if n <= 4 {
            "约 26%"
        } else if n <= 6 {
            "约 36%"
        } else if n <= 8 {
            "约 48%"
        } else {
            "可能打满"
        };
        let speed = if n <= 2 {
            "识别最快"
        } else if n <= 4 {
            "识别很快"
        } else if n <= 6 {
            "识别较快"
        } else {
            "速度提升有限"
        };
        let gpu_on = self.gpu_on();
        let s = format!(
            "当前：{} 线程 —— 整机 CPU {}，{}{}",
            n,
            est,
            speed,
            if gpu_on { "（当前用 GPU，线程数不生效）" } else { "" }
        );
        let c = if gpu_on {
            TERT
        } else if n <= 4 {
            GREEN
        } else if n <= 6 {
            ACCENT
        } else {
            DANGER
        };
        (s, c)
    }

    fn cpu_hint(&self) -> String {
        format!(
            "识别线程数越少，CPU 占用越低，识别会略慢一点。\n模型和识别率完全不变，只改并行度。\n默认 4 线程约 26%；16 线程约 59%，且总耗电更高。\n本机物理核数：{} —— 超过物理核只会空转自旋，越开越慢。\n用 GPU 时这项不生效（GPU 只做前后处理）；改动后点下方「重启悬浮球」生效。",
            data::phys_cores()
        )
    }

    fn pace_cur(&self) -> (String, Rgb) {
        let mut v = self.v.reconcile_secs;
        if v < data::RECONCILE_MIN {
            v = data::RECONCILE_MIN;
        }
        if v > data::RECONCILE_MAX {
            v = data::RECONCILE_MAX;
        }
        let extra = if v <= 0.0 {
            " —— 立刻替换（不铺时长，最快）"
        } else if !self.v.fast_delete {
            " —— 真实键盘注入：每格不低于 24 毫秒，长句子会比这个时长更久"
        } else {
            " —— 这个时长内匀速退完，不随句子长短变化（0 秒 = 立刻替换）"
        };
        let def = if v.abs() < 0.001 { "（默认）" } else { "" };
        (
            format!("当前：{} 秒{}{}", fmt_sec(v), def, extra),
            if self.v.fast_delete { GREEN } else { ACCENT },
        )
    }

    fn asr_state(&self) -> (String, Rgb) {
        if self.v.asr_backend != "cloud" {
            return ("当前：本地 Qwen3-ASR（qwen3-asr，离线）".to_string(), GREEN);
        }
        let m = self.v.asr_model.trim().to_string();
        if !self.asr_err.is_empty() {
            (format!("获取失败：{}", self.asr_err), DANGER)
        } else if m.is_empty() {
            (
                "当前：云端 · 还没选模型，点右边「获取模型列表」".to_string(),
                TERT,
            )
        } else if self.asr_n > 0 && self.models.iter().any(|x| x == &m) {
            (
                format!("当前：云端 · {}（共 {} 个模型）", m, self.asr_n),
                GREEN,
            )
        } else {
            (format!("当前：云端 · {}", m), GREEN)
        }
    }

    fn mic_cur(&self) -> (String, Rgb) {
        let n = if self.mic.is_empty() { 0 } else { self.mic.len() - 1 };
        let cfg = self.v.asr_input_device.trim().to_string();
        if cfg.is_empty() || cfg == "default" {
            let s = if n > 0 {
                format!("当前：跟随系统默认设备（本机检测到 {} 个可用麦克风）", n)
            } else {
                "当前：跟随系统默认设备".to_string()
            };
            return (s, GREEN);
        }
        let name = cfg.split('|').nth(1).unwrap_or("").to_string();
        let found = self.mic.iter().any(|(i, nm)| *i >= 0 && nm == &name);
        if found {
            (format!("当前：{}", name), GREEN)
        } else {
            (
                format!(
                    "当前：{} —— 没找到这个设备（可能已拔掉），会自动用系统默认",
                    name
                ),
                DANGER,
            )
        }
    }

    fn ov_state(&self) -> (String, Rgb) {
        if self.ov_busy {
            return ("正在重启…".to_string(), TERT);
        }
        if !self.ov_pids.is_empty() {
            let joined = self
                .ov_pids
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return (format!("当前：运行中（PID {}）", joined), GREEN);
        }
        (
            "当前：未运行 —— 按住快捷键不会有反应，点右边按钮拉起".to_string(),
            DANGER,
        )
    }

    fn hot_state(&self) -> (String, Rgb) {
        (self.hot_msg.clone(), self.hot_col)
    }

    // ---- 子控件 ----------------------------------------------------------

    fn make_edit(&mut self, password: bool, center: bool) -> HWND {
        let mut style: u32 = 0x4000_0000 | 0x0400_0000 | 0x0080;
        if center {
            style |= 0x0001;
        }
        if password {
            style |= 0x0020;
        }
        let cls = wide("EDIT");
        let name = wide("");
        let inst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
        let h = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(name.as_ptr()),
                WINDOW_STYLE(style),
                0,
                0,
                10,
                10,
                Some(self.hwnd),
                None,
                Some(windows::Win32::Foundation::HINSTANCE(inst.0)),
                None,
            )
        }
        .unwrap_or_default();
        if h == HWND::default() {
            return h;
        }
        let f = self.fonts();
        unsafe {
            let _ = SendMessageW(h, WM_SETFONT, Some(WPARAM(f.ui.0 as usize)), Some(LPARAM(1)));
            let _ = ShowWindow(h, SW_HIDE);
        }
        h
    }

    fn set_cue(h: HWND, text: &str) {
        if h == HWND::default() {
            return;
        }
        let w = wide(text);
        unsafe {
            let _ = SendMessageW(h, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(w.as_ptr() as isize)));
        }
    }

    fn set_pwd_mask(h: HWND, on: bool) {
        if h == HWND::default() {
            return;
        }
        unsafe {
            let _ = SendMessageW(
                h,
                EM_SETPASSWORDCHAR,
                Some(WPARAM(if on { 0x25CF } else { 0 })),
                Some(LPARAM(0)),
            );
        }
    }

    fn get_text(h: HWND) -> String {
        if h == HWND::default() {
            return String::new();
        }
        unsafe {
            let n = GetWindowTextLengthW(h);
            if n <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (n as usize) + 1];
            let got = GetWindowTextW(h, &mut buf);
            let k = (got.max(0) as usize).min(buf.len());
            wstr(&buf[..k])
        }
    }

    fn put_text(h: HWND, s: &str) {
        if h == HWND::default() {
            return;
        }
        let w = wide(s);
        unsafe {
            let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
        }
    }

    fn place_child(&self, h: HWND, r: RECT, vp: RECT, vis: bool) {
        if h == HWND::default() {
            return;
        }
        let inside = r.top >= vp.top
            && r.bottom <= vp.bottom
            && r.left >= vp.left
            && r.right <= vp.right
            && r.bottom > r.top
            && r.right > r.left;
        if !vis || !inside {
            unsafe {
                let _ = ShowWindow(h, SW_HIDE);
            }
            return;
        }
        unsafe {
            let _ = SetWindowPos(
                h,
                None,
                r.left,
                r.top,
                (r.right - r.left).max(1),
                (r.bottom - r.top).max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = ShowWindow(h, SW_SHOW);
        }
    }

    fn field_inner(&self, r: RECT) -> RECT {
        mrect(
            r.left + self.sc(9),
            r.top + self.sc(4),
            r.right - self.sc(9),
            r.bottom - self.sc(4),
        )
    }

    // ---- 数据回填 --------------------------------------------------------

    fn mic_load(&mut self) {
        let mut v: Vec<(i32, String)> = vec![(-1, "系统默认设备（跟随 Windows）".to_string())];
        let p = self.rime.join("mic-devices.txt");
        if let Some(t) = data::read_text(&p) {
            for line in t.lines() {
                let l = line.trim();
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                let mut it = l.splitn(2, '|');
                let a = it.next().unwrap_or("").trim().to_string();
                let b = it.next().unwrap_or("").trim().to_string();
                if a == "default" {
                    if !b.is_empty() {
                        v[0].1 = b;
                    }
                    continue;
                }
                if let Ok(i) = a.parse::<i32>() {
                    if i >= 0 {
                        v.push((i, b));
                    }
                }
            }
        }
        self.mic = v;
    }

    fn mic_sel(&self) -> i32 {
        let cfg = self.v.asr_input_device.trim().to_string();
        if cfg.is_empty() || cfg == "default" {
            return 0;
        }
        let mut it = cfg.splitn(2, '|');
        let want: i32 = it.next().unwrap_or("").trim().parse::<i32>().unwrap_or(-999);
        let name = it.next().unwrap_or("").to_string();
        if want >= 0 {
            if let Some(i) = self.mic.iter().position(|(k, nm)| *k == want && *nm == name) {
                return i as i32;
            }
        }
        if !name.is_empty() {
            if let Some(i) = self.mic.iter().position(|(_, nm)| *nm == name) {
                return i as i32;
            }
        }
        if want >= 0 {
            if let Some(i) = self.mic.iter().position(|(k, _)| *k == want) {
                return i as i32;
            }
        }
        0
    }

    fn sel_text(idx: i32, items: &[String]) -> String {
        items.get(idx.max(0) as usize).cloned().unwrap_or_default()
    }

    fn device_idx(&self) -> i32 {
        match self.v.asr_device.as_str() {
            "cpu" => 1,
            "gpu" => 2,
            _ => 0,
        }
    }

    fn preset_idx(&self) -> i32 {
        if self.v.asr_base_url == DEF_BASE_URL {
            0
        } else {
            1
        }
    }

    fn backend_idx(&self) -> i32 {
        if self.v.asr_backend == "cloud" {
            1
        } else {
            0
        }
    }

    fn strs(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    // ---- 后台结果 --------------------------------------------------------

    fn harvest(&mut self, ctx: &mut Ctx) {
        let (phase, got, done) = match sh().lock() {
            Ok(st) => (st.hot_phase, st.hot_got.clone(), st.hot_res.clone()),
            Err(_) => (0, Vec::new(), None),
        };
        if phase == 1 || phase == 2 {
            let toks = to_tokens(&got);
            self.hot_btn_text = if toks.is_empty() {
                "请按下新的快捷键…".to_string()
            } else {
                format!("{}  +…", hk_display(&toks))
            };
            self.hot_msg = if phase == 1 {
                "按住不放，可以继续加键；全部松开即录入".to_string()
            } else {
                "可以继续加键，全部松开即完成".to_string()
            };
            self.hot_col = TEXT;
        }
        if let Some((kind, vks)) = done {
            if let Ok(mut st) = sh().lock() {
                st.hot_phase = 0;
                st.hot_res = None;
                st.hot_got.clear();
                st.hot_end = None;
            }
            self.finish_hot(kind, &vks, ctx);
        }
        let fetch = match sh().lock() {
            Ok(mut st) => st.fetch.take(),
            Err(_) => None,
        };
        if let Some(r) = fetch {
            self.fetching = false;
            match r {
                Ok(ids) => {
                    let n = ids.len();
                    self.asr_err.clear();
                    self.asr_n = n;
                    self.models = ids.clone();
                    let mut want = self.v.asr_model.trim().to_string();
                    if want.is_empty() || !ids.contains(&want) {
                        want = ids[0].clone();
                        self.v.asr_model = want.clone();
                        self.save();
                        self.loading = true;
                        Self::put_text(self.ed_model, &want);
                        self.loading = false;
                    }
                    ctx.set_status(format!("已获取 {} 个模型，默认用：{}", n, want), true);
                }
                Err(e) => {
                    self.asr_n = 0;
                    self.models.clear();
                    self.asr_err = e.clone();
                    ctx.set_status(format!("获取模型列表失败：{}", e), false);
                }
            }
        }
        let (pids, msg) = match sh().lock() {
            Ok(mut st) => (st.ov_pids.take(), st.ov_msg.take()),
            Err(_) => (None, None),
        };
        if let Some(p) = pids {
            self.ov_pids = p;
            self.ov_busy = false;
        }
        if let Some(m) = msg {
            self.ov_busy = false;
            ctx.set_status(m, true);
        }
    }

    fn finish_hot(&mut self, kind: u8, vks: &[i32], ctx: &mut Ctx) {
        self.rec = false;
        self.hot_btn_text = String::new();
        self.v.hotkey_recorder_pid = 0;
        let cur = self.cur_hot_disp();
        if kind == 2 {
            self.save();
            self.hot_msg = format!("已取消（按了 Esc） · 当前仍为 {}", cur);
            self.hot_col = TERT;
            ctx.set_status("语音快捷键：已取消录制", false);
            return;
        }
        if kind == 3 {
            self.save();
            self.hot_msg = format!("录制超时 · 当前仍为 {}", cur);
            self.hot_col = TERT;
            ctx.set_status("语音快捷键：录制超时", false);
            return;
        }
        let toks = to_tokens(vks);
        let disp = hk_display(&toks);
        match hk_test(&toks) {
            Some(err) => {
                self.save();
                self.hot_msg = format!("没保存：{}（当前仍是 {}）", err, cur);
                self.hot_col = DANGER;
                ctx.set_status(format!("语音快捷键没保存：{}", err), false);
            }
            None => {
                self.v.hotkey = toks.join("+");
                self.save();
                match hk_risk(&toks) {
                    Some(risk) => {
                        self.hot_msg = format!("已保存：{} ｜ {}", disp, risk);
                        self.hot_col = WARN;
                    }
                    None => {
                        self.hot_msg = format!("已保存：{}（按住说话，下一次按键生效）", disp);
                        self.hot_col = GREEN;
                    }
                }
                ctx.set_status(format!("语音快捷键已保存：{}", disp), true);
            }
        }
    }

    fn stop_hot(&mut self, reason: &str, ctx: &mut Ctx) {
        if let Ok(mut st) = sh().lock() {
            st.hot_phase = 0;
            st.hot_res = None;
            st.hot_got.clear();
            st.hot_end = None;
        }
        self.rec = false;
        self.hot_btn_text = String::new();
        self.v.hotkey_recorder_pid = 0;
        self.save();
        let cur = self.cur_hot_disp();
        if !reason.is_empty() {
            self.hot_msg = format!("{} · 当前仍为 {}", reason, cur);
            self.hot_col = TERT;
            ctx.set_status(format!("语音快捷键：{}", reason), false);
        }
    }

    fn start_hot(&mut self, ctx: &mut Ctx) {
        if self.rec {
            self.stop_hot("已取消录制", ctx);
            return;
        }
        self.v.hotkey_recorder_pid = unsafe { GetCurrentProcessId() };
        self.save();
        if let Ok(mut st) = sh().lock() {
            st.hot_phase = 1;
            st.hot_got.clear();
            st.hot_res = None;
            st.hot_end = Some(Instant::now() + Duration::from_secs(20));
        }
        self.rec = true;
        self.hot_btn_text = "请按下新的快捷键…".to_string();
        self.hot_msg = "按住不放，可以继续加键；全部松开即录入".to_string();
        self.hot_col = TEXT;
        ctx.set_status("正在录制语音快捷键：按下想要的组合，松开完成", false);
        spawn_hot_thread(self.hwnd);
    }

    fn apply_base_url(&mut self, what: &str, ctx: &mut Ctx) {
        let raw = Self::get_text(self.ed_base);
        let mut v = data::normalize_base_url(&raw);
        if v.is_empty() {
            v = DEF_BASE_URL.to_string();
            self.loading = true;
            Self::put_text(self.ed_base, &v);
            self.loading = false;
            ctx.set_status(format!("接口地址不能为空，已恢复默认：{}", v), false);
            return;
        }
        if !v.starts_with("http://") && !v.starts_with("https://") {
            ctx.set_status(
                format!("接口地址要以 http:// 或 https:// 开头：{}（未保存）", v),
                false,
            );
            return;
        }
        if raw != v {
            self.loading = true;
            Self::put_text(self.ed_base, &v);
            self.loading = false;
        }
        let changed = self.v.asr_base_url != v || what.ends_with("保存");
        self.asr_err.clear();
        self.asr_n = 0;
        self.v.asr_base_url = v.clone();
        if changed {
            self.save();
        }
        ctx.set_status(format!("{}：{}", what, v), false);
    }

    // ---- 下拉 ------------------------------------------------------------

    fn open_combo(&mut self, which: u8) {
        self.open = which;
        self.items.clear();
        self.items_idx.clear();
        match which {
            1 => self.items = Self::strs(&DEV_ITEMS),
            2 => self.items = Self::strs(&BACKEND_ITEMS),
            3 => self.items = Self::strs(&PRESET_ITEMS),
            4 => {
                for (i, nm) in &self.mic {
                    self.items.push(nm.clone());
                    self.items_idx.push(*i);
                }
            }
            5 => self.items = self.models.clone(),
            _ => {}
        }
    }

    fn combo_rect(&self, which: u8) -> RECT {
        match which {
            1 => self.g.cmb_dev,
            2 => self.g.cmb_backend,
            3 => self.g.cmb_preset,
            4 => self.g.cmb_mic,
            5 => self.g.tb_model,
            _ => RECT::default(),
        }
    }

    fn popup_rect(&self) -> RECT {
        let b = ui::ofs(self.combo_rect(self.open), self.vp, self.scroll);
        let ih = self.sc(30);
        let h = self.items.len() as i32 * ih + self.sc(8);
        let mut top = b.bottom - self.sc(2);
        if top + h > self.vp.bottom {
            top = (b.top - h + self.sc(2)).max(self.vp.top);
        }
        let w = (b.right - b.left).max(self.sc(180));
        mrect(b.left, top, b.left + w, top + h)
    }

    fn popup_item_at(&self, x: i32, y: i32) -> Option<usize> {
        let r = self.popup_rect();
        if !ui::hit(r, x, y) {
            return None;
        }
        let idx = (y - (r.top + self.sc(4))) / self.sc(30);
        if idx >= 0 && (idx as usize) < self.items.len() {
            Some(idx as usize)
        } else {
            None
        }
    }

    fn pick_item(&mut self, idx: usize, ctx: &mut Ctx) {
        let which = self.open;
        self.open = 0;
        let text = self.items.get(idx).cloned().unwrap_or_default();
        match which {
            1 => {
                self.v.asr_device = match idx {
                    1 => "cpu".to_string(),
                    2 => "gpu".to_string(),
                    _ => "auto".to_string(),
                };
                self.save();
                ctx.set_status(
                    format!("识别设备已保存：{}（点下方「重启悬浮球」按钮后生效）", text),
                    true,
                );
            }
            2 => {
                self.v.asr_backend = if idx == 1 {
                    "cloud".to_string()
                } else {
                    "local".to_string()
                };
                self.asr_err.clear();
                self.asr_n = 0;
                self.save();
                ctx.set_status(
                    if idx == 1 {
                        "已切到云端 ASR（下一次按住说话生效）"
                    } else {
                        "已切回本地 Qwen3-ASR（下一次按住说话生效）"
                    },
                    true,
                );
            }
            3 => {
                if idx == 0 {
                    self.loading = true;
                    Self::put_text(self.ed_base, DEF_BASE_URL);
                    self.loading = false;
                    self.v.asr_base_url = DEF_BASE_URL.to_string();
                    self.save();
                    ctx.set_status(format!("已切到小米 MiMo 接口：{}", DEF_BASE_URL), false);
                } else {
                    unsafe {
                        let _ = SetFocus(Some(self.ed_base));
                    }
                    ctx.set_status(
                        "自定义接口：填 OpenAI 兼容基址（到 /v1 为止，例如 http://127.0.0.1:8000/v1）",
                        false,
                    );
                }
            }
            4 => {
                let k = self.items_idx.get(idx).copied().unwrap_or(-1);
                let name = self.items.get(idx).cloned().unwrap_or_default();
                self.v.asr_input_device = if k < 0 {
                    "default".to_string()
                } else {
                    format!("{}|{}", k, name)
                };
                self.save();
                ctx.set_status(
                    if k < 0 {
                        "音频输入设备：跟随系统默认（下一次说话生效）".to_string()
                    } else {
                        format!("音频输入设备已保存：{}（下一次说话生效）", name)
                    },
                    true,
                );
            }
            5 => {
                self.v.asr_model = text.clone();
                self.save();
                self.loading = true;
                Self::put_text(self.ed_model, &text);
                self.loading = false;
                ctx.set_status(format!("识别模型已保存：{}", text), true);
            }
            _ => {}
        }
    }

    // ---- 命中 ------------------------------------------------------------

    fn btn_by_id(&self, id: i32) -> &Btn {
        match id {
            BID_PACE_RESET => &self.b_pace_reset,
            BID_FETCH => &self.b_fetch,
            BID_MIC_REFRESH => &self.b_mic_refresh,
            BID_OV_RESTART => &self.b_ov_restart,
            BID_OV_REFRESH => &self.b_ov_refresh,
            BID_HOTKEY => &self.b_hotkey,
            _ => &self.b_hot_reset,
        }
    }

    fn btn_hit(&self, id: i32, x: i32, y: i32) -> bool {
        ui::hit(ui::ofs(self.btn_by_id(id).r, self.vp, self.scroll), x, y)
    }

    fn to_content(&self, x: i32, y: i32) -> (i32, i32) {
        (x - self.vp.left, y - self.vp.top + self.scroll)
    }

    // ---- 绘制辅助 --------------------------------------------------------

    fn label(&self, d: &Draw, r: RECT, s: &str, c: Rgb) {
        ui::text_cell(d, r, s, self.fonts().ui, c, ui::TF_LEFT);
    }

    fn hint(&self, d: &Draw, r: RECT, s: &str) {
        ui::text_para(d, r, s, self.fonts().hint, SUB);
    }

    fn field(&self, d: &Draw, r: RECT, text: &str, ph: &str, readonly: bool) {
        ui::paint_field(d, r, false, readonly, self.dpi);
        let tr = mrect(r.left + self.sc(9), r.top, r.right - self.sc(9), r.bottom);
        if text.is_empty() && !ph.is_empty() {
            ui::text_cell(d, tr, ph, self.fonts().ui, TERT, ui::TF_LEFT);
        } else {
            ui::text_cell(
                d,
                tr,
                text,
                self.fonts().ui,
                if readonly { DIS_TEXT } else { TEXT },
                ui::TF_LEFT,
            );
        }
    }

    fn combo(&self, d: &Draw, r: RECT, text: &str, enabled: bool) {
        ui::paint_field(d, r, false, !enabled, self.dpi);
        let tr = mrect(r.left + self.sc(9), r.top, r.right - self.sc(22), r.bottom);
        ui::text_cell(
            d,
            tr,
            text,
            self.fonts().ui,
            if enabled { TEXT } else { DIS_TEXT },
            ui::TF_LEFT,
        );
        ui::text_cell(
            d,
            mrect(r.right - self.sc(22), r.top, r.right - self.sc(6), r.bottom),
            "▾",
            self.fonts().sym,
            if enabled { SUB } else { DIS_TEXT },
            ui::TF_CENTER,
        );
    }

    fn check(&self, d: &Draw, cb: RECT, checked: bool, text: &str, color: Rgb, enabled: bool) {
        ui::paint_check(d, cb, checked, false, &self.fonts());
        let tr = mrect(
            cb.right + self.sc(6),
            cb.top - self.sc(4),
            cb.right + self.sc(700),
            cb.bottom + self.sc(4),
        );
        ui::text_cell(
            d,
            tr,
            text,
            self.fonts().ui,
            if enabled { color } else { DIS_TEXT },
            ui::TF_LEFT,
        );
    }

    fn slider(&self, d: &Draw, r: RECT, frac: f32, enabled: bool) {
        if enabled {
            ui::paint_track(d, r, frac, self.dpi);
            return;
        }
        let cy = (r.top + r.bottom) / 2;
        let th = self.sc(4).max(2);
        d.fill(mrect(r.left, cy - th / 2, r.right, cy + th / 2), (233, 233, 236));
        let tx = r.left + ((r.right - r.left) as f32 * frac.clamp(0.0, 1.0)) as i32;
        let hw = self.sc(7);
        let hh = self.sc(9);
        d.round_rect(
            mrect(tx - hw, cy - hh, tx + hw, cy + hh),
            self.sc(4),
            (198, 198, 203),
            None,
        );
    }

    fn btn_paint(&self, d: &Draw, b: &Btn, vp: RECT, enabled: bool) {
        let mut b2 = b.clone();
        b2.r = ui::ofs(b.r, vp, self.scroll);
        b2.enabled = enabled;
        ui::paint_btn(
            d,
            &b2,
            &self.fonts(),
            self.dpi,
            self.hover == b.id as i32 && enabled,
            self.down == b.id as i32,
        );
    }

    /// 粗体主按钮（快捷键录制）：C# 里这一颗用粗体字
    fn btn_paint_bold(&self, d: &Draw, b: &Btn, vp: RECT) {
        let r = ui::ofs(b.r, vp, self.scroll);
        let hover = self.hover == b.id as i32;
        let down = self.down == b.id as i32;
        let fill = if down {
            ACCENT_P
        } else if hover {
            ACCENT_H
        } else {
            ACCENT
        };
        d.round_rect(r, self.sc(8), fill, None);
        let tr = mrect(r.left + self.sc(4), r.top, r.right - self.sc(4), r.bottom - self.sc(1));
        d.text_center(tr, &b.label, self.fonts().card, (255, 255, 255));
    }

    fn paint_popup(&mut self, d: &Draw) {
        let r = self.popup_rect();
        if r.bottom <= r.top || r.right <= r.left {
            return;
        }
        d.round_rect(
            mrect(r.left, r.top + self.sc(1), r.right - self.sc(1), r.bottom),
            self.sc(10),
            (255, 255, 255),
            Some(CARD_SHADOW),
        );
        d.round_rect(r, self.sc(10), (255, 255, 255), Some(CARD_STROKE));
        let ih = self.sc(30);
        let mut y = r.top + self.sc(4);
        let items = self.items.clone();
        for (i, it) in items.iter().enumerate() {
            let ir = mrect(r.left + self.sc(4), y, r.right - self.sc(4), y + ih);
            if self.hover == -(i as i32) - 1 {
                d.round_rect(ir, self.sc(6), SEL_ROW, None);
            }
            ui::text_cell(
                d,
                mrect(ir.left + self.sc(8), ir.top, ir.right - self.sc(4), ir.bottom),
                it,
                self.fonts().ui,
                TEXT,
                ui::TF_LEFT,
            );
            y += ih;
        }
    }

    fn max_scroll(&self, vp: RECT) -> i32 {
        (self.g.content_h - (vp.bottom - vp.top)).max(0)
    }

    fn set_cpu_from_x(&mut self, cx: i32, ctx: &mut Ctx) {
        let r = self.g.trk_cpu;
        let w = (r.right - r.left).max(1);
        let mx = self.cpu_max();
        let frac = ((cx - r.left) as f32 / w as f32).clamp(0.0, 1.0);
        let n = (1 + (frac * (mx - 1) as f32).round() as i32).clamp(1, mx);
        if n != self.v.asr_threads {
            self.v.asr_threads = n;
            self.save();
            ctx.set_status(
                format!("语音识别线程数已保存：{}（点下方「重启悬浮球」按钮后生效）", n),
                true,
            );
        }
    }

    fn set_pace_from_x(&mut self, cx: i32, ctx: &mut Ctx) {
        let r = self.g.trk_pace;
        let w = (r.right - r.left).max(1);
        let frac = ((cx - r.left) as f32 / w as f32).clamp(0.0, 1.0);
        let v = ((frac * 30.0).round() as i32) as f64 / 10.0;
        if (v - self.v.reconcile_secs).abs() > 1e-9 {
            self.v.reconcile_secs = v;
            self.save();
            self.loading = true;
            Self::put_text(self.ed_pace, &fmt_sec(v));
            self.loading = false;
            ctx.set_status(
                format!("替换预览速度已保存：{} 秒（下一次识别生效）", fmt_sec(v)),
                true,
            );
        }
    }
}



impl Page for VoicePage {
    fn build(&mut self, hwnd: HWND, dpi: i32, rime: &Path, fonts: &Fonts) {
        self.hwnd = hwnd;
        self.dpi = dpi;
        self.rime = rime.to_path_buf();
        self.fonts = Some(*fonts);
        self.ed_base = self.make_edit(false, false);
        self.ed_key = self.make_edit(true, false);
        self.ed_model = self.make_edit(false, false);
        self.ed_pace = self.make_edit(false, true);
        Self::set_cue(self.ed_base, "https://api.xiaomimimo.com/v1");
        Self::set_cue(self.ed_key, "留空 = 不带 Authorization 头（自建服务常用）");
        self.v = Voice::load(&self.paths());
        self.v.asr_threads = self.v.asr_threads.max(1).min(self.cpu_max());
        self.gpu = probe_gpu_in(&self.rime);
        self.mic_load();
        self.loading = true;
        Self::put_text(self.ed_base, &self.v.asr_base_url.clone());
        Self::put_text(self.ed_key, &self.v.asr_api_key.clone());
        Self::put_text(self.ed_model, &self.v.asr_model.clone());
        Self::put_text(self.ed_pace, &fmt_sec(self.v.reconcile_secs));
        Self::set_pwd_mask(self.ed_key, !self.show_key);
        self.loading = false;
        self.hot_msg = format!("已保存：{}（按住说话，下一次按键生效）", self.cur_hot_disp());
        self.hot_col = GREEN;
    }

    fn set_viewport(&mut self, vp: RECT) {
        self.vp = vp;
    }

    fn layout(&mut self, vp: RECT) {
        self.vp = vp;
        if vp.right <= vp.left || vp.bottom <= vp.top {
            return;
        }
        let dpi = self.dpi;
        let s = |v: i32| (v * dpi + 48) / 96;
        let wv_phys = (vp.right - vp.left).max(1);
        let mut wv = (wv_phys * 96 + dpi / 2) / dpi;
        if wv < 480 {
            wv = 960;
        }
        let cw = wv - 32;
        let cell = |ox: i32, oy: i32, x: i32, y: i32, w: i32, h: i32| -> RECT {
            mrect(s(ox + x), s(oy + y), s(ox + x + w), s(oy + y + h))
        };
        let card = |y: i32, h: i32| -> RECT { mrect(s(16), s(y), s(16 + cw), s(y + h)) };
        let mut g = Geo::default();
        g.punct = card(16, 170);
        g.dev = card(196, 208);
        g.cpu = card(416, 198);
        g.pace = card(626, 244);
        g.asr = card(882, 300);
        g.mic = card(1200, 178);
        g.ovc = card(1390, 194);
        g.hot = card(1596, 196);
        g.content_h = s(CONTENT_H);
        g.chk_punct = cell(16, 16, 18, 34, 16, 16);
        g.lbl_punct_state = cell(16, 16, cw - 320, 36, 300, 20);
        g.lbl_punct_hint = cell(16, 16, 18, 68, cw - 36, 92);
        g.cmb_dev = cell(16, 196, 18, 34, 260, 30);
        g.lbl_dev_cur = cell(16, 196, 292, 40, cw - 310, 22);
        g.lbl_dev_state = cell(16, 196, 18, 74, cw - 36, 22);
        g.lbl_dev_hint = cell(16, 196, 18, 102, cw - 36, 96);
        g.trk_cpu = cell(16, 416, 16, 34, cw - 32, 34);
        g.lbl_cpu_cur = cell(16, 416, 18, 72, cw - 36, 22);
        g.lbl_cpu_hint = cell(16, 416, 18, 96, cw - 36, 96);
        g.trk_pace = cell(16, 626, 16, 34, (cw - 460).max(200), 34);
        g.tb_pace = cell(16, 626, (cw - 430).max(240), 36, 74, 30);
        g.lbl_pace_range = cell(16, 626, (cw - 346).max(324), 42, 260, 22);
        g.lbl_pace_cur = cell(16, 626, 18, 78, cw - 36, 22);
        g.chk_fast = cell(16, 626, 18, 104, 16, 16);
        g.lbl_pace_hint = cell(16, 626, 18, 134, cw - 36, 88);
        g.lbl_asr_way = cell(16, 882, 18, 42, 90, 22);
        g.cmb_backend = cell(16, 882, 112, 36, 320, 30);
        g.lbl_asr_state = cell(16, 882, 448, 42, cw - 466, 22);
        g.lbl_asr_url = cell(16, 882, 18, 82, 90, 22);
        g.cmb_preset = cell(16, 882, 112, 76, 230, 30);
        g.tb_base = cell(16, 882, 350, 76, cw - 368, 30);
        g.lbl_asr_key = cell(16, 882, 18, 122, 90, 22);
        g.tb_key = cell(16, 882, 112, 116, cw - 268, 30);
        g.chk_show_key = cell(16, 882, cw - 146, 122, 16, 16);
        g.lbl_asr_model = cell(16, 882, 18, 162, 90, 22);
        g.tb_model = cell(16, 882, 112, 156, 320, 30);
        g.lbl_asr_hint = cell(16, 882, 18, 196, cw - 36, 100);
        g.cmb_mic = cell(16, 1200, 18, 34, 360, 30);
        g.lbl_mic_cur = cell(16, 1200, 18, 74, cw - 36, 22);
        g.lbl_mic_hint = cell(16, 1200, 18, 100, cw - 36, 74);
        g.lbl_ov_state = cell(16, 1390, 18, 36, cw - 36, 22);
        g.lbl_ov_hint = cell(16, 1390, 18, 112, cw - 36, 74);
        g.lbl_hot_cur = cell(16, 1596, 18, 42, 130, 24);
        g.lbl_hot_state = cell(16, 1596, 18, 84, cw - 36, 24);
        g.lbl_hot_hint = cell(16, 1596, 18, 114, cw - 36, 74);
        self.b_pace_reset.r = cell(16, 626, (cw - 156).max(324), 38, 130, 30);
        self.b_fetch.r = cell(16, 882, 442, 156, 150, 30);
        self.b_mic_refresh.r = cell(16, 1200, 390, 34, 120, 30);
        self.b_ov_restart.r = cell(16, 1390, 18, 64, 210, 38);
        self.b_ov_refresh.r = cell(16, 1390, 238, 64, 110, 38);
        self.b_hotkey.r = cell(16, 1596, 150, 32, 330, 40);
        self.b_hot_reset.r = cell(16, 1596, 494, 35, 140, 34);
        self.g = g;
        let mx = self.max_scroll(vp);
        if self.scroll > mx {
            self.scroll = mx;
        }
        if self.scroll < 0 {
            self.scroll = 0;
        }
        let o = |r: RECT| ui::ofs(r, vp, self.scroll);
        let eb = self.field_inner(o(self.g.tb_base));
        let ek = self.field_inner(o(self.g.tb_key));
        let em = self.field_inner(o(mrect(
            self.g.tb_model.left,
            self.g.tb_model.top,
            self.g.tb_model.right - self.sc(22),
            self.g.tb_model.bottom,
        )));
        let ep = self.field_inner(o(self.g.tb_pace));
        let vis = self.visible;
        self.place_child(self.ed_base, eb, vp, vis);
        self.place_child(self.ed_key, ek, vp, vis);
        self.place_child(self.ed_model, em, vp, vis);
        self.place_child(self.ed_pace, ep, vp, vis);
    }

    fn paint(&mut self, d: &Draw, vp: RECT) {
        // main.rs 在 paint 里传的是整窗客户区；内容区（已扣标签栏/状态条）在 self.vp。
        let vp = if self.vp.right > self.vp.left && self.vp.bottom > self.vp.top {
            self.vp
        } else {
            vp
        };
        let fonts = self.fonts();
        let o = |r: RECT| ui::ofs(r, vp, self.scroll);
        d.push_clip(vp);
        // ---- 标点卡
        ui::card_titled(d, o(self.g.punct), "识别结果里的标点符号", TEXT, &fonts, self.dpi);
        self.check(
            d,
            o(self.g.chk_punct),
            self.v.punct_to_space,
            "把标点符号转换成空格（，。！？、；：… → 空格）",
            TEXT,
            true,
        );
        let (t, c) = self.punct_state();
        self.label(d, o(self.g.lbl_punct_state), &t, c);
        self.hint(d, o(self.g.lbl_punct_hint), HINT_PUNCT);
        // ---- 设备卡
        ui::card_titled(d, o(self.g.dev), "语音识别设备（GPU 加速）", TEXT, &fonts, self.dpi);
        let dev_items = Self::strs(&DEV_ITEMS);
        let devtext = Self::sel_text(self.device_idx(), &dev_items);
        self.combo(d, o(self.g.cmb_dev), &devtext, true);
        self.label(d, o(self.g.lbl_dev_cur), &self.dev_cur(), TEXT);
        let (t, c) = self.dev_state();
        self.label(d, o(self.g.lbl_dev_state), &t, c);
        self.hint(d, o(self.g.lbl_dev_hint), &self.dev_hint());
        // ---- CPU 卡
        ui::card_titled(d, o(self.g.cpu), "语音识别 CPU 占用", TEXT, &fonts, self.dpi);
        let mx = self.cpu_max();
        let n = self.v.asr_threads.max(1).min(mx);
        let frac = if mx <= 1 {
            0.0
        } else {
            (n - 1) as f32 / (mx - 1) as f32
        };
        self.slider(d, o(self.g.trk_cpu), frac, !self.gpu_on());
        let (t, c) = self.cpu_cur();
        self.label(d, o(self.g.lbl_cpu_cur), &t, c);
        self.hint(d, o(self.g.lbl_cpu_hint), &self.cpu_hint());
        // ---- 替换预览卡
        ui::card_titled(
            d,
            o(self.g.pace),
            "识别结果替换预览的时长（0 = 立刻替换）",
            TEXT,
            &fonts,
            self.dpi,
        );
        let frac = (self.v.reconcile_secs / data::RECONCILE_MAX).clamp(0.0, 1.0) as f32;
        self.slider(d, o(self.g.trk_pace), frac, true);
        ui::paint_field(d, o(self.g.tb_pace), false, false, self.dpi);
        ui::text_cell(
            d,
            o(self.g.lbl_pace_range),
            &format!(
                "（秒，范围 {} ~ {}）",
                fmt_sec(data::RECONCILE_MIN),
                fmt_sec(data::RECONCILE_MAX)
            ),
            fonts.ui,
            SUB,
            ui::TF_LEFT,
        );
        let pr = self.b_pace_reset.clone();
        self.btn_paint(d, &pr, vp, true);
        let (t, c) = self.pace_cur();
        self.label(d, o(self.g.lbl_pace_cur), &t, c);
        self.check(
            d,
            o(self.g.chk_fast),
            self.v.fast_delete,
            "快速替换（退格直接投给目标窗口：快得多，且不会丢退格）",
            TEXT,
            true,
        );
        self.hint(d, o(self.g.lbl_pace_hint), HINT_PACE);
        // ---- 模型卡
        ui::card_titled(
            d,
            o(self.g.asr),
            "语音识别模型（本地 / 云端 ASR）",
            TEXT,
            &fonts,
            self.dpi,
        );
        let cloud = self.v.asr_backend == "cloud";
        self.label(d, o(self.g.lbl_asr_way), "识别方式", TEXT);
        let be_items = Self::strs(&BACKEND_ITEMS);
        let bet = Self::sel_text(self.backend_idx(), &be_items);
        self.combo(d, o(self.g.cmb_backend), &bet, true);
        let (t, c) = self.asr_state();
        self.label(d, o(self.g.lbl_asr_state), &t, c);
        self.label(
            d,
            o(self.g.lbl_asr_url),
            "接口地址",
            if cloud { TEXT } else { DIS_TEXT },
        );
        let pr_items = Self::strs(&PRESET_ITEMS);
        let prt = Self::sel_text(self.preset_idx(), &pr_items);
        self.combo(d, o(self.g.cmb_preset), &prt, cloud);
        self.field(
            d,
            o(self.g.tb_base),
            &self.v.asr_base_url.clone(),
            "https://api.xiaomimimo.com/v1",
            !cloud,
        );
        self.label(
            d,
            o(self.g.lbl_asr_key),
            "API Key",
            if cloud { TEXT } else { DIS_TEXT },
        );
        let keytxt = if self.show_key {
            self.v.asr_api_key.clone()
        } else if self.v.asr_api_key.is_empty() {
            String::new()
        } else {
            "●".repeat(self.v.asr_api_key.chars().count().min(24))
        };
        self.field(
            d,
            o(self.g.tb_key),
            &keytxt,
            "留空 = 不带 Authorization 头（自建服务常用）",
            !cloud,
        );
        self.check(d, o(self.g.chk_show_key), self.show_key, "显示", SUB, cloud);
        self.label(
            d,
            o(self.g.lbl_asr_model),
            "模型",
            if cloud { TEXT } else { DIS_TEXT },
        );
        self.field(d, o(self.g.tb_model), &self.v.asr_model.clone(), "", !cloud);
        ui::text_cell(
            d,
            o(mrect(
                self.g.tb_model.right - self.sc(22),
                self.g.tb_model.top,
                self.g.tb_model.right - self.sc(6),
                self.g.tb_model.bottom,
            )),
            "▾",
            fonts.sym,
            if cloud { SUB } else { DIS_TEXT },
            ui::TF_CENTER,
        );
        let mut fb = self.b_fetch.clone();
        fb.label = if self.fetching {
            "获取中…".to_string()
        } else {
            "↻ 获取模型列表".to_string()
        };
        self.btn_paint(d, &fb, vp, cloud && !self.fetching);
        self.hint(d, o(self.g.lbl_asr_hint), HINT_ASR);
        // ---- 麦克风卡
        ui::card_titled(d, o(self.g.mic), "音频输入设备（麦克风）", TEXT, &fonts, self.dpi);
        let mic_items: Vec<String> = self.mic.iter().map(|m| m.1.clone()).collect();
        let mt = Self::sel_text(self.mic_sel(), &mic_items);
        self.combo(d, o(self.g.cmb_mic), &mt, true);
        let mr = self.b_mic_refresh.clone();
        self.btn_paint(d, &mr, vp, true);
        let (t, c) = self.mic_cur();
        self.label(d, o(self.g.lbl_mic_cur), &t, c);
        self.hint(d, o(self.g.lbl_mic_hint), HINT_MIC);
        // ---- 悬浮球卡
        ui::card_titled(d, o(self.g.ovc), "语音输入（悬浮球）", TEXT, &fonts, self.dpi);
        let (t, c) = self.ov_state();
        self.label(d, o(self.g.lbl_ov_state), &t, c);
        let r1 = self.b_ov_restart.clone();
        self.btn_paint(d, &r1, vp, !self.ov_busy);
        let r2 = self.b_ov_refresh.clone();
        self.btn_paint(d, &r2, vp, !self.ov_busy);
        self.hint(d, o(self.g.lbl_ov_hint), HINT_OV);
        // ---- 快捷键卡
        ui::card_titled(
            d,
            o(self.g.hot),
            "语音输入快捷键（按住说话）",
            TEXT,
            &fonts,
            self.dpi,
        );
        self.label(d, o(self.g.lbl_hot_cur), "当前快捷键：", TEXT);
        let mut hb = self.b_hotkey.clone();
        hb.label = self.hot_btn();
        self.btn_paint_bold(d, &hb, vp);
        let hr = self.b_hot_reset.clone();
        self.btn_paint(d, &hr, vp, true);
        let (t, c) = self.hot_state();
        self.label(d, o(self.g.lbl_hot_state), &t, c);
        self.hint(d, o(self.g.lbl_hot_hint), HINT_HOT);
        // ---- 滚动条 / 弹出列表
        ui::paint_scroll(d, vp, self.g.content_h, self.scroll, self.dpi);
        if self.open != 0 && !self.items.is_empty() {
            self.paint_popup(d);
        }
        d.pop_clip();
    }

    fn on_command(&mut self, id: u16, code: u16, ctx: &mut Ctx) {
        if id == ID_NOTIFY {
            if code == NC_MIC {
                self.mic_load();
                let n = if self.mic.is_empty() {
                    0
                } else {
                    self.mic.len() - 1
                };
                ctx.set_status(
                    format!("已刷新音频输入设备列表（{} 个可用麦克风）", n),
                    true,
                );
            } else {
                self.harvest(ctx);
            }
            return;
        }
        if id == ID_EDIT_BASE {
            if code == EN_KILLFOCUS {
                self.apply_base_url("接口地址已保存", ctx);
            }
            return;
        }
        if id == ID_EDIT_KEY {
            if code == EN_CHANGE && !self.loading {
                let t = Self::get_text(self.ed_key);
                if t != self.v.asr_api_key {
                    self.v.asr_api_key = t;
                    self.asr_err.clear();
                    self.asr_n = 0;
                    self.save();
                }
            }
            return;
        }
        if id == ID_EDIT_MODEL {
            if code == EN_CHANGE && !self.loading {
                let t = Self::get_text(self.ed_model).trim().to_string();
                if t != self.v.asr_model {
                    self.v.asr_model = t;
                    self.asr_err.clear();
                    self.save();
                }
            }
            return;
        }
        if id == ID_EDIT_PACE {
            if code == EN_CHANGE && !self.loading {
                let t = Self::get_text(self.ed_pace);
                let v = parse_pace(&t);
                if v < 0.0 {
                    return;
                }
                let clamped = v.clamp(data::RECONCILE_MIN, data::RECONCILE_MAX);
                if (clamped - self.v.reconcile_secs).abs() > 1e-9 {
                    self.v.reconcile_secs = clamped;
                    self.save();
                }
            }
        }
    }

    fn scrollable(&self) -> bool {
        true
    }

    fn scroll_by(&mut self, dy: i32, vp: RECT) {
        let vp = if self.vp.right > self.vp.left && self.vp.bottom > self.vp.top {
            self.vp
        } else {
            vp
        };
        let mx = self.max_scroll(vp);
        self.scroll = (self.scroll + dy).clamp(0, mx);
        self.layout(vp);
        self.redraw();
    }

    fn set_visible(&mut self, v: bool) {
        self.visible = v;
        if !v {
            for h in [self.ed_base, self.ed_key, self.ed_model, self.ed_pace] {
                if h != HWND::default() {
                    unsafe {
                        let _ = ShowWindow(h, SW_HIDE);
                    }
                }
            }
            self.open = 0;
        }
    }

    fn on_show(&mut self, ctx: &mut Ctx) {
        self.v = Voice::load(&self.paths());
        self.v.asr_threads = self.v.asr_threads.max(1).min(self.cpu_max());
        self.gpu = probe_gpu_in(&self.rime);
        self.mic_load();
        self.loading = true;
        Self::put_text(self.ed_base, &self.v.asr_base_url.clone());
        Self::put_text(self.ed_key, &self.v.asr_api_key.clone());
        Self::put_text(self.ed_model, &self.v.asr_model.clone());
        Self::put_text(self.ed_pace, &fmt_sec(self.v.reconcile_secs));
        Self::set_pwd_mask(self.ed_key, !self.show_key);
        self.loading = false;
        if !self.rec {
            self.hot_msg = format!("已保存：{}（按住说话，下一次按键生效）", self.cur_hot_disp());
            self.hot_col = GREEN;
        }
        spawn_query_overlay(self.hwnd);
        ctx.set_status("语音输入设置", false);
        self.layout(self.vp);
    }

    fn on_lbutton_down(&mut self, x: i32, y: i32, ctx: &mut Ctx) -> bool {
        let foc = unsafe { GetFocus() };
        if foc == self.ed_base || foc == self.ed_key || foc == self.ed_model || foc == self.ed_pace {
            unsafe {
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        if self.open != 0 {
            if let Some(i) = self.popup_item_at(x, y) {
                self.pick_item(i, ctx);
                self.redraw();
                return true;
            }
            let cr = ui::ofs(self.combo_rect(self.open), self.vp, self.scroll);
            if !ui::hit(cr, x, y) {
                self.open = 0;
                self.redraw();
            }
            return true;
        }
        let (cx, cy) = self.to_content(x, y);
        for (r, which) in [
            (self.g.chk_punct, 1u8),
            (self.g.chk_fast, 2),
            (self.g.chk_show_key, 3),
        ] {
            let hitr = mrect(
                r.left - self.sc(2),
                r.top - self.sc(2),
                r.right + self.sc(2),
                r.bottom + self.sc(2),
            );
            if ui::hit(hitr, cx, cy) {
                match which {
                    1 => {
                        self.v.punct_to_space = !self.v.punct_to_space;
                        self.save();
                        ctx.set_status(
                            format!(
                                "语音设置已保存：{}",
                                if self.v.punct_to_space {
                                    "标点转空格（下一次识别生效）"
                                } else {
                                    "保留标点（下一次识别生效）"
                                }
                            ),
                            true,
                        );
                    }
                    2 => {
                        self.v.fast_delete = !self.v.fast_delete;
                        self.save();
                        ctx.set_status(
                            format!(
                                "替换预览{}（下一次识别生效）",
                                if self.v.fast_delete {
                                    "已改为快速替换"
                                } else {
                                    "已改用真实键盘注入"
                                }
                            ),
                            true,
                        );
                    }
                    _ => {
                        if self.v.asr_backend == "cloud" {
                            self.show_key = !self.show_key;
                            Self::set_pwd_mask(self.ed_key, !self.show_key);
                        }
                    }
                }
                self.redraw();
                return true;
            }
        }
        for (r, which) in [
            (self.g.cmb_dev, 1u8),
            (self.g.cmb_backend, 2),
            (self.g.cmb_preset, 3),
            (self.g.cmb_mic, 4),
        ] {
            if ui::hit(r, cx, cy) {
                if which != 1 && self.v.asr_backend != "cloud" {
                    ctx.set_status("本地模式下云端参数不可用，先把「识别方式」切到云端", false);
                    return true;
                }
                if which == 5 {
                    return true;
                }
                self.open_combo(which);
                self.redraw();
                return true;
            }
        }
        let caret = mrect(
            self.g.tb_model.right - self.sc(22),
            self.g.tb_model.top,
            self.g.tb_model.right,
            self.g.tb_model.bottom,
        );
        if ui::hit(caret, cx, cy) && self.v.asr_backend == "cloud" {
            self.open_combo(5);
            if self.items.is_empty() {
                self.open = 0;
                ctx.set_status("还没有模型列表，先点「↻ 获取模型列表」", false);
            }
            self.redraw();
            return true;
        }
        if ui::hit(self.g.trk_cpu, cx, cy) {
            if self.gpu_on() {
                ctx.set_status("当前用 GPU，线程数不生效（滑块已置灰）", false);
                return true;
            }
            self.drag = 1;
            self.set_cpu_from_x(cx, ctx);
            self.redraw();
            return true;
        }
        if ui::hit(self.g.trk_pace, cx, cy) {
            self.drag = 2;
            self.set_pace_from_x(cx, ctx);
            self.redraw();
            return true;
        }
        for id in [
            BID_PACE_RESET,
            BID_FETCH,
            BID_MIC_REFRESH,
            BID_OV_RESTART,
            BID_OV_REFRESH,
            BID_HOTKEY,
            BID_HOT_RESET,
        ] {
            if self.btn_hit(id, x, y) {
                self.down = id;
                self.redraw();
                return true;
            }
        }
        false
    }

    fn on_lbutton_up(&mut self, x: i32, y: i32, ctx: &mut Ctx) {
        let down = self.down;
        self.down = 0;
        self.drag = 0;
        self.redraw();
        if down == 0 || !self.btn_hit(down, x, y) {
            return;
        }
        match down {
            BID_PACE_RESET => {
                self.v.reconcile_secs = 0.0;
                self.save();
                self.loading = true;
                Self::put_text(self.ed_pace, &fmt_sec(0.0));
                self.loading = false;
                ctx.set_status("替换预览速度已恢复默认：0.0 秒", true);
            }
            BID_FETCH => {
                if self.fetching || self.v.asr_backend != "cloud" {
                    return;
                }
                self.apply_base_url("接口地址已保存", ctx);
                self.fetching = true;
                if let Ok(mut st) = sh().lock() {
                    st.fetch = None;
                }
                let url = format!("{}/models", self.v.asr_base_url.trim_end_matches('/'));
                ctx.set_status(format!("正在读取模型列表：{}", url), false);
                let base = self.v.asr_base_url.clone();
                let key = self.v.asr_api_key.clone();
                let h = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let r = fetch_models(&base, &key);
                    let win = hwnd_from_usize(h);
                    if let Ok(mut st) = sh().lock() {
                        st.fetch = Some(r);
                    }
                    post_notify(win, NC_FETCH);
                });
            }
            BID_MIC_REFRESH => {
                let flag = self.rime.join("mic-devices.refresh");
                data::write_text(&flag, "1");
                ctx.set_status("已请求刷新音频输入设备列表…", false);
                let h = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let start = Instant::now();
                    while flag.is_file() && start.elapsed() < Duration::from_millis(2500) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    let _ = std::fs::remove_file(&flag);
                    post_notify(hwnd_from_usize(h), NC_MIC);
                });
            }
            BID_OV_RESTART => {
                if self.ov_busy {
                    return;
                }
                self.ov_busy = true;
                ctx.set_status("正在重启悬浮球…", false);
                spawn_overlay_thread(self.hwnd, self.rime.clone());
            }
            BID_OV_REFRESH => {
                ctx.set_status("已刷新悬浮球状态", true);
                spawn_query_overlay(self.hwnd);
            }
            BID_HOTKEY => {
                self.start_hot(ctx);
            }
            BID_HOT_RESET => {
                if self.rec {
                    self.stop_hot("已取消录制", ctx);
                }
                self.v.hotkey = HOT_DEFAULT.to_string();
                self.save();
                let disp = self.cur_hot_disp();
                self.hot_msg = format!("已恢复默认：{}（按住说话）", disp);
                self.hot_col = GREEN;
                ctx.set_status(format!("语音快捷键已恢复默认：{}", disp), true);
            }
            _ => {}
        }
    }

    fn on_mouse_move(&mut self, x: i32, y: i32, ctx: &mut Ctx) {
        if self.drag == 1 {
            let (cx, _) = self.to_content(x, y);
            self.set_cpu_from_x(cx, ctx);
            self.redraw();
            return;
        }
        if self.drag == 2 {
            let (cx, _) = self.to_content(x, y);
            self.set_pace_from_x(cx, ctx);
            self.redraw();
            return;
        }
        let mut hv = 0;
        for id in [
            BID_PACE_RESET,
            BID_FETCH,
            BID_MIC_REFRESH,
            BID_OV_RESTART,
            BID_OV_REFRESH,
            BID_HOTKEY,
            BID_HOT_RESET,
        ] {
            if self.btn_hit(id, x, y) {
                hv = id;
                break;
            }
        }
        if self.open != 0 {
            if let Some(i) = self.popup_item_at(x, y) {
                hv = -(i as i32) - 1;
            }
        }
        if hv != self.hover {
            self.hover = hv;
            self.redraw();
        }
    }

    fn on_mouse_wheel(&mut self, _x: i32, _y: i32, delta: i32, ctx: &mut Ctx) -> bool {
        if self.open != 0 {
            self.open = 0;
            self.redraw();
            return true;
        }
        let step = if delta > 0 { -1 } else { 1 } * self.sc(60);
        let mx = self.max_scroll(self.vp);
        let ns = (self.scroll + step).clamp(0, mx);
        if ns != self.scroll {
            self.scroll = ns;
            self.layout(self.vp);
            self.redraw();
        }
        let _ = ctx;
        true
    }
}

impl VoicePage {
    fn redraw(&self) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}
