//! Procedural **Saw Tear** gesture: a decelerating cut clock, a smooth gate and
//! a short metallic tearing chain.
//!
//! This module is the isolated T1–T3 implementation described in
//! `docs/temporal-fracture/TEMPORAL_FRACTURE_SAW_TEAR_PLAN.md` §4 and §7, plus
//! the T4 per-voice integration: [`crate::dsp::voice::Voice`] owns one
//! [`SawTear`] and feeds it the already-rendered DF saw.
//!
//! The gesture has four inseparable parts:
//!
//! 1. a dense saw source (supplied by the caller; this module never owns a note
//!    oscillator and never reads a sample),
//! 2. fast amplitude cuts that are *not* a sine LFO and *not* a square gate,
//! 3. a rate curve that starts fast and decelerates towards a near-suspension,
//! 4. metallic roughness: high-pass, mid-high emphasis, soft saturation, short
//!    inharmonic resonators and low-level filtered noise.
//!
//! # Three parameterisations, one engine
//!
//! [`TearSettings::saw_tear`], [`TearSettings::razor_shard`] and
//! [`TearSettings::hybrid`] are the three presets from plan §7. Only the nine
//! public fields differ; [`TearClock`], [`TearGate`] and [`SawTear`] are shared.
//!
//! ## Departures from the plan, documented
//!
//! Plan §7 fixes start/end rate, duration, duty, depth and edge. It does not
//! fix `curve`, `jitter` or `mix`, so those come from §4.3 and the auditions:
//!
//! | Variant | curve | jitter (cycles) | mix | source |
//! | --- | ---: | ---: | ---: | --- |
//! | Saw Tear | 1.45 | 0.14 | 0.92 | `metallic_tearing_examples` audition curve |
//! | Razor Shard | 1.15 | 0.18 | 1.00 | audition curve, high instability |
//! | Hybrid | 1.25 | 0.16 | 0.96 | midpoint, derived here |
//!
//! `jitter` is expressed in **cycles of phase**, matching the §4.3 table
//! (`0.10–0.20`), not in Hz. `mix` is a dry/wet blend inside this isolated
//! harness; it is **not** a new control. In T4 the voice will run the tear at
//! `mix = 1.0` as an additive layer and map `id_tearing` to the send gain.
//!
//! # Per-voice API (exact sequence for T4)
//!
//! ```ignore
//! // At voice prepare:
//! let mut tear = SawTear::new(TearSettings::saw_tear());
//! tear.prepare(sample_rate);
//!
//! // At note-on (voice seed):
//! tear.note_on(voice_seed);
//!
//! // Per control block, after `df.render_add` produced the dry saw:
//! tear.process(&saw[..n], &mut tear_mono[..n]);
//! // Add `tear_mono` to the voice bus. A dry copy of `saw` keeps exciting CR.
//! ```
//!
//! [`SawTear::process`] advances the [`TearClock`] once per sample, so it is
//! independent of how the caller splits the buffer and contains no allocation.
//! [`SawTear::set_settings`] reconfigures the tone and clears resonator state;
//! call it on note-on or preset change, not per sample.

use core::f32::consts::TAU;

use crate::dsp::{Noise, SvfMode, TptSvf, flush_denormal};
use crate::params::IdentityParams;

/// Number of short inharmonic resonators in the metallic tail.
const RESONATOR_COUNT: usize = 4;
/// Delay-line length per resonator, samples. The configured partials are
/// 1.4–5 kHz; at 96 kHz the longest period is ~69 samples, so 128 leaves
/// headroom while keeping `Voice` small enough for the engine to live on the
/// stack (16 voices are inline in `VoiceManager`).
const RESONATOR_MAX: usize = 128;

/// High-pass corner before the cut. Plan §4.5: 250–500 Hz.
const HIGH_PASS_HZ: f32 = 420.0;
/// Mid-high emphasis centre. Plan §4.5: 2–5 kHz.
const PEAK_HZ: f32 = 3400.0;
const PEAK_Q: f32 = 0.72;
const PEAK_GAIN_DB: f32 = 6.5;
/// Noise roughness band.
const ROUGH_HZ: f32 = 4300.0;
const ROUGH_Q: f32 = 0.9;
/// Overall trim of the isolated chain. Keeps a wide chord below the harness
/// click threshold without normalising (metrics stay in dBFS).
const OUTPUT_TRIM: f32 = 0.62;

/// Parameters of one tear parameterisation.
///
/// All values are sanitised in [`SawTear::new`] and [`TearClock::new`]:
/// non-finite values fall back to the Saw Tear defaults and out-of-range values
/// are clamped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TearSettings {
    /// Cut rate at `t = 0`, in Hz.
    pub start_hz: f32,
    /// Cut rate once the deceleration has finished, in Hz.
    pub end_hz: f32,
    /// Duration of the deceleration in seconds.
    pub duration_s: f32,
    /// Deceleration shape: `rate = end + (start - end) * (1 - u)^curve`.
    pub curve: f32,
    /// Phase jitter in cycles (`0.10–0.20` in plan §4.3).
    pub jitter: f32,
    /// Open fraction of each cut cycle (`0.05–0.95`).
    pub duty: f32,
    /// Cut depth; the hole floor is `1 - depth`.
    pub depth: f32,
    /// Smooth edge length in milliseconds (`0.5–3.0` in plan §4.4).
    pub edge_ms: f32,
    /// Dry/wet blend of the isolated processor.
    pub mix: f32,
}

impl TearSettings {
    /// Plan §7.1: 19 → 4.2 Hz over 2.7 s, duty 0.64, depth 0.82.
    ///
    /// `curve = 1.45`, `jitter = 0.14` and `mix = 0.92` are documented above.
    #[must_use]
    pub const fn saw_tear() -> Self {
        Self {
            start_hz: 19.0,
            end_hz: 4.2,
            duration_s: 2.7,
            curve: 1.45,
            jitter: 0.14,
            duty: 0.64,
            depth: 0.82,
            edge_ms: 1.5,
            mix: 0.92,
        }
    }

    /// Plan §7.2: 26 → 3.1 Hz over 3.0 s, duty 0.52, depth 0.96.
    ///
    /// `curve = 1.15`, `jitter = 0.18` and `mix = 1.00` are documented above.
    #[must_use]
    pub const fn razor_shard() -> Self {
        Self {
            start_hz: 26.0,
            end_hz: 3.1,
            duration_s: 3.0,
            curve: 1.15,
            jitter: 0.18,
            duty: 0.52,
            depth: 0.96,
            edge_ms: 1.0,
            mix: 1.0,
        }
    }

    /// Plan §7.3: 22 → 3.6 Hz over 2.8 s, duty 0.58, depth 0.88.
    ///
    /// `curve = 1.25`, `jitter = 0.16` and `mix = 0.96` are documented above.
    #[must_use]
    pub const fn hybrid() -> Self {
        Self {
            start_hz: 22.0,
            end_hz: 3.6,
            duration_s: 2.8,
            curve: 1.25,
            jitter: 0.16,
            duty: 0.58,
            depth: 0.88,
            edge_ms: 1.2,
            mix: 0.96,
        }
    }

    /// Derives the tear parameterisation from the eleven v2 identity controls.
    ///
    /// T4 keeps the frozen 144-ID contract: the three §7 variants are reached
    /// through their identity values, not through new parameters. The mapping
    /// is the T4 contract from the integration plan:
    ///
    /// ```text
    /// start_hz  = 14.0 + 16.0 * id_density
    /// end_hz    = 6.03 - 6.11 * id_evolution      (2.0..6.0)
    /// duration  = 2.2 + 1.667 * id_evolution      (1.2..5.0)
    /// curve     = 0.9 + 1.2 * id_instability      (0.6..2.2)
    /// jitter    = 0.05 + 0.6 * id_instability     (0.0..0.35)
    /// duty      = 0.832 - 0.6 * id_shatter        (0.45..0.75)
    /// depth     = 0.596 + 0.7 * id_shatter        (0.4..1.0)
    /// edge_ms   = 2.8 - 3.6 * id_shatter          (0.5..3.0)
    /// mix       = 1.0
    /// ```
    ///
    /// `mix = 1.0` because T4 uses the tear as an additive send: `id_tearing`
    /// is the voice send gain, not an internal dry/wet blend.
    #[must_use]
    pub fn from_identity(identity: &IdentityParams) -> Self {
        let density = identity.density.clamp(0.0, 1.0);
        let evolution = identity.evolution.clamp(0.0, 1.0);
        let instability = identity.instability.clamp(0.0, 1.0);
        let shatter = identity.shatter.clamp(0.0, 1.0);
        Self {
            start_hz: 14.0 + 16.0 * density,
            end_hz: (6.03 - 6.11 * evolution).clamp(2.0, 6.0),
            duration_s: (2.2 + 1.667 * evolution).clamp(1.2, 5.0),
            curve: (0.9 + 1.2 * instability).clamp(0.6, 2.2),
            jitter: (0.05 + 0.6 * instability).clamp(0.0, 0.35),
            duty: (0.832 - 0.6 * shatter).clamp(0.45, 0.75),
            depth: (0.596 + 0.7 * shatter).clamp(0.4, 1.0),
            edge_ms: (2.8 - 3.6 * shatter).clamp(0.5, 3.0),
            mix: 1.0,
        }
    }
}

#[inline]
fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

#[inline]
fn sanitize_settings(settings: TearSettings) -> TearSettings {
    let start_hz = finite_or(settings.start_hz, 19.0).clamp(0.1, 200.0);
    let end_hz = finite_or(settings.end_hz, 4.2).clamp(0.05, start_hz);
    TearSettings {
        start_hz,
        end_hz,
        duration_s: finite_or(settings.duration_s, 2.7).clamp(0.1, 60.0),
        curve: finite_or(settings.curve, 1.45).clamp(0.2, 8.0),
        jitter: finite_or(settings.jitter, 0.14).clamp(0.0, 0.5),
        duty: finite_or(settings.duty, 0.64).clamp(0.05, 0.95),
        depth: finite_or(settings.depth, 0.82).clamp(0.0, 1.0),
        edge_ms: finite_or(settings.edge_ms, 1.5).clamp(0.0, 3.0),
        mix: finite_or(settings.mix, 0.92).clamp(0.0, 1.0),
    }
}

/// Deterministic per-node value noise in `-1..1`.
#[inline]
fn hash_bipolar(seed: u32, index: u32) -> f32 {
    let mut x = seed ^ index.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x as f32) * (2.0 / 4_294_967_295.0) - 1.0
}

/// Smooth value noise at `x`: linear in the node index, smoothstep between
/// nodes. Depends only on `x`, so the clock stays block-size independent.
#[inline]
fn value_noise(seed: u32, x: f32) -> f32 {
    let x = x.max(0.0);
    let base = x.floor();
    let frac = x - base;
    let index = base as i64 as u32;
    let a = hash_bipolar(seed, index);
    let b = hash_bipolar(seed, index.wrapping_add(1));
    let smooth = frac * frac * (3.0 - 2.0 * frac);
    a + (b - a) * smooth
}

/// Decelerating cut clock.
///
/// The smooth instantaneous rate is
///
/// ```text
/// u     = clamp(t / T, 0, 1)
/// rate  = end + (start - end) * (1 - u)^curve
/// phase = ∫ rate dt + jitter(t)
/// ```
///
/// The integral is evaluated analytically from the elapsed time, so two buffers
/// split differently produce the same phase. `rate_hz` is the smooth curve;
/// the bounded jitter lives only in the phase, as plan §4.3 specifies.
pub struct TearClock {
    sample_rate: f32,
    start_hz: f32,
    end_hz: f32,
    duration_s: f32,
    curve: f32,
    jitter: f32,
    // f64 keeps the elapsed time exact enough that the analytic phase does not
    // depend on how the caller splits a buffer into `advance(dt)` calls.
    time_s: f64,
    seed: u32,
}

impl TearClock {
    /// Creates a clock from a tear parameterisation. Call [`Self::prepare`]
    /// before [`Self::advance`].
    #[must_use]
    pub fn new(settings: TearSettings) -> Self {
        let settings = sanitize_settings(settings);
        Self {
            sample_rate: 48_000.0,
            start_hz: settings.start_hz,
            end_hz: settings.end_hz,
            duration_s: settings.duration_s,
            curve: settings.curve,
            jitter: settings.jitter,
            time_s: 0.0,
            seed: 0,
        }
    }

    /// Caches the sample rate and rewinds the clock (seed 0).
    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate.clamp(8_000.0, 192_000.0);
        }
        self.reset();
    }

    /// Replaces the rate curve without touching the sample rate.
    pub fn set_settings(&mut self, settings: TearSettings) {
        let settings = sanitize_settings(settings);
        self.start_hz = settings.start_hz;
        self.end_hz = settings.end_hz;
        self.duration_s = settings.duration_s;
        self.curve = settings.curve;
        self.jitter = settings.jitter;
    }

    /// Rewinds the clock, keeping the current seed.
    pub fn reset(&mut self) {
        self.time_s = 0.0;
    }

    /// Restarts the gesture at `t = 0` with a deterministic seed.
    pub fn note_on(&mut self, seed: u32) {
        self.seed = seed;
        self.time_s = 0.0;
    }

    /// Advances the elapsed time by `dt` seconds.
    pub fn advance(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.time_s += f64::from(dt);
        }
    }

    /// Smooth instantaneous rate at the current time, in Hz.
    #[must_use]
    pub fn rate_hz(&self) -> f32 {
        let time = self.time_s as f32;
        let u = if self.duration_s > 0.0 {
            (time / self.duration_s).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.end_hz + (self.start_hz - self.end_hz) * (1.0 - u).powf(self.curve)
    }

    /// Cut phase in `0..1`, including the bounded jitter offset.
    #[must_use]
    pub fn phase(&self) -> f32 {
        let time = self.time_s as f32;
        let cycles = self.integrated_phase(time) + self.jitter_offset(time);
        cycles.rem_euclid(1.0)
    }

    /// `true` once `t >= T`. Afterwards the rate stays at `end_hz` and the
    /// phase keeps advancing, so the near-suspended cuts continue until T4
    /// releases the voice.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.time_s >= f64::from(self.duration_s)
    }

    /// Elapsed time in seconds.
    #[must_use]
    pub fn elapsed_s(&self) -> f32 {
        self.time_s as f32
    }

    /// Cached sample rate.
    #[must_use]
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    fn integrated_phase(&self, time_s: f32) -> f32 {
        let t = time_s.max(0.0);
        let duration = self.duration_s;
        if duration <= 0.0 {
            return self.end_hz * t;
        }
        if t < duration {
            let u = (t / duration).clamp(0.0, 1.0);
            let exponent = self.curve + 1.0;
            self.end_hz * t
                + (self.start_hz - self.end_hz) * duration * (1.0 - (1.0 - u).powf(exponent))
                    / exponent
        } else {
            self.end_hz * t + (self.start_hz - self.end_hz) * duration / (self.curve + 1.0)
        }
    }

    fn jitter_offset(&self, time_s: f32) -> f32 {
        if self.jitter <= 0.0 {
            return 0.0;
        }
        // Fade the offset in over 20 ms so note-on always starts at phase 0.
        let ramp = (time_s / 0.020).clamp(0.0, 1.0);
        let slow = value_noise(self.seed, time_s * 11.0);
        let slower = value_noise(self.seed ^ 0x5BD1_E995, time_s * 3.7);
        self.jitter * (0.65 * slow + 0.35 * slower) * ramp
    }
}

#[inline]
fn smoothstep(value: f32) -> f32 {
    let x = value.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Smooth cut shape.
///
/// The gate is not a square: it rises from the hole floor `1 - depth` to `1`
/// over a 0.5–3 ms edge, stays open until `duty`, and falls back over the same
/// edge. `depth = 0` is exactly dry; `depth = 1` reaches zero in the hole.
#[derive(Clone, Copy, Debug)]
pub struct TearGate {
    duty: f32,
    depth: f32,
    edge_ms: f32,
}

impl TearGate {
    /// Creates a gate from explicit values. Values are clamped when used.
    #[must_use]
    pub const fn new(duty: f32, depth: f32, edge_ms: f32) -> Self {
        Self {
            duty,
            depth,
            edge_ms,
        }
    }

    /// Creates the gate of a tear parameterisation.
    #[must_use]
    pub fn from_settings(settings: TearSettings) -> Self {
        let settings = sanitize_settings(settings);
        Self::new(settings.duty, settings.depth, settings.edge_ms)
    }

    /// Replaces duty, depth and edge length.
    pub fn set(&mut self, duty: f32, depth: f32, edge_ms: f32) {
        self.duty = finite_or(duty, 0.64).clamp(0.05, 0.95);
        self.depth = finite_or(depth, 0.82).clamp(0.0, 1.0);
        self.edge_ms = finite_or(edge_ms, 1.5).clamp(0.0, 3.0);
    }

    /// Edge length expressed in cycles at `rate_hz`.
    #[must_use]
    pub fn edge_cycles(&self, rate_hz: f32) -> f32 {
        let rate = finite_or(rate_hz, 0.01).max(0.01);
        let duty = finite_or(self.duty, 0.64).clamp(0.05, 0.95);
        let limit = 0.45 * duty.min(1.0 - duty);
        (finite_or(self.edge_ms, 1.5).clamp(0.0, 3.0) * 0.001 * rate).clamp(0.000_1, limit)
    }

    /// Gain for `phase` (cycles, wrapped internally) at `rate_hz`.
    #[must_use]
    pub fn gain(&self, phase: f32, rate_hz: f32) -> f32 {
        let depth = finite_or(self.depth, 0.82).clamp(0.0, 1.0);
        if depth <= 0.0 {
            return 1.0;
        }
        let duty = finite_or(self.duty, 0.64).clamp(0.05, 0.95);
        let cycle = if phase.is_finite() {
            phase.rem_euclid(1.0)
        } else {
            0.0
        };
        let edge = self
            .edge_cycles(rate_hz)
            .min(0.45 * duty)
            .min(0.45 * (1.0 - duty));
        let floor = 1.0 - depth;
        if cycle < edge {
            floor + depth * smoothstep(cycle / edge)
        } else if cycle < duty - edge {
            1.0
        } else if cycle < duty {
            floor + depth * (1.0 - smoothstep((cycle - (duty - edge)) / edge))
        } else {
            floor
        }
    }
}

/// Short delay-line resonator with damping. No allocation: the delay buffer is
/// fixed and only the read/write state is cleared between notes.
#[derive(Clone, Copy, Debug)]
struct Resonator {
    buffer: [f32; RESONATOR_MAX],
    write: usize,
    delay: f32,
    feedback: f32,
    damping: f32,
    low: f32,
}

impl Resonator {
    const fn new() -> Self {
        Self {
            buffer: [0.0; RESONATOR_MAX],
            write: 0,
            delay: 1.0,
            feedback: 0.0,
            damping: 0.5,
            low: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
        self.low = 0.0;
    }

    fn configure(&mut self, sample_rate: f32, frequency_hz: f32, decay_s: f32, damping: f32) {
        let frequency = frequency_hz.clamp(120.0, sample_rate * 0.35);
        self.delay = (sample_rate / frequency).clamp(2.0, (RESONATOR_MAX - 2) as f32);
        let decay_samples = (decay_s.max(0.005) * sample_rate).max(2.0);
        // -60 dB after `decay_s` seconds, applied once per delay round trip.
        self.feedback = 0.001_f32
            .powf((self.delay / decay_samples).clamp(0.0, 1.0))
            .clamp(0.0, 0.985);
        self.damping = damping.clamp(0.0, 0.95);
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let mut read = self.write as f32 - self.delay;
        if read < 0.0 {
            read += RESONATOR_MAX as f32;
        }
        let index = (read.floor() as usize) % RESONATOR_MAX;
        let next = (index + 1) % RESONATOR_MAX;
        let frac = read - read.floor();
        let delayed = self.buffer[index] + (self.buffer[next] - self.buffer[index]) * frac;
        self.low += 0.30 * (delayed - self.low);
        let damped = delayed - self.low * self.damping;
        let value = input + damped * self.feedback;
        self.buffer[self.write] = if value.is_finite() {
            value.clamp(-8.0, 8.0)
        } else {
            0.0
        };
        self.write = (self.write + 1) % RESONATOR_MAX;
        flush_denormal(delayed)
    }
}

/// Fixed peaking biquad (RBJ), allocated once in `prepare`.
#[derive(Clone, Copy, Debug, Default)]
struct Peaking {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Peaking {
    fn new(sample_rate: f32, frequency_hz: f32, q: f32, gain_db: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = TAU * frequency_hz.clamp(20.0, sample_rate * 0.45) / sample_rate;
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let cos = w0.cos();
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let x = if input.is_finite() { input } else { 0.0 };
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if y.is_finite() && self.z1.is_finite() && self.z2.is_finite() {
            flush_denormal(y)
        } else {
            self.reset();
            0.0
        }
    }
}

/// Mono Saw Tear processor.
///
/// The caller supplies the saw; this type owns only the tear colouring, gate
/// and tail. Feed the same signal that the DF renders for the voice, then add
/// the return value to the voice bus (see the module docs).
pub struct SawTear {
    settings: TearSettings,
    sample_rate: f32,
    dt: f32,
    prepared: bool,
    clock: TearClock,
    gate: TearGate,
    high_pass: TptSvf,
    peaking: Peaking,
    noise_bp: TptSvf,
    noise: Noise,
    resonators: [Resonator; RESONATOR_COUNT],
    resonator_weights: [f32; RESONATOR_COUNT],
    roughness: f32,
    drive: f32,
    makeup: f32,
}

impl SawTear {
    /// Creates the processor with a tear parameterisation. Call
    /// [`Self::prepare`] before processing.
    #[must_use]
    pub fn new(settings: TearSettings) -> Self {
        let settings = sanitize_settings(settings);
        Self {
            settings,
            sample_rate: 48_000.0,
            dt: 1.0 / 48_000.0,
            prepared: false,
            clock: TearClock::new(settings),
            gate: TearGate::from_settings(settings),
            high_pass: TptSvf::default(),
            peaking: Peaking::default(),
            noise_bp: TptSvf::default(),
            noise: Noise::new(0x7A11_9E3D),
            resonators: [Resonator::new(); RESONATOR_COUNT],
            resonator_weights: [0.34, 0.27, 0.21, 0.16],
            roughness: 0.1,
            drive: 1.9,
            makeup: 0.62,
        }
    }

    /// Reserves the filter/tone state for `sample_rate`. No audio buffer is
    /// allocated; all delays are fixed-size arrays.
    pub fn prepare(&mut self, sample_rate: f32) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate.clamp(8_000.0, 192_000.0);
        }
        self.dt = 1.0 / self.sample_rate;
        self.clock.set_settings(self.settings);
        self.clock.prepare(self.sample_rate);
        self.high_pass.reset();
        self.peaking = Peaking::new(self.sample_rate, PEAK_HZ, PEAK_Q, PEAK_GAIN_DB);
        self.noise_bp.reset();
        self.configure_tone();
        self.prepared = true;
        self.reset();
    }

    /// Replaces the parameterisation. Clears the resonator tail; call on
    /// note-on or preset change, never per sample.
    pub fn set_settings(&mut self, settings: TearSettings) {
        self.settings = sanitize_settings(settings);
        self.clock.set_settings(self.settings);
        self.gate = TearGate::from_settings(self.settings);
        self.configure_tone();
        for resonator in &mut self.resonators {
            resonator.reset();
        }
    }

    /// Current parameterisation.
    #[must_use]
    pub const fn settings(&self) -> TearSettings {
        self.settings
    }

    /// Clears filters, resonators and clock. Keeps the seed and settings.
    pub fn reset(&mut self) {
        self.clock.reset();
        self.high_pass.reset();
        self.peaking.reset();
        self.noise_bp.reset();
        for resonator in &mut self.resonators {
            resonator.reset();
        }
        self.noise.reset(0x7A11_9E3D);
    }

    /// Restarts the gesture deterministically for a new note. T4 passes the
    /// per-voice seed so every note has its own phase/jitter pattern.
    pub fn note_on(&mut self, seed: u32) {
        self.reset();
        self.clock.note_on(seed);
        self.noise.reset(seed ^ 0x7A11_9E3D);
    }

    /// Processes an external mono saw. `output` may alias `input`.
    ///
    /// Adds the tear colouring, gate, saturation, roughness and resonator tail.
    /// Allocation-free and clock-advanced once per sample.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        self.process_inner(input, output, None);
    }

    /// Like [`Self::process`], and also writes the per-sample cut gate to
    /// `gate_out` (`1.0` open, `1 - depth` in the hole).
    ///
    /// T4 uses this to duck the whole voice: the gate is the same one applied
    /// inside the tear, so the dry body and the wet layer close together.
    /// `input` may alias `output` as long as `gate_out` is disjoint.
    /// Allocation-free and clock-advanced once per sample.
    pub fn process_with_gate(&mut self, input: &[f32], output: &mut [f32], gate_out: &mut [f32]) {
        self.process_inner(input, output, Some(gate_out));
    }

    fn process_inner(
        &mut self,
        input: &[f32],
        output: &mut [f32],
        mut gate_out: Option<&mut [f32]>,
    ) {
        let gate_frames = gate_out.as_ref().map_or(usize::MAX, |gates| gates.len());
        let frames = input.len().min(output.len()).min(gate_frames);
        if !self.prepared {
            output[..frames].fill(0.0);
            if let Some(gates) = gate_out.as_deref_mut() {
                gates[..frames].fill(0.0);
            }
            return;
        }
        let mix = self.settings.mix;
        for index in 0..frames {
            let dry = if input[index].is_finite() {
                input[index]
            } else {
                0.0
            };
            let high = self.high_pass.process(
                dry,
                HIGH_PASS_HZ,
                0.707,
                self.sample_rate,
                SvfMode::HighPass,
            );
            let shaped = self.peaking.process(high);
            let rate = self.clock.rate_hz();
            let cut = self.gate.gain(self.clock.phase(), rate);
            if let Some(gates) = gate_out.as_deref_mut() {
                gates[index] = cut;
            }
            let gated = shaped * cut;
            let saturated = (gated * self.drive).tanh() * self.makeup;
            let white = self.noise.next_white();
            let rough = self.noise_bp.process(
                white,
                ROUGH_HZ,
                ROUGH_Q,
                self.sample_rate,
                SvfMode::BandPass,
            ) * self.roughness
                * cut;
            let excitation = saturated + rough;
            let mut tail = 0.0;
            for (resonator, weight) in self.resonators.iter_mut().zip(self.resonator_weights) {
                tail += resonator.process(excitation) * weight;
            }
            let wet = saturated + tail * 0.55 + rough;
            let mixed = dry * (1.0 - mix) + wet * mix;
            output[index] = if mixed.is_finite() {
                flush_denormal(mixed * OUTPUT_TRIM)
            } else {
                0.0
            };
            self.clock.advance(self.dt);
        }
        if frames < output.len() {
            output[frames..].fill(0.0);
        }
        if let Some(gates) = gate_out
            && frames < gates.len()
        {
            gates[frames..].fill(0.0);
        }
    }

    /// Processes a buffer in place.
    ///
    /// Equivalent to [`Self::process`] with the same slice as input and output.
    /// The per-sample implementation reads `input[index]` before writing
    /// `output[index]`, so the aliasing is safe; the raw-pointer view only
    /// expresses that to the borrow checker. T4 uses this for
    /// `scratch_tear` so the dry DF copy can keep feeding CR unchanged.
    pub fn process_in_place(&mut self, buffer: &mut [f32]) {
        let length = buffer.len();
        let pointer = buffer.as_mut_ptr();
        // SAFETY: `input` and `output` cover the same allocation, but
        // `process` reads the current sample before writing it and never
        // reads a later one, so there is no overlapping access at any point.
        unsafe {
            let input = core::slice::from_raw_parts(pointer.cast_const(), length);
            let output = core::slice::from_raw_parts_mut(pointer, length);
            self.process(input, output);
        }
    }

    /// Gate gain at the current clock position. Useful for tests/telemetry.
    #[must_use]
    pub fn gate_gain(&self) -> f32 {
        self.gate.gain(self.clock.phase(), self.clock.rate_hz())
    }

    fn configure_tone(&mut self) {
        // Character follows the three plan parameters without adding controls:
        // a lower duty is sharper and more inharmonic; a deeper cut rings longer.
        let openness = ((self.settings.duty - 0.45) / 0.30).clamp(0.0, 1.0);
        let inharmonicity = 0.35 + 0.65 * (1.0 - openness);
        let decay_s = 0.040 + 0.080 * self.settings.depth;
        let base = 1280.0 + 420.0 * inharmonicity;
        let ratios = [1.0_f32, 1.47, 2.13, 2.93];
        let damping = 0.25 + 0.45 * inharmonicity;
        for (resonator, ratio) in self.resonators.iter_mut().zip(ratios) {
            resonator.configure(
                self.sample_rate,
                base * ratio,
                decay_s * (0.85 + 0.15 * ratio),
                damping,
            );
        }
        self.roughness = 0.06 + 0.10 * openness;
        self.drive = 1.40 + 0.80 * inharmonicity;
        self.makeup = 0.62;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_settings() -> TearSettings {
        TearSettings {
            start_hz: 19.0,
            end_hz: 4.2,
            duration_s: 2.7,
            curve: 1.45,
            jitter: 0.14,
            duty: 0.64,
            depth: 0.82,
            edge_ms: 1.5,
            mix: 1.0,
        }
    }

    fn identity(density: f32, evolution: f32, instability: f32, shatter: f32) -> IdentityParams {
        IdentityParams {
            density,
            evolution,
            instability,
            shatter,
            tearing: 1.0,
            ..IdentityParams::default()
        }
    }

    #[test]
    fn identity_mapping_hits_the_three_preset_targets() {
        // Identity values from `presets/presets.json` (T5 bank).
        let cases = [
            (
                "Saw Tear",
                identity(0.3125, 0.30, 0.20, 0.32),
                (19.0, 4.1, 2.7, 0.64, 0.82),
            ),
            (
                "Razor Shard",
                identity(0.75, 0.48, 0.35, 0.52),
                (26.0, 3.1, 3.0, 0.52, 0.96),
            ),
            (
                "Hybrid",
                identity(0.50, 0.38, 0.26, 0.40),
                (22.0, 3.7, 2.8, 0.59, 0.88),
            ),
        ];
        for (name, identity, (start, end, duration, duty, depth)) in cases {
            let settings = TearSettings::from_identity(&identity);
            assert!(
                (settings.start_hz - start).abs() <= start * 0.05,
                "{name}: start {} vs {start}",
                settings.start_hz
            );
            assert!(
                (settings.end_hz - end).abs() <= end * 0.05,
                "{name}: end {} vs {end}",
                settings.end_hz
            );
            assert!(
                (settings.duration_s - duration).abs() <= duration * 0.05,
                "{name}: duration {} vs {duration}",
                settings.duration_s
            );
            assert!(
                (settings.duty - duty).abs() <= 0.02,
                "{name}: duty {} vs {duty}",
                settings.duty
            );
            assert!(
                (settings.depth - depth).abs() <= 0.02,
                "{name}: depth {} vs {depth}",
                settings.depth
            );
            assert_eq!(settings.mix, 1.0, "{name}: additive T4 send");
            // Derived controls stay inside the plan §4.3/§4.4 ranges.
            assert!((0.6..=2.2).contains(&settings.curve));
            assert!((0.0..=0.35).contains(&settings.jitter));
            assert!((0.5..=3.0).contains(&settings.edge_ms));
        }
    }

    #[test]
    fn clock_starts_at_start_rate_and_ends_at_end_rate() {
        let settings = test_settings();
        let mut clock = TearClock::new(settings);
        clock.prepare(48_000.0);
        clock.note_on(1);
        assert!((clock.rate_hz() - settings.start_hz).abs() < 0.01);
        assert!(!clock.finished());

        let mut elapsed = 0.0_f32;
        while elapsed < settings.duration_s {
            clock.advance(1.0 / 48_000.0);
            elapsed += 1.0 / 48_000.0;
        }
        let tolerance = settings.end_hz * 0.05;
        assert!(
            (clock.rate_hz() - settings.end_hz).abs() <= tolerance,
            "end rate {} vs {}",
            clock.rate_hz(),
            settings.end_hz
        );
        assert!(clock.finished());
        assert!(settings.start_hz > settings.end_hz * 2.0);
    }

    #[test]
    fn clock_rate_is_monotonic() {
        let mut clock = TearClock::new(test_settings());
        clock.prepare(48_000.0);
        clock.note_on(2);
        let mut previous = clock.rate_hz();
        for _ in 0..(5 * 48_000 / 16) {
            clock.advance(16.0 / 48_000.0);
            let rate = clock.rate_hz();
            assert!(rate <= previous + 1.0e-6, "{rate} > {previous}");
            previous = rate;
        }
        assert!(previous <= test_settings().end_hz + 1.0e-4);
    }

    #[test]
    fn clock_phase_is_continuous() {
        let mut clock = TearClock::new(test_settings());
        clock.prepare(48_000.0);
        clock.note_on(7);
        assert_eq!(clock.phase(), 0.0);
        let mut previous = clock.phase();
        for _ in 0..(5 * 48_000) {
            clock.advance(1.0 / 48_000.0);
            let phase = clock.phase();
            let mut step = phase - previous;
            if step < -0.5 {
                step += 1.0;
            } else if step > 0.5 {
                step -= 1.0;
            }
            assert!(step.abs() < 0.002, "phase step {step}");
            previous = phase;
        }
    }

    #[test]
    fn clock_is_block_size_independent_and_seeded() {
        let settings = test_settings();
        let mut fine = TearClock::new(settings);
        fine.prepare(48_000.0);
        fine.note_on(11);
        let mut coarse = TearClock::new(settings);
        coarse.prepare(48_000.0);
        coarse.note_on(11);
        for _ in 0..48_000 {
            fine.advance(1.0 / 48_000.0);
        }
        for _ in 0..3_000 {
            coarse.advance(16.0 / 48_000.0);
        }
        assert!((fine.elapsed_s() - coarse.elapsed_s()).abs() < 1.0e-4);
        assert!((fine.phase() - coarse.phase()).abs() < 1.0e-3);
        assert!((fine.rate_hz() - coarse.rate_hz()).abs() < 1.0e-5);

        let mut same_seed = TearClock::new(settings);
        same_seed.prepare(48_000.0);
        same_seed.note_on(11);
        same_seed.advance(1.0);
        assert!((fine.phase() - same_seed.phase()).abs() < 1.0e-6);
        let mut other = TearClock::new(settings);
        other.prepare(48_000.0);
        other.note_on(12);
        other.advance(1.0);
        assert!((fine.phase() - other.phase()).abs() > 1.0e-6);
    }

    #[test]
    fn note_on_restarts_the_clock() {
        let mut clock = TearClock::new(test_settings());
        clock.prepare(48_000.0);
        clock.note_on(4);
        clock.advance(1.0);
        assert!(clock.elapsed_s() > 0.99);
        clock.note_on(4);
        assert_eq!(clock.elapsed_s(), 0.0);
        assert_eq!(clock.phase(), 0.0);
        assert!(!clock.finished());
    }

    #[test]
    fn gate_depth_zero_is_dry_and_depth_one_reaches_the_hole() {
        let dry = TearGate::new(0.64, 0.0, 1.5);
        for step in 0..1_000 {
            let phase = step as f32 / 1_000.0;
            assert!((dry.gain(phase, 19.0) - 1.0).abs() < 1.0e-6);
        }
        let deep = TearGate::new(0.64, 1.0, 1.5);
        // Middle of the hole is exactly zero at depth 1.
        assert!(deep.gain(0.80, 19.0).abs() < 1.0e-6);
        let partial = TearGate::new(0.64, 0.8, 1.5);
        assert!((partial.gain(0.80, 19.0) - 0.2).abs() < 1.0e-6);
    }

    #[test]
    fn gate_edges_are_soft_and_duty_sets_the_open_fraction() {
        let gate = TearGate::new(0.64, 0.9, 1.5);
        let mut previous = gate.gain(0.0, 19.0);
        let mut open = 0usize;
        let steps = 20_000;
        for step in 1..=steps {
            let phase = step as f32 / steps as f32;
            let gain = gate.gain(phase, 19.0);
            assert!((gain - previous).abs() < 0.02, "gate jump at {phase}");
            if gain > 0.55 {
                open += 1;
            }
            previous = gain;
        }
        let fraction = open as f32 / steps as f32;
        // The 0.55 threshold sits at the midpoint of both soft edges, so the
        // measured open span is `duty - edge`.
        let expected = 0.64 - gate.edge_cycles(19.0);
        assert!(
            (fraction - expected).abs() < 0.01,
            "open fraction {fraction} vs {expected}"
        );
    }

    #[test]
    fn in_place_output_matches_separate_buffers() {
        let frames = 4_096;
        let input: Vec<f32> = (0..frames)
            .map(|index| 0.3 * (TAU * 523.25 * index as f32 / 48_000.0).sin())
            .collect();
        let mut separate = vec![0.0_f32; frames];
        let mut tear = SawTear::new(TearSettings::saw_tear());
        tear.prepare(48_000.0);
        tear.note_on(3);
        tear.process(&input, &mut separate);

        let mut in_place = input.clone();
        let mut aliased = SawTear::new(TearSettings::saw_tear());
        aliased.prepare(48_000.0);
        aliased.note_on(3);
        aliased.process_in_place(&mut in_place);
        assert_eq!(separate, in_place);
    }

    #[test]
    fn saw_tear_is_finite_and_deterministic() {
        let sample_rate = 48_000.0;
        let frames = 24_000;
        let mut input = vec![0.0_f32; frames];
        for (index, sample) in input.iter_mut().enumerate() {
            let t = index as f32 / sample_rate;
            *sample = 0.25 * (TAU * 523.25 * t).sin() + 0.10 * (TAU * 1046.5 * t).sin();
        }
        let render = |seed: u32| {
            let mut tear = SawTear::new(TearSettings::saw_tear());
            tear.prepare(sample_rate);
            tear.note_on(seed);
            let mut output = vec![0.0_f32; frames];
            tear.process(&input, &mut output);
            output
        };
        let first = render(9);
        let second = render(9);
        let different = render(10);
        assert!(first.iter().all(|sample| sample.is_finite()));
        assert_eq!(first, second);
        assert_ne!(first, different);
        assert!(first.iter().any(|sample| sample.abs() > 0.01));
    }
}
