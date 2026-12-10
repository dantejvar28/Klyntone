//! Non-Linux stub for the LV2 host.
//!
//! LV2 hosting relies on `lilv`, which is only built on Linux (see
//! `docs/platform-targets.md`, decision 4). This module keeps the public API
//! identical to [`crate::imp`] so the application compiles on every target;
//! loading a plugin always fails with a clear message.

use std::path::Path;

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

/// Placeholder for an LV2 plugin instance.
///
/// It cannot be constructed through the public API because [`Lv2Plugin::load`]
/// always fails, but it keeps the same methods as the Linux implementation.
pub struct Lv2Plugin {
    name: String,
    controls: Vec<Lv2Control>,
    latency: usize,
}

impl Lv2Plugin {
    /// LV2 hosting is not available on this platform.
    pub fn load(bundle: &Path, _sample_rate: f64, _block_size: usize) -> Result<Self, String> {
        Err(format!(
            "el host LV2 no está soportado en esta plataforma (bundle: {})",
            bundle.display()
        ))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn controls(&self) -> &[Lv2Control] {
        &self.controls
    }

    pub fn set_control(&mut self, index: usize, value: f32) {
        if let Some(control) = self.controls.get_mut(index) {
            control.value = value.clamp(control.min, control.max);
        }
    }

    pub fn process(&mut self, _buffer: &mut [f32], _frames: usize) -> Result<(), String> {
        Ok(())
    }

    pub fn latency_samples(&self) -> usize {
        self.latency
    }

    pub fn save_state(&mut self) -> Result<Vec<u8>, String> {
        Err("el host LV2 no está soportado en esta plataforma".to_string())
    }

    pub fn load_state(&mut self, _data: &[u8]) -> Result<(), String> {
        Ok(())
    }
}
