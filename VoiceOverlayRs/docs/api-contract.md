# VoiceOverlayRs 模块 API 契约（唯一真源）

bin crate "voice-overlay"，模块文件在 src/。**公共签名不可更改**（可增加内部私有项，可增加新公共函数，但不得改已有签名/语义）。
规格来源：docs/spec-settings-hotkey.md、docs/spec-asr.md、docs/spec-ui.md。

日志统一用 `crate::log_out("...".into())` 或宏 `log!("record stop, {:.2}s", secs)`。

## log.rs（lead 已写）
```rust
pub fn init(log_path: std::path::PathBuf);
pub fn out(msg: String);
#[macro_export] macro_rules! log;   // log!("fmt {}", x) -> crate::log::out(format!(...))
```

## cfg.rs（mod-cfg 负责）
全局 RIME_DIR 由 main 用 `cfg::set_rime_dir(p)` 设定（OnceLock）。
```rust
pub fn set_rime_dir(p: std::path::PathBuf);
pub fn rime_dir() -> std::path::PathBuf;      // 未设置时退 exe 目录
pub fn settings_path() -> std::path::PathBuf; // rime_dir()/voice-settings.txt
pub fn read_raw() -> std::collections::BTreeMap<String,String>; // key=value，非法行忽略
pub fn get(key: &str) -> Option<String>;      // 取一次读盘结果（前缀精确匹配 key）
pub fn get_flag(key: &str, default: bool) -> bool;
pub fn get_float(key: &str) -> Option<f32>;
pub fn get_int(key: &str) -> Option<i64>;
/// voice-settings.txt 的 reconcile_secs：只接受 0.0..=3.0，非法/缺失 -> 0.0
pub fn reconcile_secs() -> f32;
pub fn fast_delete_enabled() -> bool;         // fast_delete 缺省 true
pub fn settings_mtime() -> Option<std::time::SystemTime>;
```

## hotkey.rs（mod-cfg 负责）
```rust
pub const DEFAULT_HOTKEY: &str = "ctrl+win";
/// 解析 "ctrl+win" 之类；Err 带人类可读原因（用于日志 "hotkey config invalid (...)"）
pub fn parse_hotkey(s: &str) -> Result<Vec<u32>, String>;
/// 规范化后显示 "Ctrl + Win"
pub fn hotkey_label(vks: &[u32]) -> String;
pub enum ChordEvent { Start, Stop, Abort(String) }
pub struct HotkeyPoller { /* private */ }
impl HotkeyPoller {
    pub fn new(spec: Result<Vec<u32>, String>) -> Self; // Err -> 用默认键并保存错误信息
    pub fn set_keys(&mut self, spec: Result<Vec<u32>, String>);
    pub fn keys(&self) -> &[u32];
    pub fn label(&self) -> String;
    /// 每 20ms 调用一次；返回需要处理的边沿事件（可能 None）
    pub fn poll(&mut self) -> Option<ChordEvent>;
    /// 录制器暂停开关：true 时清空按键状态不做检测（每轮 main 设置）
    pub fn set_paused(&mut self, paused: bool);
}
```

## audio.rs（mod-audio 负责）
16 kHz / mono / i16 输出。内部负责 WASAPI 采集 + 重采样 + 音量包络。
```rust
#[derive(Clone)] pub struct MicDevice { pub index: i64, pub name: String, pub hostapi: String }
pub fn list_devices() -> Vec<MicDevice>;          // 只列 MME / DirectSound 且 max_input_channels>0
pub fn default_device_name() -> String;
/// "索引|名字" 形式的一行，供 voice-settings.txt 的 mic_device 读回兼容
pub fn device_line(spec: &str) -> String;
pub struct AudioBuf { /* private */ }
impl AudioBuf {
    pub fn samples(&self) -> Vec<i16>;    // 当前整段（复制）
    pub fn len(&self) -> usize;           // i16 个数
    pub fn bytes(&self) -> usize;         // len*2
    pub fn seconds(&self) -> f32;         // bytes/32000
    pub fn take_level(&self) -> f32;      // 取走包络（0..1），无新数据返回 0
    pub fn truncate(&self, n: usize);
}
pub struct CaptureHandle { /* private */ }
impl CaptureHandle { pub fn stop(&self); }
/// spec 形如 "3|麦克风 (Realtek)" 或 "default"；失败 Err(人类可读原因)
pub fn start_capture(spec: &str) -> Result<(AudioBuf, CaptureHandle), String>;
pub fn probe_devices() -> Vec<(i64, String, String)>; // 自检用：索引/名字/hostapi
```

## http.rs（mod-net 负责）
基于 WinHTTP（系统 TLS 栈），不用 reqwest。
```rust
pub struct Request {
    pub method: &'static str,             // "GET" / "POST"
    pub url: String,
    pub headers: Vec<(String, String)>,   // 不含 Host/Content-Length
    pub body: Vec<u8>,
    pub timeout_secs: f64,                // 整体超时
}
pub struct Response { pub status: u16, pub body: Vec<u8> }
pub fn send(req: &Request) -> Result<Response, String>;
/// 逐行读响应体（SSE）：每读到一整行（已裁 \\r）回调；回调返回 false 即停止读取并正常返回。
pub fn send_stream_lines(req: &Request, on_line: &mut dyn FnMut(&str) -> bool) -> Result<u16, String>;
/// multipart/form-data 组装：fields 为普通文本域（按给定顺序），file 可选 (字段名, 文件名, MIME, 字节)
pub fn multipart(fields: &[(String, String)], file: Option<(&str, &str, &str, &[u8])>) -> (String, Vec<u8>);
```

## asr.rs（mod-net 负责）
```rust
#[derive(Clone)] pub struct AsrCfg {
    pub backend: String,      // "local" / "cloud"
    pub local_model: String, pub local_mmproj: String, pub llama_server: String,
    pub host: String, pub port: u16, pub device: String, pub threads: i64,
    pub cloud_url: String, pub cloud_key: String, pub cloud_model: String,
}
pub fn load_cfg() -> AsrCfg;              // 从 voice-settings.txt 读，缺省按 spec-asr
pub fn is_cloud(cfg: &AsrCfg) -> bool;    // backend=="cloud" 且 url/model 非空
/// 预热本地 llama-server（cloud 模式直接 true）。阻塞至就绪或 90s 超时。
pub fn ensure_local(cfg: &AsrCfg) -> bool;
pub fn local_alive(timeout: f64) -> bool;
/// 整段转写（cloud 或 local 按 cfg 决定）——失败 None
pub fn transcribe(cfg: &AsrCfg, wav: &[u8]) -> Option<String>;
/// 流式转写：on_partial 返回 false 时停止并返回已收部分；最终返回清洗后全文
pub fn transcribe_stream(cfg: &AsrCfg, wav: &[u8], on_partial: &mut dyn FnMut(&str) -> bool) -> Option<String>;
pub fn clean(s: &str) -> String;          // _asr_clean 等价
pub fn wav_bytes(samples: &[i16]) -> Vec<u8>;
pub fn backend_label(cfg: &AsrCfg) -> String;   // 日志用
```

## ui.rs（mod-ui 负责）
独立线程跑分层窗口 + 消息循环 + 60ms 渲染节拍。
```rust
pub enum Vis { Rec, Proc, Check, Bang, Copy }
pub struct UiOpts {
    pub force_canvas: bool,     // 忽略（Rust 版无 Tk 回退，仅日志兼容，可当作 opaque 提示）
    pub debug_opaque: bool,
    pub on_click: std::sync::mpsc::Sender<()>,
    pub ready: std::sync::mpsc::Sender<()>,
}
pub enum Cmd {
    Show { text: Option<String> },   // 显示并定位；text Some 时按文本撑宽（无文字=None）
    Hide,
    SetVis(Vis),
    SetLevel(f32),                   // 0..1 音量包络
    SetText(Option<String>),         // 提示文字（Some => 换成文字布局并撑宽）
    Toast { text: String, ms: u64 }, // = SetText + 定时隐藏
    Quit,
}
pub struct Ui { /* private */ }
pub fn start(opts: UiOpts) -> Ui;                 // 线程启动后立刻返回；ready 通道在建窗后发信号
impl Ui {
    pub fn send(&self, c: Cmd);
    /// 在 DONE 停留结束后由 main 调用隐藏（main 负责计时，UI 不自行计时）
    pub fn quit(&mut self);
    pub fn visible(&self) -> bool;                // 原子镜像，供日志
}
pub fn toast_ms(n_chars: usize, base: Option<u64>) -> u64;  // max(1600, min(1600+(n-3)*90, 5000))
```

## inject.rs（mod-inject 负责）
```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Verdict { Edit, NonEdit, Unknown }
#[derive(Clone)] pub struct FocusFacts {
    pub fg: isize, pub focus: isize, pub caret: isize,
    pub fg_cls: String, pub focus_cls: String,
    pub verdict: Verdict, pub uia_ok: bool,
    pub uia_ct: String, pub uia_name: String,
}
pub fn focus_facts() -> FocusFacts;
pub fn wants_copy(v: Verdict, uia_ok: bool) -> bool;
pub fn send_text(s: &str) -> bool;
pub fn set_clipboard_text(s: &str) -> bool;
pub fn get_clipboard_text() -> String;
pub fn wait_modifiers_up(timeout_secs: f64) -> bool;
pub fn foreground() -> isize;
pub fn send_backspaces(n: usize, budget: Option<f64>) -> bool;
pub fn stream_step(prev: &str, cur: &str, emitted: &str) -> Option<String>;
pub fn stream_round(prev: &str, cur: &str, emitted: &str) -> (String, &'static str); // ("", "deferred") 等
pub enum Plan { None(String), Keep(String), Trim { trim: usize, insert: String }, Rewrite { trim: usize, insert: String }, KeepAll }
pub fn reconcile_plan(text: &str, emitted: &str) -> Plan;
pub fn probe_focus_lines() -> Vec<String>;     // --probe-focus 的 8 行
pub fn selftest() -> bool;                      // --selftest 的纯函数+Win32 结构自检
```
