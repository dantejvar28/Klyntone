//! # klyntone-plugin-common
//!
//! Shared visual language for Klyntone plugin editors, starting with NOCTYRA.
//! The crate is a normal library: `egui` is the only dependency, there is no
//! audio engine and no image asset.
//!
//! ```no_run
//! let ctx = egui::Context::default();
//! klyntone_plugin_common::theme::apply_theme(&ctx);
//!
//! let value = || 0.42_f32;
//! let mut set = |_new_value: f32| {};
//! # let _ = ctx.run_ui(Default::default(), |ui| {
//! klyntone_plugin_common::widgets::Knob::new("cutoff", &value, &mut set)
//!     .label("CUTOFF")
//!     .range(20.0, 20_000.0)
//!     .show(ui);
//! # });
//! ```
//!
//! See `README.md` for tokens, states and the integration recipe.

#![forbid(unsafe_code)]

pub mod demo;
pub mod paint;
pub mod theme;
pub mod widgets;

pub use theme::{
    Accent, ValueText, accent, contrast_ratio, font_data, font_data_medium, font_display, font_ui,
    font_ui_medium, font_ui_semibold, font_wordmark, palette, radius, relative_luminance, sizes,
    spacing, value_text, with_alpha,
};
pub use widgets::{
    AftertouchBars, GlowPanel, Knob, KnobSize, NeonButton, NeonSlider, NeonTag, NoteChange,
    NoteEvent, NoteTracker, PianoKeyboard, Ribbon, SectionHeader, Segmented, StereoMeter,
    SynthwaveBackdrop, VOICES, VoiceLeds,
};

/// Reference canvas size used by the gallery and by NOCTYRA.
pub const CANVAS: egui::Vec2 = egui::vec2(spacing::WINDOW_W, spacing::WINDOW_H);
