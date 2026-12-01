//! Piano en pantalla, al estilo LMMS.
//!
//! Dibuja dos octavas más el C de la octava siguiente a partir de la octava
//! actual. Ilumina las notas que están sonando (teclado QWERTY o mouse) y
//! muestra la tecla de computadora asociada a cada nota. El click izquierdo
//! emite `NoteOn`/`NoteOff` por la misma ruta MIDI en vivo que el teclado.

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use klyntone_ui::theme::palette;

use crate::computer_keyboard::{KeyboardCommand, MAX_OCTAVE, NOTE_VELOCITY, label_for_note};

const WHITE_SEMITONES: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
/// Octavas completas dibujadas, más el C de la siguiente.
const OCTAVES: usize = 2;
const WHITE_KEYS: usize = OCTAVES * 7 + 1;
const KEY_HEIGHT: f32 = 132.0;
const BLACK_WIDTH_FACTOR: f32 = 0.62;
const BLACK_HEIGHT_FACTOR: f32 = 0.62;
/// Teclas negras dentro de una octava (C#, D#, F#, G#, A#).
const BLACK_AFTER_WHITE: [bool; 7] = [true, true, false, true, true, true, false];

const WHITE_KEY: Color32 = palette::N8;
const WHITE_KEY_HIGHLIGHT: Color32 = palette::N9;
const WHITE_KEY_DISABLED: Color32 = palette::N4;
const WHITE_KEY_TEXT: Color32 = palette::N0;
const BLACK_KEY: Color32 = palette::N2;
const BLACK_KEY_HIGHLIGHT: Color32 = palette::N3;
const BLACK_KEY_TEXT: Color32 = palette::N8;
const ACTIVE_KEY: Color32 = palette::A500;
const ACTIVE_KEY_TEXT: Color32 = palette::N0;
const KEY_BORDER: Color32 = palette::N5;

/// Estado del piano en pantalla.
#[derive(Debug, Default)]
pub struct ScreenKeyboard {
    /// Nota que el mouse está tocando ahora mismo.
    held: Option<u8>,
}

impl ScreenKeyboard {
    /// Nota sostenida con el mouse, si hay alguna.
    pub fn held(&self) -> Option<u8> {
        self.held
    }

    /// Actualiza la nota del mouse y devuelve los cambios MIDI necesarios.
    ///
    /// Deslizar el mouse de una tecla a otra suelta la anterior y toca la
    /// nueva, igual que un glissando.
    pub fn update(&mut self, note: Option<u8>) -> Vec<KeyboardCommand> {
        if note == self.held {
            return Vec::new();
        }
        let mut commands = Vec::with_capacity(2);
        if let Some(previous) = self.held {
            commands.push(KeyboardCommand::NoteOff { note: previous });
        }
        self.held = note;
        if let Some(note) = note {
            commands.push(KeyboardCommand::NoteOn {
                note,
                velocity: NOTE_VELOCITY,
            });
        }
        commands
    }

    /// Suelta la nota del mouse (por ejemplo al cambiar de pestaña).
    pub fn release(&mut self) -> Vec<KeyboardCommand> {
        self.update(None)
    }

    /// Dibuja el piano y devuelve los cambios MIDI provocados por el mouse.
    ///
    /// `computer_held` contiene las notas que el teclado QWERTY mantiene
    /// pulsadas; se suman a la nota del mouse para iluminar las teclas.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        base_octave: u8,
        computer_held: &[u8],
    ) -> Vec<KeyboardCommand> {
        let width = ui.available_width().max(240.0);
        let height = ui.available_height().clamp(90.0, KEY_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());

        let pointer = ui.input(|input| input.pointer.interact_pos());
        let primary_down = ui.input(|input| input.pointer.primary_down());
        let pressed_note = if primary_down && response.is_pointer_button_down_on() {
            pointer.and_then(|pos| note_at(rect, pos, base_octave))
        } else {
            None
        };
        let commands = self.update(pressed_note);

        let is_active = |note: Option<u8>| {
            note.is_some_and(|note| self.held == Some(note) || computer_held.contains(&note))
        };
        let painter = ui.painter_at(rect);
        let white_width = rect.width() / WHITE_KEYS as f32;

        // Teclas blancas.
        for index in 0..WHITE_KEYS {
            let left = rect.left() + index as f32 * white_width;
            let key_rect = Rect::from_min_max(
                pos2(left, rect.top()),
                pos2(left + white_width, rect.bottom()),
            );
            let note = white_note(index, base_octave);
            let active = is_active(note);
            let fill = if active {
                ACTIVE_KEY
            } else if note.is_some() {
                WHITE_KEY
            } else {
                WHITE_KEY_DISABLED
            };
            let key_face = key_rect.shrink2(vec2(0.5, 0.5));
            painter.rect_filled(key_face, CornerRadius::same(2), fill);
            if !active && note.is_some() {
                let highlight = Rect::from_min_max(
                    key_face.left_top(),
                    pos2(key_face.right(), key_face.top() + 2.0),
                );
                painter.rect_filled(highlight, CornerRadius::same(2), WHITE_KEY_HIGHLIGHT);
            }
            painter.rect_stroke(
                key_face,
                CornerRadius::same(2),
                Stroke::new(1.0, KEY_BORDER),
                StrokeKind::Inside,
            );
            let text_color = if is_active(note) {
                ACTIVE_KEY_TEXT
            } else {
                WHITE_KEY_TEXT
            };
            if let Some(note) = note.filter(|note| note % 12 == 0) {
                // Keep a 12px safe margin: the label used to sit 6px from the
                // bottom edge and was clipped by the key border.
                painter.text(
                    pos2(key_rect.center().x, key_rect.bottom() - 12.0),
                    Align2::CENTER_BOTTOM,
                    note_octave_label(note),
                    FontId::monospace(9.0),
                    text_color.gamma_multiply(0.75),
                );
            }
            if let Some(note) = note
                && let Some(label) = label_for_note(note, base_octave)
            {
                // QWERTY label above the octave label, sharing the safe area.
                painter.text(
                    pos2(key_rect.center().x, key_rect.bottom() - 34.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(11.0),
                    text_color,
                );
            }
        }

        // Teclas negras encima de las blancas.
        let black_height = rect.height() * BLACK_HEIGHT_FACTOR;
        for index in 0..WHITE_KEYS - 1 {
            if !BLACK_AFTER_WHITE[index % 7] {
                continue;
            }
            let center_x = rect.left() + (index as f32 + 1.0) * white_width;
            let black_width = white_width * BLACK_WIDTH_FACTOR;
            let key_rect = Rect::from_min_max(
                pos2(center_x - black_width / 2.0, rect.top()),
                pos2(center_x + black_width / 2.0, rect.top() + black_height),
            );
            let note = black_note(index, base_octave);
            let active = is_active(note);
            let fill = if active { ACTIVE_KEY } else { BLACK_KEY };
            painter.rect_filled(key_rect, CornerRadius::same(2), fill);
            if !active {
                let highlight = Rect::from_min_max(
                    key_rect.left_top(),
                    pos2(key_rect.right(), key_rect.top() + 2.0),
                );
                painter.rect_filled(highlight, CornerRadius::same(2), BLACK_KEY_HIGHLIGHT);
            }
            painter.rect_stroke(
                key_rect,
                CornerRadius::same(2),
                Stroke::new(1.0, KEY_BORDER),
                StrokeKind::Inside,
            );
            let text_color = if is_active(note) {
                ACTIVE_KEY_TEXT
            } else {
                BLACK_KEY_TEXT
            };
            if let Some(note) = note
                && let Some(label) = label_for_note(note, base_octave)
            {
                painter.text(
                    pos2(key_rect.center().x, key_rect.bottom() - 9.0),
                    Align2::CENTER_BOTTOM,
                    label,
                    FontId::proportional(10.0),
                    text_color,
                );
            }
        }

        commands
    }
}

fn white_note(index: usize, base_octave: u8) -> Option<u8> {
    let base = (base_octave.min(MAX_OCTAVE) as u16 + 1) * 12;
    let note = base + (index / 7) as u16 * 12 + WHITE_SEMITONES[index % 7] as u16;
    (note <= 127).then_some(note as u8)
}

fn black_note(index: usize, base_octave: u8) -> Option<u8> {
    white_note(index, base_octave)
        .filter(|note| *note < 127)
        .map(|note| note + 1)
}

fn note_octave_label(note: u8) -> String {
    format!("C{}", note as i16 / 12 - 1)
}

/// Nota bajo el puntero, o `None` si el punto queda fuera del teclado.
fn note_at(rect: Rect, pointer: Pos2, base_octave: u8) -> Option<u8> {
    if !rect.contains(pointer) {
        return None;
    }
    let white_width = rect.width() / WHITE_KEYS as f32;
    let black_height = rect.height() * BLACK_HEIGHT_FACTOR;
    if white_width > 0.0 && pointer.y <= rect.top() + black_height {
        for index in 0..WHITE_KEYS - 1 {
            if !BLACK_AFTER_WHITE[index % 7] {
                continue;
            }
            let center_x = rect.left() + (index as f32 + 1.0) * white_width;
            let black_width = white_width * BLACK_WIDTH_FACTOR;
            let inside = pointer.x >= center_x - black_width / 2.0
                && pointer.x <= center_x + black_width / 2.0;
            if inside && let Some(note) = black_note(index, base_octave) {
                return Some(note);
            }
        }
    }
    if white_width <= 0.0 {
        return None;
    }
    let index = ((pointer.x - rect.left()) / white_width).floor();
    let index = (index as isize).clamp(0, WHITE_KEYS as isize - 1) as usize;
    white_note(index, base_octave)
}

/// Teclas con atajo QWERTY para mostrar en la ayuda del panel.
pub fn shortcut_hint() -> String {
    let keys = [
        Key::Z,
        Key::S,
        Key::X,
        Key::D,
        Key::C,
        Key::V,
        Key::G,
        Key::B,
        Key::H,
        Key::N,
        Key::J,
        Key::M,
        Key::Q,
        Key::Num2,
        Key::W,
        Key::Num3,
        Key::E,
        Key::R,
        Key::Num5,
        Key::T,
        Key::Num6,
        Key::Y,
        Key::Num7,
        Key::U,
        Key::I,
    ];
    keys.iter()
        .filter_map(|key| crate::computer_keyboard::key_label(*key))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Nota que toca una tecla de computadora, expuesta para pruebas de ruteo.
#[cfg(test)]
fn qwerty_note(key: Key) -> Option<u8> {
    crate::computer_keyboard::note_for_key(key, 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyboard_rect() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(150.0, 100.0))
    }

    #[test]
    fn mouse_click_on_white_and_black_keys_maps_to_notes() {
        let rect = keyboard_rect();
        // 15 teclas blancas de 10 px: C4, D4, E4, F4, G4, A4, B4, C5…
        assert_eq!(note_at(rect, pos2(5.0, 95.0), 4), Some(60));
        assert_eq!(note_at(rect, pos2(15.0, 95.0), 4), Some(62));
        assert_eq!(note_at(rect, pos2(25.0, 95.0), 4), Some(64));
        assert_eq!(note_at(rect, pos2(35.0, 95.0), 4), Some(65));
        // C#4 ocupa el centro del borde entre C y D, sólo en la mitad de arriba.
        assert_eq!(note_at(rect, pos2(10.0, 10.0), 4), Some(61));
        assert_eq!(note_at(rect, pos2(10.0, 95.0), 4), Some(62));
        // La octava base desplaza todo el teclado.
        assert_eq!(note_at(rect, pos2(5.0, 95.0), 5), Some(72));
        // Fuera del rect no hay nota.
        assert_eq!(note_at(rect, pos2(500.0, 95.0), 4), None);
    }

    #[test]
    fn mouse_press_and_release_emit_note_on_and_off() {
        let mut keyboard = ScreenKeyboard::default();
        assert_eq!(
            keyboard.update(Some(60)),
            vec![KeyboardCommand::NoteOn {
                note: 60,
                velocity: NOTE_VELOCITY,
            }]
        );
        assert_eq!(keyboard.held(), Some(60));
        assert!(keyboard.update(Some(60)).is_empty());
        assert_eq!(
            keyboard.update(Some(64)),
            vec![
                KeyboardCommand::NoteOff { note: 60 },
                KeyboardCommand::NoteOn {
                    note: 64,
                    velocity: NOTE_VELOCITY,
                },
            ]
        );
        assert_eq!(
            keyboard.release(),
            vec![KeyboardCommand::NoteOff { note: 64 }]
        );
        assert_eq!(keyboard.held(), None);
        assert!(keyboard.release().is_empty());
    }

    #[test]
    fn high_octave_notes_beyond_midi_are_disabled() {
        // Octava 8: las teclas superiores pasarían de 127 y no deben sonar.
        assert_eq!(white_note(0, 8), Some(108));
        assert_eq!(white_note(14, 8), None);
        assert_eq!(black_note(13, 8), None);
        assert_eq!(white_note(1, 4), Some(62));
    }

    #[test]
    fn qwerty_notes_can_be_lit_on_the_piano() {
        assert_eq!(qwerty_note(Key::Z), Some(60));
        assert_eq!(qwerty_note(Key::Q), Some(72));
        assert_eq!(label_for_note(60, 4), Some("Z"));
    }

    #[test]
    fn shortcut_hint_lists_every_mapped_key() {
        let hint = shortcut_hint();
        assert!(hint.starts_with("Z S X"));
        assert!(hint.contains("Q 2 W 3 E"));
        assert!(hint.ends_with('I'));
    }
}
