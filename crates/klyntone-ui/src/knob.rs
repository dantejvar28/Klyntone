use egui::{Align2, CursorIcon, Mesh, Response, Sense, Stroke, Ui, pos2, vec2};
use std::f32::consts::TAU;

use crate::theme::{font_data, font_ui, palette};

/// Virtual rotary control used by built-in effects.
///
/// Drag vertically to change the value, hold Shift for fine control,
/// double-click to restore the default and use the wheel for stepped changes.
///
/// The visual follows `docs/ui-redesign-plan.md` §7.9: a 270° `n4` background
/// arc, an `a500` value arc, an `n9` pointer and the value in monospace below.
pub struct Knob<'a> {
    value: &'a mut f32,
    min: f32,
    max: f32,
    default: f32,
    label: &'a str,
    unit: &'a str,
    size: f32,
    decimals: usize,
}

impl<'a> Knob<'a> {
    pub fn new(value: &'a mut f32, min: f32, max: f32, default: f32, label: &'a str) -> Self {
        Self {
            value,
            min,
            max,
            default,
            label,
            unit: "",
            size: 54.0,
            decimals: 1,
        }
    }

    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let desired = vec2(self.size.max(38.0), self.size + 34.0);
        let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
        let radius = self.size * 0.5;
        let center = pos2(rect.center().x, rect.top() + radius);
        let start_angle = 135.0_f32.to_radians();
        let sweep = 270.0_f32.to_radians();
        let min = self.min.min(self.max);
        let max = self.max.max(self.min + f32::EPSILON);
        let mut value = self.value.clamp(min, max);
        let old_value = value;

        if response.dragged() {
            let delta = response.drag_delta();
            if delta.y.abs() > f32::EPSILON {
                let speed = (max - min) / 180.0;
                let fine = if ui.input(|input| input.modifiers.shift) {
                    0.1
                } else {
                    1.0
                };
                value = (value - delta.y * speed * fine).clamp(min, max);
            }
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                let step = (max - min) / 100.0;
                value = (value + scroll.signum() * step).clamp(min, max);
            }
        }
        if response.double_clicked() {
            value = self.default.clamp(min, max);
        }
        if (value - old_value).abs() > f32::EPSILON {
            *self.value = value;
            response.mark_changed();
        }

        let t = ((value - min) / (max - min)).clamp(0.0, 1.0);
        let hovered = response.hovered();
        let painter = ui.painter();
        let outer = radius * 0.92;
        let inner = radius * 0.74;

        // §7.9: background arc in `n4` and value arc in `a500`.
        paint_arc(
            painter,
            center,
            inner,
            outer,
            start_angle,
            start_angle + sweep,
            palette::N4,
            56,
        );
        if t > 0.0001 {
            paint_arc(
                painter,
                center,
                inner,
                outer,
                start_angle,
                start_angle + sweep * t,
                palette::A500,
                48,
            );
        }

        // Body: `n0` well with an `n3` face; `a500` rim when hovered (§6).
        painter.circle_filled(center, radius * 0.62, palette::N0);
        painter.circle_filled(center, radius * 0.55, palette::N3);
        painter.circle_stroke(
            center,
            radius * 0.55,
            Stroke::new(1.0, if hovered { palette::A500 } else { palette::N5 }),
        );

        // §7.9: `n9` pointer, 2px wide.
        let pointer_angle = start_angle + sweep * t;
        let pointer_end = center + vec2(pointer_angle.cos(), pointer_angle.sin()) * radius * 0.54;
        painter.line_segment([center, pointer_end], Stroke::new(2.0, palette::N9));

        painter.text(
            pos2(rect.center().x, rect.top() + self.size + 8.0),
            Align2::CENTER_TOP,
            self.label,
            font_ui(10.0),
            palette::N7,
        );
        let value_text = if self.unit.is_empty() {
            format!("{:.*}", self.decimals, value)
        } else {
            format!("{:.*} {}", self.decimals, value, self.unit)
        };
        painter.text(
            pos2(rect.center().x, rect.top() + self.size + 21.0),
            Align2::CENTER_TOP,
            value_text,
            font_data(11.0),
            palette::A500,
        );

        response
            .on_hover_text(format!(
                "{}: {:.*} {} · doble clic = {:.2}",
                self.label, self.decimals, value, self.unit, self.default
            ))
            .on_hover_cursor(CursorIcon::ResizeVertical)
    }
}

fn paint_arc(
    painter: &egui::Painter,
    center: egui::Pos2,
    inner: f32,
    outer: f32,
    from: f32,
    to: f32,
    color: egui::Color32,
    segments: usize,
) {
    if to <= from {
        return;
    }
    let mut mesh = Mesh::default();
    for index in 0..=segments {
        let t = index as f32 / segments as f32;
        let angle = from + (to - from) * t;
        let direction = vec2(angle.cos(), angle.sin());
        mesh.colored_vertex(center + direction * inner, color);
        mesh.colored_vertex(center + direction * outer, color);
        if index > 0 {
            let base = (index as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(mesh);
}

/// Small normalized helper used by tests and callers that paint their own knobs.
pub fn knob_angle(value: f32, min: f32, max: f32) -> f32 {
    let t = ((value - min) / (max - min).max(f32::EPSILON)).clamp(0.0, 1.0);
    135.0_f32.to_radians() + TAU * 0.75 * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knob_angle_maps_min_and_max() {
        let start = knob_angle(0.0, 0.0, 1.0);
        let end = knob_angle(1.0, 0.0, 1.0);
        assert!((start - 135.0_f32.to_radians()).abs() < 1e-5);
        assert!((end - 405.0_f32.to_radians()).abs() < 1e-4);
    }
}
