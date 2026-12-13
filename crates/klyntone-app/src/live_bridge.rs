//! Live Bridge IPC server and `ToolContext` bridge for `klyntone-app`.
//!
//! Runs a local authenticated IPC listener in a background thread and drains
//! queued commands on the main UI thread inside `KlyntoneApp::ui()`, keeping
//! the audio thread completely lock-free and grouping agent turns into single
//! `ProjectHistory` undo transactions.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};

use klyntone_agent_tools::{SelectionContext, ToolContext, ToolRegistry};
use klyntone_audio::{MAX_GAIN_DB, MIN_GAIN_DB};
use klyntone_core::{EffectSlot, PluginFormat, PluginSlotId, Project, ProjectHistory, TrackId};
use klyntone_mcp::{IpcRequest, IpcResponse, LiveIpcCommand, LiveIpcServer, LiveSessionInfo};
use serde_json::Value;
use uuid::Uuid;

/// Monitoring gain threshold (dB) above which a safety warning is attached.
pub const SAFE_MONITOR_GAIN_DB: f32 = 12.0;

/// Single-step positive gain jump (dB) considered hazardous without a master limiter.
pub const SAFE_MONITOR_JUMP_DB: f32 = 12.0;

/// Gain ceiling (dB) above which a smaller positive jump still warns if no master limiter is active.
pub const SAFE_MONITOR_UNLIMITED_CEILING_DB: f32 = 6.0;

/// Summary of state changes produced while draining Live Bridge commands.
#[derive(Debug, Default)]
pub struct LiveBridgeOutcome {
    pub commands_processed: usize,
    pub mutated: bool,
    pub project_replaced: bool,
    pub master_gain_changed: bool,
    pub structural_fx_changed: bool,
    pub builtin_param_updates: Vec<(Option<usize>, usize, u32, f32)>,
    pub external_param_updates: Vec<(PluginSlotId, u32, f32)>,
    pub plugin_states_changed: Vec<PluginSlotId>,
    pub warnings: Vec<String>,
}

/// Bridges an authenticated [`LiveIpcServer`] to `KlyntoneApp`'s live state.
#[derive(Debug)]
pub struct LiveBridge {
    server: LiveIpcServer,
    registry: ToolRegistry,
    tool_ctx: ToolContext,
}

impl LiveBridge {
    /// Starts the Live Bridge IPC server and registers all default agent tools.
    ///
    /// `notify` is invoked whenever a validated IPC request arrives so `egui`
    /// wakes up immediately (`ctx.request_repaint()`).
    pub fn start(
        socket_path: Option<PathBuf>,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let server = LiveIpcServer::start(socket_path, notify)?;
        let registry = ToolRegistry::with_default_tools();
        let tool_ctx = ToolContext::new(Project::new(String::new(), 48_000));
        Ok(Self {
            server,
            registry,
            tool_ctx,
        })
    }

    /// Returns the discovery metadata (`endpoint`, `token`, `pid`) for this session.
    pub fn session_info(&self) -> &LiveSessionInfo {
        self.server.session_info()
    }

    /// Returns the path of the `live-session.json` file, if any.
    pub fn session_file(&self) -> Option<&Path> {
        self.server.session_file()
    }

    /// Returns the path of the Unix domain socket file, if any.
    pub fn socket_file(&self) -> Option<&Path> {
        self.server.socket_file()
    }

    /// Drains and executes all currently queued IPC commands on the main thread.
    pub fn drain_commands(
        &mut self,
        history: &mut ProjectHistory,
        project_path: &mut Option<PathBuf>,
        selection: SelectionContext,
        plugin_states: &mut HashMap<PluginSlotId, Vec<u8>>,
    ) -> LiveBridgeOutcome {
        let Ok(first) = self.server.try_recv() else {
            return LiveBridgeOutcome::default();
        };

        let mut outcome = LiveBridgeOutcome::default();

        // Move live host state into `self.tool_ctx` for the duration of this batch.
        self.tool_ctx.history = std::mem::replace(
            history,
            ProjectHistory::new(Project::new(String::new(), 48_000)),
        );
        self.tool_ctx.project_path = project_path.clone();
        self.tool_ctx.selection = Some(selection);
        self.tool_ctx.plugin_states = plugin_states.clone();

        let before_revision = self.tool_ctx.history.revision();
        let before_master_gain = self.tool_ctx.project().master_gain_db;
        let before_fx = FxSnapshot::capture(self.tool_ctx.project());
        let before_plugin_states = self.tool_ctx.plugin_states.clone();

        self.handle_command(first, &mut outcome);
        while let Ok(cmd) = self.server.try_recv() {
            self.handle_command(cmd, &mut outcome);
        }

        let after_revision = self.tool_ctx.history.revision();
        let after_master_gain = self.tool_ctx.project().master_gain_db;
        let after_fx = FxSnapshot::capture(self.tool_ctx.project());

        outcome.master_gain_changed = (after_master_gain - before_master_gain).abs() > 1e-6;
        diff_fx_snapshots(&before_fx, &after_fx, self.tool_ctx.project(), &mut outcome);

        for (&slot_id, blob) in &self.tool_ctx.plugin_states {
            if before_plugin_states.get(&slot_id) != Some(blob) {
                outcome.plugin_states_changed.push(slot_id);
            }
        }

        outcome.mutated = outcome.project_replaced
            || after_revision != before_revision
            || !outcome.plugin_states_changed.is_empty();

        // Restore live host state back to `KlyntoneApp`.
        *history = std::mem::replace(
            &mut self.tool_ctx.history,
            ProjectHistory::new(Project::new(String::new(), 48_000)),
        );
        *project_path = self.tool_ctx.project_path.clone();
        *plugin_states = std::mem::take(&mut self.tool_ctx.plugin_states);

        outcome
    }

    fn handle_command(&mut self, cmd: LiveIpcCommand, outcome: &mut LiveBridgeOutcome) {
        outcome.commands_processed += 1;
        let response = match cmd.request {
            IpcRequest::Ping => IpcResponse::Pong,
            IpcRequest::ListTools => IpcResponse::Tools(self.registry.list_tools()),
            IpcRequest::BeginTurn { label } => {
                self.tool_ctx.history.begin_transaction(label);
                IpcResponse::TurnAck
            }
            IpcRequest::EndTurn { commit } => {
                if !self.tool_ctx.history.in_transaction() {
                    IpcResponse::Error("no active turn transaction".to_string())
                } else if commit {
                    self.tool_ctx.history.commit_transaction();
                    IpcResponse::TurnAck
                } else {
                    self.tool_ctx.history.rollback_transaction();
                    IpcResponse::TurnAck
                }
            }
            IpcRequest::CallTool { name, arguments } => {
                self.execute_tool(&name, arguments, outcome)
            }
        };
        let _ = cmd.reply_tx.send(response);
    }

    fn execute_tool(
        &mut self,
        name: &str,
        arguments: Value,
        outcome: &mut LiveBridgeOutcome,
    ) -> IpcResponse {
        let prev_gain = capture_target_gain(name, &arguments, self.tool_ctx.project());

        match self
            .registry
            .execute(name, arguments.clone(), &mut self.tool_ctx)
        {
            Ok(mut output) => {
                if matches!(name, "project_create" | "project_open") {
                    outcome.project_replaced = true;
                }

                let warnings = evaluate_monitoring_safety(
                    name,
                    &arguments,
                    prev_gain,
                    self.tool_ctx.project(),
                );
                if !warnings.is_empty() {
                    if let Some(obj) = output.as_object_mut() {
                        obj.insert(
                            "warnings".to_string(),
                            Value::Array(warnings.iter().cloned().map(Value::String).collect()),
                        );
                    }
                    outcome.warnings.extend(warnings);
                }

                IpcResponse::ToolOutput(output)
            }
            Err(err) => IpcResponse::Error(err.to_string()),
        }
    }
}

/// Returns `true` when the project's master chain has at least one active
/// (non-bypassed) limiter slot.
pub fn has_active_master_limiter(project: &Project) -> bool {
    project.master_effects.iter().any(|slot| {
        !slot.bypassed
            && (slot.builtin.as_deref() == Some("limiter")
                || slot.name.to_ascii_lowercase().contains("limiter"))
    })
}

fn capture_target_gain(name: &str, arguments: &Value, project: &Project) -> Option<f32> {
    match name {
        "mixer_set_channel" => {
            let track_id = arguments.get("track_id")?.as_str()?.trim();
            if track_id.eq_ignore_ascii_case("master") {
                Some(project.master_gain_db)
            } else {
                let uuid = Uuid::parse_str(track_id).ok()?;
                project.track(TrackId(uuid)).map(|track| track.gain_db)
            }
        }
        "master_chain_set" => Some(project.master_gain_db),
        _ => None,
    }
}

fn evaluate_monitoring_safety(
    name: &str,
    arguments: &Value,
    prev_gain: Option<f32>,
    project: &Project,
) -> Vec<String> {
    let requested_gain = match name {
        "mixer_set_channel" => arguments
            .get("gain_db")
            .and_then(Value::as_f64)
            .map(|v| v as f32),
        "master_chain_set" => arguments
            .get("master_gain_db")
            .and_then(Value::as_f64)
            .map(|v| v as f32),
        _ => None,
    };

    let Some(new_gain) = requested_gain else {
        return Vec::new();
    };

    let mut warnings = Vec::new();
    let limiter_active = has_active_master_limiter(project);
    let delta = prev_gain.map(|prev| new_gain - prev).unwrap_or(0.0);

    if new_gain > SAFE_MONITOR_GAIN_DB {
        warnings.push(format!(
            "Monitoring safety warning: gain set to {new_gain:+.1} dB (> +{SAFE_MONITOR_GAIN_DB:.1} dB threshold; core clamp range is {MIN_GAIN_DB:.0}..=+{MAX_GAIN_DB:.0} dB)."
        ));
    }

    if !limiter_active
        && (delta >= SAFE_MONITOR_JUMP_DB
            || (delta >= 6.0 && new_gain > SAFE_MONITOR_UNLIMITED_CEILING_DB))
    {
        warnings.push(format!(
            "Monitoring safety warning: gain increased by {delta:+.1} dB (to {new_gain:+.1} dB) without an active limiter on the master bus; risk of clipping or unsafe monitoring levels."
        ));
    }

    warnings
}

#[derive(Debug, Clone, PartialEq)]
struct SlotSignature {
    id: PluginSlotId,
    format: PluginFormat,
    path: PathBuf,
    builtin: Option<String>,
    bypassed: bool,
    params: BTreeMap<u32, f32>,
}

impl SlotSignature {
    fn from_slot(slot: &EffectSlot) -> Self {
        Self {
            id: slot.id,
            format: slot.format,
            path: slot.path.clone(),
            builtin: slot.builtin.clone(),
            bypassed: slot.bypassed,
            params: slot.params.clone(),
        }
    }

    fn structural_eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.format == other.format
            && self.path == other.path
            && self.builtin == other.builtin
            && self.bypassed == other.bypassed
    }
}

#[derive(Debug, Clone)]
struct FxSnapshot {
    sample_rate: u32,
    tracks: Vec<(TrackId, Option<SlotSignature>, Vec<SlotSignature>)>,
    master: Vec<SlotSignature>,
}

impl FxSnapshot {
    fn capture(project: &Project) -> Self {
        let tracks = project
            .tracks
            .iter()
            .map(|track| {
                (
                    track.id,
                    track.instrument.as_ref().map(SlotSignature::from_slot),
                    track.effects.iter().map(SlotSignature::from_slot).collect(),
                )
            })
            .collect();
        let master = project
            .master_effects
            .iter()
            .map(SlotSignature::from_slot)
            .collect();
        Self {
            sample_rate: project.sample_rate,
            tracks,
            master,
        }
    }
}

fn diff_fx_snapshots(
    before: &FxSnapshot,
    after: &FxSnapshot,
    project: &Project,
    outcome: &mut LiveBridgeOutcome,
) {
    if before.sample_rate != after.sample_rate
        || before.tracks.len() != after.tracks.len()
        || before.master.len() != after.master.len()
    {
        outcome.structural_fx_changed = true;
        return;
    }

    for (b_slot, a_slot) in before.master.iter().zip(&after.master) {
        if !b_slot.structural_eq(a_slot) {
            outcome.structural_fx_changed = true;
            return;
        }
    }

    for ((b_id, b_inst, b_fx), (a_id, a_inst, a_fx)) in before.tracks.iter().zip(&after.tracks) {
        if b_id != a_id || b_fx.len() != a_fx.len() {
            outcome.structural_fx_changed = true;
            return;
        }
        match (b_inst, a_inst) {
            (None, None) => {}
            (Some(b), Some(a)) if b.structural_eq(a) => {
                collect_param_diffs(b, a, None, outcome);
            }
            _ => {
                outcome.structural_fx_changed = true;
                return;
            }
        }
        let processor_track_idx = project
            .tracks
            .iter()
            .filter(|t| t.kind != klyntone_core::TrackKind::Bus)
            .position(|t| t.id == *a_id);

        for (slot_idx, (b_slot, a_slot)) in b_fx.iter().zip(a_fx).enumerate() {
            if !b_slot.structural_eq(a_slot) {
                outcome.structural_fx_changed = true;
                return;
            }
            if !a_slot.bypassed {
                collect_param_diffs(
                    b_slot,
                    a_slot,
                    Some((processor_track_idx, slot_idx)),
                    outcome,
                );
            }
        }
    }

    for (slot_idx, (b_slot, a_slot)) in before.master.iter().zip(&after.master).enumerate() {
        if !a_slot.bypassed {
            collect_param_diffs(b_slot, a_slot, Some((None, slot_idx)), outcome);
        }
    }
}

fn collect_param_diffs(
    before: &SlotSignature,
    after: &SlotSignature,
    builtin_target: Option<(Option<usize>, usize)>,
    outcome: &mut LiveBridgeOutcome,
) {
    if before.params == after.params {
        return;
    }
    for (&param_id, &val) in &after.params {
        if before.params.get(&param_id).copied() != Some(val) {
            if after.builtin.is_some() {
                if let Some((track_idx, slot_idx)) = builtin_target {
                    outcome
                        .builtin_param_updates
                        .push((track_idx, slot_idx, param_id, val));
                }
            } else {
                outcome
                    .external_param_updates
                    .push((after.id, param_id, val));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klyntone_core::{EffectSlot, PluginFormat, TrackKind};
    use klyntone_mcp::{LiveIpcExecutor, ToolExecutor};
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    #[test]
    fn live_bridge_turn_transaction_groups_edits_for_single_undo() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("bridge.sock");
        let wake_count = Arc::new(AtomicUsize::new(0));
        let wake_clone = Arc::clone(&wake_count);

        let mut bridge = LiveBridge::start(Some(sock.clone()), move || {
            wake_clone.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();

        let mut project = Project::new("Live Test", 48_000);
        let track_id = project.add_track(TrackKind::Instrument, "Lead");
        let mut history = ProjectHistory::new(project);
        let mut project_path = None;
        let mut plugin_states = HashMap::new();

        let bridge_thread = thread::spawn(move || {
            let mut exec = LiveIpcExecutor::connect(Some(sock)).unwrap();
            exec.begin_turn("AI compose lead").unwrap();
            let clip = exec
                .call_tool(
                    "midi_clip_create",
                    json!({
                        "track_id": track_id.to_string(),
                        "start_beats": 0.0,
                        "duration_beats": 4.0,
                        "name": "Hook"
                    }),
                )
                .unwrap();
            let clip_id = clip["clip_id"].as_str().unwrap().to_string();
            exec.call_tool(
                "midi_notes_set",
                json!({
                    "track_id": track_id.to_string(),
                    "clip_id": clip_id,
                    "notes": [
                        { "pitch": 60, "start_beats": 0.0, "duration_beats": 1.0, "velocity": 100 },
                        { "pitch": 64, "start_beats": 1.0, "duration_beats": 1.0, "velocity": 100 }
                    ]
                }),
            )
            .unwrap();
            exec.end_turn(true).unwrap();
            exec.call_tool("project_get_summary", json!({})).unwrap()
        });

        // Simulate UI main loop polling until the worker thread completes.
        let mut summary = None;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            let selection = SelectionContext {
                selected_track_id: Some(track_id),
                ..Default::default()
            };
            let outcome = bridge.drain_commands(
                &mut history,
                &mut project_path,
                selection,
                &mut plugin_states,
            );
            if outcome.commands_processed > 0 && bridge_thread.is_finished() {
                summary = Some(bridge_thread.join().unwrap());
                break;
            }
            if bridge_thread.is_finished() {
                // Drain one more time in case the final command arrived right before join.
                bridge.drain_commands(
                    &mut history,
                    &mut project_path,
                    SelectionContext::default(),
                    &mut plugin_states,
                );
                summary = Some(bridge_thread.join().unwrap());
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }

        let summary = summary.expect("bridge thread completed");
        assert_eq!(
            summary["selection"]["selected_track_id"],
            track_id.to_string()
        );
        assert_eq!(
            history.project().track(track_id).unwrap().midi_clips.len(),
            1
        );
        assert_eq!(
            history.project().track(track_id).unwrap().midi_clips[0]
                .notes
                .len(),
            2
        );
        assert_eq!(history.undo_label(), Some("AI compose lead"));
        assert!(wake_count.load(Ordering::Relaxed) >= 4);

        // One Ctrl+Z / undo reverts the entire grouped turn.
        assert!(history.undo());
        assert!(
            history
                .project()
                .track(track_id)
                .unwrap()
                .midi_clips
                .is_empty()
        );
    }

    #[test]
    fn monitoring_safety_warns_on_high_gain_or_jump_without_limiter() {
        let mut project = Project::new("Safety", 48_000);
        let track_id = project.add_track(TrackKind::Audio, "Drums");

        let warnings = evaluate_monitoring_safety(
            "mixer_set_channel",
            &json!({ "track_id": track_id.to_string(), "gain_db": 15.0 }),
            Some(0.0),
            &project,
        );
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("+12.0 dB"));
        assert!(warnings[1].contains("without an active limiter"));

        // Adding an active limiter suppresses the no-limiter jump warning while keeping >+12dB warning.
        project.master_effects.push(EffectSlot {
            id: PluginSlotId::new(),
            name: "Limiter".to_string(),
            format: PluginFormat::Builtin,
            path: PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some("limiter".to_string()),
            params: BTreeMap::new(),
        });
        let warnings_with_limiter = evaluate_monitoring_safety(
            "mixer_set_channel",
            &json!({ "track_id": track_id.to_string(), "gain_db": 15.0 }),
            Some(0.0),
            &project,
        );
        assert_eq!(warnings_with_limiter.len(), 1);
        assert!(warnings_with_limiter[0].contains("+12.0 dB"));
    }
}
