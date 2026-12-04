//! Offline render QA for the embedded 50-preset bank.
//!
//! The test parses `presets/presets.json` exactly like `src/presets.rs` and
//! applies the native values through `NoctyraParams::param_map()`, mirroring
//! the editor's `apply_native_values()` path (`preview_normalized` +
//! `_internal_set_normalized_value`). Every preset is then auditioned with a
//! four-note chord for two seconds of stereo audio at 48 kHz.
//!
//! This is a separate integration test on purpose: it exercises the public
//! engine/parameter API without adding test-only hooks to the plugin.

use std::collections::BTreeMap;

use klyntone_noctyra::NoctyraParams;
use klyntone_noctyra::dsp::engine::{Engine, SharedState};
use nice_plug::prelude::Params;
use serde_json::Value;

const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK: usize = 512;
const CHORD: [u8; 4] = [48, 52, 55, 60]; // C3 / E3 / G3 / C4

struct Preset {
    name: String,
    values: BTreeMap<String, f32>,
}

impl Preset {
    fn value(&self, id: &str) -> f32 {
        self.values.get(id).copied().unwrap_or(0.0)
    }

    fn layer_mode(&self) -> i32 {
        self.value("layer_mode").round() as i32
    }

    fn layer_is_audible(&self, prefix: &str) -> bool {
        let vco_a = self.value(&format!("{prefix}vco_a_on")) > 0.5
            && self.value(&format!("{prefix}vco_a_level")) > 0.0;
        let vco_b = self.value(&format!("{prefix}vco_b_on")) > 0.5
            && self.value(&format!("{prefix}vco_b_level")) > 0.0;
        vco_a
            || vco_b
            || self.value(&format!("{prefix}sub_level")) > 0.0
            || self.value(&format!("{prefix}noise_level")) > 0.0
            || self.value(&format!("{prefix}ring_level")) > 0.0
    }
}

fn load_presets() -> Vec<Preset> {
    let raw = include_str!("../presets/presets.json");
    let root: Value = serde_json::from_str(raw).expect("presets.json parses");
    root["presets"]
        .as_array()
        .expect("presets array")
        .iter()
        .map(|item| {
            let name = item["name"].as_str().expect("preset name").to_owned();
            let values = item["values"]
                .as_object()
                .unwrap_or_else(|| panic!("{name} has no values object"))
                .iter()
                .map(|(id, value)| {
                    let native = match value {
                        Value::Number(number) => number.as_f64().expect("number") as f32,
                        Value::Bool(value) => {
                            if *value {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        Value::String(text) => text.parse::<f32>().expect("numeric string"),
                        other => panic!("{name}.{id} is not a native value: {other:?}"),
                    };
                    (id.clone(), native)
                })
                .collect();
            Preset { name, values }
        })
        .collect()
}

/// Applies a preset exactly like the editor: native value -> normalized value
/// through the parameter pointer, then store it. Unknown IDs are ignored.
fn apply_preset(preset: &Preset, params: &mut NoctyraParams) -> usize {
    let map = params.param_map();
    let mut applied = 0;
    for (id, native) in &preset.values {
        let Some((_, pointer, _)) = map.iter().find(|(known, _, _)| known == id) else {
            continue;
        };
        let normalized = unsafe { pointer.preview_normalized(*native) };
        if normalized.is_finite() {
            unsafe {
                pointer._internal_set_normalized_value(normalized.clamp(0.0, 1.0));
            }
            applied += 1;
        }
    }
    applied
}

fn engine_for(params: &NoctyraParams) -> Engine {
    let mut engine = Engine::new(SharedState::new());
    engine.prepare(SAMPLE_RATE, BLOCK);
    engine.set_params(params.snapshot());
    engine
}

struct Metrics {
    peak: f32,
    rms: f32,
    non_finite: usize,
}

fn render(engine: &mut Engine, seconds: f32) -> Metrics {
    let total = (SAMPLE_RATE * seconds) as usize;
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut peak = 0.0_f32;
    let mut sum_sq = 0.0_f64;
    let mut count = 0usize;
    let mut non_finite = 0usize;
    let mut rendered = 0usize;
    while rendered < total {
        let frames = (total - rendered).min(BLOCK);
        engine.render(&mut left, &mut right, frames);
        for sample in left[..frames].iter().chain(right[..frames].iter()) {
            if !sample.is_finite() {
                non_finite += 1;
                continue;
            }
            peak = peak.max(sample.abs());
            sum_sq += (*sample as f64) * (*sample as f64);
            count += 1;
        }
        rendered += frames;
    }
    Metrics {
        peak,
        rms: (sum_sq / count.max(1) as f64).sqrt() as f32,
        non_finite,
    }
}

#[test]
fn bank_contains_50_complete_and_mappable_presets() {
    let presets = load_presets();
    assert_eq!(presets.len(), 50, "the bank must ship 50 presets");

    let params = NoctyraParams::default();
    let map = params.param_map();
    for preset in &presets {
        assert_eq!(
            preset.values.len(),
            132,
            "{} must carry all 132 native values",
            preset.name
        );
        for id in preset.values.keys() {
            assert!(
                map.iter().any(|(known, _, _)| known == id),
                "{} uses stale parameter id {id}",
                preset.name
            );
        }
        assert!(
            preset.layer_is_audible(""),
            "{} has no audible layer I source",
            preset.name
        );
    }

    let dual: Vec<&str> = presets
        .iter()
        .filter(|preset| preset.layer_mode() == 1)
        .map(|preset| preset.name.as_str())
        .collect();
    let split: Vec<&str> = presets
        .iter()
        .filter(|preset| preset.layer_mode() == 2)
        .map(|preset| preset.name.as_str())
        .collect();
    println!("dual presets:  {dual:?}");
    println!("split presets: {split:?}");
    assert_eq!(dual.len(), 3, "expected three dual presets");
    assert_eq!(split.len(), 1, "expected one split preset");
}

#[test]
fn every_preset_renders_two_seconds_without_clipping_or_nan() {
    let presets = load_presets();
    let mut failures = Vec::new();

    for preset in &presets {
        let mut params = NoctyraParams::default();
        let applied = apply_preset(preset, &mut params);
        assert_eq!(
            applied,
            preset.values.len(),
            "{} did not apply every value",
            preset.name
        );

        let mut engine = engine_for(&params);
        assert!(
            preset.layer_is_audible(""),
            "{} has no audible source",
            preset.name
        );
        for note in CHORD {
            engine.note_on(note, 0.85);
        }
        let metrics = render(&mut engine, 2.0);

        println!(
            "{:<18} mode={} peak={:.4} rms={:.4} nonfinite={}",
            preset.name,
            preset.layer_mode(),
            metrics.peak,
            metrics.rms,
            metrics.non_finite
        );

        if metrics.non_finite > 0 {
            failures.push(format!(
                "{}: {} non-finite samples",
                preset.name, metrics.non_finite
            ));
        }
        if metrics.peak > 1.0 {
            failures.push(format!("{}: clips, peak {:.4}", preset.name, metrics.peak));
        }
        if metrics.peak < 1e-4 {
            failures.push(format!(
                "{}: renders silence, peak {:.6}",
                preset.name, metrics.peak
            ));
        }
        if metrics.rms < 1e-5 {
            failures.push(format!(
                "{}: almost silent, rms {:.6}",
                preset.name, metrics.rms
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "preset render failures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn dual_and_split_presets_audition_layer_two() {
    let presets = load_presets();
    let layered: Vec<&Preset> = presets
        .iter()
        .filter(|preset| matches!(preset.layer_mode(), 1 | 2))
        .collect();
    assert_eq!(layered.len(), 4, "expected four dual/split presets");

    let mut report = Vec::new();
    for preset in layered {
        let mode = preset.layer_mode();
        let mut params = NoctyraParams::default();
        apply_preset(preset, &mut params);
        assert!(
            preset.layer_is_audible("l2_"),
            "{} has no audible layer II source",
            preset.name
        );

        let mut snapshot = params.snapshot();
        let notes: Vec<u8> = if mode == 1 {
            // Dual: isolate Layer II with the balance control.
            snapshot.layer_balance = 1.0;
            CHORD.to_vec()
        } else {
            // Split: play above the split point so only Layer II triggers.
            vec![(snapshot.split_point.clamp(0, 115) as u8) + 7]
        };

        let mut engine = Engine::new(SharedState::new());
        engine.prepare(SAMPLE_RATE, BLOCK);
        engine.set_params(snapshot);
        for note in &notes {
            engine.note_on(*note, 0.85);
        }

        let layer_two_voices = (0..8)
            .filter(|&index| engine.voice_layer(index) == Some(1))
            .count();
        assert!(
            layer_two_voices > 0,
            "{} did not allocate a Layer II voice",
            preset.name
        );

        let metrics = render(&mut engine, 1.5);
        println!(
            "{:<18} mode={} notes={:?} layer2_voices={} peak={:.4} rms={:.4}",
            preset.name, mode, notes, layer_two_voices, metrics.peak, metrics.rms
        );

        assert_eq!(
            metrics.non_finite, 0,
            "{} layer II produced non-finite samples",
            preset.name
        );
        assert!(
            metrics.peak > 1e-4,
            "{} layer II is silent, peak {:.6}",
            preset.name,
            metrics.peak
        );
        assert!(
            metrics.peak <= 1.0,
            "{} layer II clips, peak {:.4}",
            preset.name,
            metrics.peak
        );

        report.push(format!(
            "{} (mode {mode}) peak {:.4}",
            preset.name, metrics.peak
        ));
    }

    println!("layer II audition:\n{}", report.join("\n"));
}
