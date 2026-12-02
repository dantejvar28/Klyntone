//! Dependency-free, hand-written bindings for the sfizz C API (libsfizz 1.2.x).
//!
//! Only a small, real-time-relevant subset of the API is exposed:
//! synth lifecycle, audio configuration, SFZ loading, MIDI note events and
//! stereo block rendering. The raw `sfizz_*` symbols are re-exported for
//! advanced use; most callers should use [`Synth`].
//!
//! Threading model (from the sfizz docs): at most one control thread and one
//! real-time thread may touch a synth at the same time. [`Synth`] is `Send`
//! but deliberately **not** `Sync`.

use std::ffi::CString;
use std::fmt;
use std::os::raw::{c_char, c_int};
use std::path::Path;

/// Opaque C handle (`struct sfizz_synth_t`).
#[repr(C)]
pub struct SfizzSynth {
    _private: [u8; 0],
}

extern "C" {
    pub fn sfizz_create_synth() -> *mut SfizzSynth;
    pub fn sfizz_free(synth: *mut SfizzSynth);

    pub fn sfizz_set_sample_rate(synth: *mut SfizzSynth, sample_rate: f32);
    pub fn sfizz_set_samples_per_block(synth: *mut SfizzSynth, samples_per_block: c_int);
    pub fn sfizz_set_volume(synth: *mut SfizzSynth, volume: f32);

    pub fn sfizz_load_file(synth: *mut SfizzSynth, path: *const c_char) -> bool;
    pub fn sfizz_load_string(
        synth: *mut SfizzSynth,
        path: *const c_char,
        text: *const c_char,
    ) -> bool;

    pub fn sfizz_send_note_on(synth: *mut SfizzSynth, delay: c_int, note: c_int, velocity: c_int);
    pub fn sfizz_send_note_off(synth: *mut SfizzSynth, delay: c_int, note: c_int, velocity: c_int);
    pub fn sfizz_send_cc(synth: *mut SfizzSynth, delay: c_int, cc_number: c_int, cc_value: c_int);
    pub fn sfizz_all_sound_off(synth: *mut SfizzSynth);
    pub fn sfizz_enable_freewheeling(synth: *mut SfizzSynth);
    pub fn sfizz_disable_freewheeling(synth: *mut SfizzSynth);

    pub fn sfizz_render_block(
        synth: *mut SfizzSynth,
        channels: *mut *mut f32,
        num_channels: c_int,
        num_frames: c_int,
    );

    pub fn sfizz_get_num_active_voices(synth: *mut SfizzSynth) -> c_int;
    pub fn sfizz_get_num_regions(synth: *mut SfizzSynth) -> c_int;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// libsfizz refused to create a synth (out of memory).
    CreateFailed,
    /// `sfizz_load_file` returned false: missing file, bad SFZ, missing samples…
    LoadFailed(String),
    /// The SFZ path contained an interior NUL byte.
    BadPath(String),
    /// Left/right buffers differ in length or are longer than the configured block.
    BadBlock { requested: usize, block: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::CreateFailed => write!(f, "sfizz_create_synth returned NULL"),
            Error::LoadFailed(p) => write!(f, "libsfizz failed to load SFZ: {p}"),
            Error::BadPath(p) => write!(f, "path contains NUL: {p}"),
            Error::BadBlock { requested, block } => {
                write!(f, "render of {requested} frames exceeds block size {block}")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Owns a `sfizz_synth_t*` and frees it on drop.
pub struct Synth {
    raw: *mut SfizzSynth,
    block_size: usize,
}

// The synth can be moved between threads as long as the documented
// control/real-time split is respected; it must not be shared concurrently.
unsafe impl Send for Synth {}

impl Synth {
    /// Creates a synth and configures the render format.
    ///
    /// sfizz defaults to 48 kHz / 1024 frames; both are set explicitly here.
    pub fn new(sample_rate: u32, block_size: usize) -> Result<Self, Error> {
        let raw = unsafe { sfizz_create_synth() };
        if raw.is_null() {
            return Err(Error::CreateFailed);
        }
        unsafe {
            sfizz_set_sample_rate(raw, sample_rate as f32);
            sfizz_set_samples_per_block(raw, block_size as c_int);
        }
        Ok(Self { raw, block_size })
    }

    pub fn block_size(&self) -> usize {
        self.block_size
    }

    /// Changes the sample rate. Only call when the synth is not being rendered.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        unsafe { sfizz_set_sample_rate(self.raw, sample_rate as f32) };
    }

    /// Changes the maximum render block size. Only call when the synth is not
    /// being rendered.
    pub fn set_samples_per_block(&mut self, block_size: usize) {
        self.block_size = block_size;
        unsafe { sfizz_set_samples_per_block(self.raw, block_size as c_int) };
    }

    /// Loads an `.sfz` file (control thread, must not race a render).
    pub fn load_sfz(&mut self, path: impl AsRef<Path>) -> Result<(), Error> {
        let p = path.as_ref();
        let c = CString::new(p.to_string_lossy().as_bytes())
            .map_err(|_| Error::BadPath(p.display().to_string()))?;
        let ok = unsafe { sfizz_load_file(self.raw, c.as_ptr()) };
        if ok {
            Ok(())
        } else {
            Err(Error::LoadFailed(p.display().to_string()))
        }
    }

    /// Loads SFZ text with a virtual path used to resolve relative samples.
    pub fn load_sfz_string(&mut self, virtual_path: &str, text: &str) -> Result<(), Error> {
        let path = CString::new(virtual_path).map_err(|_| Error::BadPath(virtual_path.into()))?;
        let body = CString::new(text).map_err(|_| Error::BadPath("<sfz text>".into()))?;
        let ok = unsafe { sfizz_load_string(self.raw, path.as_ptr(), body.as_ptr()) };
        if ok {
            Ok(())
        } else {
            Err(Error::LoadFailed(virtual_path.into()))
        }
    }

    pub fn set_volume(&mut self, gain: f32) {
        unsafe { sfizz_set_volume(self.raw, gain) };
    }

    /// Queues a note-on at sample offset `delay` inside the next block.
    pub fn note_on(&mut self, note: u8, velocity: u8, delay: usize) {
        unsafe {
            sfizz_send_note_on(self.raw, delay as c_int, note as c_int, velocity as c_int);
        }
    }

    pub fn note_off(&mut self, note: u8, velocity: u8, delay: usize) {
        unsafe {
            sfizz_send_note_off(self.raw, delay as c_int, note as c_int, velocity as c_int);
        }
    }

    /// Queues a MIDI control change at sample offset `delay` inside the next block.
    pub fn send_cc(&mut self, cc: u8, value: u8, delay: usize) {
        unsafe {
            sfizz_send_cc(self.raw, delay as c_int, cc as c_int, value as c_int);
        }
    }

    pub fn all_sound_off(&mut self) {
        unsafe { sfizz_all_sound_off(self.raw) };
    }

    /// Enables sfizz's freewheeling mode (offline rendering). The streaming
    /// sample reader then keeps up with back-to-back render calls.
    pub fn enable_freewheeling(&mut self) {
        unsafe { sfizz_enable_freewheeling(self.raw) };
    }

    pub fn disable_freewheeling(&mut self) {
        unsafe { sfizz_disable_freewheeling(self.raw) };
    }

    /// Renders exactly `left.len()` frames into two non-interleaved channels.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), Error> {
        if left.len() != right.len() || left.len() > self.block_size {
            return Err(Error::BadBlock {
                requested: left.len(),
                block: self.block_size,
            });
        }
        let mut channels = [left.as_mut_ptr(), right.as_mut_ptr()];
        unsafe {
            sfizz_render_block(self.raw, channels.as_mut_ptr(), 2, left.len() as c_int);
        }
        Ok(())
    }

    pub fn active_voices(&self) -> u32 {
        unsafe { sfizz_get_num_active_voices(self.raw).max(0) as u32 }
    }

    pub fn num_regions(&self) -> u32 {
        unsafe { sfizz_get_num_regions(self.raw).max(0) as u32 }
    }

    pub fn as_raw(&self) -> *mut SfizzSynth {
        self.raw
    }
}

impl Drop for Synth {
    fn drop(&mut self) {
        unsafe { sfizz_free(self.raw) };
    }
}

/// Version string recorded by `build.rs` (from `sfizz.pc`), e.g. `1.2.3`.
pub const VERSION: &str = env!("SFIZZ_VERSION");
/// Directory the build linked against.
pub const LIB_DIR: &str = env!("SFIZZ_LIB_DIR");
/// How the library was located: `SFIZZ_PREFIX`, vendored package or `pkg-config`.
pub const LINK_SOURCE: &str = env!("SFIZZ_LINK_SOURCE");
