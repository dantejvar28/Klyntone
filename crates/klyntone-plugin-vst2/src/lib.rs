//! A small, safe-ish VST2 host wrapper.
//!
//! The crate loads a native VST2 shared library, validates its `AEffect`, and
//! exposes metadata, parameter control, audio processing, bank/program chunks
//! and the plugin's native editor.
//!
//! # Threading
//!
//! [`Vst2Plugin`] is deliberately **not** `Send` or `Sync`.  VST2 plugins are
//! not generally thread-safe: `processReplacing`, parameter changes and editor
//! calls must be serialised.  Keep the plugin on the audio/plugin thread and
//! send commands to that thread from the UI.  Do not call [`Vst2Plugin::open_editor`]
//! concurrently with processing.
//!
//! # Editor
//!
//! On Linux `open_editor` expects a valid X11 `Window` ID cast to `*mut c_void`.
//! The wrapper does not create a window and does not embed the editor in egui;
//! it only calls `effEditOpen` with the supplied parent.  The caller must keep
//! the parent window alive until [`Vst2Plugin::close_editor`] is called.

mod error;
mod host;
mod midi;

pub use error::Vst2Error;
pub use midi::MidiEvent;

use std::ffi::{CString, c_void};
use std::marker::PhantomData;
use std::path::Path;
use std::ptr;

use libloading::Library;
use vst2_sys::{AEffect, HostCallbackProc, Rect, effect_flags, effect_opcodes, plug_category};

use host::HostState;

const DEFAULT_SAMPLE_RATE: f32 = 44_100.0;
const DEFAULT_BLOCK_SIZE: i32 = 1024;
const MAX_CHUNK_SIZE: usize = 64 * 1024 * 1024;
const MAX_PLUGIN_STRING: usize = 256;
/// VST2 plugins with more channels than this are rejected at process time.
///
/// The limit keeps `process_replacing` allocation-free; 64 channels is well
/// beyond the stereo effects and instruments this host currently targets.
const MAX_CHANNELS: usize = 64;

/// Public metadata reported by a VST2 plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vst2Info {
    /// `effGetEffectName`.
    pub name: String,
    /// `effGetVendorString`.
    pub vendor: String,
    /// `effGetProductString`.
    pub product: String,
    /// Number of automatable parameters.
    pub num_params: i32,
    /// Number of programs reported by `AEffect::numPrograms`.
    ///
    /// Instruments with a single program (for example ZynAddSubFX) must not
    /// receive an initial program change: program 0 is an empty part that
    /// replaces the instrument restored from the project state.
    pub num_programs: i32,
    /// Number of audio input channels.
    pub num_inputs: i32,
    /// Number of audio output channels.
    pub num_outputs: i32,
    /// Raw VST2 `AEffect::flags` value.
    pub flags: i32,
    /// Initial processing latency in samples.
    pub initial_delay: i32,
    /// Best-effort instrument detection (flag, category or zero inputs).
    pub is_instrument: bool,
    /// Whether `effFlagsHasEditor` is set.
    pub has_editor: bool,
}

/// A loaded VST2 plugin instance.
///
/// The instance owns the shared library and must live until it is dropped.
/// `close` is terminal: after it returns, all processing/editor calls fail.
/// Dropping the value performs the same cleanup automatically.
pub struct Vst2Plugin {
    _library: Library,
    effect: *mut AEffect,
    host: Box<HostState>,
    info: Vst2Info,
    opened: bool,
    running: bool,
    closed: bool,
    editor_open: bool,
    editor_rect: Option<EditorRect>,
    /// VST2 plugins are single-threaded.  This marker also makes the type
    /// explicitly `!Send` and `!Sync`.
    _not_send_sync: PhantomData<*mut ()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EditorRect {
    width: i32,
    height: i32,
    top: i32,
    left: i32,
}

type PluginMain = unsafe extern "C" fn(HostCallbackProc) -> *mut AEffect;

impl Vst2Plugin {
    /// Loads a VST2 plugin from a native shared library.
    ///
    /// Searches for `VSTPluginMain` first and then the legacy `main` symbol.
    /// The library is opened with `RTLD_LOCAL`, the effect magic is validated
    /// and `effOpen` is called before this function returns.
    pub fn load(path: &Path) -> Result<Self, Vst2Error> {
        if !path.is_file() {
            return Err(Vst2Error::Io {
                path: path.to_path_buf(),
                source: std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "VST2 plugin path does not exist or is not a file",
                ),
            });
        }

        let canonical = path.canonicalize().map_err(|source| Vst2Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let library = open_library(&canonical).map_err(|source| Vst2Error::Load {
            path: canonical.clone(),
            source,
        })?;
        let entry = load_entry(&library, &canonical)?;

        let plugin_dir = canonical
            .parent()
            .and_then(|dir| CString::new(dir.to_string_lossy().as_bytes()).ok());
        let mut host = Box::new(HostState::new(
            DEFAULT_SAMPLE_RATE,
            DEFAULT_BLOCK_SIZE,
            plugin_dir,
        ));
        let host_ptr: *mut HostState = &mut *host;

        let effect = {
            // Some plugins call audioMasterVersion before returning their
            // AEffect; the thread-local fallback provides host state for that
            // short window.
            let _scope = host::HostScope::enter(host_ptr);
            unsafe { entry(host::audio_master) }
        };

        if effect.is_null() {
            return Err(Vst2Error::InvalidEffect(
                "plugin entry point returned a null AEffect".to_owned(),
            ));
        }

        let magic = unsafe { (*effect).magic };
        if magic != vst2_sys::MAGIC {
            return Err(Vst2Error::InvalidEffect(format!(
                "bad AEffect magic 0x{:08x}, expected 0x{:08x}",
                magic as u32,
                vst2_sys::MAGIC as u32
            )));
        }
        if unsafe { (*effect).dispatcher as usize == 0 } {
            return Err(Vst2Error::InvalidEffect(
                "plugin returned an AEffect with a null dispatcher".to_owned(),
            ));
        }

        unsafe {
            (*effect).user = host_ptr.cast::<c_void>();
            host.num_params = (*effect).num_params;
        }

        let mut plugin = Self {
            _library: library,
            effect,
            host,
            info: Vst2Info {
                name: String::new(),
                vendor: String::new(),
                product: String::new(),
                num_params: 0,
                num_programs: 0,
                num_inputs: 0,
                num_outputs: 0,
                flags: 0,
                initial_delay: 0,
                is_instrument: false,
                has_editor: false,
            },
            opened: false,
            running: false,
            closed: false,
            editor_open: false,
            editor_rect: None,
            _not_send_sync: PhantomData,
        };

        plugin.open()?;
        plugin.info = plugin.read_info()?;
        plugin.host.num_params = plugin.info.num_params;

        tracing::debug!(
            name = %plugin.info.name,
            vendor = %plugin.info.vendor,
            product = %plugin.info.product,
            params = plugin.info.num_params,
            programs = plugin.info.num_programs,
            inputs = plugin.info.num_inputs,
            outputs = plugin.info.num_outputs,
            instrument = plugin.info.is_instrument,
            editor = plugin.info.has_editor,
            "loaded VST2 plugin"
        );

        Ok(plugin)
    }

    /// Returns the metadata snapshot captured at load time.
    pub fn info(&self) -> &Vst2Info {
        &self.info
    }

    /// The Klyntone project-model format tag for this backend.
    pub const fn plugin_format() -> klyntone_core::PluginFormat {
        klyntone_core::PluginFormat::Vst2
    }

    /// Changes the sample rate passed to the plugin.
    pub fn set_sample_rate(&mut self, sample_rate: f32) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::SET_SAMPLE_RATE,
                message: format!("invalid sample rate {sample_rate}"),
            });
        }

        self.host.sample_rate = sample_rate;
        self.host.update_time_info();
        let result = self.dispatch(
            effect_opcodes::SET_SAMPLE_RATE,
            0,
            0,
            ptr::null_mut(),
            sample_rate,
        );
        if result < 0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::SET_SAMPLE_RATE,
                message: format!("plugin returned {result}"),
            });
        }
        Ok(())
    }

    /// Changes the maximum block size passed to the plugin.
    ///
    /// Processing more than this many frames returns [`Vst2Error::Process`].
    pub fn set_block_size(&mut self, block_size: i32) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if block_size <= 0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::SET_BLOCK_SIZE,
                message: format!("invalid block size {block_size}"),
            });
        }

        self.host.block_size = block_size;
        let result = self.dispatch(
            effect_opcodes::SET_BLOCK_SIZE,
            0,
            block_size as isize,
            ptr::null_mut(),
            0.0,
        );
        if result < 0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::SET_BLOCK_SIZE,
                message: format!("plugin returned {result}"),
            });
        }
        Ok(())
    }

    /// Calls `effOpen`.  Loading already opens the plugin, so this is idempotent.
    pub fn open(&mut self) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if self.opened {
            return Ok(());
        }

        let result = self.dispatch(effect_opcodes::OPEN, 0, 0, ptr::null_mut(), 0.0);
        self.opened = true;
        if result < 0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::OPEN,
                message: format!("plugin returned {result}"),
            });
        }
        Ok(())
    }

    /// Calls `effClose` and releases the plugin.  This is terminal.
    pub fn close(&mut self) -> Result<(), Vst2Error> {
        if self.closed {
            return Ok(());
        }

        if self.editor_open {
            let _ = self.close_editor();
        }
        if self.running {
            let _ = self.suspend();
        }

        let result = if self.opened && !self.effect.is_null() {
            let value = self.dispatch(effect_opcodes::CLOSE, 0, 0, ptr::null_mut(), 0.0);
            if value < 0 {
                Err(Vst2Error::Dispatcher {
                    opcode: effect_opcodes::CLOSE,
                    message: format!("plugin returned {value}"),
                })
            } else {
                Ok(())
            }
        } else {
            Ok(())
        };

        self.opened = false;
        self.running = false;
        self.closed = true;
        self.effect = ptr::null_mut();
        result
    }

    /// Calls `effMainsChanged(1)` to start processing.
    pub fn resume(&mut self) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if self.running {
            return Ok(());
        }

        let result = self.dispatch(effect_opcodes::MAINS_CHANGED, 0, 1, ptr::null_mut(), 0.0);
        if result < 0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::MAINS_CHANGED,
                message: format!("plugin returned {result}"),
            });
        }
        self.running = true;
        Ok(())
    }

    /// Asks the plugin to stop processing.  `resume` is required afterwards.
    pub fn suspend(&mut self) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if !self.running {
            return Ok(());
        }

        let result = self.dispatch(effect_opcodes::MAINS_CHANGED, 0, 0, ptr::null_mut(), 0.0);
        self.running = false;
        if result < 0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::MAINS_CHANGED,
                message: format!("plugin returned {result}"),
            });
        }
        Ok(())
    }

    /// Processes one block with replacing semantics.
    ///
    /// `inputs.len()` must equal the plugin's input count and `outputs.len()`
    /// must equal its output count.  Every slice must contain at least `frames`
    /// samples.  The plugin may only write to `outputs`; input and output
    /// buffers (and different output channels) must not overlap.
    ///
    /// At most 64 input and 64 output channels are supported.  The pointer
    /// tables are stack-allocated, so a successful call performs no heap
    /// allocation.
    ///
    /// If the plugin does not support `processReplacing`, its accumulating
    /// `process` callback is used after zeroing the outputs, which gives the
    /// same externally visible result for well-behaved plugins.
    pub fn process_replacing(
        &mut self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        frames: usize,
    ) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if frames == 0 {
            return Ok(());
        }
        if frames > i32::MAX as usize {
            return Err(Vst2Error::Process(format!(
                "block of {frames} frames does not fit into a VST2 i32"
            )));
        }
        let frames_i32 = frames as i32;
        if self.host.block_size > 0 && frames_i32 > self.host.block_size {
            return Err(Vst2Error::Process(format!(
                "block of {frames_i32} frames exceeds configured block size {}",
                self.host.block_size
            )));
        }

        let (num_inputs, num_outputs, flags) = unsafe {
            let effect = &*self.effect;
            (effect.num_inputs, effect.num_outputs, effect.flags)
        };

        if num_inputs < 0 || num_outputs < 0 {
            return Err(Vst2Error::Process(format!(
                "plugin reports invalid channel counts: {num_inputs} in, {num_outputs} out"
            )));
        }
        if inputs.len() != num_inputs as usize {
            return Err(Vst2Error::Process(format!(
                "expected {num_inputs} input slices, got {}",
                inputs.len()
            )));
        }
        if outputs.len() != num_outputs as usize {
            return Err(Vst2Error::Process(format!(
                "expected {num_outputs} output slices, got {}",
                outputs.len()
            )));
        }
        if num_outputs == 0 {
            return Err(Vst2Error::Process("plugin has no audio outputs".to_owned()));
        }
        if num_inputs as usize > MAX_CHANNELS || num_outputs as usize > MAX_CHANNELS {
            return Err(Vst2Error::Process(format!(
                "plugin has {num_inputs} inputs and {num_outputs} outputs; the host supports at most {MAX_CHANNELS} channels"
            )));
        }
        for (channel, input) in inputs.iter().enumerate() {
            if input.len() < frames {
                return Err(Vst2Error::Process(format!(
                    "input channel {channel} has {} frames, need {frames}",
                    input.len()
                )));
            }
        }
        for (channel, output) in outputs.iter().enumerate() {
            if output.len() < frames {
                return Err(Vst2Error::Process(format!(
                    "output channel {channel} has {} frames, need {frames}",
                    output.len()
                )));
            }
        }

        let use_replacing = flags & effect_flags::CAN_REPLACING != 0
            && unsafe { (*self.effect).process_replacing as usize != 0 };
        let has_process = unsafe { (*self.effect).process as usize != 0 };

        if !use_replacing {
            if !has_process {
                return Err(Vst2Error::Process(
                    "plugin exposes neither processReplacing nor process".to_owned(),
                ));
            }
            for output in outputs.iter_mut() {
                output[..frames].fill(0.0);
            }
        }

        let mut input_ptrs = [ptr::null::<f32>(); MAX_CHANNELS];
        let mut output_ptrs = [ptr::null_mut::<f32>(); MAX_CHANNELS];
        for (channel, input) in inputs.iter().enumerate() {
            input_ptrs[channel] = input.as_ptr();
        }
        for (channel, output) in outputs.iter_mut().enumerate() {
            output_ptrs[channel] = output.as_mut_ptr();
        }
        let input_ptr = if inputs.is_empty() {
            ptr::null()
        } else {
            input_ptrs.as_ptr()
        };

        unsafe {
            if use_replacing {
                ((*self.effect).process_replacing)(
                    self.effect,
                    input_ptr,
                    output_ptrs.as_mut_ptr(),
                    frames_i32,
                );
            } else {
                ((*self.effect).process)(
                    self.effect,
                    input_ptr,
                    output_ptrs.as_mut_ptr(),
                    frames_i32,
                );
            }
        }

        self.host.sample_pos += frames as f64;
        Ok(())
    }

    /// Queues MIDI events for the next audio block through `effProcessEvents`.
    ///
    /// Call this immediately before [`Vst2Plugin::process_replacing`] for the
    /// same block.  `delta_frames` values are relative to that block.  The
    /// events are delivered but do not generate audio by themselves.
    ///
    /// Only channel messages are supported.  Plugins that do not implement
    /// `effProcessEvents` simply return zero; that is not treated as an error.
    pub fn process_midi(&mut self, events: &[MidiEvent], frames: usize) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if events.is_empty() {
            return Ok(());
        }
        if frames == 0 {
            return Err(Vst2Error::Process(
                "cannot deliver MIDI events for a zero-frame block".to_owned(),
            ));
        }
        if frames > i32::MAX as usize {
            return Err(Vst2Error::Process(format!(
                "block of {frames} frames does not fit into a VST2 i32"
            )));
        }
        let frames_i32 = frames as i32;
        if self.host.block_size > 0 && frames_i32 > self.host.block_size {
            return Err(Vst2Error::Process(format!(
                "block of {frames_i32} frames exceeds configured block size {}",
                self.host.block_size
            )));
        }

        for (index, event) in events.iter().enumerate() {
            if event.delta_frames >= frames_i32 {
                return Err(Vst2Error::Process(format!(
                    "MIDI event {index} has delta {} outside a {frames_i32}-frame block",
                    event.delta_frames
                )));
            }
        }

        let buffer = midi::EventBuffer::new(events)
            .map_err(|message| Vst2Error::Process(message.to_owned()))?;
        let result = self.dispatch(
            effect_opcodes::PROCESS_EVENTS,
            0,
            0,
            buffer.as_vst_events().cast::<c_void>(),
            0.0,
        );
        if result < 0 {
            return Err(Vst2Error::Dispatcher {
                opcode: effect_opcodes::PROCESS_EVENTS,
                message: format!("plugin returned {result}"),
            });
        }
        Ok(())
    }

    /// Sets a normalised parameter value (`0.0..=1.0` by VST2 convention).
    ///
    /// Out-of-range indices and calls after [`Vst2Plugin::close`] are ignored.
    pub fn set_parameter(&mut self, index: i32, value: f32) {
        if self.ensure_open().is_err() {
            return;
        }
        if index < 0 || index >= self.info.num_params {
            tracing::warn!(
                index,
                params = self.info.num_params,
                "invalid VST2 parameter index"
            );
            return;
        }
        if unsafe { (*self.effect).set_parameter as usize == 0 } {
            tracing::warn!("plugin exposes a null setParameter callback");
            return;
        }
        unsafe {
            ((*self.effect).set_parameter)(self.effect, index, value);
        }
    }

    /// Returns the plugin's current normalised parameter value.
    ///
    /// Out-of-range indices and calls after close return `0.0`.
    pub fn get_parameter(&self, index: i32) -> f32 {
        if self.ensure_open().is_err() {
            return 0.0;
        }
        if index < 0 || index >= self.info.num_params {
            return 0.0;
        }
        if unsafe { (*self.effect).get_parameter as usize == 0 } {
            return 0.0;
        }
        unsafe { ((*self.effect).get_parameter)(self.effect, index) }
    }

    /// Returns the name of a parameter, or an empty string for an invalid index.
    pub fn parameter_name(&self, index: i32) -> String {
        if self.ensure_open().is_err() || index < 0 || index >= self.info.num_params {
            return String::new();
        }
        self.read_plugin_string(effect_opcodes::GET_PARAM_NAME, index)
    }

    /// Number of parameters reported at load time.
    pub fn num_parameters(&self) -> usize {
        self.info.num_params.max(0) as usize
    }

    /// Reads the bank chunk (`effGetChunk` with index 0).
    pub fn get_chunk(&self) -> Result<Vec<u8>, Vst2Error> {
        self.get_chunk_with_index(0)
    }

    /// Reads the program chunk (`effGetChunk` with index 1).
    ///
    /// Some VST2 instruments, including several older Edirol plugins, only
    /// implement program chunks.
    pub fn get_program_chunk(&self) -> Result<Vec<u8>, Vst2Error> {
        self.get_chunk_with_index(1)
    }

    /// Restores a bank chunk (`effSetChunk` with index 0).
    pub fn set_chunk(&mut self, data: &[u8]) -> Result<(), Vst2Error> {
        self.set_chunk_with_index(data, 0)
    }

    /// Restores a program chunk (`effSetChunk` with index 1).
    pub fn set_program_chunk(&mut self, data: &[u8]) -> Result<(), Vst2Error> {
        self.set_chunk_with_index(data, 1)
    }

    /// Opens the plugin's native editor inside an existing X11 window.
    ///
    /// On Linux `parent` must be a valid X11 `Window` (an `unsigned long`/XID)
    /// cast to `*mut c_void`.  A winit `XlibWindowHandle::window` value can be
    /// used directly:
    ///
    /// ```ignore
    /// let window = raw_window_handle.xlib_window_handle.unwrap().window;
    /// plugin.open_editor(window as usize as *mut std::ffi::c_void)?;
    /// ```
    ///
    /// The caller owns the X11 window and must keep it alive until
    /// [`Vst2Plugin::close_editor`].  The editor is not embedded in egui; this
    /// method only forwards the parent handle to `effEditOpen`.
    pub fn open_editor(&mut self, parent: *mut c_void) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if !self.info.has_editor {
            return Err(Vst2Error::Editor(
                "plugin does not advertise an editor".to_owned(),
            ));
        }
        if parent.is_null() {
            return Err(Vst2Error::Editor(
                "editor parent window handle must not be null".to_owned(),
            ));
        }
        if self.editor_open {
            return Ok(());
        }

        let mut rect_ptr: *mut Rect = ptr::null_mut();
        let _ = self.dispatch(
            effect_opcodes::EDIT_GET_RECT,
            0,
            0,
            (&mut rect_ptr as *mut *mut Rect).cast::<c_void>(),
            0.0,
        );
        if !rect_ptr.is_null() {
            let rect = unsafe { *rect_ptr };
            let width = (rect.right as i32 - rect.left as i32).max(0);
            let height = (rect.bottom as i32 - rect.top as i32).max(0);
            self.editor_rect = Some(EditorRect {
                width,
                height,
                top: rect.top as i32,
                left: rect.left as i32,
            });
            tracing::debug!(
                width,
                height,
                top = rect.top,
                left = rect.left,
                "VST2 editor rectangle"
            );
        }

        let result = self.dispatch(effect_opcodes::EDIT_OPEN, 0, 0, parent, 0.0);
        if result == 0 {
            return Err(Vst2Error::Editor(
                "plugin returned failure from effEditOpen".to_owned(),
            ));
        }
        self.editor_open = true;
        Ok(())
    }

    /// Closes the editor if it is open.  This is idempotent.
    pub fn close_editor(&mut self) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if !self.editor_open {
            return Ok(());
        }

        let result = self.dispatch(effect_opcodes::EDIT_CLOSE, 0, 0, ptr::null_mut(), 0.0);
        self.editor_open = false;
        if result < 0 {
            return Err(Vst2Error::Editor(format!(
                "plugin returned {result} from effEditClose"
            )));
        }
        Ok(())
    }

    /// Gives the editor a chance to update.  Call this periodically from the UI
    /// thread while the editor is open.
    pub fn editor_idle(&mut self) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if !self.editor_open {
            return Ok(());
        }

        let result = self.dispatch(effect_opcodes::EDIT_IDLE, 0, 0, ptr::null_mut(), 0.0);
        if result < 0 {
            return Err(Vst2Error::Editor(format!(
                "plugin returned {result} from effEditIdle"
            )));
        }
        Ok(())
    }

    /// Returns the editor's reported width and height, if it provided a rect.
    pub fn editor_size(&self) -> Option<(i32, i32)> {
        self.editor_rect.map(|rect| (rect.width, rect.height))
    }

    /// Whether `open_editor` has been called and not yet closed.
    pub fn is_editor_open(&self) -> bool {
        self.editor_open
    }

    /// Sets the tempo used for `audioMasterGetTime` (beats per minute).
    pub fn set_tempo(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 {
            self.host.tempo = bpm;
            self.host.update_time_info();
        }
    }

    /// Sets the transport playing state returned through `audioMasterGetTime`.
    pub fn set_playing(&mut self, playing: bool) {
        self.host.playing = playing;
        self.host.update_time_info();
    }

    /// Sets the transport position in samples returned through
    /// `audioMasterGetTime`.
    pub fn set_position_samples(&mut self, samples: f64) {
        if samples.is_finite() && samples >= 0.0 {
            self.host.sample_pos = samples;
            self.host.update_time_info();
        }
    }

    /// Current transport position in samples.
    pub fn position_samples(&self) -> f64 {
        self.host.sample_pos
    }

    /// Takes and clears the `audioMasterIOChanged` flag.
    ///
    /// The [`Vst2Info`] snapshot is not updated automatically; hosts that care
    /// about dynamic IO should query or reload the plugin.
    pub fn take_io_changed(&mut self) -> bool {
        std::mem::take(&mut self.host.io_changed)
    }

    /// Takes and clears the `audioMasterUpdateDisplay` flag.
    pub fn take_display_dirty(&mut self) -> bool {
        std::mem::take(&mut self.host.display_dirty)
    }

    /// Last parameter value reported by `audioMasterAutomate`, if any.
    pub fn last_automated_parameter(&self) -> Option<(i32, f32)> {
        self.host.last_automate
    }

    fn ensure_open(&self) -> Result<(), Vst2Error> {
        if self.closed || self.effect.is_null() {
            Err(Vst2Error::Dispatcher {
                opcode: -1,
                message: "plugin is closed".to_owned(),
            })
        } else {
            Ok(())
        }
    }

    fn dispatch(&self, opcode: i32, index: i32, value: isize, ptr: *mut c_void, opt: f32) -> isize {
        debug_assert!(!self.effect.is_null());
        unsafe { ((*self.effect).dispatcher)(self.effect, opcode, index, value, ptr, opt) }
    }

    fn read_plugin_string(&self, opcode: i32, index: i32) -> String {
        let mut buffer = [0u8; MAX_PLUGIN_STRING];
        let _ = self.dispatch(opcode, index, 0, buffer.as_mut_ptr().cast::<c_void>(), 0.0);
        let length = buffer
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(buffer.len());
        String::from_utf8_lossy(&buffer[..length]).into_owned()
    }

    fn read_info(&self) -> Result<Vst2Info, Vst2Error> {
        let (num_params, num_programs, num_inputs, num_outputs, flags, initial_delay) = unsafe {
            let effect = &*self.effect;
            (
                effect.num_params,
                effect.num_programs,
                effect.num_inputs,
                effect.num_outputs,
                effect.flags,
                effect.initial_delay,
            )
        };

        if num_params < 0 || num_programs < 0 || num_inputs < 0 || num_outputs < 0 {
            return Err(Vst2Error::InvalidEffect(format!(
                "negative counts: params={num_params}, programs={num_programs}, inputs={num_inputs}, outputs={num_outputs}"
            )));
        }

        let category = self.dispatch(
            effect_opcodes::GET_PLUG_CATEGORY,
            0,
            0,
            ptr::null_mut(),
            0.0,
        ) as i32;
        let is_instrument = flags & effect_flags::IS_SYNTH != 0
            || category == plug_category::SYNTH
            || category == plug_category::GENERATOR
            || (num_inputs == 0 && num_outputs > 0);

        Ok(Vst2Info {
            name: self.read_plugin_string(effect_opcodes::GET_EFFECT_NAME, 0),
            vendor: self.read_plugin_string(effect_opcodes::GET_VENDOR_STRING, 0),
            product: self.read_plugin_string(effect_opcodes::GET_PRODUCT_STRING, 0),
            num_params,
            num_programs,
            num_inputs,
            num_outputs,
            flags,
            initial_delay,
            is_instrument,
            has_editor: flags & effect_flags::HAS_EDITOR != 0,
        })
    }

    fn get_chunk_with_index(&self, index: i32) -> Result<Vec<u8>, Vst2Error> {
        self.ensure_open()?;

        let mut data_ptr: *mut c_void = ptr::null_mut();
        let size = self.dispatch(
            effect_opcodes::GET_CHUNK,
            index,
            0,
            (&mut data_ptr as *mut *mut c_void).cast::<c_void>(),
            0.0,
        );

        if size <= 0 {
            return Err(Vst2Error::State(format!(
                "effGetChunk(index={index}) returned size {size}"
            )));
        }
        if data_ptr.is_null() {
            return Err(Vst2Error::State(format!(
                "effGetChunk(index={index}) returned a null buffer"
            )));
        }
        let size = usize::try_from(size)
            .map_err(|_| Vst2Error::State("chunk size does not fit usize".to_owned()))?;
        if size > MAX_CHUNK_SIZE {
            return Err(Vst2Error::State(format!(
                "plugin returned an unreasonably large chunk of {size} bytes"
            )));
        }

        let data = unsafe { std::slice::from_raw_parts(data_ptr as *const u8, size) };
        Ok(data.to_vec())
    }

    fn set_chunk_with_index(&mut self, data: &[u8], index: i32) -> Result<(), Vst2Error> {
        self.ensure_open()?;
        if data.is_empty() {
            return Err(Vst2Error::State(
                "refusing to restore an empty VST2 chunk".to_owned(),
            ));
        }

        let mut buffer = data.to_vec();
        let result = self.dispatch(
            effect_opcodes::SET_CHUNK,
            index,
            buffer.len() as isize,
            buffer.as_mut_ptr().cast::<c_void>(),
            0.0,
        );
        if result < 0 {
            return Err(Vst2Error::State(format!(
                "effSetChunk(index={index}) returned {result}"
            )));
        }
        Ok(())
    }
}

impl Drop for Vst2Plugin {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

impl std::fmt::Debug for Vst2Plugin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Vst2Plugin")
            .field("info", &self.info)
            .field("opened", &self.opened)
            .field("running", &self.running)
            .field("closed", &self.closed)
            .field("editor_open", &self.editor_open)
            .finish_non_exhaustive()
    }
}

fn load_entry(library: &Library, path: &Path) -> Result<PluginMain, Vst2Error> {
    match unsafe { library.get::<PluginMain>(b"VSTPluginMain\0") } {
        Ok(symbol) => Ok(*symbol),
        Err(primary) => match unsafe { library.get::<PluginMain>(b"main\0") } {
            Ok(symbol) => Ok(*symbol),
            Err(legacy) => Err(Vst2Error::EntryPoint {
                path: path.to_path_buf(),
                detail: format!("VSTPluginMain: {primary}; main: {legacy}"),
            }),
        },
    }
}

#[cfg(unix)]
fn open_library(path: &Path) -> Result<Library, libloading::Error> {
    let flags = libc::RTLD_NOW | libc::RTLD_LOCAL;
    unsafe { libloading::os::unix::Library::open(Some(path.as_os_str()), flags).map(Library::from) }
}

#[cfg(not(unix))]
fn open_library(path: &Path) -> Result<Library, libloading::Error> {
    unsafe { Library::new(path) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_event_struct_is_public_and_constructible() {
        let event = MidiEvent::new(12, 0x90, 60, 100);
        assert_eq!(event.delta_frames, 12);
        assert_eq!(event.status, 0x90);
        assert_eq!(event.data1, 60);
        assert_eq!(event.data2, 100);
    }
}
