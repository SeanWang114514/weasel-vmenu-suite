# 变更记录（CHANGELOG）

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)。
本项目在真机（Windows 11 + Weasel 0.17.4 + librime 1.13.1 + rime-ice）上验证。

## 未发布

### 修复 · 设置窗口（VMenuSettings）

- 悬浮球「重启悬浮球」不再报「没找到悬浮球程序（VoiceOverlay.exe / voice-overlay.py）」：常驻实例是 `VMenuSettings.exe --rime %APPDATA%\Rime` 启动的，而程序本体在安装目录（如 `D:\rime-sandbox`），原来只查 rime 目录必然找不到。现在先查 rime 目录，再查程序自身目录与上一级；「重启」与「拉起」两条路径共用同一解析，启动时的 cwd 也改成程序所在目录。
- 重启成功判定同步修正：悬浮球日志写在它自己的目录（后台进程的 cwd），原来去 rime 目录等 `overlay started`，「程序与配置不在同一目录」时必然等到 20 秒超时失败。
- 按下 `v1` 打开设置窗口时固定摆到当前显示器工作区**最上方**、水平居中（原来用 `CW_USEDEFAULT`，出现在屏幕中间或上次的位置）。
- **只有点窗口外面才收起**：窗口内部（卡片空白、状态条、标签栏空处、列表右侧留白）怎么点都不会关闭，只有「左键按下」并切到别的程序窗口时才隐藏；输入法候选窗、焦点抖动不算。
- **修复窗口整块空白（只有白底和标题栏）**：隐藏创建的窗口收不到 `WM_SIZE`，`viewport` 一直是 0，首帧 `paint` 画了个空。现在 `WM_CREATE` 主动取一次客户区，`paint` 里再兜底一次。
- **修复悬浮球（语音胶囊）看不见**：胶囊窗口创建时只带了 `WS_EX_LAYERED|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE`，靠运行时 `SetWindowPos(HWND_TOPMOST)` 抬层级——本机该调用返回成功但 `TOPMOST` 位不落地（实测 `exstyle` 恒为 0x08080080），于是录音/提示胶囊全画在 Chrome 底下。创建时直接加 `WS_EX_TOPMOST`，实测 `exstyle` = 0x08080088、z 序排到前台 Chrome 之上。
- **点击窗口外面真的会收起了**：本机 `SetWindowPos(HWND_TOPMOST)` 会返回成功但 `TOPMOST` 位不落地，窗口并不总能拿到激活，`WM_ACTIVATE` 经常根本不来，靠「失去激活 + 左键按下」判「点了外面」不可靠。现在改成 60ms 轮询一次鼠标左键：只要**按下的位置落在窗口矩形之外**就收起，与底下是桌面、Chrome 还是别的程序无关；窗口内部任意点击仍然不会关。
- **修复窗口被 Chrome 等前台窗口整块盖住（按 v1 像没反应）**：创建时加 `WS_EX_TOPMOST`，弹出时 `AttachThreadInput` + 模拟 ALT 抬起抢前台再 `SetForegroundWindow`，实测 `exstyle` 0x108、`foreground` 为本窗口。

### 变更 · 数字常用语改为显式入口（裸数字不再进候选）

- **行为变更（用户要求）**：输入框为空时按数字，就是往应用里打那个数字 —— 不进输入法组合、不弹候选。`2026` 打进浏览器地址栏 / Excel 单元格 / 聊天框还是 `2026`，`131` 也是 `131`；回车交给应用自己处理（换行 / 确认），输入法不插手。
- 纯数字编码的常用语改走显式入口：`v` → `f`，输入框显示 `vn`，把数字编码完整打满 → 候选出现该条常用语 → **回车一次**上屏；编码不存在则回车不上屏并清空；退格删一位，`Esc` 整条取消。
- 删除旧实现：`lua/numfav_processor.lua`、`lua/numfav_translator.lua` 已从仓库、安装包模板与用户目录移除，`rime_ice.custom.yaml` 里 `lua_processor@*numfav_processor` / `lua_translator@*numfav_translator` 两行注册同时删除（改动前的文件留了 `.pre-numfav-fix-20261129` 备份）。`vmenu_core.lua:828` 的 `fav_hit` 本来就对纯数字编码返回 nil，现在两条路径一致。
- **引擎级回归（真实 librime 1.16.0 Nova 版 + 本机真实 profile 副本，不经 TSF）**：新增 `tools/rime_key_qa.py`，11/11 通过 —— 裸数字 `1` / `131` / `2026` / `0` 全部 `handled=False`、输入框空、无 commit；空输入 `Return` 与 `KP_Enter` 均 `handled=False`（应用拿到回车）；`1`+回车+`3`+回车连续直通；`-` 前面有没有数字都只上屏 `-`（行为未变）；`v` `f` `9 9 8 8 7 7` 输入框渐变 `vn`→`vn998877`，**回车一次**上屏 `QA测试词`；`v f 1 2 3 4 5 6`（无此编码）回车不产生 commit 且输入清空。
- 已知限制：字母编码常用语的「第 2 位候选 + 回车」依赖编译后的 `favorites` 词典，本 harness 没有重编译该词典，所以这轮没有复测字母条目。

### 修复 · 符号/颜文字候选污染（输入 tes 出现「无敌幻影脚」「test@example.com」）

- `cn_dicts/kaomoji.dict.yaml` 换成精简版（312 条、8.4 KB）：删掉所有 1~2 字母编码的超长颜文字（如 `无敌幻影脚！ヽ(ヽ …` 原先挂在 `t` / `kmj` 编码上，打单个字母就会冒出来）。
- `cn_dicts/favorites.dict.yaml` 移除 `test@example.com` / `13800138000` / `我的常用收货地址` 等测试占位条目（改成注释示例），否则安装包一装完输入 `tes` 就会把测试邮箱顶到候选前面。
- `lua/symbol_gate.lua` 降权规则加强：新增「装饰性码点」判定（箭头 / 数学算符 / 制表符 / 几何图形 / 杂项符号 / 假名含半角 / emoji）与「≥2 个 ASCII 装饰字符」判定。原来 `（>_<）`、`⊙▂⊙`、`╮(￣▽￣")╭`、`\_(ツ)_/` 这类**全角括号**颜文字会因为全角括号被当成正文标点而漏判、混在第一页；现在一律压到末尾（仍可翻页选中，v 符号面板不受影响）。
- 配套安装包 `weasel-0.17.4.50-installer.exe`：内置二进制回退到 10/17 稳定版（`weasel.dll 1061376` / `weaselx64.dll 1204736` / `WeaselServer.exe 2788352`），配置改用上面这份修好的 `rime-sandbox`，装完即「白底蓝线 + 无符号污染」。

- 语音输入悬浮球改为 Rust 重写版（`VoiceOverlayRs/`）：单个 0.6 MB 可执行文件（原 PyInstaller 版约 90 MB），行为与 `voice-overlay.py` 对齐 —— WASAPI 共享模式采集、WinHTTP 调云端 ASR / 本地 llama-server、UIA 焦点判定与剪贴板回退、分层窗口（UpdateLayeredWindow）UI、热键轮询与配置热更新（改 `voice-settings.txt` 立即生效）。仓库内 `rime-sandbox/VoiceOverlay.exe` 已替换为该版本，安装包与 `语音输入-悬浮球.bat` 无需改动（文件名不变）。
- 新增 `lua/symbol_gate.lua`：特殊符号、颜文字、表情包（emoji）候选一律降权 —— 滤镜挂在链末（`simplifier@emoji` 之后才看得到 emoji），窗口内稳定划分后把符号类候选整体压到末尾；条目仍可翻页选中，v 符号面板、英文候选、常用语、置顶词不受影响。
- 修复「重启电脑后语音悬浮球与设置入口消失」：安装脚本与新增的 `自启-注册.ps1` / `修复开机自启.bat` 会同时登记 `RimeVMenuWatcher`（VMenu.exe start）与 `RimeVoiceOverlay`（VMenuSettings.exe --restart-overlay）两条开机自启项。
- 词组优先不再把颜文字提到首位：`cn_dicts/kaomoji` 里带汉字前缀的颜文字（如「无敌幻影脚！ヽ(ヽ …」）以前会被当成中文词组排到第一，现在归入符号桶统一后置。

- 新增 `Ctrl+Shift+1`（含 `Ctrl+Shift+!` 别名）在 melt_eng / rime_ice 两种方案之间切换，`Ctrl+Shift+5`（含 `Ctrl+Shift+%`）切换全半角，补齐上游「数字系列模式键」1~5；四条绑定放在 `default.custom.yaml` 的全局预设里，因此英文方案 melt_eng 里也能切回来。
- 仓库自带配置与真机同步：`rime-sandbox/rime_ice.custom.yaml` 补回 `smart_punct`、`en_gate`、`smart_punct_filter`、`menu/page_size: 45`、`melt_eng/enable_completion: false`、`pin_cand_filter` 固定词、`radical_lookup` 与 `speller/algebra/+`（撇号）等真机在用配置。
- 全拼方案新增 `Ctrl+Shift+2`（含 `Ctrl+Shift+@` 别名）切换中英文；`Shift+Space` 全半角与既有 `Ctrl+Shift+3/4` 不受影响。
- 仓库默认联想逻辑与本机一致：只调整候选顺序，保留原有权重。
- 全拼方案可用 `Shift+Space` 切换全角和半角；普通空格仍用于选词。
- 联想滤镜改为复用同一个候选迭代器，长候选列表不再重复读取或截断。
- 从仓库自带配置构建时，也默认启用词组优先和本地上下文联想，替代旧的长词排序。
- 词组排序保留完整的单音节中文候选；英文精确匹配时不再丢弃可用的中文候选。
- 上下文联想只提升与原首选覆盖相同拼音区间的候选，避免只匹配半段的词抢占首位。
- 上下文联想支持单撇号分音（如 `xi'an`）；逐段选词时跳过尚未确认的拼音，只用已确认的汉字作为上下文。
- 全拼容错：`iang` 韵母支持末尾 `ng` 误打成 `gn`，如 `xiagn` → `xiang`、`liagn` → `liang`。沿用雾凇的本地拼写规则，不需要联网。

## [0.2.40] - 2026-10-31

### 新增 · 语音识别可在「本地模型」与「云端 ASR」之间切换

设置窗口 v → 1 →「语音输入」页新增卡片「语音识别模型（本地 / 云端 ASR）」：

| 控件 | 作用 |
| --- | --- |
| 识别方式 | 本地模型（Qwen3-ASR，离线）/ 云端 ASR |
| 预设 | 小米 MiMo（地址自动填 https://api.xiaomimimo.com/v1）/ 自定义 OpenAI |
| 接口地址 | 基址填到 /v1 为止；MiMo 与自建 OpenAI 兼容服务共用这一栏 |
| API Key | 明文保存在 voice-settings.txt（asr_api_key），勾「显示」可核对 |
| 模型 + 获取模型列表 | 读 {接口地址}/models；当前模型为空或不在列表里时自动把第一个设为默认 |

配置键（voice-settings.txt，缺省 = 旧行为，老配置升级后行为不变）：
asr_backend（local/cloud）、asr_base_url、asr_api_key、asr_model、asr_language（默认 zh）。

### 关键坑 · MiMo 的 ASR 不走 OpenAI 的 /audio/transcriptions

实测（2026-10-31，真实 key）：

* POST {base}/audio/transcriptions → 404；/audio/asr、/asr、/audio/recognitions 同样 404；
* 真正可用的是复用 chat/completions：

```json
{"model": "mimo-v2.5-asr",
 "messages": [{"role": "user", "content": [
   {"type": "input_audio", "input_audio": {"data": "<base64 wav>", "format": "wav"}}]}],
 "max_tokens": 100}
```

→ choices[0].message.content。两条实测反例：缺 format 报
input_audio.format is required when input_audio.data is bare base64；
再塞任何 text 部分报 ASR request must not include text parts。

所以 voice-overlay.py 的 asr_recognize_cloud() 按方言分流（_asr_is_mimo()）：
地址含 xiaomimimo 或模型名以 mimo- 开头 → chat/completions + input_audio；
否则 → 标准 OpenAI multipart {base}/audio/transcriptions。两条路共用 _asr_clean()
（提示词回声过滤、punct_to_space）与「失败返回 None」语义，失败后由 vosk 兜底。

/v1/models 实测返回 7 个：mimo-v2.5-asr、三个 mimo-v2.5-tts*、mimo-v2.6-flash、
mimo-v2.6-pro、mimo-v2.6-pro-ultraspeed。

### 其他

* 云端模式不启流式（日志 stream disabled: asr backend=cloud），整段说完一次性出结果；
* 云端模式启动时不预热本地模型（日志 asr warmup skipped: backend=cloud），省内存；
* 真机日志出现 backend=cloud-asr chars=N 就是云端这条路走通了；
* .NET Framework 默认只协商 TLS 1.0，获取模型列表会 SecureChannelFailure——
  已在 FetchAsrModels() 里显式打开 TLS 1.2/1.3。

## [0.2.39] - 2026-10-07

### 修复 · 替换预览「调快就删不干净」——退格改走快通道，默认立刻替换

**用户原话**：「还有现在 如果调节的预览和实际识别文字替换的时长太长 就会出现 太短就会出现
压根没法替换完全的情况 我要的是调快换替换的时间 我不是要取消部分的替换」

#### 问题：0.2.38 那个「恒定总时长」在长句子上是假的

0.2.38 把整段退格匀速铺满 `reconcile_secs`，但每格不得低于真实键盘注入（`keybd_event`）的
可靠下限 **24ms**。于是约 31 格是分水岭：

* 预算 ≥ n×24ms：总时长**恰好**等于预算（真恒定）；
* 预算 < n×24ms：被下限顶长，**预算再小也没用**。

真机日志（`D:\rime-sandbox\voice-overlay.log`）就是用户看到的现象：

```
reconcile: trim (emitted=72, final=72, del=67, ins=67)
reconcile: removed 67 chars in 2036ms (budget 1.0s, 24ms/键)   <- 填 1.0s 实际 2.0s
reconcile: removed 22 chars in  689ms (budget 0.4s, 24ms/键)
```

「时长太长」= 预算被下限顶长；「太短就压根没法替换完全」= 用户以为调小能加速，
实际只是把预算压到下限以下、**总时长一点没变**，感知上就是「没替换完 / 卡住了」。
根因不是「按键太慢」，而是**投递通道**：`keybd_event` 走真实键盘注入，按键要交给前台线程的
RIT 去派发，每格必然 ≥ 24ms，且 down/up 会被合并（丢键）。

#### 修法：加一条快通道 —— 退格直接投给目标的焦点窗口

`voice-overlay.py` 新增 `post_backspaces(hwnd, n, budget)`：用
`PostMessageW(WM_KEYDOWN/WM_KEYUP, VK_BACK, lParam)` 把退格投给
`GetGUIThreadInfo().hwndFocus`（前台窗口所属线程的焦点控件）。走目标自己的消息循环，
`TranslateMessage` 照样生成 `WM_CHAR(8)`，所以**标准 Edit / RichEdit 和
Chromium / Electron / Tk 都吃得下**（前者在 WM_CHAR 上删，后者在 WM_KEYDOWN 上删）。

三个关键点：

* **没有每格下限**：预算 0 就是一口气全投完，46 格实测 **16ms**。所以现在
  `reconcile_secs=0.0` 是**真的立刻**，不是「大概快一点」。
* **一格都不丢**：消息进队列，不经过会把 down/up 合并掉的 RIT。
* **顺序天然正确**：Windows 消息优先级 已发送(Sent) > 已投递(Posted) > 硬件输入，
  投递的退格**必然**在 `SendInput` 注入的正文之前被消费掉 —— 删完再补，不会串。

`send_backspaces(n, budget)` 变成两通道调度：快通道可用就先用它，**并拿回实际投递数**；
投递不满时只把差额 `n - posted` 交给慢通道补齐，快通道整个不可用（返回 0）才整段走慢通道。
退格数**恰好**等于要抹掉的那一截这条不变量没有任何放松 —— 快通道只是把「发得慢」换成
「发得快」，不是「发一部分就算了」（用户明确否掉了「取消部分的替换」）。

配套：

* `voice-settings.txt` 新增 `fast_delete=`（默认 `true`）。设为 `false` 退回真实键盘注入。
* **默认 `reconcile_secs` 从 `1.0` 改成 `0.0`（立刻替换）**：默认慢一档 = 每次识别结束白等
  一秒，那正是用户报的「时长太长」；快通道已证明 0 秒既最快又一格不丢，不用二选一。
* 目标类名黑名单（UWP / XAML 岛那类不吃投递键消息的窗口）+ 运行时学习
  `_FAST_BAD_CLASSES`：遇到这类目标自动退回慢通道，不用用户手动关。
* 设置窗口卡片改名 **「识别结果替换预览的时长（0 = 立刻替换）」**，滑块范围
  `0.0 ~ 3.0`（31 格），新增 **「快速替换」** 勾选框；「当前」那行会按通道说明
  这个秒数意味着什么。顺手修掉一个真机可见的排版 bug：范围那行原来是
  `AutoSize = true` + 显式 `SetBounds`，显式宽高会盖掉 `AutoSize`，文案一长就被截成
  「（单位秒，范围 0.0 ~ 3.0，0 = 立」——改成固定宽度 + 短文案。

#### 真机验证

目标进程全程持有前台，抢不到前台的轮次直接作废（否则注入跑到别的窗口，测出来是环境噪声）。

**通道 A/B（`tmp/bs-fast-edit.py`，WinForms `TextBox`，n=46，删到剩 0 才算过）**：

| 通道 | 耗时 | 结果 |
| --- | --- | --- |
| 基线 `keybd_event`（慢通道） | 1637ms | OK |
| `PostMessage` KEYDOWN+UP（**采用**） | **7ms** | OK |
| `PostMessage` WM_CHAR(8) | 3ms | OK |
| `SendMessage` KEYDOWN+UP | 7ms | FAIL（0 删除） |
| `SendMessage` WM_CHAR(8) | 124ms | OK |

> `SendMessage` 跨进程发 WM_KEYDOWN 对标准 Edit **无效**：它绕过了目标的消息循环，
> 不会生成 WM_CHAR，Edit 收不到删除指令 —— 这也是为什么快通道必须用 `PostMessage`。

**产品路径（同一个靶子，走 `voice-overlay.send_backspaces`）**：
`budget=1.0 → 1032ms`、`0.3 → 324ms`、`0.1 → 128ms`、`0.0 → 21ms`，**四次都是 46/46、剩 0**；
慢通道重复 3 次 `1505 / 1792 / 1613ms` 同样 46/46（没有靠丢键换速度）。

**端到端逐字一致（复刻真实故障：流式预览 → trim/rewrite → 补发正文）**：

* `tmp/bs-fast-e2e.py`（WinForms Edit，场景 trim 41→62 字、rewrite 28→62 字）：
  慢通道 @1.0 与快通道 @1.0/0.3/0.0 共 **14/14 逐字一致**（含 3 次连打）。
* `tmp/bs-chrome-e2e.py`（Chrome `Chrome_WidgetWin_1`，trim 25→20 字、rewrite 18→20 字）：
  **6/6 逐字一致**；快通道 15/15 格 `budget=0.0 → 0ms`、`0.3 → 290ms`、`1.0 → 946ms`。

**自检**：`python voice-overlay.py --selftest` 通过（新增快通道 `fast_delete_pace` /
`parse_reconcile_secs` / `RECONCILE_SECS_DEFAULT == 0.0` 断言）；
打包后的 `VoiceOverlay.exe --selftest` 同样通过；`VMenuSettings.exe --pacetest` 通过
（31 格刻度来回 + 0.0 下限 + 越界夹紧 + 文本解析边界）、`--hotkeytest` 通过。

## [0.2.38] - 2026-10-07

### 新增 · 语音「替换预览」的速度可调，且恒定（默认 1 秒）

**用户原话**：「增加语音识别出结果后替换预览的速度 要求恒定速度 可以在v1更改 默认为1s」
（用户紧接上一轮 0.2.36 那条 bug 报的，说的就是**同一段**：识别出最终结果后，
悬浮球退格删掉流式预览的那一截、再补发正文。）

#### 问题：那段「替换」的快慢由句子长度决定，用户完全没法预期

0.2.36 把每格固定成 24ms（可靠投递的硬门槛）。代价是总时长跟**要删几个字**线性增长：
12 格 ≈ 0.39s、24 格 ≈ 0.78s、46 格 ≈ 1.5s。短句一闪而过、长句拖得难受，而且没有一个
「我说了算」的旋钮。用户要的是**恒定**：不管删几个字，这段固定用 1 秒。

#### 修法：`backspace_pace(n, budget)` —— 把 n 个退格匀速铺满 budget 秒

`voice-overlay.py` 新增纯函数 `backspace_pace(n, budget)`，`send_backspaces(n)` 改用它的节奏：

* 每格可用时间 = `budget / n - BACKSPACE_OVERHEAD`，**扣掉每格的固定开销**（见下）；
* 但每格 sleep 不得低于可靠投递下限 `BACKSPACE_FLOOR = 24ms`（0.2.36 实测出来的硬门槛）——
  低于它就静默丢退格，屏幕上直接留错字，这个用户可见性远大于快慢；
* 按住 : 间隔 保持 12ms : 12ms 这个实测可靠的比例。

**`BACKSPACE_OVERHEAD = 9ms` 是这次扫描新测出来的**：`keybd_event` 一轮退格的墙钟总是比
`hold+gap` 多约 9ms/格。对照实验排除了 API 因素——单独调 `SendInput` 只要 0.01ms/次，
`keybd_event` 0.89ms/次，而 `SendInput` 逐事件的墙钟同样多 9ms/格。所以这不是 API 开销，
是注入要交给前台线程的 RIT 去派发；目标越忙每格越贵（测试目标用最慢的 Tk Text，属保守口径）。
不把它减掉，「预算 1s」会实际跑成 1.1s。

节奏表（`reconcile_secs=1.0`，含 9ms 开销）：

| 要删的字数 n | hold | gap | sleep/格 | 墙钟 |
| --- | --- | --- | --- | --- |
| 12 | 37ms | 37ms | 74ms | 1.00s |
| 24 | 16ms | 16ms | 33ms | 1.00s |
| 30 | 12ms | 12ms | 24ms | 1.00s |
| 46 | 12ms | 12ms | 24ms（撞下限） | 1.52s |
| 80 | 12ms | 12ms | 24ms（撞下限） | 2.64s |

约 31 格是分水岭：以下总时长恰好等于预算（真正的「恒定」），以上被可靠下限顶长 ——
但**不再随句子变长而无限变慢**，且恒定 ≠ 靠丢键换速度。

#### 配置与界面

* `voice-settings.txt` 新增 `reconcile_secs=`，默认 `1.0`，只认 `0.3 ~ 3.0`，
  缺失/越界/非数字一律退回默认。**每次替换前都读一次**，所以改完下一次识别即生效，
  不用重启悬浮球。
* 设置窗口「语音输入」页新增卡片**「识别结果替换预览的速度（恒定总时长）」**：
  滑块（0.3~3.0，步进 0.1）+ 秒数输入框（双向同步）+ ↺ 恢复默认，底下四行说明。
  文本框用 `NumberStyles.AllowDecimalPoint` 而不是 `Float`：`Float` 含 `AllowThousands`，
  用户输入 `1,5`（逗号当小数点）会被解析成 **15** 再被夹到上限 3.0 —— 一个静默的 3 倍误差。
* 新增自检 `VMenuSettings.exe --pacetest`：43 条断言覆盖刻度换算（3~30 每个刻度来回）、
  越界夹紧（0 / 负数 / 99）、文本解析（`"1"` / `" 2.5 "` / `"1.5秒"` / `"1,5"` / `""` / `"abc"`）。

#### 真机验证（双进程：独立注入进程 → 独立目标进程，目标自己跑消息循环）

目标全程持有前台的轮次才算数：抢不到前台的轮次直接作废。这一步是必须的 —— 最早一版
扫描没有这个护栏，13 个变体里 12 个 FAIL、按键计数越跑越多、甚至出现「负删除」，
全部是因为注入的键跑到别的窗口去了，跟被测的实现毫无关系。

* **墙钟恒定性**：`n=12 → 1039ms`、`n=24 → 1089ms`、`n=30 → 1035ms`（都 ≈1.0s 预算）；
  `n=46 → 1536ms`（撞下限，与估算 1518ms 吻合）。
* **收全率 100%**：`12/12`、`24/24`、`30/30`、`46/46` —— 恒定速度没有用丢键换来。
* **端到端**（复刻真实故障：预览 24 字 → trim 12 → 补 50 字）：3/3 次替换耗时
  `1054 / 998 / 1086ms`，屏幕内容**恰好等于 62 字最终结果**。
* **预算可调**：`reconcile_secs=2.0` → 读回 2.0，`n=12 → 1995ms`、`n=24 → 2035ms`。
* `python voice-overlay.py --selftest` 通过；`VMenuSettings.exe --pacetest` 43/43 通过、
  `--hotkeytest` 通过。设置窗口截图逐张确认 7 张卡片布局无重叠/无裁切（新卡片在
  `y=626..836`，下推麦克风卡到 848）。

## [0.2.37] - 2026-10-07

### 修复 · 剪贴板列表「翻到下一页后按 ↑ 回上一页」丢失列位置（永远落在最后一条）

**用户原话**：「翻到下一页之后 在第一行 如果光标在第一行的第一个 继续翻到上一页 就在上一页的
最后到最后一行的第一个 如果在上下一页第一行第二个 翻到上一页 就变成在上一页的最后一行第二个」
——即：回上一页时高亮应落在**上一页最后一行、与当前列相同**的那一格。

#### 根因：C++ 用「普通打字展开栏」的行数（4）去算「列表型 v 功能」的落点（应为 3）

`RimeWithWeasel.cpp` 里 `kGridRows = 4` 是**普通打字展开栏**的几何（9 列 × 4 行，与 lua
`M.GRID_ROWS` 对齐）。但剪贴板 / 常用语这类**列表型** v 功能的实际几何是 **2 列 × 3 行**
（lua `M.LIST_COLS=2 / M.LIST_ROWS=3 / M.LIST_LIMIT=6`）。

而 `↑ 回上页` 的落点用的是 `kGridRows`：

```cpp
int restore = (kGridRows - 1) * kGridColumns + col;   // (4-1)*2 + col = 6 + col
if (restore >= new_count) restore = new_count - 1;
```

一页只有 6 条（索引 0..5），`6 + col` 无论 `col` 是 0 还是 1 **都越界**，被 `new_count - 1`
夹成同一个 `5` —— **列信息在这一步被抹掉**。于是「同列落点」退化成「永远落在最后一条（右下）」，
正是用户看到的现象。

#### 修法

按当前 v 功能类型取行数：列表型用 `kListRows = 3`，其余（普通打字展开栏）仍用 `kGridRows = 4`。

```cpp
const int rows =
    _VMenuList(rime_api, session_id, grid_input.c_str()) ? kListRows : kGridRows;
int restore = (rows - 1) * kGridColumns + col;        // 列表：(3-1)*2 + col = 4 + col
```

于是列表型：`col=0 → 4`（最后一行左格）、`col=1 → 5`（最后一行右格），列信息保住；
上一页不满一整屏时仍由 `new_count - 1` 兜底压回该页实际最后一条。

#### 验证（同一探针，只换 WeaselServer.exe 做 A/B）

判别点在 **col=0**：旧算法 `6+0=6 → 夹成 5`，新算法 `4+0=4`。

| WeaselServer.exe | col=0（高亮在第一行第一格） | col=1（第一行第二格） |
| --- | --- | --- |
| 旧 `F619EA5F…` | `up-page from page=1 col=0 -> restore=5` ❌ 右下 | `restore=5` ✅ |
| 新 `7F706166…` | `up-page from page=1 col=0 -> restore=4` ✅ 左下 | `restore=5` ✅ 右下 |

证据来源：`<用户目录>\vmenu-uppage.log`（C++ 侧 `_UpPageTrace` 直写，不依赖 log_level），
配合截图确认高亮确实落在最后一行左/右格。

* **只影响 `WeaselServer.exe`**：`RimeWithWeasel` 只被 `WeaselServer.vcxproj` 引用（唯一一条
  `ProjectReference`），`weasel.dll` / `weaselx64.dll` 是 TSF 客户端（只链 WeaselIPC + WeaselUI），
  本次无需重链、也无需重新部署。
* `page == 0` 时按 ↑ 仍是「收起展开栏」（原行为不变）；`vmenu_uppage` 一次性开关与兜底清理不变。

#### 顺带同步

`vmenu_core.lua` 三份副本此前不一致（运行时 `D:\rime-sandbox\lua` 含 2026-10-06 卡顿修复，
repo / `%APPDATA%` 仍是旧版）。已按 handoff 约定以运行时版本为准同步三份，
MD5 统一为 `D185E6C4367EE4FB353CF109C67AD4D8`。

## [0.2.36] - 2026-10-06

### 修复 · 悬浮球流式上屏「第一个标点前那句没被覆盖」（退格被静默丢掉一半）

**用户原话**：「有时候语音输入过程会出现在第一个标点符 在第一个标点符号分隔的前一个句子会
一直保留在这里 而不是被那个qwen的大模型语音识别模型给覆盖的情况（比如这句话就是语音识别的
可以看到"在第一个标点符号"出现了两次）」——注意用户这句话本身就是故障现场：`在第一个标点符号`
出现了两次。

#### 根因：`send_backspaces` 的退格有一半根本没落到目标程序里

流式上屏的收尾靠 `_reconcile`：最终结果与已上屏文字对账，不一致就**退格删掉那段再补发**
（`reconcile: trim (emitted=24, final=62, del=12, ins=50)`）。旧实现用**一次 `SendInput`**
投递 `n` 组 `VK_BACK` down/up。实测：**目标程序只收到其中一半左右**，而 `SendInput` 的返回值
是"全部投递成功"——所以日志里既没有 `SendInput backspace partial`、也没有
`backspace skipped`，代码自认为删干净了，屏幕上却留着前半句，最终结果只能接在它后面。

真实日志（`D:\rime-sandbox\voice-overlay.log`，19:27:59 那轮）：`emitted=24, final=62,
del=12, ins=50`，结果里 `有时候语音输入过程会出现 在第一个标点` 残留 + 完整最终结果，
与用户描述逐字吻合。

#### 定量证据（双进程：独立注入进程 → 独立目标进程，目标自己跑消息循环）

统计**目标控件实际收到的退格次数**（绑定 `<KeyPress-BackSpace>` 计数）与**实际删掉的字数**：
两者**恒等**（5/5、4/4、2/2、9/9）——证明丢的不是"控件没删"，而是**投递环节**就丢了。
12 次退格 × 3 轮，目标删除数：

| 投递方式 | 结果 |
| --- | --- |
| `SendInput` 一次投 `n` 组 down/up（旧实现） | 7 / 6 / 6（丢一半） |
| `SendInput` 逐个 + scan code + 12ms 间隔 | 8 / 7 / 8 |
| `SendInput` 逐个，无间隔 | 6 / 6 / 6 |
| `keybd_event` 无间隔 | 7 / 5 / 5 |
| `keybd_event` 按住 12ms + 释放后 12ms | **12 / 12 / 12** |
| 同上，n=24 | **24 / 24 / 24** |

间隔不是全部答案：`keybd_event` 无间隔照样丢一半；`SendInput` 加间隔也补不回来。
**只有 `keybd_event` + 每键 24ms 才收得全。**

#### 修法

`voice-overlay.py` 的 `send_backspaces()` 改走 `keybd_event`，并**带真实 scan code**
（`MapVirtualKeyW(VK_BACK, MAPVK_VK_TO_VSC)` = `0x0E`；`wScan=0` 时目标程序可能认不出这是
退格键），每个退格按住 `BACKSPACE_HOLD=12ms`、释放后再等 `BACKSPACE_GAP=12ms`。
Ctrl/Win 还按着时拒绝退格的护栏保持不变。

* **代价**：约 32ms/键（12 个退格 ≈ 0.39s、24 个 ≈ 0.78s、46 个 ≈ 1.5s）。退格丢一格就是
  用户看得见的错字，所以宁可慢。真正的优化仍是**少退格**——`reconcile_plan` 的公共前缀裁剪
  （`trim` 的退格数只跟"真正变了的字数"走，不随整句长度增长）。
* 调用方 `_reconcile` / `_retract_streamed` 本来就在后台线程，慢退格不会冻结悬浮球 UI。

#### 验证

* 收全率：`n=12 → 12/12`、`n=24 → 24/24`、`n=46 → 46/46`。
* **A/B 复刻真实故障**（预览 24 字 → trim 12 → 补 50 字，最终结果原文取自真实日志）：
  * 修复后：3/3 次屏幕内容**恰好等于最终结果**（62 字）；
  * 修复前：3/3 次残留，实得
    `有时候语音输入过程会出现在第一个标点 在第一个标点符号分隔的前一个句子会一直保留在这里…`
    —— `在第一个标点` 重复，**与用户描述的现象完全一致**。
* `python voice-overlay.py --selftest` 通过（`selftest OK (6 chord events)`）；`voice-punct-test.py` 通过。
* 部署产物核对：从打包好的 `VoiceOverlay.exe` 里抽出入口模块字节码，确认
  `BACKSPACE_HOLD` / `BACKSPACE_GAP` / `BACKSPACE_SCAN` / `_backspace_scan` / `keybd_event`
  与常量 `0.012` 均在，且旧实现独有的 `SendInput backspace partial` 已消失。

## [0.2.35] - 2026-10-06

### 修复 · 符号面板「大栏行」末尾多出一撮省略号（用户第二次报同一个现象）

用户复报（原话）：「这不还是有问题吗」，附图是**颜文字**栏：四个大类标签排在最上面
一行，`颜文字` 的高亮块**右边**还跟着一个孤零零的 `(…`。

#### 根因：候选重排 + 前端的「内容特征」兜底判据失效

`lua_menu.yield_pick` 的产出顺序本该是「4 个大栏 + 5 个零宽占位(U+200B) + 36 个小栏」，
但 librime 合并各 translator 的候选时按 quality 排序，而所有 `vsym` 候选的 quality
一模一样 → **顺序不稳定**。实测第 5 格（索引 4）会被塞进一个颜文字，零宽占位被挤到 5..8。

前端 `HorizontalLayout.cpp` 里那趟 `vpick_remap` 想按**内容特征**把它换回小栏行去，
判据是「占位里含 U+200B」。这个判据在重排后不成立：只要第 5 格是真候选、而 9 号位
之后又凑不齐占位，换位就整个落空 —— 那个候选留在第 0 行被画了出来。它的格宽用的是
**大栏格宽**（比小栏格宽窄得多），文字放不下，被 DirectWrite 裁成一个 `…`。

> 注意这与 0.2.33 修的不是同一件事。0.2.33 修的是「大栏行居中算错 + 颜文字串进大栏格
> 之间」；这次剩下的是一撮**省略号**，是同一根因的**残留分支**：换位失败时的漏网候选。

#### 修法：判据从「内容特征」改成「位置」

`HorizontalLayout.cpp` 新增 `[vpick-tabrow-clean]`：vpick 面板第 0 行就该只有
`pick_cats` 个大栏，**位置 4..8 不论 librime 塞进来什么都必须不画**。
位置判据不受候选重排影响，是这类「顺序不稳定」问题唯一可靠的兜底。

* 四套矩形（`_candidateRects` / `LabelRects` / `TextRects` / `CommentRects`）一起
  `SetRectEmpty()`，否则「格子不画了、文字还画」。
* 只在服务端**明确下发** `pick_cats > 0` 时才清：`pick_cats == 0` 是老服务端，
  那时 `draw_tab_cells` 是猜出来的，清了可能把真大栏一起清掉。
* 位置必须放在函数**最后**（`_highlightRect` 赋值之前）：上面「末格拉到右缘」的美化
  会把第 8 格的 `right` 撑开、把空 rect 又变回非空，清空必须最后做。

#### 真机验证（干净构建 + 部署 + 重启服务端/编辑器）

判据：大栏行里第 4 个大栏（颜文字）的格子右缘之后不应有任何内容像素
（大栏格宽 179 @150%，第 4 格左缘 ≈ 1206；真残留实测在 x=1202..1218）。
工具：`tmp/check-tabrow.ps1`，抓取 `tmp/vpick-cats.ps1`。

| 大类 | 修复前 | 修复后（两次独立抓取） |
|---|---|---|
| 常用字符 | 干净 | 干净 |
| 符号 | 干净 | 干净 |
| 希腊字符 | 干净 | 干净 |
| 颜文字 | **33 px 残留 x=1202..1218 y=45..47** | 干净 |

* 逐像素比对：cat1 / cat2 / cat3 的内容区与修复前**完全相同**；cat4 只在
  x=1194..1218, y=28..51 有差异 —— 正好就是那撮省略号，**没有任何附带影响**。
* 视觉复核（放大 4 倍）：修复前 `颜文字 (…`，修复后 `颜文字`。

#### 两个抓取/判据的坑（都写进脚本注释了）

1. **面板是 `WS_EX_LAYERED` 窗口，最外约 10px 是透明边距**，显示的是**桌面**。
   同一版本两次抓取，右缘像素分别是 `8,9,10` 与 `97,98,101` —— 不排除掉就会
   误判成「构建差异」。判据窗口右界必须 < 面板宽度 - 10。
2. **选中大栏的高亮胶囊本身延伸到 x=1199**，判据左界从 1195 起算会把高亮块右缘
   当成残留（实测误报 171px）。真残留在 1202 之后，所以左界取 1201。

## [0.2.34] - 2026-10-06

### 修复 · 两个用户报障：数字回车不换行 + 符号面板切大类文字重影

#### ① 数字没打满时按回车不换行，要按两次

用户复报（原话）：「再输入数字的时候如果这个数字正好是常用字里的数字的话它会按下
回车它会不直接显示…必须要按两次回车它才能正常进入回车的功能」。澄清后确认：
打 **1 位或 2 位**数字也会这样。

* **根因**：常用语里有编码 `131`，于是按 `1` 时 `digit_prefix("1")` 判定
  「`1` 是 `131` 的前缀」→ 把 `1` **并进输入框**（composition 非空），而不是直接
  打出字符 `1`。接着按回车，`fav_exact("1")` **不命中**（`1` 只是前缀、不是完整
  编码），这条 Return 就落到 librime 的 `express_editor`，而 `rime_ice.schema.yaml`
  把 Return 绑成了 `commit_raw_input` —— **把输入框里的 `1` 原样上屏，而不是换行**。
  用户看到的就是「第一次回车没换行，要按两次」（`13` 同理）。
* **修法**：在 `menu_processor.lua` 的 Return 分支（两处）加判定 —— 既然已经确定
  「不是完整编码」，回车就不该有任何「提交」语义：把已输入的数字原样上屏、清空
  composition，然后 **`return 2` 把回车放行给应用**。
  必须是 `return 2` 而不是 `return 1`：`return 1` 只是吞掉按键，换行就丢了。
* **配套**：`vmenu_core.lua` 新增 `M.FAV_MIN_KEY = 3`，把「编码最少几位才算数」
  收敛成唯一出处（`fav_hit` 预览与 `digit_prefix` 共用）。
  注意 `digit_prefix` 的**有效门槛仍然是 1 位**，不能跟着改成 3 —— 否则第 1 个 `1`
  会走原生直接上屏，后面再没有 composition 可续接，编码 `131` 永远打不出来。
  这条**写进注释**了，免得以后有人「统一门槛」时踩回去。
* **真机验证**（干净构建，`tmp/test-enter2.ps1`）：

  | 输入 | 回车后文档内容 | 说明 |
  |---|---|---|
  | `1` + 回车 | `1\r\n` | 数字上屏**且换行**（修复前只有 `1`，无换行） |
  | `13` + 回车 | `13\r\n` | 同上 |
  | `131` + 回车 | `13122500717` | 完整编码 → 上屏常用语，**不**换行 |

  日志可见判定路径确实触发：`[vmenu] 数字未打满，回车=上屏数字并换行 <1>`。

#### ② 符号面板切大类时文字重影（旧字没擦掉，叠在新字上）

* **根因**：`WeaselIPCData.h` 的 `Context::operator==` 只比了 `preedit` / `aux` /
  `cinfo`，**没有比 `grid_cols` / `grid_2d` / `pick_cats`** —— 而这三个正是 vmenu
  加进来的字段。`WeaselPanel.cpp` 的重绘门槛是唯一一处
  `if (m_ctx != m_octx) { m_octx = m_ctx; RedrawWindow(); }`，于是当切大类只改动了
  这三个字段、可见文本恰好相同时，`m_ctx == m_octx` 被判成「没变化」→
  **`RedrawWindow()` 被跳过** → 上一帧的字留在屏幕上，新一帧再画上去，就是重影。
* **修法**：把这三个字段补进 `operator==`。
* **真机验证**：6 倍放大「颜文字」高亮块，修复前 vision 描述为
  「a distinct pixel-level artifact where the text appears to have a double outline,
  creating a smeared or ghosted effect」；修复后为
  「sharp and clear, with no visible artifacts such as double outlines or ghosting」。
  另用 `tmp/ghost-test.ps1` 做「慢速切换 vs 快速切换」白像素计数对比，
  四个大类 `1319 / 1227 / 1227 / 1242` 两种节奏**完全一致**
  （若有残留叠字，快速那组会明显偏大）。

### 排查过程中修掉的三个测试环境坑（免得重踩）

1. **微信输入法（`wetype*`）抢 IME 槽** —— 开机自启，会把 Weasel 的输入抢走。
   表现是「按键完全进不了 IME」、Rime 日志一行不出，看起来像 IME 坏了。
2. **裸 `SetForegroundWindow` 会被 Windows 静默拒绝** —— 当前台是别的进程时直接
   返回 false，**按键全部落到那个程序里**。必须用 `AttachThreadInput` 借前台线程
   再抢。本轮踩到时整轮测试按键打进了记事本/Chrome，表现得像「IME 没反应」。
3. **`PrintWindow` 抓不到面板** —— 面板是 layered window
   （`WeaselPanel.cpp` 的 `ModifyStyleEx(WS_EX_TRANSPARENT, WS_EX_LAYERED)`），
   `PrintWindow` 对它返回全黑（实测抓到 8 张全 0 像素）。必须用
   `Graphics.CopyFromScreen`。

## [0.2.33] - 2026-10-05

### 修复 · v5 符号面板两个遗留 bug：大类行不居中 + 颜文字串进大类行

用户复报（原话）：「这个 v5 在选择颜文字的时候，它还是不会在中间，同时下一行的
候选词中的第一个会移到最上面那一大栏里面」。上一版 `213a91d` 只治了症，没治本。

* **根因 ①（大类行不居中 / 每栏跳）**：`col_width` 是**全局**的 —— 它取当页 45 个
  候选里最宽的那一格。颜文字（如 `(╯°□°)╯︵ ┻━┻`）动辄 250~300px，于是切到
  「颜文字」大栏时 `col_width` 从 120 暴涨到 191，而**大类行那 4 格也用同一个
  `col_width` 排位**，整组宽度跟着变 → 居中位移 `dx` 每栏都不一样 → 看上去
  「不在中间」。修法：给大类行单独量一个 `tab_col_width`，只按「常用字符 / 符号 /
  希腊字符 / 颜文字」这 4 个词的自然宽度算，**与颜文字内容完全无关**；格子位置改为
  **累加**（`cell_l = 行首 + Σ 前面各格宽度`）而不是 `列号 × 格宽` —— 因为大类行前
  4 格用 `tab_col_width`、后面几格用 `col_width`，两者不同，用乘法会把第 5 格算飞。

* **根因 ②（下一行第一个候选跑进大类行）**：两层原因叠加。
  1. **`draw_cols` 被减掉**：`col_width=191` 时 `9 × 191 = 1719 > row_budget(1379)`，
     原逻辑把 `draw_cols` 从 9 减到 7 → 每行第 8、9 格 `SetRectEmpty`，固定 9 列
     网格结构被破坏，大栏行也跟着少画，看起来就是「下一行的候选挤上来了」。
     修法：符号面板**绝对不能减列**（颜文字宁可溢出/裁切也不能动网格结构）。
     顺带把 `max_width_of_rows` 的几处累计也一并绕过，并在最后**权威钉死**
     框宽 = `offsetX + real_margin_x + row_budget`（否则 cat4 会被撑到 2477px）。
  2. **候选顺序被 librime 重排**：`yield_pick` 产出顺序本是
     `[0..3] 4 个大类 → [4..8] 5 个零宽占位(U+200B) → [9..44] 36 个小栏`，
     但 librime 合并各 translator 候选时**按 quality 排序**，而所有 vsym 候选的
     quality 一模一样 → 排序不稳定。**实测 dump 取证**：第 5 格（索引 4）被塞进
     一个颜文字 `(；一_一)`，零宽占位被挤到 5..8 —— 那个颜文字就被画进了大类行的
     格子里。在 lua 侧给每个候选递减 quality **试过但无效**（quality 透不到前端），
     所以改为在前端按**内容特征**兜底：记一张「位置 → 原始下标」重映射表
     `vpick_remap`，把「第 4 格之后、还留在第 0 行里的可见内容」与后面第一个
     零宽占位**对调**，颜文字即回到小栏行第一格。

* **伴随修复**：大类行的高度不再沿用 `height_of_rows[0]`（会被颜文字撑大，
  面板 356 → 363），改为只按 4 个大类自己的 `label/text/comment` 矩形高度取 max。

* **实测数据**（`D:\weasel-build\weasel\WeaselUI\HorizontalLayout.cpp` 的
  `final.txt` 内部 dump，居中后的最终矩形，4 个大类**逐像素一致**）：
  ```
  tab_col_width=120  tabs=4  contentW=1124（cat4 的 col_width=191 也不影响）
  tab0 rect=(333,12,431,37) w=98
  tab1 rect=(453,12,551,37) w=98
  tab2 rect=(573,12,671,37) w=98
  tab3 rect=(693,12,791,37) w=98
  ```
  整组 333..791，中心 **562**；可用区 12..1112，中心 **562** → **偏差 0**。
  屏幕上（150% 缩放）选中高亮块左缘恒为 **490 / 670 / 850 / 1030**，
  宽度恒为 **169~170px**（修复前 cat4 是 **277px**、位置跳到 1135）；
  面板尺寸 4 个栏统一 1686 宽（修复前 cat4 会被撑到 2477）。

* **顺手清掉的临时诊断**：`RimeWithWeasel.cpp` 的 `menu-order.txt` dump、
  `lua_menu.lua` 的 `yield-order.log` 写入、`vmenu_core.lua` 的 `M.PROBE`
  （逐键写盘，已改回 `false`）、`menu_processor.lua` 的 ESC 耗时探针。


## [0.2.31] - 2026-10-04

### 修复 · v5 符号面板「大类行」在颜文字栏整体右偏 36px（新增 `ctx.pick_cats` 协议）

* **诉求**（用户原话）：「v5功能能不能将最上方的大类改为默认在中间并且不随候选框大小而变化」。
* **两处改动**（都在自编 DLL 里，改完必须重编 `WeaselTSF` 并**重启目标程序**才生效）：
  1. **面板宽度钉死**（`WeaselUI/HorizontalLayout.cpp`）：符号面板（`ctx.grid_2d == 3`）第 1 行不再
     「按内容算宽」，而是固定成 `row_budget`（主题 `style/layout/max_width`）。这样切大栏时
     面板宽度恒定 —— 实测 4 个栏都是 **1686px**（改之前会跟着当页最宽的候选伸缩）。
  2. **大类行整组居中**：算一次统一位移 `dx`，把第 1 行的 `_candidateRects` /
     `_candidateLabelRects` / `_candidateTextRects` / `_candidateCommentRects` **四套矩形一起平移**
     （`_candidateRects` 是高亮块也是鼠标命中区，只移文字会让高亮块掉队），再重算
     `_highlightRect`。
* **踩到的坑（本轮真正的 bug）**：大类个数原来靠「本格自然宽度 × 4 ≥ 格宽」猜占位空格。
  但格宽 `col_width` 是由**当页最宽的候选**定的 —— 颜文字那一栏格宽涨到 191，
  第一个表情（99px）满足 `99×4 ≥ 191`，于是被误判成**第 5 个大类**。整组宽度多带一格，
  `dx` 从正确的 179 变成 84，**大类行整体右偏 36px**。
  * 修法：**服务端下发真实的个数**。`RimeWithWeasel.cpp` 新增 `ctx.pick_cats`（= `kPickTabs` 4，
    不在符号面板时发 0）→ `include/WeaselIPCData.h` 加 `Context::pick_cats` →
    `WeaselIPC/ContextUpdater.cpp` 解析 → `HorizontalLayout.cpp` 优先用它，**拿不到才退回按宽度猜**。
    走文本协议，老服务端不发这一行 = 保持 0 = 老行为，新旧混装不会错乱。
* **验证**（真机 + 隔离 `VP-TOP` 测试窗 + 按键级截图；本机显示缩放 150%，量坐标前必须先
  `SetProcessDpiAwarenessContext`，否则 `GetWindowRect` 给逻辑坐标、`CopyFromScreen` 要物理像素，会截歪）：
  * 面板宽度：切遍 4 个大类 = **1686 / 1686 / 1686 / 1686**（颜文字那栏高 363，其余 356）；
  * 大类行居中：选中栏高亮块位置 490..659 / 670..839 / 850..1019 / 1135..1411，
    格距恒定，整组中心与面板中心（843）相差 ≤ 3px；
  * 在截图的大类行上叠一条面板中心红线：**4 个栏都正好落在「2 符号」与「3 希腊字符」之间**；
  * 服务端探针实测 `tabs=4`（改前颜文字栏是 `tabs=5`）；清掉探针重编重装后行为不变。

### 新增 · V1 设置窗口「语音输入」页：重启悬浮球按钮

* **诉求**（用户原话）：「还有这个语音输入法的v1设置中增加重启悬浮球的功能」。
* 页面上新增一张「语音输入（悬浮球）」卡片：实时状态（运行中 + PID / 未运行）+ `↻ 重启悬浮球`
  + `刷新状态`。改过「识别设备 / 线程数」后不必再去任务管理器或重启整个输入法，点一下即可。
* 实现（`VMenuSettingsSrc/PagesSetVoiceMi.cs`，C# WinForms —— **界面类特性一律加在这里，
  不要再往 `vmenu-settings-gui.ps1` 加**，那个现在只留 QA 模式）：
  * `OverlayProcs()` 同时查 `VoiceOverlay.exe` 与 `pythonw.exe … voice-overlay.py`（**两个都要杀** ——
    只杀一个会留下另一个占着单实例互斥量，新进程一起来就自杀）；
  * `OverlayRootPids()` 只把「父进程不是另一个悬浮球进程」的算作根进程用于**显示**：
    打包版是 PyInstaller onefile，一个悬浮球在任务管理器里是**两个** `VoiceOverlay.exe`
    （引导进程 + 它 fork 的真身），状态行显示两个 PID 会让用户以为开了两个；
  * `RestartOverlay()` **迭代杀**（每 200ms 重新枚举补杀，引导进程可能在首轮枚举之后才 fork 出子进程）、
    等进程真的退出、再拉起、最多等 10 秒确认真起来了才报成功；全程按钮置灰 + `DoEvents()` 防连点。
* **实测**：旧 PID 20412（源码版 pythonw）→ 点按钮 → 新 PID 18880（打包版，父进程 = 设置窗口）
  + 子进程 25884；再杀光后点「刷新状态」→ 状态变「未运行 —— 按住快捷键不会有反应」；
  点「重启悬浮球」从「未运行」也能拉起来。

## [0.2.30] - 2026-10-01

### 修复 · 用户报障五连：`jian` 被拆读音、数字常用语没预览、展开栏 ↓ 选词、光标、`13` 静默候选态

1. **词组前置不再拆「整串单音节」的读音**（问题2，原话：「再输入如jian的拼音的时候会默认在ji和an中分开 无法轻易输入'键'」）：
   * 根因：`jian` 本身就是一条完整读音（键）。`phrase_first` 把「积案（ji an）」提到第 1 位后，预选拼读跟着首位候选走（librime `composition.cc GetPreedit` 直接取 `cand.preedit()`），预编辑区从 `jian` 变成 `ji an` —— 既拆了读音，又把自然首选「键」埋到第 9。
   * 修法（`phrase_first.lua`）：首位是**非词组**、`start==0 && _end==#输入`（把整串完整覆盖、没有尾巴）、且 preedit 里没有音节分隔符（空格 / 撇号，speller `delimiter: " '"`）→ 整串就是一个单音节读法，**跳过前置**，原样保持 librime 排序并记日志 `词组前置跳过：整串单音节 <键>（输入 jian）`。
   * 实测：`jian` → `1 键`（preedit `jian` 不再拆开，积案回落到自然位）；`ceshi` → `1 测试 2 侧视 3 侧室 4 策士 5 测`（首位只读了半个输入，照常前置）；`zhongguo` → `1 中国`；`xian` → `1 先`（与 `jian` 同类同修 —— 0.2.27 验证过的「西安第 1」按此规则收回，preedit 保持 `xian` 不拆）；`zh`/`sh` 缩写同样保持单字在前，续打更顺。
2. **纯数字编码从第 1 位就出「常用语预览」**（问题3 + 问题5，原话：「现在没有完成之前说的数字常用语如131」「再输入13的时候会默认启动（不显示候选词）的候选词模式」）：
   * `vmenu_core.fav_hit`：纯数字编码不再要求满 3 位 —— 只打了 `1` 就前缀命中（使用说明 376 行），且只匹配**纯数字**编码（不蹭 `wsl123` 这类字母+数字编码）；字母编码仍是满 3 位，规则不变。
   * `menu_filter`：纯数字编码直接**只 yield 那一条预览**，不掺 librime 候选 —— 保证「候选栏只有一条『常用语预览』、没有序号」（使用说明 378 行；服务端 `_VMenuSeqMode` 要 `candidates==1` 才不画序号）。
3. **数字编码 + 标点：先上屏数字，标点照常全角**（第 2 条的必修配套）：
   * 预览候选存在之后，librime 的 punctuator 提交的是「当前选中的候选」—— 不拦的话 `13` + `.` 会把整条常用语 `13122500717。` 打出去（第二十轮 digit_cand 在时靠「数字候选占第 1 位」侥幸正确；二十一轮删掉后候选栏是空的也没暴露；这轮预览一上就必然炸）。
   * `menu_processor` 数字分支新增标点拦截：`,` `.` `:`（方案 `punctuator/digit_separators: ",.:"`）→ `commit_text(数字 + 全角标点)` 一次上屏并吞键（**不能**「先上屏数字再放行标点」：空输入 + 提交历史是数字 raw 会踩 librime `ConvertDigitSeparator`，标点被留在输入框里组成 `.1` 垃圾、后续数字再撞出一串错字 —— 实测回归过一版）；其余标点（`?` `!` `<` `/` …）→ 数字先上屏、清空输入后放行，punctuator 在空输入下走通用路径正常插入全角标点。`ascii_punct` 开着时 `,` `.` `:` 用原字符。
4. **问题1（展开栏 ↓ 选词）与问题4（左右键进文字中间）复测通过，本轮无需再改代码**：
   * `shi` + `↓` `↓` → 高亮落到第 2 行（4×9、1–9 标签只画高亮行），行内数字 `3` 上屏「时」（`shots\f1-a.png`/`f1-b.png`）；
   * `着是测试` + `1` + `←` `←` + `Backspace` → 文档 `着是测1`，本轮新日志 `数字编码光标逃逸 <1>`（0.2.27 的修复在本轮改动后仍然生效）。
* **验证**（真机记事本 + UIA 读回文档 + `vmenu-debug.log`）：
  * `131`+回车 → 整条 `13122500717`（11 字符）；`1`+回车 → 字面 `1`；`1,2,3,4,5` → 字面 `12345`；
  * `13`+`.` → `13。`、`13`+`-`/`=`/`+` → `13-`/`13=`/`13+`、`131`+`.` → `131。`（回车仍是唯一上屏整条的键）、`13`+`;` → `13；`；
  * `1`、`13`、`131` 候选栏均只有一条 `13122500717 常用语`、无序号；
  * 回归：`wsl` 预览仍在第 2 位（`shots\fj-a.png`）、`ws`+回车仍上屏字面 `ws`、`v` 菜单正常、日志无 error、纯拼音打字不受影响。

## [0.2.29] - 2026-10-01

### 新增 · v5「符号面板」（大栏 × 4×9 小栏，默认展开）+ 原「原符号」顺延为 v6

* **诉求**（用户原话）：「为v功能添加颜文字，v5（原来的v5放到v6） 功能是点击后可以选择首先是大栏：常用字符（加减乘除上下左右等）、符号（如货币等）、希腊字符、颜文字 等 默认是开启展开栏 同时展开栏不要去用原来的分布，独立最上栏是大栏，然后可以左右键选择，小栏可以用上下左右键选择，然后如果光标在小栏里就左右键改为在小栏里左右选择（如果到边界处就换行），如果是大栏就用左右键选择大栏，下键去小栏选择，上键关闭窗口，然后小栏的预览默认4*9 以上这些 还有bug也要修」。
* **入口**：`v` 菜单第 5 项「符号面板」（内部编码 `vpick`）；原 v5「原符号」原样挪到**第 6 项**（仍 = 输入回到 `v` + `set_raw`，行为不变）。菜单从 5 项变 6 项（`lua_menu.lua` 的 `yield_v`）。
* **数据**：新增 `src/lua/vmenu_symbols.lua` —— 4 个大栏：`常用字符`（加减乘除、大小关系、根号求和积分、箭头方向）、`符号`（货币 · 排版标点 · 图形符号）、`希腊字符`、`颜文字`；`lua_menu.yield_pick` 按页切片，一屏 = **大栏 9 格（4 真格 + 5 个零宽占位）+ 小栏 4×9 = 36 格，共 45 格 × 9 列**（`menu_filter` 只做「全量放行 + 空页自愈」，不再套列表模式的 6 格窗口）。
* **导航**（服务端 `RimeWithWeasel\RimeWithWeasel.cpp` 新增的 `vpick` 分支，方向键/数字/空格回车全部接管）：
  * **大栏**：`←` `→` 换栏首尾循环、数字 `1`-`4` 换栏、`5`-`9` 忽略、`↓` 落到**同列**小栏、`↑` = 关闭（`clear_composition`）；空格 / 回车 = 选中该栏（翻到对应小栏页）。
  * **小栏**：`←` `→` 逐格移动且**到边界换行**、`↓` `↑` 上下行移动、第 1 行 `↑` 返回大栏、最后一行 `↓` 翻页；数字 `1`-`9` = 上屏该行第 N 格；空格 / 回车 = 上屏高亮格；`Esc` 关闭。
  * **翻页**：`+` `-` `=` `PageDown`，翻页后高亮自动回到**同一列的第 1 行**（`9 + col`）。
  * **鼠标**：点第 1 行 = 换栏，点小栏格 = 上屏该格。
* **两处修复**（本轮实测发现的 bug）：
  1. **进入面板时高亮不在大栏**：librime 的 `highlighted_candidate_index` 会**跨组合残留**（上一次输入留下的下标跟着 `replace_input` 一起带进来），于是首颗方向键/数字键作用在错的行上。修法：`RimeWithWeasel.h/.cpp` 新增 `_PickEntryPin(session_id)` —— 仅在 `m_pick_active` 由关变开的那一次，把高亮钉到当前大栏（`highlight_candidate_on_current_page(session_id, _PickGetCat(...))`），在 `_Respond` 里 `get_context` **之前**调用；调用失败会在下一次 `_Respond` 重试（只在成功后才置位），退出面板后 `m_pick_active` 清零，不影响普通打字。
  2. **小栏最左一格 `←` 死路**：原实现撞到第 1 格直接吞键，用户要求「到边界处就换行」；改为 `target < 9` 时回绕到**大栏**（`target = _PickGetCat(...)`），与第 1 行 `↑` 的语义对齐。
* **顺带修文档**：README 菜单表补上第 5 项符号面板、第 6 项原符号，并纠正「快捷输入」的编号（`v`→`3`，原文一直写 `v`→`5`）。
* **验证**（真机 + 隔离的 `VP-EDITOR` 测试窗 + 按键级截图，`tools\vpick-test.ps1`；本机另有两个并行会话在抢焦点，故每颗键都先抢焦点、每步都截屏 + UIA 读回文档）：
  * 入口高亮落在大栏（`shots\vp\crop-t1-b.png`、`crop-r3.png`，标签 1-4 只画在高亮那一行）；
  * `↓` 落到同列小栏（`crop-c4`/`crop-c5`），数字探针 `DOC[k4]=[$]` = 第 2 行第 1 格上屏；
  * 大栏 `←`/`→` 换栏循环（`crop-pr-c`、`crop-x3` → 「希腊字符」），大栏数字 1-4 换栏、5-9 忽略（`DOC[x3]=[]`、`DOC[t3]=[]`）；
  * 小栏数字上屏 `DOC[c6]=[+]`、`DOC[c14]=[≤]`（两个 `↓` 后回车上屏第 2 行第 1 格），空格上屏 `DOC[y4]=[+]`；
  * 小栏最左 `←` 返回大栏（`DOC[c19]=[]` —— 已回到大栏，数字 `1` 只换栏不上屏）；
  * `Esc` 关闭面板（`crop-k8`），关面板后文档无泄漏（`DOC[p10]=[]`、`DOC[p11]=[]`）；
  * `=` 翻页（`crop-r3` 第 1 页货币 → `crop-r5` 第 2 页 ✦♠♥…，高亮回到同列第 1 行「2 ♠」）、最后一行 `↓` 翻页（`crop-p9`：17 条的尾页 + 高亮「2」= 同列第 1 行）；
  * 回归：`v`→`6` 原符号仍可用（`DOC[g3]=[♯]`），`ni`/`hao` 普通打字候选正常且无串入文档（`DOC[n20]=[]`）。

## [0.2.28] - 2026-09-27

### 修复 · 候选行「概率出现」的错位残影（候选词被画到窗口左上角）

* **诉求**（用户原话）：「概率出现出图所示的错位」——截图里第 1 格「圣湖」上方多出一行幽灵文字（白色汉字 + 灰色内联拼音，如 `深 shen 湖`），压在蓝格上边缘之外的浅色背景上。
* **根因**：一行放不下时 `HorizontalLayout::DoLayout` 的「少放几格」会把被裁掉的尾部候选整格 `SetRectEmpty()`（rect = (0,0,0,0)，注释「不画 ≠ 挪走」），但 `WeaselPanel::_DrawCandidates` 的文本通道/背景通道**没有判空** —— `_TextOut` 拿到 `rc.left/top = 0` 就把那段候选词（含灰色内联拼音）画到**窗口左上角**，正好骑在面板上边缘；同一处空 rect 还被 `InflateRect` 撑成左上角的小色块，并在点击/悬停循环里形成假命中区。裁列只在「自然行宽 > 屏宽预算」时触发，所以是**概率性**的（如 `sheng.hu` 的带注音双字候选一排约 2000px 就会触发）。
* **几何实证**：抓到面板窗口 rect `(159,213)-(1206,287)`、`offsetX=offsetY=5`；用户截图里残影墨迹顶端 y=88 恰好 = 面板上边缘 93 − offsetY 5，即**正好从窗口原点 (0,0) 起笔**。
* **修法**（`WeaselUI\WeaselPanel.cpp`）：
  1. 文本通道：label / 候选词 / 注释三处画前判空 —— 候选词判 `left==0 && right==0`（只拦被裁格，保留格宽被压到 0 画「…」的合法窄格，`left>0` 不受影响）；
  2. 背景通道：候选影子环、非高亮底、悬停底、高亮底、mark 五处判空跳过；
  3. 点击 / 悬停 / 按下捕获三处命中判断判空跳过，消灭左上角假命中区。
* **顺带**（`WeaselUI\HorizontalLayout.cpp`）：裁列时保证**高亮所在列永不被裁**（`draw_cols = max(draw_cols, id%kGridCols+1)`）—— 否则键盘把高亮移到尾列时蓝格会整块消失、且那一格必然踩上面的空 rect。
* **验证**（真机记事本，`deploy-grid-dlls.ps1` 部署后重启记事本）：复现脚本 `_tmp-session\repro-ghost.ps1` 打 `shenghu` → preedit 自动切分成 `sheng.hu`、9 个带 `shen` 注音的双字候选一行放不下 → **改前**截图 `repro2.png` 左上角出现幽灵 `深 shen 湖`；**改后**同输入 `fix1.png`/`fix3.png`/`fix4.png` 左上角干净、序号 1–8 正常、无空洞、窗口 1526×73 无残影。

## [0.2.27] - 2026-09-27

### 新增 · 词组优先（单字整体后移）

* **诉求**（用户原话）：「在输入拼音的时候 首先输入的是词组 就让词组的词优先 单个文字放到后面较靠后」。
* **修法**：新增滤镜 `phrase_first.lua`（`src\lua\phrase_first.lua`），对**前 100 个候选**做一次稳定划分：多字中文词组整体前置（原序），单字/英文/标点紧随其后（原序），窗口之外原样续接，不重不漏。
  * 「词组」= 码点 ≥2、**不含 ASCII 字母/数字**（英文候选如 `OK`、`3D` 不参与）、**至少 2 个汉字**（排除 `——` 这类标点串与 emoji）。
  * 位置：插在 `v_filter` 之后、`predict_filter`/`pin_cand_filter` **之前** —— 预测词与用户置顶仍在重排之后，能继续压住第 1 位。
  * `long_word_filter`（只提前 2 个词、只到第 4 位）被它完全覆盖，已从引擎链撤掉（`rime_ice.custom.yaml` + `build\rime_ice.schema.yaml` + `patch-build-schema.ps1` 三处同步，并加了 VERIFY 断言：`phrase_first` 必须在、`long_word_filter` 必须不在）。
  * 窗口大小可用 `phrase_first/limit` 调（默认 100，最小 9）；窗口内没有词组时走快路径原样放行。
* **验证**（真机 + 按键日志）：`ceshi` → `1 测试 2 侧视 3 侧室 4 策士 5 测 6 侧`（词组全在前、单字紧跟）；`xian` 日志 `词组前置：窗口 100、词组 3 个，原首位 <先>`（改前首位是单字「先」，改后 `西安` 第 1）。

### 修复 · 数字编码时光标「移不出去」

* **诉求**（用户原话）：「比如输入 这是测试1 之后光标在1的位置无法直接移到测试中间的位置」。
* **根因**：打完中文后敲的数字会停在**纯数字编码候选态**（数字是常用语的编码），此时 `←` 只能在 `1` 这个输入框内部移动；顶到最左（`caret_pos==0`）后再按 `←`，librime 的 `Rewind` 会把光标弹回末尾 —— 光标永远出不了输入框。
* **修法**（`menu_processor.lua`，数字编码分支之后）：纯数字编码 + `Left` + 光标已在最左 → `commit_text(原数字串)`（**原样上屏，不是提交常用语**）+ `ctx:clear()` + `return 2`，把 `←` 交回应用，文档里的光标继续左移，再按 `←` 就能进到「测试」中间。
* **验证**：按键日志 `数字编码光标逃逸 <1>`；`这是测试` + `1` + `←` `←` + `Backspace` → 文档 `这是测1`（数字已上屏、应用光标确实左移了一格、退格删掉了「试」；旧版此路径退格会把整条数字输入清掉）。

### 确认 · 方向键拆拼音（已有行为，实测符合诉求，无需改动）

* **诉求**（用户原话）：「增加允许用方向键进行拼音的拆分……在输入 xian 的时候 如果光标在 xi1an 就显示 xi 的候选词」。
* **实测**（librime 1.13.1 原生 `navigator` + 本机 `default.yaml` 未覆盖其绑定）：输入 `xian` 按一次 `←` → 光标落在 `xi|an`（按音节跳一格），候选立刻变成 **洗 习 西 喜 系**（`xi` 的候选）；再按一次到最前；在光标处继续打字会插在光标位置（`xian`+`←`+`a` → `xia|an`，两下 `←`+`a` → `a|xian`）。
* 结论：这条**当前版本已经可用**，本轮未改代码；`↑`/`↓` 仍归候选格（展开/收起），`←`/`→` 在展开状态下由 Weasel 补丁移动高亮，不拆拼音。

### 已定位未修 · 长拼音分词/断句显示（等用户给具体复现）

* **复现到的现象**（按键探针读 `ctx:get_preedit()`）：
  1. **光标停在输入中间时**：前半段有音节分隔、**光标之后的原文直接粘在后面** —— `zhongguorenmin` 光标移到 8 → 显示 `zhong guorenmin`；移到 11 → `zhong guo renmin`。
  2. **尾巴不可拼读时**：`shenghuovv` → `sheng huovv`（候选「生活」的 `preedit` 到 `huo` 为止，剩余 `vv` 原样接上、**不带空格**）。
  3. **尾巴切分本身就不对**：`fanganng` → 顶部候选「烦啊农」的 `preedit` = `fang a nng`（`anng` 被切成 `a`+`nng`）。
* **根因**（`librime/src/rime/composition.cc` 的 `Composition::GetPreedit`）：`ConcreteEngine::Compose` 只对 `input.substr(0, caret_pos)` 做分段翻译；`GetPreedit` 先拼「各段候选的 `preedit`（带音节空格）」，再用 `input_.substr(end)` / `full_input.substr(end)` 把**没被候选覆盖的尾巴原样追加** —— 尾巴既不分音节、也**不补分隔空格**，于是看起来「断句错了」。
* **要改必须动 librime 的 `composition.cc` 并重编 WeaselServer**（最小改法：追加尾巴前若前文不以空格结尾就补一个空格；真正按音节切尾巴还要 prism/syllabifier 参与）。等给出具体输入样例后再决定改到哪一层。

## [0.2.26] - 2026-09-26

### 修复 · 打字卡顿（设置文件读盘落进按键热路径）

* **现象**：用户报障（原话）：「现在在输入的时候有轻微的卡顿」。
* **根因**：防误触功能（0.2.20 引入，本机 `misinput_protect=true`）在 `menu_processor.handle()` 里**每个按键调用 `read_misinput()` 两遍**（一遍问开关、一遍问阈值），每遍都是真实 `io.open(vmenu-settings.txt)` + 逐行解析 —— 本机实测打开该文件 ≈**1~2ms**，每个按键白付 2~4ms 还带抖动。0.2.7 给收藏读盘加了 TTL 缓存，但这条漏掉了，违反 `vmenu_core` 设计原则第 2 条「普通打字路径完全不读写文件」。
* **修法**：
  * `vmenu_core` 新增**设置文件 1 秒 TTL 缓存**（`settings_cached()`，与 `fuzzy_filter`/`en_gate` 的读取节流同构）：热路径每秒最多读 1 次盘；设置 GUI 改动最迟 1 秒生效（无感）；`write_page`/`write_misinput` 写成功后立即失效缓存。
  * `menu_processor` 防误触改为**一次调用**拿回开关+阈值两个值（读两遍 → 读一遍 → 配合缓存基本零读盘）。
* **新诊断（全部限速，绝不成为新的卡顿源）**：
  * **按键分段耗时**：整键 ≥5ms → `按键处理偏慢 … <res=… key=… pre/cur/push/rep rest=…>`（**每秒最多 1 条**），pre=取键名/组合键/Shift/防误触、cur=输入清空复位、push/rep=写入输入框、rest=其余，直接定位慢在哪一段；
  * **设置读盘 >1ms** → `设置读盘 …ms`（只有真的读盘才可能写）。
* **验证**：
  * fengari 单元测试（fake `io.open` 计数）：连读 10 次 `read_misinput` 只开 **1** 次盘（旧代码 10 次）；`settings_invalidate()` 与 `write_misinput()` 后立即重读到新值 —— `UNIT TEST PASS`；
  * 真机正常打字 15 键（`zhongguo shijie`）**零慢键**、候选/上屏全部正常（`*中国世界`）；
  * 回归通过：`Ctrl+V` 粘贴（`PERF_PASTE_OK_777`）、`v`→`Enter` 上屏字母 `v`、`v` 开菜单、`v`→`2` 进剪贴板。
* **遗留观察**：开 v 菜单的首键（`cur=="" → push_input("v")`）出现过 56~58ms 的慢键（`v`→`2` 21ms，疑似 `set_option` 触发整管线重翻译）——分段探针已就位，再出现时 `vmenu-debug.log` 会打出具体分段，按日志继续收敛。正常打字路径不受此影响（慢键日志 0 条）。

## [0.2.25] - 2026-09-26

### 修复

* **按下 `Ctrl+V` 会与输入法的 `v` 冲突（本该粘贴却打开了 v 功能菜单）**（用户报障原话：「现在按下 ctrl+v 会与输入法的 v 冲突」）。
  * **根因**：`handle()` 开头把 repr 的修饰符前缀统一截掉（`Control+v` → `v`），于是 Ctrl+V 落进「输入为空时按下 `v` → `ctx:push_input("v")`」分支，粘贴键反而把菜单打开了；菜单/列表里 `Ctrl+数字`、`Ctrl+A`/`Ctrl+C` 这类组合键同理会被误当成选择键。
  * **修法**（`menu_processor.lua`，截前缀之后立刻判断）：前缀里带**非 Shift** 修饰符（`control`/`ctrl`/`alt`/`super`/`meta`/`mod1`，大小写不敏感）→ `return 2` 原样放行，按键回到 Weasel 再交还应用（粘贴 / 复制 / 全选 / Ctrl+回车 全部恢复原生行为）；Shift 仍走原有「v 功能里吞掉 Shift 防 `commit_code` 泄漏」分支，不受影响。
  * ⚠️ **坑**：librime 实测的 repr 是 **`Control+v`（大写 C、全拼 `control`）**，不是注释里写的 `ctrl+v` —— 第一版只 `find("ctrl")` 永远匹配不上（`"control"` 里没有连续的 `c-t-r-l`），必须同时匹配 `control` 与 `ctrl`。真机 TRACE 日志（`vmenu-debug.log`）抓到 `raw<Control+v>` 才定位到。
  * **验证**（`ime-test.ps1` 真机按键 + 截图 + 日志）：记事本里 `Ctrl+V` → 上屏剪贴板内容 `PASTED_MARKER_9527`、**不开菜单**，日志 `放行组合键 <Control+v>`；`Ctrl+A`/`Ctrl+Esc` 同样放行。

### 新增

* **v 主菜单里按回车 = 直接输入字母 `v`**（用户诉求原话：「增加按下 v 之后按 enter 能直接输入正常的字母 v」）。
  * 主菜单的回车以前是「只吞掉、什么都不上屏」，想打个字母 `v` 只能切英文或退格重来；现在 `cur == "v"` 时回车 → `commit_text("v")` + `ctx:clear()`（`Esc` 取消仍然保留）。
  * **只对恰好是 `v` 的主菜单生效**：`vqi` / `vset*` 这些内部编码绝不能原样上屏（那正是 0.2.24 修的「回车泄漏 `vclip`」），列表型（剪贴板/常用语）回车照旧上屏高亮条目。
  * **验证**：记事本 `v` → `Enter` → 文档得到字母 `v`（窗口标题 `*v - Notepad`），日志 `主菜单回车 → 上屏字母 v`；回归 `v`→`2` 照常进剪贴板（预编辑「剪贴板」）。

## [0.2.24] - 2026-09-25

### 修复

* **打出 v2 后按回车会把内部编码 `vclip` 原样上屏（v3/v4/v 菜单同理）**（用户报障原话：「是在打出 v2 后按下 enter 会打出 vclip，v3 等也一样」）。
  * **根因**（读 librime 源码确认）：express_editor 把 Return 绑到 `Editor::CommitRawInput` → `ClearNonConfirmedComposition()`（弹掉未确认段、composition 变空且**不再重组**）→ `Context::Commit()` → `Composition::GetCommitText()` 段循环 0 次 → `input_.substr(0)` = 字面量 `vclip` / `vqi` / `vfav` 上屏。**与候选是否存在无关，按一次泄漏一次**（0.2.21 修的空格是概率，回车是必现）。
  * **修法**（`menu_processor.lua`，空格守卫之后新增回车分支）：列表型编码（`vclip`/`vfav`/`vsetc`/`vsetf`）回车 = 上屏当前高亮条目（拿不到候选就吞掉，宁可没反应也不泄编码）；静态菜单（`v`/`vqi`/`vset*`）回车只吞掉、不上屏——菜单文案（「设置」「剪贴板」）不是内容，不该敲进文档。
  * **验证**（`tools/v2-enter-paging-probe.ps1`，真机模拟按键 + 截图 + 日志）：A1 `v2`+回车上屏高亮条目、A2/A3 `v3`/`v` 回车后文档为空、A4 `v4` 上屏收藏、A5 空格回归；日志出现 `回车上屏高亮条目 <vclip>`、`回车取消（不提交内部编码） <vqi>`。

* **剪贴板（v2）候选词无法翻页、没法继续选下一个候选**（用户报障原话：「剪切板的候选词无法翻页 没有办法继续选择下一个候选词」）。两条根因叠加：
  * **根因一（↓↑ 不翻页）**：自编服务端补丁只在高亮越界（末行按 ↓、首行按 ↑）时才把按键放行给 Lua，而旧的 `menu_processor` 在列表模式只吞掉 ↑、从不调 `page_next` → 末行再按 ↓ 毫无反应。
  * **根因二（按 + 直接关掉列表）**：主键盘 `+` 是 Shift+=，librime 的 `KeyEvent::repr()` 会把修饰符拼在名字前（`shift+plus`，客户端虽把键码转成 XK_plus 但 Shift 位仍在）→ `is_next` 里 `repr == "plus"` 的**精确匹配全部落空** → 按键一路漏到 `return 2` → express_editor `DirectCommit` → **整段被提交、候选窗直接消失**（用户看到的就是「按 + 没翻页反而列表没了」）。
  * **修法**：① `handle()` 开头统一截掉 repr 的修饰符前缀（取最后一个 `+` 之后的名字），`plus`/`equal`/`Return`/`space`/`Down` 等所有精确匹配对 Shift/Ctrl 组合键同时生效；② 列表模式补整屏翻页：末行放行下来的 ↓ → `page_next`、首行的 ↑ → `page_prev`（第 1 屏吞掉、保持「按上键不收起」），补丁在放行后把高亮摆回同列。
  * **验证**：B1 连按 ↓ 截图（第 1 屏 1–6 条 → 第 2 屏 7–12 条）；B2 `Shift+=` / `=` / `-` / `PageDown` / `PageUp` 逐键截图 + 页码日志（page 0→1→2→3→2，末页 668x75 仅剩 2 条）；B3 翻页后按 `1` 精确上屏第 7 条剪贴板内容。

* **在 v 功能里点按 Shift（含「按 + 翻页」带出的那一下）会把内部编码原样上屏并切到英文**——`vclip` 泄漏的第二条路径。
  * **根因**：`default.yaml` 配的 `ascii_composer/switch_key/Shift_L: commit_code`——**500ms 内点按 Shift**（中间没夹别的键，或夹的键被本处理器吃掉，正是「按 +」）→ `AsciiComposer::SwitchAsciiMode` → `ClearNonConfirmedComposition()` + `Commit()` → 与回车同一条 `input_.substr` 路径 → 字面量 `vclip` 上屏，同时 `ascii_mode` 被置真。
  * **修法**（`menu_processor.lua`）：v 系编码 / 原符号组合期间，把 Shift 的**按下与松开**一律吞掉（`ascii_composer` 记不上「Shift 按过」，松开时不会触发切换）；非 v 场景（普通打字点按 Shift 切中英文）不受影响。
  * **验证**：D1 `v2`+点按 Shift 文档为空、列表仍在（1059x219）、紧接着 `shi`+空格仍出「是」（英文模式没被误切）；D2 `Shift+回车` 上屏高亮条目不泄编码；D3 `Shift+A` 不泄漏；R3 正常打字里点按 Shift 依旧能切中英文（原生行为保留）。

### 新增

* **真机探针脚本**：`tools/v2-enter-paging-probe.ps1`（回车泄漏 + ↓↑/+/=/PageDown 翻页 + 翻页后数字选词 + Shift 泄漏 + 标点扫描，全程截图 `panel-b*.png`）、`tools/punct-commit-probe.ps1`（v2 内敲标点是否误上屏的定点复测）、`tools/final-regression.ps1`（普通打字、网格展开/收起、原生 Shift 切换、v2 空格/回车/翻页/退格回归，截图 `final-*.png`）、`tools/quick-state-probe.ps1`（输入法状态速查）。

## [0.2.23] - 2026-09-25

### 新增

* **前后鼻音模糊输入（an/ang、en/eng、in/ing、ian/iang、uan/uang），模糊命中的候选在词中间用灰色小字标出真实拼音**（例：输 `yinda` 出 `应 ying 答`，上屏仍是纯净的「应答」）。
  * **拼音层**：`rime_ice.schema.yaml` 的 algebra 取消 10 条 derive 对注释（三份镜像同步；`patch-build-schema.ps1` 增加预扫描——`engine/filters` 里缺 `lua_filter@*fuzzy_filter` 才插入，且 VERIFY 步骤校验其存在），prism 层永久支持模糊拼写（部署日志 54,040B prism 已确认重建）。
  * **开关层**：新 lua 过滤器 `fuzzy_filter.lua`，注册在 `engine/filters` **第一位**（corrector 之前，避免 `［提示］` 被清掉）。读 `<user_dir>/fuzzy-settings.txt`（`nasal=true|false`，默认 true，每秒至多读一次，读失败维持当前值）；关闭时丢弃仅前后鼻音不同的候选，开启时保留并把真实拼音写进 comment 的内联标注协议 `\2<码点位>:<拼音>;…`（`应答` → `\21:ying`）。非纯字母输入（v 菜单、符号等）整段放行。
  * **渲染层**：WeaselUI 新增 `InlineAnnot.h`（`Parse` 解析 `\2` 协议 / `BuildRuns` 按 UTF-8 码点切词插入拼音段，兼容代理对），`HorizontalLayout.cpp` 自然宽度按 runs 计（词段用候选字体、拼音段用注释字体，间隔 `max(2, hilite_spacing)`），`WeaselPanel.cpp` 文本遍里逐 run 绘制（拼音垂直居中、灰色注释色），协议命中时不再画尾部 comment。
  * **设置 GUI**：「设置与缓存」页顶部新增「前后鼻音模糊输入」卡片（勾选 + 状态绿字 + 说明），勾选即写回 `fuzzy-settings.txt`，下一次按键生效，无需重新部署或重启输入法。
  * **验证**：开——`yinda → 1 应 ying 答 …`（灰字位于词中间、布局等宽）；关——`yinda → 1 瘾大 2 因打 …`（应答/硬打消失）；上屏——选中模糊词提交 `硬打`（U+786C U+6253，无拼音/协议残留）；GUI——勾选往返 `true→false→true` 实写文件、状态标签同步；回归——网格 9 列、v 菜单 `功能菜单`、普通输入正常。
* **模糊词降权排序 + 开关读取修复（同日追加）**。
  * **排序**：开启时除模糊命中外一切候选保持原序，仅把模糊命中的候选整体挪到「最后一个精确命中」之后——实测 `yinda → 1 瘾大 2 因打 3 硬 ying 打 4 应 ying 答 5 应 …`：精确词在前、模糊词紧随其后（仍见首页、带灰色拼音）、长尾单字位置不变；`jia` 等无模糊对的输入顺序完全不变；关闭时行为与改前一致（模糊词消失）。
  * **修复**：`fuzzy_filter.lua` 的 `read_switch` 原来只读**第一行**匹配 `nasal=`，而设置 GUI 写出的文件首行是注释标题（`# 前后鼻音模糊输入…`）→ 开关实际失效（改了文件 filter 读不到）。改为读全文匹配后，带注释头的文件实测开/关均即时生效。

## [0.2.22] - 2026-09-24

### 修复

* **展开栏翻到第 2 页后收起、再展开，会停留在收起前那一页**（用户报障原话：
  「翻开到第二页 …按上键…关闭，然后再次打开…会默认打开之前关闭的时候显示的展开栏，
  关闭后重新打开无论如何显示默认的第一页」）。
  * **根因**：页码存在会话级 option `vmenu_page_0..15` 里；`grid_key` 的收起分支
    （第一行按 `↑`）只写 `vmenu_grid=false`、**不清页码**，重新展开时
    `menu_filter.window_of` 仍按 `old page × lim` 取窗口起点 → 恢复到关闭前那一页
    （同理收起后的单行也会停在第 2 屏的第 10–18 个候选）。
  * **修法**（`vmenu_core.lua` `grid_key`，纯 Lua、无需重编 Weasel）：
    **展开的瞬间**（`↓` 从收起态展开）与 **收起的瞬间**（`↑` 第一行收起）都先
    `page_reset` 再写 `grid`——中间帧始终是「第 1 屏」的正常画面；`page_set` 自带
    「值没变不写 option」守卫（页码本来就是 0 时只多一次 get_option、零额外重翻译），
    `pcall` 隔离保证展开/收起动作本身必完成；两处各加一条 `debug_log` 记录复位前页码。
  * **验证**：新脚本 `tools/grid-page-verify.ps1`（真机模拟按键）——A 基线 `shi`→`1` 得 `是`；
    B 展开(663x190)→`=` 翻第 2 屏→`1` 得 `式/室`（证明翻页生效）；C 第 2 屏→`↑` 收起(592x49)
    →`↓` 重展开(663x190)→`1` 得 `是`（== 基线，**bug 已修**）；D 收起态直接按 `1` 也得 `是`；
    E 回归 `shi`+空格正常上屏；F 日志见 `收起网格：复位前 page=1` → `展开网格：复位前 page=0`。
    回归探针 `v2-space-verify.ps1` 同样全过（vclip 空格/数字/退格不受影响）。

## [0.2.21] - 2026-09-24

### 修复

* **v2 剪贴板里按空格有概率把内部编码 `vclip` 原样上屏**（用户报障原话：「v2按空格会有概率出现vclip」）。
  * **根因**（读 librime 源码确认）：`vclip` 这类 v 系编码没有分支接空格，按键一路放行到
    express_editor → `Editor::Confirm` → `Context::ConfirmCurrentSelection`；一旦按下瞬间
    `GetSelectedCandidate()` 为 **nil**（菜单重建空窗 / 高亮下标越界 / 剪贴板缓存被
    clipboard-sync 重写的瞬间），该函数回退成「确认原始输入」→ `ctx->Commit()` →
    `Composition::GetCommitText` 对没有候选的段直接取 `input_.substr(...)` → 字面量 `vclip`
    上屏。菜单正常时按空格本应上屏高亮条目 —— 「有概率」就是撞上 nil 候选窗口的概率。
  * **修法**（`menu_processor.lua`，紧跟「退格整条取消」分支）：v 系编码的空格先问
    `ctx:get_selected_candidate()` —— 有真候选 → 照旧放行（rime 正常确认 = 上屏高亮那条，
    与普通选词手感一致）；拿不到候选 → **吞掉空格**（宁可这次没反应，也绝不把内部编码打进文档）；
    pcall 异常 → 退回原行为，不误伤正常上屏。
  * **验证**：新探针 `tools/v2-space-probe.ps1`：v2+空格 ×6（150–1200ms 变时序）、下移高亮后空格、
    `+` 翻页后空格、回车 —— 全部无 `vclip` 泄漏，空格仍正常上屏高亮条目。
    改 Lua 后需重启 `WeaselServer`（Lua 在服务进程启动时加载）。

## [0.2.20] - 2026-09-24

### 新增

* **防误触（可调阈值）**：两次按键间隔 < 阈值 → 第二下直接吞掉（不进任何分支、绝不上屏）。
  配置为 `vmenu-settings.txt` 的 `misinput_protect` / `misinput_interval`（推荐 30ms），
  `menu_processor.handle()` **每次按键开头实时读取** —— 设置面板保存后立即生效，不用重启。
* **设置窗口新增「防误触」标签页**（开关 / 滑块 / ↺恢复推荐30ms / 保存），读写同两个字段（`56333bd`）。

### 修复

* **剪贴板路径修复**：同步脚本统一以 `D:\rime-sandbox\clipboard-cache.txt` 为准（同 0.2.20 提交）。
* **看门狗进程风暴**（`6974be7`，powershell 一度涨到 200+ 进程，把输入法拖到「无法使用」）：
  * 根因：PS 5.1 的 `Get-Process` **没有 `CommandLine` 属性**，守护脚本「查已有实例」恒失败 →
    每轮监测都重新拉起新实例，无限增殖。
  * 修法：检测改用 `Get-CimInstance Win32_Process` + 排除自身 PID + **5 秒重生冷却** +
    单实例命名互斥体（`RimeVMenuWatcher` / `RimeClipboardSync` / `RimeVMenuSettingsGui`）。
  * 教训：结束进程的匹配串不能字面量写在自己的 `-Command` 里（会匹配到自己），要运行时拼装、
    并排除 `-Command` 进程与自身 PID。

## [0.2.19.1] - 2026-09-24

### 修复（常用语提交规则，第二十二轮）

* **纯数字编码**（如 `131`）：打完按 **Enter** = 直接上屏该条常用语；按空格**不**提交
  （吞掉，不再落进 `selector`）。
* **字母编码**（如 `wsl`）：Enter 不提交常用语（只靠候选栏数字键 `2` 选）。
* 两条规则都由 `menu_processor` 显式接管，不再依赖「整屏只有一个候选时回车上屏」的巧合。

## [0.2.19] - 2026-09-19

### 收起态框跟着候选词走 / 展开态同步最长候选 / 数字编码去掉「数字本身」候选与序号

用户原话（紧接着 0.2.18 的三条又追加了两条）：

> 1. 在不开启折叠栏的时候候选词框的大小跟随这个候选词
>    打开后就同步成最长的候选词
> 2. 同时限制候选词整条栏的最长长度 如果超出就删除部分候选词
> 3. 把第一个 131 删除 只留下第二个（这个也最好不要显示序号）

#### ① 收起态自然宽度；展开态统一列宽

* **收起态（单行）不再强制等宽**：每格按候选词实际内容的自然宽度排，框总宽 = 各格宽度之和
  （格间留固定间距，末尾不留）；这样框紧贴内容、没有多余的空白。
  之前收起态也用统一列宽（= 最长候选宽度），比如 `shi` 9 格每格 71px → 663 宽，
  其中短候选（如 `十`）右边有一段空白。现在 `shi` 收起 **592×49**（自然宽度总和），
  比展开态的 663×190 窄了约 10%，视觉上更紧凑。
* **展开态（4 行网格）统一列宽 = 最长候选**：这就是「打开后就同步成最长的候选词」，
  各列严格对齐，上下行同一列像素级对齐。
* **实现**：`grid_uniform` 条件改为 `!static_menu && grid_multi_row`（只在多行即展开态启用），
  收起态走自然累加（`w += text_natural_w`）而非钉列号。
* **末格拉到右缘**的美化（原来的 `if (!grid_multi_row && !fixed_cells)`）也跟着收窄到
  `if (grid_uniform && !grid_multi_row && !fixed_cells)` —— 自然宽度下这行等于永远不触发，
  所以收起态最后一个候选的高亮块只到候选词自己的右缘，不再拉到面板右缘。

#### ② 宽度上限超了就删候选词（至少留 3 条，删不够才压窄）

* 收起态：按各格自然宽度求和，超出上限就**从尾部删候选**（删一条、再求和、直到 ≤ 上限），
  下限 `floor_cols = min(3, 候选数)`。实测 `gith`：自然总宽 ≈ 1300，上限 1100 →
  删 3 条剩 6 条 → 994×49 ✓ **没有 `…` 截断**（这是和 0.2.18 最大的区别）。
* 展开态：统一列宽 × 列数超标就**少放几列**（至多 3 列），少到 3 列还超标才压窄 + `…` 兜底。
* 两种状态的兜底都是：格宽压到 `row_budget / draw_cols`（下限 `120 + spacing`），
  文字/注释由 DirectWrite 裁成 `…`（候选文本本身不动）。

#### ③ 数字编码候选只留常用语预览，不画序号

* **Lua**：删掉 `menu_filter.lua` 的 `digit_cand` 函数和 `raw_digit` 分支。
  之前纯数字输入时候选有两条：`1 131 / 2 13122500717 常用语`。
  现在只剩**一条**：`13122500717 常用语`（无序号）。
* **服务端**：`RimeWithWeasel.cpp` 新增 `_VMenuSeqMode`（替代旧 `_VMenuSeqLabels`），
  返回 int 0/1/2；当候选数 = 1 且输入全为数字时返回 2 = 不画序号。
* **客户端**：`HorizontalLayout::GetLabelText` 对 `grid_2d == 2` 返回空字符串，
  标签槽宽度 = 0，候选词从左边开始（不加标签与文字之间的间距）。

#### 实测数据（逻辑坐标；屏宽 1707）

| 用例 | 0.2.19 | 0.2.18 |
| --- | --- | --- |
| `shi` 收起 | **592×49**（自然宽度） | 663×49（统一列宽） |
| `shi` 展开 | 663×190（统一列宽，未变） | 663×190 |
| `gith` 收起 | **994×49**（6 条自然宽度，删 3 条） | 1122×49（6 条统一 183 + `…`） |
| `131` 候选 | **193×49**（1 条，无序号） | 452×49（2 条，有 `1`/`2` 序号） |
| `v` 主菜单 | 849×49（未变） | 849×49 |
| `v`→`3` | 997×49（未变） | 997×49 |
| `13`+`-` | `13-` ✅ | `13-` ✅ |
| `131`+回车 | `13122500717` ✅ | `13122500717` ✅ |
| `wsl`+回车 | `wslzhenshuai@163.com` ✅ | `wslzhenshuai@163.com` ✅ |
| `ni`+`1` | `你` ✅ | `你` ✅ |



### 三条用户反馈：v 菜单排成一行 / 长候选框不再顶满屏 / 数字不再「变成候选态」

用户原话（一次性提了三条）：

> 1. 让 v 功能的页面的候选词在同一行显示
> 2. 在输入 GitHub 等词的时候会出现候选词框过长的问题 并且不止一个有这个问题
>    删除 1-3 个候选词不是让你拉长候选词框的
> 3. 输入数字的时候会变成候选状态 也就是无法在输入如 13 的时候直接按 "-" 等按键在后面插入一个 "-"，
>    但是要保留数字作为常用语的编码（如常用语 13122500717 在输入 131 的时候会在候选词中显示，
>    但是有且只有在输入回车后才会输入完整的常用语；输入 1 等词的时候不会输入而是正常地加在后面）

#### ① 静态 v 菜单排成一行（`HorizontalLayout.cpp` + 服务端 `_VMenuCols`）

* 静态菜单（`ctx.grid_2d == 0`）新增 `static_menu` 分支：**列数 = 候选条数**、强制单行、
  格宽用内容**自然宽度**（不再等宽居中），也不参与「丢格 / 压宽」。
* 服务端 `_VMenuCols` 对 `vqi`（快捷输入）**不再返回 2** —— 0.2.17 把它接进剪贴板那套
  2 列固定格，这轮用户要的是「一行」，所以退回静态菜单排版。
* **实测**：`v` 主菜单 `849x49`（5 项一行，原来 4 列 `861x95` 两行）、
  `v`→`3` 快捷输入 `997x49`（7 项一行，原来 `707x189` 四行）。
  剪贴板 `v`→`2` 仍是 `706x143`、常用语 `v`→`4` 仍是 `706x49`（用户没要求改，保持 2×3 固定格）。

#### ② 候选框宽度上限真的生效了（长英文候选不再拉满整屏）

* 之前「少放 1–3 列」的逻辑只看**屏宽**（`grid_budget`），而 `gith` 有 **9** 条候选
  （9 × 272px = 2448），`min_cols = 9 − 3 = 6` 先卡住了丢格循环，于是框还是 `1656x49`。
* 现在 `row_budget = min(style.max_width, grid_budget)`：丢到 3 条仍超就把**格宽压到**
  `row_budget / draw_cols`（下限 `120 + candidate_spacing`），多出来的字画 `…`
  —— **只裁绘制，候选文本不动，上屏仍是完整的**。
* 实测 `gith`：**`1656x49` → `1122x49`**（逻辑屏宽 1707），一行 6 个：
  `1 GitHub · 2 GitHub Pages · 3 GitHub Actions · 4 GitHub Copilot · 5 GitHub Copilot… · 6 GitHub Codes…`。
* 想更宽/更窄改主题 `style/layout/max_width`（当前 `1100`），改完重启 `WeaselServer`。
* 已知代价（与旧特性同源）：被丢掉的第 7–9 条**仍能被数字键选中**（选词由服务端按下标算）。

#### ③ 数字输入不再「变成候选态」（`menu_processor.lua` + `menu_filter.lua`）

* 根因是两条老机制叠加：`menu_filter` 把「数字编码本身」做成候选，`punctuator` 见到有候选菜单时
  **先提交当前高亮的候选再插入符号**，于是 `13` + `-` 变成「13 上屏 + -」，看起来像被吃掉了。
* `menu_processor.lua` 新增分支（放在 raw 模式之后、翻页分支之前）：输入为空或全数字时 ——
  * 数字能继续延伸某条**纯数字编码** → 并进编码（`push_input`）；
  * 数字延伸不了 → **数字当普通字符上屏**（`1313` 就是 `1313`，`1312` 就是 `1312`）；
  * `-` / `=` / `+`（含小键盘）→ **先上屏数字本身，再插入符号** → `13` + `-` = `13-`；
  * `回车` → 仍然是**唯一**能上屏整条常用语的键。
* `menu_filter.lua` 新增 `digit_cand(code)`：全数字输入时「数字本身」**永远排第 1 位**（`quality` 最大），
  常用语排第 2 位 —— 这样输入框里不再是「只有一条常用语候选」的样子。
* 翻页键收窄：`-` / `=` 只在**列表型 v 功能**或**纯拼音输入**（`^[a-z']+$`）时才翻页。
* **实测**（干净记事本逐条）：`13`+`-`→`13-`；`131`+回车→`13122500717`；`1313`→`1313`；
  `13`+`.`→`13。`；`13`+`Shift+=`→`13+`；`13`+`=`→`13=`；`1312`→`1312`；`wsl`+回车→收藏邮箱；
  `ni`+`1`→`你`（中文打字无回归）。

#### 这一轮踩到的坑（留给下次）

* **测试脚本的 `Tap()` 必须传虚拟键码，不是字符码**：`'w'` 要发 `0x57`，
  写成 `[byte][char]'w'` 就成了 `0x6E` = 小键盘 `.`、`'i'`→`0x69` = 小键盘 `9`，
  于是「打字」变成了在小键盘上敲 `.9` —— 白白怀疑了输入法半个多小时。
* `vmenu_core.lua` 的 `DEBUG_CAND`（每个按键写一次候选表）默认关；排查「显示顺序对不上」时再开。
* `HorizontalLayout.cpp` 里为定位宽度上限临时加的 `VMENU_LAY_DEBUG`（写 `vmenu-layout.log`）**已删除**，
  正式构建里没有诊断代码。

## [0.2.17] - 2026-09-19

### 快捷输入（`v`→`3`）也改成 2 列固定格；顺手修好它的「返回」

* 用户诉求（原话）：「把快捷输入的候选词显示也改为和粘贴板相似的2*3格式」。
* **服务端一行改动**：`RimeWithWeasel.cpp` 的 `_VMenuCols` 对 `vqi`（快捷输入）也返回 **2**。
  客户端 `HorizontalLayout` 的 `fixed_cells` 只看 `ctx.grid_cols == 2`（与 `grid_2d` 无关），
  于是 v3 自动获得与剪贴板同一套排版：**等宽固定格 + 屏宽 20% + 超长 `…` 截断**。
* v3 仍是**静态菜单**：序号顺序 1..7（`ctx.grid_2d = 0`），数字键继续由 `menu_processor.lua`
  按序号选，服务端不接管 —— 序号画的和按下去选的完全一致。
* **实测**：`v`→`3` 面板 `707x189`（2 列；7 个条目排成 4 行），格宽与剪贴板一致（`707` 宽）；
  注释「按 c / 按 r / 按 s / 按 n / 按 h / 按 u / 按 q」保留并右对齐；
  `v` 主菜单仍是 4 列 `861x95`，剪贴板仍是 `707x144`（都没受影响）。
* **7 个条目 → 4 行**（2 列 × 3 行只放得下 6 个）：第 4 行只有第 1 格（返回）。
  要严格 2×3 的话，只能把「返回」挪到第二页或从菜单里去掉 —— 两条都会让某个条目不再一眼可见，
  所以先按「全部可见」实现，等用户拍板。
* **顺手修的 bug**：v3 的「返回」（按 `7` 或按 `q`）以前**没有反应** ——
  它走的是 `ctx:clear()`，在这条 processor 路径上不生效（输入框仍是 `vqi`，面板不消失）。
  改成 `replace_input(ctx, "v")` 后真的回到 v 主菜单（实测面板 `861x95`、预编辑「功能菜单」）。
* 记事本与网页（独立 profile Chrome）实测一致（`707x189`）。

## [0.2.16] - 2026-09-19

### 剪贴板候选后面不再显示「剪贴板 n/30」位置注释

* 用户诉求（原话）：「把后面的剪切板 n/30字样删除」。
* `lua_menu.lua` 的 `yield_clip_list`：普通列表（`v`→`2`）的注释一律置空；
  管理列表（`v`→`1`→ 剪贴板管理 / 内部码 `vsetc`）只在**第一项**保留操作性提示
  「显示 20 · m 更多」，也去掉 `n/N` 位置前缀。
* 副作用（正面的）：这一行 2 个的固定格里，注释原本吃掉约 1/3 宽度；
  注释去掉后候选词可用的宽度 = 整格 —— 实测第 1 格文字从 `82..351`（≈5 个汉字）
  变成 `83..522`（≈9 个汉字，`…` 截断仍在）。
* 面板尺寸不变（`707x144` / `707x49`，仍 = 屏宽 20% 的固定格），
  记事本与网页（独立 profile Chrome）逐项一致。
* **常用语（`v`→`4`）的注释「常用语 \<触发键\>」保留** —— 它写的是这条常用语的触发词
  （有用信息），不是位置计数；要一并去掉说一声。

## [0.2.15] - 2026-09-19

### 剪贴板 / 常用语：一行 2 个 × 3 行、默认展开、固定格宽（屏宽 20%）+ 超长候选 `…` 截断

* 用户诉求（原话）：「剪切板改为一行2个 默认显示3行 用正常候选词的逻辑进行选择
  （但是拓展栏默认展开）」、「和选项a差不多 但按上键不要收起 默认就是展开态」、
  「这个剪贴板和常用词的候选词的框框长度固定 不能显示完全的候选词用....代替」，
  最后追加「剪切板和常用于的候选词长度上限缩短至27%」。
* **列表型 v 功能统一成 2 列 × 3 行**：`vmenu_core.LIST_COLS = 2`、`LIST_ROWS = 3`、
  `LIST_LIMIT = 6`；`menu_filter.lua` 用 `core.grid_limit(ctx, code)` 切片，
  `menu_processor.lua` 里 `↑` 在第 1 行被吞掉（**永不收起**）、`+`/`-` 按 6 翻页。
* **选择逻辑对齐正常打字**：服务端在列表模式下按「当前高亮行 × 2 + 数字」选词
  （实测 `↓` 后按 `2` 上屏第 4 条）。
* **固定格宽（客户端）**：`HorizontalLayout.cpp` 新增 `fixed_cells` 分支，
  格宽 = `min(屏宽 20%, 可用宽度/列数)`（常量 `kVMenuFixedCellPercent = 20`），
  面板宽度从此**恒定**（剪贴板三页实测均为 `707x144`，此前随内容在 1008/1053/945 之间抖）。
* **`…` 截断**：`WeaselUI.h` 新增 `SetLayoutWordWrapping(NO_WRAP)` +
  `SetLayoutEllipsisTrimming()`（`CreateEllipsisTrimmingSign`），`_TextOut(..., trim=true)`
  只作用于候选词与注释；**候选文本不改** → 上屏仍是完整内容。
* **格宽二次收紧到屏宽 20%**：用户看过后追加「剪贴板和快捷输入的预选词的框长度减少到20%
  （也就是减少4/5）」→ `kVMenuFixedCellPercent` 27 → **20**（每格 = 屏宽 1/5，
  面板 `707x144` ≈ 屏宽 41%，高亮格 540 物理 = 360 虚拟）。
  **快捷输入（`v`→`3`）没动**：它一行 4 个、每格 ≈202 虚拟 ≈ 屏宽 11.8%，
  本来就比 20% 还短；套 20% 反而会把面板从 808 撑到 ~1390。
* **修掉两个「光标 w」的老 bug**（`docs/GRID-CANDIDATE-DLL.md` §7.5 详述）：
  每行第一格的 rect 宽度被算成 0（候选词只剩一个「…」、注释整块消失）；
  光标按未裁剪的自然宽度累加，把注释 rect 顶出格子 → 面板宽度随内容抖动。
* 回归：普通打字（`660x49` / 展开 `660x189`）、原符号、静态 v 主菜单与 `v3` 快捷输入
  全部与上一轮一致。

## [0.2.14] - 2026-09-19

### v 功能：一行 4 个 + `+` / `-` 翻页 + `↓` 展开 4 行（且收起态与展开态严格对齐）

* 用户诉求（原话）：「v 的功能改为支持用加减号进行选择 然后一行显示 4 个
  同时参考正常输入的下键拓展按键进行拓展显示」，补充「当所有的功能的候选词实在太多的时候
  允许减少 1-3 个候选词 以保证页面可实行完整 同时拓展栏也要有相应的缩减 以保证对齐」。
* **一行 4 个**：新增服务端 → 客户端的文本协议键 **`ctx.grid_cols`**（`4` = v 功能、`9` = 普通打字），
  前端 `HorizontalLayout` 用它当换行步长与序号步长（与之前的 `ctx.grid_cols` 缺省 0 = 9 兼容）。
* **`+` / `-` 选择/翻页**：`menu_processor.lua` 把加减号（含小键盘 `KP_Add`/`KP_Subtract`、
  `=`/`-` 被 rime 默认 key_binder 映射成的 `Next`/`Prior`）接成 `page_next` / `page_prev`，
  步长 = 这一屏的条数（v 列表 4 或 16、普通打字 9 或 36，由 `menu_filter.lua` 用同一个 `lim` 切片）。
  **列表型** v 功能（剪贴板/常用语/管理列表）与普通打字都接；静态 v 菜单（v 主菜单、v3 快捷输入）
  不接 —— 它们条目本来就全显示。
* **`↓` 展开 / `↑` 收起**：v 列表同样支持「收起 1 行 → `↓` 展开 4 行 × 4 列 = 16 个」，
  和正常打字的 `↓` 手感一致。
* **一行太宽时少画 1-3 列，而不是重排**：`HorizontalLayout.cpp` 新增 `visible_cols_`，
  每行最多省 3 列（最少留 1 列），被省掉的尾部格子是**空矩形**（点不到、什么都不画），
  但**列槽位保留** —— 所以收起态那一行与展开后每一行的列 x 坐标逐像素相同（这就是用户要的「对齐」）。
* **静态 v 菜单的序号改成顺序 `1..N`**：新增协议键 **`ctx.grid_2d`**（`1` = 按「行 × 列」，
  `0` = 按 `1..N`）。v 主菜单现在是第 1 行 `1 设置 · 2 剪贴板 · 3 快捷输入 · 4 常用语`、
  第 2 行 `5 原符号`（以前第 2 行没有序号）；v3 快捷输入 `1..7` 跨两行连续编号，
  与 Lua 的数字键顺序选**完全一致**。
* ⚠️ **踩过的坑（务必记住）**：第一版用 option `vmenu_list` 在 `lua_filter` 里传递「是不是列表型 v 功能」，
  导致服务端**每次按键栈溢出崩溃**（`0xc00000fd`）—— `set_option` 会让引擎重跑候选管线，
  管线再进过滤器、再 `set_option`，无限递归。现在这份判断由服务端按输入前缀自己算
  （`_VMenuListCode`），不再经过 option。
* 实测（记事本 TSF 通路 + 网页 Chrome，截图 + OCR）：v 主菜单 `861x95`（`1..4` + `5 原符号`）；
  v3 `808x96`（`1..7`）；剪贴板收起 `1433x49` / 展开 `1433x191`（4 行，可见 1/2、5/6、9/10、13/14，
  空列不画但列位对齐）；第 2 屏一行**画满 4 个** `1424x49`（`5/20`…`8/20`）；
  `↓` 展开后再按 `↑` 回到 `1433x49`；`v`→`2`→退格仍是整条取消；`v`→`2`→`1` 正常上屏第一条；
  普通打字 `shi` 仍是 `660x49` / 展开 `660x189`（**未回归**）。
* 重编并部署 3 个文件：`WeaselServer.exe`（2692608 B，md5 `DF2B80E2B2106E42329685402D345870`）、
  `weaselx64.dll`（1181696 B，md5 `7969B7C0C6E0A64C8524C4A81B290862`）、
  `weasel.dll`（1037824 B，md5 `7FD813EF343FC9C0346BEAFC9DEE9B29`）+ 3 个 Lua 文件（三份同步）。
  客户端 DLL 是**进程内**加载的，浏览器/记事本要**重启**才会加载新 DLL。

## [0.2.13] - 2026-09-19

### v 功能菜单不再显示内部编码（`vclip` …）+ 退格 = 整条取消

* 用户诉求（原话）：「还有按 v2 的预览会出现如图的神秘字符」「不要显示这个内部代码」
  「不只是剪切板 其他 v 的功能也要去除内部代码」「back 键全部删除 不显示」。
* **显示层**：输入框/行内预编辑里那一串 `vclip` / `vqi` / `vfav` / `vset*` / `v` 是**内部编码**，
  现在改成人看得懂的名字再交给前端：`v` → **功能菜单**、`vclip` → **剪贴板**、
  `vqi` → **快捷输入**、`vfav` → **常用语**、`vset*` → **设置**。
  - 改动在**服务端** `RimeWithWeasel.cpp` 新增 `_VMenuLabel()`，两条通路都改：
    `_Respond()`（TSF / 浏览器这类客户端自己画候选的路径，`ctx.preedit=` 那几行）
    与 `_GetContext()`（非 TSF 客户端用服务端面板的路径）。
  - 只认这五个前缀：首字母不是 `v` 的一律不动（普通拼音、`cC`/`rq`/`sj`/`U`/`N`/`R` 前缀照旧显示）；
    **原符号模式**（`vraw_mode`，菜单第 5 项）下完全不动 —— 那里 `v` 开头是用户自己敲的符号编码。
  - 文案一律写成宽字符 `\u` 转义再 `wtou8()`：本工程没有 `/utf-8` 编译开关，直接写中文窄字符串
    会按系统代码页（GBK）编码，前端拿到的是乱码。
* **按键**：v 功能里按 **Backspace** = 整条输入作废（`ctx:clear()` + 吞掉按键）——
  从上一版的「只有 v2 剪贴板」扩大到**所有 v 功能**（菜单 / 剪贴板 / 快捷输入 / 常用语 / 设置…），
  候选窗关闭、输入框与行内预编辑里什么都不剩。原符号模式仍只删一个字（那里是用户自己的编码）。
* 实测（网页 Chrome + WinForms 测试窗，截图 + OCR）：行内预编辑依次读出
  `功能菜单` / `剪贴板` / `快捷输入` / `常用语`，原符号模式仍读出 `v`；
  四种 v 功能里退格后候选窗都消失；`v`→`2`→`1` 正常上屏剪贴板第一条。
* 只重编服务端（`WeaselServer.exe` 2685440 → **2688512 B**，md5 `BDF3322…` → `493D4A5…`），
  客户端 DLL 完全没动；Lua 改动重启服务端即生效。

## [0.2.12] - 2026-09-19

### v2（剪贴板）里按退格 = 取消这次输入

* 进了 `v` → `2`（剪贴板）之后按 **Backspace**：整个 `vclip…` 输入作废，
  候选窗关闭、**什么都不上屏**（等于「这次输入不算」）。带筛选词时（`vclip` + 字母）同样生效。
* 设置窗口里的剪贴板管理列表（`vsetc…`）不受影响，退格仍是删一个字。
* 修了一个隐蔽的坑：判断最初写在「剪贴板/收藏子模式」块里，而那块只处理 `vsetc…`，
  v2 的 `vclip` 根本进不去 → 判断从未执行。移到子模式块之前才生效
  （也解释了先前按空格「取消」为何无效：空格被 selector 正常处理并上屏了）。
* 新增网页验收工具 `tools/ime-web-test.html`（textarea + 实时镜像 `MIRROR: >>>…<<< len=N`，
  方便在真实浏览器里截图 + OCR 验收）与用例 `tools/v2-backspace-verify.ps1`、
  `tools/web-verify2.ps1`、`tools/v2-final-check.ps1`。
* 只改 Lua，重启服务端即生效。
## [0.2.11] - 2026-09-19

### 快捷输入子菜单改版：只留 6 项，快捷键改成「v3 + 字母」

* **菜单**（`v` → `3`）只保留 6 项 + 返回：**计算 · 日期 · 时间 · Unicode · 农历输入 · 数字货币转写**；
  原「星期 / 日期时间 / 部件拆字」移出菜单（方案里仍可直接输入 `xq` / `dt` / `uU`）。
* **快捷键**：`v3` 之后按字母即可 —— `c` 计算 / `r` 日期 / `s` 时间 / `u` Unicode / `n` 农历输入 /
  `h` 数字货币转写 / `q` 返回。**字母认的是项目本身，与候选顺序无关**（`u` 永远是 Unicode）。
* 候选窗口画出来的数字标签同样有效，但**数字要跟着实测渲染顺序**：屏幕上的顺序是
  `1 计算 2 日期 3 时间 4 农历输入 5 数字货币转写 6 Unicode 7 返回`（和源码里的书写顺序不同，
  Unicode 排到了第 6），数字映射已按实测顺序对齐 —— 否则「按屏幕上写着 5 的那一项」会选错。
* **原前缀全部保留**：`cC` / `rq` / `sj` / `U` / `N` / `R` 直输照旧（本次未改动方案的
  `recognizer/patterns`）。`nl` 不是雾凇拼音的前缀（`nl` 是正常拼音「努力」），农历沿用官方前缀 `N`。
* **修掉一个宽度坑**：注释写太长会把 7 项横排撑到 1598px（屏幕可用 1707px，第 5 项起被裁掉）。
  注释缩短为「按 c」等之后宽度降到 997px，完整可见。
* 只改 Lua，重启服务端即生效；客户端 DLL / 服务端 exe 未重编。
* 新增工具：`tools/verify-v3-quick.ps1`（本改动的用例）、`tools/ime-ocr.ps1` 与
  `tools/ime-ocr-boxes.ps1`（用 Windows 自带 OCR 读截图，视觉模型不可用时的备用验收通道）。
## [0.2.10] - 2026-09-19

### 修复：快捷输入模式下数字无法输入（用户报「用了 cC 后一按数字就变成预选词」）

* **根因**：服务端为修「数字选词漂移」接管了数字键，但闸门只判「纯数字」和「`v` 开头」。
  雾凇拼音的快捷输入前缀 `cC`（计算）/`U`（Unicode）/`N`（农历）/`R`（数字大写）后面必须继续
  敲数字，于是 `cC` 之后按数字就被当成「选本页第 d 个候选」上屏。
* **修复**：新增**闸门三**（输入含大写字母或非字母字符时不接管，覆盖 `cC`/`U`/`N`/`R` 以及
  `cC1+2` 这种已含数字的输入）与**闸门四**（输入以 `rq`/`sj`/`xq`/`dt` 开头时不接管）。
* **实测**：`v`→`3`→`1` 后敲 `1+2*3` → 候选 `1 7 / 2 1+2*3=7`、上屏 **7**；
  `v`→`3`→`7` 后敲 `123` → 上屏 **一百二十三**；`v`→`3`→`8` 后敲 `4E00` 正常出候选。
* **回归**：`131`+回车 → `13122500717`；`shi`+`3` → 识（数字选词与行内映射不变）。
* **工具**：新增 `tools/ime-test-pad.ps1`（自带落盘的测试窗口，测输入法不再需要记事本）
  与 `tools/verify-quick-digits.ps1`（上述用例）。
* 只重编服务端 `WeaselServer.exe`（`BDF332243AD1B407EDC1F712C357ED8A`，2685440 B），客户端 DLL 未动。
## [0.2.9] — 2026-09-19

修 `v` 菜单「打不开」，并按用户要求把主菜单第 3 项与第 5 项**互换**。只重编了 `WeaselServer.exe`。

* **`v` 菜单打不开的真根因**：0.2.8 的数字键接管把 `v` 菜单里的选项当成候选上屏了 ——
  菜单的候选窗其实弹得出来，但按 `3` 只会把「常用语」三个字写进文档，进不去子菜单。
  因为 `v` 主菜单与 `vclip`/`vfav`/`vqi`/`vset*` 子模式全靠 Lua 的 `menu_processor`
  **收到数字**才切换。现在服务端再加一道闸门：输入**以 `v` 开头**时不接管数字键。
* **两道闸门**：输入为空/全数字 → 不接管（保住数字编码 `131`）；输入以 `v` 开头 → 不接管（保住 v 菜单）。
  只有正在打拼音时才按「高亮那一行」重映射数字键。
* **主菜单互换（两轮）**：现为 `1 设置 / 2 剪贴板 / 3 快捷输入 / 4 常用语 / 5 原符号`
  （第一轮把「快捷输入」提到第 3 位、与「常用语」互换；第二轮又把「常用语」提到第 4 位、与「原符号」互换）
  （`lua_menu.lua` 的 `yield_menu` 与 `menu_processor.lua` 的 `v` 分支同步改）。
* **剪贴板历史「清空后一复制旧内容又回来」**：清空只是把 `clipboard-cache.txt` 写空，而
  `clipboard-sync.ps1` 只在启动时读一次文件、之后凭内存里的列表整体重写 → 复制一次就把清掉的
  50 条全写回去。现在**以文件为唯一真相**（每轮比对 mtime+长度，被外部改过就重新读），
  并用 `GetClipboardSequenceNumber()` 判断「新复制」（重复复制同一段也会记录）。
  另外，清空瞬间正放在剪贴板里的那条不会被立刻补回。
* 设置窗口：窗口开着时若剪贴板缓存被别处改动（v 菜单清空 / 后台同步新增了一条），
  现在会**自动重载列表**，不再显示旧列表（旧列表一旦被保存回去，清空的历史就会复活）。
* ⚠️ 工具链：编辑工具会**去掉 PowerShell 脚本的 UTF-8 BOM**，而 `vmenu-settings-gui.ps1`
  由 **PowerShell 5.1** 执行、内含中文字面量 → 5.1 把无 BOM 的 UTF-8 当 ANSI 读，
  整个脚本语法崩（现象：`v`→`1` 没反应）。已修回 BOM，并把 16 个「无 BOM 且含非 ASCII」
  的 `.ps1` 一起补上 BOM。验收请用 `powershell.exe`(5.1) 做解析检查 —— `pwsh` 7 看不出这个错。* **环境修复**：排查时发现三个后台助手都没在运行（`clipboard-sync.ps1` / `vmenu-watcher.ps1` /
  常驻 `vmenu-settings-gui.ps1`）。没有 watcher 时 `v`→`1` 只会写标记文件而没人接手 →
  设置窗口永远不开。已重新拉起三者（隐藏窗口、独立于命令行会话），
  实测 `v`→`1` 打开「小狼毫 v 功能 · 可视化设置」✅，剪贴板同步也在写 `clipboard-cache.txt` ✅。* 验收：`v` 菜单顺序视觉确认；`v`→`3` 进入 `vqi` 快捷输入；`v`→`4` 进入常用语、`v`→`5` 进入原符号（`vac/van/var` 原版候选）、
  按 `1` 上屏 `wslzhenshuai\@163.com`；回归：展开+下移一行按 `3` 上屏的正是标签写的那个词
  （截图第 2 行 `1 逝 2 实 3 拭 …` → 上屏「拭」），收起态翻页后按 `3` 也落在新一页第 3 个。

md5：`WeaselServer.exe` = `C31A89D6BC598227236CEDFE6E68B864`（2684928 B，只重编服务端）；
Lua：`menu_processor.lua` = `47222244A6754AB1B3D0635F6152B4F7`、
`lua_menu.lua` = `C444CD27F41954EE1AB99DE7435E56A6`（`vmenu_core`/`menu_filter` 同 0.2.8）。
## [0.2.8] — 2026-09-19

修掉用户实测的三处：`+`/`-` 翻页失效、翻页卡顿、候选「能显示但选不了」。**只换了 `WeaselServer.exe`**。

* **`+`/`-`/`=`/PageUp/PageDown 翻页失效**：主键盘 `=` 先被 rime 自带 key_binder 转成 `Page_Down`
  （日志实证 `key repr=equal` 紧跟 `key repr=Next`），键根本到不了页码逻辑；`-` 会回绕到第 15 页，
  再被「空页复位」拉回第 0 页 → 看着像毫无反应。现在 Lua 把
  `equal / KP_Equal / Next / Page_Down / plus / KP_Add` 统一当**下翻**，
  `minus / KP_Subtract / Prior / Page_Up` 当**上翻**，`page_prev` 到第 0 页就停不回绕；
  服务端翻页键集合也补上 `0x3d(=) / 0xffbd(KP_Equal) / 0xff56(PageDown) / 0xff55(PageUp)`。
* **翻页卡顿**：`page_set` 逐个写 16 个页码开关，写第一个的瞬间 filter 读到的页码是 0 →
  画面**先闪回第 1 页**再跳目标页。改成「**先置目标页、再清其余**」后瞬态 = 旧页，不再闪。
  实测 `=` 49ms / `-` 57ms / 小键盘 `+` 40ms，而打字键 `n` 是 96ms → 翻页不比打字慢。
* **「候选能显示但选不了」的真根因**：标签是按**高亮那一行**画的（`GetLabelText` 用 `id%9+1`），
  而 librime 自己的数字选词在高亮不在该行首格时会漂 —— 展开态下移一行按 `3` 上屏的是表内第 2 位，
  收起态翻页后按 `3` 上屏的是**上一页**的词。服务端现在统一接管数字键
  （`target = 高亮所在行行首 + (d-1)` → `select_candidate_on_current_page`），与画出的标签严格一致；
  输入为空或**全是数字**时不接管，所以数字编码 `131` + 回车仍能上屏。
* **更正上一轮的一个结论**：候选里的「10」不是「常用语收藏」，而是 rime-ice 的 emoji
  **🔟（U+1F51F）**，它本来就能选（数字键 / 鼠标点击都会上屏，点击实测码点 `U+D83D U+DD1F`）。
* 验收矩阵 7 例（每例全新记事本、读回真实内容与候选表逐位比对）全绿；新增工具
  `tools/verify-grid-digit.ps1`（键盘矩阵）与 `tools/verify-grid-click.ps1`（按 `ATL:` 候选窗
  **真实矩形**点击，验证鼠标选词）。

md5：`WeaselServer.exe` = `48F1204A885EB1BAF659B3FEF0DD89E4`（2684928 B，本机自编，只重编服务端）；
Lua 三处一致（`D:\rime-sandbox\lua\`、`%APPDATA%\Rime\lua\`、仓库 `src/lua/`）：
`vmenu_core.lua` = `C470A5CDC741440AEE6F631BCF8FFBBB`、
`menu_filter.lua` = `C8AC1959697256782A57BB2664DB6639`、
`menu_processor.lua` = `C4434FBA9929759C4DDC7A36BF49995C`。
## [0.2.7] — 2026-09-19

候选方格**严格对齐**上线（本机首次编出 `weaselx64.dll` 并部署到 `System32\weasel.dll`）：

* **统一列宽**：所有候选格等宽；光标按**列号**钉在 `offsetX + margin + (列号+1) × 列宽`。
  序号槽宽度也钉死 —— 「数字+空格」比「两个空格」宽 8px，那正是残留漂移的来源。
* **修掉第一版补丁的换行 bug**：换行后仍用上一行的 `cell_start` 补齐 → 第 2–4 行只剩第 1 格可见。
* **收起态（单行 9 个）同样等宽** → 「每个预选词都用同一个长度」；一行 9 格超屏（超长候选）时
  退回自然宽度并按屏幕宽度下调列数，绝不把面板撑出屏幕。
* 验收：第 1 行对末行逐列漂移 **93px → ≤5px**（5px 是高亮粗体字的墨迹差）；
  收起态与展开态第 1 行词起点完全一致。
* **卡顿复检**：候选遍历加早停（rime-ice 上千条只取本页）、收藏命中加 3 秒 TTL 缓存
  （实测 10 次调用只读盘 1 次）、删掉对不存在 API 的 pcall 死代码；
  端到端按键延迟与英文模式基线同量级 → 输入法无额外延迟。
* 新增工具：`tools/measure-grid-align.ps1`（行列对齐客观量）、`tools/measure-key-latency.ps1`（按键延迟）。

md5：`weaselx64.dll` / `System32\weasel.dll` = `8245FED5FF4983FA43436FF495B1172E`（1180672 B），
32 位 `weasel.dll` / `SysWOW64\weasel.dll` = `D5FE2EF773540AD78DA5EDE7A2D9DA7A`（1037312 B，**本轮首次自编**）。
详见
[`docs/GRID-CANDIDATE-DLL.md`](docs/GRID-CANDIDATE-DLL.md) §7.1 与
[`docs/PROGRESS.md`](docs/PROGRESS.md) §1.20。
## [0.2.6] — 2026-09-19

候选方格翻页收尾，**第一次在本机编出 `WeaselServer.exe`**（不再依赖 CI）：
`+` / `-`（主键盘与小键盘）以及「最后一行继续按 `↓`」都会**整屏翻 36 个** →
「新一屏第 1 行 = 原来的第 5 行，以此类推」；翻页后**高亮自动回到同一纵列的最上方**
（`col = 原高亮 % 9`，服务端 `highlight_candidate_on_current_page`）；`+` 再 `-` 能
**像素级回到原页**。部署只换服务端 exe（md5 `1D87C729A92FCD8336A62C814CBD7B87`），
TSF 客户端 DLL 未动 → 所有程序立即生效、不用各自重启。完整记录见
[`docs/GRID-CANDIDATE-DLL.md`](docs/GRID-CANDIDATE-DLL.md) §2.5 与
[`docs/PROGRESS.md`](docs/PROGRESS.md) §1.19。

## [0.2.5] — 2026-09-18

候选方格这一轮**改了 Weasel 源码并用 GitHub Actions 重新编译**（这是本项目第一次改动输入法本体）：
序号改到**候选词前面**、**按高亮行重新编号**，方向键真的能**移动选中项**，`+` 号能**下翻**下一批候选。
完整记录见 [`docs/GRID-CANDIDATE-DLL.md`](docs/GRID-CANDIDATE-DLL.md)。

### 修复 · 「只有记事本有数字，其他软件都没有」（用户实测发现的真问题）

* **症状**：记事本里序号/方格一切正常；Chrome、微信、Office 等**全是原样**（没有数字、没有方格）。
* **根因**（`WeaselTSF/CandidateList.cpp` 逐行确认）：小狼毫把
  `ITfIntegratableCandidateListUIElement`（「集成候选列表」）暴露给了应用程序 →
  Chrome / Edge / 微信 / Office / UWP / 搜索框这类**会自己画候选**的程序接管了列表，
  而它们只能拿到 `GetString()` 的**候选文本**：标签槽里的 1–9 序号、9×4 方格**都不存在**；
  记事本不支持集成 → `_pbShow = TRUE` → 用**我们自己的候选窗** → 所以只有它有数字。
* **修法**（源码两处 + 已部署的二进制等效补丁，详见
  [`docs/GRID-CANDIDATE-DLL.md`](docs/GRID-CANDIDATE-DLL.md) §2.4）：
  `QueryInterface` 不再暴露该接口；`StartUI()` 里把 `_pbShow` 强制置 TRUE 再建窗。
  本机**没装 ATL**（`atlmfc` 不存在）编不出 DLL，于是对已部署的 DLL 做了等效的
  **一字节常量补丁**：把编进 DLL 的 IID 常量最后一位 `0x7B → 0x7A`，`IsEqualIID()` 永远不匹配。
* **实测证据**（Chrome + `file://` 测试页）：补丁前只有 `zhe'g` + 应用自画列表；
  补丁后读出 `1 这个 2 这关 3 这股 4 组合柜 5 赵河沟 6 遮盖 7 这给 8 鹧鸪 9 这跟`（数字在词**左边**），
  按 `↓` 展开后**只有第 1 行**带 1–9，第 2/3/4 行「开头无数字」✅。
* **注意**：TSF 客户端 DLL 是**进程内**的，改完要**重启那些程序**才生效（只重启 `WeaselServer.exe` 不够）。

### 修复 · 打字卡顿（实测定位并修掉）

* **现象**：用户反馈「打字有卡顿」。
* **定位（看 `%LOCALAPPDATA%\Temp\rime.weasel\*.log`）**：一份 571 行的日志里 **410 行**是
  `engine.cc:133 updated option: ...`，而且**一次按键**能在 2 毫秒内连刷约 30 条 ——
  典型级联：`set_option` → rime 判定候选表失效、重跑过滤器 → 过滤器又 `set_option` ……
* **根因**：本项目的 Lua 在**每个按键**上无条件写 option：`page_reset()` 循环写
  `vmenu_page_0..3` 四个开关，`grid_set()` 每次都写 `vmenu_grid`，`set_raw()` 每次都写
  `vraw_mode`。而 context option 一变，rime 就会把整份候选**重新翻译**一遍。
* **修法**（`src/lua/vmenu_core.lua`）：**值没变就一个 option 都不写** ——
  `page_set` 先比当前页、只改真正要变的那两个开关；`grid_set` / `set_raw` 都先比再写。
* **实测对比**：同样敲 `zhe'g` + `↓` + `↓↓` + `→→`，
  修前 410/571 行是 option 刷屏，修后 **2 行**（且都是 rime 自己的 `_auto_commit` / `emoji`）；日志无报错。

### 新增 · `+` 号下翻（用户要求「保留 + 号下翻选择预选词」）

* **现象**：收起态一行只有 9 个候选，第 10 个以后够不着；而按小键盘 `+` 的默认行为是
  **当标点用**——实测 `zhe` 会被**直接上屏**成「着+」。
* **实现**：rime 里 `KP_Add → send: plus`，由 `src/lua/menu_processor.lua` 拦下 →
  `vmenu_core.page_next()`（页码存成 `vmenu_page_0..3` 四个布尔 option，因为 context option 只能存布尔）
  → `menu_filter.lua` 收起态按 `page*9+1 … page*9+9` 切片。共 4 页，第 4 次按回到第 0 页；
  新一次输入复位。
* **实测**：三页候选互不重复（`这个/这股/遮盖…` → `这关/遮光/这该…` → `折股/这鬼/折桂…`），
  第 4 次与第 0 页的像素差分只有 **14 点**（抗锯齿噪声）✅，全程编码未上屏。

### 变更 · 候选序号：从「注释」搬进「标签槽」，数字在词前、按高亮行 1–9

* **问题（视觉实测）**：旧实现把序号写进候选**注释**（`menu_filter.number_row1`），
  Weasel 一格候选的渲染顺序是「标签 → 候选词 → 注释」，于是渲染成 **`这个1 这股2`** ——
  数字在词的**后面**；而且注释是**翻译阶段**由过滤器生成的，**移动高亮不会重跑过滤器**，
  序号永远钉在第一行，**不可能**「按高亮行重新编号」。
* **修法**：在 `WeaselUI/HorizontalLayout.cpp` 覆写 `GetLabelText`，按
  `this->id / 9 == id / 9` 判断「本候选是否在高亮那一行」：是高亮行给列号 `1`–`9`，
  其余行返回两个空格（宽度接近，保证各行候选词**左边缘对齐**）。标签槽是**每次绘制**都重算的，
  所以移动高亮时序号自动跟着重新编号。主题 `label_format` 是 `" "`（不含 `%s`），
  覆写因此**故意绕过模板**。
* 同时**删除** `menu_filter.lua` 里的注释序号（`number_row1` 与 v 菜单那段编号），
  以及 `vmenu_core.lua` 里已无人调用的死代码 `grid_sel()`（它的注释还留着一条错误说明）。
* **副作用（好的一面）**：v 菜单「快捷输入」子菜单第 10 条（返回）以前显示 `10`，现在不会再出现。

### 新增 · 候选窗口「按键展开」的自编 DLL（三个 C++ 补丁）

* `WeaselUI/HorizontalLayout.cpp`：删掉「按宽度折行」，改成**按个数**——
  `candidates_count > 9` 时每 9 个换行，**≤ 9 个绝不换行**（窗口宽度随内容变长、绝不丢候选）。
  `style/layout/max_width` 因此**不再参与**网格排版。
* `WeaselUI/HorizontalLayout.cpp` + `.h`：`GetLabelText` 覆写（见上）。
* `RimeWithWeasel/RimeWithWeasel.cpp`：`ProcessKeyEvent` 里当 option `vmenu_grid` 打开时，
  把方向键转成「移动高亮」——复用**鼠标悬停选词**的那条服务端通路
  （`HighlightCandidateOnCurrentPage`），`↓` +9 / `↑` -9 / `←` -1 / `→` +1；越界**不吞键**、
  落回原生处理（例如第 1 行按 `↑` 交给 Lua 收起）。
* **实测**：收起 64px（一行）→ `↓` 展开 204px（`zhe` 3 行 × 9 列）→ `↓↓` 高亮跳到第 2 行
  （差分 12767 点，x[90..212] y[197..327]）→ `→` 行内右移（11374 点，x[90..294]）→
  第 1 行 `↑` 回到 64px ✅；**全程 `zhe` 未被上屏**。

### 新增 · 构建/部署/验收的完整方法与工具

* **CI**：fork 分支 `weasel-grid-build` → GitHub Actions（VS2026，约 50 分钟/次）→ release
  `weasel-grid-<run 号>`，资产 **`weasel-grid-dlls.zip`**（+ `build-output.log`）。
  踩过的坑：ATL 的 `atls.lib` 路径、boost 缓存、`-Include` 不带 `-Recurse` 导致发布包**漏掉
  `WeaselServer.exe`**（run#22 的真实事故）。
* **部署要换 5 个文件**（`tools/deploy-grid-dlls.ps1`）：安装目录三件套 **加上**
  `C:\Windows\System32\weasel.dll`（x64）与 `C:\Windows\SysWOW64\weasel.dll`（x86）——
  **TSF 客户端 DLL 不在安装目录**（注册表 `CLSID\{A3F4CDED-…}\InprocServer32` 指向系统目录），
  只换安装目录时行为**一点变化都没有**（md5 对比确认）。
* **新增 `tools/verify-grid.ps1`**：一次跑完收起 / 展开 / `↓↓` 不收起 / 行内移动 / `↑` 收起 /
  `+` 下翻的**像素断言**，并打印汇总；语义部分（数字在词前、按高亮行编号）用裁图 + `vision.js` 复核。
* **文档**：新增 `docs/GRID-CANDIDATE-DLL.md`；同步 `docs/AGENT-HANDOFF.md`（环境事实表、
  约束 11/13/22 更正、新增约束 23–25）、`docs/PROGRESS.md`（§1.16、§2.6、§4、§5）、`README.md`。

### 已知限制 / 倒退（部署前必须知道）

* **托盘「输入法设置」入口失效**：自编的 `WeaselServer.exe` 没带托盘补丁
  （`WeaselTrayIcon::CustomizeMenu` 是空实现），托盘右键那一项回到原版行为；
  打字 `v` 打开功能菜单**不受影响**（那是 Lua）。要两全就把托盘补丁合进 `weasel-grid-build` 再编一次。
* **v 菜单剪贴板列表（`vclip`）里的 `+` 不会下翻**：翻译器忽略 `vclip` 后面的字符，
  `is_more_key` 只对入口已撤掉的 `vsetc*` 生效。`+` 下翻目前只在**普通打字**的候选列表里有效。
* **激活风险**：重启 `WeaselServer` 后腾讯微信输入法（WeType）有时抢走 zh-CN 活动权
  （表现：打拼音出字母、没有候选窗）。判定只能靠枚举目标程序已加载模块（只认 `weasel.dll`），
  `nihao→你好` **区分不出来**。恢复法见 `GRID-CANDIDATE-DLL.md` §4.3。

## [0.2.4] — 2026-09-13

修复 **0.2.3 的候选方格导航 bug**：展开后**再按一次 `↓` 会把当前候选直接上屏**。
顺带更正文档里一条**错误的实现约束**（`selected_candidate_index` 的「1 基 / 0 基换算」）。

### 修复 · 展开后再按 `↓` 会把候选上屏

* **现象（0.2.3）**：`shi` → 按 1 次 `↓` 展开（窗口高 287）→ **再按 1 次 `↓`** →
  候选窗口消失，并且**把当前选中的候选打出去了**（3/3 复现；三次分别上屏「实」「💩」「使」，
  顺序不同是因为雾凇拼音的用户词库会学习、候选顺序一直在变）。
  真实影响：想从第 1 行连按 `↓` 走到第 3 行，第二次就把词打出去了。
* **根因（实测探针）**：本机 librime-lua **没有**「只移动高亮」的 API。`grid_key` 里原本用
  `ctx:select(sel + 9)` 想「往下跳一行」，而 `ctx.select` **不是移动高亮，而是「选中并上屏」** ——
  展开后调 `ctx:select(9)` 等于直接把第 10 个候选提交出去。日志里 `ok=true`、`err=nil`，
  没有任何异常，所以之前被 `pcall` 掩盖成了「静默生效」。
* **探针清单**（`type(ctx.xxx)` 逐个打印，实测结果）：`ctx.select` = **function（= 上屏）**；
  `ctx.select_candidate` / `ctx.set_selected_candidate_index` / `ctx.highlight` / `ctx.move_selection` /
  `ctx.menu` / `ctx.get_menu` / `ctx.selected_candidate_index` / `menu.*` / `composition.select`
  **全部 = nil（不存在）**。
* **修法**：`src/lua/vmenu_core.lua` 的 `grid_key` 重写，**彻底不再调用 `ctx.select`**：
  * `↓`（收起时）→ **展开**成 4 行 × 9 列；
  * `↓`（已展开）→ **收回**（不再上屏）；
  * `↑`（展开时）→ **收回**；
  * `←` / `→` → 直接放行给原生导航器（我们不再碰）。
* **实测（每一步都看候选窗口高度 + 记事本里的上屏标题）**：
  基线 **144** → `↓` **287** → `↓` **144** → `↓` **287** → `↑` **144**，
  **全程标题一直是 `*shi`，没有任何候选被上屏** ✅。
* **⚠️ 仍然做不到的事（重要，别当成已完成）**：「展开后用 `↑` / `↓` / `←` / `→` 移动选中项」。
  用数字键做基准对照实测：`1` → **是**、`2` → **师**（数字键选词正常 ✅）；
  但 `→` 按 1 次或 3 次再按空格，**上屏的仍是「是」（第 1 个）**，展开后 `↓↓` + `→` 也一样 ——
  **四个方向键都不会移动选中项**，原生导航器在这条处理链里没有生效。
  结论：在**不改小狼毫 C++ 源码**的前提下**做不到**（原因是没有 API，不是没写）。
  现状：方向键只负责「展开 / 收起」，**选词请用数字键**（只覆盖前 10 个候选）。
* **文档更正**：0.2.3 文档里那条「`ctx.selected_candidate_index` 是 1 基、`ctx:select(i)` 是 0 基，
  在 `grid_sel()` 里换算」**是错的** —— 那个字段在本机**根本不存在**（探针读到 `nil`），
  换算一直把 `nil` 当成 0 用，这也是当初误判「跳行只是差一位」的原因。
  正确的约束是：**别用 `ctx.select`（它是上屏不是移动高亮），本机没有移动高亮的 API**。
* 遗留清理：`vmenu_core.lua` 里的 `grid_sel()` 现在是**死代码**（已无人调用），可以删。

## [0.2.3] — 2026-09-13

候选窗口改成「**默认单行、按 `↓` 展开 4 行 × 9 列**」（**序号只留第一行 1–9**），
部件拆字的前缀从 `uU` 改成单字母 `u`。

### 新增 · 候选窗口「收起 ⇄ 4 行 × 9 列」

* 需求原文：「默认是直着的显示 然后按向下后才变成 9 乘 4 的竖向方格 然后在最顶端按下向上回到一行
  按向下变成 9 乘 4 同时保留左右选择预选词的功能」。
* 主题 `style/layout/max_width` 由 `300` 改成 **`530`**（逻辑像素；屏幕 150% 缩放下实测**一行正好 9 个**）；
  schema `menu/page_size` 由 `18` 改成 **`36`**（= 9 × 4）。
* `src/lua/vmenu_core.lua`：新增展开状态与方向键二维导航
  （`M.GRID_COLS = 9`、`M.GRID_ROWS = 4`、`M.GRID_OPTION = "vmenu_grid"`、`grid_limit` / `grid_key`）。
  **当时的代码意图**是：
  * `↓`：收起时**展开**（选中项不动）；已展开时往下跳一行（`ctx:select(sel + 9)`）；
  * `↑`：选中项在**第一行**（下标 < 9）时**收回**；否则往上跳一行（`sel - 9`）；
  * `←` / `→`：行内左右移动（「按右键选候选」的习惯保留）；
  * 任何**别的按键**（继续打字、上屏、数字选词）自动收回。
  ⚠️ **这个「跳行」的思路是错的**：`ctx.select` 是「选中并上屏」而不是「移动高亮」，
  于是展开后再按 `↓` 会把候选打出去（**0.2.4 已重写为「展开 / 收起」开关**，见上面 `[0.2.4]`）。
* `src/lua/menu_filter.lua`：正常打字时按状态限制候选个数 —— 收起 **9** 个、展开 **36** 个
  （Weasel 按 `max_width: 530` 自动排成 4 行 × 9 列）。
* `src/lua/menu_processor.lua`：非 v 模式下方向键先交给 `grid_key`；v 菜单内部保持原样。
* **两个坑（都踩过）**：
  * `lua_filter` 与 `lua_processor` **各自 `require` 一份 lua 模块，模块级变量不共享** ——
    所以「是否展开」只能放在 **context option**（`vmenu_grid`）里传递，与 `vraw_mode` 同一思路；
  * ~~`ctx.selected_candidate_index` 是 **1 基**，而 `ctx:select(i)` 是 **0 基**，已换算。~~
    ⚠️ **这条是错的**（0.2.4 实测推翻）：那个字段在本机**不存在**（探针读到 `nil`），
    换算一直把 `nil` 当成 0 用。正确约束见 `[0.2.4]`。
* 实测（候选窗口物理像素；数字取自 `shots\` 取证截图，等于窗口整块区域）：

| 操作 | 候选窗口 | 结果 |
| --- | --- | --- |
| 打 `shi` | 717 × 145 | 收起：9 个候选排成 **2 行**（序号注释把候选撑宽了） |
| 按 1 次 `↓` | 793 × 285 | **4 行 × 9 列** ✅ |
| 再按 1 次 `↓` | 窗口消失 | ✗ 直接上屏（**0.2.4 已修**：现在第二次 `↓` = 收回） |
| `↓` 然后 `↑` | 回到 145 | 收回 ✅ |
| 再打任何字 | — | 自动收回 |

* ⚠️ **已知 bug（0.2.3 存在，0.2.4 已修）：展开后再按 `↓` 会把当前候选直接上屏。**
  当时的复现：`shi` → `↓`（展开）→ 再 `↓` → 候选窗口消失并上屏（三次分别上屏「实」「💩」「使」，
  候选顺序不同是因为雾凇拼音的用户词库会学习）。根因与修法见上面 `[0.2.4]`。
* ~~**已知未完成**：第 2–4 行的序号。~~ **✅ 本次已解决**（见下面「修复 · 第 2–4 行的序号」）。
  原来 rime 按候选下标发号，第 10 个之后会显示 `10`、`11`……，而需求是「下面几行不用序号，
  只需要第一行有 1–9」。第一版尝试是 `menu/alternative_select_labels` 填 36 项 ——
  **实测对 Weasel 无效**（详见下一节）。
* ~~**待复测**：「`↓↓` 与 `↓` + `→`×9 选中同一个候选」。~~ **✅ 已复测：这条旧结论是误判。**
  第二次 `↓` 会直接把候选上屏，所以当时两次「比较」比的其实是被意外上屏的那个字。参见上面的已知 bug。

### 修复 · 第 2–4 行的序号（0.2.3 的遗留项，已实测确认）

**根因（实测）**：`menu/alternative_select_labels` 对 Weasel 的渲染**完全无效**。两种写法都试过 ——

* 写进 `rime_ice.custom.yaml` 的 patch（36 项、10 项两种长度）→ **整份补丁被 rime 拒绝**
  （`page_size` 掉回 9、lua 挂载点消失，等于候选被压制功能失效）；
* 直接写进部署产物 `build/rime_ice.schema.yaml`（36 项，前 9 项 `1`–`9`、后面 27 项分别试过
  空串和零宽空格 U+200B）→ YAML 能过、窗口也正常，但**序号列的像素分布逐段完全相同**
  （1013 px，与改之前一模一样）。

结论：**第 10 个之后的数字不是 rime 给的标签**，所以拿 `alternative_select_labels` 永远去不掉。
（那一行 36 项的配置目前还留在 `build/rime_ice.schema.yaml` 第 142 行，对显示没有影响。）

**最终做法（三段配合，都已生效）**：

1. 主题加 `"style/label_format"` 并留空 —— 关掉**全部**原生序号。
   本机现在写的是 `" "`（一个空格）：实测部署产物 `build/weasel.yaml` 里**原样保留了 `" "`**
   （没有被 trim 成 `""`），效果和空串一样都是「不画序号」；仓库示例
   `examples/weasel.custom.example.yaml` 里用的是 `""`，两种都行。
   顺手确认 `max_width: 530` 未受影响（同一个文件第 541 / 554 行）。
2. `src/lua/menu_filter.lua` 新增 `number_row1(cand, i)`：**只给前 9 个候选**（正好第一行）的
   **comment** 写 `1`–`9`。注释只用于显示、**不进上屏文字** ——
   实测 `shi`+空格 → 是、`shi`+3 → 师。
   （正常打字的两条出口都调用了它：无命中收藏时按 `grid_limit` 截断后编号、命中收藏插到第 2 位后编号。）
3. 同一个文件的 **v 菜单分支**也把序号写进 comment（注释里本来就有数字的，如快捷输入的
   「按 1 · …」，不重复加），否则关掉原生序号后 v 菜单就看不出按几 ——
   实测 `v`→`5`→`2` → 2026-09-13、`v`→`3` → 常用语，说明注释没影响上屏。

**视觉证据**：候选窗口单独截图后用视觉 API 读图确认 —— 4 行候选里**第一行最左边是 1 位数字序号，
第 2/3/4 行没有序号**，四行最左边是候选文字（屎 / 识 / 施 一类）。
图在 `D:\VibeCoding\输入法\shots\show-2-grid.png`、`show-1-single.png`、`show-3-vmenu.png`、
`show-4-quick.png`（**只截了候选窗口那一小块**，没有桌面内容；按惯例**不放**进仓库 `screenshots/`）。

**一个副作用（已确认，非预期但无害）**：序号是**按候选下标 1–9** 写的，而且注释占用宽度 ——
所以**收起状态**下 9 个候选不再是「正好一行」，而是**排成 2 行**（候选窗口高从 74 变成 **145**），
第 2 行那两个（第 8、9 个）**也带数字**。需求里的「下面几行不用序号」只针对**展开后的 4 行**
（第 2–4 行 = 第 10–36 个候选，没有注释）—— 那一部分已达成。

**新踩的坑（改 build 产物时）**：直接改 `build/rime_ice.schema.yaml` 插入行时，
缩进必须和 `page_size` **同一级**（这个文件里是 **2 个空格**）。一度写了 4 个空格，日志立刻报
`config_data.cc:78 Error parsing YAML ... illegal map value`，**schema 整个失效：一个候选都不出、
打字直接出字母**。排查先看 `%TEMP%\rime.weasel\*.log`。

> 小瑕疵（未处理）：v 菜单的序号是逐条写的，而快捷输入子菜单有 10 条（9 项 + 返回），
> 所以「返回」那条前面会显示 `10`（实际按键是 `q`）。只影响观感。

### 变更 · 部件拆字触发键 `uU` → `u`

小狼毫自带的 rime-ice **本来就有**部件拆字（词典 `radical_pinyin`），但触发键是 `uU`，要打 `uUnvzi`。
本次**不新造功能**，只把前缀改成单个 `u`（两行配置，写在 `rime_ice.custom.yaml`）：

```yaml
radical_lookup/prefix: u
"recognizer/patterns/radical_lookup": "^u[a-z]+$"
```

相关结构（原有，未改）：`affix_segmentor@radical_lookup` + `table_translator@radical_lookup`
（`dictionary: radical_pinyin`）+ `reverse_lookup_filter@radical_reverse_lookup`；
词典条目形如 `好	nv'zi	3824`。

* 实测：`u` + `nvzi` → **好**；`u` + `riyue` → **明**；`v`→`5`→`9` + `nvzi` → **好**；
  `v`→`5`→`2`（日期）不受影响。
* **副作用**：**旧的 `uU` 写法失效**；以 `u` 开头的英文词也会被当成拆字。

### 变更 · `v` → 5 子菜单补第 9 项「部件拆字」

* `lua_menu.lua` 的 `yield_quick` 末尾新增 `部件拆字`（注释 `按 9 · 如 nvzi = 女+子`），
  选中后填入 `u`（`menu_processor.lua` 加 `if repr == "9" then replace_input(ctx, "u") return 1 end`）。

### 其它

* `examples/weasel.custom.example.yaml`：`max_width` 改成 `530`、旧注释里那句「实测 300 时…
  每行约 5 个」改写成 530 的实测值，并补上 `"style/label_format"`（序号改由候选注释显示）
  与「第一行 1-9、下面几行干净」的说明；
  `examples/rime_ice.custom.example.yaml`：`menu/page_size: 36` + 部件拆字补丁。
* `src/lua/menu_filter.lua`：除了 `number_row1` 与 v 菜单编号，还更新了文件头的注释
  （说明「序号走注释」的原因），并保持**两处 lua 目录 MD5 一致**后重启 `WeaselServer` 生效。

## [0.2.2] — 2026-09-13

`v` 菜单新增第 5 项**快捷输入**（9 项：计算 / 日期 / 时间 / 星期 / 日期时间 / 农历 / 数字大写 /
Unicode / 部件拆字 —— 最后一项随 0.2.3 的部件拆字改动加入），
并修掉托盘安装脚本在「小狼毫升级后重跑」时会覆盖新版部署器的问题。

### 新增 · `v` → 5「快捷输入」

* 主菜单第 5 项：`快捷输入`（注释 `计算 · 日期`）→ 子模式 `vqi`，子菜单 8 项 + `返回`。
* **机制（重要）**：选中一项后**把该功能的触发前缀直接写进输入框**
  （Lua 的 `ctx:clear()` + `push_input()`，就是原来 `vclip` / `vfav` 那一套 `replace_input`），
  之后所有按键**完全交回原方案**（我们不再拦截），于是雾凇拼音自带的 `recognizer/patterns` +
  `lua_translator` 自然生效 —— **不需要自己实现计算 / 日期 / 农历 / 大写 / Unicode**。
* 实现位置（三个文件，都已同步到仓库 `src/lua/`）：
  * `src/lua/vmenu_core.lua`：`M.mode_of()` 加 `if code:sub(1,3) == "vqi" then return "quick" end`；
    `M.want_type()` 加 `if m == "quick" then return "vqi" end`（vqi 菜单里只留菜单候选）。
  * `src/lua/lua_menu.lua`：主菜单加 `yield(item(seg, "vmenu", "快捷输入", "计算 · 日期"))`；
    新增 `yield_quick(seg)`；入口分派加 `if mode == "quick" then yield_quick(seg) return end`。
  * `src/lua/menu_processor.lua`：主菜单 `if repr == "5" then replace_input(ctx, "vqi") return 1 end`；
    新增 `cur == "vqi"` 分支（数字 1–9 填前缀、`q` 清空返回、其余放行）。
    原来的「第 5 项已去掉」注释改成「第 5 项：快捷输入」；`vset*` 代码仍然保留但菜单进不去。

9 项与实测上屏结果（第 9 项「部件拆字」是随 0.2.3 的部件拆字改动一起加进子菜单的）：

| 数字 | 菜单文字 | 填入的前缀 | 来源 | 实测上屏 |
| --- | --- | --- | --- | --- |
| 1 | 计算 | `cC` | `calc_translator.lua`（recognizer `^cC.+`） | `1+2*3` → **7**；`9*9` → **81** |
| 2 | 日期 | `rq` | `date_translator.lua` | **2026-09-13** |
| 3 | 时间 | `sj` | 同上 | **02:30**（`HH:MM`） |
| 4 | 星期 | `xq` | 同上 | **星期日** |
| 5 | 日期时间 | `dt` | 同上 | **2026-09-13T02:30:14+0800** |
| 6 | 农历 | `N` + 当天 `%Y%m%d` | `lunar.lua`（recognizer `^N[0-9]{1,8}`） | **丙午马年八月初三** |
| 7 | 数字大写 | `R` | `number_translator.lua`（recognizer `^R[0-9]+`） | 输入 `1234` → **一千二百三十四** |
| 8 | Unicode | `U` | `unicode.lua`（recognizer `^U[a-f0-9]+`，需要 `unicode` tag） | 输入 `4e2d` → **中** |
| 9 | 部件拆字 | `u` | `radical_pinyin` 词典（recognizer `^u[a-z]+$`） | 输入 `nvzi` → **好** |

* 三个特别注意：「计算」按下 `1` 之后**必须继续输入算式**（recognizer 是 `^cC.+`，光有 `cC` 不出候选）；
  「农历」按 `6` 时会把**当天的 `YYYYMMDD` 一起填进去**（`os.date("%Y%m%d")`），所以立刻能看到今天的农历；
  「数字大写」「Unicode」「部件拆字」按完还要自己补内容（`R1234`、`U4e2d`、`nvzi`）。
* 生效条件：改完 lua **必须重启 `WeaselServer`**（Lua 模块有缓存），并且
  `D:\rime-sandbox\lua\` 与 `%APPDATA%\Rime\lua\` 两处要保持 **MD5 一致**（本次已同步、已重启，日志无 lua 报错）。
* 本轮**没有可用的截图**：抓屏时机撞上用户正在用电脑（会带上用户自己的桌面内容），
  两张新图已从 `screenshots/` 删掉，所以文档里不引用 v5 的截图。

### 修复 · 托盘安装脚本的「代理识别」

* 原逻辑是 `if (-not (Test-Path $realDep)) { Move-Item … }` —— `WeaselDeployer.real.exe` 已存在时
  不再改名，于是小狼毫升级后重跑会用代理**直接覆盖新版** `WeaselDeployer.exe`（新版真身丢失）。
* 新逻辑：**先编译代理**，再用「大小是否等于代理（5632 字节）」判断当前 `WeaselDeployer.exe`
  是真身还是代理；不是代理就先 `Move-Item` 改名成 `WeaselDeployer.real.exe`（**覆盖旧真身**），
  然后才把代理放进去。
* 实测重跑输出：`WeaselServer.exe 备份已存在，沿用` / `菜单项文字已经是「输入法设置」，跳过` /
  `WeaselDeployer.exe 已经是代理，跳过改名` / `已安装代理 WeaselDeployer.exe（5632 字节）`；
  之后无参数启动仍然打开 vmenu 设置窗口。

### 修正 · 上一版文档里的一处限制说明

* 0.2.1 的文档写着「升级后重跑时新版 `WeaselDeployer.exe` 会被代理直接覆盖、`.real.exe` 可能仍是旧版」——
  该行为已在本版修掉：现在重跑会**自动把新版真身改名保存**为 `.real.exe`，不需要先手动挪走。

## [0.2.1] — 2026-09-13

托盘图标右键菜单第一项变成 **「输入法设置 (S)」**，点它打开 vmenu 可视化设置窗口；
小狼毫自带的设置对话框改从设置窗口里的「小狼毫原生设置」分组打开。

### 新增 · 托盘菜单「输入法设置」

* 托盘右键菜单第一项：`输入法设定 (S)` → **`输入法设置 (S)`**，点击打开 vmenu 可视化设置窗口
  （就是输入法里按 `v` → `1` 打开的那个 WinForms 窗口）。

**机制（源码核对结论）**：托盘右键菜单是 **`WeaselServer.exe` 里的菜单资源** `IDR_MENU_POPUP`
（资源号 105），菜单项的**文字与命令号写死在资源里**，**没有任何配置文件能新增菜单项**
（`weasel.yaml` / `weasel.custom.yaml` 只能改候选窗口样式，改不了托盘菜单）。
服务端对这些命令号的处理只有一件事（源码 `WeaselServer/WeaselServerApp.cpp` 的
`SetupMenuHandlers()`）：**启动安装目录下的 `WeaselDeployer.exe` 并带参数**：

| 命令号（`include/resource.h`） | 服务端执行 |
| --- | --- |
| `ID_WEASELTRAY_SETTINGS` = 40008 | `WeaselDeployer.exe`（**无参数**） |
| `ID_WEASELTRAY_DEPLOY` = 40002 | `WeaselDeployer.exe /deploy` |
| `ID_WEASELTRAY_DICT_MANAGEMENT` = 40010 | `WeaselDeployer.exe /dict` |
| `ID_WEASELTRAY_SYNC` = 40012 | `WeaselDeployer.exe /sync` |

其余项是打开网址 / 打开文件夹 / 检查更新 / 退出。

所以本项目做**两件可逆的事**：

1. **就地改菜单文字**：`WeaselServer.exe` 里的 `输入法设定 (&S)` → `输入法设置 (&S)`。
   这是 **UTF-16 等长替换，只改最后 1 个汉字**（`定`(U+5B9A) → `置`(U+7F6E)，2 个字节），
   字节偏移 `0x220E40`，**不动任何偏移量 / 长度**；脚本改前确认命中 1 处，
   改完回读校验「旧标签 0 处 / 新标签 1 处」。该 exe **没有数字签名**（`NotSigned`，
   同目录 `WeaselDeployer.exe` 也未签名），所以改它不会破坏签名。
2. **安装部署器代理**：把真正的 `WeaselDeployer.exe` 改名为 `WeaselDeployer.real.exe`，
   用 `src/windows/vmenu-deployer-wrapper.cs` 编译出的小代理顶替它
   （`csc.exe /target:winexe /r:System.Windows.Forms.dll`，安装脚本自动编译）：
   不带参数 → 打开 vmenu 设置窗口（`powershell -File vmenu-settings-gui.ps1 -ShowNow`；
   窗口脚本自己有单实例互斥体，已在跑就写 `open-settings.flag` 让常驻实例亮出来）；
   带参数 → 原样转发给 `WeaselDeployer.real.exe`，**重新部署 / 用户词典管理 /
   用户资料同步三个功能完全不受影响**。

* 脚本 `tools/vmenu-tray-setup.ps1`（安装，幂等；`-Revert` 撤销）；
  备份 `C:\Program Files\Rime\weasel-0.17.4\WeaselServer.exe.vmenu-bak` 只在第一次安装时生成。

### 新增 · 设置窗口里的「小狼毫原生设置」分组

* 设置窗口「设置与缓存」页底部新增分组 **`小狼毫原生设置`** 与按钮 **`打开小狼毫原生设置`**，
  用来打开小狼毫自带的设置对话框（标题 `【小狼毫】方案选单设定`，配色 / 字体等）。
* 因为托盘那一项现在被 vmenu 占用了，原生对话框的入口改到这里
  （也可以直接运行 `WeaselDeployer.real.exe`）。
* 实测截图：`screenshots/gui-05-native-settings.png`。

### 变更 · 开始菜单快捷方式改名

* `【小狼毫】输入法设定.lnk` → **`【小狼毫】输入法设置.lnk`**。它指向的也是
  `WeaselDeployer.exe`，所以现在同样打开 vmenu 设置窗口。

### 修复 / 踩坑（详见 `docs/TROUBLESHOOTING.md`）

* **托盘菜单不能靠配置文件新增项**：菜单项写死在 `WeaselServer.exe` 的资源里；
  `WeaselTrayIcon` 里那个 `void CustomizeMenu(HMENU) {}` 是**空实现**，没有可用的配置钩子；
  新增一个「**全新命令号**」的菜单项服务端不会处理（点了没反应）。所以只能「改名 + 改行为」。
* **改 `WeaselServer.exe` 前必须先停掉 `WeaselServer` 进程**：正在运行的 exe 文件被系统锁住，
  写不进去；脚本会自动停 / 起。
* **必须是等长替换**：`定` → `置` 都是 1 个 UTF-16 码元，字节偏移与长度都不变，
  不会破坏文件里任何偏移量。
* **脚本文件本身必须 UTF-8 带 BOM**（`.ps1` 与 `.cs` 都是）：否则 PowerShell 5.1 / csc 会按
  GBK 解析，中文提示变乱码（脚本里匹配用的「输入法设定」是用字符码 `[char]0x8F93…` 拼出来的，
  不受文件编码影响）。

### 已知限制（本节新增）

* 托盘那一项是**改名 + 改行为**，不是新增第 13 项：原生设置对话框的直接入口从托盘挪到了
  vmenu 设置窗口里（服务端只认 `WeaselDeployer.exe` 这一个入口，无法凭空加一个全新命令号）。
* 小狼毫**升级 / 修复安装**会覆盖 `WeaselServer.exe` 与 `WeaselDeployer.exe`，托盘项会退回原样
  （`输入法设置` 变回 `输入法设定` 且指向原生对话框）；重新跑一次 `tools/vmenu-tray-setup.ps1`
  即可（幂等：备份已存在就沿用，菜单文字已是新标签就跳过，代理每次重新编译覆盖安装）。
  注意：脚本只在**没有** `WeaselDeployer.real.exe` 时才做改名，升级后重跑时它通常还在，
  于是本次的 `WeaselDeployer.exe` 会被代理**直接覆盖**，`.real.exe` 可能仍是升级前的旧版。
* `weasel.dll` / `weaselx64.dll` 里也有同样的菜单文字（那是输入法**语言栏**那条右键菜单用的），
  **本次没有改**：它们是注入到所有进程里的 IME 模块，改了要重启所有程序才生效，风险不值得。

## [0.2.0] — 2026-09-13

菜单瘦身、术语改名、**多行候选框**、设置窗口**双击编辑**，以及配套的验证工具与踩坑记录。

### 变更 · 主菜单去掉第 5 项

* `v` 菜单现在只有 **4 项**：`1 设置（图形窗口）` / `2 剪贴板（历史）` / `3 常用语（快捷内容）` /
  `4 原符号（原版 v）`。
* 原来的第 5 项「文字设置」（`vset`）已从菜单删除。`vset` / `vsetc` / `vsetf` / `vsetn` / `vsetx`
  的 Lua 代码**保留但不可再从菜单进入**（只有手打 `vset` 才进得去）。
* 改动位置：`src/lua/menu_processor.lua` 的主菜单分支（只处理 `1`–`4`，其余放行）、
  `src/lua/lua_menu.lua` 的 `yield_menu`（只 yield 4 项）。

### 变更 · 「收藏」→「常用语」（只改用户可见文本）

* `v` 菜单第 3 项文本 `常用语`、注释 `快捷内容`；
* `v`→`3` 列表的标题 / 空态 / 搜索提示改为「常用语 …」「还没有常用语」「没有匹配的常用语：」；
* 正常打字时**候选第 2 位的注释**从 `收藏` 改为 `常用语`
  （`src/lua/menu_filter.lua` 的 `Candidate("vfav", 0, #code, fav.word, "常用语")`）；
* 设置窗口标签页 `收藏内容` → `常用语`，以及窗口内所有按钮 / 提示 / 确认框文本
  （`src/windows/vmenu-settings-gui.ps1`）。
* **未改（刻意保留）**：内部命名与文件格式 —— `favorites.dict.yaml`、候选 `type` 前缀 `vfav`、
  `vset*` 模式、`vmenu-settings.txt` 全部沿用旧名，避免破坏已有数据与配置。

### 新增 · 多行候选框

* 候选窗口换行由 Weasel 主题键 **`style/layout/max_width`** 控制：`0` = 不换行（原行为），
  实测 `300` 时 9 个候选会排成每行约 5 个的多行网格；`620` 实测**不换行**（自然宽度还没超）。
* 一页候选数由方案键 **`menu/page_size`** 控制：原来 `9`，现在改为 **`18`**，
  于是候选框最多约 **4 行 × 5 列**。
* 落地两处（`build/*.yaml` 是实际生效的编译产物，必须一起改）：
  * `weasel.custom.yaml` 加 `patch: "style/layout/max_width": 300`，
    并把 `build/weasel.yaml` 的 `max_width` 改成 `300`（同时镜像到 `%APPDATA%\Rime\build\weasel.yaml`）；
  * `rime_ice.custom.yaml` 加 `patch: menu/page_size: 18`，
    并把 `build/rime_ice.schema.yaml` 的 `page_size` 改成 `18`。
* 回退：`max_width` 改回 `0`、`page_size` 改回 `9`，重启 `WeaselServer`。
* **方向键一律不拦截**：`↓`/`↑`/`←`/`→` 全部交回 librime 原版 `navigator`。
  实测（librime 1.13.1，横向候选框）：`↓` = 选中下一个候选，`→` = 选中下一个候选，
  `↑` = 上一个，都不上屏 —— 用户要求的「保留按向右选候选」因此天然满足。
  ⚠️ **这一条只在「不接管方向键」时成立**：0.2.3 起普通打字时方向键由 `grid_key` 接管
  （`↓`/`↑` = 展开 / 收回），而 **0.2.4 确认 librime-lua 没有「移动高亮」的 API**，
  所以现在 **`←`/`→` 不再移动选中项**（选词请用数字键，见 `[0.2.4]`）。
* 实测截图：`screenshots/ime-06-multirow-candidates.png`（9→18 条、每行约 5 个；
  按 `↓` 后高亮位置在同一行内移动，窗口内 y 197..257）。

### 新增 · 设置窗口双击编辑

* 剪贴板页：双击某一行 → 弹出标题为 `编辑第 N 条` 的编辑框（单行文本框，打开时**全选原文**），
  确定后写回 `clipboard-cache.txt`（`Save-Clipboard` + `Refresh-Clipboard`），
  状态栏显示「已修改第 N 条」；取消 / `Esc` 不改动。
* 常用语页：双击某一行 → 复用原有的 `修改常用语` 弹框（等价于点「修改选中」）。
* 两个列表的侧边提示文字都补了「双击某一条可以直接编辑 / 修改」。
* 端到端已验证：双击第 1 行 → 弹出「编辑第 1 条」→ 输入 `test` + 回车 →
  `clipboard-cache.txt` 第 1 行确实变成 `test`（随后已还原真实数据并校验 sha256 一致）。

### 新增 · 测试工具 `tools/gui-dblclick-test.ps1`

* 用「截图找行 + 真实鼠标双击」验证上面的双击编辑：UIA 看不到这个 WinForms 窗口的子控件，
  只能走这条路（详见 `docs/TESTING.md`）。
* 参数：`-Match`（窗口标题子串，默认 `小狼毫 v 功能`）、`-Row`、
  `-ListTop` / `-ListLeft` / `-ListRight` / `-ListBottom`（列表区域，默认 `ListTop=200`）、
  `-PreX` / `-PreY`（先点一下，例如切标签页）、`-Expect`（弹框标题前缀，默认 `编辑第`）、
  `-TypeInto`（往弹框输入 ASCII 并回车）、`-Out`（保存截图）、`-DryRun`。退出码 0 / 1 / 2。
* 实测几何（150% 缩放、窗口 1464×989、窗口左上角在屏幕 549,189）：表头 y≈176..206，
  数据行高 30 px，第 1 行中心 y≈210、第 2 行 ≈240、第 3 行 ≈270。

### 修复 / 踩坑（详见 `docs/TROUBLESHOOTING.md`）

* **改 `build/weasel.yaml` 不能用 `Get-Content` / `Set-Content`**：PS 5.1 默认按 ANSI/GBK 解码，
  会把 UTF-8 中文读成乱码再写回，YAML 结构损坏。现象是 `WeaselServer` 日志出现
  `Error parsing YAML "…build\weasel.yaml" : yaml-cpp: error at line 356, column 12: end of map not found`，
  **候选窗口完全不显示**（打字时按键被吞、看不到任何候选）。必须用
  `[IO.File]::ReadAllText($p,[Text.Encoding]::UTF8)` + `[IO.File]::WriteAllText(...)`，
  改完再看日志确认没有 `Error parsing`。
* **编辑工具会吃掉 `.ps1` 的 UTF-8 BOM**：PS 5.1 对无 BOM 的 UTF-8 脚本按 ANSI 解析，
  中文变乱码，甚至因「多字节字符吃掉后面的引号」直接语法错误。判别：
  `[IO.File]::ReadAllBytes($p)[0..2]` 必须是 `239,187,191`；改完用
  `[System.Management.Automation.Language.Parser]::ParseFile()` 做语法检查。
* 记入踩坑的还有：UIA 看不到 WinForms 子控件；测试进程不 `SetProcessDPIAware()` 时
  坐标被按 1.5 倍缩放（点错行）；模态弹框不出现在 `Process.MainWindowTitle` 里（要用
  `EnumWindows` + `GetWindowTextW`）；按命令行匹配杀进程会连自己一起杀掉；
  改 Lua 后必须重启 `WeaselServer` 且两个 lua 目录要 MD5 一致。

### 已知限制（本节新增）

* 多行候选框**不能运行时切换**，只能改主题 + 方案两个键并重启服务。
* `vset*` 已成死代码（保留但菜单不可达），是否删除待定（见 `docs/PROGRESS.md`）。

## [0.1.0] — 2026-09-13

首次整理成仓库。以下是**已经实现并在真机上验证过**的能力。

### 新增 · v 功能菜单

* 按 `v` 打开功能菜单：`1 设置 / 2 剪贴板 / 3 收藏 / 4 原符号 / 5 文字设置`
  （`lua_processor@*menu_processor` + `lua_translator@*lua_menu` + `lua_filter@*menu_filter`）。
* 候选文案精简：主菜单 5 个短词，子菜单同样压缩（用户明确要求「说明精简一点」）。
* `v`→`4` 还原原版 `v` 符号输入（`v` 后接 `2` → 二 贰 ² ₂ Ⅱ …）。
* 英文 / ASCII 模式下 v 功能整体关闭。

### 新增 · 剪贴板历史

* 后台进程 `clipboard-sync.ps1` 每 1 秒把系统剪贴板同步到 `clipboard-cache.txt`
  （去重、最新在前、上限 50、多行压平成一行）。
* 输入法内 `v`→`2` 快查：`m`/`+` 每次多看 10 条、`-`/`=` 翻页、`d` 删除模式、`x` 清空（二次确认）、`q` 返回。
* 设置窗口里可复制 / 删除 / 清空 / 重新载入 / 置顶
  （0.1.0 时「双击条目即复制」；0.2.0 起双击改为**编辑**，复制请用「复制到剪贴板」按钮）。

### 新增 · 收藏

* 收藏存 `cn_dicts/favorites.dict.yaml`（`内容<Tab>编码<Tab>词频`），输入法与设置窗口读写同一文件。
* **打字预览**：输入编码**前 3 位**时，收藏内容出现在**候选第 2 位**（`fav_hit` + `menu_filter`）。
  插位后整表 `quality` 重排为严格递减，保证位置稳定。
* **回车调用**：输入与某条编码**完全一致**时按回车，内容直接上屏（`fav_exact` +
  `env.engine:commit_text`）。
* **纯数字编码**：中文模式下数字本来是选字键，`menu_processor` 通过 `digit_prefix`
  在输入为空/全数字且仍是某条数字编码前缀时接管该数字，于是 `138` 这类编码可以输入并出候选。
* `v`→`3` 收藏快查，可继续输入编码过滤。

### 新增 · 可视化设置窗口（WinForms）

* 三个标签页：剪贴板历史 / 收藏内容 / 设置与缓存（列表默认条数 20–50、缓存清理、文件位置）。
* **常驻进程 + 离屏预建**：`v`→`1` 到窗口出现在屏幕上实测 **84–106 ms**
  （改动前每次都要重启 PowerShell 并重新解析 700 多行脚本，2–4 秒）。
* 点 × 只隐藏不退出；重复启动（双击 bat）只会把已有窗口叫到前台。
* `vmenu-watcher.ps1` 变成监督者（单实例互斥体），保证常驻窗口永远有一个。

### 新增 · 部署与验证工具

* `patch-build-schema.ps1`：把 `engine/processors|translators|filters` 等结构性配置
  直接写回 `build\rime_ice.schema.yaml`（本机部署器不会重新编译 schema），可重复运行。
* `tools/`：真按键 + 抢焦点 + 截图（`type-and-shot.ps1`）、窗口抓图（`shot-window.ps1`）、
  组合键 + 抓图（`window-keys-shot.ps1`）、窗口枚举（`list-windows.ps1`）、
  延迟测试（`v1-latency-test.ps1` / `v1-e2e-test.ps1`）、菜单流程截图（`run-vmenu-tests.ps1`）。

### 修复

* `v`→`2` 一按就卡死输入法：根因是 Lua 在 Rime 输入线程里 `io.popen` 读剪贴板。
  现在**输入法进程内绝不启动子进程**，只写标记文件/文本文件，进程由外部脚本管理。
* 设置窗口状态栏不更新：写成 `$status.Text`（`StatusStrip` 本身）而不是 `$statusLabel.Text`。
* 窗口出现在屏幕外（-48000,-48000）：只 `CreateControl()` 不重新定位，`Show()` 不会重算位置。
* 数字编码最后一位丢失：`digit_prefix` 用了 `#s < #k`，改为 `#s <= #k`。
* 状态栏文案、收藏页提示、列表列头等文案统一为「简短说明 + 按键提示」。

### 已知限制

* 候选栏里的操作行（如「显示更多」）**点不动** —— Weasel 的鼠标点击等于提交候选，不经过按键链。
  这是宿主行为，非本项目缺陷。
* 收藏打字命中要求编码 ≥ 3 位；纯数字编码要把编码打完。
* 常驻设置窗口约占 150 MB 内存（秒开的代价）。
* 设置窗口 DPI 不感知，150% 缩放下文字略软。
* 后台服务不会开机自启，重启后需要双击一次 `clipboard-sync.bat`。

### 未确认

* 用户需求「最右边的回车键也要还原」的确切含义（见 `docs/PROGRESS.md` §5 开放问题 1）。
  当前按「回车即可调用收藏内容」实现，字母/数字编码统一。
