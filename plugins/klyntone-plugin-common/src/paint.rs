//! Vector painting primitives: gradients, glows and neon arcs.
//!
//! Everything is drawn with egui meshes and paths; the crate never loads an
//! image. Glow is a stack of translucent strokes, never a blur pass, so it is
//! cheap on every frame and can never soften text.

use egui::{
    Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2,
};

use crate::theme::{self, palette, radius};

/// Samples sorted `(position, color)` stops at `t` (clamped to `0..1`).
pub fn sample_stops(stops: &[(f32, Color32)], t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let Some(first) = stops.first() else {
        return Color32::TRANSPARENT;
    };
    if t <= first.0 {
        return first.1;
    }
    for window in stops.windows(2) {
        let (from_t, from_color) = window[0];
        let (to_t, to_color) = window[1];
        if t <= to_t {
            let span = to_t - from_t;
            let local = if span.abs() <= f32::EPSILON {
                0.0
            } else {
                (t - from_t) / span
            };
            return from_color.lerp_to_gamma(to_color, local);
        }
    }
    stops.last().map_or(first.1, |stop| stop.1)
}

/// Horizontal gradient inside `rect`.
pub fn horizontal_gradient(painter: &Painter, rect: Rect, stops: &[(f32, Color32)]) {
    gradient(painter, rect, stops, false);
}

/// Vertical gradient inside `rect` (first stop at the top).
pub fn vertical_gradient(painter: &Painter, rect: Rect, stops: &[(f32, Color32)]) {
    gradient(painter, rect, stops, true);
}

fn gradient(painter: &Painter, rect: Rect, stops: &[(f32, Color32)], vertical: bool) {
    if stops.is_empty() || !rect.is_positive() || !rect.is_finite() {
        return;
    }

    let samples = 32usize;
    let mut mesh = Mesh::default();
    for index in 0..=samples {
        let t = index as f32 / samples as f32;
        let color = sample_stops(stops, t);
        let (a, b) = if vertical {
            let y = rect.top() + rect.height() * t;
            (pos2(rect.left(), y), pos2(rect.right(), y))
        } else {
            let x = rect.left() + rect.width() * t;
            (pos2(x, rect.top()), pos2(x, rect.bottom()))
        };
        mesh.colored_vertex(a, color);
        mesh.colored_vertex(b, color);
        if index > 0 {
            let base = (index as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(mesh);
}

/// Two-stop vertical gradient helper used by the cards.
pub fn vertical_gradient_pair(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    vertical_gradient(painter, rect, &[(0.0, top), (1.0, bottom)]);
}

/// Paints `stops` from `rect`'s left edge to `x`, clipped to the track.
///
/// Drawing the full gradient and clipping it (instead of stretching it) keeps a
/// low value cyan instead of turning it magenta.
pub fn clipped_horizontal_gradient(
    painter: &Painter,
    track: Rect,
    value_x: f32,
    stops: &[(f32, Color32)],
) {
    let clip = Rect::from_min_max(
        track.min,
        pos2(value_x.clamp(track.left(), track.right()), track.bottom()),
    );
    let clipped = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
    horizontal_gradient(&clipped, track, stops);
}

/// Soft glow around a rounded rectangle, painted outside the border.
pub fn glow_round_rect(
    painter: &Painter,
    rect: Rect,
    corner_radius: u8,
    color: Color32,
    alpha: u8,
    layers: u8,
) {
    let layers = layers.max(1);
    for layer in 0..layers {
        let step = layer as f32;
        let expanded = rect.expand(1.5 + step * 2.0);
        let local_alpha = (alpha as f32 * (1.0 - step / layers as f32)).round() as u8;
        if local_alpha == 0 {
            continue;
        }
        painter.rect_stroke(
            expanded,
            CornerRadius::same(corner_radius),
            Stroke::new(2.0, theme::with_alpha(color, local_alpha)),
            StrokeKind::Middle,
        );
    }
}

/// Soft glow around a circle, painted outside `radius`.
pub fn glow_circle(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    alpha: u8,
    layers: u8,
) {
    for layer in 0..layers.max(1) {
        let step = layer as f32;
        let local_alpha = (alpha as f32 * (1.0 - step / layers.max(1) as f32)).round() as u8;
        if local_alpha == 0 {
            continue;
        }
        painter.circle_stroke(
            center,
            radius + 1.5 + step * 2.0,
            Stroke::new(2.0, theme::with_alpha(color, local_alpha)),
        );
    }
}

/// 1 px white highlight on the top edge of a card.
pub fn top_sheen(painter: &Painter, rect: Rect, corner_radius: u8, height: f32, alpha: u8) {
    if height <= 0.0 {
        return;
    }
    let sheen = Rect::from_min_size(rect.min, vec2(rect.width(), height.min(rect.height())));
    painter.rect_filled(
        sheen,
        CornerRadius {
            nw: corner_radius,
            ne: corner_radius,
            sw: 0,
            se: 0,
        },
        theme::with_alpha(Color32::WHITE, alpha),
    );
}

/// Keyboard focus ring: 2 px cyan with a 1 px separation from the control.
pub fn focus_ring(painter: &Painter, rect: Rect, corner_radius: u8) {
    painter.rect_stroke(
        rect.expand(1.0),
        CornerRadius::same(corner_radius),
        Stroke::new(2.0, palette::CYAN),
        StrokeKind::Outside,
    );
}

/// Focus ring variant for round controls (knobs).
pub fn focus_ring_circle(painter: &Painter, center: Pos2, radius: f32) {
    painter.circle_stroke(center, radius + 3.0, Stroke::new(2.0, palette::CYAN));
}

/// Paints a solid ring segment (used for knob tracks).
pub fn arc(
    painter: &Painter,
    center: Pos2,
    inner: f32,
    outer: f32,
    from: f32,
    to: f32,
    color: Color32,
    segments: usize,
) {
    paint_ring(painter, center, inner, outer, from, to, segments, |_| color);
}

/// Paints a ring segment with a per-step gradient.
///
/// `color_span` maps the drawn progress (`0..1`) onto the gradient stops, so a
/// value arc that only covers a quarter of the scale still starts in cyan.
pub fn arc_gradient(
    painter: &Painter,
    center: Pos2,
    inner: f32,
    outer: f32,
    from: f32,
    to: f32,
    stops: &[(f32, Color32)],
    color_span: (f32, f32),
    segments: usize,
) {
    paint_ring(painter, center, inner, outer, from, to, segments, |t| {
        let gradient_t = color_span.0 + (color_span.1 - color_span.0) * t;
        sample_stops(stops, gradient_t)
    });
}

fn paint_ring(
    painter: &Painter,
    center: Pos2,
    inner: f32,
    outer: f32,
    from: f32,
    to: f32,
    segments: usize,
    color_at: impl Fn(f32) -> Color32,
) {
    if to <= from || segments == 0 || !center.is_finite() {
        return;
    }
    let segments = segments.max(2);
    let mut mesh = Mesh::default();
    for index in 0..=segments {
        let t = index as f32 / segments as f32;
        let angle = from + (to - from) * t;
        let direction = vec2(angle.cos(), angle.sin());
        let color = color_at(t);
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

/// Normalized position (0..1) of `value` inside `min..max`.
pub fn normalize(value: f32, min: f32, max: f32) -> f32 {
    if (max - min).abs() <= f32::EPSILON {
        0.0
    } else {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    }
}

/// Radial layout helper for the 270° knob scale.
pub fn knob_angle(fraction: f32) -> f32 {
    135.0_f32.to_radians() + fraction.clamp(0.0, 1.0) * 270.0_f32.to_radians()
}

/// Draws a 1 px hairline between two points.
pub fn hairline(painter: &Painter, from: Pos2, to: Pos2, color: Color32) {
    painter.line_segment([from, to], Stroke::new(1.0, color));
}

/// Draws a dashed horizontal rule (used by the envelope guides).
pub fn dashed_rule(painter: &Painter, rect: Rect, color: Color32, dash: f32, gap: f32) {
    if rect.width() <= 0.0 || dash <= 0.0 {
        return;
    }
    let mut x = rect.left();
    while x < rect.right() {
        let end = (x + dash).min(rect.right());
        painter.line_segment(
            [pos2(x, rect.center().y), pos2(end, rect.center().y)],
            Stroke::new(1.0, color),
        );
        x += dash + gap;
    }
}

/// Standard card fill stops with a 94 % alpha so the backdrop bleeds through.
pub fn panel_stops() -> [(f32, Color32); 2] {
    [
        (0.0, theme::with_alpha(palette::PANEL_TOP, 240)),
        (1.0, theme::with_alpha(palette::PANEL_BOTTOM, 240)),
    ]
}

/// Default card padding.
pub fn panel_padding() -> Vec2 {
    vec2(theme::spacing::MD, theme::spacing::SM + 2.0)
}

/// Shorthand for a track well.
pub fn well(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(radius::WELL), palette::WELL);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_clamp_and_interpolate() {
        let stops = [(0.0, Color32::BLACK), (1.0, Color32::WHITE)];
        assert_eq!(sample_stops(&stops, -2.0), Color32::BLACK);
        assert_eq!(sample_stops(&stops, 2.0), Color32::WHITE);
        let mid = sample_stops(&stops, 0.5);
        assert!(mid.r() > 90 && mid.r() < 230);
    }

    #[test]
    fn knob_angle_maps_the_full_270_degrees() {
        assert!((knob_angle(0.0) - 135.0_f32.to_radians()).abs() < 1e-5);
        assert!((knob_angle(1.0) - 405.0_f32.to_radians()).abs() < 1e-4);
        assert!((knob_angle(0.5) - 270.0_f32.to_radians()).abs() < 1e-5);
    }

    #[test]
    fn normalize_handles_degenerate_ranges() {
        assert_eq!(normalize(5.0, 2.0, 2.0), 0.0);
        assert_eq!(normalize(-1.0, 0.0, 10.0), 0.0);
        assert_eq!(normalize(20.0, 0.0, 10.0), 1.0);
        assert!((normalize(5.0, 0.0, 10.0) - 0.5).abs() < 1e-6);
    }
}
