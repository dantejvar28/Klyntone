//! Real oversampling support for the non-linear part of the voice chain.
//!
//! The oscillators, mixer, ring modulator and filters are rendered at
//! `base_rate * factor`, and a single high-quality decimation FIR brings the
//! summed voice bus back to the host sample rate. Nothing is upsampled because
//! the voice chain has no audio input: the band-limited oscillators are simply
//! generated natively at the oversampled rate.
//!
//! The decimator is a windowed-sinc low-pass (Kaiser window, ~80 dB stopband).
//! All buffers and coefficients are allocated in [`Decimator::prepare`]; the
//! audio path only writes into the preallocated delay line. The filter runs at
//! one output per `factor` inputs, so its group delay is the same in base-rate
//! samples for 2x and 4x (50 samples at the current design).

use core::f64::consts::PI;

const TAPS_2X: usize = 201;
const TAPS_4X: usize = 401;
/// Passband/stopband midpoint as a fraction of the base sample rate. The
/// passband extends to 0.45 * base_rate (21.6 kHz at 48 kHz) and the stopband
/// starts at the base Nyquist frequency.
const CUTOFF_FRACTION: f64 = 0.475;
/// Kaiser beta for roughly 80 dB of stopband attenuation.
const KAISER_BETA: f64 = 7.86;

/// Polyphase-free FIR decimator. One instance handles the mono voice sum.
#[derive(Clone, Debug)]
pub struct Decimator {
    factor: usize,
    coeffs_2x: Vec<f32>,
    coeffs_4x: Vec<f32>,
    delay: Vec<f32>,
    write: usize,
}

impl Default for Decimator {
    fn default() -> Self {
        Self::new()
    }
}

impl Decimator {
    pub fn new() -> Self {
        Self {
            factor: 1,
            coeffs_2x: Vec::new(),
            coeffs_4x: Vec::new(),
            delay: Vec::new(),
            write: 0,
        }
    }

    /// Designs the coefficients and allocates the delay line. Called from
    /// `Engine::prepare`, never from the audio thread.
    pub fn prepare(&mut self, base_sample_rate: f32) {
        let _ = base_sample_rate.max(1.0);
        // The normalized cutoff only depends on the oversampling factor
        // because both the cutoff and the oversampled rate scale with the host
        // sample rate.
        self.coeffs_2x = design_lowpass(TAPS_2X, CUTOFF_FRACTION / 2.0);
        self.coeffs_4x = design_lowpass(TAPS_4X, CUTOFF_FRACTION / 4.0);
        self.delay = vec![0.0; self.max_taps().max(1)];
        self.write = 0;
    }

    pub fn is_ready(&self) -> bool {
        !self.delay.is_empty()
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    /// Selects 1x/2x/4x. This only swaps slices and clears state, so it is safe
    /// on the audio thread. A factor of 3 or more than 4 is treated as 4x.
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

    pub fn reset(&mut self) {
        self.delay.fill(0.0);
        self.write = 0;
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

    fn coeffs(&self) -> &[f32] {
        match self.factor {
            2 => &self.coeffs_2x,
            4 => &self.coeffs_4x,
            _ => &[],
        }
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

    /// Computes the filtered output for the most recent input sample. Call this
    /// once every `factor` pushes.
    #[inline]
    pub fn output(&self) -> f32 {
        let coeffs = self.coeffs();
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
        for &coefficient in &coeffs[..taps] {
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

    /// Group delay in base-rate samples. 1x has no latency.
    pub fn latency_samples(&self) -> u32 {
        match self.factor {
            2 => (self.coeffs_2x.len().saturating_sub(1) / 2) as u32 / 2,
            4 => (self.coeffs_4x.len().saturating_sub(1) / 2) as u32 / 4,
            _ => 0,
        }
    }

    #[cfg(test)]
    pub fn amount_of_taps(&self) -> usize {
        self.active_taps()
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

    fn run_tone(decimator: &mut Decimator, frequency: f32, os_rate: f32, samples: usize) -> f32 {
        let factor = decimator.factor();
        let mut phase = 0.0_f32;
        let mut peak = 0.0_f32;
        let skip = 2_000usize;
        for index in 0..samples {
            for _ in 0..factor {
                let input = (phase * core::f32::consts::TAU).sin();
                decimator.push(input);
                phase += frequency / os_rate;
                if phase >= 1.0 {
                    phase -= 1.0;
                }
            }
            let output = decimator.output();
            assert!(output.is_finite());
            if index >= skip {
                peak = peak.max(output.abs());
            }
        }
        peak
    }

    #[test]
    fn dc_gain_is_unity() {
        let mut decimator = Decimator::new();
        decimator.prepare(48_000.0);
        for factor in [2, 4] {
            decimator.set_factor(factor);
            let os_rate = 48_000.0 * factor as f32;
            let peak = run_tone(&mut decimator, 10.0, os_rate, 4_000);
            assert!((peak - 1.0).abs() < 0.02, "{factor}x DC gain {peak}");
        }
    }

    #[test]
    fn stopband_is_attenuated() {
        let mut decimator = Decimator::new();
        decimator.prepare(48_000.0);
        for factor in [2, 4] {
            decimator.set_factor(factor);
            let os_rate = 48_000.0 * factor as f32;
            // 30 kHz is above the 24 kHz base Nyquist frequency and must not
            // alias back into the audible band.
            let alias = run_tone(&mut decimator, 30_000.0, os_rate, 8_000);
            assert!(alias < 0.002, "{factor}x 30 kHz alias {alias}");
        }
    }

    #[test]
    fn passband_stays_flat() {
        let mut decimator = Decimator::new();
        decimator.prepare(48_000.0);
        for factor in [2, 4] {
            decimator.set_factor(factor);
            let os_rate = 48_000.0 * factor as f32;
            let peak = run_tone(&mut decimator, 1_000.0, os_rate, 8_000);
            assert!((peak - 1.0).abs() < 0.02, "{factor}x passband {peak}");
        }
    }

    #[test]
    fn latency_is_reported_in_base_samples() {
        let mut decimator = Decimator::new();
        decimator.prepare(48_000.0);
        decimator.set_factor(1);
        assert_eq!(decimator.latency_samples(), 0);
        decimator.set_factor(2);
        assert_eq!(decimator.latency_samples(), 50);
        decimator.set_factor(4);
        assert_eq!(decimator.latency_samples(), 50);
    }
}
