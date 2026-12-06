//! Hit-testing and control wiring through the transformed canvas layer.

mod ui_common;

use std::sync::Arc;

use egui::{Event, Key, Modifiers, PointerButton, pos2, vec2};
use nice_plug::prelude::*;

use klyntone_fracture::dsp::{SharedState, UiCommand};
use klyntone_fracture::editor::{AbSlot, FractureEditorApp, UiPage};
use klyntone_fracture::params::FractureParamsNicePlug;

fn setup(
    page: UiPage,
) -> (
    FractureEditorApp,
    Arc<FractureParamsNicePlug>,
    Arc<SharedState>,
    egui::Context,
) {
    let params = Arc::new(FractureParamsNicePlug::default());
    let shared = Arc::new(SharedState::new());
    ui_common::seed_shared(&shared);
    let mut app = FractureEditorApp::with_state(params.clone(), shared.clone());
    app.state_mut().page = page;
    let ctx = egui::Context::default();
    klyntone_fracture::theme::apply_theme(&ctx);
    (app, params, shared, ctx)
}

fn frame(
    ctx: &egui::Context,
    app: &mut FractureEditorApp,
    setter: &ParamSetter<'_>,
    events: Vec<Event>,
) -> egui::FullOutput {
    let mut input = ui_common::base_input(vec2(1280.0, 800.0), 1.0);
    input.time = Some(0.1);
    input.events = events;
    ui_common::render_frame(ctx, app, setter, input)
}

fn click(
    ctx: &egui::Context,
    app: &mut FractureEditorApp,
    setter: &ParamSetter<'_>,
    position: egui::Pos2,
) {
    frame(
        ctx,
        app,
        setter,
        vec![
            Event::PointerMoved(position),
            Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    frame(
        ctx,
        app,
        setter,
        vec![Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    frame(ctx, app, setter, vec![]);
}

#[test]
fn knob_hit_testing_edits_the_live_parameter() {
    let (mut app, params, _shared, ctx) = setup(UiPage::Fracture);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    frame(&ctx, &mut app, &setter, vec![]);
    let before = params.df_level.value();

    // Level knob center in the SOURCE card (design points, 1× canvas).
    let position = pos2(340.0, 279.0);
    frame(
        &ctx,
        &mut app,
        &setter,
        vec![
            Event::PointerMoved(position),
            Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    frame(
        &ctx,
        &mut app,
        &setter,
        vec![Event::PointerMoved(pos2(340.0, 250.0))],
    );
    frame(
        &ctx,
        &mut app,
        &setter,
        vec![Event::PointerButton {
            pos: pos2(340.0, 250.0),
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    frame(&ctx, &mut app, &setter, vec![]);
    let after = params.df_level.value();
    assert!(
        (after - before).abs() > 1.0e-4,
        "df_level did not move: {before} -> {after}"
    );
}

#[test]
fn keyboard_audition_uses_the_command_ring() {
    let (mut app, _params, shared, ctx) = setup(UiPage::Main);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    frame(&ctx, &mut app, &setter, vec![]);
    while shared.pop_command().is_some() {}

    // First white key of the two-octave keyboard: C3 (note 48).
    let position = pos2(16.0 + (744.0 / 14.0) * 0.5, 750.0);
    frame(
        &ctx,
        &mut app,
        &setter,
        vec![
            Event::PointerMoved(position),
            Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    frame(&ctx, &mut app, &setter, vec![]);
    let mut saw_on = false;
    while let Some(command) = shared.pop_command() {
        if let UiCommand::NoteOn { note, .. } = command {
            assert_eq!(note, 48);
            saw_on = true;
        }
    }
    assert!(saw_on, "keyboard did not enqueue NoteOn");

    frame(
        &ctx,
        &mut app,
        &setter,
        vec![Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    frame(&ctx, &mut app, &setter, vec![]);
    let mut saw_off = false;
    while let Some(command) = shared.pop_command() {
        if let UiCommand::NoteOff { note } = command {
            assert_eq!(note, 48);
            saw_off = true;
        }
    }
    assert!(saw_off, "keyboard did not enqueue NoteOff");
}

#[test]
fn shortcuts_open_browser_and_toggle_ab() {
    let (mut app, _params, _shared, ctx) = setup(UiPage::Main);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    frame(&ctx, &mut app, &setter, vec![]);

    let press = |key: Key, modifiers: Modifiers| Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(
        &ctx,
        &mut app,
        &setter,
        vec![press(Key::P, Modifiers::CTRL)],
    );
    assert!(app.state().browser_open, "Ctrl+P did not open the browser");
    // Second row in the bank (Temporal Shatter) applies on click.
    frame(&ctx, &mut app, &setter, vec![]);
    click(&ctx, &mut app, &setter, pos2(640.0, 362.0));
    assert_eq!(app.state().preset_index, 1, "browser row did not apply");
    assert!(
        !app.state().browser_open,
        "applying a preset closes the browser"
    );

    frame(
        &ctx,
        &mut app,
        &setter,
        vec![press(Key::P, Modifiers::CTRL)],
    );
    assert!(app.state().browser_open);
    frame(
        &ctx,
        &mut app,
        &setter,
        vec![press(Key::Escape, Modifiers::NONE)],
    );
    assert!(!app.state().browser_open, "Esc did not close the browser");

    // Header B slot.
    click(&ctx, &mut app, &setter, pos2(961.0, 32.0));
    assert_eq!(app.state().ab_slot, AbSlot::B);
    assert!(app.state().ab_valid[0], "A slot captured on switch");

    // Next preset arrow in the header.
    click(&ctx, &mut app, &setter, pos2(830.0, 34.0));
    assert_eq!(app.state().preset_index, 2, "next preset did not advance");
}

#[test]
fn init_confirmation_restores_factory_values() {
    let (mut app, params, _shared, ctx) = setup(UiPage::Fracture);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    frame(&ctx, &mut app, &setter, vec![]);

    // Edit a parameter, then open the init dialog and confirm it.
    setter.begin_set_parameter(&params.df_fracture);
    setter.set_parameter(&params.df_fracture, 0.9);
    setter.end_set_parameter(&params.df_fracture);
    app.state_mut().init_confirm = true;
    frame(&ctx, &mut app, &setter, vec![]);

    click(&ctx, &mut app, &setter, pos2(533.0, 392.0));
    frame(&ctx, &mut app, &setter, vec![]);
    assert!(!app.state().init_confirm);
    assert_eq!(app.state().preset_index, 0);
    assert!(!app.state().dirty);
    assert!((params.df_fracture.value() - 0.15).abs() < 1.0e-3);
}

#[test]
fn hit_testing_matches_the_scaled_canvas_at_125_and_2x() {
    use klyntone_fracture::editor::canvas_transform;

    for (size, scale) in [(vec2(1600.0, 1000.0), 1.25), (vec2(2560.0, 1600.0), 2.0)] {
        let (mut app, params, _shared, ctx) = setup(UiPage::Fracture);
        let gui = ui_common::gui_context();
        let setter = gui.param_setter();
        let mut initial = ui_common::base_input(size, 1.0);
        initial.time = Some(0.1);
        ui_common::render_frame(&ctx, &mut app, &setter, initial);
        let before = params.df_level.value();

        let transform = canvas_transform(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
        assert!((transform.scaling - scale).abs() < 1.0e-4);
        let position = transform.mul_pos(pos2(340.0, 279.0));

        let press = |pos| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let release = |pos| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };
        let mut input = ui_common::base_input(size, 1.0);
        input.time = Some(0.2);
        input.events = vec![Event::PointerMoved(position), press(position)];
        ui_common::render_frame(&ctx, &mut app, &setter, input);

        let mut input = ui_common::base_input(size, 1.0);
        input.time = Some(0.3);
        input.events = vec![Event::PointerMoved(pos2(
            position.x,
            position.y - 30.0 * scale,
        ))];
        ui_common::render_frame(&ctx, &mut app, &setter, input);

        let mut input = ui_common::base_input(size, 1.0);
        input.time = Some(0.4);
        input.events = vec![release(pos2(position.x, position.y - 30.0 * scale))];
        ui_common::render_frame(&ctx, &mut app, &setter, input);

        let mut input = ui_common::base_input(size, 1.0);
        input.time = Some(0.5);
        ui_common::render_frame(&ctx, &mut app, &setter, input);
        let after = params.df_level.value();
        assert!(
            (after - before).abs() > 1.0e-4,
            "scaled hit-test at {scale}x missed the knob: {before} -> {after}"
        );
        assert!((ctx.zoom_factor() - 1.0).abs() < 1.0e-6);
    }
}

#[test]
fn preset_browser_scrolls_the_list_with_the_wheel() {
    let (mut app, _params, _shared, ctx) = setup(UiPage::Main);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    app.state_mut().browser_open = true;
    frame(&ctx, &mut app, &setter, vec![]);

    // Put the pointer over the list and send a wheel event.
    frame(
        &ctx,
        &mut app,
        &setter,
        vec![Event::PointerMoved(pos2(640.0, 460.0))],
    );
    let mut wheel_input = ui_common::base_input(vec2(1280.0, 800.0), 1.0);
    wheel_input.time = Some(0.4);
    wheel_input.events = vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -420.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    }];
    ui_common::render_frame(&ctx, &mut app, &setter, wheel_input);

    assert!(
        app.state().browser_scroll > 0.0,
        "preset browser did not scroll: offset {}",
        app.state().browser_scroll
    );
}
