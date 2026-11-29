# 自启-注册.ps1 —— 把「设置守护 + 语音悬浮球」注册进开机自启（可重复执行）
#
# 为什么要它：Windows 重启后，HKCU\...\Run 里的自启项如果没写成功 / 被清理，
# 表现就是「悬浮球不见了、v→1 打开设置没反应」。双击 修复开机自启.bat 即可修好。
#
# 写两条（目录取本脚本所在目录，不依赖当前工作目录）：
#   RimeVMenuWatcher = "<RimeDir>\VMenu.exe" start            ← 守护 + 剪贴板同步 + 设置窗口
#   RimeVoiceOverlay = "<RimeDir>\VMenuSettings.exe" --restart-overlay --rime "<RimeDir>"
#                                                              ← 语音悬浮球（先清旧实例，重复安全）
# 本文件必须是 UTF-8 带 BOM（PowerShell 5.1 需要）。

$ErrorActionPreference = 'Continue'
$RimeDir = $PSScriptRoot
if (-not $RimeDir) { $RimeDir = Split-Path -Parent $MyInvocation.MyCommand.Path }
Write-Host ("Rime dir: " + $RimeDir)

$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (-not (Test-Path $run)) { New-Item -Path $run -Force | Out-Null }

$vm = Join-Path $RimeDir 'VMenu.exe'
if (Test-Path $vm) {
    $v = '"' + $vm + '" start'
    Set-ItemProperty -Path $run -Name 'RimeVMenuWatcher' -Value $v -Type String
    Write-Host ("OK   RimeVMenuWatcher = " + $v)
} else {
    Write-Host ("MISS VMenu.exe not found in " + $RimeDir)
}

$st = Join-Path $RimeDir 'VMenuSettings.exe'
if (Test-Path $st) {
    $v = '"' + $st + '" --restart-overlay --rime "' + $RimeDir + '"'
    Set-ItemProperty -Path $run -Name 'RimeVoiceOverlay' -Value $v -Type String
    Write-Host ("OK   RimeVoiceOverlay = " + $v)
} else {
    Write-Host ("MISS VMenuSettings.exe not found in " + $RimeDir)
}

# 立刻生效，不用等下次开机
if (Test-Path $vm) { Start-Process -FilePath $vm -ArgumentList 'start' -WorkingDirectory $RimeDir | Out-Null }
if (Test-Path $st) { Start-Process -FilePath $st -ArgumentList '--restart-overlay', '--rime', $RimeDir -WorkingDirectory $RimeDir | Out-Null }

Start-Sleep -Seconds 2
Write-Host ''
Write-Host '---- verify (HKCU Run) ----'
(Get-ItemProperty $run).PSObject.Properties |
    Where-Object { $_.Name -match '^Rime' } |
    ForEach-Object { Write-Host ("  " + $_.Name + " = " + $_.Value) }
Write-Host ''
Write-Host 'Done. Settings: press v -> 1 (or start VMenu.exe). Voice: hold Ctrl+Win.'
