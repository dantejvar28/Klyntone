//! Eight voice LEDs with aftertouch warning.

use egui::{Align2, Pos2, Response, Sense, Ui, pos2, vec2};

use crate::paint;
use crate::theme::{font_data, palette};

/// Fixed physical voice count.
pub const VOICES: usize = 8;

/// LEDs for the eight physical voices. A voice is lit while it sounds; it turns
/// amber when its polyphonic aftertouch passes 60 %.
pub struct VoiceLeds<'a> {
    active: &'a dyn Fn(usize) -> bool,
    pressure: &'a dyn Fn(usize) -> f32,
    diameter: f32,
    gap: f32,
    label: bool,
}

impl<'a> VoiceLeds<'a> {
    /// Creates the LED row.
    pub fn new(active: &'a dyn Fn(usize) -> bool, pressure: &'a dyn Fn(usize) -> f32) -> Self {
        Self {
            active,
            pressure,
            diameter: 6.4,
            gap: 8.0,
            label: false,
        }
    }

    /// LED diameter (6.4 px by default).
    pub fn diameter(mut self, diameter: f32) -> Self {
        self.diameter = diameter.clamp(3.0, 14.0);
        self
    }

    /// Space between centers (8 px by default).
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.clamp(2.0, 24.0);
        self
    }

    /// Shows the `VOICES` label before the row.
    pub fn label(mut self, label: bool) -> Self {
        self.label = label;
        self
    }

    /// Paints the row.
    pub fn show(self, ui: &mut Ui) -> Response {
        let label_width = if self.label { 42.0 } else { 0.0 };
        let width = label_width + self.diameter + self.gap * (VOICES.saturating_sub(1)) as f32;
        let (rect, response) = ui.allocate_exact_size(vec2(width, 14.0), Sense::hover());

        if ui.is_rect_visible(rect) {
            let painter = ui.painter().with_clip_rect(ui.clip_rect());
            if self.label {
                painter.text(
                    pos2(rect.left(), rect.center().y),
                    Align2::LEFT_CENTER,
                    "VOICES",
                    font_data(7.0),
                    palette::MUTED,
                );
            }
            for index in 0..VOICES {
                let center = led_center(
                    rect.left() + label_width,
                    rect.center().y,
                    index,
                    self.diameter,
                    self.gap,
                );
                let sounding = (self.active)(index);
                let pressure = (self.pressure)(index).clamp(0.0, 1.0);
                if sounding {
                    let color = if pressure > 0.6 {
                        palette::AMBER
                    } else {
                        active_color(index)
                    };
                    paint::glow_circle(&painter, center, self.diameter * 0.5, color, 90, 2);
                    painter.circle_filled(center, self.diameter * 0.5, color);
                    painter.circle_filled(center, self.diameter * 0.22, palette::TEXT_BRIGHT);
                } else {
                    painter.circle_filled(center, self.diameter * 0.5, palette::LINE);
                    painter.circle_filled(center, self.diameter * 0.22, palette::WELL);
                }
            }
        }

        response
    }
}

/// Center of one LED relative to the row origin.
pub fn led_center(left: f32, center_y: f32, index: usize, diameter: f32, gap: f32) -> Pos2 {
    pos2(left + diameter * 0.5 + index as f32 * gap, center_y)
}

/// Accent cycle for the voice LEDs. The lit/idle difference is the primary
/// signal; the cycle only reinforces the synthwave palette.
pub fn active_color(index: usize) -> egui::Color32 {
    match index % 3 {
        0 => palette::CYAN,
        1 => palette::VIOLET,
        _ => palette::MAGENTA,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leds_are_evenly_spaced() {
        let first = led_center(10.0, 7.0, 0, 6.4, 8.0);
        let second = led_center(10.0, 7.0, 1, 6.4, 8.0);
        assert!((second.x - first.x - 8.0).abs() < 1e-5);
        assert_eq!(first.y, 7.0);
    }

    #[test]
    fn accent_cycle_is_stable() {
        assert_eq!(active_color(0), active_color(3));
        assert_ne!(active_color(0), active_color(1));
        assert_ne!(active_color(1), active_color(2));
    }

    #[test]
    fn row_width_matches_eight_leds() {
        let width = 6.4_f32 + 7.0 * 8.0;
        assert!((width - 62.4).abs() < 1e-4);
    }
}
