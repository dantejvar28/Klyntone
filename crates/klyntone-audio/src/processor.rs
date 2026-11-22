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

/// A real-time processor that renders the complete project, including per-track
/// inserts and buses.
///
/// Implementations are built on the control thread and moved once into the
/// audio callback. They must not allocate, lock or block in [`Self::process`].
pub trait ProjectProcessor: Send {
    /// Renders `frames` interleaved stereo frames into `out`.
    ///
    /// The returned audio is pre-master: the engine still applies the live
    /// master gain and output soft limiter after this call.
    fn process(
        &mut self,
        snapshot: &crate::MixSnapshot,
        playhead: i64,
        out: &mut [f32],
        frames: usize,
    ) -> Result<(), String>;

    /// Renders live input only, with the transport stopped.
    ///
    /// The engine calls this instead of [`Self::process`] while playback is
    /// paused, so that live MIDI (the piano-roll preview, an external keyboard)
    /// still reaches the instruments.  Implementations must render instrument
    /// tracks and the master chain but must *not* render timeline clips, and
    /// must not advance any playhead; `playhead` is the frozen transport
    /// position, useful for automation and clip-independent scheduling.
    ///
    /// With no live input the output is silence.  The default implementation
    /// writes nothing, leaving the caller's buffer untouched (the engine hands
    /// over a zeroed buffer, so the result is silence).
    fn process_live(
        &mut self,
        snapshot: &crate::MixSnapshot,
        playhead: i64,
        out: &mut [f32],
        frames: usize,
    ) -> Result<(), String> {
        let _ = (snapshot, playhead, out, frames);
        Ok(())
    }

    /// Reported latency in samples. No automatic delay compensation is done.
    fn latency_samples(&self) -> usize {
        0
    }

    /// Human-readable name for diagnostics.
    fn name(&self) -> &str {
        "Project Processor"
    }
}
