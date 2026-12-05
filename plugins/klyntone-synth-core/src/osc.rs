//! Band-limited oscillators and deterministic analog drift.
//!
//! Saw, square and pulse waves use PolyBLEP correction around their
//! discontinuities. Triangle and sine are generated from the naive shape; the
//! triangle harmonic series rolls off at 1/n² so it is already cheap and clean
//! at musical pitches.

use core::f32::consts::{PI, TAU};

use crate::rng::XorShift32;
use crate::util::flush_denormal;

/// Waveforms supported by [`PolyBlepOsc`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waveform {
    /// Falling saw with a band-limited edge.
    Saw,
    /// 50 % duty square with both edges corrected.
    Square,
    /// Variable-width pulse with both edges corrected.
    Pulse,
    /// Naive triangle (1/n² harmonics).
    Triangle,
    /// Pure sine.
    Sine,
}

impl Waveform {
    /// Every waveform in index order, matching the plugin parameter encoding.
    pub const ALL: [Waveform; 5] = [
        Waveform::Saw,
        Waveform::Square,
        Waveform::Pulse,
        Waveform::Triangle,
        Waveform::Sine,
    ];

    /// Maps a stable integer index to a waveform. Unknown values fall back to
    /// [`Waveform::Saw`].
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Waveform::Square,
            2 => Waveform::Pulse,
            3 => Waveform::Triangle,
            4 => Waveform::Sine,
            _ => Waveform::Saw,
        }
    }

    /// Short ASCII label suitable for a plugin UI.
    pub fn label(self) -> &'static str {
        match self {
            Waveform::Saw => "SAW",
            Waveform::Square => "SQR",
            Waveform::Pulse => "PULSE",
            Waveform::Triangle => "TRI",
            Waveform::Sine => "SINE",
        }
    }
}

/// PolyBLEP residual for a discontinuity at phase 0.
#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

/// A single free-running band-limited oscillator.
///
/// The oscillator owns its sample rate so the audio path does not need to pass
/// it on every sample. Frequencies are clamped below Nyquist, and invalid
/// values produce silence instead of poisoning the phase accumulator.
#[derive(Clone, Copy, Debug)]
pub struct PolyBlepOsc {
    phase: f32,
    sample_rate: f32,
}

impl PolyBlepOsc {
    /// Creates an oscillator at `phase = 0`.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            phase: 0.0,
            sample_rate: sanitize_sample_rate(sample_rate),
        }
    }

    /// Creates an oscillator at an explicit initial phase (wrapped to 0..1).
    pub fn with_phase(sample_rate: f32, phase: f32) -> Self {
        let mut osc = Self::new(sample_rate);
        osc.reset(phase);
        osc
    }

    /// Updates the sample rate. Called from `prepare`, never per sample.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
        self.phase = self.phase.rem_euclid(1.0);
    }

    /// Restarts the phase accumulator at `phase` (wrapped to 0..1).
    pub fn reset(&mut self, phase: f32) {
        self.phase = if phase.is_finite() {
            phase.rem_euclid(1.0)
        } else {
            0.0
        };
    }

    /// Current normalized phase in `0..1`.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Current sample rate in Hz.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Produces one sample and advances the phase.
    ///
    /// `frequency_hz` is clamped to `[0.01, 0.98 * Nyquist]`. `pulse_width` is
    /// only used by [`Waveform::Pulse`] and is clamped to `0.03..0.97`.
    #[inline]
    pub fn next(&mut self, frequency_hz: f32, waveform: Waveform, pulse_width: f32) -> f32 {
        if !frequency_hz.is_finite() || self.sample_rate <= 0.0 {
            return 0.0;
        }

        let nyquist = self.sample_rate * 0.5;
        let freq = frequency_hz.clamp(0.01, nyquist * 0.98);
        let dt = (freq / self.sample_rate).clamp(0.0, 0.49);
        let phase = self.phase;

        let output = match waveform {
            Waveform::Saw => {
                let naive = 2.0 * phase - 1.0;
                naive - poly_blep(phase, dt)
            }
            Waveform::Square => {
                let naive = if phase < 0.5 { 1.0 } else { -1.0 };
                naive + poly_blep(phase, dt) - poly_blep((phase + 0.5).rem_euclid(1.0), dt)
            }
            Waveform::Pulse => {
                let width = pulse_width.clamp(0.03, 0.97);
                let naive = if phase < width { 1.0 } else { -1.0 };
                naive + poly_blep(phase, dt) - poly_blep((phase + 1.0 - width).rem_euclid(1.0), dt)
            }
            Waveform::Triangle => 2.0 * (2.0 * phase - 1.0).abs() - 1.0,
            Waveform::Sine => sine(phase),
        };

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }

        if output.is_finite() {
            flush_denormal(output)
        } else {
            0.0
        }
    }
}

impl Default for PolyBlepOsc {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

/// Normalized-phase sine helper. `phase` is wrapped with `rem_euclid`.
#[inline]
pub fn sine(phase: f32) -> f32 {
    if phase.is_finite() {
        (phase.rem_euclid(1.0) * TAU).sin()
    } else {
        0.0
    }
}

/// Deterministic slow random walk used for analog pitch drift.
///
/// Call [`Drift::next`] once per control block, not per sample. The returned
/// value is already smoothed and bounded.
#[derive(Clone, Copy, Debug)]
pub struct Drift {
    rng: XorShift32,
    value: f32,
}

impl Drift {
    /// Creates a drift walk with a deterministic seed.
    pub fn new(seed: u32) -> Self {
        Self {
            rng: XorShift32::new(seed),
            value: 0.0,
        }
    }

    /// Resets phase and RNG state.
    pub fn reset(&mut self, seed: u32) {
        self.rng.reset(seed);
        self.value = 0.0;
    }

    /// Current normalized walk value in `-1..1`.
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Advances the walk and returns the current drift in cents.
    ///
    /// `amount_cents` is treated as a non-negative depth.
    pub fn next(&mut self, amount_cents: f32) -> f32 {
        let random = self.rng.next_bipolar();
        self.value += 0.035 * (random - self.value);
        self.value = self.value.clamp(-1.0, 1.0);
        let amount = if amount_cents.is_finite() {
            amount_cents.abs()
        } else {
            0.0
        };
        flush_denormal(self.value * amount)
    }
}

impl Default for Drift {
    fn default() -> Self {
        Self::new(1)
    }
}

#[inline]
fn sanitize_sample_rate(sample_rate: f32) -> f32 {
    if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate
    } else {
        48_000.0
    }
}

/// Converts a frequency ratio to cents (helper for tests and tuning UI).
pub fn ratio_to_cents(ratio: f32) -> f32 {
    if ratio.is_finite() && ratio > 0.0 {
        1200.0 * ratio.log2()
    } else {
        0.0
    }
}

/// Converts cents to a frequency ratio.
pub fn cents_to_ratio(cents: f32) -> f32 {
    if cents.is_finite() {
        2.0_f32.powf(cents / 1200.0)
    } else {
        1.0
    }
}

/// `2 * PI`, exported for callers that build their own phase helpers.
pub const TWO_PI: f32 = PI * 2.0;
