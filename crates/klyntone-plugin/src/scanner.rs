use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use klyntone_core::PluginFormat;
use walkdir::WalkDir;

use crate::info::PluginInfo;
use crate::paths::{
    Platform, PluginPaths, current_platform, lv2_supported, standard_paths, vst2_extension,
    vst3_arch_dir, vst3_library_extension,
};

/// Platform-specific discovery constants, resolved once at compile time.
const PLATFORM: Platform = current_platform();
const VST3_ARCH_DIR: &str = vst3_arch_dir(PLATFORM);
const VST2_EXT: &str = vst2_extension(PLATFORM);
const VST3_LIB_EXT: &str = vst3_library_extension(PLATFORM);
const LV2_SUPPORTED: bool = lv2_supported(PLATFORM);

/// Hint words that strongly suggest an instrument.
///
/// Discovery only has the bundle name available (loading metadata would
/// execute plugin code), so instrument detection is deliberately
/// conservative.  Plugins without a clear hint are reported as effects.
const INSTRUMENT_HINTS: &[&str] = &[
    "synth",
    "instrument",
    "sampler",
    "orchestra",
    "zebra",
    "zebralette",
    "labs",
    "serenity",
    "sine player",
    "moduless",
    "pyrite",
    "piano",
    "keys",
    "drum",
    "percussion",
    "fracture",
    "noctyra",
];

/// Discovers plugins in a set of directories without loading plugin code.
#[derive(Debug, Clone)]
pub struct PluginScanner {
    pub paths: PluginPaths,
}

impl PluginScanner {
    /// Create a scanner using [`standard_paths`].
    pub fn new() -> Self {
        Self {
            paths: standard_paths(),
        }
    }

    /// Create a scanner using explicitly supplied directories.
    pub fn with_paths(paths: PluginPaths) -> Self {
        Self { paths }
    }

    /// Scan every configured directory and return deduplicated, sorted
    /// metadata.
    pub fn scan(&self) -> Vec<PluginInfo> {
        let mut plugins = Vec::new();

        for directory in &self.paths.vst2 {
            collect_vst2(directory, &mut plugins);
        }
        for directory in &self.paths.vst3 {
            collect_vst3(directory, &mut plugins);
        }
        for directory in &self.paths.clap {
            collect_clap(directory, &mut plugins);
        }
        if LV2_SUPPORTED {
            for directory in &self.paths.lv2 {
                collect_lv2(directory, &mut plugins);
            }
        }

        // The same bundle can be reachable through overlapping roots (for
        // example a yabridge directory and its parent).  Canonical paths make
        // the deduplication independent of which root discovered it first.
        let mut seen = HashSet::with_capacity(plugins.len());
        plugins.retain(|plugin| seen.insert(plugin.id.clone()));

        plugins.sort_by_cached_key(|plugin| (plugin.name.to_lowercase(), plugin.path.clone()));

        tracing::debug!(count = plugins.len(), "plugin scan complete");
        plugins
    }
}

impl Default for PluginScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// Inspect a single plugin bundle or shared library.
///
/// Returns `None` when the path does not look like a supported plugin.  VST3
/// bundles must contain a binary under `Contents/<arch>/` for the current
/// platform (`Contents/x86_64-linux/*.so` on Linux,
/// `Contents/x86_64-win/*.vst3` on Windows).
pub fn scan_one(path: &Path) -> Option<PluginInfo> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();

    match extension.as_str() {
        "vst3" if is_dir(path) => vst3_info(path),
        "clap" if is_file(path) => Some(clap_info(path)),
        "lv2" if LV2_SUPPORTED && is_dir(path) && is_lv2_bundle(path) => Some(lv2_info(path)),
        _ if extension == VST2_EXT && is_file(path) => Some(vst2_info(path)),
        _ => None,
    }
}

fn collect_vst2(directory: &Path, out: &mut Vec<PluginInfo>) {
    visit_plugin_dir(directory, |path| {
        if has_extension(path, VST2_EXT) && is_file(path) {
            out.push(vst2_info(path));
        }
    });
}

fn collect_vst3(directory: &Path, out: &mut Vec<PluginInfo>) {
    visit_plugin_dir(directory, |path| {
        if has_extension(path, "vst3")
            && is_dir(path)
            && let Some(info) = vst3_info(path)
        {
            out.push(info);
        }
    });
}

fn collect_clap(directory: &Path, out: &mut Vec<PluginInfo>) {
    visit_plugin_dir(directory, |path| {
        if has_extension(path, "clap") && is_file(path) {
            out.push(clap_info(path));
        }
    });
}

fn collect_lv2(directory: &Path, out: &mut Vec<PluginInfo>) {
    visit_plugin_dir(directory, |path| {
        if has_extension(path, "lv2") && is_dir(path) && is_lv2_bundle(path) {
            out.push(lv2_info(path));
        }
    });
}

/// LV2 specification bundles (atom, midi, options, ...) are directories with a
/// manifest but no plugin binary. Only bundles that contain a shared object are
/// actual plugins.
///
/// LV2 is only scanned on Linux, where [`VST2_EXT`] is `so`.
fn is_lv2_bundle(path: &Path) -> bool {
    WalkDir::new(path)
        .max_depth(2)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .any(|entry| entry.file_type().is_file() && has_extension(entry.path(), VST2_EXT))
}

fn vst2_info(path: &Path) -> PluginInfo {
    let name = display_name(path);
    let (id, path) = canonical_identity(path);

    let is_instrument = name_suggests_instrument(&name);
    PluginInfo {
        id,
        name,
        vendor: None,
        format: PluginFormat::Vst2,
        path,
        is_instrument,
        has_editor: true,
    }
}

fn vst3_info(bundle: &Path) -> Option<PluginInfo> {
    if !vst3_has_library(bundle) {
        tracing::debug!(
            path = %bundle.display(),
            arch = VST3_ARCH_DIR,
            "ignoring VST3 bundle without a library for this platform"
        );
        return None;
    }

    let name = display_name(bundle);
    let is_instrument = name_suggests_instrument(&name);
    let (id, path) = canonical_identity(bundle);

    Some(PluginInfo {
        id,
        name,
        vendor: None,
        format: PluginFormat::Vst3,
        path,
        is_instrument,
        has_editor: true,
    })
}

fn clap_info(path: &Path) -> PluginInfo {
    let name = display_name(path);
    let (id, path) = canonical_identity(path);

    PluginInfo {
        id,
        name,
        vendor: None,
        format: PluginFormat::Clap,
        path,
        is_instrument: false,
        has_editor: false,
    }
}

fn lv2_info(bundle: &Path) -> PluginInfo {
    let name = display_name(bundle);
    let (id, path) = canonical_identity(bundle);

    PluginInfo {
        id,
        name,
        vendor: None,
        format: PluginFormat::Lv2,
        path,
        is_instrument: false,
        has_editor: false,
    }
}

/// Walk only the immediate children of a plugin root.
///
/// Plugin roots are shallow by definition (a `.vst3` bundle is itself a
/// directory and is not descended into).  Resolving the root first also makes
/// scanning work when a root is a symlink, while `follow_links(false)` keeps
/// symlink cycles from being traversed.
fn visit_plugin_dir(directory: &Path, mut visit: impl FnMut(&Path)) {
    let root = match fs::canonicalize(directory) {
        Ok(root) => root,
        Err(error) => {
            if directory.exists() {
                tracing::warn!(
                    path = %directory.display(),
                    %error,
                    "cannot resolve plugin directory"
                );
            }
            return;
        }
    };

    if !root.is_dir() {
        return;
    }

    tracing::debug!(path = %root.display(), "scanning plugin directory");

    let entries = WalkDir::new(&root)
        .max_depth(1)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| match entry {
            Ok(entry) if entry.depth() > 0 => Some(entry),
            Ok(_) => None,
            Err(error) => {
                tracing::warn!(%error, "failed to read plugin directory entry");
                None
            }
        });

    for entry in entries {
        visit(entry.path());
    }
}

fn vst3_has_library(bundle: &Path) -> bool {
    let library_dir = bundle.join("Contents").join(VST3_ARCH_DIR);
    let Ok(entries) = fs::read_dir(library_dir) else {
        return false;
    };

    entries.filter_map(Result::ok).any(|entry| {
        let path = entry.path();
        has_extension(&path, VST3_LIB_EXT) && is_file(&path)
    })
}

fn has_extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

fn is_dir(path: &Path) -> bool {
    // `fs::metadata` follows symlinks, which is required for yabridge-style
    // symlinked bundles.  It is only used on non-recursive paths.
    fs::metadata(path)
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

fn is_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|metadata| metadata.is_file())
        .unwrap_or(false)
}

fn display_name(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned())
        })
}

fn canonical_identity(path: &Path) -> (String, PathBuf) {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    (canonical.to_string_lossy().into_owned(), canonical)
}

fn name_suggests_instrument(name: &str) -> bool {
    let lower = name.to_lowercase();
    INSTRUMENT_HINTS.iter().any(|hint| lower.contains(hint))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instrument_hints_are_conservative() {
        assert!(name_suggests_instrument("SuperSynth"));
        assert!(name_suggests_instrument("Grand Instrument"));
        assert!(name_suggests_instrument("DrumSampler"));
        assert!(!name_suggests_instrument("Reverb"));
        assert!(!name_suggests_instrument("Compressor"));
        assert!(name_suggests_instrument("BBC Symphony Orchestra"));
        assert!(name_suggests_instrument("Zebralette(x64)"));
        // Klyntone Fracture is a synth; its bundle name has no other hint.
        assert!(name_suggests_instrument("Klyntone Fracture"));
        assert!(name_suggests_instrument("Klyntone Noctyra"));
        assert!(name_suggests_instrument("Klyntone Percussion"));
    }
}
