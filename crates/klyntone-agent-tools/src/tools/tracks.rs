//! Track creation, updates, routing, and deletion tools.

use klyntone_core::{TrackId, TrackKind};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{
    deserialize_double_option, ensure_track_exists, parse_args, parse_track_id, validate_gain_db,
    validate_non_empty_name, validate_pan,
};
use crate::registry::ToolRegistry;

pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "track_create",
        "Create a new audio, instrument, video, or bus track.",
        json!({
            "type": "object",
            "properties": {
                "kind": { "type": "string", "enum": ["audio", "instrument", "video", "bus"] },
                "name": { "type": "string" },
                "gain_db": { "type": "number", "minimum": -120.0, "maximum": 24.0 },
                "pan": { "type": "number", "minimum": -1.0, "maximum": 1.0 },
                "color": {
                    "type": "array",
                    "items": { "type": "integer", "minimum": 0, "maximum": 255 },
                    "minItems": 3,
                    "maxItems": 3
                },
                "output": { "type": ["string", "null"], "description": "Optional destination bus TrackId (null for master)." }
            },
            "required": ["kind", "name"],
            "additionalProperties": false
        }),
        true,
        track_create,
    );

    registry.register_fn(
        "track_update",
        "Update properties of an existing track (name, gain, pan, mute, solo, armed, color, bus output routing).",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "name": { "type": "string" },
                "gain_db": { "type": "number", "minimum": -120.0, "maximum": 24.0 },
                "pan": { "type": "number", "minimum": -1.0, "maximum": 1.0 },
                "muted": { "type": "boolean" },
                "solo": { "type": "boolean" },
                "armed": { "type": "boolean" },
                "color": {
                    "type": "array",
                    "items": { "type": "integer", "minimum": 0, "maximum": 255 },
                    "minItems": 3,
                    "maxItems": 3
                },
                "output": { "type": ["string", "null"], "description": "Bus TrackId, or null to route directly to master." }
            },
            "required": ["track_id"],
            "additionalProperties": false
        }),
        true,
        track_update,
    );

    registry.register_fn(
        "track_delete",
        "Delete a track or bus by ID. Any tracks routed into a deleted bus are rerouted to master.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" }
            },
            "required": ["track_id"],
            "additionalProperties": false
        }),
        true,
        track_delete,
    );
}

fn track_json(project: &klyntone_core::Project, id: TrackId) -> Value {
    let index = project.track_index(id);
    let track = project.track(id).expect("track exists");
    json!({
        "track_id": track.id.to_string(),
        "index": index,
        "name": track.name,
        "kind": track.kind,
        "gain_db": track.gain_db,
        "pan": track.pan,
        "muted": track.muted,
        "solo": track.solo,
        "armed": track.armed,
        "color": track.color,
        "output": track.output.map(|out| out.to_string()),
    })
}

fn track_create(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        kind: TrackKind,
        name: String,
        gain_db: Option<f32>,
        pan: Option<f32>,
        color: Option<[u8; 3]>,
        output: Option<String>,
    }

    let args: Args = parse_args(args)?;
    let name = validate_non_empty_name(&args.name, "name")?.to_string();
    let gain_db = args.gain_db.map(validate_gain_db).transpose()?;
    let pan = args.pan.map(validate_pan).transpose()?;
    let output_id = args.output.as_deref().map(parse_track_id).transpose()?;

    if let Some(bus_id) = output_id {
        if args.kind == TrackKind::Video {
            return Err(ToolError::Validation(
                "video tracks cannot have an audio output route".to_string(),
            ));
        }
        let target = ensure_track_exists(ctx.project(), bus_id)?;
        if target.kind != TrackKind::Bus {
            return Err(ToolError::Validation(format!(
                "output track {bus_id} must be a bus, got {:?}",
                target.kind
            )));
        }
    }

    let mut created_id = None;
    ctx.history.edit("Create track", |project| {
        let id = project.add_track(args.kind, name);
        if let Some(track) = project.track_mut(id) {
            if let Some(g) = gain_db {
                track.gain_db = g;
            }
            if let Some(p) = pan {
                track.pan = p;
            }
            if let Some(c) = args.color {
                track.color = c;
            }
        }
        if let Some(bus_id) = output_id {
            project.set_track_output(id, Some(bus_id))?;
        }
        created_id = Some(id);
        Ok(())
    })?;

    Ok(track_json(
        ctx.project(),
        created_id.expect("created track id"),
    ))
}

fn track_update(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        name: Option<String>,
        gain_db: Option<f32>,
        pan: Option<f32>,
        muted: Option<bool>,
        solo: Option<bool>,
        armed: Option<bool>,
        color: Option<[u8; 3]>,
        #[serde(default, deserialize_with = "deserialize_double_option")]
        output: Option<Option<String>>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    ensure_track_exists(ctx.project(), track_id)?;

    let name = args
        .name
        .as_deref()
        .map(|n| validate_non_empty_name(n, "name").map(str::to_string))
        .transpose()?;
    let gain_db = args.gain_db.map(validate_gain_db).transpose()?;
    let pan = args.pan.map(validate_pan).transpose()?;
    let output_route = match args.output {
        None => None,
        Some(None) => Some(None),
        Some(Some(raw)) => Some(Some(parse_track_id(&raw)?)),
    };

    if let Some(route) = output_route {
        // Validate routing constraints (bus check, cycle check) before mutating.
        let mut probe_project = ctx.project().clone();
        probe_project.set_track_output(track_id, route)?;
    }

    ctx.history.edit("Update track", |project| {
        if let Some(route) = output_route {
            project.set_track_output(track_id, route)?;
        }
        let track = project
            .track_mut(track_id)
            .ok_or(klyntone_core::ProjectError::TrackNotFound(track_id))?;
        if let Some(n) = name {
            track.name = n;
        }
        if let Some(g) = gain_db {
            track.gain_db = g;
        }
        if let Some(p) = pan {
            track.pan = p;
        }
        if let Some(m) = args.muted {
            track.muted = m;
        }
        if let Some(s) = args.solo {
            track.solo = s;
        }
        if let Some(a) = args.armed {
            track.armed = a;
        }
        if let Some(c) = args.color {
            track.color = c;
        }
        Ok(())
    })?;

    Ok(track_json(ctx.project(), track_id))
}

fn track_delete(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let existing = ensure_track_exists(ctx.project(), track_id)?;
    let name = existing.name.clone();
    let kind = existing.kind;

    ctx.history.edit("Delete track", |project| {
        if project.remove_track(track_id).is_none() {
            return Err(klyntone_core::ProjectError::TrackNotFound(track_id));
        }
        for track in &mut project.tracks {
            if track.output == Some(track_id) {
                track.output = None;
            }
        }
        Ok(())
    })?;

    Ok(json!({
        "deleted_track_id": track_id.to_string(),
        "name": name,
        "kind": kind,
    }))
}
