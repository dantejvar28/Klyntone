use std::path::PathBuf;

use klyntone_i18n::Language;
use klyntone_ui::VideoPanelPosition;
use serde::{Deserialize, Serialize};

use crate::export_settings::ExportSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PianoRollMode {
    #[default]
    Dock,
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BottomDockTab {
    #[default]
    Video,
    Mixer,
    PianoRoll,
    Keyboard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub output_device: Option<String>,
    pub input_device: Option<String>,
    pub input_channels: u16,
    pub input_monitoring: bool,
    pub input_latency_ms: f32,
    pub video_panel: VideoPanelPosition,
    pub video_panel_size: f32,
    pub piano_roll_mode: PianoRollMode,
    pub bottom_dock_tab: BottomDockTab,
    /// Last floating piano-roll size, in logical points.
    pub piano_roll_float_size: [f32; 2],
    /// Last floating piano-roll top-left position, if the user moved it.
    pub piano_roll_float_pos: Option<[f32; 2]>,
    /// Ask Hyprland to keep Klyntone's native plugin editor windows floating.
    pub native_plugin_windows_float: bool,
    pub midi_input_enabled: bool,
    pub midi_input_port: Option<String>,
    pub midi_quantize: f64,
    /// Wine prefix used by yabridge for Windows VSTs.
    pub windows_wine_prefix: Option<PathBuf>,
    /// yabridge/Wine pair (`"5.1.1/11.23"`) for which the user dismissed the
    /// "plugin editors ignore the mouse" warning.
    pub bridge_input_warning_dismissed: Option<String>,
    /// User chose "No volver a mostrar" in the initial dependency wizard.
    pub setup_dismissed: bool,
    /// Last Windows installer (.exe/.msi/.bat) selected for Wine.
    pub last_windows_installer: Option<PathBuf>,
    pub timeline_zoom: f32,
    pub last_project: Option<PathBuf>,
    pub test_tone: bool,
    pub recent_projects: Vec<PathBuf>,
    /// Last options used in the "Exportar audio" dialog.
    pub export: ExportSettings,
    /// Selected interface language (`None` triggers the first-run picker).
    pub language: Option<Language>,
    /// Whether the Klyntone AI workspace is docked permanently inside the DAW.
    pub agent_docked: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            buffer_size: 256,
            output_device: None,
            input_device: None,
            input_channels: 2,
            input_monitoring: false,
            input_latency_ms: 0.0,
            video_panel: VideoPanelPosition::Bottom,
            video_panel_size: 320.0,
            piano_roll_mode: PianoRollMode::Dock,
            bottom_dock_tab: BottomDockTab::Video,
            piano_roll_float_size: [980.0, 620.0],
            piano_roll_float_pos: None,
            native_plugin_windows_float: true,
            midi_input_enabled: false,
            midi_input_port: None,
            midi_quantize: 0.25,
            windows_wine_prefix: None,
            bridge_input_warning_dismissed: None,
            setup_dismissed: false,
            last_windows_installer: None,
            timeline_zoom: 80.0,
            last_project: None,
            test_tone: false,
            recent_projects: Vec::new(),
            export: ExportSettings::default(),
            language: None,
            agent_docked: false,
        }
    }
}

impl Settings {
    pub fn config_dir() -> PathBuf {
        directories::ProjectDirs::from("org", "klyntone", "Klyntone")
            .map(|dirs| dirs.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".klyntone"))
    }

    pub fn path() -> PathBuf {
        Self::config_dir().join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(json) => serde_json::from_str(&json).unwrap_or_else(|error| {
                tracing::warn!(%error, path = %path.display(), "invalid settings, using defaults");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            tracing::warn!(%error, path = %parent.display(), "could not create config dir");
            return;
        }
        let tmp = path.with_extension("json.tmp");
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(error) = std::fs::write(&tmp, json) {
                    tracing::warn!(%error, path = %tmp.display(), "could not write settings");
                    return;
                }
                if let Err(error) = std::fs::rename(&tmp, &path) {
                    tracing::warn!(%error, path = %path.display(), "could not commit settings");
                }
            }
            Err(error) => tracing::warn!(%error, "could not serialize settings"),
        }
    }

    pub fn push_recent(&mut self, path: PathBuf) {
        self.last_project = Some(path.clone());
        self.recent_projects.retain(|p| p != &path);
        self.recent_projects.insert(0, path);
        self.recent_projects.truncate(10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_without_language_defaults_to_none() {
        let json = r#"{
            "sample_rate": 44100,
            "buffer_size": 512,
            "setup_dismissed": true
        }"#;
        let settings: Settings =
            serde_json::from_str(json).expect("legacy settings without language should parse");
        assert_eq!(settings.sample_rate, 44100);
        assert_eq!(settings.buffer_size, 512);
        assert!(settings.setup_dismissed);
        assert_eq!(settings.language, None);
    }

    #[test]
    fn settings_language_deserializes_and_roundtrips() {
        let fr_settings: Settings =
            serde_json::from_str(r#"{"language": "fr"}"#).expect("fr language should parse");
        assert_eq!(fr_settings.language, Some(Language::Fr));

        let zh_settings: Settings =
            serde_json::from_str(r#"{"language": "zh"}"#).expect("zh language should parse");
        assert_eq!(zh_settings.language, Some(Language::Zh));

        let settings = Settings {
            language: Some(Language::Es),
            ..Default::default()
        };
        let serialized = serde_json::to_string(&settings).expect("serialize settings");
        let parsed: Settings = serde_json::from_str(&serialized).expect("roundtrip settings");
        assert_eq!(parsed.language, Some(Language::Es));
    }
}
