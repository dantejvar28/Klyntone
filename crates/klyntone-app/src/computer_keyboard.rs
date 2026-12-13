//! Teclado de la computadora como teclado MIDI de dos octavas.
//!
//! La fila inferior (`Z S X D C V G B H N J M`) toca la octava base y la
//! superior (`Q 2 W 3 E R 5 T 6 Y 7 U`) la siguiente. `I` es el C de la octava
//! posterior. La octava se cambia con `[` / `]` (o Mayús+`Z` / Mayús+`X`).

use std::collections::BTreeMap;

use eframe::egui::{Key, Modifiers};

pub const MIN_OCTAVE: u8 = 0;
pub const MAX_OCTAVE: u8 = 8;
pub const DEFAULT_OCTAVE: u8 = 4;
pub const NOTE_VELOCITY: u8 = 100;

const LOWER_ROW: [(Key, u8); 12] = [
    (Key::Z, 0),
    (Key::S, 1),
    (Key::X, 2),
    (Key::D, 3),
    (Key::C, 4),
    (Key::V, 5),
    (Key::G, 6),
    (Key::B, 7),
    (Key::H, 8),
    (Key::N, 9),
    (Key::J, 10),
    (Key::M, 11),
];

const UPPER_ROW: [(Key, u8); 12] = [
    (Key::Q, 12),
    (Key::Num2, 13),
    (Key::W, 14),
    (Key::Num3, 15),
    (Key::E, 16),
    (Key::R, 17),
    (Key::Num5, 18),
    (Key::T, 19),
    (Key::Num6, 20),
    (Key::Y, 21),
    (Key::Num7, 22),
    (Key::U, 23),
];

/// Acción MIDI generada por el teclado de la computadora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardCommand {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
    AllNotesOff,
}

/// Etiqueta que se muestra en el piano en pantalla para una tecla de la
/// computadora (`Num2` se muestra como `2`).
pub fn key_label(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Z => "Z",
        Key::S => "S",
        Key::X => "X",
        Key::D => "D",
        Key::C => "C",
        Key::V => "V",
        Key::G => "G",
        Key::B => "B",
        Key::H => "H",
        Key::N => "N",
        Key::J => "J",
        Key::M => "M",
        Key::Q => "Q",
        Key::Num2 => "2",
        Key::W => "W",
        Key::Num3 => "3",
        Key::E => "E",
        Key::R => "R",
        Key::Num5 => "5",
        Key::T => "T",
        Key::Num6 => "6",
        Key::Y => "Y",
        Key::Num7 => "7",
        Key::U => "U",
        Key::I => "I",
        _ => return None,
    })
}

/// Etiqueta de la tecla de computadora que toca `note` con la octava dada.
///
/// Se usa en el piano en pantalla; devuelve `None` para notas que no tienen
/// atajo (por ejemplo las que sólo se pueden tocar con el mouse).
pub fn label_for_note(note: u8, base_octave: u8) -> Option<&'static str> {
    LOWER_ROW
        .iter()
        .chain(UPPER_ROW.iter())
        .map(|(key, _)| *key)
        .chain(std::iter::once(Key::I))
        .find(|key| note_for_key(*key, base_octave) == Some(note))
        .and_then(key_label)
}

/// Semitono de una tecla respecto de la octava base.
pub fn semitone_for_key(key: Key) -> Option<u8> {
    if key == Key::I {
        return Some(24);
    }
    LOWER_ROW
        .iter()
        .chain(UPPER_ROW.iter())
        .find_map(|(candidate, semitone)| (*candidate == key).then_some(*semitone))
}

/// Nota MIDI de una tecla para la octava base dada.
///
/// Las notas fuera de 0..=127 se descartan: con la octava 8 la fila superior
/// se acerca al límite de MIDI.
pub fn note_for_key(key: Key, base_octave: u8) -> Option<u8> {
    let semitone = semitone_for_key(key)? as u16;
    let note = (base_octave.min(MAX_OCTAVE) as u16 + 1) * 12 + semitone;
    (note <= 127).then_some(note as u8)
}

/// Desplazamiento de octava solicitado por una tecla.
pub fn octave_delta_for_key(key: Key, modifiers: Modifiers) -> Option<i8> {
    match key {
        Key::OpenBracket | Key::Minus => Some(-1),
        Key::CloseBracket | Key::Equals | Key::Plus => Some(1),
        Key::Z if modifiers.shift => Some(-1),
        Key::X if modifiers.shift => Some(1),
        _ => None,
    }
}

/// Aplica `delta` a la octava base respetando los límites.
pub fn shift_octave(octave: u8, delta: i8) -> u8 {
    (octave as i16 + delta as i16).clamp(MIN_OCTAVE as i16, MAX_OCTAVE as i16) as u8
}

/// Estado del teclado de la computadora: octava actual y teclas sostenidas.
#[derive(Debug, Clone)]
pub struct KeyboardState {
    enabled: bool,
    octave: u8,
    held: BTreeMap<Key, u8>,
}

impl Default for KeyboardState {
    fn default() -> Self {
        Self {
            // El teclado MIDI de computadora funciona sin configuración previa:
            // al abrir Klyntone las teclas Z/S/X… ya tocan el instrumento y el
            // dock inferior muestra el piano en la pestaña «Teclado».
            enabled: true,
            octave: DEFAULT_OCTAVE,
            held: BTreeMap::new(),
        }
    }
}

impl KeyboardState {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn octave(&self) -> u8 {
        self.octave
    }

    /// Notas que están sonando ahora mismo. El piano en pantalla las ilumina.
    pub fn held_notes(&self) -> impl Iterator<Item = u8> + '_ {
        self.held.values().copied()
    }

    /// Activa o desactiva el teclado. Al desactivarlo suelta todas las notas.
    pub fn set_enabled(&mut self, enabled: bool) -> Vec<KeyboardCommand> {
        if self.enabled == enabled {
            return Vec::new();
        }
        self.enabled = enabled;
        self.held.clear();
        if enabled {
            Vec::new()
        } else {
            vec![KeyboardCommand::AllNotesOff]
        }
    }

    /// Olvida las notas sostenidas sin emitir MIDI (el motor fue reconstruido).
    pub fn forget_notes(&mut self) {
        self.held.clear();
    }

    /// Cambia la octava; cualquier nota sostenida se suelta antes.
    pub fn shift_octave(&mut self, delta: i8) -> Vec<KeyboardCommand> {
        let commands = self.release_all();
        self.octave = shift_octave(self.octave, delta);
        commands
    }

    /// Suelta todas las notas sostenidas con un único All Notes Off.
    pub fn release_all(&mut self) -> Vec<KeyboardCommand> {
        if self.held.is_empty() {
            return Vec::new();
        }
        self.held.clear();
        vec![KeyboardCommand::AllNotesOff]
    }

    /// Procesa una tecla de egui.
    ///
    /// `accepts_input` es falso cuando el foco está en un campo de texto o
    /// DragValue, o cuando hay Ctrl/Alt: en ese caso se sueltan las notas y no
    /// se disparan nuevas.
    pub fn handle_key(
        &mut self,
        key: Key,
        pressed: bool,
        repeat: bool,
        modifiers: Modifiers,
        accepts_input: bool,
    ) -> Vec<KeyboardCommand> {
        if !self.enabled {
            return Vec::new();
        }
        if !accepts_input || modifiers.command || modifiers.ctrl || modifiers.alt {
            return self.release_all();
        }
        if !pressed {
            return self
                .held
                .remove(&key)
                .map(|note| vec![KeyboardCommand::NoteOff { note }])
                .unwrap_or_default();
        }
        if repeat {
            return Vec::new();
        }
        if let Some(delta) = octave_delta_for_key(key, modifiers) {
            return self.shift_octave(delta);
        }
        // Mayús se reserva para los atajos existentes (Mayús+D/S/E/T, etc.).
        if modifiers.shift || self.held.contains_key(&key) {
            return Vec::new();
        }
        let Some(note) = note_for_key(key, self.octave) else {
            return Vec::new();
        };
        self.held.insert(key, note);
        vec![KeyboardCommand::NoteOn {
            note,
            velocity: NOTE_VELOCITY,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_is_enabled_without_any_configuration() {
        let state = KeyboardState::default();
        assert!(state.enabled());
        assert_eq!(state.octave(), DEFAULT_OCTAVE);
        assert_eq!(state.held_notes().count(), 0);
    }

    #[test]
    fn maps_two_octaves_and_next_c() {
        assert_eq!(note_for_key(Key::Z, 4), Some(60));
        assert_eq!(note_for_key(Key::S, 4), Some(61));
        assert_eq!(note_for_key(Key::X, 4), Some(62));
        assert_eq!(note_for_key(Key::M, 4), Some(71));
        assert_eq!(note_for_key(Key::Q, 4), Some(72));
        assert_eq!(note_for_key(Key::U, 4), Some(83));
        assert_eq!(note_for_key(Key::I, 4), Some(84));
        assert_eq!(note_for_key(Key::Space, 4), None);
        assert_eq!(note_for_key(Key::Num2, 4), Some(73));
    }

    #[test]
    fn octave_is_clamped_to_supported_range() {
        assert_eq!(shift_octave(MIN_OCTAVE, -1), MIN_OCTAVE);
        assert_eq!(shift_octave(MAX_OCTAVE, 1), MAX_OCTAVE);
        assert_eq!(shift_octave(4, 1), 5);
        assert_eq!(shift_octave(4, -1), 3);
        assert_eq!(note_for_key(Key::Z, MIN_OCTAVE), Some(12));
        assert_eq!(note_for_key(Key::Z, MAX_OCTAVE), Some(108));
    }

    #[test]
    fn press_and_release_emit_note_on_and_off() {
        let mut state = KeyboardState::default();
        state.set_enabled(true);
        assert_eq!(
            state.handle_key(Key::Z, true, false, Modifiers::NONE, true),
            vec![KeyboardCommand::NoteOn {
                note: 60,
                velocity: NOTE_VELOCITY,
            }]
        );
        assert_eq!(
            state.handle_key(Key::Z, true, true, Modifiers::NONE, true),
            Vec::new(),
            "key repeat must not retrigger the note"
        );
        assert_eq!(
            state.handle_key(Key::Z, false, false, Modifiers::NONE, true),
            vec![KeyboardCommand::NoteOff { note: 60 }]
        );
        assert_eq!(
            state.handle_key(Key::Z, false, false, Modifiers::NONE, true),
            Vec::new(),
            "a second release is ignored"
        );
    }

    #[test]
    fn focus_or_modifier_blocks_notes_and_releases_held() {
        let mut state = KeyboardState::default();
        state.set_enabled(true);
        assert!(
            state
                .handle_key(Key::Z, true, false, Modifiers::NONE, false)
                .is_empty(),
            "a focused text field must swallow note keys"
        );
        assert!(
            state
                .handle_key(Key::Z, true, false, Modifiers::CTRL, true)
                .is_empty()
        );
        assert!(
            state
                .handle_key(Key::Z, true, false, Modifiers::ALT, true)
                .is_empty()
        );

        let _ = state.handle_key(Key::Z, true, false, Modifiers::NONE, true);
        assert_eq!(
            state.handle_key(Key::X, true, false, Modifiers::CTRL, true),
            vec![KeyboardCommand::AllNotesOff],
            "holding Ctrl releases the note that is sounding"
        );
    }

    #[test]
    fn disabling_sends_all_notes_off() {
        let mut state = KeyboardState::default();
        assert!(state.set_enabled(true).is_empty());
        let _ = state.handle_key(Key::Z, true, false, Modifiers::NONE, true);
        assert_eq!(state.set_enabled(false), vec![KeyboardCommand::AllNotesOff]);
        assert!(!state.enabled());
        assert!(
            state
                .handle_key(Key::Z, true, false, Modifiers::NONE, true)
                .is_empty(),
            "a disabled keyboard ignores keys"
        );
    }

    #[test]
    fn note_labels_match_the_qwerty_mapping() {
        assert_eq!(label_for_note(60, 4), Some("Z"));
        assert_eq!(label_for_note(61, 4), Some("S"));
        assert_eq!(label_for_note(62, 4), Some("X"));
        assert_eq!(label_for_note(72, 4), Some("Q"));
        assert_eq!(label_for_note(73, 4), Some("2"));
        assert_eq!(label_for_note(84, 4), Some("I"));
        // The label follows the current octave.
        assert_eq!(label_for_note(60, 5), None);
        assert_eq!(label_for_note(72, 5), Some("Z"));
        assert_eq!(label_for_note(40, 4), None);
        assert_eq!(key_label(Key::Num2), Some("2"));
    }

    #[test]
    fn held_notes_follow_press_and_release_for_highlighting() {
        let mut state = KeyboardState::default();
        state.set_enabled(true);
        assert_eq!(state.held_notes().count(), 0);
        let _ = state.handle_key(Key::Z, true, false, Modifiers::NONE, true);
        let _ = state.handle_key(Key::C, true, false, Modifiers::NONE, true);
        let held: Vec<u8> = state.held_notes().collect();
        assert!(held.contains(&60), "the piano must light C4 for Z");
        assert!(held.contains(&64), "the piano must light E4 for C");
        let _ = state.handle_key(Key::Z, false, false, Modifiers::NONE, true);
        let held: Vec<u8> = state.held_notes().collect();
        assert!(!held.contains(&60));
        assert!(held.contains(&64));
        state.release_all();
        assert_eq!(state.held_notes().count(), 0);
    }

    #[test]
    fn octave_keys_shift_and_release_held_notes() {
        let mut state = KeyboardState::default();
        state.set_enabled(true);
        let _ = state.handle_key(Key::Z, true, false, Modifiers::NONE, true);
        assert_eq!(
            state.handle_key(Key::CloseBracket, true, false, Modifiers::NONE, true),
            vec![KeyboardCommand::AllNotesOff]
        );
        assert_eq!(state.octave(), 5);
        assert_eq!(
            state.handle_key(Key::Z, true, false, Modifiers::NONE, true),
            vec![KeyboardCommand::NoteOn {
                note: 72,
                velocity: NOTE_VELOCITY,
            }]
        );

        let mut state = KeyboardState::default();
        state.set_enabled(true);
        for _ in 0..20 {
            let _ = state.shift_octave(1);
        }
        assert_eq!(state.octave(), MAX_OCTAVE);
        for _ in 0..20 {
            let _ = state.shift_octave(-1);
        }
        assert_eq!(state.octave(), MIN_OCTAVE);
    }

    #[test]
    fn shift_plus_z_x_changes_octave_without_playing() {
        let mut state = KeyboardState::default();
        state.set_enabled(true);
        assert_eq!(
            state.handle_key(Key::Z, true, false, Modifiers::SHIFT, true),
            Vec::new()
        );
        assert_eq!(state.octave(), 3);
        assert_eq!(
            state.handle_key(Key::X, true, false, Modifiers::SHIFT, true),
            Vec::new()
        );
        assert_eq!(state.octave(), 4);
        assert!(
            state
                .handle_key(Key::D, true, false, Modifiers::SHIFT, true)
                .is_empty(),
            "Shift keeps the existing application shortcuts untouched"
        );
    }

    #[test]
    fn computer_keyboard_note_produces_audio_with_transport_stopped() {
        use klyntone_audio::ProjectProcessor as _;
        use klyntone_audio::project_processor::{
            LiveMidiCommand, LiveMidiMessage, ProjectProcessor,
        };
        use klyntone_audio::{MixSnapshot, TrackMix};
        use klyntone_core::{EffectSlot, PluginFormat, PluginSlotId, Project, TrackKind};

        let path = std::path::Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let Some(note) = note_for_key(Key::Z, 4) else {
            panic!("Z must map to a note");
        };
        let mut project = Project::new("computer-keyboard-live", 48_000);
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
                    note,
                    velocity: NOTE_VELOCITY,
                },
            })
            .unwrap();

        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![TrackMix::default()],
        };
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
            "the computer keyboard note produced non-finite audio"
        );
        assert!(
            peak > 1e-5,
            "a computer keyboard NoteOn with the transport stopped produced silence"
        );
    }
}
