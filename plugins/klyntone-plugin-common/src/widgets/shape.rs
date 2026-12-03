//! Chamfer and rounded shape helpers.
//!
//! The synthwave variant uses 8 px radii for cards, while the HUD details keep
//! the optional 45° cut in the top-left and bottom-right corners. Both shapes
//! are built from vectors (a triangle fan plus line segments), so they cost no
//! texture and no heap allocation beyond epaint's mesh buffer.

use egui::{Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Stroke, StrokeKind, pos2};

use crate::theme::radius;

/// Default chamfer size for HUD corners.
pub const CHAMFER: f32 = 4.0;

/// Six points of a rectangle with 45° cuts in the top-left and bottom-right.
pub fn chamfer_points(rect: Rect, cut: f32) -> [Pos2; 6] {
    let c = cut
        .max(0.0)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    [
        pos2(rect.left() + c, rect.top()),
        rect.right_top(),
        pos2(rect.right(), rect.bottom() - c),
        pos2(rect.right() - c, rect.bottom()),
        rect.left_bottom(),
        pos2(rect.left(), rect.top() + c),
    ]
}

/// Eight points of a rectangle chamfered on all four corners.
pub fn chamfer_points_all(rect: Rect, cut: f32) -> [Pos2; 8] {
    let c = cut
        .max(0.0)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    [
        pos2(rect.left() + c, rect.top()),
        pos2(rect.right() - c, rect.top()),
        pos2(rect.right(), rect.top() + c),
        pos2(rect.right(), rect.bottom() - c),
        pos2(rect.right() - c, rect.bottom()),
        pos2(rect.left() + c, rect.bottom()),
        pos2(rect.left(), rect.bottom() - c),
        pos2(rect.left(), rect.top() + c),
    ]
}

/// Fills a TL/BR chamfered rectangle with a triangle fan.
pub fn paint_chamfer_fill(painter: &Painter, rect: Rect, cut: f32, color: Color32) {
    let points = chamfer_points(rect, cut);
    let center = rect.center();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for point in points {
        mesh.colored_vertex(point, color);
    }
    for index in 0..points.len() {
        let a = 1 + index as u32;
        let b = 1 + ((index + 1) % points.len()) as u32;
        mesh.add_triangle(0, a, b);
    }
    painter.add(mesh);
}

/// Strokes a TL/BR chamfered rectangle.
pub fn paint_chamfer_stroke(painter: &Painter, rect: Rect, cut: f32, stroke: Stroke) {
    let points = chamfer_points(rect, cut);
    for index in 0..points.len() {
        painter.line_segment([points[index], points[(index + 1) % points.len()]], stroke);
    }
}

/// Fills and strokes a TL/BR chamfered rectangle.
pub fn paint_chamfer(painter: &Painter, rect: Rect, cut: f32, fill: Color32, stroke: Stroke) {
    paint_chamfer_fill(painter, rect, cut, fill);
    paint_chamfer_stroke(painter, rect, cut, stroke);
}

/// Fills a rectangle with a 45° cut on every corner.
pub fn paint_chamfer_all_fill(painter: &Painter, rect: Rect, cut: f32, color: Color32) {
    let points = chamfer_points_all(rect, cut);
    let center = rect.center();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for point in points {
        mesh.colored_vertex(point, color);
    }
    for index in 0..points.len() {
        let a = 1 + index as u32;
        let b = 1 + ((index + 1) % points.len()) as u32;
        mesh.add_triangle(0, a, b);
    }
    painter.add(mesh);
}

/// Strokes a rectangle with a 45° cut on every corner.
pub fn paint_chamfer_all_stroke(painter: &Painter, rect: Rect, cut: f32, stroke: Stroke) {
    let points = chamfer_points_all(rect, cut);
    for index in 0..points.len() {
        painter.line_segment([points[index], points[(index + 1) % points.len()]], stroke);
    }
}

/// Rounded fill helper that keeps the radius token in one place.
pub fn paint_rounded_fill(painter: &Painter, rect: Rect, corner_radius: u8, color: Color32) {
    painter.rect_filled(rect, CornerRadius::same(corner_radius), color);
}

/// Rounded stroke helper (inside by default, like the card borders).
pub fn paint_rounded_stroke(painter: &Painter, rect: Rect, corner_radius: u8, stroke: Stroke) {
    painter.rect_stroke(
        rect,
        CornerRadius::same(corner_radius),
        stroke,
        StrokeKind::Inside,
    );
}

/// Card surface: gradient fill, neon border, top sheen and an optional halo.
pub fn paint_card(painter: &Painter, rect: Rect, accent: Color32, halo: bool) {
    if halo {
        crate::paint::glow_round_rect(painter, rect, radius::PANEL, accent, 42, 3);
    }
    crate::paint::vertical_gradient(painter, rect, &crate::paint::panel_stops());
    crate::paint::top_sheen(painter, rect, radius::PANEL, 2.0, 15);
    paint_rounded_stroke(
        painter,
        rect,
        radius::PANEL,
        Stroke::new(1.0, crate::theme::with_alpha(accent, 140)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    fn rect() -> Rect {
        Rect::from_min_size(pos2(10.0, 20.0), vec2(100.0, 50.0))
    }

    #[test]
    fn chamfer_cuts_only_the_requested_corners() {
        let points = chamfer_points(rect(), 4.0);
        assert_eq!(points[0], pos2(14.0, 20.0));
        assert_eq!(points[1], pos2(110.0, 20.0));
        assert_eq!(points[2], pos2(110.0, 66.0));
        assert_eq!(points[3], pos2(106.0, 70.0));
        assert_eq!(points[4], pos2(10.0, 70.0));
        assert_eq!(points[5], pos2(10.0, 24.0));
    }

    #[test]
    fn chamfer_clamps_oversized_cuts() {
        let points = chamfer_points(rect(), 1000.0);
        assert_eq!(points[0], pos2(35.0, 20.0));
        assert_eq!(points[3], pos2(85.0, 70.0));
    }

    #[test]
    fn all_corners_chamfer_has_eight_points() {
        let points = chamfer_points_all(rect(), 4.0);
        assert_eq!(points.len(), 8);
        assert_eq!(points[0], pos2(14.0, 20.0));
        assert_eq!(points[2], pos2(110.0, 24.0));
    }
}
