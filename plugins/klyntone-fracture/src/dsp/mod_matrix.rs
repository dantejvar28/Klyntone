//! Fixed macro and performance matrix (architecture §7.11).
//!
//! Macros are performance offsets, not replacements: `d = (macro - 0.5) * 2`
//! lives in `[-1, +1]`, so a macro at `0.5` is neutral. The matrix runs once per
//! block, never per sample, and only touches the flat [`FractureParams`]
//! snapshot. No allocation, no I/O, no locks.

use crate::dsp::ModFrame;
use crate::params::FractureParams;

/// Value of a macro that leaves the base parameters untouched.
pub const MACRO_NEUTRAL: f32 = 0.5;

/// Converts a `0..1` macro to the bipolar offset used by §7.11.
#[inline]
#[must_use]
pub fn macro_delta(value: f32) -> f32 {
    (value.clamp(0.0, 1.0) - MACRO_NEUTRAL) * 2.0
}

#[inline]
fn add_clamped(value: &mut f32, delta: f32, min: f32, max: f32) {
    *value = (*value + delta).clamp(min, max);
}

#[inline]
fn mul_clamped(value: &mut f32, factor: f32, min: f32, max: f32) {
    *value = (*value * factor).clamp(min, max);
}

/// Applies the six macro rows exactly as specified in §7.11.
///
/// The caller (`FractureParams::effective`) clamps again at the end; clamping
/// here keeps each intermediate stage inside the frozen range.
pub fn apply_macros(params: &mut FractureParams) {
    // macro_fracture
    let d = macro_delta(params.main.macro_fracture);
    add_clamped(&mut params.df.level, d, 0.0, 1.0);
    add_clamped(&mut params.df.fracture, 0.6 * d, 0.0, 1.0);
    add_clamped(&mut params.df.fold, 0.5 * d, 0.0, 1.0);

    // macro_resonance
    let d = macro_delta(params.main.macro_resonance);
    add_clamped(&mut params.cr.level, d, 0.0, 1.0);
    add_clamped(&mut params.cr.excitation, 0.5 * d, 0.0, 1.0);
    mul_clamped(&mut params.cr.decay_s, 2.0_f32.powf(1.5 * d), 0.05, 20.0);

    // macro_atmosphere
    let d = macro_delta(params.main.macro_atmosphere);
    add_clamped(&mut params.ca.level, d, 0.0, 1.0);
    add_clamped(&mut params.ca.air, 0.5 * d, 0.0, 1.0);
    add_clamped(&mut params.ca.evolution, 0.4 * d, 0.0, 1.0);

    // macro_collapse
    let d = macro_delta(params.main.macro_collapse);
    add_clamped(&mut params.tc.amount, d, 0.0, 1.0);
    add_clamped(&mut params.tc.feedback, 0.35 * d, 0.0, 0.95);
    add_clamped(&mut params.tc.blur, 0.5 * d, 0.0, 1.0);

    // macro_motion
    let d = macro_delta(params.main.macro_motion);
    add_clamped(&mut params.tm.cutoff_depth, 0.5 * d, 0.0, 1.0);
    add_clamped(&mut params.tm.pitch_depth, 0.5 * d, 0.0, 1.0);
    add_clamped(&mut params.tm.chaos, 0.35 * d, 0.0, 1.0);
    mul_clamped(&mut params.tm.rate_hz, 2.0_f32.powf(2.0 * d), 0.01, 20.0);

    // macro_tone
    let d = macro_delta(params.main.macro_tone);
    add_clamped(&mut params.chain.tone, d, -1.0, 1.0);
    add_clamped(&mut params.chain.eq_high_db, 6.0 * d, -12.0, 12.0);
    add_clamped(&mut params.chain.reverb_damping, -0.4 * d, 0.0, 1.0);
    add_clamped(&mut params.df.drive, 0.3 * d, 0.0, 1.0);
}

/// Applies the eleven identity controls as offsets over the baseline engines.
///
/// The identity matrix is bypassed exactly when every `id_*` is at its
/// compatibility default. Layer-local processing lives in
/// [`crate::dsp::identity`]; this function only shapes the existing DF/CR/CA/
/// PT/TC/Chain parameters so the baseline engines follow the identity gesture.
pub fn apply_identity(params: &mut FractureParams) {
    let id = params.identity;
    if id.is_bypass() {
        return;
    }

    // FRACTURE: the global gesture. It makes the source less stable and the
    // collapse stage more willing to move.
    let f = id.fracture;
    add_clamped(&mut params.df.fracture, 0.35 * f, 0.0, 1.0);
    add_clamped(&mut params.df.fold, 0.20 * f, 0.0, 1.0);
    add_clamped(&mut params.cr.inharmonic, 0.25 * f, 0.0, 1.0);
    add_clamped(&mut params.tc.amount, 0.35 * f, 0.0, 1.0);
    add_clamped(&mut params.ca.evolution, 0.15 * f, 0.0, 1.0);
    add_clamped(&mut params.chain.eq_high_db, 3.0 * f, -12.0, 12.0);
    add_clamped(&mut params.chain.eq_low_db, -2.0 * f, -12.0, 12.0);

    // SHATTER: burst energy, mostly in the transient and the DF discontinuity.
    let sh = id.shatter;
    add_clamped(&mut params.pt.level, 0.25 * sh, 0.0, 1.0);
    add_clamped(&mut params.pt.random, 0.20 * sh, 0.0, 1.0);
    add_clamped(&mut params.df.fracture, 0.15 * sh, 0.0, 1.0);
    add_clamped(&mut params.chain.eq_high_db, 4.0 * sh, -12.0, 12.0);

    // INSTABILITY: secondary clocks and phase loss.
    add_clamped(&mut params.tm.chaos, 0.30 * id.instability, 0.0, 1.0);

    // METALLIC: modal body and high-mid material.
    let me = id.metallic;
    add_clamped(&mut params.cr.level, 0.30 * me, 0.0, 1.0);
    add_clamped(&mut params.cr.inharmonic, 0.35 * me, 0.0, 1.0);
    add_clamped(&mut params.cr.brightness, 0.20 * me, 0.0, 1.0);
    add_clamped(&mut params.chain.eq_high_db, 6.0 * me, -12.0, 12.0);
    add_clamped(&mut params.df.fold, 0.10 * me, 0.0, 1.0);

    // SUCTION: sub drop and gravity.
    let su = id.suction;
    add_clamped(&mut params.df.sub_level, 0.60 * su, 0.0, 1.0);
    add_clamped(&mut params.tc.pitch_drift, 0.30 * su, 0.0, 1.0);
    add_clamped(&mut params.chain.reverb_predelay_ms, 40.0 * su, 0.0, 200.0);

    // TEARING: spectral edges, not a static waveshaper.
    let te = id.tearing;
    add_clamped(&mut params.df.fracture, 0.30 * te, 0.0, 1.0);
    add_clamped(&mut params.df.fold, 0.30 * te, 0.0, 1.0);
    add_clamped(&mut params.cr.resonance, 0.25 * te, 0.0, 1.0);
    add_clamped(&mut params.df.drive, 0.20 * te, 0.0, 1.0);
    add_clamped(&mut params.chain.eq_high_db, 10.0 * te, -12.0, 12.0);

    // COLLAPSE: freeze, smear and feedback.
    let co = id.collapse;
    add_clamped(&mut params.tc.amount, 0.40 * co, 0.0, 1.0);
    add_clamped(&mut params.tc.blur, 0.40 * co, 0.0, 1.0);
    add_clamped(&mut params.tc.feedback, 0.20 * co, 0.0, 0.95);

    // EVOLUTION: slow drift of air and secondary modulation.
    let ev = id.evolution;
    add_clamped(&mut params.ca.evolution, 0.30 * ev, 0.0, 1.0);
    add_clamped(&mut params.tm.tm2_depth, 0.30 * ev, 0.0, 1.0);
    add_clamped(&mut params.tm.chaos, 0.10 * ev, 0.0, 1.0);

    // VOID: negative space; the bus layer performs the actual gate.
    let vo = id.void;
    add_clamped(&mut params.chain.reverb_mix, -0.15 * vo, 0.0, 1.0);
    add_clamped(&mut params.pt.level, -0.10 * vo, 0.0, 1.0);

    // RESONANCE: modal tail and body.
    let re = id.resonance;
    add_clamped(&mut params.cr.level, 0.25 * re, 0.0, 1.0);
    mul_clamped(&mut params.cr.decay_s, 2.0_f32.powf(re), 0.05, 20.0);
    add_clamped(&mut params.cr.brightness, 0.15 * re, 0.0, 1.0);
}

/// Adds live aftertouch, mod wheel, MPE timbre and key tracking.
///
/// `aftertouch`, `modwheel`, `timbre` and `key_note` are runtime fields on
/// [`crate::params::MainParams`], not host parameters. They default to neutral
/// (`key_note = -1` means "no note held"), so the factory snapshot is unchanged
/// by this stage.
pub fn apply_performance(params: &mut FractureParams) {
    let aftertouch = params.main.aftertouch.clamp(0.0, 1.0);
    let modwheel = params.main.modwheel.clamp(0.0, 1.0);
    let timbre = params.main.timbre.clamp(0.0, 1.0);

    let collapse =
        params.main.aftertouch_collapse * aftertouch + params.main.modwheel_collapse * modwheel;
    add_clamped(&mut params.tc.amount, collapse, 0.0, 1.0);

    let resonance = params.main.aftertouch_resonance * aftertouch;
    add_clamped(&mut params.cr.resonance, resonance, 0.0, 1.0);

    // at_timbre (§7.11): PolyBrightness/CC74 opens the fracture and the
    // resonant body; the cutoff contribution is consumed by the engines.
    add_clamped(&mut params.df.fracture, 0.5 * timbre, 0.0, 1.0);
    add_clamped(&mut params.df.fold, 0.25 * timbre, 0.0, 1.0);

    // key_track is additive to cr_key_track, not a replacement (§7.2). It is
    // only applied while a note is held so the factory state stays neutral.
    if params.main.key_note >= 0.0 {
        params.cr.key_track = key_track_sum(params.main.key_track, params.cr.key_track);
    }
}

/// Sums the global and CR key-tracking amounts and clamps to `0..1`.
#[inline]
#[must_use]
pub fn key_track_sum(global: f32, cr: f32) -> f32 {
    (global.clamp(0.0, 1.0) + cr.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// Folds the per-block [`ModFrame`] into the parameters it offsets.
///
/// `tm_collapse_depth` is applied once to the global collapse bus, and
/// `tm_resonance_depth` to the modal bank. Pitch, cutoff and pan are consumed
/// directly by the voice engines.
pub fn apply_mod_frame(params: &mut FractureParams, frame: &ModFrame) {
    add_clamped(&mut params.tc.amount, frame.collapse, 0.0, 1.0);
    add_clamped(&mut params.cr.resonance, frame.resonance, 0.0, 1.0);
}

/// Fixed macro matrix facade used by the engine and by preset/UI code.
#[derive(Clone, Copy, Debug, Default)]
pub struct ModMatrix;

impl ModMatrix {
    /// Creates the fixed routing table.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Applies macros, performance state and clamps (§7.11).
    #[must_use]
    pub fn effective(&self, params: &FractureParams) -> FractureParams {
        params.effective()
    }

    /// Folds a control-rate [`ModFrame`] into the effective parameters.
    pub fn apply_mod_frame(&self, params: &mut FractureParams, frame: &ModFrame) {
        apply_mod_frame(params, frame);
    }

    /// Combines global and CR key tracking.
    #[must_use]
    pub fn key_track(&self, global: f32, cr: f32) -> f32 {
        key_track_sum(global, cr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(left: f32, right: f32) {
        assert!((left - right).abs() < 1e-6, "expected {right}, got {left}");
    }

    #[test]
    fn neutral_macros_are_identity() {
        let params = FractureParams::default();
        let effective = params.effective();
        assert_eq!(effective, params);
    }

    #[test]
    fn macro_delta_is_neutral_at_half() {
        assert_eq!(macro_delta(0.5), 0.0);
        assert_close(macro_delta(1.0), 1.0);
        assert_close(macro_delta(0.0), -1.0);
        // Out-of-range input is clamped before the delta.
        assert_close(macro_delta(2.0), 1.0);
    }

    #[test]
    fn macro_fracture_moves_primary_and_secondaries() {
        let mut params = FractureParams::default();
        params.main.macro_fracture = 1.0;
        let effective = params.effective();
        assert_close(effective.df.level, 1.0); // 0.7 + 1.0 clamped
        assert_close(effective.df.fracture, 0.75); // 0.15 + 0.6
        assert_close(effective.df.fold, 0.5); // 0.0 + 0.5
    }

    #[test]
    fn macro_resonance_decay_is_multiplicative() {
        let mut params = FractureParams::default();
        params.main.macro_resonance = 1.0;
        let effective = params.effective();
        assert_close(effective.cr.decay_s, 3.0 * 2.0_f32.powf(1.5));
        assert_close(effective.cr.level, 1.0);
        assert_close(effective.cr.excitation, 1.0);
    }

    #[test]
    fn macro_motion_rate_is_exponential() {
        let mut params = FractureParams::default();
        params.main.macro_motion = 1.0;
        let effective = params.effective();
        assert_close(effective.tm.rate_hz, 0.5 * 4.0);
        assert_close(effective.tm.cutoff_depth, 0.65);
        assert_close(effective.tm.pitch_depth, 0.58);
        assert_close(effective.tm.chaos, 0.45);
    }

    #[test]
    fn macro_tone_crosses_zero_for_tone() {
        let mut params = FractureParams::default();
        params.main.macro_tone = 0.0;
        let effective = params.effective();
        assert_close(effective.chain.tone, -1.0);
        assert_close(effective.chain.eq_high_db, -6.0);
        assert_close(effective.chain.reverb_damping, 0.9);
        assert_close(effective.df.drive, 0.0);
    }

    #[test]
    fn extremes_are_clamped_to_frozen_ranges() {
        let mut params = FractureParams::default();
        params.main.macro_collapse = 1.0;
        params.main.macro_tone = 1.0;
        params.main.macro_resonance = 0.0;
        let effective = params.effective();
        assert!(effective.tc.amount <= 1.0);
        assert!(effective.tc.feedback <= 0.95);
        assert!(effective.tc.blur <= 1.0);
        assert!(effective.chain.eq_high_db <= 12.0);
        assert!(effective.cr.decay_s >= 0.05);
        assert!(effective.df.drive <= 1.0);
    }

    #[test]
    fn performance_offsets_are_additive() {
        let mut params = FractureParams::default();
        params.main.aftertouch = 1.0;
        params.main.modwheel = 1.0;
        params.main.timbre = 1.0;
        params.main.aftertouch_collapse = 0.4;
        params.main.modwheel_collapse = 0.2;
        params.main.aftertouch_resonance = 0.3;
        params.main.key_note = 60.0;
        let effective = params.effective();
        assert_close(effective.tc.amount, 0.85); // 0.25 + 0.4 + 0.2
        assert_close(effective.cr.resonance, 0.8); // 0.5 + 0.3
        assert_close(effective.df.fracture, 0.65); // 0.15 + 0.5
        assert_close(effective.df.fold, 0.25);
        assert_close(effective.cr.key_track, 1.0); // 0.7 + 0.5 clamped
    }

    #[test]
    fn key_track_is_not_applied_without_held_note() {
        let params = FractureParams::default();
        assert_close(params.effective().cr.key_track, params.cr.key_track);
    }

    #[test]
    fn mod_frame_offsets_collapse_and_resonance() {
        let mut params = FractureParams::default();
        let frame = ModFrame {
            collapse: 0.5,
            resonance: 0.25,
            ..ModFrame::default()
        };
        apply_mod_frame(&mut params, &frame);
        assert_close(params.tc.amount, 0.75);
        assert_close(params.cr.resonance, 0.75);
    }
}
