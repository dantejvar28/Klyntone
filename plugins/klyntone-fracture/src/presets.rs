//! Preset schema, tolerant loader and the embedded read-only factory bank.
//!
//! WP1 defined the schema v1, `PresetBank`/`Preset`, the tolerant parser and the
//! native-value application path by `ParamPtr`. The v2 identity bank
//! (`presets/presets.json`: `Init` + 10 original presets, 144 native IDs each)
//! adds `identity_version`, the category list, a `OnceLock` cache and the
//! duplicate-name/macro checks. Schema v1 remains readable for compatibility.
//!
//! Presets store native values, never audio files. `presets/validate.py` rejects
//! WAV/SFZ/SF2 assets in the preset directory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use nice_plug::params::internals::ParamPtr;
use nice_plug::prelude::ParamSetter;
use serde::Deserialize;

/// Stable preset schema identifier.
pub const PRESET_SCHEMA: &str = "klyntone.fracture.presets";
/// Current preset schema version.
pub const PRESET_VERSION: u32 = 2;
/// Embedded factory bank, generated from preset spec §3 and validated by WP12.
pub const EMBEDDED_BANK: &str = include_str!("../presets/presets.json");
/// The eight factory categories, in schema order (preset spec §1.3).
pub const CATEGORY_NAMES: [&str; 8] = [
    "Impact", "Drone", "Pulse", "Glass", "Noir", "Cosmic", "Collapse", "Hybrid",
];
/// The six performance macros projected into every preset's `macros` block.
pub const MACRO_IDS: [&str; 6] = [
    "macro_fracture",
    "macro_resonance",
    "macro_atmosphere",
    "macro_collapse",
    "macro_motion",
    "macro_tone",
];

/// One preset in the read-only bank.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    /// Display name.
    pub name: String,
    /// Category shown by the browser.
    pub category: String,
    /// Short description.
    pub description: String,
    /// Search tags.
    pub tags: Vec<String>,
    /// Native parameter values keyed by stable parameter ID.
    pub values: BTreeMap<String, f32>,
}

impl Preset {
    /// Native value for a parameter ID, if the preset defines it.
    #[must_use]
    pub fn value(&self, id: &str) -> Option<f32> {
        self.values.get(id).copied()
    }

    /// IDs that are not part of the frozen 144-parameter contract.
    ///
    /// Unknown IDs are tolerated by the parser so user banks do not fail to
    /// load; the factory bank is validated to contain exactly the 144 IDs.
    pub fn unknown_ids(&self) -> impl Iterator<Item = &str> {
        self.values
            .keys()
            .map(String::as_str)
            .filter(|id| crate::params::spec_for(id).is_none())
    }
}

/// Parsed preset bank.
#[derive(Clone, Debug, PartialEq)]
pub struct PresetBank {
    /// Schema identifier from the JSON document.
    pub schema: String,
    /// Schema version from the JSON document.
    pub version: u32,
    /// Categories declared by the bank, in schema order.
    pub categories: Vec<String>,
    /// Presets in bank order.
    pub presets: Vec<Preset>,
}

impl Default for PresetBank {
    fn default() -> Self {
        Self {
            schema: PRESET_SCHEMA.to_owned(),
            version: PRESET_VERSION,
            categories: CATEGORY_NAMES
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            presets: Vec::new(),
        }
    }
}

/// Returns the embedded factory bank, parsing it once on first use.
///
/// The JSON ships with the binary, so a parse failure is a build-contract bug
/// rather than user input; it is still surfaced as a clear panic message.
pub fn bank() -> &'static PresetBank {
    static BANK: OnceLock<PresetBank> = OnceLock::new();
    BANK.get_or_init(|| {
        parse_bank(EMBEDDED_BANK).expect("embedded presets/presets.json must be valid")
    })
}

/// Returns the embedded factory presets (`Init` + 10 sound-design presets).
pub fn presets() -> &'static [Preset] {
    &bank().presets
}

/// Returns the eight factory categories.
pub fn categories() -> &'static [&'static str] {
    &CATEGORY_NAMES
}

/// Parses a preset bank tolerantly.
///
/// Unknown fields are ignored by serde, missing optional fields get defaults,
/// and numeric strings/bools are coerced to native `f32` values. Unknown
/// parameter IDs are preserved for warning/diagnostics; unknown IDs are skipped
/// by [`apply_preset`] and missing IDs keep the current (default) value.
///
/// Hard errors: a foreign `schema`/`version`, duplicate preset names, or a
/// `macros` block that disagrees with `values`.
pub fn parse_bank(raw: &str) -> Result<PresetBank, String> {
    let raw: RawBank = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    if raw.schema != PRESET_SCHEMA {
        return Err(format!(
            "unexpected preset schema '{}', expected '{PRESET_SCHEMA}'",
            raw.schema
        ));
    }
    if raw.version != 1 && raw.version != PRESET_VERSION {
        return Err(format!(
            "unsupported preset version {}, expected 1 or {PRESET_VERSION}",
            raw.version
        ));
    }
    if raw.value_format != "native" {
        return Err(format!(
            "unsupported preset value format '{}', expected 'native'",
            raw.value_format
        ));
    }

    let mut presets = Vec::with_capacity(raw.presets.len());
    let mut names = BTreeSet::new();
    for preset in raw.presets {
        if !names.insert(preset.name.clone()) {
            return Err(format!("duplicate preset name '{}'", preset.name));
        }

        let mut values = BTreeMap::new();
        for (id, value) in preset.values {
            if let Some(value) = coerce_value(&value) {
                values.insert(id, value);
            }
        }

        if let Some(macros) = preset.macros {
            if macros.len() != MACRO_IDS.len() {
                return Err(format!(
                    "'{}': macros must contain exactly {} macro IDs",
                    preset.name,
                    MACRO_IDS.len()
                ));
            }
            for macro_id in MACRO_IDS {
                let Some(value) = macros.get(macro_id).and_then(coerce_value) else {
                    return Err(format!("'{}': missing macros.{macro_id}", preset.name));
                };
                if let Some(native) = values.get(macro_id)
                    && (native - value).abs() > 1e-6
                {
                    return Err(format!(
                        "'{}': macros.{macro_id} ({value}) disagrees with values ({native})",
                        preset.name
                    ));
                }
            }
        }

        presets.push(Preset {
            name: preset.name,
            category: preset.category,
            description: preset.description,
            tags: preset.tags,
            values,
        });
    }

    let categories = if raw.categories.is_empty() {
        CATEGORY_NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    } else {
        raw.categories
    };

    Ok(PresetBank {
        schema: raw.schema,
        version: raw.version,
        categories,
        presets,
    })
}

#[derive(Debug, Deserialize)]
struct RawBank {
    #[serde(default = "default_schema")]
    schema: String,
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default = "default_value_format")]
    value_format: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    presets: Vec<RawPreset>,
}

#[derive(Debug, Deserialize)]
struct RawPreset {
    name: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    values: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    macros: Option<BTreeMap<String, serde_json::Value>>,
}

fn coerce_value(value: &serde_json::Value) -> Option<f32> {
    match value {
        serde_json::Value::Number(number) => number.as_f64().map(|value| value as f32),
        serde_json::Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        serde_json::Value::String(text) => text.parse::<f32>().ok(),
        _ => None,
    }
}

/// Applies one preset through the UI-side [`ParamSetter`].
///
/// Returns how many known parameters were written. Unknown IDs are skipped,
/// missing IDs keep the current value, non-finite values are ignored and every
/// normalized value is clamped to `0..1`. This is the only place in the preset
/// path that touches `nice-plug` internals.
pub fn apply_preset(
    preset: &Preset,
    map: &[(String, ParamPtr)],
    setter: &ParamSetter<'_>,
) -> usize {
    apply_native_values(&preset.values, map, setter)
}

/// Applies a map of native values by stable parameter ID.
///
/// `map` is the `(id, ParamPtr)` list produced from
/// `FractureParamsNicePlug::param_map()`. The lookup is linear but runs only on
/// the UI/load thread, never on the audio thread.
pub fn apply_native_values(
    values: &BTreeMap<String, f32>,
    map: &[(String, ParamPtr)],
    setter: &ParamSetter<'_>,
) -> usize {
    let mut applied = 0;
    for (id, native) in values {
        if !native.is_finite() {
            continue;
        }
        let Some((_, pointer)) = map.iter().find(|(known, _)| known == id) else {
            continue;
        };

        // `preview_normalized` resolves the native value to the parameter's
        // normalized range (clamping/snapping). The result is still checked for
        // NaN before touching the host.
        let normalized = unsafe { pointer.preview_normalized(*native) };
        if !normalized.is_finite() {
            continue;
        }
        let normalized = normalized.clamp(0.0, 1.0);
        unsafe {
            // Keep the parameter's own state in sync and notify the host inside
            // one automation gesture. `_internal_set_normalized_value` is the
            // same primitive the VST3/CLAP wrappers use.
            setter.raw_context.raw_begin_set_parameter(*pointer);
            pointer._internal_set_normalized_value(normalized);
            setter
                .raw_context
                .raw_set_parameter_normalized(*pointer, normalized);
            setter.raw_context.raw_end_set_parameter(*pointer);
        }
        applied += 1;
    }
    applied
}

fn default_schema() -> String {
    PRESET_SCHEMA.to_owned()
}

fn default_version() -> u32 {
    PRESET_VERSION
}

fn default_value_format() -> String {
    "native".to_owned()
}
