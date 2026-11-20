use egui::{
    Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use klyntone_core::{ClipId, MidiNote, MidiNoteId, TrackId};

use crate::theme::{ACCENT, ACCENT_WARM, BG_DARKEST, BG_PANEL, GRID, GRID_FAINT, TEXT_DIM};

const KEYBOARD_WIDTH: f32 = 56.0;
const RULER_HEIGHT: f32 = 24.0;
const EDGE_GRAB: f32 = 7.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragKind {
    Move,
    Resize,
}

#[derive(Debug, Clone, Copy)]
struct NoteDrag {
    id: MidiNoteId,
    kind: DragKind,
    pointer_start: egui::Pos2,
    original_start: f64,
    original_duration: f64,
    original_pitch: u8,
}

pub struct PianoRoll {
    pub open: bool,
    pub title: String,
    track_id: Option<TrackId>,
    clip_id: Option<ClipId>,
    notes: Vec<MidiNote>,
    undo: Vec<Vec<MidiNote>>,
    redo: Vec<Vec<MidiNote>>,
    sample_rate: u32,
    bpm: f64,
    duration_beats: f64,
    pixels_per_beat: f32,
    pixels_per_semitone: f32,
    scroll_beat: f64,
    scroll_pitch: f32,
    selected: Option<MidiNoteId>,
    drag: Option<NoteDrag>,
    pending_apply: bool,
    pending_cancel: bool,
    pending_dock: bool,
    window_size: Option<egui::Vec2>,
    window_pos: Option<egui::Pos2>,
    default_duration: f64,
    snap: f64,
    status: String,
}

impl Default for PianoRoll {
    fn default() -> Self {
        Self {
            open: false,
            title: String::new(),
            track_id: None,
            clip_id: None,
            notes: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            sample_rate: 48_000,
            bpm: 120.0,
            duration_beats: 16.0,
            pixels_per_beat: 64.0,
            pixels_per_semitone: 14.0,
            scroll_beat: 0.0,
            scroll_pitch: 36.0,
            selected: None,
            drag: None,
            pending_apply: false,
            pending_cancel: false,
            pending_dock: false,
            window_size: None,
            window_pos: None,
            default_duration: 1.0,
            snap: 0.25,
            status: "Click para añadir una nota · arrastrá para mover · borde derecho para durar"
                .to_string(),
        }
    }
}

impl PianoRoll {
    pub fn open(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        title: impl Into<String>,
        notes: Vec<MidiNote>,
        sample_rate: u32,
        bpm: f64,
        clip_duration_samples: i64,
    ) {
        self.open = true;
        self.title = title.into();
        self.track_id = Some(track_id);
        self.clip_id = Some(clip_id);
        self.notes = notes;
        self.undo.clear();
        self.redo.clear();
        self.sample_rate = sample_rate.max(1);
        self.bpm = bpm.max(1.0);
        let samples_per_beat = 60.0 / self.bpm * self.sample_rate as f64;
        self.duration_beats = (clip_duration_samples as f64 / samples_per_beat).max(4.0);
        self.selected = None;
        self.drag = None;
        self.pending_apply = false;
        self.pending_cancel = false;
        self.pending_dock = false;
        self.scroll_beat = 0.0;
        self.scroll_pitch = 36.0;
        self.status =
            "Click para añadir · arrastrá para mover · borde derecho para durar".to_string();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.track_id = None;
        self.clip_id = None;
        self.notes.clear();
        self.undo.clear();
        self.redo.clear();
    }

    pub fn notes(&self) -> &[MidiNote] {
        &self.notes
    }

    pub fn target(&self) -> Option<(TrackId, ClipId)> {
        Some((self.track_id?, self.clip_id?))
    }

    pub fn take_apply(&mut self) -> bool {
        let value = self.pending_apply;
        self.pending_apply = false;
        value
    }

    pub fn take_cancel(&mut self) -> bool {
        let value = self.pending_cancel;
        self.pending_cancel = false;
        value
    }

    pub fn take_dock_request(&mut self) -> bool {
        let value = self.pending_dock;
        self.pending_dock = false;
        value
    }

    /// Restores the floating-window geometry from settings.
    pub fn set_window_geometry(&mut self, size: egui::Vec2, pos: Option<egui::Pos2>) {
        self.window_size = Some(size);
        self.window_pos = pos;
    }

    /// Latest floating-window geometry, updated while the window is visible.
    pub fn window_geometry(&self) -> Option<(egui::Vec2, Option<egui::Pos2>)> {
        self.window_size.map(|size| (size, self.window_pos))
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        self.show_window(ctx);
    }

    /// Floating window wrapper. The docked editor uses [`Self::show_contents`].
    pub fn show_window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        let title = self.title();
        let size = self.window_size.unwrap_or(vec2(980.0, 620.0));
        let mut window = egui::Window::new(title)
            .open(&mut open)
            .default_size(size)
            .min_size(vec2(700.0, 420.0))
            .max_size(vec2(1600.0, 1200.0))
            .resizable(true);
        if let Some(position) = self.window_pos {
            window = window.default_pos(position);
        }
        let response = window.show(ctx, |ui| {
            self.show_contents(ui, false);
        });
        if let Some(response) = response {
            self.window_size = Some(response.response.rect.size());
            self.window_pos = Some(response.response.rect.min);
        }
        if !open {
            self.pending_cancel = true;
        }
        self.open = true;
    }

    /// Renders the editor inside an existing dock panel.
    pub fn show_docked(&mut self, ui: &mut Ui) {
        if !self.open {
            return;
        }
        // The panel stores the content's minimum size as its new height.  Without
        // this, a grid that reads `available_height()` makes the panel shrink and
        // grow on alternate frames (especially while the pointer moves).
        ui.set_min_size(ui.available_size());
        self.show_contents(ui, true);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn title(&self) -> String {
        if self.title.is_empty() {
            "Piano roll".to_string()
        } else {
            format!("Piano roll · {}", self.title)
        }
    }

    fn show_contents(&mut self, ui: &mut Ui, docked: bool) {
        self.show_toolbar(ui, docked);
        ui.separator();
        self.show_grid(ui, docked);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.status).small().color(TEXT_DIM));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} notas · {} BPM · {:.2} beats",
                        self.notes.len(),
                        self.bpm,
                        self.duration_beats
                    ))
                    .small()
                    .color(TEXT_DIM),
                );
            });
        });
    }

    fn show_toolbar(&mut self, ui: &mut Ui, docked: bool) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Aplicar").clicked() {
                self.pending_apply = true;
            }
            if ui.button("Cancelar").clicked() {
                self.pending_cancel = true;
            }
            ui.separator();
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("Deshacer"))
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("Rehacer"))
                .clicked()
            {
                self.redo();
            }
            if !docked && ui.button("Dock inferior").clicked() {
                self.pending_dock = true;
            }
            ui.separator();
            ui.label("Duración");
            ui.add(
                egui::DragValue::new(&mut self.default_duration)
                    .speed(0.05)
                    .range(0.25..=16.0)
                    .suffix(" beats"),
            );
            ui.label("Snap");
            egui::ComboBox::from_id_salt("piano_snap")
                .selected_text(format!("1/{}", (4.0 / self.snap).round() as i32))
                .show_ui(ui, |ui| {
                    for snap in [1.0, 0.5, 0.25, 0.125] {
                        ui.selectable_value(
                            &mut self.snap,
                            snap,
                            format!("1/{}", (4.0 / snap).round() as i32),
                        );
                    }
                });
            if ui.button("Duplicar").clicked() {
                self.duplicate_selected();
            }
            if ui.button("Eliminar").clicked() {
                self.delete_selected();
            }
            if ui
                .button("Cuantizar")
                .on_hover_text("Ajustar inicio y duración a la grilla Snap")
                .clicked()
            {
                self.quantize_selected();
            }
        });
    }

    fn quantize_selected(&mut self) {
        let grid = self.snap.max(0.01);
        self.push_undo();
        let selected = self.selected;
        let mut changed = 0usize;
        for note in &mut self.notes {
            if selected.is_some() && selected != Some(note.id) {
                continue;
            }
            note.start_beats = ((note.start_beats / grid).round() * grid).max(0.0);
            note.duration_beats = (note.duration_beats / grid).round().max(1.0) * grid;
            changed += 1;
        }
        if changed == 0 {
            self.undo.pop();
            self.status = "No hay notas para cuantizar".to_string();
        } else {
            self.status = format!("{changed} nota(s) cuantizada(s) a {grid} beats");
        }
    }

    fn show_grid(&mut self, ui: &mut Ui, docked: bool) {
        let height = grid_height(ui.available_height(), docked);
        let (response, painter) =
            ui.allocate_painter(vec2(ui.available_width(), height), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, CornerRadius::same(4), BG_DARKEST);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, GRID),
            StrokeKind::Inside,
        );
        let keyboard = Rect::from_min_max(
            pos2(rect.left(), rect.top() + RULER_HEIGHT),
            pos2(rect.left() + KEYBOARD_WIDTH, rect.bottom()),
        );
        let ruler = Rect::from_min_max(
            pos2(keyboard.right(), rect.top()),
            pos2(rect.right(), rect.top() + RULER_HEIGHT),
        );
        let grid = Rect::from_min_max(pos2(keyboard.right(), ruler.bottom()), rect.max);
        if grid.width() < 30.0 || grid.height() < 30.0 {
            return;
        }

        let ppb = self.pixels_per_beat.max(4.0);
        let pps = self.pixels_per_semitone.max(4.0);
        let visible_beats = grid.width() as f64 / ppb as f64;
        let visible_semitones = grid.height() / pps;

        if response.hovered() {
            let (scroll, modifiers) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
            if scroll == egui::Vec2::ZERO {
                // Hovering alone must never mutate the view or request a new
                // layout pass.
            } else if modifiers.ctrl || modifiers.command {
                if let Some(pointer) = response.hover_pos() {
                    let anchor = self.scroll_beat + ((pointer.x - grid.left()) / ppb) as f64;
                    let factor = (scroll.y * 0.0025).exp();
                    self.pixels_per_beat = (ppb * factor).clamp(16.0, 400.0);
                    let new_ppb = self.pixels_per_beat;
                    self.scroll_beat =
                        (anchor - ((pointer.x - grid.left()) / new_ppb) as f64).max(0.0);
                }
            } else if modifiers.shift {
                self.scroll_pitch =
                    (self.scroll_pitch + scroll.y / pps).clamp(0.0, 127.0 - visible_semitones);
            } else {
                self.scroll_beat = (self.scroll_beat - scroll.x as f64 / ppb as f64).max(0.0);
                self.scroll_pitch =
                    (self.scroll_pitch + scroll.y / pps).clamp(0.0, 127.0 - visible_semitones);
            }
        }
        self.scroll_beat = self
            .scroll_beat
            .clamp(0.0, (self.duration_beats - visible_beats).max(0.0));

        let scroll_beat = self.scroll_beat;
        let scroll_pitch = self.scroll_pitch;
        let beat_to_x =
            move |beat: f64| -> f32 { grid.left() + ((beat - scroll_beat) * ppb as f64) as f32 };
        let x_to_beat = move |x: f32| -> f64 { scroll_beat + ((x - grid.left()) / ppb) as f64 };
        let pitch_to_y =
            move |pitch: f32| -> f32 { grid.bottom() - ((pitch - scroll_pitch + 0.5) * pps) };
        let y_to_pitch = move |y: f32| -> f32 { scroll_pitch + (grid.bottom() - y) / pps - 0.5 };

        // Ruler.
        painter.rect_filled(ruler, CornerRadius::ZERO, BG_PANEL);
        let first_beat = self.scroll_beat.floor() as i64;
        let last_beat = (self.scroll_beat + visible_beats).ceil() as i64;
        for beat in first_beat..=last_beat {
            let x = beat_to_x(beat as f64);
            if x < grid.left() || x > grid.right() {
                continue;
            }
            let is_bar = beat % 4 == 0;
            painter.line_segment(
                [pos2(x, ruler.top()), pos2(x, ruler.bottom())],
                Stroke::new(1.0, if is_bar { TEXT_DIM } else { GRID }),
            );
            painter.line_segment(
                [pos2(x, grid.top()), pos2(x, grid.bottom())],
                Stroke::new(1.0, if is_bar { GRID } else { GRID_FAINT }),
            );
            if is_bar || ppb >= 80.0 {
                painter.text(
                    pos2(x + 3.0, ruler.top() + 3.0),
                    Align2::LEFT_TOP,
                    format!("{}", beat / 4 + 1),
                    FontId::monospace(10.0),
                    TEXT_DIM,
                );
            }
        }

        // Keyboard and horizontal pitch lines.
        let first_pitch = self.scroll_pitch.floor() as i32;
        let last_pitch = (self.scroll_pitch + visible_semitones).ceil() as i32;
        for pitch in first_pitch..=last_pitch {
            if !(0..=127).contains(&pitch) {
                continue;
            }
            let y = pitch_to_y(pitch as f32);
            if y < grid.top() - pps || y > grid.bottom() + pps {
                continue;
            }
            let is_black = matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let key_rect = Rect::from_min_max(
                pos2(keyboard.left(), y - pps * 0.5),
                pos2(keyboard.right(), y + pps * 0.5),
            );
            painter.rect_filled(
                key_rect,
                CornerRadius::ZERO,
                if is_black {
                    Color32::from_rgb(28, 31, 37)
                } else {
                    Color32::from_rgb(205, 208, 214)
                },
            );
            painter.line_segment(
                [pos2(grid.left(), y), pos2(grid.right(), y)],
                Stroke::new(1.0, GRID_FAINT),
            );
            if pitch % 12 == 0 {
                painter.text(
                    pos2(keyboard.left() + 4.0, y),
                    Align2::LEFT_CENTER,
                    format!("C{}", pitch / 12 - 1),
                    FontId::monospace(10.0),
                    Color32::from_rgb(40, 44, 52),
                );
            }
        }

        // Notes.
        for note in &self.notes {
            let x0 = beat_to_x(note.start_beats);
            let x1 = beat_to_x(note.end_beats());
            let y = pitch_to_y(note.pitch as f32);
            let note_rect = Rect::from_min_max(
                pos2(x0, y - pps * 0.42),
                pos2(x1.max(x0 + 3.0), y + pps * 0.42),
            )
            .intersect(grid);
            if !note_rect.is_positive() {
                continue;
            }
            let selected = self.selected == Some(note.id);
            let color = if selected {
                ACCENT
            } else {
                ACCENT_WARM.gamma_multiply(0.85)
            };
            painter.rect_filled(note_rect, CornerRadius::same(2), color);
            painter.rect_stroke(
                note_rect,
                CornerRadius::same(2),
                Stroke::new(
                    1.0,
                    if selected {
                        Color32::WHITE
                    } else {
                        Color32::from_black_alpha(100)
                    },
                ),
                StrokeKind::Inside,
            );
        }
        painter.line_segment(
            [
                pos2(grid.left(), grid.top()),
                pos2(grid.left(), grid.bottom()),
            ],
            Stroke::new(1.0, GRID),
        );

        // Interactions.
        if response.clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if grid.contains(pointer) {
                    if let Some(note) = self.note_at(pointer, grid, ppb, pps) {
                        self.selected = Some(note);
                    } else {
                        self.add_note(pointer, grid, ppb, pps);
                    }
                }
            }
        }
        if response.secondary_clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if grid.contains(pointer)
                    && let Some(note) = self.note_at(pointer, grid, ppb, pps)
                {
                    self.push_undo();
                    self.notes.retain(|candidate| candidate.id != note);
                    self.selected = None;
                    self.status = "Nota eliminada".to_string();
                }
            }
        }
        if response.drag_started() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if grid.contains(pointer) {
                    if let Some(id) = self.note_at(pointer, grid, ppb, pps) {
                        let note = self.notes.iter().find(|note| note.id == id).map(|note| {
                            (
                                beat_to_x(note.end_beats()),
                                note.start_beats,
                                note.duration_beats,
                                note.pitch,
                            )
                        });
                        if let Some((x1, original_start, original_duration, original_pitch)) = note
                        {
                            let kind = if (pointer.x - x1).abs() <= EDGE_GRAB {
                                DragKind::Resize
                            } else {
                                DragKind::Move
                            };
                            self.selected = Some(id);
                            self.push_undo();
                            self.drag = Some(NoteDrag {
                                id,
                                kind,
                                pointer_start: pointer,
                                original_start,
                                original_duration,
                                original_pitch,
                            });
                        }
                    }
                }
            }
        }
        if response.dragged()
            && let Some(drag) = self.drag
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let delta_beats = ((pointer.x - drag.pointer_start.x) / ppb) as f64;
            let delta_pitch = ((drag.pointer_start.y - pointer.y) / pps).round() as i32;
            if let Some(note) = self.notes.iter_mut().find(|note| note.id == drag.id) {
                if drag.kind == DragKind::Move {
                    note.start_beats =
                        snap_to((drag.original_start + delta_beats).max(0.0), self.snap)
                            .min((self.duration_beats - note.duration_beats).max(0.0));
                    note.pitch = (drag.original_pitch as i32 + delta_pitch).clamp(0, 127) as u8;
                } else {
                    note.duration_beats = snap_to(
                        (drag.original_duration + delta_beats).max(self.snap),
                        self.snap,
                    )
                    .min((self.duration_beats - note.start_beats).max(self.snap));
                }
            }
        }
        if response.drag_stopped() {
            self.drag = None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            self.delete_selected();
        }

        // Hover info.
        if let Some(pointer) = response.hover_pos()
            && grid.contains(pointer)
        {
            let beat = x_to_beat(pointer.x);
            let pitch = y_to_pitch(pointer.y).round() as i32;
            painter.text(
                pos2(rect.right() - 8.0, ruler.top() + 3.0),
                Align2::RIGHT_TOP,
                format!("{:.2} beats · nota {}", beat, pitch),
                FontId::monospace(10.0),
                TEXT_DIM,
            );
        }
        let _ = (ruler, keyboard);
    }

    fn note_at(&self, pointer: egui::Pos2, grid: Rect, ppb: f32, pps: f32) -> Option<MidiNoteId> {
        for note in self.notes.iter().rev() {
            let x0 = grid.left() + ((note.start_beats - self.scroll_beat) * ppb as f64) as f32;
            let x1 = grid.left() + ((note.end_beats() - self.scroll_beat) * ppb as f64) as f32;
            let y = grid.bottom() - ((note.pitch as f32 - self.scroll_pitch + 0.5) * pps);
            let rect = Rect::from_min_max(
                pos2(x0, y - pps * 0.45),
                pos2(x1.max(x0 + 3.0), y + pps * 0.45),
            );
            if rect.contains(pointer) {
                return Some(note.id);
            }
        }
        None
    }

    fn add_note(&mut self, pointer: egui::Pos2, grid: Rect, ppb: f32, pps: f32) {
        let beat = snap_to(
            ((pointer.x - grid.left()) / ppb) as f64 + self.scroll_beat,
            self.snap,
        )
        .max(0.0);
        if beat >= self.duration_beats {
            return;
        }
        let pitch = (self.scroll_pitch + (grid.bottom() - pointer.y) / pps - 0.5)
            .round()
            .clamp(0.0, 127.0) as u8;
        let duration = self
            .default_duration
            .clamp(self.snap, (self.duration_beats - beat).max(self.snap));
        self.push_undo();
        let note = MidiNote::new(pitch, 100, beat, duration);
        self.selected = Some(note.id);
        self.status = format!("Nota {} en beat {:.2}", pitch, beat);
        self.notes.push(note);
    }

    fn duplicate_selected(&mut self) {
        let Some(selected) = self.selected else {
            return;
        };
        let Some(note) = self.notes.iter().find(|note| note.id == selected).cloned() else {
            return;
        };
        self.push_undo();
        let mut copy = note;
        copy.id = MidiNoteId::new();
        copy.start_beats += copy.duration_beats;
        if copy.start_beats + copy.duration_beats <= self.duration_beats {
            self.selected = Some(copy.id);
            self.notes.push(copy);
            self.status = "Nota duplicada".to_string();
        } else {
            self.undo.pop();
        }
    }

    fn delete_selected(&mut self) {
        let Some(selected) = self.selected else {
            return;
        };
        self.push_undo();
        self.notes.retain(|note| note.id != selected);
        self.selected = None;
        self.status = "Nota eliminada".to_string();
    }

    fn push_undo(&mut self) {
        self.undo.push(self.notes.clone());
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.notes, previous));
            self.selected = None;
            self.status = "Deshecho".to_string();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.notes, next));
            self.selected = None;
            self.status = "Rehecho".to_string();
        }
    }
}

fn snap_to(value: f64, snap: f64) -> f64 {
    if snap <= 0.0 {
        return value;
    }
    (value / snap).round() * snap
}

fn grid_height(available_height: f32, docked: bool) -> f32 {
    const FOOTER: f32 = 34.0;
    let available = if available_height.is_finite() {
        available_height.max(140.0)
    } else if docked {
        320.0
    } else {
        620.0
    };
    if docked {
        (available - FOOTER).max(110.0)
    } else {
        // The floating window grows to fit its content (egui `Resize` uses
        // `max(content_size)`), so this height must not follow the screen or
        // the window itself. A stable cap prevents the hover/drag growth loop.
        (available - FOOTER).clamp(260.0, 520.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_works() {
        assert!((snap_to(1.13, 0.25) - 1.25).abs() < 1e-9);
        assert!((snap_to(1.10, 0.25) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn note_timing() {
        let note = MidiNote::new(60, 100, 1.0, 0.5);
        assert!((note.end_beats() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn floating_grid_height_stays_bounded() {
        let first = grid_height(620.0, false);
        let second = grid_height(621.0, false);
        assert!((first - second).abs() <= 1.0);
        assert_eq!(grid_height(f32::INFINITY, false), 520.0);
        assert_eq!(grid_height(f32::INFINITY, true), 286.0);
        assert_eq!(grid_height(50.0, true), 110.0);
        assert!(grid_height(3000.0, false) <= 520.0);
    }

    #[test]
    fn docked_panel_height_stays_stable_while_hovering() {
        use egui::{Context, Event, Pos2, RawInput, Rect, Vec2};

        let ctx = Context::default();
        let mut roll = PianoRoll::default();
        roll.open(
            TrackId::new(),
            ClipId::new(),
            "Test",
            Vec::new(),
            48_000,
            120.0,
            96_000,
        );
        let mut sizes = Vec::new();
        for index in 0..80 {
            let y = 500.0 + (index as f32 * 7.0) % 280.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0))),
                events: vec![Event::PointerMoved(Pos2::new(640.0, y))],
                ..Default::default()
            };
            let mut height = 0.0;
            let output = ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| {
                    let response = egui::Panel::bottom("piano_dock_test")
                        .resizable(true)
                        .default_size(360.0)
                        .min_size(160.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Video");
                                ui.label("Piano roll");
                            });
                            ui.separator();
                            roll.show_docked(ui);
                        });
                    height = response.response.rect.height();
                });
            });
            output.drop_without_applying_deltas();
            sizes.push(height);
        }
        assert!(!sizes.is_empty());
        let min = sizes.iter().copied().fold(f32::INFINITY, f32::min);
        let max = sizes.iter().copied().fold(0.0, f32::max);
        assert!(
            (max - min).abs() <= 1.5,
            "docked panel height changed while hovering: min={min} max={max}"
        );
    }
}
