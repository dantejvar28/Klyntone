use rayon::prelude::*;

/// Peak min/max values for one resolution level of a [`PeakPyramid`].
///
/// `samples_per_bucket` is measured in mono sample frames (not interleaved
/// samples or bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct PeakLevel {
    pub samples_per_bucket: usize,
    /// `(min, max)` per bucket, where both values are from the mono mixdown.
    pub peaks: Vec<(f32, f32)>,
}

/// Multi-resolution peak data suitable for waveform rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct PeakPyramid {
    pub levels: Vec<PeakLevel>,
}

/// Bucket sizes used by [`compute_peaks`], in mono sample frames.
pub const PEAK_BUCKET_SIZES: [usize; 3] = [256, 1024, 4096];

/// Computes a three-level peak pyramid from interleaved `f32` samples.
///
/// Each bucket stores the minimum and maximum of the mono mixdown
/// `(L + R + ...) / channels`, so a silent stream produces `(0.0, 0.0)`
/// buckets. The work is parallelised across buckets with rayon.
pub fn compute_peaks(samples: &[f32], channels: u16) -> PeakPyramid {
    let channels = usize::from(channels.max(1));
    let frames = samples.len() / channels;

    let levels = PEAK_BUCKET_SIZES
        .into_iter()
        .map(|samples_per_bucket| {
            if frames == 0 {
                return PeakLevel {
                    samples_per_bucket,
                    peaks: Vec::new(),
                };
            }

            let chunk_len = samples_per_bucket * channels;
            let peaks = samples
                .par_chunks(chunk_len)
                .map(|chunk| bucket_peak(chunk, channels))
                .collect();

            PeakLevel {
                samples_per_bucket,
                peaks,
            }
        })
        .collect();

    PeakPyramid { levels }
}

fn bucket_peak(chunk: &[f32], channels: usize) -> (f32, f32) {
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;

    if channels == 1 {
        for &sample in chunk {
            min = min.min(sample);
            max = max.max(sample);
        }
    } else {
        let scale = 1.0 / channels as f32;
        for frame in chunk.chunks_exact(channels) {
            let mono = frame.iter().copied().sum::<f32>() * scale;
            min = min.min(mono);
            max = max.max(mono);
        }
    }

    if min.is_finite() && max.is_finite() {
        (min, max)
    } else {
        (0.0, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_mono_min_max() {
        let samples = [0.5, -0.25, 1.0, -1.0, 0.0, 0.25];
        let pyramid = compute_peaks(&samples, 1);

        assert_eq!(pyramid.levels.len(), PEAK_BUCKET_SIZES.len());
        assert_eq!(pyramid.levels[0].peaks, vec![(-1.0, 1.0)]);
        assert_eq!(pyramid.levels[1].peaks, vec![(-1.0, 1.0)]);
        assert_eq!(pyramid.levels[2].peaks, vec![(-1.0, 1.0)]);
    }

    #[test]
    fn buckets_stereo_are_mono_summed() {
        // Two frames: (1.0, 1.0) -> 1.0 and (-0.5, -1.0) -> -0.75.
        let samples = [1.0, 1.0, -0.5, -1.0];
        let pyramid = compute_peaks(&samples, 2);

        assert_eq!(pyramid.levels[0].peaks, vec![(-0.75, 1.0)]);
    }

    #[test]
    fn empty_input_yields_empty_levels() {
        let pyramid = compute_peaks(&[], 2);
        assert_eq!(pyramid.levels.len(), PEAK_BUCKET_SIZES.len());
        assert!(pyramid.levels.iter().all(|level| level.peaks.is_empty()));

        let pyramid = compute_peaks(&[0.0, 0.0], 0);
        // A zero channel count is treated as mono rather than dividing by zero.
        assert_eq!(pyramid.levels[0].peaks, vec![(0.0, 0.0)]);
    }

    #[test]
    fn splits_into_multiple_buckets() {
        let frames = PEAK_BUCKET_SIZES[0] * 2 + 17;
        let samples: Vec<f32> = (0..frames).map(|index| index as f32).collect();
        let pyramid = compute_peaks(&samples, 1);

        assert_eq!(pyramid.levels[0].peaks.len(), 3);
        assert_eq!(pyramid.levels[0].peaks[0], (0.0, 255.0));
        assert_eq!(pyramid.levels[0].peaks[1], (256.0, 511.0));
        assert_eq!(pyramid.levels[0].peaks[2], (512.0, 528.0));
    }
}
