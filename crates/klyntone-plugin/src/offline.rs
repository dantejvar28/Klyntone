//! Offline rendering through hosted plugins.
//!
//! This is the first hosting integration used by the application: an effect is
//! loaded on a worker thread, a clip is rendered through it, and the result is
//! written as a new asset version. Real-time inserts will reuse the same
//! format-specific wrappers later.

use std::path::Path;

use klyntone_core::PluginFormat;
use klyntone_plugin_vst2::{MidiEvent, Vst2Plugin};
use vst3_host::Vst3Host;
use vst3_host::audio::AudioBuffers;
use vst3_host::plugin::ProcessMode;

#[derive(Debug, thiserror::Error)]
pub enum OfflineRenderError {
    #[error("formato no soportado para render offline: {0:?}")]
    UnsupportedFormat(PluginFormat),
    #[error("el plugin es un instrumento; el render de instrumentos llega en F5")]
    Instrument,
    #[error("el plugin no tiene entrada de audio")]
    NoAudioInput,
    #[error("el plugin no es un instrumento VSTi")]
    NotInstrument,
    #[error("audio inválido: {0}")]
    InvalidAudio(String),
    #[error("error VST3: {0}")]
    Vst3(String),
    #[error("error VST2: {0}")]
    Vst2(String),
}

#[derive(Debug, Clone, Copy)]
pub struct OfflineRenderOptions {
    pub sample_rate: u32,
    pub channels: u16,
    pub block_size: usize,
}

impl Default for OfflineRenderOptions {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            channels: 2,
            block_size: 512,
        }
    }
}

/// Renders interleaved `input` through an effect plugin and returns interleaved
/// audio at the same rate and channel count.
///
/// Latency reported by the plugin is compensated by discarding the leading
/// samples. The result is trimmed to the input length; effect tails are not
/// captured.
pub fn render_plugin_offline(
    path: &Path,
    format: PluginFormat,
    input: &[f32],
    options: OfflineRenderOptions,
) -> Result<Vec<f32>, OfflineRenderError> {
    let channels = options.channels.clamp(1, 2) as usize;
    if input.is_empty() || !input.len().is_multiple_of(channels) {
        return Err(OfflineRenderError::InvalidAudio(
            "la longitud no coincide con los canales".to_string(),
        ));
    }
    let frames = input.len() / channels;
    if frames == 0 {
        return Err(OfflineRenderError::InvalidAudio("clips vacío".to_string()));
    }
    match format {
        PluginFormat::Vst3 => render_vst3(path, input, frames, channels, options),
        PluginFormat::Vst2 => render_vst2(path, input, frames, channels, options),
        other => Err(OfflineRenderError::UnsupportedFormat(other)),
    }
}

/// One note for offline VSTi rendering, in seconds relative to the clip start.
#[derive(Debug, Clone, Copy)]
pub struct MidiNoteSpec {
    pub pitch: u8,
    pub velocity: u8,
    pub start_seconds: f64,
    pub duration_seconds: f64,
}

/// Renders a VST2 instrument from MIDI notes to interleaved stereo f32 audio.
///
/// The result includes `tail_seconds` after the last note. Effects and VST3
/// instruments are not supported by this first F5 path.
pub fn render_vst2_instrument_offline(
    path: &Path,
    notes: &[MidiNoteSpec],
    sample_rate: u32,
    tail_seconds: f64,
    program: Option<u8>,
) -> Result<Vec<f32>, OfflineRenderError> {
    if notes.is_empty() {
        return Err(OfflineRenderError::InvalidAudio(
            "no hay notas MIDI".to_string(),
        ));
    }
    let sample_rate = sample_rate.max(1);
    let mut plugin =
        Vst2Plugin::load(path).map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
    let info = plugin.info().clone();
    if !info.is_instrument && info.num_inputs > 0 {
        return Err(OfflineRenderError::NotInstrument);
    }
    plugin
        .set_sample_rate(sample_rate as f32)
        .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
    plugin
        .set_block_size(512)
        .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
    plugin
        .resume()
        .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;

    let end_seconds = notes
        .iter()
        .map(|note| note.start_seconds.max(0.0) + note.duration_seconds.max(0.01))
        .fold(0.0f64, f64::max);
    let total_seconds = (end_seconds + tail_seconds.max(0.0)).max(0.25);
    let frames = (total_seconds * sample_rate as f64).round() as usize;
    let block_size = 512usize;
    let mut out_left = Vec::with_capacity(frames);
    let mut out_right = Vec::with_capacity(frames);

    let note_frames: Vec<(usize, usize, u8, u8)> = notes
        .iter()
        .map(|note| {
            let start = (note.start_seconds.max(0.0) * sample_rate as f64).round() as usize;
            let end = ((note.start_seconds.max(0.0) + note.duration_seconds.max(0.01))
                * sample_rate as f64)
                .round() as usize;
            (
                start.min(frames),
                end.min(frames),
                note.pitch.min(127),
                note.velocity.clamp(1, 127),
            )
        })
        .collect();

    let mut block_start = 0usize;
    while block_start < frames {
        let block_frames = (frames - block_start).min(block_size);
        let mut events = Vec::new();
        if block_start == 0
            && let Some(program) = program
        {
            events.push(MidiEvent::new(0, 0xB0, 0, 0));
            events.push(MidiEvent::new(0, 0xB0, 32, 0));
            events.push(MidiEvent::new(0, 0xC0, program.min(127), 0));
        }
        for &(start, end, pitch, velocity) in &note_frames {
            if start >= block_start && start < block_start + block_frames {
                events.push(MidiEvent::new(
                    (start - block_start) as i32,
                    0x90,
                    pitch,
                    velocity,
                ));
            }
            if end >= block_start && end < block_start + block_frames {
                events.push(MidiEvent::new((end - block_start) as i32, 0x80, pitch, 0));
            }
        }
        events.sort_by_key(|event| event.delta_frames);
        plugin
            .process_midi(&events, block_frames)
            .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
        let mut out1 = vec![0.0f32; block_frames];
        let mut out2 = vec![0.0f32; block_frames];
        if info.num_outputs >= 2 {
            let mut outputs: [&mut [f32]; 2] = [&mut out1, &mut out2];
            plugin
                .process_replacing(&[], &mut outputs, block_frames)
                .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
        } else {
            let mut outputs: [&mut [f32]; 1] = [&mut out1];
            plugin
                .process_replacing(&[], &mut outputs, block_frames)
                .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
            out2.copy_from_slice(&out1);
        }
        out_left.extend_from_slice(&out1);
        out_right.extend_from_slice(&out2);
        block_start += block_frames;
    }
    let _ = plugin.suspend();
    let _ = plugin.close();

    let latency = info.initial_delay.max(0) as usize;
    let start = latency.min(out_left.len());
    let end = (start + frames).min(out_left.len());
    let mut final_left = out_left[start..end].to_vec();
    let mut final_right = out_right[start..end].to_vec();
    final_left.resize(frames, 0.0);
    final_right.resize(frames, 0.0);
    Ok(interleave(&final_left, &final_right, 2))
}

fn deinterleave(input: &[f32], frames: usize, channels: usize) -> (Vec<f32>, Vec<f32>) {
    let mut left = vec![0.0f32; frames];
    let mut right = vec![0.0f32; frames];
    for frame in 0..frames {
        left[frame] = input[frame * channels];
        right[frame] = if channels > 1 {
            input[frame * channels + 1]
        } else {
            left[frame]
        };
    }
    (left, right)
}

fn interleave(left: &[f32], right: &[f32], channels: usize) -> Vec<f32> {
    let mut output = Vec::with_capacity(left.len() * channels);
    for frame in 0..left.len() {
        output.push(left[frame]);
        if channels > 1 {
            output.push(right[frame]);
        }
    }
    output
}

fn render_vst3(
    path: &Path,
    input: &[f32],
    frames: usize,
    channels: usize,
    options: OfflineRenderOptions,
) -> Result<Vec<f32>, OfflineRenderError> {
    let mut host = Vst3Host::builder()
        .sample_rate(options.sample_rate as f64)
        .block_size(options.block_size)
        .input_channels(2)
        .output_channels(2)
        .build()
        .map_err(|error| OfflineRenderError::Vst3(error.to_string()))?;
    crate::pin::pin_vst3_module(path);
    let mut plugin = host
        .load_plugin(path)
        .map_err(|error| OfflineRenderError::Vst3(error.to_string()))?;
    if plugin.info().audio_inputs == 0 {
        return Err(OfflineRenderError::NoAudioInput);
    }
    let latency = plugin.latency_samples() as usize;
    plugin
        .set_process_mode(ProcessMode::Offline)
        .map_err(|error| OfflineRenderError::Vst3(error.to_string()))?;
    plugin
        .start_processing()
        .map_err(|error| OfflineRenderError::Vst3(error.to_string()))?;

    let (left, right) = deinterleave(input, frames, channels);
    let total = frames + latency;
    let block_size = options.block_size.max(1);
    let padded = total.div_ceil(block_size) * block_size;
    let mut out_left = Vec::with_capacity(padded);
    let mut out_right = Vec::with_capacity(padded);
    let mut buffers = AudioBuffers::new(2, 2, block_size, options.sample_rate as f64);

    let mut block_start = 0;
    while block_start < padded {
        let frames_in_block = (padded - block_start).min(block_size);
        for index in 0..block_size {
            let source = block_start + index;
            let l = if source < frames { left[source] } else { 0.0 };
            let r = if source < frames { right[source] } else { 0.0 };
            buffers.inputs[0][index] = l;
            buffers.inputs[1][index] = r;
        }
        buffers.outputs[0].fill(0.0);
        buffers.outputs[1].fill(0.0);
        plugin
            .process_audio(&mut buffers)
            .map_err(|error| OfflineRenderError::Vst3(error.to_string()))?;
        out_left.extend_from_slice(&buffers.outputs[0][..frames_in_block]);
        out_right.extend_from_slice(&buffers.outputs[1][..frames_in_block]);
        block_start += frames_in_block;
    }
    let _ = plugin.stop_processing();

    let start = latency.min(out_left.len());
    let end = (start + frames).min(out_left.len());
    let mut final_left = out_left[start..end].to_vec();
    let mut final_right = out_right[start..end].to_vec();
    final_left.resize(frames, 0.0);
    final_right.resize(frames, 0.0);
    Ok(interleave(&final_left, &final_right, channels))
}

fn render_vst2(
    path: &Path,
    input: &[f32],
    frames: usize,
    channels: usize,
    options: OfflineRenderOptions,
) -> Result<Vec<f32>, OfflineRenderError> {
    let mut plugin =
        Vst2Plugin::load(path).map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
    let info = plugin.info().clone();
    if info.num_inputs <= 0 {
        return Err(OfflineRenderError::NoAudioInput);
    }
    plugin
        .set_sample_rate(options.sample_rate as f32)
        .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
    plugin
        .set_block_size(options.block_size as i32)
        .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
    plugin
        .resume()
        .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;

    let latency = info.initial_delay.max(0) as usize;
    let (left, right) = deinterleave(input, frames, channels);
    let total = frames + latency;
    let block_size = options.block_size.max(1);
    let padded = total.div_ceil(block_size) * block_size;
    let mut out_left = Vec::with_capacity(padded);
    let mut out_right = Vec::with_capacity(padded);

    let mut block_start = 0;
    while block_start < padded {
        let frames_in_block = (padded - block_start).min(block_size);
        let mut in_l = vec![0.0f32; frames_in_block];
        let mut in_r = vec![0.0f32; frames_in_block];
        for index in 0..frames_in_block {
            let source = block_start + index;
            if source < frames {
                in_l[index] = left[source];
                in_r[index] = right[source];
            }
        }
        let mono: Vec<f32> = in_l
            .iter()
            .zip(in_r.iter())
            .map(|(l, r)| (l + r) * 0.5)
            .collect();
        let mut out1 = vec![0.0f32; frames_in_block];
        let mut out2 = vec![0.0f32; frames_in_block];
        if info.num_inputs >= 2 {
            if info.num_outputs >= 2 {
                let inputs: [&[f32]; 2] = [&in_l, &in_r];
                let mut outputs: [&mut [f32]; 2] = [&mut out1, &mut out2];
                plugin
                    .process_replacing(&inputs, &mut outputs, frames_in_block)
                    .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
            } else {
                let inputs: [&[f32]; 2] = [&in_l, &in_r];
                let mut outputs: [&mut [f32]; 1] = [&mut out1];
                plugin
                    .process_replacing(&inputs, &mut outputs, frames_in_block)
                    .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
                out2.copy_from_slice(&out1);
            }
        } else if info.num_outputs >= 2 {
            let inputs: [&[f32]; 1] = [&mono];
            let mut outputs: [&mut [f32]; 2] = [&mut out1, &mut out2];
            plugin
                .process_replacing(&inputs, &mut outputs, frames_in_block)
                .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
        } else {
            let inputs: [&[f32]; 1] = [&mono];
            let mut outputs: [&mut [f32]; 1] = [&mut out1];
            plugin
                .process_replacing(&inputs, &mut outputs, frames_in_block)
                .map_err(|error| OfflineRenderError::Vst2(error.to_string()))?;
            out2.copy_from_slice(&out1);
        }
        out_left.extend_from_slice(&out1);
        out_right.extend_from_slice(&out2);
        block_start += frames_in_block;
    }
    let _ = plugin.suspend();
    let _ = plugin.close();

    let start = latency.min(out_left.len());
    let end = (start + frames).min(out_left.len());
    let mut final_left = out_left[start..end].to_vec();
    let mut final_right = out_right[start..end].to_vec();
    final_left.resize(frames, 0.0);
    final_right.resize(frames, 0.0);
    Ok(interleave(&final_left, &final_right, channels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn deinterleave_and_interleave_roundtrip() {
        let stereo = vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
        let (left, right) = deinterleave(&stereo, 3, 2);
        assert_eq!(left, vec![0.1, 0.3, 0.5]);
        assert_eq!(right, vec![0.2, 0.4, 0.6]);
        assert_eq!(interleave(&left, &right, 2), stereo);
    }

    #[test]
    fn mono_deinterleave_duplicates() {
        let mono = vec![0.1, 0.2, 0.3];
        let (left, right) = deinterleave(&mono, 3, 1);
        assert_eq!(left, mono);
        assert_eq!(right, mono);
        assert_eq!(interleave(&left, &right, 1), mono);
    }

    #[test]
    fn invalid_audio_is_rejected() {
        let error = render_plugin_offline(
            Path::new("/does/not/exist.vst3"),
            PluginFormat::Vst3,
            &[0.0; 5],
            OfflineRenderOptions {
                channels: 2,
                ..Default::default()
            },
        );
        assert!(matches!(error, Err(OfflineRenderError::InvalidAudio(_))));
    }

    #[test]
    #[ignore = "loads yabridge/SPAN; run manually on a machine with the plugin installed"]
    fn renders_vst3_span_passthrough() {
        let frames = 4800;
        let input: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let sample = 0.25 * (TAU * 440.0 * i as f32 / 48_000.0).sin();
                [sample, sample]
            })
            .collect();
        let output = render_plugin_offline(
            Path::new("/home/daniel/.vst3/yabridge/SPAN.vst3"),
            PluginFormat::Vst3,
            &input,
            OfflineRenderOptions::default(),
        )
        .expect("render SPAN");
        assert_eq!(output.len(), input.len());
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert!(output.iter().any(|sample| sample.abs() > 0.01));
    }

    #[test]
    #[ignore = "loads ZynAddSubFX; run manually on a machine with Zyn installed"]
    fn renders_vst2_zynaddsubfx_note() {
        let output = render_vst2_instrument_offline(
            Path::new("/usr/lib/vst/ZynAddSubFX.so"),
            &[MidiNoteSpec {
                pitch: 60,
                velocity: 100,
                start_seconds: 0.0,
                duration_seconds: 1.0,
            }],
            48_000,
            0.5,
            None,
        )
        .expect("render ZynAddSubFX");
        assert!(!output.is_empty());
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert!(
            output.iter().any(|sample| sample.abs() > 0.001),
            "instrument produced silence"
        );
    }

    #[test]
    #[ignore = "loads a native VST2 plugin; run manually on a machine with Zyn installed"]
    fn renders_vst2_zyn_chorus() {
        let frames = 4800;
        let input: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let sample = 0.25 * (TAU * 440.0 * i as f32 / 48_000.0).sin();
                [sample, sample]
            })
            .collect();
        let output = render_plugin_offline(
            Path::new("/usr/lib/vst/ZynChorus.so"),
            PluginFormat::Vst2,
            &input,
            OfflineRenderOptions::default(),
        )
        .expect("render ZynChorus");
        assert_eq!(output.len(), input.len());
        assert!(output.iter().all(|sample| sample.is_finite()));
    }
}
