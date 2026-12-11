//! Opt-in diagnostic: writes a minidump when the UI thread stops responding.
//!
//! Windows reports short freezes as `AppHangTransient` without keeping a dump,
//! so the stack that was blocked is lost.  With `KLYNTONE_HANG_DUMP=1` a
//! watchdog thread watches a heartbeat that the UI thread updates every frame
//! and, if it goes stale, saves a minidump (stacks, modules, thread data) to
//! `%LOCALAPPDATA%\klyntone\hangs\`.  Nothing runs unless the variable is set.
//!
//! The UI also runs the native plugin editors, so a freeze here freezes them.
//!
//! Optional tuning: `KLYNTONE_HANG_DUMP_SECS` (default 3, minimum 1).

use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_STALL_SECS: u64 = 3;
/// A pathological loop must not fill the disk.
const MAX_DUMPS_PER_RUN: u32 = 3;
const POLL_INTERVAL: Duration = Duration::from_millis(250);

// MINIDUMP_TYPE flags: unloaded modules, process/thread data (TEB, stack
// bounds) and thread info.  Stacks are included by every minidump.
const DUMP_FLAGS: u32 = 0x0000_0020 | 0x0000_0100 | 0x0000_1000;

#[link(name = "dbghelp")]
unsafe extern "system" {
    fn MiniDumpWriteDump(
        process: *mut c_void,
        process_id: u32,
        file: *mut c_void,
        dump_type: u32,
        exception: *const c_void,
        user_streams: *const c_void,
        callback: *const c_void,
    ) -> i32;
}

unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
}

/// Milliseconds since `epoch()` at the last UI frame; 0 until the first one.
static HEARTBEAT_MS: AtomicU64 = AtomicU64::new(0);

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn now_ms() -> u64 {
    // +1 so a beat in the first millisecond is still distinguishable from 0.
    epoch().elapsed().as_millis() as u64 + 1
}

/// Called by the UI thread once per frame.  Two relaxed atomic ops.
pub fn beat() {
    HEARTBEAT_MS.store(now_ms(), Ordering::Relaxed);
}

/// Starts the watchdog thread when `KLYNTONE_HANG_DUMP` is set.
pub fn start_if_enabled() {
    if std::env::var_os("KLYNTONE_HANG_DUMP").is_none() {
        return;
    }
    let stall = Duration::from_secs(
        std::env::var("KLYNTONE_HANG_DUMP_SECS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(DEFAULT_STALL_SECS)
            .max(1),
    );
    let Some(directory) = dump_directory() else {
        tracing::warn!("KLYNTONE_HANG_DUMP set but %LOCALAPPDATA% is unavailable");
        return;
    };
    let _ = epoch();
    let spawned = std::thread::Builder::new()
        .name("klyntone-hang-watchdog".to_string())
        .spawn(move || watch(stall, directory));
    match spawned {
        Ok(_) => tracing::info!(
            seconds = stall.as_secs(),
            "hang watchdog on: dumps go to %LOCALAPPDATA%\\klyntone\\hangs"
        ),
        Err(error) => tracing::warn!(%error, "could not start the hang watchdog"),
    }
}

fn dump_directory() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("klyntone").join("hangs"))
}

fn watch(stall: Duration, directory: PathBuf) {
    let stall_ms = stall.as_millis() as u64;
    let mut dumps = 0u32;
    // Beat value for which a dump was already written, so one freeze produces
    // one dump no matter how long it lasts.
    let mut dumped_for = 0u64;
    loop {
        std::thread::sleep(POLL_INTERVAL);
        let last = HEARTBEAT_MS.load(Ordering::Relaxed);
        if last == 0 || last == dumped_for {
            continue;
        }
        if now_ms().saturating_sub(last) < stall_ms {
            continue;
        }
        if dumps >= MAX_DUMPS_PER_RUN {
            return;
        }
        dumped_for = last;
        dumps += 1;
        match write_dump(&directory) {
            Ok(path) => tracing::warn!(
                path = %path.display(),
                "UI thread unresponsive for {}s: minidump saved",
                stall.as_secs()
            ),
            Err(error) => tracing::warn!(%error, "UI thread unresponsive; minidump failed"),
        }
    }
}

fn write_dump(directory: &std::path::Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let path = directory.join(format!("ui-hang-{stamp}.dmp"));
    let file = std::fs::File::create(&path).map_err(|error| error.to_string())?;
    // SAFETY: the handle stays valid for the call (`file` outlives it); the
    // optional parameters are null, which the API allows.
    let ok = unsafe {
        MiniDumpWriteDump(
            GetCurrentProcess(),
            std::process::id(),
            file.as_raw_handle(),
            DUMP_FLAGS,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if ok == 0 {
        return Err(format!(
            "MiniDumpWriteDump: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_readable_minidump() {
        let directory =
            std::env::temp_dir().join(format!("klyntone-hang-test-{}", std::process::id()));
        let path = write_dump(&directory).expect("minidump should be written");
        let bytes = std::fs::read(&path).unwrap();
        // "MDMP" signature of a minidump.
        assert_eq!(&bytes[..4], b"MDMP");
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn beat_moves_the_heartbeat_off_zero() {
        beat();
        assert!(HEARTBEAT_MS.load(Ordering::Relaxed) > 0);
    }
}
