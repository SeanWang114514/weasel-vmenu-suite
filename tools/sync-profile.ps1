# sync-profile.ps1 -- mirror the live Rime user dir into repo rime-sandbox/ (config files only).
# Files that exist only in the repo (VMenu.exe, voice-overlay.py, installers) are left alone.
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\sync-profile.ps1          # copy
#   powershell -ExecutionPolicy Bypass -File tools\sync-profile.ps1 -Check   # diff only, exit 1 on drift
param([switch]$DiffOnly)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "rime-sandbox"
$src  = if ($env:RIME_PROFILE) { $env:RIME_PROFILE } else { Join-Path $env:APPDATA "Rime" }

if (-not (Test-Path $src)) { throw "profile source not found: $src" }

# only these are real user config; everything else in rime-sandbox is repo tooling
$xd = @("build", "backup-*", "*.userdb", "__pycache__", "llama.cpp")
$xf = @("clipboard-cache.txt", "installation.yaml", "user.yaml", "*.pyc", "*.log",
        "*.exe", "*.dll", "*.bat", "*.ps1", "*.cs", "*.md", "*.json")

$rargs = @($src, $dest, "/E", "/NFL", "/NDL", "/NJH", "/NJS", "/NP", "/XD") + $xd + @("/XF") + $xf
if ($DiffOnly) { $rargs += "/L" } else { $rargs += @("/IS", "/IT") }

$out = & robocopy @rargs
$code = $LASTEXITCODE
if ($code -ge 8) { throw "robocopy failed with code $code" }

# robocopy 2 = "extra files in destination" -> expected here (repo tooling), not drift
if ($DiffOnly) {
  $copied = @($out | Where-Object { $_ -match "\s(Newer|Older|Changed)\s" }).Count
  if ($copied -gt 0) {
    Write-Host "DRIFT detected: $copied config file(s) differ - run without -Check to sync" -ForegroundColor Yellow
    exit 1
  }
  Write-Host "no drift"
  exit 0
}
Write-Host ("synced: {0} -> {1}" -f $src, $dest)
