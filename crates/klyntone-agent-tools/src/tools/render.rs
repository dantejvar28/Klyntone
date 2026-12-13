//! Headless offline rendering and master export tools.

use std::path::{Component, Path, PathBuf};

use klyntone_audio::{
    OfflineRenderOptions, RenderRange, TrackSelection, WavSampleFormat, render_project_stems,
    render_project_to_wav, write_wav_hound,
};
use klyntone_core::{TrackId, TrackKind};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{ensure_track_exists, parse_args, parse_track_id, validate_non_empty_name};
use crate::registry::ToolRegistry;

pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "render_range",
        "Render the full project or a range (bars, beats, seconds, samples) offline to a WAV file in the session render_dir.",
        json!({
            "type": "object",
            "properties": {
                "mode": { "type": "string", "enum": ["full_project", "bars", "beats", "seconds", "samples"], "description": "Range unit (default: 'full_project')." },
                "start": { "type": "number", "minimum": 0.0, "description": "Range start in the chosen unit (required unless mode is 'full_project')." },
                "end": { "type": "number", "minimum": 0.0, "description": "Range end in the chosen unit (required unless mode is 'full_project')." },
                "track_ids": { "type": "array", "items": { "type": "string" }, "description": "Optional subset of tracks to render. Renders all audible tracks if omitted." },
                "include_master_fx": { "type": "boolean", "description": "Apply master FX and master gain (default: true)." },
                "format": { "type": "string", "enum": ["pcm16", "pcm24", "float32"], "description": "WAV sample format (default: 'float32')." },
                "filename": { "type": "string", "description": "Optional output filename inside render_dir (e.g. 'preview.wav')." }
            },
            "additionalProperties": false
        }),
        false,
        render_range,
    );

    registry.register_fn(
        "render_stems",
        "Render selected tracks (or all audio/instrument tracks if omitted) individually to separate WAV files in render_dir.",
        json!({
            "type": "object",
            "properties": {
                "track_ids": { "type": "array", "items": { "type": "string" }, "description": "Track IDs to render as stems. Defaults to all audio/instrument tracks." },
                "mode": { "type": "string", "enum": ["full_project", "bars", "beats", "seconds", "samples"] },
                "start": { "type": "number", "minimum": 0.0 },
                "end": { "type": "number", "minimum": 0.0 },
                "include_master_fx": { "type": "boolean", "description": "Apply master FX/gain to each stem (default: false)." },
                "format": { "type": "string", "enum": ["pcm16", "pcm24", "float32"], "description": "WAV sample format (default: 'float32')." },
                "prefix": { "type": "string", "description": "Optional filename prefix inside render_dir." }
            },
            "additionalProperties": false
        }),
        false,
        render_stems,
    );

    registry.register_fn(
        "export_master",
        "Export the full project mix to a WAV file on disk in pcm16, pcm24, or float32 format.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Destination WAV file path." },
                "format": { "type": "string", "enum": ["pcm16", "pcm24", "float32"], "description": "WAV sample format (default: 'pcm24')." },
                "include_master_fx": { "type": "boolean", "description": "Apply master FX and master gain (default: true)." }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
        true,
        export_master,
    );
}

fn parse_wav_format(
    raw: Option<&str>,
    default: WavSampleFormat,
) -> ToolResult<(WavSampleFormat, &'static str)> {
    let fmt = match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None => default,
        Some("pcm16") => WavSampleFormat::Pcm16,
        Some("pcm24") => WavSampleFormat::Pcm24,
        Some("float32") => WavSampleFormat::Float32,
        Some(other) => {
            return Err(ToolError::Validation(format!(
                "unsupported WAV format '{other}'; expected 'pcm16', 'pcm24', or 'float32'"
            )));
        }
    };
    let label = match fmt {
        WavSampleFormat::Pcm16 => "pcm16",
        WavSampleFormat::Pcm24 => "pcm24",
        WavSampleFormat::Float32 => "float32",
    };
    Ok((fmt, label))
}

pub(crate) fn parse_render_range(
    mode: Option<&str>,
    start: Option<f64>,
    end: Option<f64>,
) -> ToolResult<RenderRange> {
    let mode_norm = mode
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "full_project".to_string());

    if mode_norm == "full_project" {
        if start.is_some() || end.is_some() {
            return Err(ToolError::InvalidArguments(
                "start and end cannot be used with mode 'full_project'".to_string(),
            ));
        }
        return Ok(RenderRange::FullProject);
    }

    let start_val = start.unwrap_or(0.0);
    let end_val = end.ok_or_else(|| {
        ToolError::InvalidArguments(format!("end is required for render mode '{mode_norm}'"))
    })?;
    if !start_val.is_finite() || !end_val.is_finite() {
        return Err(ToolError::Validation(
            "start and end must be finite numbers".to_string(),
        ));
    }
    if start_val < 0.0 || end_val < start_val {
        return Err(ToolError::Validation(format!(
            "invalid render range [{start_val}, {end_val})"
        )));
    }

    match mode_norm.as_str() {
        "bars" => Ok(RenderRange::Bars {
            start_bar: start_val,
            end_bar: end_val,
        }),
        "beats" => Ok(RenderRange::Beats {
            start_beat: start_val,
            end_beat: end_val,
        }),
        "seconds" => Ok(RenderRange::Seconds {
            start_sec: start_val,
            end_sec: end_val,
        }),
        "samples" => Ok(RenderRange::Samples {
            start: start_val.round() as i64,
            end: end_val.round() as i64,
        }),
        other => Err(ToolError::Validation(format!(
            "unknown render mode '{other}'"
        ))),
    }
}

fn safe_render_filename(filename: &str) -> ToolResult<PathBuf> {
    let trimmed = validate_non_empty_name(filename, "filename")?;
    let path = Path::new(trimmed);
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(name)), None) => {
            let mut out = PathBuf::from(name);
            if out.extension().is_none() {
                out.set_extension("wav");
            }
            Ok(out)
        }
        _ => Err(ToolError::Validation(format!(
            "filename '{filename}' must be a single relative filename without directory traversal"
        ))),
    }
}

fn sanitize_stem_component(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "track".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn parse_track_selection(
    track_ids: Option<&[String]>,
    project: &klyntone_core::Project,
) -> ToolResult<TrackSelection> {
    match track_ids {
        Some(raw_ids) if !raw_ids.is_empty() => {
            let mut ids = Vec::with_capacity(raw_ids.len());
            for raw in raw_ids {
                let id = parse_track_id(raw)?;
                ensure_track_exists(project, id)?;
                ids.push(id);
            }
            Ok(TrackSelection::Tracks(ids))
        }
        _ => Ok(TrackSelection::AllAudible),
    }
}

fn render_range(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        mode: Option<String>,
        start: Option<f64>,
        end: Option<f64>,
        track_ids: Option<Vec<String>>,
        include_master_fx: Option<bool>,
        format: Option<String>,
        filename: Option<String>,
    }

    let args: Args = parse_args(args)?;
    let range = parse_render_range(args.mode.as_deref(), args.start, args.end)?;
    let (wav_format, format_label) =
        parse_wav_format(args.format.as_deref(), WavSampleFormat::Float32)?;

    let tracks = parse_track_selection(args.track_ids.as_deref(), ctx.project())?;

    let filename = match args.filename {
        Some(ref name) => safe_render_filename(name)?,
        None => {
            let short = &Uuid::new_v4().to_string()[..8];
            PathBuf::from(format!("render_{short}.wav"))
        }
    };
    std::fs::create_dir_all(&ctx.render_dir)?;
    let output_path = ctx.render_dir.join(filename);

    let options = OfflineRenderOptions {
        range,
        tracks,
        include_master_fx: args.include_master_fx.unwrap_or(true),
        project_path: ctx.project_path.clone(),
        plugin_states: ctx.plugin_states.clone(),
        ..Default::default()
    };

    let rendered = render_project_to_wav(ctx.project(), &options, &output_path, wav_format)?;
    let duration_seconds = rendered.frames as f64 / f64::from(rendered.sample_rate.max(1));

    Ok(json!({
        "path": output_path.display().to_string(),
        "sample_rate": rendered.sample_rate,
        "channels": rendered.channels,
        "frames": rendered.frames,
        "duration_seconds": duration_seconds,
        "format": format_label,
    }))
}

fn render_stems(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_ids: Option<Vec<String>>,
        mode: Option<String>,
        start: Option<f64>,
        end: Option<f64>,
        include_master_fx: Option<bool>,
        format: Option<String>,
        prefix: Option<String>,
    }

    let args: Args = parse_args(args)?;
    let range = parse_render_range(args.mode.as_deref(), args.start, args.end)?;
    let (wav_format, format_label) =
        parse_wav_format(args.format.as_deref(), WavSampleFormat::Float32)?;

    let track_ids: Vec<TrackId> = match args.track_ids {
        Some(ref raw_ids) => {
            if raw_ids.is_empty() {
                return Err(ToolError::InvalidArguments(
                    "track_ids must not be empty when provided".to_string(),
                ));
            }
            let mut ids = Vec::with_capacity(raw_ids.len());
            for raw in raw_ids {
                let id = parse_track_id(raw)?;
                ensure_track_exists(ctx.project(), id)?;
                ids.push(id);
            }
            ids
        }
        None => ctx
            .project()
            .tracks
            .iter()
            .filter(|t| matches!(t.kind, TrackKind::Audio | TrackKind::Instrument))
            .map(|t| t.id)
            .collect(),
    };

    if track_ids.is_empty() {
        return Err(ToolError::Validation(
            "project has no audio or instrument tracks to render as stems".to_string(),
        ));
    }

    let prefix = match args.prefix {
        Some(ref raw) => format!("{}_", sanitize_stem_component(raw)),
        None => {
            let short = &Uuid::new_v4().to_string()[..8];
            format!("stem_{short}_")
        }
    };

    std::fs::create_dir_all(&ctx.render_dir)?;
    let options = OfflineRenderOptions {
        range,
        tracks: TrackSelection::AllAudible,
        include_master_fx: args.include_master_fx.unwrap_or(false),
        project_path: ctx.project_path.clone(),
        plugin_states: ctx.plugin_states.clone(),
        ..Default::default()
    };

    let stems = render_project_stems(ctx.project(), &track_ids, &options)?;
    let mut stems_json = Vec::with_capacity(stems.len());

    for (idx, (track_id, audio)) in stems.into_iter().enumerate() {
        let track_name = ctx
            .project()
            .track(track_id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "track".to_string());
        let safe_name = sanitize_stem_component(&track_name);
        let short_id = &track_id.to_string()[..8];
        let path = ctx
            .render_dir
            .join(format!("{prefix}{:02}_{safe_name}_{short_id}.wav", idx + 1));

        write_wav_hound(&path, &audio, wav_format)?;
        let duration_seconds = audio.frames as f64 / f64::from(audio.sample_rate.max(1));
        stems_json.push(json!({
            "track_id": track_id.to_string(),
            "track_name": track_name,
            "path": path.display().to_string(),
            "sample_rate": audio.sample_rate,
            "channels": audio.channels,
            "frames": audio.frames,
            "duration_seconds": duration_seconds,
        }));
    }

    Ok(json!({
        "stems": stems_json,
        "format": format_label,
    }))
}

fn export_master(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        path: String,
        format: Option<String>,
        include_master_fx: Option<bool>,
    }

    let args: Args = parse_args(args)?;
    let path_str = validate_non_empty_name(&args.path, "path")?;
    let output_path = PathBuf::from(path_str);
    let (wav_format, format_label) =
        parse_wav_format(args.format.as_deref(), WavSampleFormat::Pcm24)?;

    let options = OfflineRenderOptions {
        range: RenderRange::FullProject,
        tracks: TrackSelection::AllAudible,
        include_master_fx: args.include_master_fx.unwrap_or(true),
        project_path: ctx.project_path.clone(),
        plugin_states: ctx.plugin_states.clone(),
        ..Default::default()
    };

    let rendered = render_project_to_wav(ctx.project(), &options, &output_path, wav_format)?;
    let duration_seconds = rendered.frames as f64 / f64::from(rendered.sample_rate.max(1));

    Ok(json!({
        "path": output_path.display().to_string(),
        "sample_rate": rendered.sample_rate,
        "channels": rendered.channels,
        "frames": rendered.frames,
        "duration_seconds": duration_seconds,
        "format": format_label,
    }))
}
