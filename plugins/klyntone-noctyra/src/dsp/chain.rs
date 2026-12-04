//! Global tone chain between the voice filters and the modulation effects:
//! soft saturation, configurable distortion, a three-band EQ and stereo width.
//!
//! Everything is fixed-state and allocation-free. Coefficients are updated at
//! block boundaries, never per sample.

const LOW_SHELF_HZ: f32 = 180.0;
const MID_PEAK_HZ: f32 = 1_200.0;
const MID_Q: f32 = 0.9;
const HIGH_SHELF_HZ: f32 = 5_500.0;

#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let out = self.b0 * input + self.z1;
        self.z1 = self.b1 * input - self.a1 * out + self.z2;
        self.z2 = self.b2 * input - self.a2 * out;
        if !self.z1.is_finite() || !self.z2.is_finite() {
            self.reset();
            return 0.0;
        }
        if out.is_finite() { out } else { 0.0 }
    }

    fn set_low_shelf(&mut self, frequency: f32, gain_db: f32, sample_rate: f32) {
        if gain_db.abs() < 1e-5 {
            self.identity();
            return;
        }
        let (b0, b1, b2, a1, a2) = low_shelf(frequency, gain_db, sample_rate);
        self.set_coeffs(b0, b1, b2, a1, a2);
    }

    fn set_high_shelf(&mut self, frequency: f32, gain_db: f32, sample_rate: f32) {
        if gain_db.abs() < 1e-5 {
            self.identity();
            return;
        }
        let (b0, b1, b2, a1, a2) = high_shelf(frequency, gain_db, sample_rate);
        self.set_coeffs(b0, b1, b2, a1, a2);
    }

    fn set_peak(&mut self, frequency: f32, gain_db: f32, q: f32, sample_rate: f32) {
        if gain_db.abs() < 1e-5 {
            self.identity();
            return;
        }
        let (b0, b1, b2, a1, a2) = peaking(frequency, gain_db, q, sample_rate);
        self.set_coeffs(b0, b1, b2, a1, a2);
    }

    fn identity(&mut self) {
        self.set_coeffs(1.0, 0.0, 0.0, 0.0, 0.0);
    }

    fn set_coeffs(&mut self, b0: f32, b1: f32, b2: f32, a1: f32, a2: f32) {
        if b0.is_finite() && b1.is_finite() && b2.is_finite() && a1.is_finite() && a2.is_finite() {
            self.b0 = b0;
            self.b1 = b1;
            self.b2 = b2;
            self.a1 = a1;
            self.a2 = a2;
        } else {
            self.identity();
        }
    }
}

fn clamp_frequency(frequency: f32, sample_rate: f32) -> f32 {
    frequency.clamp(20.0, sample_rate * 0.45)
}

fn low_shelf(frequency: f32, gain_db: f32, sample_rate: f32) -> (f32, f32, f32, f32, f32) {
    let sr = sample_rate.max(1.0);
    let f = clamp_frequency(frequency, sr);
    let a = 10.0_f32.powf(gain_db / 40.0);
    let w0 = core::f32::consts::TAU * f / sr;
    let cosw = w0.cos();
    let sinw = w0.sin();
    let alpha = sinw * 0.5 * (2.0_f32).sqrt();
    let sqrt_a = a.sqrt();
    let a0 = (a + 1.0) + (a - 1.0) * cosw + 2.0 * sqrt_a * alpha;
    let b0 = a * ((a + 1.0) - (a - 1.0) * cosw + 2.0 * sqrt_a * alpha);
    let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cosw);
    let b2 = a * ((a + 1.0) - (a - 1.0) * cosw - 2.0 * sqrt_a * alpha);
    let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cosw);
    let a2 = (a + 1.0) + (a - 1.0) * cosw - 2.0 * sqrt_a * alpha;
    (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
}

fn high_shelf(frequency: f32, gain_db: f32, sample_rate: f32) -> (f32, f32, f32, f32, f32) {
    let sr = sample_rate.max(1.0);
    let f = clamp_frequency(frequency, sr);
    let a = 10.0_f32.powf(gain_db / 40.0);
    let w0 = core::f32::consts::TAU * f / sr;
    let cosw = w0.cos();
    let sinw = w0.sin();
    let alpha = sinw * 0.5 * (2.0_f32).sqrt();
    let sqrt_a = a.sqrt();
    let a0 = (a + 1.0) - (a - 1.0) * cosw + 2.0 * sqrt_a * alpha;
    let b0 = a * ((a + 1.0) + (a - 1.0) * cosw + 2.0 * sqrt_a * alpha);
    let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cosw);
    let b2 = a * ((a + 1.0) + (a - 1.0) * cosw - 2.0 * sqrt_a * alpha);
    let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cosw);
    let a2 = (a + 1.0) - (a - 1.0) * cosw - 2.0 * sqrt_a * alpha;
    (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
}

fn peaking(frequency: f32, gain_db: f32, q: f32, sample_rate: f32) -> (f32, f32, f32, f32, f32) {
    let sr = sample_rate.max(1.0);
    let f = clamp_frequency(frequency, sr);
    let a = 10.0_f32.powf(gain_db / 40.0);
    let w0 = core::f32::consts::TAU * f / sr;
    let cosw = w0.cos();
    let alpha = w0.sin() / (2.0 * q.max(0.05));
    let a0 = 1.0 + alpha / a;
    let b0 = 1.0 + alpha * a;
    let b1 = -2.0 * cosw;
    let b2 = 1.0 - alpha * a;
    let a1 = -2.0 * cosw;
    let a2 = 1.0 - alpha / a;
    (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
}

/// Soft tanh saturation. `amount = 0` is a bit-exact bypass.
#[inline]
pub fn saturate(input: f32, amount: f32) -> f32 {
    let amount = amount.clamp(0.0, 1.0);
    if amount <= 1e-5 || !input.is_finite() {
        return if input.is_finite() { input } else { 0.0 };
    }
    let drive = 1.0 + amount * 7.0;
    let normalizer = (1.0 + amount * 1.7).max(1e-6);
    ((input * drive).tanh() / normalizer).clamp(-4.0, 4.0)
}

/// Configurable distortion. At low amounts it is a tanh stage; at high amounts
/// it blends towards a hard clipper. `amount = 0` is a bit-exact bypass.
#[inline]
pub fn distort(input: f32, amount: f32) -> f32 {
    let amount = amount.clamp(0.0, 1.0);
    if amount <= 1e-5 || !input.is_finite() {
        return if input.is_finite() { input } else { 0.0 };
    }
    let drive = 1.0 + amount * 18.0;
    let driven = input * drive;
    let soft = driven.tanh();
    let hard = driven.clamp(-1.0, 1.0);
    let shaped = soft * (1.0 - amount) + hard * amount;
    let normalizer = (1.0 + amount * 3.0).max(1e-6);
    (shaped / normalizer).clamp(-4.0, 4.0)
}

/// Stereo post-filter chain: saturation -> distortion -> 3-band EQ -> width.
#[derive(Clone, Debug)]
pub struct StereoChain {
    sample_rate: f32,
    low_l: Biquad,
    low_r: Biquad,
    mid_l: Biquad,
    mid_r: Biquad,
    high_l: Biquad,
    high_r: Biquad,
    saturation: f32,
    distortion: f32,
    width: f32,
    last_low_db: f32,
    last_mid_db: f32,
    last_high_db: f32,
    coefficients_valid: bool,
}

impl Default for StereoChain {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            low_l: Biquad::default(),
            low_r: Biquad::default(),
            mid_l: Biquad::default(),
            mid_r: Biquad::default(),
            high_l: Biquad::default(),
            high_r: Biquad::default(),
            saturation: 0.0,
            distortion: 0.0,
            width: 1.0,
            last_low_db: f32::NAN,
            last_mid_db: f32::NAN,
            last_high_db: f32::NAN,
            coefficients_valid: false,
        }
    }
}

impl StereoChain {
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.coefficients_valid = false;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.low_l.reset();
        self.low_r.reset();
        self.mid_l.reset();
        self.mid_r.reset();
        self.high_l.reset();
        self.high_r.reset();
    }

    /// Updates block-rate parameters. Called once per audio block.
    pub fn set_params(
        &mut self,
        saturation: f32,
        distortion: f32,
        low_db: f32,
        mid_db: f32,
        high_db: f32,
        width: f32,
    ) {
        self.saturation = saturation.clamp(0.0, 1.0);
        self.distortion = distortion.clamp(0.0, 1.0);
        self.width = width.clamp(0.0, 2.0);

        let low_db = low_db.clamp(-12.0, 12.0);
        let mid_db = mid_db.clamp(-12.0, 12.0);
        let high_db = high_db.clamp(-12.0, 12.0);
        let changed = !self.coefficients_valid
            || (low_db - self.last_low_db).abs() > 1e-4
            || (mid_db - self.last_mid_db).abs() > 1e-4
            || (high_db - self.last_high_db).abs() > 1e-4;
        if !changed {
            return;
        }

        let sr = self.sample_rate;
        self.low_l.set_low_shelf(LOW_SHELF_HZ, low_db, sr);
        self.low_r.set_low_shelf(LOW_SHELF_HZ, low_db, sr);
        self.mid_l.set_peak(MID_PEAK_HZ, mid_db, MID_Q, sr);
        self.mid_r.set_peak(MID_PEAK_HZ, mid_db, MID_Q, sr);
        self.high_l.set_high_shelf(HIGH_SHELF_HZ, high_db, sr);
        self.high_r.set_high_shelf(HIGH_SHELF_HZ, high_db, sr);
        self.last_low_db = low_db;
        self.last_mid_db = mid_db;
        self.last_high_db = high_db;
        self.coefficients_valid = true;
    }

    #[inline]
    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut l = saturate(left, self.saturation);
        let mut r = saturate(right, self.saturation);
        l = distort(l, self.distortion);
        r = distort(r, self.distortion);

        if self.coefficients_valid {
            l = self.low_l.process(l);
            r = self.low_r.process(r);
            l = self.mid_l.process(l);
            r = self.mid_r.process(r);
            l = self.high_l.process(l);
            r = self.high_r.process(r);
        }

        let mid = (l + r) * 0.5;
        let side = (l - r) * 0.5 * self.width;
        let mut out_l = mid + side;
        let mut out_r = mid - side;
        if !out_l.is_finite() {
            out_l = 0.0;
        }
        if !out_r.is_finite() {
            out_r = 0.0;
        }
        (out_l, out_r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_sine(frequency: f32, amplitude: f32, samples: usize) -> Vec<f32> {
        let sr = 48_000.0;
        let mut phase = 0.0_f32;
        let mut out = Vec::with_capacity(samples);
        for _ in 0..samples {
            out.push((phase * core::f32::consts::TAU).sin() * amplitude);
            phase += frequency / sr;
            if phase >= 1.0 {
                phase -= 1.0;
            }
        }
        out
    }

    fn harmonic_energy(samples: &[f32], fundamental: f32, sample_rate: f32) -> (f32, f32) {
        let n = samples.len();
        let mut total = 0.0_f64;
        let mut harmonics = 0.0_f64;
        for bin in 1..n / 2 {
            let frequency = bin as f32 * sample_rate / n as f32;
            let omega = core::f32::consts::TAU * frequency / sample_rate;
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for (index, sample) in samples.iter().enumerate() {
                let phase = omega * index as f32;
                re += *sample as f64 * phase.cos() as f64;
                im += *sample as f64 * phase.sin() as f64;
            }
            let energy = re * re + im * im;
            total += energy;
            if frequency > fundamental * 1.5
                && (2..=12).any(|k| (frequency - fundamental * k as f32).abs() < 25.0)
            {
                harmonics += energy;
            }
        }
        (total as f32, harmonics as f32)
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn saturation_adds_odd_harmonics() {
        let clean = run_sine(440.0, 0.7, 16_384);
        let saturated: Vec<f32> = clean.iter().map(|s| saturate(*s, 0.9)).collect();
        let (clean_total, clean_harmonics) = harmonic_energy(&clean, 440.0, 48_000.0);
        let (sat_total, sat_harmonics) = harmonic_energy(&saturated, 440.0, 48_000.0);
        let clean_ratio = clean_harmonics / clean_total.max(1e-9);
        let sat_ratio = sat_harmonics / sat_total.max(1e-9);
        println!("saturation harmonic ratio: {clean_ratio:.5} -> {sat_ratio:.5}");
        assert!(
            sat_ratio > clean_ratio * 10.0,
            "{clean_ratio} -> {sat_ratio}"
        );
        assert!(saturated.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn distortion_adds_more_harmonics_than_saturation() {
        let clean = run_sine(220.0, 0.6, 16_384);
        let saturated: Vec<f32> = clean.iter().map(|s| saturate(*s, 0.5)).collect();
        let distorted: Vec<f32> = clean.iter().map(|s| distort(*s, 1.0)).collect();
        let (sat_total, sat_h) = harmonic_energy(&saturated, 220.0, 48_000.0);
        let (dist_total, dist_h) = harmonic_energy(&distorted, 220.0, 48_000.0);
        let sat_ratio = sat_h / sat_total.max(1e-9);
        let dist_ratio = dist_h / dist_total.max(1e-9);
        assert!(
            dist_ratio > sat_ratio,
            "dist ratio {dist_ratio} <= sat ratio {sat_ratio}"
        );
    }

    #[test]
    fn eq_bands_boost_their_own_range() {
        let sr = 48_000.0;
        let mut flat = StereoChain::default();
        flat.prepare(sr);
        flat.set_params(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
        let mut low_boost = StereoChain::default();
        low_boost.prepare(sr);
        low_boost.set_params(0.0, 0.0, 12.0, 0.0, 0.0, 1.0);
        let mut high_boost = StereoChain::default();
        high_boost.prepare(sr);
        high_boost.set_params(0.0, 0.0, 0.0, 0.0, 12.0, 1.0);

        let low = run_sine(100.0, 0.5, 16_384);
        let high = run_sine(10_000.0, 0.5, 16_384);
        let mut flat_low = Vec::new();
        let mut boosted_low = Vec::new();
        let mut flat_high = Vec::new();
        let mut boosted_high = Vec::new();
        for (index, sample) in low.iter().enumerate() {
            let (a, _) = flat.process(*sample, *sample);
            let (b, _) = low_boost.process(*sample, *sample);
            if index > 1_000 {
                flat_low.push(a);
                boosted_low.push(b);
            }
        }
        for (index, sample) in high.iter().enumerate() {
            let (a, _) = flat.process(*sample, *sample);
            let (b, _) = high_boost.process(*sample, *sample);
            if index > 1_000 {
                flat_high.push(a);
                boosted_high.push(b);
            }
        }
        assert!(
            rms(&boosted_low) > rms(&flat_low) * 2.0,
            "low boost {} vs {}",
            rms(&boosted_low),
            rms(&flat_low)
        );
        assert!(
            rms(&boosted_high) > rms(&flat_high) * 2.0,
            "high boost {} vs {}",
            rms(&boosted_high),
            rms(&flat_high)
        );
    }

    #[test]
    fn stereo_width_blends_mid_and_side() {
        let mut chain = StereoChain::default();
        chain.prepare(48_000.0);
        chain.set_params(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
        let (l0, r0) = chain.process(1.0, -1.0);
        assert!((l0 - 1.0).abs() < 1e-6 && (r0 + 1.0).abs() < 1e-6);

        chain.set_params(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let (l1, r1) = chain.process(1.0, -1.0);
        assert!(l1.abs() < 1e-6 && r1.abs() < 1e-6, "mono {l1} {r1}");

        chain.set_params(0.0, 0.0, 0.0, 0.0, 0.0, 2.0);
        let (l2, r2) = chain.process(1.0, -1.0);
        assert!((l2 - 2.0).abs() < 1e-6 && (r2 + 2.0).abs() < 1e-6);
    }

    #[test]
    fn bypass_is_exact_when_everything_is_neutral() {
        let mut chain = StereoChain::default();
        chain.prepare(48_000.0);
        chain.set_params(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
        for sample in [-1.0_f32, -0.25, 0.0, 0.3, 1.0] {
            let (l, r) = chain.process(sample, -sample);
            assert!((l - sample).abs() < 1e-6);
            assert!((r + sample).abs() < 1e-6);
        }
    }
}
