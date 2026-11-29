# VoiceOverlayRs —— 悬浮窗 UI 与上屏注入契约（spec-ui）

只读分析来源：`D:/rime-sandbox/voice-overlay.py`（4368 行 UTF-8）与其依赖的规则表 `D:/rime-sandbox/voice_overlay_focus.py`（211 行）。
文中 `Lnnnn` 为 Python 源文件行号，可直接 grep 定位。本文只描述**行为契约**：Rust 侧结构自由，但下列数值、判定顺序、时序与日志文本必须等价。

## 0. 单元 → 行号索引

| Python 单元 | 行 | 职责 |
| --- | --- | --- |
| `fit_text` / `toast_ms` / `out` / `_blend` | L790–L858 | 纯函数：文本自适应、提示时长、日志、颜色混合 |
| `wait_modifiers_up` / `send_text` | L1648–L1687 | 修饰键闸门 + Unicode 注入 |
| `fast_delete_hwnd` / `post_backspaces` / `send_backspaces(_slow)` | L1690–L1862 | 退格双通道与 pacing |
| `stream_step/recover/round`、`reconcile_plan` | L1865–L1965 | 流式与最终对账的**纯决策** |
| `focus_facts` / `focus_target_state` | L1995–L2063 | 焦点现场采集 + 判定（规则表 focus.py L132–L211） |
| `get/set_clipboard_text` | L2067–L2159 | 剪贴板兜底 |
| `enable_dpi_awareness` / `system_dpi` / `ScaledCanvas` | L2163–L2283 | DPI |
| `work_area` / `round_rect` / `PillRenderer` | L2287–L2631 | 几何与像素渲染 |
| `LayeredWindow` / `LayeredView` / `CanvasView` | L2633–L3109 | 窗口与视图 |
| `Overlay` | L3112–L3761 | 状态机、动画、点击、toast、识别编排 |
| `probe_focus` / `copy_text_probe` / `main` | L4241–L4368 | CLI |

## 1. 几何、配色、字体、文本 fit

### 1.1 逻辑设计稿常量（L2342–L2351，类内别名 L3125–L3131）

| 常量 | 值 | 含义 |
| --- | --- | --- |
| DW, DH | 100, 46 | 胶囊本体逻辑尺寸 |
| DPAD | 12 | 投影留白：窗口 = (dw+24) × (DH+24) → 默认 **124×70** |
| DCX, DCY | 24, 23 | 徽章圆心（胶囊内坐标）→ 窗口内 (36, 35) |
| DBADGE_R | 12 | 徽章半径 |
| DBAR_X0, DBAR_PITCH, DBAR_W | 46, 8, 4 | 声波条起点 x、间距、条宽 |
| DNBAR | 6 | 条数；x = 46, 54, 62, 70, 78, 86（末条右缘 90） |
| SS | 4 | 超采样倍数（每像素 4×4 = 16 采样） |
| _CAP_DY, _CAP_BLUR | 2.5, 4.0 | 投影下移、高斯模糊半径（逻辑 px） |
| 本体内缩 | 2 | 矩形 (DPAD+2, DPAD+2)…(DPAD+dw−2, DPAD+DH−2) → 96×42，**圆角 =(DH−4)/2 = 21**（L2469） |
| 声波条中心 y | 23 | 条高 = max(4, h)，端帽半径 = 条宽/2 = 2 |

不变量：胶囊恒定贴底居中；加宽时窗口同步变宽并重算 x（L2843–L2847、L2980–L3017）。

### 1.2 定位（L2859–L2866；画布回退 L3053–L3060）

```
k     = system_dpi()/96                       # L3159
winW  = int(round((dw + 2*DPAD) * k))
winH  = int(round((DH + 2*DPAD) * k))
x     = wa.left + max(0, (wa.right - wa.left - winW) // 2)
y     = wa.bottom - int(round(16*k)) - int(round((DPAD + DH)*k))
```

- `work_area()` = `SystemParametersInfoW(SPI_GETWORKAREA=0x0030)`（L2287–L2292）；失败回退 `0,0,1920,1040`。
- **胶囊底边距工作区底 16 逻辑 px**（窗口含 12 px 投影留白，故 y 里是 DPAD+DH）。
- 画布回退无投影：窗口 = dw×DH 逻辑，`y = wa.bottom - h - round(16*k)`（L3059）。
- 水平只在工作区内居中，**不做屏幕边缘钳制**；`max(0,…)` 防越左缘，宽度上限 560。

### 1.3 DPI（L2163–L2231、L3156–L3160）

1. **必须在创建窗口之前**按序尝试：`SetProcessDpiAwarenessContext(-4)`（pmv2）→ `shcore.SetProcessDpiAwareness(2)`（成功或 E_ACCESSDENIED = −2147024891 均记 `pm`）→ `SetProcessDPIAware()`（`system`）→ `""`。
2. 全失败 ⇒ 空串 + `k = 1.0`（位图被拉伸，功能不受影响）。
3. `k = system_dpi()/96`：`GetDpiForSystem` → 回退 `GetDeviceCaps(hdc, LOGPIXELSX=88)` → 96。
4. 绘制一律写 96dpi 逻辑坐标，`ScaledCanvas`（L2233–L2283）把坐标与 `width=` 乘 k；`create_text` 只缩放坐标，字号由调用方按物理像素给负值（L2273–L2275）。

### 1.4 配色（L760–L771）与不透明度

| 名称 | 值 | 用途 |
| --- | --- | --- |
| TRANS | #010203 | 画布回退色键（胶囊外区域透明） |
| CAP_FILL | #FFFFFF | 胶囊填充 / 渐变顶色 |
| 渐变底 | #F2F3F7 | 竖直渐变（上亮下略暗，L2566） |
| CAP_EDGE | #D1D1D6 | 画布回退 1px 描边 |
| 分层描边 | (0,0,0,30)，宽 max(1, round(0.7*s)) | L2576–L2578 |
| CAP_HAIR | #ECECF1 | 画布回退外圈柔边（模拟 vibrancy） |
| ACCENT | #007AFF | 徽章底（录音 / 复制）、呼吸环 |
| GREEN | #34C759 | ✓ 已上屏 |
| WARN | #FF9500 | ！出错 / 空结果 / 麦克风失败 |
| BAR | #0A84FF | 声波条外侧色 |
| BAR_IN | #5AC8FA | 声波条内侧色（按 j/(DNBAR−1) 线性插值，L2493） |
| TXT | #FFFFFF | 徽章内白色图形 |
| HINT | #8E8E93 | 预留，当前无使用点 |
| INK | #1C1C1E | 提示文字颜色（L2538） |
| 投影 | (15,20,40,78) | 圆角矩形 + GaussianBlur(4.0*s)，先阴影后胶囊（L2556–L2561） |
| --debug-opaque 底 | (255,0,255,255) | 洋红，验证窗口边界（L2554、L2921） |

不透明度：分层窗口走**逐像素 alpha** + `BLENDFUNCTION(BlendOp=0 AC_SRC_OVER, BlendFlags=0, SourceConstantAlpha=255, AlphaFormat=1 AC_SRC_ALPHA)`（L2767）；位图必须 **BGRA 换序后预乘 alpha**（L2762–L2763），顺序错了会出现白边/黑边。画布回退用 1-bit 色键（L3172），无 alpha。

### 1.5 字体与文本 fit

- 字体候选（L2367–L2368，在 %WINDIR%\Fonts 下按序找）：`msyh.ttc → msyh.ttf → msyhl.ttc → simhei.ttf → simsun.ttc → Deng.ttf`。**一个都找不到 ⇒ 只画图形、不画文字，绝不报错**（L2392，日志 `no CJK font found in %s, toast text disabled`）。字体按物理像素缓存。
- 字号序列 `TOAST_FONT_SIZES = (15,14,13,12,11)`（逻辑 px，L781）。分层窗口取 `round(size*s)`（s = k×SS）；画布回退固定 `Microsoft YaHei UI`，`size = -round(14*k)`（L2928、L2969）。
- `fit_text(text, max_w, measure)`（L790–L819）契约：
  1. 空文本 → `(15, "")`；
  2. 从 15 往小试，第一个 `measure(size,text) <= max_w` 胜出，返回**完整文本**（字号优先，宁可小不截断）；
  3. 11 仍放不下 → 二分出最多可显示字数 + 省略号；连省略号都放不下 → `(11, "")`。
- 文本区宽度 `max_text_w = TEXT_MAX_W(560) − DBAR_X0(46) − TEXT_PAD_R(8) = 506` 逻辑 px，乘 s（L2514）。胶囊加宽目标 `dw = max(DW, DBAR_X0 + TEXT_PAD_R + text_w) = max(100, 54 + text_w)`，**上限 560**，宽变 <0.5 视为未变（L2455–L2462、L2529）。
- 绘制锚点 `(DPAD+DBAR_X0, DPAD+DCY)`、`anchor="lm"`（左中）、fill=INK（L2537–L2538）。提示态**不画声波条**，46..94 区域让给文字（L2490）。
- 常量：`TEXT_PAD_R = 8`（L787）、`TEXT_MAX_W = 560`（L786）。

### 1.6 窗口与渲染管线（L2429–L2631、L2633–L2788）

- 分层窗口（首选）：`WS_EX_LAYERED|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE` = 0x00080000|0x80|0x08000000，`WS_POPUP` = 0x80000000，类名 `VoicePillWnd<N>`，标题 `voice-pill`（L2671–L2673）→ 不进任务栏、不抢焦点。
- 出帧顺序：Pillow 超采样绘制 → Lanczos 缩到物理尺寸 → 32bpp **top-down** DIB（`biHeight = -h`）→ 预乘 BGRA → `SetWindowPos(HWND_TOPMOST, …, SWP_NOACTIVATE|SWP_SHOWWINDOW)` → `ShowWindow(SW_SHOWNOACTIVATE=4)` → `UpdateLayeredWindow(ULW_ALPHA=2)`（L2779–L2785）。
- 静态层按 `(glyph, badge, text)` 缓存，每帧只重画声波条 / 呼吸环再缩放（L2540–L2546、L2886–L2902）；失败日志 `pill render error: %r`、`UpdateLayeredWindow failed: %d`。
- 回退：Pillow 缺失或分层窗口建窗失败 → `CanvasView`（无抗锯齿，Tk 画布 + 色键），日志 `layered view failed (%r) -> fallback to tk canvas`（L3105–L3109）。
- 徽章四态几何（L2588–L2630，逻辑 px）：mic（胶囊头 8×10 r4 + 半圆支架 + 立柱 + 底座）、check（三点折线，圆头，线宽 2.4）、bang（竖线 cy−6..cy+1 + 下方 r1.3 点）、copy（两张叠纸：后描边、前实心，r1.8，线宽 1.9）。

## 2. 状态机与动画

### 2.1 状态（L3126）

`HIDDEN / REC（按住录音）/ PROC（转写中）/ DONE（结果提示）`，单一 `self.state`；所有迁移都在主线程（Tk `after` 回调），跨线程只经 `queue.Queue`（L3144、L3671–L3733）。

### 2.2 迁移表（必须逐条实现）

| 起点 | 事件 | 动作 | 终点 |
| --- | --- | --- | --- |
| HIDDEN / DONE | 长按 `start`（L3675） | 若 DONE 先 `_hide()` 并记 `toast dismissed by new recording`，再 `start_rec()` | REC |
| PROC | 长按 `start` | `pending_start = True` + 日志 `chord start queued (busy)`，**不打断** | PROC |
| REC | 再按 start | 忽略 | REC |
| REC | `stop`，时长 < `TAP_MIN = 0.25s` | 清帧、`_hide()`、日志 `record discarded (too short: %.2fs)` | HIDDEN |
| REC | `stop`，时长 ≥ 0.25s | `state = PROC`、glyph=mic/ACCENT、**不再 show / 不重定位**、起识别线程（L3409–L3412） | PROC |
| REC | `abort`（第三键） | 关闸、清帧、日志 `record aborted (third key)`；若已流式上屏且非 no_send → 异步撤回（先等修饰键，再校焦点，L3380–L3389） | HIDDEN |
| REC | tick 中 `now − rec_start > MAX_SECONDS = 60` | 自动 `stop_rec()` | PROC |
| PROC | 识别结果 | 复制分支 → `_toast`；成功 → `_check_feedback`；空 / 失败 → bang/WARN | DONE |
| DONE | 停留定时器到点 | `_finish_done`：**仅当仍 DONE** → `_hide()`；`pending_start` → `after(150)` 补开录音 | HIDDEN |
| REC | 麦克风打不开 | `_mic_failed`：glyph=bang/WARN、`after(1500)` → `_finish_done`（L3306–L3313） | DONE |
| PROC | 点击 | 忽略（不打断识别） | PROC |

### 2.3 各态视觉与时间常量

| 状态 | 徽章 / 色 | 声波条 | 呼吸环 |
| --- | --- | --- | --- |
| HIDDEN | —（窗口 `SW_HIDE`） | 冻结 | 关 |
| REC | mic / ACCENT | 幅度跟随音量 | 开 |
| PROC | mic / ACCENT | 固定正弦 7..21 | 关 |
| DONE 成功 | check / GREEN，无文字 | 保留最后一帧 | 关 |
| DONE 复制 | copy / ACCENT +「已复制」 | 被文字取代（不画） | 关 |
| DONE 失败 | bang / WARN，无文字 | 同上 | 关 |

| 名称 | 值 | 位置 |
| --- | --- | --- |
| 主 tick | 60 ms（首次 `after(50)`） | L3757、L3760 |
| 渲染节拍 | 60 ms，仅 `visible && (dirty || force)` 出帧 | L2886–L2902 |
| 成功停留 | `TOAST_MS = 1600` | L778、L3241 |
| 失败停留 | 900 ms | L3660 |
| 麦克风失败停留 | 1500 ms | L3313 |
| 复制提示停留 | `toast_ms(len) = int(max(1600, min(1600+(n−3)*90, 5000)))`；「已复制」n=3 → 1600 | L822–L829、L3232 |
| 误触点按阈值 | `TAP_MIN = 0.25s` | L153 |
| 长按意图阈值 | `ARM_DELAY = 0.15s` | L152 |
| 录音上限 | `MAX_SECONDS = 60` | L151 |
| DONE → 补开延迟 | 150 ms | L3668 |

动画公式（`now = time.time()`，L3722–L3757）：

- 音量包络：`level = level*0.7 + 0.3*(mean(|int16|)/32768)`（L3246–L3247）。
- REC：`lvl = min(level*600, 40)`；`h_j = 7 + lvl*(0.30 + 0.55*|sin(now*8 − j*0.8)|) + 5*(0.5 + 0.5*sin(now*3.5 + j*0.9))`；clamp `min(h_j, 26)`；绘制 `max(4, h_j)`。
- PROC：`h_j = 7 + 14*(0.5 + 0.5*sin(now*7.0 − j*0.7))`（7..21）。
- 呼吸环：`phase = (now*1.4) % 1.0`；`rr = 14 + 4*phase`（14..18）；`alpha = round(190*(1 − phase))`，`alpha <= 4` 不画；线宽 `max(1, round(2*s))`（L2497–L2504）。画布回退改用 `_blend(ACCENT, CAP_FILL, phase)` 代替 alpha（L3042–L3051）。

### 2.4 显示文字来源

识别全文**从不**画到球上（L783–L785、L3648–L3651）：成功只给绿勾；非输入框 / 注入失败才给「已复制」。`TOAST_TEXT = "已复制"`（L777），`--toast <text>` 可覆盖。唯一显示文字的两条路径：`_toast(text)` 与 `--toast`。

## 3. 鼠标交互

- **命中测试 = 整个窗口矩形**（含 12 px 投影留白）；无子控件、无拖动、无关闭按钮。
- 分层窗口：`WM_LBUTTONDOWN(0x0201)` → `on_click()` → `ov.request_toggle()` → 队列 `toggle`（L2737–L2744、L2820、L3697–L3698）。
- 画布回退：`<Button-1>` → `request_toggle()`（L2970）。
- `toggle` 语义（L3700–L3708）：HIDDEN/DONE → 开录（DONE 先 hide，无日志）；REC → 停录；PROC → 忽略。
- 窗口不可被关闭：`WM_DESTROY / WM_CLOSE` 一律 `return 0`（L2745–L2746）；退出只由主循环结束 / `root.destroy` 触发。
- 回调异常只记 `pill click handler error: %r`，不崩（L2742–L2743）。

## 4. 上屏注入完整算法

### 4.1 一次录音的注入时序

1. `start_rec()`（L3249）：清流式状态（`emitted = ""`、`stream_halt = False`、`rec_gen += 1`）→ `target_hwnd = GetForegroundWindow()` → `focus_target_state()` 定 `copy_only` → 开麦（失败退系统默认，再失败 `_mic_failed`）。
2. 流式线程 `_stream_loop(gen)`（L3316）边说边注入稳定增量。
3. `stop_rec()`：`stream_halt = True` + 关麦 → 时长门槛 → 起 `_recognize` 线程。
4. `_recognize`：ASR 全文 →（copy_only / 空结果分支 /）`_reconcile(text)` 得 `send_part` → 入队 `("result", {display, send, kept, …})`。
5. `_on_result`（主线程）：必要时 `send_text(send_part)`；失败 → 剪贴板兜底；然后切 UI 提示。

### 4.2 焦点判定（L1995–L2063 + focus.py L132–L211）

采集：`fg = GetForegroundWindow()`；`tid = GetWindowThreadProcessId(fg)`；`GetGUIThreadInfo(tid)` → `focus = hwndFocus`、`caret = hwndCaret`（caret **只进日志，不参与判定**）；类名 `GetClassNameW`（buf 256，取不到给空串，不参与负判）。UIA（可选模块）`_uia.focused_verdict() → (state, {ct, cls, name})`，`uia_ok` 表示这一轮真的工作。

判定顺序（9 步，**不可重排**，focus.py L132–L187）：

1. 顶层类名 ∈ 绝无可编辑区名单 → NONEDIT（最高优先，防陈旧 hwndFocus）。
2. UIA = EDIT → EDIT。
3. UIA = NONEDIT → NONEDIT。
4. `focus_hwnd == 0` → UNKNOWN。
5. 顶层类名 ∈ 自绘输入框白名单 → EDIT。
6. 焦点类名**包含**编辑子串（edit、richedit、textbox、…、_wwg、editor、monaco、internet explorer_server …）→ EDIT。
7. 焦点类名 ∈ 死物名单（button、static、directuihwnd、shell_traywnd、progman、workerw …）→ NONEDIT。
8. 焦点类名 ∈ 白名单或含 token（chrome_widgetwin、mozillawindowclass、webview …）→ EDIT。
9. 其余 → UNKNOWN。

名单位置：NONEDIT 顶层 focus.py L49–L59、NONEDIT 焦点 L64–L80、EDIT 顶层 L84–L92、EDIT 子串 L95–L100、EDIT token L103–L104。**故意不收录** `TkChild`、`Windows.UI.Core.CoreWindow`、`Chrome_RenderWidgetHostHWND`（判不了 → UNKNOWN → 注入）。

最终策略 `wants_copy(state, uia_ok)`（focus.py L190–L211）：NONEDIT → 复制；UNKNOWN 且 `uia_ok == True` → 复制；UNKNOWN 且 UIA 不可用 → **照旧注入**（防呆：UIA 挂了严禁全变复制）；EDIT → 注入。若规则表打包丢失（`FOCUS_OK == False`）→ 恒定注入、`copy = False` 并日志告警。

`copy_only == True` 的连锁效应：不启动流式（日志 `stream disabled: focus is not an edit box`）；识别完 `set_clipboard_text(text)`（`not no_send` 时）→ 入队 `{display, send: "", copy: copied}`。

### 4.3 流式：partial → 已上屏（L1865–L1928、L3316–L3378）

- 50 ms 轮询；无新音频不重识别；`audio_len = bytes/(16000*2)`，`< STREAM_MIN_AUDIO = 0.6s` 跳过。
- 节流：`interval = min(1.0, max(0.4, audio_len*0.08))`；距上次识别不足则跳过。
- `stream_round(prev, partial, emitted)` 纯决策：
  - `stream_step`：`prev == ""` → 返回 `""`（**首轮只播种，绝不下发**）；否则取 prev/cur 公共前缀 `stable`；`stable.startswith(emitted)` → 返回尾巴；否则 `None`。
  - `stream_recover`：`emitted/partial` 为空 或 `len(partial) <= len(emitted)` → `None`；重叠区错位数 `bad > max(4, len(emitted)//3)` → `None`（冻结）；否则返回 `partial[len(emitted):]`。
  - 返回 `(delta, "stable" | "forward" | "deferred")`。
- 下发门槛：`len(delta) < STREAM_MIN_DELTA(1)` 跳过；`GetForegroundWindow() != target_hwnd` → 关闸 + 日志 `stream stop: focus changed`（**绝不打进别的窗口**）；否则 `send_text(delta)`（no_send 跳过），`emitted += delta`，日志 `stream +%d chars (total %d)`。
- 首轮播种 + 双轮稳定 ⇒ 用户看到首字最早约 `0.6s 音频 + 0.4s 间隔`。

### 4.4 最终对账 `reconcile_plan(text, emitted)`（L1930–L1965）

| 模式 | 条件 | payload | 行为 |
| --- | --- | --- | --- |
| none | `emitted == ""` | 最终全文 | 整段 `send_text` |
| keep | `text.startswith(emitted)` | 尾巴 | **零退格**，只补尾巴 |
| trim | 公共前缀 p>0 但 ≠ emitted | `(trim = len(emitted) − p, text[p:])` | 退 `trim` 个再补 `insert` |
| rewrite | p == 0（trim 已覆盖，分支保留） | trim = len(emitted) | 退光重写 |
| keep_all | `text == ""` 且曾流式 | `""` | **一个字都不删**，算成功（`kept = len(emitted)`） |

`_reconcile` 护栏顺序（L3449–L3497，**顺序不可换**）：

1. `no_send` → 直接返回最终全文（不碰键盘、不退格）。
2. `wait_modifiers_up()` 失败（上限 120 s）→ 保留流式文字、不追加，日志 `reconcile timeout: keep streamed text, append nothing`，返回空串。
3. `_focus_ok()` 失败（前台已非 `target_hwnd`）→ **绝不跨窗口退格**，日志 `reconcile retract skipped: focus changed (text left in place)`，返回空串。
4. `send_backspaces(trim, reconcile_secs())` 失败 → 日志 `reconcile retract failed: append nothing`，返回空串。
5. 成功 → 日志 `reconcile: removed %d chars in %.0fms (budget %.1fs)`，返回 `insert`。

不变量：**退格数必须恰好等于已上屏里要抹掉的那一截**；少退留垃圾，多退吃用户原文。`trim + len(insert) <= len(emitted) + len(text)` ⇒ trim 永不比重写慢（L1943–L1948）。

### 4.5 `send_text`（L1663–L1687）

- 逐 **UTF-16 code unit**（`text.encode("utf-16-le")`，代理对拆成两个单元）→ 每单元一对 `INPUT{type = INPUT_KEYBOARD = 1, ki.wScan = unit}`，`dwFlags = KEYEVENTF_UNICODE(0x0004)` 与 `KEYEVENTF_UNICODE|KEYEVENTF_KEYUP(0x0002)`；**一次 `SendInput(2n, arr, sizeof(INPUT) = 40)`**。
- 仅 `sent == 2n` 算成功；否则日志 `SendInput partial: %d/%d` 并返回 False。部分投递**不可安全重发** ⇒ 调用方转剪贴板兜底，不得重试。
- 空文本直接 True；不使用剪贴板 / 输入法；KEYEVENTF_UNICODE 走硬件输入队列，优先级低于已投递消息 ⇒ 退格一定先被消费（L1719–L1727）。

### 4.6 退格：目标选择、双通道、pacing

`send_backspaces(n, budget=None)`（L1796–L1826）：

1. `n <= 0` → True。
2. **修饰键护栏**：任一 `CTRL_VKS / WIN_VKS` 仍按下 → 日志 `backspace skipped: modifiers still held (n=%d)`，返回 False（Ctrl+Backspace 删词会吃掉用户内容）。`budget` 缺省现读 `reconcile_secs()`（每次现读，改设置下次生效）。
3. 快通道（`fast_delete_enabled()` 默认 True，voice-settings.txt 的 `fast_delete=` 可关）：
   - 目标 `fast_delete_hwnd()`（L1690–L1715）= `focus or fg`，类名取 `focus_cls or fg_cls`；类名 ∈ FAST_DELETE_BLOCK_CLASSES（UWP/XAML 岛，L305–L311）或缺 `FOCUS_OK` → 退回慢通道并日志 `fast delete: %r 不吃投递键消息 -> 退回慢通道`；类名已在会话级 `_FAST_BAD_CLASSES` → 同样退回。
   - `post_backspaces(hwnd, n, budget)`（L1739–L1793）：`per = budget/n`；每格 `PostMessageW(WM_KEYDOWN = 0x0100, VK_BACK = 0x08, lParam = 1|(scan<<16))` + `PostMessageW(WM_KEYUP = 0x0101, …, lParam|1<<30|1<<31)`，成功后 `posted += 1`，格间 `sleep(per)`（per = 0 即一口气）。`scan = BACKSPACE_SCAN`（`MapVirtualKeyW(VK_BACK, MAPVK_VK_TO_VSC)`，取不到用 0x0E）。
   - 返回**真正投出的键数**：`posted == n` → True；`0 < posted < n` → 慢通道补 `n − posted`（budget 0.0，**绝不能用 n 补**）；`posted == 0` → 记黑名单，整段走慢通道。
   - 探活 `SendMessageTimeoutW(WM_NULL, SMTO_ABORTIFHUNG, 2000)` 只用于「目标卡死就收手」，**不是队列栅栏**。
   - 日志：`fast delete: %d/%d chars -> %s in %.0fms (%.2fms/键, budget %.1fs)`，无响应追加 ` [target unresponsive]`；被拒 `fast delete: PostMessage(WM_KEYDOWN|WM_KEYUP) rejected at %d/%d`；全失败 `fast delete: 一个都没投出去 (%s) -> 退回慢通道`。
4. 慢通道 `send_backspaces_slow(n, budget)`（L1829–L1862）：`keybd_event(VK_BACK, 0x0E, 0)` → `sleep(hold)` → `keybd_event(…, KEYEVENTF_KEYUP)` → `sleep(gap)`，每格 ≥ `BACKSPACE_FLOOR = 0.024s`（再快会静默丢键，实测 5~7/12）。日志 `slow delete: %d chars in %.0fms (%.0fms/键, budget %.1fs)`，恒返回 True。

pacing 纯函数（**必须同式实现**）：

```
backspace_pace(n, budget):                 # 慢通道, L240-L269
    per = budget/n - BACKSPACE_OVERHEAD(0.009)
    if per < BACKSPACE_FLOOR(0.024): per = 0.024
    hold = per/2                           # BACKSPACE_HOLD:BACKSPACE_GAP = 0.012:0.012
    gap  = per - hold
fast_delete_pace(n, budget):               # 快通道, L331-L346
    return max(budget, 0) / n              # 无下限, 0 = 一口气
```

`reconcile_secs()`（L272–L296）：读 voice-settings.txt 的 `reconcile_secs=`，只接受 `0.0..3.0`，`0` = 不铺时长（默认），非法/越界回默认 0.0。

### 4.7 剪贴板兜底（L2067–L2159）

| 触发 | 位置 | 复制内容 | 日志 |
| --- | --- | --- | --- |
| `copy_only`（焦点不在输入框） | L3587–L3595 | 最终全文 | `clipboard fallback: %d chars, copied=%s` |
| `send_text` 部分投递失败 | L3641–L3645 | `display`（全文） | `send failed -> clipboard fallback: copied=%s` |
| 云端流式发送失败 | L3517–L3521 | 置 `copy_only = True`，等全文再复制 | `cloud stream send failed -> final clipboard fallback` |

实现契约：`CF_UNICODETEXT = 13`；`GlobalAlloc(GMEM_MOVEABLE = 0x0002, len(utf16le)+2)` → `GlobalLock` → `memmove` → `GlobalUnlock` → `OpenClipboard`（失败退避重试 `CLIP_RETRY = 5` 次，间隔 `0.03*(i+1)` s）→ `EmptyClipboard` → `SetClipboardData` → `CloseClipboard`。**SetClipboardData 成功后绝不能 GlobalFree**（所有权已交系统）；失败路径必须 GlobalFree（L2096–L2125）。失败日志：`clipboard: OpenClipboard busy, copy skipped` / `EmptyClipboard failed` / `GlobalAlloc failed` / `GlobalLock failed` / `SetClipboardData failed`。

### 4.8 失败时用户可见行为

| 失败 | 悬浮球显示 | 停留 |
| --- | --- | --- |
| 麦克风打不开（含回退失败） | bang / WARN | 1500 ms |
| 识别为空且无流式文字 | bang / WARN | 900 ms |
| 识别为空但有流式文字 | check / GREEN（算成功，保留文字） | 1600 ms |
| 注入失败 → 已复制 | copy / ACCENT +「已复制」 | 1600 ms |
| 只想复制（非输入框） | 同上 | 1600 ms |
| 退格被护栏拦下 / 焦点已变 | UI 仍按正常 result 走（可能绿勾），日志留证 | — |
| 录音过短 | **不显示**，直接隐藏 | — |

### 4.9 云端流式（L3499–L3524，启用 cloud 后端时）

`_emit_cloud_partial(text, gen)`：`gen != rec_gen` 或 `state != PROC` → 停止消费；`copy_only` 或 text 不以 `emitted` 开头 → 交最终对账（返回 True）；`delta = text[len(emitted):]`；发前必须 `wait_modifiers_up()`，发前二次校验 gen/state/`_focus_ok()`；`send_text` 失败 → `copy_only = True`。日志 `cloud stream +%d chars`、`cloud stream stopped: modifiers still held`、`cloud stream stopped: recording or focus changed`。

## 5. CLI 开关语义（L4283–L4364）

| 开关 | 语义 | 验收标准 |
| --- | --- | --- |
| `--selftest` | 纯函数 + Win32 结构自检，不建窗 | 无 assert 失败；末尾输出 `focus selftest: fg=… focus=… state=…` 与 `selftest OK (%d chord events)`；退出码 0。必须覆盖 `sizeof(INPUT) == 40`、工作区宽高 > 200、`_blend("#000000","#FFFFFF",0.5) == "#808080"`、stream/reconcile 全用例、focus 17 组用例（Chrome 空白页 UIA=NONEDIT、Notepad/Edit 无 UIA → UNKNOWN）、`wants_copy` 四组、`fit_text("已复制",100,…) == (15,"已复制")`、超长文本以省略号结尾且更短、`fit_text("",…) == (15,"")`、`toast_ms(3) == 1600`、`1600 < toast_ms(40) <= 5000`、`toast_ms(1e6) == 5000`、`toast_ms(1e6, 2500) == 2500` |
| `--probe-focus` | 打印当前焦点判定 | 退出码 0；stdout 顺序稳定 8 行：`前台窗口类名 :`、`焦点控件类名 :`、`焦点控件句柄 :`、`caret 句柄   :`、`UIA 判定     :`、（可选）`UIA 焦点元素 : ControlType=%s(%s) class=%r name=%r`、`判定         : edit|nonedit|unknown`、`本轮行为     : …`；UTF-8 强制（`sys.stdout.reconfigure(encoding="utf-8")`） |
| `--copy-text [text]` | 写剪贴板并读回校验，默认 `语音输入测试` | 三行：`set_clipboard_text -> True|False`、`读回            -> '<原文>'`、`结论            -> OK（剪贴板通路正常）| FAILED`；读回等于原文才退出码 0，否则 1 |
| `--simulate` | 不真上屏（`no_send = True`），自动模拟一次长按：`+400ms` 按下配置键 → `+5400ms` 反向松开 → `+9500ms` destroy；豁免单实例 | 球出现→录音→转写→提示→自动消失；日志 `overlay started (simulate)`；**目标窗口不得出现任何字符**（no_send 同时屏蔽流式与最终发送）；约 9.5 s 自行退出，退出码 0 |
| `--debug-opaque` | 关透明做边界对照：洋红 `(255,0,255)` 底、不设 `-transparentcolor`、画布回退两层圆角矩形也填洋红；同样 `no_send` 且豁免单实例 | 能看到完整 124×70（k 缩放后）矩形边界，圆角 / 描边清晰；`+300ms` 进录音态并保持，`+8000ms` destroy；零注入 |
| `--canvas` | 强制 Tk 画布回退视图（`force_canvas`），可与其它开关组合 | 日志 `view=canvas (pillow=<bool> force_canvas=True)`；窗口仍贴底居中、点击可开 / 停录音；允许无抗锯齿 |
| `--toast [text]` | 只弹一条固定提示（不录音、不碰剪贴板）；`no_send = True`、豁免单实例；缺省文本 = `TOAST_TEXT`（下一参数以 `-` 开头则不取） | `+300ms` 调 `_toast(text)`；`+300+toast_ms(len(text))+1000` destroy；徽章变 copy、胶囊按文本撑宽（上限 560）、日志 `toast: <text>`；长短文本停对应时长 |
| 无开关 | 常驻实例 | 先 `single_instance()`（`CreateMutexW("RimeVoiceOverlaySingleton")`，`GetLastError() == 183` 即已存在 → 日志 `another instance running, exit` 并返回 0）；再 `log_asr_backend()` → `overlay started` → 主循环 |

单实例豁免（L4301–L4304）：`simulate | opaque | toast` 任一即豁免，可与常驻实例并存。

## 6. 日志文本契约（`out()` L840–L849）

格式：`"%H:%M:%S " + msg`，追加写 `APP_DIR/voice-overlay.log`（`LOG_PATH`，L102），加锁串行；同时 `print(line, flush=True)`；写文件异常吞掉。

启动 / 生命周期（**逐字保留**）：

| 文本 | 位置 |
| --- | --- |
| `dpi mode=%s scale=%.2f`（unaware 时 1.00） | L3160 |
| `view=layered win=%dx%d ss=%dx supersample` | L3101 |
| `view=canvas (pillow=%s force_canvas=%s)` | L3107 |
| `layered view failed (%r) -> fallback to tk canvas` | L3105 |
| `focus module: ok` / `focus module: MISSING -> 兜底复制不可用（打包漏了 voice_overlay_focus）` | L4313 |
| `uia module: ok` / `uia module: MISSING -> 浏览器空白页面仍会被判成输入框（打包漏了 voice_overlay_uia）` | L4315 |
| `hotkey=%s` | L4319 |
| `overlay started` / `overlay started (simulate)` / `overlay started (toast)` | L4359–L4360 |
| `another instance running, exit` | L4303 |
| `show wa=(%d,%d,%d,%d) geom=%dx%d+%d+%d view=layered|canvas` | L2872、L3066 |
| `show hwnd=%d state-ok` | L2876、L3086 |
| `restore focus -> hwnd=%d ok` / `restore focus: 还原失败（不影响录音，用户点一下窗口即恢复）` / `restore focus: 原前台窗口已关闭，跳过` | L2316–L2322 |

录音 / 识别 / 注入（grep 用，勿改措辞）：`record start (mic=%s)`、`record stop, %.2fs, %d chunks`、`record discarded (too short: %.2fs)`、`record aborted %s`、`mic open failed: %r`、`mic fallback: %s -> system default (%s)`、`mic default open failed too: %r`、`focus target=%s fg=%s focus=%s caret=%s uia=%s ct=%s name=%r -> copy only|inject`、`chord start queued (busy)`、`toast dismissed by new recording`、`toast: %s`、`toast: check`、`stream +%d chars (total %d)`、`stream revise deferred (emitted=%d, partial=%d)`、`stream revise forward +%d chars (mid part fixed at release)`、`stream stop: focus changed`、`stream disabled: focus is not an edit box`、`recording partials disabled: cloud streams after release`、`stream: asr failed, streaming stops`、`reconcile: keep %d, tail +%d`、`reconcile: trim (emitted=%d, final=%d, del=%d, ins=%d)`、`reconcile: rewrite (emitted=%d, final=%d)`、`reconcile: removed %d chars in %.0fms (budget %.1fs)`、`reconcile timeout: keep streamed text, append nothing`、`reconcile retract skipped: focus changed (text left in place)`、`reconcile retract failed: append nothing`、`result: %s`、`result: (empty)`、`result: (empty final, %d streamed chars kept)`、`send failed -> clipboard fallback: copied=%s`、`retracted %d streamed chars`、`retract skipped: modifiers still held`、`retract skipped: focus changed (text left in place)`、`backspace skipped: modifiers still held (n=%d)`、`result: (empty final)`。

渲染：`pill frame %d: render+present %.1fms`（仅前 2 帧或 >25ms）、`pill render error: %r`、`pill destroy error: %r`、`pill click handler error: %r`、`UpdateLayeredWindow failed: %d`、`font %s load failed: %r`、`no CJK font found in %s, toast text disabled`。

## 7. Rust 验收硬契约清单

1. 几何：胶囊 100×46 逻辑、圆角 21、窗口 = 胶囊 + 2×12 投影留白、徽章圆心 (24,23) r12、6 条声波 x = 46+8j 宽 4、底边距工作区 16 px、水平居中、宽度上限 560、文本右留白 8。
2. DPI：建窗前设 pmv2 → pm → system；k = DPI/96；所有绘制坐标 ×k；漏了就是「发虚」回归。
3. 逐像素 alpha 必须 BGRA 换序后预乘；`UpdateLayeredWindow(ULW_ALPHA)` + `BLENDFUNCTION(0,0,255,1)`；窗口 ex 样式 LAYERED|TOOLWINDOW|NOACTIVATE。
4. 四态 + 上表 11 条迁移；PROC 不重定位 / 不重新 show；DONE 期间新 start 立即开录（不排队）；PROC 期间 start 排 `pending_start`，在 `_finish_done` 里延迟 150 ms 补开。
5. 动画：tick / 渲染 60 ms；REC / PROC 条高公式与 clamp（26 / 4）；音量包络 0.7/0.3；呼吸环 phase = 1.4t、alpha = 190(1−phase)、≤4 不画；成功 1600 ms、失败 900 ms、麦失败 1500 ms、复制 `max(1600, min(1600+(n−3)*90, 5000))`。
6. 点击 = 整个窗口矩形；REC→停、HIDDEN/DONE→开、PROC→忽略；无拖动 / 无关闭。
7. 注入：一次 `SendInput` 投 2n 个 Unicode down/up；`sent != 2n` 即失败且**不得重试**（转剪贴板）。
8. 流式：首轮只播种；双轮公共前缀；stable 不以 emitted 开头时前向续发，错位 > max(4, len/3) 才冻结；每次下发前校验前台窗口未变。
9. 对账：none / keep / trim / rewrite / keep_all 五模式 + 护栏顺序（no_send → 修饰键 → 焦点 → 退格成败）；退格数 == 要抹掉的字符数。
10. 退格：先修饰键护栏；快通道 PostMessage 键对（scan 0x0E、lParam 位段），部分投递只补差值，全失败退回慢通道并记会话黑名单；慢通道 keybd_event 每格 ≥ 24 ms、hold:gap = 12:12；pacing 公式含 9 ms 固定开销。
11. 焦点：五张名单 + 判定 9 步顺序 + wants_copy 三规则；caret 只进日志；UIA 不可用时 UNKNOWN 必须注入（不得复制）。
12. 剪贴板：CF_UNICODETEXT、GMEM_MOVEABLE、5 次退避、成功不释放、失败必释放。
13. 日志：`HH:MM:SS msg`、追加 + stdout 双写、`overlay started` 等文本逐字保留（测试与用户支持都靠 grep）。
14. CLI：8 个开关语义与退出码、单实例互斥（`RimeVoiceOverlaySingleton`）与三个豁免项。
