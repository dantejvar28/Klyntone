//! Audio clip import and editing tools.

use std::path::PathBuf;

use klyntone_core::{Asset, AssetId, AssetKind, Clip, TrackKind};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{
    beats_to_samples, ensure_track_exists, parse_args, parse_clip_id, parse_track_id,
    resolve_optional_duration_samples, resolve_optional_start_samples, samples_to_beats,
    validate_gain_db, validate_non_empty_name,
};
use crate::registry::ToolRegistry;

pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "audio_clip_import",
        "Import an audio file (WAV/FLAC/OGG/MP3) as an asset and place a clip on an audio track (creating a new track if track_id is omitted).",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path to the audio file on disk." },
                "track_id": { "type": "string", "description": "Optional target audio TrackId. A new audio track is created if omitted." },
                "name": { "type": "string", "description": "Optional clip/asset display name." },
                "start_beats": { "type": "number", "minimum": 0.0 },
                "start_bars": { "type": "number", "minimum": 0.0 },
                "start_samples": { "type": "integer", "minimum": 0 },
                "gain_db": { "type": "number", "minimum": -120.0, "maximum": 24.0 }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
        true,
        audio_clip_import,
    );

    registry.register_fn(
        "audio_clip_edit",
        "Edit an audio clip: move, trim/offset, adjust gain, set fades, rename, or split at a sample position.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string" },
                "clip_id": { "type": "string" },
                "name": { "type": "string" },
                "start_samples": { "type": "integer", "minimum": 0 },
                "start_beats": { "type": "number", "minimum": 0.0 },
                "start_bars": { "type": "number", "minimum": 0.0 },
                "offset_samples": { "type": "integer", "minimum": 0 },
                "duration_samples": { "type": "integer", "minimum": 1 },
                "duration_beats": { "type": "number", "exclusiveMinimum": 0.0 },
                "duration_bars": { "type": "number", "exclusiveMinimum": 0.0 },
                "fade_in_samples": { "type": "integer", "minimum": 0 },
                "fade_in_seconds": { "type": "number", "minimum": 0.0 },
                "fade_out_samples": { "type": "integer", "minimum": 0 },
                "fade_out_seconds": { "type": "number", "minimum": 0.0 },
                "gain_db": { "type": "number", "minimum": -120.0, "maximum": 24.0 },
                "split_at_samples": { "type": "integer", "minimum": 0, "description": "Optional timeline sample position strictly inside the clip to split it into two clips." }
            },
            "required": ["track_id", "clip_id"],
            "additionalProperties": false
        }),
        true,
        audio_clip_edit,
    );
}

fn audio_clip_import(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        path: String,
        track_id: Option<String>,
        name: Option<String>,
        start_beats: Option<f64>,
        start_bars: Option<f64>,
        start_samples: Option<i64>,
        gain_db: Option<f32>,
    }

    let args: Args = parse_args(args)?;
    let path_str = validate_non_empty_name(&args.path, "path")?;
    let path = PathBuf::from(path_str);
    if !path.is_file() {
        return Err(ToolError::NotFound(format!(
            "audio file '{}' does not exist",
            path.display()
        )));
    }

    let gain_db = args
        .gain_db
        .map(validate_gain_db)
        .transpose()?
        .unwrap_or(0.0);
    let target_track_id = args.track_id.as_deref().map(parse_track_id).transpose()?;
    if let Some(tid) = target_track_id {
        let track = ensure_track_exists(ctx.project(), tid)?;
        if track.kind != TrackKind::Audio {
            return Err(ToolError::Validation(format!(
                "track {} ({}) has kind {:?}; audio clips require an audio track",
                track.name, tid, track.kind
            )));
        }
    }

    let start_samples = resolve_optional_start_samples(
        args.start_samples,
        args.start_beats,
        args.start_bars,
        ctx.project(),
    )?
    .unwrap_or(0);

    let sample_rate = ctx.project().sample_rate.max(1);
    let probe = klyntone_media::probe(&path)?;
    let Some(audio_info) = probe.audio.as_ref() else {
        return Err(ToolError::Validation(format!(
            "file '{}' contains no audio stream",
            path.display()
        )));
    };

    let (channels, duration_samples) =
        if probe.duration_seconds.is_finite() && probe.duration_seconds > 0.0 {
            let frames = (probe.duration_seconds * f64::from(sample_rate)).round() as i64;
            (audio_info.channels.max(1), frames.max(1))
        } else {
            let decoded = klyntone_media::decode_audio(&path, sample_rate)?;
            let ch = decoded.channels.max(1);
            let frames = (decoded.samples.len() / usize::from(ch)) as i64;
            if frames <= 0 {
                return Err(ToolError::Validation(format!(
                    "file '{}' decoded to 0 audio frames",
                    path.display()
                )));
            }
            (ch, frames)
        };

    let display_name = match args.name {
        Some(ref n) => validate_non_empty_name(n, "name")?.to_string(),
        None => path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Audio")
            .to_string(),
    };

    let asset_id = AssetId::new();
    let asset = Asset {
        id: asset_id,
        path: path.clone(),
        kind: AssetKind::Audio,
        name: display_name.clone(),
        sample_rate,
        channels,
        duration_samples,
        video: None,
    };

    let mut clip = Clip::new(
        asset_id,
        display_name.clone(),
        start_samples,
        duration_samples,
    );
    clip.gain_db = gain_db;
    let clip_id = clip.id;

    let mut resolved_track_id = target_track_id;
    ctx.history.edit("Import audio clip", |project| {
        project.add_asset(asset);
        let tid = match resolved_track_id {
            Some(id) => id,
            None => project.add_track(TrackKind::Audio, display_name.clone()),
        };
        resolved_track_id = Some(tid);
        project.add_clip(tid, clip)?;
        Ok(())
    })?;

    let final_track_id = resolved_track_id.expect("resolved track id");
    Ok(json!({
        "track_id": final_track_id.to_string(),
        "clip_id": clip_id.to_string(),
        "asset_id": asset_id.to_string(),
        "name": display_name,
        "path": path.display().to_string(),
        "sample_rate": sample_rate,
        "channels": channels,
        "start_samples": start_samples,
        "start_beats": samples_to_beats(start_samples, ctx.project()),
        "duration_samples": duration_samples,
        "duration_seconds": duration_samples as f64 / f64::from(sample_rate),
        "gain_db": gain_db,
    }))
}

fn resolve_fade_samples(
    samples: Option<i64>,
    seconds: Option<f64>,
    field: &str,
    sample_rate: u32,
) -> ToolResult<Option<i64>> {
    if samples.is_some() && seconds.is_some() {
        return Err(ToolError::InvalidArguments(format!(
            "specify at most one of {field}_samples or {field}_seconds"
        )));
    }
    if let Some(s) = samples {
        if s < 0 {
            return Err(ToolError::Validation(format!(
                "{field}_samples must be >= 0, got {s}"
            )));
        }
        return Ok(Some(s));
    }
    if let Some(sec) = seconds {
        if !sec.is_finite() || sec < 0.0 {
            return Err(ToolError::Validation(format!(
                "{field}_seconds must be finite and >= 0, got {sec}"
            )));
        }
        return Ok(Some((sec * f64::from(sample_rate.max(1))).round() as i64));
    }
    Ok(None)
}

fn audio_clip_edit(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        clip_id: String,
        name: Option<String>,
        start_samples: Option<i64>,
        start_beats: Option<f64>,
        start_bars: Option<f64>,
        offset_samples: Option<i64>,
        duration_samples: Option<i64>,
        duration_beats: Option<f64>,
        duration_bars: Option<f64>,
        fade_in_samples: Option<i64>,
        fade_in_seconds: Option<f64>,
        fade_out_samples: Option<i64>,
        fade_out_seconds: Option<f64>,
        gain_db: Option<f32>,
        split_at_samples: Option<i64>,
    }

    let args: Args = parse_args(args)?;
    let track_id = parse_track_id(&args.track_id)?;
    let clip_id = parse_clip_id(&args.clip_id)?;

    ensure_track_exists(ctx.project(), track_id)?;
    if ctx.project().clip(track_id, clip_id).is_none() {
        return Err(ToolError::NotFound(format!(
            "audio clip {clip_id} on track {track_id}"
        )));
    }

    let sample_rate = ctx.project().sample_rate.max(1);
    let name = args
        .name
        .as_deref()
        .map(|n| validate_non_empty_name(n, "name").map(str::to_string))
        .transpose()?;
    let new_start = resolve_optional_start_samples(
        args.start_samples,
        args.start_beats,
        args.start_bars,
        ctx.project(),
    )?;
    let new_duration = resolve_optional_duration_samples(
        args.duration_samples,
        args.duration_beats,
        args.duration_bars,
        ctx.project(),
    )?;
    if let Some(offset) = args.offset_samples
        && offset < 0
    {
        return Err(ToolError::Validation(format!(
            "offset_samples must be >= 0, got {offset}"
        )));
    }
    let fade_in = resolve_fade_samples(
        args.fade_in_samples,
        args.fade_in_seconds,
        "fade_in",
        sample_rate,
    )?;
    let fade_out = resolve_fade_samples(
        args.fade_out_samples,
        args.fade_out_seconds,
        "fade_out",
        sample_rate,
    )?;
    let gain_db = args.gain_db.map(validate_gain_db).transpose()?;

    // Pre-check split bounds against resulting clip geometry.
    if let Some(split_at) = args.split_at_samples {
        let clip = ctx.project().clip(track_id, clip_id).expect("clip exists");
        let eff_start = new_start.unwrap_or(clip.start);
        let eff_dur = new_duration.unwrap_or(clip.duration);
        let eff_end = eff_start + eff_dur;
        if split_at <= eff_start || split_at >= eff_end {
            return Err(ToolError::Validation(format!(
                "split_at_samples ({split_at}) must be strictly inside [{eff_start}, {eff_end})"
            )));
        }
    }

    let _ = beats_to_samples; // imported in helpers

    let mut split_right_id = None;
    ctx.history.edit("Edit audio clip", |project| {
        {
            let clip = project
                .clip_mut(track_id, clip_id)
                .ok_or(klyntone_core::ProjectError::ClipNotFound(clip_id))?;
            if let Some(n) = name {
                clip.name = n;
            }
            if let Some(s) = new_start {
                clip.start = s;
            }
            if let Some(offset) = args.offset_samples {
                clip.offset = offset;
            }
            if let Some(dur) = new_duration {
                clip.duration = dur;
            }
            if let Some(fi) = fade_in {
                clip.fade_in = fi;
            }
            if let Some(fo) = fade_out {
                clip.fade_out = fo;
            }
            clip.fade_in = clip.fade_in.clamp(0, clip.duration);
            clip.fade_out = clip.fade_out.clamp(0, clip.duration);
            if let Some(g) = gain_db {
                clip.gain_db = g;
            }
        }

        if let Some(track) = project.track_mut(track_id) {
            track.clips.sort_by_key(|c| c.start);
        }

        if let Some(split_at) = args.split_at_samples {
            split_right_id = Some(project.split_clip(track_id, clip_id, split_at)?);
        }
        Ok(())
    })?;

    let updated = ctx.project().clip(track_id, clip_id).expect("clip exists");
    Ok(json!({
        "track_id": track_id.to_string(),
        "clip_id": updated.id.to_string(),
        "name": updated.name,
        "start_samples": updated.start,
        "start_beats": samples_to_beats(updated.start, ctx.project()),
        "offset_samples": updated.offset,
        "duration_samples": updated.duration,
        "duration_beats": samples_to_beats(updated.duration, ctx.project()),
        "fade_in_samples": updated.fade_in,
        "fade_out_samples": updated.fade_out,
        "gain_db": updated.gain_db,
        "split_right_clip_id": split_right_id.map(|id| id.to_string()),
    }))
}
