//! Adds an RPATH only when libsfizz is not in a default loader directory.
//!
//! `cargo:rustc-link-arg` does not propagate out of the `sfizz-sys` library
//! crate, so the consumer binary must add its own RPATH for a custom prefix.
//! With the system `sfizz-lib` package in `/usr/lib` nothing is emitted.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=SFIZZ_PREFIX");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");

    let lib_dir = env::var("SFIZZ_PREFIX")
        .ok()
        .and_then(|p| {
            let p = PathBuf::from(p);
            ["lib", "lib64"]
                .iter()
                .map(|d| p.join(d))
                .find(|d| d.join("libsfizz.so").exists())
        })
        .or_else(|| {
            let out = Command::new("pkg-config")
                .args(["--variable=libdir", "sfizz"])
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            p.join("libsfizz.so").exists().then_some(p)
        });

    let Some(lib_dir) = lib_dir else {
        println!("cargo:warning=libsfizz not located; relying on the system loader paths");
        return;
    };

    if is_default_loader_dir(&lib_dir) {
        return;
    }

    // Old-style RPATH is inherited by libsfizz's own shared dependencies.
    println!("cargo:rustc-link-arg=-Wl,--disable-new-dtags");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
}

fn is_default_loader_dir(dir: &PathBuf) -> bool {
    let s = dir.to_string_lossy();
    matches!(
        s.as_ref(),
        "/usr/lib" | "/usr/lib64" | "/lib" | "/lib64" | "/usr/local/lib" | "/usr/lib/x86_64-linux-gnu"
    )
}
