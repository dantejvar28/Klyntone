//! Vector synthwave backdrop: deep violet sky, striped sun, abstract skyline.
//!
//! This is original geometry drawn with egui shapes. It does not embed or copy
//! any logo, photograph or artwork from the reference. The editor can paint it
//! once behind the cards; the cards themselves are 94 % opaque.

use egui::{Color32, CornerRadius, Painter, Rect, Stroke, pos2, vec2};

use crate::paint;
use crate::theme::{palette, radius, with_alpha};

/// Amplitude of the backdrop. `1.0` is the gallery look.
#[derive(Clone, Copy, Debug)]
pub struct SynthwaveBackdrop {
    intensity: f32,
}

impl Default for SynthwaveBackdrop {
    fn default() -> Self {
        Self::new()
    }
}

impl SynthwaveBackdrop {
    /// Creates a full-intensity backdrop.
    pub const fn new() -> Self {
        Self { intensity: 1.0 }
    }

    /// Scales the sun, horizon and skyline (0..1).
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.intensity = intensity.clamp(0.0, 1.0);
        self
    }

    /// Paints the scene inside `rect`.
    pub fn paint(self, painter: &Painter, rect: Rect) {
        if !rect.is_positive() {
            return;
        }
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        let alpha = |value: u8| (value as f32 * self.intensity) as u8;

        // Sky.
        paint::vertical_gradient(
            &painter,
            rect,
            &[
                (0.0, palette::BG_CENTER),
                (0.55, with_alpha(palette::MAGENTA_DARK, 95)),
                (1.0, palette::BG),
            ],
        );

        let horizon_y = rect.top() + rect.height() * 0.67;
        let center_x = rect.center().x;
        let radius = (rect.width() * 0.085).min(rect.height() * 0.34).max(18.0);

        // Sun: concentric rings from violet edge to pink-white core.
        let sun_y = horizon_y - radius * 0.18;
        let sun_center = pos2(center_x, sun_y);
        let stops = [
            (0.0, with_alpha(palette::MAGENTA, alpha(180))),
            (0.35, with_alpha(palette::PINK, alpha(220))),
            (0.7, with_alpha(palette::PINK_LIGHT, alpha(235))),
            (1.0, with_alpha(palette::TEXT_BRIGHT, alpha(240))),
        ];
        for ring in (0..=18).rev() {
            let t = ring as f32 / 18.0;
            let ring_radius = radius * t;
            painter.circle_filled(
                sun_center,
                ring_radius.max(0.5),
                paint::sample_stops(&stops, 1.0 - t),
            );
        }

        // Outrun bands cut across the lower half of the sun.
        for (index, fraction) in [0.30_f32, 0.48, 0.64].iter().enumerate() {
            let y = sun_center.y + radius * fraction;
            let dy = y - sun_center.y;
            let half = (radius * radius - dy * dy).max(0.0).sqrt();
            if half <= 0.0 {
                continue;
            }
            let height = 3.0 + index as f32 * 1.5;
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(sun_center.x - half, y),
                    pos2(sun_center.x + half, y + height),
                ),
                0,
                with_alpha(palette::BG_CENTER, alpha(235)),
            );
        }

        // Ground.
        painter.rect_filled(
            Rect::from_min_max(pos2(rect.left(), horizon_y), rect.right_bottom()),
            0,
            with_alpha(palette::INK, alpha(245)),
        );

        // Skyline: fixed heights, no randomness, no texture.
        let skyline_left = rect.left() + rect.width() * 0.10;
        let skyline_right = rect.right() - rect.width() * 0.10;
        let heights = [
            16.0, 28.0, 20.0, 38.0, 24.0, 46.0, 18.0, 34.0, 26.0, 42.0, 14.0, 30.0, 22.0, 36.0,
            18.0, 44.0, 24.0, 32.0, 20.0, 28.0,
        ];
        let building_width = (skyline_right - skyline_left) / heights.len() as f32;
        for (index, height) in heights.iter().enumerate() {
            let left = skyline_left + building_width * index as f32;
            let width = building_width * 0.86;
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(left, horizon_y - height),
                    pos2(left + width, horizon_y),
                ),
                0,
                with_alpha(Color32::from_rgb(0x08, 0x04, 0x0F), alpha(250)),
            );
            if index % 3 == 0 {
                let window = Rect::from_min_size(
                    pos2(left + width * 0.35, horizon_y - height + 5.0),
                    vec2(2.0, 2.0),
                );
                let color = match index % 4 {
                    0 => palette::CYAN,
                    1 => palette::PINK,
                    _ => palette::AMBER,
                };
                painter.rect_filled(window, 0, with_alpha(color, alpha(190)));
            }
        }

        // Horizon glow and core.
        let glow = Rect::from_min_max(
            pos2(rect.left() + rect.width() * 0.08, horizon_y - 3.0),
            pos2(rect.right() - rect.width() * 0.08, horizon_y + 3.0),
        );
        painter.rect_filled(glow, radius::PILL, with_alpha(palette::PINK, alpha(34)));
        painter.line_segment(
            [glow.left_center(), glow.right_center()],
            Stroke::new(1.0, with_alpha(palette::PINK_LIGHT, alpha(180))),
        );

        // A soft violet wash behind the side panels.
        for center_x in [
            rect.left() + rect.width() * 0.12,
            rect.right() - rect.width() * 0.12,
        ] {
            painter.rect_filled(
                Rect::from_center_size(
                    pos2(center_x, rect.center().y),
                    vec2(rect.width() * 0.28, rect.height() * 0.8),
                ),
                CornerRadius::same(40),
                with_alpha(palette::VIOLET, alpha(20)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intensity_is_clamped() {
        assert_eq!(SynthwaveBackdrop::new().intensity(2.0).intensity, 1.0);
        assert_eq!(SynthwaveBackdrop::new().intensity(-1.0).intensity, 0.0);
    }
}
