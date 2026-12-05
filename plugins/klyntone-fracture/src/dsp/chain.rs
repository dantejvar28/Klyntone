//! Post chain: DC block, drive, tone, 3-band EQ, chorus, FDN reverb, M/S
//! width, limiter and master gain.
//!
//! The stage order is the one frozen in architecture §6.8 / DSP spec §8.1:
//!
//! ```text
//! in → DC block → Drive → Tone tilt → EQ → Chorus → Reverb → Width → Limiter
//!    → Master → clamp
//! ```
//!
//! All delay/reverb buffers are reserved in [`Chain::prepare`]. [`Chain::process`]
//! performs no allocation, takes no locks and flushes denormals. Parameter
//! changes that need trigonometry (EQ, delay lengths, damping) are resolved in
//! [`Chain::set_params`], never per sample.

use core::f32::consts::{LN_2, PI};

use crate::dsp::flush_denormal;
use crate::params::{AdvParams, ChainParams, FractureParams, MainParams};

/// Reverb/chorus tail is considered audible above this linear level (-90 dBFS).
const TAIL_THRESHOLD: f32 = 3.16e-5;

const CHORUS_BASE_MS: f32 = 12.0;
const CHORUS_DEPTH_MS: f32 = 7.0;

const FDN_BASES_MS: [f32; 8] = [29.7, 37.1, 41.1, 43.7, 53.3, 59.9, 67.7, 73.1];
const FDN_MAX_FACTOR: f32 = 2.45;
const ALLPASS_MS: [f32; 4] = [5.0, 11.0, 17.0, 23.0];
const PREDELAY_MAX_S: f32 = 0.2;

const GATED_DECAY_S: f32 = 0.4;
const GATE_HOLD_S: f32 = 0.080;
const GATE_RELEASE_S: f32 = 0.030;

#[inline]
fn sanitize(value: f32) -> f32 {
    if value.is_finite() {
        flush_denormal(value)
    } else {
        0.0
    }
}

#[inline]
fn db_to_gain(db: f32) -> f32 {
    if db.is_finite() {
        10.0_f32.powf(db / 20.0)
    } else {
        0.0
    }
}

/// Const-friendly one-pole control smoother.
#[derive(Clone, Copy, Debug, Default)]
struct Smoother {
    value: f32,
    coeff: f32,
}

impl Smoother {
    const fn new() -> Self {
        Self {
            value: 0.0,
            coeff: 0.0,
        }
    }

    fn set_time_ms(&mut self, time_ms: f32, sample_rate: f32) {
        if !time_ms.is_finite() || !sample_rate.is_finite() || sample_rate <= 0.0 {
            self.coeff = 1.0;
            return;
        }
        let seconds = time_ms.max(0.0) * 0.001;
        self.coeff = if seconds <= 0.0 {
            1.0
        } else {
            (1.0 - (-1.0 / (seconds * sample_rate)).exp()).clamp(0.0, 1.0)
        };
    }

    fn reset(&mut self, value: f32) {
        self.value = sanitize(value);
    }

    #[inline]
    fn process(&mut self, target: f32) -> f32 {
        let target = sanitize(target);
        self.value += self.coeff * (target - self.value);
        if self.value.is_finite() {
            flush_denormal(self.value)
        } else {
            self.value = 0.0;
            0.0
        }
    }
}

/// Global 5 Hz DC blocker with a bypass crossfade.
#[derive(Clone, Copy, Debug, Default)]
struct DcBlock {
    x1: [f32; 2],
    y1: [f32; 2],
    r: f32,
}

impl DcBlock {
    const fn new() -> Self {
        Self {
            x1: [0.0; 2],
            y1: [0.0; 2],
            r: 0.0,
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        let r = 1.0 - 2.0 * PI * 5.0 / sample_rate;
        self.r = r.clamp(0.0, 0.999_99);
    }

    fn reset(&mut self) {
        self.x1 = [0.0; 2];
        self.y1 = [0.0; 2];
    }

    #[inline]
    fn process(&mut self, left: f32, right: f32, mix: f32) -> (f32, f32) {
        let out_l = left - self.x1[0] + self.r * self.y1[0];
        let out_r = right - self.x1[1] + self.r * self.y1[1];
        self.x1 = [left, right];
        self.y1 = [sanitize(out_l), sanitize(out_r)];
        let wet_l = sanitize(out_l);
        let wet_r = sanitize(out_r);
        (
            sanitize(left + (wet_l - left) * mix),
            sanitize(right + (wet_r - right) * mix),
        )
    }
}

/// First-order antiderivative of `tanh(x)`, used by the ADAA drive stage.
#[inline]
fn ln_cosh(x: f32) -> f32 {
    let a = x.abs();
    a + (-2.0 * a).exp().ln_1p() - LN_2
}

/// ADAA `tanh` saturator with pre-gain and `/sqrt(pre)` makeup.
#[derive(Clone, Copy, Debug, Default)]
struct Drive {
    pre: f32,
    inv_sqrt_pre: f32,
    prev: [f32; 2],
}

impl Drive {
    const fn new() -> Self {
        Self {
            pre: 1.0,
            inv_sqrt_pre: 1.0,
            prev: [0.0; 2],
        }
    }

    fn reset(&mut self) {
        self.prev = [0.0; 2];
    }

    fn set_drive(&mut self, drive: f32) {
        let drive = if drive.is_finite() {
            drive.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.pre = db_to_gain(24.0 * drive).max(1.0e-6);
        self.inv_sqrt_pre = 1.0 / self.pre.sqrt();
    }

    #[inline]
    fn process(&mut self, input: f32, channel: usize) -> f32 {
        let x = sanitize(input * self.pre);
        let prev = self.prev[channel];
        let delta = x - prev;
        let shaped = if delta.abs() > 1.0e-5 {
            (ln_cosh(x) - ln_cosh(prev)) / delta
        } else {
            (0.5 * (x + prev)).tanh()
        };
        self.prev[channel] = x;
        sanitize(shaped * self.inv_sqrt_pre)
    }
}

/// Split-band tone tilt around 700 Hz.
#[derive(Clone, Copy, Debug, Default)]
struct ToneTilt {
    coeff: f32,
    lp: [f32; 2],
    low_gain: f32,
    high_gain: f32,
}

impl ToneTilt {
    const fn new() -> Self {
        Self {
            coeff: 0.0,
            lp: [0.0; 2],
            low_gain: 1.0,
            high_gain: 1.0,
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        self.coeff = (1.0 - (-2.0 * PI * 700.0 / sample_rate).exp()).clamp(0.0, 1.0);
    }

    fn reset(&mut self) {
        self.lp = [0.0; 2];
    }

    fn set_tone(&mut self, tone: f32) {
        let tone = if tone.is_finite() {
            tone.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        self.low_gain = db_to_gain(-6.0 * tone);
        self.high_gain = db_to_gain(6.0 * tone);
    }

    #[inline]
    fn process(&mut self, input: f32, channel: usize) -> f32 {
        self.lp[channel] += self.coeff * (input - self.lp[channel]);
        let low = sanitize(self.lp[channel]);
        let high = input - low;
        sanitize(low * self.low_gain + high * self.high_gain)
    }
}

/// Stereo biquad in transposed direct form II.
#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl Biquad {
    const fn new() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    fn reset(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }

    fn set_low_shelf(&mut self, sample_rate: f32, freq: f32, gain_db: f32, q: f32) {
        let (b0, b1, b2, a0, a1, a2) = shelf_coeffs(sample_rate, freq, gain_db, q, false);
        self.assign(b0, b1, b2, a0, a1, a2);
    }

    fn set_high_shelf(&mut self, sample_rate: f32, freq: f32, gain_db: f32, q: f32) {
        let (b0, b1, b2, a0, a1, a2) = shelf_coeffs(sample_rate, freq, gain_db, q, true);
        self.assign(b0, b1, b2, a0, a1, a2);
    }

    fn set_peak(&mut self, sample_rate: f32, freq: f32, gain_db: f32, q: f32) {
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.01));
        let a = db_to_gain(gain_db / 2.0);
        let a0 = 1.0 + alpha / a.max(1.0e-6);
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a.max(1.0e-6);
        self.assign(b0, b1, b2, a0, a1, a2);
    }

    fn assign(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        if a0.abs() <= f32::EPSILON || !a0.is_finite() {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let inv = 1.0 / a0;
        self.b0 = b0 * inv;
        self.b1 = b1 * inv;
        self.b2 = b2 * inv;
        self.a1 = a1 * inv;
        self.a2 = a2 * inv;
    }

    #[inline]
    fn process_stereo(&mut self, left: f32, right: f32) -> (f32, f32) {
        let y_l = self.b0 * left + self.z1_l;
        self.z1_l = self.b1 * left - self.a1 * y_l + self.z2_l;
        self.z2_l = self.b2 * left - self.a2 * y_l;
        let y_r = self.b0 * right + self.z1_r;
        self.z1_r = self.b1 * right - self.a1 * y_r + self.z2_r;
        self.z2_r = self.b2 * right - self.a2 * y_r;
        if !y_l.is_finite() || !y_r.is_finite() {
            self.reset();
            (0.0, 0.0)
        } else {
            (flush_denormal(y_l), flush_denormal(y_r))
        }
    }
}

fn shelf_coeffs(
    sample_rate: f32,
    freq: f32,
    gain_db: f32,
    q: f32,
    high: bool,
) -> (f32, f32, f32, f32, f32, f32) {
    let a = db_to_gain(gain_db / 2.0);
    let w0 = 2.0 * PI * (freq / sample_rate).clamp(1.0e-6, 0.499);
    let cos_w0 = w0.cos();
    let alpha = w0.sin() / (2.0 * q.max(0.01));
    let sqrt_a = a.max(1.0e-6).sqrt();
    let two_sqrt_a_alpha = 2.0 * sqrt_a * alpha;
    if high {
        (
            a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
            a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
            (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
            2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
            (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
        )
    } else {
        (
            a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
            a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
            (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
            (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
        )
    }
}

/// Three-band EQ with cached coefficients (only recomputed on parameter or
/// sample-rate change).
#[derive(Clone, Copy, Debug)]
struct Eq {
    low: Biquad,
    mid: Biquad,
    high: Biquad,
    cached: [f32; 3],
    requested: [f32; 3],
    sample_rate: f32,
}

impl Eq {
    const fn new() -> Self {
        Self {
            low: Biquad::new(),
            mid: Biquad::new(),
            high: Biquad::new(),
            cached: [f32::NAN; 3],
            requested: [0.0; 3],
            sample_rate: 0.0,
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let requested = self.requested;
        self.cached = [f32::NAN; 3];
        self.apply(requested);
    }

    fn reset(&mut self) {
        self.low.reset();
        self.mid.reset();
        self.high.reset();
    }

    fn set(&mut self, low_db: f32, mid_db: f32, high_db: f32) {
        let values = [
            if low_db.is_finite() {
                low_db.clamp(-12.0, 12.0)
            } else {
                0.0
            },
            if mid_db.is_finite() {
                mid_db.clamp(-12.0, 12.0)
            } else {
                0.0
            },
            if high_db.is_finite() {
                high_db.clamp(-12.0, 12.0)
            } else {
                0.0
            },
        ];
        if self.cached[0].to_bits() == values[0].to_bits()
            && self.cached[1].to_bits() == values[1].to_bits()
            && self.cached[2].to_bits() == values[2].to_bits()
        {
            return;
        }
        self.requested = values;
        self.apply(values);
    }

    fn apply(&mut self, values: [f32; 3]) {
        if !self.sample_rate.is_finite() || self.sample_rate <= 0.0 {
            return;
        }
        self.cached = values;
        self.low
            .set_low_shelf(self.sample_rate, 120.0, values[0], 0.707);
        self.mid.set_peak(self.sample_rate, 1_000.0, values[1], 0.9);
        self.high
            .set_high_shelf(self.sample_rate, 8_000.0, values[2], 0.707);
    }

    #[inline]
    fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let (l, r) = self.low.process_stereo(left, right);
        let (l, r) = self.mid.process_stereo(l, r);
        self.high.process_stereo(l, r)
    }
}

/// Stereo chorus: two modulated taps per channel in quadrature.
#[derive(Clone, Debug)]
struct Chorus {
    sample_rate: f32,
    buffer_l: Vec<f32>,
    buffer_r: Vec<f32>,
    write: usize,
    phase: f32,
    rate: f32,
    depth: f32,
    depth_samples: f32,
    base_samples: f32,
    target_mix: f32,
    mix: Smoother,
}

impl Chorus {
    const fn new() -> Self {
        Self {
            sample_rate: 0.0,
            buffer_l: Vec::new(),
            buffer_r: Vec::new(),
            write: 0,
            phase: 0.0,
            rate: 0.0,
            depth: 0.0,
            depth_samples: 0.0,
            base_samples: 0.0,
            target_mix: 0.0,
            mix: Smoother::new(),
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let max_ms = CHORUS_BASE_MS + CHORUS_DEPTH_MS + 2.0;
        let len = ((max_ms * 0.001 * sample_rate).ceil() as usize).max(8) + 4;
        self.buffer_l.clear();
        self.buffer_r.clear();
        self.buffer_l.resize(len, 0.0);
        self.buffer_r.resize(len, 0.0);
        self.depth_samples = CHORUS_DEPTH_MS * self.depth * 0.001 * sample_rate;
        self.base_samples = CHORUS_BASE_MS * 0.001 * sample_rate;
        self.mix.set_time_ms(15.0, sample_rate);
        self.reset();
    }

    fn reset(&mut self) {
        self.buffer_l.fill(0.0);
        self.buffer_r.fill(0.0);
        self.write = 0;
        self.phase = 0.0;
        self.mix.reset(self.target_mix);
    }

    fn set_params(&mut self, params: &ChainParams) {
        self.rate = if params.chorus_rate.is_finite() {
            params.chorus_rate.clamp(0.05, 8.0)
        } else {
            0.05
        };
        let depth = if params.chorus_depth.is_finite() {
            params.chorus_depth.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.depth = depth;
        self.depth_samples = CHORUS_DEPTH_MS * depth * 0.001 * self.sample_rate;
        self.base_samples = CHORUS_BASE_MS * 0.001 * self.sample_rate;
        self.target_mix = if params.chorus_on {
            if params.chorus_mix.is_finite() {
                params.chorus_mix.clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
    }

    #[inline]
    fn read(&self, buffer: &[f32], delay: f32) -> f32 {
        let len = buffer.len();
        if len == 0 {
            return 0.0;
        }
        let len_f = len as f32;
        let mut position = self.write as f32 - delay.max(0.0);
        position %= len_f;
        if position < 0.0 {
            position += len_f;
        }
        let index = position as usize;
        let frac = position - index as f32;
        let next = if index + 1 >= len { 0 } else { index + 1 };
        let a = buffer[index];
        let b = buffer[next];
        sanitize(a + (b - a) * frac)
    }

    #[inline]
    fn process(&mut self, left: f32, right: f32) -> (f32, f32, f32, f32) {
        let len = self.buffer_l.len();
        if len == 0 {
            return (left, right, 0.0, 0.0);
        }
        self.buffer_l[self.write] = left;
        self.buffer_r[self.write] = right;

        let depth = self.depth_samples;
        let base = self.base_samples;
        let phase_l = self.phase;
        let phase_r = (self.phase + 0.25).fract();
        // Two taps per channel, half a cycle apart.
        let delay_l0 = base + depth * (0.5 + 0.5 * sin_cycle(phase_l));
        let delay_l1 = base + depth * (0.5 + 0.5 * sin_cycle((phase_l + 0.5).fract()));
        let delay_r0 = base + depth * (0.5 + 0.5 * sin_cycle(phase_r));
        let delay_r1 = base + depth * (0.5 + 0.5 * sin_cycle((phase_r + 0.5).fract()));

        let wet_l =
            0.5 * (self.read(&self.buffer_l, delay_l0) + self.read(&self.buffer_l, delay_l1));
        let wet_r =
            0.5 * (self.read(&self.buffer_r, delay_r0) + self.read(&self.buffer_r, delay_r1));

        self.write += 1;
        if self.write >= len {
            self.write = 0;
        }
        self.phase += self.rate / self.sample_rate.max(1.0);
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
        }

        let mix = self.mix.process(self.target_mix);
        let out_l = sanitize(left * (1.0 - mix) + wet_l * mix);
        let out_r = sanitize(right * (1.0 - mix) + wet_r * mix);
        (out_l, out_r, wet_l * mix, wet_r * mix)
    }
}

#[inline]
fn sin_cycle(phase: f32) -> f32 {
    (2.0 * PI * phase).sin()
}

/// Eight-line feedback delay network with Plate/Hall/Gated voicings.
#[derive(Clone, Debug)]
struct Reverb {
    sample_rate: f32,
    predelay_l: Vec<f32>,
    predelay_r: Vec<f32>,
    predelay_write: usize,
    predelay_samples: usize,
    fdn: Vec<f32>,
    line_offset: [usize; 8],
    line_len: [usize; 8],
    line_max: [usize; 8],
    line_index: [usize; 8],
    allpass: Vec<f32>,
    ap_offset: [usize; 4],
    ap_len: [usize; 4],
    ap_index: [usize; 4],
    damp_state: [f32; 8],
    damp_coeff: f32,
    gain: [f32; 8],
    mode: i32,
    size: f32,
    decay_s: f32,
    damping: f32,
    predelay_ms: f32,
    width: f32,
    wet_target: f32,
    dry_target: f32,
    wet_gain: Smoother,
    dry_gain: Smoother,
    gate_env: f32,
    gate_hold: usize,
    gate_hold_samples: usize,
    gate_release: f32,
}

impl Reverb {
    const fn new() -> Self {
        Self {
            sample_rate: 0.0,
            predelay_l: Vec::new(),
            predelay_r: Vec::new(),
            predelay_write: 0,
            predelay_samples: 0,
            fdn: Vec::new(),
            line_offset: [0; 8],
            line_len: [0; 8],
            line_max: [0; 8],
            line_index: [0; 8],
            allpass: Vec::new(),
            ap_offset: [0; 4],
            ap_len: [0; 4],
            ap_index: [0; 4],
            damp_state: [0.0; 8],
            damp_coeff: 1.0,
            gain: [0.0; 8],
            mode: 0,
            size: 0.6,
            decay_s: 4.0,
            damping: 0.5,
            predelay_ms: 20.0,
            width: 0.9,
            wet_target: 0.0,
            dry_target: 1.0,
            wet_gain: Smoother::new(),
            dry_gain: Smoother::new(),
            gate_env: 0.0,
            gate_hold: 0,
            gate_hold_samples: 0,
            gate_release: 0.0,
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let pre_len = ((PREDELAY_MAX_S * sample_rate).ceil() as usize).max(4) + 4;
        self.predelay_l.clear();
        self.predelay_r.clear();
        self.predelay_l.resize(pre_len, 0.0);
        self.predelay_r.resize(pre_len, 0.0);

        let mut offset = 0usize;
        for line in 0..8 {
            let max_len = ((FDN_BASES_MS[line] * 0.001 * FDN_MAX_FACTOR * sample_rate).ceil()
                as usize)
                .max(8)
                + 8;
            self.line_max[line] = max_len;
            self.line_offset[line] = offset;
            self.line_len[line] = max_len;
            self.line_index[line] = 0;
            offset += max_len;
        }
        self.fdn.clear();
        self.fdn.resize(offset, 0.0);

        let mut ap_offset = 0usize;
        for (stage, ms) in ALLPASS_MS.iter().enumerate() {
            let len = ((ms * 0.001 * sample_rate).round() as usize).max(2) + 2;
            self.ap_len[stage] = len;
            self.ap_offset[stage] = ap_offset;
            self.ap_index[stage] = 0;
            ap_offset += len;
        }
        self.allpass.clear();
        self.allpass.resize(ap_offset, 0.0);

        self.wet_gain.set_time_ms(20.0, sample_rate);
        self.dry_gain.set_time_ms(20.0, sample_rate);
        self.gate_hold_samples = (GATE_HOLD_S * sample_rate).round() as usize;
        self.gate_release = (1.0 - (-1.0 / (GATE_RELEASE_S * sample_rate))).clamp(0.0, 1.0);
        self.update_tuning();
        self.predelay_samples = (self.predelay_ms * 0.001 * sample_rate)
            .round()
            .clamp(0.0, (self.predelay_l.len().saturating_sub(2)) as f32)
            as usize;
        self.reset();
    }

    fn reset(&mut self) {
        self.predelay_l.fill(0.0);
        self.predelay_r.fill(0.0);
        self.predelay_write = 0;
        self.fdn.fill(0.0);
        self.line_index = [0; 8];
        self.allpass.fill(0.0);
        self.ap_index = [0; 4];
        self.damp_state = [0.0; 8];
        self.gate_env = 0.0;
        self.gate_hold = 0;
        self.wet_gain.reset(self.wet_target);
        self.dry_gain.reset(self.dry_target);
    }

    fn set_params(&mut self, params: &ChainParams) {
        self.mode = params.reverb_mode.clamp(0, 2);
        self.size = if params.reverb_size.is_finite() {
            params.reverb_size.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.decay_s = if params.reverb_decay_s.is_finite() {
            params.reverb_decay_s.clamp(0.2, 20.0)
        } else {
            0.2
        };
        self.damping = if params.reverb_damping.is_finite() {
            params.reverb_damping.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.predelay_ms = if params.reverb_predelay_ms.is_finite() {
            params.reverb_predelay_ms.clamp(0.0, 200.0)
        } else {
            0.0
        };
        self.width = if params.reverb_width.is_finite() {
            params.reverb_width.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mix = if params.reverb_on {
            if params.reverb_mix.is_finite() {
                params.reverb_mix.clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.wet_target = (0.5 * PI * mix).sin();
        self.dry_target = (0.5 * PI * mix).cos();
        self.update_tuning();
        self.predelay_samples = (self.predelay_ms * 0.001 * self.sample_rate)
            .round()
            .clamp(0.0, (self.predelay_l.len().saturating_sub(2)) as f32)
            as usize;
    }

    fn update_tuning(&mut self) {
        if !self.sample_rate.is_finite() || self.sample_rate <= 0.0 || self.fdn.is_empty() {
            return;
        }
        let mode = self.mode;
        let size_eff = if mode == 1 {
            self.size * 1.2
        } else {
            self.size
        };
        let factor = 0.4 + 1.6 * size_eff;
        let decay = if mode == 2 {
            GATED_DECAY_S
        } else {
            self.decay_s
        };
        let damping_eff = match mode {
            0 => self.damping * 0.6,
            1 => (self.damping * 0.7 + 0.3).min(1.0),
            _ => self.damping * 0.5,
        };
        let fc = (12_000.0 * (1.0 - damping_eff) * (1.0 - damping_eff) + 500.0)
            .clamp(20.0, self.sample_rate * 0.45);
        self.damp_coeff = (1.0 - (-2.0 * PI * fc / self.sample_rate).exp()).clamp(0.0, 1.0);

        let fs = self.sample_rate.max(1.0);
        for line in 0..8 {
            let length = (FDN_BASES_MS[line] * 0.001 * fs * factor).round() as usize;
            let length = length.clamp(8, self.line_max[line]);
            self.line_len[line] = length;
            self.line_index[line] %= length;
            let exponent = -3.0 * length as f32 / (decay.max(0.05) * fs);
            self.gain[line] = (10.0_f32.powf(exponent)).min(0.999);
        }
    }

    #[inline]
    fn read_line(&self, line: usize) -> f32 {
        let index = self.line_offset[line] + self.line_index[line];
        sanitize(self.fdn[index])
    }

    #[inline]
    fn write_line(&mut self, line: usize, value: f32) {
        let index = self.line_offset[line] + self.line_index[line];
        self.fdn[index] = sanitize(value);
        self.line_index[line] += 1;
        if self.line_index[line] >= self.line_len[line] {
            self.line_index[line] = 0;
        }
    }

    #[inline]
    fn allpass_stage(&mut self, stage: usize, input: f32) -> f32 {
        let index = self.ap_offset[stage] + self.ap_index[stage];
        let delayed = sanitize(self.allpass[index]);
        let output = delayed - 0.65 * input;
        self.allpass[index] = sanitize(input + 0.65 * output);
        self.ap_index[stage] += 1;
        if self.ap_index[stage] >= self.ap_len[stage] {
            self.ap_index[stage] = 0;
        }
        output
    }

    #[inline]
    fn process(&mut self, left: f32, right: f32) -> (f32, f32, f32, f32) {
        let pre_len = self.predelay_l.len();
        if pre_len == 0 || self.fdn.is_empty() {
            return (left, right, 0.0, 0.0);
        }

        self.predelay_l[self.predelay_write] = left;
        self.predelay_r[self.predelay_write] = right;
        let read_index = (self.predelay_write + pre_len - self.predelay_samples) % pre_len;
        let delayed_l = sanitize(self.predelay_l[read_index]);
        let delayed_r = sanitize(self.predelay_r[read_index]);
        self.predelay_write += 1;
        if self.predelay_write >= pre_len {
            self.predelay_write = 0;
        }

        let mut input = 0.5 * (delayed_l + delayed_r);
        for stage in 0..4 {
            input = self.allpass_stage(stage, input);
        }
        let input = sanitize(input * 0.5);
        if self.mode == 2 {
            if input.abs() > 1.0e-3 {
                self.gate_hold = self.gate_hold_samples;
                self.gate_env = 1.0;
            } else if self.gate_hold > 0 {
                self.gate_hold -= 1;
                self.gate_env = 1.0;
            } else {
                self.gate_env += (0.0 - self.gate_env) * self.gate_release;
            }
        }

        let mut delayed = [0.0_f32; 8];
        let mut sum = 0.0_f32;
        for line in 0..8 {
            let sample = self.read_line(line);
            self.damp_state[line] += self.damp_coeff * (sample - self.damp_state[line]);
            let damped = sanitize(self.damp_state[line]);
            delayed[line] = damped;
            sum += damped;
        }
        sum *= 0.25;
        for line in 0..8 {
            let feedback = self.gain[line] * (delayed[line] - sum);
            self.write_line(line, input + feedback);
        }

        let gate = if self.mode == 2 {
            sanitize(self.gate_env)
        } else {
            1.0
        };
        let mut wet_l = (delayed[0] - delayed[2] + delayed[4] - delayed[6]) * 0.25 * gate;
        let mut wet_r = (delayed[1] - delayed[3] + delayed[5] - delayed[7]) * 0.25 * gate;

        // M/S width on the reverb return only.
        let mid = 0.5 * (wet_l + wet_r);
        let side = 0.5 * (wet_l - wet_r) * self.width;
        wet_l = mid + side;
        wet_r = mid - side;

        let wet_gain = self.wet_gain.process(self.wet_target);
        let dry_gain = self.dry_gain.process(self.dry_target);
        let out_l = sanitize(left * dry_gain + wet_l * wet_gain);
        let out_r = sanitize(right * dry_gain + wet_r * wet_gain);
        (out_l, out_r, wet_l * wet_gain, wet_r * wet_gain)
    }
}

/// Stereo-linked zero-lookahead limiter.
#[derive(Clone, Copy, Debug, Default)]
struct Limiter {
    ceiling: f32,
    gain: f32,
    release_coeff: f32,
    on_mix: Smoother,
    on_target: f32,
}

impl Limiter {
    const fn new() -> Self {
        Self {
            ceiling: 0.891_250_9,
            gain: 1.0,
            release_coeff: 0.0,
            on_mix: Smoother::new(),
            on_target: 1.0,
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        self.release_coeff = (1.0 - (-1.0 / (0.080 * sample_rate))).clamp(0.0, 1.0);
        self.on_mix.set_time_ms(5.0, sample_rate);
    }

    fn reset(&mut self) {
        self.gain = 1.0;
        self.on_mix.reset(self.on_target);
    }

    fn set_ceiling(&mut self, ceiling_db: f32, on: bool) {
        let ceiling_db = if ceiling_db.is_finite() {
            ceiling_db.clamp(-12.0, 0.0)
        } else {
            0.0
        };
        self.ceiling = db_to_gain(ceiling_db).clamp(1.0e-4, 1.0);
        self.on_target = if on { 1.0 } else { 0.0 };
    }

    #[inline]
    fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let peak = left.abs().max(right.abs());
        let target = if peak > self.ceiling {
            self.ceiling / peak.max(1.0e-9)
        } else {
            1.0
        };
        if target < self.gain {
            self.gain = target;
        } else {
            self.gain += (target - self.gain) * self.release_coeff;
        }
        self.gain = self.gain.clamp(0.0, 1.0);
        let mix = self.on_mix.process(self.on_target);
        let limited_l = sanitize(left * self.gain);
        let limited_r = sanitize(right * self.gain);
        (
            sanitize(left + (limited_l - left) * mix),
            sanitize(right + (limited_r - right) * mix),
        )
    }
}

/// Stereo post chain.
pub struct Chain {
    prepared: bool,
    sample_rate: f32,
    max_block: usize,
    dc: DcBlock,
    dc_on: bool,
    dc_mix: Smoother,
    drive: Drive,
    tone: ToneTilt,
    eq: Eq,
    chorus: Chorus,
    reverb: Reverb,
    limiter: Limiter,
    master_target: f32,
    master_gain: Smoother,
    width_target: f32,
    tail_level: f32,
    tail_decay: f32,
}

impl Chain {
    const fn new_const() -> Self {
        Self {
            prepared: false,
            sample_rate: 0.0,
            max_block: 0,
            dc: DcBlock::new(),
            dc_on: true,
            dc_mix: Smoother::new(),
            drive: Drive::new(),
            tone: ToneTilt::new(),
            eq: Eq::new(),
            chorus: Chorus::new(),
            reverb: Reverb::new(),
            limiter: Limiter::new(),
            master_target: 0.501_187_2,
            master_gain: Smoother::new(),
            width_target: 1.0,
            tail_level: 0.0,
            tail_decay: 0.0,
        }
    }

    /// Creates an unprepared chain.
    pub fn new() -> Self {
        Self::new_const()
    }

    /// Allocates delay/reverb buffers and caches sample-rate coefficients.
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.sample_rate = sample_rate;
        self.max_block = max_block;
        self.prepared = true;

        self.dc.prepare(sample_rate);
        self.dc_mix.set_time_ms(5.0, sample_rate);
        self.tone.prepare(sample_rate);
        self.eq.prepare(sample_rate);
        self.chorus.prepare(sample_rate);
        self.reverb.prepare(sample_rate);
        self.limiter.prepare(sample_rate);
        self.master_gain.set_time_ms(15.0, sample_rate);
        self.tail_decay = (-1.0 / (0.25 * sample_rate)).exp();
        self.reset();
    }

    /// Clears all tails and filter state.
    pub fn reset(&mut self) {
        self.dc.reset();
        self.dc_mix.reset(if self.dc_on { 1.0 } else { 0.0 });
        self.drive.reset();
        self.tone.reset();
        self.eq.reset();
        self.chorus.reset();
        self.reverb.reset();
        self.limiter.reset();
        self.master_gain.reset(self.master_target);
        self.tail_level = 0.0;
    }

    /// Copies the effective chain/chorus/reverb parameters.
    pub fn set_params(&mut self, params: &ChainParams) {
        self.drive.set_drive(params.drive);
        self.tone.set_tone(params.tone);
        self.eq
            .set(params.eq_low_db, params.eq_mid_db, params.eq_high_db);
        self.chorus.set_params(params);
        self.reverb.set_params(params);
    }

    /// Copies the main/advanced parameters consumed by the chain.
    ///
    /// The current `Engine` hook only forwards [`ChainParams`]; until it calls
    /// [`Chain::set_engine_params`] the stage uses the frozen defaults
    /// (`master_gain = -6 dB`, width `1.0`, limiter on at `-1 dBFS`, DC block
    /// on) for these fields.
    pub fn set_global_params(&mut self, main: &MainParams, adv: &AdvParams) {
        let gain_db = if main.master_gain.is_finite() {
            main.master_gain.clamp(-60.0, 12.0)
        } else {
            -60.0
        };
        self.master_target = db_to_gain(gain_db);
        self.width_target = if main.master_width.is_finite() {
            main.master_width.clamp(0.0, 2.0)
        } else {
            0.0
        };
        self.limiter
            .set_ceiling(main.limiter_ceiling_db, main.limiter_on);
        self.dc_on = adv.dc_block_on;
    }

    /// Convenience hook for the engine: chain, main and advanced parameters.
    pub fn set_engine_params(&mut self, params: &FractureParams) {
        self.set_params(&params.chain);
        self.set_global_params(&params.main, &params.adv);
    }

    /// Processes a stereo buffer in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], frames: usize) {
        if !self.prepared {
            return;
        }
        let count = frames.min(left.len()).min(right.len());
        if count == 0 {
            return;
        }
        let dc_target = if self.dc_on { 1.0 } else { 0.0 };

        for index in 0..count {
            let mut l = sanitize(left[index]);
            let mut r = sanitize(right[index]);

            let dc_mix = self.dc_mix.process(dc_target);
            let (dl, dr) = self.dc.process(l, r, dc_mix);
            l = dl;
            r = dr;

            l = self.drive.process(l, 0);
            r = self.drive.process(r, 1);

            l = self.tone.process(l, 0);
            r = self.tone.process(r, 1);

            let (el, er) = self.eq.process(l, r);
            l = el;
            r = er;

            let (cl, cr, chorus_wet_l, chorus_wet_r) = self.chorus.process(l, r);
            l = cl;
            r = cr;

            let (rl, rr, reverb_wet_l, reverb_wet_r) = self.reverb.process(l, r);
            l = rl;
            r = rr;

            // M/S stereo width.
            let width = self.width_target;
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r) * width;
            l = sanitize(mid + side);
            r = sanitize(mid - side);

            let (ll, lr) = self.limiter.process(l, r);
            l = ll;
            r = lr;

            let gain = self.master_gain.process(self.master_target);
            l = sanitize(l * gain).clamp(-1.0, 1.0);
            r = sanitize(r * gain).clamp(-1.0, 1.0);

            left[index] = l;
            right[index] = r;

            let activity = chorus_wet_l
                .abs()
                .max(chorus_wet_r.abs())
                .max(reverb_wet_l.abs())
                .max(reverb_wet_r.abs());
            self.tail_level = activity.max(self.tail_level * self.tail_decay);
            if !self.tail_level.is_finite() {
                self.tail_level = 0.0;
            }
        }
    }

    /// True while the reverb/chorus tail is audible.
    pub fn tail_active(&self) -> bool {
        self.tail_level > TAIL_THRESHOLD
    }

    /// Current sample rate.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Maximum block size passed to [`Chain::prepare`].
    pub fn max_block(&self) -> usize {
        self.max_block
    }
}

impl Default for Chain {
    fn default() -> Self {
        Self::new_const()
    }
}

/// Value constructor that keeps the WP0 `chain: Chain` engine initialiser
/// compiling without touching `engine.rs`.
#[allow(non_upper_case_globals)]
pub const Chain: Chain = Chain::new_const();

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default, clippy::float_cmp)]

    use super::*;

    const FS: f32 = 48_000.0;

    fn base_params() -> ChainParams {
        let mut params = ChainParams::default();
        params.drive = 0.0;
        params.tone = 0.0;
        params.eq_low_db = 0.0;
        params.eq_mid_db = 0.0;
        params.eq_high_db = 0.0;
        params.chorus_on = false;
        params.chorus_mix = 0.0;
        params.reverb_on = false;
        params.reverb_mix = 0.0;
        params
    }

    fn globals() -> (MainParams, AdvParams) {
        let mut main = MainParams::default();
        main.master_gain = 0.0;
        main.master_width = 1.0;
        main.limiter_on = false;
        main.limiter_ceiling_db = -1.0;
        (main, AdvParams::default())
    }

    fn prepared(params: &ChainParams) -> Chain {
        let mut chain = Chain::new();
        chain.prepare(FS, 512);
        let (main, adv) = globals();
        chain.set_params(params);
        chain.set_global_params(&main, &adv);
        chain.reset();
        chain
    }

    fn run(chain: &mut Chain, left: &mut [f32], right: &mut [f32]) {
        chain.process(left, right, left.len());
    }

    fn dft_bin(samples: &[f32], freq: f32, sample_rate: f32) -> f32 {
        let mut real = 0.0_f32;
        let mut imag = 0.0_f32;
        for (index, sample) in samples.iter().enumerate() {
            let phase = 2.0 * PI * freq * index as f32 / sample_rate;
            real += sample * phase.cos();
            imag -= sample * phase.sin();
        }
        2.0 * (real * real + imag * imag).sqrt() / samples.len() as f32
    }

    fn peak(left: &[f32], right: &[f32]) -> f32 {
        left.iter()
            .chain(right.iter())
            .fold(0.0_f32, |acc, sample| acc.max(sample.abs()))
    }

    fn sine_buffer(freq: f32, amplitude: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|index| amplitude * (2.0 * PI * freq * index as f32 / FS).sin())
            .collect()
    }

    #[test]
    fn drive_adds_harmonics_and_stays_bounded() {
        let mut clean_params = base_params();
        clean_params.drive = 0.0;
        let mut driven_params = base_params();
        driven_params.drive = 1.0;

        let mut clean = prepared(&clean_params);
        let mut driven = prepared(&driven_params);
        let input = sine_buffer(1_000.0, 0.3, 48_000);
        let mut clean_l = input.clone();
        let mut clean_r = input.clone();
        let mut driven_l = input.clone();
        let mut driven_r = input.clone();
        run(&mut clean, &mut clean_l, &mut clean_r);
        run(&mut driven, &mut driven_l, &mut driven_r);

        let steady = &driven_l[12_000..];
        let third_clean = dft_bin(&clean_l[12_000..], 3_000.0, FS);
        let third_driven = dft_bin(steady, 3_000.0, FS);
        assert!(
            third_driven > third_clean * 4.0,
            "drive must add 3rd harmonic: clean={third_clean} driven={third_driven}"
        );
        assert!(peak(&driven_l, &driven_r) <= 1.0);
        assert!(
            driven_l
                .iter()
                .chain(driven_r.iter())
                .all(|sample| sample.is_finite())
        );
    }

    #[test]
    fn eq_bands_move_their_own_frequency() {
        let flat_params = base_params();
        let mut boosted_params = base_params();
        boosted_params.eq_low_db = 12.0;
        boosted_params.eq_high_db = 12.0;

        let low = sine_buffer(80.0, 0.05, 24_000);
        let high = sine_buffer(12_000.0, 0.05, 24_000);

        let mut flat = prepared(&flat_params);
        let mut boosted = prepared(&boosted_params);

        let mut flat_low_l = low.clone();
        let mut flat_low_r = low.clone();
        let mut flat_high_l = high.clone();
        let mut flat_high_r = high.clone();
        let mut boost_low_l = low.clone();
        let mut boost_low_r = low.clone();
        let mut boost_high_l = high.clone();
        let mut boost_high_r = high.clone();

        run(&mut flat, &mut flat_low_l, &mut flat_low_r);
        run(&mut flat, &mut flat_high_l, &mut flat_high_r);
        run(&mut boosted, &mut boost_low_l, &mut boost_low_r);
        run(&mut boosted, &mut boost_high_l, &mut boost_high_r);

        let flat_low = dft_bin(&flat_low_l[12_000..], 80.0, FS);
        let boost_low_level = dft_bin(&boost_low_l[12_000..], 80.0, FS);
        let flat_high = dft_bin(&flat_high_l[12_000..], 12_000.0, FS);
        let boost_high_level = dft_bin(&boost_high_l[12_000..], 12_000.0, FS);

        assert!(
            boost_low_level > flat_low * 2.0,
            "low shelf: flat={flat_low} boosted={boost_low_level}"
        );
        assert!(
            boost_high_level > flat_high * 2.0,
            "high shelf: flat={flat_high} boosted={boost_high_level}"
        );
    }

    #[test]
    fn chorus_produces_stereo_and_preserves_mono_energy() {
        let mut params = base_params();
        params.chorus_on = true;
        params.chorus_rate = 0.5;
        params.chorus_depth = 1.0;
        params.chorus_mix = 0.5;
        let mut chain = prepared(&params);

        let input = sine_buffer(440.0, 0.4, 48_000);
        let mut left = input.clone();
        let mut right = input.clone();
        run(&mut chain, &mut left, &mut right);

        let steady = 12_000..48_000;
        let mut difference = 0.0_f32;
        let mut mono = 0.0_f32;
        for index in steady.clone() {
            difference += (left[index] - right[index]).abs();
            mono += (left[index] + right[index]).abs();
        }
        assert!(difference > 1.0, "chorus must decorrelate L/R");
        assert!(mono > difference * 0.25, "mono sum must not cancel");
        assert!(chain.tail_active());
    }

    #[test]
    fn reverb_modes_differ_and_gated_is_shortest() {
        let impulse = |params: &ChainParams| {
            let mut chain = prepared(params);
            let mut left = vec![0.0_f32; 48_000];
            let mut right = vec![0.0_f32; 48_000];
            left[0] = 0.5;
            right[0] = 0.5;
            run(&mut chain, &mut left, &mut right);
            let energy =
                |buffer: &[f32], start: usize| buffer[start..].iter().map(|s| s * s).sum::<f32>();
            (energy(&left, 0), energy(&left, 24_000), chain.tail_active())
        };

        let mut plate = base_params();
        plate.reverb_on = true;
        plate.reverb_mix = 0.5;
        plate.reverb_decay_s = 5.0;
        plate.reverb_size = 0.6;
        plate.reverb_mode = 0;
        let mut hall = plate;
        hall.reverb_mode = 1;
        let mut gated = plate;
        gated.reverb_mode = 2;

        let plate_result = impulse(&plate);
        let hall_result = impulse(&hall);
        let gated_result = impulse(&gated);

        assert!(plate_result.0 > 0.0);
        assert!(hall_result.0 > 0.0);
        assert!(gated_result.0 > 0.0);
        assert!(
            (plate_result.1 - hall_result.1).abs() > 1.0e-6,
            "Plate and Hall must sound different"
        );
        assert!(
            gated_result.1 < plate_result.1 * 0.5,
            "Gated must decay faster than Plate"
        );
        assert!(plate_result.2, "Plate tail must stay active");
    }

    #[test]
    fn reverb_tail_tracks_mix_and_goes_silent() {
        let mut params = base_params();
        params.reverb_on = true;
        params.reverb_mix = 0.5;
        params.reverb_decay_s = 0.2;
        params.reverb_size = 0.4;
        let mut chain = prepared(&params);

        let mut left = vec![0.0_f32; 4_800];
        let mut right = vec![0.0_f32; 4_800];
        left[0] = 0.5;
        right[0] = 0.5;
        run(&mut chain, &mut left, &mut right);
        assert!(chain.tail_active());

        // Drain for five seconds.
        let mut silence_l = vec![0.0_f32; 48_000 * 5];
        let mut silence_r = vec![0.0_f32; 48_000 * 5];
        run(&mut chain, &mut silence_l, &mut silence_r);
        assert!(!chain.tail_active(), "tail must fall below -90 dBFS");
        assert!(peak(&silence_l, &silence_r) >= 0.0);
    }

    #[test]
    fn width_midside_collapses_to_mono_at_zero() {
        let mut params = base_params();
        params.reverb_on = false;
        params.chorus_on = false;
        let mut chain = prepared(&params);
        let mut main = MainParams::default();
        main.master_gain = 0.0;
        main.master_width = 0.0;
        main.limiter_on = false;
        chain.set_global_params(&main, &AdvParams::default());

        let mut left = sine_buffer(220.0, 0.4, 8_192);
        let mut right = sine_buffer(330.0, 0.4, 8_192);
        run(&mut chain, &mut left, &mut right);
        for index in 1_000..8_192 {
            assert!(
                (left[index] - right[index]).abs() < 1.0e-5,
                "width 0 must collapse L/R at {index}"
            );
        }

        let mut wide_left = sine_buffer(220.0, 0.4, 8_192);
        let mut wide_right = sine_buffer(330.0, 0.4, 8_192);
        let mut wide = prepared(&params);
        wide.set_global_params(&MainParams::default(), &AdvParams::default());
        run(&mut wide, &mut wide_left, &mut wide_right);
        let difference: f32 = wide_left
            .iter()
            .zip(wide_right.iter())
            .skip(1_000)
            .map(|(l, r)| (l - r).abs())
            .sum();
        assert!(difference > 1.0, "width 1 must keep stereo");
    }

    #[test]
    fn limiter_holds_the_ceiling() {
        let mut params = base_params();
        params.reverb_on = false;
        params.chorus_on = false;
        let mut chain = prepared(&params);
        let mut main = MainParams::default();
        main.master_gain = 0.0;
        main.master_width = 1.0;
        main.limiter_on = true;
        main.limiter_ceiling_db = -1.0;
        chain.set_global_params(&main, &AdvParams::default());
        chain.reset();
        let mut left = sine_buffer(110.0, 1.8, 48_000);
        let mut right = sine_buffer(110.0, 1.8, 48_000);
        run(&mut chain, &mut left, &mut right);

        let ceiling = db_to_gain(-1.0);
        let measured = peak(&left, &right);
        assert!(
            measured <= ceiling * 1.000_1,
            "limiter peak {measured} exceeds ceiling {ceiling}"
        );
        assert!(
            left.iter()
                .chain(right.iter())
                .all(|sample| sample.is_finite())
        );
    }

    #[test]
    fn dense_16_voice_like_bus_never_clips() {
        let mut params = ChainParams::default();
        params.drive = 0.3;
        let mut chain = prepared(&params);
        let mut main = MainParams::default();
        main.master_gain = 0.0;
        main.limiter_on = true;
        main.limiter_ceiling_db = -1.0;
        chain.set_global_params(&main, &AdvParams::default());
        chain.reset();

        let frames = 48_000;
        let mut left = vec![0.0_f32; frames];
        let mut right = vec![0.0_f32; frames];
        for voice in 0..16 {
            let freq = 110.0 * (1.0 + voice as f32 * 0.17);
            for index in 0..frames {
                let sample = 0.35 * (2.0 * PI * freq * index as f32 / FS).sin();
                left[index] += sample;
                right[index] += sample * (if voice % 2 == 0 { 1.0 } else { -1.0 });
            }
        }
        run(&mut chain, &mut left, &mut right);

        let ceiling = db_to_gain(-1.0) * 1.000_1;
        let measured = peak(&left, &right);
        assert!(measured <= ceiling, "dense bus peak {measured} > {ceiling}");
        assert!(
            left.iter()
                .chain(right.iter())
                .all(|sample| *sample >= -1.0 && *sample <= 1.0)
        );
    }

    #[test]
    fn dc_block_removes_constant_offset() {
        let mut params = base_params();
        params.reverb_on = false;
        params.chorus_on = false;
        let mut chain = prepared(&params);
        let (mut main, adv) = globals();
        main.master_gain = 0.0;
        chain.set_global_params(&main, &adv);

        let frames = 96_000;
        let mut left = vec![0.5_f32; frames];
        let mut right = vec![0.5_f32; frames];
        run(&mut chain, &mut left, &mut right);

        let mean: f32 = left[48_000..].iter().sum::<f32>() / 48_000.0;
        assert!(mean.abs() < 1.0e-4, "residual DC {mean} above -80 dBFS");

        // With the blocker bypassed the offset survives.
        let mut bypass = prepared(&params);
        let mut bypass_main = main;
        bypass_main.limiter_on = false;
        let mut raw_adv = adv;
        raw_adv.dc_block_on = false;
        bypass.set_global_params(&bypass_main, &raw_adv);
        let mut bypass_left = vec![0.5_f32; frames];
        let mut bypass_right = vec![0.5_f32; frames];
        run(&mut bypass, &mut bypass_left, &mut bypass_right);
        let bypass_mean: f32 = bypass_left[48_000..].iter().sum::<f32>() / 48_000.0;
        assert!(bypass_mean > 0.1, "bypass must keep DC, got {bypass_mean}");
    }

    #[test]
    fn master_gain_is_smoothed() {
        let params = base_params();
        let mut adv = AdvParams::default();
        adv.dc_block_on = false;
        let mut chain = prepared(&params);
        let mut main = MainParams::default();
        main.master_gain = -60.0;
        main.limiter_on = false;
        chain.set_global_params(&main, &adv);
        chain.reset();

        let mut left = vec![0.5_f32; 2_048];
        let mut right = left.clone();
        run(&mut chain, &mut left, &mut right);
        assert!(left[0].abs() < 1.0e-3, "gain must start near silence");

        let mut main = MainParams::default();
        main.master_gain = 0.0;
        main.limiter_on = false;
        chain.set_global_params(&main, &adv);
        let mut left = vec![0.5_f32; 24_000];
        let mut right = left.clone();
        run(&mut chain, &mut left, &mut right);
        assert!(
            left[0].abs() < 0.25,
            "gain must not jump instantly, got {}",
            left[0]
        );
        assert!(
            left[23_999].abs() > 0.45,
            "gain must converge, got {}",
            left[23_999]
        );
    }

    #[test]
    fn non_finite_input_is_rejected_and_state_stays_finite() {
        let mut params = base_params();
        params.reverb_on = true;
        params.reverb_mix = 0.3;
        params.chorus_on = true;
        params.chorus_mix = 0.3;
        let mut chain = prepared(&params);
        let mut left = vec![0.0_f32; 4_096];
        let mut right = vec![0.0_f32; 4_096];
        left[100] = f32::NAN;
        right[101] = f32::INFINITY;
        left[200] = f32::NEG_INFINITY;
        run(&mut chain, &mut left, &mut right);
        assert!(
            left.iter()
                .chain(right.iter())
                .all(|sample| sample.is_finite())
        );
    }

    #[test]
    fn long_noise_run_is_stable_and_bounded() {
        let mut params = base_params();
        params.drive = 1.0;
        params.reverb_on = true;
        params.reverb_mix = 0.6;
        params.reverb_decay_s = 10.0;
        params.chorus_on = true;
        params.chorus_mix = 0.4;
        let mut chain = prepared(&params);
        let (mut main, adv) = globals();
        main.limiter_on = true;
        chain.set_global_params(&main, &adv);

        let mut rng = crate::dsp::XorShift32::new(0x1234_5678);
        let frames = 48_000 * 5;
        let mut left = vec![0.0_f32; frames];
        let mut right = vec![0.0_f32; frames];
        for index in 0..frames {
            left[index] = rng.next_bipolar() * 0.8;
            right[index] = rng.next_bipolar() * 0.8;
        }
        run(&mut chain, &mut left, &mut right);
        let measured = peak(&left, &right);
        assert!(measured > 0.1 && measured <= 1.0);
        assert!(
            left.iter()
                .chain(right.iter())
                .all(|sample| sample.is_finite())
        );
    }

    #[test]
    fn reset_clears_tail_and_silences_output() {
        let mut params = base_params();
        params.reverb_on = true;
        params.reverb_mix = 0.5;
        params.chorus_on = true;
        params.chorus_mix = 0.4;
        let mut chain = prepared(&params);
        let mut left = sine_buffer(300.0, 0.5, 8_192);
        let mut right = left.clone();
        run(&mut chain, &mut left, &mut right);
        assert!(chain.tail_active());

        chain.reset();
        assert!(!chain.tail_active());
        let mut silence_l = vec![0.0_f32; 1_024];
        let mut silence_r = vec![0.0_f32; 1_024];
        run(&mut chain, &mut silence_l, &mut silence_r);
        assert!(peak(&silence_l, &silence_r) == 0.0);
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn sustained_processing_is_faster_than_real_time() {
        let mut params = ChainParams::default();
        params.reverb_on = true;
        params.reverb_mix = 0.5;
        params.chorus_on = true;
        let mut chain = prepared(&params);
        let frames = 48_000 * 10;
        let mut left = vec![0.0_f32; frames];
        let mut right = vec![0.0_f32; frames];
        let mut input = crate::dsp::XorShift32::new(7);
        for index in 0..frames {
            left[index] = input.next_bipolar() * 0.2;
            right[index] = input.next_bipolar() * 0.2;
        }

        let started = std::time::Instant::now();
        run(&mut chain, &mut left, &mut right);
        let elapsed = started.elapsed().as_secs_f32();
        assert!(
            elapsed < 5.0,
            "10 s of chain audio took {elapsed} s, expected real-time headroom"
        );
    }
}
