//! Allocation-free 440 Hz test tone with a 10 ms fade in/out.

/// Tone frequency in hertz.
pub(crate) const TONE_FREQUENCY_HZ: f32 = 440.0;
/// Peak amplitude of the test tone (about -12 dBFS).
pub(crate) const TONE_AMPLITUDE: f32 = 0.25;
/// Fade duration in seconds.
pub(crate) const TONE_FADE_SECONDS: f32 = 0.010;

/// Stateful sine oscillator used by the audio callback.
///
/// The generator keeps producing (and fading) until its gain reaches zero after
/// the tone is disabled.  It never allocates.
pub(crate) struct ToneGenerator {
    phase: f32,
    gain: f32,
    phase_step: f32,
    fade_step: f32,
}

impl ToneGenerator {
    pub(crate) fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1) as f32;
        Self {
            phase: 0.0,
            gain: 0.0,
            phase_step: std::f32::consts::TAU * TONE_FREQUENCY_HZ / sample_rate,
            fade_step: 1.0 / (TONE_FADE_SECONDS * sample_rate),
        }
    }

    /// Advance one frame and return the (equal) left/right sample.
    #[inline]
    pub(crate) fn next(&mut self, enabled: bool) -> f32 {
        let target = if enabled { 1.0 } else { 0.0 };
        if self.gain < target {
            self.gain = (self.gain + self.fade_step).min(target);
        } else if self.gain > target {
            self.gain = (self.gain - self.fade_step).max(target);
        }

        if self.gain == 0.0 {
            // Start from a zero crossing next time the tone is enabled.
            self.phase = 0.0;
            return 0.0;
        }

        let sample = self.phase.sin() * TONE_AMPLITUDE * self.gain;
        self.phase += self.phase_step;
        if self.phase >= std::f32::consts::TAU {
            self.phase -= std::f32::consts::TAU;
        }
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_fades_in_over_ten_milliseconds() {
        let mut tone = ToneGenerator::new(1_000);
        assert_eq!(tone.next(false), 0.0);
        assert_eq!(tone.gain, 0.0);

        for _ in 0..10 {
            let _ = tone.next(true);
        }
        assert!((tone.gain - 1.0).abs() < 1e-6);
    }

    #[test]
    fn tone_fades_out_over_ten_milliseconds() {
        let mut tone = ToneGenerator::new(1_000);
        for _ in 0..10 {
            let _ = tone.next(true);
        }
        assert!((tone.gain - 1.0).abs() < 1e-6);

        for _ in 0..10 {
            let _ = tone.next(false);
        }
        assert_eq!(tone.gain, 0.0);
        assert_eq!(tone.phase, 0.0);
        assert_eq!(tone.next(false), 0.0);
    }

    #[test]
    fn tone_amplitude_is_bounded() {
        let mut tone = ToneGenerator::new(48_000);
        let mut peak = 0.0_f32;
        for _ in 0..48_000 {
            peak = peak.max(tone.next(true).abs());
        }
        assert!(peak <= TONE_AMPLITUDE + 1e-6);
        assert!(peak > TONE_AMPLITUDE * 0.9);
    }

    #[test]
    fn tone_is_440_hz() {
        let tone = ToneGenerator::new(48_000);
        let expected = std::f32::consts::TAU * 440.0 / 48_000.0;
        assert!((tone.phase_step - expected).abs() < 1e-9);
    }
}
