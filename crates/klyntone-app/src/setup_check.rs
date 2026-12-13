//! First-run dependency check and guided installation.
//!
//! The app never installs anything on its own: this module only detects what
//! is missing, builds a plan and runs it from a worker thread after the user
//! presses "Instalar todo lo que falta".
//!
//! Detection is intentionally split from execution and receives an injectable
//! finder, so the tests can simulate command and library lookups without
//! touching the real system.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use klyntone_i18n::{TextKey, tr, tr_fmt};

use crate::platform::setup;

pub use crate::platform::setup::DepKind;

/// Wine ships a few helper fonts in a fresh prefix, so one or two `.ttf`
/// files do not mean the Microsoft core fonts are installed.
pub const MIN_WINDOWS_FONTS: usize = 8;

/// Result of probing one dependency.  `Unknown` means the check itself failed
/// (for example, a font directory that exists but cannot be read).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepStatus {
    Installed,
    Missing,
    Unknown,
}

impl DepStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Installed => tr(TextKey::ModSetupStatusOk),
            Self::Missing => tr(TextKey::ModSetupStatusMissing),
            Self::Unknown => tr(TextKey::ModSetupStatusUnknown),
        }
    }

    pub fn is_missing(self) -> bool {
        self == Self::Missing
    }
}

/// One system dependency shown in the setup wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dependency {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub kind: DepKind,
    pub status: DepStatus,
}

impl Dependency {
    /// Localized display name resolved dynamically for the active language.
    pub fn localized_name(&self) -> &'static str {
        setup::dep_localized_name(self.id, self.name)
    }

    /// Localized description resolved dynamically for the active language.
    pub fn localized_description(&self) -> &'static str {
        setup::dep_localized_description(self.id, self.description)
    }
}

/// Detects every dependency using the real process environment.
pub fn detect(wine_prefix: &Path) -> Vec<Dependency> {
    detect_with(&setup::find_token, &fonts_dir(wine_prefix))
}

/// Pure detection entry point: `find` resolves a command or library token and
/// `fonts_dir` is the prefix font folder.  Tests supply both explicitly.
///
/// The spec list comes from [`setup::specs`], so Windows checks nothing that
/// only exists on Linux/Wine.
pub fn detect_with(find: &dyn Fn(&str) -> Option<PathBuf>, fonts_dir: &Path) -> Vec<Dependency> {
    setup::specs()
        .iter()
        .map(|spec| Dependency {
            id: spec.id,
            name: spec.name,
            description: spec.description,
            kind: spec.kind,
            status: probe(spec.id, find, fonts_dir),
        })
        .collect()
}

fn probe(id: &str, find: &dyn Fn(&str) -> Option<PathBuf>, fonts_dir: &Path) -> DepStatus {
    match id {
        "wine" => token_status(find, "wine"),
        "winetricks" => token_status(find, "winetricks"),
        "yabridge" => any_token_status(
            find,
            &[
                "yabridge-host.exe.so",
                "libyabridge-vst3.so",
                "libyabridge-vst2.so",
                "libyabridge-clap.so",
            ],
        ),
        "yabridgectl" => token_status(find, "yabridgectl"),
        // FFmpeg and Rubber Band are also usable as libraries (for example
        // through `ffmpeg-next` or a distro-provided runtime).
        "ffmpeg" => any_token_status(find, &["ffmpeg", "libavcodec.so"]),
        "rubberband" => any_token_status(find, &["rubberband", "librubberband.so"]),
        "lilv" => any_token_status(find, &["lilv-config", "lilv", "liblilv-0.so"]),
        "corefonts" => fonts_status(fonts_dir),
        _ => DepStatus::Unknown,
    }
}

fn token_status(find: &dyn Fn(&str) -> Option<PathBuf>, name: &str) -> DepStatus {
    if find(name).is_some() {
        DepStatus::Installed
    } else {
        DepStatus::Missing
    }
}

fn any_token_status(find: &dyn Fn(&str) -> Option<PathBuf>, names: &[&str]) -> DepStatus {
    if names.iter().any(|name| find(name).is_some()) {
        DepStatus::Installed
    } else {
        DepStatus::Missing
    }
}

/// `drive_c/windows/Fonts` inside the prefix.
pub fn fonts_dir(wine_prefix: &Path) -> PathBuf {
    wine_prefix.join("drive_c/windows/Fonts")
}

/// Counts `.ttf` files directly inside `fonts_dir`.  The error is propagated
/// so a permission problem can be reported as `Unknown` instead of "missing".
pub fn count_windows_fonts(fonts_dir: &Path) -> io::Result<usize> {
    let mut count = 0;
    for entry in std::fs::read_dir(fonts_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ttf"))
        {
            count += 1;
        }
    }
    Ok(count)
}

/// Interprets the font count as a dependency status.
pub fn fonts_status(fonts_dir: &Path) -> DepStatus {
    match count_windows_fonts(fonts_dir) {
        Ok(count) if count >= MIN_WINDOWS_FONTS => DepStatus::Installed,
        Ok(_) => DepStatus::Missing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => DepStatus::Missing,
        Err(_) => DepStatus::Unknown,
    }
}

/// True when the wizard should open on its own: the user has not dismissed it
/// and at least one dependency is missing.
pub fn should_show_automatically(dismissed: bool, dependencies: &[Dependency]) -> bool {
    !dismissed
        && dependencies
            .iter()
            .any(|dependency| dependency.status.is_missing())
}

/// True when `pacman` is available, meaning automated installation is possible.
pub fn pacman_available() -> bool {
    setup::pacman_available()
}

/// Injectable counterpart of [`pacman_available`], used by the tests.
#[cfg(test)]
pub fn pacman_available_with(find: &dyn Fn(&str) -> Option<PathBuf>) -> bool {
    find("pacman").is_some()
}

/// One command in the installation plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallStep {
    pub title: String,
    pub kind: InstallStepKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStepKind {
    Pacman { packages: Vec<&'static str> },
    Winetricks { verb: &'static str },
}

impl InstallStep {
    /// The same command for a terminal, used when `pacman`/`pkexec` is not
    /// available or when a step fails.
    pub fn command_line(&self, wine_prefix: &Path) -> String {
        match &self.kind {
            InstallStepKind::Pacman { packages } => {
                setup::manual_package_command(packages.as_slice())
            }
            InstallStepKind::Winetricks { verb } => {
                setup::manual_winetricks_command(verb, wine_prefix)
            }
        }
    }
}

/// Pure plan builder.  Missing pacman packages are grouped in a single step;
/// winetricks verbs get their own step after the packages are installed.
/// Installed and unknown dependencies are ignored.
pub fn build_install_plan(dependencies: &[Dependency]) -> Vec<InstallStep> {
    let mut packages: Vec<&'static str> = Vec::new();
    let mut verbs: Vec<&'static str> = Vec::new();
    for dependency in dependencies
        .iter()
        .filter(|dependency| dependency.status.is_missing())
    {
        match dependency.kind {
            DepKind::Pacman(package) => {
                if !packages.contains(&package) {
                    packages.push(package);
                }
            }
            DepKind::Winetricks(verb) => {
                if !verbs.contains(&verb) {
                    verbs.push(verb);
                }
            }
            DepKind::Internal => {}
        }
    }

    let mut steps = Vec::new();
    if !packages.is_empty() {
        let joined = packages.join(", ");
        steps.push(InstallStep {
            title: tr_fmt(TextKey::ModSetupStepPackages, &[("packages", &joined)]),
            kind: InstallStepKind::Pacman { packages },
        });
    }
    for verb in verbs {
        steps.push(InstallStep {
            title: tr_fmt(TextKey::ModSetupStepWinetricks, &[("verb", verb)]),
            kind: InstallStepKind::Winetricks { verb },
        });
    }
    steps
}

/// Human-readable commands for systems without pacman.
pub fn manual_commands(dependencies: &[Dependency], wine_prefix: &Path) -> String {
    build_install_plan(dependencies)
        .iter()
        .map(|step| step.command_line(wine_prefix))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Progress sent from the installation worker to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupMessage {
    StepStarted {
        index: usize,
        total: usize,
        title: String,
    },
    StepFinished {
        index: usize,
        title: String,
        success: bool,
        output: String,
    },
    Finished {
        success: bool,
    },
}

/// Runs the plan in the calling thread (the UI starts a worker) and reports
/// every step through `sender`.  `pacman` runs through `pkexec` so polkit asks
/// for the password in a graphical dialog.
pub fn run_install_plan(plan: &[InstallStep], wine_prefix: &Path, sender: &Sender<SetupMessage>) {
    let total = plan.len();
    let mut all_ok = true;
    for (index, step) in plan.iter().enumerate() {
        let _ = sender.send(SetupMessage::StepStarted {
            index,
            total,
            title: step.title.clone(),
        });
        let (success, output) = match run_step(step, wine_prefix) {
            Ok(output) => (true, output),
            Err(output) => (false, output),
        };
        all_ok &= success;
        let _ = sender.send(SetupMessage::StepFinished {
            index,
            title: step.title.clone(),
            success,
            output,
        });
        if !success {
            break;
        }
    }
    let _ = sender.send(SetupMessage::Finished { success: all_ok });
}

fn run_step(step: &InstallStep, wine_prefix: &Path) -> Result<String, String> {
    match &step.kind {
        InstallStepKind::Pacman { packages } => setup::install_packages(packages),
        InstallStepKind::Winetricks { verb } => setup::run_winetricks(verb, wine_prefix),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::setup::WINETRICKS_FONTS_VERB;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(name: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "klyntone-setup-check-{}-{id}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn dependency(id: &'static str, kind: DepKind, status: DepStatus) -> Dependency {
        Dependency {
            id,
            name: id,
            description: "",
            kind,
            status,
        }
    }

    fn status_of(dependencies: &[Dependency], id: &str) -> DepStatus {
        dependencies
            .iter()
            .find(|dependency| dependency.id == id)
            .expect("dependency is listed")
            .status
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detection_uses_the_injected_finder() {
        let fonts = temp_dir("fonts-empty");
        let finder = |name: &str| match name {
            "wine" | "ffmpeg" => Some(PathBuf::from("/usr/bin").join(name)),
            _ => None,
        };

        let dependencies = detect_with(&finder, &fonts);

        assert_eq!(status_of(&dependencies, "wine"), DepStatus::Installed);
        assert_eq!(status_of(&dependencies, "ffmpeg"), DepStatus::Installed);
        assert_eq!(status_of(&dependencies, "winetricks"), DepStatus::Missing);
        assert_eq!(status_of(&dependencies, "yabridge"), DepStatus::Missing);
        assert_eq!(status_of(&dependencies, "yabridgectl"), DepStatus::Missing);
        assert_eq!(status_of(&dependencies, "rubberband"), DepStatus::Missing);
        assert_eq!(status_of(&dependencies, "lilv"), DepStatus::Missing);
        assert_eq!(status_of(&dependencies, "corefonts"), DepStatus::Missing);

        let _ = std::fs::remove_dir_all(&fonts);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn installed_yabridge_runtime_is_detected_without_yabridgectl() {
        // Current Arch ships the bridge libraries in `yabridge` and the
        // management CLI in a separate `yabridgectl` package.
        let fonts = temp_dir("fonts-yabridge-runtime");
        let finder = |name: &str| match name {
            "yabridge-host.exe.so" => Some(PathBuf::from("/usr/bin/yabridge-host.exe.so")),
            _ => None,
        };

        let dependencies = detect_with(&finder, &fonts);

        assert_eq!(status_of(&dependencies, "yabridge"), DepStatus::Installed);
        assert_eq!(status_of(&dependencies, "yabridgectl"), DepStatus::Missing);

        let _ = std::fs::remove_dir_all(&fonts);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn libraries_count_as_installed_runtimes() {
        let fonts = temp_dir("fonts-libs");
        let finder = |name: &str| match name {
            "libavcodec.so" => Some(PathBuf::from("/usr/lib/libavcodec.so.61")),
            "librubberband.so" => Some(PathBuf::from("/usr/lib/librubberband.so.2")),
            "liblilv-0.so" => Some(PathBuf::from("/usr/lib/liblilv-0.so.0")),
            _ => None,
        };

        let dependencies = detect_with(&finder, &fonts);

        assert_eq!(status_of(&dependencies, "ffmpeg"), DepStatus::Installed);
        assert_eq!(status_of(&dependencies, "rubberband"), DepStatus::Installed);
        assert_eq!(status_of(&dependencies, "lilv"), DepStatus::Installed);

        let _ = std::fs::remove_dir_all(&fonts);
    }

    #[test]
    fn fonts_status_counts_ttf_files() {
        let fonts = temp_dir("fonts-count");
        std::fs::write(fonts.join("arial.ttf"), b"").unwrap();
        std::fs::write(fonts.join("ARIAL2.TTF"), b"").unwrap();
        std::fs::write(fonts.join("wine.otf"), b"").unwrap();
        std::fs::write(fonts.join("LEEME.txt"), b"").unwrap();

        assert_eq!(count_windows_fonts(&fonts).unwrap(), 2);
        assert_eq!(fonts_status(&fonts), DepStatus::Missing);

        for index in 0..MIN_WINDOWS_FONTS {
            std::fs::write(fonts.join(format!("core{index}.ttf")), b"").unwrap();
        }

        assert_eq!(count_windows_fonts(&fonts).unwrap(), 2 + MIN_WINDOWS_FONTS);
        assert_eq!(fonts_status(&fonts), DepStatus::Installed);

        let _ = std::fs::remove_dir_all(&fonts);
    }

    #[test]
    fn missing_font_directory_is_reported_as_missing() {
        let root = temp_dir("fonts-prefix");
        let missing = root.join("prefix/drive_c/windows/Fonts");

        assert_eq!(fonts_status(&missing), DepStatus::Missing);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_groups_pacman_and_omits_installed_and_unknown() {
        let dependencies = vec![
            dependency("wine", DepKind::Pacman("wine"), DepStatus::Missing),
            dependency(
                "winetricks",
                DepKind::Pacman("winetricks"),
                DepStatus::Installed,
            ),
            dependency("yabridge", DepKind::Pacman("yabridge"), DepStatus::Missing),
            dependency("ffmpeg", DepKind::Pacman("ffmpeg"), DepStatus::Installed),
            dependency("lilv", DepKind::Pacman("lilv"), DepStatus::Unknown),
            dependency("lilv-dup", DepKind::Pacman("yabridge"), DepStatus::Missing),
            dependency(
                "corefonts",
                DepKind::Winetricks(WINETRICKS_FONTS_VERB),
                DepStatus::Missing,
            ),
        ];

        let plan = build_install_plan(&dependencies);

        assert_eq!(plan.len(), 2);
        assert_eq!(
            plan[0].kind,
            InstallStepKind::Pacman {
                packages: vec!["wine", "yabridge"]
            }
        );
        assert_eq!(
            plan[1].kind,
            InstallStepKind::Winetricks {
                verb: WINETRICKS_FONTS_VERB
            }
        );
    }

    #[test]
    fn plan_installs_yabridgectl_when_only_the_cli_is_missing() {
        let dependencies = vec![
            dependency(
                "yabridge",
                DepKind::Pacman("yabridge"),
                DepStatus::Installed,
            ),
            dependency(
                "yabridgectl",
                DepKind::Pacman("yabridgectl"),
                DepStatus::Missing,
            ),
        ];

        let plan = build_install_plan(&dependencies);

        assert_eq!(plan.len(), 1);
        assert_eq!(
            plan[0].kind,
            InstallStepKind::Pacman {
                packages: vec!["yabridgectl"]
            }
        );
    }

    #[test]
    fn plan_is_empty_when_everything_is_installed() {
        let dependencies = vec![
            dependency("wine", DepKind::Pacman("wine"), DepStatus::Installed),
            dependency(
                "corefonts",
                DepKind::Winetricks(WINETRICKS_FONTS_VERB),
                DepStatus::Installed,
            ),
        ];

        assert!(build_install_plan(&dependencies).is_empty());
    }

    #[test]
    fn manual_commands_include_both_kinds() {
        let dependencies = vec![
            dependency("wine", DepKind::Pacman("wine"), DepStatus::Missing),
            dependency(
                "corefonts",
                DepKind::Winetricks(WINETRICKS_FONTS_VERB),
                DepStatus::Missing,
            ),
        ];

        let prefix = Path::new("/home/daniel/.wine-vst");
        let commands = manual_commands(&dependencies, prefix);

        assert!(commands.contains("sudo pacman -S --needed --noconfirm wine"));
        let winetricks = format!("WINEPREFIX={} winetricks -q corefonts", prefix.display());
        assert!(commands.contains(&winetricks), "unexpected: {commands}");
    }

    #[test]
    fn wizard_stays_hidden_when_setup_was_dismissed() {
        let missing = vec![dependency(
            "wine",
            DepKind::Pacman("wine"),
            DepStatus::Missing,
        )];
        let installed = vec![dependency(
            "wine",
            DepKind::Pacman("wine"),
            DepStatus::Installed,
        )];

        assert!(should_show_automatically(false, &missing));
        assert!(!should_show_automatically(true, &missing));
        assert!(!should_show_automatically(false, &installed));
    }

    #[test]
    fn pacman_availability_comes_from_the_finder() {
        let with_pacman = |name: &str| (name == "pacman").then(|| PathBuf::from("/usr/bin/pacman"));
        let without_pacman = |_name: &str| None;

        assert!(pacman_available_with(&with_pacman));
        assert!(!pacman_available_with(&without_pacman));
    }
}
