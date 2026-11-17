//! Optional real-time master processing stage.
//!
//! The application can move a plugin chain into the audio callback through
//! [`crate::AudioEngine::start_with_processor`]. The trait is intentionally
//! small and lives in this crate so the audio engine does not depend on any
//! plugin format.

/// A real-time processor inserted after the mixer and before the master fader.
///
/// Implementations are created on the control thread and moved once into the
/// audio callback. They must not allocate, lock or block in [`Self::process`].
pub trait MasterProcessor: Send {
    /// Processes `frames` interleaved stereo frames from `buffer`.
    ///
    /// `buffer.len()` is at least `frames * 2`. Returning an error marks the
    /// engine's processor-error flag; the callback keeps running.
    fn process(&mut self, buffer: &mut [f32], frames: usize) -> Result<(), String>;

    /// Reported latency in samples. No automatic delay compensation is done.
    fn latency_samples(&self) -> usize {
        0
    }

    /// Human-readable name for diagnostics.
    fn name(&self) -> &str {
        "Master FX"
    }
}
