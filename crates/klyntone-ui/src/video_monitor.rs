use egui::{Align2, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use klyntone_i18n::{TextKey, tr};
use serde::{Deserialize, Serialize};

use crate::theme::{font_data, font_ui, font_ui_semibold, palette, radius};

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
            Self::Bottom => tr(TextKey::UiVideoBottom),
            Self::Top => tr(TextKey::UiVideoTop),
            Self::Right => tr(TextKey::UiVideoRight),
            Self::Left => tr(TextKey::UiVideoLeft),
            Self::Hidden => tr(TextKey::UiVideoHidden),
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
        // §7.11: the well is `n0` with an 8px radius; no colored frames.
        painter.rect_filled(rect, CornerRadius::same(radius::PANEL), palette::N0);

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
                palette::N9,
            );
        } else if !self.blank {
            self.paint_test_pattern(&painter, content);
        }

        // §7.11: timecode in a 12px mono chip on `n1`, bottom-left corner.
        let chip = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.bottom() - 30.0),
            vec2(128.0, 22.0),
        );
        painter.rect_filled(chip, CornerRadius::same(radius::CONTROL), palette::N1);
        painter.text(
            pos2(chip.left() + 8.0, chip.center().y),
            Align2::LEFT_CENTER,
            timecode,
            font_data(12.0),
            palette::N9,
        );

        if playing {
            painter.circle_filled(
                pos2(rect.right() - 18.0, rect.bottom() - 19.0),
                5.0,
                palette::A500,
            );
        }

        if let Some((width, height)) = self.last_frame_size {
            painter.text(
                pos2(rect.right() - 8.0, rect.top() + 8.0),
                Align2::RIGHT_TOP,
                format!("{width}×{height}"),
                font_data(11.0),
                palette::N7,
            );
        }
    }

    fn paint_test_pattern(&self, painter: &egui::Painter, rect: Rect) {
        let center = rect.center();

        // §7.11: 48px illustration, `n6` stroke and a single `a500` accent.
        let body = Rect::from_min_size(pos2(center.x - 24.0, center.y - 24.0), vec2(34.0, 26.0));
        painter.rect_stroke(
            body,
            CornerRadius::same(radius::CONTROL),
            Stroke::new(1.5, palette::N6),
            StrokeKind::Inside,
        );
        let lens_top = pos2(body.right() + 1.0, body.center().y - 8.0);
        let lens_bottom = pos2(body.right() + 1.0, body.center().y + 8.0);
        let lens_tip = pos2(body.right() + 14.0, body.center().y);
        painter.line_segment([lens_top, lens_tip], Stroke::new(1.5, palette::N6));
        painter.line_segment([lens_bottom, lens_tip], Stroke::new(1.5, palette::N6));
        painter.line_segment([lens_top, lens_bottom], Stroke::new(1.5, palette::N6));
        painter.circle_filled(
            pos2(body.left() + 9.0, body.top() + 9.0),
            3.0,
            palette::A500,
        );

        painter.text(
            pos2(center.x, center.y + 18.0),
            Align2::CENTER_CENTER,
            tr(TextKey::UiVideoImportHint),
            font_ui(11.0),
            palette::N7,
        );
        painter.text(
            pos2(center.x, rect.bottom() - 18.0),
            Align2::CENTER_CENTER,
            tr(TextKey::UiVideoMonitorTitle),
            font_ui_semibold(10.0),
            palette::N7,
        );
    }
}
