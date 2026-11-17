use std::path::PathBuf;

use klyntone_core::PluginFormat;
use serde::{Deserialize, Serialize};

/// Metadata for a plugin discovered on disk.
///
/// The `id` is stable for a given installation: it is the canonical path of
/// the bundle (VST3/LV2) or shared library (VST2/CLAP).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub vendor: Option<String>,
    pub format: PluginFormat,
    pub path: PathBuf,
    pub is_instrument: bool,
    pub has_editor: bool,
}

impl PluginInfo {
    /// Human-readable format label (`VST2`, `VST3`, `CLAP`, `LV2`, `Builtin`).
    pub fn format_label(&self) -> &'static str {
        format_label(self.format)
    }
}

pub(crate) fn format_label(format: PluginFormat) -> &'static str {
    match format {
        PluginFormat::Builtin => "Builtin",
        PluginFormat::Vst2 => "VST2",
        PluginFormat::Vst3 => "VST3",
        PluginFormat::Clap => "CLAP",
        PluginFormat::Lv2 => "LV2",
    }
}
