//! Local copy of the Klyntone UI tokens used by the Orchestra shell.
//!
//! These values are mirrored from `crates/klyntone-ui/src/theme.rs` so this
//! plugin stays a self-contained workspace and does not depend on the main
//! application crates. The embedded fonts are the same static Inter and
//! JetBrains Mono instances used by Klyntone.

use std::sync::Arc;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    style::{Selection, WidgetVisuals},
};

/// Approved Klyntone color tokens.
#[allow(dead_code)]
pub mod palette {
    use egui::Color32;

    // Neutrals: app surfaces and text.
    pub const N0: Color32 = Color32::from_rgb(0x10, 0x16, 0x1C);
    pub const N1: Color32 = Color32::from_rgb(0x16, 0x1F, 0x27);
    pub const N2: Color32 = Color32::from_rgb(0x1D, 0x29, 0x34);
    pub const N3: Color32 = Color32::from_rgb(0x25, 0x33, 0x41);
    pub const N4: Color32 = Color32::from_rgb(0x2E, 0x40, 0x52);
    pub const N5: Color32 = Color32::from_rgb(0x37, 0x4D, 0x62);
    pub const N6: Color32 = Color32::from_rgb(0x46, 0x62, 0x7C);
    pub const N7: Color32 = Color32::from_rgb(0x7A, 0x9A, 0xB8);
    pub const N8: Color32 = Color32::from_rgb(0xD1, 0xDC, 0xE6);
    pub const N9: Color32 = Color32::from_rgb(0xEE, 0xF2, 0xF6);

    pub const COMMAND_BAR_BORDER: Color32 = Color32::from_rgb(0x2D, 0x3D, 0x49);

    // Accent: cyan derived from the logo.
    pub const A100: Color32 = Color32::from_rgb(0xE1, 0xEF, 0xF4);
    pub const A200: Color32 = Color32::from_rgb(0xBA, 0xDD, 0xE8);
    pub const A300: Color32 = Color32::from_rgb(0x90, 0xCB, 0xDF);
    pub const A400: Color32 = Color32::from_rgb(0x69, 0xB9, 0xD3);
    pub const A500: Color32 = Color32::from_rgb(0x4C, 0xAA, 0xCA);
    pub const A600: Color32 = Color32::from_rgb(0x39, 0x8F, 0xAC);
    pub const A700: Color32 = Color32::from_rgb(0x2E, 0x67, 0x7A);
    pub const A800: Color32 = Color32::from_rgb(0x25, 0x49, 0x56);
    pub const A900: Color32 = Color32::from_rgb(0x1B, 0x30, 0x37);

    // Semantic colors.
    pub const SUCCESS: Color32 = Color32::from_rgb(0x78, 0xC8, 0x96);
    pub const WARNING: Color32 = Color32::from_rgb(0xDC, 0x9E, 0x4C);
    pub const DANGER: Color32 = Color32::from_rgb(0xE0, 0x62, 0x62);
    pub const REC: Color32 = Color32::from_rgb(0xE0, 0x56, 0x56);
    pub const SOLO: Color32 = Color32::from_rgb(0xE2, 0xC1, 0x5C);
    pub const MUTE: Color32 = Color32::from_rgb(0x8C, 0x6B, 0xD1);

    /// The six approved track hues.
    pub const TRACKS: [Color32; 6] = [
        Color32::from_rgb(0x4C, 0xAA, 0xCA), // cyan
        Color32::from_rgb(0x6B, 0xBF, 0x8A), // green
        Color32::from_rgb(0xDC, 0x9E, 0x4C), // amber
        Color32::from_rgb(0xA5, 0x8B, 0xD9), // violet
        Color32::from_rgb(0xE0, 0x7A, 0x8C), // pink
        Color32::from_rgb(0x8F, 0xA3, 0xB8), // steel
    ];

    pub const SHADOW: Color32 = Color32::from_black_alpha(115);
}

/// Corner radii.
pub mod radius {
    pub const CONTROL: u8 = 4;
    pub const PANEL: u8 = 8;
    pub const PILL: u8 = u8::MAX;
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

pub const FONT_INTER: &str = "Inter";
pub const FONT_INTER_MEDIUM: &str = "Inter Medium";
pub const FONT_INTER_SEMIBOLD: &str = "Inter SemiBold";
pub const FONT_JETBRAINS_MONO: &str = "JetBrains Mono";
pub const FONT_JETBRAINS_MONO_MEDIUM: &str = "JetBrains Mono Medium";
pub const FONT_DISPLAY: &str = "Klyntone Display";

const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM_TTF: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD_TTF: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_REGULAR_TTF: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
const JETBRAINS_MEDIUM_TTF: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf");

fn family_chain(primary: &[&str], fallback: &[String]) -> Vec<String> {
    let mut chain: Vec<String> = primary.iter().map(|name| (*name).to_owned()).collect();
    for name in fallback {
        if !chain.contains(name) {
            chain.push(name.clone());
        }
    }
    chain
}

/// Try to load a display serif from the system. The final design will embed
/// Cinzel; until then this keeps the wordmark from falling back to Inter.
#[cfg(target_os = "windows")]
fn system_serif() -> Option<Vec<u8>> {
    let windir = std::env::var_os("WINDIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let fonts_dir = windir.join("Fonts");
    ["georgia.ttf", "times.ttf", "pala.ttf"]
        .iter()
        .find_map(|file| std::fs::read(fonts_dir.join(file)).ok())
}

/// Try to load a display serif from the system. The final design will embed
/// Cinzel; until then this keeps the wordmark from falling back to Inter.
#[cfg(not(target_os = "windows"))]
fn system_serif() -> Option<Vec<u8>> {
    const CANDIDATES: &[&str] = &[
        "/usr/share/fonts/TTF/DejaVuSerif.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
        "/usr/share/fonts/dejavu/DejaVuSerif.ttf",
        "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
    ];

    CANDIDATES.iter().find_map(|path| std::fs::read(path).ok())
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        FONT_INTER.to_owned(),
        Arc::new(FontData::from_static(INTER_REGULAR_TTF)),
    );
    fonts.font_data.insert(
        FONT_INTER_MEDIUM.to_owned(),
        Arc::new(FontData::from_static(INTER_MEDIUM_TTF)),
    );
    fonts.font_data.insert(
        FONT_INTER_SEMIBOLD.to_owned(),
        Arc::new(FontData::from_static(INTER_SEMIBOLD_TTF)),
    );
    fonts.font_data.insert(
        FONT_JETBRAINS_MONO.to_owned(),
        Arc::new(FontData::from_static(JETBRAINS_REGULAR_TTF)),
    );
    fonts.font_data.insert(
        FONT_JETBRAINS_MONO_MEDIUM.to_owned(),
        Arc::new(FontData::from_static(JETBRAINS_MEDIUM_TTF)),
    );
    fonts.font_data.insert(
        FONT_DISPLAY.to_owned(),
        Arc::new(
            system_serif()
                .map(FontData::from_owned)
                .unwrap_or_else(|| FontData::from_static(INTER_REGULAR_TTF)),
        ),
    );

    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    fonts.families.insert(
        FontFamily::Proportional,
        family_chain(&[FONT_INTER], &fallback),
    );
    fonts.families.insert(
        FontFamily::Monospace,
        family_chain(&[FONT_JETBRAINS_MONO], &fallback),
    );
    for (family, primary) in [
        (FONT_INTER, vec![FONT_INTER]),
        (FONT_INTER_MEDIUM, vec![FONT_INTER_MEDIUM, FONT_INTER]),
        (FONT_INTER_SEMIBOLD, vec![FONT_INTER_SEMIBOLD, FONT_INTER]),
        (FONT_JETBRAINS_MONO, vec![FONT_JETBRAINS_MONO]),
        (
            FONT_JETBRAINS_MONO_MEDIUM,
            vec![FONT_JETBRAINS_MONO_MEDIUM, FONT_JETBRAINS_MONO],
        ),
        (FONT_DISPLAY, vec![FONT_DISPLAY, FONT_INTER]),
    ] {
        fonts.families.insert(
            FontFamily::Name(family.into()),
            family_chain(&primary, &fallback),
        );
    }

    ctx.set_fonts(fonts);
}

/// Font id for interface text (Inter 400).
pub fn font_ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Font id for emphasized interface text (Inter 500).
pub fn font_ui_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_INTER_MEDIUM.into()))
}

/// Font id for titles and section headers (Inter 600).
pub fn font_ui_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_INTER_SEMIBOLD.into()))
}

/// Font id for data such as dB, voices and key labels (JetBrains Mono 400).
pub fn font_data(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Font id for prominent data (JetBrains Mono 500).
pub fn font_data_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_JETBRAINS_MONO_MEDIUM.into()))
}

/// Font id for the wordmark (system serif until Cinzel is embedded).
pub fn font_display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_DISPLAY.into()))
}

// ---------------------------------------------------------------------------
// egui styling
// ---------------------------------------------------------------------------

fn widget_visuals(bg_fill: Color32, fg: Color32, border: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill,
        weak_bg_fill: bg_fill,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: egui::CornerRadius::same(radius::CONTROL),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

fn theme_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = palette::N0;
    visuals.window_fill = palette::N2;
    visuals.extreme_bg_color = palette::N0;
    visuals.faint_bg_color = palette::N1;
    visuals.code_bg_color = palette::N0;
    visuals.text_edit_bg_color = Some(palette::N0);

    visuals.selection = Selection {
        bg_fill: palette::A700,
        stroke: Stroke::new(1.0, palette::A200),
    };
    visuals.hyperlink_color = palette::A400;
    visuals.warn_fg_color = palette::WARNING;
    visuals.error_fg_color = palette::DANGER;

    visuals.widgets.noninteractive = widget_visuals(palette::N2, palette::N8, palette::N5);
    visuals.widgets.inactive = widget_visuals(palette::N3, palette::N8, palette::N5);
    visuals.widgets.hovered = widget_visuals(palette::N4, palette::N9, palette::N6);
    visuals.widgets.active = widget_visuals(palette::A700, palette::A200, palette::A500);
    visuals.widgets.open = widget_visuals(palette::A800, palette::A200, palette::A500);

    visuals.window_corner_radius = egui::CornerRadius::same(radius::PANEL);
    visuals.menu_corner_radius = egui::CornerRadius::same(radius::PANEL);
    visuals.window_stroke = Stroke::new(1.0, palette::N5);
    let popup_shadow = egui::Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(115),
    };
    visuals.window_shadow = popup_shadow;
    visuals.popup_shadow = popup_shadow;

    visuals.text_cursor.stroke = Stroke::new(2.0, palette::A400);

    visuals
}

/// Install the bundled fonts and Klyntone's dark style.
pub fn apply_theme(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = theme_visuals();
    style.animation_time = 0.12;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);

    style.text_styles.insert(TextStyle::Body, font_ui(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, font_ui_medium(14.0));
    style.text_styles.insert(TextStyle::Small, font_ui(12.0));
    style
        .text_styles
        .insert(TextStyle::Heading, font_ui_semibold(18.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, font_data(13.0));

    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}
