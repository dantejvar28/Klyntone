//! Built-in tool modules for `klyntone-agent-tools`.
//!
//! Subsequent phases add new submodules here (e.g. `plugins`, `automation`)
//! and register them via `ToolRegistry::register_fn` or `ToolRegistry::register`.

pub mod analyze;
pub mod audio_clips;
pub mod automation;
pub mod dsp;
pub mod midi;
pub mod mixer;
pub mod plugins;
pub mod project;
pub mod render;
pub mod tracks;

use crate::registry::ToolRegistry;

/// Registers all Phase 1 tools (project, tracks, MIDI, audio clips, mixer, DSP, render).
pub fn register_phase1_tools(registry: &mut ToolRegistry) {
    project::register(registry);
    tracks::register(registry);
    midi::register(registry);
    audio_clips::register(registry);
    mixer::register(registry);
    dsp::register(registry);
    render::register(registry);
}

/// Registers Phase 2 audio analysis and A/B comparison tools.
pub fn register_phase2_tools(registry: &mut ToolRegistry) {
    analyze::register(registry);
}

/// Registers Phase 3 plugin catalog, slot, parameter, preset, and automation tools.
pub fn register_phase3_tools(registry: &mut ToolRegistry) {
    plugins::register(registry);
    automation::register(registry);
}
