//! Integration tests against a small C mock plugin compiled by `build.rs`.

use std::ffi::c_void;
use std::path::Path;

use klyntone_plugin_vst2::{MidiEvent, Vst2Error, Vst2Plugin};

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1.0e-5,
        "expected {expected}, got {actual}"
    );
}

fn mock_path(path: Option<&'static str>, name: &str) -> Option<&'static Path> {
    match path {
        Some(path) => Some(Path::new(path)),
        None => {
            eprintln!("skipping {name}: mock was not built for this target");
            None
        }
    }
}

fn effect_mock() -> Option<&'static Path> {
    mock_path(option_env!("KLYNTONE_MOCK_VST2_EFFECT"), "effect mock")
}

fn instrument_mock() -> Option<&'static Path> {
    mock_path(
        option_env!("KLYNTONE_MOCK_VST2_INSTRUMENT"),
        "instrument mock",
    )
}

fn no_replacing_mock() -> Option<&'static Path> {
    mock_path(
        option_env!("KLYNTONE_MOCK_VST2_NO_REPLACING"),
        "no-replacing mock",
    )
}

fn main_only_mock() -> Option<&'static Path> {
    mock_path(
        option_env!("KLYNTONE_MOCK_VST2_MAIN_ONLY"),
        "main-only mock",
    )
}

fn no_entry_mock() -> Option<&'static Path> {
    mock_path(option_env!("KLYNTONE_MOCK_VST2_NO_ENTRY"), "no-entry mock")
}

#[test]
fn loads_metadata_parameters_and_state() {
    let Some(path) = effect_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load mock plugin");

    let info = plugin.info();
    assert_eq!(info.name, "Klyntone Mock");
    assert_eq!(info.vendor, "Klyntone Tests");
    assert_eq!(info.product, "Mock VST2");
    assert_eq!(info.num_params, 1);
    assert_eq!(info.num_programs, 1);
    assert_eq!(info.num_inputs, 2);
    assert_eq!(info.num_outputs, 2);
    assert_eq!(info.initial_delay, 0);
    assert!(!info.is_instrument);
    assert!(info.has_editor);

    assert_eq!(plugin.last_automated_parameter(), Some((0, 0.5)));
    assert!(plugin.take_display_dirty());
    assert!(!plugin.take_display_dirty());
    assert!(plugin.take_io_changed());
    assert!(!plugin.take_io_changed());

    assert_eq!(plugin.num_parameters(), 1);
    assert_eq!(plugin.parameter_name(0), "Gain");
    assert_eq!(plugin.parameter_name(1), "");
    approx(plugin.get_parameter(0), 1.0);

    plugin.set_parameter(0, 0.25);
    approx(plugin.get_parameter(0), 0.25);

    let bank = plugin.get_chunk().expect("bank chunk");
    assert!(!bank.is_empty());

    plugin.set_parameter(0, 0.75);
    approx(plugin.get_parameter(0), 0.75);
    plugin.set_chunk(&bank).expect("restore bank chunk");
    approx(plugin.get_parameter(0), 0.25);

    let program = plugin.get_program_chunk().expect("program chunk");
    assert!(!program.is_empty());
    plugin.set_parameter(0, 0.5);
    plugin
        .set_program_chunk(&program)
        .expect("restore program chunk");
    approx(plugin.get_parameter(0), 0.25);

    assert!(plugin.get_chunk().is_ok());
    assert!(matches!(plugin.set_chunk(&[]), Err(Vst2Error::State(_))));
}

#[test]
fn processes_audio_and_midi() {
    let Some(path) = effect_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load mock plugin");
    plugin.set_sample_rate(48_000.0).expect("sample rate");
    plugin.set_block_size(64).expect("block size");
    plugin.resume().expect("resume");
    plugin.set_parameter(0, 0.5);

    let input_left = vec![0.5_f32; 64];
    let input_right = vec![-0.25_f32; 64];
    let mut output_left = vec![0.0_f32; 64];
    let mut output_right = vec![0.0_f32; 64];

    plugin
        .process_replacing(
            &[&input_left, &input_right],
            &mut [&mut output_left, &mut output_right],
            64,
        )
        .expect("process");

    for index in 0..64 {
        approx(output_left[index], 0.25);
        approx(output_right[index], -0.125);
    }

    let events = [
        MidiEvent::new(0, 0x90, 60, 100),
        MidiEvent::new(16, 0x80, 60, 0),
    ];
    plugin.process_midi(&events, 64).expect("midi events");

    plugin.suspend().expect("suspend");
    plugin.close().expect("close");
    assert!(matches!(
        plugin.process_replacing(
            &[&input_left, &input_right],
            &mut [&mut output_left, &mut output_right],
            64
        ),
        Err(Vst2Error::Dispatcher { .. })
    ));
}

#[test]
fn validates_process_buffer_layout() {
    let Some(path) = effect_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load mock plugin");
    plugin.set_block_size(64).expect("block size");
    plugin.resume().expect("resume");

    let input = vec![0.0_f32; 64];
    let mut output = vec![0.0_f32; 64];
    assert!(matches!(
        plugin.process_replacing(&[], &mut [&mut output], 64),
        Err(Vst2Error::Process(_))
    ));

    let mut left = vec![0.0_f32; 64];
    let mut right = vec![0.0_f32; 64];
    assert!(matches!(
        plugin.process_replacing(&[&input], &mut [&mut left, &mut right], 64),
        Err(Vst2Error::Process(_))
    ));
    assert!(matches!(
        plugin.process_replacing(&[&input, &input], &mut [&mut left, &mut right], 65),
        Err(Vst2Error::Process(_))
    ));

    let short = vec![0.0_f32; 32];
    assert!(matches!(
        plugin.process_replacing(&[&short, &input], &mut [&mut left, &mut right], 64),
        Err(Vst2Error::Process(_))
    ));

    assert!(matches!(
        plugin.process_midi(&[MidiEvent::new(64, 0x90, 60, 100)], 64),
        Err(Vst2Error::Process(_))
    ));
    assert!(matches!(
        plugin.process_midi(&[MidiEvent::new(0, 0xf8, 0, 0)], 64),
        Err(Vst2Error::Process(_))
    ));
}

#[test]
fn opens_and_closes_editor() {
    let Some(path) = effect_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load mock plugin");
    assert!(plugin.info().has_editor);
    assert!(!plugin.is_editor_open());
    assert!(plugin.editor_size().is_none());

    assert!(matches!(
        plugin.open_editor(std::ptr::null_mut()),
        Err(Vst2Error::Editor(_))
    ));

    // The mock never dereferences this; a real plugin needs a valid X11 Window.
    plugin
        .open_editor(std::ptr::dangling_mut::<c_void>())
        .expect("open editor");
    assert!(plugin.is_editor_open());
    assert_eq!(plugin.editor_size(), Some((320, 220)));
    plugin
        .open_editor(std::ptr::dangling_mut::<c_void>())
        .expect("idempotent");
    plugin.editor_idle().expect("editor idle");
    plugin.close_editor().expect("close editor");
    assert!(!plugin.is_editor_open());
    plugin.close_editor().expect("idempotent close");

    plugin.close().expect("plugin close");
    assert!(matches!(
        plugin.open_editor(std::ptr::dangling_mut::<c_void>()),
        Err(Vst2Error::Dispatcher { .. })
    ));
}

#[test]
fn instrument_mock_has_no_inputs() {
    let Some(path) = instrument_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load instrument mock");
    let info = plugin.info();
    assert!(info.is_instrument);
    assert_eq!(info.num_inputs, 0);
    assert_eq!(info.num_outputs, 2);
    assert_ne!(info.flags & vst2_sys::effect_flags::IS_SYNTH, 0);

    plugin.set_sample_rate(44_100.0).expect("sample rate");
    plugin.set_block_size(32).expect("block size");
    plugin.resume().expect("resume");

    let mut left = vec![0.0_f32; 32];
    let mut right = vec![0.0_f32; 32];
    plugin
        .process_replacing(&[], &mut [&mut left, &mut right], 32)
        .expect("instrument process");
    for index in 0..32 {
        approx(left[index], 0.125);
        approx(right[index], 0.25);
    }
}

#[test]
fn falls_back_to_accumulating_process() {
    let Some(path) = no_replacing_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load no-replacing mock");
    assert_eq!(
        plugin.info().flags & vst2_sys::effect_flags::CAN_REPLACING,
        0
    );

    plugin.set_block_size(16).expect("block size");
    plugin.resume().expect("resume");
    plugin.set_parameter(0, 0.5);

    let input = vec![0.8_f32; 16];
    let mut left = vec![9.0_f32; 16];
    let mut right = vec![9.0_f32; 16];
    plugin
        .process_replacing(&[&input, &input], &mut [&mut left, &mut right], 16)
        .expect("fallback process");

    for index in 0..16 {
        approx(left[index], 0.4);
        approx(right[index], 0.4);
    }
}

#[test]
fn supports_legacy_main_entry_point() {
    let Some(path) = main_only_mock() else {
        return;
    };
    let plugin = Vst2Plugin::load(path).expect("load main-only mock");
    assert_eq!(plugin.info().name, "Klyntone Mock");
}

#[test]
fn reports_missing_entry_point() {
    let Some(path) = no_entry_mock() else {
        return;
    };
    let error = Vst2Plugin::load(path).expect_err("entry point must be missing");
    assert!(matches!(error, Vst2Error::EntryPoint { .. }));
}

#[test]
fn reports_missing_file() {
    let error = Vst2Plugin::load(Path::new("/definitely/not/a/vst2/plugin.so"))
        .expect_err("path must not exist");
    assert!(matches!(error, Vst2Error::Io { .. }));
}

#[test]
fn rejects_invalid_sample_rate_and_block_size() {
    let Some(path) = effect_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load mock plugin");
    assert!(plugin.set_sample_rate(0.0).is_err());
    assert!(plugin.set_sample_rate(f32::NAN).is_err());
    assert!(plugin.set_block_size(0).is_err());
    assert!(plugin.set_block_size(-1).is_err());
}

#[test]
fn transport_state_is_visible_to_host_callback() {
    let Some(path) = effect_mock() else {
        return;
    };
    let mut plugin = Vst2Plugin::load(path).expect("load mock plugin");
    plugin.set_tempo(90.0);
    plugin.set_playing(true);
    plugin.set_position_samples(48_000.0);
    approx(plugin.position_samples() as f32, 48_000.0);
}
