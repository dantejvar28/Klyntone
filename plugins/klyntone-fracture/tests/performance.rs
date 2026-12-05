//! WP14 performance profile: one core percentage for the full engine at
//! 1 voice/16 voices, 1x/2x/4x and 8/16 modal resonators.
//!
//! `#[ignore]` because wall-clock CPU measurements are machine and load
//! dependent; the test prints a Markdown table and the numbers are recorded in
//! `README.md` / `renders/README.md`.
//!
//! ```sh
//! cargo test --release --test performance -- --ignored --nocapture --test-threads=1
//! ```

use std::sync::Arc;
use std::time::Instant;

use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::FractureParams;

const SAMPLE_RATE: usize = 48_000;
const BLOCK: usize = 512;
const PASS_SECONDS: usize = 5;
const PASSES: usize = 3;
const WARMUP_SECONDS: usize = 1;

const VOICES: [u8; 16] = [
    36, 38, 40, 41, 43, 45, 47, 48, 50, 52, 53, 55, 57, 59, 60, 62,
];

#[derive(Clone, Copy, Debug)]
struct Scenario {
    name: &'static str,
    oversample: i32,
    modes: i32,
    air: i32,
    voices: usize,
}

const SCENARIOS: [Scenario; 12] = [
    Scenario {
        name: "idle 2x",
        oversample: 1,
        modes: 8,
        air: 2,
        voices: 0,
    },
    Scenario {
        name: "1 voice 1x 8 modes",
        oversample: 0,
        modes: 8,
        air: 2,
        voices: 1,
    },
    Scenario {
        name: "1 voice 2x 8 modes",
        oversample: 1,
        modes: 8,
        air: 2,
        voices: 1,
    },
    Scenario {
        name: "1 voice 4x 8 modes",
        oversample: 2,
        modes: 8,
        air: 2,
        voices: 1,
    },
    Scenario {
        name: "1 voice 2x 16 modes",
        oversample: 1,
        modes: 16,
        air: 4,
        voices: 1,
    },
    Scenario {
        name: "16 voices 1x 8 modes",
        oversample: 0,
        modes: 8,
        air: 2,
        voices: 16,
    },
    Scenario {
        name: "16 voices 1x 16 modes",
        oversample: 0,
        modes: 16,
        air: 4,
        voices: 16,
    },
    Scenario {
        name: "16 voices 2x 8 modes",
        oversample: 1,
        modes: 8,
        air: 2,
        voices: 16,
    },
    Scenario {
        name: "16 voices 2x 16 modes",
        oversample: 1,
        modes: 16,
        air: 4,
        voices: 16,
    },
    Scenario {
        name: "8 voices 4x 8 modes",
        oversample: 2,
        modes: 8,
        air: 2,
        voices: 8,
    },
    Scenario {
        name: "16 voices 4x 8 modes",
        oversample: 2,
        modes: 8,
        air: 2,
        voices: 16,
    },
    Scenario {
        name: "16 voices 4x 16 modes",
        oversample: 2,
        modes: 16,
        air: 4,
        voices: 16,
    },
];

fn full_engine_params(scenario: Scenario) -> FractureParams {
    let mut params = FractureParams::default();
    // Every engine and the full output chain are active: DF + CR + CA + PT +
    // TM + TC + chain (drive/EQ/chorus/reverb/limiter).
    params.df.on = true;
    params.df.level = 0.7;
    params.df.fracture = 0.35;
    params.df.fold = 0.2;
    params.cr.on = true;
    params.cr.level = 0.5;
    params.cr.resonance = 0.5;
    params.ca.on = true;
    params.ca.level = 0.25;
    params.pt.on = true;
    params.pt.level = 0.4;
    params.tm.on = true;
    params.tc.on = true;
    params.tc.mix = 0.3;
    params.tc.feedback = 0.45;
    params.chain.chorus_on = true;
    params.chain.reverb_on = true;
    params.chain.reverb_mix = 0.3;
    params.main.voice_count = 16;
    params.main.master_gain = -6.0;
    params.main.limiter_on = true;
    params.main.limiter_ceiling_db = -1.0;
    params.adv.resonator_modes = scenario.modes;
    // `quality` caps the effective mode count at 4/8/16; a 16-mode scenario
    // needs quality 2 or the engine renders only 8 modes.
    params.adv.quality = if scenario.modes > 8 { 2 } else { 1 };
    params.adv.oversample = scenario.oversample;
    params.ca.voices = scenario.air;
    params
}

fn note_events(count: usize) -> Vec<SynthEvent> {
    VOICES[..count]
        .iter()
        .map(|&note| SynthEvent::NoteOn {
            timing: 0,
            note,
            velocity: 0.85,
            channel: 0,
            note_id: note as i32,
        })
        .collect()
}

struct Pass {
    elapsed_seconds: f64,
    cpu_seconds: f64,
    peak: f32,
    finite: bool,
    out_of_range: usize,
    active_voices: usize,
}

/// Process CPU time from `/proc/self/stat` (utime + stime). Using process CPU
/// time instead of wall time makes the profile meaningful on a shared or
/// otherwise busy machine. `USER_HZ` is 100 on Linux x86_64.
fn process_cpu_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").expect("read /proc/self/stat");
    let rest = &stat[stat.rfind(')').expect("comm terminator") + 2..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let utime: u64 = fields[11].parse().expect("utime");
    let stime: u64 = fields[12].parse().expect("stime");
    (utime + stime) as f64 / 100.0
}

fn render_pass(scenario: Scenario, seconds: usize, send_notes: bool) -> Pass {
    let params = full_engine_params(scenario);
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

    let events = if send_notes {
        note_events(scenario.voices)
    } else {
        Vec::new()
    };
    let total = seconds * SAMPLE_RATE;
    let mut left = vec![0.0_f32; BLOCK.min(total)];
    let mut right = vec![0.0_f32; BLOCK.min(total)];
    let mut peak = 0.0_f32;
    let mut finite = true;
    let mut out_of_range = 0usize;
    let mut rendered = 0usize;

    let cpu_started = process_cpu_seconds();
    let started = Instant::now();
    let mut first_block = true;
    while rendered < total {
        let frames = BLOCK.min(total - rendered);
        let block_events: &[SynthEvent] = if first_block { &events } else { &[] };
        engine.process_block(
            &mut left[..frames],
            &mut right[..frames],
            frames,
            block_events,
        );
        first_block = false;
        for &sample in left[..frames].iter().chain(&right[..frames]) {
            if sample.is_finite() {
                peak = peak.max(sample.abs());
                if sample.abs() > 1.0 {
                    out_of_range += 1;
                }
            } else {
                finite = false;
            }
        }
        rendered += frames;
    }
    let elapsed = started.elapsed().as_secs_f64();
    let cpu_seconds = process_cpu_seconds() - cpu_started;
    Pass {
        elapsed_seconds: elapsed,
        cpu_seconds,
        peak,
        finite,
        out_of_range,
        active_voices: engine.active_voice_count(),
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

#[test]
#[ignore = "wall-clock CPU measurement; run with --test-threads=1"]
fn cpu_profile_full_engine() {
    println!(
        "\n| Scenario | Oversample | Modes | Air | Voices | Median CPU | Worst CPU | Median wall | Peak dBFS | Result |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |");

    for scenario in SCENARIOS {
        let _ = render_pass(scenario, WARMUP_SECONDS, scenario.voices > 0);
        let mut cpus = Vec::with_capacity(PASSES);
        let mut walls = Vec::with_capacity(PASSES);
        let mut worst_result: Option<Pass> = None;
        for _ in 0..PASSES {
            let pass = render_pass(scenario, PASS_SECONDS, scenario.voices > 0);
            let cpu = pass.cpu_seconds / PASS_SECONDS as f64 * 100.0;
            cpus.push(cpu);
            walls.push(pass.elapsed_seconds / PASS_SECONDS as f64 * 100.0);
            let replace = worst_result
                .as_ref()
                .is_none_or(|current| pass.cpu_seconds > current.cpu_seconds);
            if replace {
                worst_result = Some(pass);
            }
        }
        let worst = worst_result.expect("at least one pass");
        let median_cpu = median(&mut cpus);
        let worst_cpu = *cpus.last().expect("sorted");
        let median_wall = median(&mut walls);
        let peak_db = if worst.peak > 0.0 {
            20.0 * worst.peak.log10()
        } else {
            f32::NEG_INFINITY
        };
        let ok = worst.finite && worst.out_of_range == 0;
        println!(
            "| {} | {}x | {} | {} | {} | {:.1} % | {:.1} % | {:.1} % | {:.2} | {} |",
            scenario.name,
            1 << scenario.oversample,
            scenario.modes,
            scenario.air,
            if scenario.voices == 0 {
                "0".to_owned()
            } else {
                worst.active_voices.to_string()
            },
            median_cpu,
            worst_cpu,
            median_wall,
            peak_db,
            if ok { "finite, no clip" } else { "FAIL" }
        );
        assert!(worst.finite, "{} produced NaN/Inf", scenario.name);
        assert_eq!(
            worst.out_of_range, 0,
            "{} produced samples outside [-1, 1]",
            scenario.name
        );
        if scenario.voices > 0 {
            assert!(
                worst.peak > 0.0,
                "{} did not render audio (peak {})",
                scenario.name,
                worst.peak
            );
            assert_eq!(
                worst.active_voices, scenario.voices,
                "{} allocated the wrong number of voices",
                scenario.name
            );
        }
    }
    println!();
}
