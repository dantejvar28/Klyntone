//! Real-time Fracture engine: sample-accurate event splitting, voice render,
//! decimation, Temporal Collapse and the post chain.
//!
//! `process_block` is allocation-free, lock-free and does no I/O. All buffers
//! are inline arrays; the only heap allocations happen in `prepare` (inside
//! the FIR decimators) and in the wrapper.

use std::sync::Arc;
use std::time::Instant;

use crate::dsp::chain::Chain;
use crate::dsp::identity::IdentityEngine;
use crate::dsp::shared::{SharedState, UiCommand};
use crate::dsp::temporal::collapse::TemporalCollapse;
use crate::dsp::temporal::modulation::TemporalModulation;
use crate::dsp::voice_manager::VoiceManager;
use crate::dsp::{
    CONTROL_BLOCK, Decimator, MAX_BLOCK_FRAMES, MAX_EVENTS, MAX_OVERSAMPLE, NoteContext,
    SynthEvent, TransportSnapshot, flush_denormal, normalize_oversample,
};
use crate::params::FractureParams;

const BUS_FRAMES: usize = MAX_BLOCK_FRAMES * MAX_OVERSAMPLE;

/// Fracture audio engine.
pub struct Engine {
    voices: VoiceManager,
    modulation: TemporalModulation,
    collapse: TemporalCollapse,
    identity: IdentityEngine,
    chain: Chain,
    decimator_l: Decimator,
    decimator_r: Decimator,
    params: FractureParams,
    transport: TransportSnapshot,
    sample_rate: f32,
    oversample: usize,
    configured: bool,
    modwheel: f32,
    last_preset_epoch: u32,
    shared: Arc<SharedState>,
    bus_l: [f32; BUS_FRAMES],
    bus_r: [f32; BUS_FRAMES],
    out_l: [f32; MAX_BLOCK_FRAMES],
    out_r: [f32; MAX_BLOCK_FRAMES],
}

impl Engine {
    /// Creates an engine that publishes telemetry to `shared`.
    pub fn new(shared: Arc<SharedState>) -> Self {
        let params = FractureParams::default();
        let transport = TransportSnapshot {
            tempo_bpm: 120.0,
            sample_rate: 48_000.0,
            ..TransportSnapshot::default()
        };
        Self {
            voices: VoiceManager::new(),
            modulation: TemporalModulation::new(params.adv.rng_seed as u32),
            collapse: TemporalCollapse::new(),
            identity: IdentityEngine::new(params.adv.rng_seed as u32),
            chain: Chain,
            decimator_l: Decimator::new(),
            decimator_r: Decimator::new(),
            params,
            transport,
            sample_rate: 48_000.0,
            oversample: 1,
            configured: false,
            modwheel: 0.0,
            last_preset_epoch: shared.preset_epoch(),
            shared,
            bus_l: [0.0; BUS_FRAMES],
            bus_r: [0.0; BUS_FRAMES],
            out_l: [0.0; MAX_BLOCK_FRAMES],
            out_r: [0.0; MAX_BLOCK_FRAMES],
        }
    }

    /// Prepares the engine for a host buffer configuration.
    ///
    /// Buffers are reserved here. Changing the oversampling factor later only
    /// swaps prepared coefficient sets and clears state.
    pub fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            self.sample_rate = sample_rate;
        }
        let max_block = max_block.clamp(1, MAX_BLOCK_FRAMES);
        let oversample = if self.configured {
            normalize_oversample(self.params.adv.oversample)
        } else {
            1
        };
        self.oversample = oversample;

        self.decimator_l.prepare(self.sample_rate);
        self.decimator_r.prepare(self.sample_rate);
        self.decimator_l.set_factor(oversample);
        self.decimator_r.set_factor(oversample);

        self.voices.prepare(self.sample_rate, oversample);
        self.modulation.prepare(self.sample_rate);
        self.collapse.prepare(self.sample_rate, max_block);
        self.identity.prepare(self.sample_rate);
        self.chain.prepare(self.sample_rate, max_block);
        self.collapse.set_params(&self.params.tc);
        self.chain.set_engine_params(&self.params);
        self.modulation.set_params(&self.params.tm);
        self.reset();
    }

    /// Clears all engine state.
    pub fn reset(&mut self) {
        self.voices.reset();
        self.modulation.reset();
        self.collapse.reset();
        self.identity.reset();
        self.chain.reset();
        self.decimator_l.reset();
        self.decimator_r.reset();
        self.modwheel = 0.0;
        self.last_preset_epoch = self.shared.preset_epoch();
        self.shared.reset_telemetry();
        self.shared.set_tempo(
            if self.transport.tempo_valid && self.transport.tempo_bpm > 0.0 {
                self.transport.tempo_bpm as f32
            } else {
                120.0
            },
        );
    }

    /// Copies the effective parameter snapshot.
    pub fn set_params(&mut self, params: FractureParams) {
        self.params = params;
        self.configured = true;
        let oversample = normalize_oversample(params.adv.oversample);
        if oversample != self.oversample {
            self.oversample = oversample;
            self.decimator_l.set_factor(oversample);
            self.decimator_r.set_factor(oversample);
            self.voices.set_oversample(oversample);
        }
        self.voices.set_params(&params);
        self.collapse.set_params(&params.tc);
        self.identity.set_params(&params);
        self.chain.set_engine_params(&params);
        self.modulation.set_params(&params.tm);
    }

    /// Copies the transport snapshot for the current block.
    pub fn set_transport(&mut self, transport: TransportSnapshot) {
        self.transport = transport;
        let tempo = if transport.tempo_valid && transport.tempo_bpm > 0.0 {
            transport.tempo_bpm as f32
        } else {
            120.0
        };
        self.shared.set_tempo(tempo);
    }

    /// Enables the deterministic WP2 test oscillator. WP3 removes this hook.
    pub fn set_test_tone(&mut self, enabled: bool) {
        self.voices.set_test_tone(enabled);
    }

    /// Renders one host block, writing (not summing) the stereo output.
    pub fn process_block(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        frames: usize,
        events: &[SynthEvent],
    ) {
        let started = Instant::now();
        let frames = frames.min(left.len()).min(right.len());
        if frames == 0 {
            return;
        }

        if self.shared.preset_epoch() != self.last_preset_epoch {
            // The preset loader updates the host parameters and bumps the epoch.
            // Clearing voices/effects here avoids mixing old and new preset
            // state; it is deterministic and does not allocate.
            self.reset();
        }

        self.drain_ui_commands();

        let mut raw = self.params;
        raw.main.modwheel = self.modwheel;
        let params = raw.effective();
        self.voices.set_params(&params);

        let oversample = if self.decimator_l.is_ready() {
            self.oversample
        } else {
            1
        };
        let event_count = events.len().min(MAX_EVENTS);
        self.shared.note_dropped_events(events.len() - event_count);

        let mut peak_l = 0.0_f32;
        let mut peak_r = 0.0_f32;
        let mut event_index = 0usize;
        let mut chunk_start = 0usize;

        while chunk_start < frames {
            let chunk_frames = (frames - chunk_start).min(MAX_BLOCK_FRAMES);
            let chunk_end = chunk_start + chunk_frames;
            let bus_frames = chunk_frames * oversample;
            self.bus_l[..bus_frames].fill(0.0);
            self.bus_r[..bus_frames].fill(0.0);

            let mut cursor = 0usize;
            while event_index < event_count {
                let event = events[event_index];
                let timing = event.timing() as usize;
                if timing < chunk_start {
                    self.apply_event(event, &params);
                    event_index += 1;
                    continue;
                }
                if timing >= chunk_end {
                    break;
                }
                let target = timing - chunk_start;
                if target > cursor {
                    self.render_segment(&params, cursor, target - cursor, oversample);
                    cursor = target;
                }
                self.apply_event(event, &params);
                event_index += 1;
            }
            if cursor < chunk_frames {
                self.render_segment(&params, cursor, chunk_frames - cursor, oversample);
            }

            let global = self.modulation.global_frame(&params.tm);
            self.finish_chunk(&params, chunk_frames, oversample, &global);

            for index in 0..chunk_frames {
                let sample_l = self.out_l[index];
                let sample_r = self.out_r[index];
                left[chunk_start + index] = sample_l;
                right[chunk_start + index] = sample_r;
                peak_l = peak_l.max(sample_l.abs());
                peak_r = peak_r.max(sample_r.abs());
            }
            chunk_start = chunk_end;
        }

        // Events scheduled at or beyond the block end still take effect, just
        // without audio in this block.
        while event_index < event_count {
            self.apply_event(events[event_index], &params);
            event_index += 1;
        }

        let nan_events = self.voices.take_nan_events();
        for _ in 0..nan_events {
            self.shared.note_nan_event();
        }
        self.voices.publish_to(&self.shared);
        self.shared.set_peaks(peak_l, peak_r);
        self.shared
            .set_freeze_active(params.tc.on && params.tc.freeze);
        self.shared.set_tempo(
            if self.transport.tempo_valid && self.transport.tempo_bpm > 0.0 {
                self.transport.tempo_bpm as f32
            } else {
                120.0
            },
        );

        let budget = frames as f32 / self.sample_rate.max(1.0);
        if budget > 0.0 {
            let elapsed = started.elapsed().as_secs_f32();
            let instant = (elapsed / budget) * 100.0;
            let smoothed = self.shared.cpu() * 0.85 + instant * 0.15;
            self.shared.set_cpu(smoothed);
        }
    }

    /// Reported latency in samples: 0 at 1×, 50 at 2×/4×.
    pub fn latency_samples(&self) -> u32 {
        if self.oversample <= 1 || !self.decimator_l.is_ready() {
            0
        } else {
            self.decimator_l.latency_samples()
        }
    }

    /// True while any voice or effect tail is still active.
    pub fn tail_active(&self) -> bool {
        self.voices.active_count() > 0
            || self.collapse.tail_active()
            || self.identity.tail_active()
            || self.chain.tail_active()
    }

    /// Current host sample rate.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Current oversampling factor.
    pub fn oversample(&self) -> usize {
        self.oversample
    }

    /// Active voice count.
    pub fn active_voice_count(&self) -> usize {
        self.voices.active_count()
    }

    /// Shared UI telemetry.
    pub fn shared(&self) -> &Arc<SharedState> {
        &self.shared
    }

    /// Direct access for WP2 tests and the wrapper's future state code.
    pub fn voices(&self) -> &VoiceManager {
        &self.voices
    }

    /// Mutable voice manager access for tests.
    pub fn voices_mut(&mut self) -> &mut VoiceManager {
        &mut self.voices
    }

    fn render_segment(
        &mut self,
        params: &FractureParams,
        offset: usize,
        base_frames: usize,
        oversample: usize,
    ) {
        if base_frames == 0 {
            return;
        }
        // Temporal Modulation advances once per control block and stops on the
        // next sequencer boundary so step changes land sample-accurately.
        let mut done = 0usize;
        while done < base_frames {
            let remaining = base_frames - done;
            let boundary = self.modulation.samples_to_step_boundary(&params.tm).max(1);
            let chunk = remaining.min(CONTROL_BLOCK).min(boundary);
            self.modulation.update(&self.transport, &params.tm, chunk);
            let start = (offset + done) * oversample;
            let end = start + chunk * oversample;
            self.voices.render_add(
                &mut self.bus_l[start..end],
                &mut self.bus_r[start..end],
                chunk * oversample,
                params,
                &self.modulation,
            );
            done += chunk;
        }
    }

    fn finish_chunk(
        &mut self,
        params: &FractureParams,
        frames: usize,
        oversample: usize,
        global: &crate::dsp::ModFrame,
    ) {
        if oversample <= 1 {
            self.out_l[..frames].copy_from_slice(&self.bus_l[..frames]);
            self.out_r[..frames].copy_from_slice(&self.bus_r[..frames]);
        } else if self.decimator_l.is_ready() {
            for index in 0..frames {
                let base = index * oversample;
                for tap in 0..oversample {
                    self.decimator_l.push(self.bus_l[base + tap]);
                    self.decimator_r.push(self.bus_r[base + tap]);
                }
                self.out_l[index] = self.decimator_l.output();
                self.out_r[index] = self.decimator_r.output();
            }
        } else {
            self.out_l[..frames].fill(0.0);
            self.out_r[..frames].fill(0.0);
        }

        self.identity.process(
            &mut self.out_l[..frames],
            &mut self.out_r[..frames],
            frames,
            params,
            &self.transport,
        );
        self.collapse.process(
            &mut self.out_l[..frames],
            &mut self.out_r[..frames],
            frames,
            &self.transport,
            global,
        );
        self.chain
            .process(&mut self.out_l[..frames], &mut self.out_r[..frames], frames);
        self.identity
            .apply_post_gain(&mut self.out_l[..frames], &mut self.out_r[..frames], frames);

        let mut nan = false;
        for index in 0..frames {
            let left = self.out_l[index];
            let right = self.out_r[index];
            if left.is_finite() {
                self.out_l[index] = flush_denormal(left);
            } else {
                self.out_l[index] = 0.0;
                nan = true;
            }
            if right.is_finite() {
                self.out_r[index] = flush_denormal(right);
            } else {
                self.out_r[index] = 0.0;
                nan = true;
            }
        }
        if nan {
            self.shared.note_nan_event();
        }
        self.shared
            .set_freeze_active(params.tc.on && params.tc.freeze);
    }

    fn drain_ui_commands(&mut self) {
        while let Some(command) = self.shared.pop_command() {
            match command {
                UiCommand::NoteOn { note, velocity } => {
                    let ctx = NoteContext {
                        note,
                        velocity: velocity as f32 / 127.0,
                        channel: 0,
                        note_id: -1,
                        ..NoteContext::default()
                    };
                    let params = self.params.effective();
                    self.modulation.note_on(&ctx, &params.tm);
                    self.voices.note_on(ctx, &params);
                }
                UiCommand::NoteOff { note } => self.voices.note_off(note, 0, -1),
                UiCommand::AllNotesOff => self.voices.all_notes_off(),
                UiCommand::PitchBend { value } => self.voices.pitch_bend(0, value),
                UiCommand::ModWheel { value } => {
                    self.modwheel = if value.is_finite() {
                        value.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }
                UiCommand::Panic => {
                    self.voices.all_sound_off();
                    self.modulation.reset();
                    self.collapse.reset();
                    self.chain.reset();
                }
            }
        }
    }

    fn apply_event(&mut self, event: SynthEvent, params: &FractureParams) {
        match event {
            SynthEvent::NoteOn {
                note,
                velocity,
                channel,
                note_id,
                ..
            } => {
                let ctx = NoteContext {
                    note,
                    velocity,
                    channel,
                    note_id,
                    ..NoteContext::default()
                };
                self.modulation.note_on(&ctx, &params.tm);
                self.voices.note_on(ctx, params);
            }
            SynthEvent::NoteOff {
                note,
                channel,
                note_id,
                ..
            } => self.voices.note_off(note, channel, note_id),
            SynthEvent::PolyPressure {
                note,
                pressure,
                channel,
                note_id,
                ..
            } => self.voices.poly_pressure(note, channel, note_id, pressure),
            SynthEvent::ChannelPressure {
                pressure, channel, ..
            } => self.voices.channel_pressure(channel, pressure),
            SynthEvent::PitchBend { value, channel, .. } => self.voices.pitch_bend(channel, value),
            SynthEvent::Timbre { value, channel, .. } => self.voices.timbre(channel, value),
            SynthEvent::Tuning {
                note,
                semitones,
                channel,
                note_id,
                ..
            } => self.voices.tuning(note, channel, note_id, semitones),
            SynthEvent::Sustain { down, .. } => self.voices.sustain(down),
            SynthEvent::ModWheel { value, .. } => {
                self.modwheel = if value.is_finite() {
                    value.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
            SynthEvent::AllSoundOff => {
                self.voices.all_sound_off();
                self.modulation.reset();
                self.collapse.reset();
                self.chain.reset();
            }
            SynthEvent::AllNotesOff => self.voices.all_notes_off(),
        }
    }
}
