use std::collections::HashMap;
use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use klyntone_core::{
    AssetId, Clip, ClipId, DEFAULT_PAN_ENVELOPE, DEFAULT_VOLUME_ENVELOPE, DEFAULT_WAVEFORM_SCALE,
    ENVELOPE_POSITION_EPSILON, EnvelopePoint, MAX_PAN_ENVELOPE, MAX_VOLUME_ENVELOPE,
    MIN_PAN_ENVELOPE, MIN_VOLUME_ENVELOPE, MidiClip, Project, TrackId, TrackKind,
    beat_grid_samples, clamp_waveform_scale, envelope_value_at, format_ruler, format_timecode,
    insert_envelope_point, remove_envelope_point, snap_samples,
};
use klyntone_i18n::{TextKey, tr, tr_fmt};
use klyntone_media::PeakPyramid;

use crate::gradient::paint_vertical_gradient;
use crate::icons::{IconSet, paint_icon};
use crate::theme::{font_data, font_ui, font_ui_medium, font_ui_semibold, palette, radius};

const RULER_HEIGHT: f32 = 26.0;
const HEADER_WIDTH: f32 = 210.0;
/// Width of the vertical track colour bar in the header (§7.5).
const HEADER_COLOR_BAR_WIDTH: f32 = 3.0;
/// Side of the M/S/R chips in the header (§7.5).
const HEADER_CHIP_SIZE: f32 = 22.0;
/// Horizontal gap between header chips.
const HEADER_CHIP_GAP: f32 = 4.0;
/// Width of the header gain fader (§7.5).
const HEADER_FADER_WIDTH: f32 = 80.0;
/// Gain range shown by the header fader (matches the mixer scale).
const HEADER_MIN_GAIN_DB: f32 = -60.0;
const HEADER_MAX_GAIN_DB: f32 = 6.0;
const SCROLLBAR_HEIGHT: f32 = 14.0;
/// Compact add-track strip. It reserves its height below the track viewport,
/// so it must stay small enough not to starve the docks' timeline.
const ADD_TRACK_FOOTER_HEIGHT: f32 = 34.0;
const ADD_TRACK_BUTTON_SIZE: f32 = 26.0;
/// Grab distance (in points) around a clip edge. Kept in screen pixels so the
/// edge target does not change with the horizontal zoom.
const CLIP_EDGE_GRAB: f32 = 8.0;
/// Wider grab used on narrow clips while still leaving the centre reachable.
const CLIP_EDGE_GRAB_NARROW: f32 = 10.0;
/// Clips narrower than this use the adaptive grab distance and give their
/// right edge priority when both zones overlap.
const CLIP_NARROW_WIDTH: f32 = 24.0;
/// Grab distance (in points) around a clip envelope line or vertex.
const CLIP_ENVELOPE_GRAB: f32 = 6.0;
/// Side of the square drawn for a clip envelope vertex.
const CLIP_ENVELOPE_VERTEX: f32 = 6.0;
/// Height of the clip title strip, also the top of the envelope area.
const CLIP_STRIP_HEIGHT: f32 = 16.0;
const MIN_PIXELS_PER_SECOND: f32 = 2.0;
const MAX_PIXELS_PER_SECOND: f32 = 6000.0;
/// Height range shared by the header resize gesture and the context menu.
pub const MIN_TRACK_HEIGHT: f32 = 40.0;
pub const MAX_TRACK_HEIGHT: f32 = 400.0;
/// Grab distance (in points) around the bottom edge of a track header.
const TRACK_RESIZE_GRAB: f32 = 6.0;
/// Width of the vertical scrollbar gutter painted inside the lanes area.
const VSCROLL_WIDTH: f32 = 10.0;
/// Inset that keeps the scrollbar channel away from the lanes edges.
const VSCROLL_INSET: f32 = 2.0;
/// Minimum thumb height so the scrollbar stays grabbable on very tall stacks.
const VSCROLL_MIN_THUMB: f32 = 24.0;
/// Inset that keeps the horizontal scrollbar channel inside the footer.
const HSCROLL_INSET: f32 = 2.0;
/// Minimum thumb width so the horizontal scrollbar stays grabbable.
const HSCROLL_MIN_THUMB: f32 = 28.0;
/// Minimum channel width before the horizontal scrollbar is hidden.
const HSCROLL_MIN_CHANNEL: f32 = 64.0;
/// Gap between the footer readout and the horizontal scrollbar channel.
const HSCROLL_TEXT_GAP: f32 = 12.0;
/// Default height of an audio/instrument track, used by the minimum-viewport
/// rule below (the height itself is not changed).
const DEFAULT_TRACK_VIEW_HEIGHT: f32 = 88.0;
/// Breathing room under the last fully visible track.
const VIEWPORT_BOTTOM_MARGIN: f32 = 8.0;

/// Height the timeline widget needs to show one whole track (including its
/// fader), the add-track strip and the footer readout without clipping.
///
/// The application uses it to cap the bottom dock so the dock can never starve
/// the track viewport, whatever the saved dock size or window height is.
pub const MIN_TIMELINE_ONE_TRACK_HEIGHT: f32 = RULER_HEIGHT
    + DEFAULT_TRACK_VIEW_HEIGHT
    + VIEWPORT_BOTTOM_MARGIN
    + ADD_TRACK_FOOTER_HEIGHT
    + SCROLLBAR_HEIGHT;

/// Clamps a requested track height to the supported range.
pub fn clamp_track_height(height: f32) -> f32 {
    if height.is_finite() {
        height.clamp(MIN_TRACK_HEIGHT, MAX_TRACK_HEIGHT)
    } else {
        MIN_TRACK_HEIGHT
    }
}

/// Grab distance for a clip of the given width. Wide clips use a fixed
/// screen-pixel margin; narrow clips may grow it up to 10 px, capped at half
/// the width so the centre is never taken over by an edge.
fn clip_edge_grab(width: f32) -> f32 {
    let width = width.abs();
    if width < CLIP_NARROW_WIDTH {
        (width * 0.5).min(CLIP_EDGE_GRAB_NARROW)
    } else {
        CLIP_EDGE_GRAB
    }
}

/// Hit-tests the edges of a clip spanning `edge_a..edge_b`. Returns `None`
/// when the pointer is in the body. Clips narrower than `CLIP_NARROW_WIDTH`
/// give the right edge priority so short clips can still be extended.
fn clip_edge_at(pointer_x: f32, edge_a: f32, edge_b: f32) -> Option<DragKind> {
    let left = edge_a.min(edge_b);
    let right = edge_a.max(edge_b);
    let width = right - left;
    let grab = clip_edge_grab(width);
    let near_left = (pointer_x - left).abs() <= grab;
    let near_right = (pointer_x - right).abs() <= grab;
    if width < CLIP_NARROW_WIDTH {
        if near_right {
            Some(DragKind::TrimEnd)
        } else if near_left {
            Some(DragKind::TrimStart)
        } else {
            None
        }
    } else if near_left {
        Some(DragKind::TrimStart)
    } else if near_right {
        Some(DragKind::TrimEnd)
    } else {
        None
    }
}

/// Which clip envelope a gesture or hit refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvelopeKind {
    Volume,
    Pan,
}

impl EnvelopeKind {
    fn neutral(self) -> f32 {
        match self {
            Self::Volume => DEFAULT_VOLUME_ENVELOPE,
            Self::Pan => DEFAULT_PAN_ENVELOPE,
        }
    }

    fn min(self) -> f32 {
        match self {
            Self::Volume => MIN_VOLUME_ENVELOPE,
            Self::Pan => MIN_PAN_ENVELOPE,
        }
    }

    fn max(self) -> f32 {
        match self {
            Self::Volume => MAX_VOLUME_ENVELOPE,
            Self::Pan => MAX_PAN_ENVELOPE,
        }
    }
}

/// Bottom of the volume envelope scale: gains at or below this are silence.
const VOLUME_ENVELOPE_FLOOR_DB: f32 = -60.0;

/// Top of the volume envelope scale, i.e. `MAX_VOLUME_ENVELOPE` (`20*log10(2)`).
const VOLUME_ENVELOPE_TOP_DB: f32 = 6.020_6;

/// Normalised vertical position of a linear gain on the logarithmic volume
/// scale: `0.0` is silence at the bottom and `1.0` is the maximum at the top.
fn volume_envelope_fraction(value: f32) -> f32 {
    if value <= 0.0 {
        return 0.0;
    }
    if value >= MAX_VOLUME_ENVELOPE {
        return 1.0;
    }
    let db = 20.0 * value.log10();
    ((db - VOLUME_ENVELOPE_FLOOR_DB) / (VOLUME_ENVELOPE_TOP_DB - VOLUME_ENVELOPE_FLOOR_DB))
        .clamp(0.0, 1.0)
}

/// Inverse of [`volume_envelope_fraction`]: turns a normalised vertical
/// position into a linear gain, snapping the ends to silence and the maximum.
fn volume_envelope_value(fraction: f32) -> f32 {
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction <= 0.0 {
        return MIN_VOLUME_ENVELOPE;
    }
    if fraction >= 1.0 {
        return MAX_VOLUME_ENVELOPE;
    }
    let db =
        VOLUME_ENVELOPE_FLOOR_DB + (VOLUME_ENVELOPE_TOP_DB - VOLUME_ENVELOPE_FLOOR_DB) * fraction;
    10f32
        .powf(db / 20.0)
        .clamp(MIN_VOLUME_ENVELOPE, MAX_VOLUME_ENVELOPE)
}

/// Vertical layout of a clip's two envelope lines.
///
/// The volume line uses the whole useful clip height: it starts just below the
/// title strip and reaches the bottom border, on a logarithmic dB scale where
/// `0.0` (silence, `-inf`/`-60 dB`) maps to the bottom and `2.0` (`+6 dB`) to
/// the top. `1.0` (`0 dB`) therefore sits just under the title strip. The pan
/// line keeps the middle third: `-1.0` (left) is up, `0.0` is the centre and
/// `1.0` (right) is down.
#[derive(Debug, Clone, Copy)]
struct EnvelopeBands {
    volume_top: f32,
    volume_bottom: f32,
    pan_top: f32,
    pan_bottom: f32,
}

impl EnvelopeBands {
    fn for_clip(clip_rect: Rect) -> Self {
        let content_top = (clip_rect.top() + CLIP_STRIP_HEIGHT).min(clip_rect.bottom() - 1.0);
        let content_bottom = clip_rect.bottom();
        // One-pixel breathing room so the line and its vertices stay inside the
        // clip rectangle while still reaching the visible bottom edge.
        let volume_top = (content_top + 1.0).min(content_bottom - 1.0);
        let volume_bottom = (content_bottom - 1.0).max(volume_top);
        let third = ((content_bottom - content_top).max(2.0)) / 3.0;
        Self {
            volume_top,
            volume_bottom,
            pan_top: content_top + third * 1.08,
            pan_bottom: content_top + third * 1.92,
        }
    }

    fn y(self, kind: EnvelopeKind, value: f32) -> f32 {
        match kind {
            EnvelopeKind::Volume => {
                let value = clamp_envelope_value(kind, value);
                let span = (self.volume_bottom - self.volume_top).max(0.001);
                self.volume_bottom - span * volume_envelope_fraction(value)
            }
            EnvelopeKind::Pan => {
                let value = clamp_envelope_value(kind, value);
                self.pan_top + (self.pan_bottom - self.pan_top) * ((value + 1.0) * 0.5)
            }
        }
    }

    fn value_at_y(self, kind: EnvelopeKind, y: f32) -> f32 {
        match kind {
            EnvelopeKind::Volume => {
                let span = (self.volume_bottom - self.volume_top).max(0.001);
                volume_envelope_value(((self.volume_bottom - y) / span).clamp(0.0, 1.0))
            }
            EnvelopeKind::Pan => {
                let span = (self.pan_bottom - self.pan_top).max(0.001);
                ((y - self.pan_top) / span).clamp(0.0, 1.0) * 2.0 - 1.0
            }
        }
    }
}

fn clamp_envelope_value(kind: EnvelopeKind, value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(kind.min(), kind.max())
    } else {
        kind.neutral()
    }
}

/// Horizontal position of an envelope point inside the clip rectangle.
fn envelope_x(clip_rect: Rect, position: f64) -> f32 {
    let position = if position.is_finite() {
        position.clamp(0.0, 1.0)
    } else {
        0.0
    };
    clip_rect.left() + clip_rect.width() * position as f32
}

/// Clip-local position (`0.0..=1.0`) for a pointer x inside the clip.
fn envelope_position(clip_rect: Rect, x: f32) -> f64 {
    let width = clip_rect.width();
    if width <= f32::EPSILON {
        return 0.0;
    }
    (((x - clip_rect.left()) / width) as f64).clamp(0.0, 1.0)
}

/// Clip rectangle shared by painting and envelope hit-testing.
///
/// The rectangle is not intersected with the lane: envelope positions must map
/// to the whole clip even when part of it is scrolled out of view.
fn clip_rect_from_bounds(x0: f32, x1: f32, lane_rect: Rect) -> Rect {
    Rect::from_min_max(
        pos2(x0.min(x1), lane_rect.top() + 3.0),
        pos2(x0.max(x1), lane_rect.bottom() - 3.0),
    )
}

/// Formats an envelope value for the hover readout.
fn format_envelope_value(kind: EnvelopeKind, value: f32) -> String {
    match kind {
        EnvelopeKind::Volume => {
            let value = clamp_envelope_value(kind, value);
            if value <= 0.000_01 {
                "-inf".to_string()
            } else {
                let db = (20.0 * value.log10()).max(VOLUME_ENVELOPE_FLOOR_DB);
                if db.abs() < 0.05 {
                    "0.0 dB".to_string()
                } else {
                    format!("{db:+.1} dB")
                }
            }
        }
        EnvelopeKind::Pan => {
            let value = clamp_envelope_value(kind, value);
            if value.abs() < 0.005 {
                tr(TextKey::UiTimelinePanCenter).to_string()
            } else if value < 0.0 {
                let pct = format!("{:.0}", -value * 100.0);
                tr_fmt(TextKey::UiTimelinePanLeft, &[("pct", &pct)])
            } else {
                let pct = format!("{:.0}", value * 100.0);
                tr_fmt(TextKey::UiTimelinePanRight, &[("pct", &pct)])
            }
        }
    }
}

/// Largest vertical scroll offset for a track stack of `total_height` in a
/// viewport of `body_height`. Zero means everything fits and no scrolling is
/// possible.
fn vertical_scroll_max(total_height: f32, body_height: f32) -> f32 {
    if total_height.is_finite() && body_height.is_finite() {
        (total_height - body_height).max(0.0)
    } else {
        0.0
    }
}

/// Clamps a requested vertical scroll offset to the scrollable range.
fn clamp_vertical_scroll(scroll_y: f32, total_height: f32, body_height: f32) -> f32 {
    if scroll_y.is_finite() {
        scroll_y.clamp(0.0, vertical_scroll_max(total_height, body_height))
    } else {
        0.0
    }
}

/// Applies a vertical wheel delta (positive scrolls the content down, matching
/// egui's `smooth_scroll_delta.y`) and clamps the result.
fn scroll_y_after_wheel(
    scroll_y: f32,
    wheel_delta: f32,
    total_height: f32,
    body_height: f32,
) -> f32 {
    clamp_vertical_scroll(scroll_y - wheel_delta, total_height, body_height)
}

/// Moves the vertical scroll offset by a page delta (positive moves down).
fn scroll_y_after_page(scroll_y: f32, page_delta: f32, total_height: f32, body_height: f32) -> f32 {
    clamp_vertical_scroll(scroll_y + page_delta, total_height, body_height)
}

/// Proportional thumb height inside `channel_height`.
fn vertical_scroll_thumb_height(channel_height: f32, total_height: f32, body_height: f32) -> f32 {
    if channel_height <= 0.0 {
        return 0.0;
    }
    if !total_height.is_finite() || !body_height.is_finite() || total_height <= body_height {
        return channel_height;
    }
    let proportional = channel_height * (body_height / total_height).clamp(0.0, 1.0);
    proportional.clamp(VSCROLL_MIN_THUMB.min(channel_height), channel_height)
}

/// Screen-space geometry of the vertical scrollbar.
#[derive(Debug, Clone, Copy, PartialEq)]
struct VScrollbar {
    /// Full clickable channel.
    channel: Rect,
    /// Draggable thumb.
    thumb: Rect,
    /// Largest valid scroll offset.
    max_scroll: f32,
}

/// Vertical scrollbar layout for the lanes area. Returns `None` when all the
/// tracks fit and there is nothing to scroll.
fn vertical_scrollbar(
    lanes_rect: Rect,
    total_height: f32,
    body_height: f32,
    scroll_y: f32,
) -> Option<VScrollbar> {
    let max_scroll = vertical_scroll_max(total_height, body_height);
    if max_scroll <= 0.0 || lanes_rect.width() <= VSCROLL_WIDTH {
        return None;
    }
    let channel = Rect::from_min_max(
        pos2(
            lanes_rect.right() - VSCROLL_WIDTH,
            lanes_rect.top() + VSCROLL_INSET,
        ),
        pos2(
            lanes_rect.right() - 1.0,
            lanes_rect.bottom() - VSCROLL_INSET,
        ),
    );
    if channel.height() <= VSCROLL_MIN_THUMB {
        return None;
    }
    let thumb_height = vertical_scroll_thumb_height(channel.height(), total_height, body_height);
    let travel = (channel.height() - thumb_height).max(0.0);
    let t = (scroll_y.clamp(0.0, max_scroll) / max_scroll).clamp(0.0, 1.0);
    let thumb_top = channel.top() + travel * t;
    let thumb = Rect::from_min_max(
        pos2(channel.left() + 1.0, thumb_top),
        pos2(channel.right() - 1.0, thumb_top + thumb_height),
    );
    Some(VScrollbar {
        channel,
        thumb,
        max_scroll,
    })
}

/// Maps a thumb top position back to the scroll offset it represents.
fn scroll_from_thumb_top(
    channel: Rect,
    total_height: f32,
    body_height: f32,
    thumb_top: f32,
) -> f32 {
    let max_scroll = vertical_scroll_max(total_height, body_height);
    let thumb_height = vertical_scroll_thumb_height(channel.height(), total_height, body_height);
    let travel = (channel.height() - thumb_height).max(0.0);
    if max_scroll <= 0.0 || travel <= 0.0 {
        return 0.0;
    }
    let t = ((thumb_top - channel.top()) / travel).clamp(0.0, 1.0);
    t * max_scroll
}

// --------------------------------------------------------------- horizontal

/// Largest horizontal scroll offset in seconds for a project `total_seconds`
/// long shown in a viewport `visible_seconds` wide. Zero means everything fits.
fn horizontal_scroll_max(total_seconds: f64, visible_seconds: f64) -> f64 {
    if total_seconds.is_finite() && visible_seconds.is_finite() {
        (total_seconds - visible_seconds).max(0.0)
    } else {
        0.0
    }
}

/// Clamps a requested horizontal scroll offset to the scrollable range.
fn clamp_horizontal_scroll(scroll_seconds: f64, total_seconds: f64, visible_seconds: f64) -> f64 {
    if scroll_seconds.is_finite() {
        scroll_seconds.clamp(0.0, horizontal_scroll_max(total_seconds, visible_seconds))
    } else {
        0.0
    }
}

/// Moves the horizontal offset by a page delta (positive moves right).
fn scroll_seconds_after_page(
    scroll_seconds: f64,
    page_delta: f64,
    total_seconds: f64,
    visible_seconds: f64,
) -> f64 {
    clamp_horizontal_scroll(scroll_seconds + page_delta, total_seconds, visible_seconds)
}

/// Proportional thumb width inside `channel_width`.
fn horizontal_scroll_thumb_width(
    channel_width: f32,
    total_seconds: f64,
    visible_seconds: f64,
) -> f32 {
    if channel_width <= 0.0 {
        return 0.0;
    }
    if !total_seconds.is_finite()
        || !visible_seconds.is_finite()
        || total_seconds <= visible_seconds
    {
        return channel_width;
    }
    let proportional = channel_width * (visible_seconds / total_seconds).clamp(0.0, 1.0) as f32;
    proportional.clamp(HSCROLL_MIN_THUMB.min(channel_width), channel_width)
}

/// Screen-space geometry of the horizontal scrollbar painted in the footer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HScrollbar {
    /// Full clickable channel.
    channel: Rect,
    /// Draggable thumb.
    thumb: Rect,
    /// Largest valid scroll offset in seconds.
    max_scroll: f64,
}

/// Horizontal scrollbar layout for a footer channel. Returns `None` when the
/// whole project fits or the channel is too narrow to be usable.
fn horizontal_scrollbar(
    channel: Rect,
    total_seconds: f64,
    visible_seconds: f64,
    scroll_seconds: f64,
) -> Option<HScrollbar> {
    let max_scroll = horizontal_scroll_max(total_seconds, visible_seconds);
    if max_scroll <= 0.0 || channel.width() < HSCROLL_MIN_CHANNEL {
        return None;
    }
    let thumb_width =
        horizontal_scroll_thumb_width(channel.width(), total_seconds, visible_seconds);
    let travel = (channel.width() - thumb_width).max(0.0);
    let t = (scroll_seconds.clamp(0.0, max_scroll) / max_scroll).clamp(0.0, 1.0) as f32;
    let thumb_left = channel.left() + travel * t;
    let thumb = Rect::from_min_max(
        pos2(thumb_left, channel.top() + 1.0),
        pos2(thumb_left + thumb_width, channel.bottom() - 1.0),
    );
    Some(HScrollbar {
        channel,
        thumb,
        max_scroll,
    })
}

/// Maps a thumb left position back to the scroll offset (in seconds) it
/// represents.
fn scroll_from_thumb_left(
    channel: Rect,
    total_seconds: f64,
    visible_seconds: f64,
    thumb_left: f32,
) -> f64 {
    let max_scroll = horizontal_scroll_max(total_seconds, visible_seconds);
    let thumb_width =
        horizontal_scroll_thumb_width(channel.width(), total_seconds, visible_seconds);
    let travel = (channel.width() - thumb_width).max(0.0);
    if max_scroll <= 0.0 || travel <= 0.0 {
        return 0.0;
    }
    let t = ((thumb_left - channel.left()) / travel).clamp(0.0, 1.0);
    t as f64 * max_scroll
}

/// Fixed geometry of the timeline widget.
///
/// The add-track footer is laid out *below* the track viewport instead of
/// being painted over it: `body` ends where the footer starts, so track headers
/// and clips are never covered. The footer readout/scrollbar keeps the last
/// [`SCROLLBAR_HEIGHT`] pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TimelineLayout {
    /// Time ruler at the top.
    ruler: Rect,
    /// Track viewport (headers and lanes).
    body: Rect,
    /// Track headers column inside [`Self::body`].
    headers: Rect,
    /// Clips/lanes area inside [`Self::body`].
    lanes: Rect,
    /// Add-track strip under the headers, when it fits.
    add_footer: Option<Rect>,
    /// Bottom readout + horizontal scrollbar row.
    footer: Rect,
}

impl TimelineLayout {
    fn for_rect(rect: Rect) -> Self {
        let footer_top = (rect.bottom() - SCROLLBAR_HEIGHT).max(rect.top());
        let footer = Rect::from_min_max(pos2(rect.left(), footer_top), rect.max);
        let ruler_bottom = (rect.top() + RULER_HEIGHT).min(footer_top);
        let ruler = Rect::from_min_max(
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), ruler_bottom),
        );
        let body_top = ruler_bottom;
        let available = (footer_top - body_top).max(0.0);
        // Only show the footer when it still leaves room for a full track
        // header (name + metadata), so it never squeezes the tracks it sits
        // under.
        let show_add_footer = available > ADD_TRACK_FOOTER_HEIGHT + 48.0;
        let body_bottom = if show_add_footer {
            (footer_top - ADD_TRACK_FOOTER_HEIGHT).max(body_top)
        } else {
            footer_top
        };
        let body = Rect::from_min_max(pos2(rect.left(), body_top), pos2(rect.right(), body_bottom));
        let headers = Rect::from_min_max(
            pos2(rect.left(), body_top),
            pos2(rect.left() + HEADER_WIDTH, body_bottom),
        );
        let lanes = Rect::from_min_max(
            pos2(rect.left() + HEADER_WIDTH, body_top),
            pos2(rect.right(), body_bottom),
        );
        let add_footer = show_add_footer.then(|| {
            Rect::from_min_max(
                pos2(rect.left(), body_bottom),
                pos2(rect.left() + HEADER_WIDTH, footer_top),
            )
        });
        Self {
            ruler,
            body,
            headers,
            lanes,
            add_footer,
            footer,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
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
    MoveMidiClip {
        track: TrackId,
        clip: ClipId,
        new_start: i64,
    },
    AddMidiClip {
        track: TrackId,
        start: i64,
        duration: i64,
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
    TrimMidiClipStart {
        track: TrackId,
        clip: ClipId,
        new_start: i64,
    },
    TrimMidiClipEnd {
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
    RenameTrack {
        track: TrackId,
    },
    DuplicateTrack {
        track: TrackId,
    },
    DeleteTrack {
        track: TrackId,
    },
    MoveTrack {
        track: TrackId,
        delta: i32,
    },
    SetTrackColor {
        track: TrackId,
        color: [u8; 3],
    },
    ResizeTrack {
        track: TrackId,
        height: f32,
    },
    /// Changes the vertical drawing amplitude of a track's waveform.
    SetWaveformScale {
        track: TrackId,
        scale: f32,
    },
    /// Replaces both clip envelopes in a single undoable edit.
    SetClipEnvelopes {
        track: TrackId,
        clip: ClipId,
        volume: Vec<EnvelopePoint>,
        pan: Vec<EnvelopePoint>,
    },
    OpenTrackEditor {
        track: TrackId,
    },
}

/// What the last secondary click on the timeline was pointing at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContextMenuTarget {
    Track(TrackId),
    /// Empty header or lane area: only offer adding a new track.
    Empty,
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

/// Which collection the dragged clip belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    Audio,
    Midi,
}

#[derive(Debug, Clone, Copy)]
struct DragState {
    kind: DragKind,
    target: DragTarget,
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

/// Clip grab captured on press, before egui's drag threshold fires. The drag
/// kind (move vs trim) must be decided here: by the time `drag_started` runs
/// the pointer has usually left the edge zone. `press_x` is the real press
/// position so starting a trim does not jump the clip.
#[derive(Debug, Clone, Copy)]
struct PendingClipGrab {
    kind: DragKind,
    target: DragTarget,
    track: TrackId,
    clip: ClipId,
    press_x: f32,
    press_y: f32,
    original_start: i64,
    original_offset: i64,
    original_duration: i64,
}

/// What the pointer found over a clip envelope.
#[derive(Debug, Clone, Copy)]
struct EnvelopeHit {
    track: TrackId,
    clip: ClipId,
    kind: EnvelopeKind,
    /// `Some(index)` when the pointer is over a vertex; `None` when it is only
    /// near the line segment.
    vertex: Option<usize>,
    /// Clip-local position under the pointer.
    position: f64,
    /// Envelope value at [`Self::position`] (the value a click should insert).
    value: f32,
}

/// Envelope grab captured on press, before egui's drag threshold fires.
///
/// Pressing a vertex always wins over moving/trimming the clip; pressing a line
/// starts an "insert then drag" gesture instead of dragging the clip body.
#[derive(Debug, Clone)]
struct PendingEnvelopeGrab {
    track: TrackId,
    clip: ClipId,
    kind: EnvelopeKind,
    vertex: Option<usize>,
    position: f64,
    value: f32,
}

/// In-progress envelope vertex drag. The project is only touched on release,
/// so the whole gesture is a single undo entry.
#[derive(Debug, Clone)]
struct ClipEnvelopeDrag {
    track: TrackId,
    clip: ClipId,
    kind: EnvelopeKind,
    index: usize,
    original_volume: Vec<EnvelopePoint>,
    original_pan: Vec<EnvelopePoint>,
    preview_volume: Vec<EnvelopePoint>,
    preview_pan: Vec<EnvelopePoint>,
}

impl ClipEnvelopeDrag {
    fn preview(&self) -> (&[EnvelopePoint], &[EnvelopePoint]) {
        (&self.preview_volume, &self.preview_pan)
    }
}

impl EnvelopeHit {
    fn to_grab(self) -> PendingEnvelopeGrab {
        PendingEnvelopeGrab {
            track: self.track,
            clip: self.clip,
            kind: self.kind,
            vertex: self.vertex,
            position: self.position,
            value: self.value,
        }
    }
}

impl DragState {
    /// Recomputes the live preview from the pointer delta in samples.
    fn apply_delta(&mut self, delta: i64) {
        match self.kind {
            DragKind::Move => {
                self.preview_start = (self.original_start + delta).max(0);
                self.preview_offset = self.original_offset;
                self.preview_duration = self.original_duration;
            }
            DragKind::TrimStart => {
                let new_start = (self.original_start + delta)
                    .clamp(0, self.original_start + self.original_duration - 1);
                let shift = new_start - self.original_start;
                self.preview_start = new_start;
                self.preview_offset = if self.target == DragTarget::Midi {
                    0
                } else {
                    (self.original_offset + shift).max(0)
                };
                self.preview_duration = (self.original_duration - shift).max(1);
            }
            DragKind::TrimEnd => {
                let new_end = (self.original_start + self.original_duration + delta)
                    .max(self.original_start + 1);
                self.preview_duration = new_end - self.original_start;
            }
        }
    }
}

/// In-progress header resize. The project is only touched when the pointer is
/// released (a single undo entry); while dragging, the widget renders the
/// preview height and the following tracks are shifted accordingly.
#[derive(Debug, Clone, Copy)]
struct TrackResizeState {
    track: TrackId,
    pointer_start_y: f32,
    original_height: f32,
    preview_height: f32,
}

/// In-progress Alt+wheel waveform amplitude gesture. The project is only
/// touched once the wheel burst settles (or the gesture is preempted), so a
/// single undo entry is created per gesture.
#[derive(Debug, Clone, Copy)]
struct WaveformScaleState {
    track: TrackId,
    original_scale: f32,
    preview_scale: f32,
    last_event_time: f64,
}

/// In-progress scrollbar thumb drag (vertical or horizontal). `grab_offset`
/// is the distance between the pointer and the thumb leading edge when the
/// drag started, so the thumb does not jump to the cursor.
#[derive(Debug, Clone, Copy)]
struct ScrollbarDragState {
    grab_offset: f32,
}

/// Wheel idle time after which a waveform amplitude gesture is committed.
const WAVEFORM_SCALE_SETTLE_SECONDS: f64 = 0.35;
/// Exponential growth applied per point of vertical wheel scroll.
const WAVEFORM_SCALE_PER_POINT: f32 = 0.005;

fn scaled_waveform_value(current: f32, wheel_delta: f32) -> f32 {
    // Cap the exponent so extreme wheel deltas still clamp instead of
    // overflowing to infinity (which `clamp_waveform_scale` treats as invalid).
    let exponent = (wheel_delta * WAVEFORM_SCALE_PER_POINT).clamp(-10.0, 10.0);
    clamp_waveform_scale(current * exponent.exp())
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
    /// Clip grab decided on pointer press, waiting for egui's drag threshold.
    pending_grab: Option<PendingClipGrab>,
    /// Live clip envelope vertex drag, if any.
    envelope_drag: Option<ClipEnvelopeDrag>,
    /// Envelope grab decided on pointer press, waiting for egui's drag
    /// threshold.
    pending_envelope: Option<PendingEnvelopeGrab>,
    /// Live header resize gesture, if any.
    track_resize: Option<TrackResizeState>,
    /// Live Alt+wheel waveform amplitude gesture, if any.
    waveform_scale: Option<WaveformScaleState>,
    /// Live vertical scrollbar thumb drag, if any.
    scrollbar_drag: Option<ScrollbarDragState>,
    /// Live horizontal scrollbar thumb drag, if any.
    hscrollbar_drag: Option<ScrollbarDragState>,
    /// Whether the timeline had keyboard focus at the end of the last frame.
    /// The application uses it to avoid stealing Home from the timeline.
    pub has_keyboard_focus: bool,
    pub last_visible_seconds: f64,
    last_lane_left: f32,
    /// Persisted checkbox state for the add-track popup.
    pub add_after_selected: bool,
    /// Set by the Ctrl+T shortcut to open the add-track popup.
    pub open_add_menu: bool,
    /// Target of the context menu opened by the latest right-click.
    context_menu_target: Option<ContextMenuTarget>,
    /// Sample position of the latest right-click (used for "Add MIDI clip here").
    context_menu_sample: i64,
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
            pending_grab: None,
            envelope_drag: None,
            pending_envelope: None,
            track_resize: None,
            waveform_scale: None,
            scrollbar_drag: None,
            hscrollbar_drag: None,
            has_keyboard_focus: false,
            last_visible_seconds: 10.0,
            last_lane_left: HEADER_WIDTH,
            add_after_selected: false,
            open_add_menu: false,
            context_menu_target: None,
            context_menu_sample: 0,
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
        self.drag.is_some() || self.envelope_drag.is_some()
    }

    /// Height used to paint and hit-test a track, honouring a live resize.
    fn track_height(&self, track: &klyntone_core::Track) -> f32 {
        match self.track_resize {
            Some(resize) if resize.track == track.id => resize.preview_height,
            _ => clamp_track_height(track.height),
        }
    }

    fn begin_track_resize(&mut self, track: TrackId, pointer_y: f32, height: f32) {
        let height = clamp_track_height(height);
        self.track_resize = Some(TrackResizeState {
            track,
            pointer_start_y: pointer_y,
            original_height: height,
            preview_height: height,
        });
    }

    fn update_track_resize(&mut self, pointer_y: f32) {
        if let Some(resize) = self.track_resize.as_mut() {
            resize.preview_height =
                clamp_track_height(resize.original_height + (pointer_y - resize.pointer_start_y));
        }
    }

    /// Ends the gesture, returning a single action to persist the final height.
    fn finish_track_resize(&mut self) -> Option<TimelineAction> {
        let resize = self.track_resize.take()?;
        if (resize.preview_height - resize.original_height).abs() < 0.5 {
            return None;
        }
        Some(TimelineAction::ResizeTrack {
            track: resize.track,
            height: resize.preview_height,
        })
    }

    /// Waveform amplitude used for painting, including the live gesture
    /// preview. Falls back to the persisted (and clamped) value.
    fn track_waveform_scale(&self, track: &klyntone_core::Track) -> f32 {
        match self.waveform_scale {
            Some(gesture) if gesture.track == track.id => gesture.preview_scale,
            _ => clamp_waveform_scale(track.waveform_scale),
        }
    }

    /// Starts or extends the Alt+wheel gesture with a vertical wheel delta.
    fn adjust_waveform_scale(&mut self, track: &klyntone_core::Track, wheel_delta: f32, now: f64) {
        if wheel_delta.abs() < f32::EPSILON {
            return;
        }
        match self.waveform_scale.as_mut() {
            Some(gesture) if gesture.track == track.id => {
                gesture.preview_scale = scaled_waveform_value(gesture.preview_scale, wheel_delta);
                gesture.last_event_time = now;
            }
            _ => {
                let original_scale = clamp_waveform_scale(track.waveform_scale);
                self.waveform_scale = Some(WaveformScaleState {
                    track: track.id,
                    original_scale,
                    preview_scale: scaled_waveform_value(original_scale, wheel_delta),
                    last_event_time: now,
                });
            }
        }
    }

    /// Ends the gesture immediately, returning the action to persist it.
    fn take_waveform_scale_action(&mut self) -> Option<TimelineAction> {
        let gesture = self.waveform_scale.take()?;
        if (gesture.preview_scale - gesture.original_scale).abs() < 0.002 {
            return None;
        }
        Some(TimelineAction::SetWaveformScale {
            track: gesture.track,
            scale: gesture.preview_scale,
        })
    }

    /// Emits the pending action once the wheel has been idle long enough.
    fn settle_waveform_scale(&mut self, now: f64) -> Option<TimelineAction> {
        let gesture = self.waveform_scale?;
        if now - gesture.last_event_time < WAVEFORM_SCALE_SETTLE_SECONDS {
            return None;
        }
        self.take_waveform_scale_action()
    }

    fn cancel_waveform_scale(&mut self) {
        self.waveform_scale = None;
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

        painter.rect_filled(rect, CornerRadius::ZERO, palette::N2);
        let layout = TimelineLayout::for_rect(rect);
        let ruler_rect = layout.ruler;
        let body_rect = layout.body;
        let lanes_rect = layout.lanes;
        let headers_rect = layout.headers;
        let add_footer_rect = layout.add_footer;

        if lanes_rect.width() <= 10.0 || body_rect.height() <= 10.0 {
            return TimelineResponse { actions };
        }

        let visible_seconds =
            lanes_rect.width() as f64 / self.state.pixels_per_second.max(1.0) as f64;
        self.state.last_visible_seconds = visible_seconds;
        let total_seconds = (self.project.duration_samples().max(1) as f64 / sample_rate as f64)
            .max(visible_seconds);
        self.state.scroll_seconds =
            clamp_horizontal_scroll(self.state.scroll_seconds, total_seconds, visible_seconds);

        let total_track_height: f32 = self
            .project
            .tracks
            .iter()
            .map(|t| self.state.track_height(t))
            .sum();
        self.state.scroll_y =
            clamp_vertical_scroll(self.state.scroll_y, total_track_height, body_rect.height());
        let vscroll = vertical_scrollbar(
            lanes_rect,
            total_track_height,
            body_rect.height(),
            self.state.scroll_y,
        );

        // Clicking or dragging the timeline makes it the keyboard target so
        // PageUp/PageDown/Home/End reach the track list. We avoid requesting
        // egui focus so the piano roll keeps its shortcuts.
        if response.is_pointer_button_down_on() || response.clicked() || response.drag_started() {
            self.state.has_keyboard_focus = true;
        } else if ui.ctx().input(|input| input.pointer.any_click()) && !response.contains_pointer()
        {
            self.state.has_keyboard_focus = false;
        }
        if ui.ctx().text_edit_focused() {
            self.state.has_keyboard_focus = false;
        }

        if self.state.follow_playhead && self.playhead > 0 {
            let playhead_seconds = self.playhead as f64 / sample_rate as f64;
            if playhead_seconds < self.state.scroll_seconds
                || playhead_seconds > self.state.scroll_seconds + visible_seconds * 0.92
            {
                self.state.scroll_seconds = (playhead_seconds - visible_seconds * 0.25).max(0.0);
            }
        }

        // Footer layout: the readout keeps the left side and the horizontal
        // scrollbar takes the remaining space, so the text stays readable.
        let footer_rect = Rect::from_min_max(
            pos2(rect.left(), rect.bottom() - SCROLLBAR_HEIGHT),
            rect.max,
        );
        let timecode = format_timecode(self.playhead, sample_rate);
        let pps_str = (self.state.pixels_per_second.round() as i64).to_string();
        let tracks_str = self.project.tracks.len().to_string();
        let footer_text = tr_fmt(
            TextKey::UiTimelineFooterInfo,
            &[
                ("timecode", &timecode),
                ("pps", &pps_str),
                ("tracks", &tracks_str),
            ],
        );
        let footer_galley = painter.layout_no_wrap(footer_text, font_ui(11.0), palette::N7);
        let footer_text_left = footer_rect.left() + 8.0;
        let footer_text_right = footer_text_left + footer_galley.size().x;
        let footer_tail = if self.recording { 28.0 } else { 8.0 };
        let hscroll_channel = Rect::from_min_max(
            pos2(
                footer_text_right + HSCROLL_TEXT_GAP,
                footer_rect.top() + HSCROLL_INSET,
            ),
            pos2(
                footer_rect.right() - footer_tail,
                footer_rect.bottom() - HSCROLL_INSET,
            ),
        );
        let hscroll = horizontal_scrollbar(
            hscroll_channel,
            total_seconds,
            visible_seconds,
            self.state.scroll_seconds,
        );

        let lane_left = lanes_rect.left();
        let input_scroll = self.state.scroll_seconds;
        let input_pps = self.state.pixels_per_second;
        let x_to_time =
            move |x: f32| -> f64 { input_scroll + ((x - lane_left) / input_pps.max(1.0)) as f64 };

        self.state.last_lane_left = lane_left;

        // Track context menu target: remember what the latest right-click hit so
        // the menu content can be built when egui opens the popup.
        if response.secondary_clicked() {
            if let Some(pointer) = response.interact_pointer_pos()
                && body_rect.contains(pointer)
                && !vscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer))
            {
                if let Some(hit) = self.hit_test_envelope(pointer, lanes_rect)
                    && hit.vertex.is_some()
                    && let Some(action) = self.envelope_click_action(hit, true)
                {
                    self.select_envelope_clip(hit.track, hit.clip, &mut actions);
                    self.state.context_menu_target = None;
                    actions.push(action);
                } else if let Some(track_id) = self.hit_test_track(pointer, body_rect) {
                    self.state.context_menu_target = Some(ContextMenuTarget::Track(track_id));
                    let click_sample = if pointer.x >= lanes_rect.left() {
                        let raw = (x_to_time(pointer.x) * sample_rate as f64).round() as i64;
                        let clamped = raw.max(0);
                        if self.state.snap_enabled {
                            let grid = beat_grid_samples(
                                self.project.tempo.bpm,
                                sample_rate,
                                self.state.snap_division.max(1),
                            );
                            snap_samples(clamped, grid)
                        } else {
                            clamped
                        }
                    } else {
                        self.playhead.max(0)
                    };
                    self.state.context_menu_sample = click_sample;
                    self.state.selected_track = Some(track_id);
                    actions.push(TimelineAction::SelectTrack(Some(track_id)));
                    if let Some((clip_track, clip_id)) = self.hit_test_clip(pointer, lanes_rect) {
                        self.state.selected_clip = Some((clip_track, clip_id));
                        self.state.selected_midi = None;
                        actions.push(TimelineAction::SelectClip(Some((clip_track, clip_id))));
                        actions.push(TimelineAction::SelectMidiClip(None));
                    } else if let Some((midi_track, midi_id)) =
                        self.hit_test_midi_clip(pointer, lanes_rect)
                    {
                        self.state.selected_midi = Some((midi_track, midi_id));
                        self.state.selected_clip = None;
                        actions.push(TimelineAction::SelectMidiClip(Some((midi_track, midi_id))));
                        actions.push(TimelineAction::SelectClip(None));
                    }
                } else {
                    self.state.context_menu_target = Some(ContextMenuTarget::Empty);
                }
            } else {
                self.state.context_menu_target = None;
            }
        }

        // ---------------------------------------------------------------- input
        let pointer_over_add_footer = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pointer| add_footer_rect.is_some_and(|footer| footer.contains(pointer)));
        if !pointer_over_add_footer {
            self.handle_input(
                ui,
                &response,
                ruler_rect,
                lanes_rect,
                headers_rect,
                body_rect,
                sample_rate,
                total_track_height,
                vscroll,
                hscroll,
                total_seconds,
                visible_seconds,
                &x_to_time,
                &mut actions,
            );
        }

        // Recompute after input so the thumb follows a wheel/drag in the same
        // frame and so live resize previews keep the range in sync.
        let total_track_height: f32 = self
            .project
            .tracks
            .iter()
            .map(|t| self.state.track_height(t))
            .sum();
        let max_scroll_y = vertical_scroll_max(total_track_height, body_rect.height());
        self.state.scroll_y =
            clamp_vertical_scroll(self.state.scroll_y, total_track_height, body_rect.height());
        let vscroll = vertical_scrollbar(
            lanes_rect,
            total_track_height,
            body_rect.height(),
            self.state.scroll_y,
        );
        let visible_after =
            lanes_rect.width() as f64 / self.state.pixels_per_second.max(1.0) as f64;
        let total_after =
            (self.project.duration_samples().max(1) as f64 / sample_rate as f64).max(visible_after);
        self.state.scroll_seconds =
            clamp_horizontal_scroll(self.state.scroll_seconds, total_after, visible_after);
        let hscroll = horizontal_scrollbar(
            hscroll_channel,
            total_after,
            visible_after,
            self.state.scroll_seconds,
        );

        // Show the vertical resize cursor over a header bottom edge (and keep
        // it while the resize drag is in progress).
        let resize_hovered = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pointer| self.hit_test_track_resize(pointer, body_rect).is_some());
        if resize_hovered || self.state.track_resize.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }

        // Horizontal resize cursor over clip edges, and while trimming.
        let clip_edge_hovered = ui.ctx().pointer_hover_pos().is_some_and(|pointer| {
            self.hit_test_any_clip_edge(pointer, lanes_rect).is_some()
                && !vscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer))
        });
        let trimming = self
            .state
            .drag
            .is_some_and(|drag| matches!(drag.kind, DragKind::TrimStart | DragKind::TrimEnd));
        if clip_edge_hovered || trimming {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else {
            let moving_clip = self
                .state
                .drag
                .is_some_and(|drag| drag.kind == DragKind::Move);
            let dragging_envelope = self.state.envelope_drag.is_some();
            if moving_clip || dragging_envelope {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                let clip_body_hovered = ui.ctx().pointer_hover_pos().is_some_and(|pointer| {
                    lanes_rect.contains(pointer)
                        && !vscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer))
                        && (self.hit_test_clip(pointer, lanes_rect).is_some()
                            || self.hit_test_midi_clip(pointer, lanes_rect).is_some())
                });
                if clip_body_hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
            }
        }

        // Grab cursor over the vertical scrollbar.
        if vscroll.is_some_and(|scrollbar| {
            ui.ctx()
                .pointer_hover_pos()
                .is_some_and(|pointer| scrollbar.channel.contains(pointer))
        }) {
            let cursor = if self.state.scrollbar_drag.is_some() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            };
            ui.ctx().set_cursor_icon(cursor);
        }

        // Grab cursor over the footer's horizontal scrollbar, including while
        // a thumb drag is in progress (the pointer may leave the channel).
        if self.state.hscrollbar_drag.is_some()
            || hscroll.is_some_and(|scrollbar| {
                ui.ctx()
                    .pointer_hover_pos()
                    .is_some_and(|pointer| scrollbar.channel.contains(pointer))
            })
        {
            let cursor = if self.state.hscrollbar_drag.is_some() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            };
            ui.ctx().set_cursor_icon(cursor);
        }

        let scroll = self.state.scroll_seconds;
        let pps = self.state.pixels_per_second;
        let time_to_x =
            move |seconds: f64| -> f32 { lane_left + ((seconds - scroll) * pps as f64) as f32 };
        let sample_to_x =
            move |sample: i64| -> f32 { time_to_x(sample as f64 / sample_rate as f64) };

        // --------------------------------------------------------------- ruler
        painter.rect_filled(ruler_rect, CornerRadius::ZERO, palette::N0);
        painter.line_segment(
            [
                pos2(ruler_rect.left(), ruler_rect.bottom()),
                pos2(ruler_rect.right(), ruler_rect.bottom()),
            ],
            Stroke::new(1.0, palette::N4),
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
        painter.rect_filled(headers_rect, CornerRadius::ZERO, palette::N2);
        painter.line_segment(
            [
                pos2(headers_rect.right(), headers_rect.top()),
                pos2(headers_rect.right(), headers_rect.bottom()),
            ],
            Stroke::new(1.0, palette::N5),
        );

        let mut y = body_rect.top() - self.state.scroll_y;
        let mut visible_tracks = Vec::new();
        for (index, track) in self.project.tracks.iter().enumerate() {
            let height = self.state.track_height(track);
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

        // Update active clip drag BEFORE painting so there is zero 1-frame lag
        // and no ghost image at the previous position on release.
        let drag_releasing = response.drag_stopped();
        if (response.dragged() || drag_releasing)
            && let Some(drag) = self.state.drag.as_mut()
            && let Some(pointer) = response.interact_pointer_pos()
        {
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
            drag.apply_delta(delta);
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
                    !drag_releasing,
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
                    !drag_releasing,
                );
            }
        }

        // Brief readout while Alt+wheel is changing a waveform's amplitude.
        if let Some(gesture) = self.state.waveform_scale
            && let Some((_, _, _, _, lane_rect, _)) = visible_tracks
                .iter()
                .find(|(_, track_id, ..)| *track_id == gesture.track)
        {
            let badge = Rect::from_min_size(
                pos2(lane_rect.right() - 104.0, lane_rect.top() + 5.0),
                vec2(98.0, 19.0),
            );
            painter.rect_filled(
                badge,
                CornerRadius::same(4),
                with_opacity(palette::N0, 0.75),
            );
            let scale_str = format!("{:.1}", gesture.preview_scale);
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                tr_fmt(
                    TextKey::UiTimelineWaveformScaleBadge,
                    &[("scale", &scale_str)],
                ),
                font_ui(11.0),
                palette::N9,
            );
        }

        // -------------------------------------------------------------- playhead
        let playhead_x = sample_to_x(self.playhead);
        if playhead_x >= lanes_rect.left() - 1.0 && playhead_x <= lanes_rect.right() + 1.0 {
            painter.line_segment(
                [
                    pos2(playhead_x, ruler_rect.top()),
                    pos2(playhead_x, body_rect.bottom()),
                ],
                Stroke::new(1.5, palette::REC),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    pos2(playhead_x - 4.0, ruler_rect.top()),
                    pos2(playhead_x + 4.0, ruler_rect.top()),
                    pos2(playhead_x, ruler_rect.top() + 8.0),
                ],
                palette::REC,
                Stroke::NONE,
            ));
        }

        // -------------------------------------------------- vertical scrollbar
        if let Some(scrollbar) = vscroll {
            let pointer = ui.ctx().pointer_hover_pos();
            let hovered = pointer.is_some_and(|pointer| scrollbar.channel.contains(pointer));
            let dragging = self.state.scrollbar_drag.is_some();
            painter.rect_filled(
                scrollbar.channel,
                CornerRadius::same(5),
                if hovered || dragging {
                    with_opacity(palette::N0, 0.55)
                } else {
                    with_opacity(palette::N0, 0.35)
                },
            );
            let thumb_color = if dragging {
                palette::A500
            } else if hovered {
                palette::N7
            } else {
                palette::N7.gamma_multiply(0.6)
            };
            painter.rect_filled(scrollbar.thumb, CornerRadius::same(5), thumb_color);
            if hovered || dragging {
                let percent = if max_scroll_y > 0.0 {
                    self.state.scroll_y / max_scroll_y * 100.0
                } else {
                    100.0
                };
                let remaining = (max_scroll_y - self.state.scroll_y).max(0.0);
                let percent_str = format!("{percent:.0}");
                let remaining_str = format!("{remaining:.0}");
                let galley = painter.layout_no_wrap(
                    tr_fmt(
                        TextKey::UiTimelineVscrollBadge,
                        &[("percent", &percent_str), ("remaining", &remaining_str)],
                    ),
                    font_data(10.0),
                    palette::N9,
                );
                let size = galley.size();
                let max_badge_top = (lanes_rect.bottom() - size.y - 6.0).max(lanes_rect.top());
                let badge = Rect::from_min_size(
                    pos2(
                        (scrollbar.channel.left() - size.x - 18.0).max(lanes_rect.left() + 4.0),
                        (scrollbar.thumb.center().y - size.y * 0.5 - 3.0)
                            .clamp(lanes_rect.top(), max_badge_top),
                    ),
                    size + vec2(8.0, 6.0),
                );
                painter.rect_filled(
                    badge,
                    CornerRadius::same(4),
                    with_opacity(palette::N0, 0.85),
                );
                painter.galley(badge.min + vec2(4.0, 3.0), galley, palette::N9);
            }
        }

        // -------------------------------------------------------------- empty UI
        if self.project.tracks.is_empty() {
            painter.text(
                pos2(lanes_rect.center().x, lanes_rect.center().y - 44.0),
                Align2::CENTER_CENTER,
                tr(TextKey::UiTimelineEmptyPrompt),
                font_ui_semibold(16.0),
                palette::N7,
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
                palette::A500.gamma_multiply(0.55)
            } else if empty_response.hovered() {
                palette::N4
            } else {
                palette::N3
            };
            painter.rect_filled(empty_button_rect, CornerRadius::same(radius::CONTROL), fill);
            painter.rect_stroke(
                empty_button_rect,
                CornerRadius::same(radius::CONTROL),
                Stroke::new(
                    1.0,
                    if empty_response.hovered() {
                        palette::A500
                    } else {
                        palette::N5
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
                palette::N9,
            );
            painter.text(
                pos2(
                    empty_button_rect.left() + 46.0,
                    empty_button_rect.center().y,
                ),
                Align2::LEFT_CENTER,
                tr(TextKey::UiTimelineEmptyAddAudioTrack),
                font_ui_medium(14.0),
                palette::N9,
            );
            if empty_response.clicked() {
                actions.push(TimelineAction::AddTrack {
                    kind: TrackKind::Audio,
                    after_selected: false,
                });
            }
        }

        // --------------------------------------------------- add-track footer
        // The footer lives below the track viewport (`TimelineLayout`), so it
        // never covers a track header or clips its metadata.
        if let Some(add_footer_rect) = add_footer_rect {
            let add_button_rect = Rect::from_center_size(
                add_footer_rect.center(),
                vec2(ADD_TRACK_BUTTON_SIZE, ADD_TRACK_BUTTON_SIZE),
            );
            let add_response = ui.interact(
                add_button_rect,
                ui.make_persistent_id("add_track_button"),
                Sense::click(),
            );
            let strip = Rect::from_min_max(
                add_footer_rect.left_top(),
                pos2(rect.right(), add_footer_rect.bottom()),
            );
            painter.rect_filled(strip, CornerRadius::ZERO, palette::N2);
            painter.line_segment(
                [strip.left_top(), strip.right_top()],
                Stroke::new(1.0, palette::N4),
            );
            painter.line_segment(
                [
                    pos2(add_footer_rect.right(), add_footer_rect.top()),
                    pos2(add_footer_rect.right(), add_footer_rect.bottom()),
                ],
                Stroke::new(1.0, palette::N5),
            );
            painter.text(
                pos2(add_footer_rect.right() + 12.0, add_footer_rect.center().y),
                Align2::LEFT_CENTER,
                tr(TextKey::UiTimelineAddTrackLabel),
                font_ui_medium(12.0),
                palette::N7,
            );
            let fill = if add_response.is_pointer_button_down_on() {
                palette::A500.gamma_multiply(0.55)
            } else if add_response.hovered() {
                palette::N4
            } else {
                palette::N3
            };
            painter.rect_filled(add_button_rect, CornerRadius::same(radius::CONTROL), fill);
            painter.rect_stroke(
                add_button_rect,
                CornerRadius::same(radius::CONTROL),
                Stroke::new(
                    1.0,
                    if add_response.hovered() {
                        palette::A500
                    } else {
                        palette::N5
                    },
                ),
                StrokeKind::Inside,
            );
            paint_icon(
                &painter,
                &self.icons.plus,
                Rect::from_center_size(add_button_rect.center(), vec2(16.0, 16.0)),
                palette::N9,
            );
            add_response
                .clone()
                .on_hover_text(tr(TextKey::UiTimelineAddTrackTooltip));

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
        painter.rect_filled(footer_rect, CornerRadius::ZERO, palette::N0);
        painter.galley(
            pos2(
                footer_text_left,
                footer_rect.center().y - footer_galley.size().y * 0.5,
            ),
            footer_galley,
            palette::N7,
        );
        if let Some(scrollbar) = hscroll {
            let pointer = ui.ctx().pointer_hover_pos();
            let hovered = pointer.is_some_and(|pointer| scrollbar.channel.contains(pointer));
            let dragging = self.state.hscrollbar_drag.is_some();
            painter.rect_filled(
                scrollbar.channel,
                CornerRadius::same(4),
                if hovered || dragging {
                    palette::N4
                } else {
                    palette::N3
                },
            );
            let thumb_color = if dragging {
                palette::A500
            } else if hovered {
                palette::N7
            } else {
                palette::N7.gamma_multiply(0.55)
            };
            painter.rect_filled(scrollbar.thumb, CornerRadius::same(4), thumb_color);
        }
        if self.recording {
            let icon_rect = Rect::from_center_size(
                pos2(footer_rect.right() - 16.0, footer_rect.center().y),
                vec2(10.0, 10.0),
            );
            paint_icon(&painter, &self.icons.record, icon_rect, palette::REC);
        }

        // ------------------------------------------------------- context menu
        if let Some(target) = self.state.context_menu_target {
            let project = self.project;
            let selected_clip = self.state.selected_clip;
            response.context_menu(|ui| match target {
                ContextMenuTarget::Track(track_id) => {
                    let Some(track) = project.track(track_id) else {
                        return;
                    };
                    let index = project.track_index(track_id).unwrap_or(0);
                    let clip = selected_clip
                        .filter(|(selected_track, _)| *selected_track == track_id)
                        .map(|(_, clip)| clip)
                        .or_else(|| track.clips.first().map(|clip| clip.id));
                    let bar_samples =
                        beat_grid_samples(project.tempo.bpm, project.sample_rate.max(1), 1)
                            .saturating_mul(project.tempo.time_sig_num.max(1) as i64);
                    let default_midi_duration = bar_samples.saturating_mul(4).max(1);
                    track_context_menu_ui(
                        ui,
                        track,
                        index > 0,
                        index + 1 < project.tracks.len(),
                        clip,
                        self.state.context_menu_sample,
                        default_midi_duration,
                        &mut actions,
                    );
                }
                ContextMenuTarget::Empty => empty_context_menu_ui(ui, &mut actions),
            });
        }

        // Keep the graph responsive while the transport is running.
        if self.recording {
            ui.ctx().request_repaint();
        }

        // Commit an Alt+wheel amplitude gesture after a short idle period so a
        // burst of wheel events becomes a single undo entry.
        if self.state.waveform_scale.is_some() {
            let now = ui.input(|input| input.time);
            match self.state.settle_waveform_scale(now) {
                Some(action) => actions.push(action),
                None => ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50)),
            }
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
        total_track_height: f32,
        vscroll: Option<VScrollbar>,
        hscroll: Option<HScrollbar>,
        total_seconds: f64,
        visible_seconds: f64,
        x_to_time: &impl Fn(f32) -> f64,
        actions: &mut Vec<TimelineAction>,
    ) {
        let body_height = body_rect.height();
        let total_track_height = total_track_height.max(0.0);
        let max_scroll_y = vertical_scroll_max(total_track_height, body_height);
        if response.hovered() {
            let (scroll, modifiers, zoom_delta) =
                ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.zoom_delta()));
            let over_hscroll = hscroll.is_some_and(|bar| {
                response
                    .hover_pos()
                    .is_some_and(|pointer| bar.channel.contains(pointer))
            });
            let plain_wheel = !modifiers.alt && !modifiers.ctrl && !modifiers.command;
            if over_hscroll && plain_wheel {
                // Trackpad horizontal swipes and vertical wheel over the bar
                // both move the timeline horizontally so the bar itself feels
                // like a scroll surface.
                let delta = if scroll.x.abs() > 0.0 {
                    scroll.x
                } else {
                    scroll.y
                };
                if delta.abs() > 0.0 {
                    let delta_seconds = delta as f64 / self.state.pixels_per_second.max(1.0) as f64;
                    self.state.scroll_seconds = clamp_horizontal_scroll(
                        self.state.scroll_seconds - delta_seconds,
                        total_seconds,
                        visible_seconds,
                    );
                    self.state.follow_playhead = false;
                }
            } else if modifiers.alt && !modifiers.ctrl && !modifiers.command {
                // Alt+wheel over the clips area changes the drawing amplitude
                // of that track's waveform (never the audio itself).
                if scroll.y.abs() > 0.0
                    && let Some(pointer) = response.hover_pos()
                    && body_rect.contains(pointer)
                    && pointer.x >= lanes_rect.left()
                    && let Some(track) = self
                        .hit_test_track(pointer, body_rect)
                        .and_then(|track_id| self.project.track(track_id))
                {
                    if self
                        .state
                        .waveform_scale
                        .is_some_and(|gesture| gesture.track != track.id)
                        && let Some(action) = self.state.take_waveform_scale_action()
                    {
                        actions.push(action);
                    }
                    let now = ui.input(|input| input.time);
                    self.state.adjust_waveform_scale(track, scroll.y, now);
                }
            } else if modifiers.ctrl || modifiers.command {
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
                self.state.scroll_seconds = clamp_horizontal_scroll(
                    self.state.scroll_seconds - delta_seconds,
                    total_seconds,
                    visible_seconds,
                );
                self.state.follow_playhead = false;
            } else if scroll.y.abs() > 0.0 {
                self.state.scroll_y = scroll_y_after_wheel(
                    self.state.scroll_y,
                    scroll.y,
                    total_track_height,
                    body_height,
                );
            }
        }

        // Vertical track scrolling from the keyboard. Only while the timeline
        // is the active target and no text field is capturing keys, so the
        // piano roll and text edits keep PageUp/PageDown/Home/End.
        if self.state.has_keyboard_focus && !ui.ctx().text_edit_focused() {
            let (page_up, page_down, home, end) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::PageUp),
                    input.key_pressed(egui::Key::PageDown),
                    input.key_pressed(egui::Key::Home),
                    input.key_pressed(egui::Key::End),
                )
            });
            let page = body_height.max(1.0);
            if page_up {
                self.state.scroll_y = scroll_y_after_page(
                    self.state.scroll_y,
                    -page,
                    total_track_height,
                    body_height,
                );
            }
            if page_down {
                self.state.scroll_y =
                    scroll_y_after_page(self.state.scroll_y, page, total_track_height, body_height);
            }
            if home {
                self.state.scroll_y = 0.0;
            }
            if end {
                self.state.scroll_y = max_scroll_y;
            }

            // Horizontal jumps for the timeline. Alt+Left/Right go to the
            // project start/end and Ctrl+Home/Ctrl+End mirror them, so the
            // plain Home/End above stay dedicated to the vertical track list.
            let (go_start, go_end) = ui.input(|input| {
                let alt = input.modifiers.alt;
                let ctrl = input.modifiers.ctrl || input.modifiers.command;
                (
                    (alt && input.key_pressed(egui::Key::ArrowLeft))
                        || (ctrl && input.key_pressed(egui::Key::Home)),
                    (alt && input.key_pressed(egui::Key::ArrowRight))
                        || (ctrl && input.key_pressed(egui::Key::End)),
                )
            });
            if go_start {
                self.state.scroll_seconds = 0.0;
                self.state.follow_playhead = false;
            }
            if go_end {
                self.state.scroll_seconds = horizontal_scroll_max(total_seconds, visible_seconds);
                self.state.follow_playhead = false;
            }
        }

        // Vertical scrollbar: press on the thumb starts a drag, pressing the
        // channel jumps one page towards the click.
        if let Some(scrollbar) = vscroll {
            if let Some(pointer) = response.interact_pointer_pos() {
                let primary_pressed = ui.input(|input| input.pointer.primary_pressed());
                if primary_pressed {
                    if scrollbar.thumb.contains(pointer) {
                        self.state.scrollbar_drag = Some(ScrollbarDragState {
                            grab_offset: pointer.y - scrollbar.thumb.top(),
                        });
                    } else if scrollbar.channel.contains(pointer) {
                        let page = body_height.max(1.0);
                        let delta = if pointer.y < scrollbar.thumb.top() {
                            -page
                        } else {
                            page
                        };
                        self.state.scroll_y = scroll_y_after_page(
                            self.state.scroll_y,
                            delta,
                            total_track_height,
                            body_height,
                        );
                    }
                }
                if self.state.scrollbar_drag.is_some() {
                    let grab_offset = self
                        .state
                        .scrollbar_drag
                        .map(|drag| drag.grab_offset)
                        .unwrap_or(0.0);
                    self.state.scroll_y = scroll_from_thumb_top(
                        scrollbar.channel,
                        total_track_height,
                        body_height,
                        pointer.y - grab_offset,
                    );
                }
            }
        }

        // Horizontal scrollbar: press on the thumb starts a 1:1 drag and
        // pressing the channel jumps one visible page towards the click.
        if let Some(scrollbar) = hscroll {
            if let Some(pointer) = response.interact_pointer_pos() {
                let primary_pressed = ui.input(|input| input.pointer.primary_pressed());
                if primary_pressed {
                    if scrollbar.thumb.contains(pointer) {
                        self.state.hscrollbar_drag = Some(ScrollbarDragState {
                            grab_offset: pointer.x - scrollbar.thumb.left(),
                        });
                        self.state.follow_playhead = false;
                    } else if scrollbar.channel.contains(pointer) {
                        let page = visible_seconds.max(1.0);
                        let delta = if pointer.x < scrollbar.thumb.left() {
                            -page
                        } else {
                            page
                        };
                        self.state.scroll_seconds = scroll_seconds_after_page(
                            self.state.scroll_seconds,
                            delta,
                            total_seconds,
                            visible_seconds,
                        );
                        self.state.follow_playhead = false;
                    }
                }
                if let Some(drag) = self.state.hscrollbar_drag {
                    self.state.scroll_seconds = scroll_from_thumb_left(
                        scrollbar.channel,
                        total_seconds,
                        visible_seconds,
                        pointer.x - drag.grab_offset,
                    );
                    self.state.follow_playhead = false;
                }
            }
        }

        let pointer = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());

        // Seek by clicking or dragging in the ruler, or with the middle button
        // anywhere over the lanes.
        if let Some(pointer) = pointer {
            let in_ruler = pointer.y <= ruler_rect.bottom() && pointer.x >= lanes_rect.left();
            let over_scrollbar = vscroll
                .is_some_and(|scrollbar| scrollbar.channel.contains(pointer))
                || hscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer));
            let middle_drag = response.is_pointer_button_down_on()
                && ui.input(|i| i.pointer.middle_down())
                && !over_scrollbar;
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

        // Decide the clip drag kind while the button is still down on the
        // press position. egui only reports `drag_started` after a ~6 px
        // threshold, and by then the pointer has left the edge zone.
        if response.hovered()
            && ui.input(|input| input.pointer.primary_pressed())
            && let Some(pointer) = response.interact_pointer_pos()
            && pointer.y > ruler_rect.bottom()
            && lanes_rect.contains(pointer)
            && !vscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer))
        {
            let alt = ui.input(|input| input.modifiers.alt);
            let clip_grab = self.pending_clip_grab(pointer, lanes_rect);
            if let Some(hit) = self.hit_test_envelope(pointer, lanes_rect) {
                // Existing envelope vertices always win. A plain press on an
                // envelope line (no vertex) keeps `pending_grab` as a fallback
                // so a horizontal drag through the middle of the clip still
                // moves the clip, while a vertical drag edits the envelope.
                self.state.pending_grab = if hit.vertex.is_none() && !alt {
                    clip_grab
                } else {
                    None
                };
                self.state.pending_envelope = (!alt).then(|| hit.to_grab());
            } else {
                self.state.pending_grab = clip_grab;
                self.state.pending_envelope = None;
            }
        }

        if response.drag_started() {
            let pending_env = self.state.pending_envelope.take();
            let pending_clip = self.state.pending_grab.take();
            if let Some(env_grab) = pending_env {
                let horizontal_clip_move = env_grab.vertex.is_none()
                    && pending_clip.is_some()
                    && response.interact_pointer_pos().is_some_and(|pointer| {
                        let clip = pending_clip.unwrap();
                        let dx = (pointer.x - clip.press_x).abs();
                        let dy = (pointer.y - clip.press_y).abs();
                        dx > dy
                    });
                if horizontal_clip_move {
                    self.begin_clip_drag(pending_clip.unwrap(), actions);
                } else {
                    self.begin_envelope_drag(env_grab, actions);
                }
            } else if let Some(grab) = pending_clip {
                self.begin_clip_drag(grab, actions);
            } else if let Some(pointer) = response.interact_pointer_pos() {
                if pointer.x < lanes_rect.left() {
                    // Resize handle at the bottom edge of a track header.
                    if let Some(track_id) = self.hit_test_track_resize(pointer, body_rect) {
                        let height = self
                            .project
                            .track(track_id)
                            .map(|track| self.state.track_height(track))
                            .unwrap_or(MIN_TRACK_HEIGHT);
                        self.state.selected_track = Some(track_id);
                        actions.push(TimelineAction::SelectTrack(Some(track_id)));
                        self.state.begin_track_resize(track_id, pointer.y, height);
                    }
                }
            }
        }

        if response.dragged() {
            if self.state.track_resize.is_some() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    self.state.update_track_resize(pointer.y);
                }
            } else if self.state.envelope_drag.is_some() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    self.update_envelope_drag(pointer, lanes_rect);
                }
            } else if let Some(drag) = self.state.drag.as_mut() {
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
                    drag.apply_delta(delta);
                }
            }
        }

        if response.drag_stopped() {
            if let Some(action) = self.state.finish_track_resize() {
                actions.push(action);
            }
            if let Some(action) = self.finish_envelope_drag() {
                actions.push(action);
            }
            if let Some(drag) = self.state.drag.take() {
                ui.ctx().request_repaint();
                match (drag.target, drag.kind) {
                    (DragTarget::Audio, DragKind::Move) => {
                        if drag.preview_start != drag.original_start {
                            actions.push(TimelineAction::MoveClip {
                                track: drag.track,
                                clip: drag.clip,
                                new_start: drag.preview_start,
                            });
                        }
                    }
                    (DragTarget::Audio, DragKind::TrimStart) => {
                        if drag.preview_start != drag.original_start {
                            actions.push(TimelineAction::TrimClipStart {
                                track: drag.track,
                                clip: drag.clip,
                                new_start: drag.preview_start,
                            });
                        }
                    }
                    (DragTarget::Audio, DragKind::TrimEnd) => {
                        if drag.preview_duration != drag.original_duration {
                            actions.push(TimelineAction::TrimClipEnd {
                                track: drag.track,
                                clip: drag.clip,
                                new_end: drag.preview_start + drag.preview_duration,
                            });
                        }
                    }
                    (DragTarget::Midi, DragKind::TrimStart) => {
                        if drag.preview_start != drag.original_start {
                            actions.push(TimelineAction::TrimMidiClipStart {
                                track: drag.track,
                                clip: drag.clip,
                                new_start: drag.preview_start,
                            });
                        }
                    }
                    (DragTarget::Midi, DragKind::TrimEnd) => {
                        if drag.preview_duration != drag.original_duration {
                            actions.push(TimelineAction::TrimMidiClipEnd {
                                track: drag.track,
                                clip: drag.clip,
                                new_end: drag.preview_start + drag.preview_duration,
                            });
                        }
                    }
                    (DragTarget::Midi, DragKind::Move) => {
                        if drag.preview_start != drag.original_start {
                            actions.push(TimelineAction::MoveMidiClip {
                                track: drag.track,
                                clip: drag.clip,
                                new_start: drag.preview_start,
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
                } else if vscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer)) {
                    // The scrollbar handled this press.
                } else if hscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer)) {
                    // The horizontal scrollbar handled this press.
                } else if pointer.x >= lanes_rect.left() {
                    let alt = ui.input(|input| input.modifiers.alt);
                    if let Some(hit) = self.hit_test_envelope(pointer, lanes_rect) {
                        self.select_envelope_clip(hit.track, hit.clip, actions);
                        // A double click resets the line instead of adding a
                        // vertex; the reset is emitted by the double-click
                        // handler below.
                        if !response.double_clicked()
                            && let Some(action) = self.envelope_click_action(hit, alt)
                        {
                            actions.push(action);
                        }
                    } else if let Some((track_id, clip_id)) =
                        self.hit_test_clip(pointer, lanes_rect)
                    {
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
                let alt = ui.input(|input| input.modifiers.alt);
                if pointer.x >= lanes_rect.left()
                    && pointer.y > ruler_rect.bottom()
                    && !vscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer))
                    && !hscroll.is_some_and(|scrollbar| scrollbar.channel.contains(pointer))
                {
                    if let Some(hit) = self.hit_test_envelope(pointer, lanes_rect) {
                        // Double clicking an envelope line clears it back to
                        // neutral (the other envelope is preserved).
                        if hit.vertex.is_none() {
                            self.select_envelope_clip(hit.track, hit.clip, actions);
                            if let Some(action) = self.envelope_reset_action(hit) {
                                actions.push(action);
                            }
                        }
                    } else if alt {
                        // Alt+double click resets this track's waveform
                        // amplitude to the default 1.0x.
                        if let Some(track_id) = self.hit_test_track(pointer, body_rect) {
                            self.state.cancel_waveform_scale();
                            actions.push(TimelineAction::SetWaveformScale {
                                track: track_id,
                                scale: DEFAULT_WAVEFORM_SCALE,
                            });
                        }
                    } else if let Some((track_id, clip_id)) =
                        self.hit_test_clip(pointer, lanes_rect)
                    {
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
                    } else if let Some(track_id) = self.hit_test_track(pointer, body_rect)
                        && self
                            .project
                            .track(track_id)
                            .is_some_and(|t| t.kind == TrackKind::Instrument)
                    {
                        let raw =
                            (x_to_time(pointer.x) * sample_rate as f64).round().max(0.0) as i64;
                        let start = if self.state.snap_enabled {
                            let grid = beat_grid_samples(
                                self.project.tempo.bpm,
                                sample_rate,
                                self.state.snap_division.max(1),
                            );
                            snap_samples(raw, grid)
                        } else {
                            raw
                        };
                        let bar_samples =
                            beat_grid_samples(self.project.tempo.bpm, sample_rate.max(1), 1)
                                .saturating_mul(self.project.tempo.time_sig_num.max(1) as i64);
                        let duration = bar_samples.saturating_mul(4).max(1);
                        actions.push(TimelineAction::AddMidiClip {
                            track: track_id,
                            start,
                            duration,
                        });
                    }
                }
            }
        }

        // A press that never crosses egui's drag threshold must not leave a
        // stale grab behind for the next gesture.
        if ui.input(|input| input.pointer.any_released()) {
            self.state.pending_grab = None;
            self.state.pending_envelope = None;
            self.state.scrollbar_drag = None;
            self.state.hscrollbar_drag = None;
        }
    }

    fn hit_test_track(&self, pointer: Pos2, body_rect: Rect) -> Option<TrackId> {
        if !body_rect.contains(pointer) {
            return None;
        }
        let mut top = body_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = self.state.track_height(track);
            if pointer.y >= top && pointer.y < top + height {
                return Some(track.id);
            }
            top += height;
        }
        None
    }

    fn hit_test_track_header(&self, pointer: Pos2, body_rect: Rect) -> Option<TrackId> {
        if pointer.x >= self.state.last_lane_left || pointer.y < body_rect.top() {
            return None;
        }
        let mut top = body_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = self.state.track_height(track);
            if pointer.y >= top && pointer.y < top + height {
                return Some(track.id);
            }
            top += height;
        }
        None
    }

    /// Returns the track whose header bottom edge is under the pointer.
    fn hit_test_track_resize(&self, pointer: Pos2, body_rect: Rect) -> Option<TrackId> {
        if pointer.x >= self.state.last_lane_left
            || pointer.x < body_rect.left()
            || !body_rect.contains(pointer)
        {
            return None;
        }
        let mut top = body_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = self.state.track_height(track);
            let bottom = top + height;
            if pointer.y >= top + height * 0.5 && (pointer.y - bottom).abs() <= TRACK_RESIZE_GRAB {
                return Some(track.id);
            }
            top = bottom;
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
            let height = self.state.track_height(track);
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
            let height = self.state.track_height(track);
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
            let height = self.state.track_height(track);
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

    /// Captures what a press on the lanes would drag. Called on the press
    /// frame so the trim/move decision does not depend on how far the pointer
    /// moved before egui starts the drag.
    fn pending_clip_grab(&self, pointer: Pos2, lanes_rect: Rect) -> Option<PendingClipGrab> {
        if let Some((track_id, clip_id)) = self.hit_test_clip(pointer, lanes_rect) {
            let track = self.project.track(track_id)?;
            let clip = track.clip(clip_id)?;
            let kind = self
                .hit_test_clip_edge(pointer, track_id, clip_id)
                .unwrap_or(DragKind::Move);
            return Some(PendingClipGrab {
                kind,
                target: DragTarget::Audio,
                track: track_id,
                clip: clip_id,
                press_x: pointer.x,
                press_y: pointer.y,
                original_start: clip.start,
                original_offset: clip.offset,
                original_duration: clip.duration,
            });
        }
        if let Some((track_id, clip_id)) = self.hit_test_midi_clip(pointer, lanes_rect) {
            let track = self.project.track(track_id)?;
            let clip = track.midi_clip(clip_id)?;
            let kind = self
                .hit_test_midi_clip_edge(pointer, track_id, clip_id)
                .unwrap_or(DragKind::Move);
            return Some(PendingClipGrab {
                kind,
                target: DragTarget::Midi,
                track: track_id,
                clip: clip_id,
                press_x: pointer.x,
                press_y: pointer.y,
                original_start: clip.start,
                original_offset: 0,
                original_duration: clip.duration,
            });
        }
        None
    }

    /// Returns the lane rectangle of a track inside `lanes_rect`.
    fn lane_rect_for_track(&self, track_id: TrackId, lanes_rect: Rect) -> Option<Rect> {
        let mut top = lanes_rect.top() - self.state.scroll_y;
        for track in &self.project.tracks {
            let height = self.state.track_height(track);
            if track.id == track_id {
                return Some(Rect::from_min_max(
                    pos2(lanes_rect.left(), top),
                    pos2(lanes_rect.right(), top + height),
                ));
            }
            top += height;
        }
        None
    }

    /// Screen rectangle of a clip, matching what [`Self::paint_clip`] draws.
    fn clip_rect_for_clip(&self, track_id: TrackId, clip: &Clip, lanes_rect: Rect) -> Option<Rect> {
        let lane_rect = self.lane_rect_for_track(track_id, lanes_rect)?;
        let (start, _offset, duration) = self.preview_values(track_id, clip);
        Some(clip_rect_from_bounds(
            self.sample_x(start),
            self.sample_x(start + duration),
            lane_rect,
        ))
    }

    /// Envelopes currently painted for a clip, including a live drag preview.
    fn envelope_preview<'b>(
        &'b self,
        track_id: TrackId,
        clip: &'b Clip,
    ) -> (&'b [EnvelopePoint], &'b [EnvelopePoint]) {
        if let Some(drag) = self.state.envelope_drag.as_ref() {
            if drag.track == track_id && drag.clip == clip.id {
                return drag.preview();
            }
        }
        (&clip.volume_envelope, &clip.pan_envelope)
    }

    /// Finds the envelope vertex or line under the pointer.
    ///
    /// Vertices are only interactive on the selected clip, matching what is
    /// drawn. A vertex always wins over the line segment, and the whole envelope
    /// hit-test wins over the clip move/trim zones.
    fn hit_test_envelope(&self, pointer: Pos2, lanes_rect: Rect) -> Option<EnvelopeHit> {
        let (track_id, clip_id) = self.hit_test_clip(pointer, lanes_rect)?;
        let clip = self.project.track(track_id)?.clip(clip_id)?;
        let clip_rect = self.clip_rect_for_clip(track_id, clip, lanes_rect)?;
        if !clip_rect.is_positive() || pointer.x < clip_rect.left() || pointer.x > clip_rect.right()
        {
            return None;
        }
        let bands = EnvelopeBands::for_clip(clip_rect);
        let position = envelope_position(clip_rect, pointer.x);
        let (volume, pan) = self.envelope_preview(track_id, clip);

        if self.state.selected_clip == Some((track_id, clip_id)) {
            let mut best: Option<(f32, EnvelopeHit)> = None;
            for (kind, points) in [(EnvelopeKind::Volume, volume), (EnvelopeKind::Pan, pan)] {
                for (index, point) in points.iter().enumerate() {
                    let center = pos2(
                        envelope_x(clip_rect, point.position),
                        bands.y(kind, point.value),
                    );
                    let distance = center.distance(pointer);
                    if distance <= CLIP_ENVELOPE_GRAB
                        && best
                            .as_ref()
                            .is_none_or(|(best_distance, _)| distance < *best_distance)
                    {
                        best = Some((
                            distance,
                            EnvelopeHit {
                                track: track_id,
                                clip: clip_id,
                                kind,
                                vertex: Some(index),
                                position: point.position,
                                value: point.value,
                            },
                        ));
                    }
                }
            }
            if let Some((_, hit)) = best {
                return Some(hit);
            }
        }

        let mut best: Option<(f32, EnvelopeHit)> = None;
        for (kind, points) in [(EnvelopeKind::Volume, volume), (EnvelopeKind::Pan, pan)] {
            let value = envelope_value_at(points, position, kind.neutral());
            let distance = (pointer.y - bands.y(kind, value)).abs();
            if distance <= CLIP_ENVELOPE_GRAB
                && best
                    .as_ref()
                    .is_none_or(|(best_distance, _)| distance < *best_distance)
            {
                best = Some((
                    distance,
                    EnvelopeHit {
                        track: track_id,
                        clip: clip_id,
                        kind,
                        vertex: None,
                        position,
                        value,
                    },
                ));
            }
        }
        best.map(|(_, hit)| hit)
    }

    /// Marks the clip that owns an envelope as selected.
    fn select_envelope_clip(
        &mut self,
        track: TrackId,
        clip: ClipId,
        actions: &mut Vec<TimelineAction>,
    ) {
        self.state.selected_track = Some(track);
        self.state.selected_clip = Some((track, clip));
        self.state.selected_midi = None;
        actions.push(TimelineAction::SelectTrack(Some(track)));
        actions.push(TimelineAction::SelectClip(Some((track, clip))));
        actions.push(TimelineAction::SelectMidiClip(None));
    }

    /// Starts an envelope vertex drag. Pressing on a line inserts a vertex
    /// first so "click and drag" and "click" produce the same kind of edit.
    fn begin_envelope_drag(
        &mut self,
        grab: PendingEnvelopeGrab,
        actions: &mut Vec<TimelineAction>,
    ) {
        let Some((original_volume, original_pan)) = self
            .project
            .track(grab.track)
            .and_then(|track| track.clip(grab.clip))
            .map(|clip| (clip.volume_envelope.clone(), clip.pan_envelope.clone()))
        else {
            return;
        };
        let mut preview_volume = original_volume.clone();
        let mut preview_pan = original_pan.clone();
        let index = {
            let points = match grab.kind {
                EnvelopeKind::Volume => &mut preview_volume,
                EnvelopeKind::Pan => &mut preview_pan,
            };
            match grab.vertex {
                Some(index) if index < points.len() => index,
                Some(_) => return,
                None => {
                    if !insert_envelope_point(
                        points,
                        grab.position,
                        grab.value,
                        grab.kind.min(),
                        grab.kind.max(),
                    ) {
                        return;
                    }
                    points
                        .iter()
                        .position(|point| {
                            (point.position - grab.position).abs() < ENVELOPE_POSITION_EPSILON
                        })
                        .unwrap_or_else(|| points.len().saturating_sub(1))
                }
            }
        };

        self.select_envelope_clip(grab.track, grab.clip, actions);
        self.state.drag = None;
        self.state.envelope_drag = Some(ClipEnvelopeDrag {
            track: grab.track,
            clip: grab.clip,
            kind: grab.kind,
            index,
            original_volume,
            original_pan,
            preview_volume,
            preview_pan,
        });
    }

    /// Updates the live envelope preview from the pointer position.
    fn update_envelope_drag(&mut self, pointer: Pos2, lanes_rect: Rect) {
        let Some((track_id, clip_id, kind, index)) = self
            .state
            .envelope_drag
            .as_ref()
            .map(|drag| (drag.track, drag.clip, drag.kind, drag.index))
        else {
            return;
        };
        let Some(clip_rect) = self
            .project
            .track(track_id)
            .and_then(|track| track.clip(clip_id))
            .and_then(|clip| self.clip_rect_for_clip(track_id, clip, lanes_rect))
        else {
            return;
        };
        if !clip_rect.is_positive() {
            return;
        }
        let bands = EnvelopeBands::for_clip(clip_rect);
        let value = bands.value_at_y(kind, pointer.y);
        let position = envelope_position(clip_rect, pointer.x);
        let Some(drag) = self.state.envelope_drag.as_mut() else {
            return;
        };
        let points = match kind {
            EnvelopeKind::Volume => &mut drag.preview_volume,
            EnvelopeKind::Pan => &mut drag.preview_pan,
        };
        if index >= points.len() {
            return;
        }
        // Keep the vertex between its neighbours so the list stays sorted and
        // the index remains valid for the whole gesture.
        let lower = if index == 0 {
            0.0
        } else {
            points[index - 1].position + ENVELOPE_POSITION_EPSILON
        };
        let upper = if index + 1 >= points.len() {
            1.0
        } else {
            points[index + 1].position - ENVELOPE_POSITION_EPSILON
        };
        let position = if lower <= upper {
            position.clamp(lower, upper)
        } else {
            points[index].position
        };
        points[index] = EnvelopePoint { position, value };
    }

    /// Ends the gesture, returning the single undoable edit when a vertex moved.
    fn finish_envelope_drag(&mut self) -> Option<TimelineAction> {
        let drag = self.state.envelope_drag.take()?;
        if drag.preview_volume == drag.original_volume && drag.preview_pan == drag.original_pan {
            return None;
        }
        Some(TimelineAction::SetClipEnvelopes {
            track: drag.track,
            clip: drag.clip,
            volume: drag.preview_volume,
            pan: drag.preview_pan,
        })
    }

    /// Add or delete action for a plain or Alt+click on an envelope.
    fn envelope_click_action(&self, hit: EnvelopeHit, alt: bool) -> Option<TimelineAction> {
        let clip = self.project.track(hit.track)?.clip(hit.clip)?;
        let mut volume = clip.volume_envelope.clone();
        let mut pan = clip.pan_envelope.clone();
        match hit.vertex {
            Some(index) => {
                if !alt {
                    return None;
                }
                let points = match hit.kind {
                    EnvelopeKind::Volume => &mut volume,
                    EnvelopeKind::Pan => &mut pan,
                };
                if !remove_envelope_point(points, index) {
                    return None;
                }
            }
            None => {
                if alt {
                    return None;
                }
                let points = match hit.kind {
                    EnvelopeKind::Volume => &mut volume,
                    EnvelopeKind::Pan => &mut pan,
                };
                if !insert_envelope_point(
                    points,
                    hit.position,
                    hit.value,
                    hit.kind.min(),
                    hit.kind.max(),
                ) {
                    return None;
                }
            }
        }
        Some(TimelineAction::SetClipEnvelopes {
            track: hit.track,
            clip: hit.clip,
            volume,
            pan,
        })
    }

    /// Clears one envelope (double-click on its line), keeping the other.
    fn envelope_reset_action(&self, hit: EnvelopeHit) -> Option<TimelineAction> {
        let clip = self.project.track(hit.track)?.clip(hit.clip)?;
        let mut volume = clip.volume_envelope.clone();
        let mut pan = clip.pan_envelope.clone();
        match hit.kind {
            EnvelopeKind::Volume => volume.clear(),
            EnvelopeKind::Pan => pan.clear(),
        }
        if volume == clip.volume_envelope && pan == clip.pan_envelope {
            return None;
        }
        Some(TimelineAction::SetClipEnvelopes {
            track: hit.track,
            clip: hit.clip,
            volume,
            pan,
        })
    }

    /// Promotes a press-time grab into a live drag. The press position is the
    /// delta origin so starting a trim never jumps the clip.
    fn begin_clip_drag(&mut self, grab: PendingClipGrab, actions: &mut Vec<TimelineAction>) {
        self.state.selected_track = Some(grab.track);
        match grab.target {
            DragTarget::Audio => {
                self.state.selected_clip = Some((grab.track, grab.clip));
                self.state.selected_midi = None;
                actions.push(TimelineAction::SelectTrack(Some(grab.track)));
                actions.push(TimelineAction::SelectClip(Some((grab.track, grab.clip))));
            }
            DragTarget::Midi => {
                self.state.selected_midi = Some((grab.track, grab.clip));
                self.state.selected_clip = None;
                actions.push(TimelineAction::SelectTrack(Some(grab.track)));
                actions.push(TimelineAction::SelectMidiClip(Some((
                    grab.track, grab.clip,
                ))));
                actions.push(TimelineAction::SelectClip(None));
            }
        }
        self.state.drag = Some(DragState {
            kind: grab.kind,
            target: grab.target,
            track: grab.track,
            clip: grab.clip,
            pointer_start_x: grab.press_x,
            original_start: grab.original_start,
            original_offset: grab.original_offset,
            original_duration: grab.original_duration,
            preview_start: grab.original_start,
            preview_offset: grab.original_offset,
            preview_duration: grab.original_duration,
        });
    }

    fn hit_test_clip_edge(
        &self,
        pointer: Pos2,
        track_id: TrackId,
        clip_id: ClipId,
    ) -> Option<DragKind> {
        let track = self.project.track(track_id)?;
        let clip = track.clip(clip_id)?;
        Some(
            clip_edge_at(
                pointer.x,
                self.sample_x(clip.start),
                self.sample_x(clip.end()),
            )
            .unwrap_or(DragKind::Move),
        )
    }

    /// Returns the trim edge for a MIDI clip, or `None` when the pointer is
    /// inside the clip (MIDI clips are not moved by dragging their body).
    fn hit_test_midi_clip_edge(
        &self,
        pointer: Pos2,
        track_id: TrackId,
        clip_id: ClipId,
    ) -> Option<DragKind> {
        let track = self.project.track(track_id)?;
        let clip = track.midi_clip(clip_id)?;
        clip_edge_at(
            pointer.x,
            self.sample_x(clip.start),
            self.sample_x(clip.end()),
        )
    }

    /// True when the pointer is close to any audio/video or MIDI clip edge.
    fn hit_test_any_clip_edge(&self, pointer: Pos2, lanes_rect: Rect) -> Option<DragKind> {
        if let Some((track_id, clip_id)) = self.hit_test_clip(pointer, lanes_rect) {
            if let Some(track) = self.project.track(track_id)
                && let Some(clip) = track.clip(clip_id)
            {
                return clip_edge_at(
                    pointer.x,
                    self.sample_x(clip.start),
                    self.sample_x(clip.end()),
                );
            }
        }
        if let Some((track_id, clip_id)) = self.hit_test_midi_clip(pointer, lanes_rect) {
            if let Some(track) = self.project.track(track_id)
                && let Some(clip) = track.midi_clip(clip_id)
            {
                return clip_edge_at(
                    pointer.x,
                    self.sample_x(clip.start),
                    self.sample_x(clip.end()),
                );
            }
        }
        None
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
        // §7.4: major marks on every bar, minor marks on every beat. Labels are
        // only painted when the bar spacing leaves room for the mono scale.
        let seconds_per_beat = self.project.tempo.seconds_per_beat().max(0.001);
        let beats_per_bar = self.project.tempo.time_sig_num.max(1) as f64;
        let bar_seconds = (seconds_per_beat * beats_per_bar).max(0.001);
        let bar_px = bar_seconds * self.state.pixels_per_second.max(1.0) as f64;
        let beat_px = seconds_per_beat * self.state.pixels_per_second.max(1.0) as f64;

        // Powers of two keep the labels aligned to the bar grid at any zoom.
        let mut label_every = 1i64;
        while bar_px * label_every as f64 * 2.0 < 70.0 && label_every < (1 << 20) {
            label_every *= 2;
        }

        let first_bar = (self.state.scroll_seconds / bar_seconds).floor().max(0.0) as i64;
        let last_bar = ((self.state.scroll_seconds + visible_seconds) / bar_seconds).ceil() as i64;
        let label_font = font_data(10.0);

        for bar in first_bar..=last_bar {
            let seconds = bar as f64 * bar_seconds;
            let x = time_to_x(seconds);
            if x < lanes_rect.left() - 1.0 || x > lanes_rect.right() + 1.0 {
                continue;
            }
            if bar_px >= 6.0 || bar % label_every == 0 {
                painter.line_segment(
                    [
                        pos2(x, ruler_rect.bottom() - 10.0),
                        pos2(x, ruler_rect.bottom()),
                    ],
                    Stroke::new(1.0, palette::N6),
                );
            }
            if bar % label_every == 0 {
                painter.text(
                    pos2(x + 4.0, ruler_rect.top() + 3.0),
                    Align2::LEFT_TOP,
                    format_ruler(
                        (seconds * sample_rate as f64) as i64,
                        sample_rate,
                        bar_seconds < 1.0,
                    ),
                    label_font.clone(),
                    palette::N7,
                );
                // Faint grid line through the lanes, aligned with the labels.
                painter.line_segment(
                    [pos2(x, lanes_rect.top()), pos2(x, lanes_rect.bottom())],
                    Stroke::new(1.0, palette::N4.gamma_multiply(0.75)),
                );
            }
        }

        if beat_px >= 8.0 {
            let first_beat = (self.state.scroll_seconds / seconds_per_beat)
                .floor()
                .max(0.0) as i64;
            let last_beat =
                ((self.state.scroll_seconds + visible_seconds) / seconds_per_beat).ceil() as i64;
            let beats_per_bar = self.project.tempo.time_sig_num.max(1) as i64;
            for beat in first_beat..=last_beat {
                if beat % beats_per_bar == 0 {
                    continue;
                }
                let x = time_to_x(beat as f64 * seconds_per_beat);
                if x < lanes_rect.left() - 1.0 || x > lanes_rect.right() + 1.0 {
                    continue;
                }
                painter.line_segment(
                    [
                        pos2(x, ruler_rect.bottom() - 5.0),
                        pos2(x, ruler_rect.bottom()),
                    ],
                    Stroke::new(1.0, palette::N5),
                );
            }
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
                    pos2(ruler_rect.right() - 8.0, ruler_rect.top() + 3.0),
                    Align2::RIGHT_TOP,
                    format_timecode((hover_seconds * sample_rate as f64) as i64, sample_rate),
                    font_data(11.0),
                    palette::A500,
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
            palette::N0
        } else {
            palette::N1
        };
        let clipped_header = header_rect.intersect(body_rect);
        let clipped_lane = lane_rect.intersect(lanes_rect);
        if clipped_header.is_positive() {
            let tone = track_tone(track.color);
            let selected = self.state.selected_track == Some(track.id);

            // §7.5: flat header surface; selection is a tint plus a right rule.
            let fill = if selected {
                palette::N2.lerp_to_gamma(palette::A900, 0.60)
            } else {
                palette::N2
            };
            painter.rect_filled(clipped_header, CornerRadius::ZERO, fill);
            painter.line_segment(
                [clipped_header.left_bottom(), clipped_header.right_bottom()],
                Stroke::new(1.0, palette::N4),
            );
            if selected {
                let rule = Rect::from_min_max(
                    pos2(clipped_header.right() - 2.0, clipped_header.top()),
                    clipped_header.right_bottom(),
                );
                painter.rect_filled(rule, CornerRadius::ZERO, palette::A500);
            }

            // Track colour bar.
            let accent_bar = Rect::from_min_max(
                clipped_header.left_top(),
                pos2(
                    clipped_header.left() + HEADER_COLOR_BAR_WIDTH,
                    clipped_header.bottom(),
                ),
            );
            painter.rect_filled(accent_bar, CornerRadius::ZERO, tone);

            let content_left = clipped_header.left() + HEADER_COLOR_BAR_WIDTH + 8.0;
            let chip_left = header_badge_rect(clipped_header, 0).1.left();
            let name_right = (chip_left - 8.0).max(content_left + 24.0);
            let name_clip = Rect::from_min_max(
                pos2(content_left, clipped_header.top() + 3.0),
                pos2(name_right, clipped_header.top() + 21.0),
            );
            let name_font = font_ui_semibold(13.0);
            let name = ellipsize(
                painter,
                &track.name,
                name_font.clone(),
                (name_clip.width() - 2.0).max(10.0),
            );
            painter.with_clip_rect(name_clip).text(
                pos2(content_left, clipped_header.top() + 4.0),
                Align2::LEFT_TOP,
                name,
                name_font,
                palette::N9,
            );

            let controls_y = clipped_header.bottom() - 12.0;
            if clipped_header.height() >= 46.0 {
                let meta_font = font_ui(11.0);
                let meta = format!("{} · {:.1} dB", track_kind_label(track.kind), track.gain_db);
                let meta = ellipsize(
                    painter,
                    &meta,
                    meta_font.clone(),
                    (clipped_header.right() - 8.0 - content_left).max(10.0),
                );
                let meta_clip = Rect::from_min_max(
                    pos2(content_left, clipped_header.top() + 21.0),
                    pos2(clipped_header.right() - 8.0, clipped_header.top() + 36.0),
                );
                painter.with_clip_rect(meta_clip).text(
                    pos2(content_left, clipped_header.top() + 21.0),
                    Align2::LEFT_TOP,
                    meta,
                    meta_font,
                    palette::N7,
                );
            }

            self.paint_header_badges(painter, clipped_header, track);

            if clipped_header.height() >= 62.0 {
                let fader_left = content_left;
                let fader_right =
                    (fader_left + HEADER_FADER_WIDTH).min(clipped_header.right() - 2.0 - 84.0);
                if fader_right - fader_left >= 24.0 {
                    let track_rect = Rect::from_min_max(
                        pos2(fader_left, controls_y - 2.0),
                        pos2(fader_right, controls_y + 2.0),
                    );
                    painter.rect_filled(track_rect, CornerRadius::same(2), palette::N4);
                    let amount = ((track.gain_db - HEADER_MIN_GAIN_DB)
                        / (HEADER_MAX_GAIN_DB - HEADER_MIN_GAIN_DB))
                        .clamp(0.0, 1.0);
                    if amount > 0.0 {
                        let fill = Rect::from_min_size(
                            track_rect.min,
                            vec2(track_rect.width() * amount, track_rect.height()),
                        );
                        painter.rect_filled(fill, CornerRadius::same(2), palette::A500);
                    }
                    painter.circle_filled(
                        pos2(fader_left + (fader_right - fader_left) * amount, controls_y),
                        4.0,
                        palette::N9,
                    );

                    // Compact pan readout keeps the information the old header
                    // showed without stealing the fader's primary position.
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
                        Rect::from_center_size(
                            pos2(fader_right + 18.0, controls_y),
                            vec2(12.0, 12.0),
                        ),
                        palette::N7,
                    );
                    let pan_left = fader_right + 28.0;
                    let pan_right = clipped_header.right() - 10.0;
                    if pan_right - pan_left >= 20.0 {
                        painter.line_segment(
                            [pos2(pan_left, controls_y), pos2(pan_right, controls_y)],
                            Stroke::new(1.0, palette::N5),
                        );
                        let pan_x = pan_left
                            + (pan_right - pan_left) * (track.pan.clamp(-1.0, 1.0) + 1.0) * 0.5;
                        painter.circle_filled(pos2(pan_x, controls_y), 3.0, palette::N8);
                    }
                }
            }
        }
        if clipped_lane.is_positive() {
            painter.rect_filled(clipped_lane, CornerRadius::ZERO, lane_color);
            painter.line_segment(
                [
                    pos2(clipped_lane.left(), clipped_lane.bottom()),
                    pos2(clipped_lane.right(), clipped_lane.bottom()),
                ],
                Stroke::new(1.0, palette::N4),
            );
            // Center line for empty tracks.
            painter.line_segment(
                [
                    pos2(clipped_lane.left(), clipped_lane.center().y),
                    pos2(clipped_lane.right(), clipped_lane.center().y),
                ],
                Stroke::new(1.0, palette::N4.gamma_multiply(0.5)),
            );
        }
    }

    fn paint_header_badges(
        &self,
        painter: &egui::Painter,
        header_rect: Rect,
        track: &klyntone_core::Track,
    ) {
        let tones = [palette::MUTE, palette::SOLO, palette::REC];
        let icons = [&self.icons.mute, &self.icons.solo, &self.icons.arm];
        let active = [track.muted, track.solo, track.armed];
        let pointer = painter.ctx().pointer_hover_pos();
        for (index, (icon, is_active)) in icons.iter().zip(active.iter()).enumerate() {
            let (_, rect) = header_badge_rect(header_rect, index);
            let hovered = pointer.is_some_and(|pointer| rect.contains(pointer));
            let fill = if *is_active {
                tones[index]
            } else if hovered {
                palette::N4
            } else {
                palette::N3
            };
            painter.rect_filled(rect, CornerRadius::same(radius::CONTROL), fill);
            if !*is_active {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(radius::CONTROL),
                    Stroke::new(1.0, if hovered { palette::N6 } else { palette::N5 }),
                    StrokeKind::Inside,
                );
            }
            let tint = if *is_active {
                palette::N0
            } else if hovered {
                palette::N9
            } else {
                palette::N7
            };
            paint_icon(
                painter,
                icon,
                Rect::from_center_size(rect.center(), vec2(14.0, 14.0)),
                tint,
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
        show_drag_style: bool,
    ) {
        let (start, duration) = self.preview_midi_values(track_id, clip);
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
        let selected = self.state.selected_midi == Some((track_id, clip.id));
        let tone = self
            .project
            .track(track_id)
            .map_or(palette::TRACKS[0], |track| track_tone(track.color));
        let muted = self
            .project
            .track(track_id)
            .is_some_and(|track| track.muted);
        let dragging = show_drag_style
            && self.state.drag.is_some_and(|drag| {
                drag.target == DragTarget::Midi && drag.track == track_id && drag.clip == clip.id
            });
        let opacity = clip_opacity(muted, dragging);

        if selected {
            paint_clip_glow(&painter.with_clip_rect(lane_rect), clip_rect);
        }
        let inner = paint_clip_body(painter, clip_rect, tone, opacity);
        painter.with_clip_rect(clip_rect).text(
            pos2(clip_rect.left() + 5.0, clip_rect.top() + 3.0),
            Align2::LEFT_TOP,
            &clip.name,
            font_ui_medium(11.0),
            with_opacity(palette::N0, opacity),
        );

        if inner.height() > 2.0 {
            let samples_per_beat = self.project.tempo.samples_per_beat(sample_rate);
            let clip_end = start + duration;
            for note in &clip.notes {
                let note_start = start + (note.start_beats * samples_per_beat) as i64;
                let note_end = note_start + (note.duration_beats * samples_per_beat) as i64;
                // Notes outside the stretched/trimmed area stay invisible without
                // being deleted from the clip data.
                if note_end <= start || note_start >= clip_end {
                    continue;
                }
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
                    with_opacity(palette::N0, 0.85 * opacity),
                );
            }
        }

        painter.rect_stroke(
            clip_rect,
            CornerRadius::same(radius::CONTROL),
            Stroke::new(
                if selected { 1.5 } else { 1.0 },
                if selected {
                    palette::A400
                } else {
                    with_opacity(palette::N5, opacity)
                },
            ),
            StrokeKind::Inside,
        );
        if dragging {
            paint_dashed_rect(painter, clip_rect, Stroke::new(1.0, palette::A400));
        }
        paint_clip_edge_handles(painter, clip_rect);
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
        show_drag_style: bool,
    ) {
        let (start, offset, duration) = self.preview_values(track_id, clip);
        let x0 = sample_to_x(start);
        let x1 = sample_to_x(start + duration);
        let full_clip_rect = Rect::from_min_max(
            pos2(x0.min(x1), lane_rect.top() + 3.0),
            pos2(x0.max(x1), lane_rect.bottom() - 3.0),
        );
        let clip_rect = full_clip_rect.intersect(lane_rect);
        if !clip_rect.is_positive() {
            return;
        }

        let tone = track_tone(clip.color.unwrap_or(track_color));
        let selected = self.state.selected_clip == Some((track_id, clip.id));
        let muted = self
            .project
            .track(track_id)
            .is_some_and(|track| track.muted);
        let dragging = show_drag_style
            && self.state.drag.is_some_and(|drag| {
                drag.target == DragTarget::Audio && drag.track == track_id && drag.clip == clip.id
            });
        let opacity = clip_opacity(muted, dragging);

        if selected {
            paint_clip_glow(&painter.with_clip_rect(lane_rect), clip_rect);
        }
        let inner = paint_clip_body(painter, clip_rect, tone, opacity);
        painter.with_clip_rect(clip_rect).text(
            pos2(clip_rect.left() + 5.0, clip_rect.top() + 3.0),
            Align2::LEFT_TOP,
            &clip.name,
            font_ui_medium(11.0),
            with_opacity(palette::N0, opacity),
        );

        // §7.6: a single centre rule ties the waveform together.
        painter.line_segment(
            [
                pos2(inner.left() + 1.0, inner.center().y),
                pos2(inner.right() - 1.0, inner.center().y),
            ],
            Stroke::new(1.0, with_opacity(palette::N4, opacity)),
        );

        if is_video {
            let asset_duration = self
                .project
                .asset(clip.asset_id)
                .map(|asset| {
                    (asset.duration_samples as f64 / asset.sample_rate.max(1) as f64
                        * sample_rate as f64) as i64
                })
                .unwrap_or(duration);
            let visible = (asset_duration - offset).clamp(0, duration);
            let split_x = sample_to_x(start + visible).clamp(clip_rect.left(), clip_rect.right());
            let content_rect = Rect::from_min_max(clip_rect.min, pos2(split_x, clip_rect.bottom()));
            self.paint_filmstrip(painter, content_rect, inner.top(), clip.asset_id);
            if split_x < clip_rect.right() - 0.5 {
                // Beyond the asset duration: an intentionally empty black area.
                painter.rect_filled(
                    Rect::from_min_max(pos2(split_x, inner.top()), clip_rect.max),
                    CornerRadius::ZERO,
                    with_opacity(palette::N0, 0.5 * opacity),
                );
            }
        } else if let Some(peaks) = self.waveforms.get(&clip.asset_id) {
            let waveform_scale = self
                .project
                .track(track_id)
                .map(|track| self.state.track_waveform_scale(track))
                .unwrap_or(DEFAULT_WAVEFORM_SCALE);
            self.paint_waveform(
                painter,
                clip_rect,
                inner.top(),
                peaks,
                offset,
                duration,
                sample_rate,
                waveform_scale,
                with_opacity(tone, 0.9 * opacity),
            );
        }

        // Fades: 1px n6 at 40% (§7.6).
        let fade_stroke = Stroke::new(1.0, with_opacity(palette::N6, 0.4 * opacity));
        if clip.fade_in > 0 {
            let x = sample_to_x(start + clip.fade_in).clamp(clip_rect.left(), clip_rect.right());
            painter.line_segment(
                [
                    pos2(clip_rect.left(), clip_rect.bottom()),
                    pos2(x, inner.top()),
                ],
                fade_stroke,
            );
        }
        if clip.fade_out > 0 {
            let x = sample_to_x(start + duration - clip.fade_out)
                .clamp(clip_rect.left(), clip_rect.right());
            painter.line_segment(
                [
                    pos2(x, inner.top()),
                    pos2(clip_rect.right(), clip_rect.bottom()),
                ],
                fade_stroke,
            );
        }

        // Volume and pan envelopes (drawn above the waveform).
        self.paint_clip_envelopes(painter, track_id, clip, full_clip_rect, opacity);

        painter.rect_stroke(
            clip_rect,
            CornerRadius::same(radius::CONTROL),
            Stroke::new(
                if selected { 1.5 } else { 1.0 },
                if selected {
                    palette::A400
                } else {
                    with_opacity(palette::N5, opacity)
                },
            ),
            StrokeKind::Inside,
        );
        if dragging {
            paint_dashed_rect(painter, clip_rect, Stroke::new(1.0, palette::A400));
        }
        paint_clip_edge_handles(painter, clip_rect);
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
                        palette::N9,
                    );
                }
                painter.rect_filled(area, CornerRadius::ZERO, with_opacity(palette::N0, 0.12));
                return;
            }
        }
        // Placeholder filmstrip for a video clip without thumbnails.
        let sprocket_color = with_opacity(palette::N0, 0.5);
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
            tr(TextKey::UiTimelineVideoPlaceholder),
            font_ui(11.0),
            palette::N8,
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
        waveform_scale: f32,
        color: Color32,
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
        // The amplitude multiplier is purely visual. Clip the strokes to the
        // lane content so large values never bleed into the header strip or
        // neighbouring tracks.
        let scaled_half_height = half_height * clamp_waveform_scale(waveform_scale);
        let content_top = top.min(clip_rect.bottom());
        let painter = painter.with_clip_rect(Rect::from_min_max(
            pos2(clip_rect.left(), content_top),
            clip_rect.max,
        ));
        let pixels = clip_rect.width().max(1.0) as usize;
        for px in 0..pixels {
            let x = clip_rect.left() + px as f32;
            if x > clip_rect.right() {
                break;
            }
            let source_sample = offset
                + ((x - clip_rect.left()) / self.state.pixels_per_second.max(1.0)
                    * sample_rate as f32) as i64;
            // Only draw where the source actually has data; beyond the asset
            // the clip stays intentionally empty instead of repeating peaks.
            if source_sample < 0 || source_sample < offset || source_sample > offset + duration {
                continue;
            }
            let index = (source_sample / bucket).max(0) as usize;
            if index >= level.peaks.len() {
                continue;
            }
            let (min, max) = level.peaks[index];
            let y0 = center_y - max.clamp(-1.0, 1.0) * scaled_half_height;
            let y1 = center_y - min.clamp(-1.0, 1.0) * scaled_half_height;
            painter.line_segment(
                [pos2(x, y0), pos2(x, y1.max(y0 + 1.0))],
                Stroke::new(1.0, color),
            );
        }
    }

    /// Draws the clip volume and pan envelopes, with vertices on the selected
    /// clip and a value readout while hovering a vertex.
    fn paint_clip_envelopes(
        &self,
        painter: &egui::Painter,
        track_id: TrackId,
        clip: &Clip,
        clip_rect: Rect,
        opacity: f32,
    ) {
        if clip_rect.height() <= CLIP_STRIP_HEIGHT + 3.0 {
            return;
        }
        let selected = self.state.selected_clip == Some((track_id, clip.id));
        let bands = EnvelopeBands::for_clip(clip_rect);
        let (volume, pan) = self.envelope_preview(track_id, clip);
        let painter = painter.with_clip_rect(clip_rect.intersect(painter.clip_rect()));

        // Pan first so the volume line, which spans the whole clip height, stays
        // on top where the two cross.
        for (kind, points) in [(EnvelopeKind::Pan, pan), (EnvelopeKind::Volume, volume)] {
            paint_envelope_line(&painter, clip_rect, bands, kind, points, selected, opacity);
            if selected {
                paint_envelope_vertices(&painter, clip_rect, bands, kind, points, opacity);
            }
        }

        if !selected {
            return;
        }
        let Some(pointer) = painter.ctx().pointer_hover_pos() else {
            return;
        };
        let mut nearest: Option<(f32, EnvelopeKind, f32, Pos2)> = None;
        for (kind, points) in [(EnvelopeKind::Volume, volume), (EnvelopeKind::Pan, pan)] {
            for point in points {
                let center = pos2(
                    envelope_x(clip_rect, point.position),
                    bands.y(kind, point.value),
                );
                let distance = center.distance(pointer);
                if distance <= CLIP_ENVELOPE_GRAB
                    && nearest
                        .as_ref()
                        .is_none_or(|(best, _, _, _)| distance < *best)
                {
                    nearest = Some((distance, kind, point.value, center));
                }
            }
        }
        if let Some((_, kind, value, center)) = nearest {
            paint_envelope_tooltip(painter.ctx(), clip_rect, kind, value, center);
        }
    }

    fn preview_values(&self, track_id: TrackId, clip: &Clip) -> (i64, i64, i64) {
        if let Some(drag) = self.state.drag {
            if drag.target == DragTarget::Audio && drag.track == track_id && drag.clip == clip.id {
                return (
                    drag.preview_start,
                    drag.preview_offset,
                    drag.preview_duration,
                );
            }
        }
        (clip.start, clip.offset, clip.duration)
    }

    fn preview_midi_values(&self, track_id: TrackId, clip: &MidiClip) -> (i64, i64) {
        if let Some(drag) = self.state.drag {
            if drag.target == DragTarget::Midi && drag.track == track_id && drag.clip == clip.id {
                return (drag.preview_start, drag.preview_duration);
            }
        }
        (clip.start, clip.duration)
    }
}

/// Draws one envelope line (volume or pan) across a clip.
fn paint_envelope_line(
    painter: &egui::Painter,
    clip_rect: Rect,
    bands: EnvelopeBands,
    kind: EnvelopeKind,
    points: &[EnvelopePoint],
    selected: bool,
    opacity: f32,
) {
    let base = match kind {
        EnvelopeKind::Volume => palette::WARNING,
        EnvelopeKind::Pan => palette::A300,
    };
    let color = if selected {
        base
    } else {
        base.gamma_multiply(0.35)
    };
    let color = with_opacity(color, opacity);
    let width = match kind {
        EnvelopeKind::Volume => {
            if selected {
                1.8
            } else {
                1.2
            }
        }
        EnvelopeKind::Pan => {
            if selected {
                1.4
            } else {
                1.0
            }
        }
    };
    let stroke = Stroke::new(width, color);

    let neutral_y = bands.y(kind, kind.neutral());
    let first_y = points
        .first()
        .map_or(neutral_y, |point| bands.y(kind, point.value));
    let last_y = points
        .last()
        .map_or(neutral_y, |point| bands.y(kind, point.value));
    let mut path: Vec<Pos2> = Vec::with_capacity(points.len() + 2);
    path.push(pos2(clip_rect.left(), first_y));
    path.extend(points.iter().map(|point| {
        pos2(
            envelope_x(clip_rect, point.position),
            bands.y(kind, point.value),
        )
    }));
    path.push(pos2(clip_rect.right(), last_y));

    // A dark halo keeps the volume line readable over the waveform and where it
    // crosses the pan line.
    if kind == EnvelopeKind::Volume {
        let halo = Stroke::new(width + 1.4, with_opacity(palette::N0, 0.6 * opacity));
        for pair in path.windows(2) {
            painter.line_segment([pair[0], pair[1]], halo);
        }
    }
    for pair in path.windows(2) {
        painter.line_segment([pair[0], pair[1]], stroke);
    }
}

/// Draws the draggable square vertices of one selected clip envelope.
fn paint_envelope_vertices(
    painter: &egui::Painter,
    clip_rect: Rect,
    bands: EnvelopeBands,
    kind: EnvelopeKind,
    points: &[EnvelopePoint],
    opacity: f32,
) {
    let color = match kind {
        EnvelopeKind::Volume => palette::WARNING,
        EnvelopeKind::Pan => palette::A300,
    };
    for point in points {
        let center = pos2(
            envelope_x(clip_rect, point.position),
            bands.y(kind, point.value),
        );
        let rect = Rect::from_center_size(center, vec2(CLIP_ENVELOPE_VERTEX, CLIP_ENVELOPE_VERTEX));
        painter.rect_filled(rect, CornerRadius::same(1), with_opacity(color, opacity));
        painter.rect_stroke(
            rect,
            CornerRadius::same(1),
            Stroke::new(1.0, with_opacity(palette::N0, 0.7 * opacity)),
            StrokeKind::Inside,
        );
    }
}

/// Hover readout for an envelope vertex.
fn paint_envelope_tooltip(
    ctx: &egui::Context,
    clip_rect: Rect,
    kind: EnvelopeKind,
    value: f32,
    anchor: Pos2,
) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("clip_envelope_tooltip"),
    ));
    let galley = painter.layout_no_wrap(
        format_envelope_value(kind, value),
        font_data(10.0),
        palette::N9,
    );
    let size = galley.size() + vec2(8.0, 5.0);
    let mut min = pos2(anchor.x - size.x * 0.5, anchor.y - size.y - 8.0);
    if min.y < clip_rect.top() {
        min.y = anchor.y + 8.0;
    }
    min.x = min.x.clamp(
        clip_rect.left(),
        (clip_rect.right() - size.x).max(clip_rect.left()),
    );
    let rect = Rect::from_min_size(min, size);
    painter.rect_filled(rect, CornerRadius::same(4), with_opacity(palette::N0, 0.9));
    painter.galley(rect.min + vec2(4.0, 2.5), galley, palette::N9);
}

/// Draws the two trim handles of a clip. They stay subtle until the pointer
/// gets close, then turn into an accent-coloured grip.
fn paint_clip_edge_handles(painter: &egui::Painter, clip_rect: Rect) {
    let hover = painter.ctx().pointer_hover_pos();
    let grab = clip_edge_grab(clip_rect.width());
    for x in [clip_rect.left(), clip_rect.right()] {
        let hovered = hover.is_some_and(|pointer| {
            (pointer.x - x).abs() <= grab
                && pointer.y >= clip_rect.top()
                && pointer.y <= clip_rect.bottom()
        });
        let color = if hovered {
            palette::A400
        } else {
            with_opacity(palette::N7, 0.4)
        };
        let half_width = if hovered { 1.5 } else { 1.0 };
        let handle = Rect::from_min_max(
            pos2(x - half_width, clip_rect.top() + 2.0),
            pos2(x + half_width, clip_rect.bottom() - 2.0),
        );
        painter.rect_filled(handle, CornerRadius::same(1), color);
    }
}

fn ellipsize(painter: &egui::Painter, text: &str, font: FontId, max_width: f32) -> String {
    if painter
        .layout_no_wrap(text.to_owned(), font.clone(), palette::N9)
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
            .layout_no_wrap(candidate, font.clone(), palette::N9)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackMenuEntry {
    Rename,
    Duplicate,
    Delete,
    MoveUp,
    MoveDown,
    ToggleMute,
    ToggleSolo,
    ToggleArm,
    HeightSmall,
    HeightMedium,
    HeightLarge,
    ResetWaveformScale,
    OpenEditor,
    OpenClip,
    AddTrackAfter,
    Color,
}

fn track_menu_entries(
    track: &klyntone_core::Track,
    can_move_up: bool,
    can_move_down: bool,
    has_clip: bool,
) -> Vec<TrackMenuEntry> {
    let mut entries = vec![
        TrackMenuEntry::Rename,
        TrackMenuEntry::Duplicate,
        TrackMenuEntry::Delete,
    ];
    if can_move_up {
        entries.push(TrackMenuEntry::MoveUp);
    }
    if can_move_down {
        entries.push(TrackMenuEntry::MoveDown);
    }
    entries.push(TrackMenuEntry::ToggleMute);
    entries.push(TrackMenuEntry::ToggleSolo);
    entries.push(TrackMenuEntry::ToggleArm);
    entries.push(TrackMenuEntry::HeightSmall);
    entries.push(TrackMenuEntry::HeightMedium);
    entries.push(TrackMenuEntry::HeightLarge);
    if track.kind != TrackKind::Video {
        entries.push(TrackMenuEntry::ResetWaveformScale);
    }
    if track.kind == TrackKind::Instrument {
        entries.push(TrackMenuEntry::OpenEditor);
    } else if matches!(track.kind, TrackKind::Audio | TrackKind::Video) && has_clip {
        entries.push(TrackMenuEntry::OpenClip);
    }
    entries.push(TrackMenuEntry::AddTrackAfter);
    entries.push(TrackMenuEntry::Color);
    entries
}

fn track_kind_label(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Audio => tr(TextKey::UiTimelineTrackKindAudio),
        TrackKind::Instrument => tr(TextKey::UiTimelineTrackKindInstrument),
        TrackKind::Video => tr(TextKey::UiTimelineTrackKindVideo),
        TrackKind::Bus => tr(TextKey::UiTimelineTrackKindBus),
    }
}

fn track_menu_label(entry: TrackMenuEntry, track: &klyntone_core::Track) -> &'static str {
    match entry {
        TrackMenuEntry::Rename => tr(TextKey::UiTimelineMenuRenameTrack),
        TrackMenuEntry::Duplicate => tr(TextKey::UiTimelineMenuDuplicateTrack),
        TrackMenuEntry::Delete => {
            if track.clips.is_empty() && track.midi_clips.is_empty() {
                tr(TextKey::UiTimelineMenuDeleteTrack)
            } else {
                tr(TextKey::UiTimelineMenuDeleteTrackConfirm)
            }
        }
        TrackMenuEntry::MoveUp => tr(TextKey::UiTimelineMenuMoveUp),
        TrackMenuEntry::MoveDown => tr(TextKey::UiTimelineMenuMoveDown),
        TrackMenuEntry::ToggleMute => {
            if track.muted {
                tr(TextKey::UiTimelineMenuUnmute)
            } else {
                tr(TextKey::UiTimelineMenuMute)
            }
        }
        TrackMenuEntry::ToggleSolo => {
            if track.solo {
                tr(TextKey::UiTimelineMenuUnsolo)
            } else {
                tr(TextKey::UiTimelineMenuSolo)
            }
        }
        TrackMenuEntry::ToggleArm => {
            if track.armed {
                tr(TextKey::UiTimelineMenuDisarm)
            } else {
                tr(TextKey::UiTimelineMenuArm)
            }
        }
        TrackMenuEntry::HeightSmall => tr(TextKey::UiTimelineMenuHeightSmall),
        TrackMenuEntry::HeightMedium => tr(TextKey::UiTimelineMenuHeightMedium),
        TrackMenuEntry::HeightLarge => tr(TextKey::UiTimelineMenuHeightLarge),
        TrackMenuEntry::ResetWaveformScale => tr(TextKey::UiTimelineMenuResetWaveformScale),
        TrackMenuEntry::OpenEditor => tr(TextKey::UiTimelineMenuOpenPianoRoll),
        TrackMenuEntry::OpenClip => tr(TextKey::UiTimelineMenuOpenClip),
        TrackMenuEntry::AddTrackAfter => tr(TextKey::UiTimelineMenuAddTrackAfter),
        TrackMenuEntry::Color => tr(TextKey::UiTimelineMenuTrackColor),
    }
}

fn track_menu_group(entry: TrackMenuEntry) -> u8 {
    match entry {
        TrackMenuEntry::Rename | TrackMenuEntry::Duplicate | TrackMenuEntry::Delete => 0,
        TrackMenuEntry::MoveUp | TrackMenuEntry::MoveDown => 1,
        TrackMenuEntry::ToggleMute | TrackMenuEntry::ToggleSolo | TrackMenuEntry::ToggleArm => 2,
        TrackMenuEntry::HeightSmall
        | TrackMenuEntry::HeightMedium
        | TrackMenuEntry::HeightLarge
        | TrackMenuEntry::ResetWaveformScale => 3,
        TrackMenuEntry::OpenEditor | TrackMenuEntry::OpenClip => 4,
        TrackMenuEntry::AddTrackAfter | TrackMenuEntry::Color => 5,
    }
}

fn track_context_menu_ui(
    ui: &mut Ui,
    track: &klyntone_core::Track,
    can_move_up: bool,
    can_move_down: bool,
    open_clip: Option<ClipId>,
    click_sample: i64,
    default_midi_duration: i64,
    actions: &mut Vec<TimelineAction>,
) {
    ui.set_min_width(230.0);
    let entries = track_menu_entries(track, can_move_up, can_move_down, open_clip.is_some());
    let mut previous_group = None;
    for entry in entries {
        let group = track_menu_group(entry);
        if previous_group.is_some_and(|previous| previous != group) {
            ui.separator();
        }
        previous_group = Some(group);
        let label = track_menu_label(entry, track);
        match entry {
            TrackMenuEntry::Rename => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::RenameTrack { track: track.id });
                    ui.close();
                }
            }
            TrackMenuEntry::Duplicate => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::DuplicateTrack { track: track.id });
                    ui.close();
                }
            }
            TrackMenuEntry::Delete => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::DeleteTrack { track: track.id });
                    ui.close();
                }
            }
            TrackMenuEntry::MoveUp => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::MoveTrack {
                        track: track.id,
                        delta: -1,
                    });
                    ui.close();
                }
            }
            TrackMenuEntry::MoveDown => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::MoveTrack {
                        track: track.id,
                        delta: 1,
                    });
                    ui.close();
                }
            }
            TrackMenuEntry::ToggleMute => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::ToggleMute(track.id));
                    ui.close();
                }
            }
            TrackMenuEntry::ToggleSolo => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::ToggleSolo(track.id));
                    ui.close();
                }
            }
            TrackMenuEntry::ToggleArm => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::ToggleArm(track.id));
                    ui.close();
                }
            }
            TrackMenuEntry::HeightSmall => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::ResizeTrack {
                        track: track.id,
                        height: 60.0,
                    });
                    ui.close();
                }
            }
            TrackMenuEntry::HeightMedium => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::ResizeTrack {
                        track: track.id,
                        height: 100.0,
                    });
                    ui.close();
                }
            }
            TrackMenuEntry::HeightLarge => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::ResizeTrack {
                        track: track.id,
                        height: 160.0,
                    });
                    ui.close();
                }
            }
            TrackMenuEntry::ResetWaveformScale => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::SetWaveformScale {
                        track: track.id,
                        scale: DEFAULT_WAVEFORM_SCALE,
                    });
                    ui.close();
                }
            }
            TrackMenuEntry::OpenEditor => {
                if ui.button(label).clicked() {
                    actions.push(TimelineAction::OpenTrackEditor { track: track.id });
                    ui.close();
                }
            }
            TrackMenuEntry::OpenClip => {
                if let Some(clip) = open_clip
                    && ui.button(label).clicked()
                {
                    actions.push(TimelineAction::OpenClip {
                        track: track.id,
                        clip,
                    });
                    ui.close();
                }
            }
            TrackMenuEntry::AddTrackAfter => {
                ui.menu_button(label, |ui| {
                    for kind in [
                        TrackKind::Audio,
                        TrackKind::Instrument,
                        TrackKind::Video,
                        TrackKind::Bus,
                    ] {
                        if ui.button(track_kind_label(kind)).clicked() {
                            actions.push(TimelineAction::SelectTrack(Some(track.id)));
                            actions.push(TimelineAction::AddTrack {
                                kind,
                                after_selected: true,
                            });
                            ui.close();
                        }
                    }
                });
            }
            TrackMenuEntry::Color => {
                ui.menu_button(label, |ui| {
                    ui.horizontal(|ui| {
                        for tone in palette::TRACKS {
                            let button =
                                egui::Button::new("").min_size(vec2(22.0, 18.0)).fill(tone);
                            if ui
                                .add(button)
                                .on_hover_text(format!(
                                    "#{:02X}{:02X}{:02X}",
                                    tone.r(),
                                    tone.g(),
                                    tone.b()
                                ))
                                .clicked()
                            {
                                actions.push(TimelineAction::SetTrackColor {
                                    track: track.id,
                                    color: [tone.r(), tone.g(), tone.b()],
                                });
                                ui.close();
                            }
                        }
                    });
                });
            }
        }
    }

    if track.kind == TrackKind::Instrument {
        ui.separator();
        if ui.button("Añadir clip MIDI").clicked() {
            actions.push(TimelineAction::AddMidiClip {
                track: track.id,
                start: click_sample,
                duration: default_midi_duration,
            });
            ui.close();
        }
    }
}

fn empty_context_menu_ui(ui: &mut Ui, actions: &mut Vec<TimelineAction>) {
    ui.set_min_width(200.0);
    ui.menu_button(tr(TextKey::UiTimelineAddTrackLabel), |ui| {
        for kind in [
            TrackKind::Audio,
            TrackKind::Instrument,
            TrackKind::Video,
            TrackKind::Bus,
        ] {
            if ui.button(track_kind_label(kind)).clicked() {
                actions.push(TimelineAction::AddTrack {
                    kind,
                    after_selected: false,
                });
                ui.close();
            }
        }
    });
}

fn add_track_menu_ui(ui: &mut Ui, after_selected: &mut bool) -> Option<TrackKind> {
    ui.set_min_width(220.0);
    let mut chosen = None;
    if ui.button(tr(TextKey::UiTimelineAddAudioTrack)).clicked() {
        chosen = Some(TrackKind::Audio);
        ui.close();
    }
    if ui
        .button(tr(TextKey::UiTimelineAddInstrumentTrack))
        .clicked()
    {
        chosen = Some(TrackKind::Instrument);
        ui.close();
    }
    if ui.button(tr(TextKey::UiTimelineAddVideoTrack)).clicked() {
        chosen = Some(TrackKind::Video);
        ui.close();
    }
    if ui.button(tr(TextKey::UiTimelineAddBusTrack)).clicked() {
        chosen = Some(TrackKind::Bus);
        ui.close();
    }
    ui.separator();
    ui.checkbox(after_selected, tr(TextKey::UiTimelineInsertAfterSelected));
    chosen
}

fn header_badge_rect(header_rect: Rect, index: usize) -> (HeaderBadge, Rect) {
    let badge = match index {
        0 => HeaderBadge::Mute,
        1 => HeaderBadge::Solo,
        _ => HeaderBadge::Arm,
    };
    let right =
        header_rect.right() - 8.0 - (2 - index) as f32 * (HEADER_CHIP_SIZE + HEADER_CHIP_GAP);
    (
        badge,
        Rect::from_min_size(
            pos2(right - HEADER_CHIP_SIZE, header_rect.top() + 6.0),
            vec2(HEADER_CHIP_SIZE, HEADER_CHIP_SIZE),
        ),
    )
}

/// Maps a project colour to the nearest approved track tone (§3.3).
///
/// Projects may still carry the legacy defaults or a hand-picked RGB value;
/// snapping to [`palette::TRACKS`] keeps every drawn surface inside the palette
/// while preserving the user's intent.
fn track_tone(color: [u8; 3]) -> Color32 {
    palette::TRACKS
        .iter()
        .copied()
        .min_by_key(|tone| {
            let dr = tone.r() as i32 - color[0] as i32;
            let dg = tone.g() as i32 - color[1] as i32;
            let db = tone.b() as i32 - color[2] as i32;
            dr * dr + dg * dg + db * db
        })
        .unwrap_or(palette::TRACKS[0])
}

/// Multiplies a colour's alpha by `opacity`, so muted and dragged clips fade
/// over the lane instead of turning into a different solid colour.
fn with_opacity(color: Color32, opacity: f32) -> Color32 {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity >= 0.999 {
        return color;
    }
    let alpha = (color.a() as f32 * opacity).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// §7.6: muted clips paint at 45%, dragged clips at 70%.
fn clip_opacity(muted: bool, dragging: bool) -> f32 {
    let base = if muted { 0.45 } else { 1.0 };
    if dragging { base * 0.70 } else { base }
}

/// Paints the clip base, the tone gradient body and the 16px title strip.
/// Returns the body rect below the strip.
fn paint_clip_body(painter: &egui::Painter, rect: Rect, tone: Color32, opacity: f32) -> Rect {
    painter.rect_filled(
        rect,
        CornerRadius::same(radius::CONTROL),
        with_opacity(palette::N3, opacity),
    );

    let strip = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + CLIP_STRIP_HEIGHT));
    let inner = Rect::from_min_max(
        pos2(rect.left() + 1.0, strip.bottom()),
        pos2(rect.right() - 1.0, rect.bottom() - 1.0),
    );
    if inner.is_positive() && inner.height() > 1.0 {
        paint_vertical_gradient(
            painter,
            inner,
            with_opacity(palette::N3.lerp_to_gamma(tone, 0.15), opacity),
            with_opacity(palette::N3.lerp_to_gamma(tone, 0.30), opacity),
        );
    }
    painter.rect_filled(
        strip,
        CornerRadius {
            nw: radius::CONTROL,
            ne: radius::CONTROL,
            sw: 0,
            se: 0,
        },
        with_opacity(palette::N3.lerp_to_gamma(tone, 0.90), opacity),
    );
    inner
}

/// Soft 8px `a500` halo around a selected clip (§7.6).
fn paint_clip_glow(painter: &egui::Painter, rect: Rect) {
    for (spread, width, alpha) in [(1.0, 2.0, 64.0), (3.0, 4.0, 32.0), (5.0, 4.0, 16.0)] {
        painter.rect_stroke(
            rect.expand(spread),
            CornerRadius::same(radius::CONTROL.saturating_add(spread as u8)),
            Stroke::new(width, with_opacity(palette::A500, alpha / 255.0)),
            StrokeKind::Outside,
        );
    }
}

/// Dashed guide used by the clip drag ghost (§7.6).
fn paint_dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let points = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    for pair in points.windows(2) {
        painter.extend(egui::Shape::dashed_line(pair, stroke, 4.0, 3.0));
    }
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
    fn track_colors_snap_to_the_approved_palette() {
        for tone in palette::TRACKS {
            assert_eq!(track_tone([tone.r(), tone.g(), tone.b()]), tone);
        }
        // Legacy project colours still resolve to one of the six tones, so the
        // timeline never paints a colour outside the palette.
        for legacy in [
            [61, 156, 190],
            [181, 138, 74],
            [128, 103, 181],
            [94, 148, 112],
        ] {
            assert!(palette::TRACKS.contains(&track_tone(legacy)));
        }
    }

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

    #[test]
    fn track_height_is_clamped_to_supported_range() {
        assert_eq!(clamp_track_height(0.0), MIN_TRACK_HEIGHT);
        assert_eq!(clamp_track_height(88.0), 88.0);
        assert_eq!(clamp_track_height(10_000.0), MAX_TRACK_HEIGHT);
        assert_eq!(clamp_track_height(f32::NAN), MIN_TRACK_HEIGHT);
    }

    #[test]
    fn add_track_footer_reserves_its_height_and_never_overlaps_the_body() {
        // A timeline with room for the footer (the demo screenshot size).
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(900.0, 200.0));
        let layout = TimelineLayout::for_rect(rect);
        let add_footer = layout.add_footer.expect("footer fits");
        assert!((add_footer.height() - ADD_TRACK_FOOTER_HEIGHT).abs() < 0.01);
        assert!(add_footer.top() >= layout.body.bottom());
        assert_eq!(add_footer.bottom(), layout.footer.top());
        assert_eq!(layout.body.bottom(), add_footer.top());
        assert_eq!(layout.ruler.bottom(), layout.body.top());
        assert_eq!(layout.lanes.left(), HEADER_WIDTH);
        assert_eq!(layout.headers.right(), layout.lanes.left());
        // The body no longer reaches into the footer: the header metadata of
        // the first track cannot be clipped by the add-track strip.
        assert!(layout.body.height() >= 88.0);

        // A short timeline hides the footer instead of squeezing the tracks.
        let short = Rect::from_min_max(pos2(0.0, 0.0), pos2(900.0, 90.0));
        let layout = TimelineLayout::for_rect(short);
        assert!(layout.add_footer.is_none());
        assert_eq!(layout.body.bottom(), layout.footer.top());
    }

    #[test]
    fn vertical_scroll_clamps_with_different_track_heights() {
        assert_eq!(vertical_scroll_max(3.0 * 300.0, 500.0), 400.0);
        assert_eq!(vertical_scroll_max(2.0 * 300.0 + 40.0, 500.0), 140.0);
        assert_eq!(vertical_scroll_max(300.0, 500.0), 0.0);

        assert_eq!(clamp_vertical_scroll(120.0, 900.0, 500.0), 120.0);
        assert_eq!(clamp_vertical_scroll(900.0, 900.0, 500.0), 400.0);
        assert_eq!(clamp_vertical_scroll(-5.0, 900.0, 500.0), 0.0);
        assert_eq!(clamp_vertical_scroll(f32::NAN, 900.0, 500.0), 0.0);
        // A stack that fits never scrolls, regardless of the request.
        assert_eq!(clamp_vertical_scroll(200.0, 300.0, 500.0), 0.0);
    }

    #[test]
    fn vertical_scrollbar_thumb_is_proportional_and_draggable() {
        let lanes = Rect::from_min_max(pos2(210.0, 24.0), pos2(1010.0, 524.0));
        let total = 2000.0;
        let body = 500.0;
        let max_scroll = vertical_scroll_max(total, body);
        let top = vertical_scrollbar(lanes, total, body, 0.0).expect("scrollable");
        let bottom = vertical_scrollbar(lanes, total, body, max_scroll).expect("scrollable");

        let expected_thumb = top.channel.height() * (body / total);
        assert!((top.thumb.height() - expected_thumb).abs() < 0.01);
        assert_eq!(top.thumb.top(), top.channel.top());
        assert!((bottom.thumb.bottom() - bottom.channel.bottom()).abs() < 0.01);

        // Scroll position -> thumb position -> scroll position round-trips.
        let mid_scroll = max_scroll * 0.5;
        let mid_thumb = vertical_scrollbar(lanes, total, body, mid_scroll)
            .expect("scrollable")
            .thumb
            .top();
        let round_trip = scroll_from_thumb_top(top.channel, total, body, mid_thumb);
        assert!((round_trip - mid_scroll).abs() < 0.01);

        // Dragging the thumb to the channel end reaches the last track.
        let dragged = scroll_from_thumb_top(top.channel, total, body, bottom.thumb.top());
        assert!((dragged - max_scroll).abs() < 0.01);
        // Dragging past the end still clamps.
        assert_eq!(
            scroll_from_thumb_top(top.channel, total, body, bottom.thumb.top() + 50.0),
            max_scroll
        );
    }

    #[test]
    fn vertical_scrollbar_is_hidden_when_all_tracks_fit() {
        let lanes = Rect::from_min_max(pos2(210.0, 24.0), pos2(1010.0, 524.0));
        assert!(vertical_scrollbar(lanes, 400.0, 500.0, 0.0).is_none());
        assert!(vertical_scrollbar(lanes, 500.0, 500.0, 0.0).is_none());
        assert!(vertical_scrollbar(lanes, 900.0, 500.0, 0.0).is_some());
    }

    #[test]
    fn horizontal_scrollbar_thumb_is_proportional_and_draggable() {
        let channel = Rect::from_min_max(pos2(420.0, 510.0), pos2(1010.0, 522.0));
        let total = 100.0;
        let visible = 25.0;
        let max_scroll = horizontal_scroll_max(total, visible);

        let start = horizontal_scrollbar(channel, total, visible, 0.0).expect("scrollable");
        let end = horizontal_scrollbar(channel, total, visible, max_scroll).expect("scrollable");

        // The thumb covers the visible fraction of the project.
        let expected_thumb = channel.width() * (visible / total) as f32;
        assert!((start.thumb.width() - expected_thumb).abs() < 0.01);
        assert_eq!(start.thumb.left(), channel.left());
        assert_eq!(start.thumb.top(), channel.top() + 1.0);
        assert!((end.thumb.right() - channel.right()).abs() < 0.01);

        // Scroll offset -> thumb position -> scroll offset round-trips.
        let mid_scroll = max_scroll * 0.5;
        let mid_thumb = horizontal_scrollbar(channel, total, visible, mid_scroll)
            .expect("scrollable")
            .thumb
            .left();
        let round_trip = scroll_from_thumb_left(channel, total, visible, mid_thumb);
        assert!((round_trip - mid_scroll).abs() < 0.01);

        // Dragging the thumb to the channel end reaches the project end.
        let dragged = scroll_from_thumb_left(channel, total, visible, end.thumb.left());
        assert!((dragged - max_scroll).abs() < 0.01);
        // Dragging past the end still clamps.
        assert_eq!(
            scroll_from_thumb_left(channel, total, visible, end.thumb.left() + 50.0),
            max_scroll
        );
    }

    #[test]
    fn horizontal_scrollbar_is_hidden_when_everything_fits() {
        let channel = Rect::from_min_max(pos2(420.0, 510.0), pos2(1010.0, 522.0));
        assert!(horizontal_scrollbar(channel, 10.0, 25.0, 0.0).is_none());
        assert!(horizontal_scrollbar(channel, 10.0, 10.0, 0.0).is_none());
        assert!(horizontal_scrollbar(channel, 100.0, 25.0, 0.0).is_some());
        // A narrow footer channel is not usable.
        let narrow = Rect::from_min_max(pos2(950.0, 510.0), pos2(1000.0, 522.0));
        assert!(horizontal_scrollbar(narrow, 100.0, 25.0, 0.0).is_none());
    }

    #[test]
    fn horizontal_channel_click_skips_one_page_and_clamps() {
        let total = 100.0;
        let visible = 25.0;
        let max_scroll = horizontal_scroll_max(total, visible);

        // Clicking to the right advances one visible page; clicking to the
        // left goes back one page.
        assert_eq!(
            scroll_seconds_after_page(0.0, visible, total, visible),
            visible
        );
        assert_eq!(
            scroll_seconds_after_page(visible, -visible, total, visible),
            0.0
        );
        // Both ends clamp.
        assert_eq!(
            scroll_seconds_after_page(max_scroll, visible, total, visible),
            max_scroll
        );
        assert_eq!(
            scroll_seconds_after_page(0.0, -visible, total, visible),
            0.0
        );
        // Everything visible: a page click never scrolls.
        assert_eq!(scroll_seconds_after_page(0.0, 25.0, 10.0, 25.0), 0.0);
    }

    #[test]
    fn wheel_and_page_scrolling_clamp_to_the_end() {
        let total = 1600.0;
        let body = 400.0;
        let max_scroll = vertical_scroll_max(total, body);

        // Wheel down (negative delta) advances, wheel up goes back.
        assert_eq!(scroll_y_after_wheel(0.0, -120.0, total, body), 120.0);
        assert_eq!(scroll_y_after_wheel(0.0, 10_000.0, total, body), 0.0);
        assert_eq!(
            scroll_y_after_wheel(max_scroll, -10_000.0, total, body),
            max_scroll
        );

        // PageDown advances one page; End reaches the last track; PageUp and
        // Home return to the top.
        assert_eq!(scroll_y_after_page(0.0, body, total, body), 400.0);
        assert_eq!(
            scroll_y_after_page(max_scroll, body, total, body),
            max_scroll
        );
        assert_eq!(scroll_y_after_page(100.0, -body, total, body), 0.0);

        // With everything visible nothing moves.
        assert_eq!(scroll_y_after_wheel(0.0, -500.0, 300.0, 400.0), 0.0);
        assert_eq!(scroll_y_after_page(0.0, 400.0, 300.0, 400.0), 0.0);
    }

    #[test]
    fn dragging_the_header_border_emits_a_single_resize_action() {
        let track_id = TrackId::new();
        let mut track = klyntone_core::Track::new(TrackKind::Audio, "Audio");
        track.id = track_id;
        track.height = 88.0;
        let mut state = TimelineState::default();

        state.begin_track_resize(track_id, 100.0, state.track_height(&track));
        state.update_track_resize(130.0);

        assert_eq!(state.track_height(&track), 118.0);
        assert_eq!(
            state.finish_track_resize(),
            Some(TimelineAction::ResizeTrack {
                track: track_id,
                height: 118.0,
            })
        );
        assert!(state.finish_track_resize().is_none());
    }

    #[test]
    fn resize_drag_respects_limits_and_ignores_noop_gestures() {
        let track_id = TrackId::new();
        let mut state = TimelineState::default();
        state.begin_track_resize(track_id, 0.0, 88.0);
        state.update_track_resize(-1_000.0);
        assert_eq!(
            state.finish_track_resize(),
            Some(TimelineAction::ResizeTrack {
                track: track_id,
                height: MIN_TRACK_HEIGHT,
            })
        );

        state.begin_track_resize(track_id, 0.0, 120.0);
        state.update_track_resize(0.1);
        assert!(state.finish_track_resize().is_none());
    }

    #[test]
    fn waveform_scale_values_are_clamped_to_the_supported_range() {
        assert_eq!(scaled_waveform_value(1.0, 0.0), 1.0);
        assert_eq!(
            scaled_waveform_value(1.0, 100_000.0),
            klyntone_core::MAX_WAVEFORM_SCALE
        );
        assert_eq!(
            scaled_waveform_value(1.0, -100_000.0),
            klyntone_core::MIN_WAVEFORM_SCALE
        );
    }

    #[test]
    fn alt_wheel_gesture_emits_a_single_action_with_the_preview_value() {
        let mut track = klyntone_core::Track::new(TrackKind::Audio, "Audio");
        track.id = TrackId::new();
        let mut state = TimelineState::default();

        state.adjust_waveform_scale(&track, 100.0, 5.0);
        let first = state.track_waveform_scale(&track);
        assert!(first > 1.0, "positive wheel delta must grow the waveform");

        state.adjust_waveform_scale(&track, 100.0, 5.1);
        let expected = state.track_waveform_scale(&track);
        assert!(expected > first);

        // Still inside the settle window: no action yet.
        assert_eq!(state.settle_waveform_scale(5.2), None);
        assert_eq!(
            state.settle_waveform_scale(5.5),
            Some(TimelineAction::SetWaveformScale {
                track: track.id,
                scale: expected,
            })
        );
        // The preview is gone and painting falls back to the persisted value
        // until the application applies the action.
        assert_eq!(state.track_waveform_scale(&track), 1.0);
    }

    #[test]
    fn track_menu_labels_follow_track_state() {
        let mut track = klyntone_core::Track::new(TrackKind::Audio, "Audio");
        assert_eq!(
            track_menu_label(TrackMenuEntry::Rename, &track),
            tr(TextKey::UiTimelineMenuRenameTrack)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::Delete, &track),
            tr(TextKey::UiTimelineMenuDeleteTrack)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::ToggleMute, &track),
            tr(TextKey::UiTimelineMenuMute)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::ToggleSolo, &track),
            tr(TextKey::UiTimelineMenuSolo)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::ToggleArm, &track),
            tr(TextKey::UiTimelineMenuArm)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::HeightSmall, &track),
            tr(TextKey::UiTimelineMenuHeightSmall)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::HeightMedium, &track),
            tr(TextKey::UiTimelineMenuHeightMedium)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::HeightLarge, &track),
            tr(TextKey::UiTimelineMenuHeightLarge)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::ResetWaveformScale, &track),
            tr(TextKey::UiTimelineMenuResetWaveformScale)
        );

        track.muted = true;
        track.solo = true;
        track.armed = true;
        assert_eq!(
            track_menu_label(TrackMenuEntry::ToggleMute, &track),
            tr(TextKey::UiTimelineMenuUnmute)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::ToggleSolo, &track),
            tr(TextKey::UiTimelineMenuUnsolo)
        );
        assert_eq!(
            track_menu_label(TrackMenuEntry::ToggleArm, &track),
            tr(TextKey::UiTimelineMenuDisarm)
        );

        track.clips.push(Clip::new(AssetId::new(), "clip", 0, 100));
        assert_eq!(
            track_menu_label(TrackMenuEntry::Delete, &track),
            tr(TextKey::UiTimelineMenuDeleteTrackConfirm)
        );
    }

    #[test]
    fn track_menu_entries_only_include_applicable_actions() {
        let audio = klyntone_core::Track::new(TrackKind::Audio, "Audio");
        let entries = track_menu_entries(&audio, false, false, false);
        assert!(entries.contains(&TrackMenuEntry::Rename));
        assert!(entries.contains(&TrackMenuEntry::Duplicate));
        assert!(entries.contains(&TrackMenuEntry::Delete));
        assert!(entries.contains(&TrackMenuEntry::AddTrackAfter));
        assert!(entries.contains(&TrackMenuEntry::Color));
        assert!(entries.contains(&TrackMenuEntry::HeightSmall));
        assert!(entries.contains(&TrackMenuEntry::HeightMedium));
        assert!(entries.contains(&TrackMenuEntry::HeightLarge));
        assert!(entries.contains(&TrackMenuEntry::ResetWaveformScale));
        assert!(!entries.contains(&TrackMenuEntry::MoveUp));
        assert!(!entries.contains(&TrackMenuEntry::MoveDown));
        assert!(!entries.contains(&TrackMenuEntry::OpenEditor));
        assert!(!entries.contains(&TrackMenuEntry::OpenClip));

        let movable = track_menu_entries(&audio, true, true, true);
        assert!(movable.contains(&TrackMenuEntry::MoveUp));
        assert!(movable.contains(&TrackMenuEntry::MoveDown));
        assert!(movable.contains(&TrackMenuEntry::OpenClip));
        assert!(!movable.contains(&TrackMenuEntry::OpenEditor));

        let instrument = klyntone_core::Track::new(TrackKind::Instrument, "Synth");
        let entries = track_menu_entries(&instrument, true, true, true);
        assert!(entries.contains(&TrackMenuEntry::OpenEditor));
        assert!(!entries.contains(&TrackMenuEntry::OpenClip));

        let video = klyntone_core::Track::new(TrackKind::Video, "Video");
        let entries = track_menu_entries(&video, true, true, true);
        assert!(!entries.contains(&TrackMenuEntry::ResetWaveformScale));
    }

    fn audio_project(start: i64, offset: i64, duration: i64) -> (Project, TrackId, ClipId) {
        let mut project = Project::new("test", 48_000);
        let track = project.add_track(TrackKind::Audio, "Audio");
        let asset = klyntone_core::Asset {
            id: AssetId::new(),
            path: "test.wav".into(),
            kind: klyntone_core::AssetKind::Audio,
            name: "test.wav".into(),
            sample_rate: 48_000,
            channels: 2,
            duration_samples: 10_000,
            video: None,
        };
        let asset_id = project.add_asset(asset);
        let clip_id = project
            .add_clip(track, Clip::new(asset_id, "clip", start, duration))
            .unwrap();
        project.clip_mut(track, clip_id).unwrap().offset = offset;
        (project, track, clip_id)
    }

    fn drag_state(
        kind: DragKind,
        target: DragTarget,
        track: TrackId,
        clip: ClipId,
        start: i64,
        offset: i64,
        duration: i64,
    ) -> DragState {
        DragState {
            kind,
            target,
            track,
            clip,
            pointer_start_x: 0.0,
            original_start: start,
            original_offset: offset,
            original_duration: duration,
            preview_start: start,
            preview_offset: offset,
            preview_duration: duration,
        }
    }

    #[test]
    fn trim_start_preview_matches_the_applied_project_edit() {
        let (mut project, track, clip) = audio_project(2_000, 1_000, 5_000);
        let mut drag = drag_state(
            DragKind::TrimStart,
            DragTarget::Audio,
            track,
            clip,
            2_000,
            1_000,
            5_000,
        );

        drag.apply_delta(1_500);
        assert_eq!(drag.preview_start, 3_500);
        assert_eq!(drag.preview_offset, 2_500);
        assert_eq!(drag.preview_duration, 3_500);

        project
            .trim_clip_start(track, clip, drag.preview_start)
            .unwrap();
        let stored = project.clip(track, clip).unwrap();
        assert_eq!(
            (stored.start, stored.offset, stored.duration),
            (
                drag.preview_start,
                drag.preview_offset,
                drag.preview_duration
            )
        );
    }

    #[test]
    fn stretching_left_at_offset_zero_keeps_offset_zero_and_grows_duration() {
        let (mut project, track, clip) = audio_project(2_000, 0, 5_000);
        let mut drag = drag_state(
            DragKind::TrimStart,
            DragTarget::Audio,
            track,
            clip,
            2_000,
            0,
            5_000,
        );

        drag.apply_delta(-1_500);
        assert_eq!(drag.preview_start, 500);
        assert_eq!(drag.preview_offset, 0);
        assert_eq!(drag.preview_duration, 6_500);

        project
            .trim_clip_start(track, clip, drag.preview_start)
            .unwrap();
        let stored = project.clip(track, clip).unwrap();
        assert_eq!(stored.start, 500);
        assert_eq!(stored.offset, 0);
        assert_eq!(stored.duration, 6_500);
    }

    #[test]
    fn trim_end_preview_can_exceed_the_asset_and_matches_the_project() {
        let (mut project, track, clip) = audio_project(1_000, 1_000, 4_000);
        let mut drag = drag_state(
            DragKind::TrimEnd,
            DragTarget::Audio,
            track,
            clip,
            1_000,
            1_000,
            4_000,
        );

        // End at 14 000, well beyond the 10 000-sample asset.
        drag.apply_delta(9_000);
        assert_eq!(drag.preview_duration, 13_000);

        project
            .trim_clip_end(track, clip, drag.preview_start + drag.preview_duration)
            .unwrap();
        let stored = project.clip(track, clip).unwrap();
        assert_eq!(stored.start, drag.preview_start);
        assert_eq!(stored.duration, drag.preview_duration);
        assert_eq!(stored.end(), drag.preview_start + drag.preview_duration);
    }

    #[test]
    fn midi_trim_preview_matches_and_keeps_notes_intact() {
        let mut project = Project::new("test", 48_000);
        let track = project.add_track(TrackKind::Instrument, "Synth");
        let mut clip = MidiClip::new("Demo", 2_000, 5_000);
        clip.notes
            .push(klyntone_core::MidiNote::new(60, 100, 0.25, 0.5));
        clip.notes
            .push(klyntone_core::MidiNote::new(67, 100, 2.0, 1.0));
        let notes = clip.notes.clone();
        let clip_id = project.add_midi_clip(track, clip).unwrap();

        let mut start_drag = drag_state(
            DragKind::TrimStart,
            DragTarget::Midi,
            track,
            clip_id,
            2_000,
            0,
            5_000,
        );
        start_drag.apply_delta(1_000);
        assert_eq!(start_drag.preview_start, 3_000);
        assert_eq!(start_drag.preview_duration, 4_000);
        project
            .trim_midi_clip_start(track, clip_id, start_drag.preview_start)
            .unwrap();
        let stored = project.midi_clip(track, clip_id).unwrap();
        assert_eq!(stored.start, start_drag.preview_start);
        assert_eq!(stored.duration, start_drag.preview_duration);
        assert_eq!(stored.notes, notes);

        let mut end_drag = drag_state(
            DragKind::TrimEnd,
            DragTarget::Midi,
            track,
            clip_id,
            3_000,
            0,
            4_000,
        );
        end_drag.apply_delta(3_000);
        assert_eq!(end_drag.preview_duration, 7_000);
        project
            .trim_midi_clip_end(
                track,
                clip_id,
                end_drag.preview_start + end_drag.preview_duration,
            )
            .unwrap();
        let stored = project.midi_clip(track, clip_id).unwrap();
        assert_eq!(stored.start, 3_000);
        assert_eq!(stored.duration, end_drag.preview_duration);
        assert_eq!(stored.notes, notes);
    }

    const SCREEN: egui::Vec2 = egui::Vec2::new(1280.0, 900.0);
    /// Vertical centre of the first (88 px high) track.
    const CLIP_ROW_Y: f32 = RULER_HEIGHT + 44.0;

    fn clip_x(sample: i64) -> f32 {
        HEADER_WIDTH + (sample as f64 / 48_000.0 * 80.0) as f32
    }

    fn interaction_project(kind: TrackKind) -> (Project, TrackId, ClipId) {
        let mut project = Project::new("test", 48_000);
        let track = project.add_track(kind, "Track");
        let asset_kind = if kind == TrackKind::Video {
            klyntone_core::AssetKind::Video
        } else {
            klyntone_core::AssetKind::Audio
        };
        let asset = klyntone_core::Asset {
            id: AssetId::new(),
            path: "test.bin".into(),
            kind: asset_kind,
            name: "test.bin".into(),
            sample_rate: 48_000,
            channels: 2,
            duration_samples: 480_000,
            video: None,
        };
        let asset_id = project.add_asset(asset);
        let clip_id = project
            .add_clip(track, Clip::new(asset_id, "clip", 48_000, 192_000))
            .unwrap();
        (project, track, clip_id)
    }

    fn midi_interaction_project() -> (Project, TrackId, ClipId) {
        let mut project = Project::new("test", 48_000);
        let track = project.add_track(TrackKind::Instrument, "Synth");
        let clip_id = project
            .add_midi_clip(track, MidiClip::new("clip", 48_000, 192_000))
            .unwrap();
        (project, track, clip_id)
    }

    struct TimelineHarness {
        ctx: egui::Context,
        project: Project,
        state: TimelineState,
        icons: IconSet,
        waveforms: HashMap<AssetId, Arc<PeakPyramid>>,
        video_thumbnails: HashMap<AssetId, Arc<Vec<egui::TextureHandle>>>,
        cursor: egui::CursorIcon,
    }

    impl TimelineHarness {
        fn new(project: Project, state: TimelineState) -> Self {
            let ctx = egui::Context::default();
            let icons = IconSet::load(&ctx);
            Self {
                ctx,
                project,
                state,
                icons,
                waveforms: HashMap::new(),
                video_thumbnails: HashMap::new(),
                cursor: egui::CursorIcon::Default,
            }
        }

        fn run(
            &mut self,
            events: Vec<egui::Event>,
            modifiers: egui::Modifiers,
        ) -> Vec<TimelineAction> {
            let mut all_events = vec![egui::Event::ModifiersChanged(modifiers)];
            all_events.extend(events);
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                events: all_events,
                ..Default::default()
            };
            let project = &self.project;
            let state = &mut self.state;
            let icons = &self.icons;
            let waveforms = &self.waveforms;
            let video_thumbnails = &self.video_thumbnails;
            let mut actions = Vec::new();
            let output = self.ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| {
                    let rect = Rect::from_min_size(Pos2::ZERO, SCREEN);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        let response = TimelineWidget {
                            project,
                            state,
                            waveforms,
                            video_thumbnails,
                            icons,
                            playhead: 0,
                            recording: false,
                        }
                        .show(ui);
                        actions.extend(response.actions);
                    });
                });
            });
            self.cursor = output.platform_output.cursor_icon;
            output.drop_without_applying_deltas();
            actions
        }

        fn move_pointer(&mut self, pos: Pos2, modifiers: egui::Modifiers) -> Vec<TimelineAction> {
            self.run(vec![egui::Event::PointerMoved(pos)], modifiers)
        }

        fn press(&mut self, pos: Pos2, modifiers: egui::Modifiers) -> Vec<TimelineAction> {
            self.run(
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                }],
                modifiers,
            )
        }

        fn release(&mut self, pos: Pos2, modifiers: egui::Modifiers) -> Vec<TimelineAction> {
            self.run(
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers,
                }],
                modifiers,
            )
        }

        fn click(&mut self, pos: Pos2, modifiers: egui::Modifiers) -> Vec<TimelineAction> {
            let mut actions = self.move_pointer(pos, modifiers);
            actions.extend(self.press(pos, modifiers));
            actions.extend(self.release(pos, modifiers));
            actions
        }

        fn secondary_click(
            &mut self,
            pos: Pos2,
            modifiers: egui::Modifiers,
        ) -> Vec<TimelineAction> {
            let mut actions = self.move_pointer(pos, modifiers);
            actions.extend(self.run(
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers,
                }],
                modifiers,
            ));
            actions.extend(self.run(
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers,
                }],
                modifiers,
            ));
            actions
        }

        fn drag(
            &mut self,
            from: Pos2,
            to: Pos2,
            modifiers: egui::Modifiers,
        ) -> Vec<TimelineAction> {
            let mut actions = self.move_pointer(from, modifiers);
            actions.extend(self.press(from, modifiers));
            for step in 1..=5 {
                let t = step as f32 / 5.0;
                let pos = Pos2::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
                actions.extend(self.move_pointer(pos, modifiers));
            }
            actions.extend(self.release(to, modifiers));
            actions
        }
    }

    #[test]
    fn clip_edge_zone_is_stable_in_pixels_and_narrow_clips_favour_the_right_edge() {
        // Wide clip: fixed 8 px grab, independent of zoom.
        assert_eq!(clip_edge_at(0.0, 0.0, 200.0), Some(DragKind::TrimStart));
        assert_eq!(clip_edge_at(7.0, 0.0, 200.0), Some(DragKind::TrimStart));
        assert_eq!(clip_edge_at(9.0, 0.0, 200.0), None);
        assert_eq!(clip_edge_at(193.0, 0.0, 200.0), Some(DragKind::TrimEnd));
        assert_eq!(clip_edge_at(191.0, 0.0, 200.0), None);

        // Narrow clip: adaptive zone capped at half the width, right falls
        // first when both zones overlap.
        assert_eq!(clip_edge_grab(20.0), 10.0);
        assert_eq!(clip_edge_at(0.0, 0.0, 20.0), Some(DragKind::TrimStart));
        assert_eq!(clip_edge_at(10.0, 0.0, 20.0), Some(DragKind::TrimEnd));
        assert_eq!(clip_edge_at(20.0, 0.0, 20.0), Some(DragKind::TrimEnd));
    }

    #[test]
    fn hovering_a_clip_edge_shows_the_resize_cursor_before_dragging() {
        let (project, _, _) = interaction_project(TrackKind::Audio);
        let mut harness = TimelineHarness::new(project, TimelineState::default());
        let right = clip_x(240_000);

        harness.move_pointer(Pos2::new(right - 4.0, CLIP_ROW_Y), egui::Modifiers::NONE);
        assert_eq!(harness.cursor, egui::CursorIcon::ResizeHorizontal);

        harness.move_pointer(
            Pos2::new(clip_x(144_000), CLIP_ROW_Y),
            egui::Modifiers::NONE,
        );
        assert_eq!(harness.cursor, egui::CursorIcon::Grab);

        harness.move_pointer(Pos2::new(clip_x(10_000), CLIP_ROW_Y), egui::Modifiers::NONE);
        assert_eq!(harness.cursor, egui::CursorIcon::Default);
    }

    #[test]
    fn pressing_the_right_edge_trims_instead_of_moving() {
        let right = clip_x(240_000);
        for offset in [0.0, 3.0, 6.0] {
            let (project, track, clip) = interaction_project(TrackKind::Audio);
            let state = TimelineState {
                snap_enabled: false,
                ..Default::default()
            };
            let mut harness = TimelineHarness::new(project, state);

            let actions = harness.drag(
                Pos2::new(right - offset, CLIP_ROW_Y),
                Pos2::new(right - offset + 20.0, CLIP_ROW_Y),
                egui::Modifiers::NONE,
            );

            assert!(
                actions.contains(&TimelineAction::TrimClipEnd {
                    track,
                    clip,
                    new_end: 252_000,
                }),
                "press {offset} px from the right edge should trim: {actions:?}"
            );
            assert!(
                !actions
                    .iter()
                    .any(|action| matches!(action, TimelineAction::MoveClip { .. })),
                "edge press must never move the clip: {actions:?}"
            );
            assert_eq!(
                actions
                    .iter()
                    .filter(|action| matches!(action, TimelineAction::TrimClipEnd { .. }))
                    .count(),
                1,
                "a trim gesture must produce a single undoable action"
            );
        }
    }

    #[test]
    fn pressing_the_left_edge_trims_the_start_instead_of_moving() {
        let left = clip_x(48_000);
        for offset in [0.0, 3.0, 6.0] {
            let (project, track, clip) = interaction_project(TrackKind::Audio);
            let state = TimelineState {
                snap_enabled: false,
                ..Default::default()
            };
            let mut harness = TimelineHarness::new(project, state);

            let actions = harness.drag(
                Pos2::new(left + offset, CLIP_ROW_Y),
                Pos2::new(left + offset + 20.0, CLIP_ROW_Y),
                egui::Modifiers::NONE,
            );

            assert!(
                actions.contains(&TimelineAction::TrimClipStart {
                    track,
                    clip,
                    new_start: 60_000,
                }),
                "press {offset} px from the left edge should trim: {actions:?}"
            );
            assert!(
                !actions
                    .iter()
                    .any(|action| matches!(action, TimelineAction::MoveClip { .. })),
                "edge press must never move the clip: {actions:?}"
            );
        }
    }

    #[test]
    fn pressing_the_clip_body_still_moves_it() {
        let (project, track, clip) = interaction_project(TrackKind::Audio);
        let state = TimelineState {
            snap_enabled: false,
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);

        let center = Pos2::new(clip_x(144_000), CLIP_ROW_Y);
        let actions = harness.drag(
            center,
            Pos2::new(center.x + 20.0, center.y),
            egui::Modifiers::NONE,
        );

        assert!(actions.contains(&TimelineAction::MoveClip {
            track,
            clip,
            new_start: 60_000,
        }));
        assert!(
            !actions.iter().any(|action| matches!(
                action,
                TimelineAction::TrimClipStart { .. } | TimelineAction::TrimClipEnd { .. }
            )),
            "body press must not trim: {actions:?}"
        );
    }

    fn interaction_clip_bands() -> EnvelopeBands {
        let lane = Rect::from_min_max(
            pos2(HEADER_WIDTH, RULER_HEIGHT),
            pos2(SCREEN.x, RULER_HEIGHT + 88.0),
        );
        EnvelopeBands::for_clip(clip_rect_from_bounds(clip_x(48_000), clip_x(240_000), lane))
    }

    fn envelope_action(actions: &[TimelineAction]) -> Option<(&[EnvelopePoint], &[EnvelopePoint])> {
        actions.iter().find_map(|action| match action {
            TimelineAction::SetClipEnvelopes { volume, pan, .. } => {
                Some((volume.as_slice(), pan.as_slice()))
            }
            _ => None,
        })
    }

    #[test]
    fn envelope_bands_map_values_to_lines_and_back() {
        let clip_rect = Rect::from_min_max(pos2(0.0, 27.0), pos2(200.0, 109.0));
        let bands = EnvelopeBands::for_clip(clip_rect);

        for value in [0.0, 0.5, 1.0, 1.5, 2.0] {
            let y = bands.y(EnvelopeKind::Volume, value);
            assert!(
                (bands.value_at_y(EnvelopeKind::Volume, y) - value).abs() < 1e-4,
                "volume {value} must round-trip through the band"
            );
        }
        for value in [-1.0, -0.5, 0.0, 0.35, 1.0] {
            let y = bands.y(EnvelopeKind::Pan, value);
            assert!(
                (bands.value_at_y(EnvelopeKind::Pan, y) - value).abs() < 1e-5,
                "pan {value} must round-trip through the band"
            );
        }

        // Pan up = left, down = right; centre is neutral.
        assert!(bands.y(EnvelopeKind::Pan, -1.0) < bands.y(EnvelopeKind::Pan, 0.0));
        assert!(bands.y(EnvelopeKind::Pan, 0.0) < bands.y(EnvelopeKind::Pan, 1.0));
        // Volume 0 (silence) is at the bottom, 2 (+6 dB) at the top.
        assert!(bands.y(EnvelopeKind::Volume, 0.0) > bands.y(EnvelopeKind::Volume, 1.0));
        assert!(bands.y(EnvelopeKind::Volume, 1.0) > bands.y(EnvelopeKind::Volume, 2.0));
    }

    #[test]
    fn volume_band_uses_the_whole_clip_and_a_logarithmic_db_scale() {
        let clip_rect = Rect::from_min_max(pos2(0.0, 27.0), pos2(200.0, 109.0));
        let bands = EnvelopeBands::for_clip(clip_rect);

        // The line starts just below the title strip and reaches the bottom
        // border, leaving a one-pixel margin.
        assert!((bands.volume_top - (clip_rect.top() + CLIP_STRIP_HEIGHT + 1.0)).abs() < 1e-6);
        assert!((bands.volume_bottom - (clip_rect.bottom() - 1.0)).abs() < 1e-6);

        // Ends snap exactly to the clip edges.
        assert_eq!(bands.y(EnvelopeKind::Volume, 0.0), bands.volume_bottom);
        assert_eq!(bands.y(EnvelopeKind::Volume, 2.0), bands.volume_top);
        assert_eq!(
            bands.value_at_y(EnvelopeKind::Volume, bands.volume_bottom + 40.0),
            0.0
        );
        assert_eq!(
            bands.value_at_y(EnvelopeKind::Volume, bands.volume_top - 40.0),
            2.0
        );

        // 0 dB (gain 1.0) sits just under the title strip, well above the pan
        // band, and the dB scale spreads the useful range near 0 dB.
        let span = bands.volume_bottom - bands.volume_top;
        let zero_db = (bands.y(EnvelopeKind::Volume, 1.0) - bands.volume_top) / span;
        assert!(
            (0.08..=0.12).contains(&zero_db),
            "0 dB should sit near 10% from the top, got {zero_db}"
        );
        assert!(bands.y(EnvelopeKind::Volume, 1.0) < bands.pan_top);
        let half_gain = (bands.y(EnvelopeKind::Volume, 0.5) - bands.volume_top) / span;
        assert!(
            (zero_db..0.5).contains(&half_gain),
            "-6 dB (gain 0.5) must sit in the upper part of the scale, got {half_gain}"
        );
    }

    #[test]
    fn envelope_value_readout_formats_db_and_pan() {
        assert_eq!(format_envelope_value(EnvelopeKind::Volume, 0.0), "-inf");
        assert_eq!(format_envelope_value(EnvelopeKind::Volume, 1.0), "0.0 dB");
        assert_eq!(
            format_envelope_value(EnvelopeKind::Volume, 10f32.powf(3.4 / 20.0)),
            "+3.4 dB"
        );
        assert_eq!(
            format_envelope_value(EnvelopeKind::Volume, 10f32.powf(-12.0 / 20.0)),
            "-12.0 dB"
        );
        assert_eq!(
            format_envelope_value(EnvelopeKind::Pan, 0.0),
            tr(TextKey::UiTimelinePanCenter)
        );
        assert_eq!(
            format_envelope_value(EnvelopeKind::Pan, 0.35),
            tr_fmt(TextKey::UiTimelinePanRight, &[("pct", "35")])
        );
        assert_eq!(
            format_envelope_value(EnvelopeKind::Pan, -0.35),
            tr_fmt(TextKey::UiTimelinePanLeft, &[("pct", "35")])
        );
    }

    #[test]
    fn clicking_an_envelope_line_inserts_a_vertex_without_moving_the_clip() {
        let (project, _, _) = interaction_project(TrackKind::Audio);
        let mut harness = TimelineHarness::new(
            project,
            TimelineState {
                snap_enabled: false,
                ..Default::default()
            },
        );
        let bands = interaction_clip_bands();
        let pointer = Pos2::new(
            clip_x(48_000 + 96_000),
            bands.y(EnvelopeKind::Volume, DEFAULT_VOLUME_ENVELOPE),
        );

        let actions = harness.click(pointer, egui::Modifiers::NONE);
        let (volume, pan) =
            envelope_action(&actions).expect("clicking the line must insert a vertex");
        assert_eq!(volume.len(), 1);
        assert!((volume[0].position - 0.5).abs() < 0.02);
        assert!((volume[0].value - DEFAULT_VOLUME_ENVELOPE).abs() < 1e-5);
        assert!(pan.is_empty());
        assert!(
            !actions.iter().any(|action| matches!(
                action,
                TimelineAction::MoveClip { .. }
                    | TimelineAction::TrimClipStart { .. }
                    | TimelineAction::TrimClipEnd { .. }
            )),
            "an envelope click must never move or trim the clip: {actions:?}"
        );
    }

    #[test]
    fn clicking_the_pan_line_edits_only_the_pan_envelope() {
        let (project, _, _) = interaction_project(TrackKind::Audio);
        let mut harness = TimelineHarness::new(
            project,
            TimelineState {
                snap_enabled: false,
                ..Default::default()
            },
        );
        let bands = interaction_clip_bands();
        let pointer = Pos2::new(
            clip_x(48_000 + 96_000),
            bands.y(EnvelopeKind::Pan, DEFAULT_PAN_ENVELOPE),
        );

        let actions = harness.click(pointer, egui::Modifiers::NONE);
        let (volume, pan) = envelope_action(&actions).expect("pan line click must insert a vertex");
        assert!(volume.is_empty());
        assert_eq!(pan.len(), 1);
        assert!((pan[0].position - 0.5).abs() < 0.02);
        assert!((pan[0].value - DEFAULT_PAN_ENVELOPE).abs() < 1e-5);
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, TimelineAction::MoveClip { .. })),
            "a pan edit must not move the clip: {actions:?}"
        );
    }

    #[test]
    fn dragging_an_envelope_vertex_emits_one_action_and_never_moves_the_clip() {
        let (mut project, track, clip) = interaction_project(TrackKind::Audio);
        project.clip_mut(track, clip).unwrap().volume_envelope = vec![
            EnvelopePoint {
                position: 0.25,
                value: 1.0,
            },
            EnvelopePoint {
                position: 0.75,
                value: 1.0,
            },
        ];
        let state = TimelineState {
            snap_enabled: false,
            selected_track: Some(track),
            selected_clip: Some((track, clip)),
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        let bands = interaction_clip_bands();
        let from = Pos2::new(clip_x(48_000 + 48_000), bands.y(EnvelopeKind::Volume, 1.0));
        let to = Pos2::new(clip_x(48_000 + 96_000), bands.y(EnvelopeKind::Volume, 0.5));

        let actions = harness.drag(from, to, egui::Modifiers::NONE);
        let (volume, pan) =
            envelope_action(&actions).expect("the drag must emit a single envelope edit");
        assert_eq!(volume.len(), 2);
        assert!((volume[0].position - 0.5).abs() < 0.03);
        assert!((volume[0].value - 0.5).abs() < 0.05);
        assert!((volume[1].position - 0.75).abs() < 1e-6);
        assert!((volume[1].value - 1.0).abs() < 1e-6);
        assert!(pan.is_empty());
        assert_eq!(
            actions
                .iter()
                .filter(|action| matches!(action, TimelineAction::SetClipEnvelopes { .. }))
                .count(),
            1,
            "the whole drag must be one undoable edit: {actions:?}"
        );
        assert!(
            !actions.iter().any(|action| matches!(
                action,
                TimelineAction::MoveClip { .. }
                    | TimelineAction::TrimClipStart { .. }
                    | TimelineAction::TrimClipEnd { .. }
            )),
            "dragging a vertex must never move or trim the clip: {actions:?}"
        );
    }

    /// Drags the only volume vertex of a clip and returns the edited envelope.
    fn drag_volume_vertex(
        from_value: f32,
        to_y: impl Fn(EnvelopeBands) -> f32,
    ) -> Vec<EnvelopePoint> {
        let (mut project, track, clip) = interaction_project(TrackKind::Audio);
        project.clip_mut(track, clip).unwrap().volume_envelope = vec![EnvelopePoint {
            position: 0.5,
            value: from_value,
        }];
        let state = TimelineState {
            snap_enabled: false,
            selected_track: Some(track),
            selected_clip: Some((track, clip)),
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        let bands = interaction_clip_bands();
        let from = Pos2::new(
            clip_x(48_000 + 96_000),
            bands.y(EnvelopeKind::Volume, from_value),
        );
        let to = Pos2::new(from.x, to_y(bands));
        let actions = harness.drag(from, to, egui::Modifiers::NONE);
        let (volume, _) =
            envelope_action(&actions).expect("the drag must emit a single envelope edit");
        volume.to_vec()
    }

    #[test]
    fn dragging_the_volume_vertex_to_the_clip_edges_reaches_silence_and_maximum() {
        let to_bottom = drag_volume_vertex(1.0, |bands| bands.volume_bottom + 40.0);
        assert_eq!(to_bottom.len(), 1);
        assert_eq!(to_bottom[0].value, 0.0);

        let to_top = drag_volume_vertex(0.0, |bands| bands.volume_top - 40.0);
        assert_eq!(to_top.len(), 1);
        assert_eq!(to_top[0].value, MAX_VOLUME_ENVELOPE);
    }

    #[test]
    fn alt_clicking_an_envelope_vertex_deletes_it() {
        let (mut project, track, clip) = interaction_project(TrackKind::Audio);
        project.clip_mut(track, clip).unwrap().volume_envelope = vec![
            EnvelopePoint {
                position: 0.25,
                value: 1.0,
            },
            EnvelopePoint {
                position: 0.75,
                value: 1.0,
            },
        ];
        let state = TimelineState {
            snap_enabled: false,
            selected_track: Some(track),
            selected_clip: Some((track, clip)),
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        let bands = interaction_clip_bands();
        let pointer = Pos2::new(clip_x(48_000 + 48_000), bands.y(EnvelopeKind::Volume, 1.0));

        let actions = harness.click(pointer, egui::Modifiers::ALT);
        let (volume, pan) = envelope_action(&actions).expect("Alt+click must delete the vertex");
        assert_eq!(volume.len(), 1);
        assert!((volume[0].position - 0.75).abs() < 1e-6);
        assert!(pan.is_empty());
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, TimelineAction::MoveClip { .. })),
            "deleting a vertex must not move the clip: {actions:?}"
        );
    }

    #[test]
    fn right_clicking_an_envelope_vertex_deletes_it_without_the_context_menu() {
        let (mut project, track, clip) = interaction_project(TrackKind::Audio);
        project.clip_mut(track, clip).unwrap().pan_envelope = vec![EnvelopePoint {
            position: 0.5,
            value: 0.0,
        }];
        let state = TimelineState {
            snap_enabled: false,
            selected_track: Some(track),
            selected_clip: Some((track, clip)),
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        let bands = interaction_clip_bands();
        let pointer = Pos2::new(clip_x(48_000 + 96_000), bands.y(EnvelopeKind::Pan, 0.0));

        let actions = harness.secondary_click(pointer, egui::Modifiers::NONE);
        let (volume, pan) = envelope_action(&actions).expect("right click must delete the vertex");
        assert!(volume.is_empty());
        assert!(pan.is_empty());
        assert!(
            harness.state.context_menu_target.is_none(),
            "right clicking a vertex must not open the track menu"
        );
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, TimelineAction::MoveClip { .. })),
            "deleting a vertex must not move the clip: {actions:?}"
        );
    }

    #[test]
    fn edge_trim_respects_the_snap_grid() {
        let (project, track, clip) = interaction_project(TrackKind::Audio);
        let mut harness = TimelineHarness::new(project, TimelineState::default());
        assert!(harness.state.snap_enabled);
        let right = clip_x(240_000);

        let actions = harness.drag(
            Pos2::new(right - 4.0, CLIP_ROW_Y),
            Pos2::new(right - 4.0 + 40.0, CLIP_ROW_Y),
            egui::Modifiers::NONE,
        );

        // 40 px = 0.5 s = one beat at 48 kHz / 120 BPM.
        assert!(actions.contains(&TimelineAction::TrimClipEnd {
            track,
            clip,
            new_end: 264_000,
        }));
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, TimelineAction::MoveClip { .. })),
            "snapped edge press must trim: {actions:?}"
        );
    }

    #[test]
    fn pressing_a_midi_left_edge_trims_it() {
        let (project, track, clip) = midi_interaction_project();
        let state = TimelineState {
            snap_enabled: false,
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        let left = clip_x(48_000);

        let actions = harness.drag(
            Pos2::new(left + 3.0, CLIP_ROW_Y),
            Pos2::new(left + 23.0, CLIP_ROW_Y),
            egui::Modifiers::NONE,
        );

        assert!(actions.contains(&TimelineAction::TrimMidiClipStart {
            track,
            clip,
            new_start: 60_000,
        }));
    }

    #[test]
    fn pressing_a_video_left_edge_trims_it() {
        let (project, track, clip) = interaction_project(TrackKind::Video);
        let state = TimelineState {
            snap_enabled: false,
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        let left = clip_x(48_000);

        let actions = harness.drag(
            Pos2::new(left + 3.0, CLIP_ROW_Y),
            Pos2::new(left + 23.0, CLIP_ROW_Y),
            egui::Modifiers::NONE,
        );

        assert!(actions.contains(&TimelineAction::TrimClipStart {
            track,
            clip,
            new_start: 60_000,
        }));
    }

    #[test]
    fn pressing_the_midi_clip_body_moves_it() {
        let (project, track, clip) = midi_interaction_project();
        let state = TimelineState {
            snap_enabled: false,
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        let center = Pos2::new(clip_x(144_000), CLIP_ROW_Y);

        let actions = harness.drag(
            center,
            Pos2::new(center.x + 20.0, center.y),
            egui::Modifiers::NONE,
        );

        assert!(
            actions.contains(&TimelineAction::MoveMidiClip {
                track,
                clip,
                new_start: 60_000,
            }),
            "dragging the middle of a MIDI clip must emit MoveMidiClip: {actions:?}"
        );
    }

    #[test]
    fn dragging_horizontally_on_the_center_pan_line_moves_the_audio_clip() {
        let (project, track, clip) = interaction_project(TrackKind::Audio);
        let state = TimelineState {
            snap_enabled: false,
            ..Default::default()
        };
        let mut harness = TimelineHarness::new(project, state);
        // Right in the vertical middle of the clip, directly on the neutral Pan 0.0 line.
        let clip_rect = Rect::from_min_max(
            Pos2::new(clip_x(48_000), RULER_HEIGHT + 4.0),
            Pos2::new(clip_x(240_000), RULER_HEIGHT + 64.0),
        );
        let pan_y = EnvelopeBands::for_clip(clip_rect).y(EnvelopeKind::Pan, 0.0);
        let start = Pos2::new(clip_x(144_000), pan_y);

        let actions = harness.drag(
            start,
            Pos2::new(start.x + 20.0, start.y),
            egui::Modifiers::NONE,
        );

        assert!(
            actions.contains(&TimelineAction::MoveClip {
                track,
                clip,
                new_start: 60_000,
            }),
            "horizontal drag across the center of an audio clip must move it: {actions:?}"
        );
    }

    #[test]
    fn hovering_a_clip_body_shows_the_grab_cursor() {
        for kind in [TrackKind::Audio, TrackKind::Instrument] {
            let (project, _, _) = if kind == TrackKind::Instrument {
                midi_interaction_project()
            } else {
                interaction_project(kind)
            };
            let mut harness = TimelineHarness::new(project, TimelineState::default());
            let center = Pos2::new(clip_x(144_000), CLIP_ROW_Y);
            harness.move_pointer(center, egui::Modifiers::NONE);
            assert_eq!(
                harness.cursor,
                egui::CursorIcon::Grab,
                "hovering the body of a {kind:?} clip should show Grab cursor"
            );
        }
    }
}
