//! Klyntone Percussion — hybrid SFZ + DSP cinematic trailer percussion VST3.
//!
//! Combines Layer A (acoustic SFZ via `sfizz-sys`) and Layer B (64-voice
//! polyphonic DSP sub-drop & metallic percussion via `klyntone-synth-core`),
//! per-pad shaping (`PUNCH`, `DRIVE`, `SMASH`, `WIDTH`), and the master
//! `Trailer Space` stereo canyon reverb.

use std::sync::Arc;
use std::time::Instant;

use nice_plug::prelude::*;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, RepaintNotifier, create_egui_editor,
};

pub mod editor;
pub mod engine;
pub mod params;
pub mod presets;
pub mod theme;

use editor::{CANVAS_HEIGHT, CANVAS_WIDTH, PercussionEditorApp};
use engine::{PercussionEngine, SharedState};
use params::PercussionParams;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum EventKind {
    #[default]
    None,
    NoteOn,
    NoteOff,
    AllSoundOff,
}

#[derive(Clone, Copy, Default)]
struct TimedEvent {
    timing: u32,
    kind: EventKind,
    key: u8,
    value: u8,
}

/// Top-level VST3 plugin instance for Klyntone Percussion.
pub struct KlyntonePercussion {
    params: Arc<PercussionParams>,
    shared: Arc<SharedState>,
    engine: PercussionEngine,
    initial_load_done: bool,
}

impl Default for KlyntonePercussion {
    fn default() -> Self {
        let shared = SharedState::new();
        Self {
            params: Arc::new(PercussionParams::default()),
            shared: Arc::clone(&shared),
            engine: PercussionEngine::new(shared),
            initial_load_done: false,
        }
    }
}

impl KlyntonePercussion {
    /// Returns the shared telemetry/command bridge.
    pub fn shared(&self) -> &Arc<SharedState> {
        &self.shared
    }

    fn collect_events(
        context: &mut impl ProcessContext<Self>,
        events: &mut [TimedEvent; 1024],
    ) -> usize {
        let mut count = 0;
        while let Some(event) = context.next_event() {
            if count >= events.len() {
                break;
            }
            let timed = match event {
                NoteEvent::NoteOn {
                    timing,
                    key,
                    velocity,
                    ..
                } => key.number().map(|key| TimedEvent {
                    timing,
                    kind: EventKind::NoteOn,
                    key,
                    value: (velocity.clamp(0.0, 1.0) * 127.0).round() as u8,
                }),
                NoteEvent::NoteOff { timing, key, .. } | NoteEvent::Choke { timing, key, .. } => {
                    key.number().map(|key| TimedEvent {
                        timing,
                        kind: EventKind::NoteOff,
                        key,
                        value: 0,
                    })
                }
                NoteEvent::MidiCC { cc, .. } if cc == 120 || cc == 123 => Some(TimedEvent {
                    timing: 0,
                    kind: EventKind::AllSoundOff,
                    key: 0,
                    value: 0,
                }),
                _ => None,
            };

            if let Some(timed) = timed {
                events[count] = timed;
                count += 1;
            }
        }
        count
    }
}

impl Plugin for KlyntonePercussion {
    const NAME: &'static str = "Klyntone Percussion";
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
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();
    type Editor = EguiEditor<PercussionEditorApp>;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let egui_state = EguiEditorState::from_size(
            nice_plug::editor::dpi::LogicalSize {
                width: CANVAS_WIDTH,
                height: CANVAS_HEIGHT,
            },
            1.0,
        );
        let settings = EguiNiceSettings::new()
            .with_tile("Klyntone Percussion")
            .with_resize_hint(ResizeHint::resizable().with_min_max_logical_size(
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: 820.0,
                    height: 540.0,
                }),
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: 1920.0,
                    height: 1200.0,
                }),
            ));

        let app = PercussionEditorApp::new(Arc::clone(&self.params), Arc::clone(&self.shared));
        create_egui_editor(egui_state, RepaintNotifier::new(), settings, app)
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.engine.prepare(
            buffer_config.sample_rate,
            buffer_config.max_buffer_size as usize,
        );
        self.engine
            .set_freewheeling(!matches!(buffer_config.process_mode, ProcessMode::Realtime));

        if !self.initial_load_done {
            self.initial_load_done = true;
            self.engine.discover_and_load_sfz();
        }

        true
    }

    fn reset(&mut self) {
        self.engine.clear();
        self.shared.set_active_voices(0);
        self.shared.set_peaks(0.0, 0.0);
    }

    fn stop_processing(&mut self) {
        self.engine.all_sound_off();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.engine.poll_loads();
        self.engine.drain_ui_commands();
        if let Some(preset_idx) = self.engine.take_pending_preset() {
            presets::apply_preset_direct(preset_idx, &self.params);
        }

        self.engine.set_params(self.params.snapshot_smoothed());

        let mut events = [TimedEvent::default(); 1024];
        let event_count = Self::collect_events(context, &mut events);
        let num_samples = buffer.samples();

        for event in events.iter().take(event_count) {
            let delay = (event.timing as usize).min(num_samples.saturating_sub(1));
            match event.kind {
                EventKind::NoteOn => self.engine.note_on(event.key, event.value, delay),
                EventKind::NoteOff => self.engine.note_off(event.key, event.value, delay),
                EventKind::AllSoundOff => self.engine.all_sound_off(),
                EventKind::None => {}
            }
        }

        let started = Instant::now();
        let output = buffer.as_slice();
        if let [left, right, ..] = output {
            self.engine
                .render(&mut left[..num_samples], &mut right[..num_samples]);
        } else {
            for channel in output.iter_mut() {
                channel[..num_samples].fill(0.0);
            }
        }

        let elapsed = started.elapsed().as_secs_f32();
        let budget = num_samples as f32 / self.engine.sample_rate().max(1.0);
        if budget > 0.0 {
            let instant = (elapsed / budget) * 100.0;
            let smoothed = self.shared.cpu_percent() * 0.85 + instant * 0.15;
            self.shared.set_cpu_percent(smoothed);
        }

        if self.engine.active_voices() > 0 {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl Vst3Plugin for KlyntonePercussion {
    const VST3_CLASS_ID: [u8; 16] = *b"KlyntonePercuss1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

nice_plug::nice_export_vst3!(KlyntonePercussion);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vst3_class_id_is_unique_and_16_bytes() {
        assert_eq!(KlyntonePercussion::VST3_CLASS_ID.len(), 16);
        assert_ne!(KlyntonePercussion::VST3_CLASS_ID, *b"KlyntoneOrchstr1");
        assert_ne!(KlyntonePercussion::VST3_CLASS_ID, *b"KlyntoneFracture");
        assert_ne!(KlyntonePercussion::VST3_CLASS_ID, *b"KlyntoneNoctyra!");
    }

    #[test]
    fn plugin_defaults_and_dsp_fallback_initialize_cleanly() {
        let mut plugin = KlyntonePercussion::default();
        plugin.engine.prepare(48_000.0, 512);
        plugin.engine.set_params(plugin.params.snapshot());
        plugin.engine.note_on(36, 115, 0);

        let mut left = vec![0.0f32; 512];
        let mut right = vec![0.0f32; 512];
        let peak = plugin.engine.render(&mut left, &mut right);
        assert!(peak > 0.01);
        assert!(left.iter().all(|s| s.is_finite()));
        assert!(right.iter().all(|s| s.is_finite()));
    }
}
