//! Neon knob with a cyan → violet → magenta arc.
//!
//! The widget is stateless: the caller passes a getter closure and a setter
//! closure, so it works equally well with nice-plug parameters, atomics or
//! plain `f32` state. Value reads happen once per frame and drag updates call
//! the setter only when the value actually changed.

use egui::{
    Align2, CursorIcon, Id, Response, Sense, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::paint;
use crate::theme::{
    Accent, accent, font_data, font_ui_semibold, palette, sizes, spacing, value_text,
};

/// Knob interaction helper, exported for tests and custom painters.
///
/// One vertical pixel moves `1/180` of the range; Shift reduces the speed to
/// 10 %. Dragging up increases the value.
pub fn drag_value(current: f32, delta_y: f32, min: f32, max: f32, fine: bool) -> f32 {
    let range = (max - min).max(f32::EPSILON);
    let speed = range / 180.0;
    let scale = if fine { 0.1 } else { 1.0 };
    (current - delta_y * speed * scale).clamp(min.min(max), max.max(min))
}

/// Standard knob size steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnobSize {
    /// 38 px.
    Small,
    /// 52 px.
    Medium,
    /// 78 px.
    Large,
}

impl KnobSize {
    /// Diameter in points.
    pub const fn diameter(self) -> f32 {
        match self {
            Self::Small => sizes::KNOB_SM,
            Self::Medium => sizes::KNOB_MD,
            Self::Large => sizes::KNOB_LG,
        }
    }
}

/// Rotary control with 11 scale marks, glow and full state handling.
pub struct Knob<'a> {
    id: Id,
    value: &'a dyn Fn() -> f32,
    on_change: &'a mut dyn FnMut(f32),
    min: f32,
    max: f32,
    default: f32,
    label: &'a str,
    unit: &'a str,
    size: f32,
    decimals: usize,
    show_text: bool,
    bipolar: Option<bool>,
    accent: Accent,
}

impl<'a> Knob<'a> {
    /// Creates a knob. `id_source` must be unique inside the editor.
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
            size: sizes::KNOB_MD,
            decimals: 2,
            show_text: true,
            bipolar: None,
            accent: accent::CYAN,
        }
    }

    /// Value range.
    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// Value restored by a double click.
    pub fn default_value(mut self, default: f32) -> Self {
        self.default = default;
        self
    }

    /// Caption under the knob.
    pub fn label(mut self, label: &'a str) -> Self {
        self.label = label;
        self
    }

    /// Unit printed after the numeric value.
    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    /// Diameter in points.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.clamp(24.0, 160.0);
        self
    }

    /// Size preset.
    pub fn knob_size(mut self, size: KnobSize) -> Self {
        self.size = size.diameter();
        self
    }

    /// Decimal places for the readout.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals.min(4);
        self
    }

    /// Hides the label and value (compact strips).
    pub fn text(mut self, show: bool) -> Self {
        self.show_text = show;
        self
    }

    /// Forces the 12 o'clock detent mark. By default it appears when the range
    /// crosses zero.
    pub fn bipolar(mut self, bipolar: bool) -> Self {
        self.bipolar = Some(bipolar);
        self
    }

    /// Accent for the value arc.
    pub fn accent(mut self, accent: Accent) -> Self {
        self.accent = accent;
        self
    }

    /// Paints the knob and returns its response.
    pub fn show(self, ui: &mut Ui) -> Response {
        let enabled = ui.is_enabled();
        let width = (self.size + 8.0).max(46.0);
        let height = if self.show_text {
            self.size + 8.0 + 28.0
        } else {
            self.size + 8.0
        };
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (_, rect) = ui.allocate_space(vec2(width, height));
        let response = ui.interact(rect, self.id, sense);

        let lo = self.min.min(self.max);
        let hi = self.max.max(self.min + f32::EPSILON);
        let current = (self.value)().clamp(lo, hi);
        let mut next = current;

        if enabled {
            if response.dragged() {
                let fine = ui.input(|input| input.modifiers.shift);
                next = drag_value(current, response.drag_delta().y, lo, hi, fine);
            }
            if response.hovered() {
                let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                if scroll.abs() > f32::EPSILON {
                    let fine = ui.input(|input| input.modifiers.shift);
                    let step = (hi - lo) / if fine { 1000.0 } else { 100.0 };
                    next = (next + scroll.signum() * step).clamp(lo, hi);
                }
            }
            if response.double_clicked() {
                next = self.default.clamp(lo, hi);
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
        }

        if (next - current).abs() > f32::EPSILON {
            (self.on_change)(next);
        }

        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, &response, next, lo, hi, enabled);
        }

        response.widget_info(|| {
            WidgetInfo::labeled(
                Role::Slider,
                enabled,
                if self.label.is_empty() {
                    "Knob"
                } else {
                    self.label
                },
            )
        });

        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
        response
    }

    fn paint(
        &self,
        ui: &Ui,
        rect: egui::Rect,
        response: &Response,
        value: f32,
        lo: f32,
        hi: f32,
        enabled: bool,
    ) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(12.0)));
        let radius = self.size * 0.5;
        let center = pos2(rect.center().x, rect.top() + 4.0 + radius);
        let hover = if enabled {
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12)
        } else {
            0.0
        };
        let t = paint::normalize(value, lo, hi);
        let start = paint::knob_angle(0.0);
        let sweep = paint::knob_angle(1.0) - start;
        let bipolar = self.bipolar.unwrap_or(lo < 0.0 && hi > 0.0);

        let dim = |color| {
            if enabled {
                color
            } else {
                crate::theme::with_alpha(color, 120)
            }
        };

        // 11 scale marks outside the arc.
        for index in 0..11 {
            let tick_t = index as f32 / 10.0;
            let angle = start + sweep * tick_t;
            let direction = vec2(angle.cos(), angle.sin());
            let tick_color = if enabled && tick_t <= t + 0.001 {
                crate::theme::with_alpha(self.accent.base, 150)
            } else {
                dim(palette::LINE_BRIGHT)
            };
            painter.circle_filled(center + direction * (radius * 0.99), 0.9, tick_color);
        }

        let inner = radius * 0.73;
        let outer = radius * 0.88;

        // Track.
        paint::arc(
            &painter,
            center,
            inner,
            outer,
            start,
            start + sweep,
            if response.hovered() {
                palette::LINE_BRIGHT
            } else {
                dim(palette::LINE)
            },
            48,
        );

        // Glow copy first, then the crisp arc.
        if t > 0.0001 {
            let glow_stops = [
                (0.0, crate::theme::with_alpha(self.accent.base, 78)),
                (0.5, crate::theme::with_alpha(palette::VIOLET, 78)),
                (1.0, crate::theme::with_alpha(palette::MAGENTA, 78)),
            ];
            paint::arc_gradient(
                &painter,
                center,
                inner - 1.3,
                outer + 1.3,
                start,
                start + sweep * t,
                &glow_stops,
                (0.0, t),
                48,
            );

            let stops = [
                (0.0, dim(self.accent.base)),
                (0.5, dim(palette::VIOLET)),
                (1.0, dim(palette::MAGENTA)),
            ];
            paint::arc_gradient(
                &painter,
                center,
                inner,
                outer,
                start,
                start + sweep * t,
                &stops,
                (0.0, t),
                48,
            );
        }

        // Bipolar detent at 12 o'clock.
        if bipolar {
            let direction = vec2(0.0, -1.0);
            painter.line_segment(
                [
                    center + direction * (radius * 0.98),
                    center + direction * (radius * 1.08),
                ],
                egui::Stroke::new(2.0, dim(palette::MUTED)),
            );
        }

        // Face and pointer.
        let face_radius = radius * 0.66;
        painter.circle_filled(center, face_radius + 1.0, dim(palette::WELL));
        painter.circle_filled(
            center,
            face_radius,
            if enabled {
                palette::BG_CENTER
            } else {
                palette::PANEL
            },
        );
        painter.circle_stroke(
            center,
            face_radius,
            egui::Stroke::new(
                1.0,
                if response.hovered() && enabled {
                    crate::theme::with_alpha(self.accent.base, 190)
                } else {
                    dim(palette::LINE)
                },
            ),
        );

        let pointer_angle = start + sweep * t;
        let pointer_direction = vec2(pointer_angle.cos(), pointer_angle.sin());
        painter.line_segment(
            [
                center + pointer_direction * (radius * 0.26),
                center + pointer_direction * (radius * 0.64),
            ],
            egui::Stroke::new(1.9, dim(palette::TEXT_BRIGHT)),
        );
        painter.circle_filled(
            center,
            (radius * 0.10).max(1.6),
            crate::theme::with_alpha(self.accent.base, if enabled { 160 } else { 80 }),
        );

        // Hover halo: only around the arc, never behind the text.
        if hover > 0.001 && enabled {
            paint::glow_circle(
                &painter,
                center,
                radius * 0.88,
                self.accent.base,
                (28.0 * hover) as u8,
                2,
            );
        }

        if response.has_focus() {
            paint::focus_ring_circle(&painter, center, radius * 0.88);
        }

        if self.show_text {
            let label_y = rect.top() + self.size + 8.0;
            painter.text(
                pos2(rect.center().x, label_y),
                Align2::CENTER_TOP,
                self.label,
                font_ui_semibold(8.0),
                dim(palette::MUTED),
            );
            painter.text(
                pos2(rect.center().x, label_y + 12.0),
                Align2::CENTER_TOP,
                value_text(value, self.decimals, self.unit),
                font_data(9.5),
                dim(self.accent.light),
            );
        }
    }
}

/// Layout helper: the widget's preferred size for a given diameter.
pub fn knob_size(diameter: f32, show_text: bool) -> Vec2 {
    vec2(
        (diameter + 8.0).max(46.0),
        diameter + 8.0 + if show_text { 28.0 } else { 0.0 },
    )
}

/// Safe area used by the gallery and by callers that tile knobs manually.
pub fn knob_rect(origin: egui::Pos2, diameter: f32) -> egui::Rect {
    egui::Rect::from_min_size(origin, knob_size(diameter, true) + Vec2::splat(spacing::XS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_up_increases_and_drag_down_decreases() {
        let up = drag_value(50.0, -10.0, 0.0, 100.0, false);
        let down = drag_value(50.0, 10.0, 0.0, 100.0, false);
        assert!(up > 50.0);
        assert!(down < 50.0);
        assert!((up - 50.0 - (down - 50.0).abs()).abs() < 1e-5);
    }

    #[test]
    fn shift_is_ten_times_finer_and_values_clamp() {
        let coarse = drag_value(50.0, -10.0, 0.0, 100.0, false);
        let fine = drag_value(50.0, -10.0, 0.0, 100.0, true);
        assert!((fine - 50.0) * 10.0 < (coarse - 50.0) * 10.1);
        assert_eq!(drag_value(99.0, -10_000.0, 0.0, 100.0, false), 100.0);
        assert_eq!(drag_value(1.0, 10_000.0, 0.0, 100.0, false), 0.0);
    }

    #[test]
    fn angle_follows_the_270_degree_scale() {
        let start = paint::knob_angle(0.0);
        let mid = paint::knob_angle(0.5);
        let end = paint::knob_angle(1.0);
        assert!((mid - start - 135.0_f32.to_radians()).abs() < 1e-5);
        assert!((end - mid - 135.0_f32.to_radians()).abs() < 1e-5);
    }

    #[test]
    fn preferred_size_reserves_text_space() {
        assert_eq!(knob_size(52.0, true).y, 88.0);
        assert_eq!(knob_size(52.0, false).y, 60.0);
    }
}
