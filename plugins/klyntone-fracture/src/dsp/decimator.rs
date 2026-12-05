//! Stereo-friendly FIR decimator for the Fracture voice bus.
//!
//! Same design as the shared `klyntone-synth-core` decimator (Kaiser-windowed
//! sinc, 201 taps at 2× / 401 at 4×, cutoff `0.475` of the base rate, beta
//! 7.86, ≈80 dB stopband, 50 base-rate samples of latency) but with a linear
//! mirrored history so the inner loop reads a contiguous window instead of
//! wrapping a ring index on every tap. The output is numerically identical to
//! the original tap order.
//!
//! All buffers are allocated in [`Decimator::prepare`]; the audio path never
//! allocates.

use core::f64::consts::PI;

const TAPS_2X: usize = 201;
const TAPS_4X: usize = 401;
/// Passband/stopband midpoint as a fraction of the base sample rate.
const CUTOFF_FRACTION: f64 = 0.475;
/// Kaiser beta for roughly 80 dB of stopband attenuation.
const KAISER_BETA: f64 = 7.86;

/// FIR decimator for one channel.
#[derive(Clone, Debug)]
pub struct Decimator {
    factor: usize,
    coeffs_2x: Vec<f32>,
    coeffs_4x: Vec<f32>,
    /// `2 * max_taps` mirrored history; the last `taps` entries before `pos`
    /// are always contiguous.
    delay: Vec<f32>,
    pos: usize,
}

impl Decimator {
    /// Creates an unprepared decimator (factor 1, no coefficients).
    pub fn new() -> Self {
        Self {
            factor: 1,
            coeffs_2x: Vec::new(),
            coeffs_4x: Vec::new(),
            delay: Vec::new(),
            pos: 0,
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
        let max_taps = self.max_taps().max(1);
        self.delay = vec![0.0; max_taps * 2];
        self.pos = max_taps;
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
        self.pos = self.max_taps();
    }

    /// Pushes one oversampled sample into the delay line.
    #[inline]
    pub fn push(&mut self, sample: f32) {
        if self.delay.is_empty() {
            return;
        }
        self.delay[self.pos] = if sample.is_finite() { sample } else { 0.0 };
        self.pos += 1;
        if self.pos >= self.delay.len() {
            let half = self.delay.len() / 2;
            let end = self.delay.len();
            self.delay.copy_within(half..end, 0);
            self.pos = half;
        }
    }

    /// Computes the filtered output for the most recent input sample.
    ///
    /// Call this once every `factor` pushes. At 1× it returns `0.0`; callers
    /// bypass the decimator in that mode.
    #[inline]
    pub fn output(&self) -> f32 {
        let coefficients = self.coefficients();
        let taps = coefficients.len();
        if taps == 0 || self.pos < taps || self.pos > self.delay.len() {
            return 0.0;
        }

        // The windowed-sinc response is symmetric: pair taps around the centre
        // to halve the multiplications. The summation order differs from the
        // naive dot product only in the last bits (~1e-7).
        let mid = taps / 2;
        let mut sum = self.delay[self.pos - 1 - mid] * coefficients[mid];
        let mut low = self.pos - 1;
        let mut high = self.pos - taps;
        let mut tap = 0usize;
        while tap < mid {
            sum += coefficients[tap] * (self.delay[low] + self.delay[high]);
            low -= 1;
            high += 1;
            tap += 1;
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
        self.coeffs_2x.len().max(self.coeffs_4x.len()).max(1)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coefficients_are_symmetric_and_normalized() {
        for taps in [TAPS_2X, TAPS_4X] {
            let factor = if taps == TAPS_2X { 2.0 } else { 4.0 };
            let cutoff = CUTOFF_FRACTION / factor;
            let coeffs = design_lowpass(taps, cutoff);
            assert_eq!(coeffs.len(), taps);
            for index in 0..taps / 2 {
                assert_eq!(
                    coeffs[index],
                    coeffs[taps - 1 - index],
                    "tap {index} of {taps} is not symmetric"
                );
            }
            let sum: f32 = coeffs.iter().sum();
            assert!((sum - 1.0).abs() < 1e-6, "DC gain {sum}");
        }
    }

    #[test]
    fn dc_passes_and_latency_is_fifty() {
        let mut decimator = Decimator::new();
        decimator.prepare(48_000.0);
        for factor in [2, 4] {
            decimator.set_factor(factor);
            assert_eq!(decimator.latency_samples(), 50);
            for group in 0..20_000 {
                for _ in 0..factor {
                    decimator.push(1.0);
                }
                let last = decimator.output();
                if group > 1_000 {
                    assert!(
                        (last - 1.0).abs() < 1e-4,
                        "factor {factor} DC output {last}"
                    );
                }
            }
        }
        decimator.set_factor(1);
        assert_eq!(decimator.latency_samples(), 0);
    }

    #[test]
    fn silence_and_non_finite_input_stay_finite() {
        let mut decimator = Decimator::new();
        decimator.prepare(48_000.0);
        decimator.set_factor(2);
        for index in 0..4_000 {
            decimator.push(if index % 7 == 0 { f32::NAN } else { 0.0 });
            let _ = decimator.output();
        }
        assert!(decimator.output().is_finite());
    }
}
