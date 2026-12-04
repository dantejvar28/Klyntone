//! Topology-preserving state-variable filter (TPT SVF), 12 dB/octave, plus a
//! two-stage 24 dB cascade.
//!
//! The structure is unconditionally stable for any cutoff and resonance and
//! uses a tanh stage in front of the integrators to model the soft saturation
//! of the CS-80's diode filter. State is clamped as a final safety net so a
//! pathological input can never turn into NaN or runaway feedback.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterMode {
    LowPass,
    HighPass,
    BandPass,
}

/// Switchable low-pass slope. `from_db()` snaps the stored integer parameter
/// (12..24) to the two supported positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterSlope {
    Db12,
    Db24,
}

impl FilterSlope {
    pub fn from_db(value: i32) -> Self {
        if value >= 18 {
            FilterSlope::Db24
        } else {
            FilterSlope::Db12
        }
    }

    pub fn from_index(index: i32) -> Self {
        Self::from_db(index)
    }

    pub fn db(self) -> i32 {
        match self {
            FilterSlope::Db12 => 12,
            FilterSlope::Db24 => 24,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FilterSlope::Db12 => "12 dB",
            FilterSlope::Db24 => "24 dB",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

#[inline]
fn soft_clip(x: f32) -> f32 {
    if !x.is_finite() {
        0.0
    } else {
        // tanh is the diode-ish curve; keep the gain reasonable around unity.
        x.tanh()
    }
}

impl Svf {
    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    /// Processes one sample. `resonance` is 0..1 (0 = flat, 1 = near self
    /// oscillation). Cutoff is clamped to `[15 Hz, 0.45 * sample_rate]`.
    #[inline]
    pub fn process(
        &mut self,
        input: f32,
        cutoff_hz: f32,
        resonance: f32,
        sample_rate: f32,
        mode: FilterMode,
    ) -> f32 {
        if sample_rate <= 0.0 || !sample_rate.is_finite() {
            return 0.0;
        }

        let nyquist_guard = sample_rate * 0.45;
        let cutoff = if cutoff_hz.is_finite() {
            cutoff_hz.clamp(15.0, nyquist_guard)
        } else {
            nyquist_guard * 0.5
        };
        let res = if resonance.is_finite() {
            resonance.clamp(0.0, 0.98)
        } else {
            0.0
        };

        let g = (core::f32::consts::PI * cutoff / sample_rate).tan();
        // k = 2 -> no resonance, k -> 0.04 -> very high Q but still stable.
        let k = (2.0 - 2.0 * res).max(0.04);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let vin = soft_clip(input);
        let v3 = vin - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;

        // Safety net: bounded but hot states are fine, non-finite ones are not.
        if !self.ic1.is_finite() || !self.ic2.is_finite() {
            self.reset();
            return 0.0;
        }
        self.ic1 = self.ic1.clamp(-64.0, 64.0);
        self.ic2 = self.ic2.clamp(-64.0, 64.0);

        let out = match mode {
            FilterMode::LowPass => v2,
            FilterMode::HighPass => vin - k * v1 - v2,
            FilterMode::BandPass => v1,
        };

        if out.is_finite() { out } else { 0.0 }
    }
}

/// One or two cascaded TPT low-pass stages. The second stage uses a slightly
/// lower resonance so the 24 dB mode does not turn into a double peak.
#[derive(Clone, Copy, Debug, Default)]
pub struct LowPassBank {
    first: Svf,
    second: Svf,
}

impl LowPassBank {
    pub fn reset(&mut self) {
        self.first.reset();
        self.second.reset();
    }

    #[inline]
    pub fn process(
        &mut self,
        input: f32,
        cutoff_hz: f32,
        resonance: f32,
        sample_rate: f32,
        slope: FilterSlope,
    ) -> f32 {
        let out = self.first.process(
            input,
            cutoff_hz,
            resonance,
            sample_rate,
            FilterMode::LowPass,
        );
        match slope {
            FilterSlope::Db12 => out,
            FilterSlope::Db24 => self.second.process(
                out,
                cutoff_hz,
                resonance * 0.65,
                sample_rate,
                FilterMode::LowPass,
            ),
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
    pub fn new(coeff: f32, value: f32) -> Self {
        Self {
            value,
            coeff: coeff.clamp(0.0, 1.0),
        }
    }

    pub fn set_coeff(&mut self, coeff: f32) {
        self.coeff = coeff.clamp(0.0, 1.0);
    }

    pub fn reset(&mut self, value: f32) {
        self.value = value;
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    #[inline]
    pub fn process(&mut self, target: f32) -> f32 {
        self.value += self.coeff * (target - self.value);
        if self.value.is_finite() {
            self.value
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_tone(freq: f32, cutoff: f32, mode: FilterMode, res: f32) -> (f32, f32) {
        let sample_rate = 48_000.0;
        let mut filter = Svf::default();
        let mut osc = crate::dsp::oscillator::Oscillator::new(0.0);
        let mut peak = 0.0_f32;
        let mut sum_sq = 0.0;
        let n = 24_000;
        // Skip the transient so the measured amplitude is steady state.
        for i in 0..n {
            let input = osc.next(
                freq,
                sample_rate,
                crate::dsp::oscillator::Waveform::Saw,
                0.5,
            );
            let out = filter.process(input, cutoff, res, sample_rate, mode);
            assert!(out.is_finite(), "filter produced a non-finite value");
            if i > n / 2 {
                peak = peak.max(out.abs());
                sum_sq += out * out;
            }
        }
        (peak, (sum_sq / (n / 2) as f32).sqrt())
    }

    #[test]
    fn low_pass_attenuates_high_frequencies() {
        let (_, low) = run_tone(10_000.0, 500.0, FilterMode::LowPass, 0.0);
        let (_, reference) = run_tone(10_000.0, 20_000.0, FilterMode::LowPass, 0.0);
        assert!(reference > 0.01);
        assert!(
            low < reference * 0.2,
            "LPF should attenuate 10 kHz at 500 Hz cutoff: {low} vs {reference}"
        );
    }

    #[test]
    fn high_pass_attenuates_low_frequencies() {
        let (_, low) = run_tone(100.0, 5_000.0, FilterMode::HighPass, 0.0);
        let (_, reference) = run_tone(100.0, 20.0, FilterMode::HighPass, 0.0);
        assert!(reference > 0.01);
        assert!(
            low < reference * 0.35,
            "HPF should attenuate 100 Hz at 5 kHz cutoff: {low} vs {reference}"
        );
    }

    #[test]
    fn high_resonance_remains_bounded() {
        for res in [0.5_f32, 0.9, 0.98] {
            let (peak, _) = run_tone(440.0, 440.0, FilterMode::LowPass, res);
            assert!(peak.is_finite());
            assert!(peak < 40.0, "resonance {res} peak {peak}");
        }
    }

    #[test]
    fn filter_survives_extreme_input() {
        let mut filter = Svf::default();
        for i in 0..10_000 {
            let input = if i % 3 == 0 { 1000.0 } else { -1000.0 };
            let out = filter.process(input, 20.0, 0.98, 48_000.0, FilterMode::LowPass);
            assert!(out.is_finite());
            assert!(out.abs() < 100.0);
        }
    }

    #[test]
    fn twenty_four_db_slope_attenuates_more_than_twelve_db() {
        fn run(slope: FilterSlope) -> f32 {
            let sample_rate = 48_000.0;
            let mut filter = LowPassBank::default();
            let mut osc = crate::dsp::oscillator::Oscillator::new(0.0);
            let mut sum_sq = 0.0;
            let n = 24_000;
            for i in 0..n {
                let input = osc.next(
                    4_000.0,
                    sample_rate,
                    crate::dsp::oscillator::Waveform::Saw,
                    0.5,
                );
                let out = filter.process(input, 500.0, 0.0, sample_rate, slope);
                assert!(out.is_finite());
                if i > n / 2 {
                    sum_sq += out * out;
                }
            }
            (sum_sq / (n / 2) as f32).sqrt()
        }

        let twelve = run(FilterSlope::Db12);
        let twenty_four = run(FilterSlope::Db24);
        assert!(twelve > 0.0);
        assert!(
            twenty_four < twelve * 0.35,
            "24 dB should roll off much faster: 12 dB {twelve}, 24 dB {twenty_four}"
        );
    }

    #[test]
    fn twenty_four_db_high_resonance_stays_bounded() {
        let sample_rate = 48_000.0;
        let mut filter = LowPassBank::default();
        let mut osc = crate::dsp::oscillator::Oscillator::new(0.0);
        let mut peak = 0.0_f32;
        for _ in 0..48_000 {
            let input = osc.next(
                440.0,
                sample_rate,
                crate::dsp::oscillator::Waveform::Saw,
                0.5,
            );
            let out = filter.process(input, 440.0, 0.98, sample_rate, FilterSlope::Db24);
            assert!(out.is_finite());
            peak = peak.max(out.abs());
        }
        assert!(peak < 80.0, "24 dB resonance peak {peak}");
    }

    #[test]
    fn filter_slope_parameter_snaps_to_12_or_24() {
        for (value, expected) in [
            (12, FilterSlope::Db12),
            (17, FilterSlope::Db12),
            (18, FilterSlope::Db24),
            (24, FilterSlope::Db24),
        ] {
            assert_eq!(FilterSlope::from_db(value), expected);
            assert_eq!(FilterSlope::from_index(value), expected);
        }
        assert_eq!(FilterSlope::Db12.db(), 12);
        assert_eq!(FilterSlope::Db24.db(), 24);
    }

    #[test]
    fn one_pole_approaches_target() {
        let mut smoother = OnePole::new(0.1, 0.0);
        for _ in 0..200 {
            smoother.process(1.0);
        }
        assert!((smoother.value() - 1.0).abs() < 1e-4);
    }
}
