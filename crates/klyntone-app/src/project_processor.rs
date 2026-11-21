//! Full-project real-time processor: track clips, inserts, buses and master.
//!
//! Built-in effects and external plugin chains are built on the UI thread and
//! moved into the audio callback. The processor never allocates or locks while
//! processing. Preallocated per-node delay lines compensate insert latency so
//! every path reaches the master input aligned.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use arc_swap::ArcSwap;
use arrayvec::ArrayVec;
use klyntone_audio::{
    MasterProcessor, MixSnapshot, ProjectProcessor as ProjectProcessorTrait, db_to_linear,
    pan_gains, render_track_source,
};
use klyntone_core::{
    AutomationLane, AutomationTarget, EffectSlot, MidiClip, PluginFormat, PluginSlotId, Project,
    TrackId, TrackKind,
};
use klyntone_dsp::builtin::{BuiltinEffect, create, descriptor};
use klyntone_plugin_vst2::MidiEvent as Vst2MidiEvent;
use rtrb::{Consumer, Producer, RingBuffer};
use vst3_host::{MidiChannel, MidiEvent as Vst3MidiEvent};

use crate::master_fx::MasterPluginChain;
use crate::plugin_instances::{
    PluginInstances, SharedPlugin, SharedVst2, SharedVst3, load_for_slot, vst3_buffers,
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
    midi_clips: Vec<MidiClip>,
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

struct Vst2Instrument {
    shared: std::sync::Arc<SharedVst2>,
    output_l: Vec<f32>,
    output_r: Vec<f32>,
    extra_outputs: Vec<Vec<f32>>,
    active: [bool; 128],
    events: Vec<Vst2MidiEvent>,
    live_events: Vec<Vst2MidiEvent>,
    program_sent: bool,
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
            events: Vec::with_capacity(512),
            live_events: Vec::with_capacity(128),
            program_sent: false,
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
            LiveMidiMessage::AllNotesOff { channel } => self.live_events.push(Vst2MidiEvent::new(
                0,
                0xB0 | channel_nibble(channel),
                123,
                0,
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
        let frames = frames.min(self.output_l.len());
        if frames == 0 {
            return Ok(());
        }
        self.events.clear();
        if !self.program_sent {
            self.events.push(Vst2MidiEvent::new(0, 0xC0, 0, 0));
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
        self.events.append(&mut self.live_events);
        self.events.sort_by_key(|event| event.delta_frames);
        self.output_l[..frames].fill(0.0);
        self.output_r[..frames].fill(0.0);
        for output in &mut self.extra_outputs {
            output[..frames].fill(0.0);
        }
        let Some(mut plugin) = self.shared.try_lock() else {
            // The editor is holding the plugin while Wine shows a modal dialog.
            // Keep the audio callback alive and emit silence for this block.
            return Ok(());
        };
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
        for frame in 0..frames {
            buffer[frame * 2] = self.output_l[frame];
            buffer[frame * 2 + 1] = self.output_r[frame];
        }
        Ok(())
    }
}

struct Vst3Instrument {
    shared: std::sync::Arc<SharedVst3>,
    buffers: vst3_host::audio::AudioBuffers,
    live_events: Vec<Vst3MidiEvent>,
    scheduled: Vec<(i32, Vst3MidiEvent)>,
    program_sent: bool,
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
            live_events: Vec::with_capacity(128),
            scheduled: Vec::with_capacity(256),
            program_sent: false,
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
            LiveMidiMessage::AllNotesOff { channel } => Vst3MidiEvent::ControlChange {
                channel: vst3_channel(channel),
                controller: 123,
                value: 0,
            },
        };
        self.live_events.push(event);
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
            scheduled.push((
                0,
                Vst3MidiEvent::ProgramChange {
                    channel: MidiChannel::Ch1,
                    program: 0,
                },
            ));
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
                scheduled.push((
                    on_offset,
                    Vst3MidiEvent::NoteOn {
                        channel: MidiChannel::Ch1,
                        note: note.pitch.min(127),
                        velocity: note.velocity.clamp(1, 127),
                    },
                ));
                if end >= playhead && end < block_end {
                    scheduled.push((
                        (end - playhead) as i32,
                        Vst3MidiEvent::NoteOff {
                            channel: MidiChannel::Ch1,
                            note: note.pitch.min(127),
                            velocity: 0,
                        },
                    ));
                }
            }
        }
        for event in self.live_events.drain(..) {
            scheduled.push((0, event));
        }
        scheduled.sort_by_key(|(offset, _)| *offset);
        let outputs = self.shared.outputs;
        let mut plugin = self.shared.lock();
        for (offset, event) in scheduled.drain(..) {
            plugin
                .send_midi_event_at(event, offset)
                .map_err(|error| format!("VST3 MIDI: {error}"))?;
        }
        for output in &mut self.buffers.outputs {
            output[..frames].fill(0.0);
        }
        plugin
            .process_audio(&mut self.buffers)
            .map_err(|error| format!("VST3 process: {error}"))?;
        drop(plugin);
        for frame in 0..frames {
            buffer[frame * 2] = self.buffers.outputs[0][frame];
            buffer[frame * 2 + 1] = if outputs > 1 {
                self.buffers.outputs[1][frame]
            } else {
                self.buffers.outputs[0][frame]
            };
        }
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

pub struct ProjectProcessor {
    layout: Vec<TrackLayout>,
    order: Vec<usize>,
    track_chains: Vec<Vec<ChainEffect>>,
    master_chain: Vec<ChainEffect>,
    track_buffers: Vec<Vec<f32>>,
    master_buffer: Vec<f32>,
    /// Delay applied to each node before summing it into its destination.
    compensation_delay: Vec<usize>,
    /// One preallocated delay line per node, used only when its delay is > 0.
    delay_lines: Vec<DelayLine>,
    max_block: usize,
    latency: usize,
    samples_per_beat: f64,
    track_indexes: HashMap<TrackId, usize>,
    slot_locations: HashMap<PluginSlotId, SlotLocation>,
    /// Latest automation snapshot; the UI publishes a new `Vec` atomically.
    automation: AutomationStore,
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

    fn build(
        project: &Project,
        max_block: usize,
        instances: Option<&PluginInstances>,
        automation: AutomationStore,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        let max_block = max_block.max(1);
        let mut layout = Vec::new();
        let mut track_chains = Vec::new();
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
                midi_clips: track.midi_clips.clone(),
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
        Ok((
            Self {
                layout,
                order,
                track_chains,
                master_chain,
                track_buffers: vec![vec![0.0; max_block * 2]; indexes.len()],
                master_buffer: vec![0.0; max_block * 2],
                compensation_delay,
                delay_lines,
                max_block,
                latency,
                samples_per_beat,
                track_indexes: indexes,
                slot_locations,
                automation,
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
            },
            param_producer,
        ))
    }

    fn drain_params(&mut self) {
        while let Ok(command) = self.param_consumer.pop() {
            let chain = match command.track {
                Some(index) => self.track_chains.get_mut(index),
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
                                .track_chains
                                .get_mut(index)
                                .and_then(|chain| chain.get_mut(chain_slot))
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
                                .layout
                                .get_mut(index)
                                .and_then(|layout| layout.instrument.as_mut())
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

    fn emit_analysis(&mut self, track: Option<usize>, frames: usize) {
        if frames == 0 {
            return;
        }
        self.analysis_counter = self.analysis_counter.wrapping_add(1);
        if !self.analysis_counter.is_multiple_of(3) {
            return;
        }
        let (track_chains, master_chain) = (&self.track_chains, &self.master_chain);
        let chains = match track {
            Some(index) => track_chains.get(index).map(Vec::as_slice),
            None => Some(master_chain.as_slice()),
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

    fn process_track(
        &mut self,
        index: usize,
        snapshot: &MixSnapshot,
        playhead: i64,
        frames: usize,
        live: &[LiveMidiCommand],
    ) -> Result<(), String> {
        let buffer = &mut self.track_buffers[index][..frames * 2];
        let samples_per_beat = self.samples_per_beat;
        let layout = &mut self.layout[index];
        if let Some(instrument) = layout.instrument.as_mut() {
            let track_id = layout.id;
            for command in live.iter().filter(|command| command.track == track_id) {
                instrument.handle_live(command.message);
            }
            buffer.fill(0.0);
            instrument.process(
                buffer,
                frames,
                playhead,
                &layout.midi_clips,
                samples_per_beat,
            )?;
        } else if layout.kind != TrackKind::Bus {
            render_track_source(snapshot, index, playhead, frames, buffer);
        }
        for effect in &mut self.track_chains[index] {
            effect.process(buffer, frames)?;
        }
        self.emit_analysis(Some(index), frames);
        Ok(())
    }
}

fn add_buffers(buffers: &mut [Vec<f32>], source: usize, destination: usize, frames: usize) {
    if source == destination {
        return;
    }
    let (source_slice, destination_slice) = if source < destination {
        let (left, right) = buffers.split_at_mut(destination);
        (&left[source], &mut right[0])
    } else {
        let (left, right) = buffers.split_at_mut(source);
        (&right[0], &mut left[destination])
    };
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
        let frames = frames.min(self.max_block);
        if frames == 0 {
            return Ok(());
        }
        self.drain_params();
        self.drain_live_midi();
        let mut live = std::mem::take(&mut self.live_commands);
        let lanes = self.automation.load();
        let lanes: &[AutomationLane] = &lanes;
        let beat = playhead as f64 / self.samples_per_beat;
        self.apply_automation(lanes, beat);
        let samples = frames * 2;
        for buffer in &mut self.track_buffers {
            buffer[..samples].fill(0.0);
        }
        self.master_buffer[..samples].fill(0.0);

        for order_index in 0..self.order.len() {
            let index = self.order[order_index];
            let muted = snapshot
                .tracks
                .get(index)
                .map(|track| track.muted)
                .unwrap_or(true);
            if muted {
                continue;
            }
            self.process_track(index, snapshot, playhead, frames, &live)?;
            let (mut gain_db, mut pan) = snapshot
                .tracks
                .get(index)
                .map(|track| (track.gain_db, track.pan))
                .unwrap_or((0.0, 0.0));
            if let Some(value) = self.track_gain_automation[index] {
                gain_db = value;
            }
            if let Some(value) = self.track_pan_automation[index] {
                pan = value;
            }
            let gain = db_to_linear(gain_db);
            let (left, right) = pan_gains(pan);
            let mut peak = 0.0f32;
            for frame in 0..frames {
                self.track_buffers[index][frame * 2] *= gain * left;
                self.track_buffers[index][frame * 2 + 1] *= gain * right;
                peak = peak
                    .max(self.track_buffers[index][frame * 2].abs())
                    .max(self.track_buffers[index][frame * 2 + 1].abs());
            }
            let previous = f32::from_bits(self.track_peaks[index].load(Ordering::Relaxed));
            self.track_peaks[index].store(peak.max(previous * 0.85).to_bits(), Ordering::Relaxed);
            let compensation = self.compensation_delay[index];
            if compensation > 0 {
                apply_delay(
                    &mut self.delay_lines[index],
                    &mut self.track_buffers[index][..samples],
                    compensation,
                );
            }
            if let Some(destination) = self.layout[index].output {
                add_buffers(&mut self.track_buffers, index, destination, frames);
            } else {
                for frame in 0..frames {
                    self.master_buffer[frame * 2] += self.track_buffers[index][frame * 2];
                    self.master_buffer[frame * 2 + 1] += self.track_buffers[index][frame * 2 + 1];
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
    use klyntone_audio::{MixSnapshot, TrackMix};
    use klyntone_core::{MidiClip, MidiNote, PluginSlotId, Project, TrackKind};

    fn dc_snapshot(value: f32) -> MixSnapshot {
        use klyntone_audio::ClipMix;
        use std::sync::Arc;
        let mut track = TrackMix::default();
        track.clips.push(ClipMix {
            start: 0,
            offset: 0,
            duration: 48_000,
            fade_in: 0,
            fade_out: 0,
            gain_db: 0.0,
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

    fn impulse_track(position: usize) -> TrackMix {
        use klyntone_audio::ClipMix;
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
            channels: 1,
            pcm: Arc::new(pcm),
        });
        track
    }

    fn render_blocks(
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
        assert!(processor.compensation_delay.iter().all(|&delay| delay == 0));
        assert!(processor.delay_lines.iter().all(|line| line.capacity == 0));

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
        let quiet = buffer[0].abs();
        processor
            .process(&snapshot, 24_000, &mut buffer, 256)
            .unwrap();
        let loud = buffer[0].abs();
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
        let quiet = buffer[0].abs();
        store.store(Arc::new(vec![lane(0.0)]));
        processor.process(&snapshot, 0, &mut buffer, 256).unwrap();
        let loud = buffer[0].abs();
        assert!(quiet > 0.01, "quiet={quiet}");
        assert!(
            (quiet / loud - 0.2512).abs() < 0.02,
            "quiet={quiet} loud={loud} ratio={}",
            quiet / loud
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
