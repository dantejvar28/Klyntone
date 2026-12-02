//! Locates libsfizz through the system and wires the dynamic link.
//!
//! Resolution order:
//!   1. `SFIZZ_PREFIX` environment variable (`$SFIZZ_PREFIX/lib`, `$SFIZZ_PREFIX/include`)
//!   2. `pkg-config sfizz` — the normal path, e.g. the distro `sfizz-lib` package
//!
//! The version is read from `pkg-config --modversion` and recorded in the crate
//! (`sfizz_sys::VERSION`), because the sfizz C API exposes no version symbol.
//! No library is downloaded or vendored anymore.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=SFIZZ_PREFIX");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");

    let mut lib_dir: Option<PathBuf> = None;
    let mut include_dir: Option<PathBuf> = None;
    let mut version: Option<String> = None;
    let mut source = "unknown";

    if let Ok(prefix) = env::var("SFIZZ_PREFIX") {
        let p = PathBuf::from(prefix);
        for d in ["lib", "lib64"] {
            if p.join(d).join("libsfizz.so").exists() {
                lib_dir = Some(p.join(d));
                include_dir = Some(p.join("include"));
                source = "SFIZZ_PREFIX";
                break;
            }
        }
        if lib_dir.is_none() {
            println!("cargo:warning=SFIZZ_PREFIX set but no libsfizz.so found under {p:?}");
        }
    }

    if lib_dir.is_none() {
        if let Some((l, i, v)) = pkg_config_probe() {
            lib_dir = Some(l);
            include_dir = Some(i);
            version = Some(v);
            source = "pkg-config (system sfizz-lib)";
        }
    }

    let lib_dir = lib_dir.unwrap_or_else(|| {
        panic!(
            "libsfizz not found. Install the `sfizz-lib` package for your distro \
             (provides sfizz.pc) or set SFIZZ_PREFIX to a local prefix."
        )
    });

    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=dylib=sfizz");

    println!("cargo:rustc-env=SFIZZ_LIB_DIR={}", lib_dir.display());
    if let Some(inc) = include_dir {
        println!("cargo:rustc-env=SFIZZ_INCLUDE_DIR={}", inc.display());
    }
    println!("cargo:rustc-env=SFIZZ_LINK_SOURCE={source}");
    println!(
        "cargo:rustc-env=SFIZZ_VERSION={}",
        version.unwrap_or_else(|| version_from_pc(&lib_dir).unwrap_or_else(|| "unknown".into()))
    );
}

fn pkg_config_probe() -> Option<(PathBuf, PathBuf, String)> {
    let var = |k: &str| -> Option<String> {
        let out = Command::new("pkg-config")
            .args([k, "sfizz"])
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let lib = PathBuf::from(var("--variable=libdir")?);
    let inc = PathBuf::from(var("--variable=includedir")?);
    let version = var("--modversion")?;
    lib.join("libsfizz.so")
        .exists()
        .then_some((lib, inc, version))
}

fn version_from_pc(lib_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(lib_dir.join("pkgconfig/sfizz.pc")).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("Version:").map(|v| v.trim().to_string()))
}
