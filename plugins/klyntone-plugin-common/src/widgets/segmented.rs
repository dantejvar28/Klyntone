//! Segmented selector (PAD / BRASS / STRINGS, LAYER I/II, filters).

use egui::{
    Align2, Color32, CornerRadius, Id, Rect, Response, Sense, Stroke, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

use crate::paint;
use crate::theme::{Accent, accent, font_ui_semibold, palette, radius, with_alpha};

/// Horizontal segmented control. Selection is marked with a fill **and** a top
/// bar, so it never depends on color alone.
pub struct Segmented<'a> {
    id: Id,
    options: &'a [&'a str],
    selected: &'a dyn Fn() -> usize,
    on_select: &'a mut dyn FnMut(usize),
    accent: Accent,
    width: Option<f32>,
    height: f32,
}

impl<'a> Segmented<'a> {
    /// Creates a selector. `selected` is clamped to the options length.
    pub fn new(
        id_source: impl std::hash::Hash + std::fmt::Debug,
        options: &'a [&'a str],
        selected: &'a dyn Fn() -> usize,
        on_select: &'a mut dyn FnMut(usize),
    ) -> Self {
        Self {
            id: Id::unique(id_source),
            options,
            selected,
            on_select,
            accent: accent::CYAN,
            width: None,
            height: 24.0,
        }
    }

    /// Accent of the selected cell.
    pub fn accent(mut self, accent: Accent) -> Self {
        self.accent = accent;
        self
    }

    /// Fixed total width. Defaults to `72 × options.len()`.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Control height (24 px by default).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.clamp(18.0, 48.0);
        self
    }

    /// Paints the control.
    pub fn show(self, ui: &mut Ui) -> Response {
        let count = self.options.len().max(1);
        let width = self
            .width
            .unwrap_or_else(|| (count as f32 * 72.0).min(ui.available_width().max(48.0)));
        let (_, rect) = ui.allocate_space(vec2(width, self.height));
        let response = ui.interact(rect, self.id, Sense::click());
        let enabled = ui.is_enabled();

        let mut selected = (self.selected)().min(count - 1);
        let hovered_cell = if enabled && response.hovered() {
            response
                .hover_pos()
                .map(|pointer| segment_at(rect, count, pointer.x))
        } else {
            None
        };

        if enabled {
            let mut next = selected;
            if response.clicked()
                && let Some(pointer) = response.interact_pointer_pos()
            {
                next = segment_at(rect, count, pointer.x);
            }
            if response.has_focus() {
                let keyboard = ui.input(|input| {
                    if input.key_pressed(egui::Key::ArrowRight) {
                        1isize
                    } else if input.key_pressed(egui::Key::ArrowLeft) {
                        -1
                    } else {
                        0
                    }
                });
                if keyboard != 0 {
                    next = (next as isize + keyboard).rem_euclid(count as isize) as usize;
                }
                if ui.input(|input| input.key_pressed(egui::Key::Home)) {
                    next = 0;
                }
                if ui.input(|input| input.key_pressed(egui::Key::End)) {
                    next = count - 1;
                }
            }
            if next != selected {
                (self.on_select)(next);
                selected = next;
            }
        }

        if ui.is_rect_visible(rect) {
            let painter = ui
                .painter()
                .with_clip_rect(ui.clip_rect().intersect(rect.expand(8.0)));
            painter.rect_filled(rect, radius::CONTROL, palette::PANEL);
            painter.rect_stroke(
                rect,
                radius::CONTROL,
                Stroke::new(1.0, palette::LINE),
                egui::StrokeKind::Inside,
            );

            for index in 0..count {
                let cell = cell_rect(rect, count, index);
                let is_selected = index == selected;
                let is_hovered = hovered_cell == Some(index);
                let fill = if !enabled {
                    Color32::TRANSPARENT
                } else if is_selected {
                    with_alpha(self.accent.dark, 165)
                } else if is_hovered {
                    palette::PANEL_HOVER
                } else {
                    Color32::TRANSPARENT
                };
                if fill.a() > 0 {
                    painter.rect_filled(cell.shrink(1.0), cell_radius(index, count), fill);
                }
                if is_selected {
                    let bar = Rect::from_min_size(
                        pos2(cell.left() + 4.0, cell.top() + 1.0),
                        vec2((cell.width() - 8.0).max(2.0), 2.0),
                    );
                    painter.rect_filled(bar, radius::PILL, self.accent.base);
                }
                if index > 0 {
                    painter.line_segment(
                        [cell.left_top(), cell.left_bottom()],
                        Stroke::new(1.0, with_alpha(palette::LINE, 150)),
                    );
                }
                let text = if !enabled {
                    with_alpha(palette::MUTED, 120)
                } else if is_selected {
                    self.accent.light
                } else if is_hovered {
                    palette::TEXT_BRIGHT
                } else {
                    palette::MUTED
                };
                painter.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    self.options[index],
                    font_ui_semibold(9.0),
                    text,
                );
            }

            if response.has_focus() {
                paint::focus_ring(&painter, rect, radius::CONTROL);
            }
        }

        response.widget_info(|| WidgetInfo::labeled(Role::RadioGroup, enabled, "Segmented"));
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        response
    }
}

fn cell_rect(rect: Rect, count: usize, index: usize) -> Rect {
    let count = count.max(1);
    let width = rect.width() / count as f32;
    Rect::from_min_max(
        pos2(rect.left() + width * index as f32, rect.top()),
        pos2(rect.left() + width * (index + 1) as f32, rect.bottom()),
    )
}

fn cell_radius(index: usize, count: usize) -> CornerRadius {
    let count = count.max(1);
    if index == 0 {
        CornerRadius {
            nw: radius::CONTROL,
            sw: radius::CONTROL,
            ne: 0,
            se: 0,
        }
    } else if index + 1 == count {
        CornerRadius {
            nw: 0,
            sw: 0,
            ne: radius::CONTROL,
            se: radius::CONTROL,
        }
    } else {
        CornerRadius::same(0)
    }
}

/// Returns the segment under `x`, clamped to the valid range.
pub fn segment_at(rect: Rect, count: usize, x: f32) -> usize {
    if count == 0 || rect.width() <= f32::EPSILON {
        return 0;
    }
    let t = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    ((t * count as f32).floor() as usize).min(count - 1)
}

/// Rect of one segment.
pub fn segment_rect(rect: Rect, count: usize, index: usize) -> Rect {
    cell_rect(rect, count, index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn rect() -> Rect {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 24.0))
    }

    #[test]
    fn segments_partition_the_track() {
        let r = rect();
        assert_eq!(segment_at(r, 3, -10.0), 0);
        assert_eq!(segment_at(r, 3, 0.0), 0);
        assert_eq!(segment_at(r, 3, 101.0), 1);
        assert_eq!(segment_at(r, 3, 299.0), 2);
        assert_eq!(segment_at(r, 3, 999.0), 2);
        assert_eq!(
            segment_rect(r, 3, 1),
            Rect::from_min_max(pos2(100.0, 0.0), pos2(200.0, 24.0))
        );
    }

    #[test]
    fn degenerate_segment_count_is_safe() {
        assert_eq!(segment_at(rect(), 0, 50.0), 0);
        assert_eq!(segment_rect(rect(), 0, 0).width(), rect().width());
    }
}
