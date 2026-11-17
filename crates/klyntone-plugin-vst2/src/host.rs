//! Host callback implementation for the VST2 plugin.
//!
//! VST2 calls the host through a bare function pointer, so all context has to be
//! recovered from `AEffect::user`.  The pointer stored there always points at a
//! [`HostState`] owned by [`crate::Vst2Plugin`].  During `VSTPluginMain` no
//! effect exists yet, so a thread-local pointer is used as a fallback.

use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use vst2_sys::{AEffect, LANG_ENGLISH, TimeInfo, host_opcodes, time_info_flags, transport};

/// VST2 version reported to plugins: VST 2.4.
pub(crate) const VST_VERSION: i32 = 2400;
/// Version reported by `audioMasterGetVendorVersion`.
pub(crate) const HOST_VERSION: i32 = 1000;
pub(crate) const HOST_VENDOR: &str = "Klyntone";
pub(crate) const HOST_PRODUCT: &str = "Klyntone Host";

thread_local! {
    /// Host used while `VSTPluginMain` is executing and no AEffect exists yet.
    static ACTIVE_HOST: Cell<*mut HostState> = const { Cell::new(ptr::null_mut()) };
}

/// Mutable state shared between the Rust wrapper and plugin callbacks.
///
/// The struct lives in a `Box`, so its address is stable for the entire life of
/// the plugin.  It is only intended to be touched from the thread that owns the
/// plugin; `Vst2Plugin` is deliberately `!Send` and `!Sync`.
pub(crate) struct HostState {
    pub sample_rate: f32,
    pub block_size: i32,
    pub sample_pos: f64,
    pub tempo: f64,
    pub playing: bool,
    pub num_params: i32,
    pub time_info: TimeInfo,
    pub plugin_dir: Option<CString>,
    pub io_changed: bool,
    pub display_dirty: bool,
    pub last_automate: Option<(i32, f32)>,
}

impl HostState {
    pub(crate) fn new(sample_rate: f32, block_size: i32, plugin_dir: Option<CString>) -> Self {
        Self {
            sample_rate,
            block_size,
            sample_pos: 0.0,
            tempo: 120.0,
            playing: false,
            num_params: 0,
            time_info: TimeInfo {
                sample_pos: 0.0,
                sample_rate: sample_rate as f64,
                nano_seconds: 0.0,
                ppq_pos: 0.0,
                tempo: 120.0,
                bar_start_pos: 0.0,
                cycle_start_pos: 0.0,
                cycle_end_pos: 0.0,
                time_sig_numerator: 4,
                time_sig_denominator: 4,
                smpte_offset: 0,
                smpte_frame_rate: 0,
                samples_to_next_clock: 0,
                flags: 0,
            },
            plugin_dir,
            io_changed: false,
            display_dirty: false,
            last_automate: None,
        }
    }

    /// Recomputes the `VstTimeInfo` snapshot returned by `audioMasterGetTime`.
    pub(crate) fn update_time_info(&mut self) {
        let sample_rate = if self.sample_rate > 0.0 {
            self.sample_rate as f64
        } else {
            44_100.0
        };
        let tempo = if self.tempo.is_finite() && self.tempo > 0.0 {
            self.tempo
        } else {
            120.0
        };
        let samples_per_beat = sample_rate * 60.0 / tempo;
        let ppq_pos = if samples_per_beat > 0.0 {
            self.sample_pos / samples_per_beat
        } else {
            0.0
        };
        let time_sig_numerator = 4;
        let beats_per_bar = time_sig_numerator as f64;
        let bar_start_pos = (ppq_pos / beats_per_bar).floor() * beats_per_bar;

        let info = &mut self.time_info;
        info.sample_pos = self.sample_pos;
        info.sample_rate = sample_rate;
        info.nano_seconds = if sample_rate > 0.0 {
            self.sample_pos / sample_rate * 1_000_000_000.0
        } else {
            0.0
        };
        info.ppq_pos = ppq_pos;
        info.tempo = tempo;
        info.bar_start_pos = bar_start_pos;
        info.cycle_start_pos = bar_start_pos;
        info.cycle_end_pos = bar_start_pos + beats_per_bar;
        info.time_sig_numerator = time_sig_numerator;
        info.time_sig_denominator = 4;
        info.smpte_offset = 0;
        info.smpte_frame_rate = 0;
        info.samples_to_next_clock = 0;
        info.flags = time_info_flags::NANOS_VALID
            | time_info_flags::PPQ_POS_VALID
            | time_info_flags::TEMPO_VALID
            | time_info_flags::BARS_VALID
            | time_info_flags::TIME_SIG_VALID;
        if self.playing {
            info.flags |= transport::PLAYING;
        }
    }
}

/// Installs a host pointer for the duration of a plugin entry-point call.
pub(crate) struct HostScope {
    previous: *mut HostState,
}

impl HostScope {
    pub(crate) fn enter(host: *mut HostState) -> Self {
        let previous = ACTIVE_HOST.with(|cell| cell.replace(host));
        Self { previous }
    }
}

impl Drop for HostScope {
    fn drop(&mut self) {
        ACTIVE_HOST.with(|cell| cell.set(self.previous));
    }
}

/// Returns the host state for a callback.
///
/// Plugins occasionally call the host before returning their `AEffect` (with a
/// null effect pointer), which is handled by [`ACTIVE_HOST`].  Once the effect
/// exists, `AEffect::user` is authoritative.
unsafe fn host_for(effect: *mut AEffect) -> Option<*mut HostState> {
    unsafe {
        if !effect.is_null() {
            let user = (*effect).user as *mut HostState;
            if !user.is_null() {
                return Some(user);
            }
        }
    }
    let active = ACTIVE_HOST.with(Cell::get);
    if active.is_null() { None } else { Some(active) }
}

/// Writes a NUL-terminated string into a host-supplied 64-byte VST2 buffer.
unsafe fn write_c_string(dst: *mut c_void, text: &str) {
    if dst.is_null() {
        return;
    }

    unsafe {
        let bytes = text.as_bytes();
        let len = bytes.len().min(63);
        let dst = dst as *mut u8;
        ptr::copy_nonoverlapping(bytes.as_ptr(), dst, len);
        ptr::write(dst.add(len), 0);
    }
}

/// Host capabilities advertised through `audioMasterCanDo`.
pub(crate) fn can_do(name: &[u8]) -> bool {
    matches!(
        name,
        b"supplyVstEvents"
            | b"receiveVstEvents"
            | b"receiveVstMidiEvent"
            | b"sendVstEvents"
            | b"sendVstMidiEvent"
    )
}

/// The `audioMaster` callback passed to the plugin entry point.
///
/// The body never unwinds across the FFI boundary, even if a helper panics.
pub(crate) extern "C" fn audio_master(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        handle_audio_master(effect, opcode, index, value, ptr, opt)
    }))
    .unwrap_or(0)
}

/// Interior of the host callback.  Caller guarantees a caught panic boundary.
unsafe fn handle_audio_master(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize {
    let host = unsafe { host_for(effect) };

    match opcode {
        host_opcodes::VERSION => VST_VERSION as isize,

        host_opcodes::GET_SAMPLE_RATE => host
            .map(|host| unsafe { (*host).sample_rate.round() as isize })
            .unwrap_or(44_100),

        host_opcodes::GET_BLOCK_SIZE => host
            .map(|host| unsafe { (*host).block_size as isize })
            .unwrap_or(1024),

        host_opcodes::GET_CURRENT_PROCESS_LEVEL => 2,

        // Report replacing semantics because process_replacing is preferred
        // whenever the plugin supports it.
        host_opcodes::WILL_REPLACE_OR_ACCUMULATE => 1,

        host_opcodes::GET_VENDOR_STRING => {
            if ptr.is_null() {
                0
            } else {
                unsafe { write_c_string(ptr, HOST_VENDOR) };
                1
            }
        }

        host_opcodes::GET_PRODUCT_STRING => {
            if ptr.is_null() {
                0
            } else {
                unsafe { write_c_string(ptr, HOST_PRODUCT) };
                1
            }
        }

        host_opcodes::GET_VENDOR_VERSION => HOST_VERSION as isize,

        host_opcodes::CAN_DO => {
            if ptr.is_null() {
                0
            } else {
                let name = unsafe { CStr::from_ptr(ptr as *const c_char) };
                if can_do(name.to_bytes()) { 1 } else { 0 }
            }
        }

        host_opcodes::GET_TIME => match host {
            Some(host) => unsafe {
                (*host).update_time_info();
                ptr::addr_of_mut!((*host).time_info) as isize
            },
            None => 0,
        },

        host_opcodes::GET_LANGUAGE => LANG_ENGLISH as isize,

        host_opcodes::IDLE | host_opcodes::UPDATE_DISPLAY => {
            if let Some(host) = host {
                unsafe {
                    if opcode == host_opcodes::UPDATE_DISPLAY {
                        (*host).display_dirty = true;
                    }
                }
            }
            0
        }

        host_opcodes::IO_CHANGED => {
            if let Some(host) = host {
                unsafe {
                    (*host).io_changed = true;
                }
            }
            0
        }

        host_opcodes::AUTOMATE => {
            if let Some(host) = host {
                unsafe {
                    (*host).last_automate = Some((index, opt));
                }
            }
            0
        }

        host_opcodes::NEED_IDLE => 1,

        host_opcodes::GET_DIRECTORY => match host {
            Some(host) => unsafe {
                (*host)
                    .plugin_dir
                    .as_ref()
                    .map_or(0, |dir| dir.as_ptr() as isize)
            },
            None => 0,
        },

        host_opcodes::GET_INPUT_LATENCY | host_opcodes::GET_OUTPUT_LATENCY => 0,

        host_opcodes::GET_NUM_AUTOMATABLE_PARAMETERS => host
            .map(|host| unsafe { (*host).num_params as isize })
            .unwrap_or(0),

        host_opcodes::GET_PARAMETER_QUANTIZATION | host_opcodes::GET_AUTOMATION_STATE => 0,

        host_opcodes::GET_SPEAKER_ARRANGEMENT
        | host_opcodes::GET_INPUT_SPEAKER_ARRANGEMENT
        | host_opcodes::SET_OUTPUT_SAMPLE_RATE => 0,

        // `value` and `opt` are intentionally unused for the acknowledged
        // opcodes above; keep the binding alive to document the ABI.
        _ => {
            let _ = (value, opt);
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertises_only_supported_capabilities() {
        assert!(can_do(b"supplyVstEvents"));
        assert!(can_do(b"receiveVstEvents"));
        assert!(can_do(b"receiveVstMidiEvent"));
        assert!(can_do(b"sendVstEvents"));
        assert!(can_do(b"sendVstMidiEvent"));
        assert!(!can_do(b"openFileSelector"));
        assert!(!can_do(b""));
    }

    #[test]
    fn time_info_tracks_transport() {
        let mut host = HostState::new(48_000.0, 512, None);
        host.sample_pos = 48_000.0;
        host.tempo = 120.0;
        host.playing = true;
        host.update_time_info();

        assert_eq!(host.time_info.sample_rate, 48_000.0);
        assert!((host.time_info.ppq_pos - 2.0).abs() < 1e-9);
        assert!((host.time_info.tempo - 120.0).abs() < 1e-9);
        assert_ne!(host.time_info.flags & transport::PLAYING, 0);
        assert_ne!(host.time_info.flags & time_info_flags::TEMPO_VALID, 0);
    }
}
