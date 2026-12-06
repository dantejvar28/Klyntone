//! Klyntone NOCTYRA editor.
//!
//! The layout follows the approved 1100 × 700 synthwave mockup (`design/README.md`
//! §16). Panels, knobs, sliders, segmented controls, voice LEDs, ribbon,
//! keyboard, aftertouch bars and meters come from `klyntone-plugin-common`; this
//! module only composes them, paints the bespoke filter/envelope displays and
//! wires every control to the real `NoctyraParams` / engine.
//!
//! The canvas is authored in logical points. At runtime the editor zooms to fit
//! the viewport (including 2× HiDPI) and wraps the canvas in a scroll area when
//! the window is shorter than the reference height, so the whole instrument
//! remains reachable from 700 × 500 to 1920 × 1200.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use egui::emath::TSTransform;
use egui::{
    Align, Align2, Color32, CornerRadius, Id, LayerId, Layout, Mesh, Order, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2, vec2,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::params::internals::ParamPtr;
use nice_plug::prelude::*;
use nice_plug_egui::{Frame as EditorFrame, NiceEguiApp};

use klyntone_plugin_common::paint;
use klyntone_plugin_common::widgets::{
    AftertouchBars, GlowPanel, Knob, NeonButton, NeonSlider, NoteEvent, PianoKeyboard, Ribbon,
    SectionHeader, Segmented, StereoMeter, SynthwaveBackdrop, VoiceLeds,
};

use crate::NoctyraParams;
use crate::dsp::arp::{ArpMode, ArpRate};
use crate::dsp::engine::{SharedState, UiCommand};
use crate::dsp::reverb::ReverbMode;
use crate::presets::{self, Preset};
use crate::theme::{self, Accent, accent, palette, radius};

const DESIGN_W: f32 = 1100.0;
const DESIGN_H: f32 = 700.0;

fn canvas_layer_id() -> LayerId {
    LayerId::new(Order::Middle, Id::unique("noctyra-canvas"))
}

/// Maps the fixed 1100 × 700 design canvas into the viewport, scaled uniformly
/// and centered (letterboxed). This is purely visual; it never requests a host
/// resize or changes egui's zoom factor.
fn canvas_transform(viewport: Rect) -> TSTransform {
    let scale = (viewport.width() / DESIGN_W)
        .min(viewport.height() / DESIGN_H)
        .clamp(0.05, 4.0);
    let scaled = vec2(DESIGN_W * scale, DESIGN_H * scale);
    let origin = viewport.center() - scaled * 0.5;
    TSTransform::new(origin.to_vec2(), scale)
}

const FALLBACK_PRESET_NAME: &str = "Init";

const WAVE_NAMES: [&str; 4] = ["SAW", "SQR", "PLS", "TRI"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Popover {
    Layer,
    Filter,
    Glide,
    Aftertouch,
    Arp,
    Reverb,
    Unison,
    Mod,
    DriveEq,
}

pub struct NoctyraApp {
    params: Arc<NoctyraParams>,
    shared: Arc<SharedState>,
    gui: Option<GuiContext>,
    preset_index: usize,
    preset_browser_open: bool,
    preset_search: String,
    preset_filter: Option<usize>,
    preset_scroll: f32,
    pitch_wheel: f32,
    mod_wheel: f32,
    popover: Option<Popover>,
}

impl NoctyraApp {
    pub fn new(params: Arc<NoctyraParams>, shared: Arc<SharedState>) -> Self {
        Self {
            params,
            shared,
            gui: None,
            preset_index: 0,
            preset_browser_open: false,
            preset_search: String::new(),
            preset_filter: None,
            preset_scroll: 0.0,
            pitch_wheel: 0.5,
            mod_wheel: 0.0,
            popover: None,
        }
    }

    fn preset_name(&self) -> &'static str {
        presets::preset(self.preset_index)
            .map(|preset| preset.name.as_str())
            .unwrap_or(FALLBACK_PRESET_NAME)
    }

    fn preset_category(&self) -> &'static str {
        presets::preset(self.preset_index)
            .map(|preset| preset.category.as_str())
            .unwrap_or("PAD")
    }

    fn open_preset_browser(&mut self, filter: Option<usize>) {
        self.preset_filter = filter;
        self.preset_scroll = 0.0;
        self.preset_browser_open = true;
        self.popover = None;
    }

    fn apply_preset(&mut self, index: usize, setter: &ParamSetter) {
        let Some(preset) = presets::preset(index) else {
            return;
        };
        self.preset_index = index;
        let values = preset.values.clone();
        let params = self.params.param_map();
        let map: Vec<(String, ParamPtr)> = params
            .into_iter()
            .map(|(id, pointer, _)| (id, pointer))
            .collect();
        apply_native_values(&values, &map, setter);
    }

    fn next_preset(&mut self, setter: &ParamSetter) {
        let count = presets::presets().len();
        if count == 0 {
            return;
        }
        self.apply_preset((self.preset_index + 1) % count, setter);
    }

    fn prev_preset(&mut self, setter: &ParamSetter) {
        let count = presets::presets().len();
        if count == 0 {
            return;
        }
        self.apply_preset((self.preset_index + count - 1) % count, setter);
    }

    fn layer(&self) -> LayerView<'_> {
        LayerView {
            params: &self.params,
            second: self.params.layer_mode.value() == 1,
        }
    }
}

fn apply_native_values(values: &[(String, f32)], map: &[(String, ParamPtr)], setter: &ParamSetter) {
    for (id, native) in values {
        let Some((_, pointer)) = map.iter().find(|(known, _)| known == id) else {
            continue;
        };
        let normalized = unsafe { pointer.preview_normalized(*native) };
        if !normalized.is_finite() {
            continue;
        }
        let normalized = normalized.clamp(0.0, 1.0);
        unsafe {
            setter.raw_context.raw_begin_set_parameter(*pointer);
            setter
                .raw_context
                .raw_set_parameter_normalized(*pointer, normalized);
            setter.raw_context.raw_end_set_parameter(*pointer);
        }
    }
}

fn category_accent(category: &str) -> Accent {
    if category.eq_ignore_ascii_case("pad") {
        accent::MAGENTA
    } else if category.eq_ignore_ascii_case("brass") {
        accent::AMBER
    } else if category.eq_ignore_ascii_case("strings") {
        accent::CYAN
    } else if category.eq_ignore_ascii_case("keys") {
        accent::PINK
    } else if category.eq_ignore_ascii_case("lead") {
        accent::MAGENTA
    } else if category.eq_ignore_ascii_case("arp") {
        accent::MAGENTA
    } else if category.eq_ignore_ascii_case("fx") {
        accent::AMBER
    } else {
        accent::CYAN
    }
}

fn arp_mode_short(index: i32) -> &'static str {
    match ArpMode::from_index(index) {
        ArpMode::Up => "UP",
        ArpMode::Down => "DOWN",
        ArpMode::UpDown => "UPDN",
        ArpMode::DownUp => "DNUP",
        ArpMode::Random => "RND",
        ArpMode::AsPlayed => "ASPL",
    }
}

fn arp_status_text(on: bool, rate: i32, mode: i32) -> String {
    if on {
        format!(
            "ARP {} {}",
            ArpRate::from_index(rate).label(),
            arp_mode_short(mode)
        )
    } else {
        "ARP OFF".to_owned()
    }
}

fn reverb_status_text(on: bool, mode: i32, mix: f32) -> String {
    if on {
        format!(
            "{} {:.0}%",
            ReverbMode::from_index(mode).label().to_uppercase(),
            mix.clamp(0.0, 1.0) * 100.0
        )
    } else {
        "REVERB OFF".to_owned()
    }
}

/// Header chip with a small power target on the left and the status/open target
/// on the rest of the surface. Returns `(toggle_clicked, open_clicked)`.
fn status_chip(
    ui: &mut Ui,
    rect: Rect,
    on: bool,
    label: &str,
    accent_color: Accent,
    id_prefix: &'static str,
    power_tip: &'static str,
    open_tip: &'static str,
) -> (bool, bool) {
    let power_rect = Rect::from_min_size(rect.min, vec2(22.0, rect.height()));
    let open_rect = Rect::from_min_size(
        pos2(rect.left() + 22.0, rect.top()),
        vec2(rect.width() - 22.0, rect.height()),
    );
    let power = ui.interact(power_rect, Id::unique((id_prefix, "power")), Sense::click());
    let open = ui.interact(open_rect, Id::unique((id_prefix, "open")), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        open.id.with("hover"),
        power.hovered() || open.hovered(),
        0.12,
    );
    let pressed = power.is_pointer_button_down_on() || open.is_pointer_button_down_on();

    let fill = if pressed {
        theme::with_alpha(accent_color.dark, 220)
    } else if on {
        theme::with_alpha(accent_color.dark, 155)
    } else if hover > 0.01 {
        palette::PANEL_HOVER
    } else {
        palette::WELL
    };
    let border = if on || hover > 0.01 {
        accent_color.base
    } else {
        palette::LINE
    };
    let text_color = if on {
        accent_color.light
    } else if hover > 0.01 {
        palette::TEXT_BRIGHT
    } else {
        palette::MUTED
    };

    if ui.is_rect_visible(rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(6.0)));
        if on {
            paint::glow_round_rect(&painter, rect, radius::CONTROL, accent_color.base, 30, 2);
        }
        painter.rect_filled(rect, radius::CONTROL, fill);
        painter.rect_stroke(
            rect,
            radius::CONTROL,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );

        let dot = pos2(rect.left() + 10.0, rect.center().y);
        if on {
            paint::glow_circle(&painter, dot, 2.8, accent_color.base, 90, 2);
            painter.circle_filled(dot, 2.8, accent_color.light);
            painter.circle_filled(dot, 1.0, palette::INK);
        } else {
            painter.circle_stroke(dot, 2.8, Stroke::new(1.0, palette::LINE_BRIGHT));
        }

        painter.text(
            pos2(rect.left() + 24.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::font_data(6.2),
            text_color,
        );

        if power.has_focus() || open.has_focus() {
            paint::focus_ring(&painter, rect, radius::CONTROL);
        }
    }

    let toggle_clicked = power.on_hover_text(power_tip).clicked();
    let open_clicked = open.on_hover_text(open_tip).clicked();
    (toggle_clicked, open_clicked)
}

impl NiceEguiApp for NoctyraApp {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut EditorFrame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        theme::apply_theme(&egui_ctx);
        self.gui = Some(nice_gui_ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut EditorFrame) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = gui.param_setter();
        self.draw(ui, &setter);
    }
}

// ---------------------------------------------------------------------------
// Canvas helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Canvas {
    origin: Pos2,
}

impl Canvas {
    fn pos(self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y)
    }

    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pos(x, y), vec2(w, h))
    }
}

fn at<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    at_clip(ui, rect, rect, add)
}

fn at_clip<R>(ui: &mut Ui, rect: Rect, clip: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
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

fn text(
    ui: &Ui,
    c: Canvas,
    x: f32,
    y: f32,
    align: Align2,
    value: impl ToString,
    font: egui::FontId,
    color: Color32,
) {
    ui.painter()
        .text(c.pos(x, y), align, value.to_string(), font, color);
}

fn mono(ui: &Ui, c: Canvas, x: f32, y: f32, value: impl ToString, size: f32, color: Color32) {
    text(
        ui,
        c,
        x,
        y,
        Align2::LEFT_CENTER,
        value,
        theme::font_data(size),
        color,
    );
}

fn mono_right(ui: &Ui, c: Canvas, x: f32, y: f32, value: impl ToString, size: f32, color: Color32) {
    text(
        ui,
        c,
        x,
        y,
        Align2::RIGHT_CENTER,
        value,
        theme::font_data(size),
        color,
    );
}

fn centered(ui: &Ui, c: Canvas, x: f32, y: f32, value: impl ToString, size: f32, color: Color32) {
    text(
        ui,
        c,
        x,
        y,
        Align2::CENTER_CENTER,
        value,
        theme::font_data(size),
        color,
    );
}

fn label(ui: &Ui, c: Canvas, x: f32, y: f32, value: impl ToString, size: f32, color: Color32) {
    text(
        ui,
        c,
        x,
        y,
        Align2::LEFT_CENTER,
        value,
        theme::font_ui_semibold(size),
        color,
    );
}

fn card(
    ui: &mut Ui,
    _c: Canvas,
    rect: Rect,
    accent_color: Color32,
    title: &str,
    meta: Option<&str>,
    halo: bool,
    add: impl FnOnce(&mut Ui),
) {
    at_clip(ui, rect, rect.expand(12.0), |ui| {
        GlowPanel::new(accent_color)
            .size(rect.size())
            .halo(halo)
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
        add(ui);
    });
}

// ---------------------------------------------------------------------------
// Value formatting and parameter mapping
// ---------------------------------------------------------------------------

fn fmt_hz(value: f32) -> String {
    if value >= 1_000.0 {
        format!("{:.2} kHz", value / 1_000.0)
    } else {
        format!("{value:.0} Hz")
    }
}

fn fmt_ms(value: f32) -> String {
    if value >= 1_000.0 {
        format!("{:.2} s", value / 1_000.0)
    } else {
        format!("{value:.0} ms")
    }
}

fn fmt_pct(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
}

fn fmt_semis(value: f32) -> String {
    format!("{value:+.1} st")
}

fn fmt_cents(value: f32) -> String {
    format!("{value:+.0} ct")
}

fn fmt_rate(value: f32) -> String {
    if value >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

fn linear_to_db(value: f32) -> f32 {
    if value <= 1.0e-6 {
        -60.0
    } else {
        (20.0 * value.log10()).clamp(-60.0, 0.0)
    }
}

fn log_norm(value: f32, min: f32, max: f32) -> f32 {
    ((value.max(min) / min).ln() / (max / min).ln()).clamp(0.0, 1.0)
}

fn log_value(norm: f32, min: f32, max: f32) -> f32 {
    min * (max / min).powf(norm.clamp(0.0, 1.0))
}

fn set_f32(setter: &ParamSetter, param: &FloatParam, value: f32) {
    if !value.is_finite() {
        return;
    }
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn set_i32(setter: &ParamSetter, param: &IntParam, value: i32) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn set_bool(setter: &ParamSetter, param: &BoolParam, value: bool) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn set_f32_pct(setter: &ParamSetter, param: &FloatParam, percent: f32) {
    set_f32(setter, param, (percent / 100.0).clamp(0.0, 1.0));
}

/// The layer whose patch controls the oscillator, mixer, filter and envelope
/// cards. Layer II has its own complete patch in `NoctyraParams`; the header
/// switch edits it directly, while ribbon, master, FX and meters stay global.
#[derive(Clone, Copy)]
struct LayerView<'a> {
    params: &'a NoctyraParams,
    second: bool,
}

impl<'a> LayerView<'a> {
    fn vco_a_wave(&self) -> &'a IntParam {
        if self.second {
            &self.params.l2_vco_a_wave
        } else {
            &self.params.vco_a_wave
        }
    }
    fn vco_a_on(&self) -> &'a BoolParam {
        if self.second {
            &self.params.l2_vco_a_on
        } else {
            &self.params.vco_a_on
        }
    }
    fn vco_a_tune(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_a_tune
        } else {
            &self.params.vco_a_tune
        }
    }
    fn vco_a_fine(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_a_fine
        } else {
            &self.params.vco_a_fine
        }
    }
    fn vco_a_pw(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_a_pw
        } else {
            &self.params.vco_a_pw
        }
    }
    fn vco_b_wave(&self) -> &'a IntParam {
        if self.second {
            &self.params.l2_vco_b_wave
        } else {
            &self.params.vco_b_wave
        }
    }
    fn vco_b_on(&self) -> &'a BoolParam {
        if self.second {
            &self.params.l2_vco_b_on
        } else {
            &self.params.vco_b_on
        }
    }
    fn vco_b_tune(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_b_tune
        } else {
            &self.params.vco_b_tune
        }
    }
    fn vco_b_fine(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_b_fine
        } else {
            &self.params.vco_b_fine
        }
    }
    fn vco_b_pw(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_b_pw
        } else {
            &self.params.vco_b_pw
        }
    }
    fn vco_a_level(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_a_level
        } else {
            &self.params.vco_a_level
        }
    }
    fn vco_b_level(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_vco_b_level
        } else {
            &self.params.vco_b_level
        }
    }
    fn sub_level(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_sub_level
        } else {
            &self.params.sub_level
        }
    }
    fn sub_octave(&self) -> &'a IntParam {
        if self.second {
            &self.params.l2_sub_octave
        } else {
            &self.params.sub_octave
        }
    }
    fn noise_level(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_noise_level
        } else {
            &self.params.noise_level
        }
    }
    fn noise_pink(&self) -> &'a BoolParam {
        if self.second {
            &self.params.l2_noise_pink
        } else {
            &self.params.noise_pink
        }
    }
    fn ring_level(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_ring_level
        } else {
            &self.params.ring_level
        }
    }
    fn hpf_cutoff(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_hpf_cutoff
        } else {
            &self.params.hpf_cutoff
        }
    }
    fn hpf_res(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_hpf_res
        } else {
            &self.params.hpf_res
        }
    }
    fn lpf_cutoff(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_lpf_cutoff
        } else {
            &self.params.lpf_cutoff
        }
    }
    fn lpf_res(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_lpf_res
        } else {
            &self.params.lpf_res
        }
    }
    fn filter_drive(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_filter_drive
        } else {
            &self.params.filter_drive
        }
    }
    fn filter_env_amount(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_filter_env_amount
        } else {
            &self.params.filter_env_amount
        }
    }
    fn filter_kbd_track(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_filter_kbd_track
        } else {
            &self.params.filter_kbd_track
        }
    }
    fn fenv_il(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_fenv_il
        } else {
            &self.params.fenv_il
        }
    }
    fn fenv_al(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_fenv_al
        } else {
            &self.params.fenv_al
        }
    }
    fn fenv_a(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_fenv_a
        } else {
            &self.params.fenv_a
        }
    }
    fn fenv_d(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_fenv_d
        } else {
            &self.params.fenv_d
        }
    }
    fn fenv_s(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_fenv_s
        } else {
            &self.params.fenv_s
        }
    }
    fn fenv_r(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_fenv_r
        } else {
            &self.params.fenv_r
        }
    }
    fn aenv_a(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_aenv_a
        } else {
            &self.params.aenv_a
        }
    }
    fn aenv_d(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_aenv_d
        } else {
            &self.params.aenv_d
        }
    }
    fn aenv_s(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_aenv_s
        } else {
            &self.params.aenv_s
        }
    }
    fn aenv_r(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_aenv_r
        } else {
            &self.params.aenv_r
        }
    }
    fn velocity_sens(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_velocity_sens
        } else {
            &self.params.velocity_sens
        }
    }
    fn at_cutoff(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_at_cutoff
        } else {
            &self.params.at_cutoff
        }
    }
    fn at_vca(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_at_vca
        } else {
            &self.params.at_vca
        }
    }
    fn at_vibrato(&self) -> &'a FloatParam {
        if self.second {
            &self.params.l2_at_vibrato
        } else {
            &self.params.at_vibrato
        }
    }
}

fn log_knob(
    ui: &mut Ui,
    cx: f32,
    cy: f32,
    size: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: f32,
    min: f32,
    max: f32,
    default: f32,
    accent_color: Accent,
    on_change: &mut dyn FnMut(f32),
) -> Response {
    let current = log_norm(value, min, max);
    let default = log_norm(default, min, max);
    let rect = knob_rect(cx, cy, size);
    at_clip(ui, rect, rect.expand(10.0), |ui| {
        Knob::new(id, &|| current, &mut |norm| {
            on_change(log_value(norm, min, max));
        })
        .range(0.0, 1.0)
        .default_value(default)
        .text(false)
        .size(size)
        .accent(accent_color)
        .show(ui)
    })
}

fn linear_knob(
    ui: &mut Ui,
    cx: f32,
    cy: f32,
    size: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: f32,
    min: f32,
    max: f32,
    default: f32,
    accent_color: Accent,
    on_change: &mut dyn FnMut(f32),
) -> Response {
    let rect = knob_rect(cx, cy, size);
    at_clip(ui, rect, rect.expand(10.0), |ui| {
        Knob::new(id, &|| value, on_change)
            .range(min, max)
            .default_value(default)
            .text(false)
            .size(size)
            .accent(accent_color)
            .show(ui)
    })
}

fn knob_rect(cx: f32, cy: f32, size: f32) -> Rect {
    let width = (size + 8.0).max(46.0);
    let height = size + 8.0;
    Rect::from_min_size(
        pos2(cx - width * 0.5, cy - 4.0 - size * 0.5),
        vec2(width, height),
    )
}

fn neon_slider(
    ui: &mut Ui,
    x: f32,
    track_center_y: f32,
    width: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: f32,
    min: f32,
    max: f32,
    default: f32,
    accent_color: Accent,
    on_change: &mut dyn FnMut(f32),
) -> Response {
    let rect = Rect::from_min_size(pos2(x, track_center_y - 12.5), vec2(width, 20.0));
    at_clip(ui, rect, rect.expand(10.0), |ui| {
        NeonSlider::new(id, &|| value, on_change)
            .range(min, max)
            .default_value(default)
            .width(width)
            .text(false)
            .accent(accent_color)
            .show(ui)
    })
}

// ---------------------------------------------------------------------------
// Small custom controls (header chips, VCO power, wheel, arrows)
// ---------------------------------------------------------------------------

fn chip_button(
    ui: &mut Ui,
    rect: Rect,
    text_value: &str,
    selected: bool,
    enabled: bool,
    accent_color: Accent,
    font_size: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, Id::unique(id), sense);
    let hover = if enabled {
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12)
    } else {
        0.0
    };
    let pressed = enabled && response.is_pointer_button_down_on();

    let (fill, border, color) = if !enabled {
        (
            palette::PANEL,
            theme::with_alpha(palette::LINE, 120),
            theme::with_alpha(palette::MUTED, 120),
        )
    } else if pressed {
        (
            theme::with_alpha(accent_color.dark, 220),
            accent_color.base,
            accent_color.light,
        )
    } else if selected {
        (
            theme::with_alpha(accent_color.dark, 155),
            accent_color.base,
            accent_color.light,
        )
    } else if hover > 0.01 {
        (
            palette::PANEL_HOVER,
            theme::with_alpha(accent_color.base, 150),
            palette::TEXT_BRIGHT,
        )
    } else {
        (palette::WELL, palette::LINE, palette::MUTED)
    };

    if ui.is_rect_visible(rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(6.0)));
        if enabled && (selected || hover > 0.01) {
            paint::glow_round_rect(
                &painter,
                rect,
                radius::CONTROL,
                accent_color.base,
                if selected { 30 } else { (22.0 * hover) as u8 },
                2,
            );
        }
        painter.rect_filled(rect, radius::CONTROL, fill);
        painter.rect_stroke(
            rect,
            radius::CONTROL,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        if selected {
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(rect.left() + 3.0, rect.top()),
                    vec2((rect.width() - 6.0).max(2.0), 2.0),
                ),
                radius::PILL,
                accent_color.base,
            );
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text_value,
            theme::font_ui_semibold(font_size),
            color,
        );
        if response.has_focus() {
            paint::focus_ring(&painter, rect, radius::CONTROL);
        }
    }

    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text_value));
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn led_toggle(
    ui: &mut Ui,
    rect: Rect,
    on: bool,
    accent_color: Accent,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let response = ui.interact(rect, Id::unique(id), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let dot = if on {
        accent_color.base
    } else {
        palette::LINE_BRIGHT
    };
    if ui.is_rect_visible(rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(4.0)));
        if on {
            paint::glow_circle(
                &painter,
                pos2(rect.left() + 5.0, rect.center().y),
                2.4,
                dot,
                90,
                2,
            );
        }
        painter.circle_filled(pos2(rect.left() + 5.0, rect.center().y), 2.4, dot);
        painter.text(
            pos2(rect.left() + 12.0, rect.center().y),
            Align2::LEFT_CENTER,
            if on { "ON" } else { "OFF" },
            theme::font_data(6.5),
            if on {
                accent_color.light
            } else if hover > 0.5 {
                palette::TEXT_BRIGHT
            } else {
                palette::MUTED
            },
        );
        if response.has_focus() {
            paint::focus_ring(&painter, rect, radius::CONTROL);
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

fn mini_toggle(
    ui: &mut Ui,
    rect: Rect,
    text_value: &str,
    active: bool,
    dot: Option<Color32>,
    accent_color: Accent,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Response {
    let response = ui.interact(rect, Id::unique(id), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let color = if active {
        accent_color.light
    } else if hover > 0.5 {
        palette::TEXT_BRIGHT
    } else {
        palette::MUTED
    };
    if ui.is_rect_visible(rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(4.0)));
        if hover > 0.01 {
            painter.rect_filled(
                rect,
                radius::WELL,
                theme::with_alpha(palette::PANEL_HOVER, 160),
            );
        }
        if let Some(dot) = dot {
            painter.circle_filled(pos2(rect.left() + 4.0, rect.center().y), 2.0, dot);
        }
        painter.text(
            pos2(
                rect.left() + if dot.is_some() { 10.0 } else { 0.0 },
                rect.center().y,
            ),
            Align2::LEFT_CENTER,
            text_value,
            theme::font_ui_semibold(6.8),
            color,
        );
        if response.has_focus() {
            paint::focus_ring(&painter, rect, radius::WELL);
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn preset_arrow(
    ui: &mut Ui,
    rect: Rect,
    left: bool,
    enabled: bool,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, Id::unique(id), sense);
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    if ui.is_rect_visible(rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(4.0)));
        let color = if !enabled {
            palette::DIM
        } else if hover > 0.5 {
            palette::CYAN_LIGHT
        } else {
            palette::MUTED
        };
        let cx = rect.center().x + if left { 2.0 } else { -2.0 };
        let sign = if left { -1.0 } else { 1.0 };
        painter.line_segment(
            [
                pos2(cx - 3.0 * sign, rect.center().y - 5.0),
                pos2(cx + 3.0 * sign, rect.center().y),
            ],
            Stroke::new(1.5, color),
        );
        painter.line_segment(
            [
                pos2(cx + 3.0 * sign, rect.center().y),
                pos2(cx - 3.0 * sign, rect.center().y + 5.0),
            ],
            Stroke::new(1.5, color),
        );
        if response.has_focus() {
            paint::focus_ring(&painter, rect, radius::CONTROL);
        }
    }
    response.clicked()
}

fn status_tag(ui: &mut Ui, rect: Rect, text_value: &str, accent_color: Accent) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, radius::PILL, theme::with_alpha(accent_color.dark, 90));
    painter.rect_stroke(
        rect,
        radius::PILL,
        Stroke::new(1.0, theme::with_alpha(accent_color.base, 170)),
        StrokeKind::Inside,
    );
    painter.circle_filled(
        pos2(rect.left() + 10.0, rect.center().y),
        2.2,
        accent_color.base,
    );
    painter.text(
        pos2(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        text_value,
        theme::font_data(7.0),
        accent_color.light,
    );
}

// ---------------------------------------------------------------------------
// Bespoke displays
// ---------------------------------------------------------------------------

fn waveform_sample(wave: i32, phase: f32, pulse_width: f32) -> f32 {
    match wave {
        1 => {
            if phase.fract() < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        2 => {
            if phase.fract() < pulse_width.clamp(0.05, 0.95) {
                1.0
            } else {
                -1.0
            }
        }
        3 => {
            let p = phase.fract();
            4.0 * (p - 0.5).abs() - 1.0
        }
        _ => 2.0 * phase.fract() - 1.0,
    }
}

fn draw_scope(ui: &Ui, _c: Canvas, rect: Rect, wave: i32, pulse_width: f32, accent_color: Color32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::WELL, palette::WELL);
    painter.rect_stroke(
        rect,
        radius::WELL,
        Stroke::new(1.0, theme::with_alpha(palette::LINE, 170)),
        StrokeKind::Inside,
    );
    let mut points = Vec::with_capacity(65);
    for index in 0..=64 {
        let t = index as f32 / 64.0;
        let sample = waveform_sample(wave, t * 2.5, pulse_width);
        points.push(pos2(
            rect.left() + 3.0 + (rect.width() - 6.0) * t,
            rect.center().y - sample * rect.height() * 0.34,
        ));
    }
    painter.add(Shape::line(
        points.clone(),
        Stroke::new(2.6, theme::with_alpha(accent_color, 55)),
    ));
    painter.add(Shape::line(
        points,
        Stroke::new(1.1, theme::with_alpha(accent_color, 220)),
    ));
}

fn draw_filter_response(
    ui: &Ui,
    _c: Canvas,
    rect: Rect,
    cutoff_norm: f32,
    resonance: f32,
    highpass: bool,
    accent_color: Color32,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::WELL, palette::WELL);
    painter.rect_stroke(
        rect,
        radius::WELL,
        Stroke::new(1.0, theme::with_alpha(palette::LINE, 170)),
        StrokeKind::Inside,
    );

    for index in 1..4 {
        let x = rect.left() + rect.width() * index as f32 / 4.0;
        painter.line_segment(
            [pos2(x, rect.top() + 3.0), pos2(x, rect.bottom() - 3.0)],
            Stroke::new(0.8, theme::with_alpha(palette::LINE_BRIGHT, 45)),
        );
    }
    for index in 1..3 {
        let y = rect.top() + rect.height() * index as f32 / 3.0;
        painter.line_segment(
            [pos2(rect.left() + 3.0, y), pos2(rect.right() - 3.0, y)],
            Stroke::new(0.8, theme::with_alpha(palette::LINE_BRIGHT, 45)),
        );
    }

    let edge = cutoff_norm.clamp(0.02, 0.98);
    let mut points = Vec::with_capacity(72);
    for index in 0..72 {
        let t = index as f32 / 71.0;
        let slope = if highpass {
            1.0 / (1.0 + (-(t - edge) * 30.0).exp())
        } else {
            1.0 / (1.0 + ((t - edge) * 30.0).exp())
        };
        let peak = resonance * (-((t - edge) * 15.0).powi(2)).exp() * 0.28;
        let value = (0.06 + 0.9 * slope + peak).clamp(0.0, 1.05);
        points.push(pos2(
            rect.left() + 4.0 + (rect.width() - 8.0) * t,
            rect.bottom() - 5.0 - (rect.height() - 10.0) * value,
        ));
    }

    let mut mesh = Mesh::default();
    for (index, point) in points.iter().enumerate() {
        mesh.colored_vertex(*point, theme::with_alpha(accent_color, 58));
        mesh.colored_vertex(
            pos2(point.x, rect.bottom() - 1.0),
            theme::with_alpha(accent_color, 0),
        );
        if index > 0 {
            let base = (index as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(mesh);

    painter.add(Shape::line(
        points.clone(),
        Stroke::new(2.8, theme::with_alpha(accent_color, 55)),
    ));
    painter.add(Shape::line(
        points,
        Stroke::new(1.3, theme::with_alpha(accent_color, 225)),
    ));

    let marker_x = rect.left() + 4.0 + (rect.width() - 8.0) * edge;
    for y in (rect.top() as i32 + 4..rect.bottom() as i32 - 4).step_by(6) {
        painter.line_segment(
            [pos2(marker_x, y as f32), pos2(marker_x, (y + 3) as f32)],
            Stroke::new(0.9, theme::with_alpha(accent_color, 80)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_envelope(
    ui: &Ui,
    rect: Rect,
    il: f32,
    al: f32,
    attack_ms: f32,
    decay_ms: f32,
    sustain: f32,
    release_ms: f32,
    accent_color: Color32,
    filter: bool,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::WELL, palette::WELL);
    painter.rect_stroke(
        rect,
        radius::WELL,
        Stroke::new(1.0, theme::with_alpha(palette::LINE, 170)),
        StrokeKind::Inside,
    );
    for index in 1..4 {
        let x = rect.left() + rect.width() * index as f32 / 4.0;
        painter.line_segment(
            [pos2(x, rect.top() + 3.0), pos2(x, rect.bottom() - 3.0)],
            Stroke::new(0.8, theme::with_alpha(palette::LINE_BRIGHT, 42)),
        );
    }
    for index in 1..3 {
        let y = rect.top() + rect.height() * index as f32 / 3.0;
        painter.line_segment(
            [pos2(rect.left() + 3.0, y), pos2(rect.right() - 3.0, y)],
            Stroke::new(0.8, theme::with_alpha(palette::LINE_BRIGHT, 42)),
        );
    }

    let total = (attack_ms / 5_000.0) + (decay_ms / 8_000.0) + (release_ms / 8_000.0) + 0.35;
    let attack_w = (attack_ms / 5_000.0) / total.max(0.2) * 0.62;
    let decay_w = (decay_ms / 8_000.0) / total.max(0.2) * 0.62;
    let release_w = (release_ms / 8_000.0) / total.max(0.2) * 0.62;
    let x0 = rect.left() + rect.width() * 0.06;
    let x1 = x0 + rect.width() * attack_w.max(0.06);
    let x2 = x1 + rect.width() * decay_w.max(0.06);
    let x3 = x2 + rect.width() * 0.16;
    let x4 = (x3 + rect.width() * release_w.max(0.08)).min(rect.right() - 5.0);
    let y_min = rect.top() + 6.0;
    let y_max = rect.bottom() - 6.0;
    let map = |value: f32| y_max - (y_max - y_min) * value.clamp(0.0, 1.0);

    let start = if filter { il.clamp(0.0, 1.0) } else { 0.0 };
    let peak = if filter { al.clamp(0.0, 1.0) } else { 1.0 };
    let sustain_y = sustain.clamp(0.0, 1.0);
    let points = vec![
        pos2(x0, map(start)),
        pos2(x1, map(peak)),
        pos2(x2, map(sustain_y)),
        pos2(x3, map(sustain_y)),
        pos2(x4, map(0.0)),
    ];

    if filter {
        painter.line_segment(
            [pos2(x1, y_min), pos2(x1, y_max)],
            Stroke::new(0.9, theme::with_alpha(palette::LINE_BRIGHT, 100)),
        );
    }
    painter.add(Shape::line(
        points.clone(),
        Stroke::new(2.6, theme::with_alpha(accent_color, 55)),
    ));
    painter.add(Shape::line(
        points.clone(),
        Stroke::new(1.3, theme::with_alpha(accent_color, 225)),
    ));
    for point in points {
        painter.circle_filled(point, 2.2, theme::with_alpha(accent_color, 230));
        painter.circle_filled(point, 0.9, palette::TEXT_BRIGHT);
    }
}

// ---------------------------------------------------------------------------
// Draw
// ---------------------------------------------------------------------------

impl NoctyraApp {
    fn draw(&mut self, ui: &mut Ui, setter: &ParamSetter) {
        ui.ctx().request_repaint_after(Duration::from_millis(33));

        let compact = {
            let screen = ui.ctx().input(|input| input.viewport_rect().size());
            screen.x < 1_000.0 || screen.y < 620.0
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette::BG))
            .show(ui, |ui| {
                let viewport = ui.max_rect();
                let transform = canvas_transform(viewport);
                let layer_id = canvas_layer_id();

                // Both graphics and hit-testing use this layer transform. This is
                // purely local to egui: it never asks baseview/the host to resize.
                ui.ctx().set_transform_layer(layer_id, transform);

                let canvas_rect = Rect::from_min_size(Pos2::ZERO, vec2(DESIGN_W, DESIGN_H));
                let c = Canvas { origin: Pos2::ZERO };

                ui.scope_builder(
                    UiBuilder::new()
                        .layer_id(layer_id)
                        .max_rect(canvas_rect)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.set_clip_rect(canvas_rect);
                        ui.painter()
                            .rect_filled(canvas_rect, CornerRadius::ZERO, palette::BG);

                        self.scene(ui, c, compact);
                        self.header(ui, c, setter);
                        self.vco_card(ui, c, setter, 0, palette::CYAN);
                        self.vco_card(ui, c, setter, 1, palette::MAGENTA);
                        self.mixer_card(ui, c, setter);
                        self.filter_card(ui, c, setter, true);
                        self.filter_card(ui, c, setter, false);
                        self.env_card(ui, c, setter, true);
                        self.env_card(ui, c, setter, false);
                        self.fx_card(ui, c, setter);
                        self.brilliance_card(ui, c, setter);
                        self.master_card(ui, c, setter);
                        self.ribbon_strip(ui, c, setter);
                        self.aftertouch_strip(ui, c);
                        self.keyboard_strip(ui, c);

                        // Popovers live in the same transformed layer so their
                        // graphics and hit-testing follow the canvas scale.
                        self.preset_browser(ui, c, setter);
                        self.popover_overlay(ui, c, setter);
                    },
                );
            });
    }

    fn scene(&self, ui: &mut Ui, c: Canvas, compact: bool) {
        let center = c.rect(336.0, 72.0, 484.0, 476.0);
        let painter = ui
            .painter()
            .with_clip_rect(center.intersect(ui.clip_rect()));
        paint::vertical_gradient(
            &painter,
            center,
            &[
                (0.0, palette::BG_CENTER),
                (0.62, palette::BG_CENTER),
                (1.0, palette::BG),
            ],
        );

        if !compact {
            let scene = c.rect(336.0, 72.0, 484.0, 346.0);
            let scene_painter =
                painter.with_clip_rect(scene.intersect(center).intersect(painter.clip_rect()));
            SynthwaveBackdrop::new()
                .intensity(0.95)
                .paint(&scene_painter, scene);
        }

        // Side washes keep the left and right columns tied to the scene.
        for x in [48.0, 1_052.0] {
            painter.rect_filled(
                c.rect(x - 140.0, 300.0, 280.0, 120.0),
                CornerRadius::same(60),
                theme::with_alpha(palette::VIOLET, 14),
            );
        }
    }

    fn header(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        let rect = c.rect(0.0, 0.0, DESIGN_W, 72.0);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        paint::vertical_gradient(
            &painter,
            rect,
            &[
                (0.0, theme::with_alpha(palette::PANEL_TOP, 248)),
                (1.0, theme::with_alpha(palette::PANEL_BOTTOM, 248)),
            ],
        );
        paint::horizontal_gradient(
            &painter,
            Rect::from_min_size(
                pos2(rect.left(), rect.bottom() - 1.0),
                vec2(rect.width(), 1.0),
            ),
            &[
                (0.0, Color32::TRANSPARENT),
                (0.18, theme::with_alpha(palette::CYAN, 120)),
                (0.5, theme::with_alpha(palette::MAGENTA, 130)),
                (0.82, theme::with_alpha(palette::PINK, 110)),
                (1.0, Color32::TRANSPARENT),
            ],
        );

        // Logo: an original arc + star, not a brand copy.
        let logo_center = c.pos(33.0, 32.0);
        let mut arc = Vec::with_capacity(25);
        for index in 0..=24 {
            let t = index as f32 / 24.0;
            let angle = (-2.35 + 3.1 * t).to_radians();
            arc.push(logo_center + vec2(angle.cos(), angle.sin()) * 13.5);
        }
        painter.add(Shape::line(
            arc,
            Stroke::new(1.8, theme::with_alpha(palette::CYAN_LIGHT, 220)),
        ));
        painter.circle_filled(logo_center + vec2(4.0, -11.0), 2.0, palette::AMBER);
        mono(ui, c, 54.0, 30.0, "KLYNTONE //", 7.0, palette::MUTED);
        text(
            ui,
            c,
            54.0,
            54.0,
            Align2::LEFT_CENTER,
            "NOCTYRA",
            theme::font_wordmark(22.0),
            theme::with_alpha(palette::CYAN, 90),
        );
        text(
            ui,
            c,
            54.0,
            53.0,
            Align2::LEFT_CENTER,
            "NOCTYRA",
            theme::font_wordmark(22.0),
            palette::TEXT_BRIGHT,
        );

        // Arpeggiator status chip: power target + status/open target.
        let arp_on = self.params.arp_on.value();
        let arp_text = arp_status_text(
            arp_on,
            self.params.arp_rate.value(),
            self.params.arp_mode.value(),
        );
        let (arp_toggle, arp_open) = status_chip(
            ui,
            c.rect(176.0, 26.0, 112.0, 21.0),
            arp_on,
            &arp_text,
            accent::MAGENTA,
            "arp-chip",
            "ARP bypass",
            "Open arpeggiator",
        );
        if arp_toggle {
            set_bool(setter, &self.params.arp_on, !arp_on);
        }
        if arp_open {
            self.preset_browser_open = false;
            self.popover = Some(Popover::Arp);
        }

        // Reverb status chip: power target + status/open target.
        let reverb_on = self.params.reverb_on.value();
        let reverb_text = reverb_status_text(
            reverb_on,
            self.params.reverb_mode.value(),
            self.params.reverb_mix.value(),
        );
        let (reverb_toggle, reverb_open) = status_chip(
            ui,
            c.rect(176.0, 49.0, 112.0, 20.0),
            reverb_on,
            &reverb_text,
            accent::CYAN,
            "reverb-chip",
            "Reverb bypass",
            "Open reverb 80s",
        );
        if reverb_toggle {
            set_bool(setter, &self.params.reverb_on, !reverb_on);
        }
        if reverb_open {
            self.preset_browser_open = false;
            self.popover = Some(Popover::Reverb);
        }

        // Preset well.
        let preset_rect = c.rect(296.0, 14.0, 394.0, 44.0);
        let preset_painter = ui
            .painter()
            .with_clip_rect(preset_rect.intersect(ui.clip_rect()));
        preset_painter.rect_filled(preset_rect, radius::CONTROL, palette::WELL);
        preset_painter.rect_stroke(
            preset_rect,
            radius::CONTROL,
            Stroke::new(1.0, palette::LINE),
            StrokeKind::Inside,
        );
        paint::top_sheen(&preset_painter, preset_rect, radius::CONTROL, 1.0, 10);
        let total = presets::presets().len().max(1);
        let current = self.preset_index.min(total - 1);
        mono(
            ui,
            c,
            330.0,
            28.0,
            format!("PRESET {:02} / {:02}", current + 1, total),
            6.8,
            palette::MUTED,
        );
        let name_rect = c.rect(326.0, 37.0, 244.0, 19.0);
        let name_response = ui.interact(name_rect, Id::unique("preset-name"), Sense::click());
        text(
            ui,
            c,
            330.0,
            47.0,
            Align2::LEFT_CENTER,
            self.preset_name(),
            theme::font_ui_medium(14.0),
            if name_response.hovered() {
                palette::CYAN_LIGHT
            } else {
                palette::TEXT_BRIGHT
            },
        );
        if name_response.hovered() {
            ui.painter().line_segment(
                [
                    c.pos(330.0, 58.0),
                    c.pos(330.0 + name_response.rect.width().min(244.0), 58.0),
                ],
                Stroke::new(1.0, theme::with_alpha(palette::CYAN, 120)),
            );
        }
        if name_response
            .on_hover_text("Open the preset browser")
            .clicked()
        {
            self.open_preset_browser(None);
        }

        let navigate = presets::presets().len() > 1;
        if preset_arrow(
            ui,
            c.rect(302.0, 22.0, 20.0, 28.0),
            true,
            navigate,
            "preset-prev",
        ) && navigate
        {
            self.prev_preset(setter);
        }
        if preset_arrow(
            ui,
            c.rect(664.0, 22.0, 20.0, 28.0),
            false,
            navigate,
            "preset-next",
        ) && navigate
        {
            self.next_preset(setter);
        }
        let category_rect = c.rect(580.0, 27.0, 64.0, 19.0);
        let category = self.preset_category().to_uppercase();
        if chip_button(
            ui,
            category_rect,
            &category,
            true,
            true,
            accent::MAGENTA,
            6.8,
            "preset-category",
        )
        .on_hover_text("Open the preset browser for this category")
        .clicked()
        {
            let filter = presets::categories()
                .iter()
                .position(|known| known.eq_ignore_ascii_case(self.preset_category()));
            self.open_preset_browser(filter);
        }

        // Voices.
        mono(ui, c, 718.0, 29.0, "VOICES", 6.8, palette::MUTED);
        let shared = self.shared.clone();
        at(ui, c.rect(720.0, 40.0, 108.0, 14.0), |ui| {
            VoiceLeds::new(&|index| shared.voice_note(index).is_some(), &|index| {
                shared.voice_pressure(index)
            })
            .diameter(6.4)
            .gap(14.0)
            .show(ui);
        });
        mono(
            ui,
            c,
            718.0,
            62.0,
            format!(
                "{:02} / 08",
                self.shared.active_voices.load(Ordering::Relaxed)
            ),
            5.6,
            palette::MUTED,
        );

        // CPU.
        mono(ui, c, 852.0, 29.0, "CPU", 6.8, palette::MUTED);
        let cpu = self.shared.cpu().clamp(0.0, 100.0);
        mono(
            ui,
            c,
            852.0,
            49.0,
            format!("{cpu:.0}%"),
            12.0,
            palette::TEXT_BRIGHT,
        );
        for index in 0..4 {
            let height = 4.0 + index as f32 * 2.0;
            let lit = cpu * 0.04 > index as f32;
            ui.painter().rect_filled(
                c.rect(898.0 + index as f32 * 6.0, 52.0 - height, 3.0, height),
                CornerRadius::same(1),
                if lit {
                    palette::CYAN
                } else {
                    theme::with_alpha(palette::LINE, 200)
                },
            );
        }

        status_tag(
            ui,
            c.rect(920.0, 25.0, 82.0, 22.0),
            "AT · MPE",
            accent::AMBER,
        );

        // Layer selector. The label opens the layer/global popover.
        let mode = self.params.layer_mode.value().clamp(0, 2) as usize;
        let layer_label = c.rect(1016.0, 12.0, 62.0, 16.0);
        let layer_response = ui.interact(layer_label, Id::unique("layer-label"), Sense::click());
        let layer_name = match mode {
            1 => "LAYER II",
            2 => "LAYER SPLIT",
            _ => "LAYER I",
        };
        label(
            ui,
            c,
            1030.0,
            20.0,
            layer_name,
            6.0,
            if layer_response.hovered() {
                palette::TEXT_BRIGHT
            } else if mode == 1 {
                palette::MAGENTA_LIGHT
            } else {
                palette::MUTED
            },
        );
        if layer_response.clicked() {
            self.preset_browser_open = false;
            self.popover = Some(Popover::Layer);
        }
        let mut next_mode = mode;
        at(ui, c.rect(1002.0, 30.0, 80.0, 24.0), |ui| {
            Segmented::new("layer-mode", &["I", "II", "S"], &|| mode, &mut |index| {
                next_mode = index
            })
            .width(80.0)
            .height(24.0)
            .accent(accent::CYAN)
            .show(ui);
        });
        if next_mode != mode {
            set_i32(setter, &self.params.layer_mode, next_mode as i32);
        }
    }

    fn vco_card(
        &mut self,
        ui: &mut Ui,
        c: Canvas,
        setter: &ParamSetter,
        index: usize,
        accent_color: Color32,
    ) {
        let y = if index == 0 { 84.0 } else { 252.0 };
        let title = if index == 0 { "VCO A" } else { "VCO B" };
        let rect = c.rect(16.0, y, 304.0, 160.0);
        let accent_bundle = if index == 0 {
            accent::CYAN
        } else {
            accent::MAGENTA
        };
        let p = self.layer();
        let (wave, on, tune, fine, pw) = if index == 0 {
            (
                p.vco_a_wave(),
                p.vco_a_on(),
                p.vco_a_tune(),
                p.vco_a_fine(),
                p.vco_a_pw(),
            )
        } else {
            (
                p.vco_b_wave(),
                p.vco_b_on(),
                p.vco_b_tune(),
                p.vco_b_fine(),
                p.vco_b_pw(),
            )
        };

        card(
            ui,
            c,
            rect,
            accent_color,
            title,
            if p.second { Some("L II") } else { None },
            true,
            |ui| {
                if led_toggle(
                    ui,
                    c.rect(278.0, y + 10.0, 34.0, 14.0),
                    on.value(),
                    accent_bundle,
                    ("vco-on", index),
                ) {
                    set_bool(setter, on, !on.value());
                }

                draw_scope(
                    ui,
                    c,
                    c.rect(204.0, y + 6.0, 70.0, 22.0),
                    wave.value(),
                    pw.value(),
                    accent_color,
                );

                for (wave_index, name) in WAVE_NAMES.iter().enumerate() {
                    let button_rect = c.rect(32.0 + wave_index as f32 * 70.0, y + 36.0, 62.0, 24.0);
                    at_clip(ui, button_rect, button_rect.expand(5.0), |ui| {
                        if NeonButton::new(("vco-wave", index, wave_index), name)
                            .selected(wave.value() == wave_index as i32)
                            .accent(accent_bundle)
                            .size(vec2(62.0, 24.0))
                            .show(ui)
                            .on_hover_text(match wave_index {
                                0 => "Sawtooth",
                                1 => "Square",
                                2 => "Pulse with PWM",
                                _ => "Triangle",
                            })
                            .clicked()
                        {
                            set_i32(setter, wave, wave_index as i32);
                        }
                    });
                }

                let knobs: [(&str, &FloatParam, f32, f32, f32); 3] = if index == 0 {
                    [
                        ("TUNE", tune, -24.0, 24.0, 0.0),
                        ("FINE", fine, -100.0, 100.0, 0.0),
                        ("PWM", pw, 0.05, 0.95, 0.5),
                    ]
                } else {
                    [
                        ("TUNE", tune, -24.0, 24.0, 0.0),
                        ("FINE", fine, -100.0, 100.0, 7.0),
                        ("PWM", pw, 0.05, 0.95, 0.5),
                    ]
                };
                for (knob_index, (name, param, min, max, default)) in knobs.iter().enumerate() {
                    let cx = 88.0 + knob_index as f32 * 80.0;
                    let cy = y + 114.0;
                    let current = param.value();
                    linear_knob(
                        ui,
                        cx,
                        cy,
                        40.0,
                        ("vco-knob", index, knob_index),
                        current,
                        *min,
                        *max,
                        *default,
                        accent_bundle,
                        &mut |value| set_f32(setter, param, value),
                    );
                    centered(ui, c, cx, y + 86.0, *name, 6.2, palette::MUTED);
                    let readout = match *name {
                        "PWM" => fmt_pct(current),
                        "FINE" => fmt_cents(current),
                        _ => fmt_semis(current),
                    };
                    centered(ui, c, cx, y + 150.0, readout, 7.4, palette::TEXT_BRIGHT);
                }
            },
        );
    }

    fn mixer_card(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        let rect = c.rect(16.0, 420.0, 304.0, 120.0);
        let p = self.layer();
        card(
            ui,
            c,
            rect,
            palette::MAGENTA,
            "MIXER",
            Some(if p.second {
                "RING A×B · L II"
            } else {
                "RING A×B"
            }),
            true,
            |ui| {
                let rows: [(&str, &FloatParam, usize); 5] = [
                    ("VCO A", p.vco_a_level(), 0),
                    ("VCO B", p.vco_b_level(), 1),
                    ("SUB -1", p.sub_level(), 2),
                    ("NOISE", p.noise_level(), 3),
                    ("RING", p.ring_level(), 4),
                ];
                for (index, (name, param, _)) in rows.iter().enumerate() {
                    let row_y = 458.0 + index as f32 * 18.0;
                    let muted = (*name == "RING" && param.value() <= 0.001)
                        || (*name == "NOISE" && param.value() <= 0.001);
                    let label_color = if muted { palette::DIM } else { palette::MUTED };

                    if *name == "SUB -1" || *name == "NOISE" {
                        let text_value = if *name == "SUB -1" {
                            if p.sub_octave().value() == 1 {
                                "SUB -1"
                            } else {
                                "SUB -2"
                            }
                        } else {
                            "NOISE"
                        };
                        let response = mini_toggle(
                            ui,
                            c.rect(32.0, row_y - 7.0, 52.0, 14.0),
                            text_value,
                            param.value() > 0.001,
                            (*name == "NOISE").then(|| {
                                if p.noise_pink().value() {
                                    palette::PINK
                                } else {
                                    palette::TEXT_BRIGHT
                                }
                            }),
                            accent::MAGENTA,
                            ("mixer-toggle", index),
                        );
                        if *name == "SUB -1" && response.clicked() {
                            set_i32(
                                setter,
                                p.sub_octave(),
                                if p.sub_octave().value() == 1 { 2 } else { 1 },
                            );
                        }
                        if *name == "NOISE" {
                            response
                                .clone()
                                .on_hover_text("White noise · right-click for pink noise");
                            if response.secondary_clicked() {
                                set_bool(setter, p.noise_pink(), !p.noise_pink().value());
                            }
                        }
                    } else {
                        label(ui, c, 32.0, row_y, *name, 6.6, label_color);
                    }

                    let current = param.value();
                    neon_slider(
                        ui,
                        86.0,
                        row_y,
                        158.0,
                        ("mixer", index),
                        current,
                        0.0,
                        1.0,
                        0.0,
                        accent::MAGENTA,
                        &mut |value| set_f32(setter, param, value),
                    );
                    mono_right(
                        ui,
                        c,
                        304.0,
                        row_y,
                        fmt_pct(current),
                        7.0,
                        if muted {
                            palette::DIM
                        } else {
                            palette::TEXT_BRIGHT
                        },
                    );
                }
            },
        );
    }

    fn filter_card(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter, hpf: bool) {
        let x = if hpf { 344.0 } else { 588.0 };
        let p = self.layer();
        let (title, cutoff, res, min, max, default_cutoff) = if hpf {
            ("HPF", p.hpf_cutoff(), p.hpf_res(), 20.0, 2_000.0, 30.0)
        } else {
            ("LPF", p.lpf_cutoff(), p.lpf_res(), 40.0, 18_000.0, 4_000.0)
        };
        let rect = c.rect(x, 80.0, 224.0, 178.0);
        let mut open_filter = false;
        card(ui, c, rect, palette::CYAN, title, None, true, |ui| {
            if hpf {
                if chip_button(
                    ui,
                    c.rect(x + 156.0, 91.0, 54.0, 16.0),
                    "12 dB",
                    false,
                    true,
                    accent::CYAN,
                    6.0,
                    "filter-meta",
                )
                .on_hover_text("Filter drive, envelope amount and key tracking")
                .clicked()
                {
                    open_filter = true;
                }
            } else {
                let slope = self.params.lpf_slope.value();
                let selected = usize::from(slope >= 24);
                let mut next = selected;
                at(ui, c.rect(x + 136.0, 90.0, 72.0, 18.0), |ui| {
                    Segmented::new(
                        "lpf-slope-selector",
                        &["12 dB", "24 dB"],
                        &|| selected,
                        &mut |index| next = index,
                    )
                    .width(72.0)
                    .height(18.0)
                    .accent(accent::CYAN)
                    .show(ui);
                });
                if next != selected {
                    set_i32(
                        setter,
                        &self.params.lpf_slope,
                        if next == 1 { 24 } else { 12 },
                    );
                }
            }

            let cutoff_norm = log_norm(cutoff.value(), min, max);
            draw_filter_response(
                ui,
                c,
                c.rect(x + 16.0, 110.0, 192.0, 64.0),
                cutoff_norm,
                res.value(),
                hpf,
                palette::CYAN,
            );

            let cutoff_current = cutoff.value();
            let res_current = res.value();
            log_knob(
                ui,
                x + 68.0,
                216.0,
                34.0,
                ("filter-cutoff", hpf),
                cutoff_current,
                min,
                max,
                default_cutoff,
                accent::CYAN,
                &mut |value| set_f32(setter, cutoff, value),
            );
            linear_knob(
                ui,
                x + 156.0,
                216.0,
                34.0,
                ("filter-res", hpf),
                res_current,
                0.0,
                1.0,
                if hpf { 0.1 } else { 0.2 },
                accent::CYAN,
                &mut |value| set_f32(setter, res, value),
            );
            centered(ui, c, x + 68.0, 192.0, "CUTOFF", 6.0, palette::MUTED);
            centered(ui, c, x + 156.0, 192.0, "RES", 6.0, palette::MUTED);
            centered(
                ui,
                c,
                x + 68.0,
                246.0,
                fmt_hz(cutoff_current),
                7.0,
                palette::TEXT_BRIGHT,
            );
            centered(
                ui,
                c,
                x + 156.0,
                246.0,
                fmt_pct(res_current),
                7.0,
                palette::TEXT_BRIGHT,
            );
        });
        if open_filter {
            self.preset_browser_open = false;
            self.popover = Some(Popover::Filter);
        }
    }

    fn env_card(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter, filter: bool) {
        let x = if filter { 344.0 } else { 588.0 };
        let (title, meta, card_accent) = if filter {
            ("FILTER ENV", Some("IL / AL"), palette::CYAN)
        } else {
            ("VCA ENV", Some("AMP"), palette::MAGENTA)
        };
        let rect = c.rect(x, 312.0, 224.0, 228.0);
        let p = self.layer();
        card(ui, c, rect, card_accent, title, meta, true, |ui| {
            let (il, al, attack, decay, sustain, release) = if filter {
                (
                    p.fenv_il().value(),
                    p.fenv_al().value(),
                    p.fenv_a().value(),
                    p.fenv_d().value(),
                    p.fenv_s().value(),
                    p.fenv_r().value(),
                )
            } else {
                (
                    0.0,
                    1.0,
                    p.aenv_a().value(),
                    p.aenv_d().value(),
                    p.aenv_s().value(),
                    p.aenv_r().value(),
                )
            };
            draw_envelope(
                ui,
                c.rect(x + 16.0, 340.0, 192.0, if filter { 80.0 } else { 100.0 }),
                il,
                al,
                attack,
                decay,
                sustain,
                release,
                card_accent,
                filter,
            );

            let rows: &[(&str, f32, f32, f32, &str)] = if filter {
                &[
                    ("IL", il, 0.0, 1.0, "fenv_il"),
                    ("AL", al, 0.0, 1.0, "fenv_al"),
                    ("A", attack, 0.0, 5_000.0, "fenv_a"),
                    ("D", decay, 0.0, 8_000.0, "fenv_d"),
                    ("S", sustain, 0.0, 1.0, "fenv_s"),
                    ("R", release, 0.0, 8_000.0, "fenv_r"),
                ]
            } else {
                &[
                    ("A", attack, 0.0, 5_000.0, "aenv_a"),
                    ("D", decay, 0.0, 8_000.0, "aenv_d"),
                    ("S", sustain, 0.0, 1.0, "aenv_s"),
                    ("R", release, 0.0, 8_000.0, "aenv_r"),
                    ("VEL", p.velocity_sens().value(), 0.0, 1.0, "velocity_sens"),
                ]
            };
            let first_row = if filter { 429.0 } else { 451.0 };

            for (index, (name, value, min, max, id)) in rows.iter().enumerate() {
                let row_y = first_row + index as f32 * 18.0;
                let is_velocity = *id == "velocity_sens";
                let row_accent = if is_velocity {
                    accent::AMBER
                } else {
                    if filter {
                        accent::CYAN
                    } else {
                        accent::MAGENTA
                    }
                };
                label(
                    ui,
                    c,
                    x + 16.0,
                    row_y,
                    *name,
                    6.2,
                    if is_velocity {
                        palette::AMBER
                    } else {
                        palette::MUTED
                    },
                );
                let default = match *id {
                    "fenv_il" => 0.0,
                    "fenv_al" => 0.8,
                    "fenv_a" => 800.0,
                    "fenv_d" => 1_200.0,
                    "fenv_s" => 0.35,
                    "fenv_r" => 900.0,
                    "aenv_a" => 20.0,
                    "aenv_d" => 600.0,
                    "aenv_s" => 0.8,
                    "aenv_r" => 500.0,
                    _ => 0.6,
                };
                neon_slider(
                    ui,
                    x + 44.0,
                    row_y,
                    136.0,
                    ("env-slider", filter, index),
                    *value,
                    *min,
                    *max,
                    default,
                    row_accent,
                    &mut |new_value| match *id {
                        "fenv_il" => set_f32(setter, p.fenv_il(), new_value),
                        "fenv_al" => set_f32(setter, p.fenv_al(), new_value),
                        "fenv_a" => set_f32(setter, p.fenv_a(), new_value),
                        "fenv_d" => set_f32(setter, p.fenv_d(), new_value),
                        "fenv_s" => set_f32(setter, p.fenv_s(), new_value),
                        "fenv_r" => set_f32(setter, p.fenv_r(), new_value),
                        "aenv_a" => set_f32(setter, p.aenv_a(), new_value),
                        "aenv_d" => set_f32(setter, p.aenv_d(), new_value),
                        "aenv_s" => set_f32(setter, p.aenv_s(), new_value),
                        "aenv_r" => set_f32(setter, p.aenv_r(), new_value),
                        _ => set_f32(setter, p.velocity_sens(), new_value),
                    },
                );
                let readout = if *name == "A" || *name == "D" || *name == "R" {
                    fmt_ms(*value)
                } else {
                    fmt_pct(*value)
                };
                mono_right(
                    ui,
                    c,
                    x + 208.0,
                    row_y,
                    readout,
                    6.6,
                    if is_velocity {
                        palette::AMBER
                    } else {
                        palette::TEXT_BRIGHT
                    },
                );
            }
        });
    }

    fn fx_card(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        let rect = c.rect(836.0, 80.0, 248.0, 142.0);
        let p = &self.params;
        let mut open_panel = None;
        card(
            ui,
            c,
            rect,
            palette::CYAN,
            "CHORUS / TREMOLO",
            Some("MOD FX"),
            true,
            |ui| {
                ui.painter()
                    .circle_filled(c.pos(852.0, 118.0), 2.0, palette::CYAN);
                label(ui, c, 860.0, 118.0, "CHORUS", 6.0, palette::CYAN);
                ui.painter()
                    .circle_filled(c.pos(966.0, 118.0), 2.0, palette::MAGENTA);
                label(ui, c, 974.0, 118.0, "TREMOLO", 6.0, palette::MAGENTA);

                let knobs: [(&str, &FloatParam, f32, f32, f32, bool, &str); 5] = [
                    ("RATE", &p.chorus_rate, 0.05, 8.0, 0.5, true, "Hz"),
                    ("DEPTH", &p.chorus_depth, 0.0, 1.0, 0.35, false, ""),
                    ("MIX", &p.chorus_mix, 0.0, 1.0, 0.3, false, ""),
                    ("RATE", &p.tremolo_rate, 0.05, 12.0, 4.5, true, "Hz"),
                    ("DEPTH", &p.tremolo_depth, 0.0, 1.0, 0.0, false, ""),
                ];
                let centers = [862.0, 904.0, 946.0, 988.0, 1_030.0];
                for (index, (name, param, min, max, default, is_rate, _unit)) in
                    knobs.iter().enumerate()
                {
                    let accent_bundle = if index < 3 {
                        accent::CYAN
                    } else {
                        accent::MAGENTA
                    };
                    let current = param.value();
                    linear_knob(
                        ui,
                        centers[index],
                        156.0,
                        30.0,
                        ("fx-knob", index),
                        current,
                        *min,
                        *max,
                        *default,
                        accent_bundle,
                        &mut |value| set_f32(setter, param, value),
                    );
                    centered(ui, c, centers[index], 132.0, *name, 5.8, palette::MUTED);
                    let readout = if *is_rate {
                        fmt_rate(current)
                    } else {
                        fmt_pct(current)
                    };
                    centered(
                        ui,
                        c,
                        centers[index],
                        180.0,
                        readout,
                        6.6,
                        palette::TEXT_BRIGHT,
                    );
                }

                paint::horizontal_gradient(
                    ui.painter(),
                    c.rect(852.0, 190.0, 216.0, 1.0),
                    &[
                        (0.0, Color32::TRANSPARENT),
                        (0.5, theme::with_alpha(palette::LINE, 190)),
                        (1.0, Color32::TRANSPARENT),
                    ],
                );
                let unison_label = format!("UNI {}", p.unison_voices.value().clamp(1, 5));
                if chip_button(
                    ui,
                    c.rect(852.0, 197.0, 64.0, 18.0),
                    &unison_label,
                    false,
                    true,
                    accent::MAGENTA,
                    5.8,
                    "open-unison",
                )
                .on_hover_text("Unison voices, detune, spread and phase")
                .clicked()
                {
                    open_panel = Some(Popover::Unison);
                }
                if chip_button(
                    ui,
                    c.rect(924.0, 197.0, 48.0, 18.0),
                    "MOD",
                    false,
                    true,
                    accent::CYAN,
                    5.8,
                    "open-mod",
                )
                .on_hover_text("LFOs, random, slow mod and organic drift")
                .clicked()
                {
                    open_panel = Some(Popover::Mod);
                }
                if chip_button(
                    ui,
                    c.rect(980.0, 197.0, 76.0, 18.0),
                    "DRIVE/EQ",
                    false,
                    true,
                    accent::AMBER,
                    5.8,
                    "open-drive-eq",
                )
                .on_hover_text("Saturation, distortion, EQ and stereo width")
                .clicked()
                {
                    open_panel = Some(Popover::DriveEq);
                }
            },
        );
        if let Some(panel) = open_panel {
            self.preset_browser_open = false;
            self.popover = Some(panel);
        }
    }

    fn brilliance_card(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        let rect = c.rect(836.0, 230.0, 248.0, 70.0);
        card(ui, c, rect, palette::CYAN, "BRILLIANCE", None, true, |ui| {
            let current = self.params.brilliance.value();
            mono_right(
                ui,
                c,
                1_068.0,
                249.0,
                format!("{current:+.1}"),
                9.0,
                palette::TEXT_BRIGHT,
            );
            neon_slider(
                ui,
                846.0,
                267.0,
                228.0,
                "brilliance",
                current,
                -1.0,
                1.0,
                0.0,
                accent::CYAN,
                &mut |value| set_f32(setter, &self.params.brilliance, value),
            );
            mono(ui, c, 852.0, 286.0, "DARK", 5.8, palette::MUTED);
            mono_right(ui, c, 1_068.0, 286.0, "BRIGHT", 5.8, palette::MUTED);
        });
    }

    fn master_card(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        let rect = c.rect(836.0, 308.0, 248.0, 232.0);
        let p = &self.params;
        card(
            ui,
            c,
            rect,
            palette::MAGENTA,
            "MASTER",
            Some("STEREO OUT"),
            true,
            |ui| {
                let gain = p.master_gain.value();
                centered(ui, c, 900.0, 352.0, "GAIN", 6.2, palette::MUTED);
                linear_knob(
                    ui,
                    900.0,
                    398.0,
                    74.0,
                    "master-gain",
                    gain,
                    -60.0,
                    12.0,
                    -6.0,
                    accent::MAGENTA,
                    &mut |value| set_f32(setter, &p.master_gain, value),
                );
                centered(
                    ui,
                    c,
                    900.0,
                    442.0,
                    format!("{gain:+.1}"),
                    15.0,
                    palette::TEXT_BRIGHT,
                );
                centered(ui, c, 900.0, 456.0, "dB", 6.0, palette::MUTED);

                let (peak_l, peak_r) = self.shared.peak();
                let (db_l, db_r) = (linear_to_db(peak_l), linear_to_db(peak_r));
                at(ui, c.rect(994.0, 352.0, 56.0, 130.0), |ui| {
                    StereoMeter::new("master-meter", (db_l, db_r))
                        .height(130.0)
                        .scale(true)
                        .show(ui);
                });
                mono(ui, c, 994.0, 500.0, "PEAK HOLD", 5.6, palette::MUTED);
                mono(
                    ui,
                    c,
                    994.0,
                    512.0,
                    format!("{:.1}", db_l.max(db_r)),
                    7.0,
                    palette::AMBER,
                );

                mono(ui, c, 852.0, 522.0, "POLY 8", 6.0, palette::MUTED);
                let oversample = p.oversample.value().clamp(1, 4);
                let oversample_text = format!("{oversample}x OVS");
                if chip_button(
                    ui,
                    c.rect(920.0, 513.0, 64.0, 17.0),
                    &oversample_text,
                    oversample > 1,
                    true,
                    accent::MAGENTA,
                    5.8,
                    "oversample",
                )
                .on_hover_text("Oversampling: 1× / 2× / 4×")
                .clicked()
                {
                    let next = match oversample {
                        1 => 2,
                        2 => 4,
                        _ => 1,
                    };
                    set_i32(setter, &p.oversample, next);
                }
                mono(
                    ui,
                    c,
                    852.0,
                    534.0,
                    concat!("NOCTYRA v", env!("CARGO_PKG_VERSION")),
                    5.4,
                    theme::with_alpha(palette::MUTED, 170),
                );
            },
        );
    }

    fn ribbon_strip(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        let rect = c.rect(0.0, 548.0, DESIGN_W, 36.0);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        paint::vertical_gradient(
            &painter,
            rect,
            &[
                (0.0, theme::with_alpha(palette::BG_CENTER, 230)),
                (1.0, palette::BG),
            ],
        );
        painter.line_segment(
            [rect.left_top(), rect.right_top()],
            Stroke::new(1.0, theme::with_alpha(palette::LINE, 190)),
        );
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(1.0, theme::with_alpha(palette::LINE, 120)),
        );
        label(ui, c, 20.0, 559.0, "RIBBON", 8.0, palette::TEXT_BRIGHT);
        let glide_rect = c.rect(20.0, 568.0, 104.0, 14.0);
        let glide_response = ui.interact(glide_rect, Id::unique("glide-label"), Sense::click());
        mono(
            ui,
            c,
            20.0,
            574.0,
            "PITCH + GLIDE",
            5.8,
            if glide_response.hovered() {
                palette::CYAN_LIGHT
            } else {
                palette::MUTED
            },
        );
        if glide_response.clicked() {
            self.preset_browser_open = false;
            self.popover = Some(Popover::Glide);
        }

        let current = (self.params.ribbon.value() / 12.0).clamp(-1.0, 1.0);
        let mut next = current;
        at(ui, c.rect(140.0, 550.0, 944.0, 28.0), |ui| {
            Ribbon::new("ribbon", &|| current, &mut |value| next = value)
                .width(944.0)
                .semitones(12.0)
                .accent(accent::CYAN)
                .show(ui)
                .on_hover_text("Drag for pitch · double-click to center");
        });
        if (next - current).abs() > 1.0e-5 {
            set_f32(setter, &self.params.ribbon, next * 12.0);
        }
    }

    fn aftertouch_strip(&mut self, ui: &mut Ui, c: Canvas) {
        let rect = c.rect(0.0, 584.0, DESIGN_W, 26.0);
        ui.painter()
            .with_clip_rect(rect.intersect(ui.clip_rect()))
            .rect_filled(rect, CornerRadius::ZERO, palette::BG);
        label(
            ui,
            c,
            20.0,
            597.0,
            "AFTERTOUCH / VOZ",
            6.4,
            palette::TEXT_BRIGHT,
        );
        let shared = self.shared.clone();
        at(ui, c.rect(156.0, 590.0, 168.0, 14.0), |ui| {
            AftertouchBars::new(&|index| shared.voice_pressure(index))
                .size(14.0)
                .gap(22.0)
                .cycle(true)
                .show(ui);
        });

        let routing_rect = c.rect(356.0, 587.0, 300.0, 20.0);
        let routing_response = ui.interact(routing_rect, Id::unique("at-routing"), Sense::click());
        let active_layer = self.layer();
        mono(
            ui,
            c,
            360.0,
            597.0,
            format!(
                "AT → CUTOFF {:.0} · VCA {:.0} · VIB {:.0}",
                active_layer.at_cutoff().value() * 100.0,
                active_layer.at_vca().value() * 100.0,
                active_layer.at_vibrato().value() * 100.0
            ),
            6.2,
            if routing_response.hovered() {
                palette::AMBER_LIGHT
            } else {
                palette::MUTED
            },
        );
        if routing_response.clicked() {
            self.preset_browser_open = false;
            self.popover = Some(Popover::Aftertouch);
        }

        let (max_pressure, max_index) = (0..8)
            .map(|index| (self.shared.voice_pressure(index), index))
            .fold((0.0_f32, 0_usize), |best, current| {
                if current.0 > best.0 { current } else { best }
            });
        mono_right(
            ui,
            c,
            1_084.0,
            597.0,
            if max_pressure > 0.001 {
                format!("VOICE {} · {max_pressure:.2}", max_index + 1)
            } else {
                "VOICE – · 0.00".to_owned()
            },
            6.6,
            palette::AMBER,
        );
    }

    fn keyboard_strip(&mut self, ui: &mut Ui, c: Canvas) {
        let rect = c.rect(0.0, 610.0, DESIGN_W, 90.0);
        ui.painter()
            .with_clip_rect(rect.intersect(ui.clip_rect()))
            .rect_filled(rect, CornerRadius::ZERO, palette::BG);

        self.wheel(ui, c, c.rect(24.0, 616.0, 44.0, 66.0), true);
        self.wheel(ui, c, c.rect(84.0, 616.0, 44.0, 66.0), false);

        let shared = self.shared.clone();
        let active = move |note: u8| (0..8).any(|index| shared.voice_note(index) == Some(note));
        let shared = self.shared.clone();
        let mut on_event = move |event: NoteEvent| match event {
            NoteEvent::On { note, velocity } => {
                shared.send(UiCommand::NoteOn {
                    note,
                    velocity: (velocity.clamp(0.0, 1.0) * 127.0).round() as u8,
                });
            }
            NoteEvent::Off { note } => {
                shared.send(UiCommand::NoteOff { note });
            }
        };
        at(ui, c.rect(148.0, 612.0, 944.0, 88.0), |ui| {
            let response = PianoKeyboard::new("audition", 48, &active, &mut on_event)
                .width(944.0)
                .height(88.0)
                .show(ui);
            response.on_hover_text("Audition keyboard · C3–B4");
        });
    }

    fn wheel(&mut self, ui: &mut Ui, c: Canvas, rect: Rect, pitch: bool) {
        let response = ui.interact(
            rect,
            Id::unique(if pitch { "pitch-wheel" } else { "mod-wheel" }),
            Sense::click_and_drag(),
        );
        let mut value = if pitch {
            self.pitch_wheel
        } else {
            self.mod_wheel
        };
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            value = (1.0 - (pointer.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        }
        if response.double_clicked() {
            value = if pitch { 0.5 } else { 0.0 };
        }
        if response.has_focus() {
            let fine = ui.input(|input| input.modifiers.shift);
            let step = if fine { 0.01 } else { 0.05 };
            if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) {
                value = (value + step).clamp(0.0, 1.0);
            }
            if ui.input(|input| input.key_pressed(egui::Key::ArrowDown)) {
                value = (value - step).clamp(0.0, 1.0);
            }
        }
        if pitch && !response.dragged() && !response.is_pointer_button_down_on() {
            // The CS-80-style pitch wheel springs back to center on release.
            value += (0.5 - value) * 0.35;
            if (value - 0.5).abs() < 0.002 {
                value = 0.5;
            }
        }

        if pitch {
            if (value - self.pitch_wheel).abs() > 1.0e-5 {
                self.shared.send(UiCommand::PitchBend { value });
            }
            self.pitch_wheel = value;
        } else {
            if (value - self.mod_wheel).abs() > 1.0e-5 {
                self.shared.send(UiCommand::ModWheel { value });
            }
            self.mod_wheel = value;
        }

        if ui.is_rect_visible(rect) {
            let painter = ui
                .painter()
                .with_clip_rect(ui.clip_rect().intersect(rect.expand(6.0)));
            painter.rect_filled(rect, radius::CONTROL, palette::WELL);
            painter.rect_stroke(
                rect,
                radius::CONTROL,
                Stroke::new(1.0, palette::LINE),
                StrokeKind::Inside,
            );
            let handle_y = rect.bottom() - 12.0 - (rect.height() - 24.0) * value;
            let handle = Rect::from_center_size(
                pos2(rect.center().x, handle_y),
                vec2(rect.width() - 8.0, 12.0),
            );
            painter.rect_filled(handle, 4, palette::TEXT_BRIGHT);
            painter.rect_stroke(
                handle,
                4,
                Stroke::new(1.0, theme::with_alpha(palette::INK, 160)),
                StrokeKind::Inside,
            );
            painter.line_segment(
                [handle.left_center(), handle.right_center()],
                Stroke::new(1.0, theme::with_alpha(palette::INK, 100)),
            );
            if response.has_focus() {
                paint::focus_ring(&painter, rect, radius::CONTROL);
            }
            centered(
                ui,
                c,
                rect.center().x,
                rect.bottom() + 10.0,
                if pitch { "PITCH" } else { "MOD" },
                5.8,
                palette::MUTED,
            );
        }
        response.on_hover_text(if pitch {
            "Pitch bend · springs back to center"
        } else {
            "Modulation wheel"
        });
    }

    fn preset_browser(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        if !self.preset_browser_open {
            return;
        }
        if ui.ctx().input(|input| input.key_pressed(egui::Key::Escape)) {
            self.preset_browser_open = false;
            return;
        }

        let bank = presets::bank();
        let current_index = self.preset_index;
        let mut filter = self.preset_filter;
        let mut search = std::mem::take(&mut self.preset_search);
        let mut select = None;
        let mut close = false;

        let width = 560.0;
        let height = 430.0;
        let list_height = 280.0;
        let panel = c.rect(270.0, 62.0, width, height);

        at_clip(ui, panel, panel.expand(12.0), |ui| {
            GlowPanel::new(palette::MAGENTA)
                .size(vec2(width, height))
                .title("PRESET BROWSER")
                .meta(&format!("{} PRESETS", bank.presets.len()))
                .halo(true)
                .show(ui, |ui| {
                    let search_rect =
                        Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 24.0));
                    ui.add_sized(
                        search_rect.size(),
                        egui::TextEdit::singleline(&mut search)
                            .hint_text("Search name, category, description or tag"),
                    );
                    ui.add_space(4.0);

                    ui.horizontal_wrapped(|ui| {
                        if NeonButton::new("preset-filter-all", "ALL")
                            .selected(filter.is_none())
                            .accent(accent::CYAN)
                            .size(vec2(58.0, 20.0))
                            .show(ui)
                            .clicked()
                        {
                            filter = None;
                        }
                        for (index, category) in bank.categories.iter().enumerate() {
                            let label = category.to_uppercase();
                            if NeonButton::new(("preset-filter", index), &label)
                                .selected(filter == Some(index))
                                .accent(category_accent(category))
                                .size(vec2(58.0, 20.0))
                                .show(ui)
                                .clicked()
                            {
                                filter = Some(index);
                            }
                        }
                    });
                    ui.add_space(4.0);

                    let query = search.trim().to_lowercase();
                    let matches = |preset: &Preset| {
                        let category_ok = filter
                            .and_then(|index| bank.categories.get(index))
                            .is_none_or(|category| category.eq_ignore_ascii_case(&preset.category));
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

                    let mut groups: Vec<String> = bank.categories.clone();
                    for preset in &bank.presets {
                        if !groups
                            .iter()
                            .any(|category| category.eq_ignore_ascii_case(&preset.category))
                        {
                            groups.push(preset.category.clone());
                        }
                    }

                    let mut shown = 0usize;
                    let list_width = (ui.available_width() - 12.0).max(120.0);
                    let scroll_output = egui::ScrollArea::vertical()
                        .id_salt("preset-list")
                        .max_width(list_width)
                        .max_height(list_height)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                        )
                        .vertical_scroll_offset(self.preset_scroll)
                        .show(ui, |ui| {
                            for category in &groups {
                                let rows: Vec<usize> = bank
                                    .presets
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, preset)| {
                                        preset.category.eq_ignore_ascii_case(category)
                                            && matches(preset)
                                    })
                                    .map(|(index, _)| index)
                                    .collect();
                                if rows.is_empty() {
                                    continue;
                                }

                                let accent_bundle = category_accent(category);
                                let heading = category.to_uppercase();
                                SectionHeader::new(&heading)
                                    .accent(accent_bundle.base)
                                    .show(ui);
                                for index in rows {
                                    let preset = &bank.presets[index];
                                    let label = format!("{:02}   {}", index + 1, preset.name);
                                    let row_width = ui.available_width().max(120.0);
                                    if NeonButton::new(("preset-row", index), &label)
                                        .selected(index == current_index)
                                        .accent(accent_bundle)
                                        .size(vec2(row_width, 24.0))
                                        .show(ui)
                                        .on_hover_text(&preset.description)
                                        .clicked()
                                    {
                                        select = Some(index);
                                    }
                                    shown += 1;
                                }
                                ui.add_space(2.0);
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
                    let max_scroll =
                        (scroll_output.content_size.y - scroll_output.inner_rect.height()).max(0.0);
                    if pointer_over_list && wheel.abs() > 0.1 {
                        self.preset_scroll = (self.preset_scroll - wheel).clamp(0.0, max_scroll);
                    } else {
                        self.preset_scroll = scroll_output
                            .state
                            .unclamped_offset()
                            .y
                            .clamp(0.0, max_scroll);
                    }
                    if max_scroll > 0.0 {
                        let track = Rect::from_min_size(
                            pos2(
                                scroll_output.inner_rect.right() + 3.0,
                                scroll_output.inner_rect.top() + 2.0,
                            ),
                            vec2(4.0, scroll_output.inner_rect.height() - 4.0),
                        );
                        let thumb_h = (track.height() * scroll_output.inner_rect.height()
                            / scroll_output.content_size.y.max(1.0))
                        .clamp(24.0, track.height());
                        let t = (self.preset_scroll / max_scroll).clamp(0.0, 1.0);
                        let thumb = Rect::from_min_size(
                            pos2(track.left(), track.top() + (track.height() - thumb_h) * t),
                            vec2(track.width(), thumb_h),
                        );
                        let bar = ui.interact(
                            track.expand2(vec2(4.0, 0.0)),
                            egui::Id::unique("noctyra-preset-scrollbar"),
                            egui::Sense::click_and_drag(),
                        );
                        if (bar.dragged() || bar.clicked())
                            && let Some(pointer) = bar.interact_pointer_pos()
                            && let Some(to_local) =
                                ui.ctx().layer_transform_from_global(ui.layer_id())
                        {
                            let local = to_local * pointer;
                            let usable = (track.height() - thumb_h).max(1.0);
                            let t =
                                ((local.y - track.top() - thumb_h * 0.5) / usable).clamp(0.0, 1.0);
                            self.preset_scroll = t * max_scroll;
                        }
                        let painter = ui.painter().with_clip_rect(ui.clip_rect());
                        painter.rect_filled(
                            track,
                            radius::PILL,
                            theme::with_alpha(palette::MUTED, 80),
                        );
                        painter.rect_filled(thumb, radius::PILL, palette::MAGENTA);
                    }

                    if shown == 0 {
                        ui.label(
                            egui::RichText::new("No presets match this search.")
                                .font(theme::font_data(8.0))
                                .color(palette::MUTED),
                        );
                    }

                    ui.add_space(4.0);
                    if chip_button(
                        ui,
                        Rect::from_min_size(ui.cursor().min, vec2(54.0, 18.0)),
                        "CLOSE",
                        false,
                        true,
                        accent::CYAN,
                        6.0,
                        "preset-browser-close",
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
        });

        self.preset_search = search;
        self.preset_filter = filter;
        if let Some(index) = select {
            self.preset_browser_open = false;
            self.apply_preset(index, setter);
        } else if close {
            self.preset_browser_open = false;
        }
    }

    fn popover_overlay(&mut self, ui: &mut Ui, c: Canvas, setter: &ParamSetter) {
        let Some(kind) = self.popover else {
            return;
        };
        if ui.ctx().input(|input| input.key_pressed(egui::Key::Escape)) {
            self.popover = None;
            return;
        }

        let (position, accent_color, title, meta, height) = match kind {
            Popover::Layer => (
                pos2(790.0, 60.0),
                palette::MAGENTA,
                "LAYER / GLOBAL",
                "DUAL · SPLIT",
                300.0,
            ),
            Popover::Filter => (
                pos2(548.0, 60.0),
                palette::CYAN,
                "FILTER MOD",
                "DRIVE · ENV · KBD",
                190.0,
            ),
            Popover::Glide => (
                pos2(290.0, 450.0),
                palette::CYAN,
                "GLIDE / BEND",
                "RIBBON",
                158.0,
            ),
            Popover::Aftertouch => (
                pos2(320.0, 430.0),
                palette::AMBER,
                "AFTERTOUCH",
                "ROUTING",
                190.0,
            ),
            Popover::Arp => (
                pos2(160.0, 62.0),
                palette::MAGENTA,
                "ARPEGGIATOR",
                "SYNC · TRANSPORT",
                340.0,
            ),
            Popover::Reverb => (
                pos2(150.0, 62.0),
                palette::CYAN,
                "REVERB 80s",
                "PLATE · HALL · GATED",
                348.0,
            ),
            Popover::Unison => (
                pos2(160.0, 70.0),
                palette::MAGENTA,
                "UNISON",
                "CINEMATIC BRASS",
                250.0,
            ),
            Popover::Mod => (
                pos2(110.0, 60.0),
                palette::MAGENTA,
                "MODULATION",
                "LFO · RANDOM · DRIFT",
                390.0,
            ),
            Popover::DriveEq => (
                pos2(130.0, 80.0),
                palette::AMBER,
                "DRIVE / EQ",
                "SAT · TONE · WIDTH",
                280.0,
            ),
        };
        let width = match kind {
            Popover::Arp => 300.0,
            Popover::Reverb => 380.0,
            Popover::Unison => 300.0,
            Popover::Mod => 400.0,
            Popover::DriveEq => 420.0,
            _ => 268.0,
        };

        let mut close = false;
        let active_layer = self.layer();
        let panel = c.rect(position.x, position.y, width, height);
        at_clip(ui, panel, panel.expand(12.0), |ui| {
            GlowPanel::new(accent_color)
                .size(vec2(width, height))
                .title(title)
                .meta(meta)
                .halo(true)
                .show(ui, |ui| {
                    match kind {
                        Popover::Layer => {
                            popup_slider_pct(
                                ui,
                                "pop-balance",
                                "BALANCE",
                                &self.params.layer_balance,
                                50.0,
                                setter,
                                accent::MAGENTA,
                            );
                            popup_slider(
                                ui,
                                "pop-transpose-1",
                                "TRANSPOSE I",
                                &self.params.layer1_transpose,
                                -24.0,
                                24.0,
                                0.0,
                                "st",
                                setter,
                                accent::MAGENTA,
                            );
                            popup_slider(
                                ui,
                                "pop-transpose-2",
                                "TRANSPOSE II",
                                &self.params.layer2_transpose,
                                -24.0,
                                24.0,
                                0.0,
                                "st",
                                setter,
                                accent::MAGENTA,
                            );
                            let split = self.params.split_point.value() as f32;
                            popup_slider_value(
                                ui,
                                "pop-split",
                                "SPLIT NOTE",
                                split,
                                0.0,
                                127.0,
                                60.0,
                                "",
                                |value| {
                                    set_i32(setter, &self.params.split_point, value.round() as i32)
                                },
                                accent::MAGENTA,
                            );
                            popup_slider(
                                ui,
                                "pop-glide",
                                "PORTAMENTO",
                                &self.params.portamento_ms,
                                0.0,
                                2_000.0,
                                0.0,
                                "ms",
                                setter,
                                accent::MAGENTA,
                            );
                            popup_slider(
                                ui,
                                "pop-bend",
                                "BEND RANGE",
                                &self.params.pitch_bend_range,
                                0.0,
                                24.0,
                                2.0,
                                "st",
                                setter,
                                accent::MAGENTA,
                            );
                        }
                        Popover::Filter => {
                            popup_slider_pct(
                                ui,
                                "pop-drive",
                                "DRIVE",
                                active_layer.filter_drive(),
                                25.0,
                                setter,
                                accent::CYAN,
                            );
                            popup_slider_pct(
                                ui,
                                "pop-env",
                                "ENV AMOUNT",
                                active_layer.filter_env_amount(),
                                45.0,
                                setter,
                                accent::CYAN,
                            );
                            popup_slider_pct(
                                ui,
                                "pop-kbd",
                                "KEY TRACK",
                                active_layer.filter_kbd_track(),
                                30.0,
                                setter,
                                accent::CYAN,
                            );
                        }
                        Popover::Glide => {
                            popup_slider(
                                ui,
                                "pop-glide",
                                "PORTAMENTO",
                                &self.params.portamento_ms,
                                0.0,
                                2_000.0,
                                0.0,
                                "ms",
                                setter,
                                accent::CYAN,
                            );
                            popup_slider(
                                ui,
                                "pop-bend",
                                "BEND RANGE",
                                &self.params.pitch_bend_range,
                                0.0,
                                24.0,
                                2.0,
                                "st",
                                setter,
                                accent::CYAN,
                            );
                        }
                        Popover::Aftertouch => {
                            popup_slider_pct(
                                ui,
                                "pop-at-cut",
                                "TO CUTOFF",
                                active_layer.at_cutoff(),
                                38.0,
                                setter,
                                accent::AMBER,
                            );
                            popup_slider_pct(
                                ui,
                                "pop-at-vca",
                                "TO VCA",
                                active_layer.at_vca(),
                                22.0,
                                setter,
                                accent::AMBER,
                            );
                            popup_slider_pct(
                                ui,
                                "pop-at-vib",
                                "TO VIBRATO",
                                active_layer.at_vibrato(),
                                12.0,
                                setter,
                                accent::AMBER,
                            );
                        }
                        Popover::Arp => {
                            let p = &self.params;

                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    small_label(ui, "POWER");
                                    let current = usize::from(p.arp_on.value());
                                    let mut next = current;
                                    Segmented::new(
                                        "arp-power",
                                        &["OFF", "ON"],
                                        &|| current,
                                        &mut |index| next = index,
                                    )
                                    .width(116.0)
                                    .height(22.0)
                                    .accent(accent::MAGENTA)
                                    .show(ui);
                                    if next != current {
                                        set_bool(setter, &p.arp_on, next == 1);
                                    }
                                });
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    small_label(ui, "LATCH");
                                    let current = usize::from(p.arp_latch.value());
                                    let mut next = current;
                                    Segmented::new(
                                        "arp-latch",
                                        &["OFF", "ON"],
                                        &|| current,
                                        &mut |index| next = index,
                                    )
                                    .width(116.0)
                                    .height(22.0)
                                    .accent(accent::MAGENTA)
                                    .show(ui);
                                    if next != current {
                                        set_bool(setter, &p.arp_latch, next == 1);
                                    }
                                });
                            });
                            ui.add_space(4.0);

                            small_label(ui, "MODE");
                            let mode = p.arp_mode.value().clamp(0, 5) as usize;
                            let mut next_mode = mode;
                            Segmented::new(
                                "arp-mode",
                                &["UP", "DOWN", "UPDN", "DNUP", "RND", "ASPL"],
                                &|| mode,
                                &mut |index| next_mode = index,
                            )
                            .width(264.0)
                            .height(24.0)
                            .accent(accent::MAGENTA)
                            .show(ui);
                            if next_mode != mode {
                                set_i32(setter, &p.arp_mode, next_mode as i32);
                            }
                            ui.add_space(4.0);

                            small_label(ui, "RATE");
                            let rate = p.arp_rate.value().clamp(0, 5) as usize;
                            let mut next_rate = rate;
                            Segmented::new(
                                "arp-rate",
                                &["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"],
                                &|| rate,
                                &mut |index| next_rate = index,
                            )
                            .width(264.0)
                            .height(24.0)
                            .accent(accent::MAGENTA)
                            .show(ui);
                            if next_rate != rate {
                                set_i32(setter, &p.arp_rate, next_rate as i32);
                            }
                            ui.add_space(4.0);

                            small_label(ui, "OCTAVES");
                            let octaves = p.arp_octaves.value().clamp(1, 4);
                            let selected_octave = (octaves - 1) as usize;
                            let mut next_octave = selected_octave;
                            Segmented::new(
                                "arp-octaves",
                                &["1", "2", "3", "4"],
                                &|| selected_octave,
                                &mut |index| next_octave = index,
                            )
                            .width(176.0)
                            .height(22.0)
                            .accent(accent::MAGENTA)
                            .show(ui);
                            if next_octave != selected_octave {
                                set_i32(setter, &p.arp_octaves, next_octave as i32 + 1);
                            }
                            ui.add_space(4.0);

                            let gate = p.arp_gate.value() * 100.0;
                            NeonSlider::new("arp-gate", &|| gate, &mut |value| {
                                set_f32(setter, &p.arp_gate, (value / 100.0).clamp(0.05, 1.0));
                            })
                            .range(5.0, 100.0)
                            .default_value(50.0)
                            .label("GATE")
                            .unit("%")
                            .decimals(0)
                            .width(264.0)
                            .accent(accent::MAGENTA)
                            .show(ui);

                            let swing = p.arp_swing.value() * 100.0;
                            NeonSlider::new("arp-swing", &|| swing, &mut |value| {
                                set_f32(setter, &p.arp_swing, (value / 100.0).clamp(0.0, 0.75));
                            })
                            .range(0.0, 75.0)
                            .default_value(0.0)
                            .label("SWING")
                            .unit("%")
                            .decimals(0)
                            .width(264.0)
                            .accent(accent::MAGENTA)
                            .show(ui);

                            ui.label(
                                egui::RichText::new(format!(
                                    "{} · {} · {} OCT",
                                    ArpMode::from_index(next_mode as i32).label(),
                                    ArpRate::from_index(next_rate as i32).label(),
                                    next_octave + 1
                                ))
                                .font(theme::font_data(6.4))
                                .color(palette::MUTED),
                            );
                        }
                        Popover::Reverb => {
                            let p = &self.params;

                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    small_label(ui, "POWER");
                                    let current = usize::from(p.reverb_on.value());
                                    let mut next = current;
                                    Segmented::new(
                                        "reverb-power",
                                        &["OFF", "ON"],
                                        &|| current,
                                        &mut |index| next = index,
                                    )
                                    .width(112.0)
                                    .height(22.0)
                                    .accent(accent::CYAN)
                                    .show(ui);
                                    if next != current {
                                        set_bool(setter, &p.reverb_on, next == 1);
                                    }
                                });
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    small_label(ui, "MODE");
                                    let mode = p.reverb_mode.value().clamp(0, 2) as usize;
                                    let mut next_mode = mode;
                                    Segmented::new(
                                        "reverb-mode",
                                        &["PLATE", "HALL", "GATED"],
                                        &|| mode,
                                        &mut |index| next_mode = index,
                                    )
                                    .width(228.0)
                                    .height(22.0)
                                    .accent(accent::CYAN)
                                    .show(ui);
                                    if next_mode != mode {
                                        set_i32(setter, &p.reverb_mode, next_mode as i32);
                                    }
                                });
                            });
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                reverb_knob_pct(
                                    ui,
                                    "reverb-mix",
                                    "MIX",
                                    &p.reverb_mix,
                                    setter,
                                    25.0,
                                );
                                reverb_knob_pct(
                                    ui,
                                    "reverb-size",
                                    "SIZE",
                                    &p.reverb_size,
                                    setter,
                                    55.0,
                                );
                                reverb_knob(
                                    ui,
                                    "reverb-decay",
                                    "DECAY",
                                    &p.reverb_decay,
                                    0.2,
                                    20.0,
                                    2.5,
                                    "s",
                                    1,
                                    setter,
                                );
                                reverb_knob_pct(
                                    ui,
                                    "reverb-damp",
                                    "DAMP",
                                    &p.reverb_damp,
                                    setter,
                                    45.0,
                                );
                            });
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                reverb_knob(
                                    ui,
                                    "reverb-predelay",
                                    "PRE-DLY",
                                    &p.reverb_predelay,
                                    0.0,
                                    200.0,
                                    20.0,
                                    "ms",
                                    0,
                                    setter,
                                );
                                reverb_knob_pct(
                                    ui,
                                    "reverb-width",
                                    "WIDTH",
                                    &p.reverb_width,
                                    setter,
                                    90.0,
                                );
                                reverb_knob_pct(
                                    ui,
                                    "reverb-mod",
                                    "MOD",
                                    &p.reverb_mod,
                                    setter,
                                    35.0,
                                );
                            });
                        }
                        Popover::Unison => {
                            let p = &self.params;
                            small_label(ui, "VOICES");
                            let voices = p.unison_voices.value().clamp(1, 5);
                            let selected = (voices - 1) as usize;
                            let mut next_voice = selected;
                            Segmented::new(
                                "unison-voices",
                                &["1", "2", "3", "4", "5"],
                                &|| selected,
                                &mut |index| next_voice = index,
                            )
                            .width(260.0)
                            .height(24.0)
                            .accent(accent::MAGENTA)
                            .show(ui);
                            if next_voice != selected {
                                set_i32(setter, &p.unison_voices, next_voice as i32 + 1);
                            }
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                value_knob(
                                    ui,
                                    "unison-detune",
                                    "DETUNE",
                                    &p.unison_detune,
                                    0.0,
                                    50.0,
                                    12.0,
                                    "ct",
                                    0,
                                    accent::MAGENTA,
                                    46.0,
                                    setter,
                                );
                                ui.add_space(10.0);
                                percent_knob(
                                    ui,
                                    "unison-spread",
                                    "SPREAD",
                                    &p.unison_spread,
                                    setter,
                                    60.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                                ui.add_space(10.0);
                                percent_knob(
                                    ui,
                                    "unison-phase",
                                    "PHASE",
                                    &p.unison_phase,
                                    setter,
                                    50.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                            });
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} VOICES · {:.0} ct · {:.0}% SPREAD",
                                    next_voice + 1,
                                    p.unison_detune.value(),
                                    p.unison_spread.value() * 100.0
                                ))
                                .font(theme::font_data(6.4))
                                .color(palette::MUTED),
                            );
                        }
                        Popover::Mod => {
                            let p = &self.params;

                            small_label(ui, "LFO SHAPE");
                            let shape = p.lfo_shape.value().clamp(0, 2) as usize;
                            let mut next_shape = shape;
                            Segmented::new(
                                "mod-shape",
                                &["SINE", "TRIANGLE", "RANDOM"],
                                &|| shape,
                                &mut |index| next_shape = index,
                            )
                            .width(260.0)
                            .height(24.0)
                            .accent(accent::MAGENTA)
                            .show(ui);
                            if next_shape != shape {
                                set_i32(setter, &p.lfo_shape, next_shape as i32);
                            }
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                value_knob(
                                    ui,
                                    "mod-pitch-rate",
                                    "PITCH RATE",
                                    &p.lfo_pitch_rate,
                                    0.01,
                                    20.0,
                                    5.2,
                                    "Hz",
                                    2,
                                    accent::MAGENTA,
                                    46.0,
                                    setter,
                                );
                                ui.add_space(8.0);
                                percent_knob(
                                    ui,
                                    "mod-pitch-depth",
                                    "PITCH DEP",
                                    &p.lfo_pitch_depth,
                                    setter,
                                    0.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                                ui.add_space(8.0);
                                value_knob(
                                    ui,
                                    "mod-filter-rate",
                                    "FILTER RATE",
                                    &p.lfo_filter_rate,
                                    0.01,
                                    20.0,
                                    0.6,
                                    "Hz",
                                    2,
                                    accent::MAGENTA,
                                    46.0,
                                    setter,
                                );
                                ui.add_space(8.0);
                                percent_knob(
                                    ui,
                                    "mod-filter-depth",
                                    "FILTER DEP",
                                    &p.lfo_filter_depth,
                                    setter,
                                    0.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                            });
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                percent_knob(
                                    ui,
                                    "mod-random-pitch",
                                    "RND PITCH",
                                    &p.random_pitch,
                                    setter,
                                    0.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                                ui.add_space(8.0);
                                percent_knob(
                                    ui,
                                    "mod-random-filter",
                                    "RND FILTER",
                                    &p.random_filter,
                                    setter,
                                    0.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                                ui.add_space(8.0);
                                value_knob(
                                    ui,
                                    "mod-slow-rate",
                                    "SLOW RATE",
                                    &p.slow_mod_rate,
                                    0.01,
                                    2.0,
                                    0.12,
                                    "Hz",
                                    2,
                                    accent::MAGENTA,
                                    46.0,
                                    setter,
                                );
                                ui.add_space(8.0);
                                percent_knob(
                                    ui,
                                    "mod-slow-depth",
                                    "SLOW DEP",
                                    &p.slow_mod_depth,
                                    setter,
                                    0.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                            });
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                percent_knob(
                                    ui,
                                    "mod-note-phase",
                                    "NOTE PHASE",
                                    &p.note_phase_random,
                                    setter,
                                    50.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                                ui.add_space(8.0);
                                percent_knob(
                                    ui,
                                    "mod-attack-var",
                                    "ATTACK VAR",
                                    &p.attack_variation,
                                    setter,
                                    0.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                                ui.add_space(8.0);
                                percent_knob(
                                    ui,
                                    "mod-pitch-drift",
                                    "PITCH DRIFT",
                                    &p.pitch_drift,
                                    setter,
                                    20.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                                ui.add_space(8.0);
                                percent_knob(
                                    ui,
                                    "mod-velocity-bright",
                                    "VEL BRIGHT",
                                    &p.velocity_brightness,
                                    setter,
                                    0.0,
                                    accent::MAGENTA,
                                    46.0,
                                );
                            });
                        }
                        Popover::DriveEq => {
                            let p = &self.params;

                            ui.horizontal(|ui| {
                                percent_knob(
                                    ui,
                                    "drive-sat",
                                    "SAT",
                                    &p.sat_amount,
                                    setter,
                                    0.0,
                                    accent::AMBER,
                                    46.0,
                                );
                                ui.add_space(12.0);
                                percent_knob(
                                    ui,
                                    "drive-dist",
                                    "DIST",
                                    &p.dist_amount,
                                    setter,
                                    0.0,
                                    accent::AMBER,
                                    46.0,
                                );
                                ui.add_space(12.0);
                                value_knob(
                                    ui,
                                    "drive-eq-low",
                                    "EQ LOW",
                                    &p.eq_low_db,
                                    -12.0,
                                    12.0,
                                    0.0,
                                    "dB",
                                    1,
                                    accent::AMBER,
                                    46.0,
                                    setter,
                                );
                                ui.add_space(12.0);
                                value_knob(
                                    ui,
                                    "drive-eq-mid",
                                    "EQ MID",
                                    &p.eq_mid_db,
                                    -12.0,
                                    12.0,
                                    0.0,
                                    "dB",
                                    1,
                                    accent::AMBER,
                                    46.0,
                                    setter,
                                );
                            });
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                value_knob(
                                    ui,
                                    "drive-eq-high",
                                    "EQ HIGH",
                                    &p.eq_high_db,
                                    -12.0,
                                    12.0,
                                    0.0,
                                    "dB",
                                    1,
                                    accent::AMBER,
                                    46.0,
                                    setter,
                                );
                                ui.add_space(12.0);
                                percent_knob_scaled(
                                    ui,
                                    "drive-width",
                                    "WIDTH",
                                    &p.stereo_width,
                                    setter,
                                    100.0,
                                    200.0,
                                    accent::AMBER,
                                    46.0,
                                );
                            });
                        }
                    }
                    ui.add_space(4.0);
                    if chip_button(
                        ui,
                        Rect::from_min_size(ui.cursor().min, vec2(54.0, 18.0)),
                        "CLOSE",
                        false,
                        true,
                        accent::CYAN,
                        6.0,
                        "popover-close",
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
        });
        if close {
            self.popover = None;
        }
    }
}

// ---------------------------------------------------------------------------
// Popover sliders
// ---------------------------------------------------------------------------

fn small_label(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(theme::font_data(6.4))
            .color(palette::MUTED),
    );
}

fn percent_knob(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    param: &FloatParam,
    setter: &ParamSetter,
    default_pct: f32,
    accent_color: Accent,
    size: f32,
) {
    percent_knob_scaled(
        ui,
        id,
        label_text,
        param,
        setter,
        default_pct,
        100.0,
        accent_color,
        size,
    );
}

#[allow(clippy::too_many_arguments)]
fn percent_knob_scaled(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    param: &FloatParam,
    setter: &ParamSetter,
    default_pct: f32,
    max_pct: f32,
    accent_color: Accent,
    size: f32,
) {
    let current = param.value() * 100.0;
    let max_value = (max_pct / 100.0).max(0.001);
    Knob::new(id, &|| current, &mut |value| {
        set_f32(setter, param, (value / 100.0).clamp(0.0, max_value));
    })
    .range(0.0, max_pct)
    .default_value(default_pct)
    .label(label_text)
    .unit("%")
    .decimals(0)
    .size(size)
    .accent(accent_color)
    .show(ui);
}

#[allow(clippy::too_many_arguments)]
fn value_knob(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    param: &FloatParam,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
    decimals: usize,
    accent_color: Accent,
    size: f32,
    setter: &ParamSetter,
) {
    let current = param.value();
    Knob::new(id, &|| current, &mut |value| {
        set_f32(setter, param, value);
    })
    .range(min, max)
    .default_value(default)
    .label(label_text)
    .unit(unit)
    .decimals(decimals)
    .size(size)
    .accent(accent_color)
    .show(ui);
}

fn reverb_knob_pct(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    param: &FloatParam,
    setter: &ParamSetter,
    default_pct: f32,
) {
    percent_knob(
        ui,
        id,
        label_text,
        param,
        setter,
        default_pct,
        accent::CYAN,
        44.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn reverb_knob(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    param: &FloatParam,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
    decimals: usize,
    setter: &ParamSetter,
) {
    value_knob(
        ui,
        id,
        label_text,
        param,
        min,
        max,
        default,
        unit,
        decimals,
        accent::CYAN,
        44.0,
        setter,
    );
}

fn popup_slider(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    param: &FloatParam,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
    setter: &ParamSetter,
    accent_color: Accent,
) {
    let current = param.value();
    NeonSlider::new(id, &|| current, &mut |value| set_f32(setter, param, value))
        .range(min, max)
        .default_value(default)
        .label(label_text)
        .unit(unit)
        .decimals(0)
        .width(236.0)
        .accent(accent_color)
        .show(ui);
}

fn popup_slider_value(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    current: f32,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
    mut on_change: impl FnMut(f32),
    accent_color: Accent,
) {
    NeonSlider::new(id, &|| current, &mut on_change)
        .range(min, max)
        .default_value(default)
        .label(label_text)
        .unit(unit)
        .decimals(0)
        .width(236.0)
        .accent(accent_color)
        .show(ui);
}

fn popup_slider_pct(
    ui: &mut Ui,
    id: &'static str,
    label_text: &'static str,
    param: &FloatParam,
    default_pct: f32,
    setter: &ParamSetter,
    accent_color: Accent,
) {
    popup_slider_value(
        ui,
        id,
        label_text,
        param.value() * 100.0,
        0.0,
        100.0,
        default_pct,
        "%",
        |value| set_f32_pct(setter, param, value),
        accent_color,
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use egui::ColorImage;
    use egui::Vec2;
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::plugin::PluginState;

    struct DummyGuiContext;

    impl GuiContextInner for DummyGuiContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }

        unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
            unsafe {
                param._internal_set_normalized_value(normalized);
            }
        }

        unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}

        fn get_state(&self) -> PluginState {
            PluginState {
                version: "0.1.0".to_owned(),
                params: Default::default(),
                fields: Default::default(),
            }
        }

        fn set_state(&self, _state: PluginState) {}

        fn request_restart(&self) {}
    }

    fn app() -> (NoctyraApp, Arc<SharedState>, GuiContext) {
        let params = Arc::new(NoctyraParams::default());
        let shared = SharedState::new();
        let mut app = NoctyraApp::new(params, shared.clone());
        let gui = GuiContext::new(Arc::new(DummyGuiContext));
        app.gui = Some(gui.clone());
        (app, shared, gui)
    }

    fn render_frame(
        ctx: &egui::Context,
        app: &mut NoctyraApp,
        setter: &ParamSetter,
        input: egui::RawInput,
    ) -> egui::FullOutput {
        let mut output = render_frame_raw(ctx, app, setter, input);
        output.textures_delta.clear();
        output
    }

    fn render_frame_raw(
        ctx: &egui::Context,
        app: &mut NoctyraApp,
        setter: &ParamSetter,
        input: egui::RawInput,
    ) -> egui::FullOutput {
        ctx.run_ui(input, |ui| app.draw(ui, setter))
    }

    fn base_input(size: Vec2) -> egui::RawInput {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), size));
        input.time = Some(0.0);
        input.focused = true;
        input
    }

    fn input_with_ppp(size: Vec2, ppp: f32) -> egui::RawInput {
        let mut input = base_input(size);
        if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            viewport.native_pixels_per_point = Some(ppp);
        }
        input
    }

    #[test]
    fn zoom_factor_stays_fixed_across_viewport_resizes() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        // The old implementation reacted to the physical size and changed egui's
        // zoom factor, which baseview translated into host resizeView calls.
        // Keep the zoom fixed at 1.0 across the reported resize chain.
        for size in [
            vec2(1920.0, 1003.0),
            vec2(1920.0, 1200.0),
            vec2(1012.0, 700.0),
            vec2(1619.0, 853.0),
            vec2(2201.0, 1150.0),
            vec2(1100.0, 700.0),
            vec2(900.0, 600.0),
            vec2(700.0, 500.0),
        ] {
            for _ in 0..2 {
                let output = render_frame(&ctx, &mut app, &setter, input_with_ppp(size, 1.25));
                assert_eq!(ctx.zoom_factor(), 1.0, "zoom changed at {size:?}");
                assert_no_overflow(&output, size);
                assert_tessellates(&ctx, &output);
            }
        }
    }

    #[test]
    fn editor_renders_at_125_scale_without_overflow() {
        for size in [vec2(1100.0, 700.0), vec2(900.0, 600.0), vec2(700.0, 500.0)] {
            let (mut app, _shared, gui) = app();
            let setter = gui.param_setter();
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx);
            let output = render_frame(&ctx, &mut app, &setter, input_with_ppp(size, 1.25));
            assert_eq!(ctx.zoom_factor(), 1.0);
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
        }
    }

    #[test]
    fn editor_renders_at_all_required_sizes_without_overflow() {
        for size in [
            vec2(1400.0, 900.0),
            vec2(1100.0, 700.0),
            vec2(900.0, 600.0),
            vec2(700.0, 500.0),
        ] {
            let (mut app, _shared, gui) = app();
            let setter = gui.param_setter();
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx);

            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);

            // Second frame exercises hover/animation and stored widget state.
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
        }
    }

    #[test]
    fn popovers_render_without_overflow() {
        for kind in [
            Popover::Layer,
            Popover::Filter,
            Popover::Glide,
            Popover::Aftertouch,
            Popover::Arp,
            Popover::Reverb,
            Popover::Unison,
            Popover::Mod,
            Popover::DriveEq,
        ] {
            let (mut app, _shared, gui) = app();
            app.popover = Some(kind);
            let setter = gui.param_setter();
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx);
            let size = vec2(1100.0, 700.0);
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
        }
    }

    #[test]
    fn layer_switch_edits_the_second_patch() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        assert!(!app.layer().second);
        set_i32(&setter, &app.params.layer_mode, 1);
        assert_eq!(app.params.layer_mode.value(), 1);
        let layer = app.layer();
        assert!(layer.second);
        assert!(std::ptr::eq(layer.vco_a_wave(), &app.params.l2_vco_a_wave));
        assert!(std::ptr::eq(layer.fenv_a(), &app.params.l2_fenv_a));
        assert!(std::ptr::eq(layer.at_cutoff(), &app.params.l2_at_cutoff));

        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let size = vec2(1100.0, 700.0);
        let output = render_frame(&ctx, &mut app, &setter, base_input(size));
        assert_no_overflow(&output, size);
        assert_tessellates(&ctx, &output);
    }

    #[test]
    fn applying_a_preset_uses_native_values_from_the_bank() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        let preset = presets::preset(0).expect("preset 0");
        let master = preset.value("master_gain").expect("master_gain");
        let cutoff = preset.value("lpf_cutoff").expect("lpf_cutoff");
        app.apply_preset(0, &setter);
        assert_eq!(app.preset_index, 0);
        assert!((app.params.master_gain.value() - master).abs() < 1.0e-4);
        assert!((app.params.lpf_cutoff.value() - cutoff).abs() < 0.1);
        assert_eq!(app.preset_name(), preset.name);
        assert_eq!(app.preset_category(), preset.category);
    }

    #[test]
    fn preset_chevrons_wrap_and_apply_the_next_patch() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        let count = presets::presets().len();
        assert!(count >= 2);

        app.next_preset(&setter);
        assert_eq!(app.preset_index, 1);
        assert_eq!(app.preset_name(), presets::preset(1).unwrap().name);

        app.prev_preset(&setter);
        assert_eq!(app.preset_index, 0);

        app.prev_preset(&setter);
        assert_eq!(app.preset_index, count - 1);
        assert_eq!(app.preset_name(), presets::preset(count - 1).unwrap().name);

        app.next_preset(&setter);
        assert_eq!(app.preset_index, 0);
    }

    #[test]
    fn unknown_and_missing_preset_ids_do_not_break_applying() {
        let params = NoctyraParams::default();
        let map: Vec<(String, ParamPtr)> = params
            .param_map()
            .into_iter()
            .map(|(id, pointer, _)| (id, pointer))
            .collect();
        let gui = GuiContext::new(Arc::new(DummyGuiContext));
        let setter = gui.param_setter();
        let before_tune = params.vco_a_tune.value();
        apply_native_values(
            &[
                ("master_gain".to_owned(), -20.0),
                ("does_not_exist_in_this_version".to_owned(), 1.0),
            ],
            &map,
            &setter,
        );
        assert!((params.master_gain.value() + 20.0).abs() < 1.0e-4);
        assert!((params.vco_a_tune.value() - before_tune).abs() < 1.0e-6);
    }

    #[test]
    fn preset_browser_scrolls_the_list_with_the_wheel() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let size = vec2(1100.0, 700.0);

        app.open_preset_browser(None);
        let _ = render_frame(&ctx, &mut app, &setter, base_input(size));

        let mut hover = base_input(size);
        hover
            .events
            .push(egui::Event::PointerMoved(pos2(520.0, 280.0)));
        let _ = render_frame(&ctx, &mut app, &setter, hover);

        let mut wheel = base_input(size);
        wheel.time = Some(0.3);
        wheel.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -420.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = render_frame(&ctx, &mut app, &setter, wheel);

        assert!(
            app.preset_scroll > 0.0,
            "preset browser did not scroll: offset {}",
            app.preset_scroll
        );
    }

    #[test]
    fn preset_browser_renders_at_reference_and_compact_sizes() {
        for size in [vec2(1100.0, 700.0), vec2(700.0, 500.0)] {
            let (mut app, _shared, gui) = app();
            let setter = gui.param_setter();
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx);

            app.open_preset_browser(None);
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);

            app.preset_search = "rain".to_owned();
            app.open_preset_browser(Some(0));
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
            assert!(app.preset_browser_open);
        }
    }

    #[test]
    fn arp_status_text_reflects_power_rate_and_mode() {
        assert_eq!(arp_status_text(false, 3, 2), "ARP OFF");
        assert_eq!(arp_status_text(true, 3, 2), "ARP 1/16 UPDN");
        assert_eq!(arp_status_text(true, 5, 5), "ARP 1/32 ASPL");
    }

    #[test]
    fn arp_chip_toggles_power_and_opens_the_popover() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let size = vec2(1100.0, 700.0);
        set_bool(&setter, &app.params.arp_on, true);

        click_at(&ctx, &mut app, &setter, size, pos2(186.0, 36.0));
        assert!(!app.params.arp_on.value(), "power dot must bypass the arp");

        click_at(&ctx, &mut app, &setter, size, pos2(240.0, 36.0));
        assert_eq!(app.popover, Some(Popover::Arp));
    }

    #[test]
    fn arp_parameters_are_writable_and_the_popover_renders() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        set_bool(&setter, &app.params.arp_on, true);
        set_i32(&setter, &app.params.arp_mode, 4);
        set_i32(&setter, &app.params.arp_rate, 5);
        set_i32(&setter, &app.params.arp_octaves, 3);
        set_f32(&setter, &app.params.arp_gate, 0.8);
        set_bool(&setter, &app.params.arp_latch, true);
        set_f32(&setter, &app.params.arp_swing, 0.3);

        assert!(app.params.arp_on.value());
        assert_eq!(app.params.arp_mode.value(), 4);
        assert_eq!(app.params.arp_rate.value(), 5);
        assert_eq!(app.params.arp_octaves.value(), 3);
        assert!((app.params.arp_gate.value() - 0.8).abs() < 1.0e-5);
        assert!(app.params.arp_latch.value());
        assert!((app.params.arp_swing.value() - 0.3).abs() < 1.0e-5);

        app.popover = Some(Popover::Arp);
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        for size in [vec2(1100.0, 700.0), vec2(700.0, 500.0)] {
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
        }
    }

    #[test]
    fn reverb_status_text_reflects_power_mode_and_mix() {
        assert_eq!(reverb_status_text(false, 1, 0.28), "REVERB OFF");
        assert_eq!(reverb_status_text(true, 1, 0.28), "HALL 28%");
        assert_eq!(reverb_status_text(true, 2, 1.0), "GATED 100%");
        assert_eq!(reverb_status_text(true, 0, 0.2), "PLATE 20%");
    }

    #[test]
    fn reverb_chip_toggles_power_and_opens_the_panel() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let size = vec2(1100.0, 700.0);
        set_bool(&setter, &app.params.reverb_on, true);

        click_at(&ctx, &mut app, &setter, size, pos2(186.0, 59.0));
        assert!(
            !app.params.reverb_on.value(),
            "power dot must bypass the reverb"
        );

        click_at(&ctx, &mut app, &setter, size, pos2(240.0, 59.0));
        assert_eq!(app.popover, Some(Popover::Reverb));
    }

    #[test]
    fn reverb_parameters_are_writable_and_the_panel_renders() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        set_bool(&setter, &app.params.reverb_on, true);
        set_i32(&setter, &app.params.reverb_mode, 2);
        set_f32(&setter, &app.params.reverb_mix, 0.4);
        set_f32(&setter, &app.params.reverb_size, 0.7);
        set_f32(&setter, &app.params.reverb_decay, 5.5);
        set_f32(&setter, &app.params.reverb_damp, 0.6);
        set_f32(&setter, &app.params.reverb_predelay, 45.0);
        set_f32(&setter, &app.params.reverb_width, 0.8);
        set_f32(&setter, &app.params.reverb_mod, 0.5);

        assert!(app.params.reverb_on.value());
        assert_eq!(app.params.reverb_mode.value(), 2);
        assert!((app.params.reverb_mix.value() - 0.4).abs() < 1.0e-5);
        assert!((app.params.reverb_size.value() - 0.7).abs() < 1.0e-5);
        assert!((app.params.reverb_decay.value() - 5.5).abs() < 1.0e-5);
        assert!((app.params.reverb_damp.value() - 0.6).abs() < 1.0e-5);
        assert!((app.params.reverb_predelay.value() - 45.0).abs() < 1.0e-4);
        assert!((app.params.reverb_width.value() - 0.8).abs() < 1.0e-5);
        assert!((app.params.reverb_mod.value() - 0.5).abs() < 1.0e-5);

        app.popover = Some(Popover::Reverb);
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        for size in [vec2(1100.0, 700.0), vec2(700.0, 500.0)] {
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
        }
    }

    #[test]
    fn v05_parameters_are_writable_and_new_panels_render() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();

        set_i32(&setter, &app.params.unison_voices, 5);
        set_f32(&setter, &app.params.unison_detune, 22.0);
        set_f32(&setter, &app.params.unison_spread, 0.7);
        set_f32(&setter, &app.params.unison_phase, 0.3);
        set_i32(&setter, &app.params.lpf_slope, 24);
        set_f32(&setter, &app.params.lfo_pitch_rate, 6.5);
        set_f32(&setter, &app.params.lfo_pitch_depth, 0.4);
        set_f32(&setter, &app.params.lfo_filter_rate, 1.2);
        set_f32(&setter, &app.params.lfo_filter_depth, 0.6);
        set_i32(&setter, &app.params.lfo_shape, 2);
        set_f32(&setter, &app.params.random_pitch, 0.3);
        set_f32(&setter, &app.params.random_filter, 0.2);
        set_f32(&setter, &app.params.slow_mod_rate, 0.5);
        set_f32(&setter, &app.params.slow_mod_depth, 0.4);
        set_f32(&setter, &app.params.note_phase_random, 0.7);
        set_f32(&setter, &app.params.attack_variation, 0.3);
        set_f32(&setter, &app.params.pitch_drift, 0.5);
        set_f32(&setter, &app.params.velocity_brightness, 0.6);
        set_f32(&setter, &app.params.sat_amount, 0.4);
        set_f32(&setter, &app.params.dist_amount, 0.2);
        set_f32(&setter, &app.params.eq_low_db, 3.5);
        set_f32(&setter, &app.params.eq_mid_db, -2.0);
        set_f32(&setter, &app.params.eq_high_db, 1.5);
        set_f32(&setter, &app.params.stereo_width, 1.4);

        assert_eq!(app.params.unison_voices.value(), 5);
        assert!((app.params.unison_detune.value() - 22.0).abs() < 1.0e-5);
        assert!((app.params.unison_spread.value() - 0.7).abs() < 1.0e-5);
        assert!((app.params.unison_phase.value() - 0.3).abs() < 1.0e-5);
        assert_eq!(app.params.lpf_slope.value(), 24);
        assert!((app.params.lfo_pitch_rate.value() - 6.5).abs() < 1.0e-5);
        assert!((app.params.lfo_pitch_depth.value() - 0.4).abs() < 1.0e-5);
        assert!((app.params.lfo_filter_rate.value() - 1.2).abs() < 1.0e-5);
        assert!((app.params.lfo_filter_depth.value() - 0.6).abs() < 1.0e-5);
        assert_eq!(app.params.lfo_shape.value(), 2);
        assert!((app.params.random_pitch.value() - 0.3).abs() < 1.0e-5);
        assert!((app.params.random_filter.value() - 0.2).abs() < 1.0e-5);
        assert!((app.params.slow_mod_rate.value() - 0.5).abs() < 1.0e-5);
        assert!((app.params.slow_mod_depth.value() - 0.4).abs() < 1.0e-5);
        assert!((app.params.note_phase_random.value() - 0.7).abs() < 1.0e-5);
        assert!((app.params.attack_variation.value() - 0.3).abs() < 1.0e-5);
        assert!((app.params.pitch_drift.value() - 0.5).abs() < 1.0e-5);
        assert!((app.params.velocity_brightness.value() - 0.6).abs() < 1.0e-5);
        assert!((app.params.sat_amount.value() - 0.4).abs() < 1.0e-5);
        assert!((app.params.dist_amount.value() - 0.2).abs() < 1.0e-5);
        assert!((app.params.eq_low_db.value() - 3.5).abs() < 1.0e-5);
        assert!((app.params.eq_mid_db.value() + 2.0).abs() < 1.0e-5);
        assert!((app.params.eq_high_db.value() - 1.5).abs() < 1.0e-5);
        assert!((app.params.stereo_width.value() - 1.4).abs() < 1.0e-5);

        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        for (panel, size) in [
            (Popover::Unison, vec2(1100.0, 700.0)),
            (Popover::Unison, vec2(700.0, 500.0)),
            (Popover::Mod, vec2(1100.0, 700.0)),
            (Popover::Mod, vec2(700.0, 500.0)),
            (Popover::DriveEq, vec2(1100.0, 700.0)),
            (Popover::DriveEq, vec2(700.0, 500.0)),
        ] {
            app.popover = Some(panel);
            let output = render_frame(&ctx, &mut app, &setter, base_input(size));
            assert_no_overflow(&output, size);
            assert_tessellates(&ctx, &output);
        }
    }

    #[test]
    fn new_sections_open_from_the_fx_card_and_the_lpf_selector() {
        let (mut app, _shared, gui) = app();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let size = vec2(1100.0, 700.0);

        assert_eq!(app.params.lpf_slope.value(), 12);
        click_at(&ctx, &mut app, &setter, size, pos2(780.0, 99.0));
        assert_eq!(app.params.lpf_slope.value(), 24);

        click_at(&ctx, &mut app, &setter, size, pos2(880.0, 206.0));
        assert_eq!(app.popover, Some(Popover::Unison));
        click_at(&ctx, &mut app, &setter, size, pos2(944.0, 206.0));
        assert_eq!(app.popover, Some(Popover::Mod));
        click_at(&ctx, &mut app, &setter, size, pos2(1_010.0, 206.0));
        assert_eq!(app.popover, Some(Popover::DriveEq));
    }

    fn click_at(
        ctx: &egui::Context,
        app: &mut NoctyraApp,
        setter: &ParamSetter,
        size: Vec2,
        pos: Pos2,
    ) {
        let mut hover = base_input(size);
        hover.events.push(egui::Event::PointerMoved(pos));
        let _ = render_frame(ctx, app, setter, hover);

        let mut press = base_input(size);
        press.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = render_frame(ctx, app, setter, press);

        let mut release = base_input(size);
        release.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = render_frame(ctx, app, setter, release);
    }

    #[test]
    fn keyboard_hold_and_release_reach_the_engine() {
        let (mut app, shared, gui) = app();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let size = vec2(1100.0, 700.0);
        let note = 48_u8; // C3, first white key.
        let white_width = 944.0 / 14.0;
        let pos = pos2(148.0 + white_width * 0.5, 680.0);

        // Hover first; egui needs a frame to register the widget under the
        // pointer before the button press latches the interaction.
        let mut input = base_input(size);
        input.events.push(egui::Event::PointerMoved(pos));
        let output = render_frame(&ctx, &mut app, &setter, input);
        assert_no_overflow(&output, size);

        // Press.
        let mut input = base_input(size);
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        let output = render_frame(&ctx, &mut app, &setter, input);
        assert_no_overflow(&output, size);

        // Hold for a frame. The note tracker emits the attack now and does not
        // retrigger while the pointer stays on the key.
        let output = render_frame(&ctx, &mut app, &setter, base_input(size));
        assert_no_overflow(&output, size);

        let mut engine = crate::dsp::engine::Engine::new(shared.clone());
        engine.prepare(48_000.0, 512);
        engine.set_params(crate::NoctyraParams::default().snapshot());
        engine.drain_ui_commands();
        assert_eq!(
            engine.active_voice_count(),
            1,
            "key press must start a note"
        );
        assert_eq!(engine.voice_note(0), Some(note));

        // Additional held frames must not retrigger.
        let output = render_frame(&ctx, &mut app, &setter, base_input(size));
        assert_no_overflow(&output, size);
        engine.drain_ui_commands();
        assert_eq!(engine.active_voice_count(), 1, "holding must not retrigger");

        // Release.
        let mut input = base_input(size);
        input.events.push(egui::Event::PointerMoved(pos));
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        let output = render_frame(&ctx, &mut app, &setter, input);
        assert_no_overflow(&output, size);
        engine.drain_ui_commands();
        for _ in 0..64 {
            let mut left = [0.0_f32; 1024];
            let mut right = [0.0_f32; 1024];
            engine.render(&mut left, &mut right, 1024);
        }
        assert_eq!(
            engine.active_voice_count(),
            0,
            "release must stop the audition note"
        );
    }

    #[test]
    fn scaled_canvas_hit_testing_matches_the_transformed_keyboard() {
        let (mut app, shared, gui) = app();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let size = vec2(1920.0, 1003.0);
        let transform = canvas_transform(Rect::from_min_size(Pos2::ZERO, size));
        assert!((transform.scaling - 1.432_857).abs() < 0.01);

        // First white key of the keyboard in design coordinates.
        let design_pos = pos2(148.0 + (944.0 / 14.0) * 0.5, 680.0);
        let screen_pos = transform.mul_pos(design_pos);

        let mut hover = base_input(size);
        hover.events.push(egui::Event::PointerMoved(screen_pos));
        let output = render_frame(&ctx, &mut app, &setter, hover);
        assert_no_overflow(&output, size);
        assert_eq!(ctx.zoom_factor(), 1.0);
        let applied = ctx
            .layer_transform_to_global(canvas_layer_id())
            .expect("canvas layer transform is installed");
        assert!((applied.scaling - transform.scaling).abs() < 1.0e-4);
        assert!((applied.translation - transform.translation).length() < 1.0e-3);

        let mut press = base_input(size);
        press.events.push(egui::Event::PointerButton {
            pos: screen_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        let output = render_frame(&ctx, &mut app, &setter, press);
        assert_no_overflow(&output, size);

        let output = render_frame(&ctx, &mut app, &setter, base_input(size));
        assert_no_overflow(&output, size);

        let mut engine = crate::dsp::engine::Engine::new(shared.clone());
        engine.prepare(48_000.0, 512);
        engine.set_params(crate::NoctyraParams::default().snapshot());
        engine.drain_ui_commands();
        assert_eq!(engine.active_voice_count(), 1);
        assert_eq!(engine.voice_note(0), Some(48));

        let mut release = base_input(size);
        release.events.push(egui::Event::PointerButton {
            pos: screen_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        let output = render_frame(&ctx, &mut app, &setter, release);
        assert_no_overflow(&output, size);
        engine.drain_ui_commands();
        for _ in 0..64 {
            let mut left = [0.0_f32; 1024];
            let mut right = [0.0_f32; 1024];
            engine.render(&mut left, &mut right, 1024);
        }
        assert_eq!(engine.active_voice_count(), 0);
    }

    #[test]
    fn popovers_render_scaled_at_large_and_small_viewports() {
        for size in [vec2(1920.0, 1003.0), vec2(700.0, 500.0)] {
            for panel in [
                Popover::Arp,
                Popover::Reverb,
                Popover::Unison,
                Popover::Mod,
                Popover::DriveEq,
            ] {
                let (mut app, _shared, gui) = app();
                let setter = gui.param_setter();
                app.popover = Some(panel);
                let ctx = egui::Context::default();
                theme::apply_theme(&ctx);
                let output = render_frame(&ctx, &mut app, &setter, base_input(size));
                assert_no_overflow(&output, size);
                assert_tessellates(&ctx, &output);
                assert_eq!(ctx.zoom_factor(), 1.0);
            }
        }
    }

    #[test]
    fn all_displayed_parameters_are_wired_to_stable_ids() {
        let params = NoctyraParams::default();
        let ids: Vec<String> = params
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        for expected in [
            "master_gain",
            "pitch_range",
            "portamento",
            "layer_mode",
            "layer_balance",
            "layer1_transpose",
            "layer2_transpose",
            "split_point",
            "ribbon",
            "at_cutoff",
            "at_vca",
            "at_vibrato",
            "velocity_sens",
            "brilliance",
            "chorus_rate",
            "chorus_depth",
            "chorus_mix",
            "tremolo_rate",
            "tremolo_depth",
            "oversample",
            "vco_a_wave",
            "vco_a_on",
            "vco_a_tune",
            "vco_a_fine",
            "vco_a_pw",
            "vco_a_level",
            "vco_b_wave",
            "vco_b_on",
            "vco_b_tune",
            "vco_b_fine",
            "vco_b_pw",
            "vco_b_level",
            "sub_level",
            "sub_octave",
            "noise_level",
            "noise_pink",
            "ring_level",
            "hpf_cutoff",
            "hpf_res",
            "lpf_cutoff",
            "lpf_res",
            "filter_drive",
            "filter_env_amt",
            "filter_kbd",
            "fenv_il",
            "fenv_al",
            "fenv_a",
            "fenv_d",
            "fenv_s",
            "fenv_r",
            "aenv_a",
            "aenv_d",
            "aenv_s",
            "aenv_r",
            "l2_vco_a_wave",
            "l2_vco_b_level",
            "l2_sub_level",
            "l2_hpf_cutoff",
            "l2_lpf_res",
            "l2_filter_drive",
            "l2_fenv_a",
            "l2_aenv_a",
            "l2_at_cutoff",
            "l2_velocity_sens",
        ] {
            assert!(
                ids.contains(&expected.to_owned()),
                "missing param {expected}"
            );
        }
    }

    fn assert_no_overflow(output: &egui::FullOutput, size: Vec2) {
        let allowed = Rect::from_min_size(pos2(0.0, 0.0), size).expand(2.0);
        for (index, clipped) in output.shapes.iter().enumerate() {
            if matches!(&clipped.shape, Shape::Noop) {
                continue;
            }
            if let Shape::Rect(rect) = &clipped.shape {
                if rect.fill.a() == 0 && (rect.stroke.width <= 0.0 || rect.stroke.color.a() == 0) {
                    continue;
                }
            }
            if let Shape::Text(text) = &clipped.shape {
                if text.galley.num_vertices == 0 || text.galley.num_indices == 0 {
                    continue;
                }
            }
            let bounds = clipped.shape.visual_bounding_rect();
            assert!(
                bounds.is_finite(),
                "non-finite shape {index} at {size:?}: {bounds:?} — {:?}",
                clipped.shape
            );
            if clipped.clip_rect.is_positive() {
                assert!(
                    allowed.contains_rect(clipped.clip_rect),
                    "clip {:?} escaped the {size:?} viewport",
                    clipped.clip_rect
                );
            }
        }
    }

    fn assert_tessellates(ctx: &egui::Context, output: &egui::FullOutput) {
        let primitives = ctx.tessellate(output.shapes.clone(), 1.0);
        assert!(!primitives.is_empty(), "editor tessellated to nothing");
        for primitive in primitives {
            if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                assert!(!mesh.indices.is_empty());
                for vertex in mesh.vertices {
                    assert!(vertex.pos.is_finite());
                }
            }
        }
    }

    // -- Headless PNG snapshot -------------------------------------------------

    #[test]
    #[ignore = "writes design/editor-real.png; run with --ignored"]
    fn render_design_snapshot() {
        write_snapshot(vec2(DESIGN_W, DESIGN_H), "editor-real.png");
        write_snapshot(vec2(1920.0, 1003.0), "editor-real-1920x1003.png");
    }

    fn write_snapshot(size: Vec2, filename: &str) {
        use std::collections::HashMap;
        use std::io::BufWriter;

        let params = Arc::new(NoctyraParams::default());
        let shared = SharedState::new();
        // Seed the performance display so the voice LEDs / aftertouch bars read
        // like the approved mockup.
        for (index, note) in [52_u8, 59, 64, 67].iter().enumerate() {
            shared.voice_notes[index].store(*note as u32 + 1, Ordering::Relaxed);
        }
        for (index, pressure) in [0.0_f32, 0.55, 0.92, 0.18].iter().enumerate() {
            shared.voice_pressure[index].store(pressure.to_bits(), Ordering::Relaxed);
        }
        shared.active_voices.store(4, Ordering::Relaxed);
        shared.set_cpu(9.0);
        shared
            .peak_left
            .store(0.72_f32.to_bits(), Ordering::Relaxed);
        shared
            .peak_right
            .store(0.61_f32.to_bits(), Ordering::Relaxed);

        let mut app = NoctyraApp::new(params, shared);
        let gui = GuiContext::new(Arc::new(DummyGuiContext));
        app.gui = Some(gui.clone());
        let setter = gui.param_setter();
        app.apply_preset(0, &setter);
        set_bool(&setter, &app.params.arp_on, true);
        set_i32(&setter, &app.params.arp_rate, 3);
        set_i32(&setter, &app.params.arp_mode, 0);
        set_bool(&setter, &app.params.reverb_on, true);
        set_i32(&setter, &app.params.reverb_mode, 1);
        set_f32(&setter, &app.params.reverb_mix, 0.28);
        set_i32(&setter, &app.params.unison_voices, 5);
        set_f32(&setter, &app.params.unison_detune, 18.0);
        set_i32(&setter, &app.params.lpf_slope, 24);
        set_f32(&setter, &app.params.sat_amount, 0.18);
        set_f32(&setter, &app.params.eq_high_db, 1.5);
        set_f32(&setter, &app.params.stereo_width, 1.15);
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let mut textures: HashMap<egui::TextureId, ColorImage> = HashMap::new();
        let mut last_primitives = Vec::new();
        for frame in 0..3 {
            let mut input = base_input(size);
            input.time = Some(frame as f64 * 0.05);
            let output = render_frame_raw(&ctx, &mut app, &setter, input);
            apply_textures(&mut textures, &output.textures_delta);
            last_primitives = ctx.tessellate(output.shapes, 1.0);
        }

        let width = size.x.round() as usize;
        let height = size.y.round() as usize;
        let mut pixels = vec![0u8; width * height * 4];
        // Opaque background.
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0x0B, 0x07, 0x14, 0xFF]);
        }
        rasterize(&mut pixels, width, height, &last_primitives, &textures);

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("design")
            .join(filename);
        let file = std::fs::File::create(&path).expect("create snapshot");
        let mut encoder = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(&pixels).expect("png pixels");
        println!("wrote {}", path.display());
    }

    fn apply_textures(
        textures: &mut std::collections::HashMap<egui::TextureId, ColorImage>,
        delta: &egui::TexturesDelta,
    ) {
        for (id, image_deltas) in &delta.set {
            for image_delta in image_deltas {
                let egui::ImageData::Color(image) = &image_delta.image;
                match image_delta.pos {
                    None => {
                        textures.insert(*id, (**image).clone());
                    }
                    Some([x, y]) => {
                        if let Some(target) = textures.get_mut(id) {
                            for row in 0..image.size[1] {
                                for col in 0..image.size[0] {
                                    let tx = x + col;
                                    let ty = y + row;
                                    if tx < target.size[0] && ty < target.size[1] {
                                        target.pixels[ty * target.size[0] + tx] =
                                            image.pixels[row * image.size[0] + col];
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn rasterize(
        pixels: &mut [u8],
        width: usize,
        height: usize,
        primitives: &[egui::ClippedPrimitive],
        textures: &std::collections::HashMap<egui::TextureId, ColorImage>,
    ) {
        for clipped in primitives {
            let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            let texture = textures.get(&mesh.texture_id);
            let clip = clipped.clip_rect;
            for triangle in mesh.indices.chunks_exact(3) {
                let v0 = &mesh.vertices[triangle[0] as usize];
                let v1 = &mesh.vertices[triangle[1] as usize];
                let v2 = &mesh.vertices[triangle[2] as usize];
                let area = edge(v0.pos, v1.pos, v2.pos);
                if area.abs() < 1.0e-6 {
                    continue;
                }
                let min_x = v0
                    .pos
                    .x
                    .min(v1.pos.x)
                    .min(v2.pos.x)
                    .floor()
                    .max(clip.left());
                let max_x = v0
                    .pos
                    .x
                    .max(v1.pos.x)
                    .max(v2.pos.x)
                    .ceil()
                    .min(clip.right());
                let min_y = v0.pos.y.min(v1.pos.y).min(v2.pos.y).floor().max(clip.top());
                let max_y = v0
                    .pos
                    .y
                    .max(v1.pos.y)
                    .max(v2.pos.y)
                    .ceil()
                    .min(clip.bottom());
                for y in min_y.max(0.0) as usize..max_y.min(height as f32) as usize {
                    for x in min_x.max(0.0) as usize..max_x.min(width as f32) as usize {
                        let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = edge(v1.pos, v2.pos, p) / area;
                        let w1 = edge(v2.pos, v0.pos, p) / area;
                        let w2 = edge(v0.pos, v1.pos, p) / area;
                        if w0 < -0.0001 || w1 < -0.0001 || w2 < -0.0001 {
                            continue;
                        }
                        let uv = pos2(
                            v0.uv.x * w0 + v1.uv.x * w1 + v2.uv.x * w2,
                            v0.uv.y * w0 + v1.uv.y * w1 + v2.uv.y * w2,
                        );
                        let color = color_lerp(v0.color, v1.color, v2.color, w0, w1, w2);
                        let texel = texture
                            .map(|image| sample_texture(image, uv.x, uv.y))
                            .unwrap_or([255, 255, 255, 255]);
                        let src = [
                            (color[0] as u16 * texel[0] as u16 / 255) as u8,
                            (color[1] as u16 * texel[1] as u16 / 255) as u8,
                            (color[2] as u16 * texel[2] as u16 / 255) as u8,
                            (color[3] as u16 * texel[3] as u16 / 255) as u8,
                        ];
                        blend(&mut pixels[(y * width + x) * 4..][..4], src);
                    }
                }
            }
        }
    }

    fn edge(a: Pos2, b: Pos2, c: Pos2) -> f32 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    }

    fn color_lerp(c0: Color32, c1: Color32, c2: Color32, w0: f32, w1: f32, w2: f32) -> [u8; 4] {
        let channel = |a: u8, b: u8, c: u8| {
            ((a as f32 * w0 + b as f32 * w1 + c as f32 * w2).clamp(0.0, 255.0)) as u8
        };
        [
            channel(c0.r(), c1.r(), c2.r()),
            channel(c0.g(), c1.g(), c2.g()),
            channel(c0.b(), c1.b(), c2.b()),
            channel(c0.a(), c1.a(), c2.a()),
        ]
    }

    fn sample_texture(image: &ColorImage, u: f32, v: f32) -> [u8; 4] {
        let x = (u.clamp(0.0, 1.0) * (image.size[0].saturating_sub(1)) as f32).round() as usize;
        let y = (v.clamp(0.0, 1.0) * (image.size[1].saturating_sub(1)) as f32).round() as usize;
        let color = image.pixels[y * image.size[0] + x];
        [color.r(), color.g(), color.b(), color.a()]
    }

    fn blend(dst: &mut [u8], src: [u8; 4]) {
        let alpha = src[3] as f32 / 255.0;
        for channel in 0..3 {
            dst[channel] =
                (src[channel] as f32 * alpha + dst[channel] as f32 * (1.0 - alpha)) as u8;
        }
        dst[3] = 255;
    }
}
