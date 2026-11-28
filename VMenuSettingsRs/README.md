# VMenu 设置面板

Windows x64。安装 Rust 的 `x86_64-pc-windows-gnu` 工具链和 LLVM（含 `llvm-rc`、`llvm-dlltool`）。如有需要，用 `LLVM_RC` 指定资源编译器。

```powershell
$env:RUSTFLAGS = "-C linker=rust-lld -C link-self-contained=yes"
cargo build --locked --release --target x86_64-pc-windows-gnu
```

运行 `VMenuSettings.exe --show` 打开面板。数字常用语请按 `v` → `f` → 完整数字编码 → 回车。
