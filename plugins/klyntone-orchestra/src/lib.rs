//! Klyntone Orchestra — VST3 orchestral sample player.
//!
//! The audio engine is [libsfizz] driven: notes, CCs and all-sound-off are
//! forwarded to a real SFZ synth, and stereo blocks are rendered through
//! libsfizz. The preset/articulation selection comes from
//! `presets/sonatina.json` (embedded at build time) and is resolved against the
//! local Sonatina Symphonic Orchestra installation.
//!
//! SFZ loading happens on a dedicated thread. See [`engine`] for the realtime
//! trade-offs of the synth swap.
//!
//! [libsfizz]: https://github.com/sfztools/sfizz

use std::sync::Arc;
use std::time::Instant;

use nice_plug::prelude::*;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, RepaintNotifier, create_egui_editor,
};

mod editor;
mod engine;
mod manifest;
mod theme;

use editor::OrchestraApp;
use engine::{OrchestraEngine, STATUS_EMPTY, SharedState};
use manifest::Manifest;

/// MIDI CC used by each performance macro. Dinámica and Expresión follow the
/// orchestral-library convention (CC1/CC11); vibrato and modulation use
/// standard `MidiCC` numbers that sfizz exposes to SFZ `label_cc` consumers.
pub const CC_DYNAMICS: u8 = 1;
pub const CC_EXPRESSION: u8 = 11;
pub const CC_VIBRATO: u8 = 21;
pub const CC_MODULATION: u8 = 74;

/// Plugin parameters.
///
/// The selection parameters are stable IDs, so the host state (and the DAW
/// session) restores gain, instrument and articulation across editor reopens.
#[derive(Params)]
pub struct OrchestraParams {
    /// Output gain in decibels, applied after libsfizz rendering.
    #[id = "output_gain"]
    pub gain: FloatParam,

    /// Index into `manifest.instruments`.
    #[id = "instr_sel"]
    pub instrument: IntParam,

    /// Index into the selected instrument's articulation list.
    #[id = "artic_sel"]
    pub articulation: IntParam,

    /// Performance macro sent as CC1.
    #[id = "dyn_cc"]
    pub dynamics: FloatParam,

    /// Performance macro sent as CC11.
    #[id = "expr_cc"]
    pub expression: FloatParam,

    /// Performance macro sent as CC21.
    #[id = "vib_cc"]
    pub vibrato: FloatParam,

    /// Performance macro sent as CC74.
    #[id = "mod_cc"]
    pub modulation: FloatParam,

    /// Synthetic mixer dry level (0 = silent, 1 = unity).
    #[id = "mic_close"]
    pub mic_close: FloatParam,

    /// Synthetic short room reverb send.
    #[id = "mic_room"]
    pub mic_room: FloatParam,

    /// Synthetic long hall reverb send.
    #[id = "mic_hall"]
    pub mic_hall: FloatParam,
}

fn macro_param(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_step_size(1.0 / 127.0)
        .with_smoother(SmoothingStyle::Linear(10.0))
}

fn mixer_param(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(20.0))
}

fn cached_manifest() -> Option<&'static Manifest> {
    static MANIFEST: std::sync::OnceLock<Option<Manifest>> = std::sync::OnceLock::new();
    MANIFEST.get_or_init(|| Manifest::embedded().ok()).as_ref()
}

impl Default for OrchestraParams {
    fn default() -> Self {
        Self {
            gain: FloatParam::new(
                "Output Gain",
                -6.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 12.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" dB"),
            instrument: IntParam::new("Instrument", 0, IntRange::Linear { min: 0, max: 127 })
                .with_value_to_string(Arc::new(|idx| {
                    if idx >= 0
                        && let Some(inst) =
                            cached_manifest().and_then(|m| m.instrument(idx as usize))
                    {
                        format!("{idx}: {}", inst.name)
                    } else {
                        idx.to_string()
                    }
                })),
            articulation: IntParam::new("Articulation", 0, IntRange::Linear { min: 0, max: 31 }),
            dynamics: macro_param("Dynamics", 0.72),
            expression: macro_param("Expression", 0.58),
            vibrato: macro_param("Vibrato", 0.24),
            modulation: macro_param("Modulation", 0.72),
            mic_close: mixer_param("Mic Close", 0.72),
            mic_room: mixer_param("Mic Room", 0.38),
            mic_hall: mixer_param("Mic Hall", 0.22),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum EventKind {
    #[default]
    None,
    NoteOn,
    NoteOff,
    Choke,
    Cc,
    AllSoundOff,
}

/// A host MIDI event copied out of the event queue so it can be forwarded to
/// libsfizz with its sample offset without allocating.
#[derive(Clone, Copy, Default)]
struct TimedEvent {
    timing: u32,
    kind: EventKind,
    key: u8,
    value: u8,
    cc: u8,
}

pub struct KlyntoneOrchestra {
    params: Arc<OrchestraParams>,
    shared: Arc<SharedState>,
    engine: OrchestraEngine,
    manifest: Option<Arc<Manifest>>,
    last_instrument: i32,
    last_articulation: i32,
    last_macros: [i32; 4],
    initial_load_done: bool,
}

impl Default for KlyntoneOrchestra {
    fn default() -> Self {
        let shared = SharedState::new();
        Self {
            params: Arc::new(OrchestraParams::default()),
            shared: shared.clone(),
            engine: OrchestraEngine::new(shared),
            manifest: None,
            last_instrument: i32::MIN,
            last_articulation: i32::MIN,
            last_macros: [-1; 4],
            initial_load_done: false,
        }
    }
}

impl KlyntoneOrchestra {
    fn ensure_manifest(&mut self) -> Option<Arc<Manifest>> {
        if self.manifest.is_none() {
            self.manifest = Manifest::embedded().ok().map(Arc::new);
        }
        self.manifest.clone()
    }

    /// Resolves the currently selected instrument/articulation and asks the
    /// loader thread for its SFZ. Called from `activate()` and from `process()`
    /// when the selection parameters change.
    fn reload_selection(&mut self) {
        let Some(manifest) = self.ensure_manifest() else {
            return;
        };

        let instrument = self.params.instrument.value().max(0) as usize;
        let articulation = self.params.articulation.value().max(0) as usize;

        match manifest.articulation_sfz(instrument, articulation) {
            Some(path) => {
                self.engine.request_load(path);
            }
            None => {
                self.engine.all_sound_off();
                self.shared.set_status(STATUS_EMPTY);
            }
        }
    }

    fn sync_macros(&mut self) {
        // Advance all smoothers once per block, then forward changed 7-bit CCs.
        let smoothed = [
            self.params.dynamics.smoothed.next(),
            self.params.expression.smoothed.next(),
            self.params.vibrato.smoothed.next(),
            self.params.modulation.smoothed.next(),
        ];
        let ccs = [CC_DYNAMICS, CC_EXPRESSION, CC_VIBRATO, CC_MODULATION];

        for (index, cc) in ccs.iter().enumerate() {
            let value = (smoothed[index].clamp(0.0, 1.0) * 127.0).round() as i32;
            if value != self.last_macros[index] {
                self.last_macros[index] = value;
                self.engine.send_cc(*cc, value as u8, 0);
            }
        }
    }

    fn collect_events(
        &self,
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
                    cc: 0,
                }),
                NoteEvent::NoteOff {
                    timing,
                    key,
                    velocity,
                    ..
                } => key.number().map(|key| TimedEvent {
                    timing,
                    kind: EventKind::NoteOff,
                    key,
                    value: (velocity.clamp(0.0, 1.0) * 127.0).round() as u8,
                    cc: 0,
                }),
                NoteEvent::Choke { timing, key, .. } => key.number().map(|key| TimedEvent {
                    timing,
                    kind: EventKind::Choke,
                    key,
                    value: 0,
                    cc: 0,
                }),
                NoteEvent::MidiCC {
                    timing, cc, value, ..
                } => {
                    // CC 120 (all sound off) and CC 123 (all notes off).
                    let kind = if cc == 120 || cc == 123 {
                        EventKind::AllSoundOff
                    } else {
                        EventKind::Cc
                    };
                    Some(TimedEvent {
                        timing,
                        kind,
                        key: 0,
                        value: (value.clamp(0.0, 1.0) * 127.0).round() as u8,
                        cc,
                    })
                }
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

fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

impl Plugin for KlyntoneOrchestra {
    const NAME: &'static str = "Klyntone Orchestra";
    const VENDOR: &'static str = "Klyntone";
    const URL: &'static str = "https://github.com/dantejvar28/Klyntone";
    const EMAIL: &'static str = "hello@klyntone.local";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    // CCs are forwarded to libsfizz for the performance macros and for host
    // automation, so the wrapper must deliver them.
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();
    type Editor = EguiEditor<OrchestraApp>;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let egui_state = EguiEditorState::from_size(
            nice_plug::editor::dpi::LogicalSize {
                width: 1100.0,
                height: 700.0,
            },
            1.0,
        );
        let settings = EguiNiceSettings::new()
            .with_tile("Klyntone Orchestra")
            .with_resize_hint(ResizeHint::resizable().with_min_max_logical_size(
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: 700.0,
                    height: 500.0,
                }),
                Some(nice_plug::editor::dpi::LogicalSize {
                    width: 1920.0,
                    height: 1200.0,
                }),
            ));
        let manifest = self.ensure_manifest();
        let app = OrchestraApp::new(
            self.params.clone(),
            self.shared.clone(),
            manifest,
            manifest::locate_library_root(),
        );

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

        // `activate()` is called after the host has restored the plugin state,
        // so this picks up the persisted instrument/articulation on reopen.
        if !self.initial_load_done {
            self.initial_load_done = true;
            self.reload_selection();
        }

        true
    }

    fn reset(&mut self) {
        self.engine.clear();
        self.shared.set_active_voices(0);
        self.shared.set_peak(0.0);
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
        // Install any SFZ the loader thread has finished preparing. This is a
        // non-blocking `try_recv()`; the old synth keeps playing until the swap.
        self.engine.poll_loads();

        let instrument = self.params.instrument.value();
        let articulation = self.params.articulation.value();
        if instrument != self.last_instrument || articulation != self.last_articulation {
            self.last_instrument = instrument;
            self.last_articulation = articulation;
            self.reload_selection();
        }

        self.engine.drain_ui_commands();
        self.sync_macros();

        let mut events = [TimedEvent::default(); 1024];
        let event_count = self.collect_events(context, &mut events);

        let num_samples = buffer.samples();
        for event in events.iter().take(event_count) {
            let delay = (event.timing as usize).min(num_samples.saturating_sub(1));
            match event.kind {
                EventKind::NoteOn => self.engine.note_on(event.key, event.value, delay),
                EventKind::NoteOff | EventKind::Choke => {
                    self.engine.note_off(event.key, event.value, delay)
                }
                EventKind::Cc => self.engine.send_cc(event.cc, event.value, delay),
                EventKind::AllSoundOff => self.engine.all_sound_off(),
                EventKind::None => {}
            }
        }

        let gain = db_to_gain(self.params.gain.smoothed.next());
        self.engine.set_mic_mix(
            self.params.mic_close.value(),
            self.params.mic_room.value(),
            self.params.mic_hall.value(),
        );
        let started = Instant::now();

        let output = buffer.as_slice();
        if let [left, right, ..] = output {
            self.engine
                .render(&mut left[..num_samples], &mut right[..num_samples], gain);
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

impl Vst3Plugin for KlyntoneOrchestra {
    const VST3_CLASS_ID: [u8; 16] = *b"KlyntoneOrchstr1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Instrument,
        Vst3SubCategory::Sampler,
        Vst3SubCategory::Synth,
    ];
}

nice_plug::nice_export_vst3!(KlyntoneOrchestra);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::MAX_VOICES;

    #[test]
    fn gain_is_converted_from_decibels() {
        assert!((db_to_gain(0.0) - 1.0).abs() < 0.0001);
        assert!((db_to_gain(-6.0) - 0.501_187).abs() < 0.0001);
        assert!((db_to_gain(-60.0) - 0.001).abs() < 0.0001);
    }

    #[test]
    fn default_selection_is_first_manifest_instrument() {
        let manifest = Manifest::embedded().unwrap();
        let params = OrchestraParams::default();
        assert_eq!(params.instrument.value(), 0);
        assert_eq!(params.articulation.value(), 0);
        assert_eq!(manifest.instrument(0).unwrap().group, "strings");
    }

    #[test]
    fn gain_and_selection_params_have_stable_ids() {
        use nice_plug::prelude::Params;
        let params = OrchestraParams::default();
        let ids: Vec<String> = params
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        for expected in [
            "output_gain",
            "instr_sel",
            "artic_sel",
            "dyn_cc",
            "expr_cc",
            "vib_cc",
            "mod_cc",
            "mic_close",
            "mic_room",
            "mic_hall",
        ] {
            assert!(
                ids.contains(&expected.to_owned()),
                "missing param {expected}"
            );
        }
    }

    #[test]
    fn max_voices_constant_is_reported() {
        assert_eq!(MAX_VOICES, 128);
    }

    #[test]
    fn async_loader_installs_a_real_sonatina_preset_when_available() {
        let manifest = Manifest::embedded().unwrap();
        let Some(path) = manifest.articulation_sfz(0, 0) else {
            eprintln!("Sonatina not installed; skipping async loader test");
            return;
        };

        let shared = SharedState::new();
        let mut engine = OrchestraEngine::new(shared.clone());
        engine.prepare(48_000.0, 512);
        engine.set_freewheeling(true);
        engine.request_load(path);

        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        while engine.status_ready() == false && Instant::now() < deadline {
            engine.poll_loads();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            engine.status_ready(),
            "loader did not install the SFZ in 10 s"
        );

        engine.note_on(60, 100, 0);
        let mut left = vec![0.0f32; 512];
        let mut right = vec![0.0f32; 512];
        let mut peak = 0.0f32;
        for _ in 0..8 {
            peak = peak.max(engine.render(&mut left, &mut right, 1.0));
        }
        assert!(peak > 1e-4, "real preset rendered silence, peak={peak}");
    }
}
