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

#[cfg(not(target_os = "windows"))]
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

#[cfg(target_os = "windows")]
mod win_loader {
    use super::{Error, SfizzSynth};
    use std::ffi::{c_void, OsString};
    use std::os::raw::{c_char, c_int};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::ptr::null_mut;
    use std::sync::OnceLock;

    const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
    const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExW(
            dw_flags: u32,
            lp_module_name: *const u16,
            ph_module: *mut *mut c_void,
        ) -> i32;
        fn GetModuleFileNameW(h_module: *mut c_void, lp_filename: *mut u16, n_size: u32) -> u32;
        fn LoadLibraryExW(
            lp_lib_file_name: *const u16,
            h_file: *mut c_void,
            dw_flags: u32,
        ) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *const c_void;
        fn GetLastError() -> u32;
    }

    pub(super) struct SfizzApi {
        pub sfizz_create_synth: unsafe extern "C" fn() -> *mut SfizzSynth,
        pub sfizz_free: unsafe extern "C" fn(synth: *mut SfizzSynth),
        pub sfizz_set_sample_rate: unsafe extern "C" fn(synth: *mut SfizzSynth, sample_rate: f32),
        pub sfizz_set_samples_per_block:
            unsafe extern "C" fn(synth: *mut SfizzSynth, samples_per_block: c_int),
        pub sfizz_set_volume: unsafe extern "C" fn(synth: *mut SfizzSynth, volume: f32),
        pub sfizz_load_file:
            unsafe extern "C" fn(synth: *mut SfizzSynth, path: *const c_char) -> bool,
        pub sfizz_load_string: unsafe extern "C" fn(
            synth: *mut SfizzSynth,
            path: *const c_char,
            text: *const c_char,
        ) -> bool,
        pub sfizz_send_note_on: unsafe extern "C" fn(
            synth: *mut SfizzSynth,
            delay: c_int,
            note: c_int,
            velocity: c_int,
        ),
        pub sfizz_send_note_off: unsafe extern "C" fn(
            synth: *mut SfizzSynth,
            delay: c_int,
            note: c_int,
            velocity: c_int,
        ),
        pub sfizz_send_cc: unsafe extern "C" fn(
            synth: *mut SfizzSynth,
            delay: c_int,
            cc_number: c_int,
            cc_value: c_int,
        ),
        pub sfizz_all_sound_off: unsafe extern "C" fn(synth: *mut SfizzSynth),
        pub sfizz_enable_freewheeling: unsafe extern "C" fn(synth: *mut SfizzSynth),
        pub sfizz_disable_freewheeling: unsafe extern "C" fn(synth: *mut SfizzSynth),
        pub sfizz_render_block: unsafe extern "C" fn(
            synth: *mut SfizzSynth,
            channels: *mut *mut f32,
            num_channels: c_int,
            num_frames: c_int,
        ),
        pub sfizz_get_num_active_voices: unsafe extern "C" fn(synth: *mut SfizzSynth) -> c_int,
        pub sfizz_get_num_regions: unsafe extern "C" fn(synth: *mut SfizzSynth) -> c_int,
    }

    static API: OnceLock<Result<SfizzApi, String>> = OnceLock::new();

    pub(super) fn api() -> Result<&'static SfizzApi, Error> {
        API.get_or_init(load_api)
            .as_ref()
            .map_err(|msg| Error::LibraryNotFound(msg.clone()))
    }

    fn module_anchor() {}

    fn current_module_dir() -> Option<PathBuf> {
        let mut hmod: *mut c_void = null_mut();
        let ok = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                    | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                module_anchor as *const () as *const u16,
                &mut hmod,
            )
        };
        if ok == 0 || hmod.is_null() {
            return None;
        }

        let mut cap: usize = 1024;
        loop {
            let mut buf = vec![0u16; cap];
            let len = unsafe { GetModuleFileNameW(hmod, buf.as_mut_ptr(), cap as u32) } as usize;
            if len == 0 {
                return None;
            }
            if len < cap {
                buf.truncate(len);
                let os_path = OsString::from_wide(&buf);
                return PathBuf::from(os_path).parent().map(Path::to_path_buf);
            }
            if cap >= 32768 {
                return None;
            }
            cap = (cap * 2).min(32768);
        }
    }

    fn to_wide_null(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    unsafe fn resolve_symbol<T>(module: *mut c_void, name: &[u8]) -> Result<T, String> {
        let sym = unsafe { GetProcAddress(module, name.as_ptr().cast::<c_char>()) };
        if sym.is_null() {
            let err = unsafe { GetLastError() };
            let label = String::from_utf8_lossy(&name[..name.len().saturating_sub(1)]);
            return Err(format!("missing symbol {label} (GetLastError={err})"));
        }
        Ok(unsafe { std::mem::transmute_copy(&sym) })
    }

    fn resolve_api(module: *mut c_void, source: &str) -> Result<SfizzApi, String> {
        unsafe {
            Ok(SfizzApi {
                sfizz_create_synth: resolve_symbol(module, b"sfizz_create_synth\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_free: resolve_symbol(module, b"sfizz_free\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_set_sample_rate: resolve_symbol(module, b"sfizz_set_sample_rate\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_set_samples_per_block: resolve_symbol(
                    module,
                    b"sfizz_set_samples_per_block\0",
                )
                .map_err(|e| format!("{source}: {e}"))?,
                sfizz_set_volume: resolve_symbol(module, b"sfizz_set_volume\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_load_file: resolve_symbol(module, b"sfizz_load_file\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_load_string: resolve_symbol(module, b"sfizz_load_string\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_send_note_on: resolve_symbol(module, b"sfizz_send_note_on\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_send_note_off: resolve_symbol(module, b"sfizz_send_note_off\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_send_cc: resolve_symbol(module, b"sfizz_send_cc\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_all_sound_off: resolve_symbol(module, b"sfizz_all_sound_off\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_enable_freewheeling: resolve_symbol(module, b"sfizz_enable_freewheeling\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_disable_freewheeling: resolve_symbol(module, b"sfizz_disable_freewheeling\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_render_block: resolve_symbol(module, b"sfizz_render_block\0")
                    .map_err(|e| format!("{source}: {e}"))?,
                sfizz_get_num_active_voices: resolve_symbol(
                    module,
                    b"sfizz_get_num_active_voices\0",
                )
                .map_err(|e| format!("{source}: {e}"))?,
                sfizz_get_num_regions: resolve_symbol(module, b"sfizz_get_num_regions\0")
                    .map_err(|e| format!("{source}: {e}"))?,
            })
        }
    }

    fn load_api() -> Result<SfizzApi, String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        let mut attempts: Vec<String> = Vec::new();

        // 1. Sibling sfizz.dll next to the loaded plugin/binary module.
        if let Some(dir) = current_module_dir() {
            candidates.push(dir.join("sfizz.dll"));
        }

        // 2. Runtime SFIZZ_PREFIX environment variable.
        if let Some(prefix) = std::env::var_os("SFIZZ_PREFIX").filter(|v| !v.is_empty()) {
            let prefix_path = PathBuf::from(prefix);
            candidates.push(prefix_path.join("bin").join("sfizz.dll"));
            candidates.push(prefix_path.join("bin").join("Release").join("sfizz.dll"));
            candidates.push(prefix_path.join("lib").join("sfizz.dll"));
        }

        // 3. Compile-time SFIZZ_DLL_PATH (allows `cargo test` to find sfizz.dll directly).
        if let Some(compile_time_dll) = option_env!("SFIZZ_DLL_PATH").filter(|v| !v.is_empty()) {
            candidates.push(PathBuf::from(compile_time_dll));
        }

        for path in candidates {
            if !path.is_file() {
                attempts.push(format!("{} (not found)", path.display()));
                continue;
            }
            let wide = to_wide_null(&path);
            let module =
                unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
            if module.is_null() {
                let err = unsafe { GetLastError() };
                attempts.push(format!(
                    "{} (LoadLibraryExW failed, GetLastError={err})",
                    path.display()
                ));
                continue;
            }
            return resolve_api(module, &path.display().to_string());
        }

        // 4. Bare "sfizz.dll" via standard Windows DLL search order.
        let bare: Vec<u16> = "sfizz.dll\0".encode_utf16().collect();
        let module = unsafe { LoadLibraryExW(bare.as_ptr(), null_mut(), 0) };
        if !module.is_null() {
            return resolve_api(module, "sfizz.dll");
        }
        let err = unsafe { GetLastError() };
        attempts.push(format!(
            "sfizz.dll (LoadLibraryExW failed, GetLastError={err})"
        ));

        Err(format!(
            "unable to load sfizz.dll; tried: {}",
            attempts.join("; ")
        ))
    }
}

/// Creates a new `sfizz_synth_t` instance.
///
/// # Safety
/// The caller must ensure `sfizz.dll` is loadable and later release the returned
/// pointer with [`sfizz_free`].
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_create_synth() -> *mut SfizzSynth {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_create_synth)() }
}

/// Frees a `sfizz_synth_t` instance created by [`sfizz_create_synth`].
///
/// # Safety
/// `synth` must be null or a valid pointer returned by [`sfizz_create_synth`]
/// that has not already been freed.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_free(synth: *mut SfizzSynth) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_free)(synth) }
}

/// Sets the sample rate on a `sfizz_synth_t`.
///
/// # Safety
/// `synth` must be a valid non-null pointer and not concurrently rendered.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_set_sample_rate(synth: *mut SfizzSynth, sample_rate: f32) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_set_sample_rate)(synth, sample_rate) }
}

/// Sets the maximum block size on a `sfizz_synth_t`.
///
/// # Safety
/// `synth` must be a valid non-null pointer and not concurrently rendered.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_set_samples_per_block(synth: *mut SfizzSynth, samples_per_block: c_int) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_set_samples_per_block)(synth, samples_per_block) }
}

/// Sets the synth output volume in dB.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_set_volume(synth: *mut SfizzSynth, volume: f32) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_set_volume)(synth, volume) }
}

/// Loads an SFZ file from disk into a `sfizz_synth_t`.
///
/// # Safety
/// `synth` must be a valid non-null pointer and `path` must be a valid NUL-terminated C string.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_load_file(synth: *mut SfizzSynth, path: *const c_char) -> bool {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_load_file)(synth, path) }
}

/// Loads an SFZ document from an in-memory string into a `sfizz_synth_t`.
///
/// # Safety
/// `synth` must be a valid non-null pointer; `path` and `text` must be valid NUL-terminated C strings.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_load_string(
    synth: *mut SfizzSynth,
    path: *const c_char,
    text: *const c_char,
) -> bool {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_load_string)(synth, path, text) }
}

/// Sends a MIDI note-on event at sample offset `delay`.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_send_note_on(
    synth: *mut SfizzSynth,
    delay: c_int,
    note: c_int,
    velocity: c_int,
) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_send_note_on)(synth, delay, note, velocity) }
}

/// Sends a MIDI note-off event at sample offset `delay`.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_send_note_off(
    synth: *mut SfizzSynth,
    delay: c_int,
    note: c_int,
    velocity: c_int,
) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_send_note_off)(synth, delay, note, velocity) }
}

/// Sends a MIDI CC event at sample offset `delay`.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_send_cc(
    synth: *mut SfizzSynth,
    delay: c_int,
    cc_number: c_int,
    cc_value: c_int,
) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_send_cc)(synth, delay, cc_number, cc_value) }
}

/// Stops all active voices immediately.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_all_sound_off(synth: *mut SfizzSynth) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_all_sound_off)(synth) }
}

/// Enables freewheeling (offline) rendering mode.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_enable_freewheeling(synth: *mut SfizzSynth) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_enable_freewheeling)(synth) }
}

/// Disables freewheeling (offline) rendering mode.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_disable_freewheeling(synth: *mut SfizzSynth) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_disable_freewheeling)(synth) }
}

/// Renders an audio block into `channels`.
///
/// # Safety
/// `synth` must be a valid non-null pointer, and `channels` must point to
/// `num_channels` mutable buffers of at least `num_frames` `f32` samples each.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_render_block(
    synth: *mut SfizzSynth,
    channels: *mut *mut f32,
    num_channels: c_int,
    num_frames: c_int,
) {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_render_block)(synth, channels, num_channels, num_frames) }
}

/// Returns the number of currently active voices.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_get_num_active_voices(synth: *mut SfizzSynth) -> c_int {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_get_num_active_voices)(synth) }
}

/// Returns the number of loaded SFZ regions.
///
/// # Safety
/// `synth` must be a valid non-null pointer.
#[cfg(target_os = "windows")]
pub unsafe fn sfizz_get_num_regions(synth: *mut SfizzSynth) -> c_int {
    let api = win_loader::api().expect("failed to load sfizz.dll");
    unsafe { (api.sfizz_get_num_regions)(synth) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Dynamic loading of `sfizz.dll` failed on Windows.
    LibraryNotFound(String),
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
            Error::LibraryNotFound(msg) => write!(f, "failed to load sfizz library: {msg}"),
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
    #[cfg(target_os = "windows")]
    api: &'static win_loader::SfizzApi,
}

// The synth can be moved between threads as long as the documented
// control/real-time split is respected; it must not be shared concurrently.
unsafe impl Send for Synth {}

impl Synth {
    /// Creates a synth and configures the render format.
    ///
    /// sfizz defaults to 48 kHz / 1024 frames; both are set explicitly here.
    pub fn new(sample_rate: u32, block_size: usize) -> Result<Self, Error> {
        #[cfg(target_os = "windows")]
        {
            let api = win_loader::api()?;
            let raw = unsafe { (api.sfizz_create_synth)() };
            if raw.is_null() {
                return Err(Error::CreateFailed);
            }
            unsafe {
                (api.sfizz_set_sample_rate)(raw, sample_rate as f32);
                (api.sfizz_set_samples_per_block)(raw, block_size as c_int);
            }
            Ok(Self {
                raw,
                block_size,
                api,
            })
        }

        #[cfg(not(target_os = "windows"))]
        {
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
    }

    pub fn block_size(&self) -> usize {
        self.block_size
    }

    /// Changes the sample rate. Only call when the synth is not being rendered.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_set_sample_rate)(self.raw, sample_rate as f32);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_set_sample_rate(self.raw, sample_rate as f32);
        }
    }

    /// Changes the maximum render block size. Only call when the synth is not
    /// being rendered.
    pub fn set_samples_per_block(&mut self, block_size: usize) {
        self.block_size = block_size;
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_set_samples_per_block)(self.raw, block_size as c_int);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_set_samples_per_block(self.raw, block_size as c_int);
        }
    }

    /// Loads an `.sfz` file (control thread, must not race a render).
    pub fn load_sfz(&mut self, path: impl AsRef<Path>) -> Result<(), Error> {
        let p = path.as_ref();
        let c = CString::new(p.to_string_lossy().as_bytes())
            .map_err(|_| Error::BadPath(p.display().to_string()))?;
        #[cfg(target_os = "windows")]
        let ok = unsafe { (self.api.sfizz_load_file)(self.raw, c.as_ptr()) };
        #[cfg(not(target_os = "windows"))]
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
        #[cfg(target_os = "windows")]
        let ok = unsafe { (self.api.sfizz_load_string)(self.raw, path.as_ptr(), body.as_ptr()) };
        #[cfg(not(target_os = "windows"))]
        let ok = unsafe { sfizz_load_string(self.raw, path.as_ptr(), body.as_ptr()) };
        if ok {
            Ok(())
        } else {
            Err(Error::LoadFailed(virtual_path.into()))
        }
    }

    pub fn set_volume(&mut self, gain: f32) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_set_volume)(self.raw, gain);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_set_volume(self.raw, gain);
        }
    }

    /// Queues a note-on at sample offset `delay` inside the next block.
    pub fn note_on(&mut self, note: u8, velocity: u8, delay: usize) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_send_note_on)(
                self.raw,
                delay as c_int,
                note as c_int,
                velocity as c_int,
            );
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_send_note_on(self.raw, delay as c_int, note as c_int, velocity as c_int);
        }
    }

    pub fn note_off(&mut self, note: u8, velocity: u8, delay: usize) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_send_note_off)(
                self.raw,
                delay as c_int,
                note as c_int,
                velocity as c_int,
            );
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_send_note_off(self.raw, delay as c_int, note as c_int, velocity as c_int);
        }
    }

    /// Queues a MIDI control change at sample offset `delay` inside the next block.
    pub fn send_cc(&mut self, cc: u8, value: u8, delay: usize) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_send_cc)(self.raw, delay as c_int, cc as c_int, value as c_int);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_send_cc(self.raw, delay as c_int, cc as c_int, value as c_int);
        }
    }

    pub fn all_sound_off(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_all_sound_off)(self.raw);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_all_sound_off(self.raw);
        }
    }

    /// Enables sfizz's freewheeling mode (offline rendering). The streaming
    /// sample reader then keeps up with back-to-back render calls.
    pub fn enable_freewheeling(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_enable_freewheeling)(self.raw);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_enable_freewheeling(self.raw);
        }
    }

    pub fn disable_freewheeling(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_disable_freewheeling)(self.raw);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_disable_freewheeling(self.raw);
        }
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
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_render_block)(self.raw, channels.as_mut_ptr(), 2, left.len() as c_int);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_render_block(self.raw, channels.as_mut_ptr(), 2, left.len() as c_int);
        }
        Ok(())
    }

    pub fn active_voices(&self) -> u32 {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_get_num_active_voices)(self.raw).max(0) as u32
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_get_num_active_voices(self.raw).max(0) as u32
        }
    }

    pub fn num_regions(&self) -> u32 {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_get_num_regions)(self.raw).max(0) as u32
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_get_num_regions(self.raw).max(0) as u32
        }
    }

    pub fn as_raw(&self) -> *mut SfizzSynth {
        self.raw
    }
}

impl Drop for Synth {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            (self.api.sfizz_free)(self.raw);
        }
        #[cfg(not(target_os = "windows"))]
        unsafe {
            sfizz_free(self.raw);
        }
    }
}

/// Version string recorded by `build.rs` (from `sfizz.pc`), e.g. `1.2.3`.
pub const VERSION: &str = env!("SFIZZ_VERSION");
/// Directory the build linked against.
pub const LIB_DIR: &str = env!("SFIZZ_LIB_DIR");
/// How the library was located: `SFIZZ_PREFIX`, vendored package or `pkg-config`.
pub const LINK_SOURCE: &str = env!("SFIZZ_LINK_SOURCE");
