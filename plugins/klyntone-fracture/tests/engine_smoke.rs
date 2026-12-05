//! WP2 engine smoke tests: silence with the four stubs, the deterministic test
//! oscillator, sample-accurate splitting, variable blocks, oversampling
//! latency, telemetry, determinism and real-time source hygiene.

use std::sync::Arc;

use klyntone_fracture::dsp::{
    Engine, MAX_BLOCK_FRAMES, SharedState, SynthEvent, TransportSnapshot, UiCommand,
};
use klyntone_fracture::params::FractureParams;

fn params_1x() -> FractureParams {
    let mut params = FractureParams::default();
    params.adv.oversample = 0;
    params
}

fn engine_with(params: FractureParams, block: usize) -> Engine {
    let shared = Arc::new(SharedState::new());
    let mut engine = Engine::new(shared);
    engine.set_params(params);
    engine.prepare(48_000.0, block);
    engine
}

fn note_on(note: u8, timing: u32) -> SynthEvent {
    SynthEvent::NoteOn {
        timing,
        note,
        velocity: 0.9,
        channel: 0,
        note_id: note as i32,
    }
}

fn render(engine: &mut Engine, frames: usize, events: &[SynthEvent]) -> (Vec<f32>, Vec<f32>) {
    let mut left = vec![0.0_f32; frames];
    let mut right = vec![0.0_f32; frames];
    engine.process_block(&mut left, &mut right, frames, events);
    (left, right)
}

fn peak(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .chain(right.iter())
        .fold(0.0_f32, |value, sample| value.max(sample.abs()))
}

#[test]
fn stubs_render_silence_without_params() {
    let shared = Arc::new(SharedState::new());
    let mut engine = Engine::new(shared);
    engine.prepare(48_000.0, 512);
    let (left, right) = render(&mut engine, 512, &[]);
    assert!(left.iter().all(|sample| *sample == 0.0));
    assert!(right.iter().all(|sample| *sample == 0.0));
    assert_eq!(engine.active_voice_count(), 0);
    assert!(!engine.tail_active());
    assert_eq!(engine.latency_samples(), 0);
}

#[test]
fn test_tone_is_audible_finite_and_published() {
    let mut engine = engine_with(params_1x(), 512);
    engine.set_test_tone(true);
    let (left, right) = render(&mut engine, 512, &[note_on(60, 0)]);
    assert!(peak(&left, &right) > 1e-3);
    assert!(
        left.iter()
            .chain(right.iter())
            .all(|sample| sample.is_finite())
    );
    assert_eq!(engine.active_voice_count(), 1);
    assert!(engine.tail_active());
    assert!(engine.shared().peaks().0 > 0.0);
    assert!(engine.shared().cpu().is_finite());
    assert!(engine.shared().voice_mask(0) != 0);
}

#[test]
fn events_are_applied_at_their_sample_offset() {
    let mut engine = engine_with(params_1x(), 512);
    engine.set_test_tone(true);
    let (left, _right) = render(&mut engine, 512, &[note_on(60, 256)]);
    assert!(left[..256].iter().all(|sample| *sample == 0.0));
    assert!(left[256..].iter().any(|sample| sample.abs() > 1e-6));
}

#[test]
fn every_block_size_from_one_to_max_is_safe() {
    let mut engine = engine_with(params_1x(), MAX_BLOCK_FRAMES);
    engine.set_test_tone(true);
    let mut sizes = vec![
        1usize, 2, 3, 7, 15, 16, 17, 31, 63, 127, 255, 511, 1023, 2047, 2048,
    ];
    sizes.sort_unstable();
    for size in sizes {
        let (left, right) = render(&mut engine, size, &[]);
        assert!(
            left.iter()
                .chain(right.iter())
                .all(|sample| sample.is_finite())
        );
    }
    // A note after the sweep still renders.
    let (left, right) = render(&mut engine, 512, &[note_on(72, 0)]);
    assert!(peak(&left, &right) > 0.0);
}

#[test]
fn oversized_blocks_are_subdivided() {
    let mut engine = engine_with(params_1x(), 512);
    engine.set_test_tone(true);
    let (left, right) = render(&mut engine, MAX_BLOCK_FRAMES * 2, &[note_on(60, 0)]);
    assert!(
        left.iter()
            .chain(right.iter())
            .all(|sample| sample.is_finite())
    );
    assert!(peak(&left, &right) > 1e-3);
}

#[test]
fn transport_falls_back_to_120_bpm() {
    let mut engine = engine_with(params_1x(), 512);
    engine.set_transport(TransportSnapshot {
        tempo_valid: false,
        tempo_bpm: 0.0,
        ..TransportSnapshot::default()
    });
    render(&mut engine, 64, &[]);
    assert!((engine.shared().tempo() - 120.0).abs() < 1e-6);

    engine.set_transport(TransportSnapshot {
        playing: true,
        tempo_valid: true,
        tempo_bpm: 90.0,
        position_valid: true,
        pos_beats: 4.0,
        ..TransportSnapshot::default()
    });
    render(&mut engine, 64, &[]);
    assert!((engine.shared().tempo() - 90.0).abs() < 1e-6);
}

#[test]
fn latency_matches_the_oversampling_factor() {
    for (setting, expected) in [(0, 0), (1, 50), (2, 50)] {
        let mut params = FractureParams::default();
        params.adv.oversample = setting;
        let engine = engine_with(params, 512);
        assert_eq!(
            engine.oversample(),
            if setting == 0 {
                1
            } else if setting == 1 {
                2
            } else {
                4
            }
        );
        assert_eq!(engine.latency_samples(), expected);
    }
}

#[test]
fn telemetry_reports_voices_peaks_and_freeze() {
    let mut engine = engine_with(params_1x(), 512);
    engine.set_test_tone(true);
    let (left, right) = render(
        &mut engine,
        512,
        &[note_on(60, 0), note_on(64, 0), note_on(67, 0)],
    );
    assert_eq!(engine.shared().active_voice_count(), 3);
    assert_eq!(engine.active_voice_count(), 3);
    assert!(peak(&left, &right) > 1e-3);
    assert!(engine.shared().peaks().0 > 0.0);
    assert!(!engine.shared().freeze_active());
    assert!(engine.shared().dropped_events() == 0);
}

#[test]
fn sustain_event_holds_then_releases_notes() {
    // Short modal decay so the release tail finishes inside the test, without
    // weakening the assertion that CC64 holds and then releases the voice.
    let mut params = params_1x();
    params.cr.decay_s = 0.15;
    params.cr.bow = 0.0;
    params.ca.on = false;
    params.pt.on = false;
    params.tc.on = false;
    params.chain.reverb_on = false;
    params.chain.chorus_on = false;
    let mut engine = engine_with(params, 512);
    render(&mut engine, 64, &[note_on(60, 0)]);
    assert_eq!(engine.active_voice_count(), 1);

    render(
        &mut engine,
        64,
        &[
            SynthEvent::Sustain {
                timing: 0,
                down: true,
            },
            SynthEvent::NoteOff {
                timing: 0,
                note: 60,
                channel: 0,
                note_id: 60,
            },
        ],
    );
    assert_eq!(engine.active_voice_count(), 1, "pedal must hold the note");

    render(
        &mut engine,
        64,
        &[SynthEvent::Sustain {
            timing: 0,
            down: false,
        }],
    );
    render(&mut engine, 48_000, &[]);
    assert_eq!(engine.active_voice_count(), 0);
}

#[test]
fn excess_events_are_counted_and_freeze_is_published() {
    let mut params = params_1x();
    params.tc.freeze = true;
    let mut engine = engine_with(params, 512);
    let mut events = Vec::new();
    for index in 0..(klyntone_fracture::dsp::MAX_EVENTS + 1) {
        events.push(SynthEvent::NoteOn {
            timing: 0,
            note: (index % 128) as u8,
            velocity: 0.5,
            channel: 0,
            note_id: index as i32,
        });
    }
    render(&mut engine, 512, &events);
    assert_eq!(engine.shared().dropped_events(), 1);
    assert!(engine.shared().freeze_active());
}

#[test]
fn panic_silences_the_engine_and_clears_tail() {
    let mut engine = engine_with(params_1x(), 512);
    engine.set_test_tone(true);
    render(&mut engine, 512, &[note_on(60, 0)]);
    assert_eq!(engine.active_voice_count(), 1);
    engine.shared().send(UiCommand::Panic);
    render(&mut engine, 512, &[]);
    assert_eq!(engine.active_voice_count(), 0);
    assert!(!engine.tail_active());
}

#[test]
fn stealing_does_not_produce_large_discontinuities() {
    // Measure the steal fade itself: the deterministic test tone is the only
    // source, so no source-engine phase reset can mask or inflate the result.
    let mut params = params_1x();
    params.df.on = false;
    params.cr.on = false;
    params.ca.on = false;
    params.pt.on = false;
    params.tc.on = false;
    params.chain.reverb_on = false;
    params.chain.chorus_on = false;
    let mut engine = engine_with(params, 512);
    engine.set_test_tone(true);
    let mut left_all = Vec::new();
    let mut right_all = Vec::new();
    let mut events = Vec::new();
    for note in 60..76 {
        events.push(note_on(note, 0));
    }
    let (left, right) = render(&mut engine, 1024, &events);
    left_all.extend(left);
    right_all.extend(right);

    events.clear();
    for note in 76..92 {
        events.push(note_on(note, 0));
    }
    let (left, right) = render(&mut engine, 1024, &events);
    left_all.extend(left);
    right_all.extend(right);

    let max_diff = [&left_all, &right_all]
        .into_iter()
        .flat_map(|channel| channel.windows(2))
        .fold(0.0_f32, |value, pair| value.max((pair[1] - pair[0]).abs()));
    assert!(max_diff <= 0.05, "discontinuity {max_diff} exceeds 0.05");
    assert_eq!(engine.active_voice_count(), 16);
}

#[test]
fn rendering_is_bit_for_bit_deterministic() {
    let mut events = Vec::new();
    for note in [48, 55, 60, 64, 67, 72] {
        events.push(note_on(note, 0));
    }
    let mut first = engine_with(params_1x(), 512);
    let mut second = engine_with(params_1x(), 512);
    first.set_test_tone(true);
    second.set_test_tone(true);

    let mut first_all = Vec::new();
    let mut second_all = Vec::new();
    for _ in 0..8 {
        let (left, right) = render(&mut first, 512, &events);
        first_all.extend(left);
        first_all.extend(right);
        let (left, right) = render(&mut second, 512, &events);
        second_all.extend(left);
        second_all.extend(right);
        events.clear();
    }
    assert_eq!(first_all, second_all);
}

#[test]
fn audio_sources_do_not_allocate_or_lock() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src/dsp");
    let files = [
        "mod.rs",
        "engine.rs",
        "voice.rs",
        "voice_manager.rs",
        "shared.rs",
        "engines/digital_fracture.rs",
        "engines/cinematic_resonance.rs",
        "engines/cosmic_atmosphere.rs",
        "engines/procedural_transient.rs",
        "temporal/mod.rs",
    ];
    let forbidden = [
        "Vec<",
        "Box<",
        "String",
        "Mutex",
        "RwLock",
        "println!",
        "format!",
        "std::fs",
        "std::net",
        "std::thread",
        "unsafe",
    ];
    for file in files {
        let path = format!("{root}/{file}");
        let source = std::fs::read_to_string(&path).expect("read audio source");
        for (number, line) in source.lines().enumerate() {
            let code = match line.find("//") {
                Some(index) => &line[..index],
                None => line,
            };
            for token in forbidden {
                assert!(
                    !code.contains(token),
                    "{file}:{} contains forbidden `{token}`: {line}",
                    number + 1
                );
            }
        }
    }
}
