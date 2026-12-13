//! Project lifecycle, transport, snapshots, and undo tools.

use std::path::PathBuf;

use klyntone_core::{Project, TrackKind};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::context::{LoopRange, ToolContext};
use crate::error::{ToolError, ToolResult};
use crate::helpers::{parse_args, validate_non_empty_name};
use crate::registry::ToolRegistry;

pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "project_get_summary",
        "Get a summary of the current project: tempo, time signature, sample rate, tracks, buses, master FX, history state, and active UI selection.",
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
        false,
        project_get_summary,
    );

    registry.register_fn(
        "project_create",
        "Create a new empty project, replacing the current session project.",
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Project name (default: 'Untitled')." },
                "sample_rate": { "type": "integer", "minimum": 8000, "maximum": 384000, "description": "Sample rate in Hz (default: 48000)." },
                "bpm": { "type": "number", "minimum": 20.0, "maximum": 999.0, "description": "Initial tempo in BPM (default: 120.0)." },
                "time_sig_num": { "type": "integer", "minimum": 1, "maximum": 32, "description": "Time signature numerator (default: 4)." },
                "time_sig_den": { "type": "integer", "enum": [1, 2, 4, 8, 16, 32], "description": "Time signature denominator (default: 4)." },
                "path": { "type": "string", "description": "Optional project file path to associate with this session." }
            },
            "additionalProperties": false
        }),
        true,
        project_create,
    );

    registry.register_fn(
        "project_open",
        "Open an existing .klyntone project file from disk.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path to the .klyntone project file." }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
        true,
        project_open,
    );

    registry.register_fn(
        "project_save",
        "Save the current project to disk (.klyntone JSON format).",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Target file path. Uses the current session project_path if omitted." }
            },
            "additionalProperties": false
        }),
        true,
        project_save,
    );

    registry.register_fn(
        "project_set_transport",
        "Update project tempo (BPM), time signature, and/or session loop range.",
        json!({
            "type": "object",
            "properties": {
                "bpm": { "type": "number", "minimum": 20.0, "maximum": 999.0 },
                "time_sig_num": { "type": "integer", "minimum": 1, "maximum": 32 },
                "time_sig_den": { "type": "integer", "enum": [1, 2, 4, 8, 16, 32] },
                "loop_enabled": { "type": "boolean" },
                "loop_start_beats": { "type": "number", "minimum": 0.0 },
                "loop_end_beats": { "type": "number", "exclusiveMinimum": 0.0 }
            },
            "additionalProperties": false
        }),
        true,
        project_set_transport,
    );

    registry.register_fn(
        "project_snapshot_create",
        "Save an in-memory restore snapshot of the current project before major edits.",
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Snapshot name. Auto-generated if omitted." },
                "overwrite": { "type": "boolean", "description": "Allow overwriting an existing snapshot with the same name (default: false)." }
            },
            "additionalProperties": false
        }),
        false,
        project_snapshot_create,
    );

    registry.register_fn(
        "project_snapshot_restore",
        "Restore the project to a previously saved in-memory snapshot (participates in undo history).",
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Name of the snapshot to restore." }
            },
            "required": ["name"],
            "additionalProperties": false
        }),
        true,
        project_snapshot_restore,
    );

    registry.register_fn(
        "agent_undo_last_turn",
        "Undo the last committed edit or grouped agent turn in ProjectHistory.",
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
        true,
        agent_undo_last_turn,
    );
}

pub(crate) fn build_project_summary(ctx: &ToolContext) -> Value {
    let project = ctx.project();
    let duration_samples = project.duration_samples();
    let duration_seconds = project.duration_seconds();
    let duration_beats = project
        .tempo
        .beat_at(duration_samples, project.sample_rate.max(1));
    let beats_per_bar = f64::from(project.tempo.time_sig_num.max(1));
    let duration_bars = duration_beats / beats_per_bar;

    let tracks: Vec<Value> = project
        .tracks
        .iter()
        .map(|track| {
            json!({
                "id": track.id.to_string(),
                "name": track.name,
                "kind": track.kind,
                "gain_db": track.gain_db,
                "pan": track.pan,
                "muted": track.muted,
                "solo": track.solo,
                "armed": track.armed,
                "output": track.output.map(|id| id.to_string()),
                "clip_count": track.clips.len(),
                "midi_clip_count": track.midi_clips.len(),
                "effect_count": track.effects.len(),
                "effects": track.effects.iter().map(|s| json!({
                    "slot_id": s.id.to_string(),
                    "name": s.name,
                    "format": s.format,
                    "bypassed": s.bypassed,
                })).collect::<Vec<_>>(),
                "has_instrument": track.instrument.is_some(),
                "instrument_slot_id": track.instrument.as_ref().map(|inst| inst.id.to_string()),
                "instrument_name": track.instrument.as_ref().map(|inst| inst.name.as_str()),
            })
        })
        .collect();

    let buses: Vec<Value> = project
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Bus)
        .map(|bus| {
            json!({
                "id": bus.id.to_string(),
                "name": bus.name,
                "gain_db": bus.gain_db,
                "pan": bus.pan,
                "muted": bus.muted,
                "solo": bus.solo,
                "output": bus.output.map(|id| id.to_string()),
                "effect_count": bus.effects.len(),
            })
        })
        .collect();

    let master_effects: Vec<Value> = project
        .master_effects
        .iter()
        .map(crate::tools::dsp::slot_summary_json)
        .collect();

    let mut snapshot_names: Vec<&String> = ctx.snapshots.keys().collect();
    snapshot_names.sort();

    json!({
        "name": project.name,
        "schema_version": project.schema_version,
        "sample_rate": project.sample_rate,
        "project_path": ctx.project_path.as_ref().map(|p| p.display().to_string()),
        "tempo": {
            "bpm": project.tempo.bpm,
            "time_sig_num": project.tempo.time_sig_num,
            "time_sig_den": project.tempo.time_sig_den,
        },
        "loop": ctx.loop_range,
        "duration_samples": duration_samples,
        "duration_seconds": duration_seconds,
        "duration_beats": duration_beats,
        "duration_bars": duration_bars,
        "master_gain_db": project.master_gain_db,
        "master_effects": master_effects,
        "tracks": tracks,
        "buses": buses,
        "assets_count": project.assets.len(),
        "snapshots": snapshot_names,
        "selection": ctx.selection,
        "history": {
            "revision": ctx.history.revision(),
            "dirty": ctx.history.is_dirty(),
            "can_undo": ctx.history.can_undo(),
            "can_redo": ctx.history.can_redo(),
            "undo_label": ctx.history.undo_label(),
            "redo_label": ctx.history.redo_label(),
            "undo_depth": ctx.history.undo_depth(),
            "in_transaction": ctx.history.in_transaction(),
        }
    })
}

fn validate_bpm(bpm: f64) -> ToolResult<f64> {
    if !bpm.is_finite() || !(20.0..=999.0).contains(&bpm) {
        return Err(ToolError::Validation(format!(
            "bpm must be finite and in 20.0..=999.0, got {bpm}"
        )));
    }
    Ok(bpm)
}

fn validate_time_sig_num(num: u8) -> ToolResult<u8> {
    if !(1..=32).contains(&num) {
        return Err(ToolError::Validation(format!(
            "time_sig_num must be in 1..=32, got {num}"
        )));
    }
    Ok(num)
}

fn validate_time_sig_den(den: u8) -> ToolResult<u8> {
    if !matches!(den, 1 | 2 | 4 | 8 | 16 | 32) {
        return Err(ToolError::Validation(format!(
            "time_sig_den must be one of 1, 2, 4, 8, 16, 32, got {den}"
        )));
    }
    Ok(den)
}

fn project_get_summary(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {}
    let _: Args = parse_args(args)?;
    Ok(build_project_summary(ctx))
}

fn project_create(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        name: Option<String>,
        sample_rate: Option<u32>,
        bpm: Option<f64>,
        time_sig_num: Option<u8>,
        time_sig_den: Option<u8>,
        path: Option<String>,
    }

    let args: Args = parse_args(args)?;
    let name = match args.name {
        Some(ref n) => validate_non_empty_name(n, "name")?.to_string(),
        None => "Untitled".to_string(),
    };
    let sample_rate = args.sample_rate.unwrap_or(48_000);
    if !(8_000..=384_000).contains(&sample_rate) {
        return Err(ToolError::Validation(format!(
            "sample_rate must be in 8000..=384000, got {sample_rate}"
        )));
    }
    let bpm = validate_bpm(args.bpm.unwrap_or(120.0))?;
    let time_sig_num = validate_time_sig_num(args.time_sig_num.unwrap_or(4))?;
    let time_sig_den = validate_time_sig_den(args.time_sig_den.unwrap_or(4))?;

    let mut project = Project::new(name, sample_rate);
    project.tempo.bpm = bpm;
    project.tempo.time_sig_num = time_sig_num;
    project.tempo.time_sig_den = time_sig_den;

    let path = args.path.map(PathBuf::from);
    ctx.replace_project(project, path);

    Ok(build_project_summary(ctx))
}

fn project_open(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        path: String,
    }
    let args: Args = parse_args(args)?;
    let path = PathBuf::from(validate_non_empty_name(&args.path, "path")?);
    let project = Project::load(&path)?;
    ctx.replace_project(project, Some(path));
    Ok(build_project_summary(ctx))
}

fn project_save(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        path: Option<String>,
    }
    let args: Args = parse_args(args)?;
    let target_path = match args.path {
        Some(p) => PathBuf::from(validate_non_empty_name(&p, "path")?),
        None => ctx.project_path.clone().ok_or_else(|| {
            ToolError::InvalidArguments(
                "path is required because no project_path is currently set".to_string(),
            )
        })?,
    };

    ctx.project().save(&target_path)?;
    if !ctx.plugin_states.is_empty() {
        let slots = ctx
            .project()
            .tracks
            .iter()
            .flat_map(|t| t.instrument.iter().chain(t.effects.iter()))
            .chain(ctx.project().master_effects.iter());
        for slot in slots {
            if let Some(data) = ctx.plugin_states.get(&slot.id)
                && let Some(sidecar) =
                    klyntone_audio::plugin_state_sidecar(slot, Some(&target_path))
            {
                klyntone_audio::plugin_state::save_state_file(&sidecar, data)
                    .map_err(ToolError::Plugin)?;
            }
        }
    }
    ctx.project_path = Some(target_path.clone());
    ctx.history.mark_saved();

    Ok(json!({
        "saved": true,
        "path": target_path.display().to_string(),
        "revision": ctx.history.revision(),
        "dirty": ctx.history.is_dirty(),
    }))
}

fn project_set_transport(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        bpm: Option<f64>,
        time_sig_num: Option<u8>,
        time_sig_den: Option<u8>,
        loop_enabled: Option<bool>,
        loop_start_beats: Option<f64>,
        loop_end_beats: Option<f64>,
    }
    let args: Args = parse_args(args)?;
    if args.bpm.is_none()
        && args.time_sig_num.is_none()
        && args.time_sig_den.is_none()
        && args.loop_enabled.is_none()
        && args.loop_start_beats.is_none()
        && args.loop_end_beats.is_none()
    {
        return Err(ToolError::InvalidArguments(
            "at least one transport parameter must be provided".to_string(),
        ));
    }

    let bpm = args.bpm.map(validate_bpm).transpose()?;
    let time_sig_num = args.time_sig_num.map(validate_time_sig_num).transpose()?;
    let time_sig_den = args.time_sig_den.map(validate_time_sig_den).transpose()?;

    let next_loop = if args.loop_enabled.is_some()
        || args.loop_start_beats.is_some()
        || args.loop_end_beats.is_some()
    {
        let current = ctx.loop_range.unwrap_or(LoopRange {
            enabled: false,
            start_beats: 0.0,
            end_beats: f64::from(time_sig_num.unwrap_or(ctx.project().tempo.time_sig_num)),
        });
        let enabled = args.loop_enabled.unwrap_or(current.enabled);
        let start_beats = args.loop_start_beats.unwrap_or(current.start_beats);
        let end_beats = args.loop_end_beats.unwrap_or(current.end_beats);
        if !start_beats.is_finite() || start_beats < 0.0 {
            return Err(ToolError::Validation(format!(
                "loop_start_beats must be finite and >= 0, got {start_beats}"
            )));
        }
        if !end_beats.is_finite() || end_beats <= start_beats {
            return Err(ToolError::Validation(format!(
                "loop_end_beats ({end_beats}) must be finite and > loop_start_beats ({start_beats})"
            )));
        }
        Some(LoopRange {
            enabled,
            start_beats,
            end_beats,
        })
    } else {
        None
    };

    if bpm.is_some() || time_sig_num.is_some() || time_sig_den.is_some() {
        ctx.history.edit("Set transport", |project| {
            if let Some(val) = bpm {
                project.tempo.bpm = val;
            }
            if let Some(val) = time_sig_num {
                project.tempo.time_sig_num = val;
            }
            if let Some(val) = time_sig_den {
                project.tempo.time_sig_den = val;
            }
            Ok(())
        })?;
    }

    if let Some(loop_cfg) = next_loop {
        ctx.loop_range = Some(loop_cfg);
    }

    let tempo = &ctx.project().tempo;
    Ok(json!({
        "tempo": {
            "bpm": tempo.bpm,
            "time_sig_num": tempo.time_sig_num,
            "time_sig_den": tempo.time_sig_den,
        },
        "loop": ctx.loop_range,
    }))
}

fn project_snapshot_create(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        name: Option<String>,
        #[serde(default)]
        overwrite: bool,
    }
    let args: Args = parse_args(args)?;
    let name = match args.name {
        Some(raw) => validate_non_empty_name(&raw, "name")?.to_string(),
        None => ctx.next_snapshot_name(),
    };

    if !args.overwrite && ctx.snapshots.contains_key(&name) {
        return Err(ToolError::Validation(format!(
            "snapshot '{name}' already exists; pass overwrite: true to replace it"
        )));
    }

    let snapshot = ctx.project().clone();
    ctx.snapshots.insert(name.clone(), snapshot);

    Ok(json!({
        "name": name,
        "revision": ctx.history.revision(),
        "snapshot_count": ctx.snapshots.len(),
    }))
}

fn project_snapshot_restore(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        name: String,
    }
    let args: Args = parse_args(args)?;
    let name = validate_non_empty_name(&args.name, "name")?.to_string();
    let snapshot = ctx
        .snapshots
        .get(&name)
        .cloned()
        .ok_or_else(|| ToolError::NotFound(format!("snapshot '{name}'")))?;

    ctx.history
        .edit(format!("Restore snapshot '{name}'"), |project| {
            *project = snapshot;
            Ok(())
        })?;

    Ok(json!({
        "restored": name,
        "revision": ctx.history.revision(),
    }))
}

fn agent_undo_last_turn(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {}
    let _: Args = parse_args(args)?;

    if ctx.history.in_transaction() {
        return Err(ToolError::Validation(
            "cannot undo while an edit transaction is active".to_string(),
        ));
    }

    let label = ctx.history.undo_label().map(str::to_string);
    let undone = ctx.history.undo();

    Ok(json!({
        "undone": undone,
        "label": if undone { label } else { None },
        "revision": ctx.history.revision(),
        "can_undo": ctx.history.can_undo(),
        "undo_depth": ctx.history.undo_depth(),
    }))
}
