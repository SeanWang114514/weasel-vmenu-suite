// http.rs —— WinHTTP 客户端（纯 Win32 API，不引入 reqwest/ureq 之类 HTTP 依赖）。
//
// 语义对齐参考实现 D:/rime-sandbox/voice-overlay.py 里的 urllib.request 用法：
// 本地 llama-server 与云端 OpenAI 兼容端点共用这一个最小客户端，只差 url / 超时 / 认证头。
// 契约见 docs/api-contract.md。
//
// 说明（与契约注释的一处偏差，已在报告中列出）：
//   timeout_secs 在 WinHTTP 里映射为「解析/连接/发送/接收各阶段各自的上限」
//   （WinHttpSetTimeouts），与 Python urllib 的 timeout 语义一致；
//   非流式 send() 额外用整体 deadline 兜底；send_stream_lines / send_auto 的 SSE 长流
//   不设整体 deadline（否则会把合法的长 SSE 响应整段掐断）。

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY,
    WINHTTP_ACCESS_TYPE, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_CONTENT_TYPE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub timeout_secs: f64,
}
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

const UA: &str = "voice-overlay-rs/0.1";
const READ_CHUNK: usize = 8192;

// ---------------------------------------------------------------- URL 解析

struct Url {
    secure: bool,
    host: String,
    port: u16,
    /// 路径 + 查询串（WinHttpOpenRequest 的 lpszObjectName 要连查询串一起给）
    path: String,
}

/// 自己拆 http(s) URL，不依赖 WinHttpCrackUrl：
/// 只需要 scheme / host / port / path+query，且 URL 都是配置里的普通 URL。
fn parse_url(raw: &str) -> Result<Url, String> {
    let url = raw.trim();
    let lower = url.to_ascii_lowercase();
    let (secure, rest) = if lower.starts_with("https://") {
        (true, &url[8..])
    } else if lower.starts_with("http://") {
        (false, &url[7..])
    } else {
        return Err(format!("unsupported url scheme: {}", raw));
    };
    // # 之后不会发给服务端
    let rest = rest.split('#').next().unwrap_or(rest);
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(format!("url has no host: {}", raw));
    }
    // authority = host[:port]（不支持 userinfo；IPv6 字面量的方括号原样保留）
    let (host, port) = match authority.rfind(':') {
        Some(i) if i + 1 < authority.len() && authority[i + 1..].bytes().all(|b| b.is_ascii_digit()) => {
            let p: u16 = authority[i + 1..]
                .parse()
                .map_err(|_| format!("bad port in url: {}", raw))?;
            (&authority[..i], p)
        }
        _ => (authority, if secure { 443u16 } else { 80u16 }),
    };
    if host.is_empty() {
        return Err(format!("url has no host: {}", raw));
    }
    Ok(Url {
        secure,
        host: host.to_string(),
        port,
        path: path.to_string(),
    })
}

/// 本机地址不走系统代理：mistake 的代理（Clash 之类）会拦到 127.0.0.1，
/// 而且自动代理探测会拖慢 0.5s 的 /health 探测。Python urllib 同样绕过本地地址。
fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host.eq_ignore_ascii_case("[::1]")
        || host.starts_with("127.")
}

/// PCWSTR 用的 UTF-16 缓冲：必须带结尾 NUL。
fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// 原样 UTF-16（不带 NUL）：WinHttpSendRequest 用 slice.len() 当 dwHeadersLength，
/// 尾部若多一个 NUL 会被当成 header 字节发出去。
fn wide_raw(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn win_err(what: &str) -> String {
    format!("{} failed ({})", what, windows::core::Error::from_win32())
}

/// WinHTTP 的超时类错误（ERROR_WINHTTP_TIMEOUT = 0x80072EE2）统一成和
/// Python urllib 的 timeout 语义一致的文本，方便上层日志区分「超时」与「真失败」。
fn stage_err(e: &windows::core::Error, what: &str, timeout_secs: f64) -> String {
    let code = e.code().0 as u32;
    if code == 0x8007_2EE2 {
        format!("timeout after {:.1}s", timeout_secs)
    } else {
        format!("{} failed ({})", what, e)
    }
}

/// WinHTTP 句柄的 RAII 守卫：任何提前 return 都不会漏句柄
/// （WinHttpCloseHandle 对请求在未读完时关闭 = 中止连接，正是「回调说停就停」需要的）。
struct Guard(*mut c_void);
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

unsafe fn query_content_type(request: *mut c_void) -> String {
    let mut len: u32 = 0;
    let _ = WinHttpQueryHeaders(
        request,
        WINHTTP_QUERY_CONTENT_TYPE,
        PCWSTR::null(),
        None,
        &mut len,
        std::ptr::null_mut(),
    );
    if len == 0 {
        return String::new();
    }
    // 按 MSDN：查询字符串型 header 时 lpdwBufferLength 单位是字节，含结尾 NUL。
    let mut buf = vec![0u16; (len as usize) / 2 + 2];
    let mut len2 = (buf.len() * 2) as u32;
    if WinHttpQueryHeaders(
        request,
        WINHTTP_QUERY_CONTENT_TYPE,
        PCWSTR::null(),
        Some(buf.as_mut_ptr() as *mut c_void),
        &mut len2,
        std::ptr::null_mut(),
    )
    .is_err()
    {
        return String::new();
    }
    let chars = ((len2 as usize) / 2).min(buf.len());
    String::from_utf16_lossy(&buf[..chars])
        .trim_end_matches('\0')
        .to_string()
}

// ---------------------------------------------------------------- 核心收发

/// 打开连接 → 发请求 → 收响应头 → 把正文按块交给 feed。
/// feed 每块收到 (状态码, Content-Type, 字节)；返回 false 立即停止读取。
fn execute(
    req: &Request,
    feed: &mut dyn FnMut(u16, &str, &[u8]) -> bool,
) -> Result<(u16, String), String> {
    let url = parse_url(&req.url)?;
    unsafe {
        let agent = wide(UA);
        // https 用系统 TLS 栈（WinHTTP 自带），不需要自己配证书
        let access: WINHTTP_ACCESS_TYPE = if is_loopback(&url.host) {
            WINHTTP_ACCESS_TYPE_NO_PROXY
        } else {
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
        };
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            access,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err(win_err("WinHttpOpen"));
        }
        let session = Guard(session);

        let ms = (req.timeout_secs.max(0.001) * 1000.0).min(i32::MAX as f64) as i32;
        let _ = WinHttpSetTimeouts(session.0, ms, ms, ms, ms);

        let host = wide(&url.host);
        let conn = WinHttpConnect(session.0, PCWSTR(host.as_ptr()), url.port, 0);
        if conn.is_null() {
            return Err(win_err("WinHttpConnect"));
        }
        let conn = Guard(conn);

        let verb = wide(req.method);
        let path = wide(&url.path);
        let flags = if url.secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = WinHttpOpenRequest(
            conn.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if request.is_null() {
            return Err(win_err("WinHttpOpenRequest"));
        }
        let request = Guard(request);

        // 自定义 header：Host / Content-Length 一律交给 WinHTTP 自己补
        let mut hdr_text = String::new();
        for (k, v) in &req.headers {
            hdr_text.push_str(k);
            hdr_text.push_str(": ");
            hdr_text.push_str(v);
            hdr_text.push_str("\r\n");
        }
        let hdr: Option<Vec<u16>> = if hdr_text.is_empty() {
            None
        } else {
            Some(wide_raw(&hdr_text))
        };
        let body_len = req.body.len().min(u32::MAX as usize) as u32;
        let body_ptr: Option<*const c_void> = if req.body.is_empty() {
            None
        } else {
            Some(req.body.as_ptr() as *const c_void)
        };
        WinHttpSendRequest(request.0, hdr.as_deref(), body_ptr, body_len, body_len, 0)
            .map_err(|e| stage_err(&e, "WinHttpSendRequest", req.timeout_secs))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| stage_err(&e, "WinHttpReceiveResponse", req.timeout_secs))?;

        let mut code: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut code as *mut u32 as *mut c_void),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|_| win_err("WinHttpQueryHeaders(status)"))?;
        let status = code.min(u16::MAX as u32) as u16;
        let ctype = query_content_type(request.0);

        let mut buf = vec![0u8; READ_CHUNK];
        loop {
            // 必须先问「有多少字节可读」再按这个量读：
            // WinHttpReadData 若直接给一个大缓冲区，会一直阻塞到缓冲区填满或响应结束，
            // SSE 就会整段攒到最后才交出来（实测 0.3s 一条的流会 1.2s 后一次性到达）。
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(request.0, &mut avail)
                .map_err(|e| stage_err(&e, "WinHttpQueryDataAvailable", req.timeout_secs))?;
            if avail == 0 {
                break; // 正文结束
            }
            let want = (avail as usize).min(READ_CHUNK);
            let mut read: u32 = 0;
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr() as *mut c_void,
                want as u32,
                &mut read,
            )
            .map_err(|e| stage_err(&e, "WinHttpReadData", req.timeout_secs))?;
            if read == 0 {
                break; // 正文结束
            }
            if !feed(status, &ctype, &buf[..read as usize]) {
                break; // 消费方要求停止：不读完，直接关句柄
            }
        }
        Ok((status, ctype))
    }
}

// ---------------------------------------------------------------- 行切分

fn decode_line(bytes: &[u8]) -> String {
    // 等价 Python: raw.decode("utf-8-sig").rstrip("\r\n")
    let s = String::from_utf8_lossy(bytes);
    s.trim_end_matches(['\r', '\n']).to_string()
}

/// 按 \n 增量切行（CR 去掉），UTF-8 非法字节用替换字符（等价 errors="replace"）。
struct Lines<'a> {
    pending: Vec<u8>,
    bom_done: bool,
    on_line: &'a mut dyn FnMut(&str) -> bool,
    stopped: bool,
}

impl<'a> Lines<'a> {
    fn new(on_line: &'a mut dyn FnMut(&str) -> bool) -> Self {
        Lines {
            pending: Vec::new(),
            bom_done: false,
            on_line,
            stopped: false,
        }
    }

    fn feed(&mut self, chunk: &[u8]) -> bool {
        if self.stopped {
            return false;
        }
        self.pending.extend_from_slice(chunk);
        // 流开头若是 UTF-8 BOM 就丢掉（Python 每行 decode("utf-8-sig") 的等价物）
        if !self.bom_done && self.pending.len() >= 3 {
            if self.pending.starts_with(&[0xEF, 0xBB, 0xBF]) {
                self.pending.drain(..3);
            }
            self.bom_done = true;
        }
        let mut start = 0usize;
        loop {
            let Some(pos) = self.pending[start..].iter().position(|&b| b == b'\n') else {
                break;
            };
            let end = start + pos;
            let line = decode_line(&self.pending[start..end]);
            start = end + 1;
            if !(self.on_line)(&line) {
                self.stopped = true;
                if start > 0 {
                    self.pending.drain(..start);
                }
                return false;
            }
        }
        if start > 0 {
            self.pending.drain(..start);
        }
        true
    }

    /// 流结束：最后一段没有 \n 的行也要交出去（HTTPResponse 迭代在 EOF 同样会产出）。
    fn finish(&mut self) {
        if self.stopped || self.pending.is_empty() {
            return;
        }
        if !self.bom_done && self.pending.starts_with(&[0xEF, 0xBB, 0xBF]) {
            self.pending.drain(..3);
        }
        let line = decode_line(&self.pending);
        self.pending.clear();
        let _ = (self.on_line)(&line);
    }
}

// ---------------------------------------------------------------- 公共 API

pub fn send(req: &Request) -> Result<Response, String> {
    let deadline = Instant::now() + Duration::from_secs_f64(req.timeout_secs.max(0.001));
    let mut body: Vec<u8> = Vec::new();
    let mut timed_out = false;
    let mut result = execute(req, &mut |_s, _c, chunk| {
        if Instant::now() >= deadline {
            timed_out = true;
            return false;
        }
        body.extend_from_slice(chunk);
        true
    });
    if result.is_err() {
        // 传输层错误：区分「读取中途超时」与真正的 WinHTTP 失败
        if timed_out {
            result = Err(format!("timeout after {:.1}s", req.timeout_secs));
        }
    }
    let (status, _ctype) = result?;
    if timed_out {
        return Err(format!("timeout after {:.1}s", req.timeout_secs));
    }
    Ok(Response { status, body })
}

/// 逐行读响应体（SSE）：每读到一整行（已裁 \r）回调；回调返回 false 即停止读取并正常返回。
pub fn send_stream_lines(
    req: &Request,
    on_line: &mut dyn FnMut(&str) -> bool,
) -> Result<u16, String> {
    let mut lines = Lines::new(on_line);
    let (status, _ctype) = execute(req, &mut |_s, _c, chunk| lines.feed(chunk))?;
    lines.finish();
    Ok(status)
}

/// SSE 自动分流：响应 Content-Type 含 text/event-stream 时逐行回调（返回 false 停止读取），
/// 否则把完整正文收进 raw。返回 (状态码, Content-Type, raw 正文)；走 SSE 时 raw 为空。
///
/// MiMo 的网关可能忽略 stream=true 仍返回完整 JSON，参考实现按 Content-Type 分流后再
/// 决定读法，所以必须能在「拿到响应头之后、读完正文之前」做选择。
pub fn send_auto(
    req: &Request,
    on_line: &mut dyn FnMut(&str) -> bool,
) -> Result<(u16, String, Vec<u8>), String> {
    let mut sse: Option<bool> = None;
    let mut lines = Lines::new(on_line);
    let mut raw: Vec<u8> = Vec::new();
    let (status, ctype) = execute(req, &mut |_s, ct, chunk| {
        if sse.is_none() {
            sse = Some(ct.to_ascii_lowercase().contains("text/event-stream"));
        }
        if sse == Some(true) {
            lines.feed(chunk)
        } else {
            raw.extend_from_slice(chunk);
            true
        }
    })?;
    if sse == Some(true) {
        lines.finish();
    }
    Ok((status, ctype, raw))
}

/// multipart/form-data 组装：file（可选）先出，然后是 fields 按给定顺序，
/// 每 part 格式与参考实现 _asr_multipart 逐字节一致。
pub fn multipart(
    fields: &[(String, String)],
    file: Option<(&str, &str, &str, &[u8])>,
) -> (String, Vec<u8>) {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let boundary = format!("----dshasr{:x}", millis);
    let mut body: Vec<u8> = Vec::new();
    if let Some((name, filename, mime, bytes)) = file {
        body.extend_from_slice(
            format!(
                "--{b}\r\nContent-Disposition: form-data; name=\"{n}\"; filename=\"{f}\"\r\nContent-Type: {ct}\r\n\r\n",
                b = boundary, n = name, f = filename, ct = mime
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{b}\r\nContent-Disposition: form-data; name=\"{n}\"\r\n\r\n",
                b = boundary, n = name
            )
            .as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());
    (format!("multipart/form-data; boundary={}", boundary), body)
}
