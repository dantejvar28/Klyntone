//! Objective audio analysis ("Oídos del Agente") for rendered buffers and WAV files.
//!
//! Computes ITU-R BS.1770-4 / EBU R128 loudness, 4x oversampled true peak,
//! dynamics, Welch-averaged FFT band energies & dominant peaks, stereo/low-end
//! phase correlation, and sanity checks (clipping, DC offset, silence).

use std::f64::consts::{PI, TAU};
use std::path::Path;
use std::sync::Arc;

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};

use crate::error::{ToolError, ToolResult};

/// Floor in dBFS / LUFS used to keep serialized JSON numbers finite on silence.
pub const SILENCE_FLOOR_DB: f64 = -144.0;

const SILENCE_THRESHOLD_DB: f64 = -70.0;
const CLIPPING_THRESHOLD_AMP: f32 = 0.9999;
const DC_OFFSET_THRESHOLD: f64 = 0.005;
const LOW_END_CROSSOVER_HZ: f64 = 150.0;
const FFT_SIZE: usize = 8192;
const MAX_DOMINANT_PEAKS: usize = 5;
const TRUE_PEAK_PHASES: usize = 4;
const TRUE_PEAK_TAPS_PER_PHASE: usize = 16;
const TRUE_PEAK_KAISER_BETA: f64 = 8.0;

/// Average and peak energy (in dBFS) within a single frequency band.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BandEnergy {
    pub avg_dbfs: f64,
    pub peak_dbfs: f64,
}

/// Six-band spectral energy breakdown (20 Hz – 20 kHz).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpectrumBands {
    /// 20 – 60 Hz
    pub sub: BandEnergy,
    /// 60 – 250 Hz
    pub bass: BandEnergy,
    /// 250 – 500 Hz
    pub low_mid: BandEnergy,
    /// 500 – 2000 Hz
    pub mid: BandEnergy,
    /// 2000 – 6000 Hz
    pub high_mid: BandEnergy,
    /// 6000 – 20000 Hz
    pub presence_air: BandEnergy,
}

/// A dominant or resonant spectral peak estimated via parabolic bin interpolation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DominantPeak {
    pub freq_hz: f64,
    pub magnitude_db: f64,
}

/// Per-channel and overall sample peak levels in dBFS.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SamplePeakDbfs {
    pub left: f64,
    pub right: f64,
    pub max: f64,
}

/// Full objective analysis report for an audio buffer or WAV file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioAnalysisReport {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: usize,
    pub duration_seconds: f64,

    // Loudness (ITU-R BS.1770-4 / EBU R128)
    pub integrated_lufs: f64,
    pub short_term_max_lufs: f64,
    pub momentary_max_lufs: f64,
    pub lra_lu: f64,

    // Dynamics
    pub sample_peak_dbfs: SamplePeakDbfs,
    pub true_peak_dbtp: f64,
    pub rms_dbfs: f64,
    pub crest_factor_db: f64,

    // Spectrum (Welch FFT with Hann window & 50% overlap)
    pub bands: SpectrumBands,
    pub dominant_peaks_hz: Vec<DominantPeak>,

    // Stereo image
    pub stereo_correlation: f64,
    pub lr_balance_db: f64,
    pub low_end_correlation: f64,

    // Sanity checks
    pub clipped_samples: usize,
    pub has_clipping: bool,
    pub dc_offset: f64,
    pub has_dc_offset: bool,
    pub silence_ratio: f64,
    pub is_silent: bool,

    // Human-readable diagnostics
    pub warnings: Vec<String>,
    pub summary: String,
}

/// Band-by-band average energy deltas (`B - A`, in dB).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BandDeltasDb {
    pub sub: f64,
    pub bass: f64,
    pub low_mid: f64,
    pub mid: f64,
    pub high_mid: f64,
    pub presence_air: f64,
}

/// A/B comparison report between two audio files (`delta = B - A`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioComparisonReport {
    pub a: AudioAnalysisReport,
    pub b: AudioAnalysisReport,
    pub delta_integrated_lufs: f64,
    pub delta_true_peak_dbtp: f64,
    pub delta_crest_factor_db: f64,
    pub delta_bands_db: BandDeltasDb,
    pub delta_stereo_correlation: f64,
    pub summary: String,
}

/// Reads an uncompressed PCM (8/16/24/32-bit int) or 32-bit float WAV file via `hound`
/// into interleaved `f32` samples normalized to `[-1.0, 1.0]`.
pub fn load_wav_samples(path: &Path) -> ToolResult<(Vec<f32>, u32, u16)> {
    if !path.exists() {
        return Err(ToolError::NotFound(format!(
            "audio file not found: {}",
            path.display()
        )));
    }

    let mut reader = hound::WavReader::open(path).map_err(|err| match err {
        hound::Error::IoError(io_err) => ToolError::Io(io_err),
        other => ToolError::Validation(format!(
            "failed to open WAV file '{}': {other}",
            path.display()
        )),
    })?;

    let spec = reader.spec();
    if spec.sample_rate == 0 {
        return Err(ToolError::Validation(format!(
            "WAV file '{}' has invalid sample_rate 0",
            path.display()
        )));
    }
    if spec.channels == 0 || spec.channels > 2 {
        return Err(ToolError::Validation(format!(
            "WAV file '{}' has {} channels; only mono (1) and stereo (2) are supported",
            path.display(),
            spec.channels
        )));
    }

    let samples: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .map(|res| {
                res.map_err(|err| {
                    ToolError::Validation(format!(
                        "failed to decode float32 WAV '{}': {err}",
                        path.display()
                    ))
                })
            })
            .collect::<ToolResult<Vec<f32>>>()?,
        (hound::SampleFormat::Int, bits @ (8 | 16 | 24 | 32)) => {
            let scale = ((1i64 << (bits - 1)) - 1) as f64;
            reader
                .samples::<i32>()
                .map(|res| {
                    res.map(|s| ((s as f64) / scale).clamp(-1.0, 1.0) as f32)
                        .map_err(|err| {
                            ToolError::Validation(format!(
                                "failed to decode int{bits} WAV '{}': {err}",
                                path.display()
                            ))
                        })
                })
                .collect::<ToolResult<Vec<f32>>>()?
        }
        (fmt, bits) => {
            return Err(ToolError::Validation(format!(
                "unsupported WAV sample format ({fmt:?}, {bits}-bit) in '{}'",
                path.display()
            )));
        }
    };

    Ok((samples, spec.sample_rate, spec.channels))
}

/// Loads a WAV file from disk and computes its [`AudioAnalysisReport`].
pub fn analyze_wav(path: &Path) -> ToolResult<AudioAnalysisReport> {
    let (samples, sample_rate, channels) = load_wav_samples(path)?;
    analyze_samples(&samples, sample_rate, channels)
}

/// Compares two precomputed [`AudioAnalysisReport`]s (`delta = b - a`).
pub fn compare_reports(a: AudioAnalysisReport, b: AudioAnalysisReport) -> AudioComparisonReport {
    let delta_integrated_lufs = b.integrated_lufs - a.integrated_lufs;
    let delta_true_peak_dbtp = b.true_peak_dbtp - a.true_peak_dbtp;
    let delta_crest_factor_db = b.crest_factor_db - a.crest_factor_db;
    let delta_stereo_correlation = b.stereo_correlation - a.stereo_correlation;
    let delta_bands_db = BandDeltasDb {
        sub: b.bands.sub.avg_dbfs - a.bands.sub.avg_dbfs,
        bass: b.bands.bass.avg_dbfs - a.bands.bass.avg_dbfs,
        low_mid: b.bands.low_mid.avg_dbfs - a.bands.low_mid.avg_dbfs,
        mid: b.bands.mid.avg_dbfs - a.bands.mid.avg_dbfs,
        high_mid: b.bands.high_mid.avg_dbfs - a.bands.high_mid.avg_dbfs,
        presence_air: b.bands.presence_air.avg_dbfs - a.bands.presence_air.avg_dbfs,
    };

    let summary = format!(
        "A/B Delta (B - A): LUFS {:+.2} LU | True Peak {:+.2} dB | Crest {:+.2} dB | Corr {:+.3}",
        delta_integrated_lufs,
        delta_true_peak_dbtp,
        delta_crest_factor_db,
        delta_stereo_correlation
    );

    AudioComparisonReport {
        a,
        b,
        delta_integrated_lufs,
        delta_true_peak_dbtp,
        delta_crest_factor_db,
        delta_bands_db,
        delta_stereo_correlation,
        summary,
    }
}

/// Loads two WAV files from disk and computes their [`AudioComparisonReport`] (`delta = b - a`).
pub fn compare_wavs(path_a: &Path, path_b: &Path) -> ToolResult<AudioComparisonReport> {
    let a = analyze_wav(path_a)?;
    let b = analyze_wav(path_b)?;
    Ok(compare_reports(a, b))
}

/// Analyzes an interleaved mono or stereo `f32` buffer at `sample_rate`.
pub fn analyze_samples(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> ToolResult<AudioAnalysisReport> {
    if sample_rate == 0 {
        return Err(ToolError::Validation(
            "sample_rate must be greater than 0".to_string(),
        ));
    }
    if channels == 0 || channels > 2 {
        return Err(ToolError::Validation(format!(
            "unsupported channel count {channels}; expected 1 (mono) or 2 (stereo)"
        )));
    }
    let ch = usize::from(channels);
    if !samples.len().is_multiple_of(ch) {
        return Err(ToolError::Validation(format!(
            "interleaved sample count ({}) is not a multiple of channels ({channels})",
            samples.len()
        )));
    }

    let frames = samples.len() / ch;
    let duration_seconds = frames as f64 / f64::from(sample_rate);

    if frames == 0 {
        let silent_band = BandEnergy {
            avg_dbfs: SILENCE_FLOOR_DB,
            peak_dbfs: SILENCE_FLOOR_DB,
        };
        let warnings = vec!["Audio buffer is empty (0 frames)".to_string()];
        let summary = format!(
            "LUFS: {SILENCE_FLOOR_DB:.1} | True Peak: {SILENCE_FLOOR_DB:.1} dBTP | RMS: {SILENCE_FLOOR_DB:.1} dBFS | Silent (0 frames)"
        );
        return Ok(AudioAnalysisReport {
            sample_rate,
            channels,
            frames: 0,
            duration_seconds: 0.0,
            integrated_lufs: SILENCE_FLOOR_DB,
            short_term_max_lufs: SILENCE_FLOOR_DB,
            momentary_max_lufs: SILENCE_FLOOR_DB,
            lra_lu: 0.0,
            sample_peak_dbfs: SamplePeakDbfs {
                left: SILENCE_FLOOR_DB,
                right: SILENCE_FLOOR_DB,
                max: SILENCE_FLOOR_DB,
            },
            true_peak_dbtp: SILENCE_FLOOR_DB,
            rms_dbfs: SILENCE_FLOOR_DB,
            crest_factor_db: 0.0,
            bands: SpectrumBands {
                sub: silent_band,
                bass: silent_band,
                low_mid: silent_band,
                mid: silent_band,
                high_mid: silent_band,
                presence_air: silent_band,
            },
            dominant_peaks_hz: Vec::new(),
            stereo_correlation: 0.0,
            lr_balance_db: 0.0,
            low_end_correlation: 0.0,
            clipped_samples: 0,
            has_clipping: false,
            dc_offset: 0.0,
            has_dc_offset: false,
            silence_ratio: 1.0,
            is_silent: true,
            warnings,
            summary,
        });
    }

    // Deinterleave to f64 channels (sanitizing non-finite values while counting them as clipped).
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(if ch == 2 { frames } else { 0 });
    let mut clipped_samples = 0usize;
    let mut sum_l = 0.0f64;
    let mut sum_r = 0.0f64;
    let mut sum_sq_l = 0.0f64;
    let mut sum_sq_r = 0.0f64;
    let mut peak_l = 0.0f64;
    let mut peak_r = 0.0f64;

    if ch == 1 {
        for &raw in samples {
            let s = sanitize_and_count_clip(raw, &mut clipped_samples);
            left.push(s);
            sum_l += s;
            sum_sq_l += s * s;
            peak_l = peak_l.max(s.abs());
        }
        sum_r = sum_l;
        sum_sq_r = sum_sq_l;
        peak_r = peak_l;
    } else {
        for &[raw_l, raw_r] in samples.as_chunks::<2>().0 {
            let l = sanitize_and_count_clip(raw_l, &mut clipped_samples);
            let r = sanitize_and_count_clip(raw_r, &mut clipped_samples);
            left.push(l);
            right.push(r);
            sum_l += l;
            sum_r += r;
            sum_sq_l += l * l;
            sum_sq_r += r * r;
            peak_l = peak_l.max(l.abs());
            peak_r = peak_r.max(r.abs());
        }
    }

    let left_peak_db = amp_to_db(peak_l);
    let right_peak_db = amp_to_db(peak_r);
    let max_peak_amp = peak_l.max(peak_r);
    let max_peak_db = amp_to_db(max_peak_amp);
    let sample_peak_dbfs = SamplePeakDbfs {
        left: left_peak_db,
        right: right_peak_db,
        max: max_peak_db,
    };

    let mean_sq_all = if ch == 1 {
        sum_sq_l / frames as f64
    } else {
        (sum_sq_l + sum_sq_r) / (2.0 * frames as f64)
    };
    let rms_dbfs = power_to_db(mean_sq_all);
    let crest_factor_db = (max_peak_db - rms_dbfs).max(0.0);

    let has_clipping = clipped_samples > 0;
    let mean_l = sum_l / frames as f64;
    let mean_r = sum_r / frames as f64;
    let dc_offset = if ch == 1 {
        mean_l
    } else {
        0.5 * (mean_l + mean_r)
    };
    let has_dc_offset = dc_offset.abs() >= DC_OFFSET_THRESHOLD
        || mean_l.abs() >= DC_OFFSET_THRESHOLD
        || mean_r.abs() >= DC_OFFSET_THRESHOLD;

    let silence_ratio = compute_silence_ratio(&left, &right, sample_rate);
    let is_silent = rms_dbfs < SILENCE_THRESHOLD_DB;

    let true_peak_amp = compute_true_peak_amp(&left, &right, max_peak_amp);
    let true_peak_dbtp = amp_to_db(true_peak_amp);

    let loudness = compute_bs1770_loudness(&left, &right, sample_rate);

    let (bands, dominant_peaks_hz) = compute_spectrum(&left, &right, sample_rate);

    let (stereo_correlation, lr_balance_db, low_end_correlation) = if ch == 1 {
        let corr = if is_silent { 0.0 } else { 1.0 };
        (corr, 0.0, corr)
    } else {
        let corr = pearson_correlation(&left, &right);
        let rms_l_db = power_to_db(sum_sq_l / frames as f64);
        let rms_r_db = power_to_db(sum_sq_r / frames as f64);
        let lr_balance_db = rms_l_db - rms_r_db;
        let low_end_correlation = compute_low_end_correlation(&left, &right, sample_rate);
        (corr, lr_balance_db, low_end_correlation)
    };

    let warnings = build_warnings(
        channels,
        clipped_samples,
        has_clipping,
        sample_peak_dbfs.max,
        true_peak_dbtp,
        rms_dbfs,
        is_silent,
        silence_ratio,
        stereo_correlation,
        low_end_correlation,
        lr_balance_db,
        dc_offset,
        has_dc_offset,
    );

    let summary = format!(
        "LUFS: {:.2} (Mmax {:.2}, Smax {:.2}, LRA {:.2} LU) | True Peak: {:.2} dBTP | RMS: {:.2} dBFS | Crest: {:.2} dB | Corr: {:+.2} (Low {:+.2}) | Warnings: {}",
        loudness.integrated_lufs,
        loudness.momentary_max_lufs,
        loudness.short_term_max_lufs,
        loudness.lra_lu,
        true_peak_dbtp,
        rms_dbfs,
        crest_factor_db,
        stereo_correlation,
        low_end_correlation,
        warnings.len(),
    );

    Ok(AudioAnalysisReport {
        sample_rate,
        channels,
        frames,
        duration_seconds,
        integrated_lufs: loudness.integrated_lufs,
        short_term_max_lufs: loudness.short_term_max_lufs,
        momentary_max_lufs: loudness.momentary_max_lufs,
        lra_lu: loudness.lra_lu,
        sample_peak_dbfs,
        true_peak_dbtp,
        rms_dbfs,
        crest_factor_db,
        bands,
        dominant_peaks_hz,
        stereo_correlation,
        lr_balance_db,
        low_end_correlation,
        clipped_samples,
        has_clipping,
        dc_offset,
        has_dc_offset,
        silence_ratio,
        is_silent,
        warnings,
        summary,
    })
}

#[inline]
fn sanitize_and_count_clip(raw: f32, clipped_samples: &mut usize) -> f64 {
    if !raw.is_finite() {
        *clipped_samples += 1;
        return 0.0;
    }
    if raw.abs() >= CLIPPING_THRESHOLD_AMP {
        *clipped_samples += 1;
    }
    f64::from(raw)
}

#[inline]
fn amp_to_db(amp: f64) -> f64 {
    if amp <= 0.0 || !amp.is_finite() {
        return SILENCE_FLOOR_DB;
    }
    (20.0 * amp.log10()).max(SILENCE_FLOOR_DB)
}

#[inline]
fn power_to_db(power: f64) -> f64 {
    if power <= 0.0 || !power.is_finite() {
        return SILENCE_FLOOR_DB;
    }
    (10.0 * power.log10()).max(SILENCE_FLOOR_DB)
}

fn compute_silence_ratio(left: &[f64], right: &[f64], sample_rate: u32) -> f64 {
    let frames = left.len();
    if frames == 0 {
        return 1.0;
    }
    let window_frames = ((0.05 * f64::from(sample_rate)).round() as usize).max(1);
    let silence_amp_thresh = 10.0_f64.powf(SILENCE_THRESHOLD_DB / 10.0);
    let stereo = !right.is_empty();

    let mut total_windows = 0usize;
    let mut silent_windows = 0usize;
    let mut start = 0usize;

    while start < frames {
        let end = (start + window_frames).min(frames);
        let len = (end - start) as f64;
        let mut sum_sq = 0.0f64;
        if stereo {
            for i in start..end {
                sum_sq += left[i] * left[i] + right[i] * right[i];
            }
            sum_sq /= 2.0 * len;
        } else {
            for &s in &left[start..end] {
                sum_sq += s * s;
            }
            sum_sq /= len;
        }
        total_windows += 1;
        if sum_sq < silence_amp_thresh {
            silent_windows += 1;
        }
        start = end;
    }

    silent_windows as f64 / total_windows.max(1) as f64
}

// ============================================================================
// 4x Oversampled True Peak (Kaiser-windowed polyphase sinc FIR)
// ============================================================================

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half_x_sq = 0.25 * x * x;
    for k in 1..25 {
        let kf = k as f64;
        term *= half_x_sq / (kf * kf);
        sum += term;
    }
    sum
}

fn build_true_peak_polyphase_bank() -> [[f64; TRUE_PEAK_TAPS_PER_PHASE]; TRUE_PEAK_PHASES - 1] {
    let mut bank = [[0.0f64; TRUE_PEAK_TAPS_PER_PHASE]; TRUE_PEAK_PHASES - 1];
    let i0_beta = bessel_i0(TRUE_PEAK_KAISER_BETA);
    let half_taps = (TRUE_PEAK_TAPS_PER_PHASE / 2) as f64;
    let center_idx = (TRUE_PEAK_TAPS_PER_PHASE / 2 - 1) as f64;

    for (phase_idx, row) in bank.iter_mut().enumerate() {
        let p = (phase_idx + 1) as f64 / TRUE_PEAK_PHASES as f64;
        let mut sum = 0.0;
        for (m, tap) in row.iter_mut().enumerate() {
            let d = m as f64 - center_idx - p;
            let sinc = if d.abs() < 1e-12 {
                1.0
            } else {
                (PI * d).sin() / (PI * d)
            };
            let pos = d / half_taps;
            let win = if pos.abs() >= 1.0 {
                0.0
            } else {
                bessel_i0(TRUE_PEAK_KAISER_BETA * (1.0 - pos * pos).sqrt()) / i0_beta
            };
            let val = sinc * win;
            *tap = val;
            sum += val;
        }
        for tap in row.iter_mut() {
            *tap /= sum;
        }
    }
    bank
}

fn true_peak_channel(
    channel: &[f64],
    bank: &[[f64; TRUE_PEAK_TAPS_PER_PHASE]; TRUE_PEAK_PHASES - 1],
    mut max_peak: f64,
) -> f64 {
    let n = channel.len();
    let half = (TRUE_PEAK_TAPS_PER_PHASE / 2 - 1) as isize;
    for center in 0..n {
        let base = center as isize - half;
        for phase in bank {
            let mut acc = 0.0f64;
            for (m, &coeff) in phase.iter().enumerate() {
                let idx = base + m as isize;
                if idx >= 0 && (idx as usize) < n {
                    acc += channel[idx as usize] * coeff;
                }
            }
            max_peak = max_peak.max(acc.abs());
        }
    }
    max_peak
}

fn compute_true_peak_amp(left: &[f64], right: &[f64], sample_peak_amp: f64) -> f64 {
    let bank = build_true_peak_polyphase_bank();
    let mut max_peak = true_peak_channel(left, &bank, sample_peak_amp);
    if !right.is_empty() {
        max_peak = true_peak_channel(right, &bank, max_peak);
    }
    max_peak
}

// ============================================================================
// ITU-R BS.1770-4 / EBU R128 K-Weighting & Gated Loudness
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct Biquad64 {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad64 {
    fn new(b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) -> Self {
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// ITU-R BS.1770-4 Stage 1 high-shelf pre-filter (+4 dB around 1682 Hz) for any `sample_rate`.
    fn k_weighting_stage1(sample_rate: f64) -> Self {
        const F0: f64 = 1681.974450955533;
        const G_DB: f64 = 3.999843853973347;
        const Q: f64 = 0.7071752369554196;
        const VB_EXP: f64 = 0.4996667741545416;

        let k = (PI * F0 / sample_rate).tan();
        let vh = 10.0_f64.powf(G_DB / 20.0);
        let vb = vh.powf(VB_EXP);
        let a0 = 1.0 + k / Q + k * k;

        let b0 = (vh + vb * k / Q + k * k) / a0;
        let b1 = 2.0 * (k * k - vh) / a0;
        let b2 = (vh - vb * k / Q + k * k) / a0;
        let a1 = 2.0 * (k * k - 1.0) / a0;
        let a2 = (1.0 - k / Q + k * k) / a0;
        Self::new(b0, b1, b2, a1, a2)
    }

    /// ITU-R BS.1770-4 Stage 2 RLB high-pass filter (~38.14 Hz) for any `sample_rate`.
    fn k_weighting_stage2(sample_rate: f64) -> Self {
        const F0: f64 = 38.13547087602444;
        const Q: f64 = 0.5003270373238773;

        let k = (PI * F0 / sample_rate).tan();
        let a0 = 1.0 + k / Q + k * k;
        // Per ITU-R BS.1770-4, numerator stays unnormalized (1, -2, 1) and is compensated by -0.691 LUFS.
        let a1 = 2.0 * (k * k - 1.0) / a0;
        let a2 = (1.0 - k / Q + k * k) / a0;
        Self::new(1.0, -2.0, 1.0, a1, a2)
    }

    /// 2nd-order Butterworth low-pass filter at `cutoff_hz`.
    fn butterworth_lowpass(sample_rate: f64, cutoff_hz: f64) -> Self {
        let clamped = cutoff_hz.clamp(10.0, sample_rate * 0.49);
        let w0 = TAU * clamped / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b0 = ((1.0 - cos_w0) * 0.5) / a0;
        let b1 = (1.0 - cos_w0) / a0;
        let b2 = b0;
        let a1 = (-2.0 * cos_w0) / a0;
        let a2 = (1.0 - alpha) / a0;
        Self::new(b0, b1, b2, a1, a2)
    }
}

struct LoudnessMetrics {
    integrated_lufs: f64,
    short_term_max_lufs: f64,
    momentary_max_lufs: f64,
    lra_lu: f64,
}

#[inline]
fn energy_to_lufs(z: f64) -> f64 {
    if z <= 0.0 || !z.is_finite() {
        return SILENCE_FLOOR_DB;
    }
    (-0.691 + 10.0 * z.log10()).max(SILENCE_FLOOR_DB)
}

fn compute_block_energies(
    prefix: &[f64],
    frames: usize,
    window_len: usize,
    step: usize,
) -> Vec<f64> {
    if frames == 0 {
        return Vec::new();
    }
    if frames <= window_len {
        let z = prefix[frames] / frames as f64;
        return vec![z];
    }
    let mut energies = Vec::with_capacity((frames - window_len) / step + 1);
    let mut start = 0usize;
    while start + window_len <= frames {
        let end = start + window_len;
        let z = (prefix[end] - prefix[start]) / window_len as f64;
        energies.push(z);
        start += step;
    }
    energies
}

fn percentile_sorted(sorted: &[f64], pct: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = (pct / 100.0) * (sorted.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    if lo == hi {
        sorted[lo]
    } else {
        let frac = pos - lo as f64;
        sorted[lo] + frac * (sorted[hi] - sorted[lo])
    }
}

fn compute_bs1770_loudness(left: &[f64], right: &[f64], sample_rate: u32) -> LoudnessMetrics {
    let frames = left.len();
    let sr = f64::from(sample_rate);

    let mut s1_l = Biquad64::k_weighting_stage1(sr);
    let mut s2_l = Biquad64::k_weighting_stage2(sr);
    let mut s1_r = Biquad64::k_weighting_stage1(sr);
    let mut s2_r = Biquad64::k_weighting_stage2(sr);

    // Prefix sum of channel-weighted squared K-filtered samples (g_L = g_R = 1.0).
    let mut prefix = Vec::with_capacity(frames + 1);
    prefix.push(0.0f64);
    let mut acc = 0.0f64;

    if right.is_empty() {
        for &sample in left {
            let y = s2_l.process(s1_l.process(sample));
            acc += y * y;
            prefix.push(acc);
        }
    } else {
        for (&l, &r) in left.iter().zip(right.iter()) {
            let yl = s2_l.process(s1_l.process(l));
            let yr = s2_r.process(s1_r.process(r));
            acc += yl * yl + yr * yr;
            prefix.push(acc);
        }
    }

    let step = ((0.1 * sr).round() as usize).max(1);
    let win_400ms = ((0.4 * sr).round() as usize).max(1);
    let win_3s = ((3.0 * sr).round() as usize).max(1);

    let m_energies = compute_block_energies(&prefix, frames, win_400ms, step);
    let momentary_max_lufs = m_energies
        .iter()
        .map(|&z| energy_to_lufs(z))
        .fold(SILENCE_FLOOR_DB, f64::max);

    // BS.1770-4 gating: absolute threshold (-70 LUFS), then relative threshold (-10 LU).
    let abs_gated: Vec<f64> = m_energies
        .iter()
        .copied()
        .filter(|&z| energy_to_lufs(z) > SILENCE_THRESHOLD_DB)
        .collect();

    let integrated_lufs = if abs_gated.is_empty() {
        SILENCE_FLOOR_DB
    } else {
        let abs_mean_z = abs_gated.iter().sum::<f64>() / abs_gated.len() as f64;
        let rel_thresh_lufs = energy_to_lufs(abs_mean_z) - 10.0;
        let rel_gated: Vec<f64> = abs_gated
            .iter()
            .copied()
            .filter(|&z| energy_to_lufs(z) > rel_thresh_lufs)
            .collect();
        if rel_gated.is_empty() {
            energy_to_lufs(abs_mean_z)
        } else {
            let rel_mean_z = rel_gated.iter().sum::<f64>() / rel_gated.len() as f64;
            energy_to_lufs(rel_mean_z)
        }
    };

    let s_energies = compute_block_energies(&prefix, frames, win_3s, step);
    let short_term_max_lufs = s_energies
        .iter()
        .map(|&z| energy_to_lufs(z))
        .fold(SILENCE_FLOOR_DB, f64::max);

    // EBU Tech 3342 LRA: 3.0 s blocks, -70 LUFS absolute gate, -20 LU relative gate, P95 - P10.
    let s_abs: Vec<f64> = s_energies
        .iter()
        .copied()
        .filter(|&z| energy_to_lufs(z) > SILENCE_THRESHOLD_DB)
        .collect();
    let lra_lu = if s_abs.len() < 2 {
        0.0
    } else {
        let s_mean_z = s_abs.iter().sum::<f64>() / s_abs.len() as f64;
        let rel_thresh_lra = energy_to_lufs(s_mean_z) - 20.0;
        let mut s_rel_lufs: Vec<f64> = s_abs
            .iter()
            .map(|&z| energy_to_lufs(z))
            .filter(|&l| l >= rel_thresh_lra)
            .collect();
        if s_rel_lufs.len() < 2 {
            0.0
        } else {
            s_rel_lufs.sort_by(|a, b| a.total_cmp(b));
            (percentile_sorted(&s_rel_lufs, 95.0) - percentile_sorted(&s_rel_lufs, 10.0)).max(0.0)
        }
    };

    LoudnessMetrics {
        integrated_lufs,
        short_term_max_lufs,
        momentary_max_lufs,
        lra_lu,
    }
}

// ============================================================================
// Welch FFT Spectrum & Dominant Peaks
// ============================================================================

#[derive(Clone, Copy)]
enum BandSlot {
    Sub = 0,
    Bass = 1,
    LowMid = 2,
    Mid = 3,
    HighMid = 4,
    PresenceAir = 5,
}

fn classify_band(freq_hz: f64) -> Option<BandSlot> {
    if freq_hz < 20.0 || freq_hz > 20_000.0 {
        None
    } else if freq_hz < 60.0 {
        Some(BandSlot::Sub)
    } else if freq_hz < 250.0 {
        Some(BandSlot::Bass)
    } else if freq_hz < 500.0 {
        Some(BandSlot::LowMid)
    } else if freq_hz < 2_000.0 {
        Some(BandSlot::Mid)
    } else if freq_hz < 6_000.0 {
        Some(BandSlot::HighMid)
    } else {
        Some(BandSlot::PresenceAir)
    }
}

fn hann_window(len: usize) -> Vec<f64> {
    if len <= 1 {
        return vec![1.0; len];
    }
    let denom = len as f64;
    (0..len)
        .map(|i| 0.5 * (1.0 - (TAU * i as f64 / denom).cos()))
        .collect()
}

fn compute_spectrum(
    left: &[f64],
    right: &[f64],
    sample_rate: u32,
) -> (SpectrumBands, Vec<DominantPeak>) {
    let frames = left.len();
    let stereo = !right.is_empty();
    let fft_len = FFT_SIZE;
    let half_bins = fft_len / 2;
    let sr = f64::from(sample_rate);
    let bin_hz = sr / fft_len as f64;

    let mut planner = FftPlanner::<f64>::new();
    let fft: Arc<dyn rustfft::Fft<f64>> = planner.plan_fft_forward(fft_len);

    // If buffer is shorter than FFT_SIZE, use a single Hann window over the available frames, zero-padded to FFT_SIZE.
    let active_len = frames.min(fft_len);
    let window = hann_window(active_len);
    let s1: f64 = window.iter().sum::<f64>().max(1e-12);
    let s2: f64 = window.iter().map(|&w| w * w).sum::<f64>().max(1e-12);

    // Map each bin k in 1..=half_bins to its band (if inside [20, 20000] Hz and <= Nyquist).
    let bin_bands: Vec<Option<BandSlot>> = (0..=half_bins)
        .map(|k| {
            if k == 0 {
                None
            } else {
                classify_band(k as f64 * bin_hz)
            }
        })
        .collect();

    let mut avg_enbw_psd = vec![0.0f64; half_bins + 1];
    let mut avg_coh_power = vec![0.0f64; half_bins + 1];
    let mut band_peak_power = [0.0f64; 6];
    let mut segment_count = 0usize;

    let hop = fft_len / 2;
    let mut buf_l = vec![Complex::new(0.0f64, 0.0f64); fft_len];
    let mut buf_r = if stereo {
        vec![Complex::new(0.0f64, 0.0f64); fft_len]
    } else {
        Vec::new()
    };

    let mut accumulate_segment = |start: usize, seg_len: usize| {
        buf_l.fill(Complex::new(0.0, 0.0));
        for i in 0..seg_len {
            buf_l[i] = Complex::new(left[start + i] * window[i], 0.0);
        }
        fft.process(&mut buf_l);

        if stereo {
            buf_r.fill(Complex::new(0.0, 0.0));
            for i in 0..seg_len {
                buf_r[i] = Complex::new(right[start + i] * window[i], 0.0);
            }
            fft.process(&mut buf_r);
        }

        let mut seg_band_power = [0.0f64; 6];
        let enbw_norm = fft_len as f64 * s2;
        let coh_norm = s1 * s1;

        for k in 1..=half_bins {
            let one_sided_scale = if k == half_bins { 1.0 } else { 2.0 };
            let mag2 = if stereo {
                0.5 * (buf_l[k].norm_sqr() + buf_r[k].norm_sqr())
            } else {
                buf_l[k].norm_sqr()
            };

            let p_enbw = one_sided_scale * mag2 / enbw_norm;
            let p_coh = one_sided_scale * mag2 / coh_norm;

            avg_enbw_psd[k] += p_enbw;
            avg_coh_power[k] += p_coh;

            if let Some(slot) = bin_bands[k] {
                seg_band_power[slot as usize] += p_enbw;
            }
        }

        for idx in 0..6 {
            band_peak_power[idx] = band_peak_power[idx].max(seg_band_power[idx]);
        }
        segment_count += 1;
    };

    if frames <= fft_len {
        accumulate_segment(0, frames);
    } else {
        let mut start = 0usize;
        while start + fft_len <= frames {
            accumulate_segment(start, fft_len);
            start += hop;
        }
        // Include final tail segment if it adds substantial uncovered audio (>= 25% of hop).
        let covered_end = start - hop + fft_len;
        if frames > covered_end && (frames - covered_end) >= hop / 4 {
            accumulate_segment(frames - fft_len, fft_len);
        }
    }

    let inv_segments = 1.0 / segment_count.max(1) as f64;
    let mut band_avg_power = [0.0f64; 6];
    for k in 1..=half_bins {
        avg_enbw_psd[k] *= inv_segments;
        avg_coh_power[k] *= inv_segments;
        if let Some(slot) = bin_bands[k] {
            band_avg_power[slot as usize] += avg_enbw_psd[k];
        }
    }

    let make_band = |idx: usize| BandEnergy {
        avg_dbfs: power_to_db(band_avg_power[idx]),
        peak_dbfs: power_to_db(band_peak_power[idx]),
    };

    let bands = SpectrumBands {
        sub: make_band(BandSlot::Sub as usize),
        bass: make_band(BandSlot::Bass as usize),
        low_mid: make_band(BandSlot::LowMid as usize),
        mid: make_band(BandSlot::Mid as usize),
        high_mid: make_band(BandSlot::HighMid as usize),
        presence_air: make_band(BandSlot::PresenceAir as usize),
    };

    let dominant_peaks_hz = extract_dominant_peaks(&avg_coh_power, bin_hz, sr * 0.5);
    (bands, dominant_peaks_hz)
}

fn extract_dominant_peaks(coh_power: &[f64], bin_hz: f64, nyquist_hz: f64) -> Vec<DominantPeak> {
    let max_freq = nyquist_hz.min(20_000.0);
    if coh_power.len() < 4 || max_freq < 20.0 {
        return Vec::new();
    }

    let min_bin = ((20.0 / bin_hz).ceil() as usize).max(1);
    let max_bin = ((max_freq / bin_hz).floor() as usize).min(coh_power.len() - 2);
    if max_bin <= min_bin {
        return Vec::new();
    }

    let mut candidates: Vec<(usize, DominantPeak)> = Vec::new();
    for k in min_bin..=max_bin {
        let p = coh_power[k];
        if p <= 0.0 || p < coh_power[k - 1] || p < coh_power[k + 1] {
            continue;
        }
        let y0 = power_to_db(p);
        if y0 <= SILENCE_FLOOR_DB + 1.0 {
            continue;
        }
        let ym = power_to_db(coh_power[k - 1]);
        let yp = power_to_db(coh_power[k + 1]);
        let denom = ym - 2.0 * y0 + yp;
        let delta = if denom.abs() > 1e-12 {
            (0.5 * (ym - yp) / denom).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let freq_hz = ((k as f64 + delta) * bin_hz).clamp(20.0, max_freq);
        let mag_db = (y0 - 0.25 * (ym - yp) * delta).clamp(SILENCE_FLOOR_DB, 24.0);
        candidates.push((
            k,
            DominantPeak {
                freq_hz,
                magnitude_db: mag_db,
            },
        ));
    }

    candidates.sort_by(|a, b| b.1.magnitude_db.total_cmp(&a.1.magnitude_db));

    // Suppress closely adjacent sidelobe bins (within 3 bins) while preserving distinct peaks.
    let mut selected: Vec<(usize, DominantPeak)> = Vec::with_capacity(MAX_DOMINANT_PEAKS);
    for (bin, peak) in candidates {
        if selected.iter().any(|(b, _)| b.abs_diff(bin) <= 3) {
            continue;
        }
        selected.push((bin, peak));
        if selected.len() == MAX_DOMINANT_PEAKS {
            break;
        }
    }

    selected.into_iter().map(|(_, peak)| peak).collect()
}

// ============================================================================
// Stereo & Low-End Phase Correlation
// ============================================================================

fn pearson_correlation(left: &[f64], right: &[f64]) -> f64 {
    let mut num = 0.0f64;
    let mut sum_l2 = 0.0f64;
    let mut sum_r2 = 0.0f64;
    for (&l, &r) in left.iter().zip(right.iter()) {
        num += l * r;
        sum_l2 += l * l;
        sum_r2 += r * r;
    }
    let denom = (sum_l2 * sum_r2).sqrt();
    if denom <= 1e-24 || !denom.is_finite() {
        0.0
    } else {
        (num / denom).clamp(-1.0, 1.0)
    }
}

fn compute_low_end_correlation(left: &[f64], right: &[f64], sample_rate: u32) -> f64 {
    let sr = f64::from(sample_rate);
    // 4th-order Linkwitz-Riley low-pass at 150 Hz (two cascaded 2nd-order Butterworth stages).
    let mut lp1_l = Biquad64::butterworth_lowpass(sr, LOW_END_CROSSOVER_HZ);
    let mut lp2_l = Biquad64::butterworth_lowpass(sr, LOW_END_CROSSOVER_HZ);
    let mut lp1_r = Biquad64::butterworth_lowpass(sr, LOW_END_CROSSOVER_HZ);
    let mut lp2_r = Biquad64::butterworth_lowpass(sr, LOW_END_CROSSOVER_HZ);

    let mut num = 0.0f64;
    let mut sum_l2 = 0.0f64;
    let mut sum_r2 = 0.0f64;
    for (&l, &r) in left.iter().zip(right.iter()) {
        let fl = lp2_l.process(lp1_l.process(l));
        let fr = lp2_r.process(lp1_r.process(r));
        num += fl * fr;
        sum_l2 += fl * fl;
        sum_r2 += fr * fr;
    }
    let denom = (sum_l2 * sum_r2).sqrt();
    if denom <= 1e-24 || !denom.is_finite() {
        0.0
    } else {
        (num / denom).clamp(-1.0, 1.0)
    }
}

// ============================================================================
// Diagnostic Warnings
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn build_warnings(
    channels: u16,
    clipped_samples: usize,
    has_clipping: bool,
    sample_peak_dbfs: f64,
    true_peak_dbtp: f64,
    rms_dbfs: f64,
    is_silent: bool,
    silence_ratio: f64,
    stereo_correlation: f64,
    low_end_correlation: f64,
    lr_balance_db: f64,
    dc_offset: f64,
    has_dc_offset: bool,
) -> Vec<String> {
    let mut warnings = Vec::new();

    if has_clipping {
        warnings.push(format!(
            "Clipping detected: {clipped_samples} sample(s) at or above 0 dBFS (sample peak {sample_peak_dbfs:.2} dBFS)"
        ));
    } else if true_peak_dbtp > 0.0 {
        warnings.push(format!(
            "Inter-sample clipping risk: true peak is {true_peak_dbtp:+.2} dBTP (> 0.0 dBTP)"
        ));
    }

    if is_silent {
        warnings.push(format!(
            "Signal is silent (RMS {rms_dbfs:.1} dBFS, below {SILENCE_THRESHOLD_DB:.0} dBFS)"
        ));
    } else if silence_ratio > 0.5 {
        warnings.push(format!(
            "High silence ratio: {:.0}% of signal windows are below {SILENCE_THRESHOLD_DB:.0} dBFS",
            silence_ratio * 100.0
        ));
    }

    if channels == 2 && !is_silent {
        if stereo_correlation < 0.0 {
            warnings.push(format!(
                "Negative stereo correlation ({stereo_correlation:+.2}); severe phase cancellation when summed to mono"
            ));
        }
        if low_end_correlation < 0.0 {
            warnings.push(format!(
                "Negative low-end correlation below {LOW_END_CROSSOVER_HZ:.0} Hz ({low_end_correlation:+.2}); poor bass mono-compatibility"
            ));
        }
        if lr_balance_db.abs() > 6.0 {
            warnings.push(format!(
                "Significant L/R channel imbalance ({lr_balance_db:+.1} dB)"
            ));
        }
    }

    if has_dc_offset {
        warnings.push(format!(
            "Significant DC offset detected ({dc_offset:+.4} average)"
        ));
    }

    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gen_sine(
        sample_rate: u32,
        duration_sec: f64,
        freq_hz: f64,
        amp: f32,
        channels: u16,
    ) -> Vec<f32> {
        let frames = (duration_sec * f64::from(sample_rate)).round() as usize;
        let mut out = Vec::with_capacity(frames * usize::from(channels));
        for n in 0..frames {
            let v = amp * ((TAU * freq_hz * n as f64 / f64::from(sample_rate)).sin() as f32);
            for _ in 0..channels {
                out.push(v);
            }
        }
        out
    }

    #[test]
    fn sine_1khz_at_minus_14_dbfs_rms_matches_expected_metrics() {
        // 1 kHz sine with RMS = -14 dBFS => peak amplitude = sqrt(2) * 10^(-14/20) (~ -10.99 dBFS).
        let sr = 48_000;
        let rms_target = 10.0_f64.powf(-14.0 / 20.0);
        let peak_amp = (std::f64::consts::SQRT_2 * rms_target) as f32;
        let mono = gen_sine(sr, 2.0, 1000.0, peak_amp, 1);

        let report = analyze_samples(&mono, sr, 1).unwrap();
        assert!(
            (report.rms_dbfs - (-14.0)).abs() < 0.05,
            "rms={}",
            report.rms_dbfs
        );
        assert!(
            (report.sample_peak_dbfs.max - (-10.9897)).abs() < 0.05,
            "peak={}",
            report.sample_peak_dbfs.max
        );
        assert!(
            (report.true_peak_dbtp - (-10.9897)).abs() < 0.05,
            "true_peak={}",
            report.true_peak_dbtp
        );
        assert!(
            (report.crest_factor_db - 3.0103).abs() < 0.05,
            "crest={}",
            report.crest_factor_db
        );
        // BS.1770-4: mono 1 kHz sine with RMS -14 dBFS => ~ -14.0 LUFS.
        assert!(
            (report.integrated_lufs - (-14.0)).abs() < 0.25,
            "lufs={}",
            report.integrated_lufs
        );
        assert!((report.lra_lu).abs() < 0.1, "lra={}", report.lra_lu);

        // Dominant band is `mid` (500-2000 Hz) at ~ -14 dBFS.
        assert!(
            (report.bands.mid.avg_dbfs - (-14.0)).abs() < 0.2,
            "mid={:?}",
            report.bands.mid
        );
        assert!(report.bands.mid.avg_dbfs > report.bands.sub.avg_dbfs + 30.0);
        assert!(report.bands.mid.avg_dbfs > report.bands.bass.avg_dbfs + 30.0);
        assert!(report.bands.mid.avg_dbfs > report.bands.low_mid.avg_dbfs + 30.0);
        assert!(report.bands.mid.avg_dbfs > report.bands.high_mid.avg_dbfs + 30.0);
        assert!(report.bands.mid.avg_dbfs > report.bands.presence_air.avg_dbfs + 30.0);

        let top_peak = report.dominant_peaks_hz.first().expect("dominant peak");
        assert!(
            (top_peak.freq_hz - 1000.0).abs() < 1.5,
            "top_peak={top_peak:?}"
        );
        assert!(!report.has_clipping);
        assert!(!report.has_dc_offset);
        assert!(!report.is_silent);
        assert_eq!(report.silence_ratio, 0.0);
    }

    #[test]
    fn k_weighting_adapts_to_44100_and_96000_hz() {
        let rms_target = 10.0_f64.powf(-14.0 / 20.0);
        let peak_amp = (std::f64::consts::SQRT_2 * rms_target) as f32;

        for sr in [44_100, 48_000, 96_000] {
            let mono = gen_sine(sr, 1.5, 1000.0, peak_amp, 1);
            let report = analyze_samples(&mono, sr, 1).unwrap();
            assert!(
                (report.integrated_lufs - (-14.0)).abs() < 0.25,
                "sr={sr}, lufs={}",
                report.integrated_lufs
            );
        }
    }

    #[test]
    fn true_peak_detects_intersample_peak_above_sample_peak() {
        // Nyquist/2 (fs/4) cosine shifted by pi/4 produces samples +/- 0.7071 (-3.01 dBFS)
        // while the continuous reconstructed waveform peaks at 1.0 (0.0 dBTP).
        // Fade the edges over 64 samples so boundary step discontinuities do not add Gibbs overshoot.
        let sr = 48_000;
        let frames = 4800;
        let fade = 64usize;
        let mut mono = Vec::with_capacity(frames);
        for n in 0..frames {
            let env = if n < fade {
                0.5 * (1.0 - (PI * n as f64 / fade as f64).cos())
            } else if n >= frames - fade {
                0.5 * (1.0 - (PI * (frames - 1 - n) as f64 / fade as f64).cos())
            } else {
                1.0
            };
            let phase = TAU * (sr as f64 / 4.0) * n as f64 / f64::from(sr) - PI / 4.0;
            mono.push((env * phase.cos()) as f32);
        }
        let report = analyze_samples(&mono, sr, 1).unwrap();
        assert!(
            (report.sample_peak_dbfs.max - (-3.01)).abs() < 0.05,
            "sample_peak={}",
            report.sample_peak_dbfs.max
        );
        assert!(
            (report.true_peak_dbtp - 0.0).abs() < 0.05,
            "true_peak={}",
            report.true_peak_dbtp
        );
        assert!(report.true_peak_dbtp > report.sample_peak_dbfs.max + 2.5);
    }

    #[test]
    fn phase_inverted_stereo_reports_negative_correlation_and_warnings() {
        let sr = 48_000;
        let frames = sr as usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            // Mix 80 Hz + 1 kHz so both broadband and low-end (<150 Hz) carry energy.
            let t = n as f64 / f64::from(sr);
            let s = 0.25 * (TAU * 80.0 * t).sin() + 0.25 * (TAU * 1000.0 * t).sin();
            stereo.push(s as f32);
            stereo.push((-s) as f32);
        }

        let report = analyze_samples(&stereo, sr, 2).unwrap();
        assert!(
            (report.stereo_correlation - (-1.0)).abs() < 1e-3,
            "corr={}",
            report.stereo_correlation
        );
        assert!(
            (report.low_end_correlation - (-1.0)).abs() < 1e-2,
            "low_corr={}",
            report.low_end_correlation
        );
        assert!(report.lr_balance_db.abs() < 0.05);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("Negative stereo correlation")),
            "warnings={:?}",
            report.warnings
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("Negative low-end correlation")),
            "warnings={:?}",
            report.warnings
        );
    }

    #[test]
    fn clipped_signal_flags_clipping_and_counts_samples() {
        let sr = 48_000;
        let mut mono = gen_sine(sr, 0.5, 440.0, 1.2, 1);
        // Ensure exact clipping samples exist.
        assert!(mono.iter().any(|s| s.abs() >= CLIPPING_THRESHOLD_AMP));
        // Add explicit 1.0 and -1.0 samples at start.
        mono[0] = 1.0;
        mono[1] = -1.0;

        let report = analyze_samples(&mono, sr, 1).unwrap();
        assert!(report.has_clipping);
        assert!(report.clipped_samples >= 2);
        assert!(
            report.warnings.iter().any(|w| w.contains("Clipping")),
            "warnings={:?}",
            report.warnings
        );
    }

    #[test]
    fn silent_signal_sets_is_silent_and_finite_metrics() {
        let sr = 48_000;
        let stereo = vec![0.0f32; sr as usize * 2];

        let report = analyze_samples(&stereo, sr, 2).unwrap();
        assert!(report.is_silent);
        assert_eq!(report.silence_ratio, 1.0);
        assert_eq!(report.clipped_samples, 0);
        assert!(!report.has_clipping);
        assert!(report.rms_dbfs <= SILENCE_FLOOR_DB);
        assert!(report.integrated_lufs <= SILENCE_FLOOR_DB);
        assert!(report.warnings.iter().any(|w| w.contains("silent")));
        // All serialized values must be finite (no JSON nulls from -inf/NaN).
        let json = serde_json::to_value(&report).unwrap();
        assert!(json["integrated_lufs"].is_f64());
        assert!(json["true_peak_dbtp"].is_f64());
    }

    #[test]
    fn dc_offset_and_lr_imbalance_are_detected() {
        let sr = 48_000;
        let frames = sr as usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let tone = 0.2 * (TAU * 440.0 * n as f64 / f64::from(sr)).sin();
            stereo.push((tone + 0.05) as f32);
            stereo.push((0.25 * tone + 0.05) as f32);
        }

        let report = analyze_samples(&stereo, sr, 2).unwrap();
        assert!(report.has_dc_offset);
        assert!((report.dc_offset - 0.05).abs() < 1e-3);
        assert!(report.lr_balance_db > 6.0);
        assert!(report.warnings.iter().any(|w| w.contains("DC offset")));
        assert!(report.warnings.iter().any(|w| w.contains("imbalance")));
    }

    #[test]
    fn compare_reports_minus_6db_attenuation_yields_exact_deltas() {
        let sr = 48_000;
        let orig = gen_sine(sr, 1.5, 1000.0, 0.5, 2);
        let gain_minus_6db = 10.0_f32.powf(-6.0 / 20.0);
        let attenuated: Vec<f32> = orig.iter().map(|&s| s * gain_minus_6db).collect();

        let rep_a = analyze_samples(&orig, sr, 2).unwrap();
        let rep_b = analyze_samples(&attenuated, sr, 2).unwrap();
        let cmp = compare_reports(rep_a, rep_b);

        assert!(
            (cmp.delta_integrated_lufs - (-6.0)).abs() < 0.05,
            "delta_lufs={}",
            cmp.delta_integrated_lufs
        );
        assert!(
            (cmp.delta_true_peak_dbtp - (-6.0)).abs() < 0.05,
            "delta_tp={}",
            cmp.delta_true_peak_dbtp
        );
        assert!(
            (cmp.delta_crest_factor_db).abs() < 0.05,
            "delta_crest={}",
            cmp.delta_crest_factor_db
        );
        assert!(
            (cmp.delta_bands_db.mid - (-6.0)).abs() < 0.05,
            "delta_mid={}",
            cmp.delta_bands_db.mid
        );
        assert!(cmp.delta_stereo_correlation.abs() < 1e-4);
    }
}
