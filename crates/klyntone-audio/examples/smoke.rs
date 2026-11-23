use std::sync::Arc;
use std::time::Duration;

use klyntone_audio::{AudioEngine, ClipMix, EngineConfig, MixSnapshot, TrackMix};

fn main() {
    println!("outputs: {:?}", klyntone_audio::list_output_devices());
    println!("inputs: {:?}", klyntone_audio::list_input_devices());

    let (engine, handle) = match AudioEngine::start(EngineConfig {
        sample_rate: 48_000,
        buffer_size: 512,
    }) {
        Ok(pair) => pair,
        Err(error) => {
            println!("audio unavailable (graceful): {error}");
            return;
        }
    };
    println!("status: {:?}", engine.status());

    handle.set_test_tone(true);
    std::thread::sleep(Duration::from_millis(250));
    println!(
        "tone peak={:?} playing={} pos={} errors={}",
        handle.master_peak(),
        handle.is_playing(),
        handle.playhead_samples(),
        handle.stream_error_count()
    );

    handle.set_test_tone(false);
    let snapshot = Arc::new(MixSnapshot {
        sample_rate: engine.status().sample_rate,
        master_gain_db: -6.0,
        tracks: vec![TrackMix {
            gain_db: -3.0,
            pan: -0.5,
            muted: false,
            clips: vec![ClipMix {
                start: 0,
                offset: 0,
                duration: 48_000,
                fade_in: 240,
                fade_out: 240,
                gain_db: 0.0,
                volume_envelope: Vec::new(),
                pan_envelope: Vec::new(),
                channels: 1,
                pcm: Arc::new(vec![0.1; 48_000]),
            }],
        }],
    });
    handle.load_snapshot(snapshot);
    handle.seek_samples(0);
    handle.play();
    std::thread::sleep(Duration::from_millis(250));
    println!(
        "clip peak={:?} playing={} pos={} errors={}",
        handle.master_peak(),
        handle.is_playing(),
        handle.playhead_samples(),
        handle.stream_error_count()
    );
    handle.stop();
    println!("stopped pos={}", handle.playhead_samples());
}
