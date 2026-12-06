//! UI-only state for the Fracture editor.
//!
//! Nothing in this file is serialized into the VST3 state. Preset index,
//! navigation, A/B slots, undo and accessibility preferences live only for the
//! lifetime of the editor, exactly as the UI spec requires.

use crate::params::PARAM_COUNT;
use crate::presets;

/// Top-level pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiPage {
    /// Performance, macros and temporal overview.
    Main,
    /// Identity rail, layers A–E and the eleven v2 controls.
    Identity,
    /// Digital Fracture.
    Fracture,
    /// Cinematic Resonance.
    Resonance,
    /// Cosmic Atmosphere.
    Atmosphere,
    /// Procedural Transient.
    Transient,
    /// Temporal modulation / collapse.
    Temporal,
    /// Output chain and master.
    Output,
}

impl UiPage {
    /// All pages in navigation order.
    pub const ALL: [UiPage; 8] = [
        UiPage::Main,
        UiPage::Identity,
        UiPage::Fracture,
        UiPage::Resonance,
        UiPage::Atmosphere,
        UiPage::Transient,
        UiPage::Temporal,
        UiPage::Output,
    ];

    /// Tab label.
    pub const fn label(self) -> &'static str {
        match self {
            UiPage::Main => "MAIN",
            UiPage::Identity => "IDENTITY",
            UiPage::Fracture => "FRACTURE",
            UiPage::Resonance => "RESONANCE",
            UiPage::Atmosphere => "ATMOSPHERE",
            UiPage::Transient => "TRANSIENT",
            UiPage::Temporal => "TEMPORAL",
            UiPage::Output => "OUTPUT",
        }
    }

    /// Header meta line.
    pub const fn meta(self) -> &'static str {
        match self {
            UiPage::Main => "PERFORM · MACROS · VOICES",
            UiPage::Identity => "IDENTITY · LAYERS A–E · 11 CONTROLS",
            UiPage::Fracture => "DF · SOURCE",
            UiPage::Resonance => "CR · BODY",
            UiPage::Atmosphere => "CA · AIR",
            UiPage::Transient => "PT · ATTACK",
            UiPage::Temporal => "TM · TC",
            UiPage::Output => "CHAIN · MASTER",
        }
    }

    /// One-line hint under the title.
    pub const fn hint(self) -> &'static str {
        match self {
            UiPage::Main => {
                "T E M P O R A L   F I E L D   ·   P E R F O R M A N C E   ·   V O I C E S"
            }
            UiPage::Identity => {
                "F R A C T U R E   ·   S H A T T E R   ·   D E N S I T Y   ·   I N S T A B I L I T Y"
            }
            UiPage::Fracture => "S O U R C E   ·   F R A C T U R E   ·   F O L D",
            UiPage::Resonance => {
                "M O D A L   B O D Y   ·   M A T E R I A L   ·   E X C I T A T I O N"
            }
            UiPage::Atmosphere => {
                "A I R   V O I C E S   ·   F O R M A N T S   ·   E V O L U T I O N"
            }
            UiPage::Transient => "P R O C E D U R A L   A T T A C K   ·   C H A R A C T E R",
            UiPage::Temporal => "M O D U L A T I O N   ·   C O L L A P S E   ·   F R E E Z E",
            UiPage::Output => {
                "D R I V E   ·   E Q   ·   C H O R U S   ·   R E V E R B   ·   L I M I T"
            }
        }
    }
}

/// Sub-tab of the TEMPORAL page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalTab {
    /// LFO, sequencer and drift.
    Mod,
    /// Collapse, freeze and warp.
    Collapse,
}

/// A/B performance slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbSlot {
    /// Slot A.
    A,
    /// Slot B.
    B,
}

impl AbSlot {
    /// Toggle to the other slot.
    pub fn other(self) -> Self {
        match self {
            AbSlot::A => AbSlot::B,
            AbSlot::B => AbSlot::A,
        }
    }

    /// Label.
    pub const fn label(self) -> &'static str {
        match self {
            AbSlot::A => "A",
            AbSlot::B => "B",
        }
    }
}

/// One-level undo snapshot for preset/init/A-B actions.
#[derive(Clone)]
pub struct UndoState {
    /// Normalized values in manifest order.
    pub values: [f32; PARAM_COUNT],
    /// Action name shown in the toast.
    pub action: &'static str,
}

/// Editor-only state.
pub struct UiState {
    /// Active page.
    pub page: UiPage,
    /// Active TEMPORAL sub-tab.
    pub temporal_tab: TemporalTab,
    /// ADVANCED drawer visible.
    pub adv_open: bool,
    /// Settings drawer visible.
    pub settings_open: bool,
    /// Preset browser visible.
    pub browser_open: bool,
    /// Search query.
    pub browser_search: String,
    /// Category filter index (`None` = ALL).
    pub browser_filter: Option<usize>,
    /// Highlighted row in the browser.
    pub browser_selected: usize,
    /// Pixel offset of the browser list (host wheel/drag workaround).
    pub browser_scroll: f32,
    /// Init confirmation dialog visible.
    pub init_confirm: bool,
    /// Current A/B slot.
    pub ab_slot: AbSlot,
    /// A/B values in manifest order.
    pub ab: [[f32; PARAM_COUNT]; 2],
    /// Whether each slot has been captured.
    pub ab_valid: [bool; 2],
    /// One-level undo.
    pub undo: Option<UndoState>,
    /// Editing differs from the loaded preset / factory default.
    pub dirty: bool,
    /// Selected preset index (0 when the bank is empty).
    pub preset_index: usize,
    /// Audition octave, C1..C6.
    pub octave: i32,
    /// Held audition notes.
    pub held: [bool; 128],
    /// Reduced-motion preference.
    pub reduced_motion: bool,
    /// Tooltip preference.
    pub show_tooltips: bool,
    /// UI playhead used by the read-only step editor.
    pub step_playhead: f32,
    /// Smoothed CPU reading.
    pub cpu_smooth: f32,
    /// Manual pan offset for viewports below the supported minimum.
    pub scroll: egui::Vec2,
    /// TEMPORAL SCRUB handle position (`-1..1`); visual only.
    pub scrub: f32,
    /// Macro value captured when the scrub gesture started.
    pub scrub_base: Option<f32>,
    /// Transient toast (text, seconds remaining).
    pub toast: Option<(String, f32)>,
    /// Last frame time for CPU smoothing.
    pub last_time: f64,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            page: UiPage::Main,
            temporal_tab: TemporalTab::Mod,
            adv_open: false,
            settings_open: false,
            browser_open: false,
            browser_search: String::new(),
            browser_filter: None,
            browser_selected: 0,
            browser_scroll: 0.0,
            init_confirm: false,
            ab_slot: AbSlot::A,
            ab: [[0.0; PARAM_COUNT]; 2],
            ab_valid: [false; 2],
            undo: None,
            dirty: false,
            preset_index: 0,
            octave: 3,
            held: [false; 128],
            reduced_motion: false,
            show_tooltips: true,
            step_playhead: 0.0,
            cpu_smooth: 0.0,
            scroll: egui::Vec2::ZERO,
            scrub: 0.0,
            scrub_base: None,
            toast: None,
            last_time: 0.0,
        }
    }
}

impl UiState {
    /// Current preset name, falling back to the factory label.
    pub fn preset_name(&self) -> &'static str {
        presets::presets()
            .get(self.preset_index)
            .map(|preset| preset.name.as_str())
            .unwrap_or("Init")
    }

    /// Current preset category.
    pub fn preset_category(&self) -> &'static str {
        presets::presets()
            .get(self.preset_index)
            .map(|preset| preset.category.as_str())
            .unwrap_or("—")
    }

    /// Shows a toast for `seconds`.
    pub fn show_toast(&mut self, text: impl Into<String>, seconds: f32) {
        self.toast = Some((text.into(), seconds));
    }

    /// Updates the toast timer; returns the visible text.
    pub fn tick_toast(&mut self, dt: f32) -> Option<String> {
        let Some((text, remaining)) = &mut self.toast else {
            return None;
        };
        *remaining -= dt.max(0.0);
        if *remaining <= 0.0 {
            self.toast = None;
            None
        } else {
            Some(text.clone())
        }
    }
}
