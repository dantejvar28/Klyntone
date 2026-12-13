//! In-app fallback control bar for native plugin editors.
//!
//! The primary title bar is the small X11 window created alongside each editor
//! (see `native_editor::ControlBarWindow`), which stays above the plugin even
//! on Hyprland.  This egui bar remains as a fallback when that X11 window
//! cannot be created.  The X11 window is never embedded in egui: the bar only
//! sends map/unmap/destroy requests to [`crate::native_editor::NativeEditor`].
//!
//! The fallback lives inside the Klyntone viewport, so it stacks below the
//! editor's own top-level window.  Keep Klyntone visible (side by side or
//! slightly below the editor) to reach it.

use eframe::egui;
use klyntone_i18n::{TextKey, tr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAction {
    Hide,
    Show,
    Close,
}

/// Label of the visibility button: "Mostrar" while the X11 window is hidden.
pub fn visibility_label(hidden: bool) -> &'static str {
    if hidden {
        tr(TextKey::ModEditorBarShow)
    } else {
        tr(TextKey::ModEditorBarMinimize)
    }
}

/// Action of the visibility button for the current editor state.
pub fn visibility_action(hidden: bool) -> BarAction {
    if hidden {
        BarAction::Show
    } else {
        BarAction::Hide
    }
}

/// Draws the control bar and returns the action the user picked, if any.
pub fn show(
    ctx: &egui::Context,
    id: egui::Id,
    title: &str,
    hidden: bool,
    default_pos: egui::Pos2,
) -> Option<BarAction> {
    let mut action = None;
    egui::Window::new(title)
        .id(id)
        .default_pos(default_pos)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(visibility_label(hidden)).clicked() {
                    action = Some(visibility_action(hidden));
                }
                if ui.button(tr(TextKey::ModEditorBarClose)).clicked() {
                    action = Some(BarAction::Close);
                }
            });
        });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_button_follows_hidden_state() {
        assert_eq!(visibility_label(false), tr(TextKey::ModEditorBarMinimize));
        assert_eq!(visibility_action(false), BarAction::Hide);
        assert_eq!(visibility_label(true), tr(TextKey::ModEditorBarShow));
        assert_eq!(visibility_action(true), BarAction::Show);
        assert_eq!(
            klyntone_i18n::tr_lang(klyntone_i18n::Language::En, TextKey::ModEditorBarMinimize),
            "Minimize"
        );
        assert_eq!(
            klyntone_i18n::tr_lang(klyntone_i18n::Language::En, TextKey::ModEditorBarShow),
            "Show"
        );
    }
}
