use std::collections::HashMap;
use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use klyntone_core::{
    AssetId, Clip, ClipId, MidiClip, Project, TrackId, TrackKind, beat_grid_samples, format_ruler,
    format_timecode, snap_samples,
};
use klyntone_media::PeakPyramid;

use crate::gradient::paint_vertical_gradient;
use crate::icons::{IconSet, paint_icon};
use crate::theme::{
    ACCENT, ACCENT_WARM, BG_DARKEST, BG_HOVER, BG_PANEL, BG_RAISED, BG_RULER, BG_TRACK,
    BG_TRACK_ALT, GRID, GRID_FAINT, PLAYHEAD, TEXT, TEXT_DIM,
};

const RULER_HEIGHT: f32 = 24.0;
const HEADER_WIDTH: f32 = 210.0;
const SCROLLBAR_HEIGHT: f32 = 14.0;
const ADD_TRACK_FOOTER_HEIGHT: f32 = 58.0;
const ADD_TRACK_BUTTON_SIZE: f32 = 42.0;
const CLIP_EDGE_GRAB: f32 = 6.0;
const MIN_PIXELS_PER_SECOND: f32 = 2.0;
const MAX_PIXELS_PER_SECOND: f32 = 6000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineAction {
    Seek(i64),
    SelectTrack(Option<TrackId>),
    SelectClip(Option<(TrackId, ClipId)>),
    SelectMidiClip(Option<(TrackId, ClipId)>),
    OpenMidiClip {
        track: TrackId,
        clip: ClipId,
    },
    ToggleMute(TrackId),
    ToggleSolo(TrackId),
    ToggleArm(TrackId),
    MoveClip {
        track: TrackId,
        clip: ClipId,
        new_start: i64,
    },
    TrimClipStart {
        track: TrackId,
        clip: ClipId,
        new_start: i64,
    },
    TrimClipEnd {
        track: TrackId,
        clip: ClipId,
        new_end: i64,
    },
    DeleteClip {
        track: TrackId,
        clip: ClipId,
    },
    OpenClip {
        track: TrackId,
        clip: ClipId,
    },
    AddTrack {
        kind: TrackKind,
        after_selected: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderBadge {
    Mute,
    Solo,
    Arm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragKind {
    Move,
    TrimStart,
    TrimEnd,
}

#[derive(Debug, Clone, Copy)]
struct DragState {
    kind: DragKind,
    track: TrackId,
    clip: ClipId,
    pointer_start_x: f32,
    original_start: i64,
    original_offset: i64,
    original_duration: i64,
    preview_start: i64,
    preview_offset: i64,
    preview_duration: i64,
}

#[derive(Debug, Clone)]
pub struct TimelineState {
    pub scroll_seconds: f64,
    pub scroll_y: f32,
    pub pixels_per_second: f32,
    pub snap_enabled: bool,
    pub snap_division: u32,
    pub follow_playhead: bool,
    pub selected_track: Option<TrackId>,
    pub selected_clip: Option<(TrackId, ClipId)>,
    pub selected_midi: Option<(TrackId, ClipId)>,
    drag: Option<DragState>,
    pub last_visible_seconds: f64,
    last_lane_left: f32,
    /// Persisted checkbox state for the add-track popup.
    pub add_after_selected: bool,
    /// Set by the Ctrl+T shortcut to open the add-track popup.
    pub open_add_menu: bool,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            scroll_seconds: 0.0,
            scroll_y: 0.0,
            pixels_per_second: 80.0,
            snap_enabled: true,
            snap_division: 1,
            follow_playhead: true,
            selected_track: None,
            selected_clip: None,
            selected_midi: None,
            drag: None,
            last_visible_seconds: 10.0,
            last_lane_left: HEADER_WIDTH,
            add_after_selected: false,
            open_add_menu: false,
        }
    }
}

impl TimelineState {
    pub fn zoom_at(&mut self, factor: f32, anchor_seconds: f64) {
        let old = self.pixels_per_second;
        let new = (old * factor).clamp(MIN_PIXELS_PER_SECOND, MAX_PIXELS_PER_SECOND);
        if (new - old).abs() < f32::EPSILON {
            return;
        }
        let anchor_offset = anchor_seconds - self.scroll_seconds;
        self.pixels_per_second = new;
        self.scroll_seconds = (anchor_seconds - anchor_offset * (old as f64 / new as f64)).max(0.0);
    }

    pub fn zoom_to_fit(&mut self, duration_seconds: f64, visible_width: f32) {
        if duration_seconds <= 0.0 || visible_width <= 1.0 {
            return;
        }
        self.scroll_seconds = 0.0;
        self.pixels_per_second = (visible_width / duration_seconds as f32)
            .clamp(MIN_PIXELS_PER_SECOND, MAX_PIXELS_PER_SECOND);
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }
}

pub struct TimelineWidget<'a> {
    pub project: &'a Project,
    pub state: &'a mut TimelineState,
    pub waveforms: &'a HashMap<AssetId, Arc<PeakPyramid>>,
    pub video_thumbnails: &'a HashMap<AssetId, Arc<Vec<egui::TextureHandle>>>,
    pub icons: &'a IconSet,
    pub playhead: i64,
    pub recording: bool,
}

pub struct TimelineResponse {
    pub actions: Vec<TimelineAction>,
}

impl<'a> TimelineWidget<'a> {
    pub fn show(mut self, ui: &mut Ui) -> TimelineResponse {
        let mut actions = Vec::new();
        let available = ui.available_size();
        if available.x < 50.0 || available.y < 50.0 {
            return TimelineResponse { actions };
        }
        let (response, painter) = ui.allocate_painter(available, Sense::click_and_drag());
        let rect = response.rect;
        let sample_rate = self.project.sample_rate.max(1);

        painter.rect_filled(rect, CornerRadius::ZERO, BG_PANEL);
        let ruler_rect = Rect::from_min_max(
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), rect.top() + RULER_HEIGHT),
        );
        let body_rect = Rect::from_min_max(
            pos2(rect.left(), rect.top() + RULER_HEIGHT),
            pos2(rect.right(), rect.bottom() - SCROLLBAR_HEIGHT),
        );
        let lanes_rect = Rect::from_min_max(
            pos2(rect.left() + HEADER_WIDTH, body_rect.top()),
            pos2(rect.right(), body_rect.bottom()),
        );
        let headers_rect = Rect::from_min_max(
            pos2(rect.left(), body_rect.top()),
            pos2(rect.left() + HEADER_WIDTH, body_rect.bottom()),
        );
        let show_add_button = body_rect.height() > ADD_TRACK_FOOTER_HEIGHT + 24.0;
        let add_footer_rect = Rect::from_min_max(
            pos2(rect.left(), body_rect.bottom() - ADD_TRACK_FOOTER_HEIGHT),
            pos2(rect.left() + HEADER_WIDTH, body_rect.bottom()),
        );
        let add_button_rect = Rect::from_center_size(
            add_footer_rect.center(),
            vec2(ADD_TRACK_BUTTON_SIZE, ADD_TRACK_BUTTON_SIZE),
        );

        if lanes_rect.width() <= 10.0 || body_rect.height() <= 10.0 {
            return TimelineResponse { actions };
        }

        let visible_seconds =
            lanes_rect.width() as f64 / self.state.pixels_per_second.max(1.0) as f64;
        self.state.last_visible_seconds = visible_seconds;
        let total_seconds = (self.project.duration_samples().max(1) as f64 / sample_rate as f64)
            .max(visible_seconds);
        let max_scroll = (total_seconds - visible_seconds).max(0.0);
        self.state.scroll_seconds = self.state.scroll_seconds.clamp(0.0, max_scroll);

        let total_track_height: f32 = self.project.tracks.iter().map(|t| t.height.max(36.0)).sum();
        let max_scroll_y = (total_track_height - body_rect.height()).max(0.0);
        self.state.scroll_y = self.state.scroll_y.clamp(0.0, max_scroll_y);

        if self.state.follow_playhead && self.playhead > 0 {
            let playhead_seconds = self.playhead as f64 / sample_rate as f64;
            if playhead_seconds < self.state.scroll_seconds
                || playhead_seconds > self.state.scroll_seconds + visible_seconds * 0.92
            {
                self.state.scroll_seconds = (playhead_seconds - visible_seconds * 0.25).max(0.0);
            }
        }

        let lane_left = lanes_rect.left();
        let input_scroll = self.state.scroll_seconds;
        let input_pps = self.state.pixels_per_second;
        let x_to_time =
            move |x: f32| -> f64 { input_scroll + ((x - lane_left) / input_pps.max(1.0)) as f64 };

        self.state.last_lane_left = lane_left;

        // ---------------------------------------------------------------- input
        let pointer_over_add_footer = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pointer| show_add_button && add_footer_rect.contains(pointer));
        if !pointer_over_add_footer {
            self.handle_input(
                ui,
                &response,
                ruler_rect,
                lanes_rect,
                headers_rect,
                body_rect,
                sample_rate,
                &x_to_time,
                &mut actions,
            );
        }

        let scroll = self.state.scroll_seconds;
        let pps = self.state.pixels_per_second;
        let time_to_x =
            move |seconds: f64| -> f32 { lane_left + ((seconds - scroll) * pps as f64) as f32 };
        let sample_to_x =
            move |sample: i64| -> f32 { time_to_x(sample as f64 / sample_rate as f64) };

        // --------------------------------------------------------------- ruler
        painter.rect_filled(ruler_rect, CornerRadius::ZERO, BG_RULER);
        painter.line_segment(
            [
                pos2(ruler_rect.left(), ruler_rect.bottom()),
                pos2(ruler_rect.right(), ruler_rect.bottom()),
            ],
            Stroke::new(1.0, GRID),
        );
        self.paint_ruler(
            &painter,
            ruler_rect,
            lanes_rect,
            sample_rate,
            &time_to_x,
            visible_seconds,
        );

        // -------------------------------------------------------------- headers
        painter.rect_filled(headers_rect, CornerRadius::ZERO, BG_RAISED);
        painter.line_segment(
            [
                pos2(headers_rect.right(), headers_rect.top()),
                pos2(headers_rect.right(), headers_rect.bottom()),
            ],
            Stroke::new(1.0, GRID),
        );

        let mut y = body_rect.top() - self.state.scroll_y;
        let mut visible_tracks = Vec::new();
        for (index, track) in self.project.tracks.iter().enumerate() {
            let height = track.height.max(36.0);
            let track_rect =
                Rect::from_min_max(pos2(rect.left(), y), pos2(rect.right(), y + height));
            let header_rect = Rect::from_min_max(
                pos2(rect.left(), y),
                pos2(rect.left() + HEADER_WIDTH, y + height),
            );
            let lane_rect = Rect::from_min_max(
                pos2(lanes_rect.left(), y),
                pos2(lanes_rect.right(), y + height),
            );
            if track_rect.bottom() >= body_rect.top() && track_rect.top() <= body_rect.bottom() {
                visible_tracks.push((index, track.id, track_rect, header_rect, lane_rect, height));
                self.paint_track(
                    &painter,
                    body_rect,
                    lanes_rect,
                    header_rect,
                    lane_rect,
                    track,
                    index,
                    sample_to_x,
                    &x_to_time,
                    sample_rate,
                );
            }
            y += height;
        }

        // ---------------------------------------------------------------- clips
        for (_, track_id, _, _, lane_rect, _) in &visible_tracks {
            let Some(track) = self.project.track(*track_id) else {
                continue;
            };
            for clip in &track.clips {
                self.paint_clip(
                    &painter,
                    *track_id,
                    track.color,
                    clip,
                    *lane_rect,
                    &sample_to_x,
                    sample_rate,
                    track.kind == TrackKind::Video,
                );
            }
        }

        for (_, track_id, _, _, lane_rect, _) in &visible_tracks {
            let Some(track) = self.project.track(*track_id) else {
                continue;
            };
            for midi_clip in &track.midi_clips {
                self.paint_midi_clip(
                    &painter,
                    *track_id,
                    midi_clip,
                    *lane_rect,
                    &sample_to_x,
                    sample_rate,
                );
            }
        }

        // -------------------------------------------------------------- playhead
        let playhead_x = sample_to_x(self.playhead);
        if playhead_x >= lanes_rect.left() - 1.0 && playhead_x <= lanes_rect.right() + 1.0 {
            painter.line_segment(
                [
                    pos2(playhead_x, ruler_rect.top()),
                    pos2(playhead_x, body_rect.bottom()),
                ],
                Stroke::new(1.5, PLAYHEAD),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    pos2(playhead_x - 5.0, ruler_rect.top()),
                    pos2(playhead_x + 5.0, ruler_rect.top()),
                    pos2(playhead_x, ruler_rect.top() + 8.0),
                ],
                PLAYHEAD,
                Stroke::NONE,
            ));
        }

        // -------------------------------------------------------------- empty UI
        if self.project.tracks.is_empty() {
            painter.text(
                pos2(lanes_rect.center().x, lanes_rect.center().y - 44.0),
                Align2::CENTER_CENTER,
                "Importá audio o video para comenzar",
                FontId::proportional(16.0),
                TEXT_DIM,
            );
            let empty_button_rect = Rect::from_center_size(
                pos2(lanes_rect.center().x, lanes_rect.center().y + 26.0),
                vec2(250.0, 44.0),
            );
            let empty_response = ui.interact(
                empty_button_rect,
                ui.make_persistent_id("empty_add_track"),
                Sense::click(),
            );
            let fill = if empty_response.is_pointer_button_down_on() {
                ACCENT.gamma_multiply(0.55)
            } else if empty_response.hovered() {
                BG_HOVER
            } else {
                BG_RAISED
            };
            painter.rect_filled(empty_button_rect, CornerRadius::same(7), fill);
            painter.rect_stroke(
                empty_button_rect,
                CornerRadius::same(7),
                Stroke::new(
                    1.0,
                    if empty_response.hovered() {
                        ACCENT
                    } else {
                        GRID
                    },
                ),
                StrokeKind::Inside,
            );
            paint_icon(
                &painter,
                &self.icons.plus,
                Rect::from_center_size(
                    pos2(
                        empty_button_rect.left() + 26.0,
                        empty_button_rect.center().y,
                    ),
                    vec2(18.0, 18.0),
                ),
                TEXT,
            );
            painter.text(
                pos2(
                    empty_button_rect.left() + 46.0,
                    empty_button_rect.center().y,
                ),
                Align2::LEFT_CENTER,
                "Agregar pista de audio",
                FontId::proportional(14.0),
                TEXT,
            );
            if empty_response.clicked() {
                actions.push(TimelineAction::AddTrack {
                    kind: TrackKind::Audio,
                    after_selected: false,
                });
            }
        }

        // --------------------------------------------------- add-track footer
        if show_add_button {
            let add_response = ui.interact(
                add_button_rect,
                ui.make_persistent_id("add_track_button"),
                Sense::click(),
            );
            painter.rect_filled(add_footer_rect, CornerRadius::ZERO, BG_PANEL);
            painter.line_segment(
                [add_footer_rect.left_top(), add_footer_rect.right_top()],
                Stroke::new(1.0, GRID_FAINT),
            );
            let fill = if add_response.is_pointer_button_down_on() {
                ACCENT.gamma_multiply(0.55)
            } else if add_response.hovered() {
                BG_HOVER
            } else {
                BG_RAISED
            };
            painter.rect_filled(add_button_rect, CornerRadius::same(7), fill);
            painter.rect_stroke(
                add_button_rect,
                CornerRadius::same(7),
                Stroke::new(1.0, if add_response.hovered() { ACCENT } else { GRID }),
                StrokeKind::Inside,
            );
            paint_icon(
                &painter,
                &self.icons.plus,
                Rect::from_center_size(add_button_rect.center(), vec2(22.0, 22.0)),
                TEXT,
            );
            add_response.clone().on_hover_text("Agregar pista (Ctrl+T)");

            let add_clicked = add_response.clicked()
                || (response.clicked()
                    && response
                        .interact_pointer_pos()
                        .is_some_and(|pointer| add_button_rect.contains(pointer)));
            if add_clicked {
                self.state.open_add_menu = !self.state.open_add_menu;
            }
            if self.state.open_add_menu {
                let mut after_selected = self.state.add_after_selected;
                let mut chosen = None;
                let menu = egui::Area::new(ui.make_persistent_id("add_track_menu"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(pos2(
                        add_button_rect.right() + 8.0,
                        add_button_rect.top() - 4.0,
                    ))
                    .pivot(egui::Align2::LEFT_BOTTOM)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::menu(ui.style()).show(ui, |ui| {
                            chosen = add_track_menu_ui(ui, &mut after_selected);
                        });
                    });
                self.state.add_after_selected = after_selected;
                let menu_rect = menu.response.rect;
                let clicked_outside = ui.ctx().input(|input| input.pointer.any_click())
                    && ui.ctx().pointer_interact_pos().is_some_and(|pointer| {
                        !menu_rect.contains(pointer) && !add_button_rect.contains(pointer)
                    });
                let escape = ui.ctx().input(|input| input.key_pressed(egui::Key::Escape));
                if let Some(kind) = chosen {
                    actions.push(TimelineAction::AddTrack {
                        kind,
                        after_selected,
                    });
                    self.state.open_add_menu = false;
                } else if clicked_outside || escape {
                    self.state.open_add_menu = false;
                }
            }
        }

        // ------------------------------------------------------------- footer
        let footer_rect = Rect::from_min_max(
            pos2(rect.left(), rect.bottom() - SCROLLBAR_HEIGHT),
            rect.max,
        );
        painter.rect_filled(footer_rect, CornerRadius::ZERO, BG_DARKEST);
        painter.text(
            pos2(footer_rect.left() + 8.0, footer_rect.center().y),
            Align2::LEFT_CENTER,
            format!(
                "{}  ·  {} px/s  ·  {} pistas",
                format_timecode(self.playhead, sample_rate),
                self.state.pixels_per_second.round() as i64,
                self.project.tracks.len()
            ),
            FontId::proportional(11.0),
            TEXT_DIM,
        );
        if self.recording {
            let icon_rect = Rect::from_center_size(
                pos2(footer_rect.right() - 16.0, footer_rect.center().y),
                vec2(10.0, 10.0),
            );
            paint_icon(
                &painter,
                &self.icons.record,
                icon_rect,
                Color32::from_rgb(235, 90, 90),
            );
        }

        // Keep the graph responsive while the transport is running.
        if self.recording {
            ui.ctx().request_repaint();
        }

        TimelineResponse { actions }
    }

    fn handle_input(
        &mut self,
        ui: &Ui,
        response: &Response,
        ruler_rect: Rect,
        lanes_rect: Rect,
        headers_rect: Rect,
        body_rect: Rect,
        sample_rate: u32,
        x_to_time: &impl Fn(f32) -> f64,
        actions: &mut Vec<TimelineAction>,
    ) {
        if response.hovered() {
            let (scroll, modifiers, zoom_delta) =
                ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.zoom_delta()));
            if modifiers.ctrl || modifiers.command {
                if (zoom_delta - 1.0).abs() > f32::EPSILON
                    && let Some(pointer) = response.hover_pos()
                {
                    let anchor = x_to_time(pointer.x.clamp(lanes_rect.left(), lanes_rect.right()));
                    self.state.zoom_at(zoom_delta, anchor);
                }
            } else if modifiers.shift || scroll.x.abs() > 0.0 {
                let delta = if scroll.x.abs() > 0.0 {
                    scroll.x
                } else {
                    scroll.y
                };
                let delta_seconds = delta as f64 / self.state.pixels_per_second as f64;
                self.state.scroll_seconds = (self.state.scroll_seconds - delta_seconds).max(0.0);
                self.state.follow_playhead = false;
            } else if scroll.y.abs() > 0.0 {
                self.state.scroll_y = (self.state.scroll_y - scroll.y).clamp(0.0, f32::MAX);
            }
        }

        let pointer = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());

        // Seek by clicking or dragging in the ruler, or with the middle button
        // anywhere over the lanes.
        if let Some(pointer) = pointer {
            let in_ruler = pointer.y <= ruler_rect.bottom() && pointer.x >= lanes_rect.left();
            let middle_drag =
                response.is_pointer_button_down_on() && ui.input(|i| i.pointer.middle_down());
            if (in_ruler && response.is_pointer_button_down_on()) || middle_drag {
                let mut sample = (x_to_time(pointer.x.clamp(lanes_rect.left(), lanes_rect.right()))
                    * sample_rate as f64) as i64;
                if self.state.snap_enabled && !middle_drag {
                    let grid = beat_grid_samples(
                        self.project.tempo.bpm,
                        sample_rate,
                        self.state.snap_division.max(1),
                    );
                    sample = snap_samples(sample, grid);
                }
                actions.push(TimelineAction::Seek(sample.max(0)));
            }
        }

        if response.drag_started() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if pointer.y > ruler_rect.bottom() && pointer.x >= lanes_rect.left() {
                    if let Some((track_id, clip_id)) = self.hit_test_clip(pointer, lanes_rect) {
                        if let Some((kind, grab_x)) =
                            self.hit_test_clip_edge(pointer, lanes_rect, track_id, clip_id)
                        {
                            let Some(track) = self.project.track(track_id) else {
                                return;
                            };
                            let Some(clip) = track.clip(clip_id) else {
                                return;
                            };
                            self.state.selected_track = Some(track_id);
                            self.state.selected_clip = Some((track_id, clip_id));
                            self.state.selected_midi = None;
                            actions.push(TimelineAction::SelectTrack(Some(track_id)));
                            actions.push(TimelineAction::SelectClip(Some((track_id, clip_id))));
                            self.state.drag = Some(DragState {
                                kind,
                                track: track_id,
                                clip: clip_id,
                                pointer_start_x: grab_x,
                                original_start: clip.start,
                                original_offset: clip.offset,
                                original_duration: clip.duration,
                                preview_start: clip.start,
                                preview_offset: clip.offset,
                                preview_duration: clip.duration,
                            });
                        }
                    }
                }
            }
        }

        if response.dragged() {
            if let Some(drag) = self.state.drag.as_mut() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    let delta_samples = ((pointer.x - drag.pointer_start_x)
                        / self.state.pixels_per_second.max(1.0)
                        * sample_rate as f32) as i64;
                    let mut delta = delta_samples;
                    if self.state.snap_enabled {
                        let grid = beat_grid_samples(
                            self.project.tempo.bpm,
                            sample_rate,
                            self.state.snap_division.max(1),
                        );
                        let snapped_start = snap_samples(drag.original_start + delta, grid);
                        delta = snapped_start - drag.original_start;
                    }
                    match drag.kind {
                        DragKind::Move => {
                            drag.preview_start = (drag.original_start + delta).max(0);
                            drag.preview_offset = drag.original_offset;
                            drag.preview_duration = drag.original_duration;
                        }
                        DragKind::TrimStart => {
                            let new_start = (drag.original_start + delta)
                                .clamp(0, drag.original_start + drag.original_duration - 1);
                            let shift = new_start - drag.original_start;
                            drag.preview_start = new_start;
                            drag.preview_offset = (drag.original_offset + shift).max(0);
                            drag.preview_duration = (drag.original_duration - shift).max(1);
                        }
                        DragKind::TrimEnd => {
                            let new_end = (drag.original_start + drag.original_duration + delta)
                                .max(drag.original_start + 1);
                            drag.preview_duration = new_end - drag.original_start;
                        }
                    }
                }
            }
        }

        if response.drag_stopped() {
            if let Some(drag) = self.state.drag.take() {
                match drag.kind {
                    DragKind::Move => {
                        if drag.preview_start != drag.original_start {
                            actions.push(TimelineAction::MoveClip {
                                track: drag.track,
                                clip: drag.clip,
                                new_start: drag.preview_start,
                            });
                        }
                    }
                    DragKind::TrimStart => {
                        if drag.preview_start != drag.original_start {
                            actions.push(TimelineAction::TrimClipStart {
                                track: drag.track,
                                clip: drag.clip,
                                new_start: drag.preview_start,
                            });
                        }
                    }
                    DragKind::TrimEnd => {
                        if drag.preview_duration != drag.original_duration {
                            actions.push(TimelineAction::TrimClipEnd {
                                track: drag.track,
                                clip: drag.clip,
                                new_end: drag.preview_start + drag.preview_duration,
                            });
                        }
                    }
                }
            }
        }

        if response.clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if pointer.y <= ruler_rect.bottom() {
                    // Already handled by the seek logic above.
                } else if pointer.x >= lanes_rect.left() {
                    if let Some((track_id, clip_id)) = self.hit_test_clip(pointer, lanes_rect) {
                        self.state.selected_track = Some(track_id);
                        self.state.selected_clip = Some((track_id, clip_id));
                        self.state.selected_midi = None;
                        actions.push(TimelineAction::SelectTrack(Some(track_id)));
                        actions.push(TimelineAction::SelectClip(Some((track_id, clip_id))));
                        actions.push(TimelineAction::SelectMidiClip(None));
                    } else if let Some((track_id, clip_id)) =
                        self.hit_test_midi_clip(pointer, lanes_rect)
                    {
                        self.state.selected_track = Some(track_id);
                        self.state.selected_midi = Some((track_id, clip_id));
                        self.state.selected_clip = None;
                        actions.push(TimelineAction::SelectTrack(Some(track_id)));
                        actions.push(TimelineAction::SelectMidiClip(Some((track_id, clip_id))));
                        actions.push(TimelineAction::SelectClip(None));
                    } else {
                        self.state.selected_clip = None;
                        self.state.selected_midi = None;
                        actions.push(TimelineAction::SelectClip(None));
                        actions.push(TimelineAction::SelectMidiClip(None));
                    }
                } else if headers_rect.contains(pointer) {
                    if let Some((track_id, badge)) = self.hit_test_header_badge(pointer, body_rect)
                    {
                        self.state.selected_track = Some(track_id);
                        actions.push(TimelineAction::SelectTrack(Some(track_id)));
                        actions.push(match badge {
                            HeaderBadge::Mute => TimelineAction::ToggleMute(track_id),
                            HeaderBadge::Solo => TimelineAction::ToggleSolo(track_id),
                            HeaderBadge::Arm => TimelineAction::ToggleArm(track_id),
                        });
                    } else if let Some(track_id) = self.hit_test_track_header(pointer, body_rect) {
                        self.state.selected_track = Some(track_id);
                        actions.push(TimelineAction::SelectTrack(Some(track_id)));
                    }
                }
            }
        }

        if response.double_clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                if pointer.x >= lanes_rect.left() && pointer.y > ruler_rect.bottom() {
                    if let Some((track_id, clip_id)) = self.hit_test_clip(pointer, lanes_rect) {
                        actions.push(TimelineAction::OpenClip {
                            track: track_id,
                            clip: clip_id,
                        });
                    } else if let Some((track_id, clip_id)) =
                        self.hit_test_midi_clip(pointer, lanes_rect)
                    {
                        self.state.selected_midi = Some((track_id, clip_id));
                        actions.push(TimelineAction::OpenMidiClip {
                            track: track_id,
                            clip: clip_id,
                        });
                    }
                }
            }
        }
    }

    fn hit_test_track_header(&self, pointer: Pos2, body_rect: Rect) -> Option<TrackId> {
        if pointer.x >= self.state.last_lane_left || pointer.y < body_rect.top() {
            return None;
        }
        let mut top = body_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = track.height.max(36.0);
            if pointer.y >= top && pointer.y < top + height {
                return Some(track.id);
            }
            top += height;
        }
        None
    }

    fn hit_test_header_badge(
        &self,
        pointer: Pos2,
        body_rect: Rect,
    ) -> Option<(TrackId, HeaderBadge)> {
        if pointer.x >= self.state.last_lane_left || pointer.y < body_rect.top() {
            return None;
        }
        let mut top = body_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = track.height.max(36.0);
            let header_rect = Rect::from_min_max(
                pos2(self.state.last_lane_left - HEADER_WIDTH, top),
                pos2(self.state.last_lane_left, top + height),
            );
            if header_rect.contains(pointer) {
                for index in 0..3 {
                    let (badge, rect) = header_badge_rect(header_rect, index);
                    if rect.contains(pointer) {
                        return Some((track.id, badge));
                    }
                }
                return None;
            }
            top += height;
        }
        None
    }

    fn hit_test_clip(&self, pointer: Pos2, lanes_rect: Rect) -> Option<(TrackId, ClipId)> {
        if pointer.x < lanes_rect.left() || pointer.y < lanes_rect.top() {
            return None;
        }
        let mut top = lanes_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = track.height.max(36.0);
            if pointer.y >= top && pointer.y < top + height {
                for clip in &track.clips {
                    let x0 = self.sample_x(clip.start);
                    let x1 = self.sample_x(clip.end());
                    if pointer.x >= x0.min(x1) && pointer.x <= x0.max(x1) {
                        return Some((track.id, clip.id));
                    }
                }
            }
            top += height;
        }
        None
    }

    fn hit_test_midi_clip(&self, pointer: Pos2, lanes_rect: Rect) -> Option<(TrackId, ClipId)> {
        if pointer.x < lanes_rect.left() || pointer.y < lanes_rect.top() {
            return None;
        }
        let mut top = lanes_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = track.height.max(36.0);
            if pointer.y >= top && pointer.y < top + height {
                for clip in &track.midi_clips {
                    let x0 = self.sample_x(clip.start);
                    let x1 = self.sample_x(clip.end());
                    if pointer.x >= x0.min(x1) && pointer.x <= x0.max(x1) {
                        return Some((track.id, clip.id));
                    }
                }
            }
            top += height;
        }
        None
    }

    fn hit_test_clip_edge(
        &self,
        pointer: Pos2,
        _lanes_rect: Rect,
        track_id: TrackId,
        clip_id: ClipId,
    ) -> Option<(DragKind, f32)> {
        let track = self.project.track(track_id)?;
        let clip = track.clip(clip_id)?;
        let x0 = self.sample_x(clip.start);
        let x1 = self.sample_x(clip.end());
        let left = x0.min(x1);
        let right = x0.max(x1);
        if (pointer.x - left).abs() <= CLIP_EDGE_GRAB {
            Some((DragKind::TrimStart, left))
        } else if (pointer.x - right).abs() <= CLIP_EDGE_GRAB {
            Some((DragKind::TrimEnd, right))
        } else {
            Some((DragKind::Move, pointer.x))
        }
    }

    fn sample_x(&self, sample: i64) -> f32 {
        let seconds = sample as f64 / self.project.sample_rate.max(1) as f64;
        self.state.last_lane_left
            + ((seconds - self.state.scroll_seconds) * self.state.pixels_per_second as f64) as f32
    }

    fn paint_ruler(
        &self,
        painter: &egui::Painter,
        ruler_rect: Rect,
        lanes_rect: Rect,
        sample_rate: u32,
        time_to_x: &impl Fn(f64) -> f32,
        visible_seconds: f64,
    ) {
        let intervals = [
            0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0,
            60.0, 120.0, 300.0, 600.0,
        ];
        let min_label_px = 70.0;
        let interval = intervals
            .iter()
            .copied()
            .find(|i| *i * self.state.pixels_per_second as f64 >= min_label_px)
            .unwrap_or(600.0);

        let start = (self.state.scroll_seconds / interval).floor() * interval;
        let end = self.state.scroll_seconds + visible_seconds + interval;
        let mut t = start;
        while t <= end {
            let x = time_to_x(t);
            if x >= lanes_rect.left() - 1.0 && x <= lanes_rect.right() + 1.0 {
                painter.line_segment(
                    [
                        pos2(x, ruler_rect.bottom() - 8.0),
                        pos2(x, ruler_rect.bottom()),
                    ],
                    Stroke::new(1.0, GRID),
                );
                painter.text(
                    pos2(x + 4.0, ruler_rect.top() + 4.0),
                    Align2::LEFT_TOP,
                    format_ruler((t * sample_rate as f64) as i64, sample_rate, interval < 1.0),
                    FontId::monospace(10.0),
                    TEXT_DIM,
                );
                // Faint grid line through the lanes.
                painter.line_segment(
                    [pos2(x, lanes_rect.top()), pos2(x, lanes_rect.bottom())],
                    Stroke::new(1.0, GRID_FAINT),
                );
            }
            t += interval;
        }

        // Hover time indicator.
        if let Some(pointer) = painter.ctx().pointer_hover_pos() {
            if pointer.x > lanes_rect.left()
                && pointer.y >= ruler_rect.top()
                && pointer.y < ruler_rect.bottom()
            {
                let hover_seconds = self.state.scroll_seconds
                    + ((pointer.x - lanes_rect.left()) / self.state.pixels_per_second.max(1.0))
                        as f64;
                painter.text(
                    pos2(ruler_rect.right() - 8.0, ruler_rect.top() + 4.0),
                    Align2::RIGHT_TOP,
                    format_timecode((hover_seconds * sample_rate as f64) as i64, sample_rate),
                    FontId::monospace(11.0),
                    ACCENT,
                );
            }
        }
    }

    fn paint_track(
        &self,
        painter: &egui::Painter,
        body_rect: Rect,
        lanes_rect: Rect,
        header_rect: Rect,
        lane_rect: Rect,
        track: &klyntone_core::Track,
        index: usize,
        _sample_to_x: impl Fn(i64) -> f32,
        _x_to_time: &impl Fn(f32) -> f64,
        _sample_rate: u32,
    ) {
        let lane_color = if index.is_multiple_of(2) {
            BG_TRACK
        } else {
            BG_TRACK_ALT
        };
        let clipped_header = header_rect.intersect(body_rect);
        let clipped_lane = lane_rect.intersect(lanes_rect);
        if clipped_header.is_positive() {
            let accent = Color32::from_rgb(track.color[0], track.color[1], track.color[2]);
            let header_top = BG_RAISED.lerp_to_gamma(accent, 0.20);
            let header_bottom = BG_DARKEST.lerp_to_gamma(accent, 0.05);
            paint_vertical_gradient(painter, clipped_header, header_top, header_bottom);
            painter.line_segment(
                [clipped_header.left_top(), clipped_header.right_top()],
                Stroke::new(1.0, Color32::from_white_alpha(10)),
            );
            painter.line_segment(
                [clipped_header.left_bottom(), clipped_header.right_bottom()],
                Stroke::new(1.0, GRID_FAINT),
            );
            let accent_bar = Rect::from_min_max(
                pos2(clipped_header.left(), clipped_header.top()),
                pos2(clipped_header.left() + 5.0, clipped_header.bottom()),
            );
            paint_vertical_gradient(painter, accent_bar, accent, accent.gamma_multiply(0.42));
            let name_clip = Rect::from_min_max(
                pos2(clipped_header.left() + 8.0, clipped_header.top()),
                pos2(clipped_header.right() - 10.0, clipped_header.bottom()),
            );
            let name_font = FontId::proportional(16.0);
            let name = ellipsize(
                painter,
                &track.name,
                name_font.clone(),
                (name_clip.width() - 2.0).max(10.0),
            );
            painter.with_clip_rect(name_clip).text(
                pos2(clipped_header.left() + 11.0, clipped_header.top() + 4.0),
                Align2::LEFT_TOP,
                name,
                name_font,
                TEXT,
            );
            let meta_clip = Rect::from_min_max(
                pos2(clipped_header.left() + 8.0, clipped_header.top() + 24.0),
                pos2(clipped_header.right() - 98.0, clipped_header.bottom()),
            );
            let meta_font = FontId::proportional(13.0);
            let meta = ellipsize(
                painter,
                &format!("{}  ·  {:.1} dB", track.kind.label(), track.gain_db),
                meta_font.clone(),
                (meta_clip.width() - 2.0).max(10.0),
            );
            painter.with_clip_rect(meta_clip).text(
                pos2(clipped_header.left() + 11.0, clipped_header.top() + 26.0),
                Align2::LEFT_TOP,
                meta,
                meta_font,
                TEXT_DIM,
            );
            self.paint_header_badges(painter, clipped_header, track);
            // Pan knob icon from Inkscape plus a compact position slider.
            let pan_y = clipped_header.bottom() - 14.0;
            let pan_icon = if track.pan < -0.01 {
                &self.icons.pan_left
            } else if track.pan > 0.01 {
                &self.icons.pan_right
            } else {
                &self.icons.pan_center
            };
            paint_icon(
                painter,
                pan_icon,
                Rect::from_center_size(pos2(clipped_header.left() + 20.0, pan_y), vec2(16.0, 16.0)),
                TEXT_DIM,
            );
            let pan_left = clipped_header.left() + 36.0;
            let pan_right = clipped_header.right() - 12.0;
            if pan_right > pan_left {
                painter.line_segment(
                    [pos2(pan_left, pan_y), pos2(pan_right, pan_y)],
                    Stroke::new(1.0, GRID_FAINT),
                );
                let pan_x =
                    pan_left + (pan_right - pan_left) * (track.pan.clamp(-1.0, 1.0) + 1.0) * 0.5;
                painter.circle_filled(pos2(pan_x, pan_y), 2.8, TEXT_DIM);
            }
        }
        if clipped_lane.is_positive() {
            painter.rect_filled(clipped_lane, CornerRadius::ZERO, lane_color);
            painter.line_segment(
                [
                    pos2(clipped_lane.left(), clipped_lane.bottom()),
                    pos2(clipped_lane.right(), clipped_lane.bottom()),
                ],
                Stroke::new(1.0, GRID_FAINT),
            );
            // Center line for empty tracks.
            painter.line_segment(
                [
                    pos2(clipped_lane.left(), clipped_lane.center().y),
                    pos2(clipped_lane.right(), clipped_lane.center().y),
                ],
                Stroke::new(1.0, GRID_FAINT.gamma_multiply(0.5)),
            );
        }
    }

    fn paint_header_badges(
        &self,
        painter: &egui::Painter,
        header_rect: Rect,
        track: &klyntone_core::Track,
    ) {
        let colors = [
            Color32::from_rgb(210, 120, 80),
            Color32::from_rgb(220, 190, 90),
            Color32::from_rgb(220, 80, 80),
        ];
        let icons = [&self.icons.mute, &self.icons.solo, &self.icons.arm];
        let active = [track.muted, track.solo, track.armed];
        for (index, (icon, is_active)) in icons.iter().zip(active.iter()).enumerate() {
            let (_, rect) = header_badge_rect(header_rect, index);
            painter.rect_filled(
                rect,
                CornerRadius::same(3),
                if *is_active {
                    colors[index].gamma_multiply(0.9)
                } else {
                    BG_DARKEST
                },
            );
            paint_icon(
                painter,
                icon,
                Rect::from_center_size(rect.center(), vec2(20.0, 20.0)),
                if *is_active { Color32::BLACK } else { TEXT_DIM },
            );
        }
    }

    fn paint_midi_clip(
        &self,
        painter: &egui::Painter,
        track_id: TrackId,
        clip: &MidiClip,
        lane_rect: Rect,
        sample_to_x: &impl Fn(i64) -> f32,
        sample_rate: u32,
    ) {
        let x0 = sample_to_x(clip.start);
        let x1 = sample_to_x(clip.end());
        let clip_rect = Rect::from_min_max(
            pos2(x0.min(x1), lane_rect.top() + 3.0),
            pos2(x0.max(x1), lane_rect.bottom() - 3.0),
        )
        .intersect(lane_rect);
        if !clip_rect.is_positive() {
            return;
        }
        let selected = self.state.selected_midi == Some((track_id, clip.id));
        let base = [196, 150, 76];
        painter.rect_filled(clip_rect, CornerRadius::same(4), shade(base, 0.45));
        painter.rect_stroke(
            clip_rect,
            CornerRadius::same(4),
            Stroke::new(
                if selected { 1.5 } else { 1.0 },
                if selected { ACCENT_WARM } else { GRID },
            ),
            StrokeKind::Inside,
        );
        let strip = Rect::from_min_max(
            clip_rect.min,
            pos2(clip_rect.right(), clip_rect.top() + 16.0),
        );
        painter.rect_filled(
            strip,
            CornerRadius {
                nw: 4,
                ne: 4,
                sw: 0,
                se: 0,
            },
            shade(base, 0.82),
        );
        painter.text(
            pos2(clip_rect.left() + 5.0, clip_rect.top() + 3.0),
            Align2::LEFT_TOP,
            &clip.name,
            FontId::proportional(10.5),
            Color32::from_rgb(245, 236, 210),
        );

        let inner = Rect::from_min_max(pos2(clip_rect.left(), strip.bottom()), clip_rect.max);
        if inner.height() <= 2.0 {
            return;
        }
        let samples_per_beat = self.project.tempo.samples_per_beat(sample_rate);
        for note in &clip.notes {
            let note_start = clip.start + (note.start_beats * samples_per_beat) as i64;
            let note_end = note_start + (note.duration_beats * samples_per_beat) as i64;
            let nx0 = sample_to_x(note_start).clamp(inner.left(), inner.right());
            let nx1 = sample_to_x(note_end).clamp(inner.left(), inner.right());
            if nx1 <= nx0 {
                continue;
            }
            let pitch = note.pitch.clamp(24, 96) as f32;
            let y = inner.bottom() - ((pitch - 24.0) / 72.0) * (inner.height() - 2.0) - 1.0;
            painter.rect_filled(
                Rect::from_min_max(pos2(nx0, y), pos2(nx1, (y + 2.0).min(inner.bottom()))),
                CornerRadius::ZERO,
                Color32::from_white_alpha(150),
            );
        }
    }

    fn paint_clip(
        &self,
        painter: &egui::Painter,
        track_id: TrackId,
        track_color: [u8; 3],
        clip: &Clip,
        lane_rect: Rect,
        sample_to_x: &impl Fn(i64) -> f32,
        sample_rate: u32,
        is_video: bool,
    ) {
        let (start, offset, duration) = self.preview_values(track_id, clip);
        let x0 = sample_to_x(start);
        let x1 = sample_to_x(start + duration);
        let clip_rect = Rect::from_min_max(
            pos2(x0.min(x1), lane_rect.top() + 3.0),
            pos2(x0.max(x1), lane_rect.bottom() - 3.0),
        )
        .intersect(lane_rect);
        if !clip_rect.is_positive() {
            return;
        }

        let base = clip.color.unwrap_or(track_color);
        let fill = shade(base, 0.62);
        let selected = self.state.selected_clip == Some((track_id, clip.id));
        painter.rect_filled(clip_rect, CornerRadius::same(4), fill);
        painter.rect_stroke(
            clip_rect,
            CornerRadius::same(4),
            Stroke::new(
                if selected { 1.5 } else { 1.0 },
                if selected { ACCENT } else { GRID },
            ),
            StrokeKind::Inside,
        );

        // Header strip inside the clip.
        let strip = Rect::from_min_max(
            clip_rect.min,
            pos2(clip_rect.right(), clip_rect.top() + 16.0),
        );
        painter.rect_filled(
            strip,
            CornerRadius {
                nw: 4,
                ne: 4,
                sw: 0,
                se: 0,
            },
            shade(base, 0.92),
        );
        painter.text(
            pos2(clip_rect.left() + 5.0, clip_rect.top() + 3.0),
            Align2::LEFT_TOP,
            &clip.name,
            FontId::proportional(10.5),
            Color32::from_rgb(240, 245, 252),
        );

        if is_video {
            self.paint_filmstrip(painter, clip_rect, strip.bottom(), clip.asset_id);
        } else if let Some(peaks) = self.waveforms.get(&clip.asset_id) {
            self.paint_waveform(
                painter,
                clip_rect,
                strip.bottom(),
                peaks,
                offset,
                duration,
                sample_rate,
            );
        } else {
            painter.line_segment(
                [
                    pos2(clip_rect.left() + 2.0, clip_rect.center().y),
                    pos2(clip_rect.right() - 2.0, clip_rect.center().y),
                ],
                Stroke::new(1.0, Color32::from_black_alpha(90)),
            );
        }

        // Fades.
        if clip.fade_in > 0 {
            let x = sample_to_x(start + clip.fade_in).clamp(clip_rect.left(), clip_rect.right());
            painter.line_segment(
                [
                    pos2(clip_rect.left(), clip_rect.bottom()),
                    pos2(x, clip_rect.top() + 16.0),
                ],
                Stroke::new(1.0, Color32::from_white_alpha(80)),
            );
        }
        if clip.fade_out > 0 {
            let x = sample_to_x(start + duration - clip.fade_out)
                .clamp(clip_rect.left(), clip_rect.right());
            painter.line_segment(
                [
                    pos2(x, clip_rect.top() + 16.0),
                    pos2(clip_rect.right(), clip_rect.bottom()),
                ],
                Stroke::new(1.0, Color32::from_white_alpha(80)),
            );
        }
    }

    fn paint_filmstrip(
        &self,
        painter: &egui::Painter,
        clip_rect: Rect,
        top: f32,
        asset_id: AssetId,
    ) {
        let area = Rect::from_min_max(pos2(clip_rect.left(), top), clip_rect.max);
        if !area.is_positive() {
            return;
        }
        if let Some(thumbnails) = self.video_thumbnails.get(&asset_id) {
            if !thumbnails.is_empty() {
                let tile_width = area.width() / thumbnails.len() as f32;
                for (index, texture) in thumbnails.iter().enumerate() {
                    let tile = Rect::from_min_max(
                        pos2(area.left() + index as f32 * tile_width, area.top()),
                        pos2(area.left() + (index + 1) as f32 * tile_width, area.bottom()),
                    );
                    painter.image(
                        texture.id(),
                        tile,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                painter.rect_filled(area, CornerRadius::ZERO, Color32::from_black_alpha(20));
                return;
            }
        }
        // Placeholder filmstrip for a video clip without thumbnails.
        let sprocket_color = Color32::from_black_alpha(80);
        let mut x = area.left() + 8.0;
        while x < area.right() {
            painter.line_segment(
                [pos2(x, area.top()), pos2(x, area.bottom())],
                Stroke::new(1.0, sprocket_color),
            );
            x += 24.0;
        }
        painter.text(
            area.center(),
            Align2::CENTER_CENTER,
            "VIDEO",
            FontId::proportional(11.0),
            Color32::from_white_alpha(120),
        );
    }

    fn paint_waveform(
        &self,
        painter: &egui::Painter,
        clip_rect: Rect,
        top: f32,
        peaks: &PeakPyramid,
        offset: i64,
        duration: i64,
        sample_rate: u32,
    ) {
        if peaks.levels.is_empty() {
            return;
        }
        let samples_per_pixel = sample_rate as f32 / self.state.pixels_per_second.max(1.0);
        let level = peaks
            .levels
            .iter()
            .min_by(|a, b| {
                let da = (a.samples_per_bucket as f32 - samples_per_pixel).abs();
                let db = (b.samples_per_bucket as f32 - samples_per_pixel).abs();
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap();
        if level.peaks.is_empty() {
            return;
        }
        let bucket = level.samples_per_bucket.max(1) as i64;
        let center_y = (top + clip_rect.bottom()) * 0.5;
        let half_height = ((clip_rect.bottom() - top) * 0.5 - 2.0).max(1.0);
        let pixels = clip_rect.width().max(1.0) as usize;
        for px in 0..pixels {
            let x = clip_rect.left() + px as f32;
            if x > clip_rect.right() {
                break;
            }
            let source_sample = offset
                + ((x - clip_rect.left()) / self.state.pixels_per_second.max(1.0)
                    * sample_rate as f32) as i64;
            if source_sample < offset || source_sample > offset + duration {
                continue;
            }
            let index = (source_sample / bucket).max(0) as usize;
            if index >= level.peaks.len() {
                continue;
            }
            let (min, max) = level.peaks[index];
            let y0 = center_y - max.clamp(-1.0, 1.0) * half_height;
            let y1 = center_y - min.clamp(-1.0, 1.0) * half_height;
            painter.line_segment(
                [pos2(x, y0), pos2(x, y1.max(y0 + 1.0))],
                Stroke::new(1.0, Color32::from_rgb(15, 20, 26)),
            );
        }
    }

    fn preview_values(&self, track_id: TrackId, clip: &Clip) -> (i64, i64, i64) {
        if let Some(drag) = self.state.drag {
            if drag.track == track_id && drag.clip == clip.id {
                return (
                    drag.preview_start,
                    drag.preview_offset,
                    drag.preview_duration,
                );
            }
        }
        (clip.start, clip.offset, clip.duration)
    }
}

fn ellipsize(painter: &egui::Painter, text: &str, font: FontId, max_width: f32) -> String {
    if painter
        .layout_no_wrap(text.to_owned(), font.clone(), TEXT)
        .size()
        .x
        <= max_width
    {
        return text.to_owned();
    }
    let mut result = String::new();
    for character in text.chars() {
        let mut candidate = result.clone();
        candidate.push(character);
        candidate.push('…');
        if painter
            .layout_no_wrap(candidate, font.clone(), TEXT)
            .size()
            .x
            > max_width
        {
            break;
        }
        result.push(character);
    }
    result.push('…');
    result
}

fn add_track_menu_ui(ui: &mut Ui, after_selected: &mut bool) -> Option<TrackKind> {
    ui.set_min_width(220.0);
    let mut chosen = None;
    if ui.button("Pista de audio").clicked() {
        chosen = Some(TrackKind::Audio);
        ui.close();
    }
    if ui.button("Pista de instrumento").clicked() {
        chosen = Some(TrackKind::Instrument);
        ui.close();
    }
    if ui.button("Pista de video").clicked() {
        chosen = Some(TrackKind::Video);
        ui.close();
    }
    if ui.button("Pista de bus").clicked() {
        chosen = Some(TrackKind::Bus);
        ui.close();
    }
    ui.separator();
    ui.checkbox(after_selected, "Insertar después de la seleccionada");
    chosen
}

fn header_badge_rect(header_rect: Rect, index: usize) -> (HeaderBadge, Rect) {
    let badge = match index {
        0 => HeaderBadge::Mute,
        1 => HeaderBadge::Solo,
        _ => HeaderBadge::Arm,
    };
    let x = header_rect.right() - 8.0 - (2 - index) as f32 * 29.0;
    (
        badge,
        Rect::from_min_size(pos2(x - 26.0, header_rect.top() + 25.0), vec2(26.0, 24.0)),
    )
}

fn shade(color: [u8; 3], factor: f32) -> Color32 {
    Color32::from_rgb(
        (color[0] as f32 * factor) as u8,
        (color[1] as f32 * factor) as u8,
        (color[2] as f32 * factor) as u8,
    )
}

// Kept as a convenience constructor for callers that prefer it over Default.
impl TimelineState {
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_at_keeps_anchor_time_stable() {
        let mut state = TimelineState {
            pixels_per_second: 100.0,
            scroll_seconds: 5.0,
            ..Default::default()
        };
        let anchor = 8.0;
        let before = (anchor - state.scroll_seconds) * state.pixels_per_second as f64;

        state.zoom_at(2.0, anchor);

        let after = (anchor - state.scroll_seconds) * state.pixels_per_second as f64;
        assert!((state.pixels_per_second - 200.0).abs() < f32::EPSILON);
        assert!((before - after).abs() < 0.01);
    }

    #[test]
    fn zoom_at_clamps_to_supported_range() {
        let mut state = TimelineState {
            pixels_per_second: 80.0,
            ..Default::default()
        };
        state.zoom_at(1_000.0, 0.0);
        assert_eq!(state.pixels_per_second, MAX_PIXELS_PER_SECOND);
        state.zoom_at(0.000_001, 0.0);
        assert_eq!(state.pixels_per_second, MIN_PIXELS_PER_SECOND);
    }
}
