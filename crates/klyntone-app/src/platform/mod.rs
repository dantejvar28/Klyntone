//! Small OS-specific helpers used by shared application code.
//!
//! Only the calls that do not exist on every target live here, so `app.rs`
//! keeps a single code path.  On Linux every helper is a thin wrapper around
//! the API the application already used.

use std::io;
use std::path::Path;

/// Creates a directory symbolic link from `source` to `target`.
///
/// Linux uses the Unix `symlink`; Windows uses `symlink_dir`, which requires
/// Developer Mode or the "create symbolic links" privilege.  Callers already
/// report the returned error to the user.
#[cfg(target_os = "linux")]
pub fn symlink_dir(source: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(target_os = "windows")]
pub fn symlink_dir(source: &Path, target: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_dir(source, target)
}
