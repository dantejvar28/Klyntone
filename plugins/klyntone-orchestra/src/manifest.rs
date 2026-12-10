//! Sonatina Symphonic Orchestra preset manifest.
//!
//! The JSON file at `presets/sonatina.json` is the single source of truth for
//! the orchestra tree, the articulation lists and the SFZ paths. It is embedded
//! with [`include_str!`] so the VST3 bundle is self-contained, but the data
//! itself is never copied into Rust code.
//!
//! SFZ paths inside the manifest are POSIX paths relative to the library root
//! (`source.library_root`). The local library root is resolved in this order:
//!
//! 1. `$KLYNTONE_ORCHESTRA_ROOT` (may point at the SSO checkout *or* directly at
//!    the `Sonatina Symphonic Orchestra` directory),
//! 2. On Windows: `%APPDATA%\klyntone\orchestra\sonatina`, then
//!    `%LOCALAPPDATA%\klyntone\orchestra\sonatina`,
//! 3. On Unix: `$XDG_DATA_HOME/klyntone/orchestra/sonatina`, then
//!    `~/.local/share/klyntone/orchestra/sonatina`.
//!
//! When none of those exists the plugin starts in silence and the editor shows
//! "Sonatina no instalada".

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The manifest embedded at build time.
pub const EMBEDDED_MANIFEST: &str = include_str!("../presets/sonatina.json");

/// Environment variable overriding the library root.
pub const ROOT_ENV: &str = "KLYNTONE_ORCHESTRA_ROOT";

/// Default library root below `$XDG_DATA_HOME` / `~/.local/share`.
pub const DEFAULT_SUBPATH: &str = "klyntone/orchestra/sonatina";

/// A parsed `sonatina.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub version: u32,
    pub source: Source,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub instruments: Vec<Instrument>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    #[serde(default = "default_library_root_name")]
    pub library_root: String,
}

fn default_library_root_name() -> String {
    "Sonatina Symphonic Orchestra".to_owned()
}

#[derive(Debug, Clone, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub instrument_count: u32,
    #[serde(default)]
    pub articulation_count: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Instrument {
    pub id: String,
    pub name: String,
    pub group: String,
    #[serde(default)]
    pub subgroup: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub sfz: String,
    #[serde(default)]
    pub keyswitched: bool,
    #[serde(default)]
    pub keyswitch_range: Option<KeyswitchRange>,
    #[serde(default)]
    pub controls: Vec<Control>,
    #[serde(default)]
    pub articulations: Vec<Articulation>,
    #[serde(default)]
    pub articulation_count: u32,
    #[serde(default)]
    pub sample_refs_total: u32,
    #[serde(default)]
    pub counterpart_id: Option<String>,
    #[serde(default)]
    pub license_note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Control {
    #[serde(default)]
    pub cc: i32,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct KeyswitchRange {
    #[serde(default)]
    pub lokey_midi: i32,
    #[serde(default)]
    pub hikey_midi: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Articulation {
    pub name: String,
    #[serde(default)]
    pub keyswitch: Option<Keyswitch>,
    #[serde(default)]
    pub sfz: Vec<String>,
    #[serde(default)]
    pub sample_refs: u32,
    #[serde(default)]
    pub range: Option<NoteRange>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct NoteRange {
    #[serde(default)]
    pub lokey: Option<i32>,
    #[serde(default)]
    pub hikey: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Keyswitch {
    /// Raw `sw_last` token: usually a note name such as `c2`.
    #[serde(default)]
    pub note: Option<serde_json::Value>,
    #[serde(default)]
    pub note_midi: Option<i32>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub range: Option<KeyswitchRange>,
}

impl Keyswitch {
    /// MIDI note number of the keyswitch, if the manifest has one.
    pub fn midi(&self) -> Option<u8> {
        self.note_midi
            .or_else(|| self.range.map(|r| r.lokey_midi))
            .and_then(|n| u8::try_from(n).ok())
    }

    /// Human readable note name (`C2`) using the C4 = 60 convention.
    pub fn note_name(&self) -> Option<String> {
        self.midi().map(note_name)
    }
}

impl Manifest {
    /// Parses the embedded manifest.
    pub fn embedded() -> Result<Self, serde_json::Error> {
        serde_json::from_str(EMBEDDED_MANIFEST)
    }

    /// An empty manifest used when parsing (or the UI) is unavailable.
    pub fn empty() -> Self {
        Self {
            schema: String::new(),
            version: 0,
            source: Source {
                library_root: default_library_root_name(),
            },
            groups: Vec::new(),
            instruments: Vec::new(),
        }
    }

    pub fn instrument(&self, index: usize) -> Option<&Instrument> {
        self.instruments.get(index)
    }

    pub fn articulation(&self, instrument: usize, articulation: usize) -> Option<&Articulation> {
        self.instruments
            .get(instrument)?
            .articulations
            .get(articulation)
    }

    /// Instruments belonging to a group, in manifest order.
    pub fn instruments_in_group(&self, group: &str) -> impl Iterator<Item = (usize, &Instrument)> {
        self.instruments
            .iter()
            .enumerate()
            .filter(move |(_, instrument)| instrument.group == group)
    }

    /// The local directory that contains the SFZ files.
    ///
    /// `$KLYNTONE_ORCHESTRA_ROOT` may point at a full SSO checkout (the parent of
    /// `source.library_root`) or directly at the library folder itself. Both
    /// layouts are accepted.
    pub fn library_root(&self) -> Option<PathBuf> {
        let root = locate_library_root()?;
        let with_library = root.join(&self.source.library_root);
        if with_library.is_dir() {
            Some(with_library)
        } else {
            Some(root)
        }
    }

    /// Resolves a manifest-relative POSIX path against the local library root.
    pub fn resolve_path(&self, relative: &str) -> Option<PathBuf> {
        let root = locate_library_root()?;
        let candidates = [
            root.join(&self.source.library_root).join(relative),
            root.join(relative),
        ];
        candidates.into_iter().find(|path| path.is_file())
    }

    /// The SFZ used when an articulation is selected.
    ///
    /// The articulation's own SFZ list wins; if those files are missing, the
    /// instrument's primary (keyswitch master) SFZ is used as a fallback.
    pub fn articulation_sfz(&self, instrument: usize, articulation: usize) -> Option<PathBuf> {
        let instrument = self.instrument(instrument)?;
        if let Some(articulation) = instrument.articulations.get(articulation) {
            for relative in &articulation.sfz {
                if let Some(path) = self.resolve_path(relative) {
                    return Some(path);
                }
            }
        }
        if !instrument.sfz.is_empty() {
            return self.resolve_path(&instrument.sfz);
        }
        None
    }

    /// First SFZ that exists locally, used to decide whether the library is
    /// actually installed (the directory may exist but be empty).
    pub fn first_available_sfz(&self) -> Option<PathBuf> {
        self.instruments
            .iter()
            .flat_map(|instrument| instrument.articulations.iter())
            .flat_map(|articulation| articulation.sfz.iter())
            .find_map(|relative| self.resolve_path(relative))
            .or_else(|| {
                self.instruments
                    .iter()
                    .find_map(|instrument| self.resolve_path(&instrument.sfz))
            })
    }

    /// True when at least one SFZ referenced by the manifest exists locally.
    pub fn is_installed(&self) -> bool {
        self.first_available_sfz().is_some()
    }
}

fn append_subpath(base: &Path) -> PathBuf {
    DEFAULT_SUBPATH
        .split('/')
        .fold(base.to_path_buf(), |path, segment| path.join(segment))
}

#[cfg(any(test, target_os = "windows"))]
fn candidate_roots_windows(
    env_root: Option<&OsStr>,
    appdata: Option<&OsStr>,
    local_appdata: Option<&OsStr>,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = env_root.filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(root));
    }
    if let Some(appdata) = appdata.filter(|v| !v.is_empty()) {
        roots.push(append_subpath(Path::new(appdata)));
    }
    if let Some(local_appdata) = local_appdata.filter(|v| !v.is_empty()) {
        let candidate = append_subpath(Path::new(local_appdata));
        if !roots.contains(&candidate) {
            roots.push(candidate);
        }
    }
    roots
}

#[cfg(any(test, not(target_os = "windows")))]
fn candidate_roots_unix(
    env_root: Option<&OsStr>,
    xdg_data_home: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = env_root.filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(root));
    }
    if let Some(data_home) = xdg_data_home.filter(|v| !v.is_empty()) {
        roots.push(append_subpath(Path::new(data_home)));
    }
    if let Some(home) = home.filter(|v| !v.is_empty()) {
        roots.push(append_subpath(&Path::new(home).join(".local/share")));
    }
    roots
}

/// Resolves the base directory from the environment, without checking that the
/// manifest's `library_root` subdirectory exists.
pub fn locate_library_root() -> Option<PathBuf> {
    candidate_roots().into_iter().find(|path| path.is_dir())
}

/// All candidate roots, for the editor's "not installed" hint.
pub fn candidate_roots() -> Vec<PathBuf> {
    let env_root = std::env::var_os(ROOT_ENV);

    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var_os("APPDATA");
        let local_appdata = std::env::var_os("LOCALAPPDATA");
        candidate_roots_windows(
            env_root.as_deref(),
            appdata.as_deref(),
            local_appdata.as_deref(),
        )
    }

    #[cfg(not(target_os = "windows"))]
    {
        let xdg_data_home = std::env::var_os("XDG_DATA_HOME");
        let home = std::env::var_os("HOME");
        candidate_roots_unix(
            env_root.as_deref(),
            xdg_data_home.as_deref(),
            home.as_deref(),
        )
    }
}

/// Formats a MIDI note with the SFZ `C4 = 60` convention.
pub fn note_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let octave = note as i32 / 12 - 1;
    format!("{}{}", NAMES[note as usize % 12], octave)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_parses() {
        let manifest = Manifest::embedded().expect("embedded sonatina.json must parse");
        assert_eq!(manifest.schema, "klyntone-orchestra/sonatina-presets");
        assert_eq!(manifest.version, 1);
        assert_eq!(manifest.groups.len(), 7);
        assert_eq!(manifest.instruments.len(), 110);
        assert_eq!(
            manifest
                .instruments
                .iter()
                .map(|instrument| instrument.articulation_count as usize)
                .sum::<usize>(),
            518
        );
    }

    #[test]
    fn first_violin_keyswitches_are_correct() {
        let manifest = Manifest::embedded().unwrap();
        let instrument = manifest
            .instruments
            .iter()
            .find(|instrument| instrument.id == "strings.1st-violins.notation")
            .expect("1st violins notation instrument");

        assert!(instrument.keyswitched);
        let expected = [
            ("Sustain", 36),
            ("Legato", 37),
            ("Marcato", 38),
            ("Staccato", 40),
            ("Pizzicato", 41),
            ("Col Legno", 42),
            ("Tremolo", 43),
            ("Harmonics", 45),
        ];
        assert_eq!(instrument.articulations.len(), expected.len());
        for (articulation, (name, midi)) in instrument.articulations.iter().zip(expected) {
            assert_eq!(articulation.name, name);
            let keyswitch = articulation.keyswitch.as_ref().expect("keyswitch");
            assert_eq!(keyswitch.midi(), Some(midi));
            assert_eq!(keyswitch.note_name(), Some(note_name(midi)));
        }

        assert_eq!(note_name(36), "C2");
        assert_eq!(note_name(60), "C4");
    }

    #[test]
    fn resolves_at_least_one_path_when_library_is_present() {
        let manifest = Manifest::embedded().unwrap();
        match manifest.library_root() {
            Some(root) => {
                let first = manifest
                    .instruments
                    .first()
                    .and_then(|instrument| instrument.articulations.first())
                    .and_then(|articulation| articulation.sfz.first())
                    .expect("at least one articulation");
                let resolved = manifest
                    .resolve_path(first)
                    .unwrap_or_else(|| panic!("could not resolve {first:?} under {root:?}"));
                assert!(resolved.is_file(), "{} is not a file", resolved.display());
                eprintln!("resolved {first:?} -> {}", resolved.display());
            }
            None => {
                eprintln!(
                    "Sonatina library not installed; set {ROOT_ENV} to exercise path resolution"
                );
            }
        }
    }

    #[test]
    fn candidate_roots_unix_preserves_resolution_order() {
        let roots = candidate_roots_unix(
            Some(OsStr::new("/custom/sso")),
            Some(OsStr::new("/xdg/data")),
            Some(OsStr::new("/home/alice")),
        );
        assert_eq!(
            roots,
            vec![
                PathBuf::from("/custom/sso"),
                PathBuf::from("/xdg/data/klyntone/orchestra/sonatina"),
                PathBuf::from("/home/alice/.local/share/klyntone/orchestra/sonatina"),
            ]
        );
    }

    #[test]
    fn candidate_roots_windows_uses_appdata_then_localappdata() {
        let roots = candidate_roots_windows(
            Some(OsStr::new(r"D:\SSO")),
            Some(OsStr::new(r"C:\Users\Alice\AppData\Roaming")),
            Some(OsStr::new(r"C:\Users\Alice\AppData\Local")),
        );
        assert_eq!(
            roots,
            vec![
                PathBuf::from(r"D:\SSO"),
                append_subpath(Path::new(r"C:\Users\Alice\AppData\Roaming")),
                append_subpath(Path::new(r"C:\Users\Alice\AppData\Local")),
            ]
        );

        let empty_filtered = candidate_roots_windows(Some(OsStr::new("")), None, None);
        assert!(empty_filtered.is_empty());
    }
}
