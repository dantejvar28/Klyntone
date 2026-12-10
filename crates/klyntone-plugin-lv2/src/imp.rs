//! Minimal LV2 effect host for Klyntone.
//!
//! The host intentionally supports the common case: stereo/mono audio effects
//! with float control ports. Plugin UIs are not embedded; the application can
//! build a generic parameter panel from [`Lv2Plugin::controls`].
//!
//! The plugin is loaded on the control thread and transferred once to the audio
//! callback. See `MasterPluginChain` for the ownership contract.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr;

use lilv::World;
use lilv::instance::ActiveInstance;
use lilv::plugin::Plugin;
use lilv::port::Port;
use lilv::state::{GetPortValue, SetPortValue, Value};
use lv2_raw::core::LV2Feature;
use lv2_raw::sys::{LV2_Options_Option, LV2_URID_Unmap};
use lv2_raw::{LV2Urid, LV2UridMap, LV2UridMapHandle};

const LV2__AUDIO_PORT: &str = "http://lv2plug.in/ns/lv2core#AudioPort";
const LV2__CONTROL_PORT: &str = "http://lv2plug.in/ns/lv2core#ControlPort";
const LV2__INPUT_PORT: &str = "http://lv2plug.in/ns/lv2core#InputPort";
const LV2__OUTPUT_PORT: &str = "http://lv2plug.in/ns/lv2core#OutputPort";

/// Binary state format: magic, version, control values and the optional lilv
/// snapshot (Turtle text produced by `lilv_state_to_string`).
const STATE_MAGIC: &[u8; 4] = b"KLV2";
const STATE_VERSION: u16 = 1;
const MAX_STATE_BYTES: usize = 64 * 1024 * 1024;
/// `LV2_STATE_IS_POD | LV2_STATE_IS_PORTABLE` as expected by lilv's `lv2-sys`.
const STATE_FLAGS: u32 = lv2_raw::sys::LV2_State_Flags::LV2_STATE_IS_POD.0
    | lv2_raw::sys::LV2_State_Flags::LV2_STATE_IS_PORTABLE.0;

/// Metadata for one float control input.
#[derive(Debug, Clone, PartialEq)]
pub struct Lv2Control {
    pub index: usize,
    pub name: String,
    pub symbol: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub value: f32,
}

/// Exposes the host's current control values to `lilv_state_new_from_instance`.
struct PortValueGetter<'a> {
    controls: &'a [Lv2Control],
    values: &'a [f32],
    float_urid: u32,
}

impl GetPortValue for PortValueGetter<'_> {
    fn get_port_value(&mut self, port_symbol: &str) -> (Value, u32, u32) {
        if let Some(index) = self.controls.iter().position(|c| c.symbol == port_symbol) {
            let value = &self.values[index] as *const f32 as *const c_void;
            (value, 4, self.float_urid)
        } else {
            (ptr::null(), 0, 0)
        }
    }
}

/// Applies port values from a restored lilv state to the host controls.
struct PortValueSetter<'a> {
    controls: &'a mut [Lv2Control],
    values: &'a mut [f32],
    float_urid: u32,
}

impl SetPortValue for PortValueSetter<'_> {
    fn set_port_value(&mut self, port_symbol: &str, value: Value, size: u32, type_: u32) {
        if size != 4 || type_ != self.float_urid || value.is_null() {
            return;
        }
        let value = unsafe { *value.cast::<f32>() };
        if !value.is_finite() {
            return;
        }
        if let Some(index) = self.controls.iter().position(|c| c.symbol == port_symbol) {
            let clamped = value.clamp(self.controls[index].min, self.controls[index].max);
            self.controls[index].value = clamped;
            self.values[index] = clamped;
        }
    }
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_f32(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_bits().to_le_bytes());
}

fn read_u32(data: &[u8], offset: &mut usize) -> Result<u32, String> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| "estado LV2 truncado".to_string())?;
    let bytes = data
        .get(*offset..end)
        .ok_or_else(|| "estado LV2 truncado".to_string())?;
    *offset = end;
    let mut buffer = [0u8; 4];
    buffer.copy_from_slice(bytes);
    Ok(u32::from_le_bytes(buffer))
}

#[derive(Default)]
struct UridState {
    map: HashMap<CString, u32>,
    strings: Vec<CString>,
    next: u32,
}

extern "C" fn urid_map(handle: LV2UridMapHandle, uri: *const c_char) -> LV2Urid {
    if handle.is_null() || uri.is_null() {
        return 0;
    }
    let state = unsafe { &mut *(handle as *mut UridState) };
    let uri = unsafe { CStr::from_ptr(uri) };
    if let Some(id) = state.map.get(uri) {
        return *id;
    }
    state.next = state.next.saturating_add(1).max(1);
    let id = state.next;
    let owned = uri.to_owned();
    state.map.insert(owned.clone(), id);
    state.strings.push(owned);
    id
}

extern "C" fn urid_unmap(handle: LV2UridMapHandle, urid: LV2Urid) -> *const c_char {
    if handle.is_null() {
        return ptr::null();
    }
    let state = unsafe { &*(handle as *const UridState) };
    for string in &state.strings {
        if state.map.get(string.as_c_str()).copied() == Some(urid) {
            return string.as_ptr();
        }
    }
    ptr::null()
}

pub struct Lv2Plugin {
    // Drop the instance before the plugin data and the buffers it points at.
    instance: ActiveInstance,
    _plugin: Plugin,
    _world: World,
    name: String,
    audio_inputs: Vec<usize>,
    audio_outputs: Vec<usize>,
    input_l: Vec<f32>,
    input_r: Vec<f32>,
    output_l: Vec<f32>,
    output_r: Vec<f32>,
    controls: Vec<Lv2Control>,
    control_values: Box<[f32]>,
    latency_value: Box<f32>,
    latency_port: Option<usize>,
    latency: usize,
    _options: Box<[LV2_Options_Option]>,
    _max_block: Box<i32>,
    _urid_state: Box<UridState>,
    _urid_map: Box<LV2UridMap>,
    _urid_unmap: Box<LV2_URID_Unmap>,
}

impl Lv2Plugin {
    /// Loads the first audio-effect plugin found in an LV2 bundle.
    pub fn load(bundle: &Path, sample_rate: f64, block_size: usize) -> Result<Self, String> {
        if !bundle.is_dir() {
            return Err(format!(
                "el bundle LV2 no existe o no es un directorio: {}",
                bundle.display()
            ));
        }

        let world = World::with_load_all();
        let bundle_path = format!("{}/", bundle.to_string_lossy());
        let bundle_uri = world.new_file_uri(None, &bundle_path);
        world.load_bundle(&bundle_uri);

        let wanted = bundle_uri
            .as_uri()
            .ok_or_else(|| "no se pudo construir la URI del bundle LV2".to_string())?
            .trim_end_matches('/')
            .to_string();
        let audio_class = world.new_uri(LV2__AUDIO_PORT);
        let control_class = world.new_uri(LV2__CONTROL_PORT);
        let input_class = world.new_uri(LV2__INPUT_PORT);
        let output_class = world.new_uri(LV2__OUTPUT_PORT);

        let mut selected = None;
        for plugin in world.plugins().iter() {
            if plugin
                .bundle_uri()
                .as_uri()
                .map(|uri| uri.trim_end_matches('/'))
                != Some(wanted.as_str())
            {
                continue;
            }
            let ports: Vec<Port> = plugin.iter_ports().collect();
            let audio_inputs = ports
                .iter()
                .filter(|port| port.is_a(&audio_class) && port.is_a(&input_class))
                .count();
            let audio_outputs = ports
                .iter()
                .filter(|port| port.is_a(&audio_class) && port.is_a(&output_class))
                .count();
            if audio_inputs > 0 && audio_outputs > 0 {
                selected = Some((plugin, ports));
                break;
            }
        }
        let Some((plugin, ports)) = selected else {
            return Err(format!(
                "no se encontró un efecto LV2 con audio en {}",
                bundle.display()
            ));
        };

        let name = plugin.name().as_str().unwrap_or("LV2").to_string();
        let supported_features = [
            "http://lv2plug.in/ns/ext/urid#map",
            "http://lv2plug.in/ns/ext/urid#unmap",
            "http://lv2plug.in/ns/ext/buf-size#boundedBlockLength",
            "http://lv2plug.in/ns/ext/options#options",
        ];
        let required = plugin.required_features();
        for feature in required.iter() {
            let uri = feature.as_uri().unwrap_or_default();
            if !supported_features.contains(&uri) {
                return Err(format!(
                    "el plugin LV2 requiere una feature no soportada: {uri}"
                ));
            }
        }

        let mut audio_inputs = Vec::new();
        let mut audio_outputs = Vec::new();
        let mut controls = Vec::new();
        for port in &ports {
            if port.is_a(&audio_class) {
                if port.is_a(&input_class) {
                    audio_inputs.push(port.index());
                } else if port.is_a(&output_class) {
                    audio_outputs.push(port.index());
                }
            } else if port.is_a(&control_class) && port.is_a(&input_class) {
                let range = port.range();
                let min = range
                    .minimum
                    .as_ref()
                    .and_then(|node| node.as_float())
                    .unwrap_or(0.0);
                let max = range
                    .maximum
                    .as_ref()
                    .and_then(|node| node.as_float())
                    .unwrap_or(1.0);
                let default = range
                    .default
                    .as_ref()
                    .and_then(|node| node.as_float())
                    .unwrap_or(0.0)
                    .clamp(min, max);
                controls.push(Lv2Control {
                    index: port.index(),
                    name: port
                        .name()
                        .and_then(|node| node.as_str().map(str::to_owned))
                        .unwrap_or_else(|| format!("Control {}", port.index())),
                    symbol: port
                        .symbol()
                        .and_then(|node| node.as_str().map(str::to_owned))
                        .unwrap_or_else(|| format!("control_{}", port.index())),
                    min,
                    max,
                    default,
                    value: default,
                });
            }
        }

        if audio_inputs.len() > 2 || audio_outputs.len() > 2 {
            return Err(format!(
                "el plugin LV2 tiene más de dos canales de audio ({} in / {} out)",
                audio_inputs.len(),
                audio_outputs.len()
            ));
        }

        let mut input_l = vec![0.0; block_size];
        let mut input_r = vec![0.0; block_size];
        let mut output_l = vec![0.0; block_size];
        let mut output_r = vec![0.0; block_size];
        let mut control_values = vec![0.0f32; controls.len()].into_boxed_slice();
        for (value, control) in control_values.iter_mut().zip(&controls) {
            *value = control.default;
        }
        let mut latency_value = Box::new(0.0f32);
        let latency_port = plugin.latency_port_index();

        let mut urid_state = Box::new(UridState::default());
        let urid_handle = urid_state.as_mut() as *mut UridState as LV2UridMapHandle;
        let mut map_feature = Box::new(LV2UridMap {
            handle: urid_handle,
            map: urid_map,
        });
        let mut unmap_feature = Box::new(LV2_URID_Unmap {
            handle: urid_handle,
            unmap: Some(urid_unmap),
        });

        let max_block = Box::new(block_size as i32);
        let max_block_key = urid_map(
            urid_handle,
            lv2_raw::sys::LV2_BUF_SIZE__maxBlockLength.as_ptr().cast(),
        );
        let int_type = urid_map(urid_handle, lv2_raw::sys::LV2_ATOM__Int.as_ptr().cast());
        let options = vec![
            LV2_Options_Option {
                context: lv2_raw::sys::LV2_Options_Context_LV2_OPTIONS_INSTANCE,
                subject: 0,
                key: max_block_key,
                size: 4,
                type_: int_type,
                value: max_block.as_ref() as *const i32 as *const c_void,
            },
            LV2_Options_Option {
                context: 0,
                subject: 0,
                key: 0,
                size: 0,
                type_: 0,
                value: ptr::null(),
            },
        ]
        .into_boxed_slice();

        let features = [
            LV2Feature {
                uri: lv2_raw::sys::LV2_URID__map.as_ptr().cast(),
                data: map_feature.as_mut() as *mut LV2UridMap as *mut c_void,
            },
            LV2Feature {
                uri: lv2_raw::sys::LV2_URID__unmap.as_ptr().cast(),
                data: unmap_feature.as_mut() as *mut LV2_URID_Unmap as *mut c_void,
            },
            LV2Feature {
                uri: lv2_raw::sys::LV2_BUF_SIZE__boundedBlockLength
                    .as_ptr()
                    .cast(),
                data: ptr::null_mut(),
            },
            LV2Feature {
                uri: lv2_raw::sys::LV2_OPTIONS__options.as_ptr().cast(),
                data: options.as_ptr() as *mut c_void,
            },
        ];

        let mut instance = unsafe {
            plugin
                .instantiate(sample_rate, features.iter())
                .ok_or_else(|| {
                    format!(
                        "el plugin LV2 no pudo instanciarse: {}",
                        plugin.name().as_str().unwrap_or("?")
                    )
                })?
        };

        unsafe {
            if let Some(&port) = audio_inputs.first() {
                instance.connect_port_mut(port, input_l.as_mut_ptr());
            }
            if let Some(&port) = audio_inputs.get(1) {
                instance.connect_port_mut(port, input_r.as_mut_ptr());
            }
            if let Some(&port) = audio_outputs.first() {
                instance.connect_port_mut(port, output_l.as_mut_ptr());
            }
            if let Some(&port) = audio_outputs.get(1) {
                instance.connect_port_mut(port, output_r.as_mut_ptr());
            }
            for (value, control) in control_values.iter_mut().zip(&controls) {
                instance.connect_port_mut(control.index, value as *mut f32);
            }
            if let Some(port) = latency_port {
                instance.connect_port_mut(port, latency_value.as_mut() as *mut f32);
            }
        }

        let instance = unsafe { instance.activate() };
        tracing::info!(
            plugin = %name,
            bundle = %bundle.display(),
            controls = controls.len(),
            inputs = audio_inputs.len(),
            outputs = audio_outputs.len(),
            "LV2 plugin loaded"
        );

        Ok(Self {
            instance,
            _plugin: plugin,
            _world: world,
            name,
            audio_inputs,
            audio_outputs,
            input_l,
            input_r,
            output_l,
            output_r,
            controls,
            control_values,
            latency_value,
            latency_port,
            latency: 0,
            _options: options,
            _max_block: max_block,
            _urid_state: urid_state,
            _urid_map: map_feature,
            _urid_unmap: unmap_feature,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn controls(&self) -> &[Lv2Control] {
        &self.controls
    }

    pub fn set_control(&mut self, index: usize, value: f32) {
        if let Some(control) = self.controls.get(index) {
            let value = value.clamp(control.min, control.max);
            self.control_values[index] = value;
            if let Some(control) = self.controls.get_mut(index) {
                control.value = value;
            }
        }
    }

    pub fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String> {
        let frames = frames.min(self.input_l.len());
        if frames == 0 || buffer.len() < frames * 2 {
            return Ok(());
        }

        if self.audio_inputs.len() == 1 {
            for index in 0..frames {
                self.input_l[index] = (buffer[index * 2] + buffer[index * 2 + 1]) * 0.5;
            }
        } else {
            for index in 0..frames {
                self.input_l[index] = buffer[index * 2];
                self.input_r[index] = buffer[index * 2 + 1];
            }
        }
        self.output_l[..frames].fill(0.0);
        self.output_r[..frames].fill(0.0);

        unsafe { self.instance.run(frames) };

        for index in 0..frames {
            let left = self.output_l[index];
            let right = if self.audio_outputs.len() > 1 {
                self.output_r[index]
            } else {
                left
            };
            buffer[index * 2] = left;
            buffer[index * 2 + 1] = right;
        }
        if self.latency_port.is_some() {
            self.latency = (*self.latency_value).max(0.0) as usize;
        }
        Ok(())
    }

    pub fn latency_samples(&self) -> usize {
        self.latency
    }

    /// Captures the plugin state.
    ///
    /// The payload always contains every control value (port index + value), so
    /// state restoration works even for plugins that do not implement the LV2
    /// state extension. When lilv can serialise the instance state, the
    /// resulting Turtle snapshot is appended and restores the plugin's internal
    /// state as well.
    ///
    /// Limitation: no host file directories are passed to
    /// `lilv_state_new_from_instance`, so state that refers to external files
    /// (for example samples loaded by the plugin) is captured as text but those
    /// files are not copied into the project.
    pub fn save_state(&mut self) -> Result<Vec<u8>, String> {
        let float_urid = urid_map(
            self._urid_state.as_mut() as *mut UridState as LV2UridMapHandle,
            lv2_raw::sys::LV2_ATOM__Float.as_ptr().cast(),
        );
        let lilv_state = {
            let handle = self._urid_map.handle;
            let mut map_feature = LV2UridMap {
                handle,
                map: urid_map,
            };
            let mut unmap_feature = LV2_URID_Unmap {
                handle,
                unmap: Some(urid_unmap),
            };
            let features = [
                LV2Feature {
                    uri: lv2_raw::sys::LV2_URID__map.as_ptr().cast(),
                    data: &mut map_feature as *mut LV2UridMap as *mut c_void,
                },
                LV2Feature {
                    uri: lv2_raw::sys::LV2_URID__unmap.as_ptr().cast(),
                    data: &mut unmap_feature as *mut LV2_URID_Unmap as *mut c_void,
                },
            ];
            let mut getter = PortValueGetter {
                controls: &self.controls,
                values: &self.control_values,
                float_urid,
            };
            let state = self._plugin.new_state_from_instance(
                self.instance.instance(),
                &mut self._urid_map,
                None,
                None,
                None,
                None,
                Some(&mut getter),
                STATE_FLAGS.into(),
                features.iter(),
            );
            state.and_then(|state| {
                let plugin_uri = self._plugin.uri();
                let uri = plugin_uri
                    .as_uri()
                    .unwrap_or("urn:klyntone:lv2-state")
                    .to_string();
                // SAFETY: `lilv` is built against `lv2-sys`, whose
                // `LV2_URID_Unmap` has the same `#[repr(C)]` layout as the
                // `lv2_raw` type used by the rest of this crate.
                let unmap = unsafe {
                    std::mem::transmute::<&mut LV2_URID_Unmap, &mut _>(&mut *self._urid_unmap)
                };
                state.to_string(&mut self._urid_map, unmap, &uri, None)
            })
        };

        let mut out = Vec::new();
        out.extend_from_slice(STATE_MAGIC);
        out.extend_from_slice(&STATE_VERSION.to_le_bytes());
        let count = u32::try_from(self.controls.len())
            .map_err(|_| "el plugin LV2 tiene demasiados controles".to_string())?;
        push_u32(&mut out, count);
        for (control, value) in self.controls.iter().zip(self.control_values.iter()) {
            let index = u32::try_from(control.index)
                .map_err(|_| "índice de control LV2 fuera de rango".to_string())?;
            push_u32(&mut out, index);
            push_f32(&mut out, *value);
        }
        let lilv_bytes = lilv_state.as_deref().unwrap_or_default().as_bytes();
        if lilv_bytes.len() > MAX_STATE_BYTES {
            return Err(format!(
                "el estado LV2 serializado supera el límite de {MAX_STATE_BYTES} bytes"
            ));
        }
        let lilv_len = u32::try_from(lilv_bytes.len())
            .map_err(|_| "el estado LV2 serializado es demasiado grande".to_string())?;
        push_u32(&mut out, lilv_len);
        out.extend_from_slice(lilv_bytes);
        if out.len() > MAX_STATE_BYTES {
            return Err(format!(
                "el estado LV2 supera el límite de {MAX_STATE_BYTES} bytes"
            ));
        }
        Ok(out)
    }

    /// Restores a payload produced by [`Lv2Plugin::save_state`].
    ///
    /// Control values are always restored. The embedded lilv snapshot is
    /// restored through the LV2 state extension when present.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        if data.len() > MAX_STATE_BYTES {
            return Err(format!(
                "el estado LV2 supera el límite de {MAX_STATE_BYTES} bytes"
            ));
        }
        if data.len() < STATE_MAGIC.len() + 2 + 4 {
            return Err("estado LV2 truncado".to_string());
        }
        if &data[..STATE_MAGIC.len()] != STATE_MAGIC {
            return Err("estado LV2 con magic inválido".to_string());
        }
        let mut offset = STATE_MAGIC.len();
        let version = u16::from_le_bytes(
            data[offset..offset + 2]
                .try_into()
                .map_err(|_| "estado LV2 truncado".to_string())?,
        );
        offset += 2;
        if version != STATE_VERSION {
            return Err(format!(
                "versión de estado LV2 no soportada: {version} (esperada {STATE_VERSION})"
            ));
        }

        let count = read_u32(data, &mut offset)? as usize;
        let control_bytes = count
            .checked_mul(8)
            .ok_or_else(|| "estado LV2 con cantidad de controles fuera de rango".to_string())?;
        let minimum_remaining = control_bytes
            .checked_add(4)
            .ok_or_else(|| "estado LV2 con cantidad de controles fuera de rango".to_string())?;
        if minimum_remaining > data.len() - offset {
            return Err("estado LV2 truncado".to_string());
        }
        let mut saved_controls = Vec::with_capacity(count);
        for _ in 0..count {
            let index = read_u32(data, &mut offset)?;
            let bits = read_u32(data, &mut offset)?;
            let value = f32::from_bits(bits);
            if !value.is_finite() {
                return Err("estado LV2 contiene un valor de control no finito".to_string());
            }
            saved_controls.push((index, value));
        }

        let lilv_len = read_u32(data, &mut offset)? as usize;
        if data.len() - offset != lilv_len {
            return Err("estado LV2 con longitud de payload inconsistente".to_string());
        }
        if lilv_len > 0 {
            let text = std::str::from_utf8(&data[offset..])
                .map_err(|_| "el estado LV2 serializado no es UTF-8 válido".to_string())?;

            let float_urid = urid_map(
                self._urid_state.as_mut() as *mut UridState as LV2UridMapHandle,
                lv2_raw::sys::LV2_ATOM__Float.as_ptr().cast(),
            );
            let state = self
                ._world
                .new_state_from_string(&mut self._urid_map, text)
                .ok_or_else(|| "no se pudo reconstruir el estado LV2 serializado".to_string())?;

            let handle = self._urid_map.handle;
            let mut map_feature = LV2UridMap {
                handle,
                map: urid_map,
            };
            let mut unmap_feature = LV2_URID_Unmap {
                handle,
                unmap: Some(urid_unmap),
            };
            let features = [
                LV2Feature {
                    uri: lv2_raw::sys::LV2_URID__map.as_ptr().cast(),
                    data: &mut map_feature as *mut LV2UridMap as *mut c_void,
                },
                LV2Feature {
                    uri: lv2_raw::sys::LV2_URID__unmap.as_ptr().cast(),
                    data: &mut unmap_feature as *mut LV2_URID_Unmap as *mut c_void,
                },
            ];
            let mut setter = PortValueSetter {
                controls: &mut self.controls,
                values: &mut self.control_values,
                float_urid,
            };
            state.restore(
                self.instance.instance(),
                Some(&mut setter),
                STATE_FLAGS.into(),
                features.iter(),
            );
        }

        // Apply the explicit control snapshot last so it always wins over the
        // values lilv may restore from the plugin state.
        for (index, value) in saved_controls {
            if let Some(position) = self
                .controls
                .iter()
                .position(|control| control.index as u32 == index)
            {
                self.set_control(position, value);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urid_map_is_stable() {
        let mut state = UridState::default();
        let handle = &mut state as *mut UridState as LV2UridMapHandle;
        let uri = CString::new("http://example.com/test").unwrap();
        let first = urid_map(handle, uri.as_ptr());
        let second = urid_map(handle, uri.as_ptr());
        assert_ne!(first, 0);
        assert_eq!(first, second);
        let unmap = urid_unmap(handle, first);
        assert!(!unmap.is_null());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod integration_tests {
    use super::*;

    #[test]
    fn loads_installed_lv2_effect_when_available() {
        let candidates = [
            "/usr/lib/lv2/ZynChorus.lv2",
            "/usr/lib/lv2/ZynReverb.lv2",
            "/usr/lib/lv2/ZynEcho.lv2",
        ];
        let Some(path) = candidates.iter().map(Path::new).find(|path| path.is_dir()) else {
            return;
        };
        let mut plugin = Lv2Plugin::load(path, 48_000.0, 256)
            .unwrap_or_else(|error| panic!("failed to load {}: {error}", path.display()));
        let mut buffer = vec![0.0f32; 512];
        buffer[0] = 0.1;
        buffer[1] = 0.1;
        plugin
            .process(&mut buffer, 256)
            .unwrap_or_else(|error| panic!("failed to process {}: {error}", path.display()));
        assert!(buffer.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn state_roundtrip_restores_controls_when_available() {
        let candidates = [
            "/usr/lib/lv2/ZynChorus.lv2",
            "/usr/lib/lv2/ZynReverb.lv2",
            "/usr/lib/lv2/ZynEcho.lv2",
        ];
        let Some(path) = candidates.iter().map(Path::new).find(|path| path.is_dir()) else {
            return;
        };
        let mut plugin = Lv2Plugin::load(path, 48_000.0, 256)
            .unwrap_or_else(|error| panic!("failed to load {}: {error}", path.display()));
        let Some(control) = plugin.controls().first().cloned() else {
            return;
        };
        let saved_value = control.min + (control.max - control.min) * 0.75;
        plugin.set_control(0, saved_value);
        let state = plugin.save_state().expect("save LV2 state");
        assert!(!state.is_empty());

        plugin.set_control(0, control.min);
        plugin.load_state(&state).expect("load LV2 state");
        let restored = plugin.controls()[0].value;
        assert!(
            (restored - saved_value).abs() < 1e-3,
            "restored {restored}, expected {saved_value}"
        );

        let mut other = Lv2Plugin::load(path, 48_000.0, 256)
            .unwrap_or_else(|error| panic!("failed to load {}: {error}", path.display()));
        other.load_state(&state).expect("restore into new instance");
        assert!((other.controls()[0].value - saved_value).abs() < 1e-3);
    }
}
