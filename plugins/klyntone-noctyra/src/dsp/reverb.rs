//! 1980s-style stereo reverb for NOCTYRA.
//!
//! The core is an eight-line feedback delay network (FDN) with a normalised
//! Hadamard mixing matrix, input diffusion, pre-delay, damping and slow delay
//! modulation. The three modes are voiced after the classic Lexicon/AMS units:
//!
//! * **Plate** — medium decay, very dense and bright, the default NOCTYRA tail.
//! * **Hall** — longer delays, a slower build-up and a darker, more diffuse tail.
//! * **Gated** — a hard hold followed by a fast release, the signature 80s
//!   gated-reverb envelope.
//!
//! All buffers are allocated in [`Reverb::prepare`]. [`Reverb::process`] is
//! allocation-free, sanitises NaN/Inf and flushes denormals.

use core::f32::consts::TAU;

pub const MAX_PREDELAY_MS: f32 = 200.0;

const NUM_LINES: usize = 8;
const NUM_DIFFUSERS: usize = 4;
/// Mutually prime delay lengths at 48 kHz (29.7 … 73.9 ms). The mode and size
/// scale them together so the network keeps its non-coincident character.
const LINE_SAMPLES_48K: [f32; NUM_LINES] = [
    1427.0, 1783.0, 1973.0, 2099.0, 2557.0, 2879.0, 3229.0, 3547.0,
];
/// Short prime diffuser delays at 48 kHz (4.4 … 12.8 ms).
const AP_SAMPLES_48K: [f32; NUM_DIFFUSERS] = [211.0, 337.0, 463.0, 613.0];
/// Decorrelated output taps. Each row is scaled to unit RMS below.
const TAP_L: [f32; NUM_LINES] = [0.62, -0.41, 0.53, -0.35, 0.28, 0.19, -0.31, 0.44];
const TAP_R: [f32; NUM_LINES] = [0.37, 0.58, -0.46, 0.31, 0.42, -0.33, 0.21, -0.55];
const INPUT_SIGNS: [f32; NUM_LINES] = [1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, -1.0];
const MOD_OFFSETS: [f32; NUM_LINES] = [0.0, 0.13, 0.27, 0.41, 0.58, 0.69, 0.82, 0.91];

/// 1 / sqrt(8), the orthonormal Hadamard normalisation.
const HADAMARD_NORM: f32 = 0.353_553_38;
const TAP_NORM_L: f32 = 0.85 / 1.166_0;
const TAP_NORM_R: f32 = 0.85 / 1.188_0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReverbMode {
    Plate,
    Hall,
    Gated,
}

impl ReverbMode {
    pub fn from_index(value: i32) -> Self {
        match value {
            1 => Self::Hall,
            2 => Self::Gated,
            _ => Self::Plate,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            Self::Plate => 0,
            Self::Hall => 1,
            Self::Gated => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Plate => "Plate",
            Self::Hall => "Hall",
            Self::Gated => "Gated",
        }
    }
}

impl Default for ReverbMode {
    fn default() -> Self {
        Self::Plate
    }
}

/// Audio-thread snapshot of the reverb parameters. Copyable and allocation
/// free, like [`crate::dsp::voice::SynthParams`].
#[derive(Clone, Copy, Debug)]
pub struct ReverbParams {
    pub on: bool,
    pub mode: ReverbMode,
    /// Dry/wet mix, 0 = dry, 1 = fully wet.
    pub mix: f32,
    /// Room/plate size, 0..1.
    pub size: f32,
    /// RT60 in seconds, 0.2..20.
    pub decay_s: f32,
    /// High-frequency damping, 0 = bright, 1 = dark.
    pub damp: f32,
    /// Pre-delay in milliseconds, 0..200.
    pub predelay_ms: f32,
    /// Stereo width, 0 = mono, 1 = full stereo.
    pub width: f32,
    /// Delay-line modulation depth, 0..1.
    pub modulation: f32,
}

impl Default for ReverbParams {
    fn default() -> Self {
        Self {
            on: true,
            mode: ReverbMode::Plate,
            mix: 0.25,
            size: 0.55,
            decay_s: 2.5,
            damp: 0.45,
            predelay_ms: 20.0,
            width: 0.9,
            modulation: 0.35,
        }
    }
}

impl ReverbParams {
    /// Clamps every field to its documented range and replaces non-finite
    /// values with the musical default.
    pub fn sanitized(mut self) -> Self {
        let default = Self::default();
        self.mix = finite_clamp(self.mix, default.mix, 0.0, 1.0);
        self.size = finite_clamp(self.size, default.size, 0.0, 1.0);
        self.decay_s = finite_clamp(self.decay_s, default.decay_s, 0.2, 20.0);
        self.damp = finite_clamp(self.damp, default.damp, 0.0, 1.0);
        self.predelay_ms =
            finite_clamp(self.predelay_ms, default.predelay_ms, 0.0, MAX_PREDELAY_MS);
        self.width = finite_clamp(self.width, default.width, 0.0, 1.0);
        self.modulation = finite_clamp(self.modulation, default.modulation, 0.0, 1.0);
        self
    }
}

fn finite_clamp(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// A fractional-delay ring buffer. Buffers are sized once in `prepare`.
#[derive(Clone, Debug, Default)]
struct DelayLine {
    buffer: Vec<f32>,
    write: usize,
}

impl DelayLine {
    fn empty() -> Self {
        Self {
            buffer: Vec::new(),
            write: 0,
        }
    }

    fn resize(&mut self, len: usize) {
        let len = len.max(8);
        self.buffer.clear();
        self.buffer.resize(len, 0.0);
        self.write = 0;
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    fn is_ready(&self) -> bool {
        self.buffer.len() >= 8
    }

    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let len = self.buffer.len();
        if len < 4 {
            return 0.0;
        }
        let delay = delay.clamp(1.0, len as f32 - 2.0);
        let mut position = self.write as f32 - delay;
        while position < 0.0 {
            position += len as f32;
        }
        while position >= len as f32 {
            position -= len as f32;
        }
        let index = position.floor() as usize;
        let next = if index + 1 >= len { 0 } else { index + 1 };
        let frac = position - index as f32;
        let a = self.buffer[index];
        let b = self.buffer[next];
        a + (b - a) * frac
    }

    #[inline]
    fn write(&mut self, value: f32) {
        if self.buffer.is_empty() {
            return;
        }
        self.buffer[self.write] = value;
        self.write += 1;
        if self.write >= self.buffer.len() {
            self.write = 0;
        }
    }
}

/// Schroeder all-pass diffuser used before the FDN.
#[derive(Clone, Debug, Default)]
struct Allpass {
    line: DelayLine,
}

impl Allpass {
    fn prepare(&mut self, len: usize) {
        self.line.resize(len);
    }

    fn reset(&mut self) {
        self.line.clear();
    }

    #[inline]
    fn process(&mut self, input: f32, delay: f32, gain: f32) -> f32 {
        if !self.line.is_ready() {
            return input;
        }
        let delayed = self.line.read(delay);
        let output = delayed - gain * input;
        let stored = input + gain * delayed;
        self.line
            .write(if stored.is_finite() { stored } else { 0.0 });
        if output.is_finite() {
            if output.abs() < 1e-20 { 0.0 } else { output }
        } else {
            0.0
        }
    }
}

/// One-pole low-pass followed by a DC-blocking high-pass in every feedback
/// path. `damp` controls the low-pass corner; the high-pass keeps the network
/// from accumulating DC and low rumble.
#[derive(Clone, Copy, Debug, Default)]
struct Damping {
    low: f32,
    high: f32,
}

impl Damping {
    fn reset(&mut self) {
        self.low = 0.0;
        self.high = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32, lp_coeff: f32, hp_coeff: f32) -> f32 {
        self.low += lp_coeff * (input - self.low);
        self.high += hp_coeff * (self.low - self.high);
        let output = self.low - self.high;
        if output.is_finite() {
            if output.abs() < 1e-20 { 0.0 } else { output }
        } else {
            self.reset();
            0.0
        }
    }
}

/// Stereo 80s reverb.
#[derive(Clone, Debug)]
pub struct Reverb {
    lines: [DelayLine; NUM_LINES],
    damping: [Damping; NUM_LINES],
    diffuser_l: [Allpass; NUM_DIFFUSERS],
    diffuser_r: [Allpass; NUM_DIFFUSERS],
    predelay_l: DelayLine,
    predelay_r: DelayLine,

    sample_rate: f32,
    params: ReverbParams,

    target_delay: [f32; NUM_LINES],
    delay: [f32; NUM_LINES],
    feedback_gain: [f32; NUM_LINES],
    target_ap_delay: [f32; NUM_DIFFUSERS],
    ap_delay: [f32; NUM_DIFFUSERS],
    predelay_target: f32,
    predelay: f32,

    lowpass_coeff: f32,
    highpass_coeff: f32,
    diffuser_gain: f32,
    input_gain: f32,
    wet_gain: f32,
    mod_depth: f32,
    mod_phase: f32,
    mod_phase_slow: f32,
    smooth_coeff: f32,

    gate_hold_samples: f32,
    gate_hold_remaining: f32,
    gate_release_coeff: f32,
    gate_attack_coeff: f32,
    gate_gain: f32,

    tail_level: f32,
    started: bool,
}

impl Default for Reverb {
    fn default() -> Self {
        Self {
            lines: std::array::from_fn(|_| DelayLine::empty()),
            damping: [Damping::default(); NUM_LINES],
            diffuser_l: std::array::from_fn(|_| Allpass::default()),
            diffuser_r: std::array::from_fn(|_| Allpass::default()),
            predelay_l: DelayLine::empty(),
            predelay_r: DelayLine::empty(),
            sample_rate: 48_000.0,
            params: ReverbParams::default(),
            target_delay: [0.0; NUM_LINES],
            delay: [0.0; NUM_LINES],
            feedback_gain: [0.0; NUM_LINES],
            target_ap_delay: [0.0; NUM_DIFFUSERS],
            ap_delay: [0.0; NUM_DIFFUSERS],
            predelay_target: 0.0,
            predelay: 0.0,
            lowpass_coeff: 0.5,
            highpass_coeff: 0.01,
            diffuser_gain: 0.62,
            input_gain: 0.30,
            wet_gain: 0.70,
            mod_depth: 0.0,
            mod_phase: 0.0,
            mod_phase_slow: 0.0,
            smooth_coeff: 0.001,
            gate_hold_samples: 0.0,
            gate_hold_remaining: 0.0,
            gate_release_coeff: 0.01,
            gate_attack_coeff: 0.02,
            gate_gain: 0.0,
            tail_level: 0.0,
            started: false,
        }
    }
}

impl Reverb {
    /// Allocates every delay line for the new sample rate. Must be called from
    /// `activate`/`prepare`, never from the audio callback.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sample_rate = if sample_rate.is_finite() {
            sample_rate.clamp(1_000.0, 384_000.0)
        } else {
            48_000.0
        };
        self.sample_rate = sample_rate;

        // The longest base delay is 73.9 ms; 20 % covers Hall at maximum size
        // plus modulation and fractional interpolation.
        let max_line = (0.20 * sample_rate) as usize + 32;
        for line in &mut self.lines {
            line.resize(max_line);
        }
        let diffuser_len = (0.035 * sample_rate) as usize + 16;
        for diffuser in &mut self.diffuser_l {
            diffuser.prepare(diffuser_len);
        }
        for diffuser in &mut self.diffuser_r {
            diffuser.prepare(diffuser_len);
        }
        let predelay_len = ((MAX_PREDELAY_MS * 0.001 + 0.005) * sample_rate) as usize + 8;
        self.predelay_l.resize(predelay_len);
        self.predelay_r.resize(predelay_len);

        // A 20 ms time constant for size and pre-delay changes; slow enough to
        // avoid zipper noise, fast enough to feel immediate.
        self.smooth_coeff = 1.0 - (-1.0 / (0.020 * sample_rate)).exp();
        self.configure();
        self.snap_runtime();
        self.reset();
        self.snap_runtime();
    }

    pub fn is_prepared(&self) -> bool {
        self.lines.iter().all(|line| line.is_ready())
            && self.predelay_l.is_ready()
            && self.predelay_r.is_ready()
    }

    pub fn set_params(&mut self, params: ReverbParams) {
        let params = params.sanitized();
        let was_on = self.params.on;
        self.params = params;
        if self.is_prepared() {
            self.configure();
            if !self.started {
                self.snap_runtime();
            }
        }
        if was_on && !params.on && self.is_prepared() {
            // All-sound-off semantics: do not leave a frozen tail that would
            // reappear when the effect is enabled again.
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        for damping in &mut self.damping {
            damping.reset();
        }
        for diffuser in &mut self.diffuser_l {
            diffuser.reset();
        }
        for diffuser in &mut self.diffuser_r {
            diffuser.reset();
        }
        self.predelay_l.clear();
        self.predelay_r.clear();
        self.gate_hold_remaining = 0.0;
        self.gate_gain = 0.0;
        self.tail_level = 0.0;
        self.mod_phase = 0.0;
        self.mod_phase_slow = 0.0;
        self.started = false;
        self.snap_runtime();
    }

    /// True while the tail is still above the audibility threshold. The plugin
    /// wrapper uses this to keep the host processing after the voices stop.
    pub fn tail_active(&self) -> bool {
        self.params.on && self.tail_level > 1e-5
    }

    fn snap_runtime(&mut self) {
        self.delay = self.target_delay;
        self.ap_delay = self.target_ap_delay;
        self.predelay = self.predelay_target;
    }

    fn configure(&mut self) {
        let params = self.params;
        let sr = self.sample_rate;
        let size = params.size;

        let (base_scale, rt_scale, damp_bias, diffuser_gain, mod_scale) = match params.mode {
            ReverbMode::Plate => (0.62 + 0.55 * size, 0.85, 0.00, 0.62, 1.00),
            ReverbMode::Hall => (0.82 + 0.70 * size, 1.25, 0.08, 0.68, 1.35),
            ReverbMode::Gated => (0.45 + 0.40 * size, 0.65, -0.12, 0.55, 0.35),
        };

        let sr_scale = sr / 48_000.0;
        for (index, target) in self.target_delay.iter_mut().enumerate() {
            *target = LINE_SAMPLES_48K[index] * base_scale * sr_scale;
        }
        let diffuser_scale = (0.75 + 0.55 * size) * sr_scale;
        for (index, target) in self.target_ap_delay.iter_mut().enumerate() {
            *target = AP_SAMPLES_48K[index] * diffuser_scale;
        }

        let rt60 = (params.decay_s * rt_scale).clamp(0.15, 30.0);
        for index in 0..NUM_LINES {
            let delay_seconds = self.target_delay[index] / sr;
            // Amplitude loses 60 dB over RT60, proportionally to the delay.
            let gain = 10.0_f32.powf(-3.0 * delay_seconds / rt60);
            self.feedback_gain[index] = gain.clamp(0.0, 0.9995);
        }

        let damp = (params.damp + damp_bias).clamp(0.0, 1.0);
        // 20 kHz fully open, ~800 Hz fully damped.
        let cutoff = (20_000.0 * 0.04_f32.powf(damp)).clamp(400.0, sr * 0.45);
        self.lowpass_coeff = 1.0 - (-TAU * cutoff / sr).exp();
        // The same control tightens the low end: at high damping the tail loses
        // both its air and its sub-bass rumble.
        let highpass_hz = (42.0 + 180.0 * damp).clamp(30.0, sr * 0.1);
        self.highpass_coeff = 1.0 - (-TAU * highpass_hz / sr).exp();

        self.diffuser_gain = diffuser_gain;
        // A touch more input drive for the shorter gated network.
        self.input_gain = match params.mode {
            ReverbMode::Plate => 0.30,
            ReverbMode::Hall => 0.27,
            ReverbMode::Gated => 0.34,
        };
        self.wet_gain = match params.mode {
            ReverbMode::Plate => 0.70,
            ReverbMode::Hall => 0.68,
            ReverbMode::Gated => 0.78,
        };
        self.mod_depth = params.modulation * mod_scale * 0.0015 * sr;
        self.predelay_target = params.predelay_ms * 0.001 * sr;

        let hold_seconds = ((0.06 + params.decay_s * 0.09) * (0.75 + 0.5 * size)).clamp(0.08, 0.75);
        self.gate_hold_samples = hold_seconds * sr;
        let release_seconds = 0.035 + 0.06 * (1.0 - size);
        self.gate_release_coeff = 1.0 - (-1.0 / (release_seconds.max(0.01) * sr)).exp();
        self.gate_attack_coeff = 1.0 - (-1.0 / (0.001 * sr)).exp();
    }

    /// Processes one stereo sample. Returns the dry/wet mix; allocation-free.
    #[inline]
    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        if !self.params.on || !self.is_prepared() {
            self.tail_level = 0.0;
            return (left, right);
        }
        let mix = self.params.mix;
        if mix <= 1e-9 {
            // Bit-exact dry path; also avoids running the network when it cannot
            // be heard.
            self.tail_level = 0.0;
            return (left, right);
        }

        if !self.started {
            self.snap_runtime();
            self.started = true;
        }

        let dry_l = sanitize_input(left);
        let dry_r = sanitize_input(right);

        // Pre-delay. Below half a sample the dry input passes through so 0 ms is
        // truly immediate.
        self.predelay += (self.predelay_target - self.predelay) * self.smooth_coeff;
        let predelay = self
            .predelay
            .clamp(0.0, self.predelay_l.buffer.len() as f32 - 4.0);
        let (pre_l, pre_r) = if predelay < 0.5 {
            (dry_l, dry_r)
        } else {
            (
                self.predelay_l.read(predelay),
                self.predelay_r.read(predelay),
            )
        };
        self.predelay_l.write(dry_l);
        self.predelay_r.write(dry_r);

        // Input diffusion: four all-passes per channel build the dense, slightly
        // smeared early field of a plate.
        let mut diffused_l = pre_l;
        let mut diffused_r = pre_r;
        for index in 0..NUM_DIFFUSERS {
            self.ap_delay[index] +=
                (self.target_ap_delay[index] - self.ap_delay[index]) * self.smooth_coeff;
            let delay = self.ap_delay[index];
            diffused_l = self.diffuser_l[index].process(diffused_l, delay, self.diffuser_gain);
            diffused_r = self.diffuser_r[index].process(diffused_r, delay, self.diffuser_gain);
        }

        // Delay-line modulation: two slow, incommensurate LFOs. The 80s units
        // used a gentle chorusing of the tank to avoid a static tail.
        self.mod_phase += 0.19 / self.sample_rate;
        if self.mod_phase >= 1.0 {
            self.mod_phase -= 1.0;
        }
        self.mod_phase_slow += 0.37 / self.sample_rate;
        if self.mod_phase_slow >= 1.0 {
            self.mod_phase_slow -= 1.0;
        }

        let mut taps = [0.0_f32; NUM_LINES];
        for index in 0..NUM_LINES {
            self.delay[index] += (self.target_delay[index] - self.delay[index]) * self.smooth_coeff;
            let phase = self.mod_phase + MOD_OFFSETS[index];
            let slow_phase = self.mod_phase_slow + MOD_OFFSETS[index] * 0.7;
            let lfo = (phase.fract() * TAU).sin() * 0.65 + (slow_phase.fract() * TAU).sin() * 0.35;
            let delay = self.delay[index] + lfo * self.mod_depth;
            taps[index] = self.lines[index].read(delay);
        }

        // Decorrelated stereo output taps. Width collapses to mono at 0.
        let mut wet_l = 0.0_f32;
        let mut wet_r = 0.0_f32;
        for index in 0..NUM_LINES {
            wet_l += taps[index] * TAP_L[index];
            wet_r += taps[index] * TAP_R[index];
        }
        wet_l *= TAP_NORM_L;
        wet_r *= TAP_NORM_R;

        let width = self.params.width;
        let mid = 0.5 * (wet_l + wet_r);
        let side = 0.5 * (wet_l - wet_r) * width;
        wet_l = mid + side;
        wet_r = mid - side;

        // Gated mode: hold the tail wide open, then truncate it with a short
        // release. The trigger follows the dry input, so the gate closes after
        // the last note has stopped feeding the tank.
        if self.params.mode == ReverbMode::Gated {
            let trigger = dry_l.abs().max(dry_r.abs()) > 4e-4;
            if trigger {
                self.gate_hold_remaining = self.gate_hold_samples;
                self.gate_gain += (1.0 - self.gate_gain) * self.gate_attack_coeff;
            } else if self.gate_hold_remaining > 0.0 {
                self.gate_hold_remaining -= 1.0;
                self.gate_gain += (1.0 - self.gate_gain) * self.gate_attack_coeff;
            } else {
                self.gate_gain += (0.0 - self.gate_gain) * self.gate_release_coeff;
                if self.gate_gain < 1e-6 {
                    self.gate_gain = 0.0;
                }
            }
            wet_l *= self.gate_gain;
            wet_r *= self.gate_gain;
        }

        // Feedback path: damping, then the orthonormal Hadamard matrix, then the
        // per-line RT60 gain.
        let mut feedback = [0.0_f32; NUM_LINES];
        for index in 0..NUM_LINES {
            feedback[index] =
                self.damping[index].process(taps[index], self.lowpass_coeff, self.highpass_coeff);
        }
        hadamard8(&mut feedback);
        for index in 0..NUM_LINES {
            feedback[index] *= HADAMARD_NORM * self.feedback_gain[index];
        }

        let inject_l = diffused_l * self.input_gain;
        let inject_r = diffused_r * self.input_gain;
        for index in 0..NUM_LINES {
            let inject = if index % 2 == 0 { inject_l } else { inject_r } * INPUT_SIGNS[index];
            let value = feedback[index] + inject;
            self.lines[index].write(if value.is_finite() {
                if value.abs() < 1e-20 { 0.0 } else { value }
            } else {
                0.0
            });
        }

        let dry_gain = 1.0 - mix;
        let wet_gain = mix * self.wet_gain;
        let output_l = dry_l * dry_gain + wet_l * wet_gain;
        let output_r = dry_r * dry_gain + wet_r * wet_gain;

        let level = wet_l.abs().max(wet_r.abs());
        self.tail_level = (self.tail_level * 0.9995).max(level);

        (sanitize_output(output_l), sanitize_output(output_r))
    }
}

#[inline]
fn sanitize_input(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-8.0, 8.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_output(value: f32) -> f32 {
    if value.is_finite() {
        let value = value.clamp(-4.0, 4.0);
        if value.abs() < 1e-20 { 0.0 } else { value }
    } else {
        0.0
    }
}

/// In-place fast Walsh-Hadamard transform (unnormalised).
#[inline]
fn hadamard8(values: &mut [f32; NUM_LINES]) {
    let mut span = 1usize;
    while span < NUM_LINES {
        let step = span * 2;
        let mut base = 0usize;
        while base < NUM_LINES {
            for offset in 0..span {
                let a = values[base + offset];
                let b = values[base + offset + span];
                values[base + offset] = a + b;
                values[base + offset + span] = a - b;
            }
            base += step;
        }
        span = step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn params(mode: ReverbMode, mix: f32) -> ReverbParams {
        ReverbParams {
            on: true,
            mode,
            mix,
            ..ReverbParams::default()
        }
    }

    fn render_ir(mode: ReverbMode, seconds: f32) -> Vec<(f32, f32)> {
        let mut reverb = Reverb::default();
        reverb.prepare(SR);
        reverb.set_params(params(mode, 1.0));
        let frames = (SR * seconds) as usize;
        let mut output = Vec::with_capacity(frames);
        for frame in 0..frames {
            let input = if frame == 0 { 1.0 } else { 0.0 };
            output.push(reverb.process(input, input));
        }
        output
    }

    fn window_energy(output: &[(f32, f32)], start_s: f32, end_s: f32) -> f64 {
        let start = (start_s * SR) as usize;
        let end = ((end_s * SR) as usize).min(output.len());
        output[start.min(output.len())..end]
            .iter()
            .map(|(l, r)| (*l as f64) * (*l as f64) + (*r as f64) * (*r as f64))
            .sum()
    }

    fn tail_length(output: &[(f32, f32)], threshold: f32) -> f32 {
        output
            .iter()
            .rposition(|(l, r)| l.abs().max(r.abs()) > threshold)
            .map(|index| index as f32 / SR)
            .unwrap_or(0.0)
    }

    #[test]
    fn impulse_response_has_predelay_and_decaying_energy() {
        let output = render_ir(ReverbMode::Plate, 6.0);
        assert!(output.iter().all(|(l, r)| l.is_finite() && r.is_finite()));

        // The 20 ms pre-delay must keep the first 15 ms silent at full wet.
        let before_predelay = window_energy(&output, 0.0, 0.015);
        assert!(
            before_predelay < 1e-12,
            "pre-delay leaked energy: {before_predelay}"
        );

        let early = window_energy(&output, 0.03, 0.30);
        let late = window_energy(&output, 2.5, 2.8);
        assert!(early > 1e-6, "impulse response is silent: {early}");
        assert!(
            early > late * 50.0,
            "plate tail does not decay: early {early}, late {late}"
        );
    }

    #[test]
    fn gated_tail_is_much_shorter_than_hall() {
        let hall = render_ir(ReverbMode::Hall, 4.0);
        let gated = render_ir(ReverbMode::Gated, 4.0);

        let hall_late = window_energy(&hall, 0.35, 0.70);
        let gated_late = window_energy(&gated, 0.35, 0.70);
        let gated_early = window_energy(&gated, 0.02, 0.25);
        assert!(gated_early > 1e-6, "gated reverb is silent: {gated_early}");
        assert!(
            gated_late < hall_late * 0.05,
            "gated tail is not truncated: gated {gated_late}, hall {hall_late}"
        );

        let hall_tail = tail_length(&hall, 1e-4);
        let gated_tail = tail_length(&gated, 1e-4);
        assert!(
            gated_tail < hall_tail * 0.5,
            "gated {gated_tail:.3}s should be below half of hall {hall_tail:.3}s"
        );
    }

    #[test]
    fn maximum_decay_is_stable_for_every_mode() {
        for mode in [ReverbMode::Plate, ReverbMode::Hall, ReverbMode::Gated] {
            let mut reverb = Reverb::default();
            reverb.prepare(SR);
            reverb.set_params(ReverbParams {
                on: true,
                mode,
                mix: 1.0,
                size: 1.0,
                decay_s: 20.0,
                damp: 0.0,
                predelay_ms: 0.0,
                width: 1.0,
                modulation: 1.0,
            });

            let mut peak = 0.0_f32;
            for frame in 0..(SR as usize * 20) {
                // A short burst followed by a long silent tail stresses the
                // feedback loop far more than a single impulse.
                let input = if frame < 4_800 {
                    (frame as f32 * 0.03).sin() * 0.8
                } else {
                    0.0
                };
                let (l, r) = reverb.process(input, -input);
                assert!(l.is_finite() && r.is_finite(), "{mode:?} produced NaN/Inf");
                peak = peak.max(l.abs()).max(r.abs());
            }
            assert!(peak < 50.0, "{mode:?} ran away, peak {peak}");
        }
    }

    #[test]
    fn zero_mix_is_bit_exact_dry() {
        let mut reverb = Reverb::default();
        reverb.prepare(SR);
        reverb.set_params(params(ReverbMode::Hall, 0.0));
        for frame in 0..10_000 {
            let left = (frame as f32 * 0.017).sin() * 0.6;
            let right = (frame as f32 * 0.013 + 0.4).cos() * 0.5;
            let (out_l, out_r) = reverb.process(left, right);
            assert_eq!(out_l.to_bits(), left.to_bits());
            assert_eq!(out_r.to_bits(), right.to_bits());
        }
    }

    #[test]
    fn width_zero_collapses_the_wet_signal_to_mono() {
        let mut reverb = Reverb::default();
        reverb.prepare(SR);
        let mut params = params(ReverbMode::Plate, 1.0);
        params.width = 0.0;
        params.predelay_ms = 0.0;
        reverb.set_params(params);
        let mut compared = 0;
        for frame in 0..(SR as usize * 2) {
            let input = if frame < 2_000 {
                (frame as f32 * 0.05).sin() * 0.5
            } else {
                0.0
            };
            let (l, r) = reverb.process(input, -input);
            if frame > 5_000 {
                assert!((l - r).abs() < 1e-5, "width 0 not mono: {l} vs {r}");
                compared += 1;
            }
        }
        assert!(compared > 0);
    }

    #[test]
    fn bypass_is_bit_exact_dry() {
        let mut reverb = Reverb::default();
        reverb.prepare(SR);
        reverb.set_params(ReverbParams {
            on: false,
            ..params(ReverbMode::Plate, 1.0)
        });
        for frame in 0..1_000 {
            let left = (frame as f32 * 0.02).sin();
            let right = (frame as f32 * 0.03).cos();
            let (out_l, out_r) = reverb.process(left, right);
            assert_eq!(out_l.to_bits(), left.to_bits());
            assert_eq!(out_r.to_bits(), right.to_bits());
        }
    }

    #[test]
    fn wet_output_has_a_musical_level() {
        let mut reverb = Reverb::default();
        reverb.prepare(SR);
        reverb.set_params(params(ReverbMode::Plate, 1.0));
        let mut sum_sq = 0.0_f64;
        let mut count = 0usize;
        for frame in 0..(SR as usize * 2) {
            let input = (frame as f32 / SR * 220.0 * TAU).sin() * 0.5;
            let (l, r) = reverb.process(input, -input);
            sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
            count += 2;
        }
        let rms = (sum_sq / count as f64).sqrt();
        println!("plate wet RMS at mix 1.0: {rms:.4}");
        assert!(
            (0.02..1.0).contains(&rms),
            "wet level outside the musical range: {rms}"
        );
    }

    #[test]
    fn regenerating_at_a_new_sample_rate_is_safe() {
        for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let mut reverb = Reverb::default();
            reverb.prepare(sample_rate);
            reverb.set_params(params(ReverbMode::Hall, 0.5));
            let mut peak = 0.0_f32;
            for frame in 0..(sample_rate as usize / 2) {
                let input = if frame % 2_000 < 40 { 0.8 } else { 0.0 };
                let (l, r) = reverb.process(input, input);
                assert!(l.is_finite() && r.is_finite());
                peak = peak.max(l.abs()).max(r.abs());
            }
            assert!(peak > 1e-4, "{sample_rate} Hz rendered silence");
            assert!(peak < 4.0, "{sample_rate} Hz peak {peak}");
        }
    }
}
