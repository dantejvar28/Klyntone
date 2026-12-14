//! Plugin catalog discovery, slot lifecycle, parameter introspection/editing,
//! and preset tools.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use directories::ProjectDirs;
use klyntone_audio::plugin_instances::{PluginParameterInfo, SharedPlugin, load_for_slot};
use klyntone_audio::plugin_state::load_state_file;
use klyntone_audio::plugin_state_sidecar;
use klyntone_core::{EffectSlot, PluginFormat, PluginSlotId, Project, ProjectError, TrackKind};
use klyntone_dsp::catalog as builtin_dsp_catalog;
use klyntone_plugin::{PluginInfo, PluginPaths, PluginScanner, scan_one};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use walkdir::WalkDir;

use crate::context::ToolContext;
use crate::error::{ToolError, ToolResult};
use crate::helpers::{
    ChannelTarget, ensure_track_exists, parse_args, parse_channel_target, parse_slot_id,
    validate_non_empty_name,
};
use crate::registry::ToolRegistry;
use crate::tools::dsp::{lookup_builtin_descriptor, normalize_param_key, resolve_dsp_params};

const DEFAULT_PLUGIN_TIMEOUT_MS: u64 = 10_000;
const MIN_PLUGIN_TIMEOUT_MS: u64 = 100;
const MAX_PLUGIN_TIMEOUT_MS: u64 = 60_000;
const DEFAULT_CATALOG_LIMIT: usize = 100;
const MAX_CATALOG_LIMIT: usize = 1_000;
const DEFAULT_PARAM_LIMIT: usize = 100;
const MAX_PARAM_LIMIT: usize = 1_000;
const DEFAULT_PRESET_LIMIT: usize = 100;
const MAX_PRESET_LIMIT: usize = 1_000;

/// Slot placement inside a track or the master chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotRole {
    Instrument,
    Effect,
}

impl SlotRole {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Instrument => "instrument",
            Self::Effect => "effect",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct BuiltinPresetFile {
    name: String,
    builtin: String,
    params: BTreeMap<u32, f32>,
}

/// Registers all Phase 3 plugin discovery, slot management, parameter, and
/// preset tools.
pub fn register(registry: &mut ToolRegistry) {
    registry.register_fn(
        "catalog_list_plugins",
        "Scan and list available plugins (VST2, VST3, CLAP, LV2, and installed Klyntone native plugins) with optional filtering by query, format, category, and limit.",
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Case-insensitive substring filter over plugin name, ID, vendor, or path." },
                "format": { "type": "string", "enum": ["vst2", "vst3", "clap", "lv2", "builtin"], "description": "Optional plugin format filter." },
                "category": { "type": "string", "enum": ["instrument", "effect"], "description": "Optional category filter." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Maximum number of results to return (default: 100)." },
                "include_builtin": { "type": "boolean", "description": "Also include built-in klyntone-dsp effects in the results (default: false unless format is 'builtin')." },
                "search_paths": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional list of directories to scan instead of standard OS plugin paths."
                }
            },
            "additionalProperties": false
        }),
        false,
        catalog_list_plugins,
    );

    registry.register_fn(
        "plugin_load",
        "Insert an external or Klyntone native plugin (by plugin_id, name, or path) into a track instrument/effect slot or the master FX chain.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "Target TrackId UUID, or 'master' for the master FX chain." },
                "plugin_id": { "type": "string", "description": "Plugin ID or name from catalog_list_plugins (or built-in DSP ID when format='builtin')." },
                "path": { "type": "string", "description": "Direct filesystem path to a plugin bundle or shared library." },
                "format": { "type": "string", "enum": ["vst2", "vst3", "clap", "lv2", "builtin"], "description": "Optional format disambiguation." },
                "role": { "type": "string", "enum": ["instrument", "effect"], "description": "Slot placement. Defaults to 'instrument' on empty instrument tracks for instrument plugins, otherwise 'effect'." },
                "index": { "type": "integer", "minimum": 0, "description": "Optional insert index for effect slots (defaults to appending)." },
                "bypassed": { "type": "boolean", "description": "Initial bypass state (default: false)." },
                "search_paths": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional custom directories used when resolving plugin_id."
                }
            },
            "required": ["track_id"],
            "additionalProperties": false
        }),
        true,
        plugin_load,
    );

    registry.register_fn(
        "plugin_remove",
        "Remove a plugin slot (instrument or effect insert) from a track or 'master'.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "PluginSlotId UUID." }
            },
            "required": ["track_id", "slot_id"],
            "additionalProperties": false
        }),
        true,
        plugin_remove,
    );

    registry.register_fn(
        "plugin_bypass",
        "Set or toggle bypass on a plugin slot (instrument or effect insert) on a track or 'master'.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "PluginSlotId UUID." },
                "bypassed": { "type": "boolean", "description": "New bypass state. Omit to toggle." }
            },
            "required": ["track_id", "slot_id"],
            "additionalProperties": false
        }),
        true,
        plugin_bypass,
    );

    registry.register_fn(
        "plugin_params_list",
        "List parameters of a plugin slot (instantiating external plugins in headless mode with timeout safety), supporting query filtering and pagination.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "PluginSlotId UUID." },
                "query": { "type": "string", "description": "Optional case-insensitive substring filter over parameter name, ID, or unit." },
                "offset": { "type": "integer", "minimum": 0, "description": "Pagination offset (default: 0)." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Maximum parameters to return (default: 100)." },
                "timeout_ms": { "type": "integer", "minimum": 100, "maximum": 60000, "description": "Headless plugin load timeout in milliseconds (default: 10000)." }
            },
            "required": ["track_id", "slot_id"],
            "additionalProperties": false
        }),
        false,
        plugin_params_list,
    );

    registry.register_fn(
        "plugin_params_set",
        "Update one or more parameters on a plugin slot and persist the updated plugin state in the session for offline rendering.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "PluginSlotId UUID." },
                "params": {
                    "type": "object",
                    "description": "Map of parameter ID (e.g. '1220740924') or parameter name (e.g. 'Master Gain') to numeric value."
                },
                "timeout_ms": { "type": "integer", "minimum": 100, "maximum": 60000, "description": "Headless plugin load timeout in milliseconds (default: 10000)." }
            },
            "required": ["track_id", "slot_id", "params"],
            "additionalProperties": false
        }),
        true,
        plugin_params_set,
    );

    registry.register_fn(
        "plugin_presets_list",
        "List available presets for a plugin slot (Klyntone saved presets, .vstpreset files, and VST3 factory program lists when exposed).",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "PluginSlotId UUID." },
                "query": { "type": "string", "description": "Optional case-insensitive filter over preset name or source." },
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "description": "Maximum presets to return (default: 100)." },
                "preset_dirs": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional additional directories to search for preset files (.bin, .json, .vstpreset)."
                },
                "timeout_ms": { "type": "integer", "minimum": 100, "maximum": 60000, "description": "Headless plugin load timeout in milliseconds (default: 10000)." }
            },
            "required": ["track_id", "slot_id"],
            "additionalProperties": false
        }),
        false,
        plugin_presets_list,
    );

    registry.register_fn(
        "plugin_preset_load",
        "Load a preset into a plugin slot by preset_path, preset_name, or VST3 factory program_index, updating session state for offline rendering.",
        json!({
            "type": "object",
            "properties": {
                "track_id": { "type": "string", "description": "TrackId UUID, or 'master'." },
                "slot_id": { "type": "string", "description": "PluginSlotId UUID." },
                "preset_path": { "type": "string", "description": "Direct path to a .bin (Klyntone state), .vstpreset, or .json preset file." },
                "preset_name": { "type": "string", "description": "Preset name matching an entry from plugin_presets_list." },
                "program_index": { "type": "integer", "minimum": 0, "description": "0-based VST3 factory program index (IUnitInfo)." },
                "unit_id": { "type": "integer", "description": "VST3 IUnitInfo unit ID (default: 0)." },
                "preset_dirs": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional additional preset search directories when resolving preset_name."
                },
                "timeout_ms": { "type": "integer", "minimum": 100, "maximum": 60000, "description": "Headless plugin load timeout in milliseconds (default: 10000)." }
            },
            "required": ["track_id", "slot_id"],
            "additionalProperties": false
        }),
        true,
        plugin_preset_load,
    );
}

pub(crate) fn target_label(target: ChannelTarget) -> String {
    match target {
        ChannelTarget::Master => "master".to_string(),
        ChannelTarget::Track(id) => id.to_string(),
    }
}

pub(crate) fn find_slot(
    project: &Project,
    target: ChannelTarget,
    slot_id: PluginSlotId,
) -> ToolResult<(&EffectSlot, SlotRole, Option<usize>)> {
    match target {
        ChannelTarget::Master => project
            .master_effects
            .iter()
            .enumerate()
            .find(|(_, slot)| slot.id == slot_id)
            .map(|(idx, slot)| (slot, SlotRole::Effect, Some(idx)))
            .ok_or_else(|| ToolError::NotFound(format!("plugin slot {slot_id} on master"))),
        ChannelTarget::Track(track_id) => {
            let track = ensure_track_exists(project, track_id)?;
            if let Some(inst) = &track.instrument
                && inst.id == slot_id
            {
                return Ok((inst, SlotRole::Instrument, None));
            }
            track
                .effects
                .iter()
                .enumerate()
                .find(|(_, slot)| slot.id == slot_id)
                .map(|(idx, slot)| (slot, SlotRole::Effect, Some(idx)))
                .ok_or_else(|| {
                    ToolError::NotFound(format!("plugin slot {slot_id} on track {track_id}"))
                })
        }
    }
}

pub(crate) fn find_slot_mut(
    project: &mut Project,
    target: ChannelTarget,
    slot_id: PluginSlotId,
) -> Result<(&mut EffectSlot, SlotRole), ProjectError> {
    match target {
        ChannelTarget::Master => project
            .master_effects
            .iter_mut()
            .find(|slot| slot.id == slot_id)
            .map(|slot| (slot, SlotRole::Effect))
            .ok_or(ProjectError::InvalidEdit("plugin slot not found on master")),
        ChannelTarget::Track(track_id) => {
            let track = project
                .track_mut(track_id)
                .ok_or(ProjectError::TrackNotFound(track_id))?;
            if let Some(inst) = track.instrument.as_mut()
                && inst.id == slot_id
            {
                return Ok((inst, SlotRole::Instrument));
            }
            track
                .effects
                .iter_mut()
                .find(|slot| slot.id == slot_id)
                .map(|slot| (slot, SlotRole::Effect))
                .ok_or(ProjectError::InvalidEdit("plugin slot not found on track"))
        }
    }
}

fn parse_plugin_format(raw: &str) -> ToolResult<PluginFormat> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "builtin" => Ok(PluginFormat::Builtin),
        "vst2" => Ok(PluginFormat::Vst2),
        "vst3" => Ok(PluginFormat::Vst3),
        "clap" => Ok(PluginFormat::Clap),
        "lv2" => Ok(PluginFormat::Lv2),
        other => Err(ToolError::Validation(format!(
            "unsupported plugin format '{other}'; expected 'vst2', 'vst3', 'clap', 'lv2', or 'builtin'"
        ))),
    }
}

fn parse_category(raw: &str) -> ToolResult<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "instrument" | "instruments" => Ok(true),
        "effect" | "effects" | "fx" => Ok(false),
        other => Err(ToolError::Validation(format!(
            "unsupported category '{other}'; expected 'instrument' or 'effect'"
        ))),
    }
}

fn parse_role(raw: &str) -> ToolResult<SlotRole> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "instrument" => Ok(SlotRole::Instrument),
        "effect" | "fx" => Ok(SlotRole::Effect),
        other => Err(ToolError::Validation(format!(
            "unsupported slot role '{other}'; expected 'instrument' or 'effect'"
        ))),
    }
}

fn format_slug(format: PluginFormat) -> &'static str {
    match format {
        PluginFormat::Builtin => "builtin",
        PluginFormat::Vst2 => "vst2",
        PluginFormat::Vst3 => "vst3",
        PluginFormat::Clap => "clap",
        PluginFormat::Lv2 => "lv2",
    }
}

fn is_klyntone_native_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.starts_with("klyntone ")
        || matches!(
            lower.as_str(),
            "klyntone-orchestra" | "klyntone-noctyra" | "klyntone-fracture" | "klyntone-percussion"
        )
}

fn scanner_from_optional_paths(search_paths: Option<&[String]>) -> ToolResult<PluginScanner> {
    let Some(raw_paths) = search_paths else {
        return Ok(PluginScanner::new());
    };
    let mut dirs = Vec::with_capacity(raw_paths.len());
    for raw in raw_paths {
        let trimmed = validate_non_empty_name(raw, "search_paths")?;
        dirs.push(PathBuf::from(trimmed));
    }
    Ok(PluginScanner::with_paths(PluginPaths {
        vst2: dirs.clone(),
        vst3: dirs.clone(),
        clap: dirs.clone(),
        lv2: dirs,
    }))
}

fn timeout_from_ms(timeout_ms: Option<u64>) -> ToolResult<Duration> {
    let ms = timeout_ms.unwrap_or(DEFAULT_PLUGIN_TIMEOUT_MS);
    if !(MIN_PLUGIN_TIMEOUT_MS..=MAX_PLUGIN_TIMEOUT_MS).contains(&ms) {
        return Err(ToolError::Validation(format!(
            "timeout_ms must be in {MIN_PLUGIN_TIMEOUT_MS}..={MAX_PLUGIN_TIMEOUT_MS}, got {ms}"
        )));
    }
    Ok(Duration::from_millis(ms))
}

fn check_external_slot_supported(slot: &EffectSlot) -> ToolResult<()> {
    match slot.format {
        PluginFormat::Builtin => Err(ToolError::Validation(
            "operation expected an external plugin slot".to_string(),
        )),
        PluginFormat::Clap => Err(ToolError::Validation(
            "CLAP plugin hosting is not yet supported in Klyntone headless/audio engine"
                .to_string(),
        )),
        PluginFormat::Vst2 | PluginFormat::Vst3 | PluginFormat::Lv2 => {
            if !slot.path.exists() {
                return Err(ToolError::NotFound(format!(
                    "plugin binary/bundle not found on disk: {}",
                    slot.path.display()
                )));
            }
            Ok(())
        }
    }
}

pub(crate) fn resolve_slot_initial_state(ctx: &ToolContext, slot: &EffectSlot) -> Option<Vec<u8>> {
    if let Some(data) = ctx.plugin_states.get(&slot.id) {
        return Some(data.clone());
    }
    plugin_state_sidecar(slot, ctx.project_path.as_deref())
        .filter(|path| path.is_file())
        .and_then(|path| match load_state_file(&path) {
            Ok(data) => Some(data),
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "failed to load plugin sidecar state");
                None
            }
        })
}

fn annotate_headless_plugin_error(slot: &EffectSlot, raw: String) -> ToolError {
    let lower = raw.to_ascii_lowercase();
    let display_missing =
        std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none();
    if display_missing
        && (lower.contains("display")
            || lower.contains("x11")
            || lower.contains("wayland")
            || lower.contains("gtk")
            || lower.contains("window")
            || lower.contains("wine"))
    {
        ToolError::Plugin(format!(
            "plugin '{}' failed in headless mode because a graphical display may be required: {raw}",
            slot.name
        ))
    } else {
        ToolError::Plugin(format!("plugin '{}': {raw}", slot.name))
    }
}

/// Runs an operation against an external plugin on a bounded worker thread so
/// hung or crashing plugins cannot freeze or wedge the agent session.
pub(crate) fn run_external_plugin_task<R, F>(
    slot: &EffectSlot,
    initial_state: Option<Vec<u8>>,
    sample_rate: u32,
    timeout: Duration,
    task: F,
) -> ToolResult<R>
where
    R: Send + 'static,
    F: FnOnce(&SharedPlugin, &EffectSlot) -> ToolResult<R> + Send + 'static,
{
    check_external_slot_supported(slot)?;
    let slot_clone = slot.clone();
    let (tx, rx) = mpsc::channel();

    std::thread::Builder::new()
        .name("klyntone-plugin-headless".to_string())
        .spawn(move || {
            let outcome = (|| -> ToolResult<R> {
                let plugin = load_for_slot(
                    slot_clone.id,
                    slot_clone.format,
                    &slot_clone.path,
                    &slot_clone.params,
                    sample_rate.max(1),
                    512,
                    None,
                )
                .map_err(|err| annotate_headless_plugin_error(&slot_clone, err))?;

                if let Some(state) = initial_state {
                    plugin
                        .load_state(&state)
                        .map_err(|err| annotate_headless_plugin_error(&slot_clone, err))?;
                }
                task(&plugin, &slot_clone)
            })();
            let _ = tx.send(outcome);
        })
        .map_err(|err| {
            ToolError::Plugin(format!("failed to spawn headless plugin worker: {err}"))
        })?;

    match rx.recv_timeout(timeout) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(ToolError::Plugin(format!(
            "plugin '{}' timed out after {} ms in headless mode (it may require a display or modal input)",
            slot.name,
            timeout.as_millis()
        ))),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(ToolError::Plugin(format!(
            "plugin '{}' crashed or terminated unexpectedly while running in headless mode",
            slot.name
        ))),
    }
}

pub(crate) fn resolve_external_param_id(
    params: &[PluginParameterInfo],
    key: &str,
) -> ToolResult<PluginParameterInfo> {
    if let Ok(id) = key.trim().parse::<u32>()
        && let Some(param) = params.iter().find(|p| p.id == id)
    {
        return Ok(param.clone());
    }
    let norm = normalize_param_key(key);
    let matches: Vec<&PluginParameterInfo> = params
        .iter()
        .filter(|p| normalize_param_key(&p.name) == norm)
        .collect();
    match matches.len() {
        1 => Ok(matches[0].clone()),
        n if n > 1 => {
            let ids: Vec<String> = matches.iter().map(|p| p.id.to_string()).collect();
            Err(ToolError::Validation(format!(
                "ambiguous parameter name '{key}' matches multiple parameter IDs ({}); pass the numeric ID instead",
                ids.join(", ")
            )))
        }
        _ => Err(ToolError::NotFound(format!(
            "parameter '{key}' not found on plugin"
        ))),
    }
}

fn normalize_lookup_token(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn resolve_external_plugin(
    plugin_id: Option<&str>,
    path: Option<&str>,
    format_filter: Option<PluginFormat>,
    search_paths: Option<&[String]>,
) -> ToolResult<PluginInfo> {
    if let Some(raw_path) = path {
        let trimmed = validate_non_empty_name(raw_path, "path")?;
        let path = Path::new(trimmed);
        if !path.exists() {
            return Err(ToolError::NotFound(format!(
                "plugin path not found: {}",
                path.display()
            )));
        }
        if let Some(info) = scan_one(path) {
            if let Some(expected_fmt) = format_filter
                && info.format != expected_fmt
            {
                return Err(ToolError::Validation(format!(
                    "plugin at '{}' is {:?}, not {:?}",
                    path.display(),
                    info.format,
                    expected_fmt
                )));
            }
            return Ok(info);
        }
        if let Some(fmt) = format_filter {
            let valid_kind = match fmt {
                PluginFormat::Vst3 | PluginFormat::Lv2 => path.is_dir() || path.is_file(),
                PluginFormat::Vst2 | PluginFormat::Clap => path.is_file(),
                PluginFormat::Builtin => false,
            };
            if valid_kind {
                let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Plugin".to_string());
                let is_instrument = is_klyntone_native_name(&name)
                    || matches!(
                        name.to_ascii_lowercase().as_str(),
                        s if s.contains("synth")
                            || s.contains("noctyra")
                            || s.contains("fracture")
                            || s.contains("orchestra")
                            || s.contains("percussion")
                    );
                return Ok(PluginInfo {
                    id: canonical.to_string_lossy().into_owned(),
                    name,
                    vendor: None,
                    format: fmt,
                    path: canonical,
                    is_instrument,
                    has_editor: matches!(fmt, PluginFormat::Vst2 | PluginFormat::Vst3),
                });
            }
        }
        return Err(ToolError::Validation(format!(
            "path '{}' is not a valid plugin bundle/library for this platform",
            path.display()
        )));
    }

    let query = plugin_id
        .map(|s| validate_non_empty_name(s, "plugin_id"))
        .transpose()?
        .ok_or_else(|| ToolError::InvalidArguments("provide 'plugin_id' or 'path'".to_string()))?;

    // Allow passing a direct filesystem path in plugin_id.
    let candidate_path = Path::new(query);
    if candidate_path.exists()
        && let Some(info) = scan_one(candidate_path)
    {
        if let Some(expected_fmt) = format_filter
            && info.format != expected_fmt
        {
            return Err(ToolError::Validation(format!(
                "plugin at '{}' is {:?}, not {:?}",
                candidate_path.display(),
                info.format,
                expected_fmt
            )));
        }
        return Ok(info);
    }

    let scanner = scanner_from_optional_paths(search_paths)?;
    let mut plugins = scanner.scan();
    if let Some(fmt) = format_filter {
        plugins.retain(|p| p.format == fmt);
    }

    // 1. Exact ID match.
    if let Some(exact) = plugins.iter().find(|p| p.id == query) {
        return Ok(exact.clone());
    }

    // 2. Normalized name match (handles e.g. "klyntone-noctyra" -> "Klyntone Noctyra").
    let norm_query = normalize_lookup_token(query);
    let exact_name_matches: Vec<&PluginInfo> = plugins
        .iter()
        .filter(|p| normalize_lookup_token(&p.name) == norm_query)
        .collect();
    if exact_name_matches.len() == 1 {
        return Ok(exact_name_matches[0].clone());
    }
    if exact_name_matches.len() > 1 {
        let options: Vec<String> = exact_name_matches
            .iter()
            .map(|p| format!("{} ({})", p.name, p.id))
            .collect();
        return Err(ToolError::Validation(format!(
            "multiple plugins match '{query}': {}; pass 'format' or exact 'path'/'plugin_id'",
            options.join(", ")
        )));
    }

    // 3. Unique substring match.
    let sub_matches: Vec<&PluginInfo> = plugins
        .iter()
        .filter(|p| {
            normalize_lookup_token(&p.name).contains(&norm_query)
                || p.id
                    .to_ascii_lowercase()
                    .contains(&query.to_ascii_lowercase())
        })
        .collect();
    match sub_matches.len() {
        1 => Ok(sub_matches[0].clone()),
        n if n > 1 => {
            let options: Vec<String> = sub_matches
                .iter()
                .take(8)
                .map(|p| format!("{} [{}] ({})", p.name, format_slug(p.format), p.id))
                .collect();
            Err(ToolError::Validation(format!(
                "multiple plugins match '{query}': {}; disambiguate with exact 'plugin_id', 'path', or 'format'",
                options.join(", ")
            )))
        }
        _ => Err(ToolError::NotFound(format!(
            "plugin '{query}' not found in catalog"
        ))),
    }
}

fn catalog_list_plugins(args: Value, _ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        query: Option<String>,
        format: Option<String>,
        category: Option<String>,
        limit: Option<usize>,
        include_builtin: Option<bool>,
        search_paths: Option<Vec<String>>,
    }

    let args: Args = parse_args(args)?;
    let format_filter = args
        .format
        .as_deref()
        .map(parse_plugin_format)
        .transpose()?;
    let category_filter = args.category.as_deref().map(parse_category).transpose()?;
    let limit = args.limit.unwrap_or(DEFAULT_CATALOG_LIMIT);
    if !(1..=MAX_CATALOG_LIMIT).contains(&limit) {
        return Err(ToolError::Validation(format!(
            "limit must be in 1..={MAX_CATALOG_LIMIT}, got {limit}"
        )));
    }
    let query_lower = args
        .query
        .as_deref()
        .map(|q| q.trim().to_ascii_lowercase())
        .filter(|q| !q.is_empty());

    let mut entries: Vec<Value> = Vec::new();
    let include_external = format_filter != Some(PluginFormat::Builtin);
    if include_external {
        let scanner = scanner_from_optional_paths(args.search_paths.as_deref())?;
        for info in scanner.scan() {
            if let Some(fmt) = format_filter
                && info.format != fmt
            {
                continue;
            }
            if let Some(want_inst) = category_filter
                && info.is_instrument != want_inst
            {
                continue;
            }
            if let Some(ref q) = query_lower {
                let norm_q = normalize_lookup_token(q);
                let hay_name = info.name.to_ascii_lowercase();
                let hay_norm = normalize_lookup_token(&info.name);
                let hay_id = info.id.to_ascii_lowercase();
                let hay_vendor = info.vendor.as_deref().unwrap_or("").to_ascii_lowercase();
                let hay_path = info.path.to_string_lossy().to_ascii_lowercase();
                if !hay_name.contains(q)
                    && !hay_norm.contains(&norm_q)
                    && !hay_id.contains(q)
                    && !hay_vendor.contains(q)
                    && !hay_path.contains(q)
                {
                    continue;
                }
            }
            let native = is_klyntone_native_name(&info.name);
            entries.push(json!({
                "id": info.id,
                "name": info.name,
                "vendor": info.vendor,
                "format": format_slug(info.format),
                "category": if info.is_instrument { "instrument" } else { "effect" },
                "is_instrument": info.is_instrument,
                "has_editor": info.has_editor,
                "is_klyntone_native": native,
                "path": info.path.display().to_string(),
            }));
        }
    }

    let include_builtin =
        args.include_builtin.unwrap_or(false) || format_filter == Some(PluginFormat::Builtin);
    if include_builtin && (format_filter.is_none() || format_filter == Some(PluginFormat::Builtin))
    {
        for desc in builtin_dsp_catalog() {
            if category_filter == Some(true) {
                continue;
            }
            if let Some(ref q) = query_lower {
                let hay_id = desc.id.to_ascii_lowercase();
                let hay_name = desc.name.to_ascii_lowercase();
                if !hay_id.contains(q) && !hay_name.contains(q) {
                    continue;
                }
            }
            entries.push(json!({
                "id": desc.id,
                "name": desc.name,
                "vendor": "Klyntone",
                "format": "builtin",
                "category": "effect",
                "is_instrument": false,
                "has_editor": false,
                "is_klyntone_native": true,
                "path": null,
            }));
        }
    }

    let total_matched = entries.len();
    entries.truncate(limit);

    Ok(json!({
        "total_matched": total_matched,
        "returned": entries.len(),
        "limit": limit,
        "plugins": entries,
    }))
}

fn plugin_load(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        plugin_id: Option<String>,
        path: Option<String>,
        format: Option<String>,
        role: Option<String>,
        index: Option<usize>,
        #[serde(default)]
        bypassed: bool,
        search_paths: Option<Vec<String>>,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let format_filter = args
        .format
        .as_deref()
        .map(parse_plugin_format)
        .transpose()?;
    let requested_role = args.role.as_deref().map(parse_role).transpose()?;

    if let ChannelTarget::Track(track_id) = target {
        let track = ensure_track_exists(ctx.project(), track_id)?;
        if requested_role == Some(SlotRole::Instrument) && track.kind != TrackKind::Instrument {
            return Err(ToolError::Validation(format!(
                "track {track_id} is {:?}, not an instrument track",
                track.kind
            )));
        }
    } else if requested_role == Some(SlotRole::Instrument) {
        return Err(ToolError::Validation(
            "cannot load an instrument plugin onto 'master'".to_string(),
        ));
    }

    if format_filter == Some(PluginFormat::Builtin) {
        let id = args
            .plugin_id
            .as_deref()
            .map(|s| validate_non_empty_name(s, "plugin_id"))
            .transpose()?
            .ok_or_else(|| {
                ToolError::InvalidArguments(
                    "plugin_id is required when format is 'builtin'".to_string(),
                )
            })?;
        let desc = lookup_builtin_descriptor(id)?;
        let mut params = BTreeMap::new();
        for p in desc.params {
            params.insert(p.id, p.default);
        }
        let slot = EffectSlot {
            id: PluginSlotId::new(),
            name: desc.name.to_string(),
            format: PluginFormat::Builtin,
            path: PathBuf::new(),
            bypassed: args.bypassed,
            state_path: None,
            builtin: Some(desc.id.to_string()),
            params,
        };
        let slot_id = slot.id;
        let insert_at = match target {
            ChannelTarget::Master => args
                .index
                .unwrap_or(ctx.project().master_effects.len())
                .min(ctx.project().master_effects.len()),
            ChannelTarget::Track(track_id) => {
                let len = ensure_track_exists(ctx.project(), track_id)?.effects.len();
                args.index.unwrap_or(len).min(len)
            }
        };
        ctx.history.edit("Load built-in plugin", |project| {
            match target {
                ChannelTarget::Master => project.master_effects.insert(insert_at, slot),
                ChannelTarget::Track(track_id) => {
                    let track = project
                        .track_mut(track_id)
                        .ok_or(ProjectError::TrackNotFound(track_id))?;
                    track.effects.insert(insert_at, slot);
                }
            }
            Ok(())
        })?;
        return Ok(json!({
            "slot_id": slot_id.to_string(),
            "target": target_label(target),
            "role": "effect",
            "index": insert_at,
            "name": desc.name,
            "format": "builtin",
            "effect_id": desc.id,
            "bypassed": args.bypassed,
            "is_instrument": false,
        }));
    }

    let info = resolve_external_plugin(
        args.plugin_id.as_deref(),
        args.path.as_deref(),
        format_filter,
        args.search_paths.as_deref(),
    )?;

    if info.format == PluginFormat::Clap {
        return Err(ToolError::Validation(
            "CLAP plugins are discovered in the catalog, but audio hosting/rendering for CLAP is not yet supported in Klyntone; use VST3, VST2, LV2, or builtin".to_string(),
        ));
    }

    let resolved_role = match requested_role {
        Some(role) => role,
        None => match target {
            ChannelTarget::Master => SlotRole::Effect,
            ChannelTarget::Track(track_id) => {
                let track = ensure_track_exists(ctx.project(), track_id)?;
                if track.kind == TrackKind::Instrument
                    && info.is_instrument
                    && track.instrument.is_none()
                {
                    SlotRole::Instrument
                } else {
                    SlotRole::Effect
                }
            }
        },
    };

    if resolved_role == SlotRole::Instrument && args.index.is_some() {
        return Err(ToolError::InvalidArguments(
            "index cannot be specified when loading an instrument slot".to_string(),
        ));
    }

    let slot = EffectSlot {
        id: PluginSlotId::new(),
        name: info.name.clone(),
        format: info.format,
        path: info.path.clone(),
        bypassed: args.bypassed,
        state_path: None,
        builtin: None,
        params: BTreeMap::new(),
    };
    let slot_id = slot.id;
    let mut final_index: Option<usize> = None;

    ctx.history.edit("Load plugin", |project| {
        match (target, resolved_role) {
            (ChannelTarget::Master, SlotRole::Effect) => {
                let idx = args
                    .index
                    .unwrap_or(project.master_effects.len())
                    .min(project.master_effects.len());
                project.master_effects.insert(idx, slot);
                final_index = Some(idx);
            }
            (ChannelTarget::Track(track_id), SlotRole::Instrument) => {
                let track = project
                    .track_mut(track_id)
                    .ok_or(ProjectError::TrackNotFound(track_id))?;
                track.instrument = Some(slot);
            }
            (ChannelTarget::Track(track_id), SlotRole::Effect) => {
                let track = project
                    .track_mut(track_id)
                    .ok_or(ProjectError::TrackNotFound(track_id))?;
                let idx = args
                    .index
                    .unwrap_or(track.effects.len())
                    .min(track.effects.len());
                track.effects.insert(idx, slot);
                final_index = Some(idx);
            }
            (ChannelTarget::Master, SlotRole::Instrument) => {
                return Err(ProjectError::InvalidEdit(
                    "master bus cannot host an instrument",
                ));
            }
        }
        Ok(())
    })?;

    Ok(json!({
        "slot_id": slot_id.to_string(),
        "target": target_label(target),
        "role": resolved_role.as_str(),
        "index": final_index,
        "name": info.name,
        "format": format_slug(info.format),
        "path": info.path.display().to_string(),
        "bypassed": args.bypassed,
        "is_instrument": info.is_instrument,
    }))
}

fn plugin_remove(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;

    let (existing, role, _) = find_slot(ctx.project(), target, slot_id)?;
    let name = existing.name.clone();
    let format = format_slug(existing.format);

    ctx.history.edit("Remove plugin", |project| {
        match target {
            ChannelTarget::Master => {
                let idx = project
                    .master_effects
                    .iter()
                    .position(|s| s.id == slot_id)
                    .ok_or(ProjectError::InvalidEdit("plugin slot missing"))?;
                project.master_effects.remove(idx);
            }
            ChannelTarget::Track(track_id) => {
                let track = project
                    .track_mut(track_id)
                    .ok_or(ProjectError::TrackNotFound(track_id))?;
                if track.instrument.as_ref().is_some_and(|s| s.id == slot_id) {
                    track.instrument = None;
                } else {
                    let idx = track
                        .effects
                        .iter()
                        .position(|s| s.id == slot_id)
                        .ok_or(ProjectError::InvalidEdit("plugin slot missing"))?;
                    track.effects.remove(idx);
                }
            }
        }
        Ok(())
    })?;

    Ok(json!({
        "removed_slot_id": slot_id.to_string(),
        "target": target_label(target),
        "role": role.as_str(),
        "name": name,
        "format": format,
    }))
}

fn plugin_bypass(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
        bypassed: Option<bool>,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;

    let (existing, role, _) = find_slot(ctx.project(), target, slot_id)?;
    let next_bypassed = args.bypassed.unwrap_or(!existing.bypassed);

    ctx.history.edit("Bypass plugin", |project| {
        let (slot, _) = find_slot_mut(project, target, slot_id)?;
        slot.bypassed = next_bypassed;
        Ok(())
    })?;

    let (updated, _, _) = find_slot(ctx.project(), target, slot_id)?;
    Ok(json!({
        "slot_id": slot_id.to_string(),
        "target": target_label(target),
        "role": role.as_str(),
        "name": updated.name,
        "format": format_slug(updated.format),
        "bypassed": updated.bypassed,
    }))
}

fn plugin_params_list(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
        query: Option<String>,
        offset: Option<usize>,
        limit: Option<usize>,
        timeout_ms: Option<u64>,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;
    let offset = args.offset.unwrap_or(0);
    let limit = args.limit.unwrap_or(DEFAULT_PARAM_LIMIT);
    if !(1..=MAX_PARAM_LIMIT).contains(&limit) {
        return Err(ToolError::Validation(format!(
            "limit must be in 1..={MAX_PARAM_LIMIT}, got {limit}"
        )));
    }
    let timeout = timeout_from_ms(args.timeout_ms)?;
    let query_lower = args
        .query
        .as_deref()
        .map(|q| q.trim().to_ascii_lowercase())
        .filter(|q| !q.is_empty());

    let (slot, role, _) = find_slot(ctx.project(), target, slot_id)?;
    let slot_name = slot.name.clone();
    let slot_format = slot.format;

    if slot.format == PluginFormat::Builtin {
        let effect_id = slot.builtin.as_deref().ok_or_else(|| {
            ToolError::Validation(format!("built-in slot {slot_id} is missing effect id"))
        })?;
        let desc = lookup_builtin_descriptor(effect_id)?;
        let mut items: Vec<Value> = desc
            .params
            .iter()
            .filter(|p| match query_lower {
                Some(ref q) => {
                    p.name.to_ascii_lowercase().contains(q)
                        || p.id.to_string().contains(q)
                        || p.unit.to_ascii_lowercase().contains(q)
                }
                None => true,
            })
            .map(|p| {
                let val = slot.params.get(&p.id).copied().unwrap_or(p.default);
                json!({
                    "id": p.id,
                    "name": p.name,
                    "unit": p.unit,
                    "min": p.min,
                    "max": p.max,
                    "default": p.default,
                    "value": val,
                    "formatted_value": if p.unit.is_empty() {
                        format!("{val:.3}")
                    } else {
                        format!("{val:.3} {}", p.unit)
                    },
                })
            })
            .collect();
        let total_params = desc.params.len();
        let filtered_params = items.len();
        let page: Vec<Value> = items.drain(..).skip(offset).take(limit).collect();
        let has_more = offset.saturating_add(page.len()) < filtered_params;
        Ok(json!({
            "slot_id": slot_id.to_string(),
            "target": target_label(target),
            "role": role.as_str(),
            "name": slot_name,
            "format": format_slug(slot_format),
            "total_params": total_params,
            "filtered_params": filtered_params,
            "offset": offset,
            "limit": limit,
            "has_more": has_more,
            "params": page,
        }))
    } else {
        let slot_owned = slot.clone();
        let initial_state = resolve_slot_initial_state(ctx, &slot_owned);
        let sample_rate = ctx.project().sample_rate;
        let q_clone = query_lower.clone();

        let (total_params, filtered_params, page) = run_external_plugin_task(
            &slot_owned,
            initial_state,
            sample_rate,
            timeout,
            move |plugin, _| {
                let raw_params = plugin.parameters();
                let total_params = raw_params.len();
                let filtered: Vec<PluginParameterInfo> = raw_params
                    .into_iter()
                    .filter(|p| match q_clone {
                        Some(ref q) => {
                            p.name.to_ascii_lowercase().contains(q)
                                || p.id.to_string().contains(q)
                                || p.unit.to_ascii_lowercase().contains(q)
                        }
                        None => true,
                    })
                    .collect();
                let filtered_params = filtered.len();
                let slice: Vec<PluginParameterInfo> =
                    filtered.into_iter().skip(offset).take(limit).collect();

                let mut out = Vec::with_capacity(slice.len());
                for p in slice {
                    let formatted_value = match plugin {
                        SharedPlugin::Vst3(vst3) => {
                            vst3.lock().format_parameter(p.id, f64::from(p.value)).ok()
                        }
                        _ => None,
                    };
                    out.push(json!({
                        "id": p.id,
                        "name": p.name,
                        "unit": p.unit,
                        "min": p.min,
                        "max": p.max,
                        "default": p.default,
                        "value": p.value,
                        "formatted_value": formatted_value,
                    }));
                }
                Ok((total_params, filtered_params, out))
            },
        )?;

        let has_more = offset.saturating_add(page.len()) < filtered_params;
        Ok(json!({
            "slot_id": slot_id.to_string(),
            "target": target_label(target),
            "role": role.as_str(),
            "name": slot_name,
            "format": format_slug(slot_format),
            "total_params": total_params,
            "filtered_params": filtered_params,
            "offset": offset,
            "limit": limit,
            "has_more": has_more,
            "params": page,
        }))
    }
}

fn plugin_params_set(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
        params: Map<String, Value>,
        timeout_ms: Option<u64>,
    }

    let args: Args = parse_args(args)?;
    if args.params.is_empty() {
        return Err(ToolError::InvalidArguments(
            "params must contain at least one parameter update".to_string(),
        ));
    }
    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;
    let timeout = timeout_from_ms(args.timeout_ms)?;

    let (slot, role, _) = find_slot(ctx.project(), target, slot_id)?;
    let slot_name = slot.name.clone();
    let slot_format = slot.format;

    if slot.format == PluginFormat::Builtin {
        let effect_id = slot.builtin.as_deref().ok_or_else(|| {
            ToolError::Validation(format!("built-in slot {slot_id} is missing effect id"))
        })?;
        let desc = lookup_builtin_descriptor(effect_id)?;
        let merged = resolve_dsp_params(desc, Some(&args.params), Some(&slot.params), false)?;
        let updated_keys: Vec<u32> = args
            .params
            .keys()
            .filter_map(|k| {
                if let Ok(id) = k.trim().parse::<u32>() {
                    Some(id)
                } else {
                    let norm = normalize_param_key(k);
                    desc.params
                        .iter()
                        .find(|p| normalize_param_key(p.name) == norm)
                        .map(|p| p.id)
                }
            })
            .collect();

        ctx.history.edit("Set plugin parameters", |project| {
            let (slot_mut, _) = find_slot_mut(project, target, slot_id)?;
            slot_mut.params = merged;
            Ok(())
        })?;

        let (updated_slot, _, _) = find_slot(ctx.project(), target, slot_id)?;
        let updated_json: Vec<Value> = updated_keys
            .into_iter()
            .filter_map(|id| {
                let p = desc.params.iter().find(|p| p.id == id)?;
                let val = updated_slot.params.get(&id).copied().unwrap_or(p.default);
                Some(json!({
                    "id": p.id,
                    "name": p.name,
                    "value": val,
                    "unit": p.unit,
                }))
            })
            .collect();

        return Ok(json!({
            "slot_id": slot_id.to_string(),
            "target": target_label(target),
            "role": role.as_str(),
            "name": slot_name,
            "format": format_slug(slot_format),
            "state_saved": false,
            "updated": updated_json,
        }));
    }

    let slot_owned = slot.clone();
    let initial_state = resolve_slot_initial_state(ctx, &slot_owned);
    let sample_rate = ctx.project().sample_rate;
    let raw_updates = args.params;

    let (updated_pairs, updated_json, saved_state) = run_external_plugin_task(
        &slot_owned,
        initial_state,
        sample_rate,
        timeout,
        move |plugin, slot_ref| {
            let catalog_params = plugin.parameters();
            let mut resolved = Vec::with_capacity(raw_updates.len());
            for (key, val) in &raw_updates {
                let info = resolve_external_param_id(&catalog_params, key)?;
                let num = val.as_f64().ok_or_else(|| {
                    ToolError::InvalidArguments(format!(
                        "parameter '{}' ({}) must be a number",
                        info.name, info.id
                    ))
                })? as f32;
                if !num.is_finite() {
                    return Err(ToolError::Validation(format!(
                        "parameter '{}' ({}) must be finite, got {num}",
                        info.name, info.id
                    )));
                }
                if info.min < info.max && (num < info.min || num > info.max) {
                    return Err(ToolError::Validation(format!(
                        "parameter '{}' ({}) must be in {}..={}, got {num}",
                        info.name, info.id, info.min, info.max
                    )));
                }
                resolved.push((info, num));
            }

            for (info, num) in &resolved {
                plugin
                    .set_parameter(info.id, *num)
                    .map_err(|err| annotate_headless_plugin_error(slot_ref, err))?;
            }
            plugin.flush_parameter_changes(sample_rate);

            let after = plugin.parameters();
            let mut pairs = Vec::with_capacity(resolved.len());
            let mut out = Vec::with_capacity(resolved.len());
            for (info, requested) in resolved {
                let actual = after
                    .iter()
                    .find(|p| p.id == info.id)
                    .map(|p| p.value)
                    .unwrap_or(requested);
                let formatted = match plugin {
                    SharedPlugin::Vst3(vst3) => vst3
                        .lock()
                        .format_parameter(info.id, f64::from(actual))
                        .ok(),
                    _ => None,
                };
                pairs.push((info.id, actual));
                out.push(json!({
                    "id": info.id,
                    "name": info.name,
                    "value": actual,
                    "formatted_value": formatted,
                }));
            }

            let state_blob = plugin.save_state().ok();
            Ok((pairs, out, state_blob))
        },
    )?;

    let state_saved = saved_state.is_some();
    if let Some(blob) = saved_state {
        ctx.plugin_states.insert(slot_id, blob);
    }

    ctx.history.edit("Set plugin parameters", |project| {
        let (slot_mut, _) = find_slot_mut(project, target, slot_id)?;
        for (id, val) in updated_pairs {
            slot_mut.params.insert(id, val);
        }
        Ok(())
    })?;

    Ok(json!({
        "slot_id": slot_id.to_string(),
        "target": target_label(target),
        "role": role.as_str(),
        "name": slot_name,
        "format": format_slug(slot_format),
        "state_saved": state_saved,
        "updated": updated_json,
    }))
}

fn sanitize_preset_dir_component(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn klyntone_preset_directory(slot: &EffectSlot) -> PathBuf {
    let base = ProjectDirs::from("org", "klyntone", "Klyntone")
        .map(|dirs| dirs.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".klyntone"));
    base.join("presets")
        .join(format_slug(slot.format))
        .join(sanitize_preset_dir_component(&slot.name))
}

fn standard_vst3_preset_dirs(slot: &EffectSlot) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if slot.format != PluginFormat::Vst3 {
        return dirs;
    }
    if slot.path.is_dir() {
        let bundle_presets = slot.path.join("Contents").join("Resources").join("Presets");
        if bundle_presets.is_dir() {
            dirs.push(bundle_presets);
        }
    }
    if let Some(base) = directories::BaseDirs::new() {
        let home = base.home_dir();
        let user_vst3_presets = home.join(".vst3").join("presets");
        if user_vst3_presets.is_dir() {
            dirs.push(user_vst3_presets);
        }
        let docs_presets = home.join("Documents").join("VST3 Presets");
        if docs_presets.is_dir() {
            dirs.push(docs_presets);
        }
    }
    let sys_vst3_presets = PathBuf::from("/usr/share/vst3/presets");
    if sys_vst3_presets.is_dir() {
        dirs.push(sys_vst3_presets);
    }
    dirs
}

#[derive(Debug, Clone)]
struct DiscoveredPreset {
    name: String,
    source: &'static str,
    path: Option<PathBuf>,
    unit_id: Option<i32>,
    unit_name: Option<String>,
    program_index: Option<i32>,
}

fn collect_file_presets(
    slot: &EffectSlot,
    extra_dirs: Option<&[String]>,
) -> ToolResult<Vec<DiscoveredPreset>> {
    let mut dirs = vec![klyntone_preset_directory(slot)];
    dirs.extend(standard_vst3_preset_dirs(slot));
    if let Some(raw_dirs) = extra_dirs {
        for raw in raw_dirs {
            let trimmed = validate_non_empty_name(raw, "preset_dirs")?;
            dirs.push(PathBuf::from(trimmed));
        }
    }

    let mut seen_paths = HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path().to_path_buf();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase);
            let allowed = match slot.format {
                PluginFormat::Builtin => ext.as_deref() == Some("json"),
                PluginFormat::Vst3 => {
                    matches!(ext.as_deref(), Some("bin" | "vstpreset" | "json"))
                }
                PluginFormat::Vst2 | PluginFormat::Lv2 | PluginFormat::Clap => {
                    ext.as_deref() == Some("bin")
                }
            };
            if !allowed || !seen_paths.insert(path.clone()) {
                continue;
            }
            if slot.format == PluginFormat::Builtin
                && let Ok(bytes) = std::fs::read(&path)
                && let Ok(parsed) = serde_json::from_slice::<BuiltinPresetFile>(&bytes)
                && slot.builtin.as_deref() != Some(parsed.builtin.as_str())
            {
                continue;
            }
            let source = match ext.as_deref() {
                Some("vstpreset") => "vstpreset",
                _ => "klyntone_user",
            };
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            out.push(DiscoveredPreset {
                name,
                source,
                path: Some(path),
                unit_id: None,
                unit_name: None,
                program_index: None,
            });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
}

fn collect_all_presets(
    ctx: &ToolContext,
    slot: &EffectSlot,
    extra_dirs: Option<&[String]>,
    timeout: Duration,
) -> ToolResult<Vec<DiscoveredPreset>> {
    let mut presets = collect_file_presets(slot, extra_dirs)?;

    if slot.format != PluginFormat::Builtin {
        check_external_slot_supported(slot)?;
    }

    if slot.format == PluginFormat::Vst3 {
        let slot_owned = slot.clone();
        let initial_state = resolve_slot_initial_state(ctx, &slot_owned);
        let sample_rate = ctx.project().sample_rate;
        let units_res = run_external_plugin_task(
            &slot_owned,
            initial_state,
            sample_rate,
            timeout,
            move |plugin, _| match plugin {
                SharedPlugin::Vst3(vst3) => {
                    let units = vst3.lock().get_units().unwrap_or_default();
                    Ok(units)
                }
                _ => Ok(Vec::new()),
            },
        )?;

        for unit in units_res {
            for (idx, prog_name) in unit.programs.into_iter().enumerate() {
                presets.push(DiscoveredPreset {
                    name: prog_name,
                    source: "factory",
                    path: None,
                    unit_id: Some(unit.id),
                    unit_name: Some(unit.name.clone()),
                    program_index: Some(idx as i32),
                });
            }
        }
    }

    Ok(presets)
}

fn plugin_presets_list(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
        query: Option<String>,
        limit: Option<usize>,
        preset_dirs: Option<Vec<String>>,
        timeout_ms: Option<u64>,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;
    let limit = args.limit.unwrap_or(DEFAULT_PRESET_LIMIT);
    if !(1..=MAX_PRESET_LIMIT).contains(&limit) {
        return Err(ToolError::Validation(format!(
            "limit must be in 1..={MAX_PRESET_LIMIT}, got {limit}"
        )));
    }
    let timeout = timeout_from_ms(args.timeout_ms)?;
    let query_lower = args
        .query
        .as_deref()
        .map(|q| q.trim().to_ascii_lowercase())
        .filter(|q| !q.is_empty());

    let (slot, role, _) = find_slot(ctx.project(), target, slot_id)?;
    let slot_owned = slot.clone();
    let presets = collect_all_presets(ctx, &slot_owned, args.preset_dirs.as_deref(), timeout)?;

    let mut filtered: Vec<Value> = presets
        .into_iter()
        .filter(|p| match query_lower {
            Some(ref q) => {
                p.name.to_ascii_lowercase().contains(q)
                    || p.source.contains(q)
                    || p.unit_name
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(q)
            }
            None => true,
        })
        .map(|p| {
            json!({
                "name": p.name,
                "source": p.source,
                "path": p.path.as_ref().map(|path| path.display().to_string()),
                "unit_id": p.unit_id,
                "unit_name": p.unit_name,
                "program_index": p.program_index,
            })
        })
        .collect();

    let total_presets = filtered.len();
    filtered.truncate(limit);

    Ok(json!({
        "slot_id": slot_id.to_string(),
        "target": target_label(target),
        "role": role.as_str(),
        "name": slot_owned.name,
        "format": format_slug(slot_owned.format),
        "total_presets": total_presets,
        "returned": filtered.len(),
        "presets": filtered,
    }))
}

fn plugin_preset_load(args: Value, ctx: &mut ToolContext) -> ToolResult<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Args {
        track_id: String,
        slot_id: String,
        preset_path: Option<String>,
        preset_name: Option<String>,
        program_index: Option<i32>,
        unit_id: Option<i32>,
        preset_dirs: Option<Vec<String>>,
        timeout_ms: Option<u64>,
    }

    let args: Args = parse_args(args)?;
    let target = parse_channel_target(&args.track_id)?;
    let slot_id = parse_slot_id(&args.slot_id)?;
    let timeout = timeout_from_ms(args.timeout_ms)?;

    let selector_count = usize::from(args.preset_path.is_some())
        + usize::from(args.preset_name.is_some())
        + usize::from(args.program_index.is_some());
    if selector_count == 0 {
        return Err(ToolError::InvalidArguments(
            "provide one of 'preset_path', 'preset_name', or 'program_index'".to_string(),
        ));
    }
    if selector_count > 1
        && !(args.program_index.is_some()
            && args.preset_name.is_none()
            && args.preset_path.is_none())
    {
        return Err(ToolError::InvalidArguments(
            "specify only one of 'preset_path', 'preset_name', or 'program_index'".to_string(),
        ));
    }

    let (slot, role, _) = find_slot(ctx.project(), target, slot_id)?;
    let slot_owned = slot.clone();

    // Resolve target preset into either a file path or a VST3 (unit_id, program_index).
    enum PresetSource {
        File(PathBuf, String),
        FactoryProgram {
            unit_id: i32,
            program_index: i32,
            name: String,
        },
    }

    let chosen = if let Some(ref raw_path) = args.preset_path {
        let trimmed = validate_non_empty_name(raw_path, "preset_path")?;
        let path = PathBuf::from(trimmed);
        if !path.is_file() {
            return Err(ToolError::NotFound(format!(
                "preset file not found: {}",
                path.display()
            )));
        }
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        PresetSource::File(path, name)
    } else if let Some(prog_idx) = args.program_index {
        if slot_owned.format != PluginFormat::Vst3 {
            return Err(ToolError::Validation(
                "program_index is only supported for VST3 plugins".to_string(),
            ));
        }
        if prog_idx < 0 {
            return Err(ToolError::Validation(format!(
                "program_index must be >= 0, got {prog_idx}"
            )));
        }
        let unit_id = args.unit_id.unwrap_or(0);
        PresetSource::FactoryProgram {
            unit_id,
            program_index: prog_idx,
            name: format!("Program {prog_idx}"),
        }
    } else {
        let wanted_name =
            validate_non_empty_name(args.preset_name.as_deref().expect("checked"), "preset_name")?;
        let presets = collect_all_presets(ctx, &slot_owned, args.preset_dirs.as_deref(), timeout)?;
        let wanted_lower = wanted_name.to_ascii_lowercase();
        let matched = presets
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(wanted_name))
            .or_else(|| {
                presets
                    .iter()
                    .find(|p| p.name.to_ascii_lowercase().contains(&wanted_lower))
            })
            .ok_or_else(|| ToolError::NotFound(format!("preset '{wanted_name}' not found")))?;
        if let Some(ref path) = matched.path {
            PresetSource::File(path.clone(), matched.name.clone())
        } else if let (Some(unit_id), Some(program_index)) =
            (matched.unit_id, matched.program_index)
        {
            PresetSource::FactoryProgram {
                unit_id,
                program_index,
                name: matched.name.clone(),
            }
        } else {
            return Err(ToolError::Plugin(format!(
                "preset '{}' has neither path nor program index",
                matched.name
            )));
        }
    };

    if slot_owned.format == PluginFormat::Builtin {
        let PresetSource::File(path, preset_name) = chosen else {
            return Err(ToolError::Validation(
                "built-in DSP effects only support JSON preset files".to_string(),
            ));
        };
        let bytes = std::fs::read(&path)?;
        let preset: BuiltinPresetFile = serde_json::from_slice(&bytes)?;
        let effect_id = slot_owned.builtin.as_deref().ok_or_else(|| {
            ToolError::Validation(format!("built-in slot {slot_id} is missing effect id"))
        })?;
        if preset.builtin != effect_id {
            return Err(ToolError::Validation(format!(
                "preset '{}' belongs to built-in effect '{}', not '{}'",
                preset.name, preset.builtin, effect_id
            )));
        }
        let desc = lookup_builtin_descriptor(effect_id)?;
        let mut validated = BTreeMap::new();
        for p in desc.params {
            let val = preset
                .params
                .get(&p.id)
                .copied()
                .unwrap_or(p.default)
                .clamp(p.min, p.max);
            validated.insert(p.id, val);
        }

        ctx.history.edit("Load plugin preset", |project| {
            let (slot_mut, _) = find_slot_mut(project, target, slot_id)?;
            slot_mut.params = validated;
            Ok(())
        })?;

        return Ok(json!({
            "slot_id": slot_id.to_string(),
            "target": target_label(target),
            "role": role.as_str(),
            "name": slot_owned.name,
            "format": "builtin",
            "loaded_preset": if preset.name.is_empty() { preset_name } else { preset.name },
            "state_saved": false,
        }));
    }

    let initial_state = resolve_slot_initial_state(ctx, &slot_owned);
    let sample_rate = ctx.project().sample_rate;
    let slot_for_task = slot_owned.clone();

    let (loaded_name, synced_params, saved_blob) = match chosen {
        PresetSource::File(path, preset_name) => {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let path_for_task = path.clone();
            let (params, state_blob) = run_external_plugin_task(
                &slot_for_task,
                initial_state,
                sample_rate,
                timeout,
                move |plugin, slot_ref| {
                    match ext.as_str() {
                        "bin" => {
                            let data =
                                load_state_file(&path_for_task).map_err(ToolError::Plugin)?;
                            plugin
                                .load_state(&data)
                                .map_err(|err| annotate_headless_plugin_error(slot_ref, err))?;
                        }
                        "vstpreset" => {
                            let SharedPlugin::Vst3(vst3) = plugin else {
                                return Err(ToolError::Validation(
                                    ".vstpreset files are only supported for VST3 plugins"
                                        .to_string(),
                                ));
                            };
                            vst3.lock().load_vstpreset(&path_for_task).map_err(|err| {
                                annotate_headless_plugin_error(slot_ref, err.to_string())
                            })?;
                        }
                        "json" => {
                            let SharedPlugin::Vst3(vst3) = plugin else {
                                return Err(ToolError::Validation(
                                    "JSON PluginPreset files are only supported for VST3 or built-in plugins".to_string(),
                                ));
                            };
                            vst3.lock().load_preset(&path_for_task).map_err(|err| {
                                annotate_headless_plugin_error(slot_ref, err.to_string())
                            })?;
                        }
                        other => {
                            return Err(ToolError::Validation(format!(
                                "unsupported preset file extension '.{other}'"
                            )));
                        }
                    }

                    let params: BTreeMap<u32, f32> = plugin
                        .parameters()
                        .into_iter()
                        .map(|p| (p.id, p.value))
                        .collect();
                    let blob = plugin
                        .save_state()
                        .map_err(|err| annotate_headless_plugin_error(slot_ref, err))?;
                    Ok((params, blob))
                },
            )?;
            (preset_name, params, state_blob)
        }
        PresetSource::FactoryProgram {
            unit_id,
            program_index,
            name,
        } => {
            let (resolved_name, params, state_blob) = run_external_plugin_task(
                &slot_for_task,
                initial_state,
                sample_rate,
                timeout,
                move |plugin, slot_ref| {
                    let SharedPlugin::Vst3(vst3) = plugin else {
                        return Err(ToolError::Validation(
                            "factory program selection is only supported for VST3 plugins"
                                .to_string(),
                        ));
                    };
                    let mut guard = vst3.lock();
                    let units = guard.get_units().unwrap_or_default();
                    let program_name = units
                        .iter()
                        .find(|u| u.id == unit_id)
                        .and_then(|u| u.programs.get(program_index as usize))
                        .cloned()
                        .unwrap_or(name);
                    guard
                        .select_program(unit_id, program_index)
                        .map_err(|err| annotate_headless_plugin_error(slot_ref, err.to_string()))?;
                    drop(guard);

                    let params: BTreeMap<u32, f32> = plugin
                        .parameters()
                        .into_iter()
                        .map(|p| (p.id, p.value))
                        .collect();
                    let blob = plugin
                        .save_state()
                        .map_err(|err| annotate_headless_plugin_error(slot_ref, err))?;
                    Ok((program_name, params, blob))
                },
            )?;
            (resolved_name, params, state_blob)
        }
    };

    ctx.plugin_states.insert(slot_id, saved_blob);
    ctx.history.edit("Load plugin preset", |project| {
        let (slot_mut, _) = find_slot_mut(project, target, slot_id)?;
        slot_mut.params = synced_params;
        Ok(())
    })?;

    Ok(json!({
        "slot_id": slot_id.to_string(),
        "target": target_label(target),
        "role": role.as_str(),
        "name": slot_owned.name,
        "format": format_slug(slot_owned.format),
        "loaded_preset": loaded_name,
        "state_saved": true,
    }))
}
