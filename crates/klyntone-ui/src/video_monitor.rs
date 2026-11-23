use egui::{Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::theme::{ACCENT, TEXT, TEXT_DIM};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoPanelPosition {
    Bottom,
    Top,
    Right,
    Left,
    #[default]
    Hidden,
}

impl VideoPanelPosition {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bottom => "Abajo",
            Self::Top => "Arriba",
            Self::Right => "Derecha",
            Self::Left => "Izquierda",
            Self::Hidden => "Oculto",
        }
    }

    pub fn all() -> [Self; 5] {
        [
            Self::Bottom,
            Self::Top,
            Self::Right,
            Self::Left,
            Self::Hidden,
        ]
    }
}

#[derive(Debug, Clone)]
pub struct VideoMonitor {
    pub position: VideoPanelPosition,
    pub maximized: bool,
    pub last_frame_size: Option<(u32, u32)>,
    pub last_frame_time: f64,
    /// When true the monitor stays black instead of drawing the test pattern
    /// (used when the playhead is past the end of the video asset).
    pub blank: bool,
}

impl Default for VideoMonitor {
    fn default() -> Self {
        Self {
            position: VideoPanelPosition::Bottom,
            maximized: false,
            last_frame_size: None,
            last_frame_time: 0.0,
            blank: false,
        }
    }
}

impl VideoMonitor {
    pub fn set_frame(&mut self, width: u32, height: u32, time: f64) {
        self.last_frame_size = Some((width, height));
        self.last_frame_time = time;
        self.blank = false;
    }

    /// Forces the monitor to render a black frame, for example past the end of
    /// the video asset where no real frame exists.
    pub fn set_blank(&mut self) {
        self.last_frame_size = None;
        self.blank = true;
    }

    /// Draws the monitor inside the current ui. The caller is responsible for
    /// placing it in a root-level panel; this widget never creates its own
    /// window.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        texture: Option<&egui::TextureHandle>,
        timecode: &str,
        playing: bool,
    ) {
        let available = ui.available_size();
        if available.x < 20.0 || available.y < 20.0 {
            return;
        }
        let (response, painter) = ui.allocate_painter(available, Sense::hover());
        let rect = response.rect;
        painter.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);

        let content = rect.shrink(2.0);
        if let Some(texture) = texture {
            let size = texture.size_vec2();
            let scale = (content.width() / size.x)
                .min(content.height() / size.y)
                .max(0.01);
            let draw_size = size * scale;
            let image_rect = Rect::from_center_size(content.center(), draw_size);
            painter.image(
                texture.id(),
                image_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.rect_stroke(
                image_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, Color32::from_white_alpha(30)),
                egui::StrokeKind::Inside,
            );
        } else if !self.blank {
            self.paint_test_pattern(&painter, content);
        }

        // Overlay timecode.
        let bar = Rect::from_min_max(
            pos2(rect.left() + 8.0, rect.bottom() - 26.0),
            pos2(rect.left() + 150.0, rect.bottom() - 8.0),
        );
        painter.rect_filled(bar, CornerRadius::same(4), Color32::from_black_alpha(150));
        painter.text(
            bar.center(),
            Align2::CENTER_CENTER,
            timecode,
            FontId::monospace(13.0),
            TEXT,
        );

        if playing {
            painter.circle_filled(pos2(rect.right() - 18.0, rect.bottom() - 17.0), 5.0, ACCENT);
        }

        if let Some((width, height)) = self.last_frame_size {
            painter.text(
                pos2(rect.right() - 8.0, rect.top() + 8.0),
                Align2::RIGHT_TOP,
                format!("{width}×{height}"),
                FontId::monospace(11.0),
                Color32::from_white_alpha(170),
            );
        }

        // A subtle frame so the panel remains visible over a dark timeline.
        painter.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_white_alpha(22)),
            egui::StrokeKind::Inside,
        );
    }

    fn paint_test_pattern(&self, painter: &egui::Painter, rect: Rect) {
        painter.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(11, 13, 17));

        // Very subtle checker, like a video monitor backdrop.
        let cell = 32.0;
        let cols = (rect.width() / cell).ceil() as usize + 1;
        let rows = (rect.height() / cell).ceil() as usize + 1;
        for y in 0..rows {
            for x in 0..cols {
                if (x + y) % 2 == 0 {
                    continue;
                }
                let tile = Rect::from_min_size(
                    pos2(rect.left() + x as f32 * cell, rect.top() + y as f32 * cell),
                    vec2(cell, cell),
                );
                painter.rect_filled(tile, CornerRadius::ZERO, Color32::from_rgb(14, 16, 21));
            }
        }

        let center = rect.center();
        let radius = (rect.width().min(rect.height()) * 0.18).max(18.0);
        let stroke = Color32::from_rgb(62, 101, 119);
        painter.circle_stroke(center, radius, Stroke::new(1.5, stroke));
        painter.circle_stroke(
            center,
            radius * 0.58,
            Stroke::new(1.0, stroke.gamma_multiply(0.7)),
        );
        painter.line_segment(
            [
                pos2(center.x - radius, center.y),
                pos2(center.x + radius, center.y),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(25)),
        );
        painter.line_segment(
            [
                pos2(center.x, center.y - radius),
                pos2(center.x, center.y + radius),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(25)),
        );

        let side_radius = radius * 0.62;
        let left_center = pos2(center.x - radius * 2.35, center.y);
        let right_center = pos2(center.x + radius * 2.35, center.y);
        painter.circle_stroke(left_center, side_radius, Stroke::new(1.2, stroke));
        painter.circle_stroke(
            left_center,
            side_radius * 0.6,
            Stroke::new(1.0, stroke.gamma_multiply(0.65)),
        );
        painter.circle_stroke(right_center, side_radius, Stroke::new(1.2, stroke));
        painter.circle_stroke(
            right_center,
            side_radius * 0.6,
            Stroke::new(1.0, stroke.gamma_multiply(0.65)),
        );
        painter.circle_filled(
            pos2(
                right_center.x + side_radius * 0.45,
                right_center.y + side_radius * 0.6,
            ),
            2.2,
            Color32::from_rgb(96, 170, 194),
        );

        painter.text(
            pos2(center.x, center.y - radius * 1.55),
            Align2::CENTER_CENTER,
            "Importá un video para previsualizarlo",
            FontId::proportional(11.0),
            TEXT_DIM,
        );
        painter.text(
            pos2(center.x, rect.bottom() - 18.0),
            Align2::CENTER_CENTER,
            "MONITOR DE VIDEO",
            FontId::proportional(10.0),
            TEXT_DIM,
        );
        painter.text(
            pos2(rect.left() + 10.0, rect.top() + 8.0),
            Align2::LEFT_TOP,
            "KLYNTONE",
            FontId::proportional(10.0),
            TEXT_DIM,
        );
    }
}
