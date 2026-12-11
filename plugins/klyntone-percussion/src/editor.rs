//! Klyntone Percussion egui editor.
//!
//! Built on the shared [`crate::theme`] (`klyntone_plugin_common`) design system:
//! dark obsidian/slate surfaces (`#0B0714` / `#0E131D` / `#121A26`), cyan
//! (`#22D3EE`), violet (`#7C4DFF`) and amber (`#DC9E4C`) accents, `2px` cyan
//! left accent bars on section headers, and embedded Inter + JetBrains Mono
//! typography.

use std::sync::Arc;
use std::time::Duration;

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Id, Layout, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use klyntone_plugin_common::paint;
use klyntone_plugin_common::widgets::{Knob, SectionHeader};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::{FloatParam, Param, ParamSetter};
use nice_plug_egui::{Frame as EditorFrame, NiceEguiApp};

use crate::engine::{MAX_VOICES, SCOPE_SAMPLES, SharedState, Status as SfzStatus};
use crate::params::{EngineParams, NUM_PADS, PAD_SPECS, PadParamValues, PercussionParams};
use crate::presets::{self, FACTORY_PRESETS};
use crate::theme::{
    self, Accent, accent, font_data, font_data_medium, font_ui, font_ui_semibold, font_wordmark,
    palette, radius, value_text, with_alpha,
};

/// Default logical canvas width.
pub const CANVAS_WIDTH: f32 = 1040.0;
/// Default logical canvas height.
pub const CANVAS_HEIGHT: f32 = 680.0;

// Obsidian / slate surface tokens complementing `klyntone_plugin_common::theme::palette`.
const SLATE_DARK: Color32 = Color32::from_rgb(0x0E, 0x13, 0x1D);
const SLATE_LIGHT: Color32 = Color32::from_rgb(0x12, 0x1A, 0x26);
const SLATE_WELL: Color32 = Color32::from_rgb(0x08, 0x0C, 0x14);
const SLATE_BORDER: Color32 = Color32::from_rgb(0x22, 0x31, 0x47);

const VIOLET_ACCENT: Accent = Accent::new(
    palette::VIOLET,
    Color32::from_rgb(0x4C, 0x2A, 0xA8),
    Color32::from_rgb(0xC2, 0xAD, 0xFF),
);

const SHORT_PAD_NAMES: [&str; NUM_PADS] = [
    "BOOM", "TAIKO", "CASSA", "TOMS", "ANVIL", "STEEL", "CYM", "RISER",
];

const PAD_SUBTITLES: [&str; NUM_PADS] = [
    "95→38 Hz Drop",
    "44 Hz Sub + Body",
    "48 Hz Sub Weight",
    "68 Hz Tom + Skin",
    "Modal + Clang",
    "BP Clang + Slam",
    "Shimmer Swell",
    "Sweep + Impact",
];

#[derive(Clone, Copy, Debug)]
struct LayoutPlan {
    margin_x: f32,
    margin_y: f32,
    gap: f32,
    content_width: f32,
    header_height: f32,
    upper_height: f32,
    lower_height: f32,
    footer_height: f32,
    left_width: f32,
    right_width: f32,
    compact: bool,
}

impl LayoutPlan {
    fn for_viewport(size: Vec2) -> Self {
        let width = size.x.max(640.0);
        let height = size.y.max(460.0);
        let compact = width < 940.0 || height < 620.0;

        let margin_x = if compact { 8.0 } else { 12.0 };
        let margin_y = if compact { 6.0 } else { 10.0 };
        let gap = if compact { 6.0 } else { 8.0 };
        let header_height = if compact { 48.0 } else { 54.0 };
        let footer_height = if compact { 24.0 } else { 26.0 };

        let content_width = (width - margin_x * 2.0).max(400.0);
        let body_height =
            (height - margin_y * 2.0 - header_height - footer_height - gap * 3.0).max(260.0);
        let lower_height = (body_height * 0.31).clamp(146.0, 184.0);
        let upper_height = (body_height - lower_height).max(220.0);

        let left_width = ((content_width - gap) * 0.485).round();
        let right_width = (content_width - gap - left_width).max(240.0);

        Self {
            margin_x,
            margin_y,
            gap,
            content_width,
            header_height,
            upper_height,
            lower_height,
            footer_height,
            left_width,
            right_width,
            compact,
        }
    }
}

/// Complete egui editor wired to [`PercussionParams`] and [`SharedState`].
pub struct PercussionEditorApp {
    params: Arc<PercussionParams>,
    shared: Arc<SharedState>,
    gui: Option<GuiContext>,
    selected_pad: usize,
    preset_menu_open: bool,
    ui_pad_flash: [f32; NUM_PADS],
    meter_left: f32,
    meter_right: f32,
    peak_hold_left: f32,
    peak_hold_right: f32,
    #[cfg(test)]
    pad_rects: [Rect; NUM_PADS],
    #[cfg(test)]
    strip_rects: [Rect; NUM_PADS],
    #[cfg(test)]
    preset_next_rect: Rect,
    #[cfg(test)]
    preset_prev_rect: Rect,
    #[cfg(test)]
    last_content_rect: Rect,
    #[cfg(test)]
    last_viewport_rect: Rect,
}

impl PercussionEditorApp {
    /// Creates the editor bound to live plugin parameters and engine telemetry.
    pub fn new(params: Arc<PercussionParams>, shared: Arc<SharedState>) -> Self {
        Self {
            params,
            shared,
            gui: None,
            selected_pad: 0,
            preset_menu_open: false,
            ui_pad_flash: [0.0; NUM_PADS],
            meter_left: 0.0,
            meter_right: 0.0,
            peak_hold_left: 0.0,
            peak_hold_right: 0.0,
            #[cfg(test)]
            pad_rects: [Rect::NOTHING; NUM_PADS],
            #[cfg(test)]
            strip_rects: [Rect::NOTHING; NUM_PADS],
            #[cfg(test)]
            preset_next_rect: Rect::NOTHING,
            #[cfg(test)]
            preset_prev_rect: Rect::NOTHING,
            #[cfg(test)]
            last_content_rect: Rect::NOTHING,
            #[cfg(test)]
            last_viewport_rect: Rect::NOTHING,
        }
    }

    fn current_preset_index(&self) -> usize {
        self.params
            .preset_sel
            .value()
            .clamp(0, FACTORY_PRESETS.len().saturating_sub(1) as i32) as usize
    }

    fn select_preset(&mut self, index: usize, setter: &ParamSetter<'_>) {
        let clamped = index % FACTORY_PRESETS.len();
        presets::apply_preset(clamped, &self.params, setter);
        self.shared.send_load_preset(clamped);
    }

    fn trigger_pad(&mut self, pad: usize, velocity: u8) {
        let pad = pad.min(NUM_PADS - 1);
        let vel = velocity.clamp(1, 127);
        self.selected_pad = pad;
        self.ui_pad_flash[pad] = (vel as f32 / 127.0).max(0.35);
        self.shared.send_note_on(PAD_SPECS[pad].midi_note, vel, 0);
    }

    fn update_telemetry(&mut self, dt: f32) {
        let target_l = linear_to_meter_norm(self.shared.peak_left());
        let target_r = linear_to_meter_norm(self.shared.peak_right());

        let fall = dt * 2.4;
        self.meter_left = if target_l >= self.meter_left {
            target_l
        } else {
            (self.meter_left - fall).max(target_l).max(0.0)
        };
        self.meter_right = if target_r >= self.meter_right {
            target_r
        } else {
            (self.meter_right - fall).max(target_r).max(0.0)
        };

        let hold_fall = dt * 0.55;
        self.peak_hold_left = (self.peak_hold_left - hold_fall)
            .max(self.meter_left)
            .clamp(0.0, 1.0);
        self.peak_hold_right = (self.peak_hold_right - hold_fall)
            .max(self.meter_right)
            .clamp(0.0, 1.0);

        let flash_fall = dt * 3.8;
        for flash in &mut self.ui_pad_flash {
            *flash = (*flash - flash_fall).max(0.0);
        }
    }

    fn any_visual_activity(&self) -> bool {
        self.shared.active_voices() > 0
            || self.shared.sfz_status() == SfzStatus::Loading
            || self.meter_left > 0.002
            || self.meter_right > 0.002
            || self.peak_hold_left > 0.002
            || self.peak_hold_right > 0.002
            || self.ui_pad_flash.iter().any(|&v| v > 0.002)
            || (0..NUM_PADS).any(|pad| self.shared.pad_activity(pad) > 0.002)
    }

    fn draw(&mut self, ui: &mut Ui, setter: &ParamSetter<'_>) {
        let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
        self.update_telemetry(dt);

        if self.any_visual_activity() {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette::BG))
            .show(ui, |ui| {
                let viewport = ui.max_rect();
                let plan = LayoutPlan::for_viewport(viewport.size());
                ui.set_min_size(viewport.size());

                let left = viewport.left() + plan.margin_x;
                let mut y = viewport.top() + plan.margin_y;

                // 1. Top Bar
                let header_rect = Rect::from_min_size(
                    pos2(left, y),
                    vec2(plan.content_width, plan.header_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(header_rect), |ui| {
                    ui.set_clip_rect(header_rect.intersect(ui.clip_rect()));
                    self.draw_top_bar(ui, header_rect, setter);
                });

                // 2. Upper Row: Left (TRAILER KIT) + Right (PAD INSPECTOR)
                y = header_rect.bottom() + plan.gap;
                let left_upper_rect =
                    Rect::from_min_size(pos2(left, y), vec2(plan.left_width, plan.upper_height));
                let right_upper_rect = Rect::from_min_size(
                    pos2(left + plan.left_width + plan.gap, y),
                    vec2(plan.right_width, plan.upper_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(left_upper_rect), |ui| {
                    ui.set_clip_rect(left_upper_rect.intersect(ui.clip_rect()));
                    self.draw_pad_grid_panel(ui, left_upper_rect, &plan);
                });
                ui.scope_builder(UiBuilder::new().max_rect(right_upper_rect), |ui| {
                    ui.set_clip_rect(right_upper_rect.intersect(ui.clip_rect()));
                    self.draw_inspector_panel(ui, right_upper_rect, &plan, setter);
                });

                // 3. Lower Row: Bottom-Left (TRAILER SPACE) + Bottom-Right (MIDI TRIGGER STRIP)
                y = left_upper_rect.bottom() + plan.gap;
                let left_lower_rect =
                    Rect::from_min_size(pos2(left, y), vec2(plan.left_width, plan.lower_height));
                let right_lower_rect = Rect::from_min_size(
                    pos2(left + plan.left_width + plan.gap, y),
                    vec2(plan.right_width, plan.lower_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(left_lower_rect), |ui| {
                    ui.set_clip_rect(left_lower_rect.intersect(ui.clip_rect()));
                    self.draw_space_panel(ui, left_lower_rect, &plan, setter);
                });
                ui.scope_builder(UiBuilder::new().max_rect(right_lower_rect), |ui| {
                    ui.set_clip_rect(right_lower_rect.intersect(ui.clip_rect()));
                    self.draw_trigger_strip_panel(ui, right_lower_rect, &plan);
                });

                // 4. Footer Status Bar
                y = left_lower_rect.bottom() + plan.gap;
                let footer_rect = Rect::from_min_size(
                    pos2(left, y),
                    vec2(plan.content_width, plan.footer_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(footer_rect), |ui| {
                    ui.set_clip_rect(footer_rect.intersect(ui.clip_rect()));
                    self.draw_footer(ui, footer_rect);
                });

                #[cfg(test)]
                {
                    self.last_viewport_rect = viewport;
                    self.last_content_rect = header_rect
                        .union(left_upper_rect)
                        .union(right_upper_rect)
                        .union(left_lower_rect)
                        .union(right_lower_rect)
                        .union(footer_rect);
                }
            });
    }

    fn draw_top_bar(&mut self, ui: &mut Ui, rect: Rect, setter: &ParamSetter<'_>) {
        let painter = ui.painter().with_clip_rect(rect);
        paint::vertical_gradient_pair(&painter, rect, SLATE_LIGHT, SLATE_DARK);
        paint::top_sheen(&painter, rect, radius::PANEL, 1.5, 16);
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius::PANEL),
            Stroke::new(1.0, SLATE_BORDER),
            StrokeKind::Inside,
        );
        // Subtle 2px cyan accent along left edge of header
        let accent_bar = Rect::from_min_size(
            pos2(rect.left() + 6.0, rect.top() + 10.0),
            vec2(2.5, rect.height() - 20.0),
        );
        painter.rect_filled(accent_bar, CornerRadius::same(2), palette::CYAN);

        let compact = rect.width() < 920.0;
        let inner = rect.shrink2(vec2(14.0, 8.0));

        // Left: Wordmark + [CINEMATIC] badge
        let wordmark_x = inner.left() + 4.0;
        let wordmark_text = "KLYNTONE // PERCUSSION";
        let wordmark_size = if compact { 13.0 } else { 15.0 };
        let wordmark_galley = painter.layout_no_wrap(
            wordmark_text.to_owned(),
            font_wordmark(wordmark_size),
            palette::TEXT_BRIGHT,
        );
        let wordmark_w = wordmark_galley.size().x;
        painter.galley(
            pos2(
                wordmark_x,
                inner.center().y - wordmark_galley.size().y * 0.5,
            ),
            wordmark_galley,
            palette::TEXT_BRIGHT,
        );

        let badge_x = wordmark_x + wordmark_w + 10.0;
        let badge_rect =
            Rect::from_center_size(pos2(badge_x + 42.0, inner.center().y), vec2(84.0, 20.0));
        if badge_rect.right() < inner.center().x - 40.0 {
            painter.rect_filled(
                badge_rect,
                CornerRadius::same(radius::WELL),
                with_alpha(palette::CYAN_DARK, 85),
            );
            painter.rect_stroke(
                badge_rect,
                CornerRadius::same(radius::WELL),
                Stroke::new(1.0, with_alpha(palette::CYAN, 170)),
                StrokeKind::Inside,
            );
            painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                "[CINEMATIC]",
                font_data_medium(8.5),
                palette::CYAN_LIGHT,
            );
        }

        // Right: Voices readout + output dB + L/R stereo meters
        let right_w = if compact { 210.0 } else { 236.0 };
        let telemetry_rect = Rect::from_min_max(
            pos2(inner.right() - right_w, inner.top()),
            inner.right_bottom(),
        );
        self.draw_header_telemetry(ui, telemetry_rect);

        // Center: Preset bar < Preset Name >
        let preset_w: f32 = if compact { 236.0 } else { 300.0 };
        let preset_max_right = telemetry_rect.left() - 12.0;
        let preset_min_left = if badge_rect.right() < inner.center().x - 40.0 {
            badge_rect.right() + 12.0
        } else {
            wordmark_x + wordmark_w + 12.0
        };
        let avail_center = (preset_max_right - preset_min_left).max(160.0);
        let actual_preset_w = preset_w.min(avail_center);
        let preset_cx = (preset_min_left + preset_max_right) * 0.5;
        let preset_rect = Rect::from_center_size(
            pos2(preset_cx, inner.center().y),
            vec2(actual_preset_w, 28.0),
        );
        self.draw_preset_selector(ui, preset_rect, setter);
    }

    fn draw_preset_selector(&mut self, ui: &mut Ui, rect: Rect, setter: &ParamSetter<'_>) {
        let arrow_w = 26.0;
        let gap = 4.0;
        let prev_rect = Rect::from_min_size(rect.min, vec2(arrow_w, rect.height()));
        let next_rect = Rect::from_min_size(
            pos2(rect.right() - arrow_w, rect.top()),
            vec2(arrow_w, rect.height()),
        );
        let center_rect = Rect::from_min_max(
            pos2(prev_rect.right() + gap, rect.top()),
            pos2(next_rect.left() - gap, rect.bottom()),
        );

        #[cfg(test)]
        {
            self.preset_prev_rect = prev_rect;
            self.preset_next_rect = next_rect;
        }

        let current = self.current_preset_index();
        let preset = &FACTORY_PRESETS[current];
        let count = FACTORY_PRESETS.len();

        let prev_resp = draw_icon_button(ui, "preset_prev", prev_rect, "<");
        let next_resp = draw_icon_button(ui, "preset_next", next_rect, ">");
        let mid_resp = ui.interact(
            center_rect,
            Id::unique("preset_dropdown_btn"),
            Sense::click(),
        );

        let painter = ui.painter().with_clip_rect(rect);
        let mid_hovered = mid_resp.hovered() || self.preset_menu_open;
        painter.rect_filled(
            center_rect,
            CornerRadius::same(radius::WELL),
            if mid_hovered { SLATE_LIGHT } else { SLATE_WELL },
        );
        painter.rect_stroke(
            center_rect,
            CornerRadius::same(radius::WELL),
            Stroke::new(
                1.0,
                if mid_hovered {
                    with_alpha(palette::CYAN, 180)
                } else {
                    SLATE_BORDER
                },
            ),
            StrokeKind::Inside,
        );

        let label = format!("{} · {}", preset.category, preset.name);
        let text_clip = Rect::from_min_max(
            center_rect.min,
            pos2(center_rect.right() - 20.0, center_rect.bottom()),
        );
        painter.with_clip_rect(text_clip).text(
            pos2(center_rect.left() + 10.0, center_rect.center().y),
            Align2::LEFT_CENTER,
            &label,
            font_ui_semibold(9.5),
            palette::TEXT,
        );
        painter.text(
            pos2(center_rect.right() - 8.0, center_rect.center().y),
            Align2::RIGHT_CENTER,
            "v",
            font_data(8.5),
            palette::MUTED,
        );

        if mid_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        if prev_resp.clicked() {
            let next_idx = (current + count - 1) % count;
            self.select_preset(next_idx, setter);
            self.preset_menu_open = false;
        } else if next_resp.clicked() {
            let next_idx = (current + 1) % count;
            self.select_preset(next_idx, setter);
            self.preset_menu_open = false;
        } else if mid_resp.clicked() {
            self.preset_menu_open = !self.preset_menu_open;
        }

        if self.preset_menu_open {
            let area_id = Id::unique("percussion_preset_popup");
            let popup_pos = pos2(center_rect.left(), center_rect.bottom() + 4.0);
            let popup_width = center_rect.width().max(240.0);
            let popup_resp = egui::Area::new(area_id)
                .order(egui::Order::Foreground)
                .fixed_pos(popup_pos)
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(SLATE_DARK)
                        .stroke(Stroke::new(1.0, with_alpha(palette::CYAN, 180)))
                        .corner_radius(CornerRadius::same(radius::CONTROL))
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.set_width(popup_width);
                            for (idx, item) in FACTORY_PRESETS.iter().enumerate() {
                                let selected = idx == current;
                                let row_size = vec2(popup_width - 12.0, 24.0);
                                let (row_rect, row_resp) =
                                    ui.allocate_exact_size(row_size, Sense::click());
                                if ui.is_rect_visible(row_rect) {
                                    let row_painter = ui.painter();
                                    let fill = if selected {
                                        with_alpha(palette::CYAN_DARK, 110)
                                    } else if row_resp.hovered() {
                                        SLATE_LIGHT
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    row_painter.rect_filled(
                                        row_rect,
                                        CornerRadius::same(radius::WELL),
                                        fill,
                                    );
                                    row_painter.text(
                                        pos2(row_rect.left() + 8.0, row_rect.center().y),
                                        Align2::LEFT_CENTER,
                                        item.name,
                                        font_ui_semibold(10.0),
                                        if selected {
                                            palette::CYAN_LIGHT
                                        } else {
                                            palette::TEXT
                                        },
                                    );
                                    row_painter.text(
                                        pos2(row_rect.right() - 8.0, row_rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        item.category,
                                        font_data(8.0),
                                        if selected {
                                            palette::CYAN
                                        } else {
                                            palette::MUTED
                                        },
                                    );
                                }
                                if row_resp.clicked() {
                                    self.select_preset(idx, setter);
                                    self.preset_menu_open = false;
                                }
                            }
                        });
                });

            let clicked_outside = ui.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer.interact_pos().is_some_and(|pos| {
                        !popup_resp.response.rect.contains(pos) && !center_rect.contains(pos)
                    })
            });
            if clicked_outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.preset_menu_open = false;
            }
        }
    }

    fn draw_header_telemetry(&self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let voices = self.shared.active_voices();

        // Voices badge on the left of telemetry block
        let voices_rect =
            Rect::from_min_size(pos2(rect.left(), rect.center().y - 13.0), vec2(88.0, 26.0));
        painter.rect_filled(voices_rect, CornerRadius::same(radius::WELL), SLATE_WELL);
        painter.rect_stroke(
            voices_rect,
            CornerRadius::same(radius::WELL),
            Stroke::new(
                1.0,
                if voices > 0 {
                    with_alpha(palette::CYAN, 140)
                } else {
                    SLATE_BORDER
                },
            ),
            StrokeKind::Inside,
        );
        painter.text(
            pos2(voices_rect.left() + 7.0, voices_rect.center().y),
            Align2::LEFT_CENTER,
            "VOICES",
            font_data(7.5),
            palette::MUTED,
        );
        painter.text(
            pos2(voices_rect.right() - 7.0, voices_rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{voices:02}/{MAX_VOICES}"),
            font_data_medium(9.5),
            if voices > 0 {
                palette::CYAN_LIGHT
            } else {
                palette::TEXT
            },
        );

        // Output dB + Stereo L/R bars
        let meter_area = Rect::from_min_max(
            pos2(voices_rect.right() + 8.0, rect.center().y - 14.0),
            pos2(rect.right(), rect.center().y + 14.0),
        );
        painter.rect_filled(meter_area, CornerRadius::same(radius::WELL), SLATE_WELL);
        painter.rect_stroke(
            meter_area,
            CornerRadius::same(radius::WELL),
            Stroke::new(1.0, SLATE_BORDER),
            StrokeKind::Inside,
        );

        let peak_lin = self.shared.peak();
        let db_str = if peak_lin > 1e-4 {
            format!("{:+.1} dB", 20.0 * peak_lin.log10())
        } else {
            "-inf dB".to_owned()
        };

        let label_x = meter_area.left() + 7.0;
        let bars_left = label_x + 48.0;
        let bars_right = meter_area.right() - 8.0;
        painter.text(
            pos2(label_x, meter_area.center().y),
            Align2::LEFT_CENTER,
            &db_str,
            font_data_medium(8.5),
            if peak_lin > 0.89 {
                palette::AMBER_LIGHT
            } else {
                palette::TEXT
            },
        );

        let bar_w = (bars_right - bars_left).max(24.0);
        let l_rect = Rect::from_min_size(pos2(bars_left, meter_area.top() + 6.0), vec2(bar_w, 6.0));
        let r_rect = Rect::from_min_size(
            pos2(bars_left, meter_area.bottom() - 12.0),
            vec2(bar_w, 6.0),
        );
        draw_horizontal_meter(&painter, l_rect, self.meter_left, self.peak_hold_left);
        draw_horizontal_meter(&painter, r_rect, self.meter_right, self.peak_hold_right);

        let _ = ui;
    }

    fn draw_pad_grid_panel(&mut self, ui: &mut Ui, rect: Rect, plan: &LayoutPlan) {
        draw_obsidian_card(
            ui,
            rect,
            "TRAILER KIT",
            "8 VELOCITY PADS · C1–C2",
            palette::CYAN,
            plan.compact,
            |ui| {
                let avail = ui.available_rect_before_wrap();
                let cols = 4usize;
                let rows = 2usize;
                let gap = if plan.compact { 6.0 } else { 8.0 };
                let pad_w = ((avail.width() - gap * (cols - 1) as f32) / cols as f32).max(40.0);
                let pad_h = ((avail.height() - gap * (rows - 1) as f32) / rows as f32).max(40.0);
                let sfz_ready = self.shared.sfz_status() == SfzStatus::Ready;

                for idx in 0..NUM_PADS {
                    let row = idx / cols;
                    let col = idx % cols;
                    let x = avail.left() + col as f32 * (pad_w + gap);
                    let y = avail.top() + row as f32 * (pad_h + gap);
                    let pad_rect = Rect::from_min_size(pos2(x, y), vec2(pad_w, pad_h));

                    #[cfg(test)]
                    {
                        self.pad_rects[idx] = pad_rect;
                    }

                    let response =
                        ui.interact(pad_rect, Id::unique(("trailer_pad", idx)), Sense::click());
                    let selected = idx == self.selected_pad;
                    let activity = self.shared.pad_activity(idx).max(self.ui_pad_flash[idx]);
                    let spec = &PAD_SPECS[idx];

                    if response.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    let pressed_now = response.is_pointer_button_down_on()
                        && ui.input(|i| i.pointer.primary_pressed());
                    let keyboard_activate =
                        response.clicked() && !ui.input(|i| i.pointer.primary_released());
                    if pressed_now || keyboard_activate {
                        let vel = response
                            .interact_pointer_pos()
                            .map(|pos| {
                                let t = 1.0
                                    - ((pos.y - pad_rect.top()) / pad_rect.height().max(1.0))
                                        .clamp(0.0, 1.0);
                                (64.0 + t * 63.0).round().clamp(1.0, 127.0) as u8
                            })
                            .unwrap_or(110);
                        self.trigger_pad(idx, vel);
                    }

                    if ui.is_rect_visible(pad_rect) {
                        let painter = ui
                            .painter()
                            .with_clip_rect(ui.clip_rect().intersect(pad_rect.expand(6.0)));

                        if selected {
                            paint::glow_round_rect(
                                &painter,
                                pad_rect,
                                radius::CONTROL,
                                palette::CYAN,
                                42,
                                2,
                            );
                        } else if activity > 0.05 {
                            paint::glow_round_rect(
                                &painter,
                                pad_rect,
                                radius::CONTROL,
                                palette::CYAN,
                                (activity * 36.0) as u8,
                                2,
                            );
                        }

                        let top_col = if selected {
                            Color32::from_rgb(0x16, 0x26, 0x38)
                        } else if response.hovered() {
                            Color32::from_rgb(0x14, 0x20, 0x30)
                        } else {
                            SLATE_LIGHT
                        };
                        let bot_col = if selected {
                            Color32::from_rgb(0x0E, 0x18, 0x26)
                        } else {
                            SLATE_DARK
                        };
                        paint::vertical_gradient_pair(&painter, pad_rect, top_col, bot_col);
                        paint::top_sheen(
                            &painter,
                            pad_rect,
                            radius::CONTROL,
                            1.5,
                            if selected { 30 } else { 14 },
                        );

                        let border_color = if selected {
                            palette::CYAN
                        } else if response.hovered() {
                            with_alpha(palette::CYAN, 150)
                        } else {
                            SLATE_BORDER
                        };
                        painter.rect_stroke(
                            pad_rect,
                            CornerRadius::same(radius::CONTROL),
                            Stroke::new(if selected { 1.5 } else { 1.0 }, border_color),
                            StrokeKind::Inside,
                        );

                        let pad_inner = pad_rect.shrink2(vec2(8.0, 8.0));

                        // Top row: Note pill + Layer badge
                        let note_pill = Rect::from_min_size(pad_inner.min, vec2(26.0, 16.0));
                        painter.rect_filled(
                            note_pill,
                            CornerRadius::same(radius::WELL),
                            if selected {
                                with_alpha(palette::CYAN_DARK, 150)
                            } else {
                                SLATE_WELL
                            },
                        );
                        painter.rect_stroke(
                            note_pill,
                            CornerRadius::same(radius::WELL),
                            Stroke::new(
                                1.0,
                                if selected {
                                    with_alpha(palette::CYAN, 190)
                                } else {
                                    SLATE_BORDER
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        painter.text(
                            note_pill.center(),
                            Align2::CENTER_CENTER,
                            spec.note_label,
                            font_data_medium(8.0),
                            if selected {
                                palette::CYAN_LIGHT
                            } else {
                                palette::TEXT
                            },
                        );

                        let layer_badge = if sfz_ready { "A+B" } else { "DSP" };
                        painter.text(
                            pos2(pad_inner.right(), note_pill.center().y),
                            Align2::RIGHT_CENTER,
                            layer_badge,
                            font_data(7.5),
                            if sfz_ready {
                                palette::MUTED
                            } else {
                                palette::AMBER
                            },
                        );

                        // Pad Name + short layer hint
                        let title_y = pad_inner.center().y - if pad_h >= 115.0 { 4.0 } else { 0.0 };
                        painter.text(
                            pos2(pad_inner.left(), title_y),
                            Align2::LEFT_CENTER,
                            spec.name,
                            font_ui_semibold(if plan.compact { 11.0 } else { 12.0 }),
                            if selected {
                                palette::TEXT_BRIGHT
                            } else {
                                palette::TEXT
                            },
                        );

                        if pad_h >= 115.0 {
                            let sub_color = match idx {
                                0 | 7 => palette::VIOLET,
                                4 | 5 => palette::AMBER,
                                _ => palette::MUTED,
                            };
                            painter.text(
                                pos2(pad_inner.left(), title_y + 15.0),
                                Align2::LEFT_CENTER,
                                PAD_SUBTITLES[idx],
                                font_ui(8.5),
                                with_alpha(sub_color, 210),
                            );
                        }

                        // Bottom live activity meter bar
                        let bar_rect = Rect::from_min_max(
                            pos2(pad_inner.left(), pad_inner.bottom() - 5.0),
                            pos2(pad_inner.right(), pad_inner.bottom()),
                        );
                        painter.rect_filled(bar_rect, CornerRadius::same(2), SLATE_WELL);
                        if activity > 0.005 {
                            let fill_x =
                                bar_rect.left() + bar_rect.width() * activity.clamp(0.0, 1.0);
                            paint::clipped_horizontal_gradient(
                                &painter,
                                bar_rect,
                                fill_x,
                                &[
                                    (0.0, palette::CYAN),
                                    (0.7, palette::VIOLET),
                                    (1.0, palette::AMBER),
                                ],
                            );
                        }
                    }
                }
            },
        );
    }

    fn draw_inspector_panel(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        plan: &LayoutPlan,
        setter: &ParamSetter<'_>,
    ) {
        let pad_idx = self.selected_pad.min(NUM_PADS - 1);
        let spec = &PAD_SPECS[pad_idx];
        let title = format!("PAD · {}", spec.name);
        let meta = format!(
            "MIDI {} ({}) · {}",
            spec.note_label, spec.midi_note, spec.layer_a
        );

        draw_obsidian_card(ui, rect, &title, &meta, palette::CYAN, plan.compact, |ui| {
            let avail = ui.available_rect_before_wrap();
            let section_gap = if plan.compact { 6.0 } else { 8.0 };
            let scope_h = if plan.compact { 74.0 } else { 98.0 };
            let knob_diam = if plan.compact { 42.0 } else { 50.0 };
            let knob_row_h = knob_diam + 36.0;
            let sliders_h = (avail.height() - scope_h - knob_row_h - section_gap * 2.0).max(78.0);

            // 1. Impact Transient Scope
            let scope_rect = Rect::from_min_size(avail.min, vec2(avail.width(), scope_h));
            ui.allocate_space(scope_rect.size());
            self.draw_transient_scope(ui, scope_rect, pad_idx);

            ui.add_space(section_gap);

            // 2. Three horizontal layer bars: BODY (cyan), SUB (violet), SMASH (amber)
            let pad_params = self.params.pad(pad_idx);
            let pad_defaults = PadParamValues::default_for_pad(pad_idx);
            let slider_h = ((sliders_h - 8.0) / 3.0).clamp(22.0, 34.0);

            layer_bar_slider(
                ui,
                ("pad_body", pad_idx),
                "BODY",
                "LAYER A · SFZ",
                &pad_params.body,
                pad_defaults.body,
                accent::CYAN,
                slider_h,
                setter,
            );
            ui.add_space(4.0);
            layer_bar_slider(
                ui,
                ("pad_sub", pad_idx),
                "SUB",
                "LAYER B · DSP",
                &pad_params.sub,
                pad_defaults.sub,
                VIOLET_ACCENT,
                slider_h,
                setter,
            );
            ui.add_space(4.0);
            layer_bar_slider(
                ui,
                ("pad_smash", pad_idx),
                "SMASH",
                "PARALLEL COMP",
                &pad_params.smash,
                pad_defaults.smash,
                accent::AMBER,
                slider_h,
                setter,
            );

            ui.add_space(section_gap);

            // 3. Four rotary knobs: PUNCH, DRIVE, DECAY, WIDTH
            let knobs_avail = ui.available_rect_before_wrap();
            let col_w = knobs_avail.width() / 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                draw_knob_cell(ui, col_w, |ui| {
                    let punch_val = || pad_params.punch.value() * 100.0;
                    let mut punch_set = |v: f32| {
                        setter.begin_set_parameter(&pad_params.punch);
                        setter.set_parameter(&pad_params.punch, (v / 100.0).clamp(-1.0, 1.0));
                        setter.end_set_parameter(&pad_params.punch);
                    };
                    Knob::new(("pad_punch", pad_idx), &punch_val, &mut punch_set)
                        .label("PUNCH")
                        .range(-100.0, 100.0)
                        .default_value(pad_defaults.punch * 100.0)
                        .unit("%")
                        .decimals(0)
                        .bipolar(true)
                        .size(knob_diam)
                        .accent(accent::CYAN)
                        .show(ui);
                });

                draw_knob_cell(ui, col_w, |ui| {
                    let drive_val = || pad_params.drive.value() * 100.0;
                    let mut drive_set = |v: f32| {
                        setter.begin_set_parameter(&pad_params.drive);
                        setter.set_parameter(&pad_params.drive, (v / 100.0).clamp(0.0, 1.0));
                        setter.end_set_parameter(&pad_params.drive);
                    };
                    Knob::new(("pad_drive", pad_idx), &drive_val, &mut drive_set)
                        .label("DRIVE")
                        .range(0.0, 100.0)
                        .default_value(pad_defaults.drive * 100.0)
                        .unit("%")
                        .decimals(0)
                        .size(knob_diam)
                        .accent(accent::AMBER)
                        .show(ui);
                });

                draw_knob_cell(ui, col_w, |ui| {
                    let decay_val = || pad_params.decay.value();
                    let mut decay_set = |v: f32| {
                        setter.begin_set_parameter(&pad_params.decay);
                        setter.set_parameter(&pad_params.decay, v.clamp(0.15, 2.0));
                        setter.end_set_parameter(&pad_params.decay);
                    };
                    Knob::new(("pad_decay", pad_idx), &decay_val, &mut decay_set)
                        .label("DECAY")
                        .range(0.15, 2.0)
                        .default_value(pad_defaults.decay)
                        .unit("x")
                        .decimals(2)
                        .size(knob_diam)
                        .accent(VIOLET_ACCENT)
                        .show(ui);
                });

                draw_knob_cell(ui, col_w, |ui| {
                    let width_val = || pad_params.width.value() * 100.0;
                    let mut width_set = |v: f32| {
                        setter.begin_set_parameter(&pad_params.width);
                        setter.set_parameter(&pad_params.width, (v / 100.0).clamp(0.0, 2.0));
                        setter.end_set_parameter(&pad_params.width);
                    };
                    Knob::new(("pad_width", pad_idx), &width_val, &mut width_set)
                        .label("WIDTH")
                        .range(0.0, 200.0)
                        .default_value(pad_defaults.width * 100.0)
                        .unit("%")
                        .decimals(0)
                        .size(knob_diam)
                        .accent(accent::CYAN)
                        .show(ui);
                });
            });
        });
    }

    fn draw_transient_scope(&self, ui: &mut Ui, rect: Rect, pad_idx: usize) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), SLATE_WELL);
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius::CONTROL),
            Stroke::new(1.0, SLATE_BORDER),
            StrokeKind::Inside,
        );

        let header_band = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.top() + 5.0),
            vec2((rect.width() - 16.0).max(40.0), 13.0),
        );
        let plot = Rect::from_min_max(
            pos2(rect.left() + 8.0, header_band.bottom() + 2.0),
            pos2(rect.right() - 8.0, rect.bottom() - 6.0),
        );
        let mid_y = plot.center().y;

        // Subtle oscilloscope grid
        painter.line_segment(
            [pos2(plot.left(), mid_y), pos2(plot.right(), mid_y)],
            Stroke::new(1.0, with_alpha(SLATE_BORDER, 170)),
        );
        for step in 1..4 {
            let x = plot.left() + plot.width() * (step as f32 / 4.0);
            painter.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0, with_alpha(SLATE_BORDER, 95)),
            );
        }

        let mut body_buf = [0.0f32; SCOPE_SAMPLES];
        let mut sub_buf = [0.0f32; SCOPE_SAMPLES];
        self.shared.read_scope(&mut body_buf, &mut sub_buf);

        let max_live = body_buf
            .iter()
            .chain(sub_buf.iter())
            .fold(0.0f32, |acc, &v| acc.max(v.abs()));
        let is_live = max_live > 1e-4;

        let mut body_pts = Vec::with_capacity(SCOPE_SAMPLES);
        let mut sub_pts = Vec::with_capacity(SCOPE_SAMPLES);

        if is_live {
            let scale = (1.0 / max_live.max(0.25)).min(2.5);
            let amp = plot.height() * 0.44;
            for i in 0..SCOPE_SAMPLES {
                let x = plot.left() + (i as f32 / (SCOPE_SAMPLES - 1) as f32) * plot.width();
                let by = mid_y - (body_buf[i] * scale).clamp(-1.0, 1.0) * amp;
                let sy = mid_y - (sub_buf[i] * scale).clamp(-1.0, 1.0) * amp;
                body_pts.push(pos2(x, by));
                sub_pts.push(pos2(x, sy));
            }
        } else {
            // Stylized idle decay preview driven by the selected pad's current parameters.
            let p = self.params.pad(pad_idx).values();
            let decay_rate = (2.4 / p.decay.max(0.2)).clamp(0.8, 7.0);
            let punch_boost = 1.0 + p.punch.max(0.0) * 0.35;
            let amp = plot.height() * 0.43;

            for i in 0..SCOPE_SAMPLES {
                let t = i as f32 / (SCOPE_SAMPLES - 1) as f32;
                let x = plot.left() + t * plot.width();
                let env = (-t * decay_rate).exp();
                let attack = (t * 18.0).min(1.0);
                let body_wave =
                    (t * 36.0 + p.drive * 2.5).sin() + 0.35 * p.drive * (t * 72.0).sin();
                let sub_wave = (t * 14.0 - t * t * 4.0).sin();

                let body_val =
                    (body_wave * 0.72 * env * attack * p.body * punch_boost).clamp(-1.0, 1.0);
                let sub_val = (sub_wave * env * attack * p.sub).clamp(-1.0, 1.0);

                body_pts.push(pos2(x, mid_y - body_val * amp));
                sub_pts.push(pos2(x, mid_y - sub_val * amp));
            }
        }

        // Glow + crisp trace for SUB (violet) then BODY (cyan)
        painter.add(egui::Shape::line(
            sub_pts.clone(),
            Stroke::new(3.5, with_alpha(palette::VIOLET, 55)),
        ));
        painter.add(egui::Shape::line(
            sub_pts,
            Stroke::new(1.6, palette::VIOLET),
        ));

        painter.add(egui::Shape::line(
            body_pts.clone(),
            Stroke::new(3.5, with_alpha(palette::CYAN, 55)),
        ));
        painter.add(egui::Shape::line(body_pts, Stroke::new(1.7, palette::CYAN)));

        // Scope labels & legend (in dedicated top strip above waveform)
        painter.text(
            pos2(header_band.left(), header_band.center().y),
            Align2::LEFT_CENTER,
            if is_live {
                "IMPACT TRANSIENT · LIVE"
            } else {
                "IMPACT TRANSIENT · PREVIEW"
            },
            font_data(7.5),
            palette::MUTED,
        );

        let legend_y = header_band.center().y;
        let sub_x = header_band.right();
        painter.text(
            pos2(sub_x, legend_y),
            Align2::RIGHT_CENTER,
            "SUB",
            font_data_medium(7.5),
            VIOLET_ACCENT.light,
        );
        painter.circle_filled(pos2(sub_x - 24.0, legend_y), 3.0, palette::VIOLET);

        let body_x = sub_x - 38.0;
        painter.text(
            pos2(body_x, legend_y),
            Align2::RIGHT_CENTER,
            "BODY",
            font_data_medium(7.5),
            palette::CYAN_LIGHT,
        );
        painter.circle_filled(pos2(body_x - 30.0, legend_y), 3.0, palette::CYAN);
    }

    fn draw_space_panel(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        plan: &LayoutPlan,
        setter: &ParamSetter<'_>,
    ) {
        draw_obsidian_card(
            ui,
            rect,
            "TRAILER SPACE & MASTER",
            "HALL / CANYON · STACK & MASTER",
            palette::CYAN,
            plan.compact,
            |ui| {
                let avail = ui.available_rect_before_wrap();
                let knobs_w = if plan.compact { 188.0 } else { 216.0 };
                let divider_gap = if plan.compact { 8.0 } else { 10.0 };
                let sliders_w = (avail.width() - knobs_w - divider_gap).max(150.0);

                let sliders_rect = Rect::from_min_size(avail.min, vec2(sliders_w, avail.height()));
                let knobs_rect = Rect::from_min_size(
                    pos2(sliders_rect.right() + divider_gap, avail.top()),
                    vec2(knobs_w, avail.height()),
                );

                // Subtle vertical divider between space sliders and KIT/MASTER knobs
                let div_x = sliders_rect.right() + divider_gap * 0.5;
                ui.painter().line_segment(
                    [
                        pos2(div_x, avail.top() + 4.0),
                        pos2(div_x, avail.bottom() - 4.0),
                    ],
                    Stroke::new(1.0, SLATE_BORDER),
                );

                let defaults = EngineParams::default();

                ui.scope_builder(UiBuilder::new().max_rect(sliders_rect), |ui| {
                    let col_gap = if plan.compact { 8.0 } else { 10.0 };
                    let col_w = ((sliders_w - col_gap) * 0.5).max(70.0);
                    let row_h = ((avail.height() - 8.0) * 0.5).clamp(28.0, 42.0);

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = col_gap;
                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            param_slider(
                                ui,
                                "space_size_slider",
                                "SIZE",
                                &self.params.space_size,
                                defaults.space_size,
                                false,
                                accent::CYAN,
                                row_h,
                                setter,
                            );
                            ui.add_space(6.0);
                            param_slider(
                                ui,
                                "space_mix_slider",
                                "HALL",
                                &self.params.space_mix,
                                defaults.space_mix,
                                false,
                                accent::CYAN,
                                row_h,
                                setter,
                            );
                        });

                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            param_slider(
                                ui,
                                "space_predelay_slider",
                                "PRE",
                                &self.params.space_predelay,
                                defaults.space_predelay_ms,
                                false,
                                VIOLET_ACCENT,
                                row_h,
                                setter,
                            );
                            ui.add_space(6.0);
                            param_slider(
                                ui,
                                "space_lowcut_slider",
                                "LOW CUT",
                                &self.params.space_lowcut,
                                defaults.space_lowcut_hz,
                                true,
                                accent::AMBER,
                                row_h,
                                setter,
                            );
                        });
                    });
                });

                ui.scope_builder(UiBuilder::new().max_rect(knobs_rect), |ui| {
                    let knob_size = if plan.compact { 36.0 } else { 42.0 };
                    let col_w = knobs_rect.width() / 4.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;

                        draw_knob_cell(ui, col_w, |ui| {
                            let tune_val = || self.params.kit_tune.value();
                            let mut tune_set = |v: f32| {
                                setter.begin_set_parameter(&self.params.kit_tune);
                                setter.set_parameter(&self.params.kit_tune, v.clamp(-12.0, 12.0));
                                setter.end_set_parameter(&self.params.kit_tune);
                            };
                            Knob::new("master_kit_tune", &tune_val, &mut tune_set)
                                .label("TUNE")
                                .range(-12.0, 12.0)
                                .default_value(defaults.kit_tune)
                                .unit(" st")
                                .decimals(1)
                                .bipolar(true)
                                .size(knob_size)
                                .accent(VIOLET_ACCENT)
                                .show(ui);
                        });

                        draw_knob_cell(ui, col_w, |ui| {
                            let tone_val = || self.params.kit_tone.value() * 100.0;
                            let mut tone_set = |v: f32| {
                                setter.begin_set_parameter(&self.params.kit_tone);
                                setter.set_parameter(
                                    &self.params.kit_tone,
                                    (v / 100.0).clamp(0.0, 1.0),
                                );
                                setter.end_set_parameter(&self.params.kit_tone);
                            };
                            Knob::new("master_kit_tone", &tone_val, &mut tone_set)
                                .label("TONE")
                                .range(0.0, 100.0)
                                .default_value(defaults.kit_tone * 100.0)
                                .unit("%")
                                .decimals(0)
                                .size(knob_size)
                                .accent(accent::CYAN)
                                .show(ui);
                        });

                        draw_knob_cell(ui, col_w, |ui| {
                            let stack_val = || self.params.kit_ensemble.value() * 100.0;
                            let mut stack_set = |v: f32| {
                                setter.begin_set_parameter(&self.params.kit_ensemble);
                                setter.set_parameter(
                                    &self.params.kit_ensemble,
                                    (v / 100.0).clamp(0.0, 1.0),
                                );
                                setter.end_set_parameter(&self.params.kit_ensemble);
                            };
                            Knob::new("master_kit_ensemble", &stack_val, &mut stack_set)
                                .label("STACK")
                                .range(0.0, 100.0)
                                .default_value(defaults.kit_ensemble * 100.0)
                                .unit("%")
                                .decimals(0)
                                .size(knob_size)
                                .accent(VIOLET_ACCENT)
                                .show(ui);
                        });

                        draw_knob_cell(ui, col_w, |ui| {
                            let gain_val = || self.params.output_gain.value();
                            let mut gain_set = |v: f32| {
                                setter.begin_set_parameter(&self.params.output_gain);
                                setter
                                    .set_parameter(&self.params.output_gain, v.clamp(-60.0, 12.0));
                                setter.end_set_parameter(&self.params.output_gain);
                            };
                            Knob::new("master_output_gain", &gain_val, &mut gain_set)
                                .label("MASTER")
                                .range(-60.0, 12.0)
                                .default_value(-3.0)
                                .unit(" dB")
                                .decimals(1)
                                .size(knob_size)
                                .accent(accent::AMBER)
                                .show(ui);
                        });
                    });
                });
            },
        );
    }

    fn draw_trigger_strip_panel(&mut self, ui: &mut Ui, rect: Rect, plan: &LayoutPlan) {
        draw_obsidian_card(
            ui,
            rect,
            "MIDI TRIGGER STRIP",
            "C1–C2 · CLICK TO AUDITION",
            palette::CYAN,
            plan.compact,
            |ui| {
                let avail = ui.available_rect_before_wrap();
                let gap = if plan.compact { 4.0 } else { 6.0 };
                let key_w =
                    ((avail.width() - gap * (NUM_PADS - 1) as f32) / NUM_PADS as f32).max(24.0);
                let key_h = avail.height().max(48.0);

                for idx in 0..NUM_PADS {
                    let x = avail.left() + idx as f32 * (key_w + gap);
                    let key_rect = Rect::from_min_size(pos2(x, avail.top()), vec2(key_w, key_h));

                    #[cfg(test)]
                    {
                        self.strip_rects[idx] = key_rect;
                    }

                    let response = ui.interact(
                        key_rect,
                        Id::unique(("midi_strip_key", idx)),
                        Sense::click(),
                    );
                    let selected = idx == self.selected_pad;
                    let activity = self.shared.pad_activity(idx).max(self.ui_pad_flash[idx]);
                    let spec = &PAD_SPECS[idx];

                    if response.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    let pressed_now = response.is_pointer_button_down_on()
                        && ui.input(|i| i.pointer.primary_pressed());
                    let keyboard_activate =
                        response.clicked() && !ui.input(|i| i.pointer.primary_released());
                    if pressed_now || keyboard_activate {
                        self.trigger_pad(idx, 110);
                    }

                    if ui.is_rect_visible(key_rect) {
                        let painter = ui
                            .painter()
                            .with_clip_rect(ui.clip_rect().intersect(key_rect.expand(4.0)));

                        if selected {
                            paint::glow_round_rect(
                                &painter,
                                key_rect,
                                radius::CONTROL,
                                palette::CYAN,
                                32,
                                2,
                            );
                        }

                        let top_col = if selected {
                            Color32::from_rgb(0x16, 0x28, 0x3B)
                        } else if response.hovered() {
                            SLATE_LIGHT
                        } else {
                            SLATE_WELL
                        };
                        let bot_col = if selected {
                            Color32::from_rgb(0x0D, 0x17, 0x24)
                        } else {
                            SLATE_DARK
                        };
                        paint::vertical_gradient_pair(&painter, key_rect, top_col, bot_col);
                        painter.rect_stroke(
                            key_rect,
                            CornerRadius::same(radius::CONTROL),
                            Stroke::new(
                                if selected { 1.5 } else { 1.0 },
                                if selected {
                                    palette::CYAN
                                } else if response.hovered() {
                                    with_alpha(palette::CYAN, 150)
                                } else {
                                    SLATE_BORDER
                                },
                            ),
                            StrokeKind::Inside,
                        );

                        // Top activity LED strip
                        let led_rect = Rect::from_min_size(
                            pos2(key_rect.left() + 6.0, key_rect.top() + 6.0),
                            vec2((key_rect.width() - 12.0).max(6.0), 3.0),
                        );
                        painter.rect_filled(
                            led_rect,
                            CornerRadius::same(2),
                            if activity > 0.05 {
                                palette::CYAN_LIGHT
                            } else if selected {
                                palette::CYAN
                            } else {
                                SLATE_BORDER
                            },
                        );

                        // Note name (C1..C2)
                        painter.text(
                            pos2(key_rect.center().x, key_rect.center().y - 10.0),
                            Align2::CENTER_CENTER,
                            spec.note_label,
                            font_data_medium(if plan.compact { 11.0 } else { 12.5 }),
                            if selected {
                                palette::CYAN_LIGHT
                            } else {
                                palette::TEXT_BRIGHT
                            },
                        );

                        // Short pad name
                        painter.text(
                            pos2(key_rect.center().x, key_rect.center().y + 7.0),
                            Align2::CENTER_CENTER,
                            SHORT_PAD_NAMES[idx],
                            font_data(7.5),
                            if selected {
                                palette::TEXT
                            } else {
                                palette::MUTED
                            },
                        );

                        // MIDI note number at bottom
                        painter.text(
                            pos2(key_rect.center().x, key_rect.bottom() - 10.0),
                            Align2::CENTER_CENTER,
                            format!("{}", spec.midi_note),
                            font_data(7.0),
                            palette::DIM,
                        );
                    }
                }
            },
        );
    }

    fn draw_footer(&self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), SLATE_DARK);
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius::CONTROL),
            Stroke::new(1.0, SLATE_BORDER),
            StrokeKind::Inside,
        );

        let status = self.shared.sfz_status();
        let (dot_color, status_text) = match status {
            SfzStatus::Ready => (palette::SUCCESS, "SFZ READY · CC0 BUNDLED".to_owned()),
            SfzStatus::Loading => (palette::AMBER, "LOADING SFZ KIT...".to_owned()),
            SfzStatus::DspOnly => (palette::AMBER, "DSP ONLY".to_owned()),
            SfzStatus::Error => {
                let err = self
                    .shared
                    .error()
                    .unwrap_or_else(|| "LOAD FAILED".to_owned());
                (palette::DANGER, format!("ERROR · {err}"))
            }
            SfzStatus::Empty => (palette::MUTED, "DSP STANDBY".to_owned()),
        };

        let dot_pos = pos2(rect.left() + 12.0, rect.center().y);
        painter.circle_filled(dot_pos, 3.5, dot_color);
        painter.text(
            pos2(dot_pos.x + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            status_text,
            font_data_medium(9.0),
            dot_color,
        );

        let sr_khz = self.shared.sample_rate() / 1000.0;
        let cpu = self.shared.cpu_percent();
        let right_text = format!(
            "sfizz {}  ·  {:.1} kHz  ·  CPU {:.1}%",
            sfizz_sys::VERSION,
            sr_khz,
            cpu
        );
        painter.text(
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            right_text,
            font_data(9.0),
            palette::MUTED,
        );

        let _ = ui;
    }
}

impl NiceEguiApp for PercussionEditorApp {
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
// Custom obsidian/slate card & tactile slider helpers
// ---------------------------------------------------------------------------

fn draw_obsidian_card<R>(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    meta: &str,
    header_accent: Color32,
    compact: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let _ = ui.allocate_space(rect.size());
    let card_rect = rect;

    if ui.is_rect_visible(card_rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(card_rect.expand(4.0)));
        paint::vertical_gradient_pair(&painter, card_rect, SLATE_LIGHT, SLATE_DARK);
        paint::top_sheen(&painter, card_rect, radius::PANEL, 1.5, 14);
        painter.rect_stroke(
            card_rect,
            CornerRadius::same(radius::PANEL),
            Stroke::new(1.0, SLATE_BORDER),
            StrokeKind::Inside,
        );
    }

    let pad = if compact {
        vec2(10.0, 9.0)
    } else {
        vec2(12.0, 11.0)
    };
    let content = card_rect.shrink2(pad);
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(content.intersect(ui.clip_rect()));
            SectionHeader::new(title)
                .meta(meta)
                .accent(header_accent)
                .height(18.0)
                .show(ui);
            ui.add_space(if compact { 6.0 } else { 8.0 });
            add_contents(ui)
        },
    )
    .inner
}

fn draw_icon_button(ui: &mut Ui, id_source: &'static str, rect: Rect, glyph: &str) -> Response {
    let response = ui.interact(rect, Id::unique(id_source), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let fill = if response.is_pointer_button_down_on() {
            with_alpha(palette::CYAN_DARK, 150)
        } else if response.hovered() {
            SLATE_LIGHT
        } else {
            SLATE_WELL
        };
        painter.rect_filled(rect, CornerRadius::same(radius::WELL), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius::WELL),
            Stroke::new(
                1.0,
                if response.hovered() {
                    with_alpha(palette::CYAN, 180)
                } else {
                    SLATE_BORDER
                },
            ),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            font_data_medium(11.0),
            if response.hovered() {
                palette::CYAN_LIGHT
            } else {
                palette::TEXT
            },
        );
    }
    response
}

fn draw_horizontal_meter(painter: &egui::Painter, track: Rect, level: f32, peak_hold: f32) {
    painter.rect_filled(track, CornerRadius::same(2), palette::BG);
    let level = level.clamp(0.0, 1.0);
    if level > 0.005 {
        let fill_x = track.left() + track.width() * level;
        paint::clipped_horizontal_gradient(
            painter,
            track,
            fill_x,
            &[
                (0.0, palette::CYAN_DARK),
                (0.65, palette::CYAN),
                (0.88, palette::CYAN_LIGHT),
                (1.0, palette::AMBER),
            ],
        );
    }
    if peak_hold > 0.01 {
        let px = (track.left() + track.width() * peak_hold.clamp(0.0, 1.0))
            .clamp(track.left() + 1.0, track.right() - 1.0);
        painter.line_segment(
            [pos2(px, track.top()), pos2(px, track.bottom())],
            Stroke::new(1.5, palette::MIST),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn layer_bar_slider(
    ui: &mut Ui,
    id_source: impl std::hash::Hash,
    label: &str,
    sublabel: &str,
    param: &FloatParam,
    default_plain: f32,
    bar_accent: Accent,
    height: f32,
    setter: &ParamSetter<'_>,
) -> Response {
    let width = ui.available_width().max(80.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let track = Rect::from_min_max(
        pos2(rect.left() + 2.0, rect.top() + 14.0),
        pos2(rect.right() - 2.0, rect.bottom() - 2.0),
    );

    let current = param.value().clamp(0.0, 1.0);
    let mut next = current;

    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        next = ((pointer.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
    }
    if response.double_clicked() {
        next = default_plain.clamp(0.0, 1.0);
    }
    if (next - current).abs() > 1e-4 {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, next);
        setter.end_set_parameter(param);
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(4.0)));

        painter.text(
            pos2(rect.left() + 2.0, rect.top()),
            Align2::LEFT_TOP,
            label,
            font_ui_semibold(9.0),
            bar_accent.light,
        );
        painter.text(
            pos2(rect.left() + 50.0, rect.top() + 1.0),
            Align2::LEFT_TOP,
            sublabel,
            font_data(7.5),
            palette::MUTED,
        );
        painter.text(
            pos2(rect.right() - 2.0, rect.top()),
            Align2::RIGHT_TOP,
            format!("{:.0}%", next * 100.0),
            font_data_medium(9.0),
            palette::TEXT,
        );

        painter.rect_filled(track, CornerRadius::same(radius::WELL), SLATE_WELL);
        if next > 0.002 {
            let fill_x = track.left() + track.width() * next;
            paint::clipped_horizontal_gradient(
                &painter,
                track,
                fill_x,
                &[
                    (0.0, bar_accent.dark),
                    (0.85, bar_accent.base),
                    (1.0, bar_accent.light),
                ],
            );
            let cap_x = fill_x.clamp(track.left() + 2.0, track.right() - 1.0);
            painter.line_segment(
                [
                    pos2(cap_x, track.top() + 1.0),
                    pos2(cap_x, track.bottom() - 1.0),
                ],
                Stroke::new(2.0, palette::MIST),
            );
        }
        painter.rect_stroke(
            track,
            CornerRadius::same(radius::WELL),
            Stroke::new(
                1.0,
                if response.hovered() || response.dragged() {
                    with_alpha(bar_accent.base, 190)
                } else {
                    SLATE_BORDER
                },
            ),
            StrokeKind::Inside,
        );
    }

    let _ = id_source;
    response
}

#[allow(clippy::too_many_arguments)]
fn param_slider(
    ui: &mut Ui,
    id_source: &'static str,
    label: &str,
    param: &FloatParam,
    default_plain: f32,
    use_normalized: bool,
    bar_accent: Accent,
    height: f32,
    setter: &ParamSetter<'_>,
) -> Response {
    let width = ui.available_width().max(60.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let track_h = 6.0;
    let track_y = rect.top() + 17.0;
    let track = Rect::from_min_max(
        pos2(rect.left() + 4.0, track_y),
        pos2(
            rect.right() - 4.0,
            (track_y + track_h).min(rect.bottom() - 2.0),
        ),
    );

    let current_norm = param.unmodulated_normalized_value().clamp(0.0, 1.0);
    let mut next_norm = current_norm;

    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        next_norm = ((pointer.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
    }
    if response.double_clicked() {
        if use_normalized {
            next_norm = param.preview_normalized(default_plain).clamp(0.0, 1.0);
        } else {
            setter.begin_set_parameter(param);
            setter.set_parameter(param, default_plain);
            setter.end_set_parameter(param);
            next_norm = param.unmodulated_normalized_value().clamp(0.0, 1.0);
        }
    } else if (next_norm - current_norm).abs() > 1e-4 {
        setter.begin_set_parameter(param);
        if use_normalized {
            setter.set_parameter_normalized(param, next_norm);
        } else {
            let plain = param.preview_plain(next_norm);
            setter.set_parameter(param, plain);
        }
        setter.end_set_parameter(param);
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui
            .painter()
            .with_clip_rect(ui.clip_rect().intersect(rect.expand(6.0)));

        let readout = format_param_short(label, param.value());
        painter.text(
            pos2(rect.left() + 2.0, rect.top()),
            Align2::LEFT_TOP,
            label,
            font_ui_semibold(8.5),
            palette::MUTED,
        );
        painter.text(
            pos2(rect.right() - 2.0, rect.top()),
            Align2::RIGHT_TOP,
            readout,
            font_data_medium(8.5),
            bar_accent.light,
        );

        painter.rect_filled(track, CornerRadius::same(radius::PILL), SLATE_BORDER);
        let handle_x = track.left() + track.width() * next_norm;
        if next_norm > 0.002 {
            paint::clipped_horizontal_gradient(
                &painter,
                track,
                handle_x,
                &[
                    (0.0, bar_accent.dark),
                    (0.8, bar_accent.base),
                    (1.0, bar_accent.light),
                ],
            );
        }
        let handle = pos2(handle_x, track.center().y);
        let handle_r = if response.hovered() || response.dragged() {
            5.0
        } else {
            4.2
        };
        painter.circle_filled(handle, handle_r, palette::MIST);
        painter.circle_stroke(
            handle,
            handle_r,
            Stroke::new(1.0, with_alpha(bar_accent.base, 210)),
        );
    }

    let _ = id_source;
    response
}

fn format_param_short(label: &str, value: f32) -> String {
    match label {
        "PRE" => value_text(value, 0, " ms").to_string(),
        "LOW CUT" => value_text(value, 0, " Hz").to_string(),
        _ => value_text(value * 100.0, 0, "%").to_string(),
    }
}

fn draw_knob_cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(width, ui.available_height()),
        Layout::top_down(Align::Center),
        add,
    );
}

#[inline]
fn linear_to_meter_norm(linear: f32) -> f32 {
    if !linear.is_finite() || linear <= 1e-4 {
        return 0.0;
    }
    let db = (20.0 * linear.log10()).clamp(-60.0, 0.0);
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{STATUS_READY, UiCommand};
    use egui::{Event, Modifiers, PointerButton, Pos2};
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::plugin::PluginState;
    use nice_plug::prelude::PluginApi;
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;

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

    fn test_app() -> (
        PercussionEditorApp,
        Arc<PercussionParams>,
        Arc<SharedState>,
        GuiContext,
    ) {
        let params = Arc::new(PercussionParams::default());
        let shared = SharedState::new();
        let mut app = PercussionEditorApp::new(Arc::clone(&params), Arc::clone(&shared));
        let gui = GuiContext::new(Arc::new(DummyGuiContext));
        app.gui = Some(gui.clone());
        (app, params, shared, gui)
    }

    fn run_frame_raw(
        ctx: &egui::Context,
        app: &mut PercussionEditorApp,
        gui: &GuiContext,
        size: Vec2,
        time: f64,
        events: Vec<Event>,
    ) -> egui::FullOutput {
        let mut raw_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), size)),
            time: Some(time),
            focused: true,
            events,
            ..Default::default()
        };
        raw_input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(1.0);
        ctx.run_ui(raw_input, |ui| {
            let setter = gui.param_setter();
            app.draw(ui, &setter);
        })
    }

    fn run_frame(
        ctx: &egui::Context,
        app: &mut PercussionEditorApp,
        gui: &GuiContext,
        size: Vec2,
        time: f64,
        events: Vec<Event>,
    ) -> egui::FullOutput {
        let mut output = run_frame_raw(ctx, app, gui, size, time, events);
        output.textures_delta.clear();
        output
    }

    #[test]
    fn renders_cleanly_at_default_and_compact_sizes() {
        for (width, height) in [(CANVAS_WIDTH, CANVAS_HEIGHT), (860.0, 580.0)] {
            let (mut app, _params, _shared, gui) = test_app();
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx);

            let output = run_frame(&ctx, &mut app, &gui, vec2(width, height), 0.0, vec![]);
            let primitives = ctx.tessellate(output.shapes, 1.0);
            assert!(
                !primitives.is_empty(),
                "editor tessellated empty mesh at {width}x{height}"
            );
            for clipped in &primitives {
                if let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive {
                    for vertex in &mesh.vertices {
                        assert!(vertex.pos.is_finite());
                    }
                }
            }
            assert!(app.last_viewport_rect.width() >= width - 1.0);
            assert!(
                app.last_viewport_rect
                    .expand(1.5)
                    .contains_rect(app.last_content_rect),
                "content {:?} escaped viewport {:?} at {width}x{height}",
                app.last_content_rect,
                app.last_viewport_rect
            );
        }
    }

    #[test]
    fn clicking_pad_selects_it_and_enqueues_note_on() {
        let (mut app, _params, shared, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.0,
            vec![],
        );
        assert_eq!(app.selected_pad, 0);

        // Click pad 4 (ANVIL HIT, MIDI 40)
        let target = app.pad_rects[4].center();
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.05,
            vec![Event::PointerMoved(target)],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.10,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            }],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.15,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            }],
        );

        assert_eq!(app.selected_pad, 4);
        let cmd = shared
            .commands
            .pop()
            .expect("expected queued NoteOn command");
        match cmd {
            UiCommand::NoteOn {
                note,
                velocity,
                delay,
            } => {
                assert_eq!(note, PAD_SPECS[4].midi_note);
                assert!(velocity > 0);
                assert_eq!(delay, 0);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(shared.commands.pop().is_none(), "expected single NoteOn");
    }

    #[test]
    fn clicking_midi_strip_selects_pad_and_enqueues_note_on() {
        let (mut app, _params, shared, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.0,
            vec![],
        );

        let target = app.strip_rects[7].center();
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.05,
            vec![
                Event::PointerMoved(target),
                Event::PointerButton {
                    pos: target,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::default(),
                },
            ],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.10,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            }],
        );

        assert_eq!(app.selected_pad, 7);
        match shared.commands.pop() {
            Some(UiCommand::NoteOn { note, velocity, .. }) => {
                assert_eq!(note, PAD_SPECS[7].midi_note);
                assert_eq!(velocity, 110);
            }
            other => panic!("expected NoteOn for strip click, got {other:?}"),
        }
    }

    #[test]
    fn switching_presets_updates_parameters_cleanly() {
        let (mut app, params, _shared, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.0,
            vec![],
        );
        assert_eq!(params.preset_sel.value(), 0);

        let target = app.preset_next_rect.center();
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.05,
            vec![Event::PointerMoved(target)],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.10,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            }],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(CANVAS_WIDTH, CANVAS_HEIGHT),
            0.15,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            }],
        );

        assert_eq!(params.preset_sel.value(), 1);
        let p1 = &FACTORY_PRESETS[1];
        assert!((params.kit_tune.value() - p1.kit_tune).abs() < 1e-4);
        assert!((params.kit_tone.value() - p1.kit_tone).abs() < 1e-4);
        assert!((params.space_size.value() - p1.space_size).abs() < 1e-4);
        assert!((params.space_mix.value() - p1.space_mix).abs() < 1e-4);
        assert!((params.p0.sub.value() - p1.pads[0].sub).abs() < 1e-4);
        assert!((params.p1.punch.value() - p1.pads[1].punch).abs() < 1e-4);
    }

    #[test]
    fn capture_editor_png_when_requested() {
        let Ok(path) = std::env::var("KLYNTONE_EDITOR_CAPTURE") else {
            return;
        };

        let (mut app, _params, shared, gui) = test_app();
        // Seed realistic active telemetry for the visual QA snapshot.
        shared.sfz.status.store(STATUS_READY, Ordering::Release);
        shared.set_active_voices(4);
        shared.set_peaks(0.74, 0.62);
        shared.set_cpu_percent(4.2);
        shared.set_pad_activity(0, 0.85);
        shared.set_pad_activity(1, 0.42);
        shared.set_pad_activity(4, 0.65);

        // Seed transient scope waveform (Layer A cyan + Layer B violet).
        for i in 0..SCOPE_SAMPLES {
            let t = i as f32 / (SCOPE_SAMPLES - 1) as f32;
            let env = (-t * 2.8).exp();
            let body = ((t * 38.0).sin() + 0.35 * (t * 76.0).sin()) * 0.78 * env;
            let sub = (t * 14.0 - t * t * 3.5).sin() * 0.92 * env;
            shared.scope_body[i].store(body.to_bits(), Ordering::Relaxed);
            shared.scope_sub[i].store(sub.to_bits(), Ordering::Relaxed);
        }
        shared.scope_write_idx.store(0, Ordering::Release);

        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let size = vec2(CANVAS_WIDTH, CANVAS_HEIGHT);
        let mut textures: HashMap<egui::TextureId, egui::ColorImage> = HashMap::new();
        let mut last_primitives = Vec::new();
        for frame in 0..3 {
            let mut output =
                run_frame_raw(&ctx, &mut app, &gui, size, frame as f64 * 0.033, vec![]);
            apply_textures(&mut textures, &output.textures_delta);
            output.textures_delta.clear();
            last_primitives = ctx.tessellate(std::mem::take(&mut output.shapes), 1.0);
        }

        let width = CANVAS_WIDTH.round() as usize;
        let height = CANVAS_HEIGHT.round() as usize;
        let rgba = rasterize_editor(width, height, &last_primitives, &textures);

        let out_path = std::path::Path::new(&path);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).expect("create snapshot parent directory");
        }
        let file = std::fs::File::create(out_path).expect("create snapshot file");
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(&rgba).expect("write png pixels");
    }

    fn apply_textures(
        textures: &mut HashMap<egui::TextureId, egui::ColorImage>,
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

    fn rasterize_editor(
        width: usize,
        height: usize,
        primitives: &[egui::ClippedPrimitive],
        textures: &HashMap<egui::TextureId, egui::ColorImage>,
    ) -> Vec<u8> {
        use egui::epaint::Primitive;

        let mut canvas = vec![
            [
                0x0B as f32 / 255.0,
                0x07 as f32 / 255.0,
                0x14 as f32 / 255.0,
                1.0,
            ];
            width * height
        ];

        for clipped in primitives {
            let Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            let texture = textures.get(&mesh.texture_id);
            let clip = clipped.clip_rect;
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let v0 = &mesh.vertices[triangle[0] as usize];
                let v1 = &mesh.vertices[triangle[1] as usize];
                let v2 = &mesh.vertices[triangle[2] as usize];
                let area = edge(v0.pos, v1.pos, v2.pos);
                if area.abs() < 1e-6 {
                    continue;
                }

                let min_x = v0
                    .pos
                    .x
                    .min(v1.pos.x)
                    .min(v2.pos.x)
                    .max(clip.left())
                    .max(0.0)
                    .floor() as usize;
                let max_x = v0
                    .pos
                    .x
                    .max(v1.pos.x)
                    .max(v2.pos.x)
                    .min(clip.right())
                    .min(width as f32)
                    .ceil() as usize;
                let min_y = v0
                    .pos
                    .y
                    .min(v1.pos.y)
                    .min(v2.pos.y)
                    .max(clip.top())
                    .max(0.0)
                    .floor() as usize;
                let max_y = v0
                    .pos
                    .y
                    .max(v1.pos.y)
                    .max(v2.pos.y)
                    .min(clip.bottom())
                    .min(height as f32)
                    .ceil() as usize;

                for y in min_y..max_y.min(height) {
                    for x in min_x..max_x.min(width) {
                        let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = edge(v1.pos, v2.pos, p) / area;
                        let w1 = edge(v2.pos, v0.pos, p) / area;
                        let w2 = edge(v0.pos, v1.pos, p) / area;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }

                        let u = w0 * v0.uv.x + w1 * v1.uv.x + w2 * v2.uv.x;
                        let v = w0 * v0.uv.y + w1 * v1.uv.y + w2 * v2.uv.y;
                        let texel = sample_texel(texture, u, v);
                        if texel[3] <= 0.0 {
                            continue;
                        }

                        let channel = |a: u8, b: u8, c: u8| {
                            (w0 * a as f32 + w1 * b as f32 + w2 * c as f32) / 255.0
                        };
                        let src = [
                            channel(v0.color.r(), v1.color.r(), v2.color.r()) * texel[0],
                            channel(v0.color.g(), v1.color.g(), v2.color.g()) * texel[1],
                            channel(v0.color.b(), v1.color.b(), v2.color.b()) * texel[2],
                            channel(v0.color.a(), v1.color.a(), v2.color.a()) * texel[3],
                        ];
                        let dst = &mut canvas[y * width + x];
                        let keep = 1.0 - src[3];
                        dst[0] = src[0] + dst[0] * keep;
                        dst[1] = src[1] + dst[1] * keep;
                        dst[2] = src[2] + dst[2] * keep;
                        dst[3] = src[3] + dst[3] * keep;
                    }
                }
            }
        }

        canvas
            .into_iter()
            .flat_map(|px| {
                [
                    (px[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (px[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (px[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (px[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                ]
            })
            .collect()
    }

    fn sample_texel(texture: Option<&egui::ColorImage>, u: f32, v: f32) -> [f32; 4] {
        let Some(image) = texture else {
            return [1.0, 1.0, 1.0, 1.0];
        };
        if (u <= 0.0001 && v <= 0.0001) || image.size[0] == 0 || image.size[1] == 0 {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let tw = image.size[0];
        let th = image.size[1];
        let x = (u.clamp(0.0, 1.0) * tw as f32 - 0.5).clamp(0.0, tw as f32 - 1.0);
        let y = (v.clamp(0.0, 1.0) * th as f32 - 0.5).clamp(0.0, th as f32 - 1.0);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(tw - 1);
        let y1 = (y0 + 1).min(th - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;

        let px = |px_x: usize, px_y: usize| -> [f32; 4] {
            let c = image.pixels[px_y * tw + px_x];
            [
                c.r() as f32 / 255.0,
                c.g() as f32 / 255.0,
                c.b() as f32 / 255.0,
                c.a() as f32 / 255.0,
            ]
        };
        let c00 = px(x0, y0);
        let c10 = px(x1, y0);
        let c01 = px(x0, y1);
        let c11 = px(x1, y1);
        let mut out = [0.0f32; 4];
        for ch in 0..4 {
            let top = c00[ch] * (1.0 - fx) + c10[ch] * fx;
            let bot = c01[ch] * (1.0 - fx) + c11[ch] * fx;
            out[ch] = top * (1.0 - fy) + bot * fy;
        }
        out
    }

    fn edge(a: Pos2, b: Pos2, c: Pos2) -> f32 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    }
}
