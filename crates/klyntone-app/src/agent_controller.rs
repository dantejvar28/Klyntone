//! Controller bridging `klyntone-agent::AgentRuntime` to `klyntone-ui::AgentPanel`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use klyntone_agent::{
    AgentConfig, AgentError, AgentEvent, AgentRuntime, ApprovalMode, ApprovalSender,
    ChatHistoryStore, ChatMessage, CredentialStore, ModelInfo, MusicalPreset, PersistedChatThread,
    ProjectChatHistory, ProviderConfig, ProviderKind, SttBackendKind, WhisperDownloadEvent,
    detect_whisper_binary, now_unix_secs, project_storage_key, whisper_model_path,
};
use klyntone_agent_tools::SelectionContext;
use klyntone_core::{Project, TrackKind};
use klyntone_dsp::hum_to_midi::{HumConfig, analyze_hum, format_hum_for_agent_prompt};
use klyntone_i18n::{Language, TextKey, tr, tr_fmt, tr_lang_fmt};
use klyntone_mcp::{HeadlessExecutor, LiveIpcExecutor, LiveSessionInfo};
use klyntone_ui::{
    AgentChatEntry, AgentPanelAction, AgentPanelState, ProjectTrackBrief, ProviderOption,
    SavedThreadSummary, ToolCallCardState, ToolCallStatus, VoiceCaptureUiMode,
};
use serde_json::Value;

use crate::voice_capture::{CapturePurpose, CapturedAudio, VoiceCaptureHandle};

/// Side-effect flags returned by [`AgentController::handle_actions`] for `KlyntoneApp`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ControllerOutcome {
    pub close_panel: bool,
    pub request_undo: bool,
    pub toggle_dock_mode: bool,
    pub toggle_preview_playback: bool,
    pub update_input_device: Option<Option<String>>,
}

struct PendingModelRefresh {
    provider_id: String,
    rx: Receiver<klyntone_agent::AgentResult<Vec<ModelInfo>>>,
    silent: bool,
}

type HumAnalysisResult = Result<(String, usize, String), String>;

/// Manages the lifecycle of `AgentRuntime`, streaming events, approval senders,
/// DAW context extraction, and panel state.
pub struct AgentController {
    pub panel_open: bool,
    pub state: AgentPanelState,
    runtime: Option<AgentRuntime>,
    runtime_rx: Option<Receiver<Result<(AgentRuntime, bool), String>>>,
    pending_approvals: HashMap<String, ApprovalSender>,
    model_refresh_rx: Option<PendingModelRefresh>,
    auto_refreshed_on_first_open: bool,
    persist_config: bool,
    persist_history: bool,
    history_store: ChatHistoryStore,
    active_project_key: Option<String>,
    active_project_label: String,
    active_thread_id: Option<String>,
    pending_restore_thread: Option<PersistedChatThread>,
    context_summary: String,
    preferred_input_device: Option<String>,
    project_bpm: f64,
    voice_capture: Option<VoiceCaptureHandle>,
    stt_rx: Option<Receiver<klyntone_agent::AgentResult<String>>>,
    hum_rx: Option<Receiver<HumAnalysisResult>>,
    whisper_download_rx: Option<Receiver<WhisperDownloadEvent>>,
    whisper_downloading_model: Option<String>,
}

impl AgentController {
    /// Initializes the agent controller, connecting asynchronously to `live_session`
    /// when available (so `LiveIpcExecutor::connect_session`'s Ping never deadlocks
    /// `KlyntoneApp::new` before the first frame drains `LiveBridge`).
    pub fn new(live_session: Option<LiveSessionInfo>) -> Self {
        let config = AgentConfig::load_default().unwrap_or_default();
        let credentials = Arc::new(CredentialStore::new());
        let mut state = AgentPanelState::default();
        sync_state_from_config(&mut state, &config, &credentials, false, None);

        let (runtime, runtime_rx) = match live_session {
            Some(info) => {
                let (tx, rx) = mpsc::channel();
                let cfg = config.clone();
                let creds = Arc::clone(&credentials);
                std::thread::Builder::new()
                    .name("klyntone-agent-init".to_string())
                    .spawn(move || {
                        let res = init_runtime_with_live_fallback(cfg, creds, Some(info));
                        let _ = tx.send(res);
                    })
                    .ok();
                (None, Some(rx))
            }
            None => match init_runtime_with_live_fallback(config, credentials, None) {
                Ok((rt, live)) => {
                    sync_state_from_config(
                        &mut state,
                        rt.config(),
                        rt.credentials(),
                        live,
                        Some(&rt),
                    );
                    (Some(rt), None)
                }
                Err(err) => {
                    let msg = tr_fmt(TextKey::AppAgentErrRuntimeUnavailable, &[("error", &err)]);
                    state.set_notice(msg, true);
                    (None, None)
                }
            },
        };

        let mut controller = Self {
            panel_open: false,
            state,
            runtime,
            runtime_rx,
            pending_approvals: HashMap::new(),
            model_refresh_rx: None,
            auto_refreshed_on_first_open: false,
            persist_config: true,
            persist_history: true,
            history_store: ChatHistoryStore::new(),
            active_project_key: None,
            active_project_label: String::new(),
            active_thread_id: None,
            pending_restore_thread: None,
            context_summary: String::new(),
            preferred_input_device: None,
            project_bpm: 120.0,
            voice_capture: None,
            stt_rx: None,
            hum_rx: None,
            whisper_download_rx: None,
            whisper_downloading_model: None,
        };
        controller.maybe_auto_refresh_active_provider();
        controller
    }

    /// Creates a hermetic in-memory controller for UI/unit tests without touching
    /// the OS keyring, disk config, or spawning background threads.
    #[cfg(test)]
    pub fn for_test() -> Self {
        let config = AgentConfig::default();
        let credentials = Arc::new(CredentialStore::with_in_memory());
        let executor = HeadlessExecutor::from_options(None, None).expect("headless executor");
        let runtime = AgentRuntime::new(config.clone(), credentials.clone(), executor).ok();
        let mut state = AgentPanelState::default();
        sync_state_from_config(&mut state, &config, &credentials, false, runtime.as_ref());
        Self {
            panel_open: false,
            state,
            runtime,
            runtime_rx: None,
            pending_approvals: HashMap::new(),
            model_refresh_rx: None,
            auto_refreshed_on_first_open: false,
            persist_config: false,
            persist_history: false,
            history_store: ChatHistoryStore::with_dir(
                std::env::temp_dir().join("klyntone_agent_test_unused"),
            ),
            active_project_key: None,
            active_project_label: String::new(),
            active_thread_id: None,
            pending_restore_thread: None,
            context_summary: String::new(),
            preferred_input_device: None,
            project_bpm: 120.0,
            voice_capture: None,
            stt_rx: None,
            hum_rx: None,
            whisper_download_rx: None,
            whisper_downloading_model: None,
        }
    }

    /// Synchronizes per-project chat persistence when a project is opened or switched.
    ///
    /// Unsaved projects (`project_path == None`) are kept strictly in memory so they
    /// never share a global chat history across sessions or leak into opened projects.
    pub fn sync_project(&mut self, project_path: Option<&Path>, project_name: &str) {
        if !self.persist_history {
            return;
        }
        let next_key = project_path.map(|path| project_storage_key(Some(path), project_name));
        if self.active_project_key == next_key {
            return;
        }

        if self.active_project_key.is_some() && !self.state.entries.is_empty() {
            self.persist_current_thread();
        }

        self.active_project_key = next_key.clone();
        self.active_project_label = project_name.to_string();
        if let Some(key) = next_key {
            let history = self.history_store.load(&key);
            if let Some(thread) = history.active_thread().cloned() {
                self.load_thread_into_ui_and_runtime(thread);
            } else {
                self.clear_active_chat_state();
            }
            self.refresh_saved_threads_ui(&history);
        } else {
            self.clear_active_chat_state();
            self.state.saved_threads.clear();
        }
    }

    /// Resets the agent chat when the user creates a brand-new unsaved project.
    pub fn reset_for_new_project(&mut self) {
        if self.active_project_key.is_some() && !self.state.entries.is_empty() {
            self.persist_current_thread();
        }
        self.active_project_key = None;
        self.active_project_label.clear();
        self.clear_active_chat_state();
        self.state.saved_threads.clear();
    }

    /// Binds the current session to a newly saved project path (Save / Save As),
    /// persisting any in-memory chat from an unsaved session into that project.
    pub fn bind_saved_project(&mut self, project_path: &Path, project_name: &str) {
        if !self.persist_history {
            return;
        }
        let next_key = project_storage_key(Some(project_path), project_name);
        self.active_project_key = Some(next_key.clone());
        self.active_project_label = project_name.to_string();
        if !self.state.entries.is_empty() {
            self.persist_current_thread();
        } else {
            let history = self.history_store.load(&next_key);
            self.refresh_saved_threads_ui(&history);
        }
    }

    fn clear_active_chat_state(&mut self) {
        self.active_thread_id = None;
        self.pending_restore_thread = None;
        for (_, tx) in self.pending_approvals.drain() {
            let _ = tx.send(false);
        }
        if let Some(rt) = &self.runtime {
            rt.clear_session();
        }
        self.state.clear_chat();
    }

    fn load_thread_into_ui_and_runtime(&mut self, thread: PersistedChatThread) {
        self.active_thread_id = Some(thread.id.clone());
        self.state.clear_chat();
        self.state.entries = rebuild_entries_from_messages(&thread.messages);
        self.state.scroll_to_bottom = true;
        if let Some(rt) = &self.runtime {
            rt.restore_session(thread.id, thread.messages);
            self.pending_restore_thread = None;
        } else {
            self.pending_restore_thread = Some(thread);
        }
    }

    fn persist_current_thread(&mut self) {
        if !self.persist_history {
            return;
        }
        let Some(project_key) = self.active_project_key.clone() else {
            return;
        };
        let Some(rt) = &self.runtime else {
            return;
        };
        let Some(snapshot) = rt.try_session_snapshot() else {
            return;
        };
        if snapshot.messages.is_empty() {
            return;
        }
        let thread_id = self
            .active_thread_id
            .clone()
            .unwrap_or_else(|| snapshot.id.clone());
        self.active_thread_id = Some(thread_id.clone());
        let title = PersistedChatThread::derive_title(&snapshot.messages);
        let thread = PersistedChatThread {
            id: thread_id,
            title,
            updated_at_secs: now_unix_secs(),
            provider_id: self.state.selected_provider_id.clone(),
            model: self.state.selected_model.clone(),
            preset: self.state.selected_preset.clone(),
            messages: snapshot.messages,
        };
        match self
            .history_store
            .upsert_thread(&project_key, &self.active_project_label, thread)
        {
            Ok(history) => self.refresh_saved_threads_ui(&history),
            Err(err) => {
                tracing::warn!(%err, project_key, "failed to persist AI chat history");
            }
        }
    }

    fn refresh_saved_threads_ui(&mut self, history: &ProjectChatHistory) {
        let active_id = self
            .active_thread_id
            .as_deref()
            .or(history.active_thread_id.as_deref());
        self.state.saved_threads = history
            .threads
            .iter()
            .map(|t| SavedThreadSummary {
                id: t.id.clone(),
                title: t.title.clone(),
                turn_count: t.user_turn_count(),
                model: t.model.clone(),
                is_active: active_id == Some(t.id.as_str()),
            })
            .collect();
    }

    /// Opens or closes the floating agent window, triggering background model
    /// discovery the first time the panel is opened with a `["default"]` provider.
    pub fn set_panel_open(&mut self, open: bool) {
        if open && !self.panel_open {
            self.panel_open = true;
            if !self.auto_refreshed_on_first_open {
                self.auto_refreshed_on_first_open = true;
                self.maybe_auto_refresh_if_default_only();
            }
        } else {
            self.panel_open = open;
        }
    }

    /// Toggles the floating agent window between bubble and expanded chat.
    pub fn toggle_panel(&mut self) {
        self.set_panel_open(!self.panel_open);
    }

    fn can_auto_refresh(rt: &AgentRuntime, provider: &ProviderConfig) -> bool {
        match provider.kind {
            ProviderKind::Acp => rt.probe_acp_binary(provider).is_some(),
            _ => !provider.requires_api_key || rt.credentials().has_api_key(&provider.id),
        }
    }

    fn maybe_auto_refresh_active_provider(&mut self) {
        if self.model_refresh_rx.is_some() {
            return;
        }
        let Some(rt) = &self.runtime else {
            return;
        };
        let active_id = rt.config().active_provider_id.clone();
        let Some(provider) = rt.config().provider_by_id(&active_id) else {
            return;
        };
        if Self::can_auto_refresh(rt, provider) {
            self.start_model_refresh(&active_id, true);
        }
    }

    fn maybe_auto_refresh_if_default_only(&mut self) {
        if self.model_refresh_rx.is_some() {
            return;
        }
        let Some(rt) = &self.runtime else {
            return;
        };
        let active_id = rt.config().active_provider_id.clone();
        let Some(provider) = rt.config().provider_by_id(&active_id) else {
            return;
        };
        let default_only = provider.models.is_empty() || provider.models == ["default"];
        if default_only && Self::can_auto_refresh(rt, provider) {
            self.start_model_refresh(&active_id, true);
        }
    }

    fn start_model_refresh(&mut self, provider_id: &str, silent: bool) {
        if let Some(rt) = &self.runtime
            && rt.config().provider_by_id(provider_id).is_some()
        {
            let rx = rt.list_models_async_for(provider_id);
            self.model_refresh_rx = Some(PendingModelRefresh {
                provider_id: provider_id.to_string(),
                rx,
                silent,
            });
            self.state.is_loading_models = true;
        } else {
            self.state.is_loading_models = false;
        }
    }

    /// Recomputes automatic DAW context chips and the prompt `context_summary`.
    pub fn sync_context(
        &mut self,
        project: &Project,
        selection: &SelectionContext,
        can_undo: bool,
    ) {
        let (chips, summary) = build_daw_context(project, selection);
        self.state.set_context_chips(chips);
        self.state.can_undo = can_undo;
        self.context_summary = summary;
        self.project_bpm = project.tempo.bpm;
        self.state.project_name = project.name.clone();
        self.state.project_tempo_bpm = project.tempo.bpm;
        self.state.project_time_sig = format!(
            "{}/{}",
            project.tempo.time_sig_num, project.tempo.time_sig_den
        );
        self.state.project_tracks_summary = project
            .tracks
            .iter()
            .map(|track| ProjectTrackBrief {
                name: track.name.clone(),
                kind: match track.kind {
                    TrackKind::Audio => "Audio",
                    TrackKind::Instrument => "Inst",
                    TrackKind::Bus => "Bus",
                    TrackKind::Video => "Video",
                }
                .to_string(),
                fx_count: track.effects.len() + usize::from(track.instrument.is_some()),
                muted: track.muted,
                solo: track.solo,
                selected: selection.selected_track_id == Some(track.id),
            })
            .collect();
    }

    /// Updates the preferred audio input device name used for STT and Hum-to-MIDI.
    pub fn sync_input_device(&mut self, device: Option<&str>) {
        let next = device.map(ToString::to_string);
        if self.preferred_input_device != next {
            self.preferred_input_device = next.clone();
            self.state.stt_draft.selected_input_device = next;
        }
        if self.state.stt_draft.input_devices.is_empty() && self.persist_config {
            self.state.stt_draft.input_devices = VoiceCaptureHandle::list_input_devices();
        }
    }

    fn finish_voice_capture(&mut self, captured: CapturedAudio) {
        self.state.voice_level = 0.0;
        self.state.voice_elapsed_secs = 0.0;
        if captured.samples.is_empty() || captured.duration_secs < 0.15 {
            self.state.voice_mode = VoiceCaptureUiMode::Idle;
            self.state
                .set_notice("Grabación demasiado corta; intentá de nuevo.", true);
            return;
        }
        match captured.purpose {
            CapturePurpose::SpeechToText => {
                let Some(rt) = &self.runtime else {
                    self.state.voice_mode = VoiceCaptureUiMode::Idle;
                    self.state.set_notice(
                        tr(TextKey::AppAgentErrRuntimeInitializing).to_string(),
                        true,
                    );
                    return;
                };
                self.state.voice_mode = VoiceCaptureUiMode::Transcribing;
                self.stt_rx =
                    Some(rt.transcribe_audio_async(captured.samples, captured.sample_rate));
            }
            CapturePurpose::HumToMidi => {
                self.state.voice_mode = VoiceCaptureUiMode::AnalyzingHum;
                let bpm = self.project_bpm.clamp(20.0, 300.0);
                let context_hint =
                    (!self.context_summary.is_empty()).then(|| self.context_summary.clone());
                let (tx, rx) = mpsc::channel();
                self.hum_rx = Some(rx);
                std::thread::Builder::new()
                    .name("klyntone-hum-analyze".to_string())
                    .spawn(move || {
                        let cfg = HumConfig {
                            sample_rate: captured.sample_rate,
                            bpm,
                            ..HumConfig::default()
                        };
                        let analysis = analyze_hum(&captured.samples, &cfg);
                        let res = if analysis.notes.is_empty() {
                            Err("No se detectó ninguna melodía clara en el tarareo. Probá acercarte al micrófono o tararear un poco más fuerte.".to_string())
                        } else {
                            let note_count = analysis.notes.len();
                            let key_label = analysis.estimated_key.label();
                            let prompt = format_hum_for_agent_prompt(
                                &analysis,
                                context_hint.as_deref(),
                            );
                            Ok((prompt, note_count, key_label))
                        };
                        let _ = tx.send(res);
                    })
                    .ok();
            }
        }
    }

    fn send_user_prompt(&mut self, prompt: String) {
        let Some(rt) = &self.runtime else {
            self.state
                .on_error(tr(TextKey::AppAgentErrRuntimeInitializing).to_string());
            return;
        };
        self.state.begin_user_turn(prompt.clone());
        let context = (!self.context_summary.is_empty()).then(|| self.context_summary.clone());
        if let Err(err) = rt.send_prompt(prompt, context) {
            self.state.on_error(err.to_string());
        }
    }

    fn send_background_prompt(&mut self, prompt: String) {
        let Some(rt) = &self.runtime else {
            self.state
                .on_error(tr(TextKey::AppAgentErrRuntimeInitializing).to_string());
            return;
        };
        self.state.begin_background_turn();
        let context = (!self.context_summary.is_empty()).then(|| self.context_summary.clone());
        if let Err(err) = rt.send_prompt(prompt, context) {
            self.state.on_error(err.to_string());
        }
    }

    /// Polls background initialization, model refresh, and streaming `AgentEvent`s.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.runtime_rx {
            match rx.try_recv() {
                Ok(Ok((rt, live_connected))) => {
                    self.runtime_rx = None;
                    sync_state_from_config(
                        &mut self.state,
                        rt.config(),
                        rt.credentials(),
                        live_connected,
                        Some(&rt),
                    );
                    if !live_connected {
                        self.state
                            .set_notice(tr(TextKey::AppAgentNoticeHeadlessFallback), false);
                    }
                    if let Some(pending) = self.pending_restore_thread.take() {
                        rt.restore_session(pending.id, pending.messages);
                    }
                    self.runtime = Some(rt);
                    self.maybe_auto_refresh_active_provider();
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.runtime_rx = None;
                    let msg = tr_fmt(TextKey::AppAgentErrInitFailed, &[("error", &err)]);
                    self.state.set_notice(msg, true);
                    ctx.request_repaint();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(16));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.runtime_rx = None;
                }
            }
        }

        if let Some(pending) = &self.model_refresh_rx {
            let silent = pending.silent;
            let pid = pending.provider_id.clone();
            match pending.rx.try_recv() {
                Ok(Ok(models)) => {
                    self.model_refresh_rx = None;
                    if models.is_empty() {
                        self.state.is_loading_models = false;
                    } else {
                        let ids: Vec<String> = models.iter().map(|m| m.id.clone()).collect();
                        let pairs: Vec<(String, String)> =
                            models.into_iter().map(|m| (m.id, m.name)).collect();
                        if let Some(rt) = &mut self.runtime {
                            if let Some(provider) = rt.config_mut().provider_by_id_mut(&pid) {
                                provider.models = ids.clone();
                            }
                            if rt.config().active_provider_id == pid {
                                let current = rt
                                    .config()
                                    .active_model
                                    .clone()
                                    .or_else(|| {
                                        rt.config()
                                            .provider_by_id(&pid)
                                            .map(|p| p.default_model.clone())
                                    })
                                    .unwrap_or_default();
                                if current.trim().is_empty()
                                    || current == "default"
                                    || !ids.iter().any(|m| m == &current)
                                {
                                    let first_valid = ids
                                        .iter()
                                        .find(|m| m.as_str() != "default")
                                        .cloned()
                                        .unwrap_or_else(|| ids[0].clone());
                                    rt.set_active_model(first_valid);
                                }
                            }
                            if self.persist_config {
                                let _ = rt.save_config();
                            }
                        }
                        self.state.auth_required_message = None;
                        self.state.login_status_message = None;
                        self.state.set_models_with_names_for_provider(&pid, pairs);
                        if !silent {
                            self.state
                                .set_notice(tr(TextKey::AppAgentNoticeModelsRefreshed), false);
                        }
                    }
                    ctx.request_repaint();
                }
                Ok(Err(AgentError::AuthRequired { message, .. })) => {
                    self.model_refresh_rx = None;
                    self.state.is_loading_models = false;
                    self.state.auth_required_message = Some(message);
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.model_refresh_rx = None;
                    self.state.is_loading_models = false;
                    if !silent {
                        let msg = tr_fmt(
                            TextKey::AppAgentErrRefreshModels,
                            &[("error", &err.to_string())],
                        );
                        self.state.set_notice(msg, true);
                    } else {
                        tracing::debug!(provider = %pid, %err, "background model refresh failed");
                    }
                    ctx.request_repaint();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.model_refresh_rx = None;
                    self.state.is_loading_models = false;
                }
            }
        }

        let Some(rt) = &self.runtime else {
            return;
        };

        let events = rt.poll_events();
        let had_events = !events.is_empty();
        let mut should_persist = false;
        for event in events {
            if matches!(
                event,
                AgentEvent::TurnCompleted { .. } | AgentEvent::Error { .. }
            ) {
                should_persist = true;
            }
            apply_agent_event(&mut self.state, &mut self.pending_approvals, event);
        }

        let is_busy_now = self.state.is_busy || rt.is_busy();
        if should_persist {
            self.persist_current_thread();
        }

        if is_busy_now || had_events {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        // Poll active microphone capture (live VU meter + auto-stop on max duration).
        if let Some(handle) = &self.voice_capture {
            self.state.voice_level = handle.live_level();
            self.state.voice_elapsed_secs = handle.elapsed_secs();
            if handle.is_limit_reached()
                && let Some(handle) = self.voice_capture.take()
            {
                let captured = handle.stop();
                self.finish_voice_capture(captured);
            }
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        // Poll async Speech-to-Text transcription result.
        if let Some(rx) = &self.stt_rx {
            match rx.try_recv() {
                Ok(Ok(text)) => {
                    self.stt_rx = None;
                    self.state.voice_mode = VoiceCaptureUiMode::Idle;
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        self.state
                            .set_notice("No se detectó voz en la grabación.", true);
                    } else {
                        if !self.state.draft_prompt.trim().is_empty()
                            && !self.state.draft_prompt.ends_with(' ')
                        {
                            self.state.draft_prompt.push(' ');
                        }
                        self.state.draft_prompt.push_str(trimmed);
                        self.state.set_notice("Voz transcrita al mensaje.", false);
                    }
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.stt_rx = None;
                    self.state.voice_mode = VoiceCaptureUiMode::Idle;
                    self.state.set_notice(err.to_string(), true);
                    ctx.request_repaint();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.stt_rx = None;
                    self.state.voice_mode = VoiceCaptureUiMode::Idle;
                }
            }
        }

        // Poll async Hum-to-MIDI DSP analysis result and dispatch to the agent.
        if let Some(rx) = &self.hum_rx {
            match rx.try_recv() {
                Ok(Ok((prompt, note_count, key_label))) => {
                    self.hum_rx = None;
                    self.state.voice_mode = VoiceCaptureUiMode::Idle;
                    self.state.set_notice(
                        format!(
                            "Tarareo analizado ({note_count} notas · {key_label}) — convirtiendo con el agente..."
                        ),
                        false,
                    );
                    self.send_background_prompt(prompt);
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.hum_rx = None;
                    self.state.voice_mode = VoiceCaptureUiMode::Idle;
                    self.state.set_notice(err, true);
                    ctx.request_repaint();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.hum_rx = None;
                    self.state.voice_mode = VoiceCaptureUiMode::Idle;
                }
            }
        }

        // Poll async Whisper GGML model download progress.
        if let Some(rx) = self.whisper_download_rx.take() {
            let mut keep = true;
            loop {
                match rx.try_recv() {
                    Ok(WhisperDownloadEvent::Progress(pct)) => {
                        self.state.stt_draft.download_progress = Some(pct);
                        ctx.request_repaint_after(Duration::from_millis(50));
                    }
                    Ok(WhisperDownloadEvent::Finished(Ok(_path))) => {
                        keep = false;
                        self.state.stt_draft.download_progress = None;
                        let model = self
                            .whisper_downloading_model
                            .take()
                            .unwrap_or_else(|| self.state.stt_draft.whisper_model.clone());
                        self.state.stt_draft.whisper_model_installed =
                            whisper_model_path(&self.state.stt_draft.whisper_model).is_file();
                        self.state.set_notice(
                            format!("Modelo Whisper '{model}' descargado e instalado."),
                            false,
                        );
                        ctx.request_repaint();
                        break;
                    }
                    Ok(WhisperDownloadEvent::Finished(Err(err))) => {
                        keep = false;
                        self.state.stt_draft.download_progress = None;
                        self.whisper_downloading_model = None;
                        self.state.set_notice(err.to_string(), true);
                        ctx.request_repaint();
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(80));
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        keep = false;
                        self.state.stt_draft.download_progress = None;
                        self.whisper_downloading_model = None;
                        break;
                    }
                }
            }
            if keep {
                self.whisper_download_rx = Some(rx);
            }
        }
    }

    /// Executes UI actions emitted by `klyntone_ui::AgentPanel`.
    pub fn handle_actions(&mut self, actions: Vec<AgentPanelAction>) -> ControllerOutcome {
        let mut outcome = ControllerOutcome::default();
        for action in actions {
            match action {
                AgentPanelAction::ClosePanel => {
                    self.panel_open = false;
                    outcome.close_panel = true;
                }
                AgentPanelAction::UndoLastTurn => {
                    outcome.request_undo = true;
                }
                AgentPanelAction::SendPrompt(prompt) => {
                    self.send_user_prompt(prompt);
                }
                AgentPanelAction::CancelTurn => {
                    if let Some(rt) = &self.runtime {
                        rt.cancel_turn();
                    }
                    for (_, tx) in self.pending_approvals.drain() {
                        let _ = tx.send(false);
                    }
                    self.state.pending_approvals.clear();
                    self.state
                        .set_notice(tr(TextKey::AppAgentNoticeCancelRequested), false);
                }
                AgentPanelAction::NewChat => {
                    self.persist_current_thread();
                    if let Some(rt) = &self.runtime {
                        rt.clear_session();
                    }
                    self.active_thread_id = None;
                    self.pending_restore_thread = None;
                    for (_, tx) in self.pending_approvals.drain() {
                        let _ = tx.send(false);
                    }
                    self.state.clear_chat();
                    if self.persist_history
                        && let Some(key) = self.active_project_key.clone()
                    {
                        let history = self
                            .history_store
                            .set_active_thread(&key, None)
                            .unwrap_or_else(|_| self.history_store.load(&key));
                        self.refresh_saved_threads_ui(&history);
                    }
                }
                AgentPanelAction::SelectSavedThread(thread_id) => {
                    if self.active_thread_id.as_deref() == Some(thread_id.as_str()) {
                        continue;
                    }
                    self.persist_current_thread();
                    if let Some(key) = self.active_project_key.clone() {
                        let history = self.history_store.load(&key);
                        if let Some(thread) = history.thread_by_id(&thread_id).cloned() {
                            for (_, tx) in self.pending_approvals.drain() {
                                let _ = tx.send(false);
                            }
                            self.load_thread_into_ui_and_runtime(thread);
                            let updated = self
                                .history_store
                                .set_active_thread(&key, Some(&thread_id))
                                .unwrap_or(history);
                            self.refresh_saved_threads_ui(&updated);
                        }
                    }
                }
                AgentPanelAction::DeleteSavedThread(thread_id) => {
                    if let Some(key) = self.active_project_key.clone() {
                        let was_active =
                            self.active_thread_id.as_deref() == Some(thread_id.as_str());
                        if let Ok(history) = self.history_store.delete_thread(&key, &thread_id) {
                            if was_active {
                                if let Some(next_thread) = history.active_thread().cloned() {
                                    self.load_thread_into_ui_and_runtime(next_thread);
                                } else {
                                    self.active_thread_id = None;
                                    self.pending_restore_thread = None;
                                    if let Some(rt) = &self.runtime {
                                        rt.clear_session();
                                    }
                                    self.state.clear_chat();
                                }
                            }
                            self.refresh_saved_threads_ui(&history);
                        }
                    }
                }
                AgentPanelAction::SelectProvider(provider_id) => {
                    self.model_refresh_rx = None;
                    self.state.is_loading_models = false;
                    self.state.auth_required_message = None;
                    self.state.login_status_message = None;
                    self.state.editing_custom_model = false;
                    let mut should_refresh = false;
                    if let Some(rt) = &mut self.runtime {
                        if let Err(err) = rt.set_active_provider(&provider_id) {
                            self.state.set_notice(err.to_string(), true);
                        } else {
                            if self.persist_config {
                                let _ = rt.save_config();
                            }
                            let live = self.state.live_connected;
                            sync_state_from_config(
                                &mut self.state,
                                rt.config(),
                                rt.credentials(),
                                live,
                                Some(rt),
                            );
                            if let Some(provider) = rt.config().provider_by_id(&provider_id) {
                                should_refresh = Self::can_auto_refresh(rt, provider);
                            }
                        }
                    }
                    if should_refresh {
                        self.start_model_refresh(&provider_id, true);
                    }
                }
                AgentPanelAction::SelectModel(model) => {
                    if let Some(rt) = &mut self.runtime {
                        rt.set_active_model(model.clone());
                        if self.persist_config {
                            let _ = rt.save_config();
                        }
                    }
                    self.state.selected_model = model;
                }
                AgentPanelAction::SelectPreset(preset_key) => {
                    let preset = parse_musical_preset(&preset_key);
                    if let Some(rt) = &mut self.runtime {
                        rt.set_musical_preset(preset);
                        if self.persist_config {
                            let _ = rt.save_config();
                        }
                    }
                    self.state.selected_preset = preset_id(preset).to_string();
                }
                AgentPanelAction::SetApprovalMode(confirm_destructive) => {
                    let mode = if confirm_destructive {
                        ApprovalMode::ConfirmDestructive
                    } else {
                        ApprovalMode::Auto
                    };
                    if let Some(rt) = &mut self.runtime {
                        rt.set_approval_mode(mode);
                        if self.persist_config {
                            let _ = rt.save_config();
                        }
                    }
                    self.state.confirm_destructive = confirm_destructive;
                }
                AgentPanelAction::RespondApproval { call_id, approved } => {
                    resolve_approval_request(
                        &mut self.state,
                        &mut self.pending_approvals,
                        &call_id,
                        approved,
                    );
                }
                AgentPanelAction::SaveApiKey {
                    provider_id,
                    api_key,
                } => {
                    if let Some(rt) = &self.runtime {
                        match rt.credentials().set_api_key(&provider_id, &api_key) {
                            Ok(()) => {
                                let live = self.state.live_connected;
                                sync_state_from_config(
                                    &mut self.state,
                                    rt.config(),
                                    rt.credentials(),
                                    live,
                                    Some(rt),
                                );
                                self.state.set_notice(
                                    tr_fmt(
                                        TextKey::AppAgentNoticeKeySaved,
                                        &[("provider", &provider_id)],
                                    ),
                                    false,
                                );
                                if self.state.selected_provider_id == provider_id {
                                    self.state.auth_required_message = None;
                                    self.maybe_auto_refresh_active_provider();
                                }
                            }
                            Err(err) => {
                                self.state.set_notice(err.to_string(), true);
                            }
                        }
                    }
                }
                AgentPanelAction::DeleteApiKey { provider_id } => {
                    if let Some(rt) = &self.runtime {
                        match rt.credentials().delete_api_key(&provider_id) {
                            Ok(()) => {
                                let live = self.state.live_connected;
                                sync_state_from_config(
                                    &mut self.state,
                                    rt.config(),
                                    rt.credentials(),
                                    live,
                                    Some(rt),
                                );
                                self.state.set_notice(
                                    tr_fmt(
                                        TextKey::AppAgentNoticeKeyDeleted,
                                        &[("provider", &provider_id)],
                                    ),
                                    false,
                                );
                            }
                            Err(err) => {
                                self.state.set_notice(err.to_string(), true);
                            }
                        }
                    }
                }
                AgentPanelAction::UpdateProviderConfig {
                    provider_id,
                    base_url,
                    default_model,
                    acp_command,
                    acp_args,
                } => {
                    if let Some(rt) = &mut self.runtime {
                        let is_active = rt.config().active_provider_id == provider_id;
                        if let Some(provider) = rt.config_mut().provider_by_id_mut(&provider_id) {
                            provider.base_url = base_url;
                            if !default_model.is_empty() {
                                provider.default_model = default_model.clone();
                                if !provider.models.contains(&default_model) {
                                    provider.models.insert(0, default_model.clone());
                                }
                            }
                            provider.acp_command = acp_command;
                            provider.acp_args = acp_args;
                        }
                        if is_active && !default_model.is_empty() {
                            rt.set_active_model(default_model);
                        }
                        let save_res = if self.persist_config {
                            rt.save_config().map(|_| ())
                        } else {
                            Ok(())
                        };
                        match save_res {
                            Ok(_) => {
                                let live = self.state.live_connected;
                                sync_state_from_config(
                                    &mut self.state,
                                    rt.config(),
                                    rt.credentials(),
                                    live,
                                    Some(rt),
                                );
                                self.state.sync_settings_draft_for(&provider_id);
                                self.state
                                    .set_notice(tr(TextKey::AppAgentNoticeSettingsSaved), false);
                            }
                            Err(err) => {
                                self.state.set_notice(
                                    tr_fmt(
                                        TextKey::AppAgentErrSaveSettings,
                                        &[("error", &err.to_string())],
                                    ),
                                    true,
                                );
                            }
                        }
                    }
                }
                AgentPanelAction::RefreshModels(provider_id) => {
                    self.start_model_refresh(&provider_id, false);
                }
                AgentPanelAction::LaunchAcpLogin(provider_id) => {
                    let Some(rt) = &self.runtime else {
                        self.state.set_notice(
                            tr(TextKey::AppAgentErrRuntimeInitializing).to_string(),
                            true,
                        );
                        continue;
                    };
                    let Some(provider) = rt.config().provider_by_id(&provider_id) else {
                        continue;
                    };
                    match rt.launch_acp_login(provider) {
                        Ok(msg) => {
                            self.state.login_status_message = Some(tr_fmt(
                                TextKey::AppAgentNoticeLoginLaunched,
                                &[("message", &msg)],
                            ));
                        }
                        Err(err) => {
                            self.state.set_notice(
                                tr_fmt(
                                    TextKey::AppAgentErrLoginLaunch,
                                    &[("error", &err.to_string())],
                                ),
                                true,
                            );
                        }
                    }
                }
                AgentPanelAction::ToggleVoiceStt => {
                    if let Some(handle) = self.voice_capture.take() {
                        let captured = handle.stop();
                        self.finish_voice_capture(captured);
                    } else if self.state.voice_mode == VoiceCaptureUiMode::Idle {
                        match VoiceCaptureHandle::start(
                            self.preferred_input_device.as_deref(),
                            CapturePurpose::SpeechToText,
                            60.0,
                        ) {
                            Ok(handle) => {
                                self.state.voice_device_name = handle.device_name().to_string();
                                self.voice_capture = Some(handle);
                                self.state.voice_mode = VoiceCaptureUiMode::RecordingStt;
                                self.state.voice_level = 0.0;
                                self.state.voice_elapsed_secs = 0.0;
                            }
                            Err(err) => {
                                self.state.set_notice(err, true);
                            }
                        }
                    }
                }
                AgentPanelAction::ToggleHumToMidi => {
                    if let Some(handle) = self.voice_capture.take() {
                        let captured = handle.stop();
                        self.finish_voice_capture(captured);
                    } else if self.state.voice_mode == VoiceCaptureUiMode::Idle {
                        match VoiceCaptureHandle::start(
                            self.preferred_input_device.as_deref(),
                            CapturePurpose::HumToMidi,
                            30.0,
                        ) {
                            Ok(handle) => {
                                self.state.voice_device_name = handle.device_name().to_string();
                                self.voice_capture = Some(handle);
                                self.state.voice_mode = VoiceCaptureUiMode::RecordingHum;
                                self.state.voice_level = 0.0;
                                self.state.voice_elapsed_secs = 0.0;
                            }
                            Err(err) => {
                                self.state.set_notice(err, true);
                            }
                        }
                    }
                }
                AgentPanelAction::SaveSttSettings => {
                    let Some(rt) = &mut self.runtime else {
                        continue;
                    };
                    let draft = &self.state.stt_draft;
                    let stt = &mut rt.config_mut().stt;
                    stt.backend = if draft.use_local_whisper {
                        SttBackendKind::LocalWhisper
                    } else {
                        SttBackendKind::OpenAiCompatible
                    };
                    stt.whisper_model = draft.whisper_model.trim().to_string();
                    let bin = draft.whisper_binary_path.trim();
                    stt.whisper_binary_path = (!bin.is_empty()).then(|| bin.to_string());
                    let base = draft.api_base_url.trim();
                    if !base.is_empty() {
                        stt.api_base_url = base.to_string();
                    }
                    let model = draft.api_model.trim();
                    if !model.is_empty() {
                        stt.api_model = model.to_string();
                    }
                    let key = draft.api_key_input.trim();
                    if !key.is_empty() {
                        stt.api_key_override = Some(key.to_string());
                    }
                    stt.language = draft.language.trim().to_string();
                    self.state.stt_draft.api_key_input.clear();

                    let save_res = if self.persist_config {
                        rt.config().save_default().map(|_| ())
                    } else {
                        Ok(())
                    };
                    match save_res {
                        Ok(()) => {
                            let live = self.state.live_connected;
                            sync_state_from_config(
                                &mut self.state,
                                rt.config(),
                                rt.credentials(),
                                live,
                                Some(rt),
                            );
                            self.state
                                .set_notice("Configuración de Speech-to-Text guardada.", false);
                        }
                        Err(err) => {
                            self.state.set_notice(err.to_string(), true);
                        }
                    }
                }
                AgentPanelAction::SelectInputDevice(device) => {
                    self.preferred_input_device = device.clone();
                    self.state.stt_draft.selected_input_device = device.clone();
                    outcome.update_input_device = Some(device);
                }
                AgentPanelAction::DownloadWhisperModel(model_name) => {
                    let Some(rt) = &self.runtime else {
                        continue;
                    };
                    self.state.stt_draft.download_progress = Some(0.0);
                    self.whisper_downloading_model = Some(model_name.clone());
                    self.whisper_download_rx = Some(rt.download_whisper_model_async(model_name));
                }
                AgentPanelAction::ToggleDockMode => {
                    self.state.is_docked = !self.state.is_docked;
                    outcome.toggle_dock_mode = true;
                }
                AgentPanelAction::TogglePreviewPlayback => {
                    outcome.toggle_preview_playback = true;
                }
            }
        }
        outcome
    }
}

fn init_runtime_with_live_fallback(
    config: AgentConfig,
    credentials: Arc<CredentialStore>,
    live_session: Option<LiveSessionInfo>,
) -> Result<(AgentRuntime, bool), String> {
    let has_saved_config = AgentConfig::default_config_path().exists();

    let (mut runtime, live_connected) = if let Some(info) = live_session {
        match LiveIpcExecutor::connect_session(info.clone()) {
            Ok(live_exec) => {
                let rt = AgentRuntime::new(config, credentials, live_exec)
                    .map_err(|e| e.to_string())?
                    .with_live_session(info);
                (rt, true)
            }
            Err(err) => {
                tracing::warn!(%err, "failed to connect AgentRuntime to LiveBridge; falling back to headless executor");
                let headless =
                    HeadlessExecutor::from_options(None, None).map_err(|e| e.to_string())?;
                let rt = AgentRuntime::new(config, credentials, headless)
                    .map_err(|e| e.to_string())?
                    .with_live_session(info);
                (rt, false)
            }
        }
    } else {
        let headless = HeadlessExecutor::from_options(None, None).map_err(|e| e.to_string())?;
        let rt = AgentRuntime::new(config, credentials, headless).map_err(|e| e.to_string())?;
        (rt, false)
    };

    if has_saved_config && let Err(err) = runtime.load_config() {
        tracing::warn!(%err, "failed to reload saved agent_config.json");
    }

    Ok((runtime, live_connected))
}

/// Maps `AgentConfig` + `CredentialStore` into `AgentPanelState` without exposing secrets.
pub fn sync_state_from_config(
    state: &mut AgentPanelState,
    config: &AgentConfig,
    credentials: &CredentialStore,
    live_connected: bool,
    runtime: Option<&AgentRuntime>,
) {
    let options: Vec<ProviderOption> = config
        .providers
        .iter()
        .map(|p| {
            let binary_path = if p.kind == ProviderKind::Acp {
                runtime
                    .and_then(|rt| rt.probe_acp_binary(p))
                    .map(|path| path.display().to_string())
            } else {
                None
            };
            provider_to_option(p, credentials.has_api_key(&p.id), binary_path)
        })
        .collect();

    state.selected_provider_id = config.active_provider_id.clone();
    state.selected_model = config
        .active_model
        .clone()
        .or_else(|| {
            config
                .provider_by_id(&config.active_provider_id)
                .map(|p| p.default_model.clone())
        })
        .unwrap_or_default();
    state.selected_preset = preset_id(config.musical_preset).to_string();
    state.confirm_destructive = config.approval_mode == ApprovalMode::ConfirmDestructive;
    state.live_connected = live_connected;
    state.stt_draft.use_local_whisper = config.stt.backend == SttBackendKind::LocalWhisper;
    state.stt_draft.whisper_model = config.stt.whisper_model.clone();
    state.stt_draft.whisper_binary_path =
        config.stt.whisper_binary_path.clone().unwrap_or_default();
    state.stt_draft.whisper_binary_detected =
        detect_whisper_binary(config.stt.whisper_binary_path.as_deref()).is_some();
    state.stt_draft.whisper_model_installed =
        whisper_model_path(&config.stt.whisper_model).is_file();
    state.stt_draft.api_base_url = config.stt.api_base_url.clone();
    state.stt_draft.api_model = config.stt.api_model.clone();
    state.stt_draft.language = config.stt.language.clone();
    state.set_providers(options);
}

fn provider_to_option(
    provider: &ProviderConfig,
    has_api_key: bool,
    acp_binary_path: Option<String>,
) -> ProviderOption {
    let kind_label = match provider.kind {
        ProviderKind::OpenAiCompatible => "OpenAI API",
        ProviderKind::Anthropic => "Anthropic",
        ProviderKind::Gemini => "Gemini",
        ProviderKind::Ollama => "Ollama",
        ProviderKind::Acp => "ACP",
    }
    .to_string();

    ProviderOption {
        id: provider.id.clone(),
        name: provider.name.clone(),
        kind_label,
        is_acp: provider.kind == ProviderKind::Acp,
        acp_binary_found: acp_binary_path.is_some(),
        acp_binary_path,
        base_url: provider.base_url.clone(),
        default_model: provider.default_model.clone(),
        models: provider.models.clone(),
        model_names: BTreeMap::new(),
        acp_command: provider.acp_command.clone(),
        acp_args: provider.acp_args.clone(),
        requires_api_key: provider.requires_api_key,
        has_api_key,
    }
}

fn preset_id(preset: MusicalPreset) -> &'static str {
    match preset {
        MusicalPreset::General => "general",
        MusicalPreset::Compose => "compose",
        MusicalPreset::SoundDesignFx => "sound_design_fx",
        MusicalPreset::Mix => "mix",
        MusicalPreset::Master => "master",
    }
}

fn parse_musical_preset(key: &str) -> MusicalPreset {
    match key.trim().to_ascii_lowercase().as_str() {
        "compose" => MusicalPreset::Compose,
        "sound_design_fx" | "sound design / fx" => MusicalPreset::SoundDesignFx,
        "mix" => MusicalPreset::Mix,
        "master" => MusicalPreset::Master,
        _ => MusicalPreset::General,
    }
}

/// Applies a single [`AgentEvent`] to [`AgentPanelState`] and stores pending [`ApprovalSender`]s.
pub fn apply_agent_event(
    state: &mut AgentPanelState,
    pending_approvals: &mut HashMap<String, ApprovalSender>,
    event: AgentEvent,
) {
    match event {
        AgentEvent::TurnStarted { turn_id } => {
            state.on_turn_started(turn_id);
        }
        AgentEvent::TextDelta { text } => {
            state.on_text_delta(&text);
        }
        AgentEvent::ToolCallStarted {
            call_id,
            name,
            arguments,
        } => {
            let summary = summarize_json(&arguments);
            let pretty = pretty_json(&arguments);
            state.on_tool_call_started(call_id, name, summary, pretty);
        }
        AgentEvent::ToolApprovalRequested {
            call_id,
            name,
            arguments,
            respond_tx,
        } => {
            let summary = summarize_json(&arguments);
            let pretty = pretty_json(&arguments);
            pending_approvals.insert(call_id.clone(), respond_tx);
            state.on_tool_approval_requested(call_id, name, summary, pretty);
        }
        AgentEvent::ToolCallFinished {
            call_id,
            name,
            output,
            is_error,
        } => {
            pending_approvals.remove(&call_id);
            let pretty = pretty_json(&output);
            state.on_tool_call_finished(&call_id, &name, pretty, is_error);
        }
        AgentEvent::TurnCompleted { turn_id, mutated } => {
            pending_approvals.clear();
            state.on_turn_completed(&turn_id, mutated);
        }
        AgentEvent::AuthRequired { provider, message } => {
            pending_approvals.clear();
            let formatted = tr_fmt(
                TextKey::AppAgentErrAuthRequired,
                &[("provider", &provider), ("message", &message)],
            );
            state.on_auth_required(formatted);
        }
        AgentEvent::Error { message } => {
            pending_approvals.clear();
            state.on_error(message);
        }
    }
}

/// Resolves a pending tool approval request, sending the user's decision over its oneshot channel.
pub fn resolve_approval_request(
    state: &mut AgentPanelState,
    pending_approvals: &mut HashMap<String, ApprovalSender>,
    call_id: &str,
    approved: bool,
) -> bool {
    state.resolve_approval(call_id);
    if let Some(tx) = pending_approvals.remove(call_id) {
        let _ = tx.send(approved);
        true
    } else {
        false
    }
}

/// Builds visible UI chips and a detailed `context_summary` from the active DAW state.
pub fn build_daw_context(project: &Project, selection: &SelectionContext) -> (Vec<String>, String) {
    build_daw_context_for_lang(project, selection, klyntone_i18n::current_language())
}

fn build_daw_context_for_lang(
    project: &Project,
    selection: &SelectionContext,
    lang: Language,
) -> (Vec<String>, String) {
    let mut chips = Vec::new();
    let bpm = project.tempo.bpm;
    let bpm_str = if (bpm - bpm.round()).abs() > 0.05 {
        format!("{bpm:.1} BPM")
    } else {
        format!("{bpm:.0} BPM")
    };
    chips.push(format!(
        "{bpm_str} · {}/{}",
        project.tempo.time_sig_num, project.tempo.time_sig_den
    ));

    let track_count = project.tracks.len();
    let count_str = track_count.to_string();
    chips.push(if track_count == 1 {
        tr_lang_fmt(
            lang,
            TextKey::AppAgentChipTrackCount,
            &[("count", &count_str)],
        )
    } else {
        tr_lang_fmt(
            lang,
            TextKey::AppAgentChipTracksCount,
            &[("count", &count_str)],
        )
    });

    let selected_track = selection.selected_track_id.and_then(|id| project.track(id));

    if let Some(track) = selected_track {
        chips.push(tr_lang_fmt(
            lang,
            TextKey::AppAgentChipTrack,
            &[("name", &track.name)],
        ));
    }

    let selected_clip_label = selection.selected_clip_id.and_then(|clip_id| {
        for track in &project.tracks {
            if let Some(clip) = track.clips.iter().find(|c| c.id == clip_id) {
                return Some((false, clip.name.clone(), clip.id));
            }
            if let Some(midi) = track.midi_clips.iter().find(|c| c.id == clip_id) {
                return Some((true, midi.name.clone(), midi.id));
            }
        }
        None
    });

    if let Some((is_midi, ref name, _)) = selected_clip_label {
        let key = if is_midi {
            TextKey::AppAgentChipMidi
        } else {
            TextKey::AppAgentChipAudio
        };
        chips.push(tr_lang_fmt(lang, key, &[("name", name)]));
    }

    if !selection.selected_note_ids.is_empty() {
        let notes_str = selection.selected_note_ids.len().to_string();
        chips.push(tr_lang_fmt(
            lang,
            TextKey::AppAgentChipNotes,
            &[("count", &notes_str)],
        ));
    }

    let mut summary_lines = vec![format!(
        "Project: {} ({bpm_str}, {}/{}, {} Hz, master {:+.1} dB, {track_count} tracks)",
        project.name,
        project.tempo.time_sig_num,
        project.tempo.time_sig_den,
        project.sample_rate,
        project.master_gain_db,
    )];

    if let Some(track) = selected_track {
        let kind_name = match track.kind {
            TrackKind::Audio => "audio",
            TrackKind::Instrument => "instrument",
            TrackKind::Video => "video",
            TrackKind::Bus => "bus",
        };
        summary_lines.push(format!(
            "Selected track: '{}' (id={}, kind={kind_name}, gain={:+.1} dB, muted={}, solo={})",
            track.name, track.id.0, track.gain_db, track.muted, track.solo
        ));
    }

    if let Some((is_midi, name, clip_id)) = selected_clip_label {
        let kind = if is_midi { "MIDI" } else { "Audio" };
        summary_lines.push(format!("Selected {kind} clip: '{name}' (id={})", clip_id.0));
    }

    if !selection.selected_note_ids.is_empty() {
        summary_lines.push(format!(
            "Selected MIDI notes in Piano Roll: {}",
            selection.selected_note_ids.len()
        ));
    }

    if let (Some(start), Some(end)) = (selection.range_start_samples, selection.range_end_samples) {
        summary_lines.push(format!("Selected audio sample range: {start}..{end}"));
    }

    if let Some(playhead) = selection.playhead_samples {
        let secs = playhead as f64 / project.sample_rate.max(1) as f64;
        summary_lines.push(format!("Playhead: {secs:.2} s ({playhead} samples)"));
    }

    (chips, summary_lines.join("\n"))
}

fn summarize_json(value: &Value) -> String {
    match value {
        Value::Object(map) if map.is_empty() => String::new(),
        Value::Object(map) => {
            let mut parts = Vec::new();
            for (k, v) in map.iter().take(4) {
                let short_val = match v {
                    Value::String(s) => {
                        if s.chars().count() > 24 {
                            let prefix: String = s.chars().take(23).collect();
                            format!("\"{prefix}…\"")
                        } else {
                            format!("\"{s}\"")
                        }
                    }
                    Value::Array(arr) => format!("[{} items]", arr.len()),
                    Value::Object(obj) => format!("{{{} keys}}", obj.len()),
                    other => other.to_string(),
                };
                parts.push(format!("{k}={short_val}"));
            }
            if map.len() > 4 {
                parts.push(format!("+{} more", map.len() - 4));
            }
            parts.join(", ")
        }
        Value::Null => String::new(),
        other => {
            let s = other.to_string();
            if s.chars().count() > 64 {
                let prefix: String = s.chars().take(63).collect();
                format!("{prefix}…")
            } else {
                s
            }
        }
    }
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

/// Reconstructs UI [`AgentChatEntry`] items from persisted [`ChatMessage`]s.
fn rebuild_entries_from_messages(messages: &[ChatMessage]) -> Vec<AgentChatEntry> {
    let mut entries: Vec<AgentChatEntry> = Vec::new();
    for (idx, msg) in messages.iter().enumerate() {
        match msg {
            ChatMessage::User { content } => {
                // Keep internal Hum-to-MIDI analysis prompts hidden in the background
                // when restoring saved chat history so only the agent's reply & artifacts show.
                if !content.trim_start().starts_with("## Hum-to-MIDI") {
                    entries.push(AgentChatEntry::User {
                        text: content.clone(),
                        context_chips: Vec::new(),
                    });
                }
            }
            ChatMessage::Assistant { content } => {
                if !content.trim().is_empty() {
                    entries.push(AgentChatEntry::Assistant {
                        turn_id: format!("restored-{idx}"),
                        text: content.clone(),
                        mutated: false,
                        streaming: false,
                    });
                }
            }
            ChatMessage::ToolCall {
                call_id,
                name,
                arguments,
            } => {
                entries.push(AgentChatEntry::ToolCall(ToolCallCardState {
                    call_id: call_id.clone(),
                    name: name.clone(),
                    arguments_summary: summarize_json(arguments),
                    arguments_pretty: pretty_json(arguments),
                    status: ToolCallStatus::Success,
                    result_pretty: None,
                    expanded: false,
                }));
            }
            ChatMessage::ToolResult {
                call_id,
                name,
                output,
                is_error,
            } => {
                let status = if *is_error {
                    ToolCallStatus::Error
                } else {
                    ToolCallStatus::Success
                };
                let pretty = pretty_json(output);
                if let Some(AgentChatEntry::ToolCall(card)) = entries.iter_mut().rev().find(
                    |entry| matches!(entry, AgentChatEntry::ToolCall(c) if c.call_id == *call_id),
                ) {
                    card.status = status;
                    card.result_pretty = Some(pretty);
                } else {
                    entries.push(AgentChatEntry::ToolCall(ToolCallCardState {
                        call_id: call_id.clone(),
                        name: name.clone(),
                        arguments_summary: String::new(),
                        arguments_pretty: String::new(),
                        status,
                        result_pretty: Some(pretty),
                        expanded: *is_error,
                    }));
                }
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use klyntone_core::{MidiClip, MidiNoteId};
    use klyntone_ui::{AgentChatEntry, ToolCallStatus};
    use serde_json::json;
    use tokio::sync::oneshot;

    #[test]
    fn maps_agent_events_to_panel_state() {
        let mut state = AgentPanelState::default();
        let mut approvals = HashMap::new();

        state.begin_user_turn("Make a synth bass".to_string());
        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::TurnStarted {
                turn_id: "t1".to_string(),
            },
        );
        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::TextDelta {
                text: "Creating track...".to_string(),
            },
        );
        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::ToolCallStarted {
                call_id: "c1".to_string(),
                name: "track_create".to_string(),
                arguments: json!({"kind": "instrument", "name": "Bass"}),
            },
        );
        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::ToolCallFinished {
                call_id: "c1".to_string(),
                name: "track_create".to_string(),
                output: json!({"ok": true}),
                is_error: false,
            },
        );
        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::TurnCompleted {
                turn_id: "t1".to_string(),
                mutated: true,
            },
        );

        assert!(!state.is_busy);
        assert_eq!(state.entries.len(), 3);
        assert!(matches!(
            &state.entries[1],
            AgentChatEntry::Assistant {
                turn_id,
                text,
                mutated: true,
                streaming: false,
            } if turn_id == "t1" && text == "Creating track..."
        ));
        assert!(matches!(
            &state.entries[2],
            AgentChatEntry::ToolCall(card) if card.status == ToolCallStatus::Success && card.name == "track_create"
        ));
    }

    #[test]
    fn approval_request_and_response_sends_oneshot_decision() {
        let mut state = AgentPanelState::default();
        let mut approvals = HashMap::new();
        let (tx, rx) = oneshot::channel();

        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::ToolApprovalRequested {
                call_id: "c-del".to_string(),
                name: "track_delete".to_string(),
                arguments: json!({"track_id": "123"}),
                respond_tx: tx,
            },
        );

        assert_eq!(state.pending_approvals.len(), 1);
        assert!(approvals.contains_key("c-del"));

        let sent = resolve_approval_request(&mut state, &mut approvals, "c-del", true);
        assert!(sent);
        assert!(state.pending_approvals.is_empty());
        assert!(!approvals.contains_key("c-del"));
        assert_eq!(rx.blocking_recv(), Ok(true));
    }

    #[test]
    fn builds_context_chips_and_summary_from_project_and_selection() {
        let mut project = Project::new("Demo Beat", 48_000);
        project.tempo.bpm = 128.0;
        project.tempo.time_sig_num = 4;
        project.tempo.time_sig_den = 4;
        let track_id = project.add_track(TrackKind::Instrument, "Lead Synth");
        let clip = MidiClip::new("Hook", 0, 48_000 * 4);
        let clip_id = clip.id;
        project.track_mut(track_id).unwrap().midi_clips.push(clip);

        let note_id = MidiNoteId::new();
        let selection = SelectionContext {
            selected_track_id: Some(track_id),
            selected_clip_id: Some(clip_id),
            selected_note_ids: vec![note_id],
            range_start_samples: Some(0),
            range_end_samples: Some(48_000),
            playhead_samples: Some(96_000),
        };

        let (chips, summary) = build_daw_context_for_lang(&project, &selection, Language::En);
        assert!(chips.contains(&"128 BPM · 4/4".to_string()));
        assert!(chips.contains(&"1 track".to_string()));
        assert!(chips.contains(&"Track: Lead Synth".to_string()));
        assert!(chips.contains(&"MIDI: Hook".to_string()));
        assert!(chips.contains(&"1 notes".to_string()));

        assert!(summary.contains("Demo Beat"));
        assert!(summary.contains("Lead Synth"));
        assert!(summary.contains("Hook"));
        assert!(summary.contains("Playhead: 2.00 s"));
    }

    #[test]
    fn handle_actions_dispatches_approval_and_close() {
        let mut ctrl = AgentController::for_test();
        ctrl.panel_open = true;
        let (tx, rx) = oneshot::channel();

        apply_agent_event(
            &mut ctrl.state,
            &mut ctrl.pending_approvals,
            AgentEvent::ToolApprovalRequested {
                call_id: "c-99".to_string(),
                name: "plugin_remove".to_string(),
                arguments: json!({"slot": 0}),
                respond_tx: tx,
            },
        );

        let outcome = ctrl.handle_actions(vec![
            AgentPanelAction::RespondApproval {
                call_id: "c-99".to_string(),
                approved: false,
            },
            AgentPanelAction::UndoLastTurn,
            AgentPanelAction::ClosePanel,
        ]);

        assert!(!ctrl.panel_open);
        assert!(outcome.close_panel);
        assert!(outcome.request_undo);
        assert_eq!(rx.blocking_recv(), Ok(false));
    }

    #[test]
    fn auth_required_event_populates_banner_state_and_clears_busy() {
        let mut state = AgentPanelState::default();
        let mut approvals = HashMap::new();
        let (tx, _rx) = oneshot::channel();
        state.begin_user_turn("Compose intro".to_string());
        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::ToolApprovalRequested {
                call_id: "c-auth".to_string(),
                name: "track_delete".to_string(),
                arguments: json!({}),
                respond_tx: tx,
            },
        );

        apply_agent_event(
            &mut state,
            &mut approvals,
            AgentEvent::AuthRequired {
                provider: "Antigravity (ACP)".to_string(),
                message: "Please sign in with agy login".to_string(),
            },
        );

        assert!(!state.is_busy);
        assert!(approvals.is_empty());
        assert!(state.pending_approvals.is_empty());
        let banner = state
            .auth_required_message
            .as_deref()
            .expect("auth_required_message must be set");
        assert!(banner.contains("Antigravity (ACP)"));
        assert!(banner.contains("Please sign in with agy login"));
    }

    #[test]
    fn launch_acp_login_reports_missing_binary_and_populates_probe_status() {
        let mut ctrl = AgentController::for_test();
        if let Some(rt) = &mut ctrl.runtime {
            rt.config_mut().providers.push(ProviderConfig {
                id: "missing-acp".to_string(),
                name: "Missing ACP".to_string(),
                kind: ProviderKind::Acp,
                base_url: None,
                default_model: "default".to_string(),
                models: vec!["default".to_string()],
                acp_command: Some("definitely-missing-klyntone-acp-bin".to_string()),
                acp_args: vec!["acp".to_string()],
                login_command: Some("definitely-missing-klyntone-acp-bin".to_string()),
                login_args: vec!["login".to_string()],
                requires_api_key: false,
            });
            rt.config_mut().providers.push(ProviderConfig {
                id: "present-acp".to_string(),
                name: "Present ACP".to_string(),
                kind: ProviderKind::Acp,
                base_url: None,
                default_model: "default".to_string(),
                models: vec!["default".to_string()],
                acp_command: Some("python3".to_string()),
                acp_args: Vec::new(),
                login_command: None,
                login_args: Vec::new(),
                requires_api_key: false,
            });
            sync_state_from_config(
                &mut ctrl.state,
                rt.config(),
                rt.credentials(),
                false,
                Some(rt),
            );
        }

        let missing = ctrl
            .state
            .provider_by_id("missing-acp")
            .expect("missing-acp provider");
        assert!(missing.is_acp);
        assert!(!missing.acp_binary_found);
        assert!(missing.acp_binary_path.is_none());

        let present = ctrl
            .state
            .provider_by_id("present-acp")
            .expect("present-acp provider");
        assert!(present.is_acp);
        if cfg!(unix) {
            assert!(present.acp_binary_found);
            assert!(present.acp_binary_path.is_some());
        }

        ctrl.handle_actions(vec![AgentPanelAction::LaunchAcpLogin(
            "missing-acp".to_string(),
        )]);
        assert!(matches!(ctrl.state.status_notice, Some((_, true))));
    }

    #[test]
    fn refresh_models_handles_auth_required_and_discovers_models() {
        let mut ctrl = AgentController::for_test();
        let auth_py = r#"
import json, sys
for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc":"2.0","id":req_id,"result":{"protocolVersion":1}}), flush=True)
    elif method == "session/new":
        print(json.dumps({"jsonrpc":"2.0","id":req_id,"error":{"code":-32000,"message":"Please sign in"}}), flush=True)
"#;
        let models_py = r#"
import json, sys
for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    req_id = msg.get("id")
    if method == "initialize":
        print(json.dumps({"jsonrpc":"2.0","id":req_id,"result":{"protocolVersion":1}}), flush=True)
    elif method == "session/new":
        print(json.dumps({
            "jsonrpc":"2.0",
            "id":req_id,
            "result":{
                "sessionId":"s1",
                "models":{
                    "availableModels":[
                        {"modelId":"gemini-2.5-pro","name":"Gemini 2.5 Pro"}
                    ]
                }
            }
        }), flush=True)
"#;

        if let Some(rt) = &mut ctrl.runtime {
            rt.config_mut().providers.push(ProviderConfig {
                id: "mock-auth-acp".to_string(),
                name: "Mock Auth ACP".to_string(),
                kind: ProviderKind::Acp,
                base_url: None,
                default_model: "default".to_string(),
                models: vec!["default".to_string()],
                acp_command: Some("python3".to_string()),
                acp_args: vec!["-u".to_string(), "-c".to_string(), auth_py.to_string()],
                login_command: None,
                login_args: Vec::new(),
                requires_api_key: false,
            });
            rt.config_mut().providers.push(ProviderConfig {
                id: "mock-models-acp".to_string(),
                name: "Mock Models ACP".to_string(),
                kind: ProviderKind::Acp,
                base_url: None,
                default_model: "default".to_string(),
                models: vec!["default".to_string()],
                acp_command: Some("python3".to_string()),
                acp_args: vec!["-u".to_string(), "-c".to_string(), models_py.to_string()],
                login_command: None,
                login_args: Vec::new(),
                requires_api_key: false,
            });
            rt.set_active_provider("mock-auth-acp").unwrap();
            sync_state_from_config(
                &mut ctrl.state,
                rt.config(),
                rt.credentials(),
                false,
                Some(rt),
            );
        }

        let ctx = egui::Context::default();

        // Opening the panel with a ["default"] provider triggers background model refresh.
        ctrl.set_panel_open(true);
        assert!(ctrl.panel_open);
        assert!(ctrl.state.is_loading_models);

        for _ in 0..100 {
            ctrl.poll(&ctx);
            if !ctrl.state.is_loading_models {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!ctrl.state.is_loading_models);
        assert!(
            ctrl.state
                .auth_required_message
                .as_deref()
                .is_some_and(|m| m.contains("sign in"))
        );

        // Selecting a provider with available models updates the list and picks the first model.
        ctrl.handle_actions(vec![AgentPanelAction::SelectProvider(
            "mock-models-acp".to_string(),
        )]);
        assert!(ctrl.state.auth_required_message.is_none());
        assert!(ctrl.state.is_loading_models);

        for _ in 0..100 {
            ctrl.poll(&ctx);
            if !ctrl.state.is_loading_models {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!ctrl.state.is_loading_models);
        assert_eq!(ctrl.state.selected_model, "gemini-2.5-pro");
        assert_eq!(
            ctrl.state.model_display_label("gemini-2.5-pro"),
            "Gemini 2.5 Pro"
        );
    }

    #[test]
    fn per_project_chat_history_persists_switches_and_deletes() {
        let dir = std::env::temp_dir().join(format!(
            "klyntone_ctrl_history_test_{}",
            uuid::Uuid::new_v4()
        ));
        let mut ctrl = AgentController::for_test();
        ctrl.persist_history = true;
        ctrl.history_store = ChatHistoryStore::with_dir(dir.clone());

        let song_a = Path::new("/tmp/test_song_a.klynt");
        let song_b = Path::new("/tmp/test_song_b.klynt");

        ctrl.sync_project(Some(song_a), "Song A");
        assert!(ctrl.state.entries.is_empty());

        // Populate session messages for Thread 1 on Song A and persist via NewChat.
        if let Some(rt) = &ctrl.runtime {
            rt.restore_session(
                "thread-a1",
                vec![
                    ChatMessage::User {
                        content: "Crea un bajo synthwave".to_string(),
                    },
                    ChatMessage::Assistant {
                        content: "Listo, agregue la pista de bajo.".to_string(),
                    },
                ],
            );
        }
        ctrl.active_thread_id = Some("thread-a1".to_string());
        ctrl.state.entries = vec![AgentChatEntry::User {
            text: "Crea un bajo synthwave".to_string(),
            context_chips: Vec::new(),
        }];
        ctrl.handle_actions(vec![AgentPanelAction::NewChat]);
        assert!(ctrl.state.entries.is_empty());
        assert_eq!(ctrl.state.saved_threads.len(), 1);
        assert_eq!(ctrl.state.saved_threads[0].id, "thread-a1");

        // Switch to Song B -> empty chat.
        ctrl.sync_project(Some(song_b), "Song B");
        assert!(ctrl.state.entries.is_empty());
        assert!(ctrl.state.saved_threads.is_empty());

        // Switch back to Song A -> restores saved thread from disk.
        ctrl.sync_project(Some(song_a), "Song A");
        assert_eq!(ctrl.state.saved_threads.len(), 1);
        assert_eq!(ctrl.state.entries.len(), 2);

        // Delete the thread -> chat clears and saved_threads becomes empty.
        ctrl.handle_actions(vec![AgentPanelAction::DeleteSavedThread(
            "thread-a1".to_string(),
        )]);
        assert!(ctrl.state.entries.is_empty());
        assert!(ctrl.state.saved_threads.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsaved_project_chats_stay_ephemeral_and_never_leak_into_opened_projects() {
        let dir = std::env::temp_dir().join(format!(
            "klyntone_ctrl_unsaved_isolation_{}",
            uuid::Uuid::new_v4()
        ));
        let mut ctrl = AgentController::for_test();
        ctrl.persist_history = true;
        ctrl.history_store = ChatHistoryStore::with_dir(dir.clone());

        // Unsaved project starts clean and does not write a global file on disk.
        ctrl.sync_project(None, "Sin título");
        if let Some(rt) = &ctrl.runtime {
            rt.restore_session(
                "unsaved-thread",
                vec![ChatMessage::User {
                    content: "Borrador sin guardar".to_string(),
                }],
            );
        }
        ctrl.state.entries = vec![AgentChatEntry::User {
            text: "Borrador sin guardar".to_string(),
            context_chips: Vec::new(),
        }];
        ctrl.persist_current_thread();
        assert!(
            !dir.exists(),
            "unsaved project must not create a global chat history file"
        );

        // Opening an existing saved project must NOT inherit the unsaved chat.
        let song_a = Path::new("/tmp/test_song_isolation_a.klynt");
        ctrl.sync_project(Some(song_a), "Song A");
        assert!(ctrl.state.entries.is_empty());
        assert!(ctrl.state.saved_threads.is_empty());

        // Starting a new unsaved project, chatting, and explicitly saving DOES bind it to that project.
        ctrl.reset_for_new_project();
        if let Some(rt) = &ctrl.runtime {
            rt.restore_session(
                "saved-now",
                vec![ChatMessage::User {
                    content: "Idea para Song B".to_string(),
                }],
            );
        }
        ctrl.state.entries = vec![AgentChatEntry::User {
            text: "Idea para Song B".to_string(),
            context_chips: Vec::new(),
        }];
        let song_b = Path::new("/tmp/test_song_isolation_b.klynt");
        ctrl.bind_saved_project(song_b, "Song B");
        assert_eq!(ctrl.state.saved_threads.len(), 1);

        // Switching to Song A stays completely isolated.
        ctrl.sync_project(Some(song_a), "Song A");
        assert!(ctrl.state.entries.is_empty());
        assert!(ctrl.state.saved_threads.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
