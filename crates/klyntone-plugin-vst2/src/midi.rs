//! MIDI event support for VST2 plugins.
//!
//! VST2 delivers MIDI through the `effProcessEvents` dispatcher opcode and a
//! `VstEvents` array.  The host must keep the event structures alive until the
//! dispatcher returns; [`EventBuffer`] owns both the MIDI payloads and the
//! pointer table.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use vst2_sys::{Event, Events, MIDI_TYPE, MidiEvent as VstMidiEvent};

/// A single channel MIDI message.
///
/// `delta_frames` is relative to the start of the next audio block.  Only
/// channel messages (`0x80..=0xef`) are supported; system common, real-time and
/// SysEx messages are not represented by this struct's three data bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiEvent {
    /// Offset in frames from the beginning of the block.
    pub delta_frames: i32,
    /// MIDI status byte (including channel), for example `0x90` for note-on.
    pub status: u8,
    /// First data byte (note number for note-on/off).
    pub data1: u8,
    /// Second data byte (velocity for note-on/off).
    pub data2: u8,
}

impl MidiEvent {
    /// Creates a MIDI event.
    pub const fn new(delta_frames: i32, status: u8, data1: u8, data2: u8) -> Self {
        Self {
            delta_frames,
            status,
            data1,
            data2,
        }
    }

    fn to_vst(self) -> Result<VstMidiEvent, &'static str> {
        if !(0x80..0xf0).contains(&self.status) {
            return Err("only channel MIDI messages (status 0x80..=0xef) are supported");
        }
        if self.delta_frames < 0 {
            return Err("MIDI delta_frames must not be negative");
        }

        let data_len = match self.status & 0xf0 {
            0xc0 | 0xd0 => 2,
            _ => 3,
        };

        Ok(VstMidiEvent {
            event_type: MIDI_TYPE,
            byte_size: data_len,
            delta_frames: self.delta_frames,
            flags: 0,
            note_length: 0,
            note_offset: 0,
            midi_data: [self.status, self.data1, self.data2, 0],
            detune: 0,
            note_off_velocity: 0,
            reserved_1: 0,
            reserved_2: 0,
        })
    }
}

#[repr(C)]
struct EventsHeader {
    num_events: i32,
    reserved: *const c_void,
}

const _: () = assert!(size_of::<EventsHeader>() == 2 * size_of::<usize>());

/// Owned `VstEvents` buffer.
pub(crate) struct EventBuffer {
    /// Keeps the actual MIDI structures alive while pointers reference them.
    _midi: Vec<VstMidiEvent>,
    /// Header followed by a variable-length pointer table, laid out like
    /// `VstEvents`.
    storage: Vec<usize>,
}

impl EventBuffer {
    pub(crate) fn new(events: &[MidiEvent]) -> Result<Self, &'static str> {
        if events.len() > i32::MAX as usize {
            return Err("too many MIDI events for a single VST2 block");
        }

        let mut midi = Vec::with_capacity(events.len());
        for event in events {
            midi.push(event.to_vst()?);
        }

        let mut storage = vec![0usize; 2 + midi.len().max(2)];
        unsafe {
            let header = storage.as_mut_ptr() as *mut EventsHeader;
            ptr::write(
                header,
                EventsHeader {
                    num_events: midi.len() as i32,
                    reserved: ptr::null(),
                },
            );

            let table = storage.as_mut_ptr().add(2) as *mut *const Event;
            for (index, event) in midi.iter().enumerate() {
                ptr::write(
                    table.add(index),
                    event as *const VstMidiEvent as *const Event,
                );
            }
        }

        Ok(Self {
            _midi: midi,
            storage,
        })
    }

    pub(crate) fn as_vst_events(&self) -> *mut Events {
        self.storage.as_ptr() as *mut Events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_vst_event_table() {
        let events = [
            MidiEvent::new(0, 0x90, 60, 100),
            MidiEvent::new(16, 0xb0, 7, 90),
            MidiEvent::new(32, 0xc0, 5, 0),
        ];
        let buffer = EventBuffer::new(&events).expect("valid events");
        assert_eq!(buffer._midi.len(), 3);

        unsafe {
            let header = buffer.as_vst_events();
            assert_eq!((*header).num_events, 3);
            let first = (*header).events[0] as *const VstMidiEvent;
            assert_eq!((*first).midi_data, [0x90, 60, 100, 0]);
            assert_eq!((*first).byte_size, 3);

            // `vst2_sys::Events` declares a two-entry array, but the VST2 ABI
            // allows a variable-length pointer table after the header.
            let table = std::ptr::addr_of!((*header).events) as *const *const Event;
            let third = *table.add(2) as *const VstMidiEvent;
            assert_eq!((*third).midi_data, [0xc0, 5, 0, 0]);
            assert_eq!((*third).byte_size, 2);
        }
    }

    #[test]
    fn rejects_non_channel_messages() {
        let event = MidiEvent::new(0, 0xf8, 0, 0);
        assert!(EventBuffer::new(&[event]).is_err());
    }
}
