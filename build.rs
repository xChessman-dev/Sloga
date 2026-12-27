use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/Sloga.ico");
    println!("cargo:rerun-if-changed=assets/sloga.rc");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.o");
        if let Ok(status) = Command::new(env::var_os("WINDRES").unwrap_or("windres".into()))
            .args(["-i", "assets/sloga.rc", "-O", "coff", "-o"])
            .arg(&out)
            .status()
        {
            assert!(status.success());
            println!("cargo:rustc-link-arg={}", out.display());
        }
    }
}
