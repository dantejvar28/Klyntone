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

/// Six factory cinematic presets.
pub const FACTORY_PRESETS: [PercussionPreset; 6] = [
    // 0: Epic Trailer — Dark Anvil
    PercussionPreset {
        name: "Epic Trailer — Dark Anvil",
        category: "TRAILER",
        output_gain_db: -3.0,
        space_size: 0.65,
        space_predelay_ms: 28.0,
        space_mix: 0.30,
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
    // 1: Sub & Taiko Assault
    PercussionPreset {
        name: "Sub & Taiko Assault",
        category: "HYBRID",
        output_gain_db: -2.5,
        space_size: 0.58,
        space_predelay_ms: 22.0,
        space_mix: 0.25,
        space_lowcut_hz: 140.0,
        pads: [
            PadParamValues {
                body: 0.35,
                sub: 1.00,
                smash: 0.45,
                punch: 0.40,
                drive: 0.32,
                decay: 1.35,
                width: 0.55,
            },
            PadParamValues {
                body: 0.80,
                sub: 0.92,
                smash: 0.58,
                punch: 0.55,
                drive: 0.35,
                decay: 1.15,
                width: 1.15,
            },
            PadParamValues {
                body: 0.85,
                sub: 0.95,
                smash: 0.48,
                punch: 0.45,
                drive: 0.28,
                decay: 1.25,
                width: 0.85,
            },
            PadParamValues {
                body: 0.78,
                sub: 0.80,
                smash: 0.55,
                punch: 0.52,
                drive: 0.36,
                decay: 1.00,
                width: 1.20,
            },
            PadParamValues {
                body: 0.72,
                sub: 0.55,
                smash: 0.60,
                punch: 0.45,
                drive: 0.40,
                decay: 0.95,
                width: 1.15,
            },
            PadParamValues {
                body: 0.70,
                sub: 0.65,
                smash: 0.65,
                punch: 0.48,
                drive: 0.44,
                decay: 0.95,
                width: 1.20,
            },
            PadParamValues {
                body: 0.75,
                sub: 0.42,
                smash: 0.20,
                punch: 0.00,
                drive: 0.15,
                decay: 1.20,
                width: 1.35,
            },
            PadParamValues {
                body: 0.50,
                sub: 0.95,
                smash: 0.52,
                punch: 0.35,
                drive: 0.36,
                decay: 1.15,
                width: 1.25,
            },
        ],
    },
    // 2: Industrial Steel
    PercussionPreset {
        name: "Industrial Steel",
        category: "INDUSTRIAL",
        output_gain_db: -4.0,
        space_size: 0.52,
        space_predelay_ms: 16.0,
        space_mix: 0.24,
        space_lowcut_hz: 185.0,
        pads: [
            PadParamValues {
                body: 0.40,
                sub: 0.85,
                smash: 0.65,
                punch: 0.50,
                drive: 0.58,
                decay: 0.90,
                width: 0.75,
            },
            PadParamValues {
                body: 0.75,
                sub: 0.60,
                smash: 0.70,
                punch: 0.58,
                drive: 0.62,
                decay: 0.82,
                width: 1.15,
            },
            PadParamValues {
                body: 0.72,
                sub: 0.68,
                smash: 0.68,
                punch: 0.52,
                drive: 0.55,
                decay: 0.85,
                width: 0.95,
            },
            PadParamValues {
                body: 0.78,
                sub: 0.55,
                smash: 0.72,
                punch: 0.62,
                drive: 0.65,
                decay: 0.78,
                width: 1.25,
            },
            PadParamValues {
                body: 0.95,
                sub: 0.62,
                smash: 0.86,
                punch: 0.70,
                drive: 0.82,
                decay: 0.88,
                width: 1.45,
            },
            PadParamValues {
                body: 0.92,
                sub: 0.72,
                smash: 0.90,
                punch: 0.68,
                drive: 0.85,
                decay: 0.84,
                width: 1.50,
            },
            PadParamValues {
                body: 0.80,
                sub: 0.48,
                smash: 0.50,
                punch: 0.20,
                drive: 0.45,
                decay: 0.95,
                width: 1.40,
            },
            PadParamValues {
                body: 0.65,
                sub: 0.88,
                smash: 0.75,
                punch: 0.55,
                drive: 0.70,
                decay: 0.92,
                width: 1.45,
            },
        ],
    },
    // 3: Abyssal Gran Cassa
    PercussionPreset {
        name: "Abyssal Gran Cassa",
        category: "CANYON",
        output_gain_db: -3.5,
        space_size: 0.92,
        space_predelay_ms: 48.0,
        space_mix: 0.48,
        space_lowcut_hz: 75.0,
        pads: [
            PadParamValues {
                body: 0.50,
                sub: 0.95,
                smash: 0.30,
                punch: 0.15,
                drive: 0.18,
                decay: 1.55,
                width: 0.80,
            },
            PadParamValues {
                body: 0.90,
                sub: 0.74,
                smash: 0.34,
                punch: 0.22,
                drive: 0.20,
                decay: 1.45,
                width: 1.20,
            },
            PadParamValues {
                body: 1.00,
                sub: 0.88,
                smash: 0.36,
                punch: 0.25,
                drive: 0.22,
                decay: 1.60,
                width: 1.05,
            },
            PadParamValues {
                body: 0.88,
                sub: 0.68,
                smash: 0.32,
                punch: 0.20,
                drive: 0.18,
                decay: 1.40,
                width: 1.25,
            },
            PadParamValues {
                body: 0.78,
                sub: 0.52,
                smash: 0.40,
                punch: 0.28,
                drive: 0.26,
                decay: 1.45,
                width: 1.30,
            },
            PadParamValues {
                body: 0.76,
                sub: 0.60,
                smash: 0.42,
                punch: 0.28,
                drive: 0.28,
                decay: 1.40,
                width: 1.35,
            },
            PadParamValues {
                body: 0.94,
                sub: 0.40,
                smash: 0.18,
                punch: -0.15,
                drive: 0.10,
                decay: 1.70,
                width: 1.60,
            },
            PadParamValues {
                body: 0.62,
                sub: 0.86,
                smash: 0.38,
                punch: 0.20,
                drive: 0.24,
                decay: 1.50,
                width: 1.45,
            },
        ],
    },
    // 4: Cinematic Tension
    PercussionPreset {
        name: "Cinematic Tension",
        category: "TENSION",
        output_gain_db: -3.0,
        space_size: 0.78,
        space_predelay_ms: 34.0,
        space_mix: 0.38,
        space_lowcut_hz: 160.0,
        pads: [
            PadParamValues {
                body: 0.42,
                sub: 0.86,
                smash: 0.28,
                punch: 0.10,
                drive: 0.16,
                decay: 1.30,
                width: 0.90,
            },
            PadParamValues {
                body: 0.76,
                sub: 0.58,
                smash: 0.30,
                punch: 0.18,
                drive: 0.20,
                decay: 1.15,
                width: 1.30,
            },
            PadParamValues {
                body: 0.80,
                sub: 0.62,
                smash: 0.26,
                punch: 0.15,
                drive: 0.15,
                decay: 1.25,
                width: 1.10,
            },
            PadParamValues {
                body: 0.92,
                sub: 0.64,
                smash: 0.38,
                punch: 0.26,
                drive: 0.24,
                decay: 1.10,
                width: 1.40,
            },
            PadParamValues {
                body: 0.70,
                sub: 0.42,
                smash: 0.36,
                punch: 0.22,
                drive: 0.30,
                decay: 1.20,
                width: 1.45,
            },
            PadParamValues {
                body: 0.68,
                sub: 0.48,
                smash: 0.40,
                punch: 0.25,
                drive: 0.32,
                decay: 1.15,
                width: 1.50,
            },
            PadParamValues {
                body: 0.96,
                sub: 0.55,
                smash: 0.22,
                punch: -0.25,
                drive: 0.14,
                decay: 1.55,
                width: 1.75,
            },
            PadParamValues {
                body: 0.72,
                sub: 0.96,
                smash: 0.44,
                punch: 0.20,
                drive: 0.28,
                decay: 1.35,
                width: 1.65,
            },
        ],
    },
    // 5: Pure DSP Hybrid
    PercussionPreset {
        name: "Pure DSP Hybrid",
        category: "SYNTH",
        output_gain_db: -2.0,
        space_size: 0.48,
        space_predelay_ms: 18.0,
        space_mix: 0.24,
        space_lowcut_hz: 125.0,
        pads: uniform_pads(0.0, 1.0, 0.50, 0.50, 0.38, 1.05, 1.15),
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
    let mut out = Vec::with_capacity(6 + NUM_PADS * 7);
    out.push(("preset_sel".to_owned(), index as f32));
    out.push(("output_gain".to_owned(), preset.output_gain_db));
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
        assert!(FACTORY_PRESETS.len() >= 6);
        let params = PercussionParams::default();

        for (index, preset) in FACTORY_PRESETS.iter().enumerate() {
            let applied = apply_preset_direct(index, &params);
            assert_eq!(applied, 6 + NUM_PADS * 7);
            assert_eq!(params.preset_sel.value(), index as i32);
            assert!((params.space_size.value() - preset.space_size).abs() < 1e-4);
            assert!((params.space_mix.value() - preset.space_mix).abs() < 1e-4);
            assert!((params.p0.sub.value() - preset.pads[0].sub).abs() < 1e-4);
            assert!((params.p4.drive.value() - preset.pads[4].drive).abs() < 1e-4);
        }
    }
}
