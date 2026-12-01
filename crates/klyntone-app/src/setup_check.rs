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
use std::process::{Command, Output};
use std::sync::mpsc::Sender;

/// winetricks verb that installs Arial, Times New Roman, Courier New, etc.
pub const WINETRICKS_FONTS_VERB: &str = "corefonts";

/// Wine ships a few helper fonts in a fresh prefix, so one or two `.ttf`
/// files do not mean the Microsoft core fonts are installed.
pub const MIN_WINDOWS_FONTS: usize = 8;

/// Cap for the installer output kept for the UI.
const MAX_OUTPUT_CHARS: usize = 2_048;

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
            Self::Installed => "OK",
            Self::Missing => "Falta",
            Self::Unknown => "No se pudo comprobar",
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

struct DepSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    kind: DepKind,
}

const SPECS: &[DepSpec] = &[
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

/// Detects every dependency using the real process environment.
pub fn detect(wine_prefix: &Path) -> Vec<Dependency> {
    detect_with(&find_token, &fonts_dir(wine_prefix))
}

/// Pure detection entry point: `find` resolves a command or library token and
/// `fonts_dir` is the prefix font folder.  Tests supply both explicitly.
pub fn detect_with(find: &dyn Fn(&str) -> Option<PathBuf>, fonts_dir: &Path) -> Vec<Dependency> {
    SPECS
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
    find_token("pacman").is_some()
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
                format!("sudo pacman -S --needed --noconfirm {}", packages.join(" "))
            }
            InstallStepKind::Winetricks { verb } => {
                format!("WINEPREFIX={} winetricks -q {verb}", wine_prefix.display())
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
        steps.push(InstallStep {
            title: format!("Paquetes del sistema ({})", packages.join(", ")),
            kind: InstallStepKind::Pacman { packages },
        });
    }
    for verb in verbs {
        steps.push(InstallStep {
            title: format!("Componente de Windows: {verb}"),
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
        InstallStepKind::Pacman { packages } => {
            let mut command = Command::new("pkexec");
            command
                .args(["pacman", "-S", "--needed", "--noconfirm"])
                .args(packages);
            run_captured(command, step.command_line(wine_prefix))
        }
        InstallStepKind::Winetricks { verb } => {
            let mut command = Command::new("winetricks");
            command.args(["-q", verb]).env("WINEPREFIX", wine_prefix);
            run_captured(command, step.command_line(wine_prefix))
        }
    }
}

fn run_captured(mut command: Command, manual: String) -> Result<String, String> {
    match command.output() {
        Ok(output) if output.status.success() => Ok(success_text(&output)),
        Ok(output) => Err(format!(
            "Falló (código {}). Ejecutá a mano:\n{manual}\n{}",
            output.status.code().unwrap_or(-1),
            captured_text(&output)
        )),
        Err(error) => Err(format!(
            "No se pudo ejecutar: {error}. Ejecutá a mano:\n{manual}"
        )),
    }
}

fn success_text(output: &Output) -> String {
    let text = captured_text(output);
    if text.is_empty() {
        "Listo.".to_string()
    } else {
        format!("Listo.\n{text}")
    }
}

fn captured_text(output: &Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let text = text.trim();
    let skip = text.chars().count().saturating_sub(MAX_OUTPUT_CHARS);
    text.chars().skip(skip).collect()
}

/// Finds a command in `PATH` or, for library tokens (`lib*.so`), a runtime
/// file in the usual library directories.
fn find_token(name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH")
        && let Some(found) = std::env::split_paths(&path)
            .map(|directory| directory.join(name))
            .find(|candidate| candidate.is_file())
    {
        return Some(found);
    }
    if name.starts_with("lib") || name.contains(".so") {
        return find_library(name);
    }
    None
}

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

#[cfg(test)]
mod tests {
    use super::*;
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

        let commands = manual_commands(&dependencies, Path::new("/home/daniel/.wine-vst"));

        assert!(commands.contains("sudo pacman -S --needed --noconfirm wine"));
        assert!(commands.contains("WINEPREFIX=/home/daniel/.wine-vst winetricks -q corefonts"));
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
