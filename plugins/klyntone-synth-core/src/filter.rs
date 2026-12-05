//! Topology-preserving state-variable filter and one-pole smoothing.

use core::f32::consts::PI;

use crate::util::flush_denormal;

/// Output mode of [`TptSvf`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvfMode {
    /// 12 dB/octave low-pass.
    LowPass,
    /// 12 dB/octave high-pass.
    HighPass,
    /// 12 dB/octave band-pass.
    BandPass,
}

/// Topology-preserving state-variable filter (TPT SVF), 12 dB/octave.
///
/// The structure is unconditionally stable for any cutoff and resonance. States
/// are clamped as a final safety net, and non-finite state resets the filter.
#[derive(Clone, Copy, Debug, Default)]
pub struct TptSvf {
    ic1: f32,
    ic2: f32,
}

impl TptSvf {
    /// Clears the integrator state.
    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    /// Processes one sample.
    ///
    /// - `cutoff_hz` is clamped to `[15, 0.45 * sample_rate]`;
    /// - `q` is clamped to `[0.5, 80]` (0.5 is critically damped, high values
    ///   ring but remain bounded);
    /// - `input` and the output are flushed for denormals.
    #[inline]
    pub fn process(
        &mut self,
        input: f32,
        cutoff_hz: f32,
        q: f32,
        sample_rate: f32,
        mode: SvfMode,
    ) -> f32 {
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return 0.0;
        }

        let cutoff = if cutoff_hz.is_finite() {
            cutoff_hz.clamp(15.0, sample_rate * 0.45)
        } else {
            sample_rate * 0.225
        };
        let q = if q.is_finite() {
            q.clamp(0.5, 80.0)
        } else {
            0.707
        };

        let g = (PI * cutoff / sample_rate).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let vin = if input.is_finite() { input } else { 0.0 };
        let v3 = vin - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;

        if !self.ic1.is_finite() || !self.ic2.is_finite() {
            self.reset();
            return 0.0;
        }

        // Bounded but hot states are valid; only pathological values are
        // clipped. This keeps extreme input from turning into runaway feedback.
        self.ic1 = self.ic1.clamp(-64.0, 64.0);
        self.ic2 = self.ic2.clamp(-64.0, 64.0);

        let output = match mode {
            SvfMode::LowPass => v2,
            SvfMode::HighPass => vin - k * v1 - v2,
            SvfMode::BandPass => v1,
        };

        if output.is_finite() {
            flush_denormal(output)
        } else {
            0.0
        }
    }
}

/// One-pole smoother used for control-rate values that must not zipper.
#[derive(Clone, Copy, Debug)]
pub struct OnePole {
    value: f32,
    coeff: f32,
}

impl OnePole {
    /// Creates a smoother with an explicit coefficient in `0..1`.
    pub fn new(coeff: f32, value: f32) -> Self {
        Self {
            value: if value.is_finite() { value } else { 0.0 },
            coeff: sanitize_coeff(coeff),
        }
    }

    /// Creates a smoother whose time constant is `time_ms`.
    pub fn from_time_ms(time_ms: f32, value: f32, sample_rate: f32) -> Self {
        let mut smoother = Self::new(0.0, value);
        smoother.set_time_ms(time_ms, sample_rate);
        smoother
    }

    /// Updates the coefficient. Values are clamped to `0..1`.
    pub fn set_coeff(&mut self, coeff: f32) {
        self.coeff = sanitize_coeff(coeff);
    }

    /// Derives the coefficient from a one-pole time constant in milliseconds.
    pub fn set_time_ms(&mut self, time_ms: f32, sample_rate: f32) {
        if !time_ms.is_finite() || !sample_rate.is_finite() || sample_rate <= 0.0 {
            self.coeff = 1.0;
            return;
        }
        let seconds = (time_ms.max(0.0)) * 0.001;
        if seconds <= 0.0 {
            self.coeff = 1.0;
        } else {
            self.coeff = (1.0 - (-1.0 / (seconds * sample_rate)).exp()).clamp(0.0, 1.0);
        }
    }

    /// Clears the smoother to `value`.
    pub fn reset(&mut self, value: f32) {
        self.value = if value.is_finite() { value } else { 0.0 };
    }

    /// Current smoothed value.
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Current coefficient in `0..1`.
    pub fn coeff(&self) -> f32 {
        self.coeff
    }

    /// Moves one step toward `target` and returns the new value.
    #[inline]
    pub fn process(&mut self, target: f32) -> f32 {
        let target = if target.is_finite() { target } else { 0.0 };
        self.value += self.coeff * (target - self.value);
        if self.value.is_finite() {
            flush_denormal(self.value)
        } else {
            self.value = 0.0;
            0.0
        }
    }
}

impl Default for OnePole {
    fn default() -> Self {
        Self::new(0.1, 0.0)
    }
}

#[inline]
fn sanitize_coeff(coeff: f32) -> f32 {
    if coeff.is_finite() {
        coeff.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
