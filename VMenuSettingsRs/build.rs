use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-env-changed=LLVM_RC");

    let compiler = env::var_os("LLVM_RC").unwrap_or_else(|| {
        env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .map(|dir| dir.join("LLVM/bin/llvm-rc.exe"))
            .filter(|path| path.is_file())
            .unwrap_or_else(|| PathBuf::from("llvm-rc"))
            .into_os_string()
    });
    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.res");
    let status = Command::new(compiler)
        .args(["/no-preprocess", "/FO"])
        .arg(&resource)
        .arg("app.rc")
        .status()
        .expect("Run llvm-rc (install LLVM or set LLVM_RC)");
    assert!(status.success(), "llvm-rc failed: {status}");
    println!("cargo:rustc-link-arg={}", resource.display());
}
