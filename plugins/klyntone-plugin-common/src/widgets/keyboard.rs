//! Two-octave audition keyboard with black-key priority and note gate.
//!
//! The widget calls `on_note_on` once when a key is pressed, keeps the note
//! while the pointer stays on it, and calls `on_note_off` on release or when the
//! pointer moves to another key (glissando). No audio code lives here.

use egui::{
    Align2, CursorIcon, Id, Pos2, Rect, Response, Sense, Stroke, Ui, WidgetInfo, accesskit::Role,
    pos2, vec2,
};

use crate::paint;
use crate::theme::{font_data, palette, with_alpha};

/// Number of audible octaves in the audition keyboard.
pub const OCTAVES: usize = 2;
/// White keys in two octaves.
pub const WHITE_KEYS: usize = 14;
/// Black keys in two octaves.
pub const BLACK_KEYS: usize = 10;
/// Semitone offsets of the white keys inside an octave.
pub const WHITE_STEPS: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
/// Semitone offsets of the black keys inside an octave.
pub const BLACK_STEPS: [u8; 5] = [1, 3, 6, 8, 10];
/// White-key indices where a black key sits (the boundary to its right).
pub const BLACK_BOUNDARIES: [usize; 5] = [1, 2, 4, 5, 6];

/// Note lifecycle emitted by the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoteEvent {
    /// Key pressed or glissando entered a new key.
    On {
        /// MIDI note.
        note: u8,
        /// 0..1 velocity derived from the vertical press position.
        velocity: f32,
    },
    /// Key released or glissando left the previous key.
    Off {
        /// MIDI note.
        note: u8,
    },
}

/// Result of updating the pointer note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoteChange {
    /// Note released this frame.
    pub off: Option<u8>,
    /// Note started this frame.
    pub on: Option<u8>,
}

/// Small state machine that guarantees one note-on per press and one note-off
/// per release, without retriggering while the pointer stays on a key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoteTracker {
    current: Option<u8>,
}

impl NoteTracker {
    /// Current pointer note.
    pub fn current(self) -> Option<u8> {
        self.current
    }

    /// Feeds the note under the pointer. Returns the release/attack pair.
    pub fn pointer(&mut self, note: Option<u8>) -> NoteChange {
        if note == self.current {
            return NoteChange::default();
        }
        let change = NoteChange {
            off: self.current,
            on: note,
        };
        self.current = note;
        change
    }

    /// Releases the current note (pointer left the keyboard).
    pub fn release(&mut self) -> Option<u8> {
        self.current.take()
    }
}

/// Notes and rects of the 14 white keys.
pub fn white_keys(rect: Rect, first_note: u8) -> [(u8, Rect); WHITE_KEYS] {
    let width = rect.width() / WHITE_KEYS as f32;
    let mut keys = [(0u8, Rect::NOTHING); WHITE_KEYS];
    for octave in 0..OCTAVES {
        for (step_index, step) in WHITE_STEPS.iter().enumerate() {
            let index = octave * 7 + step_index;
            let left = rect.left() + width * index as f32;
            let key = Rect::from_min_max(pos2(left, rect.top()), pos2(left + width, rect.bottom()));
            keys[index] = (first_note + (octave as u8) * 12 + step, key);
        }
    }
    keys
}

/// Notes and rects of the 10 black keys, centered on white-key boundaries.
pub fn black_keys(rect: Rect, first_note: u8) -> [(u8, Rect); BLACK_KEYS] {
    let white_width = rect.width() / WHITE_KEYS as f32;
    let black_width = white_width * 0.62;
    let black_height = rect.height() * 0.62;
    let mut keys = [(0u8, Rect::NOTHING); BLACK_KEYS];
    for octave in 0..OCTAVES {
        for (index, (boundary, step)) in BLACK_BOUNDARIES.iter().zip(BLACK_STEPS.iter()).enumerate()
        {
            let boundary = octave * 7 + *boundary;
            let center_x = rect.left() + white_width * boundary as f32;
            let key = Rect::from_min_max(
                pos2(center_x - black_width * 0.5, rect.top()),
                pos2(center_x + black_width * 0.5, rect.top() + black_height),
            );
            let slot = octave * 5 + index;
            keys[slot] = (first_note + (octave as u8) * 12 + step, key);
        }
    }
    keys
}

/// Black keys win the hit test even where they overlap a white key.
pub fn hit_test(rect: Rect, first_note: u8, pointer: Pos2) -> Option<u8> {
    if !rect.contains(pointer) {
        return None;
    }
    for (note, key) in black_keys(rect, first_note) {
        if key.contains(pointer) {
            return Some(note);
        }
    }
    let white_width = rect.width() / WHITE_KEYS as f32;
    let index = (((pointer.x - rect.left()) / white_width).floor() as usize).min(WHITE_KEYS - 1);
    Some(white_keys(rect, first_note)[index].0)
}

/// Two-octave keyboard widget.
pub struct PianoKeyboard<'a> {
    id: Id,
    first_note: u8,
    active: &'a dyn Fn(u8) -> bool,
    on_event: &'a mut dyn FnMut(NoteEvent),
    width: Option<f32>,
    height: f32,
}

impl<'a> PianoKeyboard<'a> {
    /// Creates a keyboard starting at `first_note` (48 = C3).
    pub fn new(
        id_source: impl std::hash::Hash + std::fmt::Debug,
        first_note: u8,
        active: &'a dyn Fn(u8) -> bool,
        on_event: &'a mut dyn FnMut(NoteEvent),
    ) -> Self {
        Self {
            id: Id::unique(id_source),
            first_note,
            active,
            on_event,
            width: None,
            height: 72.0,
        }
    }

    /// Fixed width. Defaults to the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Keyboard height (72 px by default).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.clamp(40.0, 180.0);
        self
    }

    /// Paints and handles the keyboard.
    pub fn show(self, ui: &mut Ui) -> Response {
        let enabled = ui.is_enabled();
        let width = self
            .width
            .unwrap_or_else(|| ui.available_width().max(280.0));
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height), sense);

        #[derive(Clone, Copy, Default)]
        struct KeyboardState {
            tracker: NoteTracker,
        }

        let mut state = ui
            .data(|data| data.get_temp::<KeyboardState>(self.id))
            .unwrap_or_default();

        let pointer_down = enabled && (response.is_pointer_button_down_on() || response.dragged());
        let pointer_note = if pointer_down {
            response
                .interact_pointer_pos()
                .and_then(|pointer| hit_test(rect, self.first_note, pointer))
        } else {
            None
        };
        let velocity = response
            .interact_pointer_pos()
            .map(|pointer| {
                (0.45 + 0.55 * ((pointer.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0))
                    .clamp(0.0, 1.0)
            })
            .unwrap_or(0.8);

        let change = state.tracker.pointer(pointer_note);
        if let Some(note) = change.off {
            (self.on_event)(NoteEvent::Off { note });
        }
        if let Some(note) = change.on {
            (self.on_event)(NoteEvent::On { note, velocity });
        }

        let hover_note = if enabled && !pointer_down {
            response
                .hover_pos()
                .and_then(|pointer| hit_test(rect, self.first_note, pointer))
        } else {
            None
        };

        ui.data_mut(|data| data.insert_temp(self.id, state));

        if ui.is_rect_visible(rect) {
            let painter = ui
                .painter()
                .with_clip_rect(ui.clip_rect().intersect(rect.expand(4.0)));
            let whites = white_keys(rect, self.first_note);
            let blacks = black_keys(rect, self.first_note);
            let white_width = rect.width() / WHITE_KEYS as f32;

            // White key gradient, clipped per key so the ramp stays continuous.
            for (note, key) in whites {
                let clip = painter.with_clip_rect(key.intersect(painter.clip_rect()));
                paint::horizontal_gradient(
                    &clip,
                    rect,
                    &[
                        (0.0, palette::KEYBOARD_GRADIENT[0]),
                        (0.33, palette::KEYBOARD_GRADIENT[1]),
                        (0.66, palette::KEYBOARD_GRADIENT[2]),
                        (1.0, palette::KEYBOARD_GRADIENT[3]),
                    ],
                );
                // Vertical shade: light top, dark bottom.
                paint::vertical_gradient(
                    &clip,
                    key,
                    &[
                        (0.0, with_alpha(egui::Color32::WHITE, 46)),
                        (0.45, with_alpha(egui::Color32::WHITE, 0)),
                        (1.0, with_alpha(palette::INK, 72)),
                    ],
                );
                let is_active = (self.active)(note) || state.tracker.current() == Some(note);
                if is_active {
                    let local = key_color(rect, key.center().x);
                    painter.rect_filled(key, 0, with_alpha(palette::MIST, 52));
                    paint::glow_round_rect(&painter, key, 2, local, 80, 2);
                    painter.rect_filled(
                        Rect::from_min_size(key.min, vec2(key.width(), 4.0)),
                        egui::CornerRadius {
                            nw: 2,
                            ne: 2,
                            sw: 0,
                            se: 0,
                        },
                        local,
                    );
                    painter.line_segment(
                        [
                            pos2(key.left() + 2.0, key.top() + 6.0),
                            pos2(key.right() - 2.0, key.top() + 6.0),
                        ],
                        Stroke::new(1.0, with_alpha(egui::Color32::WHITE, 150)),
                    );
                } else if hover_note == Some(note) {
                    painter.rect_filled(key, 0, with_alpha(palette::MIST, 26));
                }
                painter.line_segment(
                    [key.left_top(), key.left_bottom()],
                    Stroke::new(1.0, with_alpha(palette::INK, 120)),
                );
            }

            // Octave labels sit on the glass of C3 and C4.
            for octave in 0..OCTAVES {
                let index = octave * 7;
                let (note, key) = whites[index];
                let octave = note / 12 - 1;
                painter.text(
                    pos2(key.left() + white_width * 0.12, key.bottom() - 4.0),
                    Align2::LEFT_BOTTOM,
                    format_args!("C{octave}"),
                    font_data(6.5),
                    with_alpha(palette::INK, 190),
                );
            }

            // Black keys on top, so the hit test and the drawing agree.
            for (note, key) in blacks {
                paint::vertical_gradient(
                    &painter,
                    key,
                    &[
                        (0.0, egui::Color32::from_rgb(0x1B, 0x0F, 0x2B)),
                        (1.0, palette::INK),
                    ],
                );
                let is_active = (self.active)(note) || state.tracker.current() == Some(note);
                if is_active {
                    painter.rect_filled(key, 2, with_alpha(palette::VIOLET, 170));
                    paint::glow_round_rect(&painter, key, 2, palette::PINK, 90, 2);
                    painter.rect_filled(
                        Rect::from_min_size(key.min, vec2(key.width(), 3.0)),
                        egui::CornerRadius {
                            nw: 2,
                            ne: 2,
                            sw: 0,
                            se: 0,
                        },
                        palette::PINK,
                    );
                } else if hover_note == Some(note) {
                    painter.rect_filled(key, 2, with_alpha(palette::VIOLET, 90));
                }
                painter.line_segment(
                    [key.left_top(), key.right_top()],
                    Stroke::new(1.0, with_alpha(palette::VIOLET, 115)),
                );
                painter.rect_stroke(
                    key,
                    2,
                    Stroke::new(1.0, with_alpha(palette::INK, 220)),
                    egui::StrokeKind::Inside,
                );
            }

            if !enabled {
                painter.rect_filled(rect, 0, with_alpha(palette::BG, 120));
            }

            if response.has_focus() {
                paint::focus_ring(&painter, rect, 2);
            }
        }

        response.widget_info(|| WidgetInfo::labeled(Role::Group, enabled, "Piano keyboard"));
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        response
    }
}

fn key_color(rect: Rect, x: f32) -> egui::Color32 {
    let t = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    paint::sample_stops(
        &[
            (0.0, palette::KEYBOARD_GRADIENT[0]),
            (0.33, palette::KEYBOARD_GRADIENT[1]),
            (0.66, palette::KEYBOARD_GRADIENT[2]),
            (1.0, palette::KEYBOARD_GRADIENT[3]),
        ],
        t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyboard() -> Rect {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(952.0, 88.0))
    }

    #[test]
    fn layout_has_two_octaves_and_the_right_notes() {
        let whites = white_keys(keyboard(), 48);
        let blacks = black_keys(keyboard(), 48);
        assert_eq!(whites.len(), 14);
        assert_eq!(blacks.len(), 10);
        assert_eq!(whites[0].0, 48); // C3
        assert_eq!(whites[7].0, 60); // C4
        assert_eq!(whites[13].0, 71); // B4
        assert_eq!(blacks[0].0, 49); // C#3
        assert_eq!(blacks[4].0, 58); // A#3
        assert_eq!(blacks[9].0, 70); // A#4
    }

    #[test]
    fn black_keys_are_centered_on_boundaries_and_narrower() {
        let rect = keyboard();
        let whites = white_keys(rect, 48);
        let blacks = black_keys(rect, 48);
        let boundary = whites[1].1.left();
        assert!((blacks[0].1.center().x - boundary).abs() < 1e-4);
        assert!(blacks[0].1.width() < whites[0].1.width());
        assert!((blacks[0].1.height() - rect.height() * 0.62).abs() < 1e-4);
    }

    #[test]
    fn black_keys_win_the_hit_test() {
        let rect = keyboard();
        let blacks = black_keys(rect, 48);
        let black = blacks[0].1;
        assert_eq!(
            hit_test(rect, 48, black.center()),
            Some(49),
            "black key must win over the white key below it"
        );
        let whites = white_keys(rect, 48);
        let white = whites[0].1;
        let point = pos2(white.left() + 3.0, white.bottom() - 3.0);
        assert_eq!(hit_test(rect, 48, point), Some(48));
        assert_eq!(hit_test(rect, 48, pos2(-5.0, 10.0)), None);
    }

    #[test]
    fn tracker_emits_one_attack_and_one_release() {
        let mut tracker = NoteTracker::default();
        assert_eq!(
            tracker.pointer(Some(60)),
            NoteChange {
                off: None,
                on: Some(60)
            }
        );
        assert_eq!(tracker.pointer(Some(60)), NoteChange::default());
        assert_eq!(
            tracker.pointer(Some(62)),
            NoteChange {
                off: Some(60),
                on: Some(62)
            }
        );
        assert_eq!(
            tracker.pointer(None),
            NoteChange {
                off: Some(62),
                on: None
            }
        );
        assert_eq!(tracker.release(), None);
    }

    #[test]
    fn active_key_uses_the_local_gradient_color() {
        let rect = keyboard();
        let left = key_color(rect, rect.left());
        let right = key_color(rect, rect.right());
        assert_ne!(left, right);
    }
}
