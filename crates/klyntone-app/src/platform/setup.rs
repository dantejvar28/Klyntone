//! Dependency detection and installation facade, per OS.
//!
//! The setup wizard and the plugin catalog share these helpers instead of
//! calling a package manager directly.
//!
//! - Linux keeps the original behavior: missing dependencies are installed with
//!   `pkexec pacman` and `winetricks`.
//! - Windows never runs a package manager from Klyntone.  Its plugins load
//!   natively and the bundled tools ship with the app, so every install entry
//!   point returns a clear message pointing at the official download page.

// The `cfg` split leaves the other target's helpers unreferenced.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use klyntone_i18n::{TextKey, tr, tr_fmt};

/// winetricks verb that installs Arial, Times New Roman, Courier New, etc.
pub const WINETRICKS_FONTS_VERB: &str = "corefonts";

/// Cap for the installer output kept for the UI.
#[cfg(target_os = "linux")]
const MAX_OUTPUT_CHARS: usize = 2_048;

/// Shown when an installation action has no native Windows equivalent.
#[cfg(target_os = "windows")]
pub const WINDOWS_INSTALL_HINT: &str = "Windows no usa un gestor de paquetes. \
     Descarga el plugin desde la página oficial del fabricante e instálalo de forma nativa.";

/// Localized hint when an installation action has no native Windows equivalent.
#[cfg(target_os = "windows")]
pub fn windows_install_hint() -> &'static str {
    tr(TextKey::ModSetupWindowsInstallHint)
}

#[cfg(target_os = "linux")]
const LIBRARY_DIRS: [&str; 5] = [
    "/usr/lib",
    "/usr/lib64",
    "/usr/local/lib",
    "/usr/lib/x86_64-linux-gnu",
    "/lib",
];

/// How a dependency is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepKind {
    Pacman(&'static str),
    Winetricks(&'static str),
    /// Dependencies handled inside the app itself.  Reserved for future checks.
    #[allow(dead_code)]
    Internal,
}

/// Static description of one dependency shown in the setup wizard.
pub struct DepSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub kind: DepKind,
}

impl DepSpec {
    /// Localized display name for this dependency in the active language.
    pub fn localized_name(&self) -> &'static str {
        dep_localized_name(self.id, self.name)
    }

    /// Localized description for this dependency in the active language.
    pub fn localized_description(&self) -> &'static str {
        dep_localized_description(self.id, self.description)
    }
}

/// Resolves the localized display name for dependency `id`, falling back to `fallback`.
pub fn dep_localized_name(id: &str, fallback: &'static str) -> &'static str {
    match id {
        "corefonts" => tr(TextKey::ModSetupDepCorefontsName),
        _ => fallback,
    }
}

/// Resolves the localized description for dependency `id`, falling back to `fallback`.
pub fn dep_localized_description(id: &str, fallback: &'static str) -> &'static str {
    match id {
        "wine" => tr(TextKey::ModSetupDepWineDesc),
        "winetricks" => tr(TextKey::ModSetupDepWinetricksDesc),
        "yabridge" => tr(TextKey::ModSetupDepYabridgeDesc),
        "yabridgectl" => tr(TextKey::ModSetupDepYabridgectlDesc),
        "ffmpeg" => tr(TextKey::ModSetupDepFfmpegDesc),
        "rubberband" => tr(TextKey::ModSetupDepRubberbandDesc),
        "lilv" => tr(TextKey::ModSetupDepLilvDesc),
        "corefonts" => tr(TextKey::ModSetupDepCorefontsDesc),
        _ => fallback,
    }
}

#[cfg(target_os = "linux")]
const LINUX_SPECS: &[DepSpec] = &[
    DepSpec {
        id: "wine",
        name: "Wine",
        description: "Ejecuta los plugins VST de Windows; yabridge los conecta con Klyntone.",
        kind: DepKind::Pacman("wine"),
    },
    DepSpec {
        id: "winetricks",
        name: "winetricks",
        description: "Instala componentes de Windows, como las fuentes, dentro del prefijo Wine.",
        kind: DepKind::Pacman("winetricks"),
    },
    DepSpec {
        id: "yabridge",
        name: "yabridge",
        description: "Puente para cargar plugins VST de Windows en Linux.",
        kind: DepKind::Pacman("yabridge"),
    },
    // `yabridgectl` is a separate package in current Arch (an optional
    // dependency of `yabridge`) and is only the management CLI, not the
    // bridge itself.  Checking it as a proxy for yabridge reports a false
    // "Falta" when the bridge libraries are installed.
    DepSpec {
        id: "yabridgectl",
        name: "yabridgectl",
        description: "Utilidad para configurar y sincronizar los puentes de yabridge.",
        kind: DepKind::Pacman("yabridgectl"),
    },
    DepSpec {
        id: "ffmpeg",
        name: "FFmpeg",
        description: "Importa y exporta audio y video en la mayoría de los formatos.",
        kind: DepKind::Pacman("ffmpeg"),
    },
    DepSpec {
        id: "rubberband",
        name: "Rubber Band",
        description: "Time-stretch: cambia el tiempo sin alterar el tono.",
        kind: DepKind::Pacman("rubberband"),
    },
    DepSpec {
        id: "lilv",
        name: "lilv (LV2)",
        description: "Carga plugins en formato LV2.",
        kind: DepKind::Pacman("lilv"),
    },
    DepSpec {
        id: "corefonts",
        name: "Fuentes de Windows",
        description: "Texto correcto en apps y plugins de Windows (winetricks corefonts).",
        kind: DepKind::Winetricks(WINETRICKS_FONTS_VERB),
    },
];

/// Dependencies checked on this target.
///
/// Windows needs none of the Linux/Wine packages: plugins load natively and
/// FFmpeg/Rubber Band are bundled with the app, so the wizard has nothing to
/// report as missing.
#[cfg(target_os = "linux")]
pub fn specs() -> &'static [DepSpec] {
    LINUX_SPECS
}

#[cfg(target_os = "windows")]
pub fn specs() -> &'static [DepSpec] {
    &[]
}

/// True when this target installs dependencies through a system package
/// manager.  Windows relies on the official installers instead.
#[cfg(target_os = "linux")]
pub const PACKAGE_MANAGER_SUPPORTED: bool = true;

#[cfg(target_os = "windows")]
pub const PACKAGE_MANAGER_SUPPORTED: bool = false;

/// Finds a command in `PATH` or, for library tokens (`lib*.so`), a runtime
/// file in the usual Linux library directories.
pub fn find_token(name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH")
        && let Some(found) = std::env::split_paths(&path)
            .map(|directory| directory.join(name))
            .find(|candidate| candidate.is_file())
    {
        return Some(found);
    }
    #[cfg(target_os = "linux")]
    if name.starts_with("lib") || name.contains(".so") {
        return find_library(name);
    }
    None
}

#[cfg(target_os = "linux")]
fn find_library(name: &str) -> Option<PathBuf> {
    for directory in LIBRARY_DIRS {
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let file_name = entry.file_name();
            let Some(file_name) = file_name.to_str() else {
                continue;
            };
            if file_name == name
                || file_name
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with('.'))
            {
                return Some(entry.path());
            }
        }
    }
    None
}

/// True when `pacman` is available, meaning automated installation is
/// possible.  Always false on Windows.
#[cfg(target_os = "linux")]
pub fn pacman_available() -> bool {
    find_token("pacman").is_some()
}

#[cfg(target_os = "windows")]
pub fn pacman_available() -> bool {
    false
}

/// True when the package is installed according to the system package manager.
#[cfg(target_os = "linux")]
pub fn package_installed(package: &str) -> bool {
    std::process::Command::new("pacman")
        .args(["-Qq", package])
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(target_os = "windows")]
pub fn package_installed(_package: &str) -> bool {
    false
}

/// The same command for a terminal, used when `pkexec` is not available or
/// when a step fails.
pub fn manual_package_command(packages: &[&str]) -> String {
    format!("sudo pacman -S --needed --noconfirm {}", packages.join(" "))
}

/// The same command for a terminal, used when `winetricks` cannot run.
pub fn manual_winetricks_command(verb: &str, wine_prefix: &Path) -> String {
    format!("WINEPREFIX={} winetricks -q {verb}", wine_prefix.display())
}

/// Installs packages through `pkexec pacman` on Linux.
#[cfg(target_os = "linux")]
pub fn install_packages(packages: &[&str]) -> Result<String, String> {
    let mut command = std::process::Command::new("pkexec");
    command
        .args(["pacman", "-S", "--needed", "--noconfirm"])
        .args(packages);
    run_captured(command, manual_package_command(packages))
}

/// Nothing is installed on Windows; point the user at the vendor page.
#[cfg(target_os = "windows")]
pub fn install_packages(_packages: &[&str]) -> Result<String, String> {
    Err(windows_install_hint().to_string())
}

/// Runs `winetricks` inside the Wine prefix on Linux.
#[cfg(target_os = "linux")]
pub fn run_winetricks(verb: &str, wine_prefix: &Path) -> Result<String, String> {
    let mut command = std::process::Command::new("winetricks");
    command.args(["-q", verb]).env("WINEPREFIX", wine_prefix);
    run_captured(command, manual_winetricks_command(verb, wine_prefix))
}

/// winetricks and Wine do not exist on Windows.
#[cfg(target_os = "windows")]
pub fn run_winetricks(_verb: &str, _wine_prefix: &Path) -> Result<String, String> {
    Err(tr(TextKey::ModSetupWinetricksNotApplicable).to_string())
}

/// Downloads and extracts an orchestra library by running its installer script.
///
/// Linux runs the bundled shell script.  Windows never executes it: the user
/// gets the official download page and the destination folder instead.
#[cfg(target_os = "linux")]
pub fn install_orchestra(
    script: &str,
    id: &str,
    target: &Path,
    _url: Option<&str>,
) -> Result<String, String> {
    let path = std::env::temp_dir().join(format!("klyntone-install-orchestra-{id}.sh"));
    std::fs::write(&path, script).map_err(|error| {
        tr_fmt(
            TextKey::ModCatalogErrPrepareInstaller,
            &[("error", &error.to_string())],
        )
    })?;
    let output = std::process::Command::new("sh")
        .arg(&path)
        .arg(id)
        .output()
        .map_err(|error| {
            tr_fmt(
                TextKey::ModCatalogErrRunInstaller,
                &[("error", &error.to_string())],
            )
        })?;
    let _ = std::fs::remove_file(&path);
    if output.status.success() {
        Ok(tr_fmt(
            TextKey::ModCatalogOrchestraInstalled,
            &[("path", &target.display().to_string())],
        ))
    } else {
        Err(tr_fmt(
            TextKey::ModCatalogDownloadFailed,
            &[("error", String::from_utf8_lossy(&output.stderr).trim())],
        ))
    }
}

#[cfg(target_os = "windows")]
pub fn install_orchestra(
    _script: &str,
    _id: &str,
    target: &Path,
    url: Option<&str>,
) -> Result<String, String> {
    let url = url.unwrap_or_else(|| tr(TextKey::ModCatalogVendorOfficialPage));
    let path = target.display().to_string();
    Err(tr_fmt(
        TextKey::ModCatalogWinOrchestraManual,
        &[("url", url), ("path", &path)],
    ))
}

#[cfg(target_os = "linux")]
fn run_captured(mut command: std::process::Command, manual: String) -> Result<String, String> {
    match command.output() {
        Ok(output) if output.status.success() => Ok(success_text(&output)),
        Ok(output) => {
            let code = output.status.code().unwrap_or(-1).to_string();
            let text = captured_text(&output);
            Err(tr_fmt(
                TextKey::ModSetupCmdFailed,
                &[("code", &code), ("manual", &manual), ("output", &text)],
            ))
        }
        Err(error) => Err(tr_fmt(
            TextKey::ModSetupCmdExecError,
            &[("error", &error.to_string()), ("manual", &manual)],
        )),
    }
}

#[cfg(target_os = "linux")]
fn success_text(output: &std::process::Output) -> String {
    let text = captured_text(output);
    if text.is_empty() {
        tr(TextKey::ModSetupDone).to_string()
    } else {
        tr_fmt(TextKey::ModSetupDoneWithOutput, &[("output", &text)])
    }
}

#[cfg(target_os = "linux")]
fn captured_text(output: &std::process::Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let text = text.trim();
    let skip = text.chars().count().saturating_sub(MAX_OUTPUT_CHARS);
    text.chars().skip(skip).collect()
}
