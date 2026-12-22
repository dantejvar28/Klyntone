//! Pure-Rust Hum-to-MIDI DSP analysis and musical quantization engine.
//!
//! Converts a monophonic vocal/hum recording into detected musical notes with
//! YIN pitch tracking, median filtering, global tuning-drift compensation,
//! hysteresis note segmentation, Krumhansl-Schmuckler key estimation, and
//! beat quantization.

use std::fmt::Write as _;

const PC_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Krumhansl-Kessler major key probe-tone profile (tonic at index 0).
const MAJOR_PROFILE: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];

/// Krumhansl-Kessler minor key probe-tone profile (tonic at index 0).
const MINOR_PROFILE: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

const MAJOR_SCALE_INTERVALS: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR_SCALE_INTERVALS: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];

/// Configuration for Hum-to-MIDI pitch detection and musical quantization.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HumConfig {
    /// Input audio sample rate in Hz.
    pub sample_rate: u32,
    /// Project tempo in beats per minute.
    pub bpm: f64,
    /// Minimum detectable fundamental frequency in Hz.
    pub min_freq_hz: f32,
    /// Maximum detectable fundamental frequency in Hz.
    pub max_freq_hz: f32,
    /// Minimum valid note duration in milliseconds.
    pub min_note_ms: f32,
    /// RMS energy gate threshold in dBFS below which frames are unvoiced.
    pub rms_gate_db: f32,
    /// YIN CMNDF threshold (lower is stricter, typical 0.10..=0.20).
    pub yin_threshold: f32,
    /// Beat quantization grid in beats (e.g. `0.25` for 1/16 note; `<= 0.0` disables).
    pub quantize_subdivision_beats: f64,
}

impl Default for HumConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            bpm: 120.0,
            min_freq_hz: 65.0,
            max_freq_hz: 1100.0,
            min_note_ms: 80.0,
            rms_gate_db: -45.0,
            yin_threshold: 0.30,
            quantize_subdivision_beats: 0.25,
        }
    }
}

/// Musical scale mode estimated for the hummed phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleMode {
    Major,
    Minor,
}

/// Estimated tonal center and scale mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyEstimate {
    /// Root pitch class in `0..12` (`0` = C, `1` = C#, ..., `11` = B).
    pub root_pc: u8,
    /// Estimated scale mode.
    pub mode: ScaleMode,
    /// Pearson correlation confidence in `[0.0, 1.0]`.
    pub confidence: f32,
}

impl KeyEstimate {
    /// Human-readable key label, e.g. `"C Major"` or `"A Minor"`.
    pub fn label(&self) -> String {
        let pc = PC_NAMES[(self.root_pc % 12) as usize];
        let mode = match self.mode {
            ScaleMode::Major => "Major",
            ScaleMode::Minor => "Minor",
        };
        format!("{pc} {mode}")
    }
}

/// A segmented and quantized note detected from a hummed audio signal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectedNote {
    /// Physical note start time in seconds.
    pub start_sec: f64,
    /// Physical note duration in seconds.
    pub duration_sec: f64,
    /// Musical start position in beats.
    pub start_beats: f64,
    /// Musical duration in beats.
    pub duration_beats: f64,
    /// Raw median detected pitch in fractional MIDI note numbers.
    pub midi_float: f32,
    /// Intended MIDI note after subtracting global tuning drift (`0..=127`).
    pub raw_midi: u8,
    /// Nearest MIDI note within the estimated key/scale (`0..=127`).
    pub snapped_midi: u8,
    /// Residual pitch deviation in cents from `raw_midi` after global drift compensation.
    pub cents_off: f32,
    /// Mean YIN pitch confidence in `[0.0, 1.0]`.
    pub confidence: f32,
    /// MIDI velocity in `40..=120` derived from normalized note RMS.
    pub velocity: u8,
}

/// Full Hum-to-MIDI analysis result for a monophonic audio buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct HumAnalysis {
    /// Tempo used for beat conversion.
    pub bpm: f64,
    /// Estimated global tuning offset in cents (positive = sharp, negative = flat).
    pub global_pitch_offset_cents: f32,
    /// Estimated musical key across the phrase.
    pub estimated_key: KeyEstimate,
    /// Chronologically ordered detected notes.
    pub notes: Vec<DetectedNote>,
}

#[derive(Debug, Clone, Copy)]
struct FramePitch {
    voiced: bool,
    midi_float: f32,
    confidence: f32,
    rms: f32,
}

#[derive(Debug, Clone)]
struct NoteSegment {
    first_frame: usize,
    last_frame: usize,
    midis: Vec<f32>,
    confidences: Vec<f32>,
    rms_values: Vec<f32>,
}

impl NoteSegment {
    fn median_midi(&self) -> f32 {
        median_f32(&self.midis)
    }

    fn mean_confidence(&self) -> f32 {
        if self.confidences.is_empty() {
            return 0.0;
        }
        self.confidences.iter().sum::<f32>() / self.confidences.len() as f32
    }

    fn mean_rms(&self) -> f32 {
        if self.rms_values.is_empty() {
            return 0.0;
        }
        self.rms_values.iter().sum::<f32>() / self.rms_values.len() as f32
    }
}

/// Analyze a monophonic audio buffer into quantized notes, global tuning drift, and key.
pub fn analyze_hum(mono_samples: &[f32], config: &HumConfig) -> HumAnalysis {
    let bpm = if config.bpm.is_finite() && config.bpm > 0.0 {
        config.bpm
    } else {
        120.0
    };

    let empty = HumAnalysis {
        bpm,
        global_pitch_offset_cents: 0.0,
        estimated_key: KeyEstimate {
            root_pc: 0,
            mode: ScaleMode::Major,
            confidence: 0.0,
        },
        notes: Vec::new(),
    };

    if mono_samples.is_empty()
        || config.sample_rate == 0
        || !config.min_freq_hz.is_finite()
        || !config.max_freq_hz.is_finite()
        || config.min_freq_hz <= 0.0
        || config.max_freq_hz <= config.min_freq_hz
    {
        return empty;
    }

    let sr = config.sample_rate as f64;
    let max_tau = ((sr / config.min_freq_hz as f64).ceil() as usize).max(4);
    let min_tau = ((sr / config.max_freq_hz as f64).floor() as usize).max(2);
    if min_tau >= max_tau {
        return empty;
    }

    // ~46 ms analysis window so 75 Hz has >= 3 full periods within the frame.
    let target_frame_len = (sr * 0.046).round() as usize;
    let min_integration_len = (max_tau * 2).max(32);
    let frame_len = target_frame_len.max(max_tau + min_integration_len);
    let integration_len = frame_len - max_tau;
    let hop_size = ((sr * 0.010).round() as usize).max(1);

    if mono_samples.len() < frame_len {
        return empty;
    }

    // Remove DC offset and auto-normalize quiet real-world mic recordings
    // (above -54 dBFS) up to +30 dB toward 0.85 peak so quiet analog mics
    // reliably clear the RMS gate without amplifying pure silence/noise.
    let mut mean = 0.0_f64;
    let mut valid_count = 0usize;
    for &x in mono_samples {
        if x.is_finite() {
            mean += x as f64;
            valid_count += 1;
        }
    }
    let dc = if valid_count > 0 {
        (mean / valid_count as f64) as f32
    } else {
        0.0
    };
    let mut raw_peak = 0.0_f32;
    for &x in mono_samples {
        if x.is_finite() {
            raw_peak = raw_peak.max((x - dc).abs());
        }
    }
    let gain = if raw_peak >= 0.002 {
        (0.85 / raw_peak).clamp(1.0, 32.0)
    } else {
        1.0
    };
    let normalized: Vec<f32> = mono_samples
        .iter()
        .map(|&x| if x.is_finite() { (x - dc) * gain } else { 0.0 })
        .collect();

    let hop_sec = hop_size as f64 / sr;
    let hop_ms = hop_sec * 1000.0;
    let total_sec = normalized.len() as f64 / sr;

    // 1 & 2. Frame-based YIN pitch tracking with RMS gate and confidence filtering.
    let mut frames = Vec::new();
    let mut diff_buf = vec![0.0_f64; max_tau + 1];
    let mut cmndf_buf = vec![1.0_f64; max_tau + 1];

    let mut start = 0;
    while start + frame_len <= normalized.len() {
        let frame = &normalized[start..start + frame_len];
        let pitch = analyze_frame_yin(
            frame,
            sr,
            integration_len,
            min_tau,
            max_tau,
            config,
            &mut diff_buf,
            &mut cmndf_buf,
        );
        frames.push(pitch);
        start += hop_size;
    }

    if frames.is_empty() {
        return empty;
    }

    // 3. 5-frame median filter on valid midi_float values to suppress octave jumps & micro-glitches.
    let filtered_midis = median_filter_voiced(&frames);
    for (frame, filtered) in frames.iter_mut().zip(filtered_midis.iter()) {
        if let Some(m) = filtered {
            frame.midi_float = *m;
        }
    }

    // 4. Global pitch-drift estimation via circular mean over equal-temperament semitone circle.
    let global_offset_st = estimate_global_offset_semitones(&frames);
    let global_pitch_offset_cents = global_offset_st * 100.0;

    // 5. Hysteresis-based note segmentation + short-note merge/drop.
    let segments = segment_notes(
        &frames,
        hop_sec,
        hop_ms,
        frame_len,
        sr,
        total_sec,
        config.min_note_ms as f64,
    );

    if segments.is_empty() {
        return HumAnalysis {
            bpm,
            global_pitch_offset_cents,
            estimated_key: empty.estimated_key,
            notes: Vec::new(),
        };
    }

    let max_note_rms = segments
        .iter()
        .map(NoteSegment::mean_rms)
        .fold(0.0_f32, f32::max);

    let beats_per_sec = bpm / 60.0;
    let quant_step = if config.quantize_subdivision_beats.is_finite()
        && config.quantize_subdivision_beats > 0.0
    {
        Some(config.quantize_subdivision_beats)
    } else {
        None
    };

    // Build initial note list (before scale snapping, which uses the key estimate).
    struct PendingNote {
        start_sec: f64,
        duration_sec: f64,
        start_beats: f64,
        duration_beats: f64,
        midi_float: f32,
        compensated_midi: f32,
        raw_midi: u8,
        cents_off: f32,
        confidence: f32,
        velocity: u8,
    }

    let mut pending = Vec::with_capacity(segments.len());
    let mut prev_end_beats = 0.0_f64;

    for seg in &segments {
        let (start_sec, end_sec) = segment_time_bounds(
            seg.first_frame,
            seg.last_frame,
            frames.len(),
            hop_size,
            frame_len,
            sr,
            total_sec,
        );
        let duration_sec = (end_sec - start_sec).max(0.0);

        let raw_start_beats = start_sec * beats_per_sec;
        let raw_end_beats = end_sec * beats_per_sec;
        let (start_beats, duration_beats) = if let Some(step) = quant_step {
            let q_start = ((raw_start_beats / step).round() * step).max(prev_end_beats);
            let q_end = ((raw_end_beats / step).round() * step).max(q_start + step);
            prev_end_beats = q_end;
            (q_start, q_end - q_start)
        } else {
            (raw_start_beats, (raw_end_beats - raw_start_beats).max(0.0))
        };

        let midi_float = seg.median_midi();
        let compensated_midi = midi_float - global_offset_st;
        let raw_midi = compensated_midi.round().clamp(0.0, 127.0) as u8;
        let cents_off = (compensated_midi - raw_midi as f32) * 100.0;
        let confidence = seg.mean_confidence().clamp(0.0, 1.0);
        let velocity = if max_note_rms > 1e-12 {
            let norm = (seg.mean_rms() / max_note_rms).clamp(0.0, 1.0);
            (40.0 + norm * 80.0).round().clamp(40.0, 120.0) as u8
        } else {
            40
        };

        pending.push(PendingNote {
            start_sec,
            duration_sec,
            start_beats,
            duration_beats,
            midi_float,
            compensated_midi,
            raw_midi,
            cents_off,
            confidence,
            velocity,
        });
    }

    // 6. Krumhansl-Schmuckler key estimation over duration-weighted pitch-class histogram.
    let mut pc_hist = [0.0_f64; 12];
    for note in &pending {
        pc_hist[(note.raw_midi % 12) as usize] += note.duration_sec;
    }
    let estimated_key = estimate_key(&pc_hist);

    let notes = pending
        .into_iter()
        .map(|p| DetectedNote {
            start_sec: p.start_sec,
            duration_sec: p.duration_sec,
            start_beats: p.start_beats,
            duration_beats: p.duration_beats,
            midi_float: p.midi_float,
            raw_midi: p.raw_midi,
            snapped_midi: snap_to_key(p.raw_midi, p.compensated_midi, estimated_key),
            cents_off: p.cents_off,
            confidence: p.confidence,
            velocity: p.velocity,
        })
        .collect();

    HumAnalysis {
        bpm,
        global_pitch_offset_cents,
        estimated_key,
        notes,
    }
}

/// Format a [`HumAnalysis`] as a crisp musical report for an AI composition agent.
pub fn format_hum_for_agent_prompt(
    analysis: &HumAnalysis,
    project_context_hint: Option<&str>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Hum-to-MIDI Analysis Report");
    let _ = writeln!(out);
    let _ = writeln!(out, "- **Tempo**: {:.1} BPM", analysis.bpm);
    let _ = writeln!(
        out,
        "- **Estimated Key**: {} (confidence: {:.2})",
        analysis.estimated_key.label(),
        analysis.estimated_key.confidence
    );
    let _ = writeln!(
        out,
        "- **Global Tuning Drift**: {:+.1} cents",
        analysis.global_pitch_offset_cents
    );
    if let Some(hint) = project_context_hint
        .map(str::trim)
        .filter(|h| !h.is_empty())
    {
        let _ = writeln!(out, "- **Project Context**: {hint}");
    }
    let _ = writeln!(out);

    if analysis.notes.is_empty() {
        let _ = writeln!(
            out,
            "No pitched notes were detected above the RMS/confidence threshold."
        );
        return out;
    }

    let _ = writeln!(out, "## Detected Notes");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| # | Start (beats) | Duration (beats) | Note | Snapped | MIDI Float | Cents Off | Confidence | Velocity |"
    );
    let _ = writeln!(out, "|---|---:|---:|---|---|---:|---:|---:|---:|");

    for (idx, note) in analysis.notes.iter().enumerate() {
        let raw_name = midi_note_name(note.raw_midi);
        let snapped_name = midi_note_name(note.snapped_midi);
        let _ = writeln!(
            out,
            "| {} | {:.2} | {:.2} | {} ({}) | {} ({}) | {:.2} | {:+.1} | {:.2} | {} |",
            idx + 1,
            note.start_beats,
            note.duration_beats,
            raw_name,
            note.raw_midi,
            snapped_name,
            note.snapped_midi,
            note.midi_float,
            note.cents_off,
            note.confidence,
            note.velocity
        );
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "## Agent Instructions");
    let _ = writeln!(
        out,
        "1. Review the raw notes above, paying special attention to any out-of-tune (`Cents Off` near ±30..50), low-confidence, or non-scale chromatic slips where `Note` differs from `Snapped`."
    );
    let _ = writeln!(
        out,
        "2. Refine any incoherent or out-of-tune notes into a musically coherent melody that preserves the hummed melodic contour, rhythmic phrasing, and estimated key ({}).",
        analysis.estimated_key.label()
    );
    let _ = writeln!(
        out,
        "3. Align phrasing and harmonic choices with the existing project context and harmony, then write the finalized melody as a MIDI clip using Klyntone's MIDI tools."
    );

    out
}

#[allow(clippy::too_many_arguments)]
fn analyze_frame_yin(
    frame: &[f32],
    sr: f64,
    integration_len: usize,
    min_tau: usize,
    max_tau: usize,
    config: &HumConfig,
    diff: &mut [f64],
    cmndf: &mut [f64],
) -> FramePitch {
    let mut sum_sq = 0.0_f64;
    for &x in frame {
        let xf = if x.is_finite() { x as f64 } else { 0.0 };
        sum_sq += xf * xf;
    }
    let rms = (sum_sq / frame.len() as f64).sqrt() as f32;
    let rms_db = if rms > 1e-12 {
        20.0 * rms.log10()
    } else {
        -120.0
    };

    if rms_db < config.rms_gate_db {
        return FramePitch {
            voiced: false,
            midi_float: 0.0,
            confidence: 0.0,
            rms,
        };
    }

    diff[0] = 0.0;
    cmndf[0] = 1.0;

    let mut running_sum = 0.0_f64;
    for tau in 1..=max_tau {
        let mut d = 0.0_f64;
        for j in 0..integration_len {
            let a = frame[j];
            let b = frame[j + tau];
            let delta = (if a.is_finite() { a as f64 } else { 0.0 })
                - (if b.is_finite() { b as f64 } else { 0.0 });
            d += delta * delta;
        }
        diff[tau] = d;
        running_sum += d;
        cmndf[tau] = if running_sum > 1e-18 {
            d * (tau as f64) / running_sum
        } else {
            1.0
        };
    }

    let threshold = config.yin_threshold as f64;
    let mut tau_best: Option<usize> = None;
    let mut global_min_tau = min_tau;
    let mut global_min_val = f64::INFINITY;
    let mut tau = min_tau;
    while tau <= max_tau {
        let val = cmndf[tau];
        if val < global_min_val {
            global_min_val = val;
            global_min_tau = tau;
        }
        if val < threshold {
            while tau < max_tau && cmndf[tau + 1] < cmndf[tau] {
                tau += 1;
            }
            tau_best = Some(tau);
            break;
        }
        tau += 1;
    }

    let fallback_ceiling = (threshold + 0.08).min(0.42);
    let best = match tau_best {
        Some(t) => t,
        None if global_min_val < fallback_ceiling => global_min_tau,
        None => {
            return FramePitch {
                voiced: false,
                midi_float: 0.0,
                confidence: 0.0,
                rms,
            };
        }
    };

    let refined_tau = if best > 1 && best < max_tau {
        let s0 = cmndf[best - 1];
        let s1 = cmndf[best];
        let s2 = cmndf[best + 1];
        let denom = 2.0 * (s0 - 2.0 * s1 + s2);
        if denom.abs() > 1e-12 {
            let delta = ((s0 - s2) / denom).clamp(-0.5, 0.5);
            best as f64 + delta
        } else {
            best as f64
        }
    } else {
        best as f64
    };

    if refined_tau <= 0.0 {
        return FramePitch {
            voiced: false,
            midi_float: 0.0,
            confidence: 0.0,
            rms,
        };
    }

    let freq_hz = sr / refined_tau;
    if freq_hz < config.min_freq_hz as f64 || freq_hz > config.max_freq_hz as f64 {
        return FramePitch {
            voiced: false,
            midi_float: 0.0,
            confidence: 0.0,
            rms,
        };
    }

    let midi_float = (69.0 + 12.0 * (freq_hz / 440.0).log2()) as f32;
    let confidence = (1.0 - cmndf[best]).clamp(0.0, 1.0) as f32;

    FramePitch {
        voiced: true,
        midi_float,
        confidence,
        rms,
    }
}

fn median_filter_voiced(frames: &[FramePitch]) -> Vec<Option<f32>> {
    let n = frames.len();
    let mut out = vec![None; n];
    let mut window = Vec::with_capacity(5);

    for i in 0..n {
        if !frames[i].voiced {
            continue;
        }
        window.clear();
        let lo = i.saturating_sub(2);
        let hi = (i + 2).min(n - 1);
        for frame in &frames[lo..=hi] {
            if frame.voiced {
                window.push(frame.midi_float);
            }
        }
        out[i] = Some(median_f32(&window));
    }

    out
}

fn estimate_global_offset_semitones(frames: &[FramePitch]) -> f32 {
    let mut cos_sum = 0.0_f64;
    let mut sin_sum = 0.0_f64;
    let mut weight_sum = 0.0_f64;

    for frame in frames {
        if !frame.voiced {
            continue;
        }
        let w = frame.confidence.max(0.01) as f64;
        let angle = std::f64::consts::TAU * (frame.midi_float as f64);
        cos_sum += w * angle.cos();
        sin_sum += w * angle.sin();
        weight_sum += w;
    }

    if weight_sum <= 0.0 || (cos_sum.hypot(sin_sum) / weight_sum) < 0.05 {
        return 0.0;
    }

    (sin_sum.atan2(cos_sum) / std::f64::consts::TAU) as f32
}

fn segment_notes(
    frames: &[FramePitch],
    hop_sec: f64,
    hop_ms: f64,
    frame_len: usize,
    sr: f64,
    total_sec: f64,
    min_note_ms: f64,
) -> Vec<NoteSegment> {
    const PITCH_JUMP_SEMITONES: f32 = 0.65;
    const MAX_GAP_MS: f64 = 45.0;

    let mut raw_segments: Vec<NoteSegment> = Vec::new();
    let mut current: Option<NoteSegment> = None;
    let mut unvoiced_gap_frames = 0_usize;

    for (idx, frame) in frames.iter().enumerate() {
        if !frame.voiced {
            if current.is_some() {
                unvoiced_gap_frames += 1;
                if (unvoiced_gap_frames as f64) * hop_ms > MAX_GAP_MS {
                    if let Some(seg) = current.take() {
                        raw_segments.push(seg);
                    }
                    unvoiced_gap_frames = 0;
                }
            }
            continue;
        }

        unvoiced_gap_frames = 0;
        match current.as_mut() {
            Some(seg) => {
                let running_median = seg.median_midi();
                if (frame.midi_float - running_median).abs() > PITCH_JUMP_SEMITONES {
                    let finished = current.take().expect("checked Some");
                    raw_segments.push(finished);
                    current = Some(NoteSegment {
                        first_frame: idx,
                        last_frame: idx,
                        midis: vec![frame.midi_float],
                        confidences: vec![frame.confidence],
                        rms_values: vec![frame.rms],
                    });
                } else {
                    seg.last_frame = idx;
                    seg.midis.push(frame.midi_float);
                    seg.confidences.push(frame.confidence);
                    seg.rms_values.push(frame.rms);
                }
            }
            None => {
                current = Some(NoteSegment {
                    first_frame: idx,
                    last_frame: idx,
                    midis: vec![frame.midi_float],
                    confidences: vec![frame.confidence],
                    rms_values: vec![frame.rms],
                });
            }
        }
    }

    if let Some(seg) = current {
        raw_segments.push(seg);
    }

    let hop_size = (hop_sec * sr).round() as usize;
    let segment_duration_ms = |seg: &NoteSegment| -> f64 {
        let (s, e) = segment_time_bounds(
            seg.first_frame,
            seg.last_frame,
            frames.len(),
            hop_size,
            frame_len,
            sr,
            total_sec,
        );
        (e - s) * 1000.0
    };

    // Merge or drop segments shorter than min_note_ms.
    let mut cleaned: Vec<NoteSegment> = Vec::with_capacity(raw_segments.len());
    let mut iter = raw_segments.into_iter().peekable();
    while let Some(seg) = iter.next() {
        if segment_duration_ms(&seg) >= min_note_ms {
            if let Some(prev) = cleaned.last_mut() {
                let gap_ms = (seg.first_frame.saturating_sub(prev.last_frame + 1)) as f64 * hop_ms;
                if gap_ms <= MAX_GAP_MS
                    && (seg.median_midi() - prev.median_midi()).abs() <= PITCH_JUMP_SEMITONES
                {
                    merge_segments(prev, seg);
                    continue;
                }
            }
            cleaned.push(seg);
            continue;
        }

        // Short segment: merge with previous if adjacent & same pitch, else discard.
        if let Some(prev) = cleaned.last_mut() {
            let gap_ms = (seg.first_frame.saturating_sub(prev.last_frame + 1)) as f64 * hop_ms;
            if gap_ms <= MAX_GAP_MS
                && (seg.median_midi() - prev.median_midi()).abs() <= PITCH_JUMP_SEMITONES
            {
                merge_segments(prev, seg);
                continue;
            }
        }
        if let Some(next) = iter.peek_mut() {
            let gap_ms = (next.first_frame.saturating_sub(seg.last_frame + 1)) as f64 * hop_ms;
            if gap_ms <= MAX_GAP_MS
                && (next.median_midi() - seg.median_midi()).abs() <= PITCH_JUMP_SEMITONES
            {
                next.first_frame = seg.first_frame;
                next.midis.extend(seg.midis);
                next.confidences.extend(seg.confidences);
                next.rms_values.extend(seg.rms_values);
            }
        }
    }

    cleaned
}

fn merge_segments(target: &mut NoteSegment, other: NoteSegment) {
    target.first_frame = target.first_frame.min(other.first_frame);
    target.last_frame = target.last_frame.max(other.last_frame);
    target.midis.extend(other.midis);
    target.confidences.extend(other.confidences);
    target.rms_values.extend(other.rms_values);
}

fn segment_time_bounds(
    first_frame: usize,
    last_frame: usize,
    num_frames: usize,
    hop_size: usize,
    frame_len: usize,
    sr: f64,
    total_sec: f64,
) -> (f64, f64) {
    let center_of =
        |idx: usize| -> f64 { (idx as f64 * hop_size as f64 + 0.5 * frame_len as f64) / sr };
    let half_hop_sec = 0.5 * (hop_size as f64 / sr);

    let start_sec = if first_frame == 0 {
        0.0
    } else {
        (center_of(first_frame) - half_hop_sec).clamp(0.0, total_sec)
    };

    let end_sec = if last_frame + 1 >= num_frames {
        total_sec
    } else {
        (center_of(last_frame) + half_hop_sec).clamp(start_sec, total_sec)
    };

    (start_sec, end_sec)
}

fn estimate_key(pc_hist: &[f64; 12]) -> KeyEstimate {
    let total: f64 = pc_hist.iter().sum();
    if total <= 0.0 {
        return KeyEstimate {
            root_pc: 0,
            mode: ScaleMode::Major,
            confidence: 0.0,
        };
    }

    let mut best_root = 0_u8;
    let mut best_mode = ScaleMode::Major;
    let mut best_corr = f64::NEG_INFINITY;

    for root in 0..12_u8 {
        for (mode, profile) in [
            (ScaleMode::Major, &MAJOR_PROFILE),
            (ScaleMode::Minor, &MINOR_PROFILE),
        ] {
            let mut rotated = [0.0_f64; 12];
            for pc in 0..12 {
                rotated[pc] = profile[(pc + 12 - root as usize) % 12];
            }
            let r = pearson_correlation(pc_hist, &rotated);
            if r > best_corr {
                best_corr = r;
                best_root = root;
                best_mode = mode;
            }
        }
    }

    KeyEstimate {
        root_pc: best_root,
        mode: best_mode,
        confidence: best_corr.clamp(0.0, 1.0) as f32,
    }
}

fn pearson_correlation(x: &[f64; 12], y: &[f64; 12]) -> f64 {
    let mean_x = x.iter().sum::<f64>() / 12.0;
    let mean_y = y.iter().sum::<f64>() / 12.0;

    let mut num = 0.0_f64;
    let mut den_x = 0.0_f64;
    let mut den_y = 0.0_f64;

    for i in 0..12 {
        let dx = x[i] - mean_x;
        let dy = y[i] - mean_y;
        num += dx * dy;
        den_x += dx * dx;
        den_y += dy * dy;
    }

    let denom = (den_x * den_y).sqrt();
    if denom <= 1e-18 { 0.0 } else { num / denom }
}

fn snap_to_key(raw_midi: u8, compensated_midi: f32, key: KeyEstimate) -> u8 {
    let (intervals, profile) = match key.mode {
        ScaleMode::Major => (&MAJOR_SCALE_INTERVALS, &MAJOR_PROFILE),
        ScaleMode::Minor => (&MINOR_SCALE_INTERVALS, &MINOR_PROFILE),
    };
    let root = (key.root_pc % 12) as i16;
    let target = raw_midi as i16;

    let mut best_midi = raw_midi;
    let mut best_semitone_dist = i16::MAX;
    let mut best_float_dist = f32::INFINITY;
    let mut best_weight = f64::NEG_INFINITY;

    let base_octave = (target / 12) - 1;
    for oct in (base_octave - 1)..=(base_octave + 2) {
        for (deg_idx, &interval) in intervals.iter().enumerate() {
            let candidate = oct * 12 + root + interval as i16;
            if !(0..=127).contains(&candidate) {
                continue;
            }
            let semitone_dist = (candidate - target).abs();
            let float_dist = (candidate as f32 - compensated_midi).abs();
            let weight = profile[intervals[deg_idx] as usize];

            let better = semitone_dist < best_semitone_dist
                || (semitone_dist == best_semitone_dist
                    && (float_dist + 1e-4 < best_float_dist
                        || ((float_dist - best_float_dist).abs() <= 1e-4 && weight > best_weight)));

            if better {
                best_midi = candidate as u8;
                best_semitone_dist = semitone_dist;
                best_float_dist = float_dist;
                best_weight = weight;
            }
        }
    }

    best_midi
}

fn median_f32(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        0.5 * (sorted[mid - 1] + sorted[mid])
    }
}

fn midi_note_name(midi: u8) -> String {
    let octave = (midi as i32 / 12) - 1;
    let pc = PC_NAMES[(midi % 12) as usize];
    format!("{pc}{octave}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn midi_to_hz(midi: f64) -> f64 {
        440.0 * 2.0_f64.powf((midi - 69.0) / 12.0)
    }

    fn synth_hum_phrase(notes: &[(f64, f64)], sample_rate: u32, amplitude: f32) -> Vec<f32> {
        let mut out = Vec::new();
        let fade_samples = ((sample_rate as f64) * 0.005).round() as usize;

        for &(midi, dur_sec) in notes {
            let count = (dur_sec * sample_rate as f64).round() as usize;
            let freq = midi_to_hz(midi);
            for i in 0..count {
                let t = i as f64 / sample_rate as f64;
                // Fundamental + gentle 2nd/3rd harmonics like a natural hum.
                let wave = (std::f64::consts::TAU * freq * t).sin()
                    + 0.25 * (std::f64::consts::TAU * 2.0 * freq * t).sin()
                    + 0.10 * (std::f64::consts::TAU * 3.0 * freq * t).sin();
                let mut env = 1.0_f64;
                if fade_samples > 0 && count > 2 * fade_samples {
                    if i < fade_samples {
                        env = i as f64 / fade_samples as f64;
                    } else if i >= count - fade_samples {
                        env = (count - 1 - i) as f64 / fade_samples as f64;
                    }
                }
                out.push((wave * 0.75 * env) as f32 * amplitude);
            }
        }
        out
    }

    #[test]
    fn recovers_in_tune_c_major_melody_timings_and_key() {
        let config = HumConfig::default();
        // C4 (60), E4 (64), G4 (67), C5 (72), 0.5s each = 1.0 beat each at 120 BPM.
        let phrase = [(60.0, 0.5), (64.0, 0.5), (67.0, 0.5), (72.0, 0.5)];
        let audio = synth_hum_phrase(&phrase, config.sample_rate, 0.4);

        let analysis = analyze_hum(&audio, &config);

        assert_eq!(analysis.notes.len(), 4, "notes: {:?}", analysis.notes);
        let raw_midis: Vec<u8> = analysis.notes.iter().map(|n| n.raw_midi).collect();
        let snapped_midis: Vec<u8> = analysis.notes.iter().map(|n| n.snapped_midi).collect();
        assert_eq!(raw_midis, vec![60, 64, 67, 72]);
        assert_eq!(snapped_midis, vec![60, 64, 67, 72]);

        assert_eq!(analysis.estimated_key.root_pc, 0);
        assert_eq!(analysis.estimated_key.mode, ScaleMode::Major);
        assert_eq!(analysis.estimated_key.label(), "C Major");
        assert!(analysis.global_pitch_offset_cents.abs() < 5.0);

        for (i, note) in analysis.notes.iter().enumerate() {
            let expected_start = i as f64;
            assert!(
                (note.start_beats - expected_start).abs() <= 0.25,
                "note {i} start_beats={} expected={expected_start}",
                note.start_beats
            );
            assert!(
                (note.duration_beats - 1.0).abs() <= 0.25,
                "note {i} duration_beats={}",
                note.duration_beats
            );
            assert!((40..=120).contains(&note.velocity));
        }
    }

    #[test]
    fn global_tuning_drift_compensates_uniform_detuning() {
        let config = HumConfig::default();
        // Whole phrase hummed +38 cents sharp.
        let phrase = [(60.38, 0.5), (64.38, 0.5), (67.38, 0.5), (72.38, 0.5)];
        let audio = synth_hum_phrase(&phrase, config.sample_rate, 0.4);

        let analysis = analyze_hum(&audio, &config);

        assert_eq!(analysis.notes.len(), 4, "notes: {:?}", analysis.notes);
        assert!(
            (analysis.global_pitch_offset_cents - 38.0).abs() < 4.0,
            "expected ~+38 cents drift, got {}",
            analysis.global_pitch_offset_cents
        );

        let raw_midis: Vec<u8> = analysis.notes.iter().map(|n| n.raw_midi).collect();
        assert_eq!(raw_midis, vec![60, 64, 67, 72]);
        assert_eq!(analysis.estimated_key.label(), "C Major");
        for note in &analysis.notes {
            assert!(
                note.cents_off.abs() < 6.0,
                "residual cents_off too high: {}",
                note.cents_off
            );
        }
    }

    #[test]
    fn snaps_out_of_tune_chromatic_slip_to_estimated_scale() {
        let config = HumConfig::default();
        // C Major phrase where note 3 is a badly sharp chromatic slip (E4 + 145 cents -> ~F#4).
        let phrase = [
            (60.0, 0.5),
            (64.0, 0.5),
            (65.45, 0.5), // +45 cents past F4 -> rounds to F#4 (66) or F4 (65)
            (67.0, 0.5),
            (72.0, 0.5),
        ];
        let audio = synth_hum_phrase(&phrase, config.sample_rate, 0.4);

        let analysis = analyze_hum(&audio, &config);

        assert_eq!(analysis.notes.len(), 5, "notes: {:?}", analysis.notes);
        assert_eq!(analysis.estimated_key.label(), "C Major");

        let c_major_pcs = [0_u8, 2, 4, 5, 7, 9, 11];
        for note in &analysis.notes {
            assert!(
                c_major_pcs.contains(&(note.snapped_midi % 12)),
                "snapped_midi {} not in C Major",
                note.snapped_midi
            );
        }
        // Check the badly out-of-tune 3rd note specifically.
        let slipped = &analysis.notes[2];
        assert!(
            slipped.cents_off.abs() > 20.0 || slipped.raw_midi == 66,
            "expected chromatic/out-of-tune marker on note 3: {:?}",
            slipped
        );
        assert!(
            slipped.snapped_midi == 65 || slipped.snapped_midi == 67,
            "expected F#4 slip to snap to F4 or G4, got {}",
            slipped.snapped_midi
        );
    }

    #[test]
    fn silence_and_low_level_noise_return_no_notes() {
        let config = HumConfig::default();

        let empty: Vec<f32> = Vec::new();
        assert!(analyze_hum(&empty, &config).notes.is_empty());

        let silence = vec![0.0_f32; 48_000 * 2];
        assert!(analyze_hum(&silence, &config).notes.is_empty());

        // Deterministic low-level noise around -60 dBFS (well below -42 dBFS gate).
        let mut state = 0x1234_5678_u32;
        let low_noise: Vec<f32> = (0..48_000 * 2)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let u = ((state >> 8) as f32 / (1_u32 << 24) as f32) * 2.0 - 1.0;
                u * 0.001
            })
            .collect();
        assert!(analyze_hum(&low_noise, &config).notes.is_empty());
    }

    #[test]
    fn recovers_quiet_breathy_real_mic_level_hum() {
        let config = HumConfig::default();
        // Simulate a quiet -36 dBFS real analog mic hum (amplitude ~0.015) with breath noise.
        let phrase = [(60.0, 0.45), (62.0, 0.45), (64.0, 0.45), (67.0, 0.55)];
        let mut audio = synth_hum_phrase(&phrase, config.sample_rate, 0.015);
        let mut state = 0x55AA_1234_u32;
        for sample in &mut audio {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let u = ((state >> 8) as f32 / (1_u32 << 24) as f32) * 2.0 - 1.0;
            *sample += u * 0.0025;
        }
        let analysis = analyze_hum(&audio, &config);
        let pitches: Vec<u8> = analysis.notes.iter().map(|n| n.raw_midi).collect();
        assert_eq!(pitches, vec![60, 62, 64, 67]);
    }

    #[test]
    fn format_hum_for_agent_prompt_includes_key_drift_and_notes() {
        let config = HumConfig::default();
        let phrase = [(60.30, 0.5), (64.30, 0.5), (67.30, 0.5), (72.30, 0.5)];
        let audio = synth_hum_phrase(&phrase, config.sample_rate, 0.4);
        let analysis = analyze_hum(&audio, &config);

        let prompt = format_hum_for_agent_prompt(&analysis, Some("Backing chords: Cmaj7 - Am7"));

        assert!(prompt.contains("C Major"));
        assert!(prompt.contains("Global Tuning Drift"));
        assert!(prompt.contains("Backing chords: Cmaj7 - Am7"));
        assert!(prompt.contains("C4"));
        assert!(prompt.contains("E4"));
        assert!(prompt.contains("G4"));
        assert!(prompt.contains("C5"));
        assert!(prompt.contains("Start (beats)"));
        assert!(prompt.contains("Cents Off"));
        assert!(prompt.contains("Confidence"));
        assert!(prompt.contains("Velocity"));
        assert!(prompt.contains("MIDI clip"));
    }
}
