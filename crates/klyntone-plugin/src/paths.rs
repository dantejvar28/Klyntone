use std::env;
use std::path::PathBuf;

use directories::BaseDirs;

/// Operating system targeted by a build.
///
/// Only Linux and Windows are supported; the target is selected at compile
/// time with `cfg` and never at runtime (see `docs/platform-targets.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
}

/// The platform this binary was compiled for.
#[cfg(windows)]
pub const fn current_platform() -> Platform {
    Platform::Windows
}

#[cfg(not(windows))]
pub const fn current_platform() -> Platform {
    Platform::Linux
}

/// Architecture directory inside a VST3 bundle.
///
/// Linux bundles ship their binary in `Contents/x86_64-linux/`; Windows
/// bundles use `Contents/x86_64-win/`.
pub const fn vst3_arch_dir(platform: Platform) -> &'static str {
    match platform {
        Platform::Linux => "x86_64-linux",
        Platform::Windows => "x86_64-win",
    }
}

/// Shared-library extension used by VST2 plugins.
pub const fn vst2_extension(platform: Platform) -> &'static str {
    match platform {
        Platform::Linux => "so",
        Platform::Windows => "dll",
    }
}

/// Extension of the module inside a VST3 bundle.
///
/// On Linux the bundle binary is `Contents/<arch>/Name.so`; on Windows it is
/// `Contents/<arch>/Name.vst3` (a DLL with the VST3 extension).
pub const fn vst3_library_extension(platform: Platform) -> &'static str {
    match platform {
        Platform::Linux => "so",
        Platform::Windows => "vst3",
    }
}

/// Whether LV2 discovery is enabled for the platform.
///
/// LV2 is hidden on Windows (no plugins, no catalog entries), but the scanner
/// still compiles so the rest of the crate stays portable.
pub const fn lv2_supported(platform: Platform) -> bool {
    matches!(platform, Platform::Linux)
}

/// Directories that are searched for each plugin format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginPaths {
    pub vst2: Vec<PathBuf>,
    pub vst3: Vec<PathBuf>,
    pub clap: Vec<PathBuf>,
    pub lv2: Vec<PathBuf>,
}

/// Standard plugin locations for the platform this binary runs on.
///
/// Equivalent to [`standard_paths_for`] with [`current_platform`].
pub fn standard_paths() -> PluginPaths {
    standard_paths_for(current_platform())
}

/// Standard plugin locations for `platform`.
///
/// This is a pure lookup: the same input always produces the same output for a
/// given process environment. Linux honours `$HOME` and always includes the
/// system-wide `/usr/{local/,}lib` roots. Windows derives its roots from
/// `%CommonProgramFiles%`/`%ProgramFiles%`/`%LOCALAPPDATA%`, omitting any root
/// whose environment variable is missing.
pub fn standard_paths_for(platform: Platform) -> PluginPaths {
    match platform {
        Platform::Linux => linux_paths(),
        Platform::Windows => windows_paths(
            env::var_os("CommonProgramFiles").map(PathBuf::from),
            env::var_os("ProgramFiles").map(PathBuf::from),
            env::var_os("LOCALAPPDATA").map(PathBuf::from),
        ),
    }
}

/// Standard Linux plugin locations, including yabridge directories.
///
/// User directories are derived from `$HOME` (via [`directories::BaseDirs`])
/// and are omitted when no home directory can be determined.  System-wide
/// directories are always present so callers can inspect them even on systems
/// without a regular user profile.
fn linux_paths() -> PluginPaths {
    let home = BaseDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .or_else(|| env::var_os("HOME").map(PathBuf::from));

    let mut paths = PluginPaths::default();

    if let Some(home) = home {
        paths.vst2.push(home.join(".vst"));
        paths.vst2.push(home.join(".vst").join("yabridge"));

        paths.vst3.push(home.join(".vst3"));
        paths.vst3.push(home.join(".vst3").join("yabridge"));

        paths.clap.push(home.join(".clap"));
        paths.clap.push(home.join(".clap").join("yabridge"));

        paths.lv2.push(home.join(".lv2"));
    }

    paths
        .vst2
        .extend(["/usr/lib/vst", "/usr/local/lib/vst"].map(PathBuf::from));
    paths
        .vst3
        .extend(["/usr/lib/vst3", "/usr/local/lib/vst3"].map(PathBuf::from));
    paths
        .clap
        .extend(["/usr/lib/clap", "/usr/local/lib/clap"].map(PathBuf::from));
    paths
        .lv2
        .extend(["/usr/lib/lv2", "/usr/local/lib/lv2"].map(PathBuf::from));

    paths
}

/// Standard Windows plugin locations.
///
/// - VST3: `%CommonProgramFiles%\VST3` (or `%ProgramFiles%\Common Files\VST3`
///   when `%CommonProgramFiles%` is undefined) plus the per-user
///   `%LOCALAPPDATA%\Programs\Common\VST3`.
/// - CLAP: the same roots as VST3 (`...\CLAP`), since Windows hosts keep both
///   formats side by side.
/// - VST2: `%ProgramFiles%\VstPlugins` and
///   `%ProgramFiles%\Steinberg\VstPlugins`.
/// - LV2 and yabridge: not supported on Windows.
///
/// Roots whose environment variable is missing are skipped instead of failing.
fn windows_paths(
    common_program_files: Option<PathBuf>,
    program_files: Option<PathBuf>,
    local_app_data: Option<PathBuf>,
) -> PluginPaths {
    let mut paths = PluginPaths::default();

    let vst3_root = match common_program_files {
        Some(common) => Some(common),
        None => program_files
            .as_ref()
            .map(|program_files| program_files.join("Common Files")),
    };

    if let Some(root) = vst3_root {
        paths.vst3.push(root.join("VST3"));
        paths.clap.push(root.join("CLAP"));
    }

    if let Some(local_app_data) = local_app_data {
        let root = local_app_data.join("Programs").join("Common");
        paths.vst3.push(root.join("VST3"));
        paths.clap.push(root.join("CLAP"));
    }

    if let Some(program_files) = program_files {
        paths.vst2.push(program_files.join("VstPlugins"));
        paths
            .vst2
            .push(program_files.join("Steinberg").join("VstPlugins"));
    }

    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_paths_matches_the_current_platform() {
        assert_eq!(standard_paths(), standard_paths_for(current_platform()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn standard_paths_for_linux_is_identical_to_standard_paths() {
        assert_eq!(standard_paths(), standard_paths_for(Platform::Linux));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn standard_paths_always_include_system_directories() {
        let paths = standard_paths();

        for path in [
            "/usr/lib/vst",
            "/usr/local/lib/vst",
            "/usr/lib/vst3",
            "/usr/local/lib/vst3",
            "/usr/lib/clap",
            "/usr/local/lib/clap",
            "/usr/lib/lv2",
            "/usr/local/lib/lv2",
        ] {
            let path = PathBuf::from(path);
            let found = paths
                .vst2
                .iter()
                .chain(&paths.vst3)
                .chain(&paths.clap)
                .chain(&paths.lv2)
                .any(|candidate| candidate == &path);
            assert!(found, "missing standard path {path:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn standard_paths_include_yabridge_directories_when_home_is_known() {
        if BaseDirs::new().is_none() {
            return;
        }

        let paths = standard_paths();
        let home = BaseDirs::new().unwrap().home_dir().to_path_buf();

        assert!(paths.vst2.contains(&home.join(".vst/yabridge")));
        assert!(paths.vst3.contains(&home.join(".vst3/yabridge")));
        assert!(paths.clap.contains(&home.join(".clap/yabridge")));
        assert!(paths.lv2.contains(&home.join(".lv2")));
    }

    /// Synthetic Windows environment used to exercise the pure layout.
    ///
    /// `PathBuf::join` is used for the expectations so the fixture works on
    /// the Linux CI host as well as on Windows.
    fn windows_paths_fixture() -> PluginPaths {
        windows_paths(
            Some(PathBuf::from(r"C:\Program Files\Common Files")),
            Some(PathBuf::from(r"C:\Program Files")),
            Some(PathBuf::from(r"C:\Users\klyntone\AppData\Local")),
        )
    }

    #[test]
    fn standard_paths_for_windows_includes_windows_directories() {
        let paths = windows_paths_fixture();

        let common = PathBuf::from(r"C:\Program Files\Common Files");
        let local = PathBuf::from(r"C:\Users\klyntone\AppData\Local");

        assert_eq!(
            paths.vst3,
            vec![common.join("VST3"), local.join("Programs/Common/VST3")]
        );
        assert_eq!(
            paths.clap,
            vec![common.join("CLAP"), local.join("Programs/Common/CLAP")]
        );
        assert_eq!(
            paths.vst2,
            vec![
                PathBuf::from(r"C:\Program Files").join("VstPlugins"),
                PathBuf::from(r"C:\Program Files")
                    .join("Steinberg")
                    .join("VstPlugins"),
            ]
        );
        assert!(paths.lv2.is_empty(), "LV2 has no Windows roots");
    }

    #[test]
    fn standard_paths_for_windows_excludes_linux_and_yabridge_paths() {
        // Even when the Windows environment variables are present (they are
        // absent on Linux CI), no Linux or yabridge root may leak in.
        let paths = standard_paths_for(Platform::Windows);

        for path in paths
            .vst2
            .iter()
            .chain(&paths.vst3)
            .chain(&paths.clap)
            .chain(&paths.lv2)
        {
            let text = path.to_string_lossy();
            assert!(!text.contains("/usr/lib"), "unexpected {text}");
            assert!(!text.contains("/usr/local/lib"), "unexpected {text}");
            assert!(!text.contains("yabridge"), "unexpected {text}");
            assert!(
                !text.starts_with('/'),
                "unexpected absolute POSIX path {text}"
            );
        }
    }

    #[test]
    fn windows_paths_fall_back_to_program_files_for_the_common_root() {
        let program_files = PathBuf::from(r"C:\Program Files");
        let paths = windows_paths(None, Some(program_files.clone()), None);

        assert_eq!(
            paths.vst3,
            vec![program_files.join("Common Files").join("VST3")]
        );
        assert_eq!(
            paths.clap,
            vec![program_files.join("Common Files").join("CLAP")]
        );
        assert_eq!(
            paths.vst2,
            vec![
                program_files.join("VstPlugins"),
                program_files.join("Steinberg").join("VstPlugins"),
            ]
        );
        assert!(paths.lv2.is_empty());
    }

    #[test]
    fn windows_paths_omit_roots_when_environment_is_missing() {
        let paths = windows_paths(None, None, None);

        assert!(paths.vst2.is_empty());
        assert!(paths.vst3.is_empty());
        assert!(paths.clap.is_empty());
        assert!(paths.lv2.is_empty());
    }

    #[test]
    fn platform_constants_match_each_target() {
        assert_eq!(vst3_arch_dir(Platform::Linux), "x86_64-linux");
        assert_eq!(vst3_arch_dir(Platform::Windows), "x86_64-win");

        assert_eq!(vst2_extension(Platform::Linux), "so");
        assert_eq!(vst2_extension(Platform::Windows), "dll");

        assert_eq!(vst3_library_extension(Platform::Linux), "so");
        assert_eq!(vst3_library_extension(Platform::Windows), "vst3");
    }

    #[test]
    fn lv2_is_only_supported_on_linux() {
        assert!(lv2_supported(Platform::Linux));
        assert!(!lv2_supported(Platform::Windows));
    }
}
