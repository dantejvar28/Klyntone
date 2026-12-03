//! Horizontal ribbon controller with a fadable, velocity-aware trail.

use egui::{Align2, CursorIcon, Id, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

use crate::paint;
use crate::theme::{Accent, ValueText, accent, font_data, palette, radius, sizes, with_alpha};

#[derive(Clone, Copy)]
struct RibbonState {
    origin: f32,
    last_value: f32,
    last_time: f64,
    velocity: f32,
    released_at: f64,
    active: bool,
}

impl Default for RibbonState {
    fn default() -> Self {
        Self {
            origin: 0.5,
            last_value: 0.5,
            last_time: 0.0,
            velocity: 0.0,
            released_at: -10.0,
            active: false,
        }
    }
}

/// Ribbon from -1 to +1 (pitch ±12 st in NOCTYRA).
pub struct Ribbon<'a> {
    id: Id,
    value: &'a dyn Fn() -> f32,
    on_change: &'a mut dyn FnMut(f32),
    width: Option<f32>,
    semitones: f32,
    accent: Accent,
}

impl<'a> Ribbon<'a> {
    /// Creates a ribbon whose value is normalized to `-1..=1`.
    pub fn new(
        id_source: impl std::hash::Hash + std::fmt::Debug,
        value: &'a dyn Fn() -> f32,
        on_change: &'a mut dyn FnMut(f32),
    ) -> Self {
        Self {
            id: Id::unique(id_source),
            value,
            on_change,
            width: None,
            semitones: 12.0,
            accent: accent::CYAN,
        }
    }

    /// Fixed width. Defaults to the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Semitone span shown in the readout (±12 by default).
    pub fn semitones(mut self, semitones: f32) -> Self {
        self.semitones = semitones.max(1.0);
        self
    }

    /// Trail accent.
    pub fn accent(mut self, accent: Accent) -> Self {
        self.accent = accent;
        self
    }

    /// Paints the ribbon. The trail fades out over 300 ms after release.
    pub fn show(self, ui: &mut Ui) -> Response {
        let enabled = ui.is_enabled();
        let width = self
            .width
            .unwrap_or_else(|| ui.available_width().max(200.0));
        let height = sizes::RIBBON_H;
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);

        let track = Rect::from_min_max(
            pos2(rect.left() + 12.0, rect.center().y - 4.0),
            pos2(rect.right() - 12.0, rect.center().y + 4.0),
        );

        let now = ui.input(|input| input.time);
        let mut state = ui
            .data(|data| data.get_temp::<RibbonState>(self.id))
            .unwrap_or_default();
        let current = (self.value)().clamp(-1.0, 1.0);
        let mut next = current;

        if enabled {
            if response.double_clicked() {
                next = 0.0;
                state.active = false;
                state.released_at = now;
            } else {
                if response.drag_started() || (response.clicked() && !response.dragged()) {
                    state.origin = value_to_t(current);
                    state.active = true;
                }
                if (response.dragged() || response.clicked())
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    next = x_to_value(track, pointer.x);
                }
                if response.drag_stopped() || (response.clicked() && !response.dragged()) {
                    state.active = false;
                    state.released_at = now;
                }
            }

            if response.has_focus() {
                let fine = ui.input(|input| input.modifiers.shift);
                let step = if fine { 0.01 } else { 0.1 };
                let keyboard = ui.input(|input| {
                    let mut delta = 0.0;
                    if input.key_pressed(egui::Key::ArrowRight) {
                        delta += step;
                    }
                    if input.key_pressed(egui::Key::ArrowLeft) {
                        delta -= step;
                    }
                    if input.key_pressed(egui::Key::Home) {
                        delta = -next;
                    }
                    delta
                });
                if keyboard.abs() > f32::EPSILON {
                    next = (next + keyboard).clamp(-1.0, 1.0);
                }
            }
        }

        if (next - current).abs() > f32::EPSILON {
            (self.on_change)(next);
        }

        if ui.is_rect_visible(rect) {
            let painter = ui
                .painter()
                .with_clip_rect(ui.clip_rect().intersect(rect.expand(10.0)));
            let hover = if enabled {
                ui.ctx()
                    .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12)
            } else {
                0.0
            };

            // Track and ticks.
            painter.rect_filled(track, radius::PILL, palette::WELL);
            painter.rect_stroke(
                track,
                radius::PILL,
                Stroke::new(1.0, palette::LINE),
                egui::StrokeKind::Inside,
            );
            for index in 0..=8 {
                let x = track.left() + track.width() * index as f32 / 8.0;
                let center_tick = index == 4;
                painter.line_segment(
                    [
                        pos2(x, track.top() - if center_tick { 5.0 } else { 3.0 }),
                        pos2(x, track.bottom() + if center_tick { 5.0 } else { 3.0 }),
                    ],
                    Stroke::new(
                        1.0,
                        if center_tick {
                            with_alpha(palette::PINK, 150)
                        } else {
                            with_alpha(palette::LINE_BRIGHT, 130)
                        },
                    ),
                );
            }

            // Static low-alpha fill from the left, like the mockup.
            let handle_x = value_to_x(track, next);
            if handle_x > track.left() + 0.5 {
                let static_stops = [
                    (0.0, with_alpha(palette::CYAN_DARK, 90)),
                    (0.55, with_alpha(palette::CYAN, 90)),
                    (1.0, with_alpha(palette::PINK, 90)),
                ];
                paint::clipped_horizontal_gradient(&painter, track, handle_x, &static_stops);
            }

            // Drag trail: origin → handle, fading in 300 ms.
            let fade = if state.active {
                1.0
            } else {
                (1.0 - (now - state.released_at) as f32 / 0.3).clamp(0.0, 1.0)
            };
            let origin_x = value_to_x(track, state.origin);
            if fade > 0.001 && (origin_x - handle_x).abs() > 1.0 {
                let trail = trail_rect(track, origin_x, handle_x);
                let boost = (state.velocity / 4.0).clamp(0.0, 1.0);
                let alpha = ((0.25 + 0.55 * boost) * fade * 255.0) as u8;
                painter.rect_filled(
                    trail.expand(1.5),
                    radius::PILL,
                    with_alpha(self.accent.base, (alpha as f32 * 0.22) as u8),
                );
                let mut stops = [
                    (0.0, with_alpha(palette::CYAN, alpha)),
                    (0.6, with_alpha(palette::PINK, alpha)),
                    (1.0, with_alpha(palette::MIST, alpha)),
                ];
                if origin_x > handle_x {
                    stops.reverse();
                }
                paint::horizontal_gradient(&painter, trail, &stops);
            }

            // Handle.
            let handle = Rect::from_center_size(
                pos2(handle_x, rect.center().y),
                vec2(12.0 + hover * 1.0, height - 2.0),
            );
            if enabled && (response.hovered() || response.dragged() || response.has_focus()) {
                paint::glow_round_rect(
                    &painter,
                    handle,
                    radius::CONTROL,
                    self.accent.base,
                    if response.dragged() { 70 } else { 36 },
                    2,
                );
            }
            painter.rect_filled(handle, radius::CONTROL, palette::MIST);
            painter.rect_stroke(
                handle,
                radius::CONTROL,
                Stroke::new(1.0, with_alpha(palette::INK, 150)),
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    pos2(handle.center().x, handle.top() + 6.0),
                    pos2(handle.center().x, handle.bottom() - 6.0),
                ],
                Stroke::new(1.0, with_alpha(palette::INK, 70)),
            );

            // Readout.
            painter.text(
                pos2(
                    (handle.right() + 8.0).min(rect.right() - 2.0),
                    rect.center().y,
                ),
                Align2::LEFT_CENTER,
                ValueText {
                    value: next * self.semitones,
                    decimals: 1,
                    unit: "st",
                    signed: true,
                },
                font_data(8.5),
                if enabled {
                    self.accent.light
                } else {
                    with_alpha(palette::MUTED, 120)
                },
            );

            if response.has_focus() {
                paint::focus_ring(
                    &painter,
                    Rect::from_min_max(
                        pos2(track.left() - 4.0, track.top() - 5.0),
                        pos2(track.right() + 4.0, track.bottom() + 5.0),
                    ),
                    radius::PILL,
                );
            }
        }

        let dt = (now - state.last_time).max(1.0 / 240.0) as f32;
        if state.active && (next - state.last_value).abs() > f32::EPSILON {
            state.velocity = ((next - state.last_value).abs() / dt).min(20.0);
        }
        state.last_value = next;
        state.last_time = now;
        ui.data_mut(|data| data.insert_temp(self.id, state));

        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        response
    }
}

/// Normalized value `-1..1` to an x coordinate in `track`.
pub fn value_to_x(track: Rect, value: f32) -> f32 {
    track.left() + (value.clamp(-1.0, 1.0) * 0.5 + 0.5) * track.width()
}

/// Normalized fraction `0..1` (used for the stored drag origin).
fn value_to_t(value: f32) -> f32 {
    value.clamp(-1.0, 1.0) * 0.5 + 0.5
}

/// x coordinate in `track` to a normalized value `-1..1`.
pub fn x_to_value(track: Rect, x: f32) -> f32 {
    if track.width() <= f32::EPSILON {
        0.0
    } else {
        (((x - track.left()) / track.width()).clamp(0.0, 1.0) * 2.0 - 1.0).clamp(-1.0, 1.0)
    }
}

/// Rect spanning two x coordinates, always with positive width.
pub fn trail_rect(track: Rect, from_x: f32, to_x: f32) -> Rect {
    Rect::from_min_max(
        pos2(from_x.min(to_x), track.top()),
        pos2(from_x.max(to_x), track.bottom()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Rect {
        Rect::from_min_max(pos2(100.0, 20.0), pos2(300.0, 28.0))
    }

    #[test]
    fn ribbon_maps_center_and_extremes() {
        assert!((value_to_x(track(), 0.0) - 200.0).abs() < 1e-5);
        assert!((value_to_x(track(), -1.0) - 100.0).abs() < 1e-5);
        assert!((value_to_x(track(), 1.0) - 300.0).abs() < 1e-5);
        assert!((x_to_value(track(), 200.0)).abs() < 1e-5);
        assert!((x_to_value(track(), -20.0) + 1.0).abs() < 1e-5);
    }

    #[test]
    fn trail_rect_is_always_positive() {
        let a = trail_rect(track(), 220.0, 180.0);
        let b = trail_rect(track(), 180.0, 220.0);
        assert_eq!(a, b);
        assert_eq!(a.width(), 40.0);
    }

    #[test]
    fn t_mapping_is_symmetric() {
        assert!((value_to_t(0.0) - 0.5).abs() < 1e-6);
        assert!((value_to_t(-1.0) - 0.0).abs() < 1e-6);
        assert!((value_to_t(1.0) - 1.0).abs() < 1e-6);
    }
}
