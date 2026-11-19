//! Real-time master plugin chain used by the application.
//!
//! Plugins are loaded on the control thread and then moved once into the audio
//! callback. The chain is not shared and the callback is the only user, so the
//! `Send` implementation below documents a one-way ownership transfer rather
//! than concurrent access.

use std::path::Path;

use klyntone_audio::MasterProcessor;
use klyntone_core::{EffectSlot, PluginFormat};
use klyntone_plugin_lv2::Lv2Plugin;
use klyntone_plugin_vst2::Vst2Plugin;
use vst3_host::Vst3Host;
use vst3_host::audio::AudioBuffers;
use vst3_host::plugin::ProcessMode;

const BLOCK_SIZE: usize = 1024;

pub struct MasterPluginChain {
    effects: Vec<MasterEffect>,
    latency: usize,
}

// Safety: the chain is created on the UI/control thread and moved into the
// output callback before the stream starts. After that it is only accessed by
// the audio thread. No references cross threads while the plugins are alive.
unsafe impl Send for MasterPluginChain {}

impl MasterPluginChain {
    pub fn new(effects: &[EffectSlot], sample_rate: u32) -> Result<Self, String> {
        let mut chain = Self {
            effects: Vec::new(),
            latency: 0,
        };
        for slot in effects.iter().filter(|slot| !slot.bypassed) {
            let effect = match slot.format {
                PluginFormat::Vst3 => MasterEffect::Vst3(Box::new(Vst3Effect::new(
                    &slot.path,
                    sample_rate,
                    BLOCK_SIZE,
                )?)),
                PluginFormat::Vst2 => MasterEffect::Vst2(Box::new(Vst2Effect::new(
                    &slot.path,
                    sample_rate,
                    BLOCK_SIZE,
                )?)),
                PluginFormat::Lv2 => MasterEffect::Lv2(Box::new(Lv2Effect::new(
                    &slot.path,
                    sample_rate,
                    BLOCK_SIZE,
                )?)),
                other => {
                    return Err(format!(
                        "formato {:?} no soportado en el master en tiempo real",
                        other
                    ));
                }
            };
            chain.latency += effect.latency_samples();
            tracing::info!(
                plugin = %slot.name,
                format = ?slot.format,
                "master plugin loaded"
            );
            chain.effects.push(effect);
        }
        Ok(chain)
    }
}

impl MasterProcessor for MasterPluginChain {
    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        for effect in &mut self.effects {
            effect.process(buffer, frames)?;
        }
        Ok(())
    }

    fn latency_samples(&self) -> usize {
        self.latency
    }

    fn name(&self) -> &str {
        "Master FX"
    }
}

enum MasterEffect {
    Vst3(Box<Vst3Effect>),
    Vst2(Box<Vst2Effect>),
    Lv2(Box<Lv2Effect>),
}

impl MasterEffect {
    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        match self {
            Self::Vst3(effect) => effect.process(buffer, frames),
            Self::Vst2(effect) => effect.process(buffer, frames),
            Self::Lv2(effect) => effect.process(buffer, frames),
        }
    }

    fn latency_samples(&self) -> usize {
        match self {
            Self::Vst3(effect) => effect.latency,
            Self::Vst2(effect) => effect.latency,
            Self::Lv2(effect) => effect.plugin.latency_samples(),
        }
    }
}

struct Vst3Effect {
    _host: Vst3Host,
    plugin: vst3_host::Plugin,
    buffers: AudioBuffers,
    inputs: usize,
    outputs: usize,
    latency: usize,
}

impl Vst3Effect {
    fn new(path: &Path, sample_rate: u32, block_size: usize) -> Result<Self, String> {
        let mut host = Vst3Host::builder()
            .sample_rate(sample_rate as f64)
            .block_size(block_size)
            .input_channels(2)
            .output_channels(2)
            .build()
            .map_err(|error| format!("VST3 host: {error}"))?;
        let mut plugin = host
            .load_plugin(path)
            .map_err(|error| format!("VST3 load {}: {error}", path.display()))?;
        if plugin.info().audio_inputs == 0 {
            return Err(format!(
                "{} es un instrumento, no un efecto",
                path.display()
            ));
        }
        let (inputs, outputs) = plugin
            .audio_bus_layout()
            .ok()
            .and_then(|layout| {
                Some((
                    layout.inputs.first()?.channel_count.clamp(1, 2),
                    layout.outputs.first()?.channel_count.clamp(1, 2),
                ))
            })
            .unwrap_or((2, 2));
        plugin
            .set_process_mode(ProcessMode::Realtime)
            .map_err(|error| format!("VST3 process mode: {error}"))?;
        plugin
            .start_processing()
            .map_err(|error| format!("VST3 start: {error}"))?;
        let latency = plugin.latency_samples() as usize;
        let buffers = AudioBuffers::new(inputs, outputs, block_size, sample_rate as f64);
        Ok(Self {
            _host: host,
            plugin,
            buffers,
            inputs,
            outputs,
            latency,
        })
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let frames = frames.min(self.buffers.block_size);
        if frames == 0 {
            return Ok(());
        }
        for index in 0..self.buffers.block_size {
            let left = if index < frames {
                buffer[index * 2]
            } else {
                0.0
            };
            let right = if index < frames {
                buffer[index * 2 + 1]
            } else {
                0.0
            };
            if self.inputs == 1 {
                self.buffers.inputs[0][index] = (left + right) * 0.5;
            } else {
                self.buffers.inputs[0][index] = left;
                self.buffers.inputs[1][index] = right;
            }
        }
        for output in &mut self.buffers.outputs {
            output.fill(0.0);
        }
        self.plugin
            .process_audio(&mut self.buffers)
            .map_err(|error| format!("VST3 process: {error}"))?;
        for index in 0..frames {
            let left = self.buffers.outputs[0][index];
            let right = if self.outputs > 1 {
                self.buffers.outputs[1][index]
            } else {
                left
            };
            buffer[index * 2] = left;
            buffer[index * 2 + 1] = right;
        }
        Ok(())
    }
}

impl Drop for Vst3Effect {
    fn drop(&mut self) {
        let _ = self.plugin.stop_processing();
    }
}

struct Vst2Effect {
    plugin: Vst2Plugin,
    inputs: usize,
    outputs: usize,
    input_l: Vec<f32>,
    input_r: Vec<f32>,
    output_l: Vec<f32>,
    output_r: Vec<f32>,
    latency: usize,
}

impl Vst2Effect {
    fn new(path: &Path, sample_rate: u32, block_size: usize) -> Result<Self, String> {
        let mut plugin = Vst2Plugin::load(path)
            .map_err(|error| format!("VST2 load {}: {error}", path.display()))?;
        let info = plugin.info().clone();
        if info.num_inputs <= 0 {
            return Err(format!(
                "{} es un instrumento, no un efecto",
                path.display()
            ));
        }
        plugin
            .set_sample_rate(sample_rate as f32)
            .map_err(|error| format!("VST2 sample rate: {error}"))?;
        plugin
            .set_block_size(block_size as i32)
            .map_err(|error| format!("VST2 block size: {error}"))?;
        plugin
            .resume()
            .map_err(|error| format!("VST2 resume: {error}"))?;
        Ok(Self {
            plugin,
            inputs: info.num_inputs.clamp(1, 2) as usize,
            outputs: info.num_outputs.clamp(1, 2) as usize,
            input_l: vec![0.0; block_size],
            input_r: vec![0.0; block_size],
            output_l: vec![0.0; block_size],
            output_r: vec![0.0; block_size],
            latency: info.initial_delay.max(0) as usize,
        })
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let frames = frames.min(self.input_l.len());
        if frames == 0 {
            return Ok(());
        }
        for index in 0..frames {
            self.input_l[index] = buffer[index * 2];
            self.input_r[index] = buffer[index * 2 + 1];
        }
        if self.outputs >= 2 {
            let mut outputs: [&mut [f32]; 2] =
                [&mut self.output_l[..frames], &mut self.output_r[..frames]];
            if self.inputs >= 2 {
                let inputs: [&[f32]; 2] = [&self.input_l[..frames], &self.input_r[..frames]];
                self.plugin
                    .process_replacing(&inputs, &mut outputs, frames)
                    .map_err(|error| format!("VST2 process: {error}"))?;
            } else {
                let mono: Vec<f32> = self.input_l[..frames]
                    .iter()
                    .zip(self.input_r[..frames].iter())
                    .map(|(l, r)| (l + r) * 0.5)
                    .collect();
                let inputs: [&[f32]; 1] = [&mono];
                self.plugin
                    .process_replacing(&inputs, &mut outputs, frames)
                    .map_err(|error| format!("VST2 process: {error}"))?;
            }
        } else {
            if self.inputs >= 2 {
                let inputs: [&[f32]; 2] = [&self.input_l[..frames], &self.input_r[..frames]];
                let mut outputs: [&mut [f32]; 1] = [&mut self.output_l[..frames]];
                self.plugin
                    .process_replacing(&inputs, &mut outputs, frames)
                    .map_err(|error| format!("VST2 process: {error}"))?;
            } else {
                let mono: Vec<f32> = self.input_l[..frames]
                    .iter()
                    .zip(self.input_r[..frames].iter())
                    .map(|(l, r)| (l + r) * 0.5)
                    .collect();
                let inputs: [&[f32]; 1] = [&mono];
                let mut outputs: [&mut [f32]; 1] = [&mut self.output_l[..frames]];
                self.plugin
                    .process_replacing(&inputs, &mut outputs, frames)
                    .map_err(|error| format!("VST2 process: {error}"))?;
            }
            self.output_r[..frames].copy_from_slice(&self.output_l[..frames]);
        }
        for index in 0..frames {
            buffer[index * 2] = self.output_l[index];
            buffer[index * 2 + 1] = self.output_r[index];
        }
        Ok(())
    }
}

impl Drop for Vst2Effect {
    fn drop(&mut self) {
        let _ = self.plugin.suspend();
        let _ = self.plugin.close();
    }
}

struct Lv2Effect {
    plugin: Lv2Plugin,
}

impl Lv2Effect {
    fn new(path: &Path, sample_rate: u32, block_size: usize) -> Result<Self, String> {
        let plugin = Lv2Plugin::load(path, sample_rate as f64, block_size)?;
        if plugin.controls().is_empty() {
            tracing::debug!(plugin = plugin.name(), "LV2 effect without controls");
        }
        Ok(Self { plugin })
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        self.plugin.process(buffer, frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klyntone_audio::MasterProcessor;
    use klyntone_core::PluginSlotId;

    #[test]
    fn lv2_master_effect_processes_when_available() {
        let path = Path::new("/usr/lib/lv2/ZynChorus.lv2");
        if !path.is_dir() {
            return;
        }
        let slot = EffectSlot {
            id: PluginSlotId::new(),
            name: "ZynChorus".to_string(),
            format: PluginFormat::Lv2,
            path: path.to_path_buf(),
            bypassed: false,
            state_path: None,
        };
        let mut chain = MasterPluginChain::new(&[slot], 48_000).expect("load LV2 master");
        let mut buffer = vec![0.0f32; 512];
        buffer[0] = 0.1;
        buffer[1] = 0.1;
        chain.process(&mut buffer, 256).expect("process LV2 master");
        assert!(buffer.iter().all(|sample| sample.is_finite()));
    }
}
