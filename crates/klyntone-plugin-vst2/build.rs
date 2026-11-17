//! Builds the small C mock plugins used by the integration tests.
//!
//! `cc` is used only to locate the platform C compiler and its target flags;
//! the final step has to be a manual compiler-driver invocation because the cc
//! crate intentionally builds static archives.

use std::env;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=tests/mock_vst2.c");
    println!("cargo:rerun-if-env-changed=CC");

    let target_family = env::var("CARGO_CFG_TARGET_FAMILY").unwrap_or_default();
    if target_family != "unix" {
        println!(
            "cargo:warning=klyntone-plugin-vst2 mock VST2 tests require a Unix target; skipping"
        );
        return;
    }

    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is always set by Cargo"),
    );
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is always set by Cargo"));
    let source = manifest_dir.join("tests/mock_vst2.c");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let (extension, link_flag) = if target_os == "macos" {
        ("dylib", "-dynamiclib")
    } else {
        ("so", "-shared")
    };

    let compiler = cc::Build::new().file(&source).get_compiler();

    let variants = [
        ("KLYNTONE_MOCK_VST2_EFFECT", "effect", None),
        (
            "KLYNTONE_MOCK_VST2_INSTRUMENT",
            "instrument",
            Some("MOCK_INSTRUMENT"),
        ),
        (
            "KLYNTONE_MOCK_VST2_MAIN_ONLY",
            "main_only",
            Some("MOCK_ONLY_MAIN"),
        ),
        (
            "KLYNTONE_MOCK_VST2_NO_REPLACING",
            "no_replacing",
            Some("MOCK_NO_REPLACING"),
        ),
        (
            "KLYNTONE_MOCK_VST2_NO_ENTRY",
            "no_entry",
            Some("MOCK_NO_ENTRY"),
        ),
    ];

    for (env_name, variant, define) in variants {
        let output = out_dir.join(format!("libklyntone_mock_vst2_{variant}.{extension}"));
        compile_shared(&compiler, &source, &output, link_flag, define);
        println!("cargo:rustc-env={env_name}={}", output.display());
    }
}

fn compile_shared(
    compiler: &cc::Tool,
    source: &Path,
    output: &Path,
    link_flag: &str,
    define: Option<&str>,
) {
    let mut command = compiler.to_command();
    command
        .arg(link_flag)
        .arg("-fPIC")
        .arg("-O2")
        .arg("-Wall")
        .arg("-Wextra")
        .arg("-o")
        .arg(output)
        .arg(source);

    if let Some(define) = define {
        command.arg(format!("-D{define}"));
    }

    let status = command
        .status()
        .unwrap_or_else(|error| panic!("failed to run C compiler for mock VST2 plugin: {error}"));
    assert!(
        status.success(),
        "C compiler failed while building mock VST2 plugin {}",
        output.display()
    );
}
