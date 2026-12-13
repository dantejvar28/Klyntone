//! Mixer channel control tool.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{
    ChannelTarget, deserialize_double_option, ensure_track_exists, parse_args,
    parse_channel_target, parse_track_id, validate_gain_db, validate_pan,
};
use crate::registry::ToolRegistry;

pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "mixer_set_channel",
        "Set mixer channel parameters (gain_db, pan, muted, solo, output bus routing) for a track or 'master'.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "Track UUID, or 'master' for the master channel." },
                "gain_db": { "type": "number", "minimum": -120.0, "maximum": 24.0 },
                "pan": { "type": "number", "minimum": -1.0, "maximum": 1.0 },
                "muted": { "type": "boolean" },
                "solo": { "type": "boolean" },
                "output": { "type": ["string", "null"], "description": "Bus TrackId, or null to route to master." }
            },
            "required": ["track_id"],
            "additionalProperties": false
        }),
        true,
        mixer_set_channel,
    );
}

fn mixer_set_channel(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        gain_db: Option<f32>,
        pan: Option<f32>,
        muted: Option<bool>,
        solo: Option<bool>,
        #[serde(default, deserialize_with = "deserialize_double_option")]
        output: Option<Option<String>>,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let gain_db = args.gain_db.map(validate_gain_db).transpose()?;
    let pan = args.pan.map(validate_pan).transpose()?;

    match target {
        ChannelTarget::Master => {
            if pan.is_some() || args.muted.is_some() || args.solo.is_some() || args.output.is_some()
            {
                return Err(ToolError::Validation(
                    "master channel only supports gain_db (pan, muted, solo, and output are per-track)"
                        .to_string(),
                ));
            }
            if let Some(g) = gain_db {
                ctx.history.edit("Set master gain", |project| {
                    project.master_gain_db = g;
                    Ok(())
                })?;
            }
            Ok(json!({
                "target": "master",
                "gain_db": ctx.project().master_gain_db,
            }))
        }
        ChannelTarget::Track(track_id) => {
            ensure_track_exists(ctx.project(), track_id)?;
            let output_route = match args.output {
                None => None,
                Some(None) => Some(None),
                Some(Some(raw)) => Some(Some(parse_track_id(&raw)?)),
            };
            if let Some(route) = output_route {
                let mut probe = ctx.project().clone();
                probe.set_track_output(track_id, route)?;
            }

            ctx.history.edit("Update mixer channel", |project| {
                if let Some(route) = output_route {
                    project.set_track_output(track_id, route)?;
                }
                let track = project
                    .track_mut(track_id)
                    .ok_or(klyntone_core::ProjectError::TrackNotFound(track_id))?;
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
                Ok(())
            })?;

            let track = ctx.project().track(track_id).expect("track exists");
            Ok(json!({
                "target": track.id.to_string(),
                "name": track.name,
                "gain_db": track.gain_db,
                "pan": track.pan,
                "muted": track.muted,
                "solo": track.solo,
                "output": track.output.map(|id| id.to_string()),
            }))
        }
    }
}
