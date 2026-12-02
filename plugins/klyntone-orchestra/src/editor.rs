//! Klyntone Orchestra editor.
//!
//! The layout follows `design/README.md`: preset navigation and voice/CPU
//! readouts in the header, the orchestra tree and articulation list on the
//! left, the stage and performance macros in the centre, the (visual-only)
//! microphone mixers on the right, and the keyswitch strip along the bottom.
//!
//! Everything that can be real is wired to the manifest and the SFZ engine:
//! the tree and articulation lists come from `presets/sonatina.json`, keyswitch
//! clicks send real note on/off pairs to libsfizz, and the macros are MIDI CCs.
//! The Close/Room/Hall faders remain a visual representation of the library's
//! single perspective; they do not invent multi-mic control.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use egui::{
    Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, Response, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::{Frame as EditorFrame, NiceEguiApp};

use crate::engine::{MAX_VOICES, STATUS_ERROR, STATUS_LOADING, STATUS_READY, SharedState};
use crate::manifest::{self, Manifest, note_name};
use crate::theme::{self, palette, radius};
use crate::{CC_DYNAMICS, CC_EXPRESSION, CC_VIBRATO, OrchestraParams};

/// The egui application owned by the plugin editor.
pub struct OrchestraApp {
    params: Arc<OrchestraParams>,
    shared: Arc<SharedState>,
    manifest: Arc<Manifest>,
    installed: bool,
    root_hint: String,
    gui: Option<GuiContext>,
    /// One entry per manifest group.
    expanded: Vec<bool>,
}

impl OrchestraApp {
    pub fn new(
        params: Arc<OrchestraParams>,
        shared: Arc<SharedState>,
        manifest: Option<Arc<Manifest>>,
        root: Option<PathBuf>,
    ) -> Self {
        let manifest = manifest.unwrap_or_else(|| Arc::new(Manifest::empty()));
        let installed = manifest.is_installed();
        let root_hint = root
            .map(|path| path.display().to_string())
            .or_else(|| {
                manifest::candidate_roots()
                    .first()
                    .map(|p| p.display().to_string())
            })
            .unwrap_or_else(|| format!("~/.local/share/{}", manifest::DEFAULT_SUBPATH));

        let mut expanded = vec![false; manifest.groups.len()];
        if let Some(first) = expanded.first_mut() {
            *first = true;
        }

        Self {
            params,
            shared,
            manifest,
            installed,
            root_hint,
            gui: None,
            expanded,
        }
    }

    // -----------------------------------------------------------------------
    // Selection helpers
    // -----------------------------------------------------------------------

    fn selected_instrument(&self) -> usize {
        let last = self.manifest.instruments.len().saturating_sub(1);
        (self.params.instrument.value().max(0) as usize).min(last)
    }

    fn selected_articulation(&self) -> usize {
        let count = self
            .manifest
            .instrument(self.selected_instrument())
            .map_or(0, |instrument| instrument.articulations.len());
        if count == 0 {
            0
        } else {
            (self.params.articulation.value().max(0) as usize).min(count - 1)
        }
    }

    fn selected_instrument_name(&self) -> String {
        self.manifest
            .instrument(self.selected_instrument())
            .map(|instrument| instrument.name.clone())
            .unwrap_or_else(|| "Sin instrumento".to_owned())
    }

    fn preset_label(&self) -> String {
        let instrument = self.selected_instrument();
        let articulation = self.selected_articulation();
        match (
            self.manifest.instrument(instrument),
            self.manifest.articulation(instrument, articulation),
        ) {
            (Some(instrument), Some(articulation)) => {
                format!("{} · {}", instrument.name, articulation.name)
            }
            (Some(instrument), None) => instrument.name.clone(),
            _ => "Sonatina no instalada".to_owned(),
        }
    }

    fn select_instrument(&self, setter: &ParamSetter, index: usize) {
        let index = index.min(self.manifest.instruments.len().saturating_sub(1)) as i32;
        setter.begin_set_parameter(&self.params.instrument);
        setter.set_parameter(&self.params.instrument, index);
        setter.end_set_parameter(&self.params.instrument);
        setter.begin_set_parameter(&self.params.articulation);
        setter.set_parameter(&self.params.articulation, 0);
        setter.end_set_parameter(&self.params.articulation);
    }

    fn select_articulation(&self, setter: &ParamSetter, instrument: usize, articulation: usize) {
        // Send the real keyswitch note on/off pair before selecting the
        // articulation. For a keyswitch-master SFZ the note performs the switch;
        // for standalone articulation SFZs it is harmless.
        if let Some(keyswitch) = self
            .manifest
            .articulation(instrument, articulation)
            .and_then(|articulation| articulation.keyswitch.as_ref())
            .and_then(|keyswitch| keyswitch.midi())
        {
            self.shared.send_note_on(keyswitch, 100, 0);
            self.shared.send_note_off(keyswitch, 0, 1);
        }

        setter.begin_set_parameter(&self.params.instrument);
        setter.set_parameter(&self.params.instrument, instrument as i32);
        setter.end_set_parameter(&self.params.instrument);
        setter.begin_set_parameter(&self.params.articulation);
        setter.set_parameter(&self.params.articulation, articulation as i32);
        setter.end_set_parameter(&self.params.articulation);
    }

    fn set_macro(&self, setter: &ParamSetter, param: &FloatParam, value: f32) {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, value.clamp(0.0, 1.0));
        setter.end_set_parameter(param);
    }

    // -----------------------------------------------------------------------
    // Header
    // -----------------------------------------------------------------------

    fn header(&mut self, ui: &mut Ui, size: Vec2, setter: &ParamSetter) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter();

        painter.rect_filled(rect, CornerRadius::same(radius::PANEL), palette::N1);
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(rect.width(), 18.0)),
            CornerRadius::same(radius::PANEL),
            Color32::from_rgba_unmultiplied(0x1D, 0x29, 0x34, 120),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius::PANEL),
            Stroke::new(1.0, palette::N3),
            StrokeKind::Inside,
        );
        painter.line_segment(
            [
                pos2(rect.left() + 1.0, rect.bottom()),
                pos2(rect.right() - 1.0, rect.bottom()),
            ],
            Stroke::new(1.0, palette::COMMAND_BAR_BORDER),
        );

        // Original arc mark, inspired by the Klyntone logo.
        let mark_centre = pos2(rect.left() + 32.0, rect.top() + 35.0);
        draw_arc(
            painter,
            mark_centre,
            12.0,
            12.0,
            std::f32::consts::PI,
            std::f32::consts::TAU,
            Stroke::new(1.6, palette::A500),
        );
        draw_arc(
            painter,
            mark_centre,
            7.0,
            7.0,
            std::f32::consts::PI,
            std::f32::consts::TAU,
            Stroke::new(1.0, palette::A300),
        );
        painter.line_segment(
            [
                pos2(mark_centre.x - 12.0, mark_centre.y + 5.0),
                pos2(mark_centre.x + 12.0, mark_centre.y + 5.0),
            ],
            Stroke::new(1.0, palette::N6),
        );

        painter.text(
            pos2(rect.left() + 54.0, rect.top() + 16.0),
            Align2::LEFT_TOP,
            "KLYNTONE",
            theme::font_display(20.0),
            palette::N9,
        );
        painter.text(
            pos2(rect.left() + 55.0, rect.top() + 42.0),
            Align2::LEFT_TOP,
            "O R C H E S T R A",
            theme::font_ui_semibold(7.5),
            palette::N7,
        );

        // Preset selector.
        let preset_box =
            Rect::from_center_size(pos2(rect.center().x, rect.top() + 33.0), vec2(420.0, 38.0));
        painter.rect_filled(
            preset_box,
            CornerRadius::same(radius::CONTROL),
            Color32::from_rgba_unmultiplied(0x10, 0x16, 0x1C, 175),
        );
        painter.rect_stroke(
            preset_box,
            CornerRadius::same(radius::CONTROL),
            Stroke::new(1.0, palette::N5),
            StrokeKind::Inside,
        );

        let prev_rect = Rect::from_center_size(
            pos2(preset_box.left() + 20.0, preset_box.center().y),
            vec2(24.0, 24.0),
        );
        let next_rect = Rect::from_center_size(
            pos2(preset_box.right() - 20.0, preset_box.center().y),
            vec2(24.0, 24.0),
        );
        let prev = ui.interact(prev_rect, ui.scope_id().with("preset_prev"), Sense::click());
        let next = ui.interact(next_rect, ui.scope_id().with("preset_next"), Sense::click());

        let instrument_count = self.manifest.instruments.len();
        let selected = self.selected_instrument();
        if instrument_count > 0 && prev.clicked() {
            let next_index = (selected + instrument_count - 1) % instrument_count;
            self.select_instrument(setter, next_index);
        }
        if instrument_count > 0 && next.clicked() {
            let next_index = (selected + 1) % instrument_count;
            self.select_instrument(setter, next_index);
        }

        let painter = ui.painter();
        chevron(
            painter,
            prev_rect.center(),
            -1.0,
            if prev.hovered() {
                palette::N9
            } else {
                palette::N7
            },
        );
        chevron(
            painter,
            next_rect.center(),
            1.0,
            if next.hovered() {
                palette::N9
            } else {
                palette::N7
            },
        );

        painter.text(
            pos2(preset_box.center().x, preset_box.top() + 7.0),
            Align2::CENTER_TOP,
            format!(
                "PRESET {:02} / {:02}",
                if instrument_count == 0 {
                    0
                } else {
                    selected + 1
                },
                instrument_count
            ),
            theme::font_ui_semibold(7.0),
            palette::N7,
        );
        painter.text(
            pos2(preset_box.center().x, preset_box.top() + 19.0),
            Align2::CENTER_TOP,
            truncate(&self.preset_label(), 46),
            theme::font_ui_medium(12.0),
            palette::N9,
        );

        // Voice/CPU block.
        let voices = self.shared.active_voices.load(Ordering::Relaxed);
        let cpu = self.shared.cpu_percent();
        // Keep the readouts clear of the CPU bar cluster on the far right. The
        // previous positions put the tallest bars underneath the "CPU" label
        // and the percentage value.
        let divider_one = rect.right() - 224.0;
        let divider_two = rect.right() - 152.0;
        painter.line_segment(
            [
                pos2(divider_one, rect.top() + 20.0),
                pos2(divider_one, rect.top() + 46.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x37, 0x4D, 0x62, 140)),
        );
        painter.line_segment(
            [
                pos2(divider_two, rect.top() + 20.0),
                pos2(divider_two, rect.top() + 46.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x37, 0x4D, 0x62, 140)),
        );

        painter.text(
            pos2(divider_one + 10.0, rect.top() + 18.0),
            Align2::LEFT_TOP,
            "VOCES",
            theme::font_ui_semibold(7.0),
            palette::N7,
        );
        painter.text(
            pos2(divider_one + 10.0, rect.top() + 32.0),
            Align2::LEFT_TOP,
            format!("{voices:02}"),
            theme::font_data_medium(13.0),
            palette::N9,
        );
        painter.text(
            pos2(divider_two + 10.0, rect.top() + 18.0),
            Align2::LEFT_TOP,
            "CPU",
            theme::font_ui_semibold(7.0),
            palette::N7,
        );
        painter.text(
            pos2(divider_two + 10.0, rect.top() + 32.0),
            Align2::LEFT_TOP,
            format!("{cpu:.0}%"),
            theme::font_data_medium(13.0),
            palette::N9,
        );

        let bars_left = rect.right() - 66.0;
        let lit = ((cpu / 100.0) * 6.0).round().clamp(0.0, 6.0) as usize;
        for index in 0..6 {
            let height = [8.0, 14.0, 20.0, 11.0, 16.0, 6.0][index];
            let bar = Rect::from_min_max(
                pos2(bars_left + index as f32 * 7.0, rect.top() + 40.0 - height),
                pos2(bars_left + index as f32 * 7.0 + 4.0, rect.top() + 40.0),
            );
            painter.rect_filled(
                bar,
                CornerRadius::same(1),
                if index < lit {
                    palette::A500
                } else {
                    palette::N5
                },
            );
        }
    }

    // -----------------------------------------------------------------------
    // Orchestra tree and articulations
    // -----------------------------------------------------------------------

    fn orchestra_panel(&mut self, ui: &mut Ui, size: Vec2, setter: &ParamSetter) {
        panel(ui, size, |ui| {
            ui.set_width(size.x - 24.0);
            panel_header(
                ui,
                "ORQUESTA",
                &format!("{}", self.manifest.instruments.len()),
            );
            hairline(ui);

            let notice_height: f32 = if self.installed { 0.0 } else { 42.0 };
            if !self.installed {
                self.missing_library_notice(ui);
            }

            let tree_height = (200.0 - notice_height).max(80.0);
            ScrollArea::vertical()
                .id_salt("klyntone_orchestra_tree")
                .max_height(tree_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.orchestra_tree(ui, setter);
                });

            ui.add_space(4.0);
            hairline(ui);
            ui.add_space(4.0);
            panel_header(ui, "ARTICULACIONES", "KEYSWITCH");
            ui.add_space(3.0);

            let list_height = ui.available_height().max(40.0);
            ScrollArea::vertical()
                .id_salt("klyntone_articulations")
                .max_height(list_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.articulation_list(ui, setter);
                });
        });
    }

    fn missing_library_notice(&self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), palette::N2);
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius::CONTROL),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xDC, 0x9E, 0x4C, 170)),
            StrokeKind::Inside,
        );
        painter.circle_filled(
            pos2(rect.left() + 10.0, rect.top() + 13.0),
            3.0,
            palette::WARNING,
        );
        painter.text(
            pos2(rect.left() + 19.0, rect.top() + 7.0),
            Align2::LEFT_TOP,
            "SONATINA NO INSTALADA",
            theme::font_ui_semibold(8.0),
            palette::WARNING,
        );
        painter.text(
            pos2(rect.left() + 8.0, rect.top() + 23.0),
            Align2::LEFT_TOP,
            truncate(&self.root_hint, 40),
            theme::font_data(6.8),
            palette::N7,
        );
    }

    fn orchestra_tree(&mut self, ui: &mut Ui, setter: &ParamSetter) {
        let selected = self.selected_instrument();
        let groups: Vec<(String, String, usize)> = self
            .manifest
            .groups
            .iter()
            .map(|group| {
                (
                    group.id.clone(),
                    group.name.clone(),
                    self.manifest.instruments_in_group(&group.id).count(),
                )
            })
            .collect();

        for (group_index, (group_id, group_name, count)) in groups.iter().enumerate() {
            let (row, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
            let expanded = self.expanded.get(group_index).copied().unwrap_or(false);
            let painter = ui.painter();
            if response.hovered() {
                painter.rect_filled(row, CornerRadius::same(radius::CONTROL), palette::N2);
            }
            painter.circle_filled(
                pos2(row.left() + 4.0, row.center().y),
                2.5,
                palette::TRACKS[group_index % palette::TRACKS.len()],
            );
            if expanded {
                painter.add(Shape::line(
                    vec![
                        pos2(row.left() + 14.0, row.center().y - 2.0),
                        pos2(row.left() + 17.0, row.center().y + 2.0),
                        pos2(row.left() + 20.0, row.center().y - 2.0),
                    ],
                    Stroke::new(1.2, palette::N7),
                ));
            } else {
                painter.add(Shape::line(
                    vec![
                        pos2(row.left() + 16.0, row.center().y - 3.0),
                        pos2(row.left() + 19.0, row.center().y),
                        pos2(row.left() + 16.0, row.center().y + 3.0),
                    ],
                    Stroke::new(1.2, palette::N7),
                ));
            }
            painter.text(
                pos2(row.left() + 27.0, row.center().y),
                Align2::LEFT_CENTER,
                group_name.to_uppercase(),
                theme::font_ui_semibold(8.5),
                if expanded { palette::N8 } else { palette::N7 },
            );
            painter.text(
                pos2(row.right(), row.center().y),
                Align2::RIGHT_CENTER,
                format!("{count}"),
                theme::font_data(8.0),
                palette::N7,
            );
            if response.clicked() {
                if let Some(slot) = self.expanded.get_mut(group_index) {
                    *slot = !expanded;
                }
            }

            if !expanded {
                continue;
            }

            for (instrument_index, instrument) in self
                .manifest
                .instruments_in_group(group_id)
                .collect::<Vec<_>>()
            {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                let is_selected = selected == instrument_index;

                let painter = ui.painter();
                if is_selected {
                    painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), palette::A900);
                    painter.rect_filled(
                        Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
                        CornerRadius::same(1),
                        palette::A500,
                    );
                } else if response.hovered() {
                    painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), palette::N2);
                }

                painter.text(
                    pos2(rect.left() + 30.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    truncate(&instrument.name, 20),
                    if is_selected {
                        theme::font_ui_medium(11.0)
                    } else {
                        theme::font_ui(11.0)
                    },
                    if is_selected {
                        palette::N9
                    } else {
                        palette::N8
                    },
                );
                painter.text(
                    pos2(rect.right() - 6.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    format!("{}", instrument.articulations.len()),
                    theme::font_data(8.0),
                    palette::N7,
                );
                if is_selected {
                    painter.circle_filled(
                        pos2(rect.right() - 22.0, rect.center().y),
                        2.2,
                        palette::A500,
                    );
                }

                if response.clicked() {
                    self.select_instrument(setter, instrument_index);
                }
            }
        }
    }

    fn articulation_list(&mut self, ui: &mut Ui, setter: &ParamSetter) {
        let instrument = self.selected_instrument();
        let selected = self.selected_articulation();
        let Some(definition) = self.manifest.instrument(instrument) else {
            ui.label("Sin instrumento");
            return;
        };

        for (index, articulation) in definition.articulations.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
            let is_selected = selected == index;
            let painter = ui.painter();

            if is_selected {
                painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), palette::A900);
                painter.rect_filled(
                    Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
                    CornerRadius::same(1),
                    palette::A500,
                );
            } else if response.hovered() {
                painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), palette::N2);
            }

            painter.text(
                pos2(rect.left() + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                truncate(&articulation.name, 22),
                if is_selected {
                    theme::font_ui_medium(11.0)
                } else {
                    theme::font_ui(11.0)
                },
                if is_selected {
                    palette::N9
                } else {
                    palette::N8
                },
            );

            let keyswitch = articulation.keyswitch.as_ref();
            let label = keyswitch
                .and_then(|keyswitch| keyswitch.note_name())
                .unwrap_or_else(|| "—".to_owned());
            let chip = Rect::from_center_size(
                pos2(rect.right() - 28.0, rect.center().y),
                vec2(42.0, 16.0),
            );
            painter.rect_filled(
                chip,
                CornerRadius::same(3),
                if is_selected {
                    palette::A700
                } else {
                    palette::N3
                },
            );
            painter.rect_stroke(
                chip,
                CornerRadius::same(3),
                Stroke::new(
                    1.0,
                    if keyswitch.is_some() {
                        if is_selected {
                            palette::A500
                        } else {
                            palette::N5
                        }
                    } else {
                        palette::N4
                    },
                ),
                StrokeKind::Inside,
            );
            painter.text(
                chip.center(),
                Align2::CENTER_CENTER,
                label,
                theme::font_data(8.0),
                if is_selected {
                    palette::A200
                } else {
                    palette::N7
                },
            );

            if response.clicked() {
                self.select_articulation(setter, instrument, index);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Stage and macros
    // -----------------------------------------------------------------------

    fn stage_panel(&mut self, ui: &mut Ui, size: Vec2, setter: &ParamSetter) {
        panel(ui, size, |ui| {
            ui.set_width(size.x - 24.0);
            panel_header(ui, "ESCENARIO", "SALA A");
            ui.add_space(5.0);

            let stage_height = (size.y - 184.0).max(180.0);
            let (stage, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), stage_height), Sense::hover());
            self.paint_stage(ui, stage);

            ui.add_space(4.0);
            hairline(ui);
            ui.add_space(5.0);
            panel_header(ui, "MACROS", "MIDI CC");
            ui.add_space(8.0);

            let width = ui.available_width();
            let dynamics = self.params.dynamics.value();
            let expression = self.params.expression.value();
            let vibrato = self.params.vibrato.value();
            let modulation = self.params.modulation.value();

            ui.horizontal(|ui| {
                let total = 92.0 * 3.0 + 20.0 * 2.0 + 24.0 + 52.0;
                ui.add_space(((width - total) * 0.5).max(0.0));

                if let Some(value) = macro_knob(
                    ui,
                    "DINÁMICA",
                    dynamics,
                    &format!("CC {CC_DYNAMICS}"),
                    palette::A500,
                ) {
                    self.set_macro(setter, &self.params.dynamics, value);
                }
                ui.add_space(20.0);
                if let Some(value) = macro_knob(
                    ui,
                    "EXPRESIÓN",
                    expression,
                    &format!("CC {CC_EXPRESSION}"),
                    palette::SUCCESS,
                ) {
                    self.set_macro(setter, &self.params.expression, value);
                }
                ui.add_space(20.0);
                if let Some(value) = macro_knob(
                    ui,
                    "VIBRATO",
                    vibrato,
                    &format!("CC {CC_VIBRATO}"),
                    palette::WARNING,
                ) {
                    self.set_macro(setter, &self.params.vibrato, value);
                }
                ui.add_space(24.0);
                if let Some(value) = mod_wheel(ui, modulation) {
                    self.set_macro(setter, &self.params.modulation, value);
                }
            });
        });
    }

    fn paint_stage(&self, ui: &mut Ui, rect: Rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(radius::PANEL), palette::N0);
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius::PANEL),
            Stroke::new(1.0, palette::N2),
            StrokeKind::Inside,
        );

        let centre = pos2(rect.center().x, rect.bottom() - 20.0);

        // Soft glow.
        for (radius, alpha) in [(150.0, 8), (110.0, 10), (72.0, 14)] {
            painter.circle_filled(
                pos2(rect.center().x, rect.top() + 128.0),
                radius,
                Color32::from_rgba_unmultiplied(0x4C, 0xAA, 0xCA, alpha),
            );
        }

        // Two light beams converging on the stage.
        let beam_alpha = Color32::from_rgba_unmultiplied(0x90, 0xCB, 0xDF, 16);
        painter.add(Shape::convex_polygon(
            vec![
                pos2(rect.left() + rect.width() * 0.28, rect.top()),
                pos2(rect.left() + rect.width() * 0.36, rect.top()),
                pos2(centre.x - 12.0, centre.y - 24.0),
                pos2(centre.x - 42.0, centre.y - 24.0),
            ],
            beam_alpha,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            vec![
                pos2(rect.left() + rect.width() * 0.64, rect.top()),
                pos2(rect.left() + rect.width() * 0.72, rect.top()),
                pos2(centre.x + 42.0, centre.y - 24.0),
                pos2(centre.x + 12.0, centre.y - 24.0),
            ],
            beam_alpha,
            Stroke::NONE,
        ));

        // Concentric shell.
        for ring in 0..5 {
            let radius_x = 176.0 + ring as f32 * 32.0;
            let radius_y = 52.0 + ring as f32 * 13.0;
            let alpha = [128, 86, 58, 36, 20][ring];
            draw_arc(
                painter,
                centre,
                radius_x,
                radius_y,
                std::f32::consts::PI,
                std::f32::consts::TAU,
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(0x37, 0x4D, 0x62, alpha),
                ),
            );
        }

        // Stage floor.
        painter.add(Shape::ellipse_filled(
            centre,
            vec2(250.0, 24.0),
            Color32::from_rgba_unmultiplied(0x16, 0x21, 0x2B, 235),
        ));
        painter.add(Shape::ellipse_stroke(
            centre,
            vec2(250.0, 24.0),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x46, 0x62, 0x7C, 80)),
        ));
        painter.add(Shape::ellipse_filled(
            pos2(centre.x, centre.y + 11.0),
            vec2(232.0, 12.0),
            Color32::from_rgba_unmultiplied(0x4C, 0xAA, 0xCA, 22),
        ));

        // Section markers. Their positions are decorative; only the section
        // that matches the selected instrument is highlighted so the stage
        // reads like the mockup instead of lighting up every string desk.
        let (selected_group, selected_name) = self
            .manifest
            .instrument(self.selected_instrument())
            .map(|instrument| (instrument.group.as_str(), instrument.name.as_str()))
            .unwrap_or(("", ""));
        let selected_section = section_for(selected_name, selected_group);
        let markers = [
            ("MADERAS", "woodwinds", 0.34, 0.45),
            ("METALES", "brass", 0.50, 0.40),
            ("PERCUSIÓN", "percussion", 0.66, 0.45),
            ("VIOLINES I", "violins1", 0.28, 0.64),
            ("VIOLINES II", "violins2", 0.39, 0.67),
            ("VIOLAS", "violas", 0.50, 0.69),
            ("CELLI", "celli", 0.61, 0.67),
            ("CONTRABAJOS", "basses", 0.72, 0.64),
        ];
        for (label, section, x, y) in markers {
            let selected = selected_section == section;
            let position = pos2(
                rect.left() + rect.width() * x,
                rect.top() + rect.height() * y,
            );
            if selected {
                painter.circle_filled(position, 3.4, palette::A500);
                painter.circle_stroke(
                    position,
                    9.0,
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x4C, 0xAA, 0xCA, 80)),
                );
            } else {
                painter.circle_filled(position, 2.6, palette::N7);
            }
            painter.text(
                pos2(position.x, position.y + 13.0),
                Align2::CENTER_TOP,
                label,
                theme::font_ui_semibold(9.0),
                if selected { palette::A300 } else { palette::N7 },
            );
        }

        // Status badge with real engine state.
        let (label, color) = if !self.installed {
            (
                "SONATINA NO INSTALADA · MOTOR EN SILENCIO".to_owned(),
                palette::WARNING,
            )
        } else {
            match self.shared.status() {
                STATUS_READY => (
                    format!(
                        "SONATINA · {}",
                        self.selected_instrument_name().to_uppercase()
                    ),
                    palette::SUCCESS,
                ),
                STATUS_LOADING => ("CARGANDO SFZ…".to_owned(), palette::WARNING),
                STATUS_ERROR => ("ERROR AL CARGAR EL SFZ".to_owned(), palette::DANGER),
                _ => ("MOTOR SFZ EN ESPERA".to_owned(), palette::N7),
            }
        };

        let badge = Rect::from_center_size(
            pos2(rect.center().x, rect.bottom() - 22.0),
            vec2(300.0, 18.0),
        );
        painter.rect_filled(
            badge,
            CornerRadius::same(radius::PILL),
            Color32::from_rgba_unmultiplied(0x10, 0x16, 0x1C, 210),
        );
        painter.rect_stroke(
            badge,
            CornerRadius::same(radius::PILL),
            Stroke::new(1.0, palette::N3),
            StrokeKind::Inside,
        );
        painter.circle_filled(pos2(badge.left() + 10.0, badge.center().y), 2.5, color);
        painter.text(
            pos2(badge.left() + 17.0, badge.center().y),
            Align2::LEFT_CENTER,
            truncate(&label, 44),
            theme::font_data(7.5),
            palette::N7,
        );
    }

    // -----------------------------------------------------------------------
    // Mixer
    // -----------------------------------------------------------------------

    fn mixer_panel(&mut self, ui: &mut Ui, size: Vec2, setter: &ParamSetter) {
        panel(ui, size, |ui| {
            ui.set_width(size.x - 24.0);
            panel_header(ui, "MEZCLA", "PERSPECTIVA ÚNICA");
            ui.add_space(3.0);

            let width = ui.available_width();
            // Let the mic faders absorb the extra vertical space so the mixer
            // fills the panel like the mockup instead of leaving a large gap
            // below the perspective note. 214 px is the compact minimum.
            let fader_height = (ui.available_height() - 169.0).clamp(214.0, 280.0);
            ui.horizontal(|ui| {
                let fader_width = (width - 16.0) / 3.0;
                fader(
                    ui,
                    "CLOSE",
                    -2.4,
                    0.72,
                    palette::A500,
                    fader_width,
                    fader_height,
                );
                ui.add_space(8.0);
                fader(
                    ui,
                    "ROOM",
                    -8.0,
                    0.38,
                    palette::SUCCESS,
                    fader_width,
                    fader_height,
                );
                ui.add_space(8.0);
                fader(
                    ui,
                    "HALL",
                    -14.5,
                    0.22,
                    palette::WARNING,
                    fader_width,
                    fader_height,
                );
            });

            ui.add_space(4.0);
            hairline(ui);
            ui.add_space(5.0);
            panel_header(ui, "SALIDA", "STEREO");
            ui.add_space(3.0);

            let peak = self.shared.peak();
            meter(ui, "L", peak, peak);
            meter(ui, "R", peak, peak);
            ui.add_space(2.0);
            scale_row(ui);
            ui.add_space(4.0);

            let gain = self.params.gain.value();
            let normalized = self.params.gain.modulated_normalized_value();
            let (value_rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            let painter = ui.painter();
            painter.text(
                pos2(value_rect.left(), value_rect.center().y),
                Align2::LEFT_CENTER,
                format!("{gain:.1}"),
                theme::font_data_medium(22.0),
                palette::N9,
            );
            let value_width = painter
                .layout_no_wrap(
                    format!("{gain:.1}"),
                    theme::font_data_medium(22.0),
                    palette::N9,
                )
                .size()
                .x;
            painter.text(
                pos2(
                    value_rect.left() + value_width + 4.0,
                    value_rect.center().y + 3.0,
                ),
                Align2::LEFT_CENTER,
                "dB",
                theme::font_data(9.0),
                palette::N7,
            );
            let peak_db = if peak > 1e-6 {
                format!("PICO {:.1}", 20.0 * peak.log10())
            } else {
                "PICO -inf".to_owned()
            };
            painter.text(
                pos2(value_rect.right(), value_rect.center().y),
                Align2::RIGHT_CENTER,
                peak_db,
                theme::font_data(7.5),
                palette::N7,
            );

            let slider = master_slider(ui, normalized);
            if slider.dragged() || slider.clicked() {
                if let Some(pointer) = slider.interact_pointer_pos() {
                    let next =
                        ((pointer.x - slider.rect.left()) / slider.rect.width()).clamp(0.0, 1.0);
                    setter.begin_set_parameter(&self.params.gain);
                    setter.set_parameter_normalized(&self.params.gain, next);
                    setter.end_set_parameter(&self.params.gain);
                }
            }

            ui.add_space(3.0);
            let (labels, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
            let painter = ui.painter();
            painter.text(
                pos2(labels.left(), labels.center().y),
                Align2::LEFT_CENTER,
                "MASTER",
                theme::font_ui_semibold(7.5),
                palette::N7,
            );
            painter.text(
                pos2(labels.right(), labels.center().y),
                Align2::RIGHT_CENTER,
                format!("{gain:.1} dB"),
                theme::font_data(8.0),
                palette::N7,
            );

            ui.add_space(5.0);
            let (note, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(note, CornerRadius::same(radius::CONTROL), palette::N2);
            painter.rect_stroke(
                note,
                CornerRadius::same(radius::CONTROL),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x37, 0x4D, 0x62, 150)),
                StrokeKind::Inside,
            );
            painter.text(
                pos2(note.left() + 8.0, note.top() + 6.0),
                Align2::LEFT_TOP,
                "PERSPECTIVA ÚNICA",
                theme::font_ui_semibold(7.5),
                palette::N8,
            );
            painter.text(
                pos2(note.left() + 8.0, note.top() + 19.0),
                Align2::LEFT_TOP,
                "Close / Room / Hall: solo visuales.",
                theme::font_ui(7.3),
                palette::N7,
            );
            painter.text(
                pos2(note.left() + 8.0, note.top() + 31.0),
                Align2::LEFT_TOP,
                "Sonatina usa una sola perspectiva.",
                theme::font_ui(7.3),
                palette::N7,
            );

            let _ = setter;
        });
    }

    // -----------------------------------------------------------------------
    // Keyswitch strip and footer
    // -----------------------------------------------------------------------

    fn keyswitch_panel(&mut self, ui: &mut Ui, size: Vec2, setter: &ParamSetter) {
        panel_padded(ui, size, 8.0, |ui| {
            ui.set_width(size.x - 16.0);
            let width = ui.available_width();
            let label_width = 104.0;
            let midi_width = 116.0;
            let gap = 8.0;
            let pills_width = width - label_width - midi_width - gap * 2.0;

            let instrument = self.selected_instrument();
            let selected = self.selected_articulation();
            let definition = self.manifest.instrument(instrument);
            let articulations = definition
                .map(|instrument| instrument.articulations.as_slice())
                .unwrap_or(&[]);
            let visible = articulations.len().min(10).max(1);

            let (row, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
            let painter = ui.painter();

            painter.text(
                pos2(row.left(), row.top() + 2.0),
                Align2::LEFT_TOP,
                "KEYSWITCHES",
                theme::font_ui_semibold(8.0),
                palette::N7,
            );
            let range_label = match definition {
                Some(instrument) if instrument.keyswitched => {
                    let (low, high) = instrument
                        .articulations
                        .iter()
                        .filter_map(|articulation| {
                            articulation
                                .keyswitch
                                .as_ref()
                                .and_then(|keyswitch| keyswitch.midi())
                        })
                        .fold((u8::MAX, 0u8), |(low, high), note| {
                            (low.min(note), high.max(note))
                        });
                    if low == u8::MAX {
                        "SIN KEYSWITCH".to_owned()
                    } else {
                        let hidden = articulations.len().saturating_sub(10);
                        if hidden > 0 {
                            format!("{} — {} · +{}", note_name(low), note_name(high), hidden)
                        } else {
                            format!("{} — {}", note_name(low), note_name(high))
                        }
                    }
                }
                Some(_) => "SIN KEYSWITCH".to_owned(),
                None => "—".to_owned(),
            };
            painter.text(
                pos2(row.left(), row.top() + 20.0),
                Align2::LEFT_TOP,
                range_label,
                theme::font_data(7.0),
                palette::N7,
            );

            let mut x = row.left() + label_width + gap;
            for (index, articulation) in articulations.iter().take(visible).enumerate() {
                let pill = Rect::from_min_size(pos2(x, row.top() + 1.0), vec2(0.0, 38.0));
                let pill_width =
                    (pills_width - gap * (visible.saturating_sub(1)) as f32) / visible as f32;
                let pill = Rect::from_min_size(pill.min, vec2(pill_width, 38.0));
                let response = ui.interact(
                    pill,
                    ui.scope_id().with(("keyswitch", index)),
                    Sense::click(),
                );
                let is_selected = selected == index;
                let fill = if is_selected {
                    palette::A900
                } else if response.hovered() {
                    palette::N4
                } else {
                    palette::N2
                };
                let border = if is_selected {
                    palette::A500
                } else if response.hovered() {
                    palette::N6
                } else {
                    palette::N5
                };

                let painter = ui.painter();
                painter.rect_filled(pill, CornerRadius::same(radius::CONTROL), fill);
                painter.rect_stroke(
                    pill,
                    CornerRadius::same(radius::CONTROL),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );

                let key_label = articulation
                    .keyswitch
                    .as_ref()
                    .and_then(|keyswitch| keyswitch.note_name())
                    .unwrap_or_else(|| "SIN KS".to_owned());
                painter.text(
                    pos2(pill.left() + 8.0, pill.top() + 6.0),
                    Align2::LEFT_TOP,
                    key_label,
                    theme::font_data(7.5),
                    if is_selected {
                        palette::A300
                    } else {
                        palette::N7
                    },
                );
                painter.text(
                    pos2(pill.left() + 8.0, pill.top() + 19.0),
                    Align2::LEFT_TOP,
                    truncate(&articulation.name, 11),
                    if is_selected {
                        theme::font_ui_medium(10.0)
                    } else {
                        theme::font_ui(10.0)
                    },
                    if is_selected {
                        palette::A200
                    } else {
                        palette::N8
                    },
                );
                if is_selected {
                    painter.circle_filled(
                        pos2(pill.right() - 12.0, pill.center().y),
                        2.2,
                        palette::A500,
                    );
                }

                if response.clicked() {
                    self.select_articulation(setter, instrument, index);
                }

                x += pill_width + gap;
            }

            let midi = Rect::from_min_size(
                pos2(row.right() - midi_width, row.top() + 1.0),
                vec2(midi_width, 38.0),
            );
            let painter = ui.painter();
            painter.rect_filled(midi, CornerRadius::same(radius::CONTROL), palette::N2);
            painter.rect_stroke(
                midi,
                CornerRadius::same(radius::CONTROL),
                Stroke::new(1.0, palette::N5),
                StrokeKind::Inside,
            );
            painter.text(
                pos2(midi.left() + 10.0, midi.top() + 6.0),
                Align2::LEFT_TOP,
                "CANAL MIDI",
                theme::font_ui_semibold(7.0),
                palette::N7,
            );
            painter.text(
                pos2(midi.left() + 10.0, midi.top() + 20.0),
                Align2::LEFT_TOP,
                "01 · OMNI",
                theme::font_data(9.5),
                palette::N8,
            );
            chevron(
                painter,
                pos2(midi.right() - 14.0, midi.center().y),
                1.0,
                palette::N7,
            );
        });
    }

    fn footer(&self, ui: &mut Ui, size: Vec2) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), palette::N0);
        painter.line_segment(
            [
                pos2(rect.left(), rect.top()),
                pos2(rect.right(), rect.top()),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x2E, 0x40, 0x52, 180)),
        );

        let y = rect.center().y;
        let (status, color) = if !self.installed {
            ("SONATINA NO INSTALADA".to_owned(), palette::WARNING)
        } else {
            match self.shared.status() {
                STATUS_READY => (
                    format!(
                        "SFIZZ {} · {}",
                        sfizz_sys::VERSION,
                        self.selected_instrument_name().to_uppercase()
                    ),
                    palette::SUCCESS,
                ),
                STATUS_LOADING => ("CARGANDO SFZ…".to_owned(), palette::WARNING),
                STATUS_ERROR => (
                    format!(
                        "ERROR SFZ: {}",
                        truncate(
                            &self
                                .shared
                                .error()
                                .unwrap_or_else(|| "carga fallida".to_owned()),
                            34
                        )
                    ),
                    palette::DANGER,
                ),
                _ => ("MOTOR SFZ EN ESPERA".to_owned(), palette::N7),
            }
        };
        painter.circle_filled(pos2(rect.left() + 9.0, y), 3.0, color);
        painter.text(
            pos2(rect.left() + 17.0, y),
            Align2::LEFT_CENTER,
            truncate(&status, 52),
            theme::font_ui_semibold(7.5),
            palette::N7,
        );

        let sample_rate = self.shared.sample_rate();
        let block_size = self.shared.block_size();
        let latency_ms = if sample_rate > 0.0 {
            block_size as f32 / sample_rate * 1000.0
        } else {
            0.0
        };
        let mut x = rect.left() + 390.0;
        for label in [
            format!("{:.1} kHz", sample_rate / 1000.0),
            format!("{block_size} samples"),
            format!("{latency_ms:.1} ms"),
        ] {
            painter.text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                label,
                theme::font_data(8.0),
                palette::N7,
            );
            x += 86.0;
        }

        let voices = self.shared.active_voices.load(Ordering::Relaxed);
        painter.text(
            pos2(rect.right() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("VOCES {voices:02}/{MAX_VOICES:02}"),
            theme::font_data(8.0),
            palette::N7,
        );
    }
}

impl NiceEguiApp for OrchestraApp {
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

impl OrchestraApp {
    fn draw(&mut self, ui: &mut Ui, setter: &ParamSetter) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette::N0))
            .show(ui, |ui| {
                let full = ui.available_size();
                ui.set_min_size(full);

                ui.add_space(10.0);
                let content_width = ui.available_width() - 28.0;

                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    self.header(ui, vec2(content_width, 66.0), setter);
                });

                ui.add_space(8.0);
                let main_height = (ui.available_height() - 112.0).max(340.0);
                let left_width = 258.0;
                let right_width = 246.0;
                let gap = 8.0;
                let centre_width = content_width - left_width - right_width - gap * 2.0;

                ui.horizontal_top(|ui| {
                    ui.add_space(14.0);
                    self.orchestra_panel(ui, vec2(left_width, main_height), setter);
                    ui.add_space(gap);
                    self.stage_panel(ui, vec2(centre_width, main_height), setter);
                    ui.add_space(gap);
                    self.mixer_panel(ui, vec2(right_width, main_height), setter);
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    self.keyswitch_panel(ui, vec2(content_width, 56.0), setter);
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    self.footer(ui, vec2(content_width, 30.0));
                });
                ui.add_space(10.0);
            });
    }
}

// ---------------------------------------------------------------------------
// Painting helpers
// ---------------------------------------------------------------------------

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        let mut truncated: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        truncated.push('…');
        truncated
    }
}

/// Maps an instrument to the stage section marker it belongs to. Non-string
/// groups map directly; string desks are disambiguated by name so only one
/// marker is highlighted at a time.
fn section_for(instrument: &str, group: &str) -> &'static str {
    if group != "strings" {
        return match group {
            "woodwinds" => "woodwinds",
            "brass" => "brass",
            "percussion" => "percussion",
            _ => "",
        };
    }

    let name = instrument.to_lowercase();
    if name.contains("1st violin") || name.contains("violin i") || name.contains("violins i") {
        "violins1"
    } else if name.contains("2nd violin")
        || name.contains("violin ii")
        || name.contains("violins ii")
    {
        "violins2"
    } else if name.contains("viola") {
        "violas"
    } else if name.contains("cello") || name.contains("celli") {
        "celli"
    } else if name.contains("bass") || name.contains("contrabass") {
        "basses"
    } else {
        ""
    }
}

fn panel(ui: &mut Ui, size: Vec2, add_contents: impl FnOnce(&mut Ui)) {
    panel_padded(ui, size, 12.0, add_contents);
}

fn panel_padded(ui: &mut Ui, size: Vec2, padding: f32, add_contents: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(radius::PANEL), palette::N1);
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius::PANEL),
        Stroke::new(1.0, palette::N3),
        StrokeKind::Inside,
    );

    let inner = rect.shrink(padding);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing = Vec2::ZERO;
    add_contents(&mut child);

    debug_assert!(
        child.min_rect().bottom() <= inner.bottom() + 1.0,
        "panel content overflows vertically: content {} > inner {} (panel {:?})",
        child.min_rect(),
        inner,
        size
    );
    debug_assert!(
        child.min_rect().right() <= inner.right() + 1.0,
        "panel content overflows horizontally: content {} > inner {} (panel {:?})",
        child.min_rect(),
        inner,
        size
    );
}

fn panel_header(ui: &mut Ui, title: &str, detail: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
    let painter = ui.painter();
    painter.text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        title,
        theme::font_ui_semibold(8.5),
        palette::N7,
    );
    painter.text(
        pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        detail,
        theme::font_data(7.0),
        palette::N7,
    );
}

fn hairline(ui: &mut Ui) {
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [line.left_center(), line.right_center()],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x2E, 0x40, 0x52, 190)),
    );
}

fn chevron(painter: &egui::Painter, centre: Pos2, direction: f32, color: Color32) {
    let points = if direction < 0.0 {
        vec![
            pos2(centre.x + 2.5, centre.y - 5.0),
            pos2(centre.x - 2.5, centre.y),
            pos2(centre.x + 2.5, centre.y + 5.0),
        ]
    } else {
        vec![
            pos2(centre.x - 2.5, centre.y - 5.0),
            pos2(centre.x + 2.5, centre.y),
            pos2(centre.x - 2.5, centre.y + 5.0),
        ]
    };
    painter.add(Shape::line(points, Stroke::new(1.3, color)));
}

fn draw_arc(
    painter: &egui::Painter,
    centre: Pos2,
    radius_x: f32,
    radius_y: f32,
    start: f32,
    end: f32,
    stroke: Stroke,
) {
    let steps = 48;
    let points: Vec<Pos2> = (0..=steps)
        .map(|index| {
            let t = index as f32 / steps as f32;
            let angle = start + (end - start) * t;
            pos2(
                centre.x + radius_x * angle.cos(),
                centre.y + radius_y * angle.sin(),
            )
        })
        .collect();
    painter.add(Shape::line(points, stroke));
}

fn macro_knob(ui: &mut Ui, label: &str, value: f32, cc: &str, color: Color32) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(vec2(92.0, 104.0), Sense::click_and_drag());
    let mut value = value.clamp(0.0, 1.0);
    let mut changed = false;
    if response.dragged() {
        value = (value - response.drag_delta().y / 180.0).clamp(0.0, 1.0);
        changed = true;
    }
    if response.double_clicked() {
        value = 0.72;
        changed = true;
    }
    let _ = response.on_hover_cursor(egui::CursorIcon::ResizeVertical);

    paint_knob(ui, rect, value, color);
    let painter = ui.painter();
    painter.text(
        pos2(rect.center().x, rect.top()),
        Align2::CENTER_TOP,
        label,
        theme::font_ui_semibold(8.5),
        palette::N7,
    );
    painter.text(
        pos2(rect.center().x, rect.top() + 68.0),
        Align2::CENTER_TOP,
        format!("{:.0}%", value * 100.0),
        theme::font_data_medium(12.0),
        palette::N9,
    );
    painter.text(
        pos2(rect.center().x, rect.top() + 82.0),
        Align2::CENTER_TOP,
        cc,
        theme::font_data(7.0),
        palette::N7,
    );

    changed.then_some(value)
}

fn paint_knob(ui: &Ui, rect: Rect, value: f32, color: Color32) {
    let value = value.clamp(0.0, 1.0);
    let centre = pos2(rect.center().x, rect.top() + 40.0);
    let radius = 23.0;
    let start = 135.0_f32.to_radians();
    let sweep = 270.0_f32.to_radians();

    let painter = ui.painter();
    painter.circle_filled(centre, radius + 3.0, palette::N0);
    painter.circle_stroke(centre, radius + 3.0, Stroke::new(1.0, palette::N3));

    let track: Vec<Pos2> = (0..=48)
        .map(|index| {
            let angle = start + sweep * index as f32 / 48.0;
            pos2(
                centre.x + (radius + 4.0) * angle.cos(),
                centre.y + (radius + 4.0) * angle.sin(),
            )
        })
        .collect();
    painter.add(Shape::line(track, Stroke::new(3.5, palette::N4)));

    let active_steps = (48.0 * value).round() as usize;
    if active_steps > 0 {
        let active: Vec<Pos2> = (0..=active_steps)
            .map(|index| {
                let angle = start + sweep * index as f32 / 48.0;
                pos2(
                    centre.x + (radius + 4.0) * angle.cos(),
                    centre.y + (radius + 4.0) * angle.sin(),
                )
            })
            .collect();
        painter.add(Shape::line(active, Stroke::new(3.5, color)));
    }

    let pointer_angle = start + sweep * value;
    let tip = pos2(
        centre.x + (radius - 2.0) * pointer_angle.cos(),
        centre.y + (radius - 2.0) * pointer_angle.sin(),
    );
    painter.line_segment(
        [
            pos2(
                centre.x + 10.0 * pointer_angle.cos(),
                centre.y + 10.0 * pointer_angle.sin(),
            ),
            tip,
        ],
        Stroke::new(2.0, palette::N9),
    );
}

fn mod_wheel(ui: &mut Ui, value: f32) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(vec2(52.0, 104.0), Sense::click_and_drag());
    let mut value = value.clamp(0.0, 1.0);
    let mut changed = false;
    if response.dragged() {
        value = (value - response.drag_delta().y / 90.0).clamp(0.0, 1.0);
        changed = true;
    }
    let track = Rect::from_center_size(pos2(rect.center().x, rect.top() + 52.0), vec2(44.0, 72.0));
    let painter = ui.painter();

    painter.text(
        pos2(rect.center().x, rect.top()),
        Align2::CENTER_TOP,
        "MODULACIÓN",
        theme::font_ui_semibold(8.5),
        palette::N7,
    );
    painter.rect_filled(track, CornerRadius::same(6), palette::N0);
    painter.rect_stroke(
        track,
        CornerRadius::same(6),
        Stroke::new(1.0, palette::N4),
        StrokeKind::Inside,
    );

    let fill_height = (track.height() - 4.0) * value;
    let fill = Rect::from_min_max(
        pos2(track.left() + 3.0, track.bottom() - 2.0 - fill_height),
        pos2(track.right() - 3.0, track.bottom() - 2.0),
    );
    painter.rect_filled(fill, CornerRadius::same(4), palette::A500);
    painter.rect_filled(
        Rect::from_min_max(
            pos2(fill.left(), fill.top()),
            pos2(fill.right(), fill.top() + (fill.height() * 0.4).min(28.0)),
        ),
        CornerRadius::same(4),
        palette::A600,
    );

    let handle_y = track.bottom() - 2.0 - fill_height;
    painter.rect_filled(
        Rect::from_center_size(pos2(track.center().x, handle_y), vec2(48.0, 12.0)),
        CornerRadius::same(4),
        palette::N9,
    );
    painter.line_segment(
        [
            pos2(track.center().x - 8.0, handle_y),
            pos2(track.center().x + 8.0, handle_y),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x7A, 0x9A, 0xB8, 160)),
    );

    painter.text(
        pos2(rect.center().x, rect.top() + 90.0),
        Align2::CENTER_TOP,
        format!("{:.0}", value * 127.0),
        theme::font_data(11.0),
        palette::N9,
    );

    changed.then_some(value)
}

fn fader(ui: &mut Ui, label: &str, db: f32, value: f32, color: Color32, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let x = rect.center().x;
    let top = rect.top() + 28.0;
    let bottom = rect.top() + height - 42.0;
    let value = value.clamp(0.0, 1.0);
    let y = bottom - (bottom - top) * value;

    let painter = ui.painter();
    painter.text(
        pos2(x, rect.top()),
        Align2::CENTER_TOP,
        label,
        theme::font_ui_semibold(8.5),
        palette::N8,
    );
    painter.text(
        pos2(x, rect.top() + 13.0),
        Align2::CENTER_TOP,
        format!("{db:.1} dB"),
        theme::font_data(8.0),
        palette::N7,
    );

    painter.line_segment(
        [pos2(x, top), pos2(x, bottom)],
        Stroke::new(6.0, palette::N0),
    );
    painter.line_segment(
        [pos2(x, top), pos2(x, bottom)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x37, 0x4D, 0x62, 130)),
    );
    painter.line_segment([pos2(x, y), pos2(x, bottom)], Stroke::new(6.0, color));

    for tick in 0..=4 {
        let ty = top + (bottom - top) * tick as f32 / 4.0;
        painter.line_segment(
            [pos2(x - 10.0, ty), pos2(x - 6.0, ty)],
            Stroke::new(1.0, palette::N5),
        );
    }

    painter.rect_filled(
        Rect::from_center_size(pos2(x, y), vec2(20.0, 10.0)),
        CornerRadius::same(3),
        palette::N9,
    );
    painter.rect_stroke(
        Rect::from_center_size(pos2(x, y), vec2(20.0, 10.0)),
        CornerRadius::same(3),
        Stroke::new(1.0, palette::N0),
        StrokeKind::Inside,
    );

    let toggle_rect = Rect::from_center_size(pos2(x, rect.top() + height - 26.0), vec2(48.0, 18.0));
    painter.rect_filled(
        toggle_rect,
        CornerRadius::same(radius::CONTROL),
        palette::N2,
    );
    painter.rect_stroke(
        toggle_rect,
        CornerRadius::same(radius::CONTROL),
        Stroke::new(1.0, palette::N4),
        StrokeKind::Inside,
    );
    painter.text(
        toggle_rect.center(),
        Align2::CENTER_CENTER,
        "VISUAL",
        theme::font_data(7.0),
        palette::N7,
    );
}

fn meter(ui: &mut Ui, label: &str, value: f32, peak: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    let painter = ui.painter();
    painter.text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::font_data(6.5),
        palette::N7,
    );
    let bar = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top() + 1.0),
        pos2(rect.right(), rect.bottom() - 1.0),
    );
    painter.rect_filled(bar, CornerRadius::same(3), palette::N3);
    painter.rect_filled(
        Rect::from_min_max(
            bar.min,
            pos2(
                bar.left() + bar.width() * value.clamp(0.0, 1.0),
                bar.bottom(),
            ),
        ),
        CornerRadius::same(3),
        palette::A500,
    );
    let peak_x = bar.left() + bar.width() * peak.clamp(0.0, 1.0);
    painter.line_segment(
        [pos2(peak_x, bar.top()), pos2(peak_x, bar.bottom())],
        Stroke::new(1.5, palette::WARNING),
    );
}

fn scale_row(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    let painter = ui.painter();
    for (index, label) in ["-60", "-48", "-36", "-24", "-12", "-6", "0"]
        .iter()
        .enumerate()
    {
        let x = rect.left() + 10.0 + (rect.width() - 10.0) * index as f32 / 6.0;
        painter.text(
            pos2(x, rect.center().y),
            Align2::CENTER_CENTER,
            *label,
            theme::font_data(6.5),
            palette::N7,
        );
    }
}

fn master_slider(ui: &mut Ui, value: f32) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::click_and_drag());
    let value = value.clamp(0.0, 1.0);
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(2), palette::N0);
    painter.rect_filled(
        Rect::from_min_size(track.min, vec2(track.width() * value, track.height())),
        CornerRadius::same(2),
        palette::A500,
    );
    painter.circle_filled(
        pos2(track.left() + track.width() * value, track.center().y),
        5.0,
        palette::N9,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::context::PluginApi;
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::plugin::PluginState;

    struct DummyGuiContext;

    impl GuiContextInner for DummyGuiContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }

        unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

        unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, _normalized: f32) {}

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

    #[test]
    fn shell_renders_at_1100x700() {
        let params = Arc::new(OrchestraParams::default());
        let shared = SharedState::new();
        let manifest = Manifest::embedded().ok().map(Arc::new);
        let mut app = OrchestraApp::new(params, shared, manifest, manifest::locate_library_root());
        let gui = GuiContext::new(Arc::new(DummyGuiContext));
        app.gui = Some(gui.clone());

        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let mut raw_input = egui::RawInput::default();
        raw_input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1100.0, 700.0)));
        let mut output = ctx.run_ui(raw_input, |ui| {
            let setter = gui.param_setter();
            app.draw(ui, &setter);
        });
        output.textures_delta.clear();
    }
}
