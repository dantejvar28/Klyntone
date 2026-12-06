//! Canvas, parameter adapters and small composite controls for Fracture.
#![allow(dead_code)]
//!
//! The editor is authored on a 1280 × 800 canvas. Values are read from the
//! live `FractureParamsNicePlug` through the 144 stable `ParamPtr`s and written
//! back through `ParamSetter`, exactly like the rest of the Klyntone plugins.
//! Nothing here touches the audio thread: telemetry comes from `SharedState`.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{
    Align, Align2, Color32, CornerRadius, Id, Layout, Rect, Response, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2, vec2,
};
use nice_plug::params::internals::ParamPtr;
use nice_plug::prelude::*;

use klyntone_plugin_common::paint;
use klyntone_plugin_common::theme as common_theme;
use klyntone_plugin_common::widgets::{
    GlowPanel, Knob, NeonButton, NeonSlider, SectionHeader, Segmented,
};

use crate::dsp::SharedState;
use crate::params::{
    FractureParamsNicePlug, PARAM_SPECS, ParamKind, ParamSpec, ParamUnit, spec_for,
};
use crate::theme::{self, Accent, accent, palette, radius};

/// Logical design width.
pub const DESIGN_W: f32 = 1280.0;
/// Logical design height.
pub const DESIGN_H: f32 = 800.0;
/// Minimum supported logical canvas.
pub const MIN_W: f32 = 1000.0;
/// Minimum supported logical canvas.
pub const MIN_H: f32 = 640.0;
/// Below this fit factor the canvas is shown with scroll instead of shrinking.
pub const MIN_FIT: f32 = 0.78;

/// Stable layer id for the transformed canvas (paint + hit-testing).
pub fn canvas_layer_id() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Middle, Id::unique("fracture-canvas"))
}

/// Layout result for a viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutInfo {
    /// Uniform scale applied to the 1280 × 800 canvas.
    pub scale: f32,
    /// True when the viewport is below the supported size and scroll is needed.
    pub scroll: bool,
    /// Logical canvas rect in canvas space.
    pub canvas: Rect,
}

/// Maps the fixed design canvas into a viewport without touching egui zoom.
pub fn layout_for(viewport: Rect) -> LayoutInfo {
    let fit = (viewport.width() / DESIGN_W)
        .min(viewport.height() / DESIGN_H)
        .clamp(0.05, 4.0);
    let scroll = viewport.width() < MIN_W || viewport.height() < MIN_H || fit < MIN_FIT;
    let scale = if scroll { MIN_FIT } else { fit };
    LayoutInfo {
        scale,
        scroll,
        canvas: Rect::from_min_size(pos2(0.0, 0.0), vec2(DESIGN_W, DESIGN_H)),
    }
}

/// Transform for the non-scrolling path (centered letterbox).
pub fn canvas_transform(viewport: Rect) -> egui::emath::TSTransform {
    let layout = layout_for(viewport);
    let scaled = vec2(DESIGN_W * layout.scale, DESIGN_H * layout.scale);
    let origin = viewport.center() - scaled * 0.5;
    egui::emath::TSTransform::new(origin.to_vec2(), layout.scale)
}

/// Canvas helper: design-space rectangles painted through the layer transform.
#[derive(Clone, Copy)]
pub struct Canvas {
    /// Canvas origin (always zero; transforms live on the egui layer).
    pub origin: egui::Pos2,
}

impl Canvas {
    /// Creates the zero-origin canvas.
    pub const fn new() -> Self {
        Self {
            origin: egui::Pos2::ZERO,
        }
    }

    /// Design position.
    pub fn pos(self, x: f32, y: f32) -> egui::Pos2 {
        self.origin + vec2(x, y)
    }

    /// Design rectangle.
    pub fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pos(x, y), vec2(w, h))
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

/// Runs `add` inside an exact design rect.
pub fn at<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    at_clip(ui, rect, rect, add)
}

/// Runs `add` inside a design rect but allows a wider paint clip (glow).
pub fn at_clip<R>(ui: &mut Ui, rect: Rect, clip: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(clip.intersect(ui.clip_rect()));
            add(ui)
        },
    )
    .inner
}

/// Mono text at a design position.
pub fn mono(ui: &Ui, c: Canvas, x: f32, y: f32, value: impl ToString, size: f32, color: Color32) {
    ui.painter().text(
        c.pos(x, y),
        Align2::LEFT_CENTER,
        value.to_string(),
        theme::font_data(size),
        color,
    );
}

/// Right-aligned mono text.
pub fn mono_right(
    ui: &Ui,
    c: Canvas,
    x: f32,
    y: f32,
    value: impl ToString,
    size: f32,
    color: Color32,
) {
    ui.painter().text(
        c.pos(x, y),
        Align2::RIGHT_CENTER,
        value.to_string(),
        theme::font_data(size),
        color,
    );
}

/// Centered mono text.
pub fn mono_center(
    ui: &Ui,
    c: Canvas,
    x: f32,
    y: f32,
    value: impl ToString,
    size: f32,
    color: Color32,
) {
    ui.painter().text(
        c.pos(x, y),
        Align2::CENTER_CENTER,
        value.to_string(),
        theme::font_data(size),
        color,
    );
}

/// Semibold UI text.
pub fn label(ui: &Ui, c: Canvas, x: f32, y: f32, value: impl ToString, size: f32, color: Color32) {
    ui.painter().text(
        c.pos(x, y),
        Align2::LEFT_CENTER,
        value.to_string(),
        theme::font_ui_semibold(size),
        color,
    );
}

/// Faint scanline pattern for display wells (static, no RNG).
pub fn scanlines(ui: &Ui, rect: Rect, color: Color32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let mut y = rect.top() + 4.0;
    while y < rect.bottom() {
        painter.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, theme::with_alpha(color, 10)),
        );
        y += 4.0;
    }
}

/// A glass card with a HUD header and an optional BYPASS badge.
pub fn card(
    ui: &mut Ui,
    rect: Rect,
    accent_color: Color32,
    title: &str,
    meta: Option<&str>,
    bypass: bool,
    add: impl FnOnce(&mut Ui),
) {
    at_clip(ui, rect, rect.expand(14.0), |ui| {
        GlowPanel::new(accent_color)
            .size(rect.size())
            .halo(meta.is_some())
            .show(ui, |_| {});
    });
    at(ui, rect, |ui| {
        let header = Rect::from_min_size(
            pos2(rect.left() + 14.0, rect.top() + 9.0),
            vec2(rect.width() - 28.0, 18.0),
        );
        at(ui, header, |ui| {
            let mut head = SectionHeader::new(title).accent(accent_color);
            if let Some(meta) = meta {
                head = head.meta(meta);
            }
            head.show(ui);
        });
        if bypass {
            mono_right(
                ui,
                Canvas::new(),
                rect.right() - 16.0,
                rect.top() + 18.0,
                "BYPASS",
                7.0,
                palette::AMBER,
            );
        }
        add(ui);
    });
}

/// Resolves the live parameter pointers used by the editor.
pub struct ParamStore {
    params: Arc<FractureParamsNicePlug>,
    shared: Arc<SharedState>,
    map: BTreeMap<String, ParamPtr>,
}

impl ParamStore {
    /// Builds the id → pointer map from the plugin parameter tree.
    pub fn new(params: Arc<FractureParamsNicePlug>, shared: Arc<SharedState>) -> Self {
        let map = params
            .param_map()
            .into_iter()
            .map(|(id, pointer, _)| (id, pointer))
            .collect();
        Self {
            params,
            shared,
            map,
        }
    }

    /// Shared telemetry.
    pub fn shared(&self) -> &Arc<SharedState> {
        &self.shared
    }

    /// Live parameters (kept alive for the raw pointers).
    pub fn params(&self) -> &Arc<FractureParamsNicePlug> {
        &self.params
    }

    /// `(id, ParamPtr)` list for preset application.
    pub fn flat_map(&self) -> Vec<(String, ParamPtr)> {
        self.map
            .iter()
            .map(|(id, ptr)| (id.clone(), *ptr))
            .collect()
    }

    /// Looks up a parameter by stable ID.
    pub fn param(&self, id: &'static str) -> ParamRef {
        let spec = spec_for(id).unwrap_or_else(|| {
            // All editor IDs come from the frozen manifest; this is a programming
            // error, but avoid a panic in the audio host process.
            &PARAM_SPECS[0]
        });
        let ptr = self.map.get(id).copied().unwrap_or_else(|| {
            self.map
                .values()
                .copied()
                .next()
                .unwrap_or_else(|| self.params.master_gain.as_ptr())
        });
        ParamRef { spec, ptr }
    }

    /// Reads all normalized values in manifest order.
    pub fn snapshot(&self) -> [f32; crate::params::PARAM_COUNT] {
        let mut values = [0.0; crate::params::PARAM_COUNT];
        for (index, spec) in PARAM_SPECS.iter().enumerate() {
            values[index] = self.param(spec.id).norm();
        }
        values
    }

    /// Writes a normalized snapshot in manifest order.
    pub fn restore(&self, setter: &ParamSetter<'_>, values: &[f32; crate::params::PARAM_COUNT]) {
        for (index, spec) in PARAM_SPECS.iter().enumerate() {
            self.param(spec.id).set_norm(setter, values[index]);
        }
    }

    /// Applies a preset's native values through the tolerant preset adapter.
    pub fn apply_preset(&self, preset: &crate::presets::Preset, setter: &ParamSetter<'_>) -> usize {
        crate::presets::apply_preset(preset, &self.flat_map(), setter)
    }
}

/// A live parameter view bound to a raw pointer.
#[derive(Clone, Copy)]
pub struct ParamRef {
    /// Frozen manifest row.
    pub spec: &'static ParamSpec,
    /// Host parameter pointer.
    pub ptr: ParamPtr,
}

impl ParamRef {
    /// Current unmodulated normalized value.
    pub fn norm(&self) -> f32 {
        unsafe { self.ptr.unmodulated_normalized_value() }.clamp(0.0, 1.0)
    }

    /// Current unmodulated plain value.
    pub fn plain(&self) -> f32 {
        unsafe { self.ptr.unmodulated_plain_value() }
    }

    /// Default normalized value.
    pub fn default_norm(&self) -> f32 {
        unsafe { self.ptr.default_normalized_value() }.clamp(0.0, 1.0)
    }

    /// Default plain value.
    pub fn default_plain(&self) -> f32 {
        unsafe { self.ptr.default_plain_value() }
    }

    /// Writes a normalized value through `ParamSetter` (host automation path).
    pub fn set_norm(&self, setter: &ParamSetter<'_>, value: f32) {
        if !value.is_finite() {
            return;
        }
        let normalized = value.clamp(0.0, 1.0);
        unsafe {
            setter.raw_context.raw_begin_set_parameter(self.ptr);
            setter
                .raw_context
                .raw_set_parameter_normalized(self.ptr, normalized);
            setter.raw_context.raw_end_set_parameter(self.ptr);
        }
    }

    /// Writes a plain value; the parameter snaps it before it reaches the host.
    pub fn set_plain(&self, setter: &ParamSetter<'_>, value: f32) {
        if !value.is_finite() {
            return;
        }
        let normalized = unsafe { self.ptr.preview_normalized(value) };
        self.set_norm(setter, normalized);
    }

    /// Adds `delta` to the normalized value and returns the new value.
    pub fn add_norm(&self, setter: &ParamSetter<'_>, delta: f32) -> f32 {
        let next = (self.norm() + delta).clamp(0.0, 1.0);
        self.set_norm(setter, next);
        next
    }

    /// Native display string, with units from the frozen manifest.
    pub fn text(&self) -> String {
        let plain = self.plain();
        format_display(self.spec.id, self.spec, plain)
    }

    /// Compact display string (for very small cells).
    pub fn text_compact(&self) -> String {
        let text = self.text();
        text.replace(" ", "")
    }

    /// Tooltip: stable id, native value, range and unit.
    pub fn tooltip(&self) -> String {
        format!(
            "{} · {}\n{}\n{} .. {} {}",
            self.spec.id,
            self.spec.name,
            mapped_text(self.spec.id, self),
            trim_number(self.spec.min),
            trim_number(self.spec.max),
            self.spec.unit.display_unit().trim()
        )
    }
}

/// Returns the enum labels for a parameter, if it is discrete.
pub fn enum_labels(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "voice_mode" => &["POLY", "MONO", "LEGATO"],
        "df_wave" => &["SAW", "SQR", "PLS", "TRI", "SIN", "FRC"],
        "df_noise_color" => &["WHITE", "PINK"],
        "df_sub_octave" => &["−1", "−2"],
        "cr_material" => &["STRING", "GLASS", "METAL", "WOOD", "STONE"],
        "pt_character" => &["CLICK", "STRIKE", "BOW", "BREATH", "SHATTER"],
        "tm_division" | "tc_pulse_division" => &[
            "1/1", "1/2", "1/4", "1/8", "1/16", "1/4T", "1/8T", "1/16T", "1/32",
        ],
        "tm_shape" | "tm2_shape" => &["SINE", "TRI", "SAW+", "SAW-", "SQR", "RAND"],
        "tc_pitch_quantize" => &["OFF", "SEMI", "FIFTH", "OCT"],
        "tc_routing" => &["SERIAL", "SEND", "PARALLEL"],
        "reverb_mode" => &["PLATE", "HALL", "GATED"],
        "oversample" => &["1×", "2×", "4×"],
        "quality" => &["DRAFT", "NORMAL", "HIGH"],
        "voice_steal_mode" => &["OLDEST", "QUIETEST", "LOWEST"],
        "midi_channel" => &[
            "OMNI", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
            "15", "16",
        ],
        _ => return None,
    })
}

/// Offset applied before looking up an enum label (`df_sub_octave` is 1..2).
pub fn enum_offset(id: &str) -> f32 {
    match id {
        "df_sub_octave" => 1.0,
        _ => 0.0,
    }
}

/// Human-readable value for an ID in the frozen manifest.
pub fn format_display(id: &str, spec: &ParamSpec, plain: f32) -> String {
    if let Some(labels) = enum_labels(id) {
        let index = (plain - enum_offset(id)).round().max(0.0) as usize;
        return labels.get(index).copied().unwrap_or("?").to_owned();
    }
    match spec.unit {
        ParamUnit::Bool => {
            if plain >= 0.5 {
                "ON".to_owned()
            } else {
                "OFF".to_owned()
            }
        }
        ParamUnit::Percent => format!("{:.0}%", plain * 100.0),
        ParamUnit::Db => format!("{:+.1} dB", plain),
        ParamUnit::Ms => {
            if plain >= 1000.0 {
                format!("{:.2} s", plain / 1000.0)
            } else {
                format!("{:.0} ms", plain)
            }
        }
        ParamUnit::Seconds => format!("{:.2} s", plain),
        ParamUnit::Hz => {
            if plain >= 1000.0 {
                format!("{:.2} kHz", plain / 1000.0)
            } else if plain >= 100.0 {
                format!("{:.0} Hz", plain)
            } else {
                format!("{:.2} Hz", plain)
            }
        }
        ParamUnit::Cent => format!("{:+.0} ct", plain),
        ParamUnit::Semitone => format!("{:+.1} st", plain),
        ParamUnit::Ratio => format!("{:.2}×", plain),
        ParamUnit::Bipolar => format!("{:+.2}", plain),
        ParamUnit::Voices => format!("{:02}", plain.round() as i32),
        ParamUnit::Steps => format!("{:02}", plain.round() as i32),
        ParamUnit::Modes => format!("{:02}", plain.round() as i32),
        ParamUnit::Octave => format!("-{}", plain.round() as i32),
        ParamUnit::Channel => {
            let channel = plain.round() as i32;
            if channel == 0 {
                "OMNI".to_owned()
            } else {
                format!("CH {channel}")
            }
        }
        ParamUnit::Int => format!("{}", plain.round() as i32),
        ParamUnit::Enum => format!("{}", plain.round() as i32),
    }
}

/// Post-curve for parameters whose UI value is logarithmic even though the
/// host range is normalized (`tc_time` maps 0..1 to 5..500 ms).
pub fn mapped_text(id: &str, param: &ParamRef) -> String {
    if id == "tc_time" {
        let ms = 5.0 * (500.0f32 / 5.0).powf(param.norm());
        if ms >= 100.0 {
            format!("{ms:.0} ms")
        } else {
            format!("{ms:.1} ms")
        }
    } else {
        param.text()
    }
}

/// Native numeric value used by accessibility (tc_time is reported in ms).
pub fn numeric_value(id: &str, param: &ParamRef) -> f64 {
    if id == "tc_time" {
        (5.0 * (500.0f32 / 5.0).powf(param.norm())) as f64
    } else {
        param.plain() as f64
    }
}

/// The normalized position of `value` inside `[min, max]`.
pub fn norm_of(value: f32, min: f32, max: f32) -> f32 {
    ((value - min) / (max - min).max(f32::EPSILON)).clamp(0.0, 1.0)
}

fn trim_number(value: f32) -> String {
    if (value - value.round()).abs() < 1.0e-4 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

/// Draws a normalized knob with a label above and a native value below.
#[allow(clippy::too_many_arguments)]
pub fn knob(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    id: &'static str,
    label_text: &'static str,
    size: f32,
    accent_bundle: Accent,
    big: bool,
    muted: bool,
) {
    let param = store.param(id);
    let current = param.norm();
    let mut next = current;
    let knob_rect = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + 14.0 + size * 0.5),
        vec2(size + 8.0, size + 8.0),
    );
    mono_center(
        ui,
        Canvas::new(),
        rect.center().x,
        rect.top() + 7.0,
        label_text,
        7.0,
        palette::MUTED,
    );
    ui.scope(|ui| {
        if muted {
            ui.set_opacity(0.47);
        }
        at(ui, knob_rect, |ui| {
            let response = Knob::new(
                ("fracture-knob", id, rect.min.x as i32, rect.min.y as i32),
                &|| param.norm(),
                &mut |value| {
                    next = value;
                    *dirty = true;
                },
            )
            .range(0.0, 1.0)
            .default_value(param.default_norm())
            .label(label_text)
            .text(false)
            .size(size)
            .accent(accent_bundle)
            .show(ui);
            let response = response.on_hover_text(param.tooltip());
            response.widget_info(|| {
                WidgetInfo::slider(
                    true,
                    numeric_value(id, &param),
                    format!("{label_text} {}", mapped_text(id, &param)),
                )
            });
        });
    });
    if (next - current).abs() > f32::EPSILON {
        param.set_norm(setter, next);
    }
    let value = mapped_text(id, &param);
    mono_center(
        ui,
        Canvas::new(),
        rect.center().x,
        rect.top() + 14.0 + size + 10.0,
        value,
        if big { 15.0 } else { 9.0 },
        if big {
            palette::TEXT_BRIGHT
        } else {
            palette::TEXT
        },
    );
}

/// Draws a macro knob with neutral detent text.
pub fn macro_knob(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    id: &'static str,
    label_text: &'static str,
) {
    knob(
        ui,
        rect,
        store,
        setter,
        dirty,
        id,
        label_text,
        52.0,
        accent::CYAN,
        true,
        false,
    );
    let value = store.param(id).norm();
    if (value - 0.5).abs() < 0.005 {
        mono_right(
            ui,
            Canvas::new(),
            rect.right() - 8.0,
            rect.top() + 8.0,
            "N",
            6.0,
            palette::MUTED,
        );
    }
}

/// Integer stepper for IDs whose native range is wider than a segmented row
/// (`midi_channel`, `resonator_modes`). Writes the native integer value.
pub fn stepper(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    id: &'static str,
    accent_bundle: Accent,
) {
    let param = store.param(id);
    let current = param.plain().round() as i32;
    let min = param.spec.min.round() as i32;
    let max = param.spec.max.round() as i32;
    let value_text = format_display(id, param.spec, current as f32);
    let minus = Rect::from_min_size(rect.min, vec2(26.0, rect.height()));
    let plus = Rect::from_min_size(
        pos2(rect.right() - 26.0, rect.top()),
        vec2(26.0, rect.height()),
    );
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::CONTROL, palette::WELL);
    painter.rect_stroke(
        rect,
        radius::CONTROL,
        Stroke::new(1.0, palette::LINE),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        &value_text,
        theme::font_data(8.0),
        palette::TEXT_BRIGHT,
    );
    for (button, label, delta) in [(minus, "−", -1), (plus, "+", 1)] {
        let response = ui.interact(
            button,
            Id::unique((
                "fracture-stepper",
                id,
                label,
                rect.min.x as i32,
                rect.min.y as i32,
            )),
            Sense::click(),
        );
        painter.text(
            button.center(),
            Align2::CENTER_CENTER,
            label,
            theme::font_data(10.0),
            if response.hovered() {
                accent_bundle.light
            } else {
                palette::MUTED
            },
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{label} {id}")));
        if response.clicked() {
            let next = (current + delta).clamp(min, max);
            if next != current {
                param.set_plain(setter, next as f32);
                *dirty = true;
            }
        }
    }
    let response = ui.interact(
        rect,
        Id::unique((
            "fracture-stepper-body",
            id,
            rect.min.x as i32,
            rect.min.y as i32,
        )),
        Sense::hover(),
    );
    response.on_hover_text(format!("{} · {} · {} .. {}", id, value_text, min, max));
}

/// Draws a boolean toggle. Always shows ON/OFF text, never color only.
pub fn toggle(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    id: &'static str,
    accent_bundle: Accent,
) -> bool {
    let param = store.param(id);
    let on = param.plain() >= 0.5;
    let text = if on { "ON" } else { "OFF" };
    let response = at(ui, rect, |ui| {
        NeonButton::new(
            ("fracture-toggle", id, rect.min.x as i32, rect.min.y as i32),
            text,
        )
        .selected(on)
        .accent(accent_bundle)
        .size(rect.size())
        .show(ui)
    });
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("{id} {text}")));
    let clicked = response.on_hover_text(param.tooltip()).clicked();
    if clicked {
        param.set_plain(setter, if on { 0.0 } else { 1.0 });
        *dirty = true;
    }
    clicked
}

/// Draws an enum as a segmented control.
pub fn segmented(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    id: &'static str,
    accent_bundle: Accent,
) {
    let Some(labels) = enum_labels(id) else {
        return;
    };
    let param = store.param(id);
    let offset = enum_offset(id);
    let current = ((param.plain() - offset).round().max(0.0) as usize).min(labels.len() - 1);
    let mut next = current;
    let response = at(ui, rect, |ui| {
        Segmented::new(
            ("fracture-seg", id, rect.min.x as i32, rect.min.y as i32),
            labels,
            &|| current,
            &mut |index| {
                next = index;
            },
        )
        .accent(accent_bundle)
        .width(rect.width())
        .height(rect.height())
        .show(ui)
    });
    response.on_hover_text(param.tooltip());
    if next != current {
        param.set_plain(setter, next as f32 + offset);
        *dirty = true;
    }
}

/// Draws a normalized slider with the native value on the right.
#[allow(clippy::too_many_arguments)]
pub fn slider(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    id: &'static str,
    label_text: &'static str,
    accent_bundle: Accent,
) {
    let param = store.param(id);
    let current = param.norm();
    let mut next = current;
    mono(
        ui,
        Canvas::new(),
        rect.left(),
        rect.center().y,
        label_text,
        7.0,
        palette::MUTED,
    );
    mono_right(
        ui,
        Canvas::new(),
        rect.right(),
        rect.center().y,
        mapped_text(id, &param),
        8.0,
        palette::TEXT,
    );
    let track = Rect::from_min_max(
        pos2(rect.left() + 84.0, rect.top() + 4.0),
        pos2(rect.right() - 56.0, rect.bottom() - 4.0),
    );
    if track.width() < 12.0 {
        return;
    }
    at(ui, track, |ui| {
        let response = NeonSlider::new(
            ("fracture-slider", id, rect.min.x as i32, rect.min.y as i32),
            &|| param.norm(),
            &mut |value| {
                next = value;
                *dirty = true;
            },
        )
        .range(0.0, 1.0)
        .default_value(param.default_norm())
        .width(track.width())
        .text(false)
        .accent(accent_bundle)
        .show(ui);
        let response = response.on_hover_text(param.tooltip());
        response.widget_info(|| {
            WidgetInfo::slider(
                true,
                numeric_value(id, &param),
                format!("{label_text} {}", mapped_text(id, &param)),
            )
        });
    });
    if (next - current).abs() > f32::EPSILON {
        param.set_norm(setter, next);
    }
}

/// Draws a labelled 28 px row with a small normalized slider.
#[allow(clippy::too_many_arguments)]
pub fn slider_row(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    store: &ParamStore,
    setter: &ParamSetter<'_>,
    dirty: &mut bool,
    id: &'static str,
    label_text: &'static str,
    accent_bundle: Accent,
) {
    slider(
        ui,
        Rect::from_min_size(pos2(x, y), vec2(width, 24.0)),
        store,
        setter,
        dirty,
        id,
        label_text,
        accent_bundle,
    );
}

/// Draws a page tab with an accessible Role::Tab.
pub fn tab(ui: &mut Ui, rect: Rect, text: &str, selected: bool, accent_color: Color32) -> bool {
    let response = ui.interact(rect, Id::unique(("fracture-tab", text)), Sense::click());
    let hover = response.hovered();
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    if selected {
        painter.rect_filled(rect, radius::CONTROL, theme::with_alpha(accent_color, 42));
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(rect.width(), 2.0)),
            CornerRadius::same(1),
            accent_color,
        );
        painter.rect_stroke(
            rect,
            radius::CONTROL,
            Stroke::new(1.0, theme::with_alpha(accent_color, 180)),
            StrokeKind::Inside,
        );
    } else if hover {
        painter.rect_filled(rect, radius::CONTROL, palette::PANEL_HOVER);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            radius::CONTROL,
            Stroke::new(2.0, palette::CYAN),
            StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::font_data(7.0),
        if selected {
            palette::TEXT_BRIGHT
        } else if hover {
            palette::TEXT
        } else {
            palette::MUTED
        },
    );
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, text));
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

/// Draws a small chip button (header meta, badges).
pub fn chip(
    ui: &mut Ui,
    rect: Rect,
    text: &str,
    selected: bool,
    accent_bundle: Accent,
    id_source: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let response = at(ui, rect, |ui| {
        NeonButton::new(id_source, text)
            .selected(selected)
            .accent(accent_bundle)
            .size(rect.size())
            .show(ui)
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

/// Reads a normalized value by stable ID.
pub fn norm(store: &ParamStore, id: &'static str) -> f32 {
    store.param(id).norm()
}

/// Reads a plain value by stable ID.
pub fn plain(store: &ParamStore, id: &'static str) -> f32 {
    store.param(id).plain()
}

/// True when `id` is a boolean parameter and is on.
pub fn on(store: &ParamStore, id: &'static str) -> bool {
    plain(store, id) >= 0.5
}

/// Draws the shared focus ring around an arbitrary rect when focused.
pub fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            radius::CONTROL,
            Stroke::new(2.0, palette::CYAN),
            StrokeKind::Inside,
        );
    }
}

/// Applies the shared theme (fonts + style) once per context.
pub fn apply_theme(ctx: &egui::Context) {
    theme::apply_theme(ctx);
}

/// Common theme helper re-export so tests can assert contrast.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    common_theme::contrast_ratio(a, b)
}

/// Reserved for paint helpers that need the shared panel padding.
pub fn panel_padding() -> egui::Vec2 {
    paint::panel_padding()
}

/// A deterministic 0..1 hash used by the read-only step display.
pub fn hash01(seed: u32) -> f32 {
    let mut x = seed;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x as f32) / (u32::MAX as f32)
}

/// First MIDI note of the two-octave audition keyboard for an octave number.
pub fn audition_first_note(octave: i32) -> u8 {
    ((octave.clamp(1, 6) + 1) * 12).clamp(0, 108) as u8
}

/// All parameters displayed by the editor, grouped by page/section.
///
/// The union of these slices is the 144-ID frozen contract; the integration
/// test `ui_parameter_coverage` proves it has no gaps or duplicates.
pub const PAGE_IDS: &[(&str, &[&str])] = &[
    (
        "IDENTITY · RAIL",
        &[
            "id_fracture",
            "id_shatter",
            "id_density",
            "id_instability",
            "id_metallic",
            "id_suction",
            "id_tearing",
            "id_collapse",
            "id_evolution",
            "id_void",
            "id_resonance",
        ],
    ),
    (
        "MAIN · MACRO",
        &[
            "macro_fracture",
            "macro_resonance",
            "macro_atmosphere",
            "macro_collapse",
            "macro_motion",
            "macro_tone",
        ],
    ),
    (
        "MAIN · PERFORM",
        &[
            "velocity_sens",
            "key_track",
            "aftertouch_vca",
            "aftertouch_resonance",
            "aftertouch_collapse",
            "modwheel_collapse",
        ],
    ),
    (
        "MAIN · VOICE",
        &[
            "voice_mode",
            "voice_count",
            "glide_ms",
            "pitch_bend_range",
            "tuning_ref_hz",
        ],
    ),
    (
        "FRACTURE",
        &[
            "df_on",
            "df_level",
            "df_pitch",
            "df_fine",
            "df_wave",
            "df_pulse_width",
            "df_fracture",
            "df_fold",
            "df_detune",
            "df_phase",
            "df_sub_level",
            "df_sub_octave",
            "df_noise_level",
            "df_noise_color",
            "df_drive",
        ],
    ),
    (
        "RESONANCE",
        &[
            "cr_on",
            "cr_level",
            "cr_pitch",
            "cr_material",
            "cr_decay_s",
            "cr_damping",
            "cr_brightness",
            "cr_inharmonic",
            "cr_excitation",
            "cr_bow",
            "cr_stretch",
            "cr_spread",
            "cr_resonance",
            "cr_key_track",
            "resonator_modes",
        ],
    ),
    (
        "ATMOSPHERE",
        &[
            "ca_on",
            "ca_level",
            "ca_pitch",
            "ca_detune",
            "ca_voices",
            "ca_formant",
            "ca_air",
            "ca_noise",
            "ca_evolution",
            "ca_spread",
            "ca_choir",
            "ca_octave_mix",
            "ca_phase",
        ],
    ),
    (
        "TRANSIENT",
        &[
            "pt_on",
            "pt_level",
            "pt_character",
            "pt_decay_ms",
            "pt_tone",
            "pt_velocity",
            "pt_random",
            "pt_resonator_send",
            "pt_direct_send",
        ],
    ),
    (
        "TEMPORAL · MOD",
        &[
            "tm_on",
            "tm_rate_hz",
            "tm_sync",
            "tm_division",
            "tm_shape",
            "tm_phase",
            "tm_pitch_depth",
            "tm_cutoff_depth",
            "tm_resonance_depth",
            "tm_pan_depth",
            "tm_collapse_depth",
            "tm_chaos",
            "tm_step_count",
            "tm_step_smooth",
            "tm_per_voice",
            "tm2_rate_hz",
            "tm2_shape",
            "tm2_depth",
        ],
    ),
    (
        "TEMPORAL · COLLAPSE",
        &[
            "tc_on",
            "tc_amount",
            "tc_freeze",
            "tc_freeze_amount",
            "tc_time",
            "tc_feedback",
            "tc_diffusion",
            "tc_damping",
            "tc_pitch_drift",
            "tc_pitch_quantize",
            "tc_pulse_division",
            "tc_pulse_depth",
            "tc_blur",
            "tc_mix",
            "tc_routing",
        ],
    ),
    (
        "OUTPUT · MASTER",
        &[
            "master_gain",
            "master_width",
            "limiter_on",
            "limiter_ceiling_db",
        ],
    ),
    (
        "OUTPUT · CHAIN",
        &[
            "chain_drive",
            "chain_tone",
            "chain_eq_low_db",
            "chain_eq_mid_db",
            "chain_eq_high_db",
            "chorus_on",
            "chorus_rate",
            "chorus_depth",
            "chorus_mix",
            "reverb_on",
            "reverb_mode",
            "reverb_size",
            "reverb_decay_s",
            "reverb_damping",
            "reverb_predelay_ms",
            "reverb_mix",
            "reverb_width",
        ],
    ),
    (
        "ADVANCED",
        &[
            "oversample",
            "quality",
            "rng_seed",
            "smoothing_ms",
            "dc_block_on",
            "phase_random",
            "voice_steal_mode",
            "mono_retrigger",
            "midi_channel",
            "osc_drift",
        ],
    ),
];

/// Flattened union of [`PAGE_IDS`] in declaration order.
pub fn ui_param_ids() -> Vec<&'static str> {
    PAGE_IDS.iter().flat_map(|(_, ids)| *ids).copied().collect()
}

/// Kind of control a parameter is rendered with.
pub fn control_kind(spec: &ParamSpec) -> ParamKind {
    spec.kind
}
