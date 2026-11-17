#![allow(clippy::chunks_exact_to_as_chunks)]

use crate::biquad::{Biquad, BiquadCoefficients, FilterKind};

#[derive(Debug, Clone, Copy)]
pub struct EqBand {
    pub kind: FilterKind,
    pub frequency: f32,
    pub q: f32,
    pub gain_db: f32,
    pub enabled: bool,
}

impl EqBand {
    pub fn new(kind: FilterKind, frequency: f32, q: f32, gain_db: f32) -> Self {
        Self {
            kind,
            frequency,
            q,
            gain_db,
            enabled: true,
        }
    }

    pub fn peaking(frequency: f32, q: f32, gain_db: f32) -> Self {
        Self::new(FilterKind::Peak, frequency, q, gain_db)
    }
}

/// A serial chain of biquad filters applied per channel.
#[derive(Debug, Clone)]
pub struct ParametricEq {
    sample_rate: f32,
    channels: usize,
    bands: Vec<EqBand>,
    filters: Vec<Vec<Biquad>>,
}

impl ParametricEq {
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let channels = channels.max(1);
        Self {
            sample_rate: sample_rate.max(1.0),
            channels,
            bands: Vec::new(),
            filters: vec![Vec::new(); channels],
        }
    }

    pub fn with_default_bands(sample_rate: f32, channels: usize) -> Self {
        let mut eq = Self::new(sample_rate, channels);
        eq.set_bands(vec![
            EqBand::new(FilterKind::LowShelf, 80.0, 0.707, 0.0),
            EqBand::peaking(250.0, 1.0, 0.0),
            EqBand::peaking(1_000.0, 1.0, 0.0),
            EqBand::peaking(4_000.0, 1.0, 0.0),
            EqBand::new(FilterKind::HighShelf, 12_000.0, 0.707, 0.0),
        ]);
        eq
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn bands(&self) -> &[EqBand] {
        &self.bands
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.rebuild();
    }

    pub fn set_bands(&mut self, bands: Vec<EqBand>) {
        self.bands = bands;
        self.rebuild();
    }

    pub fn set_band(&mut self, index: usize, band: EqBand) {
        if let Some(slot) = self.bands.get_mut(index) {
            *slot = band;
            self.rebuild();
        }
    }

    pub fn reset(&mut self) {
        for channel in &mut self.filters {
            for filter in channel {
                filter.reset();
            }
        }
    }

    fn rebuild(&mut self) {
        let channels = self.channels.max(1);
        let mut filters = vec![Vec::with_capacity(self.bands.len()); channels];
        for band in &self.bands {
            if !band.enabled {
                continue;
            }
            let coeffs = BiquadCoefficients::new(
                band.kind,
                self.sample_rate,
                band.frequency,
                band.q,
                band.gain_db,
            );
            for channel in &mut filters {
                channel.push(Biquad::new(coeffs));
            }
        }
        self.filters = filters;
    }

    pub fn process_interleaved(&mut self, buffer: &mut [f32]) {
        let channels = self.channels.max(1);
        for frame in buffer.chunks_exact_mut(channels) {
            for (channel_index, sample) in frame.iter_mut().enumerate() {
                let filters = &mut self.filters[channel_index];
                let mut value = *sample;
                for filter in filters {
                    value = filter.process(value);
                }
                *sample = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn flat_eq_is_transparent() {
        let mut eq = ParametricEq::with_default_bands(48_000.0, 2);
        let mut buffer = vec![0.0; 8_192];
        for frame in buffer.chunks_exact_mut(2) {
            frame[0] = 0.25;
            frame[1] = -0.25;
        }
        let original = buffer.clone();
        eq.process_interleaved(&mut buffer);
        for (a, b) in original.iter().zip(buffer.iter()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn boost_changes_level() {
        let sample_rate = 48_000.0;
        let mut eq = ParametricEq::new(sample_rate, 1);
        eq.set_bands(vec![EqBand::peaking(1_000.0, 1.0, 9.0)]);
        let mut buffer: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * PI * 1_000.0 * i as f32 / sample_rate).sin())
            .collect();
        eq.process_interleaved(&mut buffer);
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        assert!(rms(&buffer[4_800..]) > 1.5);
    }
}
