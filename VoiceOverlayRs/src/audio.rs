// 音频采集：WASAPI shared-mode 采集 -> 16 kHz / 单声道 / i16。
// 契约见 docs/api-contract.md 的 audio.rs 段；规格见 docs/spec-asr.md §1、docs/spec-settings-hotkey.md §4。
//
// 说明：Python 原版用 sounddevice/PortAudio，只允许 MME / Windows DirectSound 两个 hostapi
// （因为 WASAPI 在 16 kHz 直接报 Invalid sample rate）。Rust 版改用 WASAPI shared-mode：
// 直接以设备原生 mix format（通常 48 kHz / float32 / 双声道）打开，再自行重采样到 16 kHz。
// 设备枚举层面 WASAPI 没有 MME / DirectSound 概念，因此把每个捕获端点当成一个设备，
// hostapi 统一标 "Windows DirectSound"，以维持 voice-settings.txt 与设置面板的格式兼容。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator,
    AUDCLNT_SHAREMODE_SHARED, DEVICE_STATE_ACTIVE, MMDeviceEnumerator, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::KSDATAFORMAT_SUBTYPE_PCM;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToStringAlloc,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

// 采集参数（与 Python 原版一致）：16 kHz / 单声道 / i16
const TARGET_RATE: f64 = 16000.0;
// 低通截止频率约 7.2 kHz（ASR 只关心语音频段），31 tap windowed-sinc
const LPF_TAPS: usize = 31;
const LPF_CUTOFF_HZ: f64 = 7200.0;

// 平滑包络系数：level = level*0.7 + 0.3*mean(|s|)/32768（与 Python _audio_cb 一致）
const LEVEL_DECAY: f32 = 0.7;
const LEVEL_NEW: f32 = 0.3;

// 设备友好名的注册表值名：PKEY_Device_FriendlyName = {a45c254e-df1c-4efd-8020-67d146a850e0},14
// （WASAPI 端点属性落在 HKLM\\...\\MMDevices\\Audio\\Capture\\{endpoint-guid}\\Properties）
const FRIENDLY_NAME_VALUE: &str = "{a45c254e-df1c-4efd-8020-67d146a850e0},14";
// PKEY_Device_FriendlyName 的 PROPERTYKEY（供 OpenPropertyStore 使用）
const PKEY_DEVICE_FRIENDLY_NAME_GUID: GUID = GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0);
const PKEY_DEVICE_FRIENDLY_NAME_PID: u32 = 14;

// WASAPI 静音包标志位
const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x2;

// ---------------------------------------------------------------- 公共类型

#[derive(Clone)]
pub struct MicDevice {
    pub index: i64,
    pub name: String,
    pub hostapi: String,
}

// ---------------------------------------------------------------- AudioBuf

/// 整段录音缓冲（i16 @ 16 kHz mono）+ 平滑音量包络。
/// 内部用 Arc 共享，采集线程追加、主线程读取。
#[derive(Clone)]
pub struct AudioBuf {
    data: Arc<Mutex<Vec<i16>>>,
    level: Arc<Mutex<f32>>,
}

impl AudioBuf {
    fn new() -> Self {
        Self {
            data: Arc::new(Mutex::new(Vec::new())),
            level: Arc::new(Mutex::new(0.0)),
        }
    }

    pub fn samples(&self) -> Vec<i16> {
        self.data.lock().map(|d| d.clone()).unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.data.lock().map(|d| d.len()).unwrap_or(0)
    }

    pub fn bytes(&self) -> usize {
        self.len() * 2
    }

    pub fn seconds(&self) -> f32 {
        self.bytes() as f32 / 32000.0
    }

    /// 取走并清零平滑包络；无新数据时返回 0。
    pub fn take_level(&self) -> f32 {
        match self.level.lock() {
            Ok(mut lv) => {
                let v = *lv;
                *lv = 0.0;
                v
            }
            Err(_) => 0.0,
        }
    }

    pub fn truncate(&self, n: usize) {
        if let Ok(mut d) = self.data.lock() {
            if d.len() > n {
                d.truncate(n);
            }
        }
    }

    /// 采集线程内部使用：追加一段 i16，并按块更新平滑包络。
    fn push_samples(&self, out: &[i16]) {
        if out.is_empty() {
            return;
        }
        let mut sum: f64 = 0.0;
        for &s in out {
            sum += (s as i32).abs() as f64;
        }
        let v = (sum / out.len() as f64) / 32768.0;
        if let Ok(mut lv) = self.level.lock() {
            *lv = *lv * LEVEL_DECAY + (v as f32) * LEVEL_NEW;
        }
        if let Ok(mut d) = self.data.lock() {
            d.extend_from_slice(out);
        }
    }
}

// ---------------------------------------------------------------- CaptureHandle

/// 采集句柄；stop() 置停止标志并等待采集线程退出（退出时释放 COM）。
pub struct CaptureHandle {
    stop: Arc<AtomicBool>,
    join: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl CaptureHandle {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.join.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---------------------------------------------------------------- 设备枚举

#[derive(Clone)]
struct DevEntry {
    index: i64,
    name: String,
    device: IMMDevice,
}

/// 枚举 WASAPI 捕获端点，逐个当作一个设备（hostapi 统一标 "Windows DirectSound"）。
pub fn list_devices() -> Vec<MicDevice> {
    let mut out = Vec::new();
    unsafe {
        let needs_uninit = com_init();
        if let Ok(enumr) = create_enumerator() {
            for d in collect_devices(&enumr) {
                out.push(MicDevice {
                    index: d.index,
                    name: d.name,
                    hostapi: "Windows DirectSound".to_string(),
                });
            }
        }
        if needs_uninit {
            CoUninitialize();
        }
    }
    out
}

/// 自检用：索引 / 名字 / hostapi。
pub fn probe_devices() -> Vec<(i64, String, String)> {
    list_devices()
        .into_iter()
        .map(|d| (d.index, d.name, d.hostapi))
        .collect()
}

/// 系统默认捕获端点的友好名；取不到时退回中文占位名。
pub fn default_device_name() -> String {
    unsafe {
        let needs_uninit = com_init();
        let mut name = "系统默认设备".to_string();
        if let Ok(enumr) = create_enumerator() {
            if let Ok(dev) = enumr.GetDefaultAudioEndpoint(eCapture, eConsole) {
                let n = device_friendly_name(&dev);
                if !n.is_empty() {
                    name = n;
                }
            }
        }
        if needs_uninit {
            CoUninitialize();
        }
        name
    }
}

/// "索引|名字" 形式的一行，供 voice-settings.txt 的 mic_device 读回兼容。
/// "default"/空 -> "default"；解析不到设备 -> "default"。
pub fn device_line(spec: &str) -> String {
    let devs = list_devices();
    match parse_spec(spec) {
        Selector::Default => "default".to_string(),
        Selector::IndexName(idx, name) => devs
            .iter()
            .find(|d| d.index == idx && d.name == name)
            .or_else(|| devs.iter().find(|d| d.name == name))
            .or_else(|| devs.iter().find(|d| d.index == idx))
            .map(|d| format!("{}|{}", d.index, d.name))
            .unwrap_or_else(|| "default".to_string()),
        Selector::Name(name) => devs
            .iter()
            .find(|d| d.name == name)
            .map(|d| format!("{}|{}", d.index, d.name))
            .unwrap_or_else(|| "default".to_string()),
        Selector::Index(idx) => devs
            .iter()
            .find(|d| d.index == idx)
            .map(|d| format!("{}|{}", d.index, d.name))
            .unwrap_or_else(|| "default".to_string()),
    }
}

// ---------------------------------------------------------------- 设备解析

enum Selector {
    Default,
    Index(i64),
    Name(String),
    IndexName(i64, String),
}

/// 解析 spec："default"/空、"索引|名字"、"索引"、"名字"。
fn parse_spec(spec: &str) -> Selector {
    let s = spec.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("default") {
        return Selector::Default;
    }
    if let Some((idx_s, name_s)) = s.split_once('|') {
        if let Ok(i) = idx_s.trim().parse::<i64>() {
            return Selector::IndexName(i, flatten_ws(name_s));
        }
        // 左边不是有效索引：把整串当成名字
        return Selector::Name(flatten_ws(s));
    }
    if let Ok(i) = s.parse::<i64>() {
        return Selector::Index(i);
    }
    Selector::Name(flatten_ws(s))
}

/// 压平空白（蓝牙驱动名可能带 \r\n），与 Python " ".join(s.split()) 等价。
fn flatten_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------- COM 辅助

/// 初始化 COM（MTA）。返回 true 表示调用方需要在结束时 CoUninitialize。
/// RPC_E_CHANGED_MODE（已被其它公寓初始化）时返回 false，但仍可正常使用 COM。
fn com_init() -> bool {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    hr.is_ok()
}

unsafe fn create_enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
}

unsafe fn collect_devices(enumr: &IMMDeviceEnumerator) -> Vec<DevEntry> {
    let mut out = Vec::new();
    let coll = match enumr.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) {
        Ok(c) => c,
        Err(e) => {
            log!("query_devices failed: {}", e);
            return out;
        }
    };
    let count = coll.GetCount().unwrap_or(0);
    for i in 0..count {
        if let Ok(dev) = coll.Item(i) {
            let mut name = device_friendly_name(&dev);
            if name.is_empty() {
                // 取不到友好名时用序号占位，保证名字非空且唯一
                name = format!("麦克风 {}", i);
            }
            out.push(DevEntry {
                index: i as i64,
                name,
                device: dev,
            });
        }
    }
    out
}

/// 读设备友好名（PKEY_Device_FriendlyName），失败返回空串。
///
/// 首选 IMMDevice::OpenPropertyStore；个别虚拟声卡取不到时，退回端口 id 里的 GUID
/// 去读 MMDevices 注册表（Windows 10/11 稳定可用）。
unsafe fn device_friendly_name(dev: &IMMDevice) -> String {
    // 首选官方属性存储
    if let Some(n) = friendly_name_from_property_store(dev) {
        if !n.is_empty() {
            return n;
        }
    }
    // 兜底：个别虚拟声卡属性存储取不到，改读 MMDevices 注册表
    let mut endpoint_guid: Option<String> = None;
    if let Ok(pw) = dev.GetId() {
        if let Ok(id) = pw.to_string() {
            endpoint_guid = endpoint_guid_from_id(&id);
        }
        CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
    }
    match endpoint_guid {
        Some(g) => read_friendly_name_from_registry(&g)
            .map(|s| flatten_ws(&s))
            .unwrap_or_default(),
        None => String::new(),
    }
}

/// 通过 IMMDevice::OpenPropertyStore 读 PKEY_Device_FriendlyName（失败返回 None）。
unsafe fn friendly_name_from_property_store(dev: &IMMDevice) -> Option<String> {
    let key = PROPERTYKEY {
        fmtid: PKEY_DEVICE_FRIENDLY_NAME_GUID,
        pid: PKEY_DEVICE_FRIENDLY_NAME_PID,
    };
    let store = dev.OpenPropertyStore(STGM_READ).ok()?;
    let mut pv = store.GetValue(&key).ok()?;
    let mut name = String::new();
    if let Ok(pw) = PropVariantToStringAlloc(&pv) {
        if let Ok(s) = pw.to_string() {
            name = flatten_ws(&s);
        }
        CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
    }
    let _ = PropVariantClear(&mut pv);
    Some(name)
}

/// 从端点 id（形如 "{0.0.1.00000000}.{18a3c6c7-...}"）里取出端点 GUID。
fn endpoint_guid_from_id(id: &str) -> Option<String> {
    let l = id.rfind('{')?;
    let r = id.rfind('}')?;
    if r > l + 1 {
        Some(id[l + 1..r].to_string())
    } else {
        None
    }
}

/// 读 HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture\{guid}\Properties
/// 下的 PKEY_Device_FriendlyName 值（REG_SZ）。
unsafe fn read_friendly_name_from_registry(guid: &str) -> Option<String> {
    let subkey = format!(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\MMDevices\\Audio\\Capture\\{{{}}}\\Properties",
        guid
    );
    let mut sub_w: Vec<u16> = subkey.encode_utf16().collect();
    sub_w.push(0);
    let mut val_w: Vec<u16> = FRIENDLY_NAME_VALUE.encode_utf16().collect();
    val_w.push(0);

    let mut buf = vec![0u16; 1024];
    let mut size: u32 = (buf.len() * 2) as u32;
    let rc = RegGetValueW(
        HKEY_LOCAL_MACHINE,
        PCWSTR(sub_w.as_ptr()),
        PCWSTR(val_w.as_ptr()),
        RRF_RT_REG_SZ,
        None,
        Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
        Some(&mut size),
    );
    if rc.0 != 0 {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if n == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n]))
}

// ---------------------------------------------------------------- 启动采集

/// spec 形如 "3|麦克风 (Realtek)"、"3"、"名字" 或 "default"。
/// 解析优先级：索引+名字 -> 名字首条 -> 索引 -> 系统默认；失败返回可读原因。
pub fn start_capture(spec: &str) -> Result<(AudioBuf, CaptureHandle), String> {
    let buf = AudioBuf::new();
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<Result<(), String>>();

    let buf_thread = buf.clone();
    let stop_thread = stop.clone();
    let spec_owned = spec.to_string();

    let handle = std::thread::Builder::new()
        .name("wasapi-capture".to_string())
        .spawn(move || {
            run_capture(&spec_owned, buf_thread, stop_thread, tx);
        })
        .map_err(|e| format!("spawn capture thread failed: {e}"))?;

    match rx.recv() {
        Ok(Ok(())) => Ok((
            buf,
            CaptureHandle {
                stop,
                join: Mutex::new(Some(handle)),
            },
        )),
        Ok(Err(e)) => {
            let _ = handle.join();
            Err(e)
        }
        Err(_) => {
            let _ = handle.join();
            Err("capture thread exited before start".to_string())
        }
    }
}

struct CaptureSession {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    info: FmtInfo,
    fs_in: f64,
}

fn run_capture(spec: &str, buf: AudioBuf, stop: Arc<AtomicBool>, tx: mpsc::Sender<Result<(), String>>) {
    unsafe {
        let needs_uninit = com_init();

        let opened = open_capture(spec).and_then(|sess| {
            sess.client
                .Start()
                .map_err(|e| format!("mic start failed: {e}"))
                .map(|_| sess)
        });

        let sess = match opened {
            Ok(s) => s,
            Err(e) => {
                let _ = tx.send(Err(e));
                if needs_uninit {
                    CoUninitialize();
                }
                return;
            }
        };

        // 通知 start_capture 已成功打开
        let _ = tx.send(Ok(()));

        let mut resampler = Resampler::new(sess.fs_in);
        let mut dead = false;

        'outer: loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            loop {
                match sess.capture.GetNextPacketSize() {
                    Ok(0) => break,
                    Ok(_) => {
                        let mut ptr: *mut u8 = std::ptr::null_mut();
                        let mut frames: u32 = 0;
                        let mut flags: u32 = 0;
                        match sess
                            .capture
                            .GetBuffer(&mut ptr, &mut frames, &mut flags, None, None)
                        {
                            Ok(()) => {
                                if frames > 0 {
                                    let mono = if (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 {
                                        vec![0f32; frames as usize]
                                    } else {
                                        read_mono(ptr, frames as usize, &sess.info)
                                    };
                                    let out = resampler.push(&mono);
                                    if !out.is_empty() {
                                        buf.push_samples(&out);
                                    }
                                }
                                let _ = sess.capture.ReleaseBuffer(frames);
                            }
                            Err(e) => {
                                log!("mic capture read failed: {}", e);
                                dead = true;
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        log!("mic capture read failed: {}", e);
                        dead = true;
                        break;
                    }
                }
            }
            if dead {
                break 'outer;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let _ = sess.client.Stop();
        drop(sess);
        if needs_uninit {
            CoUninitialize();
        }
    }
}

unsafe fn open_capture(spec: &str) -> Result<CaptureSession, String> {
    let enumr = create_enumerator().map_err(|e| format!("create MMDeviceEnumerator failed: {e}"))?;
    let devs = collect_devices(&enumr);

    // 与 Python 一致：只有 spec 为空/default 时才用系统默认；
    // 具体设备（含解析不到的情况）失败一律返回 Err，由调用方（main）决定是否回退默认。
    match parse_spec(spec) {
        Selector::Default => {
            let dev = enumr
                .GetDefaultAudioEndpoint(eCapture, eConsole)
                .map_err(|e| format!("no default capture device: {e}"))?;
            activate(&dev).map_err(|e| format!("open capture failed on 'system default': {e}"))
        }
        sel => {
            let (dev, name) = resolve_device(&devs, sel)?;
            activate(&dev).map_err(|e| format!("open capture failed on '{}': {e}", name))
        }
    }
}

/// 在已枚举设备中按优先级解析出具体端点（索引+名字 -> 同名首条 -> 索引）。
/// 解析不到直接返回可读错误，不再回退系统默认（回退由调用方负责）。
fn resolve_device(devs: &[DevEntry], sel: Selector) -> Result<(IMMDevice, String), String> {
    match sel {
        Selector::Default => Err("internal: default should be handled by caller".to_string()),
        Selector::IndexName(idx, name) => devs
            .iter()
            .find(|d| d.index == idx && d.name == name)
            .or_else(|| devs.iter().find(|d| d.name == name))
            .or_else(|| devs.iter().find(|d| d.index == idx))
            .map(|d| (d.device.clone(), d.name.clone()))
            .ok_or_else(|| format!("device not found: '{}|{}'", idx, name)),
        Selector::Name(name) => devs
            .iter()
            .find(|d| d.name == name)
            .map(|d| (d.device.clone(), d.name.clone()))
            .ok_or_else(|| format!("device not found: '{}'", name)),
        Selector::Index(idx) => devs
            .iter()
            .find(|d| d.index == idx)
            .map(|d| (d.device.clone(), d.name.clone()))
            .ok_or_else(|| format!("device not found: '{}'", idx)),
    }
}

unsafe fn activate(dev: &IMMDevice) -> Result<CaptureSession, String> {
    let client: IAudioClient = dev
        .Activate(CLSCTX_ALL, None)
        .map_err(|e| format!("activate IAudioClient failed: {e}"))?;
    let pfmt = client
        .GetMixFormat()
        .map_err(|e| format!("GetMixFormat failed: {e}"))?;

    let info = match FmtInfo::from_ptr(pfmt) {
        Ok(i) => i,
        Err(e) => {
            CoTaskMemFree(Some(pfmt as *const core::ffi::c_void));
            return Err(e);
        }
    };

    // shared-mode，1s 缓冲，格式即设备原生 mix format
    let hns_buffer: i64 = 10_000_000;
    let init = client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        0,
        hns_buffer,
        0,
        pfmt,
        None,
    );
    CoTaskMemFree(Some(pfmt as *const core::ffi::c_void));
    init.map_err(|e| format!("IAudioClient::Initialize failed: {e}"))?;

    let capture: IAudioCaptureClient = client
        .GetService()
        .map_err(|e| format!("GetService(IAudioCaptureClient) failed: {e}"))?;

    Ok(CaptureSession {
        client,
        capture,
        fs_in: info.rate as f64,
        info,
    })
}

// ---------------------------------------------------------------- 采样格式

#[derive(Clone, Copy, PartialEq, Eq)]
enum SampleKind {
    F32,
    F64,
    I16,
    I24,
    I32,
}

struct FmtInfo {
    channels: usize,
    rate: u32,
    kind: SampleKind,
    bytes_per_sample: usize,
    block_align: usize,
}

impl FmtInfo {
    unsafe fn from_ptr(ptr: *const WAVEFORMATEX) -> Result<FmtInfo, String> {
        let fmt = *ptr;
        let tag = fmt.wFormatTag;
        let channels = fmt.nChannels as usize;
        let rate = fmt.nSamplesPerSec;
        let block_align = fmt.nBlockAlign as usize;
        if channels == 0 || rate == 0 || block_align == 0 {
            return Err(format!(
                "invalid mix format (channels={channels}, rate={rate}, block_align={block_align})"
            ));
        }
        let mut is_float = tag == 3; // WAVE_FORMAT_IEEE_FLOAT
        if tag == 0xFFFE {
            // WAVEFORMATEXTENSIBLE 是 packed(1)，直接取 SubFormat 引用会未对齐，必须 read_unaligned
            let ext = ptr as *const WAVEFORMATEXTENSIBLE;
            let sub: GUID = std::ptr::read_unaligned(std::ptr::addr_of!((*ext).SubFormat));
            is_float = sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
        }
        let bps = block_align / channels;
        let kind = if is_float {
            match bps {
                4 => SampleKind::F32,
                8 => SampleKind::F64,
                _ => {
                    return Err(format!(
                        "unsupported float mix format (bits/sample={bps}, rate={rate}, ch={channels})"
                    ))
                }
            }
        } else {
            let _ = KSDATAFORMAT_SUBTYPE_PCM; // 明确这是整数 PCM 分支
            match bps {
                2 => SampleKind::I16,
                3 => SampleKind::I24,
                4 => SampleKind::I32,
                _ => {
                    return Err(format!(
                        "unsupported PCM mix format (bits/sample={bps}, rate={rate}, ch={channels})"
                    ))
                }
            }
        };
        Ok(FmtInfo {
            channels,
            rate,
            kind,
            bytes_per_sample: bps,
            block_align,
        })
    }
}

/// 把一段原始混音缓冲按声道平均成 mono f32（归一化到 [-1,1]）。
unsafe fn read_mono(ptr: *const u8, frames: usize, info: &FmtInfo) -> Vec<f32> {
    let ch = info.channels;
    let bps = info.bytes_per_sample;
    let ba = info.block_align;
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let base = f * ba;
        let mut acc: f64 = 0.0;
        for c in 0..ch {
            let off = base + c * bps;
            acc += read_sample(ptr.add(off), info.kind);
        }
        out.push((acc / ch as f64) as f32);
    }
    out
}

unsafe fn read_sample(p: *const u8, kind: SampleKind) -> f64 {
    match kind {
        SampleKind::F32 => std::ptr::read_unaligned(p as *const f32) as f64,
        SampleKind::F64 => std::ptr::read_unaligned(p as *const f64),
        SampleKind::I16 => std::ptr::read_unaligned(p as *const i16) as f64 / 32768.0,
        SampleKind::I32 => std::ptr::read_unaligned(p as *const i32) as f64 / 2147483648.0,
        SampleKind::I24 => {
            let b0 = *p as i32;
            let b1 = *p.add(1) as i32;
            let b2 = *p.add(2) as i32;
            let v = b0 | (b1 << 8) | (b2 << 16);
            let v = (v << 8) >> 8; // 符号扩展 24 -> 32
            v as f64 / 8388608.0
        }
    }
}

// ---------------------------------------------------------------- 重采样

/// 流式重采样器：native rate mono f32 -> 16 kHz。
/// 先做 31-tap windowed-sinc 低通（截止 ~7.2 kHz），再线性插值到 16 kHz。
struct Resampler {
    step: f64,
    taps: Vec<f32>,
    half: usize,
    // 输入样本（native rate），in_base = in_buf[0] 的绝对索引
    in_buf: Vec<f32>,
    in_base: u64,
    total_in: u64,
    // 低通后的样本，filt_base = filt[0] 的绝对索引
    filt: Vec<f32>,
    filt_base: u64,
    total_filt: u64,
    // 下一个输出样本在 filt 坐标系中的位置（可能是小数）
    next_pos: f64,
}

impl Resampler {
    fn new(fs_in: f64) -> Self {
        let fc = LPF_CUTOFF_HZ.min(fs_in * 0.45);
        let taps = design_lowpass(LPF_TAPS, fc / (fs_in / 2.0));
        let half = taps.len() / 2;
        Self {
            step: fs_in / TARGET_RATE,
            taps,
            half,
            in_buf: Vec::new(),
            in_base: 0,
            total_in: 0,
            filt: Vec::new(),
            filt_base: half as u64,
            total_filt: half as u64,
            next_pos: half as f64,
        }
    }

    fn push(&mut self, mono: &[f32]) -> Vec<i16> {
        if mono.is_empty() {
            return Vec::new();
        }
        self.in_buf.extend_from_slice(mono);
        self.total_in += mono.len() as u64;

        // 1) FIR 低通（因果，延迟 half 个样本）
        let taps_len = self.taps.len() as u64;
        let half = self.half as u64;
        while self.total_filt + half + 1 <= self.total_in {
            let p = self.total_filt; // 该输出对应的输入绝对中心索引
            let start_abs = p - half;
            if start_abs < self.in_base {
                break; // 不应发生（已 drain 保守保留）
            }
            let li = (start_abs - self.in_base) as usize;
            if li + taps_len as usize > self.in_buf.len() {
                break;
            }
            let mut acc = 0f32;
            for k in 0..self.taps.len() {
                acc += self.taps[k] * self.in_buf[li + k];
            }
            self.filt.push(acc);
            self.total_filt += 1;
        }

        // 2) 线性插值到 16 kHz
        let avail_end = self.filt_base + self.filt.len() as u64;
        let mut out: Vec<i16> = Vec::new();
        loop {
            let i0 = self.next_pos.floor();
            if i0 < 0.0 {
                break;
            }
            let i0u = i0 as u64;
            if i0u + 1 >= avail_end {
                break;
            }
            let frac = (self.next_pos - i0) as f32;
            let a = self.filt[(i0u - self.filt_base) as usize];
            let b = self.filt[(i0u + 1 - self.filt_base) as usize];
            let v = a + (b - a) * frac;
            let s = (v * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
            out.push(s);
            self.next_pos += self.step;
        }

        // 3) 丢弃已消费的数据，保持内存有界
        // 输入侧：还需要从 (total_filt - half) 起的样本算下一次 FIR
        let keep_in = self.total_filt.saturating_sub(half);
        if keep_in > self.in_base {
            let drop = (keep_in - self.in_base) as usize;
            if drop <= self.in_buf.len() {
                self.in_buf.drain(0..drop);
                self.in_base = keep_in;
            } else {
                self.in_buf.clear();
                self.in_base = self.total_in;
            }
        }
        // filtered 侧：next_pos 之前的不再需要
        let keep_f = self.next_pos.floor().max(0.0) as u64;
        if keep_f > self.filt_base {
            let drop = (keep_f - self.filt_base) as usize;
            if drop <= self.filt.len() {
                self.filt.drain(0..drop);
                self.filt_base = keep_f;
            } else {
                self.filt.clear();
                self.filt_base = avail_end;
            }
        }

        out
    }
}

/// 31-tap windowed-sinc 低通设计（Hamming 窗），归一化到直流增益 1。
/// fc_norm = 截止频率 / (fs/2)。
fn design_lowpass(n: usize, fc_norm: f64) -> Vec<f32> {
    let mut h = vec![0f64; n];
    let half = (n as f64 - 1.0) / 2.0;
    let mut sum = 0.0;
    for i in 0..n {
        let x = i as f64 - half;
        let sinc = if x.abs() < 1e-9 {
            1.0
        } else {
            let a = std::f64::consts::PI * fc_norm * x;
            a.sin() / a
        };
        let w = 0.54 - 0.46 * ((2.0 * std::f64::consts::PI * i as f64) / (n as f64 - 1.0)).cos();
        let v = fc_norm * sinc * w;
        h[i] = v;
        sum += v;
    }
    if sum.abs() > 1e-12 {
        for v in &mut h {
            *v /= sum;
        }
    }
    h.into_iter().map(|v| v as f32).collect()
}
