//! Windows counterpart of `windows_bridge`.
//!
//! On Windows the VST2/VST3 plugins load natively through the scanner, so
//! there is no yabridge bridge, Wine prefix, winetricks or Windows installer
//! to manage.  This module mirrors the public API consumed by `app.rs` so the
//! shared UI keeps compiling; every operation is either a no-op or returns a
//! clear error instead of silently doing the wrong thing.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub const INSTALLER_CANCELLED: &str = "Instalación cancelada por el usuario";
pub const WINETRICKS_FONTS_VERB: &str = "corefonts";
pub const WINETRICKS_EXTRA_FONTS_VERB: &str = "tahoma";
pub const YABRIDGE_LAST_RELEASE_WITHOUT_WINE10_FIX: [u64; 3] = [5, 1, 1];
pub const WINE_FIRST_RELEASE_WITH_WINE10_EMBEDDING: [u64; 2] = [9, 22];

/// Wine is not used on Windows; return a stable path so callers that only
/// display or pass it around keep working.  Nothing is created.
pub fn default_wine_prefix() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".wine-vst")
}

/// An application installed inside a Wine prefix (always empty on Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub name: String,
    pub path: PathBuf,
}

/// Result of launching a Windows app with Wine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppLaunchOutcome {
    pub app: PathBuf,
    pub still_running: bool,
    pub exit_code: Option<i32>,
}

impl AppLaunchOutcome {
    pub fn summary(&self) -> String {
        format!(
            "«{}» no se puede lanzar con Wine en este target.",
            self.app.display()
        )
    }
}

/// Bridge state exposed to the shared UI.
#[derive(Debug, Clone, Default)]
pub struct BridgeStatus {
    pub yabridgectl: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub version: Option<String>,
    pub wine: Option<String>,
    pub yabridge_home: Option<PathBuf>,
    pub wine_prefix: PathBuf,
    pub plugin_dirs: Vec<PathBuf>,
    pub vst2_dir: Option<PathBuf>,
    pub vst3_dir: Option<PathBuf>,
}

/// State reported on Windows: plugins load natively, so yabridge/Wine do not
/// apply and no bridge is installed.
pub fn status() -> BridgeStatus {
    BridgeStatus {
        yabridgectl: None,
        runtime: None,
        version: Some("yabridge no aplica: los plugins de Windows se cargan nativos".to_string()),
        wine: None,
        yabridge_home: None,
        wine_prefix: default_wine_prefix(),
        plugin_dirs: Vec::new(),
        vst2_dir: None,
        vst3_dir: None,
    }
}

pub fn detect(wine_prefix: &Path) -> BridgeStatus {
    BridgeStatus {
        wine_prefix: wine_prefix.to_path_buf(),
        ..status()
    }
}

/// Detection of the known-broken yabridge/Wine pair (never applies here).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeInputWarning {
    pub signature: String,
    pub message: String,
}

pub fn bridge_input_warning(_status: &BridgeStatus) -> Option<BridgeInputWarning> {
    None
}

/// Native plugin folders are resolved by `klyntone-plugin` on Windows (P2), so
/// the Wine bridge has no folders to suggest.
pub fn common_windows_plugin_dirs() -> Vec<PathBuf> {
    Vec::new()
}

pub fn list_installed_apps(_wine_prefix: &Path) -> Vec<InstalledApp> {
    Vec::new()
}

pub fn run_windows_app(app: &Path, _wine_prefix: &Path) -> Result<AppLaunchOutcome, String> {
    Err(format!(
        "Wine no aplica en este target: «{}» no se puede lanzar con Wine. Instalá la aplicación de Windows de forma nativa.",
        app.display()
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallerKind {
    Exe,
    Msi,
    Bat,
}

impl InstallerKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Exe => "instalador .exe",
            Self::Msi => "paquete .msi",
            Self::Bat => "script .bat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallerStage {
    Starting,
    Running,
    Syncing,
}

impl InstallerStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "Iniciando…",
            Self::Running => "Ejecutando instalador…",
            Self::Syncing => "Sincronizando…",
        }
    }
}

/// Messages sent by the installer worker to the UI thread.
pub enum InstallerMessage {
    Stage(InstallerStage),
    Finished(Result<InstallerOutcome, String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeSync {
    NotInstalled,
    Synced(String),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerOutcome {
    pub installer: PathBuf,
    pub kind: InstallerKind,
    pub exit_code: i32,
    pub output: String,
    pub auto_added_dirs: Vec<PathBuf>,
    pub bridge_sync: BridgeSync,
}

impl InstallerOutcome {
    pub fn summary(&self) -> String {
        format!(
            "{} no se ejecutó con Wine: los instaladores de Windows no aplican en este target.",
            self.installer.display()
        )
    }
}

pub fn content_manager_hint(_installer: &Path) -> Option<&'static str> {
    None
}

pub fn missing_content_warning(_plugin_names: &[String], _wine_prefix: &Path) -> Option<String> {
    None
}

pub fn run_installer_with_cancel(
    installer: &Path,
    _wine_prefix: &Path,
    _cancel: &AtomicBool,
    _on_stage: &mut dyn FnMut(InstallerStage),
) -> Result<InstallerOutcome, String> {
    Err(format!(
        "Wine no aplica en este target: no se puede ejecutar «{}» con Wine. Instalá el plugin de Windows de forma nativa.",
        installer.display()
    ))
}

pub fn add_plugin_dir(_wine_prefix: &Path, directory: &Path) -> Result<String, String> {
    Err(format!(
        "yabridge no aplica en este target: no hace falta agregar «{}» al puente. Los plugins de Windows se escanean nativos.",
        directory.display()
    ))
}

pub fn sync(_wine_prefix: &Path) -> Result<String, String> {
    Err(
        "yabridge no aplica en este target: los plugins de Windows se cargan nativos y no hay puentes que sincronizar."
            .to_string(),
    )
}

pub fn install_bridge() -> Result<String, String> {
    Err(
        "yabridge y Wine no aplican en este target: los plugins de Windows se cargan nativos."
            .to_string(),
    )
}

pub fn instalar_fuentes_windows(_wine_prefix: &Path) -> Result<String, String> {
    Err(
        "winetricks no aplica en este target: las fuentes de Windows se instalan con el sistema operativo."
            .to_string(),
    )
}

pub fn contar_fuentes_windows(_wine_prefix: &Path) -> usize {
    0
}

pub fn ensure_wine_prefix(_wine_prefix: &Path) {}

pub fn ensure_bridge_path() {}
