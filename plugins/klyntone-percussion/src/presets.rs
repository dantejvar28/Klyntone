//! Embedded factory cinematic presets and clean parameter application.

use nice_plug::params::internals::ParamPtr;
use nice_plug::prelude::{ParamSetter, Params};

use crate::params::{NUM_PADS, PadParamValues, PercussionParams};

/// One factory preset profile covering global Trailer Space and all 8 pads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PercussionPreset {
    /// Display name shown in the top bar preset selector.
    pub name: &'static str,
    /// Short category / vibe tag.
    pub category: &'static str,
    /// Output gain in dB.
    pub output_gain_db: f32,
    /// Global kit tuning in semitones (`-12.0..=12.0`).
    pub kit_tune: f32,
    /// Global kit brightness / tone (`0.0..=1.0`).
    pub kit_tone: f32,
    /// Global ensemble stack / apotheosis layer blend (`0.0..=1.0`).
    pub kit_ensemble: f32,
    /// Trailer Space size (`0..1`).
    pub space_size: f32,
    /// Trailer Space pre-delay (`ms`).
    pub space_predelay_ms: f32,
    /// Trailer Space wet mix (`0..1`).
    pub space_mix: f32,
    /// Trailer Space low-cut (`Hz`).
    pub space_lowcut_hz: f32,
    /// Per-pad parameter settings.
    pub pads: [PadParamValues; NUM_PADS],
}

const fn uniform_pads(
    body: f32,
    sub: f32,
    smash: f32,
    punch: f32,
    drive: f32,
    decay: f32,
    width: f32,
) -> [PadParamValues; NUM_PADS] {
    let p = PadParamValues {
        body,
        sub,
        smash,
        punch,
        drive,
        decay,
        width,
    };
    [p; NUM_PADS]
}

/// Ten contrasting factory cinematic presets.
pub const FACTORY_PRESETS: [PercussionPreset; 10] = [
    // 0: Epic Trailer — Dark Anvil
    PercussionPreset {
        name: "Epic Trailer — Dark Anvil",
        category: "TRAILER",
        output_gain_db: -3.0,
        kit_tune: 0.0,
        kit_tone: 0.78,
        kit_ensemble: 0.25,
        space_size: 0.72,
        space_predelay_ms: 28.0,
        space_mix: 0.35,
        space_lowcut_hz: 110.0,
        pads: [
            PadParamValues::default_for_pad(0),
            PadParamValues::default_for_pad(1),
            PadParamValues::default_for_pad(2),
            PadParamValues::default_for_pad(3),
            PadParamValues::default_for_pad(4),
            PadParamValues::default_for_pad(5),
            PadParamValues::default_for_pad(6),
            PadParamValues::default_for_pad(7),
        ],
    },
    // 1: Abyssal Titan (deep -7 st, dark 0.32, massive sub + canyon)
    PercussionPreset {
        name: "Abyssal Titan",
        category: "CANYON",
        output_gain_db: -3.5,
        kit_tune: -7.0,
        kit_tone: 0.32,
        kit_ensemble: 0.0,
        space_size: 0.96,
        space_predelay_ms: 55.0,
        space_mix: 0.72,
        space_lowcut_hz: 65.0,
        pads: [
            PadParamValues {
                body: 0.55,
                sub: 1.00,
                smash: 0.45,
                punch: 0.10,
                drive: 0.22,
                decay: 1.80,
                width: 1.00,
            },
            PadParamValues {
                body: 0.82,
                sub: 1.00,
                smash: 0.48,
                punch: 0.15,
                drive: 0.24,
                decay: 1.80,
                width: 1.25,
            },
            PadParamValues {
                body: 0.90,
                sub: 1.00,
                smash: 0.42,
                punch: 0.15,
                drive: 0.20,
                decay: 1.85,
                width: 1.10,
            },
            PadParamValues {
                body: 0.78,
                sub: 0.95,
                smash: 0.44,
                punch: 0.12,
                drive: 0.22,
                decay: 1.75,
                width: 1.25,
            },
            PadParamValues {
                body: 0.70,
                sub: 0.90,
                smash: 0.50,
                punch: 0.18,
                drive: 0.28,
                decay: 1.80,
                width: 1.35,
            },
            PadParamValues {
                body: 0.72,
                sub: 0.95,
                smash: 0.52,
                punch: 0.18,
                drive: 0.30,
                decay: 1.80,
                width: 1.40,
            },
            PadParamValues {
                body: 0.84,
                sub: 0.70,
                smash: 0.25,
                punch: -0.20,
                drive: 0.12,
                decay: 1.90,
                width: 1.55,
            },
            PadParamValues {
                body: 0.65,
                sub: 1.00,
                smash: 0.48,
                punch: 0.15,
                drive: 0.26,
                decay: 1.80,
                width: 1.45,
            },
        ],
    },
    // 2: Industrial Wreckage (fierce drive 0.90, smash 0.92, razor punch, tight decay)
    PercussionPreset {
        name: "Industrial Wreckage",
        category: "INDUSTRIAL",
        output_gain_db: -5.5,
        kit_tune: -2.0,
        kit_tone: 0.95,
        kit_ensemble: 0.0,
        space_size: 0.32,
        space_predelay_ms: 12.0,
        space_mix: 0.22,
        space_lowcut_hz: 220.0,
        pads: [
            PadParamValues {
                body: 0.68,
                sub: 0.80,
                smash: 0.90,
                punch: 0.72,
                drive: 0.88,
                decay: 0.55,
                width: 1.10,
            },
            PadParamValues {
                body: 0.90,
                sub: 0.68,
                smash: 0.92,
                punch: 0.78,
                drive: 0.90,
                decay: 0.55,
                width: 1.25,
            },
            PadParamValues {
                body: 0.86,
                sub: 0.74,
                smash: 0.90,
                punch: 0.75,
                drive: 0.86,
                decay: 0.58,
                width: 1.15,
            },
            PadParamValues {
                body: 0.88,
                sub: 0.62,
                smash: 0.92,
                punch: 0.80,
                drive: 0.90,
                decay: 0.52,
                width: 1.30,
            },
            PadParamValues {
                body: 0.98,
                sub: 0.58,
                smash: 0.95,
                punch: 0.84,
                drive: 0.95,
                decay: 0.58,
                width: 1.45,
            },
            PadParamValues {
                body: 0.96,
                sub: 0.68,
                smash: 0.95,
                punch: 0.82,
                drive: 0.95,
                decay: 0.55,
                width: 1.50,
            },
            PadParamValues {
                body: 0.85,
                sub: 0.52,
                smash: 0.85,
                punch: 0.50,
                drive: 0.82,
                decay: 0.60,
                width: 1.40,
            },
            PadParamValues {
                body: 0.80,
                sub: 0.82,
                smash: 0.92,
                punch: 0.78,
                drive: 0.92,
                decay: 0.55,
                width: 1.45,
            },
        ],
    },
    // 3: Tactical Tension (high +4 st, bone-dry claustrophobic, ultra-tight gated 0.28)
    PercussionPreset {
        name: "Tactical Tension",
        category: "TIGHT",
        output_gain_db: -2.5,
        kit_tune: 4.0,
        kit_tone: 0.92,
        kit_ensemble: 0.0,
        space_size: 0.22,
        space_predelay_ms: 8.0,
        space_mix: 0.06,
        space_lowcut_hz: 240.0,
        pads: [
            PadParamValues {
                body: 0.75,
                sub: 0.20,
                smash: 0.38,
                punch: 0.88,
                drive: 0.18,
                decay: 0.28,
                width: 0.75,
            },
            PadParamValues {
                body: 0.92,
                sub: 0.20,
                smash: 0.42,
                punch: 0.88,
                drive: 0.20,
                decay: 0.28,
                width: 0.90,
            },
            PadParamValues {
                body: 0.90,
                sub: 0.22,
                smash: 0.36,
                punch: 0.85,
                drive: 0.16,
                decay: 0.30,
                width: 0.80,
            },
            PadParamValues {
                body: 0.94,
                sub: 0.20,
                smash: 0.44,
                punch: 0.90,
                drive: 0.22,
                decay: 0.26,
                width: 0.95,
            },
            PadParamValues {
                body: 0.90,
                sub: 0.15,
                smash: 0.48,
                punch: 0.92,
                drive: 0.28,
                decay: 0.28,
                width: 1.05,
            },
            PadParamValues {
                body: 0.90,
                sub: 0.18,
                smash: 0.48,
                punch: 0.90,
                drive: 0.28,
                decay: 0.28,
                width: 1.05,
            },
            PadParamValues {
                body: 0.88,
                sub: 0.12,
                smash: 0.25,
                punch: 0.65,
                drive: 0.12,
                decay: 0.32,
                width: 1.10,
            },
            PadParamValues {
                body: 0.84,
                sub: 0.24,
                smash: 0.42,
                punch: 0.86,
                drive: 0.22,
                decay: 0.28,
                width: 1.00,
            },
        ],
    },
    // 4: Taiko War Assault (heavy war drums, -3.5 st, big body + punchy sub)
    PercussionPreset {
        name: "Taiko War Assault",
        category: "WAR DRUMS",
        output_gain_db: -3.5,
        kit_tune: -3.5,
        kit_tone: 0.68,
        kit_ensemble: 0.35,
        space_size: 0.58,
        space_predelay_ms: 22.0,
        space_mix: 0.28,
        space_lowcut_hz: 120.0,
        pads: [
            PadParamValues {
                body: 0.62,
                sub: 0.92,
                smash: 0.60,
                punch: 0.48,
                drive: 0.34,
                decay: 1.15,
                width: 0.90,
            },
            PadParamValues {
                body: 0.98,
                sub: 0.85,
                smash: 0.68,
                punch: 0.58,
                drive: 0.38,
                decay: 1.05,
                width: 1.15,
            },
            PadParamValues {
                body: 0.98,
                sub: 0.90,
                smash: 0.64,
                punch: 0.55,
                drive: 0.35,
                decay: 1.12,
                width: 1.05,
            },
            PadParamValues {
                body: 0.98,
                sub: 0.82,
                smash: 0.68,
                punch: 0.60,
                drive: 0.40,
                decay: 0.98,
                width: 1.20,
            },
            PadParamValues {
                body: 0.84,
                sub: 0.62,
                smash: 0.66,
                punch: 0.52,
                drive: 0.42,
                decay: 0.95,
                width: 1.22,
            },
            PadParamValues {
                body: 0.84,
                sub: 0.70,
                smash: 0.70,
                punch: 0.54,
                drive: 0.44,
                decay: 0.95,
                width: 1.25,
            },
            PadParamValues {
                body: 0.88,
                sub: 0.42,
                smash: 0.30,
                punch: 0.05,
                drive: 0.16,
                decay: 1.20,
                width: 1.35,
            },
            PadParamValues {
                body: 0.75,
                sub: 0.92,
                smash: 0.64,
                punch: 0.45,
                drive: 0.36,
                decay: 1.10,
                width: 1.30,
            },
        ],
    },
    // 5: Cybernetic Hybrid (pure Layer B DSP synth, body=0.0, wide sci-fi hall)
    PercussionPreset {
        name: "Cybernetic Hybrid",
        category: "DSP ONLY",
        output_gain_db: -3.0,
        kit_tune: -1.0,
        kit_tone: 0.82,
        kit_ensemble: 0.0,
        space_size: 0.82,
        space_predelay_ms: 36.0,
        space_mix: 0.45,
        space_lowcut_hz: 140.0,
        pads: uniform_pads(0.0, 1.0, 0.58, 0.62, 0.62, 1.05, 1.50),
    },
    // 6: Cathedral Void (cavernous 5s wash, -5 st, dark 0.40, soft attack)
    PercussionPreset {
        name: "Cathedral Void",
        category: "AMBIENT",
        output_gain_db: -4.0,
        kit_tune: -5.0,
        kit_tone: 0.40,
        kit_ensemble: 0.0,
        space_size: 0.98,
        space_predelay_ms: 65.0,
        space_mix: 0.88,
        space_lowcut_hz: 130.0,
        pads: [
            PadParamValues {
                body: 0.55,
                sub: 0.78,
                smash: 0.18,
                punch: -0.45,
                drive: 0.08,
                decay: 1.90,
                width: 1.45,
            },
            PadParamValues {
                body: 0.55,
                sub: 0.68,
                smash: 0.18,
                punch: -0.45,
                drive: 0.08,
                decay: 1.90,
                width: 1.55,
            },
            PadParamValues {
                body: 0.55,
                sub: 0.72,
                smash: 0.18,
                punch: -0.45,
                drive: 0.08,
                decay: 1.90,
                width: 1.45,
            },
            PadParamValues {
                body: 0.55,
                sub: 0.62,
                smash: 0.18,
                punch: -0.45,
                drive: 0.08,
                decay: 1.90,
                width: 1.55,
            },
            PadParamValues {
                body: 0.55,
                sub: 0.55,
                smash: 0.20,
                punch: -0.45,
                drive: 0.10,
                decay: 1.90,
                width: 1.65,
            },
            PadParamValues {
                body: 0.55,
                sub: 0.58,
                smash: 0.20,
                punch: -0.45,
                drive: 0.10,
                decay: 1.90,
                width: 1.65,
            },
            PadParamValues {
                body: 0.68,
                sub: 0.50,
                smash: 0.12,
                punch: -0.55,
                drive: 0.05,
                decay: 1.95,
                width: 1.75,
            },
            PadParamValues {
                body: 0.55,
                sub: 0.74,
                smash: 0.20,
                punch: -0.45,
                drive: 0.08,
                decay: 1.90,
                width: 1.70,
            },
        ],
    },
    // 7: Raw Acoustic Kit (pure unprocessed CC0 samples, subtle natural room)
    PercussionPreset {
        name: "Raw Acoustic Kit",
        category: "ACOUSTIC",
        output_gain_db: -2.0,
        kit_tune: 0.0,
        kit_tone: 1.00,
        kit_ensemble: 0.0,
        space_size: 0.38,
        space_predelay_ms: 14.0,
        space_mix: 0.14,
        space_lowcut_hz: 150.0,
        pads: uniform_pads(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0),
    },
    // 8: Apotheosis — Doomsday Hit (colossal flammed trailer stack + seismic sub + air burst)
    PercussionPreset {
        name: "Apotheosis — Doomsday Hit",
        category: "APOTHEOSIS",
        output_gain_db: -4.0,
        kit_tune: -4.0,
        kit_tone: 0.72,
        kit_ensemble: 1.00,
        space_size: 0.94,
        space_predelay_ms: 42.0,
        space_mix: 0.62,
        space_lowcut_hz: 75.0,
        pads: [
            // 0: SUB BOOM
            PadParamValues {
                body: 0.85,
                sub: 1.00,
                smash: 0.82,
                punch: 0.72,
                drive: 0.50,
                decay: 1.85,
                width: 1.38,
            },
            // 1: TAIKO ENS
            PadParamValues {
                body: 0.96,
                sub: 0.98,
                smash: 0.84,
                punch: 0.76,
                drive: 0.54,
                decay: 1.75,
                width: 1.48,
            },
            // 2: GRAN CASSA
            PadParamValues {
                body: 0.98,
                sub: 1.00,
                smash: 0.80,
                punch: 0.70,
                drive: 0.48,
                decay: 1.85,
                width: 1.42,
            },
            // 3: WAR TOMS
            PadParamValues {
                body: 0.94,
                sub: 0.95,
                smash: 0.84,
                punch: 0.78,
                drive: 0.56,
                decay: 1.65,
                width: 1.50,
            },
            // 4: ANVIL HIT
            PadParamValues {
                body: 0.95,
                sub: 0.95,
                smash: 0.88,
                punch: 0.80,
                drive: 0.64,
                decay: 1.70,
                width: 1.55,
            },
            // 5: STEEL SLAM
            PadParamValues {
                body: 0.94,
                sub: 0.96,
                smash: 0.88,
                punch: 0.78,
                drive: 0.65,
                decay: 1.70,
                width: 1.58,
            },
            // 6: CYM SWELL
            PadParamValues {
                body: 0.92,
                sub: 0.95,
                smash: 0.78,
                punch: 0.65,
                drive: 0.48,
                decay: 1.90,
                width: 1.60,
            },
            // 7: RISER HIT
            PadParamValues {
                body: 0.90,
                sub: 1.00,
                smash: 0.86,
                punch: 0.74,
                drive: 0.58,
                decay: 1.80,
                width: 1.58,
            },
        ],
    },
    // 9: Titan Finale — War Ensemble (maximum seismic war-drum ensemble + canyon wash)
    PercussionPreset {
        name: "Titan Finale — War Ensemble",
        category: "FINALE",
        output_gain_db: -4.5,
        kit_tune: -6.0,
        kit_tone: 0.62,
        kit_ensemble: 0.90,
        space_size: 0.97,
        space_predelay_ms: 52.0,
        space_mix: 0.70,
        space_lowcut_hz: 65.0,
        pads: [
            // 0: SUB BOOM
            PadParamValues {
                body: 0.90,
                sub: 1.00,
                smash: 0.86,
                punch: 0.58,
                drive: 0.56,
                decay: 1.92,
                width: 1.45,
            },
            // 1: TAIKO ENS
            PadParamValues {
                body: 1.00,
                sub: 1.00,
                smash: 0.88,
                punch: 0.64,
                drive: 0.60,
                decay: 1.85,
                width: 1.56,
            },
            // 2: GRAN CASSA
            PadParamValues {
                body: 1.00,
                sub: 1.00,
                smash: 0.85,
                punch: 0.60,
                drive: 0.55,
                decay: 1.92,
                width: 1.50,
            },
            // 3: WAR TOMS
            PadParamValues {
                body: 1.00,
                sub: 0.98,
                smash: 0.88,
                punch: 0.66,
                drive: 0.62,
                decay: 1.80,
                width: 1.58,
            },
            // 4: ANVIL HIT
            PadParamValues {
                body: 0.96,
                sub: 0.96,
                smash: 0.92,
                punch: 0.74,
                drive: 0.72,
                decay: 1.82,
                width: 1.65,
            },
            // 5: STEEL SLAM
            PadParamValues {
                body: 0.96,
                sub: 0.98,
                smash: 0.92,
                punch: 0.72,
                drive: 0.72,
                decay: 1.82,
                width: 1.68,
            },
            // 6: CYM SWELL
            PadParamValues {
                body: 0.94,
                sub: 0.92,
                smash: 0.76,
                punch: 0.52,
                drive: 0.48,
                decay: 1.95,
                width: 1.72,
            },
            // 7: RISER HIT
            PadParamValues {
                body: 0.95,
                sub: 1.00,
                smash: 0.90,
                punch: 0.66,
                drive: 0.66,
                decay: 1.90,
                width: 1.68,
            },
        ],
    },
];

/// Returns all factory presets.
pub fn factory_presets() -> &'static [PercussionPreset] {
    &FACTORY_PRESETS
}

/// Returns the preset at `index`, clamping safely to the factory bank range.
pub fn preset_by_index(index: usize) -> &'static PercussionPreset {
    &FACTORY_PRESETS[index.min(FACTORY_PRESETS.len() - 1)]
}

/// Applies a factory preset through the editor's [`ParamSetter`] so the host
/// records the automation/state changes cleanly.
pub fn apply_preset(
    preset_index: usize,
    params: &PercussionParams,
    setter: &ParamSetter<'_>,
) -> usize {
    let clamped_index = preset_index.min(FACTORY_PRESETS.len() - 1);
    let preset = &FACTORY_PRESETS[clamped_index];
    let map = params.param_map();
    let targets = preset_targets(clamped_index, preset);

    let mut applied = 0;
    for (id, native) in targets {
        if let Some((_, pointer, _)) = map.iter().find(|(known, _, _)| known == &id)
            && set_param_via_setter(pointer, native, setter)
        {
            applied += 1;
        }
    }
    applied
}

/// Applies a factory preset directly onto `PercussionParams` without a host
/// [`ParamSetter`] (for tests and offline initialization).
pub fn apply_preset_direct(preset_index: usize, params: &PercussionParams) -> usize {
    let clamped_index = preset_index.min(FACTORY_PRESETS.len() - 1);
    let preset = &FACTORY_PRESETS[clamped_index];
    let map = params.param_map();
    let targets = preset_targets(clamped_index, preset);

    let mut applied = 0;
    for (id, native) in targets {
        if let Some((_, pointer, _)) = map.iter().find(|(known, _, _)| known == &id)
            && set_param_direct(pointer, native)
        {
            applied += 1;
        }
    }
    applied
}

fn preset_targets(index: usize, preset: &PercussionPreset) -> Vec<(String, f32)> {
    let mut out = Vec::with_capacity(9 + NUM_PADS * 7);
    out.push(("preset_sel".to_owned(), index as f32));
    out.push(("output_gain".to_owned(), preset.output_gain_db));
    out.push(("kit_tune".to_owned(), preset.kit_tune));
    out.push(("kit_tone".to_owned(), preset.kit_tone));
    out.push(("kit_ensemble".to_owned(), preset.kit_ensemble));
    out.push(("space_size".to_owned(), preset.space_size));
    out.push(("space_predelay".to_owned(), preset.space_predelay_ms));
    out.push(("space_mix".to_owned(), preset.space_mix));
    out.push(("space_lowcut".to_owned(), preset.space_lowcut_hz));

    for (pad_idx, pad) in preset.pads.iter().enumerate() {
        out.push((format!("p{pad_idx}_body"), pad.body));
        out.push((format!("p{pad_idx}_sub"), pad.sub));
        out.push((format!("p{pad_idx}_smash"), pad.smash));
        out.push((format!("p{pad_idx}_punch"), pad.punch));
        out.push((format!("p{pad_idx}_drive"), pad.drive));
        out.push((format!("p{pad_idx}_decay"), pad.decay));
        out.push((format!("p{pad_idx}_width"), pad.width));
    }

    out
}

fn set_param_via_setter(pointer: &ParamPtr, native: f32, setter: &ParamSetter<'_>) -> bool {
    if !native.is_finite() {
        return false;
    }
    let normalized = unsafe { pointer.preview_normalized(native) };
    if !normalized.is_finite() {
        return false;
    }
    let normalized = normalized.clamp(0.0, 1.0);
    unsafe {
        setter.raw_context.raw_begin_set_parameter(*pointer);
        pointer._internal_set_normalized_value(normalized);
        setter
            .raw_context
            .raw_set_parameter_normalized(*pointer, normalized);
        setter.raw_context.raw_end_set_parameter(*pointer);
    }
    true
}

fn set_param_direct(pointer: &ParamPtr, native: f32) -> bool {
    if !native.is_finite() {
        return false;
    }
    let normalized = unsafe { pointer.preview_normalized(native) };
    if !normalized.is_finite() {
        return false;
    }
    let normalized = normalized.clamp(0.0, 1.0);
    unsafe {
        pointer._internal_set_normalized_value(normalized);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_presets_count_and_application() {
        assert_eq!(FACTORY_PRESETS.len(), 10);
        let params = PercussionParams::default();

        for (index, preset) in FACTORY_PRESETS.iter().enumerate() {
            let applied = apply_preset_direct(index, &params);
            assert_eq!(applied, 9 + NUM_PADS * 7);
            assert_eq!(params.preset_sel.value(), index as i32);
            assert!((params.kit_tune.value() - preset.kit_tune).abs() < 1e-4);
            assert!((params.kit_tone.value() - preset.kit_tone).abs() < 1e-4);
            assert!((params.kit_ensemble.value() - preset.kit_ensemble).abs() < 1e-4);
            assert!((params.space_size.value() - preset.space_size).abs() < 1e-4);
            assert!((params.space_mix.value() - preset.space_mix).abs() < 1e-4);
            assert!((params.p0.sub.value() - preset.pads[0].sub).abs() < 1e-4);
            assert!((params.p4.drive.value() - preset.pads[4].drive).abs() < 1e-4);
        }
    }
}
