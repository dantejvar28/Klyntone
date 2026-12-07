//! T4/T6 integration tests for the per-voice Saw Tear.
//!
//! The tests exercise the real engine (`Engine` → `VoiceManager` → `Voice`)
//! with the three factory Saw Tear presets. WAVs are written to
//! `/tmp/opencode/fracture-saw-tear-cuts/`, outside the repository.
//!
//! ```text
//! cargo test --release --test tear_integration -- --nocapture
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use klyntone_fracture::dsp::identity::tear::{TearClock, TearGate, TearSettings};
use klyntone_fracture::dsp::{Engine, ModFrame, NoteContext, SharedState, SynthEvent};
use klyntone_fracture::dsp::{TransportSnapshot, Voice};
use klyntone_fracture::params::{FractureParams, FractureParamsNicePlug, IdentityParams};
use klyntone_fracture::presets::{apply_preset, presets};
use nice_plug::context::gui::GuiContextInner;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::*;

const SAMPLE_RATE: u32 = 48_000;
const BLOCK: usize = 512;
const PRESETS: [&str; 3] = ["Saw Tear", "Razor Shard", "Saw Tear Hybrid"];

fn output_dir() -> PathBuf {
    PathBuf::from("/tmp/opencode/fracture-saw-tear-cuts")
}

struct TestGui;

impl GuiContextInner for TestGui {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }
    unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, parameter: ParamPtr, value: f32) {
        unsafe {
            parameter._internal_set_normalized_value(value);
        }
    }
    unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
    fn get_state(&self) -> PluginState {
        PluginState {
            version: "0".into(),
            params: Default::default(),
            fields: Default::default(),
        }
    }
    fn set_state(&self, _: PluginState) {}
    fn request_restart(&self) {}
}

/// Loads a factory preset into the native parameter snapshot, exactly like the
/// UI/state-load path.
fn load(name: &str) -> FractureParams {
    let preset = presets()
        .iter()
        .find(|preset| preset.name == name)
        .unwrap_or_else(|| panic!("missing preset {name}"));
    let params = FractureParamsNicePlug::default();
    let map: Vec<(String, ParamPtr)> = params
        .param_map()
        .into_iter()
        .map(|(id, parameter, _)| (id, parameter))
        .collect();
    let context = TestGui;
    let setter = ParamSetter::new(&context);
    apply_preset(preset, &map, &setter);
    params.snapshot()
}

fn new_engine(params: FractureParams) -> Engine {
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
    engine
}

#[derive(Clone, Copy, Debug)]
enum Ev {
    On { note: u8, id: i32 },
    Off { note: u8, id: i32 },
}

/// Renders absolute-time events through the engine, block by block.
fn render(params: FractureParams, seconds: f32, events: &[(usize, Ev)]) -> (Vec<f32>, Vec<f32>) {
    let mut engine = new_engine(params);
    let total = (seconds * SAMPLE_RATE as f32) as usize;
    let mut left_all = Vec::with_capacity(total);
    let mut right_all = Vec::with_capacity(total);
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut cursor = 0usize;
    let mut position = 0usize;
    while position < total {
        let frames = BLOCK.min(total - position);
        let block_end = position + frames;
        left[..frames].fill(0.0);
        right[..frames].fill(0.0);
        let mut block_events = Vec::new();
        while cursor < events.len() && events[cursor].0 < block_end {
            let (at, event) = events[cursor];
            let timing = (at - position) as u32;
            block_events.push(match event {
                Ev::On { note, id } => SynthEvent::NoteOn {
                    timing,
                    note,
                    velocity: 0.85,
                    channel: 0,
                    note_id: id,
                },
                Ev::Off { note, id } => SynthEvent::NoteOff {
                    timing,
                    note,
                    channel: 0,
                    note_id: id,
                },
            });
            cursor += 1;
        }
        engine.process_block(
            &mut left[..frames],
            &mut right[..frames],
            frames,
            &block_events,
        );
        left_all.extend_from_slice(&left[..frames]);
        right_all.extend_from_slice(&right[..frames]);
        position += frames;
    }
    (left_all, right_all)
}

fn peak(signal: &[f32]) -> f32 {
    signal
        .iter()
        .fold(0.0_f32, |value, sample| value.max(sample.abs()))
}

fn rms(signal: &[f32]) -> f32 {
    let energy = signal
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum::<f64>();
    (energy / signal.len().max(1) as f64).sqrt() as f32
}

fn db(value: f32) -> f32 {
    20.0 * value.max(1.0e-12).log10()
}

fn max_abs_diff(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .zip(right)
        .fold(0.0_f32, |value, (a, b)| value.max((a - b).abs()))
}

fn max_abs_delta(signal: &[f32]) -> f32 {
    signal
        .windows(2)
        .fold(0.0_f32, |value, pair| value.max((pair[1] - pair[0]).abs()))
}

fn write_wav(path: &Path, left: &[f32], right: &[f32]) {
    let frames = left.len().min(right.len());
    let data_bytes = frames * 2 * 2;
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

/// Radix-2 FFT with a Hann window and 50 % overlap (Welch average).
struct Analyzer {
    size: usize,
    window: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
}

impl Analyzer {
    fn new(size: usize) -> Self {
        let bits = size.trailing_zeros();
        let mut rev = vec![0_usize; size];
        for (index, slot) in rev.iter_mut().enumerate() {
            *slot = ((index as u32).reverse_bits() >> (32 - bits)) as usize;
        }
        let window = (0..size)
            .map(|index| {
                let phase =
                    std::f32::consts::TAU * index as f32 / (size.saturating_sub(1)).max(1) as f32;
                0.5 - 0.5 * phase.cos()
            })
            .collect();
        let cos = (0..size / 2)
            .map(|index| (std::f32::consts::TAU * index as f32 / size as f32).cos())
            .collect();
        let sin = (0..size / 2)
            .map(|index| (std::f32::consts::TAU * index as f32 / size as f32).sin())
            .collect();
        Self {
            size,
            window,
            cos,
            sin,
            rev,
        }
    }

    fn fft(&self, re: &mut [f32], im: &mut [f32]) {
        let size = self.size;
        for (index, &reversed) in self.rev.iter().enumerate() {
            if index < reversed {
                re.swap(index, reversed);
                im.swap(index, reversed);
            }
        }
        let mut len = 2;
        while len <= size {
            let half = len / 2;
            let step = size / len;
            for start in (0..size).step_by(len) {
                for offset in 0..half {
                    let twiddle = offset * step;
                    let wr = self.cos[twiddle];
                    let wi = -self.sin[twiddle];
                    let even = start + offset;
                    let odd = even + half;
                    let odd_re = re[odd] * wr - im[odd] * wi;
                    let odd_im = re[odd] * wi + im[odd] * wr;
                    re[odd] = re[even] - odd_re;
                    im[odd] = im[even] - odd_im;
                    re[even] += odd_re;
                    im[even] += odd_im;
                }
            }
            len <<= 1;
        }
    }

    /// Returns `(2–8 kHz share, 8–16 kHz share)` of total power.
    fn shares(&self, signal: &[f32]) -> (f32, f32) {
        let bins = self.size / 2 + 1;
        let mut power = vec![0.0_f64; bins];
        let mut re = vec![0.0_f32; self.size];
        let mut im = vec![0.0_f32; self.size];
        let mut frames = 0usize;
        let mut start = 0usize;
        while start + self.size <= signal.len() {
            for (index, (real, imag)) in re.iter_mut().zip(im.iter_mut()).enumerate() {
                *real = signal[start + index] * self.window[index];
                *imag = 0.0;
            }
            self.fft(&mut re, &mut im);
            for (bin, value) in power.iter_mut().enumerate() {
                *value += f64::from(re[bin]).powi(2) + f64::from(im[bin]).powi(2);
            }
            frames += 1;
            start += self.size / 2;
        }
        let frames = frames.max(1) as f64;
        for value in &mut power {
            *value /= frames;
        }
        let bin_hz = SAMPLE_RATE as f64 / self.size as f64;
        let mut total = 0.0_f64;
        for value in power.iter().skip(1) {
            total += value;
        }
        let total = total.max(1.0e-30);
        let mut band_2_8 = 0.0_f64;
        let mut band_8_16 = 0.0_f64;
        for (bin, value) in power.iter().enumerate().skip(1) {
            let frequency = bin as f64 * bin_hz;
            if (2_000.0..8_000.0).contains(&frequency) {
                band_2_8 += value;
            }
            if (8_000.0..16_000.0).contains(&frequency) {
                band_8_16 += value;
            }
        }
        ((band_2_8 / total) as f32, (band_8_16 / total) as f32)
    }

    /// Short-time 2–8 kHz envelope at `hop` samples, in dB.
    ///
    /// Frames are Hann-windowed FFTs; the value is the band power at each hop,
    /// which is what the ear follows when the gate opens and closes.
    fn envelope_2_8(&self, signal: &[f32], hop: usize) -> Vec<f32> {
        let bin_hz = SAMPLE_RATE as f64 / self.size as f64;
        let mut re = vec![0.0_f32; self.size];
        let mut im = vec![0.0_f32; self.size];
        let mut envelope = Vec::new();
        let mut start = 0usize;
        while start + self.size <= signal.len() {
            for (index, (real, imag)) in re.iter_mut().zip(im.iter_mut()).enumerate() {
                *real = signal[start + index] * self.window[index];
                *imag = 0.0;
            }
            self.fft(&mut re, &mut im);
            let mut band = 0.0_f64;
            for (bin, (real, imag)) in re.iter().zip(&im).enumerate() {
                let frequency = bin as f64 * bin_hz;
                if (2_000.0..8_000.0).contains(&frequency) {
                    band += f64::from(*real).powi(2) + f64::from(*imag).powi(2);
                }
            }
            envelope.push((10.0 * band.max(1.0e-20).log10()) as f32);
            start += hop;
        }
        envelope
    }
}

/// Envelope dips detected on the full voice mix.
struct DipMetrics {
    /// Dip depth in dB for every cut, in time order.
    depths: Vec<f32>,
    /// Number of detected cuts whose minimum falls in each 0.75 s window.
    window_counts: Vec<usize>,
    /// End time of each dip, in seconds.
    times: Vec<f32>,
}

/// Detects full-mix 2–8 kHz envelope holes and measures how deep they are.
///
/// A cut starts when the envelope falls 6 dB below the local open level (max
/// of the previous 300 ms) and ends when it climbs back within 3 dB of it. The
/// depth is the open reference minus the hole minimum. Reverb and body tails
/// that stay open reduce the depth instead of being hidden by the detector.
fn full_mix_dips(mono: &[f32], seconds: f32) -> DipMetrics {
    const HOP: usize = 128;
    const START_DB: f32 = 6.0;
    const END_DB: f32 = 3.0;
    const MIN_DEPTH_DB: f32 = 6.0;
    const WINDOW_S: f32 = 0.75;
    let analyzer = Analyzer::new(512);
    let envelope = analyzer.envelope_2_8(mono, HOP);
    let frame_s = HOP as f32 / SAMPLE_RATE as f32;
    let peak_span = (0.30 / frame_s).ceil() as usize;
    let windows = (seconds / WINDOW_S).ceil() as usize;
    let mut window_counts = vec![0usize; windows];
    let mut depths = Vec::new();
    let mut times = Vec::new();
    let mut in_dip = false;
    let mut dip_frames = 0usize;
    let mut reference = 0.0_f32;
    let mut minimum = 0.0_f32;
    let mut dip_end_s = 0.0_f32;

    for (index, &level) in envelope.iter().enumerate() {
        let time_s = index as f32 * frame_s;
        // Skip the attack, where the envelope ramps up and would fake a cut.
        if time_s < 0.20 {
            continue;
        }
        let from = index.saturating_sub(peak_span);
        let open = envelope[from..=index]
            .iter()
            .fold(f32::NEG_INFINITY, |value, sample| value.max(*sample));
        if !in_dip {
            if level < open - START_DB {
                in_dip = true;
                dip_frames = 1;
                reference = open;
                minimum = level;
            }
        } else {
            dip_frames += 1;
            minimum = minimum.min(level);
            if level > reference - END_DB {
                let depth = reference - minimum;
                if depth >= MIN_DEPTH_DB && dip_frames >= 2 {
                    depths.push(depth);
                    times.push(dip_end_s);
                    let window = (dip_end_s / WINDOW_S).floor() as usize;
                    if window < window_counts.len() {
                        window_counts[window] += 1;
                    }
                }
                in_dip = false;
            }
        }
        dip_end_s = time_s;
    }
    DipMetrics {
        depths,
        window_counts,
        times,
    }
}

fn median(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted[sorted.len() / 2]
}

/// Gate onsets per 0.75 s window for the tear settings mapped from a preset.
fn cut_windows(settings: TearSettings, seconds: f32) -> Vec<usize> {
    let mut clock = TearClock::new(settings);
    clock.prepare(SAMPLE_RATE as f32);
    clock.note_on(0x00C0_FFEE);
    let gate = TearGate::from_settings(settings);
    let threshold = 1.0 - settings.depth.max(0.01) * 0.5;
    let dt = 1.0 / SAMPLE_RATE as f32;
    let frames = (seconds * SAMPLE_RATE as f32) as usize;
    let window_s = 0.75_f32;
    let windows = (seconds / window_s).ceil() as usize;
    let mut counts = vec![0usize; windows];
    let mut was_open = false;
    for _ in 0..frames {
        let open = gate.gain(clock.phase(), clock.rate_hz()) > threshold;
        if open && !was_open {
            let index = (clock.elapsed_s() / window_s).floor() as usize;
            if index < counts.len() {
                counts[index] += 1;
            }
        }
        was_open = open;
        clock.advance(dt);
    }
    counts
}

/// Exact bypass: with `id_tearing == 0` the tear branch is skipped and the
/// voice output must match a voice with the tear flag off, bit for bit.
#[test]
fn tear_is_bit_exact_bypassed_when_tearing_is_zero() {
    let mut params = load("Saw Tear");
    params.identity.tearing = 0.0;

    let render_voice = |tear_enabled: bool| {
        let mut voice = Voice::new(7);
        voice.prepare(SAMPLE_RATE as f32, 1);
        voice.seq = 9;
        voice.set_tear_enabled(tear_enabled);
        let context = NoteContext {
            note: 60,
            velocity: 0.85,
            channel: 0,
            note_id: 3,
            tuning_semitones: 0.0,
            timbre: 0.5,
            pressure: 0.0,
            seed: 0x1234_5678,
        };
        voice.note_on(&context, &params);
        let frames = SAMPLE_RATE as usize;
        let mut left = vec![0.0_f32; frames];
        let mut right = vec![0.0_f32; frames];
        voice.render_add(&mut left, &mut right, frames, &params, &ModFrame::default());
        (left, right)
    };

    let enabled = render_voice(true);
    let disabled = render_voice(false);
    assert_eq!(enabled, disabled, "bypass is not bit-identical");
    let peak = peak(&enabled.0).max(peak(&enabled.1));
    assert!(peak > 1.0e-5, "bypass render is silent (peak {peak})");
}

/// Two fresh engines with the same note sequence produce the same bits.
#[test]
fn tear_render_is_deterministic() {
    let params = load("Saw Tear");
    let events = [(0usize, Ev::On { note: 72, id: 0 })];
    let first = render(params, 2.0, &events);
    let second = render(params, 2.0, &events);
    assert_eq!(first, second, "two fresh engines diverged");
    assert!(peak(&first.0).max(peak(&first.1)) > 1.0e-5);

    // The tear must actually reach the voice bus: zeroing the send changes it.
    let mut no_tear = params;
    no_tear.identity.tearing = 0.0;
    let dry = render(no_tear, 2.0, &events);
    let diff = max_abs_diff(&first.0, &dry.0).max(max_abs_diff(&first.1, &dry.1));
    assert!(diff > 1.0e-5, "tear send is inaudible (max diff {diff})");
    println!("tear contribution: max abs diff {diff:.6}");
}

/// Sixteen simultaneous notes must keep at most eight Saw Tears and stay finite.
#[test]
fn sixteen_voices_are_capped_at_eight_tears() {
    let mut engine = new_engine(load("Saw Tear"));
    let total = SAMPLE_RATE as usize;
    let mut left = vec![0.0_f32; BLOCK];
    let mut right = vec![0.0_f32; BLOCK];
    let mut position = 0usize;
    let mut first = true;
    let mut peak_value = 0.0_f32;
    while position < total {
        let frames = BLOCK.min(total - position);
        left[..frames].fill(0.0);
        right[..frames].fill(0.0);
        let block_events: Vec<SynthEvent> = if first {
            (48_u8..64)
                .enumerate()
                .map(|(index, note)| SynthEvent::NoteOn {
                    timing: index as u32,
                    note,
                    velocity: 0.85,
                    channel: 0,
                    note_id: index as i32,
                })
                .collect()
        } else {
            Vec::new()
        };
        first = false;
        engine.process_block(
            &mut left[..frames],
            &mut right[..frames],
            frames,
            &block_events,
        );
        assert!(
            left[..frames]
                .iter()
                .chain(&right[..frames])
                .all(|sample| sample.is_finite()),
            "non-finite sample at {position}"
        );
        peak_value = peak_value
            .max(peak(&left[..frames]))
            .max(peak(&right[..frames]));
        position += frames;
    }
    assert!(peak_value > 1.0e-5);
    assert_eq!(engine.active_voice_count(), 16);
    let tears = engine.voices().tear_enabled_count();
    assert!(tears <= 8, "tear budget exceeded: {tears}");
    assert!(tears > 0, "no voice got the tear");
    println!(
        "16-voice cap: active {} tears {tears}",
        engine.active_voice_count()
    );
}

/// After note-off the tail must stay finite and decay.
#[test]
fn note_off_tail_is_finite_and_decays() {
    let params = load("Saw Tear");
    let release_at = SAMPLE_RATE as usize;
    let events = [
        (0usize, Ev::On { note: 72, id: 0 }),
        (release_at, Ev::Off { note: 72, id: 0 }),
    ];
    let total_s = 3.0_f32;
    let (left, right) = render(params, total_s, &events);
    let mono: Vec<f32> = left
        .iter()
        .zip(&right)
        .map(|(l, r)| 0.5 * (l + r))
        .collect();
    assert!(mono.iter().all(|sample| sample.is_finite()));

    let window = (0.05 * SAMPLE_RATE as f32) as usize;
    let first = rms(&mono[release_at..release_at + window]);
    let tail_start = mono.len() - window;
    let last = rms(&mono[tail_start..]);
    println!(
        "note-off: first 50 ms {:.1} dBFS, last 50 ms {:.1} dBFS",
        db(first),
        db(last)
    );
    assert!(first > 1.0e-5, "release window is silent");
    assert!(
        last < first,
        "tail did not decay: first {first}, last {last}"
    );
}

/// The gate must duck the whole voice, not just the wet layer: the full-mix
/// 2–8 kHz envelope has deep cuts that decelerate, while `id_tearing = 0`
/// stays flat.
#[test]
fn full_mix_gate_dips_decelerate() {
    let seconds = 5.0_f32;
    let events = [
        (0usize, Ev::On { note: 48, id: 0 }),
        (
            (4.0 * SAMPLE_RATE as f32) as usize,
            Ev::Off { note: 48, id: 0 },
        ),
    ];
    for name in PRESETS {
        let params = load(name);
        let (left, right) = render(params, seconds, &events);
        let mono: Vec<f32> = left
            .iter()
            .zip(&right)
            .map(|(l, r)| 0.5 * (l + r))
            .collect();
        let dips = full_mix_dips(&mono, seconds);
        let depth = median(&dips.depths);
        let decelerating = dips.window_counts.last().copied().unwrap_or(0)
            < dips.window_counts.first().copied().unwrap_or(0);
        println!(
            "{name}: full-mix dips {} median {depth:.1} dB, windows {:?}",
            dips.depths.len(),
            dips.window_counts
        );
        assert!(
            depth >= 10.0,
            "{name}: median full-mix dip {depth:.1} dB is below 10 dB"
        );
        assert!(
            decelerating,
            "{name}: cuts do not decrease across 0.75 s windows"
        );

        // Control: tear off and the whole v2 identity insert bypassed. This
        // isolates the un-gated voice; leaving the metallic combs running would
        // add source-level comb dips unrelated to the tear gate.
        let mut control = params;
        control.identity = IdentityParams::default();
        let (left, right) = render(control, seconds, &events);
        let mono: Vec<f32> = left
            .iter()
            .zip(&right)
            .map(|(l, r)| 0.5 * (l + r))
            .collect();
        let control_dips = full_mix_dips(&mono, seconds);
        let control_depth = median(&control_dips.depths);
        println!(
            "{name}: no-tear control median dip {control_depth:.1} dB ({} dips at {:?})",
            control_dips.depths.len(),
            control_dips.times
        );
        assert!(
            control_depth < 2.0,
            "{name}: no-tear control still dips {control_depth:.1} dB"
        );
    }
}

/// Renders the three factory presets, writes WAVs and checks plan §9.2 ranges.
#[test]
fn factory_presets_render_with_tear_metrics() {
    let output = output_dir();
    fs::create_dir_all(&output).expect("create tear render directory");
    let analyzer = Analyzer::new(8192);
    let seconds = 5.0_f32;
    let events = [
        (0usize, Ev::On { note: 48, id: 0 }),
        (
            (4.0 * SAMPLE_RATE as f32) as usize,
            Ev::Off { note: 48, id: 0 },
        ),
    ];

    let mut rows = Vec::new();
    let mut any_cut_decay = false;
    for name in PRESETS {
        let params = load(name);
        let (left, right) = render(params, seconds, &events);
        assert!(
            left.iter().chain(&right).all(|sample| sample.is_finite()),
            "{name}: non-finite sample"
        );
        let mono: Vec<f32> = left
            .iter()
            .zip(&right)
            .map(|(l, r)| 0.5 * (l + r))
            .collect();
        let peak_db = db(peak(&left).max(peak(&right)));
        let rms_db = db(rms(&mono));
        let (share_2_8, share_8_16) = analyzer.shares(&mono);
        let settings = TearSettings::from_identity(&params.identity);
        let cuts = cut_windows(settings, seconds);
        let decreasing = cuts.last().copied().unwrap_or(0) < cuts.first().copied().unwrap_or(0);
        any_cut_decay |= decreasing;
        let dips = full_mix_dips(&mono, seconds);
        let dip_depth = median(&dips.depths);
        let max_delta = max_abs_delta(&left).max(max_abs_delta(&right));

        let file = output.join(format!("{}.wav", name.to_lowercase().replace(' ', "-")));
        write_wav(&file, &left, &right);

        println!(
            "{name}: peak {peak_db:.2} dBFS, rms {rms_db:.2} dBFS, 2-8k {:.1}%, 8-16k {:.1}%, cuts/0.75s {:?}, median dip {dip_depth:.1} dB, max delta {max_delta:.4} -> {}",
            share_2_8 * 100.0,
            share_8_16 * 100.0,
            cuts,
            file.display()
        );
        rows.push((
            name, peak_db, rms_db, share_2_8, share_8_16, cuts, decreasing, dip_depth, max_delta,
        ));

        assert!(
            (0.15..=0.45).contains(&share_2_8),
            "{name}: 2-8 kHz share {:.1}% outside 15-45%",
            share_2_8 * 100.0
        );
        assert!(
            (0.01..=0.10).contains(&share_8_16),
            "{name}: 8-16 kHz share {:.1}% outside 1-10%",
            share_8_16 * 100.0
        );
        assert!(peak_db < -1.0, "{name}: peak {peak_db:.2} dBFS >= -1");
    }

    assert!(
        any_cut_decay,
        "no variant shows fewer cuts in the last 0.75 s window"
    );

    println!(
        "\npreset,peak_dbfs,rms_dbfs,share_2_8,share_8_16,cuts,cuts_decreasing,median_dip_db,max_delta"
    );
    for (name, peak_db, rms_db, share_2_8, share_8_16, cuts, decreasing, dip_depth, max_delta) in
        rows
    {
        let cuts: Vec<String> = cuts.iter().map(usize::to_string).collect();
        println!(
            "{name},{peak_db:.2},{rms_db:.2},{:.3},{:.3},[{}],{decreasing},{dip_depth:.1},{max_delta:.4}",
            share_2_8,
            share_8_16,
            cuts.join(" "),
        );
    }
}
