//! Windows VST bridging through yabridge.
//!
//! The app does not bundle Wine or yabridge binaries.  This module detects the
//! tools installed by the distro, runs `yabridgectl` for the user and reports
//! clear errors when a dependency is missing.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use klyntone_i18n::{TextKey, tr, tr_fmt};

/// Message returned when the user cancels a running installer.
pub const INSTALLER_CANCELLED: &str = "Instalación cancelada por el usuario";

/// Localized message returned when the user cancels a running installer.
pub fn installer_cancelled() -> &'static str {
    tr(TextKey::ModBridgeInstallerCancelled)
}

/// Cap for the installer output kept in memory for the UI log.
const MAX_CAPTURED_OUTPUT: usize = 64 * 1024;

/// winetricks verb that installs Arial, Times New Roman, Courier New, etc.
pub const WINETRICKS_FONTS_VERB: &str = "corefonts";

/// Optional verb for Tahoma, which several plugin UIs use.  Failures here are
/// not fatal because [`WINETRICKS_FONTS_VERB`] already covers the common
/// missing letters.
pub const WINETRICKS_EXTRA_FONTS_VERB: &str = "tahoma";

/// Generous timeout: `corefonts` downloads several megabytes on first run.
const FONTS_INSTALL_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Tahoma downloads a single small cabinet file.
const FONTS_EXTRA_TIMEOUT: Duration = Duration::from_secs(3 * 60);

/// How long [`run_windows_app`] waits before assuming a GUI app started fine.
/// Content managers (Spitfire Audio, Native Access) stay open until the user
/// closes them, so waiting for the process to exit is not an option.
const APP_STARTUP_GRACE: Duration = Duration::from_secs(4);

/// Folders under `drive_c` that hold user-facing applications.
const PROGRAM_FILES_DIRS: [&str; 2] = ["Program Files", "Program Files (x86)"];

/// Wine's own stub programs are not user-installed apps; listing them would
/// bury Spitfire Audio or Native Access between `iexplore.exe` and friends.
const WINE_BUILTIN_DIRS: [&str; 8] = [
    "Common Files",
    "Internet Explorer",
    "Windows Defender",
    "Windows Mail",
    "Windows Media Player",
    "Windows NT",
    "Windows Photo Viewer",
    "Windows Portable Devices",
];

/// Helper binaries shipped next to the real application.  Matching is done on
/// the lowercased file stem so `unins000.exe` and `uninstall.exe` both match.
const HELPER_EXE_NEEDLES: [&str; 7] = [
    "unins",
    "uninstall",
    "crashpad",
    "setup",
    "temp",
    "vcredist",
    "dxsetup",
];

/// An application installed inside a Wine prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub name: String,
    pub path: PathBuf,
}

/// Result of launching a Windows app with Wine.  `still_running` is true when
/// the app was alive after [`APP_STARTUP_GRACE`], which is the normal case for
/// GUI content managers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppLaunchOutcome {
    pub app: PathBuf,
    pub still_running: bool,
    pub exit_code: Option<i32>,
}

impl AppLaunchOutcome {
    pub fn summary(&self) -> String {
        let name = display_name(&self.app);
        if self.still_running {
            tr_fmt(TextKey::ModBridgeAppOpened, &[("name", &name)])
        } else {
            let code = self.exit_code.unwrap_or(-1).to_string();
            tr_fmt(
                TextKey::ModBridgeAppExitedImmediately,
                &[("name", &name), ("code", &code)],
            )
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BridgeStatus {
    /// Management CLI (`yabridgectl`), a separate package on current Arch.
    pub yabridgectl: Option<PathBuf>,
    /// Bridge host installed by the `yabridge` package, even without the CLI.
    pub runtime: Option<PathBuf>,
    pub version: Option<String>,
    pub wine: Option<String>,
    /// Directory configured with `yabridgectl set --path`, when set.
    pub yabridge_home: Option<PathBuf>,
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
    let runtime = find_in_path("yabridge-host.exe.so");
    let version = yabridgectl
        .as_ref()
        .and_then(|path| command_output(path, &["--version"]))
        .map(|text| {
            // `yabridgectl --version` prints `yabridgectl 5.1.1`; the UI already
            // says "yabridge", so keep only the number when possible.
            numeric_version(&text)
                .map_or_else(|| text.trim().to_string(), |version| dotted(&version))
        });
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
        runtime,
        version,
        wine,
        yabridge_home: active_bridge_home(),
        wine_prefix: wine_prefix.to_path_buf(),
        plugin_dirs,
        vst2_dir: Some(home.join(".vst/yabridge")),
        vst3_dir: Some(home.join(".vst3/yabridge")),
    }
}

/// `yabridgectl`'s config file, which records the `yabridge_home` selected with
/// `yabridgectl set --path`.
fn yabridgectl_config_path() -> Option<PathBuf> {
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(config).join("yabridgectl/config.toml"));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/yabridgectl/config.toml"))
}

/// Reads the `yabridge_home` key from `yabridgectl`'s config without pulling in
/// a TOML parser: the file is a flat list of `key = 'value'` pairs.
fn configured_yabridge_home() -> Option<PathBuf> {
    parse_yabridge_home(&std::fs::read_to_string(yabridgectl_config_path()?).ok()?)
}

fn parse_yabridge_home(text: &str) -> Option<PathBuf> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("yabridge_home"))
        .and_then(|rest| rest.trim_start().strip_prefix('='))
        .map(|value| value.trim().trim_matches(['\'', '"']))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Library directories that distro packages install into.
fn is_system_library_dir(path: &Path) -> bool {
    ["/usr/lib", "/usr/lib64", "/lib", "/lib64"]
        .iter()
        .any(|directory| path.starts_with(directory))
}

/// Whether the bridge in use is a system-wide (distro or equivalent) install.
///
/// A build compiled from upstream's master is normally installed under
/// `~/.local/share/yabridge` and selected with `yabridgectl set --path`; those
/// already contain the fix, so they should not warn even though the version
/// string is still `5.1.1`.
fn bridge_is_system_wide(status: &BridgeStatus) -> bool {
    match &status.yabridge_home {
        Some(home) => is_system_library_dir(home),
        None => distro_bridge_library_present(),
    }
}

/// Fallback for when `yabridgectl set --path` was never used: `yabridgectl`
/// auto-detects the distro libraries before `~/.local/share/yabridge`.
fn distro_bridge_library_present() -> bool {
    [
        "/usr/lib/libyabridge-vst3.so",
        "/usr/lib64/libyabridge-vst3.so",
        "/usr/lib/x86_64-linux-gnu/libyabridge-vst3.so",
        "/lib/libyabridge-vst3.so",
    ]
    .iter()
    .any(|path| Path::new(path).exists())
}

/// Last upstream `yabridge` release (November 2024).
///
/// Every release up to this version still uses the original X11 embedding,
/// which drops all mouse events on **Wine 9.22 and newer**: the plugin editor
/// paints and follows host-side parameter changes, but buttons, knobs and
/// checkboxes never react.  The fix lives in upstream's `new-wine10-embedding`
/// branch (merged into master in April 2026) and has not been released yet.
pub const YABRIDGE_LAST_RELEASE_WITHOUT_WINE10_FIX: [u64; 3] = [5, 1, 1];

/// First Wine release with the X11 embedding change that broke those builds.
pub const WINE_FIRST_RELEASE_WITH_WINE10_EMBEDDING: [u64; 2] = [9, 22];

/// Detection of the known-broken yabridge/Wine pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeInputWarning {
    /// Identifies the exact pair (`"5.1.1/11.23"`) so dismissing the warning
    /// only hides it for that pair; updating either one shows it again.
    pub signature: String,
    pub message: String,
}

/// Extracts the first dotted version number from a command output such as
/// `"wine-11.23"`, `"wine-9.21 (Staging)"` or `"yabridgectl 5.1.1"`.
fn numeric_version(text: &str) -> Option<Vec<u64>> {
    text.split(|character: char| !character.is_ascii_digit() && character != '.')
        .find(|token| token.starts_with(|character: char| character.is_ascii_digit()))
        .map(|token| {
            token
                .split('.')
                .map_while(|part| part.parse().ok())
                .collect::<Vec<u64>>()
        })
        .filter(|parts| !parts.is_empty())
}

/// Compares dotted versions, padding the shorter one with zeroes.
fn compare_versions(left: &[u64], right: &[u64]) -> std::cmp::Ordering {
    for index in 0..left.len().max(right.len()) {
        let left = left.get(index).copied().unwrap_or(0);
        let right = right.get(index).copied().unwrap_or(0);
        match left.cmp(&right) {
            std::cmp::Ordering::Equal => continue,
            ordering => return ordering,
        }
    }
    std::cmp::Ordering::Equal
}

fn dotted(version: &[u64]) -> String {
    version
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

/// Returns the known-broken input warning for `status`, if it applies.
///
/// The check is intentionally conservative: it only fires for released
/// yabridge builds on Wine 9.22+, and the message tells users who compiled
/// upstream's master (same version string, but with the fix) to ignore it.
pub fn bridge_input_warning(status: &BridgeStatus) -> Option<BridgeInputWarning> {
    if status.runtime.is_none() && status.yabridgectl.is_none() {
        return None;
    }
    let yabridge = numeric_version(status.version.as_deref()?)?;
    let wine = numeric_version(status.wine.as_deref()?)?;
    if compare_versions(&wine, &WINE_FIRST_RELEASE_WITH_WINE10_EMBEDDING).is_lt() {
        return None;
    }
    if compare_versions(&yabridge, &YABRIDGE_LAST_RELEASE_WITHOUT_WINE10_FIX).is_gt() {
        return None;
    }
    // A build from upstream's master is installed outside the distro library
    // directories and already contains the fix, even though it reports 5.1.1.
    if !bridge_is_system_wide(status) {
        return None;
    }
    let yabridge = dotted(&yabridge);
    let wine = dotted(&wine);
    Some(BridgeInputWarning {
        signature: format!("{yabridge}/{wine}"),
        message: tr_fmt(
            TextKey::ModBridgeInputWarning,
            &[("yabridge", &yabridge), ("wine", &wine)],
        ),
    })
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

/// Windows plugin locations inside a Wine prefix.  Installers such as Spitfire
/// Audio, Kontakt and LABS drop their VST3 bundles in one of these folders.
pub fn windows_plugin_dirs_in_prefix(wine_prefix: &Path) -> Vec<PathBuf> {
    let drive_c = wine_prefix.join("drive_c");
    let mut dirs = Vec::new();
    for program_files in ["Program Files", "Program Files (x86)"] {
        let base = drive_c.join(program_files);
        dirs.push(base.join("Common Files/VST3"));
        dirs.push(base.join("VSTPlugins"));
        dirs.push(base.join("Steinberg/VSTPlugins"));
    }
    dirs.into_iter().filter(|path| path.is_dir()).collect()
}

fn display_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_else(|| {
            path.to_str()
                .unwrap_or_else(|| tr(TextKey::ModBridgeDefaultAppName))
        })
        .to_string()
}

/// True for uninstallers, crash reporters and setup/helper binaries that live
/// next to a real application and should not be offered as launchable apps.
pub fn is_helper_executable(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return true;
    };
    let name = file_name.to_ascii_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    HELPER_EXE_NEEDLES
        .iter()
        .any(|needle| stem.contains(needle))
}

/// Lists launchable Windows applications installed in `wine_prefix`.
///
/// The scan is deliberately shallow: it walks `Program Files` and
/// `Program Files (x86)` up to two folder levels (`Vendor/App/app.exe`), skips
/// Wine's built-in stub programs and filters helper executables.  This covers
/// the layout used by Spitfire Audio, Native Instruments and most installer
/// frameworks without walking the whole prefix.
pub fn list_installed_apps(wine_prefix: &Path) -> Vec<InstalledApp> {
    let drive_c = wine_prefix.join("drive_c");
    let mut apps = Vec::new();
    for program_files in PROGRAM_FILES_DIRS {
        collect_apps(&drive_c.join(program_files), 0, &mut apps);
    }
    apps.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then_with(|| left.path.cmp(&right.path))
    });
    apps.dedup_by(|left, right| left.path == right.path);
    apps
}

fn collect_apps(directory: &Path, depth: usize, apps: &mut Vec<InstalledApp>) {
    const MAX_DEPTH: usize = 2;
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir {
            if depth == 0
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        WINE_BUILTIN_DIRS
                            .iter()
                            .any(|builtin| name.eq_ignore_ascii_case(builtin))
                    })
            {
                continue;
            }
            if depth < MAX_DEPTH {
                collect_apps(&path, depth + 1, apps);
            }
            continue;
        }
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
            && !is_helper_executable(&path)
        {
            apps.push(InstalledApp {
                name: display_name(&path),
                path,
            });
        }
    }
}

/// Builds the Wine invocation for an installed Windows application.
///
/// Kept separate from [`run_windows_app`] so the command line and environment
/// can be tested without spawning anything.  `WINEARCH` is intentionally not
/// set: launching an app assumes an existing prefix and overriding the
/// architecture would make Wine abort.
pub fn build_run_app_command(
    wine: &Path,
    app: &Path,
    wine_prefix: &Path,
) -> Result<Command, String> {
    if !app
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err(tr_fmt(
            TextKey::ModBridgeErrNotExe,
            &[("path", &app.display().to_string())],
        ));
    }
    let mut command = Command::new(wine);
    command.arg(app);
    command.env("WINEPREFIX", wine_prefix);
    Ok(command)
}

/// Launches an installed Windows app with Wine without waiting for it to exit.
///
/// GUI content managers stay open until the user closes them, so the function
/// waits up to [`APP_STARTUP_GRACE`]: a quick non-zero exit is reported as a
/// startup error, while an app still alive after the grace period is considered
/// running and reaped later by a detached thread.
pub fn run_windows_app(app: &Path, wine_prefix: &Path) -> Result<AppLaunchOutcome, String> {
    let app = prepare_app(app)?;
    validate_wine_prefix(wine_prefix)?;
    let wine = find_in_path("wine")
        .ok_or_else(|| tr(TextKey::ModBridgeErrWineNotFound).to_string())?;
    let mut command = build_run_app_command(&wine, &app, wine_prefix)?;
    // Piped output would need draining for as long as the app lives; these
    // managers are GUI apps, so a quick start is all we need to report.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    tracing::info!(
        app = %app.display(),
        prefix = %wine_prefix.display(),
        "launching Windows app with Wine"
    );
    let mut child = command.spawn().map_err(|error| {
        tr_fmt(
            TextKey::ModBridgeErrLaunchApp,
            &[
                ("name", &display_name(&app)),
                ("error", &error.to_string()),
            ],
        )
    })?;

    let deadline = Instant::now() + APP_STARTUP_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                return Ok(AppLaunchOutcome {
                    app,
                    still_running: false,
                    exit_code: status.code(),
                });
            }
            Ok(Some(status)) => {
                let code = status.code().unwrap_or(-1).to_string();
                return Err(tr_fmt(
                    TextKey::ModBridgeErrAppCrashedOnStart,
                    &[("name", &display_name(&app)), ("code", &code)],
                ));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    return Ok(AppLaunchOutcome {
                        app,
                        still_running: true,
                        exit_code: None,
                    });
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                return Err(tr_fmt(
                    TextKey::ModBridgeErrCheckAppRunning,
                    &[
                        ("name", &display_name(&app)),
                        ("error", &error.to_string()),
                    ],
                ));
            }
        }
    }
}

fn prepare_app(app: &Path) -> Result<PathBuf, String> {
    if app.as_os_str().is_empty() {
        return Err(tr(TextKey::ModBridgeErrChooseApp).to_string());
    }
    if !app.exists() {
        return Err(tr_fmt(
            TextKey::ModBridgeErrAppNotExist,
            &[("path", &app.display().to_string())],
        ));
    }
    if !app.is_file() {
        return Err(tr_fmt(
            TextKey::ModBridgeErrAppNotFile,
            &[("path", &app.display().to_string())],
        ));
    }
    if !app
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err(tr_fmt(
            TextKey::ModBridgeErrNotExe,
            &[("path", &app.display().to_string())],
        ));
    }
    Ok(std::fs::canonicalize(app).unwrap_or_else(|_| app.to_path_buf()))
}

/// Content roots where Spitfire Audio stores downloaded sample libraries.
/// Under Wine `Documents` is usually a symlink to the native documents folder,
/// so all of these can point at the same place.
pub fn spitfire_content_roots(wine_prefix: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join("Spitfire Audio"));
    }
    if let Some(documents) =
        directories::UserDirs::new().and_then(|dirs| dirs.document_dir().map(Path::to_path_buf))
    {
        roots.push(documents.join("Spitfire Audio"));
    }
    let users = wine_prefix.join("drive_c/users");
    if let Ok(entries) = std::fs::read_dir(users) {
        for entry in entries.filter_map(Result::ok) {
            roots.push(entry.path().join("Documents/Spitfire Audio"));
        }
    }
    roots.sort();
    roots.dedup();
    roots
}

/// Warns when a Spitfire plugin is bridged but its sample content is missing.
///
/// Heuristic (deliberately simple, not authoritative): for each library we
/// recognise by name, require a folder mentioning the library under one of the
/// usual content roots.  The Spitfire Audio App creates one folder per library
/// (`BBC Symphony Orchestra Discover`, `LABS`, …).  Users who store content on
/// another drive get a false positive, which is why the UI shows this as a hint
/// and the explanatory text always stays visible.
pub fn missing_content_warning(plugin_names: &[String], wine_prefix: &Path) -> Option<String> {
    let roots = spitfire_content_roots(wine_prefix);
    missing_content_warning_in(&roots, plugin_names)
}

fn missing_content_warning_in(roots: &[PathBuf], plugin_names: &[String]) -> Option<String> {
    let mut missing = Vec::new();
    for (needle, label) in [("bbc", "BBC Symphony Orchestra"), ("labs", "LABS")] {
        let installed = plugin_names
            .iter()
            .any(|name| name.to_ascii_lowercase().contains(needle));
        if !installed {
            continue;
        }
        let has_content = roots.iter().any(|root| {
            std::fs::read_dir(root).is_ok_and(|entries| {
                entries.filter_map(Result::ok).any(|entry| {
                    entry.file_type().is_ok_and(|kind| kind.is_dir())
                        && entry
                            .file_name()
                            .to_str()
                            .is_some_and(|name| name.to_ascii_lowercase().contains(needle))
                })
            })
        });
        if !has_content {
            missing.push(label);
        }
    }
    if missing.is_empty() {
        None
    } else {
        let libraries = missing.join(tr(TextKey::ModBridgeListAnd));
        Some(tr_fmt(
            TextKey::ModBridgeMissingContentWarning,
            &[("libraries", &libraries)],
        ))
    }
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
            Self::Exe => tr(TextKey::ModBridgeKindExe),
            Self::Msi => tr(TextKey::ModBridgeKindMsi),
            Self::Bat => tr(TextKey::ModBridgeKindBat),
        }
    }

    fn arguments(self, installer: &Path) -> Vec<OsString> {
        match self {
            Self::Exe => vec![installer.as_os_str().to_owned()],
            Self::Msi => vec![
                OsString::from("msiexec"),
                OsString::from("/i"),
                installer.as_os_str().to_owned(),
            ],
            Self::Bat => vec![
                OsString::from("cmd"),
                OsString::from("/c"),
                OsString::from(windows_path(installer)),
            ],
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
            Self::Starting => tr(TextKey::ModBridgeStageStarting),
            Self::Running => tr(TextKey::ModBridgeStageRunning),
            Self::Syncing => tr(TextKey::ModBridgeStageSyncing),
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
    /// Plugin folders added to yabridgectl automatically after the install.
    pub auto_added_dirs: Vec<PathBuf>,
    pub bridge_sync: BridgeSync,
}

impl InstallerOutcome {
    pub fn summary(&self) -> String {
        let mut text = tr_fmt(
            TextKey::ModBridgeOutcomeRan,
            &[
                ("name", &self.display_name()),
                ("kind", self.kind.label()),
            ],
        );
        if self.auto_added_dirs.is_empty() {
            text.push('\n');
            text.push_str(tr(TextKey::ModBridgeOutcomeNoDirs));
        } else {
            text.push('\n');
            text.push_str(tr(TextKey::ModBridgeOutcomeAddedDirs));
            for directory in &self.auto_added_dirs {
                text.push_str("\n  ");
                text.push_str(&directory.display().to_string());
            }
        }
        match &self.bridge_sync {
            BridgeSync::NotInstalled => {
                text.push('\n');
                text.push_str(tr(TextKey::ModBridgeOutcomeNoYabridgectl));
            }
            BridgeSync::Synced(output) if output.is_empty() => {
                text.push('\n');
                text.push_str(tr(TextKey::ModBridgeOutcomeSynced));
            }
            BridgeSync::Synced(output) => {
                text.push('\n');
                text.push_str(tr(TextKey::ModBridgeOutcomeSyncedWithOutput));
                text.push('\n');
                text.push_str(output);
            }
            BridgeSync::Failed(error) => {
                text.push('\n');
                text.push_str(tr(TextKey::ModBridgeOutcomeSyncFailed));
                text.push('\n');
                text.push_str(error);
            }
        }
        if !self.output.is_empty() {
            text.push_str("\n\n");
            text.push_str(tr(TextKey::ModBridgeInstallerOutputHeader));
            text.push('\n');
            text.push_str(&self.output);
        }
        text
    }

    fn display_name(&self) -> String {
        self.installer
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| {
                self.installer
                    .to_str()
                    .unwrap_or_else(|| tr(TextKey::ModBridgeDefaultInstallerName))
            })
            .to_string()
    }
}

/// Warning shown when an installer only bootstraps a proprietary content app.
pub fn content_manager_hint(installer: &Path) -> Option<&'static str> {
    let name = installer
        .file_name()?
        .to_string_lossy()
        .to_ascii_lowercase();
    if name.contains("spitfire") || name.contains("labs") {
        Some(tr(TextKey::ModBridgeHintSpitfire))
    } else if name.contains("kontakt") || name.contains("native instruments") {
        Some(tr(TextKey::ModBridgeHintNativeInstruments))
    } else {
        None
    }
}

pub fn installer_kind(installer: &Path) -> Result<InstallerKind, String> {
    let extension = installer
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("exe") => Ok(InstallerKind::Exe),
        Some("msi") => Ok(InstallerKind::Msi),
        Some("bat" | "cmd") => Ok(InstallerKind::Bat),
        _ => Err(tr_fmt(
            TextKey::ModBridgeErrUnsupportedExt,
            &[("path", &installer.display().to_string())],
        )),
    }
}

/// Builds the Wine invocation for an installer.  Exposed for tests because the
/// command line (especially `msiexec /i`) is easy to get wrong.
pub fn build_installer_command(
    wine: &Path,
    installer: &Path,
    wine_prefix: &Path,
) -> Result<Command, String> {
    let kind = installer_kind(installer)?;
    let mut command = Command::new(wine);
    command.args(kind.arguments(installer));
    command.env("WINEPREFIX", wine_prefix);
    // `WINEARCH` is only honoured while Wine creates the prefix, and setting it
    // on an existing prefix makes Wine abort.  New prefixes get WoW64 support.
    if !wine_prefix.join("drive_c").is_dir() {
        command.env("WINEARCH", "win64");
    }
    Ok(command)
}

/// Returns `None` for success and a user-facing message otherwise.  Windows
/// installers use `3010`/`1641` to signal "success, reboot required".
pub fn installer_exit_error(
    installer: &Path,
    code: Option<i32>,
    signal: Option<i32>,
) -> Option<String> {
    let name = installer
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_else(|| tr(TextKey::ModBridgeDefaultInstallerName));
    if let Some(signal) = signal {
        let signal = signal.to_string();
        return Some(tr_fmt(
            TextKey::ModBridgeErrInstallerSignal,
            &[("name", name), ("signal", &signal)],
        ));
    }
    let code = code.unwrap_or(-1);
    if matches!(code, 0 | 1641 | 3010) {
        None
    } else {
        let code = code.to_string();
        Some(tr_fmt(
            TextKey::ModBridgeErrInstallerCode,
            &[("name", name), ("code", &code)],
        ))
    }
}

/// Runs an installer with Wine and, on success, adds the plugin folders found
/// in the prefix to yabridgectl and synchronizes the bridges.
///
/// This blocks until the installer exits, so callers must run it on a worker
/// thread.  GUI installers may stay open for as long as the user needs; there
/// is deliberately no timeout.
/// Convenience entry point for callers that do not need cancellation.
#[allow(dead_code)]
pub fn run_installer(installer: &Path, wine_prefix: &Path) -> Result<InstallerOutcome, String> {
    let cancel = AtomicBool::new(false);
    run_installer_with_cancel(installer, wine_prefix, &cancel, &mut |_| {})
}

pub fn run_installer_with_cancel(
    installer: &Path,
    wine_prefix: &Path,
    cancel: &AtomicBool,
    on_stage: &mut dyn FnMut(InstallerStage),
) -> Result<InstallerOutcome, String> {
    let installer = prepare_installer(installer)?;
    validate_wine_prefix(wine_prefix)?;
    let wine = find_in_path("wine")
        .ok_or_else(|| tr(TextKey::ModBridgeErrWineNotFound).to_string())?;
    let kind = installer_kind(&installer)?;
    on_stage(InstallerStage::Starting);
    tracing::info!(
        installer = %installer.display(),
        prefix = %wine_prefix.display(),
        "running Windows installer with Wine"
    );

    let mut command = build_installer_command(&wine, &installer, wine_prefix)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Give the installer its own process group so cancelling can also kill
    // the Wine helpers and the actual installer it launches.
    command.process_group(0);
    let mut child = command.spawn().map_err(|error| {
        tr_fmt(
            TextKey::ModBridgeErrRunWine,
            &[
                ("path", &installer.display().to_string()),
                ("error", &error.to_string()),
            ],
        )
    })?;
    on_stage(InstallerStage::Running);

    let captured = Arc::new(Mutex::new(String::new()));
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        readers.push(spawn_output_reader(stdout, Arc::clone(&captured)));
    }
    if let Some(stderr) = child.stderr.take() {
        readers.push(spawn_output_reader(stderr, Arc::clone(&captured)));
    }

    let status = wait_with_cancel(&mut child, cancel);
    finish_output_readers(readers);
    let status = status?;
    let output = captured
        .lock()
        .map(|text| text.trim().to_string())
        .unwrap_or_default();

    if let Some(error) = installer_exit_error(&installer, status.code(), status.signal()) {
        tracing::warn!(installer = %installer.display(), %error, "installer failed");
        return Err(if output.is_empty() {
            error
        } else {
            let header = tr(TextKey::ModBridgeInstallerOutputHeader);
            format!("{error}\n\n{header}\n{output}")
        });
    }

    on_stage(InstallerStage::Syncing);
    let auto_added_dirs = add_prefix_plugin_dirs(wine_prefix);
    let bridge_sync = if find_in_path("yabridgectl").is_some() {
        match sync(wine_prefix) {
            Ok(text) => BridgeSync::Synced(text),
            Err(error) => BridgeSync::Failed(error),
        }
    } else {
        BridgeSync::NotInstalled
    };

    let outcome = InstallerOutcome {
        installer,
        kind,
        exit_code: status.code().unwrap_or(0),
        output,
        auto_added_dirs,
        bridge_sync,
    };
    tracing::info!(
        installer = %outcome.installer.display(),
        exit_code = outcome.exit_code,
        "Windows installer finished"
    );
    Ok(outcome)
}

fn prepare_installer(installer: &Path) -> Result<PathBuf, String> {
    if !installer.exists() {
        return Err(tr_fmt(
            TextKey::ModBridgeErrInstallerNotExist,
            &[("path", &installer.display().to_string())],
        ));
    }
    if !installer.is_file() {
        return Err(tr_fmt(
            TextKey::ModBridgeErrInstallerNotFile,
            &[("path", &installer.display().to_string())],
        ));
    }
    installer_kind(installer)?;
    Ok(std::fs::canonicalize(installer).unwrap_or_else(|_| installer.to_path_buf()))
}

fn validate_wine_prefix(wine_prefix: &Path) -> Result<(), String> {
    if wine_prefix.as_os_str().is_empty() {
        return Err(tr(TextKey::ModBridgeErrChoosePrefix).to_string());
    }
    if wine_prefix.exists() && !wine_prefix.is_dir() {
        return Err(tr_fmt(
            TextKey::ModBridgeErrPrefixNotDir,
            &[("path", &wine_prefix.display().to_string())],
        ));
    }
    if !wine_prefix.is_absolute() {
        return Err(tr_fmt(
            TextKey::ModBridgeErrPrefixNotAbs,
            &[("path", &wine_prefix.display().to_string())],
        ));
    }
    if !wine_prefix.exists()
        && let Some(parent) = wine_prefix.parent()
        && !parent.is_dir()
    {
        return Err(tr_fmt(
            TextKey::ModBridgeErrPrefixParentNotExist,
            &[("path", &parent.display().to_string())],
        ));
    }
    Ok(())
}

fn windows_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if text.starts_with('/') {
        format!("Z:{}", text.replace('/', "\\"))
    } else {
        text.replace('/', "\\")
    }
}

fn spawn_output_reader<R: Read + Send + 'static>(
    mut pipe: R,
    sink: Arc<Mutex<String>>,
) -> std::sync::mpsc::Receiver<()> {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let chunk = String::from_utf8_lossy(&buffer[..count]);
                    if let Ok(mut text) = sink.lock()
                        && text.len() < MAX_CAPTURED_OUTPUT
                    {
                        text.push_str(&chunk);
                    }
                }
            }
        }
        let _ = done.send(());
    });
    finished
}

/// GUI installers sometimes leave a helper app running with the inherited
/// pipes open.  Wait briefly for the readers, but never block the job forever.
fn finish_output_readers(readers: Vec<std::sync::mpsc::Receiver<()>>) {
    for reader in readers {
        let _ = reader.recv_timeout(Duration::from_secs(2));
    }
}

fn wait_with_cancel(child: &mut Child, cancel: &AtomicBool) -> Result<ExitStatus, String> {
    loop {
        if cancel.load(Ordering::Relaxed) {
            terminate_process_tree(child);
            return Err(installer_cancelled().to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(150)),
            Err(error) => {
                return Err(tr_fmt(
                    TextKey::ModBridgeErrWaitInstaller,
                    &[("error", &error.to_string())],
                ));
            }
        }
    }
}

fn terminate_process_tree(child: &mut Child) {
    let pid = child.id();
    let _ = Command::new("kill")
        .args(["-TERM", "--", &format!("-{pid}")])
        .status();
    for _ in 0..20 {
        match child.try_wait() {
            Ok(Some(_)) => return,
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Best-effort registration of the plugin folders created by the installer.
fn add_prefix_plugin_dirs(wine_prefix: &Path) -> Vec<PathBuf> {
    let Some(yabridgectl) = find_in_path("yabridgectl") else {
        return Vec::new();
    };
    let configured: Vec<PathBuf> = command_output(&yabridgectl, &["list"])
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    let mut added = Vec::new();
    for directory in windows_plugin_dirs_in_prefix(wine_prefix) {
        if configured.contains(&directory) || !directory_has_windows_plugins(&directory) {
            continue;
        }
        if run_command(
            &yabridgectl,
            &["add", &directory.to_string_lossy()],
            wine_prefix,
        )
        .is_ok()
        {
            added.push(directory);
        }
    }
    added
}

fn directory_has_windows_plugins(directory: &Path) -> bool {
    directory
        .read_dir()
        .map(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                entry.file_type().is_ok_and(|kind| kind.is_dir())
                    || entry
                        .path()
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| {
                            matches!(extension.to_ascii_lowercase().as_str(), "dll" | "vst3")
                        })
            })
        })
        .unwrap_or(false)
}

pub fn add_plugin_dir(wine_prefix: &Path, directory: &Path) -> Result<String, String> {
    if !directory.is_dir() {
        return Err(tr_fmt(
            TextKey::ModBridgeErrDirNotExist,
            &[("path", &directory.display().to_string())],
        ));
    }
    if !directory_has_windows_plugins(directory) {
        return Err(tr(TextKey::ModBridgeErrNoWinPlugins).to_string());
    }
    let yabridgectl = find_in_path("yabridgectl")
        .ok_or_else(|| tr(TextKey::ModBridgeErrYabridgectlNotInstalled).to_string())?;
    let output = run_command(
        &yabridgectl,
        &["add", &directory.to_string_lossy()],
        wine_prefix,
    )?;
    Ok(output)
}

pub fn sync(wine_prefix: &Path) -> Result<String, String> {
    let yabridgectl = find_in_path("yabridgectl")
        .ok_or_else(|| tr(TextKey::ModBridgeErrYabridgectlNotInstalled).to_string())?;
    // A bundled build lives outside the paths `yabridgectl` auto-detects, so
    // point it there first.  The chainloaders themselves find the host through
    // `PATH`, but `yabridgectl` also hashes the host it *thinks* it is using.
    if let Some(home) = bundled_bridge_homes()
        .into_iter()
        .find(|directory| has_bridge_host(directory))
    {
        let home = home.to_string_lossy().into_owned();
        run_command(&yabridgectl, &["set", "--path", &home], wine_prefix)?;
    }
    run_command(&yabridgectl, &["sync"], wine_prefix)
}

pub fn install_bridge() -> Result<String, String> {
    let bundled_bridge = active_bridge_home().is_some() && find_in_path("yabridgectl").is_some();
    if find_in_path("yabridgectl").is_some() && find_in_path("wine").is_some() {
        return Ok(tr(TextKey::ModBridgeAlreadyInstalled).to_string());
    }
    let Some(pkexec) = find_in_path("pkexec") else {
        return Err(tr(TextKey::ModBridgeErrNoPkexec).to_string());
    };
    let Some(pacman) = find_in_path("pacman") else {
        return Err(tr(TextKey::ModBridgeErrNotArchBridge).to_string());
    };
    let packages: &[&str] = if bundled_bridge {
        &["-S", "--needed", "wine"]
    } else {
        &["-S", "--needed", "yabridge", "yabridgectl", "wine"]
    };
    let output = Command::new(pkexec)
        .arg(pacman)
        .args(packages)
        .output()
        .map_err(|error| {
            tr_fmt(
                TextKey::ModBridgeErrRunPkexec,
                &[("error", &error.to_string())],
            )
        })?;
    let text = command_text(&output);
    if output.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

/// What must happen before winetricks can run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinetricksSetup {
    /// winetricks is already available in `PATH`.
    Ready,
    /// winetricks is missing; install it with `pkexec pacman -S --noconfirm`.
    InstallWithPacman { pkexec: PathBuf, pacman: PathBuf },
}

/// Pure decision used by [`instalar_fuentes_windows`] and by the tests.  It
/// only looks at the supplied values, never at the process environment, so it
/// can verify the "winetricks is missing and cannot be installed" error.
pub fn plan_winetricks_setup(
    winetricks_in_path: bool,
    pkexec: Option<&Path>,
    pacman: Option<&Path>,
) -> Result<WinetricksSetup, String> {
    if winetricks_in_path {
        return Ok(WinetricksSetup::Ready);
    }
    let Some(pkexec) = pkexec else {
        return Err(tr(TextKey::ModBridgeErrWinetricksNoPkexec).to_string());
    };
    let Some(pacman) = pacman else {
        return Err(tr(TextKey::ModBridgeErrWinetricksNotArch).to_string());
    };
    Ok(WinetricksSetup::InstallWithPacman {
        pkexec: pkexec.to_path_buf(),
        pacman: pacman.to_path_buf(),
    })
}

/// `pkexec pacman -S --noconfirm winetricks`, the same pattern as
/// [`install_bridge`].  Exposed for tests because the argument order matters.
pub fn build_winetricks_install_command(pkexec: &Path, pacman: &Path) -> Command {
    let mut command = Command::new(pkexec);
    command
        .arg(pacman)
        .args(["-S", "--noconfirm", "winetricks"]);
    command
}

/// `WINEPREFIX=<prefix> winetricks -q corefonts`.  When the session has no
/// `DISPLAY`, callers pass `xvfb-run`, which provides the dummy window Wine and
/// winetricks need.
pub fn build_winetricks_fonts_command(
    winetricks: &Path,
    wine_prefix: &Path,
    xvfb_run: Option<&Path>,
) -> Command {
    build_winetricks_verb_command(winetricks, wine_prefix, xvfb_run, WINETRICKS_FONTS_VERB)
}

fn build_winetricks_verb_command(
    winetricks: &Path,
    wine_prefix: &Path,
    xvfb_run: Option<&Path>,
    verb: &str,
) -> Command {
    let mut command = match xvfb_run {
        Some(xvfb_run) => {
            let mut command = Command::new(xvfb_run);
            command.arg("-a").arg(winetricks);
            command
        }
        None => Command::new(winetricks),
    };
    command.args(["-q", verb]);
    command.env("WINEPREFIX", wine_prefix);
    command
}

/// `drive_c/windows/Fonts` inside the prefix.
pub fn windows_fonts_dir(wine_prefix: &Path) -> PathBuf {
    wine_prefix.join("drive_c/windows/Fonts")
}

fn is_windows_font_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "ttf" | "ttc" | "otf" | "fon" | "fnt"
            )
        })
}

fn count_fonts_in(directory: &Path) -> usize {
    std::fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| is_windows_font_file(&entry.path()))
                .count()
        })
        .unwrap_or(0)
}

/// Number of Windows font files present in the prefix.  The UI uses it to show
/// whether the fonts are installed or missing.
pub fn contar_fuentes_windows(wine_prefix: &Path) -> usize {
    count_fonts_in(&windows_fonts_dir(wine_prefix))
}

/// winetricks and Wine need an X display.  If the session has none, use
/// `xvfb-run` as a dummy window; otherwise explain the problem up front.
fn winetricks_display_wrapper() -> Result<Option<PathBuf>, String> {
    if std::env::var_os("DISPLAY").is_some() {
        return Ok(None);
    }
    if let Some(xvfb_run) = find_in_path("xvfb-run") {
        return Ok(Some(xvfb_run));
    }
    Err(tr(TextKey::ModBridgeErrWinetricksNoDisplay).to_string())
}

fn winetricks_display_error_hint(error: &str) -> Option<&'static str> {
    let lower = error.to_ascii_lowercase();
    if ["display", "xauth", "x11", "x server"]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        Some(tr(TextKey::ModBridgeHintWinetricksDisplay))
    } else {
        None
    }
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Result<ExitStatus, String> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if started.elapsed() >= timeout => {
                terminate_process_tree(child);
                let minutes = (timeout.as_secs() / 60).to_string();
                return Err(tr_fmt(
                    TextKey::ModBridgeErrWinetricksTimeout,
                    &[("minutes", &minutes)],
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(error) => {
                return Err(tr_fmt(
                    TextKey::ModBridgeErrWaitWinetricks,
                    &[("error", &error.to_string())],
                ));
            }
        }
    }
}

fn output_tail(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn run_winetricks_verb(
    winetricks: &Path,
    wine_prefix: &Path,
    xvfb_run: Option<&Path>,
    verb: &str,
    timeout: Duration,
) -> Result<String, String> {
    let mut command = if verb == WINETRICKS_FONTS_VERB {
        build_winetricks_fonts_command(winetricks, wine_prefix, xvfb_run)
    } else {
        build_winetricks_verb_command(winetricks, wine_prefix, xvfb_run, verb)
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Give winetricks its own process group so a timeout also kills the Wine
    // helpers it may have started.
    command.process_group(0);
    let mut child = command.spawn().map_err(|error| {
        tr_fmt(
            TextKey::ModBridgeErrRunWinetricks,
            &[("error", &error.to_string())],
        )
    })?;

    let captured = Arc::new(Mutex::new(String::new()));
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        readers.push(spawn_output_reader(stdout, Arc::clone(&captured)));
    }
    if let Some(stderr) = child.stderr.take() {
        readers.push(spawn_output_reader(stderr, Arc::clone(&captured)));
    }

    let status = wait_with_timeout(&mut child, timeout);
    finish_output_readers(readers);
    let status = status?;
    let output = captured
        .lock()
        .map(|text| text.trim().to_string())
        .unwrap_or_default();

    if status.success() {
        Ok(output)
    } else {
        let code = status.code().unwrap_or(-1).to_string();
        Err(if output.is_empty() {
            tr_fmt(
                TextKey::ModBridgeErrWinetricksCode,
                &[("verb", verb), ("code", &code)],
            )
        } else {
            tr_fmt(
                TextKey::ModBridgeErrWinetricksCodeOutput,
                &[("verb", verb), ("code", &code), ("output", &output)],
            )
        })
    }
}

/// Installs the Microsoft core fonts (and Tahoma) inside `wine_prefix` with
/// winetricks.  Blocks until the download finishes, so the UI must call it on a
/// worker thread.  If winetricks is missing it is installed first with
/// `pkexec pacman -S --noconfirm winetricks`.
pub fn instalar_fuentes_windows(wine_prefix: &Path) -> Result<String, String> {
    validate_wine_prefix(wine_prefix)?;
    let setup = plan_winetricks_setup(
        find_in_path("winetricks").is_some(),
        find_in_path("pkexec").as_deref(),
        find_in_path("pacman").as_deref(),
    )?;

    let mut notes = Vec::new();
    let winetricks = match setup {
        WinetricksSetup::Ready => find_in_path("winetricks")
            .ok_or_else(|| tr(TextKey::ModBridgeErrWinetricksNotInPath).to_string())?,
        WinetricksSetup::InstallWithPacman { pkexec, pacman } => {
            tracing::info!(
                pkexec = %pkexec.display(),
                pacman = %pacman.display(),
                "installing winetricks with pkexec"
            );
            let output = build_winetricks_install_command(&pkexec, &pacman)
                .output()
                .map_err(|error| {
                    tr_fmt(
                        TextKey::ModBridgeErrPkexecWinetricks,
                        &[("error", &error.to_string())],
                    )
                })?;
            let text = command_text(&output);
            if !output.status.success() {
                return Err(if text.is_empty() {
                    tr(TextKey::ModBridgeErrInstallWinetricksNoOut).to_string()
                } else {
                    tr_fmt(
                        TextKey::ModBridgeErrInstallWinetricksOut,
                        &[("output", &text)],
                    )
                });
            }
            notes.push(tr(TextKey::ModBridgeNoteWinetricksInstalled).to_string());
            find_in_path("winetricks").ok_or_else(|| {
                tr(TextKey::ModBridgeErrWinetricksNotInPathRestart).to_string()
            })?
        }
    };

    let xvfb_run = winetricks_display_wrapper()?;
    let fonts_dir = windows_fonts_dir(wine_prefix);

    let mut corefonts_output = String::new();
    match run_winetricks_verb(
        &winetricks,
        wine_prefix,
        xvfb_run.as_deref(),
        WINETRICKS_FONTS_VERB,
        FONTS_INSTALL_TIMEOUT,
    ) {
        Ok(output) => corefonts_output = output,
        Err(error) => {
            let installed = contar_fuentes_windows(wine_prefix);
            if installed == 0 {
                let mut message = tr_fmt(
                    TextKey::ModBridgeErrInstallFonts,
                    &[
                        ("path", &fonts_dir.display().to_string()),
                        ("error", &error),
                    ],
                );
                if let Some(hint) = winetricks_display_error_hint(&error) {
                    message.push('\n');
                    message.push_str(hint);
                }
                return Err(message);
            }
            notes.push(tr_fmt(
                TextKey::ModBridgeNoteCorefontsPartial,
                &[("count", &installed.to_string()), ("error", &error)],
            ));
        }
    }

    let tahoma_note = match run_winetricks_verb(
        &winetricks,
        wine_prefix,
        xvfb_run.as_deref(),
        WINETRICKS_EXTRA_FONTS_VERB,
        FONTS_EXTRA_TIMEOUT,
    ) {
        Ok(_) => None,
        Err(error) => Some(tr_fmt(
            TextKey::ModBridgeNoteTahomaFailed,
            &[("error", &error)],
        )),
    };

    let count = contar_fuentes_windows(wine_prefix);
    if count == 0 {
        let mut message = tr_fmt(
            TextKey::ModBridgeErrNoFontsFound,
            &[("path", &fonts_dir.display().to_string())],
        );
        if !corefonts_output.is_empty() {
            message.push_str("\n\n");
            message.push_str(tr(TextKey::ModBridgeWinetricksOutputHeader));
            message.push('\n');
            message.push_str(output_tail(&corefonts_output, 4000));
        }
        return Err(message);
    }

    let mut summary = tr_fmt(
        TextKey::ModBridgeFontsInstalledSummary,
        &[
            ("count", &count.to_string()),
            ("path", &fonts_dir.display().to_string()),
        ],
    );
    summary.push('\n');
    summary.push_str(tr(TextKey::ModBridgeFontsRestartNote));
    for note in notes {
        summary.push('\n');
        summary.push_str(&note);
    }
    if let Some(note) = tahoma_note {
        summary.push('\n');
        summary.push_str(&note);
    }
    if !corefonts_output.is_empty() {
        summary.push_str("\n\n");
        summary.push_str(tr(TextKey::ModBridgeWinetricksOutputHeader));
        summary.push('\n');
        summary.push_str(output_tail(&corefonts_output, 4000));
    }
    tracing::info!(prefix = %wine_prefix.display(), count, "Windows fonts installed");
    Ok(summary)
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

/// Prepends the yabridge install selected with `yabridgectl set --path` (or the
/// upstream default `~/.local/share/yabridge`) to `PATH`.
///
/// yabridge's chainloaders look for `yabridge-host.exe` in `$PATH` and then
/// load the library sitting next to it.  Without this, a distro `yabridge`
/// package in `/usr/bin` silently shadows a build compiled from git, which is
/// how the Wine 9.22+ "editor opens but ignores the mouse" bug comes back
/// after installing the distro package again.
pub fn ensure_bridge_path() {
    let Some(home) = active_bridge_home() else {
        return;
    };
    let current = std::env::var_os("PATH").unwrap_or_default();
    let Some(path) = push_front_search_path(&home, &current) else {
        return;
    };
    if path != current {
        // Called before the audio and scanner threads start.
        unsafe {
            std::env::set_var("PATH", path);
        }
    }
}

/// Directories where a yabridge build shipped together with Klyntone may live.
fn bundled_bridge_homes() -> Vec<PathBuf> {
    let mut homes = Vec::new();
    if let Some(explicit) = std::env::var_os("KLYNTONE_YABRIDGE_HOME") {
        homes.push(PathBuf::from(explicit));
    }
    if let Some(home) = std::env::var_os("HOME") {
        homes.push(PathBuf::from(home).join(".local/share/klyntone/yabridge"));
    }
    homes.push(PathBuf::from("/usr/lib/klyntone/yabridge"));
    homes
}

fn has_bridge_host(directory: &Path) -> bool {
    directory.join("yabridge-host.exe.so").is_file()
}

/// The yabridge build Klyntone should load.
///
/// A build shipped with Klyntone wins over anything the user configured or
/// installed system-wide: that way updating (or reinstalling) the distro
/// `yabridge` package, or a `yabridgectl sync` run from another host, cannot
/// silently switch Klyntone back to a build with the Wine 9.22+ input bug.
pub fn active_bridge_home() -> Option<PathBuf> {
    let mut candidates = bundled_bridge_homes();
    candidates.extend(configured_yabridge_home());
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/share/yabridge"));
    }
    candidates
        .into_iter()
        .find(|directory| has_bridge_host(directory))
}

fn push_front_search_path(first: &Path, current: &OsStr) -> Option<OsString> {
    let mut paths = vec![first.to_path_buf()];
    paths.extend(std::env::split_paths(current).filter(|path| path != first));
    std::env::join_paths(paths).ok()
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
        .map_err(|error| {
            tr_fmt(
                TextKey::ModBridgeErrRunProgram,
                &[
                    ("program", &program.display().to_string()),
                    ("error", &error.to_string()),
                ],
            )
        })?;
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

    #[test]
    fn numeric_version_parses_wine_and_yabridge_output() {
        assert_eq!(numeric_version("wine-11.23"), Some(vec![11, 23]));
        assert_eq!(numeric_version("wine-9.21 (Staging)"), Some(vec![9, 21]));
        assert_eq!(numeric_version("yabridgectl 5.1.1"), Some(vec![5, 1, 1]));
        assert_eq!(numeric_version("sin versión"), None);
    }

    #[test]
    fn compare_versions_pads_missing_components() {
        use std::cmp::Ordering;
        assert_eq!(compare_versions(&[5, 1, 1], &[5, 1, 1]), Ordering::Equal);
        assert_eq!(compare_versions(&[10, 0], &[9, 22]), Ordering::Greater);
        assert_eq!(compare_versions(&[9, 22], &[9, 22, 0]), Ordering::Equal);
        assert_eq!(compare_versions(&[9], &[9, 1]), Ordering::Less);
    }

    fn bridge_status(yabridgectl: &str, wine: &str) -> BridgeStatus {
        BridgeStatus {
            yabridgectl: Some(PathBuf::from("/usr/bin/yabridgectl")),
            runtime: Some(PathBuf::from("/usr/bin/yabridge-host.exe.so")),
            version: Some(yabridgectl.to_string()),
            wine: Some(wine.to_string()),
            yabridge_home: Some(PathBuf::from("/usr/lib")),
            ..BridgeStatus::default()
        }
    }

    #[test]
    fn released_yabridge_on_modern_wine_warns() {
        let status = bridge_status("yabridgectl 5.1.1", "wine-11.23");
        let warning = bridge_input_warning(&status).expect("the broken pair must warn");
        assert_eq!(warning.signature, "5.1.1/11.23");
        assert!(warning.message.contains("5.1.1"));
        assert!(warning.message.contains("11.23"));
    }

    #[test]
    fn wine_before_the_embedding_change_does_not_warn() {
        assert!(bridge_input_warning(&bridge_status("yabridgectl 5.1.1", "wine-9.21")).is_none());
    }

    #[test]
    fn newer_yabridge_does_not_warn() {
        assert!(bridge_input_warning(&bridge_status("yabridgectl 5.1.1", "wine-11.23")).is_some());
        assert!(bridge_input_warning(&bridge_status("yabridgectl 5.2.0", "wine-11.23")).is_none());
    }

    #[test]
    fn system_library_directories_are_recognized() {
        for system in [
            "/usr/lib",
            "/usr/lib64",
            "/lib",
            "/usr/lib/x86_64-linux-gnu",
        ] {
            assert!(is_system_library_dir(Path::new(system)), "{system}");
        }
        for local in ["/usr/local/lib", "/home/daniel/.local/share/yabridge"] {
            assert!(!is_system_library_dir(Path::new(local)), "{local}");
        }
    }

    #[test]
    fn user_installed_yabridge_build_does_not_warn() {
        let mut status = bridge_status("yabridgectl 5.1.1", "wine-11.23");
        status.yabridge_home = Some(PathBuf::from("/home/daniel/.local/share/yabridge"));
        assert!(bridge_input_warning(&status).is_none());
    }

    #[test]
    fn bridge_home_requires_a_host_binary() {
        let dir = temp_dir("bridge-home");
        assert!(!has_bridge_host(&dir));
        std::fs::write(dir.join("yabridge-host.exe.so"), b"").unwrap();
        assert!(has_bridge_host(&dir));
    }

    #[test]
    fn search_path_puts_the_bridge_home_first() {
        let home = Path::new("/home/daniel/.local/share/yabridge");
        let path = push_front_search_path(home, OsStr::new("/usr/bin:/bin")).unwrap();
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(
            dirs,
            [
                PathBuf::from(home),
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin")
            ]
        );

        // A directory that was already first is not duplicated.
        let path =
            push_front_search_path(Path::new("/usr/bin"), OsStr::new("/usr/bin:/bin")).unwrap();
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(dirs, [PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
    }

    #[test]
    fn yabridge_home_is_read_from_the_yabridgectl_config() {
        let config = "yabridge_home = '/home/daniel/.local/share/yabridge'\n\
                      plugin_dirs = ['/home/daniel/.wine-vst/drive_c/Program Files/Common Files/VST3']\n\
                      vst2_location = 'centralized'\n";
        assert_eq!(
            parse_yabridge_home(config),
            Some(PathBuf::from("/home/daniel/.local/share/yabridge"))
        );
        assert_eq!(parse_yabridge_home("plugin_dirs = []\n"), None);
    }

    #[test]
    fn missing_tools_or_versions_do_not_warn() {
        assert!(bridge_input_warning(&BridgeStatus::default()).is_none());
        let mut status = bridge_status("yabridgectl 5.1.1", "wine-11.23");
        status.version = None;
        assert!(bridge_input_warning(&status).is_none());
        status.version = Some("yabridgectl 5.1.1".to_string());
        status.runtime = None;
        status.yabridgectl = None;
        assert!(bridge_input_warning(&status).is_none());
    }

    #[test]
    fn warning_signature_tracks_the_wine_version() {
        let old = bridge_input_warning(&bridge_status("yabridgectl 5.1.1", "wine-11.23")).unwrap();
        let new = bridge_input_warning(&bridge_status("yabridgectl 5.1.1", "wine-11.24")).unwrap();
        assert_ne!(old.signature, new.signature);
    }

    fn temp_dir(name: &str) -> PathBuf {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "klyntone-windows-bridge-{}-{id}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn env_value(command: &Command, name: &str) -> Option<OsString> {
        command
            .get_envs()
            .find(|(key, _)| key.to_str() == Some(name))
            .and_then(|(_, value)| value.map(OsString::from))
    }

    #[test]
    fn builds_exe_command_with_prefix_and_arch() {
        let root = temp_dir("exe");
        let prefix = root.join("prefix");
        let installer = root.join("Spitfire Audio Installer.exe");
        let wine = Path::new("/usr/bin/wine");

        let command = build_installer_command(wine, &installer, &prefix).unwrap();

        assert_eq!(command.get_program(), wine.as_os_str());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![installer.as_os_str()]
        );
        assert_eq!(
            env_value(&command, "WINEPREFIX"),
            Some(prefix.into_os_string())
        );
        assert_eq!(env_value(&command, "WINEARCH"), Some("win64".into()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn existing_prefix_does_not_override_winearch() {
        let root = temp_dir("existing");
        let prefix = root.join("prefix");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        let installer = root.join("plugin.msi");

        let command =
            build_installer_command(Path::new("/usr/bin/wine"), &installer, &prefix).unwrap();

        assert_eq!(
            env_value(&command, "WINEPREFIX"),
            Some(prefix.into_os_string())
        );
        assert_eq!(env_value(&command, "WINEARCH"), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn builds_msi_command_through_msiexec() {
        let root = temp_dir("msi");
        let prefix = root.join("prefix");
        let installer = root.join("Kontakt 7.msi");

        let command =
            build_installer_command(Path::new("/usr/bin/wine"), &installer, &prefix).unwrap();

        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![
                std::ffi::OsStr::new("msiexec"),
                std::ffi::OsStr::new("/i"),
                installer.as_os_str()
            ]
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bat_files_run_through_cmd_with_a_windows_path() {
        let root = temp_dir("bat");
        let prefix = root.join("prefix");
        let installer = root.join("install.bat");

        let command =
            build_installer_command(Path::new("/usr/bin/wine"), &installer, &prefix).unwrap();

        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args[0], "cmd");
        assert_eq!(args[1], "/c");
        assert!(args[2].starts_with("Z:\\"));
        assert!(args[2].ends_with("install.bat"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unsupported_extensions_are_rejected() {
        let path = Path::new("/tmp/plugin.AppImage");
        let error = installer_kind(path).unwrap_err();
        assert_eq!(
            error,
            tr_fmt(
                TextKey::ModBridgeErrUnsupportedExt,
                &[("path", &path.display().to_string())],
            )
        );
    }

    #[test]
    fn exit_codes_map_to_clear_messages() {
        let installer = Path::new("/tmp/Spitfire Installer.exe");
        assert!(installer_exit_error(installer, Some(0), None).is_none());
        assert!(installer_exit_error(installer, Some(3010), None).is_none());
        assert!(installer_exit_error(installer, Some(1641), None).is_none());

        let error = installer_exit_error(installer, Some(1), None).unwrap();
        assert_eq!(
            error,
            tr_fmt(
                TextKey::ModBridgeErrInstallerCode,
                &[("name", "Spitfire Installer.exe"), ("code", "1")],
            )
        );

        let error = installer_exit_error(installer, None, Some(9)).unwrap();
        assert_eq!(
            error,
            tr_fmt(
                TextKey::ModBridgeErrInstallerSignal,
                &[("name", "Spitfire Installer.exe"), ("signal", "9")],
            )
        );
    }

    #[test]
    fn missing_installer_fails_before_launching_wine() {
        let installer = Path::new("/nonexistent/klyntone/Spitfire Installer.exe");
        let error = run_installer(installer, Path::new("/tmp")).unwrap_err();
        assert_eq!(
            error,
            tr_fmt(
                TextKey::ModBridgeErrInstallerNotExist,
                &[("path", &installer.display().to_string())],
            )
        );
    }

    #[test]
    fn content_manager_hint_mentions_spitfire_and_kontakt() {
        assert!(
            content_manager_hint(Path::new("/tmp/Spitfire Audio.Win Installer.exe"))
                .unwrap()
                .contains("Spitfire Audio App")
        );
        assert!(
            content_manager_hint(Path::new("/tmp/Kontakt 7 Installer.exe"))
                .unwrap()
                .contains("Native Access")
        );
        assert!(content_manager_hint(Path::new("/tmp/random.exe")).is_none());
    }

    #[test]
    fn builds_run_app_command_with_wine_and_prefix() {
        let root = temp_dir("run-app");
        let app = root.join("Spitfire Audio.exe");
        std::fs::write(&app, b"stub").unwrap();
        let prefix = root.join("prefix");
        let wine = Path::new("/usr/bin/wine");

        let command = build_run_app_command(wine, &app, &prefix).unwrap();

        assert_eq!(command.get_program(), wine.as_os_str());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![app.as_os_str()]
        );
        assert_eq!(
            env_value(&command, "WINEPREFIX"),
            Some(prefix.into_os_string())
        );
        // The prefix already exists; overriding the architecture would abort.
        assert_eq!(env_value(&command, "WINEARCH"), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn run_app_rejects_non_exe_and_missing_files() {
        let root = temp_dir("run-app-errors");
        let prefix = root.join("prefix");

        let missing = root.join("missing.exe");
        let error = run_windows_app(&missing, &prefix).unwrap_err();
        assert_eq!(
            error,
            tr_fmt(
                TextKey::ModBridgeErrAppNotExist,
                &[("path", &missing.display().to_string())],
            )
        );

        let script = root.join("tool.bat");
        std::fs::write(&script, b"stub").unwrap();
        let error = run_windows_app(&script, &prefix).unwrap_err();
        assert_eq!(
            error,
            tr_fmt(
                TextKey::ModBridgeErrNotExe,
                &[("path", &script.display().to_string())],
            )
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn helper_executables_are_filtered_out() {
        for helper in [
            "unins000.exe",
            "Uninstall.exe",
            "crashpad_handler.exe",
            "setup.exe",
            "temp-helper.exe",
            "vcredist_x64.exe",
        ] {
            assert!(is_helper_executable(Path::new(helper)), "{helper}");
        }
        assert!(!is_helper_executable(Path::new("Spitfire Audio.exe")));
        assert!(!is_helper_executable(Path::new("Native Access.exe")));
    }

    #[test]
    fn lists_installed_apps_and_ignores_helpers_and_wine_stubs() {
        let root = temp_dir("list-apps");
        let prefix = root.join("prefix");
        let program_files = prefix.join("drive_c/Program Files");
        let program_files_x86 = prefix.join("drive_c/Program Files (x86)");
        for directory in [
            program_files.join("Spitfire Audio"),
            program_files.join("Vendor"),
            program_files_x86.join("Native Instruments/Native Access"),
            program_files.join("Internet Explorer"),
        ] {
            std::fs::create_dir_all(directory).unwrap();
        }
        for exe in [
            program_files.join("Spitfire Audio/Spitfire Audio.exe"),
            program_files.join("Spitfire Audio/unins000.exe"),
            program_files.join("Spitfire Audio/crashpad_handler.exe"),
            program_files.join("Vendor/setup.exe"),
            program_files_x86.join("Native Instruments/Native Access/Native Access.exe"),
            program_files.join("Internet Explorer/iexplore.exe"),
        ] {
            std::fs::write(exe, b"stub").unwrap();
        }

        let apps = list_installed_apps(&prefix);
        let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();

        assert_eq!(names, ["Native Access", "Spitfire Audio"]);
        assert!(
            apps.iter()
                .any(|app| app.name == "Spitfire Audio" && app.path.ends_with("Spitfire Audio.exe"))
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn content_warning_is_silent_when_the_library_folder_exists() {
        let root = temp_dir("content-present");
        let content_root = root.join("Spitfire Audio");
        std::fs::create_dir_all(content_root.join("BBC Symphony Orchestra Discover")).unwrap();
        let names = vec!["BBC Symphony Orchestra".to_string()];

        assert!(missing_content_warning_in(&[content_root], &names).is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn content_warning_lists_missing_spitfire_libraries() {
        let root = temp_dir("content-missing");
        let names = vec![
            "BBC Symphony Orchestra".to_string(),
            "LABS".to_string(),
            "Zebra2".to_string(),
        ];

        let warning = missing_content_warning_in(std::slice::from_ref(&root), &names).unwrap();
        assert!(warning.contains("BBC Symphony Orchestra"));
        assert!(warning.contains("LABS"));

        // Plugins that are not Spitfire libraries never trigger the hint.
        assert!(missing_content_warning_in(&[], &["Zebra2".to_string()]).is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn winetricks_plan_uses_the_existing_binary() {
        let setup = plan_winetricks_setup(true, None, None).unwrap();
        assert_eq!(setup, WinetricksSetup::Ready);
    }

    #[test]
    fn winetricks_plan_installs_with_pacman_and_builds_the_command() {
        let pkexec = Path::new("/usr/bin/pkexec");
        let pacman = Path::new("/usr/bin/pacman");

        let setup = plan_winetricks_setup(false, Some(pkexec), Some(pacman)).unwrap();
        assert_eq!(
            setup,
            WinetricksSetup::InstallWithPacman {
                pkexec: pkexec.to_path_buf(),
                pacman: pacman.to_path_buf(),
            }
        );

        let command = build_winetricks_install_command(pkexec, pacman);
        assert_eq!(command.get_program(), pkexec.as_os_str());
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["/usr/bin/pacman", "-S", "--noconfirm", "winetricks"]);
    }

    #[test]
    fn winetricks_plan_reports_a_clear_error_when_it_cannot_be_installed() {
        let error = plan_winetricks_setup(false, None, None).unwrap_err();
        assert!(error.contains("winetricks"));
        assert!(error.contains("pkexec"));

        let error =
            plan_winetricks_setup(false, Some(Path::new("/usr/bin/pkexec")), None).unwrap_err();
        assert!(error.contains("winetricks"));
        assert!(error.contains("Arch/Manjaro/CachyOS"));
    }

    #[test]
    fn fonts_command_sets_the_prefix_and_corefonts() {
        let root = temp_dir("fonts-command");
        let prefix = root.join("prefix");
        let winetricks = Path::new("/usr/bin/winetricks");

        let command = build_winetricks_fonts_command(winetricks, &prefix, None);

        assert_eq!(command.get_program(), winetricks.as_os_str());
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["-q", "corefonts"]);
        assert_eq!(
            env_value(&command, "WINEPREFIX"),
            Some(prefix.into_os_string())
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fonts_command_uses_xvfb_when_there_is_no_display() {
        let root = temp_dir("fonts-xvfb");
        let prefix = root.join("prefix");
        let xvfb_run = Path::new("/usr/bin/xvfb-run");

        let command = build_winetricks_fonts_command(
            Path::new("/usr/bin/winetricks"),
            &prefix,
            Some(xvfb_run),
        );

        assert_eq!(command.get_program(), xvfb_run.as_os_str());
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["-a", "/usr/bin/winetricks", "-q", "corefonts"]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn counts_font_files_in_the_prefix() {
        let root = temp_dir("fonts-count");
        let prefix = root.join("prefix");
        let fonts = windows_fonts_dir(&prefix);
        std::fs::create_dir_all(&fonts).unwrap();

        assert_eq!(contar_fuentes_windows(&prefix), 0);

        std::fs::write(fonts.join("arial.ttf"), b"stub").unwrap();
        std::fs::write(fonts.join("tahoma.TTF"), b"stub").unwrap();
        std::fs::write(fonts.join("readme.txt"), b"stub").unwrap();
        assert_eq!(contar_fuentes_windows(&prefix), 2);

        // A missing directory means zero fonts, not a panic.
        assert_eq!(contar_fuentes_windows(&root.join("missing")), 0);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn display_errors_get_a_clear_hint() {
        assert!(winetricks_display_error_hint("wine: Could not open display").is_some());
        assert!(winetricks_display_error_hint("cabextract failed").is_none());
    }

    // Smoke test for the real Wine integration.  It initializes a throwaway
    // prefix, which takes a while and needs Wine, so it is ignored by default:
    //
    //   cargo test -p klyntone-app wine_runs_a_trivial_batch_file -- --ignored
    #[test]
    #[ignore = "requiere Wine y crea un prefijo temporal (lento)"]
    fn wine_runs_a_trivial_batch_file() {
        let Some(wine) = find_in_path("wine") else {
            return;
        };
        let root = temp_dir("wine-smoke");
        let prefix = root.join("prefix");
        let script = root.join("kv-smoke.bat");
        std::fs::write(
            &script,
            "@echo off\r\necho klyntone-ok> C:\\kv-smoke.txt\r\n",
        )
        .unwrap();

        let mut command = build_installer_command(&wine, &script, &prefix).unwrap();
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = command.status().unwrap();
        assert!(status.success());
        assert!(prefix.join("drive_c/kv-smoke.txt").is_file());

        let _ = std::fs::remove_dir_all(&root);
    }
}
