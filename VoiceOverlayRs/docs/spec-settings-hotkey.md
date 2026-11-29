# 语音悬浮球契约 · 设置 / 热键 / 麦克风

源文件：`D:/rime-sandbox/voice-overlay.py`（UTF-8，4368 行）。所有行号均指该文件。
本文只覆盖「设置读取、热键状态机、麦克风枚举」三块；上屏/ASR/UI 另有文档。

---

## 0. 路径与日志（Rust 必须复刻）

| 项 | 定义 | 行号 |
|---|---|---|
| `APP_DIR` | 打包(frozen) = `dirname(sys.executable)`；否则 = 脚本所在目录 | 97-101 |
| `LOG_PATH` | `APP_DIR/voice-overlay.log`（UTF-8，**追加**模式） | 102 |
| `RIME_DIR` | 见下 resolve_rime_dir 优先级 | 105-123, 142 |
| `VOICE_SET_PATH` | `RIME_DIR/voice-settings.txt` | 365 |
| `MIC_LIST_PATH` | `RIME_DIR/mic-devices.txt` | 681 |
| `MIC_LIST_REQUEST` | `RIME_DIR/mic-devices.refresh` | 682 |

`RIME_DIR` 解析顺序（第 105-123 行）：`1)` 环境变量 `RIME_DIR`（须是已存在目录）→ `2)`
注册表 `HKCU\\Software\\Rime\\Weasel` 的 `RimeUserDir`（须存在）→ `3)``%APPDATA%\\Rime`
（存在即用）→ `4)` 旧开发目录 `D:\\rime-sandbox`（存在即用）→ `5)` 兜底
`%APPDATA%\\Rime`（即使不存在）。

### 日志行格式 (`out()`, 第 837-849 行)

```
HH:MM:SS <msg>\n      # time.strftime("%H:%M:%S")
```
- 用全局 `_LOG_LOCK` 串行化（多线程写同一文件，必须串行）；
- 打开失败静默吞掉（`except: pass`），**绝不因日志失败影响主流程**；
- 若 `sys.stdout` 非 None 同时 `print(line, flush=True)`。
- Rust：必须同时写文件 + 可选写 stdout，时间戳只用时分秒、本地时间、无日期。

**关键日志文本（照抄字符串以便对比）：**
- `mic list written: %d devices`（第 706，数量 = 行数-1，不含 default 行）
- `mic list write failed: %r`（第 708）
- `query_devices failed: %r`（第 576）
- `hotkey config invalid (%s), use default`（第 1300）
- `hotkey reloaded -> %s`（第 1365，%s=format_hotkey）
- `keyboard poller started (%dms, no hook) hotkey=%s`（第 1560）
- `hotkey poller %s (settings window recording)`（第 1575-1576，paused/resumed）
- `chord aborted by third key: vk=0x%02X (%s)`（第 1477，%s=vk_to_token）
- `chord callback error: %r`（第 1466）
- `poller error: %r`（第 1604）
- `keyboard poller stopped`（第 1605）
- `hotkey=%s`（第 4319，启动时打印当前格式化的热键）
- `toast dismissed by new recording`（第 3681）
- `chord start queued (busy)`（第 3687）

---

## 1. voice-settings.txt 全部键（Python 侧读取的）

格式：每行 `key=value`；解析一律「按前缀 `startswith(key)` 取第一个 `=` 右侧并 strip」。
文件缺失、字段缺失、非法值 → **一律退回默认，绝不抛错/罢工**。写入方是 C# 设置窗口
（整文件重写），Python 只读。

| 键 | 类型 / 取值 | 默认 | 影响 | 行号 |
|---|---|---|---|---|
| `hotkey` | 字符串，token 用 `+` 连接（见 §2） | `ctrl+win` | 录音触发组合键；0.4s 热更新 | 1200, 1290-1305 |
| `hotkey_recorder_pid` | 十进制 int（进程 pid） | 无（缺失=不在录制） | 该 pid 存活时**暂停热键检测**（避免录制动作被当成长按） | 1322-1332 |
| `punct_to_space` | 布尔：`1/true/on/yes`（大小写无关） | `true` | 识别结果标点→空格（见 §5） | 380-390 |
| `reconcile_secs` | float，仅 0.0–3.0 有效 | `0.0` | 「替换预览」整段退格铺开的墙钟时长；**0 = 一口气投完**；越界/非法→默认。每次替换前重读 | 209-296 |
| `fast_delete` | 布尔：`1/true/on/yes` | `true` | 快通道（PostMessage 退格）；关掉走慢通道 | 300, 318-323 |
| `asr_device` | enum `auto/cpu/gpu` | `auto` | auto 探到 N 卡用 GPU 否则 CPU；gpu 无卡时回落 CPU 并打日志 | 416, 469-493 |
| `asr_threads` | int，仅 `1..PHYS_CORES` 有效 | `4` | llama.cpp 线程数；越界忽略 | 405, 496-517 |
| `asr_input_device` | `default` 或「索引 + 竖线 + 名字」 | `default` | 录音麦克风；**每次录音前重读，不缓存**（热切换） | 526, 615-620 |
| `asr_backend` | `local` / `cloud`（拼错→local） | `local` | 本地 llama-server / 云端 OpenAI 协议；只有严格 `cloud` 才走云 | 626, 631-638 |
| `asr_base_url` | URL 字符串 | `https://api.xiaomimimo.com/v1` | 云端基址，结尾 `/` 去掉再拼端点 | 627, 641-644 |
| `asr_model` | 字符串 | 空 | 云端模型名；空→云端识别直接失败并打日志 | 656-658 |
| `asr_language` | 字符串 | `zh` | 云端 `language` 字段 | 628, 661-663 |
| `asr_api_key` | 明文字符串 | 空 | 只放 `Authorization: Bearer`；**绝不进日志** | 647-653 |

注：Python 只读上面这些。`hotkey` 用专门正则 `^\s*hotkey\s*=\s*(.+?)\s*$`，
因此 `hotkey_recorder_pid=...` **不会**被当作 hotkey 读走（第 1295、4165-4169）。

---

## 2. 热键语法

### 2.1 token → VK 全表（第 1219-1232 行）

修饰键（每组左右两侧合并为一组，按任意一侧都算）：
- `ctrl` → (0xA2 LCONTROL, 0xA3 RCONTROL)
- `alt`  → (0xA4 LMENU, 0xA5 RMENU)
- `shift`→ (0xA0 LSHIFT, 0xA1 RSHIFT)
- `win`  → (0x5B LWIN, 0x5C RWIN)

非修饰键可读名 `VK_NAMES`（名字大小写无关）：
```
backspace 0x08  tab 0x09  enter 0x0D  esc 0x1B  space 0x20
pageup 0x21  pagedown 0x22  end 0x23  home 0x24
left 0x25  up 0x26  right 0x27  down 0x28
printscreen 0x2C  insert 0x2D  delete 0x2E
"0".."9" -> 0x30..0x39
"a".."z" -> 0x41..0x5A
"f1".."f24" -> 0x70..0x87
semicolon 0xBA  equals 0xBB  comma 0xBC  minus 0xBD  period 0xBE
slash 0xBF  backquote 0xC0  lbracket 0xDB  backslash 0xDC
rbracket 0xDD  quote 0xDE
```
未列出的键用 **`vk:0xNN`**（1-2 位十六进制，正则 `^vk:0x([0-9a-f]{1,2})$`，第 1240）。
反向：`vk_to_token(vk)` = 表内名，否则 `"vk:0x%02X"`（第 1246-1247）。

### 2.2 解析规则 `parse_hotkey`（第 1250-1272）

1. 按 `+` 切分，逐段 strip + lower，丢弃空段；
2. 无 token → 错误「快捷键是空的」；
3. token 数 **> 4** → 错误「最多 4 个键」；
4. 重复 token → 错误「按键重复：x」；
5. token 既不是修饰键、`token_to_vk` 也返回 None → 错误「不认识这个按键：x」；
6. **必须**含 `ctrl/alt/win` 至少一个（只有 shift 会和正常打字冲突）→ 否则错误；
7. 恰好只有 `{win}` → 错误「单独按 Win 会弹出开始菜单」；
8. **规范化顺序**：修饰键按 `ctrl,alt,shift,win` 顺序在前，其余按 VK 升序在后。

`read_hotkey`（第 1290-1305）：文件缺失/字段缺失/解析失败 → 返回 `list(HOTKEY_DEFAULT)`；
解析失败时打 `hotkey config invalid (%s), use default`。

### 2.3 格式化 `format_hotkey`（第 1275-1287）

- 显式显示名：`ctrl→Ctrl, alt→Alt, shift→Shift, win→Win, space→Space, enter→Enter, esc→Esc, tab→Tab`；
- 单字符 token 或 `f\d{1,2}` → 大写（`a→A`, `f9→F9`）；
- 其余原样；连接符为 `" + "`（空格加号空格）。
- 默认 `("ctrl","win")` → **`Ctrl + Win`**。

---

## 3. ChordDetector 完整状态机（第 1374-1515）

构造：`ChordDetector(emit, arm=ARM_DELAY, keys=None)`；`ARM_DELAY = 0.15`（第 152）。
`emit(kind)` 收到三种：`"start" / "stop" / "abort"`；emit 抛异常只记日志不崩线程。

内部状态：`active`（已发 start 等 stop/abort）、`cancelled`（第三键作废，等全松开）、
`_down: VK→bool`、`_idx: VK→组号`、`groups: 每组 VK 元组`、单 `_timer`（arm 定时器）。

**`_all_down()`**：每个组都至少有一个 VK 处于按下（组内左右任一）且 groups 非空。

### 事件处理 `on_key(vk, down)`（第 1468-1503）

- **热键自身的键**（`vk in _idx`）：更新 `_down[vk]`，然后：
  - **active 中**：若 `not all_down`（松开任意一个）→ `active=False`，取消定时器，
    **emit "stop"**。
  - **未 active 且 all_down 且未 cancelled**：取消旧定时器，起 `threading.Timer(arm,
    _arm_fire)`（daemon）；arm 秒后若仍 all_down 且未 cancelled 且未 active →
    `active=True`，**emit "start"**。
  - **未 all_down 且定时器存在**（arm 内松开了）：取消定时器，**静默**（误触防护，不发任何事件）。
  - 结尾：若 `not any_down()` → `cancelled=False`（全松开 → 重新武装）。
- **第三个键**（`vk not in _idx`）：若 `down` 且 `_all_down()` 且未 cancelled →
  `cancelled=True`，取消定时器，打日志，若 active 则 `active=False` 并 **emit "abort"**；
  非按下/条件不满足则什么都不做。

### 硬语义（Rust 必须一致）

- **arm 延迟**：所有组同时按住连续 ≥ `arm`(0.15s) 才发 start。「同时」按轮询粒度
  `POLL_MS=20ms` 判定，实际误差 ≤ 一轮。
- **短于 arm 的点按**：什么都不发（arm 内任一组松开即静默取消）。
- **按住/松开**：start 后**任意一个**键松开 → 立刻 stop（不要求全部松开）。
- **容忍额外键**：**不容忍**。长按期间出现任何非热键键 → abort（系统组合键如 Ctrl+Win+D）。
  abort 后**必须全部键松开**（`any_down()==False`）才清 cancelled、才能再次 start。
- **连续触发**：hold→start，release→stop，可循环。stop 后若只松开一个、未全松开，再按回
  缺的那个**不会立即连发**——但要重新走满一个 `arm` 才会再发 start（实现上没有强制
  「必须先全部松开」才允许再 arm，而是靠 arm 延迟 + active 闸门避免抖动连发；
  `cancelled`(abort 后) 才严格要求全松开）。Rust 端如要严格按注释语义，可额外要求
  全松开再 arm；按代码实际行为则是「需重新满 arm」。
- **超时**：ChordDetector 自身**无超时**；录音 60s 上限由 `MAX_SECONDS=60`（第 151）与
  Overlay 层控制。
- **set_keys 换键**（第 1403-1434）：若正在 active，换键时**先 emit "stop"** 收尾；
  若新 keys 全非法（groups 为空）→ 退回 `HOTKEY_DEFAULT ("ctrl","win")` +
  groups `(CTRL_VKS, WIN_VKS)`；重建 `_down/_idx`。

### 轮询与第三键扫描（第 1519-1605）

- `POLL_MS = 20`（20ms 轮询 `GetAsyncKeyState`，**不装任何键盘钩子**）；
  `CFG_POLL_S = 0.4`（配置/录制暂停慢节拍）。
- 每 20ms：对 `detector.poll_keys()`（所有热键 VK）读物理状态，状态翻转才 `on_key`。
- 第三键扫描仅在 `detector.needs_scan()`（热键全 down）**且物理上确实全按着**时执行：
  遍历 `vk in 8..255`，跳过 `scan_skip()`，**第一个按下的**就 `on_key(vk, True)` 并 break
  （每轮最多报一个第三键）。
- `scan_skip()` = `SCAN_SKIP | set(自己所有热键 VK)`；`SCAN_SKIP = {0x10,0x11,0x12,0xE7}`
  （第 1529）：0x10/11/12=Shift/Ctrl/Alt 通用码；0xE7=VK_PACKET（Unicode 注入会短暂置按下，
  不排除会边说边自我 abort）。
- **录制暂停**：`hotkey_recording_active()` 为真时，把上一轮所有按下的 VK 逐个
  `on_key(vk, False)`（收尾 stop），期间不检测；状态切换打 `paused/resumed` 日志。
- `on_reload()` 返回 True（换键）时清空 `last` 缓存重新采样。

### 与 Overlay 的连接（第 3671-3694、4318-4319）

`on_chord(kind)` 只做 `self.q.put((kind,None))`，**主线程** `_on_chord` 消费：
- start：state∈{HIDDEN,DONE} → 立即 start_rec（DONE 时先隐藏，打 `toast dismissed by new recording`）；
  state==PROC（识别中）→ `pending_start=True` + `chord start queued (busy)`；state==REC → 忽略。
- stop：state==REC → stop_rec()。
- abort：state==REC → abort_rec("(third key)")。
- `det = ChordDetector(ov.on_chord, arm=ARM_DELAY, keys=read_hotkey())`，poll 线程
  `poll_main(det, stop_evt, make_hotkey_reloader(det))`。

---

## 4. 麦克风枚举与选择

### 4.1 可用设备枚举 `input_device_names()`（第 541-577）

两道过滤（缺一不可）：
1. `max_input_channels > 0`（排除扬声器等输出设备）；
2. **hostapi 名只能是 `"MME"` 或 `"Windows DirectSound"`**（按 hostapi **名字**匹配，
   不写死下标）。理由：同一麦克风在 WASAPI 16k 报 Invalid sample rate、WDM-KS 报
   Unanticipated host error，列出来点了也没声音。若一个 hostapi 都匹配不到 → 退化为
   不限制 hostapi（`usable = all`），**不清空列表**。
- 设备名统一压平空白：`" ".join(str(name).split())`（蓝牙驱动名可能带 \r\n）。
- 返回 `[(index, name), ...]`；异常 → 打 `query_devices failed: %r`，返回 `[]`。

### 4.2 配置值解析 `resolve_input_device(raw)`（第 580-612）

`asr_input_device=` 的值格式：`"<索引>|<名字>"`，或 `"default"`/空 = 系统默认。
匹配顺序（返回 `(device, 说明)`，device 为 None 表示 sounddevice 默认）：
1. `raw` 空或 `"default"` → `(None, "system default")`；
2. 解析 `索引|名字`；索引非 int → `(None, "bad value %r -> default")`；
3. 在 `input_device_names()` 中找 **(索引和名字都匹配)** → `(i, "%d %s")`（最常见）；
4. 索引漂了但**名字匹配** → **第一条同名** → `(i, "%d %s (by name)")`
   （同一麦在 MME/DirectSound 各有一条同名，取第一条；先做第 3 步可避免悄悄换 hostapi）；
5. 名字也不对但**索引存在** → `(i, "%d %s (by index)")`；
6. 都不行 → `(None, "device %r not found -> default")`。
`asr_input_device()` **每次录音前调一次、不缓存**（热切换，第 615-620）。

### 4.3 mic-devices.txt 写入 `write_mic_list()`（第 685-708）

- 格式：每行 `索引|名字`，**UTF-8，末尾带换行**；
- **第一行固定** `default|系统默认设备（跟随 Windows）`；
- 名字里的 `|` 替换成 `/`（否则解析错位）；名字已压平空白；
- 成功打 `mic list written: %d devices`（= 总行数-1），失败打 `mic list write failed: %r`；
- **禁止**在此调用 `sd._terminate()/_initialize()`：这是 0.4s 心跳里跑的，PortAudio 是进程级，
  会把正在录音的 InputStream 一起干掉（实测症状：`PortAudio not initialized` /
  `Error querying device -1`）。`query_devices()` 自己按需初始化。

### 4.4 刷新请求流程 MIC_LIST_REQUEST（第 1335-1368、4318-4326）

- 设置窗口「刷新设备」→ 创建空文件 `RIME_DIR/mic-devices.refresh`；
- 悬浮球 0.4s 心跳 `reload_if_changed()`：见请求文件存在 → **先删除它** →
  `write_mic_list()`（顺序必须：先删后写，避免反复触发）；
- 启动时：立即起线程 `write_mic_list()` 写一份，并**清掉残留的** `mic-devices.refresh`
  （第 4320-4326）；
- 同一心跳还负责：`voice-settings.txt` mtime 变化 → `read_hotkey()` 比较 → 变了就
  `detector.set_keys()` 并打 `hotkey reloaded -> %s`。

---

## 5. 标点转空格 `punct_to_space`（第 711-731）

- 对每个字符：若 `unicodedata.category(ch).startswith("P")`（Unicode 标点类）→ 换成空格；
  **例外**：`.` 或 `,` 且前后都是数字（`3.14` `1,000`）→ 保留不换。
- 之后 `re.sub(r" {2,}", " ", s)` 合并连续空格，最后 `strip()`。
- 空输入原样返回。**流式 partial 与最终结果必须走同一变换**，否则对账（退格重算）会错。

---

## 6. Rust 实现检查清单（硬契约速查）

1. 日志：`%H:%M:%S msg` 追加到 exe 同目录 `voice-overlay.log`，加锁、失败静默。
2. 配置：`key=value`，前缀匹配 + 第一个 `=` 右侧 strip；任何非法值退默认，不报错退出。
3. 热键默认 `ctrl+win`；至少含 ctrl/alt/win 之一；≤4 键；`win` 单独非法；token 表如 §2.1。
4. arm = 0.15s；轮询 20ms；配置/设备心跳 0.4s；录音上限 60s。
5. start=全按满 arm；stop=任松；abort=第三键（含系统组合）；abort 后须全松开才可再 start；
   第三键扫描跳过 {Shift,Ctrl,Alt 通用码 0x10/11/12, VK_PACKET 0xE7} + 自身热键键。
6. 麦克风只列 MME / Windows DirectSound 且输入通道>0；名字压平空白；存 `索引|名字`；
   解析顺序 索引+名字→名字→索引→默认。
7. mic-devices.txt 首行 `default|系统默认设备（跟随 Windows）`，之后每行 `索引|名字`，
   `|`→`/`，UTF-8 末尾换行；刷新请求 = 见 `mic-devices.refresh` 先删后写。
