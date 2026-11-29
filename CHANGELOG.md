# 变更记录（CHANGELOG）

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)。
本项目在真机（Windows 11 + Weasel 0.17.4 + librime 1.13.1 + rime-ice）上验证。

## 未发布

### 修复 · 安装包隐私、辅助脚本与升级体验（0.17.4.56）

- **去掉发布二进制里的开发者路径**：`VoiceOverlayRs/src/asr.rs` 原先把 `D:\王修翊\llama.cpp`、`D:\VibeCoding\输入法` 写死为兜底目录（发布版 `VoiceOverlay.exe` 里能直接搜到真实姓名）。现在 llama 目录按 `%RIME_LLAMA_DIR%` → `exe\llama.cpp` → `%LOCALAPPDATA%\vmenu\llama.cpp` 查找，模型目录按 `%RIME_VOICE_DIR%` → exe 目录 → `exe\models` → `%APPDATA%\Rime\voice-models` 查找，源码中已无任何盘符/用户名常量。
- **重编译抹掉 panic 位置串**：两个 Rust 程序均加 `--remap-path-prefix`（`C:\Users\SeanWang` → `c:\users\user`，源码盘 → `X:\app`）重新构建；解包后对 `profile/VoiceOverlay.exe`、`profile/VMenuSettings.exe` 逐字节扫描，`王修翊` / `SeanWang` / `VibeCoding` 命中数均为 0（`llama.cpp` 仅作为子目录名出现）。
- **补全安装包漏掉的辅助脚本**：原包只有 4 个 .bat，`语音输入.bat`、`重建部署.bat` 依赖的 `voice-input.py` / `patch-build-schema.ps1` 根本不在包里（双击必失败）。本次把 `voice-input.py`、`voice-overlay.py`、`patch-build-schema.ps1`、`dict-manager.ps1`、`add-word.ps1`、`clipboard-sync.ps1`、`clipboard-sync-stop.ps1`、`clipboard-sync.bat`、`vmenu-watcher.ps1`、`vmenu-watcher-stop.ps1`、`vmenu-settings-gui.ps1`、`vmenu-tray-setup.ps1`、`自启-注册.ps1`、`安装.bat`、`安装-收尾.bat`、`安装-收尾.ps1`、`词库管理.bat`、`加词.bat`、`修复开机自启.bat`、`下载Qwen模型.bat`、`Stop-Helpers.bat`、`vmenu-deployer-wrapper.cs` 一并装入 `profile\`。
- **升级不再重置用户设置**：`profile-overlay.nsh` 的 robocopy 增加 `/XF` 保护 10 个用户文件 —— `favorites.dict.yaml`、`mydict.dict.yaml`、`custom_phrase.txt`、`clipboard-cache.txt`、`voice-settings.txt`、`vmenu-settings.txt`、`grid-settings.txt`、`candidate-settings.txt`、`fuzzy-settings.txt`、`smart-punct-settings.txt`；同时加 `/R:1 /W:1`（不再百万次重试），备份目录名从写死的 `weasel-backup-pre-0.17.4.49` 改为 `weasel-backup-pre-<版本>-<时间戳>`，重复升级不再互相覆盖。已用 robocopy 实测：预置的用户网格设置/个人词典/剪贴板/语音设置原样保留，`rime_ice.custom.yaml` 仍被新版覆盖（这样旧版的 numfav 钩子能随升级清掉）。
- **文档按实测修正**：常用语实际排在候选**第 3 位**（`nova_*` 过滤器会把 `place(buf,2,…)` 再往后顶一位），改为「认『常用语』注释不认位置」；`shi` 按 `3` 上屏「事」（「师」在第 6 位）；`menu/page_size` 实测为 `45`（一屏 36 个 + 符号面板槽位，文档原写 36）；`vn` 模式空格是死键、编码打错回车静默清空；`v`→`3` 是快捷输入、`v`→`4` 才是常用语列表（两份 `使用说明.md` 同步）。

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

