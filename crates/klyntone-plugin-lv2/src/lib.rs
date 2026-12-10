//! Minimal LV2 effect host for Klyntone.
//!
//! The host intentionally supports the common case: stereo/mono audio effects
//! with float control ports. Plugin UIs are not embedded; the application can
//! build a generic parameter panel from [`Lv2Plugin::controls`].
//!
//! The plugin is loaded on the control thread and transferred once to the audio
//! callback. See `MasterPluginChain` for the ownership contract.
//!
//! LV2 is only available on Linux (see `docs/platform-targets.md`). Other
//! targets get a stub with the same public API whose `load` always fails.

#[cfg(target_os = "linux")]
mod imp;
#[cfg(not(target_os = "linux"))]
mod stub;

#[cfg(target_os = "linux")]
pub use imp::*;
#[cfg(not(target_os = "linux"))]
pub use stub::*;
