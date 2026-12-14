//! Shared plugin instances used by both the audio processor and native editors.
//!
//! The audio callback and the UI never load a plugin twice: the processor holds
//! an `Arc` to the same instance the editor window talks to.  Access is
//! serialised by a mutex, so the editor cannot mutate plugin state while a
//! block is being rendered.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use klyntone_core::{PluginFormat, PluginSlotId};
use klyntone_plugin_lv2::Lv2Plugin;
use klyntone_plugin_vst2::Vst2Plugin;
use vst3_host::Vst3Host;
use vst3_host::audio::AudioBuffers;
use vst3_host::plugin::ProcessMode;

/// Upper bound for a serialised plugin state blob.
pub const MAX_PLUGIN_STATE_BYTES: usize = 64 * 1024 * 1024;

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
    /// `AEffect::numPrograms` reported at load time.
    pub num_programs: i32,
    /// Set once a project/preset state blob has been applied to this instance.
    ///
    /// The processor uses this to avoid sending an initial program change that
    /// would replace the restored instrument (ZynAddSubFX has one empty
    /// program and `0xC0 0` destroys the restored part).
    state_restored: AtomicBool,
    /// Audio blocks where `try_lock` failed and the processor had to use the
    /// previous block as a fallback.  Read by the processor for debug logging.
    audio_lock_misses: AtomicU64,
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
    /// Set once a project/preset state blob has been applied to this instance.
    state_restored: AtomicBool,
    /// Audio blocks where `try_lock` failed and the processor had to use the
    /// previous block as a fallback.  Read by the processor for debug logging.
    audio_lock_misses: AtomicU64,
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
            outputs: info.num_outputs.clamp(1, 64) as usize,
            latency: info.initial_delay.max(0) as usize,
            has_editor: info.has_editor,
            num_programs: info.num_programs,
            state_restored: AtomicBool::new(false),
            audio_lock_misses: AtomicU64::new(0),
        }))
    }

    pub fn lock(&self) -> MutexGuard<'_, Vst2Plugin> {
        self.plugin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether a state blob has already been applied to this instance.
    pub fn state_restored(&self) -> bool {
        self.state_restored.load(Ordering::Relaxed)
    }

    fn mark_state_restored(&self) {
        self.state_restored.store(true, Ordering::Relaxed);
    }

    /// Records an audio block that could not lock the plugin (the editor held
    /// it) and therefore used the fallback repeat/fade path.
    pub fn record_audio_lock_miss(&self) {
        self.audio_lock_misses.fetch_add(1, Ordering::Relaxed);
    }

    /// Total audio blocks that used the fallback because `try_lock` failed.
    pub fn audio_lock_misses(&self) -> u64 {
        self.audio_lock_misses.load(Ordering::Relaxed)
    }

    /// Non-blocking variant for the audio callback. Opening a native editor can
    /// hold this lock while Wine shows a modal dialog; blocking the callback
    /// would stall the whole engine.
    pub fn try_lock(&self) -> Option<MutexGuard<'_, Vst2Plugin>> {
        match self.plugin.try_lock() {
            Ok(guard) => Some(guard),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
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
        klyntone_plugin::pin::pin_vst3_module(path);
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
            state_restored: AtomicBool::new(false),
            audio_lock_misses: AtomicU64::new(0),
        }))
    }

    pub fn lock(&self) -> MutexGuard<'_, vst3_host::Plugin> {
        self.plugin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Non-blocking variant for the audio callback; see
    /// [`SharedVst2::try_lock`].
    pub fn try_lock(&self) -> Option<MutexGuard<'_, vst3_host::Plugin>> {
        match self.plugin.try_lock() {
            Ok(guard) => Some(guard),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }

    /// Whether a state blob has already been applied to this instance.
    pub fn state_restored(&self) -> bool {
        self.state_restored.load(Ordering::Relaxed)
    }

    fn mark_state_restored(&self) {
        self.state_restored.store(true, Ordering::Relaxed);
    }

    /// Records an audio block that could not lock the plugin (the editor held
    /// it) and therefore used the fallback repeat/fade path.
    pub fn record_audio_lock_miss(&self) {
        self.audio_lock_misses.fetch_add(1, Ordering::Relaxed);
    }

    /// Total audio blocks that used the fallback because `try_lock` failed.
    pub fn audio_lock_misses(&self) -> u64 {
        self.audio_lock_misses.load(Ordering::Relaxed)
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

/// VST2 state kind stored as the first byte of the state payload.
const VST2_STATE_BANK: u8 = 0;
const VST2_STATE_PROGRAM: u8 = 1;
const VST2_STATE_PARAMETERS: u8 = 2;

/// Prefers the bank chunk and falls back to the program chunk used by some
/// older instruments. Plugins without chunk support (for example ZynChorus)
/// get a parameter snapshot so their state can still be persisted.
fn save_vst2_state(plugin: &SharedVst2) -> Result<Vec<u8>, String> {
    let plugin = plugin.lock();
    let (kind, chunk) = match plugin.get_chunk() {
        Ok(chunk) => (VST2_STATE_BANK, chunk),
        Err(bank_error) => match plugin.get_program_chunk() {
            Ok(chunk) => (VST2_STATE_PROGRAM, chunk),
            Err(program_error) => {
                let count = plugin.num_parameters();
                if count == 0 {
                    return Err(format!(
                        "estado VST2: banco: {bank_error}; programa: {program_error}; sin parámetros"
                    ));
                }
                let count = u32::try_from(count)
                    .map_err(|_| "el plugin VST2 tiene demasiados parámetros".to_string())?;
                let mut data = Vec::with_capacity(1 + 4 + count as usize * 8);
                data.push(VST2_STATE_PARAMETERS);
                data.extend_from_slice(&count.to_le_bytes());
                for index in 0..count {
                    data.extend_from_slice(&index.to_le_bytes());
                    let value = plugin.get_parameter(index as i32);
                    data.extend_from_slice(&value.to_bits().to_le_bytes());
                }
                return Ok(data);
            }
        },
    };
    if chunk.is_empty() {
        return Err("estado VST2 vacío".to_string());
    }
    let mut data = Vec::with_capacity(chunk.len() + 1);
    data.push(kind);
    data.extend_from_slice(&chunk);
    Ok(data)
}

fn load_vst2_state(plugin: &SharedVst2, data: &[u8]) -> Result<(), String> {
    let (kind, payload) = data
        .split_first()
        .ok_or_else(|| "estado VST2 vacío".to_string())?;
    let result = {
        let mut guard = plugin.lock();
        if *kind == VST2_STATE_PARAMETERS {
            load_vst2_parameters(&mut guard, payload)
        } else if payload.is_empty() {
            Err("estado VST2 sin datos de chunk".to_string())
        } else {
            let result = match *kind {
                VST2_STATE_BANK => guard.set_chunk(payload),
                VST2_STATE_PROGRAM => guard.set_program_chunk(payload),
                other => return Err(format!("tipo de estado VST2 desconocido: {other}")),
            };
            result.map_err(|error| format!("estado VST2: {error}"))
        }
    };
    if result.is_ok() {
        plugin.mark_state_restored();
    }
    result
}

fn load_vst2_parameters(plugin: &mut Vst2Plugin, data: &[u8]) -> Result<(), String> {
    let Some((count, values)) = data.split_first_chunk::<4>() else {
        return Err("estado VST2 de parámetros truncado".to_string());
    };
    let count = u32::from_le_bytes(*count) as usize;
    let expected = count
        .checked_mul(8)
        .ok_or_else(|| "estado VST2 de parámetros fuera de rango".to_string())?;
    if values.len() != expected {
        return Err("estado VST2 de parámetros con longitud inconsistente".to_string());
    }
    for entry in values.as_chunks::<8>().0 {
        let id = u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]);
        let value = f32::from_bits(u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]));
        if !value.is_finite() {
            return Err("estado VST2 contiene un parámetro no finito".to_string());
        }
        plugin.set_parameter(id as i32, value);
    }
    Ok(())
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
                .enumerate()
                .map(|(index, control)| PluginParameterInfo {
                    // IDs are positions in the control list, matching
                    // `SharedPlugin::set_parameter` and the project params map.
                    id: index as u32,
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

    /// Flushes queued VST3 `IParameterChanges` by processing one tiny silent
    /// block, so plugins that defer parameter commits to `process()` (such as
    /// `nice-plug` when `is_processing` is active) update `parameters()` and
    /// `save_state()` immediately.
    pub fn flush_parameter_changes(&self, sample_rate: u32) {
        if let Self::Vst3(vst3) = self {
            let mut buffers = vst3_buffers(vst3, 64, sample_rate.max(1));
            let mut guard = vst3.lock();
            let _ = process_vst3_frames(&mut guard, &mut buffers, 64);
        }
    }

    pub fn has_native_editor(&self) -> bool {
        match self {
            Self::Vst2(plugin) => plugin.has_editor,
            Self::Vst3(_) => true,
            Self::Lv2(_) => false,
        }
    }

    /// Serialises the plugin's opaque state.
    ///
    /// VST2 uses a bank chunk, VST3 uses the component/controller state (project
    /// context) and LV2 uses a versioned snapshot containing all controls plus
    /// the lilv state when the plugin supports it.
    pub fn save_state(&self) -> Result<Vec<u8>, String> {
        let data = match self {
            Self::Vst2(plugin) => save_vst2_state(plugin)?,
            Self::Vst3(plugin) => plugin
                .lock()
                .save_state()
                .map_err(|error| format!("estado VST3: {error}"))?,
            Self::Lv2(plugin) => plugin.lock().save_state()?,
        };
        if data.is_empty() {
            return Err("el plugin devolvió un estado vacío".to_string());
        }
        if data.len() > MAX_PLUGIN_STATE_BYTES {
            return Err(format!(
                "el estado del plugin supera el límite de {MAX_PLUGIN_STATE_BYTES} bytes"
            ));
        }
        Ok(data)
    }

    /// Restores a blob produced by [`SharedPlugin::save_state`].
    pub fn load_state(&self, data: &[u8]) -> Result<(), String> {
        if data.is_empty() {
            return Err("el estado del plugin está vacío".to_string());
        }
        if data.len() > MAX_PLUGIN_STATE_BYTES {
            return Err(format!(
                "el estado del plugin supera el límite de {MAX_PLUGIN_STATE_BYTES} bytes"
            ));
        }
        match self {
            Self::Vst2(plugin) => load_vst2_state(plugin, data),
            Self::Vst3(plugin) => {
                plugin
                    .lock()
                    .load_state(data)
                    .map_err(|error| format!("estado VST3: {error}"))?;
                plugin.mark_state_restored();
                Ok(())
            }
            Self::Lv2(plugin) => plugin.lock().load_state(data),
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

/// Temporarily exposes only `frames` samples of every channel in an
/// [`AudioBuffers`], restoring the full block when dropped.
///
/// The VST3 host derives the `numSamples` of the process call from the channel
/// vector lengths, and the vectors keep their original capacity while trimmed,
/// so this is allocation-free.
struct Vst3FrameView<'a> {
    buffers: &'a mut AudioBuffers,
    block_size: usize,
    trimmed: bool,
}

impl<'a> Vst3FrameView<'a> {
    fn new(buffers: &'a mut AudioBuffers, frames: usize) -> Self {
        let block_size = buffers.block_size;
        let frames = frames.min(block_size);
        let trimmed = frames < block_size;
        if trimmed {
            for channel in buffers.inputs.iter_mut().chain(&mut buffers.outputs) {
                channel.truncate(frames);
            }
        }
        Self {
            buffers,
            block_size,
            trimmed,
        }
    }
}

impl Drop for Vst3FrameView<'_> {
    fn drop(&mut self) {
        if self.trimmed {
            for channel in self
                .buffers
                .inputs
                .iter_mut()
                .chain(&mut self.buffers.outputs)
            {
                channel.resize(self.block_size, 0.0);
            }
        }
    }
}

/// Processes exactly `frames` frames through a VST3 plugin.
///
/// `AudioBuffers` derives the sample count of the process call from the length
/// of its channel vectors, not from a separate field. A buffer allocated for
/// the maximum block must therefore be trimmed to the real frame count: the
/// trailing block of an offline render, or a device callback smaller than the
/// configured block. Processing the whole allocation instead makes the plugin
/// render (and advance its state over) silence the host throws away, which
/// shows up as time-skipping and clicks with stateful plugins.
pub fn process_vst3_frames(
    plugin: &mut vst3_host::Plugin,
    buffers: &mut AudioBuffers,
    frames: usize,
) -> Result<(), String> {
    if frames == 0 || buffers.block_size == 0 {
        return Ok(());
    }
    let view = Vst3FrameView::new(buffers, frames);
    plugin
        .process_audio(view.buffers)
        .map_err(|error| error.to_string())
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
    // Export preloads the instances it restored from disk/memory, so reuse the
    // registered one instead of opening a second copy that would lose the
    // restored state. The live engine clears its registry before rebuilding, so
    // it still gets fresh instances.
    if let Some(existing) = instances.and_then(|instances| instances.get(id)) {
        return Ok(existing);
    }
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
    fn vst3_frame_view_trims_and_restores_without_reallocating() {
        let mut buffers = AudioBuffers::new(2, 2, 1024, 48_000.0);
        let capacity = buffers.outputs[0].capacity();
        {
            let view = Vst3FrameView::new(&mut buffers, 512);
            // The host reads this length as the process call's numSamples.
            assert_eq!(view.buffers.outputs[0].len(), 512);
            assert_eq!(view.buffers.inputs[1].len(), 512);
        }
        assert_eq!(buffers.outputs[0].len(), 1024);
        assert_eq!(buffers.inputs[0].len(), 1024);
        assert_eq!(buffers.outputs[0].capacity(), capacity);
        {
            let view = Vst3FrameView::new(&mut buffers, 1024);
            assert_eq!(view.buffers.outputs[0].len(), 1024);
        }
        assert_eq!(buffers.outputs[1].len(), 1024);
    }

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
    fn vst2_try_lock_does_not_wait_for_editor_lock() {
        let path = Path::new("/usr/lib/vst/ZynChorus.so");
        if !path.is_file() {
            return;
        }
        let params = BTreeMap::new();
        let plugin = load_vst2(path, 48_000, 512, &params).expect("load ZynChorus");
        let guard = plugin.lock();
        assert!(plugin.try_lock().is_none());
        drop(guard);
        assert!(plugin.try_lock().is_some());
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

    #[test]
    fn vst2_state_roundtrip_restores_parameters() {
        let path = Path::new("/usr/lib/vst/ZynChorus.so");
        if !path.is_file() {
            return;
        }
        let plugin = SharedPlugin::Vst2(
            load_vst2(path, 48_000, 512, &BTreeMap::new()).expect("load ZynChorus"),
        );
        plugin.set_parameter(0, 0.8).expect("set parameter");
        let state = plugin.save_state().expect("save VST2 state");
        assert!(!state.is_empty());

        plugin.set_parameter(0, 0.1).expect("set parameter");
        plugin.load_state(&state).expect("load VST2 state");
        assert!((plugin.parameters()[0].value - 0.8).abs() < 0.01);
    }

    #[test]
    fn vst2_state_load_marks_state_restored() {
        let path = Path::new("/usr/lib/vst/ZynAddSubFX.so");
        if !path.is_file() {
            return;
        }
        let plugin = load_vst2(path, 48_000, 512, &BTreeMap::new()).expect("load Zyn");
        assert_eq!(plugin.num_programs, 1);
        assert!(!plugin.state_restored());
        let state = SharedPlugin::Vst2(plugin.clone())
            .save_state()
            .expect("save Zyn state");
        SharedPlugin::Vst2(plugin.clone())
            .load_state(&state)
            .expect("restore Zyn state");
        assert!(plugin.state_restored());
    }

    #[test]
    fn lv2_state_roundtrip_restores_controls() {
        let path = Path::new("/usr/lib/lv2/ZynChorus.lv2");
        if !path.is_dir() {
            return;
        }
        let plugin =
            SharedPlugin::Lv2(load_lv2(path, 48_000, 512, &BTreeMap::new()).expect("load LV2"));
        let control = plugin.parameters()[0].clone();
        let saved = control.min + (control.max - control.min) * 0.75;
        plugin
            .set_parameter(control.id, saved)
            .expect("set control");
        let state = plugin.save_state().expect("save LV2 state");
        assert!(!state.is_empty());

        plugin
            .set_parameter(control.id, control.min)
            .expect("set control");
        plugin.load_state(&state).expect("load LV2 state");
        let restored = plugin.parameters()[0].value;
        assert!(
            (restored - saved).abs() < 1e-3,
            "restored {restored}, expected {saved}"
        );
    }

    #[test]
    fn state_too_large_is_rejected() {
        let path = Path::new("/usr/lib/vst/ZynChorus.so");
        if !path.is_file() {
            return;
        }
        let plugin = SharedPlugin::Vst2(
            load_vst2(path, 48_000, 512, &BTreeMap::new()).expect("load ZynChorus"),
        );
        let oversized = vec![0u8; MAX_PLUGIN_STATE_BYTES + 1];
        let error = plugin
            .load_state(&oversized)
            .expect_err("oversized state must fail");
        assert!(error.contains("límite"), "unexpected error: {error}");
    }
}
