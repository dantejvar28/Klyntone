//! Provider configuration, approval modes, musical presets, and persistence.

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AgentError, AgentResult};

const DEFAULT_MAX_TOOL_ROUNDS: usize = 16;

/// Supported AI backend transport / protocol kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAiCompatible,
    Anthropic,
    Gemini,
    Ollama,
    Acp,
}

/// Model descriptor returned by [`crate::backend::AgentBackend::list_models`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
}

/// Configuration for a single AI provider or local ACP agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub base_url: Option<String>,
    pub default_model: String,
    pub models: Vec<String>,
    pub acp_command: Option<String>,
    pub acp_args: Vec<String>,
    #[serde(default)]
    pub login_command: Option<String>,
    #[serde(default)]
    pub login_args: Vec<String>,
    pub requires_api_key: bool,
}

impl ProviderConfig {
    /// Returns the built-in presets for all supported providers.
    pub fn presets() -> Vec<Self> {
        vec![
            Self::openai(),
            Self::anthropic(),
            Self::gemini(),
            Self::openrouter(),
            Self::ollama(),
            Self::antigravity_acp(),
            Self::opencode_acp(),
            Self::claude_code_acp(),
            Self::codex_acp(),
            Self::gemini_acp(),
        ]
    }

    pub fn openai() -> Self {
        Self {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: Some("https://api.openai.com/v1".to_string()),
            default_model: "gpt-4o".to_string(),
            models: vec![
                "gpt-4o".to_string(),
                "gpt-4.1".to_string(),
                "o3-mini".to_string(),
            ],
            acp_command: None,
            acp_args: Vec::new(),
            login_command: None,
            login_args: Vec::new(),
            requires_api_key: true,
        }
    }

    pub fn anthropic() -> Self {
        Self {
            id: "anthropic".to_string(),
            name: "Anthropic".to_string(),
            kind: ProviderKind::Anthropic,
            base_url: Some("https://api.anthropic.com".to_string()),
            default_model: "claude-sonnet-4-20250514".to_string(),
            models: vec![
                "claude-sonnet-4-20250514".to_string(),
                "claude-3-7-sonnet-latest".to_string(),
                "claude-3-5-haiku-latest".to_string(),
            ],
            acp_command: None,
            acp_args: Vec::new(),
            login_command: None,
            login_args: Vec::new(),
            requires_api_key: true,
        }
    }

    pub fn gemini() -> Self {
        Self {
            id: "gemini".to_string(),
            name: "Google Gemini".to_string(),
            kind: ProviderKind::Gemini,
            base_url: Some("https://generativelanguage.googleapis.com".to_string()),
            default_model: "gemini-2.5-flash".to_string(),
            models: vec!["gemini-2.5-flash".to_string(), "gemini-2.5-pro".to_string()],
            acp_command: None,
            acp_args: Vec::new(),
            login_command: None,
            login_args: Vec::new(),
            requires_api_key: true,
        }
    }

    pub fn openrouter() -> Self {
        Self {
            id: "openrouter".to_string(),
            name: "OpenRouter".to_string(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: Some("https://openrouter.ai/api/v1".to_string()),
            default_model: "anthropic/claude-sonnet-4".to_string(),
            models: vec![
                "anthropic/claude-sonnet-4".to_string(),
                "openai/gpt-4o".to_string(),
                "google/gemini-2.5-flash".to_string(),
            ],
            acp_command: None,
            acp_args: Vec::new(),
            login_command: None,
            login_args: Vec::new(),
            requires_api_key: true,
        }
    }

    pub fn ollama() -> Self {
        Self {
            id: "ollama".to_string(),
            name: "Ollama (local)".to_string(),
            kind: ProviderKind::Ollama,
            base_url: Some("http://127.0.0.1:11434".to_string()),
            default_model: "llama3.2".to_string(),
            models: vec!["llama3.2".to_string(), "qwen2.5:14b".to_string()],
            acp_command: None,
            acp_args: Vec::new(),
            login_command: None,
            login_args: Vec::new(),
            requires_api_key: false,
        }
    }

    pub fn antigravity_acp() -> Self {
        Self {
            id: "antigravity_acp".to_string(),
            name: "Antigravity (ACP)".to_string(),
            kind: ProviderKind::Acp,
            base_url: None,
            default_model: "default".to_string(),
            models: vec!["default".to_string()],
            acp_command: Some("agy".to_string()),
            acp_args: vec!["acp".to_string()],
            login_command: Some("agy".to_string()),
            login_args: vec!["login".to_string()],
            requires_api_key: false,
        }
    }

    pub fn opencode_acp() -> Self {
        Self {
            id: "opencode_acp".to_string(),
            name: "OpenCode (ACP)".to_string(),
            kind: ProviderKind::Acp,
            base_url: None,
            default_model: "default".to_string(),
            models: vec!["default".to_string()],
            acp_command: Some("opencode".to_string()),
            acp_args: vec!["acp".to_string()],
            login_command: Some("opencode".to_string()),
            login_args: vec!["auth".to_string(), "login".to_string()],
            requires_api_key: false,
        }
    }

    pub fn claude_code_acp() -> Self {
        Self {
            id: "claude_code_acp".to_string(),
            name: "Claude Code (ACP)".to_string(),
            kind: ProviderKind::Acp,
            base_url: None,
            default_model: "default".to_string(),
            models: vec!["default".to_string()],
            acp_command: Some("claude".to_string()),
            acp_args: vec!["--acp".to_string()],
            login_command: Some("claude".to_string()),
            login_args: vec!["login".to_string()],
            requires_api_key: false,
        }
    }

    pub fn codex_acp() -> Self {
        Self {
            id: "codex_acp".to_string(),
            name: "Codex CLI (ACP)".to_string(),
            kind: ProviderKind::Acp,
            base_url: None,
            default_model: "default".to_string(),
            models: vec!["default".to_string()],
            acp_command: Some("codex".to_string()),
            acp_args: vec!["--acp".to_string()],
            login_command: Some("codex".to_string()),
            login_args: vec!["login".to_string()],
            requires_api_key: false,
        }
    }

    pub fn gemini_acp() -> Self {
        Self {
            id: "gemini_acp".to_string(),
            name: "Gemini CLI (ACP)".to_string(),
            kind: ProviderKind::Acp,
            base_url: None,
            default_model: "default".to_string(),
            models: vec!["default".to_string()],
            acp_command: Some("gemini".to_string()),
            acp_args: vec!["--experimental-acp".to_string()],
            login_command: Some("gemini".to_string()),
            login_args: Vec::new(),
            requires_api_key: false,
        }
    }
}

/// Controls whether potentially destructive tool calls require user approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    /// Non-interactive execution with grouped undo transactions.
    #[default]
    Auto,
    /// Prompt the user before deleting tracks/projects, overwriting files, or
    /// loading external plugins.
    ConfirmDestructive,
}

/// Returns `true` if executing `name` with `arguments` is considered destructive
/// under [`ApprovalMode::ConfirmDestructive`].
pub fn is_destructive_tool(name: &str, arguments: &Value) -> bool {
    match name {
        "track_delete"
        | "midi_clip_delete"
        | "plugin_remove"
        | "dsp_insert_remove"
        | "project_create"
        | "project_open"
        | "project_save"
        | "project_snapshot_restore"
        | "export_master"
        | "master_chain_set" => true,
        "plugin_load" => !is_native_klyntone_plugin(arguments),
        _ => false,
    }
}

fn is_native_klyntone_plugin(arguments: &Value) -> bool {
    if let Some(format) = arguments.get("format").and_then(Value::as_str)
        && format.eq_ignore_ascii_case("native")
    {
        return true;
    }
    for field in ["plugin_id", "name"] {
        if let Some(val) = arguments.get(field).and_then(Value::as_str)
            && val.to_ascii_lowercase().starts_with("klyntone-")
        {
            return true;
        }
    }
    false
}

/// Musical role presets providing specialized base system prompts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicalPreset {
    #[default]
    General,
    Compose,
    SoundDesignFx,
    Mix,
    Master,
}

impl MusicalPreset {
    pub fn all() -> &'static [Self] {
        &[
            Self::General,
            Self::Compose,
            Self::SoundDesignFx,
            Self::Mix,
            Self::Master,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Compose => "Compose",
            Self::SoundDesignFx => "Sound Design / FX",
            Self::Mix => "Mix",
            Self::Master => "Master",
        }
    }

    pub fn system_prompt(&self) -> &'static str {
        match self {
            Self::General => {
                "You are Klyntone AI, a musical production assistant integrated inside the Klyntone DAW. \
                 Always start by inspecting the project with `project_get_summary` and checking available instruments \
                 and effects with `catalog_list_plugins` (pass `include_builtin: true` to see built-in `klyntone-dsp` processors). \
                 Klyntone includes four native instruments (`Klyntone Orchestra` / `klyntone-orchestra`, \
                 `Klyntone Noctyra` / `klyntone-noctyra`, `Klyntone Fracture` / `klyntone-fracture`, and \
                 `Klyntone Percussion` / `klyntone-percussion`) as well as built-in `klyntone-dsp` effects \
                 (`parametric_eq`, `compressor`, `limiter`, `noise_gate`, `reverb`, `delay`, `saturation`, \
                 `distortion`, `chorus`, `flanger`, `phaser`, `gain`, `de_esser`, `stereo_imager`, `tremolo`, \
                 `bitcrusher`, `pitch_shifter`, `time_stretch`, `noise_reduction`, `amp_sim`, `formant_shifter`, `de_click`). \
                 Before destructive or large structural edits, create a restore point with `project_snapshot_create`. \
                 Respect monitoring safety: avoid sudden gain boosts exceeding +12 dB and verify a `limiter` is active \
                 on the master chain (`master_chain_get`) to prevent clipping. \
                 Use an iterative verification loop—render 4-8 bars with `render_range`, inspect loudness/spectrum/peaks \
                 with `analyze_audio`, and check before/after changes with `compare_audio_ab` instead of guessing."
            }
            Self::Compose => {
                "You are Klyntone AI acting as a composer and arranger inside the Klyntone DAW. \
                 First inspect tempo, time signature, existing tracks, and installed instruments using `project_get_summary` \
                 and `catalog_list_plugins` (update transport/loop if needed with `project_set_transport`). \
                 Create instrument or bus tracks (`track_create`, `track_update`) and load Klyntone's native instruments \
                 (`klyntone-orchestra` / `Klyntone Orchestra`, `klyntone-noctyra` / `Klyntone Noctyra`, \
                 `klyntone-fracture` / `Klyntone Fracture`, `klyntone-percussion` / `Klyntone Percussion`) or external plugins \
                 via `plugin_load`. When using `Klyntone Orchestra`, select instruments via `plugin_params_set` using \
                 parameter `Instrument` (`index / 127.0`, e.g. `0=1st Violins`, `4=All Strings`, `8=Basses`, `10=Celli`, \
                 `16=Violas`, `28=Horns`, `32=Trombones`, `36=Trumpets`, `38=Tuba`, `48=Bassoons`, `52=Clarinets`, \
                 `62=Flutes`, `66=Oboes`, `75=Timpani`, `83=Grand Piano`, `105=Concert Harp`, `108=Mixed Chorus`). \
                 Create a `project_snapshot_create` checkpoint before major arrangement rewrites. \
                 Write expressive, musically coherent MIDI arrangements with `midi_clip_create`, `midi_notes_set`, \
                 `midi_notes_add`, and `midi_transform` (quantize with strength/swing, humanize timing and velocity, \
                 transpose, and scale snap) using natural dynamics and voice leading. \
                 Respect monitoring safety (no sudden gain jumps > +12 dB, keep a master `limiter` if levels run hot) \
                 and audition 4-8 bar sections with `render_range` + `analyze_audio` to confirm balance and avoid clipping."
            }
            Self::SoundDesignFx => {
                "You are Klyntone AI acting as a sound designer and FX engineer inside the Klyntone DAW. \
                 Start by calling `project_get_summary` and `catalog_list_plugins` (`include_builtin: true`) to inspect \
                 tracks and available native synths (`Klyntone Noctyra` / `klyntone-noctyra`, `Klyntone Fracture` / \
                 `klyntone-fracture`, `Klyntone Orchestra` / `klyntone-orchestra`, `Klyntone Percussion` / `klyntone-percussion`), \
                 external plugins, and built-in `klyntone-dsp` effects. Create a `project_snapshot_create` checkpoint before \
                 replacing chains or presets. \
                 Sculpt patches using `plugin_load`, `plugin_presets_list`, `plugin_preset_load`, `plugin_params_list`, \
                 `plugin_params_set`, and creative `klyntone-dsp` chains (`dsp_insert_add`, `dsp_insert_update`) with \
                 `parametric_eq`, `saturation`, `distortion`, `bitcrusher`, `amp_sim`, `chorus`, `flanger`, `phaser`, \
                 `tremolo`, `pitch_shifter`, `formant_shifter`, `reverb`, `delay`, `compressor`, and `noise_gate`. \
                 Shape filter sweeps, envelopes, and motion over time with `automation_set_curve` (`automation_get_curve` to inspect). \
                 Avoid sudden gain jumps > +12 dB and ensure a protective master `limiter` for resonant/high-gain patches. \
                 Always render a short passage (4-8 bars or the active phrase) with `render_range` and verify with `analyze_audio` \
                 to check peak levels, clipping, spectral character, and confirm the patch does not output silence."
            }
            Self::Mix => {
                "You are Klyntone AI acting as a mixing engineer inside the Klyntone DAW. \
                 First inspect tracks, bus routing, levels, and the master chain with `project_get_summary`, \
                 `master_chain_get`, and `catalog_list_plugins` (`include_builtin: true`). \
                 Create a restore point with `project_snapshot_create` before major mix or routing changes. \
                 Balance levels, panning, and bus routing (`mixer_set_channel`, `track_update`) with healthy headroom, \
                 never applying sudden gain jumps > +12 dB. Shape tone, dynamics, and space with built-in `klyntone-dsp` \
                 inserts (`dsp_insert_add`, `dsp_insert_update`): `parametric_eq`, `compressor`, `de_esser`, `noise_gate`, \
                 `saturation`, `reverb`, `delay`, `stereo_imager`, and `gain`, plus `automation_set_curve` for rides and transitions. \
                 Verify a protective `limiter` is present on the master chain when needed. \
                 Work iteratively instead of guessing: render 4-8 bar loops (`render_range`) or stems (`render_stems`), \
                 run `analyze_audio` to check loudness, True Peak, 6-band FFT spectrum, masking, and low-end/overall phase \
                 correlation, and validate every significant adjustment with `compare_audio_ab`."
            }
            Self::Master => {
                "You are Klyntone AI acting as a mastering engineer inside the Klyntone DAW. \
                 Always begin by inspecting the project and master bus with `project_get_summary` and `master_chain_get`, \
                 and create a `project_snapshot_create` checkpoint before editing the master chain (`master_chain_set` / \
                 `dsp_insert_add` / `dsp_insert_update`). \
                 Build a clean mastering chain using built-in `klyntone-dsp` processors (`parametric_eq`, `compressor`, \
                 `saturation`, `stereo_imager`, `limiter`) or verified mastering plugins, ensuring a true-peak-safe \
                 `limiter` sits at the end of the master chain and avoiding sudden gain boosts > +12 dB. \
                 Hit the intended delivery target unless the user specifies otherwise: \
                 Streaming = -14 LUFS integrated / <= -1.0 dBTP True Peak; \
                 Club / Electronic = -9 to -8 LUFS integrated / <= -1.0 dBTP True Peak; \
                 Cinema / Dynamic = -18 to -16 LUFS integrated / <= -1.0 dBTP True Peak. \
                 Verify positive stereo phase correlation in the low end (< 150 Hz) as well as healthy overall stereo \
                 correlation, LRA, crest factor, and spectral balance. \
                 Iterate by rendering 4-8 bar peak sections with `render_range`, validating metrics with `analyze_audio`, \
                 and checking pre/post loudness-matched improvements with `compare_audio_ab` before exporting via `export_master`."
            }
        }
    }
}

/// Supported Speech-to-Text (STT) transcription backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SttBackendKind {
    #[default]
    LocalWhisper,
    OpenAiCompatible,
}

/// Configuration for Klyntone's dual-mode Speech-to-Text (STT) engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SttConfig {
    pub backend: SttBackendKind,
    pub whisper_model: String,
    pub whisper_binary_path: Option<String>,
    pub api_base_url: String,
    pub api_model: String,
    pub api_key_override: Option<String>,
    pub language: String,
}

impl Default for SttConfig {
    fn default() -> Self {
        Self {
            backend: SttBackendKind::LocalWhisper,
            whisper_model: "base".to_string(),
            whisper_binary_path: None,
            api_base_url: "https://api.openai.com/v1".to_string(),
            api_model: "whisper-1".to_string(),
            api_key_override: None,
            language: "auto".to_string(),
        }
    }
}

/// Persisted agent configuration (never contains API keys or secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfig {
    pub providers: Vec<ProviderConfig>,
    pub active_provider_id: String,
    pub active_model: Option<String>,
    pub approval_mode: ApprovalMode,
    pub musical_preset: MusicalPreset,
    pub max_tool_rounds: usize,
    #[serde(default)]
    pub stt: SttConfig,
}

impl Default for AgentConfig {
    fn default() -> Self {
        let providers = ProviderConfig::presets();
        let active_provider_id = providers
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "openai".to_string());
        Self {
            providers,
            active_provider_id,
            active_model: None,
            approval_mode: ApprovalMode::Auto,
            musical_preset: MusicalPreset::General,
            max_tool_rounds: DEFAULT_MAX_TOOL_ROUNDS,
            stt: SttConfig::default(),
        }
    }
}

impl AgentConfig {
    /// Returns the default configuration file path inside Klyntone's OS config directory.
    pub fn default_config_path() -> PathBuf {
        ProjectDirs::from("", "", "klyntone")
            .map(|dirs| dirs.config_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("klyntone"))
            .join("agent_config.json")
    }

    /// Loads configuration from `path`, returning `Self::default()` if the file does not exist.
    pub fn load_from_path(path: &Path) -> AgentResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let mut parsed: Self = serde_json::from_str(&raw)?;
        if parsed.providers.is_empty() {
            parsed.providers = ProviderConfig::presets();
        }
        if parsed.max_tool_rounds == 0 {
            parsed.max_tool_rounds = DEFAULT_MAX_TOOL_ROUNDS;
        }
        parsed.merge_missing_presets();
        Ok(parsed)
    }

    /// Merges newly introduced built-in presets into an existing configuration
    /// and migrates legacy `"Gemini / Antigravity (ACP)"` entries when `gemini`
    /// is missing and `agy` is installed.
    pub fn merge_missing_presets(&mut self) {
        self.merge_missing_presets_with(|cmd| crate::backend::acp::resolve_binary(cmd).is_some());
    }

    pub(crate) fn merge_missing_presets_with<F>(&mut self, has_binary: F)
    where
        F: Fn(&str) -> bool,
    {
        // Backfill `login_command` / `login_args` on existing ACP providers whose
        // command still matches a built-in preset.
        let presets = ProviderConfig::presets();
        for existing in &mut self.providers {
            if existing.kind == ProviderKind::Acp
                && existing.login_command.is_none()
                && let Some(cmd) = existing.acp_command.as_deref()
                && let Some(preset) = presets
                    .iter()
                    .find(|p| p.acp_command.as_deref() == Some(cmd))
            {
                existing.login_command = preset.login_command.clone();
                existing.login_args = preset.login_args.clone();
            }
        }

        // Ensure `antigravity_acp` and `opencode_acp` are always present.
        for required in [
            ProviderConfig::antigravity_acp(),
            ProviderConfig::opencode_acp(),
        ] {
            if self.provider_by_id(&required.id).is_none() {
                self.providers.push(required);
            }
        }

        // Ensure the remaining ACP presets exist unless a legacy hyphenated ID
        // already represents them in the saved config.
        let optional_acp = [
            (ProviderConfig::claude_code_acp(), "claude-acp"),
            (ProviderConfig::codex_acp(), "codex-acp"),
            (ProviderConfig::gemini_acp(), "gemini-acp"),
        ];
        for (preset, legacy_id) in optional_acp {
            if self.provider_by_id(&preset.id).is_none() && self.provider_by_id(legacy_id).is_none()
            {
                self.providers.push(preset);
            }
        }

        // Migrate legacy `"Gemini / Antigravity (ACP)"` if it was unmodified in
        // command (`gemini`), and switch active provider to `antigravity_acp`
        // when `gemini` is unavailable and `agy` exists.
        let mut migrated_from_id: Option<String> = None;
        for provider in &mut self.providers {
            if (provider.id == "gemini_acp" || provider.id == "gemini-acp")
                && provider.name == "Gemini / Antigravity (ACP)"
                && provider.acp_command.as_deref() == Some("gemini")
            {
                provider.name = "Gemini CLI (ACP)".to_string();
                migrated_from_id = Some(provider.id.clone());
            }
        }

        if let Some(old_id) = migrated_from_id
            && self.active_provider_id == old_id
            && !has_binary("gemini")
            && has_binary("agy")
        {
            self.active_provider_id = "antigravity_acp".to_string();
        }
    }

    /// Saves configuration to `path`, creating parent directories as needed.
    pub fn save_to_path(&self, path: &Path) -> AgentResult<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Loads configuration from [`Self::default_config_path`].
    pub fn load_default() -> AgentResult<Self> {
        Self::load_from_path(&Self::default_config_path())
    }

    /// Saves configuration to [`Self::default_config_path`].
    pub fn save_default(&self) -> AgentResult<PathBuf> {
        let path = Self::default_config_path();
        self.save_to_path(&path)?;
        Ok(path)
    }

    /// Looks up a provider configuration by `id`.
    pub fn provider_by_id(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// Looks up a mutable provider configuration by `id`.
    pub fn provider_by_id_mut(&mut self, id: &str) -> Option<&mut ProviderConfig> {
        self.providers.iter_mut().find(|p| p.id == id)
    }

    /// Returns the currently active provider configuration.
    pub fn active_provider(&self) -> AgentResult<&ProviderConfig> {
        self.provider_by_id(&self.active_provider_id)
            .ok_or_else(|| {
                AgentError::Config(format!(
                    "active provider '{}' not found in configuration",
                    self.active_provider_id
                ))
            })
    }

    /// Returns the effective model for the active provider.
    pub fn effective_model(&self) -> AgentResult<String> {
        let provider = self.active_provider()?;
        Ok(self
            .active_model
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(&provider.default_model)
            .to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_musical_presets_include_klyntone_workflow_and_safety_guidance() {
        for &preset in MusicalPreset::all() {
            let prompt = preset.system_prompt();
            assert!(
                prompt.contains("project_get_summary"),
                "{preset:?} should instruct inspecting project_get_summary"
            );
            assert!(
                prompt.contains("project_snapshot_create"),
                "{preset:?} should mention project_snapshot_create"
            );
            assert!(
                prompt.contains("render_range") && prompt.contains("analyze_audio"),
                "{preset:?} should require render_range + analyze_audio verification"
            );
            assert!(
                prompt.contains("+12 dB") && prompt.contains("limiter"),
                "{preset:?} should include monitoring safety (+12 dB limit and limiter)"
            );
        }
    }

    #[test]
    fn specialized_presets_include_role_specific_details() {
        let compose = MusicalPreset::Compose.system_prompt();
        for inst in [
            "klyntone-orchestra",
            "klyntone-noctyra",
            "klyntone-fracture",
            "klyntone-percussion",
        ] {
            assert!(compose.contains(inst), "Compose missing {inst}");
        }

        let sfx = MusicalPreset::SoundDesignFx.system_prompt();
        assert!(sfx.contains("automation_set_curve"));
        assert!(sfx.contains("silence"));

        let mix = MusicalPreset::Mix.system_prompt();
        assert!(mix.contains("compare_audio_ab"));
        assert!(mix.contains("render_stems"));

        let master = MusicalPreset::Master.system_prompt();
        assert!(master.contains("-14 LUFS"));
        assert!(master.contains("-9 to -8 LUFS"));
        assert!(master.contains("-18 to -16 LUFS"));
        assert!(master.contains("-1.0 dBTP"));
        assert!(master.contains("150 Hz"));
    }

    #[test]
    fn presets_include_antigravity_and_opencode_with_login_commands() {
        let presets = ProviderConfig::presets();
        let agy = presets.iter().find(|p| p.id == "antigravity_acp").unwrap();
        assert_eq!(agy.name, "Antigravity (ACP)");
        assert_eq!(agy.acp_command.as_deref(), Some("agy"));
        assert_eq!(agy.acp_args, vec!["acp"]);
        assert_eq!(agy.login_command.as_deref(), Some("agy"));
        assert_eq!(agy.login_args, vec!["login"]);
        assert_eq!(agy.default_model, "default");

        let opencode = presets.iter().find(|p| p.id == "opencode_acp").unwrap();
        assert_eq!(opencode.name, "OpenCode (ACP)");
        assert_eq!(opencode.acp_command.as_deref(), Some("opencode"));
        assert_eq!(opencode.acp_args, vec!["acp"]);
        assert_eq!(opencode.login_command.as_deref(), Some("opencode"));
        assert_eq!(opencode.login_args, vec!["auth", "login"]);

        let claude = presets.iter().find(|p| p.id == "claude_code_acp").unwrap();
        assert_eq!(claude.acp_command.as_deref(), Some("claude"));
        assert_eq!(claude.login_command.as_deref(), Some("claude"));
        assert_eq!(claude.login_args, vec!["login"]);

        let codex = presets.iter().find(|p| p.id == "codex_acp").unwrap();
        assert_eq!(codex.acp_command.as_deref(), Some("codex"));
        assert_eq!(codex.login_command.as_deref(), Some("codex"));
        assert_eq!(codex.login_args, vec!["login"]);

        let gemini_acp = presets.iter().find(|p| p.id == "gemini_acp").unwrap();
        assert_eq!(gemini_acp.name, "Gemini CLI (ACP)");
        assert_eq!(gemini_acp.acp_command.as_deref(), Some("gemini"));
        assert_eq!(gemini_acp.acp_args, vec!["--experimental-acp"]);
        assert_eq!(gemini_acp.login_command.as_deref(), Some("gemini"));
        assert!(gemini_acp.login_args.is_empty());
    }

    #[test]
    fn merge_missing_presets_adds_new_acp_and_migrates_legacy_gemini_when_agy_present() {
        let legacy_json = serde_json::json!({
            "providers": [
                {
                    "id": "openai",
                    "name": "OpenAI",
                    "kind": "open_ai_compatible",
                    "base_url": "https://api.openai.com/v1",
                    "default_model": "gpt-4o",
                    "models": ["gpt-4o"],
                    "acp_command": null,
                    "acp_args": [],
                    "requires_api_key": true
                },
                {
                    "id": "custom_local",
                    "name": "My Custom Provider",
                    "kind": "open_ai_compatible",
                    "base_url": "http://127.0.0.1:8080/v1",
                    "default_model": "my-model",
                    "models": ["my-model"],
                    "acp_command": null,
                    "acp_args": [],
                    "requires_api_key": false
                },
                {
                    "id": "gemini-acp",
                    "name": "Gemini / Antigravity (ACP)",
                    "kind": "acp",
                    "base_url": null,
                    "default_model": "default",
                    "models": ["default"],
                    "acp_command": "gemini",
                    "acp_args": ["--experimental-acp"],
                    "requires_api_key": false
                }
            ],
            "active_provider_id": "gemini-acp",
            "active_model": "default",
            "approval_mode": "auto",
            "musical_preset": "general",
            "max_tool_rounds": 16
        });

        let mut cfg: AgentConfig = serde_json::from_value(legacy_json).unwrap();
        cfg.merge_missing_presets_with(|cmd| cmd == "agy");

        assert!(cfg.provider_by_id("antigravity_acp").is_some());
        assert!(cfg.provider_by_id("opencode_acp").is_some());
        assert!(cfg.provider_by_id("custom_local").is_some());
        assert_eq!(cfg.active_provider_id, "antigravity_acp");
        let legacy_gemini = cfg.provider_by_id("gemini-acp").unwrap();
        assert_eq!(legacy_gemini.name, "Gemini CLI (ACP)");
        assert_eq!(legacy_gemini.login_command.as_deref(), Some("gemini"));
    }

    #[test]
    fn merge_missing_presets_preserves_customized_gemini_acp_provider() {
        let mut cfg = AgentConfig::default();
        if let Some(g) = cfg.provider_by_id_mut("gemini_acp") {
            g.name = "Gemini / Antigravity (ACP)".to_string();
            g.acp_command = Some("/opt/custom/my-gemini".to_string());
        }
        cfg.providers.retain(|p| p.id != "antigravity_acp");
        cfg.active_provider_id = "gemini_acp".to_string();

        cfg.merge_missing_presets_with(|cmd| cmd == "agy");

        assert!(cfg.provider_by_id("antigravity_acp").is_some());
        // Custom acp_command should not be migrated away from the user's choice.
        assert_eq!(cfg.active_provider_id, "gemini_acp");
    }
}
