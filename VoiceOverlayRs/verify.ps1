# CLI 冒烟验收：把 exe 复制到临时目录逐个跑 CLI 开关，检查退出码与日志
$ErrorActionPreference = 'Continue'
$root = $PSScriptRoot
$exe = Join-Path $root 'target\x86_64-pc-windows-gnu\release\voice-overlay.exe'
if (-not (Test-Path $exe)) { throw "missing $exe (先跑 build.ps1)" }
$dir = Join-Path $env:TEMP ('vo-verify-' + (Get-Date -Format 'HHmmss'))
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Copy-Item $exe (Join-Path $dir 'VoiceOverlay.exe')
$run = Join-Path $dir 'VoiceOverlay.exe'
$log = Join-Path $dir 'voice-overlay.log'
$cases = @(
  @{ name = 'selftest';    args = @('--selftest');                  wait = 0 },
  @{ name = 'copy-text';   args = @('--copy-text', '验收文本123');   wait = 0 },
  @{ name = 'probe-focus'; args = @('--probe-focus');               wait = 0 },
  @{ name = 'toast';       args = @('--toast', '测试提示');         wait = 0 },
  @{ name = 'simulate';    args = @('--simulate');                  wait = 0 }
)
foreach ($c in $cases) {
  if (Test-Path $log) { Remove-Item $log -Force }
  $p = Start-Process -FilePath $run -ArgumentList $c.args -PassThru
  if (-not $p.WaitForExit(30000)) { "CASE $($c.name): TIMEOUT"; $p.Kill(); continue }
  "CASE $($c.name): exit=$($p.ExitCode)"
  if (Test-Path $log) { Get-Content $log -Encoding UTF8 | ForEach-Object { "  | $_" } }
  ""
}
"temp dir: $dir"
