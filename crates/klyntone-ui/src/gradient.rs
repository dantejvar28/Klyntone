use egui::{
    Color32, CornerRadius, Mesh, Painter, Rect, Response, Sense, Stroke, TextureHandle, Ui, pos2,
    vec2,
};

use crate::icons::paint_icon;
use crate::theme;

const MIN_GAIN_DB: f32 = -60.0;
const MAX_GAIN_DB: f32 = 6.0;

/// Vertical linear gradient between two colours.
pub fn paint_vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(mesh);
}

/// Horizontal linear gradient sampled from sorted `(position, colour)` stops.
pub fn paint_horizontal_gradient(painter: &Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if stops.is_empty() {
        return;
    }
    let samples = 32usize;
    let mut mesh = Mesh::default();
    for index in 0..=samples {
        let t = index as f32 / samples as f32;
        let x = rect.left() + rect.width() * t;
        let color = sample_stops(stops, t);
        mesh.colored_vertex(pos2(x, rect.top()), color);
        mesh.colored_vertex(pos2(x, rect.bottom()), color);
        if index > 0 {
            let base = (index as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(mesh);
}

/// Horizontal gradient clipped to a capsule (pill) shape.
pub fn paint_pill_gradient(painter: &Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if stops.is_empty() || rect.width().is_nan() || rect.height().is_nan() {
        return;
    }
    let radius = rect.height() * 0.5;
    if rect.width() <= radius * 2.0 {
        paint_horizontal_gradient(painter, rect, stops);
        return;
    }

    let center_y = rect.center().y;
    let left_center = pos2(rect.left() + radius, center_y);
    let right_center = pos2(rect.right() - radius, center_y);
    let color_at = |x: f32| {
        let t = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        sample_stops(stops, t)
    };

    let mut mesh = Mesh::default();
    let segments = 10usize;

    // Left cap as a triangle fan.
    let left_hub = mesh.vertices.len() as u32;
    mesh.colored_vertex(left_center, color_at(left_center.x));
    for index in 0..=segments {
        let angle = std::f32::consts::PI * index as f32 / segments as f32;
        let point = pos2(
            left_center.x - radius * angle.sin(),
            center_y - radius * angle.cos(),
        );
        mesh.colored_vertex(point, color_at(point.x));
    }
    for index in 0..segments {
        mesh.add_triangle(
            left_hub,
            left_hub + 1 + index as u32,
            left_hub + 2 + index as u32,
        );
    }

    // Central body.
    let body = mesh.vertices.len() as u32;
    mesh.colored_vertex(pos2(left_center.x, rect.top()), color_at(left_center.x));
    mesh.colored_vertex(pos2(left_center.x, rect.bottom()), color_at(left_center.x));
    mesh.colored_vertex(pos2(right_center.x, rect.top()), color_at(right_center.x));
    mesh.colored_vertex(
        pos2(right_center.x, rect.bottom()),
        color_at(right_center.x),
    );
    mesh.add_triangle(body, body + 1, body + 2);
    mesh.add_triangle(body + 1, body + 3, body + 2);

    // Right cap as a triangle fan.
    let right_hub = mesh.vertices.len() as u32;
    mesh.colored_vertex(right_center, color_at(right_center.x));
    for index in 0..=segments {
        let angle = std::f32::consts::PI * index as f32 / segments as f32;
        let point = pos2(
            right_center.x + radius * angle.sin(),
            center_y - radius * angle.cos(),
        );
        mesh.colored_vertex(point, color_at(point.x));
    }
    for index in 0..segments {
        mesh.add_triangle(
            right_hub,
            right_hub + 1 + index as u32,
            right_hub + 2 + index as u32,
        );
    }

    painter.add(mesh);
}

fn sample_stops(stops: &[(f32, Color32)], t: f32) -> Color32 {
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

/// Compact master volume: peak meter, speaker glyph, gradient pill and dB value.
///
/// The pill is interactive: click or drag to set the master gain, double click to
/// reset it to 0 dB.
pub fn master_volume(
    ui: &mut Ui,
    gain_db: &mut f32,
    peaks: (f32, f32),
    speaker: &TextureHandle,
) -> Response {
    let desired = vec2(190.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let painter = ui.painter().with_clip_rect(ui.clip_rect());

    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(14.0, 14.0));
    let pill = Rect::from_min_size(
        pos2(rect.left() + 22.0, rect.center().y - 6.0),
        vec2(108.0, 12.0),
    );
    let value_rect = Rect::from_min_max(
        pos2(pill.right() + 6.0, rect.top()),
        pos2(rect.right(), rect.bottom()),
    );

    if response.double_clicked() {
        *gain_db = 0.0;
        response.mark_changed();
    } else if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let t = ((pointer.x - pill.left()) / pill.width()).clamp(0.0, 1.0);
        let value = (MIN_GAIN_DB + t * (MAX_GAIN_DB - MIN_GAIN_DB)) * 10.0;
        let value = value.round() / 10.0;
        if (*gain_db - value).abs() > 0.01 {
            *gain_db = value;
            response.mark_changed();
        }
    }

    let gain = gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB);
    let amount = ((gain - MIN_GAIN_DB) / (MAX_GAIN_DB - MIN_GAIN_DB)).clamp(0.0, 1.0);

    // Tiny peak meter above the pill.
    let meter = Rect::from_min_size(pos2(pill.left(), rect.top() + 4.0), vec2(pill.width(), 2.0));
    painter.rect_filled(meter, CornerRadius::same(1), Color32::from_rgb(41, 58, 70));
    let peak = peaks.0.max(peaks.1).max(1e-6);
    let peak_db = 20.0 * peak.log10();
    let peak_amount = ((peak_db + 54.0) / 60.0).clamp(0.0, 1.0);
    if peak_amount > 0.001 {
        let filled = Rect::from_min_size(meter.min, vec2(meter.width() * peak_amount, 2.0));
        paint_horizontal_gradient(
            &painter,
            filled,
            &[
                (0.0, Color32::from_rgb(74, 196, 156)),
                (0.7, Color32::from_rgb(224, 190, 90)),
                (1.0, Color32::from_rgb(230, 100, 92)),
            ],
        );
    }

    // Speaker glyph.
    paint_icon(&painter, speaker, icon_rect, theme::TEXT);

    // Dark pill base and gradient fill.
    painter.rect_filled(pill, CornerRadius::same(6), theme::BG_DARKEST);
    if amount > 0.001 {
        let fill = Rect::from_min_size(pill.min, vec2(pill.width() * amount, pill.height()));
        let clipped = painter.with_clip_rect(fill.intersect(pill));
        paint_pill_gradient(
            &clipped,
            pill,
            &[
                (0.0, Color32::from_rgb(35, 78, 116)),
                (0.42, Color32::from_rgb(48, 124, 160)),
                (0.78, Color32::from_rgb(73, 188, 211)),
                (1.0, Color32::from_rgb(118, 224, 235)),
            ],
        );
    }
    painter.rect_stroke(
        pill,
        CornerRadius::same(6),
        Stroke::new(1.0, Color32::from_rgb(54, 82, 99)),
        egui::StrokeKind::Inside,
    );

    // Slider handle.
    let handle_x = pill.left() + pill.width() * amount;
    painter.circle_filled(
        pos2(handle_x, pill.center().y),
        4.5,
        Color32::from_black_alpha(90),
    );
    painter.circle_filled(
        pos2(handle_x, pill.center().y),
        3.7,
        Color32::from_rgb(234, 250, 255),
    );

    painter.text(
        value_rect.center(),
        egui::Align2::CENTER_CENTER,
        format!("{gain:+.1} dB"),
        egui::FontId::monospace(10.0),
        Color32::from_rgb(164, 213, 226),
    );

    response = response.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    response.on_hover_text("Volumen master · doble click para volver a 0 dB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_stops_clamp_and_interpolate() {
        let stops = [(0.0, Color32::BLACK), (1.0, Color32::WHITE)];
        assert_eq!(sample_stops(&stops, -0.5), Color32::BLACK);
        assert_eq!(sample_stops(&stops, 1.5), Color32::WHITE);

        let middle = sample_stops(&stops, 0.5);
        assert_eq!(middle.r(), middle.g());
        assert_eq!(middle.g(), middle.b());
        assert!(middle.r() > 90 && middle.r() < 230);
    }

    #[test]
    fn gradient_stops_respect_intermediate_stops() {
        let stops = [
            (0.0, Color32::BLACK),
            (0.25, Color32::RED),
            (1.0, Color32::WHITE),
        ];
        assert_eq!(sample_stops(&stops, 0.25), Color32::RED);
        assert_eq!(sample_stops(&stops, 0.0), Color32::BLACK);
    }
}
