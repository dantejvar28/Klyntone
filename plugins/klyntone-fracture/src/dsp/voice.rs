//! One polyphonic voice: Digital Fracture + Cinematic Resonance + Cosmic
//! Atmosphere + Procedural Transient, amp envelopes, pan, gain and the 2 ms
//! steal fade.
//!
//! The four source engines are WP3–WP6 stubs in this work package. `Voice`
//! already wires their frozen interfaces and adds a tiny, deterministic test
//! oscillator (`set_test_tone`) so WP2 can exercise allocation, stealing and
//! block handling with real samples. WP3 replaces the test oscillator with the
//! real Digital Fracture source.

use core::f32::consts::{PI, TAU};

use crate::dsp::engines::{
    CinematicResonance, CosmicAtmosphere, DigitalFracture, ProceduralTransient,
};
use crate::dsp::identity::tear::{SawTear, TearSettings};
use crate::dsp::{Adsr, EnvSettings};
use crate::dsp::{
    CONTROL_BLOCK, MAX_OVERSAMPLE, ModFrame, NoteContext, flush_denormal, midi_note_to_hz,
};
use crate::params::{FractureParams, IdentityParams};

/// Amplitude of the WP2 test oscillator, per voice. Chosen so a full 16-voice
/// chord stays below unity before the chain limiter exists.
const TEST_TONE_LEVEL: f32 = 0.04;
/// Default steal fade in milliseconds (§9.9).
pub const STEAL_FADE_MS: f32 = 2.0;
/// Additive send gain of the per-voice Saw Tear, multiplied by `id_tearing`.
///
/// T4 contract: the tear is additive, not a replacement, so `id_tearing` is
/// scaled here rather than inside the processor. `0.5` keeps the three factory
/// Saw Tear presets below the -1 dBFS ceiling (see
/// `tests/tear_integration.rs`) while the mapped 2–8 kHz layer stays audible.
/// With `id_tearing == 0` the branch is skipped entirely and the voice output is
/// bit-identical to the pre-T4 path.
pub const TEAR_SEND_TRIM: f32 = 0.5;

/// Voice lifecycle state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoiceState {
    /// Slot is available.
    #[default]
    Free,
    /// Note is held.
    Active,
    /// Note-off received; envelopes and tails are still running.
    Released,
    /// Voice is being faded out before reuse.
    Stealing,
}

/// Fixed-length linear fade applied to the old note while a slot is stolen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StealFade {
    remaining: u32,
    total: u32,
}

impl StealFade {
    /// Starts a fade of `ms` milliseconds at `sample_rate`.
    pub fn start(&mut self, sample_rate: f32, ms: f32) {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let frames = (sample_rate * (ms.max(0.0) * 0.001)).round().max(1.0) as u32;
        self.total = frames;
        self.remaining = frames;
    }

    /// Clears the fade.
    pub fn reset(&mut self) {
        self.remaining = 0;
        self.total = 0;
    }

    /// True while the old note is still fading.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.remaining > 0
    }

    /// Current gain in `0..=1`.
    #[must_use]
    pub fn gain(&self) -> f32 {
        if self.total == 0 || self.remaining == 0 {
            1.0
        } else {
            self.remaining as f32 / self.total as f32
        }
    }

    /// Advances the fade by `frames` samples.
    pub fn advance(&mut self, frames: usize) {
        self.remaining = self
            .remaining
            .saturating_sub(frames.min(u32::MAX as usize) as u32);
    }

    /// Remaining frames.
    #[must_use]
    pub const fn remaining(&self) -> u32 {
        self.remaining
    }
}

/// One polyphonic voice.
///
/// `note` is the allocation identity (used for note-off matching). During a
/// steal, `sounding_note` and the engines keep the old note until the fade has
/// finished, so the new note cannot click.
pub struct Voice {
    /// Current lifecycle state.
    pub state: VoiceState,
    /// MIDI note number (allocation identity).
    pub note: u8,
    /// MIDI channel.
    pub channel: u8,
    /// Host note ID or fallback identity.
    pub note_id: i32,
    /// Monotonic allocation sequence.
    pub seq: u64,
    /// Normalized velocity.
    pub velocity: f32,
    /// Per-note pressure in `0..1`.
    pub aftertouch: f32,
    /// MPE tuning in semitones.
    pub tuning: f32,
    /// MPE timbre in `0..1`.
    pub timbre: f32,
    /// Left pan gain for the current chunk.
    pub pan_l: f32,
    /// Right pan gain for the current chunk.
    pub pan_r: f32,
    /// Voice layer gain (unity in v1).
    pub layer_gain: f32,
    df: DigitalFracture,
    cr: CinematicResonance,
    ca: CosmicAtmosphere,
    pt: ProceduralTransient,
    amp_env: Adsr,
    aux_env: Adsr,
    steal_fade: StealFade,
    pending: Option<NoteContext>,
    seed: u32,
    render_rate: f32,
    oversample: usize,
    sounding_note: f32,
    glide_current: f32,
    glide_target: f32,
    glide_remaining: u32,
    glide_step: f32,
    glide_source: f32,
    /// Normalized bipolar pitch bend for this voice.
    bend: f32,
    /// True while a sustain pedal holds this note.
    sustain_held: bool,
    /// Engine bit mask published to the UI.
    engine_mask: u32,
    /// Velocity/aftertouch/layer gain captured at note-on.
    gain_scale: f32,
    test_tone: bool,
    test_phase: f32,
    nan_event: bool,
    scratch_df: [f32; CONTROL_BLOCK],
    scratch_cr_l: [f32; CONTROL_BLOCK],
    scratch_cr_r: [f32; CONTROL_BLOCK],
    scratch_ca_l: [f32; CONTROL_BLOCK],
    scratch_ca_r: [f32; CONTROL_BLOCK],
    scratch_pt_l: [f32; CONTROL_BLOCK],
    scratch_pt_r: [f32; CONTROL_BLOCK],
    scratch_tear: [f32; CONTROL_BLOCK],
    scratch_tear_gate: [f32; CONTROL_BLOCK],
    tear: SawTear,
    last_tear: TearSettings,
    tear_enabled: bool,
    /// Mirrors the Saw Tear clock elapsed time for the UI telemetry readouts.
    ///
    /// `SawTear` keeps its clock private, so the voice advances this counter by
    /// the same `n / render_rate` the processor covers. It never feeds audio;
    /// it only drives the read-only rate/phase shown in the editor.
    tear_elapsed_s: f32,
}

impl Voice {
    /// Default ADSR used by the voice until WP3 exposes envelope parameters.
    const ENV: EnvSettings = EnvSettings {
        attack_ms: 8.0,
        decay_ms: 180.0,
        sustain: 0.8,
        release_ms: 260.0,
    };

    /// Creates a free voice with a deterministic seed.
    pub fn new(seed: u32) -> Self {
        let render_rate = 48_000.0;
        let mut voice = Self {
            state: VoiceState::Free,
            note: 0,
            channel: 0,
            note_id: -1,
            seq: 0,
            velocity: 0.0,
            aftertouch: 0.0,
            tuning: 0.0,
            timbre: 0.0,
            pan_l: std::f32::consts::FRAC_1_SQRT_2,
            pan_r: std::f32::consts::FRAC_1_SQRT_2,
            layer_gain: 1.0,
            df: DigitalFracture::new(seed),
            cr: CinematicResonance::new(seed.wrapping_add(0x1111)),
            ca: CosmicAtmosphere::new(seed.wrapping_add(0x2222)),
            pt: ProceduralTransient::new(seed.wrapping_add(0x3333)),
            amp_env: Adsr::new(Self::ENV, render_rate),
            aux_env: Adsr::new(Self::ENV, render_rate),
            steal_fade: StealFade::default(),
            pending: None,
            seed,
            render_rate,
            oversample: 1,
            sounding_note: 0.0,
            glide_current: 0.0,
            glide_target: 0.0,
            glide_remaining: 0,
            glide_step: 0.0,
            glide_source: 0.0,
            bend: 0.0,
            sustain_held: false,
            engine_mask: 0,
            gain_scale: 0.0,
            test_tone: false,
            test_phase: 0.0,
            nan_event: false,
            scratch_df: [0.0; CONTROL_BLOCK],
            scratch_cr_l: [0.0; CONTROL_BLOCK],
            scratch_cr_r: [0.0; CONTROL_BLOCK],
            scratch_ca_l: [0.0; CONTROL_BLOCK],
            scratch_ca_r: [0.0; CONTROL_BLOCK],
            scratch_pt_l: [0.0; CONTROL_BLOCK],
            scratch_pt_r: [0.0; CONTROL_BLOCK],
            scratch_tear: [0.0; CONTROL_BLOCK],
            scratch_tear_gate: [0.0; CONTROL_BLOCK],
            tear: SawTear::new(TearSettings::saw_tear()),
            last_tear: TearSettings::saw_tear(),
            tear_enabled: true,
            tear_elapsed_s: 0.0,
        };
        voice.reset();
        voice
    }

    /// Prepares sample-rate-dependent state.
    ///
    /// `sample_rate` is the host rate; the voice renders at
    /// `sample_rate * oversample`, which is the rate used by envelopes and the
    /// source engines.
    pub fn prepare(&mut self, sample_rate: f32, oversample: usize) {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.oversample = oversample.clamp(1, MAX_OVERSAMPLE);
        self.render_rate = sample_rate * self.oversample as f32;
        self.amp_env.set_sample_rate(self.render_rate);
        self.aux_env.set_sample_rate(self.render_rate);
        self.amp_env.set_settings(Self::ENV);
        self.aux_env.set_settings(Self::ENV);
        self.df.prepare(self.render_rate, self.oversample);
        self.cr.prepare(self.render_rate, self.oversample);
        self.ca.prepare(self.render_rate, self.oversample);
        self.pt.prepare(self.render_rate, self.oversample);
        self.tear.prepare(self.render_rate);
        self.reset();
    }

    /// Updates the render rate without touching engine buffers.
    pub fn set_oversample(&mut self, oversample: usize) {
        let oversample = oversample.clamp(1, MAX_OVERSAMPLE);
        if oversample == self.oversample {
            return;
        }
        let base = self.render_rate / self.oversample as f32;
        self.oversample = oversample;
        self.render_rate = base * oversample as f32;
        self.amp_env.set_sample_rate(self.render_rate);
        self.aux_env.set_sample_rate(self.render_rate);
    }

    /// Returns the slot to `Free`.
    pub fn reset(&mut self) {
        self.state = VoiceState::Free;
        self.note = 0;
        self.channel = 0;
        self.note_id = -1;
        self.seq = 0;
        self.velocity = 0.0;
        self.aftertouch = 0.0;
        self.tuning = 0.0;
        self.timbre = 0.0;
        self.pending = None;
        self.steal_fade.reset();
        self.amp_env.reset();
        self.aux_env.reset();
        self.df.reset();
        self.cr.reset();
        self.ca.reset();
        self.pt.reset();
        self.tear.reset();
        self.last_tear = TearSettings::from_identity(&IdentityParams::default());
        self.tear_elapsed_s = 0.0;
        // Free voices are always ready for the tear; the manager decides the
        // per-note budget at note-on and never changes it mid-note.
        self.tear_enabled = true;
        self.sounding_note = 0.0;
        self.glide_current = 0.0;
        self.glide_target = 0.0;
        self.glide_remaining = 0;
        self.glide_step = 0.0;
        self.glide_source = 0.0;
        self.bend = 0.0;
        self.sustain_held = false;
        self.engine_mask = 0;
        self.gain_scale = 0.0;
        self.test_phase = 0.0;
        self.pan_l = std::f32::consts::FRAC_1_SQRT_2;
        self.pan_r = std::f32::consts::FRAC_1_SQRT_2;
    }

    /// Starts a note on this slot.
    ///
    /// The manager assigns [`Voice::seq`] before calling this method; the seed
    /// is derived from it (§9.4).
    pub fn note_on(&mut self, ctx: &NoteContext, params: &FractureParams) {
        self.state = VoiceState::Active;
        self.sustain_held = false;
        self.note = ctx.note;
        self.channel = ctx.channel;
        self.note_id = ctx.note_id;
        self.velocity = sanitize_unit(ctx.velocity);
        self.aftertouch = sanitize_unit(ctx.pressure);
        self.tuning = sanitize_tuning(ctx.tuning_semitones);
        self.timbre = sanitize_unit(ctx.timbre);
        self.seed = if ctx.seed != 0 {
            ctx.seed
        } else {
            (params.adv.rng_seed as u32)
                ^ (ctx.note as u32) << 8
                ^ (ctx.channel as u32) << 16
                ^ (self.seq as u32)
        };
        self.layer_gain = 1.0;
        self.gain_scale = self.compute_gain_scale(params);
        self.engine_mask = engine_mask(params);
        self.apply_engine_hooks(params);
        self.begin_glide(ctx.note as f32, params);
        self.begin_note(ctx, params);
    }

    /// Re-triggers the same allocation identity without stealing the slot.
    pub fn retrigger(&mut self, ctx: &NoteContext, params: &FractureParams) {
        self.note_on(ctx, params);
    }

    /// Retunes an active voice for mono/legato without retriggering envelopes.
    pub fn retune(&mut self, ctx: &NoteContext, params: &FractureParams) {
        if self.state == VoiceState::Free {
            self.note_on(ctx, params);
            return;
        }
        self.note = ctx.note;
        self.channel = ctx.channel;
        self.note_id = ctx.note_id;
        self.velocity = sanitize_unit(ctx.velocity);
        self.aftertouch = sanitize_unit(ctx.pressure);
        self.tuning = sanitize_tuning(ctx.tuning_semitones);
        self.timbre = sanitize_unit(ctx.timbre);
        self.gain_scale = self.compute_gain_scale(params);
        self.engine_mask = engine_mask(params);
        if params.main.glide_ms > 0.0 && self.glide_current > 0.0 {
            self.glide_source = self.glide_current;
        }
        self.begin_glide(ctx.note as f32, params);
        // The source engines keep their phase; the pitch hook below applies the
        // glide/bend offset on the next render chunk. The envelope is
        // deliberately not retriggered.
        self.apply_engine_hooks(params);
        self.df.note_on(ctx, &params.df);
        self.cr.note_on(ctx, &params.cr);
        self.ca.note_on(ctx, &params.ca);
    }

    /// Starts the 2 ms fade before the slot is reused.
    pub fn start_steal(&mut self, ctx: &NoteContext, params: &FractureParams) {
        if self.state == VoiceState::Free {
            self.note_on(ctx, params);
            return;
        }
        self.state = VoiceState::Stealing;
        self.pending = Some(*ctx);
        self.sustain_held = false;
        self.note = ctx.note;
        self.channel = ctx.channel;
        self.note_id = ctx.note_id;
        self.velocity = sanitize_unit(ctx.velocity);
        self.aftertouch = sanitize_unit(ctx.pressure);
        self.tuning = sanitize_tuning(ctx.tuning_semitones);
        self.timbre = sanitize_unit(ctx.timbre);
        self.engine_mask = engine_mask(params);
        self.steal_fade.start(self.render_rate, STEAL_FADE_MS);
    }

    /// Releases the note. Sustain keeps the voice held until the pedal is up.
    pub fn note_off(&mut self) {
        if matches!(self.state, VoiceState::Active | VoiceState::Stealing) {
            // A note-off for the pending note during a steal cancels the
            // pending retrigger but still lets the old note fade out.
            self.pending = None;
            self.state = VoiceState::Released;
            self.amp_env.note_off();
            self.aux_env.note_off();
            self.df.note_off();
            self.cr.note_off();
            self.ca.note_off();
        }
    }

    /// Releases the note immediately, ignoring sustain.
    pub fn force_release(&mut self) {
        self.sustain_held = false;
        if matches!(self.state, VoiceState::Active | VoiceState::Stealing) {
            self.pending = None;
            self.state = VoiceState::Released;
            self.amp_env.note_off();
            self.aux_env.note_off();
            self.df.note_off();
            self.cr.note_off();
            self.ca.note_off();
        }
    }

    /// Sets per-note pressure.
    pub fn set_aftertouch(&mut self, value: f32) {
        self.aftertouch = sanitize_unit(value);
    }

    /// Sets the MPE tuning offset in semitones.
    pub fn set_tuning(&mut self, semitones: f32) {
        self.tuning = sanitize_tuning(semitones);
    }

    /// Sets the MPE timbre.
    pub fn set_timbre(&mut self, value: f32) {
        self.timbre = sanitize_unit(value);
    }

    /// Sets the normalized bipolar pitch bend for this voice.
    pub fn set_bend(&mut self, value: f32) {
        self.bend = if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            0.0
        };
    }

    /// Sets the MIDI note the next note-on should glide from.
    pub fn set_glide_source(&mut self, note: f32) {
        self.glide_source = if note.is_finite() && note > 0.0 {
            note
        } else {
            0.0
        };
    }

    /// Marks the voice as held by the sustain pedal.
    pub fn hold_for_sustain(&mut self, held: bool) {
        self.sustain_held = held;
    }

    /// True while the sustain pedal is holding this voice.
    #[must_use]
    pub const fn is_sustain_held(&self) -> bool {
        self.sustain_held
    }

    /// True while the voice owns a held or releasing note.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !matches!(self.state, VoiceState::Free)
    }

    /// True after note-off but before the tail has ended.
    #[must_use]
    pub fn is_released(&self) -> bool {
        self.state == VoiceState::Released
    }

    /// True while the voice is fading out before reuse.
    #[must_use]
    pub fn is_stealing(&self) -> bool {
        self.state == VoiceState::Stealing
    }

    /// True while a note, envelope or engine tail is still audible.
    #[must_use]
    pub fn tail_active(&self) -> bool {
        if self.state == VoiceState::Free {
            return false;
        }
        self.steal_fade.is_active()
            || self.amp_env.is_active()
            || self.cr.tail_active()
            || self.ca.tail_active()
            || self.pt.is_active()
    }

    /// Returns and clears the NaN/Inf recovery flag for this voice.
    pub fn take_nan_event(&mut self) -> bool {
        core::mem::take(&mut self.nan_event)
    }

    /// Current amplitude weighted by velocity and layer gain. Used by the
    /// quietest stealing policy.
    #[must_use]
    pub fn current_gain(&self) -> f32 {
        (self.amp_env.value() * self.gain_scale).max(0.0)
    }

    /// Engine bit mask (`bit 0` DF, `1` CR, `2` CA, `3` PT).
    #[must_use]
    pub const fn engine_mask(&self) -> u32 {
        self.engine_mask
    }

    /// Deterministic seed for this voice.
    #[must_use]
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Normalized bipolar pitch bend.
    #[must_use]
    pub const fn bend(&self) -> f32 {
        self.bend
    }

    /// Target sounding note (the old note during a steal).
    #[must_use]
    pub const fn sounding_note(&self) -> f32 {
        self.sounding_note
    }

    /// Enables the deterministic WP2 test oscillator. WP3 removes this hook.
    pub fn set_test_tone(&mut self, enabled: bool) {
        self.test_tone = enabled;
        if !enabled {
            self.test_phase = 0.0;
        }
    }

    /// Enables or disables the per-voice Saw Tear for the next note.
    ///
    /// The manager sets this at note-on only; changing it while a note sounds
    /// would click, so callers must not toggle it mid-note.
    pub fn set_tear_enabled(&mut self, enabled: bool) {
        self.tear_enabled = enabled;
    }

    /// True when this voice is allowed to run the Saw Tear.
    #[must_use]
    pub const fn tear_enabled(&self) -> bool {
        self.tear_enabled
    }

    /// Tear parameterisation applied at the last note-on.
    #[must_use]
    pub const fn tear_settings(&self) -> TearSettings {
        self.last_tear
    }

    /// True while this voice is sounding and its tear clock has not reached
    /// the end of the deceleration.
    #[must_use]
    pub fn tear_active(&self) -> bool {
        self.is_active() && self.tear_enabled && self.tear_elapsed_s < self.last_tear.duration_s
    }

    /// Saw Tear start rate for the active note.
    #[must_use]
    pub fn tear_start_hz(&self) -> f32 {
        self.last_tear.start_hz
    }

    /// Saw Tear end rate for the active note.
    #[must_use]
    pub fn tear_end_hz(&self) -> f32 {
        self.last_tear.end_hz
    }

    /// Saw Tear deceleration duration for the active note.
    #[must_use]
    pub fn tear_duration_s(&self) -> f32 {
        self.last_tear.duration_s
    }

    /// Saw Tear cut depth for the active note.
    #[must_use]
    pub fn tear_depth(&self) -> f32 {
        self.last_tear.depth
    }

    /// Instantaneous tear rate at the mirrored clock position.
    #[must_use]
    pub fn tear_rate_hz(&self) -> f32 {
        let settings = self.last_tear;
        let duration = settings.duration_s;
        let u = if duration > 0.0 {
            (self.tear_elapsed_s / duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        settings.end_hz + (settings.start_hz - settings.end_hz) * (1.0 - u).powf(settings.curve)
    }

    /// Cut phase at the mirrored clock position, in `0..1`.
    ///
    /// The bounded phase jitter lives inside `SawTear`; this read-only mirror
    /// reports the smooth analytic phase for the editor.
    #[must_use]
    pub fn tear_phase(&self) -> f32 {
        let settings = self.last_tear;
        let time = self.tear_elapsed_s.max(0.0);
        let duration = settings.duration_s;
        let cycles = if duration <= 0.0 {
            settings.end_hz * time
        } else if time < duration {
            let u = (time / duration).clamp(0.0, 1.0);
            let exponent = settings.curve + 1.0;
            settings.end_hz * time
                + (settings.start_hz - settings.end_hz)
                    * duration
                    * (1.0 - (1.0 - u).powf(exponent))
                    / exponent
        } else {
            settings.end_hz * time
                + (settings.start_hz - settings.end_hz) * duration / (settings.curve + 1.0)
        };
        cycles.rem_euclid(1.0)
    }

    /// Adds this voice to the stereo bus. Sums, never replaces.
    pub fn render_add(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &FractureParams,
        mods: &ModFrame,
    ) {
        if !self.is_active() {
            return;
        }
        let frames = frames.min(left.len()).min(right.len());
        let mut offset = 0;
        while offset < frames {
            let chunk = (frames - offset).min(CONTROL_BLOCK);
            self.render_chunk(
                &mut left[offset..offset + chunk],
                &mut right[offset..offset + chunk],
                chunk,
                params,
                mods,
            );
            offset += chunk;
            if !self.is_active() {
                break;
            }
        }
        if self.state == VoiceState::Released && !self.tail_active() {
            self.reset();
        }
    }

    fn begin_note(&mut self, ctx: &NoteContext, params: &FractureParams) {
        self.amp_env.reset();
        self.aux_env.reset();
        self.amp_env.note_on();
        self.aux_env.note_on();
        self.df.note_on(ctx, &params.df);
        self.cr.note_on(ctx, &params.cr);
        self.ca.note_on(ctx, &params.ca);
        self.pt.trigger(ctx, &params.pt);
        // The only place the tear settings are applied: `set_settings` clears
        // the resonator tail, so this must not run per block. Identity values
        // are mapped once per note; `id_tearing` remains the additive send gain.
        let settings = TearSettings::from_identity(&params.identity);
        self.last_tear = settings;
        self.tear.set_settings(settings);
        let tear_seed = self.seed
            ^ u32::from(ctx.note) << 8
            ^ u32::from(ctx.channel) << 16
            ^ self.velocity.to_bits();
        self.tear.note_on(tear_seed);
        self.tear_elapsed_s = 0.0;
        self.test_phase = 0.0;
        self.steal_fade.reset();
        self.pending = None;
    }

    fn begin_glide(&mut self, target_note: f32, params: &FractureParams) {
        self.glide_target = target_note;
        self.sounding_note = target_note;
        let glide_ms = params.main.glide_ms.max(0.0);
        let from = self.glide_source;
        if glide_ms > 0.0 && from > 0.0 {
            self.glide_current = from;
            self.glide_remaining = (self.render_rate * glide_ms * 0.001).round().max(1.0) as u32;
            self.glide_step =
                (self.glide_target - self.glide_current) / self.glide_remaining as f32;
        } else {
            self.glide_current = target_note;
            self.glide_remaining = 0;
            self.glide_step = 0.0;
        }
        self.glide_source = 0.0;
    }

    fn finish_pending(&mut self, params: &FractureParams) {
        let Some(ctx) = self.pending.take() else {
            self.reset();
            return;
        };
        let seq = self.seq;
        let tear_enabled = self.tear_enabled;
        let glide_source = if params.main.glide_ms > 0.0 && self.glide_current > 0.0 {
            self.glide_current
        } else {
            0.0
        };
        self.reset();
        self.seq = seq;
        // `reset` restores the free-voice default; keep the budget decision the
        // manager made when this steal started so the pending note respects it.
        self.tear_enabled = tear_enabled;
        self.glide_source = glide_source;
        self.state = VoiceState::Active;
        self.note_on(&ctx, params);
    }

    fn compute_gain_scale(&self, params: &FractureParams) -> f32 {
        let sens = params.main.velocity_sens.clamp(0.0, 1.0);
        let velocity = (1.0 - sens) + sens * self.velocity;
        (velocity * self.layer_gain).clamp(0.0, 4.0)
    }

    /// Pushes the Advanced and Main values the source engines expose through
    /// additive hooks (they are not part of the frozen per-engine params).
    fn apply_engine_hooks(&mut self, params: &FractureParams) {
        self.df.set_phase_random(params.adv.phase_random);
        self.df.set_osc_drift(params.adv.osc_drift);
        self.df.set_tuning_reference(params.main.tuning_ref_hz);
        self.cr
            .set_mode_limit(params.adv.resonator_modes, params.adv.quality);
        self.cr.set_tuning_reference(params.main.tuning_ref_hz);
    }

    /// Applies the per-chunk glide and pitch-bend offset to both pitched
    /// engines. `DF`/`CR` own the note they were tuned to, so the offset is
    /// relative to that note rather than to the allocation identity.
    fn apply_pitch_hooks(&mut self, params: &FractureParams) {
        let bend = self.bend * params.main.pitch_bend_range;
        let df_offset = self.glide_current - self.df.note() as f32 + bend;
        let cr_offset = self.glide_current - self.cr.note() as f32 + bend;
        self.df.set_pitch_offset(df_offset);
        self.cr.set_pitch_offset(cr_offset);
    }

    fn render_chunk(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &FractureParams,
        mods: &ModFrame,
    ) {
        let n = frames.min(CONTROL_BLOCK);
        self.scratch_df[..n].fill(0.0);
        self.scratch_cr_l[..n].fill(0.0);
        self.scratch_cr_r[..n].fill(0.0);
        self.scratch_ca_l[..n].fill(0.0);
        self.scratch_ca_r[..n].fill(0.0);
        self.scratch_pt_l[..n].fill(0.0);
        self.scratch_pt_r[..n].fill(0.0);

        self.apply_engine_hooks(params);
        self.apply_pitch_hooks(params);
        self.df.set_params(&params.df);
        self.cr.set_params(&params.cr);
        self.ca.set_params(&params.ca);
        self.pt.set_params(&params.pt);

        self.df
            .render_add(&mut self.scratch_df[..n], n, mods, &params.df);

        // Saw Tear: the exported gate ducks the whole voice, matching the
        // auditions where the decelerating tremolo shapes the full mix. The
        // dry DF copy still feeds CR unchanged, and the gated wet layer is
        // added on top. With `id_tearing == 0` this branch is skipped (exact
        // bypass).
        let tear_active = self.tear_enabled && params.identity.tearing > 0.0;
        if tear_active {
            self.tear.process_with_gate(
                &self.scratch_df[..n],
                &mut self.scratch_tear[..n],
                &mut self.scratch_tear_gate[..n],
            );
            self.tear_elapsed_s += n as f32 / self.render_rate;
        }

        let mut pt_active = self.pt.is_active();
        for i in 0..n {
            let aux = self.aux_env.process();
            // `cr_excitation` is applied once here; `excite` receives unity
            // send gain so the source is not squared.
            let excitation = self.scratch_df[i] * params.cr.excitation * aux;
            self.cr.excite(excitation, 1.0);
            if pt_active {
                let transient = self.pt.render(1, &params.pt);
                self.scratch_pt_l[i] = transient.direct_l;
                self.scratch_pt_r[i] = transient.direct_r;
                pt_active = transient.active;
                if transient.resonator_send != 0.0 {
                    self.cr
                        .excite(transient.resonator_send * params.pt.resonator_send, 1.0);
                }
            }
        }

        self.cr.render_add_stereo(
            &mut self.scratch_cr_l[..n],
            &mut self.scratch_cr_r[..n],
            n,
            mods,
            &params.cr,
        );
        self.ca.render_add_stereo(
            &mut self.scratch_ca_l[..n],
            &mut self.scratch_ca_r[..n],
            n,
            mods,
            &params.ca,
        );

        let fade_gain = if self.state == VoiceState::Stealing {
            self.steal_fade.gain()
        } else {
            1.0
        };
        let aftertouch_gain = 1.0 + params.main.aftertouch_vca * self.aftertouch.clamp(0.0, 1.0);
        let pan = (mods.pan).clamp(-1.0, 1.0);
        let theta = (pan + 1.0) * 0.25 * PI;
        let pan_l = theta.cos() * std::f32::consts::SQRT_2;
        let pan_r = theta.sin() * std::f32::consts::SQRT_2;
        self.pan_l = pan_l;
        self.pan_r = pan_r;

        let mut invalid = false;
        for i in 0..n {
            let env = self.amp_env.process();
            if self.state != VoiceState::Stealing {
                self.advance_glide();
            }
            let tone = if self.test_tone {
                // Only the deterministic test oscillator needs a per-sample
                // pitch; the real engines resolve pitch from their own hooks.
                let frequency = self.frequency(params, mods);
                self.test_phase = (self.test_phase + frequency / self.render_rate).rem_euclid(1.0);
                (self.test_phase * TAU).sin() * TEST_TONE_LEVEL
            } else {
                0.0
            };
            let amp = self.gain_scale * env * fade_gain * aftertouch_gain;
            let dry = (self.scratch_df[i] * params.df.level + tone) * amp;
            let body_l = self.scratch_cr_l[i] * params.cr.level * amp;
            let body_r = self.scratch_cr_r[i] * params.cr.level * amp;
            let air_l = self.scratch_ca_l[i] * params.ca.level * amp;
            let air_r = self.scratch_ca_r[i] * params.ca.level * amp;
            let attack_l = self.scratch_pt_l[i] * params.pt.level * amp;
            let attack_r = self.scratch_pt_r[i] * params.pt.level * amp;
            let ambient_l = dry + attack_l + body_l + air_l;
            let ambient_r = dry + attack_r + body_r + air_r;
            let (out_l, out_r) = if tear_active {
                // `g` is 1 open and `1 - depth` in the hole. Squaring it
                // deepens the floor without breaking the smooth edges, so the
                // whole body (not only the wet layer) closes like the auditions.
                let gated = self.scratch_tear_gate[i];
                let shaped = gated * gated;
                let duck = 1.0 - params.identity.tearing * (1.0 - shaped);
                let tear = self.scratch_tear[i] * params.identity.tearing * TEAR_SEND_TRIM * amp;
                (
                    flush_denormal((ambient_l * duck + tear) * pan_l),
                    flush_denormal((ambient_r * duck + tear) * pan_r),
                )
            } else {
                (
                    flush_denormal(ambient_l * pan_l),
                    flush_denormal(ambient_r * pan_r),
                )
            };
            if out_l.is_finite() {
                left[i] += out_l;
            } else {
                invalid = true;
            }
            if out_r.is_finite() {
                right[i] += out_r;
            } else {
                invalid = true;
            }
        }

        if invalid {
            self.reset();
            self.nan_event = true;
            return;
        }

        if self.steal_fade.is_active() {
            self.steal_fade.advance(n);
            if !self.steal_fade.is_active() && self.state == VoiceState::Stealing {
                self.finish_pending(params);
            }
        }
    }

    fn advance_glide(&mut self) {
        if self.glide_remaining > 0 {
            self.glide_current += self.glide_step;
            self.glide_remaining -= 1;
            if self.glide_remaining == 0 {
                self.glide_current = self.glide_target;
            }
        } else {
            self.glide_current = self.glide_target;
        }
        if !self.glide_current.is_finite() {
            self.glide_current = self.glide_target;
        }
    }

    fn frequency(&self, params: &FractureParams, mods: &ModFrame) -> f32 {
        let bend = self.bend * params.main.pitch_bend_range;
        let note = self.glide_current + self.tuning + bend + mods.pitch_semitones;
        let hz = midi_note_to_hz(note, params.main.tuning_ref_hz);
        if hz.is_finite() {
            hz.clamp(0.0, self.render_rate * 0.45)
        } else {
            0.0
        }
    }
}

impl Default for Voice {
    fn default() -> Self {
        Self::new(0)
    }
}

impl core::fmt::Debug for Voice {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Voice")
            .field("state", &self.state)
            .field("note", &self.note)
            .field("channel", &self.channel)
            .field("note_id", &self.note_id)
            .field("seq", &self.seq)
            .field("velocity", &self.velocity)
            .finish_non_exhaustive()
    }
}

fn engine_mask(params: &FractureParams) -> u32 {
    let mut mask = 0;
    if params.df.on {
        mask |= 1 << 0;
    }
    if params.cr.on {
        mask |= 1 << 1;
    }
    if params.ca.on {
        mask |= 1 << 2;
    }
    if params.pt.on {
        mask |= 1 << 3;
    }
    mask
}

fn sanitize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_tuning(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-128.0, 128.0)
    } else {
        0.0
    }
}
