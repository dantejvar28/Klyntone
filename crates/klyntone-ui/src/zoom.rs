use egui::{
    Color32, CornerRadius, CursorIcon, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle,
    Ui, pos2, vec2,
};

use crate::icons::paint_icon;
use crate::theme::{ACCENT, BG_DARKEST, GRID, TEXT, TEXT_DIM};

/// Horizontal logarithmic zoom control with a visible rail, end stops, icon
/// endpoints and a draggable handle. Double-click resets to 80 px/s.
pub fn zoom_slider(
    ui: &mut Ui,
    value: &mut f32,
    min: f32,
    max: f32,
    zoom_out: &TextureHandle,
    zoom_in: &TextureHandle,
) -> Response {
    zoom_slider_sized(ui, value, min, max, 150.0, zoom_out, zoom_in)
}

/// Compact variant for the top bar.
pub fn zoom_slider_sized(
    ui: &mut Ui,
    value: &mut f32,
    min: f32,
    max: f32,
    width: f32,
    zoom_out: &TextureHandle,
    zoom_in: &TextureHandle,
) -> Response {
    let min = min.max(0.001);
    let max = max.max(min * 1.001);
    let desired = vec2(width, 24.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let painter = ui.painter();
    let track = Rect::from_center_size(
        pos2(rect.center().x, rect.center().y - 1.0),
        vec2(rect.width() - 34.0, 10.0),
    );
    let t = log_position(*value, min, max);
    let handle_x = track.left() + t * track.width();
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    // Rail: a light base with a dark groove makes the track and its end
    // stops visible even when the handle is at the minimum.
    painter.rect_filled(track, CornerRadius::same(5), Color32::from_rgb(49, 57, 69));
    painter.rect_stroke(
        track,
        CornerRadius::same(5),
        Stroke::new(1.2, GRID),
        StrokeKind::Inside,
    );
    let groove = Rect::from_center_size(track.center(), vec2(track.width() - 2.0, 4.0));
    painter.rect_filled(groove, CornerRadius::same(2), BG_DARKEST);
    let filled = Rect::from_min_max(groove.min, pos2(handle_x, groove.bottom()));
    painter.rect_filled(
        filled,
        CornerRadius::same(2),
        ACCENT.gamma_multiply(if hovered || pressed { 1.0 } else { 0.85 }),
    );
    // End stops.
    for x in [track.left(), track.right()] {
        painter.line_segment(
            [pos2(x, track.top() - 4.0), pos2(x, track.bottom() + 4.0)],
            Stroke::new(1.5, TEXT_DIM),
        );
    }
    // Inkscape zoom endpoints replace the old "2 / 2k" character labels.
    let icon_tint = if hovered || pressed { TEXT } else { TEXT_DIM };
    paint_icon(
        painter,
        zoom_out,
        Rect::from_center_size(pos2(track.left() - 9.0, track.center().y), vec2(12.0, 12.0)),
        icon_tint,
    );
    paint_icon(
        painter,
        zoom_in,
        Rect::from_center_size(
            pos2(track.right() + 9.0, track.center().y),
            vec2(12.0, 12.0),
        ),
        icon_tint,
    );
    // Handle.
    let handle_radius = if hovered || pressed { 7.0 } else { 6.0 };
    painter.circle_filled(
        pos2(handle_x, track.center().y),
        handle_radius,
        if pressed { Color32::WHITE } else { TEXT },
    );
    painter.circle_stroke(
        pos2(handle_x, track.center().y),
        handle_radius,
        Stroke::new(2.0, BG_DARKEST),
    );

    let mut changed = false;
    if hovered {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            *value = (*value * (scroll * 0.0025).exp()).clamp(min, max);
            changed = true;
        }
    }
    if let Some(pointer) = response.interact_pointer_pos()
        && (response.clicked() || response.dragged())
    {
        let x = pointer.x.clamp(track.left(), track.right());
        let t = (x - track.left()) / track.width().max(1.0);
        *value = min * (max / min).powf(t);
        changed = true;
    }
    if response.double_clicked() {
        *value = 80.0;
        changed = true;
    }
    if changed {
        response.mark_changed();
    }
    response
        .on_hover_text(format!("Zoom: {:.0} px/s · doble click = 80", *value))
        .on_hover_cursor(CursorIcon::ResizeHorizontal)
}

fn log_position(value: f32, min: f32, max: f32) -> f32 {
    ((value.clamp(min, max).ln() - min.ln()) / (max.ln() - min.ln())).clamp(0.0, 1.0)
}
