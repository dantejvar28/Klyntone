//! WP0 smoke tests: the module tree, frozen constants, flat snapshot and
//! preset skeleton compile and behave as the later work packages expect.

use std::sync::Arc;

use klyntone_fracture::dsp::{
    Engine, MAX_AIR_VOICES, MAX_BLOCK_FRAMES, MAX_EVENTS, MAX_OVERSAMPLE, MAX_RESONATOR_MODES,
    MAX_VOICES, SharedState,
};
use klyntone_fracture::params::FractureParams;
use klyntone_fracture::presets::{PRESET_SCHEMA, PRESET_VERSION, parse_bank};

#[test]
fn frozen_constants_match_the_architecture() {
    assert_eq!(MAX_VOICES, 16);
    assert_eq!(MAX_RESONATOR_MODES, 16);
    assert_eq!(MAX_AIR_VOICES, 4);
    assert_eq!(MAX_BLOCK_FRAMES, 2048);
    assert_eq!(MAX_EVENTS, 2048);
    assert_eq!(MAX_OVERSAMPLE, 4);
}

#[test]
fn parameter_snapshot_is_copy() {
    let params = FractureParams::default();
    let copy = params;
    assert_eq!(params, copy);
    assert_eq!(params.effective(), params);
}

#[test]
fn engine_stub_renders_silence_and_reports_zero_latency() {
    let shared = Arc::new(SharedState::new());
    let mut engine = Engine::new(shared);
    engine.prepare(48_000.0, 512);

    let mut left = [1.0_f32; 256];
    let mut right = [1.0_f32; 256];
    engine.process_block(&mut left, &mut right, 256, &[]);

    assert!(left.iter().all(|sample| *sample == 0.0));
    assert!(right.iter().all(|sample| *sample == 0.0));
    assert_eq!(engine.latency_samples(), 0);
    assert!(!engine.tail_active());
    assert_eq!(engine.active_voice_count(), 0);
}

#[test]
fn preset_schema_accepts_an_empty_document() {
    let bank = parse_bank("{}").expect("an empty document is a valid empty bank");
    assert_eq!(bank.schema, PRESET_SCHEMA);
    assert_eq!(bank.version, PRESET_VERSION);
    assert!(bank.presets.is_empty());
}

#[test]
fn preset_parser_tolerates_unknown_fields_and_coerces_values() {
    let raw = r#"
    {
      "schema": "klyntone.fracture.presets",
      "version": 1,
      "future_field": {"ignored": true},
      "presets": [
        {
          "name": "Smoke",
          "category": "Test",
          "values": {
            "df_level": 0.7,
            "df_on": true,
            "macro_fracture": "0.5",
            "unknown_future_id": 1.0,
            "null_value": null
          }
        }
      ]
    }
    "#;
    let bank = parse_bank(raw).expect("tolerant parse");
    assert_eq!(bank.presets.len(), 1);
    let preset = &bank.presets[0];
    assert_eq!(preset.name, "Smoke");
    assert_eq!(preset.values.get("df_level"), Some(&0.7));
    assert_eq!(preset.values.get("df_on"), Some(&1.0));
    assert_eq!(preset.values.get("macro_fracture"), Some(&0.5));
    // Unknown IDs are preserved for WP1/WP12 to warn about; invalid values are
    // skipped instead of failing the whole bank.
    assert_eq!(preset.values.get("unknown_future_id"), Some(&1.0));
    assert!(!preset.values.contains_key("null_value"));
}

#[test]
fn preset_schema_rejects_a_foreign_schema() {
    assert!(parse_bank(r#"{"schema":"other.schema","version":1}"#).is_err());
    assert!(parse_bank(r#"{"schema":"klyntone.fracture.presets","version":99}"#).is_err());
}
