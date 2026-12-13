//! Small automation curve editor used by the effect editor window.

use egui::{Align2, Color32, CornerRadius, FontId, Sense, Stroke, Ui, pos2, vec2};
use klyntone_core::AutomationLane;
use klyntone_i18n::{TextKey, tr, tr_fmt};

use klyntone_ui::theme::{ACCENT, ACCENT_WARM, BG_DARKEST, GRID, GRID_FAINT, TEXT_DIM};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationEditorAction {
    None,
    Changed,
    Delete,
}

#[derive(Debug, Default)]
pub struct AutomationEditorState {
    drag_index: Option<usize>,
}

impl AutomationEditorState {
    pub fn reset_drag(&mut self) {
        self.drag_index = None;
    }
}

/// Draws and edits `lane` in the caller's UI.
pub fn show_automation_curve(
    ui: &mut Ui,
    lane: &mut AutomationLane,
    duration_beats: f64,
    state: &mut AutomationEditorState,
) -> AutomationEditorAction {
    let mut action = AutomationEditorAction::None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!(
                "{} · {:.2} .. {:.2} {}",
                lane.name, lane.min, lane.max, lane.unit
            ))
            .small()
            .color(TEXT_DIM),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr(TextKey::ModAutomationDeleteLane)).clicked() {
                action = AutomationEditorAction::Delete;
            }
        });
    });
    let duration = duration_beats.max(1.0);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 250.0), Sense::click_and_drag());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), BG_DARKEST);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, GRID),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(10.0);
    if inner.width() < 40.0 || inner.height() < 40.0 {
        return action;
    }
    let min = if lane.max > lane.min { lane.min } else { 0.0 };
    let max = if lane.max > lane.min { lane.max } else { 1.0 };
    let beat_to_x = |beat: f64| -> f32 {
        inner.left() + (beat / duration).clamp(0.0, 1.0) as f32 * inner.width()
    };
    let value_to_y = |value: f32| -> f32 {
        let t = ((value - min) / (max - min)).clamp(0.0, 1.0);
        inner.bottom() - t * inner.height()
    };
    let y_to_value = |y: f32| -> f32 {
        let t = ((inner.bottom() - y) / inner.height()).clamp(0.0, 1.0);
        min + t * (max - min)
    };
    let x_to_beat = |x: f32| -> f64 {
        (((x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64 * duration)
            .clamp(0.0, duration)
    };

    for beat in 0..=(duration.ceil() as i64) {
        let x = beat_to_x(beat as f64);
        let bar = beat % 4 == 0;
        painter.line_segment(
            [pos2(x, inner.top()), pos2(x, inner.bottom())],
            Stroke::new(1.0, if bar { GRID } else { GRID_FAINT }),
        );
        if bar {
            painter.text(
                pos2(x + 3.0, inner.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{}", beat / 4 + 1),
                FontId::monospace(9.0),
                TEXT_DIM,
            );
        }
    }
    painter.text(
        pos2(inner.left() + 2.0, inner.top() + 2.0),
        Align2::LEFT_BOTTOM,
        format!("{max:.2}"),
        FontId::monospace(9.0),
        TEXT_DIM,
    );
    painter.text(
        pos2(inner.left() + 2.0, inner.bottom() - 2.0),
        Align2::LEFT_TOP,
        format!("{min:.2}"),
        FontId::monospace(9.0),
        TEXT_DIM,
    );

    if !lane.points.is_empty() {
        let mut points = Vec::with_capacity(lane.points.len() + 2);
        points.push(pos2(
            inner.left(),
            value_to_y(lane.value_at(0.0).unwrap_or(lane.default)),
        ));
        for point in &lane.points {
            points.push(pos2(beat_to_x(point.beat), value_to_y(point.value)));
        }
        points.push(pos2(
            inner.right(),
            value_to_y(lane.value_at(duration).unwrap_or(lane.default)),
        ));
        painter.add(egui::Shape::line(points, Stroke::new(1.8, ACCENT_WARM)));
        for (index, point) in lane.points.iter().enumerate() {
            let center = pos2(beat_to_x(point.beat), value_to_y(point.value));
            let selected = state.drag_index == Some(index);
            painter.circle_filled(
                center,
                if selected { 6.0 } else { 4.5 },
                if selected { Color32::WHITE } else { ACCENT },
            );
            painter.circle_stroke(center, 6.0, Stroke::new(1.0, Color32::BLACK));
        }
    }

    let pointer = response.hover_pos();
    let nearest = pointer.and_then(|pointer| {
        lane.points
            .iter()
            .enumerate()
            .map(|(index, point)| {
                let center = pos2(beat_to_x(point.beat), value_to_y(point.value));
                (index, center.distance(pointer))
            })
            .filter(|(_, distance)| *distance <= 10.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    });
    if let Some(pointer) = pointer {
        if let Some(index) = nearest {
            ui.output_mut(|output| output.cursor_icon = egui::CursorIcon::Grab);
            if response.drag_started() {
                state.drag_index = Some(index);
            }
        } else if inner.contains(pointer) {
            ui.output_mut(|output| output.cursor_icon = egui::CursorIcon::Crosshair);
        }
    }
    if response.secondary_clicked()
        && let Some(pointer) = response.interact_pointer_pos()
        && inner.contains(pointer)
    {
        let beat = x_to_beat(pointer.x);
        if lane.remove_point_near(beat, 0.2) {
            state.reset_drag();
            action = AutomationEditorAction::Changed;
        }
    }
    if response.clicked()
        && let Some(pointer) = response.interact_pointer_pos()
        && inner.contains(pointer)
        && nearest.is_none()
    {
        let beat = x_to_beat(pointer.x);
        let value = y_to_value(pointer.y);
        if lane.set_point(beat, value) {
            state.drag_index = lane
                .points
                .iter()
                .position(|point| (point.beat - beat).abs() <= 1e-6);
            action = AutomationEditorAction::Changed;
        }
    }
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
        && let Some(index) = state.drag_index
        && index < lane.points.len()
    {
        let mut beat = x_to_beat(pointer.x);
        let value = y_to_value(pointer.y);
        let lower = index
            .checked_sub(1)
            .and_then(|previous| lane.points.get(previous))
            .map(|point| point.beat + 1e-4)
            .unwrap_or(0.0);
        let upper = lane
            .points
            .get(index + 1)
            .map(|point| point.beat - 1e-4)
            .unwrap_or(duration);
        beat = beat.clamp(lower, upper.max(lower));
        lane.points[index] = klyntone_core::AutomationPoint { beat, value };
        action = AutomationEditorAction::Changed;
    }
    if response.drag_stopped() {
        state.reset_drag();
    }
    if action == AutomationEditorAction::None && !lane.points.is_empty() {
        let count = lane.points.len().to_string();
        painter.text(
            pos2(inner.right() - 2.0, inner.bottom() - 2.0),
            Align2::RIGHT_BOTTOM,
            tr_fmt(TextKey::ModAutomationPointCount, &[("count", &count)]),
            FontId::monospace(9.0),
            TEXT_DIM,
        );
    }
    action
}

/// Maps a value to a normalized 0..1 position; useful for tests and custom paint.
#[cfg(test)]
pub fn normalized_value(value: f32, min: f32, max: f32) -> f32 {
    if max <= min {
        0.0
    } else {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_normalization_handles_ranges() {
        assert_eq!(normalized_value(0.0, 0.0, 10.0), 0.0);
        assert_eq!(normalized_value(5.0, 0.0, 10.0), 0.5);
        assert_eq!(normalized_value(20.0, 0.0, 10.0), 1.0);
        assert_eq!(normalized_value(1.0, 2.0, 2.0), 0.0);
    }
}
