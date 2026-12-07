//! Deterministic 16-voice allocation, MPE expression, sustain and mono/legato.
//!
//! Allocation order is fixed by §6.1: free slot → oldest released slot → steal
//! according to `voice_steal_mode` (oldest, quietest, lowest note). A note with
//! the same `(channel, note_id)` is a retrigger, never a steal. Steals fade the
//! old note for 2 ms before the slot is reinitialised.

use crate::dsp::shared::SharedState;
use crate::dsp::temporal::modulation::TemporalModulation;
use crate::dsp::voice::{Voice, VoiceState};
use crate::dsp::{CONTROL_BLOCK, MAX_VOICES, ModFrame, NoteContext};
use crate::params::FractureParams;

const NOTE_EXPRESSION_SLOTS: usize = 64;
const MPE_MASTER_LOW: u8 = 0;
const MPE_MASTER_HIGH: u8 = 15;
/// Maximum simultaneous Saw Tears (plan §6). A CPU budget, not a parameter:
/// voices above it keep their normal path and simply skip the additive tear.
const TEAR_VOICE_LIMIT: usize = 8;

#[derive(Clone, Copy)]
struct NoteExpression {
    valid: bool,
    channel: u8,
    note_id: i32,
    pressure: f32,
    tuning: f32,
    timbre: f32,
}

const EMPTY_EXPRESSION: NoteExpression = NoteExpression {
    valid: false,
    channel: 0,
    note_id: 0,
    pressure: f32::NAN,
    tuning: f32::NAN,
    timbre: f32::NAN,
};

#[inline]
fn is_master_channel(channel: u8) -> bool {
    channel == MPE_MASTER_LOW || channel == MPE_MASTER_HIGH
}

/// Owns the fixed pool of polyphonic voices.
pub struct VoiceManager {
    voices: [Voice; MAX_VOICES],
    next_seq: u64,
    expression: [NoteExpression; NOTE_EXPRESSION_SLOTS],
    expression_cursor: usize,
    sustain: bool,
    channel_bend: [f32; 16],
    channel_pressure: [f32; 16],
    channel_timbre: [f32; 16],
    channel_pressure_set: [bool; 16],
    channel_timbre_set: [bool; 16],
    master_bend: f32,
    master_pressure: f32,
    master_timbre: f32,
    nan_events: u32,
    mono_order: [u8; 128],
    mono_len: usize,
    sample_rate: f32,
    oversample: usize,
    params: FractureParams,
    last_note: f32,
    test_tone: bool,
}

impl VoiceManager {
    /// Creates an empty manager with deterministic per-slot seeds.
    pub fn new() -> Self {
        Self {
            voices: std::array::from_fn(|index| Voice::new(index as u32 + 1)),
            next_seq: 1,
            expression: [EMPTY_EXPRESSION; NOTE_EXPRESSION_SLOTS],
            expression_cursor: 0,
            sustain: false,
            channel_bend: [0.0; 16],
            channel_pressure: [0.0; 16],
            channel_timbre: [0.5; 16],
            channel_pressure_set: [false; 16],
            channel_timbre_set: [false; 16],
            master_bend: 0.0,
            master_pressure: 0.0,
            master_timbre: 0.5,
            nan_events: 0,
            mono_order: [0; 128],
            mono_len: 0,
            sample_rate: 48_000.0,
            oversample: 1,
            params: FractureParams::default(),
            last_note: 0.0,
            test_tone: false,
        }
    }

    /// Prepares every voice. All buffers are reserved here, never in render.
    pub fn prepare(&mut self, sample_rate: f32, oversample: usize) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate;
        }
        self.oversample = oversample.max(1);
        for voice in &mut self.voices {
            voice.prepare(self.sample_rate, self.oversample);
        }
        self.reset();
    }

    /// Clears all voices and expression state.
    pub fn reset(&mut self) {
        for voice in &mut self.voices {
            voice.reset();
            voice.set_test_tone(self.test_tone);
        }
        self.next_seq = 1;
        self.expression = [EMPTY_EXPRESSION; NOTE_EXPRESSION_SLOTS];
        self.expression_cursor = 0;
        self.sustain = false;
        self.channel_bend = [0.0; 16];
        self.channel_pressure = [0.0; 16];
        self.channel_timbre = [0.5; 16];
        self.channel_pressure_set = [false; 16];
        self.channel_timbre_set = [false; 16];
        self.master_bend = 0.0;
        self.master_pressure = 0.0;
        self.master_timbre = 0.5;
        self.nan_events = 0;
        self.mono_order = [0; 128];
        self.mono_len = 0;
        self.last_note = 0.0;
    }

    /// Copies the effective parameters used by note-off and mono retuning.
    pub fn set_params(&mut self, params: &FractureParams) {
        self.params = *params;
    }

    /// Enables the deterministic WP2 test oscillator on every voice.
    pub fn set_test_tone(&mut self, enabled: bool) {
        self.test_tone = enabled;
        for voice in &mut self.voices {
            voice.set_test_tone(enabled);
        }
    }

    /// Updates the render rate without reallocating engines.
    pub fn set_oversample(&mut self, oversample: usize) {
        self.oversample = oversample.max(1);
        for voice in &mut self.voices {
            voice.set_oversample(self.oversample);
        }
    }

    /// Starts a note. Returns the slot used.
    pub fn note_on(&mut self, ctx: NoteContext, params: &FractureParams) -> usize {
        let ctx = sanitize_context(ctx);
        if let Some(index) = self.find_by_identity(&ctx) {
            self.next_seq = self.next_seq.wrapping_add(1);
            self.voices[index].seq = self.next_seq;
            self.voices[index].retrigger(&ctx, params);
            self.apply_expression(index, ctx.channel, ctx.note_id);
            self.last_note = ctx.note as f32;
            return index;
        }

        if params.main.voice_mode != 0 {
            return self.mono_note_on(ctx, params);
        }

        let index = self.allocate(params);
        self.trigger(index, &ctx, params);
        index
    }

    /// Releases a note. Sustain defers the release until the pedal is up.
    pub fn note_off(&mut self, note: u8, channel: u8, note_id: i32) {
        if self.params.main.voice_mode != 0 {
            self.mono_note_off(note);
            return;
        }
        let channel = channel.min(15);
        for voice in &mut self.voices {
            if !matches!(voice.state, VoiceState::Active | VoiceState::Stealing) {
                continue;
            }
            if !voice_matches(voice, note, channel, note_id) {
                continue;
            }
            if self.sustain {
                voice.hold_for_sustain(true);
            } else {
                voice.note_off();
            }
        }
    }

    /// Releases every held note but lets envelopes and tails finish.
    pub fn all_notes_off(&mut self) {
        for voice in &mut self.voices {
            voice.force_release();
        }
        self.mono_len = 0;
        self.sustain = false;
    }

    /// Immediate silence (CC120/123 and `Plugin::reset`).
    pub fn all_sound_off(&mut self) {
        for voice in &mut self.voices {
            voice.reset();
        }
        self.expression = [EMPTY_EXPRESSION; NOTE_EXPRESSION_SLOTS];
        self.expression_cursor = 0;
        self.mono_len = 0;
        self.sustain = false;
        self.last_note = 0.0;
    }

    /// Per-note pressure (MPE member channel).
    pub fn poly_pressure(&mut self, note: u8, channel: u8, note_id: i32, value: f32) {
        let value = clamp_unit(value);
        let channel = channel.min(15);
        if let Some(slot) = self.expression_slot(channel, note_id) {
            self.expression[slot].pressure = value;
        }
        for voice in &mut self.voices {
            if voice.is_active() && voice_matches(voice, note, channel, note_id) {
                voice.set_aftertouch(value);
            }
        }
    }

    /// Channel pressure. Master channels apply globally (§6.1 MPE).
    pub fn channel_pressure(&mut self, channel: u8, value: f32) {
        let value = clamp_unit(value);
        let channel = channel.min(15);
        let master = is_master_channel(channel);
        if master {
            self.master_pressure = value;
        } else {
            self.channel_pressure[channel as usize] = value;
            self.channel_pressure_set[channel as usize] = true;
        }
        for voice in &mut self.voices {
            if voice.is_active() && (master || voice.channel == channel) {
                voice.set_aftertouch(value);
            }
        }
    }

    /// Pitch bend normalized to `0..1` with `0.5` as center.
    pub fn pitch_bend(&mut self, channel: u8, value: f32) {
        let channel = channel.min(15);
        let bend = (clamp_unit(value) - 0.5) * 2.0;
        if is_master_channel(channel) {
            self.master_bend = bend;
            for voice in &mut self.voices {
                if voice.is_active() {
                    let voice_channel = voice.channel;
                    let combined = if is_master_channel(voice_channel) {
                        bend
                    } else {
                        (self.channel_bend[voice_channel as usize] + bend).clamp(-1.0, 1.0)
                    };
                    voice.set_bend(combined);
                }
            }
            return;
        }
        self.channel_bend[channel as usize] = bend;
        let combined = self.bend_for_channel(channel);
        for voice in &mut self.voices {
            if voice.is_active() && voice.channel == channel {
                voice.set_bend(combined);
            }
        }
    }

    /// Per-note tuning in semitones (MPE).
    pub fn tuning(&mut self, note: u8, channel: u8, note_id: i32, semitones: f32) {
        let semitones = if semitones.is_finite() {
            semitones.clamp(-128.0, 128.0)
        } else {
            0.0
        };
        let channel = channel.min(15);
        if let Some(slot) = self.expression_slot(channel, note_id) {
            self.expression[slot].tuning = semitones;
        }
        for voice in &mut self.voices {
            if voice.is_active() && voice_matches(voice, note, channel, note_id) {
                voice.set_tuning(semitones);
            }
        }
    }

    /// MPE timbre / CC74. Master channels apply globally.
    pub fn timbre(&mut self, channel: u8, value: f32) {
        let value = clamp_unit(value);
        let channel = channel.min(15);
        let master = is_master_channel(channel);
        if master {
            self.master_timbre = value;
        } else {
            self.channel_timbre[channel as usize] = value;
            self.channel_timbre_set[channel as usize] = true;
        }
        for voice in &mut self.voices {
            if voice.is_active() && (master || voice.channel == channel) {
                voice.set_timbre(value);
            }
        }
    }

    /// Sustain pedal (CC64).
    pub fn sustain(&mut self, down: bool) {
        if self.sustain && !down {
            for voice in &mut self.voices {
                if voice.is_sustain_held() {
                    voice.hold_for_sustain(false);
                    voice.note_off();
                }
            }
        }
        self.sustain = down;
    }

    /// True while the pedal is down.
    #[must_use]
    pub const fn sustain_active(&self) -> bool {
        self.sustain
    }

    /// Adds all active voices to the stereo bus.
    ///
    /// The render is split into `CONTROL_BLOCK` chunks and the per-voice
    /// `ModFrame` is evaluated once per chunk (§6.6).
    pub fn render_add(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        params: &FractureParams,
        modulation: &TemporalModulation,
    ) {
        let frames = frames.min(left.len()).min(right.len());
        let mut offset = 0;
        while offset < frames {
            let chunk = (frames - offset).min(CONTROL_BLOCK);
            for voice in &mut self.voices {
                if !voice.is_active() {
                    continue;
                }
                let frame: ModFrame = modulation.frame_for_voice(voice.seed(), &params.tm);
                voice.render_add(
                    &mut left[offset..offset + chunk],
                    &mut right[offset..offset + chunk],
                    chunk,
                    params,
                    &frame,
                );
            }
            offset += chunk;
        }
        let mut nan = 0u32;
        for voice in &mut self.voices {
            if voice.take_nan_event() {
                nan = nan.saturating_add(1);
            }
        }
        self.nan_events = self.nan_events.saturating_add(nan);
    }

    /// Returns and clears the accumulated NaN/Inf recovery count.
    pub fn take_nan_events(&mut self) -> u32 {
        core::mem::take(&mut self.nan_events)
    }

    /// Number of voices currently holding, releasing or fading.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.voices.iter().filter(|voice| voice.is_active()).count()
    }

    /// Number of sounding voices allowed to run the Saw Tear.
    ///
    /// The manager caps this at eight; exposed for the T4 integration tests.
    #[must_use]
    pub fn tear_enabled_count(&self) -> usize {
        self.voices
            .iter()
            .filter(|voice| voice.is_active() && voice.tear_enabled())
            .count()
    }

    /// Fixed voice slot.
    #[must_use]
    pub fn voice(&self, index: usize) -> Option<&Voice> {
        self.voices.get(index)
    }

    /// MIDI note for an active slot.
    #[must_use]
    pub fn voice_note(&self, index: usize) -> Option<u8> {
        self.voices
            .get(index)
            .filter(|voice| voice.is_active())
            .map(|voice| voice.note)
    }

    /// Note ID for an active slot.
    #[must_use]
    pub fn voice_note_id(&self, index: usize) -> Option<i32> {
        self.voices
            .get(index)
            .filter(|voice| voice.is_active())
            .map(|voice| voice.note_id)
    }

    /// Channel for an active slot.
    #[must_use]
    pub fn voice_channel(&self, index: usize) -> Option<u8> {
        self.voices
            .get(index)
            .filter(|voice| voice.is_active())
            .map(|voice| voice.channel)
    }

    /// Pressure for a slot.
    #[must_use]
    pub fn voice_pressure(&self, index: usize) -> f32 {
        self.voices.get(index).map_or(0.0, |voice| voice.aftertouch)
    }

    /// Tuning for a slot.
    #[must_use]
    pub fn voice_tuning(&self, index: usize) -> f32 {
        self.voices.get(index).map_or(0.0, |voice| voice.tuning)
    }

    /// Timbre for a slot.
    #[must_use]
    pub fn voice_timbre(&self, index: usize) -> f32 {
        self.voices.get(index).map_or(0.0, |voice| voice.timbre)
    }

    /// Normalized pitch bend for a slot.
    #[must_use]
    pub fn voice_bend(&self, index: usize) -> f32 {
        self.voices.get(index).map_or(0.0, |voice| voice.bend())
    }

    /// State for a slot.
    #[must_use]
    pub fn voice_state(&self, index: usize) -> VoiceState {
        self.voices
            .get(index)
            .map_or(VoiceState::Free, |voice| voice.state)
    }

    /// Publishes the voice telemetry to the editor without locks.
    pub fn publish_to(&self, shared: &SharedState) {
        let mut active = 0;
        let tearing_on = self.params.identity.tearing > 0.0;
        let mut tear_count = 0usize;
        let mut tear_voice: Option<&Voice> = None;
        for (index, voice) in self.voices.iter().enumerate() {
            if voice.is_active() {
                active += 1;
                shared.publish_voice(index, voice.note, voice.aftertouch, voice.engine_mask());
                if tearing_on && voice.tear_active() {
                    tear_count += 1;
                    if tear_voice.is_none() {
                        tear_voice = Some(voice);
                    }
                }
            } else {
                shared.clear_voice(index);
            }
        }
        shared.set_active_voices(active);
        shared.set_tear_voice_count(tear_count);
        if let Some(voice) = tear_voice {
            shared.set_tear_start_hz(voice.tear_start_hz());
            shared.set_tear_end_hz(voice.tear_end_hz());
            shared.set_tear_duration_s(voice.tear_duration_s());
            shared.set_tear_rate_hz(voice.tear_rate_hz());
            shared.set_tear_phase(voice.tear_phase());
            shared.set_tear_depth(voice.tear_depth());
        } else {
            shared.set_tear_start_hz(0.0);
            shared.set_tear_end_hz(0.0);
            shared.set_tear_duration_s(0.0);
            shared.set_tear_rate_hz(0.0);
            shared.set_tear_phase(0.0);
            shared.set_tear_depth(0.0);
        }
    }

    fn trigger(&mut self, index: usize, ctx: &NoteContext, params: &FractureParams) {
        self.next_seq = self.next_seq.wrapping_add(1);
        let seq = self.next_seq;
        let glide_source = if params.main.glide_ms > 0.0 {
            self.last_note
        } else {
            0.0
        };
        // Decide the tear budget at note-on, never mid-note. Mono/legato voice 0
        // keeps whatever flag it already has; the other voices may enable the
        // tear only while fewer than `TEAR_VOICE_LIMIT` sounding voices use it.
        // Free voices are excluded, so released/stolen slots free the budget as
        // soon as they are reinitialised.
        let tear_enabled = if params.main.voice_mode != 0 && index == 0 {
            self.voices[index].tear_enabled()
        } else {
            let other_tears = self
                .voices
                .iter()
                .enumerate()
                .filter(|&(other, voice)| {
                    other != index && voice.is_active() && voice.tear_enabled()
                })
                .count();
            other_tears < TEAR_VOICE_LIMIT
        };
        let voice = &mut self.voices[index];
        voice.set_tear_enabled(tear_enabled);
        voice.seq = seq;
        voice.set_glide_source(glide_source);
        if voice.is_active() {
            voice.start_steal(ctx, params);
        } else {
            voice.note_on(ctx, params);
        }
        self.apply_expression(index, ctx.channel, ctx.note_id);
        self.last_note = ctx.note as f32;
    }

    fn mono_note_on(&mut self, ctx: NoteContext, params: &FractureParams) -> usize {
        self.push_mono_note(ctx.note);
        for voice in self.voices.iter_mut().skip(1) {
            voice.force_release();
        }
        let legato = params.main.voice_mode == 2 || !params.adv.mono_retrigger;
        let voice = &mut self.voices[0];
        if voice.is_active() && legato {
            voice.retune(&ctx, params);
            self.apply_expression(0, ctx.channel, ctx.note_id);
        } else {
            self.trigger(0, &ctx, params);
        }
        self.last_note = ctx.note as f32;
        0
    }

    fn mono_note_off(&mut self, note: u8) {
        self.remove_mono_note(note);
        if self.mono_len == 0 {
            if self.sustain {
                self.voices[0].hold_for_sustain(true);
            } else {
                self.voices[0].note_off();
            }
            return;
        }
        let top = self.mono_order[self.mono_len - 1];
        if self.voices[0].is_active() {
            let ctx = NoteContext {
                note: top,
                velocity: self.voices[0].velocity,
                channel: self.voices[0].channel,
                note_id: self.voices[0].note_id,
                tuning_semitones: self.voices[0].tuning,
                timbre: self.voices[0].timbre,
                pressure: self.voices[0].aftertouch,
                seed: 0,
            };
            self.voices[0].retune(&ctx, &self.params);
            self.last_note = top as f32;
        }
    }

    fn push_mono_note(&mut self, note: u8) {
        self.remove_mono_note(note);
        if self.mono_len < self.mono_order.len() {
            self.mono_order[self.mono_len] = note;
            self.mono_len += 1;
        }
    }

    fn remove_mono_note(&mut self, note: u8) {
        let mut write = 0;
        for read in 0..self.mono_len {
            if self.mono_order[read] != note {
                self.mono_order[write] = self.mono_order[read];
                write += 1;
            }
        }
        self.mono_len = write;
    }

    fn allocate(&mut self, params: &FractureParams) -> usize {
        let limit = (params.main.voice_count.clamp(1, MAX_VOICES as i32)) as usize;
        if let Some(index) = (0..limit).find(|&index| !self.voices[index].is_active()) {
            return index;
        }
        if let Some(index) = (0..limit)
            .filter(|&index| self.voices[index].is_released())
            .min_by_key(|&index| self.voices[index].seq)
        {
            return index;
        }
        let mode = params.adv.voice_steal_mode.clamp(0, 2);
        let index = match mode {
            1 => (0..limit).min_by(|&a, &b| {
                self.voices[a]
                    .current_gain()
                    .total_cmp(&self.voices[b].current_gain())
                    .then_with(|| self.voices[a].seq.cmp(&self.voices[b].seq))
            }),
            2 => (0..limit).min_by(|&a, &b| {
                self.voices[a]
                    .note
                    .cmp(&self.voices[b].note)
                    .then_with(|| self.voices[a].seq.cmp(&self.voices[b].seq))
            }),
            _ => (0..limit).min_by_key(|&index| self.voices[index].seq),
        };
        index.unwrap_or(0)
    }

    fn find_by_identity(&self, ctx: &NoteContext) -> Option<usize> {
        if ctx.note_id >= 0 {
            self.voices.iter().position(|voice| {
                voice.is_active()
                    && !voice.is_released()
                    && voice.channel == ctx.channel
                    && voice.note_id == ctx.note_id
            })
        } else {
            self.voices.iter().position(|voice| {
                voice.is_active()
                    && !voice.is_released()
                    && voice.channel == ctx.channel
                    && voice.note == ctx.note
            })
        }
    }

    fn expression_slot(&mut self, channel: u8, note_id: i32) -> Option<usize> {
        if note_id < 0 {
            return None;
        }
        if let Some(index) = self.expression.iter().position(|expression| {
            expression.valid && expression.channel == channel && expression.note_id == note_id
        }) {
            return Some(index);
        }
        let index = self.expression_cursor;
        self.expression_cursor = (index + 1) % NOTE_EXPRESSION_SLOTS;
        self.expression[index] = NoteExpression {
            valid: true,
            channel,
            note_id,
            ..EMPTY_EXPRESSION
        };
        Some(index)
    }

    fn bend_for_channel(&self, channel: u8) -> f32 {
        if is_master_channel(channel) {
            self.master_bend
        } else {
            (self.master_bend + self.channel_bend[channel as usize]).clamp(-1.0, 1.0)
        }
    }

    fn pressure_for_channel(&self, channel: u8) -> f32 {
        if is_master_channel(channel) {
            self.master_pressure
        } else if self.channel_pressure_set[channel as usize] {
            self.channel_pressure[channel as usize]
        } else {
            self.master_pressure
        }
    }

    fn timbre_for_channel(&self, channel: u8) -> f32 {
        if is_master_channel(channel) {
            self.master_timbre
        } else if self.channel_timbre_set[channel as usize] {
            self.channel_timbre[channel as usize]
        } else {
            self.master_timbre
        }
    }

    fn apply_expression(&mut self, index: usize, channel: u8, note_id: i32) {
        let bend = self.bend_for_channel(channel);
        let pressure = self.pressure_for_channel(channel);
        let timbre = self.timbre_for_channel(channel);
        self.voices[index].set_bend(bend);
        self.voices[index].set_aftertouch(pressure);
        self.voices[index].set_timbre(timbre);

        if note_id < 0 {
            return;
        }
        if let Some(expression) = self.expression.iter().find(|expression| {
            expression.valid && expression.channel == channel && expression.note_id == note_id
        }) {
            if expression.pressure.is_finite() {
                self.voices[index].set_aftertouch(expression.pressure);
            }
            if expression.tuning.is_finite() {
                self.voices[index].set_tuning(expression.tuning);
            }
            if expression.timbre.is_finite() {
                self.voices[index].set_timbre(expression.timbre);
            }
        }
    }
}

impl Default for VoiceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl core::fmt::Debug for VoiceManager {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("VoiceManager")
            .field("active", &self.active_count())
            .field("next_seq", &self.next_seq)
            .field("sustain", &self.sustain)
            .field("mono_len", &self.mono_len)
            .finish_non_exhaustive()
    }
}

fn voice_matches(voice: &Voice, note: u8, channel: u8, note_id: i32) -> bool {
    if note_id >= 0 {
        voice.channel == channel && voice.note_id == note_id
    } else {
        voice.channel == channel && voice.note == note
    }
}

fn clamp_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_context(ctx: NoteContext) -> NoteContext {
    NoteContext {
        velocity: clamp_unit(ctx.velocity),
        channel: ctx.channel.min(15),
        note_id: ctx.note_id,
        tuning_semitones: if ctx.tuning_semitones.is_finite() {
            ctx.tuning_semitones.clamp(-128.0, 128.0)
        } else {
            0.0
        },
        timbre: clamp_unit(ctx.timbre),
        pressure: clamp_unit(ctx.pressure),
        ..ctx
    }
}
