//! Plugin discovery and metadata caching for Klyntone.
//!
//! Discovery is deliberately passive: bundles and shared libraries are
//! inspected on disk but never loaded into the process.  This makes a scan
//! safe even when an installed plugin would crash or hang during
//! instantiation.
//!
//! Hosting (loading and processing a plugin) is a separate concern. See
//! `HOSTING.md` in this crate for the evaluated VST3/CLAP crates and the
//! recommended API surface.
//!
//! ```no_run
//! use klyntone_plugin::{PluginCache, PluginScanner};
//!
//! let scanner = PluginScanner::new();
//! let plugins = match PluginCache::new() {
//!     Ok(cache) => cache.load_or_scan(&scanner),
//!     Err(_) => scanner.scan(),
//! };
//!
//! for plugin in plugins {
//!     println!("{}: {}", plugin.format_label(), plugin.name);
//! }
//! ```

mod cache;
mod info;
pub mod offline;
mod paths;
pub mod pin;
mod scanner;

pub use cache::{PluginCache, PluginError};
pub use info::PluginInfo;
pub use offline::{
    MidiNoteSpec, OfflineRenderError, OfflineRenderOptions, render_plugin_offline,
    render_vst2_instrument_offline,
};
pub use paths::{
    Platform, PluginPaths, current_platform, lv2_supported, standard_paths, standard_paths_for,
    vst2_extension, vst3_arch_dir, vst3_library_extension,
};
pub use scanner::{PluginScanner, scan_one};
