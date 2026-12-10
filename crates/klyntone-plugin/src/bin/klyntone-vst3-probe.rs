//! Offline probe for the `vst3-host` crate.
//!
//! Loads one VST3 plugin, prints its metadata and parameters, then runs a short
//! offline render through it (no audio device / cpal backend involved), and
//! round-trips its opaque state.
//!
//! Usage:
//!   cargo run -p klyntone-plugin --bin klyntone-vst3-probe -- [PLUGIN_PATH]
//!
//! Default path: /home/daniel/.vst3/yabridge/SPAN.vst3
//!
//! Pass `--open-editor` to open the plugin's native editor for two seconds.
//! That is off by default because native GUIs can block and are not
//! runtime-verified by the crate on Linux. An X11 parent must be supplied via
//! `KLYNTONE_EDITOR_PARENT=<hex window id>`.
//!
//! Pass `--isolate` to host the plugin out of process. The helper binary
//! (`vst3-host-helper`) must be beside this executable or pointed to by
//! `VST3_HOST_HELPER_PATH`.

use std::f64::consts::TAU;
use std::path::PathBuf;
use std::time::Duration;

use vst3_host::audio::{AudioBuffers, BusDirection, MediaType};
use vst3_host::plugin::ProcessMode;
use vst3_host::{Vst3Host, simple};

const DEFAULT_PLUGIN: &str = "/home/daniel/.vst3/yabridge/SPAN.vst3";
const SAMPLE_RATE: f64 = 48_000.0;
const BLOCK_SIZE: usize = 512;
const BLOCKS: usize = 32;

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut path = PathBuf::from(DEFAULT_PLUGIN);
    let mut open_editor = false;
    let mut isolate = false;

    for arg in args.by_ref() {
        match arg.as_str() {
            "--open-editor" => open_editor = true,
            // `--isolate` is only meaningful when the crate is built with the
            // `process-isolation` feature (it is off by default in Klyntone).
            "--isolate" => isolate = true,
            other => path = PathBuf::from(other),
        }
    }

    println!("plugin path : {}", path.display());
    if !path.exists() {
        return Err(format!("path does not exist: {}", path.display()).into());
    }

    // NOTE: in-process loading executes plugin code in this process. A plugin
    // that aborts during init takes the probe down with it; that is exactly the
    // risk process isolation exists to contain.
    let mut host = Vst3Host::builder()
        .sample_rate(SAMPLE_RATE)
        .block_size(BLOCK_SIZE)
        .input_channels(2)
        .output_channels(2)
        .with_process_isolation(isolate)
        .build()?;

    let mut plugin = match host.load_plugin(&path) {
        Ok(plugin) => plugin,
        Err(err) => return Err(format!("load_plugin failed: {err}").into()),
    };

    let info = plugin.info();
    println!("name        : {}", info.name);
    println!("vendor      : {}", info.vendor);
    println!("version     : {}", info.version);
    println!("category    : {}", info.category);
    println!("uid         : {}", info.uid);
    println!(
        "buses       : {} audio in / {} audio out, midi in: {}, midi out: {}, gui: {}",
        info.audio_inputs,
        info.audio_outputs,
        info.has_midi_input,
        info.has_midi_output,
        info.has_gui
    );
    println!("sample rate : {}", plugin.sample_rate());
    println!("block size  : {}", plugin.block_size());
    println!("latency     : {} samples", plugin.latency_samples());
    println!("tail        : {} samples", plugin.tail_samples());
    println!("editor      : has_editor={}", plugin.has_editor());
    if plugin.has_editor() {
        match plugin.get_editor_size() {
            Ok((w, h)) => println!("editor size : {w}x{h}"),
            Err(err) => println!("editor size : unavailable ({err})"),
        }
    }
    match plugin.audio_bus_layout() {
        Ok(layout) => println!("bus layout  : {layout:?}"),
        Err(err) => println!("bus layout  : unavailable ({err})"),
    }

    // --- parameters -------------------------------------------------------
    let params = plugin.get_parameters()?;
    println!("parameters  : {}", params.len());
    for param in params.iter().take(8) {
        let display = plugin
            .format_parameter(param.id, param.value)
            .unwrap_or_else(|_| "<format failed>".into());
        println!(
            "  id={:<4} name={:<28} value={:.4} display={:<16} default={:.4} flags=0x{:x}",
            param.id, param.name, param.value, display, param.default, param.flags
        );
    }

    // --- state round-trip -------------------------------------------------
    match plugin.save_state() {
        Ok(state) => {
            println!("state save  : {} bytes", state.len());
            if let Some(first) = params.first() {
                let original = first.value;
                let target = if original > 0.5 { 0.25 } else { 0.75 };
                plugin.set_parameter(first.id, target)?;
                println!(
                    "state test  : param {} {:.3} -> {:.3} (set)",
                    first.id, original, target
                );
                plugin.load_state(&state)?;
                let restored = plugin.get_parameter(first.id)?;
                println!("state test  : restored {:.6}", restored);
            }
        }
        Err(err) => println!("state save  : failed ({err})"),
    }

    // --- offline processing ----------------------------------------------
    plugin.set_process_mode(ProcessMode::Offline)?;
    plugin.start_processing()?;

    let mut buffers = AudioBuffers::new(2, 2, BLOCK_SIZE, SAMPLE_RATE);
    let mut phase = 0.0f64;
    let mut input_peak = 0.0f32;
    let mut output_peak = 0.0f32;
    let mut output_energy = 0.0f64;
    let mut output_samples = 0usize;

    for _block in 0..BLOCKS {
        for ch in &mut buffers.inputs {
            for sample in ch.iter_mut() {
                *sample = (0.25 * (phase * TAU).sin()) as f32;
                input_peak = input_peak.max(sample.abs());
                phase = (phase + 440.0 / SAMPLE_RATE) % 1.0;
            }
        }
        buffers.outputs.iter_mut().for_each(|ch| ch.fill(0.0));

        plugin.process_audio(&mut buffers)?;

        for ch in &buffers.outputs {
            for &sample in ch {
                output_peak = output_peak.max(sample.abs());
                output_energy += (sample as f64) * (sample as f64);
                output_samples += 1;
            }
        }
    }

    // A block of pure silence, to show the plugin is not simply echoing input.
    buffers.clear();
    plugin.process_audio(&mut buffers)?;
    let silence_peak = buffers
        .outputs
        .iter()
        .flat_map(|ch| ch.iter())
        .fold(0.0f32, |m, s| m.max(s.abs()));

    plugin.stop_processing()?;

    let output_rms = if output_samples > 0 {
        (output_energy / output_samples as f64).sqrt()
    } else {
        0.0
    };
    println!(
        "render      : {} blocks x {} frames @ {:.0} Hz ({:.3} s)",
        BLOCKS,
        BLOCK_SIZE,
        SAMPLE_RATE,
        BLOCKS as f64 * BLOCK_SIZE as f64 / SAMPLE_RATE
    );
    println!("input peak  : {input_peak:.6}");
    println!("output peak : {output_peak:.6}");
    println!("output rms  : {output_rms:.6}");
    println!("silence peak: {silence_peak:.6}");

    // --- optional native editor ------------------------------------------
    // VST3 `IPlugView::attached` needs a real parent window.  Creating one is a
    // host/GUI-framework job (Klyntone uses eframe/egui), so the probe only
    // opens the editor when an existing X11 window id is supplied:
    //   KLYNTONE_EDITOR_PARENT=0x... klyntone-vst3-probe --open-editor
    if open_editor {
        #[cfg(target_os = "linux")]
        {
            match std::env::var("KLYNTONE_EDITOR_PARENT")
                .ok()
                .and_then(|raw| {
                    let raw = raw.trim_start_matches("0x");
                    u32::from_str_radix(raw, 16).ok()
                }) {
                Some(window_id) if plugin.has_editor() => {
                    println!("editor      : opening inside X11 window 0x{window_id:x}");
                    let parent = vst3_host::plugin::WindowHandle::from_x11(window_id);
                    match plugin.open_editor(parent) {
                        Ok(()) => {
                            for _ in 0..200 {
                                std::thread::sleep(Duration::from_millis(10));
                                plugin.service_run_loop();
                            }
                            let _ = plugin.close_editor();
                            println!("editor      : closed");
                        }
                        Err(err) => println!("editor      : open failed ({err})"),
                    }
                }
                Some(_) => println!("editor      : plugin reports no editor"),
                None => println!(
                    "editor      : skipped; set KLYNTONE_EDITOR_PARENT to an X11 window id to attach"
                ),
            }
        }
        // The probe has no window system of its own; the real host is P3.
        #[cfg(not(target_os = "linux"))]
        {
            println!("editor      : native editor host is not available on this target");
        }
    } else if plugin.has_editor() {
        println!("editor      : not opened (pass --open-editor to try)");
    }

    // --- sample-accurate parameter + transport smoke test -----------------
    // These only mutate host-side queues and are safe without processing.
    if let Some(param) = params.first() {
        let _ = plugin.begin_host_edit(param.id);
        let _ = plugin.end_host_edit(param.id);
    }
    println!(
        "transport   : tempo/time-signature setters -> {:?} / {:?}",
        plugin.set_tempo(120.0),
        plugin.set_time_signature(4, 4)
    );
    println!(
        "transport   : set_playing -> {:?}",
        plugin.set_playing(false)
    );

    // Bus activation is only legal while stopped; just exercise the call.
    println!(
        "bus toggle  : {:?}",
        plugin.set_bus_active(MediaType::Audio, BusDirection::Input, 0, true)
    );

    // `simple::load_plugin` is the convenience path; report that it also works
    // for this plugin without needing a configured host. It is always
    // in-process, so skip it in `--isolate` mode to avoid a second Wine load.
    if isolate {
        println!("simple API  : skipped in --isolate mode (simple API is in-process)");
    } else {
        match simple::load_plugin_with_settings(&path, SAMPLE_RATE, BLOCK_SIZE) {
            Ok(p) => println!(
                "simple API  : loaded `{}` (vendor `{}`)",
                p.info().name,
                p.info().vendor
            ),
            Err(err) => println!("simple API  : failed ({err})"),
        }
    }

    println!("OK");
    Ok(())
}
