//! Keeps VST3 plugin DLLs mapped for the whole process lifetime.
//!
//! Plugins built with nice-plug create a hidden window for their event loop
//! whose window procedure lives in the plugin DLL, and nothing destroys it when
//! the plugin is dropped.  If the host then unloads the DLL, that window
//! outlives its code: the next `WM_ACTIVATEAPP` calls a dangling window
//! procedure, which can by then point into *another* plugin that the loader
//! mapped over the freed range (observed: Klyntone Fracture unloaded, Klyntone
//! Noctyra loaded on top, crash in `user32` on activation).
//!
//! Pinning the module makes `FreeLibrary` a no-op for it, so those windows
//! always keep valid code behind them.  It is a deliberate, bounded leak: one
//! mapping per distinct plugin file.

use std::path::{Path, PathBuf};

/// Resolves a `.vst3` path (single file or bundle directory) to the DLL that
/// `LoadLibrary` will actually map.
pub fn vst3_binary(path: &Path) -> PathBuf {
    if path.is_dir() {
        if let Some(stem) = path.file_stem() {
            let mut binary = path.join("Contents").join("x86_64-win").join(stem);
            binary.set_extension("vst3");
            return binary;
        }
    }
    path.to_path_buf()
}

/// Pins the plugin module in memory.  Returns `true` when it is pinned.
///
/// Best effort: failures are logged and ignored, since the plugin may still
/// load and work normally.  A no-op outside Windows.
#[cfg(windows)]
pub fn pin_vst3_module(path: &Path) -> bool {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const GET_MODULE_HANDLE_EX_FLAG_PIN: u32 = 0x0000_0001;

    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
    }

    let binary = vst3_binary(path);
    let wide: Vec<u16> = binary
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: `wide` is NUL-terminated and outlives both calls.  The extra
    // `LoadLibraryW` reference is intentionally never released.
    unsafe {
        if LoadLibraryW(wide.as_ptr()).is_null() {
            tracing::debug!(path = %binary.display(), "could not load VST3 module to pin it");
            return false;
        }
        let mut module: *mut c_void = std::ptr::null_mut();
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN, wide.as_ptr(), &mut module) == 0 {
            tracing::debug!(path = %binary.display(), "could not pin VST3 module");
            return false;
        }
    }
    true
}

#[cfg(not(windows))]
pub fn pin_vst3_module(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_resolves_to_inner_binary() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("Demo.vst3");
        std::fs::create_dir_all(&bundle).unwrap();
        assert_eq!(
            vst3_binary(&bundle),
            bundle.join("Contents").join("x86_64-win").join("Demo.vst3")
        );
    }

    #[test]
    fn plain_file_is_returned_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Demo.vst3");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(vst3_binary(&file), file);
    }
}
