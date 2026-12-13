//! Real-time plugin chain used by the application.
//!
//! Plugins are loaded on the control thread and then moved once into the audio
//! callback.  The chain is not shared and the callback is the only user, so the
//! `Send` implementation below documents a one-way ownership transfer rather
//! than concurrent access.  External plugin instances themselves are shared
//! with the UI through [`crate::plugin_instances`] so their native editors can
//! talk to the running plugin.

use arrayvec::ArrayVec;
#[cfg(test)]
use std::path::Path;

use crate::plugin_instances::{
    PluginInstances, SharedLv2, SharedPlugin, SharedVst2, SharedVst3, load_for_slot,
    process_vst3_frames, vst3_buffers,
};
use crate::processor::MasterProcessor;
use klyntone_core::{EffectSlot, PluginFormat};

/// Block size used by [`MasterPluginChain::new`] in tests.
#[cfg(test)]
const TEST_BLOCK_SIZE: usize = 1024;

pub struct MasterPluginChain {
    effects: Vec<MasterEffect>,
    latency: usize,
    block_size: usize,
}

// Safety: the chain is created on the UI/control thread and moved into the
// output callback before the stream starts. After that it is only accessed by
// the audio thread. No references cross threads while the plugins are alive.
unsafe impl Send for MasterPluginChain {}

impl MasterPluginChain {
    #[cfg(test)]
    pub fn new(effects: &[EffectSlot], sample_rate: u32) -> Result<Self, String> {
        Self::new_with_instances(effects, sample_rate, TEST_BLOCK_SIZE, None)
    }

    /// Applies an automation value to the external plugin in this chain.
    ///
    /// Project inserts build one `MasterPluginChain` per slot, so this normally
    /// reaches a single effect. Master chains with several plugins are covered
    /// by applying the same parameter id where supported.
    pub fn set_parameter(&mut self, param: u32, value: f32) {
        for effect in &mut self.effects {
            effect.set_parameter(param, value);
        }
    }

    /// Builds a chain whose plugins are opened with `block_size`.
    ///
    /// The block size must match the largest block the caller will pass to
    /// [`MasterProcessor::process`]; plugins are configured once, here.
    pub fn new_with_instances(
        effects: &[EffectSlot],
        sample_rate: u32,
        block_size: usize,
        instances: Option<&PluginInstances>,
    ) -> Result<Self, String> {
        let block_size = block_size.max(1);
        let mut chain = Self {
            effects: Vec::new(),
            latency: 0,
            block_size,
        };
        for slot in effects.iter().filter(|slot| !slot.bypassed) {
            let effect = match slot.format {
                PluginFormat::Vst3 => {
                    let shared = match load_for_slot(
                        slot.id,
                        slot.format,
                        &slot.path,
                        &slot.params,
                        sample_rate,
                        block_size,
                        instances,
                    )? {
                        SharedPlugin::Vst3(plugin) => plugin,
                        _ => unreachable!(),
                    };
                    MasterEffect::Vst3(Box::new(Vst3Effect::new(shared, sample_rate, block_size)?))
                }
                PluginFormat::Vst2 => {
                    let shared = match load_for_slot(
                        slot.id,
                        slot.format,
                        &slot.path,
                        &slot.params,
                        sample_rate,
                        block_size,
                        instances,
                    )? {
                        SharedPlugin::Vst2(plugin) => plugin,
                        _ => unreachable!(),
                    };
                    MasterEffect::Vst2(Box::new(Vst2Effect::new(shared, block_size)))
                }
                PluginFormat::Lv2 => {
                    let shared = match load_for_slot(
                        slot.id,
                        slot.format,
                        &slot.path,
                        &slot.params,
                        sample_rate,
                        block_size,
                        instances,
                    )? {
                        SharedPlugin::Lv2(plugin) => plugin,
                        _ => unreachable!(),
                    };
                    MasterEffect::Lv2(Box::new(Lv2Effect { shared }))
                }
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
                "plugin loaded"
            );
            chain.effects.push(effect);
        }
        Ok(chain)
    }
}

impl MasterProcessor for MasterPluginChain {
    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let frames = frames.min(self.block_size);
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
            Self::Lv2(effect) => effect.shared.lock().latency_samples(),
        }
    }

    fn set_parameter(&mut self, param: u32, value: f32) {
        match self {
            Self::Vst3(effect) => {
                if let Err(error) = effect.shared.set_parameter(param, value) {
                    tracing::debug!(%error, "VST3 automation parameter failed");
                }
            }
            Self::Vst2(effect) => effect.shared.set_parameter(param, value),
            Self::Lv2(effect) => effect.shared.lock().set_control(param as usize, value),
        }
    }
}

struct Vst3Effect {
    shared: std::sync::Arc<SharedVst3>,
    buffers: vst3_host::audio::AudioBuffers,
    latency: usize,
}

impl Vst3Effect {
    fn new(
        shared: std::sync::Arc<SharedVst3>,
        sample_rate: u32,
        block_size: usize,
    ) -> Result<Self, String> {
        if shared.inputs == 0 {
            return Err("el plugin VST3 es un instrumento, no un efecto".to_string());
        }
        let latency = shared.latency;
        let buffers = vst3_buffers(&shared, block_size.max(1), sample_rate);
        Ok(Self {
            shared,
            buffers,
            latency,
        })
    }

    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let frames = frames.min(self.buffers.block_size);
        if frames == 0 {
            return Ok(());
        }
        for index in 0..frames {
            let left = buffer[index * 2];
            let right = buffer[index * 2 + 1];
            if self.shared.inputs == 1 {
                self.buffers.inputs[0][index] = (left + right) * 0.5;
            } else {
                self.buffers.inputs[0][index] = left;
                self.buffers.inputs[1][index] = right;
            }
        }
        for output in &mut self.buffers.outputs {
            output.fill(0.0);
        }
        let mut plugin = self.shared.lock();
        process_vst3_frames(&mut plugin, &mut self.buffers, frames)?;
        drop(plugin);
        for index in 0..frames {
            let left = self.buffers.outputs[0][index];
            let right = if self.shared.outputs > 1 {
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
        let _ = self.shared.lock().stop_processing();
    }
}

struct Vst2Effect {
    shared: std::sync::Arc<SharedVst2>,
    input_l: Vec<f32>,
    input_r: Vec<f32>,
    output_l: Vec<f32>,
    output_r: Vec<f32>,
    extra_outputs: Vec<Vec<f32>>,
    latency: usize,
}

impl Vst2Effect {
    fn new(shared: std::sync::Arc<SharedVst2>, block_size: usize) -> Self {
        let block_size = block_size.max(1);
        let latency = shared.latency;
        let extra_outputs = (2..shared.outputs).map(|_| vec![0.0; block_size]).collect();
        Self {
            shared,
            input_l: vec![0.0; block_size],
            input_r: vec![0.0; block_size],
            output_l: vec![0.0; block_size],
            output_r: vec![0.0; block_size],
            extra_outputs,
            latency,
        }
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
        let inputs = self.shared.inputs;
        let outputs = self.shared.outputs;
        self.output_l[..frames].fill(0.0);
        self.output_r[..frames].fill(0.0);
        for output in &mut self.extra_outputs {
            output[..frames].fill(0.0);
        }
        let Some(mut plugin) = self.shared.try_lock() else {
            buffer.fill(0.0);
            return Ok(());
        };
        let mut output_slices: ArrayVec<&mut [f32], 64> = ArrayVec::new();
        output_slices.push(&mut self.output_l[..frames]);
        if outputs > 1 {
            output_slices.push(&mut self.output_r[..frames]);
        }
        for output in &mut self.extra_outputs {
            output_slices.push(&mut output[..frames]);
        }
        if inputs >= 2 {
            let input: [&[f32]; 2] = [&self.input_l[..frames], &self.input_r[..frames]];
            plugin
                .process_replacing(&input, output_slices.as_mut(), frames)
                .map_err(|error| format!("VST2 process: {error}"))?;
        } else {
            for index in 0..frames {
                self.input_l[index] = (self.input_l[index] + self.input_r[index]) * 0.5;
            }
            let input: [&[f32]; 1] = [&self.input_l[..frames]];
            plugin
                .process_replacing(&input, output_slices.as_mut(), frames)
                .map_err(|error| format!("VST2 process: {error}"))?;
        }
        drop(output_slices);
        if outputs == 1 {
            self.output_r[..frames].copy_from_slice(&self.output_l[..frames]);
        }
        drop(plugin);
        for index in 0..frames {
            buffer[index * 2] = self.output_l[index];
            buffer[index * 2 + 1] = self.output_r[index];
        }
        Ok(())
    }
}

impl Drop for Vst2Effect {
    fn drop(&mut self) {
        let mut plugin = self.shared.lock();
        let _ = plugin.suspend();
        let _ = plugin.close();
    }
}

struct Lv2Effect {
    shared: std::sync::Arc<SharedLv2>,
}

impl Lv2Effect {
    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        self.shared.lock().process(buffer, frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::processor::MasterProcessor;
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
            builtin: None,
            params: std::collections::BTreeMap::new(),
        };
        let mut chain = MasterPluginChain::new(&[slot], 48_000).expect("load LV2 master");
        let mut buffer = vec![0.0f32; 512];
        buffer[0] = 0.1;
        buffer[1] = 0.1;
        chain.process(&mut buffer, 256).expect("process LV2 master");
        assert!(buffer.iter().all(|sample| sample.is_finite()));
    }
}
