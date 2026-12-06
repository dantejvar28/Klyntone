//! Isolated v2 identity renders (R1–R6).
//!
//! This test is intentionally ignored because it writes WAVs. Run it with:
//!
//! ```text
//! cargo test --release --test identity_render -- --ignored --nocapture
//! ```
//!
//! The harness renders the same chord gesture through each layer and through
//! the full fracture/collapse gestures. It does not perform perceptual
//! validation; it produces the files for `waveform/spectrogram` inspection.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::{FractureParams, IdentityParams};
use klyntone_fracture::presets::presets;

const SAMPLE_RATE: u32 = 48_000;
const SECONDS: usize = 6;
const BLOCK: usize = 512;
const CHORD: [u8; 4] = [36, 48, 55, 60];

fn output_dir() -> PathBuf {
    PathBuf::from("/tmp/opencode/fracture-identity")
}

fn write_wav(path: &Path, left: &[f32], right: &[f32]) {
    let frames = left.len().min(right.len());
    let data_bytes = frames * 2 * 2;
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    out.extend_from_slice(&4_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for index in 0..frames {
        for sample in [left[index], right[index]] {
            let value = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    fs::write(path, out).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

fn render(params: FractureParams) -> (Vec<f32>, Vec<f32>) {
    let mut engine = Engine::new(Arc::new(SharedState::new()));
    engine.set_params(params);
    engine.prepare(SAMPLE_RATE as f32, BLOCK);
    engine.set_transport(TransportSnapshot {
        playing: false,
        tempo_bpm: 120.0,
        tempo_valid: false,
        sample_rate: SAMPLE_RATE as f32,
        ..TransportSnapshot::default()
    });
    let total = SECONDS * SAMPLE_RATE as usize;
    let mut left_all = Vec::with_capacity(total);
    let mut right_all = Vec::with_capacity(total);
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut block_start = 0usize;
    let mut next_onset = 0usize;
    let mut note_serial = 0i32;
    let mut pending = Vec::new();

    while block_start < total {
        let frames = BLOCK.min(total - block_start);
        let block_end = block_start + frames;
        left[..frames].fill(0.0);
        right[..frames].fill(0.0);
        let mut events = Vec::new();
        while next_onset < block_end {
            let timing = (next_onset - block_start) as u32;
            for (index, note) in CHORD.iter().enumerate() {
                let note_id = note_serial + index as i32;
                events.push(SynthEvent::NoteOn {
                    timing,
                    note: *note,
                    velocity: 0.85,
                    channel: 0,
                    note_id,
                });
                pending.push((next_onset + SAMPLE_RATE as usize, *note, note_id));
            }
            note_serial += CHORD.len() as i32;
            next_onset += SAMPLE_RATE as usize;
        }
        let mut remaining = Vec::new();
        for (at, note, note_id) in pending.drain(..) {
            if at < block_end {
                events.push(SynthEvent::NoteOff {
                    timing: (at - block_start) as u32,
                    note,
                    channel: 0,
                    note_id,
                });
            } else {
                remaining.push((at, note, note_id));
            }
        }
        pending = remaining;
        events.sort_by_key(|event| event.timing());
        engine.process_block(&mut left[..frames], &mut right[..frames], frames, &events);
        left_all.extend_from_slice(&left[..frames]);
        right_all.extend_from_slice(&right[..frames]);
        block_start += frames;
    }
    (left_all, right_all)
}

fn render_one(name: &str, params: FractureParams) {
    let (left, right) = render(params);
    let peak = left
        .iter()
        .chain(&right)
        .map(|sample| sample.abs())
        .fold(0.0_f32, f32::max);
    assert!(peak > 1.0e-5, "{name} rendered silence");
    assert!(left.iter().chain(&right).all(|sample| sample.is_finite()));
    let path = output_dir().join(format!("{name}.wav"));
    write_wav(&path, &left, &right);
    println!("{name}: peak {peak:.4} -> {}", path.display());
}

#[test]
#[ignore = "writes isolated R1-R6 WAVs to /tmp/opencode/fracture-identity"]
fn render_identity_layers() {
    fs::create_dir_all(output_dir()).expect("create identity render dir");
    let base = IdentityParams {
        fracture: 0.55,
        density: 0.55,
        ..IdentityParams::default()
    };
    let params = FractureParams {
        identity: IdentityParams {
            shatter: 0.85,
            instability: 0.4,
            ..base
        },
        ..FractureParams::default()
    };
    render_one("r1-shatter", params);

    let params = FractureParams {
        identity: IdentityParams {
            metallic: 0.85,
            tearing: 0.8,
            ..base
        },
        ..FractureParams::default()
    };
    render_one("r2-tearing", params);

    let params = FractureParams {
        identity: IdentityParams {
            suction: 0.9,
            collapse: 0.3,
            ..base
        },
        ..FractureParams::default()
    };
    render_one("r3-suction", params);

    let params = FractureParams {
        identity: IdentityParams {
            collapse: 0.7,
            evolution: 0.5,
            void: 0.2,
            ..base
        },
        ..FractureParams::default()
    };
    render_one("r4-disintegration", params);

    let shatter = presets()
        .iter()
        .find(|preset| preset.name == "Temporal Shatter")
        .expect("Temporal Shatter");
    render_one_preset("r5-full-fracture", shatter);

    let collapse = presets()
        .iter()
        .find(|preset| preset.name == "Collapse Cascade")
        .expect("Collapse Cascade");
    render_one_preset("r6-collapse", collapse);
}

fn render_one_preset(name: &str, preset: &klyntone_fracture::presets::Preset) {
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::plugin::PluginState;
    use nice_plug::prelude::*;

    struct Context;
    impl GuiContextInner for Context {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }
        unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
            unsafe {
                param._internal_set_normalized_value(normalized);
            }
        }
        unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            PluginState {
                version: "0.1.0".to_owned(),
                params: Default::default(),
                fields: Default::default(),
            }
        }
        fn set_state(&self, _state: PluginState) {}
        fn request_restart(&self) {}
    }

    let params = klyntone_fracture::params::FractureParamsNicePlug::default();
    let map: Vec<(String, ParamPtr)> = params
        .param_map()
        .into_iter()
        .map(|(id, pointer, _)| (id, pointer))
        .collect();
    let context = Context;
    let setter = ParamSetter::new(&context);
    let applied = klyntone_fracture::presets::apply_preset(preset, &map, &setter);
    assert_eq!(applied, klyntone_fracture::params::PARAM_COUNT);
    render_one(name, params.snapshot());
}
