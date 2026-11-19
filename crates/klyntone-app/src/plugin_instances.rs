//! Shared plugin instances used by both the audio processor and native editors.
//!
//! The audio callback and the UI never load a plugin twice: the processor holds
//! an `Arc` to the same instance the editor window talks to.  Access is
//! serialised by a mutex, so the editor cannot mutate plugin state while a
//! block is being rendered.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use klyntone_core::{PluginFormat, PluginSlotId};
use klyntone_plugin_lv2::Lv2Plugin;
use klyntone_plugin_vst2::Vst2Plugin;
use vst3_host::Vst3Host;
use vst3_host::audio::AudioBuffers;
use vst3_host::plugin::ProcessMode;

/// A VST2 instance shared between playback and its native editor.
///
/// [`Vst2Plugin`] is deliberately `!Send` because VST2 plugins are not
/// thread-safe.  We serialise every call through `plugin`, and only ever have
/// one thread inside the plugin at a time.  The same locking rule is what the
/// VST2 SDK expects for an editor on the UI thread and processing on the audio
/// thread.
pub struct SharedVst2 {
    pub plugin: Arc<Mutex<Vst2Plugin>>,
    pub inputs: usize,
    pub outputs: usize,
    pub latency: usize,
    pub has_editor: bool,
}

// Safety: all plugin access goes through `plugin`; see the type docs.
unsafe impl Send for SharedVst2 {}
unsafe impl Sync for SharedVst2 {}

/// A VST3 instance shared between playback and its native editor.
///
/// The `Vst3Host` stays alive for as long as the plugin (including its helper
/// process under `process-isolation`).
pub struct SharedVst3 {
    pub _host: Vst3Host,
    pub plugin: Arc<Mutex<vst3_host::Plugin>>,
    pub inputs: usize,
    pub outputs: usize,
    pub latency: usize,
}

/// An LV2 instance shared between playback and the generic parameter panel.
pub struct SharedLv2 {
    pub plugin: Arc<Mutex<Lv2Plugin>>,
}

// Safety: LV2 is not `Send` in the wrapper, but every call (audio processing
// and parameter changes) is serialised through the mutex.
unsafe impl Send for SharedLv2 {}
unsafe impl Sync for SharedLv2 {}

impl SharedLv2 {
    pub fn lock(&self) -> MutexGuard<'_, Lv2Plugin> {
        self.plugin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// One parameter exposed by an external plugin for the generic editor.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginParameterInfo {
    pub id: u32,
    pub name: String,
    pub unit: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub value: f32,
}

// Safety: the plugin is guarded by a mutex and the host is only kept alive.
unsafe impl Send for SharedVst3 {}
unsafe impl Sync for SharedVst3 {}

impl SharedVst2 {
    // The wrapper is `!Send` by design; `SharedVst2` unsafely opts in because
    // every plugin call is serialised through its mutex.
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn load(
        path: &Path,
        sample_rate: u32,
        block_size: usize,
        params: &std::collections::BTreeMap<u32, f32>,
    ) -> Result<Arc<Self>, String> {
        let mut plugin = Vst2Plugin::load(path)
            .map_err(|error| format!("VST2 load {}: {error}", path.display()))?;
        let info = plugin.info().clone();
        plugin
            .set_sample_rate(sample_rate as f32)
            .map_err(|error| format!("VST2 sample rate: {error}"))?;
        plugin
            .set_block_size(block_size as i32)
            .map_err(|error| format!("VST2 block size: {error}"))?;
        plugin
            .resume()
            .map_err(|error| format!("VST2 resume: {error}"))?;
        for (id, value) in params {
            plugin.set_parameter(*id as i32, *value);
        }
        Ok(Arc::new(Self {
            plugin: Arc::new(Mutex::new(plugin)),
            inputs: info.num_inputs.clamp(0, 2) as usize,
            outputs: info.num_outputs.clamp(1, 2) as usize,
            latency: info.initial_delay.max(0) as usize,
            has_editor: info.has_editor,
        }))
    }

    pub fn lock(&self) -> MutexGuard<'_, Vst2Plugin> {
        self.plugin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn parameters(&self) -> Vec<PluginParameterInfo> {
        let plugin = self.lock();
        (0..plugin.num_parameters())
            .map(|index| {
                let name = plugin.parameter_name(index as i32);
                PluginParameterInfo {
                    id: index as u32,
                    name: if name.is_empty() {
                        format!("Param {}", index + 1)
                    } else {
                        name
                    },
                    unit: String::new(),
                    min: 0.0,
                    max: 1.0,
                    default: 0.5,
                    value: plugin.get_parameter(index as i32),
                }
            })
            .collect()
    }

    pub fn set_parameter(&self, id: u32, value: f32) {
        self.lock().set_parameter(id as i32, value.clamp(0.0, 1.0));
    }
}

impl SharedVst3 {
    pub fn load(
        path: &Path,
        sample_rate: u32,
        block_size: usize,
        params: &std::collections::BTreeMap<u32, f32>,
    ) -> Result<Arc<Self>, String> {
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
        let (inputs, outputs) = plugin
            .audio_bus_layout()
            .ok()
            .and_then(|layout| {
                Some((
                    layout.inputs.first()?.channel_count.clamp(0, 2),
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
        for (id, value) in params {
            let _ = plugin.set_parameter(*id, *value as f64);
        }
        let latency = plugin.latency_samples() as usize;
        Ok(Arc::new(Self {
            _host: host,
            plugin: Arc::new(Mutex::new(plugin)),
            inputs,
            outputs,
            latency,
        }))
    }

    pub fn lock(&self) -> MutexGuard<'_, vst3_host::Plugin> {
        self.plugin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn parameters(&self) -> Vec<PluginParameterInfo> {
        let plugin = self.lock();
        plugin
            .get_parameters()
            .unwrap_or_default()
            .into_iter()
            .map(|param| PluginParameterInfo {
                id: param.id,
                name: param.name,
                unit: param.unit,
                min: param.min as f32,
                max: param.max as f32,
                default: param.default as f32,
                value: param.value as f32,
            })
            .collect()
    }

    pub fn set_parameter(&self, id: u32, value: f32) -> Result<(), String> {
        self.lock()
            .set_parameter(id, value as f64)
            .map_err(|error| error.to_string())
    }
}

/// Registry of loaded plugin instances, keyed by their project slot.
#[derive(Default)]
pub struct PluginInstances {
    inner: Mutex<HashMap<PluginSlotId, SharedPlugin>>,
}

#[derive(Clone)]
pub enum SharedPlugin {
    Vst2(Arc<SharedVst2>),
    Vst3(Arc<SharedVst3>),
    Lv2(Arc<SharedLv2>),
}

impl SharedPlugin {
    pub fn parameters(&self) -> Vec<PluginParameterInfo> {
        match self {
            Self::Vst2(plugin) => plugin.parameters(),
            Self::Vst3(plugin) => plugin.parameters(),
            Self::Lv2(plugin) => plugin
                .lock()
                .controls()
                .iter()
                .map(|control| PluginParameterInfo {
                    id: control.index as u32,
                    name: control.name.clone(),
                    unit: String::new(),
                    min: control.min,
                    max: control.max,
                    default: control.default,
                    value: control.value,
                })
                .collect(),
        }
    }

    pub fn set_parameter(&self, id: u32, value: f32) -> Result<(), String> {
        match self {
            Self::Vst2(plugin) => {
                plugin.set_parameter(id, value);
                Ok(())
            }
            Self::Vst3(plugin) => plugin.set_parameter(id, value),
            Self::Lv2(plugin) => {
                plugin.lock().set_control(id as usize, value);
                Ok(())
            }
        }
    }

    pub fn has_native_editor(&self) -> bool {
        match self {
            Self::Vst2(plugin) => plugin.has_editor,
            Self::Vst3(_) => true,
            Self::Lv2(_) => false,
        }
    }
}

impl PluginInstances {
    pub fn clear(&self) {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }

    pub fn insert(&self, id: PluginSlotId, plugin: SharedPlugin) {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(id, plugin);
    }

    pub fn get(&self, id: PluginSlotId) -> Option<SharedPlugin> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&id)
            .cloned()
    }
}

pub fn load_vst2(
    path: &Path,
    sample_rate: u32,
    block_size: usize,
    params: &std::collections::BTreeMap<u32, f32>,
) -> Result<Arc<SharedVst2>, String> {
    SharedVst2::load(path, sample_rate, block_size, params)
}

pub fn load_vst3(
    path: &Path,
    sample_rate: u32,
    block_size: usize,
    params: &std::collections::BTreeMap<u32, f32>,
) -> Result<Arc<SharedVst3>, String> {
    SharedVst3::load(path, sample_rate, block_size, params)
}

#[allow(clippy::arc_with_non_send_sync)]
pub fn load_lv2(
    path: &Path,
    sample_rate: u32,
    block_size: usize,
    params: &std::collections::BTreeMap<u32, f32>,
) -> Result<Arc<SharedLv2>, String> {
    let mut plugin = Lv2Plugin::load(path, sample_rate as f64, block_size)?;
    for (id, value) in params {
        plugin.set_control(*id as usize, *value);
    }
    Ok(Arc::new(SharedLv2 {
        plugin: Arc::new(Mutex::new(plugin)),
    }))
}

/// Create the audio buffers a VST3 effect needs for its bus layout.
pub fn vst3_buffers(plugin: &SharedVst3, block_size: usize, sample_rate: u32) -> AudioBuffers {
    AudioBuffers::new(
        plugin.inputs,
        plugin.outputs,
        block_size,
        sample_rate as f64,
    )
}

/// Convenience mapping from a project slot to a shared VST2/VST3 instance.
pub fn load_for_slot(
    id: PluginSlotId,
    format: PluginFormat,
    path: &Path,
    params: &std::collections::BTreeMap<u32, f32>,
    sample_rate: u32,
    block_size: usize,
    instances: Option<&PluginInstances>,
) -> Result<SharedPlugin, String> {
    let plugin = match format {
        PluginFormat::Vst2 => SharedPlugin::Vst2(load_vst2(path, sample_rate, block_size, params)?),
        PluginFormat::Vst3 => SharedPlugin::Vst3(load_vst3(path, sample_rate, block_size, params)?),
        PluginFormat::Lv2 => SharedPlugin::Lv2(load_lv2(path, sample_rate, block_size, params)?),
        other => {
            return Err(format!(
                "formato {:?} no soportado por el host de plugins compartido",
                other
            ));
        }
    };
    if let Some(instances) = instances {
        instances.insert(id, plugin.clone());
    }
    Ok(plugin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn vst2_parameters_are_exposed_and_restored() {
        let path = Path::new("/usr/lib/vst/ZynChorus.so");
        if !path.is_file() {
            return;
        }
        let params = BTreeMap::from([(0, 0.25)]);
        let plugin = load_vst2(path, 48_000, 512, &params).expect("load ZynChorus");
        let parameters = plugin.parameters();
        assert!(!parameters.is_empty());
        assert!((parameters[0].value - 0.25).abs() < 0.01);
        plugin.set_parameter(0, 0.75);
        assert!((plugin.parameters()[0].value - 0.75).abs() < 0.01);
    }

    #[test]
    fn lv2_controls_are_exposed_and_restored() {
        let path = Path::new("/usr/lib/lv2/ZynChorus.lv2");
        if !path.is_dir() {
            return;
        }
        let params = BTreeMap::from([(0, 0.3)]);
        let plugin = load_lv2(path, 48_000, 512, &params).expect("load LV2");
        let controls = plugin.lock().controls().to_vec();
        assert!(!controls.is_empty());
        assert!((controls[0].value - 0.3).abs() < 0.01);
    }
}
