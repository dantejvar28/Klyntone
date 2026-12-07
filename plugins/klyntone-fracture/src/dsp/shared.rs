//! Lock-free UI ↔ audio telemetry and the audition command ring.
//!
//! Everything here is a fixed-size array of atomics. The audio thread only
//! stores relaxed values (or release/acquire for the ring) and never waits for
//! the editor; the editor never blocks the audio thread and never allocates on
//! behalf of it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::dsp::MAX_VOICES;

/// Fixed audition/preset ring capacity. A power of two keeps the modulo cheap.
pub const COMMAND_RING_CAPACITY: usize = 64;
const CMD_EMPTY: u64 = u64::MAX;

const CMD_NOTE_ON: u64 = 0;
const CMD_NOTE_OFF: u64 = 1;
const CMD_ALL_NOTES_OFF: u64 = 2;
const CMD_PITCH_BEND: u64 = 3;
const CMD_MOD_WHEEL: u64 = 4;
const CMD_PANIC: u64 = 5;

/// Command sent from the editor or a standalone harness to the audio thread.
///
/// Musical parameters never travel through this ring; they use the host
/// `ParamSetter` → `FractureParamsNicePlug` → `snapshot()` path. The ring is
/// only for auditioning notes, panic and the two performance controls that do
/// not exist as host parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiCommand {
    /// Audition note-on. Velocity is MIDI `0..127`.
    NoteOn {
        /// MIDI note number.
        note: u8,
        /// MIDI velocity.
        velocity: u8,
    },
    /// Audition note-off.
    NoteOff {
        /// MIDI note number.
        note: u8,
    },
    /// Release every held note.
    AllNotesOff,
    /// Pitch bend normalized to `0..1` with `0.5` as center.
    PitchBend {
        /// Normalized bend value.
        value: f32,
    },
    /// Mod wheel in `0..1`.
    ModWheel {
        /// Mod wheel value.
        value: f32,
    },
    /// Immediate silence and effect reset.
    Panic,
}

impl UiCommand {
    fn encode(self) -> u64 {
        match self {
            UiCommand::NoteOn { note, velocity } => {
                (note as u64) << 16 | (velocity as u64) << 8 | CMD_NOTE_ON
            }
            UiCommand::NoteOff { note } => (note as u64) << 16 | CMD_NOTE_OFF,
            UiCommand::AllNotesOff => CMD_ALL_NOTES_OFF,
            UiCommand::PitchBend { value } => ((f32_bits(value) as u64) << 8) | CMD_PITCH_BEND,
            UiCommand::ModWheel { value } => ((f32_bits(value) as u64) << 8) | CMD_MOD_WHEEL,
            UiCommand::Panic => CMD_PANIC,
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
            CMD_PANIC => Some(UiCommand::Panic),
            _ => None,
        }
    }
}

/// Encodes an `f32` payload without allocating. Non-finite values are clamped
/// to a neutral value so a UI bug cannot inject NaN into a command.
#[inline]
fn f32_bits(value: f32) -> u32 {
    if value.is_finite() {
        value.to_bits()
    } else {
        0
    }
}

/// Single-producer/single-consumer ring of fixed atomic slots.
///
/// `push` is called from the UI thread, `pop` from the audio thread. When the
/// ring is full the command is dropped; the audio thread is never blocked.
#[derive(Debug)]
pub struct CommandRing {
    slots: [AtomicU64; COMMAND_RING_CAPACITY],
    head: AtomicUsize,
    tail: AtomicUsize,
    dropped: AtomicU32,
}

impl CommandRing {
    /// Creates an empty ring.
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| AtomicU64::new(CMD_EMPTY)),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            dropped: AtomicU32::new(0),
        }
    }

    /// Enqueues a command. Returns `false` when the ring is full.
    pub fn push(&self, command: UiCommand) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= COMMAND_RING_CAPACITY {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        self.slots[head % COMMAND_RING_CAPACITY].store(command.encode(), Ordering::Release);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// Dequeues the oldest command, if any.
    pub fn pop(&self) -> Option<UiCommand> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return None;
        }
        let value = self.slots[tail % COMMAND_RING_CAPACITY].swap(CMD_EMPTY, Ordering::AcqRel);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        UiCommand::decode(value)
    }

    /// Number of queued commands.
    pub fn len(&self) -> usize {
        self.head
            .load(Ordering::Acquire)
            .wrapping_sub(self.tail.load(Ordering::Relaxed))
    }

    /// True when the ring is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Number of commands dropped because the ring was full.
    pub fn dropped(&self) -> u32 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Clears the ring and the drop counter. Called from `Engine::reset`.
    pub fn reset(&self) {
        self.tail
            .store(self.head.load(Ordering::Acquire), Ordering::Release);
        self.dropped.store(0, Ordering::Relaxed);
    }
}

impl Default for CommandRing {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared state read by the editor and written by the audio thread.
///
/// No mutex, no `Vec`, no strings: only atomics and fixed arrays.
#[derive(Debug)]
pub struct SharedState {
    /// Number of active voices.
    pub active_voices: AtomicU32,
    /// MIDI note + 1 for each voice slot, `0` when free.
    pub voice_notes: [AtomicU32; MAX_VOICES],
    /// Pressure bits for each voice slot.
    pub voice_pressure: [AtomicU32; MAX_VOICES],
    /// Engine mask for each voice slot (`bit 0` DF, `1` CR, `2` CA, `3` PT).
    pub voice_mask: [AtomicU32; MAX_VOICES],
    /// Left peak as `f32::to_bits`.
    pub peak_left: AtomicU32,
    /// Right peak as `f32::to_bits`.
    pub peak_right: AtomicU32,
    /// Smoothed CPU percentage as `f32::to_bits`.
    pub cpu_percent: AtomicU32,
    /// Whether the Temporal Collapse freeze is currently engaged.
    pub freeze_active: AtomicBool,
    /// Last host tempo in BPM as `f32::to_bits`.
    pub tempo_bpm: AtomicU32,
    /// Number of NaN/Inf recovery events.
    pub nan_events: AtomicU32,
    /// Number of MIDI events dropped because a block exceeded `MAX_EVENTS`.
    pub dropped_events: AtomicU32,
    /// Monotonic preset-load epoch. The engine resets voices/effects when it
    /// changes, so a state load cannot mix old and new preset tails.
    pub preset_epoch: AtomicU32,
    /// Saw Tear start rate in Hz as `f32::to_bits`.
    pub tear_start_hz: AtomicU32,
    /// Saw Tear end rate in Hz as `f32::to_bits`.
    pub tear_end_hz: AtomicU32,
    /// Saw Tear deceleration duration in seconds as `f32::to_bits`.
    pub tear_duration_s: AtomicU32,
    /// Saw Tear instantaneous rate in Hz as `f32::to_bits`.
    pub tear_rate_hz: AtomicU32,
    /// Saw Tear cut phase in `0..1` as `f32::to_bits`.
    pub tear_phase: AtomicU32,
    /// Saw Tear cut depth in `0..1` as `f32::to_bits`.
    pub tear_depth: AtomicU32,
    /// Number of voices currently running the Saw Tear.
    pub tear_voice_count: AtomicU32,
    /// UI → audio audition/panic ring.
    ring: CommandRing,
}

impl SharedState {
    /// Creates zeroed telemetry.
    pub fn new() -> Self {
        Self {
            active_voices: AtomicU32::new(0),
            voice_notes: std::array::from_fn(|_| AtomicU32::new(0)),
            voice_pressure: std::array::from_fn(|_| AtomicU32::new(0)),
            voice_mask: std::array::from_fn(|_| AtomicU32::new(0)),
            peak_left: AtomicU32::new(0),
            peak_right: AtomicU32::new(0),
            cpu_percent: AtomicU32::new(0),
            freeze_active: AtomicBool::new(false),
            tempo_bpm: AtomicU32::new(f32::to_bits(120.0)),
            nan_events: AtomicU32::new(0),
            dropped_events: AtomicU32::new(0),
            preset_epoch: AtomicU32::new(0),
            tear_start_hz: AtomicU32::new(0),
            tear_end_hz: AtomicU32::new(0),
            tear_duration_s: AtomicU32::new(0),
            tear_rate_hz: AtomicU32::new(0),
            tear_phase: AtomicU32::new(0),
            tear_depth: AtomicU32::new(0),
            tear_voice_count: AtomicU32::new(0),
            ring: CommandRing::new(),
        }
    }

    /// Enqueues an audition or panic command. Never blocks.
    pub fn send(&self, command: UiCommand) -> bool {
        self.ring.push(command)
    }

    /// Dequeues the oldest command. Called by the audio thread.
    pub fn pop_command(&self) -> Option<UiCommand> {
        self.ring.pop()
    }

    /// Number of queued UI commands.
    pub fn queued_commands(&self) -> usize {
        self.ring.len()
    }

    /// Number of commands dropped because the ring was full.
    pub fn dropped_commands(&self) -> u32 {
        self.ring.dropped()
    }

    /// Stores the smoothed CPU percentage.
    pub fn set_cpu(&self, percent: f32) {
        let value = if percent.is_finite() {
            percent.clamp(0.0, 1_000.0)
        } else {
            0.0
        };
        self.cpu_percent.store(value.to_bits(), Ordering::Relaxed);
    }

    /// Reads the smoothed CPU percentage.
    pub fn cpu(&self) -> f32 {
        f32::from_bits(self.cpu_percent.load(Ordering::Relaxed))
    }

    /// Stores the stereo peak meters as linear amplitudes.
    pub fn set_peaks(&self, left: f32, right: f32) {
        self.peak_left
            .store(sanitize_peak(left).to_bits(), Ordering::Relaxed);
        self.peak_right
            .store(sanitize_peak(right).to_bits(), Ordering::Relaxed);
    }

    /// Reads the stereo peak meters as linear amplitudes.
    pub fn peaks(&self) -> (f32, f32) {
        (
            f32::from_bits(self.peak_left.load(Ordering::Relaxed)),
            f32::from_bits(self.peak_right.load(Ordering::Relaxed)),
        )
    }

    /// Stores the active voice count.
    pub fn set_active_voices(&self, count: usize) {
        self.active_voices
            .store(count.min(MAX_VOICES) as u32, Ordering::Relaxed);
    }

    /// Reads the active voice count.
    pub fn active_voice_count(&self) -> usize {
        self.active_voices.load(Ordering::Relaxed) as usize
    }

    /// Publishes one voice slot. `note` is stored as `note + 1` so `0` means
    /// free. `mask` is the active-engine bit mask.
    pub fn publish_voice(&self, index: usize, note: u8, pressure: f32, mask: u32) {
        if index >= MAX_VOICES {
            return;
        }
        self.voice_notes[index].store(note as u32 + 1, Ordering::Relaxed);
        self.voice_pressure[index].store(sanitize_unit(pressure).to_bits(), Ordering::Relaxed);
        self.voice_mask[index].store(mask, Ordering::Relaxed);
    }

    /// Clears one voice slot.
    pub fn clear_voice(&self, index: usize) {
        if index >= MAX_VOICES {
            return;
        }
        self.voice_notes[index].store(0, Ordering::Relaxed);
        self.voice_pressure[index].store(0, Ordering::Relaxed);
        self.voice_mask[index].store(0, Ordering::Relaxed);
    }

    /// MIDI note for a slot, or `None` when the slot is free.
    pub fn voice_note(&self, index: usize) -> Option<u8> {
        let value = self.voice_notes.get(index)?.load(Ordering::Relaxed);
        if value == 0 {
            None
        } else {
            Some((value - 1) as u8)
        }
    }

    /// Per-note pressure for a slot.
    pub fn voice_pressure(&self, index: usize) -> f32 {
        self.voice_pressure
            .get(index)
            .map(|value| f32::from_bits(value.load(Ordering::Relaxed)))
            .unwrap_or(0.0)
    }

    /// Engine mask for a slot.
    pub fn voice_mask(&self, index: usize) -> u32 {
        self.voice_mask
            .get(index)
            .map(|value| value.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Sets the freeze indicator.
    pub fn set_freeze_active(&self, active: bool) {
        self.freeze_active.store(active, Ordering::Relaxed);
    }

    /// Reads the freeze indicator.
    pub fn freeze_active(&self) -> bool {
        self.freeze_active.load(Ordering::Relaxed)
    }

    /// Stores the host tempo for the UI.
    pub fn set_tempo(&self, bpm: f32) {
        let bpm = if bpm.is_finite() && bpm > 0.0 {
            bpm.clamp(1.0, 1_000.0)
        } else {
            120.0
        };
        self.tempo_bpm.store(bpm.to_bits(), Ordering::Relaxed);
    }

    /// Reads the last host tempo.
    pub fn tempo(&self) -> f32 {
        f32::from_bits(self.tempo_bpm.load(Ordering::Relaxed))
    }

    /// Increments the NaN/Inf recovery counter.
    pub fn note_nan_event(&self) {
        self.nan_events.fetch_add(1, Ordering::Relaxed);
    }

    /// Increments the dropped-event counter.
    pub fn note_dropped_events(&self, count: usize) {
        if count > 0 {
            self.dropped_events
                .fetch_add(count.min(u32::MAX as usize) as u32, Ordering::Relaxed);
        }
    }

    /// Number of dropped MIDI events.
    pub fn dropped_events(&self) -> u32 {
        self.dropped_events.load(Ordering::Relaxed)
    }

    /// Returns the current preset-load epoch.
    pub fn preset_epoch(&self) -> u32 {
        self.preset_epoch.load(Ordering::Acquire)
    }

    /// Sets the preset-load epoch. The engine applies the deterministic reset
    /// at the start of the next block.
    pub fn set_preset_epoch(&self, epoch: u32) {
        self.preset_epoch.store(epoch, Ordering::Release);
    }

    /// Increments the preset-load epoch and returns the new value.
    pub fn bump_preset_epoch(&self) -> u32 {
        self.preset_epoch
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
    }

    /// Stores the Saw Tear start rate.
    pub fn set_tear_start_hz(&self, value: f32) {
        self.tear_start_hz.store(
            sanitize_range(value, 0.0, 200.0).to_bits(),
            Ordering::Relaxed,
        );
    }

    /// Reads the Saw Tear start rate.
    pub fn tear_start_hz(&self) -> f32 {
        f32::from_bits(self.tear_start_hz.load(Ordering::Relaxed))
    }

    /// Stores the Saw Tear end rate.
    pub fn set_tear_end_hz(&self, value: f32) {
        self.tear_end_hz.store(
            sanitize_range(value, 0.0, 200.0).to_bits(),
            Ordering::Relaxed,
        );
    }

    /// Reads the Saw Tear end rate.
    pub fn tear_end_hz(&self) -> f32 {
        f32::from_bits(self.tear_end_hz.load(Ordering::Relaxed))
    }

    /// Stores the Saw Tear deceleration duration.
    pub fn set_tear_duration_s(&self, value: f32) {
        self.tear_duration_s.store(
            sanitize_range(value, 0.0, 60.0).to_bits(),
            Ordering::Relaxed,
        );
    }

    /// Reads the Saw Tear deceleration duration.
    pub fn tear_duration_s(&self) -> f32 {
        f32::from_bits(self.tear_duration_s.load(Ordering::Relaxed))
    }

    /// Stores the Saw Tear instantaneous rate.
    pub fn set_tear_rate_hz(&self, value: f32) {
        self.tear_rate_hz.store(
            sanitize_range(value, 0.0, 200.0).to_bits(),
            Ordering::Relaxed,
        );
    }

    /// Reads the Saw Tear instantaneous rate.
    pub fn tear_rate_hz(&self) -> f32 {
        f32::from_bits(self.tear_rate_hz.load(Ordering::Relaxed))
    }

    /// Stores the Saw Tear cut phase, clamped to `0..1`.
    pub fn set_tear_phase(&self, value: f32) {
        self.tear_phase
            .store(sanitize_range(value, 0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Reads the Saw Tear cut phase.
    pub fn tear_phase(&self) -> f32 {
        f32::from_bits(self.tear_phase.load(Ordering::Relaxed))
    }

    /// Stores the Saw Tear cut depth.
    pub fn set_tear_depth(&self, value: f32) {
        self.tear_depth
            .store(sanitize_range(value, 0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Reads the Saw Tear cut depth.
    pub fn tear_depth(&self) -> f32 {
        f32::from_bits(self.tear_depth.load(Ordering::Relaxed))
    }

    /// Stores the number of voices running the Saw Tear.
    pub fn set_tear_voice_count(&self, count: usize) {
        self.tear_voice_count
            .store(count.min(MAX_VOICES) as u32, Ordering::Relaxed);
    }

    /// Reads the number of voices running the Saw Tear.
    pub fn tear_voice_count(&self) -> usize {
        self.tear_voice_count.load(Ordering::Relaxed) as usize
    }

    /// Clears all telemetry. Called from `Engine::reset`.
    pub fn reset_telemetry(&self) {
        self.set_active_voices(0);
        for index in 0..MAX_VOICES {
            self.clear_voice(index);
        }
        self.set_peaks(0.0, 0.0);
        self.set_cpu(0.0);
        self.set_freeze_active(false);
        self.set_tempo(120.0);
        self.dropped_events.store(0, Ordering::Relaxed);
        self.set_tear_start_hz(0.0);
        self.set_tear_end_hz(0.0);
        self.set_tear_duration_s(0.0);
        self.set_tear_rate_hz(0.0);
        self.set_tear_phase(0.0);
        self.set_tear_depth(0.0);
        self.set_tear_voice_count(0);
        self.ring.reset();
    }
}

impl Default for SharedState {
    fn default() -> Self {
        Self::new()
    }
}

fn sanitize_peak(value: f32) -> f32 {
    if value.is_finite() {
        value.abs().clamp(0.0, 16.0)
    } else {
        0.0
    }
}

fn sanitize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_range(value: f32, minimum: f32, maximum: f32) -> f32 {
    if value.is_finite() {
        value.clamp(minimum, maximum)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_is_fifo_and_reports_full() {
        let ring = CommandRing::new();
        assert!(ring.is_empty());
        assert!(ring.push(UiCommand::NoteOn {
            note: 60,
            velocity: 100,
        }));
        assert!(ring.push(UiCommand::NoteOff { note: 60 }));
        assert_eq!(ring.len(), 2);
        assert_eq!(
            ring.pop(),
            Some(UiCommand::NoteOn {
                note: 60,
                velocity: 100
            })
        );
        assert_eq!(ring.pop(), Some(UiCommand::NoteOff { note: 60 }));
        assert_eq!(ring.pop(), None);

        for note in 0..COMMAND_RING_CAPACITY as u8 {
            assert!(ring.push(UiCommand::NoteOn { note, velocity: 1 }));
        }
        assert!(!ring.push(UiCommand::AllNotesOff));
        assert_eq!(ring.dropped(), 1);
    }

    #[test]
    fn pitch_bend_roundtrips_as_bits() {
        let ring = CommandRing::new();
        ring.push(UiCommand::PitchBend { value: 0.25 });
        assert_eq!(ring.pop(), Some(UiCommand::PitchBend { value: 0.25 }));
    }

    #[test]
    fn telemetry_bounds_and_voice_encoding() {
        let shared = SharedState::new();
        shared.set_peaks(f32::NAN, 3.0);
        let (left, right) = shared.peaks();
        assert_eq!(left, 0.0);
        assert_eq!(right, 3.0);
        shared.publish_voice(0, 61, 0.5, 0b101);
        assert_eq!(shared.voice_note(0), Some(61));
        assert_eq!(shared.voice_mask(0), 0b101);
        shared.clear_voice(0);
        assert_eq!(shared.voice_note(0), None);

        shared.set_tear_start_hz(19.0);
        shared.set_tear_end_hz(4.2);
        shared.set_tear_duration_s(f32::NAN);
        shared.set_tear_rate_hz(1_000.0);
        shared.set_tear_phase(0.25);
        shared.set_tear_depth(2.0);
        shared.set_tear_voice_count(99);
        assert_eq!(shared.tear_start_hz(), 19.0);
        assert_eq!(shared.tear_end_hz(), 4.2);
        assert_eq!(shared.tear_duration_s(), 0.0);
        assert_eq!(shared.tear_rate_hz(), 200.0);
        assert_eq!(shared.tear_phase(), 0.25);
        assert_eq!(shared.tear_depth(), 1.0);
        assert_eq!(shared.tear_voice_count(), MAX_VOICES);
        shared.reset_telemetry();
        assert_eq!(shared.tear_start_hz(), 0.0);
        assert_eq!(shared.tear_voice_count(), 0);
    }
}
