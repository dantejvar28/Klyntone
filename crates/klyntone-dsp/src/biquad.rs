use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    Peak,
    LowShelf,
    HighShelf,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiquadCoefficients {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Default for BiquadCoefficients {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }
}

impl BiquadCoefficients {
    /// Magnitude response of the filter at `frequency`, as a linear gain.
    ///
    /// Evaluates `|H(e^{jw})|` directly from the coefficients, so it can be
    /// used by editors to draw response curves without running the filter.
    pub fn magnitude(&self, frequency: f32, sample_rate: f32) -> f32 {
        let sample_rate = sample_rate.max(1.0);
        let frequency = frequency.clamp(0.0, sample_rate * 0.5);
        let w = 2.0 * PI * frequency / sample_rate;
        let (sin_w, cos_w) = w.sin_cos();
        let (sin_2w, cos_2w) = (2.0 * w).sin_cos();

        let numerator_re = self.b0 + self.b1 * cos_w + self.b2 * cos_2w;
        let numerator_im = -(self.b1 * sin_w + self.b2 * sin_2w);
        let denominator_re = 1.0 + self.a1 * cos_w + self.a2 * cos_2w;
        let denominator_im = -(self.a1 * sin_w + self.a2 * sin_2w);

        let numerator = (numerator_re * numerator_re + numerator_im * numerator_im).sqrt();
        let denominator =
            (denominator_re * denominator_re + denominator_im * denominator_im).sqrt();
        numerator / denominator.max(1e-12)
    }

    /// Magnitude response of the filter at `frequency`, in decibels.
    pub fn magnitude_db(&self, frequency: f32, sample_rate: f32) -> f32 {
        20.0 * self.magnitude(frequency, sample_rate).max(1e-12).log10()
    }

    /// RBJ audio EQ cookbook coefficients.
    pub fn new(kind: FilterKind, sample_rate: f32, frequency: f32, q: f32, gain_db: f32) -> Self {
        let sample_rate = sample_rate.max(1.0);
        let freq = frequency.clamp(10.0, sample_rate * 0.49);
        let q = q.max(0.0001);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a = 10f32.powf(gain_db / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterKind::LowPass => (
                (1.0 - cos_w0) / 2.0,
                1.0 - cos_w0,
                (1.0 - cos_w0) / 2.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterKind::HighPass => (
                (1.0 + cos_w0) / 2.0,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) / 2.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterKind::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha),
            FilterKind::Notch => (
                1.0,
                -2.0 * cos_w0,
                1.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterKind::Peak => (
                1.0 + alpha * a,
                -2.0 * cos_w0,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos_w0,
                1.0 - alpha / a,
            ),
            FilterKind::LowShelf => {
                let beta = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 + beta),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 - beta),
                    (a + 1.0) + (a - 1.0) * cos_w0 + beta,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                    (a + 1.0) + (a - 1.0) * cos_w0 - beta,
                )
            }
            FilterKind::HighShelf => {
                let beta = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 + beta),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 - beta),
                    (a + 1.0) - (a - 1.0) * cos_w0 + beta,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                    (a + 1.0) - (a - 1.0) * cos_w0 - beta,
                )
            }
        };

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

/// Combined magnitude response (in dB) of a serial chain of filters.
///
/// Because the filters are cascaded their gains multiply, which in decibels is
/// a simple sum.  This is the helper editors use to draw an EQ curve.
pub fn combined_magnitude_db(
    coefficients: &[BiquadCoefficients],
    frequency: f32,
    sample_rate: f32,
) -> f32 {
    coefficients
        .iter()
        .map(|coeffs| coeffs.magnitude_db(frequency, sample_rate))
        .sum()
}

#[derive(Debug, Clone)]
pub struct Biquad {
    coeffs: BiquadCoefficients,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn new(coeffs: BiquadCoefficients) -> Self {
        Self {
            coeffs,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn with_params(
        kind: FilterKind,
        sample_rate: f32,
        frequency: f32,
        q: f32,
        gain_db: f32,
    ) -> Self {
        Self::new(BiquadCoefficients::new(
            kind,
            sample_rate,
            frequency,
            q,
            gain_db,
        ))
    }

    pub fn set_coeffs(&mut self, coeffs: BiquadCoefficients) {
        self.coeffs = coeffs;
    }

    pub fn coeffs(&self) -> BiquadCoefficients {
        self.coeffs
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let c = self.coeffs;
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }

    pub fn process_block(&mut self, block: &mut [f32]) {
        for sample in block {
            *sample = self.process(*sample);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
    }

    #[test]
    fn highpass_removes_dc() {
        let mut filter = Biquad::with_params(FilterKind::HighPass, 48_000.0, 100.0, 0.707, 0.0);
        let mut signal = vec![1.0; 48_000];
        filter.process_block(&mut signal);
        // Skip the transient and measure the settled part.
        assert!(rms(&signal[24_000..]) < 0.001);
    }

    #[test]
    fn lowpass_passes_dc() {
        let mut filter = Biquad::with_params(FilterKind::LowPass, 48_000.0, 1_000.0, 0.707, 0.0);
        let mut signal = vec![1.0; 48_000];
        filter.process_block(&mut signal);
        assert!((signal[47_999] - 1.0).abs() < 0.001);
    }

    #[test]
    fn peak_boost_increases_target_frequency() {
        let sample_rate = 48_000.0;
        let freq = 1_000.0;
        let sine: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * PI * freq * i as f32 / sample_rate).sin())
            .collect();
        let before = rms(&sine[4_800..]);

        let mut filter = Biquad::with_params(FilterKind::Peak, sample_rate, freq, 1.0, 6.0);
        let mut filtered = sine;
        filter.process_block(&mut filtered);
        let after = rms(&filtered[4_800..]);
        assert!(after > before * 1.5);
    }

    #[test]
    fn flat_coefficients_have_unity_magnitude() {
        let coeffs = BiquadCoefficients::default();
        for frequency in [20.0, 100.0, 1_000.0, 10_000.0, 20_000.0] {
            assert!(coeffs.magnitude_db(frequency, 48_000.0).abs() < 1e-4);
        }
    }

    #[test]
    fn peak_magnitude_matches_gain_at_center() {
        let sample_rate = 48_000.0;
        let coeffs = BiquadCoefficients::new(FilterKind::Peak, sample_rate, 1_000.0, 1.0, 6.0);

        let center = coeffs.magnitude_db(1_000.0, sample_rate);
        assert!((center - 6.0).abs() < 0.05, "center was {center} dB");
        // Far from the center the peak is practically flat.
        assert!(coeffs.magnitude_db(20.0, sample_rate).abs() < 0.1);
        assert!(coeffs.magnitude_db(15_000.0, sample_rate).abs() < 0.1);
    }

    #[test]
    fn cut_magnitude_is_negative_at_center() {
        let sample_rate = 48_000.0;
        let coeffs = BiquadCoefficients::new(FilterKind::Peak, sample_rate, 1_000.0, 1.5, -9.0);
        let center = coeffs.magnitude_db(1_000.0, sample_rate);
        assert!((center + 9.0).abs() < 0.1, "center was {center} dB");
    }

    #[test]
    fn low_shelf_boosts_low_frequencies() {
        let sample_rate = 48_000.0;
        let coeffs = BiquadCoefficients::new(FilterKind::LowShelf, sample_rate, 80.0, 0.707, 9.0);

        // Below the corner the shelf reaches almost its full gain.
        assert!(coeffs.magnitude_db(20.0, sample_rate) > 7.0);
        // Far above the corner it returns to unity.
        assert!(coeffs.magnitude_db(10_000.0, sample_rate).abs() < 0.2);
    }

    #[test]
    fn combined_magnitude_sums_band_responses() {
        let sample_rate = 48_000.0;
        let low = BiquadCoefficients::new(FilterKind::LowShelf, sample_rate, 120.0, 0.707, 4.0);
        let peak = BiquadCoefficients::new(FilterKind::Peak, sample_rate, 1_000.0, 1.0, -6.0);
        let high = BiquadCoefficients::new(FilterKind::HighShelf, sample_rate, 8_000.0, 0.707, 3.0);
        let bands = [low, peak, high];

        for frequency in [30.0, 500.0, 1_000.0, 6_000.0, 18_000.0] {
            let expected: f32 = bands
                .iter()
                .map(|coeffs| coeffs.magnitude_db(frequency, sample_rate))
                .sum();
            let combined = combined_magnitude_db(&bands, frequency, sample_rate);
            assert!(
                (combined - expected).abs() < 1e-4,
                "at {frequency} Hz: {combined} vs {expected}"
            );
        }

        assert!(combined_magnitude_db(&bands, 1_000.0, sample_rate) < -4.0);
        assert!(combined_magnitude_db(&bands, 18_000.0, sample_rate) > 2.0);
    }
}
