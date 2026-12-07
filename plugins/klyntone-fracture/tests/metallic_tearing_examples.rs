//! Two loudness-matched procedural saw-tearing auditions with a decelerating tremolo.
//!
//! Generate with:
//! `cargo test --release --test metallic_tearing_examples -- --ignored --nocapture`
//!
//! These are original synthesis gestures built from Fracture's oscillators,
//! modal resonator, noise and identity layer. They do not use samples, IRs or
//! audio from the creative reference.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::{
    CaParams, ChainParams, CrParams, DfParams, FractureParams, IdentityParams, MainParams, PtParams,
};

const SAMPLE_RATE: u32 = 48_000;
const BLOCK: usize = 512;
const DURATION_SECONDS: usize = 5;
const NOTE: u8 = 72; // C5; rich upper harmonics without relying on a chord.
const TARGET_RMS_DB: f32 = -20.0;
const PEAK_CAP: f32 = 0.75;

fn output_dir() -> PathBuf {
    PathBuf::from("/tmp/opencode/fracture-tearing-decel")
}

#[derive(Clone, Copy)]
struct Example {
    name: &'static str,
    identity: IdentityParams,
    df: DfParams,
    cr: CrParams,
    ca: CaParams,
    pt: PtParams,
    tremolo: Tremolo,
}

#[derive(Clone, Copy)]
struct Tremolo {
    start_hz: f32,
    end_hz: f32,
    duration_s: f32,
    duty: f32,
    depth: f32,
    curve: f32,
}

fn examples() -> [Example; 2] {
    let source = DfParams {
        on: true,
        level: 0.56,
        pitch: 12.0,
        wave: 0, // Procedural saw source.
        fracture: 0.18,
        fold: 0.18,
        detune: 4.0,
        noise_level: 0.06,
        drive: 0.10,
        ..DfParams::default()
    };
    let air = CaParams {
        on: false,
        level: 0.0,
        noise: 0.0,
        ..CaParams::default()
    };
    let transient = PtParams {
        on: false,
        level: 0.0,
        ..PtParams::default()
    };

    [
        Example {
            name: "01_saw_slowdown",
            // Moderate teeth, clear saw harmonics and cuts that slow gradually.
            identity: IdentityParams {
                fracture: 0.0,
                shatter: 0.0,
                density: 0.50,
                instability: 0.18,
                metallic: 0.72,
                suction: 0.0,
                tearing: 0.82,
                collapse: 0.05,
                evolution: 0.30,
                void: 0.0,
                resonance: 0.56,
            },
            df: DfParams {
                noise_level: 0.10,
                ..source
            },
            cr: CrParams {
                on: true,
                level: 0.46,
                pitch: 12.0,
                material: 2,
                decay_s: 1.1,
                damping: 0.48,
                brightness: 0.78,
                inharmonic: 0.70,
                excitation: 0.82,
                bow: 0.08,
                stretch: 1.15,
                spread: 0.55,
                resonance: 0.56,
                ..CrParams::default()
            },
            ca: air,
            pt: transient,
            tremolo: Tremolo {
                start_hz: 19.0,
                end_hz: 4.2,
                duration_s: 2.7,
                duty: 0.64,
                depth: 0.82,
                curve: 1.45,
            },
        },
        Example {
            name: "02_razor_slowdown",
            // Harder/deeper cuts and brighter, more inharmonic upper shards.
            identity: IdentityParams {
                fracture: 0.0,
                shatter: 0.0,
                density: 0.50,
                instability: 0.35,
                metallic: 0.92,
                suction: 0.0,
                tearing: 0.98,
                collapse: 0.08,
                evolution: 0.48,
                void: 0.0,
                resonance: 0.82,
            },
            df: DfParams {
                fracture: 0.28,
                fold: 0.28,
                noise_level: 0.26,
                ..source
            },
            cr: CrParams {
                on: true,
                level: 0.62,
                pitch: 12.0,
                material: 2,
                decay_s: 2.0,
                damping: 0.30,
                brightness: 0.92,
                inharmonic: 0.94,
                excitation: 0.90,
                bow: 0.0,
                stretch: 1.28,
                spread: 0.68,
                resonance: 0.84,
                ..CrParams::default()
            },
            ca: air,
            pt: transient,
            tremolo: Tremolo {
                start_hz: 26.0,
                end_hz: 3.1,
                duration_s: 3.0,
                duty: 0.52,
                depth: 0.96,
                curve: 1.15,
            },
        },
    ]
}

fn base_params(example: Example) -> FractureParams {
    FractureParams {
        main: MainParams {
            master_gain: -6.0,
            master_width: 1.0,
            limiter_on: true,
            limiter_ceiling_db: -1.0,
            voice_count: 4,
            velocity_sens: 0.55,
            ..MainParams::default()
        },
        df: example.df,
        cr: example.cr,
        ca: example.ca,
        pt: example.pt,
        chain: ChainParams {
            drive: 0.04,
            tone: 0.0,
            eq_low_db: -6.0,
            eq_mid_db: -2.0,
            eq_high_db: 4.0,
            chorus_on: false,
            reverb_on: false,
            ..ChainParams::default()
        },
        identity: example.identity,
        ..FractureParams::default()
    }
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

    let total = DURATION_SECONDS * SAMPLE_RATE as usize;
    let mut left_out = Vec::with_capacity(total);
    let mut right_out = Vec::with_capacity(total);
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut offset = 0usize;
    let mut events = vec![SynthEvent::NoteOn {
        timing: 0,
        note: NOTE,
        velocity: 0.82,
        channel: 0,
        note_id: 1,
    }];

    while offset < total {
        let frames = BLOCK.min(total - offset);
        left[..frames].fill(0.0);
        right[..frames].fill(0.0);
        if offset == SAMPLE_RATE as usize * 3 {
            events.push(SynthEvent::NoteOff {
                timing: 0,
                note: NOTE,
                channel: 0,
                note_id: 1,
            });
        }
        engine.process_block(&mut left[..frames], &mut right[..frames], frames, &events);
        events.clear();
        left_out.extend_from_slice(&left[..frames]);
        right_out.extend_from_slice(&right[..frames]);
        offset += frames;
    }
    (left_out, right_out)
}

fn peak(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .chain(right)
        .fold(0.0_f32, |value, sample| value.max(sample.abs()))
}

fn rms(left: &[f32], right: &[f32]) -> f32 {
    let energy = left
        .iter()
        .chain(right)
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>();
    (energy / (left.len() + right.len()) as f64).sqrt() as f32
}

fn normalize_loudness(left: &mut [f32], right: &mut [f32]) -> f32 {
    let wanted = 10.0_f32.powf(TARGET_RMS_DB / 20.0);
    let current = rms(left, right).max(1.0e-8);
    let gain = (wanted / current).min(PEAK_CAP / peak(left, right).max(1.0e-8));
    for sample in left.iter_mut().chain(right.iter_mut()) {
        *sample *= gain;
    }
    gain
}

fn smoothstep01(value: f32) -> f32 {
    let x = value.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Audition-only amplitude cuts. Rate decelerates nonlinearly; short smooth
/// edges avoid digital clicks while the off portion remains clearly audible.
fn apply_decelerating_tremolo(left: &mut [f32], right: &mut [f32], settings: Tremolo) {
    let duration = settings.duration_s.max(0.1);
    let start = settings.start_hz.max(0.1);
    let end = settings.end_hz.max(0.1);
    let curve = settings.curve.max(0.1);
    for (index, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
        let time = index as f32 / SAMPLE_RATE as f32;
        let phase = if time < duration {
            let u = (time / duration).clamp(0.0, 1.0);
            let exponent = curve + 1.0;
            end * time + (start - end) * duration / exponent * (1.0 - (1.0 - u).powf(exponent))
        } else {
            let exponent = curve + 1.0;
            end * duration + (start - end) * duration / exponent + end * (time - duration)
        };
        let phase = phase + 0.018 * (phase * 2.399_963_1).sin();
        let cycle = phase.rem_euclid(1.0);
        let duty = settings.duty.clamp(0.1, 0.95);
        let edge_phase = (end.max(start) * 0.0015).clamp(0.008, 0.06);
        let gate = if cycle < edge_phase {
            let t = smoothstep01(cycle / edge_phase);
            (1.0 - settings.depth) + settings.depth * t
        } else if cycle < duty - edge_phase {
            1.0
        } else if cycle < duty {
            let t = smoothstep01((cycle - (duty - edge_phase)) / edge_phase);
            1.0 - settings.depth * t
        } else {
            1.0 - settings.depth
        };
        *l *= gate;
        *r *= gate;
    }
}

fn write_wav(path: &Path, left: &[f32], right: &[f32]) {
    let frames = left.len().min(right.len());
    let data_bytes = frames * 4;
    let mut bytes = Vec::with_capacity(44 + data_bytes);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    bytes.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for index in 0..frames {
        for sample in [left[index], right[index]] {
            let value = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    fs::write(path, bytes).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

#[test]
#[ignore = "writes two procedural WAV auditions to /tmp/opencode/fracture-tearing-v2"]
fn render_metallic_tearing_auditions() {
    let output = output_dir();
    fs::create_dir_all(&output).expect("create output directory");
    let mut index = String::from(
        "Fracture saw-tearing auditions — decelerating tremolo\n\
         Procedural only; no samples, IRs or trailer audio.\n\
         Same C5 MIDI; cuts slow from the listed start rate to end rate.\n\
         Lows/impacts/reverb suppressed; RMS matched near -20 dBFS.\n\
         Tremolo is an audition-only envelope overlay, not integrated in DSP.\n\n",
    );
    for example in examples() {
        let (mut left, mut right) = render(base_params(example));
        apply_decelerating_tremolo(&mut left, &mut right, example.tremolo);
        let gain = normalize_loudness(&mut left, &mut right);
        let file = format!("{}.wav", example.name);
        let path = output.join(&file);
        write_wav(&path, &left, &right);
        let measured_peak = peak(&left, &right);
        let measured_rms = rms(&left, &right);
        index.push_str(&format!(
            "{}: tremolo {:.1}->{:.1} Hz over {:.1} s, duty {:.2}; peak {:.2} dBFS, RMS {:.2} dBFS, gain {:.3}\n",
            file,
            example.tremolo.start_hz,
            example.tremolo.end_hz,
            example.tremolo.duration_s,
            example.tremolo.duty,
            20.0 * measured_peak.max(1.0e-8).log10(),
            20.0 * measured_rms.max(1.0e-8).log10(),
            gain
        ));
        println!("{} -> {}", file, path.display());
    }
    fs::write(output.join("README.txt"), index).expect("write audition notes");
}
