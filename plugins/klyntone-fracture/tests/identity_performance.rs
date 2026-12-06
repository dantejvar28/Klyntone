//! Identity-path CPU check for the full engine.
//!
//! `#[ignore]` because wall-clock CPU depends on the machine. Run with:
//!
//! ```sh
//! cargo test --release --test identity_performance -- --ignored --nocapture --test-threads=1
//! ```

use std::sync::Arc;
use std::time::Instant;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::{FractureParams, IdentityParams};

const SAMPLE_RATE: usize = 48_000;
const BLOCK: usize = 512;
const SECONDS: usize = 5;
const VOICES: [u8; 16] = [
    36, 38, 40, 41, 43, 45, 47, 48, 50, 52, 53, 55, 57, 59, 60, 62,
];

fn render(params: FractureParams) -> f64 {
    let mut engine = Engine::new(Arc::new(SharedState::new()));
    engine.set_params(params);
    engine.prepare(SAMPLE_RATE as f32, BLOCK);
    engine.set_transport(TransportSnapshot {
        playing: false,
        tempo_bpm: 120.0,
        tempo_valid: false,
        sample_rate: SAMPLE_RATE as f32,
        ..TransportSnapshot::default()
    });
    let total = SECONDS * SAMPLE_RATE;
    let mut left = [0.0_f32; BLOCK];
    let mut right = [0.0_f32; BLOCK];
    let mut events = Vec::with_capacity(VOICES.len());
    for (index, note) in VOICES.iter().enumerate() {
        events.push(SynthEvent::NoteOn {
            timing: 0,
            note: *note,
            velocity: 0.8,
            channel: 0,
            note_id: index as i32,
        });
    }
    let started = Instant::now();
    let mut offset = 0usize;
    while offset < total {
        let frames = BLOCK.min(total - offset);
        left[..frames].fill(0.0);
        right[..frames].fill(0.0);
        let block_events: &[SynthEvent] = if offset == 0 { &events } else { &[] };
        engine.process_block(
            &mut left[..frames],
            &mut right[..frames],
            frames,
            block_events,
        );
        offset += frames;
    }
    started.elapsed().as_secs_f64() / SECONDS as f64 * 100.0
}

#[test]
#[ignore = "wall-clock CPU measurement; run explicitly"]
fn identity_path_cpu_profile() {
    let identity = IdentityParams {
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
    };
    let bypass = render(FractureParams::default());
    let active = render(FractureParams {
        identity,
        ..FractureParams::default()
    });
    println!("identity bypass: {bypass:.1}% of one core (16 voices, 2x)");
    println!("identity active: {active:.1}% of one core (16 voices, 2x)");
    assert!(bypass.is_finite() && active.is_finite());
    assert!(
        active < 200.0,
        "identity path is not real-time: {active:.1}%"
    );
}
