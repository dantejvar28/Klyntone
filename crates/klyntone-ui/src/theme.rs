//! Theme tokens, egui styling and bundled fonts for Klyntone.
//!
//! The source of truth for every color is [`palette`] (see
//! `docs/ui-redesign-plan.md`, §3). The older constants (`BG_PANEL`, `TEXT`, …) are
//! kept as aliases during the redesign so existing modules keep compiling; they
//! will be removed at the end of phase 5.

use std::sync::Arc;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    style::{Selection, WidgetVisuals},
};

/// Approved color tokens from `docs/ui-redesign-plan.md` §3.
///
/// Nothing in the UI may use a color that is not defined here.
pub mod palette {
    use egui::Color32;

    // §3.1 Neutrals: app surfaces and text.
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

    /// Fine border used by the command bar (§3.1).
    pub const COMMAND_BAR_BORDER: Color32 = Color32::from_rgb(0x2D, 0x3D, 0x49);

    // §3.2 Accent: cyan derived from the logo.
    pub const A100: Color32 = Color32::from_rgb(0xE1, 0xEF, 0xF4);
    pub const A200: Color32 = Color32::from_rgb(0xBA, 0xDD, 0xE8);
    pub const A300: Color32 = Color32::from_rgb(0x90, 0xCB, 0xDF);
    pub const A400: Color32 = Color32::from_rgb(0x69, 0xB9, 0xD3);
    pub const A500: Color32 = Color32::from_rgb(0x4C, 0xAA, 0xCA);
    pub const A600: Color32 = Color32::from_rgb(0x39, 0x8F, 0xAC);
    pub const A700: Color32 = Color32::from_rgb(0x2E, 0x67, 0x7A);
    pub const A800: Color32 = Color32::from_rgb(0x25, 0x49, 0x56);
    pub const A900: Color32 = Color32::from_rgb(0x1B, 0x30, 0x37);

    // §3.3 Semantic colors.
    pub const SUCCESS: Color32 = Color32::from_rgb(0x78, 0xC8, 0x96);
    pub const WARNING: Color32 = Color32::from_rgb(0xDC, 0x9E, 0x4C);
    pub const DANGER: Color32 = Color32::from_rgb(0xE0, 0x62, 0x62);
    pub const REC: Color32 = Color32::from_rgb(0xE0, 0x56, 0x56);
    pub const SOLO: Color32 = Color32::from_rgb(0xE2, 0xC1, 0x5C);
    pub const MUTE: Color32 = Color32::from_rgb(0x8C, 0x6B, 0xD1);

    /// The six approved track hues (§3.3). All of them use [`N0`] as text color.
    pub const TRACKS: [Color32; 6] = [
        Color32::from_rgb(0x4C, 0xAA, 0xCA), // cyan
        Color32::from_rgb(0x6B, 0xBF, 0x8A), // green
        Color32::from_rgb(0xDC, 0x9E, 0x4C), // amber
        Color32::from_rgb(0xA5, 0x8B, 0xD9), // violet
        Color32::from_rgb(0xE0, 0x7A, 0x8C), // pink
        Color32::from_rgb(0x8F, 0xA3, 0xB8), // steel
    ];

    /// Stops of the subtle command-bar gradient (§7.2). Kept here so chrome
    /// does not reintroduce raw colors outside the palette.
    pub const COMMAND_BAR_GRADIENT: [Color32; 5] = [
        Color32::from_rgb(0x1E, 0x2A, 0x35),
        Color32::from_rgb(0x17, 0x1F, 0x28),
        Color32::from_rgb(0x1C, 0x2B, 0x37),
        Color32::from_rgb(0x22, 0x36, 0x43),
        Color32::from_rgb(0x13, 0x18, 0x1E),
    ];
    /// Top sheen and bottom shade of the command bar gradient.
    pub const COMMAND_BAR_SHEEN: Color32 =
        Color32::from_rgba_unmultiplied_const(0xFF, 0xFF, 0xFF, 4);
    pub const COMMAND_BAR_SHADE: Color32 = Color32::from_black_alpha(26);

    /// Floating-window shadow from §5.
    pub const SHADOW: Color32 = Color32::from_black_alpha(115);
}

/// Corner radii from §5. `CornerRadius` stores a `u8`; [`PILL`] clamps the plan's
/// `999px` to something that always renders as a full pill.
pub mod radius {
    pub const CONTROL: u8 = 4;
    pub const PANEL: u8 = 8;
    pub const PILL: u8 = u8::MAX;
}

// ---------------------------------------------------------------------------
// Legacy aliases (kept until the end of the redesign, see §9).
// ---------------------------------------------------------------------------

pub const BG_DARKEST: Color32 = palette::N0;
pub const BG_PANEL: Color32 = palette::N2;
pub const BG_RAISED: Color32 = palette::N3;
pub const BG_HOVER: Color32 = palette::N4;
pub const BG_ACTIVE: Color32 = palette::A700;
pub const BG_TRACK: Color32 = palette::N0;
pub const BG_TRACK_ALT: Color32 = palette::N1;
pub const BG_RULER: Color32 = palette::N0;
pub const ACCENT: Color32 = palette::A500;
pub const ACCENT_WARM: Color32 = palette::WARNING;
pub const PLAYHEAD: Color32 = palette::REC;
pub const TEXT: Color32 = palette::N9;
pub const TEXT_DIM: Color32 = palette::N7;
pub const GRID: Color32 = palette::N5;
pub const GRID_FAINT: Color32 = palette::N4;

// ---------------------------------------------------------------------------
// Fonts (§4)
// ---------------------------------------------------------------------------

/// Static Inter instance, weight 400.
pub const FONT_INTER: &str = "Inter";
/// Static Inter instance, weight 500.
pub const FONT_INTER_MEDIUM: &str = "Inter Medium";
/// Static Inter instance, weight 600.
pub const FONT_INTER_SEMIBOLD: &str = "Inter SemiBold";
/// Static JetBrains Mono instance, weight 400.
pub const FONT_JETBRAINS_MONO: &str = "JetBrains Mono";
/// Static JetBrains Mono instance, weight 500.
pub const FONT_JETBRAINS_MONO_MEDIUM: &str = "JetBrains Mono Medium";
/// Static Noto Sans SC instance, weight 400 (Simplified Chinese fallback).
pub const FONT_NOTO_SANS_SC: &str = "Noto Sans SC";

// Instances are generated by `packaging/generate-fonts.sh` and checked in.
// They are static fonts: egui must never load a variable font at runtime (§4).
const INTER_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM_TTF: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD_TTF: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_REGULAR_TTF: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
const JETBRAINS_MEDIUM_TTF: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf");
const NOTO_SANS_SC_REGULAR_OTF: &[u8] =
    include_bytes!("../../../assets/fonts/NotoSansSC-Regular.otf");

fn family_chain(primary: &[&str], fallback: &[String]) -> Vec<String> {
    let mut chain: Vec<String> = primary.iter().map(|name| (*name).to_owned()).collect();
    for name in fallback {
        if !chain.contains(name) {
            chain.push(name.clone());
        }
    }
    chain
}

fn build_font_definitions() -> FontDefinitions {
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
        FONT_NOTO_SANS_SC.to_owned(),
        Arc::new(FontData::from_static(NOTO_SANS_SC_REGULAR_OTF)),
    );

    // Place Noto Sans SC immediately after the primary Latin/monospace fonts and
    // ahead of egui's defaults (`Ubuntu-Light`, `emoji-icon-font`, …) so Latin text
    // stays on Inter / JetBrains Mono while CJK characters fall back cleanly.
    let mut fallback = vec![FONT_NOTO_SANS_SC.to_owned()];
    if let Some(default_fallback) = fonts.families.get(&FontFamily::Proportional) {
        fallback.extend(default_fallback.iter().cloned());
    }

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
    ] {
        fonts.families.insert(
            FontFamily::Name(family.into()),
            family_chain(&primary, &fallback),
        );
    }

    fonts
}

/// Registers the embedded Inter, JetBrains Mono and Noto Sans SC instances in `ctx`.
///
/// Noto Sans SC is placed right after Inter / JetBrains Mono in every family so
/// Latin text keeps using the primary fonts while Simplified Chinese glyphs fall
/// back cleanly without relying on system fonts. The families kept by egui
/// (`Ubuntu-Light`, `emoji-icon-font`, …) remain after it as final fallbacks.
pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(build_font_definitions());
}

/// Font id for interface text at the given size (Inter 400).
pub fn font_ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Font id for interface text with emphasis (Inter 500).
pub fn font_ui_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_INTER_MEDIUM.into()))
}

/// Font id for titles and section headers (Inter 600).
pub fn font_ui_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_INTER_SEMIBOLD.into()))
}

/// Font id for data such as dB, px/s, paths and ruler labels (JetBrains Mono 400).
pub fn font_data(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Font id for the main timecode (JetBrains Mono 500).
pub fn font_timecode(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_JETBRAINS_MONO_MEDIUM.into()))
}

// ---------------------------------------------------------------------------
// Contrast (WCAG 2.1) and tests (§13)
// ---------------------------------------------------------------------------

fn linear_channel(channel: u8) -> f32 {
    let channel = channel as f32 / 255.0;
    if channel <= 0.040_45 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.1 relative luminance of an opaque color.
///
/// Alpha is ignored; all palette tokens are opaque.
pub fn relative_luminance(color: Color32) -> f32 {
    0.2126 * linear_channel(color.r())
        + 0.7152 * linear_channel(color.g())
        + 0.0722 * linear_channel(color.b())
}

/// WCAG 2.1 contrast ratio between two opaque colors, from 1.0 to 21.0.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (lighter, darker) = {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        if la >= lb { (la, lb) } else { (lb, la) }
    };
    (lighter + 0.05) / (darker + 0.05)
}

// ---------------------------------------------------------------------------
// egui styling (§6)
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

    // Surfaces: hierarchy comes from tone, not from borders (§2).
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

    // §6 component states.
    visuals.widgets.noninteractive = widget_visuals(palette::N2, palette::N8, palette::N5);
    visuals.widgets.inactive = widget_visuals(palette::N3, palette::N8, palette::N5);
    visuals.widgets.hovered = widget_visuals(palette::N4, palette::N9, palette::N6);
    visuals.widgets.active = widget_visuals(palette::A700, palette::A200, palette::A500);
    visuals.widgets.open = widget_visuals(palette::A800, palette::A200, palette::A500);

    // §5 elevation: only popups and windows get a shadow.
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

    // The caret uses the accent so text focus reads as part of the same family.
    visuals.text_cursor.stroke = Stroke::new(2.0, palette::A400);

    visuals
}

/// Installs the bundled fonts and the new `Visuals`/`Style` on `ctx`.
///
/// Keyboard focus is painted as a 2px `a400` ring by `ui_kit::focus_ring`; egui's
/// built-in focus state uses `widgets.active` (`a700`/`a500`) as a fallback.
pub fn apply_theme(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = theme_visuals();
    style.animation_time = 0.12; // §2: hover and focus in 120 ms.
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);

    // Existing sizes are preserved; §4 roles are applied per component.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_min_contrast(fg: Color32, bg: Color32, minimum: f32, label: &str) {
        let ratio = contrast_ratio(fg, bg);
        assert!(
            ratio >= minimum,
            "{label}: contrast {ratio:.2}:1 is below the required {minimum:.1}:1"
        );
    }

    #[test]
    fn wcag_pairs_from_the_plan() {
        // §3.4 / §13.
        assert_min_contrast(palette::N9, palette::N0, 4.5, "n9 on n0");
        assert_min_contrast(palette::N9, palette::N1, 4.5, "n9 on n1");
        assert_min_contrast(palette::N7, palette::N2, 4.5, "n7 on n2");
        assert_min_contrast(palette::N7, palette::N0, 4.5, "n7 on n0");
        assert_min_contrast(palette::A500, palette::N0, 4.5, "a500 on n0");
        assert_min_contrast(palette::N0, palette::A500, 4.5, "n0 on a500");
        assert_min_contrast(palette::A300, palette::N0, 4.5, "a300 on n0");
        // Focus ring (§6): 3:1 is enough for non-text UI.
        assert_min_contrast(palette::A400, palette::N2, 3.0, "a400 on n2");
    }

    #[test]
    fn track_colors_accept_dark_text() {
        for (index, track) in palette::TRACKS.iter().enumerate() {
            assert_min_contrast(
                palette::N0,
                *track,
                4.5,
                &format!("n0 on track color #{index}"),
            );
        }
    }

    #[test]
    fn legacy_aliases_point_at_the_palette() {
        assert_eq!(BG_DARKEST, palette::N0);
        assert_eq!(BG_PANEL, palette::N2);
        assert_eq!(BG_RAISED, palette::N3);
        assert_eq!(BG_HOVER, palette::N4);
        assert_eq!(BG_ACTIVE, palette::A700);
        assert_eq!(BG_TRACK, palette::N0);
        assert_eq!(BG_TRACK_ALT, palette::N1);
        assert_eq!(BG_RULER, palette::N0);
        assert_eq!(ACCENT, palette::A500);
        assert_eq!(ACCENT_WARM, palette::WARNING);
        assert_eq!(PLAYHEAD, palette::REC);
        assert_eq!(TEXT, palette::N9);
        assert_eq!(TEXT_DIM, palette::N7);
        assert_eq!(GRID, palette::N5);
        assert_eq!(GRID_FAINT, palette::N4);
    }

    #[test]
    fn bundled_fonts_are_static_ttf() {
        for (name, bytes) in [
            ("Inter-Regular", INTER_REGULAR_TTF),
            ("Inter-Medium", INTER_MEDIUM_TTF),
            ("Inter-SemiBold", INTER_SEMIBOLD_TTF),
            ("JetBrainsMono-Regular", JETBRAINS_REGULAR_TTF),
            ("JetBrainsMono-Medium", JETBRAINS_MEDIUM_TTF),
        ] {
            assert_eq!(
                &bytes[..4],
                &[0x00, 0x01, 0x00, 0x00],
                "{name}.ttf is not a static TrueType font"
            );
        }
    }

    #[test]
    fn registered_font_families_can_layout_text() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let families = [
                FontFamily::Proportional,
                FontFamily::Monospace,
                FontFamily::Name(FONT_INTER_MEDIUM.into()),
                FontFamily::Name(FONT_INTER_SEMIBOLD.into()),
                FontFamily::Name(FONT_JETBRAINS_MONO_MEDIUM.into()),
            ];
            for family in families {
                let galley = ui.painter().layout_no_wrap(
                    "Klyntone 0123 dB".to_owned(),
                    FontId::new(14.0, family.clone()),
                    palette::N9,
                );
                assert!(!galley.is_empty(), "family {family:?} did not render");
                assert!(galley.size().x > 20.0, "family {family:?} rendered empty");
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn bundled_cjk_font_is_static_otf() {
        assert_eq!(
            &NOTO_SANS_SC_REGULAR_OTF[..4],
            b"OTTO",
            "NotoSansSC-Regular.otf is not an OpenType CFF font"
        );
        let num_tables =
            u16::from_be_bytes([NOTO_SANS_SC_REGULAR_OTF[4], NOTO_SANS_SC_REGULAR_OTF[5]]) as usize;
        assert!(num_tables > 0, "SFNT table directory is empty");
        let tags: Vec<&[u8]> = (0..num_tables)
            .map(|i| {
                let start = 12 + i * 16;
                &NOTO_SANS_SC_REGULAR_OTF[start..start + 4]
            })
            .collect();
        assert!(
            !tags.contains(&b"fvar".as_slice()),
            "NotoSansSC-Regular.otf must be a static font without an fvar table"
        );
    }

    #[test]
    fn cjk_fallback_order_preserves_primary_fonts() {
        let fonts = build_font_definitions();
        let expected_primaries = [
            (FontFamily::Proportional, FONT_INTER),
            (FontFamily::Monospace, FONT_JETBRAINS_MONO),
            (FontFamily::Name(FONT_INTER.into()), FONT_INTER),
            (
                FontFamily::Name(FONT_INTER_MEDIUM.into()),
                FONT_INTER_MEDIUM,
            ),
            (
                FontFamily::Name(FONT_INTER_SEMIBOLD.into()),
                FONT_INTER_SEMIBOLD,
            ),
            (
                FontFamily::Name(FONT_JETBRAINS_MONO.into()),
                FONT_JETBRAINS_MONO,
            ),
            (
                FontFamily::Name(FONT_JETBRAINS_MONO_MEDIUM.into()),
                FONT_JETBRAINS_MONO_MEDIUM,
            ),
        ];

        for (family, primary) in expected_primaries {
            let chain = fonts
                .families
                .get(&family)
                .unwrap_or_else(|| panic!("missing font family {family:?}"));
            let primary_idx = chain
                .iter()
                .position(|name| name == primary)
                .unwrap_or_else(|| panic!("{primary} missing from {family:?}"));
            let cjk_idx = chain
                .iter()
                .position(|name| name == FONT_NOTO_SANS_SC)
                .unwrap_or_else(|| panic!("{FONT_NOTO_SANS_SC} missing from {family:?}"));
            assert!(
                primary_idx < cjk_idx,
                "{primary} must precede {FONT_NOTO_SANS_SC} in {family:?}: {chain:?}"
            );
        }
    }

    #[test]
    fn cjk_and_multilingual_text_renders_real_glyphs_in_all_families() {
        use std::collections::BTreeSet;

        let ctx = egui::Context::default();
        install_fonts(&ctx);
        ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);

        let all_families = [
            FontFamily::Proportional,
            FontFamily::Monospace,
            FontFamily::Name(FONT_INTER.into()),
            FontFamily::Name(FONT_INTER_MEDIUM.into()),
            FontFamily::Name(FONT_INTER_SEMIBOLD.into()),
            FontFamily::Name(FONT_JETBRAINS_MONO.into()),
            FontFamily::Name(FONT_JETBRAINS_MONO_MEDIUM.into()),
        ];

        let mut output = ctx.run_ui(Default::default(), |ui| {
            for family in &all_families {
                for sample in [
                    "English · Français · Español · 中文 (简体)",
                    "文件 编辑 轨道 视图 语言 帮助",
                ] {
                    let galley = ui.painter().layout_no_wrap(
                        sample.to_owned(),
                        FontId::new(14.0, family.clone()),
                        palette::N9,
                    );
                    assert!(
                        !galley.is_empty(),
                        "family {family:?} produced empty galley for {sample:?}"
                    );
                    assert!(
                        galley.size().x > 40.0,
                        "family {family:?} laid out too narrow ({}) for {sample:?}",
                        galley.size().x
                    );
                    assert_eq!(galley.rows.len(), 1);
                }

                let cjk_galley = ui.painter().layout_no_wrap(
                    "文件编辑轨道视图语言帮助".to_owned(),
                    FontId::new(14.0, family.clone()),
                    palette::N9,
                );
                let glyphs = &cjk_galley.rows[0].row.glyphs;
                assert_eq!(
                    glyphs.len(),
                    12,
                    "expected 12 glyphs for 12 CJK characters in {family:?}"
                );
                let mut atlas_rects = BTreeSet::new();
                for glyph in glyphs {
                    assert!(
                        glyph.advance_width > 0.0,
                        "zero advance width for '{}' in {family:?}",
                        glyph.chr
                    );
                    assert!(
                        glyph.uv_rect.size.x > 0.0
                            && glyph.uv_rect.size.y > 0.0
                            && glyph.uv_rect.max[0] > glyph.uv_rect.min[0]
                            && glyph.uv_rect.max[1] > glyph.uv_rect.min[1],
                        "glyph '{}' had empty atlas uv_rect in {family:?}",
                        glyph.chr
                    );
                    atlas_rects.insert((glyph.uv_rect.min, glyph.uv_rect.max));
                }
                assert_eq!(
                    atlas_rects.len(),
                    12,
                    "distinct CJK characters must rasterize to distinct atlas glyphs in {family:?}"
                );
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn every_i18n_translation_renders_without_missing_glyphs() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);

        let mut output = ctx.run_ui(Default::default(), |ui| {
            let font_id = font_ui(14.0);
            for lang in klyntone_i18n::Language::ALL {
                let mut combined = String::new();
                combined.push_str(lang.native_name());
                for &key in klyntone_i18n::ALL_KEYS {
                    combined.push(' ');
                    combined.push_str(klyntone_i18n::tr_lang(lang, key));
                }
                let galley = ui
                    .painter()
                    .layout_no_wrap(combined, font_id.clone(), palette::N9);
                assert!(
                    !galley.is_empty(),
                    "all-keys layout for {lang:?} must not be empty"
                );
            }
        });
        output.textures_delta.clear();
    }
}
