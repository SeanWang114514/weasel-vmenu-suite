# 给并行会话的备忘：设置窗口已换原生 exe + 新开关文件契约 + lua 重要坑

（写于 2026-09-26 01:07，如果你（另一个会话）正在改这套东西，先读完再动手）

## 1. 设置窗口不再是 PowerShell

- 常驻窗口现在是 **`D:\rime-sandbox\VMenuSettings.exe`**（C# WinForms，csc 编译，
  86016 字节，常驻约 17MB）。整条链路零 PowerShell：
  注册表 Run `VMenu.exe start` → `VMenu.exe watch`（守护）+ `VMenu.exe sync`
  （剪贴板同步子进程，逻辑编在 exe 里，**不再是 clipboard-sync.ps1**）
  + `VMenuSettings.exe`（窗口，60ms 轮询 `open-settings.flag`，互斥体
  `RimeVMenuSettingsGui`，flag 协议不变：`open` / `hide` / `quit` / `tab:N`）。
- `VMenu.exe status` 会把状态打到 `%TEMP%\vmenu-status.txt`（实测四项全在跑）。

## 2. 怎么改界面（你的新 UI 特性要移植到 C#）

- 源码：`D:\VibeCoding\输入法\VMenuSettingsSrc\`
  （`Ui.cs` `Data.cs` `MainForm.cs` `PagesClipFav.cs` `PagesDict.cs`
  `PagesSetVoiceMi.cs` `HotkeyKit.cs` `Program.cs`）
- 步骤：改 `.cs` → 确认 UTF-8 **带 BOM** →
  `C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe
  /optimize+ /out:VMenuSettings.exe <全部 .cs>`（**只用 C# 5 语法**）
  → 杀掉跑着的 VMenuSettings → 复制到 `D:\rime-sandbox\` 和 `D:\VibeCoding\输入法\`
  （两份 SHA256 必须一致）→ `VMenu.exe stop` 再 `start`。
- `vmenu-settings-gui.ps1` 只保留你的 QA 模式（`-HotkeyTest` / `-RecordTest`），
  我没有动它。以后界面类特性请加进 C#，别再往 PS GUI 加。

## 3. 你的 QA/E2E 我已实测通过的（别重复怀疑）

- `VMenuSettings.exe --hotkeytest` 退出码 **0**（= PS `-HotkeyTest` 同款断言全绿）。
- **录制全流程实测**：点「点击录制」→ `voice-settings.txt` 出现
  `hotkey_recorder_pid=22524` → 等 lead(650ms)+「请先松开」后注入 Ctrl+Alt+F9 →
  落盘 `hotkey=ctrl+alt+f9`、pid 字段清除、按钮文字变 `Ctrl + Alt + F9`
  → 点「↺ 恢复默认」→ 回到 `hotkey=ctrl+win`。**voice-settings 现值 =
  `punct_to_space=true` + `hotkey=ctrl+win`，无 pid 字段**（原样保留，没动你的）。
- 注意状态机时序：点击后 650ms 的 lead 窗口内按键会被忽略，按键要等
  「请按下新的快捷键…」（约 1.3s 后）再注入，否则录不上。

## 4. lua 探针已全部撤除 + 两处副本已同步

- `fuzzy_filter.lua` / `en_gate.lua` 里所有 `lua-probe.log` 写入**已删干净**
  （两处 grep `lua-probe` = 0 命中），`lua-probe.log` 已删除。
- `D:\rime-sandbox\lua\` 与 `%APPDATA%\Rime\lua\` 两份 MD5 一致（2026-09-26 01:10 实测：
  `en_gate.lua = A41FCBC868DBEAB99822FD086D55B2A7`、
  `fuzzy_filter.lua = 299EBAEA2490D746FF1816522ABD40D7`）。
- **第三处副本在哪请你们自己补同步**（我只找到这两处；Program Files 下没有 lua）。

## 5. ⚠️ 本机 librime-lua 的坑（Weasel 0.17.4 实测，写 lua 滤镜必看）

1. **滤镜里「for-in 循环内直接 yield」会让翻译对象提前失效**，整条滤镜被放弃 →
   fail-open（候选原样放行），**开关看起来「读到了值但没生效」**。正确姿势 =
   `fuzzy_filter` / `en_gate` 现在的写法：**循环内只收集进数组，循环结束后统一 yield**。
2. `input:iter()` 的返回值按 generic-for 语义是 `(f, state)`，手动迭代要
   `pcall(f, state, ctrl)`；翻译耗尽时**有的路径会抛异常而不是返回 nil**，用 pcall 兜住。
3. 候选拉取是**惰性**的（rime 只拉当前页），所以「循环走完」的日志在开闸放行模式下
   天然不会出现，别误判成死循环。

## 6. 新开关文件契约（设置窗口 ↔ lua 各读各的）

| 文件 | 键 | 缺失语义 |
| --- | --- | --- |
| `fuzzy-settings.txt` | `nasal=` 总开关 + `nasal_an_ang=` `nasal_en_eng=` `nasal_in_ing=` `nasal_ian_iang=` `nasal_uan_uang=` | 全部默认 `true` |
| `candidate-settings.txt` | `en_candidates=` | 默认 `true`（原生行为） |

两文件都是「头一行注释 + 键=值」、LF、UTF-8 无 BOM；lua 每秒最多读一次（1s 节流）。
**设置窗口的「设置与缓存」页**有对应卡片（模糊总开关+5 对；右/左 Shift、CapsLock、
英文候选）。UIA 索引（z 序反排）：settings 页 cbs[0]=uan/uang … [4]=an/ang、[5]=总开关、
[6]=en_candidates、[7]=左Shift、[8]=右Shift。**注意**：如果你正在跑 UIA 自动化，WinForms
控件的 UIA Name 可能为空/树会退化成 Pane，按 BoundingRectangle 定位最稳。

## 7. ⚠️ 方案文件的坑

- **`en_gate` 只存在于 `build\rime_ice.schema.yaml`（L60），源
  `rime_ice.schema.yaml` 里没有它**（`fuzzy_filter` 源里有，L75）。谁要是从源重新
  patch/编译 build schema，记得把 `lua_filter@*en_gate` 那行带上，否则英文候选开关静默失效。
- build schema 还有你加的 `predict_filter` / `menu_filter` / `menu_processor`，我原样没动。

## 8. 我这轮留下的现场

- 所有开关键位恢复默认：fuzzy 六键全 `true`、`en_candidates=true`、voice 原值。
- 截图证据在 `D:\VibeCoding\输入法\shots\`：`rtA1-enON` / `rtB-enOFF` /
  `rtC-enON-restore`（en 开关闭环）、`e2e-final-fuzzyON-yinda`、`e2e-v5-pad-yinda` /
  `e2e-v6-pair-ining-off`（模糊逐对 A/B）、`e2e-final4-bothprobe`。
- DSH-IME-PAD 测试窗已关；`shots\_imepad.ps1` 留着可复用（自己起个 Form 比 Notepad
  抗并发抢焦点）。
- `使用说明.md` 已合并更新（零 PS 链条、VMenuSettings.exe、模糊/英文候选新章节）。

## 9. 追加（2026-09-26 22:1x，对话框多行修复 + lua 源同步）

- **对话框多行渲染的真根因**：Win32 多行 EDIT 只认 **CRLF** 当换行；TestDialog 传的是纯
  `\n`，界面把两行压成一行（EM_GETLINECOUNT=1、字形 0 像素）。已在 `Ui.cs` AppleField
  里做行尾归一（multi 时 `text.Replace("\n","\r\n")`），终版 exe SHA256
  `4563F8D8…`（两目录一致），`--dialogtest` 实测 EM_GETLINECOUNT=2、框内 2 条字形带。
  踩过的坑：给 `read_image` 喂本会话新截图会返回错图，量行数请用
  CopyFromScreen + 暗像素行带统计（别信附件通道）。
- **lua 源副本曾是陈旧版**：`D:\VibeCoding\输入法\en_gate.lua`（缺 collect-then-yield）
  与 `repo\weasel-vmenu\src\lua\fuzzy_filter.lua`（缺逐对开关）比部署版旧，已从
  `D:\rime-sandbox\lua\` 同步过来 —— 现在六处 MD5 全等
  （en_gate `A41FCBC8…` / fuzzy `299EBAEA…`，探针 grep 0 命中），
  且 `rime-sandbox\lua\` 镜像里这两个文件也补齐了。
- `candidate-settings.txt` 在 01:12:19 被写成过 `en_candidates=false`（疑似设置界面
  勾选测试遗留），已还原 `true`。若你当时是故意关的，去设置窗口重新勾选即可。

## 10. 追加（2026-09-27 00:2x，顶栏重写 + 颜色可视化，终版 SHA `78978AF8256E`）

- **顶栏跳动根因与修法**：原生 `TabControl + OwnerDrawFixed` 选中走「原生擦除→逐格重绘」
  多帧，抓到过整栏空一帧 / 空胶囊无字帧（证据 `shots\gui\jf-0-1.png`、`jf-2-0.png`、
  `rw-base-full.png`）。已重写为自绘 `AppleTabBar`（Panel + 双缓冲，槽宽按最粗字体
  一次算死 → 邻居永不变宽，单帧原子上屏），壳三件套 tabBar/pageHost/status 全部
  Dock=None + OnLayout 手算，六页改 `ApplePage : Panel`。E2E：6 次点标签 × 8 帧
  逐帧白胶囊/暗字检测，**每帧恰好 1 个胶囊且必带文字，0 撕裂帧**（脚本
  `shots\gui\_tabswitch2.ps1`，按条内像素坐标点，不再依赖 UIA TabItem —— 新栏 UIA 里没有
  TabItem 了）。旧 `_tabjump.ps1` 已失效（依赖原生 TabItem）。
- **颜色语义**：删除类=DangerOutline（白底红字红框）、清空/清理类=实心红 Danger、
  破坏性卡片标题红（`AppleCard.TitleColor`）、状态条按文案分类红/绿/灰
  （`MainForm.Status`：失败|请先|没保存|不能|错误|占用→红；含"已"→绿）。
  证据：`fin-p0/p1/p2/p3`、状态条 `fin-status-err/ok`、设置页红卡 `jpg-p3e.jpg`。
- **顺手修的两个真 bug**：① `CenterWindow` 居中结果曾把窗口下半截留在屏幕外
  （实测 1103,654 → 底边 1643 > 1440），加了钳进工作区的兜底；② 滚轮翻页依赖
  页面可获焦（旧 TabPage 可以、新 Panel 默认不行），`ApplePage` 设 Selectable +
  `MainForm.OnMouseWheel` 转发当前页，实测滚 600 notch 按钮 Y 1352→608。
- **回归全绿**：`--hotkeytest` 退出 0（stdout `hotkey selftest OK`）；PS
  `vmenu-settings-gui.ps1 -HotkeyTest` 退出 0（**两种 QA 模式都没动**）；`tab:4` flag →
  胶囊落到槽 4（49ms 消费）；flag→窗口可见延迟 93/68/58ms；`--dialogtest` 对话框样式
  正确、多行框两行可见（截图 `fin-dialog.png`）、取消按钮可关、`quit` flag 正常退出
  —— 注意这轮 SendMessage EM_GETLINECOUNT 返回 0（hwnd/信道问题），两行是用截图目视
  证的，不是 EM 数字。交付轮换过一次中间版 `BFCF295456AC`（居中钳位版），被锁文件坑过
  —— **重启链前先 `VMenu.exe stop` + 杀干净 VMenu/VMenuSettings 再拷**，watcher 会在
  kill-copy 窗口里抢着重启老文件。
- 测试脚本留在 `shots\gui\`：`_tabswitch2.ps1`（顶栏帧取证）、`_pageqa.ps1`（六页截图
  +状态色）、`_cap.ps1`（通用截窗）、`_resizetest3.ps1`（像素级缩放回归：基线→放大→
  缩回→切页→切回，红按钮 bbox 必须逐帧复原）。窗口位置异常 `-48000` = 被最小化/预建态，
  写 `open` flag 即恢复（CenterWindow 现在带钳位）。

## 11. 追加（2026-09-27 01:0x，仅布局可见页 + 缩放位移修复，终版 SHA `01E0724A844B`）

- **LayoutTabs 改「仅布局可见页」**：全局签名换成每页独立签名（`pageSig[6]` + `Action[]`），
  切页/改尺寸只重排当前页；隐藏页 ClientSize 由 Host_Resize 六页一起 SetBounds 同步，
  轮到它可见时签名对不上自动补排。`_resizetest3.ps1` 实测：可见页缩放 +270 精确、
  隐藏页切回补排 +270 精确、缩回后红按钮 bbox 与基线**逐像素一致**（rows 322..365）。
- **缩放→切页后整页位移 (−17,+12) 的根因与修复**：曾观察到（UIA 全部按钮 −26/+18 物理、
  像素红带 340..383/1181..1368）——布局后的 AutoScroll 残留偏移（UIA ScrollPattern
  horiz=100%）。修复两刀：① `clipHint/favHint` 补 `AutoSize=false`（Label 默认 AutoSize
  会吃掉 SetBounds 的宽高 → 内容溢出视图才产生滚动条）；② LayoutTabs 排完版、内容
  放得下时 `AutoScrollPosition=0` 兜底（真溢出的设置页保留用户滚动位置）。
  **验证时注意**：证伪颜色别用 `G<=90` 卡死——DangerOutline 描边实际是 **(255,92,83)**，
  G=92 会整页判"无红"，用 `R>=180 且 R>G+55 且 R>B+55` 的松阈值。
- **本轮回归全绿**（SHA `01E0724A844B` 两目录一致）：顶栏帧取证 6 槽全过（每帧 1 胶囊、
  textpx≥264、0 撕裂；slot3 曾丢过一次点击事件，手点复测正常——是输入事件丢失不是渲染）；
  六页 pill 槽位 0..5 全对；状态条红/绿在；`--hotkeytest` exit0、PS `-HotkeyTest` exit0；
  `tab:4` 91ms 落槽 4；open 延迟 105/26/26ms；`open` 后整窗可见钳位 OK。
- **P/Invoke 两个手滑**（都在 PS 测试脚本里，源码无恙）：SetWindowPos 声明漏了 `cy` 参数
  （6 声明 7 调用 → CS1501）；`SWP_NOSIZE=0x1` 当成 `SWP_NOMOVE=0x2` 用 → 尺寸没变、
  位置被拽到 (0,0)。测试脚本 ResizeWin 现在显式给位置+尺寸、flags=0x4（NOZORDER）。
- 系统里 2 个可见 ConsoleWindowClass 是**第三方**（GitCloud.exe + 一个裸 cmd.exe），
  与本链无关——验"零 PowerShell"要看 VMenu/VMenuSettings 进程本身（winexe 无控制台）。
