//! Manual smoke test for input capture, monitoring and WAV recording.
//!
//! Run with: `cargo run -p klyntone-audio --example monitor_smoke`
//!
//! It records one second from the default input and routes the same signal to
//! the default output while monitoring is enabled.  Silence is fine; the point
//! is that both streams run together and the WAV is finalized.

use std::time::Duration;

use klyntone_audio::{AudioEngine, EngineConfig, InputConfig, InputEngine};

fn main() {
    let (input_engine, input, monitor) = match InputEngine::start(InputConfig::default()) {
        Ok(started) => started,
        Err(error) => {
            println!("input unavailable (graceful): {error}");
            return;
        }
    };
    println!("input: {:?}", input_engine.status());

    let (output_engine, output) = match AudioEngine::start_with_monitor(
        EngineConfig {
            sample_rate: input_engine.status().sample_rate,
            buffer_size: 256,
        },
        Some(monitor),
    ) {
        Ok(started) => started,
        Err(error) => {
            println!("output unavailable (graceful): {error}");
            return;
        }
    };
    println!("output: {:?}", output_engine.status());

    let path =
        std::env::temp_dir().join(format!("klyntone-monitor-smoke-{}.wav", std::process::id()));
    input.set_monitoring(true);
    if let Err(error) = input.start_recording(path.clone()) {
        println!("could not start recording: {error}");
        return;
    }
    println!("recording to {}", path.display());

    std::thread::sleep(Duration::from_secs(1));
    println!(
        "monitoring={} input_peak={:?} output_peak={:?} frames={} overflow={}",
        input.is_monitoring(),
        input.input_peak(),
        output.master_peak(),
        input.recorded_frames(),
        input.overflow_samples()
    );
    input.set_monitoring(false);

    match input.stop_recording() {
        Ok(result) => println!(
            "recorded {} frames at {} Hz / {} ch to {}",
            result.frames,
            result.sample_rate,
            result.channels,
            result.path.display()
        ),
        Err(error) => println!("recording error: {error}"),
    }
    if let Some(error) = input.record_error() {
        println!("record_error: {error}");
    }
}
