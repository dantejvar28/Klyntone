//! Linear-segment ADSR envelopes.
//!
//! Both envelopes use the same engine. The filter envelope additionally exposes
//! `initial_level` (IL) and `attack_level` (AL), which reproduce the CS-80's
//! ability to start the filter contour part-way up and snap to a peak above the
//! sustain level.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug)]
pub struct EnvSettings {
    pub attack_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub release_ms: f32,
    pub initial_level: f32,
    pub attack_level: f32,
}

impl EnvSettings {
    pub const AMP: Self = Self {
        attack_ms: 20.0,
        decay_ms: 600.0,
        sustain: 0.8,
        release_ms: 500.0,
        initial_level: 0.0,
        attack_level: 1.0,
    };

    pub const FILTER: Self = Self {
        attack_ms: 800.0,
        decay_ms: 1200.0,
        sustain: 0.35,
        release_ms: 900.0,
        initial_level: 0.0,
        attack_level: 0.8,
    };

    pub fn sanitized(mut self) -> Self {
        self.attack_ms = self.attack_ms.clamp(0.0, 20_000.0);
        self.decay_ms = self.decay_ms.clamp(0.0, 20_000.0);
        self.release_ms = self.release_ms.clamp(0.0, 20_000.0);
        self.sustain = self.sustain.clamp(0.0, 1.0);
        self.initial_level = self.initial_level.clamp(0.0, 1.0);
        self.attack_level = self.attack_level.clamp(0.0, 1.0);
        self
    }
}

#[derive(Clone, Debug)]
pub struct Adsr {
    stage: EnvStage,
    value: f32,
    release_from: f32,
    sample_rate: f32,
    settings: EnvSettings,
}

impl Adsr {
    pub fn new(settings: EnvSettings, sample_rate: f32) -> Self {
        Self {
            stage: EnvStage::Idle,
            value: 0.0,
            release_from: 0.0,
            sample_rate: sample_rate.max(1.0),
            settings: settings.sanitized(),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
    }

    pub fn set_settings(&mut self, settings: EnvSettings) {
        self.settings = settings.sanitized();
    }

    pub fn settings(&self) -> EnvSettings {
        self.settings
    }

    pub fn stage(&self) -> EnvStage {
        self.stage
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn note_on(&mut self) {
        self.stage = EnvStage::Attack;
        self.value = self.settings.initial_level;
        self.release_from = 0.0;
    }

    pub fn note_off(&mut self) {
        if self.stage != EnvStage::Idle {
            self.release_from = self.value;
            self.stage = EnvStage::Release;
        }
    }

    pub fn reset(&mut self) {
        self.stage = EnvStage::Idle;
        self.value = 0.0;
        self.release_from = 0.0;
    }

    pub fn is_idle(&self) -> bool {
        self.stage == EnvStage::Idle
    }

    #[inline]
    fn per_sample_steps(&self, ms: f32) -> f32 {
        let seconds = ms * 0.001;
        if seconds <= 0.0 {
            1.0
        } else {
            1.0 / (seconds * self.sample_rate).max(1.0)
        }
    }

    /// Advances one sample and returns the current value.
    #[inline]
    pub fn process(&mut self) -> f32 {
        match self.stage {
            EnvStage::Idle => {
                self.value = 0.0;
            }
            EnvStage::Attack => {
                let peak = self.settings.attack_level;
                let start = self.settings.initial_level;
                let span = (peak - start).abs().max(1e-6);
                if self.settings.attack_ms <= 0.0 || self.value >= peak {
                    self.value = peak;
                    self.stage = EnvStage::Decay;
                } else {
                    self.value += span * self.per_sample_steps(self.settings.attack_ms);
                    if self.value >= peak {
                        self.value = peak;
                        self.stage = EnvStage::Decay;
                    }
                }
            }
            EnvStage::Decay => {
                let sustain = self.settings.sustain;
                let from = self.settings.attack_level;
                let span = (from - sustain).abs().max(1e-6);
                if self.settings.decay_ms <= 0.0 || self.value <= sustain {
                    self.value = sustain;
                    self.stage = EnvStage::Sustain;
                } else {
                    self.value -= span * self.per_sample_steps(self.settings.decay_ms);
                    if self.value <= sustain {
                        self.value = sustain;
                        self.stage = EnvStage::Sustain;
                    }
                }
            }
            EnvStage::Sustain => {
                self.value = self.settings.sustain;
            }
            EnvStage::Release => {
                let from = self.release_from.max(0.0);
                if self.settings.release_ms <= 0.0 || self.value <= 0.0 || from <= 0.0 {
                    self.value = 0.0;
                    self.stage = EnvStage::Idle;
                } else {
                    self.value -= from * self.per_sample_steps(self.settings.release_ms);
                    if self.value <= 0.0 {
                        self.value = 0.0;
                        self.stage = EnvStage::Idle;
                    }
                }
            }
        }

        if self.value.is_finite() {
            self.value.clamp(0.0, 1.0)
        } else {
            self.value = 0.0;
            self.stage = EnvStage::Idle;
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(a: f32, d: f32, s: f32, r: f32) -> EnvSettings {
        EnvSettings {
            attack_ms: a,
            decay_ms: d,
            sustain: s,
            release_ms: r,
            initial_level: 0.0,
            attack_level: 1.0,
        }
    }

    #[test]
    fn attack_reaches_peak_in_expected_time() {
        let sr = 48_000.0;
        let mut env = Adsr::new(settings(100.0, 100.0, 0.5, 100.0), sr);
        env.note_on();
        let steps = (0.1 * sr) as usize;
        for _ in 0..steps {
            env.process();
        }
        let before = env.value();
        for _ in 0..4 {
            env.process();
        }
        assert!(before > 0.99 && before < 1.0, "value before peak {before}");
        assert!(env.value() >= 0.999, "peak {}", env.value());
        assert!(matches!(env.stage(), EnvStage::Decay | EnvStage::Sustain));
    }

    #[test]
    fn decay_and_sustain_follow_settings() {
        let sr = 48_000.0;
        let mut env = Adsr::new(settings(1.0, 100.0, 0.4, 100.0), sr);
        env.note_on();
        for _ in 0..(0.1 * sr) as usize {
            env.process();
        }
        assert!((env.value() - 0.4).abs() < 0.02, "sustain {}", env.value());
        for _ in 0..1000 {
            env.process();
        }
        assert!((env.value() - 0.4).abs() < 0.02);
    }

    #[test]
    fn release_reaches_zero_and_goes_idle() {
        let sr = 48_000.0;
        let mut env = Adsr::new(settings(1.0, 10.0, 0.8, 100.0), sr);
        env.note_on();
        for _ in 0..2000 {
            env.process();
        }
        assert!(!env.is_idle());
        env.note_off();
        for _ in 0..(0.11 * sr) as usize {
            env.process();
        }
        assert!(env.value() < 1e-6, "value {}", env.value());
        assert!(env.is_idle());
    }

    #[test]
    fn initial_and_attack_levels_shape_filter_contour() {
        let sr = 48_000.0;
        let mut env = Adsr::new(
            EnvSettings {
                attack_ms: 10.0,
                decay_ms: 100.0,
                sustain: 0.3,
                release_ms: 100.0,
                initial_level: 0.2,
                attack_level: 0.9,
            },
            sr,
        );
        env.note_on();
        assert!((env.value() - 0.2).abs() < 1e-6);
        for _ in 0..(0.01 * sr) as usize {
            env.process();
        }
        assert!(
            (env.value() - 0.9).abs() < 0.02,
            "attack level {}",
            env.value()
        );
    }

    #[test]
    fn zero_times_do_not_stall() {
        let mut env = Adsr::new(settings(0.0, 0.0, 0.5, 0.0), 48_000.0);
        env.note_on();
        for _ in 0..3 {
            env.process();
        }
        assert!((env.value() - 0.5).abs() < 1e-6);
        env.note_off();
        env.process();
        assert!(env.is_idle());
    }
}
