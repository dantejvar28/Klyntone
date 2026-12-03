//! 1100 × 700 gallery that exercises every shared widget.
//!
//! The gallery is intentionally headless: it only needs an egui `Ui`, so the
//! editor can embed it as a reference screen and the test suite can render it
//! without a window or an audio device.

use egui::{Align, Align2, Color32, Id, Layout, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use crate::paint;
use crate::theme::{
    Accent, accent, font_data, font_ui_semibold, palette, radius, spacing, with_alpha,
};
use crate::widgets::{
    AftertouchBars, GlowPanel, Knob, NeonButton, NeonSlider, NeonTag, PianoKeyboard, Ribbon,
    Segmented, StereoMeter, SynthwaveBackdrop, VoiceLeds,
    panel::{preset_box, wordmark},
};

/// Notes used to illustrate the eight voice LEDs.
const VOICE_NOTES: [usize; 8] = [60, 64, 67, 72, 76, 79, 84, 88];

#[derive(Clone, Copy)]
struct DemoState {
    cutoff: f32,
    resonance: f32,
    env_amount: f32,
    tune_a: f32,
    fine_a: f32,
    pwm_a: f32,
    tune_b: f32,
    fine_b: f32,
    pwm_b: f32,
    mix_a: f32,
    mix_b: f32,
    attack: f32,
    release: f32,
    lfo_rate: f32,
    gain: f32,
    brilliance: f32,
    fx_rate: f32,
    fx_depth: f32,
    preset: usize,
    waveform_a: usize,
    filter_mode: usize,
    lfo_mode: usize,
    ribbon: f32,
    active: [bool; 128],
    pressure: [f32; 8],
}

impl Default for DemoState {
    fn default() -> Self {
        let mut active = [false; 128];
        active[60] = true;
        active[64] = true;
        active[67] = true;
        let mut pressure = [0.0; 8];
        pressure[1] = 0.55;
        pressure[2] = 0.92;
        pressure[3] = 0.18;
        Self {
            cutoff: 2400.0,
            resonance: 38.0,
            env_amount: 62.0,
            tune_a: 0.0,
            fine_a: 4.0,
            pwm_a: 42.0,
            tune_b: -7.0,
            fine_b: -6.0,
            pwm_b: 58.0,
            mix_a: 92.0,
            mix_b: 78.0,
            attack: 0.85,
            release: 2.4,
            lfo_rate: 5.2,
            gain: -4.5,
            brilliance: 6.2,
            fx_rate: 0.42,
            fx_depth: 68.0,
            preset: 0,
            waveform_a: 0,
            filter_mode: 0,
            lfo_mode: 1,
            ribbon: 0.16,
            active,
            pressure,
        }
    }
}

/// Renders the reference gallery and returns its canvas rect.
pub fn gallery(ui: &mut Ui) -> Rect {
    let canvas = Rect::from_min_size(
        ui.max_rect().min,
        vec2(spacing::WINDOW_W, spacing::WINDOW_H),
    );
    let _ = ui.allocate_exact_size(canvas.size(), Sense::hover());
    let id = Id::unique("klyntone-noctyra-demo");
    let mut state = ui
        .data(|data| data.get_temp::<DemoState>(id))
        .unwrap_or_default();

    // Backdrop and chrome.
    SynthwaveBackdrop::new().paint(ui.painter(), canvas);
    let header = Rect::from_min_size(canvas.min, vec2(canvas.width(), 64.0));
    paint::vertical_gradient(
        ui.painter(),
        header,
        &[
            (0.0, with_alpha(palette::PANEL_TOP, 245)),
            (1.0, with_alpha(palette::PANEL_BOTTOM, 245)),
        ],
    );
    paint::horizontal_gradient(
        ui.painter(),
        Rect::from_min_size(
            pos2(header.left(), header.bottom() - 1.0),
            vec2(header.width(), 1.0),
        ),
        &[
            (0.0, with_alpha(palette::CYAN, 90)),
            (0.45, with_alpha(palette::MAGENTA, 100)),
            (1.0, with_alpha(palette::PINK, 70)),
        ],
    );

    let origin = canvas.min;
    let offset = |x: f32, y: f32, w: f32, h: f32| {
        Rect::from_min_size(pos2(origin.x + x, origin.y + y), vec2(w, h))
    };

    // Header ---------------------------------------------------------------
    at(ui, offset(16.0, 9.0, 260.0, 48.0), |ui| {
        wordmark(ui, "NOCTYRA", "KLYNTONE // SYS");
    });
    at(ui, offset(288.0, 12.0, 360.0, 40.0), |ui| {
        let _ = preset_box(ui, "PAD", "Blade Pad", "PRESET 03 / 32");
    });

    at(ui, offset(666.0, 12.0, 210.0, 24.0), |ui| {
        let selected = state.preset;
        let mut next = selected;
        Segmented::new(
            "demo-preset",
            &["PAD", "BRASS", "STRINGS"],
            &|| selected,
            &mut |index| next = index,
        )
        .accent(accent::MAGENTA)
        .width(210.0)
        .show(ui);
        state.preset = next;
    });

    at(ui, offset(896.0, 14.0, 120.0, 14.0), |ui| {
        let active = state.active;
        let pressure = state.pressure;
        VoiceLeds::new(&|index| active[VOICE_NOTES[index]], &|index| {
            pressure[index]
        })
        .label(true)
        .show(ui);
    });

    at(ui, offset(1020.0, 14.0, 64.0, 18.0), |ui| {
        let _ = NeonTag::new("AT · MPE").accent(accent::AMBER).show(ui);
    });
    at(ui, offset(666.0, 42.0, 210.0, 14.0), |ui| {
        ui.label(
            egui::RichText::new("CPU 9%  ·  POLY 8  ·  2x OVS")
                .font(font_data(7.0))
                .color(palette::MUTED),
        );
    });

    // Left column ----------------------------------------------------------
    panel(
        ui,
        offset(16.0, 78.0, 304.0, 160.0),
        palette::CYAN,
        "VCO A",
        Some("SAW"),
        |ui| {
            ui.horizontal(|ui| {
                for (index, name) in ["SAW", "SQR", "PLS", "TRI"].iter().enumerate() {
                    let selected = state.waveform_a == index;
                    if NeonButton::new(("wave-a", index), name)
                        .selected(selected)
                        .size(vec2(58.0, 22.0))
                        .show(ui)
                        .clicked()
                    {
                        state.waveform_a = index;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                state.tune_a = demo_knob(
                    ui,
                    "tune-a",
                    "TUNE",
                    "st",
                    state.tune_a,
                    -12.0,
                    12.0,
                    0.0,
                    1,
                    40.0,
                    accent::CYAN,
                );
                state.fine_a = demo_knob(
                    ui,
                    "fine-a",
                    "FINE",
                    "ct",
                    state.fine_a,
                    -50.0,
                    50.0,
                    0.0,
                    0,
                    40.0,
                    accent::CYAN,
                );
                state.pwm_a = demo_knob(
                    ui,
                    "pwm-a",
                    "PWM",
                    "%",
                    state.pwm_a,
                    0.0,
                    100.0,
                    50.0,
                    0,
                    40.0,
                    accent::CYAN,
                );
            });
        },
    );

    panel(
        ui,
        offset(16.0, 246.0, 304.0, 160.0),
        palette::MAGENTA,
        "VCO B",
        Some("PULSE"),
        |ui| {
            ui.horizontal(|ui| {
                for (index, name) in ["SAW", "SQR", "PLS", "TRI"].iter().enumerate() {
                    let selected = index == 2;
                    NeonButton::new(("wave-b", index), name)
                        .selected(selected)
                        .accent(accent::MAGENTA)
                        .size(vec2(58.0, 22.0))
                        .show(ui);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                state.tune_b = demo_knob(
                    ui,
                    "tune-b",
                    "TUNE",
                    "st",
                    state.tune_b,
                    -12.0,
                    12.0,
                    0.0,
                    1,
                    40.0,
                    accent::MAGENTA,
                );
                state.fine_b = demo_knob(
                    ui,
                    "fine-b",
                    "FINE",
                    "ct",
                    state.fine_b,
                    -50.0,
                    50.0,
                    0.0,
                    0,
                    40.0,
                    accent::MAGENTA,
                );
                state.pwm_b = demo_knob(
                    ui,
                    "pwm-b",
                    "PWM",
                    "%",
                    state.pwm_b,
                    0.0,
                    100.0,
                    50.0,
                    0,
                    40.0,
                    accent::MAGENTA,
                );
            });
        },
    );

    panel(
        ui,
        offset(16.0, 414.0, 304.0, 124.0),
        palette::MAGENTA,
        "MIXER",
        Some("RING A×B"),
        |ui| {
            state.mix_a = demo_slider(
                ui,
                "mix-a",
                "VCO A",
                "%",
                state.mix_a,
                0.0,
                100.0,
                0,
                ui.available_width(),
            );
            state.mix_b = demo_slider(
                ui,
                "mix-b",
                "VCO B",
                "%",
                state.mix_b,
                0.0,
                100.0,
                0,
                ui.available_width(),
            );
        },
    );

    // Center ---------------------------------------------------------------
    panel(
        ui,
        offset(332.0, 78.0, 470.0, 224.0),
        palette::CYAN,
        "FILTER BANK",
        Some("12 dB / OCT"),
        |ui| {
            ui.horizontal(|ui| {
                state.cutoff = demo_knob(
                    ui,
                    "cutoff",
                    "CUTOFF",
                    "Hz",
                    state.cutoff,
                    20.0,
                    20_000.0,
                    1_200.0,
                    0,
                    46.0,
                    accent::CYAN,
                );
                state.resonance = demo_knob(
                    ui,
                    "resonance",
                    "RES",
                    "%",
                    state.resonance,
                    0.0,
                    100.0,
                    0.0,
                    0,
                    46.0,
                    accent::CYAN,
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    let selected = state.filter_mode;
                    let mut next = selected;
                    Segmented::new(
                        "filter-mode",
                        &["LP", "HP", "BP"],
                        &|| selected,
                        &mut |index| next = index,
                    )
                    .width(150.0)
                    .accent(accent::CYAN)
                    .show(ui);
                    state.filter_mode = next;
                    ui.add_space(4.0);
                    let _ = NeonTag::new("CUT / RES").accent(accent::CYAN).show(ui);
                });
            });
            ui.add_space(2.0);
            state.env_amount = demo_slider(
                ui,
                "env-amount",
                "ENV AMOUNT",
                "%",
                state.env_amount,
                0.0,
                100.0,
                0,
                ui.available_width(),
            );
        },
    );

    panel(
        ui,
        offset(332.0, 310.0, 470.0, 230.0),
        palette::MAGENTA,
        "MODULATION",
        Some("ENV.02 // AMP"),
        |ui| {
            ui.horizontal(|ui| {
                let selected = state.lfo_mode;
                let mut next = selected;
                Segmented::new(
                    "lfo-mode",
                    &["LFO 1", "LFO 2", "S&H"],
                    &|| selected,
                    &mut |index| next = index,
                )
                .width(210.0)
                .accent(accent::MAGENTA)
                .show(ui);
                state.lfo_mode = next;
                ui.add_space(4.0);
                let _ = NeonTag::new("TRI / S&H").accent(accent::MAGENTA).show(ui);
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                state.lfo_rate = demo_knob(
                    ui,
                    "lfo-rate",
                    "RATE",
                    "Hz",
                    state.lfo_rate,
                    0.05,
                    20.0,
                    2.0,
                    2,
                    42.0,
                    accent::MAGENTA,
                );
                state.attack = demo_knob(
                    ui,
                    "attack",
                    "ATTACK",
                    "s",
                    state.attack,
                    0.0,
                    5.0,
                    0.1,
                    2,
                    42.0,
                    accent::MAGENTA,
                );
                state.release = demo_knob(
                    ui,
                    "release",
                    "RELEASE",
                    "s",
                    state.release,
                    0.0,
                    8.0,
                    1.0,
                    2,
                    42.0,
                    accent::MAGENTA,
                );
            });
            ui.add_space(2.0);
            state.env_amount = demo_slider(
                ui,
                "mod-amount",
                "MOD DEPTH",
                "%",
                state.env_amount,
                0.0,
                100.0,
                0,
                ui.available_width(),
            );
        },
    );

    // Right column ---------------------------------------------------------
    panel(
        ui,
        offset(814.0, 78.0, 266.0, 330.0),
        palette::MAGENTA,
        "MASTER",
        Some("STEREO OUT"),
        |ui| {
            ui.horizontal(|ui| {
                state.gain = demo_knob(
                    ui,
                    "gain",
                    "GAIN",
                    "dB",
                    state.gain,
                    -24.0,
                    6.0,
                    0.0,
                    1,
                    78.0,
                    accent::MAGENTA,
                );
                ui.add_space(10.0);
                StereoMeter::new(
                    "demo-meter",
                    (
                        (state.gain - 5.0).clamp(-60.0, 0.0),
                        (state.gain - 3.0).clamp(-60.0, 0.0),
                    ),
                )
                .height(132.0)
                .show(ui);
            });
            ui.add_space(2.0);
            state.brilliance = demo_slider(
                ui,
                "brilliance",
                "BRILLIANCE",
                "",
                state.brilliance,
                0.0,
                10.0,
                1,
                ui.available_width(),
            );
            ui.horizontal(|ui| {
                let _ = NeonTag::new("POLY 8").accent(accent::CYAN).show(ui);
                let _ = NeonTag::new("2x OVS").accent(accent::MAGENTA).show(ui);
            });
        },
    );

    panel(
        ui,
        offset(814.0, 416.0, 266.0, 124.0),
        palette::CYAN,
        "CHORUS / TREMOLO",
        Some("MOD FX"),
        |ui| {
            ui.horizontal(|ui| {
                state.fx_rate = demo_knob(
                    ui,
                    "fx-rate",
                    "RATE",
                    "Hz",
                    state.fx_rate,
                    0.05,
                    5.0,
                    0.5,
                    2,
                    34.0,
                    accent::CYAN,
                );
                state.fx_depth = demo_knob(
                    ui,
                    "fx-depth",
                    "DEPTH",
                    "%",
                    state.fx_depth,
                    0.0,
                    100.0,
                    40.0,
                    0,
                    34.0,
                    accent::CYAN,
                );
                ui.add_space(4.0);
                let _ = NeonTag::new("STEREO").accent(accent::CYAN).show(ui);
            });
        },
    );

    // Ribbon ---------------------------------------------------------------
    at(ui, offset(16.0, 548.0, 1068.0, 32.0), |ui| {
        ui.set_clip_rect(ui.max_rect());
        ui.label(
            egui::RichText::new("RIBBON")
                .font(font_ui_semibold(8.0))
                .color(palette::TEXT),
        );
        ui.label(
            egui::RichText::new("PITCH + GLIDE")
                .font(font_data(6.5))
                .color(palette::MUTED),
        );
    });
    at(ui, offset(100.0, 548.0, 984.0, 32.0), |ui| {
        let current = state.ribbon;
        let mut next = current;
        Ribbon::new("demo-ribbon", &|| current, &mut |value| next = value)
            .width(984.0)
            .show(ui);
        state.ribbon = next;
    });

    // Aftertouch -----------------------------------------------------------
    at(ui, offset(16.0, 586.0, 140.0, 18.0), |ui| {
        ui.label(
            egui::RichText::new("AFTERTOUCH / VOZ")
                .font(font_ui_semibold(8.0))
                .color(palette::TEXT),
        );
    });
    at(ui, offset(156.0, 586.0, 200.0, 18.0), |ui| {
        let pressure = state.pressure;
        AftertouchBars::new(&|index| pressure[index])
            .cycle(true)
            .show(ui);
    });
    at(ui, offset(380.0, 586.0, 400.0, 18.0), |ui| {
        ui.label(
            egui::RichText::new("AT → CUTOFF 32 · VCA 22 · VIB 12")
                .font(font_data(7.0))
                .color(palette::MUTED),
        );
    });

    // Keyboard -------------------------------------------------------------
    wheel(ui, offset(16.0, 612.0, 40.0, 68.0), 0.12);
    wheel(ui, offset(70.0, 612.0, 40.0, 68.0), 0.46);
    at(ui, offset(130.0, 612.0, 954.0, 76.0), |ui| {
        let visual = state.active;
        let mut active = state.active;
        let mut pressure = state.pressure;
        {
            let mut on_event = |event: crate::widgets::NoteEvent| match event {
                crate::widgets::NoteEvent::On { note, .. } => {
                    active[note as usize] = true;
                    let voice = note as usize % 8;
                    pressure[voice] = 0.75;
                }
                crate::widgets::NoteEvent::Off { note } => {
                    active[note as usize] = false;
                }
            };
            PianoKeyboard::new(
                "demo-keyboard",
                48,
                &|note| visual[note as usize],
                &mut on_event,
            )
            .width(954.0)
            .height(76.0)
            .show(ui);
        }
        state.active = active;
        state.pressure = pressure;
    });

    at(ui, offset(16.0, 692.0, 400.0, 8.0), |ui| {
        ui.label(
            egui::RichText::new("C3 – B4")
                .font(font_data(6.5))
                .color(palette::DIM),
        );
    });

    ui.data_mut(|data| data.insert_temp(id, state));
    canvas
}

fn panel(
    ui: &mut Ui,
    rect: Rect,
    border: Color32,
    title: &str,
    meta: Option<&str>,
    add: impl FnOnce(&mut Ui),
) {
    at(ui, rect, |ui| {
        let mut card = GlowPanel::new(border).size(rect.size()).title(title);
        if let Some(meta) = meta {
            card = card.meta(meta);
        }
        card.show(ui, add);
    });
}

fn at(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let _ = ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            add(ui);
        },
    );
}

fn demo_knob(
    ui: &mut Ui,
    id: &'static str,
    label: &'static str,
    unit: &'static str,
    value: f32,
    min: f32,
    max: f32,
    default: f32,
    decimals: usize,
    size: f32,
    accent: Accent,
) -> f32 {
    let current = value;
    let mut next = value;
    Knob::new(id, &|| current, &mut |changed| next = changed)
        .range(min, max)
        .default_value(default)
        .label(label)
        .unit(unit)
        .decimals(decimals)
        .size(size)
        .accent(accent)
        .show(ui);
    next
}

fn demo_slider(
    ui: &mut Ui,
    id: &'static str,
    label: &'static str,
    unit: &'static str,
    value: f32,
    min: f32,
    max: f32,
    decimals: usize,
    width: f32,
) -> f32 {
    let current = value;
    let mut next = value;
    NeonSlider::new(id, &|| current, &mut |changed| next = changed)
        .range(min, max)
        .label(label)
        .unit(unit)
        .decimals(decimals)
        .width(width)
        .show(ui);
    next
}

fn wheel(ui: &mut Ui, rect: Rect, value: f32) {
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    painter.rect_filled(rect, radius::CONTROL, palette::WELL);
    painter.rect_stroke(
        rect,
        radius::CONTROL,
        Stroke::new(1.0, palette::LINE),
        egui::StrokeKind::Inside,
    );
    let travel = (rect.height() - 22.0).max(4.0);
    let handle = Rect::from_center_size(
        pos2(
            rect.center().x,
            rect.top() + 11.0 + travel * (1.0 - value.clamp(0.0, 1.0)),
        ),
        vec2(rect.width() - 8.0, 12.0),
    );
    painter.rect_filled(handle, 4, palette::TEXT);
    painter.line_segment(
        [handle.left_center(), handle.right_center()],
        Stroke::new(1.0, with_alpha(palette::INK, 120)),
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() + 2.0),
        Align2::CENTER_TOP,
        if value < 0.3 { "PITCH" } else { "MOD" },
        font_data(6.0),
        palette::MUTED,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    fn render(ctx: &Context, input: RawInput) -> (Rect, egui::FullOutput) {
        let mut canvas = Rect::NOTHING;
        let output = ctx.run_ui(input, |ui| {
            canvas = gallery(ui);
        });
        (canvas, output)
    }

    #[test]
    fn gallery_renders_at_1100x700_without_panics_or_overflow() {
        let ctx = Context::default();
        crate::theme::apply_theme(&ctx);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1100.0, 700.0))),
            ..Default::default()
        };

        let (canvas, mut output) = render(&ctx, input.clone());
        assert_eq!(canvas.size(), vec2(1100.0, 700.0));
        assert_shape_bounds(&output, canvas);
        assert_tessellates(&ctx, &output);
        output.textures_delta.clear();

        // Second frame exercises animations and stored widget state.
        let (canvas, mut output) = render(&ctx, input);
        assert_eq!(canvas.size(), vec2(1100.0, 700.0));
        assert_shape_bounds(&output, canvas);
        assert_tessellates(&ctx, &output);
        output.textures_delta.clear();
    }

    fn assert_tessellates(ctx: &Context, output: &egui::FullOutput) {
        let primitives = ctx.tessellate(output.shapes.clone(), 1.0);
        assert!(!primitives.is_empty(), "the gallery tessellated to nothing");
        for primitive in primitives {
            if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                assert!(!mesh.indices.is_empty());
                for vertex in mesh.vertices {
                    assert!(
                        vertex.pos.is_finite(),
                        "tessellation produced a non-finite vertex"
                    );
                }
            }
        }
    }

    fn assert_shape_bounds(output: &egui::FullOutput, canvas: Rect) {
        let allowed = canvas.expand(2.0);
        for clipped in &output.shapes {
            let bounds = clipped.shape.visual_bounding_rect();
            assert!(
                bounds.is_finite(),
                "a shape produced a non-finite bounding rect: {bounds:?}"
            );
            if clipped.clip_rect.is_positive() {
                assert!(
                    allowed.contains_rect(clipped.clip_rect),
                    "clip {:?} escaped the 1100x700 canvas",
                    clipped.clip_rect
                );
            }
        }
    }
}
