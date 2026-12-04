//! Voice allocation, MPE routing, oversampling, global effects and the
//! lock-free bridge to the editor.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::dsp::arp::{ArpStep, Arpeggiator};
use crate::dsp::chain::StereoChain;
use crate::dsp::modfx::{Brilliance, Chorus, Tremolo};
use crate::dsp::oscillator::midi_to_hz;
use crate::dsp::oversample::Decimator;
use crate::dsp::reverb::{Reverb, ReverbParams};
use crate::dsp::voice::{MAX_VOICES, SynthParams, Voice};

// ---------------------------------------------------------------------------
// UI -> audio command ring (audition keyboard)
// ---------------------------------------------------------------------------

const CMD_RING_CAPACITY: usize = 64;
const CMD_EMPTY: u64 = u64::MAX;
const CMD_NOTE_ON: u64 = 0;
const CMD_NOTE_OFF: u64 = 1;
const CMD_ALL_NOTES_OFF: u64 = 2;
const CMD_PITCH_BEND: u64 = 3;
const CMD_MOD_WHEEL: u64 = 4;

#[derive(Clone, Copy, Debug)]
pub enum UiCommand {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
    AllNotesOff,
    PitchBend { value: f32 },
    ModWheel { value: f32 },
}

impl UiCommand {
    fn encode(self) -> u64 {
        match self {
            UiCommand::NoteOn { note, velocity } => {
                (note as u64) << 16 | (velocity as u64) << 8 | CMD_NOTE_ON
            }
            UiCommand::NoteOff { note } => (note as u64) << 16 | CMD_NOTE_OFF,
            UiCommand::AllNotesOff => CMD_ALL_NOTES_OFF,
            UiCommand::PitchBend { value } => ((value.to_bits() as u64) << 8) | CMD_PITCH_BEND,
            UiCommand::ModWheel { value } => ((value.to_bits() as u64) << 8) | CMD_MOD_WHEEL,
        }
    }

    fn decode(value: u64) -> Option<Self> {
        if value == CMD_EMPTY {
            return None;
        }
        let kind = value & 0xFF;
        let note = ((value >> 16) & 0xFF) as u8;
        let velocity = ((value >> 8) & 0xFF) as u8;
        let float = f32::from_bits((value >> 8) as u32);
        match kind {
            CMD_NOTE_ON => Some(UiCommand::NoteOn { note, velocity }),
            CMD_NOTE_OFF => Some(UiCommand::NoteOff { note }),
            CMD_ALL_NOTES_OFF => Some(UiCommand::AllNotesOff),
            CMD_PITCH_BEND => Some(UiCommand::PitchBend { value: float }),
            CMD_MOD_WHEEL => Some(UiCommand::ModWheel { value: float }),
            _ => None,
        }
    }
}

pub struct CommandRing {
    slots: [AtomicU64; CMD_RING_CAPACITY],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl CommandRing {
    fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| AtomicU64::new(CMD_EMPTY)),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    pub fn push(&self, command: UiCommand) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= CMD_RING_CAPACITY {
            return false;
        }
        self.slots[head % CMD_RING_CAPACITY].store(command.encode(), Ordering::Release);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    fn pop(&self) -> Option<UiCommand> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return None;
        }
        let value = self.slots[tail % CMD_RING_CAPACITY].swap(CMD_EMPTY, Ordering::AcqRel);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        UiCommand::decode(value)
    }
}

// ---------------------------------------------------------------------------
// Shared state with the editor
// ---------------------------------------------------------------------------

/// State published by the audio thread for the editor. Everything is atomic so
/// the UI never blocks the render loop.
pub struct SharedState {
    pub active_voices: AtomicU32,
    pub voice_notes: [AtomicU32; MAX_VOICES],
    pub voice_pressure: [AtomicU32; MAX_VOICES],
    pub peak_left: AtomicU32,
    pub peak_right: AtomicU32,
    pub cpu_percent: AtomicU32,
    ring: CommandRing,
}

impl SharedState {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            active_voices: AtomicU32::new(0),
            voice_notes: std::array::from_fn(|_| AtomicU32::new(0)),
            voice_pressure: std::array::from_fn(|_| AtomicU32::new(0)),
            peak_left: AtomicU32::new(0),
            peak_right: AtomicU32::new(0),
            cpu_percent: AtomicU32::new(0),
            ring: CommandRing::new(),
        })
    }

    pub fn send(&self, command: UiCommand) {
        self.ring.push(command);
    }

    pub fn voice_note(&self, index: usize) -> Option<u8> {
        let value = self.voice_notes[index].load(Ordering::Relaxed);
        if value == 0 {
            None
        } else {
            Some((value - 1) as u8)
        }
    }

    pub fn voice_pressure(&self, index: usize) -> f32 {
        f32::from_bits(self.voice_pressure[index].load(Ordering::Relaxed))
    }

    pub fn peak(&self) -> (f32, f32) {
        (
            f32::from_bits(self.peak_left.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_right.load(Ordering::Relaxed)),
        )
    }

    pub fn cpu(&self) -> f32 {
        f32::from_bits(self.cpu_percent.load(Ordering::Relaxed))
    }

    pub fn set_cpu(&self, percent: f32) {
        self.cpu_percent
            .store(percent.clamp(0.0, 100.0).to_bits(), Ordering::Relaxed);
    }

    fn publish_voices(&self, voices: &[Voice; MAX_VOICES]) {
        let mut active = 0;
        for (i, voice) in voices.iter().enumerate() {
            if voice.is_active() {
                active += 1;
                self.voice_notes[i].store(voice.sounding_note as u32 + 1, Ordering::Relaxed);
            } else {
                self.voice_notes[i].store(0, Ordering::Relaxed);
            }
            self.voice_pressure[i].store(voice.aftertouch().to_bits(), Ordering::Relaxed);
        }
        self.active_voices.store(active, Ordering::Relaxed);
    }

    fn publish_meters(&self, left: f32, right: f32) {
        self.peak_left
            .store(left.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
        self.peak_right
            .store(right.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

const MPE_MASTER_CHANNEL_LOW: u8 = 0;
const MPE_MASTER_CHANNEL_HIGH: u8 = 15;

/// Last per-note MPE expression, keyed by `(channel, note_id)`. The
/// arpeggiator retriggers a note on every step, often after the previous voice
/// has fully released, so this table keeps bend-adjacent expression such as
/// poly pressure, tuning and timbre attached to the original note.
const NOTE_EXPRESSION_SLOTS: usize = 64;

#[derive(Clone, Copy)]
struct NoteExpression {
    valid: bool,
    channel: u8,
    note_id: i32,
    pressure: f32,
    tuning: f32,
    timbre: f32,
}

const EMPTY_NOTE_EXPRESSION: NoteExpression = NoteExpression {
    valid: false,
    channel: 0,
    note_id: 0,
    pressure: f32::NAN,
    tuning: f32::NAN,
    timbre: f32::NAN,
};

#[inline]
fn normalize_oversample(value: i32) -> usize {
    match value {
        1 => 1,
        2 => 2,
        _ => 4,
    }
}

#[inline]
fn is_master_channel(channel: u8) -> bool {
    channel == MPE_MASTER_CHANNEL_LOW || channel == MPE_MASTER_CHANNEL_HIGH
}

pub struct Engine {
    voices: [Voice; MAX_VOICES],
    params: SynthParams,
    arp: Arpeggiator,
    shared: Arc<SharedState>,
    sample_rate: f32,
    next_seq: u64,
    last_freq: f32,
    pitch_bend: f32,
    mod_wheel: f32,
    chorus: Chorus,
    tremolo: Tremolo,
    brilliance: Brilliance,
    reverb: Reverb,
    reverb_params: ReverbParams,
    chain: StereoChain,
    master_gain: f32,
    master_smooth: f32,
    meter_left: f32,
    meter_right: f32,
    over_sample: usize,
    decimator: Decimator,
    decimator_right: Decimator,
    /// Last MPE expression value per channel, so bend/pressure/timbre sent
    /// before the note-on still applies to the new voice.
    channel_bend: [f32; 16],
    channel_pressure: [f32; 16],
    channel_timbre: [f32; 16],
    note_expression: [NoteExpression; NOTE_EXPRESSION_SLOTS],
    note_expression_cursor: usize,
}

impl Engine {
    pub fn new(shared: Arc<SharedState>) -> Self {
        let sr = 48_000.0;
        let over_sample = 2;
        let mut decimator = Decimator::new();
        decimator.set_factor(over_sample);
        let mut decimator_right = Decimator::new();
        decimator_right.set_factor(over_sample);
        // Reverb is part of the plugin's default patch, but the engine starts
        // bypassed so offline engine tests that only provide `SynthParams` keep
        // their previous dry behaviour. The wrapper calls `set_reverb_params()`
        // on every block.
        let reverb_params = ReverbParams {
            on: false,
            ..ReverbParams::default()
        };
        Self {
            voices: std::array::from_fn(|i| Voice::new(i as u32 + 1, sr * over_sample as f32)),
            params: SynthParams::default(),
            arp: Arpeggiator::new(),
            shared,
            sample_rate: sr,
            next_seq: 1,
            last_freq: 0.0,
            pitch_bend: 0.0,
            mod_wheel: 0.0,
            chorus: Chorus::default(),
            tremolo: Tremolo::default(),
            brilliance: Brilliance::default(),
            reverb: Reverb::default(),
            reverb_params,
            chain: StereoChain::default(),
            master_gain: 1.0,
            master_smooth: 1.0,
            meter_left: 0.0,
            meter_right: 0.0,
            over_sample,
            decimator,
            decimator_right,
            channel_bend: [0.0; 16],
            channel_pressure: [0.0; 16],
            channel_timbre: [0.5; 16],
            note_expression: [EMPTY_NOTE_EXPRESSION; NOTE_EXPRESSION_SLOTS],
            note_expression_cursor: 0,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32, _max_block_size: usize) {
        self.sample_rate = sample_rate.max(1.0);
        self.over_sample = normalize_oversample(self.params.oversample);
        self.decimator.prepare(self.sample_rate);
        self.decimator.set_factor(self.over_sample);
        self.decimator_right.prepare(self.sample_rate);
        self.decimator_right.set_factor(self.over_sample);
        for voice in &mut self.voices {
            voice.set_sample_rate(self.sample_rate * self.over_sample as f32);
            voice.set_params(&self.params);
        }
        self.chorus.prepare(self.sample_rate);
        self.brilliance.prepare(self.sample_rate);
        self.reverb.prepare(self.sample_rate);
        self.reverb.set_params(self.reverb_params);
        self.chain.prepare(self.sample_rate);
        self.update_chain_params();
        self.reset();
    }

    pub fn reset(&mut self) {
        for voice in &mut self.voices {
            voice.kill();
        }
        self.arp.reset();
        self.decimator.reset();
        self.decimator_right.reset();
        self.chorus.reset();
        self.tremolo.reset();
        self.brilliance.reset();
        self.reverb.reset();
        self.chain.reset();
        self.meter_left = 0.0;
        self.meter_right = 0.0;
        self.master_smooth = self.master_gain;
        self.last_freq = 0.0;
        self.channel_bend = [0.0; 16];
        self.channel_pressure = [0.0; 16];
        self.channel_timbre = [0.5; 16];
        self.note_expression = [EMPTY_NOTE_EXPRESSION; NOTE_EXPRESSION_SLOTS];
        self.note_expression_cursor = 0;
        self.shared.publish_voices(&self.voices);
        self.shared.publish_meters(0.0, 0.0);
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn latency_samples(&self) -> u32 {
        if self.over_sample <= 1 {
            0
        } else {
            self.decimator.latency_samples()
        }
    }

    pub fn set_params(&mut self, params: SynthParams) {
        let arp_was_on = self.arp.is_enabled();
        self.params = params;

        // Structural arp changes release the note that is currently sounding.
        if let Some(step) = self.arp.set_params(params.arp) {
            self.trigger_note_off_channel(step.note, step.channel, step.note_id);
        }
        if !arp_was_on && params.arp.on {
            // Nothing that was played directly before the switch may be left
            // hanging once notes start flowing through the arpeggiator.
            self.all_sound_off();
        }

        // Pitch bend and mod wheel arrive as MIDI, not as plugin parameters;
        // keep the most recent performance values when the block snapshot is
        // rebuilt.
        self.params.pitch_bend = self.pitch_bend;
        self.params.mod_wheel = self.mod_wheel;
        self.master_gain = params.master_gain;

        let over_sample = normalize_oversample(params.oversample);
        if over_sample != self.over_sample {
            self.over_sample = over_sample;
            self.decimator.set_factor(over_sample);
            self.decimator_right.set_factor(over_sample);
            for voice in &mut self.voices {
                voice.set_sample_rate(self.sample_rate * over_sample as f32);
            }
        }

        self.update_chain_params();
        for voice in &mut self.voices {
            voice.set_params(&self.params);
        }
    }

    fn update_chain_params(&mut self) {
        let params = self.params;
        self.chain.set_params(
            params.sat_amount,
            params.dist_amount,
            params.eq_low_db,
            params.eq_mid_db,
            params.eq_high_db,
            params.stereo_width,
        );
    }

    /// Updates the global reverb. Kept separate from [`Engine::set_params`]
    /// because the 80s reverb is a global effect, not part of a voice patch.
    pub fn set_reverb_params(&mut self, params: ReverbParams) {
        let params = params.sanitized();
        self.reverb_params = params;
        self.reverb.set_params(params);
    }

    /// True while the reverb tail is still audible after the voices have
    /// stopped. The wrapper uses it to keep the host rendering.
    pub fn reverb_is_active(&self) -> bool {
        self.reverb_params.on && self.reverb.tail_active()
    }

    pub fn set_pitch_bend(&mut self, normalized: f32) {
        // Host pitch bend is 0..1 with 0.5 as center.
        self.pitch_bend = ((normalized.clamp(0.0, 1.0) - 0.5) * 2.0).clamp(-1.0, 1.0);
        self.params.pitch_bend = self.pitch_bend;
    }

    pub fn set_mod_wheel(&mut self, value: f32) {
        self.mod_wheel = value.clamp(0.0, 1.0);
        self.params.mod_wheel = self.mod_wheel;
    }

    pub fn drain_ui_commands(&mut self) {
        while let Some(command) = self.shared.ring.pop() {
            match command {
                UiCommand::NoteOn { note, velocity } => {
                    self.play_note_on(note, velocity as f32 / 127.0, 0, -1);
                }
                UiCommand::NoteOff { note } => self.play_note_off(note, 0, -1),
                UiCommand::AllNotesOff => self.all_sound_off(),
                UiCommand::PitchBend { value } => self.set_pitch_bend(value),
                UiCommand::ModWheel { value } => self.set_mod_wheel(value),
            }
        }
    }

    /// UI / plain-MIDI note-on. MPE hosts use [`Engine::note_on_channel`].
    pub fn note_on(&mut self, note: u8, velocity: f32) {
        self.note_on_channel(note, velocity, 0, -1);
    }

    /// Note-on from MIDI/MPE/UI. With the arpeggiator enabled the event only
    /// updates the held-note table; generated steps arrive sample-accurately
    /// from [`Engine::render`]. With the arp off this triggers a voice
    /// directly, exactly as before.
    pub fn note_on_channel(&mut self, note: u8, velocity: f32, channel: u8, note_id: i32) {
        if self.arp.is_enabled() {
            if let Some(step) = self.arp.note_on(note, velocity, channel, note_id).note_off {
                self.trigger_note_off_channel(step.note, step.channel, step.note_id);
            }
        } else {
            self.trigger_note_on_channel(note, velocity, channel, note_id);
        }
    }

    pub fn play_note_on(&mut self, note: u8, velocity: f32, channel: u8, note_id: i32) {
        self.note_on_channel(note, velocity, channel, note_id);
    }

    pub fn play_note_off(&mut self, note: u8, channel: u8, note_id: i32) {
        self.note_off_channel(note, channel, note_id);
    }

    #[inline]
    fn release_arp_step(&mut self, step: ArpStep) {
        self.trigger_note_off_channel(step.note, step.channel, step.note_id);
    }

    /// Host transport tempo for the arpeggiator. `None` (or an invalid tempo)
    /// falls back to 120 BPM.
    pub fn set_arp_tempo(&mut self, tempo: Option<f64>) {
        self.arp.set_tempo(tempo);
    }

    /// True while the arpeggiator holds keys and therefore still has work to do
    /// between steps. The wrapper uses this to keep processing alive.
    pub fn arp_has_pending(&self) -> bool {
        self.arp.is_enabled() && self.arp.has_notes()
    }

    pub fn arp_steps_emitted(&self) -> u64 {
        self.arp.steps_emitted()
    }

    pub fn arp_current_step(&self) -> Option<ArpStep> {
        self.arp.current_step()
    }

    pub fn arp_is_enabled(&self) -> bool {
        self.arp.is_enabled()
    }

    fn trigger_note_on_channel(&mut self, note: u8, velocity: f32, channel: u8, note_id: i32) {
        let velocity = velocity.clamp(0.0, 1.0);
        let channel = channel.min(15);
        let transpose1 = self.params.layer1_transpose.round() as i32;
        let transpose2 = self.params.layer2_transpose.round() as i32;
        let sounding1 = (note as i32 + transpose1).clamp(0, 127) as u8;

        match self.params.layer_mode {
            1 => {
                let balance = self.params.layer_balance.clamp(0.0, 1.0);
                let gain_a = (1.0 - balance).sqrt();
                let gain_b = balance.sqrt();
                self.trigger(note, sounding1, velocity, gain_a, channel, note_id, 0);
                let sounding2 = (note as i32 + transpose2).clamp(0, 127) as u8;
                self.trigger(note, sounding2, velocity, gain_b, channel, note_id, 1);
            }
            2 => {
                let split = self.params.split_point.clamp(0, 127) as u8;
                if note >= split {
                    let sounding = (note as i32 + transpose2).clamp(0, 127) as u8;
                    self.trigger(note, sounding, velocity, 1.0, channel, note_id, 1);
                } else {
                    self.trigger(note, sounding1, velocity, 1.0, channel, note_id, 0);
                }
            }
            _ => self.trigger(note, sounding1, velocity, 1.0, channel, note_id, 0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn trigger(
        &mut self,
        source_note: u8,
        sounding_note: u8,
        velocity: f32,
        gain: f32,
        channel: u8,
        note_id: i32,
        layer: u8,
    ) {
        let existing = if note_id >= 0 {
            self.voices.iter().position(|voice| {
                voice.is_active()
                    && !voice.is_released()
                    && voice.layer == layer
                    && voice.channel == channel
                    && voice.note_id == note_id
            })
        } else {
            self.voices.iter().position(|voice| {
                voice.is_active()
                    && !voice.is_released()
                    && voice.layer == layer
                    && voice.channel == channel
                    && voice.source_note == source_note
            })
        };
        let index = match existing {
            Some(index) => index,
            None => self.allocate(),
        };

        let glide_from = if self.params.portamento_ms > 0.0
            && self
                .voices
                .iter()
                .any(|voice| voice.is_active() && !voice.is_released())
        {
            Some(self.last_freq)
        } else {
            None
        };

        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        self.voices[index].note_on(
            source_note,
            sounding_note,
            velocity,
            gain,
            channel,
            note_id,
            layer,
            glide_from,
            seq,
            &self.params,
        );
        // MPE can send bend, pressure and timbre before the note-on. Apply the
        // channel's current expression state to the new voice.
        let channel_index = channel as usize;
        if !is_master_channel(channel) {
            self.voices[index].set_note_bend(self.channel_bend[channel_index]);
        }
        self.voices[index].set_aftertouch(self.channel_pressure[channel_index]);
        self.voices[index].set_timbre(self.channel_timbre[channel_index]);
        if self.arp.is_enabled() && note_id >= 0 {
            self.apply_note_expression(index, channel, note_id);
        }
        self.last_freq = midi_to_hz(sounding_note as f32);
    }

    fn note_expression_slot(&mut self, channel: u8, note_id: i32) -> Option<usize> {
        if note_id < 0 {
            return None;
        }
        if let Some(index) = self.note_expression.iter().position(|expression| {
            expression.valid && expression.channel == channel && expression.note_id == note_id
        }) {
            return Some(index);
        }
        let index = self.note_expression_cursor;
        self.note_expression_cursor = (index + 1) % NOTE_EXPRESSION_SLOTS;
        self.note_expression[index] = NoteExpression {
            valid: true,
            channel,
            note_id,
            ..EMPTY_NOTE_EXPRESSION
        };
        Some(index)
    }

    fn record_note_pressure(&mut self, channel: u8, note_id: i32, pressure: f32) {
        if let Some(index) = self.note_expression_slot(channel, note_id) {
            self.note_expression[index].pressure = pressure;
        }
    }

    fn record_note_tuning(&mut self, channel: u8, note_id: i32, tuning: f32) {
        if let Some(index) = self.note_expression_slot(channel, note_id) {
            self.note_expression[index].tuning = tuning;
        }
    }

    fn record_note_timbre(&mut self, channel: u8, note_id: i32, timbre: f32) {
        if let Some(index) = self.note_expression_slot(channel, note_id) {
            self.note_expression[index].timbre = timbre;
        }
    }

    fn apply_note_expression(&mut self, voice_index: usize, channel: u8, note_id: i32) {
        let Some(expression) = self
            .note_expression
            .iter()
            .find(|expression| {
                expression.valid && expression.channel == channel && expression.note_id == note_id
            })
            .copied()
        else {
            return;
        };
        if expression.pressure.is_finite() {
            self.voices[voice_index].set_aftertouch(expression.pressure);
        }
        if expression.tuning.is_finite() {
            self.voices[voice_index].set_note_tuning(expression.tuning);
        }
        if expression.timbre.is_finite() {
            self.voices[voice_index].set_timbre(expression.timbre);
        }
    }

    /// Deterministic allocation: free voices first, then the oldest released
    /// voice, then the oldest voice overall.
    fn allocate(&mut self) -> usize {
        if let Some(index) = self.voices.iter().position(|voice| !voice.is_active()) {
            return index;
        }

        if let Some((index, _)) = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, voice)| voice.is_released())
            .min_by_key(|(_, voice)| voice.seq())
        {
            return index;
        }

        self.voices
            .iter()
            .enumerate()
            .min_by_key(|(_, voice)| voice.seq())
            .map(|(index, _)| index)
            .unwrap_or(0)
    }

    pub fn note_off(&mut self, note: u8) {
        self.note_off_channel(note, 0, -1);
    }

    /// Note-off from MIDI/MPE/UI. With the arpeggiator enabled this only
    /// updates the held-note table; releasing the current generated step is
    /// handled by the arp (note-off, latch or last-key logic).
    pub fn note_off_channel(&mut self, note: u8, channel: u8, note_id: i32) {
        if self.arp.is_enabled() {
            if let Some(step) = self.arp.note_off(note, channel, note_id).note_off {
                self.trigger_note_off_channel(step.note, step.channel, step.note_id);
            }
        } else {
            self.trigger_note_off_channel(note, channel, note_id);
        }
    }

    fn trigger_note_off_channel(&mut self, note: u8, channel: u8, note_id: i32) {
        let channel = channel.min(15);
        let mut released_by_id = false;
        if note_id >= 0 {
            for voice in &mut self.voices {
                if voice.is_active() && voice.channel == channel && voice.note_id == note_id {
                    voice.note_off();
                    released_by_id = true;
                }
            }
        }
        if released_by_id {
            return;
        }
        for voice in &mut self.voices {
            if voice.is_active() && voice.channel == channel && voice.source_note == note {
                voice.note_off();
            }
        }
    }

    pub fn poly_pressure(&mut self, note: u8, pressure: f32) {
        self.poly_pressure_channel(note, pressure, 0, -1);
    }

    pub fn poly_pressure_channel(&mut self, note: u8, pressure: f32, channel: u8, note_id: i32) {
        let channel = channel.min(15);
        let pressure = pressure.clamp(0.0, 1.0);
        if note_id >= 0 {
            self.record_note_pressure(channel, note_id, pressure);
        }
        let mut matched = false;
        if note_id >= 0 {
            for voice in &mut self.voices {
                if voice.is_active() && voice.channel == channel && voice.note_id == note_id {
                    voice.set_aftertouch(pressure);
                    matched = true;
                }
            }
        }
        if matched {
            return;
        }
        for voice in &mut self.voices {
            if voice.is_active() && voice.channel == channel && voice.source_note == note {
                voice.set_aftertouch(pressure);
            }
        }
    }

    /// Channel pressure. In MPE, member-channel pressure applies only to notes
    /// on that channel; the master channel (0/15) is the channel-aftertouch
    /// fallback and affects every voice.
    pub fn channel_pressure(&mut self, channel: u8, pressure: f32) {
        let channel = channel.min(15);
        let pressure = pressure.clamp(0.0, 1.0);
        self.channel_pressure[channel as usize] = pressure;
        let master = is_master_channel(channel);
        for voice in &mut self.voices {
            if voice.is_active() && (master || voice.channel == channel) {
                voice.set_aftertouch(pressure);
            }
        }
    }

    /// MPE per-note pitch bend. Master-channel bend is the global wheel;
    /// member-channel bend is routed to that channel's notes only.
    pub fn channel_pitch_bend(&mut self, channel: u8, normalized: f32) {
        let channel = channel.min(15);
        if is_master_channel(channel) {
            self.set_pitch_bend(normalized);
            return;
        }
        let bend = ((normalized.clamp(0.0, 1.0) - 0.5) * 2.0).clamp(-1.0, 1.0);
        self.channel_bend[channel as usize] = bend;
        for voice in &mut self.voices {
            if voice.is_active() && voice.channel == channel {
                voice.set_note_bend(bend);
            }
        }
    }

    /// MPE timbre / CC74. Master channel is a global fallback.
    pub fn channel_timbre(&mut self, channel: u8, value: f32) {
        let channel = channel.min(15);
        let value = value.clamp(0.0, 1.0);
        self.channel_timbre[channel as usize] = value;
        let master = is_master_channel(channel);
        for voice in &mut self.voices {
            if voice.is_active() && (master || voice.channel == channel) {
                voice.set_timbre(value);
            }
        }
    }

    pub fn poly_timbre(&mut self, note: u8, value: f32, channel: u8, note_id: i32) {
        let channel = channel.min(15);
        let value = value.clamp(0.0, 1.0);
        if note_id >= 0 {
            self.record_note_timbre(channel, note_id, value);
        }
        let mut matched = false;
        if note_id >= 0 {
            for voice in &mut self.voices {
                if voice.is_active() && voice.channel == channel && voice.note_id == note_id {
                    voice.set_timbre(value);
                    matched = true;
                }
            }
        }
        if matched {
            return;
        }
        for voice in &mut self.voices {
            if voice.is_active() && voice.channel == channel && voice.source_note == note {
                voice.set_timbre(value);
            }
        }
    }

    pub fn poly_tuning(&mut self, note: u8, semitones: f32, channel: u8, note_id: i32) {
        let channel = channel.min(15);
        if note_id >= 0 {
            self.record_note_tuning(channel, note_id, semitones);
        }
        let mut matched = false;
        if note_id >= 0 {
            for voice in &mut self.voices {
                if voice.is_active() && voice.channel == channel && voice.note_id == note_id {
                    voice.set_note_tuning(semitones);
                    matched = true;
                }
            }
        }
        if matched {
            return;
        }
        for voice in &mut self.voices {
            if voice.is_active() && voice.channel == channel && voice.source_note == note {
                voice.set_note_tuning(semitones);
            }
        }
    }

    pub fn all_sound_off(&mut self) {
        self.arp.reset();
        self.note_expression = [EMPTY_NOTE_EXPRESSION; NOTE_EXPRESSION_SLOTS];
        self.note_expression_cursor = 0;
        for voice in &mut self.voices {
            voice.kill();
        }
        // CC 120 / stop_processing means an immediate, complete silence;
        // CC 123 is also mapped here by the wrapper.
        self.reverb.reset();
        self.shared.publish_voices(&self.voices);
    }

    pub fn active_voice_count(&self) -> u32 {
        self.voices.iter().filter(|voice| voice.is_active()).count() as u32
    }

    pub fn voice_note(&self, index: usize) -> Option<u8> {
        self.voices
            .get(index)
            .filter(|voice| voice.is_active())
            .map(|voice| voice.sounding_note)
    }

    pub fn voice_aftertouch(&self, index: usize) -> f32 {
        self.voices
            .get(index)
            .map(|voice| voice.aftertouch())
            .unwrap_or(0.0)
    }

    pub fn voice_channel(&self, index: usize) -> Option<u8> {
        self.voices
            .get(index)
            .filter(|voice| voice.is_active())
            .map(|voice| voice.channel)
    }

    pub fn voice_note_bend(&self, index: usize) -> f32 {
        self.voices
            .get(index)
            .map(|voice| voice.note_bend())
            .unwrap_or(0.0)
    }

    pub fn voice_timbre(&self, index: usize) -> f32 {
        self.voices
            .get(index)
            .map(|voice| voice.timbre())
            .unwrap_or(0.5)
    }

    pub fn voice_layer(&self, index: usize) -> Option<u8> {
        self.voices
            .get(index)
            .filter(|voice| voice.is_active())
            .map(|voice| voice.layer)
    }

    pub fn oversample_factor(&self) -> usize {
        self.over_sample
    }

    /// Renders `frames` stereo samples. Allocation-free.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32], frames: usize) {
        let n = frames.min(left.len()).min(right.len());
        let sr = self.sample_rate;
        let over_sample = self.over_sample;
        let (chorus_rate, chorus_depth, chorus_mix) = (
            self.params.chorus_rate,
            self.params.chorus_depth,
            self.params.chorus_mix,
        );
        let (tremolo_rate, tremolo_depth) = (self.params.tremolo_rate, self.params.tremolo_depth);
        let brilliance = self.params.brilliance;
        let target_gain = self.master_gain;

        let mut peak_l = 0.0_f32;
        let mut peak_r = 0.0_f32;

        for i in 0..n {
            // The arpeggiator runs at the host rate, before the voices, so its
            // steps are sample-accurate even between MIDI events.
            let arp_tick = self.arp.tick(sr);
            if let Some(step) = arp_tick.note_off {
                self.release_arp_step(step);
            }
            if let Some(step) = arp_tick.note_on {
                self.trigger_note_on_channel(step.note, step.velocity, step.channel, step.note_id);
            }

            let (raw_l, raw_r) = if over_sample <= 1 {
                let mut sum_l = 0.0_f32;
                let mut sum_r = 0.0_f32;
                for voice in &mut self.voices {
                    let (l, r) = voice.render_stereo();
                    sum_l += l;
                    sum_r += r;
                }
                (sum_l, sum_r)
            } else {
                for _ in 0..over_sample {
                    let mut sum_l = 0.0_f32;
                    let mut sum_r = 0.0_f32;
                    for voice in &mut self.voices {
                        let (l, r) = voice.render_stereo();
                        sum_l += l;
                        sum_r += r;
                    }
                    self.decimator.push(sum_l);
                    self.decimator_right.push(sum_r);
                }
                (self.decimator.output(), self.decimator_right.output())
            };

            // Headroom for eight voices plus the sub/ring path.
            let mut l = raw_l * 0.35;
            let mut r = raw_r * 0.35;

            (l, r) = self.chain.process(l, r);
            (l, r) = self
                .chorus
                .process(l, r, chorus_rate, chorus_depth, chorus_mix, sr);
            (l, r) = self.tremolo.process(l, r, tremolo_rate, tremolo_depth, sr);
            (l, r) = self.brilliance.process(l, r, brilliance);
            // The reverb sits after the modulation effects and before the
            // master gain, so the tail is not tremolo-modulated.
            (l, r) = self.reverb.process(l, r);

            self.master_smooth += (target_gain - self.master_smooth) * 0.002;
            l *= self.master_smooth;
            r *= self.master_smooth;

            if !l.is_finite() {
                l = 0.0;
            }
            if !r.is_finite() {
                r = 0.0;
            }
            if l.abs() < 1e-20 {
                l = 0.0;
            }
            if r.abs() < 1e-20 {
                r = 0.0;
            }

            left[i] = l;
            right[i] = r;
            peak_l = peak_l.max(l.abs());
            peak_r = peak_r.max(r.abs());
        }

        // Slow meter decay so the UI bars fall back smoothly.
        self.meter_left = (peak_l.max(self.meter_left * 0.72)).min(2.0);
        self.meter_right = (peak_r.max(self.meter_right * 0.72)).min(2.0);
        self.shared
            .publish_meters(self.meter_left, self.meter_right);
        self.shared.publish_voices(&self.voices);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::arp::{ArpParams, ArpRate};
    use crate::dsp::envelope::EnvSettings;
    use crate::dsp::voice::{LayerParams, OscParams};
    use std::time::Instant;

    fn engine() -> (Engine, Arc<SharedState>) {
        let shared = SharedState::new();
        let mut engine = Engine::new(shared.clone());
        engine.prepare(48_000.0, 512);
        (engine, shared)
    }

    fn render_block(engine: &mut Engine, frames: usize) -> (Vec<f32>, Vec<f32>) {
        let mut left = vec![0.0; frames];
        let mut right = vec![0.0; frames];
        engine.render(&mut left, &mut right, frames);
        (left, right)
    }

    fn steady_patch(oversample: i32) -> SynthParams {
        let mut params = SynthParams {
            oversample,
            master_gain: 1.0,
            chorus_mix: 0.0,
            tremolo_depth: 0.0,
            brilliance: 0.0,
            ..SynthParams::default()
        };
        params.layers[0].amp_env = EnvSettings {
            attack_ms: 1.0,
            decay_ms: 1.0,
            sustain: 1.0,
            release_ms: 50.0,
            initial_level: 0.0,
            attack_level: 1.0,
        };
        params.layers[0].filter_env = EnvSettings {
            attack_ms: 1.0,
            decay_ms: 1.0,
            sustain: 0.0,
            release_ms: 50.0,
            initial_level: 0.0,
            attack_level: 1.0,
        };
        params.layers[0].filter_env_amount = 0.0;
        params
    }

    #[test]
    fn eight_voices_and_deterministic_stealing() {
        let (mut engine, _shared) = engine();
        for note in 60..68 {
            engine.note_on(note, 0.8);
        }
        assert_eq!(engine.active_voice_count(), 8);

        // A ninth note steals the oldest voice (note 60).
        engine.note_on(68, 0.8);
        assert_eq!(engine.active_voice_count(), 8);
        let notes: Vec<u8> = (0..8).filter_map(|i| engine.voice_note(i)).collect();
        assert!(
            !notes.contains(&60),
            "oldest voice should have been stolen: {notes:?}"
        );
        assert!(notes.contains(&68));

        // The same sequence steals the next oldest (61) deterministically.
        engine.note_on(69, 0.8);
        let notes: Vec<u8> = (0..8).filter_map(|i| engine.voice_note(i)).collect();
        assert!(!notes.contains(&61), "{notes:?}");
    }

    #[test]
    fn released_voice_is_preferred_for_stealing() {
        let (mut engine, _shared) = engine();
        for note in 60..68 {
            engine.note_on(note, 0.8);
        }
        engine.note_off(63);
        engine.note_on(70, 0.8);
        let notes: Vec<u8> = (0..8).filter_map(|i| engine.voice_note(i)).collect();
        assert!(!notes.contains(&63), "{notes:?}");
        assert!(notes.contains(&70));
        assert!(notes.contains(&60), "held voices should survive: {notes:?}");
    }

    #[test]
    fn note_off_releases_matching_notes() {
        let (mut engine, _shared) = engine();
        engine.note_on(60, 0.8);
        engine.note_on(64, 0.8);
        assert_eq!(engine.active_voice_count(), 2);
        engine.note_off(60);
        assert!(engine.active_voice_count() >= 1);
        // Let the release finish.
        for _ in 0..64 {
            render_block(&mut engine, 1024);
        }
        assert_eq!(engine.active_voice_count(), 1);
    }

    #[test]
    fn rendered_output_is_not_silent() {
        let (mut engine, _shared) = engine();
        engine.note_on(60, 0.9);
        let mut peak = 0.0_f32;
        for _ in 0..8 {
            let (left, right) = render_block(&mut engine, 512);
            peak = peak.max(left.iter().fold(0.0_f32, |p, s| p.max(s.abs())));
            peak = peak.max(right.iter().fold(0.0_f32, |p, s| p.max(s.abs())));
        }
        assert!(peak > 0.001, "engine rendered silence, peak {peak}");
    }

    #[test]
    fn poly_aftertouch_is_per_note() {
        let (mut engine, _shared) = engine();
        engine.note_on(60, 0.8);
        engine.note_on(64, 0.8);
        engine.poly_pressure(60, 0.9);
        for _ in 0..4 {
            render_block(&mut engine, 512);
        }
        let pressures: Vec<f32> = (0..8).map(|i| engine.voice_aftertouch(i)).collect();
        assert!(pressures.iter().any(|p| *p > 0.5));
        assert!(pressures.iter().any(|p| *p < 0.5));
    }

    #[test]
    fn pitch_bend_and_mod_wheel_are_applied() {
        let (mut engine, _shared) = engine();
        engine.note_on(60, 0.8);
        engine.set_pitch_bend(1.0);
        engine.set_mod_wheel(1.0);
        assert!((engine.params.pitch_bend - 1.0).abs() < 1e-6);
        assert!((engine.params.mod_wheel - 1.0).abs() < 1e-6);
    }

    #[test]
    fn shared_state_reports_voices() {
        let (mut engine, shared) = engine();
        engine.note_on(60, 0.8);
        engine.poly_pressure(60, 0.7);
        render_block(&mut engine, 2048);
        assert_eq!(shared.active_voices.load(Ordering::Relaxed), 1);
        assert_eq!(shared.voice_note(0), Some(60));
        assert!(shared.voice_pressure(0) > 0.5);
    }

    #[test]
    fn eight_voice_chord_does_not_clip() {
        let (mut engine, _shared) = engine();
        for note in [48, 52, 55, 59, 60, 64, 67, 71] {
            engine.note_on(note, 0.9);
        }
        let mut peak = 0.0_f32;
        for _ in 0..188 {
            let (left, right) = render_block(&mut engine, 512);
            peak = peak.max(left.iter().fold(0.0_f32, |p, s| p.max(s.abs())));
            peak = peak.max(right.iter().fold(0.0_f32, |p, s| p.max(s.abs())));
        }
        assert!(peak > 0.01, "chord was silent");
        assert!(peak < 1.0, "eight-voice chord clips: peak {peak}");
    }

    #[test]
    fn dual_layer_uses_two_voices() {
        let (mut engine, _shared) = engine();
        let params = SynthParams {
            layer_mode: 1,
            layer2_transpose: 12.0,
            ..SynthParams::default()
        };
        engine.set_params(params);
        engine.note_on(60, 0.8);
        assert_eq!(engine.active_voice_count(), 2);
        let notes: Vec<u8> = (0..8).filter_map(|i| engine.voice_note(i)).collect();
        assert!(notes.contains(&60));
        assert!(notes.contains(&72));
        let layers: Vec<u8> = (0..8).filter_map(|i| engine.voice_layer(i)).collect();
        assert!(layers.contains(&0) && layers.contains(&1));
    }

    #[test]
    fn dual_layers_use_independent_patches() {
        let (mut engine, _shared) = engine();
        let silent_layer = LayerParams {
            vco: [
                OscParams {
                    on: false,
                    ..OscParams::default()
                },
                OscParams {
                    on: false,
                    ..OscParams::default()
                },
            ],
            sub_level: 0.0,
            noise_level: 0.0,
            ring_level: 0.0,
            ..LayerParams::default()
        };
        let params = SynthParams {
            layer_mode: 1,
            layers: [LayerParams::default(), silent_layer],
            ..SynthParams::default()
        };
        engine.set_params(params);
        engine.note_on(60, 0.8);
        let mut peak = 0.0_f32;
        for _ in 0..16 {
            let (left, _) = render_block(&mut engine, 512);
            peak = peak.max(left.iter().fold(0.0_f32, |p, s| p.max(s.abs())));
        }
        assert!(peak > 1e-4, "layer I should still sound");
        let layer_silent = (0..8).find(|&i| engine.voice_layer(i) == Some(1)).unwrap();
        let mut layer_peak = 0.0_f32;
        for _ in 0..1024 {
            layer_peak = layer_peak.max(engine.voices[layer_silent].render().abs());
        }
        assert!(
            layer_peak < 1e-6,
            "independent layer II patch should be silent, peak {layer_peak}"
        );
    }

    #[test]
    fn split_routes_low_and_high_notes_to_different_layers() {
        let (mut engine, _shared) = engine();
        let params = SynthParams {
            layer_mode: 2,
            split_point: 60,
            layer1_transpose: 0.0,
            layer2_transpose: 12.0,
            ..SynthParams::default()
        };
        engine.set_params(params);
        engine.note_on(48, 0.8);
        engine.note_on(72, 0.8);
        let layers: Vec<u8> = (0..8).filter_map(|i| engine.voice_layer(i)).collect();
        assert!(layers.contains(&0));
        assert!(layers.contains(&1));
        let notes: Vec<u8> = (0..8).filter_map(|i| engine.voice_note(i)).collect();
        assert!(notes.contains(&48));
        assert!(notes.contains(&84));
    }

    #[test]
    fn ui_commands_trigger_notes() {
        let (mut engine, shared) = engine();
        shared.send(UiCommand::NoteOn {
            note: 60,
            velocity: 100,
        });
        engine.drain_ui_commands();
        assert_eq!(engine.active_voice_count(), 1);
        shared.send(UiCommand::NoteOff { note: 60 });
        engine.drain_ui_commands();
        for _ in 0..64 {
            render_block(&mut engine, 1024);
        }
        assert_eq!(engine.active_voice_count(), 0);
    }

    // -----------------------------------------------------------------------
    // MPE
    // -----------------------------------------------------------------------

    #[test]
    fn mpe_per_channel_pitch_bend_only_affects_that_channel() {
        let (mut engine, _shared) = engine();
        engine.note_on_channel(60, 0.8, 1, 100);
        engine.note_on_channel(64, 0.8, 2, 200);
        engine.channel_pitch_bend(1, 1.0);
        let bend_1 = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(1))
            .map(|i| engine.voice_note_bend(i))
            .unwrap();
        let bend_2 = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(2))
            .map(|i| engine.voice_note_bend(i))
            .unwrap();
        assert!((bend_1 - 1.0).abs() < 1e-6);
        assert!(bend_2.abs() < 1e-6);
    }

    #[test]
    fn mpe_master_pitch_bend_is_global() {
        let (mut engine, _shared) = engine();
        engine.note_on_channel(60, 0.8, 1, 100);
        engine.note_on_channel(64, 0.8, 2, 200);
        engine.channel_pitch_bend(0, 1.0);
        assert!((engine.params.pitch_bend - 1.0).abs() < 1e-6);
    }

    #[test]
    fn mpe_channel_pressure_is_per_channel_with_master_fallback() {
        let (mut engine, _shared) = engine();
        engine.note_on_channel(60, 0.8, 1, 100);
        engine.note_on_channel(64, 0.8, 2, 200);
        engine.channel_pressure(1, 0.9);
        for _ in 0..4 {
            render_block(&mut engine, 512);
        }
        let p1 = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(1))
            .map(|i| engine.voice_aftertouch(i))
            .unwrap();
        let p2 = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(2))
            .map(|i| engine.voice_aftertouch(i))
            .unwrap();
        assert!(p1 > 0.5, "channel 1 pressure {p1}");
        assert!(p2 < 0.5, "channel 2 pressure {p2}");

        engine.channel_pressure(0, 0.8);
        for _ in 0..4 {
            render_block(&mut engine, 512);
        }
        let all: Vec<f32> = (0..8).map(|i| engine.voice_aftertouch(i)).collect();
        assert!(all.iter().filter(|p| **p > 0.5).count() >= 2);
    }

    #[test]
    fn mpe_timbre_is_per_channel() {
        let (mut engine, _shared) = engine();
        engine.note_on_channel(60, 0.8, 1, 100);
        engine.note_on_channel(64, 0.8, 2, 200);
        engine.channel_timbre(1, 1.0);
        let t1 = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(1))
            .map(|i| engine.voice_timbre(i))
            .unwrap();
        let t2 = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(2))
            .map(|i| engine.voice_timbre(i))
            .unwrap();
        assert!((t1 - 1.0).abs() < 1e-6);
        assert!((t2 - 0.5).abs() < 1e-6);
    }

    #[test]
    fn mpe_expression_sent_before_note_on_applies_to_the_new_voice() {
        let (mut engine, _shared) = engine();
        engine.channel_pitch_bend(3, 0.75); // +0.5 normalized bend
        engine.channel_pressure(3, 0.6);
        engine.channel_timbre(3, 0.9);
        engine.note_on_channel(60, 0.8, 3, 300);
        let index = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(3))
            .unwrap();
        assert!((engine.voice_note_bend(index) - 0.5).abs() < 1e-6);
        for _ in 0..4 {
            render_block(&mut engine, 512);
        }
        assert!(engine.voice_aftertouch(index) > 0.5);
        assert!((engine.voice_timbre(index) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn note_ids_allow_overlapping_notes_on_the_same_channel() {
        let (mut engine, _shared) = engine();
        engine.note_on_channel(60, 0.8, 1, 100);
        engine.note_on_channel(60, 0.8, 1, 101);
        assert_eq!(engine.active_voice_count(), 2);
        engine.note_off_channel(60, 1, 100);
        // Let the first voice release while the second one is still held.
        for _ in 0..64 {
            render_block(&mut engine, 1024);
        }
        assert_eq!(engine.active_voice_count(), 1);
        engine.note_off_channel(60, 1, 101);
        for _ in 0..64 {
            render_block(&mut engine, 1024);
        }
        assert_eq!(engine.active_voice_count(), 0);
    }

    #[test]
    fn poly_pressure_with_note_id_targets_one_voice() {
        let (mut engine, _shared) = engine();
        engine.note_on_channel(60, 0.8, 1, 100);
        engine.note_on_channel(60, 0.8, 1, 101);
        engine.poly_pressure_channel(60, 1.0, 1, 100);
        for _ in 0..4 {
            render_block(&mut engine, 512);
        }
        let pressures: Vec<f32> = (0..8)
            .filter(|&i| engine.voice_channel(i) == Some(1))
            .map(|i| engine.voice_aftertouch(i))
            .collect();
        assert!(pressures.iter().any(|p| *p > 0.5));
        assert!(pressures.iter().any(|p| *p < 0.5));
    }

    #[test]
    fn mpe_poly_tuning_shifts_only_the_targeted_note() {
        let (mut engine, _shared) = engine();
        engine.note_on_channel(60, 0.8, 1, 100);
        engine.note_on_channel(64, 0.8, 2, 200);
        engine.poly_tuning(60, 12.0, 1, 100);
        let tuned = (0..8)
            .find(|&i| engine.voice_channel(i) == Some(1))
            .map(|i| engine.voices[i].note_tuning())
            .unwrap();
        assert!((tuned - 12.0).abs() < 1e-6);
    }

    // -----------------------------------------------------------------------
    // Oversampling, stability and audio regression
    // -----------------------------------------------------------------------

    #[test]
    fn oversampling_factors_are_valid_and_latency_is_reported() {
        let (mut engine, _shared) = engine();
        for (factor, expected_latency) in [(1, 0), (2, 50), (4, 50)] {
            let params = SynthParams {
                oversample: factor,
                ..SynthParams::default()
            };
            engine.set_params(params);
            assert_eq!(engine.oversample_factor(), factor as usize);
            assert_eq!(engine.latency_samples(), expected_latency);
        }
        // Invalid factor 3 falls back to 4x.
        engine.set_params(SynthParams {
            oversample: 3,
            ..SynthParams::default()
        });
        assert_eq!(engine.oversample_factor(), 4);
    }

    #[test]
    fn all_oversampling_modes_render_audio() {
        for factor in [1, 2, 4] {
            let (mut engine, _shared) = engine();
            engine.set_params(steady_patch(factor));
            for note in [48, 52, 55, 59, 60, 64, 67, 71] {
                engine.note_on(note, 0.9);
            }
            let mut peak = 0.0_f32;
            for _ in 0..32 {
                let (left, right) = render_block(&mut engine, 512);
                for sample in left.iter().chain(right.iter()) {
                    assert!(sample.is_finite(), "non-finite sample at {factor}x");
                    peak = peak.max(sample.abs());
                }
            }
            assert!(peak > 0.001, "{factor}x rendered silence");
            assert!(peak < 2.0, "{factor}x peaked too hot: {peak}");
        }
    }

    #[test]
    fn extreme_parameters_do_not_produce_nan_or_inf() {
        let (mut engine, _shared) = engine();
        let mut params = steady_patch(4);
        params.layers[0].lpf_res = 0.98;
        params.layers[0].hpf_res = 0.98;
        params.layers[0].filter_drive = 1.0;
        params.layers[0].lpf_cutoff = 18_000.0;
        params.layers[0].noise_level = 1.0;
        params.layers[0].ring_level = 1.0;
        params.layers[0].vco[0].level = 1.0;
        params.layers[0].vco[1].level = 1.0;
        params.ribbon = 12.0;
        engine.set_params(params);
        for note in [24, 36, 48, 60, 72, 84, 96, 108] {
            engine.note_on(note, 1.0);
        }
        for _ in 0..200 {
            let (left, right) = render_block(&mut engine, 512);
            for sample in left.iter().chain(right.iter()) {
                assert!(sample.is_finite(), "non-finite sample");
                assert!(sample.abs() < 36.0, "runaway output {sample}");
            }
        }
    }

    #[test]
    fn silence_flushes_to_zero_and_no_denormals() {
        let (mut engine, _shared) = engine();
        engine.set_params(steady_patch(2));
        engine.note_on(60, 1.0);
        for _ in 0..16 {
            render_block(&mut engine, 512);
        }
        engine.note_off(60);
        for _ in 0..256 {
            render_block(&mut engine, 512);
        }
        let (left, right) = render_block(&mut engine, 512);
        for sample in left.iter().chain(right.iter()) {
            assert_eq!(*sample, 0.0, "denormal/silence leak: {sample}");
        }
    }

    #[test]
    fn default_patch_audio_regression_metrics() {
        let (mut engine, _shared) = engine();
        engine.set_params(SynthParams::default());
        engine.note_on(60, 0.9);
        let mut peak = 0.0_f32;
        let mut sum_sq = 0.0_f64;
        let mut count = 0usize;
        let mut crossings = 0usize;
        let mut previous = 0.0_f32;
        for _ in 0..94 {
            let (left, _) = render_block(&mut engine, 512);
            for &sample in &left {
                peak = peak.max(sample.abs());
                sum_sq += (sample as f64) * (sample as f64);
                count += 1;
                if previous < 0.0 && sample >= 0.0 {
                    crossings += 1;
                }
                previous = sample;
            }
        }
        let rms = (sum_sq / count as f64).sqrt();
        assert!((0.02..0.95).contains(&peak), "peak regression: {peak}");
        assert!((0.005..0.5).contains(&rms), "rms regression: {rms}");
        assert!(
            (50..8_000).contains(&crossings),
            "zero-crossing regression: {crossings}"
        );
    }

    #[test]
    fn oversampling_reduces_alias_energy() {
        fn residual_ratio(samples: &[f32], fundamental: f32, sample_rate: f32) -> f32 {
            // Hann-windowed spectral estimate. Harmonic bands are excluded;
            // everything else is alias + noise energy. This is robust to the
            // slow per-voice analog drift, unlike a fixed-frequency projection.
            let n = samples.len();
            let windowed: Vec<f32> = samples
                .iter()
                .enumerate()
                .map(|(i, &sample)| {
                    let w = 0.5 - 0.5 * (core::f32::consts::TAU * i as f32 / (n - 1) as f32).cos();
                    sample * w
                })
                .collect();
            let max_harmonic = ((sample_rate * 0.45) / fundamental).floor() as usize;
            let guard_hz = 40.0_f32;
            let mut total = 0.0_f64;
            let mut harmonic = 0.0_f64;
            for bin in 1..n / 2 {
                let frequency = bin as f32 * sample_rate / n as f32;
                let omega = core::f32::consts::TAU * frequency / sample_rate;
                let mut re = 0.0_f64;
                let mut im = 0.0_f64;
                for (index, &sample) in windowed.iter().enumerate() {
                    let phase = omega * index as f32;
                    re += sample as f64 * phase.cos() as f64;
                    im += sample as f64 * phase.sin() as f64;
                }
                let energy = re * re + im * im;
                total += energy;
                if (1..=max_harmonic)
                    .any(|k| (frequency - fundamental * k as f32).abs() <= guard_hz)
                {
                    harmonic += energy;
                }
            }
            if total <= 0.0 {
                0.0
            } else {
                ((total - harmonic) / total).max(0.0) as f32
            }
        }

        fn render_saw(factor: i32) -> Vec<f32> {
            let (mut engine, _shared) = engine();
            let mut params = steady_patch(factor);
            params.layers[0].vco[0] = OscParams {
                on: true,
                wave: crate::dsp::oscillator::Waveform::Saw,
                tune: 0.0,
                fine: 0.0,
                pulse_width: 0.5,
                level: 1.0,
            };
            params.layers[0].vco[1].on = false;
            params.layers[0].sub_level = 0.0;
            params.layers[0].noise_level = 0.0;
            params.layers[0].ring_level = 0.0;
            params.layers[0].lpf_cutoff = 18_000.0;
            params.layers[0].lpf_res = 0.0;
            params.layers[0].filter_drive = 0.0;
            params.layers[0].hpf_res = 0.0;
            engine.set_params(params);
            engine.note_on(108, 1.0);
            let mut output = Vec::with_capacity(96_000);
            for _ in 0..(96_000 / 512) {
                let (left, _) = render_block(&mut engine, 512);
                output.extend_from_slice(&left);
            }
            output
        }

        let fundamental = midi_to_hz(108.0);
        let start = 24_000;
        let end = start + 8_192;
        let one = render_saw(1);
        let four = render_saw(4);
        let ratio_1x = residual_ratio(&one[start..end], fundamental, 48_000.0);
        let ratio_4x = residual_ratio(&four[start..end], fundamental, 48_000.0);
        println!("alias residual: 1x {ratio_1x:.6}, 4x {ratio_4x:.6}");
        assert!(
            ratio_4x < ratio_1x,
            "4x alias residual {ratio_4x} should be below 1x {ratio_1x}"
        );
        assert!(ratio_4x < 0.35, "4x alias residual is too high: {ratio_4x}");
    }

    // -----------------------------------------------------------------------
    // Arpeggiator
    // -----------------------------------------------------------------------

    fn arp_patch(arp: ArpParams) -> SynthParams {
        let mut params = steady_patch(2);
        params.arp = arp;
        params
    }

    fn enabled_arp(rate: ArpRate) -> ArpParams {
        ArpParams {
            on: true,
            rate,
            gate: 0.5,
            ..ArpParams::default()
        }
    }

    #[test]
    fn arp_off_keeps_the_direct_note_path_unchanged() {
        let (mut engine, _shared) = engine();
        engine.set_params(steady_patch(2));
        engine.play_note_on(60, 0.8, 0, 100);
        assert_eq!(engine.active_voice_count(), 1);
        assert!(!engine.arp_has_pending());
        engine.play_note_off(60, 0, 100);
        for _ in 0..64 {
            render_block(&mut engine, 1024);
        }
        assert_eq!(engine.active_voice_count(), 0);
    }

    #[test]
    fn arp_enabled_plays_steps_and_keeps_pending_while_held() {
        let (mut engine, _shared) = engine();
        engine.set_params(arp_patch(enabled_arp(ArpRate::Eighth)));
        engine.note_on_channel(60, 0.8, 3, 300);
        assert_eq!(
            engine.active_voice_count(),
            0,
            "held note must not sound directly"
        );
        assert!(engine.arp_has_pending());

        render_block(&mut engine, 1);
        assert_eq!(engine.active_voice_count(), 1);
        render_block(&mut engine, 36_000);
        assert_eq!(engine.arp_steps_emitted(), 4);
        assert_eq!(engine.arp_current_step().map(|s| s.note), Some(60));
        assert!(engine.arp_has_pending());
    }

    #[test]
    fn arp_note_off_releases_the_arp_and_leaves_no_stuck_notes() {
        let (mut engine, _shared) = engine();
        let mut params = arp_patch(enabled_arp(ArpRate::Eighth));
        params.layers[0].amp_env.release_ms = 20.0;
        engine.set_params(params);
        engine.play_note_on(60, 0.9, 0, 100);
        render_block(&mut engine, 2_000);
        assert!(engine.arp_current_step().is_some());

        engine.play_note_off(60, 0, 100);
        assert!(!engine.arp_has_pending());
        assert!(engine.arp_current_step().is_none());
        for _ in 0..8 {
            render_block(&mut engine, 1024);
        }
        assert_eq!(engine.active_voice_count(), 0, "stuck arp note");
    }

    #[test]
    fn disabling_the_arp_releases_the_step_and_returns_to_direct_play() {
        let (mut engine, _shared) = engine();
        let mut params = arp_patch(enabled_arp(ArpRate::Eighth));
        params.layers[0].amp_env.release_ms = 20.0;
        engine.set_params(params);
        engine.play_note_on(60, 0.9, 0, 100);
        render_block(&mut engine, 2_000);
        assert!(engine.arp_current_step().is_some());

        let mut direct = arp_patch(ArpParams::default());
        direct.layers[0].amp_env.release_ms = 20.0;
        engine.set_params(direct);
        assert!(!engine.arp_is_enabled());
        assert!(!engine.arp_has_pending());
        assert!(engine.arp_current_step().is_none());
        for _ in 0..8 {
            render_block(&mut engine, 1024);
        }
        assert_eq!(engine.active_voice_count(), 0, "step was not released");

        engine.play_note_on(64, 0.8, 0, 101);
        assert_eq!(engine.active_voice_count(), 1);
        engine.play_note_off(64, 0, 101);
    }

    #[test]
    fn all_sound_off_clears_arp_state() {
        let (mut engine, _shared) = engine();
        engine.set_params(arp_patch(enabled_arp(ArpRate::Sixteenth)));
        engine.play_note_on(60, 0.9, 0, 100);
        render_block(&mut engine, 3_000);
        assert!(engine.arp_current_step().is_some());

        engine.all_sound_off();
        assert!(!engine.arp_has_pending());
        assert!(engine.arp_current_step().is_none());
        assert_eq!(engine.active_voice_count(), 0);
        render_block(&mut engine, 4_000);
        assert_eq!(engine.active_voice_count(), 0);
        assert_eq!(engine.arp_steps_emitted(), 0);
    }

    #[test]
    fn arp_octave_steps_preserve_mpe_channel_note_id_bend_and_pressure() {
        let (mut engine, _shared) = engine();
        engine.set_params(arp_patch(ArpParams {
            octaves: 2,
            ..enabled_arp(ArpRate::Sixteenth)
        }));
        engine.channel_pitch_bend(3, 0.75); // +0.5 normalized bend
        engine.channel_pressure(3, 0.8);
        engine.channel_timbre(3, 0.9);
        engine.play_note_on(60, 0.8, 3, 300);

        render_block(&mut engine, 1);
        let first = engine.arp_current_step().expect("first step");
        assert_eq!(first.note, 60);
        assert_eq!(first.channel, 3);
        assert_eq!(first.note_id, 300);

        // Second step is the same key one octave up; MPE identity must follow.
        render_block(&mut engine, 6_001);
        let second = engine.arp_current_step().expect("second step");
        assert_eq!(second.note, 72);
        assert_eq!(second.channel, 3);
        assert_eq!(second.note_id, 300);

        let voice = engine
            .voices
            .iter()
            .find(|voice| voice.is_active() && !voice.is_released() && voice.channel == 3)
            .expect("sounding MPE step");
        assert_eq!(voice.sounding_note, 72);
        assert_eq!(voice.note_id, 300);
        assert!((voice.note_bend() - 0.5).abs() < 1e-6);
        assert!((voice.timbre() - 0.9).abs() < 1e-6);

        // Let the pressure smoother settle while the step is still gated.
        render_block(&mut engine, 1_500);
        let pressure = engine
            .voices
            .iter()
            .find(|voice| voice.is_active() && !voice.is_released() && voice.channel == 3)
            .map(|voice| voice.aftertouch())
            .expect("step still sounding");
        assert!(pressure > 0.5, "MPE pressure lost: {pressure}");
    }

    #[test]
    fn arp_retriggers_keep_per_note_mpe_expression() {
        let (mut engine, _shared) = engine();
        let mut params = arp_patch(enabled_arp(ArpRate::Sixteenth));
        params.layers[0].amp_env.release_ms = 10.0;
        engine.set_params(params);
        engine.play_note_on(60, 0.8, 3, 300);
        render_block(&mut engine, 1);

        // Per-note expression arrives while the first step sounds.
        engine.poly_pressure_channel(60, 0.9, 3, 300);
        engine.poly_tuning(60, 2.5, 3, 300);
        engine.poly_timbre(60, 0.2, 3, 300);
        engine.channel_pressure(3, 0.3);

        // The first voice is fully gone by the next step; the expression must
        // still follow the original (channel, note ID).
        render_block(&mut engine, 6_001);
        assert_eq!(engine.arp_current_step().map(|s| s.note), Some(60));
        render_block(&mut engine, 1_000);
        let voice = engine
            .voices
            .iter()
            .find(|voice| {
                voice.is_active()
                    && !voice.is_released()
                    && voice.channel == 3
                    && voice.note_id == 300
            })
            .expect("retriggered arp step");
        assert!(
            voice.aftertouch() > 0.5,
            "per-note pressure lost: {}",
            voice.aftertouch()
        );
        assert!((voice.note_tuning() - 2.5).abs() < 1e-6);
        assert!((voice.timbre() - 0.2).abs() < 1e-6);
    }

    #[test]
    fn arp_cpu_profile_is_realtime() {
        let (mut engine, _shared) = engine();
        engine.set_params(arp_patch(enabled_arp(ArpRate::ThirtySecond)));
        for note in [48, 52, 55, 60] {
            engine.play_note_on(note, 0.9, 0, note as i32);
        }
        let started = Instant::now();
        for _ in 0..(48_000 / 512) {
            render_block(&mut engine, 512);
        }
        let cpu = started.elapsed().as_secs_f32() * 100.0;
        println!("arp 4 notes @48k, 2x, 1/32: {cpu:.2}% of one core");
        assert!(cpu < 100.0, "arpeggiator is not realtime: {cpu:.2}%");
    }

    #[test]
    fn cpu_profile_eight_voices_at_48k() {
        for factor in [1, 2, 4] {
            let (mut engine, _shared) = engine();
            engine.set_params(steady_patch(factor));
            for note in [48, 52, 55, 59, 60, 64, 67, 71] {
                engine.note_on(note, 0.9);
            }
            let frames = 48_000usize;
            let started = Instant::now();
            let mut rendered = 0;
            while rendered < frames {
                let block = (frames - rendered).min(512);
                render_block(&mut engine, block);
                rendered += block;
            }
            let elapsed = started.elapsed().as_secs_f32();
            let cpu = elapsed * 100.0;
            println!("8 voices @48k, {factor}x: {cpu:.2}% of one core");
            assert!(cpu < 100.0, "{factor}x is not realtime: {cpu:.2}%");
        }
    }

    #[test]
    fn cpu_profile_eight_voices_with_reverb_at_48k() {
        let (mut engine, _shared) = engine();
        engine.set_params(steady_patch(2));
        engine.set_reverb_params(ReverbParams::default());
        for note in [48, 52, 55, 59, 60, 64, 67, 71] {
            engine.note_on(note, 0.9);
        }
        let started = Instant::now();
        for _ in 0..(48_000 / 512) {
            render_block(&mut engine, 512);
        }
        let cpu = started.elapsed().as_secs_f32() * 100.0;
        println!("8 voices + reverb @48k, 2x: {cpu:.2}% of one core");
        assert!(cpu < 100.0, "8 voices + reverb is not realtime: {cpu:.2}%");
    }

    #[test]
    fn reverb_tail_keeps_ringing_after_the_voices_release() {
        let (mut engine, _shared) = engine();
        let mut params = steady_patch(2);
        params.layers[0].amp_env.release_ms = 10.0;
        engine.set_params(params);
        engine.set_reverb_params(ReverbParams::default());

        engine.note_on(60, 0.9);
        for _ in 0..8 {
            render_block(&mut engine, 512);
        }
        engine.note_off(60);
        for _ in 0..8 {
            render_block(&mut engine, 512);
        }
        assert_eq!(engine.active_voice_count(), 0, "voice did not release");
        assert!(
            engine.reverb_is_active(),
            "reverb tail should keep the engine alive"
        );

        let mut tail_peak = 0.0_f32;
        for _ in 0..8 {
            let (left, right) = render_block(&mut engine, 512);
            tail_peak = tail_peak
                .max(left.iter().fold(0.0_f32, |peak, s| peak.max(s.abs())))
                .max(right.iter().fold(0.0_f32, |peak, s| peak.max(s.abs())));
            for sample in left.iter().chain(right.iter()) {
                assert!(sample.is_finite());
            }
        }
        assert!(tail_peak > 1e-4, "reverb tail is silent: {tail_peak}");
    }

    // -----------------------------------------------------------------------
    // Unison, stereo chain and Atomic Brass stress
    // -----------------------------------------------------------------------

    #[test]
    fn unison_still_uses_eight_physical_voices() {
        let (mut engine, _shared) = engine();
        let params = SynthParams {
            unison_voices: 5,
            unison_detune: 30.0,
            unison_spread: 0.8,
            unison_phase: 0.7,
            ..steady_patch(2)
        };
        engine.set_params(params);
        for note in 60..68 {
            engine.note_on(note, 0.8);
        }
        assert_eq!(engine.active_voice_count(), 8);
        for index in 0..8 {
            assert_eq!(engine.voices[index].unison_count(), 5);
        }
        engine.note_on(68, 0.8);
        assert_eq!(engine.active_voice_count(), 8);
        let notes: Vec<u8> = (0..8).filter_map(|i| engine.voice_note(i)).collect();
        assert!(
            !notes.contains(&60),
            "oldest unison note not stolen: {notes:?}"
        );
    }

    #[test]
    fn stereo_width_collapses_and_expands_the_unison_field() {
        let mono_params = SynthParams {
            unison_voices: 5,
            unison_detune: 35.0,
            unison_spread: 1.0,
            stereo_width: 0.0,
            chorus_mix: 0.0,
            tremolo_depth: 0.0,
            brilliance: 0.0,
            master_gain: 1.0,
            ..SynthParams::default()
        };
        let (mut mono_engine, _shared) = engine();
        mono_engine.set_params(mono_params);
        mono_engine.note_on(60, 0.9);
        let mut max_difference = 0.0_f32;
        for _ in 0..8 {
            let (left, right) = render_block(&mut mono_engine, 512);
            for (l, r) in left.iter().zip(right.iter()) {
                max_difference = max_difference.max((l - r).abs());
            }
        }
        assert!(
            max_difference < 1e-6,
            "width 0 leaked side: {max_difference}"
        );

        let wide_params = SynthParams {
            stereo_width: 2.0,
            ..mono_params
        };
        let (mut wide_engine, _shared) = engine();
        wide_engine.set_params(wide_params);
        wide_engine.note_on(60, 0.9);
        let mut side_energy = 0.0_f32;
        for _ in 0..8 {
            let (left, right) = render_block(&mut wide_engine, 512);
            for (l, r) in left.iter().zip(right.iter()) {
                side_energy += ((l - r) * 0.5).powi(2);
            }
        }
        assert!(
            side_energy > 1e-6,
            "width 2 produced no side: {side_energy}"
        );
    }

    #[test]
    fn atomic_brass_extremes_stay_finite() {
        let mut params = steady_patch(2);
        params.unison_voices = 5;
        params.unison_detune = 50.0;
        params.unison_spread = 1.0;
        params.unison_phase = 1.0;
        params.lpf_slope = 24;
        params.lfo_pitch_depth = 1.0;
        params.lfo_filter_depth = 1.0;
        params.lfo_shape = crate::dsp::lfo::LfoShape::Random;
        params.random_pitch = 1.0;
        params.random_filter = 1.0;
        params.slow_mod_depth = 1.0;
        params.attack_variation = 1.0;
        params.pitch_drift = 1.0;
        params.velocity_brightness = 1.0;
        params.sat_amount = 1.0;
        params.dist_amount = 1.0;
        params.eq_low_db = 12.0;
        params.eq_mid_db = 12.0;
        params.eq_high_db = 12.0;
        params.stereo_width = 2.0;
        params.layers[0].lpf_res = 0.98;
        params.layers[0].hpf_res = 0.98;
        params.layers[0].filter_drive = 1.0;
        params.layers[0].noise_level = 1.0;
        params.layers[0].ring_level = 1.0;
        let (mut engine, _shared) = engine();
        engine.set_params(params);
        for note in [48, 52, 55, 59, 60, 64, 67, 71] {
            engine.note_on(note, 1.0);
        }
        for _ in 0..64 {
            let (left, right) = render_block(&mut engine, 512);
            for sample in left.iter().chain(right.iter()) {
                assert!(sample.is_finite(), "non-finite Atomic Brass sample");
                assert!(sample.abs() < 64.0, "runaway Atomic Brass sample {sample}");
            }
        }
    }

    #[test]
    fn cpu_profile_atomic_brass_unison_five_at_2x() {
        let mut params = steady_patch(2);
        params.unison_voices = 5;
        params.unison_detune = 38.0;
        params.unison_spread = 0.9;
        params.unison_phase = 0.8;
        params.lpf_slope = 24;
        params.lfo_pitch_depth = 0.25;
        params.lfo_filter_depth = 0.4;
        params.random_pitch = 0.25;
        params.random_filter = 0.35;
        params.slow_mod_depth = 0.2;
        params.pitch_drift = 0.6;
        params.sat_amount = 0.35;
        params.dist_amount = 0.15;
        params.eq_low_db = 3.0;
        params.eq_mid_db = -2.0;
        params.eq_high_db = 4.0;
        params.stereo_width = 1.4;
        let (mut engine, _shared) = engine();
        engine.set_params(params);
        for note in [48, 52, 55, 59, 60, 64, 67, 71] {
            engine.note_on(note, 0.9);
        }
        let frames = 48_000usize;
        let started = Instant::now();
        let mut rendered = 0;
        while rendered < frames {
            let block = (frames - rendered).min(512);
            let (left, right) = render_block(&mut engine, block);
            for sample in left.iter().chain(right.iter()) {
                assert!(sample.is_finite());
            }
            rendered += block;
        }
        let cpu = started.elapsed().as_secs_f32() * 100.0;
        println!("Atomic Brass: 8 notes x 5 unison @48k, 2x, 24 dB: {cpu:.2}% of one core");
        assert!(cpu < 100.0, "Atomic Brass is not realtime: {cpu:.2}%");
    }
}
