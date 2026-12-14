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
    pub show_settings: bool,
    pub show_history: bool,
    pub saved_threads: Vec<SavedThreadSummary>,
    pub editing_custom_model: bool,
    model_combo_open: bool,
    expanded_tool_groups: HashSet<String>,
    pub settings_draft: AgentSettingsDraft,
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
            show_settings: false,
            show_history: false,
            saved_threads: Vec::new(),
            editing_custom_model: false,
            model_combo_open: false,
            expanded_tool_groups: HashSet::new(),
            settings_draft: AgentSettingsDraft::default(),
            scroll_to_bottom: false,
        }
    }
}

impl AgentPanelState {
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
                    palette::A800
                } else if response.hovered() {
                    palette::N3
                } else {
                    palette::N2
                };
                let border = if state.auth_required_message.is_some() {
                    palette::DANGER
                } else if !state.pending_approvals.is_empty() || state.is_busy {
                    palette::WARNING
                } else if response.hovered() {
                    palette::A400
                } else {
                    palette::A500
                };

                let painter = ui.painter();

                // Pulsing halo while the agent is actively working
                if state.is_busy {
                    let t = ctx.input(|i| i.time);
                    let pulse = ((t * 4.5).sin() * 0.5 + 0.5) as f32;
                    let halo_color = palette::A400.lerp_to_gamma(palette::WARNING, pulse);
                    painter.circle_filled(
                        center,
                        radius + 3.0 + pulse * 4.0,
                        Color32::from_rgba_unmultiplied(
                            halo_color.r(),
                            halo_color.g(),
                            halo_color.b(),
                            55,
                        ),
                    );
                }

                // Soft drop shadow + circular body + crisp border
                painter.circle_filled(center + Vec2::new(0.0, 3.0), radius, palette::SHADOW);
                painter.circle_filled(center, radius, bg);
                painter.circle_stroke(center, radius - 0.75, Stroke::new(1.5, border));

                // Vector AI sparkle icon centered inside the bubble
                let icon_color = if response.hovered() {
                    palette::N9
                } else {
                    palette::A300
                };
                paint_ai_sparkle_icon(painter, center, 11.5, icon_color);

                // Subtle connection status dot on bottom-right rim
                let status_center = center + Vec2::new(radius * 0.68, radius * 0.68);
                let status_color = if state.is_busy {
                    palette::WARNING
                } else if state.live_connected {
                    palette::SUCCESS
                } else {
                    palette::N6
                };
                painter.circle_filled(status_center, 5.2, palette::N0);
                painter.circle_filled(status_center, 3.8, status_color);

                // Attention badge on top-right rim (red for auth error, amber for approvals)
                if state.has_attention_badge() {
                    let badge_center = center + Vec2::new(radius * 0.68, -radius * 0.68);
                    let badge_color = if state.auth_required_message.is_some() {
                        palette::DANGER
                    } else {
                        palette::WARNING
                    };
                    painter.circle_filled(badge_center, 6.0, palette::N0);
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

    /// Renders the expanded floating chat window over the DAW and returns any emitted actions.
    pub fn show_window(
        ctx: &egui::Context,
        state: &mut AgentPanelState,
        icons: &IconSet,
    ) -> Vec<AgentPanelAction> {
        let screen = ctx.content_rect();
        let default_size = Vec2::new(400.0, 580.0);
        let default_pos = egui::pos2(
            (screen.right() - default_size.x - 18.0).max(screen.left() + 8.0),
            (screen.bottom() - default_size.y - 18.0).max(screen.top() + 8.0),
        );
        let frame = Frame::new()
            .fill(palette::N1)
            .stroke(Stroke::new(1.0, palette::N5))
            .corner_radius(CornerRadius::same(radius::PANEL))
            .inner_margin(Margin::same(10))
            .shadow(egui::Shadow {
                offset: [0, 12],
                blur: 32,
                spread: 0,
                color: palette::SHADOW,
            });
        let mut actions = Vec::new();
        egui::Window::new(tr(TextKey::UiAgentTitle))
            .id(egui::Id::unique("klyntone_agent_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .movable(true)
            .default_size(default_size)
            .min_size(Vec2::new(320.0, 380.0))
            .max_size(Vec2::new(
                (screen.width() - 24.0).max(320.0),
                (screen.height() - 24.0).max(380.0),
            ))
            .default_pos(default_pos)
            .frame(frame)
            .show(ctx, |ui| {
                actions = Self::show(ui, state, icons);
            });
        actions
    }

    /// Renders the panel contents and returns all user-triggered [`AgentPanelAction`]s.
    pub fn show(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
    ) -> Vec<AgentPanelAction> {
        let mut actions = Vec::new();
        let panel_width = ui.available_width();
        ui.set_max_width(panel_width);
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

        Self::show_header(ui, state, icons, &mut actions);
        ui.separator();

        if let Some((notice, is_error)) = state.status_notice.clone() {
            Self::show_notice_banner(ui, &notice, is_error, &mut state.status_notice);
        }

        if let Some(auth_msg) = state.auth_required_message.clone() {
            Self::show_auth_required_banner(ui, state, &auth_msg, &mut actions);
        }

        if let Some(login_msg) = state.login_status_message.clone() {
            Self::show_login_status_banner(ui, state, &login_msg, &mut actions);
        }

        if state.show_settings {
            Self::show_settings_view(ui, state, &mut actions);
            return actions;
        }

        if state.show_history {
            Self::show_history_view(ui, state, icons, &mut actions);
            return actions;
        }

        Self::show_context_chips(ui, state);

        let input_area_height = 112.0;
        let chat_height = (ui.available_height() - input_area_height).max(96.0);
        ui.allocate_ui(Vec2::new(ui.available_width(), chat_height), |ui| {
            Self::show_chat_stream(ui, state, icons, &mut actions);
        });

        ui.separator();
        Self::show_input_area(ui, state, &mut actions);

        actions
    }

    fn show_header(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        ui.horizontal(|ui| {
            let dot_color = if state.is_busy {
                palette::A400
            } else if state.live_connected {
                palette::SUCCESS
            } else {
                palette::WARNING
            };
            let (dot_rect, dot_resp) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter()
                .circle_filled(dot_rect.center(), 3.5, dot_color);
            dot_resp.on_hover_text(if state.live_connected {
                tr(TextKey::UiAgentLiveConnected)
            } else {
                tr(TextKey::UiAgentLiveOffline)
            });

            ui.label(
                RichText::new(tr(TextKey::UiAgentTitle))
                    .font(font_ui_semibold(13.5))
                    .color(palette::N9),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Self::compact_icon_btn(ui, &icons.minus, tr(TextKey::UiAgentMinimizeTooltip))
                    .clicked()
                {
                    actions.push(AgentPanelAction::ClosePanel);
                }

                let settings_kind = if state.show_settings {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if ui_kit::button(ui, settings_kind, tr(TextKey::UiAgentSettingsBtn))
                    .on_hover_text(tr(TextKey::UiAgentSettingsTooltip))
                    .clicked()
                {
                    state.show_settings = !state.show_settings;
                    if state.show_settings {
                        state.show_history = false;
                        let target = state.selected_provider_id.clone();
                        state.sync_settings_draft_for(&target);
                    }
                }

                ui.add_enabled_ui(!state.is_busy, |ui| {
                    let history_resp = Self::compact_icon_btn_active(
                        ui,
                        &icons.history_restore,
                        state.show_history,
                        tr(TextKey::UiAgentHistoryTooltip),
                    );
                    if history_resp.clicked() {
                        state.show_history = !state.show_history;
                        if state.show_history {
                            state.show_settings = false;
                        }
                    }

                    if ui_kit::button(ui, ButtonKind::Secondary, tr(TextKey::UiAgentNewChatBtn))
                        .on_hover_text(tr(TextKey::UiAgentNewChatTooltip))
                        .clicked()
                    {
                        state.show_history = false;
                        state.show_settings = false;
                        actions.push(AgentPanelAction::NewChat);
                    }
                });
            });
        });

        // Row 1: Provider + Preset
        ui.horizontal(|ui| {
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
                let row_w = ui.available_width();
                let spacing = ui.spacing().item_spacing.x;
                let logo_badge_w = 22.0;
                if let Some(active) = state.active_provider() {
                    show_provider_logo_badge(ui, &active.id, &active.name, logo_badge_w);
                } else {
                    show_provider_logo_badge(ui, "", "", logo_badge_w);
                }
                let remaining_w = (row_w - logo_badge_w - spacing).max(180.0);
                let combo_width = ((remaining_w - spacing - 8.0) * 0.56).max(100.0);
                let preset_width = (remaining_w - combo_width - spacing - 8.0).max(80.0);
                egui::ComboBox::from_id_salt("agent_provider_combo")
                    .width(combo_width)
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
                    .width(preset_width)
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
        });

        // Row 1b: ACP CLI status badge + Sign in button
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

        // Row 2: Model selector + separate Effort selector + refresh button
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(TextKey::UiAgentModelLabel))
                    .font(font_ui_medium(11.5))
                    .color(palette::N7),
            );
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
                let has_effort_selector =
                    !state.editing_custom_model && !effort_variants.is_empty();

                let spacing = ui.spacing().item_spacing.x;
                let spinner_space = if state.is_loading_models {
                    14.0 + spacing
                } else {
                    0.0
                };
                let effort_w = 82.0;
                let effort_space = if has_effort_selector {
                    effort_w + spacing + 4.0
                } else {
                    0.0
                };
                let refresh_space = 22.0 + spacing + spinner_space + effort_space + 8.0;
                let selector_width = (ui.available_width() - refresh_space).max(88.0);

                if state.editing_custom_model {
                    let edit_width = (selector_width - 28.0).max(72.0);
                    let model_edit = ui.add_sized(
                        [edit_width, 24.0],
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
                                        actions.push(AgentPanelAction::SelectModel(
                                            variant_id.clone(),
                                        ));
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

    fn show_context_chips(ui: &mut Ui, state: &AgentPanelState) {
        if state.context_chips.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            for (idx, chip_label) in state.context_chips.iter().enumerate() {
                let tone = if idx == 0 {
                    ChipTone::Accent
                } else {
                    ChipTone::Neutral
                };
                ui_kit::chip(ui, chip_label.as_str(), tone);
            }
        });
    }

    fn show_chat_stream(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        icons: &IconSet,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        let stream_w = (ui.available_width() - 12.0).max(120.0);
        let scroll = ScrollArea::vertical()
            .id_salt("agent_chat_scroll")
            .auto_shrink([false, false])
            .stick_to_bottom(true);

        scroll.show(ui, |ui| {
            ui.set_width(stream_w);
            if state.entries.is_empty() && state.pending_approvals.is_empty() {
                ui_kit::panel_frame().show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(TextKey::UiAgentEmptyTitle))
                            .font(font_ui_medium(12.5))
                            .color(palette::N8),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(TextKey::UiAgentEmptySubtitle))
                            .font(font_ui(11.5))
                            .color(palette::N7),
                    );
                });
            }

            let mut undo_clicked = false;
            let total_entries = state.entries.len();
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
                    ui.add_space(2.0);
                    continue;
                }

                match &mut state.entries[idx] {
                    AgentChatEntry::User {
                        text,
                        context_chips,
                    } => {
                        Self::show_user_entry(ui, text, context_chips);
                    }
                    AgentChatEntry::Assistant {
                        text,
                        mutated,
                        streaming,
                        ..
                    } => {
                        if Self::show_assistant_entry(
                            ui,
                            text,
                            *mutated,
                            *streaming,
                            state.can_undo && !state.is_busy,
                            icons,
                        ) {
                            undo_clicked = true;
                        }
                    }
                    AgentChatEntry::SystemError { message } => {
                        Self::show_error_entry(ui, message);
                    }
                    AgentChatEntry::ToolCall(_) => unreachable!(),
                }
                ui.add_space(4.0);
                idx += 1;
            }

            if undo_clicked {
                actions.push(AgentPanelAction::UndoLastTurn);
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

    fn show_user_entry(ui: &mut Ui, text: &str, context_chips: &[String]) {
        Frame::new()
            .fill(palette::A900)
            .stroke(Stroke::new(1.0, palette::A700))
            .corner_radius(CornerRadius::same(radius::PANEL))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(tr(TextKey::UiAgentUserLabel))
                        .font(font_ui_semibold(10.5))
                        .color(palette::A300),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(RichText::new(text).font(font_ui(12.5)).color(palette::N9))
                        .wrap()
                        .selectable(true),
                );
                if !context_chips.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(context_chips.join(" · "))
                            .font(font_data(10.0))
                            .color(palette::A300),
                    );
                }
            });
    }

    fn show_assistant_entry(
        ui: &mut Ui,
        text: &str,
        mutated: bool,
        streaming: bool,
        can_undo: bool,
        icons: &IconSet,
    ) -> bool {
        let mut undo_clicked = false;
        Frame::new()
            .fill(palette::N2)
            .stroke(Stroke::new(1.0, palette::N4))
            .corner_radius(CornerRadius::same(radius::PANEL))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(TextKey::UiAgentTitle))
                            .font(font_ui_semibold(10.5))
                            .color(palette::A400),
                    );
                    if streaming {
                        ui_kit::badge(ui, tr(TextKey::UiAgentStatusStreaming), ChipTone::Accent);
                    } else if mutated {
                        ui_kit::badge(ui, tr(TextKey::UiAgentStatusModified), ChipTone::Success);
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
                                    if ui_kit::button(
                                        ui,
                                        ButtonKind::Secondary,
                                        tr(TextKey::UiAgentUndoTurnBtn),
                                    )
                                    .on_hover_text(tr(TextKey::UiAgentUndoTurnTooltip))
                                    .clicked()
                                    {
                                        undo_clicked = true;
                                    }
                                });
                            }
                        });
                    }
                });
                if !text.trim().is_empty() {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(text).font(font_ui(12.5)).color(palette::N9),
                        )
                        .wrap()
                        .selectable(true),
                    );
                }
            });
        undo_clicked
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
            .fill(palette::N0)
            .stroke(Stroke::new(1.0, palette::N4))
            .corner_radius(CornerRadius::same(radius::CONTROL))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut text = json_text;
                ui.add(
                    TextEdit::multiline(&mut text)
                        .font(font_data(10.5))
                        .text_color(palette::N8)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .frame(Frame::NONE),
                );
            });
    }

    fn show_error_entry(ui: &mut Ui, message: &str) {
        Frame::new()
            .fill(palette::N1.lerp_to_gamma(palette::DANGER, 0.14))
            .stroke(Stroke::new(1.0, palette::DANGER))
            .corner_radius(CornerRadius::same(radius::CONTROL))
            .inner_margin(Margin::same(8))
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
                            .color(palette::N9),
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

    fn show_input_area(
        ui: &mut Ui,
        state: &mut AgentPanelState,
        actions: &mut Vec<AgentPanelAction>,
    ) {
        let prompt_resp = ui.add(
            TextEdit::multiline(&mut state.draft_prompt)
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .font(font_ui(12.5))
                .hint_text(tr(TextKey::UiAgentPromptHint))
                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
        );
        ui_kit::focus_ring_for(ui, &prompt_resp, radius::CONTROL);

        let enter_pressed = prompt_resp.has_focus()
            && ui.input(|i| {
                i.key_pressed(Key::Enter)
                    && !i.modifiers.shift
                    && !i.modifiers.command
                    && !i.modifiers.alt
            });

        ui.horizontal(|ui| {
            let mode_label = if state.confirm_destructive {
                tr(TextKey::UiAgentSafetyConfirm)
            } else {
                tr(TextKey::UiAgentSafetyAuto)
            };
            ui.label(
                RichText::new(mode_label)
                    .font(font_ui(11.0))
                    .color(palette::N7),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if state.is_busy {
                    if ui_kit::button(ui, ButtonKind::Danger, tr(TextKey::UiAgentCancelBtn))
                        .clicked()
                    {
                        actions.push(AgentPanelAction::CancelTurn);
                    }
                } else {
                    let can_send = !state.draft_prompt.trim().is_empty();
                    ui.add_enabled_ui(can_send, |ui| {
                        let clicked =
                            ui_kit::button(ui, ButtonKind::Primary, tr(TextKey::UiAgentSendBtn))
                                .clicked();
                        if (clicked || enter_pressed) && can_send {
                            let prompt = state.draft_prompt.trim().to_string();
                            state.draft_prompt.clear();
                            actions.push(AgentPanelAction::SendPrompt(prompt));
                        }
                    });
                }
            });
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
                        state.show_settings = false;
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
                state.show_history = false;
            }
            ui.label(
                RichText::new(tr(TextKey::UiAgentHistoryTitle))
                    .font(font_ui_semibold(13.0))
                    .color(palette::N9),
            );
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
                        palette::A500
                    } else {
                        palette::N4
                    };
                    let fill = if thread.is_active {
                        palette::N2.lerp_to_gamma(palette::A700, 0.16)
                    } else {
                        palette::N2
                    };
                    Frame::new()
                        .fill(fill)
                        .stroke(Stroke::new(1.0, border))
                        .corner_radius(CornerRadius::same(radius::CONTROL))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width((stream_w - 18.0).max(100.0));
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
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    state.show_history = false;
                                    actions.push(AgentPanelAction::SelectSavedThread(
                                        thread.id.clone(),
                                    ));
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                    ui.add_space(4.0);
                }
            });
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
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
        let bg = if response.is_pointer_button_down_on() || active {
            palette::A700
        } else if response.hovered() {
            palette::N4
        } else {
            Color32::TRANSPARENT
        };
        if bg.a() > 0 {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(radius::CONTROL), bg);
        }
        let tint = if active {
            palette::A300
        } else if response.hovered() {
            palette::N9
        } else {
            palette::N7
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
    painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), palette::N2);
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius::CONTROL),
        Stroke::new(1.0, palette::N4),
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
            settled <= 440.0,
            "window width unexpectedly expanded to {settled} (history: {widths:?})"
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
}
