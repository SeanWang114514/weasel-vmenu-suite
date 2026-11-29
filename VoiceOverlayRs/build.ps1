# 构建 voice-overlay（Rust 重构版；无 MSVC，走 gnu 目标 + rust-lld 自包含链接）
$ErrorActionPreference = 'Stop'
$env:PATH = "C:\Users\SeanWang\.cargo\bin;D:\tools\llvm-dlltool;$env:PATH"
$env:RUSTFLAGS = "-C linker=rust-lld -C link-self-contained=yes"
Set-Location $PSScriptRoot
cargo +1.99.1-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu --offline
if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
$exe = Join-Path $PSScriptRoot 'target\x86_64-pc-windows-gnu\release\voice-overlay.exe'
if (-not (Test-Path $exe)) { throw "missing $exe" }
$fi = Get-Item $exe
$h = (Get-FileHash $exe -Algorithm SHA256).Hash
"built: $($fi.FullName)"
"size : $($fi.Length) B"
"sha  : $h"
