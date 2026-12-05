//! Linear-segment ADSR envelope.

use crate::util::flush_denormal;

/// Envelope stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvStage {
    /// Silent, waiting for a note-on.
    Idle,
    /// Rising toward the attack peak.
    Attack,
    /// Falling toward the sustain level.
    Decay,
    /// Holding the sustain level.
    Sustain,
    /// Falling to zero after note-off.
    Release,
}

/// ADSR parameters in milliseconds and normalized level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvSettings {
    /// Attack time in milliseconds.
    pub attack_ms: f32,
    /// Decay time in milliseconds.
    pub decay_ms: f32,
    /// Sustain level in `0..1`.
    pub sustain: f32,
    /// Release time in milliseconds.
    pub release_ms: f32,
}

impl EnvSettings {
    /// A neutral, musical default used by the shared primitives.
    pub const DEFAULT: Self = Self {
        attack_ms: 10.0,
        decay_ms: 120.0,
        sustain: 0.8,
        release_ms: 220.0,
    };

    /// Clamps every field to a safe range.
    pub fn sanitized(mut self) -> Self {
        self.attack_ms = self.attack_ms.clamp(0.0, 60_000.0);
        self.decay_ms = self.decay_ms.clamp(0.0, 60_000.0);
        self.sustain = self.sustain.clamp(0.0, 1.0);
        self.release_ms = self.release_ms.clamp(0.0, 60_000.0);
        self
    }
}

impl Default for EnvSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Linear-segment ADSR envelope.
///
/// The envelope is allocation-free and always returns a finite value in
/// `0..=1`. A release always reaches exactly zero and then becomes idle.
#[derive(Clone, Copy, Debug)]
pub struct Adsr {
    stage: EnvStage,
    value: f32,
    release_from: f32,
    sample_rate: f32,
    settings: EnvSettings,
}

impl Adsr {
    /// Creates an idle envelope.
    pub fn new(settings: EnvSettings, sample_rate: f32) -> Self {
        Self {
            stage: EnvStage::Idle,
            value: 0.0,
            release_from: 0.0,
            sample_rate: sanitize_sample_rate(sample_rate),
            settings: settings.sanitized(),
        }
    }

    /// Updates the sample rate. Called from `prepare`.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sanitize_sample_rate(sample_rate);
    }

    /// Replaces the envelope settings.
    pub fn set_settings(&mut self, settings: EnvSettings) {
        self.settings = settings.sanitized();
    }

    /// Current settings.
    pub fn settings(&self) -> EnvSettings {
        self.settings
    }

    /// Current stage.
    pub fn stage(&self) -> EnvStage {
        self.stage
    }

    /// Current value in `0..=1`.
    pub fn value(&self) -> f32 {
        self.value
    }

    /// True while the envelope is silent and idle.
    pub fn is_idle(&self) -> bool {
        self.stage == EnvStage::Idle
    }

    /// True while the envelope has any audible or moving value.
    pub fn is_active(&self) -> bool {
        self.stage != EnvStage::Idle || self.value > 0.0
    }

    /// Starts a new attack from the current value.
    pub fn note_on(&mut self) {
        self.stage = EnvStage::Attack;
        self.release_from = 0.0;
    }

    /// Starts a release from the current value.
    pub fn note_off(&mut self) {
        if self.stage != EnvStage::Idle {
            self.release_from = self.value;
            self.stage = EnvStage::Release;
        }
    }

    /// Returns to silence immediately.
    pub fn reset(&mut self) {
        self.stage = EnvStage::Idle;
        self.value = 0.0;
        self.release_from = 0.0;
    }

    /// Advances one sample and returns the new value.
    #[inline]
    pub fn process(&mut self) -> f32 {
        match self.stage {
            EnvStage::Idle => {
                self.value = 0.0;
            }
            EnvStage::Attack => {
                if self.settings.attack_ms <= 0.0 || self.value >= 1.0 {
                    self.value = 1.0;
                    self.stage = EnvStage::Decay;
                } else {
                    self.value += self.per_sample_step(self.settings.attack_ms);
                    if self.value >= 1.0 {
                        self.value = 1.0;
                        self.stage = EnvStage::Decay;
                    }
                }
            }
            EnvStage::Decay => {
                let sustain = self.settings.sustain;
                if self.settings.decay_ms <= 0.0 || self.value <= sustain {
                    self.value = sustain;
                    self.stage = EnvStage::Sustain;
                } else {
                    self.value -= self.per_sample_step(self.settings.decay_ms);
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
                if self.settings.release_ms <= 0.0 || from <= 0.0 || self.value <= 0.0 {
                    self.value = 0.0;
                    self.stage = EnvStage::Idle;
                } else {
                    self.value -= from * self.per_sample_step(self.settings.release_ms);
                    if self.value <= 0.0 {
                        self.value = 0.0;
                        self.stage = EnvStage::Idle;
                    }
                }
            }
        }

        if self.value.is_finite() {
            self.value = self.value.clamp(0.0, 1.0);
            flush_denormal(self.value)
        } else {
            self.value = 0.0;
            self.stage = EnvStage::Idle;
            0.0
        }
    }

    #[inline]
    fn per_sample_step(&self, ms: f32) -> f32 {
        let seconds = ms * 0.001;
        if seconds <= 0.0 {
            1.0
        } else {
            1.0 / (seconds * self.sample_rate).max(1.0)
        }
    }
}

impl Default for Adsr {
    fn default() -> Self {
        Self::new(EnvSettings::default(), 48_000.0)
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
