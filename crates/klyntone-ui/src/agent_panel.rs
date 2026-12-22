//! Embedded AI agent chat panel (`klyntone-ui`).
//!
//! Kept strictly decoupled from `tokio`, `reqwest`, and `klyntone-agent`:
//! `klyntone-app`'s controller feeds view state into [`AgentPanelState`] and
//! dispatches the returned [`AgentPanelAction`]s.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use egui::{
    Align, Color32, CornerRadius, Frame, Key, KeyboardShortcut, Layout, Margin, Modifiers, Order,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};
use klyntone_i18n::{TextKey, tr, tr_fmt};

use crate::icons::{IconSet, paint_icon};
use crate::theme::{font_data, font_ui, font_ui_medium, font_ui_semibold, palette, radius};
use crate::ui_kit::{self, ButtonKind, ChipTone};

const NAV_RAIL_WIDTH: f32 = 96.0;

/// Dedicated cosmic-slate & violet palette for the Klyntone AI floating workspace.
mod ai_palette {
    use egui::Color32;

    pub const WINDOW_BG: Color32 = Color32::from_rgb(15, 17, 27); // #0F111B
    pub const RAIL_BG: Color32 = Color32::from_rgb(11, 13, 22); // #0B0D16
    pub const CARD_BG: Color32 = Color32::from_rgb(23, 26, 41); // #171A29
    pub const ELEVATED_CARD_BG: Color32 = Color32::from_rgb(19, 22, 36); // #131624
    pub const USER_BUBBLE_BG: Color32 = Color32::from_rgb(30, 34, 54); // #1E2236
    pub const PILL_BG: Color32 = Color32::from_rgb(26, 30, 48); // #1A1E30
    pub const DROPDOWN_BG: Color32 = Color32::from_rgb(22, 25, 40); // #161928
    pub const PREVIEW_BAR_BG: Color32 = Color32::from_rgb(18, 21, 35); // #121523
    pub const EQ_PLOT_BG: Color32 = Color32::from_rgb(14, 16, 27); // #0E101B
    pub const RAIL_HOVER_BG: Color32 = Color32::from_rgb(24, 27, 44); // #181B2C
    pub const PILL_HOVER_BG: Color32 = Color32::from_rgb(33, 37, 59); // #21253B
    pub const AVATAR_USER_BG: Color32 = Color32::from_rgb(37, 42, 64); // #252A40
    pub const AVATAR_USER_BORDER: Color32 = Color32::from_rgb(58, 65, 96);

    pub const BORDER_WINDOW: Color32 = Color32::from_rgb(42, 46, 68); // #2A2E44
    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(40, 45, 68); // #282D44
    pub const BORDER_DROPDOWN: Color32 = Color32::from_rgb(42, 47, 72); // #2A2F48
    pub const BORDER_PILL: Color32 = Color32::from_rgb(45, 51, 80); // #2D3350
    pub const BORDER_CARD_INNER: Color32 = Color32::from_rgb(38, 43, 66); // #262B42
    pub const BORDER_FOCUS: Color32 = Color32::from_rgb(109, 74, 255); // #6D4AFF

    pub const VIOLET_DEEP: Color32 = Color32::from_rgb(109, 40, 217); // #6D28D9
    pub const VIOLET_PRIMARY: Color32 = Color32::from_rgb(124, 58, 237); // #7C3AED
    pub const VIOLET_HOVER: Color32 = Color32::from_rgb(139, 92, 246); // #8B5CF6
    pub const VIOLET_SOFT: Color32 = Color32::from_rgb(167, 139, 250); // #A78BFA
    pub const VIOLET_NODE: Color32 = Color32::from_rgb(196, 181, 253); // #C4B5FD
    pub const BLUE_GLYPH: Color32 = Color32::from_rgb(96, 165, 250); // #60A5FA

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249); // #F1F5F9
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(203, 213, 225); // #CBD5E1
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184); // #94A3B8

    pub const READY_FILL: Color32 = Color32::from_rgba_unmultiplied_const(16, 185, 129, 36);
    pub const READY_BORDER: Color32 = Color32::from_rgba_unmultiplied_const(16, 185, 129, 89);
    pub const READY_DOT: Color32 = Color32::from_rgb(16, 185, 129); // #10B981
    pub const READY_TEXT: Color32 = Color32::from_rgb(52, 211, 153); // #34D399

    pub const BUSY_FILL: Color32 = Color32::from_rgba_unmultiplied_const(220, 158, 76, 36);
    pub const BUSY_BORDER: Color32 = Color32::from_rgba_unmultiplied_const(220, 158, 76, 95);

    pub const EQ_GRID_FAINT: Color32 = Color32::from_rgb(28, 32, 48);
    pub const EQ_GRID_ZERO: Color32 = Color32::from_rgb(44, 50, 74);
    pub const SHADOW_WINDOW: Color32 = Color32::from_black_alpha(150);
}

/// Provider entry displayed in the panel header and settings subview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderOption {
    pub id: String,
    pub name: String,
    pub kind_label: String,
    pub is_acp: bool,
    pub acp_binary_found: bool,
    pub acp_binary_path: Option<String>,
    pub base_url: Option<String>,
    pub default_model: String,
    pub models: Vec<String>,
    pub model_names: BTreeMap<String, String>,
    pub acp_command: Option<String>,
    pub acp_args: Vec<String>,
    pub requires_api_key: bool,
    pub has_api_key: bool,
}

/// Musical role preset displayed in the panel header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetOption {
    pub id: String,
    pub label: String,
}

impl PresetOption {
    pub fn defaults() -> Vec<Self> {
        vec![
            Self {
                id: "general".to_string(),
                label: tr(TextKey::UiAgentPresetGeneral).to_string(),
            },
            Self {
                id: "compose".to_string(),
                label: tr(TextKey::UiAgentPresetCompose).to_string(),
            },
            Self {
                id: "sound_design_fx".to_string(),
                label: tr(TextKey::UiAgentPresetSoundDesignFx).to_string(),
            },
            Self {
                id: "mix".to_string(),
                label: tr(TextKey::UiAgentPresetMix).to_string(),
            },
            Self {
                id: "master".to_string(),
                label: tr(TextKey::UiAgentPresetMaster).to_string(),
            },
        ]
    }
}

fn preset_display_label(preset: &PresetOption) -> &str {
    match preset.id.as_str() {
        "general" => tr(TextKey::UiAgentPresetGeneral),
        "compose" => tr(TextKey::UiAgentPresetCompose),
        "sound_design_fx" => tr(TextKey::UiAgentPresetSoundDesignFx),
        "mix" => tr(TextKey::UiAgentPresetMix),
        "master" => tr(TextKey::UiAgentPresetMaster),
        _ => &preset.label,
    }
}

/// Execution status of a tool call card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallStatus {
    Running,
    Success,
    Error,
}

/// Collapsible tool call card state inside the chat stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallCardState {
    pub call_id: String,
    pub name: String,
    pub arguments_summary: String,
    pub arguments_pretty: String,
    pub status: ToolCallStatus,
    pub result_pretty: Option<String>,
    pub expanded: bool,
}

/// Pending destructive tool approval prompt (`ConfirmDestructive`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingApproval {
    pub call_id: String,
    pub name: String,
    pub arguments_summary: String,
    pub arguments_pretty: String,
    pub expanded: bool,
}

/// Single entry in the agent chat transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentChatEntry {
    User {
        text: String,
        context_chips: Vec<String>,
    },
    Assistant {
        turn_id: String,
        text: String,
        mutated: bool,
        streaming: bool,
    },
    ToolCall(ToolCallCardState),
    SystemError {
        message: String,
    },
}

/// Editable draft state for the inline provider settings subview.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentSettingsDraft {
    pub provider_id: String,
    pub base_url: String,
    pub default_model: String,
    pub acp_command: String,
    pub acp_args: String,
    /// Password input buffer — never pre-filled with an existing key.
    pub api_key_input: String,
}

/// Compact summary of a saved conversation thread shown in the History view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedThreadSummary {
    pub id: String,
    pub title: String,
    pub turn_count: usize,
    pub model: String,
    pub is_active: bool,
}

/// Live state of microphone capture / processing in the agent composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceCaptureUiMode {
    #[default]
    Idle,
    RecordingStt,
    RecordingHum,
    Transcribing,
    AnalyzingHum,
}

/// Editable draft for Speech-to-Text (STT) configuration inside Agent Settings.
#[derive(Debug, Clone)]
pub struct SttSettingsDraft {
    pub use_local_whisper: bool,
    pub whisper_model: String,
    pub whisper_binary_path: String,
    pub whisper_binary_detected: bool,
    pub whisper_model_installed: bool,
    pub api_base_url: String,
    pub api_model: String,
    pub api_key_input: String,
    pub language: String,
    pub download_progress: Option<f32>,
    pub input_devices: Vec<String>,
    pub selected_input_device: Option<String>,
}

impl Default for SttSettingsDraft {
    fn default() -> Self {
        Self {
            use_local_whisper: true,
            whisper_model: "base".to_string(),
            whisper_binary_path: String::new(),
            whisper_binary_detected: false,
            whisper_model_installed: false,
            api_base_url: "https://api.openai.com/v1".to_string(),
            api_model: "whisper-1".to_string(),
            api_key_input: String::new(),
            language: "auto".to_string(),
            download_progress: None,
            input_devices: Vec::new(),
            selected_input_device: None,
        }
    }
}

/// Active tab in the Klyntone AI workspace navigation rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgentWorkspaceTab {
    #[default]
    Chat,
    History,
    Tools,
    Project,
    Settings,
}

/// Brief summary of a DAW track displayed in the workspace `Project` tab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectTrackBrief {
    pub name: String,
    pub kind: String,
    pub fx_count: usize,
    pub muted: bool,
    pub solo: bool,
    pub selected: bool,
}

/// Actions emitted by [`AgentPanel::show`] to the host application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentPanelAction {
    SendPrompt(String),
    CancelTurn,
    NewChat,
    SelectSavedThread(String),
    DeleteSavedThread(String),
    SelectProvider(String),
    SelectModel(String),
    SelectPreset(String),
    SetApprovalMode(bool),
    UndoLastTurn,
    RespondApproval {
        call_id: String,
        approved: bool,
    },
    SaveApiKey {
        provider_id: String,
        api_key: String,
    },
    DeleteApiKey {
        provider_id: String,
    },
    UpdateProviderConfig {
        provider_id: String,
        base_url: Option<String>,
        default_model: String,
        acp_command: Option<String>,
        acp_args: Vec<String>,
    },
    RefreshModels(String),
    LaunchAcpLogin(String),
    ToggleVoiceStt,
    ToggleHumToMidi,
    SaveSttSettings,
    SelectInputDevice(Option<String>),
    DownloadWhisperModel(String),
    ToggleDockMode,
    TogglePreviewPlayback,
    ClosePanel,
}

/// Full UI state for the embedded AI agent chat panel.
#[derive(Debug, Clone)]
pub struct AgentPanelState {
    pub entries: Vec<AgentChatEntry>,
    pub pending_approvals: Vec<PendingApproval>,
    pub draft_prompt: String,
    pub is_busy: bool,
    pub active_turn_id: Option<String>,
    pub providers: Vec<ProviderOption>,
    pub selected_provider_id: String,
    pub selected_model: String,
    pub available_models: Vec<String>,
    pub is_loading_models: bool,
    pub presets: Vec<PresetOption>,
    pub selected_preset: String,
    pub confirm_destructive: bool,
    pub context_chips: Vec<String>,
    pub status_notice: Option<(String, bool)>,
    pub auth_required_message: Option<String>,
    pub login_status_message: Option<String>,
    pub can_undo: bool,
    pub live_connected: bool,
    pub active_tab: AgentWorkspaceTab,
    pub is_docked: bool,
    pub preview_playing: bool,
    pub project_tracks_summary: Vec<ProjectTrackBrief>,
    pub project_tempo_bpm: f64,
    pub project_time_sig: String,
    pub project_name: String,
    pub show_settings: bool,
    pub show_history: bool,
    prev_show_settings: bool,
    prev_show_history: bool,
    pub saved_threads: Vec<SavedThreadSummary>,
    pub editing_custom_model: bool,
    model_combo_open: bool,
    expanded_tool_groups: HashSet<String>,
    collapsed_applied_cards: HashSet<String>,
    pub settings_draft: AgentSettingsDraft,
    pub stt_draft: SttSettingsDraft,
    pub voice_mode: VoiceCaptureUiMode,
    pub voice_level: f32,
    pub voice_elapsed_secs: f32,
    pub voice_device_name: String,
    pub scroll_to_bottom: bool,
}

impl Default for AgentPanelState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            pending_approvals: Vec::new(),
            draft_prompt: String::new(),
            is_busy: false,
            active_turn_id: None,
            providers: Vec::new(),
            selected_provider_id: String::new(),
            selected_model: String::new(),
            available_models: Vec::new(),
            is_loading_models: false,
            presets: PresetOption::defaults(),
            selected_preset: "general".to_string(),
            confirm_destructive: false,
            context_chips: Vec::new(),
            status_notice: None,
            auth_required_message: None,
            login_status_message: None,
            can_undo: false,
            live_connected: false,
            active_tab: AgentWorkspaceTab::Chat,
            is_docked: false,
            preview_playing: false,
            project_tracks_summary: Vec::new(),
            project_tempo_bpm: 120.0,
            project_time_sig: "4/4".to_string(),
            project_name: String::new(),
            show_settings: false,
            show_history: false,
            prev_show_settings: false,
            prev_show_history: false,
            saved_threads: Vec::new(),
            editing_custom_model: false,
            model_combo_open: false,
            expanded_tool_groups: HashSet::new(),
            collapsed_applied_cards: HashSet::new(),
            settings_draft: AgentSettingsDraft::default(),
            stt_draft: SttSettingsDraft::default(),
            voice_mode: VoiceCaptureUiMode::Idle,
            voice_level: 0.0,
            voice_elapsed_secs: 0.0,
            voice_device_name: String::new(),
            scroll_to_bottom: false,
        }
    }
}

impl AgentPanelState {
    /// Switches the workspace tab while keeping `show_settings` and `show_history` in sync.
    pub fn set_active_tab(&mut self, tab: AgentWorkspaceTab) {
        self.active_tab = tab;
        self.show_settings = tab == AgentWorkspaceTab::Settings;
        self.show_history = tab == AgentWorkspaceTab::History;
        self.prev_show_settings = self.show_settings;
        self.prev_show_history = self.show_history;
        if tab == AgentWorkspaceTab::Settings {
            let target = self.selected_provider_id.clone();
            if !target.is_empty() {
                self.sync_settings_draft_for(&target);
            }
        }
    }

    /// Reconciles external mutations to `show_settings` / `show_history` with `active_tab`.
    fn sync_tab_flags(&mut self) {
        if self.show_settings != self.prev_show_settings {
            if self.show_settings {
                self.active_tab = AgentWorkspaceTab::Settings;
                self.show_history = false;
                let target = self.selected_provider_id.clone();
                if !target.is_empty() {
                    self.sync_settings_draft_for(&target);
                }
            } else if self.active_tab == AgentWorkspaceTab::Settings {
                self.active_tab = AgentWorkspaceTab::Chat;
            }
        } else if self.show_history != self.prev_show_history {
            if self.show_history {
                self.active_tab = AgentWorkspaceTab::History;
                self.show_settings = false;
            } else if self.active_tab == AgentWorkspaceTab::History {
                self.active_tab = AgentWorkspaceTab::Chat;
            }
        } else {
            self.show_settings = self.active_tab == AgentWorkspaceTab::Settings;
            self.show_history = self.active_tab == AgentWorkspaceTab::History;
        }
        self.prev_show_settings = self.show_settings;
        self.prev_show_history = self.show_history;
    }
    /// Replaces the provider list and synchronizes model/settings drafts.
    pub fn set_providers(&mut self, providers: Vec<ProviderOption>) {
        self.providers = providers;
        if self.selected_provider_id.is_empty()
            || !self
                .providers
                .iter()
                .any(|p| p.id == self.selected_provider_id)
        {
            if let Some(first) = self.providers.first() {
                self.selected_provider_id = first.id.clone();
            }
        }
        self.sync_selected_provider_models();
        let draft_id = if self
            .providers
            .iter()
            .any(|p| p.id == self.settings_draft.provider_id)
        {
            self.settings_draft.provider_id.clone()
        } else {
            self.selected_provider_id.clone()
        };
        if !draft_id.is_empty() {
            self.sync_settings_draft_for(&draft_id);
        }
    }

    pub fn active_provider(&self) -> Option<&ProviderOption> {
        self.providers
            .iter()
            .find(|p| p.id == self.selected_provider_id)
    }

    pub fn provider_by_id(&self, id: &str) -> Option<&ProviderOption> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// Synchronizes `available_models` and `selected_model` from the active provider.
    pub fn sync_selected_provider_models(&mut self) {
        if let Some(provider) = self.active_provider().cloned() {
            self.available_models = provider.models;
            if self.selected_model.trim().is_empty() {
                self.selected_model = provider.default_model;
            }
        }
    }

    /// Updates cached model list for `provider_id` (e.g. after `RefreshModels`).
    pub fn set_models_for_provider(&mut self, provider_id: &str, models: Vec<String>) {
        let pairs: Vec<(String, String)> = models.into_iter().map(|id| (id.clone(), id)).collect();
        self.set_models_with_names_for_provider(provider_id, pairs);
    }

    /// Updates cached model list and display names for `provider_id`.
    pub fn set_models_with_names_for_provider(
        &mut self,
        provider_id: &str,
        models: Vec<(String, String)>,
    ) {
        self.is_loading_models = false;
        let ids: Vec<String> = models.iter().map(|(id, _)| id.clone()).collect();
        let names: BTreeMap<String, String> = models.into_iter().collect();

        if let Some(provider) = self.providers.iter_mut().find(|p| p.id == provider_id) {
            provider.models = ids.clone();
            provider.model_names = names;
        }
        if self.selected_provider_id == provider_id {
            self.available_models = ids;
            if !self.available_models.is_empty() {
                let needs_default_pick = self.selected_model.trim().is_empty()
                    || self.selected_model == "default"
                    || !self
                        .available_models
                        .iter()
                        .any(|m| m == &self.selected_model);
                if needs_default_pick {
                    let first_valid = self
                        .available_models
                        .iter()
                        .find(|m| m.as_str() != "default")
                        .cloned()
                        .unwrap_or_else(|| self.available_models[0].clone());
                    self.selected_model = first_valid;
                }
            }
        }
    }

    /// Returns a clean human-readable model label (without duplicating the raw id).
    pub fn model_display_label(&self, model_id: &str) -> String {
        if let Some(provider) = self.active_provider()
            && let Some(name) = provider.model_names.get(model_id)
        {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        model_id.to_string()
    }

    /// Groups [`Self::available_models`] by base model name, extracting effort variants
    /// (such as `Low`, `Medium`, `High`, `Max`) into a separate selector.
    pub fn model_groups(&self) -> Vec<ModelGroup> {
        let mut groups: Vec<ModelGroup> = Vec::new();
        for model_id in &self.available_models {
            let raw_name = self
                .active_provider()
                .and_then(|p| p.model_names.get(model_id))
                .map(String::as_str);
            let (base_name, effort) = parse_model_effort(model_id, raw_name);
            if let Some(existing) = groups.iter_mut().find(|g| g.base_name == base_name) {
                if !existing.variants.iter().any(|(_, id)| id == model_id) {
                    existing.variants.push((effort, model_id.clone()));
                }
            } else {
                groups.push(ModelGroup {
                    base_name,
                    variants: vec![(effort, model_id.clone())],
                });
            }
        }
        for group in &mut groups {
            group
                .variants
                .sort_by_key(|(effort, _)| effort_sort_rank(effort.as_deref()));
        }
        groups
    }

    /// Returns `(base_name, effort_label)` for the currently selected model.
    pub fn selected_model_and_effort(&self) -> (String, Option<String>) {
        let raw_name = self
            .active_provider()
            .and_then(|p| p.model_names.get(&self.selected_model))
            .map(String::as_str);
        parse_model_effort(&self.selected_model, raw_name)
    }

    /// Returns `true` when the floating bubble should display an attention badge.
    pub fn has_attention_badge(&self) -> bool {
        self.auth_required_message.is_some() || !self.pending_approvals.is_empty()
    }

    /// Populates [`Self::settings_draft`] from `provider_id`, keeping the API key
    /// buffer empty so secrets are never rendered in plain text.
    pub fn sync_settings_draft_for(&mut self, provider_id: &str) {
        let Some(provider) = self.provider_by_id(provider_id).cloned() else {
            return;
        };
        self.settings_draft.provider_id = provider.id;
        self.settings_draft.base_url = provider.base_url.unwrap_or_default();
        self.settings_draft.default_model = provider.default_model;
        self.settings_draft.acp_command = provider.acp_command.unwrap_or_default();
        self.settings_draft.acp_args = provider.acp_args.join(" ");
        self.settings_draft.api_key_input.clear();
    }

    /// Updates the automatic DAW context chips shown above the chat.
    pub fn set_context_chips(&mut self, chips: Vec<String>) {
        self.context_chips = chips;
    }

    /// Records a submitted user prompt in the transcript and marks the panel busy.
    pub fn begin_user_turn(&mut self, prompt: String) {
        self.status_notice = None;
        self.entries.push(AgentChatEntry::User {
            text: prompt,
            context_chips: self.context_chips.clone(),
        });
        self.is_busy = true;
        self.active_turn_id = Some(String::new());
        self.scroll_to_bottom = true;
    }

    /// Starts an agent turn whose prompt stays hidden in the background (e.g. Hum-to-MIDI),
    /// so only the agent's response and applied artifacts appear in the chat.
    pub fn begin_background_turn(&mut self) {
        self.is_busy = true;
        self.active_turn_id = Some(String::new());
        self.scroll_to_bottom = true;
    }

    pub fn on_turn_started(&mut self, turn_id: String) {
        self.is_busy = true;
        self.active_turn_id = Some(turn_id);
        self.scroll_to_bottom = true;
    }

    pub fn on_text_delta(&mut self, delta: &str) {
        if delta.is_empty() {
            return;
        }
        let turn_id = self.active_turn_id.clone().unwrap_or_default();
        if let Some(AgentChatEntry::Assistant {
            turn_id: existing_id,
            text,
            streaming,
            ..
        }) = self.entries.last_mut()
            && *existing_id == turn_id
            && *streaming
        {
            text.push_str(delta);
        } else {
            self.entries.push(AgentChatEntry::Assistant {
                turn_id,
                text: delta.to_string(),
                mutated: false,
                streaming: true,
            });
        }
        self.scroll_to_bottom = true;
    }

    pub fn on_tool_call_started(
        &mut self,
        call_id: String,
        name: String,
        arguments_summary: String,
        arguments_pretty: String,
    ) {
        self.entries
            .push(AgentChatEntry::ToolCall(ToolCallCardState {
                call_id,
                name,
                arguments_summary,
                arguments_pretty,
                status: ToolCallStatus::Running,
                result_pretty: None,
                expanded: false,
            }));
        self.scroll_to_bottom = true;
    }

    pub fn on_tool_approval_requested(
        &mut self,
        call_id: String,
        name: String,
        arguments_summary: String,
        arguments_pretty: String,
    ) {
        if !self
            .pending_approvals
            .iter()
            .any(|item| item.call_id == call_id)
        {
            self.pending_approvals.push(PendingApproval {
                call_id,
                name,
                arguments_summary,
                arguments_pretty,
                expanded: false,
            });
            self.scroll_to_bottom = true;
        }
    }

    pub fn resolve_approval(&mut self, call_id: &str) {
        self.pending_approvals
            .retain(|item| item.call_id != call_id);
    }

    pub fn on_tool_call_finished(
        &mut self,
        call_id: &str,
        name: &str,
        result_pretty: String,
        is_error: bool,
    ) {
        self.resolve_approval(call_id);
        let status = if is_error {
            ToolCallStatus::Error
        } else {
            ToolCallStatus::Success
        };
        if let Some(AgentChatEntry::ToolCall(card)) = self
            .entries
            .iter_mut()
            .rev()
            .find(|entry| matches!(entry, AgentChatEntry::ToolCall(c) if c.call_id == call_id))
        {
            card.status = status;
            card.result_pretty = Some(result_pretty);
            if is_error {
                card.expanded = true;
            }
        } else {
            self.entries
                .push(AgentChatEntry::ToolCall(ToolCallCardState {
                    call_id: call_id.to_string(),
                    name: name.to_string(),
                    arguments_summary: String::new(),
                    arguments_pretty: String::new(),
                    status,
                    result_pretty: Some(result_pretty),
                    expanded: is_error,
                }));
        }
        self.scroll_to_bottom = true;
    }

    pub fn on_turn_completed(&mut self, turn_id: &str, mutated: bool) {
        self.is_busy = false;
        self.active_turn_id = None;
        self.pending_approvals.clear();

        let mut updated_assistant = false;
        for entry in self.entries.iter_mut().rev() {
            if let AgentChatEntry::Assistant {
                turn_id: entry_turn_id,
                streaming,
                mutated: entry_mutated,
                ..
            } = entry
            {
                if *streaming || entry_turn_id == turn_id || entry_turn_id.is_empty() {
                    *streaming = false;
                    if entry_turn_id.is_empty() {
                        *entry_turn_id = turn_id.to_string();
                    }
                    if !updated_assistant {
                        *entry_mutated = mutated;
                        updated_assistant = true;
                    }
                }
            }
        }

        if mutated && !updated_assistant {
            self.entries.push(AgentChatEntry::Assistant {
                turn_id: turn_id.to_string(),
                text: tr(TextKey::UiAgentAppliedChanges).to_string(),
                mutated: true,
                streaming: false,
            });
        }
        self.scroll_to_bottom = true;
    }

    pub fn on_error(&mut self, message: String) {
        self.is_busy = false;
        self.active_turn_id = None;
        self.pending_approvals.clear();
        for entry in &mut self.entries {
            if let AgentChatEntry::Assistant { streaming, .. } = entry {
                *streaming = false;
            }
        }
        self.entries.push(AgentChatEntry::SystemError { message });
        self.scroll_to_bottom = true;
    }

    /// Stops any active streaming turn and opens the prominent sign-in banner.
    pub fn on_auth_required(&mut self, message: impl Into<String>) {
        self.is_busy = false;
        self.is_loading_models = false;
        self.active_turn_id = None;
        self.pending_approvals.clear();
        for entry in &mut self.entries {
            if let AgentChatEntry::Assistant { streaming, .. } = entry {
                *streaming = false;
            }
        }
        self.auth_required_message = Some(message.into());
        self.scroll_to_bottom = true;
    }

    pub fn clear_chat(&mut self) {
        self.entries.clear();
        self.pending_approvals.clear();
        self.expanded_tool_groups.clear();
        self.collapsed_applied_cards.clear();
        self.preview_playing = false;
        self.is_busy = false;
        self.active_turn_id = None;
        self.status_notice = None;
    }

    pub fn set_notice(&mut self, message: impl Into<String>, is_error: bool) {
        self.status_notice = Some((message.into(), is_error));
    }
}

/// Stateless renderer for the embedded AI agent panel and floating bubble.
pub struct AgentPanel;

impl AgentPanel {
    /// Renders the minimized circular floating icon bubble in the bottom-right corner over the DAW.
    /// Returns `true` when clicked to expand the floating chat window.
    pub fn show_bubble(ctx: &egui::Context, state: &AgentPanelState, _icons: &IconSet) -> bool {
        let mut clicked = false;
        egui::Area::new(egui::Id::unique("klyntone_agent_bubble"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-20.0, -20.0))
            .order(Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                let diameter = 46.0;
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
                let center = rect.center();
                let radius = diameter * 0.5;

                if state.is_busy {
                    ctx.request_repaint_after(Duration::from_millis(50));
                }

                let bg = if response.is_pointer_button_down_on() {
                    ai_palette::VIOLET_DEEP
                } else if response.hovered() {
                    ai_palette::USER_BUBBLE_BG
                } else {
                    ai_palette::CARD_BG
                };
                let border = if state.auth_required_message.is_some() {
                    palette::DANGER
                } else if !state.pending_approvals.is_empty() || state.is_busy {
                    palette::WARNING
                } else if response.hovered() {
                    ai_palette::VIOLET_HOVER
                } else {
                    ai_palette::VIOLET_PRIMARY
                };

                let painter = ui.painter();

                // Pulsing halo while the agent is actively working
                if state.is_busy {
                    let t = ctx.input(|i| i.time);
                    let pulse = ((t * 4.5).sin() * 0.5 + 0.5) as f32;
                    let halo_color =
                        ai_palette::VIOLET_HOVER.lerp_to_gamma(palette::WARNING, pulse);
                    painter.circle_filled(
                        center,
                        radius + 3.0 + pulse * 4.0,
                        Color32::from_rgba_unmultiplied(
                            halo_color.r(),
                            halo_color.g(),
                            halo_color.b(),
                            60,
                        ),
                    );
                }

                // Soft drop shadow + circular body + crisp border
                painter.circle_filled(
                    center + Vec2::new(0.0, 3.0),
                    radius,
                    ai_palette::SHADOW_WINDOW,
                );
                painter.circle_filled(center, radius, bg);
                painter.circle_stroke(center, radius - 0.75, Stroke::new(1.5, border));

                // Vector AI sparkle icon centered inside the bubble
                let icon_color = if response.hovered() {
                    Color32::WHITE
                } else {
                    ai_palette::VIOLET_SOFT
                };
                paint_ai_sparkle_icon(painter, center, 11.5, icon_color);

                // Subtle connection status dot on bottom-right rim
                let status_center = center + Vec2::new(radius * 0.68, radius * 0.68);
                let status_color = if state.is_busy {
                    palette::WARNING
                } else if state.live_connected {
                    ai_palette::READY_DOT
                } else {
                    ai_palette::TEXT_MUTED
                };
                painter.circle_filled(status_center, 5.2, ai_palette::RAIL_BG);
                painter.circle_filled(status_center, 3.8, status_color);

                // Attention badge on top-right rim (red for auth error, amber for approvals)
                if state.has_attention_badge() {
                    let badge_center = center + Vec2::new(radius * 0.68, -radius * 0.68);
                    let badge_color = if state.auth_required_message.is_some() {
                        palette::DANGER
                    } else {
                        palette::WARNING
                    };
                    painter.circle_filled(badge_center, 6.0, ai_palette::RAIL_BG);
                    painter.circle_filled(badge_center, 4.5, badge_color);
                }

                if response
                    .on_hover_text(tr(TextKey::UiAgentBubbleTooltip))
                    .clicked()
                {
                    clicked = true;
                }
            });
        clicked
    }

    /// Renders the workspace permanently docked inside a right-hand `egui::Panel::right`.
    pub fn show_docked(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
    ) -> Vec<AgentPanelAction> {
        let mut actions = Vec::new();
        let frame = Frame::new()
            .fill(ai_palette::WINDOW_BG)
            .stroke(Stroke::new(1.0, ai_palette::BORDER_SUBTLE))
            .inner_margin(Margin::same(0));
        egui::Panel::right("klyntone_agent_docked_panel")
            .resizable(true)
            .default_size(520.0)
            .min_size(400.0)
            .max_size(760.0)
            .frame(frame)
            .show(ui, |ui| {
                // Claim the exact panel rect and render inside a detached child UI
                // so agent output (audio preview, EQ card, markdown) can never
                // auto-resize the panel; only the user dragging the edge resizes it.
                let rect = ui.available_rect_before_wrap();
                let (allocated, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                let mut child_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(allocated)
                        .layout(Layout::top_down(Align::Min)),
                );
                child_ui.set_clip_rect(allocated);
                actions = Self::show(&mut child_ui, state, icons);
            });
        actions
    }

    /// Renders the expanded floating chat window over the DAW and returns any emitted actions.
    pub fn show_window(
        ctx: &egui::Context,
        state: &mut AgentPanelState,
        icons: &IconSet,
    ) -> Vec<AgentPanelAction> {
        let screen = ctx.content_rect();
        let default_size = Vec2::new(680.0, 560.0);
        let default_pos = egui::pos2(
            (screen.right() - default_size.x - 18.0).max(screen.left() + 8.0),
            (screen.bottom() - default_size.y - 18.0).max(screen.top() + 8.0),
        );
        let frame = Frame::new()
            .fill(ai_palette::WINDOW_BG)
            .stroke(Stroke::new(1.0, ai_palette::BORDER_WINDOW))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(0))
            .shadow(egui::Shadow {
                offset: [0, 14],
                blur: 36,
                spread: 2,
                color: ai_palette::SHADOW_WINDOW,
            });
        let mut actions = Vec::new();
        egui::Window::new(tr(TextKey::UiAgentTitle))
            .id(egui::Id::unique("klyntone_agent_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .movable(true)
            .default_size(default_size)
            .min_size(Vec2::new(440.0, 380.0))
            .max_size(Vec2::new(
                900.0_f32.min((screen.width() - 16.0).max(440.0)),
                820.0_f32.min((screen.height() - 16.0).max(380.0)),
            ))
            .default_pos(default_pos)
            .frame(frame)
            .show(ctx, |ui| {
                // Claim the exact window content rect and render inside a detached
                // child UI so NO output from the agent (preview bar, EQ curve,
                // markdown, tool cards) can ever force the window to resize.
                let rect = ui.available_rect_before_wrap();
                let (allocated, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                let mut child_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(allocated)
                        .layout(Layout::top_down(Align::Min)),
                );
                child_ui.set_clip_rect(allocated);
                actions = Self::show(&mut child_ui, state, icons);
            });
        actions
    }

    /// Renders the panel contents and returns all user-triggered [`AgentPanelAction`]s.
    pub fn show(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
    ) -> Vec<AgentPanelAction> {
        state.sync_tab_flags();
        let mut actions = Vec::new();
        let total_w = ui.available_width().max(280.0);
        let avail_h = ui.available_height().max(260.0);
        ui.set_max_width(total_w);

        let rail_w = NAV_RAIL_WIDTH.min((total_w * 0.30).max(76.0));
        let main_w = (total_w - rail_w).max(180.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            ui.allocate_ui_with_layout(
                Vec2::new(rail_w, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    let bg_rect = ui.max_rect();
                    ui.painter().rect_filled(
                        bg_rect,
                        CornerRadius {
                            nw: 12,
                            sw: 12,
                            ne: 0,
                            se: 0,
                        },
                        ai_palette::RAIL_BG,
                    );
                    // Subtle layered violet ambient glow near bottom-left behind the Ready footer
                    let glow_painter = ui.painter().with_clip_rect(bg_rect);
                    let glow_center =
                        egui::pos2(bg_rect.left() + rail_w * 0.36, bg_rect.bottom() - 26.0);
                    for (r, alpha) in [(74.0, 9), (52.0, 14), (34.0, 20), (18.0, 24)] {
                        glow_painter.circle_filled(
                            glow_center,
                            r,
                            Color32::from_rgba_unmultiplied(
                                ai_palette::VIOLET_PRIMARY.r(),
                                ai_palette::VIOLET_PRIMARY.g(),
                                ai_palette::VIOLET_PRIMARY.b(),
                                alpha,
                            ),
                        );
                    }
                    ui.painter().vline(
                        bg_rect.right() - 0.5,
                        bg_rect.top()..=bg_rect.bottom(),
                        Stroke::new(1.0, ai_palette::BORDER_SUBTLE),
                    );
                    Frame::NONE
                        .inner_margin(Margin::symmetric(8, 12))
                        .show(ui, |ui| {
                            ui.set_max_width((rail_w - 16.0).max(56.0));
                            ui.set_max_height((avail_h - 24.0).max(120.0));
                            Self::show_nav_rail(ui, state, &mut actions);
                        });
                },
            );

            ui.allocate_ui_with_layout(
                Vec2::new(main_w, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    let main_rect = ui.max_rect();
                    ui.painter().rect_filled(
                        main_rect,
                        CornerRadius {
                            nw: 0,
                            sw: 0,
                            ne: 12,
                            se: 12,
                        },
                        ai_palette::WINDOW_BG,
                    );
                    Frame::NONE.inner_margin(Margin::same(12)).show(ui, |ui| {
                        let inner_w = (main_w - 24.0).max(160.0);
                        let inner_h = (avail_h - 24.0).max(120.0);
                        ui.set_max_width(inner_w);
                        ui.set_max_height(inner_h);
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 7.0);
                        Self::show_main_workspace(ui, state, icons, &mut actions);
                    });
                },
            );
        });

        actions
    }

    fn show_nav_rail(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        let rail_inner_w = ui.available_width();
        ui.set_max_width(rail_inner_w);
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 6.0);

        // Top brand emblem (26px) with soft violet halo + crisp 13px semibold label
        ui.vertical_centered(|ui| {
            let (spark_rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            let c = spark_rect.center();
            for (r, alpha) in [(16.0, 22), (13.0, 40)] {
                ui.painter().circle_filled(
                    c,
                    r,
                    Color32::from_rgba_unmultiplied(
                        ai_palette::VIOLET_PRIMARY.r(),
                        ai_palette::VIOLET_PRIMARY.g(),
                        ai_palette::VIOLET_PRIMARY.b(),
                        alpha,
                    ),
                );
            }
            ui.painter()
                .circle_filled(c, 13.0, ai_palette::ELEVATED_CARD_BG);
            ui.painter()
                .circle_stroke(c, 13.0, Stroke::new(1.0, ai_palette::VIOLET_HOVER));
            paint_ai_sparkle_icon(ui.painter(), c, 9.0, ai_palette::VIOLET_SOFT);
            ui.add_space(4.0);
            ui.label(
                RichText::new("Klyntone")
                    .font(font_ui_semibold(13.0))
                    .color(ai_palette::TEXT_PRIMARY),
            );
        });

        ui.add_space(6.0);
        ui.painter().hline(
            ui.available_rect_before_wrap().left()..=ui.available_rect_before_wrap().right(),
            ui.cursor().top(),
            Stroke::new(1.0, ai_palette::BORDER_SUBTLE),
        );
        ui.add_space(6.0);

        let tool_count = state
            .entries
            .iter()
            .filter(|e| matches!(e, AgentChatEntry::ToolCall(_)))
            .count();

        let tabs = [
            (AgentWorkspaceTab::Chat, "Chat", None),
            (AgentWorkspaceTab::History, "History", None),
            (
                AgentWorkspaceTab::Tools,
                "Tools",
                (tool_count > 0).then_some(tool_count),
            ),
            (AgentWorkspaceTab::Project, "Project", None),
            (AgentWorkspaceTab::Settings, "Settings", None),
        ];

        for (tab, label, count) in tabs {
            let active = state.active_tab == tab;
            if Self::nav_rail_tab_button(ui, tab, label, active, count).clicked() {
                state.set_active_tab(tab);
            }
        }

        ui.add_space(4.0);
        ui.painter().hline(
            ui.available_rect_before_wrap().left()..=ui.available_rect_before_wrap().right(),
            ui.cursor().top(),
            Stroke::new(1.0, ai_palette::BORDER_SUBTLE),
        );
        ui.add_space(4.0);

        // Dedicated Hum-to-MIDI action button with singing person icon
        Self::nav_rail_hum_button(ui, state, actions);

        // Bottom rail status: subtle glow + Ready + Safety: Auto + tiny purple waveform glyph
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                paint_mini_waveform_glyph(ui, Vec2::new(12.0, 10.0), ai_palette::VIOLET_SOFT);
                let safety_text = if state.confirm_destructive {
                    "Safety: Confirm"
                } else {
                    "Safety: Auto"
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(safety_text)
                            .font(font_ui(9.5))
                            .color(ai_palette::TEXT_MUTED),
                    )
                    .truncate(),
                );
            });

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot_color, status_label, text_color) = if state.is_busy {
                    (palette::WARNING, "Busy", palette::WARNING)
                } else {
                    (ai_palette::READY_DOT, "Ready", ai_palette::READY_TEXT)
                };
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                ui.painter().circle_filled(
                    dot_rect.center(),
                    4.0,
                    Color32::from_rgba_unmultiplied(
                        dot_color.r(),
                        dot_color.g(),
                        dot_color.b(),
                        64,
                    ),
                );
                ui.painter()
                    .circle_filled(dot_rect.center(), 2.8, dot_color);
                ui.label(
                    RichText::new(status_label)
                        .font(font_ui_medium(10.5))
                        .color(text_color),
                );
            });
        });
    }

    fn nav_rail_tab_button(
        ui: &mut Ui,
        tab: AgentWorkspaceTab,
        label: &str,
        active: bool,
        badge_count: Option<usize>,
    ) -> egui::Response {
        let w = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let painter = ui.painter();
        if active {
            painter.rect_filled(rect, CornerRadius::same(10), ai_palette::VIOLET_DEEP);
            // Subtle top highlight sheen + soft violet inner border
            painter.rect_stroke(
                rect,
                CornerRadius::same(10),
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(
                        ai_palette::VIOLET_HOVER.r(),
                        ai_palette::VIOLET_HOVER.g(),
                        ai_palette::VIOLET_HOVER.b(),
                        120,
                    ),
                ),
                egui::StrokeKind::Inside,
            );
            painter.hline(
                (rect.left() + 8.0)..=(rect.right() - 8.0),
                rect.top() + 1.0,
                Stroke::new(1.0, ai_palette::VIOLET_HOVER),
            );
        } else if response.is_pointer_button_down_on() {
            painter.rect_filled(rect, CornerRadius::same(10), ai_palette::PILL_HOVER_BG);
        } else if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(10), ai_palette::RAIL_HOVER_BG);
        }

        let icon_color = if active {
            Color32::WHITE
        } else if response.hovered() {
            ai_palette::TEXT_SECONDARY
        } else {
            ai_palette::TEXT_MUTED
        };
        let text_color = if active {
            Color32::WHITE
        } else if response.hovered() {
            ai_palette::TEXT_PRIMARY
        } else {
            ai_palette::TEXT_MUTED
        };

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 15.0, rect.center().y),
            Vec2::splat(14.0),
        );
        paint_nav_tab_icon(painter, icon_rect, tab, icon_color);

        let galley = painter.layout_no_wrap(
            label.to_string(),
            if active {
                font_ui_semibold(11.0)
            } else {
                font_ui_medium(11.0)
            },
            text_color,
        );
        let text_pos = egui::pos2(rect.left() + 27.0, rect.center().y - galley.size().y * 0.5);
        painter.galley_with_override_text_color(text_pos, galley, text_color);

        if let Some(count) = badge_count {
            let badge_str = count.to_string();
            let badge_fg = if active {
                Color32::WHITE
            } else {
                ai_palette::VIOLET_SOFT
            };
            let badge_bg = if active {
                ai_palette::VIOLET_PRIMARY
            } else {
                ai_palette::PILL_BG
            };
            let badge_galley = painter.layout_no_wrap(badge_str, font_data(9.0), badge_fg);
            let bw = (badge_galley.size().x + 6.0).max(14.0);
            let bh = 13.0;
            let brect = egui::Rect::from_center_size(
                egui::pos2(rect.right() - bw * 0.5 - 4.0, rect.center().y),
                Vec2::new(bw, bh),
            );
            painter.rect_filled(brect, CornerRadius::same(6), badge_bg);
            painter.galley_with_override_text_color(
                brect.center() - badge_galley.size() * 0.5,
                badge_galley,
                badge_fg,
            );
        }

        response
    }

    fn show_main_workspace(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        Self::show_header(ui, state, icons, actions);
        paint_subtle_divider(ui);

        if let Some((notice, is_error)) = state.status_notice.clone() {
            Self::show_notice_banner(ui, &notice, is_error, &mut state.status_notice);
        }

        if let Some(auth_msg) = state.auth_required_message.clone() {
            Self::show_auth_required_banner(ui, state, &auth_msg, actions);
        }

        if let Some(login_msg) = state.login_status_message.clone() {
            Self::show_login_status_banner(ui, state, &login_msg, actions);
        }

        match state.active_tab {
            AgentWorkspaceTab::Chat => {
                let avail_w = ui.available_width();
                let quick_rows_h = if avail_w < 460.0 { 66.0 } else { 32.0 };
                let voice_h = if state.voice_mode != VoiceCaptureUiMode::Idle {
                    18.0
                } else {
                    0.0
                };
                let bottom_reserve = quick_rows_h + 108.0 + voice_h;
                let chat_height = (ui.available_height() - bottom_reserve).max(96.0);
                ui.allocate_ui(Vec2::new(avail_w, chat_height), |ui| {
                    Self::show_chat_stream(ui, state, icons, actions);
                });

                paint_subtle_divider(ui);
                Self::show_quick_actions(ui, state, actions);
                Self::show_input_area(ui, state, actions);
            }
            AgentWorkspaceTab::History => {
                Self::show_history_view(ui, state, icons, actions);
            }
            AgentWorkspaceTab::Tools => {
                Self::show_tools_view(ui, state);
            }
            AgentWorkspaceTab::Project => {
                Self::show_project_view(ui, state);
            }
            AgentWorkspaceTab::Settings => {
                Self::show_settings_view(ui, state, actions);
            }
        }
    }

    fn show_header(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        // Row 1: Bold 16px Title + New Chat pill + Dock/Float pill + Settings Gear + Collapse
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(TextKey::UiAgentTitle))
                    .font(font_ui_semibold(16.0))
                    .color(ai_palette::TEXT_PRIMARY),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if Self::compact_icon_btn(ui, &icons.minus, tr(TextKey::UiAgentMinimizeTooltip))
                    .clicked()
                {
                    actions.push(AgentPanelAction::ClosePanel);
                }

                let on_settings = state.active_tab == AgentWorkspaceTab::Settings;
                if Self::compact_gear_btn(ui, on_settings, tr(TextKey::UiAgentSettingsTooltip))
                    .clicked()
                {
                    if on_settings {
                        state.set_active_tab(AgentWorkspaceTab::Chat);
                    } else {
                        state.set_active_tab(AgentWorkspaceTab::Settings);
                    }
                }

                let dock_label = if state.is_docked { "Float" } else { "Dock" };
                let dock_tooltip = if state.is_docked {
                    "Undock into a floating window"
                } else {
                    "Dock into the right workspace panel"
                };
                if Self::header_pill_button(ui, dock_label, false)
                    .on_hover_text(dock_tooltip)
                    .clicked()
                {
                    actions.push(AgentPanelAction::ToggleDockMode);
                }

                ui.add_enabled_ui(!state.is_busy, |ui| {
                    let new_chat_label = format!("+ {}", tr(TextKey::UiAgentNewChatBtn));
                    if Self::header_pill_button(ui, &new_chat_label, false)
                        .on_hover_text(tr(TextKey::UiAgentNewChatTooltip))
                        .clicked()
                    {
                        state.set_active_tab(AgentWorkspaceTab::Chat);
                        actions.push(AgentPanelAction::NewChat);
                    }
                });
            });
        });

        // Row 2: Styled dark pill dropdowns [Provider logo + Provider ▾] [Preset ▾] [Model ▾]
        ui.scope(|ui| {
            apply_dropdown_pill_style(ui);
            let row_w = ui.available_width();
            let compact_single_row = row_w >= 410.0;
            if compact_single_row {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    Self::show_provider_preset_selectors(ui, state, actions, true);
                    Self::show_model_selector(ui, state, icons, actions);
                });
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    Self::show_provider_preset_selectors(ui, state, actions, false);
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    Self::show_model_selector(ui, state, icons, actions);
                });
            }
        });

        // Optional ACP CLI status badge + Sign in button
        if let Some(provider) = state.active_provider().cloned()
            && provider.is_acp
        {
            ui.horizontal(|ui| {
                Self::show_acp_cli_badge(ui, &provider);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!state.is_busy, |ui| {
                        if ui_kit::button(ui, ButtonKind::Secondary, tr(TextKey::UiAgentSignInBtn))
                            .on_hover_text(tr(TextKey::UiAgentSignInTooltip))
                            .clicked()
                        {
                            actions.push(AgentPanelAction::LaunchAcpLogin(provider.id));
                        }
                    });
                });
            });
        }

        // Row 3: Green Ready pill + sleek dark context pills with mini glyphs
        Self::show_status_and_context_row(ui, state);
    }

    fn show_provider_preset_selectors(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        actions: &mut Vec<AgentPanelAction>,
        share_with_model: bool,
    ) {
        let selected_provider_label = state
            .active_provider()
            .map(|p| {
                if p.requires_api_key && !p.has_api_key {
                    tr_fmt(TextKey::UiAgentProviderNoKey, &[("name", &p.name)])
                } else {
                    p.name.clone()
                }
            })
            .unwrap_or_else(|| tr(TextKey::UiAgentSelectProvider).to_string());

        ui.add_enabled_ui(!state.is_busy, |ui| {
            let avail = ui.available_width();
            let spacing = ui.spacing().item_spacing.x;
            let logo_badge_w = 20.0;
            if let Some(active) = state.active_provider() {
                show_provider_logo_badge(ui, &active.id, &active.name, logo_badge_w);
            } else {
                show_provider_logo_badge(ui, "", "", logo_badge_w);
            }

            let (provider_w, preset_w) = if share_with_model {
                let pw = (avail * 0.24).clamp(88.0, 148.0);
                let prw = (avail * 0.17).clamp(70.0, 108.0);
                (pw, prw)
            } else {
                let rem = (avail - logo_badge_w - spacing * 2.0 - 24.0).max(140.0);
                let pw = (rem * 0.56).max(80.0);
                let prw = (rem - pw).max(60.0);
                (pw, prw)
            };

            egui::ComboBox::from_id_salt("agent_provider_combo")
                .width(provider_w)
                .truncate()
                .selected_text(selected_provider_label)
                .show_ui(ui, |ui| {
                    let providers = state.providers.clone();
                    for provider in providers {
                        let label = if provider.requires_api_key && !provider.has_api_key {
                            tr_fmt(
                                TextKey::UiAgentProviderKindNoKey,
                                &[("name", &provider.name), ("kind", &provider.kind_label)],
                            )
                        } else {
                            format!("{} [{}]", provider.name, provider.kind_label)
                        };
                        let selected = provider.id == state.selected_provider_id;
                        let clicked = ui
                            .horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                show_provider_logo(ui, &provider.id, &provider.name, 15.0);
                                ui.selectable_label(selected, label).clicked()
                            })
                            .inner;
                        if clicked && !selected {
                            state.selected_provider_id = provider.id.clone();
                            state.selected_model = provider.default_model.clone();
                            state.available_models = provider.models.clone();
                            state.auth_required_message = None;
                            state.login_status_message = None;
                            state.editing_custom_model = false;
                            state.sync_settings_draft_for(&provider.id);
                            actions.push(AgentPanelAction::SelectProvider(provider.id));
                        }
                    }
                });

            let preset_label = state
                .presets
                .iter()
                .find(|p| p.id == state.selected_preset || p.label == state.selected_preset)
                .map(preset_display_label)
                .unwrap_or_else(|| tr(TextKey::UiAgentPresetGeneral));

            egui::ComboBox::from_id_salt("agent_preset_combo")
                .width(preset_w)
                .truncate()
                .selected_text(preset_label)
                .show_ui(ui, |ui| {
                    let presets = state.presets.clone();
                    for preset in presets {
                        let selected = state.selected_preset == preset.id
                            || state.selected_preset == preset.label;
                        if ui
                            .selectable_label(selected, preset_display_label(&preset))
                            .clicked()
                            && !selected
                        {
                            state.selected_preset = preset.id.clone();
                            actions.push(AgentPanelAction::SelectPreset(preset.id));
                        }
                    }
                });
        });
    }

    fn show_model_selector(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        ui.add_enabled_ui(!state.is_busy, |ui| {
            let groups = state.model_groups();
            let (selected_base, selected_effort) = state.selected_model_and_effort();
            let active_group = groups
                .iter()
                .find(|g| g.variants.iter().any(|(_, id)| id == &state.selected_model))
                .or_else(|| groups.iter().find(|g| g.base_name == selected_base))
                .cloned();
            let effort_variants: Vec<(String, String)> = active_group
                .as_ref()
                .map(|g| {
                    g.variants
                        .iter()
                        .filter_map(|(eff, id)| eff.clone().map(|e| (e, id.clone())))
                        .collect()
                })
                .unwrap_or_default();
            let has_effort_selector = !state.editing_custom_model && !effort_variants.is_empty();

            let spacing = ui.spacing().item_spacing.x;
            let spinner_space = if state.is_loading_models {
                14.0 + spacing
            } else {
                0.0
            };
            let effort_w = 64.0;
            let effort_space = if has_effort_selector {
                effort_w + spacing + 14.0
            } else {
                0.0
            };
            let refresh_space = 24.0 + spacing + spinner_space + effort_space + 26.0;
            let selector_width = (ui.available_width() - refresh_space).max(68.0);

            if state.editing_custom_model {
                let edit_width = (selector_width - 26.0).max(60.0);
                let model_edit = ui.add_sized(
                    [edit_width, 22.0],
                    TextEdit::singleline(&mut state.selected_model)
                        .font(font_data(11.5))
                        .hint_text(tr(TextKey::UiAgentModelHint)),
                );
                let enter_pressed =
                    model_edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (enter_pressed || model_edit.lost_focus())
                    && !state.selected_model.trim().is_empty()
                {
                    let trimmed = state.selected_model.trim().to_string();
                    state.selected_model = trimmed.clone();
                    actions.push(AgentPanelAction::SelectModel(trimmed));
                    if enter_pressed {
                        state.editing_custom_model = false;
                    }
                }
                if Self::compact_icon_btn(
                    ui,
                    &icons.chevron_down,
                    tr(TextKey::UiAgentChooseModelsTooltip),
                )
                .clicked()
                {
                    state.editing_custom_model = false;
                }
            } else {
                let selected_label = if state.selected_model.trim().is_empty() {
                    tr(TextKey::UiAgentModelHint).to_string()
                } else if has_effort_selector {
                    selected_base.clone()
                } else {
                    state.model_display_label(&state.selected_model)
                };
                let combo_resp = egui::ComboBox::from_id_salt("agent_model_combo")
                    .width(selector_width)
                    .truncate()
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        if state.is_loading_models {
                            ui.horizontal(|ui| {
                                ui.add(egui::Spinner::new().size(13.0));
                                ui.label(
                                    RichText::new(tr(TextKey::UiAgentLoadingModels))
                                        .font(font_ui(11.5))
                                        .color(palette::N7),
                                );
                            });
                            ui.separator();
                        }

                        if groups.is_empty() {
                            if !state.is_loading_models {
                                ui.label(
                                    RichText::new(tr(TextKey::UiAgentNoCachedModels))
                                        .font(font_ui(11.5))
                                        .color(palette::N7),
                                );
                            }
                        } else {
                            for group in &groups {
                                let is_selected = group
                                    .variants
                                    .iter()
                                    .any(|(_, id)| id == &state.selected_model);
                                if ui.selectable_label(is_selected, &group.base_name).clicked()
                                    && !is_selected
                                {
                                    let chosen_id = group
                                        .pick_variant_for_effort(selected_effort.as_deref())
                                        .to_string();
                                    state.selected_model = chosen_id.clone();
                                    actions.push(AgentPanelAction::SelectModel(chosen_id));
                                }
                            }
                        }

                        ui.separator();
                        if ui
                            .selectable_label(false, tr(TextKey::UiAgentCustomModelOption))
                            .on_hover_text(tr(TextKey::UiAgentCustomModelTooltip))
                            .clicked()
                        {
                            state.editing_custom_model = true;
                        }
                    });

                let is_open = combo_resp.inner.is_some();
                if is_open
                    && !state.model_combo_open
                    && !state.is_loading_models
                    && !state.selected_provider_id.is_empty()
                {
                    state.is_loading_models = true;
                    actions.push(AgentPanelAction::RefreshModels(
                        state.selected_provider_id.clone(),
                    ));
                }
                state.model_combo_open = is_open;

                if has_effort_selector {
                    let current_effort = selected_effort
                        .clone()
                        .unwrap_or_else(|| effort_variants[0].0.clone());
                    egui::ComboBox::from_id_salt("agent_effort_combo")
                        .width(effort_w)
                        .truncate()
                        .selected_text(current_effort)
                        .show_ui(ui, |ui| {
                            for (effort_label, variant_id) in &effort_variants {
                                let selected = *variant_id == state.selected_model;
                                if ui.selectable_label(selected, effort_label).clicked()
                                    && !selected
                                {
                                    state.selected_model = variant_id.clone();
                                    actions.push(AgentPanelAction::SelectModel(variant_id.clone()));
                                }
                            }
                        })
                        .response
                        .on_hover_text(tr(TextKey::UiAgentEffortLabel));
                }
            }

            if state.is_loading_models {
                ui.add(egui::Spinner::new().size(14.0))
                    .on_hover_text(tr(TextKey::UiAgentLoadingModels));
            }

            ui.add_enabled_ui(!state.is_loading_models, |ui| {
                let tooltip = if state.is_loading_models {
                    tr(TextKey::UiAgentRefreshingModelsTooltip)
                } else {
                    tr(TextKey::UiAgentRefreshModelsTooltip)
                };
                if Self::compact_icon_btn(ui, &icons.refresh, tooltip).clicked() {
                    state.is_loading_models = true;
                    actions.push(AgentPanelAction::RefreshModels(
                        state.selected_provider_id.clone(),
                    ));
                }
            });
        });
    }

    fn show_status_and_context_row(ui: &mut Ui, state: &AgentPanelState) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            let (fill, border, dot_color, text_color, status_text) = if state.is_busy {
                (
                    ai_palette::BUSY_FILL,
                    ai_palette::BUSY_BORDER,
                    palette::WARNING,
                    palette::WARNING,
                    "Working",
                )
            } else {
                (
                    ai_palette::READY_FILL,
                    ai_palette::READY_BORDER,
                    ai_palette::READY_DOT,
                    ai_palette::READY_TEXT,
                    "Ready",
                )
            };
            let live_tip = if state.live_connected {
                tr(TextKey::UiAgentLiveConnected)
            } else {
                tr(TextKey::UiAgentLiveOffline)
            };
            let status_chip_resp = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(radius::PILL))
                .inner_margin(Margin::symmetric(9, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.2, dot_color);
                        ui.label(
                            RichText::new(status_text)
                                .font(font_ui_medium(10.5))
                                .color(text_color),
                        );
                    });
                })
                .response;
            status_chip_resp.on_hover_text(live_tip);

            for chip_label in &state.context_chips {
                paint_context_chip_pill(ui, chip_label.as_str());
            }
        });
    }

    fn show_acp_cli_badge(ui: &mut Ui, provider: &ProviderOption) {
        let cmd = provider
            .acp_command
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("acp");
        if provider.acp_binary_found {
            let label = tr_fmt(TextKey::UiAgentAcpCliFound, &[("cmd", cmd)]);
            let path_display = provider.acp_binary_path.as_deref().unwrap_or(cmd);
            let tooltip = tr_fmt(
                TextKey::UiAgentAcpCliFoundTooltip,
                &[("path", path_display)],
            );
            ui_kit::chip(ui, label.as_str(), ChipTone::Success).on_hover_text(tooltip);
        } else {
            let tooltip = tr_fmt(TextKey::UiAgentAcpCliMissingTooltip, &[("cmd", cmd)]);
            ui_kit::chip(ui, tr(TextKey::UiAgentAcpCliMissing), ChipTone::Danger)
                .on_hover_text(tooltip);
        }
    }

    fn show_auth_required_banner(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        message: &str,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        Frame::new()
            .fill(palette::N2.lerp_to_gamma(palette::WARNING, 0.16))
            .stroke(Stroke::new(1.5, palette::WARNING))
            .corner_radius(CornerRadius::same(radius::PANEL))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui_kit::badge(ui, tr(TextKey::UiAgentAuthRequiredTitle), ChipTone::Warning);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            state.auth_required_message = None;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(message)
                            .font(font_ui(11.5))
                            .color(palette::N9),
                    )
                    .wrap()
                    .selectable(true),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui_kit::button(ui, ButtonKind::Primary, tr(TextKey::UiAgentSignInBtn))
                        .on_hover_text(tr(TextKey::UiAgentSignInTooltip))
                        .clicked()
                    {
                        actions.push(AgentPanelAction::LaunchAcpLogin(
                            state.selected_provider_id.clone(),
                        ));
                    }
                    ui.add_enabled_ui(!state.is_loading_models, |ui| {
                        if ui_kit::button(
                            ui,
                            ButtonKind::Secondary,
                            tr(TextKey::UiAgentRefreshModelsBtn),
                        )
                        .on_hover_text(tr(TextKey::UiAgentRefreshModelsTooltip))
                        .clicked()
                        {
                            state.is_loading_models = true;
                            actions.push(AgentPanelAction::RefreshModels(
                                state.selected_provider_id.clone(),
                            ));
                        }
                    });
                });
            });
    }

    fn show_login_status_banner(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        message: &str,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        Frame::new()
            .fill(palette::N1.lerp_to_gamma(palette::A500, 0.14))
            .stroke(Stroke::new(1.0, palette::A500))
            .corner_radius(CornerRadius::same(radius::CONTROL))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let text_width = (ui.available_width() - 26.0).max(80.0);
                    ui.allocate_ui(Vec2::new(text_width, 0.0), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(message)
                                    .font(font_ui(11.5))
                                    .color(palette::N9),
                            )
                            .wrap(),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if ui.small_button("×").clicked() {
                            state.login_status_message = None;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.add_enabled_ui(!state.is_loading_models, |ui| {
                    if ui_kit::button(
                        ui,
                        ButtonKind::Secondary,
                        tr(TextKey::UiAgentRefreshModelsBtn),
                    )
                    .clicked()
                    {
                        state.is_loading_models = true;
                        actions.push(AgentPanelAction::RefreshModels(
                            state.selected_provider_id.clone(),
                        ));
                    }
                });
            });
    }

    fn show_notice_banner(
        ui: &mut Ui,
        message: &str,
        is_error: bool,
        notice_slot: &mut Option<(String, bool)>,
    ) {
        let border = if is_error {
            palette::DANGER
        } else {
            palette::A500
        };
        let fill = if is_error {
            palette::N1.lerp_to_gamma(palette::DANGER, 0.12)
        } else {
            palette::N1.lerp_to_gamma(palette::A500, 0.12)
        };
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(radius::CONTROL))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(message)
                            .font(font_ui(11.5))
                            .color(palette::N9),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            *notice_slot = None;
                        }
                    });
                });
            });
    }

    fn show_chat_stream(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        let stream_w = (ui.available_width() - 8.0).max(120.0);
        let scroll = ScrollArea::vertical()
            .id_salt("agent_chat_scroll")
            .auto_shrink([false, false])
            .stick_to_bottom(true);

        scroll.show(ui, |ui| {
            ui.set_width(stream_w);
            ui.set_max_width(stream_w);
            if state.entries.is_empty() && state.pending_approvals.is_empty() {
                Self::show_welcome_greeting(ui, stream_w);
            }

            let mut undo_clicked = false;
            let mut toggle_preview_clicked = false;
            let total_entries = state.entries.len();
            let can_undo_now = state.can_undo && !state.is_busy;
            let preview_playing = state.preview_playing;
            let mut idx = 0;
            while idx < total_entries {
                if matches!(state.entries[idx], AgentChatEntry::ToolCall(_)) {
                    let run_start = idx;
                    while idx < total_entries
                        && matches!(state.entries[idx], AgentChatEntry::ToolCall(_))
                    {
                        idx += 1;
                    }
                    Self::show_tool_call_run(
                        ui,
                        &mut state.entries[run_start..idx],
                        &mut state.expanded_tool_groups,
                    );
                    ui.add_space(4.0);
                    continue;
                }

                // Gather preceding tool calls in the same turn for the applied-operations card.
                let mut turn_ops: Vec<(String, Option<String>, ToolCallStatus)> = Vec::new();
                if matches!(state.entries[idx], AgentChatEntry::Assistant { .. }) {
                    let mut scan = idx;
                    while scan > 0 {
                        scan -= 1;
                        match &state.entries[scan] {
                            AgentChatEntry::ToolCall(card) => {
                                let (tool_name, hint) = abbreviate_tool_call(
                                    &card.name,
                                    &card.arguments_summary,
                                    &card.arguments_pretty,
                                );
                                turn_ops.push((tool_name, hint, card.status));
                            }
                            AgentChatEntry::User { .. } | AgentChatEntry::Assistant { .. } => {
                                break;
                            }
                            AgentChatEntry::SystemError { .. } => {}
                        }
                    }
                    turn_ops.reverse();
                }

                match &state.entries[idx] {
                    AgentChatEntry::User {
                        text,
                        context_chips,
                    } => {
                        Self::show_user_entry(ui, stream_w, text, context_chips);
                    }
                    AgentChatEntry::Assistant {
                        turn_id,
                        text,
                        mutated,
                        streaming,
                    } => {
                        let card_key = if turn_id.is_empty() {
                            format!("idx-{idx}")
                        } else {
                            format!("{turn_id}-{idx}")
                        };
                        let outcome = Self::show_assistant_entry(
                            ui,
                            stream_w,
                            &card_key,
                            text,
                            *mutated,
                            *streaming,
                            can_undo_now,
                            preview_playing,
                            &turn_ops,
                            &mut state.collapsed_applied_cards,
                            icons,
                        );
                        if outcome.undo_clicked {
                            undo_clicked = true;
                        }
                        if outcome.preview_clicked {
                            toggle_preview_clicked = true;
                        }
                    }
                    AgentChatEntry::SystemError { message } => {
                        Self::show_error_entry(ui, message);
                    }
                    AgentChatEntry::ToolCall(_) => unreachable!(),
                }
                ui.add_space(10.0);
                idx += 1;
            }

            if undo_clicked {
                actions.push(AgentPanelAction::UndoLastTurn);
            }
            if toggle_preview_clicked {
                actions.push(AgentPanelAction::TogglePreviewPlayback);
            }

            // Pending destructive approvals banner
            let approval_ids: Vec<PendingApproval> = state.pending_approvals.clone();
            for (idx, pending) in approval_ids.iter().enumerate() {
                if let Some(decision) = Self::show_approval_banner(
                    ui,
                    pending,
                    &mut state.pending_approvals[idx].expanded,
                ) {
                    actions.push(AgentPanelAction::RespondApproval {
                        call_id: pending.call_id.clone(),
                        approved: decision,
                    });
                }
                ui.add_space(4.0);
            }

            if state.scroll_to_bottom {
                ui.scroll_to_cursor(Some(Align::BOTTOM));
                state.scroll_to_bottom = false;
            }
        });
    }

    fn show_welcome_greeting(ui: &mut Ui, stream_w: f32) {
        let avatar_size = 30.0;
        let gap = 10.0;
        let bubble_w = (stream_w - avatar_size - gap - 32.0).max(100.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            paint_spark_avatar(ui, avatar_size);
            Frame::new()
                .fill(ai_palette::CARD_BG)
                .stroke(Stroke::new(1.0, ai_palette::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(bubble_w);
                        ui.set_max_width(bubble_w);
                        ui.label(
                            RichText::new("¡Hola! ¿En qué puedo ayudarte hoy?")
                                .font(font_ui_semibold(13.5))
                                .color(ai_palette::TEXT_PRIMARY),
                        );
                        ui.add_space(5.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Puedo analizar tu mezcla, aplicar EQ o compresión, generar progresiones y melodías, o convertir tus ideas tarareadas en MIDI.",
                                )
                                .font(font_ui(12.0))
                                .color(ai_palette::TEXT_MUTED),
                            )
                            .wrap(),
                        );
                    });
                });
        });
    }

    fn show_user_entry(ui: &mut Ui, stream_w: f32, text: &str, context_chips: &[String]) {
        let avatar_size = 28.0;
        let gap = 10.0;
        let max_bubble_w = ((stream_w - avatar_size - gap - 32.0) * 0.86).max(100.0);
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            paint_user_avatar(ui, avatar_size);
            Frame::new()
                .fill(ai_palette::USER_BUBBLE_BG)
                .stroke(Stroke::new(1.0, ai_palette::BORDER_PILL))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    ui.set_max_width(max_bubble_w);
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(text)
                                    .font(font_ui(12.5))
                                    .color(ai_palette::TEXT_PRIMARY),
                            )
                            .wrap()
                            .selectable(true),
                        );
                        if !context_chips.is_empty() {
                            ui.add_space(5.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(context_chips.join(" · "))
                                        .font(font_data(9.5))
                                        .color(ai_palette::TEXT_MUTED),
                                )
                                .wrap(),
                            );
                        }
                    });
                });
        });
    }

    fn show_assistant_entry(
        ui: &mut Ui,
        stream_w: f32,
        card_key: &str,
        text: &str,
        mutated: bool,
        streaming: bool,
        can_undo: bool,
        preview_playing: bool,
        turn_ops: &[(String, Option<String>, ToolCallStatus)],
        collapsed_applied_cards: &mut HashSet<String>,
        icons: &IconSet,
    ) -> AssistantEntryOutcome {
        let mut outcome = AssistantEntryOutcome::default();
        let avatar_size = 30.0;
        let gap = 10.0;
        let bubble_w = (stream_w - avatar_size - gap - 32.0).max(100.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            paint_spark_avatar(ui, avatar_size);
            Frame::new()
                .fill(ai_palette::CARD_BG)
                .stroke(Stroke::new(1.0, ai_palette::BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(bubble_w);
                        ui.set_max_width(bubble_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr(TextKey::UiAgentTitle))
                                    .font(font_ui_semibold(11.0))
                                    .color(ai_palette::VIOLET_SOFT),
                            );
                            if streaming {
                                ui_kit::badge(
                                    ui,
                                    tr(TextKey::UiAgentStatusStreaming),
                                    ChipTone::Accent,
                                );
                            } else if mutated {
                                ui_kit::badge(
                                    ui,
                                    tr(TextKey::UiAgentStatusModified),
                                    ChipTone::Success,
                                );
                            }
                            if !streaming {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if !text.trim().is_empty()
                                        && Self::compact_icon_btn(ui, &icons.copy, "Copy").clicked()
                                    {
                                        ui.ctx().copy_text(text.to_string());
                                    }
                                    if mutated {
                                        ui.add_enabled_ui(can_undo, |ui| {
                                            if Self::header_pill_button(
                                                ui,
                                                tr(TextKey::UiAgentUndoTurnBtn),
                                                false,
                                            )
                                            .on_hover_text(tr(TextKey::UiAgentUndoTurnTooltip))
                                            .clicked()
                                            {
                                                outcome.undo_clicked = true;
                                            }
                                        });
                                    }
                                });
                            }
                        });

                        if !text.trim().is_empty() {
                            ui.add_space(5.0);
                            crate::markdown::show_markdown(ui, text);
                        }

                        if mutated && !streaming {
                            ui.add_space(8.0);
                            if Self::show_audio_preview_bar(ui, preview_playing) {
                                outcome.preview_clicked = true;
                            }
                        }

                        let has_completed_tools = turn_ops
                            .iter()
                            .any(|(_, _, st)| *st == ToolCallStatus::Success);
                        if !streaming && (mutated || has_completed_tools) {
                            ui.add_space(8.0);
                            if Self::show_applied_ops_card(
                                ui,
                                card_key,
                                text,
                                mutated,
                                can_undo,
                                turn_ops,
                                collapsed_applied_cards,
                            ) {
                                outcome.undo_clicked = true;
                            }
                        }
                    });
                });
        });
        outcome
    }

    fn show_applied_ops_card(
        ui: &mut Ui,
        card_key: &str,
        assistant_text: &str,
        mutated: bool,
        can_undo: bool,
        turn_ops: &[(String, Option<String>, ToolCallStatus)],
        collapsed_cards: &mut HashSet<String>,
    ) -> bool {
        let mut undo_clicked = false;
        let is_collapsed = collapsed_cards.contains(card_key);
        let success_ops: Vec<String> = turn_ops
            .iter()
            .filter(|(_, _, st)| *st == ToolCallStatus::Success)
            .map(|(name, hint, _)| format_human_operation(name, hint.as_deref()))
            .collect();

        Frame::new()
            .fill(ai_palette::ELEVATED_CARD_BG)
            .stroke(Stroke::new(1.0, ai_palette::BORDER_CARD_INNER))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let arrow = if is_collapsed { "▸" } else { "▾" };
                let header_resp = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        paint_sliders_glyph(ui, Vec2::splat(13.0), ai_palette::VIOLET_SOFT);
                        let title_r = ui.label(
                            RichText::new("Cambios aplicados")
                                .font(font_ui_semibold(11.5))
                                .color(ai_palette::TEXT_PRIMARY),
                        );
                        let count_r = ui.label(
                            RichText::new(format!(
                                "({}) {arrow}",
                                success_ops.len().max(usize::from(mutated))
                            ))
                            .font(font_data(10.0))
                            .color(ai_palette::READY_TEXT),
                        );
                        title_r.union(count_r)
                    })
                    .inner
                    .interact(Sense::click());
                if header_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if header_resp.clicked() {
                    if is_collapsed {
                        collapsed_cards.remove(card_key);
                    } else {
                        collapsed_cards.insert(card_key.to_string());
                    }
                }

                if is_collapsed {
                    return;
                }

                ui.add_space(6.0);
                let inner_w = ui.available_width();
                let show_curve = inner_w >= 260.0 && is_dsp_or_mix_turn(turn_ops, assistant_text);

                if show_curve {
                    let divider_gap = 13.0;
                    let curve_w = (inner_w * 0.46).clamp(124.0, 200.0);
                    let left_w = (inner_w - curve_w - divider_gap).max(110.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui(Vec2::new(left_w, 0.0), |ui| {
                            ui.set_max_width(left_w);
                            if Self::show_applied_ops_list(ui, &success_ops, can_undo) {
                                undo_clicked = true;
                            }
                        });
                        ui.add_space(6.0);
                        let (div_rect, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 82.0), Sense::hover());
                        ui.painter().vline(
                            div_rect.center().x,
                            div_rect.top()..=div_rect.bottom(),
                            Stroke::new(1.0, ai_palette::BORDER_CARD_INNER),
                        );
                        ui.add_space(6.0);
                        paint_eq_curve_preview(ui, Vec2::new(curve_w, 82.0), assistant_text);
                    });
                } else if Self::show_applied_ops_list(ui, &success_ops, can_undo) {
                    undo_clicked = true;
                }
            });
        undo_clicked
    }

    fn show_applied_ops_list(ui: &mut Ui, ops: &[String], can_undo: bool) -> bool {
        let mut undo_clicked = false;
        if ops.is_empty() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                paint_green_check_circle(ui, 13.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(tr(TextKey::UiAgentAppliedChanges))
                            .font(font_ui(11.0))
                            .color(ai_palette::TEXT_SECONDARY),
                    )
                    .wrap(),
                );
            });
        } else {
            for op in ops.iter().take(6) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    paint_green_check_circle(ui, 13.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(op)
                                .font(font_ui(11.0))
                                .color(ai_palette::TEXT_SECONDARY),
                        )
                        .truncate(),
                    );
                });
            }
            if ops.len() > 6 {
                ui.label(
                    RichText::new(format!("+{} más…", ops.len() - 6))
                        .font(font_data(10.0))
                        .color(ai_palette::TEXT_MUTED),
                );
            }
        }

        if can_undo {
            ui.add_space(6.0);
            if Self::header_pill_button(ui, "Deshacer turno", false)
                .on_hover_text(tr(TextKey::UiAgentUndoTurnTooltip))
                .clicked()
            {
                undo_clicked = true;
            }
        }
        undo_clicked
    }

    fn show_audio_preview_bar(ui: &mut Ui, preview_playing: bool) -> bool {
        let mut toggled = false;
        if preview_playing {
            ui.ctx().request_repaint_after(Duration::from_millis(70));
        }
        Frame::new()
            .fill(ai_palette::PREVIEW_BAR_BG)
            .stroke(Stroke::new(1.0, ai_palette::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 9.0;
                    if paint_play_stop_circle(ui, 30.0, preview_playing)
                        .on_hover_text("Audition changes in context")
                        .clicked()
                    {
                        toggled = true;
                    }
                    ui.label(
                        RichText::new("Preview mix")
                            .font(font_ui_medium(11.5))
                            .color(ai_palette::TEXT_PRIMARY),
                    );
                    let readout_w = 42.0;
                    let spacing = ui.spacing().item_spacing.x;
                    let wave_w = (ui.available_width() - readout_w - spacing * 2.0).max(36.0);
                    paint_waveform_preview(ui, Vec2::new(wave_w, 22.0), preview_playing);

                    let elapsed = if preview_playing {
                        let secs = (ui.ctx().input(|i| i.time) as u64) % 8;
                        format!("0:{secs:02}")
                    } else {
                        "0:08".to_string()
                    };
                    ui.label(RichText::new(elapsed).font(font_data(10.5)).color(
                        if preview_playing {
                            ai_palette::VIOLET_SOFT
                        } else {
                            ai_palette::TEXT_MUTED
                        },
                    ));
                });
            });
        toggled
    }

    fn show_tool_call_run(
        ui: &mut Ui,
        entries: &mut [AgentChatEntry],
        expanded_groups: &mut HashSet<String>,
    ) {
        let count = entries.len();
        let group_key = match entries.first() {
            Some(AgentChatEntry::ToolCall(card)) => card.call_id.clone(),
            _ => return,
        };
        let has_running = entries.iter().any(|e| {
            matches!(
                e,
                AgentChatEntry::ToolCall(c) if c.status == ToolCallStatus::Running
            )
        });
        let has_error = entries.iter().any(|e| {
            matches!(
                e,
                AgentChatEntry::ToolCall(c) if c.status == ToolCallStatus::Error
            )
        });
        let is_expanded = expanded_groups.contains(&group_key);

        // Collapse multi-step bursts (both while running and once completed) into a single sleek line.
        if count >= 2 && !has_error && !is_expanded {
            let count_str = count.to_string();
            let summary_head = tr_fmt(TextKey::UiAgentStepsSummary, &[("count", &count_str)]);

            if has_running {
                ui.ctx().request_repaint_after(Duration::from_millis(50));
                let active_tool = entries
                    .iter()
                    .rev()
                    .find_map(|e| match e {
                        AgentChatEntry::ToolCall(c) if c.status == ToolCallStatus::Running => Some(
                            abbreviate_tool_call(
                                &c.name,
                                &c.arguments_summary,
                                &c.arguments_pretty,
                            )
                            .0,
                        ),
                        _ => None,
                    })
                    .unwrap_or_default();
                let running_label = tr_fmt(TextKey::UiAgentRunningTool, &[("tool", &active_tool)]);
                let t = ui.ctx().input(|i| i.time);
                let shimmer = ((t * 4.0).sin() * 0.5 + 0.5) as f32;
                let color = palette::N7.lerp_to_gamma(palette::N9, shimmer);
                let text = format!(">_ {summary_head} · {running_label}");
                let resp = ui.add(
                    egui::Label::new(RichText::new(text).font(font_ui(11.0)).color(color))
                        .truncate()
                        .sense(Sense::click()),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp
                    .on_hover_text(tr(TextKey::UiAgentExpandDetailsTooltip))
                    .clicked()
                {
                    expanded_groups.insert(group_key);
                }
                return;
            }

            let preview_names: Vec<String> = entries
                .iter()
                .filter_map(|e| match e {
                    AgentChatEntry::ToolCall(c) => Some(
                        abbreviate_tool_call(&c.name, &c.arguments_summary, &c.arguments_pretty).0,
                    ),
                    _ => None,
                })
                .take(3)
                .collect();
            let preview = if count > 3 {
                format!("{}…", preview_names.join(", "))
            } else {
                preview_names.join(", ")
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let text = format!("▸ {summary_head} · {preview}");
                let resp = ui.add(
                    egui::Label::new(RichText::new(text).font(font_ui(11.0)).color(palette::N7))
                        .truncate()
                        .sense(Sense::click()),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp
                    .on_hover_text(tr(TextKey::UiAgentExpandDetailsTooltip))
                    .clicked()
                {
                    expanded_groups.insert(group_key);
                }
            });
            return;
        }

        // Optional collapse header when an expanded multi-step run is open
        if count >= 2 && is_expanded {
            let count_str = count.to_string();
            let summary_head = tr_fmt(TextKey::UiAgentStepsSummary, &[("count", &count_str)]);
            let resp = ui.add(
                egui::Label::new(
                    RichText::new(format!("▾ {summary_head}"))
                        .font(font_ui(11.0))
                        .color(palette::N7),
                )
                .sense(Sense::click()),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp
                .on_hover_text(tr(TextKey::UiAgentCollapseDetailsTooltip))
                .clicked()
            {
                expanded_groups.remove(&group_key);
            }
        }

        for entry in entries.iter_mut() {
            if let AgentChatEntry::ToolCall(card) = entry {
                Self::show_compact_tool_row(ui, card);
            }
        }
    }

    fn show_compact_tool_row(ui: &mut Ui, card: &mut ToolCallCardState) {
        let (tool_label, hint) =
            abbreviate_tool_call(&card.name, &card.arguments_summary, &card.arguments_pretty);

        let is_running = card.status == ToolCallStatus::Running;
        if is_running {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }

        let (prefix, prefix_color, main_text, text_color) = match card.status {
            ToolCallStatus::Running => {
                let t = ui.ctx().input(|i| i.time);
                let shimmer = ((t * 4.0).sin() * 0.5 + 0.5) as f32;
                let color = palette::N7.lerp_to_gamma(palette::N9, shimmer);
                let running_label = tr_fmt(TextKey::UiAgentRunningTool, &[("tool", &tool_label)]);
                (">_", palette::N7, running_label, color)
            }
            ToolCallStatus::Success => ("✓", palette::N6, tool_label, palette::N7),
            ToolCallStatus::Error => ("×", palette::DANGER, tool_label, palette::DANGER),
        };

        let line = match hint {
            Some(ref h) if !h.is_empty() => format!("{main_text}  {h}"),
            _ => main_text,
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(2.0);
            ui.label(
                RichText::new(prefix)
                    .font(font_data(11.0))
                    .color(prefix_color),
            );
            let resp = ui.add(
                egui::Label::new(RichText::new(line).font(font_ui(11.5)).color(text_color))
                    .truncate()
                    .sense(Sense::click()),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let tooltip = if card.expanded {
                tr(TextKey::UiAgentCollapseDetailsTooltip)
            } else {
                tr(TextKey::UiAgentExpandDetailsTooltip)
            };
            if resp.on_hover_text(tooltip).clicked() {
                card.expanded = !card.expanded;
            }
        });

        if card.expanded {
            ui.indent(egui::Id::unique(&card.call_id).with("details"), |ui| {
                if !card.arguments_pretty.is_empty() {
                    ui.label(
                        RichText::new(tr(TextKey::UiAgentArgumentsLabel))
                            .font(font_ui_semibold(10.0))
                            .color(palette::N7),
                    );
                    Self::show_json_block(ui, &card.arguments_pretty);
                }
                if let Some(result) = &card.result_pretty {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(tr(TextKey::UiAgentResultLabel))
                            .font(font_ui_semibold(10.0))
                            .color(palette::N7),
                    );
                    Self::show_json_block(ui, result);
                }
            });
        }
    }

    fn show_json_block(ui: &mut Ui, json_text: &str) {
        Frame::new()
            .fill(ai_palette::EQ_PLOT_BG)
            .stroke(Stroke::new(1.0, ai_palette::BORDER_CARD_INNER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut text = json_text;
                ui.add(
                    TextEdit::multiline(&mut text)
                        .font(font_data(10.5))
                        .text_color(ai_palette::TEXT_SECONDARY)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .frame(Frame::NONE),
                );
            });
    }

    fn show_error_entry(ui: &mut Ui, message: &str) {
        Frame::new()
            .fill(ai_palette::CARD_BG.lerp_to_gamma(palette::DANGER, 0.14))
            .stroke(Stroke::new(1.0, palette::DANGER))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(tr(TextKey::UiAgentErrorLabel))
                        .font(font_ui_semibold(10.5))
                        .color(palette::DANGER),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(message)
                            .font(font_ui(11.5))
                            .color(ai_palette::TEXT_PRIMARY),
                    )
                    .wrap()
                    .selectable(true),
                );
            });
    }

    fn show_approval_banner(
        ui: &mut Ui,
        pending: &PendingApproval,
        expanded: &mut bool,
    ) -> Option<bool> {
        let mut decision = None;
        Frame::new()
            .fill(palette::N2.lerp_to_gamma(palette::WARNING, 0.14))
            .stroke(Stroke::new(1.5, palette::WARNING))
            .corner_radius(CornerRadius::same(radius::PANEL))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui_kit::badge(ui, tr(TextKey::UiAgentApprovalRequired), ChipTone::Warning);
                    ui.label(
                        RichText::new(&pending.name)
                            .font(font_data(11.5))
                            .color(palette::N9),
                    );
                });
                if !pending.arguments_summary.is_empty() {
                    ui.label(
                        RichText::new(&pending.arguments_summary)
                            .font(font_data(10.5))
                            .color(palette::N7),
                    );
                }
                if !pending.arguments_pretty.is_empty() {
                    if ui
                        .small_button(if *expanded {
                            tr(TextKey::UiAgentHideParams)
                        } else {
                            tr(TextKey::UiAgentInspectParams)
                        })
                        .clicked()
                    {
                        *expanded = !*expanded;
                    }
                    if *expanded {
                        Self::show_json_block(ui, &pending.arguments_pretty);
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui_kit::button(ui, ButtonKind::Primary, tr(TextKey::UiAgentApproveBtn))
                        .clicked()
                    {
                        decision = Some(true);
                    }
                    if ui_kit::button(ui, ButtonKind::Danger, tr(TextKey::UiAgentDenyBtn)).clicked()
                    {
                        decision = Some(false);
                    }
                });
            });
        decision
    }

    fn show_quick_actions(
        ui: &mut Ui,
        state: &AgentPanelState,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        let enabled = !state.is_busy;
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                let quick_items = [
                    (
                        QuickActionKind::Eq,
                        "Aplicar EQ",
                        "Analizá la pista seleccionada o la mezcla actual y aplicá un EQ suave para mejorar claridad y calidez.",
                    ),
                    (
                        QuickActionKind::Compression,
                        "Aplicar Compresión",
                        "Aplicá compresión musical equilibrada a la pista seleccionada para controlar dinámica sin perder pegada.",
                    ),
                    (
                        QuickActionKind::AnalyzeMix,
                        "Analizar Mezcla",
                        "Analizá el balance tonal, sonoridad (LUFS) y dinámica de la mezcla actual y sugerí mejoras concretas.",
                    ),
                ];
                for (kind, label, prompt) in quick_items {
                    if Self::quick_action_pill(ui, kind, label).clicked() {
                        actions.push(AgentPanelAction::SendPrompt(prompt.to_string()));
                    }
                }

                let more_items = [
                    (
                        "Generar progresión de acordes",
                        "Generá una progresión de acordes musicalmente coherente para el proyecto actual.",
                    ),
                    (
                        "Crear melodía complementaria",
                        "Creá una melodía complementaria acorde a la tonalidad y tempo actuales.",
                    ),
                    (
                        "Masterizar bus Master",
                        "Analizá el bus Master y aplicá una cadena de masterización limpia y equilibrada.",
                    ),
                    (
                        "Limpiar graves (high-pass)",
                        "Aplicá un filtro high-pass suave en las pistas que no necesitan subgraves para limpiar la mezcla.",
                    ),
                ];
                ui.scope(|ui| {
                    let style = ui.style_mut();
                    style.spacing.button_padding = Vec2::new(12.0, 7.0);
                    style.visuals.window_fill = ai_palette::ELEVATED_CARD_BG;
                    style.visuals.window_stroke = Stroke::new(1.0, ai_palette::BORDER_PILL);
                    style.visuals.widgets.inactive.weak_bg_fill = ai_palette::CARD_BG;
                    style.visuals.widgets.inactive.bg_fill = ai_palette::CARD_BG;
                    style.visuals.widgets.inactive.bg_stroke =
                        Stroke::new(1.0, ai_palette::BORDER_PILL);
                    style.visuals.widgets.inactive.fg_stroke =
                        Stroke::new(1.0, ai_palette::TEXT_SECONDARY);
                    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(16);
                    style.visuals.widgets.hovered.weak_bg_fill = ai_palette::PILL_HOVER_BG;
                    style.visuals.widgets.hovered.bg_fill = ai_palette::PILL_HOVER_BG;
                    style.visuals.widgets.hovered.bg_stroke =
                        Stroke::new(1.0, ai_palette::BORDER_FOCUS);
                    style.visuals.widgets.hovered.fg_stroke =
                        Stroke::new(1.0, ai_palette::TEXT_PRIMARY);
                    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(16);
                    style.visuals.widgets.active.weak_bg_fill = ai_palette::PILL_HOVER_BG;
                    style.visuals.widgets.active.bg_fill = ai_palette::PILL_HOVER_BG;
                    style.visuals.widgets.active.bg_stroke =
                        Stroke::new(1.0, ai_palette::BORDER_FOCUS);
                    style.visuals.widgets.active.corner_radius = CornerRadius::same(16);
                    ui.menu_button(
                        RichText::new("Más ▾")
                            .font(font_ui_medium(11.0))
                            .color(ai_palette::TEXT_SECONDARY),
                        |ui| {
                            for (label, prompt) in more_items {
                                if ui.button(label).clicked() {
                                    actions.push(AgentPanelAction::SendPrompt(prompt.to_string()));
                                    ui.close();
                                }
                            }
                        },
                    );
                });
            });
        });
    }

    fn show_input_area(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        let composer_id = egui::Id::unique("klyntone_agent_composer_edit");
        let is_focused = ui.ctx().memory(|m| m.has_focus(composer_id));
        let border_color = if is_focused {
            ai_palette::BORDER_FOCUS
        } else {
            ai_palette::BORDER_DROPDOWN
        };

        let mut enter_pressed = false;
        let container_w = ui.available_width();
        Frame::new()
            .fill(ai_palette::ELEVATED_CARD_BG)
            .stroke(Stroke::new(1.0, border_color))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                let inner_w = (container_w - 22.0).max(120.0);
                ui.set_max_width(inner_w);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    // Reserve space for TextEdit's internal margin (8px) + spacing + right buttons.
                    let right_controls_w = if state.is_busy {
                        46.0
                    } else {
                        120.0
                    };
                    let edit_w = (inner_w - right_controls_w).max(60.0);

                    let prompt_resp = ui
                        .scope(|ui| {
                            ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
                            ui.visuals_mut().selection.bg_fill =
                                ai_palette::VIOLET_DEEP.gamma_multiply(0.55);
                            ui.add(
                                TextEdit::multiline(&mut state.draft_prompt)
                                    .id(composer_id)
                                    .desired_width(edit_w)
                                    .desired_rows(2)
                                    .font(font_ui(12.5))
                                    .text_color(ai_palette::TEXT_PRIMARY)
                                    .hint_text(
                                        RichText::new("Preguntale algo a Klyntone AI...")
                                            .color(ai_palette::TEXT_MUTED),
                                    )
                                    .frame(Frame::NONE)
                                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                            )
                        })
                        .inner;

                    enter_pressed = prompt_resp.has_focus()
                        && ui.input(|i| {
                            i.key_pressed(Key::Enter)
                                && !i.modifiers.shift
                                && !i.modifiers.command
                                && !i.modifiers.alt
                        });

                    if state.is_busy {
                        if Self::composer_cancel_button(ui)
                            .on_hover_text(tr(TextKey::UiAgentCancelBtn))
                            .clicked()
                        {
                            actions.push(AgentPanelAction::CancelTurn);
                        }
                    } else {
                        let rec_stt = state.voice_mode == VoiceCaptureUiMode::RecordingStt;
                        let stt_enabled = matches!(
                            state.voice_mode,
                            VoiceCaptureUiMode::Idle | VoiceCaptureUiMode::RecordingStt
                        );
                        ui.add_enabled_ui(stt_enabled, |ui| {
                            if Self::composer_icon_action_btn(
                                ui,
                                ComposerIconKind::Mic,
                                rec_stt,
                            )
                            .on_hover_text(
                                "Dictar por micrófono (Speech-to-Text con Whisper local o API personalizada)",
                            )
                            .clicked()
                            {
                                actions.push(AgentPanelAction::ToggleVoiceStt);
                            }
                        });

                        let can_send = !state.draft_prompt.trim().is_empty();
                        let send_clicked = Self::composer_send_button(ui, can_send)
                            .on_hover_text(tr(TextKey::UiAgentSendBtn))
                            .clicked();
                        if (send_clicked || enter_pressed) && can_send {
                            let prompt = state.draft_prompt.trim().to_string();
                            state.draft_prompt.clear();
                            actions.push(AgentPanelAction::SendPrompt(prompt));
                        }
                    }
                });
            });

        // Compact footer line below composer: shield + Safety: Auto ▾ on left, live VU meter on right
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_enabled_ui(!state.is_busy, |ui| {
                if Self::safety_footer_pill(ui, state.confirm_destructive)
                    .on_hover_text(if state.confirm_destructive {
                        tr(TextKey::UiAgentConfirmDestructiveTooltip)
                    } else {
                        tr(TextKey::UiAgentAutoModeTooltip)
                    })
                    .clicked()
                {
                    state.confirm_destructive = !state.confirm_destructive;
                    actions.push(AgentPanelAction::SetApprovalMode(state.confirm_destructive));
                }
            });

            if state.voice_mode != VoiceCaptureUiMode::Idle {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if matches!(
                        state.voice_mode,
                        VoiceCaptureUiMode::RecordingStt | VoiceCaptureUiMode::RecordingHum
                    ) {
                        let meter_w = ui.available_width().clamp(36.0, 120.0);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(meter_w, 7.0), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(rect, CornerRadius::same(3), ai_palette::EQ_PLOT_BG);
                        // Map linear RMS to perceptual dB (-55..0 dBFS) so soft speech/humming
                        // visibly animates the live mic meter.
                        let level_db = if state.voice_level > 1e-4 {
                            20.0 * state.voice_level.log10()
                        } else {
                            -60.0
                        };
                        let perceptual = ((level_db + 55.0) / 55.0).clamp(0.0, 1.0);
                        let fill_w = rect.width() * perceptual;
                        if fill_w > 1.0 {
                            let fill_rect = egui::Rect::from_min_size(
                                rect.min,
                                Vec2::new(fill_w, rect.height()),
                            );
                            let color = if perceptual > 0.85 {
                                palette::DANGER
                            } else if perceptual > 0.60 {
                                palette::WARNING
                            } else {
                                ai_palette::READY_DOT
                            };
                            painter.rect_filled(fill_rect, CornerRadius::same(3), color);
                        }
                    }
                    let status_text = match state.voice_mode {
                        VoiceCaptureUiMode::RecordingStt => {
                            if state.voice_device_name.is_empty() {
                                format!("REC Voz · {:.1}s", state.voice_elapsed_secs)
                            } else {
                                format!(
                                    "REC Voz · {:.1}s · {}",
                                    state.voice_elapsed_secs, state.voice_device_name
                                )
                            }
                        }
                        VoiceCaptureUiMode::RecordingHum => {
                            if state.voice_device_name.is_empty() {
                                format!("REC Melodía · {:.1}s", state.voice_elapsed_secs)
                            } else {
                                format!(
                                    "REC Melodía · {:.1}s · {}",
                                    state.voice_elapsed_secs, state.voice_device_name
                                )
                            }
                        }
                        VoiceCaptureUiMode::Transcribing => "Transcribiendo audio...".to_string(),
                        VoiceCaptureUiMode::AnalyzingHum => "Analizando tarareo...".to_string(),
                        VoiceCaptureUiMode::Idle => String::new(),
                    };
                    ui.label(
                        RichText::new(status_text)
                            .font(font_data(10.0))
                            .color(ai_palette::TEXT_SECONDARY),
                    );
                });
            }
        });
    }

    fn show_settings_view(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        ScrollArea::vertical()
            .id_salt("agent_settings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());

                ui.horizontal(|ui| {
                    if ui_kit::button(ui, ButtonKind::Secondary, tr(TextKey::UiAgentBackToChat))
                        .clicked()
                    {
                        state.set_active_tab(AgentWorkspaceTab::Chat);
                    }
                    ui.label(
                        RichText::new(tr(TextKey::UiAgentSettingsTitle))
                            .font(font_ui_semibold(13.0))
                            .color(palette::N9),
                    );
                });

                ui.add_space(6.0);
                ui_kit::section_header(ui, tr(TextKey::UiAgentApprovalMode));
                ui.horizontal(|ui| {
                    let auto_selected = !state.confirm_destructive;
                    if ui
                        .selectable_label(auto_selected, tr(TextKey::UiAgentAutoMode))
                        .on_hover_text(tr(TextKey::UiAgentAutoModeTooltip))
                        .clicked()
                        && !auto_selected
                    {
                        state.confirm_destructive = false;
                        actions.push(AgentPanelAction::SetApprovalMode(false));
                    }
                    let confirm_selected = state.confirm_destructive;
                    if ui
                        .selectable_label(confirm_selected, tr(TextKey::UiAgentConfirmDestructive))
                        .on_hover_text(tr(TextKey::UiAgentConfirmDestructiveTooltip))
                        .clicked()
                        && !confirm_selected
                    {
                        state.confirm_destructive = true;
                        actions.push(AgentPanelAction::SetApprovalMode(true));
                    }
                });

                ui.add_space(8.0);
                ui_kit::section_header(ui, tr(TextKey::UiAgentProviderConfigHeading));

                if state.settings_draft.provider_id.is_empty()
                    && !state.selected_provider_id.is_empty()
                {
                    let id = state.selected_provider_id.clone();
                    state.sync_settings_draft_for(&id);
                }

                let draft_provider = state
                    .provider_by_id(&state.settings_draft.provider_id)
                    .cloned();
                let draft_provider_name = draft_provider
                    .as_ref()
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| tr(TextKey::UiAgentSelectProvider).to_string());

                ui.horizontal(|ui| {
                    let spacing = ui.spacing().item_spacing.x;
                    let logo_badge_w = 22.0;
                    if let Some(p) = &draft_provider {
                        show_provider_logo_badge(ui, &p.id, &p.name, logo_badge_w);
                    } else {
                        show_provider_logo_badge(ui, "", "", logo_badge_w);
                    }
                    let combo_w = (ui.available_width() - spacing - 4.0).max(120.0);
                    egui::ComboBox::from_id_salt("agent_settings_provider_combo")
                        .width(combo_w)
                        .truncate()
                        .selected_text(draft_provider_name)
                        .show_ui(ui, |ui| {
                            let providers = state.providers.clone();
                            for provider in providers {
                                let selected = provider.id == state.settings_draft.provider_id;
                                let clicked = ui
                                    .horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        show_provider_logo(ui, &provider.id, &provider.name, 15.0);
                                        ui.selectable_label(
                                            selected,
                                            format!("{} [{}]", provider.name, provider.kind_label),
                                        )
                                        .clicked()
                                    })
                                    .inner;
                                if clicked && !selected {
                                    state.sync_settings_draft_for(&provider.id);
                                }
                            }
                        });
                });

                if let Some(provider) = draft_provider {
                    ui.add_space(6.0);
                    if !provider.is_acp {
                        ui.label(
                            RichText::new(tr(TextKey::UiAgentBaseUrl))
                                .font(font_ui_medium(11.5))
                                .color(palette::N7),
                        );
                        ui.add(
                            TextEdit::singleline(&mut state.settings_draft.base_url)
                                .desired_width(f32::INFINITY)
                                .font(font_data(11.5))
                                .hint_text("https://api.openai.com/v1"),
                        );
                    } else {
                        ui.label(
                            RichText::new(tr(TextKey::UiAgentAcpCommand))
                                .font(font_ui_medium(11.5))
                                .color(palette::N7),
                        );
                        ui.add(
                            TextEdit::singleline(&mut state.settings_draft.acp_command)
                                .desired_width(f32::INFINITY)
                                .font(font_data(11.5))
                                .hint_text("claude"),
                        );

                        ui.label(
                            RichText::new(tr(TextKey::UiAgentAcpArgs))
                                .font(font_ui_medium(11.5))
                                .color(palette::N7),
                        );
                        ui.add(
                            TextEdit::singleline(&mut state.settings_draft.acp_args)
                                .desired_width(f32::INFINITY)
                                .font(font_data(11.5))
                                .hint_text("--acp"),
                        );
                    }

                    ui.label(
                        RichText::new(tr(TextKey::UiAgentDefaultModel))
                            .font(font_ui_medium(11.5))
                            .color(palette::N7),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.settings_draft.default_model)
                            .desired_width(f32::INFINITY)
                            .font(font_data(11.5)),
                    );

                    ui.add_space(4.0);
                    if ui_kit::button(ui, ButtonKind::Primary, tr(TextKey::UiAgentSaveSettingsBtn))
                        .clicked()
                    {
                        let base_url = if provider.is_acp {
                            None
                        } else {
                            let trimmed = state.settings_draft.base_url.trim();
                            (!trimmed.is_empty()).then(|| trimmed.to_string())
                        };
                        let acp_command = if provider.is_acp {
                            let trimmed = state.settings_draft.acp_command.trim();
                            (!trimmed.is_empty()).then(|| trimmed.to_string())
                        } else {
                            None
                        };
                        let acp_args = if provider.is_acp {
                            state
                                .settings_draft
                                .acp_args
                                .split_whitespace()
                                .map(ToString::to_string)
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let default_model = state.settings_draft.default_model.trim().to_string();
                        actions.push(AgentPanelAction::UpdateProviderConfig {
                            provider_id: provider.id.clone(),
                            base_url,
                            default_model,
                            acp_command,
                            acp_args,
                        });
                    }

                    if !provider.is_acp {
                        ui.add_space(10.0);
                        ui_kit::section_header(ui, tr(TextKey::UiAgentKeySection));
                        ui.horizontal(|ui| {
                            if provider.has_api_key {
                                ui_kit::chip(ui, tr(TextKey::UiAgentKeyStored), ChipTone::Success);
                            } else if provider.requires_api_key {
                                ui_kit::chip(
                                    ui,
                                    tr(TextKey::UiAgentKeyRequired),
                                    ChipTone::Warning,
                                );
                            } else {
                                ui_kit::chip(
                                    ui,
                                    tr(TextKey::UiAgentKeyOptional),
                                    ChipTone::Neutral,
                                );
                            }
                        });

                        ui.add_space(4.0);
                        ui.add(
                            TextEdit::singleline(&mut state.settings_draft.api_key_input)
                                .password(true)
                                .desired_width(f32::INFINITY)
                                .font(font_data(11.5))
                                .hint_text(tr(TextKey::UiAgentKeyHint)),
                        );

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let can_save_key =
                                !state.settings_draft.api_key_input.trim().is_empty();
                            ui.add_enabled_ui(can_save_key, |ui| {
                                if ui_kit::button(
                                    ui,
                                    ButtonKind::Primary,
                                    tr(TextKey::UiAgentSaveKeyBtn),
                                )
                                .clicked()
                                {
                                    let api_key =
                                        state.settings_draft.api_key_input.trim().to_string();
                                    state.settings_draft.api_key_input.clear();
                                    actions.push(AgentPanelAction::SaveApiKey {
                                        provider_id: provider.id.clone(),
                                        api_key,
                                    });
                                }
                            });
                            ui.add_enabled_ui(provider.has_api_key, |ui| {
                                if ui_kit::button(
                                    ui,
                                    ButtonKind::Danger,
                                    tr(TextKey::UiAgentDeleteKeyBtn),
                                )
                                .clicked()
                                {
                                    state.settings_draft.api_key_input.clear();
                                    actions.push(AgentPanelAction::DeleteApiKey {
                                        provider_id: provider.id.clone(),
                                    });
                                }
                            });
                        });
                    } else {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            Self::show_acp_cli_badge(ui, &provider);
                            if ui_kit::button(
                                ui,
                                ButtonKind::Primary,
                                tr(TextKey::UiAgentSignInBtn),
                            )
                            .on_hover_text(tr(TextKey::UiAgentSignInTooltip))
                            .clicked()
                            {
                                actions.push(AgentPanelAction::LaunchAcpLogin(provider.id.clone()));
                            }
                        });
                    }
                }

                // Speech-to-Text (STT) settings section
                ui.add_space(12.0);
                ui_kit::section_header(ui, "Voz / Speech-to-Text (STT)");

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Micrófono")
                            .font(font_ui_medium(11.5))
                            .color(palette::N7),
                    );
                    let current_mic = state
                        .stt_draft
                        .selected_input_device
                        .as_deref()
                        .unwrap_or("Predeterminado del sistema");
                    let combo_w = (ui.available_width() - 8.0).clamp(110.0, 260.0);
                    egui::ComboBox::from_id_salt("agent_stt_mic_device")
                        .selected_text(current_mic)
                        .width(combo_w)
                        .truncate()
                        .show_ui(ui, |ui| {
                            let is_default = state.stt_draft.selected_input_device.is_none();
                            if ui
                                .selectable_label(is_default, "Predeterminado del sistema")
                                .clicked()
                                && !is_default
                            {
                                state.stt_draft.selected_input_device = None;
                                actions.push(AgentPanelAction::SelectInputDevice(None));
                            }
                            let devices = state.stt_draft.input_devices.clone();
                            for dev in devices {
                                let sel = state.stt_draft.selected_input_device.as_deref()
                                    == Some(dev.as_str());
                                if ui.selectable_label(sel, &dev).clicked() && !sel {
                                    state.stt_draft.selected_input_device = Some(dev.clone());
                                    actions.push(AgentPanelAction::SelectInputDevice(Some(dev)));
                                }
                            }
                        });
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let local_sel = state.stt_draft.use_local_whisper;
                    if ui
                        .selectable_label(local_sel, "Whisper local")
                        .on_hover_text("Usa whisper-cli offline con modelos GGML descargables")
                        .clicked()
                    {
                        state.stt_draft.use_local_whisper = true;
                    }
                    if ui
                        .selectable_label(!local_sel, "API personalizada")
                        .on_hover_text(
                            "Conecta tu propio endpoint OpenAI-compatible (OpenAI, Groq, faster-whisper, etc.)",
                        )
                        .clicked()
                    {
                        state.stt_draft.use_local_whisper = false;
                    }
                });

                ui.add_space(4.0);
                if state.stt_draft.use_local_whisper {
                    ui.horizontal(|ui| {
                        if state.stt_draft.whisper_binary_detected {
                            ui_kit::chip(ui, "whisper-cli OK", ChipTone::Success);
                        } else {
                            ui_kit::chip(ui, "Falta whisper-cli", ChipTone::Warning);
                        }
                        if state.stt_draft.whisper_model_installed {
                            ui_kit::chip(ui, "Modelo instalado", ChipTone::Success);
                        } else {
                            ui_kit::chip(ui, "Modelo no descargado", ChipTone::Neutral);
                        }
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Modelo")
                                .font(font_ui_medium(11.5))
                                .color(palette::N7),
                        );
                        egui::ComboBox::from_id_salt("agent_stt_whisper_model")
                            .selected_text(&state.stt_draft.whisper_model)
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for m in ["tiny", "base", "small"] {
                                    ui.selectable_value(
                                        &mut state.stt_draft.whisper_model,
                                        m.to_string(),
                                        m,
                                    );
                                }
                            });

                        let downloading = state.stt_draft.download_progress.is_some();
                        ui.add_enabled_ui(!downloading, |ui| {
                            if ui_kit::button(ui, ButtonKind::Secondary, "Descargar modelo")
                                .clicked()
                            {
                                actions.push(AgentPanelAction::DownloadWhisperModel(
                                    state.stt_draft.whisper_model.clone(),
                                ));
                            }
                        });
                    });

                    if let Some(pct) = state.stt_draft.download_progress {
                        ui.add(
                            egui::ProgressBar::new(pct.clamp(0.0, 1.0))
                                .show_percentage()
                                .desired_width(ui.available_width()),
                        );
                    }

                    ui.label(
                        RichText::new("Ruta de whisper-cli (opcional)")
                            .font(font_ui_medium(11.0))
                            .color(palette::N7),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.stt_draft.whisper_binary_path)
                            .desired_width(f32::INFINITY)
                            .font(font_data(11.0))
                            .hint_text("Auto-detectar en PATH (whisper-cli)"),
                    );
                } else {
                    ui.label(
                        RichText::new("Base URL (OpenAI-compatible)")
                            .font(font_ui_medium(11.0))
                            .color(palette::N7),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.stt_draft.api_base_url)
                            .desired_width(f32::INFINITY)
                            .font(font_data(11.0))
                            .hint_text("https://api.openai.com/v1"),
                    );
                    ui.label(
                        RichText::new("Modelo STT")
                            .font(font_ui_medium(11.0))
                            .color(palette::N7),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.stt_draft.api_model)
                            .desired_width(f32::INFINITY)
                            .font(font_data(11.0))
                            .hint_text("whisper-1"),
                    );
                    ui.label(
                        RichText::new("API Key (opcional para servidores locales)")
                            .font(font_ui_medium(11.0))
                            .color(palette::N7),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.stt_draft.api_key_input)
                            .password(true)
                            .desired_width(f32::INFINITY)
                            .font(font_data(11.0))
                            .hint_text("sk-..."),
                    );
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Idioma")
                            .font(font_ui_medium(11.0))
                            .color(palette::N7),
                    );
                    egui::ComboBox::from_id_salt("agent_stt_language")
                        .selected_text(&state.stt_draft.language)
                        .width(96.0)
                        .show_ui(ui, |ui| {
                            for lang in ["auto", "es", "en", "fr", "zh"] {
                                ui.selectable_value(
                                    &mut state.stt_draft.language,
                                    lang.to_string(),
                                    lang,
                                );
                            }
                        });
                    if ui_kit::button(ui, ButtonKind::Primary, "Guardar STT").clicked() {
                        actions.push(AgentPanelAction::SaveSttSettings);
                    }
                });
            });
    }

    fn show_history_view(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        ui.horizontal(|ui| {
            if ui_kit::button(ui, ButtonKind::Secondary, tr(TextKey::UiAgentBackToChat)).clicked() {
                state.set_active_tab(AgentWorkspaceTab::Chat);
            }
            ui.label(
                RichText::new(tr(TextKey::UiAgentHistoryTitle))
                    .font(font_ui_semibold(13.0))
                    .color(palette::N9),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(!state.is_busy, |ui| {
                    if ui_kit::button(ui, ButtonKind::Primary, tr(TextKey::UiAgentNewChatBtn))
                        .clicked()
                    {
                        state.set_active_tab(AgentWorkspaceTab::Chat);
                        actions.push(AgentPanelAction::NewChat);
                    }
                });
            });
        });
        ui.add_space(6.0);

        let stream_w = (ui.available_width() - 12.0).max(120.0);
        ScrollArea::vertical()
            .id_salt("agent_history_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(stream_w);
                if state.saved_threads.is_empty() {
                    ui_kit::panel_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new(tr(TextKey::UiAgentHistoryEmpty))
                                .font(font_ui(11.5))
                                .color(palette::N7),
                        );
                    });
                    return;
                }

                let threads = state.saved_threads.clone();
                for thread in threads {
                    let border = if thread.is_active {
                        ai_palette::VIOLET_PRIMARY
                    } else {
                        ai_palette::BORDER_SUBTLE
                    };
                    let fill = if thread.is_active {
                        ai_palette::CARD_BG.lerp_to_gamma(ai_palette::VIOLET_DEEP, 0.18)
                    } else {
                        ai_palette::CARD_BG
                    };
                    Frame::new()
                        .fill(fill)
                        .stroke(Stroke::new(1.0, border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width((stream_w - 20.0).max(100.0));
                            ui.horizontal(|ui| {
                                let text_w = (ui.available_width() - 28.0).max(80.0);
                                let resp = ui
                                    .allocate_ui(Vec2::new(text_w, 0.0), |ui| {
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            let title_resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(&thread.title)
                                                        .font(font_ui_medium(12.0))
                                                        .color(palette::N9),
                                                )
                                                .truncate()
                                                .sense(Sense::click()),
                                            );
                                            let turns_label = if thread.turn_count == 1 {
                                                tr(TextKey::UiAgentHistoryTurnsOne).to_string()
                                            } else {
                                                let count_str = thread.turn_count.to_string();
                                                tr_fmt(
                                                    TextKey::UiAgentHistoryTurnsMany,
                                                    &[("count", &count_str)],
                                                )
                                            };
                                            let meta = if thread.model.trim().is_empty() {
                                                turns_label
                                            } else {
                                                let (base_model, _) =
                                                    parse_model_effort(&thread.model, None);
                                                format!("{turns_label} · {base_model}")
                                            };
                                            let meta_resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(meta)
                                                        .font(font_ui(10.5))
                                                        .color(palette::N7),
                                                )
                                                .truncate()
                                                .sense(Sense::click()),
                                            );
                                            title_resp.union(meta_resp)
                                        })
                                        .inner
                                    })
                                    .inner;
                                if resp.hovered() && !state.is_busy {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() && !state.is_busy {
                                    state.set_active_tab(AgentWorkspaceTab::Chat);
                                    actions.push(AgentPanelAction::SelectSavedThread(
                                        thread.id.clone(),
                                    ));
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add_enabled_ui(!state.is_busy, |ui| {
                                        if Self::compact_icon_btn(
                                            ui,
                                            &icons.trash,
                                            tr(TextKey::UiAgentHistoryDeleteTooltip),
                                        )
                                        .clicked()
                                        {
                                            actions.push(AgentPanelAction::DeleteSavedThread(
                                                thread.id.clone(),
                                            ));
                                        }
                                    });
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            });
    }

    fn show_tools_view(ui: &mut Ui, state: &mut AgentPanelState) {
        let mut total = 0usize;
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        for entry in &state.entries {
            if let AgentChatEntry::ToolCall(card) = entry {
                total += 1;
                match card.status {
                    ToolCallStatus::Success => succeeded += 1,
                    ToolCallStatus::Error => failed += 1,
                    ToolCallStatus::Running => {}
                }
            }
        }

        ui.horizontal(|ui| {
            if ui_kit::button(ui, ButtonKind::Secondary, tr(TextKey::UiAgentBackToChat)).clicked() {
                state.set_active_tab(AgentWorkspaceTab::Chat);
            }
            ui.label(
                RichText::new("Tools")
                    .font(font_ui_semibold(13.0))
                    .color(palette::N9),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui_kit::badge(
                    ui,
                    format!("{total} total · {succeeded} ok · {failed} err"),
                    if failed > 0 {
                        ChipTone::Warning
                    } else {
                        ChipTone::Neutral
                    },
                );
            });
        });
        ui.add_space(6.0);

        let stream_w = (ui.available_width() - 10.0).max(120.0);
        ScrollArea::vertical()
            .id_salt("agent_tools_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(stream_w);
                ui.set_max_width(stream_w);
                if total == 0 {
                    ui_kit::panel_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new("No tool calls executed in this conversation yet.")
                                .font(font_ui(12.0))
                                .color(palette::N7),
                        );
                    });
                    return;
                }

                for entry in &mut state.entries {
                    let AgentChatEntry::ToolCall(card) = entry else {
                        continue;
                    };
                    let (tool_label, hint) = abbreviate_tool_call(
                        &card.name,
                        &card.arguments_summary,
                        &card.arguments_pretty,
                    );
                    let (status_label, status_tone) = match card.status {
                        ToolCallStatus::Running => {
                            (tr(TextKey::UiAgentStatusRunning), ChipTone::Accent)
                        }
                        ToolCallStatus::Success => {
                            (tr(TextKey::UiAgentStatusSuccess), ChipTone::Success)
                        }
                        ToolCallStatus::Error => {
                            (tr(TextKey::UiAgentStatusError), ChipTone::Danger)
                        }
                    };

                    Frame::new()
                        .fill(ai_palette::CARD_BG)
                        .stroke(Stroke::new(1.0, ai_palette::BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.set_width((stream_w - 24.0).max(100.0));
                            ui.horizontal(|ui| {
                                ui_kit::badge(ui, status_label, status_tone);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&tool_label)
                                            .font(font_data(11.5))
                                            .color(palette::N9),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let btn_lbl = if card.expanded {
                                        "▾ JSON"
                                    } else {
                                        "▸ JSON"
                                    };
                                    if Self::compact_pill_button(ui, btn_lbl, card.expanded)
                                        .clicked()
                                    {
                                        card.expanded = !card.expanded;
                                    }
                                });
                            });

                            let summary_text =
                                hint.as_deref().filter(|s| !s.is_empty()).or_else(|| {
                                    let s = card.arguments_summary.trim();
                                    (!s.is_empty()).then_some(s)
                                });
                            if let Some(summary) = summary_text {
                                ui.add_space(3.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(summary)
                                            .font(font_ui(11.0))
                                            .color(palette::N7),
                                    )
                                    .truncate(),
                                );
                            }

                            if card.expanded {
                                ui.add_space(6.0);
                                if !card.arguments_pretty.is_empty() {
                                    ui.label(
                                        RichText::new(tr(TextKey::UiAgentArgumentsLabel))
                                            .font(font_ui_semibold(10.0))
                                            .color(palette::N7),
                                    );
                                    Self::show_json_block(ui, &card.arguments_pretty);
                                }
                                if let Some(result) = &card.result_pretty {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(tr(TextKey::UiAgentResultLabel))
                                            .font(font_ui_semibold(10.0))
                                            .color(palette::N7),
                                    );
                                    Self::show_json_block(ui, result);
                                }
                            }
                        });
                    ui.add_space(4.0);
                }
            });
    }

    fn show_project_view(ui: &mut Ui, state: &mut AgentPanelState) {
        ui.horizontal(|ui| {
            if ui_kit::button(ui, ButtonKind::Secondary, tr(TextKey::UiAgentBackToChat)).clicked() {
                state.set_active_tab(AgentWorkspaceTab::Chat);
            }
            ui.label(
                RichText::new("Project Overview")
                    .font(font_ui_semibold(13.0))
                    .color(palette::N9),
            );
        });
        ui.add_space(6.0);

        let stream_w = (ui.available_width() - 10.0).max(120.0);
        ScrollArea::vertical()
            .id_salt("agent_project_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(stream_w);
                ui.set_max_width(stream_w);

                // Project metadata card
                Frame::new()
                    .fill(ai_palette::CARD_BG)
                    .stroke(Stroke::new(1.0, ai_palette::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width((stream_w - 24.0).max(100.0));
                        let proj_title = if state.project_name.trim().is_empty() {
                            "Untitled Project"
                        } else {
                            state.project_name.trim()
                        };
                        ui.label(
                            RichText::new(proj_title)
                                .font(font_ui_semibold(13.0))
                                .color(palette::N9),
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                            let tempo_str = format!("{:.1} BPM", state.project_tempo_bpm.max(1.0));
                            ui_kit::chip(ui, tempo_str.as_str(), ChipTone::Accent);
                            let ts = if state.project_time_sig.trim().is_empty() {
                                "4/4"
                            } else {
                                state.project_time_sig.trim()
                            };
                            ui_kit::chip(ui, ts, ChipTone::Neutral);
                            ui_kit::chip(
                                ui,
                                format!("{} tracks", state.project_tracks_summary.len()).as_str(),
                                ChipTone::Neutral,
                            );
                        });

                        if !state.context_chips.is_empty() {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                for chip_label in &state.context_chips {
                                    ui_kit::chip(ui, chip_label.as_str(), ChipTone::Neutral);
                                }
                            });
                        }
                    });

                ui.add_space(8.0);
                ui_kit::section_header(ui, "Tracks");

                if state.project_tracks_summary.is_empty() {
                    ui_kit::panel_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new("No tracks loaded in the project summary yet.")
                                .font(font_ui(11.5))
                                .color(palette::N7),
                        );
                    });
                    return;
                }

                for track in &state.project_tracks_summary {
                    let border = if track.selected {
                        ai_palette::VIOLET_PRIMARY
                    } else {
                        ai_palette::BORDER_SUBTLE
                    };
                    let fill = if track.selected {
                        ai_palette::CARD_BG.lerp_to_gamma(ai_palette::VIOLET_DEEP, 0.18)
                    } else {
                        ai_palette::CARD_BG
                    };
                    Frame::new()
                        .fill(fill)
                        .stroke(Stroke::new(1.0, border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width((stream_w - 24.0).max(100.0));
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&track.name)
                                            .font(font_ui_medium(12.0))
                                            .color(palette::N9),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if track.solo {
                                        paint_track_flag_badge(ui, "S", palette::SOLO);
                                    }
                                    if track.muted {
                                        paint_track_flag_badge(ui, "M", palette::MUTE);
                                    }
                                    ui_kit::badge(
                                        ui,
                                        format!("{} FX", track.fx_count),
                                        ChipTone::Neutral,
                                    );
                                    ui_kit::badge(
                                        ui,
                                        track.kind.as_str(),
                                        if track.selected {
                                            ChipTone::Accent
                                        } else {
                                            ChipTone::Neutral
                                        },
                                    );
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            });
    }

    fn quick_action_pill(ui: &mut Ui, kind: QuickActionKind, label: &str) -> egui::Response {
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            font_ui_medium(11.0),
            ai_palette::TEXT_SECONDARY,
        );
        let icon_w = 13.0;
        let gap = 6.0;
        let size = Vec2::new(galley.size().x + icon_w + gap + 22.0, 30.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if response.hovered() && ui.is_enabled() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let (fill, border, fg, icon_fg) = if !ui.is_enabled() {
            (
                ai_palette::ELEVATED_CARD_BG,
                ai_palette::BORDER_SUBTLE,
                ai_palette::TEXT_MUTED,
                ai_palette::TEXT_MUTED,
            )
        } else if response.is_pointer_button_down_on() {
            (
                ai_palette::VIOLET_DEEP,
                ai_palette::VIOLET_HOVER,
                Color32::WHITE,
                Color32::WHITE,
            )
        } else if response.hovered() {
            (
                ai_palette::PILL_HOVER_BG,
                ai_palette::BORDER_FOCUS,
                ai_palette::TEXT_PRIMARY,
                ai_palette::VIOLET_NODE,
            )
        } else {
            (
                ai_palette::CARD_BG,
                ai_palette::BORDER_PILL,
                ai_palette::TEXT_SECONDARY,
                ai_palette::VIOLET_SOFT,
            )
        };
        ui.painter().rect_filled(rect, CornerRadius::same(16), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(16),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 11.0 + icon_w * 0.5, rect.center().y),
            Vec2::splat(icon_w),
        );
        match kind {
            QuickActionKind::Eq => paint_sliders_in_rect(ui.painter(), icon_rect, icon_fg),
            QuickActionKind::Compression => {
                paint_mini_waveform_in_rect(ui.painter(), icon_rect, icon_fg)
            }
            QuickActionKind::AnalyzeMix => paint_spectrum_in_rect(ui.painter(), icon_rect, icon_fg),
        }

        let text_pos = egui::pos2(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter()
            .galley_with_override_text_color(text_pos, galley, fg);
        response
    }

    fn header_pill_button(ui: &mut Ui, label: &str, active: bool) -> egui::Response {
        Self::pill_button_sized(ui, label, active, 8, 24.0, 16.0)
    }

    fn compact_pill_button(ui: &mut Ui, label: &str, active: bool) -> egui::Response {
        Self::pill_button_sized(ui, label, active, 11, 22.0, 14.0)
    }

    fn pill_button_sized(
        ui: &mut Ui,
        label: &str,
        active: bool,
        corner_radius: u8,
        height: f32,
        horiz_pad: f32,
    ) -> egui::Response {
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            font_ui_medium(10.5),
            ai_palette::TEXT_SECONDARY,
        );
        let size = Vec2::new(galley.size().x + horiz_pad, height);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if response.hovered() && ui.is_enabled() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let (fill, border, fg) = if !ui.is_enabled() {
            (
                ai_palette::ELEVATED_CARD_BG,
                ai_palette::BORDER_SUBTLE,
                ai_palette::TEXT_MUTED,
            )
        } else if active || response.is_pointer_button_down_on() {
            (
                ai_palette::VIOLET_DEEP,
                ai_palette::VIOLET_HOVER,
                Color32::WHITE,
            )
        } else if response.hovered() {
            (
                ai_palette::PILL_HOVER_BG,
                ai_palette::VIOLET_HOVER,
                ai_palette::TEXT_PRIMARY,
            )
        } else {
            (
                ai_palette::PILL_BG,
                ai_palette::BORDER_PILL,
                ai_palette::TEXT_SECONDARY,
            )
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(corner_radius), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(corner_radius),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        ui.painter().galley_with_override_text_color(
            rect.center() - galley.size() * 0.5,
            galley,
            fg,
        );
        response
    }

    fn composer_icon_action_btn(
        ui: &mut Ui,
        kind: ComposerIconKind,
        recording: bool,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
        if response.hovered() && ui.is_enabled() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let (fill, border, fg) = if !ui.is_enabled() {
            (
                ai_palette::ELEVATED_CARD_BG,
                ai_palette::BORDER_SUBTLE,
                ai_palette::TEXT_MUTED,
            )
        } else if recording {
            (
                Color32::from_rgba_unmultiplied(
                    palette::DANGER.r(),
                    palette::DANGER.g(),
                    palette::DANGER.b(),
                    44,
                ),
                palette::DANGER,
                palette::DANGER,
            )
        } else if response.is_pointer_button_down_on() {
            (
                ai_palette::VIOLET_DEEP,
                ai_palette::VIOLET_HOVER,
                Color32::WHITE,
            )
        } else if response.hovered() {
            (
                ai_palette::PILL_HOVER_BG,
                ai_palette::BORDER_FOCUS,
                ai_palette::TEXT_PRIMARY,
            )
        } else {
            (
                ai_palette::CARD_BG,
                ai_palette::BORDER_PILL,
                ai_palette::TEXT_SECONDARY,
            )
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(14.0));
        match kind {
            ComposerIconKind::Mic => paint_mic_glyph(ui.painter(), icon_rect, fg, recording),
        }
        response
    }

    fn nav_rail_hum_button(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        let rec_hum = state.voice_mode == VoiceCaptureUiMode::RecordingHum;
        let analyzing = state.voice_mode == VoiceCaptureUiMode::AnalyzingHum;
        let enabled = !state.is_busy
            && matches!(
                state.voice_mode,
                VoiceCaptureUiMode::Idle | VoiceCaptureUiMode::RecordingHum
            );
        let width = ui.available_width().max(64.0);
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(width, 36.0),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if response.hovered() && enabled {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let (fill, border, icon_color, text_color) = if rec_hum {
            (
                palette::DANGER.gamma_multiply(0.9),
                palette::DANGER,
                Color32::WHITE,
                Color32::WHITE,
            )
        } else if analyzing {
            (
                ai_palette::VIOLET_PRIMARY.gamma_multiply(0.55),
                ai_palette::VIOLET_HOVER,
                ai_palette::VIOLET_SOFT,
                ai_palette::TEXT_PRIMARY,
            )
        } else if response.hovered() && enabled {
            (
                ai_palette::PILL_HOVER_BG,
                ai_palette::VIOLET_HOVER,
                ai_palette::VIOLET_SOFT,
                ai_palette::TEXT_PRIMARY,
            )
        } else {
            (
                ai_palette::ELEVATED_CARD_BG,
                ai_palette::BORDER_PILL,
                ai_palette::VIOLET_SOFT,
                ai_palette::TEXT_SECONDARY,
            )
        };

        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 17.0, rect.center().y),
            Vec2::splat(16.0),
        );
        paint_singing_person_glyph(ui.painter(), icon_rect, icon_color, rec_hum);

        let label = if rec_hum {
            "Parar"
        } else if analyzing {
            "Analiz..."
        } else {
            "Tararear"
        };
        ui.painter().text(
            egui::pos2(rect.left() + 30.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font_ui_medium(11.0),
            text_color,
        );

        let resp = response.on_hover_text(
            "Tarareá una melodía: Klyntone la analiza y el agente la convierte y corrige a notas MIDI coherentes",
        );
        if resp.clicked() && enabled {
            state.set_active_tab(AgentWorkspaceTab::Chat);
            actions.push(AgentPanelAction::ToggleHumToMidi);
        }
    }

    fn composer_send_button(ui: &mut Ui, enabled: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(32.0, 30.0), Sense::click());
        if response.hovered() && enabled {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let (fill, border, fg) = if !enabled {
            (
                ai_palette::USER_BUBBLE_BG,
                ai_palette::BORDER_SUBTLE,
                ai_palette::TEXT_MUTED,
            )
        } else if response.is_pointer_button_down_on() {
            (
                ai_palette::VIOLET_DEEP,
                ai_palette::VIOLET_SOFT,
                Color32::WHITE,
            )
        } else if response.hovered() {
            (
                ai_palette::VIOLET_PRIMARY,
                ai_palette::VIOLET_HOVER,
                Color32::WHITE,
            )
        } else {
            (
                ai_palette::VIOLET_DEEP,
                ai_palette::VIOLET_PRIMARY,
                Color32::WHITE,
            )
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(14.0));
        paint_paper_plane_glyph(ui.painter(), icon_rect, fg);
        response
    }

    fn composer_cancel_button(ui: &mut Ui) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(32.0, 30.0), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let fill = if response.hovered() {
            Color32::from_rgba_unmultiplied(
                palette::DANGER.r(),
                palette::DANGER.g(),
                palette::DANGER.b(),
                64,
            )
        } else {
            Color32::from_rgba_unmultiplied(
                palette::DANGER.r(),
                palette::DANGER.g(),
                palette::DANGER.b(),
                40,
            )
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, palette::DANGER),
            egui::StrokeKind::Inside,
        );
        let stop_sq = egui::Rect::from_center_size(rect.center(), Vec2::splat(9.0));
        ui.painter()
            .rect_filled(stop_sq, CornerRadius::same(2), palette::DANGER);
        response
    }

    fn safety_footer_pill(ui: &mut Ui, confirm_destructive: bool) -> egui::Response {
        let label = if confirm_destructive {
            "Safety: Confirm ▾"
        } else {
            "Safety: Auto ▾"
        };
        let shield_color = if confirm_destructive {
            palette::WARNING
        } else {
            ai_palette::READY_DOT
        };
        let text_color = if confirm_destructive {
            palette::WARNING
        } else {
            ai_palette::TEXT_MUTED
        };
        let galley =
            ui.painter()
                .layout_no_wrap(label.to_string(), font_ui_medium(10.5), text_color);
        let size = Vec2::new(galley.size().x + 24.0, 22.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if response.hovered() && ui.is_enabled() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.hovered() && ui.is_enabled() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), ai_palette::PILL_BG);
        }
        let shield_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 10.0, rect.center().y),
            Vec2::splat(11.0),
        );
        paint_shield_glyph(ui.painter(), shield_rect, shield_color);
        let text_pos = egui::pos2(
            shield_rect.right() + 5.0,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley_with_override_text_color(
            text_pos,
            galley,
            if response.hovered() {
                ai_palette::TEXT_PRIMARY
            } else {
                text_color
            },
        );
        response
    }

    fn compact_gear_btn(ui: &mut Ui, active: bool, tooltip: &str) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let bg = if response.is_pointer_button_down_on() || active {
            ai_palette::VIOLET_DEEP
        } else if response.hovered() {
            ai_palette::PILL_HOVER_BG
        } else {
            Color32::TRANSPARENT
        };
        if bg.a() > 0 {
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
        }
        let tint = if active {
            Color32::WHITE
        } else if response.hovered() {
            ai_palette::TEXT_PRIMARY
        } else {
            ai_palette::TEXT_MUTED
        };
        paint_gear_icon(ui.painter(), rect.center(), 5.5, tint);
        response.on_hover_text(tooltip)
    }

    fn compact_icon_btn(ui: &mut Ui, icon: &egui::TextureHandle, tooltip: &str) -> egui::Response {
        Self::compact_icon_btn_active(ui, icon, false, tooltip)
    }

    fn compact_icon_btn_active(
        ui: &mut Ui,
        icon: &egui::TextureHandle,
        active: bool,
        tooltip: &str,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let bg = if response.is_pointer_button_down_on() || active {
            ai_palette::VIOLET_DEEP
        } else if response.hovered() {
            ai_palette::PILL_HOVER_BG
        } else {
            Color32::TRANSPARENT
        };
        if bg.a() > 0 {
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
        }
        let tint = if active {
            Color32::WHITE
        } else if response.hovered() {
            ai_palette::TEXT_PRIMARY
        } else {
            ai_palette::TEXT_MUTED
        };
        paint_icon(
            ui.painter(),
            icon,
            egui::Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
            tint,
        );
        response.on_hover_text(tooltip)
    }
}

#[derive(Clone, Copy)]
enum QuickActionKind {
    Eq,
    Compression,
    AnalyzeMix,
}

#[derive(Clone, Copy)]
enum ComposerIconKind {
    Mic,
}

#[derive(Default)]
struct AssistantEntryOutcome {
    undo_clicked: bool,
    preview_clicked: bool,
}

fn apply_dropdown_pill_style(ui: &mut Ui) {
    let style = ui.style_mut();
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.visuals.window_fill = ai_palette::ELEVATED_CARD_BG;
    style.visuals.window_stroke = Stroke::new(1.0, ai_palette::BORDER_PILL);
    style.visuals.widgets.inactive.weak_bg_fill = ai_palette::DROPDOWN_BG;
    style.visuals.widgets.inactive.bg_fill = ai_palette::DROPDOWN_BG;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, ai_palette::BORDER_DROPDOWN);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, ai_palette::TEXT_SECONDARY);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    style.visuals.widgets.hovered.weak_bg_fill = ai_palette::PILL_HOVER_BG;
    style.visuals.widgets.hovered.bg_fill = ai_palette::PILL_HOVER_BG;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ai_palette::VIOLET_HOVER);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, ai_palette::TEXT_PRIMARY);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    style.visuals.widgets.active.weak_bg_fill = ai_palette::PILL_HOVER_BG;
    style.visuals.widgets.active.bg_fill = ai_palette::PILL_HOVER_BG;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, ai_palette::BORDER_FOCUS);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, ai_palette::TEXT_PRIMARY);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(8);
}

fn paint_subtle_divider(ui: &mut Ui) {
    let w = ui.available_width().max(24.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.center().y,
        Stroke::new(1.0, ai_palette::BORDER_SUBTLE),
    );
}

#[derive(Clone, Copy)]
enum ContextChipKind {
    Tempo,
    TimeSignature,
    Track,
}

fn classify_context_chip(label: &str) -> ContextChipKind {
    let low = label.to_ascii_lowercase();
    if low.contains("bpm") {
        ContextChipKind::Tempo
    } else if label.contains('/') && label.chars().any(|c| c.is_ascii_digit()) {
        ContextChipKind::TimeSignature
    } else {
        ContextChipKind::Track
    }
}

fn paint_context_chip_pill(ui: &mut Ui, label: &str) {
    let kind = classify_context_chip(label);
    Frame::new()
        .fill(ai_palette::DROPDOWN_BG)
        .stroke(Stroke::new(1.0, ai_palette::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (glyph_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                let painter = ui.painter();
                match kind {
                    ContextChipKind::Tempo => {
                        let c = glyph_rect.center();
                        painter.circle_stroke(c, 4.0, Stroke::new(1.2, ai_palette::VIOLET_SOFT));
                        painter.line_segment(
                            [c, c + Vec2::new(2.0, -2.0)],
                            Stroke::new(1.2, ai_palette::BLUE_GLYPH),
                        );
                    }
                    ContextChipKind::TimeSignature => {
                        let r = glyph_rect.shrink(1.0);
                        let stroke = Stroke::new(1.2, ai_palette::BLUE_GLYPH);
                        painter.rect_stroke(
                            r,
                            CornerRadius::same(2),
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                        painter.hline(
                            (r.left() + 1.5)..=(r.right() - 1.5),
                            r.center().y,
                            Stroke::new(1.0, ai_palette::VIOLET_SOFT),
                        );
                    }
                    ContextChipKind::Track => {
                        paint_mini_waveform_in_rect(painter, glyph_rect, ai_palette::VIOLET_SOFT);
                    }
                }
                ui.label(
                    RichText::new(label)
                        .font(font_ui_medium(10.5))
                        .color(ai_palette::TEXT_SECONDARY),
                );
            });
        });
}

fn paint_mini_waveform_glyph(ui: &mut Ui, size: Vec2, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_mini_waveform_in_rect(ui.painter(), rect, color);
}

fn paint_mini_waveform_in_rect(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let bars = [0.42_f32, 0.90, 0.60, 0.80, 0.38];
    let step = rect.width() / bars.len() as f32;
    let bw = (step * 0.56).max(1.4);
    for (idx, amp) in bars.iter().enumerate() {
        let h = (rect.height() * *amp).max(2.0);
        let cx = rect.left() + (idx as f32 + 0.5) * step;
        let bar = egui::Rect::from_center_size(egui::pos2(cx, rect.center().y), Vec2::new(bw, h));
        painter.rect_filled(bar, CornerRadius::same(1), color);
    }
}

fn paint_sliders_glyph(ui: &mut Ui, size: Vec2, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_sliders_in_rect(ui.painter(), rect, color);
}

fn paint_sliders_in_rect(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.45;
    let stroke = Stroke::new(1.25, color);
    for (dx, knob_y) in [
        (-r * 0.58, -r * 0.25),
        (0.0, r * 0.28),
        (r * 0.58, -r * 0.12),
    ] {
        painter.line_segment(
            [
                egui::pos2(c.x + dx, c.y - r * 0.82),
                egui::pos2(c.x + dx, c.y + r * 0.82),
            ],
            stroke,
        );
        painter.circle_filled(egui::pos2(c.x + dx, c.y + knob_y), 1.8, color);
    }
}

fn paint_spectrum_in_rect(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let heights = [0.38_f32, 0.72, 0.96, 0.55];
    let step = rect.width() / heights.len() as f32;
    let bw = (step * 0.58).max(1.5);
    for (idx, frac) in heights.iter().enumerate() {
        let h = (rect.height() * *frac).max(2.0);
        let x = rect.left() + (idx as f32 + 0.5) * step - bw * 0.5;
        let bar = egui::Rect::from_min_size(egui::pos2(x, rect.bottom() - h), Vec2::new(bw, h));
        painter.rect_filled(bar, CornerRadius::same(1), color);
    }
}

fn paint_green_check_circle(ui: &mut Ui, diameter: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    let c = rect.center();
    let r = diameter * 0.45;
    ui.painter().circle_filled(c, r, ai_palette::READY_DOT);
    let p1 = egui::pos2(c.x - r * 0.42, c.y + r * 0.04);
    let p2 = egui::pos2(c.x - r * 0.08, c.y + r * 0.38);
    let p3 = egui::pos2(c.x + r * 0.48, c.y - r * 0.32);
    let stroke = Stroke::new(1.5, Color32::WHITE);
    ui.painter().line_segment([p1, p2], stroke);
    ui.painter().line_segment([p2, p3], stroke);
}

fn paint_mic_glyph(painter: &egui::Painter, rect: egui::Rect, color: Color32, recording: bool) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.45;
    let stroke = Stroke::new(1.35, color);
    let capsule =
        egui::Rect::from_center_size(c + Vec2::new(0.0, -r * 0.22), Vec2::new(r * 0.72, r * 1.05));
    if recording {
        painter.rect_filled(capsule, CornerRadius::same(3), color);
    } else {
        painter.rect_stroke(
            capsule,
            CornerRadius::same(3),
            stroke,
            egui::StrokeKind::Inside,
        );
    }
    // Stand arc + stem
    painter.line_segment(
        [
            egui::pos2(c.x - r * 0.62, c.y + r * 0.12),
            egui::pos2(c.x - r * 0.62, c.y + r * 0.36),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(c.x + r * 0.62, c.y + r * 0.12),
            egui::pos2(c.x + r * 0.62, c.y + r * 0.36),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(c.x - r * 0.62, c.y + r * 0.36),
            egui::pos2(c.x + r * 0.62, c.y + r * 0.36),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(c.x, c.y + r * 0.36),
            egui::pos2(c.x, c.y + r * 0.80),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(c.x - r * 0.38, c.y + r * 0.80),
            egui::pos2(c.x + r * 0.38, c.y + r * 0.80),
        ],
        stroke,
    );
}

fn paint_singing_person_glyph(
    painter: &egui::Painter,
    rect: egui::Rect,
    color: Color32,
    recording: bool,
) {
    let l = rect.left();
    let t = rect.top();
    let w = rect.width();
    let h = rect.height();
    let stroke = Stroke::new(1.3, color);

    // Person head (slightly left of center)
    let head_c = egui::pos2(l + w * 0.34, t + h * 0.32);
    let head_r = w * 0.17;
    painter.circle_stroke(head_c, head_r, stroke);

    // Small open singing mouth on the right side of the head
    let mouth_c = egui::pos2(head_c.x + head_r * 0.65, head_c.y + head_r * 0.25);
    painter.circle_filled(mouth_c, 1.1, color);

    // Shoulders arc below head
    let shoulder_pts: Vec<egui::Pos2> = (0..=8)
        .map(|i| {
            let frac = i as f32 / 8.0;
            let angle = std::f32::consts::PI * (1.0 + frac);
            egui::pos2(
                head_c.x + angle.cos() * (w * 0.26),
                t + h * 0.86 + angle.sin() * (h * 0.22),
            )
        })
        .collect();
    painter.add(egui::Shape::line(shoulder_pts, stroke));

    // Sound waves radiating right from the mouth
    let wave_origin = egui::pos2(l + w * 0.56, t + h * 0.36);
    for (radius, alpha_mul) in [
        (w * 0.13, 1.0_f32),
        (w * 0.23, if recording { 1.0 } else { 0.72 }),
    ] {
        let wave_pts: Vec<egui::Pos2> = (0..=6)
            .map(|i| {
                let frac = i as f32 / 6.0;
                let angle = -0.75 + frac * 1.5;
                egui::pos2(
                    wave_origin.x + angle.cos() * radius,
                    wave_origin.y + angle.sin() * radius,
                )
            })
            .collect();
        painter.add(egui::Shape::line(
            wave_pts,
            Stroke::new(1.15, color.gamma_multiply(alpha_mul)),
        ));
    }

    // Tiny floating musical note in the upper-right
    let note_head = egui::pos2(l + w * 0.80, t + h * 0.28);
    painter.circle_filled(note_head, 1.5, color);
    let stem_top = egui::pos2(note_head.x + 1.2, t + h * 0.08);
    painter.line_segment(
        [egui::pos2(note_head.x + 1.2, note_head.y), stem_top],
        Stroke::new(1.1, color),
    );
    painter.line_segment(
        [stem_top, egui::pos2(stem_top.x + 2.6, stem_top.y + 1.6)],
        Stroke::new(1.1, color),
    );
}

fn paint_paper_plane_glyph(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.46;
    let tip = egui::pos2(c.x + r * 0.90, c.y - r * 0.08);
    let top_back = egui::pos2(c.x - r * 0.78, c.y - r * 0.74);
    let bot_back = egui::pos2(c.x - r * 0.78, c.y + r * 0.66);
    let notch = egui::pos2(c.x - r * 0.32, c.y - r * 0.04);
    painter.add(egui::Shape::convex_polygon(
        vec![top_back, tip, notch],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![notch, tip, bot_back],
        color.gamma_multiply(0.84),
        Stroke::NONE,
    ));
}

fn paint_shield_glyph(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.46;
    let top_l = egui::pos2(c.x - r * 0.72, c.y - r * 0.68);
    let top_r = egui::pos2(c.x + r * 0.72, c.y - r * 0.68);
    let mid_r = egui::pos2(c.x + r * 0.66, c.y + r * 0.14);
    let tip = egui::pos2(c.x, c.y + r * 0.86);
    let mid_l = egui::pos2(c.x - r * 0.66, c.y + r * 0.14);
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 48);
    painter.add(egui::Shape::convex_polygon(
        vec![top_l, top_r, mid_r, tip, mid_l],
        fill,
        Stroke::new(1.2, color),
    ));
}

fn format_human_operation(tool_name: &str, hint: Option<&str>) -> String {
    let base = tool_name.replace('_', " ");
    match hint {
        Some(h) if !h.is_empty() => format!("{base}: {h}"),
        _ => base,
    }
}

fn is_dsp_or_mix_turn(
    turn_ops: &[(String, Option<String>, ToolCallStatus)],
    assistant_text: &str,
) -> bool {
    if turn_ops.is_empty() {
        return true;
    }
    let keywords = [
        "eq",
        "comp",
        "filter",
        "fx",
        "plugin",
        "mix",
        "master",
        "gain",
        "pan",
        "volume",
        "dsp",
        "reverb",
        "delay",
        "high_pass",
        "low_pass",
        "lufs",
        "param",
    ];
    let ops_match = turn_ops.iter().any(|(name, hint, _)| {
        let low_name = name.to_ascii_lowercase();
        let low_hint = hint.as_deref().unwrap_or("").to_ascii_lowercase();
        keywords
            .iter()
            .any(|k| low_name.contains(k) || low_hint.contains(k))
    });
    if ops_match {
        return true;
    }
    let low_text = assistant_text.to_ascii_lowercase();
    keywords.iter().any(|k| low_text.contains(k))
}

fn paint_track_flag_badge(ui: &mut Ui, letter: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 42),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, color),
        egui::StrokeKind::Inside,
    );
    let galley = ui
        .painter()
        .layout_no_wrap(letter.to_string(), font_data(10.0), color);
    ui.painter().galley_with_override_text_color(
        rect.center() - galley.size() * 0.5,
        galley,
        color,
    );
}

fn paint_spark_avatar(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let r = size * 0.5;
    let c = rect.center();
    ui.painter().circle_filled(
        c,
        r + 1.5,
        Color32::from_rgba_unmultiplied(
            ai_palette::VIOLET_PRIMARY.r(),
            ai_palette::VIOLET_PRIMARY.g(),
            ai_palette::VIOLET_PRIMARY.b(),
            36,
        ),
    );
    ui.painter().circle_filled(c, r, ai_palette::VIOLET_DEEP);
    ui.painter().circle_stroke(
        c,
        r - 0.5,
        Stroke::new(1.0, ai_palette::VIOLET_HOVER.gamma_multiply(0.75)),
    );
    paint_four_point_star(ui.painter(), c, r * 0.54, r * 0.16, Color32::WHITE);
}

fn paint_user_avatar(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let c = rect.center();
    let r = size * 0.5;
    ui.painter().circle_filled(c, r, ai_palette::AVATAR_USER_BG);
    ui.painter()
        .circle_stroke(c, r - 0.5, Stroke::new(1.0, ai_palette::AVATAR_USER_BORDER));
    // Silhouette head + shoulders
    ui.painter().circle_filled(
        c + Vec2::new(0.0, -r * 0.22),
        r * 0.24,
        ai_palette::TEXT_SECONDARY,
    );
    let shoulder =
        egui::Rect::from_center_size(c + Vec2::new(0.0, r * 0.34), Vec2::new(r * 0.92, r * 0.44));
    ui.painter()
        .rect_filled(shoulder, CornerRadius::same(6), ai_palette::TEXT_SECONDARY);
}

fn paint_gear_icon(painter: &egui::Painter, c: egui::Pos2, r: f32, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    painter.circle_stroke(c, r * 0.58, stroke);
    painter.circle_filled(c, r * 0.20, color);
    for i in 0..6 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_3;
        let dir = Vec2::new(ang.cos(), ang.sin());
        painter.line_segment([c + dir * (r * 0.68), c + dir * (r * 0.98)], stroke);
    }
}

fn paint_nav_tab_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    tab: AgentWorkspaceTab,
    color: Color32,
) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.48;
    let stroke = Stroke::new(1.3, color);
    match tab {
        AgentWorkspaceTab::Chat => {
            let bubble = egui::Rect::from_center_size(
                c + Vec2::new(0.0, -r * 0.08),
                Vec2::new(r * 1.75, r * 1.35),
            );
            painter.rect_stroke(
                bubble,
                CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.45, c.y - r * 0.16),
                    egui::pos2(c.x + r * 0.45, c.y - r * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.45, c.y + r * 0.18),
                    egui::pos2(c.x + r * 0.20, c.y + r * 0.18),
                ],
                stroke,
            );
        }
        AgentWorkspaceTab::History => {
            painter.circle_stroke(c, r * 0.82, stroke);
            painter.line_segment([c, egui::pos2(c.x, c.y - r * 0.46)], stroke);
            painter.line_segment([c, egui::pos2(c.x + r * 0.40, c.y + r * 0.18)], stroke);
        }
        AgentWorkspaceTab::Tools => {
            // Three mini fader sliders
            for (dx, knob_y) in [
                (-r * 0.56, -r * 0.25),
                (0.0, r * 0.25),
                (r * 0.56, -r * 0.10),
            ] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dx, c.y - r * 0.82),
                        egui::pos2(c.x + dx, c.y + r * 0.82),
                    ],
                    stroke,
                );
                painter.circle_filled(egui::pos2(c.x + dx, c.y + knob_y), 1.8, color);
            }
        }
        AgentWorkspaceTab::Project => {
            // DAW track bars
            for (dy, w_frac) in [(-r * 0.52, 0.88), (0.0, 0.62), (r * 0.52, 0.78)] {
                let bar = egui::Rect::from_min_size(
                    egui::pos2(c.x - r * 0.85, c.y + dy - 1.5),
                    Vec2::new(r * 1.70 * w_frac, 3.0),
                );
                painter.rect_filled(bar, CornerRadius::same(1), color);
            }
        }
        AgentWorkspaceTab::Settings => {
            paint_gear_icon(painter, c, r * 0.92, color);
        }
    }
}

fn paint_eq_curve_preview(ui: &mut Ui, size: Vec2, hint_text: &str) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), ai_palette::EQ_PLOT_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, ai_palette::BORDER_CARD_INNER),
        egui::StrokeKind::Inside,
    );

    let plot = rect.shrink2(Vec2::new(6.0, 5.0));
    let db_axis_w = 18.0;
    let freq_axis_h = 12.0;
    let graph = egui::Rect::from_min_max(
        egui::pos2(plot.left() + db_axis_w, plot.top() + 2.0),
        egui::pos2(plot.right() - 2.0, plot.bottom() - freq_axis_h),
    );
    let mid_y = graph.center().y;

    // Horizontal dB grid lines (+6, 0, -6)
    for (lbl, y, stroke_col) in [
        ("+6", graph.top() + 2.0, ai_palette::EQ_GRID_FAINT),
        ("0", mid_y, ai_palette::EQ_GRID_ZERO),
        ("-6", graph.bottom() - 2.0, ai_palette::EQ_GRID_FAINT),
    ] {
        painter.hline(
            graph.left()..=graph.right(),
            y,
            Stroke::new(1.0, stroke_col),
        );
        let galley =
            painter.layout_no_wrap(lbl.to_string(), font_data(8.0), ai_palette::TEXT_MUTED);
        painter.galley_with_override_text_color(
            egui::pos2(
                plot.left() + db_axis_w - galley.size().x - 3.0,
                y - galley.size().y * 0.5,
            ),
            galley,
            ai_palette::TEXT_MUTED,
        );
    }

    // Vertical frequency grid lines (20, 100, 1k, 10k)
    let labels = [("20", 0.05_f32), ("100", 0.29), ("1k", 0.58), ("10k", 0.87)];
    for (lbl, frac) in labels {
        let x = graph.left() + graph.width() * frac;
        painter.vline(
            x,
            graph.top()..=graph.bottom(),
            Stroke::new(1.0, ai_palette::EQ_GRID_FAINT),
        );
        let galley =
            painter.layout_no_wrap(lbl.to_string(), font_data(8.0), ai_palette::TEXT_MUTED);
        painter.galley_with_override_text_color(
            egui::pos2(
                x - galley.size().x * 0.5,
                plot.bottom() - galley.size().y + 1.0,
            ),
            galley,
            ai_palette::TEXT_MUTED,
        );
    }

    let low = hint_text.to_ascii_lowercase();
    let high_pass =
        low.contains("high-pass") || low.contains("high_pass") || low.contains("graves");
    let steps = 36usize;
    let curve_h = graph.height().max(16.0);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let hp_dip = if high_pass {
            -0.55 * (-t * 7.5).exp()
        } else {
            -0.25 * (-t * 9.0).exp()
        };
        let warmth = 0.24 * (-((t - 0.28) / 0.12).powi(2)).exp();
        let mud_cut = -0.24 * (-((t - 0.48) / 0.09).powi(2)).exp();
        let air_boost = 0.34 * (-((t - 0.82) / 0.14).powi(2)).exp();
        let db_norm = (hp_dip + warmth + mud_cut + air_boost).clamp(-0.85, 0.85);
        let x = graph.left() + graph.width() * t;
        let y = mid_y - db_norm * (curve_h * 0.45);
        pts.push(egui::pos2(x, y));
    }

    // Translucent violet area fill under the curve down to the plot bottom
    let fill_top = Color32::from_rgba_unmultiplied(
        ai_palette::VIOLET_PRIMARY.r(),
        ai_palette::VIOLET_PRIMARY.g(),
        ai_palette::VIOLET_PRIMARY.b(),
        72,
    );
    let fill_bot = Color32::from_rgba_unmultiplied(
        ai_palette::VIOLET_PRIMARY.r(),
        ai_palette::VIOLET_PRIMARY.g(),
        ai_palette::VIOLET_PRIMARY.b(),
        8,
    );
    let mut mesh = egui::Mesh::default();
    for (idx, pt) in pts.iter().enumerate() {
        let top_idx = (idx * 2) as u32;
        let bot_idx = top_idx + 1;
        mesh.colored_vertex(*pt, fill_top);
        mesh.colored_vertex(egui::pos2(pt.x, graph.bottom()), fill_bot);
        if idx > 0 {
            let prev_top = top_idx - 2;
            let prev_bot = top_idx - 1;
            mesh.add_triangle(prev_top, top_idx, prev_bot);
            mesh.add_triangle(top_idx, bot_idx, prev_bot);
        }
    }
    painter.add(egui::Shape::mesh(mesh));

    // Smooth glowing #8B5CF6 curve stroke (2.0px)
    let glow = Color32::from_rgba_unmultiplied(
        ai_palette::VIOLET_PRIMARY.r(),
        ai_palette::VIOLET_PRIMARY.g(),
        ai_palette::VIOLET_PRIMARY.b(),
        68,
    );
    painter.add(egui::Shape::line(pts.clone(), Stroke::new(4.5, glow)));
    painter.add(egui::Shape::line(
        pts.clone(),
        Stroke::new(2.0, ai_palette::VIOLET_HOVER),
    ));

    // Bright #C4B5FD control nodes
    for idx in [10, 17, 30] {
        if let Some(pt) = pts.get(idx) {
            painter.circle_filled(
                *pt,
                4.2,
                Color32::from_rgba_unmultiplied(
                    ai_palette::VIOLET_PRIMARY.r(),
                    ai_palette::VIOLET_PRIMARY.g(),
                    ai_palette::VIOLET_PRIMARY.b(),
                    90,
                ),
            );
            painter.circle_filled(*pt, 2.5, ai_palette::VIOLET_NODE);
        }
    }
}

fn paint_play_stop_circle(ui: &mut Ui, diameter: f32, playing: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if response.is_pointer_button_down_on() {
        ai_palette::VIOLET_DEEP
    } else if playing {
        ai_palette::VIOLET_DEEP.gamma_multiply(0.85)
    } else if response.hovered() {
        ai_palette::PILL_HOVER_BG
    } else {
        ai_palette::PILL_BG
    };
    let stroke_color = if response.hovered() || playing {
        ai_palette::VIOLET_SOFT
    } else {
        ai_palette::VIOLET_PRIMARY
    };
    let c = rect.center();
    let r = diameter * 0.5;
    ui.painter().circle_filled(c, r, fill);
    ui.painter()
        .circle_stroke(c, r - 0.75, Stroke::new(1.5, stroke_color));
    if playing {
        let stop_rect = egui::Rect::from_center_size(c, Vec2::splat(r * 0.62));
        ui.painter()
            .rect_filled(stop_rect, CornerRadius::same(2), Color32::WHITE);
    } else {
        let tri = vec![
            egui::pos2(c.x - r * 0.22, c.y - r * 0.36),
            egui::pos2(c.x + r * 0.40, c.y),
            egui::pos2(c.x - r * 0.22, c.y + r * 0.36),
        ];
        ui.painter().add(egui::Shape::convex_polygon(
            tri,
            Color32::WHITE,
            Stroke::NONE,
        ));
    }
    response
}

fn paint_waveform_preview(ui: &mut Ui, size: Vec2, playing: bool) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    let bar_count = ((rect.width() / 4.5).floor() as usize).clamp(12, 36);
    let step = rect.width() / bar_count as f32;
    let phase = if playing {
        ui.ctx().input(|i| i.time) as f32 * 7.0
    } else {
        0.0
    };
    for i in 0..bar_count {
        let t = i as f32 / bar_count as f32;
        let envelope = (1.0 - (t - 0.5).abs() * 0.55).clamp(0.45, 1.0);
        let base_amp = (0.24
            + 0.70 * ((t * 13.7).sin().abs() * 0.65 + (t * 29.3).cos().abs() * 0.35) * envelope)
            .clamp(0.18, 0.96);
        let amp = if playing {
            (base_amp * (0.72 + 0.28 * (phase + i as f32 * 0.55).sin())).clamp(0.18, 1.0)
        } else {
            base_amp
        };
        let bh = (rect.height() * amp).max(3.0);
        let bx = rect.left() + i as f32 * step + step * 0.24;
        let bw = (step * 0.52).max(2.0);
        // Symmetric mirrored bar centered vertically
        let bar = egui::Rect::from_center_size(
            egui::pos2(bx + bw * 0.5, rect.center().y),
            Vec2::new(bw, bh),
        );
        let color = if playing && (i % 3 == 0) {
            ai_palette::VIOLET_SOFT
        } else {
            ai_palette::VIOLET_PRIMARY.lerp_to_gamma(ai_palette::VIOLET_SOFT, amp * 0.75)
        };
        painter.rect_filled(bar, CornerRadius::same(1), color);
    }
}

/// A base model grouped with its optional effort variants (e.g. Low / Medium / High / Max).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelGroup {
    pub base_name: String,
    pub variants: Vec<(Option<String>, String)>,
}

impl ModelGroup {
    /// Picks the best variant matching `preferred_effort`, falling back to `Medium` or the first entry.
    pub fn pick_variant_for_effort(&self, preferred_effort: Option<&str>) -> &str {
        if let Some(pref) = preferred_effort
            && let Some((_, id)) = self
                .variants
                .iter()
                .find(|(eff, _)| eff.as_deref() == Some(pref))
        {
            return id.as_str();
        }
        if let Some((_, id)) = self
            .variants
            .iter()
            .find(|(eff, _)| eff.as_deref() == Some("Medium"))
        {
            return id.as_str();
        }
        self.variants
            .first()
            .map(|(_, id)| id.as_str())
            .unwrap_or_default()
    }
}

fn canonical_effort(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "none" | "off" => Some("None"),
        "minimal" | "min" => Some("Minimal"),
        "low" => Some("Low"),
        "medium" | "med" => Some("Medium"),
        "high" => Some("High"),
        "xhigh" | "extra-high" | "extra high" | "very high" => Some("XHigh"),
        "max" | "maximum" => Some("Max"),
        _ => None,
    }
}

fn effort_sort_rank(effort: Option<&str>) -> u8 {
    match effort {
        None => 0,
        Some("None") => 1,
        Some("Minimal") => 2,
        Some("Low") => 3,
        Some("Medium") => 4,
        Some("High") => 5,
        Some("XHigh") => 6,
        Some("Max") => 7,
        Some(_) => 8,
    }
}

/// Splits a model id / display name into `(base_display_name, optional_effort_label)`.
pub fn parse_model_effort(model_id: &str, display_name: Option<&str>) -> (String, Option<String>) {
    let label = display_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(model_id);

    // 1. Check trailing "(Effort)" in the display name, e.g. "Gemini 4 Neon (High)".
    if let Some(open) = label.rfind('(')
        && label.ends_with(')')
    {
        let inside = &label[open + 1..label.len() - 1];
        if let Some(effort) = canonical_effort(inside) {
            let base = label[..open].trim();
            if !base.is_empty() {
                return (base.to_string(), Some(effort.to_string()));
            }
        }
    }

    // 2. Check trailing "-effort" or ":effort" in the model id, e.g. "gemini-4-neon-high".
    for sep in ['-', ':'] {
        if let Some((prefix, suffix)) = model_id.rsplit_once(sep)
            && !prefix.is_empty()
            && let Some(effort) = canonical_effort(suffix)
        {
            let base = if display_name.is_some_and(|n| !n.trim().is_empty() && n.trim() != model_id)
            {
                label.to_string()
            } else {
                prefix.to_string()
            };
            return (base, Some(effort.to_string()));
        }
    }

    (label.to_string(), None)
}

/// Extracts a concise tool label and optional short argument hint for compact T3-style rows.
pub fn abbreviate_tool_call(
    name: &str,
    arguments_summary: &str,
    arguments_pretty: &str,
) -> (String, Option<String>) {
    let trimmed_name = name.trim();

    // Unwrap MCP wrapper calls like `call_mcp_tool` -> show the actual `ToolName` (e.g. `project_get_summary`).
    if trimmed_name == "call_mcp_tool" || trimmed_name.ends_with(":call_mcp_tool") {
        let inner_tool = extract_json_string_field(arguments_pretty, &["ToolName", "tool_name"])
            .or_else(|| extract_summary_kv(arguments_summary, "ToolName"))
            .or_else(|| extract_summary_kv(arguments_summary, "tool_name"));
        if let Some(tool) = inner_tool {
            let hint = extract_primary_hint(arguments_pretty);
            return (tool, hint);
        }
    }

    // Shorten file-path tools to just the basename (e.g. `read_file config.json`).
    if matches!(
        trimmed_name,
        "read_file" | "write_file" | "edit_file" | "view_file"
    ) && let Some(path) = extract_json_string_field(
        arguments_pretty,
        &["Path", "path", "file_path", "TargetFile"],
    )
    .or_else(|| extract_summary_kv(arguments_summary, "Path"))
    .or_else(|| extract_summary_kv(arguments_summary, "path"))
    {
        let short = path.rsplit(['/', '\\']).next().unwrap_or(&path);
        return (trimmed_name.to_string(), Some(truncate_hint(short, 32)));
    }

    // Shorten shell command tools to the command prefix (e.g. `rg ...`).
    if matches!(trimmed_name, "run_command" | "bash" | "shell")
        && let Some(cmd) =
            extract_json_string_field(arguments_pretty, &["CommandLine", "command", "cmd"])
                .or_else(|| extract_summary_kv(arguments_summary, "CommandLine"))
                .or_else(|| extract_summary_kv(arguments_summary, "command"))
    {
        return (trimmed_name.to_string(), Some(truncate_hint(&cmd, 34)));
    }

    let hint = extract_primary_hint(arguments_pretty).or_else(|| {
        let s = arguments_summary.trim();
        (!s.is_empty()).then(|| truncate_hint(s, 34))
    });
    (trimmed_name.to_string(), hint)
}

fn extract_primary_hint(arguments_pretty: &str) -> Option<String> {
    extract_json_string_field(
        arguments_pretty,
        &[
            "name",
            "track_name",
            "plugin",
            "plugin_name",
            "preset",
            "query",
            "path",
            "Path",
        ],
    )
    .map(|val| {
        if val.contains('/') || val.contains('\\') {
            let base = val.rsplit(['/', '\\']).next().unwrap_or(&val);
            truncate_hint(base, 32)
        } else {
            truncate_hint(&val, 32)
        }
    })
}

fn extract_json_string_field(json: &str, keys: &[&str]) -> Option<String> {
    for key in keys {
        let needle = format!("\"{key}\"");
        if let Some(pos) = json.find(&needle) {
            let after_key = &json[pos + needle.len()..];
            let after_colon = after_key.trim_start().strip_prefix(':')?;
            let after_quote = after_colon.trim_start().strip_prefix('"')?;
            let mut out = String::new();
            let mut escaped = false;
            for ch in after_quote.chars() {
                if escaped {
                    out.push(ch);
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    return (!out.is_empty()).then_some(out);
                } else {
                    out.push(ch);
                }
            }
        }
    }
    None
}

fn extract_summary_kv(summary: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=\"");
    let start = summary.find(&prefix)? + prefix.len();
    let rest = &summary[start..];
    let end = rest.find('"')?;
    let val = rest[..end].trim();
    (!val.is_empty()).then(|| val.to_string())
}

fn truncate_hint(text: &str, max_chars: usize) -> String {
    let single_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = single_line.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}

/// Paints a crisp 4-point AI sparkle + secondary accent sparkle centered at `center`.
fn paint_ai_sparkle_icon(painter: &egui::Painter, center: egui::Pos2, r: f32, color: Color32) {
    let paint_star = |c: egui::Pos2, outer: f32, inner: f32, fill: Color32| {
        let pts = [
            egui::pos2(c.x, c.y - outer),
            egui::pos2(c.x + inner, c.y - inner),
            egui::pos2(c.x + outer, c.y),
            egui::pos2(c.x + inner, c.y + inner),
            egui::pos2(c.x, c.y + outer),
            egui::pos2(c.x - inner, c.y + inner),
            egui::pos2(c.x - outer, c.y),
            egui::pos2(c.x - inner, c.y - inner),
        ];
        // Split 8-point star into 4 convex triangles + center diamond so convex_polygon renders cleanly.
        let center_diamond = vec![pts[1], pts[3], pts[5], pts[7]];
        painter.add(egui::Shape::convex_polygon(
            center_diamond,
            fill,
            Stroke::NONE,
        ));
        for (tip, a, b) in [
            (pts[0], pts[7], pts[1]),
            (pts[2], pts[1], pts[3]),
            (pts[4], pts[3], pts[5]),
            (pts[6], pts[5], pts[7]),
        ] {
            painter.add(egui::Shape::convex_polygon(
                vec![tip, a, b],
                fill,
                Stroke::NONE,
            ));
        }
    };

    // Main sparkle slightly left-down, secondary sparkle upper-right
    let main_center = center + Vec2::new(-r * 0.14, r * 0.10);
    paint_star(main_center, r * 0.88, r * 0.22, color);

    let mini_center = center + Vec2::new(r * 0.56, -r * 0.52);
    paint_star(mini_center, r * 0.36, r * 0.10, color);
}

/// Brand mark rendered beside each AI provider in headers and dropdowns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderBrand {
    Antigravity,
    OpenCode,
    Anthropic,
    OpenAi,
    Gemini,
    OpenRouter,
    Ollama,
    Generic,
}

/// Resolves a provider id/name into its [`ProviderBrand`].
pub fn provider_brand(id: &str, name: &str) -> ProviderBrand {
    let key = format!("{} {}", id.to_ascii_lowercase(), name.to_ascii_lowercase());
    if key.contains("antigravity") || key.contains("agy") {
        ProviderBrand::Antigravity
    } else if key.contains("opencode") {
        ProviderBrand::OpenCode
    } else if key.contains("anthropic") || key.contains("claude") {
        ProviderBrand::Anthropic
    } else if key.contains("openrouter") {
        ProviderBrand::OpenRouter
    } else if key.contains("openai") || key.contains("codex") {
        ProviderBrand::OpenAi
    } else if key.contains("gemini") {
        ProviderBrand::Gemini
    } else if key.contains("ollama") {
        ProviderBrand::Ollama
    } else {
        ProviderBrand::Generic
    }
}

fn show_provider_logo_badge(ui: &mut Ui, id: &str, name: &str, size: f32) {
    let brand = provider_brand(id, name);
    let (rect, _resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), ai_palette::DROPDOWN_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, ai_palette::BORDER_DROPDOWN),
        egui::StrokeKind::Inside,
    );
    paint_provider_logo(painter, rect.shrink(3.0), brand);
}

fn show_provider_logo(ui: &mut Ui, id: &str, name: &str, size: f32) {
    let brand = provider_brand(id, name);
    let (rect, _resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_provider_logo(ui.painter(), rect, brand);
}

fn paint_four_point_star(
    painter: &egui::Painter,
    c: egui::Pos2,
    outer: f32,
    inner: f32,
    fill: Color32,
) {
    let pts = [
        egui::pos2(c.x, c.y - outer),
        egui::pos2(c.x + inner, c.y - inner),
        egui::pos2(c.x + outer, c.y),
        egui::pos2(c.x + inner, c.y + inner),
        egui::pos2(c.x, c.y + outer),
        egui::pos2(c.x - inner, c.y + inner),
        egui::pos2(c.x - outer, c.y),
        egui::pos2(c.x - inner, c.y - inner),
    ];
    painter.add(egui::Shape::convex_polygon(
        vec![pts[1], pts[3], pts[5], pts[7]],
        fill,
        Stroke::NONE,
    ));
    for (tip, a, b) in [
        (pts[0], pts[7], pts[1]),
        (pts[2], pts[1], pts[3]),
        (pts[4], pts[3], pts[5]),
        (pts[6], pts[5], pts[7]),
    ] {
        painter.add(egui::Shape::convex_polygon(
            vec![tip, a, b],
            fill,
            Stroke::NONE,
        ));
    }
}

/// Paints a crisp vector brand logo for `brand` inside `rect`.
pub fn paint_provider_logo(painter: &egui::Painter, rect: egui::Rect, brand: ProviderBrand) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.5).max(3.0);

    match brand {
        ProviderBrand::Antigravity => {
            // Iconic floating upward "A" delta with bright blue/cyan accent + lifted dot.
            let blue = Color32::from_rgb(0x42, 0x85, 0xF4);
            let cyan = Color32::from_rgb(0x7B, 0xC8, 0xFF);
            let stroke_w = (r * 0.28).clamp(1.4, 2.6);
            let left = egui::pos2(c.x - r * 0.68, c.y + r * 0.66);
            let apex = egui::pos2(c.x, c.y - r * 0.72);
            let right = egui::pos2(c.x + r * 0.68, c.y + r * 0.66);
            painter.line_segment([left, apex], Stroke::new(stroke_w, blue));
            painter.line_segment([apex, right], Stroke::new(stroke_w, blue));
            // Inner floating wave/arc bar
            let bar_l = egui::pos2(c.x - r * 0.38, c.y + r * 0.24);
            let bar_m = egui::pos2(c.x, c.y + r * 0.04);
            let bar_r = egui::pos2(c.x + r * 0.38, c.y + r * 0.24);
            painter.line_segment([bar_l, bar_m], Stroke::new(stroke_w * 0.85, cyan));
            painter.line_segment([bar_m, bar_r], Stroke::new(stroke_w * 0.85, cyan));
            painter.circle_filled(apex, stroke_w * 0.55, cyan);
        }
        ProviderBrand::OpenCode => {
            // Minimalist geometric nested square monogram (OpenCode mark).
            let outer = egui::Rect::from_center_size(c, Vec2::splat(r * 1.62));
            let inner =
                egui::Rect::from_center_size(c + Vec2::new(0.0, r * 0.12), Vec2::splat(r * 0.72));
            let silver = Color32::from_rgb(0xE5, 0xE7, 0xEB);
            let slate = Color32::from_rgb(0x6B, 0x72, 0x80);
            painter.rect_stroke(
                outer,
                CornerRadius::same(2),
                Stroke::new((r * 0.24).clamp(1.3, 2.2), silver),
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(inner, CornerRadius::same(1), slate);
        }
        ProviderBrand::Anthropic => {
            // Iconic warm terracotta 8-ray Claude starburst.
            let coral = Color32::from_rgb(0xD9, 0x77, 0x57);
            let stroke_w = (r * 0.22).clamp(1.2, 2.2);
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let outer_r = if i % 2 == 0 { r * 0.88 } else { r * 0.72 };
                let p1 = c + Vec2::new(angle.cos(), angle.sin()) * (r * 0.16);
                let p2 = c + Vec2::new(angle.cos(), angle.sin()) * outer_r;
                painter.line_segment([p1, p2], Stroke::new(stroke_w, coral));
            }
            painter.circle_filled(c, r * 0.20, coral);
        }
        ProviderBrand::OpenAi => {
            // Iconic emerald 6-petal OpenAI blossom ring.
            let emerald = Color32::from_rgb(0x10, 0xA3, 0x7F);
            let stroke_w = (r * 0.18).clamp(1.1, 1.9);
            let orbit = r * 0.42;
            let petal_r = r * 0.38;
            for i in 0..6 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_6;
                let pc = c + Vec2::new(angle.cos(), angle.sin()) * orbit;
                painter.circle_stroke(pc, petal_r, Stroke::new(stroke_w, emerald));
            }
        }
        ProviderBrand::Gemini => {
            // Iconic 4-point Google Gemini star.
            let blue = Color32::from_rgb(0x4E, 0x8C, 0xFF);
            let glow = Color32::from_rgb(0x93, 0xC5, 0xFD);
            paint_four_point_star(painter, c, r * 0.92, r * 0.24, blue);
            paint_four_point_star(painter, c, r * 0.44, r * 0.12, glow);
        }
        ProviderBrand::OpenRouter => {
            // Iconic branching router arrows in violet.
            let violet = Color32::from_rgb(0x8B, 0x5C, 0xF6);
            let stroke_w = (r * 0.22).clamp(1.2, 2.0);
            let left = egui::pos2(c.x - r * 0.70, c.y);
            let mid = egui::pos2(c.x - r * 0.08, c.y);
            let top_r = egui::pos2(c.x + r * 0.66, c.y - r * 0.52);
            let bot_r = egui::pos2(c.x + r * 0.66, c.y + r * 0.52);
            painter.line_segment([left, mid], Stroke::new(stroke_w, violet));
            painter.line_segment([mid, top_r], Stroke::new(stroke_w, violet));
            painter.line_segment([mid, bot_r], Stroke::new(stroke_w, violet));
            painter.circle_filled(left, stroke_w * 0.7, violet);
            painter.circle_filled(top_r, stroke_w * 0.75, violet);
            painter.circle_filled(bot_r, stroke_w * 0.75, violet);
        }
        ProviderBrand::Ollama => {
            // Minimalist off-white llama silhouette (two upright ears + rounded head + eyes).
            let white = Color32::from_rgb(0xF3, 0xF4, 0xF6);
            let ear_w = r * 0.34;
            let ear_h = r * 0.70;
            let left_ear = egui::Rect::from_center_size(
                c + Vec2::new(-r * 0.34, -r * 0.44),
                Vec2::new(ear_w, ear_h),
            );
            let right_ear = egui::Rect::from_center_size(
                c + Vec2::new(r * 0.34, -r * 0.44),
                Vec2::new(ear_w, ear_h),
            );
            let head = egui::Rect::from_center_size(
                c + Vec2::new(0.0, r * 0.20),
                Vec2::new(r * 1.28, r * 1.05),
            );
            let ear_r = CornerRadius::same((ear_w * 0.5).round() as u8);
            let head_r = CornerRadius::same((r * 0.48).round() as u8);
            painter.rect_filled(left_ear, ear_r, white);
            painter.rect_filled(right_ear, ear_r, white);
            painter.rect_filled(head, head_r, white);
            // Tiny eyes
            let eye_r = (r * 0.11).max(0.8);
            painter.circle_filled(c + Vec2::new(-r * 0.24, r * 0.14), eye_r, palette::N0);
            painter.circle_filled(c + Vec2::new(r * 0.24, r * 0.14), eye_r, palette::N0);
        }
        ProviderBrand::Generic => {
            paint_ai_sparkle_icon(painter, c, r * 0.9, palette::A400);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_providers() -> Vec<ProviderOption> {
        vec![
            ProviderOption {
                id: "openai".to_string(),
                name: "OpenAI".to_string(),
                kind_label: "API".to_string(),
                is_acp: false,
                acp_binary_found: false,
                acp_binary_path: None,
                base_url: Some("https://api.openai.com/v1".to_string()),
                default_model: "gpt-4o".to_string(),
                models: vec!["gpt-4o".to_string(), "gpt-4.1".to_string()],
                model_names: BTreeMap::new(),
                acp_command: None,
                acp_args: Vec::new(),
                requires_api_key: true,
                has_api_key: false,
            },
            ProviderOption {
                id: "claude-acp".to_string(),
                name: "Claude Code (ACP)".to_string(),
                kind_label: "ACP".to_string(),
                is_acp: true,
                acp_binary_found: true,
                acp_binary_path: Some("/usr/local/bin/claude".to_string()),
                base_url: None,
                default_model: "default".to_string(),
                models: vec!["default".to_string()],
                model_names: BTreeMap::new(),
                acp_command: Some("claude".to_string()),
                acp_args: vec!["--acp".to_string()],
                requires_api_key: false,
                has_api_key: false,
            },
        ]
    }

    #[test]
    fn streaming_deltas_coalesce_into_single_assistant_entry_per_segment() {
        let mut state = AgentPanelState::default();
        state.set_context_chips(vec!["120 BPM · 4/4".to_string(), "Track: Lead".to_string()]);
        state.begin_user_turn("Add a chord progression".to_string());
        state.on_turn_started("turn-1".to_string());
        state.on_text_delta("Sure, ");
        state.on_text_delta("adding chords now.");
        state.on_turn_completed("turn-1", true);

        assert!(!state.is_busy);
        assert_eq!(state.entries.len(), 2);
        match &state.entries[0] {
            AgentChatEntry::User {
                text,
                context_chips,
            } => {
                assert_eq!(text, "Add a chord progression");
                assert_eq!(context_chips.len(), 2);
            }
            other => panic!("expected User entry, got {other:?}"),
        }
        match &state.entries[1] {
            AgentChatEntry::Assistant {
                turn_id,
                text,
                mutated,
                streaming,
            } => {
                assert_eq!(turn_id, "turn-1");
                assert_eq!(text, "Sure, adding chords now.");
                assert!(*mutated);
                assert!(!streaming);
            }
            other => panic!("expected Assistant entry, got {other:?}"),
        }
    }

    #[test]
    fn tool_call_cards_track_lifecycle_and_errors() {
        let mut state = AgentPanelState::default();
        state.begin_user_turn("Create a MIDI track".to_string());
        state.on_turn_started("turn-2".to_string());
        state.on_tool_call_started(
            "call-1".to_string(),
            "track_create".to_string(),
            "kind=instrument, name=Lead".to_string(),
            "{\"kind\":\"instrument\",\"name\":\"Lead\"}".to_string(),
        );
        assert!(matches!(
            state.entries.last(),
            Some(AgentChatEntry::ToolCall(card)) if card.status == ToolCallStatus::Running
        ));

        state.on_tool_call_finished(
            "call-1",
            "track_create",
            "{\"track_id\":\"123\"}".to_string(),
            false,
        );
        match state.entries.last() {
            Some(AgentChatEntry::ToolCall(card)) => {
                assert_eq!(card.status, ToolCallStatus::Success);
                assert_eq!(
                    card.result_pretty.as_deref(),
                    Some("{\"track_id\":\"123\"}")
                );
                assert!(!card.expanded);
            }
            other => panic!("expected ToolCall card, got {other:?}"),
        }

        state.on_tool_call_started(
            "call-2".to_string(),
            "plugin_load".to_string(),
            "plugin=missing".to_string(),
            "{}".to_string(),
        );
        state.on_tool_call_finished("call-2", "plugin_load", "not found".to_string(), true);
        match state.entries.last() {
            Some(AgentChatEntry::ToolCall(card)) => {
                assert_eq!(card.status, ToolCallStatus::Error);
                assert!(card.expanded, "errored tool cards expand automatically");
            }
            other => panic!("expected ToolCall card, got {other:?}"),
        }
    }

    #[test]
    fn pending_approvals_queue_and_resolve_cleanly() {
        let mut state = AgentPanelState::default();
        state.on_tool_approval_requested(
            "call-del".to_string(),
            "track_delete".to_string(),
            "track_id=abc".to_string(),
            "{\"track_id\":\"abc\"}".to_string(),
        );
        // Duplicate request with same call_id is ignored
        state.on_tool_approval_requested(
            "call-del".to_string(),
            "track_delete".to_string(),
            "track_id=abc".to_string(),
            "{}".to_string(),
        );
        assert_eq!(state.pending_approvals.len(), 1);

        state.resolve_approval("call-del");
        assert!(state.pending_approvals.is_empty());
    }

    #[test]
    fn settings_draft_never_stores_plaintext_api_key_on_sync() {
        let mut state = AgentPanelState::default();
        state.set_providers(sample_providers());
        state.settings_draft.api_key_input = "secret-temp".to_string();

        state.sync_settings_draft_for("claude-acp");
        assert_eq!(state.settings_draft.provider_id, "claude-acp");
        assert_eq!(state.settings_draft.acp_command, "claude");
        assert_eq!(state.settings_draft.acp_args, "--acp");
        assert!(state.settings_draft.api_key_input.is_empty());

        state.sync_settings_draft_for("openai");
        assert_eq!(state.settings_draft.base_url, "https://api.openai.com/v1");
        assert_eq!(state.settings_draft.default_model, "gpt-4o");
        assert!(state.settings_draft.api_key_input.is_empty());
    }

    #[test]
    fn mutated_turn_without_text_creates_undoable_summary_entry() {
        let mut state = AgentPanelState::default();
        state.begin_user_turn("Delete clip".to_string());
        state.on_turn_started("turn-3".to_string());
        state.on_tool_call_started(
            "call-9".to_string(),
            "midi_clip_delete".to_string(),
            String::new(),
            "{}".to_string(),
        );
        state.on_tool_call_finished("call-9", "midi_clip_delete", "{}".to_string(), false);
        state.on_turn_completed("turn-3", true);

        assert!(state.entries.iter().any(|entry| matches!(
            entry,
            AgentChatEntry::Assistant {
                mutated: true,
                streaming: false,
                ..
            }
        )));
    }

    #[test]
    fn auth_required_clears_busy_and_sets_attention_badge() {
        let mut state = AgentPanelState::default();
        state.set_providers(sample_providers());
        state.selected_provider_id = "claude-acp".to_string();
        state.is_loading_models = true;
        state.begin_user_turn("Create bassline".to_string());
        state.on_tool_approval_requested(
            "c1".to_string(),
            "track_delete".to_string(),
            String::new(),
            "{}".to_string(),
        );
        assert!(!state.auth_required_message.is_some());
        assert!(state.has_attention_badge());

        state.on_auth_required("Please sign in with claude login");
        assert!(!state.is_busy);
        assert!(!state.is_loading_models);
        assert!(state.pending_approvals.is_empty());
        assert_eq!(
            state.auth_required_message.as_deref(),
            Some("Please sign in with claude login")
        );
        assert!(state.has_attention_badge());
    }

    #[test]
    fn model_names_select_first_non_default_and_format_labels() {
        let mut state = AgentPanelState::default();
        state.set_providers(sample_providers());
        state.selected_provider_id = "claude-acp".to_string();
        state.selected_model = "default".to_string();
        state.is_loading_models = true;

        state.set_models_with_names_for_provider(
            "claude-acp",
            vec![
                ("claude-sonnet-4".to_string(), "Claude Sonnet 4".to_string()),
                ("gemini-2.5-pro".to_string(), "gemini-2.5-pro".to_string()),
            ],
        );

        assert!(!state.is_loading_models);
        assert_eq!(state.selected_model, "claude-sonnet-4");
        assert_eq!(
            state.model_display_label("claude-sonnet-4"),
            "Claude Sonnet 4"
        );
        assert_eq!(
            state.model_display_label("gemini-2.5-pro"),
            "gemini-2.5-pro"
        );
    }

    #[test]
    fn model_groups_separate_base_models_and_effort_variants() {
        let mut state = AgentPanelState::default();
        state.set_providers(sample_providers());
        state.selected_provider_id = "claude-acp".to_string();
        state.set_models_with_names_for_provider(
            "claude-acp",
            vec![
                (
                    "gemini-4-neon-high".to_string(),
                    "Gemini 4 Neon (High)".to_string(),
                ),
                (
                    "gemini-4-neon-low".to_string(),
                    "Gemini 4 Neon (Low)".to_string(),
                ),
                (
                    "gemini-4-neon-medium".to_string(),
                    "Gemini 4 Neon (Medium)".to_string(),
                ),
                ("claude-sonnet-4".to_string(), "Claude Sonnet 4".to_string()),
            ],
        );

        let groups = state.model_groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].base_name, "Gemini 4 Neon");
        let efforts: Vec<&str> = groups[0]
            .variants
            .iter()
            .filter_map(|(e, _)| e.as_deref())
            .collect();
        assert_eq!(efforts, vec!["Low", "Medium", "High"]);
        assert_eq!(
            groups[0].pick_variant_for_effort(Some("High")),
            "gemini-4-neon-high"
        );
        assert_eq!(
            groups[0].pick_variant_for_effort(None),
            "gemini-4-neon-medium"
        );
        assert_eq!(groups[1].base_name, "Claude Sonnet 4");
        assert_eq!(
            groups[1].variants,
            vec![(None, "claude-sonnet-4".to_string())]
        );
    }

    #[test]
    fn abbreviate_tool_call_unwraps_mcp_and_shortens_file_paths() {
        let (tool, hint) = abbreviate_tool_call(
            "call_mcp_tool",
            r#"Arguments={0 keys}, ServerName="klyntone", ToolName="project_get_summary""#,
            r#"{"Arguments":{},"ServerName":"klyntone","ToolName":"project_get_summary"}"#,
        );
        assert_eq!(tool, "project_get_summary");
        assert_eq!(hint, None);

        let (tool2, hint2) = abbreviate_tool_call(
            "read_file",
            r#"Path="/home/daniel/.gemini/antigravity/settings.json""#,
            r#"{"Path":"/home/daniel/.gemini/antigravity/settings.json"}"#,
        );
        assert_eq!(tool2, "read_file");
        assert_eq!(hint2.as_deref(), Some("settings.json"));
    }

    #[test]
    fn floating_bubble_and_window_render_cleanly_in_egui() {
        let ctx = egui::Context::default();
        let icons = IconSet::load(&ctx);
        let mut state = AgentPanelState::default();
        state.set_providers(sample_providers());
        state.selected_provider_id = "claude-acp".to_string();
        state.live_connected = true;
        state.auth_required_message = Some("Sign in needed".to_string());
        state.login_status_message = Some("Terminal opened".to_string());

        let mut bubble_clicked = false;
        let mut out1 = ctx.run_ui(egui::RawInput::default(), |ui| {
            bubble_clicked = AgentPanel::show_bubble(ui.ctx(), &state, &icons);
        });
        out1.textures_delta.clear();
        assert!(!bubble_clicked);

        let mut actions = Vec::new();
        let mut out2 = ctx.run_ui(egui::RawInput::default(), |ui| {
            actions = AgentPanel::show_window(ui.ctx(), &mut state, &icons);
        });
        out2.textures_delta.clear();
        assert!(actions.is_empty());
    }

    #[test]
    fn floating_window_width_does_not_grow_across_frames() {
        let ctx = egui::Context::default();
        let icons = IconSet::load(&ctx);
        let mut state = AgentPanelState::default();
        state.set_providers(sample_providers());
        state.selected_provider_id = "claude-acp".to_string();
        state.set_models_with_names_for_provider(
            "claude-acp",
            vec![
                (
                    "gemini-4-neon-high".to_string(),
                    "Gemini 4 Neon (High)".to_string(),
                ),
                (
                    "gemini-4-neon-medium".to_string(),
                    "Gemini 4 Neon (Medium)".to_string(),
                ),
                (
                    "gemini-4-neon-low".to_string(),
                    "Gemini 4 Neon (Low)".to_string(),
                ),
            ],
        );
        state.live_connected = true;
        state.set_context_chips(vec!["120 BPM · 4/4".to_string(), "1 pista".to_string()]);
        state.begin_user_turn("Creá una base de batería y bajo de 8 compases".to_string());
        state.on_turn_started("turn-1".to_string());
        state.on_tool_call_started(
            "c1".to_string(),
            "call_mcp_tool".to_string(),
            r#"ToolName="project_get_summary""#.to_string(),
            r#"{"ToolName":"project_get_summary"}"#.to_string(),
        );
        state.on_tool_call_finished("c1", "call_mcp_tool", "{}".to_string(), false);
        state.on_text_delta("Listo, creé la pista y el clip MIDI.");
        state.on_turn_completed("turn-1", true);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let mut widths = Vec::new();
        for _ in 0..8 {
            let mut out = ctx.run_ui(raw.clone(), |ui| {
                let _ = AgentPanel::show_window(ui.ctx(), &mut state, &icons);
            });
            out.textures_delta.clear();
            let rect = ctx
                .memory(|m| m.area_rect(egui::Id::unique("klyntone_agent_window")))
                .expect("window area rect");
            widths.push(rect.width());
        }

        // After the initial layout settle (frame 1 -> 2), width must stay strictly constant.
        let settled = widths[2];
        for (i, w) in widths.iter().enumerate().skip(2) {
            assert!(
                (*w - settled).abs() < 0.5,
                "window width drifted on frame {i}: {widths:?}"
            );
        }
        assert!(
            settled <= 720.0,
            "window width unexpectedly expanded to {settled} (history: {widths:?})"
        );
    }

    #[test]
    fn docked_workspace_renders_all_tabs_without_growing_width() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let icons = IconSet::load(&ctx);
        let mut state = AgentPanelState::default();
        assert!(!state.is_docked);
        state.is_docked = true;
        state.set_providers(sample_providers());
        state.selected_provider_id = "claude-acp".to_string();
        state.live_connected = true;
        state.can_undo = true;
        state.project_name = "Neon Pulse".to_string();
        state.project_tempo_bpm = 124.0;
        state.project_time_sig = "4/4".to_string();
        state.project_tracks_summary = vec![
            ProjectTrackBrief {
                name: "Lead Synth".to_string(),
                kind: "Instrument".to_string(),
                fx_count: 2,
                muted: false,
                solo: false,
                selected: true,
            },
            ProjectTrackBrief {
                name: "Sub Bass".to_string(),
                kind: "Audio".to_string(),
                fx_count: 1,
                muted: true,
                solo: false,
                selected: false,
            },
        ];
        state.saved_threads = vec![SavedThreadSummary {
            id: "t-1".to_string(),
            title: "Mix bass & EQ".to_string(),
            turn_count: 4,
            model: "claude-sonnet-4".to_string(),
            is_active: true,
        }];
        state.set_context_chips(vec![
            "124 BPM".to_string(),
            "4/4".to_string(),
            "Lead Synth".to_string(),
        ]);
        state.begin_user_turn("Aplicá EQ y compresión suave al Lead Synth".to_string());
        state.on_turn_started("turn-dock".to_string());
        state.on_tool_call_started(
            "call-eq".to_string(),
            "eq_set_band".to_string(),
            "track=Lead Synth, gain=+2dB".to_string(),
            r#"{"track":"Lead Synth","freq":3200,"gain":2.0}"#.to_string(),
        );
        state.on_tool_call_finished(
            "call-eq",
            "eq_set_band",
            r#"{"ok":true}"#.to_string(),
            false,
        );
        state.on_text_delta("Apliqué un **boost de presencia** en 3.2 kHz y compresión musical.");
        state.on_turn_completed("turn-dock", true);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let tabs = [
            AgentWorkspaceTab::Chat,
            AgentWorkspaceTab::History,
            AgentWorkspaceTab::Tools,
            AgentWorkspaceTab::Project,
            AgentWorkspaceTab::Settings,
            AgentWorkspaceTab::Chat,
        ];

        let mut widths = Vec::new();
        for tab in tabs {
            state.set_active_tab(tab);
            for _ in 0..2 {
                let mut panel_w = 0.0;
                let mut out = ctx.run_ui(raw.clone(), |ui| {
                    let _ = AgentPanel::show_docked(ui, &mut state, &icons);
                    panel_w = ctx
                        .memory(|m| m.area_rect(egui::Id::unique("klyntone_agent_docked_panel")))
                        .map(|r| r.width())
                        .unwrap_or(520.0);
                });
                out.textures_delta.clear();
                widths.push(panel_w);
            }
        }

        // Verify legacy flag synchronization works bidirectionally.
        state.show_settings = true;
        state.sync_tab_flags();
        assert_eq!(state.active_tab, AgentWorkspaceTab::Settings);
        state.show_history = true;
        state.sync_tab_flags();
        assert_eq!(state.active_tab, AgentWorkspaceTab::History);
        assert!(!state.show_settings);

        let baseline = widths[2];
        for (i, w) in widths.iter().enumerate().skip(2) {
            assert!(
                (*w - baseline).abs() < 1.0,
                "docked panel width drifted on step {i}: {widths:?}"
            );
        }
        assert!(
            baseline <= 560.0,
            "docked panel width unexpectedly expanded to {baseline}: {widths:?}"
        );
    }

    #[test]
    fn provider_logos_resolve_and_render_for_all_known_providers() {
        let cases = [
            (
                "antigravity_acp",
                "Antigravity (ACP)",
                ProviderBrand::Antigravity,
            ),
            ("opencode_acp", "OpenCode (ACP)", ProviderBrand::OpenCode),
            (
                "claude_code_acp",
                "Claude Code (ACP)",
                ProviderBrand::Anthropic,
            ),
            ("anthropic", "Anthropic", ProviderBrand::Anthropic),
            ("openai", "OpenAI", ProviderBrand::OpenAi),
            ("codex_acp", "Codex CLI (ACP)", ProviderBrand::OpenAi),
            ("gemini", "Google Gemini", ProviderBrand::Gemini),
            ("gemini_acp", "Gemini CLI (ACP)", ProviderBrand::Gemini),
            ("openrouter", "OpenRouter", ProviderBrand::OpenRouter),
            ("ollama", "Ollama (local)", ProviderBrand::Ollama),
            ("custom_local", "Custom", ProviderBrand::Generic),
        ];

        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            for (id, name, expected) in cases {
                assert_eq!(provider_brand(id, name), expected);
                show_provider_logo_badge(ui, id, name, 22.0);
                show_provider_logo(ui, id, name, 15.0);
            }
        });
        out.textures_delta.clear();
    }

    #[test]
    fn floating_window_never_resizes_when_preview_and_eq_card_appear() {
        let ctx = egui::Context::default();
        let icons = IconSet::load(&ctx);
        let mut state = AgentPanelState::default();
        state.set_providers(vec![ProviderOption {
            id: "antigravity_acp".to_string(),
            name: "Antigravity (ACP)".to_string(),
            kind_label: "ACP".to_string(),
            is_acp: true,
            acp_binary_found: true,
            acp_binary_path: Some("/usr/bin/agy".to_string()),
            base_url: None,
            default_model: "gemini-4-hydrogen".to_string(),
            models: vec!["gemini-4-hydrogen".to_string()],
            model_names: BTreeMap::new(),
            acp_command: Some("agy".to_string()),
            acp_args: vec!["acp".to_string()],
            requires_api_key: false,
            has_api_key: false,
        }]);
        state.can_undo = true;

        let run_frame = |state: &mut AgentPanelState| -> Vec2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1440.0, 900.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let _ = AgentPanel::show_window(ui.ctx(), state, &icons);
            });
            out.textures_delta.clear();
            ctx.memory(|m| m.area_rect(egui::Id::unique("klyntone_agent_window")))
                .expect("agent window rect")
                .size()
        };

        // Settle initial empty chat size across 3 frames.
        let mut before = Vec2::ZERO;
        for _ in 0..3 {
            before = run_frame(&mut state);
        }

        // Now inject a mutated assistant turn with tool calls, triggering both the
        // Audio Preview bar and the "Cambios aplicados" + EQ curve card.
        state.entries.push(AgentChatEntry::User {
            text: "Mejorá la mezcla con EQ y compresión cálida".to_string(),
            context_chips: vec!["120 BPM".to_string(), "Track 1".to_string()],
        });
        state
            .entries
            .push(AgentChatEntry::ToolCall(ToolCallCardState {
                call_id: "c1".to_string(),
                name: "dsp_add_effect".to_string(),
                arguments_summary: "eq on Master".to_string(),
                arguments_pretty: "{}".to_string(),
                status: ToolCallStatus::Success,
                result_pretty: None,
                expanded: false,
            }));
        state
            .entries
            .push(AgentChatEntry::ToolCall(ToolCallCardState {
                call_id: "c2".to_string(),
                name: "dsp_add_effect".to_string(),
                arguments_summary: "compressor on Master".to_string(),
                arguments_pretty: "{}".to_string(),
                status: ToolCallStatus::Success,
                result_pretty: None,
                expanded: false,
            }));
        state.entries.push(AgentChatEntry::Assistant {
            text: "Apliqué **EQ paramétrico** y **compresión suave** en el bus Master.".to_string(),
            mutated: true,
            streaming: false,
            turn_id: "t1".to_string(),
        });

        for frame in 0..5 {
            let after = run_frame(&mut state);
            assert!(
                (after.x - before.x).abs() < 0.5 && (after.y - before.y).abs() < 0.5,
                "agent window auto-resized on frame {frame}: before={before:?}, after={after:?}"
            );
        }
    }
}
