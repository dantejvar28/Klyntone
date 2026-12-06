//! Klyntone Fracture editor.
//!
//! The editor is a fixed 1280 × 800 logical canvas mapped into the viewport
//! with an egui layer transform (`TSTransform` + `set_transform_layer`). The
//! same transform is used for painting and hit-testing, so clicks land on the
//! correct control at 1×, 1.25×, 2× and in the scroll fallback. `set_zoom_factor`
//! is never called.
//!
//! Eight pages share the header, macro rail, title and footer:
//! MAIN, IDENTITY, FRACTURE, RESONANCE, ATMOSPHERE, TRANSIENT, TEMPORAL
//! (MOD/COLLAPSE) and OUTPUT. Every parameter comes from the frozen 144-ID contract in
//! `params.rs` and is written through the host `ParamSetter`.

mod kit;
mod pages;
mod state;
mod viz;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use egui::{
    Align2, Color32, CornerRadius, Id, Key, LayerId, Modifiers, Rect, Stroke, StrokeKind, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::{Frame as EditorFrame, NiceEguiApp};

pub use kit::{
    DESIGN_H, DESIGN_W, LayoutInfo, MIN_H, MIN_W, PAGE_IDS, canvas_layer_id, canvas_transform,
    layout_for, ui_param_ids,
};
pub use pages::MAIN_FIELD;
pub use state::{AbSlot, TemporalTab, UiPage, UiState};

use crate::dsp::{SharedState, UiCommand};
use crate::params::{FractureParamsNicePlug, PARAM_COUNT};
use crate::presets;
use crate::theme::{self, accent, palette, radius};

use kit::{
    Canvas, ParamStore, at, chip, knob, mono, mono_center, mono_right, on, plain, segmented,
    slider_row, toggle,
};

/// Logical canvas width used by the reference design.
pub const CANVAS_WIDTH: f32 = DESIGN_W;
/// Logical canvas height used by the reference design.
pub const CANVAS_HEIGHT: f32 = DESIGN_H;
/// Minimum supported width.
pub const MIN_WIDTH: f32 = MIN_W;
/// Minimum supported height.
pub const MIN_HEIGHT: f32 = MIN_H;

/// Editor state type reserved for the `nice-plug-egui` integration.
pub type FractureEditorState = nice_plug_egui::EguiEditorState;

const CATEGORIES: [&str; 8] = [
    "IMPACT", "DRONE", "PULSE", "GLASS", "NOIR", "COSMIC", "COLLAPSE", "HYBRID",
];

/// The Fracture editor application.
pub struct FractureEditorApp {
    store: Option<Arc<ParamStore>>,
    state: UiState,
    gui: Option<GuiContext>,
}

impl Default for FractureEditorApp {
    fn default() -> Self {
        Self::new()
    }
}

impl FractureEditorApp {
    /// Creates an editor with a private default parameter tree.
    ///
    /// The wrapper should prefer [`FractureEditorApp::with_state`] so the UI
    /// edits the live plugin parameters. The default constructor keeps the
    /// type usable for the standalone harness and headless tests.
    pub fn new() -> Self {
        Self {
            store: None,
            state: UiState::default(),
            gui: None,
        }
    }

    /// Creates an editor bound to the live parameters and telemetry.
    pub fn with_state(params: Arc<FractureParamsNicePlug>, shared: Arc<SharedState>) -> Self {
        Self {
            store: Some(Arc::new(ParamStore::new(params, shared))),
            state: UiState::default(),
            gui: None,
        }
    }

    /// UI-only state (tests and screenshots).
    pub fn state(&self) -> &UiState {
        &self.state
    }

    /// Mutable UI-only state (tests).
    pub fn state_mut(&mut self) -> &mut UiState {
        &mut self.state
    }

    fn ensure_store(&mut self) -> Arc<ParamStore> {
        if self.store.is_none() {
            self.store = Some(Arc::new(ParamStore::new(
                Arc::new(FractureParamsNicePlug::default()),
                Arc::new(SharedState::new()),
            )));
        }
        self.store.as_ref().expect("store just created").clone()
    }

    fn push_undo(&mut self, action: &'static str) {
        let store = self.ensure_store();
        self.state.undo = Some(state::UndoState {
            values: store.snapshot(),
            action,
        });
    }

    fn apply_undo(&mut self, setter: &ParamSetter<'_>) {
        let Some(undo) = self.state.undo.take() else {
            return;
        };
        let store = self.ensure_store();
        store.restore(setter, &undo.values);
        self.state.dirty = true;
        self.state.show_toast(format!("UNDO: {}", undo.action), 2.0);
    }

    fn apply_preset(&mut self, index: usize, setter: &ParamSetter<'_>) {
        let Some(preset) = presets::presets().get(index) else {
            return;
        };
        self.push_undo("preset");
        let store = self.ensure_store();
        let applied = store.apply_preset(preset, setter);
        self.state.preset_index = index;
        self.state.dirty = applied == 0;
        self.state
            .show_toast(format!("PRESET {}", preset.name.to_uppercase()), 2.0);
    }

    fn apply_init(&mut self, setter: &ParamSetter<'_>) {
        self.push_undo("init");
        let store = self.ensure_store();
        for spec in crate::params::PARAM_SPECS.iter() {
            store.param(spec.id).set_plain(setter, spec.default);
        }
        self.state.preset_index = 0;
        self.state.dirty = false;
        self.state.init_confirm = false;
        self.state.show_toast("INIT APPLIED · FACTORY DEFAULT", 2.0);
    }

    fn toggle_ab(&mut self, setter: &ParamSetter<'_>) {
        let target = self.state.ab_slot.other();
        let index = match target {
            AbSlot::A => 0,
            AbSlot::B => 1,
        };
        let store = self.ensure_store();
        // Capture the slot we are leaving.
        let leaving = match self.state.ab_slot {
            AbSlot::A => 0,
            AbSlot::B => 1,
        };
        self.state.ab[leaving] = store.snapshot();
        self.state.ab_valid[leaving] = true;
        if !self.state.ab_valid[index] {
            self.state.ab[index] = self.state.ab[leaving];
            self.state.ab_valid[index] = true;
        } else {
            self.push_undo("A/B");
        }
        let values = self.state.ab[index];
        store.restore(setter, &values);
        self.state.ab_slot = target;
        self.state
            .show_toast(format!("A/B APPLIED · {}", target.label()), 1.2);
    }

    fn copy_to_b(&mut self) {
        let store = self.ensure_store();
        self.state.ab[1] = store.snapshot();
        self.state.ab_valid[1] = true;
        self.state.show_toast("A → B COPIED", 1.5);
    }

    fn panic(&mut self) {
        let store = self.ensure_store();
        store.shared().send(UiCommand::AllNotesOff);
        store.shared().send(UiCommand::Panic);
        self.state.held = [false; 128];
        self.state.show_toast("PANIC", 1.0);
    }

    fn set_octave(&mut self, octave: i32) {
        let next = octave.clamp(1, 6);
        if next != self.state.octave {
            let store = self.ensure_store();
            for (note, held) in self.state.held.iter_mut().enumerate() {
                if *held {
                    store.shared().send(UiCommand::NoteOff { note: note as u8 });
                    *held = false;
                }
            }
            self.state.octave = next;
        }
    }

    fn handle_shortcuts(&mut self, ui: &Ui, setter: &ParamSetter<'_>) {
        let ctx = ui.ctx();
        let (
            ctrl_tab_next,
            ctrl_tab_prev,
            ctrl_p,
            ctrl_b,
            ctrl_shift_b,
            ctrl_init,
            ctrl_z,
            ctrl_period,
            ctrl_comma,
            ctrl_page,
            esc,
            prev_preset,
            next_preset,
        ) = ctx.input_mut(|input| {
            let ctrl_tab_next = input.consume_key(Modifiers::CTRL, Key::Tab);
            let ctrl_tab_prev = input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
            let ctrl_p = input.consume_key(Modifiers::CTRL, Key::P);
            let ctrl_shift_b = input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::B);
            let ctrl_b = input.consume_key(Modifiers::CTRL, Key::B);
            let ctrl_init = input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::I);
            let ctrl_z = input.consume_key(Modifiers::CTRL, Key::Z);
            let ctrl_period = input.consume_key(Modifiers::CTRL, Key::Period);
            let ctrl_comma = input.consume_key(Modifiers::CTRL, Key::Comma);
            let mut ctrl_page = None;
            for (index, key) in [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
            ]
            .iter()
            .enumerate()
            {
                if input.consume_key(Modifiers::CTRL, *key) {
                    ctrl_page = Some(index);
                }
            }
            let esc = input.key_pressed(Key::Escape);
            let prev_preset = input.key_pressed(Key::OpenBracket);
            let next_preset = input.key_pressed(Key::CloseBracket);
            (
                ctrl_tab_next,
                ctrl_tab_prev,
                ctrl_p,
                ctrl_b,
                ctrl_shift_b,
                ctrl_init,
                ctrl_z,
                ctrl_period,
                ctrl_comma,
                ctrl_page,
                esc,
                prev_preset,
                next_preset,
            )
        });

        if ctrl_tab_next {
            self.state.page = next_page(self.state.page);
            self.state.undo = None;
        }
        if ctrl_tab_prev {
            self.state.page = prev_page(self.state.page);
            self.state.undo = None;
        }
        if let Some(index) = ctrl_page {
            self.state.page = UiPage::ALL[index.min(7)];
            self.state.undo = None;
        }
        if ctrl_p {
            self.state.browser_open = !self.state.browser_open;
            self.state.adv_open = false;
            self.state.settings_open = false;
            self.state.browser_selected = self.state.preset_index;
            if self.state.browser_open {
                self.state.browser_scroll = 0.0;
            }
        }
        if ctrl_comma {
            self.state.settings_open = !self.state.settings_open;
        }
        if ctrl_b {
            if ctrl_shift_b {
                self.copy_to_b();
            } else {
                self.toggle_ab(setter);
            }
        }
        if ctrl_init {
            self.state.init_confirm = true;
        }
        if ctrl_z {
            self.apply_undo(setter);
        }
        if ctrl_period {
            self.panic();
        }
        if esc {
            self.state.browser_open = false;
            self.state.adv_open = false;
            self.state.settings_open = false;
            self.state.init_confirm = false;
            self.state.scrub = 0.0;
        }
        if prev_preset {
            self.step_preset(-1, setter);
        }
        if next_preset {
            self.step_preset(1, setter);
        }
    }

    fn step_preset(&mut self, direction: i32, setter: &ParamSetter<'_>) {
        let count = presets::presets().len();
        if count == 0 {
            self.state.show_toast("PRESET BANK EMPTY", 1.5);
            return;
        }
        let next = (self.state.preset_index as i32 + direction).rem_euclid(count as i32) as usize;
        self.apply_preset(next, setter);
    }

    fn header(&mut self, ui: &mut Ui, store: &ParamStore, setter: &ParamSetter<'_>) {
        let c = Canvas::new();
        let rect = c.rect(0.0, 0.0, DESIGN_W, 64.0);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let top = theme::with_alpha(palette::PANEL_TOP, 245);
        let bottom = theme::with_alpha(palette::PANEL_BOTTOM, 248);
        painter.rect_filled(rect, radius::PANEL, top);
        klyntone_plugin_common::paint::vertical_gradient(
            &painter,
            rect,
            &[(0.0, top), (1.0, bottom)],
        );
        klyntone_plugin_common::paint::horizontal_gradient(
            &painter,
            Rect::from_min_size(pos2(0.0, 63.0), vec2(DESIGN_W, 1.0)),
            &[
                (0.0, Color32::TRANSPARENT),
                (0.2, theme::with_alpha(palette::CYAN, 90)),
                (0.5, theme::with_alpha(palette::MAGENTA, 90)),
                (0.8, theme::with_alpha(palette::PINK, 80)),
                (1.0, Color32::TRANSPARENT),
            ],
        );

        // Original vector mark + wordmark.
        let center = pos2(33.0, 28.0);
        let mut previous = None;
        for index in 0..=24 {
            let t = index as f32 / 24.0;
            let angle = (-2.3 + 3.1 * t).to_radians();
            let point = center + vec2(angle.cos(), angle.sin()) * 13.0;
            if let Some(last) = previous {
                ui.painter()
                    .line_segment([last, point], Stroke::new(1.8, palette::CYAN_LIGHT));
            }
            previous = Some(point);
        }
        ui.painter()
            .circle_filled(center + vec2(4.0, -11.0), 2.0, palette::AMBER);
        mono(ui, c, 54.0, 22.0, "KLYNTONE //", 7.0, palette::MUTED);
        ui.painter().text(
            c.pos(54.0, 39.0),
            Align2::LEFT_CENTER,
            "FRACTURE",
            theme::font_wordmark(22.0),
            palette::TEXT_BRIGHT,
        );

        // Preset well.
        let well = c.rect(296.0, 12.0, 520.0, 40.0);
        painter.rect_filled(well, radius::CONTROL, palette::WELL);
        painter.rect_stroke(
            well,
            radius::CONTROL,
            Stroke::new(1.0, palette::LINE),
            StrokeKind::Inside,
        );
        let count = presets::presets().len();
        mono(
            ui,
            c,
            310.0,
            24.0,
            if count == 0 {
                "PRESET 00 / 00".to_owned()
            } else {
                format!("PRESET {:02} / {:02}", self.state.preset_index + 1, count)
            },
            6.5,
            palette::MUTED,
        );
        let name_rect = c.rect(306.0, 34.0, 320.0, 18.0);
        let name_response = ui.interact(
            name_rect,
            Id::unique("fracture-preset-name"),
            egui::Sense::click(),
        );
        ui.painter().text(
            c.pos(310.0, 44.0),
            Align2::LEFT_CENTER,
            self.state.preset_name(),
            theme::font_ui_medium(14.0),
            if name_response.hovered() {
                palette::CYAN_LIGHT
            } else {
                palette::TEXT_BRIGHT
            },
        );
        if self.state.dirty {
            ui.painter()
                .circle_filled(c.pos(550.0, 43.0), 3.0, palette::AMBER);
            mono(ui, c, 558.0, 43.0, "EDITED", 6.0, palette::AMBER);
        } else if self.state.preset_index == 0 {
            mono(ui, c, 550.0, 43.0, "FACTORY DEFAULT", 6.0, palette::MUTED);
        }
        if name_response
            .on_hover_text("Open the preset browser (Ctrl+P)")
            .clicked()
        {
            self.state.browser_open = true;
            self.state.adv_open = false;
            self.state.browser_selected = self.state.preset_index;
            self.state.browser_scroll = 0.0;
        }
        if arrow(ui, c.rect(272.0, 20.0, 20.0, 28.0), true, "preset-prev") {
            self.step_preset(-1, setter);
        }
        if arrow(ui, c.rect(820.0, 20.0, 20.0, 28.0), false, "preset-next") {
            self.step_preset(1, setter);
        }
        let factory = self.state.preset_index == 0;
        let category = if factory {
            "FACTORY".to_owned()
        } else {
            self.state.preset_category().to_uppercase()
        };
        if chip(
            ui,
            c.rect(832.0, 22.0, 72.0, 20.0),
            &category,
            !factory,
            accent::MAGENTA,
            "preset-category",
        ) {
            self.state.browser_open = true;
            self.state.browser_selected = self.state.preset_index;
            self.state.browser_scroll = 0.0;
        }

        // A/B segmented.
        for (index, slot) in [AbSlot::A, AbSlot::B].iter().enumerate() {
            let rect = c.rect(920.0 + index as f32 * 28.0, 20.0, 26.0, 24.0);
            let selected = self.state.ab_slot == *slot;
            if kit::tab(
                ui,
                rect,
                slot.label(),
                selected,
                if selected {
                    palette::AMBER
                } else {
                    palette::LINE_BRIGHT
                },
            ) {
                toast_ab(&mut self.state, *slot);
                self.toggle_ab(setter);
            }
        }

        // Freeze / collapse quick actions.
        let frozen = on(store, "tc_freeze");
        if chip(
            ui,
            c.rect(980.0, 20.0, 66.0, 24.0),
            "FREEZE",
            frozen,
            accent::AMBER,
            "header-freeze",
        ) {
            store
                .param("tc_freeze")
                .set_plain(setter, if frozen { 0.0 } else { 1.0 });
            self.state.dirty = true;
        }
        if chip(
            ui,
            c.rect(1050.0, 20.0, 74.0, 24.0),
            "COLLAPSE",
            false,
            accent::PINK,
            "header-collapse",
        ) {
            self.state.page = UiPage::Temporal;
            self.state.temporal_tab = TemporalTab::Collapse;
            self.state.undo = None;
        }

        // Gear / ADV.
        if icon_button(
            ui,
            c.rect(1192.0, 16.0, 32.0, 32.0),
            "⚙",
            self.state.settings_open,
        ) {
            self.state.settings_open = !self.state.settings_open;
            self.state.adv_open = false;
        }
        if icon_button(
            ui,
            c.rect(1232.0, 16.0, 32.0, 32.0),
            "ADV",
            self.state.adv_open,
        ) {
            self.state.adv_open = !self.state.adv_open;
            self.state.settings_open = false;
        }

        // Bottom status line.
        let shared = store.shared();
        let cpu = shared.cpu().clamp(0.0, 100.0);
        let voices = shared.active_voice_count();
        let tempo = shared.tempo();
        let midi_channel = plain(store, "midi_channel").round() as i32;
        let mpe_voices = (0..16)
            .filter(|index| {
                shared.voice_note(*index).is_some() || shared.voice_pressure(*index) > 0.01
            })
            .count();
        let oversample = plain(store, "oversample").round() as i32;
        let latency = match oversample {
            0 => 0,
            2 => 100,
            _ => 50,
        };
        let y = 59.0;
        mono(
            ui,
            c,
            16.0,
            y,
            format!("SYNC {tempo:.1}"),
            7.0,
            palette::TEXT,
        );
        mono(
            ui,
            c,
            106.0,
            y,
            format!("CPU {cpu:.0}%"),
            7.0,
            if cpu > 80.0 {
                palette::AMBER
            } else {
                palette::MUTED
            },
        );
        mono(
            ui,
            c,
            186.0,
            y,
            format!("VOICES {voices:02} / 16"),
            7.0,
            palette::TEXT,
        );
        if midi_channel == 0 {
            mono(
                ui,
                c,
                306.0,
                y,
                format!("MPE · {mpe_voices}"),
                7.0,
                if mpe_voices > 0 {
                    palette::AMBER
                } else {
                    palette::MUTED
                },
            );
        } else {
            mono(
                ui,
                c,
                306.0,
                y,
                format!("CH {midi_channel}"),
                7.0,
                palette::AMBER,
            );
        }
        mono(
            ui,
            c,
            400.0,
            y,
            format!("LAT {latency}"),
            7.0,
            palette::MUTED,
        );
        mono(
            ui,
            c,
            470.0,
            y,
            match oversample {
                0 => "1×".to_owned(),
                2 => "4×".to_owned(),
                _ => "2×".to_owned(),
            },
            7.0,
            if oversample == 2 {
                palette::AMBER
            } else {
                palette::MUTED
            },
        );
        if shared.dropped_events() > 0 {
            mono(ui, c, 520.0, y, "DROP", 7.0, palette::AMBER);
        }
    }

    fn footer(&mut self, ui: &mut Ui, store: &ParamStore) {
        let c = Canvas::new();
        let rect = c.rect(0.0, 688.0, DESIGN_W, 112.0);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            theme::with_alpha(palette::PANEL, 235),
        );
        painter.line_segment(
            [pos2(0.0, 688.0), pos2(DESIGN_W, 688.0)],
            Stroke::new(1.0, palette::LINE),
        );
        mono(
            ui,
            c,
            16.0,
            696.0,
            "AUDITION · C3–B4 · VELOCITY BY Y",
            6.0,
            palette::MUTED,
        );
        mono_right(ui, c, 1256.0, 696.0, "PANIC · CTRL+.", 6.0, palette::MUTED);

        // Two-octave keyboard, routed to the lock-free command ring.
        let first = kit::audition_first_note(self.state.octave);
        let held = self.state.held;
        let mut held_next = held;
        let shared = store.shared().clone();
        let keyboard = c.rect(16.0, 704.0, 744.0, 76.0);
        let at_ui = |ui: &mut Ui| {
            klyntone_plugin_common::widgets::PianoKeyboard::new(
                "fracture-audition",
                first,
                &|note| held.get(note as usize).copied().unwrap_or(false),
                &mut |event| match event {
                    klyntone_plugin_common::widgets::NoteEvent::On { note, velocity } => {
                        held_next[note as usize] = true;
                        shared.send(UiCommand::NoteOn {
                            note,
                            velocity: (velocity.clamp(0.0, 1.0) * 127.0).round() as u8,
                        });
                    }
                    klyntone_plugin_common::widgets::NoteEvent::Off { note } => {
                        held_next[note as usize] = false;
                        shared.send(UiCommand::NoteOff { note });
                    }
                },
            )
            .width(keyboard.width())
            .height(keyboard.height())
            .show(ui);
        };
        at(ui, keyboard, at_ui);
        self.state.held = held_next;

        // Octave controls.
        if chip(
            ui,
            c.rect(766.0, 704.0, 24.0, 22.0),
            "−",
            false,
            accent::CYAN,
            "oct-down",
        ) {
            self.set_octave(self.state.octave - 1);
        }
        if chip(
            ui,
            c.rect(794.0, 704.0, 24.0, 22.0),
            "+",
            false,
            accent::CYAN,
            "oct-up",
        ) {
            self.set_octave(self.state.octave + 1);
        }
        mono(
            ui,
            c,
            766.0,
            738.0,
            format!("OCT {}", self.state.octave),
            7.0,
            palette::TEXT,
        );

        // Voices and aftertouch.
        voice_leds_16(ui, c.rect(818.0, 704.0, 182.0, 72.0), store);
        aftertouch_16(ui, c.rect(1024.0, 704.0, 180.0, 72.0), store);

        // Stereo meter.
        let (left, right) = store.shared().peaks();
        let left_db = linear_to_db(left);
        let right_db = linear_to_db(right);
        let meter = c.rect(1232.0, 704.0, 20.0, 76.0);
        at(ui, meter, |ui| {
            klyntone_plugin_common::widgets::StereoMeter::new(
                "fracture-footer-meter",
                (left_db, right_db),
            )
            .height(76.0)
            .scale(false)
            .show(ui);
        });
        mono_right(
            ui,
            c,
            1228.0,
            724.0,
            format!("{left_db:+.0}"),
            6.5,
            palette::MUTED,
        );
        mono_right(
            ui,
            c,
            1228.0,
            760.0,
            format!("{right_db:+.0}"),
            6.5,
            palette::MUTED,
        );
        mono_right(
            ui,
            c,
            1256.0,
            788.0,
            format!("{:.0}%", self.state.cpu_smooth),
            6.0,
            palette::MUTED,
        );
    }

    fn preset_browser(&mut self, ui: &mut Ui, setter: &ParamSetter<'_>) {
        if !self.state.browser_open {
            return;
        }
        let c = Canvas::new();
        let panel = c.rect(280.0, 140.0, 720.0, 520.0);
        let bank = presets::presets();
        let mut close = false;
        let mut apply = None;
        let mut search = std::mem::take(&mut self.state.browser_search);
        let mut filter = self.state.browser_filter;
        let mut selected = self.state.browser_selected;

        kit::at_clip(ui, panel, panel.expand(16.0), |ui| {
            klyntone_plugin_common::widgets::GlowPanel::new(palette::MAGENTA)
                .size(panel.size())
                .title("PRESET BROWSER")
                .meta(&format!("{} PRESETS", bank.len()))
                .halo(true)
                .show(ui, |ui| {
                    let search_rect =
                        Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 24.0));
                    ui.add_sized(
                        search_rect.size(),
                        egui::TextEdit::singleline(&mut search)
                            .hint_text("Search name, category, description or tag"),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if klyntone_plugin_common::widgets::NeonButton::new(
                            "preset-filter-all",
                            "ALL",
                        )
                        .selected(filter.is_none())
                        .accent(accent::CYAN)
                        .size(vec2(44.0, 20.0))
                        .show(ui)
                        .clicked()
                        {
                            filter = None;
                        }
                        for (index, category) in CATEGORIES.iter().enumerate() {
                            let active = filter == Some(index);
                            if klyntone_plugin_common::widgets::NeonButton::new(
                                ("preset-filter", index),
                                category,
                            )
                            .selected(active)
                            .accent(accent_for_category(index))
                            .size(vec2(76.0, 20.0))
                            .show(ui)
                            .clicked()
                            {
                                filter = Some(index);
                            }
                        }
                    });
                    ui.add_space(6.0);
                    let query = search.trim().to_lowercase();
                    let matches = |preset: &presets::Preset| {
                        let category_ok = filter
                            .map(|index| CATEGORIES[index].eq_ignore_ascii_case(&preset.category))
                            .unwrap_or(true);
                        let text_ok = query.is_empty()
                            || preset.name.to_lowercase().contains(&query)
                            || preset.category.to_lowercase().contains(&query)
                            || preset.description.to_lowercase().contains(&query)
                            || preset
                                .tags
                                .iter()
                                .any(|tag| tag.to_lowercase().contains(&query));
                        category_ok && text_ok
                    };
                    let visible: Vec<usize> = bank
                        .iter()
                        .enumerate()
                        .filter(|(_, preset)| matches(preset))
                        .map(|(index, _)| index)
                        .collect();
                    let mut shown = 0usize;
                    let mut last_category = String::new();
                    let list_width = (ui.available_width() - 12.0).max(120.0);
                    let scroll_output = egui::ScrollArea::vertical()
                        .id_salt("fracture-preset-list")
                        .max_width(list_width)
                        .max_height(330.0)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                        )
                        .vertical_scroll_offset(self.state.browser_scroll)
                        .show(ui, |ui| {
                            if bank.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new("PRESET BANK EMPTY")
                                        .font(theme::font_data(10.0))
                                        .color(palette::AMBER),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Engine uses factory defaults. WP12 fills the read-only bank.",
                                    )
                                    .font(theme::font_data(7.0))
                                    .color(palette::MUTED),
                                );
                            }
                            for index in &visible {
                                let preset = &bank[*index];
                                if !preset.category.eq_ignore_ascii_case(&last_category) {
                                    last_category = preset.category.clone();
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(preset.category.to_uppercase())
                                            .font(theme::font_data(7.0))
                                            .color(palette::MUTED),
                                    );
                                }
                                let row_width = ui.available_width().max(120.0);
                                let label = format!("{:02}   {}", index + 1, preset.name);
                                if klyntone_plugin_common::widgets::NeonButton::new(
                                    ("preset-row", *index),
                                    &label,
                                )
                                .selected(*index == selected)
                                .accent(accent::MAGENTA)
                                .size(vec2(row_width, 24.0))
                                .show(ui)
                                .on_hover_text(&preset.description)
                                .clicked()
                                {
                                    apply = Some(*index);
                                }
                                shown += 1;
                            }
                            if shown == 0 && !bank.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new("No presets match this search.")
                                        .font(theme::font_data(8.0))
                                        .color(palette::MUTED),
                                );
                                if klyntone_plugin_common::widgets::NeonButton::new(
                                    "preset-clear",
                                    "CLEAR FILTER",
                                )
                                .size(vec2(104.0, 22.0))
                                .show(ui)
                                .clicked()
                                {
                                    search.clear();
                                    filter = None;
                                }
                            }
                        });
                    let list_global = ui
                        .ctx()
                        .layer_transform_to_global(ui.layer_id())
                        .map(|to_global| to_global * scroll_output.inner_rect)
                        .unwrap_or(scroll_output.inner_rect);
                    let (pointer_over_list, wheel) = ui.ctx().input(|input| {
                        (
                            input
                                .pointer
                                .interact_pos()
                                .is_some_and(|pointer| list_global.contains(pointer)),
                            input.smooth_scroll_delta.y,
                        )
                    });
                    let max_scroll = (scroll_output.content_size.y
                        - scroll_output.inner_rect.height())
                    .max(0.0);
                    if pointer_over_list && wheel.abs() > 0.1 {
                        self.state.browser_scroll =
                            (self.state.browser_scroll - wheel).clamp(0.0, max_scroll);
                    } else {
                        self.state.browser_scroll =
                            scroll_output.state.unclamped_offset().y.clamp(0.0, max_scroll);
                    }
                    if max_scroll > 0.0 {
                        let track = Rect::from_min_size(
                            pos2(scroll_output.inner_rect.right() + 3.0,
                                 scroll_output.inner_rect.top() + 2.0),
                            vec2(4.0, scroll_output.inner_rect.height() - 4.0),
                        );
                        let thumb_h = (track.height() * scroll_output.inner_rect.height()
                            / scroll_output.content_size.y.max(1.0))
                            .clamp(24.0, track.height());
                        let t = (self.state.browser_scroll / max_scroll).clamp(0.0, 1.0);
                        let thumb = Rect::from_min_size(
                            pos2(track.left(), track.top() + (track.height() - thumb_h) * t),
                            vec2(track.width(), thumb_h),
                        );
                        let bar = ui.interact(
                            track.expand2(vec2(4.0, 0.0)),
                            Id::unique("fracture-preset-scrollbar"),
                            egui::Sense::click_and_drag(),
                        );
                        if (bar.dragged() || bar.clicked())
                            && let Some(pointer) = bar.interact_pointer_pos()
                            && let Some(to_local) = ui
                                .ctx()
                                .layer_transform_from_global(ui.layer_id())
                        {
                            let local = to_local * pointer;
                            let usable = (track.height() - thumb_h).max(1.0);
                            let t = ((local.y - track.top() - thumb_h * 0.5) / usable)
                                .clamp(0.0, 1.0);
                            self.state.browser_scroll = t * max_scroll;
                        }
                        let painter = ui.painter().with_clip_rect(ui.clip_rect());
                        painter.rect_filled(track, radius::PILL,
                            theme::with_alpha(palette::MUTED, 80));
                        painter.rect_filled(thumb, radius::PILL, palette::MAGENTA);
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        klyntone_plugin_common::widgets::NeonTag::new("READ-ONLY BANK")
                            .accent(accent::MAGENTA)
                            .show(ui);
                        if klyntone_plugin_common::widgets::NeonButton::new(
                            "preset-close",
                            "CLOSE",
                        )
                        .size(vec2(64.0, 20.0))
                        .show(ui)
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
        });

        // Keyboard navigation inside the browser.
        let (up, down, enter) = ui.ctx().input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
                input.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        if let Some(index) = apply {
            self.state.browser_open = false;
            self.apply_preset(index, setter);
        } else if close || ui.ctx().input(|input| input.key_pressed(Key::Escape)) {
            self.state.browser_open = false;
        } else if self.state.browser_open {
            if up {
                selected = selected.saturating_sub(1);
            }
            if down && !bank.is_empty() {
                selected = (selected + 1).min(bank.len() - 1);
            }
            if enter && !bank.is_empty() {
                self.state.browser_open = false;
                self.apply_preset(selected.min(bank.len() - 1), setter);
            }
        }
        self.state.browser_search = search;
        self.state.browser_filter = filter;
        self.state.browser_selected = selected;
    }

    fn advanced_drawer(&mut self, ui: &mut Ui, store: &ParamStore, setter: &ParamSetter<'_>) {
        if !self.state.adv_open {
            return;
        }
        let c = Canvas::new();
        let panel = c.rect(844.0, 120.0, 420.0, 560.0);
        kit::at_clip(ui, panel, panel.expand(12.0), |ui| {
            klyntone_plugin_common::widgets::GlowPanel::new(palette::CYAN)
                .size(panel.size())
                .title("ADVANCED")
                .meta("SYSTEM")
                .halo(true)
                .show(ui, |ui| {
                    let mut dirty = self.state.dirty;
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 44.0,
                        "QUALITY",
                        7.0,
                        palette::MUTED,
                    );
                    segmented(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 52.0),
                            vec2(160.0, 22.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "oversample",
                        accent::CYAN,
                    );
                    segmented(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 188.0, panel.top() + 52.0),
                            vec2(200.0, 22.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "quality",
                        accent::MAGENTA,
                    );
                    knob(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 84.0),
                            vec2(116.0, 74.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "rng_seed",
                        "RNG SEED",
                        38.0,
                        accent::CYAN,
                        false,
                        false,
                    );
                    knob(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 136.0, panel.top() + 84.0),
                            vec2(116.0, 74.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "phase_random",
                        "PHASE RAND",
                        38.0,
                        accent::CYAN,
                        false,
                        false,
                    );
                    knob(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 254.0, panel.top() + 84.0),
                            vec2(116.0, 74.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "osc_drift",
                        "OSC DRIFT",
                        38.0,
                        accent::CYAN,
                        false,
                        false,
                    );
                    slider_row(
                        ui,
                        panel.left() + 18.0,
                        panel.top() + 166.0,
                        panel.width() - 36.0,
                        store,
                        setter,
                        &mut dirty,
                        "smoothing_ms",
                        "SMOOTHING",
                        accent::CYAN,
                    );
                    toggle(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 196.0),
                            vec2(96.0, 24.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "dc_block_on",
                        accent::CYAN,
                    );
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 124.0,
                        panel.top() + 208.0,
                        "DC BLOCK",
                        6.5,
                        palette::MUTED,
                    );
                    segmented(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 230.0),
                            vec2(384.0, 22.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "voice_steal_mode",
                        accent::MAGENTA,
                    );
                    toggle(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 262.0),
                            vec2(110.0, 24.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "mono_retrigger",
                        accent::MAGENTA,
                    );
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 136.0,
                        panel.top() + 274.0,
                        "MONO RETRIG",
                        6.5,
                        palette::MUTED,
                    );
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 300.0,
                        "MIDI CHANNEL",
                        7.0,
                        palette::MUTED,
                    );
                    kit::stepper(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 308.0),
                            vec2(190.0, 24.0),
                        ),
                        store,
                        setter,
                        &mut dirty,
                        "midi_channel",
                        accent::AMBER,
                    );
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 218.0,
                        panel.top() + 320.0,
                        "MPE requires OMNI",
                        6.5,
                        palette::MUTED,
                    );
                    let modes = plain(store, "resonator_modes").round() as i32;
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 350.0,
                        format!("RESONATOR MODES {modes:02} · linked to RESONANCE"),
                        6.5,
                        palette::MUTED,
                    );
                    if chip(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 360.0),
                            vec2(190.0, 24.0),
                        ),
                        "OPEN RESONANCE",
                        false,
                        accent::MAGENTA,
                        "adv-open-resonance",
                    ) {
                        self.state.page = UiPage::Resonance;
                        self.state.adv_open = false;
                        self.state.undo = None;
                    }
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 404.0,
                        "DIAGNOSTICS",
                        7.0,
                        palette::MUTED,
                    );
                    let shared = store.shared();
                    let dropped = shared.dropped_events();
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 424.0,
                        format!(
                            "NaN {} · DROPPED {} · CPU {:.0}%",
                            shared.nan_events.load(Ordering::Relaxed),
                            dropped,
                            shared.cpu()
                        ),
                        6.5,
                        if dropped > 0 {
                            palette::AMBER
                        } else {
                            palette::MUTED
                        },
                    );
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 448.0,
                        "RESET parameters apply a controlled crossfade at the next block.",
                        6.5,
                        palette::MUTED,
                    );
                    if chip(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.right() - 84.0, panel.top() + 470.0),
                            vec2(66.0, 22.0),
                        ),
                        "CLOSE",
                        false,
                        accent::CYAN,
                        "adv-close",
                    ) {
                        self.state.adv_open = false;
                    }
                    self.state.dirty = dirty;
                });
        });
    }

    fn settings_drawer(&mut self, ui: &mut Ui) {
        if !self.state.settings_open {
            return;
        }
        let c = Canvas::new();
        let panel = c.rect(880.0, 120.0, 384.0, 220.0);
        kit::at_clip(ui, panel, panel.expand(12.0), |ui| {
            klyntone_plugin_common::widgets::GlowPanel::new(palette::CYAN)
                .size(panel.size())
                .title("SETTINGS")
                .meta("SESSION")
                .halo(true)
                .show(ui, |ui| {
                    let rect = Rect::from_min_size(
                        pos2(panel.left() + 18.0, panel.top() + 40.0),
                        vec2(348.0, 26.0),
                    );
                    if chip(
                        ui,
                        rect,
                        if self.state.reduced_motion {
                            "REDUCED MOTION · ON"
                        } else {
                            "REDUCED MOTION · OFF"
                        },
                        self.state.reduced_motion,
                        accent::CYAN,
                        "settings-reduced",
                    ) {
                        self.state.reduced_motion = !self.state.reduced_motion;
                    }
                    if chip(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 74.0),
                            vec2(348.0, 26.0),
                        ),
                        if self.state.show_tooltips {
                            "TOOLTIPS · ON"
                        } else {
                            "TOOLTIPS · OFF"
                        },
                        self.state.show_tooltips,
                        accent::MAGENTA,
                        "settings-tooltips",
                    ) {
                        self.state.show_tooltips = !self.state.show_tooltips;
                    }
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 122.0,
                        "UI preferences are editor-session only and never change the audio.",
                        6.5,
                        palette::MUTED,
                    );
                    if chip(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 140.0),
                            vec2(66.0, 22.0),
                        ),
                        "CLOSE",
                        false,
                        accent::CYAN,
                        "settings-close",
                    ) {
                        self.state.settings_open = false;
                    }
                });
        });
    }

    fn init_dialog(&mut self, ui: &mut Ui, setter: &ParamSetter<'_>) {
        if !self.state.init_confirm {
            return;
        }
        let c = Canvas::new();
        let panel = c.rect(440.0, 300.0, 400.0, 140.0);
        kit::at_clip(ui, panel, panel.expand(12.0), |ui| {
            klyntone_plugin_common::widgets::GlowPanel::new(palette::AMBER)
                .size(panel.size())
                .title("APPLY INIT?")
                .meta("DESTRUCTIVE")
                .halo(true)
                .show(ui, |ui| {
                    mono(
                        ui,
                        Canvas::new(),
                        panel.left() + 18.0,
                        panel.top() + 48.0,
                        "This discards the current edit. Ctrl+Z restores it once.",
                        7.0,
                        palette::MUTED,
                    );
                    if chip(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 18.0, panel.top() + 78.0),
                            vec2(150.0, 28.0),
                        ),
                        "APPLY INIT",
                        true,
                        accent::AMBER,
                        "init-confirm",
                    ) {
                        self.apply_init(setter);
                    }
                    if chip(
                        ui,
                        Rect::from_min_size(
                            pos2(panel.left() + 180.0, panel.top() + 78.0),
                            vec2(100.0, 28.0),
                        ),
                        "CANCEL",
                        false,
                        accent::CYAN,
                        "init-cancel",
                    ) {
                        self.state.init_confirm = false;
                    }
                });
        });
    }

    fn toast(&mut self, ui: &mut Ui) {
        let Some(text) = self.state.tick_toast(0.016) else {
            return;
        };
        let c = Canvas::new();
        let rect = c.rect(904.0, 640.0, 360.0, 30.0);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(
            rect,
            radius::CONTROL,
            theme::with_alpha(palette::PANEL, 235),
        );
        painter.rect_stroke(
            rect,
            radius::CONTROL,
            Stroke::new(1.0, palette::CYAN),
            StrokeKind::Inside,
        );
        mono_center(
            ui,
            c,
            rect.center().x,
            rect.center().y,
            text,
            7.0,
            palette::TEXT_BRIGHT,
        );
    }

    /// Draws the whole editor into `ui`. Public for the headless test harness.
    pub fn draw(&mut self, ui: &mut Ui, setter: &ParamSetter<'_>) {
        ui.ctx()
            .request_repaint_after(Duration::from_millis(if self.state.reduced_motion {
                100
            } else {
                33
            }));
        self.ensure_store();
        self.handle_shortcuts(ui, setter);

        let dt = ui.ctx().input(|input| input.stable_dt).min(0.25);
        let now = ui.ctx().input(|input| input.time);
        let _ = now;
        let screen = ui.ctx().input(|input| input.viewport_rect().size());
        let store = self.ensure_store();
        let cpu = store.shared().cpu();
        self.state.cpu_smooth += (cpu - self.state.cpu_smooth) * dt * 6.0;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette::BG))
            .show(ui, |ui| {
                let viewport = ui.max_rect();
                let layout = layout_for(viewport);
                let compact = layout.scroll || screen.x < MIN_W || screen.y < MIN_H;
                if compact {
                    // Below the supported minimum the canvas keeps the 0.78
                    // scale and pans inside the viewport instead of shrinking
                    // text further. Wheel (Shift = horizontal) and the painted
                    // scrollbars move the same transformed layer used for
                    // hit-testing.
                    let content = vec2(DESIGN_W, DESIGN_H) * layout.scale;
                    let max = (content - viewport.size()).max(vec2(0.0, 0.0));
                    let scroll_delta = ui.ctx().input(|input| {
                        let wheel = input.smooth_scroll_delta;
                        if input.modifiers.shift {
                            vec2(wheel.y, 0.0)
                        } else {
                            vec2(wheel.x, wheel.y)
                        }
                    });
                    self.state.scroll -= scroll_delta;
                    self.state.scroll.x = self.state.scroll.x.clamp(0.0, max.x);
                    self.state.scroll.y = self.state.scroll.y.clamp(0.0, max.y);
                    let origin = viewport.min - self.state.scroll;
                    self.draw_canvas(ui, &store, setter, origin, layout.scale, viewport, true);
                    scrollbars(ui, viewport, content, self.state.scroll);
                } else {
                    let transform = canvas_transform(viewport);
                    self.draw_canvas(
                        ui,
                        &store,
                        setter,
                        transform.translation.to_pos2(),
                        transform.scaling,
                        viewport,
                        false,
                    );
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_canvas(
        &mut self,
        ui: &mut Ui,
        store: &ParamStore,
        setter: &ParamSetter<'_>,
        origin: egui::Pos2,
        scale: f32,
        viewport: Rect,
        compact: bool,
    ) {
        let layer = canvas_layer_id();
        ui.ctx().set_transform_layer(
            layer,
            egui::emath::TSTransform::new(origin.to_vec2(), scale),
        );
        let canvas_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(DESIGN_W, DESIGN_H));
        let visible = Rect::from_min_max(
            ((viewport.min - origin) / scale).to_pos2(),
            ((viewport.max - origin) / scale).to_pos2(),
        );
        let clip = canvas_rect.intersect(visible);
        ui.scope_builder(
            egui::UiBuilder::new()
                .layer_id(layer)
                .max_rect(canvas_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.set_clip_rect(clip);
                let painter = ui.painter().with_clip_rect(clip);
                painter.rect_filled(canvas_rect, egui::CornerRadius::ZERO, palette::BG);
                if !self.state.reduced_motion && !compact {
                    paint_backdrop(ui, canvas_rect);
                }
                let mut dirty = self.state.dirty;
                pages::page(ui, store, setter, &mut dirty, &mut self.state);
                self.state.dirty = dirty;
                self.header(ui, store, setter);
                self.footer(ui, store);
                self.preset_browser(ui, setter);
                self.advanced_drawer(ui, store, setter);
                self.settings_drawer(ui);
                self.init_dialog(ui, setter);
                self.toast(ui);
                if compact {
                    mono(
                        ui,
                        Canvas::new(),
                        16.0,
                        16.0,
                        "COMPACT · SCROLL",
                        6.0,
                        palette::AMBER,
                    );
                }
            },
        );
    }

    /// Paints the inert shell (kept for compatibility with WP0 callers/tests).
    pub fn ui(&self, ctx: &egui::Context) {
        theme::apply_theme(ctx);
    }
}

impl NiceEguiApp for FractureEditorApp {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut EditorFrame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        theme::apply_theme(&egui_ctx);
        self.gui = Some(nice_gui_ctx);
        self.ensure_store();
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut EditorFrame) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = gui.param_setter();
        self.draw(ui, &setter);
    }
}

fn scrollbars(ui: &Ui, viewport: Rect, content: egui::Vec2, offset: egui::Vec2) {
    let painter = ui.painter().with_clip_rect(viewport);
    let bar_color = palette::LINE;
    let handle_color = palette::CYAN;
    if content.y > viewport.height() + 1.0 {
        let track = Rect::from_min_max(
            pos2(viewport.right() - 6.0, viewport.top() + 2.0),
            pos2(viewport.right() - 2.0, viewport.bottom() - 2.0),
        );
        painter.rect_filled(track, radius::PILL, bar_color);
        let ratio = viewport.height() / content.y;
        let height = (track.height() * ratio).max(24.0);
        let t = offset.y / (content.y - viewport.height()).max(1.0);
        let handle = Rect::from_min_size(
            pos2(track.left(), track.top() + (track.height() - height) * t),
            vec2(track.width(), height),
        );
        painter.rect_filled(handle, radius::PILL, handle_color);
    }
    if content.x > viewport.width() + 1.0 {
        let track = Rect::from_min_max(
            pos2(viewport.left() + 2.0, viewport.bottom() - 6.0),
            pos2(viewport.right() - 8.0, viewport.bottom() - 2.0),
        );
        painter.rect_filled(track, radius::PILL, bar_color);
        let ratio = viewport.width() / content.x;
        let width = (track.width() * ratio).max(24.0);
        let t = offset.x / (content.x - viewport.width()).max(1.0);
        let handle = Rect::from_min_size(
            pos2(track.left() + (track.width() - width) * t, track.top()),
            vec2(width, track.height()),
        );
        painter.rect_filled(handle, radius::PILL, handle_color);
    }
}

fn paint_backdrop(ui: &Ui, rect: Rect) {
    let painter = ui.painter().with_clip_rect(rect);
    klyntone_plugin_common::paint::vertical_gradient(
        &painter,
        rect,
        &[
            (0.0, palette::BG),
            (0.55, palette::BG),
            (1.0, theme::with_alpha(palette::BG_CENTER, 160)),
        ],
    );
    painter.circle_filled(
        pos2(640.0, 410.0),
        420.0,
        theme::with_alpha(palette::VIOLET, 6),
    );
    painter.circle_filled(
        pos2(640.0, 410.0),
        260.0,
        theme::with_alpha(palette::MAGENTA_DARK, 8),
    );
    // Three fixed crack polylines, deterministic, alpha 40.
    for (offset, seed) in [(0.0_f32, 0x31u32), (17.0, 0x71), (34.0, 0xB1)] {
        let mut previous = None;
        for index in 0..24 {
            let x = 220.0 + index as f32 * 36.0 + offset;
            let y = 210.0
                + (kit::hash01(seed ^ index) - 0.5) * 52.0
                + (index as f32 * 0.6).sin() * 12.0;
            let point = pos2(x, y);
            if let Some(last) = previous {
                painter.line_segment(
                    [last, point],
                    Stroke::new(1.0, theme::with_alpha(palette::MAGENTA_LIGHT, 36)),
                );
            }
            previous = Some(point);
        }
    }
}

fn arrow(ui: &mut Ui, rect: Rect, left: bool, id: &'static str) -> bool {
    let response = ui.interact(
        rect,
        Id::unique(("fracture-arrow", id)),
        egui::Sense::click(),
    );
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    if response.hovered() {
        painter.rect_filled(rect, radius::CONTROL, palette::PANEL_HOVER);
    }
    let center = rect.center();
    let direction = if left { -1.0 } else { 1.0 };
    let color = if response.hovered() {
        palette::CYAN_LIGHT
    } else {
        palette::MUTED
    };
    painter.line_segment(
        [
            center + vec2(3.0 * direction, -5.0),
            center + vec2(-3.0 * direction, 0.0),
        ],
        Stroke::new(1.5, color),
    );
    painter.line_segment(
        [
            center + vec2(-3.0 * direction, 0.0),
            center + vec2(3.0 * direction, 5.0),
        ],
        Stroke::new(1.5, color),
    );
    response.widget_info(|| {
        WidgetInfo::labeled(Role::Button, true, if left { "Previous" } else { "Next" })
    });
    response.clicked()
}

fn icon_button(ui: &mut Ui, rect: Rect, text: &str, selected: bool) -> bool {
    let response = ui.interact(
        rect,
        Id::unique(("fracture-icon", text)),
        egui::Sense::click(),
    );
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    painter.rect_filled(
        rect,
        radius::CONTROL,
        if selected {
            theme::with_alpha(palette::CYAN, 40)
        } else if response.hovered() {
            palette::PANEL_HOVER
        } else {
            palette::WELL
        },
    );
    painter.rect_stroke(
        rect,
        radius::CONTROL,
        Stroke::new(
            1.0,
            if selected {
                palette::CYAN
            } else {
                palette::LINE
            },
        ),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        if text.len() > 2 {
            theme::font_data(6.0)
        } else {
            theme::font_ui_semibold(13.0)
        },
        palette::TEXT,
    );
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, text));
    response.clicked()
}

fn voice_leds_16(ui: &mut Ui, rect: Rect, store: &ParamStore) {
    let shared = store.shared();
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    mono(
        ui,
        Canvas::new(),
        rect.left(),
        rect.top() - 2.0,
        "VOICES",
        6.5,
        palette::MUTED,
    );
    mono_right(
        ui,
        Canvas::new(),
        rect.right(),
        rect.top() - 2.0,
        format!("{:02} / 16", shared.active_voice_count()),
        6.5,
        palette::TEXT,
    );
    for index in 0..16 {
        let column = index % 8;
        let row = index / 8;
        let center = pos2(
            rect.left() + 10.0 + column as f32 * 22.0,
            rect.top() + 22.0 + row as f32 * 22.0,
        );
        let note = shared.voice_note(index);
        let pressure = shared.voice_pressure(index);
        let active = note.is_some();
        let color = if pressure > 0.6 {
            palette::AMBER
        } else if active {
            palette::CYAN
        } else {
            palette::LINE_BRIGHT
        };
        painter.circle_filled(center, 6.0, if active { color } else { palette::WELL });
        painter.circle_stroke(
            center,
            6.0,
            Stroke::new(1.0, if active { color } else { palette::LINE }),
        );
        painter.text(
            center,
            Align2::CENTER_CENTER,
            format!("{}", index + 1),
            theme::font_data(5.0),
            if active { palette::INK } else { palette::MUTED },
        );
        if active && pressure > 0.01 {
            let ring = 6.0 + pressure * 3.0;
            painter.circle_stroke(
                center,
                ring,
                Stroke::new(1.0, theme::with_alpha(palette::AMBER, 180)),
            );
        }
    }
    let group = ui.interact(
        rect,
        Id::unique("fracture-voice-led-group"),
        egui::Sense::hover(),
    );
    group.widget_info(|| {
        WidgetInfo::labeled(
            Role::Group,
            true,
            format!("Voices {} of 16", shared.active_voice_count()),
        )
    });
    let _ = group
        .on_hover_text("Voice LEDs: active voices are filled; pressure above 60% turns amber.");
}

fn aftertouch_16(ui: &mut Ui, rect: Rect, store: &ParamStore) {
    let shared = store.shared();
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let average = (0..16)
        .map(|index| shared.voice_pressure(index))
        .sum::<f32>()
        / 16.0;
    mono(
        ui,
        Canvas::new(),
        rect.left(),
        rect.top() - 2.0,
        "AFTERTOUCH",
        6.5,
        palette::MUTED,
    );
    mono_right(
        ui,
        Canvas::new(),
        rect.right(),
        rect.top() - 2.0,
        format!("{:.0}%", average * 100.0),
        6.5,
        palette::AMBER,
    );
    for index in 0..16 {
        let column = index % 8;
        let row = index / 8;
        let x = rect.left() + 2.0 + column as f32 * 23.0;
        let y = rect.top() + 14.0 + row as f32 * 24.0;
        let pressure = shared.voice_pressure(index).clamp(0.0, 1.0);
        let track = Rect::from_min_size(pos2(x, y), vec2(16.0, 18.0));
        painter.rect_filled(track, radius::WELL, theme::with_alpha(palette::LINE, 90));
        let fill = Rect::from_min_max(
            pos2(track.left(), track.bottom() - pressure * track.height()),
            track.max,
        );
        painter.rect_filled(
            fill,
            radius::WELL,
            theme::with_alpha(
                if pressure > 0.6 {
                    palette::AMBER_LIGHT
                } else {
                    palette::AMBER
                },
                200,
            ),
        );
    }
    // Global aftertouch strip.
    let bar = Rect::from_min_size(
        pos2(rect.left(), rect.bottom() - 3.0),
        vec2(rect.width(), 2.0),
    );
    painter.rect_filled(bar, radius::PILL, palette::LINE);
    painter.rect_filled(
        Rect::from_min_size(bar.min, vec2(bar.width() * average, bar.height())),
        radius::PILL,
        palette::AMBER,
    );
    let group = ui.interact(
        rect,
        Id::unique("fracture-aftertouch-group"),
        egui::Sense::hover(),
    );
    group.widget_info(|| {
        WidgetInfo::labeled(
            Role::Group,
            true,
            format!("Aftertouch average {:.0}%", average * 100.0),
        )
    });
    let _ =
        group.on_hover_text("Per-voice aftertouch/MPE pressure; the strip is the global average.");
}

fn accent_for_category(index: usize) -> theme::Accent {
    match index {
        0 => accent::PINK,
        1 => accent::MAGENTA,
        2 => accent::CYAN,
        3 => accent::CYAN,
        4 => accent::AMBER,
        5 => accent::MAGENTA,
        6 => accent::PINK,
        _ => accent::CYAN,
    }
}

fn toast_ab(state: &mut UiState, slot: AbSlot) {
    state.show_toast(format!("A/B APPLIED · {}", slot.label()), 1.2);
}

fn linear_to_db(value: f32) -> f32 {
    if value <= 1.0e-6 {
        -60.0
    } else {
        (20.0 * value.log10()).clamp(-60.0, 0.0)
    }
}

fn next_page(page: UiPage) -> UiPage {
    let index = UiPage::ALL
        .iter()
        .position(|candidate| *candidate == page)
        .unwrap_or(0);
    UiPage::ALL[(index + 1) % UiPage::ALL.len()]
}

fn prev_page(page: UiPage) -> UiPage {
    let index = UiPage::ALL
        .iter()
        .position(|candidate| *candidate == page)
        .unwrap_or(0);
    UiPage::ALL[(index + UiPage::ALL.len() - 1) % UiPage::ALL.len()]
}

// Keep explicit invariants visible to the compiler and tests.
const _: usize = PARAM_COUNT;
const _: fn(Rect) -> LayoutInfo = layout_for;
const _: fn() -> LayerId = canvas_layer_id;
