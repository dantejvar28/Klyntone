use crate::process::{db_to_gain, gain_to_db};

#[inline]
fn smoothing_coeff(time_ms: f32, sample_rate: f32) -> f32 {
    let time_s = (time_ms.max(0.01) / 1000.0).max(1e-6);
    (-1.0 / (time_s * sample_rate.max(1.0))).exp()
}

#[derive(Debug, Clone)]
pub struct Compressor {
    sample_rate: f32,
    channels: usize,
    threshold_db: f32,
    ratio: f32,
    attack_ms: f32,
    release_ms: f32,
    knee_db: f32,
    makeup_db: f32,
    envelope: f32,
    reduction_db: f32,
}

impl Compressor {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        Self {
            sample_rate: sample_rate.max(1.0),
            channels: channels.max(1),
            threshold_db: -18.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 120.0,
            knee_db: 6.0,
            makeup_db: 0.0,
            envelope: 1.0,
            reduction_db: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.reset();
    }

    pub fn set_channels(&mut self, channels: usize) {
        self.channels = channels.max(1);
        self.reset();
    }

    pub fn set_params(
        &mut self,
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        knee_db: f32,
        makeup_db: f32,
    ) {
        self.threshold_db = threshold_db;
        self.ratio = ratio.max(1.0);
        self.attack_ms = attack_ms.max(0.01);
        self.release_ms = release_ms.max(0.01);
        self.knee_db = knee_db.max(0.0);
        self.makeup_db = makeup_db;
    }

    pub fn threshold_db(&self) -> f32 {
        self.threshold_db
    }

    pub fn ratio(&self) -> f32 {
        self.ratio
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.reduction_db
    }

    pub fn reset(&mut self) {
        self.envelope = 1.0;
        self.reduction_db = 0.0;
    }

    fn target_reduction_db(&self, level_db: f32) -> f32 {
        let over = level_db - self.threshold_db;
        let slope = 1.0 - 1.0 / self.ratio;
        if self.knee_db <= 0.0 {
            if over > 0.0 { over * slope } else { 0.0 }
        } else {
            let half_knee = self.knee_db * 0.5;
            if over <= -half_knee {
                0.0
            } else if over >= half_knee {
                over * slope
            } else {
                let x = over + half_knee;
                (x * x) / (2.0 * self.knee_db) * slope
            }
        }
    }

    pub fn process_interleaved(&mut self, buffer: &mut [f32]) {
        let channels = self.channels.max(1);
        let attack = smoothing_coeff(self.attack_ms, self.sample_rate);
        let release = smoothing_coeff(self.release_ms, self.sample_rate);
        let makeup = db_to_gain(self.makeup_db);

        for frame in buffer.chunks_exact_mut(channels) {
            let peak = frame.iter().fold(0.0f32, |acc, s| acc.max(s.abs()));
            let level_db = gain_to_db(peak.max(1e-9));
            let target_db = -self.target_reduction_db(level_db);
            let target = db_to_gain(target_db);
            let coeff = if target < self.envelope {
                attack
            } else {
                release
            };
            self.envelope = coeff * self.envelope + (1.0 - coeff) * target;
            self.reduction_db = -gain_to_db(self.envelope);
            let gain = self.envelope * makeup;
            for sample in frame {
                *sample *= gain;
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Limiter {
    sample_rate: f32,
    channels: usize,
    ceiling_db: f32,
    attack_ms: f32,
    release_ms: f32,
    envelope: f32,
    reduction_db: f32,
}

impl Limiter {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        Self {
            sample_rate: sample_rate.max(1.0),
            channels: channels.max(1),
            ceiling_db: -0.3,
            attack_ms: 0.1,
            release_ms: 80.0,
            envelope: 1.0,
            reduction_db: 0.0,
        }
    }

    pub fn set_ceiling_db(&mut self, ceiling_db: f32) {
        self.ceiling_db = ceiling_db.min(0.0);
    }

    pub fn set_release_ms(&mut self, release_ms: f32) {
        self.release_ms = release_ms.max(0.01);
    }

    pub fn set_channels(&mut self, channels: usize) {
        self.channels = channels.max(1);
        self.reset();
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.reduction_db
    }

    pub fn reset(&mut self) {
        self.envelope = 1.0;
        self.reduction_db = 0.0;
    }

    pub fn process_interleaved(&mut self, buffer: &mut [f32]) {
        let channels = self.channels.max(1);
        let attack = smoothing_coeff(self.attack_ms, self.sample_rate);
        let release = smoothing_coeff(self.release_ms, self.sample_rate);
        let ceiling = db_to_gain(self.ceiling_db);

        for frame in buffer.chunks_exact_mut(channels) {
            let peak = frame.iter().fold(0.0f32, |acc, s| acc.max(s.abs()));
            let target = if peak > ceiling { ceiling / peak } else { 1.0 };
            let coeff = if target < self.envelope {
                attack
            } else {
                release
            };
            self.envelope = coeff * self.envelope + (1.0 - coeff) * target;
            self.reduction_db = -gain_to_db(self.envelope);
            for sample in frame {
                *sample = (*sample * self.envelope).clamp(-ceiling, ceiling);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Gate {
    sample_rate: f32,
    channels: usize,
    threshold_db: f32,
    attack_ms: f32,
    release_ms: f32,
    envelope: f32,
}

impl Gate {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        Self {
            sample_rate: sample_rate.max(1.0),
            channels: channels.max(1),
            threshold_db: -50.0,
            attack_ms: 2.0,
            release_ms: 120.0,
            envelope: 0.0,
        }
    }

    pub fn set_threshold_db(&mut self, threshold_db: f32) {
        self.threshold_db = threshold_db;
    }

    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32) {
        self.attack_ms = attack_ms.max(0.01);
        self.release_ms = release_ms.max(0.01);
    }

    pub fn set_channels(&mut self, channels: usize) {
        self.channels = channels.max(1);
        self.envelope = 0.0;
    }

    pub fn reset(&mut self) {
        self.envelope = 0.0;
    }

    pub fn process_interleaved(&mut self, buffer: &mut [f32]) {
        let channels = self.channels.max(1);
        let attack = smoothing_coeff(self.attack_ms, self.sample_rate);
        let release = smoothing_coeff(self.release_ms, self.sample_rate);

        for frame in buffer.chunks_exact_mut(channels) {
            let peak = frame.iter().fold(0.0f32, |acc, s| acc.max(s.abs()));
            let level_db = gain_to_db(peak.max(1e-9));
            let target = if level_db > self.threshold_db {
                1.0
            } else {
                0.0
            };
            let coeff = if target > self.envelope {
                attack
            } else {
                release
            };
            self.envelope = coeff * self.envelope + (1.0 - coeff) * target;
            for sample in frame {
                *sample *= self.envelope;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::peak;
    use std::f32::consts::PI;

    fn sine(freq: f32, amplitude: f32, seconds: f32, sample_rate: f32) -> Vec<f32> {
        let frames = (seconds * sample_rate) as usize;
        (0..frames)
            .map(|i| amplitude * (2.0 * PI * freq * i as f32 / sample_rate).sin())
            .collect()
    }

    #[test]
    fn compressor_reduces_loud_signal() {
        let mut compressor = Compressor::new(48_000.0, 1);
        compressor.set_params(-20.0, 4.0, 5.0, 50.0, 0.0, 0.0);
        let mut signal = sine(440.0, 1.0, 2.0, 48_000.0);
        compressor.process_interleaved(&mut signal);
        let settled = &signal[48_000..];
        assert!(peak(settled) < 0.5, "peak was {}", peak(settled));
        assert!(compressor.gain_reduction_db() > 0.0);
    }

    #[test]
    fn compressor_leaves_quiet_signal_alone() {
        let mut compressor = Compressor::new(48_000.0, 1);
        compressor.set_params(-20.0, 4.0, 5.0, 50.0, 0.0, 0.0);
        let mut signal = sine(440.0, 0.01, 1.0, 48_000.0);
        compressor.process_interleaved(&mut signal);
        assert!((peak(&signal) - 0.01).abs() < 1e-4);
    }

    #[test]
    fn limiter_respects_ceiling() {
        let mut limiter = Limiter::new(48_000.0, 1);
        limiter.set_ceiling_db(-6.0);
        let mut signal = sine(440.0, 1.0, 1.0, 48_000.0);
        limiter.process_interleaved(&mut signal);
        let ceiling = db_to_gain(-6.0);
        assert!(peak(&signal) <= ceiling + 1e-4);
    }

    #[test]
    fn gate_closes_quiet_signal() {
        let mut gate = Gate::new(48_000.0, 1);
        gate.set_threshold_db(-30.0);
        gate.set_times(1.0, 10.0);
        let mut signal = sine(440.0, 0.001, 1.0, 48_000.0);
        gate.process_interleaved(&mut signal);
        let tail = &signal[24_000..];
        assert!(peak(tail) < 0.0001, "tail peak was {}", peak(tail));
    }
}
