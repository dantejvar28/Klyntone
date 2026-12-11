//! Stable VST3 parameter contract and pad metadata for Klyntone Percussion.
//!
//! All IDs are stable across host state save/restore:
//! - Global: `output_gain`, `preset_sel`, `kit_tune`, `kit_tone`,
//!   `kit_ensemble`, `space_size`, `space_predelay`, `space_mix`,
//!   `space_lowcut`.
//! - Per-pad (`p0_*` .. `p7_*`): `body`, `sub`, `smash`, `punch`, `drive`,
//!   `decay`, `width`.

use nice_plug::prelude::*;

/// Number of trigger pads in the kit.
pub const NUM_PADS: usize = 8;

/// Lowest MIDI note mapped to Pad 0 (`C1`).
pub const BASE_MIDI_NOTE: u8 = 36;

/// Highest MIDI note mapped to Pad 7 (`C2` label on the 8-pad strip).
pub const MAX_MIDI_NOTE: u8 = BASE_MIDI_NOTE + (NUM_PADS as u8) - 1;

/// Static metadata for a single percussion pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadSpec {
    /// Pad index (`0..8`).
    pub index: usize,
    /// MIDI note (`36..=43`).
    pub midi_note: u8,
    /// Display note label on the 8-pad trigger strip (`C1`..`C2`).
    pub note_label: &'static str,
    /// Short pad title (`SUB BOOM`, etc.).
    pub name: &'static str,
    /// Short description of Layer A (SFZ).
    pub layer_a: &'static str,
    /// Short description of Layer B (DSP).
    pub layer_b: &'static str,
}

/// Static specification of all 8 pads (`C1`..`C2`, MIDI `36..=43`).
pub const PAD_SPECS: [PadSpec; NUM_PADS] = [
    PadSpec {
        index: 0,
        midi_note: 36,
        note_label: "C1",
        name: "SUB BOOM",
        layer_a: "Air / Texture",
        layer_b: "95->38 Hz Pitch Drop + Air",
    },
    PadSpec {
        index: 1,
        midi_note: 37,
        note_label: "D1",
        name: "TAIKO ENS",
        layer_a: "Taiko Ensemble SFZ",
        layer_b: "44 Hz Sub Drop + Body",
    },
    PadSpec {
        index: 2,
        midi_note: 38,
        note_label: "E1",
        name: "GRAN CASSA",
        layer_a: "Symphonic Bass SFZ",
        layer_b: "48 Hz Sub Weight + Thump",
    },
    PadSpec {
        index: 3,
        midi_note: 39,
        note_label: "F1",
        name: "WAR TOMS",
        layer_a: "War Toms / Surdo SFZ",
        layer_b: "68 Hz Tom Drop + Skin",
    },
    PadSpec {
        index: 4,
        midi_note: 40,
        note_label: "G1",
        name: "ANVIL HIT",
        layer_a: "Heavy Anvil SFZ",
        layer_b: "Inharmonic Modal + Clang",
    },
    PadSpec {
        index: 5,
        midi_note: 41,
        note_label: "A1",
        name: "STEEL SLAM",
        layer_a: "Industrial Steel SFZ",
        layer_b: "BP Clang + Low Slam",
    },
    PadSpec {
        index: 6,
        midi_note: 42,
        note_label: "B1",
        name: "CYM SWELL",
        layer_a: "Cymbal / Gong Swell SFZ",
        layer_b: "Shimmer Noise Swell",
    },
    PadSpec {
        index: 7,
        midi_note: 43,
        note_label: "C2",
        name: "RISER HIT",
        layer_a: "Impact Tail SFZ",
        layer_b: "Upward Sweep + Impact",
    },
];

/// Maps a MIDI note (`36..=43`) to a pad index (`0..8`).
#[inline]
pub const fn pad_index_for_midi_note(note: u8) -> Option<usize> {
    if note >= BASE_MIDI_NOTE && note <= MAX_MIDI_NOTE {
        Some((note - BASE_MIDI_NOTE) as usize)
    } else {
        None
    }
}

/// Plain `Copy` values for a single pad consumed by the audio engine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadParamValues {
    /// Layer A (SFZ acoustic body) level in `0.0..=1.0`.
    pub body: f32,
    /// Layer B (DSP sub-drop / synth) level in `0.0..=1.0`.
    pub sub: f32,
    /// Parallel compression / smash blend in `0.0..=1.0`.
    pub smash: f32,
    /// Transient shaper in `-1.0..=1.0` (`< 0` softens, `> 0` boosts).
    pub punch: f32,
    /// Asymmetric saturation & tone in `0.0..=1.0`.
    pub drive: f32,
    /// Envelope decay scaling multiplier in `0.15..=2.0`.
    pub decay: f32,
    /// Mid/Side stereo width in `0.0..=2.0` (`0.0` = mono, `1.0` = stereo).
    pub width: f32,
}

impl PadParamValues {
    /// Default musical profile for each pad (`0..8`).
    pub const fn default_for_pad(pad: usize) -> Self {
        match pad {
            // SUB BOOM
            0 => Self {
                body: 0.45,
                sub: 0.90,
                smash: 0.35,
                punch: 0.25,
                drive: 0.22,
                decay: 1.15,
                width: 0.65,
            },
            // TAIKO ENS
            1 => Self {
                body: 0.85,
                sub: 0.62,
                smash: 0.42,
                punch: 0.35,
                drive: 0.25,
                decay: 1.00,
                width: 1.10,
            },
            // GRAN CASSA
            2 => Self {
                body: 0.88,
                sub: 0.72,
                smash: 0.32,
                punch: 0.30,
                drive: 0.18,
                decay: 1.12,
                width: 0.90,
            },
            // WAR TOMS
            3 => Self {
                body: 0.82,
                sub: 0.56,
                smash: 0.44,
                punch: 0.40,
                drive: 0.28,
                decay: 0.95,
                width: 1.15,
            },
            // ANVIL HIT
            4 => Self {
                body: 0.85,
                sub: 0.48,
                smash: 0.58,
                punch: 0.45,
                drive: 0.42,
                decay: 1.05,
                width: 1.22,
            },
            // STEEL SLAM
            5 => Self {
                body: 0.80,
                sub: 0.56,
                smash: 0.62,
                punch: 0.45,
                drive: 0.46,
                decay: 1.00,
                width: 1.25,
            },
            // CYM SWELL
            6 => Self {
                body: 0.85,
                sub: 0.38,
                smash: 0.24,
                punch: 0.00,
                drive: 0.14,
                decay: 1.25,
                width: 1.35,
            },
            // RISER HIT
            _ => Self {
                body: 0.60,
                sub: 0.85,
                smash: 0.46,
                punch: 0.30,
                drive: 0.30,
                decay: 1.10,
                width: 1.30,
            },
        }
    }
}

/// Plain `Copy` snapshot of all engine parameters for one process block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineParams {
    /// Linear output gain converted from `output_gain` dB.
    pub output_gain_linear: f32,
    /// Global kit tuning in semitones (`-12.0..=12.0`).
    pub kit_tune: f32,
    /// Global kit brightness / low-pass tone (`0.0..=1.0`).
    pub kit_tone: f32,
    /// Global ensemble stack / apotheosis layer blend (`0.0..=1.0`).
    pub kit_ensemble: f32,
    /// Master Trailer Space reverb size (`0.0..=1.0`).
    pub space_size: f32,
    /// Master Trailer Space pre-delay in milliseconds (`0.0..=120.0`).
    pub space_predelay_ms: f32,
    /// Master Trailer Space wet mix (`0.0..=1.0`).
    pub space_mix: f32,
    /// Master Trailer Space wet HPF cutoff in Hz (`20.0..=500.0`).
    pub space_lowcut_hz: f32,
    /// Per-pad parameters.
    pub pads: [PadParamValues; NUM_PADS],
}

impl Default for EngineParams {
    fn default() -> Self {
        Self {
            output_gain_linear: db_to_linear(-3.0),
            kit_tune: 0.0,
            kit_tone: 0.85,
            kit_ensemble: 0.0,
            space_size: 0.65,
            space_predelay_ms: 28.0,
            space_mix: 0.30,
            space_lowcut_hz: 110.0,
            pads: std::array::from_fn(PadParamValues::default_for_pad),
        }
    }
}

/// Converts decibels to linear gain.
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    if db.is_finite() {
        10.0_f32.powf(db / 20.0)
    } else {
        0.0
    }
}

fn normalized_param(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(15.0))
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// Per-pad automated parameters.
#[derive(Params)]
pub struct PadParams {
    #[id = "body"]
    pub body: FloatParam,
    #[id = "sub"]
    pub sub: FloatParam,
    #[id = "smash"]
    pub smash: FloatParam,
    #[id = "punch"]
    pub punch: FloatParam,
    #[id = "drive"]
    pub drive: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "width"]
    pub width: FloatParam,
}

impl PadParams {
    /// Builds parameters initialized to a specific pad's musical defaults.
    pub fn for_pad(pad: usize) -> Self {
        let d = PadParamValues::default_for_pad(pad);
        Self {
            body: normalized_param("Body", d.body),
            sub: normalized_param("Sub", d.sub),
            smash: normalized_param("Smash", d.smash),
            punch: FloatParam::new(
                "Punch",
                d.punch,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
            drive: normalized_param("Drive", d.drive),
            decay: FloatParam::new(
                "Decay",
                d.decay,
                FloatRange::Linear {
                    min: 0.15,
                    max: 2.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_unit("x"),
            width: FloatParam::new("Width", d.width, FloatRange::Linear { min: 0.0, max: 2.0 })
                .with_smoother(SmoothingStyle::Linear(15.0))
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }

    /// Reads the unsmoothed values for this pad.
    pub fn values(&self) -> PadParamValues {
        PadParamValues {
            body: self.body.value(),
            sub: self.sub.value(),
            smash: self.smash.value(),
            punch: self.punch.value(),
            drive: self.drive.value(),
            decay: self.decay.value(),
            width: self.width.value(),
        }
    }

    /// Advances smoothers once per block and returns this pad's values.
    pub fn values_smoothed(&self) -> PadParamValues {
        PadParamValues {
            body: self.body.smoothed.next(),
            sub: self.sub.smoothed.next(),
            smash: self.smash.smoothed.next(),
            punch: self.punch.smoothed.next(),
            drive: self.drive.smoothed.next(),
            decay: self.decay.smoothed.next(),
            width: self.width.smoothed.next(),
        }
    }
}

/// Top-level parameter struct for Klyntone Percussion.
#[derive(Params)]
pub struct PercussionParams {
    /// Master output gain in decibels (`-60..=+12 dB`).
    #[id = "output_gain"]
    pub output_gain: FloatParam,

    /// Selected factory preset index.
    #[id = "preset_sel"]
    pub preset_sel: IntParam,

    /// Global kit tuning in semitones (`-12.0..=+12.0 st`).
    #[id = "kit_tune"]
    pub kit_tune: FloatParam,

    /// Global kit brightness / low-pass tone (`0.0..=1.0`).
    #[id = "kit_tone"]
    pub kit_tone: FloatParam,

    /// Global ensemble stack / apotheosis layer blend (`0.0..=1.0`).
    #[id = "kit_ensemble"]
    pub kit_ensemble: FloatParam,

    /// Trailer Space reverb size (`0..1`).
    #[id = "space_size"]
    pub space_size: FloatParam,

    /// Trailer Space pre-delay in milliseconds (`0..120 ms`).
    #[id = "space_predelay"]
    pub space_predelay: FloatParam,

    /// Trailer Space wet mix (`0..1`).
    #[id = "space_mix"]
    pub space_mix: FloatParam,

    /// Trailer Space wet high-pass cutoff in Hz (`20..500 Hz`).
    #[id = "space_lowcut"]
    pub space_lowcut: FloatParam,

    #[nested(id_prefix = "p0", group = "Pad 1: SUB BOOM")]
    pub p0: PadParams,
    #[nested(id_prefix = "p1", group = "Pad 2: TAIKO ENS")]
    pub p1: PadParams,
    #[nested(id_prefix = "p2", group = "Pad 3: GRAN CASSA")]
    pub p2: PadParams,
    #[nested(id_prefix = "p3", group = "Pad 4: WAR TOMS")]
    pub p3: PadParams,
    #[nested(id_prefix = "p4", group = "Pad 5: ANVIL HIT")]
    pub p4: PadParams,
    #[nested(id_prefix = "p5", group = "Pad 6: STEEL SLAM")]
    pub p5: PadParams,
    #[nested(id_prefix = "p6", group = "Pad 7: CYM SWELL")]
    pub p6: PadParams,
    #[nested(id_prefix = "p7", group = "Pad 8: RISER HIT")]
    pub p7: PadParams,
}

impl Default for PercussionParams {
    fn default() -> Self {
        Self {
            output_gain: FloatParam::new(
                "Output Gain",
                -3.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 12.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" dB"),
            preset_sel: IntParam::new("Preset", 0, IntRange::Linear { min: 0, max: 31 }),
            kit_tune: FloatParam::new(
                "Kit Tune",
                0.0,
                FloatRange::Linear {
                    min: -12.0,
                    max: 12.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(15.0))
            .with_unit(" st"),
            kit_tone: normalized_param("Kit Tone", 0.85),
            kit_ensemble: normalized_param("Ensemble Stack", 0.0),
            space_size: normalized_param("Space Size", 0.65),
            space_predelay: FloatParam::new(
                "Space Pre-Delay",
                28.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 120.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" ms"),
            space_mix: normalized_param("Space Mix", 0.30),
            space_lowcut: FloatParam::new(
                "Space Low Cut",
                110.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 500.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit(" Hz"),
            p0: PadParams::for_pad(0),
            p1: PadParams::for_pad(1),
            p2: PadParams::for_pad(2),
            p3: PadParams::for_pad(3),
            p4: PadParams::for_pad(4),
            p5: PadParams::for_pad(5),
            p6: PadParams::for_pad(6),
            p7: PadParams::for_pad(7),
        }
    }
}

impl PercussionParams {
    /// Returns a reference to pad parameters by index (`0..8`, clamped).
    pub fn pad(&self, index: usize) -> &PadParams {
        match index {
            0 => &self.p0,
            1 => &self.p1,
            2 => &self.p2,
            3 => &self.p3,
            4 => &self.p4,
            5 => &self.p5,
            6 => &self.p6,
            _ => &self.p7,
        }
    }

    /// Returns references to all 8 pad parameter blocks in order.
    pub fn pads(&self) -> [&PadParams; NUM_PADS] {
        [
            &self.p0, &self.p1, &self.p2, &self.p3, &self.p4, &self.p5, &self.p6, &self.p7,
        ]
    }

    /// Snapshots current unsmoothed parameter values.
    pub fn snapshot(&self) -> EngineParams {
        let pads = self.pads();
        EngineParams {
            output_gain_linear: db_to_linear(self.output_gain.value()),
            kit_tune: self.kit_tune.value(),
            kit_tone: self.kit_tone.value(),
            kit_ensemble: self.kit_ensemble.value(),
            space_size: self.space_size.value(),
            space_predelay_ms: self.space_predelay.value(),
            space_mix: self.space_mix.value(),
            space_lowcut_hz: self.space_lowcut.value(),
            pads: std::array::from_fn(|i| pads[i].values()),
        }
    }

    /// Advances block smoothers and snapshots all engine parameters.
    pub fn snapshot_smoothed(&self) -> EngineParams {
        let pads = self.pads();
        EngineParams {
            output_gain_linear: db_to_linear(self.output_gain.smoothed.next()),
            kit_tune: self.kit_tune.smoothed.next(),
            kit_tone: self.kit_tone.smoothed.next(),
            kit_ensemble: self.kit_ensemble.smoothed.next(),
            space_size: self.space_size.smoothed.next(),
            space_predelay_ms: self.space_predelay.smoothed.next(),
            space_mix: self.space_mix.smoothed.next(),
            space_lowcut_hz: self.space_lowcut.smoothed.next(),
            pads: std::array::from_fn(|i| pads[i].values_smoothed()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_global_and_pad_params_have_stable_ids() {
        let params = PercussionParams::default();
        let ids: Vec<String> = params
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        for expected in [
            "output_gain",
            "preset_sel",
            "kit_tune",
            "kit_tone",
            "kit_ensemble",
            "space_size",
            "space_predelay",
            "space_mix",
            "space_lowcut",
        ] {
            assert!(
                ids.iter().any(|id| id == expected),
                "missing global param id {expected}"
            );
        }

        for pad in 0..NUM_PADS {
            for suffix in ["body", "sub", "smash", "punch", "drive", "decay", "width"] {
                let expected = format!("p{pad}_{suffix}");
                assert!(
                    ids.iter().any(|id| id == &expected),
                    "missing pad param id {expected}"
                );
            }
        }

        assert_eq!(ids.len(), 9 + NUM_PADS * 7);
    }

    #[test]
    fn midi_notes_map_to_eight_pads() {
        assert_eq!(pad_index_for_midi_note(35), None);
        for (idx, note) in (36..=43).enumerate() {
            assert_eq!(pad_index_for_midi_note(note), Some(idx));
            assert_eq!(PAD_SPECS[idx].midi_note, note);
        }
        assert_eq!(pad_index_for_midi_note(44), None);
    }
}
