//! Immutable mix snapshots and the pure, device-independent renderer.
//!
//! The UI/control thread builds a [`MixSnapshot`] and hands it to the engine
//! with [`crate::EngineHandle::load_snapshot`].  The audio callback only ever
//! borrows the snapshot, so editing a project never requires stopping the
//! stream or taking a lock on the audio thread.

use std::sync::Arc;

/// Lowest gain accepted by [`db_to_linear`] (effectively silence).
pub const MIN_GAIN_DB: f32 = -120.0;
/// Highest gain accepted by [`db_to_linear`].
///
/// This keeps pathological values from turning into infinities.  The output
/// stage soft-limits the result anyway.
pub const MAX_GAIN_DB: f32 = 24.0;

/// Point at which the output stage starts its soft knee.
const SOFT_LIMIT_KNEE: f32 = 0.8;

/// Internal chunk size for [`render_block`]'s stack scratch buffer.
const RENDER_CHUNK_FRAMES: usize = 256;

/// Everything the audio callback needs in order to render one project.
///
/// A snapshot is immutable.  The control thread creates a new one whenever the
/// project changes and calls [`crate::EngineHandle::load_snapshot`].
#[derive(Debug, Clone)]
pub struct MixSnapshot {
    /// Sample rate that all positions in this snapshot refer to.
    ///
    /// The engine does not resample.  Build snapshots at
    /// [`crate::EngineStatus::sample_rate`] (or resample the PCM beforehand).
    pub sample_rate: u32,
    pub master_gain_db: f32,
    pub tracks: Vec<TrackMix>,
}

impl Default for MixSnapshot {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: Vec::new(),
        }
    }
}

/// One mixer track.  Solo handling is resolved by the caller before building
/// the snapshot: `muted` is the final audible state of the track.
#[derive(Debug, Clone)]
pub struct TrackMix {
    pub gain_db: f32,
    /// -1.0 (left) ..= 1.0 (right), constant-power law.
    pub pan: f32,
    pub muted: bool,
    pub clips: Vec<ClipMix>,
}

impl Default for TrackMix {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            pan: 0.0,
            muted: false,
            clips: Vec::new(),
        }
    }
}

/// A point of a clip-local linear envelope.
///
/// `position` is relative to the clip (`0.0` = clip start, `1.0` = clip end),
/// so trimming or moving a clip keeps the envelope attached to its content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvelopePoint {
    pub position: f64,
    pub value: f32,
}

/// A region of interleaved PCM placed on the timeline.
#[derive(Debug, Clone)]
pub struct ClipMix {
    /// Timeline position of the first sample, in snapshot-rate samples.
    pub start: i64,
    /// First sample read from `pcm`, in source frames.
    pub offset: i64,
    /// Playback length in snapshot-rate samples.
    pub duration: i64,
    /// Linear fade length at the start, in samples.
    pub fade_in: i64,
    /// Linear fade length at the end, in samples.
    pub fade_out: i64,
    pub gain_db: f32,
    /// Clip-local volume envelope. Values are linear gain multipliers in
    /// `0.0..=2.0` applied on top of `gain_db`; empty means unity.
    pub volume_envelope: Vec<EnvelopePoint>,
    /// Clip-local pan envelope in `-1.0..=1.0`; empty leaves the clip unpanned.
    ///
    /// A non-empty envelope engages a clip pan stage that uses the same
    /// constant-power law as track pan (centre is -3.01 dB per channel), and
    /// the track pan multiplies these gains afterwards. An empty envelope
    /// bypasses the stage entirely, so legacy clips and clips without vertices
    /// keep their previous level.
    pub pan_envelope: Vec<EnvelopePoint>,
    /// Source channel count.  1 = mono, 2 = stereo, >2 = first two channels.
    pub channels: u16,
    /// Interleaved PCM at the snapshot sample rate.
    pub pcm: Arc<Vec<f32>>,
}

/// Convert a gain in decibels to a linear multiplier.
///
/// Values are clamped to [`MIN_GAIN_DB`]..=[`MAX_GAIN_DB`].  NaN maps to
/// silence, which keeps malformed project data from poisoning the mixer.
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    if db.is_nan() {
        return 0.0;
    }
    let db = db.clamp(MIN_GAIN_DB, MAX_GAIN_DB);
    10.0_f32.powf(db / 20.0)
}

/// Linear-to-decibel conversion useful for meters.  Silence maps to
/// [`MIN_GAIN_DB`]; NaN also maps to [`MIN_GAIN_DB`].
#[inline]
pub fn linear_to_db(linear: f32) -> f32 {
    if !linear.is_finite() || linear <= 0.0 {
        return MIN_GAIN_DB;
    }
    (20.0 * linear.log10()).max(MIN_GAIN_DB)
}

/// Render one interleaved block.
///
/// * `playhead` is the timeline position of the first output frame, in
///   snapshot-rate samples.  Negative positions are silent.
/// * `out` is interleaved and must hold whole frames.  A trailing partial frame
///   is left untouched.  `channels == 1` produces a mono downmix; `channels >= 2`
///   writes left/right to the first two channels and silence to the rest.
/// * Tracks marked `muted` are skipped.  Clips contribute only while
///   `playhead + frame` is inside `[clip.start, clip.start + clip.duration)`.
/// * Pan uses the constant-power law: center is -3.01 dB per channel, hard left
///   is `(1, 0)` and hard right is `(0, 1)`.
/// * The master gain is applied last.  Output is passed through a soft knee
///   above 0.8 so that summing many tracks can never produce clipping, NaN or
///   infinity.
///
/// This function performs no I/O and allocates nothing.
pub fn render_block(snapshot: &MixSnapshot, playhead: i64, out: &mut [f32], channels: usize) {
    if channels == 0 {
        return;
    }

    let frames = out.len() / channels;
    let master = db_to_linear(snapshot.master_gain_db);
    let mut scratch = [0.0_f32; RENDER_CHUNK_FRAMES * 2];
    let mut frame = 0;

    while frame < frames {
        let block = (frames - frame).min(RENDER_CHUNK_FRAMES);
        let stereo = &mut scratch[..block * 2];
        mix_block(
            snapshot,
            playhead.saturating_add(frame as i64),
            block,
            stereo,
        );

        for offset in 0..block {
            let left = soft_limit(stereo[offset * 2] * master);
            let right = soft_limit(stereo[offset * 2 + 1] * master);
            let base = (frame + offset) * channels;

            if channels == 1 {
                out[base] = 0.5 * (left + right);
            } else {
                out[base] = left;
                out[base + 1] = right;
                for slot in &mut out[base + 2..base + channels] {
                    *slot = 0.0;
                }
            }
        }

        frame += block;
    }
}

/// Applies the snapshot master gain and the output soft limiter to an
/// interleaved stereo block produced by [`crate::ProjectProcessor`].
///
/// The realtime callback applies the same stage after plugins, so offline
/// renders and playback share the final gain/limiting behaviour.
pub fn apply_master_stage(snapshot: &MixSnapshot, out: &mut [f32], frames: usize) {
    let master = db_to_linear(snapshot.master_gain_db);
    for frame in 0..frames {
        let left = frame * 2;
        let right = left + 1;
        if right >= out.len() {
            break;
        }
        out[left] = soft_limit(out[left] * master);
        out[right] = soft_limit(out[right] * master);
    }
}

/// Mix `frames` frames of unmastered stereo into `out` (`frames * 2` floats).
///
/// Track gain/pan and clip gain are evaluated once per block rather than once
/// per sample.  Used by both [`render_block`] and the audio callback.  Kept free
/// of allocations and locks.
pub(crate) fn mix_block(snapshot: &MixSnapshot, playhead: i64, frames: usize, out: &mut [f32]) {
    let out = &mut out[..frames * 2];
    out.fill(0.0);

    for track in &snapshot.tracks {
        if track.muted {
            continue;
        }
        let track_gain = db_to_linear(track.gain_db);
        if track_gain == 0.0 {
            continue;
        }
        let (pan_left, pan_right) = pan_gains(track.pan);
        render_track_clips(
            track,
            playhead,
            frames,
            out,
            track_gain * pan_left,
            track_gain * pan_right,
        );
    }
}

/// Render one track's clips into `out` without track gain or pan.
///
/// Used by the application's per-track insert processor. Clip gain and fades
/// are still applied. Buses and muted tracks produce silence.
pub fn render_track_source(
    snapshot: &MixSnapshot,
    track_index: usize,
    playhead: i64,
    frames: usize,
    out: &mut [f32],
) -> bool {
    let out = &mut out[..frames * 2];
    out.fill(0.0);
    let Some(track) = snapshot.tracks.get(track_index) else {
        return false;
    };
    if track.muted || track.clips.is_empty() {
        return false;
    }
    render_track_clips(track, playhead, frames, out, 1.0, 1.0);
    true
}

fn render_track_clips(
    track: &TrackMix,
    playhead: i64,
    frames: usize,
    out: &mut [f32],
    gain_left: f32,
    gain_right: f32,
) {
    let playhead_i = playhead as i128;
    let block_end_i = playhead_i + frames as i128;

    for clip in &track.clips {
        if clip.duration <= 0 {
            continue;
        }
        let clip_gain = db_to_linear(clip.gain_db);
        if clip_gain == 0.0 {
            continue;
        }

        let clip_end_i = clip.start as i128 + clip.duration as i128;
        let first_i = (clip.start as i128).max(playhead_i);
        let last_i = clip_end_i.min(block_end_i);
        if first_i >= last_i {
            continue;
        }

        let first_frame = (first_i - playhead_i) as usize;
        let last_frame = (last_i - playhead_i) as usize;
        let duration = clip.duration.max(1);
        let has_volume_envelope = !clip.volume_envelope.is_empty();
        let has_pan_envelope = !clip.pan_envelope.is_empty();

        for frame in first_frame..last_frame {
            let position_i = playhead_i + frame as i128 - clip.start as i128;
            let position = position_i as i64;
            let source_i = clip.offset as i128 + position_i;
            if source_i < 0 || source_i > i64::MAX as i128 {
                continue;
            }

            let envelope = clip_envelope(clip, position);
            if envelope <= 0.0 {
                continue;
            }

            // Clip-local 0.0..=1.0 position used by both envelopes.
            let relative = position as f64 / duration as f64;
            let volume = if has_volume_envelope {
                envelope_value(&clip.volume_envelope, relative, 1.0).clamp(0.0, 2.0)
            } else {
                1.0
            };
            let gain = clip_gain * envelope * volume;
            if gain <= 0.0 {
                continue;
            }

            let (clip_left, clip_right) = read_clip_frame(clip, source_i as i64);
            if has_pan_envelope {
                // The clip envelope pans the clip before the track pan stage,
                // which multiplies these gains afterwards.
                let pan = envelope_value(&clip.pan_envelope, relative, 0.0);
                let (clip_pan_left, clip_pan_right) = pan_gains(pan);
                out[frame * 2] += clip_left * gain * clip_pan_left * gain_left;
                out[frame * 2 + 1] += clip_right * gain * clip_pan_right * gain_right;
            } else {
                out[frame * 2] += clip_left * gain * gain_left;
                out[frame * 2 + 1] += clip_right * gain * gain_right;
            }
        }
    }
}

/// Linearly interpolates a clip-local envelope.
///
/// Empty envelopes return `default`; positions before the first point and
/// after the last point hold the boundary values.
#[inline]
fn envelope_value(points: &[EnvelopePoint], position: f64, default: f32) -> f32 {
    if points.is_empty() {
        return default;
    }
    if !position.is_finite() {
        return default;
    }
    match points.binary_search_by(|point| point.position.total_cmp(&position)) {
        Ok(index) => points[index].value,
        Err(0) => points[0].value,
        Err(index) if index >= points.len() => points[points.len() - 1].value,
        Err(index) => {
            let left = points[index - 1];
            let right = points[index];
            let span = right.position - left.position;
            if span <= f64::EPSILON {
                left.value
            } else {
                let t = ((position - left.position) / span).clamp(0.0, 1.0) as f32;
                left.value + (right.value - left.value) * t
            }
        }
    }
}

/// Calculate the per-channel constant-power pan gains.
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let pan = if pan.is_finite() {
        pan.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
    (angle.cos(), angle.sin())
}

/// Linear fade-in/fade-out envelope for a clip-local position.
#[inline]
fn clip_envelope(clip: &ClipMix, position: i64) -> f32 {
    let duration = clip.duration.max(1);
    let fade_in = clip.fade_in.clamp(0, duration) as f32;
    let fade_out = clip.fade_out.clamp(0, duration) as f32;

    let mut envelope = 1.0_f32;
    if fade_in > 0.0 && (position as f32) < fade_in {
        envelope *= position as f32 / fade_in;
    }

    let remaining = (clip.duration - position) as f32;
    if fade_out > 0.0 && remaining < fade_out {
        envelope *= remaining / fade_out;
    }

    envelope.clamp(0.0, 1.0)
}

/// Read one frame from a clip's interleaved PCM, applying bounds checks and
/// sanitising non-finite samples to silence.
#[inline]
fn read_clip_frame(clip: &ClipMix, source_frame: i64) -> (f32, f32) {
    let channels = clip.channels as usize;
    if channels == 0 {
        return (0.0, 0.0);
    }

    let Some(base) = usize::try_from(source_frame)
        .ok()
        .and_then(|frame| frame.checked_mul(channels))
    else {
        return (0.0, 0.0);
    };

    let read = |index: usize| -> f32 {
        clip.pcm
            .get(index)
            .copied()
            .filter(|sample| sample.is_finite())
            .unwrap_or(0.0)
    };

    if channels == 1 {
        let sample = read(base);
        (sample, sample)
    } else {
        let left = read(base);
        let right = base.checked_add(1).map(read).unwrap_or(0.0);
        (left, right)
    }
}

/// Transparent below 0.8, smoothly saturating towards 1.0 above it.
///
/// Non-finite input is turned into silence.  The function is continuous with a
/// continuous first derivative at the knee, so ordinary material is untouched.
#[inline]
pub(crate) fn soft_limit(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }

    let magnitude = sample.abs();
    if magnitude <= SOFT_LIMIT_KNEE {
        sample
    } else {
        let over = (magnitude - SOFT_LIMIT_KNEE) / (1.0 - SOFT_LIMIT_KNEE);
        let limited = SOFT_LIMIT_KNEE + (1.0 - SOFT_LIMIT_KNEE) * over.tanh();
        limited.copysign(sample)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    const CENTER: f32 = std::f32::consts::FRAC_1_SQRT_2;

    fn clip(pcm: Vec<f32>) -> ClipMix {
        let frames = pcm.len() as i64;
        ClipMix {
            start: 0,
            offset: 0,
            duration: frames,
            fade_in: 0,
            fade_out: 0,
            gain_db: 0.0,
            volume_envelope: Vec::new(),
            pan_envelope: Vec::new(),
            channels: 1,
            pcm: Arc::new(pcm),
        }
    }

    fn snapshot(track: TrackMix) -> MixSnapshot {
        MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![track],
        }
    }

    fn render(snapshot: &MixSnapshot, frames: usize, channels: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * channels];
        render_block(snapshot, 0, &mut out, channels);
        out
    }

    #[test]
    fn silence_without_tracks() {
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: Vec::new(),
        };
        let out = render(&snapshot, 64, 2);
        assert!(out.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn silent_with_inactive_clip() {
        let active = snapshot(TrackMix {
            clips: vec![clip(vec![1.0; 8])],
            ..TrackMix::default()
        });
        let mut out = vec![0.0; 16];
        render_block(&active, 8, &mut out, 2);
        assert!(out.iter().all(|sample| *sample == 0.0));

        // Negative positions are pre-roll silence.  The clip starts at 0, so
        // move it past the rendered range to check the other end.
        let later = snapshot(TrackMix {
            clips: vec![ClipMix {
                start: 10,
                ..clip(vec![1.0; 8])
            }],
            ..TrackMix::default()
        });
        let mut out = vec![0.0; 16];
        render_block(&later, -4, &mut out, 2);
        assert!(out.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn mono_clip_is_centered_with_constant_power() {
        let snapshot = snapshot(TrackMix {
            clips: vec![clip(vec![0.5; 4])],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 4, 2);
        for frame in out.chunks_exact(2) {
            assert_relative_eq!(frame[0], 0.5 * CENTER, epsilon = 1e-6);
            assert_relative_eq!(frame[1], 0.5 * CENTER, epsilon = 1e-6);
        }

        // Mono output is a 50/50 downmix of the limited stereo pair.
        let mono = render(&snapshot, 4, 1);
        for sample in mono {
            assert_relative_eq!(sample, 0.5 * CENTER, epsilon = 1e-6);
        }
    }

    #[test]
    fn clip_gain_and_track_gain_are_applied() {
        let gain_2x_db = 20.0 * 2.0_f32.log10();
        let snapshot = snapshot(TrackMix {
            gain_db: gain_2x_db,
            clips: vec![ClipMix {
                gain_db: gain_2x_db,
                ..clip(vec![0.25; 4])
            }],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 4, 2);
        for frame in out.chunks_exact(2) {
            // 0.25 * 2 * 2 = 1.0 before panning.
            assert_relative_eq!(frame[0], CENTER, epsilon = 1e-6);
            assert_relative_eq!(frame[1], CENTER, epsilon = 1e-6);
        }
    }

    #[test]
    fn fade_in_is_linear() {
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                fade_in: 4,
                ..clip(vec![1.0; 4])
            }],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 4, 2);
        let expected = [0.0, 0.25, 0.5, 0.75];
        for (frame, expected) in out.chunks_exact(2).zip(expected) {
            assert_relative_eq!(frame[0], expected * CENTER, epsilon = 1e-6);
            assert_relative_eq!(frame[1], expected * CENTER, epsilon = 1e-6);
        }
    }

    #[test]
    fn fade_out_is_linear() {
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                fade_out: 4,
                ..clip(vec![1.0; 4])
            }],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 4, 2);
        let expected = [1.0, 0.75, 0.5, 0.25];
        for (frame, expected) in out.chunks_exact(2).zip(expected) {
            assert_relative_eq!(frame[0], expected * CENTER, epsilon = 1e-6);
            assert_relative_eq!(frame[1], expected * CENTER, epsilon = 1e-6);
        }
    }

    fn render_source(snapshot: &MixSnapshot, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        assert!(render_track_source(snapshot, 0, 0, frames, &mut out));
        out
    }

    fn envelope(points: &[(f64, f32)]) -> Vec<EnvelopePoint> {
        points
            .iter()
            .map(|(position, value)| EnvelopePoint {
                position: *position,
                value: *value,
            })
            .collect()
    }

    #[test]
    fn volume_envelope_produces_a_linear_fade() {
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                volume_envelope: envelope(&[(0.0, 1.0), (1.0, 0.0)]),
                ..clip(vec![1.0; 4])
            }],
            ..TrackMix::default()
        });
        let out = render_source(&snapshot, 4);
        // Positions 0.0, 0.25, 0.5, 0.75 -> gains 1.0, 0.75, 0.5, 0.25.
        let expected = [1.0, 0.75, 0.5, 0.25];
        for (frame, expected) in out.chunks_exact(2).zip(expected) {
            assert_relative_eq!(frame[0], expected, epsilon = 1e-6);
            assert_relative_eq!(frame[1], expected, epsilon = 1e-6);
        }
    }

    #[test]
    fn volume_envelope_multiplies_clip_gain() {
        let half_db = 20.0 * 0.5_f32.log10();
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                gain_db: half_db,
                volume_envelope: envelope(&[(0.5, 0.5)]),
                ..clip(vec![0.5; 2])
            }],
            ..TrackMix::default()
        });
        let out = render_source(&snapshot, 2);
        // 0.5 * 0.5 (clip gain) * 0.5 (envelope) = 0.125.
        for frame in out.chunks_exact(2) {
            assert_relative_eq!(frame[0], 0.125, epsilon = 1e-6);
            assert_relative_eq!(frame[1], 0.125, epsilon = 1e-6);
        }
    }

    #[test]
    fn pan_envelope_places_the_clip_on_one_channel() {
        let left = snapshot(TrackMix {
            clips: vec![ClipMix {
                pan_envelope: envelope(&[(0.0, -1.0)]),
                ..clip(vec![0.5; 2])
            }],
            ..TrackMix::default()
        });
        let out = render_source(&left, 2);
        for frame in out.chunks_exact(2) {
            assert_relative_eq!(frame[0], 0.5, epsilon = 1e-6);
            assert_relative_eq!(frame[1], 0.0, epsilon = 1e-6);
        }

        let right = snapshot(TrackMix {
            clips: vec![ClipMix {
                pan_envelope: envelope(&[(0.0, 1.0)]),
                ..clip(vec![0.5; 2])
            }],
            ..TrackMix::default()
        });
        let out = render_source(&right, 2);
        for frame in out.chunks_exact(2) {
            assert_relative_eq!(frame[0], 0.0, epsilon = 1e-6);
            assert_relative_eq!(frame[1], 0.5, epsilon = 1e-6);
        }
    }

    #[test]
    fn pan_envelope_in_between_sweeps_and_clamps() {
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                pan_envelope: envelope(&[(0.0, -1.0), (1.0, 1.0)]),
                ..clip(vec![1.0; 4])
            }],
            ..TrackMix::default()
        });
        let out = render_source(&snapshot, 4);
        // Pan -1.0, -0.5, 0.0, 0.5 across the clip.
        for (frame, pan) in out.chunks_exact(2).zip([-1.0, -0.5, 0.0, 0.5]) {
            let (left, right) = pan_gains(pan);
            assert_relative_eq!(frame[0], left, epsilon = 1e-6);
            assert_relative_eq!(frame[1], right, epsilon = 1e-6);
        }
    }

    #[test]
    fn offset_selects_source_frames() {
        let pcm = vec![0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7];
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                start: 10,
                offset: 2,
                duration: 4,
                ..clip(pcm)
            }],
            ..TrackMix::default()
        });

        let mut out = vec![0.0; 2];
        render_block(&snapshot, 10, &mut out, 2);
        assert_relative_eq!(out[0], 0.2 * CENTER, epsilon = 1e-6);

        render_block(&snapshot, 11, &mut out, 2);
        assert_relative_eq!(out[0], 0.3 * CENTER, epsilon = 1e-6);
        assert_relative_eq!(out[1], 0.3 * CENTER, epsilon = 1e-6);
    }

    #[test]
    fn clip_extended_beyond_its_pcm_renders_silence_after_the_source_end() {
        // Stretching a clip to the right must not repeat the last source
        // sample: the portion beyond the PCM buffer has to stay silent.
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                duration: 8,
                ..clip(vec![0.5; 4])
            }],
            ..TrackMix::default()
        });

        let out = render(&snapshot, 8, 2);
        for (index, frame) in out.chunks_exact(2).enumerate() {
            let expected = if index < 4 { 0.5 * CENTER } else { 0.0 };
            assert_relative_eq!(frame[0], expected, epsilon = 1e-6);
            assert_relative_eq!(frame[1], expected, epsilon = 1e-6);
        }
    }

    #[test]
    fn pan_uses_constant_power_law() {
        let make = |pan| {
            snapshot(TrackMix {
                pan,
                clips: vec![clip(vec![0.5; 2])],
                ..TrackMix::default()
            })
        };

        let left = render(&make(-1.0), 1, 2);
        assert_relative_eq!(left[0], 0.5, epsilon = 1e-6);
        assert_relative_eq!(left[1], 0.0, epsilon = 1e-6);

        let center = render(&make(0.0), 1, 2);
        assert_relative_eq!(center[0], 0.5 * CENTER, epsilon = 1e-6);
        assert_relative_eq!(center[1], 0.5 * CENTER, epsilon = 1e-6);

        let right = render(&make(1.0), 1, 2);
        assert_relative_eq!(right[0], 0.0, epsilon = 1e-6);
        assert_relative_eq!(right[1], 0.5, epsilon = 1e-6);

        for (l, r) in [
            (left[0], left[1]),
            (center[0], center[1]),
            (right[0], right[1]),
        ] {
            // Constant power: l^2 + r^2 stays at 0.25.
            assert_relative_eq!(l * l + r * r, 0.25, epsilon = 1e-6);
        }
    }

    #[test]
    fn muted_track_is_skipped() {
        let snapshot = snapshot(TrackMix {
            muted: true,
            clips: vec![clip(vec![1.0; 4])],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 4, 2);
        assert!(out.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn master_gain_is_applied() {
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 20.0 * 2.0_f32.log10(),
            tracks: vec![TrackMix {
                clips: vec![clip(vec![0.5; 2])],
                ..TrackMix::default()
            }],
        };
        let out = render(&snapshot, 2, 2);
        assert_relative_eq!(out[0], CENTER, epsilon = 1e-6);
        assert_relative_eq!(out[1], CENTER, epsilon = 1e-6);
    }

    #[test]
    fn stereo_clip_keeps_left_and_right_separate() {
        let mut pcm = vec![0.25, -0.5];
        pcm.extend_from_slice(&[0.25, -0.5]);
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                channels: 2,
                ..clip(pcm)
            }],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 2, 2);
        for frame in out.chunks_exact(2) {
            assert_relative_eq!(frame[0], 0.25 * CENTER, epsilon = 1e-6);
            assert_relative_eq!(frame[1], -0.5 * CENTER, epsilon = 1e-6);
        }
    }

    #[test]
    fn extra_output_channels_are_silent() {
        let snapshot = snapshot(TrackMix {
            clips: vec![clip(vec![0.5; 2])],
            ..TrackMix::default()
        });
        let mut out = vec![9.0; 8];
        render_block(&snapshot, 0, &mut out, 4);
        for frame in out.chunks_exact(4) {
            assert_relative_eq!(frame[0], 0.5 * CENTER, epsilon = 1e-6);
            assert_relative_eq!(frame[1], 0.5 * CENTER, epsilon = 1e-6);
            assert_eq!(frame[2], 0.0);
            assert_eq!(frame[3], 0.0);
        }
    }

    #[test]
    fn output_stays_finite_and_bounded() {
        let snapshot = snapshot(TrackMix {
            gain_db: 10_000.0,
            clips: vec![ClipMix {
                gain_db: 10_000.0,
                ..clip(vec![1.0; 8])
            }],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 8, 2);
        assert!(out.iter().all(|sample| sample.is_finite()));
        for sample in out {
            assert!(sample.abs() <= 1.0);
            // Loud material is folded down by the soft knee, not hard-clipped
            // at exactly 1.0 all the time.
            assert!(sample.abs() > 0.99);
        }
    }

    #[test]
    fn non_finite_input_never_escapes() {
        let mut pcm = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0e30, -1.0e30];
        pcm.extend_from_slice(&pcm.clone());
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: 0.0,
            tracks: vec![TrackMix {
                gain_db: 0.0,
                pan: f32::NAN,
                clips: vec![ClipMix {
                    gain_db: f32::INFINITY,
                    channels: 2,
                    ..clip(pcm)
                }],
                ..TrackMix::default()
            }],
        };
        let out = render(&snapshot, 5, 2);
        assert!(out.iter().all(|sample| sample.is_finite()));
        assert!(out.iter().all(|sample| sample.abs() <= 1.0));
    }

    #[test]
    fn nan_gain_is_silence() {
        let snapshot = MixSnapshot {
            sample_rate: 48_000,
            master_gain_db: f32::NAN,
            tracks: vec![TrackMix {
                clips: vec![clip(vec![1.0; 4])],
                ..TrackMix::default()
            }],
        };
        let out = render(&snapshot, 4, 2);
        assert!(out.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn short_pcm_reads_as_silence() {
        let mut pcm = vec![0.5, 0.5];
        pcm.truncate(2);
        let snapshot = snapshot(TrackMix {
            clips: vec![ClipMix {
                duration: 4,
                channels: 2,
                ..clip(pcm)
            }],
            ..TrackMix::default()
        });

        // Only one stereo frame is available; the rest of the requested
        // duration reads as silence.
        let mut out = vec![0.0; 8];
        render_block(&snapshot, 0, &mut out, 2);
        assert_relative_eq!(out[0], 0.5 * CENTER, epsilon = 1e-6);
        assert_relative_eq!(out[1], 0.5 * CENTER, epsilon = 1e-6);
        assert!(out[2..].iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn zero_channels_is_a_noop() {
        let snapshot = snapshot(TrackMix {
            clips: vec![clip(vec![1.0; 4])],
            ..TrackMix::default()
        });
        let mut out = [7.0; 4];
        render_block(&snapshot, 0, &mut out, 0);
        assert_eq!(out, [7.0; 4]);
    }

    #[test]
    fn trailing_partial_frame_is_ignored() {
        let snapshot = snapshot(TrackMix {
            clips: vec![clip(vec![1.0; 4])],
            ..TrackMix::default()
        });
        let mut out = [7.0; 5];
        render_block(&snapshot, 0, &mut out, 2);
        assert_eq!(out[4], 7.0);
        assert_relative_eq!(out[0], CENTER, epsilon = 1e-6);
        assert_relative_eq!(out[2], CENTER, epsilon = 1e-6);
    }

    #[test]
    fn db_conversion_clamps_and_sanitises() {
        assert_relative_eq!(db_to_linear(0.0), 1.0, epsilon = 1e-6);
        assert_relative_eq!(db_to_linear(-6.020_6), 0.5, epsilon = 1e-4);
        assert_eq!(db_to_linear(f32::NAN), 0.0);
        assert_relative_eq!(
            db_to_linear(f32::INFINITY),
            db_to_linear(MAX_GAIN_DB),
            epsilon = 1e-6
        );
        assert_eq!(linear_to_db(0.0), MIN_GAIN_DB);
        assert_relative_eq!(linear_to_db(1.0), 0.0, epsilon = 1e-6);
    }

    #[test]
    fn soft_limit_is_transparent_below_the_knee() {
        for sample in [-0.8, -0.5, 0.0, 0.5, 0.8] {
            assert_eq!(soft_limit(sample), sample);
        }
        // Above the knee the curve starts compressing smoothly towards 1.0.
        assert!(soft_limit(0.9) > 0.8);
        assert!(soft_limit(0.9) < 0.9);
        assert!(soft_limit(1.0e9) <= 1.0);
        assert_eq!(soft_limit(f32::NAN), 0.0);
        assert_eq!(soft_limit(f32::INFINITY), 0.0);
    }

    #[test]
    fn clips_overlap_and_sum() {
        let snapshot = snapshot(TrackMix {
            clips: vec![
                clip(vec![0.25; 4]),
                ClipMix {
                    start: 1,
                    duration: 4,
                    ..clip(vec![0.25; 4])
                },
            ],
            ..TrackMix::default()
        });
        let out = render(&snapshot, 4, 2);
        // frame 0: only the first clip, frame 1..3: both clips.
        assert_relative_eq!(out[0], 0.25 * CENTER, epsilon = 1e-6);
        assert_relative_eq!(out[2], 0.5 * CENTER, epsilon = 1e-6);
        assert_relative_eq!(out[4], 0.5 * CENTER, epsilon = 1e-6);
        assert_relative_eq!(out[6], 0.5 * CENTER, epsilon = 1e-6);
    }
}
