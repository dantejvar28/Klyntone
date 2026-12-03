//! Aftertouch bars and stereo peak meter.

use egui::{Align2, CornerRadius, Id, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

use crate::paint;
use crate::theme::{font_data, palette, radius, with_alpha};
use crate::widgets::leds::VOICES;

/// Eight fixed aftertouch bars, one per physical voice.
pub struct AftertouchBars<'a> {
    values: &'a dyn Fn(usize) -> f32,
    size: f32,
    gap: f32,
    cycle: bool,
}

impl<'a> AftertouchBars<'a> {
    /// Creates the bar row.
    pub fn new(values: &'a dyn Fn(usize) -> f32) -> Self {
        Self {
            values,
            size: 14.0,
            gap: 8.0,
            cycle: false,
        }
    }

    /// Bar size (14 px by default).
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.clamp(8.0, 32.0);
        self
    }

    /// Space between bars.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.clamp(2.0, 24.0);
        self
    }

    /// Cycles cyan / magenta / amber per voice (synthwave §16.3).
    pub fn cycle(mut self, cycle: bool) -> Self {
        self.cycle = cycle;
        self
    }

    /// Paints the bars.
    pub fn show(self, ui: &mut Ui) -> Response {
        let width = self.size + self.gap * (VOICES.saturating_sub(1)) as f32;
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.size), Sense::hover());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter().with_clip_rect(ui.clip_rect());
            for index in 0..VOICES {
                let left = rect.left() + index as f32 * self.gap;
                let track = Rect::from_min_size(pos2(left, rect.top()), vec2(self.size, self.size));
                painter.rect_filled(track, CornerRadius::same(2), with_alpha(palette::LINE, 150));
                painter.rect_stroke(
                    track,
                    CornerRadius::same(2),
                    Stroke::new(1.0, with_alpha(palette::LINE, 220)),
                    egui::StrokeKind::Inside,
                );
                let value = (self.values)(index).clamp(0.0, 1.0);
                if value > 0.001 {
                    let fill = bar_fill_rect(track, value);
                    let (bottom, top) = if self.cycle {
                        match index % 3 {
                            0 => (palette::CYAN_DARK, palette::CYAN_LIGHT),
                            1 => (palette::MAGENTA_DARK, palette::MAGENTA_LIGHT),
                            _ => (palette::AMBER, palette::AMBER_LIGHT),
                        }
                    } else {
                        (palette::AFTERTOUCH[0], palette::AFTERTOUCH[1])
                    };
                    paint::vertical_gradient(&painter, fill, &[(0.0, top), (1.0, bottom)]);
                    if value > 0.85 {
                        paint::glow_round_rect(
                            &painter,
                            track,
                            2,
                            top,
                            ((value - 0.85) / 0.15 * 45.0) as u8,
                            2,
                        );
                    }
                }
            }
        }
        response
    }
}

/// Height of the fill inside an aftertouch bar.
pub fn bar_fill_rect(track: Rect, value: f32) -> Rect {
    let value = value.clamp(0.0, 1.0);
    Rect::from_min_max(
        pos2(track.left(), track.bottom() - track.height() * value),
        track.right_bottom(),
    )
}

/// Converts a dB level in `-60..0` to a normalized meter height.
pub fn db_to_norm(db: f32) -> f32 {
    ((db.clamp(-60.0, 0.0) + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Converts a normalized meter height to dB.
pub fn norm_to_db(norm: f32) -> f32 {
    norm.clamp(0.0, 1.0) * 60.0 - 60.0
}

#[derive(Clone, Copy, Default)]
struct MeterState {
    peak_left: f32,
    peak_right: f32,
}

/// Two-bar stereo meter with scale, peak hold and click-to-reset peaks.
pub struct StereoMeter {
    id: Id,
    levels_db: (f32, f32),
    height: f32,
    scale: bool,
}

impl StereoMeter {
    /// Creates a meter for the given L/R dB levels.
    pub fn new(id_source: impl std::hash::Hash + std::fmt::Debug, levels_db: (f32, f32)) -> Self {
        Self {
            id: Id::unique(id_source),
            levels_db,
            height: 130.0,
            scale: true,
        }
    }

    /// Bar height (130 px by default).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.clamp(40.0, 400.0);
        self
    }

    /// Shows or hides the 0 / -6 / -12 / -30 / -60 scale.
    pub fn scale(mut self, scale: bool) -> Self {
        self.scale = scale;
        self
    }

    /// Paints the meter.
    pub fn show(self, ui: &mut Ui) -> Response {
        let bar_width = 10.0;
        let gap = 4.0;
        let scale_width = if self.scale { 30.0 } else { 0.0 };
        let width = bar_width * 2.0 + gap + scale_width;
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height), Sense::click());
        let enabled = ui.is_enabled();

        let left = db_to_norm(self.levels_db.0);
        let right = db_to_norm(self.levels_db.1);
        let mut state = ui
            .data(|data| data.get_temp::<MeterState>(self.id))
            .unwrap_or_default();
        let dt = ui.input(|input| input.stable_dt).clamp(0.0, 0.1);
        let decay = 20.0 / self.height.max(1.0) * dt;
        state.peak_left = (state.peak_left - decay).max(left).clamp(0.0, 1.0);
        state.peak_right = (state.peak_right - decay).max(right).clamp(0.0, 1.0);
        if response.clicked() {
            state.peak_left = left;
            state.peak_right = right;
        }
        ui.data_mut(|data| data.insert_temp(self.id, state));

        if ui.is_rect_visible(rect) {
            let painter = ui.painter().with_clip_rect(ui.clip_rect());
            let left_track =
                Rect::from_min_size(pos2(rect.left(), rect.top()), vec2(bar_width, self.height));
            let right_track = Rect::from_min_size(
                pos2(rect.left() + bar_width + gap, rect.top()),
                vec2(bar_width, self.height),
            );
            paint_bar(&painter, left_track, left, state.peak_left, enabled);
            paint_bar(&painter, right_track, right, state.peak_right, enabled);

            if self.scale {
                let scale_x = right_track.right() + 7.0;
                for (db, label) in [
                    (0.0, "0"),
                    (-6.0, "-6"),
                    (-12.0, "-12"),
                    (-30.0, "-30"),
                    (-60.0, "-60"),
                ] {
                    let t = db_to_norm(db);
                    let y = left_track.bottom() - left_track.height() * t;
                    painter.line_segment(
                        [pos2(scale_x, y), pos2(scale_x + 3.0, y)],
                        Stroke::new(1.0, with_alpha(palette::LINE_BRIGHT, 160)),
                    );
                    painter.text(
                        pos2(scale_x + 5.0, y),
                        Align2::LEFT_CENTER,
                        label,
                        font_data(6.5),
                        palette::MUTED,
                    );
                }
            }

            if response.has_focus() {
                paint::focus_ring(&painter, rect, radius::CONTROL);
            }
        }

        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        }
        response
    }
}

fn paint_bar(painter: &egui::Painter, track: Rect, level: f32, peak: f32, enabled: bool) {
    painter.rect_filled(track, CornerRadius::same(3), palette::WELL);
    if level > 0.001 {
        let fill = Rect::from_min_max(
            pos2(track.left(), track.bottom() - track.height() * level),
            track.right_bottom(),
        );
        let dim = if enabled { 255 } else { 130 };
        let stops = [
            (0.0, palette::METER[3]),
            (0.10, palette::METER[3]),
            (0.22, palette::METER[2]),
            (0.55, palette::METER[1]),
            (1.0, palette::METER[0]),
        ];
        let mut scaled = [(0.0, egui::Color32::TRANSPARENT); 5];
        for (index, (t, color)) in stops.into_iter().enumerate() {
            scaled[index] = (t, with_alpha(color, dim));
        }
        paint::vertical_gradient(painter, fill, &scaled);
    }
    if peak > 0.001 {
        let y = track.bottom() - track.height() * peak;
        painter.line_segment(
            [pos2(track.left(), y), pos2(track.right(), y)],
            Stroke::new(1.0, palette::MIST),
        );
    }
    painter.rect_stroke(
        track,
        CornerRadius::same(3),
        Stroke::new(1.0, with_alpha(palette::LINE, 190)),
        egui::StrokeKind::Inside,
    );
}

/// Default meter width, useful for tiling the master card.
pub const METER_WIDTH: f32 = 54.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_mapping_is_monotonic_and_clamped() {
        assert_eq!(db_to_norm(-60.0), 0.0);
        assert_eq!(db_to_norm(0.0), 1.0);
        assert_eq!(db_to_norm(-100.0), 0.0);
        assert_eq!(db_to_norm(12.0), 1.0);
        assert!((db_to_norm(-30.0) - 0.5).abs() < 1e-6);
        assert!((norm_to_db(0.5) + 30.0).abs() < 1e-6);
    }

    #[test]
    fn aftertouch_fill_grows_from_the_bottom() {
        let track = Rect::from_min_size(pos2(10.0, 20.0), vec2(14.0, 14.0));
        assert_eq!(bar_fill_rect(track, 0.0).height(), 0.0);
        assert_eq!(bar_fill_rect(track, 1.0).height(), 14.0);
        let half = bar_fill_rect(track, 0.5);
        assert!((half.height() - 7.0).abs() < 1e-5);
        assert_eq!(half.bottom(), track.bottom());
    }
}
