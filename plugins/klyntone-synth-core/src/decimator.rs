//! FIR decimator for 2×/4× oversampled synth buses.
//!
//! The voice chain is generated natively at `base_rate * factor`; a single
//! windowed-sinc low-pass (Kaiser window, ~80 dB stopband) brings it back to the
//! host rate. Coefficients and the delay line are allocated in
//! [`Decimator::prepare`], never in the audio path.

use core::f64::consts::PI;

const TAPS_2X: usize = 201;
const TAPS_4X: usize = 401;
/// Passband/stopband midpoint as a fraction of the base sample rate.
const CUTOFF_FRACTION: f64 = 0.475;
/// Kaiser beta for roughly 80 dB of stopband attenuation.
const KAISER_BETA: f64 = 7.86;

/// Polyphase-free FIR decimator. One instance handles one channel.
#[derive(Clone, Debug)]
pub struct Decimator {
    factor: usize,
    coeffs_2x: Vec<f32>,
    coeffs_4x: Vec<f32>,
    delay: Vec<f32>,
    write: usize,
}

impl Decimator {
    /// Creates an unprepared decimator (factor 1, no coefficients).
    pub fn new() -> Self {
        Self {
            factor: 1,
            coeffs_2x: Vec::new(),
            coeffs_4x: Vec::new(),
            delay: Vec::new(),
            write: 0,
        }
    }

    /// Designs the coefficients and allocates the delay line.
    ///
    /// Called from `prepare`, never from the audio thread. The base sample rate
    /// is accepted for API symmetry; the normalized cutoff only depends on the
    /// oversampling factor.
    pub fn prepare(&mut self, base_sample_rate: f32) {
        let _ = base_sample_rate.max(1.0);
        self.coeffs_2x = design_lowpass(TAPS_2X, CUTOFF_FRACTION / 2.0);
        self.coeffs_4x = design_lowpass(TAPS_4X, CUTOFF_FRACTION / 4.0);
        self.delay = vec![0.0; self.max_taps().max(1)];
        self.write = 0;
        self.factor = 1;
    }

    /// True when [`Decimator::prepare`] has run.
    pub fn is_ready(&self) -> bool {
        !self.delay.is_empty()
    }

    /// Current oversampling factor (1, 2 or 4).
    pub fn factor(&self) -> usize {
        self.factor
    }

    /// Selects 1×, 2× or 4×. Values above 2 are treated as 4×; 0 and 1 mean
    /// 1×. This only swaps slices and clears state, so it is safe on the audio
    /// thread.
    pub fn set_factor(&mut self, factor: usize) {
        self.factor = if factor <= 1 {
            1
        } else if factor == 2 {
            2
        } else {
            4
        };
        self.reset();
    }

    /// Clears the delay line.
    pub fn reset(&mut self) {
        self.delay.fill(0.0);
        self.write = 0;
    }

    /// Pushes one oversampled sample into the delay line.
    #[inline]
    pub fn push(&mut self, sample: f32) {
        if self.delay.is_empty() {
            return;
        }
        self.delay[self.write] = if sample.is_finite() { sample } else { 0.0 };
        self.write += 1;
        if self.write >= self.delay.len() {
            self.write = 0;
        }
    }

    /// Computes the filtered output for the most recent input sample.
    ///
    /// Call this once every `factor` pushes. At 1× it returns `0.0`; callers
    /// bypass the decimator in that mode.
    #[inline]
    pub fn output(&self) -> f32 {
        let coefficients = self.coefficients();
        let taps = self.active_taps();
        if taps == 0 || self.delay.len() < taps {
            return 0.0;
        }

        let mut sum = 0.0_f32;
        let mut index = if self.write == 0 {
            self.delay.len() - 1
        } else {
            self.write - 1
        };
        for &coefficient in &coefficients[..taps] {
            sum += self.delay[index] * coefficient;
            index = if index == 0 {
                self.delay.len() - 1
            } else {
                index - 1
            };
        }

        if sum.is_finite() {
            if sum.abs() < 1e-20 { 0.0 } else { sum }
        } else {
            0.0
        }
    }

    /// Group delay in base-rate samples: 0 at 1×, 50 at 2× and 4×.
    pub fn latency_samples(&self) -> u32 {
        match self.factor {
            2 => (self.coeffs_2x.len().saturating_sub(1) / 2) as u32 / 2,
            4 => (self.coeffs_4x.len().saturating_sub(1) / 2) as u32 / 4,
            _ => 0,
        }
    }

    fn max_taps(&self) -> usize {
        self.coeffs_2x.len().max(self.coeffs_4x.len())
    }

    fn active_taps(&self) -> usize {
        match self.factor {
            2 => self.coeffs_2x.len(),
            4 => self.coeffs_4x.len(),
            _ => 0,
        }
    }

    fn coefficients(&self) -> &[f32] {
        match self.factor {
            2 => &self.coeffs_2x,
            4 => &self.coeffs_4x,
            _ => &[],
        }
    }
}

impl Default for Decimator {
    fn default() -> Self {
        Self::new()
    }
}

/// Kaiser-windowed sinc low-pass. `cutoff` is in cycles per sample.
fn design_lowpass(taps: usize, cutoff: f64) -> Vec<f32> {
    assert!(taps % 2 == 1, "the FIR length must be odd");
    let mut coefficients = Vec::with_capacity(taps);
    let center = (taps - 1) as f64 / 2.0;
    let beta_i0 = bessel_i0(KAISER_BETA);

    for n in 0..taps {
        let x = n as f64 - center;
        let sinc = if x.abs() < 1e-12 {
            2.0 * cutoff
        } else {
            (2.0 * PI * cutoff * x).sin() / (PI * x)
        };
        let ratio = (x / center).clamp(-1.0, 1.0);
        let window = bessel_i0(KAISER_BETA * (1.0 - ratio * ratio).max(0.0).sqrt()) / beta_i0;
        coefficients.push((sinc * window) as f32);
    }

    let sum: f32 = coefficients.iter().sum();
    if sum.is_finite() && sum.abs() > 1e-12 {
        for coefficient in &mut coefficients {
            *coefficient /= sum;
        }
    }
    coefficients
}

/// Zeroth-order modified Bessel function of the first kind, series expansion.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x * 0.5;
    for k in 1..32 {
        term *= (half / k as f64) * (half / k as f64);
        sum += term;
        if term < 1e-18 {
            break;
        }
    }
    sum
}
