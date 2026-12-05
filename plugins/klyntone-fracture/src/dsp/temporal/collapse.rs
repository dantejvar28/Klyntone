//! Temporal Collapse (architecture §6.7, DSP §7).
//!
//! Global stereo stage placed after the voice bus and decimator and before the
//! post chain. It diffuses, delays, freezes, blurs and pulses the already
//! synthesized signal; it never reads external audio and never slices or
//! plays back material.
//!
//! The stage is deliberately defensive: feedback is capped at 0.95, speed is
//! bounded, every delay write is clamped, denormals are flushed and a single
//! non-finite sample resets the buffers and silences the rest of the block.
//! Every buffer is reserved in [`TemporalCollapse::prepare`]; `process` never
//! allocates.

use core::f32::consts::{FRAC_PI_2, TAU};

use crate::dsp::{ModFrame, OnePole, TransportSnapshot, XorShift32, flush_denormal};
use crate::params::TcParams;

/// Maximum time-warp delay in seconds. `tc_time=1` is 500 ms, the second line
/// is 1.07× longer and pitch drift can read at 2× speed, hence 1.2 s.
const MAX_DELAY_SECONDS: f32 = 1.2;
/// Hard feedback ceiling from DSP §7.5.
const MAX_FEEDBACK: f32 = 0.95;
/// Hard allpass coefficient ceiling.
const MAX_ALLPASS: f32 = 0.7;
/// −90 dBFS: below this the tail is considered silent.
const SILENCE_THRESHOLD: f32 = 3.162_277_7e-5;
/// Beats per pulse cycle for `tc_pulse_division` `0..8` (DSP §6.1).
pub const PULSE_DIVISION_BEATS: [f32; 9] = [
    4.0,
    2.0,
    1.0,
    0.5,
    0.25,
    2.0 / 3.0,
    1.0 / 3.0,
    1.0 / 6.0,
    0.125,
];

/// Musical state of the collapse machine (DSP §7.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CollapseStage {
    /// Low intensity, short delay and little diffusion.
    #[default]
    Stable,
    /// Rising diffusion and drift.
    Tension,
    /// High feedback, blur and drift.
    Collapse,
    /// Frozen or near-total collapse.
    Suspended,
    /// Smooth return after Suspended/Collapse.
    Recovery,
}

/// One mono delay line with cubic Hermite reads.
#[derive(Clone, Debug)]
struct DelayLine {
    buffer: Vec<f32>,
    mask: usize,
    write: usize,
}

impl DelayLine {
    fn new(max_samples: usize) -> Self {
        let size = (max_samples.max(8)).next_power_of_two();
        Self {
            buffer: vec![0.0; size],
            mask: size - 1,
            write: 0,
        }
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    #[inline]
    fn max_delay(&self) -> f32 {
        (self.buffer.len() - 3) as f32
    }

    #[inline]
    fn write(&mut self, value: f32) {
        let value = if value.is_finite() {
            flush_denormal(value.clamp(-4.0, 4.0))
        } else {
            0.0
        };
        self.buffer[self.write] = value;
        self.write = (self.write + 1) & self.mask;
    }

    #[inline]
    fn read_hermite(&self, delay: f32) -> f32 {
        let d = delay.clamp(1.0, self.max_delay());
        let position = self.write as f32 - d;
        let base = position.floor();
        let fraction = position - base;
        let i1 = (base as isize) & self.mask as isize;
        let i0 = (i1 - 1) & self.mask as isize;
        let i2 = (i1 + 1) & self.mask as isize;
        let i3 = (i1 + 2) & self.mask as isize;
        let y0 = self.buffer[i0 as usize];
        let y1 = self.buffer[i1 as usize];
        let y2 = self.buffer[i2 as usize];
        let y3 = self.buffer[i3 as usize];
        let c0 = y1;
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        let value = c0 + fraction * (c1 + fraction * (c2 + fraction * c3));
        if value.is_finite() {
            flush_denormal(value)
        } else {
            f32::NAN
        }
    }
}

/// Schroeder allpass used by diffusion and blur.
///
/// The buffer length is the allpass delay, so it must stay exact instead of
/// being rounded to a power of two.
#[derive(Clone, Debug)]
struct Allpass {
    buffer: Vec<f32>,
    index: usize,
}

impl Allpass {
    fn new(samples: usize) -> Self {
        Self {
            buffer: vec![0.0; samples.max(1)],
            index: 0,
        }
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
    }

    #[inline]
    fn process(&mut self, input: f32, gain: f32) -> f32 {
        let g = if gain.is_finite() {
            gain.clamp(0.0, MAX_ALLPASS)
        } else {
            0.0
        };
        let delayed = self.buffer[self.index];
        let value = -g * input + delayed;
        let stored = input + g * value;
        self.buffer[self.index] = if stored.is_finite() {
            flush_denormal(stored.clamp(-8.0, 8.0))
        } else {
            0.0
        };
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
        if value.is_finite() {
            flush_denormal(value)
        } else {
            f32::NAN
        }
    }
}

/// 10 Hz DC blocker.
#[derive(Clone, Copy, Debug)]
struct DcBlocker {
    x1: f32,
    y1: f32,
    coeff: f32,
}

impl DcBlocker {
    fn new(sample_rate: f32) -> Self {
        let coeff = if sample_rate.is_finite() && sample_rate > 0.0 {
            (1.0 - TAU * 10.0 / sample_rate).clamp(0.0, 1.0)
        } else {
            0.998_7
        };
        Self {
            x1: 0.0,
            y1: 0.0,
            coeff,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let value = input - self.x1 + self.coeff * self.y1;
        self.x1 = input;
        self.y1 = if value.is_finite() {
            flush_denormal(value)
        } else {
            0.0
        };
        self.y1
    }
}

/// Global temporal-collapse stage.
#[derive(Clone, Debug)]
pub struct TemporalCollapse {
    sample_rate: f32,
    max_block: usize,
    prepared: bool,
    params: TcParams,
    delay_l: [DelayLine; 2],
    delay_r: [DelayLine; 2],
    diffusion_l: [Allpass; 4],
    diffusion_r: [Allpass; 4],
    blur_l: [Allpass; 6],
    blur_r: [Allpass; 6],
    blur_lp_l: OnePole,
    blur_lp_r: OnePole,
    damp_l: OnePole,
    damp_r: OnePole,
    dc_l: DcBlocker,
    dc_r: DcBlocker,
    stage: CollapseStage,
    stage_time: f32,
    recovery_elapsed: f32,
    recovery_start: f32,
    intensity: f32,
    freeze_amount: f32,
    freeze_was: bool,
    duck_remaining: f32,
    duck_gain: f32,
    drift_phase: f32,
    drift_rate: f32,
    drift_rng: XorShift32,
    speed: [f32; 2],
    pulse_phase: f32,
    pulse_last_pos: f64,
    pulse_last_valid: bool,
    tail_peak: f32,
    tail: bool,
    rms: f32,
    limiter_gain: f32,
    nan_events: u32,
}

impl TemporalCollapse {
    /// Creates an unprepared collapse stage.
    pub fn new() -> Self {
        Self {
            sample_rate: 48_000.0,
            max_block: 0,
            prepared: false,
            params: TcParams::default(),
            delay_l: [DelayLine::new(8), DelayLine::new(8)],
            delay_r: [DelayLine::new(8), DelayLine::new(8)],
            diffusion_l: core::array::from_fn(|_| Allpass::new(4)),
            diffusion_r: core::array::from_fn(|_| Allpass::new(4)),
            blur_l: core::array::from_fn(|_| Allpass::new(4)),
            blur_r: core::array::from_fn(|_| Allpass::new(4)),
            blur_lp_l: OnePole::new(0.0, 0.0),
            blur_lp_r: OnePole::new(0.0, 0.0),
            damp_l: OnePole::new(0.0, 0.0),
            damp_r: OnePole::new(0.0, 0.0),
            dc_l: DcBlocker::new(48_000.0),
            dc_r: DcBlocker::new(48_000.0),
            stage: CollapseStage::Stable,
            stage_time: 0.0,
            recovery_elapsed: 0.0,
            recovery_start: 0.0,
            intensity: 0.0,
            freeze_amount: 0.0,
            freeze_was: false,
            duck_remaining: 0.0,
            duck_gain: 1.0,
            drift_phase: 0.0,
            drift_rate: 0.1,
            drift_rng: XorShift32::new(0x5EED_1234),
            speed: [1.0, 1.0],
            pulse_phase: 0.0,
            pulse_last_pos: 0.0,
            pulse_last_valid: false,
            tail_peak: 0.0,
            tail: false,
            rms: 0.0,
            limiter_gain: 1.0,
            nan_events: 0,
        }
    }

    /// Allocates delay lines and diffusion buffers.
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        self.sample_rate = fs;
        self.max_block = max_block.max(1);

        let delay_samples = (fs * MAX_DELAY_SECONDS).ceil() as usize + 4;
        self.delay_l = core::array::from_fn(|_| DelayLine::new(delay_samples));
        self.delay_r = core::array::from_fn(|_| DelayLine::new(delay_samples));

        let diffusion_l = [7.3_f32, 11.9, 19.7, 31.1];
        let diffusion_r = [7.9_f32, 12.7, 21.1, 33.7];
        self.diffusion_l =
            core::array::from_fn(|i| Allpass::new(ms_to_samples(diffusion_l[i], fs)));
        self.diffusion_r =
            core::array::from_fn(|i| Allpass::new(ms_to_samples(diffusion_r[i], fs)));

        let blur_ms = [3.1_f32, 4.7, 7.3, 9.7, 13.1, 17.0];
        self.blur_l = core::array::from_fn(|i| Allpass::new(ms_to_samples(blur_ms[i], fs)));
        self.blur_r = core::array::from_fn(|i| Allpass::new(ms_to_samples(blur_ms[i] + 0.3, fs)));

        self.prepared = true;
        self.reset();
    }

    /// Clears all delay lines and feedback state.
    pub fn reset(&mut self) {
        for line in &mut self.delay_l {
            line.clear();
        }
        for line in &mut self.delay_r {
            line.clear();
        }
        for allpass in &mut self.diffusion_l {
            allpass.clear();
        }
        for allpass in &mut self.diffusion_r {
            allpass.clear();
        }
        for allpass in &mut self.blur_l {
            allpass.clear();
        }
        for allpass in &mut self.blur_r {
            allpass.clear();
        }
        self.blur_lp_l.reset(0.0);
        self.blur_lp_r.reset(0.0);
        self.damp_l.reset(0.0);
        self.damp_r.reset(0.0);
        self.dc_l = DcBlocker::new(self.sample_rate);
        self.dc_r = DcBlocker::new(self.sample_rate);
        self.stage = CollapseStage::Stable;
        self.stage_time = 0.0;
        self.recovery_elapsed = 0.0;
        self.recovery_start = 0.0;
        self.intensity = 0.0;
        self.freeze_amount = 0.0;
        self.freeze_was = false;
        self.duck_remaining = 0.0;
        self.duck_gain = 1.0;
        self.drift_phase = 0.0;
        self.drift_rng.reset(0x5EED_1234);
        self.drift_rate = 0.05 + 0.45 * self.drift_rng.next_f32();
        self.speed = [1.0, 1.0];
        self.pulse_phase = 0.0;
        self.pulse_last_pos = 0.0;
        self.pulse_last_valid = false;
        self.tail_peak = 0.0;
        self.tail = false;
        self.rms = 0.0;
        self.limiter_gain = 1.0;
        self.nan_events = 0;
    }

    /// Copies the effective parameters.
    pub fn set_params(&mut self, params: &TcParams) {
        self.params = sanitize(params);
    }

    /// Processes the stereo bus in place.
    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        transport: &TransportSnapshot,
        mods: &ModFrame,
    ) {
        let frames = frames.min(left.len()).min(right.len());
        if frames == 0 || !self.prepared {
            return;
        }
        if !self.params.on {
            self.tail = false;
            self.tail_peak = 0.0;
            return;
        }
        if !self.intensity.is_finite()
            || !self.freeze_amount.is_finite()
            || !self.limiter_gain.is_finite()
            || !self.rms.is_finite()
            || !self.speed[0].is_finite()
            || !self.speed[1].is_finite()
        {
            self.hard_reset();
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
            return;
        }

        let fs = self.sample_rate.max(1.0);
        let dt = frames as f32 / fs;
        let amount = (self.params.amount + mods.collapse).clamp(0.0, 1.0);
        let tempo = tempo_or_fallback(transport);
        self.update_machine(amount, self.params.freeze, dt);
        self.update_duck(self.params.freeze, dt);

        let intensity = self.intensity.clamp(0.0, 1.0);
        let time_ms = delay_ms(self.params.time);
        let base_delay = (time_ms * 0.001 * fs).clamp(1.0, self.delay_l[0].max_delay());
        let feedback = (self.params.feedback * (0.6 + 0.4 * amount)
            + 0.18 * self.freeze_amount
            + 0.10 * (intensity - 0.5))
            .clamp(0.0, MAX_FEEDBACK);
        let diffusion =
            (0.55 * self.params.diffusion * (0.5 + 0.5 * intensity)).clamp(0.0, MAX_ALLPASS);
        let blur = (0.5 * self.params.blur * intensity).clamp(0.0, MAX_ALLPASS);

        let damping_hz = (800.0 + 15_000.0 * (1.0 - self.params.damping).powi(2)).min(fs * 0.45);
        let damping_coeff = (1.0 - (-TAU * damping_hz / fs).exp()).clamp(0.0, 1.0);
        self.damp_l.set_coeff(damping_coeff);
        self.damp_r.set_coeff(damping_coeff);
        let blur_hz = (2_000.0 + 10_000.0 * (1.0 - self.params.blur)).min(fs * 0.45);
        let blur_coeff = (1.0 - (-TAU * blur_hz / fs).exp()).clamp(0.0, 1.0);
        self.blur_lp_l.set_coeff(blur_coeff);
        self.blur_lp_r.set_coeff(blur_coeff);

        // Slow tape drift, 0.05..0.5 Hz from the collapse RNG.
        self.drift_phase = frac(self.drift_phase + self.drift_rate * dt);
        let drift_l = (TAU * self.drift_phase).sin();
        let drift_r = (TAU * (self.drift_phase + 0.25)).sin();
        let speed_l = (1.0 + 0.06 * self.params.pitch_drift * intensity * drift_l).clamp(0.5, 2.0);
        let speed_r = (1.0 + 0.06 * self.params.pitch_drift * intensity * drift_r).clamp(0.5, 2.0);
        let speed_coeff = block_coeff(0.02, frames, fs);
        for (slot, target) in self.speed.iter_mut().zip([
            quantize_speed(speed_l, self.params.pitch_quantize),
            quantize_speed(speed_r, self.params.pitch_quantize),
        ]) {
            *slot += speed_coeff * (target - *slot);
            *slot = slot.clamp(0.5, 2.0);
        }
        let speed = self.speed;

        // Pulse clock: transport when available, otherwise 120 BPM free-run.
        let division = self.params.pulse_division.clamp(0, 8) as usize;
        let cycle_beats = PULSE_DIVISION_BEATS[division];
        if transport.playing && transport.position_valid && transport.pos_beats.is_finite() {
            let position = transport.pos_beats;
            if !self.pulse_last_valid || (position - self.pulse_last_pos).abs() > 1e-9 {
                self.pulse_phase = frac64(position / f64::from(cycle_beats)) as f32;
                self.pulse_last_pos = position;
                self.pulse_last_valid = true;
            }
        } else {
            self.pulse_last_valid = false;
        }
        let pulse_rate = (tempo / 60.0) / cycle_beats;
        let pulse_inc = pulse_rate / fs;

        let freeze_target = if self.params.freeze {
            self.params.freeze_amount
        } else {
            0.0
        };
        let freeze_coeff = (1.0 - (-1.0 / (0.010 * fs)).exp()).clamp(0.0, 1.0);
        let mut freeze_amount = self.freeze_amount;
        let mut pulse_phase = self.pulse_phase;
        let mut peak = 0.0_f32;
        let wet_norm = 1.2;

        for index in 0..frames {
            let dry_l = if left[index].is_finite() {
                left[index]
            } else {
                0.0
            };
            let dry_r = if right[index].is_finite() {
                right[index]
            } else {
                0.0
            };

            freeze_amount += freeze_coeff * (freeze_target - freeze_amount);
            let input_gain = 1.0 - freeze_amount.clamp(0.0, 1.0);
            let mut x_l = dry_l * input_gain;
            let mut x_r = dry_r * input_gain;

            for allpass in &mut self.diffusion_l {
                x_l = allpass.process(x_l, diffusion);
            }
            for allpass in &mut self.diffusion_r {
                x_r = allpass.process(x_r, diffusion);
            }
            if !x_l.is_finite() || !x_r.is_finite() {
                self.hard_reset();
                left[index..frames].fill(0.0);
                right[index..frames].fill(0.0);
                return;
            }

            let distance0_l = (base_delay * speed[0]).clamp(1.0, self.delay_l[0].max_delay());
            let distance1_l =
                (base_delay * 1.07 * speed[0]).clamp(1.0, self.delay_l[1].max_delay());
            let distance0_r = (base_delay * speed[1]).clamp(1.0, self.delay_r[0].max_delay());
            let distance1_r =
                (base_delay * 1.07 * speed[1]).clamp(1.0, self.delay_r[1].max_delay());

            let read0_l = self.delay_l[0].read_hermite(distance0_l);
            let read1_l = self.delay_l[1].read_hermite(distance1_l);
            let read0_r = self.delay_r[0].read_hermite(distance0_r);
            let read1_r = self.delay_r[1].read_hermite(distance1_r);
            let raw_l = 0.65 * read0_l + 0.35 * read1_l;
            let raw_r = 0.65 * read0_r + 0.35 * read1_r;
            if !raw_l.is_finite() || !raw_r.is_finite() {
                self.hard_reset();
                left[index..frames].fill(0.0);
                right[index..frames].fill(0.0);
                return;
            }
            let damped_l = self.damp_l.process(raw_l);
            let damped_r = self.damp_r.process(raw_r);

            let write_l = x_l + feedback * (0.70 * damped_l + 0.30 * damped_r);
            let write_r = x_r + feedback * (0.70 * damped_r + 0.30 * damped_l);
            self.delay_l[0].write(write_l);
            self.delay_l[1].write(write_l);
            self.delay_r[0].write(write_r);
            self.delay_r[1].write(write_r);

            let mut wet_l = damped_l;
            let mut wet_r = damped_r;
            for allpass in &mut self.blur_l {
                wet_l = allpass.process(wet_l, blur);
            }
            for allpass in &mut self.blur_r {
                wet_r = allpass.process(wet_r, blur);
            }
            wet_l = self.blur_lp_l.process(wet_l);
            wet_r = self.blur_lp_r.process(wet_r);

            pulse_phase = frac(pulse_phase + pulse_inc);
            let gate = smooth_pulse(pulse_phase, 0.5, 0.01);
            let pulse_gain =
                1.0 - (self.params.pulse_depth * intensity * (1.0 - gate)).clamp(0.0, 1.0);
            let wet_l = (wet_l * pulse_gain * wet_norm * self.duck_gain).clamp(-4.0, 4.0);
            let wet_r = (wet_r * pulse_gain * wet_norm * self.duck_gain).clamp(-4.0, 4.0);

            let mix = (self.params.mix * intensity).clamp(0.0, 1.0);
            let mut out_l = route_sample(dry_l, wet_l, mix, self.params.routing);
            let mut out_r = route_sample(dry_r, wet_r, mix, self.params.routing);
            if !out_l.is_finite() || !out_r.is_finite() {
                self.hard_reset();
                left[index..frames].fill(0.0);
                right[index..frames].fill(0.0);
                return;
            }
            out_l = self.dc_l.process(out_l.clamp(-4.0, 4.0));
            out_r = self.dc_r.process(out_r.clamp(-4.0, 4.0));

            self.rms += 0.002 * (out_l * out_l + out_r * out_r - self.rms);
            let rms = self.rms.max(0.0).sqrt();
            let target_gain = if rms > 1.5 { 1.5 / rms } else { 1.0 };
            let limiter_coeff = if target_gain < self.limiter_gain {
                1.0 - (-1.0 / (0.001 * fs)).exp()
            } else {
                1.0 - (-1.0 / (0.050 * fs)).exp()
            };
            self.limiter_gain += limiter_coeff.clamp(0.0, 1.0) * (target_gain - self.limiter_gain);
            self.limiter_gain = self.limiter_gain.clamp(0.0, 1.0);
            out_l *= self.limiter_gain;
            out_r *= self.limiter_gain;

            if !out_l.is_finite()
                || !out_r.is_finite()
                || !write_l.is_finite()
                || !write_r.is_finite()
                || !wet_l.is_finite()
                || !wet_r.is_finite()
            {
                self.hard_reset();
                left[index..frames].fill(0.0);
                right[index..frames].fill(0.0);
                return;
            }

            left[index] = flush_denormal(out_l);
            right[index] = flush_denormal(out_r);
            peak = peak.max(wet_l.abs()).max(wet_r.abs());
        }

        self.freeze_amount = freeze_amount;
        self.pulse_phase = pulse_phase;
        self.tail_peak = if peak > self.tail_peak {
            peak
        } else {
            self.tail_peak * 0.98
        };
        self.tail = self.tail_peak > SILENCE_THRESHOLD;
    }

    /// True while the collapse tail is audible.
    #[must_use]
    pub const fn tail_active(&self) -> bool {
        self.tail
    }

    /// Current sample rate.
    #[must_use]
    pub const fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Maximum block size the stage was prepared for.
    #[must_use]
    pub const fn max_block(&self) -> usize {
        self.max_block
    }

    /// Current musical stage.
    #[must_use]
    pub const fn stage(&self) -> CollapseStage {
        self.stage
    }

    /// Smoothed collapse intensity in `0..1`.
    #[must_use]
    pub const fn intensity(&self) -> f32 {
        self.intensity
    }

    /// Number of NaN/Inf recoveries since the last reset.
    #[must_use]
    pub const fn nan_events(&self) -> u32 {
        self.nan_events
    }

    /// `tc_time` mapped to milliseconds (5..500, logarithmic).
    #[must_use]
    pub fn delay_ms(&self) -> f32 {
        delay_ms(self.params.time)
    }

    /// Current drift speed for the left and right delay lines.
    #[must_use]
    pub const fn speeds(&self) -> [f32; 2] {
        self.speed
    }

    /// Current pulse phase in `0..1`.
    #[must_use]
    pub const fn pulse_phase(&self) -> f32 {
        self.pulse_phase
    }

    fn update_machine(&mut self, amount: f32, freeze: bool, dt: f32) {
        let dwell_ok = self.stage_time >= 0.1;
        let mut next = None;
        if freeze {
            if self.stage != CollapseStage::Suspended && dwell_ok {
                next = Some(CollapseStage::Suspended);
            }
        } else {
            match self.stage {
                CollapseStage::Stable => {
                    if amount > 0.38 && dwell_ok {
                        next = Some(CollapseStage::Tension);
                    }
                }
                CollapseStage::Tension => {
                    if amount > 0.62 && dwell_ok {
                        next = Some(CollapseStage::Collapse);
                    } else if amount < 0.30 && dwell_ok {
                        next = Some(CollapseStage::Stable);
                    }
                }
                CollapseStage::Collapse => {
                    if amount > 0.85 && dwell_ok {
                        next = Some(CollapseStage::Suspended);
                    } else if amount < 0.62 && dwell_ok {
                        next = Some(CollapseStage::Tension);
                    }
                }
                CollapseStage::Suspended => {
                    if dwell_ok {
                        if amount >= 0.72 {
                            next = Some(CollapseStage::Collapse);
                        } else {
                            next = Some(CollapseStage::Recovery);
                        }
                    }
                }
                CollapseStage::Recovery => {
                    if amount > 0.38 && dwell_ok {
                        next = Some(CollapseStage::Tension);
                    } else if self.recovery_elapsed >= self.recovery_time() {
                        next = Some(CollapseStage::Stable);
                    }
                }
            }
        }

        if let Some(stage) = next {
            if stage != self.stage {
                if stage == CollapseStage::Recovery {
                    self.recovery_elapsed = 0.0;
                    self.recovery_start = self.intensity;
                }
                self.stage = stage;
                self.stage_time = 0.0;
            }
        } else {
            self.stage_time = (self.stage_time + dt).min(10.0);
        }

        if self.stage == CollapseStage::Recovery {
            self.recovery_elapsed += dt;
        }

        let target = match self.stage {
            CollapseStage::Stable => 0.15 + 0.25 * amount,
            CollapseStage::Tension => 0.45 + 0.25 * amount,
            CollapseStage::Collapse => 0.80 + 0.15 * amount,
            CollapseStage::Suspended => 1.0,
            CollapseStage::Recovery => {
                self.recovery_start * (-self.recovery_elapsed / self.recovery_time()).exp()
            }
        };
        let coeff = block_coeff(0.05, (dt * self.sample_rate) as usize, self.sample_rate);
        self.intensity += coeff * (target.clamp(0.0, 1.0) - self.intensity);
        self.intensity = self.intensity.clamp(0.0, 1.0);
    }

    fn update_duck(&mut self, freeze: bool, dt: f32) {
        if self.freeze_was && !freeze {
            self.duck_remaining = 0.100;
        }
        self.freeze_was = freeze;
        if self.duck_remaining > 0.0 {
            self.duck_remaining = (self.duck_remaining - dt).max(0.0);
            let t = (self.duck_remaining / 0.100).clamp(0.0, 1.0);
            self.duck_gain = 10.0_f32.powf((-5.0 * t) / 20.0);
        } else {
            self.duck_gain = 1.0;
        }
    }

    fn recovery_time(&self) -> f32 {
        (0.5 + 3.5 * self.params.time.clamp(0.0, 1.0)).clamp(0.5, 4.0)
    }

    fn hard_reset(&mut self) {
        let nan_events = self.nan_events.saturating_add(1);
        self.reset();
        self.nan_events = nan_events;
    }
}

impl Default for TemporalCollapse {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
fn route_sample(dry: f32, wet: f32, mix: f32, routing: i32) -> f32 {
    let mix = mix.clamp(0.0, 1.0);
    match routing.clamp(0, 2) {
        0 => (1.0 - mix) * dry + mix * wet,
        1 => dry + mix * wet * 0.7,
        _ => {
            let angle = FRAC_PI_2 * mix;
            angle.cos() * dry + angle.sin() * wet
        }
    }
}

/// Quantizes the tape-drift speed to off/semitone/fifth/octave.
#[inline]
pub(crate) fn quantize_speed(speed: f32, mode: i32) -> f32 {
    let speed = if speed.is_finite() {
        speed.clamp(0.5, 2.0)
    } else {
        1.0
    };
    let step = match mode.clamp(0, 3) {
        0 => return speed,
        1 => 1.0,
        2 => 7.0,
        _ => 12.0,
    };
    let semitones = 12.0 * speed.log2();
    let quantized = (semitones / step).round() * step;
    (2.0_f32.powf(quantized / 12.0)).clamp(0.5, 2.0)
}

#[inline]
fn delay_ms(time: f32) -> f32 {
    let t = if time.is_finite() {
        time.clamp(0.0, 1.0)
    } else {
        0.0
    };
    5.0 * 100.0_f32.powf(t)
}

#[inline]
fn smooth_pulse(phase: f32, duty: f32, edge: f32) -> f32 {
    let p = frac(phase);
    let edge = edge.max(1e-4);
    let duty = duty.clamp(edge, 1.0 - edge);
    let rising = smoothstep((p - (duty - edge)) / (2.0 * edge));
    if p < duty {
        rising
    } else {
        let falling = smoothstep((p - (1.0 - edge)) / edge);
        1.0 - falling
    }
}

#[inline]
fn sanitize(p: &TcParams) -> TcParams {
    let d = TcParams::default();
    TcParams {
        on: p.on,
        amount: finite_or(p.amount, d.amount).clamp(0.0, 1.0),
        freeze: p.freeze,
        freeze_amount: finite_or(p.freeze_amount, d.freeze_amount).clamp(0.0, 1.0),
        time: finite_or(p.time, d.time).clamp(0.0, 1.0),
        feedback: finite_or(p.feedback, d.feedback).clamp(0.0, MAX_FEEDBACK),
        diffusion: finite_or(p.diffusion, d.diffusion).clamp(0.0, 1.0),
        damping: finite_or(p.damping, d.damping).clamp(0.0, 1.0),
        pitch_drift: finite_or(p.pitch_drift, d.pitch_drift).clamp(0.0, 1.0),
        pitch_quantize: p.pitch_quantize.clamp(0, 3),
        pulse_division: p.pulse_division.clamp(0, 8),
        pulse_depth: finite_or(p.pulse_depth, d.pulse_depth).clamp(0.0, 1.0),
        blur: finite_or(p.blur, d.blur).clamp(0.0, 1.0),
        mix: finite_or(p.mix, d.mix).clamp(0.0, 1.0),
        routing: p.routing.clamp(0, 2),
    }
}

#[inline]
fn tempo_or_fallback(transport: &TransportSnapshot) -> f32 {
    if transport.tempo_valid
        && transport.tempo_bpm.is_finite()
        && transport.tempo_bpm > 0.0
        && transport.tempo_bpm <= 1_000.0
    {
        transport.tempo_bpm as f32
    } else {
        120.0
    }
}

#[inline]
fn ms_to_samples(ms: f32, sample_rate: f32) -> usize {
    ((ms * 0.001 * sample_rate).round() as usize).max(4)
}

#[inline]
fn block_coeff(time_seconds: f32, frames: usize, sample_rate: f32) -> f32 {
    if frames == 0 || !time_seconds.is_finite() || time_seconds <= 0.0 {
        return 0.0;
    }
    let x = frames as f32 / (time_seconds * sample_rate.max(1.0));
    (1.0 - (-x).exp()).clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn frac(x: f32) -> f32 {
    if x.is_finite() { x - x.floor() } else { 0.0 }
}

#[inline]
fn frac64(x: f64) -> f64 {
    if x.is_finite() { x - x.floor() } else { 0.0 }
}

#[inline]
fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn transport(pos_beats: f64) -> TransportSnapshot {
        TransportSnapshot {
            playing: true,
            tempo_bpm: 120.0,
            tempo_valid: true,
            pos_beats,
            position_valid: true,
            sample_rate: 48_000.0,
            ..TransportSnapshot::default()
        }
    }

    fn collapse(params: &TcParams) -> TemporalCollapse {
        let mut collapse = TemporalCollapse::new();
        collapse.prepare(48_000.0, 512);
        collapse.set_params(params);
        collapse
    }

    fn render(
        collapse: &mut TemporalCollapse,
        input_l: &[f32],
        input_r: &[f32],
        block: usize,
        tr: &TransportSnapshot,
    ) -> (Vec<f32>, Vec<f32>) {
        let frames = input_l.len();
        let mut left = input_l.to_vec();
        let mut right = input_r.to_vec();
        let mut offset = 0;
        while offset < frames {
            let count = (frames - offset).min(block);
            let mods = ModFrame::default();
            collapse.process(
                &mut left[offset..offset + count],
                &mut right[offset..offset + count],
                count,
                tr,
                &mods,
            );
            offset += count;
        }
        (left, right)
    }

    fn sine(frames: usize, hz: f32, amplitude: f32) -> (Vec<f32>, Vec<f32>) {
        let fs = 48_000.0;
        let left: Vec<f32> = (0..frames)
            .map(|i| amplitude * (TAU * hz * i as f32 / fs).sin())
            .collect();
        let right = left.clone();
        (left, right)
    }

    fn rms(values: &[f32]) -> f32 {
        if values.is_empty() {
            return 0.0;
        }
        (values.iter().map(|v| v * v).sum::<f32>() / values.len() as f32).sqrt()
    }

    #[test]
    fn time_mapping_log() {
        let mut c = TemporalCollapse::new();
        let mut p = TcParams::default();
        for (time, expected) in [(0.0, 5.0), (0.5, 50.0), (1.0, 500.0)] {
            p.time = time;
            c.set_params(&p);
            let actual = c.delay_ms();
            assert!(
                (actual - expected).abs() / expected <= 0.05,
                "time {time}: expected {expected} ms, got {actual}"
            );
        }
    }

    #[test]
    fn routing_gain_laws() {
        // Serial crossfade.
        assert!((route_sample(1.0, 2.0, 0.0, 0) - 1.0).abs() < 1e-6);
        assert!((route_sample(1.0, 2.0, 1.0, 0) - 2.0).abs() < 1e-6);
        assert!((route_sample(1.0, 2.0, 0.5, 0) - 1.5).abs() < 1e-6);
        // Send: dry always passes, wet scaled by 0.7·mix.
        assert!((route_sample(1.0, 2.0, 0.0, 1) - 1.0).abs() < 1e-6);
        assert!((route_sample(1.0, 2.0, 0.5, 1) - (1.0 + 0.7)).abs() < 1e-6);
        // Parallel equal-power endpoints.
        assert!((route_sample(1.0, 2.0, 0.0, 2) - 1.0).abs() < 1e-6);
        assert!((route_sample(1.0, 2.0, 1.0, 2) - 2.0).abs() < 1e-6);
        let mid = route_sample(1.0, 2.0, 0.5, 2);
        assert!(
            (mid - (FRAC_PI_2 * 0.5_f32).cos() - 2.0 * (FRAC_PI_2 * 0.5_f32).sin()).abs() < 1e-6
        );
    }

    #[test]
    fn pitch_quantize() {
        let speed = 1.3_f32;
        assert!((quantize_speed(speed, 0) - speed).abs() < 1e-6);
        for (mode, step) in [(1, 1.0), (2, 7.0), (3, 12.0)] {
            let quantized = quantize_speed(speed, mode);
            let cents = 1200.0 * quantized.log2();
            let remainder = (cents / step).round() * step;
            assert!(
                (cents - remainder).abs() < 0.1,
                "mode {mode}: {cents} cents is not a multiple of {step}"
            );
        }
    }

    #[test]
    fn serial_mix_zero_is_dry() {
        let mut p = TcParams::default();
        p.amount = 1.0;
        p.feedback = 0.0;
        p.diffusion = 0.0;
        p.blur = 0.0;
        p.pulse_depth = 0.0;
        p.time = 0.0;
        p.mix = 0.0;
        p.routing = 0;
        let mut c = collapse(&p);
        c.stage = CollapseStage::Suspended;
        c.intensity = 1.0;
        let frames = 9_600;
        let (in_l, in_r) = sine(frames, 200.0, 0.5);
        let (out_l, _) = render(&mut c, &in_l, &in_r, 256, &transport(0.0));
        // Skip the DC-blocker startup transient and compare after 100 ms.
        let start = 4_800;
        let dry = rms(&in_l[start..]);
        let wet = rms(&out_l[start..]);
        assert!((wet / dry - 1.0).abs() < 0.01, "serial mix 0 must be dry");
    }

    #[test]
    fn routing_outputs_are_finite_and_ordered() {
        let frames = 9_600;
        let (in_l, in_r) = sine(frames, 440.0, 0.3);
        let levels: Vec<f32> = [0, 1, 2]
            .into_iter()
            .map(|routing| {
                let mut p = TcParams::default();
                p.amount = 0.8;
                p.feedback = 0.4;
                p.diffusion = 0.5;
                p.blur = 0.3;
                p.time = 0.3;
                p.mix = 0.7;
                p.routing = routing;
                let mut c = collapse(&p);
                let (out_l, out_r) = render(&mut c, &in_l, &in_r, 512, &transport(0.0));
                assert!(out_l.iter().chain(out_r.iter()).all(|v| v.is_finite()));
                rms(&out_l[4_800..])
            })
            .collect();
        assert!(levels[1] > levels[0], "send should add wet on top of dry");
        assert!(levels.iter().all(|v| v.is_finite() && *v > 0.0));
    }

    #[test]
    fn freeze_mutes_input_and_sustains_tail() {
        let mut p = TcParams::default();
        p.amount = 0.8;
        p.freeze_amount = 1.0;
        p.time = 0.6;
        p.feedback = 0.9;
        p.diffusion = 0.3;
        p.blur = 0.2;
        p.mix = 1.0;
        p.routing = 0;
        let mut c = collapse(&p);
        c.stage = CollapseStage::Suspended;
        c.intensity = 1.0;

        let (in_l, in_r) = sine(24_000, 330.0, 0.5);
        let _ = render(&mut c, &in_l, &in_r, 512, &transport(0.0));

        let mut frozen = TcParams::default();
        frozen.freeze = true;
        frozen.freeze_amount = 1.0;
        frozen.amount = 0.8;
        frozen.time = 0.6;
        frozen.feedback = 0.9;
        frozen.diffusion = 0.3;
        frozen.blur = 0.2;
        frozen.mix = 1.0;
        c.set_params(&frozen);
        let silence = vec![0.0_f32; 24_000];
        c.stage = CollapseStage::Suspended;
        c.intensity = 1.0;
        let (tail_l, _) = render(&mut c, &silence, &silence, 512, &transport(0.0));
        let tail_rms = rms(&tail_l[12_000..]);
        assert!(tail_rms > 1e-5, "frozen tail should be audible: {tail_rms}");
        assert!(c.tail_active());

        // New input while frozen must not enter the delay.
        let (loud_l, loud_r) = sine(9_600, 330.0, 0.8);
        let (blocked_l, _) = render(&mut c, &loud_l, &loud_r, 512, &transport(0.0));
        let blocked_rms = rms(&blocked_l[4_800..]);
        assert!(
            blocked_rms <= tail_rms * 1.5 + 1e-5,
            "freeze should mute input: {blocked_rms} vs {tail_rms}"
        );

        let mut released = frozen;
        released.freeze = false;
        c.set_params(&released);
        c.stage = CollapseStage::Suspended;
        c.intensity = 1.0;
        let (decay_l, _) = render(
            &mut c,
            &vec![0.0; 480_000],
            &vec![0.0; 480_000],
            512,
            &transport(0.0),
        );
        assert!(decay_l.iter().all(|v| v.is_finite()));
        assert!(!c.tail_active(), "tail should decay to silence");
    }

    #[test]
    fn pulse_sync() {
        let mut p = TcParams::default();
        p.amount = 1.0;
        p.freeze = false;
        p.time = 0.0;
        p.feedback = 0.0;
        p.diffusion = 0.0;
        p.blur = 0.0;
        p.pulse_division = 4; // 1/16 = 0.25 beats
        p.pulse_depth = 1.0;
        p.mix = 1.0;
        p.routing = 0;
        let mut c = collapse(&p);
        c.stage = CollapseStage::Suspended;
        c.intensity = 1.0;

        // Warm up so the delay, diffusion and blur chains are filled, then
        // measure one full pulse cycle at 120 BPM: 0.25 beats = 6 000 samples.
        // The first half of the cycle is gated closed, the second half open.
        let frames = 18_000;
        let (in_l, in_r) = sine(frames, 220.0, 0.4);
        c.pulse_last_valid = false;
        let (out_l, _) = render(&mut c, &in_l, &in_r, frames, &transport(0.0));
        let closed = rms(&out_l[12_600..15_000]);
        let open = rms(&out_l[15_200..17_800]);
        assert!(
            open > closed * 2.0,
            "pulse gate should open in the second half: {closed} vs {open}"
        );
    }

    #[test]
    fn feedback_max_stable() {
        let mut p = TcParams::default();
        p.amount = 1.0;
        p.freeze = false;
        p.time = 0.4;
        p.feedback = 0.95;
        p.diffusion = 1.0;
        p.damping = 0.2;
        p.pitch_drift = 1.0;
        p.blur = 1.0;
        p.mix = 1.0;
        p.routing = 0;
        let mut c = collapse(&p);
        c.stage = CollapseStage::Collapse;
        c.intensity = 1.0;

        let frames = 48_000 * 10;
        let (in_l, in_r) = sine(frames, 110.0, 0.5);
        let (out_l, out_r) = render(&mut c, &in_l, &in_r, 256, &transport(0.0));
        assert!(out_l.iter().chain(out_r.iter()).all(|v| v.is_finite()));
        assert_eq!(c.nan_events(), 0);
        let peak = out_l
            .iter()
            .chain(out_r.iter())
            .fold(0.0_f32, |acc, v| acc.max(v.abs()));
        assert!(peak <= 8.0, "feedback runaway: peak {peak}");
    }

    #[test]
    fn nan_injection_resets() {
        let mut p = TcParams::default();
        p.amount = 0.7;
        p.feedback = 0.6;
        p.time = 0.3;
        p.mix = 1.0;
        let mut c = collapse(&p);
        c.stage = CollapseStage::Collapse;
        c.intensity = 1.0;
        let distance = (5.0 * 100.0_f32.powf(p.time) * 0.001 * 48_000.0) as isize;
        let mask = c.delay_l[0].mask as isize;
        let index = (1isize - distance) & mask;
        c.delay_l[0].write = 1;
        c.delay_l[0].buffer[index as usize] = f32::NAN;

        let mut left = vec![0.3_f32; 256];
        let mut right = vec![0.3_f32; 256];
        c.process(
            &mut left,
            &mut right,
            256,
            &transport(0.0),
            &ModFrame::default(),
        );
        assert!(left.iter().all(|v| *v == 0.0));
        assert!(right.iter().all(|v| *v == 0.0));
        assert_eq!(c.nan_events(), 1);
        assert!(c.delay_l[0].buffer.iter().all(|v| v.is_finite()));

        let mut left = vec![0.3_f32; 256];
        let mut right = vec![0.3_f32; 256];
        c.process(
            &mut left,
            &mut right,
            256,
            &transport(0.0),
            &ModFrame::default(),
        );
        assert!(left.iter().chain(right.iter()).all(|v| v.is_finite()));
        assert!(left.iter().any(|v| *v != 0.0));
    }

    #[test]
    fn tail_active_tracks_the_tail() {
        let mut p = TcParams::default();
        p.amount = 0.6;
        p.time = 0.5;
        p.feedback = 0.7;
        p.diffusion = 0.4;
        p.blur = 0.3;
        p.mix = 1.0;
        p.routing = 0;
        let mut c = collapse(&p);
        c.stage = CollapseStage::Collapse;
        c.intensity = 0.9;
        assert!(!c.tail_active());

        let (in_l, in_r) = sine(9_600, 440.0, 0.4);
        let _ = render(&mut c, &in_l, &in_r, 512, &transport(0.0));
        assert!(c.tail_active());

        let silence = vec![0.0_f32; 480_000];
        let _ = render(&mut c, &silence, &silence, 512, &transport(0.0));
        assert!(!c.tail_active());
    }

    #[test]
    fn diffusion_energy_is_finite_and_audible() {
        let mut tail_frames = Vec::new();
        for diffusion in [0.0_f32, 1.0] {
            let mut p = TcParams::default();
            p.amount = 0.8;
            p.time = 0.4;
            p.feedback = 0.55;
            p.diffusion = diffusion;
            p.blur = 0.5;
            p.mix = 1.0;
            p.routing = 0;
            let mut c = collapse(&p);
            c.stage = CollapseStage::Collapse;
            c.intensity = 0.9;
            let mut impulse_l = vec![0.0_f32; 48_000];
            let mut impulse_r = vec![0.0_f32; 48_000];
            impulse_l[0] = 0.8;
            impulse_r[0] = 0.8;
            let (out_l, out_r) = render(&mut c, &impulse_l, &impulse_r, 512, &transport(0.0));
            assert!(out_l.iter().chain(out_r.iter()).all(|v| v.is_finite()));
            assert!(
                rms(&out_l[4_800..]) > 1e-6,
                "diffusion should spread energy"
            );
            tail_frames.push(if c.tail_active() { 1 } else { 0 });
        }
        assert!(tail_frames.iter().all(|v| *v == 1));
    }

    #[test]
    fn musical_stage_transitions() {
        let mut c = TemporalCollapse::new();
        c.prepare(48_000.0, 512);
        let mut p = TcParams::default();
        p.time = 0.35;
        let mut seen = [false; 5];
        let mut left = vec![0.0_f32; 512];
        let mut right = vec![0.0_f32; 512];
        let tr = transport(0.0);

        for step in 0..=100 {
            p.amount = step as f32 / 100.0;
            c.set_params(&p);
            for _ in 0..2 {
                c.process(&mut left, &mut right, 512, &tr, &ModFrame::default());
            }
            seen[match c.stage() {
                CollapseStage::Stable => 0,
                CollapseStage::Tension => 1,
                CollapseStage::Collapse => 2,
                CollapseStage::Suspended => 3,
                CollapseStage::Recovery => 4,
            }] = true;
        }
        assert!(seen[0] && seen[1] && seen[2] && seen[3]);
        assert!(c.intensity() > 0.8);

        p.freeze = true;
        p.amount = 0.9;
        c.set_params(&p);
        for _ in 0..12 {
            c.process(&mut left, &mut right, 512, &tr, &ModFrame::default());
        }
        assert_eq!(c.stage(), CollapseStage::Suspended);

        p.freeze = false;
        p.amount = 0.1;
        c.set_params(&p);
        for _ in 0..4 {
            c.process(&mut left, &mut right, 512, &tr, &ModFrame::default());
        }
        assert_eq!(c.stage(), CollapseStage::Recovery);
        for _ in 0..200 {
            c.process(&mut left, &mut right, 512, &tr, &ModFrame::default());
        }
        assert_eq!(c.stage(), CollapseStage::Stable);
    }

    #[test]
    fn nan_and_extreme_params_are_safe() {
        let mut c = TemporalCollapse::new();
        c.prepare(f32::NAN, 0);
        let mut p = TcParams::default();
        p.amount = f32::NAN;
        p.time = f32::INFINITY;
        p.feedback = 9.0;
        p.diffusion = 9.0;
        p.blur = f32::NAN;
        p.pitch_quantize = 99;
        p.pulse_division = 99;
        p.routing = 99;
        c.set_params(&p);
        let mut left = vec![0.25_f32; 1_024];
        let mut right = vec![-0.25_f32; 1_024];
        c.process(
            &mut left,
            &mut right,
            1_024,
            &TransportSnapshot::default(),
            &ModFrame::default(),
        );
        assert!(left.iter().chain(right.iter()).all(|v| v.is_finite()));
        assert_eq!(c.nan_events(), 0);
    }

    #[test]
    fn process_cpu_budget() {
        let mut p = TcParams::default();
        p.amount = 0.6;
        p.feedback = 0.7;
        p.diffusion = 0.8;
        p.blur = 0.6;
        p.time = 0.4;
        let mut c = collapse(&p);
        c.stage = CollapseStage::Collapse;
        c.intensity = 0.9;
        let frames = 48_000 * 10;
        let (in_l, in_r) = sine(frames, 330.0, 0.3);
        let started = Instant::now();
        let (out_l, out_r) = render(&mut c, &in_l, &in_r, 256, &transport(0.0));
        let elapsed = started.elapsed().as_secs_f32();
        assert!(out_l.iter().chain(out_r.iter()).all(|v| v.is_finite()));
        // 10 s of stereo audio; a generous ceiling keeps CI stable while still
        // catching an accidental per-sample allocation or pathological loop.
        assert!(elapsed < 5.0, "TC CPU budget exceeded: {elapsed}s");
    }
}
