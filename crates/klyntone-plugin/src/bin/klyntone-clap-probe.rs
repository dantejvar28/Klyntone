//! Compile-only CLAP probe built on `clack-host` + `clack-extensions`.
//!
//! No CLAP plugin is installed on this machine, so the runtime path is
//! currently blocked: run without arguments and the probe reports that.
//!
//! Build:
//!   cargo build -p klyntone-plugin --features clap-host --bin klyntone-clap-probe
//!
//! Run against a real `.clap`:
//!   cargo run -p klyntone-plugin --features clap-host --bin klyntone-clap-probe -- /path/plugin.clap

use std::ffi::CStr;
use std::path::PathBuf;

use clack_extensions::audio_ports::PluginAudioPorts;
use clack_extensions::params::{ParamInfoBuffer, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::factory::plugin::PluginFactory;
use clack_host::prelude::*;

struct ProbeShared;

impl<'a> SharedHandler<'a> for ProbeShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct ProbeHost;

impl HostHandlers for ProbeHost {
    type Shared<'a> = ProbeShared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/daniel/.clap"));

    if !path.exists() {
        println!(
            "no CLAP plugin at {}; runtime testing blocked (none installed under ~/.clap or /usr/lib/clap)",
            path.display()
        );
        println!("probe compiled successfully; pass a .clap path to exercise it");
        return Ok(());
    }

    // SAFETY: loading a shared library executes its initializers. A buggy
    // plugin can abort the process; real hosting needs out-of-process
    // scanning, which clack does not provide by itself.
    let entry = unsafe { PluginEntry::load(&path)? };
    let factory = entry
        .get_factory::<PluginFactory>()
        .ok_or("entry exposes no plugin factory")?;

    println!("plugin file : {}", path.display());
    for descriptor in factory.plugin_descriptors() {
        println!(
            "descriptor  : id={} name={} vendor={} version={}",
            opt_cstr(descriptor.id()),
            opt_cstr(descriptor.name()),
            opt_cstr(descriptor.vendor()),
            opt_cstr(descriptor.version()),
        );
        let features: Vec<String> = descriptor
            .features()
            .map(|f| String::from_utf8_lossy(f.to_bytes()).into_owned())
            .collect();
        println!("features    : {}", features.join(", "));
    }

    let descriptor = factory
        .plugin_descriptors()
        .next()
        .ok_or("plugin factory advertises no descriptors")?;
    let plugin_id = descriptor.id().ok_or("descriptor has no id")?;

    let host_info = HostInfo::new(
        "Klyntone",
        "Klyntone contributors",
        "https://example.invalid/klyntone",
        "0.1.0",
    )?;
    let mut instance =
        PluginInstance::<ProbeHost>::new(|_| ProbeShared, |_| (), &entry, plugin_id, &host_info)?;

    {
        let handle = instance.plugin_handle();

        if let Some(params) = handle.get_extension::<PluginParams>() {
            let count = params.count(&handle);
            println!("parameters  : {count}");
            let mut buffer = ParamInfoBuffer::new();
            for index in 0..count.min(8) {
                if let Some(info) = params.get_info(&handle, index, &mut buffer) {
                    let name = String::from_utf8_lossy(info.name);
                    let value = params.get_value(&handle, info.id).unwrap_or(f64::NAN);
                    let mut text = [0u8; 64];
                    let display = params
                        .value_to_text(&handle, info.id, value, &mut text)
                        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                        .unwrap_or_else(|_| "<no format>".into());
                    println!(
                        "  id={:<4} name={:<24} min={} max={} default={} value={value} display={display}",
                        info.id.get(),
                        name,
                        info.min_value,
                        info.max_value,
                        info.default_value,
                    );
                }
            }
        } else {
            println!("parameters  : plugin has no params extension");
        }

        if let Some(state) = handle.get_extension::<PluginState>() {
            let mut blob = Vec::new();
            match state.save(&handle, &mut blob) {
                Ok(()) => println!("state save  : {} bytes", blob.len()),
                Err(err) => println!("state save  : failed ({err})"),
            }
        } else {
            println!("state save  : plugin has no state extension");
        }

        if let Some(ports) = handle.get_extension::<PluginAudioPorts>() {
            println!(
                "audio ports : {} in / {} out",
                ports.count(&handle, true),
                ports.count(&handle, false)
            );
        }
    }

    // The actual render path is intentionally compile-only; see
    // `render_skeleton` below for the exact clack call sequence.
    render_skeleton(&mut instance)?;

    println!("OK");
    Ok(())
}

/// Exact clack-host processing sequence Klyntone should wrap. It is compiled
/// but not called until a real CLAP plugin is available.
#[allow(dead_code)]
fn render_skeleton(
    instance: &mut PluginInstance<ProbeHost>,
) -> Result<(), Box<dyn std::error::Error>> {
    const FRAMES: usize = 512;

    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: FRAMES as u32,
        max_frames_count: FRAMES as u32,
    };
    let audio_processor = instance.activate(|_, _| (), config)?;

    let mut input_left = [0.0f32; FRAMES];
    let mut input_right = [0.0f32; FRAMES];
    let mut output_left = [0.0f32; FRAMES];
    let mut output_right = [0.0f32; FRAMES];

    let mut input_ports = AudioPorts::with_capacity(2, 1);
    let mut output_ports = AudioPorts::with_capacity(2, 1);

    let input_audio = input_ports.with_input_buffers([AudioPortBuffer {
        latency: 0,
        channels: AudioPortBufferType::f32_input_only(
            [&mut input_left[..], &mut input_right[..]]
                .into_iter()
                .map(InputChannel::constant),
        ),
    }]);
    let mut output_audio = output_ports.with_output_buffers([AudioPortBuffer {
        latency: 0,
        channels: AudioPortBufferType::f32_output_only(
            [&mut output_left[..], &mut output_right[..]].into_iter(),
        ),
    }]);

    let input_event_buffer: [clack_host::events::event_types::NoteOnEvent; 0] = [];
    let mut output_event_buffer = EventBuffer::new();
    let input_events = InputEvents::from_buffer(&input_event_buffer);
    let mut output_events = OutputEvents::from_buffer(&mut output_event_buffer);

    let mut processor = audio_processor.start_processing()?;
    let status = processor.process(
        &input_audio,
        &mut output_audio,
        &input_events,
        &mut output_events,
        Some(0),
        None,
    )?;
    println!("process     : {status:?}");
    let _stopped = processor.stop_processing();
    Ok(())
}

fn opt_cstr(value: Option<&CStr>) -> String {
    value
        .map(|v| v.to_string_lossy().into_owned())
        .unwrap_or_else(|| "<none>".into())
}
