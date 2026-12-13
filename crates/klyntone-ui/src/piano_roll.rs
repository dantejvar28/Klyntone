use std::collections::HashSet;

use egui::{
    Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use klyntone_core::{ClipId, MidiNote, MidiNoteId, TrackId};
use klyntone_i18n::{TextKey, tr, tr_fmt};

use crate::theme::{font_data, palette};

const KEYBOARD_WIDTH: f32 = 56.0;
const RULER_HEIGHT: f32 = 24.0;
const EDGE_GRAB: f32 = 10.0;
const PREVIEW_VELOCITY: u8 = 100;
/// Limits of the vertical scale, in pixels per semitone. Six pixels keeps a
/// bit more than ten octaves on screen; forty pixels show about one octave.
const MIN_PIXELS_PER_SEMITONE: f32 = 6.0;
const MAX_PIXELS_PER_SEMITONE: f32 = 40.0;
const DEFAULT_PIXELS_PER_SEMITONE: f32 = 14.0;
/// Multiplier applied by the toolbar zoom buttons.
const VERTICAL_ZOOM_STEP: f32 = 1.25;
/// Shared height of every control in the piano-roll toolbar (§7.13).
const TOOLBAR_CONTROL_HEIGHT: f32 = 26.0;
/// Height of the horizontal scrollbar strip overlaid on the grid's bottom edge.
const HSCROLL_HEIGHT: f32 = 12.0;
/// Inset that keeps the scrollbar channel away from the grid edges.
const HSCROLL_INSET: f32 = 4.0;
/// Minimum thumb width so the horizontal scrollbar stays grabbable when zoomed
/// far into a long clip.
const HSCROLL_MIN_THUMB: f32 = 18.0;

/// Applies an alpha to a palette token without introducing a new hue.
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Clamps the vertical scale to the supported range, falling back to the
/// default when the value is not finite.
fn clamp_pixels_per_semitone(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(MIN_PIXELS_PER_SEMITONE, MAX_PIXELS_PER_SEMITONE)
    } else {
        DEFAULT_PIXELS_PER_SEMITONE
    }
}

/// Fractional pitch under a screen `y`, given the bottom edge of the grid and
/// the current vertical view. The inverse of [`y_for_pitch`].
fn pitch_at_y(y: f32, grid_bottom: f32, scroll_pitch: f32, pixels_per_semitone: f32) -> f32 {
    scroll_pitch + (grid_bottom - y) / pixels_per_semitone - 0.5
}

/// Horizontal line `y` of a pitch (semitone rows are centred on their key).
fn y_for_pitch(pitch: f32, grid_bottom: f32, scroll_pitch: f32, pixels_per_semitone: f32) -> f32 {
    grid_bottom - ((pitch - scroll_pitch + 0.5) * pixels_per_semitone)
}

/// Scroll value that keeps the pitch under `anchor_y` fixed after the vertical
/// scale changes from `old_pps` to `new_pps`.
fn zoom_scroll_for_anchor(
    scroll_pitch: f32,
    anchor_y: f32,
    grid_bottom: f32,
    old_pps: f32,
    new_pps: f32,
) -> f32 {
    let anchor_pitch = pitch_at_y(anchor_y, grid_bottom, scroll_pitch, old_pps);
    anchor_pitch - (grid_bottom - anchor_y) / new_pps + 0.5
}

/// Largest horizontal scroll offset for `visible_beats` inside a clip that is
/// `duration_beats` long. Zero when the whole clip fits on screen.
fn horizontal_scroll_max(duration_beats: f64, visible_beats: f64) -> f64 {
    if !duration_beats.is_finite() || !visible_beats.is_finite() {
        return 0.0;
    }
    (duration_beats - visible_beats.max(0.0)).max(0.0)
}

/// Clamps a horizontal scroll offset to the range the clip can show.
fn clamp_scroll_beat(scroll_beat: f64, duration_beats: f64, visible_beats: f64) -> f64 {
    if !scroll_beat.is_finite() {
        return 0.0;
    }
    scroll_beat.clamp(0.0, horizontal_scroll_max(duration_beats, visible_beats))
}

/// Proportional thumb width inside `channel_width`.
fn horizontal_scroll_thumb_width(
    channel_width: f32,
    duration_beats: f64,
    visible_beats: f64,
) -> f32 {
    if channel_width <= 0.0 {
        return 0.0;
    }
    if !duration_beats.is_finite() || !visible_beats.is_finite() || visible_beats <= 0.0 {
        return channel_width;
    }
    if duration_beats <= visible_beats {
        return channel_width;
    }
    let proportional = channel_width * (visible_beats / duration_beats).clamp(0.0, 1.0) as f32;
    proportional.clamp(HSCROLL_MIN_THUMB.min(channel_width), channel_width)
}

/// Screen-space geometry of the horizontal scrollbar.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HScrollbar {
    /// Full clickable channel.
    channel: Rect,
    /// Draggable thumb.
    thumb: Rect,
}

/// Screen rect of the horizontal scrollbar strip at the bottom of the grid.
fn horizontal_scrollbar_rect(grid: Rect) -> Rect {
    Rect::from_min_max(
        pos2(
            grid.left(),
            (grid.bottom() - HSCROLL_HEIGHT).max(grid.top()),
        ),
        pos2(grid.right(), grid.bottom()),
    )
}

/// Channel painted and clicked inside the scrollbar strip.
fn horizontal_scrollbar_channel(bar: Rect) -> Rect {
    Rect::from_min_max(
        pos2(bar.left() + HSCROLL_INSET, bar.top() + 1.0),
        pos2(bar.right() - HSCROLL_INSET, bar.bottom() - 1.0),
    )
}

/// Left edge of the thumb for a given horizontal scroll offset.
fn thumb_left_for_scroll(
    channel: Rect,
    duration_beats: f64,
    visible_beats: f64,
    scroll_beat: f64,
) -> f32 {
    let max_scroll = horizontal_scroll_max(duration_beats, visible_beats);
    let thumb_width = horizontal_scroll_thumb_width(channel.width(), duration_beats, visible_beats);
    let travel = (channel.width() - thumb_width).max(0.0);
    if max_scroll <= 0.0 || travel <= 0.0 {
        return channel.left();
    }
    let t = (clamp_scroll_beat(scroll_beat, duration_beats, visible_beats) / max_scroll)
        .clamp(0.0, 1.0);
    channel.left() + travel * t as f32
}

/// Horizontal scrollbar layout for the grid. Returns `None` when the whole
/// clip fits and there is nothing to scroll.
fn horizontal_scrollbar(
    channel: Rect,
    duration_beats: f64,
    visible_beats: f64,
    scroll_beat: f64,
) -> Option<HScrollbar> {
    if horizontal_scroll_max(duration_beats, visible_beats) <= 0.0
        || channel.width() <= HSCROLL_MIN_THUMB
    {
        return None;
    }
    let thumb_width = horizontal_scroll_thumb_width(channel.width(), duration_beats, visible_beats);
    let left = thumb_left_for_scroll(channel, duration_beats, visible_beats, scroll_beat);
    let thumb = Rect::from_min_max(
        pos2(left, channel.top()),
        pos2(left + thumb_width, channel.bottom()),
    );
    Some(HScrollbar { channel, thumb })
}

/// Maps a thumb left edge back to the scroll offset it represents. The inverse
/// of [`thumb_left_for_scroll`].
fn scroll_beat_from_thumb_left(
    channel: Rect,
    duration_beats: f64,
    visible_beats: f64,
    thumb_left: f32,
) -> f64 {
    let max_scroll = horizontal_scroll_max(duration_beats, visible_beats);
    let thumb_width = horizontal_scroll_thumb_width(channel.width(), duration_beats, visible_beats);
    let travel = (channel.width() - thumb_width).max(0.0);
    if max_scroll <= 0.0 || travel <= 0.0 {
        return 0.0;
    }
    let t = ((thumb_left - channel.left()) / travel).clamp(0.0, 1.0);
    t as f64 * max_scroll
}

/// Scroll offset that keeps `playhead` visible without moving the view more
/// than needed.
fn scroll_beat_following(
    scroll_beat: f64,
    playhead: f64,
    duration_beats: f64,
    visible_beats: f64,
) -> f64 {
    let scroll_beat = clamp_scroll_beat(scroll_beat, duration_beats, visible_beats);
    if !playhead.is_finite() {
        return scroll_beat;
    }
    let visible = visible_beats.max(0.0);
    if playhead < scroll_beat {
        clamp_scroll_beat(playhead, duration_beats, visible_beats)
    } else if playhead > scroll_beat + visible {
        clamp_scroll_beat(playhead - visible, duration_beats, visible_beats)
    } else {
        scroll_beat
    }
}

/// What a wheel gesture over the grid should do. Ctrl+Shift and Alt resize the
/// vertical scale; plain Ctrl keeps resizing the time scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrollIntent {
    VerticalZoom,
    HorizontalZoom,
    ScrollBeats,
    ScrollPitch,
}

fn scroll_intent(
    scroll: egui::Vec2,
    zoom_delta: f32,
    modifiers: egui::Modifiers,
) -> Option<ScrollIntent> {
    let command = modifiers.ctrl || modifiers.command;
    let zooming = (zoom_delta - 1.0).abs() > f32::EPSILON;
    // egui turns Ctrl+wheel into `zoom_delta` and Alt+wheel into vertical
    // scrolling, so both gestures need their own source of magnitude.
    let vertical_zoom = (modifiers.alt && (zooming || scroll != egui::Vec2::ZERO))
        || (command && modifiers.shift && zooming);
    if vertical_zoom {
        Some(ScrollIntent::VerticalZoom)
    } else if command && zooming {
        Some(ScrollIntent::HorizontalZoom)
    } else if scroll == egui::Vec2::ZERO {
        None
    } else if modifiers.shift || scroll.x != 0.0 {
        Some(ScrollIntent::ScrollBeats)
    } else {
        Some(ScrollIntent::ScrollPitch)
    }
}

/// A note preview event emitted while the user holds the pointer on a note or
/// on the piano keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewEvent {
    NoteOn { pitch: u8, velocity: u8 },
    NoteOff { pitch: u8 },
    AllNotesOff,
}

/// Decides the events for a new press. A stale held note is released first.
fn preview_on_press(held: Option<u8>, pitch: u8, velocity: u8) -> (Vec<PreviewEvent>, Option<u8>) {
    let mut events = Vec::new();
    if held == Some(pitch) {
        return (events, held);
    }
    if let Some(previous) = held {
        events.push(PreviewEvent::NoteOff { pitch: previous });
    }
    events.push(PreviewEvent::NoteOn { pitch, velocity });
    (events, Some(pitch))
}

/// Decides the event for a pointer release.
fn preview_on_release(held: Option<u8>) -> (Option<PreviewEvent>, Option<u8>) {
    match held {
        Some(pitch) => (Some(PreviewEvent::NoteOff { pitch }), None),
        None => (None, None),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Draw,
    Select,
    Erase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragKind {
    Move,
    Resize,
}

#[derive(Debug, Clone, Copy)]
enum Press {
    Note {
        id: MidiNoteId,
        kind: DragKind,
        pointer: egui::Pos2,
        shift: bool,
    },
    Empty {
        pointer: egui::Pos2,
        shift: bool,
    },
}

#[derive(Debug, Clone)]
struct NoteDrag {
    kind: DragKind,
    pointer_start: egui::Pos2,
    originals: Vec<MidiNote>,
}

#[derive(Debug, Clone)]
struct Marquee {
    start: egui::Pos2,
    base: HashSet<MidiNoteId>,
}

/// In-progress horizontal scrollbar thumb drag. `grab_offset` is the distance
/// between the pointer and the thumb's left edge when the drag started, so the
/// thumb does not jump under the cursor.
#[derive(Debug, Clone, Copy)]
struct ScrollbarDrag {
    grab_offset: f32,
}

pub struct PianoRoll {
    pub open: bool,
    pub title: String,
    track_id: Option<TrackId>,
    clip_id: Option<ClipId>,
    notes: Vec<MidiNote>,
    undo: Vec<Vec<MidiNote>>,
    redo: Vec<Vec<MidiNote>>,
    sample_rate: u32,
    bpm: f64,
    duration_beats: f64,
    pixels_per_beat: f32,
    pixels_per_semitone: f32,
    scroll_beat: f64,
    scroll_pitch: f32,
    scrollbar_drag: Option<ScrollbarDrag>,
    /// Playhead position inside the clip, in beats, while playback is running.
    playhead_beat: Option<f64>,
    /// Keeps the playhead visible during playback; a manual horizontal scroll
    /// turns it off.
    follow_playhead: bool,
    tool: Tool,
    selected: HashSet<MidiNoteId>,
    clipboard: Vec<MidiNote>,
    press: Option<Press>,
    drag: Option<NoteDrag>,
    marquee: Option<Marquee>,
    pending_apply: bool,
    pending_cancel: bool,
    pending_dock: bool,
    pending_fit_range: bool,
    pending_preview: Vec<PreviewEvent>,
    held_preview: Option<u8>,
    window_size: Option<egui::Vec2>,
    window_pos: Option<egui::Pos2>,
    default_duration: f64,
    snap: f64,
    status: String,
    footer_height: Option<f32>,
    /// Last measured grid height, so toolbar zoom actions can anchor on the
    /// view centre before the grid is laid out this frame.
    view_height: f32,
}

impl Default for PianoRoll {
    fn default() -> Self {
        Self {
            open: false,
            title: String::new(),
            track_id: None,
            clip_id: None,
            notes: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            sample_rate: 48_000,
            bpm: 120.0,
            duration_beats: 16.0,
            pixels_per_beat: 64.0,
            pixels_per_semitone: DEFAULT_PIXELS_PER_SEMITONE,
            scroll_beat: 0.0,
            scroll_pitch: 36.0,
            scrollbar_drag: None,
            playhead_beat: None,
            follow_playhead: true,
            tool: Tool::Draw,
            selected: HashSet::new(),
            clipboard: Vec::new(),
            press: None,
            drag: None,
            marquee: None,
            pending_apply: false,
            pending_cancel: false,
            pending_dock: false,
            pending_fit_range: false,
            pending_preview: Vec::new(),
            held_preview: None,
            window_size: None,
            window_pos: None,
            default_duration: 1.0,
            snap: 0.25,
            status: tr(TextKey::UiPianoRollStatusDefaultHint).to_string(),
            footer_height: None,
            view_height: 260.0,
        }
    }
}

impl PianoRoll {
    pub fn open(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        title: impl Into<String>,
        notes: Vec<MidiNote>,
        sample_rate: u32,
        bpm: f64,
        clip_duration_samples: i64,
    ) {
        self.open = true;
        self.title = title.into();
        self.track_id = Some(track_id);
        self.clip_id = Some(clip_id);
        self.notes = notes;
        self.undo.clear();
        self.redo.clear();
        self.clipboard.clear();
        self.sample_rate = sample_rate.max(1);
        self.bpm = bpm.max(1.0);
        let samples_per_beat = 60.0 / self.bpm * self.sample_rate as f64;
        self.duration_beats = (clip_duration_samples as f64 / samples_per_beat).max(4.0);
        self.tool = Tool::Draw;
        self.selected.clear();
        self.press = None;
        self.drag = None;
        self.marquee = None;
        self.pending_apply = false;
        self.pending_cancel = false;
        self.pending_dock = false;
        self.pending_fit_range = false;
        self.pending_preview.clear();
        self.held_preview = None;
        self.scroll_beat = 0.0;
        self.scroll_pitch = 36.0;
        self.scrollbar_drag = None;
        self.playhead_beat = None;
        self.follow_playhead = true;
        self.status = tr(TextKey::UiPianoRollStatusDefaultHint).to_string();
    }

    /// Frames the real note range on the next layout.
    ///
    /// Opt-in: the demo/auto-focus path calls this after [`Self::open`] so the
    /// first frame already shows the clip's notes instead of an empty C2 view.
    /// Regular opens keep the historical framing, so existing projects behave
    /// exactly as before.
    pub fn frame_notes_on_open(&mut self) {
        if !self.notes.is_empty() {
            self.pending_fit_range = true;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.track_id = None;
        self.clip_id = None;
        self.notes.clear();
        self.undo.clear();
        self.redo.clear();
        self.clipboard.clear();
        self.selected.clear();
        self.press = None;
        self.drag = None;
        self.marquee = None;
        self.scrollbar_drag = None;
        self.playhead_beat = None;
        self.pending_fit_range = false;
        self.pending_preview.clear();
        self.held_preview = None;
    }

    pub fn notes(&self) -> &[MidiNote] {
        &self.notes
    }

    pub fn selected_note_ids(&self) -> Vec<MidiNoteId> {
        self.selected.iter().copied().collect()
    }

    pub fn target(&self) -> Option<(TrackId, ClipId)> {
        Some((self.track_id?, self.clip_id?))
    }

    pub fn take_apply(&mut self) -> bool {
        let value = self.pending_apply;
        self.pending_apply = false;
        value
    }

    pub fn take_cancel(&mut self) -> bool {
        let value = self.pending_cancel;
        self.pending_cancel = false;
        value
    }

    pub fn take_dock_request(&mut self) -> bool {
        let value = self.pending_dock;
        self.pending_dock = false;
        value
    }

    /// Drains the note-preview events generated by the current frame.
    pub fn take_preview(&mut self) -> Vec<PreviewEvent> {
        std::mem::take(&mut self.pending_preview)
    }

    /// Queues a release for every previewed note, used when the editor closes
    /// or switches to another clip.
    pub fn queue_all_notes_off(&mut self) {
        self.held_preview = None;
        self.pending_preview.push(PreviewEvent::AllNotesOff);
    }

    /// Releases a held preview on pointer up even when the grid did not receive
    /// input this frame (for example after switching dock tabs).
    pub fn poll_pointer_release(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.pointer.any_released()) {
            let (event, held) = preview_on_release(self.held_preview);
            if let Some(event) = event {
                self.pending_preview.push(event);
            }
            self.held_preview = held;
        }
    }

    /// Restores the floating-window geometry from settings.
    pub fn set_window_geometry(&mut self, size: egui::Vec2, pos: Option<egui::Pos2>) {
        self.window_size = Some(size);
        self.window_pos = pos;
    }

    /// Latest floating-window geometry, updated while the window is visible.
    pub fn window_geometry(&self) -> Option<(egui::Vec2, Option<egui::Pos2>)> {
        self.window_size.map(|size| (size, self.window_pos))
    }

    /// Current vertical scale, in pixels per semitone.
    pub fn pixels_per_semitone(&self) -> f32 {
        self.pixels_per_semitone
    }

    /// Restores a vertical scale (clamped to the supported range). Kept for a
    /// future settings round-trip; the editor currently keeps the zoom for the
    /// whole session but does not persist it to disk.
    pub fn set_pixels_per_semitone(&mut self, value: f32) {
        self.pixels_per_semitone = clamp_pixels_per_semitone(value);
    }

    /// Playhead position inside the clip, in beats. `None` (or a position
    /// outside the clip) hides the marker and stops the auto-scroll.
    pub fn set_playhead_beat(&mut self, beat: Option<f64>) {
        self.playhead_beat =
            beat.filter(|beat| beat.is_finite() && *beat >= 0.0 && *beat <= self.duration_beats);
    }

    /// Turns the playhead auto-scroll on or off.
    pub fn set_follow_playhead(&mut self, follow: bool) {
        self.follow_playhead = follow;
    }

    /// Whether the view currently follows the playhead.
    pub fn follows_playhead(&self) -> bool {
        self.follow_playhead
    }

    /// Changes the vertical scale by `factor`, keeping the view centre fixed.
    fn zoom_vertical_centered(&mut self, factor: f32) {
        let target = clamp_pixels_per_semitone(self.pixels_per_semitone * factor);
        self.set_pixels_per_semitone_centered(target);
    }

    /// Sets the vertical scale while keeping the pitch at the view centre on
    /// screen. The grid height is the last one measured by [`Self::show_grid`].
    fn set_pixels_per_semitone_centered(&mut self, target: f32) {
        let target = clamp_pixels_per_semitone(target);
        let height = self.view_height.max(1.0);
        let old_visible = height / self.pixels_per_semitone;
        let new_visible = height / target;
        self.pixels_per_semitone = target;
        self.scroll_pitch = (self.scroll_pitch + (old_visible - new_visible) * 0.5)
            .clamp(0.0, (127.0 - new_visible).max(0.0));
        let value = format!("{target:.0}");
        self.status = tr_fmt(TextKey::UiPianoRollStatusVerticalZoom, &[("value", &value)]);
    }

    /// Frames the min/max pitch of the current notes with a small margin.
    /// Returns `false` when the clip has no notes.
    fn fit_pitch_range(&mut self, grid_height: f32) -> bool {
        let Some(min) = self.notes.iter().map(|note| note.pitch).min() else {
            return false;
        };
        let max = self
            .notes
            .iter()
            .map(|note| note.pitch)
            .max()
            .unwrap_or(min);
        let margin = 2.0;
        let span = (max - min + 1) as f32 + margin * 2.0;
        let height = grid_height.max(1.0);
        let target = clamp_pixels_per_semitone(height / span.max(1.0));
        let new_visible = height / target;
        let center = (min as f32 + max as f32) * 0.5;
        self.pixels_per_semitone = target;
        self.scroll_pitch = (center - new_visible * 0.5).clamp(0.0, (127.0 - new_visible).max(0.0));
        let min_str = min.to_string();
        let max_str = max.to_string();
        let value_str = format!("{target:.0}");
        self.status = tr_fmt(
            TextKey::UiPianoRollStatusRangeFitted,
            &[("min", &min_str), ("max", &max_str), ("value", &value_str)],
        );
        true
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        self.show_window(ctx);
    }

    /// Floating window wrapper. The docked editor uses [`Self::show_contents`].
    pub fn show_window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        let title = self.title();
        let size = self.window_size.unwrap_or(vec2(980.0, 620.0));
        let mut window = egui::Window::new(title)
            .open(&mut open)
            .default_size(size)
            .min_size(vec2(700.0, 420.0))
            .max_size(vec2(1600.0, 1200.0))
            .resizable(true);
        if let Some(position) = self.window_pos {
            window = window.default_pos(position);
        }
        let response = window.show(ctx, |ui| {
            self.show_contents(ui, false);
        });
        if let Some(response) = response {
            self.window_size = Some(response.response.rect.size());
            self.window_pos = Some(response.response.rect.min);
        }
        if !open {
            self.pending_cancel = true;
        }
    }

    /// Renders the editor inside an existing dock panel.
    pub fn show_docked(&mut self, ui: &mut Ui) {
        if !self.open {
            return;
        }
        // A resizable panel takes its content's minimum rect as its new height.
        // Fill the height available at entry (derived from the panel) so the
        // height the user resized to is kept, while the grid height never feeds
        // the content size back into the panel.
        ui.expand_to_include_rect(ui.max_rect());
        self.show_contents(ui, true);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn title(&self) -> String {
        if self.title.is_empty() {
            tr(TextKey::UiPianoRollTitle).to_string()
        } else {
            tr_fmt(TextKey::UiPianoRollTitleClip, &[("title", &self.title)])
        }
    }

    fn show_contents(&mut self, ui: &mut Ui, docked: bool) {
        self.show_toolbar(ui, docked);
        ui.separator();
        self.show_grid(ui, docked);
        let footer_top = ui.cursor().top();
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.status).small().color(palette::N7));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let notes_str = self.notes.len().to_string();
                let bpm_str = self.bpm.to_string();
                let beats_str = format!("{:.2}", self.duration_beats);
                ui.label(
                    RichText::new(tr_fmt(
                        TextKey::UiPianoRollFooterStats,
                        &[
                            ("notes", &notes_str),
                            ("bpm", &bpm_str),
                            ("beats", &beats_str),
                        ],
                    ))
                    .small()
                    .color(palette::N7),
                );
            });
        });
        // The actual footer depends on the active theme, so measure it instead
        // of assuming a fixed height when sizing the grid next frame.
        self.footer_height = Some(ui.cursor().top() - footer_top);
    }

    fn show_toolbar(&mut self, ui: &mut Ui, docked: bool) {
        ui.horizontal_wrapped(|ui| {
            // One control height for the whole toolbar: the wrapped second row
            // mixed buttons with labels, the zoom stepper and the checkbox, and
            // they did not line up at the same height (§7.13).
            ui.spacing_mut().button_padding = vec2(8.0, 3.0);
            ui.spacing_mut().interact_size.y = TOOLBAR_CONTROL_HEIGHT;
            ui.label(tr(TextKey::UiPianoRollLabelTool));
            if ui
                .selectable_label(self.tool == Tool::Draw, tr(TextKey::UiPianoRollToolDraw))
                .on_hover_text("Shift+D")
                .clicked()
            {
                self.tool = Tool::Draw;
            }
            if ui
                .selectable_label(
                    self.tool == Tool::Select,
                    tr(TextKey::UiPianoRollToolSelect),
                )
                .on_hover_text("Shift+S")
                .clicked()
            {
                self.tool = Tool::Select;
            }
            if ui
                .selectable_label(self.tool == Tool::Erase, tr(TextKey::UiPianoRollToolErase))
                .on_hover_text("Shift+E")
                .clicked()
            {
                self.tool = Tool::Erase;
            }
            ui.separator();
            if ui
                .add_enabled(
                    !self.undo.is_empty(),
                    egui::Button::new(tr(TextKey::UiPianoRollBtnUndo)),
                )
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(
                    !self.redo.is_empty(),
                    egui::Button::new(tr(TextKey::UiPianoRollBtnRedo)),
                )
                .clicked()
            {
                self.redo();
            }
            if !docked && ui.button(tr(TextKey::UiPianoRollBtnDockBottom)).clicked() {
                self.pending_dock = true;
            }
            ui.separator();
            ui.label(tr(TextKey::UiPianoRollLabelDuration));
            ui.add(
                egui::DragValue::new(&mut self.default_duration)
                    .speed(0.05)
                    .range(0.25..=16.0)
                    .suffix(tr(TextKey::UiPianoRollBeatsSuffix)),
            );
            ui.label(tr(TextKey::UiPianoRollLabelSnap));
            egui::ComboBox::from_id_salt("piano_snap")
                .selected_text(format!("1/{}", (4.0 / self.snap).round() as i32))
                .show_ui(ui, |ui| {
                    for snap in [1.0, 0.5, 0.25, 0.125] {
                        ui.selectable_value(
                            &mut self.snap,
                            snap,
                            format!("1/{}", (4.0 / snap).round() as i32),
                        );
                    }
                });
            if ui.button(tr(TextKey::UiPianoRollBtnDuplicate)).clicked() {
                self.duplicate_selected();
            }
            if ui.button(tr(TextKey::UiPianoRollBtnDelete)).clicked() {
                self.delete_selected();
            }
            if ui
                .button(tr(TextKey::UiPianoRollBtnQuantize))
                .on_hover_text(tr(TextKey::UiPianoRollQuantizeTooltip))
                .clicked()
            {
                self.quantize_selected();
            }
            ui.separator();
            ui.label(tr(TextKey::UiPianoRollLabelVerticalZoom));
            if ui
                .add_enabled(
                    self.pixels_per_semitone > MIN_PIXELS_PER_SEMITONE + 0.05,
                    egui::Button::new("−"),
                )
                .on_hover_text(tr(TextKey::UiPianoRollZoomOutTooltip))
                .clicked()
            {
                self.zoom_vertical_centered(1.0 / VERTICAL_ZOOM_STEP);
            }
            let pps_str = format!("{:.0}", self.pixels_per_semitone);
            ui.label(
                RichText::new(tr_fmt(
                    TextKey::UiPianoRollPxPerSemitone,
                    &[("value", &pps_str)],
                ))
                .small()
                .color(palette::N7),
            );
            if ui
                .add_enabled(
                    self.pixels_per_semitone < MAX_PIXELS_PER_SEMITONE - 0.05,
                    egui::Button::new("+"),
                )
                .on_hover_text(tr(TextKey::UiPianoRollZoomInTooltip))
                .clicked()
            {
                self.zoom_vertical_centered(VERTICAL_ZOOM_STEP);
            }
            if ui
                .button(tr(TextKey::UiPianoRollBtnFitRange))
                .on_hover_text(tr(TextKey::UiPianoRollFitRangeTooltip))
                .clicked()
            {
                self.pending_fit_range = true;
            }
            let default_pps_str = format!("{DEFAULT_PIXELS_PER_SEMITONE:.0}");
            if ui
                .add_enabled(
                    (self.pixels_per_semitone - DEFAULT_PIXELS_PER_SEMITONE).abs() > 0.05,
                    egui::Button::new("↺"),
                )
                .on_hover_text(tr_fmt(
                    TextKey::UiPianoRollResetZoomTooltip,
                    &[("value", &default_pps_str)],
                ))
                .clicked()
            {
                self.set_pixels_per_semitone_centered(DEFAULT_PIXELS_PER_SEMITONE);
            }
            ui.separator();
            ui.checkbox(&mut self.follow_playhead, tr(TextKey::UiPianoRollChkFollow))
                .on_hover_text(tr(TextKey::UiPianoRollFollowTooltip));
        });
    }

    fn quantize_selected(&mut self) {
        let grid = self.snap.max(0.01);
        let all = self.selected.is_empty();
        self.push_undo();
        let mut changed = 0usize;
        for note in &mut self.notes {
            if !all && !self.selected.contains(&note.id) {
                continue;
            }
            note.start_beats = ((note.start_beats / grid).round() * grid).max(0.0);
            note.duration_beats = (note.duration_beats / grid).round().max(1.0) * grid;
            changed += 1;
        }
        if changed == 0 {
            self.undo.pop();
            self.status = tr(TextKey::UiPianoRollStatusNoNotesQuantize).to_string();
        } else {
            self.pending_apply = true;
            let count_str = changed.to_string();
            let grid_str = grid.to_string();
            self.status = tr_fmt(
                TextKey::UiPianoRollStatusQuantized,
                &[("count", &count_str), ("grid", &grid_str)],
            );
        }
    }

    fn show_grid(&mut self, ui: &mut Ui, docked: bool) {
        let footer = self
            .footer_height
            .unwrap_or_else(|| initial_footer_height(ui));
        let height = grid_height(ui.available_height(), docked, footer);
        let (response, painter) =
            ui.allocate_painter(vec2(ui.available_width(), height), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, CornerRadius::same(4), palette::N0);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, with_alpha(palette::N5, 170)),
            StrokeKind::Inside,
        );
        let keyboard = Rect::from_min_max(
            pos2(rect.left(), rect.top() + RULER_HEIGHT),
            pos2(rect.left() + KEYBOARD_WIDTH, rect.bottom()),
        );
        let ruler = Rect::from_min_max(
            pos2(keyboard.right(), rect.top()),
            pos2(rect.right(), rect.top() + RULER_HEIGHT),
        );
        let grid = Rect::from_min_max(pos2(keyboard.right(), ruler.bottom()), rect.max);
        if grid.width() < 30.0 || grid.height() < 30.0 {
            return;
        }
        self.view_height = grid.height();

        if self.pending_fit_range {
            self.pending_fit_range = false;
            if !self.fit_pitch_range(grid.height()) {
                self.status = tr(TextKey::UiPianoRollStatusNoNotesFit).to_string();
            }
        }

        let ppb = self.pixels_per_beat.max(4.0);
        let pps = clamp_pixels_per_semitone(self.pixels_per_semitone);
        let visible_beats = grid.width() as f64 / ppb as f64;
        let visible_semitones = grid.height() / pps;
        let bar_rect = horizontal_scrollbar_rect(grid);
        let over_bar = response.hover_pos().is_some_and(|pointer| {
            horizontal_scroll_max(self.duration_beats, visible_beats) > 0.0
                && bar_rect.contains(pointer)
        });

        if response.hovered() && !over_bar {
            let (scroll, modifiers, zoom_delta) =
                ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.zoom_delta()));
            match scroll_intent(scroll, zoom_delta, modifiers) {
                // Hovering alone must never mutate the view or request a new
                // layout pass.
                None => {}
                Some(ScrollIntent::VerticalZoom) => {
                    // Anchored on the semitone under the pointer.
                    if let Some(pointer) = response.hover_pos() {
                        let factor = if (zoom_delta - 1.0).abs() > f32::EPSILON {
                            zoom_delta
                        } else {
                            (scroll.y * 0.0025).exp()
                        };
                        let new_pps = clamp_pixels_per_semitone(pps * factor);
                        if (new_pps - pps).abs() > f32::EPSILON {
                            self.scroll_pitch = zoom_scroll_for_anchor(
                                self.scroll_pitch,
                                pointer.y,
                                grid.bottom(),
                                pps,
                                new_pps,
                            )
                            .clamp(0.0, (127.0 - grid.height() / new_pps).max(0.0));
                            self.pixels_per_semitone = new_pps;
                        }
                    }
                }
                Some(ScrollIntent::HorizontalZoom) => {
                    if let Some(pointer) = response.hover_pos() {
                        let anchor = self.scroll_beat + ((pointer.x - grid.left()) / ppb) as f64;
                        let factor = if (zoom_delta - 1.0).abs() > f32::EPSILON {
                            zoom_delta
                        } else {
                            (scroll.y * 0.0025).exp()
                        };
                        self.pixels_per_beat = (ppb * factor).clamp(16.0, 400.0);
                        let new_ppb = self.pixels_per_beat;
                        self.scroll_beat =
                            (anchor - ((pointer.x - grid.left()) / new_ppb) as f64).max(0.0);
                        self.follow_playhead = false;
                    }
                }
                Some(ScrollIntent::ScrollBeats) => {
                    let delta = if modifiers.shift { scroll.y } else { scroll.x };
                    self.scroll_beat = (self.scroll_beat - delta as f64 / ppb as f64).max(0.0);
                    self.follow_playhead = false;
                }
                Some(ScrollIntent::ScrollPitch) => {
                    self.scroll_pitch =
                        (self.scroll_pitch + scroll.y / pps).clamp(0.0, 127.0 - visible_semitones);
                }
            }
        }
        self.pixels_per_semitone = clamp_pixels_per_semitone(self.pixels_per_semitone);
        // The zoom may have changed the scale this frame, so the visible span
        // and the clamp must use the new value.
        let ppb = self.pixels_per_beat.max(4.0);
        let pps = self.pixels_per_semitone;
        let visible_beats = grid.width() as f64 / ppb as f64;
        let visible_semitones = grid.height() / pps;
        self.scroll_beat = clamp_scroll_beat(self.scroll_beat, self.duration_beats, visible_beats);
        self.scroll_pitch = self
            .scroll_pitch
            .clamp(0.0, (127.0 - visible_semitones).max(0.0));
        if let Some(beat) = self.playhead_beat {
            if self.follow_playhead && self.scrollbar_drag.is_none() {
                self.scroll_beat = scroll_beat_following(
                    self.scroll_beat,
                    beat,
                    self.duration_beats,
                    visible_beats,
                );
            }
        }
        let scrollbar = horizontal_scrollbar(
            horizontal_scrollbar_channel(bar_rect),
            self.duration_beats,
            visible_beats,
            self.scroll_beat,
        );
        let over_scrollbar =
            |pointer: egui::Pos2| -> bool { scrollbar.is_some() && bar_rect.contains(pointer) };

        let scroll_beat = self.scroll_beat;
        let scroll_pitch = self.scroll_pitch;
        let beat_to_x =
            move |beat: f64| -> f32 { grid.left() + ((beat - scroll_beat) * ppb as f64) as f32 };
        let x_to_beat = move |x: f32| -> f64 { scroll_beat + ((x - grid.left()) / ppb) as f64 };
        let pitch_to_y =
            move |pitch: f32| -> f32 { y_for_pitch(pitch, grid.bottom(), scroll_pitch, pps) };
        let y_to_pitch = move |y: f32| -> f32 { pitch_at_y(y, grid.bottom(), scroll_pitch, pps) };

        // §7.18: black-key rows get an alternating `n3` background. This pass
        // runs before the beat lines so the vertical grid stays on top.
        let first_row = self.scroll_pitch.floor() as i32;
        let last_row = (self.scroll_pitch + visible_semitones).ceil() as i32;
        for pitch in first_row..=last_row {
            if !(0..=127).contains(&pitch) || !matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10) {
                continue;
            }
            let y = pitch_to_y(pitch as f32);
            let row = Rect::from_min_max(
                pos2(grid.left(), y - pps * 0.5),
                pos2(grid.right(), y + pps * 0.5),
            )
            .intersect(grid);
            if row.is_positive() {
                painter.rect_filled(row, CornerRadius::ZERO, palette::N3);
            }
        }

        // Ruler.
        painter.rect_filled(ruler, CornerRadius::ZERO, palette::N2);
        let first_beat = self.scroll_beat.floor() as i64;
        let last_beat = (self.scroll_beat + visible_beats).ceil() as i64;
        for beat in first_beat..=last_beat {
            let x = beat_to_x(beat as f64);
            if x < grid.left() || x > grid.right() {
                continue;
            }
            let is_bar = beat % 4 == 0;
            painter.line_segment(
                [pos2(x, ruler.top()), pos2(x, ruler.bottom())],
                Stroke::new(1.0, if is_bar { palette::N7 } else { palette::N5 }),
            );
            painter.line_segment(
                [pos2(x, grid.top()), pos2(x, grid.bottom())],
                Stroke::new(
                    1.0,
                    if is_bar {
                        palette::N4
                    } else {
                        with_alpha(palette::N5, 102)
                    },
                ),
            );
            if is_bar || ppb >= 80.0 {
                painter.text(
                    pos2(x + 3.0, ruler.top() + 3.0),
                    Align2::LEFT_TOP,
                    format!("{}", beat / 4 + 1),
                    font_data(10.0),
                    palette::N7,
                );
            }
        }

        // Keyboard and horizontal pitch lines.
        let first_pitch = self.scroll_pitch.floor() as i32;
        let last_pitch = (self.scroll_pitch + visible_semitones).ceil() as i32;
        for pitch in first_pitch..=last_pitch {
            if !(0..=127).contains(&pitch) {
                continue;
            }
            let y = pitch_to_y(pitch as f32);
            if y < grid.top() - pps || y > grid.bottom() + pps {
                continue;
            }
            let is_black = matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let key_rect = Rect::from_min_max(
                pos2(keyboard.left(), y - pps * 0.5),
                pos2(keyboard.right(), y + pps * 0.5),
            );
            let (body, highlight) = if is_black {
                (palette::N2, palette::N3)
            } else {
                (palette::N8, palette::N9)
            };
            painter.rect_filled(key_rect, CornerRadius::ZERO, body);
            let top_band = Rect::from_min_max(
                key_rect.left_top(),
                pos2(
                    key_rect.right(),
                    (key_rect.top() + 2.0).min(key_rect.bottom()),
                ),
            );
            painter.rect_filled(top_band, CornerRadius::ZERO, highlight);
            painter.line_segment(
                [pos2(grid.left(), y), pos2(grid.right(), y)],
                Stroke::new(1.0, with_alpha(palette::N5, 102)),
            );
            if pitch % 12 == 0 {
                painter.text(
                    pos2(keyboard.left() + 4.0, y),
                    Align2::LEFT_CENTER,
                    format!("C{}", pitch / 12 - 1),
                    font_data((pps * 0.55).clamp(7.0, 11.0)),
                    palette::N0,
                );
            }
        }

        // Notes: `a500` at 80 %, 3px radius, 1px lighter top edge and a
        // velocity bar on the base (§7.18).
        for note in &self.notes {
            let x0 = beat_to_x(note.start_beats);
            let x1 = beat_to_x(note.end_beats());
            let y = pitch_to_y(note.pitch as f32);
            let note_rect = Rect::from_min_max(
                pos2(x0, y - pps * 0.42),
                pos2(x1.max(x0 + 3.0), y + pps * 0.42),
            )
            .intersect(grid);
            if !note_rect.is_positive() {
                continue;
            }
            let selected = self.selected.contains(&note.id);
            painter.rect_filled(
                note_rect,
                CornerRadius::same(3),
                with_alpha(palette::A500, 204),
            );
            let top_color = if selected {
                palette::A200
            } else {
                palette::A300
            };
            painter.line_segment(
                [
                    pos2(note_rect.left() + 1.0, note_rect.top() + 0.5),
                    pos2(note_rect.right() - 1.0, note_rect.top() + 0.5),
                ],
                Stroke::new(1.0, top_color),
            );
            let velocity_width =
                note_rect.width() * (note.velocity.min(127) as f32 / 127.0).clamp(0.0, 1.0);
            if velocity_width > 0.0 && note_rect.height() > 3.0 {
                let base = Rect::from_min_max(
                    pos2(note_rect.left(), note_rect.bottom() - 2.0),
                    pos2(note_rect.left() + velocity_width, note_rect.bottom()),
                );
                painter.rect_filled(base, CornerRadius::ZERO, with_alpha(palette::N0, 140));
            }
            if selected {
                painter.rect_stroke(
                    note_rect,
                    CornerRadius::same(3),
                    Stroke::new(1.0, palette::N9),
                    StrokeKind::Inside,
                );
            }
        }
        painter.line_segment(
            [
                pos2(grid.left(), grid.top()),
                pos2(grid.left(), grid.bottom()),
            ],
            Stroke::new(1.0, palette::N5),
        );

        // Playhead marker while the transport is running.
        if let Some(beat) = self.playhead_beat {
            let x = beat_to_x(beat);
            if (grid.left()..=grid.right()).contains(&x) {
                painter.line_segment(
                    [pos2(x, grid.top()), pos2(x, grid.bottom())],
                    Stroke::new(1.5, palette::REC),
                );
            }
        }

        // Hover guide on the pitch row under the pointer.
        if let Some(pointer) = response.hover_pos()
            && grid.contains(pointer)
            && !over_scrollbar(pointer)
        {
            let pitch = y_to_pitch(pointer.y).round();
            let y = pitch_to_y(pitch);
            painter.line_segment(
                [pos2(grid.left(), y), pos2(grid.right(), y)],
                Stroke::new(1.0, palette::N6),
            );
        }

        // Note preview: hold the key/note down while the pointer button is down.
        let (preview_pressed, preview_released) = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.any_released(),
            )
        });
        if preview_pressed
            && response.hovered()
            && let Some(pointer) = response.interact_pointer_pos()
            && !over_scrollbar(pointer)
        {
            let pitch = if keyboard.contains(pointer) {
                Some(y_to_pitch(pointer.y).round().clamp(0.0, 127.0) as u8)
            } else if grid.contains(pointer) {
                self.note_at(pointer, grid, ppb, pps)
                    .and_then(|id| self.notes.iter().find(|note| note.id == id))
                    .map(|note| note.pitch)
            } else {
                None
            };
            if let Some(pitch) = pitch {
                let (events, held) = preview_on_press(self.held_preview, pitch, PREVIEW_VELOCITY);
                self.pending_preview.extend(events);
                self.held_preview = held;
            }
        }
        if preview_released {
            let (event, held) = preview_on_release(self.held_preview);
            if let Some(event) = event {
                self.pending_preview.push(event);
            }
            self.held_preview = held;
        }

        // Interactions.
        if !ui.input(|input| input.pointer.any_down()) {
            self.press = None;
        }
        if response.clicked() {
            self.press = None;
            if let Some(pointer) = response.interact_pointer_pos()
                && grid.contains(pointer)
                && !over_scrollbar(pointer)
            {
                let shift = ui.input(|i| i.modifiers.shift);
                let hit = self.note_at(pointer, grid, ppb, pps);
                match (self.tool, hit) {
                    (Tool::Erase, Some(id)) => self.remove_note(id),
                    (_, Some(id)) => {
                        if shift {
                            self.toggle_selected(id);
                            let count = self.selected.len().to_string();
                            self.status = tr_fmt(
                                TextKey::UiPianoRollStatusSelectedCount,
                                &[("count", &count)],
                            );
                        } else {
                            self.selected.clear();
                            self.selected.insert(id);
                            self.status = tr(TextKey::UiPianoRollStatusNoteSelected).to_string();
                        }
                    }
                    (Tool::Draw, None) => self.add_note(pointer, grid, ppb, pps),
                    (Tool::Select, None) => {
                        if !shift {
                            self.selected.clear();
                            self.status =
                                tr(TextKey::UiPianoRollStatusSelectionCleared).to_string();
                        }
                    }
                    (Tool::Erase, None) => {}
                }
            }
        }
        if response.secondary_clicked() {
            if let Some(pointer) = response.interact_pointer_pos()
                && grid.contains(pointer)
                && !over_scrollbar(pointer)
                && let Some(note) = self.note_at(pointer, grid, ppb, pps)
            {
                self.remove_note(note);
            }
        }
        if response.hovered()
            && ui.input(|input| input.pointer.primary_pressed())
            && let Some(pointer) = response.interact_pointer_pos()
            && grid.contains(pointer)
            && !over_scrollbar(pointer)
        {
            let shift = ui.input(|i| i.modifiers.shift);
            self.press = Some(match self.note_at(pointer, grid, ppb, pps) {
                Some(id) => Press::Note {
                    id,
                    kind: if self.edge_grab_at(pointer, grid, ppb, pps) == Some(id) {
                        DragKind::Resize
                    } else {
                        DragKind::Move
                    },
                    pointer,
                    shift,
                },
                None => Press::Empty { pointer, shift },
            });
        }
        if response.drag_started()
            && let Some(press) = self.press.take()
        {
            match press {
                Press::Note {
                    id,
                    kind,
                    pointer,
                    shift,
                } => {
                    let shift = shift || ui.input(|i| i.modifiers.shift);
                    if kind == DragKind::Move && shift {
                        if !self.selected.contains(&id) {
                            self.selected.clear();
                            self.selected.insert(id);
                        }
                        self.push_undo();
                        let sources: Vec<MidiNote> = self
                            .notes
                            .iter()
                            .filter(|note| self.selected.contains(&note.id))
                            .cloned()
                            .collect();
                        let mut copies = Vec::with_capacity(sources.len());
                        for mut note in sources {
                            note.id = MidiNoteId::new();
                            copies.push(note.clone());
                            self.notes.push(note);
                        }
                        self.selected = copies.iter().map(|note| note.id).collect();
                        let count = copies.len().to_string();
                        self.status =
                            tr_fmt(TextKey::UiPianoRollStatusCopiedCount, &[("count", &count)]);
                        self.drag = Some(NoteDrag {
                            kind,
                            pointer_start: pointer,
                            originals: copies,
                        });
                    } else {
                        if !self.selected.contains(&id) {
                            self.selected.clear();
                            self.selected.insert(id);
                        }
                        self.push_undo();
                        let originals: Vec<MidiNote> = self
                            .notes
                            .iter()
                            .filter(|note| self.selected.contains(&note.id))
                            .cloned()
                            .collect();
                        self.drag = Some(NoteDrag {
                            kind,
                            pointer_start: pointer,
                            originals,
                        });
                    }
                }
                Press::Empty { pointer, shift } => {
                    if self.tool == Tool::Select {
                        self.marquee = Some(Marquee {
                            start: pointer,
                            base: if shift {
                                self.selected.clone()
                            } else {
                                HashSet::new()
                            },
                        });
                    }
                }
            }
        }
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            if let Some(drag) = self.drag.take() {
                let alt = ui.input(|i| i.modifiers.alt);
                let raw_delta = ((pointer.x - drag.pointer_start.x) / ppb) as f64;
                let delta_beats = if alt {
                    raw_delta
                } else {
                    snap_to(raw_delta, self.snap)
                };
                let delta_pitch = ((drag.pointer_start.y - pointer.y) / pps).round() as i32;
                for original in &drag.originals {
                    if let Some(note) = self.notes.iter_mut().find(|note| note.id == original.id) {
                        match drag.kind {
                            DragKind::Move => {
                                note.start_beats = (original.start_beats + delta_beats)
                                    .max(0.0)
                                    .min((self.duration_beats - note.duration_beats).max(0.0));
                                note.pitch =
                                    (original.pitch as i32 + delta_pitch).clamp(0, 127) as u8;
                            }
                            DragKind::Resize => {
                                let max = (self.duration_beats - note.start_beats).max(0.05);
                                note.duration_beats = (original.duration_beats + delta_beats)
                                    .max(self.snap)
                                    .min(max);
                            }
                        }
                    }
                }
                self.drag = Some(drag);
            }
            if self.marquee.is_some() {
                self.update_marquee(pointer, grid, ppb, pps);
            }
        }
        if response.drag_stopped() {
            if self.drag.take().is_some() {
                self.pending_apply = true;
                let count = self.selected.len().to_string();
                self.status = tr_fmt(
                    TextKey::UiPianoRollStatusModifiedCount,
                    &[("count", &count)],
                );
            }
            if self.marquee.take().is_some() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    self.update_marquee(pointer, grid, ppb, pps);
                }
                let count = self.selected.len().to_string();
                self.status = tr_fmt(
                    TextKey::UiPianoRollStatusSelectedCount,
                    &[("count", &count)],
                );
            }
            self.press = None;
        }
        if let Some(pointer) = response.hover_pos()
            && !over_scrollbar(pointer)
            && self.edge_grab_at(pointer, grid, ppb, pps).is_some()
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }

        self.handle_horizontal_scrollbar(ui, &painter, bar_rect, scrollbar, visible_beats, ppb);
        self.handle_keys(ui, response.hover_pos(), grid, ppb, pps);

        // Hover info.
        if let Some(pointer) = response.hover_pos()
            && grid.contains(pointer)
            && !over_scrollbar(pointer)
        {
            let beat = x_to_beat(pointer.x);
            let pitch = y_to_pitch(pointer.y).round() as i32;
            let beat_str = format!("{beat:.2}");
            let pitch_str = pitch.to_string();
            painter.text(
                pos2(rect.right() - 8.0, ruler.top() + 3.0),
                Align2::RIGHT_TOP,
                tr_fmt(
                    TextKey::UiPianoRollHoverInfo,
                    &[("beat", &beat_str), ("pitch", &pitch_str)],
                ),
                font_data(10.0),
                palette::N7,
            );
        }
        let _ = (ruler, keyboard);
    }

    fn handle_keys(&mut self, ui: &Ui, hover: Option<egui::Pos2>, grid: Rect, ppb: f32, pps: f32) {
        // Never take keys from a text field or another focused widget.
        if ui.ctx().egui_wants_keyboard_input() || ui.ctx().text_edit_focused() {
            return;
        }
        let (command, shift, alt) = ui.input(|i| {
            (
                i.modifiers.command || i.modifiers.ctrl,
                i.modifiers.shift,
                i.modifiers.alt,
            )
        });
        let pressed = |key: egui::Key| ui.input(|i| i.key_pressed(key));

        if pressed(egui::Key::Escape) || (command && shift && pressed(egui::Key::A)) {
            self.selected.clear();
            self.status = tr(TextKey::UiPianoRollStatusSelectionCleared).to_string();
        } else if command && pressed(egui::Key::A) {
            self.selected = self.notes.iter().map(|note| note.id).collect();
            let count = self.selected.len().to_string();
            self.status = tr_fmt(
                TextKey::UiPianoRollStatusSelectedCount,
                &[("count", &count)],
            );
        }

        if command && pressed(egui::Key::C) {
            self.copy_selected();
        }
        if command && pressed(egui::Key::X) {
            self.copy_selected();
            self.delete_selected();
        }
        if command && pressed(egui::Key::V) {
            let anchor = hover
                .filter(|pointer| grid.contains(*pointer))
                .map(|pointer| {
                    let beat = snap_to(
                        self.scroll_beat + ((pointer.x - grid.left()) / ppb) as f64,
                        self.snap,
                    )
                    .max(0.0);
                    let pitch = pitch_at_y(pointer.y, grid.bottom(), self.scroll_pitch, pps)
                        .round()
                        .clamp(0.0, 127.0) as i32;
                    (beat, pitch)
                });
            self.paste_clipboard(anchor);
        }
        if command && pressed(egui::Key::D) {
            self.duplicate_selected();
        }
        if pressed(egui::Key::Delete) {
            self.delete_selected();
        }

        if shift && !command {
            if pressed(egui::Key::D) {
                self.tool = Tool::Draw;
            }
            if pressed(egui::Key::S) {
                self.tool = Tool::Select;
            }
            if pressed(egui::Key::E) {
                self.tool = Tool::Erase;
            }
        }

        if command {
            if pressed(egui::Key::ArrowUp) {
                self.move_selection(12);
            }
            if pressed(egui::Key::ArrowDown) {
                self.move_selection(-12);
            }
        } else if shift {
            if pressed(egui::Key::ArrowLeft) {
                self.nudge_selection(-self.snap);
            }
            if pressed(egui::Key::ArrowRight) {
                self.nudge_selection(self.snap);
            }
        } else {
            if pressed(egui::Key::ArrowLeft) {
                self.scroll_beat = (self.scroll_beat - 1.0).max(0.0);
                self.follow_playhead = false;
            }
            if pressed(egui::Key::ArrowRight) {
                self.scroll_beat += 1.0;
                self.follow_playhead = false;
            }
            if pressed(egui::Key::Home) {
                self.scroll_beat = 0.0;
                self.follow_playhead = false;
            }
            if pressed(egui::Key::End) {
                let visible = grid.width() as f64 / ppb as f64;
                self.scroll_beat = horizontal_scroll_max(self.duration_beats, visible);
                self.follow_playhead = false;
            }
            if pressed(egui::Key::ArrowUp) && !alt {
                self.scroll_pitch += 1.0;
            }
            if pressed(egui::Key::ArrowDown) && !alt {
                self.scroll_pitch = (self.scroll_pitch - 1.0).max(0.0);
            }
        }
    }

    /// Horizontal scrollbar overlaid on the bottom edge of the grid. Pressing
    /// the thumb starts a drag, pressing the channel jumps one page, and the
    /// wheel scrolls the view. Any of these turns the playhead follow off.
    fn handle_horizontal_scrollbar(
        &mut self,
        ui: &Ui,
        painter: &egui::Painter,
        bar_rect: Rect,
        scrollbar: Option<HScrollbar>,
        visible_beats: f64,
        ppb: f32,
    ) {
        let Some(scrollbar) = scrollbar else {
            self.scrollbar_drag = None;
            return;
        };
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let hovered = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pointer| scrollbar.channel.contains(pointer));
        let over_bar = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pointer| bar_rect.contains(pointer));
        let (pressed, down) = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.primary_down(),
            )
        });

        if pressed
            && let Some(pointer) = pointer
            && bar_rect.contains(pointer)
        {
            if scrollbar.thumb.contains(pointer) {
                self.scrollbar_drag = Some(ScrollbarDrag {
                    grab_offset: pointer.x - scrollbar.thumb.left(),
                });
                self.follow_playhead = false;
            } else if scrollbar.channel.contains(pointer) {
                let page = visible_beats.max(1.0);
                let direction = if pointer.x < scrollbar.thumb.center().x {
                    -1.0
                } else {
                    1.0
                };
                self.scroll_beat = clamp_scroll_beat(
                    self.scroll_beat + direction * page,
                    self.duration_beats,
                    visible_beats,
                );
                self.follow_playhead = false;
            }
        }
        if let (Some(drag), Some(pointer)) = (self.scrollbar_drag, pointer) {
            if down {
                self.scroll_beat = scroll_beat_from_thumb_left(
                    scrollbar.channel,
                    self.duration_beats,
                    visible_beats,
                    pointer.x - drag.grab_offset,
                );
                self.follow_playhead = false;
            } else {
                self.scrollbar_drag = None;
            }
        }

        if over_bar {
            let scroll = ui.input(|input| input.smooth_scroll_delta);
            if scroll != egui::Vec2::ZERO {
                self.scroll_beat = clamp_scroll_beat(
                    self.scroll_beat - (scroll.x + scroll.y) as f64 / ppb as f64,
                    self.duration_beats,
                    visible_beats,
                );
                self.follow_playhead = false;
            }
        }

        let dragging = self.scrollbar_drag.is_some();
        // Repaint from the scroll offset after input so the thumb tracks the
        // pointer in the same frame.
        let channel = scrollbar.channel;
        let thumb = horizontal_scrollbar(
            channel,
            self.duration_beats,
            visible_beats,
            self.scroll_beat,
        )
        .map_or(scrollbar.thumb, |bar| bar.thumb);
        painter.rect_filled(
            channel,
            CornerRadius::same(5),
            if hovered || dragging {
                with_alpha(palette::N0, 120)
            } else {
                with_alpha(palette::N0, 70)
            },
        );
        let thumb_color = if dragging {
            palette::A500
        } else if hovered {
            palette::N7
        } else {
            palette::N7.gamma_multiply(0.6)
        };
        painter.rect_filled(thumb, CornerRadius::same(5), thumb_color);

        if hovered || dragging {
            ui.ctx().set_cursor_icon(if dragging {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        }
    }

    fn update_marquee(&mut self, pointer: egui::Pos2, grid: Rect, ppb: f32, pps: f32) {
        let Some(marquee) = self.marquee.as_ref() else {
            return;
        };
        let start = marquee.start;
        let mut selection = marquee.base.clone();
        let rect = Rect::from_two_pos(start, pointer).intersect(grid);
        for note in &self.notes {
            if self.note_rect(note, grid, ppb, pps).intersects(rect) {
                selection.insert(note.id);
            }
        }
        self.selected = selection;
    }

    fn note_rect(&self, note: &MidiNote, grid: Rect, ppb: f32, pps: f32) -> Rect {
        let x0 = grid.left() + ((note.start_beats - self.scroll_beat) * ppb as f64) as f32;
        let x1 = grid.left() + ((note.end_beats() - self.scroll_beat) * ppb as f64) as f32;
        let y = y_for_pitch(note.pitch as f32, grid.bottom(), self.scroll_pitch, pps);
        Rect::from_min_max(
            pos2(x0, y - pps * 0.45),
            pos2(x1.max(x0 + 3.0), y + pps * 0.45),
        )
    }

    fn note_at(&self, pointer: egui::Pos2, grid: Rect, ppb: f32, pps: f32) -> Option<MidiNoteId> {
        for note in self.notes.iter().rev() {
            if self.note_rect(note, grid, ppb, pps).contains(pointer) {
                return Some(note.id);
            }
        }
        None
    }

    fn edge_grab_at(
        &self,
        pointer: egui::Pos2,
        grid: Rect,
        ppb: f32,
        pps: f32,
    ) -> Option<MidiNoteId> {
        for note in self.notes.iter().rev() {
            let rect = self.note_rect(note, grid, ppb, pps);
            let grab = EDGE_GRAB.min(rect.width() * 0.5);
            if rect.contains(pointer) && (rect.right() - pointer.x).abs() <= grab {
                return Some(note.id);
            }
        }
        None
    }

    fn add_note(&mut self, pointer: egui::Pos2, grid: Rect, ppb: f32, pps: f32) {
        let beat = snap_to(
            ((pointer.x - grid.left()) / ppb) as f64 + self.scroll_beat,
            self.snap,
        )
        .max(0.0);
        if beat >= self.duration_beats {
            return;
        }
        let pitch = pitch_at_y(pointer.y, grid.bottom(), self.scroll_pitch, pps)
            .round()
            .clamp(0.0, 127.0) as u8;
        let duration = self
            .default_duration
            .clamp(self.snap, (self.duration_beats - beat).max(self.snap));
        self.push_undo();
        let note = MidiNote::new(pitch, 100, beat, duration);
        self.selected.clear();
        self.selected.insert(note.id);
        self.pending_apply = true;
        let pitch_str = pitch.to_string();
        let beat_str = format!("{beat:.2}");
        self.status = tr_fmt(
            TextKey::UiPianoRollStatusNoteAdded,
            &[("pitch", &pitch_str), ("beat", &beat_str)],
        );
        self.notes.push(note);
    }

    fn toggle_selected(&mut self, id: MidiNoteId) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
    }

    fn remove_note(&mut self, id: MidiNoteId) {
        self.push_undo();
        self.notes.retain(|note| note.id != id);
        self.selected.remove(&id);
        self.pending_apply = true;
        self.status = tr(TextKey::UiPianoRollStatusNoteDeleted).to_string();
    }

    fn copy_selected(&mut self) {
        self.clipboard = self
            .notes
            .iter()
            .filter(|note| self.selected.contains(&note.id))
            .cloned()
            .collect();
        let count = self.clipboard.len().to_string();
        self.status = tr_fmt(TextKey::UiPianoRollStatusCopiedCount, &[("count", &count)]);
    }

    fn paste_clipboard(&mut self, anchor: Option<(f64, i32)>) {
        if self.clipboard.is_empty() {
            return;
        }
        let min_start = self
            .clipboard
            .iter()
            .map(|note| note.start_beats)
            .fold(f64::INFINITY, f64::min);
        let min_pitch = self
            .clipboard
            .iter()
            .map(|note| note.pitch)
            .min()
            .unwrap_or(60) as i32;
        let selection_end = self
            .notes
            .iter()
            .filter(|note| self.selected.contains(&note.id))
            .map(MidiNote::end_beats)
            .fold(0.0, f64::max);
        let (start, pitch) = anchor.unwrap_or((selection_end, min_pitch));

        self.push_undo();
        let mut pasted = Vec::new();
        for source in self.clipboard.clone() {
            let mut note = source;
            note.id = MidiNoteId::new();
            note.start_beats = start + (note.start_beats - min_start);
            note.pitch = (pitch + note.pitch as i32 - min_pitch).clamp(0, 127) as u8;
            if note.start_beats >= self.duration_beats {
                continue;
            }
            note.duration_beats = note
                .duration_beats
                .min((self.duration_beats - note.start_beats).max(0.01));
            pasted.push(note);
        }
        if pasted.is_empty() {
            self.undo.pop();
            return;
        }
        self.selected = pasted.iter().map(|note| note.id).collect();
        let count = pasted.len();
        self.notes.extend(pasted);
        self.pending_apply = true;
        let count_str = count.to_string();
        self.status = tr_fmt(
            TextKey::UiPianoRollStatusPastedCount,
            &[("count", &count_str)],
        );
    }

    fn duplicate_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let sources: Vec<MidiNote> = self
            .notes
            .iter()
            .filter(|note| self.selected.contains(&note.id))
            .cloned()
            .collect();
        let min_start = sources
            .iter()
            .map(|note| note.start_beats)
            .fold(f64::INFINITY, f64::min);
        let max_end = sources.iter().map(MidiNote::end_beats).fold(0.0, f64::max);
        let offset = max_end - min_start;
        self.push_undo();
        let mut copies = Vec::new();
        for mut note in sources {
            note.id = MidiNoteId::new();
            note.start_beats += offset;
            if note.start_beats >= self.duration_beats {
                continue;
            }
            note.duration_beats = note
                .duration_beats
                .min((self.duration_beats - note.start_beats).max(0.01));
            copies.push(note);
        }
        if copies.is_empty() {
            self.undo.pop();
            return;
        }
        self.selected = copies.iter().map(|note| note.id).collect();
        let count = copies.len();
        self.notes.extend(copies);
        self.pending_apply = true;
        let count_str = count.to_string();
        self.status = tr_fmt(
            TextKey::UiPianoRollStatusDuplicatedCount,
            &[("count", &count_str)],
        );
    }

    fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        self.notes.retain(|note| !self.selected.contains(&note.id));
        self.selected.clear();
        self.pending_apply = true;
        self.status = tr(TextKey::UiPianoRollStatusNoteDeleted).to_string();
    }

    fn move_selection(&mut self, semitones: i32) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        for note in &mut self.notes {
            if self.selected.contains(&note.id) {
                note.pitch = (note.pitch as i32 + semitones).clamp(0, 127) as u8;
            }
        }
        self.pending_apply = true;
        let semi_str = semitones.to_string();
        self.status = tr_fmt(
            TextKey::UiPianoRollStatusMovedSemitones,
            &[("semitones", &semi_str)],
        );
    }

    fn nudge_selection(&mut self, beats: f64) {
        if self.selected.is_empty() {
            return;
        }
        let min_start = self
            .notes
            .iter()
            .filter(|note| self.selected.contains(&note.id))
            .map(|note| note.start_beats)
            .fold(f64::INFINITY, f64::min);
        let max_end = self
            .notes
            .iter()
            .filter(|note| self.selected.contains(&note.id))
            .map(MidiNote::end_beats)
            .fold(0.0, f64::max);
        let mut delta = beats;
        if min_start + delta < 0.0 {
            delta = -min_start;
        }
        if max_end + delta > self.duration_beats {
            delta = self.duration_beats - max_end;
        }
        if delta.abs() < 1e-9 {
            return;
        }
        self.push_undo();
        for note in &mut self.notes {
            if self.selected.contains(&note.id) {
                note.start_beats += delta;
            }
        }
        self.pending_apply = true;
        let beats_str = format!("{delta:.2}");
        self.status = tr_fmt(
            TextKey::UiPianoRollStatusMovedBeats,
            &[("beats", &beats_str)],
        );
    }

    fn push_undo(&mut self) {
        self.undo.push(self.notes.clone());
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.notes, previous));
            self.selected.clear();
            self.pending_apply = true;
            self.status = tr(TextKey::UiPianoRollStatusUndone).to_string();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.notes, next));
            self.selected.clear();
            self.pending_apply = true;
            self.status = tr(TextKey::UiPianoRollStatusRedone).to_string();
        }
    }
}

fn snap_to(value: f64, snap: f64) -> f64 {
    if snap <= 0.0 {
        return value;
    }
    (value / snap).round() * snap
}

fn initial_footer_height(ui: &Ui) -> f32 {
    // Conservative first-frame reserve; the measured footer replaces it next frame.
    let spacing = &ui.spacing();
    2.0 * spacing.interact_size.y + 2.0 * spacing.item_spacing.y
}

fn grid_height(available_height: f32, docked: bool, footer: f32) -> f32 {
    let available = if available_height.is_finite() {
        available_height
    } else if docked {
        320.0
    } else {
        620.0
    };
    if docked {
        // The dock panel grows to fit its content, so the grid must never ask
        // for more than the height left after the toolbar and footer.
        (available - footer).max(0.0)
    } else {
        // The floating window grows to fit its content (egui `Resize` uses
        // `max(content_size)`), so this height must not follow the screen or
        // the window itself. A stable cap prevents the hover/drag growth loop.
        (available.max(140.0) - footer).clamp(260.0, 520.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};

    const SCREEN: Vec2 = Vec2::new(1280.0, 900.0);

    fn new_roll(notes: Vec<MidiNote>) -> PianoRoll {
        let mut roll = PianoRoll::default();
        roll.open(
            TrackId::new(),
            ClipId::new(),
            "Test",
            notes,
            48_000,
            120.0,
            96_000,
        );
        roll
    }

    struct Harness {
        ctx: Context,
        roll: PianoRoll,
    }

    impl Harness {
        fn new(notes: Vec<MidiNote>) -> Self {
            Self {
                ctx: Context::default(),
                roll: new_roll(notes),
            }
        }

        fn run(&mut self, events: Vec<Event>, modifiers: Modifiers) {
            let mut all_events = vec![Event::ModifiersChanged(modifiers)];
            all_events.extend(events);
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                events: all_events,
                ..Default::default()
            };
            let roll = &mut self.roll;
            self.ctx
                .run_pass(input, |ctx| {
                    ctx.root_ui(|ui| {
                        let rect = Rect::from_min_size(Pos2::ZERO, SCREEN);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                            roll.show_grid(ui, false);
                        });
                    });
                })
                .drop_without_applying_deltas();
        }

        fn move_pointer(&mut self, pos: Pos2) {
            self.run(vec![Event::PointerMoved(pos)], Modifiers::NONE);
        }

        fn press(&mut self, pos: Pos2, modifiers: Modifiers) {
            self.run(
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                }],
                modifiers,
            );
        }

        fn release(&mut self, pos: Pos2, modifiers: Modifiers) {
            self.run(
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers,
                }],
                modifiers,
            );
        }

        fn drag(&mut self, from: Pos2, to: Pos2, modifiers: Modifiers) {
            self.move_pointer(from);
            self.press(from, modifiers);
            for step in 1..=5 {
                let t = step as f32 / 5.0;
                self.run(
                    vec![Event::PointerMoved(Pos2::new(
                        from.x + (to.x - from.x) * t,
                        from.y + (to.y - from.y) * t,
                    ))],
                    modifiers,
                );
            }
            self.release(to, modifiers);
        }

        fn key(&mut self, key: Key, modifiers: Modifiers) {
            self.run(
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
        }

        fn click(&mut self, pos: Pos2) {
            self.move_pointer(pos);
            self.press(pos, Modifiers::NONE);
            self.release(pos, Modifiers::NONE);
        }

        fn grid(&self) -> Rect {
            Rect::from_min_max(
                pos2(KEYBOARD_WIDTH, RULER_HEIGHT),
                pos2(SCREEN.x, grid_height(SCREEN.y, false, 34.0)),
            )
        }

        fn note_pos(&self, pitch: u8, beat: f64) -> Pos2 {
            let grid = self.grid();
            pos2(
                grid.left() + (beat * self.roll.pixels_per_beat as f64) as f32,
                grid.bottom()
                    - ((pitch as f32 - self.roll.scroll_pitch + 0.5)
                        * self.roll.pixels_per_semitone),
            )
        }
    }

    #[test]
    fn snap_works() {
        assert!((snap_to(1.13, 0.25) - 1.25).abs() < 1e-9);
        assert!((snap_to(1.10, 0.25) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn preview_press_emits_note_on_and_release_note_off() {
        let (events, held) = preview_on_press(None, 60, 100);
        assert_eq!(
            events,
            vec![PreviewEvent::NoteOn {
                pitch: 60,
                velocity: 100
            }]
        );
        assert_eq!(held, Some(60));

        let (event, held) = preview_on_release(held);
        assert_eq!(event, Some(PreviewEvent::NoteOff { pitch: 60 }));
        assert_eq!(held, None);

        let (event, held) = preview_on_release(held);
        assert_eq!(event, None);
        assert_eq!(held, None);
    }

    #[test]
    fn preview_press_replaces_a_stale_held_note() {
        let (events, held) = preview_on_press(Some(60), 64, 100);
        assert_eq!(
            events,
            vec![
                PreviewEvent::NoteOff { pitch: 60 },
                PreviewEvent::NoteOn {
                    pitch: 64,
                    velocity: 100
                }
            ]
        );
        assert_eq!(held, Some(64));

        let (events, held) = preview_on_press(Some(64), 64, 100);
        assert!(events.is_empty());
        assert_eq!(held, Some(64));
    }

    #[test]
    fn closing_queues_all_notes_off() {
        let mut roll = PianoRoll {
            held_preview: Some(60),
            ..PianoRoll::default()
        };
        roll.queue_all_notes_off();
        assert!(roll.held_preview.is_none());
        assert_eq!(roll.take_preview(), vec![PreviewEvent::AllNotesOff]);
    }

    #[test]
    fn hidden_editor_releases_held_preview_on_pointer_up() {
        let ctx = Context::default();
        let mut roll = PianoRoll {
            held_preview: Some(60),
            ..PianoRoll::default()
        };
        let input = RawInput {
            events: vec![Event::PointerButton {
                pos: Pos2::ZERO,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        ctx.run_pass(input, |_| {}).drop_without_applying_deltas();
        roll.poll_pointer_release(&ctx);
        assert_eq!(
            roll.take_preview(),
            vec![PreviewEvent::NoteOff { pitch: 60 }]
        );
    }

    #[test]
    fn keyboard_press_previews_until_release() {
        let mut harness = Harness::new(Vec::new());
        let keyboard = Pos2::new(KEYBOARD_WIDTH * 0.5, harness.note_pos(60, 0.0).y);
        harness.move_pointer(keyboard);
        harness.press(keyboard, Modifiers::NONE);
        assert_eq!(
            harness.roll.take_preview(),
            vec![PreviewEvent::NoteOn {
                pitch: 60,
                velocity: PREVIEW_VELOCITY
            }]
        );
        harness.release(keyboard, Modifiers::NONE);
        assert_eq!(
            harness.roll.take_preview(),
            vec![PreviewEvent::NoteOff { pitch: 60 }]
        );
    }

    #[test]
    fn note_press_previews_until_release() {
        let mut harness = Harness::new(vec![MidiNote::new(67, 100, 1.0, 1.0)]);
        let pos = harness.note_pos(67, 1.5);
        harness.move_pointer(pos);
        harness.press(pos, Modifiers::NONE);
        assert_eq!(
            harness.roll.take_preview(),
            vec![PreviewEvent::NoteOn {
                pitch: 67,
                velocity: PREVIEW_VELOCITY
            }]
        );
        harness.release(pos, Modifiers::NONE);
        assert_eq!(
            harness.roll.take_preview(),
            vec![PreviewEvent::NoteOff { pitch: 67 }]
        );
    }

    #[test]
    fn note_timing() {
        let note = MidiNote::new(60, 100, 1.0, 0.5);
        assert!((note.end_beats() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn floating_grid_height_stays_bounded() {
        let first = grid_height(620.0, false, 34.0);
        let second = grid_height(621.0, false, 34.0);
        assert!((first - second).abs() <= 1.0);
        assert_eq!(grid_height(f32::INFINITY, false, 34.0), 520.0);
        assert_eq!(grid_height(f32::INFINITY, true, 34.0), 286.0);
        assert_eq!(grid_height(20.0, true, 34.0), 0.0);
        assert!(grid_height(3000.0, false, 34.0) <= 520.0);
    }

    #[test]
    fn vertical_zoom_is_clamped_to_supported_range() {
        assert_eq!(clamp_pixels_per_semitone(0.1), MIN_PIXELS_PER_SEMITONE);
        assert_eq!(clamp_pixels_per_semitone(1_000.0), MAX_PIXELS_PER_SEMITONE);
        assert_eq!(
            clamp_pixels_per_semitone(f32::NAN),
            DEFAULT_PIXELS_PER_SEMITONE
        );
        assert!((clamp_pixels_per_semitone(20.0) - 20.0).abs() < 1e-6);

        let mut roll = new_roll(Vec::new());
        roll.set_pixels_per_semitone(0.1);
        assert_eq!(roll.pixels_per_semitone(), MIN_PIXELS_PER_SEMITONE);
        roll.set_pixels_per_semitone(10_000.0);
        assert_eq!(roll.pixels_per_semitone(), MAX_PIXELS_PER_SEMITONE);
    }

    #[test]
    fn scroll_intent_separates_vertical_and_horizontal_zoom() {
        let ctrl_shift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        };
        let wheel = Vec2::new(0.0, 24.0);

        assert_eq!(scroll_intent(Vec2::ZERO, 1.0, ctrl_shift), None);
        assert_eq!(
            scroll_intent(Vec2::ZERO, 1.1, ctrl_shift),
            Some(ScrollIntent::VerticalZoom)
        );
        assert_eq!(
            scroll_intent(Vec2::ZERO, 1.1, Modifiers::CTRL),
            Some(ScrollIntent::HorizontalZoom)
        );
        assert_eq!(
            scroll_intent(wheel, 1.0, Modifiers::ALT),
            Some(ScrollIntent::VerticalZoom)
        );
        assert_eq!(
            scroll_intent(wheel, 1.0, Modifiers::NONE),
            Some(ScrollIntent::ScrollPitch)
        );
        assert_eq!(
            scroll_intent(wheel, 1.0, Modifiers::SHIFT),
            Some(ScrollIntent::ScrollBeats)
        );
        assert_eq!(
            scroll_intent(Vec2::new(24.0, 0.0), 1.0, Modifiers::NONE),
            Some(ScrollIntent::ScrollBeats)
        );
    }

    fn scrollbar_geometry(harness: &Harness) -> Option<HScrollbar> {
        let grid = harness.grid();
        let visible = grid.width() as f64 / harness.roll.pixels_per_beat.max(4.0) as f64;
        horizontal_scrollbar(
            horizontal_scrollbar_channel(horizontal_scrollbar_rect(grid)),
            harness.roll.duration_beats,
            visible,
            harness.roll.scroll_beat,
        )
    }

    #[test]
    fn horizontal_scroll_is_clamped_to_the_clip() {
        assert!((horizontal_scroll_max(16.0, 4.0) - 12.0).abs() < 1e-9);
        assert_eq!(horizontal_scroll_max(16.0, 20.0), 0.0);
        assert_eq!(horizontal_scroll_max(f64::NAN, 4.0), 0.0);
        assert!((clamp_scroll_beat(30.0, 16.0, 4.0) - 12.0).abs() < 1e-9);
        assert_eq!(clamp_scroll_beat(-2.0, 16.0, 4.0), 0.0);
        assert_eq!(clamp_scroll_beat(f64::NAN, 16.0, 4.0), 0.0);
    }

    #[test]
    fn horizontal_thumb_is_proportional_and_hidden_when_it_fits() {
        let channel = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, 10.0));
        let quarter = horizontal_scrollbar(channel, 40.0, 10.0, 0.0).expect("scrollable");
        assert!((quarter.thumb.width() - 50.0).abs() < 1e-3);
        let half = horizontal_scrollbar(channel, 40.0, 20.0, 0.0).expect("scrollable");
        assert!((half.thumb.width() - 100.0).abs() < 1e-3);
        assert!(horizontal_scrollbar(channel, 16.0, 16.0, 0.0).is_none());
        assert!(horizontal_scrollbar(channel, 16.0, 20.0, 0.0).is_none());
        let tiny = horizontal_scroll_thumb_width(200.0, 10_000.0, 1.0);
        assert!((tiny - HSCROLL_MIN_THUMB).abs() < 1e-6);
    }

    #[test]
    fn horizontal_thumb_drag_round_trips() {
        let channel = Rect::from_min_max(Pos2::new(20.0, 0.0), Pos2::new(220.0, 10.0));
        let duration = 40.0;
        let visible = 10.0;
        let max = horizontal_scroll_max(duration, visible);
        for scroll in [0.0, 7.5, 15.0, max] {
            let bar = horizontal_scrollbar(channel, duration, visible, scroll).expect("scrollable");
            let back = scroll_beat_from_thumb_left(channel, duration, visible, bar.thumb.left());
            assert!(
                (back - scroll).abs() < 1e-6,
                "round trip failed at {scroll}: {back}"
            );
        }
        let end = horizontal_scrollbar(channel, duration, visible, max).expect("scrollable");
        assert!((end.thumb.right() - channel.right()).abs() < 1e-3);
    }

    #[test]
    fn home_and_end_jump_to_clip_edges() {
        let mut harness = Harness::new(Vec::new());
        harness.roll.duration_beats = 64.0;
        harness.roll.pixels_per_beat = 256.0;
        let visible = harness.grid().width() as f64 / 256.0;
        let max = horizontal_scroll_max(harness.roll.duration_beats, visible);
        assert!(max > 0.0, "clip should be scrollable at this zoom");

        harness.key(Key::End, Modifiers::NONE);
        assert!((harness.roll.scroll_beat - max).abs() < 1e-6);
        assert!(!harness.roll.follow_playhead);

        harness.key(Key::Home, Modifiers::NONE);
        assert_eq!(harness.roll.scroll_beat, 0.0);
    }

    #[test]
    fn plain_arrows_scroll_without_moving_notes() {
        let note = MidiNote::new(60, 100, 1.0, 1.0);
        let id = note.id;
        let mut harness = Harness::new(vec![note]);
        harness.roll.duration_beats = 64.0;
        harness.roll.pixels_per_beat = 256.0;
        harness.roll.selected.insert(id);

        harness.key(Key::ArrowRight, Modifiers::NONE);
        assert!(harness.roll.scroll_beat > 0.0);
        assert!((harness.roll.notes()[0].start_beats - 1.0).abs() < 1e-9);

        let scrolled = harness.roll.scroll_beat;
        harness.key(Key::ArrowLeft, Modifiers::NONE);
        assert!((harness.roll.scroll_beat - (scrolled - 1.0)).abs() < 1e-9);
        assert!((harness.roll.notes()[0].start_beats - 1.0).abs() < 1e-9);
    }

    #[test]
    fn auto_scroll_keeps_the_playhead_visible() {
        let mut harness = Harness::new(Vec::new());
        harness.roll.duration_beats = 64.0;
        harness.roll.pixels_per_beat = 256.0;
        harness.roll.scroll_beat = 0.0;
        harness.roll.set_playhead_beat(Some(10.0));
        harness.run(Vec::new(), Modifiers::NONE);

        let visible = harness.grid().width() as f64 / 256.0;
        let scroll = harness.roll.scroll_beat;
        assert!(scroll > 0.0, "view did not advance");
        assert!(scroll <= 10.0);
        assert!(scroll + visible >= 10.0 - 1e-6);

        harness.roll.scroll_beat = 12.0;
        harness.roll.set_playhead_beat(Some(2.0));
        harness.run(Vec::new(), Modifiers::NONE);
        assert!(harness.roll.scroll_beat <= 2.0);
        assert!(harness.roll.scroll_beat + visible >= 2.0);
    }

    #[test]
    fn dragging_the_scrollbar_thumb_moves_the_view_and_disables_follow() {
        let mut harness = Harness::new(Vec::new());
        harness.roll.duration_beats = 64.0;
        harness.roll.pixels_per_beat = 256.0;
        harness.roll.set_playhead_beat(Some(10.0));
        harness.run(Vec::new(), Modifiers::NONE);
        assert!(harness.roll.follow_playhead, "follow should start on");
        let before = harness.roll.scroll_beat;

        let bar = scrollbar_geometry(&harness).expect("scrollbar visible");
        let start = bar.thumb.center();
        let end = Pos2::new(start.x + 200.0, start.y);
        harness.drag(start, end, Modifiers::NONE);

        assert!(
            !harness.roll.follow_playhead,
            "manual drag must disable follow"
        );
        assert!(
            harness.roll.scroll_beat > before,
            "thumb drag did not scroll: {before} -> {}",
            harness.roll.scroll_beat
        );
        assert!(
            harness.roll.notes().is_empty(),
            "dragging the scrollbar created a note"
        );
    }

    #[test]
    fn zooming_out_reclamps_scroll_inside_the_clip() {
        let mut harness = Harness::new(Vec::new());
        harness.roll.duration_beats = 64.0;
        harness.roll.pixels_per_beat = 256.0;
        harness.roll.scroll_beat = 40.0;
        harness.run(Vec::new(), Modifiers::NONE);
        assert!(harness.roll.scroll_beat <= 40.0);

        // Zooming out widens the visible span, so the old offset must shrink.
        harness.roll.pixels_per_beat = 32.0;
        harness.run(Vec::new(), Modifiers::NONE);
        let visible = harness.grid().width() as f64 / 32.0;
        let max = horizontal_scroll_max(harness.roll.duration_beats, visible);
        assert!(max < 40.0, "test should make the clip fit more beats");
        assert!(
            harness.roll.scroll_beat <= max + 1e-6,
            "scroll not re-clamped after zoom: {} > {max}",
            harness.roll.scroll_beat
        );
    }

    #[test]
    fn wheel_over_the_scrollbar_scrolls_in_time() {
        let mut harness = Harness::new(Vec::new());
        harness.roll.duration_beats = 64.0;
        harness.roll.pixels_per_beat = 256.0;
        let bar = scrollbar_geometry(&harness).expect("scrollbar visible");
        let pointer = bar.channel.center();
        harness.move_pointer(pointer);
        let before_pitch = harness.roll.scroll_pitch;

        harness.run(
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -40.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        for _ in 0..10 {
            harness.run(Vec::new(), Modifiers::NONE);
        }

        assert!(
            harness.roll.scroll_beat > 0.0,
            "wheel over the scrollbar did not scroll in time"
        );
        assert!((harness.roll.scroll_pitch - before_pitch).abs() < 1e-6);
    }

    #[test]
    fn wheel_zoom_in_keeps_the_pitch_under_the_pointer() {
        let ctrl_shift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        };
        for modifiers in [ctrl_shift, Modifiers::ALT] {
            let mut harness = Harness::new(Vec::new());
            let grid = harness.grid();
            // Row of pitch 60 at the default scale.
            let pointer = Pos2::new(
                grid.center().x,
                grid.bottom() - 24.5 * DEFAULT_PIXELS_PER_SEMITONE,
            );
            harness.move_pointer(pointer);
            let before_pps = harness.roll.pixels_per_semitone();
            let before_pitch = pitch_at_y(
                pointer.y,
                grid.bottom(),
                harness.roll.scroll_pitch,
                before_pps,
            );

            harness.run(
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, 100.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers,
                }],
                modifiers,
            );
            // Wheel notches are smoothed over several frames by egui.
            for _ in 0..10 {
                harness.run(Vec::new(), modifiers);
            }

            let after_pps = harness.roll.pixels_per_semitone();
            assert!(
                after_pps > before_pps + 0.5,
                "vertical zoom did not grow the scale: {before_pps} -> {after_pps}"
            );
            let after_pitch = pitch_at_y(
                pointer.y,
                grid.bottom(),
                harness.roll.scroll_pitch,
                after_pps,
            );
            assert!(
                (after_pitch - before_pitch).abs() < 0.05,
                "pitch under the pointer moved: {before_pitch} -> {after_pitch}"
            );
        }
    }

    #[test]
    fn ctrl_wheel_still_zooms_horizontally() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        let mut harness = Harness::new(Vec::new());
        let grid = harness.grid();
        let pointer = grid.center();
        harness.move_pointer(pointer);
        let before_beat = harness.roll.pixels_per_beat;
        let before_pps = harness.roll.pixels_per_semitone();
        let before_scroll = harness.roll.scroll_pitch;

        harness.run(
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, 100.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: ctrl,
            }],
            ctrl,
        );
        for _ in 0..10 {
            harness.run(Vec::new(), ctrl);
        }

        assert!(harness.roll.pixels_per_beat > before_beat + 0.5);
        assert_eq!(harness.roll.pixels_per_semitone(), before_pps);
        assert!((harness.roll.scroll_pitch - before_scroll).abs() < 1e-6);
    }

    #[test]
    fn vertical_zoom_keeps_the_pitch_under_the_pointer() {
        let bottom = 544.0;
        let scroll = 36.0;
        let anchor_y = y_for_pitch(60.0, bottom, scroll, DEFAULT_PIXELS_PER_SEMITONE);
        let anchor_pitch = pitch_at_y(anchor_y, bottom, scroll, DEFAULT_PIXELS_PER_SEMITONE);

        for new_pps in [MIN_PIXELS_PER_SEMITONE, 20.0, MAX_PIXELS_PER_SEMITONE] {
            let new_scroll = zoom_scroll_for_anchor(
                scroll,
                anchor_y,
                bottom,
                DEFAULT_PIXELS_PER_SEMITONE,
                new_pps,
            );
            let pitch = pitch_at_y(anchor_y, bottom, new_scroll, new_pps);
            assert!(
                (pitch - anchor_pitch).abs() < 1e-4,
                "pitch under pointer changed: {anchor_pitch} -> {pitch} at {new_pps} px/sem"
            );
            assert!(
                (y_for_pitch(pitch, bottom, new_scroll, new_pps) - anchor_y).abs() < 1e-3,
                "screen row under pointer changed at {new_pps} px/sem"
            );
        }
    }

    #[test]
    fn centered_zoom_keeps_the_view_center() {
        let mut roll = new_roll(Vec::new());
        roll.view_height = 520.0;
        roll.pixels_per_semitone = DEFAULT_PIXELS_PER_SEMITONE;
        roll.scroll_pitch = 48.0;
        let center = |roll: &PianoRoll| roll.scroll_pitch + 520.0 / roll.pixels_per_semitone * 0.5;
        let before = center(&roll);

        roll.zoom_vertical_centered(VERTICAL_ZOOM_STEP);
        assert!(roll.pixels_per_semitone() > DEFAULT_PIXELS_PER_SEMITONE);
        assert!((center(&roll) - before).abs() < 1e-4);

        roll.set_pixels_per_semitone_centered(DEFAULT_PIXELS_PER_SEMITONE);
        assert_eq!(roll.pixels_per_semitone(), DEFAULT_PIXELS_PER_SEMITONE);
    }

    #[test]
    fn frame_notes_on_open_is_opt_in_and_needs_notes() {
        let mut roll = new_roll(vec![MidiNote::new(60, 100, 0.0, 1.0)]);
        // A regular open keeps the historical C2 framing.
        assert!(!roll.pending_fit_range);
        roll.frame_notes_on_open();
        assert!(roll.pending_fit_range);

        let mut empty = new_roll(Vec::new());
        empty.frame_notes_on_open();
        assert!(!empty.pending_fit_range);
    }

    #[test]
    fn fit_range_frames_every_note() {
        let mut roll = new_roll(vec![
            MidiNote::new(48, 100, 0.0, 1.0),
            MidiNote::new(52, 100, 1.0, 1.0),
            MidiNote::new(55, 100, 2.0, 1.0),
        ]);
        let height = 520.0;
        let bottom = 544.0;
        assert!(roll.fit_pitch_range(height));
        assert!(
            (MIN_PIXELS_PER_SEMITONE..=MAX_PIXELS_PER_SEMITONE)
                .contains(&roll.pixels_per_semitone())
        );
        for note in roll.notes() {
            let y = y_for_pitch(
                note.pitch as f32,
                bottom,
                roll.scroll_pitch,
                roll.pixels_per_semitone,
            );
            assert!(
                y >= bottom - height - 0.5 && y <= bottom + 0.5,
                "note {} outside the fitted range: y={y}",
                note.pitch
            );
        }

        let mut empty = new_roll(Vec::new());
        assert!(!empty.fit_pitch_range(height));
    }

    #[test]
    fn click_maps_to_the_correct_pitch_at_extreme_zoom() {
        for (pps, scroll, pitch) in [
            (MIN_PIXELS_PER_SEMITONE, 30.0_f32, 60_u8),
            (MAX_PIXELS_PER_SEMITONE, 54.0, 60),
            (MAX_PIXELS_PER_SEMITONE, 70.0, 75),
        ] {
            // Drawing on an empty row must create that exact pitch.
            let mut harness = Harness::new(Vec::new());
            harness.roll.pixels_per_semitone = pps;
            harness.roll.scroll_pitch = scroll;
            let pos = harness.note_pos(pitch, 2.0);
            harness.click(pos);
            assert_eq!(harness.roll.notes().len(), 1);
            assert_eq!(
                harness.roll.notes()[0].pitch,
                pitch,
                "click mapped to the wrong pitch at {pps} px/sem"
            );
            assert!((harness.roll.notes()[0].start_beats - 2.0).abs() < 1e-9);

            // Pressing an existing note must preview its own pitch, which also
            // proves hit-testing uses the same vertical scale.
            let mut harness = Harness::new(vec![MidiNote::new(pitch, 100, 2.0, 1.0)]);
            harness.roll.pixels_per_semitone = pps;
            harness.roll.scroll_pitch = scroll;
            let pos = harness.note_pos(pitch, 2.5);
            harness.move_pointer(pos);
            harness.press(pos, Modifiers::NONE);
            assert!(
                matches!(
                    harness.roll.take_preview().last(),
                    Some(PreviewEvent::NoteOn { pitch: previewed, .. }) if *previewed == pitch
                ),
                "preview pitch mismatch at {pps} px/sem"
            );
            harness.release(pos, Modifiers::NONE);
            assert_eq!(harness.roll.notes().len(), 1, "click created a stray note");
        }
    }

    #[test]
    fn keyboard_click_previews_pitch_at_extreme_zoom() {
        for (pps, scroll) in [
            (MIN_PIXELS_PER_SEMITONE, 30.0_f32),
            (MAX_PIXELS_PER_SEMITONE, 54.0),
        ] {
            let mut harness = Harness::new(Vec::new());
            harness.roll.pixels_per_semitone = pps;
            harness.roll.scroll_pitch = scroll;
            let pos = Pos2::new(KEYBOARD_WIDTH * 0.5, harness.note_pos(60, 0.0).y);

            harness.move_pointer(pos);
            harness.press(pos, Modifiers::NONE);
            assert_eq!(
                harness.roll.take_preview(),
                vec![PreviewEvent::NoteOn {
                    pitch: 60,
                    velocity: PREVIEW_VELOCITY
                }],
                "keyboard pitch mismatch at {pps} px/sem"
            );
            harness.release(pos, Modifiers::NONE);
        }
    }

    #[test]
    fn dragging_right_edge_resizes_without_moving() {
        let mut harness = Harness::new(vec![MidiNote::new(40, 100, 1.0, 1.0)]);
        let grid_bottom = grid_height(900.0, false, 34.0);
        let edge = Pos2::new(
            KEYBOARD_WIDTH + 2.0 * harness.roll.pixels_per_beat,
            grid_bottom
                - ((40.0 - harness.roll.scroll_pitch + 0.5) * harness.roll.pixels_per_semitone),
        );
        harness.drag(edge, Pos2::new(edge.x + 50.0, edge.y), Modifiers::NONE);

        let note = harness.roll.notes().first().expect("note still present");
        assert!(
            (note.start_beats - 1.0).abs() < 1e-9,
            "start moved: {}",
            note.start_beats
        );
        assert!(
            note.duration_beats > 1.0 + 1e-9,
            "duration unchanged: {}",
            note.duration_beats
        );
    }

    #[test]
    fn draw_click_creates_note_and_marks_live_edit() {
        let mut harness = Harness::new(Vec::new());
        let pos = harness.note_pos(60, 2.0);
        harness.click(pos);
        assert_eq!(harness.roll.notes().len(), 1);
        assert_eq!(harness.roll.notes()[0].pitch, 60);
        assert!(harness.roll.take_apply(), "live edit flag not set");
        assert!(!harness.roll.take_apply());
    }

    #[test]
    fn rectangle_selection_selects_intersecting_notes() {
        let first = MidiNote::new(60, 100, 1.0, 1.0);
        let second = MidiNote::new(62, 100, 4.0, 1.0);
        let first_id = first.id;
        let mut harness = Harness::new(vec![first, second]);
        harness.roll.tool = Tool::Select;

        let start = Pos2::new(
            harness.grid().left() + harness.roll.pixels_per_beat * 0.5,
            harness.note_pos(60, 1.0).y - 20.0,
        );
        let end = Pos2::new(
            harness.grid().left() + harness.roll.pixels_per_beat * 2.5,
            harness.note_pos(60, 1.0).y + 20.0,
        );
        harness.drag(start, end, Modifiers::NONE);

        assert!(harness.roll.selected.contains(&first_id));
        assert_eq!(harness.roll.selected.len(), 1);
    }

    #[test]
    fn shift_drag_copies_selection() {
        let note = MidiNote::new(60, 100, 1.0, 1.0);
        let original_id = note.id;
        let mut harness = Harness::new(vec![note]);
        harness.roll.selected.insert(original_id);

        let center = harness.note_pos(60, 1.5);
        let target = Pos2::new(center.x + harness.roll.pixels_per_beat, center.y);
        harness.drag(center, target, Modifiers::SHIFT);

        assert_eq!(harness.roll.notes().len(), 2);
        let original = harness
            .roll
            .notes()
            .iter()
            .find(|note| note.id == original_id)
            .expect("original kept");
        assert!((original.start_beats - 1.0).abs() < 1e-9);
        let copy = harness
            .roll
            .notes()
            .iter()
            .find(|note| note.id != original_id)
            .expect("copy created");
        assert!((copy.start_beats - 2.0).abs() < 1e-9);
        assert!(harness.roll.selected.contains(&copy.id));
    }

    #[test]
    fn copy_and_paste_adds_notes_after_selection() {
        let mut harness = Harness::new(vec![
            MidiNote::new(60, 100, 0.5, 1.0),
            MidiNote::new(64, 100, 1.0, 1.0),
        ]);
        harness.roll.selected = harness.roll.notes.iter().map(|note| note.id).collect();
        harness.run(Vec::new(), Modifiers::NONE);
        harness.key(Key::C, Modifiers::COMMAND);
        harness.move_pointer(Pos2::new(5.0, 5.0));
        harness.key(Key::V, Modifiers::COMMAND);

        assert_eq!(harness.roll.notes().len(), 4);
        let latest: Vec<&MidiNote> = harness
            .roll
            .notes()
            .iter()
            .filter(|note| note.start_beats >= 2.0)
            .collect();
        assert_eq!(latest.len(), 2);
        assert!(harness.roll.take_apply());
    }

    #[test]
    fn ctrl_up_moves_selection_one_octave() {
        let note = MidiNote::new(60, 100, 1.0, 1.0);
        let id = note.id;
        let mut harness = Harness::new(vec![note]);
        harness.roll.selected.insert(id);
        harness.key(Key::ArrowUp, Modifiers::COMMAND);
        assert_eq!(harness.roll.notes()[0].pitch, 72);
        assert!(harness.roll.take_apply());
    }

    #[test]
    fn undo_reverts_one_operation_at_a_time() {
        let mut harness = Harness::new(Vec::new());
        harness.roll.add_note(
            harness.note_pos(60, 1.0),
            harness.grid(),
            harness.roll.pixels_per_beat,
            harness.roll.pixels_per_semitone,
        );
        harness.roll.add_note(
            harness.note_pos(64, 3.0),
            harness.grid(),
            harness.roll.pixels_per_beat,
            harness.roll.pixels_per_semitone,
        );
        assert_eq!(harness.roll.notes().len(), 2);
        harness.roll.undo();
        assert_eq!(harness.roll.notes().len(), 1);
        assert_eq!(harness.roll.notes()[0].pitch, 60);
        harness.roll.undo();
        assert!(harness.roll.notes().is_empty());
        harness.roll.redo();
        assert_eq!(harness.roll.notes().len(), 1);
    }

    #[test]
    fn delete_removes_full_selection_in_one_undo_step() {
        let mut harness = Harness::new(vec![
            MidiNote::new(60, 100, 1.0, 1.0),
            MidiNote::new(64, 100, 2.0, 1.0),
        ]);
        harness.roll.selected = harness.roll.notes.iter().map(|note| note.id).collect();
        harness.key(Key::Delete, Modifiers::NONE);
        assert!(harness.roll.notes().is_empty());
        assert!(harness.roll.take_apply());
        harness.roll.undo();
        assert_eq!(harness.roll.notes().len(), 2);
    }

    #[test]
    fn shift_arrow_moves_selection_in_time() {
        let note = MidiNote::new(60, 100, 1.0, 1.0);
        let id = note.id;
        let mut harness = Harness::new(vec![note]);
        harness.roll.selected.insert(id);
        harness.key(Key::ArrowRight, Modifiers::SHIFT);
        assert!((harness.roll.notes()[0].start_beats - 1.25).abs() < 1e-9);
        harness.key(Key::ArrowLeft, Modifiers::SHIFT);
        assert!((harness.roll.notes()[0].start_beats - 1.0).abs() < 1e-9);
    }

    #[test]
    fn docked_panel_height_stays_stable_while_hovering() {
        let ctx = Context::default();
        let mut roll = PianoRoll::default();
        roll.open(
            TrackId::new(),
            ClipId::new(),
            "Test",
            Vec::new(),
            48_000,
            120.0,
            96_000,
        );
        let mut sizes = Vec::new();
        for index in 0..80 {
            let y = (index as f32 * 7.0) % 900.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0))),
                events: vec![Event::PointerMoved(Pos2::new(640.0, y))],
                ..Default::default()
            };
            let mut height = 0.0;
            let output = ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| {
                    let response = egui::Panel::bottom("piano_dock_test")
                        .resizable(true)
                        .default_size(320.0)
                        .min_size(160.0)
                        .max_size(900.0)
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Video");
                                ui.label("Piano roll");
                            });
                            ui.separator();
                            roll.show_docked(ui);
                        });
                    height = response.response.rect.height();
                });
            });
            output.drop_without_applying_deltas();
            sizes.push(height);
        }
        assert!(!sizes.is_empty());
        let min = sizes.iter().copied().fold(f32::INFINITY, f32::min);
        let max = sizes.iter().copied().fold(0.0, f32::max);
        assert!(
            (max - min).abs() <= 1.5,
            "docked panel height changed while hovering: min={min} max={max}"
        );
    }

    #[test]
    fn docked_panel_height_stays_stable_with_app_theme() {
        let ctx = Context::default();
        crate::theme::apply_theme(&ctx);
        let mut roll = new_roll(Vec::new());
        let mut panel_height = 320.0;
        let mut sizes = Vec::new();
        for frame in 0..60 {
            let events = match frame {
                0..20 => Vec::new(),
                20..40 => vec![Event::PointerMoved(Pos2::new(
                    640.0,
                    620.0 + (frame % 5) as f32 * 20.0,
                ))],
                _ => vec![
                    Event::PointerMoved(Pos2::new(640.0, 700.0)),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, 12.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: Modifiers::CTRL,
                    },
                ],
            };
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                events,
                ..Default::default()
            };
            let mut height = 0.0;
            let output = ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| {
                    let response = egui::Panel::bottom("piano_dock_theme_test")
                        .resizable(true)
                        .default_size(panel_height)
                        .min_size(160.0)
                        .max_size(900.0)
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Video");
                                ui.label("Piano roll");
                            });
                            ui.separator();
                            roll.show_docked(ui);
                        });
                    height = response.response.rect.height();
                });
            });
            output.drop_without_applying_deltas();
            // Mirrors the app: settings store the panel rect and feed it back as
            // `default_size` on the next session.
            panel_height = height;
            sizes.push(height);
        }
        let first = sizes[0];
        let min = sizes.iter().copied().fold(f32::INFINITY, f32::min);
        let max = sizes.iter().copied().fold(0.0, f32::max);
        assert!(
            (max - min).abs() <= 1.5,
            "docked panel height changed with app theme: first={first} min={min} max={max} frames={:?}",
            &sizes[..10]
        );
    }
}
