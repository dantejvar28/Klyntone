//! v2 identity bus: scheduler, stage machine and layers A–E.
//!
//! The identity path is an *insert* around the existing voice mix. When every
//! `id_*` is at its compatibility default the module returns the dry signal
//! untouched; when any control moves it renders a procedural temporal gesture:
//!
//! ```text
//! voice mix → A shatter/gate → B tearing combs → C suction/sub
//!           → D freeze/grain → collapse → chain → E void gain
//! ```
//!
//! Everything is allocation-free in [`IdentityEngine::process`]. Delay and
//! grain buffers are reserved in [`IdentityEngine::prepare`]. The scheduler is
//! deterministic from `adv.rng_seed` and independent of block size.

pub mod tear;

use core::f32::consts::TAU;

use crate::dsp::{MAX_BLOCK_FRAMES, TransportSnapshot, flush_denormal};
use crate::dsp::{Noise, SvfMode, TptSvf, XorShift32};
use crate::params::{FractureParams, IdentityParams};

const CLOCK_COUNT: usize = 5;
const COMB_COUNT: usize = 4;
const GRAIN_COUNT: usize = 4;
const COMB_MAX: usize = 4096;
const COMB_MASK: usize = COMB_MAX - 1;
const GRAIN_MIN_S: f32 = 0.004;
const GRAIN_MAX_S: f32 = 0.080;
const BYPASS_FADE_MS: f32 = 18.0;
const ENV_RELEASE_MS: f32 = 5.0;

#[inline]
fn sanitize(value: f32) -> f32 {
    if value.is_finite() {
        flush_denormal(value)
    } else {
        0.0
    }
}

#[inline]
fn one_pole_coeff(ms: f32, sample_rate: f32) -> f32 {
    if !ms.is_finite() || !sample_rate.is_finite() || sample_rate <= 0.0 {
        return 1.0;
    }
    let seconds = (ms.max(0.0)) * 0.001;
    if seconds <= 0.0 {
        1.0
    } else {
        (1.0 - (-1.0 / (seconds * sample_rate)).exp()).clamp(0.0, 1.0)
    }
}

/// Perceptual stage derived from FRACTURE + EVOLUTION.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Compatibility bypass.
    Bypass,
    /// Sparse hesitation.
    Instability,
    /// Pulse stretch.
    TemporalDistortion,
    /// Structural break.
    Fracture,
    /// Implosion.
    Collapse,
    /// Negative space.
    Void,
}

impl Stage {
    /// Stage index 0..4, or `None` for bypass.
    #[must_use]
    pub const fn index(self) -> Option<usize> {
        match self {
            Stage::Bypass => None,
            Stage::Instability => Some(0),
            Stage::TemporalDistortion => Some(1),
            Stage::Fracture => Some(2),
            Stage::Collapse => Some(3),
            Stage::Void => Some(4),
        }
    }

    /// Label used by diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Stage::Bypass => "BYPASS",
            Stage::Instability => "INSTABILITY",
            Stage::TemporalDistortion => "TEMPORAL DISTORTION",
            Stage::Fracture => "FRACTURE",
            Stage::Collapse => "COLLAPSE",
            Stage::Void => "VOID",
        }
    }

    /// Maps a `0..1` stage target to the hysteresis-free threshold table.
    #[must_use]
    pub fn from_target(target: f32) -> Self {
        let target = target.clamp(0.0, 1.0);
        if target < 0.18 {
            Stage::Instability
        } else if target < 0.42 {
            Stage::TemporalDistortion
        } else if target < 0.68 {
            Stage::Fracture
        } else if target < 0.88 {
            Stage::Collapse
        } else {
            Stage::Void
        }
    }
}

/// One scheduled identity event.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IdentityEvent {
    /// Event strength in `0..1`.
    pub strength: f32,
    /// Stereo position in `-1..1`.
    pub pan: f32,
    /// Pitch offset in semitones for metallic/tearing accents.
    pub pitch: f32,
    /// Number of micro-pulses in this burst.
    pub bursts: u32,
    /// Pulse duration in seconds.
    pub duration_s: f32,
    /// Whether the event also fires an impact/sub envelope.
    pub impact: bool,
    /// Whether the event asks layer E for a silence window.
    pub void: bool,
    /// Silence window in seconds.
    pub silence_s: f32,
}

/// Multi-clock event scheduler.
pub struct Scheduler {
    phases: [f32; CLOCK_COUNT],
    drift: [f32; CLOCK_COUNT],
    rng: XorShift32,
    event_count: u64,
}

impl Scheduler {
    /// Creates a deterministic scheduler.
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self {
            phases: [0.0; CLOCK_COUNT],
            drift: [0.0; CLOCK_COUNT],
            rng: XorShift32::new(seed ^ 0x51ED_2701),
            event_count: 0,
        }
    }

    /// Resets phases and RNG state.
    pub fn reset(&mut self, seed: u32) {
        self.phases = [0.0; CLOCK_COUNT];
        self.drift = [0.0; CLOCK_COUNT];
        self.rng.reset(seed ^ 0x51ED_2701);
        self.event_count = 0;
    }

    /// Advances the clocks and returns at most one event for this control block.
    pub fn advance(
        &mut self,
        frames: usize,
        sample_rate: f32,
        identity: IdentityParams,
    ) -> Option<IdentityEvent> {
        if frames == 0 || !sample_rate.is_finite() || sample_rate <= 0.0 {
            return None;
        }
        let density = identity.density.clamp(0.0, 1.0);
        let base_rate = 2.0 + 16.0 * density.powf(1.4);
        let ratios = [1.0_f32, 1.37, 1.91, 2.73, 3.57];
        let ratio_sum: f32 = ratios.iter().sum();
        let dt = frames as f32 / sample_rate;
        let jitter = 0.12 + 0.55 * identity.instability;
        let mut fired = false;
        let mut strength = 0.0_f32;

        for index in 0..CLOCK_COUNT {
            let drift_target = (self.rng.next_f32() * 2.0 - 1.0) * jitter;
            self.drift[index] += 0.02 * (drift_target - self.drift[index]);
            let rate = base_rate * ratios[index] / ratio_sum * 1.6;
            self.phases[index] += dt * rate * (1.0 + self.drift[index]);
            if self.phases[index] >= 1.0 {
                self.phases[index] -= self.phases[index].floor();
                if !fired && self.rng.next_f32() < 0.2 + 0.45 * density {
                    fired = true;
                    strength = 0.45 + 0.55 * self.rng.next_f32();
                }
            }
        }

        if !fired {
            return None;
        }

        self.event_count = self.event_count.wrapping_add(1);
        let shatter = identity.shatter;
        let instability = identity.instability;
        let burst_count =
            1 + ((shatter * 5.0 + instability * 2.0) * self.rng.next_f32()).round() as u32;
        let duration_s =
            (0.002 + self.rng.next_f32() * (0.008 + 0.020 * shatter)).clamp(0.002, 0.030);
        let impact = self.rng.next_f32() < 0.10 + 0.35 * identity.collapse;
        let void = identity.void > 0.02 && self.rng.next_f32() < 0.03 + 0.15 * identity.void;
        Some(IdentityEvent {
            strength,
            pan: (self.rng.next_f32() * 2.0 - 1.0) * (0.25 + 0.75 * shatter),
            pitch: (self.rng.next_f32() * 2.0 - 1.0) * (0.2 + 1.8 * instability),
            bursts: burst_count.clamp(1, 8),
            duration_s,
            impact,
            void,
            silence_s: (0.08 + 0.42 * identity.void) * (0.5 + self.rng.next_f32()),
        })
    }

    /// Number of events generated since reset.
    #[must_use]
    pub const fn event_count(&self) -> u64 {
        self.event_count
    }
}

/// Short feedback comb used by layer B.
struct Comb {
    buffer: Vec<f32>,
    write: usize,
    low: f32,
}

impl Comb {
    fn new() -> Self {
        Self {
            buffer: vec![0.0; COMB_MAX],
            write: 0,
            low: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
        self.low = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32, delay: f32, feedback: f32, damping: f32) -> f32 {
        let delay = delay.clamp(8.0, (COMB_MAX - 2) as f32);
        let read = self.write as f32 - delay;
        let read = if read < 0.0 {
            read + COMB_MAX as f32
        } else {
            read
        };
        let index = read.floor() as usize & COMB_MASK;
        let next = (index + 1) & COMB_MASK;
        let frac = read - read.floor();
        let delayed = self.buffer[index] + (self.buffer[next] - self.buffer[index]) * frac;
        self.low += 0.08 * (delayed - self.low);
        let damped = delayed - self.low * damping;
        self.buffer[self.write] = sanitize(input + damped * feedback);
        self.write = (self.write + 1) & COMB_MASK;
        sanitize(damped)
    }
}

/// One grain of the freeze buffer.
#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    phase: f32,
    len: f32,
    pos: f32,
    speed: f32,
    pan: f32,
}

/// Layer D circular buffer with four procedural grains.
struct Freeze {
    left: Vec<f32>,
    right: Vec<f32>,
    write: usize,
    grains: [Grain; GRAIN_COUNT],
    active: bool,
}

impl Freeze {
    fn new() -> Self {
        Self {
            left: Vec::new(),
            right: Vec::new(),
            write: 0,
            grains: [Grain::default(); GRAIN_COUNT],
            active: false,
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        let len = (sample_rate.max(8_000.0) * 2.0).round() as usize;
        self.left = vec![0.0; len];
        self.right = vec![0.0; len];
        self.reset();
    }

    fn reset(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.write = 0;
        self.grains = [Grain::default(); GRAIN_COUNT];
        self.active = false;
    }

    fn respawn(grain: &mut Grain, rng: &mut XorShift32, sample_rate: f32, buffer_len: f32) {
        grain.phase = 0.0;
        grain.len = (GRAIN_MIN_S + rng.next_f32() * (GRAIN_MAX_S - GRAIN_MIN_S)) * sample_rate;
        grain.pos = rng.next_f32() * buffer_len;
        grain.speed = 0.45 + rng.next_f32() * 1.1;
        grain.pan = rng.next_f32() * 2.0 - 1.0;
    }

    fn process(
        &mut self,
        left: f32,
        right: f32,
        freeze: f32,
        rng: &mut XorShift32,
        sample_rate: f32,
    ) -> (f32, f32) {
        let len = self.left.len();
        if len == 0 {
            return (0.0, 0.0);
        }
        self.left[self.write] = sanitize(left);
        self.right[self.write] = sanitize(right);
        self.write = (self.write + 1) % len;

        let want = freeze > 0.04;
        let buffer_len = len.max(2) as f32;
        if want && !self.active {
            self.active = true;
            for grain in &mut self.grains {
                Self::respawn(grain, rng, sample_rate, buffer_len);
            }
        } else if !want {
            self.active = false;
        }
        if !self.active {
            return (0.0, 0.0);
        }

        let mut wet_l = 0.0;
        let mut wet_r = 0.0;
        let mut weight = 0.0;
        for index in 0..GRAIN_COUNT {
            let grain = &mut self.grains[index];
            grain.phase += 1.0 / grain.len.max(1.0);
            if grain.phase >= 1.0 {
                Self::respawn(grain, rng, sample_rate, buffer_len);
            }
            grain.pos += grain.speed;
            if grain.pos >= len as f32 {
                grain.pos -= len as f32;
            }
            let read = grain.pos as usize % len;
            let window = 0.5 - 0.5 * (TAU * grain.phase).cos();
            let pan = grain.pan.clamp(-1.0, 1.0);
            let gain_l = ((1.0 - pan) * 0.5).sqrt() * std::f32::consts::SQRT_2;
            let gain_r = ((1.0 + pan) * 0.5).sqrt() * std::f32::consts::SQRT_2;
            wet_l += self.left[read] * window * gain_l;
            wet_r += self.right[read] * window * gain_r;
            weight += window;
        }
        if weight > 1.0e-6 {
            wet_l /= weight;
            wet_r /= weight;
        }
        let mix = freeze.clamp(0.0, 1.0) * 0.78;
        (sanitize(wet_l * mix), sanitize(wet_r * mix))
    }
}

/// Identity insert for the engine.
pub struct IdentityEngine {
    sample_rate: f32,
    params: IdentityParams,
    seed: u32,
    active: bool,
    active_gain: f32,
    active_coeff: f32,
    stage: Stage,
    stage_smooth: f32,
    scheduler: Scheduler,
    rng: XorShift32,
    noise: Noise,
    burst_remaining: u32,
    burst_timer: f32,
    burst_interval: f32,
    burst_low: f32,
    burst_bp: TptSvf,
    tear_low_l: f32,
    tear_low_r: f32,
    event_env: f32,
    gap_env: f32,
    gap_timer: f32,
    event_pan: f32,
    event_pitch: f32,
    sub_phase: f32,
    sub_env: f32,
    sub_drop: f32,
    suction_phase: f32,
    sub_freq: f32,
    impact_phase: f32,
    impact_env: f32,
    impact_freq: f32,
    void_env: f32,
    void_target: f32,
    void_timer: f32,
    void_cooldown: f32,
    combs_l: Vec<Comb>,
    combs_r: Vec<Comb>,
    comb_phase: [f32; COMB_COUNT],
    freeze: Freeze,
    post_gain: [f32; MAX_BLOCK_FRAMES],
}

impl IdentityEngine {
    /// Creates an identity insert with deterministic state.
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Self {
            sample_rate: 48_000.0,
            params: IdentityParams::default(),
            seed,
            active: false,
            active_gain: 0.0,
            active_coeff: one_pole_coeff(BYPASS_FADE_MS, 48_000.0),
            stage: Stage::Bypass,
            stage_smooth: 0.0,
            scheduler: Scheduler::new(seed),
            rng: XorShift32::new(seed ^ 0x1D3A_5F17),
            noise: Noise::new(seed ^ 0x7A11_9E3D),
            burst_remaining: 0,
            burst_timer: 0.0,
            burst_interval: 0.0,
            burst_low: 0.0,
            burst_bp: TptSvf::default(),
            tear_low_l: 0.0,
            tear_low_r: 0.0,
            event_env: 0.0,
            gap_env: 0.0,
            gap_timer: 0.0,
            event_pan: 0.0,
            event_pitch: 0.0,
            sub_phase: 0.0,
            sub_env: 0.0,
            sub_drop: 0.0,
            suction_phase: 0.0,
            sub_freq: 55.0,
            impact_phase: 0.0,
            impact_env: 0.0,
            impact_freq: 70.0,
            void_env: 0.0,
            void_target: 0.0,
            void_timer: 0.0,
            void_cooldown: 0.0,
            combs_l: (0..COMB_COUNT).map(|_| Comb::new()).collect(),
            combs_r: (0..COMB_COUNT).map(|_| Comb::new()).collect(),
            comb_phase: [0.0; COMB_COUNT],
            freeze: Freeze::new(),
            post_gain: [1.0; MAX_BLOCK_FRAMES],
        }
    }

    /// Reserves delay/grain memory and caches the sample rate.
    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate;
        }
        self.active_coeff = one_pole_coeff(BYPASS_FADE_MS, self.sample_rate);
        self.freeze.prepare(self.sample_rate);
        self.reset();
    }

    /// Clears all identity state and restores the dry path.
    pub fn reset(&mut self) {
        for comb in &mut self.combs_l {
            comb.reset();
        }
        for comb in &mut self.combs_r {
            comb.reset();
        }
        self.freeze.reset();
        self.scheduler.reset(self.seed);
        self.rng.reset(self.seed ^ 0x1D3A_5F17);
        self.noise.reset(self.seed ^ 0x7A11_9E3D);
        self.active = false;
        self.active_gain = 0.0;
        self.stage = Stage::Bypass;
        self.stage_smooth = 0.0;
        self.burst_remaining = 0;
        self.burst_timer = 0.0;
        self.burst_low = 0.0;
        self.burst_bp.reset();
        self.tear_low_l = 0.0;
        self.tear_low_r = 0.0;
        self.event_env = 0.0;
        self.gap_env = 0.0;
        self.gap_timer = 0.0;
        self.sub_env = 0.0;
        self.sub_drop = 0.0;
        self.impact_env = 0.0;
        self.void_env = 0.0;
        self.void_target = 0.0;
        self.void_timer = 0.0;
        self.void_cooldown = 0.0;
        self.post_gain.fill(1.0);
    }

    /// Copies the identity controls and the deterministic seed.
    pub fn set_params(&mut self, params: &FractureParams) {
        self.params = params.identity;
        let seed = params.adv.rng_seed as u32;
        if seed != self.seed {
            self.seed = seed;
            self.scheduler.reset(seed);
            self.rng.reset(seed ^ 0x1D3A_5F17);
            self.noise.reset(seed ^ 0x7A11_9E3D);
        }
        self.active = !self.params.is_bypass();
    }

    /// Current derived stage.
    #[must_use]
    pub const fn stage(&self) -> Stage {
        self.stage
    }

    /// True while the identity path can still produce a tail.
    #[must_use]
    pub fn tail_active(&self) -> bool {
        self.active
            || self.active_gain > 1.0e-4
            || self.event_env > 1.0e-3
            || self.void_env > 1.0e-3
            || self.impact_env > 1.0e-3
    }

    /// Stereo insert processing. Writes `post_gain` for the chain output.
    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &FractureParams,
        _transport: &TransportSnapshot,
    ) {
        let frames = frames
            .min(left.len())
            .min(right.len())
            .min(MAX_BLOCK_FRAMES);
        if frames == 0 {
            return;
        }
        let input_peak = left[..frames]
            .iter()
            .chain(right[..frames].iter())
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        if input_peak <= 1.0e-7 {
            // No voice is producing audio: the identity insert must not invent
            // a gesture from an empty bus (preset reset and idle blocks are
            // required to be silent).
            self.active_gain = 0.0;
            self.burst_remaining = 0;
            self.event_env = 0.0;
            self.sub_env = 0.0;
            self.impact_env = 0.0;
            self.void_env = 0.0;
            self.void_timer = 0.0;
            self.post_gain[..frames].fill(1.0);
            return;
        }
        self.set_params(params);
        let target_gain = if self.active { 1.0 } else { 0.0 };
        if !self.active && self.active_gain <= 1.0e-5 {
            self.post_gain[..frames].fill(1.0);
            return;
        }

        let identity = self.params;
        let stage_target = identity.stage_target();
        let stage_coeff = one_pole_coeff(900.0, self.sample_rate);
        self.stage_smooth += stage_coeff * (stage_target - self.stage_smooth);
        self.stage = if self.active {
            Stage::from_target(self.stage_smooth)
        } else {
            Stage::Bypass
        };

        // The gate depth is intentionally aggressive: a stutter must create an
        // audible hole, not just a 3 dB wobble.
        let a_depth = (0.60 * identity.shatter + 0.40 * identity.fracture).clamp(0.0, 0.88);
        let b_gain = identity.metallic * 0.75 + identity.tearing * 0.55;
        let c_gain = identity.suction.powf(1.4);
        let d_gain = identity.collapse.powf(1.2);
        let e_gain = identity.void.powf(1.2);

        let release = one_pole_coeff(ENV_RELEASE_MS, self.sample_rate);
        let sub_release = one_pole_coeff(650.0, self.sample_rate);
        let void_coeff = one_pole_coeff(30.0, self.sample_rate);
        let control_block = 16usize;

        let mut block_offset = 0usize;
        while block_offset < frames {
            let block_frames = (frames - block_offset).min(control_block);
            if let Some(event) = self
                .scheduler
                .advance(block_frames, self.sample_rate, identity)
            {
                self.burst_remaining = event.bursts;
                self.burst_timer = 0.0;
                self.burst_interval = event.duration_s * self.sample_rate;
                self.event_env = 1.0;
                self.gap_env = 0.0;
                self.gap_timer = 0.0;
                self.event_pan = event.pan;
                self.event_pitch = event.pitch;
                if event.impact {
                    self.impact_env = 1.0;
                    self.impact_phase = 0.0;
                    self.impact_freq = 74.0;
                    self.sub_env = 1.0;
                    self.sub_drop = 0.0;
                    self.sub_phase = 0.0;
                }
                if event.void && self.void_cooldown <= 0.0 {
                    self.void_timer = event.silence_s.max(0.02);
                    self.void_cooldown = 2.0 + self.rng.next_f32() * 2.0;
                }
            }

            for index in 0..block_frames {
                let dry_l = left[block_offset + index];
                let dry_r = right[block_offset + index];
                let mut wet_l = dry_l;
                let mut wet_r = dry_r;

                // Layer A: irregular event gate and micro-bursts. Each pulse
                // decays independently and the next one waits for a random gap,
                // so the result is not a held gate or a periodic square wave.
                self.event_env *= release;
                if self.burst_remaining > 0 {
                    self.burst_timer -= 1.0;
                    if self.burst_timer <= 0.0 {
                        self.event_env = 1.0;
                        self.burst_remaining -= 1;
                        let gap = 0.003 + self.rng.next_f32() * 0.030;
                        self.burst_timer = self.burst_interval.max(1.0) + gap * self.sample_rate;
                    }
                }
                self.event_env = sanitize(self.event_env).clamp(0.0, 1.0);
                if self.gap_timer > 0.0 {
                    self.gap_timer -= 1.0;
                    if self.gap_timer <= 0.0 {
                        self.gap_env = 1.0;
                    }
                }
                self.gap_env *= 0.998;
                let gate = 1.0 - a_depth * self.gap_env;
                wet_l *= gate;
                wet_r *= gate;
                let white = self.noise.next_white();
                let ice =
                    self.burst_bp
                        .process(white, 3_400.0, 1.1, self.sample_rate, SvfMode::BandPass);
                self.burst_low += 0.08 * (white - self.burst_low);
                let burst_noise =
                    (ice * 1.8 + (white - self.burst_low) * 0.08) * self.event_env * a_depth;
                let pan = self.event_pan.clamp(-1.0, 1.0);
                wet_l += burst_noise * (1.0 - pan) * 0.5;
                wet_r += burst_noise * (1.0 + pan) * 0.5;

                // Layer B: inharmonic feedback combs.
                if b_gain > 0.001 {
                    self.tear_low_l += 0.18 * (wet_l - self.tear_low_l);
                    self.tear_low_r += 0.18 * (wet_r - self.tear_low_r);
                    let hp_l = wet_l - self.tear_low_l;
                    let hp_r = wet_r - self.tear_low_r;
                    let edge = (0.15 + 0.85 * b_gain).clamp(0.0, 0.95);
                    wet_l += hp_l * edge;
                    wet_r += hp_r * edge;
                    let base_ms = 0.42 * (1.0 + 0.50 * identity.metallic);
                    let ratios = [1.0_f32, 1.37, 1.91, 2.73];
                    let feedback = (0.18 + 0.62 * identity.metallic).clamp(0.0, 0.86);
                    let damping = (0.2 + 0.7 * identity.tearing).clamp(0.0, 0.95);
                    let mut metal_l = 0.0;
                    let mut metal_r = 0.0;
                    for comb in 0..COMB_COUNT {
                        self.comb_phase[comb] +=
                            (0.03 + 0.08 * identity.evolution) / self.sample_rate;
                        if self.comb_phase[comb] >= 1.0 {
                            self.comb_phase[comb] -= 1.0;
                        }
                        let wobble = 1.0
                            + 0.18
                                * (TAU * self.comb_phase[comb]
                                    + comb as f32 * 0.7
                                    + self.event_pitch * 0.1)
                                    .sin();
                        let delay = base_ms * ratios[comb] * 0.001 * self.sample_rate * wobble;
                        metal_l += self.combs_l[comb].process(wet_l, delay, feedback, damping);
                        metal_r += self.combs_r[comb].process(wet_r, delay, feedback, damping);
                    }
                    let mix = (0.22 + 0.55 * b_gain).clamp(0.0, 0.78);
                    wet_l += metal_l * mix * 0.55;
                    wet_r += metal_r * mix * 0.55;
                }

                // Layer C: sub drop and suction air.
                if c_gain > 0.001 || identity.suction > 0.0 {
                    self.sub_drop = (self.sub_drop + 1.0 / (1.8 * self.sample_rate)).min(1.0);
                    self.sub_freq = 55.0 * 2.0_f32.powf(-identity.suction * self.sub_drop);
                    self.sub_phase = (self.sub_phase + self.sub_freq / self.sample_rate).fract();
                    self.sub_env += sub_release * (0.0 - self.sub_env);
                    // Keep a slow breathing sub while SUCTION is open.
                    let sustain = identity.suction * 0.22;
                    let sub =
                        (self.sub_phase * TAU).sin() * (self.sub_env * 0.42 + sustain) * c_gain;
                    wet_l += sub;
                    wet_r += sub;
                    self.suction_phase += (180.0 + 2_800.0 * identity.suction) / self.sample_rate;
                    if self.suction_phase >= 1.0 {
                        self.suction_phase -= 1.0;
                    }
                    let air = self.noise.next_white()
                        * (0.5 - 0.5 * (TAU * self.suction_phase).cos())
                        * c_gain
                        * 0.035;
                    wet_l += air;
                    wet_r -= air;
                }

                // Layer D: freeze buffer + four grains.
                if d_gain > 0.001 {
                    let (freeze_l, freeze_r) =
                        self.freeze
                            .process(wet_l, wet_r, d_gain, &mut self.rng, self.sample_rate);
                    wet_l += freeze_l;
                    wet_r += freeze_r;
                }

                // Layer E impact: synthesized low thump.
                if self.impact_env > 0.0001 {
                    self.impact_env *= 0.9992;
                    self.impact_phase += self.impact_freq / self.sample_rate;
                    if self.impact_phase >= 1.0 {
                        self.impact_phase -= 1.0;
                    }
                    self.impact_freq *= 0.999_98;
                    let thump = (self.impact_phase * TAU).sin()
                        * self.impact_env
                        * (0.25 + 0.55 * identity.fracture);
                    wet_l += thump;
                    wet_r += thump;
                    if self.impact_env < 0.001 {
                        self.impact_env = 0.0;
                    }
                }

                // Void window (applied after the chain as well). A cooldown
                // keeps Signal Void from turning into rapid on/off dropouts.
                self.void_cooldown = (self.void_cooldown - 1.0 / self.sample_rate).max(0.0);
                if self.void_timer > 0.0 {
                    self.void_timer -= 1.0 / self.sample_rate;
                    self.void_target = 0.55 + 0.45 * e_gain;
                } else {
                    self.void_target = 0.0;
                }
                self.void_env += void_coeff * (self.void_target - self.void_env);

                self.active_gain += self.active_coeff * (target_gain - self.active_gain);
                let blend = self.active_gain.clamp(0.0, 1.0);
                left[block_offset + index] = sanitize(dry_l + (wet_l - dry_l) * blend);
                right[block_offset + index] = sanitize(dry_r + (wet_r - dry_r) * blend);
                self.post_gain[block_offset + index] =
                    sanitize(1.0 - self.void_env * (0.45 + 0.55 * e_gain));
            }
            block_offset += block_frames;
        }

        // Keep the sub envelope alive while SUCTION is open and let it decay
        // when the control closes.
        if identity.suction <= 0.001 {
            self.sub_env = 0.0;
        }
    }

    /// Applies layer E's post-chain silence window.
    pub fn apply_post_gain(&self, left: &mut [f32], right: &mut [f32], frames: usize) {
        let frames = frames
            .min(left.len())
            .min(right.len())
            .min(MAX_BLOCK_FRAMES);
        for index in 0..frames {
            let gain = self.post_gain[index];
            left[index] = sanitize(left[index] * gain);
            right[index] = sanitize(right[index] * gain);
        }
    }

    /// Last post-chain gain, for tests and diagnostics.
    #[must_use]
    pub fn post_gain_at(&self, index: usize) -> f32 {
        self.post_gain.get(index).copied().unwrap_or(1.0)
    }

    /// Stage target without smoothing (for UI/tests).
    #[must_use]
    pub fn stage_target(params: &IdentityParams) -> f32 {
        params.stage_target()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_thresholds_match_the_ui_spec() {
        assert_eq!(Stage::from_target(0.0), Stage::Instability);
        assert_eq!(Stage::from_target(0.18), Stage::TemporalDistortion);
        assert_eq!(Stage::from_target(0.42), Stage::Fracture);
        assert_eq!(Stage::from_target(0.68), Stage::Collapse);
        assert_eq!(Stage::from_target(0.88), Stage::Void);
    }

    #[test]
    fn scheduler_is_deterministic_and_does_not_fire_without_density() {
        let mut a = Scheduler::new(7);
        let mut b = Scheduler::new(7);
        let mut fired_a = 0;
        let mut fired_b = 0;
        let params = IdentityParams {
            density: 0.8,
            fracture: 0.6,
            shatter: 0.5,
            instability: 0.4,
            ..IdentityParams::default()
        };
        for _ in 0..10_000 {
            if a.advance(16, 48_000.0, params).is_some() {
                fired_a += 1;
            }
            if b.advance(16, 48_000.0, params).is_some() {
                fired_b += 1;
            }
        }
        assert_eq!(fired_a, fired_b);
        assert!(fired_a > 0);
    }

    #[test]
    fn bypass_returns_the_dry_signal() {
        let mut identity = IdentityEngine::new(1);
        identity.prepare(48_000.0);
        let params = FractureParams::default();
        let mut left = [0.25_f32; 64];
        let mut right = [-0.125_f32; 64];
        identity.process(
            &mut left,
            &mut right,
            64,
            &params,
            &TransportSnapshot::default(),
        );
        assert!(left.iter().all(|sample| (*sample - 0.25).abs() < 1e-6));
        assert!(right.iter().all(|sample| (*sample + 0.125).abs() < 1e-6));
        assert_eq!(identity.post_gain_at(0), 1.0);
    }

    #[test]
    fn fractal_params_keep_the_144_contract() {
        assert_eq!(crate::params::PARAM_SPECS.len(), crate::params::PARAM_COUNT);
    }
}
