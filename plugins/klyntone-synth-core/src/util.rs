//! Small math and safety helpers shared by the primitives.

/// Values below this magnitude are flushed to zero.
pub const DENORMAL_THRESHOLD: f32 = 1e-20;

/// Flushes denormals below [`DENORMAL_THRESHOLD`] to zero.
///
/// Non-finite values are returned unchanged so stage-level NaN guards can see
/// and reset them instead of silently producing silence.
#[inline]
pub fn flush_denormal(x: f32) -> f32 {
    if x.is_finite() && x.abs() < DENORMAL_THRESHOLD {
        0.0
    } else {
        x
    }
}

/// Converts a fractional MIDI note to Hz using an explicit tuning reference.
///
/// A4 (note 69) equals `tuning_ref_hz`. Invalid inputs produce `0.0`.
#[inline]
pub fn midi_note_to_hz(note: f32, tuning_ref_hz: f32) -> f32 {
    if !note.is_finite() || !tuning_ref_hz.is_finite() || tuning_ref_hz <= 0.0 {
        return 0.0;
    }
    let hz = tuning_ref_hz * 2.0_f32.powf((note - 69.0) / 12.0);
    if hz.is_finite() {
        flush_denormal(hz)
    } else {
        0.0
    }
}

/// Converts decibels to a linear gain.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    if db.is_finite() {
        10.0_f32.powf(db / 20.0)
    } else {
        0.0
    }
}

/// Converts a linear gain to decibels. Zero and negative gains return `-120`.
#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    if gain.is_finite() && gain > 0.0 {
        (20.0 * gain.log10()).max(-120.0)
    } else {
        -120.0
    }
}
