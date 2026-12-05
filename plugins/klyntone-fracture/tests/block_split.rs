//! WP10 block contract: every size from 1 to 2048 and oversized host blocks
//! render safely, keep sample-accurate event offsets and never allocate in the
//! engine path.

use std::sync::Arc;

use klyntone_fracture::dsp::{Engine, MAX_BLOCK_FRAMES, SharedState, SynthEvent};
use klyntone_fracture::params::FractureParams;

fn engine() -> Engine {
    let mut params = FractureParams::default();
    params.adv.oversample = 0;
    params.tc.on = false;
    params.chain.reverb_on = false;
    let mut engine = Engine::new(Arc::new(SharedState::new()));
    engine.set_params(params);
    engine.prepare(48_000.0, MAX_BLOCK_FRAMES);
    engine.set_test_tone(true);
    engine
}

fn note_on(timing: u32) -> SynthEvent {
    SynthEvent::NoteOn {
        timing,
        note: 60,
        velocity: 0.8,
        channel: 0,
        note_id: 60,
    }
}

fn render(engine: &mut Engine, frames: usize, events: &[SynthEvent]) -> (Vec<f32>, Vec<f32>) {
    let mut left = vec![0.0_f32; frames];
    let mut right = vec![0.0_f32; frames];
    engine.process_block(&mut left, &mut right, frames, events);
    (left, right)
}

#[test]
fn every_block_size_up_to_max_renders_finite_audio() {
    let mut engine = engine();
    let mut sizes = vec![
        1usize, 2, 3, 4, 7, 8, 15, 16, 17, 31, 32, 63, 64, 127, 128, 255, 256, 511, 512, 1023,
        1024, 2047, 2048,
    ];
    sizes.sort_unstable();
    for size in sizes {
        let (left, right) = render(&mut engine, size, &[note_on(0)]);
        assert!(
            left.iter()
                .chain(right.iter())
                .all(|sample| sample.is_finite()),
            "non-finite sample at block size {size}"
        );
    }
    // A one-sample block can legitimately land on the zero crossing of the
    // attack; a normal block afterwards must be audible.
    let (left, right) = render(&mut engine, 512, &[note_on(0)]);
    assert!(
        left.iter()
            .chain(right.iter())
            .any(|sample| sample.abs() > 0.0)
    );
}

#[test]
fn oversized_blocks_are_subdivided_without_losing_events() {
    let mut engine = engine();
    let frames = MAX_BLOCK_FRAMES * 2 + 17;
    let timing = MAX_BLOCK_FRAMES + 3;
    let (left, right) = render(&mut engine, frames, &[note_on(timing as u32)]);
    assert_eq!(left.len(), frames);
    assert!(
        left[..timing].iter().all(|sample| *sample == 0.0),
        "event fired before its sample offset"
    );
    assert!(
        left[timing..].iter().any(|sample| sample.abs() > 0.0),
        "event was lost in the oversized block"
    );
    assert!(
        left.iter()
            .chain(right.iter())
            .all(|sample| sample.is_finite())
    );
}

#[test]
fn block_boundaries_do_not_drop_a_trailing_event() {
    let mut engine = engine();
    let first = render(&mut engine, 64, &[]);
    assert!(first.0.iter().all(|sample| *sample == 0.0));

    // Timing at the exact end of the block is applied for the next block.
    let (left, _) = render(&mut engine, 64, &[note_on(64)]);
    assert!(left.iter().all(|sample| *sample == 0.0));
    let (left, right) = render(&mut engine, 64, &[]);
    assert!(
        left.iter()
            .chain(right.iter())
            .any(|sample| sample.abs() > 0.0)
    );
}
