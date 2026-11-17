#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.max(1e-12).log10()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeCurve {
    Linear,
    EqualPower,
}

impl FadeCurve {
    #[inline]
    fn gain(self, position: f32) -> f32 {
        let position = position.clamp(0.0, 1.0);
        match self {
            Self::Linear => position,
            Self::EqualPower => (position * std::f32::consts::FRAC_PI_2).sin(),
        }
    }
}

pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |acc, s| acc.max(s.abs()))
}

pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

pub fn amplify(samples: &mut [f32], gain_db: f32) {
    let gain = db_to_gain(gain_db);
    for sample in samples {
        *sample *= gain;
    }
}

/// Normalizes the peak to `target_db` and returns the applied gain in dB.
pub fn normalize(samples: &mut [f32], target_db: f32) -> f32 {
    let peak = peak(samples);
    if peak <= 1e-12 {
        return 0.0;
    }
    let gain = db_to_gain(target_db) / peak;
    for sample in samples {
        *sample *= gain;
    }
    gain_to_db(gain)
}

fn apply_fade(
    samples: &mut [f32],
    channels: usize,
    frame_count: usize,
    curve: FadeCurve,
    fade_in: bool,
) {
    let channels = channels.max(1);
    let frame_count = frame_count.min(samples.len() / channels);
    if frame_count == 0 {
        return;
    }
    let total_frames = samples.len() / channels;
    for frame in 0..frame_count.min(total_frames) {
        let position = if fade_in {
            (frame + 1) as f32 / frame_count as f32
        } else {
            (frame_count - frame) as f32 / frame_count as f32
        };
        let gain = curve.gain(position);
        let base = if fade_in {
            frame * channels
        } else {
            (total_frames - frame_count + frame) * channels
        };
        for channel in 0..channels {
            if let Some(sample) = samples.get_mut(base + channel) {
                *sample *= gain;
            }
        }
    }
}

/// Applies a fade-in to the first `frames` frames of interleaved audio.
pub fn apply_fade_in(samples: &mut [f32], channels: usize, frames: usize, curve: FadeCurve) {
    apply_fade(samples, channels, frames, curve, true);
}

/// Applies a fade-out to the last `frames` frames of interleaved audio.
pub fn apply_fade_out(samples: &mut [f32], channels: usize, frames: usize, curve: FadeCurve) {
    apply_fade(samples, channels, frames, curve, false);
}

/// Reverses the order of frames while keeping channel interleaving intact.
pub fn reverse_frames(samples: &mut [f32], channels: usize) {
    let channels = channels.max(1);
    let frames = samples.len() / channels;
    for frame in 0..frames / 2 {
        let other = frames - 1 - frame;
        for channel in 0..channels {
            samples.swap(frame * channels + channel, other * channels + channel);
        }
    }
}

/// Replaces isolated click-like samples with the average of their neighbours.
///
/// `threshold` is an absolute deviation (0..1.5). A value around `0.5` catches
/// digital clicks without touching normal transients.
pub fn declick(samples: &mut [f32], channels: usize, threshold: f32) {
    let channels = channels.max(1);
    if samples.len() < channels * 3 {
        return;
    }
    let threshold = threshold.clamp(0.01, 1.5);
    for channel in 0..channels {
        let mut previous = samples[channel];
        for frame in 1..(samples.len() / channels).saturating_sub(1) {
            let index = frame * channels + channel;
            let next = samples[index + channels];
            let expected = (previous + next) * 0.5;
            let value = samples[index];
            if (value - expected).abs() > threshold {
                samples[index] = expected;
            }
            previous = samples[index];
        }
    }
}

/// Removes hum at `base_hz` and its first five harmonics using narrow notches.
pub fn dehum(samples: &mut [f32], channels: usize, sample_rate: f32, base_hz: f32) {
    let channels = channels.max(1);
    let base = base_hz.clamp(20.0, 1000.0);
    let mut filters: Vec<Vec<crate::biquad::Biquad>> = (0..channels)
        .map(|_| {
            (1..=6)
                .filter_map(|harmonic| {
                    let frequency = base * harmonic as f32;
                    (frequency < sample_rate * 0.45).then(|| {
                        crate::biquad::Biquad::with_params(
                            crate::biquad::FilterKind::Notch,
                            sample_rate,
                            frequency,
                            30.0,
                            0.0,
                        )
                    })
                })
                .collect()
        })
        .collect();

    for frame in samples.chunks_exact_mut(channels) {
        for (channel, sample) in frame.iter_mut().enumerate() {
            let mut value = *sample;
            for filter in &mut filters[channel] {
                value = filter.process(value);
            }
            *sample = value;
        }
    }
}

pub fn invert(samples: &mut [f32]) {
    for sample in samples {
        *sample = -*sample;
    }
}

/// Removes the DC offset by subtracting the mean of each channel.
pub fn remove_dc_offset(samples: &mut [f32], channels: usize) {
    let channels = channels.max(1);
    let frames = samples.len() / channels;
    if frames == 0 {
        return;
    }
    let mut means = vec![0.0f64; channels];
    for frame in 0..frames {
        for channel in 0..channels {
            means[channel] += samples[frame * channels + channel] as f64;
        }
    }
    for mean in &mut means {
        *mean /= frames as f64;
    }
    for frame in 0..frames {
        for channel in 0..channels {
            samples[frame * channels + channel] -= means[channel] as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_peaks_at_target() {
        let mut samples = vec![0.1, -0.2, 0.05, -0.1];
        normalize(&mut samples, -6.0);
        let peak = peak(&samples);
        assert!((peak - db_to_gain(-6.0)).abs() < 1e-5);
    }

    #[test]
    fn fade_in_starts_at_zero_and_ends_at_unity() {
        let mut samples = vec![1.0f32; 4];
        apply_fade_in(&mut samples, 1, 4, FadeCurve::Linear);
        assert_eq!(samples[0], 0.25);
        assert_eq!(samples[3], 1.0);
    }

    #[test]
    fn fade_out_ends_low() {
        let mut samples = vec![1.0f32; 4];
        apply_fade_out(&mut samples, 1, 4, FadeCurve::Linear);
        assert_eq!(samples[0], 1.0);
        assert_eq!(samples[3], 0.25);
    }

    #[test]
    fn reverse_preserves_channels() {
        let mut samples = vec![1.0, 10.0, 2.0, 20.0, 3.0, 30.0];
        reverse_frames(&mut samples, 2);
        assert_eq!(samples, vec![3.0, 30.0, 2.0, 20.0, 1.0, 10.0]);
    }

    #[test]
    fn declick_reduces_spike() {
        let mut samples = vec![0.1f32; 100];
        samples[50] = 1.0;
        declick(&mut samples, 1, 0.5);
        assert!((samples[50] - 0.1).abs() < 1e-6);
    }

    #[test]
    fn dehum_rejects_fundamental_and_keeps_audio() {
        let sample_rate = 48_000.0;
        let hum: Vec<f32> = (0..48_000)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 50.0 * i as f32 / sample_rate).sin())
            .collect();
        let audio: Vec<f32> = (0..48_000)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sample_rate).sin())
            .collect();
        let hum_before = rms(&hum);
        let audio_before = rms(&audio);
        let mut hum = hum;
        let mut audio = audio;
        dehum(&mut hum, 1, sample_rate, 50.0);
        dehum(&mut audio, 1, sample_rate, 50.0);
        assert!(rms(&hum[24_000..]) < hum_before * 0.2);
        assert!(rms(&audio[24_000..]) > audio_before * 0.9);
    }

    #[test]
    fn dc_offset_is_removed() {
        let mut samples = vec![0.5, -0.5, 1.5, 0.5, 0.5, -0.5];
        remove_dc_offset(&mut samples, 2);
        let left_mean: f32 = (samples[0] + samples[2] + samples[4]) / 3.0;
        let right_mean: f32 = (samples[1] + samples[3] + samples[5]) / 3.0;
        assert!(left_mean.abs() < 1e-6);
        assert!(right_mean.abs() < 1e-6);
    }
}
