//! Windows VST bridging through yabridge.
//!
//! The app does not bundle Wine or yabridge binaries.  This module detects the
//! tools installed by the distro, runs `yabridgectl` for the user and reports
//! clear errors when a dependency is missing.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct BridgeStatus {
    pub yabridgectl: Option<PathBuf>,
    pub version: Option<String>,
    pub wine: Option<String>,
    pub wine_prefix: PathBuf,
    pub plugin_dirs: Vec<PathBuf>,
    pub vst2_dir: Option<PathBuf>,
    pub vst3_dir: Option<PathBuf>,
}

pub fn default_wine_prefix() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".wine-vst")
}

pub fn detect(wine_prefix: &Path) -> BridgeStatus {
    let yabridgectl = find_in_path("yabridgectl");
    let version = yabridgectl
        .as_ref()
        .and_then(|path| command_output(path, &["--version"]))
        .map(|text| text.trim().to_string());
    let wine = find_in_path("wine")
        .and_then(|path| command_output(&path, &["--version"]))
        .map(|text| text.trim().to_string());
    let plugin_dirs = yabridgectl
        .as_ref()
        .and_then(|path| command_output(path, &["list"]))
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    BridgeStatus {
        yabridgectl,
        version,
        wine,
        wine_prefix: wine_prefix.to_path_buf(),
        plugin_dirs,
        vst2_dir: Some(home.join(".vst/yabridge")),
        vst3_dir: Some(home.join(".vst3/yabridge")),
    }
}

pub fn common_windows_plugin_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for prefix in [".wine-vst", ".wine"] {
        let base = home.join(prefix).join("drive_c/Program Files");
        dirs.push(base.join("Common Files/VST3"));
        dirs.push(base.join("VSTPlugins"));
        dirs.push(base.join("Steinberg/VSTPlugins"));
    }
    dirs.push(PathBuf::from("/mnt/secundario/VST/List of vst for llms"));
    dirs.into_iter().filter(|path| path.is_dir()).collect()
}

pub fn add_plugin_dir(wine_prefix: &Path, directory: &Path) -> Result<String, String> {
    if !directory.is_dir() {
        return Err(format!("La carpeta no existe: {}", directory.display()));
    }
    if !directory
        .read_dir()
        .map_err(|error| format!("No se pudo leer {}: {error}", directory.display()))?
        .filter_map(Result::ok)
        .any(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_dir())
                || entry
                    .path()
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        matches!(extension.to_ascii_lowercase().as_str(), "dll" | "vst3")
                    })
        })
    {
        return Err("La carpeta no contiene DLL/VST3 de Windows".to_string());
    }
    let yabridgectl =
        find_in_path("yabridgectl").ok_or_else(|| "yabridgectl no está instalado".to_string())?;
    let output = run_command(
        &yabridgectl,
        &["add", &directory.to_string_lossy()],
        wine_prefix,
    )?;
    Ok(output)
}

pub fn sync(wine_prefix: &Path) -> Result<String, String> {
    let yabridgectl =
        find_in_path("yabridgectl").ok_or_else(|| "yabridgectl no está instalado".to_string())?;
    run_command(&yabridgectl, &["sync"], wine_prefix)
}

pub fn install_bridge() -> Result<String, String> {
    if find_in_path("yabridgectl").is_some() && find_in_path("wine").is_some() {
        return Ok("yabridge y Wine ya están instalados".to_string());
    }
    let Some(pkexec) = find_in_path("pkexec") else {
        return Err(
            "No se encontró pkexec. Instalá yabridge y wine con el gestor de paquetes de tu distribución."
                .to_string(),
        );
    };
    let Some(pacman) = find_in_path("pacman") else {
        return Err(
            "Este instalador automático es para Arch/Manjaro/CachyOS. En otras distribuciones instalá yabridge y wine manualmente."
                .to_string(),
        );
    };
    let output = Command::new(pkexec)
        .arg(pacman)
        .args(["-S", "--needed", "yabridge", "wine"])
        .output()
        .map_err(|error| format!("No se pudo ejecutar pkexec: {error}"))?;
    let text = command_text(&output);
    if output.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

pub fn ensure_wine_prefix(wine_prefix: &Path) {
    if std::env::var_os("WINEPREFIX").is_some() {
        return;
    }
    // Called before the audio and scanner threads start.
    unsafe {
        std::env::set_var("WINEPREFIX", wine_prefix);
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

fn command_output(program: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

fn run_command(program: &Path, args: &[&str], wine_prefix: &Path) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .env("WINEPREFIX", wine_prefix)
        .output()
        .map_err(|error| format!("No se pudo ejecutar {}: {error}", program.display()))?;
    let text = command_text(&output);
    if output.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

fn command_text(output: &std::process::Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_prefix_is_under_home() {
        let prefix = default_wine_prefix();
        assert!(prefix.ends_with(".wine-vst"));
    }

    #[test]
    fn common_dirs_are_existing_directories() {
        assert!(
            common_windows_plugin_dirs()
                .iter()
                .all(|path| path.is_dir())
        );
    }
}
