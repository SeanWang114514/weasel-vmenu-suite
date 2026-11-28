# ASR 接入（本地 / 云端 OpenAI 协议）实现契约

日期：2026-10-31 冻结。C#（设置窗口）与 Python（悬浮球）双方必须严格按本文件实现，字段名/默认值不可自行改动。

## 1. voice-settings.txt 新增字段（全部可选，缺省=旧行为）

| 键 | 取值 | 默认 | 说明 |
|---|---|---|---|
| asr_backend | local / cloud | local | 识别引擎：本地 llama-server(Qwen3-ASR) 或云端 OpenAI 兼容 ASR |
| asr_base_url | http(s) URL | https://api.xiaomimimo.com/v1 | 云端基址；存储时去掉结尾的 / |
| asr_api_key | 任意字符串 | 空 | 云端密钥，明文存本地文件 |
| asr_model | 模型 id | 空（回退 qwen3-asr 以外的本地名不适用；云端必须填） | 云端模型名 |
| asr_language | 语言码 | zh | 传给云端的 language |

写入规则：C# 侧 Data.SaveVoiceSettings() 是**整文件重写**，必须把上述 5 个字段一并写出（否则用户动别的开关会把它们抹掉）；Python 侧只读，绝不写这 5 个键（除设置窗口外无人写 voice-settings.txt）。

## 2. C# 侧（D:\VibeCoding\输入法\VMenuSettingsSrc）

- Data.cs：新增字段 AsrBackend("local"/"cloud")、AsrBaseUrl、AsrApiKey、AsrModel、AsrLanguage；常量 DefaultAsrBackend="local"、DefaultAsrBaseUrl="https://api.xiaomimimo.com/v1"、DefaultAsrLanguage="zh"；LoadVoiceSettings() 解析（沿用现有逐行正则风格，值可含空格用 (.+?)）、SaveVoiceSettings() 写出。
- PagesSetVoiceMi.cs：在语音页新增卡片「语音识别模型（本地 / 云端）」，放在 cardPunct 之前（页面顶部）或 cardDevice 之后——必须同时改构建方法与 1863 行起的布局函数，保证不与既有卡片重叠、下面卡片整体下移。
- 卡片内容：
  1. 引擎下拉：本地 Qwen3-ASR（离线，推荐）/ 云端 OpenAI 协议 ASR —— 映射 asr_backend。
  2. 接口地址：预设下拉「小米 MiMo（https://api.xiaomimimo.com/v1）」/「自定义（OpenAI 兼容）」+ 可编辑地址框；选 MiMo 时自动填地址，选自定义时可手改。
  3. API Key 输入框（PasswordChar='●'，带「显示」切换）+ 说明“明文保存在 voice-settings.txt”。
  4. 模型：可编辑下拉 + 「↻ 拉取模型」按钮：后台线程 GET {base_url}/models，Header Authorization: Bearer {key}，解析 JSON 的 data[].id 填入下拉；成功时若当前 asr_model 为空则自动选第一个（这就是“获取模型默认”）；失败弹 Info 显示 HTTP 状态，且不影响已保存值。
  5. 「测试连接」可选（GET /models 成功即连通）；状态标签显示当前生效配置。
  6. 后端=本地时，地址/Key/模型控件禁用（Enabled=false，置灰），避免误以为本地也用云端。
- 交互沿用现有模式：if (voiceLoading) return; → 改 Data.* → Data.SaveVoiceSettings() → 更新状态 → Status("...").
- HTTP 必须用 System.dll 的 HttpWebRequest/WebClient（不要引入 System.Net.Http.dll，csc 命令行未引用它），超时 ≤10s，异常全部 catch 成提示文本。

## 3. Python 侧（D:\VibeCoding\输入法\voice-overlay.py）

- 新增读取函数（沿用现有读 voice-settings.txt 的辅助函数风格）：asr_backend()、asr_base_url()、asr_api_key()、asr_model()、asr_language()；缺省 local。
- asr_recognize(frames)：backend=cloud 时改走云端：POST {base_url}/audio/transcriptions，multipart 字段 file=speech.wav(audio/wav)、model={asr_model}、language={asr_language}，Header Authorization: Bearer {key}；解析 JSON {"text": "..."}；沿用现有的 <asr_text> 前缀剥离、提示词回声过滤、punct_to_space 变换（保证与本地路径结果后处理一致）。
- 云端失败（网络/4xx/5xx/超时/解析失败）：打印日志，返回 None（上层已有 vosk 降级；不要静默改调本地 llama，避免用户不知情地走本地大模型）。云端超时用独立常量 ASR_CLOUD_TIMEOUT=60，不要动本地 ASR_TIMEOUT=90。
- 流式 partial（2026-11-15 按用户确认的方案 A 更新）：cloud 模式在录音期间仍不做重复识别；松手后只上传一次音频。小米 MiMo 的 chat/completions 请求使用 stream=true，消费 SSE delta 并增量上屏，最终只补发尚未上屏的文字。忽略 stream 的网关可继续返回普通 JSON，其它 OpenAI 转写服务与本地行为保持不变。取消、旧轮次或焦点变化后停止追加；断流保留已收到文字，不重新上传音频。
- cloud 模式下不要在热键启动时拉起 llama-server（约 2918 行 asr_start()）：仅在 backend=local 时启动，省 800MB 内存。
- 启动日志打印一行当前后端：asr backend=cloud url=... model=... / asr backend=local。

## 4. 验收
- 本地模式行为与改造前逐字一致（同一段音频识别结果相同）。
- 云端模式：用本地 mock OpenAI 服务（/v1/audio/transcriptions 返回 {"text":"你好世界。"}）验证：请求头带 Bearer、multipart 含 model/language/file、返回文本正确、punct_to_space 生效。
- 云端 4xx/超时：返回 None 并打日志，不崩溃、不回退本地。
- 设置窗口：切换引擎即时保存；重启设置窗口后回读一致；拉取模型失败不破坏已有配置。
