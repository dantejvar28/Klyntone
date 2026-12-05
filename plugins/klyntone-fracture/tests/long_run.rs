//! WP14 long-run stability: continuous 16-voice audio with maximum modal
//! resonance, maximum collapse feedback and freeze engaged partway through.
//!
//! `#[ignore]` because these tests render minutes of audio; CI may run them
//! nightly. The default release soak is 10 minutes. `FRACTURE_SOAK_SECONDS`
//! overrides the second test for a shorter local pass (for example 60):
//!
//! ```sh
//! cargo test --release --test long_run -- --ignored --nocapture --test-threads=1
//! FRACTURE_SOAK_SECONDS=60 \
//!   cargo test --release --test long_run ten_minute_soak -- --ignored --nocapture --test-threads=1
//! ```

use std::sync::Arc;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::FractureParams;

const SAMPLE_RATE: usize = 48_000;
const BLOCK: usize = 512;

const VOICES: [u8; 16] = [
    36, 38, 40, 41, 43, 45, 47, 48, 50, 52, 53, 55, 57, 59, 60, 62,
];

fn soak_params() -> FractureParams {
    let mut params = FractureParams::default();
    params.df.on = true;
    params.df.level = 0.7;
    params.df.fracture = 0.4;
    params.df.fold = 0.3;
    params.cr.on = true;
    params.cr.level = 0.55;
    params.cr.resonance = 0.85;
    params.cr.decay_s = 12.0;
    params.ca.on = true;
    params.ca.level = 0.3;
    params.ca.voices = 4;
    params.pt.on = true;
    params.pt.level = 0.4;
    params.tm.on = true;
    params.tc.on = true;
    params.tc.amount = 0.7;
    params.tc.mix = 0.5;
    params.tc.feedback = 0.95;
    params.tc.freeze = false;
    params.tc.freeze_amount = 0.7;
    params.chain.chorus_on = true;
    params.chain.reverb_on = true;
    params.chain.reverb_mix = 0.4;
    params.chain.reverb_decay_s = 12.0;
    params.main.voice_count = 16;
    params.main.master_gain = -6.0;
    params.main.limiter_on = true;
    params.main.limiter_ceiling_db = -1.0;
    params.adv.resonator_modes = 16;
    params.adv.quality = 2; // effective 16 modes
    params.adv.oversample = 1; // 2x
    params
}

fn note_events() -> Vec<SynthEvent> {
    VOICES
        .iter()
        .map(|&note| SynthEvent::NoteOn {
            timing: 0,
            note,
            velocity: 0.85,
            channel: 0,
            note_id: note as i32,
        })
        .collect()
}

struct Stats {
    peak: f32,
    rms: f32,
    max_abs_diff: f32,
    dc_offset: f32,
    finite: bool,
    out_of_range: usize,
    nan_samples: usize,
    active_voices: usize,
    tail_active: bool,
}

fn run_soak(seconds: usize, freeze_at_seconds: usize, label: &str) -> Stats {
    assert!(
        seconds > freeze_at_seconds,
        "freeze must happen during the soak"
    );
    let mut settings = soak_params();
    let mut engine = Engine::new(Arc::new(SharedState::new()));
    engine.set_params(settings);
    engine.prepare(SAMPLE_RATE as f32, BLOCK);
    engine.set_transport(TransportSnapshot {
        playing: false,
        tempo_bpm: 120.0,
        tempo_valid: false,
        sample_rate: SAMPLE_RATE as f32,
        ..TransportSnapshot::default()
    });

    let total = seconds * SAMPLE_RATE;
    let freeze_frame = freeze_at_seconds * SAMPLE_RATE;
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut peak = 0.0_f32;
    let mut sum_squares = 0.0_f64;
    let mut sum = 0.0_f64;
    let mut count = 0usize;
    let mut max_abs_diff = 0.0_f32;
    let mut finite = true;
    let mut nan_samples = 0usize;
    let mut out_of_range = 0usize;
    let mut rendered = 0usize;
    let mut previous_frame = 0.0_f32;
    let mut froze = false;
    let events = note_events();
    let mut first_block = true;
    // Per-second means: the soak holds notes, so the overall mean is not the
    // AQ-03 release-window DC. Reporting the final second keeps the value
    // comparable while the test still fails on any NaN or clipping.
    let mut second_sums = vec![0.0_f64; seconds];
    let mut second_counts = vec![0usize; seconds];

    while rendered < total {
        let frames = BLOCK.min(total - rendered);
        if !froze && rendered >= freeze_frame {
            settings.tc.freeze = true;
            engine.set_params(settings);
            froze = true;
        }
        engine.process_block(
            &mut left[..frames],
            &mut right[..frames],
            frames,
            if first_block { &events } else { &[] },
        );
        first_block = false;
        for index in 0..frames {
            let second = ((rendered + index) / SAMPLE_RATE).min(seconds - 1);
            for &sample in &[left[index], right[index]] {
                if sample.is_finite() {
                    peak = peak.max(sample.abs());
                    sum_squares += f64::from(sample) * f64::from(sample);
                    sum += f64::from(sample);
                    count += 1;
                    second_sums[second] += f64::from(sample);
                    second_counts[second] += 1;
                    if sample.abs() > 1.0 {
                        out_of_range += 1;
                    }
                } else {
                    finite = false;
                    nan_samples += 1;
                }
            }
            max_abs_diff = max_abs_diff.max((left[index] - previous_frame).abs());
            previous_frame = left[index];
        }
        rendered += frames;
    }

    let rms = (sum_squares / count as f64).sqrt() as f32;
    let dc_offset = (sum / count as f64) as f32;
    let last_second_dc = if second_counts[seconds - 1] > 0 {
        (second_sums[seconds - 1] / second_counts[seconds - 1] as f64) as f32
    } else {
        0.0
    };
    let stats = Stats {
        peak,
        rms,
        max_abs_diff,
        dc_offset,
        finite,
        out_of_range,
        nan_samples,
        active_voices: engine.active_voice_count(),
        tail_active: engine.tail_active(),
    };
    println!(
        "{} soak ({} s): peak {:.2} dBFS  rms {:.2} dBFS  max Δ {:.4}  \
         DC mean {:.2} dBFS  DC final second {:.2} dBFS  voices {}  tail {}  \
         out-of-range {}  non-finite {}",
        label,
        seconds,
        20.0 * stats.peak.log10(),
        20.0 * stats.rms.log10(),
        stats.max_abs_diff,
        20.0 * stats.dc_offset.abs().log10(),
        20.0 * last_second_dc.abs().log10(),
        stats.active_voices,
        stats.tail_active,
        stats.out_of_range,
        stats.nan_samples
    );

    assert!(
        stats.finite,
        "soak produced {nan_samples} non-finite samples"
    );
    assert_eq!(stats.out_of_range, 0, "soak produced clipping samples");
    assert!(stats.peak > 0.0, "soak rendered silence");
    assert!(
        stats.peak <= 1.0,
        "soak peak {:.4} exceeds full scale",
        stats.peak
    );
    stats
}

#[test]
#[ignore = "renders 30 seconds of audio; run nightly or explicitly"]
fn thirty_second_soak_stays_finite_and_clipped_free() {
    run_soak(30, 10, "30 s");
}

#[test]
#[ignore = "renders the 10-minute release soak (FRACTURE_SOAK_SECONDS overrides); run nightly or explicitly"]
fn ten_minute_soak_stays_finite_and_clipped_free() {
    let seconds = std::env::var("FRACTURE_SOAK_SECONDS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(600);
    let freeze_at = (seconds / 10).max(1);
    run_soak(seconds, freeze_at, "release");
}
