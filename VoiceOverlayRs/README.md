# VoiceOverlayRs —— 语音输入悬浮球（Rust 重构版）

原实现是 `rime-sandbox/voice-overlay.py`（PyInstaller 打包成 `VoiceOverlay.exe`，约 40 MB）。
本目录是它的 Rust 等价重写：单文件 `voice-overlay.exe`（约 0.6 MB），零 Python 运行时依赖，行为与 Python 版逐条对齐。

## 与 Python 版的契约等价

- **CLI**：`--selftest` / `--probe-focus` / `--copy-text <文本>` / `--toast <文本>` / `--simulate` / `--debug-opaque` / `--canvas` / `--rime <目录>`
- **日志**：`<exe 目录>\voice-overlay.log`，格式 `HH:MM:SS msg`，同时写 stdout；启动成功写 `overlay started\n`（设置窗口的 `--restart-overlay` 依赖这一行）
- **单实例**：互斥体 `RimeVoiceOverlaySingleton`（`--selftest/--probe-focus/--copy-text/--toast/--simulate/--debug-opaque` 豁免）
- **热键**：默认 `Ctrl + Win`，20 ms 轮询、无键盘钩子；第三键中止、松开即停、配置热更新
- **音频**：WASAPI 共享模式采集，重采样到 16 kHz / 单声道 / i16，0.25 s 一块；短于 0.25 s 丢弃
- **识别**：本地 llama.cpp `llama-server`（Qwen3-ASR）+ 云端 OpenAI 兼容 / MiMo SSE 流式；流式上屏 + 松手后对账（keep/trim/rewrite/keep_all）
- **上屏**：`SendInput` 一次投递 UTF-16；退格有 PostMessage 快通道与 `keybd_event` 慢通道；焦点不是输入框时整轮只复制到剪贴板并提示「已复制」
- **界面**：分层窗口（`UpdateLayeredWindow`）白色胶囊 + 蓝色徽章 + 6 条声波 + 呼吸环，四态 HIDDEN / 录音 / 识别 / 完成

规格文档见 `docs/`：

- `docs/api-contract.md`：模块签名唯一真源
- `docs/spec-settings-hotkey.md`：日志/配置/热键状态机/麦克风枚举
- `docs/spec-asr.md`：音频格式、本地 llama-server 启动与请求、云端与 MiMo SSE
- `docs/spec-ui.md`：窗口几何与配色、动画公式、注入与对账算法、CLI 验收

## 构建（无 MSVC 环境：gnu 目标 + rust-lld 自包含链接）

```powershell
pwsh -File .\build.ps1
```

等价命令：

```powershell
$env:PATH = "C:\Users\<你>\.cargo\bin;D:\tools\llvm-dlltool;$env:PATH"
$env:RUSTFLAGS = "-C linker=rust-lld -C link-self-contained=yes"
cargo +1.99.1-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu --offline
```

产物：`target\x86_64-pc-windows-gnu\release\voice-overlay.exe`

## 验收

```powershell
pwsh -File .\verify.ps1     # --selftest / --copy-text / --probe-focus / --toast / --simulate 全套冒烟
```

单项手工验收：

| 命令 | 期望 |
| --- | --- |
| `VoiceOverlay.exe --selftest` | `inject selftest OK (134 checks)`，退出码 0 |
| `VoiceOverlay.exe --probe-focus` | 打印前台/焦点类名与 UIA 判定 |
| `VoiceOverlay.exe --copy-text 测试` | `result -> OK (clipboard ok)` |
| `VoiceOverlay.exe --toast 测试提示` | 桌面底部弹出胶囊，约 1.6 s 后消失 |
| `VoiceOverlay.exe --simulate` | 自动录音 5 s → 识别 → 提示，9.5 s 后退出 |

## 部署

把 `voice-overlay.exe` 放到 Rime 用户目录旁的部署目录（默认 `D:\rime-sandbox`），替换旧的 PyInstaller 版即可；
设置窗口的「重启悬浮球」走 `VMenuSettings.exe --restart-overlay --rime <目录>`，通过日志里的 `overlay started` 判断成功。

## 已知差异 / 限制（相对 Python 版）

- **超时错误文案近似**：WinHTTP 的 `0x80072EE2` 统一映射成 `timeout after Ns`，HTTP 错误写成 `HTTP Error <status>`；Python 版是 `URLError('timed out')` 等原文。行为等价（都是失败即降级/报错），只是日志字样不同。
- **WinHTTP 阶段超时可能晚到约 2 倍**（内部重试），所以 `send()` 另加整体 deadline 兜底；SSE 长流故意不设整体 deadline（否则会掐断合法长流）。
- **WinKeyGate 未实现**：Rust 版只做 20 ms `GetAsyncKeyState` 轮询、不装键盘钩子（日志 `keyboard poller started (20ms, no hook)`）。若某台机器上微信输入法 3.0 用 `WH_KEYBOARD_LL` 吞掉 Ctrl+Win，需要把热键改成不含 Win 的组合（如 `Ctrl+Alt+Space`）。
- **本地 ASR 模型发现顺序**：`RIME_VOICE_DIR` → exe 所在目录 → `D:\VibeCoding\输入法`；部署时把两个 `.gguf` 与 exe 放同一目录即可自动命中。
- `--canvas` / `--debug-opaque` 参数保留兼容，但实际都走分层窗口渲染（Rust 版没有 Tk 画布那条老路径）。
