//! Realtime orchestral engine built on libsfizz.
//!
//! # Threading and preset loading
//!
//! SFZ files are **never parsed on the audio thread**. A dedicated loader thread
//! receives [`WorkerMsg::Load`] requests, creates the synth, configures it with
//! the host sample rate/block size and loads the SFZ. The finished [`Synth`] is
//! sent back through an `mpsc` channel and installed at the start of the next
//! render block with a `try_recv()` (no blocking, no allocation).
//!
//! The previous synth keeps playing until the new one is ready, so switching
//! presets may produce a small click/cut when the swap happens. This is the
//! documented v1 trade-off: loading is fully off the audio thread and the
//! render loop never blocks. The old synth is handed back to the loader thread
//! to be dropped there; if that channel is gone it is dropped in place (only in
//! the unlikely case where the loader thread died).
//!
//! UI keyswitch/macro events reach the engine through a small lock-free SPSC
//! ring buffer ([`SharedState`]'s command ring). It is safe to call from the
//! editor while the audio thread drains it.
//!
//! A preset change calls `mpsc::Sender::send()` from the audio thread. That can
//! allocate a small queue node (it never blocks and never parses the SFZ), so a
//! preset switch may glitch but the render loop keeps its deadline.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use sfizz_sys::Synth;

/// Default number of voices advertised by the editor. libsfizz manages its own
/// voice pool; this is only used for the "voices / max" readout.
pub const MAX_VOICES: u32 = 128;

pub const STATUS_EMPTY: u32 = 0;
pub const STATUS_LOADING: u32 = 1;
pub const STATUS_READY: u32 = 2;
pub const STATUS_ERROR: u32 = 3;

// ---------------------------------------------------------------------------
// UI -> audio command ring
// ---------------------------------------------------------------------------

const CMD_RING_CAPACITY: usize = 256;
const CMD_EMPTY: u64 = u64::MAX;

const CMD_NOTE_ON: u64 = 0;
const CMD_NOTE_OFF: u64 = 1;
const CMD_ALL_SOUND_OFF: u64 = 2;
const CMD_CC: u64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiCommand {
    NoteOn { note: u8, velocity: u8, delay: u16 },
    NoteOff { note: u8, velocity: u8, delay: u16 },
    AllSoundOff,
    Cc { cc: u8, value: u8, delay: u16 },
}

impl UiCommand {
    fn encode(self) -> u64 {
        let (kind, a, b, delay) = match self {
            UiCommand::NoteOn {
                note,
                velocity,
                delay,
            } => (CMD_NOTE_ON, note, velocity, delay),
            UiCommand::NoteOff {
                note,
                velocity,
                delay,
            } => (CMD_NOTE_OFF, note, velocity, delay),
            UiCommand::AllSoundOff => (CMD_ALL_SOUND_OFF, 0, 0, 0),
            UiCommand::Cc { cc, value, delay } => (CMD_CC, cc, value, delay),
        };
        (delay as u64) << 24 | (b as u64) << 16 | (a as u64) << 8 | (kind & 0xFF)
    }

    fn decode(value: u64) -> Option<Self> {
        if value == CMD_EMPTY {
            return None;
        }
        let kind = value & 0xFF;
        let a = ((value >> 8) & 0xFF) as u8;
        let b = ((value >> 16) & 0xFF) as u8;
        let delay = ((value >> 24) & 0xFFFF) as u16;
        match kind {
            CMD_NOTE_ON => Some(UiCommand::NoteOn {
                note: a,
                velocity: b,
                delay,
            }),
            CMD_NOTE_OFF => Some(UiCommand::NoteOff {
                note: a,
                velocity: b,
                delay,
            }),
            CMD_ALL_SOUND_OFF => Some(UiCommand::AllSoundOff),
            CMD_CC => Some(UiCommand::Cc {
                cc: a,
                value: b,
                delay,
            }),
            _ => None,
        }
    }
}

/// Single-producer / single-consumer ring. The editor is the only producer.
pub struct CommandRing {
    slots: [AtomicU64; CMD_RING_CAPACITY],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl CommandRing {
    fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| AtomicU64::new(CMD_EMPTY)),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Pushes a command. Returns `false` only when the ring is full.
    pub fn push(&self, command: UiCommand) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= CMD_RING_CAPACITY {
            return false;
        }
        self.slots[head % CMD_RING_CAPACITY].store(command.encode(), Ordering::Release);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// Pops a command from the audio thread. Allocation-free and non-blocking.
    pub fn pop(&self) -> Option<UiCommand> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return None;
        }
        let value = self.slots[tail % CMD_RING_CAPACITY].swap(CMD_EMPTY, Ordering::AcqRel);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        UiCommand::decode(value)
    }
}

// ---------------------------------------------------------------------------
// Shared state with the editor
// ---------------------------------------------------------------------------

/// State shared between the audio thread, the loader thread and the editor.
pub struct SharedState {
    pub active_voices: AtomicU32,
    /// CPU usage as `f32::to_bits`, percent of the realtime budget.
    pub cpu_percent: AtomicU32,
    /// Last block peak as `f32::to_bits`, linear gain. Kept as the maximum of
    /// the two channels for compatibility; new code should use the per-channel
    /// values below.
    pub peak: AtomicU32,
    /// Last block peak of the left channel (`f32::to_bits`, linear gain).
    pub peak_left: AtomicU32,
    /// Last block peak of the right channel (`f32::to_bits`, linear gain).
    pub peak_right: AtomicU32,
    pub status: AtomicU32,
    /// Generation of the most recently requested load.
    pub requested_generation: AtomicU64,
    /// Host sample rate as `f32::to_bits`.
    pub sample_rate: AtomicU32,
    pub block_size: AtomicU32,
    /// Last loader error. Only written by the loader thread / engine swap.
    error: Mutex<Option<String>>,
    pub commands: CommandRing,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            active_voices: AtomicU32::new(0),
            cpu_percent: AtomicU32::new(0.0f32.to_bits()),
            peak: AtomicU32::new(0.0f32.to_bits()),
            peak_left: AtomicU32::new(0.0f32.to_bits()),
            peak_right: AtomicU32::new(0.0f32.to_bits()),
            status: AtomicU32::new(STATUS_EMPTY),
            requested_generation: AtomicU64::new(0),
            sample_rate: AtomicU32::new(48_000.0f32.to_bits()),
            block_size: AtomicU32::new(512),
            error: Mutex::new(None),
            commands: CommandRing::new(),
        }
    }
}

impl SharedState {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_active_voices(&self, voices: u32) {
        self.active_voices.store(voices, Ordering::Relaxed);
    }

    pub fn set_cpu_percent(&self, percent: f32) {
        self.cpu_percent
            .store(percent.clamp(0.0, 999.0).to_bits(), Ordering::Relaxed);
    }

    pub fn cpu_percent(&self) -> f32 {
        f32::from_bits(self.cpu_percent.load(Ordering::Relaxed))
    }

    pub fn set_peak(&self, peak: f32) {
        self.set_peaks(peak, peak);
    }

    /// Stores independent left/right peaks and keeps `peak` as their maximum.
    pub fn set_peaks(&self, left: f32, right: f32) {
        let left = left.clamp(0.0, 16.0);
        let right = right.clamp(0.0, 16.0);
        self.peak_left.store(left.to_bits(), Ordering::Relaxed);
        self.peak_right.store(right.to_bits(), Ordering::Relaxed);
        self.peak
            .store(left.max(right).to_bits(), Ordering::Relaxed);
    }

    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }

    pub fn peak_left(&self) -> f32 {
        f32::from_bits(self.peak_left.load(Ordering::Relaxed))
    }

    pub fn peak_right(&self) -> f32 {
        f32::from_bits(self.peak_right.load(Ordering::Relaxed))
    }

    pub fn status(&self) -> u32 {
        self.status.load(Ordering::Relaxed)
    }

    pub fn set_status(&self, status: u32) {
        self.status.store(status, Ordering::Relaxed);
    }

    pub fn set_error(&self, error: impl Into<String>) {
        if let Ok(mut slot) = self.error.lock() {
            *slot = Some(error.into());
        }
        self.set_status(STATUS_ERROR);
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|slot| slot.clone())
    }

    pub fn sample_rate(&self) -> f32 {
        f32::from_bits(self.sample_rate.load(Ordering::Relaxed))
    }

    pub fn block_size(&self) -> usize {
        self.block_size.load(Ordering::Relaxed) as usize
    }

    /// Queues a keyswitch note-on from the editor.
    pub fn send_note_on(&self, note: u8, velocity: u8, delay: u16) -> bool {
        self.commands.push(UiCommand::NoteOn {
            note,
            velocity,
            delay,
        })
    }

    pub fn send_note_off(&self, note: u8, velocity: u8, delay: u16) -> bool {
        self.commands.push(UiCommand::NoteOff {
            note,
            velocity,
            delay,
        })
    }

    pub fn send_cc(&self, cc: u8, value: u8, delay: u16) -> bool {
        self.commands.push(UiCommand::Cc { cc, value, delay })
    }

    pub fn all_sound_off(&self) -> bool {
        self.commands.push(UiCommand::AllSoundOff)
    }
}

// ---------------------------------------------------------------------------
// Loader thread
// ---------------------------------------------------------------------------

enum WorkerMsg {
    Load {
        generation: u64,
        path: PathBuf,
        sample_rate: u32,
        block_size: usize,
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

struct Loader {
    tx: Sender<WorkerMsg>,
    rx: Receiver<LoadOutcome>,
}

impl Loader {
    fn spawn(shared: Arc<SharedState>) -> Option<Self> {
        let (load_tx, load_rx) = channel::<WorkerMsg>();
        let (result_tx, result_rx) = channel::<LoadOutcome>();
        let thread_shared = shared.clone();

        let spawned = std::thread::Builder::new()
            .name("klyntone-sfz-loader".into())
            .spawn(move || {
                while let Ok(message) = load_rx.recv() {
                    match message {
                        WorkerMsg::Load {
                            generation,
                            path,
                            sample_rate,
                            block_size,
                        } => {
                            let result = Synth::new(sample_rate.max(1), block_size.max(1))
                                .map_err(|error| error.to_string())
                                .and_then(|mut synth| {
                                    synth.load_sfz(&path).map_err(|error| error.to_string())?;
                                    Ok(synth)
                                });

                            match result {
                                Ok(synth) => {
                                    // Status is only advanced when the audio
                                    // thread actually installs the synth; this
                                    // keeps the UI honest during the swap.
                                    let _ = result_tx.send(LoadOutcome {
                                        generation,
                                        path,
                                        sample_rate,
                                        block_size,
                                        synth: Some(synth),
                                        error: None,
                                    });
                                }
                                Err(error) => {
                                    if thread_shared.requested_generation.load(Ordering::Acquire)
                                        == generation
                                    {
                                        thread_shared.set_error(error.clone());
                                    }
                                    let _ = result_tx.send(LoadOutcome {
                                        generation,
                                        path,
                                        sample_rate,
                                        block_size,
                                        synth: None,
                                        error: Some(error),
                                    });
                                }
                            }
                        }
                        WorkerMsg::Dispose(synth) => drop(synth),
                    }
                }
            });

        match spawned {
            Ok(_) => Some(Self {
                tx: load_tx,
                rx: result_rx,
            }),
            Err(error) => {
                shared.set_error(format!("could not spawn SFZ loader thread: {error}"));
                None
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Synthetic room/hall reverb
// ---------------------------------------------------------------------------

// Freeverb-style base delays at 44.1 kHz. The room uses them as-is; the hall
// stretches them. Both reverbs are stereo (the right channel is offset).
const COMB_DELAYS: [usize; 4] = [1116, 1188, 1277, 1356];
const ALLPASS_DELAYS: [usize; 2] = [556, 441];
const STEREO_SPREAD: usize = 23;

struct Comb {
    buffer: Vec<f32>,
    index: usize,
    filter_store: f32,
    feedback: f32,
    damp: f32,
}

impl Comb {
    fn new(length: usize, feedback: f32, damp: f32) -> Self {
        Self {
            buffer: vec![0.0; length.max(1)],
            index: 0,
            filter_store: 0.0,
            feedback,
            damp,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let output = self.buffer[self.index];
        self.filter_store = output * (1.0 - self.damp) + self.filter_store * self.damp;
        self.buffer[self.index] = input + self.filter_store * self.feedback;
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
        output
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
        self.filter_store = 0.0;
    }
}

struct Allpass {
    buffer: Vec<f32>,
    index: usize,
    feedback: f32,
}

impl Allpass {
    fn new(length: usize, feedback: f32) -> Self {
        Self {
            buffer: vec![0.0; length.max(1)],
            index: 0,
            feedback,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buffer[self.index];
        let output = -input + buffered;
        self.buffer[self.index] = input + buffered * self.feedback;
        self.index += 1;
        if self.index >= self.buffer.len() {
            self.index = 0;
        }
        output
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.index = 0;
    }
}

/// Small preallocated stereo reverb. It is not a real microphone model: it is a
/// synthetic room/hall send used by the CLOSE/ROOM/HALL mixer controls.
struct Reverb {
    combs_left: Vec<Comb>,
    combs_right: Vec<Comb>,
    allpass_left: Vec<Allpass>,
    allpass_right: Vec<Allpass>,
    output_gain: f32,
}

impl Reverb {
    fn new(sample_rate: f32, delay_scale: f32, feedback: f32, damp: f32, output_gain: f32) -> Self {
        let rate_scale = sample_rate.max(8_000.0) / 44_100.0;
        let length = |delay: usize, extra: usize| {
            ((delay as f32 * rate_scale * delay_scale) as usize + extra).max(1)
        };

        Self {
            combs_left: COMB_DELAYS
                .iter()
                .map(|&delay| Comb::new(length(delay, 0), feedback, damp))
                .collect(),
            combs_right: COMB_DELAYS
                .iter()
                .map(|&delay| Comb::new(length(delay, STEREO_SPREAD), feedback, damp))
                .collect(),
            allpass_left: ALLPASS_DELAYS
                .iter()
                .map(|&delay| Allpass::new(length(delay, 0), 0.5))
                .collect(),
            allpass_right: ALLPASS_DELAYS
                .iter()
                .map(|&delay| Allpass::new(length(delay, STEREO_SPREAD), 0.5))
                .collect(),
            output_gain,
        }
    }

    fn room(sample_rate: f32) -> Self {
        Self::new(sample_rate, 1.0, 0.74, 0.30, 0.55)
    }

    fn hall(sample_rate: f32) -> Self {
        Self::new(sample_rate, 1.55, 0.86, 0.25, 0.45)
    }

    #[inline]
    fn process(&mut self, input_left: f32, input_right: f32) -> (f32, f32) {
        let mut left = 0.0;
        for comb in &mut self.combs_left {
            left += comb.process(input_left);
        }
        left /= self.combs_left.len() as f32;
        for allpass in &mut self.allpass_left {
            left = allpass.process(left);
        }

        let mut right = 0.0;
        for comb in &mut self.combs_right {
            right += comb.process(input_right);
        }
        right /= self.combs_right.len() as f32;
        for allpass in &mut self.allpass_right {
            right = allpass.process(right);
        }

        (left * self.output_gain, right * self.output_gain)
    }

    fn clear(&mut self) {
        for comb in self
            .combs_left
            .iter_mut()
            .chain(self.combs_right.iter_mut())
        {
            comb.clear();
        }
        for allpass in self
            .allpass_left
            .iter_mut()
            .chain(self.allpass_right.iter_mut())
        {
            allpass.clear();
        }
    }
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

/// Owns the active synth, the loader thread and the scratch buffers.
pub struct OrchestraEngine {
    shared: Arc<SharedState>,
    loader: Option<Loader>,
    synth: Option<Synth>,
    sample_rate: f32,
    block_size: usize,
    scratch_left: Vec<f32>,
    scratch_right: Vec<f32>,
    requested_generation: u64,
    loaded_generation: u64,
    last_requested_path: Option<PathBuf>,
    freewheeling: bool,
    room: Reverb,
    hall: Reverb,
    reverb_rate: f32,
    mic_close: f32,
    mic_room: f32,
    mic_hall: f32,
    mic_close_target: f32,
    mic_room_target: f32,
    mic_hall_target: f32,
    mic_coef: f32,
}

impl OrchestraEngine {
    pub fn new(shared: Arc<SharedState>) -> Self {
        Self {
            shared,
            loader: None,
            synth: None,
            sample_rate: 48_000.0,
            block_size: 512,
            scratch_left: vec![0.0; 512],
            scratch_right: vec![0.0; 512],
            requested_generation: 0,
            loaded_generation: 0,
            last_requested_path: None,
            freewheeling: false,
            room: Reverb::room(48_000.0),
            hall: Reverb::hall(48_000.0),
            reverb_rate: 48_000.0,
            mic_close: 1.0,
            mic_room: 0.0,
            mic_hall: 0.0,
            mic_close_target: 1.0,
            mic_room_target: 0.0,
            mic_hall_target: 0.0,
            mic_coef: 0.001,
        }
    }

    /// Configures sample rate and maximum block size. Called from `activate()`,
    /// so this is allowed to allocate. The loader thread is spawned here (never
    /// from `process()`).
    pub fn prepare(&mut self, sample_rate: f32, block_size: usize) {
        let new_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let new_block = block_size.max(1).min(65_536);
        let format_changed =
            (new_rate - self.sample_rate).abs() > 0.5 || new_block != self.block_size;
        self.sample_rate = new_rate;
        self.block_size = new_block;
        self.scratch_left.resize(self.block_size, 0.0);
        self.scratch_right.resize(self.block_size, 0.0);

        if (self.sample_rate - self.reverb_rate).abs() > 0.5 {
            self.room = Reverb::room(self.sample_rate);
            self.hall = Reverb::hall(self.sample_rate);
            self.reverb_rate = self.sample_rate;
        }
        // One-pole smoothing for the mixer controls, ~20 ms.
        self.mic_coef = 1.0 - (-1.0 / (0.020 * self.sample_rate.max(1.0))).exp();

        self.shared
            .sample_rate
            .store(self.sample_rate.to_bits(), Ordering::Relaxed);
        self.shared
            .block_size
            .store(self.block_size as u32, Ordering::Relaxed);

        if let Some(synth) = &mut self.synth {
            synth.set_sample_rate(self.sample_rate as u32);
            synth.set_samples_per_block(self.block_size);
        }

        if self.loader.is_none() {
            self.loader = Loader::spawn(self.shared.clone());
        }

        // A sample rate/block change invalidates any in-flight load. Keep the
        // current synth playable at the new rate until the reload finishes.
        if format_changed {
            if let Some(path) = self.last_requested_path.clone() {
                self.request_load(path);
            }
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Sets the synthetic mixer. `close` is the dry level; `room` and `hall`
    /// are send levels into two preallocated reverbs. These are not real
    /// microphone positions: Sonatina exposes a single perspective, so the
    /// editor labels this mix as synthetic.
    pub fn set_mic_mix(&mut self, close: f32, room: f32, hall: f32) {
        self.mic_close_target = close.clamp(0.0, 1.0);
        self.mic_room_target = room.clamp(0.0, 1.0);
        self.mic_hall_target = hall.clamp(0.0, 1.0);
        // Pulling a control fully down mutes it immediately; otherwise the
        // one-pole smoother would keep a tiny residual signal around.
        if self.mic_close_target == 0.0 {
            self.mic_close = 0.0;
        }
        if self.mic_room_target == 0.0 {
            self.mic_room = 0.0;
        }
        if self.mic_hall_target == 0.0 {
            self.mic_hall = 0.0;
        }
    }

    /// Enables sfizz's freewheeling mode for offline renders. Without this the
    /// background sample reader cannot keep up with a host that renders blocks
    /// back to back and long samples may cut out after the preload buffer.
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

    #[cfg(test)]
    pub fn block_size(&self) -> usize {
        self.block_size
    }

    /// Requests an asynchronous SFZ load. Safe to call from the audio thread:
    /// it only sends a message and updates atomics.
    pub fn request_load(&mut self, path: impl Into<PathBuf>) -> u64 {
        if self.loader.is_none() {
            // Normally the loader is created in `prepare()`.
            self.loader = Loader::spawn(self.shared.clone());
        }
        let path = path.into();
        self.last_requested_path = Some(path.clone());

        let generation = self.requested_generation.wrapping_add(1);
        self.requested_generation = generation;
        self.shared
            .requested_generation
            .store(generation, Ordering::Release);
        self.shared.set_status(STATUS_LOADING);

        if let Some(loader) = &self.loader {
            let message = WorkerMsg::Load {
                generation,
                path,
                sample_rate: self.sample_rate as u32,
                block_size: self.block_size,
            };
            if loader.tx.send(message).is_err() {
                self.shared.set_error("SFZ loader thread is gone");
            }
        } else {
            self.shared
                .set_error("SFZ loader thread could not be started");
        }

        generation
    }

    /// Synchronous load used by tests. Production loading always goes through
    /// the loader thread so `process()` never parses an SFZ.
    #[cfg(test)]
    pub fn load_sfz_blocking(&mut self, path: impl AsRef<std::path::Path>) -> Result<(), String> {
        let path = path.as_ref();
        let mut synth = Synth::new(self.sample_rate as u32, self.block_size)
            .map_err(|error| error.to_string())?;
        if self.freewheeling {
            synth.enable_freewheeling();
        }
        synth.load_sfz(path).map_err(|error| error.to_string())?;
        self.last_requested_path = Some(path.to_path_buf());
        self.install_now(synth);
        Ok(())
    }

    #[cfg(test)]
    fn install_now(&mut self, synth: Synth) {
        if let Some(old) = self.synth.replace(synth) {
            self.dispose(old);
        }
        self.requested_generation = self.requested_generation.wrapping_add(1);
        self.loaded_generation = self.requested_generation;
        self.shared
            .requested_generation
            .store(self.loaded_generation, Ordering::Release);
        self.shared.set_status(STATUS_READY);
    }

    /// Installs completed loads. Call at the start of every block. Uses
    /// `try_recv()` so it never waits for the loader thread.
    pub fn poll_loads(&mut self) {
        loop {
            let outcome = match &self.loader {
                Some(loader) => loader.rx.try_recv(),
                None => break,
            };

            match outcome {
                Ok(outcome) => self.install_outcome(outcome),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.shared.status() == STATUS_LOADING {
                        self.shared.set_error("SFZ loader thread disconnected");
                    }
                    break;
                }
            }
        }
    }

    fn install_outcome(&mut self, outcome: LoadOutcome) {
        // Failed loads are reported by the loader thread (which can take the
        // error mutex); the audio thread only has to ignore the outcome.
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

        // The host may have reactivated the plugin while this load was in
        // flight. Preset reloads are cheap compared to rendering at the wrong
        // sample rate, so reload with the current format.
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
        }
        if let Some(old) = self.synth.replace(synth) {
            self.dispose(old);
        }
        self.loaded_generation = outcome.generation;
        self.shared.set_status(STATUS_READY);
    }

    fn dispose(&mut self, synth: Synth) {
        if let Some(loader) = &self.loader {
            // The loader thread owns the old synth from here on.
            let _ = loader.tx.send(WorkerMsg::Dispose(synth));
            return;
        }
        // Loader gone: dropping here is the only option. This should not happen
        // during normal operation.
        drop(synth);
    }

    /// Drains keyswitch/CC commands queued by the editor.
    pub fn drain_ui_commands(&mut self) {
        while let Some(command) = self.shared.commands.pop() {
            match command {
                UiCommand::NoteOn {
                    note,
                    velocity,
                    delay,
                } => self.note_on(note, velocity, delay as usize),
                UiCommand::NoteOff {
                    note,
                    velocity,
                    delay,
                } => self.note_off(note, velocity, delay as usize),
                UiCommand::AllSoundOff => self.all_sound_off(),
                UiCommand::Cc { cc, value, delay } => self.send_cc(cc, value, delay as usize),
            }
        }
    }

    fn clamp_delay(&self, delay: usize) -> usize {
        delay.min(self.block_size.saturating_sub(1))
    }

    pub fn note_on(&mut self, note: u8, velocity: u8, delay: usize) {
        let delay = self.clamp_delay(delay);
        if let Some(synth) = &mut self.synth {
            synth.note_on(note, velocity, delay);
        }
    }

    pub fn note_off(&mut self, note: u8, velocity: u8, delay: usize) {
        let delay = self.clamp_delay(delay);
        if let Some(synth) = &mut self.synth {
            synth.note_off(note, velocity, delay);
        }
    }

    pub fn send_cc(&mut self, cc: u8, value: u8, delay: usize) {
        let delay = self.clamp_delay(delay);
        if let Some(synth) = &mut self.synth {
            synth.send_cc(cc, value, delay);
        }
    }

    pub fn all_sound_off(&mut self) {
        if let Some(synth) = &mut self.synth {
            synth.all_sound_off();
        }
    }

    #[cfg(test)]
    pub fn status_ready(&self) -> bool {
        self.shared.status() == STATUS_READY && self.synth.is_some()
    }

    pub fn active_voices(&self) -> u32 {
        self.synth.as_ref().map_or(0, Synth::active_voices)
    }

    /// Renders `left.len()` frames into the two output slices, applies a linear
    /// gain, zeroes/sanitizes the result and returns the block peak.
    ///
    /// The host guarantees buffers no larger than `max_buffer_size`, which is
    /// what `prepare()` configures. The loop still chunks defensively so an
    /// unexpectedly large buffer can never call `render()` out of range.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32], gain: f32) -> f32 {
        let frames = left.len().min(right.len());
        let mut offset = 0;
        let mut peak_left = 0.0f32;
        let mut peak_right = 0.0f32;

        while offset < frames {
            let chunk = (frames - offset).min(self.block_size.max(1));
            let scratch_left = &mut self.scratch_left[..chunk];
            let scratch_right = &mut self.scratch_right[..chunk];
            scratch_left.fill(0.0);
            scratch_right.fill(0.0);

            if let Some(synth) = &mut self.synth {
                if synth.render(scratch_left, scratch_right).is_err() {
                    synth.all_sound_off();
                }
            }

            for index in 0..chunk {
                // Smooth the mixer controls per sample to avoid zipper noise
                // when a fader is dragged.
                self.mic_close += (self.mic_close_target - self.mic_close) * self.mic_coef;
                self.mic_room += (self.mic_room_target - self.mic_room) * self.mic_coef;
                self.mic_hall += (self.mic_hall_target - self.mic_hall) * self.mic_coef;

                let dry_left = scratch_left[index];
                let dry_right = scratch_right[index];
                let (room_left, room_right) = self.room.process(dry_left, dry_right);
                let (hall_left, hall_right) = self.hall.process(dry_left, dry_right);

                let mixed_left = dry_left * self.mic_close
                    + room_left * self.mic_room
                    + hall_left * self.mic_hall;
                let mixed_right = dry_right * self.mic_close
                    + room_right * self.mic_room
                    + hall_right * self.mic_hall;

                let l = sanitize(mixed_left * gain).clamp(-1.0, 1.0);
                let r = sanitize(mixed_right * gain).clamp(-1.0, 1.0);
                left[offset + index] = l;
                right[offset + index] = r;
                peak_left = peak_left.max(l.abs());
                peak_right = peak_right.max(r.abs());
            }

            offset += chunk;
        }

        if left.len() > frames {
            left[frames..].fill(0.0);
        }
        if right.len() > frames {
            right[frames..].fill(0.0);
        }

        self.shared.set_peaks(peak_left, peak_right);
        self.shared.set_active_voices(self.active_voices());
        peak_left.max(peak_right)
    }

    /// Clears any queued partial buffers. Used by tests and by `reset()`.
    pub fn clear(&mut self) {
        self.scratch_left.fill(0.0);
        self.scratch_right.fill(0.0);
        self.room.clear();
        self.hall.clear();
        self.all_sound_off();
    }
}

fn sanitize(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_sfz() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/demo.sfz")
    }

    fn test_engine() -> OrchestraEngine {
        let shared = SharedState::new();
        let mut engine = OrchestraEngine::new(shared);
        engine.prepare(48_000.0, 512);
        engine.set_freewheeling(true);
        engine
            .load_sfz_blocking(fixture_sfz())
            .expect("fixture SFZ must load");
        engine
    }

    fn render_seconds(engine: &mut OrchestraEngine, seconds: f32, gain: f32) -> (f32, f64) {
        let block = engine.block_size();
        let blocks = (seconds * 48_000.0 / block as f32).ceil() as usize;
        let mut left = vec![0.0; block];
        let mut right = vec![0.0; block];
        let mut peak = 0.0f32;
        let mut sum_sq = 0.0f64;
        for _ in 0..blocks {
            let block_peak = engine.render(&mut left, &mut right, gain);
            peak = peak.max(block_peak);
            for sample in left.iter().chain(right.iter()) {
                sum_sq += (*sample as f64) * (*sample as f64);
            }
        }
        let rms = (sum_sq / (blocks * block * 2) as f64).sqrt();
        (peak, rms)
    }

    #[test]
    fn note_on_renders_non_silent_audio_from_fixture() {
        let mut engine = test_engine();
        engine.note_on(60, 100, 0);
        let (peak, rms) = render_seconds(&mut engine, 0.1, 1.0);
        assert!(peak > 0.01, "expected audible output, peak={peak}");
        assert!(rms > 1e-4, "expected non-silent RMS, rms={rms}");
        assert!(engine.active_voices() > 0);
    }

    #[test]
    fn note_off_and_all_sound_off_release_voices() {
        let mut engine = test_engine();
        engine.note_on(60, 100, 0);
        render_seconds(&mut engine, 0.1, 1.0);
        assert!(engine.active_voices() > 0);
        engine.note_off(60, 0, 0);
        render_seconds(&mut engine, 0.5, 1.0);
        engine.all_sound_off();
        render_seconds(&mut engine, 0.1, 1.0);
        assert_eq!(engine.active_voices(), 0);
    }

    #[test]
    fn gain_scales_the_rendered_audio() {
        let mut unity = test_engine();
        unity.note_on(60, 100, 0);
        let (_, unity_rms) = render_seconds(&mut unity, 0.2, 1.0);

        let mut minus_six = test_engine();
        minus_six.note_on(60, 100, 0);
        let gain = 10.0f32.powf(-6.0 / 20.0);
        let (_, scaled_rms) = render_seconds(&mut minus_six, 0.2, gain);

        let ratio = scaled_rms / unity_rms;
        assert!(
            (ratio - 0.501_187).abs() < 0.02,
            "expected -6 dB ratio, got {ratio}"
        );
    }

    #[test]
    fn ui_command_ring_is_fifo_and_non_blocking() {
        let shared = SharedState::new();
        assert!(shared.send_note_on(36, 100, 0));
        assert!(shared.send_note_off(36, 0, 1));
        assert!(shared.send_cc(1, 64, 0));
        assert_eq!(
            shared.commands.pop(),
            Some(UiCommand::NoteOn {
                note: 36,
                velocity: 100,
                delay: 0
            })
        );
        assert_eq!(
            shared.commands.pop(),
            Some(UiCommand::NoteOff {
                note: 36,
                velocity: 0,
                delay: 1
            })
        );
        assert_eq!(
            shared.commands.pop(),
            Some(UiCommand::Cc {
                cc: 1,
                value: 64,
                delay: 0
            })
        );
        assert_eq!(shared.commands.pop(), None);
    }

    #[test]
    fn per_channel_peaks_are_published() {
        let shared = SharedState::new();
        let mut engine = OrchestraEngine::new(shared.clone());
        engine.prepare(48_000.0, 512);
        engine.set_freewheeling(true);
        engine
            .load_sfz_blocking(fixture_sfz())
            .expect("fixture SFZ must load");
        engine.note_on(60, 100, 0);

        let mut left = vec![0.0f32; 512];
        let mut right = vec![0.0f32; 512];
        for _ in 0..8 {
            engine.render(&mut left, &mut right, 1.0);
        }

        assert!(shared.peak_left() > 0.0, "left peak was not published");
        assert!(shared.peak_right() > 0.0, "right peak was not published");
        let expected = shared.peak_left().max(shared.peak_right());
        assert!((shared.peak() - expected).abs() < 1e-6);
    }

    #[test]
    fn room_and_hall_sends_produce_wet_audio() {
        let mut engine = test_engine();
        engine.set_mic_mix(0.0, 1.0, 1.0);
        engine.note_on(60, 100, 0);
        let (peak, rms) = render_seconds(&mut engine, 0.1, 1.0);
        assert!(peak > 1e-3, "reverb wet output was silent, peak={peak}");
        assert!(rms > 1e-5, "reverb wet RMS was silent, rms={rms}");
    }

    #[test]
    fn hall_tail_continues_after_all_sound_off() {
        let mut engine = test_engine();
        engine.set_mic_mix(0.0, 0.0, 1.0);
        engine.note_on(60, 100, 0);
        render_seconds(&mut engine, 0.1, 1.0);
        engine.all_sound_off();
        let (peak, _) = render_seconds(&mut engine, 0.05, 1.0);
        assert!(peak > 1e-5, "expected a reverb tail, peak={peak}");
    }

    #[test]
    fn zero_mixer_renders_silence() {
        let mut engine = test_engine();
        engine.set_mic_mix(0.0, 0.0, 0.0);
        engine.note_on(60, 100, 0);
        let (peak, rms) = render_seconds(&mut engine, 0.05, 1.0);
        assert_eq!(peak, 0.0, "expected silence with all mixer controls at 0");
        assert_eq!(rms, 0.0);
    }

    #[test]
    fn empty_engine_renders_silence() {
        let shared = SharedState::new();
        let mut engine = OrchestraEngine::new(shared);
        engine.prepare(48_000.0, 128);
        let mut left = vec![1.0; 128];
        let mut right = vec![1.0; 128];
        let peak = engine.render(&mut left, &mut right, 1.0);
        assert_eq!(peak, 0.0);
        assert!(left.iter().all(|sample| *sample == 0.0));
        assert!(right.iter().all(|sample| *sample == 0.0));
    }
}
