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
}

impl Default for VideoMonitor {
    fn default() -> Self {
        Self {
            position: VideoPanelPosition::Bottom,
            maximized: false,
            last_frame_size: None,
            last_frame_time: 0.0,
        }
    }
}

impl VideoMonitor {
    pub fn set_frame(&mut self, width: u32, height: u32, time: f64) {
        self.last_frame_size = Some((width, height));
        self.last_frame_time = time;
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
        } else {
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
            FontId::monospace(12.0),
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
                FontId::monospace(10.0),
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
        painter.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(12, 14, 18));

        let cols = 16;
        let rows = 9;
        let cell = vec2(rect.width() / cols as f32, rect.height() / rows as f32);
        for y in 0..rows {
            for x in 0..cols {
                let shade = if (x + y) % 2 == 0 { 20 } else { 26 };
                let r = Rect::from_min_size(
                    pos2(
                        rect.left() + x as f32 * cell.x,
                        rect.top() + y as f32 * cell.y,
                    ),
                    cell,
                );
                painter.rect_filled(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgb(shade, shade + 3, shade + 8),
                );
            }
        }

        let center = rect.center();
        let radius = (rect.width().min(rect.height()) * 0.28).max(12.0);
        painter.circle_stroke(center, radius, Stroke::new(2.0, ACCENT.gamma_multiply(0.7)));
        painter.circle_stroke(
            center,
            radius * 0.65,
            Stroke::new(1.0, ACCENT.gamma_multiply(0.45)),
        );
        painter.line_segment(
            [
                pos2(center.x - radius, center.y),
                pos2(center.x + radius, center.y),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(40)),
        );
        painter.line_segment(
            [
                pos2(center.x, center.y - radius),
                pos2(center.x, center.y + radius),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(40)),
        );
        painter.text(
            pos2(center.x, center.y + radius + 22.0),
            Align2::CENTER_CENTER,
            "MONITOR DE VIDEO",
            FontId::proportional(12.0),
            TEXT_DIM,
        );
        painter.text(
            pos2(center.x, center.y - radius - 26.0),
            Align2::CENTER_CENTER,
            "Importá un video para previsualizarlo",
            FontId::proportional(11.0),
            TEXT_DIM.gamma_multiply(0.8),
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
