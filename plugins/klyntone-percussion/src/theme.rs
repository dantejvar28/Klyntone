//! Klyntone Percussion theme adapter.
//!
//! Palette, type scale, radii, states and fonts are owned by
//! [`klyntone_plugin_common::theme`]. This module re-exports the shared tokens
//! and provides a single `apply_theme` entry point for the editor.

pub use klyntone_plugin_common::theme::{
    Accent, accent, contrast_ratio, font_data, font_data_medium, font_display, font_ui,
    font_ui_medium, font_ui_semibold, font_wordmark, palette, radius, sizes, spacing, value_text,
    with_alpha,
};

/// Installs the bundled fonts and the shared synthwave egui style.
pub fn apply_theme(ctx: &egui::Context) {
    klyntone_plugin_common::theme::apply_theme(ctx);
}
