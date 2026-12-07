//! Offline T3 harness for the procedural Saw Tear gesture.
//!
//! Procedural saw only: each note is an additive harmonic series limited below
//! Nyquist. No samples, recordings, IRs or third-party wavetables are used.
//!
//! ```text
//! cargo test --release --test saw_tear_render -- --nocapture
//! ```
//!
//! WAV files are written to `/tmp/opencode/fracture-saw-tear-t3/`, outside the
//! repository. The test also asserts the plan §9.2 acceptance ranges. Metrics
//! cover the full 5 s render, which contains the complete deceleration.

use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};

use klyntone_fracture::dsp::identity::tear::{SawTear, TearClock, TearGate, TearSettings};

const SAMPLE_RATE: u32 = 48_000;
const SECONDS: f32 = 5.0;
const SEED: u32 = 0x00C0_FFEE;
/// Absolute sample-to-sample delta ceiling for the documented input levels
/// (single saw peak 0.25, dyad 0.28, eight-note chord 0.56). The band-limited
/// saw itself has a steep edge; a hard square gate would add another abrupt
/// step on top of it. The measured value is printed with every row so the
/// margin is visible rather than hidden.
const CLICK_LIMIT: f32 = 0.35;

fn output_dir() -> PathBuf {
    PathBuf::from("/tmp/opencode/fracture-saw-tear-t3")
}

#[derive(Clone, Copy)]
struct Variant {
    name: &'static str,
    settings: TearSettings,
}

fn variants() -> [Variant; 3] {
    [
        Variant {
            name: "saw_tear",
            settings: TearSettings::saw_tear(),
        },
        Variant {
            name: "razor_shard",
            settings: TearSettings::razor_shard(),
        },
        Variant {
            name: "hybrid",
            settings: TearSettings::hybrid(),
        },
    ]
}

fn midi_hz(note: u8) -> f32 {
    440.0 * 2.0_f32.powf((f32::from(note) - 69.0) / 12.0)
}

/// Adds one band-limited additive saw. Harmonics stop below Nyquist and the
/// note is peak-normalised to `amplitude` so chord levels stay predictable.
fn add_saw(target: &mut [f32], frequency_hz: f32, amplitude: f32) {
    let max_harmonic = ((SAMPLE_RATE as f32 * 0.5) / frequency_hz).floor() as usize;
    let frames = target.len();
    let mut partial = vec![0.0_f32; frames];
    for harmonic in 1..=max_harmonic {
        let omega = TAU * harmonic as f32 * frequency_hz / SAMPLE_RATE as f32;
        let (sin_w, cos_w) = (omega.sin(), omega.cos());
        let (mut sin_p, mut cos_p) = (0.0_f32, 1.0_f32);
        for (index, sample) in partial.iter_mut().enumerate() {
            *sample += sin_p / harmonic as f32;
            let next_sin = sin_p * cos_w + cos_p * sin_w;
            let next_cos = cos_p * cos_w - sin_p * sin_w;
            sin_p = next_sin;
            cos_p = next_cos;
            if index.is_multiple_of(4096) {
                let norm = (sin_p * sin_p + cos_p * cos_p).sqrt().max(1.0e-9);
                sin_p /= norm;
                cos_p /= norm;
            }
        }
    }
    let peak = partial
        .iter()
        .fold(0.0_f32, |value, sample| value.max(sample.abs()));
    let gain = amplitude / peak.max(1.0e-9);
    for (slot, sample) in target.iter_mut().zip(partial) {
        *slot += sample * gain;
    }
}

fn sources() -> Vec<(&'static str, Vec<f32>)> {
    let frames = (SECONDS * SAMPLE_RATE as f32) as usize;
    let mut single = vec![0.0_f32; frames];
    add_saw(&mut single, midi_hz(72), 0.25);

    let mut dyad = vec![0.0_f32; frames];
    add_saw(&mut dyad, midi_hz(60), 0.14);
    add_saw(&mut dyad, midi_hz(64), 0.14);

    let mut chord = vec![0.0_f32; frames];
    // A3-based eight-note stack; keeps the chord in a comparable register to
    // the C4+E4 dyad instead of letting a high top octave dominate the band.
    for note in [57_u8, 60, 64, 67, 71, 74, 78, 81] {
        add_saw(&mut chord, midi_hz(note), 0.070);
    }

    vec![
        ("c5", single),
        ("c4_e4_dyad", dyad),
        ("eight_note_chord", chord),
    ]
}

fn render(source: &[f32], settings: TearSettings) -> Vec<f32> {
    let mut tear = SawTear::new(settings);
    tear.prepare(SAMPLE_RATE as f32);
    tear.note_on(SEED);
    let mut output = vec![0.0_f32; source.len()];
    // Deliberately split into small chunks: the processor must not depend on
    // block size.
    for (input, out) in source.chunks(64).zip(output.chunks_mut(64)) {
        tear.process(input, out);
    }
    output
}

fn db(value: f32) -> f32 {
    20.0 * value.max(1.0e-9).log10()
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

fn max_abs_delta(signal: &[f32]) -> f32 {
    signal
        .windows(2)
        .fold(0.0_f32, |value, pair| value.max((pair[1] - pair[0]).abs()))
}

struct Spectrum {
    share_2_8: f32,
    share_8_16: f32,
    centroid_2_16: f32,
    flatness_2_16: f32,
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
                let phase = TAU * index as f32 / (size.saturating_sub(1)).max(1) as f32;
                0.5 - 0.5 * phase.cos()
            })
            .collect();
        let cos = (0..size / 2)
            .map(|index| (TAU * index as f32 / size as f32).cos())
            .collect();
        let sin = (0..size / 2)
            .map(|index| (TAU * index as f32 / size as f32).sin())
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

    fn analyze(&self, signal: &[f32]) -> Spectrum {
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
        let mut centroid_weight = 0.0_f64;
        let mut centroid_sum = 0.0_f64;
        let mut log_sum = 0.0_f64;
        let mut linear_sum = 0.0_f64;
        let mut band_bins = 0usize;
        for (bin, value) in power.iter().enumerate().skip(1) {
            let frequency = bin as f64 * bin_hz;
            if (2_000.0..8_000.0).contains(&frequency) {
                band_2_8 += value;
            }
            if (8_000.0..16_000.0).contains(&frequency) {
                band_8_16 += value;
            }
            if (2_000.0..16_000.0).contains(&frequency) {
                centroid_weight += value;
                centroid_sum += value * frequency;
                // Magnitude flatness is less degenerate than power flatness on
                // a harmonic line spectrum, and matches the reference scale.
                let magnitude = value.sqrt().max(1.0e-12);
                log_sum += magnitude.ln();
                linear_sum += magnitude;
                band_bins += 1;
            }
        }
        let centroid = if centroid_weight > 0.0 {
            (centroid_sum / centroid_weight) as f32
        } else {
            0.0
        };
        let flatness = if band_bins > 0 && linear_sum > 0.0 {
            ((log_sum / band_bins as f64).exp() / (linear_sum / band_bins as f64)) as f32
        } else {
            0.0
        };
        Spectrum {
            share_2_8: (band_2_8 / total) as f32,
            share_8_16: (band_8_16 / total) as f32,
            centroid_2_16: centroid,
            flatness_2_16: flatness,
        }
    }
}

struct CutMetrics {
    window_counts: Vec<usize>,
    interval_cv: f32,
    onset_count: usize,
}

fn cut_metrics(settings: TearSettings) -> CutMetrics {
    let mut clock = TearClock::new(settings);
    clock.prepare(SAMPLE_RATE as f32);
    clock.note_on(SEED);
    let gate = TearGate::from_settings(settings);
    let threshold = 1.0 - settings.depth.max(0.01) * 0.5;
    let dt = 1.0 / SAMPLE_RATE as f32;
    let frames = (SECONDS * SAMPLE_RATE as f32) as usize;
    let mut onsets = Vec::new();
    let mut was_open = false;
    for _ in 0..frames {
        let gain = gate.gain(clock.phase(), clock.rate_hz());
        let open = gain > threshold;
        if open && !was_open {
            onsets.push(clock.elapsed_s());
        }
        was_open = open;
        clock.advance(dt);
    }

    let window_s = 0.75_f32;
    let windows = (SECONDS / window_s).ceil() as usize;
    let mut window_counts = vec![0usize; windows];
    for onset in &onsets {
        let index = (*onset / window_s).floor() as usize;
        if index < window_counts.len() {
            window_counts[index] += 1;
        }
    }

    let intervals: Vec<f32> = onsets
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|interval| *interval > 0.0)
        .collect();
    let cv = if intervals.len() >= 2 {
        let mean = intervals.iter().sum::<f32>() / intervals.len() as f32;
        let variance = intervals
            .iter()
            .map(|interval| (interval - mean).powi(2))
            .sum::<f32>()
            / intervals.len() as f32;
        variance.sqrt() / mean.max(1.0e-9)
    } else {
        0.0
    };
    CutMetrics {
        window_counts,
        interval_cv: cv,
        onset_count: onsets.len(),
    }
}

fn assert_rate_curve(variant: &Variant) {
    let settings = variant.settings;
    assert!(
        settings.start_hz > settings.end_hz * 2.0,
        "{}: start rate must exceed 2x end rate",
        variant.name
    );
    let mut clock = TearClock::new(settings);
    clock.prepare(SAMPLE_RATE as f32);
    clock.note_on(SEED);
    let mut previous = clock.rate_hz();
    assert!(
        (previous - settings.start_hz).abs() < 0.01,
        "{}: start rate {}",
        variant.name,
        previous
    );
    let mut sample = 0usize;
    while clock.elapsed_s() < SECONDS + 0.5 {
        clock.advance(1.0 / SAMPLE_RATE as f32);
        sample += 1;
        if sample.is_multiple_of(64) {
            let rate = clock.rate_hz();
            assert!(
                rate <= previous + 1.0e-6,
                "{}: rate increased from {previous} to {rate}",
                variant.name
            );
            previous = rate;
        }
    }
    assert!(
        (clock.rate_hz() - settings.end_hz).abs() <= settings.end_hz * 0.05,
        "{}: end rate {} vs {}",
        variant.name,
        clock.rate_hz(),
        settings.end_hz
    );
}

fn write_wav(path: &Path, samples: &[f32]) {
    let data_bytes = samples.len() * 2;
    let mut bytes = Vec::with_capacity(44 + data_bytes);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    bytes.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    fs::write(path, bytes).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

#[test]
fn renders_saw_tear_metrics_and_wavs() {
    let output = output_dir();
    fs::create_dir_all(&output).expect("create output directory");
    let analyzer = Analyzer::new(8192);
    let sources = sources();
    let variants = variants();

    let mut table = String::from(
        "variant,source,peak_dbfs,rms_dbfs,share_2_8,share_8_16,centroid_2_16_hz,flatness_2_16,max_delta\n",
    );

    for variant in &variants {
        assert_rate_curve(variant);
        let cuts = cut_metrics(variant.settings);
        assert!(
            cuts.interval_cv > 0.15,
            "{}: interval CV {:.3} is too regular",
            variant.name,
            cuts.interval_cv
        );
        assert!(
            cuts.onset_count > 8,
            "{}: only {} cuts in 5 s",
            variant.name,
            cuts.onset_count
        );
        let counts: Vec<String> = cuts
            .window_counts
            .iter()
            .map(|count| count.to_string())
            .collect();
        println!(
            "{}: cuts/0.75s [{}], total {}, interval CV {:.3}",
            variant.name,
            counts.join(" "),
            cuts.onset_count,
            cuts.interval_cv
        );

        for (source_name, source) in &sources {
            let rendered = render(source, variant.settings);
            let repeat = render(source, variant.settings);
            assert!(
                rendered.iter().all(|sample| sample.is_finite()),
                "{} / {source_name}: non-finite sample",
                variant.name
            );
            assert_eq!(
                rendered, repeat,
                "{} / {source_name}: two identical runs must be bit-identical",
                variant.name
            );

            let spectrum = analyzer.analyze(&rendered);
            let measured_peak = peak(&rendered);
            let measured_rms = rms(&rendered);
            let delta = max_abs_delta(&rendered);
            assert!(
                (0.15..=0.45).contains(&spectrum.share_2_8),
                "{} / {source_name}: 2-8 kHz share {:.3} outside 15-45 %",
                variant.name,
                spectrum.share_2_8
            );
            assert!(
                (0.01..=0.10).contains(&spectrum.share_8_16),
                "{} / {source_name}: 8-16 kHz share {:.3} outside 1-10 %",
                variant.name,
                spectrum.share_8_16
            );
            assert!(
                delta <= CLICK_LIMIT,
                "{} / {source_name}: max delta {:.3} above click limit {CLICK_LIMIT}",
                variant.name,
                delta
            );

            let peak_db = db(measured_peak);
            let rms_db = db(measured_rms);
            let file = format!("{}_{}.wav", variant.name, source_name);
            write_wav(&output.join(&file), &rendered);
            println!(
                "{:<12} {:<17} peak {:>7.2} dBFS  rms {:>7.2} dBFS  \
                 2-8k {:>5.1}%  8-16k {:>5.1}%  centroid {:>6.0} Hz  \
                 flat {:>5.3}  maxdelta {:.3}",
                variant.name,
                source_name,
                peak_db,
                rms_db,
                spectrum.share_2_8 * 100.0,
                spectrum.share_8_16 * 100.0,
                spectrum.centroid_2_16,
                spectrum.flatness_2_16,
                delta
            );
            table.push_str(&format!(
                "{},{source_name},{peak_db:.2},{rms_db:.2},{:.4},{:.4},{:.1},{:.4},{delta:.4}\n",
                variant.name,
                spectrum.share_2_8,
                spectrum.share_8_16,
                spectrum.centroid_2_16,
                spectrum.flatness_2_16
            ));
        }
    }

    fs::write(output.join("metrics.csv"), table).expect("write metrics table");
    println!("metrics -> {}", output.join("metrics.csv").display());
}
