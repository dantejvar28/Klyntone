//! WP10 state tests: all 133 IDs round-trip through a `PluginState` JSON
//! document and a preset-epoch change resets the engine deterministically.

use std::collections::BTreeMap;
use std::sync::Arc;

use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::{ParamValue, PluginState};
use nice_plug::prelude::*;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent};
use klyntone_fracture::params::{FractureParamsNicePlug, PARAM_COUNT};

fn native_values(params: &FractureParamsNicePlug) -> BTreeMap<String, ParamValue> {
    let mut values = BTreeMap::new();
    for (id, pointer, _) in params.param_map() {
        let value = unsafe {
            match pointer {
                ParamPtr::FloatParam(_) => ParamValue::F32(pointer.unmodulated_plain_value()),
                ParamPtr::IntParam(_) => {
                    ParamValue::I32(pointer.unmodulated_plain_value().round() as i32)
                }
                ParamPtr::BoolParam(_) => {
                    ParamValue::Bool(pointer.unmodulated_normalized_value() >= 0.5)
                }
                ParamPtr::EnumParam(_) => {
                    ParamValue::String(pointer.unmodulated_plain_value().to_string())
                }
            }
        };
        values.insert(id, value);
    }
    values
}

fn restore_values(params: &FractureParamsNicePlug, values: &BTreeMap<String, ParamValue>) {
    let map = params.param_map();
    let mut applied = 0;
    for (id, pointer, _) in map {
        let Some(value) = values.get(&id) else {
            continue;
        };
        unsafe {
            match value {
                ParamValue::F32(value) => {
                    pointer._internal_set_normalized_value(pointer.preview_normalized(*value));
                }
                ParamValue::I32(value) => {
                    pointer
                        ._internal_set_normalized_value(pointer.preview_normalized(*value as f32));
                }
                ParamValue::Bool(value) => {
                    pointer._internal_set_normalized_value(if *value { 1.0 } else { 0.0 });
                }
                ParamValue::String(value) => {
                    if let Ok(value) = value.parse::<f32>() {
                        pointer._internal_set_normalized_value(pointer.preview_normalized(value));
                    }
                }
            }
        }
        applied += 1;
    }
    assert_eq!(applied, PARAM_COUNT, "every ID must be restored");
}

#[test]
fn state_round_trip_preserves_all_133_ids() {
    let source = FractureParamsNicePlug::default();
    let map = source.param_map();
    assert_eq!(map.len(), PARAM_COUNT);

    // Move every parameter away from its default using normalized values. The
    // `_internal_set_normalized_value` path is the same one used by host state
    // recall; the plain values are captured exactly like `PluginState`.
    for (id, pointer, _) in &map {
        let normalized = 0.17 + ((id.len() as f32) * 0.013) % 0.71;
        unsafe {
            pointer._internal_set_normalized_value(normalized);
        }
    }

    let state = PluginState {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        params: native_values(&source),
        fields: BTreeMap::new(),
    };
    assert_eq!(state.params.len(), PARAM_COUNT);

    let json = serde_json::to_string(&state).expect("serialize state");
    let decoded: PluginState = serde_json::from_str(&json).expect("deserialize state");
    assert_eq!(decoded.params.len(), PARAM_COUNT);

    let target = FractureParamsNicePlug::default();
    restore_values(&target, &decoded.params);

    let before = native_values(&source);
    let after = native_values(&target);
    assert_eq!(before.len(), PARAM_COUNT);
    for (id, pointer, _) in target.param_map() {
        let expected = before.get(&id).expect("source id");
        let actual = after.get(&id).expect("target id");
        match (expected, actual) {
            (ParamValue::F32(a), ParamValue::F32(b)) => {
                assert!((a - b).abs() < 1e-6, "{id}: {a} != {b}");
            }
            (ParamValue::I32(a), ParamValue::I32(b)) => assert_eq!(a, b, "{id}"),
            (ParamValue::Bool(a), ParamValue::Bool(b)) => assert_eq!(a, b, "{id}"),
            (ParamValue::String(a), ParamValue::String(b)) => assert_eq!(a, b, "{id}"),
            _ => panic!("{id}: parameter type changed across the round-trip"),
        }
        // The pointer is still alive and points at the target parameter.
        let _ = pointer;
    }
}

#[test]
fn preset_epoch_resets_the_engine_on_the_next_block() {
    let shared = Arc::new(SharedState::new());
    let mut engine = Engine::new(Arc::clone(&shared));
    engine.set_params(klyntone_fracture::params::FractureParams::default());
    engine.prepare(48_000.0, 512);

    let mut left = vec![0.0_f32; 512];
    let mut right = vec![0.0_f32; 512];
    engine.process_block(
        &mut left,
        &mut right,
        512,
        &[SynthEvent::NoteOn {
            timing: 0,
            note: 60,
            velocity: 0.8,
            channel: 0,
            note_id: 60,
        }],
    );
    assert_eq!(engine.active_voice_count(), 1);

    shared.bump_preset_epoch();
    left.fill(0.0);
    right.fill(0.0);
    engine.process_block(&mut left, &mut right, 512, &[]);
    assert_eq!(engine.active_voice_count(), 0);
    assert!(left.iter().chain(right.iter()).all(|sample| *sample == 0.0));
}
