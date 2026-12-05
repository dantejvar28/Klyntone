//! WP2 voice-manager tests: 16-slot pool, deterministic stealing, MPE,
//! sustain, mono/legato, retrigger and reset.

use klyntone_fracture::dsp::temporal::modulation::TemporalModulation;
use klyntone_fracture::dsp::voice::VoiceState;
use klyntone_fracture::dsp::{MAX_VOICES, NoteContext, VoiceManager};
use klyntone_fracture::params::FractureParams;

fn manager() -> (VoiceManager, FractureParams) {
    let mut manager = VoiceManager::new();
    manager.prepare(48_000.0, 1);
    let params = FractureParams::default();
    manager.set_params(&params);
    (manager, params)
}

fn ctx(note: u8, channel: u8, note_id: i32, velocity: f32) -> NoteContext {
    NoteContext {
        note,
        velocity,
        channel,
        note_id,
        ..NoteContext::default()
    }
}

fn render(manager: &mut VoiceManager, params: &FractureParams, frames: usize) {
    let mut modulation = TemporalModulation::new(1);
    modulation.prepare(48_000.0);
    let mut left = vec![0.0_f32; 1024];
    let mut right = vec![0.0_f32; 1024];
    let mut remaining = frames;
    while remaining > 0 {
        let block = remaining.min(1024);
        manager.render_add(
            &mut left[..block],
            &mut right[..block],
            block,
            params,
            &modulation,
        );
        remaining -= block;
    }
}

fn note_on(manager: &mut VoiceManager, params: &FractureParams, note: u8) -> usize {
    manager.note_on(ctx(note, 0, -1, 0.8), params)
}

fn active_notes(manager: &VoiceManager) -> Vec<u8> {
    (0..MAX_VOICES)
        .filter_map(|index| manager.voice_note(index))
        .collect()
}

#[test]
fn sixteen_voices_and_oldest_stealing() {
    let (mut manager, params) = manager();
    for note in 60..76 {
        note_on(&mut manager, &params, note);
    }
    assert_eq!(manager.active_count(), 16);
    assert_eq!(active_notes(&manager).len(), 16);

    note_on(&mut manager, &params, 76);
    assert_eq!(manager.active_count(), 16);
    let notes = active_notes(&manager);
    assert!(
        !notes.contains(&60),
        "oldest note should be stolen: {notes:?}"
    );
    assert!(notes.contains(&76));
}

#[test]
fn free_slot_is_reused_after_release() {
    let (mut manager, params) = manager();
    note_on(&mut manager, &params, 60);
    assert_eq!(manager.active_count(), 1);
    manager.note_off(60, 0, -1);
    render(&mut manager, &params, 32_768);
    assert_eq!(manager.active_count(), 0);

    let index = note_on(&mut manager, &params, 61);
    assert_eq!(manager.voice_note(index), Some(61));
    assert_eq!(manager.active_count(), 1);
}

#[test]
fn voice_count_caps_the_pool() {
    let (mut manager, mut params) = manager();
    params.main.voice_count = 4;
    manager.set_params(&params);
    for note in 60..70 {
        note_on(&mut manager, &params, note);
    }
    assert_eq!(manager.active_count(), 4);
}

#[test]
fn released_voice_is_preferred_over_held_voices() {
    let (mut manager, params) = manager();
    for note in 60..76 {
        note_on(&mut manager, &params, note);
    }
    manager.note_off(63, 0, -1);
    assert!(
        manager
            .voice(
                (0..MAX_VOICES)
                    .find(|&i| manager.voice_note(i) == Some(63))
                    .unwrap()
            )
            .is_some()
    );

    note_on(&mut manager, &params, 80);
    let notes = active_notes(&manager);
    assert!(!notes.contains(&63), "{notes:?}");
    assert!(notes.contains(&60), "held voices survive: {notes:?}");
    assert!(notes.contains(&80));
}

#[test]
fn quietest_steal_mode_picks_the_lowest_gain() {
    let (mut manager, mut params) = manager();
    params.adv.voice_steal_mode = 1;
    manager.set_params(&params);
    for note in 60..76 {
        let velocity = if note == 70 { 0.02 } else { 1.0 };
        manager.note_on(ctx(note, 0, -1, velocity), &params);
    }
    render(&mut manager, &params, 512);
    note_on(&mut manager, &params, 90);
    let notes = active_notes(&manager);
    assert!(
        !notes.contains(&70),
        "quietest note should be stolen: {notes:?}"
    );
    assert!(notes.contains(&60));
    assert!(notes.contains(&90));
}

#[test]
fn lowest_steal_mode_picks_the_lowest_note() {
    let (mut manager, mut params) = manager();
    params.adv.voice_steal_mode = 2;
    manager.set_params(&params);
    for note in (61..77).rev() {
        note_on(&mut manager, &params, note);
    }
    note_on(&mut manager, &params, 90);
    let notes = active_notes(&manager);
    assert!(
        !notes.contains(&61),
        "lowest note should be stolen: {notes:?}"
    );
    assert!(notes.contains(&76), "oldest voice must survive: {notes:?}");
    assert!(notes.contains(&90));
}

#[test]
fn same_note_id_is_a_retrigger_not_a_steal() {
    let (mut manager, params) = manager();
    let first = manager.note_on(ctx(60, 1, 100, 0.8), &params);
    let second = manager.note_on(ctx(60, 1, 100, 0.9), &params);
    assert_eq!(first, second);
    assert_eq!(manager.active_count(), 1);
}

#[test]
fn overlapping_note_ids_on_one_channel_get_separate_voices() {
    let (mut manager, params) = manager();
    manager.note_on(ctx(60, 1, 100, 0.8), &params);
    manager.note_on(ctx(60, 1, 101, 0.8), &params);
    assert_eq!(manager.active_count(), 2);
    manager.note_off(60, 1, 100);
    render(&mut manager, &params, 32_768);
    assert_eq!(manager.active_count(), 1);
    let remaining = (0..MAX_VOICES).find_map(|index| manager.voice_note_id(index));
    assert_eq!(remaining, Some(101));
}

#[test]
fn sustain_defers_note_off_until_the_pedal_is_up() {
    let (mut manager, params) = manager();
    note_on(&mut manager, &params, 60);
    manager.sustain(true);
    manager.note_off(60, 0, -1);
    assert_eq!(manager.active_count(), 1);
    assert_eq!(manager.voice_state(0), VoiceState::Active);

    manager.sustain(false);
    assert_eq!(manager.voice_state(0), VoiceState::Released);
    render(&mut manager, &params, 32_768);
    assert_eq!(manager.active_count(), 0);
}

#[test]
fn mpe_bend_pressure_timbre_and_tuning_are_per_note() {
    let (mut manager, params) = manager();
    manager.note_on(ctx(60, 1, 100, 0.8), &params);
    manager.note_on(ctx(64, 2, 200, 0.8), &params);

    manager.pitch_bend(1, 1.0);
    let voice_1 = (0..MAX_VOICES)
        .find(|&index| manager.voice_channel(index) == Some(1))
        .unwrap();
    let voice_2 = (0..MAX_VOICES)
        .find(|&index| manager.voice_channel(index) == Some(2))
        .unwrap();
    assert!((manager.voice_bend(voice_1) - 1.0).abs() < 1e-6);
    assert!(manager.voice_bend(voice_2).abs() < 1e-6);

    manager.channel_pressure(1, 0.9);
    assert!(manager.voice_pressure(voice_1) > 0.8);
    assert!(manager.voice_pressure(voice_2) < 0.1);

    manager.channel_pressure(0, 0.7);
    assert!((manager.voice_pressure(voice_1) - 0.7).abs() < 1e-6);
    assert!((manager.voice_pressure(voice_2) - 0.7).abs() < 1e-6);

    manager.timbre(1, 1.0);
    assert!((manager.voice_timbre(voice_1) - 1.0).abs() < 1e-6);
    assert!((manager.voice_timbre(voice_2) - 0.5).abs() < 1e-6);

    manager.tuning(60, 1, 100, 12.0);
    assert!((manager.voice_tuning(voice_1) - 12.0).abs() < 1e-6);
    assert!(manager.voice_tuning(voice_2).abs() < 1e-6);
}

#[test]
fn expression_sent_before_note_on_applies_to_the_new_voice() {
    let (mut manager, params) = manager();
    manager.pitch_bend(3, 0.75);
    manager.channel_pressure(3, 0.6);
    manager.timbre(3, 0.9);
    let index = manager.note_on(ctx(60, 3, 300, 0.8), &params);
    assert!((manager.voice_bend(index) - 0.5).abs() < 1e-6);
    assert!((manager.voice_pressure(index) - 0.6).abs() < 1e-6);
    assert!((manager.voice_timbre(index) - 0.9).abs() < 1e-6);
}

#[test]
fn mono_and_legato_use_one_voice() {
    let (mut manager, mut params) = manager();
    params.main.voice_mode = 1;
    params.adv.mono_retrigger = true;
    manager.set_params(&params);
    note_on(&mut manager, &params, 60);
    let seq = manager.voice(0).unwrap().seq;
    note_on(&mut manager, &params, 64);
    assert_eq!(manager.active_count(), 1);
    assert_eq!(manager.voice_note(0), Some(64));
    assert!(manager.voice(0).unwrap().seq > seq);

    manager.note_off(64, 0, -1);
    assert_eq!(manager.active_count(), 1);
    assert_eq!(manager.voice_note(0), Some(60));

    params.main.voice_mode = 2;
    manager.set_params(&params);
    note_on(&mut manager, &params, 67);
    let legato_seq = manager.voice(0).unwrap().seq;
    note_on(&mut manager, &params, 72);
    assert_eq!(manager.active_count(), 1);
    assert_eq!(manager.voice_note(0), Some(72));
    assert_eq!(manager.voice(0).unwrap().seq, legato_seq);
}

#[test]
fn all_sound_off_and_reset_clear_everything() {
    let (mut manager, params) = manager();
    for note in 60..64 {
        note_on(&mut manager, &params, note);
    }
    manager.all_sound_off();
    assert_eq!(manager.active_count(), 0);
    for index in 0..MAX_VOICES {
        assert_eq!(manager.voice_state(index), VoiceState::Free);
        assert_eq!(manager.voice_note(index), None);
    }

    note_on(&mut manager, &params, 60);
    manager.reset();
    assert_eq!(manager.active_count(), 0);
}
