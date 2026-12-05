//! Digital Fracture source engine (WP3).
//!
//! The engine is the main digital source of a voice: a PolyBLEP oscillator, a
//! detuned *fractured* copy with phase distortion and self-PM, a band-limited
//! sub, white/pink noise, wavefold, ADAA drive, a fixed 18 kHz tone low-pass and
//! a 5 Hz DC blocker. It is mono by contract; pan and the final `df_level` gain
//! are applied by [`crate::dsp::voice::Voice`] (§2.4/§8 of the plan).
//!
//! The public surface is exactly the one frozen by §6.2. Everything is fixed
//! size: no allocations, no locks, no I/O and no system time on the audio path.
//! `prepare()` caches sample-rate-dependent coefficients; `render_add()` may be
//! called with any `frames` up to the caller's buffer length.
//!
//! Missing hooks in the current `Voice` (reported, not patched here):
//! - `Voice` already applies `df_level`; this engine therefore returns the
//!   pre-level signal, which is also the correct `cr_excitation` source (§2.6).
//! - `AdvParams::phase_random` and `AdvParams::osc_drift` are not part of the
//!   frozen `DfParams`; the default values (0.4 and 0.15) are used and can be
//!   overridden with [`DigitalFracture::set_phase_random`] /
//!   [`DigitalFracture::set_osc_drift`] until a hook exists.
//! - `bend`, `glide` and `tuning_ref_hz` are resolved in `Voice` but are not
//!   passed to this engine; the engine uses note + MPE tuning + `df_pitch` +
//!   `df_fine` + `ModFrame::pitch_semitones` and a 440 Hz reference.

use core::f32::consts::{FRAC_PI_2, LN_2, TAU};

use crate::dsp::{
    Drift, MAX_OVERSAMPLE, ModFrame, Noise, NoteContext, XorShift32, flush_denormal,
    midi_note_to_hz,
};
use crate::params::DfParams;

/// Internal control block for parameter smoothing, drift and pitch.
const CONTROL_BLOCK: usize = 16;
/// Reference A4 used by the frozen `DfParams` API (see module docs).
const REFERENCE_HZ: f32 = 440.0;
/// Default `AdvParams::phase_random` value.
const DEFAULT_PHASE_RANDOM: f32 = 0.4;
/// Default `AdvParams::osc_drift` value.
const DEFAULT_OSC_DRIFT: f32 = 0.15;
/// Drift depth in cents at `osc_drift = 1`.
const DRIFT_CENTS: f32 = 15.0;
/// Parameter smoothing time constant.
const SMOOTH_MS: f32 = 5.0;
/// Retrigger fade-in that prevents clicks without slicing audio.
const RETRIGGER_MS: f32 = 2.0;
/// Frequency of the internal DC blocker.
const DC_CUTOFF_HZ: f32 = 5.0;
/// Leak used by the integrated-triangle state.
const TRIANGLE_LEAK: f32 = 0.999_995;

// Smoothed control slots. Keeping them in an array keeps the per-sample path a
// single tiny loop and makes the state trivially `Copy`.
const P_ON: usize = 0;
const P_PITCH: usize = 1;
const P_FOLD: usize = 2;
const P_FRACTURE: usize = 3;
const P_DRIVE: usize = 4;
const P_WIDTH: usize = 5;
const P_SUB: usize = 6;
const P_NOISE: usize = 7;
const P_COLOR: usize = 8;
const P_PHASE: usize = 9;
const P_DETUNE: usize = 10;
const P_COUNT: usize = 11;

/// Main digital oscillator engine.
///
/// One instance per voice. The struct is `Copy` and contains only fixed-size
/// state; copying it duplicates the voice, it does not alias its buffers.
#[derive(Clone, Copy, Debug)]
pub struct DigitalFracture {
    seed: u32,
    sample_rate: f32,
    oversample: usize,
    note: u8,
    tuning: f32,
    pitch_offset: f32,
    tuning_reference: f32,
    velocity: f32,
    active: bool,
    last_sample: f32,

    // Three phase accumulators in `0..1`. `f64` keeps long notes sample-rate
    // independent even at 4x oversampling.
    phase_main: f64,
    phase_frac: f64,
    phase_sub: f64,
    phase_offset: f32,
    fracture_pos: f32,

    // Oscillator / shaper / filter state.
    triangle_main: f32,
    triangle_frac: f32,
    adaa_prev: f32,
    adaa_prev_f: f32,
    tone_lp: f32,
    dc_x1: f32,
    dc_y1: f32,

    // Deterministic modulation and noise.
    drift_main: Drift,
    drift_frac: Drift,
    drift_main_cents: f32,
    drift_frac_cents: f32,
    noise: Noise,
    pink: [f32; 7],

    // Control-rate smoothing.
    smooth: [f32; P_COUNT],
    target: [f32; P_COUNT],
    smooth_coeff: f32,
    drift_coeff: f32,

    // Gates and waveform crossfade.
    retrigger_gate: f32,
    gate_inc: f32,
    wave_current: i32,
    wave_prev: i32,
    wave_mix: f32,
    wave_inc: f32,

    // Deterministic retrigger sequence and the two Advanced values that the
    // frozen `DfParams` surface does not carry.
    retrigger_seq: u32,
    phase_random: f32,
    osc_drift: f32,
}

impl DigitalFracture {
    /// Creates the engine with a deterministic per-voice seed.
    pub fn new(seed: u32) -> Self {
        let mut engine = Self {
            seed,
            sample_rate: 48_000.0,
            oversample: 1,
            note: 0,
            tuning: 0.0,
            pitch_offset: 0.0,
            tuning_reference: REFERENCE_HZ,
            velocity: 0.0,
            active: false,
            last_sample: 0.0,
            phase_main: 0.0,
            phase_frac: 0.0,
            phase_sub: 0.0,
            phase_offset: 0.0,
            fracture_pos: 0.5,
            triangle_main: 0.0,
            triangle_frac: 0.0,
            adaa_prev: 0.0,
            adaa_prev_f: 0.0,
            tone_lp: 0.0,
            dc_x1: 0.0,
            dc_y1: 0.0,
            drift_main: Drift::new(seed ^ 0xA5A5_5A5A),
            drift_frac: Drift::new(seed ^ 0x5A5A_A5A5),
            drift_main_cents: 0.0,
            drift_frac_cents: 0.0,
            noise: Noise::new(seed ^ 0x1357_9BDF),
            pink: [0.0; 7],
            smooth: [0.0; P_COUNT],
            target: [0.0; P_COUNT],
            smooth_coeff: 1.0,
            drift_coeff: 1.0,
            retrigger_gate: 0.0,
            gate_inc: 0.0,
            wave_current: 0,
            wave_prev: 0,
            wave_mix: 1.0,
            wave_inc: 0.0,
            retrigger_seq: 0,
            phase_random: DEFAULT_PHASE_RANDOM,
            osc_drift: DEFAULT_OSC_DRIFT,
        };
        engine.prepare(48_000.0, 1);
        engine
    }

    /// Prepares sample-rate-dependent state.
    ///
    /// `sample_rate` is the *render* rate (`host_rate * oversample`); the engine
    /// never multiplies it again. Oversampling is clamped to the frozen
    /// `1..=MAX_OVERSAMPLE` range.
    pub fn prepare(&mut self, sample_rate: f32, oversample: usize) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate;
        } else {
            self.sample_rate = 48_000.0;
        }
        self.oversample = oversample.clamp(1, MAX_OVERSAMPLE);
        self.update_coefficients();
        self.reset();
    }

    /// Clears phases, filters, noise and drift.
    pub fn reset(&mut self) {
        self.active = false;
        self.last_sample = 0.0;
        self.tuning = 0.0;
        self.pitch_offset = 0.0;
        self.phase_main = 0.0;
        self.phase_frac = 0.0;
        self.phase_sub = 0.0;
        self.phase_offset = 0.0;
        self.fracture_pos = 0.5;
        self.triangle_main = 0.0;
        self.triangle_frac = 0.0;
        self.adaa_prev = 0.0;
        self.adaa_prev_f = 0.0;
        self.tone_lp = 0.0;
        self.dc_x1 = 0.0;
        self.dc_y1 = 0.0;
        self.drift_main.reset(self.seed ^ 0xA5A5_5A5A);
        self.drift_frac.reset(self.seed ^ 0x5A5A_A5A5);
        self.drift_main_cents = 0.0;
        self.drift_frac_cents = 0.0;
        self.noise.reset(self.seed ^ 0x1357_9BDF);
        self.pink = [0.0; 7];
        self.smooth = [0.0; P_COUNT];
        self.target = [0.0; P_COUNT];
        self.retrigger_gate = 0.0;
        self.wave_current = 0;
        self.wave_prev = 0;
        self.wave_mix = 1.0;
        self.retrigger_seq = 0;
    }

    /// Starts (or retriggers) a note.
    ///
    /// Phases are randomised deterministically from the voice seed, the note
    /// identity and a retrigger counter. Repeated identical notes therefore
    /// sound identical, while the same note retriggered twice is not a carbon
    /// copy (§2.7).
    pub fn note_on(&mut self, ctx: &NoteContext, params: &DfParams) {
        self.note = ctx.note;
        self.tuning = sanitize_range(ctx.tuning_semitones, -128.0, 128.0);
        self.pitch_offset = 0.0;
        self.velocity = sanitize_unit(ctx.velocity);
        self.active = true;

        let mut rng = XorShift32::new(
            self.seed
                ^ ((ctx.note as u32) << 8)
                ^ ((ctx.channel as u32) << 16)
                ^ (ctx.note_id as u32)
                ^ self.retrigger_seq.wrapping_mul(0x9E37_79B9),
        );
        self.retrigger_seq = self.retrigger_seq.wrapping_add(1);
        let random_phase = rng.next_f32();
        let random_offset = rng.next_f32();
        let random_width = self.phase_random.clamp(0.0, 1.0);

        self.phase_main = (random_width * random_phase) as f64;
        if self.phase_main >= 1.0 {
            self.phase_main -= 1.0;
        }
        self.phase_frac = self.phase_main;
        self.phase_offset = random_width * random_offset;
        self.phase_sub = 0.0;
        self.triangle_main = 0.0;
        self.triangle_frac = 0.0;
        self.adaa_prev = 0.0;
        self.adaa_prev_f = 0.0;
        self.tone_lp = 0.0;
        self.dc_x1 = 0.0;
        self.dc_y1 = 0.0;

        let seed_bits = self.seed.rotate_left(7)
            ^ self.seed.rotate_right(11)
            ^ ((ctx.note as u32) << 17)
            ^ ((ctx.channel as u32) << 24)
            ^ self.retrigger_seq.wrapping_mul(0x85EB_CA6B);
        let seed_phase = seed_bits as f32 / u32::MAX as f32;
        self.fracture_pos = 0.5 + 0.25 * (TAU * seed_phase).sin();

        self.drift_main
            .reset(self.seed ^ ((ctx.note as u32) << 3) ^ 0xA5A5_5A5A ^ self.retrigger_seq);
        self.drift_frac
            .reset(self.seed ^ ((ctx.note as u32) << 5) ^ 0x5A5A_A5A5 ^ self.retrigger_seq);
        self.drift_main_cents = 0.0;
        self.drift_frac_cents = 0.0;
        self.noise
            .reset(self.seed ^ ((ctx.note as u32) << 9) ^ self.retrigger_seq);
        self.pink = [0.0; 7];

        self.update_targets(params);
        self.smooth = self.target;
        self.retrigger_gate = 0.0;
        self.wave_current = sanitize_wave(params.wave);
        self.wave_prev = self.wave_current;
        self.wave_mix = 1.0;
    }

    /// Releases the note.
    ///
    /// Digital Fracture has no release tail of its own: the voice amplitude
    /// envelope keeps calling `render_add` until the release finishes.
    pub fn note_off(&mut self) {}

    /// Copies the effective parameters into the smoothing targets.
    pub fn set_params(&mut self, params: &DfParams) {
        self.update_targets(params);
    }

    /// Overrides the Advanced `phase_random` amount used at note-on.
    ///
    /// This is an additive helper for the missing `AdvParams` hook; it does not
    /// modify the frozen parameter contract.
    pub fn set_phase_random(&mut self, amount: f32) {
        self.phase_random = sanitize_unit(amount);
    }

    /// Overrides the Advanced `osc_drift` amount (`0..1`).
    pub fn set_osc_drift(&mut self, amount: f32) {
        self.osc_drift = sanitize_unit(amount);
    }

    /// Sets the `MainParams::tuning_ref_hz` reference (default `440 Hz`).
    pub fn set_tuning_reference(&mut self, hz: f32) {
        if hz.is_finite() && hz > 0.0 {
            self.tuning_reference = hz.clamp(415.0, 465.0);
        }
    }

    /// Applies the glide pitch bend and MPE tuning offset in semitones.
    ///
    /// This is the additive hook `Voice` uses because the frozen `DfParams`
    /// surface does not carry performance pitch.
    pub fn set_pitch_offset(&mut self, semitones: f32) {
        self.pitch_offset = sanitize_range(semitones, -128.0, 128.0);
    }

    /// Adds the engine output to a mono voice buffer.
    ///
    /// The output is the Digital Fracture signal *before* `df_level`; the voice
    /// applies the level once and uses this same signal as the CR excitation
    /// (§2.6/§8). `df_on` is gated here with a 5 ms ramp because `Voice` has no
    /// local bypass hook.
    pub fn render_add(
        &mut self,
        out: &mut [f32],
        frames: usize,
        mods: &ModFrame,
        params: &DfParams,
    ) {
        self.update_targets(params);
        let frames = frames.min(out.len());
        if !self.active || frames == 0 {
            self.last_sample = 0.0;
            return;
        }

        let sample_rate = self.sample_rate;
        let pitch_mod = sanitize_range(mods.pitch_semitones, -48.0, 48.0);
        let cutoff_octaves = sanitize_range(mods.cutoff_octaves, -8.0, 8.0);
        let tone_hz = (18_000.0 * 2.0_f32.powf(cutoff_octaves)).clamp(500.0, sample_rate * 0.45);
        let tone_coeff = 1.0 - (-TAU * tone_hz / sample_rate).exp();
        let dc_coeff = (1.0 - TAU * DC_CUTOFF_HZ / sample_rate).clamp(0.9, 0.999_99);
        let sub_octave = if params.sub_octave >= 2 { 2 } else { 1 };
        let sub_divisor = if sub_octave == 2 { 4.0 } else { 2.0 };

        let mut index = 0;
        while index < frames {
            let chunk = (frames - index).min(CONTROL_BLOCK);
            self.update_control();

            let pitch_semitones = self.smooth[P_PITCH];
            let detune_cents = self.smooth[P_DETUNE];
            let base_hz = midi_note_to_hz(
                self.note as f32 + self.tuning + self.pitch_offset + pitch_semitones + pitch_mod,
                self.tuning_reference,
            );
            let main_hz = clamp_frequency(
                base_hz * 2.0_f32.powf((self.drift_main_cents - detune_cents * 0.5) / 1200.0),
                sample_rate,
            );
            let frac_hz = clamp_frequency(
                base_hz * 2.0_f32.powf((self.drift_frac_cents + detune_cents * 0.5) / 1200.0),
                sample_rate,
            );
            let sub_hz = clamp_frequency(base_hz / sub_divisor, sample_rate);

            let dt_main = main_hz / sample_rate;
            let dt_frac = frac_hz / sample_rate;
            let dt_sub = sub_hz / sample_rate;
            let step_main = f64::from(dt_main);
            let step_frac = f64::from(dt_frac);
            let step_sub = f64::from(dt_sub);

            // All smoothed controls below are held for the whole control block
            // by `update_control`, so they are hoisted out of the sample loop.
            let a = self.smooth[P_FRACTURE];
            let fractured = self.wave_current == 5 || self.wave_prev == 5;
            let a_eff = if fractured { a.max(0.2) } else { a };
            let fracture_on = a_eff > 1.0e-5;
            let width = self.smooth[P_WIDTH];
            let warp = 1.0 + 0.75 * a_eff;
            let shaper_width = 0.01 + 0.04 * a_eff;
            let warped_dt = (dt_frac * warp).min(0.49);
            let phase_base = f64::from(self.smooth[P_PHASE]) + f64::from(self.phase_offset);
            let wave_mix = self.wave_mix;

            let fold = self.smooth[P_FOLD];
            let fold_on = fold > 1.0e-5;
            let fold_gain = 1.0 + 4.0 * fold;

            let sub = self.smooth[P_SUB];
            let sub_on = sub > 1.0e-6;

            let noise_amount = self.smooth[P_NOISE];
            let noise_on = noise_amount > 1.0e-6;
            let color = self.smooth[P_COLOR];
            let pink_on = color > 1.0e-3;

            let drive = self.smooth[P_DRIVE];
            let drive_on = drive > 1.0e-5;
            let pre = 10.0_f32.powf(0.9 * drive);
            let drive_norm = pre.sqrt();
            let drive_mix = (drive * 10.0).min(1.0);
            let on_gain = self.smooth[P_ON];

            for output_sample in &mut out[index..index + chunk] {
                let phase_main = self.phase_main as f32;
                let phase_frac = self.phase_frac as f32;

                let base_now = eval_wave(
                    self.wave_current,
                    phase_main,
                    width,
                    dt_main,
                    &mut self.triangle_main,
                );
                let base = if wave_mix < 1.0 {
                    let old = eval_wave(
                        self.wave_prev,
                        phase_main,
                        width,
                        dt_main,
                        &mut self.triangle_main,
                    );
                    old + (base_now - old) * wave_mix
                } else {
                    base_now
                };

                let mut signal = base;
                if fracture_on {
                    // Phase warp, the fixed per-note offset and bounded self-PM
                    // (§2.4). `phase_frac` is already a detuned accumulator.
                    let pm = 0.08 * a_eff * (TAU * phase_frac).sin();
                    let mut shaped_phase =
                        self.phase_frac * f64::from(warp) + phase_base + f64::from(pm);
                    shaped_phase -= shaped_phase.floor();
                    let shaped_phase_f32 = shaped_phase as f32;

                    let frac_now = eval_wave(
                        self.wave_current,
                        shaped_phase_f32,
                        width,
                        warped_dt,
                        &mut self.triangle_frac,
                    );
                    let frac_wave = if wave_mix < 1.0 {
                        let old = eval_wave(
                            self.wave_prev,
                            shaped_phase_f32,
                            width,
                            warped_dt,
                            &mut self.triangle_frac,
                        );
                        old + (frac_now - old) * wave_mix
                    } else {
                        frac_now
                    };

                    // Procedural stutter: a periodic phase discontinuity, not a
                    // slice of recorded audio. The fixed `fracture_pos` and the
                    // per-note seed make it reproducible.
                    let stutter = shaped_phase_f32 - self.fracture_pos;
                    let shaper = ((stutter - stutter.floor()) / shaper_width).tanh();
                    signal = (1.0 - a_eff) * base + a_eff * frac_wave * shaper;
                }

                if fold_on {
                    signal = (1.0 - fold) * signal + fold * (FRAC_PI_2 * fold_gain * signal).sin();
                }

                if sub_on {
                    let phase_sub = self.phase_sub as f32;
                    signal += 0.5 * sub * square_blep(phase_sub, dt_sub);
                }

                if noise_on {
                    let white = self.noise.next_white();
                    let pink = if pink_on { self.next_pink(white) } else { 0.0 };
                    signal += 0.5 * noise_amount * (white + (pink - white) * color);
                }

                if drive_on {
                    let wet = adaa_tanh(signal * pre, &mut self.adaa_prev, &mut self.adaa_prev_f)
                        / drive_norm;
                    signal += (wet - signal) * drive_mix;
                } else {
                    self.adaa_prev = 0.0;
                    self.adaa_prev_f = 0.0;
                }

                self.tone_lp += tone_coeff * (signal - self.tone_lp);
                self.tone_lp = self.tone_lp.clamp(-8.0, 8.0);
                self.tone_lp = flush_denormal(self.tone_lp);
                signal = self.tone_lp;

                let dc_input = if signal.is_finite() { signal } else { 0.0 };
                let dc_output = dc_input - self.dc_x1 + dc_coeff * self.dc_y1;
                self.dc_x1 = dc_input;
                self.dc_y1 = flush_denormal(dc_output);
                signal = if dc_output.is_finite() {
                    flush_denormal(dc_output)
                } else {
                    0.0
                };

                // On/off gate plus a short retrigger gate. Both are amplitude
                // envelopes local to DF; the voice owns the musical envelope.
                self.retrigger_gate = (self.retrigger_gate + self.gate_inc).min(1.0);
                signal *= on_gain * self.retrigger_gate;

                if !signal.is_finite() {
                    self.clear_filter_state();
                    signal = 0.0;
                }

                self.advance_phases(step_main, step_frac, step_sub);
                self.last_sample = signal;
                *output_sample += signal;
            }

            index += chunk;
        }
    }

    /// Last generated (pre-level) sample, used as the CR excitation.
    #[must_use]
    pub const fn last_sample(&self) -> f32 {
        self.last_sample
    }

    /// Deterministic seed for phase randomisation and noise.
    #[must_use]
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Note the engine is currently tuned to.
    #[must_use]
    pub const fn note(&self) -> u8 {
        self.note
    }

    /// Velocity captured at note-on.
    #[must_use]
    pub const fn velocity(&self) -> f32 {
        self.velocity
    }

    /// Render rate stored by [`DigitalFracture::prepare`].
    #[must_use]
    pub const fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Oversampling factor stored by [`DigitalFracture::prepare`].
    #[must_use]
    pub const fn oversample(&self) -> usize {
        self.oversample
    }

    /// Current Advanced `phase_random` override.
    #[must_use]
    pub const fn phase_random(&self) -> f32 {
        self.phase_random
    }

    /// Current Advanced `osc_drift` override.
    #[must_use]
    pub const fn osc_drift(&self) -> f32 {
        self.osc_drift
    }

    fn update_coefficients(&mut self) {
        let control_rate = (self.sample_rate / CONTROL_BLOCK as f32).max(1.0);
        self.smooth_coeff =
            (1.0 - (-1.0 / (SMOOTH_MS * 0.001 * control_rate)).exp()).clamp(0.0, 1.0);
        self.drift_coeff = (1.0 - (-TAU * 0.1 / control_rate).exp()).clamp(0.0, 1.0);
        self.gate_inc = (1.0 / (RETRIGGER_MS * 0.001 * self.sample_rate).max(1.0)).min(1.0);
        self.wave_inc = (1.0 / (SMOOTH_MS * 0.001 * control_rate).max(1.0)).min(1.0);
    }

    fn update_targets(&mut self, params: &DfParams) {
        self.target[P_ON] = if params.on { 1.0 } else { 0.0 };
        self.target[P_PITCH] = sanitize_range(params.pitch, -24.0, 24.0)
            + sanitize_range(params.fine, -100.0, 100.0) * 0.01;
        self.target[P_FOLD] = sanitize_unit(params.fold);
        self.target[P_FRACTURE] = sanitize_unit(params.fracture);
        self.target[P_DRIVE] = sanitize_unit(params.drive);
        self.target[P_WIDTH] = if params.pulse_width.is_finite() {
            params.pulse_width.clamp(0.05, 0.95)
        } else {
            0.5
        };
        self.target[P_SUB] = sanitize_unit(params.sub_level);
        self.target[P_NOISE] = sanitize_unit(params.noise_level);
        self.target[P_COLOR] = if params.noise_color >= 1 { 1.0 } else { 0.0 };
        self.target[P_PHASE] = sanitize_unit(params.phase);
        self.target[P_DETUNE] = sanitize_range(params.detune, 0.0, 50.0);

        let wave = sanitize_wave(params.wave);
        if wave != self.wave_current {
            self.wave_prev = self.wave_current;
            self.wave_current = wave;
            self.wave_mix = 0.0;
        }
    }

    fn update_control(&mut self) {
        for slot in 0..P_COUNT {
            let target = self.target[slot];
            let value = self.smooth[slot] + self.smooth_coeff * (target - self.smooth[slot]);
            self.smooth[slot] = if value.is_finite() {
                flush_denormal(value)
            } else {
                target
            };
        }

        if self.osc_drift > 0.0 {
            let depth = DRIFT_CENTS * self.osc_drift;
            let main_target = self.drift_main.next(depth);
            let frac_target = self.drift_frac.next(depth);
            self.drift_main_cents += self.drift_coeff * (main_target - self.drift_main_cents);
            self.drift_frac_cents += self.drift_coeff * (frac_target - self.drift_frac_cents);
            self.drift_main_cents = flush_denormal(self.drift_main_cents);
            self.drift_frac_cents = flush_denormal(self.drift_frac_cents);
        } else {
            self.drift_main_cents = 0.0;
            self.drift_frac_cents = 0.0;
        }

        self.wave_mix = (self.wave_mix + self.wave_inc).min(1.0);
    }

    fn advance_phases(&mut self, dt_main: f64, dt_frac: f64, dt_sub: f64) {
        self.phase_main += dt_main;
        if self.phase_main >= 1.0 {
            self.phase_main -= 1.0;
        }
        self.phase_frac += dt_frac;
        if self.phase_frac >= 1.0 {
            self.phase_frac -= 1.0;
        }
        self.phase_sub += dt_sub;
        if self.phase_sub >= 1.0 {
            self.phase_sub -= 1.0;
        }
    }

    fn clear_filter_state(&mut self) {
        self.triangle_main = 0.0;
        self.triangle_frac = 0.0;
        self.adaa_prev = 0.0;
        self.adaa_prev_f = 0.0;
        self.tone_lp = 0.0;
        self.dc_x1 = 0.0;
        self.dc_y1 = 0.0;
        self.drift_main_cents = 0.0;
        self.drift_frac_cents = 0.0;
        if !self.phase_main.is_finite() {
            self.phase_main = 0.0;
        }
        if !self.phase_frac.is_finite() {
            self.phase_frac = 0.0;
        }
        if !self.phase_sub.is_finite() {
            self.phase_sub = 0.0;
        }
        self.pink.fill(0.0);
    }

    #[inline]
    fn next_pink(&mut self, white: f32) -> f32 {
        let b = &mut self.pink;
        let w = if white.is_finite() {
            white.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        b[0] = 0.998_86 * b[0] + w * 0.055_517_9;
        b[1] = 0.993_32 * b[1] + w * 0.075_075_9;
        b[2] = 0.969_00 * b[2] + w * 0.153_852;
        b[3] = 0.866_50 * b[3] + w * 0.310_485_6;
        b[4] = 0.550_00 * b[4] + w * 0.532_952_2;
        b[5] = -0.761_6 * b[5] - w * 0.016_898_0;
        let output = (b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.536_2) * 0.11;
        b[6] = w * 0.115_926;
        for value in b.iter_mut() {
            *value = flush_denormal(*value);
        }
        if output.is_finite() {
            flush_denormal(output)
        } else {
            0.0
        }
    }
}

impl Default for DigitalFracture {
    fn default() -> Self {
        Self::new(0)
    }
}

#[inline]
fn sanitize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_range(value: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_wave(wave: i32) -> i32 {
    wave.clamp(0, 5)
}

#[inline]
fn clamp_frequency(hz: f32, sample_rate: f32) -> f32 {
    if hz.is_finite() && sample_rate.is_finite() && sample_rate > 0.0 {
        hz.clamp(0.01, sample_rate * 0.45)
    } else {
        0.01
    }
}

/// First-order PolyBLEP residual around a phase-0 discontinuity.
#[inline]
fn poly_blep(phase: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    if phase < dt {
        let t = phase / dt;
        2.0 * t - t * t - 1.0
    } else if phase > 1.0 - dt {
        let t = (phase - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

#[inline]
fn square_blep(phase: f32, dt: f32) -> f32 {
    let naive = if phase < 0.5 { 1.0 } else { -1.0 };
    let shifted = if phase >= 0.5 {
        phase - 0.5
    } else {
        phase + 0.5
    };
    naive + poly_blep(phase, dt) - poly_blep(shifted, dt)
}

#[inline]
fn pulse_blep(phase: f32, width: f32, dt: f32) -> f32 {
    let width = width.clamp(0.05, 0.95);
    let naive = if phase < width { 1.0 } else { -1.0 };
    // A pulse has a DC offset of `2*width - 1`; remove it (§2.3).
    let mut shifted = phase + 1.0 - width;
    if shifted >= 1.0 {
        shifted -= 1.0;
    }
    naive - (2.0 * width - 1.0) + poly_blep(phase, dt) - poly_blep(shifted, dt)
}

#[inline]
fn triangle_blep(phase: f32, dt: f32, state: &mut f32) -> f32 {
    let square = square_blep(phase, dt);
    *state = *state * TRIANGLE_LEAK + 2.0 * square * dt;
    if !state.is_finite() {
        *state = 0.0;
    }
    *state = state.clamp(-1.5, 1.5);
    flush_denormal(*state)
}

#[inline]
fn eval_wave(wave: i32, phase: f32, width: f32, dt: f32, triangle: &mut f32) -> f32 {
    // Callers always pass a wrapped phase; keep a cheap guard for the odd
    // non-finite value instead of a division per sample.
    let phase = if phase.is_finite() && (0.0..1.0).contains(&phase) {
        phase
    } else {
        phase.rem_euclid(1.0)
    };
    match wave {
        1 => square_blep(phase, dt),
        2 => pulse_blep(phase, width, dt),
        3 => triangle_blep(phase, dt, triangle),
        4 => (TAU * phase).sin(),
        // Saw and the fractured base both use a band-limited falling saw.
        _ => 2.0 * phase - 1.0 - poly_blep(phase, dt),
    }
}

/// Antiderivative of `tanh`, used for first-order ADAA.
#[inline]
fn tanh_antiderivative(value: f32) -> f32 {
    let magnitude = value.abs();
    magnitude + (-2.0 * magnitude).exp().ln_1p() - LN_2
}

/// First-order antiderivative anti-aliased `tanh` (§1).
#[inline]
fn adaa_tanh(value: f32, previous: &mut f32, previous_f: &mut f32) -> f32 {
    let current = if value.is_finite() {
        value.clamp(-16.0, 16.0)
    } else {
        0.0
    };
    let last = if previous.is_finite() {
        previous.clamp(-16.0, 16.0)
    } else {
        0.0
    };
    let current_f = tanh_antiderivative(current);
    let last_f = if previous_f.is_finite() {
        *previous_f
    } else {
        tanh_antiderivative(last)
    };
    let delta = current - last;
    let output = if delta.abs() < 1.0e-6 {
        (0.5 * (current + last)).tanh()
    } else {
        (current_f - last_f) / delta
    };
    *previous = current;
    *previous_f = current_f;
    if output.is_finite() {
        flush_denormal(output)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_RATE: f32 = 48_000.0;

    fn context(note: u8, seed: u32) -> NoteContext {
        NoteContext {
            note,
            velocity: 0.8,
            channel: 0,
            note_id: note as i32,
            seed,
            ..NoteContext::default()
        }
    }

    fn engine(params: &DfParams) -> DigitalFracture {
        let mut engine = DigitalFracture::new(0x1234_5678);
        engine.set_phase_random(0.0);
        engine.set_osc_drift(0.0);
        engine.prepare(TEST_RATE, 1);
        engine.set_params(params);
        engine
    }

    fn render_into(engine: &mut DigitalFracture, params: &DfParams, buffer: &mut [f32]) {
        buffer.fill(0.0);
        engine.render_add(buffer, buffer.len(), &ModFrame::default(), params);
    }

    fn rms(buffer: &[f32]) -> f32 {
        if buffer.is_empty() {
            return 0.0;
        }
        let sum: f32 = buffer.iter().map(|sample| sample * sample).sum();
        (sum / buffer.len() as f32).sqrt()
    }

    fn frequency_from_crossings(buffer: &[f32], sample_rate: f32) -> f32 {
        let mut first = None;
        let mut last = 0.0_f32;
        let mut count = 0usize;
        for index in 1..buffer.len() {
            if buffer[index - 1] <= 0.0 && buffer[index] > 0.0 {
                let span = buffer[index] - buffer[index - 1];
                let fraction = if span.abs() > 0.0 {
                    -buffer[index - 1] / span
                } else {
                    0.0
                };
                let time = (index - 1) as f32 + fraction;
                if first.is_none() {
                    first = Some(time);
                }
                last = time;
                count += 1;
            }
        }
        if count < 2 {
            return 0.0;
        }
        (count - 1) as f32 * sample_rate / (last - first.unwrap_or(0.0))
    }

    #[test]
    fn a4_sine_is_440_hz_at_every_render_rate() {
        let params = DfParams {
            wave: 4,
            fracture: 0.0,
            fold: 0.0,
            drive: 0.0,
            detune: 0.0,
            ..DfParams::default()
        };
        for rate in [48_000.0_f32, 96_000.0, 192_000.0] {
            let mut df = DigitalFracture::new(0x1234_5678);
            df.set_phase_random(0.0);
            df.set_osc_drift(0.0);
            df.prepare(rate, (rate / TEST_RATE) as usize);
            df.set_params(&params);
            df.note_on(&context(69, 7), &params);
            let mut buffer = [0.0_f32; 9_600];
            render_into(&mut df, &params, &mut buffer);
            // Skip the 2 ms retrigger gate.
            let skip = (0.003 * rate) as usize;
            let frequency = frequency_from_crossings(&buffer[skip..], rate);
            assert!(
                (frequency - 440.0).abs() < 0.44,
                "expected 440 Hz at {rate} Hz, got {frequency}"
            );
        }
    }

    #[test]
    fn every_waveform_is_bounded_and_audible() {
        let mut first = [0.0_f32; 512];
        for wave in 0..=5 {
            let params = DfParams {
                wave,
                fracture: if wave == 5 { 0.5 } else { 0.2 },
                fold: 0.2,
                drive: 0.2,
                ..DfParams::default()
            };
            let mut df = engine(&params);
            df.note_on(&context(60, 11), &params);
            let mut buffer = [0.0_f32; 2_048];
            render_into(&mut df, &params, &mut buffer);
            assert!(buffer.iter().all(|sample| sample.is_finite()));
            assert!(buffer.iter().all(|sample| sample.abs() < 4.0));
            assert!(rms(&buffer) > 1.0e-3, "wave {wave} is silent");
            if wave == 0 {
                first.copy_from_slice(&buffer[..512]);
            } else {
                assert!(
                    buffer[..512]
                        .iter()
                        .zip(first.iter())
                        .any(|(left, right)| (left - right).abs() > 1.0e-4),
                    "wave {wave} matches the saw"
                );
            }
        }
    }

    #[test]
    fn self_pm_is_bounded_and_changes_the_waveform() {
        let clean = DfParams {
            wave: 0,
            fracture: 0.0,
            fold: 0.0,
            drive: 0.0,
            ..DfParams::default()
        };
        let fractured = DfParams {
            fracture: 1.0,
            ..clean
        };
        let mut plain = engine(&clean);
        plain.note_on(&context(57, 31), &clean);
        let mut plain_buffer = [0.0_f32; 2_048];
        render_into(&mut plain, &clean, &mut plain_buffer);

        let mut warped = engine(&fractured);
        warped.note_on(&context(57, 31), &fractured);
        let mut warped_buffer = [0.0_f32; 2_048];
        render_into(&mut warped, &fractured, &mut warped_buffer);

        assert!(warped_buffer.iter().all(|sample| sample.is_finite()));
        assert!(warped_buffer.iter().all(|sample| sample.abs() < 4.0));
        let difference = warped_buffer
            .iter()
            .zip(plain_buffer.iter())
            .map(|(left, right)| (left - right).abs())
            .fold(0.0_f32, f32::max);
        assert!(difference > 1.0e-2, "self-PM had no effect");
    }

    #[test]
    fn wavefold_is_stable_and_changes_timbre() {
        let plain = DfParams {
            wave: 4,
            fracture: 0.0,
            fold: 0.0,
            drive: 0.0,
            ..DfParams::default()
        };
        let folded = DfParams { fold: 1.0, ..plain };
        let mut clean = engine(&plain);
        clean.note_on(&context(60, 5), &plain);
        let mut clean_buffer = [0.0_f32; 2_048];
        render_into(&mut clean, &plain, &mut clean_buffer);

        let mut folder = engine(&folded);
        folder.note_on(&context(60, 5), &folded);
        let mut folded_buffer = [0.0_f32; 2_048];
        render_into(&mut folder, &folded, &mut folded_buffer);

        assert!(folded_buffer.iter().all(|sample| sample.is_finite()));
        assert!(folded_buffer.iter().all(|sample| sample.abs() <= 1.5));
        assert!(
            folded_buffer
                .iter()
                .zip(clean_buffer.iter())
                .any(|(left, right)| (left - right).abs() > 1.0e-3)
        );
    }

    #[test]
    fn on_gate_silences_and_recovers() {
        let mut off = DfParams {
            on: false,
            drive: 0.0,
            ..DfParams::default()
        };
        let mut df = engine(&off);
        df.note_on(&context(60, 3), &off);
        let mut buffer = [0.0_f32; 1_024];
        render_into(&mut df, &off, &mut buffer);
        assert!(buffer.iter().all(|sample| *sample == 0.0));

        off.on = true;
        df.set_params(&off);
        render_into(&mut df, &off, &mut buffer);
        assert!(rms(&buffer) > 1.0e-3);
    }

    #[test]
    fn retrigger_is_deterministic_and_starts_from_silence() {
        let params = DfParams::default();
        let mut first = engine(&params);
        let mut second = engine(&params);
        first.note_on(&context(64, 21), &params);
        second.note_on(&context(64, 21), &params);

        let mut first_buffer = [0.0_f32; 1_024];
        let mut second_buffer = [0.0_f32; 1_024];
        render_into(&mut first, &params, &mut first_buffer);
        render_into(&mut second, &params, &mut second_buffer);
        assert_eq!(first_buffer, second_buffer);

        // Retrigger count is part of the deterministic identity.
        first.note_on(&context(64, 21), &params);
        second.note_on(&context(64, 21), &params);
        render_into(&mut first, &params, &mut first_buffer);
        render_into(&mut second, &params, &mut second_buffer);
        assert_eq!(first_buffer, second_buffer);

        // A new retrigger starts at the beginning of the 2 ms gate.
        assert!(first_buffer[0].abs() < 1.0e-6);
        assert!(first_buffer.iter().any(|sample| sample.abs() > 1.0e-3));
        assert_eq!(first.last_sample(), first_buffer[first_buffer.len() - 1]);
    }

    #[test]
    fn denormals_are_flushed() {
        assert_eq!(flush_denormal(1.0e-30), 0.0);
        assert_eq!(flush_denormal(-1.0e-25), 0.0);
        assert_eq!(flush_denormal(0.0), 0.0);
        assert!(flush_denormal(1.0e-19).abs() >= 1.0e-20);
    }

    #[test]
    fn phase_randomisation_is_seed_deterministic() {
        let params = DfParams {
            fracture: 0.0,
            drive: 0.0,
            ..DfParams::default()
        };
        let mut first = DigitalFracture::new(1);
        let mut second = DigitalFracture::new(1);
        let mut other = DigitalFracture::new(2);
        for engine in [&mut first, &mut second, &mut other] {
            engine.set_phase_random(1.0);
            engine.set_osc_drift(0.0);
            engine.prepare(TEST_RATE, 1);
            engine.set_params(&params);
            engine.note_on(&context(60, 9), &params);
        }
        let mut first_buffer = [0.0_f32; 512];
        let mut second_buffer = [0.0_f32; 512];
        let mut other_buffer = [0.0_f32; 512];
        render_into(&mut first, &params, &mut first_buffer);
        render_into(&mut second, &params, &mut second_buffer);
        render_into(&mut other, &params, &mut other_buffer);
        assert_eq!(first_buffer, second_buffer);
        assert!(first_buffer != other_buffer);
    }

    #[test]
    fn white_and_pink_noise_have_the_expected_color() {
        let mut df = DigitalFracture::new(0xABCD_EF01);
        df.prepare(TEST_RATE, 1);
        let mut white = [0.0_f32; 16_384];
        let mut pink = [0.0_f32; 16_384];
        for sample in &mut white {
            *sample = df.noise.next_white();
        }
        // Reset the pink poles before the second run.
        df.pink = [0.0; 7];
        for sample in &mut pink {
            let value = df.noise.next_white();
            *sample = df.next_pink(value);
        }
        let white_rms = rms(&white);
        let pink_rms = rms(&pink);
        assert!((0.5..0.65).contains(&white_rms), "white RMS {white_rms}");
        assert!((0.05..0.25).contains(&pink_rms), "pink RMS {pink_rms}");
        assert!(pink_rms < white_rms);

        let white_correlation = correlation(&white);
        let pink_correlation = correlation(&pink);
        assert!(
            pink_correlation > white_correlation,
            "pink must be more correlated: {pink_correlation} vs {white_correlation}"
        );
    }

    #[test]
    fn sub_frequency_tracks_one_and_two_octaves() {
        for (octave, divisor) in [(1, 2.0_f32), (2, 4.0_f32)] {
            let params = DfParams {
                wave: 4,
                fracture: 0.0,
                fold: 0.0,
                drive: 0.0,
                sub_level: 1.0,
                sub_octave: octave,
                ..DfParams::default()
            };
            let mut df = engine(&params);
            df.note_on(&context(69, 17), &params);
            // Bring the sub in without waiting for the control-rate smoother.
            let mut buffer = [0.0_f32; 4_096];
            render_into(&mut df, &params, &mut buffer);
            let settled = &buffer[512..];
            let sub_magnitude = dft_magnitude(settled, 440.0 / divisor, TEST_RATE);
            let fundamental = dft_magnitude(settled, 440.0, TEST_RATE);
            assert!(
                sub_magnitude > fundamental * 0.02,
                "octave {octave} sub missing: {sub_magnitude} vs {fundamental}"
            );
        }
    }

    #[test]
    fn dc_blocker_removes_pulse_offset() {
        let params = DfParams {
            wave: 2,
            pulse_width: 0.9,
            fracture: 0.0,
            fold: 0.0,
            drive: 0.0,
            ..DfParams::default()
        };
        let mut df = engine(&params);
        df.note_on(&context(45, 4), &params);
        let mut buffer = [0.0_f32; 24_000];
        render_into(&mut df, &params, &mut buffer);
        let settled = &buffer[14_400..];
        let mean: f32 = settled.iter().sum::<f32>() / settled.len() as f32;
        // The pulse is zero-mean by construction; this bound is dominated by
        // the partial period covered by the measurement window.
        assert!(mean.abs() < 5.0e-3, "DC offset {mean}");
    }

    #[test]
    fn nan_inputs_and_modulation_do_not_poison_state() {
        let params = DfParams {
            pitch: f32::NAN,
            fine: f32::INFINITY,
            pulse_width: f32::NAN,
            fracture: f32::NAN,
            fold: f32::NEG_INFINITY,
            detune: f32::NAN,
            phase: f32::NAN,
            sub_level: f32::NAN,
            noise_level: f32::NAN,
            drive: f32::NAN,
            ..DfParams::default()
        };
        let mut df = engine(&params);
        df.note_on(&context(60, 1), &params);
        let mods = ModFrame {
            pitch_semitones: f32::NAN,
            cutoff_octaves: f32::INFINITY,
            ..ModFrame::default()
        };
        let mut buffer = [0.0_f32; 4_096];
        buffer.fill(0.0);
        let frames = buffer.len();
        df.render_add(&mut buffer, frames, &mods, &params);
        assert!(buffer.iter().all(|sample| sample.is_finite()));
        assert!(buffer.iter().all(|sample| sample.abs() < 4.0));

        let recovered = DfParams::default();
        df.set_params(&recovered);
        buffer.fill(0.0);
        df.render_add(&mut buffer, frames, &ModFrame::default(), &recovered);
        assert!(rms(&buffer) > 1.0e-3);
    }

    #[test]
    fn drive_increases_distortion_from_a_clean_zero() {
        let base = DfParams {
            wave: 4,
            fracture: 0.0,
            fold: 0.0,
            drive: 0.0,
            detune: 0.0,
            ..DfParams::default()
        };
        let mut clean = engine(&base);
        clean.note_on(&context(69, 2), &base);
        let mut clean_buffer = [0.0_f32; 32_768];
        render_into(&mut clean, &base, &mut clean_buffer);

        let driven_params = DfParams { drive: 1.0, ..base };
        let mut driven = engine(&driven_params);
        driven.note_on(&context(69, 2), &driven_params);
        let mut driven_buffer = [0.0_f32; 32_768];
        render_into(&mut driven, &driven_params, &mut driven_buffer);

        // Skip the gate and the slow DC-blocker transient before measuring.
        let clean_settled = &clean_buffer[16_384..];
        let driven_settled = &driven_buffer[16_384..];
        let clean_harmonic = dft_magnitude(clean_settled, 1_320.0, TEST_RATE);
        let driven_harmonic = dft_magnitude(driven_settled, 1_320.0, TEST_RATE);
        let clean_fundamental = dft_magnitude(clean_settled, 440.0, TEST_RATE);
        let driven_fundamental = dft_magnitude(driven_settled, 440.0, TEST_RATE);
        assert!(
            clean_harmonic <= clean_fundamental * 1.0e-3,
            "clean harmonic {} fundamental {}",
            clean_harmonic,
            clean_fundamental
        );
        assert!(driven_harmonic > driven_fundamental * 1.0e-2);
    }

    #[test]
    fn aliasing_is_below_budget_at_two_and_four_times() {
        for (rate, budget) in [(96_000.0_f32, -60.0_f32), (192_000.0_f32, -75.0_f32)] {
            let params = DfParams {
                wave: 0,
                fracture: 0.0,
                fold: 0.0,
                drive: 0.0,
                ..DfParams::default()
            };
            let mut df = DigitalFracture::new(0xCAFE_BABE);
            df.set_phase_random(0.0);
            df.set_osc_drift(0.0);
            df.prepare(rate, (rate / 48_000.0) as usize);
            df.set_params(&params);
            // A4, 1 kHz-ish is the acceptance reference; use a note that lands
            // near 1 kHz with a non-integer rate ratio so aliases do not hide
            // behind the harmonic series.
            df.note_on(&context(83, 13), &params);
            let mut buffer = [0.0_f32; 16_384];
            render_into(&mut df, &params, &mut buffer);
            let settled = &buffer[512..];
            let fundamental = 440.0 * 2.0_f32.powf((83.0 - 69.0) / 12.0);
            let alias_db = alias_level_db(settled, fundamental, rate);
            assert!(
                alias_db < budget,
                "alias {alias_db} dB above budget {budget} dB at {rate} Hz"
            );
        }
    }

    fn correlation(buffer: &[f32]) -> f32 {
        let mean: f32 = buffer.iter().sum::<f32>() / buffer.len() as f32;
        let mut numerator = 0.0;
        let mut denominator = 0.0;
        for index in 0..buffer.len() {
            let current = buffer[index] - mean;
            let next = buffer[(index + 1) % buffer.len()] - mean;
            numerator += current * next;
            denominator += current * current;
        }
        if denominator > 0.0 {
            numerator / denominator
        } else {
            0.0
        }
    }

    fn dft_magnitude(buffer: &[f32], frequency: f32, sample_rate: f32) -> f32 {
        let length = buffer.len();
        if length == 0 {
            return 0.0;
        }
        let mut real = 0.0_f32;
        let mut imaginary = 0.0_f32;
        for (index, sample) in buffer.iter().enumerate() {
            let position = index as f32 / length as f32;
            // Blackman-Harris window keeps harmonic leakage far below the
            // alias budget.
            let window = 0.358_75 - 0.488_29 * (TAU * position).cos()
                + 0.141_28 * (2.0 * TAU * position).cos()
                - 0.011_68 * (3.0 * TAU * position).cos();
            let angle = TAU * frequency * index as f32 / sample_rate;
            let value = sample * window;
            real += value * angle.cos();
            imaginary -= value * angle.sin();
        }
        (real * real + imaginary * imaginary).sqrt() / length as f32
    }

    fn alias_level_db(buffer: &[f32], fundamental: f32, sample_rate: f32) -> f32 {
        let reference = dft_magnitude(buffer, fundamental, sample_rate).max(1.0e-9);
        let first_aliased = (sample_rate * 0.5 / fundamental).ceil() as usize;
        let last_aliased = (sample_rate / fundamental).ceil() as usize;
        let mut peak = 0.0_f32;
        for harmonic in first_aliased..=last_aliased {
            let alias = (harmonic as f32 * fundamental - sample_rate).abs();
            if alias < 40.0 || alias > sample_rate * 0.48 {
                continue;
            }
            // Skip aliases that land on a true harmonic (they are not
            // separable with this window).
            let ratio = alias / fundamental;
            let nearest = ratio.round();
            if (ratio - nearest).abs() < 0.08 {
                continue;
            }
            peak = peak.max(dft_magnitude(buffer, alias, sample_rate));
        }
        if peak > 0.0 {
            20.0 * (peak / reference).log10()
        } else {
            -200.0
        }
    }
}
