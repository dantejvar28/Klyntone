//! Preset bank for Klyntone NOCTYRA.
//!
//! The 50 original presets live in `presets/presets.json` and store **native**
//! parameter values keyed by the stable parameter IDs from `lib.rs`. The bank is
//! embedded with `include_str!` and parsed once on first use.
//!
//! The loader is deliberately tolerant while the preset file is being extended
//! (the current bank has 132 IDs):
//!
//! - unknown parameter IDs are kept in the preset but ignored by the applier;
//! - missing IDs leave the current/parameter default untouched;
//! - numeric strings and booleans are accepted as native values;
//! - a malformed preset is skipped instead of taking down the editor.

use std::sync::OnceLock;

use serde_json::Value;

/// Schema written at the top of `presets/presets.json`.
pub const SCHEMA: &str = "klyntone.noctyra.presets";

/// One preset. `values` keeps the native values in the same units as the
/// parameters (dB, ms, Hz, semitones, 0..1, …), keyed by stable parameter ID.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub category: String,
    pub description: String,
    pub tags: Vec<String>,
    pub values: Vec<(String, f32)>,
}

impl Preset {
    /// Native value for a parameter ID.
    #[allow(dead_code)]
    pub fn value(&self, id: &str) -> Option<f32> {
        self.values
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, value)| *value)
    }
}

/// The parsed bank.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PresetBank {
    pub schema: String,
    pub version: u32,
    pub categories: Vec<String>,
    pub presets: Vec<Preset>,
}

impl PresetBank {
    fn empty() -> Self {
        Self {
            schema: SCHEMA.to_owned(),
            version: 1,
            categories: Vec::new(),
            presets: Vec::new(),
        }
    }
}

const EMBEDDED_JSON: &str = include_str!("../presets/presets.json");
static BANK: OnceLock<PresetBank> = OnceLock::new();

/// Parsed bank. A parse failure produces an empty bank so the editor still
/// opens; the error is logged once.
pub fn bank() -> &'static PresetBank {
    BANK.get_or_init(|| match parse_bank(EMBEDDED_JSON) {
        Ok(bank) => bank,
        Err(error) => {
            eprintln!("Klyntone NOCTYRA: could not load presets/presets.json: {error}");
            PresetBank::empty()
        }
    })
}

/// All presets in file order.
pub fn presets() -> &'static [Preset] {
    &bank().presets
}

/// Category order advertised by the file (falls back to the preset order).
pub fn categories() -> &'static [String] {
    &bank().categories
}

/// One preset by index.
pub fn preset(index: usize) -> Option<&'static Preset> {
    presets().get(index)
}

/// Parses a bank from JSON text. Exposed for tests and future user banks.
pub fn parse_bank(raw: &str) -> Result<PresetBank, String> {
    let root: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    let object = root
        .as_object()
        .ok_or_else(|| "preset bank root must be an object".to_owned())?;

    let schema = object
        .get("schema")
        .and_then(Value::as_str)
        .unwrap_or(SCHEMA)
        .to_owned();
    let version = object.get("version").and_then(Value::as_u64).unwrap_or(1) as u32;

    let mut categories: Vec<String> = object
        .get("categories")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let preset_values = object
        .get("presets")
        .and_then(Value::as_array)
        .ok_or_else(|| "preset bank is missing the `presets` array".to_owned())?;

    let mut presets = Vec::with_capacity(preset_values.len());
    for item in preset_values {
        let Some(item) = item.as_object() else {
            continue;
        };
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let category = item
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("FX")
            .to_owned();
        let description = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let tags = item
            .get("tags")
            .and_then(Value::as_array)
            .map(|tags| {
                tags.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let Some(values_object) = item.get("values").and_then(Value::as_object) else {
            continue;
        };
        let mut values = Vec::with_capacity(values_object.len());
        for (id, value) in values_object {
            if let Some(value) = native_value(value)
                && value.is_finite()
            {
                values.push((id.clone(), value));
            }
        }
        // Deterministic order, independent of serde_json's map implementation.
        values.sort_by(|a, b| a.0.cmp(&b.0));

        if !categories.iter().any(|known| known == &category) {
            categories.push(category.clone());
        }

        presets.push(Preset {
            name: name.to_owned(),
            category,
            description,
            tags,
            values,
        });
    }

    if categories.is_empty() {
        for preset in &presets {
            if !categories.iter().any(|known| known == &preset.category) {
                categories.push(preset.category.clone());
            }
        }
    }

    Ok(PresetBank {
        schema,
        version,
        categories,
        presets,
    })
}

fn native_value(value: &Value) -> Option<f32> {
    match value {
        Value::Number(number) => number.as_f64().map(|number| number as f32),
        Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        Value::String(value) => value.parse::<f32>().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_bank_has_50_presets_and_the_expected_schema() {
        let bank = bank();
        assert_eq!(bank.presets.len(), 50);
        assert_eq!(bank.schema, SCHEMA);
        assert!(bank.version >= 1);
        for category in ["Pad", "Brass", "Strings", "Keys", "Lead", "FX"] {
            assert!(
                bank.categories.iter().any(|known| known == category),
                "missing category {category}"
            );
        }
    }

    #[test]
    fn every_preset_has_name_category_description_and_native_values() {
        for preset in presets() {
            assert!(!preset.name.is_empty());
            assert!(!preset.category.is_empty());
            assert!(!preset.description.is_empty(), "{}", preset.name);
            assert!(
                preset.values.len() >= 132,
                "{} only has {} values; the bank may be stale",
                preset.name,
                preset.values.len()
            );
            assert!(
                preset.value("master_gain").is_some(),
                "{} has no master_gain",
                preset.name
            );
            assert!(
                preset.value("aenv_r").is_some(),
                "{} has no amp release",
                preset.name
            );
            for (id, value) in &preset.values {
                assert!(!id.is_empty());
                assert!(value.is_finite(), "{} has a non-finite {id}", preset.name);
            }
        }
    }

    #[test]
    fn every_preset_category_is_in_the_category_list() {
        for preset in presets() {
            assert!(
                categories()
                    .iter()
                    .any(|category| category == &preset.category),
                "{} uses unknown category {}",
                preset.name,
                preset.category
            );
        }
    }

    #[test]
    fn loader_tolerates_missing_and_unknown_ids() {
        let raw = r#"{
            "schema": "klyntone.noctyra.presets",
            "version": 7,
            "categories": ["Pad"],
            "presets": [{
                "name": "Probe",
                "category": "Pad",
                "description": "probe preset",
                "tags": ["test"],
                "values": {
                    "master_gain": -12.5,
                    "vco_a_on": true,
                    "unknown_future_id": 3.5,
                    "numeric_string": "0.25"
                }
            }]
        }"#;
        let bank = parse_bank(raw).expect("probe bank parses");
        assert_eq!(bank.version, 7);
        let preset = &bank.presets[0];
        assert_eq!(preset.value("master_gain"), Some(-12.5));
        assert_eq!(preset.value("vco_a_on"), Some(1.0));
        assert_eq!(preset.value("unknown_future_id"), Some(3.5));
        assert_eq!(preset.value("numeric_string"), Some(0.25));
        assert_eq!(preset.value("absent_id"), None);
    }

    #[test]
    fn malformed_json_is_an_error_instead_of_a_panic() {
        assert!(parse_bank("{ not json").is_err());
        assert!(parse_bank("[]").is_err());
    }
}
