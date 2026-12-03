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
use std::time::Duration;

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

/// The editor aims for the 1100 × 700 mockup but must stay usable when the host
/// gives it a smaller viewport.
const IDEAL_MAIN_HEIGHT: f32 = 504.0;
const COMPACT_STAGE_ROW_HEIGHT: f32 = 430.0;
const COMPACT_MIXER_HEIGHT: f32 = 430.0;

/// Audition keyboard: two octaves starting at C3, separate from the
/// keyswitch pills. The strip includes a small label row.
const AUDITION_STRIP_HEIGHT: f32 = 60.0;
const AUDITION_LABEL_HEIGHT: f32 = 14.0;
const AUDITION_LOW_NOTE: u8 = 48; // C3
const AUDITION_OCTAVES: usize = 2;
const WHITE_KEY_SEMITONES: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const BLACK_KEY_AFTER_WHITE: [(usize, u8); 5] = [(0, 1), (1, 3), (3, 6), (4, 8), (5, 10)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuditionEvent {
    NoteOn(u8),
    NoteOff(u8),
}

/// Pure press/hold/release state machine for the audition keyboard. Keeping
/// this separate from painting makes the note lifecycle testable without an
/// audio device.
#[derive(Default)]
struct AuditionState {
    held_note: Option<u8>,
}

impl AuditionState {
    fn update(
        &mut self,
        pointer_down: bool,
        pointer: Option<Pos2>,
        layout: &KeyboardLayout,
    ) -> Vec<AuditionEvent> {
        let target = if pointer_down {
            pointer.and_then(|pos| layout.note_at(pos))
        } else {
            None
        };

        if target == self.held_note {
            return Vec::new();
        }

        let mut events = Vec::new();
        if let Some(old) = self.held_note {
            events.push(AuditionEvent::NoteOff(old));
        }
        if let Some(new) = target {
            events.push(AuditionEvent::NoteOn(new));
        }
        self.held_note = target;
        events
    }

    fn release(&mut self) -> Option<u8> {
        self.held_note.take()
    }
}

#[derive(Clone, Copy, Debug)]
struct KeyboardLayout {
    keys_rect: Rect,
    white_width: f32,
    black_width: f32,
    black_height: f32,
}

impl KeyboardLayout {
    fn new(keys_rect: Rect) -> Self {
        let white_width = keys_rect.width() / (7 * AUDITION_OCTAVES) as f32;
        Self {
            keys_rect,
            white_width,
            black_width: white_width * 0.62,
            black_height: keys_rect.height() * 0.62,
        }
    }

    fn white_key_rect(&self, index: usize) -> Rect {
        Rect::from_min_size(
            pos2(
                self.keys_rect.left() + index as f32 * self.white_width,
                self.keys_rect.top(),
            ),
            vec2(self.white_width, self.keys_rect.height()),
        )
    }

    fn black_key_rect(&self, octave: usize, white_index: usize) -> Rect {
        let boundary = (octave * 7 + white_index + 1) as f32 * self.white_width;
        Rect::from_min_size(
            pos2(
                self.keys_rect.left() + boundary - self.black_width * 0.5,
                self.keys_rect.top(),
            ),
            vec2(self.black_width, self.black_height),
        )
    }

    fn white_note(&self, index: usize) -> u8 {
        let octave = index / 7;
        let white = index % 7;
        AUDITION_LOW_NOTE + octave as u8 * 12 + WHITE_KEY_SEMITONES[white]
    }

    fn black_note(&self, octave: usize, white_index: usize) -> u8 {
        let white = BLACK_KEY_AFTER_WHITE
            .iter()
            .find(|(index, _)| *index == white_index)
            .map(|(_, semitone)| *semitone)
            .unwrap_or(1);
        AUDITION_LOW_NOTE + octave as u8 * 12 + white
    }

    fn note_at(&self, pos: Pos2) -> Option<u8> {
        if !self.keys_rect.contains(pos) {
            return None;
        }

        for octave in 0..AUDITION_OCTAVES {
            for &(white_index, _) in &BLACK_KEY_AFTER_WHITE {
                if self.black_key_rect(octave, white_index).contains(pos) {
                    return Some(self.black_note(octave, white_index));
                }
            }
        }

        let index = ((pos.x - self.keys_rect.left()) / self.white_width).floor() as usize;
        (index < 7 * AUDITION_OCTAVES).then(|| self.white_note(index))
    }

    #[cfg(test)]
    fn white_key_center(&self, index: usize) -> Pos2 {
        self.white_key_rect(index).center()
    }

    #[cfg(test)]
    fn black_key_center(&self, octave: usize, white_index: usize) -> Pos2 {
        self.black_key_rect(octave, white_index).center()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayoutMode {
    /// Left panel + stage + mixer in a single row.
    ThreeColumn,
    /// Left panel + stage on top and the mixer below the stage.
    Compact,
}

/// All horizontal and vertical measurements for one editor frame.
#[derive(Clone, Copy, Debug)]
struct LayoutPlan {
    margin: f32,
    v_margin: f32,
    v_gap: f32,
    content_width: f32,
    header_height: f32,
    keyswitch_height: f32,
    footer_height: f32,
    main_viewport_height: f32,
    scroll_main: bool,
    mode: LayoutMode,
    left_width: f32,
    right_width: f32,
    centre_width: f32,
    column_gap: f32,
    stage_row_height: f32,
    mixer_height: f32,
}

impl LayoutPlan {
    fn for_viewport(size: Vec2) -> Self {
        let width = size.x.max(1.0);
        let height = size.y.max(1.0);
        let compact_height = height < 620.0;

        let margin = if width >= 1000.0 {
            14.0
        } else if width >= 820.0 {
            10.0
        } else {
            8.0
        };
        let v_margin = if compact_height { 6.0 } else { 10.0 };
        let v_gap = if compact_height { 6.0 } else { 8.0 };
        let header_height = if compact_height { 60.0 } else { 66.0 };
        let keyswitch_height = 56.0;
        let footer_height = if compact_height { 28.0 } else { 30.0 };
        let content_width = (width - margin * 2.0).max(0.0);

        let fixed = v_margin * 2.0 + header_height + keyswitch_height + footer_height + v_gap * 3.0;
        let main_viewport_height = (height - fixed).max(0.0);

        let mode = if width >= 820.0 {
            LayoutMode::ThreeColumn
        } else {
            LayoutMode::Compact
        };

        match mode {
            LayoutMode::ThreeColumn => {
                let column_gap = if width >= 1000.0 { 8.0 } else { 6.0 };
                let (mut left_width, mut right_width) = if width >= 1000.0 {
                    (258.0, 246.0)
                } else {
                    // 190 px at 820, 220 px at 1000. The gap is reduced at the
                    // same time so the centre column keeps at least 280 px.
                    let t = ((width - 820.0) / (1000.0 - 820.0)).clamp(0.0, 1.0);
                    let side = 190.0 + 30.0 * t;
                    (side, side)
                };

                let mut centre_width = content_width - left_width - right_width - column_gap * 2.0;
                if centre_width < 280.0 {
                    // Extremely narrow three-column viewport: give the centre
                    // the minimum it needs and shrink the sides as a last
                    // resort. This keeps every width non-negative.
                    let available = (content_width - column_gap * 2.0 - 280.0).max(0.0);
                    let side = (available * 0.5).clamp(160.0, left_width.max(right_width));
                    left_width = side;
                    right_width = side;
                    centre_width =
                        (content_width - left_width - right_width - column_gap * 2.0).max(0.0);
                }

                let stage_row_height = main_viewport_height.max(IDEAL_MAIN_HEIGHT);
                Self {
                    margin,
                    v_margin,
                    v_gap,
                    content_width,
                    header_height,
                    keyswitch_height,
                    footer_height,
                    main_viewport_height,
                    scroll_main: main_viewport_height + 0.5 < stage_row_height,
                    mode,
                    left_width,
                    right_width,
                    centre_width,
                    column_gap,
                    stage_row_height,
                    mixer_height: stage_row_height,
                }
            }
            LayoutMode::Compact => {
                let column_gap = 6.0;
                let left_width = (content_width * 0.28)
                    .clamp(160.0, 220.0)
                    .min((content_width - column_gap - 280.0).max(0.0));
                let centre_width = (content_width - left_width - column_gap).max(0.0);
                let main_virtual_height =
                    COMPACT_STAGE_ROW_HEIGHT + column_gap + COMPACT_MIXER_HEIGHT;
                Self {
                    margin,
                    v_margin,
                    v_gap,
                    content_width,
                    header_height,
                    keyswitch_height,
                    footer_height,
                    main_viewport_height,
                    scroll_main: main_viewport_height + 0.5 < main_virtual_height,
                    mode,
                    left_width,
                    right_width: 0.0,
                    centre_width,
                    column_gap,
                    stage_row_height: COMPACT_STAGE_ROW_HEIGHT,
                    mixer_height: COMPACT_MIXER_HEIGHT,
                }
            }
        }
    }

    #[cfg(test)]
    fn min_panel_width(&self) -> f32 {
        let mut width = self.left_width.min(self.centre_width);
        if self.right_width > 0.0 {
            width = width.min(self.right_width);
        }
        width
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct RenderMetrics {
    viewport: Rect,
    content: Rect,
    min_panel_width: f32,
    scroll_main: bool,
    #[allow(dead_code)]
    mode: LayoutMode,
}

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
    audition: AuditionState,
    /// Last rendered instrument/articulation, used to release a held audition
    /// note when the selection changes from anywhere (including host automation).
    last_audition_selection: (usize, usize),
    /// Smoothed meter values so the output bars fall back gently.
    meter_left: f32,
    meter_right: f32,
    #[cfg(test)]
    last_metrics: Option<RenderMetrics>,
    #[cfg(test)]
    pill_rects: Vec<Rect>,
    #[cfg(test)]
    audition_keys_rect: Option<Rect>,
    #[cfg(test)]
    mic_fader_rects: [Option<Rect>; 3],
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
            audition: AuditionState::default(),
            last_audition_selection: (0, 0),
            meter_left: 0.0,
            meter_right: 0.0,
            #[cfg(test)]
            last_metrics: None,
            #[cfg(test)]
            pill_rects: Vec::new(),
            #[cfg(test)]
            audition_keys_rect: None,
            #[cfg(test)]
            mic_fader_rects: [None; 3],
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

    fn select_instrument(&mut self, setter: &ParamSetter, index: usize) {
        // Changing the instrument swaps the SFZ, so the audition note must not
        // survive the swap.
        self.release_audition_note();
        let index = index.min(self.manifest.instruments.len().saturating_sub(1)) as i32;
        setter.begin_set_parameter(&self.params.instrument);
        setter.set_parameter(&self.params.instrument, index);
        setter.end_set_parameter(&self.params.instrument);
        setter.begin_set_parameter(&self.params.articulation);
        setter.set_parameter(&self.params.articulation, 0);
        setter.end_set_parameter(&self.params.articulation);
    }

    fn release_audition_note(&mut self) {
        if let Some(note) = self.audition.release() {
            self.shared.send_note_off(note, 0, 0);
            if std::env::var_os("KLYNTONE_ORCHESTRA_TRACE").is_some() {
                eprintln!("[klyntone-editor] audition note off {note} before SFZ change");
            }
        }
    }

    fn select_articulation(
        &mut self,
        setter: &ParamSetter,
        instrument: usize,
        articulation: usize,
    ) {
        let current_instrument = self.selected_instrument();
        let current_articulation = self.selected_articulation();
        if current_instrument == instrument && current_articulation == articulation {
            return;
        }

        // Release the held audition note before the keyswitch note and the SFZ
        // reload, otherwise the hosting synth can leave a note stuck.
        self.release_audition_note();

        if std::env::var_os("KLYNTONE_ORCHESTRA_TRACE").is_some() {
            eprintln!(
                "[klyntone-editor] select articulation {instrument}:{articulation} (was \
                 {current_instrument}:{current_articulation}), status={}",
                self.shared.status()
            );
        }

        // Send the real keyswitch note on/off pair before selecting the
        // articulation. For a keyswitch-master SFZ the note performs the switch;
        // for standalone articulation SFZs it is harmless. The actual SFZ swap
        // stays on the loader thread; the GUI never blocks on it.
        if let Some(keyswitch) = self
            .manifest
            .articulation(instrument, articulation)
            .and_then(|articulation| articulation.keyswitch.as_ref())
            .and_then(|keyswitch| keyswitch.midi())
        {
            self.shared.send_note_on(keyswitch, 100, 0);
            self.shared.send_note_off(keyswitch, 0, 1);
        }

        if current_instrument != instrument {
            setter.begin_set_parameter(&self.params.instrument);
            setter.set_parameter(&self.params.instrument, instrument as i32);
            setter.end_set_parameter(&self.params.instrument);
        }
        if current_articulation != articulation {
            setter.begin_set_parameter(&self.params.articulation);
            setter.set_parameter(&self.params.articulation, articulation as i32);
            setter.end_set_parameter(&self.params.articulation);
        }

        if std::env::var_os("KLYNTONE_ORCHESTRA_TRACE").is_some() {
            eprintln!(
                "[klyntone-editor] select articulation done, instrument={} articulation={}",
                self.params.instrument.value(),
                self.params.articulation.value()
            );
        }
    }

    fn set_macro(&self, setter: &ParamSetter, param: &FloatParam, value: f32) {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, value.clamp(0.0, 1.0));
        setter.end_set_parameter(param);
    }

    fn set_mic(&self, setter: &ParamSetter, param: &FloatParam, value: f32) {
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

        // Preset selector. At narrow widths it shrinks instead of colliding
        // with the brand on the left or the voice/CPU readouts on the right.
        let brand_right = rect.left() + 214.0;
        let readout_width = if rect.width() >= 900.0 { 224.0 } else { 180.0 };
        let readout_left = rect.right() - readout_width;
        let preset_gap = 8.0;
        let preset_width = (readout_left - brand_right - preset_gap * 2.0).clamp(0.0, 420.0);
        let min_center = brand_right + preset_gap + preset_width * 0.5;
        let max_center = readout_left - preset_gap - preset_width * 0.5;
        let preset_center = if min_center <= max_center {
            rect.center().x.clamp(min_center, max_center)
        } else {
            rect.center().x
        };
        let preset_box = Rect::from_center_size(
            pos2(preset_center, rect.top() + 33.0),
            vec2(preset_width, 38.0),
        );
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
            ui.ctx().request_repaint();
        }
        if instrument_count > 0 && next.clicked() {
            let next_index = (selected + 1) % instrument_count;
            self.select_instrument(setter, next_index);
            ui.ctx().request_repaint();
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
            truncate(
                &self.preset_label(),
                (((preset_box.width() - 20.0) / 6.4).floor() as usize).clamp(8, 46),
            ),
            theme::font_ui_medium(12.0),
            palette::N9,
        );

        // Voice/CPU block.
        let voices = self.shared.active_voices.load(Ordering::Relaxed);
        let cpu = self.shared.cpu_percent();
        // Keep the readouts clear of the CPU bar cluster on the far right. The
        // previous positions put the tallest bars underneath the "CPU" label
        // and the percentage value.
        let divider_one = readout_left;
        let divider_two = readout_left + if readout_width >= 200.0 { 72.0 } else { 60.0 };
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

            let lists_budget = (size.y - 24.0 - 41.0 - notice_height).max(160.0);
            let tree_height = (lists_budget * 0.45).clamp(120.0, 210.0);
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
        let manifest = self.manifest.clone();
        let groups: Vec<(String, String, usize)> = manifest
            .groups
            .iter()
            .map(|group| {
                (
                    group.id.clone(),
                    group.name.clone(),
                    manifest.instruments_in_group(&group.id).count(),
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
                truncate(
                    &group_name.to_uppercase(),
                    (((row.width() - 44.0) / 5.4).floor() as usize).clamp(6, 24),
                ),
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

            for (instrument_index, instrument) in
                manifest.instruments_in_group(group_id).collect::<Vec<_>>()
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
                    truncate(
                        &instrument.name,
                        (((rect.width() - 64.0) / 5.6).floor() as usize).clamp(6, 24),
                    ),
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
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    fn articulation_list(&mut self, ui: &mut Ui, setter: &ParamSetter) {
        let instrument = self.selected_instrument();
        let selected = self.selected_articulation();
        let manifest = self.manifest.clone();
        let Some(definition) = manifest.instrument(instrument) else {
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
                truncate(
                    &articulation.name,
                    (((rect.width() - 62.0) / 5.6).floor() as usize).clamp(6, 26),
                ),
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
                ui.ctx().request_repaint();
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

            let stage_height = (size.y - 184.0 - 6.0 - AUDITION_STRIP_HEIGHT).max(180.0);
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

            ui.add_space(6.0);
            self.audition_keyboard(ui);
        });
    }

    /// Two-octave audition keyboard. It only sends note on/off to the selected
    /// instrument; it never touches the articulation parameter.
    fn audition_keyboard(&mut self, ui: &mut Ui) {
        let (strip, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), AUDITION_STRIP_HEIGHT),
            Sense::hover(),
        );
        let keys = Rect::from_min_max(
            pos2(strip.left(), strip.top() + AUDITION_LABEL_HEIGHT),
            strip.max,
        );
        let layout = KeyboardLayout::new(keys);
        #[cfg(test)]
        {
            self.audition_keys_rect = Some(keys);
        }
        let response = ui.interact(
            keys,
            ui.scope_id().with("audition_keyboard"),
            Sense::click_and_drag(),
        );

        let pointer_down = response.is_pointer_button_down_on() && ui.ctx().input(|i| i.focused);
        let pointer = response.interact_pointer_pos();
        let events = self.audition.update(pointer_down, pointer, &layout);
        for event in events {
            match event {
                AuditionEvent::NoteOn(note) => {
                    self.shared.send_note_on(note, 100, 0);
                }
                AuditionEvent::NoteOff(note) => {
                    self.shared.send_note_off(note, 0, 0);
                }
            }
        }

        let hover_note = response
            .hovered()
            .then(|| {
                ui.ctx()
                    .pointer_hover_pos()
                    .and_then(|pos| layout.note_at(pos))
            })
            .flatten();
        let painter = ui.painter();
        painter.text(
            pos2(strip.left(), strip.top() + 1.0),
            Align2::LEFT_TOP,
            "TECLADO DE AUDICIÓN",
            theme::font_ui_semibold(7.0),
            palette::N7,
        );
        painter.text(
            pos2(strip.right(), strip.top() + 1.0),
            Align2::RIGHT_TOP,
            "C3 — B4",
            theme::font_data(7.0),
            palette::N7,
        );

        // White keys first, then black keys on top.
        for index in 0..7 * AUDITION_OCTAVES {
            let note = layout.white_note(index);
            let rect = layout.white_key_rect(index);
            let held = self.audition.held_note == Some(note);
            let hovered = hover_note == Some(note);
            let (fill, border, text) = if held {
                (palette::A500, palette::A300, palette::N0)
            } else if hovered {
                (palette::N9, palette::N6, palette::N2)
            } else {
                (palette::N8, palette::N5, palette::N2)
            };
            let key = Rect::from_min_max(
                pos2(rect.left() + 0.5, rect.top()),
                pos2(rect.right() - 0.5, rect.bottom()),
            );
            painter.rect_filled(key, CornerRadius::same(2), fill);
            painter.rect_stroke(
                key,
                CornerRadius::same(2),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            if note % 12 == 0 {
                painter.text(
                    pos2(key.center().x, key.bottom() - 3.0),
                    Align2::CENTER_BOTTOM,
                    note_name(note),
                    theme::font_data(7.0),
                    text,
                );
            }
        }

        for octave in 0..AUDITION_OCTAVES {
            for &(white_index, _) in &BLACK_KEY_AFTER_WHITE {
                let note = layout.black_note(octave, white_index);
                let rect = layout.black_key_rect(octave, white_index);
                let held = self.audition.held_note == Some(note);
                let hovered = hover_note == Some(note);
                let (fill, border) = if held {
                    (palette::A700, palette::A500)
                } else if hovered {
                    (palette::N2, palette::N6)
                } else {
                    (palette::N1, palette::N3)
                };
                painter.rect_filled(rect, CornerRadius::same(2), fill);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(2),
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
        }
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
            panel_header(ui, "MEZCLA", "SINTÉTICO");
            ui.add_space(3.0);

            let width = ui.available_width();
            // The three mixer columns share equal thirds so labels, faders and
            // values sit on one vertical grid. The fader absorbs vertical slack
            // down to a compact minimum.
            let fader_height = (ui.available_height() - 183.0).clamp(214.0, 520.0);
            let mic_close = self.params.mic_close.value();
            let mic_room = self.params.mic_room.value();
            let mic_hall = self.params.mic_hall.value();
            ui.horizontal(|ui| {
                let fader_width = width / 3.0;

                let (change, rect) = fader(
                    ui,
                    "CLOSE",
                    mic_close,
                    palette::A500,
                    fader_width,
                    fader_height,
                );
                #[cfg(test)]
                {
                    self.mic_fader_rects[0] = Some(rect);
                }
                #[cfg(not(test))]
                let _ = rect;
                if let Some(value) = change {
                    self.set_mic(setter, &self.params.mic_close, value);
                }

                let (change, rect) = fader(
                    ui,
                    "ROOM",
                    mic_room,
                    palette::SUCCESS,
                    fader_width,
                    fader_height,
                );
                #[cfg(test)]
                {
                    self.mic_fader_rects[1] = Some(rect);
                }
                #[cfg(not(test))]
                let _ = rect;
                if let Some(value) = change {
                    self.set_mic(setter, &self.params.mic_room, value);
                }

                let (change, rect) = fader(
                    ui,
                    "HALL",
                    mic_hall,
                    palette::WARNING,
                    fader_width,
                    fader_height,
                );
                #[cfg(test)]
                {
                    self.mic_fader_rects[2] = Some(rect);
                }
                #[cfg(not(test))]
                let _ = rect;
                if let Some(value) = change {
                    self.set_mic(setter, &self.params.mic_hall, value);
                }
            });

            ui.add_space(4.0);
            hairline(ui);
            ui.add_space(5.0);
            panel_header(ui, "SALIDA", "STEREO");
            ui.add_space(3.0);

            let peak_left = self.shared.peak_left();
            let peak_right = self.shared.peak_right();
            // Visual decay: jump up immediately, fall back over ~350 ms.
            let dt = ui.input(|input| input.stable_dt).clamp(0.001, 0.1);
            let decay = (-dt / 0.35).exp();
            self.meter_left = peak_left.max(self.meter_left * decay);
            self.meter_right = peak_right.max(self.meter_right * decay);
            meter(ui, "L", self.meter_left, peak_left);
            meter(ui, "R", self.meter_right, peak_right);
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
            let peak = peak_left.max(peak_right);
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
                "Close / Room / Hall: sintéticos (dry + reverb).",
                theme::font_ui(7.3),
                palette::N7,
            );
            painter.text(
                pos2(note.left() + 8.0, note.top() + 31.0),
                Align2::LEFT_TOP,
                "Sonatina tiene una sola perspectiva.",
                theme::font_ui(7.3),
                palette::N7,
            );
        });
    }

    // -----------------------------------------------------------------------
    // Keyswitch strip and footer
    // -----------------------------------------------------------------------

    fn keyswitch_panel(&mut self, ui: &mut Ui, size: Vec2, setter: &ParamSetter) {
        panel_padded(ui, size, 8.0, |ui| {
            ui.set_width(size.x - 16.0);
            let width = ui.available_width();
            let label_width = if width < 760.0 { 86.0 } else { 104.0 };
            let midi_width = if width < 760.0 { 100.0 } else { 116.0 };
            let gap = 8.0;
            let pills_width = (width - label_width - midi_width - gap * 2.0).max(0.0);

            let instrument = self.selected_instrument();
            let selected = self.selected_articulation();
            let manifest = self.manifest.clone();
            let definition = manifest.instrument(instrument);
            let articulations = definition
                .map(|instrument| instrument.articulations.as_slice())
                .unwrap_or(&[]);
            let max_by_width = (pills_width / 62.0).floor() as usize;
            let visible = articulations.len().min(10).max(1).min(max_by_width.max(1));

            let (row, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
            #[cfg(test)]
            self.pill_rects.clear();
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
                        let hidden = articulations.len().saturating_sub(visible);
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
                #[cfg(test)]
                self.pill_rects.push(pill);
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
                    truncate(
                        &articulation.name,
                        (((pill_width - 18.0) / 5.4).floor() as usize).clamp(4, 14),
                    ),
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
                    ui.ctx().request_repaint();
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
        let selection = (self.selected_instrument(), self.selected_articulation());
        if selection != self.last_audition_selection {
            self.release_audition_note();
            self.last_audition_selection = selection;
        }
        let setter = gui.param_setter();
        self.draw(ui, &setter);
    }
}

impl OrchestraApp {
    fn draw(&mut self, ui: &mut Ui, setter: &ParamSetter) {
        // Meters and the peak readout are driven by the audio thread, so keep
        // the editor painting at ~30 fps even without user interaction. This
        // lives in `draw()` so headless tests exercise the same path.
        ui.ctx().request_repaint_after(Duration::from_millis(33));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette::N0))
            .show(ui, |ui| {
                let viewport = ui.max_rect();
                let plan = LayoutPlan::for_viewport(viewport.size());
                ui.set_min_size(viewport.size());

                let left = viewport.left() + plan.margin;
                let mut top = viewport.top() + plan.v_margin;

                let header_rect = Rect::from_min_size(
                    pos2(left, top),
                    vec2(plan.content_width, plan.header_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(header_rect), |ui| {
                    self.header(ui, header_rect.size(), setter);
                });

                top = header_rect.bottom() + plan.v_gap;
                let main_rect = Rect::from_min_size(
                    pos2(left, top),
                    vec2(plan.content_width, plan.main_viewport_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(main_rect), |ui| {
                    if plan.scroll_main {
                        ScrollArea::vertical()
                            .id_salt("klyntone_main_scroll")
                            .max_height(main_rect.height())
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(main_rect.width());
                                self.main_area(ui, &plan, setter);
                            });
                    } else {
                        self.main_area(ui, &plan, setter);
                    }
                });

                top = main_rect.bottom() + plan.v_gap;
                let keyswitch_rect = Rect::from_min_size(
                    pos2(left, top),
                    vec2(plan.content_width, plan.keyswitch_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(keyswitch_rect), |ui| {
                    self.keyswitch_panel(ui, keyswitch_rect.size(), setter);
                });

                top = keyswitch_rect.bottom() + plan.v_gap;
                let footer_rect = Rect::from_min_size(
                    pos2(left, top),
                    vec2(plan.content_width, plan.footer_height),
                );
                ui.scope_builder(UiBuilder::new().max_rect(footer_rect), |ui| {
                    self.footer(ui, footer_rect.size());
                });

                #[cfg(test)]
                {
                    let content = header_rect
                        .union(main_rect)
                        .union(keyswitch_rect)
                        .union(footer_rect);
                    self.last_metrics = Some(RenderMetrics {
                        viewport,
                        content,
                        min_panel_width: plan.min_panel_width(),
                        scroll_main: plan.scroll_main,
                        mode: plan.mode,
                    });
                }
            });
    }

    fn main_area(&mut self, ui: &mut Ui, plan: &LayoutPlan, setter: &ParamSetter) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        match plan.mode {
            LayoutMode::ThreeColumn => {
                ui.horizontal_top(|ui| {
                    self.orchestra_panel(ui, vec2(plan.left_width, plan.stage_row_height), setter);
                    ui.add_space(plan.column_gap);
                    self.stage_panel(ui, vec2(plan.centre_width, plan.stage_row_height), setter);
                    ui.add_space(plan.column_gap);
                    self.mixer_panel(ui, vec2(plan.right_width, plan.stage_row_height), setter);
                });
            }
            LayoutMode::Compact => {
                ui.horizontal_top(|ui| {
                    self.orchestra_panel(ui, vec2(plan.left_width, plan.stage_row_height), setter);
                    ui.add_space(plan.column_gap);
                    self.stage_panel(ui, vec2(plan.centre_width, plan.stage_row_height), setter);
                });
                ui.add_space(plan.column_gap);
                self.mixer_panel(ui, vec2(plan.content_width, plan.mixer_height), setter);
            }
        }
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

fn fader(
    ui: &mut Ui,
    label: &str,
    value: f32,
    color: Color32,
    width: f32,
    height: f32,
) -> (Option<f32>, Rect) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let top = rect.top() + 28.0;
    let bottom = rect.top() + height - 42.0;
    let mut value = value.clamp(0.0, 1.0);
    let mut changed = false;

    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let next = ((bottom - pointer.y) / (bottom - top).max(1.0)).clamp(0.0, 1.0);
            if (next - value).abs() > 0.001 {
                value = next;
                changed = true;
            }
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }

    let x = rect.center().x;
    let y = bottom - (bottom - top) * value;
    let db = if value > 1e-4 {
        format!("{:.1} dB", 20.0 * value.log10())
    } else {
        "-inf dB".to_owned()
    };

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
        db,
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

    let badge = Rect::from_center_size(pos2(x, rect.top() + height - 26.0), vec2(48.0, 18.0));
    painter.rect_filled(badge, CornerRadius::same(radius::CONTROL), palette::N2);
    painter.rect_stroke(
        badge,
        CornerRadius::same(radius::CONTROL),
        Stroke::new(1.0, palette::N4),
        StrokeKind::Inside,
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        if label == "CLOSE" { "DRY" } else { "SEND" },
        theme::font_data(7.0),
        palette::N7,
    );

    (changed.then_some(value), rect)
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
    use egui::{Event, Modifiers, PointerButton};
    use nice_plug::context::PluginApi;
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::plugin::PluginState;

    #[allow(dead_code)]
    struct DummyGuiContext {
        params: Arc<OrchestraParams>,
    }

    impl GuiContextInner for DummyGuiContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }

        unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
            // The production host applies the parameter change to the plugin's
            // parameter objects. Mirror that here so UI interactions (including
            // keyswitch clicks) are observable from tests.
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

    fn test_app() -> (OrchestraApp, Arc<OrchestraParams>, GuiContext) {
        let params = Arc::new(OrchestraParams::default());
        let shared = SharedState::new();
        let manifest = Manifest::embedded().ok().map(Arc::new);
        let mut app = OrchestraApp::new(
            params.clone(),
            shared,
            manifest,
            manifest::locate_library_root(),
        );
        let gui = GuiContext::new(Arc::new(DummyGuiContext {
            params: params.clone(),
        }));
        app.gui = Some(gui.clone());
        (app, params, gui)
    }

    fn run_frame(
        ctx: &egui::Context,
        app: &mut OrchestraApp,
        gui: &GuiContext,
        size: Vec2,
        time: f64,
        events: Vec<Event>,
    ) -> egui::FullOutput {
        let mut raw_input = egui::RawInput::default();
        raw_input.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), size));
        raw_input.time = Some(time);
        raw_input.focused = true;
        raw_input.events = events;
        let mut output = ctx.run_ui(raw_input, |ui| {
            let setter = gui.param_setter();
            app.draw(ui, &setter);
        });
        output.textures_delta.clear();
        output
    }

    #[test]
    fn shell_renders_at_1100x700() {
        let (mut app, _params, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        run_frame(&ctx, &mut app, &gui, vec2(1100.0, 700.0), 0.0, vec![]);
        assert!(app.last_metrics.is_some());
    }

    #[test]
    fn editor_requests_continuous_repaint_for_meters() {
        let (mut app, _params, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let output = run_frame(&ctx, &mut app, &gui, vec2(1100.0, 700.0), 0.0, vec![]);
        let root = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .expect("root viewport output");
        assert!(
            root.repaint_delay <= Duration::from_millis(34),
            "editor should repaint at ~30 fps, got {:?}",
            root.repaint_delay
        );
    }

    #[test]
    fn mixer_faders_write_the_mic_parameters() {
        let (mut app, params, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        run_frame(&ctx, &mut app, &gui, vec2(1100.0, 700.0), 0.0, vec![]);
        let close = app.mic_fader_rects[0].expect("close fader rect");
        assert!((params.mic_close.value() - 0.72).abs() < 1e-6);

        // Click near the bottom of the CLOSE fader: the value must drop well
        // below the default and the host parameter must be written.
        let target = pos2(close.center().x, close.top() + close.height() * 0.85);
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(1100.0, 700.0),
            0.1,
            vec![Event::PointerMoved(target)],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(1100.0, 700.0),
            0.2,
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
            vec2(1100.0, 700.0),
            0.3,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            }],
        );

        assert!(
            params.mic_close.value() < 0.4,
            "CLOSE fader did not move the parameter: {}",
            params.mic_close.value()
        );
        assert_eq!(params.mic_room.value(), 0.38);
        assert_eq!(params.mic_hall.value(), 0.22);
    }

    #[test]
    fn capture_editor_png_when_requested() {
        let Ok(path) = std::env::var("KLYNTONE_EDITOR_CAPTURE") else {
            return;
        };
        let (mut app, _params, gui) = test_app();
        // The capture is a still frame; pretend the audio thread has already
        // installed the initial preset so the status chrome matches a live
        // editor instead of the "waiting" state.
        app.shared.set_status(STATUS_READY);
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let width = 1100;
        let height = 700;
        let mut raw_input = egui::RawInput::default();
        raw_input.screen_rect = Some(Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(width as f32, height as f32),
        ));
        raw_input.time = Some(0.0);
        raw_input.focused = true;

        let mut output = ctx.run_ui(raw_input, |ui| {
            let setter = gui.param_setter();
            app.draw(ui, &setter);
        });
        let rgba = rasterize_editor(&ctx, &mut output, width, height);

        let file = std::fs::File::create(&path).expect("create capture file");
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer
            .write_image_data(&rgba)
            .expect("write editor capture");
    }

    fn rasterize_editor(
        ctx: &egui::Context,
        output: &mut egui::FullOutput,
        width: usize,
        height: usize,
    ) -> Vec<u8> {
        use egui::epaint::{ImageData, Primitive};

        // The only texture egui uses here is the font atlas. Extract its full
        // image and sample its alpha channel; solid shapes use WHITE_UV.
        let mut texture_size = (1usize, 1usize);
        let mut texture = vec![255u8; 4];
        for (_, deltas) in &output.textures_delta.set {
            for delta in deltas {
                if delta.pos.is_none() {
                    let ImageData::Color(image) = &delta.image;
                    texture_size = (image.size[0], image.size[1]);
                    texture.clear();
                    texture.extend(
                        image
                            .pixels
                            .iter()
                            .flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b(), pixel.a()]),
                    );
                }
            }
        }

        let primitives = ctx.tessellate(std::mem::take(&mut output.shapes), 1.0);
        let mut canvas = vec![[16.0f32 / 255.0, 22.0 / 255.0, 28.0 / 255.0, 1.0]; width * height];

        let sample_alpha = |u: f32, v: f32| -> f32 {
            if u <= 0.0001 && v <= 0.0001 {
                return 1.0;
            }
            let (tw, th) = texture_size;
            if tw == 0 || th == 0 {
                return 1.0;
            }
            let x = (u.clamp(0.0, 1.0) * tw as f32 - 0.5).clamp(0.0, tw as f32 - 1.0);
            let y = (v.clamp(0.0, 1.0) * th as f32 - 0.5).clamp(0.0, th as f32 - 1.0);
            let x0 = x.floor() as usize;
            let y0 = y.floor() as usize;
            let x1 = (x0 + 1).min(tw - 1);
            let y1 = (y0 + 1).min(th - 1);
            let fx = x - x0 as f32;
            let fy = y - y0 as f32;
            let alpha = |x: usize, y: usize| texture[(y * tw + x) * 4 + 3] as f32 / 255.0;
            let top = alpha(x0, y0) * (1.0 - fx) + alpha(x1, y0) * fx;
            let bottom = alpha(x0, y1) * (1.0 - fx) + alpha(x1, y1) * fx;
            top * (1.0 - fy) + bottom * fy
        };

        for clipped in primitives {
            let Primitive::Mesh(mesh) = clipped.primitive else {
                continue;
            };
            let clip = clipped.clip_rect;
            for triangle in mesh.indices.chunks_exact(3) {
                let v0 = &mesh.vertices[triangle[0] as usize];
                let v1 = &mesh.vertices[triangle[1] as usize];
                let v2 = &mesh.vertices[triangle[2] as usize];
                let p0 = v0.pos;
                let p1 = v1.pos;
                let p2 = v2.pos;

                let area = edge(p0, p1, p2);
                if area.abs() < 1e-9 {
                    continue;
                }

                let min_x = p0.x.min(p1.x).min(p2.x).max(clip.left()).max(0.0).floor() as usize;
                let max_x =
                    p0.x.max(p1.x)
                        .max(p2.x)
                        .min(clip.right())
                        .min(width as f32)
                        .ceil() as usize;
                let min_y = p0.y.min(p1.y).min(p2.y).max(clip.top()).max(0.0).floor() as usize;
                let max_y =
                    p0.y.max(p1.y)
                        .max(p2.y)
                        .min(clip.bottom())
                        .min(height as f32)
                        .ceil() as usize;

                for y in min_y..max_y.min(height) {
                    for x in min_x..max_x.min(width) {
                        let point = pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = edge(p1, p2, point) / area;
                        let w1 = edge(p2, p0, point) / area;
                        let w2 = edge(p0, p1, point) / area;
                        if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                            continue;
                        }

                        let u = w0 * v0.uv.x + w1 * v1.uv.x + w2 * v2.uv.x;
                        let v = w0 * v0.uv.y + w1 * v1.uv.y + w2 * v2.uv.y;
                        let alpha = sample_alpha(u, v);
                        if alpha <= 0.0 {
                            continue;
                        }

                        let channel = |a: u8, b: u8, c: u8| {
                            (w0 * a as f32 + w1 * b as f32 + w2 * c as f32) / 255.0
                        };
                        let src = [
                            channel(v0.color.r(), v1.color.r(), v2.color.r()) * alpha,
                            channel(v0.color.g(), v1.color.g(), v2.color.g()) * alpha,
                            channel(v0.color.b(), v1.color.b(), v2.color.b()) * alpha,
                            channel(v0.color.a(), v1.color.a(), v2.color.a()) * alpha,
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
            .flat_map(|pixel| {
                [
                    (pixel[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (pixel[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (pixel[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (pixel[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                ]
            })
            .collect()
    }

    fn edge(a: Pos2, b: Pos2, c: Pos2) -> f32 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    }

    #[test]
    fn responsive_layouts_stay_inside_the_viewport() {
        for (width, height) in [
            (1400.0, 900.0),
            (1100.0, 700.0),
            (900.0, 600.0),
            (800.0, 560.0),
            (700.0, 500.0),
        ] {
            let (mut app, _params, gui) = test_app();
            let ctx = egui::Context::default();
            theme::apply_theme(&ctx);
            run_frame(&ctx, &mut app, &gui, vec2(width, height), 0.0, vec![]);

            let metrics = app
                .last_metrics
                .unwrap_or_else(|| panic!("no render metrics at {width}x{height}"));
            let eps = 1.0;
            assert!(metrics.viewport.width() > 0.0);
            assert!(metrics.content.left() >= metrics.viewport.left() - eps);
            assert!(metrics.content.right() <= metrics.viewport.right() + eps);
            assert!(metrics.content.top() >= metrics.viewport.top() - eps);
            assert!(metrics.content.bottom() <= metrics.viewport.bottom() + eps);
            assert!(
                metrics.min_panel_width >= 0.0,
                "negative panel width at {width}x{height}: {}",
                metrics.min_panel_width
            );

            let plan = LayoutPlan::for_viewport(vec2(width, height));
            assert!(plan.left_width >= 0.0);
            assert!(plan.right_width >= 0.0);
            assert!(plan.centre_width > 0.0);
            assert!(plan.min_panel_width() >= 0.0);
            if width >= 820.0 {
                assert!(plan.centre_width >= 280.0);
            }
            if height < 620.0 {
                assert!(metrics.scroll_main, "expected main scroll at {height}px");
            } else {
                assert!(!metrics.scroll_main, "unexpected scroll at {height}px");
            }
        }
    }

    #[test]
    fn keyswitch_click_changes_articulation_and_keeps_rendering() {
        let (mut app, params, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        run_frame(&ctx, &mut app, &gui, vec2(1100.0, 700.0), 0.0, vec![]);
        let pills = app.pill_rects.clone();
        assert!(
            pills.len() >= 2,
            "expected at least two keyswitch pills, got {}",
            pills.len()
        );
        assert_eq!(params.articulation.value(), 0);

        let target = pills[1].center();
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(1100.0, 700.0),
            0.1,
            vec![Event::PointerMoved(target)],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(1100.0, 700.0),
            0.2,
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
            vec2(1100.0, 700.0),
            0.3,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            }],
        );
        // One more frame proves the editor still paints after the selection.
        run_frame(&ctx, &mut app, &gui, vec2(1100.0, 700.0), 0.4, vec![]);

        assert_eq!(params.articulation.value(), 1);
        assert!(app.last_metrics.is_some());
        assert!(!app.pill_rects.is_empty());
    }

    #[test]
    fn audition_keyboard_press_hold_drag_and_release() {
        let layout = KeyboardLayout::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(700.0, 46.0)));
        let mut state = AuditionState::default();
        let c3 = layout.white_key_center(0);
        let d3 = layout.white_key_center(1);
        let c_sharp3 = layout.black_key_center(0, 0);

        // Press once: one note-on, no repeats while held.
        assert_eq!(
            state.update(true, Some(c3), &layout),
            vec![AuditionEvent::NoteOn(48)]
        );
        assert!(state.update(true, Some(c3), &layout).is_empty());
        assert!(
            state
                .update(true, Some(c3 + vec2(1.0, 0.0)), &layout)
                .is_empty()
        );

        // Drag to another white key: old note off, new note on.
        assert_eq!(
            state.update(true, Some(d3), &layout),
            vec![AuditionEvent::NoteOff(48), AuditionEvent::NoteOn(50)]
        );

        // Drag onto a black key: black keys have priority in hit testing.
        assert_eq!(
            state.update(true, Some(c_sharp3), &layout),
            vec![AuditionEvent::NoteOff(50), AuditionEvent::NoteOn(49)]
        );

        // Drag off the keys: release, and do not repeat the note-off.
        let outside = pos2(-10.0, -10.0);
        assert_eq!(
            state.update(true, Some(outside), &layout),
            vec![AuditionEvent::NoteOff(49)]
        );
        assert!(state.update(true, Some(outside), &layout).is_empty());
        assert!(state.update(false, None, &layout).is_empty());

        // Press again after release, then release the state explicitly (used
        // when the articulation changes and the SFZ is swapped).
        assert_eq!(
            state.update(true, Some(c3), &layout),
            vec![AuditionEvent::NoteOn(48)]
        );
        assert_eq!(state.release(), Some(48));
        assert_eq!(state.release(), None);
    }

    #[test]
    fn audition_keyboard_ui_does_not_change_articulation() {
        let (mut app, params, gui) = test_app();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        run_frame(&ctx, &mut app, &gui, vec2(1100.0, 700.0), 0.0, vec![]);
        let keys = app
            .audition_keys_rect
            .expect("audition keyboard should be laid out");
        let target = KeyboardLayout::new(keys).white_key_center(3);

        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(1100.0, 700.0),
            0.1,
            vec![Event::PointerMoved(target)],
        );
        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(1100.0, 700.0),
            0.2,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            }],
        );
        assert_eq!(app.audition.held_note, Some(53)); // F3
        assert_eq!(params.articulation.value(), 0);

        run_frame(
            &ctx,
            &mut app,
            &gui,
            vec2(1100.0, 700.0),
            0.3,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::default(),
            }],
        );
        assert_eq!(app.audition.held_note, None);
        assert_eq!(params.articulation.value(), 0);
        assert!(app.last_metrics.is_some());
    }

    #[test]
    fn changing_articulation_releases_audition_note_first() {
        let (mut app, params, gui) = test_app();
        app.audition.held_note = Some(60);
        let setter = gui.param_setter();
        app.select_articulation(&setter, 0, 1);
        assert_eq!(app.audition.held_note, None);
        assert_eq!(params.articulation.value(), 1);
    }
}
