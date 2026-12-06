//! WP1 contract tests for the frozen 144-parameter surface.
//!
//! These tests are intentionally loud: any changed count, ID, type, range,
//! default, unit, category, engine, enum label or macro formula fails here
//! before it can reach a preset or the UI.

use std::collections::BTreeMap;

use nice_plug::context::gui::GuiContextInner;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::*;

use klyntone_fracture::params::{
    CrParams, DfParams, FractureParams, FractureParamsNicePlug, PARAM_COUNT, PARAM_SPECS,
    ParamCategory, ParamEngine, ParamGroup, ParamKind, label_cr_material, label_df_noise_color,
    label_df_wave, label_division, label_lfo_shape, label_oversample, label_pitch_quantize,
    label_pt_character, label_quality, label_reverb_mode, label_routing, label_steal_mode,
    label_voice_mode, spec_for,
};
use klyntone_fracture::presets::{PRESET_SCHEMA, PRESET_VERSION, Preset, apply_preset, parse_bank};

fn assert_close(actual: f32, expected: f32, context: &str) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "{context}: expected {expected}, got {actual}"
    );
}

struct ParamMeta {
    name: String,
    kind: ParamKind,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
}

fn param_meta(pointer: ParamPtr) -> ParamMeta {
    match pointer {
        ParamPtr::FloatParam(pointer) => {
            let param = unsafe { &*pointer };
            let (min, max) = match param.range() {
                FloatRange::Linear { min, max } => (min, max),
                _ => panic!("Fracture floats must use linear ranges"),
            };
            ParamMeta {
                name: param.name().to_owned(),
                kind: ParamKind::Float,
                min,
                max,
                default: param.default_plain_value(),
                unit: param.unit(),
            }
        }
        ParamPtr::IntParam(pointer) => {
            let param = unsafe { &*pointer };
            let (min, max) = match param.range() {
                IntRange::Linear { min, max } => (min as f32, max as f32),
                _ => panic!("Fracture ints must use linear ranges"),
            };
            // Enums are `IntParam`s as well; the manifest disambiguates them.
            ParamMeta {
                name: param.name().to_owned(),
                kind: ParamKind::Int,
                min,
                max,
                default: param.default_plain_value() as f32,
                unit: param.unit(),
            }
        }
        ParamPtr::BoolParam(pointer) => {
            let param = unsafe { &*pointer };
            ParamMeta {
                name: param.name().to_owned(),
                kind: ParamKind::Bool,
                min: 0.0,
                max: 1.0,
                default: if param.default_plain_value() {
                    1.0
                } else {
                    0.0
                },
                unit: param.unit(),
            }
        }
        ParamPtr::EnumParam(_) => panic!("Fracture uses IntParam enums, not EnumParam"),
    }
}

#[test]
fn param_map_has_144_unique_ids() {
    let params = FractureParamsNicePlug::default();
    let map = params.param_map();
    assert_eq!(map.len(), PARAM_COUNT);
    assert_eq!(PARAM_SPECS.len(), PARAM_COUNT);

    let mut ids: Vec<String> = map.into_iter().map(|(id, _, _)| id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), PARAM_COUNT, "duplicate parameter IDs");

    for spec in &PARAM_SPECS {
        assert!(ids.iter().any(|id| id == spec.id), "missing {}", spec.id);
    }
}

#[test]
fn group_counts_are_frozen() {
    let expected = [
        (ParamGroup::Main, 21),
        (ParamGroup::Df, 15),
        (ParamGroup::Cr, 14),
        (ParamGroup::Ca, 13),
        (ParamGroup::Pt, 9),
        (ParamGroup::Tm, 18),
        (ParamGroup::Tc, 15),
        (ParamGroup::Chain, 17),
        (ParamGroup::Adv, 11),
        (ParamGroup::Identity, 11),
    ];
    for (group, count) in expected {
        let actual = PARAM_SPECS
            .iter()
            .filter(|spec| spec.group == group)
            .count();
        assert_eq!(actual, count, "{group:?}");
    }
    assert_eq!(expected.iter().map(|(_, count)| count).sum::<usize>(), 144);
}

#[test]
fn categories_and_engines_are_frozen() {
    let category = |value| {
        PARAM_SPECS
            .iter()
            .filter(|spec| spec.category == value)
            .count()
    };
    assert_eq!(category(ParamCategory::Main), 15);
    assert_eq!(category(ParamCategory::Performance), 7);
    assert_eq!(category(ParamCategory::Synthesis), 68);
    assert_eq!(category(ParamCategory::Temporal), 33);
    assert_eq!(category(ParamCategory::Advanced), 10);
    assert_eq!(category(ParamCategory::Identity), 11);

    let engine = |value| {
        PARAM_SPECS
            .iter()
            .filter(|spec| spec.engine == value)
            .count()
    };
    assert_eq!(engine(ParamEngine::Global), 11);
    assert_eq!(engine(ParamEngine::Df), 18);
    assert_eq!(engine(ParamEngine::Cr), 17);
    assert_eq!(engine(ParamEngine::Ca), 14);
    assert_eq!(engine(ParamEngine::Pt), 9);
    assert_eq!(engine(ParamEngine::Tm), 19);
    assert_eq!(engine(ParamEngine::Tc), 18);
    assert_eq!(engine(ParamEngine::Chain), 22);
    assert_eq!(engine(ParamEngine::Adv), 5);
    assert_eq!(engine(ParamEngine::Identity), 11);
}

fn expected_engine(id: &str) -> ParamEngine {
    match id {
        "master_gain" | "master_width" | "limiter_on" | "limiter_ceiling_db" | "macro_tone" => {
            ParamEngine::Chain
        }
        "aftertouch_resonance" | "macro_resonance" | "resonator_modes" => ParamEngine::Cr,
        "aftertouch_collapse" | "modwheel_collapse" | "macro_collapse" => ParamEngine::Tc,
        "macro_fracture" | "phase_random" | "osc_drift" => ParamEngine::Df,
        "macro_atmosphere" => ParamEngine::Ca,
        "macro_motion" => ParamEngine::Tm,
        "voice_mode" | "voice_count" | "glide_ms" | "pitch_bend_range" | "tuning_ref_hz"
        | "key_track" | "velocity_sens" | "aftertouch_vca" | "voice_steal_mode"
        | "mono_retrigger" | "midi_channel" => ParamEngine::Global,
        "oversample" | "quality" | "rng_seed" | "smoothing_ms" | "dc_block_on" => ParamEngine::Adv,
        _ if id.starts_with("id_") => ParamEngine::Identity,
        _ if id.starts_with("df_") => ParamEngine::Df,
        _ if id.starts_with("cr_") => ParamEngine::Cr,
        _ if id.starts_with("ca_") => ParamEngine::Ca,
        _ if id.starts_with("pt_") => ParamEngine::Pt,
        _ if id.starts_with("tm_") || id.starts_with("tm2_") => ParamEngine::Tm,
        _ if id.starts_with("tc_") => ParamEngine::Tc,
        _ if id.starts_with("chain_") || id.starts_with("chorus_") || id.starts_with("reverb_") => {
            ParamEngine::Chain
        }
        other => panic!("no expected engine for {other}"),
    }
}

fn expected_category(spec: &klyntone_fracture::params::ParamSpec) -> ParamCategory {
    match spec.id {
        "key_track"
        | "velocity_sens"
        | "aftertouch_vca"
        | "aftertouch_resonance"
        | "aftertouch_collapse"
        | "modwheel_collapse"
        | "mono_retrigger" => ParamCategory::Performance,
        _ => match spec.group {
            ParamGroup::Main => ParamCategory::Main,
            ParamGroup::Df
            | ParamGroup::Cr
            | ParamGroup::Ca
            | ParamGroup::Pt
            | ParamGroup::Chain => ParamCategory::Synthesis,
            ParamGroup::Tm | ParamGroup::Tc => ParamCategory::Temporal,
            ParamGroup::Adv => ParamCategory::Advanced,
            ParamGroup::Identity => ParamCategory::Identity,
        },
    }
}

#[test]
fn manifest_category_and_engine_match_the_table() {
    for spec in &PARAM_SPECS {
        assert_eq!(
            spec.category,
            expected_category(spec),
            "{} category",
            spec.id
        );
        assert_eq!(spec.engine, expected_engine(spec.id), "{} engine", spec.id);
    }
}

#[test]
fn nice_plug_fields_match_the_manifest() {
    let params = FractureParamsNicePlug::default();
    for (id, pointer, _group) in params.param_map() {
        let spec = spec_for(&id).unwrap_or_else(|| panic!("unknown ID {id} in param_map"));
        let meta = param_meta(pointer);
        assert_eq!(spec.name, meta.name, "{id} UI name");

        // `IntParam` is used for both plain integers and enums; the manifest
        // distinguishes them by kind.
        let kind_matches = match spec.kind {
            ParamKind::Float => meta.kind == ParamKind::Float,
            ParamKind::Int => meta.kind == ParamKind::Int,
            ParamKind::Enum => meta.kind == ParamKind::Int,
            ParamKind::Bool => meta.kind == ParamKind::Bool,
        };
        assert!(
            kind_matches,
            "{id}: kind {:?} vs field {:?}",
            spec.kind, meta.kind
        );

        assert_close(meta.min, spec.min, &format!("{id} min"));
        assert_close(meta.max, spec.max, &format!("{id} max"));
        assert_close(meta.default, spec.default, &format!("{id} default"));
        assert_eq!(
            meta.unit,
            spec.unit.display_unit(),
            "{id}: unit {:?} vs manifest {:?}",
            meta.unit,
            spec.unit
        );
    }
}

#[test]
fn snapshot_matches_the_manifest_defaults() {
    let snapshot = FractureParamsNicePlug::default().snapshot();
    for spec in &PARAM_SPECS {
        let value = snapshot
            .param_value(spec.id)
            .unwrap_or_else(|| panic!("snapshot missing {}", spec.id));
        assert_close(
            value,
            spec.default,
            &format!("{} snapshot default", spec.id),
        );
    }
}

#[test]
fn snapshot_is_copy_and_has_no_heap_types() {
    fn assert_copy<T: Copy>() {}
    assert_copy::<FractureParams>();
    assert_copy::<klyntone_fracture::params::MainParams>();
    assert_copy::<DfParams>();
    assert_copy::<CrParams>();

    let params = FractureParams::default();
    let copy = params;
    assert_eq!(params, copy);
    assert!(std::mem::size_of::<FractureParams>() < 1024);
}

#[test]
fn enums_match_appendix_a() {
    let waves = ["Saw", "Square", "Pulse", "Triangle", "Sine", "Fractured"];
    for (index, label) in waves.iter().enumerate() {
        assert_eq!(label_df_wave(index as i32), *label);
    }
    assert_eq!(label_df_noise_color(0), "White");
    assert_eq!(label_df_noise_color(1), "Pink");

    let materials = ["String", "Glass", "Metal", "Wood", "Stone"];
    for (index, label) in materials.iter().enumerate() {
        assert_eq!(label_cr_material(index as i32), *label);
    }

    let characters = ["Click", "Strike", "Bow", "Breath", "Shatter"];
    for (index, label) in characters.iter().enumerate() {
        assert_eq!(label_pt_character(index as i32), *label);
    }

    let divisions = [
        "1/1", "1/2", "1/4", "1/8", "1/16", "1/4T", "1/8T", "1/16T", "1/32",
    ];
    for (index, label) in divisions.iter().enumerate() {
        assert_eq!(label_division(index as i32), *label);
    }

    let shapes = ["Sine", "Triangle", "Saw Up", "Saw Down", "Square", "Random"];
    for (index, label) in shapes.iter().enumerate() {
        assert_eq!(label_lfo_shape(index as i32), *label);
    }

    assert_eq!(label_voice_mode(0), "Poly");
    assert_eq!(label_voice_mode(1), "Mono");
    assert_eq!(label_voice_mode(2), "Legato");

    assert_eq!(label_pitch_quantize(0), "Off");
    assert_eq!(label_pitch_quantize(3), "Octave");
    assert_eq!(label_routing(0), "Serial");
    assert_eq!(label_routing(2), "Parallel");
    assert_eq!(label_reverb_mode(1), "Hall");
    assert_eq!(label_oversample(2), "4x");
    assert_eq!(label_quality(2), "High");
    assert_eq!(label_steal_mode(1), "Quietest");
}

#[test]
fn effective_macros_are_neutral_at_half() {
    let params = FractureParams::default();
    assert_eq!(params.effective(), params);
}

#[test]
fn effective_clamps_every_value() {
    let mut params = FractureParams::default();
    params.main.macro_fracture = 1.0;
    params.main.macro_resonance = 1.0;
    params.main.macro_atmosphere = 1.0;
    params.main.macro_collapse = 1.0;
    params.main.macro_motion = 1.0;
    params.main.macro_tone = 1.0;
    params.df.level = 8.0;
    params.tc.feedback = 9.0;
    params.chain.eq_high_db = 99.0;
    params.tm.rate_hz = 1000.0;
    params.cr.decay_s = 500.0;
    let effective = params.effective();

    for spec in &PARAM_SPECS {
        let value = effective.param_value(spec.id).unwrap();
        assert!(
            value >= spec.min && value <= spec.max,
            "{} out of range: {value} not in {}..{}",
            spec.id,
            spec.min,
            spec.max
        );
    }
}

#[test]
fn effective_decay_is_multiplicative_and_rate_is_exponential() {
    let mut params = FractureParams::default();
    params.main.macro_resonance = 0.0;
    let decay = params.effective().cr.decay_s;
    assert_close(decay, 3.0 * 2.0_f32.powf(-1.5), "decay at macro 0");

    params.main.macro_resonance = 1.0;
    let decay = params.effective().cr.decay_s;
    assert_close(decay, 3.0 * 2.0_f32.powf(1.5), "decay at macro 1");

    let mut params = FractureParams::default();
    params.main.macro_motion = 0.0;
    assert_close(
        params.effective().tm.rate_hz,
        0.5 * 2.0_f32.powf(-2.0),
        "rate at macro 0",
    );
    params.main.macro_motion = 1.0;
    assert_close(
        params.effective().tm.rate_hz,
        0.5 * 2.0_f32.powf(2.0),
        "rate at macro 1",
    );
}

#[test]
fn effective_applies_aftertouch_modwheel_and_key_track() {
    let mut params = FractureParams::default();
    params.main.aftertouch = 1.0;
    params.main.modwheel = 0.5;
    params.main.timbre = 1.0;
    params.main.aftertouch_collapse = 0.4;
    params.main.modwheel_collapse = 0.4;
    params.main.aftertouch_resonance = 0.2;
    params.main.key_track = 0.5;
    params.main.key_note = 60.0;

    let effective = params.effective();
    assert_close(effective.tc.amount, 0.25 + 0.4 + 0.2, "collapse");
    assert_close(effective.cr.resonance, 0.5 + 0.2, "resonance");
    assert_close(effective.df.fracture, 0.15 + 0.5, "timbre fracture");
    assert_close(effective.cr.key_track, 1.0, "key track sum clamps");
}

#[test]
fn preset_schema_constants_are_stable() {
    assert_eq!(PRESET_SCHEMA, "klyntone.fracture.presets");
    assert_eq!(PRESET_VERSION, 2);
}

#[test]
fn preset_parser_accepts_empty_document() {
    let bank = parse_bank("{}").expect("empty document is a valid empty bank");
    assert_eq!(bank.schema, PRESET_SCHEMA);
    assert_eq!(bank.version, PRESET_VERSION);
    assert!(bank.presets.is_empty());
}

#[test]
fn preset_parser_tolerates_unknown_ids_and_coerces_values() {
    let raw = r#"
    {
      "schema": "klyntone.fracture.presets",
      "version": 1,
      "presets": [
        {
          "name": "Contract",
          "category": "Test",
          "values": {
            "df_level": 0.7,
            "df_on": true,
            "macro_fracture": "0.5",
            "unknown_future_id": 1.0,
            "inside_noise": false,
            "missing_value": null
          }
        }
      ]
    }
    "#;
    let bank = parse_bank(raw).expect("tolerant parse");
    assert_eq!(bank.presets.len(), 1);
    let preset = &bank.presets[0];
    assert_eq!(preset.value("df_level"), Some(0.7));
    assert_eq!(preset.value("df_on"), Some(1.0));
    assert_eq!(preset.value("macro_fracture"), Some(0.5));
    assert_eq!(preset.value("unknown_future_id"), Some(1.0));
    assert_eq!(preset.value("inside_noise"), Some(0.0));
    assert_eq!(preset.value("missing_value"), None);
    assert_eq!(
        preset.unknown_ids().collect::<Vec<_>>(),
        vec!["inside_noise", "unknown_future_id"]
    );
}

#[test]
fn preset_parser_rejects_foreign_schema_and_version() {
    assert!(parse_bank(r#"{"schema":"other.schema","version":1}"#).is_err());
    assert!(parse_bank(r#"{"schema":"klyntone.fracture.presets","version":99}"#).is_err());
}

#[test]
fn preset_missing_ids_keep_defaults() {
    let raw = r#"
    {
      "schema": "klyntone.fracture.presets",
      "version": 1,
      "presets": [{"name": "Sparse", "values": {"df_level": 0.2}}]
    }
    "#;
    let bank = parse_bank(raw).expect("valid sparse preset");
    let preset = &bank.presets[0];
    assert_eq!(preset.values.len(), 1);
    assert_eq!(preset.value("df_level"), Some(0.2));
    assert_eq!(preset.value("cr_level"), None);
}

#[test]
fn apply_preset_writes_known_ids_by_param_ptr() {
    let params = FractureParamsNicePlug::default();
    let map: Vec<(String, ParamPtr)> = params
        .param_map()
        .into_iter()
        .map(|(id, pointer, _)| (id, pointer))
        .collect();

    let preset = Preset {
        name: "Write".to_owned(),
        category: "Test".to_owned(),
        description: String::new(),
        tags: Vec::new(),
        values: BTreeMap::from([
            ("df_level".to_owned(), 0.25),
            ("limiter_on".to_owned(), 0.0),
            ("macro_fracture".to_owned(), 0.75),
            ("unknown_future_id".to_owned(), 1.0),
        ]),
    };

    let context = DummyGuiContext;
    let setter = ParamSetter::new(&context);
    let applied = apply_preset(&preset, &map, &setter);
    assert_eq!(applied, 3);
    assert_close(params.df_level.value(), 0.25, "df_level");
    assert!(!params.limiter_on.value(), "limiter_on");
    assert_close(params.macro_fracture.value(), 0.75, "macro_fracture");
}

#[test]
fn apply_preset_clamps_and_skips_non_finite_values() {
    let params = FractureParamsNicePlug::default();
    let map: Vec<(String, ParamPtr)> = params
        .param_map()
        .into_iter()
        .map(|(id, pointer, _)| (id, pointer))
        .collect();
    let preset = Preset {
        name: "Edges".to_owned(),
        category: "Test".to_owned(),
        description: String::new(),
        tags: Vec::new(),
        values: BTreeMap::from([
            ("df_level".to_owned(), 42.0),
            ("cr_decay_s".to_owned(), f32::NAN),
        ]),
    };

    let context = DummyGuiContext;
    let setter = ParamSetter::new(&context);
    let applied = apply_preset(&preset, &map, &setter);
    assert_eq!(applied, 1);
    assert_close(params.df_level.value(), 1.0, "df_level clamps to max");
}

#[test]
fn readme_documents_every_id() {
    let readme = include_str!("../presets/README.md");
    for spec in &PARAM_SPECS {
        assert!(
            readme.contains(spec.id),
            "presets/README.md is missing `{}`",
            spec.id
        );
    }
}

struct DummyGuiContext;

impl GuiContextInner for DummyGuiContext {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }

    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        unsafe {
            param._internal_set_normalized_value(normalized);
        }
    }

    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}

    fn get_state(&self) -> PluginState {
        PluginState {
            version: "0.1.0".to_owned(),
            params: Default::default(),
            fields: Default::default(),
        }
    }

    fn set_state(&self, _state: PluginState) {}

    fn request_restart(&self) {}
}
