//! WP10 host-event mapping: NoteOn/Off, CC64, pitch bend, pressure, tuning,
//! timbre, MPE member channels and all-sound-off reach the internal contract.

use nice_plug::midi::{Channel, Key, VoiceID};
use nice_plug::prelude::NoteEvent;

use klyntone_fracture::dsp::SynthEvent;
use klyntone_fracture::map_note_event;

fn note_on(key: u8, channel: u8, velocity: f32, voice: i32) -> NoteEvent<()> {
    NoteEvent::NoteOn {
        timing: 7,
        voice_id: VoiceID::ID(voice),
        channel: Channel::Number(channel),
        key: Key::Number(key),
        velocity,
    }
}

#[test]
fn note_on_off_and_choke_map_with_sample_timing_and_identity() {
    let mapped = map_note_event(note_on(60, 2, 0.9, 42)).expect("note on");
    assert_eq!(
        mapped,
        SynthEvent::NoteOn {
            timing: 7,
            note: 60,
            velocity: (0.9_f32 * 127.0).round() / 127.0,
            channel: 2,
            note_id: 42,
        }
    );

    let note_off = NoteEvent::NoteOff {
        timing: 11,
        voice_id: VoiceID::ID(42),
        channel: Channel::Number(2),
        key: Key::Number(60),
        velocity: 0.0,
    };
    assert_eq!(
        map_note_event(note_off),
        Some(SynthEvent::NoteOff {
            timing: 11,
            note: 60,
            channel: 2,
            note_id: 42,
        })
    );

    let choke = NoteEvent::Choke {
        timing: 12,
        voice_id: VoiceID::Wildcard,
        channel: Channel::Number(3),
        key: Key::Number(64),
    };
    assert_eq!(
        map_note_event(choke),
        Some(SynthEvent::NoteOff {
            timing: 12,
            note: 64,
            channel: 3,
            // (note | channel << 16) fallback.
            note_id: 64 | (3 << 16),
        })
    );
}

#[test]
fn cc64_sustain_and_all_sound_off_map() {
    assert_eq!(
        map_note_event(NoteEvent::MidiCC {
            timing: 3,
            cc: 64,
            value: 0.75,
            channel: 0,
        }),
        Some(SynthEvent::Sustain {
            timing: 3,
            down: true,
        })
    );
    assert_eq!(
        map_note_event(NoteEvent::MidiCC {
            timing: 4,
            cc: 64,
            value: 0.25,
            channel: 0,
        }),
        Some(SynthEvent::Sustain {
            timing: 4,
            down: false,
        })
    );
    for cc in [120, 123] {
        assert_eq!(
            map_note_event(NoteEvent::MidiCC {
                timing: 0,
                cc,
                value: 0.0,
                channel: 0,
            }),
            Some(SynthEvent::AllSoundOff)
        );
    }
}

#[test]
fn pitch_bend_pressure_tuning_and_timbre_map() {
    assert_eq!(
        map_note_event(NoteEvent::MidiPitchBend {
            timing: 8,
            value: 0.75,
            channel: 4,
        }),
        Some(SynthEvent::PitchBend {
            timing: 8,
            value: 0.75,
            channel: 4,
        })
    );
    assert_eq!(
        map_note_event(NoteEvent::MidiChannelPressure {
            timing: 9,
            pressure: 0.4,
            channel: 5,
        }),
        Some(SynthEvent::ChannelPressure {
            timing: 9,
            pressure: 0.4,
            channel: 5,
        })
    );
    assert_eq!(
        map_note_event(NoteEvent::PolyPressure {
            timing: 10,
            voice_id: VoiceID::ID(9),
            channel: Channel::Number(6),
            key: Key::Number(67),
            pressure: 0.3,
        }),
        Some(SynthEvent::PolyPressure {
            timing: 10,
            note: 67,
            pressure: 0.3,
            channel: 6,
            note_id: 9,
        })
    );
    assert_eq!(
        map_note_event(NoteEvent::PolyTuning {
            timing: 11,
            voice_id: VoiceID::ID(9),
            channel: Channel::Number(6),
            key: Key::Number(67),
            tuning: -0.25,
        }),
        Some(SynthEvent::Tuning {
            timing: 11,
            note: 67,
            semitones: -0.25,
            channel: 6,
            note_id: 9,
        })
    );
    assert_eq!(
        map_note_event(NoteEvent::PolyBrightness {
            timing: 12,
            voice_id: VoiceID::ID(9),
            channel: Channel::Number(6),
            key: Key::Number(67),
            brightness: 0.8,
        }),
        Some(SynthEvent::Timbre {
            timing: 12,
            value: 0.8,
            channel: 6,
        })
    );
    assert_eq!(
        map_note_event(NoteEvent::MidiCC {
            timing: 13,
            cc: 74,
            value: 0.6,
            channel: 6,
        }),
        Some(SynthEvent::Timbre {
            timing: 13,
            value: 0.6,
            channel: 6,
        })
    );
    assert_eq!(
        map_note_event(NoteEvent::MidiCC {
            timing: 14,
            cc: 1,
            value: 0.5,
            channel: 0,
        }),
        Some(SynthEvent::ModWheel {
            timing: 14,
            value: 0.5,
        })
    );
}

#[test]
fn mpe_master_and_member_channels_are_preserved() {
    let master = map_note_event(note_on(48, 0, 1.0, 1)).expect("master");
    let member = map_note_event(note_on(72, 7, 1.0, 2)).expect("member");
    assert!(matches!(master, SynthEvent::NoteOn { channel: 0, .. }));
    assert!(matches!(member, SynthEvent::NoteOn { channel: 7, .. }));
}

#[test]
fn wildcard_key_is_ignored() {
    assert_eq!(
        map_note_event(NoteEvent::NoteOn {
            timing: 0,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Wildcard,
            key: Key::Wildcard,
            velocity: 1.0,
        }),
        None
    );
}
