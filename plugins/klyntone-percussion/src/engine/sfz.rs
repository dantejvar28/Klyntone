//! SFZ sample path resolution and asynchronous libsfizz loader.
//!
//! SFZ files are **never parsed on the audio thread**. A dedicated worker
//! thread creates [`sfizz_sys::Synth`], configures sample rate / block size /
//! freewheeling, calls `load_sfz`, and hands the ready synth back over an
//! `mpsc` channel for lock-free installation on the next audio block.
//!
//! If no `kit.sfz` exists on disk, the engine switches cleanly to
//! [`STATUS_DSP_ONLY`] and continues synthesizing Layer B without errors or
//! panics.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use sfizz_sys::Synth;

/// Environment variable overriding the SFZ sample directory (`<dir>/kit.sfz`).
pub const SAMPLES_ENV: &str = "KLYNTONE_PERCUSSION_SAMPLES";

/// SFZ loader has not started yet.
pub const STATUS_EMPTY: u32 = 0;
/// SFZ loader thread is currently parsing `kit.sfz`.
pub const STATUS_LOADING: u32 = 1;
/// `kit.sfz` is loaded and active in Layer A.
pub const STATUS_READY: u32 = 2;
/// No `kit.sfz` found on disk; running Layer B DSP synthesis only.
pub const STATUS_DSP_ONLY: u32 = 3;
/// SFZ loading failed; error message recorded in shared state.
pub const STATUS_ERROR: u32 = 4;

/// Typed representation of the SFZ loader state for UI display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfzStatus {
    Empty,
    Loading,
    Ready,
    DspOnly,
    Error,
}

impl SfzStatus {
    /// Converts a raw atomic status value to [`SfzStatus`].
    pub const fn from_u32(value: u32) -> Self {
        match value {
            STATUS_LOADING => Self::Loading,
            STATUS_READY => Self::Ready,
            STATUS_DSP_ONLY => Self::DspOnly,
            STATUS_ERROR => Self::Error,
            _ => Self::Empty,
        }
    }

    /// Short uppercase label suitable for status pills.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Empty => "EMPTY",
            Self::Loading => "LOADING",
            Self::Ready => "READY",
            Self::DspOnly => "DSP ONLY",
            Self::Error => "ERROR",
        }
    }
}

/// Locates `kit.sfz` in priority order:
/// 1. `$KLYNTONE_PERCUSSION_SAMPLES/kit.sfz`
/// 2. `<module_dir>/../Resources/samples/kit.sfz`
/// 3. `<exe_dir>/samples/kit.sfz`
pub fn locate_kit_sfz() -> Option<PathBuf> {
    let env_dir = std::env::var_os(SAMPLES_ENV);
    let module_dir = current_module_dir();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    resolve_kit_sfz_with(
        env_dir.as_deref(),
        module_dir.as_deref(),
        exe_dir.as_deref(),
    )
}

fn resolve_kit_sfz_with(
    env_dir: Option<&OsStr>,
    module_dir: Option<&Path>,
    exe_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(dir) = env_dir.filter(|v| !v.is_empty()) {
        let base = Path::new(dir);
        let candidate = base.join("kit.sfz");
        if candidate.is_file() {
            return Some(candidate);
        }
        if base.is_file() && base.extension().and_then(|e| e.to_str()) == Some("sfz") {
            return Some(base.to_path_buf());
        }
    }

    if let Some(dir) = module_dir {
        let candidate = match dir.parent() {
            Some(parent) => parent.join("Resources").join("samples").join("kit.sfz"),
            None => dir
                .join("..")
                .join("Resources")
                .join("samples")
                .join("kit.sfz"),
        };
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Some(dir) = exe_dir {
        let candidate = dir.join("samples").join("kit.sfz");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn current_module_dir() -> Option<PathBuf> {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::ptr::null_mut;

    const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
    const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleExW(
            dw_flags: u32,
            lp_module_name: *const u16,
            ph_module: *mut *mut c_void,
        ) -> i32;
        fn GetModuleFileNameW(h_module: *mut c_void, lp_filename: *mut u16, n_size: u32) -> u32;
    }

    fn module_anchor() {}

    let mut hmod: *mut c_void = null_mut();
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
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

#[cfg(target_os = "linux")]
fn current_module_dir() -> Option<PathBuf> {
    fn module_anchor() {}
    let addr = module_anchor as *const () as usize;

    if let Ok(maps) = std::fs::read_to_string("/proc/self/maps")
        && let Some(path) = parse_proc_maps_for_address(&maps, addr)
        && let Some(parent) = path.parent()
    {
        return Some(parent.to_path_buf());
    }

    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn current_module_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

#[cfg(any(test, target_os = "linux"))]
fn parse_proc_maps_for_address(maps: &str, addr: usize) -> Option<PathBuf> {
    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let range = parts.next()?;
        let (start_hex, end_hex) = range.split_once('-')?;
        let Ok(start) = usize::from_str_radix(start_hex, 16) else {
            continue;
        };
        let Ok(end) = usize::from_str_radix(end_hex, 16) else {
            continue;
        };
        if addr < start || addr >= end {
            continue;
        }
        // Skip perms, offset, dev, inode (4 tokens), leaving pathname if present.
        let _perms = parts.next();
        let _offset = parts.next();
        let _dev = parts.next();
        let _inode = parts.next();
        let Some(first_path_token) = parts.next() else {
            continue;
        };
        if let Some(byte_idx) = line.find(first_path_token) {
            let pathname = line[byte_idx..].trim();
            if !pathname.is_empty() && !pathname.starts_with('[') {
                return Some(PathBuf::from(pathname));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Async worker & SFZ host state
// ---------------------------------------------------------------------------

/// Shared status atomics for SFZ loading.
pub struct SfzStatusTrackers {
    pub status: AtomicU32,
    pub requested_generation: AtomicU64,
    error: Mutex<Option<String>>,
}

impl Default for SfzStatusTrackers {
    fn default() -> Self {
        Self {
            status: AtomicU32::new(STATUS_EMPTY),
            requested_generation: AtomicU64::new(0),
            error: Mutex::new(None),
        }
    }
}

impl SfzStatusTrackers {
    pub fn status(&self) -> u32 {
        self.status.load(Ordering::Relaxed)
    }

    pub fn set_status(&self, status: u32) {
        self.status.store(status, Ordering::Relaxed);
    }

    pub fn set_error(&self, message: impl Into<String>) {
        if let Ok(mut slot) = self.error.lock() {
            *slot = Some(message.into());
        }
        self.set_status(STATUS_ERROR);
    }

    pub fn clear_error(&self) {
        if let Ok(mut slot) = self.error.lock() {
            *slot = None;
        }
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|slot| slot.clone())
    }
}

enum WorkerMsg {
    Load {
        generation: u64,
        path: PathBuf,
        sample_rate: u32,
        block_size: usize,
        freewheeling: bool,
    },
    Dispose(Synth),
}

struct LoadOutcome {
    generation: u64,
    path: PathBuf,
    sample_rate: u32,
    block_size: usize,
    synth: Option<Synth>,
    error: Option<String>,
}

struct SfzLoader {
    tx: Option<Sender<WorkerMsg>>,
    rx: Receiver<LoadOutcome>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for SfzLoader {
    fn drop(&mut self) {
        // Close the input channel first so the worker exits cleanly once any
        // in-flight Load / Dispose finishes.
        drop(self.tx.take());
        // Join the worker thread so no thread remains alive holding a `Synth`
        // or running past `dlclose`.
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        // Drain any remaining outcomes so no finished `Synth` sits buffered
        // inside the channel.
        while self.rx.try_recv().is_ok() {}
    }
}

impl SfzLoader {
    fn spawn(trackers: Arc<SfzStatusTrackers>) -> Option<Self> {
        let (load_tx, load_rx) = channel::<WorkerMsg>();
        let (result_tx, result_rx) = channel::<LoadOutcome>();
        let thread_trackers = Arc::clone(&trackers);

        let spawned = std::thread::Builder::new()
            .name("klyntone-perc-sfz".into())
            .spawn(move || {
                while let Ok(message) = load_rx.recv() {
                    match message {
                        WorkerMsg::Load {
                            generation,
                            path,
                            sample_rate,
                            block_size,
                            freewheeling,
                        } => {
                            let result = Synth::new(sample_rate.max(1), block_size.max(1))
                                .map_err(|e| e.to_string())
                                .and_then(|mut synth| {
                                    if freewheeling {
                                        synth.enable_freewheeling();
                                    }
                                    synth.load_sfz(&path).map_err(|e| e.to_string())?;
                                    Ok(synth)
                                });

                            match result {
                                Ok(synth) => {
                                    let _ = result_tx.send(LoadOutcome {
                                        generation,
                                        path,
                                        sample_rate,
                                        block_size,
                                        synth: Some(synth),
                                        error: None,
                                    });
                                }
                                Err(err) => {
                                    if thread_trackers.requested_generation.load(Ordering::Acquire)
                                        == generation
                                    {
                                        thread_trackers.set_error(err.clone());
                                    }
                                    let _ = result_tx.send(LoadOutcome {
                                        generation,
                                        path,
                                        sample_rate,
                                        block_size,
                                        synth: None,
                                        error: Some(err),
                                    });
                                }
                            }
                        }
                        WorkerMsg::Dispose(synth) => drop(synth),
                    }
                }
            });

        match spawned {
            Ok(handle) => Some(Self {
                tx: Some(load_tx),
                rx: result_rx,
                handle: Some(handle),
            }),
            Err(err) => {
                trackers.set_error(format!("could not spawn SFZ loader thread: {err}"));
                None
            }
        }
    }
}

/// Maps `kit_tune` (`-12.0..=12.0` semitones) to MIDI CC 20 (`0..=127`, `64` = `0 st`).
#[inline]
pub fn kit_tune_to_cc20(tune_st: f32) -> u8 {
    let st = if tune_st.is_finite() {
        tune_st.clamp(-12.0, 12.0)
    } else {
        0.0
    };
    if st <= 0.0 {
        ((st + 12.0) / 12.0 * 64.0).round().clamp(0.0, 64.0) as u8
    } else {
        (64.0 + (st / 12.0) * 63.0).round().clamp(64.0, 127.0) as u8
    }
}

/// Maps `kit_tone` (`0.0..=1.0`) exponentially to the SFZ low-pass cutoff
/// (`400..=18000 Hz`) and encodes it as MIDI CC 74 (`0..=127`).
#[inline]
pub fn kit_tone_to_cc74(tone: f32) -> u8 {
    let t = if tone.is_finite() {
        tone.clamp(0.0, 1.0)
    } else {
        0.85
    };
    let cutoff_hz = 400.0 * (18_000.0_f32 / 400.0).powf(t);
    let norm = ((cutoff_hz - 400.0) / 17_600.0).clamp(0.0, 1.0);
    (norm * 127.0).round().clamp(0.0, 127.0) as u8
}

/// Manages Layer A (`sfizz_sys::Synth`) lifecycle, async loading, and rendering.
pub struct SfzLayer {
    trackers: Arc<SfzStatusTrackers>,
    // Declare `synth` before `loader` so the active `Synth` drops before
    // `loader` drops and joins its worker thread.
    synth: Option<Synth>,
    loader: Option<SfzLoader>,
    sample_rate: f32,
    block_size: usize,
    requested_generation: u64,
    loaded_generation: u64,
    last_requested_path: Option<PathBuf>,
    freewheeling: bool,
    cc20_tune: u8,
    cc74_tone: u8,
}

impl SfzLayer {
    /// Creates a new SFZ layer bound to shared status trackers.
    pub fn new(trackers: Arc<SfzStatusTrackers>) -> Self {
        Self {
            trackers,
            synth: None,
            loader: None,
            sample_rate: 48_000.0,
            block_size: 512,
            requested_generation: 0,
            loaded_generation: 0,
            last_requested_path: None,
            freewheeling: false,
            cc20_tune: 64,
            cc74_tone: kit_tone_to_cc74(0.85),
        }
    }

    /// Configures audio format and ensures the worker thread is spawned.
    pub fn prepare(&mut self, sample_rate: f32, block_size: usize) {
        let new_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let new_block = block_size.clamp(1, 65_536);
        let format_changed =
            (new_rate - self.sample_rate).abs() > 0.5 || new_block != self.block_size;

        self.sample_rate = new_rate;
        self.block_size = new_block;

        if let Some(synth) = &mut self.synth {
            synth.set_sample_rate(self.sample_rate as u32);
            synth.set_samples_per_block(self.block_size);
        }

        if self.loader.is_none() {
            self.loader = SfzLoader::spawn(Arc::clone(&self.trackers));
        }

        if format_changed && let Some(path) = self.last_requested_path.clone() {
            self.request_load(path);
        }
    }

    /// Discovers `kit.sfz` on disk and queues an async load, or enters
    /// [`STATUS_DSP_ONLY`] if no SFZ kit is present.
    pub fn discover_and_load(&mut self) {
        if let Some(path) = locate_kit_sfz() {
            self.request_load(path);
        } else {
            self.trackers.clear_error();
            self.trackers.set_status(STATUS_DSP_ONLY);
        }
    }

    /// Queues an asynchronous SFZ load on the worker thread.
    pub fn request_load(&mut self, path: impl Into<PathBuf>) -> u64 {
        if self.loader.is_none() {
            self.loader = SfzLoader::spawn(Arc::clone(&self.trackers));
        }

        let path = path.into();
        self.last_requested_path = Some(path.clone());

        let generation = self.requested_generation.wrapping_add(1);
        self.requested_generation = generation;
        self.trackers
            .requested_generation
            .store(generation, Ordering::Release);
        self.trackers.clear_error();
        self.trackers.set_status(STATUS_LOADING);

        if let Some(loader) = &self.loader {
            let msg = WorkerMsg::Load {
                generation,
                path,
                sample_rate: self.sample_rate as u32,
                block_size: self.block_size,
                freewheeling: self.freewheeling,
            };
            if loader.tx.as_ref().is_none_or(|tx| tx.send(msg).is_err()) {
                self.trackers.set_error("SFZ loader thread is gone");
            }
        } else {
            self.trackers
                .set_error("SFZ loader thread could not be started");
        }

        generation
    }

    /// Synchronous SFZ load for tests (`enable_freewheeling()` is called before
    /// `load_sfz()` so offline test renders do not cut out).
    #[cfg(test)]
    pub fn load_sfz_blocking(&mut self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        let mut synth =
            Synth::new(self.sample_rate as u32, self.block_size).map_err(|e| e.to_string())?;
        synth.enable_freewheeling();
        synth.load_sfz(path).map_err(|e| e.to_string())?;
        synth.send_cc(20, self.cc20_tune, 0);
        synth.send_cc(74, self.cc74_tone, 0);
        self.freewheeling = true;
        self.last_requested_path = Some(path.to_path_buf());

        if let Some(old) = self.synth.replace(synth) {
            self.dispose(old);
        }
        self.requested_generation = self.requested_generation.wrapping_add(1);
        self.loaded_generation = self.requested_generation;
        self.trackers
            .requested_generation
            .store(self.loaded_generation, Ordering::Release);
        self.trackers.clear_error();
        self.trackers.set_status(STATUS_READY);
        Ok(())
    }

    /// Polls completed async loads without blocking.
    pub fn poll_loads(&mut self) {
        while let Some(loader) = &self.loader {
            match loader.rx.try_recv() {
                Ok(outcome) => self.install_outcome(outcome),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.trackers.status() == STATUS_LOADING {
                        self.trackers.set_error("SFZ loader thread disconnected");
                    }
                    break;
                }
            }
        }
    }

    fn install_outcome(&mut self, outcome: LoadOutcome) {
        if outcome.error.is_some() {
            return;
        }
        let Some(mut synth) = outcome.synth else {
            return;
        };

        if outcome.generation < self.loaded_generation {
            self.dispose(synth);
            return;
        }

        if outcome.sample_rate != self.sample_rate as u32 || outcome.block_size != self.block_size {
            if outcome.generation == self.requested_generation {
                self.dispose(synth);
                self.request_load(outcome.path);
            } else {
                self.dispose(synth);
            }
            return;
        }

        if self.freewheeling {
            synth.enable_freewheeling();
        } else {
            synth.disable_freewheeling();
        }
        synth.send_cc(20, self.cc20_tune, 0);
        synth.send_cc(74, self.cc74_tone, 0);

        if let Some(old) = self.synth.replace(synth) {
            self.dispose(old);
        }
        self.loaded_generation = outcome.generation;
        self.trackers.set_status(STATUS_READY);
    }

    fn dispose(&mut self, synth: Synth) {
        if let Some(tx) = self.loader.as_ref().and_then(|loader| loader.tx.as_ref()) {
            let _ = tx.send(WorkerMsg::Dispose(synth));
        } else {
            drop(synth);
        }
    }

    pub fn set_freewheeling(&mut self, enabled: bool) {
        self.freewheeling = enabled;
        if let Some(synth) = &mut self.synth {
            if enabled {
                synth.enable_freewheeling();
            } else {
                synth.disable_freewheeling();
            }
        }
    }

    pub fn note_on(&mut self, note: u8, velocity: u8, delay: usize) {
        if let Some(synth) = &mut self.synth {
            synth.note_on(note, velocity, delay);
        }
    }

    pub fn note_off(&mut self, note: u8, velocity: u8, delay: usize) {
        if let Some(synth) = &mut self.synth {
            synth.note_off(note, velocity, delay);
        }
    }

    pub fn send_cc(&mut self, cc: u8, value: u8, delay: usize) {
        match cc {
            20 => self.cc20_tune = value,
            74 => self.cc74_tone = value,
            _ => {}
        }
        if let Some(synth) = &mut self.synth {
            synth.send_cc(cc, value, delay);
        }
    }

    pub fn all_sound_off(&mut self) {
        if let Some(synth) = &mut self.synth {
            synth.all_sound_off();
        }
    }

    pub fn active_voices(&self) -> u32 {
        self.synth.as_ref().map_or(0, Synth::active_voices)
    }

    pub fn is_ready(&self) -> bool {
        self.synth.is_some() && self.trackers.status() == STATUS_READY
    }

    /// Renders stereo Layer A audio into `left` and `right` (which must be
    /// pre-zeroed or overwritten).
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
        if let Some(synth) = &mut self.synth
            && synth.render(left, right).is_err()
        {
            synth.all_sound_off();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "klyntone_perc_sfz_test_{label}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sample_path_resolution_respects_priority_order() {
        let root = unique_temp_dir("priority");
        let env_dir = root.join("env_samples");
        let module_dir = root.join("bundle/Contents/x86_64-linux");
        let resources_samples = root.join("bundle/Contents/Resources/samples");
        let exe_dir = root.join("exe_bin");
        let exe_samples = exe_dir.join("samples");

        fs::create_dir_all(&env_dir).unwrap();
        fs::create_dir_all(&module_dir).unwrap();
        fs::create_dir_all(&resources_samples).unwrap();
        fs::create_dir_all(&exe_samples).unwrap();

        let env_sfz = env_dir.join("kit.sfz");
        let res_sfz = resources_samples.join("kit.sfz");
        let exe_sfz = exe_samples.join("kit.sfz");
        fs::write(&env_sfz, "<region> sample=a.wav\n").unwrap();
        fs::write(&res_sfz, "<region> sample=b.wav\n").unwrap();
        fs::write(&exe_sfz, "<region> sample=c.wav\n").unwrap();

        let env_os = OsString::from(env_dir.as_os_str());
        assert_eq!(
            resolve_kit_sfz_with(Some(&env_os), Some(&module_dir), Some(&exe_dir)),
            Some(env_sfz)
        );
        assert_eq!(
            resolve_kit_sfz_with(None, Some(&module_dir), Some(&exe_dir)),
            Some(res_sfz)
        );
        assert_eq!(
            resolve_kit_sfz_with(None, None, Some(&exe_dir)),
            Some(exe_sfz)
        );
        assert_eq!(resolve_kit_sfz_with(None, None, None), None);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn proc_maps_parser_extracts_matching_module_path() {
        let fake_maps = "\
55aa0000-55aa1000 r-xp 00000000 08:01 123 /tmp/Klyntone Percussion.vst3/Contents/x86_64-linux/Klyntone Percussion.so
55aa1000-55aa2000 rw-p 00001000 08:01 123 [heap]
";
        let resolved = parse_proc_maps_for_address(fake_maps, 0x55aa_0420);
        assert_eq!(
            resolved,
            Some(PathBuf::from(
                "/tmp/Klyntone Percussion.vst3/Contents/x86_64-linux/Klyntone Percussion.so"
            ))
        );
        assert_eq!(parse_proc_maps_for_address(fake_maps, 0x55aa_1100), None);
    }

    fn write_tiny_wav(path: &Path) {
        let sample_rate = 48_000u32;
        let frames = 256usize;
        let data_size = (frames * 2) as u32;
        let riff_size = 36 + data_size;
        let mut bytes = Vec::with_capacity(44 + frames * 2);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&riff_size.to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());
        for i in 0..frames {
            let sample = ((i as f32 / 32.0) * std::f32::consts::TAU).sin() * 0.5;
            let pcm = (sample * i16::MAX as f32) as i16;
            bytes.extend_from_slice(&pcm.to_le_bytes());
        }
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn rapid_prepare_async_load_and_immediate_drop_joins_worker_cleanly() {
        let root = unique_temp_dir("rapid_drop");
        let wav_path = root.join("hit.wav");
        let sfz_path = root.join("kit.sfz");
        write_tiny_wav(&wav_path);
        fs::write(&sfz_path, "<region> sample=hit.wav key=36\n").unwrap();

        for _ in 0..4 {
            let shared = crate::engine::SharedState::new();
            let mut engine = crate::engine::PercussionEngine::new(shared);
            engine.prepare(48_000.0, 512);
            engine.request_sfz_load(&sfz_path);
            engine.prepare(44_100.0, 256);
            drop(engine);

            let trackers = Arc::new(SfzStatusTrackers::default());
            let mut layer = SfzLayer::new(trackers);
            layer.prepare(48_000.0, 256);
            layer.request_load(&sfz_path);
            layer.request_load(&sfz_path);
            drop(layer);
        }

        // Also exercise dropping SfzLoader when a finished LoadOutcome is
        // still buffered in `rx` and has not been polled.
        let trackers = Arc::new(SfzStatusTrackers::default());
        let mut layer = SfzLayer::new(trackers);
        layer.prepare(48_000.0, 256);
        layer.request_load(&sfz_path);
        std::thread::sleep(std::time::Duration::from_millis(50));
        drop(layer);

        let _ = fs::remove_dir_all(&root);
    }
}
