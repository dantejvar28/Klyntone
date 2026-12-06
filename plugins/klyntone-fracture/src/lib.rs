//! Klyntone Fracture — cinematic autonomous DSP synthesizer.
//!
//! The wrapper implements [`nice_plug::prelude::Plugin`] and
//! [`nice_plug::prelude::Vst3Plugin`], maps `NoteEvent` into the fixed
//! [`SynthEvent`] array and calls [`Engine::process_block`]. State is the
//! frozen 144-parameter set, so VST3 save/load uses the host parameter state
//! directly. The editor hook is wired to the inert 1280×800 shell until WP11
//! provides the real pages.

use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, RepaintNotifier, create_egui_editor,
};

pub mod dsp;
pub mod editor;
pub mod params;
pub mod presets;
pub mod theme;

use dsp::{Engine, MAX_EVENTS, SharedState, SynthEvent, TransportSnapshot};
use editor::FractureEditorApp;
use params::FractureParamsNicePlug;

/// Fracture plugin wrapper.
pub struct KlyntoneFracture {
    params: Arc<FractureParamsNicePlug>,
    shared: Arc<SharedState>,
    engine: Engine,
}

impl Default for KlyntoneFracture {
    fn default() -> Self {
        let shared = Arc::new(SharedState::new());
        Self {
            params: Arc::new(FractureParamsNicePlug::default()),
            engine: Engine::new(Arc::clone(&shared)),
            shared,
        }
    }
}

impl KlyntoneFracture {
    /// Shared UI telemetry. WP11 wires this into the editor.
    pub fn shared(&self) -> &Arc<SharedState> {
        &self.shared
    }

    /// Current preset-load epoch.
    pub fn preset_epoch(&self) -> u32 {
        self.shared.preset_epoch()
    }

    /// Marks a preset/state load; the engine resets deterministically at the
    /// start of the next block.
    pub fn bump_preset_epoch(&self) -> u32 {
        self.shared.bump_preset_epoch()
    }

    fn collect_events(
        context: &mut impl ProcessContext<Self>,
        events: &mut [SynthEvent; MAX_EVENTS],
    ) -> (usize, usize) {
        let mut count = 0;
        let mut dropped = 0;
        while let Some(event) = context.next_event() {
            if let Some(mapped) = map_note_event(event) {
                if count < events.len() {
                    events[count] = mapped;
                    count += 1;
                } else {
                    dropped += 1;
                }
            }
        }
        (count, dropped)
    }

    fn transport_snapshot(transport: &Transport) -> TransportSnapshot {
        TransportSnapshot {
            playing: transport.playing,
            tempo_bpm: transport
                .tempo
                .filter(|tempo| *tempo > 0.0)
                .unwrap_or(120.0),
            tempo_valid: transport.tempo.is_some(),
            pos_beats: transport.pos_beats.unwrap_or(0.0),
            pos_samples: transport.pos_samples().unwrap_or(0),
            position_valid: transport.pos_beats.is_some(),
            time_sig_num: transport.time_sig_numerator.unwrap_or(4),
            time_sig_den: transport.time_sig_denominator.unwrap_or(4),
            sample_rate: transport.sample_rate,
        }
    }
}

/// Maps one host `NoteEvent` into the internal fixed-size event.
///
/// Kept public so the wrapper integration test can exercise NoteOn/Off, CC64,
/// pitch bend, pressure, tuning, timbre and the MPE expression events without
/// constructing a host process context.
#[must_use]
pub fn map_note_event(event: NoteEvent<()>) -> Option<SynthEvent> {
    let timing = event.timing();
    match event {
        NoteEvent::NoteOn {
            key,
            velocity,
            channel,
            voice_id,
            ..
        } => key.number().map(|note| {
            let channel = channel.number().unwrap_or(0);
            SynthEvent::NoteOn {
                timing,
                note,
                velocity: (velocity.clamp(0.0, 1.0) * 127.0).round() / 127.0,
                channel,
                note_id: fallback_note_id(note, channel, voice_id),
            }
        }),
        NoteEvent::NoteOff {
            key,
            channel,
            voice_id,
            ..
        }
        | NoteEvent::Choke {
            key,
            channel,
            voice_id,
            ..
        } => key.number().map(|note| {
            let channel = channel.number().unwrap_or(0);
            SynthEvent::NoteOff {
                timing,
                note,
                channel,
                note_id: fallback_note_id(note, channel, voice_id),
            }
        }),
        NoteEvent::PolyPressure {
            key,
            pressure,
            channel,
            voice_id,
            ..
        } => key.number().map(|note| {
            let channel = channel.number().unwrap_or(0);
            SynthEvent::PolyPressure {
                timing,
                note,
                pressure: pressure.clamp(0.0, 1.0),
                channel,
                note_id: fallback_note_id(note, channel, voice_id),
            }
        }),
        NoteEvent::PolyBrightness {
            key,
            brightness,
            channel,
            ..
        } => key.number().map(|_| SynthEvent::Timbre {
            timing,
            value: brightness.clamp(0.0, 1.0),
            channel: channel.number().unwrap_or(0),
        }),
        NoteEvent::PolyTuning {
            key,
            tuning,
            channel,
            voice_id,
            ..
        } => key.number().map(|note| {
            let channel = channel.number().unwrap_or(0);
            SynthEvent::Tuning {
                timing,
                note,
                semitones: tuning,
                channel,
                note_id: fallback_note_id(note, channel, voice_id),
            }
        }),
        NoteEvent::MidiPitchBend { value, channel, .. } => Some(SynthEvent::PitchBend {
            timing,
            value: value.clamp(0.0, 1.0),
            channel,
        }),
        NoteEvent::MidiChannelPressure {
            pressure, channel, ..
        } => Some(SynthEvent::ChannelPressure {
            timing,
            pressure: pressure.clamp(0.0, 1.0),
            channel,
        }),
        NoteEvent::MidiCC {
            cc, value, channel, ..
        } => match cc {
            1 => Some(SynthEvent::ModWheel {
                timing,
                value: value.clamp(0.0, 1.0),
            }),
            64 => Some(SynthEvent::Sustain {
                timing,
                down: value >= 0.5,
            }),
            74 => Some(SynthEvent::Timbre {
                timing,
                value: value.clamp(0.0, 1.0),
                channel,
            }),
            120 | 123 => Some(SynthEvent::AllSoundOff),
            _ => None,
        },
        _ => None,
    }
}

impl Plugin for KlyntoneFracture {
    const NAME: &'static str = "Klyntone Fracture";
    const VENDOR: &'static str = "Klyntone";
    const URL: &'static str = "https://github.com/dantejvar28/Klyntone";
    const EMAIL: &'static str = "hello@klyntone.local";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();
    type Editor = EguiEditor<FractureEditorApp>;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let egui_state = EguiEditorState::from_size(
            nice_plug::editor::dpi::LogicalSize {
                width: editor::CANVAS_WIDTH,
                height: editor::CANVAS_HEIGHT,
            },
            1.0,
        );
        let settings = EguiNiceSettings::new()
            .with_tile("Klyntone Fracture")
            .with_resize_hint(ResizeHint::resizable().with_min_max_logical_size(
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: editor::MIN_WIDTH,
                    height: editor::MIN_HEIGHT,
                }),
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: 1920.0,
                    height: 1200.0,
                }),
            ));
        create_egui_editor(
            egui_state,
            RepaintNotifier::new(),
            settings,
            FractureEditorApp::with_state(self.params.clone(), self.shared.clone()),
        )
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.engine.set_params(self.params.snapshot());
        self.engine.prepare(
            buffer_config.sample_rate,
            buffer_config.max_buffer_size as usize,
        );
        context.set_latency_samples(self.engine.latency_samples());
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn stop_processing(&mut self) {
        self.engine.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let num_samples = buffer.samples();
        self.engine.set_params(self.params.snapshot());
        self.engine
            .set_transport(Self::transport_snapshot(context.transport()));
        // Safe to call every block: the wrapper only restarts if it changed.
        context.set_latency_samples(self.engine.latency_samples());

        let mut events = [SynthEvent::AllNotesOff; MAX_EVENTS];
        let (event_count, dropped) = Self::collect_events(context, &mut events);
        self.shared.note_dropped_events(dropped);

        let output = buffer.as_slice();
        if output.len() < 2 {
            for channel in output.iter_mut() {
                let end = num_samples.min(channel.len());
                channel[..end].fill(0.0);
            }
            return ProcessStatus::Normal;
        }
        let (left, rest) = output.split_first_mut().expect("stereo output");
        let (right, _) = rest.split_first_mut().expect("stereo output");
        let frames = num_samples.min(left.len()).min(right.len());
        let left = &mut left[..frames];
        let right = &mut right[..frames];

        self.engine
            .process_block(left, right, frames, &events[..event_count]);

        if self.engine.tail_active() {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl Vst3Plugin for KlyntoneFracture {
    const VST3_CLASS_ID: [u8; 16] = *b"KlyntoneFracture";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nice_plug::nice_export_vst3!(KlyntoneFracture);

#[cfg(feature = "clap")]
impl ClapPlugin for KlyntoneFracture {
    const CLAP_ID: &'static str = "com.klyntone.temporal-fracture";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Cinematic autonomous DSP synthesizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}

#[cfg(feature = "clap")]
nice_plug::nice_export_clap!(KlyntoneFracture);

fn fallback_note_id(note: u8, channel: u8, voice_id: nice_plug::midi::VoiceID) -> i32 {
    voice_id
        .id()
        .unwrap_or(note as i32 | ((channel as i32) << 16))
}
