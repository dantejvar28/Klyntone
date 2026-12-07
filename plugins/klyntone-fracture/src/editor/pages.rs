//! The eight Fracture pages, identity rail and performance strip.
#![allow(dead_code)]
//!
//! Every control is bound to a stable ID from `params.rs` and writes through
//! the host `ParamSetter`. Layout is fixed; context-muted controls stay
//! editable at 47 % opacity instead of disappearing.

use std::sync::atomic::Ordering;

use egui::{Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use nice_plug::prelude::ParamSetter;

use crate::theme::{self, accent, palette, radius};

use super::kit::{
    Canvas, ParamStore, card, chip, knob, macro_knob, mono, mono_center, mono_right, norm, on,
    plain, segmented, slider_row, stepper, toggle,
};
use super::state::{TemporalTab, UiPage, UiState};
use super::viz;

/// Macro rail (16, 80, 224 × 600).
pub const RAIL_RECT: (f32, f32, f32, f32) = (16.0, 80.0, 224.0, 600.0);
/// Page content origin.
pub const PAGE_X: f32 = 252.0;
/// Page content top.
pub const PAGE_Y: f32 = 80.0;
/// MAIN temporal field (x, y, w, h).
pub const MAIN_FIELD: (f32, f32, f32, f32) = (252.0, 144.0, 1004.0, 240.0);

const MACROS: [(&str, &str); 6] = [
    ("macro_fracture", "FRACTURE"),
    ("macro_resonance", "RESONANCE"),
    ("macro_atmosphere", "ATMOSPHERE"),
    ("macro_collapse", "COLLAPSE"),
    ("macro_motion", "MOTION"),
    ("macro_tone", "TONE"),
];

const PERFORM: [(&str, &str); 6] = [
    ("velocity_sens", "VELOCITY"),
    ("key_track", "KEY TRACK"),
    ("aftertouch_vca", "AT→VCA"),
    ("aftertouch_resonance", "AT→RESO"),
    ("aftertouch_collapse", "AT→COLL"),
    ("modwheel_collapse", "MW→COLL"),
];

fn title(ui: &mut Ui, page: UiPage) {
    let c = Canvas::new();
    mono(ui, c, 256.0, 84.0, "FRACTURE //", 6.0, palette::MUTED);
    mono(ui, c, 256.0, 96.0, page.label(), 12.0, palette::TEXT_BRIGHT);
    mono(ui, c, 256.0, 112.0, page.hint(), 6.0, palette::MUTED);
    mono_right(ui, c, 1272.0, 96.0, page.meta(), 7.0, palette::MUTED);
}

/// Navigation tab bar.
pub fn navigation(ui: &mut Ui, state: &mut UiState) -> bool {
    let mut changed = false;
    let y = 120.0;
    let mut x = 256.0;
    for (index, page) in UiPage::ALL.iter().enumerate() {
        let width = 62.0 + page.label().len() as f32 * 4.6;
        let rect = Rect::from_min_size(pos2(x, y), vec2(width, 24.0));
        let selected = state.page == *page;
        let clicked = super::kit::tab(
            ui,
            rect,
            page.label(),
            selected,
            if selected {
                palette::CYAN
            } else {
                palette::LINE_BRIGHT
            },
        );
        if clicked && state.page != *page {
            state.page = *page;
            state.undo = None;
            changed = true;
        }
        x += width + 6.0;
        let _ = index;
    }
    changed
}

/// Macro / performance rail.
pub fn rail(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &UiState,
) {
    let c = Canvas::new();
    let (x, y, w, h) = RAIL_RECT;
    let rect = c.rect(x, y, w, h);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::PANEL, theme::with_alpha(palette::PANEL, 190));
    painter.rect_stroke(
        rect,
        radius::PANEL,
        Stroke::new(1.0, palette::LINE),
        StrokeKind::Inside,
    );
    mono(ui, c, x + 12.0, y + 14.0, "MACRO DECK", 7.0, palette::MUTED);
    mono_right(ui, c, x + w - 12.0, y + 14.0, "A/B", 6.5, palette::MUTED);
    let cell_w = 104.0;
    let cell_h = 90.0;
    for (index, (id, label)) in MACROS.iter().enumerate() {
        let column = index % 2;
        let row = index / 2;
        let cell = Rect::from_min_size(
            pos2(
                x + 8.0 + column as f32 * cell_w,
                y + 24.0 + row as f32 * cell_h,
            ),
            vec2(cell_w, cell_h),
        );
        macro_knob(ui, cell, store, setter, dirty, id, label);
    }
    mono(ui, c, x + 12.0, y + 300.0, "PERFORM", 7.0, palette::MUTED);
    mono_right(ui, c, x + w - 12.0, y + 300.0, "6", 6.0, palette::MUTED);
    for (index, (id, label)) in PERFORM.iter().enumerate() {
        let column = index % 2;
        let row = index / 2;
        let cell = Rect::from_min_size(
            pos2(
                x + 8.0 + column as f32 * cell_w,
                y + 308.0 + row as f32 * 74.0,
            ),
            vec2(cell_w, 72.0),
        );
        knob(
            ui,
            cell,
            store,
            setter,
            dirty,
            id,
            label,
            38.0,
            accent::CYAN,
            false,
            false,
        );
    }
    let frozen = on(store, "tc_freeze");
    let collapse = plain(store, "tc_amount");
    let badge = Rect::from_min_size(pos2(x + 12.0, y + h - 34.0), vec2(w - 24.0, 22.0));
    painter.rect_filled(
        badge,
        radius::CONTROL,
        if frozen {
            theme::with_alpha(palette::AMBER, 30)
        } else {
            theme::with_alpha(palette::PINK, 22)
        },
    );
    mono_center(
        ui,
        c,
        badge.center().x,
        badge.center().y,
        if frozen {
            "FROZEN".to_owned()
        } else {
            format!("COLLAPSE {:.0}%", collapse * 100.0)
        },
        6.5,
        if frozen {
            palette::AMBER
        } else {
            palette::PINK
        },
    );
    if state.ab_slot.label() == "B" {
        let dot = pos2(x + w - 20.0, y + 14.0);
        painter.circle_filled(dot, 3.0, palette::AMBER);
    }
}

/// MAIN page.
pub fn main_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &mut UiState,
) {
    let c = Canvas::new();
    let field = c.rect(MAIN_FIELD.0, MAIN_FIELD.1, MAIN_FIELD.2, MAIN_FIELD.3);
    viz::temporal_field(ui, field, store, state);

    // Performance map: the twelve live controls live in the rail, so this card
    // documents their destinations instead of drawing duplicate controls.
    let perform = c.rect(252.0, 396.0, 488.0, 216.0);
    card(
        ui,
        perform,
        palette::CYAN,
        "PERFORMANCE MAP",
        Some("RAIL"),
        false,
        |ui| {
            for (index, (id, label, target)) in [
                (
                    "macro_fracture",
                    "FRACTURE",
                    "DF LEVEL +100 · FRACTURE +60 · FOLD +50",
                ),
                (
                    "macro_resonance",
                    "RESONANCE",
                    "CR LEVEL +100 · EXCITATION +50 · DECAY ×2",
                ),
                (
                    "macro_atmosphere",
                    "ATMOSPHERE",
                    "CA LEVEL +100 · AIR +50 · EVOLUTION +40",
                ),
                (
                    "macro_collapse",
                    "COLLAPSE",
                    "TC AMOUNT +100 · FEEDBACK +35 · BLUR +50",
                ),
                (
                    "macro_motion",
                    "MOTION",
                    "CUTOFF +50 · PITCH +50 · CHAOS +35 · RATE ×4",
                ),
                (
                    "macro_tone",
                    "TONE",
                    "CHAIN TONE +100 · EQ HIGH +6 · DAMP -40 · DRIVE +30",
                ),
            ]
            .iter()
            .enumerate()
            {
                let y = perform.top() + 40.0 + index as f32 * 27.0;
                let value = norm(store, id);
                let bar =
                    Rect::from_min_size(pos2(perform.left() + 14.0, y - 8.0), vec2(96.0, 14.0));
                let painter = ui
                    .painter()
                    .with_clip_rect(perform.intersect(ui.clip_rect()));
                painter.rect_filled(bar, radius::WELL, theme::with_alpha(palette::LINE, 90));
                painter.rect_filled(
                    Rect::from_min_size(bar.min, vec2(bar.width() * value, bar.height())),
                    radius::WELL,
                    theme::with_alpha(palette::CYAN, 190),
                );
                mono(
                    ui,
                    Canvas::new(),
                    perform.left() + 118.0,
                    y,
                    format!("{label:<9}"),
                    6.5,
                    palette::TEXT,
                );
                mono(
                    ui,
                    Canvas::new(),
                    perform.left() + 196.0,
                    y,
                    target,
                    5.8,
                    palette::MUTED,
                );
            }
        },
    );

    let voice = c.rect(756.0, 396.0, 500.0, 216.0);
    card(
        ui,
        voice,
        palette::MAGENTA,
        "VOICE / GLOBAL",
        Some("GLOBAL"),
        false,
        |ui| {
            mono(
                ui,
                Canvas::new(),
                voice.left() + 16.0,
                voice.top() + 44.0,
                "MODE",
                7.0,
                palette::MUTED,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(voice.left() + 72.0, voice.top() + 34.0),
                    vec2(300.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "voice_mode",
                accent::MAGENTA,
            );
            for (index, (id, label)) in [
                ("voice_count", "COUNT"),
                ("glide_ms", "GLIDE"),
                ("pitch_bend_range", "BEND"),
                ("tuning_ref_hz", "TUNE"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        voice.left() + 16.0 + index as f32 * 120.0,
                        voice.top() + 74.0,
                    ),
                    vec2(114.0, 96.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    46.0,
                    accent::MAGENTA,
                    false,
                    false,
                );
            }
            let freeze = on(store, "tc_freeze");
            if chip(
                ui,
                Rect::from_min_size(
                    pos2(voice.right() - 108.0, voice.top() + 34.0),
                    vec2(92.0, 24.0),
                ),
                if freeze { "FREEZE ON" } else { "FREEZE" },
                freeze,
                accent::AMBER,
                "main-freeze",
            ) {
                store
                    .param("tc_freeze")
                    .set_plain(setter, if freeze { 0.0 } else { 1.0 });
                *dirty = true;
            }
        },
    );

    scrub_ribbon(
        ui,
        c.rect(252.0, 620.0, 1004.0, 36.0),
        store,
        setter,
        dirty,
        state,
    );
}

fn scrub_ribbon(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &mut UiState,
) {
    let c = Canvas::new();
    let param = store.param("macro_collapse");
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::CONTROL, palette::WELL);
    painter.rect_stroke(
        rect,
        radius::CONTROL,
        Stroke::new(1.0, palette::LINE),
        StrokeKind::Inside,
    );
    let track = Rect::from_min_max(
        pos2(rect.left() + 150.0, rect.top() + 8.0),
        pos2(rect.right() - 24.0, rect.bottom() - 8.0),
    );
    painter.rect_filled(track, radius::PILL, theme::with_alpha(palette::LINE, 120));
    painter.line_segment(
        [
            pos2(track.center().x, track.top()),
            pos2(track.center().x, track.bottom()),
        ],
        Stroke::new(1.0, palette::LINE_BRIGHT),
    );
    let handle = pos2(
        track.center().x + state.scrub * track.width() * 0.5,
        track.center().y,
    );
    painter.line_segment(
        [pos2(track.center().x, track.center().y), handle],
        Stroke::new(3.0, theme::with_alpha(palette::CYAN, 170)),
    );
    painter.circle_filled(handle, 5.0, palette::CYAN_LIGHT);
    painter.circle_filled(handle, 2.0, palette::TEXT_BRIGHT);
    mono(
        ui,
        c,
        rect.left() + 14.0,
        rect.center().y,
        "TEMPORAL SCRUB",
        7.0,
        palette::MUTED,
    );
    mono_right(
        ui,
        c,
        rect.right() - 14.0,
        rect.center().y,
        format!("{:.0}%", param.norm() * 100.0),
        8.0,
        palette::TEXT,
    );
    let response = ui.interact(track, Id::unique("fracture-scrub"), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::slider(true, param.norm() as f64, "TEMPORAL SCRUB"));
    if response.drag_started() {
        state.scrub_base = Some(param.norm());
    }
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let t = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let delta = (t - 0.5) * 2.0;
        state.scrub = delta;
        let base = state.scrub_base.unwrap_or(param.norm());
        param.set_norm(setter, (base + delta * 0.5).clamp(0.0, 1.0));
        *dirty = true;
    }
    if response.drag_stopped() || response.clicked() {
        state.scrub = 0.0;
        state.scrub_base = None;
    }
    response.on_hover_text("macro_collapse · relative gesture, returns to center on release");
}

/// FRACTURE page.
pub fn fracture_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &UiState,
) {
    let c = Canvas::new();
    let source = c.rect(252.0, 144.0, 620.0, 344.0);
    let df_on = on(store, "df_on");
    card(
        ui,
        source,
        palette::CYAN,
        "SOURCE",
        Some(if df_on { "DF" } else { "BYPASS" }),
        !df_on,
        |ui| {
            if toggle(
                ui,
                Rect::from_min_size(
                    pos2(source.right() - 66.0, source.top() + 34.0),
                    vec2(48.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "df_on",
                accent::CYAN,
            ) {
                // The card meta reacts on the next frame.
            }
            mono(
                ui,
                Canvas::new(),
                source.left() + 16.0,
                source.top() + 48.0,
                "WAVE",
                7.0,
                palette::MUTED,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(source.left() + 16.0, source.top() + 58.0),
                    vec2(520.0, 26.0),
                ),
                store,
                setter,
                dirty,
                "df_wave",
                accent::CYAN,
            );
            for (index, (id, label)) in [
                ("df_level", "LEVEL"),
                ("df_pitch", "PITCH"),
                ("df_fracture", "FRACTURE"),
                ("df_fold", "FOLD"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        source.left() + 16.0 + index as f32 * 150.0,
                        source.top() + 96.0,
                    ),
                    vec2(144.0, 92.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    50.0,
                    accent::CYAN,
                    false,
                    false,
                );
            }
            let sub_oct = plain(store, "df_sub_octave").round().max(1.0) as i32;
            let noise = if plain(store, "df_noise_color").round() as i32 == 0 {
                "WHITE"
            } else {
                "PINK"
            };
            mono(
                ui,
                Canvas::new(),
                source.left() + 16.0,
                source.top() + 286.0,
                format!(
                    "COPY PHASE {:.0}% · SUB -{} OCT · NOISE {} · DRIVE {:.0}%",
                    plain(store, "df_phase") * 100.0,
                    sub_oct,
                    noise,
                    plain(store, "df_drive") * 100.0
                ),
                6.5,
                palette::MUTED,
            );
            mono(
                ui,
                Canvas::new(),
                source.left() + 16.0,
                source.top() + 304.0,
                "Fracture adds a discontinuous second read of the same oscillator; fold wraps its output.",
                6.0,
                palette::MUTED,
            );
            for (index, (id, label)) in [("df_pulse_width", "WIDTH"), ("df_drive", "DRIVE")]
                .iter()
                .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        source.left() + 16.0 + index as f32 * 150.0,
                        source.top() + 196.0,
                    ),
                    vec2(144.0, 92.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    46.0,
                    accent::CYAN,
                    false,
                    *id == "df_pulse_width" && plain(store, "df_wave").round() as i32 != 2,
                );
            }
        },
    );
    viz::df_scope(ui, c.rect(888.0, 144.0, 368.0, 240.0), store, state);

    let adv = c.rect(252.0, 500.0, 620.0, 144.0);
    card(
        ui,
        adv,
        palette::MAGENTA,
        "ADV · SOURCE",
        Some("DF"),
        false,
        |ui| {
            segmented(
                ui,
                Rect::from_min_size(pos2(adv.left() + 16.0, adv.top() + 34.0), vec2(120.0, 22.0)),
                store,
                setter,
                dirty,
                "df_sub_octave",
                accent::MAGENTA,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(adv.left() + 148.0, adv.top() + 34.0),
                    vec2(150.0, 22.0),
                ),
                store,
                setter,
                dirty,
                "df_noise_color",
                accent::MAGENTA,
            );
            for (index, (id, label)) in [
                ("df_fine", "FINE"),
                ("df_detune", "DETUNE"),
                ("df_phase", "PHASE"),
                ("df_sub_level", "SUB"),
                ("df_noise_level", "NOISE"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(adv.left() + 16.0 + index as f32 * 118.0, adv.top() + 66.0),
                    vec2(112.0, 70.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    38.0,
                    accent::MAGENTA,
                    false,
                    false,
                );
            }
        },
    );
}

/// RESONANCE page.
pub fn resonance_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &UiState,
) {
    let c = Canvas::new();
    let body = c.rect(252.0, 144.0, 620.0, 344.0);
    let cr_on = on(store, "cr_on");
    card(
        ui,
        body,
        palette::MAGENTA,
        "BODY",
        Some(if cr_on { "CR" } else { "BYPASS" }),
        !cr_on,
        |ui| {
            toggle(
                ui,
                Rect::from_min_size(
                    pos2(body.right() - 66.0, body.top() + 34.0),
                    vec2(48.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "cr_on",
                accent::MAGENTA,
            );
            mono(
                ui,
                Canvas::new(),
                body.left() + 16.0,
                body.top() + 48.0,
                "MATERIAL",
                7.0,
                palette::MUTED,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(body.left() + 16.0, body.top() + 58.0),
                    vec2(520.0, 26.0),
                ),
                store,
                setter,
                dirty,
                "cr_material",
                accent::MAGENTA,
            );
            for (index, (id, label)) in [
                ("cr_level", "LEVEL"),
                ("cr_pitch", "PITCH"),
                ("cr_decay_s", "DECAY"),
                ("cr_damping", "DAMP"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(body.left() + 16.0 + index as f32 * 150.0, body.top() + 96.0),
                    vec2(144.0, 92.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    50.0,
                    accent::MAGENTA,
                    false,
                    false,
                );
            }
            let cell = Rect::from_min_size(
                pos2(body.left() + 16.0, body.top() + 196.0),
                vec2(144.0, 92.0),
            );
            knob(
                ui,
                cell,
                store,
                setter,
                dirty,
                "cr_excitation",
                "EXCITATION",
                46.0,
                accent::MAGENTA,
                false,
                false,
            );
            mono(
                ui,
                Canvas::new(),
                body.left() + 16.0,
                body.top() + 300.0,
                format!(
                    "MATERIAL {} · MODES {:02} · KEY TRACK {:.0}% · INHARM {:.0}%",
                    ["STRING", "GLASS", "METAL", "WOOD", "STONE"]
                        [plain(store, "cr_material").round().clamp(0.0, 4.0) as usize],
                    plain(store, "resonator_modes").round() as i32,
                    plain(store, "cr_key_track") * 100.0,
                    plain(store, "cr_inharmonic") * 100.0
                ),
                6.5,
                palette::MUTED,
            );
            mono(
                ui,
                Canvas::new(),
                body.left() + 16.0,
                body.top() + 318.0,
                "The modal body is fed by DF, PT and the excitation amount; ADV exposes the material detail.",
                6.0,
                palette::MUTED,
            );
        },
    );
    viz::modal_bars(ui, c.rect(888.0, 144.0, 368.0, 220.0), store, state);

    let adv = c.rect(252.0, 500.0, 620.0, 144.0);
    card(
        ui,
        adv,
        palette::CYAN,
        "ADV · BODY",
        Some("CR"),
        false,
        |ui| {
            for (index, (id, label)) in [
                ("cr_brightness", "BRIGHT"),
                ("cr_inharmonic", "INHARM"),
                ("cr_bow", "BOW"),
                ("cr_stretch", "STRETCH"),
                ("cr_spread", "SPREAD"),
                ("cr_resonance", "RESO"),
                ("cr_key_track", "KEYTRK"),
            ]
            .iter()
            .enumerate()
            {
                let column = index % 4;
                let row = index / 4;
                let cell = Rect::from_min_size(
                    pos2(
                        adv.left() + 16.0 + column as f32 * 118.0,
                        adv.top() + 32.0 + row as f32 * 56.0,
                    ),
                    vec2(112.0, 54.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    30.0,
                    accent::CYAN,
                    false,
                    false,
                );
            }
            mono(
                ui,
                Canvas::new(),
                adv.left() + 490.0,
                adv.top() + 132.0,
                "MODES",
                6.5,
                palette::MUTED,
            );
            stepper(
                ui,
                Rect::from_min_size(
                    pos2(adv.left() + 490.0, adv.top() + 100.0),
                    vec2(110.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "resonator_modes",
                accent::CYAN,
            );
        },
    );
}

/// ATMOSPHERE page.
pub fn atmosphere_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &UiState,
) {
    let c = Canvas::new();
    let air = c.rect(252.0, 144.0, 620.0, 300.0);
    let ca_on = on(store, "ca_on");
    card(
        ui,
        air,
        palette::VIOLET,
        "AIR",
        Some(if ca_on { "CA" } else { "BYPASS" }),
        !ca_on,
        |ui| {
            toggle(
                ui,
                Rect::from_min_size(pos2(air.right() - 66.0, air.top() + 34.0), vec2(48.0, 24.0)),
                store,
                setter,
                dirty,
                "ca_on",
                accent::MAGENTA,
            );
            for (index, (id, label)) in [
                ("ca_level", "LEVEL"),
                ("ca_voices", "VOICES"),
                ("ca_formant", "FORMANT"),
                ("ca_air", "AIR"),
                ("ca_evolution", "EVOLUTION"),
            ]
            .iter()
            .enumerate()
            {
                let column = index % 3;
                let row = index / 3;
                let cell = Rect::from_min_size(
                    pos2(
                        air.left() + 16.0 + column as f32 * 196.0,
                        air.top() + 62.0 + row as f32 * 104.0,
                    ),
                    vec2(188.0, 96.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    50.0,
                    accent::MAGENTA,
                    false,
                    false,
                );
            }
            mono(
                ui,
                Canvas::new(),
                air.left() + 16.0,
                air.top() + 266.0,
                format!(
                    "AIR VOICES {:02} · DETUNE {:+.0} ct · SPREAD {:.0}% · CHOIR {:.0}%",
                    plain(store, "ca_voices").round() as i32,
                    plain(store, "ca_detune"),
                    plain(store, "ca_spread") * 100.0,
                    plain(store, "ca_choir") * 100.0
                ),
                6.5,
                palette::MUTED,
            );
        },
    );
    viz::ca_spectrum(ui, c.rect(888.0, 144.0, 368.0, 260.0), store, state);

    let adv = c.rect(252.0, 456.0, 620.0, 188.0);
    card(
        ui,
        adv,
        palette::CYAN,
        "ADV · VOICE",
        Some("CA"),
        false,
        |ui| {
            for (index, (id, label)) in [
                ("ca_pitch", "PITCH"),
                ("ca_detune", "DETUNE"),
                ("ca_spread", "SPREAD"),
                ("ca_noise", "NOISE"),
                ("ca_choir", "CHOIR"),
                ("ca_octave_mix", "OCTAVE"),
                ("ca_phase", "PHASE"),
            ]
            .iter()
            .enumerate()
            {
                let column = index % 4;
                let row = index / 4;
                let cell = Rect::from_min_size(
                    pos2(
                        adv.left() + 16.0 + column as f32 * 148.0,
                        adv.top() + 42.0 + row as f32 * 68.0,
                    ),
                    vec2(142.0, 62.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    38.0,
                    accent::CYAN,
                    false,
                    false,
                );
            }
        },
    );
}

/// TRANSIENT page.
pub fn transient_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &UiState,
) {
    let c = Canvas::new();
    let attack = c.rect(252.0, 144.0, 620.0, 300.0);
    let pt_on = on(store, "pt_on");
    card(
        ui,
        attack,
        palette::AMBER,
        "ATTACK",
        Some(if pt_on { "PT" } else { "BYPASS" }),
        !pt_on,
        |ui| {
            toggle(
                ui,
                Rect::from_min_size(
                    pos2(attack.right() - 66.0, attack.top() + 34.0),
                    vec2(48.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "pt_on",
                accent::AMBER,
            );
            mono(
                ui,
                Canvas::new(),
                attack.left() + 16.0,
                attack.top() + 48.0,
                "CHARACTER",
                7.0,
                palette::MUTED,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(attack.left() + 16.0, attack.top() + 58.0),
                    vec2(520.0, 26.0),
                ),
                store,
                setter,
                dirty,
                "pt_character",
                accent::AMBER,
            );
            for (index, (id, label)) in [
                ("pt_level", "LEVEL"),
                ("pt_decay_ms", "DECAY"),
                ("pt_tone", "TONE"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        attack.left() + 16.0 + index as f32 * 168.0,
                        attack.top() + 100.0,
                    ),
                    vec2(160.0, 92.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    50.0,
                    accent::AMBER,
                    false,
                    false,
                );
            }
            slider_row(
                ui,
                attack.left() + 16.0,
                attack.top() + 204.0,
                attack.width() - 32.0,
                store,
                setter,
                dirty,
                "pt_resonator_send",
                "PT → CR",
                accent::AMBER,
            );
            slider_row(
                ui,
                attack.left() + 16.0,
                attack.top() + 232.0,
                attack.width() - 32.0,
                store,
                setter,
                dirty,
                "pt_direct_send",
                "PT DIRECT",
                accent::AMBER,
            );
        },
    );
    viz::transient_scope(ui, c.rect(888.0, 144.0, 368.0, 200.0), store, state);

    let adv = c.rect(252.0, 456.0, 620.0, 188.0);
    card(
        ui,
        adv,
        palette::CYAN,
        "ADV · PERFORMANCE",
        Some("PT"),
        false,
        |ui| {
            for (index, (id, label)) in [("pt_velocity", "VELOCITY"), ("pt_random", "RANDOM")]
                .iter()
                .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(adv.left() + 16.0 + index as f32 * 168.0, adv.top() + 42.0),
                    vec2(160.0, 96.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    50.0,
                    accent::CYAN,
                    false,
                    false,
                );
            }
            mono(
                ui,
                Canvas::new(),
                adv.left() + 360.0,
                adv.top() + 56.0,
                "Velocity is fixed at 0; random adds deterministic grain.",
                6.5,
                palette::MUTED,
            );
        },
    );
}

/// TEMPORAL page.
pub fn temporal_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &mut UiState,
) {
    let c = Canvas::new();
    // Sub-tabs.
    for (index, tab) in [TemporalTab::Mod, TemporalTab::Collapse].iter().enumerate() {
        let rect =
            Rect::from_min_size(pos2(252.0 + index as f32 * 110.0, 144.0), vec2(104.0, 24.0));
        let selected = state.temporal_tab == *tab;
        if super::kit::tab(
            ui,
            rect,
            if *tab == TemporalTab::Mod {
                "MOD"
            } else {
                "COLLAPSE"
            },
            selected,
            palette::MAGENTA,
        ) {
            state.temporal_tab = *tab;
        }
    }
    if state.temporal_tab == TemporalTab::Mod {
        temporal_mod(ui, store, setter, dirty, state);
    } else {
        temporal_collapse(ui, store, setter, dirty, state);
    }
    let _ = c;
}

fn temporal_mod(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &mut UiState,
) {
    let c = Canvas::new();
    let lfo = c.rect(252.0, 178.0, 620.0, 276.0);
    let tm_on = on(store, "tm_on");
    let sync = on(store, "tm_sync");
    card(
        ui,
        lfo,
        palette::MAGENTA,
        "LFO 1",
        Some(if sync { "SYNC" } else { "FREE" }),
        !tm_on,
        |ui| {
            toggle(
                ui,
                Rect::from_min_size(pos2(lfo.right() - 66.0, lfo.top() + 32.0), vec2(48.0, 24.0)),
                store,
                setter,
                dirty,
                "tm_on",
                accent::MAGENTA,
            );
            toggle(
                ui,
                Rect::from_min_size(
                    pos2(lfo.right() - 128.0, lfo.top() + 32.0),
                    vec2(54.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "tm_sync",
                accent::CYAN,
            );
            mono(
                ui,
                Canvas::new(),
                lfo.left() + 16.0,
                lfo.top() + 46.0,
                "SHAPE",
                7.0,
                palette::MUTED,
            );
            segmented(
                ui,
                Rect::from_min_size(pos2(lfo.left() + 16.0, lfo.top() + 56.0), vec2(520.0, 24.0)),
                store,
                setter,
                dirty,
                "tm_shape",
                accent::MAGENTA,
            );
            // Division/rate are context-muted but remain editable.
            ui.scope(|ui| {
                if !sync {
                    ui.set_opacity(0.47);
                }
                segmented(
                    ui,
                    Rect::from_min_size(
                        pos2(lfo.left() + 16.0, lfo.top() + 90.0),
                        vec2(430.0, 24.0),
                    ),
                    store,
                    setter,
                    dirty,
                    "tm_division",
                    accent::MAGENTA,
                );
            });
            ui.scope(|ui| {
                if sync {
                    ui.set_opacity(0.47);
                }
                knob(
                    ui,
                    Rect::from_min_size(
                        pos2(lfo.left() + 464.0, lfo.top() + 84.0),
                        vec2(120.0, 58.0),
                    ),
                    store,
                    setter,
                    dirty,
                    "tm_rate_hz",
                    "RATE",
                    32.0,
                    accent::MAGENTA,
                    false,
                    false,
                );
            });
            for (index, (id, label)) in [
                ("tm_phase", "PHASE"),
                ("tm_cutoff_depth", "CUTOFF"),
                ("tm_pitch_depth", "PITCH"),
                ("tm_resonance_depth", "RESO"),
                ("tm_collapse_depth", "COLLAPSE"),
                ("tm_chaos", "CHAOS"),
            ]
            .iter()
            .enumerate()
            {
                let column = index % 3;
                let row = index / 3;
                let cell = Rect::from_min_size(
                    pos2(
                        lfo.left() + 16.0 + column as f32 * 198.0,
                        lfo.top() + 148.0 + row as f32 * 62.0,
                    ),
                    vec2(192.0, 58.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    32.0,
                    accent::MAGENTA,
                    false,
                    false,
                );
            }
        },
    );
    viz::lfo_clock(ui, c.rect(888.0, 178.0, 368.0, 210.0), store, state);

    let seq = c.rect(252.0, 462.0, 620.0, 144.0);
    card(
        ui,
        seq,
        palette::CYAN,
        "SEQUENCER",
        Some("16 STEPS"),
        false,
        |ui| {
            knob(
                ui,
                Rect::from_min_size(pos2(seq.left() + 16.0, seq.top() + 30.0), vec2(96.0, 58.0)),
                store,
                setter,
                dirty,
                "tm_step_count",
                "STEPS",
                32.0,
                accent::CYAN,
                false,
                false,
            );
            slider_row(
                ui,
                seq.left() + 118.0,
                seq.top() + 34.0,
                220.0,
                store,
                setter,
                dirty,
                "tm_step_smooth",
                "SMOOTH",
                accent::CYAN,
            );
            let per_voice = on(store, "tm_per_voice");
            if chip(
                ui,
                Rect::from_min_size(pos2(seq.left() + 352.0, seq.top() + 34.0), vec2(94.0, 24.0)),
                "PER VOICE",
                per_voice,
                accent::CYAN,
                "tm-per-voice",
            ) {
                store
                    .param("tm_per_voice")
                    .set_plain(setter, if per_voice { 0.0 } else { 1.0 });
                *dirty = true;
            }
            viz::step_editor(
                ui,
                Rect::from_min_size(
                    pos2(seq.left() + 16.0, seq.top() + 68.0),
                    vec2(seq.width() - 32.0, 62.0),
                ),
                store,
                setter,
                state,
                dirty,
            );
        },
    );

    let drift = c.rect(252.0, 614.0, 620.0, 62.0);
    card(
        ui,
        drift,
        palette::MAGENTA,
        "DRIFT",
        Some("LFO 2"),
        false,
        |ui| {
            knob(
                ui,
                Rect::from_min_size(
                    pos2(drift.left() + 16.0, drift.top() + 18.0),
                    vec2(88.0, 42.0),
                ),
                store,
                setter,
                dirty,
                "tm2_rate_hz",
                "RATE",
                28.0,
                accent::MAGENTA,
                false,
                false,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(drift.left() + 112.0, drift.top() + 26.0),
                    vec2(250.0, 22.0),
                ),
                store,
                setter,
                dirty,
                "tm2_shape",
                accent::MAGENTA,
            );
            slider_row(
                ui,
                drift.left() + 378.0,
                drift.top() + 24.0,
                drift.width() - 394.0,
                store,
                setter,
                dirty,
                "tm2_depth",
                "DEPTH",
                accent::MAGENTA,
            );
        },
    );
}

fn temporal_collapse(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &mut UiState,
) {
    let c = Canvas::new();
    let collapse = c.rect(252.0, 178.0, 620.0, 220.0);
    let tc_on = on(store, "tc_on");
    card(
        ui,
        collapse,
        palette::PINK,
        "COLLAPSE",
        Some(if tc_on { "TC" } else { "BYPASS" }),
        !tc_on,
        |ui| {
            toggle(
                ui,
                Rect::from_min_size(
                    pos2(collapse.right() - 66.0, collapse.top() + 32.0),
                    vec2(48.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "tc_on",
                accent::PINK,
            );
            knob(
                ui,
                Rect::from_min_size(
                    pos2(collapse.left() + 16.0, collapse.top() + 56.0),
                    vec2(150.0, 84.0),
                ),
                store,
                setter,
                dirty,
                "tc_amount",
                "AMOUNT",
                46.0,
                accent::PINK,
                false,
                false,
            );
            slider_row(
                ui,
                collapse.left() + 174.0,
                collapse.top() + 66.0,
                420.0,
                store,
                setter,
                dirty,
                "tc_mix",
                "MIX",
                accent::PINK,
            );
            mono(
                ui,
                Canvas::new(),
                collapse.left() + 174.0,
                collapse.top() + 102.0,
                "ROUTING",
                7.0,
                palette::MUTED,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(collapse.left() + 174.0, collapse.top() + 112.0),
                    vec2(300.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "tc_routing",
                accent::PINK,
            );
            let frozen = on(store, "tc_freeze");
            if chip(
                ui,
                Rect::from_min_size(
                    pos2(collapse.left() + 174.0, collapse.top() + 154.0),
                    vec2(300.0, 26.0),
                ),
                if frozen {
                    "FROZEN · UNFREEZE"
                } else {
                    "FREEZE"
                },
                frozen,
                accent::AMBER,
                "tc-freeze-chip",
            ) {
                store
                    .param("tc_freeze")
                    .set_plain(setter, if frozen { 0.0 } else { 1.0 });
                *dirty = true;
            }
        },
    );

    let freeze = c.rect(252.0, 406.0, 620.0, 144.0);
    card(
        ui,
        freeze,
        palette::AMBER,
        "FREEZE",
        Some("TC"),
        false,
        |ui| {
            for (index, (id, label)) in [
                ("tc_freeze_amount", "AMOUNT"),
                ("tc_time", "TIME"),
                ("tc_feedback", "FEEDBACK"),
                ("tc_diffusion", "DIFFUSION"),
                ("tc_damping", "DAMPING"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        freeze.left() + 16.0 + index as f32 * 118.0,
                        freeze.top() + 38.0,
                    ),
                    vec2(112.0, 78.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    38.0,
                    accent::AMBER,
                    false,
                    false,
                );
            }
        },
    );

    let warp = c.rect(252.0, 558.0, 620.0, 118.0);
    card(
        ui,
        warp,
        palette::MAGENTA,
        "WARP",
        Some("TC"),
        false,
        |ui| {
            knob(
                ui,
                Rect::from_min_size(
                    pos2(warp.left() + 16.0, warp.top() + 26.0),
                    vec2(104.0, 76.0),
                ),
                store,
                setter,
                dirty,
                "tc_pitch_drift",
                "DRIFT",
                34.0,
                accent::MAGENTA,
                false,
                false,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(warp.left() + 126.0, warp.top() + 30.0),
                    vec2(172.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "tc_pitch_quantize",
                accent::MAGENTA,
            );
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(warp.left() + 306.0, warp.top() + 30.0),
                    vec2(196.0, 24.0),
                ),
                store,
                setter,
                dirty,
                "tc_pulse_division",
                accent::MAGENTA,
            );
            super::kit::slider(
                ui,
                Rect::from_min_size(
                    pos2(warp.left() + 16.0, warp.top() + 64.0),
                    vec2(warp.width() - 32.0, 22.0),
                ),
                store,
                setter,
                dirty,
                "tc_pulse_depth",
                "PULSE DEPTH",
                accent::MAGENTA,
            );
            super::kit::slider(
                ui,
                Rect::from_min_size(
                    pos2(warp.left() + 16.0, warp.top() + 88.0),
                    vec2(warp.width() - 32.0, 22.0),
                ),
                store,
                setter,
                dirty,
                "tc_blur",
                "BLUR",
                accent::MAGENTA,
            );
        },
    );
    viz::collapse_field(ui, c.rect(888.0, 178.0, 368.0, 260.0), store, state);
}

/// OUTPUT page.
pub fn output_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &UiState,
) {
    let c = Canvas::new();
    viz::chain_flow(ui, c.rect(252.0, 144.0, 1004.0, 40.0), store);

    let chain = c.rect(252.0, 192.0, 620.0, 300.0);
    card(
        ui,
        chain,
        palette::CYAN,
        "DRIVE · TONE · EQ · CHORUS",
        Some("CHAIN"),
        false,
        |ui| {
            for (index, (id, label)) in [
                ("chain_drive", "DRIVE"),
                ("chain_tone", "TONE"),
                ("chain_eq_low_db", "LOW"),
                ("chain_eq_mid_db", "MID"),
                ("chain_eq_high_db", "HIGH"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        chain.left() + 16.0 + index as f32 * 118.0,
                        chain.top() + 38.0,
                    ),
                    vec2(112.0, 74.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    38.0,
                    accent::CYAN,
                    false,
                    false,
                );
            }
            let chorus = on(store, "chorus_on");
            if chip(
                ui,
                Rect::from_min_size(
                    pos2(chain.left() + 16.0, chain.top() + 118.0),
                    vec2(64.0, 24.0),
                ),
                if chorus { "ON" } else { "OFF" },
                chorus,
                accent::CYAN,
                "chorus-toggle",
            ) {
                store
                    .param("chorus_on")
                    .set_plain(setter, if chorus { 0.0 } else { 1.0 });
                *dirty = true;
            }
            for (index, (id, label)) in [
                ("chorus_rate", "RATE"),
                ("chorus_depth", "DEPTH"),
                ("chorus_mix", "MIX"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        chain.left() + 88.0 + index as f32 * 176.0,
                        chain.top() + 110.0,
                    ),
                    vec2(168.0, 70.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    36.0,
                    accent::CYAN,
                    false,
                    false,
                );
            }
            mono(
                ui,
                Canvas::new(),
                chain.left() + 16.0,
                chain.top() + 210.0,
                "Chorus bypasses without losing state; the flow above strikes the stage.",
                6.5,
                palette::MUTED,
            );
        },
    );

    let reverb = c.rect(888.0, 192.0, 368.0, 300.0);
    card(
        ui,
        reverb,
        palette::MAGENTA,
        "REVERB",
        Some("FX"),
        false,
        |ui| {
            let on = on(store, "reverb_on");
            if chip(
                ui,
                Rect::from_min_size(
                    pos2(reverb.left() + 16.0, reverb.top() + 32.0),
                    vec2(60.0, 22.0),
                ),
                if on { "ON" } else { "OFF" },
                on,
                accent::MAGENTA,
                "reverb-toggle",
            ) {
                store
                    .param("reverb_on")
                    .set_plain(setter, if on { 0.0 } else { 1.0 });
                *dirty = true;
            }
            segmented(
                ui,
                Rect::from_min_size(
                    pos2(reverb.left() + 84.0, reverb.top() + 32.0),
                    vec2(268.0, 22.0),
                ),
                store,
                setter,
                dirty,
                "reverb_mode",
                accent::MAGENTA,
            );
            for (index, (id, label)) in [
                ("reverb_size", "SIZE"),
                ("reverb_decay_s", "DECAY"),
                ("reverb_damping", "DAMP"),
                ("reverb_predelay_ms", "PRE"),
                ("reverb_mix", "MIX"),
                ("reverb_width", "WIDTH"),
            ]
            .iter()
            .enumerate()
            {
                let column = index % 3;
                let row = index / 3;
                let cell = Rect::from_min_size(
                    pos2(
                        reverb.left() + 16.0 + column as f32 * 114.0,
                        reverb.top() + 66.0 + row as f32 * 102.0,
                    ),
                    vec2(108.0, 94.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    42.0,
                    accent::MAGENTA,
                    false,
                    false,
                );
            }
        },
    );

    let master = c.rect(252.0, 500.0, 1004.0, 92.0);
    card(
        ui,
        master,
        palette::AMBER,
        "MASTER",
        Some("LIMIT"),
        false,
        |ui| {
            for (index, (id, label)) in [
                ("master_gain", "GAIN"),
                ("master_width", "WIDTH"),
                ("limiter_ceiling_db", "CEIL"),
            ]
            .iter()
            .enumerate()
            {
                let cell = Rect::from_min_size(
                    pos2(
                        master.left() + 16.0 + index as f32 * 170.0,
                        master.top() + 24.0,
                    ),
                    vec2(164.0, 62.0),
                );
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    32.0,
                    accent::AMBER,
                    false,
                    false,
                );
            }
            let limiter = on(store, "limiter_on");
            if chip(
                ui,
                Rect::from_min_size(
                    pos2(master.left() + 560.0, master.top() + 34.0),
                    vec2(160.0, 28.0),
                ),
                if limiter { "LIMITER ON" } else { "LIMITER OFF" },
                limiter,
                accent::AMBER,
                "limiter-toggle",
            ) {
                store
                    .param("limiter_on")
                    .set_plain(setter, if limiter { 0.0 } else { 1.0 });
                *dirty = true;
            }
        },
    );

    viz::output_meter(ui, c.rect(252.0, 604.0, 368.0, 76.0), store, state);
    card(
        ui,
        c.rect(636.0, 604.0, 620.0, 76.0),
        palette::CYAN,
        "DIAGNOSTICS",
        Some("SYSTEM"),
        false,
        |ui| {
            let shared = store.shared();
            mono(
                ui,
                Canvas::new(),
                652.0,
                632.0,
                format!(
                    "CPU {:.0}% · VOICES {:02} · NaN {} · DROP {}",
                    shared.cpu(),
                    shared.active_voice_count(),
                    shared.nan_events.load(Ordering::Relaxed),
                    shared.dropped_events()
                ),
                6.5,
                if shared.cpu() > 80.0 {
                    palette::AMBER
                } else {
                    palette::MUTED
                },
            );
            mono(
                ui,
                Canvas::new(),
                652.0,
                650.0,
                "Open ADV for determinism, quality, voice stealing and MIDI channel.",
                6.0,
                palette::MUTED,
            );
            mono(
                ui,
                Canvas::new(),
                652.0,
                666.0,
                format!(
                    "OVERSAMPLE {} · QUALITY {} · SMOOTH {:.0} ms",
                    match plain(store, "oversample").round() as i32 {
                        0 => "1×",
                        2 => "4×",
                        _ => "2×",
                    },
                    match plain(store, "quality").round() as i32 {
                        0 => "DRAFT",
                        2 => "HIGH",
                        _ => "NORMAL",
                    },
                    plain(store, "smoothing_ms")
                ),
                6.0,
                palette::MUTED,
            );
        },
    );
}

const IDENTITY_CONTROLS: [(&str, &str); 11] = [
    ("id_fracture", "FRACTURE"),
    ("id_shatter", "SHATTER"),
    ("id_density", "DENSITY"),
    ("id_instability", "INSTABILITY"),
    ("id_metallic", "METALLIC"),
    ("id_suction", "SUCTION"),
    ("id_tearing", "TEARING"),
    ("id_collapse", "COLLAPSE"),
    ("id_evolution", "EVOLUTION"),
    ("id_void", "VOID"),
    ("id_resonance", "RESONANCE"),
];

fn identity_page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    _state: &mut UiState,
) {
    let c = Canvas::new();
    let panel = c.rect(252.0, 144.0, 1004.0, 356.0);
    card(
        ui,
        panel,
        palette::CYAN,
        "IDENTITY RAIL",
        Some("11 CTRL · A–E"),
        false,
        |ui| {
            for (index, (id, label)) in IDENTITY_CONTROLS.iter().enumerate() {
                let column = index % 4;
                let row = index / 4;
                let cell = Rect::from_min_size(
                    pos2(
                        panel.left() + 18.0 + column as f32 * 244.0,
                        panel.top() + 38.0 + row as f32 * 98.0,
                    ),
                    vec2(232.0, 92.0),
                );
                let accent_bundle = match index {
                    0..=2 | 7..=9 => accent::CYAN,
                    3..=5 => accent::MAGENTA,
                    _ => accent::AMBER,
                };
                knob(
                    ui,
                    cell,
                    store,
                    setter,
                    dirty,
                    id,
                    label,
                    if index == 0 { 54.0 } else { 38.0 },
                    accent_bundle,
                    index == 0,
                    false,
                );
            }
        },
    );
    let help = c.rect(252.0, 516.0, 1004.0, 128.0);
    card(
        ui,
        help,
        palette::MAGENTA,
        "TEMPORAL GESTURE",
        Some("A–E"),
        false,
        |ui| {
            mono(
                ui,
                c,
                help.left() + 16.0,
                help.top() + 38.0,
                "A SHATTER  ·  B TEARING  ·  C SUCTION  ·  D DISINTEGRATION  ·  E IMPACT / SILENCE",
                7.0,
                palette::TEXT,
            );
            mono(
                ui,
                c,
                help.left() + 16.0,
                help.top() + 58.0,
                "FRACTURE mueve la etapa; SHATTER/DENSITY/INSTABILITY el tiempo; METALLIC/TEARING el material;",
                6.4,
                palette::MUTED,
            );
            mono(
                ui,
                c,
                help.left() + 16.0,
                help.top() + 74.0,
                "SUCTION/RESONANCE la gravedad y el cuerpo; COLLAPSE/EVOLUTION/VOID la memoria y el silencio.",
                6.4,
                palette::MUTED,
            );
            // Saw Tear telemetry: read-only, published by the audio thread at
            // the end of each block. The 8-voice cap is the T4 CPU budget.
            let shared = store.shared();
            let start_hz = shared.tear_start_hz();
            let end_hz = shared.tear_end_hz();
            let duration_s = shared.tear_duration_s();
            let depth = shared.tear_depth();
            let tear_text = if start_hz > 0.0 && duration_s > 0.0 {
                format!("TEAR {start_hz:.1}->{end_hz:.1} Hz · {duration_s:.1} s · D {depth:.2}")
            } else {
                "TEAR --".to_owned()
            };
            mono(
                ui,
                c,
                help.left() + 16.0,
                help.top() + 92.0,
                tear_text,
                6.4,
                palette::TEXT,
            );
            let tear_voices = shared.tear_voice_count();
            mono(
                ui,
                c,
                help.left() + 16.0,
                help.top() + 108.0,
                format!("TEAR VOICES {tear_voices}/8"),
                6.4,
                if tear_voices > 0 {
                    palette::AMBER
                } else {
                    palette::MUTED
                },
            );
        },
    );
}

/// Draws the page selected by `state`.
pub fn page(
    ui: &mut Ui,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    state: &mut UiState,
) {
    title(ui, state.page);
    navigation(ui, state);
    rail(ui, store, setter, dirty, state);
    match state.page {
        UiPage::Main => main_page(ui, store, setter, dirty, state),
        UiPage::Identity => identity_page(ui, store, setter, dirty, state),
        UiPage::Fracture => fracture_page(ui, store, setter, dirty, state),
        UiPage::Resonance => resonance_page(ui, store, setter, dirty, state),
        UiPage::Atmosphere => atmosphere_page(ui, store, setter, dirty, state),
        UiPage::Transient => transient_page(ui, store, setter, dirty, state),
        UiPage::Temporal => temporal_page(ui, store, setter, dirty, state),
        UiPage::Output => output_page(ui, store, setter, dirty, state),
    }
}

/// Visualizer parameter IDs used by the page module (for coverage tests).
pub fn page_param_ids() -> &'static [&'static str] {
    &[
        "voice_mode",
        "voice_count",
        "glide_ms",
        "pitch_bend_range",
        "tuning_ref_hz",
        "tc_freeze",
        "macro_collapse",
    ]
}

/// Re-exported color helper used by tests.
pub fn page_accent(page: UiPage) -> Color32 {
    match page {
        UiPage::Main => palette::CYAN,
        UiPage::Identity => palette::MAGENTA,
        UiPage::Fracture => palette::CYAN,
        UiPage::Resonance => palette::MAGENTA,
        UiPage::Atmosphere => palette::VIOLET,
        UiPage::Transient => palette::AMBER,
        UiPage::Temporal => palette::PINK,
        UiPage::Output => palette::CYAN,
    }
}

/// Unused import guard for Align2/theme in future page heads.
#[allow(dead_code)]
fn _text_guard(ui: &Ui) {
    ui.painter().text(
        pos2(0.0, 0.0),
        Align2::LEFT_TOP,
        "x",
        theme::font_data(7.0),
        palette::TEXT,
    );
}

/// Keeps `norm` referenced for future page code without a dead import warning.
#[allow(dead_code)]
fn _norm_guard(store: &ParamStore) -> f32 {
    norm(store, "macro_collapse")
}

const _: fn(&mut Ui, &ParamStore, &ParamSetter, &mut bool, &UiState) = rail;
const _: fn(&UiPage) -> &'static str = |page| page.label();
