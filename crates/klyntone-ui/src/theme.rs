use egui::{Color32, FontFamily, FontId, Stroke, TextStyle};

pub const BG_DARKEST: Color32 = Color32::from_rgb(13, 15, 19);
pub const BG_PANEL: Color32 = Color32::from_rgb(19, 23, 29);
pub const BG_RAISED: Color32 = Color32::from_rgb(25, 30, 37);
pub const BG_HOVER: Color32 = Color32::from_rgb(44, 51, 62);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(55, 64, 77);
pub const BG_TRACK: Color32 = Color32::from_rgb(19, 22, 27);
pub const BG_TRACK_ALT: Color32 = Color32::from_rgb(17, 20, 25);
pub const BG_RULER: Color32 = Color32::from_rgb(14, 17, 21);
pub const ACCENT: Color32 = Color32::from_rgb(76, 170, 202);
pub const ACCENT_WARM: Color32 = Color32::from_rgb(220, 158, 76);
pub const PLAYHEAD: Color32 = Color32::from_rgb(224, 86, 86);
pub const TEXT: Color32 = Color32::from_rgb(221, 227, 235);
pub const TEXT_DIM: Color32 = Color32::from_rgb(136, 147, 160);
pub const GRID: Color32 = Color32::from_rgb(46, 53, 64);
pub const GRID_FAINT: Color32 = Color32::from_rgb(31, 36, 44);

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_RAISED;
    visuals.extreme_bg_color = BG_DARKEST;
    visuals.faint_bg_color = BG_TRACK_ALT;
    visuals.code_bg_color = BG_DARKEST;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, GRID);
    visuals.widgets.inactive.bg_fill = BG_RAISED;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 50, 60);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.active.bg_fill = ACCENT.gamma_multiply(0.55);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.window_stroke = Stroke::new(1.0, GRID);
    visuals.window_corner_radius = egui::CornerRadius::same(6);
    visuals.menu_corner_radius = egui::CornerRadius::same(6);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(17.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}
