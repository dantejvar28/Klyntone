//! Global modulation effects: stereo chorus, tremolo and brilliance.

/// Modulated stereo delay used as the NOCTYRA chorus.
#[derive(Clone, Debug, Default)]
pub struct Chorus {
    left: Vec<f32>,
    right: Vec<f32>,
    write: usize,
    phase: f32,
    sample_rate: f32,
}

impl Chorus {
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        // 50 ms is enough for the 12 ms base delay plus full modulation.
        let len = (0.05 * self.sample_rate) as usize + 8;
        self.left = vec![0.0; len];
        self.right = vec![0.0; len];
        self.write = 0;
        self.phase = 0.0;
    }

    pub fn reset(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.write = 0;
        self.phase = 0.0;
    }

    pub fn is_ready(&self) -> bool {
        !self.left.is_empty() && self.left.len() == self.right.len()
    }

    #[inline]
    fn read(buffer: &[f32], write: usize, delay: f32) -> f32 {
        let len = buffer.len();
        if len < 4 {
            return 0.0;
        }
        let delay = delay.clamp(1.0, len as f32 - 3.0);
        let mut pos = write as f32 - delay;
        while pos < 0.0 {
            pos += len as f32;
        }
        let i0 = pos.floor() as usize % len;
        let i1 = (i0 + 1) % len;
        let frac = pos - pos.floor();
        buffer[i0] * (1.0 - frac) + buffer[i1] * frac
    }

    /// Processes one stereo sample. Returns the wet/dry mix according to
    /// `mix` (0 = dry, 1 = fully wet).
    #[inline]
    pub fn process(
        &mut self,
        left: f32,
        right: f32,
        rate_hz: f32,
        depth: f32,
        mix: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        if !self.is_ready() || mix <= 0.0 {
            return (left, right);
        }

        let rate = rate_hz.clamp(0.01, 20.0);
        let depth = depth.clamp(0.0, 1.0);
        let base = 0.012 * self.sample_rate;
        let swing = 0.004 * self.sample_rate * depth;

        let mod_l = (self.phase * core::f32::consts::TAU).sin();
        let mod_r = ((self.phase + 0.25).fract() * core::f32::consts::TAU).sin();
        let delay_l = base + swing * mod_l;
        let delay_r = base + swing * mod_r;

        let wet_l = Self::read(&self.left, self.write, delay_l);
        let wet_r = Self::read(&self.right, self.write, delay_r);

        self.left[self.write] = left.tanh();
        self.right[self.write] = right.tanh();
        self.write = (self.write + 1) % self.left.len();

        self.phase += rate / sample_rate.max(1.0);
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }

        let dry = 1.0 - mix.clamp(0.0, 1.0);
        (left * dry + wet_l * mix, right * dry + wet_r * mix)
    }
}

/// Sine tremolo shared by both channels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tremolo {
    phase: f32,
}

impl Tremolo {
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    #[inline]
    pub fn process(
        &mut self,
        left: f32,
        right: f32,
        rate_hz: f32,
        depth: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        let depth = depth.clamp(0.0, 1.0);
        if depth <= 0.0 {
            return (left, right);
        }
        let lfo = (self.phase * core::f32::consts::TAU).sin() * 0.5 + 0.5;
        let gain = 1.0 - depth * (1.0 - lfo);
        self.phase += rate_hz.clamp(0.01, 30.0) / sample_rate.max(1.0);
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        (left * gain, right * gain)
    }
}

/// One-pole high-shelf tilt. `amount` in -1..1: negative darkens, positive
/// brightens.
#[derive(Clone, Copy, Debug, Default)]
pub struct Brilliance {
    lp_l: f32,
    lp_r: f32,
    coeff: f32,
}

impl Brilliance {
    pub fn prepare(&mut self, sample_rate: f32) {
        // ~1.8 kHz corner.
        let seconds = 1.0 / (2.0 * core::f32::consts::PI * 1_800.0);
        self.coeff = (1.0 - (-1.0 / (seconds * sample_rate.max(1.0))).exp()).clamp(0.0, 1.0);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.lp_l = 0.0;
        self.lp_r = 0.0;
    }

    #[inline]
    pub fn process(&mut self, left: f32, right: f32, amount: f32) -> (f32, f32) {
        let amount = amount.clamp(-1.0, 1.0);
        if amount.abs() < 1e-5 {
            return (left, right);
        }
        self.lp_l += self.coeff * (left - self.lp_l);
        self.lp_r += self.coeff * (right - self.lp_r);
        let high_l = left - self.lp_l;
        let high_r = right - self.lp_r;
        // +6 dB of air at full right, -6 dB at full left.
        let gain = amount * 0.9;
        (left + high_l * gain, right + high_r * gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chorus_is_finite_and_mixes_dry() {
        let mut chorus = Chorus::default();
        chorus.prepare(48_000.0);
        let mut peak = 0.0_f32;
        for i in 0..48_000 {
            let x = (i as f32 * 0.01).sin() * 0.5;
            let (l, r) = chorus.process(x, -x, 0.5, 0.6, 0.5, 48_000.0);
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs());
        }
        assert!(peak > 0.05);
    }

    #[test]
    fn tremolo_modulates_amplitude() {
        let mut tremolo = Tremolo::default();
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        for _ in 0..48_000 {
            let (l, _) = tremolo.process(1.0, 1.0, 4.0, 0.8, 48_000.0);
            min = min.min(l);
            max = max.max(l);
        }
        assert!(max > 0.9);
        assert!(min < 0.3);
    }

    #[test]
    fn brilliance_boosts_highs() {
        let mut dark = Brilliance::default();
        dark.prepare(48_000.0);
        let mut bright = Brilliance::default();
        bright.prepare(48_000.0);
        let mut hp_dark = 0.0_f32;
        let mut hp_bright = 0.0_f32;
        for i in 0..48_000 {
            let x = if i % 2 == 0 { 0.5 } else { -0.5 }; // Nyquist square
            let (d, _) = dark.process(x, x, -1.0);
            let (b, _) = bright.process(x, x, 1.0);
            hp_dark = hp_dark.max(d.abs());
            hp_bright = hp_bright.max(b.abs());
        }
        assert!(hp_bright > hp_dark);
    }
}
