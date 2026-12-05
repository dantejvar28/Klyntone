//! Palette contrast, tokens and focus-color checks.

use egui::Color32;
use klyntone_fracture::theme::{contrast_ratio, palette};

#[test]
fn text_pairs_meet_wcag_aa() {
    for background in [palette::PANEL, palette::BG, palette::WELL] {
        assert!(
            contrast_ratio(palette::TEXT, background) >= 4.5,
            "TEXT on {background:?}"
        );
        assert!(
            contrast_ratio(palette::TEXT_BRIGHT, background) >= 4.5,
            "TEXT_BRIGHT on {background:?}"
        );
        assert!(
            contrast_ratio(palette::MUTED, background) >= 4.5,
            "MUTED on {background:?}"
        );
    }
    for accent in [
        palette::CYAN,
        palette::MAGENTA,
        palette::PINK,
        palette::AMBER,
    ] {
        assert!(
            contrast_ratio(accent, palette::PANEL) >= 4.5,
            "accent {accent:?} on PANEL"
        );
    }
    assert!(
        contrast_ratio(palette::CYAN, palette::BG) >= 3.0,
        "focus ring"
    );
}

#[test]
fn decorative_tokens_stay_below_text_threshold() {
    // The spec forbids using VIOLET/DIM for normal text; keep the guard.
    assert!(contrast_ratio(palette::VIOLET, palette::PANEL) < 4.5);
    assert!(contrast_ratio(palette::DIM, palette::PANEL) < 4.5);
}

#[test]
fn palette_hex_values_are_exact() {
    let cases = [
        (palette::BG, 0x0B, 0x07, 0x14),
        (palette::PANEL, 0x0A, 0x10, 0x18),
        (palette::WELL, 0x0B, 0x06, 0x16),
        (palette::TEXT, 0xE8, 0xF7, 0xFA),
        (palette::MUTED, 0x7F, 0xA3, 0xB8),
        (palette::CYAN, 0x22, 0xD3, 0xEE),
        (palette::MAGENTA, 0xC0, 0x4C, 0xF0),
        (palette::PINK, 0xFF, 0x5C, 0xA8),
        (palette::AMBER, 0xDC, 0x9E, 0x4C),
    ];
    for (color, r, g, b) in cases {
        assert_eq!(color, Color32::from_rgb(r, g, b));
    }
}

#[test]
fn theme_installs_headlessly() {
    let ctx = egui::Context::default();
    klyntone_fracture::theme::apply_theme(&ctx);
    let visuals = ctx.global_style().visuals.clone();
    assert!(visuals.dark_mode);
    assert!(visuals.window_fill == palette::BG || visuals.panel_fill == palette::BG);
}
