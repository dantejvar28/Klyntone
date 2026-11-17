use std::path::PathBuf;

use directories::BaseDirs;

/// Directories that are searched for each plugin format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginPaths {
    pub vst2: Vec<PathBuf>,
    pub vst3: Vec<PathBuf>,
    pub clap: Vec<PathBuf>,
    pub lv2: Vec<PathBuf>,
}

/// Standard Linux plugin locations, including yabridge directories.
///
/// User directories are derived from `$HOME` (via [`directories::BaseDirs`])
/// and are omitted when no home directory can be determined.  System-wide
/// directories are always present so callers can inspect them even on systems
/// without a regular user profile.
pub fn standard_paths() -> PluginPaths {
    let home = BaseDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
