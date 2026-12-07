//! WP12 preset render QA.
//!
//! Each of the fourteen embedded presets (`Init` + thirteen sound-design presets) is
//! applied through `apply_preset`, rendered for four seconds at 48 kHz stereo
//! and checked for NaN/Inf, silence and headroom. The limiter/ceiling contract
//! is `limiter_on = true`, `limiter_ceiling_db = -1.0`; the test requires a
//! peak at or below -0.5 dBFS.

use std::sync::Arc;

use nice_plug::context::gui::GuiContextInner;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::*;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::{FractureParams, FractureParamsNicePlug};
use klyntone_fracture::presets::{Preset, apply_preset, presets};

const SAMPLE_RATE: f32 = 48_000.0;
const SECONDS: usize = 4;
const BLOCK: usize = 512;
const CHORD: [u8; 3] = [48, 55, 60];
const ONSET_INTERVAL: usize = 24_000; // 0.5 s
const PEAK_CEILING: f32 = 0.944_060_9; // -0.5 dBFS
const SILENCE_FLOOR: f32 = 1.0e-4; // -80 dBFS

struct DummyGuiContext;

impl GuiContextInner for DummyGuiContext {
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

#[derive(Clone, Copy, Debug)]
struct RenderStats {
    peak: f32,
    rms: f32,
    finite: bool,
}

fn preset_params(preset: &Preset) -> FractureParams {
    let params = FractureParamsNicePlug::default();
    let map: Vec<(String, ParamPtr)> = params
        .param_map()
        .into_iter()
        .map(|(id, pointer, _)| (id, pointer))
        .collect();
    let context = DummyGuiContext;
    let setter = ParamSetter::new(&context);
    let applied = apply_preset(preset, &map, &setter);
    assert_eq!(
        applied,
        klyntone_fracture::params::PARAM_COUNT,
        "{} applied only {applied} parameters",
        preset.name
    );
    params.snapshot()
}

fn render_preset(preset: &Preset) -> RenderStats {
    let params = preset_params(preset);
    let shared = Arc::new(SharedState::new());
    let mut engine = Engine::new(shared);
    engine.set_params(params);
    engine.prepare(SAMPLE_RATE, BLOCK);
    engine.set_transport(TransportSnapshot {
        playing: false,
        tempo_bpm: 120.0,
        tempo_valid: false,
        sample_rate: SAMPLE_RATE,
        ..TransportSnapshot::default()
    });

    let total = SECONDS * SAMPLE_RATE as usize;
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut peak = 0.0_f32;
    let mut sum_squares = 0.0_f64;
    let mut sample_count = 0usize;
    let mut finite = true;
    let mut next_onset = 0usize;
    let mut note_serial = 0i32;
    let mut pending_offs: Vec<(usize, u8, i32)> = Vec::new();

    let mut block_start = 0usize;
    while block_start < total {
        let frames = BLOCK.min(total - block_start);
        let block_end = block_start + frames;
        left[..frames].fill(0.0);
        right[..frames].fill(0.0);

        let mut events: Vec<SynthEvent> = Vec::new();
        while next_onset < block_end {
            let timing = (next_onset - block_start) as u32;
            for (index, note) in CHORD.iter().enumerate() {
                let note_id = note_serial + index as i32;
                events.push(SynthEvent::NoteOn {
                    timing,
                    note: *note,
                    velocity: 0.9,
                    channel: 0,
                    note_id,
                });
                pending_offs.push((next_onset + ONSET_INTERVAL / 2, *note, note_id));
            }
            note_serial += CHORD.len() as i32;
            next_onset += ONSET_INTERVAL;
        }
        let mut remaining_offs = Vec::with_capacity(pending_offs.len());
        for (off_at, note, note_id) in pending_offs.drain(..) {
            if off_at < block_end {
                events.push(SynthEvent::NoteOff {
                    timing: (off_at.saturating_sub(block_start)) as u32,
                    note,
                    channel: 0,
                    note_id,
                });
            } else {
                remaining_offs.push((off_at, note, note_id));
            }
        }
        pending_offs = remaining_offs;
        events.sort_by_key(|event| event.timing());

        engine.process_block(&mut left[..frames], &mut right[..frames], frames, &events);

        for index in 0..frames {
            for sample in [left[index], right[index]] {
                if !sample.is_finite() {
                    finite = false;
                } else {
                    peak = peak.max(sample.abs());
                    sum_squares += f64::from(sample) * f64::from(sample);
                    sample_count += 1;
                }
            }
        }
        block_start += frames;
    }

    assert!(finite, "{} produced NaN/Inf", preset.name);
    let rms = if sample_count > 0 {
        (sum_squares / sample_count as f64).sqrt() as f32
    } else {
        0.0
    };
    RenderStats { peak, rms, finite }
}

fn lin_to_db(peak: f32) -> f32 {
    if peak > 0.0 {
        20.0 * peak.log10()
    } else {
        f32::NEG_INFINITY
    }
}

#[test]
fn all_presets_render_finite_audible_and_with_headroom() {
    assert_eq!(presets().len(), 14);
    for preset in presets() {
        let stats = render_preset(preset);
        assert!(stats.finite, "{} produced non-finite samples", preset.name);
        assert!(
            stats.peak > SILENCE_FLOOR,
            "{} rendered silence (peak {} dBFS)",
            preset.name,
            lin_to_db(stats.peak)
        );
        assert!(
            stats.peak <= PEAK_CEILING,
            "{} peaks at {:.2} dBFS, above -0.5 dBFS",
            preset.name,
            lin_to_db(stats.peak)
        );
        assert!(
            stats.rms > 0.0 && stats.rms.is_finite(),
            "{} has invalid RMS",
            preset.name
        );
        println!(
            "{:<16} peak {:.2} dBFS  rms {:.2} dBFS",
            preset.name,
            lin_to_db(stats.peak),
            lin_to_db(stats.rms)
        );
    }
}

#[test]
fn signature_presets_render_inside_the_contract() {
    for name in ["Temporal Shatter", "Torn Steel", "Gravity Well"] {
        let preset = presets()
            .iter()
            .find(|preset| preset.name == name)
            .unwrap_or_else(|| panic!("missing preset {name}"));
        let stats = render_preset(preset);
        assert!(stats.finite, "{name} produced non-finite samples");
        assert!(
            stats.peak > SILENCE_FLOOR,
            "{name} rendered silence (peak {})",
            stats.peak
        );
        assert!(
            stats.peak <= PEAK_CEILING,
            "{name} peaks at {:.2} dBFS, above -0.5 dBFS",
            lin_to_db(stats.peak)
        );
        assert!(
            lin_to_db(stats.rms) > -50.0,
            "{name} RMS {:.2} dBFS is too low",
            lin_to_db(stats.rms)
        );
    }
}

#[test]
fn rendering_a_preset_is_repeatable() {
    let preset = presets()
        .iter()
        .find(|preset| preset.name == "Temporal Shatter")
        .expect("Temporal Shatter present");
    let first = render_preset(preset);
    let second = render_preset(preset);
    assert_eq!(first.peak.to_bits(), second.peak.to_bits());
    assert_eq!(first.rms.to_bits(), second.rms.to_bits());
}
