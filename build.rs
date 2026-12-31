//! Links the application icon and version information.
use std::{env, fs, path::PathBuf};
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    link_resources(&PathBuf::from(env::var_os("OUT_DIR").unwrap()));
}
fn link_resources(out: &std::path::Path) {
    println!("cargo:rerun-if-changed=Szklo.rc");
    println!("cargo:rerun-if-changed=Szklo.ico");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let object = out.join("resources.o");
        let status = std::process::Command::new("x86_64-w64-mingw32-windres")
            .args(["-O", "coff", "Szklo.rc", "-o"])
            .arg(&object)
            .status()
            .expect("Install the MinGW-w64 binutils");
        assert!(status.success(), "Failed to compile Szklo.rc");
        println!("cargo:rustc-link-arg-bin=Szklo={}", object.display());
        return;
    }
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            fs::read_dir(sdk)
                .ok()?
                .flatten()
                .map(|e| e.path().join("x64/rc.exe"))
                .filter(|p| p.is_file())
                .max()
        })
        .unwrap_or_else(|| "rc.exe".into());
    let res = out.join("Szklo.res");
    let status = std::process::Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("Szklo.rc")
        .status()
        .expect("Install the Windows SDK or set RC to rc.exe");
    assert!(status.success(), "Failed to compile Szklo.rc");
    println!("cargo:rustc-link-arg-bin=Szklo={}", res.display());
}
