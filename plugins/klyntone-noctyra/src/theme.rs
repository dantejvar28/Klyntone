//! NOCTYRA theme adapter.
//!
//! The palette, type scale, radii, states and fonts are owned by
//! [`klyntone_plugin_common::theme`] so the plugin and the shared widget gallery
//! cannot drift apart. This module only re-exports the names the editor uses and
//! keeps a single `apply_theme` entry point for the app.

pub use klyntone_plugin_common::theme::{
    Accent, accent, font_data, font_data_medium, font_display, font_ui, font_ui_medium,
    font_ui_semibold, font_wordmark, palette, radius, sizes, spacing, value_text, with_alpha,
};

/// Installs the bundled fonts and the synthwave egui style.
pub fn apply_theme(ctx: &egui::Context) {
    klyntone_plugin_common::theme::apply_theme(ctx);
}
