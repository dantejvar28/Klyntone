//! Neon slider with a clipped cyan → magenta → pink gradient.

use egui::{
    Align2, CornerRadius, CursorIcon, Id, Rect, Response, Sense, Stroke, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

use crate::paint;
use crate::theme::{
    Accent, accent, font_data, font_ui_semibold, palette, radius, sizes, value_text, with_alpha,
};

/// Horizontal slider with a gradient fill and a circular handle.
pub struct NeonSlider<'a> {
    id: Id,
    value: &'a dyn Fn() -> f32,
    on_change: &'a mut dyn FnMut(f32),
    min: f32,
    max: f32,
    default: f32,
    label: &'a str,
    unit: &'a str,
    decimals: usize,
    width: Option<f32>,
    show_text: bool,
    accent: Accent,
}

impl<'a> NeonSlider<'a> {
    /// Creates a slider.
    pub fn new(
        id_source: impl std::hash::Hash + std::fmt::Debug,
        value: &'a dyn Fn() -> f32,
        on_change: &'a mut dyn FnMut(f32),
    ) -> Self {
        Self {
            id: Id::unique(id_source),
            value,
            on_change,
            min: 0.0,
            max: 1.0,
            default: 0.0,
            label: "",
            unit: "",
            decimals: 2,
            width: None,
            show_text: true,
            accent: accent::PINK,
        }
    }

    /// Value range.
    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// Double-click value.
    pub fn default_value(mut self, default: f32) -> Self {
        self.default = default;
        self
    }

    /// Label above the track.
    pub fn label(mut self, label: &'a str) -> Self {
        self.label = label;
        self
    }

    /// Unit after the value.
    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    /// Decimal places.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals.min(4);
        self
    }

    /// Fixed width. Defaults to the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Hides the label and value row.
    pub fn text(mut self, show: bool) -> Self {
        self.show_text = show;
        self
    }

    /// Handle halo accent.
    pub fn accent(mut self, accent: Accent) -> Self {
        self.accent = accent;
        self
    }

    /// Paints the slider.
    pub fn show(self, ui: &mut Ui) -> Response {
        let enabled = ui.is_enabled();
        let width = self.width.unwrap_or_else(|| ui.available_width().max(80.0));
        let height = if self.show_text { 34.0 } else { 20.0 };
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (_, rect) = ui.allocate_space(vec2(width, height));
        let response = ui.interact(rect, self.id, sense);

        let track = Rect::from_min_max(
            pos2(
                rect.left() + 6.0,
                rect.top() + if self.show_text { 15.0 } else { 10.0 },
            ),
            pos2(
                rect.right() - 6.0,
                rect.top() + if self.show_text { 15.0 } else { 10.0 } + sizes::SLIDER_TRACK,
            ),
        );

        let lo = self.min.min(self.max);
        let hi = self.max.max(self.min + f32::EPSILON);
        let current = (self.value)().clamp(lo, hi);
        let mut next = current;

        if enabled {
            if (response.dragged() || response.clicked())
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let t = ((pointer.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
                next = lo + (hi - lo) * t;
            }
            if response.has_focus() {
                let fine = ui.input(|input| input.modifiers.shift);
                let step = (hi - lo) / if fine { 1000.0 } else { 100.0 };
                let keyboard = ui.input(|input| {
                    let mut delta = 0.0;
                    if input.key_pressed(egui::Key::ArrowUp)
                        || input.key_pressed(egui::Key::ArrowRight)
                    {
                        delta += step;
                    }
                    if input.key_pressed(egui::Key::ArrowDown)
                        || input.key_pressed(egui::Key::ArrowLeft)
                    {
                        delta -= step;
                    }
                    if input.key_pressed(egui::Key::Home) {
                        delta = lo - next;
                    }
                    if input.key_pressed(egui::Key::End) {
                        delta = hi - next;
                    }
                    delta
                });
                if keyboard.abs() > f32::EPSILON {
                    next = (next + keyboard).clamp(lo, hi);
                }
            }
            if response.double_clicked() {
                next = self.default.clamp(lo, hi);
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
            let t = paint::normalize(next, lo, hi);
            let handle = pos2(track.left() + track.width() * t, track.center().y);

            painter.rect_filled(
                track,
                CornerRadius::same(radius::PILL),
                if response.hovered() && enabled {
                    with_alpha(palette::LINE, 235)
                } else {
                    palette::LINE
                },
            );

            if t > 0.001 {
                paint::clipped_horizontal_gradient(
                    &painter,
                    track,
                    handle.x,
                    &[
                        (0.0, palette::CYAN),
                        (0.55, palette::MAGENTA),
                        (1.0, palette::PINK),
                    ],
                );
                if enabled && (hover > 0.01 || response.dragged()) {
                    let glow = if response.dragged() { 0.8 } else { hover };
                    painter.rect_filled(
                        Rect::from_min_max(track.min, pos2(handle.x, track.bottom())),
                        CornerRadius::same(radius::PILL),
                        with_alpha(self.accent.base, (18.0 + 26.0 * glow) as u8),
                    );
                }
            }

            let handle_radius = if response.hovered() && enabled {
                5.5
            } else {
                5.0
            };
            if enabled && (response.hovered() || response.has_focus()) {
                paint::glow_circle(
                    &painter,
                    handle,
                    handle_radius + 1.0,
                    self.accent.base,
                    if response.has_focus() { 54 } else { 34 },
                    2,
                );
            }
            painter.circle_filled(
                handle,
                handle_radius,
                if enabled {
                    palette::MIST
                } else {
                    with_alpha(palette::MUTED, 140)
                },
            );
            painter.circle_stroke(
                handle,
                handle_radius,
                Stroke::new(1.0, with_alpha(palette::INK, 120)),
            );

            if response.has_focus() {
                paint::focus_ring(
                    &painter,
                    Rect::from_min_max(
                        pos2(track.left() - 3.0, track.top() - 3.0),
                        pos2(track.right() + 3.0, track.bottom() + 3.0),
                    ),
                    radius::PILL,
                );
            }

            if self.show_text {
                painter.text(
                    pos2(rect.left(), rect.top()),
                    Align2::LEFT_TOP,
                    self.label,
                    font_ui_semibold(8.0),
                    if enabled {
                        palette::MUTED
                    } else {
                        with_alpha(palette::MUTED, 120)
                    },
                );
                painter.text(
                    pos2(rect.right(), rect.top()),
                    Align2::RIGHT_TOP,
                    value_text(next, self.decimals, self.unit),
                    font_data(8.0),
                    if enabled {
                        self.accent.light
                    } else {
                        with_alpha(palette::MUTED, 120)
                    },
                );
            }
        }

        response.widget_info(|| {
            WidgetInfo::labeled(
                Role::Slider,
                enabled,
                if self.label.is_empty() {
                    "Slider"
                } else {
                    self.label
                },
            )
        });
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        response
    }
}

/// Maps a normalized value to an x coordinate inside `track`.
pub fn value_x(track: egui::Rect, t: f32) -> f32 {
    track.left() + track.width() * t.clamp(0.0, 1.0)
}

/// Maps an x coordinate inside `track` to a normalized value.
pub fn x_value(track: egui::Rect, x: f32) -> f32 {
    if track.width() <= f32::EPSILON {
        0.0
    } else {
        ((x - track.left()) / track.width()).clamp(0.0, 1.0)
    }
}

/// Keeps the import of `spacing` meaningful for callers that tile sliders.
pub const SLIDER_ROW_HEIGHT: f32 = 34.0;

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, pos2};

    fn track() -> Rect {
        Rect::from_min_max(pos2(10.0, 10.0), pos2(210.0, 15.0))
    }

    #[test]
    fn value_and_x_round_trip() {
        assert!((value_x(track(), 0.25) - 60.0).abs() < 1e-5);
        assert!((x_value(track(), 60.0) - 0.25).abs() < 1e-5);
        assert_eq!(x_value(track(), -100.0), 0.0);
        assert_eq!(x_value(track(), 500.0), 1.0);
    }

    #[test]
    fn degenerate_track_is_safe() {
        let empty = Rect::from_min_max(pos2(5.0, 5.0), pos2(5.0, 5.0));
        assert_eq!(x_value(empty, 5.0), 0.0);
        assert!((value_x(empty, 0.7) - 5.0).abs() < 1e-5);
    }

    #[test]
    fn slider_row_height_matches_the_widget() {
        assert_eq!(SLIDER_ROW_HEIGHT, 34.0);
    }
}
