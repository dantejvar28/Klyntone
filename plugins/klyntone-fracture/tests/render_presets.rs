//! WP14 QA renders: the thirteen sound-design presets rendered offline to
//! 48 kHz / 16-bit stereo WAV for listening and release evidence.
//!
//! This is an `#[ignore]` test because it writes multi-megabyte WAV files:
//!
//! ```sh
//! cargo test --release --test render_presets -- --ignored --nocapture
//! ```
//!
//! `FRACTURE_RENDER_DIR` overrides the output directory (default
//! `plugins/klyntone-fracture/renders`). The render is deterministic and uses
//! no samples: every sound comes from the DSP engines through the factory
//! preset bank. The gesture is C3/E3/G3/C4 (MIDI 48/52/55/60) with longer,
//! overlapping variations for the slow Drone/Noir/Glass presets.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use nice_plug::context::gui::GuiContextInner;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::*;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::{FractureParams, FractureParamsNicePlug, PARAM_COUNT};
use klyntone_fracture::presets::{Preset, apply_preset, presets};

const SAMPLE_RATE: usize = 48_000;
const SECONDS: usize = 10;
const BLOCK: usize = 512;
/// C3, E3, G3, C4.
const GESTURE: [u8; 4] = [48, 52, 55, 60];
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
            version: "0.2.0".to_owned(),
            params: Default::default(),
            fields: Default::default(),
        }
    }

    fn set_state(&self, _state: PluginState) {}

    fn request_restart(&self) {}
}

#[derive(Clone, Copy, Debug)]
enum Profile {
    /// Short attacks with room between them (Impact / Collapse).
    Strike,
    /// Four held notes that overlap into a pad (Hybrid).
    Sustain,
    /// Slow build with staggered entrances (Drone).
    Swell,
    /// Single long note plus a late fifth (Cosmic / sub pressure).
    Drone,
    /// Sparse isolated notes with long release (Noir).
    Sparse,
    /// Ringing arpeggio held to the end (Glass).
    Halo,
    /// Repeated sixteenth-ish pulses (Pulse).
    Pulse,
}

fn profile_for(name: &str) -> Profile {
    match name {
        "Temporal Shatter" => Profile::Strike,
        "Instability Drift" => Profile::Sparse,
        "Shear Line" => Profile::Pulse,
        "Torn Steel" | "Saw Tear" | "Razor Shard" => Profile::Halo,
        "Gravity Well" | "Ash Bloom" => Profile::Drone,
        "Signal Void" => Profile::Sparse,
        "Black Horizon" => Profile::Drone,
        "Iron Choir" | "Saw Tear Hybrid" => Profile::Sustain,
        "Collapse Cascade" => Profile::Swell,
        other => panic!("no gesture profile for preset {other}"),
    }
}

fn frames(seconds: f32) -> usize {
    (seconds * SAMPLE_RATE as f32).round() as usize
}

#[derive(Clone, Copy, Debug)]
enum Event {
    On {
        note: u8,
        velocity: f32,
        note_id: i32,
    },
    Off {
        note: u8,
        note_id: i32,
    },
}

#[derive(Clone, Copy, Debug)]
struct RenderEvent {
    at: usize,
    event: Event,
}

fn hit(
    events: &mut Vec<RenderEvent>,
    next_id: &mut i32,
    at_seconds: f32,
    notes: &[u8],
    hold_seconds: f32,
    velocity: f32,
) {
    let at = frames(at_seconds);
    let off = frames(at_seconds + hold_seconds);
    for &note in notes {
        *next_id += 1;
        let note_id = *next_id;
        events.push(RenderEvent {
            at,
            event: Event::On {
                note,
                velocity,
                note_id,
            },
        });
        events.push(RenderEvent {
            at: off,
            event: Event::Off { note, note_id },
        });
    }
}

fn gesture(profile: Profile) -> Vec<RenderEvent> {
    let mut events = Vec::new();
    let mut next_id = 0i32;
    match profile {
        Profile::Strike => {
            for index in 0..5 {
                hit(
                    &mut events,
                    &mut next_id,
                    index as f32 * 2.0,
                    &GESTURE,
                    0.9,
                    0.9,
                );
            }
        }
        Profile::Pulse => {
            for index in 0..20 {
                let note = GESTURE[index % GESTURE.len()];
                hit(
                    &mut events,
                    &mut next_id,
                    index as f32 * 0.5,
                    &[note],
                    0.22,
                    0.85,
                );
            }
        }
        Profile::Sustain => {
            hit(&mut events, &mut next_id, 0.2, &[48, 55], 9.3, 0.8);
            hit(&mut events, &mut next_id, 2.6, &[52], 6.7, 0.7);
            hit(&mut events, &mut next_id, 4.8, &[60], 4.5, 0.7);
        }
        Profile::Swell => {
            hit(&mut events, &mut next_id, 0.1, &[48], 9.4, 0.6);
            hit(&mut events, &mut next_id, 2.5, &[52], 6.9, 0.55);
            hit(&mut events, &mut next_id, 5.0, &[55], 4.4, 0.55);
            hit(&mut events, &mut next_id, 7.2, &[60], 2.2, 0.5);
        }
        Profile::Drone => {
            hit(&mut events, &mut next_id, 0.2, &[48], 9.4, 0.55);
            hit(&mut events, &mut next_id, 5.0, &[52], 4.6, 0.5);
        }
        Profile::Sparse => {
            hit(&mut events, &mut next_id, 0.6, &[48], 2.4, 0.7);
            hit(&mut events, &mut next_id, 3.6, &[55], 2.0, 0.65);
            hit(&mut events, &mut next_id, 6.2, &[60], 3.0, 0.6);
        }
        Profile::Halo => {
            for (index, note) in GESTURE.iter().enumerate() {
                hit(
                    &mut events,
                    &mut next_id,
                    0.15 + index as f32 * 0.9,
                    &[*note],
                    9.1 - index as f32 * 0.9,
                    0.6,
                );
            }
        }
    }
    events.sort_by_key(|event| event.at);
    events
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
        applied, PARAM_COUNT,
        "{} applied only {applied} parameters",
        preset.name
    );
    params.snapshot()
}

#[derive(Clone, Copy, Debug)]
struct RenderStats {
    peak: f32,
    rms: f32,
    max_abs_diff: f32,
    dc_offset: f32,
    finite: bool,
    out_of_range: usize,
}

fn render_preset(preset: &Preset) -> (RenderStats, Vec<f32>, Vec<f32>) {
    let params = preset_params(preset);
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

    let events = gesture(profile_for(&preset.name));
    let total = SECONDS * SAMPLE_RATE;
    let mut left_all = Vec::with_capacity(total);
    let mut right_all = Vec::with_capacity(total);
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut peak = 0.0_f32;
    let mut sum_squares = 0.0_f64;
    let mut count = 0usize;
    let mut max_abs_diff = 0.0_f32;
    let mut sum = 0.0_f64;
    let mut finite = true;
    let mut out_of_range = 0usize;
    let mut next_event = 0usize;
    let mut block_start = 0usize;

    while block_start < total {
        let block_frames = BLOCK.min(total - block_start);
        let block_end = block_start + block_frames;
        left[..block_frames].fill(0.0);
        right[..block_frames].fill(0.0);

        let mut block_events: Vec<SynthEvent> = Vec::new();
        while next_event < events.len() && events[next_event].at < block_end {
            let scheduled = &events[next_event];
            let timing = (scheduled.at.saturating_sub(block_start)) as u32;
            block_events.push(match scheduled.event {
                Event::On {
                    note,
                    velocity,
                    note_id,
                } => SynthEvent::NoteOn {
                    timing,
                    note,
                    velocity,
                    channel: 0,
                    note_id,
                },
                Event::Off { note, note_id } => SynthEvent::NoteOff {
                    timing,
                    note,
                    channel: 0,
                    note_id,
                },
            });
            next_event += 1;
        }
        block_events.sort_by_key(|event| event.timing());

        engine.process_block(
            &mut left[..block_frames],
            &mut right[..block_frames],
            block_frames,
            &block_events,
        );

        let mut previous_l = left_all.last().copied().unwrap_or(0.0);
        let mut previous_r = right_all.last().copied().unwrap_or(0.0);
        for index in 0..block_frames {
            for &sample in &[left[index], right[index]] {
                if sample.is_finite() {
                    peak = peak.max(sample.abs());
                    sum_squares += f64::from(sample) * f64::from(sample);
                    sum += f64::from(sample);
                    count += 1;
                    if sample.abs() > 1.0 {
                        out_of_range += 1;
                    }
                } else {
                    finite = false;
                }
            }
            let diff_l = (left[index] - previous_l).abs();
            let diff_r = (right[index] - previous_r).abs();
            max_abs_diff = max_abs_diff.max(diff_l).max(diff_r);
            previous_l = left[index];
            previous_r = right[index];
        }

        left_all.extend_from_slice(&left[..block_frames]);
        right_all.extend_from_slice(&right[..block_frames]);
        block_start += block_frames;
    }

    let rms = if count > 0 {
        (sum_squares / count as f64).sqrt() as f32
    } else {
        0.0
    };
    let dc_offset = if count > 0 {
        (sum / count as f64) as f32
    } else {
        0.0
    };
    let stats = RenderStats {
        peak,
        rms,
        max_abs_diff,
        dc_offset,
        finite,
        out_of_range,
    };
    (stats, left_all, right_all)
}

fn lin_to_db(value: f32) -> f32 {
    if value > 0.0 {
        20.0 * value.log10()
    } else {
        f32::NEG_INFINITY
    }
}

fn slug(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// Minimal PCM 16-bit stereo WAV writer; QA artifacts only, never product
/// content and never read by the plugin.
fn write_wav(path: &Path, left: &[f32], right: &[f32]) {
    let channels = 2u16;
    let bits = 16u16;
    let frames = left.len().min(right.len());
    let data_bytes = frames * channels as usize * 2;
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_bytes as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE as u32).to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE as u32 * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for index in 0..frames {
        for sample in [left[index], right[index]] {
            let quantized = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            out.extend_from_slice(&quantized.to_le_bytes());
        }
    }
    fs::write(path, out).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

fn render_dir() -> PathBuf {
    std::env::var_os("FRACTURE_RENDER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("renders"))
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// Minimal RIFF reader for the known render format: 16-bit stereo PCM.
fn read_stereo_i16(path: &Path) -> (Vec<i16>, Vec<i16>) {
    let bytes = fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    assert!(
        bytes.len() >= 44,
        "{} is too short for a WAV",
        path.display()
    );
    assert_eq!(&bytes[0..4], b"RIFF", "{} is not RIFF", path.display());
    assert_eq!(&bytes[8..12], b"WAVE", "{} is not WAVE", path.display());

    let mut offset = 12usize;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut data: Option<&[u8]> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = read_u32(&bytes, offset + 4) as usize;
        let body = offset + 8;
        if body + size > bytes.len() {
            break;
        }
        match id {
            b"fmt " => {
                channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
                bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            }
            b"data" => data = Some(&bytes[body..body + size]),
            _ => {}
        }
        offset = body + size + (size & 1);
    }

    assert_eq!(channels, 2, "{} is not stereo", path.display());
    assert_eq!(bits, 16, "{} is not 16-bit PCM", path.display());
    let data = data.unwrap_or_else(|| panic!("{} has no data chunk", path.display()));
    assert_eq!(
        data.len() % 4,
        0,
        "{} has an odd sample count",
        path.display()
    );

    let mut left = Vec::with_capacity(data.len() / 4);
    let mut right = Vec::with_capacity(data.len() / 4);
    for frame in data.as_chunks::<4>().0 {
        left.push(i16::from_le_bytes([frame[0], frame[1]]));
        right.push(i16::from_le_bytes([frame[2], frame[3]]));
    }
    (left, right)
}

fn db_from_i16(value: f64) -> f64 {
    if value > 0.0 {
        20.0 * (value / 32_768.0).log10()
    } else {
        f64::NEG_INFINITY
    }
}

fn pearson(left: &[i16], right: &[i16]) -> f64 {
    let count = left.len().min(right.len());
    assert!(count > 0, "empty stereo render");
    let mean_l = left[..count].iter().map(|&x| f64::from(x)).sum::<f64>() / count as f64;
    let mean_r = right[..count].iter().map(|&x| f64::from(x)).sum::<f64>() / count as f64;
    let mut covariance = 0.0;
    let mut variance_l = 0.0;
    let mut variance_r = 0.0;
    for index in 0..count {
        let l = f64::from(left[index]) - mean_l;
        let r = f64::from(right[index]) - mean_r;
        covariance += l * r;
        variance_l += l * l;
        variance_r += r * r;
    }
    if variance_l <= 0.0 || variance_r <= 0.0 {
        f64::NAN
    } else {
        covariance / (variance_l.sqrt() * variance_r.sqrt())
    }
}

/// Integrated loudness and true peak from `ffmpeg ebur128=peak=true`.
fn ebur128(path: &Path) -> (f64, f64) {
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-nostats", "-i"]);
    command.arg(path);
    command.args(["-filter_complex", "ebur128=peak=true", "-f", "null", "-"]);
    let output = command.output().unwrap_or_else(|error| {
        panic!("ffmpeg is required for the render metrics but could not run: {error}")
    });
    assert!(
        output.status.success(),
        "ffmpeg failed for {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stderr);
    let mut integrated = None;
    let mut true_peak = None;
    let mut section = "";
    for line in text.lines() {
        let line = line.trim();
        if line == "Integrated loudness:" {
            section = "loudness";
        } else if line == "True peak:" {
            section = "peak";
        } else if section == "loudness" && line.starts_with("I:") {
            integrated = line[2..]
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok());
        } else if section == "peak" && line.starts_with("Peak:") {
            true_peak = line[5..]
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok());
        }
    }
    (
        integrated.expect("ffmpeg summary has no integrated loudness"),
        true_peak.expect("ffmpeg summary has no true peak"),
    )
}

#[test]
#[ignore = "writes multi-megabyte QA WAVs; run explicitly"]
fn thirteen_presets_render_to_48k_16bit_wav() {
    let output = render_dir();
    fs::create_dir_all(&output).expect("create render directory");

    let renders: Vec<&Preset> = presets()
        .iter()
        .filter(|preset| preset.name != "Init")
        .collect();
    assert_eq!(renders.len(), 13, "expected thirteen design presets");

    let mut csv = String::from(
        "index,preset,category,profile,file,seconds,peak_dbfs,rms_dbfs,max_abs_diff,dc_dbfs,out_of_range,lufs_i,true_peak_dbfs,correlation,mono_delta_db,mono_peak_dbfs\n",
    );
    println!("| # | Preset | Category | Gesture | File | Peak dBFS | RMS dBFS | Max Δ | DC dBFS |");
    println!("| ---: | --- | --- | --- | --- | ---: | ---: | ---: | ---: |");
    let mut loudness_rows: Vec<(usize, String, f64, f64, f64, f64, f64)> = Vec::new();

    for (index, preset) in renders.iter().enumerate() {
        let (stats, left, right) = render_preset(preset);
        assert!(stats.finite, "{} produced NaN/Inf", preset.name);
        assert!(
            stats.peak > SILENCE_FLOOR,
            "{} rendered silence (peak {} dBFS)",
            preset.name,
            lin_to_db(stats.peak)
        );
        assert!(
            stats.out_of_range == 0,
            "{} produced {} samples outside [-1, 1]",
            preset.name,
            stats.out_of_range
        );
        assert!(
            stats.peak <= 1.0,
            "{} peaks at {} above full scale",
            preset.name,
            stats.peak
        );

        let file = format!("{:02}-{}.wav", index + 1, slug(&preset.name));
        let wav_path = output.join(&file);
        write_wav(&wav_path, &left, &right);
        let profile = format!("{:?}", profile_for(&preset.name));
        let peak_db = lin_to_db(stats.peak);
        let rms_db = lin_to_db(stats.rms);
        let dc_db = lin_to_db(stats.dc_offset.abs());

        let (lufs, true_peak) = ebur128(&wav_path);
        let (quantized_l, quantized_r) = read_stereo_i16(&wav_path);
        let correlation = pearson(&quantized_l, &quantized_r);
        let stereo_sum_squares: f64 = quantized_l
            .iter()
            .chain(quantized_r.iter())
            .map(|&sample| f64::from(sample) * f64::from(sample))
            .sum();
        let stereo_rms = (stereo_sum_squares / (2 * quantized_l.len()) as f64).sqrt();
        let mut mono_sum_squares = 0.0;
        let mut mono_peak = 0.0_f64;
        for (&l, &r) in quantized_l.iter().zip(&quantized_r) {
            let mono = (f64::from(l) + f64::from(r)) / 2.0;
            mono_sum_squares += mono * mono;
            mono_peak = mono_peak.max(mono.abs());
        }
        let mono_rms = (mono_sum_squares / quantized_l.len() as f64).sqrt();
        let mono_delta = if stereo_rms > 0.0 && mono_rms > 0.0 {
            20.0 * (mono_rms / stereo_rms).log10()
        } else {
            f64::NEG_INFINITY
        };
        let mono_peak_db = db_from_i16(mono_peak);

        writeln!(
            csv,
            "{},{},{},{},{},{},{:.2},{:.2},{:.4},{:.2},{},{:.1},{:.1},{:.3},{:.2},{:.2}",
            index + 1,
            preset.name,
            preset.category,
            profile,
            file,
            SECONDS,
            peak_db,
            rms_db,
            stats.max_abs_diff,
            dc_db,
            stats.out_of_range,
            lufs,
            true_peak,
            correlation,
            mono_delta,
            mono_peak_db
        )
        .unwrap();
        println!(
            "| {} | {} | {} | {} | `{}` | {:.2} | {:.2} | {:.4} | {:.2} |",
            index + 1,
            preset.name,
            preset.category,
            profile,
            file,
            peak_db,
            rms_db,
            stats.max_abs_diff,
            dc_db
        );
        loudness_rows.push((
            index + 1,
            file,
            lufs,
            true_peak,
            correlation,
            mono_delta,
            mono_peak_db,
        ));
    }

    println!("\n| # | Render | LUFS-I | True peak | Correlation | Mono Δ RMS | Mono peak |");
    println!("| ---: | --- | ---: | ---: | ---: | ---: | ---: |");
    for (index, file, lufs, true_peak, correlation, mono_delta, mono_peak_db) in &loudness_rows {
        println!(
            "| {} | {} | {:.1} | {:.1} | {:+.3} | {:+.2} | {:.2} |",
            index, file, lufs, true_peak, correlation, mono_delta, mono_peak_db
        );
    }
    let minimum = loudness_rows
        .iter()
        .map(|row| row.2)
        .fold(f64::INFINITY, f64::min);
    let maximum = loudness_rows
        .iter()
        .map(|row| row.2)
        .fold(f64::NEG_INFINITY, f64::max);
    println!(
        "\nIntegrated loudness spread: {:.1} LU ({:.1}..{:.1} LUFS). Target AQ-08 is <= 3 LU.",
        maximum - minimum,
        minimum,
        maximum
    );

    let csv_path = output.join("metrics.csv");
    fs::write(&csv_path, csv).expect("write metrics.csv");
    println!(
        "\nWrote 13 WAV files and metrics.csv to {}",
        output.display()
    );
}
