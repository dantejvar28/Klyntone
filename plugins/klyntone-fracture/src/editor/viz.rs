//! Vector visualizers derived from parameters and telemetry.
#![allow(dead_code)]
//!
//! None of these read the audio buffer or take a lock. Shapes are deterministic
//! and are painted as line segments, so no point buffers are allocated per
//! frame. At 30 fps the cost stays well below the 4 ms UI budget.

use egui::{
    Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};

use klyntone_plugin_common::widgets::StereoMeter;

use crate::params::PARAM_COUNT;
use crate::theme::{self, palette, radius};

use super::kit::{
    Canvas, ParamStore, at, card, hash01, mono, mono_center, mono_right, norm, on, plain, scanlines,
};
use super::state::UiState;

/// Waveform sample for `df_wave` at phase `t` in `0..1`.
pub fn wave_sample(wave: i32, t: f32, pulse_width: f32, fracture: f32, fold: f32) -> f32 {
    let t = t.rem_euclid(1.0);
    let raw = match wave {
        1 => {
            if t < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        2 => {
            if t < pulse_width.clamp(0.05, 0.95) {
                1.0
            } else {
                -1.0
            }
        }
        3 => 1.0 - 4.0 * (t - 0.5).abs(),
        4 => (t * std::f32::consts::TAU).sin(),
        5 => {
            let break_at = 0.25 + fracture * 0.5;
            if t < break_at {
                2.0 * (t / break_at) - 1.0
            } else {
                let u = (t - break_at) / (1.0 - break_at);
                1.0 - 2.0 * u * u
            }
        }
        _ => 2.0 * t - 1.0,
    };
    if fold > 0.001 {
        (raw * (1.0 + fold * 5.0)).sin()
    } else {
        raw
    }
}

fn well(ui: &Ui, rect: Rect, state: &UiState, accent: Color32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::WELL, palette::WELL);
    if !state.reduced_motion {
        scanlines(ui, rect, accent);
    }
    painter.rect_stroke(
        rect,
        radius::WELL,
        Stroke::new(1.0, theme::with_alpha(accent, 70)),
        StrokeKind::Inside,
    );
}

fn plot(ui: &Ui, rect: Rect, samples: usize, color: Color32, width: f32, f: impl Fn(f32) -> f32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let mut previous: Option<Pos2> = None;
    let count = samples.max(2);
    for index in 0..count {
        let t = index as f32 / (count - 1) as f32;
        let value = f(t).clamp(-1.4, 1.4);
        let point = pos2(
            rect.left() + t * rect.width(),
            rect.center().y - value * rect.height() * 0.42,
        );
        if let Some(last) = previous {
            painter.line_segment([last, point], Stroke::new(width, color));
        }
        previous = Some(point);
    }
}

fn event_ticks(ui: &Ui, rect: Rect, store: &ParamStore, color: Color32) {
    let shared = store.shared();
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    for voice in 0..16 {
        if shared.voice_mask(voice) != 0 {
            let x = rect.left() + rect.width() * (voice as f32 + 0.5) / 16.0;
            painter.line_segment(
                [pos2(x, rect.top() + 8.0), pos2(x, rect.bottom() - 8.0)],
                Stroke::new(1.0, theme::with_alpha(color, 80)),
            );
        }
    }
}

/// MAIN temporal field: a gravitational-lens console over the waveform.
///
/// The black hole, accretion disk, photon ring, curved spacetime grid and
/// clock are painted from primitives only. The animation is a pure function
/// of time and parameters, so `reduce_motion` simply freezes the clock.
pub fn temporal_field(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    card(
        ui,
        rect,
        palette::CYAN,
        "TEMPORAL FIELD",
        Some("GRAVITATIONAL LENS · CLOCK DILATION · TC RING"),
        false,
        |ui| {
            let body = Rect::from_min_size(
                pos2(rect.left() + 10.0, rect.top() + 32.0),
                vec2(rect.width() - 20.0, rect.height() - 42.0),
            );
            well(ui, body, state, palette::CYAN);
            let stats_w = 116.0;
            let stats = Rect::from_min_max(pos2(body.right() - stats_w, body.top()), body.max);
            let field = Rect::from_min_max(body.min, pos2(stats.left() - 6.0, body.max.y));

            let wave = plain(store, "df_wave").round() as i32;
            let pulse_width = plain(store, "df_pulse_width");
            let fracture = plain(store, "df_fracture");
            let fold = plain(store, "df_fold");
            let phase = plain(store, "df_phase");
            let detune = plain(store, "df_detune") / 50.0;
            let collapse = (plain(store, "tc_amount") * 0.70
                + plain(store, "macro_collapse") * 0.30)
                .clamp(0.0, 1.0);
            let freeze_amount = plain(store, "tc_freeze_amount");
            let frozen = on(store, "tc_freeze") || store.shared().freeze_active();
            let pitch_drift = plain(store, "tc_pitch_drift");
            let feedback = plain(store, "tc_feedback");
            let tm_rate = (plain(store, "tm_rate_hz") / 20.0).clamp(0.0, 1.0);
            let routing = plain(store, "tc_routing").round() as i32;
            let raw_time = ui.ctx().input(|input| input.time) as f32;
            let anim = if state.reduced_motion || frozen {
                0.0
            } else {
                raw_time
            };
            let spin = anim * (0.30 + collapse * 1.25 + tm_rate * 0.55);
            let pulse = if state.reduced_motion || frozen {
                0.5
            } else {
                0.5 + 0.5 * (anim * (0.8 + tm_rate * 2.4) + collapse * 4.0).sin()
            };
            let dilation = 1.0 + collapse * 1.4 + freeze_amount * 0.2;
            let lens = 0.55 + collapse * 1.8 + feedback * 0.7;
            let disk_speed = 0.22 + collapse * 1.35 + tm_rate * 0.65;

            // Layout: waveform on the left, lens on the right, stats column.
            let wave_w = field.width() * 0.52;
            let wave_rect = Rect::from_min_size(
                pos2(field.left() + 8.0, field.top() + 18.0),
                vec2(wave_w - 16.0, field.height() - 58.0),
            );
            let black = Rect::from_min_max(
                pos2(wave_rect.right() + 10.0, field.top() + 4.0),
                pos2(field.right() - 2.0, field.bottom() - 4.0),
            );
            let hole_center = pos2(black.left() + black.width() * 0.58, black.center().y + 2.0);
            let hole_r = (black.height() * 0.195).clamp(24.0, 42.0);
            let disk_rx = (black.width() * 0.42).min(black.height() * 1.15);
            let disk_ry = disk_rx * 0.30;
            let rotation = -0.31;

            let painter = ui.painter().with_clip_rect(field.intersect(ui.clip_rect()));
            draw_stars(&painter, field, hole_center, hole_r);
            draw_spacetime_grid(
                &painter,
                field,
                hole_center,
                hole_r,
                lens * (0.9 + pulse * 0.2),
            );
            draw_lensing_arcs(&painter, hole_center, hole_r, collapse, pulse, frozen);
            draw_accretion_disk(
                &painter,
                hole_center,
                disk_rx,
                disk_ry,
                rotation,
                spin,
                disk_speed,
                frozen,
                collapse,
                pitch_drift,
            );
            // Event horizon and photon ring sit on top of the back half.
            painter.circle_filled(hole_center, hole_r, Color32::BLACK);
            painter.circle_stroke(
                hole_center,
                hole_r + 1.0,
                Stroke::new(1.0, theme::with_alpha(palette::VIOLET, 120)),
            );
            painter.circle_filled(hole_center, hole_r * 0.86, Color32::from_rgb(0, 0, 0));
            let ring_color = if frozen {
                palette::AMBER
            } else {
                palette::CYAN_LIGHT
            };
            painter.circle_stroke(
                hole_center,
                hole_r + 2.0,
                Stroke::new(5.0, theme::with_alpha(ring_color, 34)),
            );
            painter.circle_stroke(hole_center, hole_r + 2.0, Stroke::new(1.6, ring_color));
            painter.circle_stroke(
                hole_center,
                hole_r + 4.2 + pulse * 1.4,
                Stroke::new(1.0, theme::with_alpha(ring_color, 70)),
            );
            // Foreground lensed arc crossing in front of the horizon.
            draw_ellipse_arc(
                &painter,
                hole_center,
                hole_r * 0.94,
                hole_r * 0.34,
                rotation,
                0.04,
                std::f32::consts::PI - 0.04,
                theme::with_alpha(palette::AMBER_LIGHT, 235),
                2.8,
                40,
            );
            draw_ellipse_arc(
                &painter,
                hole_center,
                hole_r * 1.16,
                hole_r * 0.46,
                rotation,
                0.08,
                std::f32::consts::PI - 0.08,
                theme::with_alpha(palette::CYAN_LIGHT, 190),
                1.6,
                40,
            );

            // Redshift / blueshift annotations around the hole.
            mono(
                ui,
                Canvas::new(),
                black.left() + 12.0,
                black.top() + 22.0,
                format!("BLUESHIFT +{:.0}%", (1.0 - pitch_drift) * 18.0),
                6.0,
                palette::CYAN_LIGHT,
            );
            mono_right(
                ui,
                Canvas::new(),
                black.right() - 12.0,
                black.top() + 22.0,
                format!("REDSHIFT +{:.0}%", pitch_drift * 32.0),
                6.0,
                palette::MAGENTA_LIGHT,
            );
            // Light ray from the disk to the label side.
            let ray_start = hole_center + vec2(-hole_r * 1.4, -hole_r * 0.7);
            let ray_end = pos2(black.left() + 24.0, black.top() + 32.0);
            painter.line_segment(
                [ray_start, ray_end],
                Stroke::new(1.0, theme::with_alpha(palette::CYAN, 70)),
            );

            draw_wave_panel(
                ui,
                wave_rect,
                store,
                state,
                anim,
                collapse,
                frozen,
                wave,
                pulse_width,
                fracture,
                fold,
                phase,
                detune,
            );

            draw_stats_column(
                ui, stats, store, collapse, dilation, frozen, routing, anim, pulse,
            );

            if frozen {
                mono_center(
                    ui,
                    Canvas::new(),
                    black.center().x,
                    black.bottom() - 6.0,
                    "FROZEN · CLOCK STOPPED",
                    6.5,
                    palette::AMBER,
                );
            } else {
                mono_center(
                    ui,
                    Canvas::new(),
                    black.center().x,
                    black.bottom() - 6.0,
                    format!(
                        "CLOCK DILATION {dilation:.2}× · {:.1} FPS",
                        if state.reduced_motion { 10.0 } else { 30.0 }
                    ),
                    6.0,
                    palette::MUTED,
                );
            }
        },
    );
}

fn draw_stars(painter: &egui::Painter, field: Rect, hole: Pos2, hole_r: f32) {
    for index in 0..84u32 {
        let x = field.left() + hash01(index.wrapping_mul(2).wrapping_add(1)) * field.width();
        let y = field.top() + hash01(index.wrapping_mul(2).wrapping_add(2)) * field.height();
        let point = pos2(x, y);
        if (point - hole).length() < hole_r + 14.0 {
            continue;
        }
        let alpha = 28 + (hash01(index.wrapping_mul(3).wrapping_add(7)) * 64.0) as u8;
        let radius = 0.7 + hash01(index.wrapping_mul(5).wrapping_add(3)) * 1.3;
        painter.circle_filled(point, radius, theme::with_alpha(palette::MIST, alpha));
    }
}

fn draw_spacetime_grid(
    painter: &egui::Painter,
    field: Rect,
    hole: Pos2,
    hole_r: f32,
    strength: f32,
) {
    let sigma = (hole_r * 3.2).max(60.0);
    let color_v = theme::with_alpha(palette::CYAN, 40);
    let color_h = theme::with_alpha(palette::MAGENTA, 28);
    let columns = 18;
    for column in 0..=columns {
        let base_x = field.left() + field.width() * column as f32 / columns as f32;
        let mut previous: Option<Pos2> = None;
        for step in 0..=22 {
            let y = field.top() + field.height() * step as f32 / 22.0;
            let dx = base_x - hole.x;
            let dy = y - hole.y;
            let g = (-(dx * dx + dy * dy) / (sigma * sigma)).exp();
            let x = base_x - dx.signum() * g * strength * 16.0;
            let point = pos2(x, y);
            if let Some(last) = previous {
                painter.line_segment([last, point], Stroke::new(1.0, color_v));
            }
            previous = Some(point);
        }
    }
    let rows = 10;
    for row in 0..=rows {
        let base_y = field.top() + field.height() * row as f32 / rows as f32;
        let mut previous: Option<Pos2> = None;
        for step in 0..=26 {
            let x = field.left() + field.width() * step as f32 / 26.0;
            let dx = x - hole.x;
            let dy = base_y - hole.y;
            let g = (-(dx * dx + dy * dy) / (sigma * sigma)).exp();
            let y = base_y - dy.signum() * g * strength * 10.0;
            let point = pos2(x, y);
            if let Some(last) = previous {
                painter.line_segment([last, point], Stroke::new(1.0, color_h));
            }
            previous = Some(point);
        }
    }
}

fn draw_lensing_arcs(
    painter: &egui::Painter,
    hole: Pos2,
    hole_r: f32,
    collapse: f32,
    pulse: f32,
    frozen: bool,
) {
    let base = if frozen {
        palette::AMBER
    } else {
        palette::CYAN
    };
    for index in 0..3 {
        let radius = hole_r + 8.0 + index as f32 * 6.0;
        let color = theme::with_alpha(
            if index == 1 { palette::MAGENTA } else { base },
            90 - index as u8 * 16,
        );
        let start = -0.85 + collapse * 0.3 + pulse * 0.15;
        let end = start + 2.2 + index as f32 * 0.35;
        draw_arc_segments(painter, hole, radius, start, end, color, 1.0, 24);
    }
    // Two long, faint lensed rays.
    for (start, end, color) in [
        (
            pos2(hole.x - hole_r * 2.2, hole.y + hole_r * 1.1),
            pos2(hole.x + hole_r * 2.6, hole.y - hole_r * 1.2),
            theme::with_alpha(palette::CYAN, 50),
        ),
        (
            pos2(hole.x - hole_r * 2.7, hole.y - hole_r * 0.8),
            pos2(hole.x + hole_r * 2.2, hole.y + hole_r * 1.0),
            theme::with_alpha(palette::MAGENTA, 44),
        ),
    ] {
        painter.line_segment([start, end], Stroke::new(1.0, color));
    }
    // Wide gravitational-lens sweeps around the photon sphere.
    for (index, color) in [palette::CYAN, palette::MAGENTA, palette::AMBER]
        .into_iter()
        .enumerate()
    {
        let radius = hole_r * (1.75 + index as f32 * 0.45);
        draw_arc_segments(
            painter,
            hole,
            radius,
            -2.35 + index as f32 * 0.22,
            0.55,
            theme::with_alpha(color, 44 - index as u8 * 10),
            1.0,
            42,
        );
    }
    // Radial light rays escaping the lens.
    for index in 0..18u32 {
        let angle = index as f32 / 18.0 * std::f32::consts::TAU + 0.15;
        let inner = hole + vec2(angle.cos(), angle.sin()) * (hole_r * 1.15);
        let outer = hole + vec2(angle.cos(), angle.sin()) * (hole_r * (2.3 + hash01(index) * 1.2));
        painter.line_segment(
            [inner, outer],
            Stroke::new(
                1.0,
                theme::with_alpha(
                    if index % 3 == 0 {
                        palette::AMBER
                    } else {
                        palette::CYAN
                    },
                    26,
                ),
            ),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_accretion_disk(
    painter: &egui::Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    rotation: f32,
    spin: f32,
    speed: f32,
    frozen: bool,
    collapse: f32,
    pitch_drift: f32,
) {
    // Broad outer halo, then four thick relativistic bands. Fewer, thicker
    // rings read as a disk instead of a rainbow target.
    draw_ellipse_arc(
        painter,
        center,
        rx * 1.05,
        ry * 1.05,
        rotation,
        0.0,
        std::f32::consts::TAU,
        theme::with_alpha(palette::MAGENTA, 22),
        12.0,
        56,
    );
    let bands = [
        (1.00, palette::MAGENTA_DARK, 6.0),
        (0.91, palette::MAGENTA, 4.2),
        (0.80, palette::PINK, 5.2),
        (0.69, palette::AMBER, 6.0),
        (0.58, palette::CYAN_LIGHT, 3.4),
    ];
    for (factor, color, width) in bands {
        let band_rx = rx * factor * (1.0 + collapse * 0.05);
        let band_ry = ry * factor;
        draw_ellipse_arc(
            painter,
            center,
            band_rx,
            band_ry,
            rotation,
            0.0,
            std::f32::consts::TAU,
            theme::with_alpha(color, 46),
            width + 6.0,
            56,
        );
        draw_ellipse_arc(
            painter,
            center,
            band_rx,
            band_ry,
            rotation,
            0.0,
            std::f32::consts::TAU,
            color,
            width,
            56,
        );
    }
    // Moving hot streaks make the rotation legible without animating the
    // rotationally symmetric bands themselves.
    if !frozen {
        for (factor, color) in [(0.70, palette::AMBER_LIGHT), (0.58, palette::CYAN_LIGHT)] {
            let start = spin * (0.8 + factor) + factor * 3.0;
            draw_ellipse_arc(
                painter,
                center,
                rx * factor,
                ry * factor,
                rotation,
                start,
                start + 0.55,
                theme::with_alpha(color, 150),
                2.2,
                18,
            );
        }
    }
    // Relativistic bright spot with a short decaying trail.
    if !frozen {
        let angle = spin * (0.8 + speed) + 2.35;
        for trail in 0..7u32 {
            let a = angle - trail as f32 * 0.035;
            let point = ellipse_point(center, rx * 0.86, ry * 0.86, rotation, a);
            let alpha = 220u8.saturating_sub(trail as u8 * 30);
            painter.circle_filled(
                point,
                4.6 - trail as f32 * 0.4,
                theme::with_alpha(palette::AMBER_LIGHT, alpha),
            );
            if trail == 0 {
                painter.circle_filled(point, 11.0, theme::with_alpha(palette::AMBER, 38));
            }
        }
    }
    // Redshifted outer edge and blueshifted inner edge are tinted explicitly.
    let inner = ellipse_point(center, rx * 0.58, ry * 0.58, rotation, 0.6);
    painter.circle_filled(
        inner,
        4.0,
        theme::with_alpha(palette::CYAN_LIGHT, 90 + (pitch_drift * 80.0) as u8),
    );
}

fn ellipse_point(center: Pos2, rx: f32, ry: f32, rotation: f32, angle: f32) -> Pos2 {
    let (sin, cos) = angle.sin_cos();
    let x = cos * rx;
    let y = sin * ry;
    let (rsin, rcos) = rotation.sin_cos();
    center + vec2(x * rcos - y * rsin, x * rsin + y * rcos)
}

#[allow(clippy::too_many_arguments)]
fn draw_ellipse_arc(
    painter: &egui::Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    rotation: f32,
    start: f32,
    end: f32,
    color: Color32,
    width: f32,
    segments: usize,
) {
    let mut previous: Option<Pos2> = None;
    for index in 0..=segments {
        let t = index as f32 / segments as f32;
        let angle = start + (end - start) * t;
        let point = ellipse_point(center, rx, ry, rotation, angle);
        if let Some(last) = previous {
            painter.line_segment([last, point], Stroke::new(width, color));
        }
        previous = Some(point);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_arc_segments(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start: f32,
    end: f32,
    color: Color32,
    width: f32,
    segments: usize,
) {
    let mut previous: Option<Pos2> = None;
    for index in 0..=segments {
        let angle = start + (end - start) * index as f32 / segments as f32;
        let point = center + vec2(angle.cos(), angle.sin()) * radius;
        if let Some(last) = previous {
            painter.line_segment([last, point], Stroke::new(width, color));
        }
        previous = Some(point);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_wave_panel(
    ui: &Ui,
    wave_rect: Rect,
    store: &ParamStore,
    state: &UiState,
    anim: f32,
    collapse: f32,
    frozen: bool,
    wave: i32,
    pulse_width: f32,
    fracture: f32,
    fold: f32,
    phase: f32,
    detune: f32,
) {
    let painter = ui
        .painter()
        .with_clip_rect(wave_rect.expand(8.0).intersect(ui.clip_rect()));
    for index in 0..=8 {
        let x = wave_rect.left() + wave_rect.width() * index as f32 / 8.0;
        painter.line_segment(
            [pos2(x, wave_rect.top()), pos2(x, wave_rect.bottom())],
            Stroke::new(1.0, theme::with_alpha(palette::LINE, 70)),
        );
        mono_center(
            ui,
            Canvas::new(),
            x,
            wave_rect.bottom() + 9.0,
            format!("{:.2}", index as f32 * 0.25),
            5.8,
            palette::MUTED,
        );
    }
    painter.line_segment(
        [
            pos2(wave_rect.left(), wave_rect.center().y),
            pos2(wave_rect.right(), wave_rect.center().y),
        ],
        Stroke::new(1.0, theme::with_alpha(palette::LINE_BRIGHT, 100)),
    );
    plot_glow(&painter, wave_rect, 300, palette::CYAN, 1.7, |t| {
        wave_sample(wave, t * 2.0, pulse_width, fracture, fold) * (0.85 + collapse * 0.15)
    });
    plot_glow(
        &painter,
        wave_rect,
        300,
        theme::with_alpha(palette::MAGENTA, 210),
        1.3,
        |t| {
            wave_sample(
                wave,
                t * 2.0 * (1.0 + detune * 0.08) + phase + 0.012,
                pulse_width,
                fracture,
                fold,
            ) * (0.85 + collapse * 0.15)
        },
    );

    // Clock markers M1..M3 and live voice event ticks.
    for (index, fraction) in [0.12_f32, 0.36, 0.61].iter().enumerate() {
        let x = wave_rect.left() + wave_rect.width() * fraction;
        painter.line_segment(
            [pos2(x, wave_rect.top()), pos2(x, wave_rect.bottom())],
            Stroke::new(1.0, theme::with_alpha(palette::AMBER, 55)),
        );
        mono_center(
            ui,
            Canvas::new(),
            x,
            wave_rect.top() + 7.0,
            format!("M{}", index + 1),
            5.5,
            palette::AMBER,
        );
    }
    for voice in 0..16 {
        if store.shared().voice_mask(voice) != 0 {
            let x = wave_rect.left() + wave_rect.width() * (voice as f32 + 0.5) / 16.0;
            painter.line_segment(
                [pos2(x, wave_rect.top() + 10.0), pos2(x, wave_rect.bottom())],
                Stroke::new(1.0, theme::with_alpha(palette::AMBER, 36)),
            );
        }
    }

    // Playhead and phase label.
    let head = (phase + anim * 0.025).fract();
    let head_x = wave_rect.left() + wave_rect.width() * head;
    painter.line_segment(
        [
            pos2(head_x, wave_rect.top() - 4.0),
            pos2(head_x, wave_rect.bottom() + 4.0),
        ],
        Stroke::new(1.2, palette::CYAN_LIGHT),
    );
    painter.line_segment(
        [
            pos2(head_x - 4.0, wave_rect.top() - 9.0),
            pos2(head_x, wave_rect.top() - 2.0),
        ],
        Stroke::new(1.6, palette::CYAN_LIGHT),
    );
    painter.line_segment(
        [
            pos2(head_x + 4.0, wave_rect.top() - 9.0),
            pos2(head_x, wave_rect.top() - 2.0),
        ],
        Stroke::new(1.6, palette::CYAN_LIGHT),
    );
    mono(
        ui,
        Canvas::new(),
        head_x + 6.0,
        wave_rect.center().y + 12.0,
        format!("PHASE {:.2}", head),
        6.0,
        palette::CYAN_LIGHT,
    );

    // Legend under the waveform.
    let legend_y = wave_rect.bottom() + 24.0;
    let mut x = wave_rect.left();
    for (label, color, kind) in [
        ("DF MAIN", palette::CYAN, 0),
        ("FRACTURED", palette::MAGENTA, 0),
        ("EVENT", palette::AMBER, 1),
        ("TC RING", palette::PINK, 2),
    ] {
        if kind == 1 {
            painter.circle_filled(pos2(x + 3.0, legend_y), 2.0, color);
        } else if kind == 2 {
            painter.circle_stroke(pos2(x + 3.0, legend_y), 3.0, Stroke::new(1.0, color));
        } else {
            painter.line_segment(
                [pos2(x, legend_y), pos2(x + 10.0, legend_y)],
                Stroke::new(1.5, color),
            );
        }
        mono(
            ui,
            Canvas::new(),
            x + 15.0,
            legend_y,
            label,
            5.5,
            palette::MUTED,
        );
        x += 106.0;
    }
    let _ = (frozen, state);
}

fn plot_glow(
    painter: &egui::Painter,
    rect: Rect,
    samples: usize,
    color: Color32,
    width: f32,
    f: impl Fn(f32) -> f32,
) {
    plot_with(
        painter,
        rect,
        samples,
        theme::with_alpha(color, 36),
        width + 3.0,
        &f,
    );
    plot_with(painter, rect, samples, color, width, &f);
}

fn plot_with(
    painter: &egui::Painter,
    rect: Rect,
    samples: usize,
    color: Color32,
    width: f32,
    f: &impl Fn(f32) -> f32,
) {
    let mut previous: Option<Pos2> = None;
    let count = samples.max(2);
    for index in 0..count {
        let t = index as f32 / (count - 1) as f32;
        let value = f(t).clamp(-1.4, 1.4);
        let point = pos2(
            rect.left() + t * rect.width(),
            rect.center().y - value * rect.height() * 0.44,
        );
        if let Some(last) = previous {
            painter.line_segment([last, point], Stroke::new(width, color));
        }
        previous = Some(point);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_stats_column(
    ui: &Ui,
    stats: Rect,
    store: &ParamStore,
    collapse: f32,
    dilation: f32,
    frozen: bool,
    routing: i32,
    anim: f32,
    pulse: f32,
) {
    let painter = ui.painter().with_clip_rect(stats.intersect(ui.clip_rect()));
    painter.rect_filled(stats, radius::WELL, theme::with_alpha(palette::PANEL, 190));
    painter.line_segment(
        [
            pos2(stats.left(), stats.top()),
            pos2(stats.left(), stats.bottom()),
        ],
        Stroke::new(1.0, palette::LINE),
    );
    let rows = [
        ("TC AMOUNT", format!("{collapse:.2}")),
        ("DILATION", format!("{dilation:.2}×")),
        (
            "FREEZE",
            if frozen {
                "FROZEN".to_owned()
            } else {
                "OFF".to_owned()
            },
        ),
        (
            "ROUTING",
            crate::params::label_routing(routing).to_uppercase(),
        ),
    ];
    for (index, (label, value)) in rows.iter().enumerate() {
        let y = stats.top() + 22.0 + index as f32 * 20.0;
        mono(
            ui,
            Canvas::new(),
            stats.left() + 10.0,
            y,
            *label,
            5.8,
            palette::MUTED,
        );
        mono_right(
            ui,
            Canvas::new(),
            stats.right() - 10.0,
            y,
            value,
            7.0,
            if *label == "FREEZE" && frozen {
                palette::AMBER
            } else {
                palette::TEXT
            },
        );
    }
    mono(
        ui,
        Canvas::new(),
        stats.left() + 10.0,
        stats.top() + 112.0,
        "CLOCK DILATION",
        5.4,
        palette::MUTED,
    );

    // Clock ring.
    let clock = pos2(stats.center().x, stats.bottom() - 52.0);
    let radius = 20.0;
    let phase = plain(store, "tc_time").clamp(0.0, 1.0);
    let clock_phase = if frozen {
        phase
    } else {
        (phase + anim * 0.02).fract()
    };
    painter.circle_stroke(
        clock,
        radius,
        Stroke::new(
            1.4,
            if frozen {
                palette::AMBER
            } else {
                palette::MUTED
            },
        ),
    );
    painter.circle_stroke(
        clock,
        radius + 3.0,
        Stroke::new(1.0, theme::with_alpha(palette::CYAN, 30)),
    );
    for tick in 0..12 {
        let angle = tick as f32 / 12.0 * std::f32::consts::TAU;
        let inner = clock + vec2(angle.cos(), angle.sin()) * (radius - 4.0);
        let outer = clock + vec2(angle.cos(), angle.sin()) * (radius - 1.0);
        painter.line_segment(
            [inner, outer],
            Stroke::new(1.0, theme::with_alpha(palette::MUTED, 130)),
        );
    }
    let minute_angle = clock_phase * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let hour_angle = minute_angle * 0.25;
    painter.line_segment(
        [
            clock,
            clock + vec2(minute_angle.cos(), minute_angle.sin()) * (radius - 3.0),
        ],
        Stroke::new(1.5, palette::CYAN_LIGHT),
    );
    painter.line_segment(
        [
            clock,
            clock + vec2(hour_angle.cos(), hour_angle.sin()) * (radius * 0.55),
        ],
        Stroke::new(2.0, palette::AMBER_LIGHT),
    );
    painter.circle_filled(clock, 2.0, palette::TEXT_BRIGHT);
    mono_center(
        ui,
        Canvas::new(),
        clock.x,
        clock.y + radius + 10.0,
        format!("CLOCK {clock_phase:.2}"),
        5.6,
        if frozen {
            palette::AMBER
        } else {
            palette::MUTED
        },
    );
    mono_right(
        ui,
        Canvas::new(),
        stats.right() - 10.0,
        stats.bottom() - 8.0,
        format!("{:.0} FPS · DERIVED", if frozen { 10.0 } else { 30.0 }),
        5.2,
        palette::MUTED,
    );
    let _ = pulse;
}

/// FRACTURE DF scope.
pub fn df_scope(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    well(ui, rect, state, palette::CYAN);
    let wave = plain(store, "df_wave").round() as i32;
    let pulse_width = plain(store, "df_pulse_width");
    let fracture = plain(store, "df_fracture");
    let fold = plain(store, "df_fold");
    let phase = plain(store, "df_phase");
    plot(ui, rect.shrink(18.0), 260, palette::CYAN, 1.8, |t| {
        wave_sample(wave, t * 2.0, pulse_width, fracture, fold)
    });
    plot(
        ui,
        rect.shrink(18.0),
        260,
        theme::with_alpha(palette::MAGENTA, 190),
        1.3,
        |t| wave_sample(wave, t * 2.0 + phase, pulse_width, fracture, fold),
    );
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.line_segment(
        [
            pos2(rect.left() + 14.0, rect.center().y),
            pos2(rect.right() - 14.0, rect.center().y),
        ],
        Stroke::new(1.0, palette::LINE),
    );
    mono(
        ui,
        Canvas::new(),
        rect.left() + 14.0,
        rect.bottom() - 10.0,
        "2 CYCLES · MAIN CYAN / COPY MAGENTA",
        6.5,
        palette::MUTED,
    );
}

/// RESONANCE modal bars.
pub fn modal_bars(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    well(ui, rect, state, palette::MAGENTA);
    let modes = plain(store, "resonator_modes").round().clamp(4.0, 16.0) as usize;
    let material = plain(store, "cr_material").round().clamp(0.0, 4.0) as usize;
    let inharmonic = plain(store, "cr_inharmonic");
    let spread = plain(store, "cr_spread");
    let brightness = plain(store, "cr_brightness");
    let ratios: [[f32; 16]; 5] = [
        [
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0,
        ],
        [
            1.0, 2.32, 3.86, 5.14, 6.72, 8.1, 9.6, 11.2, 12.7, 14.5, 16.1, 18.0, 19.8, 21.5, 23.4,
            25.2,
        ],
        [
            1.0, 2.76, 5.4, 8.93, 13.3, 18.6, 24.8, 31.8, 39.6, 48.2, 57.6, 67.8, 78.8, 90.6,
            103.2, 116.6,
        ],
        [
            1.0, 1.68, 2.45, 3.31, 4.26, 5.3, 6.43, 7.65, 8.96, 10.36, 11.85, 13.43, 15.1, 16.86,
            18.71, 20.65,
        ],
        [
            1.0, 2.14, 3.57, 5.28, 7.27, 9.54, 12.09, 14.92, 18.03, 21.42, 25.09, 29.04, 33.27,
            37.78, 42.57, 47.64,
        ],
    ];
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let inner = rect.shrink2(vec2(18.0, 22.0));
    let bar_gap = 4.0;
    let bar_width = (inner.width() - bar_gap * (modes as f32 - 1.0)) / modes as f32;
    for (index, ratio) in ratios[material].iter().take(modes).enumerate() {
        let base = 1.0 / (1.0 + ratio * 0.22);
        let decay = (base * (0.7 + inharmonic * 0.5)).clamp(0.06, 0.98);
        let x = inner.left()
            + index as f32 * (bar_width + bar_gap)
            + (index as f32 - modes as f32 * 0.5) * spread * 0.8;
        let height = inner.height() * decay;
        let bar = Rect::from_min_max(
            pos2(x, inner.bottom() - height),
            pos2(x + bar_width, inner.bottom()),
        );
        let brightness_alpha = (60.0 + brightness * 180.0) as u8;
        painter.rect_filled(
            bar,
            radius::WELL,
            theme::with_alpha(palette::MAGENTA, brightness_alpha),
        );
        painter.rect_stroke(
            bar,
            radius::WELL,
            Stroke::new(1.0, theme::with_alpha(palette::MAGENTA_LIGHT, 80)),
            StrokeKind::Inside,
        );
    }
    mono(
        ui,
        Canvas::new(),
        rect.left() + 14.0,
        rect.bottom() - 10.0,
        format!("{modes} MODES · FREQ →"),
        6.5,
        palette::MUTED,
    );
}

/// ATMOSPHERE air spectrum.
pub fn ca_spectrum(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    well(ui, rect, state, palette::VIOLET);
    let formant = plain(store, "ca_formant");
    let air = plain(store, "ca_air");
    let choir = plain(store, "ca_choir");
    let noise = plain(store, "ca_noise");
    let voices = plain(store, "ca_voices").round().clamp(1.0, 4.0);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let inner = rect.shrink2(vec2(18.0, 20.0));
    let mut previous: Option<Pos2> = None;
    for bin in 0..96 {
        let t = bin as f32 / 95.0;
        let peak1 = (-((t - 0.18 - formant * 0.25) * 9.0).powi(2)).exp();
        let peak2 = (-((t - 0.46 - formant * 0.2) * 11.0).powi(2)).exp() * (0.55 + choir * 0.4);
        let tail = (-t * (2.2 + air * 4.0)).exp() * (0.25 + air * 0.6);
        let ripple = (t * 36.0 + voices * 4.0).sin() * noise * 0.08;
        let level = (peak1 * 0.8 + peak2 * 0.6 + tail * 0.4 + ripple).clamp(0.0, 1.0);
        let point = pos2(
            inner.left() + t * inner.width(),
            inner.bottom() - level * inner.height(),
        );
        if let Some(last) = previous {
            painter.line_segment([last, point], Stroke::new(1.6, palette::VIOLET));
        }
        previous = Some(point);
    }
    mono(
        ui,
        Canvas::new(),
        rect.left() + 14.0,
        rect.bottom() - 10.0,
        format!("{voices:.0} AIR VOICES · FORMANT {:.0}%", formant * 100.0),
        6.5,
        palette::MUTED,
    );
}

/// TRANSIENT scope.
pub fn transient_scope(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    well(ui, rect, state, palette::AMBER);
    let character = plain(store, "pt_character").round().clamp(0.0, 4.0) as usize;
    let decay_ms = plain(store, "pt_decay_ms");
    let tone = plain(store, "pt_tone");
    let decay = (decay_ms / 2000.0).clamp(0.02, 1.0);
    plot(
        ui,
        rect.shrink2(vec2(18.0, 20.0)),
        220,
        palette::AMBER,
        2.0,
        |t| {
            let attack = match character {
                1 => (t / 0.012).min(1.0),
                2 => (t / 0.4).min(1.0),
                3 => (t / 0.22).min(1.0),
                4 => (t / 0.03).min(1.0) * (0.5 + (t * 40.0).sin().abs() * 0.5),
                _ => {
                    if t < 0.008 {
                        1.0
                    } else {
                        0.0
                    }
                }
            };
            let body = (-t / (0.05 + decay * 0.9)).exp();
            let sheen = (t * (8.0 + tone * 30.0)).sin() * tone * 0.08;
            attack * body * 1.2 + sheen
        },
    );
    mono(
        ui,
        Canvas::new(),
        rect.left() + 14.0,
        rect.bottom() - 10.0,
        format!(
            "{} · {:.0} ms · TONE {:.0}%",
            ["CLICK", "STRIKE", "BOW", "BREATH", "SHATTER"][character],
            decay_ms,
            tone * 100.0
        ),
        6.5,
        palette::MUTED,
    );
}

/// TEMPORAL · MOD LFO and step clock.
pub fn lfo_clock(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    well(ui, rect, state, palette::MAGENTA);
    let shape = plain(store, "tm_shape").round() as i32;
    let phase = plain(store, "tm_phase");
    let sync = on(store, "tm_sync");
    let rate = plain(store, "tm_rate_hz");
    let drift_shape = plain(store, "tm2_shape").round() as i32;
    let drift = plain(store, "tm2_depth");
    let lfo = |t: f32| -> f32 {
        let u = (t + phase).fract();
        match shape {
            1 => 1.0 - 4.0 * (u - 0.5).abs(),
            2 => 2.0 * u - 1.0,
            3 => 1.0 - 2.0 * u,
            4 => {
                if u < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            5 => {
                let step = (u * 8.0).floor();
                2.0 * hash01(step as u32 ^ 0xA53) - 1.0
            }
            _ => (u * std::f32::consts::TAU).sin(),
        }
    };
    plot(
        ui,
        rect.shrink2(vec2(18.0, 22.0)),
        240,
        palette::MAGENTA,
        1.8,
        lfo,
    );
    plot(
        ui,
        rect.shrink2(vec2(18.0, 22.0)),
        240,
        theme::with_alpha(theme::palette::CYAN, 120),
        1.0,
        |t| {
            let u = (t * 0.5 + phase).fract();
            let value = match drift_shape {
                1 => 1.0 - 4.0 * (u - 0.5).abs(),
                2 => 2.0 * u - 1.0,
                3 => 1.0 - 2.0 * u,
                4 => {
                    if u < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                5 => 2.0 * hash01((u * 5.0).floor() as u32 ^ 0x77) - 1.0,
                _ => (u * std::f32::consts::TAU).sin(),
            };
            value * drift
        },
    );
    mono(
        ui,
        Canvas::new(),
        rect.left() + 14.0,
        rect.bottom() - 10.0,
        if sync {
            format!(
                "SYNC {} · LOCKED",
                crate::params::label_division(plain(store, "tm_division").round() as i32)
            )
        } else {
            format!("FREE {rate:.2} Hz")
        },
        7.0,
        palette::MUTED,
    );
}

/// Step editor: 16 deterministic cells, read-only values, UI playhead.
pub fn step_editor(
    ui: &mut Ui,
    rect: Rect,
    store: &ParamStore,
    setter: &nice_plug::prelude::ParamSetter<'_>,
    state: &mut UiState,
    dirty: &mut bool,
) {
    let count = plain(store, "tm_step_count").round().clamp(1.0, 16.0) as usize;
    let seed = plain(store, "rng_seed").round().max(0.0) as u32;
    let smooth = plain(store, "tm_step_smooth");
    let sync = on(store, "tm_sync");
    let step_count_param = store.param("tm_step_count");

    // Advance the UI playhead; it is presentation only, never a parameter.
    state.step_playhead = (state.step_playhead + 0.006).fract();

    well(ui, rect, state, palette::CYAN);
    let inner = rect.shrink2(vec2(12.0, 8.0));
    let gap = 3.0;
    let cell_width = (inner.width() - gap * 15.0) / 16.0;
    let active = ((state.step_playhead * count as f32) as usize).min(count.saturating_sub(1));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    for index in 0..16 {
        let value = hash01(seed ^ (index as u32).wrapping_mul(0x9E37_79B9));
        let x = inner.left() + index as f32 * (cell_width + gap);
        let height = inner.height() * (0.12 + value * 0.8 * (0.4 + smooth * 0.6));
        let cell = Rect::from_min_max(
            pos2(x, inner.bottom() - height),
            pos2(x + cell_width, inner.bottom()),
        );
        let lit = index < count;
        painter.rect_filled(
            cell,
            radius::WELL,
            if lit {
                theme::with_alpha(palette::CYAN, 70 + (value * 120.0) as u8)
            } else {
                theme::with_alpha(palette::LINE, 90)
            },
        );
        if index == active && lit {
            painter.rect_stroke(
                cell.expand(1.0),
                radius::WELL,
                Stroke::new(2.0, palette::CYAN_LIGHT),
                StrokeKind::Outside,
            );
            if sync {
                painter.line_segment(
                    [
                        pos2(cell.left(), cell.top() - 3.0),
                        pos2(cell.right(), cell.top() - 3.0),
                    ],
                    Stroke::new(1.0, palette::CYAN_LIGHT),
                );
            } else {
                painter.circle_filled(pos2(cell.center().x, rect.top() + 4.0), 2.0, palette::CYAN);
            }
        }
    }

    // The whole group is one focus stop.
    let group = ui.interact(
        rect,
        egui::Id::unique("fracture-step-editor"),
        Sense::click_and_drag(),
    );
    group.widget_info(|| {
        WidgetInfo::labeled(
            Role::Group,
            true,
            format!("STEP {}, {:.2}", active + 1, hash01(seed ^ active as u32)),
        )
    });
    if group.dragged()
        && let Some(pointer) = group.interact_pointer_pos()
    {
        let t = ((pointer.x - inner.left()) / inner.width()).clamp(0.0, 0.999);
        state.step_playhead = t;
    }
    if group.hovered()
        && let Some(pointer) = group.hover_pos()
    {
        let index = (((pointer.x - inner.left()) / inner.width()) * 16.0)
            .floor()
            .clamp(0.0, 15.0) as usize;
        let value = hash01(seed ^ index as u32);
        group.clone().on_hover_text(format!(
            "STEP {:02} · {value:.2} · deterministic",
            index + 1
        ));
    }

    // Right edge adjusts tm_step_count with a vertical drag/click.
    let edge = Rect::from_min_max(pos2(rect.right() - 12.0, rect.top()), rect.max);
    let drag = ui.interact(
        edge,
        egui::Id::unique("fracture-step-count"),
        Sense::click_and_drag(),
    );
    if (drag.clicked() || drag.dragged())
        && let Some(pointer) = drag.interact_pointer_pos()
    {
        let t = ((pointer.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        let next = (1.0 + t * 15.0).round() as i32;
        if next != count as i32 {
            step_count_param.set_plain(setter, next as f32);
            *dirty = true;
        }
    }
    drag.on_hover_text("tm_step_count · drag the right edge to change 1..16 steps");
    mono(
        ui,
        Canvas::new(),
        rect.left() + 10.0,
        rect.top() + 6.0,
        format!("{count:02} / 16"),
        6.5,
        palette::MUTED,
    );
}

/// TEMPORAL · COLLAPSE field and freeze ring.
pub fn collapse_field(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    well(ui, rect, state, palette::PINK);
    let amount = plain(store, "tc_amount");
    let time = plain(store, "tc_time");
    let feedback = plain(store, "tc_feedback");
    let frozen = on(store, "tc_freeze") || store.shared().freeze_active();
    let freeze_amount = plain(store, "tc_freeze_amount");
    let pulse_depth = plain(store, "tc_pulse_depth");
    let pulse_division = plain(store, "tc_pulse_division");
    let routing = plain(store, "tc_routing").round() as i32;
    let now = ui.ctx().input(|input| input.time) as f32;

    let center = pos2(rect.center().x, rect.top() + 78.0);
    let color = if frozen {
        palette::AMBER
    } else {
        palette::PINK
    };
    let anim = if state.reduced_motion || frozen {
        0.0
    } else {
        now
    };
    let field = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top() + 8.0),
        pos2(rect.right() - 10.0, rect.top() + 154.0),
    );
    let painter = ui.painter().with_clip_rect(field.intersect(ui.clip_rect()));
    draw_stars(&painter, field, center, 30.0);
    draw_spacetime_grid(&painter, field, center, 30.0, 0.8 + amount * 1.4);
    let disk_rx = 96.0 + amount * 22.0;
    draw_accretion_disk(
        &painter,
        center,
        disk_rx,
        disk_rx * 0.29,
        -0.31,
        anim * (0.3 + amount * 1.4),
        0.3 + amount,
        frozen,
        amount,
        plain(store, "tc_pitch_drift"),
    );
    let hole_r = 29.0;
    painter.circle_filled(center, hole_r, Color32::BLACK);
    painter.circle_stroke(
        center,
        hole_r + 2.0,
        Stroke::new(6.0, theme::with_alpha(color, 40)),
    );
    painter.circle_stroke(center, hole_r + 2.0, Stroke::new(2.0, palette::MIST));
    painter.circle_stroke(center, hole_r + 2.0, Stroke::new(1.0, color));
    draw_ellipse_arc(
        &painter,
        center,
        hole_r * 0.96,
        hole_r * 0.36,
        -0.31,
        0.05,
        std::f32::consts::PI - 0.05,
        theme::with_alpha(palette::AMBER_LIGHT, 220),
        2.2,
        36,
    );
    let ring = 44.0 + amount * 24.0;
    painter.circle_stroke(
        center,
        ring + 10.0,
        Stroke::new(1.0, theme::with_alpha(color, 36)),
    );
    if !frozen {
        let angle = now * (0.8 + amount * 4.0);
        painter.circle_filled(
            center + vec2(angle.cos(), angle.sin()) * (ring + 10.0),
            3.0,
            palette::PINK_LIGHT,
        );
    }
    mono_center(
        ui,
        Canvas::new(),
        center.x,
        field.top() + 12.0,
        if frozen {
            "FROZEN · CLOCK STOPPED"
        } else {
            "COLLAPSE FIELD"
        },
        7.0,
        color,
    );
    mono_center(
        ui,
        Canvas::new(),
        center.x,
        field.bottom() - 8.0,
        format!(
            "FREEZE AMOUNT {freeze_amount:.2} · {:.2}×",
            1.0 + amount * 1.4
        ),
        6.0,
        palette::MUTED,
    );

    // Two delay lines (L/R) below the ring.
    let mut previous_l: Option<Pos2> = None;
    let mut previous_r: Option<Pos2> = None;
    for index in 0..=80 {
        let t = index as f32 / 80.0;
        let envelope = (-t * (2.0 + (1.0 - feedback) * 3.0)).exp();
        let y_base = rect.top() + 190.0;
        let wave_l = (t * 20.0 + time * 8.0 + now * 0.4).sin() * envelope;
        let wave_r = (t * 20.0 + time * 8.0 + 0.7 + now * 0.42).sin() * envelope;
        let point_l = pos2(
            rect.left() + 24.0 + t * (rect.width() - 48.0),
            y_base - wave_l * 22.0,
        );
        let point_r = pos2(
            rect.left() + 24.0 + t * (rect.width() - 48.0),
            y_base + 26.0 - wave_r * 22.0,
        );
        if let Some(last) = previous_l {
            painter.line_segment([last, point_l], Stroke::new(1.4, palette::PINK));
        }
        if let Some(last) = previous_r {
            painter.line_segment([last, point_r], Stroke::new(1.4, palette::MAGENTA));
        }
        previous_l = Some(point_l);
        previous_r = Some(point_r);
    }

    let routing_label = ["SERIAL", "SEND", "PARALLEL"]
        .get(routing.clamp(0, 2) as usize)
        .copied()
        .unwrap_or("SERIAL");
    mono(
        ui,
        Canvas::new(),
        rect.left() + 14.0,
        rect.bottom() - 10.0,
        format!(
            "{routing_label} · PULSE {}",
            crate::params::label_division(pulse_division as i32)
        ),
        6.5,
        palette::MUTED,
    );
    if pulse_depth > 0.001 {
        let pulse = 0.5 + 0.5 * (now * (1.0 + pulse_depth * 5.0)).sin();
        painter.circle_filled(
            pos2(rect.right() - 18.0, rect.top() + 16.0),
            2.0 + pulse * 3.0,
            theme::with_alpha(palette::AMBER, 180),
        );
    }
}

/// OUTPUT meter + correlation.
pub fn output_meter(ui: &mut Ui, rect: Rect, store: &ParamStore, state: &UiState) {
    well(ui, rect, state, palette::CYAN);
    let (left, right) = store.shared().peaks();
    let left_db = linear_to_db(left);
    let right_db = linear_to_db(right);
    let meter_rect = Rect::from_min_size(
        pos2(rect.left() + 16.0, rect.top() + 24.0),
        vec2(26.0, rect.height() - 44.0),
    );
    at(ui, meter_rect, |ui| {
        StereoMeter::new("fracture-output-meter", (left_db, right_db))
            .height(meter_rect.height())
            .scale(false)
            .show(ui);
    });
    mono(
        ui,
        Canvas::new(),
        rect.left() + 56.0,
        rect.top() + 50.0,
        format!("L {left_db:+.1} dB"),
        7.0,
        palette::TEXT,
    );
    mono(
        ui,
        Canvas::new(),
        rect.left() + 56.0,
        rect.top() + 68.0,
        format!("R {right_db:+.1} dB"),
        7.0,
        palette::TEXT,
    );
    let correlation = ((left - right) / (left + right).max(1.0e-4)).clamp(-1.0, 1.0);
    let bar = Rect::from_min_size(
        pos2(rect.left() + 56.0, rect.top() + 92.0),
        vec2(rect.width() - 80.0, 8.0),
    );
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(bar, radius::PILL, palette::LINE);
    let mid = bar.center().x;
    let end = pos2(mid + correlation * bar.width() * 0.5, bar.center().y);
    painter.line_segment(
        [pos2(mid, bar.top()), pos2(mid, bar.bottom())],
        Stroke::new(1.0, palette::MUTED),
    );
    painter.line_segment(
        [pos2(mid, bar.center().y), end],
        Stroke::new(3.0, palette::CYAN_LIGHT),
    );
    mono(
        ui,
        Canvas::new(),
        rect.left() + 56.0,
        bar.bottom() + 10.0,
        format!("CORR {correlation:+.2}"),
        7.0,
        palette::MUTED,
    );
    mono_right(
        ui,
        Canvas::new(),
        rect.right() - 14.0,
        rect.top() + 14.0,
        if on(store, "limiter_on") {
            format!("CEIL {:+.1} dB", plain(store, "limiter_ceiling_db"))
        } else {
            "LIMITER OFF".to_owned()
        },
        7.0,
        if on(store, "limiter_on") {
            palette::AMBER
        } else {
            palette::MUTED
        },
    );
}

/// OUTPUT six-stage flow with bypass strikethrough.
pub fn chain_flow(ui: &mut Ui, rect: Rect, store: &ParamStore) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, radius::CONTROL, palette::WELL);
    painter.rect_stroke(
        rect,
        radius::CONTROL,
        Stroke::new(1.0, palette::LINE),
        StrokeKind::Inside,
    );
    let stages = [
        (
            "DRIVE",
            on(store, "chain_drive") || plain(store, "chain_drive") > 0.001,
        ),
        ("EQ", true),
        ("CHORUS", on(store, "chorus_on")),
        ("REVERB", on(store, "reverb_on")),
        ("WIDTH", true),
        ("LIMIT", on(store, "limiter_on")),
    ];
    let count = stages.len() as f32;
    let gap = 18.0;
    let box_width = (rect.width() - 28.0 - gap * (count - 1.0)) / count;
    for (index, (name, active)) in stages.iter().enumerate() {
        let x = rect.left() + 14.0 + index as f32 * (box_width + gap);
        let stage = Rect::from_min_size(
            pos2(x, rect.top() + 8.0),
            vec2(box_width, rect.height() - 16.0),
        );
        painter.rect_filled(
            stage,
            radius::WELL,
            if *active {
                theme::with_alpha(palette::CYAN, 26)
            } else {
                theme::with_alpha(palette::LINE, 40)
            },
        );
        painter.rect_stroke(
            stage,
            radius::WELL,
            Stroke::new(
                1.0,
                if *active {
                    theme::with_alpha(palette::CYAN, 180)
                } else {
                    palette::LINE
                },
            ),
            StrokeKind::Inside,
        );
        painter.text(
            stage.center(),
            Align2::CENTER_CENTER,
            *name,
            crate::theme::font_data(7.0),
            if *active {
                palette::TEXT
            } else {
                palette::MUTED
            },
        );
        if !*active {
            painter.line_segment(
                [
                    pos2(stage.left() + 8.0, stage.center().y),
                    pos2(stage.right() - 8.0, stage.center().y),
                ],
                Stroke::new(1.5, palette::AMBER),
            );
        }
        if index + 1 < stages.len() {
            painter.line_segment(
                [
                    pos2(stage.right() + 3.0, stage.center().y),
                    pos2(stage.right() + gap - 3.0, stage.center().y),
                ],
                Stroke::new(1.0, theme::with_alpha(palette::CYAN, 120)),
            );
        }
    }
}

/// Reports the UI coverage IDs actually used by the visualizers (for tests).
pub fn viz_param_ids() -> &'static [&'static str] {
    &[
        "df_wave",
        "df_pulse_width",
        "df_fracture",
        "df_fold",
        "df_phase",
        "df_detune",
        "df_on",
        "tc_amount",
        "tc_freeze",
        "resonator_modes",
        "cr_material",
        "cr_inharmonic",
        "cr_spread",
        "cr_brightness",
        "ca_formant",
        "ca_air",
        "ca_choir",
        "ca_noise",
        "ca_voices",
        "pt_character",
        "pt_decay_ms",
        "pt_tone",
        "tm_shape",
        "tm_phase",
        "tm_sync",
        "tm_rate_hz",
        "tm2_shape",
        "tm2_depth",
        "tm_division",
        "tm_step_count",
        "tm_step_smooth",
        "rng_seed",
        "tc_freeze_amount",
        "tc_time",
        "tc_feedback",
        "tc_pulse_depth",
        "tc_pulse_division",
        "tc_routing",
        "limiter_on",
        "limiter_ceiling_db",
        "chain_drive",
        "chorus_on",
        "reverb_on",
    ]
}

fn linear_to_db(value: f32) -> f32 {
    if value <= 1.0e-6 {
        -60.0
    } else {
        (20.0 * value.log10()).clamp(-60.0, 0.0)
    }
}

/// Keeps `norm` imported for future visualizers without a warning.
#[allow(dead_code)]
fn _norm_probe(store: &ParamStore) -> f32 {
    norm(store, "tc_amount")
}

/// Keeps the card and Canvas imports available to this module's future pages.
#[allow(dead_code)]
fn _card_probe(ui: &mut Ui) {
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(10.0, 10.0));
    card(ui, rect, palette::CYAN, "PROBE", None, false, |_| {});
}

/// Keeps `PARAM_COUNT` used in debug builds of the visualizer module.
const _: usize = PARAM_COUNT;
