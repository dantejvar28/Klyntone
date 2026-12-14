//! Full-project real-time processor: track clips, inserts, buses and master.
//!
//! Built-in effects and external plugin chains are built on the UI thread and
//! moved into the audio callback. The processor never allocates or locks while
//! processing. Preallocated per-node delay lines compensate insert latency so
//! every path reaches the master input aligned.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::mix::{MixSnapshot, db_to_linear, pan_gains, render_track_source};
use crate::processor::{MasterProcessor, ProjectProcessor as ProjectProcessorTrait};
use arc_swap::ArcSwap;
use arrayvec::ArrayVec;
use klyntone_core::{
    AutomationLane, AutomationTarget, EffectSlot, MidiClip, PluginFormat, PluginSlotId, Project,
    TrackId, TrackKind,
};
use klyntone_dsp::builtin::{BuiltinEffect, create, descriptor};
use klyntone_plugin_vst2::MidiEvent as Vst2MidiEvent;
use rayon::prelude::*;
use rtrb::{Consumer, Producer, RingBuffer};
use vst3_host::{MidiChannel, MidiEvent as Vst3MidiEvent};

use crate::master_fx::MasterPluginChain;
use crate::plugin_instances::{
    PluginInstances, SharedPlugin, SharedVst2, SharedVst3, load_for_slot, process_vst3_frames,
    vst3_buffers,
};

pub const PARAM_QUEUE_CAPACITY: usize = 1024;
pub const LIVE_MIDI_CAPACITY: usize = 512;

/// A live MIDI message routed to a single instrument track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveMidiMessage {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    PitchBend {
        channel: u8,
        value: u16,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    AllNotesOff {
        channel: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveMidiCommand {
    pub track: TrackId,
    pub message: LiveMidiMessage,
}

/// Clears an instrument's note-on bookkeeping.
///
/// The array is indexed by MIDI pitch.  Instruments keep it in sync with the
/// notes they send to the plugin so overlapping blocks do not retrigger a
/// sustained note.  A transport pause must clear it together with the
/// All-Notes-Off message, otherwise the first block after resuming would think
/// the note is still held and never send the new note-on.
///
/// Kept as a free function so the reset policy can be tested without loading a
/// plugin.
fn clear_active_notes(active: &mut [bool; 128]) {
    active.fill(false);
}

fn vst3_channel(channel: u8) -> MidiChannel {
    match channel.min(15) {
        0 => MidiChannel::Ch1,
        1 => MidiChannel::Ch2,
        2 => MidiChannel::Ch3,
        3 => MidiChannel::Ch4,
        4 => MidiChannel::Ch5,
        5 => MidiChannel::Ch6,
        6 => MidiChannel::Ch7,
        7 => MidiChannel::Ch8,
        8 => MidiChannel::Ch9,
        9 => MidiChannel::Ch10,
        10 => MidiChannel::Ch11,
        11 => MidiChannel::Ch12,
        12 => MidiChannel::Ch13,
        13 => MidiChannel::Ch14,
        14 => MidiChannel::Ch15,
        _ => MidiChannel::Ch16,
    }
}
pub const ANALYSIS_QUEUE_CAPACITY: usize = 256;
pub const ANALYSIS_BINS: usize = 513;

/// Automation lanes shared between the UI and the audio callback.
///
/// The UI publishes a new immutable `Vec` with [`ArcSwap::store`]; the processor
/// reads it once per block with [`ArcSwap::load`], so no lock or allocation is
/// required while audio is running.
pub type AutomationStore = Arc<ArcSwap<Vec<AutomationLane>>>;

/// Creates a store seeded with `lanes`.
pub fn automation_store(lanes: Vec<AutomationLane>) -> AutomationStore {
    Arc::new(ArcSwap::from_pointee(lanes))
}

/// MIDI clips shared between the UI and the audio callback.
///
/// Note edits publish a new immutable map with [`ArcSwap::store`]; the processor
/// reads it once per block, so editing MIDI never rebuilds the audio graph.
pub type MidiClipStore = Arc<ArcSwap<HashMap<TrackId, Vec<MidiClip>>>>;

/// Immutable MIDI clip snapshot for every track.
pub fn midi_clips_by_track(project: &Project) -> HashMap<TrackId, Vec<MidiClip>> {
    project
        .tracks
        .iter()
        .filter(|track| !track.midi_clips.is_empty())
        .map(|track| (track.id, track.midi_clips.clone()))
        .collect()
}

/// Creates a store seeded with the project's MIDI clips.
pub fn midi_clip_store(project: &Project) -> MidiClipStore {
    Arc::new(ArcSwap::from_pointee(midi_clips_by_track(project)))
}

/// One analysis update emitted by the audio thread for analyzer inserts.
#[derive(Clone, Copy)]
pub struct AnalysisFrame {
    /// `None` is the master chain, otherwise the filtered track index.
    pub track: Option<usize>,
    pub slot: usize,
    pub bins: u16,
    pub spectrum: [f32; ANALYSIS_BINS],
    pub peak_db: Option<(f32, f32)>,
    pub rms_db: Option<(f32, f32)>,
    pub lufs: Option<f32>,
    pub tuner: Option<(f32, &'static str, f32)>,
}

impl AnalysisFrame {
    fn empty(track: Option<usize>, slot: usize) -> Self {
        Self {
            track,
            slot,
            bins: 0,
            spectrum: [0.0; ANALYSIS_BINS],
            peak_db: None,
            rms_db: None,
            lufs: None,
            tuner: None,
        }
    }
}

fn analysis_frame(
    track: Option<usize>,
    slot: usize,
    effect: &dyn BuiltinEffect,
) -> Option<AnalysisFrame> {
    let spectrum = effect.spectrum();
    let peak_db = effect.peak_db();
    let rms_db = effect.rms_db();
    let lufs = effect.lufs();
    let tuner = effect.tuner_note();
    if spectrum.is_none()
        && peak_db.is_none()
        && rms_db.is_none()
        && lufs.is_none()
        && tuner.is_none()
    {
        return None;
    }
    let mut frame = AnalysisFrame::empty(track, slot);
    if let Some(values) = spectrum {
        let bins = values.len().min(ANALYSIS_BINS);
        frame.spectrum[..bins].copy_from_slice(&values[..bins]);
        frame.bins = bins as u16;
    }
    frame.peak_db = peak_db;
    frame.rms_db = rms_db;
    frame.lufs = lufs;
    frame.tuner = tuner;
    Some(frame)
}

#[derive(Debug, Clone, Copy)]
pub struct BuiltinParamCommand {
    /// `None` targets the master chain, `Some(index)` a filtered track index.
    pub track: Option<usize>,
    pub slot: usize,
    pub param: u32,
    pub value: f32,
}

struct TrackLayout {
    id: TrackId,
    kind: TrackKind,
    output: Option<usize>,
    instrument: Option<InstrumentProcessor>,
    instrument_slot: Option<PluginSlotId>,
    instrument_latency: usize,
}

/// Where an automation target can be found inside the processor.
#[derive(Debug, Clone, Copy)]
enum SlotLocation {
    Track { index: usize, chain_slot: usize },
    Master { chain_slot: usize },
    Instrument { index: usize },
}

enum ChainEffect {
    Builtin {
        slot: PluginSlotId,
        effect: Box<dyn BuiltinEffect>,
        bypassed: bool,
    },
    External {
        slot: PluginSlotId,
        chain: MasterPluginChain,
        bypassed: bool,
    },
}

impl ChainEffect {
    fn slot_id(&self) -> PluginSlotId {
        match self {
            Self::Builtin { slot, .. } | Self::External { slot, .. } => *slot,
        }
    }

    /// Applies a parameter value to the built-in effect or external plugin.
    fn set_parameter(&mut self, param: u32, value: f32) {
        match self {
            Self::Builtin { effect, .. } => effect.set_param(param, value),
            Self::External { chain, .. } => chain.set_parameter(param, value),
        }
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        match self {
            Self::Builtin {
                effect, bypassed, ..
            } => {
                if !*bypassed {
                    effect.process(buffer, frames)?;
                }
            }
            Self::External {
                chain, bypassed, ..
            } => {
                if !*bypassed {
                    chain.process(buffer, frames)?;
                }
            }
        }
        Ok(())
    }

    fn latency_samples(&self) -> usize {
        // A bypassed insert does not run, so it contributes no delay.  Counting
        // it would make the compensation delay lines push other paths further
        // than the bypassed signal actually is.
        match self {
            Self::Builtin {
                effect, bypassed, ..
            } => {
                if *bypassed {
                    0
                } else {
                    effect.latency_samples()
                }
            }
            Self::External {
                chain, bypassed, ..
            } => {
                if *bypassed {
                    0
                } else {
                    chain.latency_samples()
                }
            }
        }
    }
}

/// Preallocated interleaved-stereo delay line used for latency compensation.
///
/// `capacity` is measured in frames.  The buffer is a ring: every processed
/// frame is written at `write` and the sample from `delay` frames ago is read
/// back from `write + capacity - delay`.  Nothing is allocated or locked while
/// audio is running.
struct DelayLine {
    buffer: Vec<f32>,
    capacity: usize,
    write: usize,
}

impl DelayLine {
    fn new(delay: usize, max_block: usize) -> Self {
        if delay == 0 {
            return Self {
                buffer: Vec::new(),
                capacity: 0,
                write: 0,
            };
        }
        let capacity = delay + max_block + 2;
        Self {
            buffer: vec![0.0; capacity * 2],
            capacity,
            write: 0,
        }
    }
}

/// Delays `samples` (interleaved stereo) in place by `delay` frames.
fn apply_delay(line: &mut DelayLine, samples: &mut [f32], delay: usize) {
    if delay == 0 || samples.len() < 2 {
        return;
    }
    debug_assert!(delay < line.capacity, "delay line too small");
    let capacity = line.capacity;
    let mut write = line.write;
    let (frames, remainder) = samples.as_chunks_mut::<2>();
    debug_assert!(remainder.is_empty(), "interleaved stereo buffer");
    for frame in frames {
        let left = frame[0];
        let right = frame[1];
        let write_index = write * 2;
        line.buffer[write_index] = left;
        line.buffer[write_index + 1] = right;
        let mut read = write + capacity - delay;
        if read >= capacity {
            read -= capacity;
        }
        let read_index = read * 2;
        frame[0] = line.buffer[read_index];
        frame[1] = line.buffer[read_index + 1];
        write += 1;
        if write == capacity {
            write = 0;
        }
    }
    line.write = write;
}

enum InstrumentProcessor {
    Vst2(Vst2Instrument),
    Vst3(Vst3Instrument),
}

impl InstrumentProcessor {
    fn new(
        slot: &EffectSlot,
        sample_rate: u32,
        block_size: usize,
        instances: Option<&PluginInstances>,
    ) -> Result<Self, String> {
        match slot.format {
            PluginFormat::Vst2 => {
                let shared = match load_for_slot(
                    slot.id,
                    slot.format,
                    &slot.path,
                    &slot.params,
                    sample_rate,
                    block_size,
                    instances,
                )? {
                    SharedPlugin::Vst2(plugin) => plugin,
                    _ => unreachable!(),
                };
                Ok(Self::Vst2(Vst2Instrument::new(shared, block_size)?))
            }
            PluginFormat::Vst3 => {
                let shared = match load_for_slot(
                    slot.id,
                    slot.format,
                    &slot.path,
                    &slot.params,
                    sample_rate,
                    block_size,
                    instances,
                )? {
                    SharedPlugin::Vst3(plugin) => plugin,
                    _ => unreachable!(),
                };
                Ok(Self::Vst3(Vst3Instrument::new(
                    shared,
                    sample_rate,
                    block_size,
                )?))
            }
            other => Err(format!(
                "instrumento {:?} no soportado en playback (solo VST2/VST3)",
                other
            )),
        }
    }

    fn process(
        &mut self,
        buffer: &mut [f32],
        frames: usize,
        playhead: i64,
        midi_clips: &[MidiClip],
        samples_per_beat: f64,
    ) -> Result<(), String> {
        match self {
            Self::Vst2(instrument) => {
                instrument.process(buffer, frames, playhead, midi_clips, samples_per_beat)
            }
            Self::Vst3(instrument) => {
                instrument.process(buffer, frames, playhead, midi_clips, samples_per_beat)
            }
        }
    }

    fn latency_samples(&self) -> usize {
        match self {
            Self::Vst2(instrument) => instrument.shared.latency,
            Self::Vst3(instrument) => instrument.shared.latency,
        }
    }

    /// Queues a live MIDI message for the next audio block.
    fn handle_live(&mut self, message: LiveMidiMessage) {
        match self {
            Self::Vst2(instrument) => instrument.handle_live(message),
            Self::Vst3(instrument) => instrument.handle_live(message),
        }
    }

    /// Clears the tracked note state and queues All-Notes-Off for the plugin.
    fn reset_notes(&mut self) {
        match self {
            Self::Vst2(instrument) => instrument.reset_notes(),
            Self::Vst3(instrument) => instrument.reset_notes(),
        }
    }

    /// Applies an automation value to the shared instrument instance.
    fn set_parameter(&mut self, param: u32, value: f32) {
        match self {
            Self::Vst2(instrument) => instrument.shared.set_parameter(param, value),
            Self::Vst3(instrument) => {
                if let Err(error) = instrument.shared.set_parameter(param, value) {
                    tracing::debug!(%error, "VST3 instrument automation parameter failed");
                }
            }
        }
    }
}

/// Decides whether a VST2 instrument gets the initial `0xC0 0` event.
///
/// Instruments with a restored state already contain the project preset, and
/// single-program instruments (ZynAddSubFX) treat program 0 as an empty part
/// that would replace it. Multi-program instruments without restored state
/// (Zebralette is the original reason for this workaround) still receive it.
fn should_send_initial_vst2_program_change(state_restored: bool, num_programs: i32) -> bool {
    !state_restored && num_programs > 1
}

/// Frames of crossfade at the seam when the previous block is repeated.
///
/// Repeating a block jumps back in time; blending the first samples into the
/// last rendered frame avoids a step discontinuity at the block boundary.
const LOCK_SEAM_FRAMES: usize = 48;

/// How often a run of fallback blocks is reported at debug level.
const LOCK_MISS_LOG_INTERVAL: Duration = Duration::from_secs(2);

/// Advances a linear gain ramp by one frame towards `target`.
///
/// Kept as a free function so the fade behaviour can be tested without a
/// plugin or an audio device.
fn advance_gain(gain: f32, target: f32, step: f32) -> f32 {
    if gain < target {
        (gain + step).min(target)
    } else if gain > target {
        (gain - step).max(target)
    } else {
        gain
    }
}

/// Click-free fallback for blocks where the audio thread cannot lock a plugin.
///
/// Locking the shared VST2 instance is unavoidable (the editor and the audio
/// callback must not run concurrently), but emitting silence for a missed
/// block is audible as a click.  The first missed block repeats the last
/// successfully rendered block at full level (with a short crossfade at the
/// seam), which masks the isolated ~2 ms `effEditIdle` contention without a
/// dip.  If the lock stays busy, the repeat fades out over roughly 5 ms; the
/// next processed block is faded back in.  All storage is preallocated;
/// [`fill_missed`] and [`apply_fade_in`] perform no allocation and take no
/// locks.
///
/// [`fill_missed`]: Self::fill_missed
/// [`apply_fade_in`]: Self::apply_fade_in
struct LockFallback {
    /// Interleaved stereo copy of the last block rendered by the plugin.
    last: Vec<f32>,
    last_frames: usize,
    /// Final stereo frame of the last block, used to crossfade the repeat seam.
    last_frame: [f32; 2],
    gain: f32,
    step: f32,
    /// Consecutive missed blocks since the last successful render.
    missed_blocks: u32,
}

impl LockFallback {
    fn new(block_size: usize) -> Self {
        // Half a block is ~5 ms at 48 kHz / 512 frames and scales with the
        // configured block size.
        let fade_frames = (block_size / 2).max(1);
        Self {
            last: vec![0.0; block_size * 2],
            last_frames: 0,
            last_frame: [0.0; 2],
            gain: 1.0,
            step: 1.0 / fade_frames as f32,
            missed_blocks: 0,
        }
    }

    /// Saves a successfully rendered block as the source for future fallbacks.
    fn capture(&mut self, output: &[f32], frames: usize) {
        let frames = frames.min(output.len() / 2).min(self.last.len() / 2);
        if frames == 0 {
            return;
        }
        for frame in 0..frames {
            self.last[frame * 2] = output[frame * 2];
            self.last[frame * 2 + 1] = output[frame * 2 + 1];
        }
        self.last_frames = frames;
        self.last_frame = [output[(frames - 1) * 2], output[(frames - 1) * 2 + 1]];
        self.missed_blocks = 0;
    }

    /// Fills a missed block by repeating the last block, fading only when the
    /// plugin stays locked for more than one block.
    fn fill_missed(&mut self, output: &mut [f32], frames: usize) {
        let frames = frames.min(output.len() / 2);
        let available = self.last_frames.min(frames);
        self.missed_blocks = self.missed_blocks.saturating_add(1);
        let fading = self.missed_blocks > 1;
        for frame in 0..frames {
            let (mut left_sample, mut right_sample) = if frame < available {
                (self.last[frame * 2], self.last[frame * 2 + 1])
            } else {
                // The previous block was shorter than this one: hold its tail.
                (self.last_frame[0], self.last_frame[1])
            };
            if available > 0 && frame < LOCK_SEAM_FRAMES {
                let weight = frame as f32 / LOCK_SEAM_FRAMES as f32;
                left_sample = self.last_frame[0] * (1.0 - weight) + left_sample * weight;
                right_sample = self.last_frame[1] * (1.0 - weight) + right_sample * weight;
            }
            if fading {
                self.gain = advance_gain(self.gain, 0.0, self.step);
            }
            output[frame * 2] = left_sample * self.gain;
            output[frame * 2 + 1] = right_sample * self.gain;
        }
    }

    /// Fades a freshly rendered block back in after one or more missed blocks.
    fn apply_fade_in(&mut self, output: &mut [f32], frames: usize) {
        if self.gain >= 1.0 {
            self.gain = 1.0;
            return;
        }
        let frames = frames.min(output.len() / 2);
        for frame in 0..frames {
            self.gain = advance_gain(self.gain, 1.0, self.step);
            output[frame * 2] *= self.gain;
            output[frame * 2 + 1] *= self.gain;
        }
    }
}

/// Writes planar left/right frames into the interleaved stereo callback buffer.
fn interleave_output(buffer: &mut [f32], left: &[f32], right: &[f32], frames: usize) {
    let frames = frames
        .min(buffer.len() / 2)
        .min(left.len())
        .min(right.len());
    for frame in 0..frames {
        buffer[frame * 2] = left[frame];
        buffer[frame * 2 + 1] = right[frame];
    }
}

struct Vst2Instrument {
    shared: std::sync::Arc<SharedVst2>,
    output_l: Vec<f32>,
    output_r: Vec<f32>,
    extra_outputs: Vec<Vec<f32>>,
    active: [bool; 128],
    /// Set by All-Notes-Off and consumed after the clip pass, so a note-on
    /// scheduled in the same block cannot leave `active` dirty.
    reset_pending: bool,
    events: Vec<Vst2MidiEvent>,
    live_events: Vec<Vst2MidiEvent>,
    program_sent: bool,
    fallback: LockFallback,
    last_miss_log: Instant,
}

impl Vst2Instrument {
    fn new(shared: std::sync::Arc<SharedVst2>, block_size: usize) -> Result<Self, String> {
        if shared.outputs == 0 {
            return Err("el instrumento VST2 no tiene salidas de audio".to_string());
        }
        let extra_outputs = (2..shared.outputs).map(|_| vec![0.0; block_size]).collect();
        Ok(Self {
            shared,
            output_l: vec![0.0; block_size],
            output_r: vec![0.0; block_size],
            extra_outputs,
            active: [false; 128],
            reset_pending: false,
            events: Vec::with_capacity(512),
            live_events: Vec::with_capacity(128),
            program_sent: false,
            fallback: LockFallback::new(block_size),
            last_miss_log: Instant::now(),
        })
    }

    fn handle_live(&mut self, message: LiveMidiMessage) {
        let channel_nibble = |channel: u8| 0x0F & channel.min(15);
        match message {
            LiveMidiMessage::NoteOn {
                channel,
                note,
                velocity,
            } => self.live_events.push(Vst2MidiEvent::new(
                0,
                0x90 | channel_nibble(channel),
                note.min(127),
                velocity.clamp(1, 127),
            )),
            LiveMidiMessage::NoteOff { channel, note } => self.live_events.push(
                Vst2MidiEvent::new(0, 0x80 | channel_nibble(channel), note.min(127), 0),
            ),
            LiveMidiMessage::ControlChange {
                channel,
                controller,
                value,
            } => self.live_events.push(Vst2MidiEvent::new(
                0,
                0xB0 | channel_nibble(channel),
                controller.min(127),
                value.min(127),
            )),
            LiveMidiMessage::PitchBend { channel, value } => {
                let value = value.min(16383);
                self.live_events.push(Vst2MidiEvent::new(
                    0,
                    0xE0 | channel_nibble(channel),
                    (value & 0x7F) as u8,
                    (value >> 7) as u8,
                ));
            }
            LiveMidiMessage::ProgramChange { channel, program } => self.live_events.push(
                Vst2MidiEvent::new(0, 0xC0 | channel_nibble(channel), program.min(127), 0),
            ),
            LiveMidiMessage::AllNotesOff { channel } => {
                self.reset_pending = true;
                self.live_events.push(Vst2MidiEvent::new(
                    0,
                    0xB0 | channel_nibble(channel),
                    123,
                    0,
                ));
            }
        }
    }

    /// Clears the tracked note state and queues an All-Notes-Off (CC 123).
    ///
    /// Called when the transport leaves the clip-rendering path so a note that
    /// was held when playback paused cannot stay stuck in the plugin.
    fn reset_notes(&mut self) {
        self.handle_live(LiveMidiMessage::AllNotesOff { channel: 0 });
    }

    fn process(
        &mut self,
        buffer: &mut [f32],
        frames: usize,
        playhead: i64,
        midi_clips: &[MidiClip],
        samples_per_beat: f64,
    ) -> Result<(), String> {
        let frames = frames.min(self.output_l.len());
        if frames == 0 {
            return Ok(());
        }
        self.events.clear();
        if !self.program_sent {
            // ZynAddSubFX declares a single program whose program 0 is an
            // empty part, so an initial 0xC0 0 after restoring the project
            // chunk destroys the preset. Only prime multi-program instruments
            // (for example Zebralette) that have no restored state.
            if should_send_initial_vst2_program_change(
                self.shared.state_restored(),
                self.shared.num_programs,
            ) {
                self.events.push(Vst2MidiEvent::new(0, 0xC0, 0, 0));
            }
            self.program_sent = true;
        }
        let block_end = playhead.saturating_add(frames as i64);
        for clip in midi_clips {
            for note in &clip.notes {
                let start =
                    clip.start + (note.start_beats.max(0.0) * samples_per_beat).round() as i64;
                let end = start
                    + (note.duration_beats.max(0.01) * samples_per_beat)
                        .round()
                        .max(1.0) as i64;
                if end <= playhead || start >= block_end {
                    continue;
                }
                let pitch = note.pitch.min(127) as usize;
                if !self.active[pitch] {
                    let offset = if start <= playhead {
                        0
                    } else {
                        (start - playhead) as i32
                    };
                    self.events.push(Vst2MidiEvent::new(
                        offset,
                        0x90,
                        note.pitch.min(127),
                        note.velocity.clamp(1, 127),
                    ));
                    self.active[pitch] = true;
                }
                if end >= playhead && end < block_end {
                    self.events.push(Vst2MidiEvent::new(
                        (end - playhead) as i32,
                        0x80,
                        note.pitch.min(127),
                        0,
                    ));
                    self.active[pitch] = false;
                }
            }
        }
        // The clip pass above may have re-marked a pitch as active; the reset
        // must win so the next clip block starts from a clean state.
        if std::mem::take(&mut self.reset_pending) {
            clear_active_notes(&mut self.active);
        }
        self.output_l[..frames].fill(0.0);
        self.output_r[..frames].fill(0.0);
        for output in &mut self.extra_outputs {
            output[..frames].fill(0.0);
        }
        let Some(mut plugin) = self.shared.try_lock() else {
            // The editor (effEditOpen / effEditIdle) is holding the plugin.
            // The first missed block repeats the last one (with a seam
            // crossfade); sustained contention fades it out.  Neither jumps
            // abruptly to silence.  Live MIDI stays queued for the next
            // successful block instead of being dropped.
            self.shared.record_audio_lock_miss();
            if self.last_miss_log.elapsed() >= LOCK_MISS_LOG_INTERVAL {
                self.last_miss_log = Instant::now();
                tracing::debug!(
                    misses = self.shared.audio_lock_misses(),
                    "VST2 audio block used the fade fallback (editor holds the plugin lock)"
                );
            }
            self.fallback.fill_missed(buffer, frames);
            return Ok(());
        };
        // Only drain live events once the plugin is actually going to process
        // them; a failed lock keeps them pending for the next block.
        self.events.append(&mut self.live_events);
        self.events.sort_by_key(|event| event.delta_frames);
        let outputs = self.shared.outputs;
        let mut output_slices: ArrayVec<&mut [f32], 64> = ArrayVec::new();
        output_slices.push(&mut self.output_l[..frames]);
        if outputs > 1 {
            output_slices.push(&mut self.output_r[..frames]);
        }
        for output in &mut self.extra_outputs {
            output_slices.push(&mut output[..frames]);
        }
        plugin
            .process_midi(&self.events, frames)
            .map_err(|error| format!("VST2 MIDI: {error}"))?;
        plugin
            .process_replacing(&[], output_slices.as_mut(), frames)
            .map_err(|error| format!("VST2 process: {error}"))?;
        drop(output_slices);
        if outputs == 1 {
            self.output_r[..frames].copy_from_slice(&self.output_l[..frames]);
        }
        drop(plugin);
        interleave_output(
            buffer,
            &self.output_l[..frames],
            &self.output_r[..frames],
            frames,
        );
        self.fallback.capture(buffer, frames);
        self.fallback.apply_fade_in(buffer, frames);
        Ok(())
    }
}

struct Vst3Instrument {
    shared: std::sync::Arc<SharedVst3>,
    buffers: vst3_host::audio::AudioBuffers,
    active: [bool; 128],
    /// Set by All-Notes-Off and consumed after the clip pass, so a note-on
    /// scheduled in the same block cannot leave `active` dirty.
    reset_pending: bool,
    live_events: Vec<Vst3MidiEvent>,
    scheduled: Vec<(i32, Vst3MidiEvent)>,
    program_sent: bool,
    fallback: LockFallback,
    last_miss_log: Instant,
}

impl Vst3Instrument {
    fn new(
        shared: std::sync::Arc<SharedVst3>,
        sample_rate: u32,
        block_size: usize,
    ) -> Result<Self, String> {
        if shared.outputs == 0 {
            return Err("el instrumento VST3 no tiene salidas de audio".to_string());
        }
        let buffers = vst3_buffers(&shared, block_size, sample_rate);
        Ok(Self {
            shared,
            buffers,
            active: [false; 128],
            reset_pending: false,
            live_events: Vec::with_capacity(128),
            scheduled: Vec::with_capacity(256),
            program_sent: false,
            fallback: LockFallback::new(block_size),
            last_miss_log: Instant::now(),
        })
    }

    fn handle_live(&mut self, message: LiveMidiMessage) {
        let event = match message {
            LiveMidiMessage::NoteOn {
                channel,
                note,
                velocity,
            } => Vst3MidiEvent::NoteOn {
                channel: vst3_channel(channel),
                note: note.min(127),
                velocity: velocity.clamp(1, 127),
            },
            LiveMidiMessage::NoteOff { channel, note } => Vst3MidiEvent::NoteOff {
                channel: vst3_channel(channel),
                note: note.min(127),
                velocity: 0,
            },
            LiveMidiMessage::ControlChange {
                channel,
                controller,
                value,
            } => Vst3MidiEvent::ControlChange {
                channel: vst3_channel(channel),
                controller: controller.min(127),
                value: value.min(127),
            },
            LiveMidiMessage::PitchBend { channel, value } => Vst3MidiEvent::PitchBend {
                channel: vst3_channel(channel),
                value: value.min(16383),
            },
            LiveMidiMessage::ProgramChange { channel, program } => Vst3MidiEvent::ProgramChange {
                channel: vst3_channel(channel),
                program: program.min(127),
            },
            LiveMidiMessage::AllNotesOff { channel } => {
                self.reset_pending = true;
                Vst3MidiEvent::ControlChange {
                    channel: vst3_channel(channel),
                    controller: 123,
                    value: 0,
                }
            }
        };
        self.live_events.push(event);
    }

    /// Clears the tracked note state and queues an All-Notes-Off (CC 123).
    ///
    /// Called when the transport leaves the clip-rendering path so a note that
    /// was held when playback paused cannot stay stuck in the plugin.
    fn reset_notes(&mut self) {
        self.handle_live(LiveMidiMessage::AllNotesOff { channel: 0 });
    }

    fn process(
        &mut self,
        buffer: &mut [f32],
        frames: usize,
        playhead: i64,
        midi_clips: &[MidiClip],
        samples_per_beat: f64,
    ) -> Result<(), String> {
        let frames = frames.min(self.buffers.block_size);
        if frames == 0 {
            return Ok(());
        }
        let block_end = playhead.saturating_add(frames as i64);
        let mut scheduled = std::mem::take(&mut self.scheduled);
        scheduled.clear();
        if !self.program_sent {
            // The same rationale as VST2: a restored state must not be
            // replaced by an initial MIDI program change.
            if !self.shared.state_restored() {
                scheduled.push((
                    0,
                    Vst3MidiEvent::ProgramChange {
                        channel: MidiChannel::Ch1,
                        program: 0,
                    },
                ));
            }
            self.program_sent = true;
        }
        for clip in midi_clips {
            for note in &clip.notes {
                let start =
                    clip.start + (note.start_beats.max(0.0) * samples_per_beat).round() as i64;
                let end = start
                    + (note.duration_beats.max(0.01) * samples_per_beat)
                        .round()
                        .max(1.0) as i64;
                if end <= playhead || start >= block_end {
                    continue;
                }
                let on_offset = if start <= playhead {
                    0
                } else {
                    (start - playhead) as i32
                };
                let pitch = note.pitch.min(127) as usize;
                if !self.active[pitch] {
                    scheduled.push((
                        on_offset,
                        Vst3MidiEvent::NoteOn {
                            channel: MidiChannel::Ch1,
                            note: note.pitch.min(127),
                            velocity: note.velocity.clamp(1, 127),
                        },
                    ));
                    self.active[pitch] = true;
                }
                if end >= playhead && end < block_end {
                    scheduled.push((
                        (end - playhead) as i32,
                        Vst3MidiEvent::NoteOff {
                            channel: MidiChannel::Ch1,
                            note: note.pitch.min(127),
                            velocity: 0,
                        },
                    ));
                    self.active[pitch] = false;
                }
            }
        }
        // The clip pass above may have re-marked a pitch as active; the reset
        // must win so the next clip block starts from a clean state.
        if std::mem::take(&mut self.reset_pending) {
            clear_active_notes(&mut self.active);
        }
        // Live events stay queued until the plugin lock is acquired, so a
        // missed block does not drop a note.
        let outputs = self.shared.outputs;
        let Some(mut plugin) = self.shared.try_lock() else {
            self.shared.record_audio_lock_miss();
            if self.last_miss_log.elapsed() >= LOCK_MISS_LOG_INTERVAL {
                self.last_miss_log = Instant::now();
                tracing::debug!(
                    misses = self.shared.audio_lock_misses(),
                    "VST3 audio block used the fade fallback (editor holds the plugin lock)"
                );
            }
            // Keep the preallocated schedules for the next block.
            self.scheduled = scheduled;
            self.fallback.fill_missed(buffer, frames);
            return Ok(());
        };
        for event in self.live_events.drain(..) {
            scheduled.push((0, event));
        }
        scheduled.sort_by_key(|(offset, _)| *offset);
        for (offset, event) in scheduled.drain(..) {
            plugin
                .send_midi_event_at(event, offset)
                .map_err(|error| format!("VST3 MIDI: {error}"))?;
        }
        for output in &mut self.buffers.outputs {
            output[..frames].fill(0.0);
        }
        process_vst3_frames(&mut plugin, &mut self.buffers, frames)
            .map_err(|error| format!("VST3 process: {error}"))?;
        drop(plugin);
        {
            let left = &self.buffers.outputs[0][..frames];
            let right = if outputs > 1 {
                &self.buffers.outputs[1][..frames]
            } else {
                left
            };
            interleave_output(buffer, left, right, frames);
        }
        self.scheduled = scheduled;
        self.fallback.capture(buffer, frames);
        self.fallback.apply_fade_in(buffer, frames);
        Ok(())
    }
}

fn build_chain(
    slots: &[EffectSlot],
    sample_rate: u32,
    max_block: usize,
    instances: Option<&PluginInstances>,
) -> Result<Vec<ChainEffect>, String> {
    let mut chain = Vec::with_capacity(slots.len());
    for slot in slots {
        match slot.format {
            PluginFormat::Builtin => {
                let id = slot
                    .builtin
                    .as_deref()
                    .ok_or_else(|| format!("efecto built-in sin id: {}", slot.name))?;
                let Some(info) = descriptor(id) else {
                    return Err(format!("efecto built-in desconocido: {id}"));
                };
                let mut effect = create(id, sample_rate as f32, 2, max_block)
                    .ok_or_else(|| format!("no se pudo crear el efecto {id}"))?;
                for param in info.params {
                    if let Some(value) = slot.params.get(&param.id) {
                        effect.set_param(param.id, *value);
                    }
                }
                chain.push(ChainEffect::Builtin {
                    slot: slot.id,
                    effect,
                    bypassed: slot.bypassed,
                });
            }
            PluginFormat::Vst2 | PluginFormat::Vst3 | PluginFormat::Lv2 => {
                let plugin_chain = MasterPluginChain::new_with_instances(
                    std::slice::from_ref(slot),
                    sample_rate,
                    max_block,
                    instances,
                )?;
                chain.push(ChainEffect::External {
                    slot: slot.id,
                    chain: plugin_chain,
                    bypassed: slot.bypassed,
                });
            }
            PluginFormat::Clap => {
                return Err("CLAP en inserts en tiempo real todavía no está soportado".to_string());
            }
        }
    }
    Ok(chain)
}

/// Per-track peak meters shared with the UI thread.
///
/// Values are stored as `f32` bits and decayed on the audio thread so the
/// control thread never blocks or allocates to read them.
pub type TrackPeakMeters = Arc<Vec<AtomicU32>>;

/// Dedicated pre-warmed worker pool for parallel track DSP/plugin processing,
/// kept separate from `klyntone-media`'s global Rayon pool so background
/// waveform peak computation never contends with real-time audio.
fn audio_worker_pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 8);
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("klyntone-dsp-{i}"))
            .build()
            .expect("audio DSP worker thread pool")
    })
}

/// Self-contained per-track DSP state so independent tracks within the same
/// routing level can be rendered in parallel without locks or aliasing.
struct TrackNode {
    layout: TrackLayout,
    chain: Vec<ChainEffect>,
    buffer: Vec<f32>,
    compensation_delay: usize,
    delay_line: DelayLine,
    /// Gain and pan gains applied at the end of the previous block.
    applied_mix: Option<[f32; 3]>,
    level: usize,
    has_external_dsp: bool,
}

// Safety: each TrackNode is exclusively owned by ProjectProcessor and accessed
// by at most one worker thread per dependency level during `render_block`.
unsafe impl Send for TrackNode {}

pub struct ProjectProcessor {
    tracks: Vec<TrackNode>,
    /// Topological routing waves: `levels[0]` are leaf tracks, `levels[1]` are
    /// buses fed by `levels[0]`, etc. Tracks within the same level are independent.
    levels: Vec<Vec<usize>>,
    master_chain: Vec<ChainEffect>,
    master_buffer: Vec<f32>,
    max_block: usize,
    latency: usize,
    samples_per_beat: f64,
    track_indexes: HashMap<TrackId, usize>,
    slot_locations: HashMap<PluginSlotId, SlotLocation>,
    /// Latest automation snapshot; the UI publishes a new `Vec` atomically.
    automation: AutomationStore,
    /// Latest MIDI clips; the UI publishes a new map atomically.
    midi_clips: MidiClipStore,
    /// Per-block gain/pan overrides filled from active lanes. Preallocated so
    /// the audio callback never allocates.
    track_gain_automation: Vec<Option<f32>>,
    track_pan_automation: Vec<Option<f32>>,
    param_consumer: Consumer<BuiltinParamCommand>,
    track_peaks: TrackPeakMeters,
    analysis_producer: Producer<AnalysisFrame>,
    analysis_consumer: Option<Consumer<AnalysisFrame>>,
    analysis_counter: u32,
    live_midi_consumer: Consumer<LiveMidiCommand>,
    live_midi_producer: Option<Producer<LiveMidiCommand>>,
    live_commands: Vec<LiveMidiCommand>,
    /// Whether the previous block rendered timeline clips.  A true-to-false
    /// transition (pause or stop) is where held notes are reset.
    was_rendering_clips: bool,
}

// Safety: the processor is built on the control thread and moved once into the
// audio callback. No references cross threads while instruments are alive.
unsafe impl Send for ProjectProcessor {}

impl ProjectProcessor {
    pub fn new(
        project: &Project,
        max_block: usize,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        let automation = automation_store(project.automation.clone());
        Self::build(project, max_block, None, automation)
    }

    /// Builds a processor whose external plugins come from `instances`.
    ///
    /// Offline export preloads private, state-restored instances and passes
    /// them here; the processor only clones their `Arc`s, so the caller keeps
    /// ownership and drops the registry once the render finishes.
    pub fn new_with_instances(
        project: &Project,
        max_block: usize,
        instances: &PluginInstances,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        let automation = automation_store(project.automation.clone());
        Self::build(project, max_block, Some(instances), automation)
    }

    /// Builds a processor that reads automation from a shared store instead of
    /// the project snapshot.
    pub fn new_with_automation(
        project: &Project,
        max_block: usize,
        instances: &PluginInstances,
        automation: AutomationStore,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        Self::build(project, max_block, Some(instances), automation)
    }

    /// Handle the UI can use to publish updated lanes without rebuilding the
    /// processor.
    #[cfg(test)]
    pub fn automation_store(&self) -> AutomationStore {
        Arc::clone(&self.automation)
    }

    /// Handle the UI can use to publish updated MIDI clips without rebuilding
    /// the processor.
    pub fn midi_clip_store(&self) -> MidiClipStore {
        Arc::clone(&self.midi_clips)
    }

    #[cfg(test)]
    pub fn midi_clips_for(&self, track: TrackId) -> Vec<MidiClip> {
        self.midi_clips
            .load()
            .get(&track)
            .cloned()
            .unwrap_or_default()
    }

    fn build(
        project: &Project,
        max_block: usize,
        instances: Option<&PluginInstances>,
        automation: AutomationStore,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        let max_block = max_block.max(1);
        let mut layout = Vec::new();
        let mut track_chains = Vec::new();
        let midi_clips = midi_clip_store(project);
        let samples_per_beat = project.sample_rate as f64 * 60.0 / project.tempo.bpm.max(1.0);
        for track in project.tracks.iter().filter(|track| {
            matches!(
                track.kind,
                TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
            )
        }) {
            let instrument = track
                .instrument
                .as_ref()
                .map(|slot| {
                    InstrumentProcessor::new(slot, project.sample_rate, max_block, instances)
                })
                .transpose()?;
            let instrument_latency = instrument
                .as_ref()
                .map(InstrumentProcessor::latency_samples)
                .unwrap_or(0);
            layout.push(TrackLayout {
                id: track.id,
                kind: track.kind,
                output: None,
                instrument,
                instrument_slot: track.instrument.as_ref().map(|slot| slot.id),
                instrument_latency,
            });
            track_chains.push(build_chain(
                &track.effects,
                project.sample_rate,
                max_block,
                instances,
            )?);
        }
        let indexes = layout
            .iter()
            .enumerate()
            .map(|(index, node)| (node.id, index))
            .collect::<HashMap<_, _>>();
        for (index, track) in project
            .tracks
            .iter()
            .filter(|track| {
                matches!(
                    track.kind,
                    TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
                )
            })
            .enumerate()
        {
            layout[index].output = track.output.and_then(|id| indexes.get(&id).copied());
        }

        let mut raw_order = project.audio_tracks_in_order();
        raw_order.reverse();
        let order = raw_order
            .into_iter()
            .filter_map(|id| indexes.get(&id).copied())
            .collect::<Vec<_>>();

        let master_chain = build_chain(
            &project.master_effects,
            project.sample_rate,
            max_block,
            instances,
        )?;

        let mut slot_locations = HashMap::new();
        for (index, chain) in track_chains.iter().enumerate() {
            for (chain_slot, effect) in chain.iter().enumerate() {
                slot_locations.insert(effect.slot_id(), SlotLocation::Track { index, chain_slot });
            }
        }
        for (chain_slot, effect) in master_chain.iter().enumerate() {
            slot_locations.insert(effect.slot_id(), SlotLocation::Master { chain_slot });
        }
        for (index, node) in layout.iter().enumerate() {
            if let Some(slot) = node.instrument_slot {
                slot_locations.insert(slot, SlotLocation::Instrument { index });
            }
        }

        // --- Latency compensation -------------------------------------------
        //
        // Every node has an output latency: the sum of its own inserts plus,
        // for a bus, the maximum output latency of its children.  The master
        // input is aligned by delaying every top-level node so that all of them
        // reach the master bus at `master_input_delay`; a bus does the same for
        // its children at `bus_input_delay`.  The processor then reports the
        // total latency (`master_input_delay + master inserts`).
        let own_latency = track_chains
            .iter()
            .zip(&layout)
            .map(|(chain, node)| {
                chain
                    .iter()
                    .map(ChainEffect::latency_samples)
                    .sum::<usize>()
                    + node.instrument_latency
            })
            .collect::<Vec<_>>();
        let mut children = vec![Vec::new(); layout.len()];
        for (index, node) in layout.iter().enumerate() {
            if let Some(destination) = node.output {
                children[destination].push(index);
            }
        }
        // `order` is leaves first (the topological order is reversed after
        // `audio_tracks_in_order`), so a child is always processed before its
        // bus.  A malformed cyclic route falls back to the child's own insert
        // latency instead of looping.
        let mut output_delay = own_latency.clone();
        for &index in &order {
            let child_max = children[index]
                .iter()
                .map(|&child| output_delay[child])
                .max()
                .unwrap_or(0);
            output_delay[index] = output_delay[index].saturating_add(child_max);
        }
        let mut bus_input_delay = vec![0usize; layout.len()];
        for (index, node) in layout.iter().enumerate() {
            if let Some(destination) = node.output {
                bus_input_delay[destination] =
                    bus_input_delay[destination].max(output_delay[index]);
            }
        }
        let master_input_delay = layout
            .iter()
            .enumerate()
            .filter(|(_, node)| node.output.is_none())
            .map(|(index, _)| output_delay[index])
            .max()
            .unwrap_or(0);
        let master_insert_latency = master_chain
            .iter()
            .map(ChainEffect::latency_samples)
            .sum::<usize>();
        let latency = master_input_delay.saturating_add(master_insert_latency);
        tracing::info!(
            latency,
            master_input_delay,
            master_insert_latency,
            "project processor latency"
        );
        let compensation_delay = layout
            .iter()
            .enumerate()
            .map(|(index, node)| match node.output {
                Some(destination) => {
                    bus_input_delay[destination].saturating_sub(output_delay[index])
                }
                None => master_input_delay.saturating_sub(output_delay[index]),
            })
            .collect::<Vec<_>>();
        let delay_lines = compensation_delay
            .iter()
            .map(|&delay| DelayLine::new(delay, max_block))
            .collect::<Vec<_>>();

        let (param_producer, param_consumer) = RingBuffer::new(PARAM_QUEUE_CAPACITY);
        let (analysis_producer, analysis_consumer) = RingBuffer::new(ANALYSIS_QUEUE_CAPACITY);
        let (live_midi_producer, live_midi_consumer) = RingBuffer::new(LIVE_MIDI_CAPACITY);
        let track_peaks = Arc::new(
            (0..indexes.len())
                .map(|_| AtomicU32::new(0.0f32.to_bits()))
                .collect::<Vec<_>>(),
        );
        let track_count = layout.len();

        // Group `order` (leaves-first) into independent routing levels so all
        // tracks in the same level can be rendered in parallel.
        let mut node_levels = vec![0usize; track_count];
        for &index in &order {
            let child_level = children[index]
                .iter()
                .map(|&child| node_levels[child].saturating_add(1))
                .max()
                .unwrap_or(0);
            node_levels[index] = child_level;
        }
        let max_level = node_levels.iter().copied().max().unwrap_or(0);
        let mut levels = if track_count == 0 {
            Vec::new()
        } else {
            vec![Vec::new(); max_level + 1]
        };
        for &index in &order {
            levels[node_levels[index]].push(index);
        }

        // Pre-warm the dedicated audio worker pool outside the real-time callback.
        let _ = audio_worker_pool();

        let tracks = layout
            .into_iter()
            .zip(track_chains)
            .zip(compensation_delay)
            .zip(delay_lines)
            .enumerate()
            .map(
                |(index, (((layout_node, chain), comp_delay), delay_line))| {
                    let has_external_dsp = layout_node.instrument.is_some()
                        || chain
                            .iter()
                            .any(|e| matches!(e, ChainEffect::External { .. }));
                    TrackNode {
                        layout: layout_node,
                        chain,
                        buffer: vec![0.0; max_block * 2],
                        compensation_delay: comp_delay,
                        delay_line,
                        applied_mix: None,
                        level: node_levels[index],
                        has_external_dsp,
                    }
                },
            )
            .collect::<Vec<_>>();

        Ok((
            Self {
                tracks,
                levels,
                master_chain,
                master_buffer: vec![0.0; max_block * 2],
                max_block,
                latency,
                samples_per_beat,
                track_indexes: indexes,
                slot_locations,
                automation,
                midi_clips,
                track_gain_automation: vec![None; track_count],
                track_pan_automation: vec![None; track_count],
                param_consumer,
                track_peaks,
                analysis_producer,
                analysis_consumer: Some(analysis_consumer),
                analysis_counter: 0,
                live_midi_consumer,
                live_midi_producer: Some(live_midi_producer),
                live_commands: Vec::with_capacity(LIVE_MIDI_CAPACITY),
                was_rendering_clips: false,
            },
            param_producer,
        ))
    }

    fn drain_params(&mut self) {
        while let Ok(command) = self.param_consumer.pop() {
            let chain = match command.track {
                Some(index) => self.tracks.get_mut(index).map(|t| &mut t.chain),
                None => Some(&mut self.master_chain),
            };
            if let Some(ChainEffect::Builtin { effect, .. }) =
                chain.and_then(|chain| chain.get_mut(command.slot))
            {
                effect.set_param(command.param, command.value);
            }
        }
    }

    /// Evaluates every non-empty lane at `beat` and applies it to the matching
    /// node. Gain/pan overrides are stored for the mix stage later in the block.
    fn apply_automation(&mut self, lanes: &[AutomationLane], beat: f64) {
        self.track_gain_automation.fill(None);
        self.track_pan_automation.fill(None);
        for lane in lanes {
            if lane.points.is_empty() {
                continue;
            }
            let Some(value) = lane.value_at(beat) else {
                continue;
            };
            match lane.target {
                AutomationTarget::TrackGain { track } => {
                    if let Some(&index) = self.track_indexes.get(&track)
                        && let Some(slot) = self.track_gain_automation.get_mut(index)
                    {
                        *slot = Some(value);
                    }
                }
                AutomationTarget::TrackPan { track } => {
                    if let Some(&index) = self.track_indexes.get(&track)
                        && let Some(slot) = self.track_pan_automation.get_mut(index)
                    {
                        *slot = Some(value);
                    }
                }
                AutomationTarget::Effect { slot, param, .. } => {
                    match self.slot_locations.get(&slot).copied() {
                        Some(SlotLocation::Track { index, chain_slot }) => {
                            if let Some(effect) = self
                                .tracks
                                .get_mut(index)
                                .and_then(|node| node.chain.get_mut(chain_slot))
                            {
                                effect.set_parameter(param, value);
                            }
                        }
                        Some(SlotLocation::Master { chain_slot }) => {
                            if let Some(effect) = self.master_chain.get_mut(chain_slot) {
                                effect.set_parameter(param, value);
                            }
                        }
                        Some(SlotLocation::Instrument { index }) => {
                            if let Some(instrument) = self
                                .tracks
                                .get_mut(index)
                                .and_then(|node| node.layout.instrument.as_mut())
                            {
                                instrument.set_parameter(param, value);
                            }
                        }
                        None => {}
                    }
                }
            }
        }
    }

    /// Peak meters indexed by the processor's filtered track layout.
    pub fn track_peaks(&self) -> TrackPeakMeters {
        Arc::clone(&self.track_peaks)
    }

    /// Hand the analysis receiver to the UI.  May only be called once, before
    /// the processor is moved into the audio callback.
    pub fn take_analysis_consumer(&mut self) -> Option<Consumer<AnalysisFrame>> {
        self.analysis_consumer.take()
    }

    /// Producer used by the UI to play live MIDI into instrument tracks.
    pub fn take_live_midi_producer(&mut self) -> Option<Producer<LiveMidiCommand>> {
        self.live_midi_producer.take()
    }

    fn drain_live_midi(&mut self) {
        self.live_commands.clear();
        while let Ok(command) = self.live_midi_consumer.pop() {
            if self.live_commands.len() == self.live_commands.capacity() {
                break;
            }
            self.live_commands.push(command);
        }
    }

    /// Clears every instrument's note bookkeeping and queues All-Notes-Off.
    ///
    /// The queued events are drained by the next [`Self::render_block`], which
    /// still runs (live-only) while the transport is paused, so the plugin
    /// receives CC 123 even though no clip is rendered.
    fn reset_instruments(&mut self) {
        for node in &mut self.tracks {
            if let Some(instrument) = node.layout.instrument.as_mut() {
                instrument.reset_notes();
            }
        }
    }

    fn emit_analysis(&mut self, track: Option<usize>, frames: usize) {
        if frames == 0 {
            return;
        }
        self.analysis_counter = self.analysis_counter.wrapping_add(1);
        if !self.analysis_counter.is_multiple_of(3) {
            return;
        }
        let chains = match track {
            Some(index) => self.tracks.get(index).map(|node| node.chain.as_slice()),
            None => Some(self.master_chain.as_slice()),
        };
        let Some(chains) = chains else {
            return;
        };
        for (slot, chain) in chains.iter().enumerate() {
            let ChainEffect::Builtin { effect, .. } = chain else {
                continue;
            };
            if let Some(frame) = analysis_frame(track, slot, effect.as_ref()) {
                let _ = self.analysis_producer.push(frame);
            }
        }
    }

    /// Shared read-only per-block context passed to parallel track workers.
    fn process_and_mix_track_node(
        index: usize,
        node: &mut TrackNode,
        ctx: &BlockRenderContext<'_>,
    ) -> Result<(), String> {
        let samples = ctx.frames * 2;
        let buffer = &mut node.buffer[..samples];
        if let Some(instrument) = node.layout.instrument.as_mut() {
            let track_id = node.layout.id;
            for command in ctx.live.iter().filter(|command| command.track == track_id) {
                instrument.handle_live(command.message);
            }
            let clips = ctx
                .midi_clips
                .and_then(|clips| clips.get(&track_id))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            buffer.fill(0.0);
            instrument.process(
                buffer,
                ctx.frames,
                ctx.playhead,
                clips,
                ctx.samples_per_beat,
            )?;
        } else if ctx.midi_clips.is_some() && node.layout.kind != TrackKind::Bus {
            render_track_source(ctx.snapshot, index, ctx.playhead, ctx.frames, buffer);
        }
        for effect in &mut node.chain {
            effect.process(buffer, ctx.frames)?;
        }

        let (mut gain_db, mut pan) = ctx
            .snapshot
            .tracks
            .get(index)
            .map(|track| (track.gain_db, track.pan))
            .unwrap_or((0.0, 0.0));
        if let Some(value) = ctx.gain_automation[index] {
            gain_db = value;
        }
        if let Some(value) = ctx.pan_automation[index] {
            pan = value;
        }
        let gain = db_to_linear(gain_db);
        let (left, right) = pan_gains(pan);
        let target = [gain, left, right];
        // Static settings repeat the same target every block, so the fast
        // path below stays bit-identical to the old constant multiply.
        let start = node.applied_mix.unwrap_or(target);
        node.applied_mix = Some(target);
        let mut peak = 0.0f32;
        if start == target {
            let factor = [gain * left, gain * right];
            for frame in 0..ctx.frames {
                buffer[frame * 2] *= factor[0];
                buffer[frame * 2 + 1] *= factor[1];
                peak = peak
                    .max(buffer[frame * 2].abs())
                    .max(buffer[frame * 2 + 1].abs());
            }
        } else {
            let step = [
                (target[0] - start[0]) / ctx.frames as f32,
                (target[1] - start[1]) / ctx.frames as f32,
                (target[2] - start[2]) / ctx.frames as f32,
            ];
            for frame in 0..ctx.frames {
                let position = (frame + 1) as f32;
                let frame_gain = start[0] + step[0] * position;
                let frame_left = start[1] + step[1] * position;
                let frame_right = start[2] + step[2] * position;
                buffer[frame * 2] *= frame_gain * frame_left;
                buffer[frame * 2 + 1] *= frame_gain * frame_right;
                peak = peak
                    .max(buffer[frame * 2].abs())
                    .max(buffer[frame * 2 + 1].abs());
            }
        }
        let track_peak = &ctx.track_peaks[index];
        let previous = f32::from_bits(track_peak.load(Ordering::Relaxed));
        track_peak.store(peak.max(previous * 0.85).to_bits(), Ordering::Relaxed);
        if node.compensation_delay > 0 {
            apply_delay(&mut node.delay_line, buffer, node.compensation_delay);
        }
        Ok(())
    }

    /// Shared render path for [`ProjectProcessorTrait::process`] and
    /// [`ProjectProcessorTrait::process_live`].
    ///
    /// `render_clips` selects the transport-driven path.  When it is `false`
    /// (transport stopped) only live MIDI is rendered: no timeline clips and no
    /// playhead movement, but automation, track gains, inserts and the master
    /// chain still run at the frozen `playhead`.
    fn render_block(
        &mut self,
        snapshot: &MixSnapshot,
        playhead: i64,
        out: &mut [f32],
        frames: usize,
        render_clips: bool,
    ) -> Result<(), String> {
        let frames = frames.min(self.max_block);
        if frames == 0 {
            return Ok(());
        }
        // Pausing or stopping switches from the clip path to the live-only
        // path.  Reset every instrument exactly at that boundary so a note
        // that was held when the transport froze receives its All-Notes-Off
        // and does not block the note-on after resuming.
        if !render_clips && self.was_rendering_clips {
            self.reset_instruments();
        }
        self.was_rendering_clips = render_clips;
        self.drain_params();
        self.drain_live_midi();
        let mut live = std::mem::take(&mut self.live_commands);
        let midi_clips = render_clips.then(|| self.midi_clips.load());
        let lanes = self.automation.load();
        let lanes: &[AutomationLane] = &lanes;
        let beat = playhead as f64 / self.samples_per_beat;
        self.apply_automation(lanes, beat);
        let samples = frames * 2;
        for node in &mut self.tracks {
            node.buffer[..samples].fill(0.0);
        }
        self.master_buffer[..samples].fill(0.0);

        for level_idx in 0..self.levels.len() {
            let mut active_count = 0usize;
            let mut external_count = 0usize;
            for &index in &self.levels[level_idx] {
                let muted = snapshot
                    .tracks
                    .get(index)
                    .map(|track| track.muted)
                    .unwrap_or(true);
                if !muted {
                    active_count += 1;
                    if self.tracks[index].has_external_dsp {
                        external_count += 1;
                    }
                }
            }
            if active_count == 0 {
                continue;
            }

            let run_parallel = active_count >= 2 && (external_count >= 2 || active_count >= 4);
            {
                let block_ctx = BlockRenderContext {
                    snapshot,
                    playhead,
                    frames,
                    samples_per_beat: self.samples_per_beat,
                    live: &live,
                    midi_clips: midi_clips.as_ref().map(|clips| &***clips),
                    gain_automation: &self.track_gain_automation,
                    pan_automation: &self.track_pan_automation,
                    track_peaks: &self.track_peaks,
                };
                if run_parallel {
                    audio_worker_pool().install(|| {
                        self.tracks
                            .par_iter_mut()
                            .enumerate()
                            .filter(|(index, node)| {
                                node.level == level_idx
                                    && !snapshot
                                        .tracks
                                        .get(*index)
                                        .map(|track| track.muted)
                                        .unwrap_or(true)
                            })
                            .try_for_each(|(index, node)| {
                                Self::process_and_mix_track_node(index, node, &block_ctx)
                            })
                    })?;
                } else {
                    for level_pos in 0..self.levels[level_idx].len() {
                        let index = self.levels[level_idx][level_pos];
                        let muted = snapshot
                            .tracks
                            .get(index)
                            .map(|track| track.muted)
                            .unwrap_or(true);
                        if muted {
                            continue;
                        }
                        Self::process_and_mix_track_node(
                            index,
                            &mut self.tracks[index],
                            &block_ctx,
                        )?;
                    }
                }
            }

            // Sum completed level outputs into destination buses or master, and emit
            // lock-free UI analysis frames sequentially.
            for level_pos in 0..self.levels[level_idx].len() {
                let index = self.levels[level_idx][level_pos];
                let muted = snapshot
                    .tracks
                    .get(index)
                    .map(|track| track.muted)
                    .unwrap_or(true);
                if muted {
                    continue;
                }
                self.emit_analysis(Some(index), frames);
                if let Some(destination) = self.tracks[index].layout.output {
                    add_track_buffers(&mut self.tracks, index, destination, frames);
                } else {
                    let src = &self.tracks[index].buffer[..samples];
                    for frame in 0..frames {
                        self.master_buffer[frame * 2] += src[frame * 2];
                        self.master_buffer[frame * 2 + 1] += src[frame * 2 + 1];
                    }
                }
            }
        }

        for effect in &mut self.master_chain {
            effect.process(&mut self.master_buffer[..samples], frames)?;
        }
        self.emit_analysis(None, frames);
        out[..samples].copy_from_slice(&self.master_buffer[..samples]);
        live.clear();
        self.live_commands = live;
        Ok(())
    }
}

struct BlockRenderContext<'a> {
    snapshot: &'a MixSnapshot,
    playhead: i64,
    frames: usize,
    samples_per_beat: f64,
    live: &'a [LiveMidiCommand],
    midi_clips: Option<&'a HashMap<TrackId, Vec<MidiClip>>>,
    gain_automation: &'a [Option<f32>],
    pan_automation: &'a [Option<f32>],
    track_peaks: &'a [AtomicU32],
}

fn add_track_buffers(tracks: &mut [TrackNode], source: usize, destination: usize, frames: usize) {
    if source == destination {
        return;
    }
    let (source_node, destination_node) = if source < destination {
        let (left, right) = tracks.split_at_mut(destination);
        (&left[source], &mut right[0])
    } else {
        let (left, right) = tracks.split_at_mut(source);
        (&right[0], &mut left[destination])
    };
    let source_slice = &source_node.buffer;
    let destination_slice = &mut destination_node.buffer;
    for frame in 0..frames {
        destination_slice[frame * 2] += source_slice[frame * 2];
        destination_slice[frame * 2 + 1] += source_slice[frame * 2 + 1];
    }
}

impl ProjectProcessorTrait for ProjectProcessor {
    fn process(
        &mut self,
        snapshot: &MixSnapshot,
        playhead: i64,
        out: &mut [f32],
        frames: usize,
    ) -> Result<(), String> {
        self.render_block(snapshot, playhead, out, frames, true)
    }

    fn process_live(
        &mut self,
        snapshot: &MixSnapshot,
        playhead: i64,
        out: &mut [f32],
        frames: usize,
    ) -> Result<(), String> {
        self.render_block(snapshot, playhead, out, frames, false)
    }

    fn latency_samples(&self) -> usize {
        self.latency
    }

    fn name(&self) -> &str {
        "Klyntone Project Processor"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix::{MixSnapshot, TrackMix};
    use klyntone_core::{MidiClip, MidiNote, PluginSlotId, Project, TrackKind};

    fn dc_snapshot(value: f32) -> MixSnapshot {
        use crate::mix::ClipMix;
        use std::sync::Arc;
        let mut track = TrackMix::default();
        track.clips.push(ClipMix {
            start: 0,
            offset: 0,
            duration: 48_000,
            fade_in: 0,
            fade_out: 0,
            gain_db: 0.0,
            volume_envelope: Vec::new(),
            pan_envelope: Vec::new(),
            channels: 1,
            pcm: Arc::new(vec![value; 48_000]),
        });
        MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![track],
        }
    }

    fn gain_slot(db: f32) -> EffectSlot {
        let mut params = std::collections::BTreeMap::new();
        params.insert(0, db);
        EffectSlot {
            id: PluginSlotId::new(),
            name: "Gain / Trim".to_string(),
            format: PluginFormat::Builtin,
            path: std::path::PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some("gain".to_string()),
            params,
        }
    }

    fn pitch_shifter_slot() -> EffectSlot {
        EffectSlot {
            id: PluginSlotId::new(),
            name: "Pitch Shifter".to_string(),
            format: PluginFormat::Builtin,
            path: std::path::PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some("pitch_shifter".to_string()),
            params: std::collections::BTreeMap::new(),
        }
    }

    /// Declared latency of `pitch_shifter` at 0 semitones.
    ///
    /// At `Semitones = 0` and `Mix = 1` the effect is an exact delay of
    /// [`BuiltinEffect::latency_samples`] samples, which makes it suitable for
    /// verifying alignment (see the DSP tests in `klyntone-dsp`).
    fn pitch_shifter_latency(sample_rate: u32, max_block: usize) -> usize {
        let effect = create("pitch_shifter", sample_rate as f32, 2, max_block)
            .expect("pitch_shifter should be a built-in effect");
        let latency = effect.latency_samples();
        assert!(latency > 0, "pitch_shifter should declare latency");
        latency
    }

    pub(super) fn impulse_track(position: usize) -> TrackMix {
        use crate::mix::ClipMix;
        use std::sync::Arc;
        let mut pcm = vec![0.0f32; 48_000];
        pcm[position] = 1.0;
        let mut track = TrackMix::default();
        track.clips.push(ClipMix {
            start: 0,
            offset: 0,
            duration: 48_000,
            fade_in: 0,
            fade_out: 0,
            gain_db: 0.0,
            volume_envelope: Vec::new(),
            pan_envelope: Vec::new(),
            channels: 1,
            pcm: Arc::new(pcm),
        });
        track
    }

    pub(super) fn render_blocks(
        processor: &mut ProjectProcessor,
        snapshot: &MixSnapshot,
        blocks: usize,
        block: usize,
    ) -> Vec<f32> {
        let mut output = vec![0.0f32; blocks * block * 2];
        for index in 0..blocks {
            let offset = index * block;
            processor
                .process(
                    snapshot,
                    offset as i64,
                    &mut output[offset * 2..(offset + block) * 2],
                    block,
                )
                .unwrap();
        }
        output
    }

    fn peak_index(output: &[f32]) -> usize {
        output
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                a[0].abs()
                    .max(a[1].abs())
                    .total_cmp(&b[0].abs().max(b[1].abs()))
            })
            .map(|(index, _)| index)
            .unwrap_or(0)
    }

    fn assert_silent_before(output: &[f32], limit: usize) {
        for index in 0..limit {
            assert!(
                output[index * 2].abs() < 1e-4 && output[index * 2 + 1].abs() < 1e-4,
                "unexpected energy at sample {index}: {:?}",
                &output[index * 2..index * 2 + 2]
            );
        }
    }

    #[test]
    fn builtin_track_insert_changes_level() {
        let mut dry_project = Project::new("dry", 48_000);
        let dry_track = dry_project.add_track(TrackKind::Audio, "Audio");
        let mut wet_project = Project::new("wet", 48_000);
        let wet_track = wet_project.add_track(TrackKind::Audio, "Audio");
        wet_project
            .track_mut(wet_track)
            .unwrap()
            .effects
            .push(gain_slot(-6.0));

        let (mut dry, _) = ProjectProcessor::new(&dry_project, 1024).unwrap();
        let (mut wet, _) = ProjectProcessor::new(&wet_project, 1024).unwrap();
        let snapshot = dc_snapshot(0.5);
        let mut dry_buffer = vec![0.0f32; 512];
        let mut wet_buffer = vec![0.0f32; 512];
        for block in 0..20 {
            let playhead = block * 256;
            dry.process(&snapshot, playhead, &mut dry_buffer, 256)
                .unwrap();
            wet.process(&snapshot, playhead, &mut wet_buffer, 256)
                .unwrap();
        }
        let dry_peak = dry_buffer[0].abs();
        let wet_peak = wet_buffer[0].abs();
        assert!(dry_peak > 0.01, "dry={dry_peak}");
        assert!(
            (wet_peak / dry_peak - 0.5012).abs() < 0.02,
            "dry={dry_peak} wet={wet_peak} ratio={}",
            wet_peak / dry_peak
        );
        let _ = (dry_track, wet_track);
    }

    #[test]
    fn bus_routing_sums_children() {
        let mut project = Project::new("bus", 48_000);
        let audio = project.add_track(TrackKind::Audio, "Audio");
        let bus = project.add_track(TrackKind::Bus, "Bus");
        project.set_track_output(audio, Some(bus)).unwrap();
        project
            .track_mut(bus)
            .unwrap()
            .effects
            .push(gain_slot(-6.0));
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        let mut snapshot = dc_snapshot(0.5);
        snapshot.tracks.push(TrackMix::default());
        let mut buffer = vec![0.0f32; 512];
        for block in 0..20 {
            processor
                .process(&snapshot, block * 256, &mut buffer, 256)
                .unwrap();
        }
        assert!(buffer.iter().all(|sample| sample.is_finite()));
        assert!(
            buffer[0].abs() > 0.01,
            "bus routing produced silence: {}",
            buffer[0]
        );
    }

    #[test]
    fn builtin_master_insert_changes_level() {
        let mut dry_project = Project::new("dry", 48_000);
        dry_project.add_track(TrackKind::Audio, "Audio");
        let mut wet_project = Project::new("wet", 48_000);
        wet_project.add_track(TrackKind::Audio, "Audio");
        wet_project.master_effects.push(gain_slot(-6.0));

        let (mut dry, _) = ProjectProcessor::new(&dry_project, 1024).unwrap();
        let (mut wet, _) = ProjectProcessor::new(&wet_project, 1024).unwrap();
        let snapshot = dc_snapshot(0.5);
        let mut dry_buffer = vec![0.0f32; 512];
        let mut wet_buffer = vec![0.0f32; 512];
        for block in 0..20 {
            let playhead = block * 256;
            dry.process(&snapshot, playhead, &mut dry_buffer, 256)
                .unwrap();
            wet.process(&snapshot, playhead, &mut wet_buffer, 256)
                .unwrap();
        }
        let dry_peak = dry_buffer[0].abs();
        let wet_peak = wet_buffer[0].abs();
        assert!(dry_peak > 0.01, "dry={dry_peak}");
        assert!(
            (wet_peak / dry_peak - 0.5012).abs() < 0.02,
            "dry={dry_peak} wet={wet_peak} ratio={}",
            wet_peak / dry_peak
        );
    }

    #[test]
    fn spectrum_insert_emits_analysis_frames() {
        let mut project = Project::new("analysis", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        project.track_mut(track).unwrap().effects.push(EffectSlot {
            id: PluginSlotId::new(),
            name: "Spectrum".to_string(),
            format: PluginFormat::Builtin,
            path: std::path::PathBuf::new(),
            bypassed: false,
            state_path: None,
            builtin: Some("spectrum".to_string()),
            params: std::collections::BTreeMap::new(),
        });
        let (mut processor, _) = ProjectProcessor::new(&project, 512).unwrap();
        let mut analysis = processor.take_analysis_consumer().unwrap();
        let snapshot = dc_snapshot(0.25);
        let mut buffer = vec![0.0f32; 512];
        for block in 0..12 {
            processor
                .process(&snapshot, block * 256, &mut buffer, 256)
                .unwrap();
        }
        let mut frame = None;
        while let Ok(next) = analysis.pop() {
            frame = Some(next);
        }
        let frame = frame.expect("spectrum produced no analysis frame");
        assert_eq!(frame.track, Some(0));
        assert_eq!(frame.slot, 0);
        assert_eq!(frame.bins as usize, ANALYSIS_BINS);
        assert!(frame.spectrum.iter().all(|value| value.is_finite()));
        assert!(frame.spectrum.iter().any(|value| *value > 0.0));
    }

    #[test]
    fn compensation_aligns_direct_and_latent_tracks() {
        let mut project = Project::new("pdc", 48_000);
        project.add_track(TrackKind::Audio, "Dry");
        let wet = project.add_track(TrackKind::Audio, "Wet");
        project
            .track_mut(wet)
            .unwrap()
            .effects
            .push(pitch_shifter_slot());

        let declared = pitch_shifter_latency(48_000, 1024);
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        assert_eq!(processor.latency_samples(), declared);

        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![impulse_track(0), impulse_track(0)],
        };
        let block = 512;
        let blocks = declared / block + 3;
        let output = render_blocks(&mut processor, &snapshot, blocks, block);

        let peak = peak_index(&output);
        assert_eq!(
            peak, declared,
            "the dry track should be delayed to meet the wet one at the master input"
        );
        assert_silent_before(&output, declared);
        let expected = 2.0 * 0.5f32.sqrt();
        assert!(
            (output[peak * 2] - expected).abs() < 0.05,
            "aligned impulse = {}, expected {expected}",
            output[peak * 2]
        );
    }

    #[test]
    fn compensation_aligns_direct_and_latent_track_through_bus() {
        let mut project = Project::new("pdc-bus", 48_000);
        project.add_track(TrackKind::Audio, "Dry");
        let wet = project.add_track(TrackKind::Audio, "Wet");
        let bus = project.add_track(TrackKind::Bus, "Bus");
        project.set_track_output(wet, Some(bus)).unwrap();
        project
            .track_mut(wet)
            .unwrap()
            .effects
            .push(pitch_shifter_slot());

        let declared = pitch_shifter_latency(48_000, 1024);
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        assert_eq!(processor.latency_samples(), declared);

        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![impulse_track(0), impulse_track(0), TrackMix::default()],
        };
        let block = 512;
        let blocks = declared / block + 3;
        let output = render_blocks(&mut processor, &snapshot, blocks, block);

        let peak = peak_index(&output);
        assert_eq!(
            peak, declared,
            "the dry track should be delayed to meet the bus output at the master"
        );
        assert_silent_before(&output, declared);
        // The wet path is panned once on its own track and again at the bus,
        // so it contributes 0.5 while the direct track contributes 0.5^0.5.
        let expected = 0.5f32.sqrt() + 0.5;
        assert!(
            (output[peak * 2] - expected).abs() < 0.05,
            "aligned impulse = {}, expected {expected}",
            output[peak * 2]
        );
    }

    #[test]
    fn compensation_aligns_through_latent_bus_insert() {
        let mut project = Project::new("pdc-bus-insert", 48_000);
        project.add_track(TrackKind::Audio, "Dry");
        let wet = project.add_track(TrackKind::Audio, "Wet");
        let bus = project.add_track(TrackKind::Bus, "Bus");
        project.set_track_output(wet, Some(bus)).unwrap();
        project
            .track_mut(wet)
            .unwrap()
            .effects
            .push(pitch_shifter_slot());
        project
            .track_mut(bus)
            .unwrap()
            .effects
            .push(pitch_shifter_slot());

        let declared = pitch_shifter_latency(48_000, 1024);
        let total = declared.saturating_mul(2);
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        assert_eq!(
            processor.latency_samples(),
            total,
            "bus latency is the child maximum plus its own inserts"
        );

        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![impulse_track(0), impulse_track(0), TrackMix::default()],
        };
        let block = 512;
        let blocks = total / block + 3;
        let output = render_blocks(&mut processor, &snapshot, blocks, block);

        let peak = peak_index(&output);
        assert_eq!(
            peak, total,
            "both paths should be aligned at the master input"
        );
        assert_silent_before(&output, total);
        // Same double pan stage as the plain bus test.
        let expected = 0.5f32.sqrt() + 0.5;
        assert!(
            (output[peak * 2] - expected).abs() < 0.05,
            "aligned impulse = {}, expected {expected}",
            output[peak * 2]
        );
    }

    #[test]
    fn master_insert_latency_is_reported_and_uniform() {
        let mut project = Project::new("pdc-master", 48_000);
        project.add_track(TrackKind::Audio, "Audio");
        project.master_effects.push(pitch_shifter_slot());

        let declared = pitch_shifter_latency(48_000, 1024);
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        assert_eq!(
            processor.latency_samples(),
            declared,
            "master input delay plus master chain latency"
        );

        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![impulse_track(0)],
        };
        let block = 512;
        let blocks = declared / block + 3;
        let output = render_blocks(&mut processor, &snapshot, blocks, block);
        assert_eq!(peak_index(&output), declared);
        assert_silent_before(&output, declared);
    }

    #[test]
    fn zero_and_bypassed_latency_keep_output_unshifted() {
        let mut project = Project::new("zero", 48_000);
        project.add_track(TrackKind::Audio, "Audio");
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        assert_eq!(processor.latency_samples(), 0);
        assert!(
            processor
                .tracks
                .iter()
                .all(|node| node.compensation_delay == 0)
        );
        assert!(
            processor
                .tracks
                .iter()
                .all(|node| node.delay_line.capacity == 0)
        );

        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![impulse_track(0)],
        };
        let output = render_blocks(&mut processor, &snapshot, 4, 512);
        assert_eq!(peak_index(&output), 0);
        assert!(output[0].abs() > 0.5);

        let mut bypassed = Project::new("bypassed", 48_000);
        let track = bypassed.add_track(TrackKind::Audio, "Audio");
        let mut slot = pitch_shifter_slot();
        slot.bypassed = true;
        bypassed.track_mut(track).unwrap().effects.push(slot);
        let (processor, _) = ProjectProcessor::new(&bypassed, 1024).unwrap();
        assert_eq!(
            processor.latency_samples(),
            0,
            "bypassed inserts do not delay the signal"
        );
    }

    #[test]
    fn builtin_parameter_automation_changes_level() {
        let mut project = Project::new("automation-gain", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        let slot = gain_slot(-12.0);
        let slot_id = slot.id;
        project.track_mut(track).unwrap().effects.push(slot);
        let mut lane = AutomationLane::new(
            AutomationTarget::Effect {
                track: Some(track),
                slot: slot_id,
                param: 0,
            },
            "Ganancia",
        );
        lane.set_point(0.0, -12.0);
        lane.set_point(1.0, 0.0);
        project.automation.push(lane);

        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        let snapshot = dc_snapshot(0.5);
        let mut buffer = vec![0.0f32; 512];
        // Re-evaluate at a fixed beat so the 20 ms gain smoothing settles.
        for _ in 0..20 {
            processor.process(&snapshot, 0, &mut buffer, 256).unwrap();
        }
        let quiet = buffer[0].abs();
        for _ in 0..20 {
            processor
                .process(&snapshot, 24_000, &mut buffer, 256)
                .unwrap();
        }
        let loud = buffer[0].abs();
        assert!(quiet > 0.01, "quiet={quiet}");
        assert!(
            (quiet / loud - 0.2512).abs() < 0.02,
            "quiet={quiet} loud={loud} ratio={}",
            quiet / loud
        );
    }

    #[test]
    fn track_gain_automation_overrides_snapshot() {
        let mut project = Project::new("automation-track", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        let mut lane = AutomationLane::new(AutomationTarget::TrackGain { track }, "Volumen");
        lane.set_point(0.0, -12.0);
        lane.set_point(1.0, 0.0);
        project.automation.push(lane);

        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        let snapshot = dc_snapshot(0.5);
        let mut buffer = vec![0.0f32; 512];
        processor.process(&snapshot, 0, &mut buffer, 256).unwrap();
        // Gain changes ramp across the block to avoid a click, so the block's
        // final frame carries the new value (the first one continues the
        // previous block).
        let quiet = buffer[510].abs();
        processor
            .process(&snapshot, 24_000, &mut buffer, 256)
            .unwrap();
        let loud = buffer[510].abs();
        assert!(quiet > 0.01, "quiet={quiet}");
        assert!(
            (quiet / loud - 0.2512).abs() < 0.02,
            "quiet={quiet} loud={loud} ratio={}",
            quiet / loud
        );
    }

    #[test]
    fn automation_store_updates_without_rebuilding_processor() {
        let mut project = Project::new("automation-store", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        let store = processor.automation_store();
        let snapshot = dc_snapshot(0.5);
        let mut buffer = vec![0.0f32; 512];

        let lane = |gain_db: f32| {
            let mut lane = AutomationLane::new(AutomationTarget::TrackGain { track }, "Volumen");
            lane.set_point(0.0, gain_db);
            lane
        };

        store.store(Arc::new(vec![lane(-12.0)]));
        processor.process(&snapshot, 0, &mut buffer, 256).unwrap();
        let quiet = buffer[510].abs();
        store.store(Arc::new(vec![lane(0.0)]));
        processor.process(&snapshot, 0, &mut buffer, 256).unwrap();
        let loud = buffer[510].abs();
        assert!(quiet > 0.01, "quiet={quiet}");
        assert!(
            (quiet / loud - 0.2512).abs() < 0.02,
            "quiet={quiet} loud={loud} ratio={}",
            quiet / loud
        );
    }

    #[test]
    fn midi_clip_store_updates_without_rebuilding_processor() {
        let mut project = Project::new("midi-store", 48_000);
        let track = project.add_track(TrackKind::Instrument, "Instrumento");
        let mut clip = MidiClip::new("Demo", 0, 96_000);
        clip.notes.push(MidiNote::new(60, 100, 0.0, 1.0));
        project.add_midi_clip(track, clip.clone()).unwrap();

        let (processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        assert_eq!(processor.midi_clips_for(track), vec![clip.clone()]);

        let store = processor.midi_clip_store();
        clip.notes[0].pitch = 72;
        store.store(Arc::new(std::collections::HashMap::from([(
            track,
            vec![clip.clone()],
        )])));
        assert_eq!(processor.midi_clips_for(track), vec![clip]);
    }

    #[test]
    fn live_note_produces_audio_with_transport_stopped() {
        let path = std::path::Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let mut project = Project::new("live-vsti", 48_000);
        let track_id = project.add_track(TrackKind::Instrument, "Instrumento");
        if let Some(track) = project.track_mut(track_id) {
            track.instrument = Some(EffectSlot {
                id: PluginSlotId::new(),
                name: "ZynAddSubFX".to_string(),
                format: PluginFormat::Vst2,
                path: path.to_path_buf(),
                bypassed: false,
                state_path: None,
                builtin: None,
                params: std::collections::BTreeMap::new(),
            });
        }
        let (mut processor, _param_producer) = ProjectProcessor::new(&project, 1024).unwrap();
        let mut live_producer = processor
            .take_live_midi_producer()
            .expect("the processor exposes a live MIDI producer");
        live_producer
            .push(LiveMidiCommand {
                track: track_id,
                message: LiveMidiMessage::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 100,
                },
            })
            .unwrap();

        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![TrackMix::default()],
        };
        // Transport stopped: `process_live` runs at a frozen playhead.
        let mut buffer = vec![0.0f32; 1024];
        let mut peak = 0.0f32;
        for _ in 0..8 {
            processor
                .process_live(&snapshot, 0, &mut buffer, 512)
                .unwrap();
            peak = buffer
                .iter()
                .fold(peak, |peak, sample| peak.max(sample.abs()));
        }
        assert!(
            peak.is_finite(),
            "the live instrument produced non-finite audio"
        );
        assert!(
            peak > 1e-5,
            "a live NoteOn with the transport stopped produced silence"
        );
    }

    #[test]
    fn live_path_ignores_audio_clips() {
        let mut project = Project::new("live-audio", 48_000);
        project.add_track(TrackKind::Audio, "Audio");
        let (mut processor, _) = ProjectProcessor::new(&project, 1024).unwrap();
        let snapshot = dc_snapshot(0.5);
        let mut buffer = vec![0.0f32; 512];
        processor
            .process_live(&snapshot, 0, &mut buffer, 256)
            .unwrap();
        assert!(
            buffer.iter().all(|sample| sample.abs() < 1e-6),
            "the live-only path played an audio clip while stopped"
        );
    }

    #[test]
    fn all_notes_off_clears_every_active_pitch() {
        let mut active = [true; 128];
        clear_active_notes(&mut active);
        assert!(
            active.iter().all(|active| !*active),
            "the reset helper left a pitch marked as active"
        );
    }

    fn vst2_active(processor: &ProjectProcessor) -> &[bool; 128] {
        match processor.tracks[0]
            .layout
            .instrument
            .as_ref()
            .expect("the track has an instrument")
        {
            InstrumentProcessor::Vst2(instrument) => &instrument.active,
            InstrumentProcessor::Vst3(_) => panic!("the test track must use VST2"),
        }
    }

    #[test]
    fn pausing_clears_active_notes_and_resuming_plays_them_again() {
        let path = std::path::Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let mut project = Project::new("pause-reset", 48_000);
        let track_id = project.add_track(TrackKind::Instrument, "Instrumento");
        let mut clip = MidiClip::new("Demo", 0, 96_000);
        clip.notes.push(MidiNote::new(60, 100, 0.0, 4.0));
        project.add_midi_clip(track_id, clip).unwrap();
        if let Some(track) = project.track_mut(track_id) {
            track.instrument = Some(EffectSlot {
                id: PluginSlotId::new(),
                name: "ZynAddSubFX".to_string(),
                format: PluginFormat::Vst2,
                path: path.to_path_buf(),
                bypassed: false,
                state_path: None,
                builtin: None,
                params: std::collections::BTreeMap::new(),
            });
        }
        let (mut processor, _producer) = ProjectProcessor::new(&project, 1024).unwrap();
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![TrackMix::default()],
        };
        let mut buffer = vec![0.0f32; 1024];

        // Playback starts in the middle of a long note: the clip path sends
        // Note-On and marks pitch 60 as active.
        processor.process(&snapshot, 0, &mut buffer, 512).unwrap();
        assert!(
            vst2_active(&processor)[60],
            "the timeline note was not marked as active"
        );

        // Pause: the engine switches to the live-only path at the frozen
        // playhead.  The instrument must forget the note it was holding.
        processor
            .process_live(&snapshot, 0, &mut buffer, 512)
            .unwrap();
        assert!(
            vst2_active(&processor).iter().all(|active| !*active),
            "pausing left active notes in the instrument"
        );

        // Resume from the same playhead: the clip must be retriggered and
        // produce audio again.
        let mut peak = 0.0f32;
        for block in 0..30 {
            processor
                .process(&snapshot, block * 512, &mut buffer, 512)
                .unwrap();
            peak = buffer
                .iter()
                .fold(peak, |peak, sample| peak.max(sample.abs()));
        }
        assert!(
            vst2_active(&processor)[60],
            "resuming did not mark the timeline note as active"
        );
        assert!(
            peak > 1e-5,
            "the timeline note was silent after resuming playback"
        );
    }

    #[test]
    fn vst2_instrument_produces_audio_when_available() {
        let path = std::path::Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let mut project = Project::new("vsti", 48_000);
        let track_id = project.add_track(TrackKind::Instrument, "Instrumento");
        let mut clip = MidiClip::new("Demo", 0, 96_000);
        clip.notes.push(MidiNote::new(60, 100, 0.0, 4.0));
        project.add_midi_clip(track_id, clip).unwrap();
        if let Some(track) = project.track_mut(track_id) {
            track.instrument = Some(EffectSlot {
                id: PluginSlotId::new(),
                name: "ZynAddSubFX".to_string(),
                format: PluginFormat::Vst2,
                path: path.to_path_buf(),
                bypassed: false,
                state_path: None,
                builtin: None,
                params: std::collections::BTreeMap::new(),
            });
        }
        let (mut processor, _producer) = ProjectProcessor::new(&project, 1024).unwrap();
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![TrackMix::default()],
        };
        let mut buffer = vec![0.0f32; 512];
        processor
            .process(&snapshot, 24_000, &mut buffer, 256)
            .unwrap();
        assert!(buffer.iter().all(|sample| sample.is_finite()));
        assert!(
            buffer.iter().any(|sample| sample.abs() > 1e-5),
            "the VST2 instrument produced silence"
        );
    }
}

#[cfg(test)]
mod program_change_tests {
    use super::*;
    use crate::plugin_instances::SharedVst2;

    /// Peak measured for ZynAddSubFX's factory default patch (C4, 512 frames).
    const ZYN_DEFAULT_PEAK: f32 = 0.054_640_185;

    fn zyn_path() -> &'static std::path::Path {
        std::path::Path::new("/usr/lib/vst/ZynAddSubFX.so")
    }

    fn peak(buffer: &[f32]) -> f32 {
        buffer
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    }

    /// Builds a valid bank-state blob whose part 0 instrument is 20 dB louder
    /// than the factory patch, so restoring it is audibly distinguishable.
    fn modified_zyn_state(shared: &SharedVst2) -> Vec<u8> {
        let chunk = shared.lock().get_chunk().expect("Zyn bank chunk");
        let parts: Vec<&[u8]> = chunk.split(|byte| *byte == 0).collect();
        assert!(parts.len() > 2, "unexpected Zyn chunk layout");
        let state = String::from_utf8(parts[1].to_vec()).expect("state XML");
        let modified = state.replace(
            "<par_real name=\"volume\" value=\"8.29\" exact_value=\"0x4104A3D7\" />",
            "<par_real name=\"volume\" value=\"20\" exact_value=\"0x41A00000\" />",
        );
        assert_ne!(modified, state, "Zyn state XML changed between versions");
        let mut data = vec![0u8]; // VST2_STATE_BANK
        data.extend_from_slice(parts[0]);
        data.push(0);
        data.extend_from_slice(modified.as_bytes());
        for part in &parts[2..] {
            data.push(0);
            data.extend_from_slice(part);
        }
        data
    }

    #[test]
    fn initial_program_change_requires_multiple_programs_and_no_state() {
        assert!(!should_send_initial_vst2_program_change(false, 0));
        assert!(!should_send_initial_vst2_program_change(false, 1));
        assert!(
            should_send_initial_vst2_program_change(false, 2),
            "multi-program instruments keep the Zebralette workaround"
        );
        assert!(!should_send_initial_vst2_program_change(true, 128));
    }

    #[test]
    fn single_program_instrument_does_not_emit_initial_program_change() {
        if !zyn_path().is_file() {
            return;
        }
        let shared = SharedVst2::load(zyn_path(), 48_000, 512, &std::collections::BTreeMap::new())
            .expect("load ZynAddSubFX");
        assert_eq!(shared.num_programs, 1, "Zyn declares a single program");
        let mut instrument = Vst2Instrument::new(shared, 512).expect("instrument");
        let mut buffer = vec![0.0f32; 1024];
        instrument
            .process(&mut buffer, 512, 0, &[], 0.0)
            .expect("first block");
        assert!(
            !instrument
                .events
                .iter()
                .any(|event| event.status & 0xF0 == 0xC0),
            "a single-program instrument must not receive 0xC0 0"
        );
    }

    #[test]
    fn restored_zyn_state_survives_first_block_and_note() {
        if !zyn_path().is_file() {
            return;
        }
        let shared = SharedVst2::load(zyn_path(), 48_000, 512, &std::collections::BTreeMap::new())
            .expect("load ZynAddSubFX");
        let state = modified_zyn_state(&shared);
        SharedPlugin::Vst2(shared.clone())
            .load_state(&state)
            .expect("restore Zyn state");
        assert!(shared.state_restored());

        let mut instrument = Vst2Instrument::new(shared, 512).expect("instrument");
        let mut buffer = vec![0.0f32; 1024];
        instrument
            .process(&mut buffer, 512, 0, &[], 0.0)
            .expect("first block");
        assert!(
            !instrument
                .events
                .iter()
                .any(|event| event.status & 0xF0 == 0xC0),
            "the first block destroyed the restored state with 0xC0 0"
        );

        instrument.handle_live(LiveMidiMessage::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        });
        let mut note_peak = 0.0f32;
        for block in 0..30 {
            instrument
                .process(&mut buffer, 512, block * 512, &[], 0.0)
                .expect("note block");
            note_peak = note_peak.max(peak(&buffer));
        }
        assert!(
            (note_peak - ZYN_DEFAULT_PEAK).abs() > 0.02,
            "restored preset fell back to the default peak: {note_peak}"
        );
        assert!(
            note_peak > ZYN_DEFAULT_PEAK * 1.5,
            "restored preset peak {note_peak} is not the louder 20 dB patch"
        );

        let chunk = instrument
            .shared
            .lock()
            .get_chunk()
            .expect("state after processing");
        let state = String::from_utf8_lossy(&chunk);
        assert!(
            state.contains("value=\"20\" exact_value=\"0x41A00000\""),
            "part 0 lost the restored instrument state"
        );
    }
}

#[cfg(test)]
mod lock_fallback_tests {
    use super::*;
    use crate::plugin_instances::SharedVst2;

    fn peak(buffer: &[f32]) -> f32 {
        buffer
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    }

    fn zyn_path() -> &'static std::path::Path {
        std::path::Path::new("/usr/lib/vst/ZynAddSubFX.so")
    }

    /// Builds an instrument with a sustained note and returns it with the
    /// shared instance so the test can hold the plugin lock.
    fn zyn_with_note() -> Option<(Vst2Instrument, std::sync::Arc<SharedVst2>)> {
        if !zyn_path().is_file() {
            return None;
        }
        let shared = SharedVst2::load(zyn_path(), 48_000, 512, &std::collections::BTreeMap::new())
            .expect("load ZynAddSubFX");
        let mut instrument = Vst2Instrument::new(shared.clone(), 512).expect("instrument");
        instrument.handle_live(LiveMidiMessage::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        });
        let mut buffer = vec![0.0f32; 1024];
        for block in 0..30 {
            instrument
                .process(&mut buffer, 512, block * 512, &[], 0.0)
                .expect("note block");
        }
        Some((instrument, shared))
    }

    #[test]
    fn advance_gain_ramps_without_overshoot() {
        let mut gain = 1.0f32;
        for _ in 0..16 {
            gain = advance_gain(gain, 0.0, 1.0 / 8.0);
            assert!((0.0..=1.0).contains(&gain), "gain out of range: {gain}");
        }
        assert_eq!(gain, 0.0);

        let mut gain = 0.0f32;
        for _ in 0..16 {
            gain = advance_gain(gain, 1.0, 1.0 / 8.0);
            assert!((0.0..=1.0).contains(&gain), "gain out of range: {gain}");
        }
        assert_eq!(gain, 1.0);
    }

    #[test]
    fn fallback_repeats_one_block_then_fades_out_and_in() {
        let mut fallback = LockFallback::new(512);
        let mut block = Vec::with_capacity(512 * 2);
        for _ in 0..512 {
            block.extend_from_slice(&[0.5, 0.25]);
        }
        fallback.capture(&block, 512);

        // An isolated miss (the usual 1.8 ms effEditIdle contention) repeats
        // the block at full level: no dip and no silence.
        let mut missed = vec![1.0f32; 512 * 2];
        fallback.fill_missed(&mut missed, 512);
        assert!(missed[0] > 0.4, "repeat must keep the block level");
        assert!(missed[256 * 2] > 0.4);
        assert_eq!(fallback.gain, 1.0);

        // If the plugin stays locked, the next missed block fades out.
        let mut held = vec![1.0f32; 512 * 2];
        fallback.fill_missed(&mut held, 512);
        assert!(held[0] > 0.4, "fade-out must start at full level");
        assert!(held[1] > 0.2);
        assert_eq!(held[256 * 2], 0.0, "fade-out lasts half a block");
        assert!(held[256 * 2..].iter().all(|sample| *sample == 0.0));
        assert!(fallback.gain == 0.0);

        // A third missed block stays silent while the lock is still held.
        let mut still_held = vec![1.0f32; 512 * 2];
        fallback.fill_missed(&mut still_held, 512);
        assert!(still_held.iter().all(|sample| *sample == 0.0));

        let mut resumed = vec![0.5f32; 512 * 2];
        fallback.apply_fade_in(&mut resumed, 512);
        assert!(resumed[0] > 0.0 && resumed[0] < 0.1);
        assert_eq!(resumed[511 * 2], 0.5);
        assert_eq!(fallback.gain, 1.0);

        // Once recovered the fast path leaves blocks untouched.
        fallback.apply_fade_in(&mut resumed, 512);
        assert_eq!(resumed[511 * 2], 0.5);
    }

    #[test]
    fn missed_block_repeats_the_previous_block_instead_of_silence() {
        let Some((mut instrument, shared)) = zyn_with_note() else {
            return;
        };
        assert_eq!(shared.audio_lock_misses(), 0);

        let mut buffer = vec![0.0f32; 1024];
        let guard = shared.lock();
        instrument.handle_live(LiveMidiMessage::NoteOn {
            channel: 0,
            note: 67,
            velocity: 100,
        });
        instrument
            .process(&mut buffer, 512, 30 * 512, &[], 0.0)
            .expect("block with the editor lock held");
        assert!(
            peak(&buffer) > 1e-5,
            "a missed try_lock emitted silence instead of the fallback block"
        );
        assert_eq!(shared.audio_lock_misses(), 1);
        assert_eq!(
            instrument.live_events.len(),
            1,
            "live MIDI was dropped by a missed block"
        );
        drop(guard);

        // Live MIDI sent while the lock was held must survive the gap.
        let mut resumed = vec![0.0f32; 1024];
        instrument
            .process(&mut resumed, 512, 31 * 512, &[], 0.0)
            .expect("block after the lock was released");
        assert!(
            peak(&resumed) > 1e-5,
            "the block after the lock was released produced silence"
        );
        assert!(instrument.live_events.is_empty());
        assert_eq!(shared.audio_lock_misses(), 1);
    }

    /// Deterministic version of the editor/idle contention harness: every
    /// third block is rendered while another thread owns the plugin lock.
    /// Before this fix each of those blocks was emitted as silence.
    #[test]
    fn lock_contention_produces_no_silent_fallback_blocks() {
        let Some((mut instrument, shared)) = zyn_with_note() else {
            return;
        };
        let mut buffer = vec![0.0f32; 1024];
        let mut missed = 0u64;
        let mut silent_missed = 0u64;
        for block in 0..30 {
            let hold_lock = block % 3 == 0;
            let _guard = hold_lock.then(|| shared.lock());
            instrument
                .process(&mut buffer, 512, (30 + block) * 512, &[], 0.0)
                .expect("contention block");
            if hold_lock {
                missed += 1;
                if peak(&buffer) < 1e-6 {
                    silent_missed += 1;
                }
            }
        }
        assert_eq!(missed, 10);
        assert_eq!(shared.audio_lock_misses(), missed);
        assert_eq!(
            silent_missed, 0,
            "the fallback still emitted silent blocks during lock contention"
        );
    }

    #[test]
    fn parallel_waves_render_multi_track_and_bus_cleanly() {
        let mut project = Project::new("parallel-waves", 48_000);
        let bus = project.add_track(TrackKind::Bus, "SubMix");
        for i in 0..6 {
            let t = project.add_track(TrackKind::Audio, format!("Track {i}"));
            if i < 4 {
                project.track_mut(t).unwrap().output = Some(bus);
            }
        }
        let (mut processor, _) = ProjectProcessor::new(&project, 512).unwrap();
        // Level 0 should hold the 6 leaf tracks, Level 1 should hold the bus.
        assert_eq!(processor.levels.len(), 2);
        assert_eq!(processor.levels[0].len(), 6);
        assert_eq!(processor.levels[1].len(), 1);

        let tracks = (0..7)
            .map(|i| {
                if i == 0 {
                    // Bus
                    crate::mix::TrackMix {
                        gain_db: 0.0,
                        pan: 0.0,
                        muted: false,
                        clips: Vec::new(),
                    }
                } else {
                    super::tests::impulse_track(0)
                }
            })
            .collect();
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks,
        };
        let output = super::tests::render_blocks(&mut processor, &snapshot, 2, 512);
        // Constant-power pan at 0.0 scales each stereo channel by sqrt(0.5):
        // 4 tracks through the bus (0.5 each) + 2 direct tracks (sqrt(0.5) each).
        let expected = 4.0 * 0.5 + 2.0 * std::f32::consts::FRAC_1_SQRT_2;
        assert!(
            (output[0] - expected).abs() < 1e-4,
            "got {} expected {expected}",
            output[0]
        );
    }
}
