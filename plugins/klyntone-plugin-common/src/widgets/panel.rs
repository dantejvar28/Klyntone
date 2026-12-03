//! Synthwave panels, HUD section headers and neon buttons.

use egui::{
    Align, Align2, Color32, Id, Layout, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::paint;
use crate::theme::{
    Accent, accent, font_data, font_ui_medium, font_ui_semibold, palette, radius, spacing,
    with_alpha,
};
use crate::widgets::shape;

/// Glass card with an 8 px radius, a 94 % gradient fill and a neon halo.
///
/// The panel allocates a fixed `size` (the mockup uses fixed cards) and gives
/// the closure a child UI clipped to the padded content rect. This keeps
/// painting order correct: the background and halo are drawn before the
/// content, never over the labels.
pub struct GlowPanel<'a> {
    accent: Color32,
    size: Vec2,
    padding: Vec2,
    halo: bool,
    title: Option<&'a str>,
    meta: Option<&'a str>,
    index: Option<&'a str>,
    fill_top: Color32,
    fill_bottom: Color32,
}

impl<'a> GlowPanel<'a> {
    /// Creates a panel with `accent` on its border and halo.
    pub fn new(accent: Color32) -> Self {
        Self {
            accent,
            size: vec2(0.0, 160.0),
            padding: paint::panel_padding(),
            halo: true,
            title: None,
            meta: None,
            index: None,
            fill_top: with_alpha(palette::PANEL_TOP, 240),
            fill_bottom: with_alpha(palette::PANEL_BOTTOM, 240),
        }
    }

    /// Panel size. A width of `0` uses the available width.
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }

    /// Convenience for the fixed card widths in the mockup.
    pub fn width(mut self, width: f32) -> Self {
        self.size.x = width;
        self
    }

    /// Panel height.
    pub fn height(mut self, height: f32) -> Self {
        self.size.y = height;
        self
    }

    /// Content padding.
    pub fn padding(mut self, padding: Vec2) -> Self {
        self.padding = padding;
        self
    }

    /// Enables or disables the outer halo.
    pub fn halo(mut self, halo: bool) -> Self {
        self.halo = halo;
        self
    }

    /// Optional HUD header inside the card.
    pub fn title(mut self, title: &'a str) -> Self {
        self.title = Some(title);
        self
    }

    /// Right-aligned header metadata.
    pub fn meta(mut self, meta: &'a str) -> Self {
        self.meta = Some(meta);
        self
    }

    /// Small index shown before the title.
    pub fn index(mut self, index: &'a str) -> Self {
        self.index = Some(index);
        self
    }

    /// Custom gradient stops (defaults to `PANEL_TOP → PANEL_BOTTOM`).
    pub fn fill(mut self, top: Color32, bottom: Color32) -> Self {
        self.fill_top = top;
        self.fill_bottom = bottom;
        self
    }

    /// Paints the card and runs `add` inside its content rect.
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
        let width = if self.size.x > 0.0 {
            self.size.x
        } else {
            ui.available_width()
        };
        let size = vec2(width.max(40.0), self.size.y.max(24.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());

        if ui.is_rect_visible(rect) {
            let painter = ui
                .painter()
                .with_clip_rect(ui.clip_rect().intersect(rect.expand(12.0)));
            if self.halo {
                paint::glow_round_rect(&painter, rect, radius::PANEL, self.accent, 30, 3);
            }
            paint::vertical_gradient(
                &painter,
                rect,
                &[(0.0, self.fill_top), (1.0, self.fill_bottom)],
            );
            paint::top_sheen(&painter, rect, radius::PANEL, 2.0, 14);
            shape::paint_rounded_stroke(
                &painter,
                rect,
                radius::PANEL,
                Stroke::new(1.0, with_alpha(self.accent, 140)),
            );
        }

        let content = rect.shrink2(self.padding);
        let inner = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(content)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.set_clip_rect(content.intersect(ui.clip_rect()));
                    if let Some(title) = self.title {
                        let mut header = SectionHeader::new(title).accent(self.accent);
                        if let Some(meta) = self.meta {
                            header = header.meta(meta);
                        }
                        if let Some(index) = self.index {
                            header = header.index(index);
                        }
                        header.show(ui);
                        ui.add_space(spacing::XS + 2.0);
                    }
                    let result = add(ui);
                    #[cfg(debug_assertions)]
                    {
                        let used = ui.min_rect();
                        debug_assert!(
                            content.expand(1.0).contains_rect(used),
                            "GlowPanel content overflow: used {used:?}, content {content:?}"
                        );
                    }
                    result
                },
            )
            .inner;

        egui::InnerResponse { inner, response }
    }
}

/// HUD section header: accent bar, title, optional index and right metadata.
pub struct SectionHeader<'a> {
    title: &'a str,
    meta: Option<&'a str>,
    index: Option<&'a str>,
    accent: Color32,
    height: f32,
}

impl<'a> SectionHeader<'a> {
    /// Creates a header for `title` (pass it already upper-cased).
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            meta: None,
            index: None,
            accent: palette::CYAN,
            height: 18.0,
        }
    }

    /// Right-aligned metadata in JetBrains Mono.
    pub fn meta(mut self, meta: &'a str) -> Self {
        self.meta = Some(meta);
        self
    }

    /// Small mono index before the title, e.g. `01`.
    pub fn index(mut self, index: &'a str) -> Self {
        self.index = Some(index);
        self
    }

    /// Accent of the leading bar and the underline start.
    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = accent;
        self
    }

    /// Header height (18 px by default).
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(14.0);
        self
    }

    /// Paints the header.
    pub fn show(self, ui: &mut Ui) -> Response {
        let width = ui.available_width().max(40.0);
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return response;
        }

        let painter = ui.painter().with_clip_rect(ui.clip_rect());
        let bar = Rect::from_center_size(
            pos2(rect.left() + 1.0, rect.center().y - 1.0),
            vec2(2.0, (self.height * 0.55).max(8.0)),
        );
        painter.rect_filled(bar, radius::PILL, self.accent);

        let mut x = rect.left() + spacing::SM;
        if let Some(index) = self.index {
            painter.text(
                pos2(x, rect.center().y - 1.0),
                Align2::LEFT_CENTER,
                index,
                font_data(7.5),
                palette::MUTED,
            );
            x += 14.0;
        }

        painter.text(
            pos2(x, rect.center().y - 1.0),
            Align2::LEFT_CENTER,
            self.title,
            font_ui_semibold(10.5),
            palette::TEXT,
        );

        if let Some(meta) = self.meta {
            painter.text(
                pos2(rect.right(), rect.center().y - 1.0),
                Align2::RIGHT_CENTER,
                meta,
                font_data(7.5),
                palette::MUTED,
            );
        }

        let line = Rect::from_min_size(
            pos2(rect.left(), rect.bottom() - 1.0),
            vec2(rect.width(), 1.0),
        );
        paint::horizontal_gradient(
            &painter,
            line,
            &[
                (0.0, with_alpha(self.accent, 130)),
                (0.45, with_alpha(palette::LINE, 180)),
                (1.0, Color32::TRANSPARENT),
            ],
        );
        response
    }
}

/// Neon button with rest, hover, active, selected, focus and disabled states.
pub struct NeonButton<'a> {
    id: Id,
    label: &'a str,
    accent: Accent,
    selected: bool,
    size: Option<Vec2>,
}

impl<'a> NeonButton<'a> {
    /// Creates a button; `id_source` must be unique.
    pub fn new(id_source: impl std::hash::Hash + std::fmt::Debug, label: &'a str) -> Self {
        Self {
            id: Id::unique(id_source),
            label,
            accent: accent::CYAN,
            selected: false,
            size: None,
        }
    }

    /// Accent for hover, active and selected states.
    pub fn accent(mut self, accent: Accent) -> Self {
        self.accent = accent;
        self
    }

    /// Marks the button as selected (adds a top bar, not only color).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Explicit size. Defaults to a measured-looking width and 26 px height.
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = Some(size);
        self
    }

    /// Paints the button.
    pub fn show(self, ui: &mut Ui) -> Response {
        let enabled = ui.is_enabled();
        let size = self.size.unwrap_or_else(|| {
            let measured = self.label.chars().count() as f32 * 6.2 + 24.0;
            vec2(measured.max(54.0), crate::theme::sizes::BUTTON_H)
        });
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (_, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, self.id, sense);

        let hover = if enabled {
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12)
        } else {
            0.0
        };
        let pressed = enabled && response.is_pointer_button_down_on();
        let selected = self.selected;

        let (fill, border, text) = if !enabled {
            (
                palette::PANEL,
                with_alpha(palette::LINE, 128),
                with_alpha(palette::MUTED, 128),
            )
        } else if pressed {
            (
                with_alpha(self.accent.dark, 210),
                self.accent.base,
                self.accent.light,
            )
        } else if selected {
            (
                with_alpha(self.accent.dark, 150),
                self.accent.base,
                self.accent.light,
            )
        } else if hover > 0.01 {
            (
                palette::PANEL_HOVER,
                with_alpha(self.accent.base, (140.0 + 80.0 * hover) as u8),
                palette::TEXT_BRIGHT,
            )
        } else {
            (
                with_alpha(palette::PANEL, 235),
                palette::LINE,
                palette::TEXT,
            )
        };

        if ui.is_rect_visible(rect) {
            let painter = ui
                .painter()
                .with_clip_rect(ui.clip_rect().intersect(rect.expand(8.0)));
            if enabled && (hover > 0.01 || selected) {
                paint::glow_round_rect(
                    &painter,
                    rect,
                    radius::CONTROL,
                    self.accent.base,
                    if selected { 34 } else { (30.0 * hover) as u8 },
                    2,
                );
            }
            painter.rect_filled(rect, radius::CONTROL, fill);
            if !enabled || (!selected && hover < 0.5) {
                paint::top_sheen(&painter, rect, radius::CONTROL, 1.0, 10);
            }
            painter.rect_stroke(
                rect,
                radius::CONTROL,
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );

            if selected {
                // Selection must not rely on color alone: add a top bar.
                let bar = Rect::from_min_size(
                    pos2(rect.left() + 4.0, rect.top()),
                    vec2((rect.width() - 8.0).max(2.0), 2.0),
                );
                painter.rect_filled(bar, radius::PILL, self.accent.base);
            }

            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                self.label,
                font_ui_semibold(9.5),
                text,
            );

            if response.has_focus() {
                paint::focus_ring(&painter, rect, radius::CONTROL);
            }
        }

        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, self.label));
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        response
    }
}

/// Small mono tag (category, AT/MPE, 12 dB/OCT) on a rounded or chamfered chip.
pub struct NeonTag<'a> {
    label: &'a str,
    accent: Accent,
    chamfer: bool,
}

impl<'a> NeonTag<'a> {
    /// Creates a tag.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            accent: accent::CYAN,
            chamfer: false,
        }
    }

    /// Tag accent.
    pub fn accent(mut self, accent: Accent) -> Self {
        self.accent = accent;
        self
    }

    /// Uses the 45° HUD cut instead of the rounded pill.
    pub fn chamfer(mut self, chamfer: bool) -> Self {
        self.chamfer = chamfer;
        self
    }

    /// Paints the tag without allocating interaction.
    pub fn show(self, ui: &mut Ui) -> Response {
        let width = self.label.chars().count() as f32 * 5.6 + 14.0;
        let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter().with_clip_rect(ui.clip_rect());
        let fill = with_alpha(self.accent.dark, 90);
        let border = Stroke::new(1.0, with_alpha(self.accent.base, 170));
        if self.chamfer {
            shape::paint_chamfer(&painter, rect, 4.0, fill, border);
        } else {
            painter.rect_filled(rect, radius::PILL, fill);
            painter.rect_stroke(rect, radius::PILL, border, egui::StrokeKind::Inside);
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.label,
            font_ui_medium(7.5),
            self.accent.light,
        );
        response
    }
}

/// Thin neon rule used between the header and the body.
pub fn neon_rule(ui: &mut Ui, accent: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint::horizontal_gradient(
            ui.painter(),
            rect,
            &[
                (0.0, Color32::TRANSPARENT),
                (0.2, with_alpha(accent, 120)),
                (0.5, with_alpha(palette::LINE, 220)),
                (0.8, with_alpha(accent, 120)),
                (1.0, Color32::TRANSPARENT),
            ],
        );
    }
}

/// Text shared by the wordmark row of the gallery and the editor.
pub fn wordmark(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(subtitle)
                    .font(font_data(7.0))
                    .color(palette::MUTED),
            );
            ui.label(
                egui::RichText::new(title)
                    .font(crate::theme::font_wordmark(22.0))
                    .color(palette::TEXT_BRIGHT),
            );
        });
    });
}

/// Compact preset well with a chamfered edge and mono metadata.
pub fn preset_box(ui: &mut Ui, category: &str, name: &str, position: &str) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width().max(180.0), 38.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(ui.clip_rect());
        shape::paint_chamfer(
            &painter,
            rect,
            4.0,
            palette::WELL,
            Stroke::new(1.0, palette::LINE),
        );
        painter.text(
            pos2(rect.left() + 12.0, rect.top() + 9.0),
            Align2::LEFT_CENTER,
            position,
            font_data(7.0),
            palette::MUTED,
        );
        painter.text(
            pos2(rect.left() + 12.0, rect.top() + 25.0),
            Align2::LEFT_CENTER,
            name,
            font_ui_medium(13.0),
            palette::TEXT_BRIGHT,
        );
        painter.text(
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            category,
            font_data(8.0),
            palette::CYAN,
        );
    }
    response
}
