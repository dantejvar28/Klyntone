//! WP14 preset/state cycling (L-02): 100 preset changes while the engine is
//! running must stay finite, audible, recover from the preset-epoch reset and
//! perform no heap allocation in the apply + render path.
//!
//! ```sh
//! cargo test --release --test preset_cycles -- --nocapture --test-threads=1
//! ```
//!
//! The test installs a counting global allocator for this test binary only.
//! The preset map, engine buffers and audio vectors are allocated before the
//! measured region; the 100 apply/render iterations must add zero allocations.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nice_plug::context::gui::GuiContextInner;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::*;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::{FractureParamsNicePlug, PARAM_COUNT};
use klyntone_fracture::presets::{apply_preset, presets};

const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK: usize = 512;
const CYCLES: usize = 100;
const SILENCE_FLOOR: f32 = 1.0e-4; // -80 dBFS

struct CountingAllocator;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL_ALLOCATOR: CountingAllocator = CountingAllocator;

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
            version: env!("CARGO_PKG_VERSION").to_owned(),
            params: Default::default(),
            fields: Default::default(),
        }
    }

    fn set_state(&self, _state: PluginState) {}

    fn request_restart(&self) {}
}

fn note_on(note: u8, timing: u32, note_id: i32) -> SynthEvent {
    SynthEvent::NoteOn {
        timing,
        note,
        velocity: 0.85,
        channel: 0,
        note_id,
    }
}

fn block_is_finite(left: &[f32], right: &[f32]) -> bool {
    left.iter()
        .chain(right.iter())
        .all(|sample| sample.is_finite())
}

fn block_peak(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .chain(right.iter())
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
}

#[test]
fn one_hundred_preset_changes_do_not_nan_stick_or_allocate() {
    let bank = presets();
    // Init + 13 design presets.
    assert_eq!(bank.len(), 14);

    let params = FractureParamsNicePlug::default();
    let map: Vec<(String, ParamPtr)> = params
        .param_map()
        .into_iter()
        .map(|(id, pointer, _)| (id, pointer))
        .collect();
    assert_eq!(map.len(), PARAM_COUNT);
    let context = DummyGuiContext;
    let setter = ParamSetter::new(&context);

    let shared = Arc::new(SharedState::new());
    let mut engine = Engine::new(Arc::clone(&shared));
    engine.set_params(params.snapshot());
    engine.prepare(SAMPLE_RATE, BLOCK);
    engine.set_transport(TransportSnapshot {
        playing: false,
        tempo_bpm: 120.0,
        tempo_valid: false,
        sample_rate: SAMPLE_RATE,
        ..TransportSnapshot::default()
    });

    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut peak_overall = 0.0_f32;
    let mut cycles_with_audio = 0usize;

    // Warm up the paths once so the measured region does not include the first
    // lazy initialization of any parameter or engine state.
    let warmup = &bank[0];
    assert_eq!(apply_preset(warmup, &map, &setter), PARAM_COUNT);
    engine.set_params(params.snapshot());
    shared.bump_preset_epoch();
    engine.process_block(
        &mut left,
        &mut right,
        BLOCK,
        &[note_on(60, 0, 60), note_on(64, 0, 64)],
    );
    shared.bump_preset_epoch();
    engine.process_block(&mut left, &mut right, BLOCK, &[]);

    ALLOCATIONS.store(0, Ordering::Relaxed);

    for cycle in 0..CYCLES {
        let preset = &bank[cycle % bank.len()];
        let applied = apply_preset(preset, &map, &setter);
        assert_eq!(
            applied, PARAM_COUNT,
            "{} applied only {applied} parameters",
            preset.name
        );
        engine.set_params(params.snapshot());

        // The host bumps the epoch when it loads a preset/state; the engine
        // must reset deterministically on the next block instead of mixing
        // old voices or effect tails.
        shared.bump_preset_epoch();
        left.fill(0.0);
        right.fill(0.0);
        engine.process_block(
            &mut left,
            &mut right,
            BLOCK,
            &[
                note_on(48, 0, 4800),
                note_on(55, 0, 5500),
                note_on(60, 0, 6000),
            ],
        );

        // All factory presets are polyphonic with 16 voices except `Init`,
        // which is mono with one voice. The applied preset state must be the
        // state the engine actually uses.
        let voice_count = preset.value("voice_count").unwrap_or(16.0) as usize;
        let voice_mode = preset.value("voice_mode").unwrap_or(0.0) as i32;
        let expected_voices = if voice_mode == 0 {
            3.min(voice_count)
        } else {
            1
        };
        assert_eq!(
            engine.active_voice_count(),
            expected_voices,
            "cycle {cycle} ({}) lost voices",
            preset.name
        );
        assert!(
            block_is_finite(&left, &right),
            "cycle {cycle} ({}) produced NaN/Inf",
            preset.name
        );
        let peak = block_peak(&left, &right);
        assert!(
            peak > SILENCE_FLOOR,
            "cycle {cycle} ({}) rendered silence",
            preset.name
        );
        assert!(
            peak <= 1.0,
            "cycle {cycle} ({}) exceeded full scale ({peak})",
            preset.name
        );
        peak_overall = peak_overall.max(peak);
        cycles_with_audio += 1;

        // A second epoch with no notes proves the preset reset is not stuck.
        shared.bump_preset_epoch();
        left.fill(0.0);
        right.fill(0.0);
        engine.process_block(&mut left, &mut right, BLOCK, &[]);
        assert_eq!(
            engine.active_voice_count(),
            0,
            "cycle {cycle} ({}) left a stuck voice after the preset reset",
            preset.name
        );
        assert!(
            left.iter().chain(right.iter()).all(|sample| *sample == 0.0),
            "cycle {cycle} ({}) left audio after the preset reset",
            preset.name
        );
    }

    let allocations = ALLOCATIONS.load(Ordering::Relaxed);
    println!(
        "{CYCLES} preset cycles: peak {:.2} dBFS, {cycles_with_audio} audible, \
         {allocations} allocations",
        if peak_overall > 0.0 {
            20.0 * peak_overall.log10()
        } else {
            f32::NEG_INFINITY
        }
    );
    assert_eq!(allocations, 0, "preset apply/render path allocated");
}
