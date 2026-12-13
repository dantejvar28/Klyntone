//! Parameter automation curve tools (`klyntone_core::automation`).

use klyntone_audio::{MAX_GAIN_DB, MIN_GAIN_DB};
use klyntone_core::{AutomationLane, AutomationPoint, AutomationTarget, PluginFormat};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{
    ChannelTarget, ensure_track_exists, parse_args, parse_channel_target, parse_slot_id,
    validate_non_empty_name,
};
use crate::registry::ToolRegistry;
use crate::tools::dsp::{lookup_builtin_descriptor, normalize_param_key};
use crate::tools::plugins::find_slot;

/// Registers Phase 3 automation curve inspection and editing tools.
pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "automation_get_curve",
        "Read the automation lane points and metadata for a track gain, track pan, or a plugin/DSP parameter.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master' (with target_type='param')." },
                "target_type": { "type": "string", "enum": ["gain", "pan", "param"], "description": "Automation target kind." },
                "slot_id": { "type": "string", "description": "Required when target_type is 'param'." },
                "param": { "type": ["integer", "string"], "description": "Parameter ID or name (required when target_type is 'param')." }
            },
            "required": ["track_id", "target_type"],
            "additionalProperties": false
        }),
        false,
        automation_get_curve,
    );

    registry.register_fn(
        "automation_set_curve",
        "Write or update automation points (in beats) for a track gain, track pan, or plugin/DSP parameter.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master' (with target_type='param')." },
                "target_type": { "type": "string", "enum": ["gain", "pan", "param"], "description": "Automation target kind." },
                "slot_id": { "type": "string", "description": "Required when target_type is 'param'." },
                "param": { "type": ["integer", "string"], "description": "Parameter ID or name (required when target_type is 'param')." },
                "mode": { "type": "string", "enum": ["replace", "upsert"], "description": "Whether to replace the lane's points (default) or merge/update points by beat." },
                "points": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "beat": { "type": "number", "minimum": 0.0 },
                            "value": { "type": "number" }
                        },
                        "required": ["beat", "value"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["track_id", "target_type", "points"],
            "additionalProperties": false
        }),
        true,
        automation_set_curve,
    );
}

#[derive(Debug, Clone)]
struct ResolvedTarget {
    target: AutomationTarget,
    name: String,
    min: f32,
    max: f32,
    default: f32,
    unit: String,
    enforce_range: bool,
}

fn parse_param_spec(
    ctx: &ToolContext,
    channel: ChannelTarget,
    slot_id_raw: Option<&str>,
    param_raw: Option<&Value>,
) -> ToolResult<ResolvedTarget> {
    let slot_str = slot_id_raw.ok_or_else(|| {
        ToolError::InvalidArguments("slot_id is required when target_type is 'param'".to_string())
    })?;
    let slot_id = parse_slot_id(slot_str)?;
    let (slot, _, _) = find_slot(ctx.project(), channel, slot_id)?;

    let param_val = param_raw.ok_or_else(|| {
        ToolError::InvalidArguments("param is required when target_type is 'param'".to_string())
    })?;

    let track_opt = match channel {
        ChannelTarget::Master => None,
        ChannelTarget::Track(id) => Some(id),
    };

    if slot.format == PluginFormat::Builtin {
        let effect_id = slot.builtin.as_deref().ok_or_else(|| {
            ToolError::Validation(format!("built-in slot {slot_id} is missing effect id"))
        })?;
        let desc = lookup_builtin_descriptor(effect_id)?;
        let param_desc = match param_val {
            Value::Number(num) => {
                let id = num
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(|| {
                        ToolError::InvalidArguments(format!("invalid numeric param id: {num}"))
                    })?;
                desc.params.iter().find(|p| p.id == id)
            }
            Value::String(s) => {
                let trimmed = validate_non_empty_name(s, "param")?;
                if let Ok(id) = trimmed.parse::<u32>() {
                    desc.params.iter().find(|p| p.id == id)
                } else {
                    let norm = normalize_param_key(trimmed);
                    desc.params
                        .iter()
                        .find(|p| normalize_param_key(p.name) == norm)
                }
            }
            _ => {
                return Err(ToolError::InvalidArguments(
                    "param must be a parameter ID integer or name string".to_string(),
                ));
            }
        }
        .ok_or_else(|| {
            ToolError::NotFound(format!(
                "parameter {param_val} not found on built-in effect '{}'",
                desc.id
            ))
        })?;

        return Ok(ResolvedTarget {
            target: AutomationTarget::Effect {
                track: track_opt,
                slot: slot_id,
                param: param_desc.id,
            },
            name: format!("{} · {}", slot.name, param_desc.name),
            min: param_desc.min,
            max: param_desc.max,
            default: param_desc.default,
            unit: param_desc.unit.to_string(),
            enforce_range: true,
        });
    }

    // External plugin slot: numeric IDs resolve without loading the plugin binary.
    let numeric_id = match param_val {
        Value::Number(num) => num.as_u64().and_then(|v| u32::try_from(v).ok()),
        Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => {
            return Err(ToolError::InvalidArguments(
                "param must be a parameter ID integer or name string".to_string(),
            ));
        }
    };

    if let Some(id) = numeric_id {
        let (min, max, default, enforce_range) = match slot.format {
            PluginFormat::Vst2 | PluginFormat::Vst3 => (0.0, 1.0, 0.5, true),
            _ => (0.0, 1.0, 0.0, false),
        };
        return Ok(ResolvedTarget {
            target: AutomationTarget::Effect {
                track: track_opt,
                slot: slot_id,
                param: id,
            },
            name: format!("{} · Param {id}", slot.name),
            min,
            max,
            default,
            unit: String::new(),
            enforce_range,
        });
    }

    let param_name = param_val
        .as_str()
        .map(|s| validate_non_empty_name(s, "param"))
        .transpose()?
        .ok_or_else(|| {
            ToolError::InvalidArguments(
                "param must be a parameter ID integer or name string".to_string(),
            )
        })?;

    let slot_owned = slot.clone();
    let initial_state = crate::tools::plugins::resolve_slot_initial_state(ctx, &slot_owned);
    let sample_rate = ctx.project().sample_rate;
    let param_name_owned = param_name.to_string();
    let resolved = crate::tools::plugins::run_external_plugin_task(
        &slot_owned,
        initial_state,
        sample_rate,
        std::time::Duration::from_secs(10),
        move |plugin, _| {
            let params = plugin.parameters();
            crate::tools::plugins::resolve_external_param_id(&params, &param_name_owned)
        },
    )?;

    Ok(ResolvedTarget {
        target: AutomationTarget::Effect {
            track: track_opt,
            slot: slot_id,
            param: resolved.id,
        },
        name: format!("{} · {}", slot.name, resolved.name),
        min: resolved.min,
        max: resolved.max,
        default: resolved.default,
        unit: resolved.unit,
        enforce_range: resolved.min < resolved.max,
    })
}

fn resolve_target(
    ctx: &ToolContext,
    track_id_raw: &str,
    target_type: &str,
    slot_id_raw: Option<&str>,
    param_raw: Option<&Value>,
) -> ToolResult<ResolvedTarget> {
    let channel = parse_channel_target(track_id_raw)?;
    match target_type.trim().to_ascii_lowercase().as_str() {
        "gain" | "volume" => {
            if slot_id_raw.is_some() || param_raw.is_some() {
                return Err(ToolError::InvalidArguments(
                    "slot_id and param are only valid when target_type is 'param'".to_string(),
                ));
            }
            let ChannelTarget::Track(track_id) = channel else {
                return Err(ToolError::Validation(
                    "master bus gain automation is not supported directly; automate a built-in 'gain' DSP insert slot on 'master' instead"
                        .to_string(),
                ));
            };
            let track = ensure_track_exists(ctx.project(), track_id)?;
            Ok(ResolvedTarget {
                target: AutomationTarget::TrackGain { track: track_id },
                name: format!("{} Gain", track.name),
                min: MIN_GAIN_DB,
                max: MAX_GAIN_DB,
                default: 0.0,
                unit: "dB".to_string(),
                enforce_range: true,
            })
        }
        "pan" => {
            if slot_id_raw.is_some() || param_raw.is_some() {
                return Err(ToolError::InvalidArguments(
                    "slot_id and param are only valid when target_type is 'param'".to_string(),
                ));
            }
            let ChannelTarget::Track(track_id) = channel else {
                return Err(ToolError::Validation(
                    "master bus pan automation is not supported".to_string(),
                ));
            };
            let track = ensure_track_exists(ctx.project(), track_id)?;
            Ok(ResolvedTarget {
                target: AutomationTarget::TrackPan { track: track_id },
                name: format!("{} Pan", track.name),
                min: -1.0,
                max: 1.0,
                default: 0.0,
                unit: String::new(),
                enforce_range: true,
            })
        }
        "param" => parse_param_spec(ctx, channel, slot_id_raw, param_raw),
        other => Err(ToolError::Validation(format!(
            "unsupported target_type '{other}'; expected 'gain', 'pan', or 'param'"
        ))),
    }
}

fn lane_json(lane: &AutomationLane) -> Value {
    json!({
        "exists": true,
        "lane_id": lane.id.to_string(),
        "name": lane.name,
        "target": lane.target,
        "min": lane.min,
        "max": lane.max,
        "default": lane.default,
        "unit": lane.unit,
        "point_count": lane.points.len(),
        "points": lane.points,
    })
}

fn automation_get_curve(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        target_type: String,
        slot_id: Option<String>,
        param: Option<Value>,
    }

    let args: Args = parse_args(args)?;
    let resolved = resolve_target(
        ctx,
        &args.track_id,
        &args.target_type,
        args.slot_id.as_deref(),
        args.param.as_ref(),
    )?;

    if let Some(lane) = ctx
        .project()
        .automation
        .iter()
        .find(|lane| lane.target == resolved.target)
    {
        Ok(lane_json(lane))
    } else {
        Ok(json!({
            "exists": false,
            "lane_id": null,
            "name": resolved.name,
            "target": resolved.target,
            "min": resolved.min,
            "max": resolved.max,
            "default": resolved.default,
            "unit": resolved.unit,
            "point_count": 0,
            "points": [],
        }))
    }
}

fn automation_set_curve(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PointArg {
        beat: f64,
        value: f32,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        target_type: String,
        slot_id: Option<String>,
        param: Option<Value>,
        mode: Option<String>,
        points: Vec<PointArg>,
    }

    let args: Args = parse_args(args)?;
    let replace = match args
        .mode
        .as_deref()
        .map(|m| m.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("replace") => true,
        Some("upsert") => false,
        Some(other) => {
            return Err(ToolError::Validation(format!(
                "unsupported automation mode '{other}'; expected 'replace' or 'upsert'"
            )));
        }
    };

    let resolved = resolve_target(
        ctx,
        &args.track_id,
        &args.target_type,
        args.slot_id.as_deref(),
        args.param.as_ref(),
    )?;

    let mut validated_points = Vec::with_capacity(args.points.len());
    for pt in &args.points {
        if !pt.beat.is_finite() || pt.beat < 0.0 {
            return Err(ToolError::Validation(format!(
                "automation point beat must be finite and >= 0.0, got {}",
                pt.beat
            )));
        }
        if !pt.value.is_finite() {
            return Err(ToolError::Validation(format!(
                "automation point value must be finite, got {}",
                pt.value
            )));
        }
        if resolved.enforce_range && (pt.value < resolved.min || pt.value > resolved.max) {
            return Err(ToolError::Validation(format!(
                "automation value for '{}' must be in {}..={} {}, got {}",
                resolved.name, resolved.min, resolved.max, resolved.unit, pt.value
            )));
        }
        validated_points.push(AutomationPoint {
            beat: pt.beat,
            value: pt.value,
        });
    }

    let mut lane_id = None;
    ctx.history.edit("Set automation curve", |project| {
        let id = project.ensure_automation_lane(
            resolved.target,
            resolved.name.clone(),
            resolved.min,
            resolved.max,
            resolved.default,
            resolved.unit.clone(),
        );
        let lane = project.automation_lane_mut(id).expect("lane just ensured");
        if replace {
            lane.points.clear();
        }
        for pt in validated_points {
            lane.set_point(pt.beat, pt.value);
        }
        lane_id = Some(id);
        Ok(())
    })?;

    let lane = ctx
        .project()
        .automation_lane(lane_id.expect("lane id"))
        .expect("lane exists");
    Ok(lane_json(lane))
}
