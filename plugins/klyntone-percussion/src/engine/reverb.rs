//! Trailer Space stereo algorithmic Hall / Canyon reverb.
//!
//! All delay lines are preallocated in `prepare()`, so `process()` performs
//! zero heap allocations. Includes pre-delay (`PRE`), size/feedback (`SIZE`),
//! wet high-pass filter (`LOW CUT`) to keep sub-bass clean, and wet send mix
//! (`HALL`).

use klyntone_synth_core::{OnePole, SvfMode, TptSvf, flush_denormal};

const MAX_PREDELAY_MS: f32 = 125.0;

// Canyon/Hall prime base delays at 44.1 kHz.
const COMB_DELAYS: [usize; 6] = [1557, 1617, 1733, 1889, 2053, 2267];
const ALLPASS_DELAYS: [usize; 3] = [225, 341, 441];
const STEREO_SPREAD: usize = 29;

struct Comb {
    buffer: Vec<f32>,
    index: usize,
    filter_store: f32,
}

impl Comb {
    fn new(length: usize) -> Self {
        Self {
            buffer: vec![0.0; length.max(1)],
            index: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let output = self.buffer[self.index];
        self.filter_store = flush_denormal(output * (1.0 - damp) + self.filter_store * damp);
        self.buffer[self.index] = flush_denormal(input + self.filter_store * feedback);
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
        output
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
        self.filter_store = 0.0;
    }
}

struct Allpass {
    buffer: Vec<f32>,
    index: usize,
    feedback: f32,
}

impl Allpass {
    fn new(length: usize, feedback: f32) -> Self {
        Self {
            buffer: vec![0.0; length.max(1)],
            index: 0,
            feedback,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buffer[self.index];
        let output = -input + buffered;
        self.buffer[self.index] = flush_denormal(input + buffered * self.feedback);
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
        output
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
    }
}

struct DelayLine {
    buffer: Vec<f32>,
    write_idx: usize,
}

impl DelayLine {
    fn new(max_samples: usize) -> Self {
        Self {
            buffer: vec![0.0; max_samples.max(2)],
            write_idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, delay_samples: f32) -> f32 {
        let len = self.buffer.len();
        self.buffer[self.write_idx] = input;

        let clamped_delay = delay_samples.clamp(0.0, (len - 2) as f32);
        let d_floor = clamped_delay.floor() as usize;
        let frac = clamped_delay - d_floor as f32;
        let idx0 = (self.write_idx + len - d_floor) % len;
        let idx1 = (idx0 + len - 1) % len;

        let out = self.buffer[idx0] * (1.0 - frac) + self.buffer[idx1] * frac;

        self.write_idx += 1;
        if self.write_idx >= len {
            self.write_idx = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write_idx = 0;
    }
}

/// Stereo algorithmic canyon/hall reverb for the master bus.
pub struct TrailerSpace {
    sample_rate: f32,
    predelay_l: DelayLine,
    predelay_r: DelayLine,
    predelay_smoother: OnePole,
    combs_l: Vec<Comb>,
    combs_r: Vec<Comb>,
    allpass_l: Vec<Allpass>,
    allpass_r: Vec<Allpass>,
    lowcut_l: TptSvf,
    lowcut_r: TptSvf,
}

impl TrailerSpace {
    /// Creates a reverb configured for `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        let sr = sanitize_rate(sample_rate);
        let rate_scale = sr / 44_100.0;
        let predelay_samples = ((MAX_PREDELAY_MS * 0.001 * sr).ceil() as usize).max(4);
        let scaled = |base: usize, spread: usize| -> usize {
            ((base as f32 * rate_scale).round() as usize + spread).max(1)
        };

        Self {
            sample_rate: sr,
            predelay_l: DelayLine::new(predelay_samples),
            predelay_r: DelayLine::new(predelay_samples),
            predelay_smoother: OnePole::from_time_ms(20.0, 28.0, sr),
            combs_l: COMB_DELAYS
                .iter()
                .map(|&d| Comb::new(scaled(d, 0)))
                .collect(),
            combs_r: COMB_DELAYS
                .iter()
                .map(|&d| Comb::new(scaled(d, STEREO_SPREAD)))
                .collect(),
            allpass_l: ALLPASS_DELAYS
                .iter()
                .map(|&d| Allpass::new(scaled(d, 0), 0.5))
                .collect(),
            allpass_r: ALLPASS_DELAYS
                .iter()
                .map(|&d| Allpass::new(scaled(d, STEREO_SPREAD), 0.5))
                .collect(),
            lowcut_l: TptSvf::default(),
            lowcut_r: TptSvf::default(),
        }
    }

    /// Rebuilds delay lines when the host sample rate changes.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sanitize_rate(sample_rate);
        if (sr - self.sample_rate).abs() > 0.5 {
            *self = Self::new(sr);
        }
    }

    /// Clears all reverb delay lines and filters.
    pub fn clear(&mut self) {
        self.predelay_l.clear();
        self.predelay_r.clear();
        for c in self.combs_l.iter_mut().chain(self.combs_r.iter_mut()) {
            c.clear();
        }
        for a in self.allpass_l.iter_mut().chain(self.allpass_r.iter_mut()) {
            a.clear();
        }
        self.lowcut_l.reset();
        self.lowcut_r.reset();
    }

    /// Processes one stereo frame through Trailer Space.
    #[inline]
    pub fn process(
        &mut self,
        dry_l: f32,
        dry_r: f32,
        size: f32,
        predelay_ms: f32,
        mix: f32,
        lowcut_hz: f32,
    ) -> (f32, f32) {
        let mix = if mix.is_finite() {
            mix.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if mix <= 1e-6 {
            return (dry_l, dry_r);
        }

        let size = if size.is_finite() {
            size.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let target_pre = if predelay_ms.is_finite() {
            predelay_ms.clamp(0.0, 120.0)
        } else {
            0.0
        };
        let smoothed_pre_ms = self.predelay_smoother.process(target_pre);
        let delay_samples = smoothed_pre_ms * 0.001 * self.sample_rate;

        // Cross-coupled stereo input feed so mono sources bloom wide in the canyon.
        let feed_l = dry_l * 0.72 + dry_r * 0.28;
        let feed_r = dry_r * 0.72 + dry_l * 0.28;

        let pre_l = self.predelay_l.process(feed_l, delay_samples);
        let pre_r = self.predelay_r.process(feed_r, delay_samples);

        // Feedback scales from tight room (0.50) to massive 5s+ canyon/cathedral (0.955).
        let feedback = 0.50 + size * 0.455;
        let damp = 0.48 - size * 0.36;

        let mut wet_l = 0.0f32;
        for comb in &mut self.combs_l {
            wet_l += comb.process(pre_l, feedback, damp);
        }
        wet_l /= self.combs_l.len() as f32;
        for ap in &mut self.allpass_l {
            wet_l = ap.process(wet_l);
        }

        let mut wet_r = 0.0f32;
        for comb in &mut self.combs_r {
            wet_r += comb.process(pre_r, feedback, damp);
        }
        wet_r /= self.combs_r.len() as f32;
        for ap in &mut self.allpass_r {
            wet_r = ap.process(wet_r);
        }

        // High-pass filter the wet return to prevent sub-boom muddiness.
        let lowcut = if lowcut_hz.is_finite() {
            lowcut_hz.clamp(20.0, 500.0)
        } else {
            110.0
        };
        let wet_l =
            self.lowcut_l
                .process(wet_l, lowcut, 0.707, self.sample_rate, SvfMode::HighPass);
        let wet_r =
            self.lowcut_r
                .process(wet_r, lowcut, 0.707, self.sample_rate, SvfMode::HighPass);

        let dry_scale = 1.0 - 0.35 * (mix - 0.5).max(0.0);
        let wet_scale = mix * (0.45 + size * 1.00);
        let out_l = dry_l * dry_scale + sanitize(wet_l * wet_scale);
        let out_r = dry_r * dry_scale + sanitize(wet_r * wet_scale);
        (out_l, out_r)
    }
}

#[inline]
fn sanitize_rate(rate: f32) -> f32 {
    if rate.is_finite() && rate > 0.0 {
        rate
    } else {
        48_000.0
    }
}

#[inline]
fn sanitize(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}
