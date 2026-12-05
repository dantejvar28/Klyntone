//! Fracture theme adapter.
//!
//! Palette, type scale, radii, states and fonts are owned by
//! [`klyntone_plugin_common::theme`]. This module only re-exports the names the
//! Fracture editor will use and keeps a single `apply_theme` entry point.
//!
//! The editor shell itself is WP11; WP0 only establishes the adapter so no
//! color tokens are hardcoded in the plugin.

pub use klyntone_plugin_common::theme::{
    Accent, accent, contrast_ratio, font_data, font_data_medium, font_display, font_ui,
    font_ui_medium, font_ui_semibold, font_wordmark, palette, radius, sizes, spacing, value_text,
    with_alpha,
};

/// Installs the bundled fonts and the shared synthwave egui style.
pub fn apply_theme(ctx: &egui::Context) {
    klyntone_plugin_common::theme::apply_theme(ctx);
}
