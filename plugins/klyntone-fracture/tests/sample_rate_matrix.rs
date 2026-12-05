//! WP14 sample-rate matrix (I-SR-01): every supported host rate and a spread
//! of block sizes must render finite, audible stereo audio through the full
//! engine.
//!
//! ```sh
//! cargo test --release --test sample_rate_matrix -- --nocapture
//! FRACTURE_SR=96000 FRACTURE_BLOCK=512 \
//!   cargo test --release --test sample_rate_matrix -- --nocapture
//! ```
//!
//! `FRACTURE_SR` and `FRACTURE_BLOCK` are comma-separated filters, matching the
//! test plan. The default matrix is 44.1/48/96/192 kHz × 1/64/512/2048 frames.
//! Pitch/envelope threshold checks are covered by the DSP unit tests; this test
//! owns the host-rate/block-size compatibility contract.

use std::sync::Arc;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::FractureParams;

const RATES: [usize; 4] = [44_100, 48_000, 96_000, 192_000];
const BLOCKS: [usize; 4] = [1, 64, 512, 2048];
const RENDER_SECONDS: f32 = 0.10;
const SILENCE_FLOOR: f32 = 1.0e-4; // -80 dBFS

fn parse_filter(name: &str) -> Option<Vec<usize>> {
    let raw = std::env::var(name).ok()?;
    let values: Vec<usize> = raw
        .split(',')
        .filter_map(|part| part.trim().parse::<usize>().ok())
        .collect();
    if values.is_empty() {
        None
    } else {
        Some(values)
    }
}

fn selected(defaults: &[usize], env_name: &str) -> Vec<usize> {
    match parse_filter(env_name) {
        Some(values) => values,
        None => defaults.to_vec(),
    }
}

fn matrix_params() -> FractureParams {
    let mut params = FractureParams::default();
    params.df.on = true;
    params.df.level = 0.7;
    params.df.fracture = 0.35;
    params.df.fold = 0.2;
    params.cr.on = true;
    params.cr.level = 0.5;
    params.cr.resonance = 0.5;
    params.ca.on = true;
    params.ca.level = 0.25;
    params.pt.on = true;
    params.pt.level = 0.4;
    params.tm.on = true;
    params.tc.on = true;
    params.tc.mix = 0.3;
    params.tc.feedback = 0.45;
    params.chain.chorus_on = true;
    params.chain.reverb_on = true;
    params.chain.reverb_mix = 0.3;
    params.main.voice_count = 16;
    params.main.master_gain = -6.0;
    params.main.limiter_on = true;
    params.main.limiter_ceiling_db = -1.0;
    params.adv.resonator_modes = 8;
    params.adv.quality = 1;
    params.adv.oversample = 1; // 2x, exercises the decimator at every rate
    params.ca.voices = 2;
    params
}

fn note_on(note: u8, timing: u32) -> SynthEvent {
    SynthEvent::NoteOn {
        timing,
        note,
        velocity: 0.85,
        channel: 0,
        note_id: note as i32,
    }
}

#[test]
fn sample_rate_matrix_renders_finite_audible_audio() {
    let rates = selected(&RATES, "FRACTURE_SR");
    let blocks = selected(&BLOCKS, "FRACTURE_BLOCK");

    println!(
        "\n| Rate | Block | Frames | Latency | Peak dBFS | RMS dBFS | Non-finite | Out of range | Result |"
    );
    println!("| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |");

    for &rate in &rates {
        for &block in &blocks {
            let mut engine = Engine::new(Arc::new(SharedState::new()));
            engine.set_params(matrix_params());
            engine.prepare(rate as f32, block);
            engine.set_transport(TransportSnapshot {
                playing: false,
                tempo_bpm: 120.0,
                tempo_valid: false,
                sample_rate: rate as f32,
                ..TransportSnapshot::default()
            });
            assert_eq!(engine.sample_rate(), rate as f32);

            let total = (rate as f32 * RENDER_SECONDS) as usize;
            let mut left = vec![0.0_f32; block];
            let mut right = vec![0.0_f32; block];
            let mut peak = 0.0_f32;
            let mut sum_squares = 0.0_f64;
            let mut count = 0usize;
            let mut non_finite = 0usize;
            let mut out_of_range = 0usize;
            let mut rendered = 0usize;
            let mut first_block = true;

            while rendered < total {
                let frames = block.min(total - rendered);
                let events: &[SynthEvent] = if first_block {
                    &[note_on(60, 0), note_on(64, 0), note_on(67, 0)]
                } else {
                    &[]
                };
                left[..frames].fill(0.0);
                right[..frames].fill(0.0);
                engine.process_block(&mut left[..frames], &mut right[..frames], frames, events);
                first_block = false;

                for &sample in left[..frames].iter().chain(&right[..frames]) {
                    if sample.is_finite() {
                        peak = peak.max(sample.abs());
                        sum_squares += f64::from(sample) * f64::from(sample);
                        count += 1;
                        if sample.abs() > 1.0 {
                            out_of_range += 1;
                        }
                    } else {
                        non_finite += 1;
                    }
                }
                rendered += frames;
            }

            let rms = if count > 0 {
                (sum_squares / count as f64).sqrt() as f32
            } else {
                0.0
            };
            let peak_db = 20.0 * peak.log10();
            let rms_db = 20.0 * rms.log10();
            println!(
                "| {} | {} | {} | {} | {:.2} | {:.2} | {} | {} | {} |",
                rate,
                block,
                total,
                engine.latency_samples(),
                peak_db,
                rms_db,
                non_finite,
                out_of_range,
                if non_finite == 0 && out_of_range == 0 && peak > SILENCE_FLOOR {
                    "pass"
                } else {
                    "FAIL"
                }
            );

            assert_eq!(non_finite, 0, "{rate} Hz / {block} frames produced NaN/Inf");
            assert_eq!(
                out_of_range, 0,
                "{rate} Hz / {block} frames produced samples outside [-1, 1]"
            );
            assert!(
                peak > SILENCE_FLOOR,
                "{rate} Hz / {block} frames rendered silence (peak {peak_db:.2} dBFS)"
            );
            assert!(
                peak <= 1.0,
                "{rate} Hz / {block} frames exceeded full scale ({peak_db:.2} dBFS)"
            );
        }
    }
    println!();
}
