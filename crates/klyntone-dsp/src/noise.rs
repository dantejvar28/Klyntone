//! Spectral-subtraction noise reduction.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;

/// Simple STFT spectral-subtraction denoiser.
///
/// The first portion of the input is used as the noise profile. The processor
/// works per channel and preserves the input length.
#[derive(Debug, Clone)]
pub struct NoiseReducer {
    sample_rate: u32,
    channels: usize,
    strength: f32,
    fft_size: usize,
    hop: usize,
    window: Vec<f32>,
    target_profile_frames: usize,
}

impl NoiseReducer {
    pub fn new(sample_rate: u32, channels: usize, strength: f32) -> Self {
        let fft_size = 1024;
        let hop = 256;
        let window: Vec<f32> = (0..fft_size)
            .map(|index| {
                let x = std::f32::consts::TAU * index as f32 / (fft_size - 1) as f32;
                0.5 - 0.5 * x.cos()
            })
            .collect();
        let target_profile_frames =
            ((sample_rate.max(1) as f32 * 0.5) / hop as f32).ceil() as usize;
        Self {
            sample_rate: sample_rate.max(1),
            channels: channels.max(1),
            strength: strength.clamp(0.5, 8.0),
            fft_size,
            hop,
            window,
            target_profile_frames,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn strength(&self) -> f32 {
        self.strength
    }

    /// Denoises interleaved audio. The profile is estimated from the first
    /// `min(0.5 s, 20%)` of the input.
    pub fn process(&self, samples: &mut [f32], channels: usize) {
        let channels = channels.max(1).min(self.channels.max(1));
        if channels == 0 || samples.is_empty() {
            return;
        }
        let frames = samples.len() / channels;
        if frames == 0 {
            return;
        }
        let mut channel_data = vec![0.0f32; frames];
        for channel in 0..channels {
            for frame in 0..frames {
                channel_data[frame] = samples[frame * channels + channel];
            }
            self.process_channel(&mut channel_data);
            for frame in 0..frames {
                samples[frame * channels + channel] = channel_data[frame];
            }
        }
    }

    fn process_channel(&self, input: &mut [f32]) {
        let fft_size = self.fft_size;
        let hop = self.hop;
        let frames = input.len();
        if frames < fft_size {
            return;
        }
        let padded_len = frames + fft_size + hop;
        let mut padded = vec![0.0f32; padded_len];
        padded[..frames].copy_from_slice(input);

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(fft_size);
        let ifft = planner.plan_fft_inverse(fft_size);
        let mut buffer = vec![Complex32::ZERO; fft_size];
        let mut magnitudes = vec![0.0f32; fft_size / 2 + 1];
        let mut profile = vec![0.0f32; fft_size / 2 + 1];
        let max_frame = (padded_len - fft_size) / hop + 1;
        let profile_frames = self
            .target_profile_frames
            .min(max_frame)
            .max(1)
            .min((frames / hop).max(1));
        let mut profile_count = 0usize;

        let mut output = vec![0.0f32; padded_len];
        let mut window_sum = vec![0.0f32; padded_len];

        for frame_index in 0..max_frame {
            let start = frame_index * hop;
            for index in 0..fft_size {
                buffer[index] = Complex32::new(padded[start + index] * self.window[index], 0.0);
            }
            fft.process(&mut buffer);
            for bin in 0..=fft_size / 2 {
                magnitudes[bin] = buffer[bin].norm();
            }

            if frame_index < profile_frames {
                for bin in 0..=fft_size / 2 {
                    profile[bin] += magnitudes[bin];
                }
                profile_count += 1;
            }

            if profile_count > 0 {
                for bin in 0..=fft_size / 2 {
                    let noise = (profile[bin] / profile_count as f32) * self.strength;
                    let magnitude = magnitudes[bin];
                    let gain = if magnitude > noise && magnitude > 1e-9 {
                        ((magnitude - noise) / magnitude).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    buffer[bin] *= gain;
                    if bin > 0 && bin < fft_size / 2 {
                        let mirror = fft_size - bin;
                        buffer[mirror] *= gain;
                    }
                }
            }

            ifft.process(&mut buffer);
            let scale = 1.0 / fft_size as f32;
            for index in 0..fft_size {
                let value = buffer[index].re * scale;
                output[start + index] += value * self.window[index];
                window_sum[start + index] += self.window[index] * self.window[index];
            }
        }

        for frame in 0..frames {
            let normalization = window_sum[frame].max(1e-6);
            input[frame] = output[frame] / normalization;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((*seed >> 8) as f32 / 16_777_216.0) * 2.0 - 1.0
    }

    #[test]
    fn reduces_noise_in_silence() {
        let sample_rate = 48_000;
        let mut seed = 7u32;
        let mut samples = Vec::new();
        // 0.5 s noise only, 0.5 s silence, 0.5 s sine + noise.
        for index in 0..sample_rate as usize * 3 / 2 {
            let n = noise(&mut seed) * 0.1;
            let signal = if index >= sample_rate as usize {
                (std::f32::consts::TAU * 440.0 * index as f32 / sample_rate as f32).sin() * 0.3
            } else {
                0.0
            };
            samples.push(n + signal);
            samples.push(n + signal);
        }
        let before = rms(&samples[sample_rate as usize..sample_rate as usize * 2]);
        let reducer = NoiseReducer::new(sample_rate, 2, 2.0);
        reducer.process(&mut samples, 2);
        let after = rms(&samples[sample_rate as usize..sample_rate as usize * 2]);
        assert!(after < before * 0.6, "before={before}, after={after}");
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
    }

    #[test]
    fn preserves_length() {
        let mut samples = vec![0.1f32; 48_000 * 2];
        let reducer = NoiseReducer::new(48_000, 2, 2.0);
        reducer.process(&mut samples, 2);
        assert_eq!(samples.len(), 48_000 * 2);
        assert!(samples.iter().all(|sample| sample.is_finite()));
    }
}
