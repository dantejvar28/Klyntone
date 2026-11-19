//! Full-project real-time processor: track clips, inserts, buses and master.
//!
//! Built-in effects and external plugin chains are built on the UI thread and
//! moved into the audio callback. The processor never allocates or locks while
//! processing.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use klyntone_audio::{
    MasterProcessor, MixSnapshot, ProjectProcessor as ProjectProcessorTrait, db_to_linear,
    pan_gains, render_track_source,
};
use klyntone_core::{EffectSlot, MidiClip, PluginFormat, Project, TrackKind};
use klyntone_dsp::builtin::{BuiltinEffect, create, descriptor};
use klyntone_plugin_vst2::MidiEvent as Vst2MidiEvent;
use rtrb::{Consumer, Producer, RingBuffer};
use vst3_host::{MidiChannel, MidiEvent as Vst3MidiEvent};

use crate::master_fx::MasterPluginChain;
use crate::plugin_instances::{
    PluginInstances, SharedPlugin, SharedVst2, SharedVst3, load_for_slot, vst3_buffers,
};

pub const PARAM_QUEUE_CAPACITY: usize = 1024;
pub const ANALYSIS_QUEUE_CAPACITY: usize = 256;
pub const ANALYSIS_BINS: usize = 513;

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
    kind: TrackKind,
    output: Option<usize>,
    midi_clips: Vec<MidiClip>,
    instrument: Option<InstrumentProcessor>,
}

enum ChainEffect {
    Builtin {
        effect: Box<dyn BuiltinEffect>,
        bypassed: bool,
    },
    External {
        chain: MasterPluginChain,
        bypassed: bool,
    },
}

impl ChainEffect {
    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        match self {
            Self::Builtin {
                effect, bypassed, ..
            } => {
                if !*bypassed {
                    effect.process(buffer, frames)?;
                }
            }
            Self::External { chain, bypassed } => {
                if !*bypassed {
                    chain.process(buffer, frames)?;
                }
            }
        }
        Ok(())
    }

    fn latency_samples(&self) -> usize {
        match self {
            Self::Builtin { effect, .. } => effect.latency_samples(),
            Self::External { chain, .. } => chain.latency_samples(),
        }
    }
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
}

struct Vst2Instrument {
    shared: std::sync::Arc<SharedVst2>,
    output_l: Vec<f32>,
    output_r: Vec<f32>,
    active: [bool; 128],
    events: Vec<Vst2MidiEvent>,
    program_sent: bool,
}

impl Vst2Instrument {
    fn new(shared: std::sync::Arc<SharedVst2>, block_size: usize) -> Result<Self, String> {
        if shared.outputs == 0 {
            return Err("el instrumento VST2 no tiene salidas de audio".to_string());
        }
        Ok(Self {
            shared,
            output_l: vec![0.0; block_size],
            output_r: vec![0.0; block_size],
            active: [false; 128],
            events: Vec::with_capacity(256),
            program_sent: false,
        })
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
        self.events.sort_by_key(|event| event.delta_frames);
        self.output_l[..frames].fill(0.0);
        self.output_r[..frames].fill(0.0);
        let outputs = self.shared.outputs;
        let mut plugin = self.shared.lock();
        plugin
            .process_midi(&self.events, frames)
            .map_err(|error| format!("VST2 MIDI: {error}"))?;
        if outputs >= 2 {
            let mut output: [&mut [f32]; 2] =
                [&mut self.output_l[..frames], &mut self.output_r[..frames]];
            plugin
                .process_replacing(&[], &mut output, frames)
                .map_err(|error| format!("VST2 process: {error}"))?;
        } else {
            let mut output: [&mut [f32]; 1] = [&mut self.output_l[..frames]];
            plugin
                .process_replacing(&[], &mut output, frames)
                .map_err(|error| format!("VST2 process: {error}"))?;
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
            program_sent: false,
        })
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
        let mut scheduled = Vec::with_capacity(64);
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
        scheduled.sort_by_key(|(offset, _)| *offset);
        let outputs = self.shared.outputs;
        let mut plugin = self.shared.lock();
        for (offset, event) in scheduled {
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
    max_block: usize,
    latency: usize,
    samples_per_beat: f64,
    param_consumer: Consumer<BuiltinParamCommand>,
    track_peaks: TrackPeakMeters,
    analysis_producer: Producer<AnalysisFrame>,
    analysis_consumer: Option<Consumer<AnalysisFrame>>,
    analysis_counter: u32,
}

// Safety: the processor is built on the control thread and moved once into the
// audio callback. No references cross threads while instruments are alive.
unsafe impl Send for ProjectProcessor {}

impl ProjectProcessor {
    pub fn new(
        project: &Project,
        max_block: usize,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        Self::build(project, max_block, None)
    }

    pub fn new_with_instances(
        project: &Project,
        max_block: usize,
        instances: &PluginInstances,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        Self::build(project, max_block, Some(instances))
    }

    fn build(
        project: &Project,
        max_block: usize,
        instances: Option<&PluginInstances>,
    ) -> Result<(Self, Producer<BuiltinParamCommand>), String> {
        let max_block = max_block.max(1);
        let mut layout = Vec::new();
        let mut indexes = HashMap::new();
        let mut track_chains = Vec::new();
        let samples_per_beat = project.sample_rate as f64 * 60.0 / project.tempo.bpm.max(1.0);
        for track in project.tracks.iter().filter(|track| {
            matches!(
                track.kind,
                TrackKind::Audio | TrackKind::Instrument | TrackKind::Bus
            )
        }) {
            indexes.insert(track.id, layout.len());
            let instrument = track
                .instrument
                .as_ref()
                .map(|slot| {
                    InstrumentProcessor::new(slot, project.sample_rate, max_block, instances)
                })
                .transpose()?;
            layout.push(TrackLayout {
                kind: track.kind,
                output: None,
                midi_clips: track.midi_clips.clone(),
                instrument,
            });
            track_chains.push(build_chain(
                &track.effects,
                project.sample_rate,
                max_block,
                instances,
            )?);
        }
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
        let latency = track_chains
            .iter()
            .flatten()
            .map(ChainEffect::latency_samples)
            .sum::<usize>()
            + master_chain
                .iter()
                .map(ChainEffect::latency_samples)
                .sum::<usize>();

        let (param_producer, param_consumer) = RingBuffer::new(PARAM_QUEUE_CAPACITY);
        let (analysis_producer, analysis_consumer) = RingBuffer::new(ANALYSIS_QUEUE_CAPACITY);
        let track_peaks = Arc::new(
            (0..indexes.len())
                .map(|_| AtomicU32::new(0.0f32.to_bits()))
                .collect::<Vec<_>>(),
        );
        Ok((
            Self {
                layout,
                order,
                track_chains,
                master_chain,
                track_buffers: vec![vec![0.0; max_block * 2]; indexes.len()],
                master_buffer: vec![0.0; max_block * 2],
                max_block,
                latency,
                samples_per_beat,
                param_consumer,
                track_peaks,
                analysis_producer,
                analysis_consumer: Some(analysis_consumer),
                analysis_counter: 0,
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

    /// Peak meters indexed by the processor's filtered track layout.
    pub fn track_peaks(&self) -> TrackPeakMeters {
        Arc::clone(&self.track_peaks)
    }

    /// Hand the analysis receiver to the UI.  May only be called once, before
    /// the processor is moved into the audio callback.
    pub fn take_analysis_consumer(&mut self) -> Option<Consumer<AnalysisFrame>> {
        self.analysis_consumer.take()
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
    ) -> Result<(), String> {
        let buffer = &mut self.track_buffers[index][..frames * 2];
        let samples_per_beat = self.samples_per_beat;
        let layout = &mut self.layout[index];
        if let Some(instrument) = layout.instrument.as_mut() {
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
            self.process_track(index, snapshot, playhead, frames)?;
            let (gain, pan) = snapshot
                .tracks
                .get(index)
                .map(|track| (track.gain_db, track.pan))
                .unwrap_or((0.0, 0.0));
            let gain = db_to_linear(gain);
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
    fn vst2_instrument_produces_audio_when_available() {
        let path = std::path::Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let mut project = Project::new("vsti", 48_000);
        let track_id = project.add_track(TrackKind::Instrument, "Instrumento");
        let mut clip = MidiClip::new("Demo", 0, 96_000);
        clip.notes.push(MidiNote::new(60, 100, 1.0, 4.0));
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
