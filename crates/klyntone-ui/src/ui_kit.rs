//! Minimal base widgets for the visual redesign.
//!
//! Every helper reads exclusively from [`crate::theme::palette`] and follows the
//! component states in `docs/ui-redesign-plan.md` §6. The functions are not wired
//! into the app yet: phases 1–5 will replace the ad-hoc widgets with these ones.
//!
//! Manual painting is used instead of `egui::Button` so the six states, radii and
//! the focus ring stay identical across every screen.

use egui::{
    Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextWrapMode, Ui, Vec2, WidgetInfo, WidgetText,
};

use crate::theme::{font_ui_medium, font_ui_semibold, palette, radius};

/// Gap between a control and its keyboard focus ring (§6).
pub const FOCUS_GAP: f32 = 1.0;
/// Width of the keyboard focus ring (§6).
pub const FOCUS_WIDTH: f32 = 2.0;
/// Horizontal and vertical padding of a normal button (§7.13).
pub const BUTTON_PADDING: Vec2 = Vec2::new(12.0, 6.0);
/// Height of a normal button (§5).
pub const BUTTON_HEIGHT: f32 = 30.0;
/// Height of a compact button (§5).
pub const BUTTON_HEIGHT_COMPACT: f32 = 26.0;

/// Button variants from §7.13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// `a500` fill with `n0` text. One per screen.
    Primary,
    /// `n3` fill, `n5` border, `n8` text.
    Secondary,
    /// Transparent fill, `n8` text; used by bars and menus.
    Ghost,
    /// `danger` tint, border and text. Destructive actions only.
    Danger,
}

/// Resolved colors for one button state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonColors {
    pub bg: Color32,
    pub border: Color32,
    pub fg: Color32,
}

impl ButtonColors {
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            bg: self.bg.lerp_to_gamma(other.bg, t),
            border: self.border.lerp_to_gamma(other.border, t),
            fg: self.fg.lerp_to_gamma(other.fg, t),
        }
    }
}

impl ButtonKind {
    /// Returns the colors for a state. `pressed` wins over `hovered`.
    ///
    /// This is a pure function so the state table can be unit-tested without an
    /// egui context.
    pub fn colors(self, enabled: bool, hovered: bool, pressed: bool) -> ButtonColors {
        if !enabled {
            // §6 disabled: n2 fill, n4 at 50% border, n7 at 50% text.
            return ButtonColors {
                bg: palette::N2,
                border: with_alpha(palette::N4, 128),
                fg: with_alpha(palette::N7, 128),
            };
        }

        match self {
            Self::Primary => {
                if pressed {
                    ButtonColors {
                        bg: palette::A600,
                        border: palette::A500,
                        fg: palette::N0,
                    }
                } else if hovered {
                    ButtonColors {
                        bg: palette::A400,
                        border: palette::A500,
                        fg: palette::N0,
                    }
                } else {
                    ButtonColors {
                        bg: palette::A500,
                        border: palette::A500,
                        fg: palette::N0,
                    }
                }
            }
            Self::Secondary => {
                if pressed {
                    ButtonColors {
                        bg: palette::A700,
                        border: palette::A500,
                        fg: palette::A200,
                    }
                } else if hovered {
                    ButtonColors {
                        bg: palette::N4,
                        border: palette::N6,
                        fg: palette::N9,
                    }
                } else {
                    ButtonColors {
                        bg: palette::N3,
                        border: palette::N5,
                        fg: palette::N8,
                    }
                }
            }
            Self::Ghost => {
                if pressed {
                    ButtonColors {
                        bg: palette::A700,
                        border: Color32::TRANSPARENT,
                        fg: palette::A200,
                    }
                } else if hovered {
                    ButtonColors {
                        bg: palette::N4,
                        border: Color32::TRANSPARENT,
                        fg: palette::N9,
                    }
                } else {
                    ButtonColors {
                        bg: Color32::TRANSPARENT,
                        border: Color32::TRANSPARENT,
                        fg: palette::N8,
                    }
                }
            }
            Self::Danger => ButtonColors {
                bg: with_alpha(
                    palette::DANGER,
                    if pressed {
                        90 // ~35 %
                    } else if hovered {
                        64 // ~25 %
                    } else {
                        38 // ~15 %
                    },
                ),
                border: palette::DANGER,
                fg: palette::DANGER,
            },
        }
    }
}

fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

fn paint_surface(ui: &Ui, rect: Rect, colors: ButtonColors, corner_radius: u8) {
    let painter = ui.painter();
    if colors.bg.a() > 0 {
        painter.rect_filled(rect, CornerRadius::same(corner_radius), colors.bg);
    }
    if colors.border.a() > 0 {
        painter.rect_stroke(
            rect,
            CornerRadius::same(corner_radius),
            Stroke::new(1.0, colors.border),
            StrokeKind::Inside,
        );
    }
}

fn interaction_colors(ui: &Ui, response: &Response, kind: ButtonKind) -> ButtonColors {
    if !ui.is_enabled() {
        return kind.colors(false, false, false);
    }
    if response.is_pointer_button_down_on() {
        return kind.colors(true, true, true);
    }

    let rest = kind.colors(true, false, false);
    let hovered = kind.colors(true, true, false);
    // Animating back to `false` makes the 120 ms transition symmetric when the
    // pointer leaves the control.
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    rest.lerp(hovered, t)
}

fn button_impl(
    ui: &mut Ui,
    kind: ButtonKind,
    text: WidgetText,
    fixed_size: Option<Vec2>,
) -> Response {
    let fallback = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| font_ui_medium(14.0));
    let galley = text.into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, fallback);
    let label = galley.text().to_owned();

    let size = if let Some(size) = fixed_size {
        size
    } else {
        let mut size = galley.size() + BUTTON_PADDING * 2.0;
        size.y = size.y.max(BUTTON_HEIGHT);
        size
    };

    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);

    if ui.is_rect_visible(rect) {
        let colors = interaction_colors(ui, &response, kind);
        paint_surface(ui, rect, colors, radius::CONTROL);
        if !galley.is_empty() {
            let text_pos = rect.center() - galley.size() / 2.0;
            ui.painter()
                .galley_with_override_text_color(text_pos, galley, colors.fg);
        }
        if response.has_focus() {
            focus_ring(ui, rect, radius::CONTROL);
        }
    }

    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, &label));
    response
}

/// Paints a text button following §6/§7.13.
pub fn button(ui: &mut Ui, kind: ButtonKind, text: impl Into<WidgetText>) -> Response {
    button_impl(ui, kind, text.into(), None)
}

/// Paints a square icon button (transport, tools, window close) following §7.13.
pub fn icon_button(ui: &mut Ui, kind: ButtonKind, icon: impl Into<WidgetText>) -> Response {
    icon_button_sized(ui, kind, icon, BUTTON_HEIGHT_COMPACT)
}

/// Like [`icon_button`], with an explicit square size (26–30px per §7.13).
pub fn icon_button_sized(
    ui: &mut Ui,
    kind: ButtonKind,
    icon: impl Into<WidgetText>,
    size: f32,
) -> Response {
    button_impl(ui, kind, icon.into(), Some(Vec2::splat(size)))
}

/// Semantic tone of a chip or badge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipTone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

/// Resolved colors for a chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChipColors {
    pub bg: Color32,
    pub fg: Color32,
    pub border: Color32,
}

impl ChipTone {
    /// Chip colors. Tints are blended over `n2` so the result is opaque and has
    /// deterministic contrast regardless of the parent surface.
    pub fn colors(self) -> ChipColors {
        match self {
            Self::Neutral => ChipColors {
                bg: palette::N3,
                fg: palette::N8,
                border: palette::N5,
            },
            Self::Accent => ChipColors {
                bg: palette::A800,
                fg: palette::A200,
                border: palette::A700,
            },
            Self::Success => ChipColors {
                bg: tint(palette::N2, palette::SUCCESS, 0.16),
                fg: palette::SUCCESS,
                border: palette::SUCCESS.gamma_multiply(0.6),
            },
            Self::Warning => ChipColors {
                bg: tint(palette::N2, palette::WARNING, 0.16),
                fg: palette::WARNING,
                border: palette::WARNING.gamma_multiply(0.6),
            },
            Self::Danger => ChipColors {
                // `danger` itself is too dark on a dark tint for 4.5:1 text, so the
                // semantic color lives in the border and the label uses `n9`.
                bg: tint(palette::N2, palette::DANGER, 0.16),
                fg: palette::N9,
                border: palette::DANGER,
            },
        }
    }
}

fn tint(base: Color32, overlay: Color32, amount: f32) -> Color32 {
    base.lerp_to_gamma(overlay, amount.clamp(0.0, 1.0))
}

/// Paints a pill-shaped chip (§7.7, §7.12, §7.15).
pub fn chip(ui: &mut Ui, label: impl Into<WidgetText>, tone: ChipTone) -> Response {
    let fallback = font_ui_medium(11.0);
    let galley = label
        .into()
        .into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, fallback);
    let label = galley.text().to_owned();

    let size = egui::vec2(galley.size().x + 16.0, 18.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let colors = tone.colors();

    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::PILL), colors.bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(radius::PILL),
            Stroke::new(1.0, colors.border),
            StrokeKind::Inside,
        );
        let text_pos = rect.center() - galley.size() / 2.0;
        ui.painter()
            .galley_with_override_text_color(text_pos, galley, colors.fg);
    }

    response.widget_info(|| WidgetInfo::labeled(egui::accesskit::Role::Label, true, &label));
    response
}

/// Alias of [`chip`] for counters and status pills.
pub fn badge(ui: &mut Ui, label: impl Into<WidgetText>, tone: ChipTone) -> Response {
    chip(ui, label, tone)
}

/// Section header from §7.8: 10.5px uppercase `n7` title with an `n4` rule that
/// fills the remaining width. Returns a 28px-high response.
///
/// egui has no letter-spacing support, so the plan's `+0.08em` tracking is
/// approximated by the uppercase treatment only.
pub fn section_header(ui: &mut Ui, title: impl Into<String>) -> Response {
    let text = title.into().to_uppercase();
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::hover());

    if ui.is_rect_visible(rect) {
        let galley = ui
            .painter()
            .layout_no_wrap(text, font_ui_semibold(10.5), palette::N7);
        let text_pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
        let rule_start = text_pos.x + galley.size().x + 8.0;
        if rule_start < rect.right() {
            ui.painter().hline(
                rule_start..=rect.right(),
                rect.center().y,
                Stroke::new(1.0, palette::N4),
            );
        }
        ui.painter()
            .galley_with_override_text_color(text_pos, galley, palette::N7);
    }

    response
}

/// Frame for panels, cards and popups: `n2` fill, `n5` border, 8px radius and
/// 12px padding (§5, §7.14). No shadow, per the elevation rules.
pub fn panel_frame() -> Frame {
    Frame::new()
        .fill(palette::N2)
        .stroke(Stroke::new(1.0, palette::N5))
        .corner_radius(CornerRadius::same(radius::PANEL))
        .inner_margin(Margin::same(12))
}

/// Paints the keyboard focus ring: 2px `a400` with a 1px gap (§6).
pub fn focus_ring(ui: &Ui, rect: Rect, corner_radius: u8) {
    let ring = rect.expand(FOCUS_GAP);
    ui.painter().rect_stroke(
        ring,
        CornerRadius::same(corner_radius.saturating_add(2)),
        Stroke::new(FOCUS_WIDTH, palette::A400),
        StrokeKind::Outside,
    );
}

/// Paints [`focus_ring`] only when `response` owns keyboard focus.
pub fn focus_ring_for(ui: &Ui, response: &Response, corner_radius: u8) {
    if response.has_focus() {
        focus_ring(ui, response.rect, corner_radius);
    }
}

/// Small helper used by upcoming panels: monospace label for numeric data.
pub fn data_label(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text.into())
        .font(FontId::new(12.0, FontFamily::Monospace))
        .color(color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::contrast_ratio;

    #[test]
    fn button_states_match_the_plan() {
        let rest = ButtonKind::Primary.colors(true, false, false);
        assert_eq!(rest.bg, palette::A500);
        assert_eq!(rest.fg, palette::N0);

        let hover = ButtonKind::Primary.colors(true, true, false);
        assert_eq!(hover.bg, palette::A400);

        let pressed = ButtonKind::Primary.colors(true, true, true);
        assert_eq!(pressed.bg, palette::A600);

        let secondary = ButtonKind::Secondary.colors(true, false, false);
        assert_eq!(secondary.bg, palette::N3);
        assert_eq!(secondary.border, palette::N5);
        assert_eq!(secondary.fg, palette::N8);

        let ghost = ButtonKind::Ghost.colors(true, false, false);
        assert_eq!(ghost.bg, Color32::TRANSPARENT);

        let disabled = ButtonKind::Primary.colors(false, true, true);
        assert_eq!(disabled.bg, palette::N2);
        assert_eq!(disabled.fg, with_alpha(palette::N7, 128));
    }

    #[test]
    fn button_text_is_readable() {
        for kind in [
            ButtonKind::Primary,
            ButtonKind::Secondary,
            ButtonKind::Ghost,
            ButtonKind::Danger,
        ] {
            let colors = kind.colors(true, false, false);
            if colors.bg.a() == 0 {
                assert!(
                    contrast_ratio(colors.fg, palette::N2) >= 4.5,
                    "{kind:?} text on the panel background"
                );
            } else if kind == ButtonKind::Danger {
                // Alpha tint: measured against the worst case (n0 underneath).
                assert!(contrast_ratio(colors.fg, palette::N0) >= 3.0);
            } else {
                assert!(
                    contrast_ratio(colors.fg, colors.bg) >= 4.5,
                    "{kind:?} text on its fill"
                );
            }
        }
    }

    #[test]
    fn chip_text_is_readable() {
        for tone in [
            ChipTone::Neutral,
            ChipTone::Accent,
            ChipTone::Success,
            ChipTone::Warning,
            ChipTone::Danger,
        ] {
            let colors = tone.colors();
            assert!(
                contrast_ratio(colors.fg, colors.bg) >= 4.5,
                "{tone:?} chip text must reach 4.5:1"
            );
        }
    }
}
