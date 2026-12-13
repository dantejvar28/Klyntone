//! Objective audio analysis and A/B comparison tools.

use std::path::Path;

use klyntone_audio::{OfflineRenderOptions, render_project_offline};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::analyzer::{analyze_samples, analyze_wav, compare_wavs};
use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{parse_args, validate_non_empty_name};
use crate::registry::ToolRegistry;
use crate::tools::render::{parse_render_range, parse_track_selection};

pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "analyze_audio",
        "Analyze a WAV file on disk (via 'path') or render a project range inline and return LUFS loudness, True Peak (dBTP), dynamics, 6-band FFT spectrum, dominant peaks, stereo/low-end phase correlation, and diagnostic warnings.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path to a WAV file to analyze. Omit to render and analyze the current project inline." },
                "mode": { "type": "string", "enum": ["full_project", "bars", "beats", "seconds", "samples"], "description": "Inline render range unit when 'path' is omitted (default: 'full_project')." },
                "start": { "type": "number", "minimum": 0.0, "description": "Inline render range start in the chosen unit." },
                "end": { "type": "number", "minimum": 0.0, "description": "Inline render range end in the chosen unit." },
                "track_ids": { "type": "array", "items": { "type": "string" }, "description": "Optional subset of tracks for inline render." },
                "include_master_fx": { "type": "boolean", "description": "Apply master FX and master gain during inline render (default: true)." }
            },
            "additionalProperties": false
        }),
        false,
        analyze_audio,
    );

    registry.register_fn(
        "compare_audio_ab",
        "Compare two WAV files (A vs B) and return full analysis reports for both along with exact B - A deltas for integrated LUFS, True Peak (dBTP), crest factor, spectral bands, and stereo correlation.",
        json!({
            "type": "object",
            "properties": {
                "path_a": { "type": "string", "description": "Path to the baseline/reference WAV file (A)." },
                "path_b": { "type": "string", "description": "Path to the processed/comparison WAV file (B)." }
            },
            "required": ["path_a", "path_b"],
            "additionalProperties": false
        }),
        false,
        compare_audio_ab,
    );
}

fn analyze_audio(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        path: Option<String>,
        mode: Option<String>,
        start: Option<f64>,
        end: Option<f64>,
        track_ids: Option<Vec<String>>,
        include_master_fx: Option<bool>,
    }

    let args: Args = parse_args(args)?;

    let report = if let Some(ref raw_path) = args.path {
        if args.mode.is_some()
            || args.start.is_some()
            || args.end.is_some()
            || args.track_ids.is_some()
            || args.include_master_fx.is_some()
        {
            return Err(ToolError::InvalidArguments(
                "cannot combine 'path' with inline render options (mode, start, end, track_ids, include_master_fx)".to_string(),
            ));
        }
        let path_str = validate_non_empty_name(raw_path, "path")?;
        analyze_wav(Path::new(path_str))?
    } else {
        let range = parse_render_range(args.mode.as_deref(), args.start, args.end)?;
        let tracks = parse_track_selection(args.track_ids.as_deref(), ctx.project())?;
        let options = OfflineRenderOptions {
            range,
            tracks,
            include_master_fx: args.include_master_fx.unwrap_or(true),
            project_path: ctx.project_path.clone(),
            plugin_states: ctx.plugin_states.clone(),
            ..Default::default()
        };
        let rendered = render_project_offline(ctx.project(), &options)?;
        analyze_samples(&rendered.samples, rendered.sample_rate, rendered.channels)?
    };

    Ok(serde_json::to_value(report)?)
}

fn compare_audio_ab(args: Value, _ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        path_a: String,
        path_b: String,
    }

    let args: Args = parse_args(args)?;
    let path_a = validate_non_empty_name(&args.path_a, "path_a")?;
    let path_b = validate_non_empty_name(&args.path_b, "path_b")?;
    let comparison = compare_wavs(Path::new(path_a), Path::new(path_b))?;
    Ok(serde_json::to_value(comparison)?)
}
