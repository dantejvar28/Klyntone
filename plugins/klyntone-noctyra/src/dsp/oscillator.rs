//! Band-limited oscillators for NOCTYRA.
//!
//! The saw, square and pulse waves use PolyBLEP correction around their
//! discontinuities. Triangle is generated from the naive shape; its harmonics
//! roll off at 1/n² so aliasing is already low at the pitches this instrument
//! uses, and it keeps the module allocation-free and cheap.

use core::f32::consts::PI;

/// Convert a fractional MIDI note to Hz.
#[inline]
pub fn midi_to_hz(note: f32) -> f32 {
    440.0 * 2.0_f32.powf((note - 69.0) / 12.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waveform {
    Saw,
    Square,
    Pulse,
    Triangle,
}

impl Waveform {
    pub const ALL: [Waveform; 4] = [
        Waveform::Saw,
        Waveform::Square,
        Waveform::Pulse,
        Waveform::Triangle,
    ];

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Waveform::Square,
            2 => Waveform::Pulse,
            3 => Waveform::Triangle,
            _ => Waveform::Saw,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Waveform::Saw => "SAW",
            Waveform::Square => "SQR",
            Waveform::Pulse => "PULSE",
            Waveform::Triangle => "TRI",
        }
    }
}

/// PolyBLEP residual for a discontinuity at phase 0.
#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

/// A single free-running oscillator.
#[derive(Clone, Debug)]
pub struct Oscillator {
    phase: f32,
}

impl Oscillator {
    pub fn new(phase: f32) -> Self {
        Self {
            phase: phase.rem_euclid(1.0),
        }
    }

    pub fn reset(&mut self, phase: f32) {
        self.phase = phase.rem_euclid(1.0);
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Produces one sample. `frequency` is clamped internally so a bad pitch
    /// bend or drift value can never produce a NaN/Inf phase increment.
    pub fn next(
        &mut self,
        frequency: f32,
        sample_rate: f32,
        waveform: Waveform,
        pulse_width: f32,
    ) -> f32 {
        if !frequency.is_finite() || !sample_rate.is_finite() || sample_rate <= 0.0 {
            return 0.0;
        }

        let nyquist = sample_rate * 0.5;
        let freq = frequency.clamp(0.01, nyquist * 0.98);
        let dt = (freq / sample_rate).clamp(0.0, 0.49);

        let phase = self.phase;
        let out = match waveform {
            Waveform::Saw => {
                let naive = 2.0 * phase - 1.0;
                naive - poly_blep(phase, dt)
            }
            Waveform::Square => {
                let naive = if phase < 0.5 { 1.0 } else { -1.0 };
                naive + poly_blep(phase, dt) - poly_blep((phase + 0.5).fract(), dt)
            }
            Waveform::Pulse => {
                let width = pulse_width.clamp(0.03, 0.97);
                let naive = if phase < width { 1.0 } else { -1.0 };
                naive + poly_blep(phase, dt) - poly_blep((phase + 1.0 - width).fract(), dt)
            }
            Waveform::Triangle => {
                // 1 at phase 0, -1 at phase 0.5, 1 at phase 1.
                2.0 * (2.0 * phase - 1.0).abs() - 1.0
            }
        };

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }

        out
    }
}

impl Default for Oscillator {
    fn default() -> Self {
        Self::new(0.0)
    }
}

/// Deterministic slow random walk used for analog pitch drift.
#[derive(Clone, Debug)]
pub struct Drift {
    state: u32,
    value: f32,
}

impl Drift {
    pub fn new(seed: u32) -> Self {
        Self {
            state: seed.max(1),
            value: 0.0,
        }
    }

    pub fn reset(&mut self, seed: u32) {
        self.state = seed.max(1);
        self.value = 0.0;
    }

    /// Advances the walk once and returns the current drift in cents.
    /// Call this once per block; the returned value is already smoothed.
    pub fn next(&mut self, amount_cents: f32) -> f32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let random = (self.state >> 8) as f32 * (1.0 / 8_388_608.0) - 1.0;
        self.value += 0.035 * (random - self.value);
        self.value * amount_cents
    }
}

/// Cheap deterministic white noise plus a one-pole pink approximation.
#[derive(Clone, Debug)]
pub struct Noise {
    state: u32,
    pink: f32,
}

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self {
            state: seed.max(1),
            pink: 0.0,
        }
    }

    pub fn reset(&mut self, seed: u32) {
        self.state = seed.max(1);
        self.pink = 0.0;
    }

    #[inline]
    pub fn next(&mut self, pink_mode: bool) -> f32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let white = (self.state >> 8) as f32 * (1.0 / 8_388_608.0) - 1.0;
        if pink_mode {
            self.pink = 0.985 * self.pink + 0.015 * white;
            self.pink * 3.0
        } else {
            white
        }
    }
}

#[inline]
pub fn sine(phase: f32) -> f32 {
    (phase * 2.0 * PI).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_crossings(samples: &[f32]) -> usize {
        // Count rising passes through +0.5. A saw crosses that level once per
        // cycle and wraps from +1 to -1 without a second upward pass.
        samples
            .windows(2)
            .filter(|w| w[0] < 0.5 && w[1] >= 0.5)
            .count()
    }

    #[test]
    fn saw_frequency_is_correct_over_eight_octaves() {
        let sample_rate = 48_000.0;
        for note in [24.0, 36.0, 48.0, 60.0, 72.0, 84.0, 96.0, 108.0] {
            let freq = midi_to_hz(note);
            let mut osc = Oscillator::new(0.0);
            let duration = 4.0_f32;
            let mut samples = Vec::with_capacity(sample_rate as usize);
            for _ in 0..(sample_rate * duration) as usize {
                samples.push(osc.next(freq, sample_rate, Waveform::Saw, 0.5));
            }
            // One rising pass through +0.5 per saw cycle.
            let measured = zero_crossings(&samples) as f32 / duration;
            let error = (measured - freq).abs() / freq;
            assert!(
                error < 0.02,
                "saw at {freq:.1} Hz measured {measured:.1} Hz ({:.2}%)",
                error * 100.0
            );
        }
    }

    #[test]
    fn square_and_triangle_have_expected_bounds() {
        let sample_rate = 48_000.0;
        for waveform in [
            Waveform::Saw,
            Waveform::Square,
            Waveform::Pulse,
            Waveform::Triangle,
        ] {
            let mut osc = Oscillator::new(0.0);
            let mut peak = 0.0_f32;
            let mut sum_sq = 0.0;
            let n = 48_000;
            for _ in 0..n {
                let s = osc.next(220.0, sample_rate, waveform, 0.25);
                assert!(s.is_finite());
                peak = peak.max(s.abs());
                sum_sq += s * s;
            }
            let rms = (sum_sq / n as f32).sqrt();
            assert!(peak > 0.8 && peak < 1.6, "{waveform:?} peak {peak}");
            assert!(rms > 0.3, "{waveform:?} rms {rms}");
        }
    }

    #[test]
    fn pulse_width_changes_duty_cycle() {
        let sample_rate = 48_000.0;
        for width in [0.1_f32, 0.5, 0.9] {
            let mut osc = Oscillator::new(0.0);
            let mut high = 0;
            let n = 48_000;
            for _ in 0..n {
                if osc.next(200.0, sample_rate, Waveform::Pulse, width) > 0.0 {
                    high += 1;
                }
            }
            let duty = high as f32 / n as f32;
            assert!((duty - width).abs() < 0.02, "width {width} duty {duty}");
        }
    }

    #[test]
    fn drift_stays_within_range_and_is_deterministic() {
        let mut a = Drift::new(42);
        let mut b = Drift::new(42);
        for _ in 0..10_000 {
            let va = a.next(7.0);
            let vb = b.next(7.0);
            assert!((va - vb).abs() < f32::EPSILON);
            assert!(va.abs() <= 7.0);
        }
    }

    #[test]
    fn noise_is_bounded() {
        let mut noise = Noise::new(7);
        for i in 0..100_000 {
            let s = noise.next(i % 2 == 0);
            assert!(s.is_finite());
            assert!(s.abs() <= 3.5, "noise {s}");
        }
    }
}
