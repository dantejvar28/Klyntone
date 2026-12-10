//! Locates libsfizz and wires linking or runtime DLL metadata for the target platform.
//!
//! Linux / other Unix (unchanged):
//!   1. `SFIZZ_PREFIX` environment variable (`$SFIZZ_PREFIX/lib`, `$SFIZZ_PREFIX/lib64`)
//!   2. `pkg-config sfizz` — the normal path, e.g. the distro `sfizz-lib` package
//!
//! Windows (`target_os = "windows"`):
//!   Requires `SFIZZ_PREFIX` and locates `sfizz.dll` under
//!   `<SFIZZ_PREFIX>/{bin,bin/Release,lib,lib/Release,.}`. No static import
//!   library is linked: `sfizz-sys` loads `sfizz.dll` dynamically at runtime via
//!   `kernel32` so `.vst3` bundles do not fail `LoadLibraryW` in VST3 hosts.
//!
//! The version is read from `SFIZZ_VERSION` (if set and non-empty), `<prefix>/VERSION`
//! (on Windows), or `pkg-config --modversion` / `sfizz.pc`, and recorded in the crate
//! (`sfizz_sys::VERSION`), because the sfizz C API exposes no version symbol.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=SFIZZ_PREFIX");
    println!("cargo:rerun-if-env-changed=SFIZZ_VERSION");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        configure_windows();
        return;
    }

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
    let resolved_version = non_empty_env("SFIZZ_VERSION")
        .or(version)
        .or_else(|| version_from_pc(&lib_dir))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=SFIZZ_VERSION={resolved_version}");
}

fn configure_windows() {
    let prefix = non_empty_env("SFIZZ_PREFIX")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            panic!(
                "SFIZZ_PREFIX is required when building sfizz-sys for Windows. \
                 Prepare or build sfizz first using packaging/windows/prepare-sfizz.ps1 \
                 (see packaging/windows/README.md > Orchestra)."
            )
        });

    let search_subdirs = ["bin", "bin/Release", "lib", "lib/Release", "."];
    let found = search_subdirs.iter().find_map(|subdir| {
        let dir = if *subdir == "." {
            prefix.clone()
        } else {
            prefix.join(subdir)
        };
        let dll = dir.join("sfizz.dll");
        dll.is_file().then_some((dir, dll))
    });

    let (lib_dir, dll_path) = found.unwrap_or_else(|| {
        panic!(
            "sfizz.dll not found under SFIZZ_PREFIX ({}). Searched bin, bin/Release, \
             lib, lib/Release, and the prefix root. Run packaging/windows/prepare-sfizz.ps1 \
             and see packaging/windows/README.md > Orchestra.",
            prefix.display()
        )
    });

    println!("cargo:rerun-if-changed={}", dll_path.display());

    // Intentionally do NOT emit `cargo:rustc-link-lib=dylib=sfizz` or `static=sfizz`:
    // sfizz.dll is loaded dynamically at runtime via kernel32 so the VST3 DLL has no
    // static sfizz.dll import table entry that could fail host LoadLibraryW.
    println!("cargo:rustc-env=SFIZZ_LIB_DIR={}", lib_dir.display());
    println!("cargo:rustc-env=SFIZZ_DLL_PATH={}", dll_path.display());
    println!("cargo:rustc-env=SFIZZ_LINK_SOURCE=SFIZZ_PREFIX (runtime-dll)");

    let include_dir = prefix.join("include");
    if include_dir.is_dir() {
        println!(
            "cargo:rustc-env=SFIZZ_INCLUDE_DIR={}",
            include_dir.display()
        );
    }

    let version = non_empty_env("SFIZZ_VERSION")
        .or_else(|| version_from_file(&prefix.join("VERSION")))
        .or_else(|| version_from_pc(&lib_dir))
        .or_else(|| version_from_pc(&prefix.join("lib")))
        .or_else(|| version_from_pc(&prefix.join("lib64")))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=SFIZZ_VERSION={version}");
}

fn non_empty_env(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn version_from_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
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
