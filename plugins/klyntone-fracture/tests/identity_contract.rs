//! v2 identity contract and scheduler tests.
//!
//! These tests pin the additive 144-ID surface, the compatibility bypass, the
//! stage thresholds and the irregular multi-clock scheduler. They do not claim
//! perceptual validation; that remains a listening gate.

use std::collections::BTreeSet;

use klyntone_fracture::dsp::TransportSnapshot;
use klyntone_fracture::dsp::identity::{IdentityEngine, Scheduler, Stage};
use klyntone_fracture::params::{
    FractureParams, IDENTITY_COUNT, IdentityParams, PARAM_COUNT, PARAM_SPECS, ParamGroup, ParamKind,
};

const IDS: [&str; 11] = [
    "id_fracture",
    "id_shatter",
    "id_density",
    "id_instability",
    "id_metallic",
    "id_suction",
    "id_tearing",
    "id_collapse",
    "id_evolution",
    "id_void",
    "id_resonance",
];

#[test]
fn identity_contract_is_exactly_144_ids() {
    assert_eq!(PARAM_COUNT, 144);
    assert_eq!(IDENTITY_COUNT, 11);
    let unique: BTreeSet<&str> = PARAM_SPECS.iter().map(|spec| spec.id).collect();
    assert_eq!(unique.len(), PARAM_COUNT);
    for id in IDS {
        let spec = PARAM_SPECS
            .iter()
            .find(|spec| spec.id == id)
            .unwrap_or_else(|| panic!("missing {id}"));
        assert_eq!(spec.kind, ParamKind::Float);
        assert_eq!(spec.min, 0.0);
        assert_eq!(spec.max, 1.0);
        assert_eq!(spec.group, ParamGroup::Identity);
    }
    let identity: Vec<_> = PARAM_SPECS
        .iter()
        .filter(|spec| spec.group == ParamGroup::Identity)
        .collect();
    assert_eq!(identity.len(), 11);
}

#[test]
fn compatibility_defaults_are_bypass() {
    let identity = IdentityParams::default();
    assert!(identity.is_bypass());
    assert_eq!(identity.density, 0.5);
    assert_eq!(
        FractureParams::default().identity,
        IdentityParams::default()
    );
}

#[test]
fn any_non_default_control_activates_the_identity() {
    for id in IDS {
        let mut identity = IdentityParams::default();
        match id {
            "id_fracture" => identity.fracture = 0.1,
            "id_shatter" => identity.shatter = 0.1,
            "id_density" => identity.density = 0.6,
            "id_instability" => identity.instability = 0.1,
            "id_metallic" => identity.metallic = 0.1,
            "id_suction" => identity.suction = 0.1,
            "id_tearing" => identity.tearing = 0.1,
            "id_collapse" => identity.collapse = 0.1,
            "id_evolution" => identity.evolution = 0.1,
            "id_void" => identity.void = 0.1,
            "id_resonance" => identity.resonance = 0.1,
            other => panic!("unhandled {other}"),
        }
        assert!(!identity.is_bypass(), "{id} did not activate identity");
    }
}

#[test]
fn stage_thresholds_and_evolution_are_derived() {
    assert_eq!(Stage::from_target(0.0), Stage::Instability);
    assert_eq!(Stage::from_target(0.17), Stage::Instability);
    assert_eq!(Stage::from_target(0.18), Stage::TemporalDistortion);
    assert_eq!(Stage::from_target(0.42), Stage::Fracture);
    assert_eq!(Stage::from_target(0.68), Stage::Collapse);
    assert_eq!(Stage::from_target(0.88), Stage::Void);
    let identity = IdentityParams {
        fracture: 0.5,
        evolution: 1.0,
        ..IdentityParams::default()
    };
    assert!((identity.stage_target() - 0.625).abs() < 1e-6);
}

#[test]
fn scheduler_is_deterministic_and_irregular() {
    let params = IdentityParams {
        fracture: 0.62,
        shatter: 0.72,
        density: 0.58,
        instability: 0.46,
        ..IdentityParams::default()
    };
    let mut first = Scheduler::new(1234);
    let mut second = Scheduler::new(1234);
    let mut first_events = Vec::new();
    let mut second_events = Vec::new();
    for block in 0..30_000u64 {
        if first.advance(16, 48_000.0, params).is_some() {
            first_events.push(block as f32 * 16.0);
        }
        if second.advance(16, 48_000.0, params).is_some() {
            second_events.push(block as f32 * 16.0);
        }
    }
    assert_eq!(first_events, second_events);
    assert!(
        first_events.len() >= 20,
        "scheduler generated too few events: {}",
        first_events.len()
    );
    let intervals: Vec<f32> = first_events
        .windows(2)
        .map(|window| window[1] - window[0])
        .collect();
    let mean = intervals.iter().sum::<f32>() / intervals.len() as f32;
    let variance = intervals
        .iter()
        .map(|interval| (interval - mean).powi(2))
        .sum::<f32>()
        / intervals.len() as f32;
    let cv = variance.sqrt() / mean.max(1.0);
    assert!(cv > 0.05, "scheduler is too regular: IOI CV {cv}");
    assert!(cv < 1.5, "scheduler is unmusical noise: IOI CV {cv}");
}

#[test]
fn identity_insert_is_bit_exact_in_bypass() {
    let params = FractureParams::default();
    let mut identity = IdentityEngine::new(77);
    identity.prepare(48_000.0);
    let mut left: Vec<f32> = (0..2048)
        .map(|index| (index as f32 * 0.01).sin() * 0.2)
        .collect();
    let mut right = left.clone();
    let dry_left = left.clone();
    let dry_right = right.clone();
    identity.process(
        &mut left,
        &mut right,
        2048,
        &params,
        &TransportSnapshot::default(),
    );
    assert_eq!(left, dry_left);
    assert_eq!(right, dry_right);
    assert_eq!(identity.post_gain_at(0), 1.0);
}

#[test]
fn identity_insert_changes_the_signal_when_active() {
    let params = FractureParams {
        identity: IdentityParams {
            fracture: 0.62,
            shatter: 0.72,
            density: 0.58,
            instability: 0.46,
            metallic: 0.62,
            suction: 0.35,
            tearing: 0.58,
            collapse: 0.42,
            evolution: 0.5,
            void: 0.28,
            resonance: 0.55,
        },
        ..FractureParams::default()
    };
    let mut identity = IdentityEngine::new(77);
    identity.prepare(48_000.0);
    let mut left: Vec<f32> = (0..4096)
        .map(|index| (index as f32 * 0.01).sin() * 0.2)
        .collect();
    let mut right = left.clone();
    let dry = left.clone();
    identity.process(
        &mut left,
        &mut right,
        4096,
        &params,
        &TransportSnapshot::default(),
    );
    assert!(left.iter().all(|sample| sample.is_finite()));
    assert!(right.iter().all(|sample| sample.is_finite()));
    let difference = left
        .iter()
        .zip(&dry)
        .map(|(wet, dry)| (wet - dry).abs())
        .fold(0.0_f32, f32::max);
    assert!(difference > 1.0e-4, "identity path was inaudible");
    assert!(
        identity.post_gain_at(0) <= 1.0,
        "void gain must never boost"
    );
}
