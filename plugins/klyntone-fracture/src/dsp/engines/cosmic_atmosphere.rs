//! Cosmic Atmosphere engine.
//!
//! A parallel air/choir layer: up to four detuned drones, a sub-harmonic
//! reinforcement, three vocal formants driven by the drones plus a whisper of
//! noise, filtered air, full-band noise, slow evolution and per-voice stereo
//! placement. The layer is additive: it never excites Cinematic Resonance and
//! `Voice` applies `ca_level` to the returned bus.
//!
//! Everything lives in fixed-size arrays. The render path performs no
//! allocation, no locking and no I/O. All randomness is explicit and seeded, so
//! two instances with the same seed produce identical output for identical
//! control input.

use core::f32::consts::{LN_2, PI, TAU};

use klyntone_synth_core::SvfMode;

use crate::dsp::{
    CONTROL_BLOCK, MAX_AIR_VOICES, ModFrame, Noise, NoteContext, OnePole, XorShift32,
    flush_denormal, midi_note_to_hz,
};
use crate::params::CaParams;

/// Hard air-voice limit per voice.
pub const MAX_VOICES: usize = MAX_AIR_VOICES;

/// Vocal formant centres in Hz (A, E, I, O, U), §4.2.
const FORMANT_TABLE: [[f32; 3]; 5] = [
    [800.0, 1150.0, 2900.0],
    [400.0, 1600.0, 2700.0],
    [350.0, 1700.0, 2700.0],
    [450.0, 800.0, 2830.0],
    [325.0, 700.0, 2530.0],
];

/// Formant Q per band.
const FORMANT_Q: [f32; 3] = [8.0, 8.0, 12.0];

/// Envelope below this is considered silent for tail bookkeeping.
const TAIL_EPSILON: f32 = 1.0e-4;
/// Linear fade-in time in seconds.
const ATTACK_SECONDS: f32 = 0.25;
/// Linear fade-out time in seconds. Short enough that a released voice frees
/// its slot in well under a second, long enough to avoid a click.
const RELEASE_SECONDS: f32 = 0.30;
/// Slow evolution update rate in Hz (§4.3).
const EVOLUTION_HZ: f32 = 20.0;
/// Bus headroom so a full 16-voice chord of four air voices plus noise stays
/// clear of unity before the voice and chain gains are applied.
const OUTPUT_TRIM: f32 = 0.5;

/// TPT SVF coefficients, cached once per control block.
#[derive(Clone, Copy, Debug, Default)]
struct SvfCoeffs {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl SvfCoeffs {
    #[inline]
    fn new(cutoff_hz: f32, q: f32, sample_rate: f32) -> Self {
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return Self::default();
        }
        let cutoff = if cutoff_hz.is_finite() {
            cutoff_hz.clamp(15.0, sample_rate * 0.45)
        } else {
            sample_rate * 0.225
        };
        let q = if q.is_finite() {
            q.clamp(0.5, 80.0)
        } else {
            0.707
        };
        let g = (PI * cutoff / sample_rate).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { a1, a2, a3, k }
    }
}

/// TPT SVF state with coefficients cached outside the sample loop.
///
/// Numerically identical to [`TptSvf::process`] for a constant cutoff and Q;
/// the coefficients are simply computed once per control block instead of once
/// per sample.
#[derive(Clone, Copy, Debug, Default)]
struct CachedSvf {
    ic1: f32,
    ic2: f32,
    coeffs: SvfCoeffs,
}

impl CachedSvf {
    #[inline]
    fn set(&mut self, cutoff_hz: f32, q: f32, sample_rate: f32) {
        self.coeffs = SvfCoeffs::new(cutoff_hz, q, sample_rate);
    }

    fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32, mode: SvfMode) -> f32 {
        let c = &self.coeffs;
        let vin = if input.is_finite() { input } else { 0.0 };
        let v3 = vin - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;

        match mode {
            SvfMode::LowPass => v2,
            SvfMode::HighPass => vin - c.k * v1 - v2,
            SvfMode::BandPass => v1,
        }
    }
}

/// Parallel air/choir layer.
#[derive(Clone, Copy, Debug, Default)]
pub struct CosmicAtmosphere {
    seed: u32,
    sample_rate: f32,
    max_oversample: usize,
    note: u8,
    velocity: f32,
    tuning: f32,
    enabled: bool,
    held: bool,
    active: bool,
    phase: [f32; MAX_VOICES],
    drift_rng: [XorShift32; MAX_VOICES],
    drift_rate: [f32; MAX_VOICES],
    drift_phase: [f32; MAX_VOICES],
    drift_target: [f32; MAX_VOICES],
    drift_value: [f32; MAX_VOICES],
    pan_l: [f32; MAX_VOICES],
    pan_r: [f32; MAX_VOICES],
    formant: [CachedSvf; MAX_VOICES * 3],
    air_hp_l: CachedSvf,
    air_lp_l: CachedSvf,
    air_hp_r: CachedSvf,
    air_lp_r: CachedSvf,
    noise_l: Noise,
    noise_r: Noise,
    formant_noise: Noise,
    evo_rng: XorShift32,
    evo_phase: f32,
    evo_target: f32,
    evo_value: f32,
    evo_coeff: f32,
    drift_coeff: f32,
    sub_phase: f32,
    env: f32,
    smooth_formant: OnePole,
    smooth_air: OnePole,
    smooth_noise: OnePole,
    smooth_choir: OnePole,
    smooth_octave: OnePole,
    smooth_spread: OnePole,
    smooth_detune: OnePole,
}

impl CosmicAtmosphere {
    /// Creates the layer with a deterministic per-voice seed.
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            sample_rate: 48_000.0,
            max_oversample: 1,
            ..Self::default()
        }
    }

    /// Prepares sample-rate-dependent state.
    pub fn prepare(&mut self, sample_rate: f32, max_oversample: usize) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate;
        }
        self.max_oversample = max_oversample.max(1);
        self.smooth_formant.set_time_ms(25.0, self.sample_rate);
        self.smooth_air.set_time_ms(25.0, self.sample_rate);
        self.smooth_noise.set_time_ms(25.0, self.sample_rate);
        self.smooth_choir.set_time_ms(25.0, self.sample_rate);
        self.smooth_octave.set_time_ms(25.0, self.sample_rate);
        self.smooth_spread.set_time_ms(25.0, self.sample_rate);
        self.smooth_detune.set_time_ms(25.0, self.sample_rate);
        // The smoothers run once per control block; fold the per-sample time
        // constant into its 16-sample equivalent so the audible glide time is
        // unchanged.
        blockify(&mut self.smooth_formant);
        blockify(&mut self.smooth_air);
        blockify(&mut self.smooth_noise);
        blockify(&mut self.smooth_choir);
        blockify(&mut self.smooth_octave);
        blockify(&mut self.smooth_spread);
        blockify(&mut self.smooth_detune);
        self.evo_coeff = 1.0 - (-1.0 / (0.02 * self.sample_rate)).exp();
        self.drift_coeff = 1.0 - (-1.0 / (0.50 * self.sample_rate)).exp();
        self.air_hp_l.set(4000.0, 0.707, self.sample_rate);
        self.air_hp_r.set(4000.0, 0.707, self.sample_rate);
        self.air_lp_l
            .set(self.sample_rate * 0.45, 0.707, self.sample_rate);
        self.air_lp_r
            .set(self.sample_rate * 0.45, 0.707, self.sample_rate);
        self.reset();
    }

    /// Clears phases, formants and drift.
    pub fn reset(&mut self) {
        self.phase = [0.0; MAX_VOICES];
        self.drift_phase = [0.0; MAX_VOICES];
        self.drift_target = [0.0; MAX_VOICES];
        self.drift_value = [0.0; MAX_VOICES];
        self.drift_rate = [0.03; MAX_VOICES];
        self.pan_l = [0.0; MAX_VOICES];
        self.pan_r = [0.0; MAX_VOICES];
        for filter in &mut self.formant {
            filter.reset();
        }
        self.air_hp_l.reset();
        self.air_lp_l.reset();
        self.air_hp_r.reset();
        self.air_lp_r.reset();
        for index in 0..MAX_VOICES {
            self.drift_rng[index].reset(self.seed ^ (index as u32).wrapping_mul(0x9E37_79B9));
        }
        self.noise_l.reset(self.seed ^ 0x1234_5678);
        self.noise_r.reset(self.seed ^ 0x8765_4321);
        self.formant_noise.reset(self.seed ^ 0x0BAD_F00D);
        self.evo_rng.reset(self.seed ^ 0xDEAD_BEEF);
        self.evo_phase = 0.0;
        self.evo_target = 0.0;
        self.evo_value = 0.0;
        self.sub_phase = 0.0;
        self.env = 0.0;
        self.held = false;
        self.active = false;
        self.smooth_formant.reset(0.0);
        self.smooth_air.reset(0.0);
        self.smooth_noise.reset(0.0);
        self.smooth_choir.reset(0.0);
        self.smooth_octave.reset(0.0);
        self.smooth_spread.reset(0.0);
        self.smooth_detune.reset(0.0);
    }

    /// Starts a note.
    pub fn note_on(&mut self, ctx: &NoteContext, params: &CaParams) {
        self.note = ctx.note;
        self.velocity = unit(ctx.velocity);
        self.tuning = sanitize_semitones(ctx.tuning_semitones);
        self.enabled = params.on;
        if self.active {
            // Legato retune or a re-trigger during the release tail: keep the
            // phase/drift running and re-hold the envelope to avoid a click.
            self.held = true;
            return;
        }

        self.active = true;
        self.held = true;
        self.env = 0.0;

        let seed = self
            .seed
            .wrapping_add(u32::from(self.note).wrapping_mul(0x45D9_F3B1))
            ^ 0xA5A5_5A5A;
        self.noise_l.reset(seed ^ 0x1234_5678);
        self.noise_r.reset(seed ^ 0x8765_4321);
        self.formant_noise.reset(seed ^ 0x0BAD_F00D);
        self.evo_rng.reset(seed ^ 0xDEAD_BEEF);

        let phase_seed = seed as f32 * (1.0 / 4_294_967_296.0);
        let phase_spread = unit(params.phase);
        for index in 0..MAX_VOICES {
            self.phase[index] =
                (phase_seed + phase_spread * (0.37 + 0.19 * index as f32) + index as f32 * 0.23)
                    .rem_euclid(1.0);
            self.drift_rng[index].reset(seed ^ (index as u32 + 1).wrapping_mul(0x9E37_79B9));
            self.drift_rate[index] = 0.03 + 0.17 * self.drift_rng[index].next_f32();
            self.drift_phase[index] = self.drift_rng[index].next_f32();
            self.drift_target[index] = self.drift_rng[index].next_bipolar();
            self.drift_value[index] = self.drift_target[index];
            self.formant[index * 3].reset();
            self.formant[index * 3 + 1].reset();
            self.formant[index * 3 + 2].reset();
            self.pan_l[index] = 0.0;
            self.pan_r[index] = 0.0;
        }
        self.air_hp_l.reset();
        self.air_lp_l.reset();
        self.air_hp_r.reset();
        self.air_lp_r.reset();
        self.evo_phase = 0.0;
        self.evo_target = self.evo_rng.next_bipolar();
        self.evo_value = self.evo_target;
        self.sub_phase = 0.0;
        self.smooth_formant.reset(unit(params.formant));
        self.smooth_air.reset(unit(params.air));
        self.smooth_noise.reset(unit(params.noise));
        self.smooth_choir.reset(unit(params.choir));
        self.smooth_octave.reset(unit(params.octave_mix));
        self.smooth_spread.reset(unit(params.spread));
        self.smooth_detune
            .reset(sanitize_positive(params.detune).min(50.0));
    }

    /// Releases the note and lets the layer fade out.
    pub fn note_off(&mut self) {
        self.held = false;
    }

    /// Copies the effective parameters.
    pub fn set_params(&mut self, params: &CaParams) {
        self.enabled = params.on;
    }

    /// Adds the stereo atmosphere output to the voice bus.
    pub fn render_add_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        mods: &ModFrame,
        params: &CaParams,
    ) {
        let frames = frames.min(left.len()).min(right.len());
        if frames == 0 || !self.enabled || !self.active {
            return;
        }

        let sample_rate = self.sample_rate;
        let voices = params.voices.clamp(1, MAX_VOICES as i32) as usize;
        let inv_sqrt = 1.0 / (voices as f32).sqrt();
        let pitch = sanitize_semitones(params.pitch) + sanitize_semitones(mods.pitch_semitones);
        let f0 = midi_note_to_hz(self.note as f32 + self.tuning + pitch, 440.0)
            .clamp(1.0, sample_rate * 0.45);
        let cutoff_octaves = sanitize_semitones(mods.cutoff_octaves).clamp(-8.0, 8.0);
        let cutoff_mul = 2.0_f32.powf(cutoff_octaves);
        let evolution = unit(params.evolution);
        let spread = unit(self.smooth_spread.process(unit(params.spread)));
        let pan_evolution = 0.05 * evolution * self.evo_value;

        for index in 0..MAX_VOICES {
            let offset = if voices == 1 {
                0.0
            } else {
                2.0 * index as f32 / (voices - 1) as f32 - 1.0
            };
            let pan = (spread * offset * 0.9 + pan_evolution).clamp(-1.0, 1.0);
            let theta = (pan + 1.0) * PI * 0.25;
            self.pan_l[index] = theta.cos();
            self.pan_r[index] = theta.sin();
        }

        let attack_step = 1.0 / (ATTACK_SECONDS * sample_rate);
        let release_step = 1.0 / (RELEASE_SECONDS * sample_rate);
        let evo_step = EVOLUTION_HZ / sample_rate;
        let sub_gain = 0.15 * (0.3 + 0.7 * unit(params.choir));

        // Parameter smoothing and filter-coefficient design run once per
        // control block, not once per sample. The smoothed values change over
        // 25 ms, so a 16-sample hold is inaudible while it removes seven
        // tan/divisions per sample from the hot path.
        let mut start = 0usize;
        while start < frames && self.active {
            let chunk = (frames - start).min(CONTROL_BLOCK);
            let formant_pos = unit(self.smooth_formant.process(unit(params.formant)));
            let air = unit(self.smooth_air.process(unit(params.air)));
            let noise = unit(self.smooth_noise.process(unit(params.noise)));
            let choir = unit(self.smooth_choir.process(unit(params.choir)));
            let octave = unit(self.smooth_octave.process(unit(params.octave_mix)));
            let detune = self
                .smooth_detune
                .process(sanitize_positive(params.detune).min(50.0));

            let formant_shift = 1.0 + 0.1 * evolution * self.evo_value;
            let formants = formant_frequencies(formant_pos, cutoff_mul, formant_shift, sample_rate);
            if choir > 1.0e-4 {
                for index in 0..voices {
                    self.formant[index * 3].set(formants[0], FORMANT_Q[0], sample_rate);
                    self.formant[index * 3 + 1].set(formants[1], FORMANT_Q[1], sample_rate);
                    self.formant[index * 3 + 2].set(formants[2], FORMANT_Q[2], sample_rate);
                }
            }

            // Detune/pan are fixed per control block; pitch drift keeps a
            // per-sample update but is linearised around the block value so it
            // costs a multiply instead of a `powf` per sample.
            let mut offsets = [0.0_f32; MAX_VOICES];
            let mut base_freq = [0.0_f32; MAX_VOICES];
            let mut drift_ref = [0.0_f32; MAX_VOICES];
            for index in 0..voices {
                offsets[index] = if voices == 1 {
                    0.0
                } else {
                    2.0 * index as f32 / (voices - 1) as f32 - 1.0
                };
                let drift_cents = (5.0 + 20.0 * evolution) * self.drift_value[index];
                drift_ref[index] = drift_cents;
                base_freq[index] = (f0
                    * exp2_small((detune * offsets[index] + drift_cents) * 0.01 / 12.0))
                .clamp(0.01, sample_rate * 0.45);
            }

            for frame in start..start + chunk {
                if self.held {
                    self.env = (self.env + attack_step).min(1.0);
                } else {
                    self.env = (self.env - release_step).max(0.0);
                    if self.env <= 0.0 {
                        self.active = false;
                        break;
                    }
                }

                self.evo_phase += evo_step;
                if self.evo_phase >= 1.0 {
                    self.evo_phase -= 1.0;
                    self.evo_target = self.evo_rng.next_bipolar();
                }
                self.evo_value += self.evo_coeff * (self.evo_target - self.evo_value);

                let formant_exciter = 0.2 * self.formant_noise.next_white();
                let amplitude_evolution = 1.0 + 0.10 * evolution * self.evo_value;

                let mut left_sum = 0.0_f32;
                let mut right_sum = 0.0_f32;
                for index in 0..voices {
                    self.drift_phase[index] += self.drift_rate[index] / sample_rate;
                    if self.drift_phase[index] >= 1.0 {
                        self.drift_phase[index] -= 1.0;
                        self.drift_target[index] = self.drift_rng[index].next_bipolar();
                    }
                    self.drift_value[index] +=
                        self.drift_coeff * (self.drift_target[index] - self.drift_value[index]);
                    let drift_cents = (5.0 + 20.0 * evolution) * self.drift_value[index];
                    let delta = (drift_cents - drift_ref[index]) * (LN_2 / 1200.0);
                    let frequency =
                        (base_freq[index] * (1.0 + delta)).clamp(0.01, sample_rate * 0.45);

                    self.phase[index] += frequency / sample_rate;
                    if self.phase[index] >= 1.0 {
                        self.phase[index] -= 1.0;
                    }
                    let phase = self.phase[index];
                    let two_phase = 2.0 * phase;
                    let mut oscillator =
                        fast_sin(phase) + 0.15 * fast_sin(two_phase) + 0.10 * triangle(phase);
                    if octave > 1.0e-4 {
                        oscillator += 0.5 * octave * fast_sin(two_phase);
                    }
                    let shaped = soft_clip(oscillator * 1.2);

                    let voice_sample = if choir > 1.0e-4 {
                        let exciter = shaped + formant_exciter;
                        let band1 = self.formant[index * 3].process(exciter, SvfMode::BandPass);
                        let band2 = self.formant[index * 3 + 1].process(exciter, SvfMode::BandPass);
                        let band3 = self.formant[index * 3 + 2].process(exciter, SvfMode::BandPass);
                        let formant = (0.60 * band1 + 0.30 * band2 + 0.15 * band3) * (1.0 / 1.05);
                        (1.0 - choir) * oscillator + choir * formant
                    } else {
                        oscillator
                    };

                    let value = voice_sample * amplitude_evolution;
                    left_sum += value * self.pan_l[index];
                    right_sum += value * self.pan_r[index];
                }

                left_sum *= inv_sqrt;
                right_sum *= inv_sqrt;

                self.sub_phase += (f0 * 0.5) / sample_rate;
                if self.sub_phase >= 1.0 {
                    self.sub_phase -= 1.0;
                }
                let sub = sub_gain * fast_sin(self.sub_phase);
                left_sum += sub;
                right_sum += sub;

                let air_left = self.noise_l.next_white();
                let air_left = self.air_hp_l.process(air_left, SvfMode::HighPass);
                let air_left = self.air_lp_l.process(air_left, SvfMode::LowPass);
                let air_right = self.noise_r.next_white();
                let air_right = self.air_hp_r.process(air_right, SvfMode::HighPass);
                let air_right = self.air_lp_r.process(air_right, SvfMode::LowPass);
                left_sum += 0.3 * air * air_left;
                right_sum += 0.3 * air * air_right;

                let noise_left = self.noise_l.next_pink() * 0.5;
                let noise_right = self.noise_r.next_pink() * 0.5;
                left_sum += 0.25 * noise * noise_left;
                right_sum += 0.25 * noise * noise_right;

                let out_left = flush_denormal(left_sum * OUTPUT_TRIM);
                let out_right = flush_denormal(right_sum * OUTPUT_TRIM);
                if out_left.is_finite() && out_right.is_finite() {
                    left[frame] += out_left;
                    right[frame] += out_right;
                } else {
                    self.clear_filters();
                }
            }
            start += chunk;
        }
    }

    /// True while the layer still has an audible tail.
    #[must_use]
    pub fn tail_active(&self) -> bool {
        self.enabled && self.active && (self.held || self.env > TAIL_EPSILON)
    }

    /// Deterministic seed for drift and evolution.
    #[must_use]
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Note the layer is currently tuned to.
    #[must_use]
    pub const fn note(&self) -> u8 {
        self.note
    }

    /// Velocity captured at note-on.
    #[must_use]
    pub const fn velocity(&self) -> f32 {
        self.velocity
    }

    /// Render rate stored by [`CosmicAtmosphere::prepare`].
    #[must_use]
    pub const fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Maximum oversampling factor the layer was prepared for.
    #[must_use]
    pub const fn max_oversample(&self) -> usize {
        self.max_oversample
    }

    fn clear_filters(&mut self) {
        for filter in &mut self.formant {
            filter.reset();
        }
        self.air_hp_l.reset();
        self.air_lp_l.reset();
        self.air_hp_r.reset();
        self.air_lp_r.reset();
    }
}

/// `2^x` for the small exponents used by the air detune (error < 1e-7).
#[inline]
fn exp2_small(x: f32) -> f32 {
    let x = if x.is_finite() {
        x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let y = x * core::f32::consts::LN_2;
    // e^y, degree 6 around 0.
    1.0 + y
        * (1.0
            + y * (0.5
                + y * (1.0 / 6.0 + y * (1.0 / 24.0 + y * (1.0 / 120.0 + y * (1.0 / 720.0))))))
}

/// Folds a per-sample one-pole coefficient into its `CONTROL_BLOCK` equivalent.
fn blockify(smoother: &mut OnePole) {
    let coeff = smoother.coeff();
    smoother.set_coeff(1.0 - (1.0 - coeff).powi(CONTROL_BLOCK as i32));
}

#[inline]
fn unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_positive(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_semitones(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-128.0, 128.0)
    } else {
        0.0
    }
}

/// Interpolated formant centres for a `0..1` vocal position, with cutoff
/// modulation and evolution shift applied, clamped to `[80, 0.45 fs]`.
fn formant_frequencies(
    position: f32,
    cutoff_mul: f32,
    evolution_shift: f32,
    sample_rate: f32,
) -> [f32; 3] {
    let position = unit(position) * 4.0;
    let index = (position as usize).min(3);
    let fraction = position - index as f32;
    let low = FORMANT_TABLE[index];
    let high = FORMANT_TABLE[index + 1];
    let scale = cutoff_mul * evolution_shift;
    let maximum = sample_rate * 0.45;
    [
        ((low[0] + (high[0] - low[0]) * fraction) * scale).clamp(80.0, maximum),
        ((low[1] + (high[1] - low[1]) * fraction) * scale).clamp(80.0, maximum),
        ((low[2] + (high[2] - low[2]) * fraction) * scale).clamp(80.0, maximum),
    ]
}

/// Cheap normalized-phase sine with about 0.1 % error. Good enough for a
/// background air layer and several times cheaper than a libm call.
#[inline]
fn fast_sin(phase: f32) -> f32 {
    let wrapped = if phase.is_finite() {
        phase - phase.floor()
    } else {
        0.0
    };
    let x = wrapped * TAU - PI;
    let y = (4.0 / PI) * x - (4.0 / (PI * PI)) * x * x.abs();
    0.225 * (y * y.abs() - y) + y
}

/// Naive triangle in `-1..1` from a normalized phase.
#[inline]
fn triangle(phase: f32) -> f32 {
    2.0 * (2.0 * phase - 1.0).abs() - 1.0
}

/// Cubic soft clip with unity peak, used to generate formant excitation.
#[inline]
fn soft_clip(value: f32) -> f32 {
    let x = value.clamp(-1.0, 1.0);
    1.5 * x - 0.5 * x * x * x
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn context(note: u8, seed: u32) -> NoteContext {
        NoteContext {
            note,
            velocity: 0.8,
            seed,
            ..NoteContext::default()
        }
    }

    fn base_params() -> CaParams {
        CaParams {
            on: true,
            level: 1.0,
            pitch: 0.0,
            detune: 12.0,
            voices: 2,
            formant: 0.3,
            air: 0.0,
            noise: 0.0,
            evolution: 0.0,
            spread: 0.0,
            choir: 0.0,
            octave_mix: 0.0,
            phase: 0.0,
        }
    }

    fn render(ca: &mut CosmicAtmosphere, frames: usize, params: &CaParams) -> ([f32; 2], f32) {
        let mut left = [0.0_f32; 512];
        let mut right = [0.0_f32; 512];
        let mut peak = 0.0_f32;
        let mut energy = 0.0_f32;
        let mut done = 0;
        while done < frames {
            let block = (frames - done).min(512);
            left[..block].fill(0.0);
            right[..block].fill(0.0);
            ca.render_add_stereo(
                &mut left[..block],
                &mut right[..block],
                block,
                &ModFrame::default(),
                params,
            );
            for index in 0..block {
                peak = peak.max(left[index].abs()).max(right[index].abs());
                energy += left[index] * left[index] + right[index] * right[index];
            }
            done += block;
        }
        ([peak, energy.sqrt()], peak)
    }

    fn goertzel(signal: &[f32], frequency: f32, sample_rate: f32) -> f32 {
        let omega = TAU * frequency / sample_rate;
        let coeff = 2.0 * omega.cos();
        let mut s1 = 0.0_f32;
        let mut s2 = 0.0_f32;
        for sample in signal {
            let s0 = sample + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0)
    }

    #[test]
    fn voice_count_changes_the_oscillator_stack() {
        let mut one = CosmicAtmosphere::new(11);
        let mut four = CosmicAtmosphere::new(11);
        one.prepare(RATE, 2);
        four.prepare(RATE, 2);
        let ctx = context(57, 3);
        let mut single = base_params();
        single.voices = 1;
        let mut quad = base_params();
        quad.voices = 4;
        one.note_on(&ctx, &single);
        four.note_on(&ctx, &quad);
        let (a, _) = render(&mut one, 4096, &single);
        let (b, _) = render(&mut four, 4096, &quad);
        assert!(a[0].is_finite() && b[0].is_finite());
        assert!(a[1] > 0.0 && b[1] > 0.0);
        assert!((a[1] - b[1]).abs() > 1.0e-4);
    }

    #[test]
    fn formant_position_moves_the_spectral_peak() {
        let mut dark = CosmicAtmosphere::new(21);
        let mut bright = CosmicAtmosphere::new(21);
        dark.prepare(RATE, 1);
        bright.prepare(RATE, 1);
        let ctx = context(45, 9);
        let mut low = base_params();
        low.voices = 1;
        low.choir = 1.0;
        low.formant = 0.0;
        let mut high = low;
        high.formant = 1.0;
        dark.note_on(&ctx, &low);
        bright.note_on(&ctx, &high);

        let mut dark_audio = [0.0_f32; 24_000];
        let mut bright_audio = [0.0_f32; 24_000];
        let mut scratch_l = [0.0_f32; 512];
        let mut scratch_r = [0.0_f32; 512];
        for offset in (0..dark_audio.len()).step_by(512) {
            let block = (dark_audio.len() - offset).min(512);
            scratch_l[..block].fill(0.0);
            scratch_r[..block].fill(0.0);
            dark.render_add_stereo(
                &mut scratch_l[..block],
                &mut scratch_r[..block],
                block,
                &ModFrame::default(),
                &low,
            );
            dark_audio[offset..offset + block].copy_from_slice(&scratch_l[..block]);
            scratch_l[..block].fill(0.0);
            scratch_r[..block].fill(0.0);
            bright.render_add_stereo(
                &mut scratch_l[..block],
                &mut scratch_r[..block],
                block,
                &ModFrame::default(),
                &high,
            );
            bright_audio[offset..offset + block].copy_from_slice(&scratch_l[..block]);
        }
        let dark_800 = goertzel(&dark_audio, 800.0, RATE);
        let bright_800 = goertzel(&bright_audio, 800.0, RATE);
        let dark_325 = goertzel(&dark_audio, 325.0, RATE);
        let bright_325 = goertzel(&bright_audio, 325.0, RATE);
        let dark_2900 = goertzel(&dark_audio, 2900.0, RATE);
        let bright_2900 = goertzel(&bright_audio, 2900.0, RATE);
        let dark_2530 = goertzel(&dark_audio, 2530.0, RATE);
        let bright_2530 = goertzel(&bright_audio, 2530.0, RATE);
        assert!(dark_800 > bright_800 * 2.0);
        assert!(bright_325 > dark_325 * 2.0);
        assert!(dark_2900 > bright_2900 * 1.2);
        assert!(bright_2530 > dark_2530 * 1.2);
    }

    #[test]
    fn choir_octave_and_subharmonic_mix_without_clipping() {
        let mut dry = CosmicAtmosphere::new(31);
        let mut wet = CosmicAtmosphere::new(31);
        dry.prepare(RATE, 2);
        wet.prepare(RATE, 2);
        let ctx = context(60, 4);
        let mut off = base_params();
        off.voices = 1;
        let mut on = base_params();
        on.voices = 1;
        on.choir = 1.0;
        on.octave_mix = 1.0;
        dry.note_on(&ctx, &off);
        wet.note_on(&ctx, &on);
        let (a, _) = render(&mut dry, 24_000, &off);
        let (b, peak) = render(&mut wet, 24_000, &on);
        assert!(a[1] > 0.0 && b[1] > 0.0);
        assert!((a[1] - b[1]).abs() > 1.0e-4);
        assert!(peak < 16.0);
    }

    #[test]
    fn evolution_is_deterministic_bounded_and_slow() {
        let mut first = CosmicAtmosphere::new(41);
        let mut second = CosmicAtmosphere::new(41);
        let mut other = CosmicAtmosphere::new(42);
        first.prepare(RATE, 2);
        second.prepare(RATE, 2);
        other.prepare(RATE, 2);
        let ctx = context(55, 7);
        let mut params = base_params();
        params.evolution = 1.0;
        first.note_on(&ctx, &params);
        second.note_on(&ctx, &params);
        other.note_on(&ctx, &params);

        let mut left = [0.0_f32; 512];
        let mut right = [0.0_f32; 512];
        let mut first_energy = 0.0_f32;
        let mut second_energy = 0.0_f32;
        let mut other_energy = 0.0_f32;
        let mut peak = 0.0_f32;
        for _ in 0..48 {
            left.fill(0.0);
            right.fill(0.0);
            first.render_add_stereo(&mut left, &mut right, 512, &ModFrame::default(), &params);
            for sample in &left {
                first_energy += sample * sample;
                peak = peak.max(sample.abs());
            }
            left.fill(0.0);
            right.fill(0.0);
            second.render_add_stereo(&mut left, &mut right, 512, &ModFrame::default(), &params);
            for sample in &left {
                second_energy += sample * sample;
            }
            left.fill(0.0);
            right.fill(0.0);
            other.render_add_stereo(&mut left, &mut right, 512, &ModFrame::default(), &params);
            for sample in &left {
                other_energy += sample * sample;
            }
        }
        assert!((first_energy - second_energy).abs() < 1.0e-3);
        assert!((first_energy - other_energy).abs() > 1.0e-4);
        assert!(peak.is_finite() && peak < 16.0);
    }

    #[test]
    fn spread_widens_without_cancelling_the_mono_sum() {
        let mut center = CosmicAtmosphere::new(51);
        let mut wide = CosmicAtmosphere::new(51);
        center.prepare(RATE, 2);
        wide.prepare(RATE, 2);
        let ctx = context(52, 1);
        let mut narrow = base_params();
        narrow.spread = 0.0;
        let mut broad = base_params();
        broad.spread = 1.0;
        center.note_on(&ctx, &narrow);
        wide.note_on(&ctx, &broad);

        let mut left = [0.0_f32; 2048];
        let mut right = [0.0_f32; 2048];
        center.render_add_stereo(&mut left, &mut right, 2048, &ModFrame::default(), &narrow);
        let mut center_diff = 0.0_f32;
        for index in 0..left.len() {
            center_diff = center_diff.max((left[index] - right[index]).abs());
        }
        assert!(center_diff < 1.0e-6);

        left.fill(0.0);
        right.fill(0.0);
        wide.render_add_stereo(&mut left, &mut right, 2048, &ModFrame::default(), &broad);
        let mut stereo_diff = 0.0_f32;
        let mut mono_energy = 0.0_f32;
        for index in 0..left.len() {
            stereo_diff = stereo_diff.max((left[index] - right[index]).abs());
            let mono = 0.5 * (left[index] + right[index]);
            mono_energy += mono * mono;
        }
        assert!(stereo_diff > 1.0e-4);
        assert!(mono_energy.sqrt() > 1.0e-3);
    }

    #[test]
    fn subharmonic_reinforces_the_drone() {
        let mut ca = CosmicAtmosphere::new(61);
        ca.prepare(RATE, 1);
        let ctx = context(60, 2);
        let mut params = base_params();
        params.voices = 1;
        params.choir = 1.0;
        ca.note_on(&ctx, &params);

        let mut audio = [0.0_f32; 24_000];
        let mut left = [0.0_f32; 512];
        let mut right = [0.0_f32; 512];
        for offset in (0..audio.len()).step_by(512) {
            let block = (audio.len() - offset).min(512);
            left[..block].fill(0.0);
            right[..block].fill(0.0);
            ca.render_add_stereo(
                &mut left[..block],
                &mut right[..block],
                block,
                &ModFrame::default(),
                &params,
            );
            audio[offset..offset + block].copy_from_slice(&left[..block]);
        }
        let fundamental = goertzel(&audio, 261.63, RATE);
        let sub = goertzel(&audio, 130.81, RATE);
        assert!(fundamental > 0.0);
        assert!(sub > fundamental * 1.0e-3);
    }

    #[test]
    fn denormals_are_flushed_and_the_tail_stops() {
        let mut ca = CosmicAtmosphere::new(71);
        ca.prepare(RATE, 2);
        let ctx = context(64, 5);
        let params = base_params();
        ca.note_on(&ctx, &params);
        let mut left = [0.0_f32; 512];
        let mut right = [0.0_f32; 512];
        for _ in 0..8 {
            left.fill(0.0);
            right.fill(0.0);
            ca.render_add_stereo(&mut left, &mut right, 512, &ModFrame::default(), &params);
        }
        ca.note_off();
        let mut frames = 0;
        while frames < 32_768 && ca.tail_active() {
            left.fill(0.0);
            right.fill(0.0);
            ca.render_add_stereo(&mut left, &mut right, 512, &ModFrame::default(), &params);
            for sample in left.iter().chain(right.iter()) {
                assert!(sample.is_finite());
                assert!(*sample == 0.0 || sample.abs() >= 1.0e-20);
            }
            frames += 512;
        }
        assert!(!ca.tail_active());
        assert!(frames < 32_768);
    }

    #[test]
    fn nan_and_infinite_parameters_do_not_poison_the_output() {
        let mut ca = CosmicAtmosphere::new(81);
        ca.prepare(RATE, 2);
        let ctx = context(60, 6);
        let mut params = base_params();
        params.pitch = f32::NAN;
        params.detune = f32::INFINITY;
        params.formant = f32::NAN;
        params.air = f32::NAN;
        params.noise = f32::INFINITY;
        params.evolution = f32::NAN;
        params.spread = f32::NAN;
        params.choir = f32::NAN;
        params.octave_mix = f32::INFINITY;
        ca.note_on(&ctx, &params);
        let mut left = [0.0_f32; 512];
        let mut right = [0.0_f32; 512];
        let mods = ModFrame {
            pitch_semitones: f32::NAN,
            cutoff_octaves: f32::INFINITY,
            ..ModFrame::default()
        };
        for _ in 0..8 {
            left.fill(0.0);
            right.fill(0.0);
            ca.render_add_stereo(&mut left, &mut right, 512, &mods, &params);
            assert!(
                left.iter()
                    .chain(right.iter())
                    .all(|sample| sample.is_finite())
            );
        }
    }

    #[test]
    fn four_voice_render_stays_inside_the_cpu_budget() {
        let mut ca = CosmicAtmosphere::new(91);
        ca.prepare(RATE, 2);
        let ctx = context(57, 8);
        let mut params = base_params();
        params.voices = 4;
        params.choir = 0.5;
        params.air = 0.5;
        params.noise = 0.5;
        ca.note_on(&ctx, &params);
        let mut left = [0.0_f32; 512];
        let mut right = [0.0_f32; 512];
        let started = std::time::Instant::now();
        for _ in 0..94 {
            left.fill(0.0);
            right.fill(0.0);
            ca.render_add_stereo(&mut left, &mut right, 512, &ModFrame::default(), &params);
        }
        let elapsed = started.elapsed().as_secs_f32();
        assert!(elapsed < 1.0);
    }
}
