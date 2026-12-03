//! Klyntone NOCTYRA theme: synthwave tokens, type scale, contrast and egui style.
//!
//! The palette is the shared language approved in
//! `plugins/klyntone-noctyra/design/README.md` §16. Widgets never invent colors:
//! they read from [`palette`] and [`accent`]. The base tokens requested by the
//! brief (background, panel, neon accents, text) are the source of truth; the
//! extra stops are only interpolation helpers for the synthwave gradients.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke,
    style::{Selection, WidgetVisuals},
};

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

/// Approved Klyntone NOCTYRA synthwave colors.
pub mod palette {
    use egui::Color32;

    // Surfaces -------------------------------------------------------------

    /// Window background, ribbon and keyboard bed.
    pub const BG: Color32 = Color32::from_rgb(0x0B, 0x07, 0x14);
    /// Center panel background, behind the sun.
    pub const BG_CENTER: Color32 = Color32::from_rgb(0x12, 0x0A, 0x24);
    /// Base panel fill requested by the brief.
    pub const PANEL: Color32 = Color32::from_rgb(0x0A, 0x10, 0x18);
    /// Top stop of the synthwave card gradient.
    pub const PANEL_TOP: Color32 = Color32::from_rgb(0x1E, 0x11, 0x34);
    /// Bottom stop of the synthwave card gradient.
    pub const PANEL_BOTTOM: Color32 = Color32::from_rgb(0x15, 0x0A, 0x24);
    /// Hover surface for cards and buttons.
    pub const PANEL_HOVER: Color32 = Color32::from_rgb(0x10, 0x1B, 0x26);
    /// Displays, knob wells and preset boxes.
    pub const WELL: Color32 = Color32::from_rgb(0x0B, 0x06, 0x16);
    /// Base border and knob track.
    pub const LINE: Color32 = Color32::from_rgb(0x3A, 0x23, 0x52);
    /// Tick marks and quiet dividers (decorative only, never text).
    pub const LINE_BRIGHT: Color32 = Color32::from_rgb(0x6B, 0x4A, 0x8A);

    // Text -----------------------------------------------------------------

    /// Primary text.
    pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xF7, 0xFA);
    /// Bright display text and the wordmark.
    pub const TEXT_BRIGHT: Color32 = Color32::from_rgb(0xF5, 0xEE, 0xFF);
    /// Labels, units and secondary text.
    pub const MUTED: Color32 = Color32::from_rgb(0x7F, 0xA3, 0xB8);
    /// Ticks and disabled glyphs only (below 4.5:1, never normal text).
    pub const DIM: Color32 = Color32::from_rgb(0x4E, 0x74, 0x84);

    // Neon accents ---------------------------------------------------------

    /// Primary accent: borders, arcs, curves, LEDs.
    pub const CYAN: Color32 = Color32::from_rgb(0x22, 0xD3, 0xEE);
    /// Deep cyan fill and background glow.
    pub const CYAN_DARK: Color32 = Color32::from_rgb(0x0E, 0x74, 0x90);
    /// Curve cores and active glyphs.
    pub const CYAN_LIGHT: Color32 = Color32::from_rgb(0x8C, 0xF4, 0xFF);
    /// Secondary accent: VCA, tremolo, ring, layer II.
    pub const MAGENTA: Color32 = Color32::from_rgb(0xC0, 0x4C, 0xF0);
    /// Magenta border and fill.
    pub const MAGENTA_DARK: Color32 = Color32::from_rgb(0x7A, 0x2E, 0x9E);
    /// Magenta curve core.
    pub const MAGENTA_LIGHT: Color32 = Color32::from_rgb(0xE3, 0xB4, 0xF7);
    /// Sun, horizon, high-register keys and the right side of the ribbon.
    pub const PINK: Color32 = Color32::from_rgb(0xFF, 0x5C, 0xA8);
    /// Pink edge and pressed fill.
    pub const PINK_DARK: Color32 = Color32::from_rgb(0xB0, 0x30, 0x7A);
    /// Horizon core and hot highlights.
    pub const PINK_LIGHT: Color32 = Color32::from_rgb(0xFF, 0xD1, 0xF2);
    /// Middle stop of cyan → violet → magenta gradients.
    pub const VIOLET: Color32 = Color32::from_rgb(0x7C, 0x4D, 0xFF);

    // Semantic -------------------------------------------------------------

    /// Aftertouch, velocity, meter peaks and warning beacons.
    pub const AMBER: Color32 = Color32::from_rgb(0xDC, 0x9E, 0x4C);
    /// Amber highlight.
    pub const AMBER_LIGHT: Color32 = Color32::from_rgb(0xFF, 0xD0, 0x8A);
    /// Ribbon core and peak marks.
    pub const MIST: Color32 = Color32::from_rgb(0xF3, 0xF8, 0xFB);
    /// Soft success.
    pub const SUCCESS: Color32 = Color32::from_rgb(0x78, 0xC8, 0x96);
    /// Destructive states.
    pub const DANGER: Color32 = Color32::from_rgb(0xE0, 0x62, 0x62);
    /// Near-black used by black keys and the skyline.
    pub const INK: Color32 = Color32::from_rgb(0x05, 0x02, 0x0A);

    /// Scale stops for the knob arc and the ribbon trail.
    pub const NEON_ARC: [Color32; 3] = [CYAN, VIOLET, MAGENTA];
    /// Scale stops for the horizontal slider fill.
    pub const SLIDER_FILL: [Color32; 3] = [CYAN, MAGENTA, PINK];
    /// Scale stops for the 2-octave keyboard.
    pub const KEYBOARD_GRADIENT: [Color32; 4] = [
        Color32::from_rgb(0x7D, 0xF9, 0xFF),
        Color32::from_rgb(0xA7, 0xB8, 0xFF),
        Color32::from_rgb(0xE3, 0xA6, 0xFF),
        PINK,
    ];
    /// Meter fill, bottom to top. Amber only in the top 10 %.
    pub const METER: [Color32; 4] = [CYAN_DARK, CYAN, CYAN_LIGHT, AMBER];
    /// Aftertouch fill, bottom to top.
    pub const AFTERTOUCH: [Color32; 2] = [AMBER, AMBER_LIGHT];
}

// ---------------------------------------------------------------------------
// Accents, radii, spacing, sizes
// ---------------------------------------------------------------------------

/// A semantic accent with the three stops widgets need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    /// Border, arc and LED color.
    pub base: Color32,
    /// Deep fill.
    pub dark: Color32,
    /// Active text and curve core.
    pub light: Color32,
}

impl Accent {
    /// Builds an accent from its three stops.
    pub const fn new(base: Color32, dark: Color32, light: Color32) -> Self {
        Self { base, dark, light }
    }
}

/// Named accents. The cyan accent owns focus; magenta never indicates focus.
pub mod accent {
    use super::{Accent, palette};

    pub const CYAN: Accent = Accent::new(palette::CYAN, palette::CYAN_DARK, palette::CYAN_LIGHT);
    pub const MAGENTA: Accent = Accent::new(
        palette::MAGENTA,
        palette::MAGENTA_DARK,
        palette::MAGENTA_LIGHT,
    );
    pub const PINK: Accent = Accent::new(palette::PINK, palette::PINK_DARK, palette::PINK_LIGHT);
    pub const AMBER: Accent = Accent::new(palette::AMBER, palette::AMBER, palette::AMBER_LIGHT);
}

/// Corner radii. The synthwave variant uses `8` for cards and `6` for controls.
pub mod radius {
    /// Cards, panels and popovers.
    pub const PANEL: u8 = 8;
    /// Buttons, chips, segmented cells and the ribbon handle.
    pub const CONTROL: u8 = 6;
    /// Displays and knob wells.
    pub const WELL: u8 = 4;
    /// Always a full pill.
    pub const PILL: u8 = u8::MAX;
}

/// 4 px grid. Every widget uses these steps instead of magic numbers.
pub mod spacing {
    /// 4 px.
    pub const XS: f32 = 4.0;
    /// 8 px.
    pub const SM: f32 = 8.0;
    /// 12 px.
    pub const MD: f32 = 12.0;
    /// 16 px.
    pub const LG: f32 = 16.0;
    /// 24 px.
    pub const XL: f32 = 24.0;
    /// Reference canvas width.
    pub const WINDOW_W: f32 = 1100.0;
    /// Reference canvas height.
    pub const WINDOW_H: f32 = 700.0;
    /// Minimum recommended width.
    pub const MIN_W: f32 = 1000.0;
    /// Minimum recommended height.
    pub const MIN_H: f32 = 640.0;
    /// Distance between cards in the reference layout.
    pub const CARD_GAP: f32 = 8.0;
}

/// Fixed control sizes from the mockup.
pub mod sizes {
    /// Compact knob diameter.
    pub const KNOB_SM: f32 = 38.0;
    /// Standard knob diameter.
    pub const KNOB_MD: f32 = 52.0;
    /// Master knob diameter.
    pub const KNOB_LG: f32 = 78.0;
    /// Button height.
    pub const BUTTON_H: f32 = 26.0;
    /// Slider track thickness.
    pub const SLIDER_TRACK: f32 = 5.0;
    /// Ribbon height.
    pub const RIBBON_H: f32 = 28.0;
    /// Aftertouch bar size.
    pub const AT_BAR: f32 = 14.0;
    /// White piano key height baseline.
    pub const KEY_H: f32 = 72.0;
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

/// UI family (Inter 400 when bundled).
pub const FAMILY_UI: &str = "Klyntone Inter";
/// UI medium family (Inter 500 when bundled).
pub const FAMILY_UI_MEDIUM: &str = "Klyntone Inter Medium";
/// UI semibold family (Inter 600 when bundled).
pub const FAMILY_UI_SEMIBOLD: &str = "Klyntone Inter SemiBold";
/// Data family (JetBrains Mono 400 when bundled).
pub const FAMILY_MONO: &str = "Klyntone Mono";
/// Data medium family (JetBrains Mono 500 when bundled).
pub const FAMILY_MONO_MEDIUM: &str = "Klyntone Mono Medium";
/// Optional display family for the wordmark (Cinzel, if the host provides it).
pub const FAMILY_DISPLAY: &str = "Klyntone Display";

static UI_FONTS_READY: AtomicBool = AtomicBool::new(false);
static MONO_FONTS_READY: AtomicBool = AtomicBool::new(false);
static DISPLAY_FONT_READY: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "bundled-fonts")]
const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
#[cfg(feature = "bundled-fonts")]
const INTER_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
#[cfg(feature = "bundled-fonts")]
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
#[cfg(feature = "bundled-fonts")]
const JETBRAINS_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
#[cfg(feature = "bundled-fonts")]
const JETBRAINS_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf");

fn chain(primary: &[&str], fallback: &[String]) -> Vec<String> {
    let mut chain: Vec<String> = primary.iter().map(|name| (*name).to_owned()).collect();
    for name in fallback {
        if !chain.contains(name) {
            chain.push(name.clone());
        }
    }
    chain
}

/// Registers the bundled static Inter and JetBrains Mono instances.
///
/// Call once at editor start, before the first frame. If the `bundled-fonts`
/// feature is disabled the function is a no-op and every helper falls back to
/// egui's proportional and monospace families.
pub fn install_fonts(ctx: &egui::Context) {
    install_fonts_with(ctx, None);
}

/// Registers the bundled fonts plus an optional display face for the wordmark.
///
/// `display` is `(family_name, static_ttf_bytes)`, for example Cinzel.
pub fn install_fonts_with(ctx: &egui::Context, display: Option<(&'static str, &'static [u8])>) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    #[cfg(feature = "bundled-fonts")]
    {
        use std::sync::Arc;

        fonts.font_data.insert(
            FAMILY_UI.to_owned(),
            Arc::new(FontData::from_static(INTER_REGULAR)),
        );
        fonts.font_data.insert(
            FAMILY_UI_MEDIUM.to_owned(),
            Arc::new(FontData::from_static(INTER_MEDIUM)),
        );
        fonts.font_data.insert(
            FAMILY_UI_SEMIBOLD.to_owned(),
            Arc::new(FontData::from_static(INTER_SEMIBOLD)),
        );
        fonts.font_data.insert(
            FAMILY_MONO.to_owned(),
            Arc::new(FontData::from_static(JETBRAINS_REGULAR)),
        );
        fonts.font_data.insert(
            FAMILY_MONO_MEDIUM.to_owned(),
            Arc::new(FontData::from_static(JETBRAINS_MEDIUM)),
        );

        fonts.families.insert(
            FontFamily::Name(FAMILY_UI.into()),
            chain(&[FAMILY_UI], &fallback),
        );
        fonts.families.insert(
            FontFamily::Name(FAMILY_UI_MEDIUM.into()),
            chain(&[FAMILY_UI_MEDIUM, FAMILY_UI], &fallback),
        );
        fonts.families.insert(
            FontFamily::Name(FAMILY_UI_SEMIBOLD.into()),
            chain(&[FAMILY_UI_SEMIBOLD, FAMILY_UI], &fallback),
        );
        fonts.families.insert(
            FontFamily::Name(FAMILY_MONO.into()),
            chain(&[FAMILY_MONO], &fallback),
        );
        fonts.families.insert(
            FontFamily::Name(FAMILY_MONO_MEDIUM.into()),
            chain(&[FAMILY_MONO_MEDIUM, FAMILY_MONO], &fallback),
        );

        fonts
            .families
            .insert(FontFamily::Proportional, chain(&[FAMILY_UI], &fallback));
        fonts
            .families
            .insert(FontFamily::Monospace, chain(&[FAMILY_MONO], &fallback));

        UI_FONTS_READY.store(true, Ordering::Relaxed);
        MONO_FONTS_READY.store(true, Ordering::Relaxed);
    }

    if let Some((name, bytes)) = display {
        use std::sync::Arc;

        let display_chain = chain(&[name, FAMILY_UI_SEMIBOLD, FAMILY_UI], &fallback);
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        fonts
            .families
            .insert(FontFamily::Name(FAMILY_DISPLAY.into()), display_chain);
        DISPLAY_FONT_READY.store(true, Ordering::Relaxed);
    } else {
        DISPLAY_FONT_READY.store(false, Ordering::Relaxed);
    }

    ctx.set_fonts(fonts);
}

/// Interface text (Inter 400, or the proportional fallback).
pub fn font_ui(size: f32) -> FontId {
    let family = if UI_FONTS_READY.load(Ordering::Relaxed) {
        FontFamily::Name(FAMILY_UI.into())
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, family)
}

/// Interface emphasis (Inter 500).
pub fn font_ui_medium(size: f32) -> FontId {
    let family = if UI_FONTS_READY.load(Ordering::Relaxed) {
        FontFamily::Name(FAMILY_UI_MEDIUM.into())
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, family)
}

/// Titles and section headers (Inter 600).
pub fn font_ui_semibold(size: f32) -> FontId {
    let family = if UI_FONTS_READY.load(Ordering::Relaxed) {
        FontFamily::Name(FAMILY_UI_SEMIBOLD.into())
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, family)
}

/// Data, dB, CPU and numeric readouts (JetBrains Mono 400).
pub fn font_data(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Data emphasis (JetBrains Mono 500).
pub fn font_data_medium(size: f32) -> FontId {
    let family = if MONO_FONTS_READY.load(Ordering::Relaxed) {
        FontFamily::Name(FAMILY_MONO_MEDIUM.into())
    } else {
        FontFamily::Monospace
    };
    FontId::new(size, family)
}

/// Panel titles in the synthwave variant (Inter SemiBold).
pub fn font_display(size: f32) -> FontId {
    font_ui_semibold(size)
}

/// Wordmark: the optional display face when registered, else Inter SemiBold.
pub fn font_wordmark(size: f32) -> FontId {
    let family = if DISPLAY_FONT_READY.load(Ordering::Relaxed) {
        FontFamily::Name(FAMILY_DISPLAY.into())
    } else {
        return font_ui_semibold(size);
    };
    FontId::new(size, family)
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

/// Alloc-free numeric display for knobs, sliders and meters.
///
/// `painter.text` still turns this into an egui galley (cached), but the value
/// formatting itself does not build an intermediate `String`.
#[derive(Clone, Copy, Debug)]
pub struct ValueText<'a> {
    /// Value to print.
    pub value: f32,
    /// Decimal places.
    pub decimals: usize,
    /// Optional unit, e.g. `Hz` or `dB`.
    pub unit: &'a str,
    /// Print an explicit `+` for positive values.
    pub signed: bool,
}

impl std::fmt::Display for ValueText<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.signed {
            write!(formatter, "{:+.*}", self.decimals, self.value)?;
        } else {
            write!(formatter, "{:.*}", self.decimals, self.value)?;
        }
        if !self.unit.is_empty() {
            write!(formatter, " {}", self.unit)?;
        }
        Ok(())
    }
}

/// Convenience constructor for [`ValueText`].
pub const fn value_text(value: f32, decimals: usize, unit: &str) -> ValueText<'_> {
    ValueText {
        value,
        decimals,
        unit,
        signed: false,
    }
}

// ---------------------------------------------------------------------------
// Color helpers
// ---------------------------------------------------------------------------

/// Same RGB with a new alpha.
pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Opaque blend of `color` over `base` at `t` (0..1).
pub fn tint(base: Color32, color: Color32, t: f32) -> Color32 {
    base.lerp_to_gamma(color, t.clamp(0.0, 1.0))
}

/// WCAG 2.1 relative luminance of an opaque color.
pub fn relative_luminance(color: Color32) -> f32 {
    fn linear(channel: u8) -> f32 {
        let channel = channel as f32 / 255.0;
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

/// WCAG 2.1 contrast ratio (1..21) between two opaque colors.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (light, dark) = {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        if la >= lb { (la, lb) } else { (lb, la) }
    };
    (light + 0.05) / (dark + 0.05)
}

// ---------------------------------------------------------------------------
// egui style
// ---------------------------------------------------------------------------

fn widget_visuals(fill: Color32, fg: Color32, border: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: egui::CornerRadius::same(radius::CONTROL),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

/// Installs fonts and the synthwave `Style` on `ctx`.
///
/// Focus is drawn by the widgets as a 2 px cyan ring; the built-in focus uses
/// the cyan active state as a safe fallback.
pub fn apply_theme(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = synthwave_visuals();
    style.animation_time = 0.12;
    style.spacing.item_spacing = egui::vec2(spacing::SM, spacing::XS + 2.0);
    style.spacing.button_padding = egui::vec2(spacing::SM + 2.0, spacing::XS + 1.0);
    style.spacing.interact_size.y = 24.0;

    style
        .text_styles
        .insert(egui::TextStyle::Body, font_ui(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, font_ui_medium(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, font_ui(11.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, font_ui_semibold(16.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, font_data(12.0));

    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

fn synthwave_visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = palette::BG;
    visuals.window_fill = palette::PANEL;
    visuals.extreme_bg_color = palette::WELL;
    visuals.faint_bg_color = palette::BG_CENTER;
    visuals.code_bg_color = palette::WELL;
    visuals.text_edit_bg_color = Some(palette::WELL);
    visuals.selection = Selection {
        bg_fill: palette::CYAN_DARK,
        stroke: Stroke::new(1.0, palette::CYAN_LIGHT),
    };
    visuals.hyperlink_color = palette::CYAN;
    visuals.warn_fg_color = palette::AMBER;
    visuals.error_fg_color = palette::DANGER;
    visuals.text_cursor.stroke = Stroke::new(2.0, palette::CYAN);

    visuals.widgets.noninteractive = widget_visuals(palette::PANEL, palette::MUTED, palette::LINE);
    visuals.widgets.inactive = widget_visuals(palette::PANEL_TOP, palette::TEXT, palette::LINE);
    visuals.widgets.hovered =
        widget_visuals(palette::PANEL_HOVER, palette::TEXT_BRIGHT, palette::CYAN);
    visuals.widgets.active = widget_visuals(palette::CYAN_DARK, palette::CYAN_LIGHT, palette::CYAN);
    visuals.widgets.open = widget_visuals(
        palette::MAGENTA_DARK,
        palette::MAGENTA_LIGHT,
        palette::MAGENTA,
    );

    visuals.window_corner_radius = egui::CornerRadius::same(radius::PANEL);
    visuals.menu_corner_radius = egui::CornerRadius::same(radius::PANEL);
    visuals.window_stroke = Stroke::new(1.0, palette::LINE);
    let shadow = egui::Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    visuals.window_shadow = shadow;
    visuals.popup_shadow = shadow;
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    fn min_contrast(fg: Color32, bg: Color32, minimum: f32, label: &str) {
        let ratio = contrast_ratio(fg, bg);
        assert!(
            ratio >= minimum,
            "{label}: {ratio:.2}:1 is below {minimum:.1}:1"
        );
    }

    #[test]
    fn approved_token_values_are_stable() {
        assert_eq!(palette::BG, Color32::from_rgb(0x0B, 0x07, 0x14));
        assert_eq!(palette::BG_CENTER, Color32::from_rgb(0x12, 0x0A, 0x24));
        assert_eq!(palette::PANEL, Color32::from_rgb(0x0A, 0x10, 0x18));
        assert_eq!(palette::CYAN, Color32::from_rgb(0x22, 0xD3, 0xEE));
        assert_eq!(palette::MAGENTA, Color32::from_rgb(0xC0, 0x4C, 0xF0));
        assert_eq!(palette::PINK, Color32::from_rgb(0xFF, 0x5C, 0xA8));
        assert_eq!(palette::AMBER, Color32::from_rgb(0xDC, 0x9E, 0x4C));
        assert_eq!(palette::TEXT, Color32::from_rgb(0xE8, 0xF7, 0xFA));
        assert_eq!(palette::MUTED, Color32::from_rgb(0x7F, 0xA3, 0xB8));
    }

    #[test]
    fn text_and_accents_keep_wcag_contrast_on_panel() {
        min_contrast(palette::TEXT, palette::PANEL, 7.0, "text on panel");
        min_contrast(palette::TEXT, palette::BG, 7.0, "text on bg");
        min_contrast(palette::MUTED, palette::PANEL, 4.5, "muted on panel");
        min_contrast(palette::MUTED, palette::BG, 4.5, "muted on bg");
        min_contrast(palette::CYAN, palette::PANEL, 4.5, "cyan on panel");
        min_contrast(palette::MAGENTA, palette::PANEL, 4.5, "magenta on panel");
        min_contrast(palette::PINK, palette::PANEL, 4.5, "pink on panel");
        min_contrast(palette::AMBER, palette::PANEL, 4.5, "amber on panel");
    }

    #[test]
    fn value_text_formats_without_intermediate_string() {
        assert_eq!(value_text(4.0, 1, "st").to_string(), "4.0 st");
        assert_eq!(
            ValueText {
                value: 0.42,
                decimals: 2,
                unit: "%",
                signed: false
            }
            .to_string(),
            "0.42 %"
        );
        assert_eq!(
            ValueText {
                value: -2.0,
                decimals: 1,
                unit: "st",
                signed: true
            }
            .to_string(),
            "-2.0 st"
        );
        assert_eq!(
            ValueText {
                value: 2.0,
                decimals: 1,
                unit: "st",
                signed: true
            }
            .to_string(),
            "+2.0 st"
        );
    }

    #[test]
    fn tint_and_alpha_are_opaque_and_clamped() {
        let mixed = tint(palette::PANEL, Color32::WHITE, 2.0);
        assert_eq!(mixed.a(), 255);
        assert_eq!(with_alpha(palette::CYAN, 32).a(), 32);
    }
}
