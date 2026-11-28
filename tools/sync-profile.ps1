# sync-profile.ps1 -- 把实际在用的 %APPDATA%\Rime 回灌到仓库 rime-sandbox/
# 用法: powershell -ExecutionPolicy Bypass -File tools\sync-profile.ps1 [-Check]
#   -Check   只比对不写入（CI 用），有差异则返回 1
param([switch]$Check)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "rime-sandbox"
$src  = if ($env:RIME_PROFILE) { $env:RIME_PROFILE } else { Join-Path $env:APPDATA "Rime" }

if (-not (Test-Path $src)) { throw "找不到配置源: $src" }

$xd = @("build", "backup-*", "*.userdb", "__pycache__", "llama.cpp")
$xf = @("clipboard-cache.txt", "installation.yaml", "user.yaml", "*.pyc", "*.log")
$rargs = @($src, $dest, "/E", "/NFL", "/NDL", "/NJH", "/NJS", "/NP", "/XD") + $xd + @("/XF") + $xf
if ($Check) { $rargs += "/L" } else { $rargs += @("/IS", "/IT") }

& robocopy @rargs | Out-Null
$code = $LASTEXITCODE
# robocopy: 0=无差异 1=有文件被复制 2=有额外文件 3=1+2 8+=失败
if ($code -ge 8) { throw "robocopy 失败，返回码 $code" }
if ($Check -and $code -ne 0) {
  Write-Host "配置已漂移（robocopy 码 $code）：请运行不带 -Check 的版本同步" -ForegroundColor Yellow
  exit 1
}
Write-Host ("已同步: {0} -> {1} (robocopy 码 {2})" -f $src, $dest, $code)
