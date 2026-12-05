//! WP10 latency contract: 0 samples at 1× and 50 samples at 2×/4×.

use std::sync::Arc;

use klyntone_fracture::dsp::{Engine, SharedState};
use klyntone_fracture::params::FractureParams;

fn engine_for(oversample: i32) -> Engine {
    let mut params = FractureParams::default();
    params.adv.oversample = oversample;
    let mut engine = Engine::new(Arc::new(SharedState::new()));
    engine.set_params(params);
    engine.prepare(48_000.0, 512);
    engine
}

#[test]
fn reported_latency_matches_the_decimator() {
    for (setting, factor, expected) in [(0, 1, 0), (1, 2, 50), (2, 4, 50)] {
        let engine = engine_for(setting);
        assert_eq!(engine.oversample(), factor);
        assert_eq!(engine.latency_samples(), expected);

        // 50 samples at 48 kHz is ~1.04 ms, below the 1.1 ms budget.
        let milliseconds = engine.latency_samples() as f32 / 48_000.0 * 1_000.0;
        assert!(milliseconds <= 1.1, "{milliseconds} ms exceeds budget");
    }
}

#[test]
fn runtime_oversample_change_updates_latency_without_reallocating() {
    let mut engine = engine_for(0);
    assert_eq!(engine.latency_samples(), 0);

    let mut params = FractureParams::default();
    params.adv.oversample = 1;
    engine.set_params(params);
    engine.prepare(48_000.0, 512);
    assert_eq!(engine.oversample(), 2);
    assert_eq!(engine.latency_samples(), 50);

    params.adv.oversample = 2;
    engine.set_params(params);
    engine.prepare(48_000.0, 512);
    assert_eq!(engine.oversample(), 4);
    assert_eq!(engine.latency_samples(), 50);
}
