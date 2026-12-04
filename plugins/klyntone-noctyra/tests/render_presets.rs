//! Offline audition renders for the v0.5.0 preset bank.
//!
//! This is the QA companion to `preset_render.rs`. The existing test checks
//! every preset for two seconds; this one writes longer, listenable 48 kHz
//! stereo WAVs for the cinematic pack and profiles the worst-case voice count.
//!
//! The WAV writer is deliberately tiny and manual (16-bit PCM RIFF) so the
//! plugin does not grow an audio/file dependency just for QA. Rendering is
//! allocation-free inside [`Engine::render`]; the test allocates its blocks and
//! output buffer once, outside the audio loop.
//!
//! Run the generator with:
//!
//! ```sh
//! cargo test --release --test render_presets -- --ignored --nocapture
//! ```
//!
//! It writes `renders/*.wav` and prints a Markdown metrics table.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use klyntone_noctyra::NoctyraParams;
use klyntone_noctyra::dsp::engine::{Engine, SharedState};
use nice_plug::prelude::Params;
use serde_json::Value;

const SAMPLE_RATE: f32 = 48_000.0;
const SAMPLE_RATE_U32: u32 = 48_000;
const BLOCK: usize = 256;
/// The plugin's usual host block is 512; profiling with it avoids charging the
/// engine for extra per-block overhead that a DAW would not see.
const CPU_BLOCK: usize = 512;
const DURATION_S: f32 = 15.0;
/// Keys are held for ten seconds, leaving five seconds for the release and the
/// 80s reverb tail.
const HOLD_S: f32 = 10.0;
const CHORD: [u8; 4] = [48, 52, 55, 60]; // C3 / E3 / G3 / C4
const VELOCITY: f32 = 0.85;

struct Preset {
    name: String,
    values: BTreeMap<String, f32>,
}

struct Audition {
    preset: &'static str,
    file: &'static str,
    notes: &'static [u8],
    gesture: &'static str,
}

const AUDITIONS: &[Audition] = &[
    Audition {
        preset: "Atomic Brass",
        file: "41_atomic_brass.wav",
        notes: &CHORD,
        gesture: "Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s",
    },
    Audition {
        preset: "Basalt Brass",
        file: "42_basalt_brass.wav",
        notes: &CHORD,
        gesture: "Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s",
    },
    Audition {
        preset: "Carbon Fanfare",
        file: "43_carbon_fanfare.wav",
        notes: &CHORD,
        gesture: "Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s",
    },
    Audition {
        preset: "Aether Bloom",
        file: "45_aether_bloom.wav",
        notes: &CHORD,
        gesture: "Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s",
    },
    Audition {
        preset: "Signal Ash",
        file: "49_signal_ash.wav",
        notes: &CHORD,
        gesture: "Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s",
    },
    Audition {
        preset: "Circuit Ladder",
        file: "31_circuit_ladder_arp.wav",
        notes: &CHORD,
        gesture: "Acorde C3/E3/G3/C4 mantenido; arp 1/16, 2 octavas, 120 BPM",
    },
];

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
    // The editor/wrapper always pushes the global reverb, so the audition
    // includes it. Without this the WAVs would be dry and not match the GUI.
    engine.set_reverb_params(params.reverb_params());
    engine.set_arp_tempo(Some(120.0));
    engine
}

struct Metrics {
    peak: f32,
    rms: f32,
    non_finite: usize,
}

/// Renders `DURATION_S` seconds, writes the 16-bit PCM result and returns the
/// floating-point metrics measured before quantization.
fn render_and_write(engine: &mut Engine, notes: &[u8], path: &Path) -> Metrics {
    let total_frames = (SAMPLE_RATE * DURATION_S) as usize;
    let hold_frames = (SAMPLE_RATE * HOLD_S) as usize;
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut pcm = Vec::with_capacity(total_frames * 2);

    let mut peak = 0.0_f32;
    let mut sum_sq = 0.0_f64;
    let mut count = 0usize;
    let mut non_finite = 0usize;
    let mut rendered = 0usize;

    while rendered < total_frames {
        if rendered == hold_frames {
            for note in notes {
                engine.note_off(*note);
            }
        }
        let frames = (total_frames - rendered).min(BLOCK);
        engine.render(&mut left, &mut right, frames);
        for index in 0..frames {
            for sample in [left[index], right[index]] {
                if !sample.is_finite() {
                    non_finite += 1;
                    pcm.push(0);
                    continue;
                }
                let amplitude = sample.abs();
                peak = peak.max(amplitude);
                sum_sq += f64::from(sample) * f64::from(sample);
                count += 1;
                // Peak is validated below; clamping only protects the cast.
                let quantized = (sample.clamp(-1.0, 1.0) * 32_767.0).round();
                pcm.push(quantized as i16);
            }
        }
        rendered += frames;
    }

    let metrics = Metrics {
        peak,
        rms: (sum_sq / count.max(1) as f64).sqrt() as f32,
        non_finite,
    };
    if metrics.non_finite != 0 || metrics.peak > 1.0 {
        return metrics;
    }
    write_wav(path, SAMPLE_RATE_U32, 2, &pcm).expect("WAV write");
    metrics
}

fn write_wav(path: &Path, sample_rate: u32, channels: u16, samples: &[i16]) -> std::io::Result<()> {
    const BITS_PER_SAMPLE: u16 = 16;
    let block_align = channels * BITS_PER_SAMPLE / 8;
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;

    let file = File::create(path)?;
    let mut out = BufWriter::new(file);
    out.write_all(b"RIFF")?;
    out.write_all(&riff_size.to_le_bytes())?;
    out.write_all(b"WAVE")?;
    out.write_all(b"fmt ")?;
    out.write_all(&16u32.to_le_bytes())?; // PCM fmt chunk size
    out.write_all(&1u16.to_le_bytes())?; // PCM
    out.write_all(&channels.to_le_bytes())?;
    out.write_all(&sample_rate.to_le_bytes())?;
    out.write_all(&byte_rate.to_le_bytes())?;
    out.write_all(&block_align.to_le_bytes())?;
    out.write_all(&BITS_PER_SAMPLE.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&data_bytes.to_le_bytes())?;
    for sample in samples {
        out.write_all(&sample.to_le_bytes())?;
    }
    out.flush()
}

fn db(value: f32) -> f32 {
    if value > 0.0 {
        20.0 * value.log10()
    } else {
        f32::NEG_INFINITY
    }
}

fn renders_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("renders")
}

#[test]
#[ignore = "writes renders/*.wav; run with --ignored --nocapture"]
fn render_audition_wavs() {
    let presets = load_presets();
    let dir = renders_dir();
    fs::create_dir_all(&dir).expect("create renders dir");

    println!("\n| Archivo | Preset | Duración | Peak | RMS | Gesto |");
    println!("| --- | --- | ---: | ---: | ---: | --- |");
    let mut failures = Vec::new();

    for audition in AUDITIONS {
        let index = presets
            .iter()
            .position(|preset| preset.name == audition.preset)
            .unwrap_or_else(|| panic!("{} is not in the bank", audition.preset));
        let preset = &presets[index];
        let mut params = NoctyraParams::default();
        let applied = apply_preset(preset, &mut params);
        assert_eq!(
            applied,
            preset.values.len(),
            "{} did not apply every native value",
            preset.name
        );

        let mut engine = engine_for(&params);
        assert_eq!(
            engine.oversample_factor(),
            preset.values.get("oversample").copied().unwrap_or(2.0) as usize,
            "{} did not load its oversampling factor",
            preset.name
        );
        for note in audition.notes {
            engine.note_on(*note, VELOCITY);
        }

        let path = dir.join(audition.file);
        let metrics = render_and_write(&mut engine, audition.notes, &path);
        println!(
            "| `{}` | {} (bank {}) | {:.0} s | {:.2} dBFS ({:.3}) | {:.2} dBFS ({:.4}) | {} |",
            audition.file,
            preset.name,
            index + 1,
            DURATION_S,
            db(metrics.peak),
            metrics.peak,
            db(metrics.rms),
            metrics.rms,
            audition.gesture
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
    }

    assert!(
        failures.is_empty(),
        "audition render failures:\n{}",
        failures.join("\n")
    );
}

#[test]
#[ignore = "timing profile; run with --ignored --nocapture"]
fn cpu_profile_atomic_brass_eight_notes() {
    let presets = load_presets();
    let preset = presets
        .iter()
        .find(|preset| preset.name == "Atomic Brass")
        .expect("Atomic Brass is in the bank");
    let mut params = NoctyraParams::default();
    apply_preset(preset, &mut params);
    let snapshot = params.snapshot();
    assert_eq!(snapshot.unison_voices, 5, "expected five unison copies");
    assert_eq!(snapshot.oversample, 2, "expected 2x oversampling");
    assert_eq!(snapshot.lpf_slope, 24, "expected the 24 dB LPF");

    let notes = [48, 52, 55, 59, 60, 64, 67, 71]; // eight-note chord
    let seconds = 5.0;
    let frames = (SAMPLE_RATE * seconds) as usize;
    let mut passes = Vec::new();

    for pass in 0..3 {
        let mut engine = engine_for(&params);
        for note in notes {
            engine.note_on(note, 0.9);
        }
        let mut left = vec![0.0_f32; CPU_BLOCK];
        let mut right = vec![0.0_f32; CPU_BLOCK];
        let started = Instant::now();
        let mut rendered = 0usize;
        while rendered < frames {
            let block = (frames - rendered).min(CPU_BLOCK);
            engine.render(&mut left, &mut right, block);
            rendered += block;
        }
        let cpu = started.elapsed().as_secs_f32() * 100.0 / seconds;
        passes.push(cpu);
        println!(
            "Atomic Brass 8 notes x 5 unison @48k, 2x, LPF24, block {CPU_BLOCK}: pass {pass} {cpu:.2}% of one core"
        );
    }

    let best = passes.iter().copied().fold(f32::INFINITY, f32::min);
    let median = {
        let mut sorted = passes.clone();
        sorted.sort_by(f32::total_cmp);
        sorted[sorted.len() / 2]
    };
    println!(
        "Atomic Brass worst case: best {best:.2}% / median {median:.2}% of one core (3 passes, 5 s audio each)"
    );
    if best > 90.0 || median > 90.0 {
        println!("WARNING: at or above 90% of one core; treat as a realtime risk");
    } else if median > 75.0 {
        println!("CAUTION: close to the 90% threshold; treat as a realtime risk on slower CPUs");
    }
}
