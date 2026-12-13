//! Interactive response editor for the built-in parametric EQ.
//!
//! The widget draws the combined magnitude response of the three bands on a
//! logarithmic frequency axis and lets the user drag the band nodes.  It only
//! reads and writes plain parameter values; the audio model (parameter ids and
//! ranges) stays in `klyntone-dsp`.

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Mesh, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use klyntone_dsp::biquad::{BiquadCoefficients, FilterKind, combined_magnitude_db};
use klyntone_i18n::{TextKey, tr, tr_fmt};

use crate::theme::{font_data, palette};

/// Applies an alpha to a palette token without introducing a new hue.
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Lowest frequency represented by the editor, in Hz.
pub const MIN_FREQUENCY: f32 = 20.0;
/// Highest frequency represented by the editor, in Hz.
pub const MAX_FREQUENCY: f32 = 20_000.0;
/// Vertical half-range of the gain axis, in dB.
pub const GAIN_RANGE_DB: f32 = 18.0;
/// Minimum Q the wheel interaction allows.
pub const MIN_Q: f32 = 0.2;

const NODE_RADIUS: f32 = 7.0;
const NODE_HIT_RADIUS: f32 = 14.0;
const LEFT_MARGIN: f32 = 30.0;
const RIGHT_MARGIN: f32 = 8.0;
const TOP_MARGIN: f32 = 8.0;
const BOTTOM_MARGIN: f32 = 18.0;
const CURVE_SAMPLES: usize = 240;

/// Editable values of one EQ band.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqBandValues {
    pub frequency: f32,
    pub gain_db: f32,
    pub q: f32,
}

/// Static description of one band of the built-in parametric EQ.
#[derive(Debug, Clone, Copy)]
pub struct EqBandDefinition {
    pub name: &'static str,
    pub kind: FilterKind,
    pub frequency_range: (f32, f32),
    pub q_range: (f32, f32),
    pub default_frequency: f32,
    pub default_gain_db: f32,
    pub default_q: f32,
    pub color: Color32,
}

impl EqBandDefinition {
    /// Factory values for this band.
    pub fn default_values(self) -> EqBandValues {
        EqBandValues {
            frequency: self.default_frequency,
            gain_db: self.default_gain_db,
            q: self.default_q,
        }
    }
}

/// The three bands match `PARAMETRIC_EQ_PARAMS` in `klyntone-dsp`:
/// low shelf (80 Hz), peak (1 kHz) and high shelf (10 kHz).
pub const BANDS: [EqBandDefinition; 3] = [
    EqBandDefinition {
        name: "Low Shelf",
        kind: FilterKind::LowShelf,
        frequency_range: (20.0, 1_000.0),
        q_range: (MIN_Q, 5.0),
        default_frequency: 80.0,
        default_gain_db: 0.0,
        default_q: 1.0,
        color: palette::WARNING,
    },
    EqBandDefinition {
        name: "Peak",
        kind: FilterKind::Peak,
        frequency_range: (100.0, 10_000.0),
        q_range: (MIN_Q, 10.0),
        default_frequency: 1_000.0,
        default_gain_db: 0.0,
        default_q: 1.0,
        color: palette::A500,
    },
    EqBandDefinition {
        name: "High Shelf",
        kind: FilterKind::HighShelf,
        frequency_range: (2_000.0, 20_000.0),
        q_range: (MIN_Q, 5.0),
        default_frequency: 10_000.0,
        default_gain_db: 0.0,
        default_q: 1.0,
        color: palette::SUCCESS,
    },
];

/// Parameter ids used by one band: `(gain, frequency, q)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EqParamIds {
    pub gain: u32,
    pub frequency: u32,
    pub q: u32,
}

/// Maps a band index to the ids of the built-in EQ parameters.
pub fn band_param_ids(band: usize) -> Option<EqParamIds> {
    if band >= BANDS.len() {
        return None;
    }
    let base = band as u32 * 3;
    Some(EqParamIds {
        gain: base,
        frequency: base + 1,
        q: base + 2,
    })
}

/// Persistent interaction state of the editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqEditorState {
    pub bands: [EqBandValues; 3],
    pub active_band: usize,
    hovered_band: Option<usize>,
    dragging: Option<usize>,
}

impl Default for EqEditorState {
    fn default() -> Self {
        Self {
            bands: [
                BANDS[0].default_values(),
                BANDS[1].default_values(),
                BANDS[2].default_values(),
            ],
            active_band: 0,
            hovered_band: None,
            dragging: None,
        }
    }
}

impl EqEditorState {
    /// True while a band node is being dragged, so callers can avoid
    /// overwriting the live values with a stale project snapshot.
    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }
}

/// Result of showing the editor for one frame.
#[derive(Debug)]
pub struct EqEditorResponse {
    pub response: Response,
    /// At least one band value changed in this frame.
    pub changed: bool,
    /// The change is finished and should be stored in the project (one undo
    /// entry) instead of only being applied to the live processor.
    pub committed: bool,
    pub active_band: usize,
}

/// Interactive response curve for the built-in parametric EQ.
pub struct EqEditor<'a> {
    state: &'a mut EqEditorState,
    sample_rate: f32,
}

impl<'a> EqEditor<'a> {
    pub fn new(state: &'a mut EqEditorState) -> Self {
        Self {
            state,
            sample_rate: 48_000.0,
        }
    }

    pub fn sample_rate(mut self, sample_rate: f32) -> Self {
        self.sample_rate = sample_rate.max(1.0);
        self
    }

    pub fn show(self, ui: &mut Ui) -> EqEditorResponse {
        let height = 230.0;
        let width = ui.available_width().max(160.0);
        let (response, painter) = ui.allocate_painter(vec2(width, height), Sense::click_and_drag());
        let rect = response.rect;
        let graph = Rect::from_min_max(
            pos2(rect.left() + LEFT_MARGIN, rect.top() + TOP_MARGIN),
            pos2(rect.right() - RIGHT_MARGIN, rect.bottom() - BOTTOM_MARGIN),
        );

        painter.rect_filled(rect, CornerRadius::same(4), palette::N0);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, palette::N5),
            StrokeKind::Inside,
        );

        paint_grid(&painter, graph);
        paint_response(&painter, graph, self.state.bands, self.sample_rate);

        let hover_pos = response.hover_pos();
        self.state.hovered_band =
            hover_pos.and_then(|pos| nearest_band(graph, &self.state.bands, pos));

        let mut changed = false;
        let mut committed = false;

        let reset_frame = response.double_clicked()
            && hover_pos
                .and_then(|pos| nearest_band(graph, &self.state.bands, pos))
                .is_some_and(|index| {
                    reset_band(index, &mut self.state.bands[index]);
                    self.state.active_band = index;
                    self.state.dragging = None;
                    true
                });
        if reset_frame {
            changed = true;
            committed = true;
        }

        if !reset_frame
            && (response.drag_started() || (response.dragged() && self.state.dragging.is_none()))
        {
            self.state.dragging = response
                .interact_pointer_pos()
                .and_then(|pos| nearest_band(graph, &self.state.bands, pos));
        }

        if response.dragged()
            && let (Some(index), Some(pos)) = (self.state.dragging, response.interact_pointer_pos())
        {
            if drag_band(graph, index, &mut self.state.bands[index], pos) {
                changed = true;
            }
            self.state.active_band = index;
        }

        if response.drag_stopped() {
            if self.state.dragging.is_some() {
                committed = true;
            }
            self.state.dragging = None;
        }

        // Safety net: if the button was released without a `drag_stopped`
        // event (for example because the window lost focus), do not keep the
        // editor stuck in dragging mode.
        if self.state.dragging.is_some() && !ui.input(|input| input.pointer.primary_down()) {
            self.state.dragging = None;
        }

        if response.clicked()
            && let Some(index) =
                hover_pos.and_then(|pos| nearest_band(graph, &self.state.bands, pos))
        {
            self.state.active_band = index;
        }

        if let Some(index) = self.state.hovered_band
            && !response.dragged()
        {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 && adjust_q(&BANDS[index], &mut self.state.bands[index], scroll) {
                self.state.active_band = index;
                changed = true;
                committed = true;
            }
        }

        if self.state.hovered_band.is_some() || self.state.dragging.is_some() {
            ui.ctx().set_cursor_icon(if self.state.dragging.is_some() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }

        paint_nodes(&painter, graph, &self.state.bands, self.state.active_band);

        let tooltip = self.state.hovered_band.map(|index| {
            format!(
                "{}: {} · {:+.1} dB · Q {:.2}",
                index + 1,
                format_frequency(self.state.bands[index].frequency),
                self.state.bands[index].gain_db,
                self.state.bands[index].q,
            )
        });
        let mut response = if let Some(text) = tooltip {
            response.on_hover_text(text)
        } else {
            response
        };
        if changed {
            response.mark_changed();
        }

        let response = EqEditorResponse {
            response,
            changed,
            committed,
            active_band: self.state.active_band,
        };

        let active = &self.state.bands[self.state.active_band];
        let band_index = (self.state.active_band + 1).to_string();
        ui.horizontal(|ui| {
            ui.colored_label(
                BANDS[self.state.active_band].color,
                tr_fmt(TextKey::UiEqBandNumber, &[("index", &band_index)]),
            );
            ui.label(
                RichText::new(band_label(BANDS[self.state.active_band].kind))
                    .small()
                    .color(palette::N7),
            );
            ui.label(
                RichText::new(format!(
                    "{} · {:+.1} dB · Q {:.2}",
                    format_frequency(active.frequency),
                    active.gain_db,
                    active.q,
                ))
                .font(font_data(11.0))
                .color(palette::N9),
            );
        });
        ui.label(
            RichText::new(tr(TextKey::UiEqHelpHint))
                .small()
                .color(palette::N7),
        );

        response
    }
}

/// Localized label for a filter kind in the EQ status line.
fn band_label(kind: FilterKind) -> &'static str {
    match kind {
        FilterKind::LowShelf => tr(TextKey::UiEqBandLowShelf),
        FilterKind::Peak => tr(TextKey::UiEqBandPeak),
        FilterKind::HighShelf => tr(TextKey::UiEqBandHighShelf),
        _ => "",
    }
}

/// Maps a frequency in Hz to an X coordinate inside `rect` (log scale).
pub fn frequency_to_x(rect: Rect, frequency: f32) -> f32 {
    let span = (MAX_FREQUENCY / MIN_FREQUENCY).ln();
    let t = (frequency.max(MIN_FREQUENCY) / MIN_FREQUENCY).ln() / span;
    rect.left() + t.clamp(0.0, 1.0) * rect.width()
}

/// Inverse of [`frequency_to_x`], clamped to the visible range.
pub fn x_to_frequency(rect: Rect, x: f32) -> f32 {
    let span = (MAX_FREQUENCY / MIN_FREQUENCY).ln();
    let t = ((x - rect.left()) / rect.width().max(f32::EPSILON)).clamp(0.0, 1.0);
    (MIN_FREQUENCY * (t * span).exp()).clamp(MIN_FREQUENCY, MAX_FREQUENCY)
}

/// Maps a gain in dB to a Y coordinate inside `rect`.
pub fn gain_to_y(rect: Rect, gain_db: f32) -> f32 {
    let t = ((gain_db.clamp(-GAIN_RANGE_DB, GAIN_RANGE_DB) + GAIN_RANGE_DB)
        / (2.0 * GAIN_RANGE_DB))
        .clamp(0.0, 1.0);
    rect.bottom() - t * rect.height()
}

/// Inverse of [`gain_to_y`], clamped to the visible range.
pub fn y_to_gain(rect: Rect, y: f32) -> f32 {
    let t = ((rect.bottom() - y) / rect.height().max(f32::EPSILON)).clamp(0.0, 1.0);
    t * 2.0 * GAIN_RANGE_DB - GAIN_RANGE_DB
}

/// Moves one band node to `pointer`, clamped to the band and axis ranges.
///
/// Returns `true` when at least one value changed.
pub fn drag_band(graph: Rect, band_index: usize, values: &mut EqBandValues, pointer: Pos2) -> bool {
    let Some(definition) = BANDS.get(band_index) else {
        return false;
    };
    let frequency = x_to_frequency(graph, pointer.x)
        .clamp(definition.frequency_range.0, definition.frequency_range.1);
    let gain_db = y_to_gain(graph, pointer.y).clamp(-GAIN_RANGE_DB, GAIN_RANGE_DB);
    let changed = (values.frequency - frequency).abs() > f32::EPSILON
        || (values.gain_db - gain_db).abs() > f32::EPSILON;
    values.frequency = frequency;
    values.gain_db = gain_db;
    changed
}

/// Adjusts the Q of a band from a wheel delta, clamping to its range.
///
/// Returns `true` when the value changed.
pub fn adjust_q(definition: &EqBandDefinition, values: &mut EqBandValues, scroll: f32) -> bool {
    if scroll.abs() <= f32::EPSILON {
        return false;
    }
    let factor = if scroll > 0.0 { 1.15 } else { 1.0 / 1.15 };
    let q = (values.q * factor).clamp(definition.q_range.0, definition.q_range.1);
    let changed = (q - values.q).abs() > f32::EPSILON;
    values.q = q;
    changed
}

/// Restores the factory frequency and gain of a band and sets Q to 1.
pub fn reset_band(band_index: usize, values: &mut EqBandValues) -> bool {
    let Some(definition) = BANDS.get(band_index) else {
        return false;
    };
    let defaults = definition.default_values();
    let changed = *values != defaults;
    *values = defaults;
    changed
}

fn nearest_band(graph: Rect, bands: &[EqBandValues; 3], pointer: Pos2) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (index, band) in bands.iter().enumerate() {
        let center = pos2(
            frequency_to_x(graph, band.frequency),
            gain_to_y(graph, band.gain_db),
        );
        let distance = center.distance(pointer);
        if distance <= NODE_HIT_RADIUS && best.is_none_or(|(_, best)| distance < best) {
            best = Some((index, distance));
        }
    }
    best.map(|(index, _)| index)
}

fn band_coefficients(bands: &[EqBandValues; 3], sample_rate: f32) -> [BiquadCoefficients; 3] {
    std::array::from_fn(|index| {
        let definition = &BANDS[index];
        let band = &bands[index];
        BiquadCoefficients::new(
            definition.kind,
            sample_rate,
            band.frequency,
            band.q,
            band.gain_db,
        )
    })
}

fn paint_grid(painter: &egui::Painter, graph: Rect) {
    const VERTICAL: [f32; 11] = [
        20.0, 30.0, 50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0,
    ];
    const HORIZONTAL: [f32; 7] = [-18.0, -12.0, -6.0, 0.0, 6.0, 12.0, 18.0];

    for frequency in VERTICAL {
        let x = frequency_to_x(graph, frequency);
        let major = matches!(frequency, 100.0 | 1_000.0 | 10_000.0);
        painter.line_segment(
            [pos2(x, graph.top()), pos2(x, graph.bottom())],
            Stroke::new(
                1.0,
                if major {
                    palette::N4
                } else {
                    with_alpha(palette::N5, 102)
                },
            ),
        );
        if matches!(frequency, 100.0 | 1_000.0 | 10_000.0) {
            painter.text(
                pos2(x, graph.bottom() + 2.0),
                Align2::CENTER_TOP,
                format_frequency(frequency),
                font_data(9.0),
                palette::N7,
            );
        }
    }

    for gain in HORIZONTAL {
        let y = gain_to_y(graph, gain);
        let zero = gain.abs() < f32::EPSILON;
        painter.line_segment(
            [pos2(graph.left(), y), pos2(graph.right(), y)],
            Stroke::new(
                1.0,
                if zero {
                    palette::N4
                } else {
                    with_alpha(palette::N5, 102)
                },
            ),
        );
        let label = if gain > 0.0 {
            format!("+{gain:.0}")
        } else {
            format!("{gain:.0}")
        };
        painter.text(
            pos2(graph.left() - 4.0, y),
            Align2::RIGHT_CENTER,
            label,
            font_data(9.0),
            palette::N7,
        );
    }
    painter.text(
        pos2(graph.left() + 2.0, graph.top() + 1.0),
        Align2::LEFT_TOP,
        "dB",
        font_data(9.0),
        palette::N7,
    );
}

fn paint_response(
    painter: &egui::Painter,
    graph: Rect,
    bands: [EqBandValues; 3],
    sample_rate: f32,
) {
    let coefficients = band_coefficients(&bands, sample_rate);
    let baseline = gain_to_y(graph, 0.0);
    let mut points = Vec::with_capacity(CURVE_SAMPLES + 1);
    for index in 0..=CURVE_SAMPLES {
        let t = index as f32 / CURVE_SAMPLES as f32;
        let frequency = MIN_FREQUENCY * (MAX_FREQUENCY / MIN_FREQUENCY).powf(t);
        let db = combined_magnitude_db(&coefficients, frequency, sample_rate);
        points.push(pos2(graph.left() + t * graph.width(), gain_to_y(graph, db)));
    }

    // Shade between the curve and the 0 dB line.
    let mut mesh = Mesh::default();
    let curve_color = with_alpha(palette::A500, 70);
    let baseline_color = with_alpha(palette::A500, 8);
    for pair in points.windows(2) {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(pair[0], curve_color);
        mesh.colored_vertex(pos2(pair[0].x, baseline), baseline_color);
        mesh.colored_vertex(pair[1], curve_color);
        mesh.colored_vertex(pos2(pair[1].x, baseline), baseline_color);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base + 1, base + 3, base + 2);
    }
    painter.add(mesh);

    painter.add(Shape::line(points, Stroke::new(1.8, palette::A500)));
}

fn paint_nodes(
    painter: &egui::Painter,
    graph: Rect,
    bands: &[EqBandValues; 3],
    active_band: usize,
) {
    for (index, band) in bands.iter().enumerate() {
        let center = pos2(
            frequency_to_x(graph, band.frequency),
            gain_to_y(graph, band.gain_db),
        );
        let definition = &BANDS[index];
        painter.line_segment(
            [pos2(center.x, graph.bottom()), center],
            Stroke::new(1.0, definition.color.gamma_multiply(0.35)),
        );
        if index == active_band {
            painter.circle_stroke(center, NODE_RADIUS + 3.0, Stroke::new(1.0, palette::A400));
        }
        painter.circle_filled(center, NODE_RADIUS, definition.color);
        painter.circle_stroke(center, NODE_RADIUS, Stroke::new(1.0, palette::N9));
        painter.text(
            center,
            Align2::CENTER_CENTER,
            (index + 1).to_string(),
            font_data(9.0),
            palette::N0,
        );
    }
}

/// Compact frequency label used by the axis, tooltip and status line.
pub fn format_frequency(frequency: f32) -> String {
    if frequency >= 10_000.0 {
        format!("{:.0} kHz", frequency / 1_000.0)
    } else if frequency >= 1_000.0 {
        let value = frequency / 1_000.0;
        if (value - value.round()).abs() < 0.05 {
            format!("{value:.0} kHz")
        } else {
            format!("{value:.2} kHz")
        }
    } else {
        format!("{frequency:.0} Hz")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph() -> Rect {
        Rect::from_min_max(pos2(30.0, 8.0), pos2(560.0, 250.0))
    }

    #[test]
    fn frequency_axis_round_trips() {
        let rect = graph();
        for frequency in [20.0, 50.0, 100.0, 440.0, 1_000.0, 4_321.0, 20_000.0] {
            let x = frequency_to_x(rect, frequency);
            let back = x_to_frequency(rect, x);
            assert!(
                (back - frequency).abs() / frequency < 1e-4,
                "{frequency} Hz round-tripped to {back} Hz"
            );
        }
    }

    #[test]
    fn freq_axis_is_logarithmic_and_clamped() {
        let rect = graph();
        assert!((frequency_to_x(rect, MIN_FREQUENCY) - rect.left()).abs() < 1e-3);
        assert!((frequency_to_x(rect, MAX_FREQUENCY) - rect.right()).abs() < 1e-3);
        assert!((frequency_to_x(rect, 200.0) - rect.left() - rect.width() / 3.0).abs() < 1e-2);
        assert!((frequency_to_x(rect, 1.0) - rect.left()).abs() < 1e-3);
        assert!((x_to_frequency(rect, -100.0) - MIN_FREQUENCY).abs() < 1e-3);
        assert!((x_to_frequency(rect, rect.right() + 100.0) - MAX_FREQUENCY).abs() < 1e-3);
    }

    #[test]
    fn gain_axis_round_trips() {
        let rect = graph();
        for gain in [-18.0, -9.5, 0.0, 3.0, 12.0, 18.0] {
            let y = gain_to_y(rect, gain);
            let back = y_to_gain(rect, y);
            assert!(
                (back - gain).abs() < 1e-4,
                "{gain} dB round-tripped to {back}"
            );
        }
        assert!((gain_to_y(rect, 18.0) - rect.top()).abs() < 1e-3);
        assert!((gain_to_y(rect, -18.0) - rect.bottom()).abs() < 1e-3);
        assert!((y_to_gain(rect, rect.top()) - 18.0).abs() < 1e-3);
        assert!((y_to_gain(rect, rect.bottom()) + 18.0).abs() < 1e-3);
    }

    #[test]
    fn parameter_ids_match_the_builtin_eq() {
        assert_eq!(
            band_param_ids(0),
            Some(EqParamIds {
                gain: 0,
                frequency: 1,
                q: 2
            })
        );
        assert_eq!(
            band_param_ids(1),
            Some(EqParamIds {
                gain: 3,
                frequency: 4,
                q: 5
            })
        );
        assert_eq!(
            band_param_ids(2),
            Some(EqParamIds {
                gain: 6,
                frequency: 7,
                q: 8
            })
        );
        assert_eq!(band_param_ids(3), None);
    }

    #[test]
    fn dragging_a_node_updates_only_its_band_and_clamps() {
        let rect = graph();
        let mut bands = [
            BANDS[0].default_values(),
            BANDS[1].default_values(),
            BANDS[2].default_values(),
        ];
        let untouched = bands;

        // Drag the mid band to a low-motion point: it must clamp to its range.
        assert!(drag_band(
            rect,
            1,
            &mut bands[1],
            pos2(rect.right(), rect.top())
        ));
        assert!((bands[1].gain_db - GAIN_RANGE_DB).abs() < 1e-4);
        assert!((bands[1].frequency - BANDS[1].frequency_range.1).abs() < 1e-4);
        assert_eq!(bands[0], untouched[0]);
        assert_eq!(bands[2], untouched[2]);

        // The gain is always inside the axis range.
        assert!(drag_band(
            rect,
            1,
            &mut bands[1],
            pos2(rect.left(), rect.bottom())
        ));
        assert!((bands[1].gain_db + GAIN_RANGE_DB).abs() < 1e-4);
        assert!((bands[1].frequency - BANDS[1].frequency_range.0).abs() < 1e-4);

        // The ids written by the app come from the same band index.
        let ids = band_param_ids(1).expect("band 1");
        assert_eq!((ids.gain, ids.frequency, ids.q), (3, 4, 5));
    }

    #[test]
    fn dragging_maps_pointer_to_expected_values() {
        let rect = graph();
        let mut band = BANDS[1].default_values();
        let pos = pos2(frequency_to_x(rect, 2_000.0), gain_to_y(rect, 5.0));
        assert!(drag_band(rect, 1, &mut band, pos));
        assert!((band.frequency - 2_000.0).abs() / 2_000.0 < 1e-4);
        assert!((band.gain_db - 5.0).abs() < 1e-4);
    }

    #[test]
    fn wheel_changes_q_within_range() {
        let definition = BANDS[1];
        let mut band = definition.default_values();
        let original = band.q;
        assert!(adjust_q(&definition, &mut band, 1.0));
        assert!(band.q > original);
        for _ in 0..100 {
            adjust_q(&definition, &mut band, 1.0);
        }
        assert!((band.q - definition.q_range.1).abs() < 1e-4);
        for _ in 0..200 {
            adjust_q(&definition, &mut band, -1.0);
        }
        assert!((band.q - definition.q_range.0).abs() < 1e-4);
        assert!(!adjust_q(&definition, &mut band, 0.0));
    }

    #[test]
    fn double_click_reset_restores_factory_band() {
        let mut band = EqBandValues {
            frequency: 3_500.0,
            gain_db: -12.0,
            q: 6.0,
        };
        assert!(reset_band(2, &mut band));
        assert_eq!(band.frequency, BANDS[2].default_frequency);
        assert_eq!(band.gain_db, BANDS[2].default_gain_db);
        assert_eq!(band.q, 1.0);
        assert!(!reset_band(2, &mut band));
    }

    #[test]
    fn default_state_is_flat() {
        let state = EqEditorState::default();
        for band in state.bands {
            assert_eq!(band.gain_db, 0.0);
        }
        assert!(!state.is_dragging());
    }

    #[test]
    fn frequency_labels_are_compact() {
        assert_eq!(format_frequency(20.0), "20 Hz");
        assert_eq!(format_frequency(100.0), "100 Hz");
        assert_eq!(format_frequency(1_000.0), "1 kHz");
        assert_eq!(format_frequency(10_000.0), "10 kHz");
        assert_eq!(format_frequency(20_000.0), "20 kHz");
    }

    #[test]
    fn editor_paints_without_panicking() {
        let context = egui::Context::default();
        let mut state = EqEditorState::default();
        state.bands[0].gain_db = 4.0;
        state.bands[1].frequency = 2_500.0;
        state.bands[2].q = 2.0;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            let result = EqEditor::new(&mut state).show(ui);
            assert!(result.response.rect.width() > 0.0);
            assert_eq!(result.active_band, 0);
        });
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();
    }
}
