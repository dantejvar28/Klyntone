//! Hybrid percussion engine: Layer A (SFZ via libsfizz) + Layer B (64-voice
//! DSP sub-drop/cinematic synth) + per-pad shaping + Trailer Space reverb.

pub mod dsp;
pub mod reverb;
pub mod sfz;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use klyntone_synth_core::{SvfMode, TptSvf, flush_denormal};

use crate::params::{BASE_MIDI_NOTE, EngineParams, NUM_PADS, pad_index_for_midi_note};

use dsp::{DspVoicePool, MAX_DSP_VOICES, PadBusShaper};
use reverb::TrailerSpace;
use sfz::{SfzLayer, SfzStatus, SfzStatusTrackers, kit_tone_to_cc74, kit_tune_to_cc20};

pub use sfz::{
    STATUS_DSP_ONLY, STATUS_EMPTY, STATUS_ERROR, STATUS_LOADING, STATUS_READY, SfzStatus as Status,
    locate_kit_sfz,
};

/// Maximum polyphony advertised by the UI (`64` DSP voices).
pub const MAX_VOICES: u32 = MAX_DSP_VOICES as u32;

/// Number of samples in the Impact Transient oscilloscope snapshot buffer.
pub const SCOPE_SAMPLES: usize = 64;

// ---------------------------------------------------------------------------
// Lock-free SPSC UI -> Audio command ring
// ---------------------------------------------------------------------------

const CMD_RING_CAPACITY: usize = 256;
const CMD_EMPTY: u64 = u64::MAX;

const CMD_NOTE_ON: u64 = 0;
const CMD_NOTE_OFF: u64 = 1;
const CMD_ALL_SOUND_OFF: u64 = 2;
const CMD_LOAD_PRESET: u64 = 3;

/// Commands sent from the editor to the audio engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiCommand {
    NoteOn { note: u8, velocity: u8, delay: u16 },
    NoteOff { note: u8, velocity: u8, delay: u16 },
    AllSoundOff,
    LoadPreset(usize),
}

impl UiCommand {
    fn encode(self) -> u64 {
        let (kind, a, b, delay) = match self {
            Self::NoteOn {
                note,
                velocity,
                delay,
            } => (CMD_NOTE_ON, note, velocity, delay),
            Self::NoteOff {
                note,
                velocity,
                delay,
            } => (CMD_NOTE_OFF, note, velocity, delay),
            Self::AllSoundOff => (CMD_ALL_SOUND_OFF, 0, 0, 0),
            Self::LoadPreset(index) => {
                let clamped = index.min(u16::MAX as usize) as u16;
                (
                    CMD_LOAD_PRESET,
                    (clamped & 0xFF) as u8,
                    ((clamped >> 8) & 0xFF) as u8,
                    0,
                )
            }
        };
        ((delay as u64) << 24) | ((b as u64) << 16) | ((a as u64) << 8) | (kind & 0xFF)
    }

    fn decode(value: u64) -> Option<Self> {
        if value == CMD_EMPTY {
            return None;
        }
        let kind = value & 0xFF;
        let a = ((value >> 8) & 0xFF) as u8;
        let b = ((value >> 16) & 0xFF) as u8;
        let delay = ((value >> 24) & 0xFFFF) as u16;
        match kind {
            CMD_NOTE_ON => Some(Self::NoteOn {
                note: a,
                velocity: b,
                delay,
            }),
            CMD_NOTE_OFF => Some(Self::NoteOff {
                note: a,
                velocity: b,
                delay,
            }),
            CMD_ALL_SOUND_OFF => Some(Self::AllSoundOff),
            CMD_LOAD_PRESET => Some(Self::LoadPreset(((b as usize) << 8) | (a as usize))),
            _ => None,
        }
    }
}

/// Lock-free single-producer / single-consumer command ring.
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

    /// Pushes a command from the UI thread.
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

    /// Pops a command on the audio thread. Allocation-free and non-blocking.
    pub fn pop(&self) -> Option<UiCommand> {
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
// SharedState (audio <-> UI telemetry)
// ---------------------------------------------------------------------------

/// Lock-free telemetry and command bridge shared between audio, loader, and UI.
pub struct SharedState {
    pub active_voices: AtomicU32,
    /// CPU usage as `f32::to_bits`, percent of the realtime block budget.
    pub cpu_percent: AtomicU32,
    pub peak: AtomicU32,
    pub peak_left: AtomicU32,
    pub peak_right: AtomicU32,
    /// Per-pad recent trigger velocity/activity (`f32::to_bits` in `0.0..=1.0`).
    pub pad_activity: [AtomicU32; NUM_PADS],
    /// Most recently triggered pad index (`0..8`), updated on note-on.
    pub last_triggered_pad: AtomicU32,
    /// Host sample rate as `f32::to_bits`.
    pub sample_rate: AtomicU32,
    pub block_size: AtomicU32,
    /// Oscilloscope snapshot buffer for Layer A / body transient (`f32::to_bits`).
    pub scope_body: [AtomicU32; SCOPE_SAMPLES],
    /// Oscilloscope snapshot buffer for Layer B / sub-drop (`f32::to_bits`).
    pub scope_sub: [AtomicU32; SCOPE_SAMPLES],
    pub scope_write_idx: AtomicUsize,
    pub sfz: Arc<SfzStatusTrackers>,
    pub commands: CommandRing,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            active_voices: AtomicU32::new(0),
            cpu_percent: AtomicU32::new(0.0f32.to_bits()),
            peak: AtomicU32::new(0.0f32.to_bits()),
            peak_left: AtomicU32::new(0.0f32.to_bits()),
            peak_right: AtomicU32::new(0.0f32.to_bits()),
            pad_activity: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            last_triggered_pad: AtomicU32::new(0),
            sample_rate: AtomicU32::new(48_000.0f32.to_bits()),
            block_size: AtomicU32::new(512),
            scope_body: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            scope_sub: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            scope_write_idx: AtomicUsize::new(0),
            sfz: Arc::new(SfzStatusTrackers::default()),
            commands: CommandRing::new(),
        }
    }
}

impl SharedState {
    /// Allocates a new `Arc<SharedState>`.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_active_voices(&self, voices: u32) {
        self.active_voices.store(voices, Ordering::Relaxed);
    }

    pub fn active_voices(&self) -> u32 {
        self.active_voices.load(Ordering::Relaxed)
    }

    pub fn set_cpu_percent(&self, percent: f32) {
        self.cpu_percent
            .store(percent.clamp(0.0, 999.0).to_bits(), Ordering::Relaxed);
    }

    pub fn cpu_percent(&self) -> f32 {
        f32::from_bits(self.cpu_percent.load(Ordering::Relaxed))
    }

    pub fn set_peaks(&self, left: f32, right: f32) {
        let left = left.clamp(0.0, 16.0);
        let right = right.clamp(0.0, 16.0);
        self.peak_left.store(left.to_bits(), Ordering::Relaxed);
        self.peak_right.store(right.to_bits(), Ordering::Relaxed);
        self.peak
            .store(left.max(right).to_bits(), Ordering::Relaxed);
    }

    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }

    pub fn peak_left(&self) -> f32 {
        f32::from_bits(self.peak_left.load(Ordering::Relaxed))
    }

    pub fn peak_right(&self) -> f32 {
        f32::from_bits(self.peak_right.load(Ordering::Relaxed))
    }

    pub fn set_pad_activity(&self, pad: usize, level: f32) {
        if pad < NUM_PADS {
            self.pad_activity[pad].store(level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn pad_activity(&self, pad: usize) -> f32 {
        if pad < NUM_PADS {
            f32::from_bits(self.pad_activity[pad].load(Ordering::Relaxed))
        } else {
            0.0
        }
    }

    pub fn status(&self) -> u32 {
        self.sfz.status()
    }

    pub fn sfz_status(&self) -> SfzStatus {
        SfzStatus::from_u32(self.status())
    }

    pub fn error(&self) -> Option<String> {
        self.sfz.error()
    }

    pub fn requested_generation(&self) -> u64 {
        self.sfz.requested_generation.load(Ordering::Acquire)
    }

    pub fn sample_rate(&self) -> f32 {
        f32::from_bits(self.sample_rate.load(Ordering::Relaxed))
    }

    pub fn block_size(&self) -> usize {
        self.block_size.load(Ordering::Relaxed) as usize
    }

    /// Reads the 64 most recent oscilloscope points (oldest to newest) for
    /// Layer A (`body_out`) and Layer B (`sub_out`).
    pub fn read_scope(
        &self,
        body_out: &mut [f32; SCOPE_SAMPLES],
        sub_out: &mut [f32; SCOPE_SAMPLES],
    ) {
        let head = self.scope_write_idx.load(Ordering::Acquire);
        for i in 0..SCOPE_SAMPLES {
            let slot = (head + i) % SCOPE_SAMPLES;
            body_out[i] = f32::from_bits(self.scope_body[slot].load(Ordering::Relaxed));
            sub_out[i] = f32::from_bits(self.scope_sub[slot].load(Ordering::Relaxed));
        }
    }

    fn push_scope_sample(&self, body: f32, sub: f32) {
        let idx = self.scope_write_idx.load(Ordering::Relaxed);
        let slot = idx % SCOPE_SAMPLES;
        self.scope_body[slot].store(body.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
        self.scope_sub[slot].store(sub.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
        self.scope_write_idx
            .store(idx.wrapping_add(1), Ordering::Release);
    }

    /// Queues a pad trigger note-on from the editor.
    pub fn send_note_on(&self, note: u8, velocity: u8, delay: u16) -> bool {
        self.commands.push(UiCommand::NoteOn {
            note,
            velocity,
            delay,
        })
    }

    /// Queues a pad note-off from the editor.
    pub fn send_note_off(&self, note: u8, velocity: u8, delay: u16) -> bool {
        self.commands.push(UiCommand::NoteOff {
            note,
            velocity,
            delay,
        })
    }

    /// Queues an all-sound-off panic command from the editor.
    pub fn all_sound_off(&self) -> bool {
        self.commands.push(UiCommand::AllSoundOff)
    }

    /// Queues a preset switch command from the editor.
    pub fn send_load_preset(&self, index: usize) -> bool {
        self.commands.push(UiCommand::LoadPreset(index))
    }
}

// ---------------------------------------------------------------------------
// Hybrid Percussion Engine
// ---------------------------------------------------------------------------

const SCOPE_DECIMATE: usize = 8;
const PENDING_NOTE_CAP: usize = 32;

#[derive(Clone, Copy, Debug, Default)]
struct PendingNote {
    active: bool,
    pad: usize,
    note: u8,
    velocity: u8,
    remaining_samples: usize,
}

#[inline]
fn ensemble_companions(pad: usize) -> &'static [(usize, f32, f32)] {
    // (companion_pad, flam_delay_ms, velocity_scale)
    match pad {
        // Heavy drums: stack GRAN CASSA + TAIKO ENS + ANVIL HIT + soft RISER/CYM weight
        0 => &[
            (2, 7.0, 0.88),
            (1, 14.0, 0.82),
            (4, 21.0, 0.58),
            (7, 26.0, 0.44),
        ],
        1 => &[
            (2, 7.0, 0.90),
            (3, 13.0, 0.78),
            (4, 19.0, 0.56),
            (6, 25.0, 0.36),
        ],
        2 => &[
            (1, 7.0, 0.88),
            (0, 13.0, 0.84),
            (4, 20.0, 0.58),
            (7, 25.0, 0.42),
        ],
        3 => &[
            (2, 7.0, 0.88),
            (1, 14.0, 0.84),
            (4, 21.0, 0.56),
            (6, 26.0, 0.36),
        ],
        // Metal / impact pads: stack GRAN CASSA + SUB BOOM + opposing metal pad
        4 => &[
            (2, 6.0, 0.90),
            (0, 12.0, 0.84),
            (5, 19.0, 0.78),
            (7, 25.0, 0.45),
        ],
        5 => &[
            (2, 6.0, 0.90),
            (0, 12.0, 0.84),
            (4, 18.0, 0.80),
            (7, 25.0, 0.45),
        ],
        7 => &[
            (2, 7.0, 0.90),
            (0, 14.0, 0.86),
            (4, 20.0, 0.68),
            (5, 25.0, 0.62),
        ],
        // CYM SWELL: subtle deep SUB BOOM + GRAN CASSA weight
        _ => &[(0, 9.0, 0.65), (2, 18.0, 0.60)],
    }
}

/// Hybrid two-layer percussion audio engine.
pub struct PercussionEngine {
    shared: Arc<SharedState>,
    sfz: SfzLayer,
    dsp_pool: DspVoicePool,
    pad_shapers: [PadBusShaper; NUM_PADS],
    reverb: TrailerSpace,
    params: EngineParams,
    sample_rate: f32,
    block_size: usize,
    sfz_left: Vec<f32>,
    sfz_right: Vec<f32>,
    pad_sfz_env: [f32; NUM_PADS],
    pad_sfz_gate: [f32; NUM_PADS],
    pad_sfz_hold: [u32; NUM_PADS],
    pad_sfz_decay_coef: f32,
    layer_b_tone_l: [TptSvf; NUM_PADS],
    layer_b_tone_r: [TptSvf; NUM_PADS],
    last_cc20_tune: Option<u8>,
    last_cc74_tone: Option<u8>,
    pad_activity_local: [f32; NUM_PADS],
    pad_activity_decay_coef: f32,
    last_triggered_pad: usize,
    pending_preset: Option<usize>,
    pending_notes: [PendingNote; PENDING_NOTE_CAP],
    scope_counter: usize,
}

impl PercussionEngine {
    /// Creates a new hybrid engine sharing telemetry with `shared`.
    pub fn new(shared: Arc<SharedState>) -> Self {
        let sfz = SfzLayer::new(Arc::clone(&shared.sfz));
        let sr = 48_000.0;
        Self {
            shared,
            sfz,
            dsp_pool: DspVoicePool::new(sr),
            pad_shapers: std::array::from_fn(|_| PadBusShaper::new(sr)),
            reverb: TrailerSpace::new(sr),
            params: EngineParams::default(),
            sample_rate: sr,
            block_size: 512,
            sfz_left: vec![0.0; 512],
            sfz_right: vec![0.0; 512],
            pad_sfz_env: [0.0; NUM_PADS],
            pad_sfz_gate: [1.0; NUM_PADS],
            pad_sfz_hold: [0; NUM_PADS],
            pad_sfz_decay_coef: decay_coeff_ms(650.0, sr),
            layer_b_tone_l: [TptSvf::default(); NUM_PADS],
            layer_b_tone_r: [TptSvf::default(); NUM_PADS],
            last_cc20_tune: None,
            last_cc74_tone: None,
            pad_activity_local: [0.0; NUM_PADS],
            pad_activity_decay_coef: decay_coeff_ms(220.0, sr),
            last_triggered_pad: 0,
            pending_preset: None,
            pending_notes: [PendingNote::default(); PENDING_NOTE_CAP],
            scope_counter: 0,
        }
    }

    /// Configures sample rate and maximum block size (`activate()`).
    pub fn prepare(&mut self, sample_rate: f32, block_size: usize) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let block = block_size.clamp(1, 65_536);

        self.sample_rate = sr;
        self.block_size = block;
        self.sfz_left.resize(block, 0.0);
        self.sfz_right.resize(block, 0.0);
        self.pad_sfz_decay_coef = decay_coeff_ms(650.0, sr);
        self.pad_activity_decay_coef = decay_coeff_ms(220.0, sr);

        self.dsp_pool.prepare(sr);
        for shaper in &mut self.pad_shapers {
            shaper.prepare(sr);
        }
        self.reverb.prepare(sr);
        self.sfz.prepare(sr, block);

        self.shared
            .sample_rate
            .store(sr.to_bits(), Ordering::Relaxed);
        self.shared
            .block_size
            .store(block as u32, Ordering::Relaxed);
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    #[cfg(test)]
    pub fn block_size(&self) -> usize {
        self.block_size
    }

    pub fn set_freewheeling(&mut self, enabled: bool) {
        self.sfz.set_freewheeling(enabled);
    }

    pub fn set_params(&mut self, params: EngineParams) {
        let cc20 = kit_tune_to_cc20(params.kit_tune);
        if self.last_cc20_tune != Some(cc20) {
            self.last_cc20_tune = Some(cc20);
            self.sfz.send_cc(20, cc20, 0);
        }
        let cc74 = kit_tone_to_cc74(params.kit_tone);
        if self.last_cc74_tone != Some(cc74) {
            self.last_cc74_tone = Some(cc74);
            self.sfz.send_cc(74, cc74, 0);
        }
        self.params = params;
    }

    /// Discovers `kit.sfz` on disk and queues async loading, or enters
    /// [`STATUS_DSP_ONLY`] when no SFZ kit is present.
    pub fn discover_and_load_sfz(&mut self) {
        self.sfz.discover_and_load();
    }

    /// Requests an asynchronous load of a specific SFZ file.
    pub fn request_sfz_load(&mut self, path: impl Into<std::path::PathBuf>) -> u64 {
        self.sfz.request_load(path)
    }

    /// Synchronous SFZ load for unit tests (enables freewheeling before load).
    #[cfg(test)]
    pub fn load_sfz_blocking(&mut self, path: impl AsRef<std::path::Path>) -> Result<(), String> {
        self.sfz.load_sfz_blocking(path)
    }

    /// Installs any completed background SFZ loads (non-blocking).
    pub fn poll_loads(&mut self) {
        self.sfz.poll_loads();
    }

    /// Drains queued UI commands without allocating or blocking.
    pub fn drain_ui_commands(&mut self) {
        while let Some(cmd) = self.shared.commands.pop() {
            match cmd {
                UiCommand::NoteOn {
                    note,
                    velocity,
                    delay,
                } => self.note_on(note, velocity, delay as usize),
                UiCommand::NoteOff {
                    note,
                    velocity,
                    delay,
                } => self.note_off(note, velocity, delay as usize),
                UiCommand::AllSoundOff => self.all_sound_off(),
                UiCommand::LoadPreset(index) => {
                    self.pending_preset = Some(index);
                }
            }
        }
    }

    /// Returns and clears any preset index requested through `UiCommand::LoadPreset`.
    pub fn take_pending_preset(&mut self) -> Option<usize> {
        self.pending_preset.take()
    }

    /// Triggers a MIDI note (`36..=43` maps to pads `0..8`).
    pub fn note_on(&mut self, note: u8, velocity: u8, delay: usize) {
        let delay = delay.min(self.block_size.saturating_sub(1));
        self.sfz.note_on(note, velocity, delay);

        let vel_norm = (velocity as f32 / 127.0).clamp(0.0, 1.0);
        if velocity == 0 {
            self.note_off(note, 0, delay);
            return;
        }

        if let Some(pad) = pad_index_for_midi_note(note) {
            let decay = self.params.pads[pad].decay;
            let ensemble = self.params.kit_ensemble.clamp(0.0, 1.0);
            self.dsp_pool
                .note_on(pad, vel_norm, velocity, decay, ensemble);
            self.trigger_pad_sfz_envelope(pad, vel_norm, delay);

            if ensemble > 0.05 {
                self.schedule_ensemble_flam(pad, velocity, delay, ensemble);
            }

            self.pad_activity_local[pad] = vel_norm.max(0.2);
            self.last_triggered_pad = pad;
            self.shared
                .last_triggered_pad
                .store(pad as u32, Ordering::Relaxed);
            self.shared
                .set_pad_activity(pad, self.pad_activity_local[pad]);
        }
    }

    fn trigger_pad_sfz_envelope(&mut self, pad: usize, vel_norm: f32, delay: usize) {
        let decay = self.params.pads[pad].decay;
        self.pad_sfz_env[pad] = self.pad_sfz_env[pad].max(vel_norm.max(0.15));
        self.pad_sfz_gate[pad] = 1.0;
        self.pad_sfz_hold[pad] = if decay < 0.995 {
            let t = ((decay - 0.15) / 0.85).clamp(0.0, 1.0);
            let hold_ms = 8.0 + 42.0 * t * t;
            (hold_ms * 0.001 * self.sample_rate).round() as u32 + delay as u32
        } else {
            0
        };
    }

    fn schedule_ensemble_flam(
        &mut self,
        pad: usize,
        velocity: u8,
        base_delay: usize,
        ensemble: f32,
    ) {
        for &(cpad, delay_ms, vel_scale) in ensemble_companions(pad) {
            let scaled_vel = ((velocity as f32) * ensemble * vel_scale)
                .round()
                .clamp(1.0, 127.0) as u8;
            let flam_samples = (delay_ms * 0.001 * self.sample_rate).round() as usize;
            let target_delay = base_delay.saturating_add(flam_samples);
            let cnote = BASE_MIDI_NOTE + cpad as u8;

            let slot_idx = self
                .pending_notes
                .iter()
                .position(|n| !n.active)
                .unwrap_or_else(|| {
                    self.pending_notes
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, n)| n.remaining_samples)
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                });
            self.pending_notes[slot_idx] = PendingNote {
                active: true,
                pad: cpad,
                note: cnote,
                velocity: scaled_vel,
                remaining_samples: target_delay,
            };
        }
    }

    /// Releases a MIDI note.
    pub fn note_off(&mut self, note: u8, velocity: u8, delay: usize) {
        let delay = delay.min(self.block_size.saturating_sub(1));
        self.sfz.note_off(note, velocity, delay);
        if let Some(pad) = pad_index_for_midi_note(note) {
            self.dsp_pool.note_off(pad);
        }
    }

    /// Silences all active voices immediately.
    pub fn all_sound_off(&mut self) {
        self.sfz.all_sound_off();
        self.dsp_pool.clear();
        self.pending_notes.fill(PendingNote::default());
        self.pad_sfz_env.fill(0.0);
        self.pad_sfz_gate.fill(1.0);
        self.pad_sfz_hold.fill(0);
    }

    /// Resets voices, shapers, and reverb tails.
    pub fn clear(&mut self) {
        self.all_sound_off();
        for shaper in &mut self.pad_shapers {
            shaper.clear();
        }
        for flt in self
            .layer_b_tone_l
            .iter_mut()
            .chain(self.layer_b_tone_r.iter_mut())
        {
            flt.reset();
        }
        self.reverb.clear();
        self.sfz_left.fill(0.0);
        self.sfz_right.fill(0.0);
        self.pad_activity_local.fill(0.0);
        for pad in 0..NUM_PADS {
            self.shared.set_pad_activity(pad, 0.0);
        }
    }

    /// Active voices across Layer A (SFZ) and Layer B (DSP).
    pub fn active_voices(&self) -> u32 {
        self.sfz.active_voices() + self.dsp_pool.active_voices()
    }

    pub fn sfz_ready(&self) -> bool {
        self.sfz.is_ready()
    }

    /// Renders `left.len()` frames through Layer A + Layer B + per-pad DSP
    /// shaping + Trailer Space reverb + soft limiter, returning the block peak.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) -> f32 {
        let frames = left.len().min(right.len());
        let mut offset = 0;
        let mut peak_left = 0.0f32;
        let mut peak_right = 0.0f32;

        let mut gate_coefs = [1.0f32; NUM_PADS];
        for (pad, coef) in gate_coefs.iter_mut().enumerate() {
            let d = self.params.pads[pad].decay;
            if d < 0.995 {
                let t = ((d - 0.15) / 0.85).clamp(0.0, 1.0);
                let tau_ms = 18.0 + 950.0 * t.powf(2.4);
                *coef = decay_coeff_ms(tau_ms, self.sample_rate);
            }
        }
        let tone = self.params.kit_tone.clamp(0.0, 1.0);
        let tone_cutoff_hz = 400.0 * (18_000.0_f32 / 400.0).powf(tone);
        let apply_tone_lpf = tone < 0.995;
        let ensemble = self.params.kit_ensemble.clamp(0.0, 1.0);

        while offset < frames {
            let chunk = (frames - offset).min(self.block_size.max(1));

            // Dispatch any pending flammed ensemble SFZ notes due inside this chunk.
            for idx in 0..PENDING_NOTE_CAP {
                let pending = self.pending_notes[idx];
                if !pending.active {
                    continue;
                }
                if pending.remaining_samples < chunk {
                    self.pending_notes[idx].active = false;
                    self.sfz
                        .note_on(pending.note, pending.velocity, pending.remaining_samples);
                    let vel_norm = (pending.velocity as f32 / 127.0).clamp(0.0, 1.0);
                    if self.params.pads[pending.pad].body > 0.01 {
                        self.trigger_pad_sfz_envelope(
                            pending.pad,
                            vel_norm * 0.72,
                            pending.remaining_samples,
                        );
                    }
                } else {
                    self.pending_notes[idx].remaining_samples -= chunk;
                }
            }

            let sfz_l = &mut self.sfz_left[..chunk];
            let sfz_r = &mut self.sfz_right[..chunk];
            self.sfz.render(sfz_l, sfz_r);

            let mut dsp_l = [0.0f32; NUM_PADS];
            let mut dsp_r = [0.0f32; NUM_PADS];
            let mut apoth_l = [0.0f32; NUM_PADS];
            let mut apoth_r = [0.0f32; NUM_PADS];

            for i in 0..chunk {
                self.dsp_pool.render_sample(
                    &self.params.pads,
                    self.params.kit_tune,
                    ensemble,
                    &mut dsp_l,
                    &mut dsp_r,
                    &mut apoth_l,
                    &mut apoth_r,
                );

                let a_l = sanitize(sfz_l[i]);
                let a_r = sanitize(sfz_r[i]);

                // Partition Layer A SFZ across active pads conservatively so each
                // pad's BODY and shaping chain governs its share cleanly.
                let mut weight_sum = 0.0f32;
                for pad in 0..NUM_PADS {
                    self.pad_sfz_env[pad] =
                        flush_denormal(self.pad_sfz_env[pad] * self.pad_sfz_decay_coef);
                    weight_sum += self.pad_sfz_env[pad];
                }

                let mut bus_l = 0.0f32;
                let mut bus_r = 0.0f32;
                let mut scope_body_sample = 0.0f32;
                let mut scope_sub_sample = 0.0f32;

                for pad in 0..NUM_PADS {
                    let p = &self.params.pads[pad];
                    let sfz_share = if weight_sum > 1e-6 {
                        self.pad_sfz_env[pad] / weight_sum
                    } else if pad == self.last_triggered_pad {
                        1.0
                    } else {
                        0.0
                    };

                    let sfz_gate = if p.decay >= 0.995 {
                        self.pad_sfz_gate[pad] = 1.0;
                        self.pad_sfz_hold[pad] = 0;
                        1.0
                    } else if self.pad_sfz_hold[pad] > 0 {
                        self.pad_sfz_hold[pad] -= 1;
                        self.pad_sfz_gate[pad]
                    } else {
                        self.pad_sfz_gate[pad] =
                            flush_denormal(self.pad_sfz_gate[pad] * gate_coefs[pad]);
                        self.pad_sfz_gate[pad]
                    };

                    let body_gain = p.body.clamp(0.0, 1.0);
                    let sub_gain = p.sub.clamp(0.0, 1.0);
                    let apoth_gain = if ensemble > 0.05 {
                        sub_gain.max(0.45 * ensemble)
                    } else {
                        0.0
                    };

                    let layer_a_l = a_l * sfz_share * body_gain * sfz_gate;
                    let layer_a_r = a_r * sfz_share * body_gain * sfz_gate;
                    let mut layer_b_l = dsp_l[pad] * sub_gain + apoth_l[pad] * apoth_gain;
                    let mut layer_b_r = dsp_r[pad] * sub_gain + apoth_r[pad] * apoth_gain;
                    if apply_tone_lpf {
                        layer_b_l = self.layer_b_tone_l[pad].process(
                            layer_b_l,
                            tone_cutoff_hz,
                            0.707,
                            self.sample_rate,
                            SvfMode::LowPass,
                        );
                        layer_b_r = self.layer_b_tone_r[pad].process(
                            layer_b_r,
                            tone_cutoff_hz,
                            0.707,
                            self.sample_rate,
                            SvfMode::LowPass,
                        );
                    }

                    scope_body_sample += 0.5 * (layer_a_l + layer_a_r);
                    scope_sub_sample += 0.5 * (layer_b_l + layer_b_r);

                    let in_l = layer_a_l + layer_b_l;
                    let in_r = layer_a_r + layer_b_r;

                    let (shaped_l, shaped_r) =
                        self.pad_shapers[pad].process(in_l, in_r, p, self.sample_rate);
                    bus_l += shaped_l;
                    bus_r += shaped_r;
                }

                // Update oscilloscope ring every SCOPE_DECIMATE samples.
                self.scope_counter += 1;
                if self.scope_counter >= SCOPE_DECIMATE {
                    self.scope_counter = 0;
                    self.shared
                        .push_scope_sample(scope_body_sample, scope_sub_sample);
                }

                // Master Trailer Space reverb.
                let (space_l, space_r) = self.reverb.process(
                    bus_l,
                    bus_r,
                    self.params.space_size,
                    self.params.space_predelay_ms,
                    self.params.space_mix,
                    self.params.space_lowcut_hz,
                );

                // Output gain + soft limiter + NaN/Inf sanitize.
                let out_gain = self.params.output_gain_linear.clamp(0.0, 8.0);
                let out_l = soft_limit(sanitize(space_l * out_gain));
                let out_r = soft_limit(sanitize(space_r * out_gain));

                left[offset + i] = out_l;
                right[offset + i] = out_r;
                peak_left = peak_left.max(out_l.abs());
                peak_right = peak_right.max(out_r.abs());
            }

            // Decay pad activity meters once per chunk.
            let chunk_decay = self.pad_activity_decay_coef.powi(chunk as i32);
            for pad in 0..NUM_PADS {
                self.pad_activity_local[pad] =
                    flush_denormal(self.pad_activity_local[pad] * chunk_decay);
                self.shared
                    .set_pad_activity(pad, self.pad_activity_local[pad]);
            }

            offset += chunk;
        }

        if left.len() > frames {
            left[frames..].fill(0.0);
        }
        if right.len() > frames {
            right[frames..].fill(0.0);
        }

        self.shared.set_peaks(peak_left, peak_right);
        self.shared.set_active_voices(self.active_voices());
        peak_left.max(peak_right)
    }
}

#[inline]
fn soft_limit(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    let abs = sample.abs();
    if abs <= 0.85 {
        sample
    } else {
        let sign = sample.signum();
        let excess = (abs - 0.85) / 0.15;
        sign * (0.85 + 0.15 * excess.tanh()).clamp(-1.0, 1.0)
    }
}

#[inline]
fn sanitize(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

#[inline]
fn decay_coeff_ms(time_ms: f32, sample_rate: f32) -> f32 {
    let samples = (time_ms * 0.001 * sample_rate).max(1.0);
    (-1.0 / samples).exp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{BASE_MIDI_NOTE, db_to_linear};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn render_seconds(
        engine: &mut PercussionEngine,
        seconds: f32,
    ) -> (f32, f64, Vec<f32>, Vec<f32>) {
        let block = engine.block_size();
        let blocks = (seconds * engine.sample_rate() / block as f32).ceil() as usize;
        let mut left = vec![0.0f32; block];
        let mut right = vec![0.0f32; block];
        let mut all_l = Vec::with_capacity(blocks * block);
        let mut all_r = Vec::with_capacity(blocks * block);
        let mut peak = 0.0f32;
        let mut sum_sq = 0.0f64;

        for _ in 0..blocks {
            let block_peak = engine.render(&mut left, &mut right);
            peak = peak.max(block_peak);
            for (&l, &r) in left.iter().zip(right.iter()) {
                assert!(l.is_finite() && r.is_finite(), "non-finite output detected");
                sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
            }
            all_l.extend_from_slice(&left);
            all_r.extend_from_slice(&right);
        }

        let rms = (sum_sq / (blocks * block * 2) as f64).sqrt();
        (peak, rms, all_l, all_r)
    }

    fn write_micro_wav(path: &Path, sample_rate: u32, frames: usize, freq_hz: f32) {
        let mut bytes = Vec::with_capacity(44 + frames * 2);
        let data_size = (frames * 2) as u32;
        let riff_size = 36 + data_size;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&riff_size.to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());

        for i in 0..frames {
            let t = i as f32 / sample_rate as f32;
            let env = (-t * 6.0).exp();
            let sample = (2.0 * std::f32::consts::PI * freq_hz * t).sin() * env * 0.8;
            let pcm = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            bytes.extend_from_slice(&pcm.to_le_bytes());
        }
        fs::write(path, bytes).unwrap();
    }

    fn create_temp_sfz_kit() -> (PathBuf, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "klyntone_perc_kit_{}_{}",
            std::process::id(),
            nanos
        ));
        let samples_dir = dir.join("samples");
        fs::create_dir_all(&samples_dir).unwrap();
        write_micro_wav(&samples_dir.join("hit.wav"), 48_000, 24_000, 220.0);

        let sfz_path = dir.join("kit.sfz");
        let sfz_text = "\
<control>
default_path=samples/
hint_ram_based=1

<global>
ampeg_attack=0.001
ampeg_release=0.25

<region>
sample=hit.wav
lokey=36
hikey=43
pitch_keycenter=36
";
        fs::write(&sfz_path, sfz_text).unwrap();
        (dir, sfz_path)
    }

    #[test]
    fn all_eight_pads_render_non_silent_finite_audio_in_dsp_only_mode() {
        for pad in 0..NUM_PADS {
            let shared = SharedState::new();
            let mut engine = PercussionEngine::new(shared.clone());
            engine.prepare(48_000.0, 512);
            let mut params = EngineParams {
                space_mix: 0.0,
                ..EngineParams::default()
            };
            params.pads[pad].body = 0.0;
            params.pads[pad].sub = 1.0;
            engine.set_params(params);

            engine.note_on(BASE_MIDI_NOTE + pad as u8, 110, 0);
            let (peak, rms, _, _) = render_seconds(&mut engine, 0.15);
            assert!(
                peak > 0.02,
                "pad {pad} rendered too quietly in DSP-only mode: peak={peak}"
            );
            assert!(
                rms > 1e-3,
                "pad {pad} RMS too low in DSP-only mode: rms={rms}"
            );
            assert!(shared.pad_activity(pad) >= 0.0);
        }
    }

    #[test]
    fn sfz_loads_and_blends_body_and_sub_layers() {
        let (dir, sfz_path) = create_temp_sfz_kit();

        let shared = SharedState::new();
        let mut engine = PercussionEngine::new(shared.clone());
        engine.prepare(48_000.0, 512);
        engine
            .load_sfz_blocking(&sfz_path)
            .expect("micro temp SFZ must load");
        assert!(engine.sfz_ready());
        assert_eq!(shared.sfz_status(), SfzStatus::Ready);

        // Layer A only (body=1.0, sub=0.0)
        let mut params = EngineParams {
            space_mix: 0.0,
            ..EngineParams::default()
        };
        params.pads[1].body = 1.0;
        params.pads[1].sub = 0.0;
        engine.set_params(params);
        engine.note_on(37, 120, 0);
        let (peak_a, rms_a, _, _) = render_seconds(&mut engine, 0.12);
        assert!(peak_a > 0.05 && rms_a > 1e-3, "Layer A SFZ was silent");

        // Muted both layers (body=0.0, sub=0.0)
        engine.clear();
        params.pads[1].body = 0.0;
        params.pads[1].sub = 0.0;
        engine.set_params(params);
        engine.note_on(37, 120, 0);
        let (peak_zero, _, _, _) = render_seconds(&mut engine, 0.12);
        assert!(
            peak_zero < 1e-6,
            "expected silence when body=0 and sub=0, got {peak_zero}"
        );

        // Hybrid blend (body=0.7, sub=0.7)
        engine.clear();
        params.pads[1].body = 0.7;
        params.pads[1].sub = 0.7;
        engine.set_params(params);
        engine.note_on(37, 120, 0);
        let (peak_hybrid, _, _, _) = render_seconds(&mut engine, 0.12);
        assert!(peak_hybrid > 0.05);

        let mut scope_body = [0.0f32; SCOPE_SAMPLES];
        let mut scope_sub = [0.0f32; SCOPE_SAMPLES];
        shared.read_scope(&mut scope_body, &mut scope_sub);
        assert!(scope_body.iter().any(|&v| v.abs() > 1e-4));
        assert!(scope_sub.iter().any(|&v| v.abs() > 1e-4));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn punch_drive_smash_and_width_shape_signal() {
        let run_case = |punch: f32, drive: f32, smash: f32, width: f32| {
            let shared = SharedState::new();
            let mut engine = PercussionEngine::new(shared);
            engine.prepare(48_000.0, 256);
            let mut params = EngineParams {
                space_mix: 0.0,
                output_gain_linear: 1.0,
                ..EngineParams::default()
            };
            params.pads[4].body = 0.0;
            params.pads[4].sub = 0.85;
            params.pads[4].punch = punch;
            params.pads[4].drive = drive;
            params.pads[4].smash = smash;
            params.pads[4].width = width;
            engine.set_params(params);
            engine.note_on(40, 127, 0);
            render_seconds(&mut engine, 0.10)
        };

        // Width = 0 produces exact mono (L == R); width = 1.8 produces stereo spread.
        let (_, _, mono_l, mono_r) = run_case(0.0, 0.0, 0.0, 0.0);
        let mono_diff: f32 = mono_l
            .iter()
            .zip(mono_r.iter())
            .map(|(l, r)| (l - r).abs())
            .fold(0.0, f32::max);
        assert!(mono_diff < 1e-6, "width=0 should be mono, diff={mono_diff}");

        let (_, _, wide_l, wide_r) = run_case(0.0, 0.0, 0.0, 1.8);
        let wide_diff: f32 = wide_l
            .iter()
            .zip(wide_r.iter())
            .map(|(l, r)| (l - r).abs())
            .fold(0.0, f32::max);
        assert!(wide_diff > 1e-3, "width=1.8 should produce stereo diff");

        // Punch boost raises transient peak vs punch cut.
        let (peak_cut, _, _, _) = run_case(-0.9, 0.0, 0.0, 1.0);
        let (peak_boost, _, _, _) = run_case(0.9, 0.0, 0.0, 1.0);
        assert!(
            peak_boost > peak_cut,
            "punch boost ({peak_boost}) should exceed punch cut ({peak_cut})"
        );

        // Drive & smash change waveform RMS/harmonics.
        let (_, rms_clean, _, _) = run_case(0.0, 0.0, 0.0, 1.0);
        let (_, rms_smashed, _, _) = run_case(0.0, 0.75, 0.85, 1.0);
        assert!((rms_smashed - rms_clean).abs() > 1e-3);
    }

    #[test]
    fn trailer_space_reverb_produces_long_tail_and_output_gain_scales() {
        let shared = SharedState::new();
        let mut engine = PercussionEngine::new(shared);
        engine.prepare(48_000.0, 512);
        let mut params = EngineParams {
            output_gain_linear: 1.0,
            space_size: 0.88,
            space_predelay_ms: 20.0,
            space_mix: 0.75,
            space_lowcut_hz: 120.0,
            ..EngineParams::default()
        };
        params.pads[1].body = 0.0;
        params.pads[1].sub = 0.9;
        engine.set_params(params);

        engine.note_on(37, 120, 0);
        render_seconds(&mut engine, 0.15);
        // Cut dry voices and verify Trailer Space continues ringing.
        engine.all_sound_off();
        let (tail_peak, _, _, _) = render_seconds(&mut engine, 0.25);
        assert!(
            tail_peak > 1e-4,
            "expected Trailer Space reverb tail, peak={tail_peak}"
        );

        // Output gain scaling (-6 dB vs 0 dB in linear region).
        let run_gain = |gain_db: f32| {
            let shared = SharedState::new();
            let mut e = PercussionEngine::new(shared);
            e.prepare(48_000.0, 512);
            let mut p = EngineParams {
                space_mix: 0.0,
                output_gain_linear: db_to_linear(gain_db),
                ..EngineParams::default()
            };
            p.pads[0].body = 0.0;
            p.pads[0].sub = 0.5;
            e.set_params(p);
            e.note_on(36, 90, 0);
            render_seconds(&mut e, 0.12).1
        };

        let rms_0 = run_gain(0.0);
        let rms_m6 = run_gain(-6.0);
        let ratio = rms_m6 / rms_0;
        assert!(
            (ratio - 0.501_187).abs() < 0.03,
            "expected -6 dB ratio (~0.501), got {ratio}"
        );
    }

    #[test]
    fn polyphonic_soak_test_produces_no_nans_or_infs() {
        let shared = SharedState::new();
        let mut engine = PercussionEngine::new(shared);
        engine.prepare(44_100.0, 256);
        let mut params = EngineParams {
            space_mix: 0.6,
            space_size: 0.95,
            ..EngineParams::default()
        };
        for pad in &mut params.pads {
            pad.drive = 0.9;
            pad.smash = 0.9;
            pad.punch = 0.9;
            pad.width = 1.8;
        }
        engine.set_params(params);

        // Trigger >64 voices rapidly to exercise voice stealing + extreme DSP.
        for i in 0..80 {
            let note = BASE_MIDI_NOTE + (i % NUM_PADS) as u8;
            engine.note_on(note, 127, (i * 3) % 256);
            let mut l = [0.0f32; 256];
            let mut r = [0.0f32; 256];
            let peak = engine.render(&mut l, &mut r);
            assert!(peak.is_finite() && peak <= 1.0);
        }
    }

    #[test]
    fn ui_command_ring_handles_notes_and_presets() {
        let shared = SharedState::new();
        assert!(shared.send_note_on(36, 120, 4));
        assert!(shared.send_note_off(36, 0, 8));
        assert!(shared.send_load_preset(3));
        assert!(shared.all_sound_off());

        assert_eq!(
            shared.commands.pop(),
            Some(UiCommand::NoteOn {
                note: 36,
                velocity: 120,
                delay: 4
            })
        );
        assert_eq!(
            shared.commands.pop(),
            Some(UiCommand::NoteOff {
                note: 36,
                velocity: 0,
                delay: 8
            })
        );
        assert_eq!(shared.commands.pop(), Some(UiCommand::LoadPreset(3)));
        assert_eq!(shared.commands.pop(), Some(UiCommand::AllSoundOff));
        assert_eq!(shared.commands.pop(), None);
    }

    #[test]
    fn async_sfz_loader_installs_kit_without_blocking_audio_thread() {
        let (dir, sfz_path) = create_temp_sfz_kit();
        let shared = SharedState::new();
        let mut engine = PercussionEngine::new(shared.clone());
        engine.prepare(48_000.0, 512);
        engine.set_freewheeling(true);
        engine.request_sfz_load(&sfz_path);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !engine.sfz_ready() && std::time::Instant::now() < deadline {
            engine.poll_loads();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(engine.sfz_ready(), "async SFZ load did not finish in 5s");
        assert_eq!(shared.sfz_status(), SfzStatus::Ready);

        let _ = fs::remove_dir_all(&dir);
    }

    fn write_rich_wav(path: &Path, sample_rate: u32, frames: usize) {
        let mut bytes = Vec::with_capacity(44 + frames * 2);
        let data_size = (frames * 2) as u32;
        let riff_size = 36 + data_size;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&riff_size.to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());

        // Fundamental 220 Hz + strong bright harmonics (1760 Hz, 3520 Hz) for 0.6s.
        for i in 0..frames {
            let t = i as f32 / sample_rate as f32;
            let env = (-t * 2.0).exp();
            let s = 0.50 * (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.25 * (std::f32::consts::TAU * 1760.0 * t).sin()
                + 0.20 * (std::f32::consts::TAU * 3520.0 * t).sin();
            let pcm = ((s * env).clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            bytes.extend_from_slice(&pcm.to_le_bytes());
        }
        fs::write(path, bytes).unwrap();
    }

    #[derive(Debug)]
    struct AudioFeatures {
        rms: f64,
        attack_rms: f64,
        tail_rms: f64,
        tail_to_attack: f64,
        spectral_centroid_hz: f64,
        high_mid_ratio: f64,
        mono: Vec<f32>,
    }

    fn compute_features(left: &[f32], right: &[f32], sample_rate: f32) -> AudioFeatures {
        let n = left.len().min(right.len());
        let mono: Vec<f32> = left[..n]
            .iter()
            .zip(right[..n].iter())
            .map(|(&l, &r)| 0.5 * (l + r))
            .collect();

        let rms_slice = |s: &[f32]| -> f64 {
            if s.is_empty() {
                return 0.0;
            }
            let sum_sq: f64 = s.iter().map(|&x| (x as f64) * (x as f64)).sum();
            (sum_sq / s.len() as f64).sqrt()
        };

        let rms = rms_slice(&mono);
        let attack_end = ((0.080 * sample_rate) as usize).min(n);
        let tail_start = ((0.350 * sample_rate) as usize).min(n);
        let tail_end = ((1.800 * sample_rate) as usize).min(n);
        let attack_rms = rms_slice(&mono[..attack_end]);
        let tail_rms = if tail_end > tail_start {
            rms_slice(&mono[tail_start..tail_end])
        } else {
            0.0
        };
        let tail_to_attack = tail_rms / attack_rms.max(1e-9);

        // Compute spectral centroid & high-mid (>1.2 kHz) energy ratio over first 1024 samples.
        let win = 1024.min(n);
        let mut weighted_freq_sum = 0.0f64;
        let mut mag_sum = 0.0f64;
        let mut total_energy = 0.0f64;
        let mut high_energy = 0.0f64;
        let nyquist_bins = win / 2;
        for k in 1..nyquist_bins {
            let freq = k as f64 * (sample_rate as f64) / (win as f64);
            let mut re = 0.0f64;
            let mut im = 0.0f64;
            let step = std::f64::consts::TAU * (k as f64) / (win as f64);
            for (i, &x) in mono[..win].iter().enumerate() {
                let hann =
                    0.5 * (1.0 - (std::f64::consts::TAU * i as f64 / (win - 1) as f64).cos());
                let w = (x as f64) * hann;
                let angle = step * i as f64;
                re += w * angle.cos();
                im -= w * angle.sin();
            }
            let power = re * re + im * im;
            let mag = power.sqrt();
            weighted_freq_sum += freq * mag;
            mag_sum += mag;
            total_energy += power;
            if freq >= 1200.0 {
                high_energy += power;
            }
        }
        let spectral_centroid_hz = weighted_freq_sum / mag_sum.max(1e-12);
        let high_mid_ratio = high_energy / total_energy.max(1e-12);

        AudioFeatures {
            rms,
            attack_rms,
            tail_rms,
            tail_to_attack,
            spectral_centroid_hz,
            high_mid_ratio,
            mono,
        }
    }

    #[test]
    fn sfz_cc_tune_tone_and_layer_a_decay_gate_work_with_real_sfizz() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "klyntone_perc_cc_test_{}_{}",
            std::process::id(),
            nanos
        ));
        let samples_dir = dir.join("samples");
        fs::create_dir_all(&samples_dir).unwrap();
        write_rich_wav(&samples_dir.join("rich.wav"), 48_000, 28_800);

        let sfz_path = dir.join("kit.sfz");
        fs::write(
            &sfz_path,
            "\
<control>
default_path=samples/
hint_ram_based=1
set_cc20=64
set_cc74=127

<global>
ampeg_attack=0.001
ampeg_release=0.250
volume=0
transpose=-12
pitch_oncc20=2381
fil_type=lpf_2p
cutoff=400
cutoff_oncc74=17600

<group>
lokey=37
hikey=37
pitch_keycenter=37

<region>
sample=rich.wav
lovel=0
hivel=127
",
        )
        .unwrap();

        let render_layer_a = |tune: f32, tone: f32, decay: f32| {
            let shared = SharedState::new();
            let mut engine = PercussionEngine::new(shared);
            engine.prepare(48_000.0, 512);
            engine.load_sfz_blocking(&sfz_path).unwrap();
            let mut params = EngineParams {
                output_gain_linear: 1.0,
                kit_tune: tune,
                kit_tone: tone,
                space_mix: 0.0,
                ..EngineParams::default()
            };
            params.pads[1].body = 1.0;
            params.pads[1].sub = 0.0;
            params.pads[1].smash = 0.0;
            params.pads[1].punch = 0.0;
            params.pads[1].drive = 0.0;
            params.pads[1].decay = decay;
            engine.set_params(params);
            engine.note_on(37, 127, 0);
            let (_, _, l, r) = render_seconds(&mut engine, 0.5);
            compute_features(&l, &r, 48_000.0)
        };

        let neutral = render_layer_a(0.0, 1.0, 1.0);
        let low_tune = render_layer_a(-12.0, 1.0, 1.0);
        let high_tune = render_layer_a(12.0, 1.0, 1.0);
        let dark_tone = render_layer_a(0.0, 0.05, 1.0);
        let tight_decay = render_layer_a(0.0, 1.0, 0.25);

        assert!(
            low_tune.spectral_centroid_hz < neutral.spectral_centroid_hz * 0.72,
            "expected -12 st to lower SFZ centroid: low={}, neutral={}",
            low_tune.spectral_centroid_hz,
            neutral.spectral_centroid_hz
        );
        assert!(
            high_tune.spectral_centroid_hz > neutral.spectral_centroid_hz * 1.40,
            "expected +12 st to raise SFZ centroid: high={}, neutral={}",
            high_tune.spectral_centroid_hz,
            neutral.spectral_centroid_hz
        );
        assert!(
            dark_tone.high_mid_ratio < neutral.high_mid_ratio * 0.25,
            "expected low kit_tone to attenuate SFZ highs: dark={}, neutral={}",
            dark_tone.high_mid_ratio,
            neutral.high_mid_ratio
        );

        // Verify Layer A decay=0.25 gates the tail after ~120ms vs decay=1.0.
        let tail_start = (0.150 * 48_000.0) as usize;
        let tail_end = (0.450 * 48_000.0) as usize;
        let rms_slice = |s: &[f32]| -> f64 {
            (s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len() as f64).sqrt()
        };
        let gated_tail = rms_slice(&tight_decay.mono[tail_start..tail_end]);
        let full_tail = rms_slice(&neutral.mono[tail_start..tail_end]);
        assert!(
            gated_tail < full_tail * 0.15,
            "expected decay=0.25 to gate Layer A tail: gated={gated_tail}, full={full_tail}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn factory_presets_produce_distinct_objective_audio_features() {
        let sfz_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("kit.sfz");
        assert!(sfz_path.is_file(), "missing test fixture {sfz_path:?}");

        let presets = crate::presets::factory_presets();
        assert_eq!(presets.len(), 10);

        let params_struct = crate::params::PercussionParams::default();
        let mut features = Vec::with_capacity(presets.len());

        for idx in 0..presets.len() {
            let shared = SharedState::new();
            let mut engine = PercussionEngine::new(shared);
            engine.prepare(48_000.0, 512);
            engine
                .load_sfz_blocking(&sfz_path)
                .expect("fixture kit.sfz must load");

            crate::presets::apply_preset_direct(idx, &params_struct);
            let mut snapshot = params_struct.snapshot();
            // Reset smoothers conceptually by passing unsmoothed snapshot directly.
            snapshot.output_gain_linear = snapshot.output_gain_linear.max(0.1);
            engine.set_params(snapshot);

            // Trigger pad D1 (TAIKO ENS, MIDI 37).
            engine.note_on(37, 120, 0);
            let (peak, _rms, l, r) = render_seconds(&mut engine, 2.0);
            assert!(peak > 0.02, "preset {idx} rendered too quietly");
            let feat = compute_features(&l, &r, 48_000.0);
            assert!(
                feat.rms > 1e-3 && feat.attack_rms > 1e-3,
                "preset {idx} too quiet: rms={}, attack_rms={}",
                feat.rms,
                feat.attack_rms
            );
            features.push(feat);
        }

        // Preset indices:
        // 0: Epic Trailer, 1: Abyssal Titan, 2: Industrial Wreckage,
        // 3: Tactical Tension, 4: Taiko War Assault, 5: Cybernetic Hybrid,
        // 6: Cathedral Void, 7: Raw Acoustic Kit
        let abyssal = &features[1];
        let industrial = &features[2];
        let tactical = &features[3];
        let cybernetic = &features[5];
        let cathedral = &features[6];
        let raw_acoustic = &features[7];

        assert!(
            abyssal.tail_to_attack > tactical.tail_to_attack * 4.0
                && abyssal.tail_rms > tactical.tail_rms * 3.0,
            "Abyssal Titan tail (ratio={:.4}, rms={:.4}) must dwarf Tactical Tension (ratio={:.4}, rms={:.4})",
            abyssal.tail_to_attack,
            abyssal.tail_rms,
            tactical.tail_to_attack,
            tactical.tail_rms
        );
        assert!(
            abyssal.spectral_centroid_hz < tactical.spectral_centroid_hz * 0.70,
            "Abyssal Titan centroid ({:.1} Hz) must be much darker than Tactical Tension ({:.1} Hz)",
            abyssal.spectral_centroid_hz,
            tactical.spectral_centroid_hz
        );
        assert!(
            cathedral.tail_to_attack > tactical.tail_to_attack * 5.0
                && cathedral.tail_to_attack > raw_acoustic.tail_to_attack * 4.0,
            "Cathedral Void tail_to_attack ({:.4}) must dwarf dry presets (tactical={:.4}, raw={:.4})",
            cathedral.tail_to_attack,
            tactical.tail_to_attack,
            raw_acoustic.tail_to_attack
        );
        assert!(
            industrial.high_mid_ratio > raw_acoustic.high_mid_ratio * 2.0
                && industrial.spectral_centroid_hz > abyssal.spectral_centroid_hz * 1.5,
            "Industrial Wreckage grit/highs (ratio={:.4}, centroid={:.1} Hz) must exceed Raw ({:.4}) and Abyssal ({:.1} Hz)",
            industrial.high_mid_ratio,
            industrial.spectral_centroid_hz,
            raw_acoustic.high_mid_ratio,
            abyssal.spectral_centroid_hz
        );

        // Verify normalized L2 waveform dissimilarity across all 28 preset pairs.
        let normalized_l2 = |a: &[f32], b: &[f32]| -> f64 {
            let n = a.len().min(b.len());
            let na: f64 = a[..n]
                .iter()
                .map(|&x| (x as f64) * (x as f64))
                .sum::<f64>()
                .sqrt()
                .max(1e-12);
            let nb: f64 = b[..n]
                .iter()
                .map(|&x| (x as f64) * (x as f64))
                .sum::<f64>()
                .sqrt()
                .max(1e-12);
            let diff_sq: f64 = a[..n]
                .iter()
                .zip(b[..n].iter())
                .map(|(&x, &y)| {
                    let d = (x as f64 / na) - (y as f64 / nb);
                    d * d
                })
                .sum();
            diff_sq.sqrt()
        };

        let cyber_vs_raw = normalized_l2(&cybernetic.mono, &raw_acoustic.mono);
        assert!(
            cyber_vs_raw > 0.70,
            "Cybernetic Hybrid vs Raw Acoustic Kit normalized L2 too small: {cyber_vs_raw:.3}"
        );

        for i in 0..presets.len() {
            for j in (i + 1)..presets.len() {
                let dist = normalized_l2(&features[i].mono, &features[j].mono);
                assert!(
                    dist > 0.35,
                    "presets {i} ({}) and {j} ({}) sound too similar (norm L2 = {dist:.3})",
                    presets[i].name,
                    presets[j].name
                );
            }
        }
    }

    #[test]
    fn apotheosis_doomsday_hit_triggers_flammed_ensemble_and_clears_cleanly() {
        let sfz_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("kit.sfz");
        assert!(sfz_path.is_file(), "missing test fixture {sfz_path:?}");

        let params_struct = crate::params::PercussionParams::default();

        // Render Raw Acoustic Kit (preset 7, kit_ensemble = 0.0)
        let render_preset = |preset_idx: usize, block_size: usize| {
            let shared = SharedState::new();
            let mut engine = PercussionEngine::new(shared);
            engine.prepare(48_000.0, block_size);
            engine
                .load_sfz_blocking(&sfz_path)
                .expect("fixture kit.sfz must load");

            crate::presets::apply_preset_direct(preset_idx, &params_struct);
            let mut snapshot = params_struct.snapshot();
            snapshot.space_mix = 0.0; // Isolate direct Layer A + Layer B + ensemble/apotheosis
            snapshot.output_gain_linear = 1.0;
            engine.set_params(snapshot);

            // Hard hit (velocity 127) on ANVIL HIT (MIDI 40) to exercise flam + brass/anvil shimmer.
            engine.note_on(40, 127, 0);
            let (peak, rms, l, r) = render_seconds(&mut engine, 2.0);
            (peak, rms, l, r, engine)
        };

        let (raw_peak, raw_rms, raw_l, raw_r, _) = render_preset(7, 256);
        // Use small 128-sample block size (< 3 ms) to verify cross-block flamming!
        let (apoth_peak, apoth_rms, apoth_l, apoth_r, mut apoth_engine) = render_preset(8, 128);

        assert!(raw_peak <= 1.0 && apoth_peak <= 1.0);
        assert!(apoth_peak > 0.2);

        let raw_feat = compute_features(&raw_l, &raw_r, 48_000.0);
        let apoth_feat = compute_features(&apoth_l, &apoth_r, 48_000.0);

        // Stereo side energy (L - R) must be substantially wider in Apotheosis.
        let side_rms = |l: &[f32], r: &[f32]| -> f64 {
            let sum_sq: f64 = l
                .iter()
                .zip(r.iter())
                .map(|(&a, &b)| {
                    let s = 0.5 * (a - b) as f64;
                    s * s
                })
                .sum();
            (sum_sq / l.len().max(1) as f64).sqrt()
        };
        let raw_side = side_rms(&raw_l, &raw_r);
        let apoth_side = side_rms(&apoth_l, &apoth_r);

        assert!(
            apoth_rms > raw_rms * 1.5,
            "Apotheosis RMS ({apoth_rms:.4}) must substantially exceed Raw Acoustic ({raw_rms:.4})"
        );
        assert!(
            apoth_feat.tail_rms > raw_feat.tail_rms * 3.0,
            "Apotheosis sustained tail ({:.4}) must dwarf Raw Acoustic ({:.4})",
            apoth_feat.tail_rms,
            raw_feat.tail_rms
        );
        assert!(
            apoth_side > raw_side * 2.0,
            "Apotheosis stereo side energy ({apoth_side:.4}) must be much wider than Raw ({raw_side:.4})"
        );

        // Trigger another hit, render 1 tiny block (2.7ms) so primary hit starts while
        // +7..+26ms flammed notes remain pending, then call all_sound_off().
        apoth_engine.note_on(40, 127, 0);
        let mut tmp_l = [0.0f32; 128];
        let mut tmp_r = [0.0f32; 128];
        let hit_peak = apoth_engine.render(&mut tmp_l, &mut tmp_r);
        assert!(hit_peak > 0.01);
        assert!(
            apoth_engine.pending_notes.iter().any(|n| n.active),
            "expected pending flammed notes across 128-sample blocks"
        );

        apoth_engine.all_sound_off();
        assert_eq!(apoth_engine.active_voices(), 0);
        assert!(
            apoth_engine.pending_notes.iter().all(|n| !n.active),
            "pending flammed notes must clear on all_sound_off()"
        );
        // Drain one short block for any sfizz release/filter settle, then verify silence
        // (confirming no pending flammed notes or apotheosis tails fire afterwards).
        let _ = render_seconds(&mut apoth_engine, 0.03);
        let (silent_peak, _, _, _) = render_seconds(&mut apoth_engine, 0.08);
        assert!(
            silent_peak < 1e-4,
            "expected silence after all_sound_off(), got peak={silent_peak}"
        );
    }
}
