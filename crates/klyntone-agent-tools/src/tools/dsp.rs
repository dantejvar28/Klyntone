//! Built-in `klyntone-dsp` insert and master FX chain tools.

use std::collections::BTreeMap;
use std::path::PathBuf;

use klyntone_core::{EffectSlot, PluginFormat, PluginSlotId};
use klyntone_dsp::{EffectDescriptor, catalog, descriptor};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{
    ChannelTarget, ensure_track_exists, parse_args, parse_channel_target, parse_slot_id,
    validate_gain_db,
};
use crate::registry::ToolRegistry;

pub fn register(registry: &mut ToolRegistry) {
    let effect_ids: Vec<&'static str> = catalog().iter().map(|e| e.id).collect();

    registry.register_fn(
        "dsp_insert_add",
        "Add a built-in klyntone-dsp effect insert to a track or 'master'.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "Target TrackId UUID, or 'master' for the master chain." },
                "effect_id": { "type": "string", "enum": effect_ids, "description": "Built-in klyntone-dsp effect identifier." },
                "index": { "type": "integer", "minimum": 0, "description": "Optional insertion index (defaults to appending at the end)." },
                "bypassed": { "type": "boolean", "description": "Initial bypass state (default: false)." },
                "params": { "type": "object", "description": "Map of parameter ID (e.g. '0') or parameter name (e.g. 'Threshold', 'low_gain') to numeric value." }
            },
            "required": ["track_id", "effect_id"],
            "additionalProperties": false
        }),
        true,
        dsp_insert_add,
    );

    registry.register_fn(
        "dsp_insert_update",
        "Update parameters, bypass state, or order of an existing built-in DSP insert slot.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "EffectSlot PluginSlotId UUID." },
                "bypassed": { "type": "boolean" },
                "params": { "type": "object", "description": "Parameter overrides by ID or name." },
                "move_to_index": { "type": "integer", "minimum": 0 }
            },
            "required": ["track_id", "slot_id"],
            "additionalProperties": false
        }),
        true,
        dsp_insert_update,
    );

    registry.register_fn(
        "dsp_insert_remove",
        "Remove an effect insert slot from a track or 'master'.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "EffectSlot PluginSlotId UUID." }
            },
            "required": ["track_id", "slot_id"],
            "additionalProperties": false
        }),
        true,
        dsp_insert_remove,
    );

    registry.register_fn(
        "master_chain_get",
        "Inspect the master bus gain and ordered master FX chain with full parameter metadata.",
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
        false,
        master_chain_get,
    );

    registry.register_fn(
        "master_chain_set",
        "Set the master bus gain and/or replace the master FX chain atomically.",
        json!({
            "type": "object",
            "properties": {
                "master_gain_db": { "type": "number", "minimum": -120.0, "maximum": 24.0 },
                "effects": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "slot_id": { "type": "string", "description": "Optional existing PluginSlotId UUID to preserve." },
                            "effect_id": { "type": "string", "enum": effect_ids },
                            "bypassed": { "type": "boolean" },
                            "params": { "type": "object" }
                        },
                        "required": ["effect_id"],
                        "additionalProperties": false
                    }
                }
            },
            "additionalProperties": false
        }),
        true,
        master_chain_set,
    );
}

pub(crate) fn normalize_param_key(key: &str) -> String {
    key.trim().to_ascii_lowercase().replace([' ', '-'], "_")
}

pub(crate) fn lookup_builtin_descriptor(effect_id: &str) -> ToolResult<&'static EffectDescriptor> {
    descriptor(effect_id).ok_or_else(|| {
        let valid: Vec<&str> = catalog().iter().map(|d| d.id).collect();
        ToolError::NotFound(format!(
            "unknown built-in DSP effect '{effect_id}'. Available: {}",
            valid.join(", ")
        ))
    })
}

pub(crate) fn resolve_dsp_params(
    desc: &EffectDescriptor,
    raw: Option<&Map<String, Value>>,
    existing: Option<&BTreeMap<u32, f32>>,
    fill_defaults: bool,
) -> ToolResult<BTreeMap<u32, f32>> {
    let mut result = existing.cloned().unwrap_or_default();
    if fill_defaults {
        for p in desc.params {
            result.entry(p.id).or_insert(p.default);
        }
    }

    let Some(map) = raw else {
        return Ok(result);
    };

    for (key, val) in map {
        let param_desc = if let Ok(id) = key.trim().parse::<u32>() {
            desc.params.iter().find(|p| p.id == id)
        } else {
            let norm = normalize_param_key(key);
            desc.params
                .iter()
                .find(|p| normalize_param_key(p.name) == norm)
        }
        .ok_or_else(|| {
            let names: Vec<String> = desc
                .params
                .iter()
                .map(|p| format!("{} ({})", p.id, p.name))
                .collect();
            ToolError::InvalidArguments(format!(
                "unknown parameter '{key}' for effect '{}'. Valid parameters: {}",
                desc.id,
                names.join(", ")
            ))
        })?;

        let num = val.as_f64().ok_or_else(|| {
            ToolError::InvalidArguments(format!(
                "parameter '{}' ({}) must be a number",
                param_desc.name, param_desc.id
            ))
        })? as f32;

        if !num.is_finite() || num < param_desc.min || num > param_desc.max {
            return Err(ToolError::Validation(format!(
                "parameter '{}' ({}) must be in {}..={} {}, got {}",
                param_desc.name,
                param_desc.id,
                param_desc.min,
                param_desc.max,
                param_desc.unit,
                num
            )));
        }

        result.insert(param_desc.id, num);
    }

    Ok(result)
}

fn build_builtin_slot(
    effect_id: &str,
    slot_id: Option<PluginSlotId>,
    bypassed: bool,
    raw_params: Option<&Map<String, Value>>,
) -> ToolResult<EffectSlot> {
    let desc = lookup_builtin_descriptor(effect_id)?;
    let params = resolve_dsp_params(desc, raw_params, None, true)?;
    Ok(EffectSlot {
        id: slot_id.unwrap_or_default(),
        name: desc.name.to_string(),
        format: PluginFormat::Builtin,
        path: PathBuf::new(),
        bypassed,
        state_path: None,
        builtin: Some(desc.id.to_string()),
        params,
    })
}

pub(crate) fn slot_summary_json(slot: &EffectSlot) -> Value {
    let params_json = if let Some(desc) = slot.builtin.as_deref().and_then(descriptor) {
        desc.params
            .iter()
            .map(|p| {
                let value = slot.params.get(&p.id).copied().unwrap_or(p.default);
                json!({
                    "id": p.id,
                    "name": p.name,
                    "unit": p.unit,
                    "value": value,
                    "min": p.min,
                    "max": p.max,
                    "default": p.default,
                })
            })
            .collect::<Vec<_>>()
    } else {
        slot.params
            .iter()
            .map(|(id, val)| json!({ "id": id, "value": val }))
            .collect::<Vec<_>>()
    };

    json!({
        "slot_id": slot.id.to_string(),
        "name": slot.name,
        "format": slot.format,
        "effect_id": slot.builtin,
        "bypassed": slot.bypassed,
        "params": params_json,
    })
}

fn target_label(target: ChannelTarget) -> String {
    match target {
        ChannelTarget::Master => "master".to_string(),
        ChannelTarget::Track(id) => id.to_string(),
    }
}

fn chain_for_target(
    project: &klyntone_core::Project,
    target: ChannelTarget,
) -> ToolResult<&Vec<EffectSlot>> {
    match target {
        ChannelTarget::Master => Ok(&project.master_effects),
        ChannelTarget::Track(id) => Ok(&ensure_track_exists(project, id)?.effects),
    }
}

fn chain_for_target_mut(
    project: &mut klyntone_core::Project,
    target: ChannelTarget,
) -> klyntone_core::ProjectResult<&mut Vec<EffectSlot>> {
    match target {
        ChannelTarget::Master => Ok(&mut project.master_effects),
        ChannelTarget::Track(id) => project
            .track_mut(id)
            .map(|t| &mut t.effects)
            .ok_or(klyntone_core::ProjectError::TrackNotFound(id)),
    }
}

fn dsp_insert_add(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        effect_id: String,
        index: Option<usize>,
        #[serde(default)]
        bypassed: bool,
        params: Option<Map<String, Value>>,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let existing_len = chain_for_target(ctx.project(), target)?.len();

    let slot = build_builtin_slot(&args.effect_id, None, args.bypassed, args.params.as_ref())?;
    let slot_id = slot.id;
    let insert_at = args.index.unwrap_or(existing_len).min(existing_len);

    ctx.history.edit("Add DSP insert", |project| {
        let chain = chain_for_target_mut(project, target)?;
        chain.insert(insert_at, slot);
        Ok(())
    })?;

    let added = chain_for_target(ctx.project(), target)?
        .iter()
        .find(|s| s.id == slot_id)
        .expect("added slot");
    let mut out = slot_summary_json(added);
    out["target"] = json!(target_label(target));
    out["index"] = json!(insert_at);
    Ok(out)
}

fn dsp_insert_update(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
        bypassed: Option<bool>,
        params: Option<Map<String, Value>>,
        move_to_index: Option<usize>,
    }

    let args: Args = parse_args(args)?;
    if args.bypassed.is_none() && args.params.is_none() && args.move_to_index.is_none() {
        return Err(ToolError::InvalidArguments(
            "provide at least one of bypassed, params, or move_to_index".to_string(),
        ));
    }

    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;
    let chain = chain_for_target(ctx.project(), target)?;
    let cur_index = chain
        .iter()
        .position(|s| s.id == slot_id)
        .ok_or_else(|| ToolError::NotFound(format!("effect slot {slot_id}")))?;
    let existing = &chain[cur_index];

    let new_params = if let Some(ref raw_params) = args.params {
        if existing.format != PluginFormat::Builtin {
            return Err(ToolError::Validation(format!(
                "slot {slot_id} is {:?}, not a built-in DSP effect",
                existing.format
            )));
        }
        let effect_id = existing.builtin.as_deref().ok_or_else(|| {
            ToolError::Validation(format!("built-in slot {slot_id} is missing effect id"))
        })?;
        let desc = lookup_builtin_descriptor(effect_id)?;
        Some(resolve_dsp_params(
            desc,
            Some(raw_params),
            Some(&existing.params),
            false,
        )?)
    } else {
        None
    };

    let mut final_index = cur_index;
    ctx.history.edit("Update DSP insert", |project| {
        let chain = chain_for_target_mut(project, target)?;
        let idx = chain
            .iter()
            .position(|s| s.id == slot_id)
            .ok_or(klyntone_core::ProjectError::InvalidEdit("slot missing"))?;

        if let Some(b) = args.bypassed {
            chain[idx].bypassed = b;
        }
        if let Some(p) = new_params {
            chain[idx].params = p;
        }
        if let Some(dest) = args.move_to_index {
            let slot = chain.remove(idx);
            let clamped = dest.min(chain.len());
            chain.insert(clamped, slot);
            final_index = clamped;
        }
        Ok(())
    })?;

    let updated = chain_for_target(ctx.project(), target)?
        .iter()
        .find(|s| s.id == slot_id)
        .expect("updated slot");
    let mut out = slot_summary_json(updated);
    out["target"] = json!(target_label(target));
    out["index"] = json!(final_index);
    Ok(out)
}

fn dsp_insert_remove(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;

    let chain = chain_for_target(ctx.project(), target)?;
    let existing = chain
        .iter()
        .find(|s| s.id == slot_id)
        .ok_or_else(|| ToolError::NotFound(format!("effect slot {slot_id}")))?;
    let name = existing.name.clone();
    let effect_id = existing.builtin.clone();

    ctx.history.edit("Remove DSP insert", |project| {
        let chain = chain_for_target_mut(project, target)?;
        let idx = chain
            .iter()
            .position(|s| s.id == slot_id)
            .ok_or(klyntone_core::ProjectError::InvalidEdit("slot missing"))?;
        chain.remove(idx);
        Ok(())
    })?;

    Ok(json!({
        "removed_slot_id": slot_id.to_string(),
        "target": target_label(target),
        "name": name,
        "effect_id": effect_id,
    }))
}

fn master_chain_json(project: &klyntone_core::Project) -> Value {
    json!({
        "master_gain_db": project.master_gain_db,
        "effects": project.master_effects.iter().map(slot_summary_json).collect::<Vec<_>>(),
    })
}

fn master_chain_get(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {}
    let _: Args = parse_args(args)?;
    Ok(master_chain_json(ctx.project()))
}

fn master_chain_set(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ChainItem {
        slot_id: Option<String>,
        effect_id: String,
        #[serde(default)]
        bypassed: bool,
        params: Option<Map<String, Value>>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        master_gain_db: Option<f32>,
        effects: Option<Vec<ChainItem>>,
    }

    let args: Args = parse_args(args)?;
    if args.master_gain_db.is_none() && args.effects.is_none() {
        return Err(ToolError::InvalidArguments(
            "provide master_gain_db and/or effects".to_string(),
        ));
    }

    let gain_db = args.master_gain_db.map(validate_gain_db).transpose()?;
    let new_chain = if let Some(ref items) = args.effects {
        let mut slots = Vec::with_capacity(items.len());
        for item in items {
            let slot_id = item.slot_id.as_deref().map(parse_slot_id).transpose()?;
            slots.push(build_builtin_slot(
                &item.effect_id,
                slot_id,
                item.bypassed,
                item.params.as_ref(),
            )?);
        }
        Some(slots)
    } else {
        None
    };

    ctx.history.edit("Set master chain", |project| {
        if let Some(g) = gain_db {
            project.master_gain_db = g;
        }
        if let Some(chain) = new_chain {
            project.master_effects = chain;
        }
        Ok(())
    })?;

    Ok(master_chain_json(ctx.project()))
}
