//! Windows counterpart of `midi_input`.
//!
//! The WinMM backend lands in P4.  Until then this module mirrors the public
//! API used by `app.rs`: no ports are reported and `start` returns a clear
//! error, which the UI already shows as "no se pudo abrir la entrada MIDI".
//! The message parser shared with the rest of the app is not needed on this
//! path because no events can arrive.

#![allow(dead_code)]

use std::sync::mpsc::Receiver;

pub const DEFAULT_CLIENT_NAME: &str = "Klyntone";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiInputConfig {
    pub port_name: Option<String>,
    pub client_name: String,
}

impl Default for MidiInputConfig {
    fn default() -> Self {
        Self {
            port_name: None,
            client_name: DEFAULT_CLIENT_NAME.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidiMessage {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    PitchBend {
        channel: u8,
        value: u16,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    Clock,
    Start,
    Stop,
    Continue,
    Other(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiEvent {
    pub frame_time: u64,
    pub message: MidiMessage,
}

impl MidiEvent {
    pub fn frames_at(&self, sample_rate: u32) -> u64 {
        if sample_rate == 0 {
            return 0;
        }
        self.frame_time.saturating_mul(u64::from(sample_rate)) / 1_000_000
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiInputPortInfo {
    pub client: i32,
    pub port: i32,
    pub name: String,
}

impl MidiInputPortInfo {
    pub fn address(&self) -> String {
        format!("{}:{}", self.client, self.port)
    }

    pub fn label(&self) -> String {
        if self.name.is_empty() {
            self.address()
        } else {
            format!("{} {}", self.address(), self.name)
        }
    }
}

pub fn list_midi_ports() -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

pub fn list_midi_port_infos() -> Result<Vec<MidiInputPortInfo>, String> {
    Ok(Vec::new())
}

pub fn start(
    _config: MidiInputConfig,
) -> Result<(MidiInputEngine, MidiInputHandle, Receiver<MidiEvent>), String> {
    Err(
        "Entrada MIDI no disponible en este target: el backend WinMM aún no está implementado."
            .to_string(),
    )
}

/// Inert engine: the WinMM backend will own the reader thread in P4.
#[derive(Debug)]
pub struct MidiInputEngine {
    _private: (),
}

impl MidiInputEngine {
    pub fn stop(&mut self) {}

    pub fn is_running(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone)]
pub struct MidiInputHandle {
    _private: (),
}

impl MidiInputHandle {
    pub fn stop(&self) {}

    pub fn is_running(&self) -> bool {
        false
    }

    pub fn current_port(&self) -> Option<MidiInputPortInfo> {
        None
    }

    pub fn last_error(&self) -> Option<String> {
        None
    }

    pub fn set_port(&self, _port_name: Option<String>) -> Result<(), String> {
        Err(
            "Entrada MIDI no disponible en este target: el backend WinMM aún no está implementado."
                .to_string(),
        )
    }
}
