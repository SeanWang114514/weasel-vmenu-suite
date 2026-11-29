# spec-asr —— 音频采集与 ASR 契约（Rust 重写用）

源文件：D:/rime-sandbox/voice-overlay.py（4368 行，UTF-8）
本文件只覆盖「麦克风采集 → WAV → 本地 llama-server / 云端 OpenAI 兼容 → 文本清洗 → 流式上屏」这一段。
上屏/注入/退格对账（send_text / send_backspaces / reconcile_plan 的 Windows 部分）由 UI 与注入模块的 spec 负责，此处只写 ASR 侧必须遵守的时序与语义。

所有行号均指上述 Python 源文件。

---

## 0. 模块边界（Rust 侧建议拆分）

| Python 符号 | 行号 | 职责 |
|---|---|---|
| SAMPLE_RATE / BLOCK / MAX_SECONDS | 149-151 | 采集参数 |
| _audio_cb | 3244-3247 | 采集回调：追加 PCM、算电平 |
| start_rec / stop_rec / abort_rec | 3249-3304 / 3391-3412 / 3414-3435 | 录音生命周期 |
| _mic_failed | 3306-3313 | 麦克风打开失败收尾 |
| _stream_loop | 3316-3378 | 按住期间的流式识别循环 |
| stream_step / stream_recover / stream_round | 1865-1884 / 1887-1910 / 1913-1927 | 流式增量纯决策 |
| _recognize / _emit_cloud_partial | 3526-3610 / 3499-3524 | 松手后最终识别 + 云端流式上屏 |
| _wav_bytes | 916-924 | WAV 封装 |
| asr_start / asr_alive / asr_device / asr_threads / gpu_available / _find_cuda_dll | 873-913 / 862-870 / 469-493 / 496-517 / 434-466 / 420-431 | 本地后端生命周期与设备探测 |
| _asr_multipart / _asr_post / _asr_clean / asr_recognize_local | 927-944 / 947-970 / 973-996 / 999-1003 | 本地 HTTP 转写 |
| _asr_is_mimo / _asr_sse_data / _asr_mimo_content / _asr_read_mimo_stream / _asr_post_mimo / asr_recognize_cloud | 1006-1018 / 1021-1034 / 1037-1042 / 1045-1071 / 1074-1133 / 1136-1180 | 云端转写（两种方言） |
| asr_recognize | 1183-1191 | 总入口（后端分流） |
| punct_to_space / punct_space_enabled | 711-731 / 380-390 | 标点转空格 |
| input_device_names / resolve_input_device / asr_input_device | 541-577 / 580-612 / 615-620 | 麦克风设备解析 |

---

## 1. 音频格式契约（硬）

常量定义在 149-164：

| 常量 | 值 | 含义 |
|---|---|---|
| SAMPLE_RATE | 16000 | 采样率 Hz，固定 16k，不可协商 |
| BLOCK | 4000 | 每次回调帧数 → 4000/16000 = 0.25 s 一块，字节数 8000 |
| TAP_MIN | 0.25 | 录音时长 < 0.25 s 视为误触，整轮丢弃（3402-3408） |
| MAX_SECONDS | 60 | 录音自动上限 60 s（3737，由 tick 每 60 ms 检查，3757） |
| ARM_DELAY | 0.15 | 长按多久算有意图（热键侧，非 ASR） |
| STREAM_MIN_AUDIO | 0.6 | 累计音频 ≥ 0.6 s 才开始流式 |

采集参数（3275-3278，失败回退 3287-3289）：

    sd.InputStream(samplerate=16000, blocksize=4000, dtype="int16",
                   channels=1, device=dev, callback=self._audio_cb)

- 单声道 / int16 / 小端 / 16 kHz，每帧 2 字节，每秒 32000 字节。
- blocksize=4000 是回调粒度，不是上屏粒度；回调里只做 self.frames.append(bytes(indata))（3245）。
- 电平：level = |indata|.mean() / 32768，再一阶平滑 level = 0.7*level + 0.3*v（3246-3247）。Rust 侧若要保持声波动画观感，平滑系数必须一致。
- 时长换算（3341、3576）：audio_len = len(raw) / 32000.0；vosk 分块 32000 字节 = 1 s（3576-3577）。
- 释放：stop_rec 里 stream.stop(); stream.close()，异常只记日志（3395-3401）。abort_rec 同样关闭（3420-3426）。
- 缓冲区上限：录音期间 frames 无上限增长，靠 MAX_SECONDS=60 兜底 → 最大 60 s × 32000 = 1,920,000 字节 PCM（WAV 1,920,044 字节）。

注意（跨平台）：Rust 必须自己决定采集后端。Python 侧唯一依赖是 sounddevice/PortAudio，且只允许 MME / Windows DirectSound 两个 hostapi（见 4.3）。WASAPI 在 16 kHz 直接报 Invalid sample rate，WDM-KS 报 Unanticipated host error（553-554），这是实测结论 —— 若 Rust 用 WASAPI/CPAL，必须验证 16 kHz 单声道共享模式能否打开，否则需在打开失败时回退，不能假设可用。

---

## 2. WAV 封装（916-924）

_wav_bytes(frames)：把 int16 块列表拼成一帧完整 WAV，用 Python wave 模块写：

- setnchannels(1) / setsampwidth(2) / setframerate(16000) / writeframes(join(frames))。
- 产出即标准 44 字节 RIFF/WAVE PCM 头：RIFF + size + WAVE + "fmt "(PCM=1, ch=1, 16000, byterate=32000, blockalign=2, bits=16) + "data" + 数据。
- 每次请求都重新封装整段已录音频（不是增量块）：_wav_bytes(self.frames)（3546-3548）与流式每轮 asr_recognize(snapshot)（3350，内部再 _wav_bytes）。
- 文件名固定 speech.wav，MIME 固定 audio/wav（941）。
- 空音频不特殊处理：0 帧时 WAV 只有 44 字节头，服务端返回空文本。

Rust 侧建议：用 hound 或手写 44 字节头（务必小端、data 长度 = 实际字节数），不要写超过实际的 RIFF 长度。

---

## 3. 本地 llama-server 生命周期

### 3.1 路径常量

- _find_llama_dir()（739-745）：依次试 RIME_LLAMA_DIR 环境变量 → <APP_DIR>\llama.cpp → D:\王修翊\llama.cpp，要求目录内存在 llama-server.exe；都不满足返回 ""。
- LLAMA_DIR（748）、LLAMA_SERVER = <LLAMA_DIR>\llama-server.exe（749）。
- ASR_MODEL（750-751）：Qwen3-ASR-0.6B-Q8_0.gguf（约 767 MB），查找目录序：RIME_VOICE_DIR 环境变量 → APP_DIR → D:\VibeCoding\输入法。
- ASR_MMPROJ（752-753）：mmproj-Qwen3-ASR-0.6B-Q8_0.gguf（音频编码器），同样的目录序。
- _find_file（134-139）：找到就用，找不到返回首选路径（让后续报错可见）。
- 网络端点（734-737）：ASR_HOST="127.0.0.1"，ASR_PORT=3966（注释：与 convert_server 5198 错开），ASR_HEALTH_URL="http://127.0.0.1:3966/health"，ASR_TRANSCRIBE_URL="http://127.0.0.1:3966/v1/audio/transcriptions"。
- 超时（754-758）：ASR_TIMEOUT=90（单次转写）、ASR_BOOT_TIMEOUT=90（等就绪，含模型加载）、ASR_CLOUD_TIMEOUT=60（云端独立，严禁复用 90）。

### 3.2 启动命令行（884-894，逐参数）

    <llama-server.exe>
      -m <ASR_MODEL>
      --mmproj <ASR_MMPROJ>
      --host 127.0.0.1
      --port 3966
      --ctx-size 4096
      -np 1
      <设备分支>
      --no-webui
      --no-warmup

设备分支：

- device == "gpu"（889-891）：-ngl 99 -t min(4, PHYS_CORES)
  - -ngl 99 = 全部层进显存；显存不足时 llama.cpp 自行留层在内存，不会启动失败（882-883）。GPU 下不加 -tb。
- 否则 CPU（892-893）：-t <asr_threads()> -tb <asr_threads()>（prompt 与 batch 线程数相同）。

进程属性（897-902）：cwd=LLAMA_DIR，stdin/stdout/stderr 全部 DEVNULL，CREATE_NO_WINDOW。spawn 异常 → 日志 asr spawn failed → 返回 False（903-905）。

### 3.3 就绪探测

- asr_alive(timeout=1.0)（862-870）：GET /health，urlopen 成功即 True；URLError/OSError → False。不解析响应体。
- asr_start(wait=90)（873-913）：
  1. 先 asr_alive(1.0) → 已活直接 True；
  2. 三个文件（server exe、model、mmproj）任一缺失 → 日志 asr skip: missing files → False（877-880）；
  3. 启动后轮询：while elapsed < 90: if asr_alive(2.0): ready; sleep(0.5)（906-911）；
  4. 超时 → 日志 asr server not ready after 90s → False。
- 预热（3185-3199 _warm_asr）：启动时若 asr_backend()=="cloud" → 不拉起本地 server（日志 asr warmup skipped: backend=cloud）；否则 asr_alive(0.5) 已活就跳过，不然 asr_start()。
- 常驻策略：server 进程从不由悬浮球主动 kill；asr_start 只在未存活时 spawn。

### 3.4 设备与线程判定

- gpu_available()（434-466）三重检查，缺一不可：
  1. PowerShell Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match 'NVIDIA' }（超时 15 s，CREATE_NO_WINDOW）拿到非空名字；
  2. %WINDIR%\System32\nvcuda.dll 存在；
  3. _find_cuda_dll()（420-431）：LLAMA_DIR 内四个 dll 全在：ggml-cuda.dll、cublas64_13.dll、cublasLt64_13.dll、cudart64_13.dll。缺任一 = CUDA 后端不可用（不是降级，是启动失败）。
  - 结果缓存在 _GPU_CACHE（417），进程内只探一次；返回 (ok, name)。
- asr_device()（469-493）：读 asr_device=；合法值 auto|cpu|gpu，非法回 auto（ASR_DEVICE_DEFAULT="auto"，416）。cpu → 直接 cpu；gpu 但探测失败 → 日志回落 cpu；auto → 有 GPU 用 gpu 否则 cpu。
- asr_threads()（496-517）：读 asr_threads=，int 且 1 <= n <= PHYS_CORES 才采用，否则 ASR_THREADS_DEFAULT=4（405）。
- PHYS_CORES（369-377）：os.cpu_count() → 有 psutil 用 cpu_count(logical=False) → 无 psutil 用 max(1, count//2) → 全失败用 4。上限按物理核，不按逻辑核（394-404 有 CPU 实测表：16 线程 59% 整机 → -t 4 24.4%）。

Rust 移植：-t 的默认值 4、上限 PHYS_CORES 必须保留（用户可写 1..物理核）；GPU 分支的 -t 4 是硬编码上限 4，不是用户配置。

---

## 4. 本地识别请求（OpenAI 兼容 /v1/audio/transcriptions）

### 4.1 请求

- URL：http://127.0.0.1:3966/v1/audio/transcriptions（737），方法 POST（959）。
- Content-Type: multipart/form-data; boundary=<boundary>（956）。
- boundary 生成："----dshasr%x" % int(time.time()*1000)（954）——毫秒时间戳十六进制，Rust 可任意唯一化。
- multipart 字段顺序固定（941-944）：
  1. file：filename speech.wav，Content-Type: audio/wav，值 = 整段 WAV 字节；
  2. model：qwen3-asr（1002，字面量，非配置）；
  3. language：zh（1002，本地路径硬编码 zh，不读 asr_language）；
  4. 结束 --<boundary>--\r\n。
- 每个 part 的格式（930-939）：--<b>\r\nContent-Disposition: form-data; name="<n>"[; filename="<f>"]\r\n[Content-Type: <ct>\r\n]\r\n<value>\r\n，全部 UTF-8 编码。
- 超时：ASR_TIMEOUT = 90 s（754）。
- 无自定义 header（本地不带 Authorization）。

### 4.2 响应

- 读全文 → UTF-8 decode（errors="replace"）→ json.loads(raw).get("text", "") or ""（961-967）。
- 只认顶层 text 字段，取不到 → ""。
- HTTP 异常（任意状态码、超时、连接失败）→ 日志 asr http error: %r → 返回 None（963-965）。
- JSON 解析失败 → 日志 asr bad response: <前 200 字符> → None（968-970）。
- None 是唯一失败信号，空串是合法结果。

### 4.3 录音前必须重新解析麦克风（热切换）

start_rec 每次录音前调 asr_input_device()（3273），它 resolve_input_device(_voice_setting("asr_input_device"))（615-620），不缓存。

- 配置值格式：索引|名字（例如 3|麦克风 (Realtek)），或字面 default（ASR_INPUT_DEVICE_DEFAULT="default"，526）。
- resolve_input_device（580-612）解析顺序：
  1. 空/default → (None, "system default")；
  2. split("|",1)，索引非法 → None + bad value；
  3. 名字先压平空白 " ".join(name.split())；
  4. 索引+名字同时命中 → 用该索引（原因：同一只实体麦在 MME 与 DirectSound 下同名出现两次，只按名字会永远命中第一条，与界面显示不一致，596-603）；
  5. 索引漂了 → 按名字找（同名取第一条）；
  6. 名字也对不上 → 按索引找；
  7. 都不行 → None（默认设备）。
- input_device_names()（541-577）过滤两条：max_input_channels > 0，且 hostapi 名字属于 {"MME", "Windows DirectSound"}（按名字匹配，不写死下标）；若一个都没有则不过滤 hostapi（570-571）。名字统一 " ".join(str(name).split()) 压平换行。
- 打开失败回退（3280-3298）：若配置了具体设备 → 用系统默认再开一次，日志 mic fallback: <desc> -> system default；默认也失败或本来就用默认 → _mic_failed()。
- 严禁在设备刷新回调里 sd._terminate()/_initialize()：PortAudio 是进程级，会干掉正在录音的 InputStream（690-696）。

设备清单文件（给设置窗口读，非 ASR 逻辑）：MIC_LIST_PATH = <RIME_DIR>\mic-devices.txt，MIC_LIST_REQUEST = <RIME_DIR>\mic-devices.refresh（681-682）；格式每行 索引|名字，首行固定 default|系统默认设备（跟随 Windows），名字里的 | 换成 /（698-702）。

---

## 5. 云端请求（两种方言，必须分开实现）

配置键（626-663，全部可选，写在 <RIME_DIR>\voice-settings.txt，Python 只读）：

| 键 | 默认 | 语义 |
|---|---|---|
| asr_backend | local（626） | 只有值为 cloud（strip+lower 后）才走云端，其余一律 local（634-638） |
| asr_base_url | https://api.xiaomimimo.com/v1（627） | 基址，读取时 rstrip("/")，端点用字符串拼接（641-644） |
| asr_api_key | 空 | 明文；只进 Authorization 头，绝不进日志（647-653） |
| asr_model | 空 | 空 = 云端直接失败并日志 asr cloud: asr_model empty -> skip（1150-1152） |
| asr_language | zh（628） | 仅标准方言用（661-663） |

认证（1155-1159）：有 key → Authorization: Bearer <key>；无 key → 不带该头，日志 asr cloud: asr_api_key empty, request without Authorization（自建服务常不校验）。

WAV：两条方言都是先 _wav_bytes(frames)（1160），超时统一 ASR_CLOUD_TIMEOUT = 60（1171/1176）。

### 5.1 方言判定（1006-1018）

_asr_is_mimo(base_url, model)："xiaomimimo" in base_url.lower() 或 model.lower().startswith("mimo-") → MiMo；否则标准 OpenAI 兼容。

### 5.2 标准方言：POST {base_url}/audio/transcriptions

- Body：与本地完全同一套 multipart（_asr_multipart），字段 file/model/language，filename speech.wav，audio/wav。
- model = asr_model()，language = asr_language()（1175-1177）。
- Header：Content-Type: multipart/form-data; boundary=... + Authorization（可选）。
- 超时 60 s。
- 响应：顶层 text 字段（与本地同代码路径）。
- 失败（任意 HTTP/JSON/超时）→ 日志 asr cloud http error / asr cloud bad response → None。

### 5.3 MiMo 方言：POST {base_url}/chat/completions（1074-1133）

请求体（1091-1104，逐字段）：

    {
      "model": "<asr_model>",
      "messages": [{"role":"user","content":[
          {"type":"input_audio",
           "input_audio":{"data":"<base64(wav)>","format":"wav"}}]}],
      "max_tokens": 100
    }

硬约束（1085-1087 实测）：

- 只能有一个 input_audio 块，多塞任何 text part 会被 400 ASR request must not include text parts；
- format 必填，否则 400 format is required when data is bare base64；
- data = 标准 base64（无 data URL 前缀）的 WAV 字节（1096）；
- max_tokens 固定 100。

Header：

- 恒有 Content-Type: application/json（1105）；
- 只有当 on_partial 存在（= 需要流式）时才加 stream: true（1102-1103）和 Accept: text/event-stream（1106-1107）。

响应分流（1112-1133）：

- 若请求了流式，且响应 Content-Type 含 text/event-stream → 走 SSE；否则读全文当完整 JSON 解析（网关忽略 stream=true 的兼容路径，1116-1117，不重传音频）。
- 非流式 JSON：choices[0].message.content → _asr_mimo_content → .strip()（1128-1133）。
- _asr_mimo_content（1037-1042）：content 是 list 时 "".join(p["text"] for p in content if dict)，否则 content or ""。
- 缺 choices[0].message → 日志 asr mimo unexpected body: <前 200> → None。
- HTTPError 要 e.close() 再记日志（1119-1121）。

### 5.4 MiMo SSE 解析（1021-1071）

_asr_sse_data(response)（1021-1034）——逐行增量读取，不等整个响应结束：

1. 按 \n 迭代原始字节行；
2. line = raw.decode("utf-8-sig").rstrip("\r\n")；
3. 空行 = 事件边界：若已累积 data 行则 yield "\n".join(lines) 并清空；
4. line.startswith("data:") → 取 line[5:]，若首字符是单个空格则去掉；
5. 流结束时若仍有累积行，再 yield 一次。

_asr_read_mimo_stream(response, on_partial, tag)（1045-1071）：

- 遍历事件：
  - event.strip() == "[DONE]" → 返回已累积文本（strip）；
  - json.loads(event)；若 data.get("error") → 抛异常；
  - choices 为空（usage / 心跳）→ 跳过；
  - delta = _asr_mimo_content((choices[0].get("delta") or {}).get("content"))；
  - 有 delta → 追加到 parts，然后 on_partial("".join(parts))；
    - 回调返回 False = 消费方要求停止：记日志 stream stopped by consumer，立即返回当前累积文本（不再读完流）；
  - choices[0].finish_reason is not None → 返回累积文本；
  - 生成器正常结束但没遇到 [DONE]/finish_reason → 抛 ASR stream ended without a completion marker；
- 任何异常：日志 <tag> stream error (<ExceptionType>); keeping N received chars，
  - 有已收字符 → 保留已收文本（不重试、不重传音频）；
  - 一个字符都没有 → None。

on_partial 的上游语义（1162-1169 + 3526-3538）：

- partial(raw) 先做提示词回声缓冲：low = raw.strip().lower()，若 low 是 "transcribe audio to text" / "perform asr" / "transcribe audio" / "audio to text" 之一的前缀 → 返回 True 但不上屏（避免把 Tran 这类半截英文打进输入框）；
- 否则 return on_partial(_asr_clean(raw)) —— partial 与最终结果都过 _asr_clean；
- 下游 _emit_cloud_partial（3499-3524）返回 False 表示停止消费（modifiers 还在按 / 轮次变了 / 焦点变了）。

---

## 6. 文本清洗 _asr_clean（973-996，本地/云端共用，必须一字不差）

顺序固定：

1. 若含 "<asr_text>" → 取第一个出现之后的部分（984-985，回包形如 language Chinese<asr_text>今天天气真好。）；
2. 删掉所有 "</asr_text>"，strip()（986）；
3. 提示词回声过滤：小写化后若包含 "transcribe audio to text" / "perform asr" / "transcribe audio" / "audio to text" 任一 → 日志 asr prompt echo filtered: <前60> → 返回空串（988-992）。绝不把这段英文上屏；
4. 若 punct_to_space 开关为开 → punct_to_space(text)（994-995）。

punct_space_enabled()（380-390）：读 voice-settings.txt 的 punct_to_space，值属于 1|true|on|yes → 开；文件缺失或字段缺失 → 默认开。

punct_to_space(text)（711-731）：

- 逐字符：unicodedata.category(ch).startswith("P") 的字符换成空格；
- 例外：. 或 , 且前后都是数字（text[i-1].isdigit() and text[i+1].isdigit()）→ 保留（3.14 / 1,000）；
- 之后 re.sub(r" {2,}", " ", s) 合并连续空格，再 strip()。
- 幂等：结果里已无标点，再跑一遍不变（断言在 4078）。

Rust 注意：unicodedata.category 的 P* 分类需用 unicode-general-category 之类库复刻，不能只判 ASCII 标点（中文全角标点必须被替换）。

---

## 7. 流式 / 分段策略（时序是硬契约）

### 7.1 本地：按住期间反复整段转写

_stream_loop(gen)（3316-3378），每 0.05 s 轮询一次：

前置跳过：

- asr_backend()=="cloud" → 直接返回，日志 recording partials disabled: cloud streams after release（3317-3320）；
- copy_only（焦点不在输入框）→ 直接返回，日志 stream disabled: focus is not an edit box（3321-3325）。

每轮：

1. sleep(0.05)；检查 stream_halt 或 gen != rec_gen → 退出（3330-3332）；
2. asr_alive(0.3) 为假 → continue（server 还没起，3333-3334）；
3. snapshot = list(self.frames)（录音线程仍在追加，先快照，3335）；
4. raw = join(snapshot)；len(raw) == last_bytes → continue（无新音频，不重复识别，3339-3340）；
5. audio_len = len(raw)/32000；< STREAM_MIN_AUDIO(0.6) → continue（3342-3343）；
6. 发车间隔：interval = min(1.0, max(0.4, audio_len*0.08))（3345-3346），now - last_run < interval → continue；
7. partial = asr_recognize(snapshot) —— 整段音频重新 POST 一次（不是增量块！），无 on_partial（本地不做 SSE）；
8. 识别期间可能松手：再查 halt/gen，变了就退出，交给最终识别（3351-3353）；
9. partial is None → 日志 stream: asr failed, streaming stops → 线程结束（降级 vosk 只做最终，3354-3356）；
10. delta, mode = stream_round(prev, partial, emitted)，prev = partial（3357-3358）；
11. delta is None（deferred）→ 日志 stream revise deferred (emitted=X, partial=Y) → continue（3359-3364）；
12. len(delta) < STREAM_MIN_DELTA(1) → continue（3368-3369）；
13. 前台窗口变了（get_foreground_hwnd() != target_hwnd）→ stream_halt=True，日志 stream stop: focus changed，return（3370-3374）；
14. send_text(delta)（除非 no_send），emitted += delta，日志 stream +N chars (total M)（3375-3378）。

时间轴（注释 157-163 的调优结论）：首字 ≈ 0.6 s 音频 + 间隔；长音频降频至封顶 1.0 s。

### 7.2 增量决策（纯函数，必须逐字复刻）

stream_step(prev, cur, emitted)（1865-1884）：

- prev 为空（首轮）→ 返回 "" → 只播种不上屏（首轮最易被改写，1869-1870）；
- 取 prev/cur 的公共前缀 stable；
- stable.startswith(emitted) → 返回 stable[len(emitted):]；
- 否则 → None。

stream_recover(partial, emitted)（1887-1910）：

- not emitted or not partial or len(partial) <= len(emitted) → None；
- overlap = min(len(emitted), len(partial))；bad = 重叠区间内不相等字符数；
- bad > max(4, len(emitted)//3) → None（大幅改写，冻结等最终对账）；
- 否则返回 partial[len(emitted):]（前向续发，按住期间不退格）。

stream_round(prev, partial, emitted)（1913-1927）：先 stream_step → 命中返回 (delta,"stable")；否则 stream_recover → 命中 (delta,"forward")，None → (None,"deferred")。

### 7.3 云端：松手后才上传一次，SSE 边收边上屏

- 录音期间完全没有 partial 请求（3317-3320；_recognize 3554-3567 只消费 SSE）。
- 松手 → _recognize（3526）→ 若 cloud and not copy_only，asr_recognize(frames, on_partial=partial)；copy_only 时不传 on_partial（3545-3548）。
- partial(value) 包装（3533-3538）：_emit_cloud_partial 返回 False → 置 stream_stopped=True 并回 False 让 SSE 停止。
- _emit_cloud_partial(text, gen)（3499-3524）规则：
  1. gen != rec_gen 或 state != PROC → False（停）；
  2. copy_only 或 not text.startswith(emitted) → True（跳过，改写留给最终对账；复制模式只收全文）；
  3. delta = text[len(emitted):]；空 → True；
  4. 修饰键还按着（wait_modifiers_up() 假）→ 日志 cloud stream stopped: modifiers still held → False；
  5. 再查 gen/state/焦点；变了 → False；
  6. send_text(delta) 失败 → copy_only = True（SendInput 部分投递无法安全重发，最终改剪贴板兜底）→ True；
  7. emitted += delta，日志 cloud stream +N chars → True。
- 流式被停后：_recognize 清 emitted，只投一条 {"display": text or "", "send": "", "kept": 0}，不补发尾巴、不再启动第二轮识别（3560-3567）。

### 7.4 松手与最终文本

stop_rec（3391-3412）：

1. 置 stream_halt=True（闸门，线程看到即退）；
2. 关流；
3. dur < TAP_MIN(0.25) → 日志 record discarded (too short: X.XXs)，清空 frames，回到 HIDDEN，不识别；
4. 否则 state=PROC，起线程 _recognize。

_recognize（3526-3610）：

1. 取 data = b"".join(self.frames)，记 gen；
2. 云端：无前置 asr_alive 检查（否则云端永远跳过，3539-3544）；本地：仅当 asr_alive(0.5) 才试；
3. 成功 → backend = "cloud-asr" | "qwen3-asr"；
4. text is None → 降级 vosk（3568-3584）：model_evt.wait(10) 等模型（未就绪日志 model not ready），KaldiRecognizer(model, 16000)，按 32000 字节块 AcceptWaveform，FinalResult().get("text","")，删空格 + strip，backend="vosk"，再按 punct_to_space 开关处理；
5. copy_only → 整段进剪贴板（set_clipboard_text），投 result 带 "copy": copied，一个字都不注入（3587-3595）；
6. 否则 _reconcile(text) 与已流式上屏的 emitted 对账，只补发增量（详见上屏 spec，3449-3497）；
7. 最终为空但流式有字 → kept = len(emitted)，保留已上屏文字（3599-3605）。

日志必打：backend=<名字> chars=<N>（3585-3586）。

---

## 8. 失败与降级矩阵（全部为硬行为）

| 场景 | 行为 |
|---|---|
| 缺 llama-server.exe / model / mmproj | asr_start 日志 asr skip: missing files 返回 False；asr_alive 永远假 → 最终走 vosk |
| llama-server 启动失败/90 s 未就绪 | 日志 asr spawn failed / asr server not ready after 90s；返回 False；流式循环因 asr_alive 假而空转，松手后走 vosk |
| 本地转写超时/HTTP 错误 | _asr_post → None；流式立即停（stream: asr failed, streaming stops）；最终走 vosk |
| 本地响应非 JSON | 日志 asr bad response: <前200> → None |
| 云端 asr_model 为空 | 日志 asr cloud: asr_model empty -> skip → None → vosk；绝不偷偷改调本地 llama（1145-1148） |
| 云端无 asr_api_key | 不带 Authorization 头照常请求（自建服务常不校验） |
| 云端 4xx/5xx/超时/JSON 非法 | 只日志 + None → vosk；不改后端 |
| MiMo SSE 中途断流 | 保留已收字符，日志 keeping N received chars；一个字符都没收到才 None |
| MiMo 返回 error 事件 | 抛异常 → 同上（有字符保留） |
| asr_device=gpu 但无可用 GPU | 日志 asr_device=gpu requested but no usable GPU -> falling back to CPU，按 CPU 启动 |
| asr_threads 非法/越界 | 静默回 4 |
| 云端模式下 | 不拉起本地 server（省约 800 MB），asr_start 不被调用 |
| 麦克风打不开（指定设备） | 回退系统默认再试一次；失败 → _mic_failed()：橙色 ！ + 1.5 s 后自动收起（3306-3313） |
| 麦克风默认也打不开 | 同上，不进入 REC 状态、不识别 |
| 录音 < 0.25 s | 静默丢弃（record discarded (too short)） |
| 录音达 60 s | tick（每 60 ms）自动 stop_rec()，进入正常识别流程 |
| 录音期间前台窗口变化 | 流式即时停止（stream stop: focus changed），已上屏文字留下，最终对账时焦点不符也不退格（3486-3489） |
| abort（第三键/系统组合） | 关流、清 frames、stream_halt=True；已流式上屏的字符异步撤回（等修饰键松开 + 焦点没变才退格，3380-3389） |

日志行格式：out(msg)（840-849）= HH:MM:SS <msg>，追加写 LOG_PATH，threading.Lock 串行化，同时 print 到 stdout。Rust 侧对上述关键字保持可搜索即可（排查依赖这些字符串）。

---

## 9. 配置键总表（voice-settings.txt，<RIME_DIR>\voice-settings.txt，365）

| 键 | 类型/取值 | 缺省 | 读取函数（行号） |
|---|---|---|---|
| asr_backend | local / cloud | local | asr_backend 631-638 |
| asr_base_url | URL，尾部 / 会被去掉 | https://api.xiaomimimo.com/v1 | asr_base_url 641-644 |
| asr_api_key | 明文 | 空 | asr_api_key 647-653 |
| asr_model | 模型名 | 空 | asr_model 656-658 |
| asr_language | language 字段（仅标准方言） | zh | asr_language 661-663 |
| asr_device | auto / cpu / gpu | auto | asr_device 469-493 |
| asr_threads | 1..PHYS_CORES | 4 | asr_threads 496-517 |
| asr_input_device | default 或 索引加竖线加名字 | default | asr_input_device 615-620 |
| punct_to_space | 1/true/on/yes 为开 | 开 | punct_space_enabled 380-390 |

读取模式全部是「逐行找 line.strip().startswith(key)，再 split("=",1)[1].strip()」——前缀匹配，不校验键名相等（528-538）。Rust 侧若改成精确匹配，注意 asr_model 与旧键 asr_model_x 之类的兼容性差异；建议保留 startswith 语义以维持现有配置文件行为。

启动日志：log_asr_backend()（666-672）——cloud 打 asr backend=cloud url=<url> model=<model|(empty)>，local 打 asr backend=local；key 永不进日志。

---

## 10. Rust 实现检查清单

1. 采集：16 kHz / 单声道 / int16 / 4000 帧回调；无音频回退链（指定设备 → 系统默认 → 失败提示）。
2. WAV：标准 44 字节头，每请求整体重封；文件名 speech.wav，MIME audio/wav。
3. 本地：/health 就绪探测（1 s/2 s 两档，0.5 s 间隔，总 90 s）；启动参数逐项照抄（含 -ngl 99 -t min(4,物理核) / -t N -tb N、--no-webui --no-warmup）；进程 stdio 全 DEVNULL + 隐藏窗口。
4. 本地转写：multipart 三字段固定顺序；只取 text；90 s 超时；None 即失败。
5. 清洗：<asr_text> 截断 → </asr_text> 删除 → 4 条英文回声过滤（返回空串）→ 标点转空格（默认开，保留数字间点号逗号）。
6. 云端：方言判定（域名含 xiaomimimo 或模型名 mimo- 前缀）；标准走 /audio/transcriptions + Bearer；MiMo 走 /chat/completions + base64 input_audio + max_tokens:100，流式时 stream:true + Accept: text/event-stream，60 s 超时。
7. SSE：逐行增量解析（空行分事件、data: 去前导单空格、[DONE]/finish_reason 收敛、choices 空跳过、error 事件抛错、断流保留已收）；on_partial 返回 false 立即停止且不再读完流。
8. 流式节奏：0.4 s 起、max(0.4, 0.08×时长)、封顶 1.0 s、阈值 0.6 s 音频 / 1 字符增量；两轮公共前缀才上屏（首轮只播种）；改写时前向续发，错位 > max(4, emitted/3) 才冻结。
9. 最终：None → vosk 降级（模型等 10 s，32000 字节块）；copy_only → 剪贴板 + 「已复制」；否则与 emitted 对账只补增量；最终空但流式有字 → 保留。
10. 时序：<0.25 s 丢弃、60 s 强制停、录音前重读 asr_input_device、云端模式不预热本地 server。
