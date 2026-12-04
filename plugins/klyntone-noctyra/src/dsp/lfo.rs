//! Low-frequency modulation sources for the NOCTYRA voice.
//!
//! The pitch, filter and "slow" modulators run per voice with independent
//! phases so a chord never moves as a single block. All shapes are sample-rate
//! driven (no control-rate steps), and the random shape is smoothed with a
//! short one-pole so it cannot zipper even at fast rates.

use crate::dsp::filter::OnePole;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoShape {
    Sine,
    Triangle,
    Random,
}

impl LfoShape {
    pub const ALL: [LfoShape; 3] = [LfoShape::Sine, LfoShape::Triangle, LfoShape::Random];

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => LfoShape::Triangle,
            2 => LfoShape::Random,
            _ => LfoShape::Sine,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            LfoShape::Sine => 0,
            LfoShape::Triangle => 1,
            LfoShape::Random => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LfoShape::Sine => "SINE",
            LfoShape::Triangle => "TRI",
            LfoShape::Random => "RANDOM",
        }
    }
}

/// Small deterministic PRNG helper shared by the organic/unison code.
#[inline]
pub fn hash_unit(mut state: u32) -> f32 {
    state ^= state >> 16;
    state = state.wrapping_mul(0x7feb_352d);
    state ^= state >> 15;
    state = state.wrapping_mul(0x846c_a68b);
    state ^= state >> 16;
    (state >> 8) as f32 * (1.0 / 8_388_608.0)
}

/// One free-running LFO with a smoothed sample-and-hold random shape.
#[derive(Clone, Debug)]
pub struct Lfo {
    phase: f32,
    state: u32,
    random_value: f32,
    random_target: f32,
    smoother: OnePole,
}

impl Lfo {
    pub fn new(seed: u32) -> Self {
        Self {
            phase: 0.0,
            state: seed.max(1),
            random_value: 0.0,
            random_target: 0.0,
            smoother: OnePole::new(0.001, 0.0),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(1.0);
        // ~5 ms smoothing for the random sample-and-hold shape.
        let coeff = 1.0 - (-1.0 / (0.005 * sr)).exp();
        self.smoother.set_coeff(coeff);
    }

    pub fn reset(&mut self, phase: f32) {
        self.phase = if phase.is_finite() {
            phase.rem_euclid(1.0)
        } else {
            0.0
        };
        self.random_value = 0.0;
        self.random_target = 0.0;
        self.smoother.reset(0.0);
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    #[inline]
    fn next_random(&mut self) -> f32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        hash_unit(self.state) * 2.0 - 1.0
    }

    /// Advances one sample and returns a value in `[-1, 1]`.
    #[inline]
    pub fn process(&mut self, rate_hz: f32, sample_rate: f32, shape: LfoShape) -> f32 {
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return 0.0;
        }
        let rate = if rate_hz.is_finite() {
            rate_hz.clamp(0.005, 80.0)
        } else {
            0.005
        };

        let value = match shape {
            LfoShape::Sine => (self.phase * core::f32::consts::TAU).sin(),
            LfoShape::Triangle => 1.0 - 4.0 * (self.phase - 0.5).abs(),
            LfoShape::Random => {
                self.random_value = self.smoother.process(self.random_target);
                self.random_value
            }
        };

        self.phase += rate / sample_rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            if shape == LfoShape::Random {
                self.random_target = self.next_random();
            }
        }

        if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_lfo_spans_the_full_range() {
        let mut lfo = Lfo::new(7);
        lfo.set_sample_rate(48_000.0);
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        for _ in 0..48_000 {
            let value = lfo.process(2.0, 48_000.0, LfoShape::Sine);
            min = min.min(value);
            max = max.max(value);
        }
        assert!(min < -0.99, "min {min}");
        assert!(max > 0.99, "max {max}");
    }

    #[test]
    fn triangle_is_bounded_and_periodic() {
        let mut lfo = Lfo::new(11);
        lfo.set_sample_rate(48_000.0);
        lfo.reset(0.0);
        let first = lfo.process(1.0, 48_000.0, LfoShape::Triangle);
        for _ in 0..48_000 {
            let value = lfo.process(1.0, 48_000.0, LfoShape::Triangle);
            assert!(value.is_finite() && value.abs() <= 1.0);
        }
        let again = lfo.process(1.0, 48_000.0, LfoShape::Triangle);
        assert!((first - again).abs() < 0.01, "{first} vs {again}");
    }

    #[test]
    fn random_shape_is_smoothed_not_stepped() {
        let mut lfo = Lfo::new(3);
        lfo.set_sample_rate(48_000.0);
        let mut previous = lfo.process(20.0, 48_000.0, LfoShape::Random);
        let mut max_step = 0.0_f32;
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        for _ in 0..96_000 {
            let value = lfo.process(20.0, 48_000.0, LfoShape::Random);
            max_step = max_step.max((value - previous).abs());
            min = min.min(value);
            max = max.max(value);
            previous = value;
            assert!(value.is_finite());
        }
        assert!(max - min > 0.2, "random LFO did not move: {min}..{max}");
        assert!(max_step < 0.2, "random LFO stepped/zippered: {max_step}");
    }

    #[test]
    fn lfo_shape_indices_are_stable() {
        for (index, shape) in [
            (0, LfoShape::Sine),
            (1, LfoShape::Triangle),
            (2, LfoShape::Random),
        ] {
            assert_eq!(LfoShape::from_index(index), shape);
            assert_eq!(shape.index(), index);
            assert!(!shape.label().is_empty());
        }
    }
}
