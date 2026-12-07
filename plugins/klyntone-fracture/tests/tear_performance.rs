//! T6 polyphony/CPU guard for the per-voice Saw Tear.
//!
//! Renders 16 simultaneous notes with `id_tearing = 1.0` for five seconds at
//! 48 kHz in 512-frame blocks through the real `VoiceManager`. The manager caps
//! the tear at eight voices, so the test asserts that budget, that the output
//! stays finite, and that the render runs faster than real time.
//!
//! The engine chain (identity, collapse, drive/EQ/chorus/reverb/limiter) is
//! covered by `tests/performance.rs`; this guard isolates the per-voice
//! DF+tear cost so the limit and the realtime floor are not hidden by unrelated
//! global effects.
//!
//! ```text
//! cargo test --release --test tear_performance -- --nocapture
//! ```

use std::sync::Arc;
use std::time::Instant;

use klyntone_fracture::dsp::{NoteContext, SharedState, TemporalModulation, VoiceManager};
use klyntone_fracture::params::FractureParams;

const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK: usize = 512;
const SECONDS: f64 = 5.0;
const TEAR_VOICE_LIMIT: usize = 8;
/// Conservative floor: the release build should land far above this. Keeping
/// the bar low avoids flakes on shared CI runners while still failing if the
/// tear path collapses into a pathological slowdown.
const MIN_REALTIME_FACTOR: f64 = 5.0;

const VOICES: [u8; 16] = [
    36, 38, 40, 41, 43, 45, 47, 48, 50, 52, 53, 55, 57, 59, 60, 62,
];

fn tear_params() -> FractureParams {
    let mut params = FractureParams::default();
    params.main.voice_count = 16;
    // Saw Tear identity mapping from the T5 preset family.
    params.identity.tearing = 1.0;
    params.identity.metallic = 0.72;
    params.identity.density = 0.50;
    params.identity.shatter = 0.32;
    params.identity.instability = 0.20;
    params.identity.evolution = 0.30;
    params.identity.resonance = 0.60;
    // The guard measures the voice path, not the global chain.
    params.cr.on = false;
    params.ca.on = false;
    params.pt.on = false;
    params.tm.on = false;
    params.tc.on = false;
    params.adv.oversample = 0;
    params.adv.quality = 0;
    params.adv.resonator_modes = 4;
    params
}

#[test]
fn sixteen_voice_saw_tear_stays_within_budget() {
    let params = tear_params();
    let shared = Arc::new(SharedState::new());
    let mut manager = VoiceManager::new();
    manager.set_params(&params);
    manager.prepare(SAMPLE_RATE, 1);
    let mut modulation = TemporalModulation::new(0x7A11_9E3D);
    modulation.prepare(SAMPLE_RATE);

    for &note in &VOICES {
        let ctx = NoteContext {
            note,
            velocity: 0.85,
            channel: 0,
            note_id: note as i32,
            tuning_semitones: 0.0,
            timbre: 0.5,
            pressure: 0.0,
            seed: 0,
        };
        manager.note_on(ctx, &params);
    }

    let total = (SECONDS * f64::from(SAMPLE_RATE)) as usize;
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut rendered = 0usize;
    let mut finite = true;
    let mut max_tear_voices = 0usize;
    let mut max_active_voices = 0usize;

    let started = Instant::now();
    let transport = klyntone_fracture::dsp::TransportSnapshot {
        playing: false,
        tempo_bpm: 120.0,
        tempo_valid: false,
        sample_rate: SAMPLE_RATE,
        ..klyntone_fracture::dsp::TransportSnapshot::default()
    };
    while rendered < total {
        let frames = BLOCK.min(total - rendered);
        left[..frames].fill(0.0);
        right[..frames].fill(0.0);
        modulation.update(&transport, &params.tm, frames);
        manager.render_add(
            &mut left[..frames],
            &mut right[..frames],
            frames,
            &params,
            &modulation,
        );
        manager.publish_to(&shared);
        finite &= left[..frames]
            .iter()
            .chain(&right[..frames])
            .all(|sample| sample.is_finite());
        max_tear_voices = max_tear_voices.max(shared.tear_voice_count());
        max_active_voices = max_active_voices.max(manager.active_count());
        rendered += frames;
    }
    let elapsed = started.elapsed().as_secs_f64();
    let realtime_factor = SECONDS / elapsed;

    println!(
        "tear performance: {:.3} s wall, {:.2}x realtime, {max_active_voices} voices, max {max_tear_voices} tears",
        elapsed, realtime_factor
    );

    assert!(finite, "the 16-voice tear render produced NaN/Inf");
    assert_eq!(
        max_active_voices,
        VOICES.len(),
        "not all notes were allocated"
    );
    assert!(
        max_tear_voices > 0,
        "the tear path never reported an active voice"
    );
    assert!(
        max_tear_voices <= TEAR_VOICE_LIMIT,
        "tear voice count {max_tear_voices} exceeded the {TEAR_VOICE_LIMIT}-voice budget"
    );
    assert!(
        realtime_factor > MIN_REALTIME_FACTOR,
        "realtime factor {realtime_factor:.2} is below the {MIN_REALTIME_FACTOR:.1}x floor"
    );
}
