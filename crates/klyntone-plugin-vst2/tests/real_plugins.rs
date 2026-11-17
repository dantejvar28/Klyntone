//! Optional smoke test against the ZynAddSubFX VST2 plugins installed on this
//! development machine.
//!
//! These files are not part of the repository and are not required for the
//! crate's normal test suite.  Run with:
//!
//! ```text
//! cargo test -p klyntone-plugin-vst2 --test real_plugins -- --ignored --nocapture
//! ```

use std::path::Path;

use klyntone_plugin_vst2::Vst2Plugin;

fn probe(path: &str) {
    let path = Path::new(path);
    if !path.is_file() {
        eprintln!("skipping {}: not installed", path.display());
        return;
    }

    let mut plugin = Vst2Plugin::load(path).unwrap_or_else(|error| {
        panic!("failed to load {}: {error}", path.display());
    });
    let info = plugin.info().clone();
    println!("{info:#?}");

    plugin.set_sample_rate(48_000.0).expect("sample rate");
    plugin.set_block_size(512).expect("block size");
    plugin.resume().expect("resume");

    if info.num_params > 0 {
        let value = plugin.get_parameter(0);
        println!("parameter 0: {} = {value}", plugin.parameter_name(0));
        plugin.set_parameter(0, value);
    }

    let frames = 512;
    let mut channels: Vec<Vec<f32>> = (0..info.num_outputs.max(0))
        .map(|_| vec![0.0_f32; frames])
        .collect();
    let inputs: Vec<Vec<f32>> = (0..info.num_inputs.max(0))
        .map(|channel| {
            (0..frames)
                .map(|frame| {
                    let phase = std::f32::consts::TAU * 440.0 * frame as f32 / 48_000.0
                        + channel as f32 * 0.5;
                    phase.sin() * 0.2
                })
                .collect()
        })
        .collect();
    let input_slices: Vec<&[f32]> = inputs.iter().map(Vec::as_slice).collect();
    let mut output_slices: Vec<&mut [f32]> = channels
        .iter_mut()
        .map(|channel| channel.as_mut_slice())
        .collect();

    plugin
        .process_replacing(&input_slices, &mut output_slices, frames)
        .expect("process");
    let peak = channels
        .iter()
        .flat_map(|channel| channel.iter())
        .fold(0.0_f32, |peak, sample| {
            assert!(sample.is_finite(), "plugin produced a non-finite sample");
            peak.max(sample.abs())
        });
    println!("processed {frames} frames, peak {peak}");

    if let Ok(bank) = plugin.get_chunk() {
        println!("bank chunk: {} bytes", bank.len());
        if let Err(error) = plugin.set_chunk(&bank) {
            println!("restoring bank chunk failed: {error}");
        }
    } else {
        println!("bank chunk unsupported");
    }
    if let Ok(chunk) = plugin.get_program_chunk() {
        println!("program chunk: {} bytes", chunk.len());
        if let Err(error) = plugin.set_program_chunk(&chunk) {
            println!("restoring program chunk failed: {error}");
        }
    } else {
        println!("program chunk unsupported");
    }

    plugin.suspend().expect("suspend");
    plugin.close().expect("close");
}

#[test]
#[ignore = "requires Zyn VST2 plugins under /usr/lib/vst"]
fn probes_real_zyn_plugins() {
    probe("/usr/lib/vst/ZynChorus.so");
    probe("/usr/lib/vst/ZynAddSubFX.so");
}
