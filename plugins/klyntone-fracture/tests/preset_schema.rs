//! WP12 preset-bank schema and contract tests.
//!
//! The embedded bank must contain `Init` plus the thirteen original presets,
//! each with exactly the frozen 144 native IDs. The parser stays tolerant for user
//! banks (unknown IDs, missing IDs, numeric strings) but rejects duplicate
//! names and inconsistent macro blocks.

use std::collections::BTreeSet;

use klyntone_fracture::params::{PARAM_SPECS, ParamKind, spec_for};
use klyntone_fracture::presets::{
    CATEGORY_NAMES, EMBEDDED_BANK, MACRO_IDS, PRESET_SCHEMA, PRESET_VERSION, bank, categories,
    parse_bank, presets,
};

const FACTORY_NAMES: [&str; 13] = [
    "Temporal Shatter",
    "Instability Drift",
    "Shear Line",
    "Torn Steel",
    "Gravity Well",
    "Ash Bloom",
    "Signal Void",
    "Iron Choir",
    "Collapse Cascade",
    "Black Horizon",
    "Saw Tear",
    "Razor Shard",
    "Saw Tear Hybrid",
];

#[test]
fn embedded_bank_has_init_plus_thirteen_presets() {
    let bank = bank();
    assert_eq!(bank.schema, PRESET_SCHEMA);
    assert_eq!(bank.version, PRESET_VERSION);
    assert_eq!(bank.categories, CATEGORY_NAMES);
    assert_eq!(bank.presets.len(), 14);
    assert_eq!(presets().len(), 14);

    assert_eq!(bank.presets[0].name, "Init");
    assert_eq!(bank.presets[0].category, "Hybrid");
    assert_eq!(bank.presets[0].tags, ["init", "factory"]);

    let names: BTreeSet<&str> = bank
        .presets
        .iter()
        .map(|preset| preset.name.as_str())
        .collect();
    assert_eq!(names.len(), 14);
    for name in FACTORY_NAMES {
        assert!(names.contains(name), "missing preset {name}");
    }
}

#[test]
fn every_preset_writes_the_frozen_144_ids() {
    for preset in presets() {
        assert_eq!(
            preset.values.len(),
            PARAM_SPECS.len(),
            "{} has {} values",
            preset.name,
            preset.values.len()
        );
        for spec in &PARAM_SPECS {
            let value = preset
                .value(spec.id)
                .unwrap_or_else(|| panic!("{} missing {}", preset.name, spec.id));
            assert!(
                value >= spec.min && value <= spec.max,
                "{}.{} = {value} outside {}..{}",
                preset.name,
                spec.id,
                spec.min,
                spec.max
            );
            match spec.kind {
                ParamKind::Bool => {
                    assert!(
                        (value - 0.0).abs() < 1e-6 || (value - 1.0).abs() < 1e-6,
                        "{}.{} is not bool-like",
                        preset.name,
                        spec.id
                    );
                }
                ParamKind::Int | ParamKind::Enum => {
                    assert!(
                        (value - value.round()).abs() < 1e-6,
                        "{}.{} is not integral",
                        preset.name,
                        spec.id
                    );
                }
                ParamKind::Float => {}
            }
        }
        assert_eq!(preset.unknown_ids().count(), 0);
    }
}

#[test]
fn init_is_exactly_the_contract_default() {
    let init = &presets()[0];
    assert_eq!(init.name, "Init");
    for spec in &PARAM_SPECS {
        let expected = match spec.kind {
            ParamKind::Bool => {
                if spec.default >= 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            ParamKind::Int | ParamKind::Enum => spec.default.round(),
            ParamKind::Float => spec.default,
        };
        let actual = init.value(spec.id).unwrap();
        assert!(
            (actual - expected).abs() < 1e-6,
            "Init.{} = {actual}, expected default {expected}",
            spec.id
        );
    }
}

#[test]
fn categories_match_the_spec_order() {
    assert_eq!(
        categories(),
        &[
            "Impact", "Drone", "Pulse", "Glass", "Noir", "Cosmic", "Collapse", "Hybrid"
        ]
    );
    for preset in presets() {
        assert!(
            categories().contains(&preset.category.as_str()),
            "{}: unknown category {}",
            preset.name,
            preset.category
        );
    }
}

#[test]
fn metadata_is_browser_ready() {
    for preset in presets() {
        assert!(!preset.description.is_empty());
        assert!(preset.description.chars().count() <= 160);
        assert!(!preset.tags.is_empty() && preset.tags.len() <= 8);
        let unique: BTreeSet<&str> = preset.tags.iter().map(String::as_str).collect();
        assert_eq!(
            unique.len(),
            preset.tags.len(),
            "{} duplicate tags",
            preset.name
        );
        for tag in &preset.tags {
            assert!(
                tag.chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-'),
                "{}: invalid tag {tag}",
                preset.name
            );
        }
    }
}

#[test]
fn embedded_bank_round_trips_through_the_parser() {
    let parsed = parse_bank(EMBEDDED_BANK).expect("embedded bank parses");
    assert_eq!(parsed, *bank());
}

#[test]
fn factory_macros_are_neutral_and_match_values() {
    for preset in presets() {
        for macro_id in MACRO_IDS {
            assert!(
                (preset.value(macro_id).unwrap() - 0.5).abs() < 1e-6,
                "{}.{} is not neutral",
                preset.name,
                macro_id
            );
        }
    }
}

#[test]
fn parser_tolerates_unknown_and_missing_ids() {
    let raw = r#"
    {
      "schema": "klyntone.fracture.presets",
      "version": 1,
      "value_format": "native",
      "presets": [{
        "name": "Sparse",
        "category": "Hybrid",
        "description": "Sparse test",
        "tags": ["test"],
        "values": {"df_level": "0.2", "df_on": true, "future_id": 1}
      }]
    }
    "#;
    let bank = parse_bank(raw).expect("tolerant parse");
    let preset = &bank.presets[0];
    assert_eq!(preset.value("df_level"), Some(0.2));
    assert_eq!(preset.value("df_on"), Some(1.0));
    assert_eq!(preset.value("cr_level"), None);
    assert_eq!(preset.unknown_ids().collect::<Vec<_>>(), vec!["future_id"]);
}

#[test]
fn parser_rejects_duplicate_names() {
    let raw = r#"
    {
      "schema": "klyntone.fracture.presets",
      "version": 1,
      "presets": [
        {"name": "Same", "values": {}},
        {"name": "Same", "values": {}}
      ]
    }
    "#;
    let error = parse_bank(raw).expect_err("duplicate names must fail");
    assert!(error.contains("duplicate preset name"), "{error}");
}

#[test]
fn parser_rejects_macro_values_that_disagree() {
    let raw = r#"
    {
      "schema": "klyntone.fracture.presets",
      "version": 1,
      "presets": [{
        "name": "Macros",
        "values": {"macro_fracture": 0.5},
        "macros": {
          "macro_fracture": 0.6,
          "macro_resonance": 0.5,
          "macro_atmosphere": 0.5,
          "macro_collapse": 0.5,
          "macro_motion": 0.5,
          "macro_tone": 0.5
        }
      }]
    }
    "#;
    let error = parse_bank(raw).expect_err("macro mismatch must fail");
    assert!(error.contains("disagrees"), "{error}");
}

#[test]
fn parser_rejects_foreign_schema_version_and_value_format() {
    assert!(parse_bank(r#"{"schema":"other.schema","version":1}"#).is_err());
    assert!(parse_bank(r#"{"schema":"klyntone.fracture.presets","version":99}"#).is_err());
    assert!(
        parse_bank(
            r#"{"schema":"klyntone.fracture.presets","version":1,"value_format":"normalized"}"#
        )
        .is_err()
    );
}

#[test]
fn every_preset_category_has_a_valid_promise() {
    // The thirteen factory presets cover the eight categories without collapsing
    // into a single pad: each category from the spec appears at least once.
    let used: BTreeSet<&str> = presets()
        .iter()
        .filter(|preset| preset.name != "Init")
        .map(|preset| preset.category.as_str())
        .collect();
    assert_eq!(used.len(), CATEGORY_NAMES.len());
}

#[test]
fn spec_rows_still_exist_for_every_bank_id() {
    for preset in presets() {
        for id in preset.values.keys() {
            assert!(spec_for(id).is_some(), "{} unknown ID {id}", preset.name);
        }
    }
}
