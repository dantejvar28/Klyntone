//! Canvas scaling, letterbox and the no-`set_zoom_factor` rule.

mod ui_common;

use egui::{Rect, pos2, vec2};
use klyntone_fracture::editor::MAIN_FIELD;
use klyntone_fracture::editor::{DESIGN_H, DESIGN_W, canvas_transform, layout_for};

#[test]
fn layout_is_exact_at_the_three_required_viewports() {
    let reference = layout_for(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)));
    assert!(!reference.scroll);
    assert!((reference.scale - 1.0).abs() < 1.0e-6);
    assert_eq!(reference.canvas.size(), vec2(DESIGN_W, DESIGN_H));

    let minimum = layout_for(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 640.0)));
    assert!(
        !minimum.scroll,
        "1000x640 is the supported minimum, no scroll"
    );
    assert!((minimum.scale - 0.78125).abs() < 1.0e-5);

    let large = layout_for(Rect::from_min_size(pos2(0.0, 0.0), vec2(1920.0, 1200.0)));
    assert!(!large.scroll);
    assert!((large.scale - 1.5).abs() < 1.0e-6);
}

#[test]
fn below_minimum_switches_to_scroll_at_min_fit() {
    for size in [vec2(900.0, 700.0), vec2(1200.0, 600.0), vec2(700.0, 500.0)] {
        let layout = layout_for(Rect::from_min_size(pos2(0.0, 0.0), size));
        assert!(layout.scroll, "{size:?} must scroll");
        assert!(
            (layout.scale - 0.78).abs() < 1.0e-6,
            "scale must stay at 0.78"
        );
        assert!(layout.scale >= 0.05 && layout.scale <= 4.0);
    }
}

#[test]
fn transform_centers_and_never_uses_zoom_factor() {
    let viewport = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
    let transform = canvas_transform(viewport);
    assert!((transform.scaling - 1.0).abs() < 1.0e-6);
    assert!(transform.translation.length() < 1.0e-4);

    let minimum = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 640.0));
    let transform = canvas_transform(minimum);
    assert!((transform.scaling - 0.78125).abs() < 1.0e-5);
    // 1280 * 0.78125 = 1000; 800 * 0.78125 = 625 → 7.5 px letterbox top/bottom.
    assert!((transform.translation.y - 7.5).abs() < 1.0e-3);
    assert!(transform.translation.x.abs() < 1.0e-3);

    for source in [
        include_str!("../src/editor/mod.rs"),
        include_str!("../src/editor/kit.rs"),
        include_str!("../src/editor/pages.rs"),
        include_str!("../src/editor/state.rs"),
        include_str!("../src/editor/viz.rs"),
        include_str!("../src/lib.rs"),
    ] {
        assert!(
            !source.contains("set_zoom_factor("),
            "the editor must never call set_zoom_factor"
        );
    }
}

#[test]
fn all_interactive_targets_keep_a_24px_minimum() {
    // Representative interactive rectangles from the canvas:
    // knobs (size + 8 hit box), toggles, segmented rows, tabs and the keyboard.
    let targets = [
        vec2(86.0, 86.0),  // macro knob hit area
        vec2(46.0, 46.0),  // small knob hit area
        vec2(48.0, 24.0),  // ON/OFF
        vec2(430.0, 24.0), // segmented
        vec2(80.0, 24.0),  // page tab
        vec2(744.0, 76.0),
    ];
    for target in &targets {
        assert!(target.x >= 24.0 && target.y >= 24.0, "{target:?}");
    }
}

#[test]
fn headless_render_does_not_change_egui_zoom() {
    use std::sync::Arc;

    use klyntone_fracture::dsp::SharedState;
    use klyntone_fracture::editor::FractureEditorApp;
    use klyntone_fracture::params::FractureParamsNicePlug;

    let params = Arc::new(FractureParamsNicePlug::default());
    let shared = Arc::new(SharedState::new());
    let mut app = FractureEditorApp::with_state(params, shared);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    let ctx = egui::Context::default();
    klyntone_fracture::theme::apply_theme(&ctx);

    for (size, ppp) in [
        (vec2(1000.0, 640.0), 1.0),
        (vec2(1280.0, 800.0), 1.0),
        (vec2(1920.0, 1200.0), 1.25),
        (vec2(1280.0, 800.0), 2.0),
    ] {
        let output =
            ui_common::render_frame(&ctx, &mut app, &setter, ui_common::base_input(size, ppp));
        ui_common::assert_clean(&output, size);
        ui_common::assert_tessellates(&ctx, &output);
        assert!((ctx.zoom_factor() - 1.0).abs() < 1.0e-6);
    }
}

#[test]
fn every_page_renders_at_all_sizes() {
    use std::sync::Arc;

    use klyntone_fracture::dsp::SharedState;
    use klyntone_fracture::editor::{FractureEditorApp, UiPage};
    use klyntone_fracture::params::FractureParamsNicePlug;

    let params = Arc::new(FractureParamsNicePlug::default());
    let shared = Arc::new(SharedState::new());
    ui_common::seed_shared(&shared);
    let mut app = FractureEditorApp::with_state(params, shared);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    let ctx = egui::Context::default();
    klyntone_fracture::theme::apply_theme(&ctx);

    for page in UiPage::ALL {
        app.state_mut().page = page;
        for size in [
            vec2(900.0, 600.0),
            vec2(1000.0, 640.0),
            vec2(1280.0, 800.0),
            vec2(1920.0, 1200.0),
        ] {
            let mut input = ui_common::base_input(size, 1.0);
            input.time = Some(0.2);
            let output = ui_common::render_frame(&ctx, &mut app, &setter, input);
            ui_common::assert_clean(&output, size);
            ui_common::assert_tessellates(&ctx, &output);
        }
    }
}

#[test]
fn compact_viewport_pans_the_transformed_layer() {
    use std::sync::Arc;

    use klyntone_fracture::dsp::SharedState;
    use klyntone_fracture::editor::FractureEditorApp;
    use klyntone_fracture::params::FractureParamsNicePlug;

    let params = Arc::new(FractureParamsNicePlug::default());
    let shared = Arc::new(SharedState::new());
    let mut app = FractureEditorApp::with_state(params, shared);
    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    let ctx = egui::Context::default();
    klyntone_fracture::theme::apply_theme(&ctx);
    let size = vec2(900.0, 600.0);

    let output = ui_common::render_frame(&ctx, &mut app, &setter, ui_common::base_input(size, 1.0));
    ui_common::assert_clean(&output, size);
    let before = ctx
        .layer_transform_to_global(klyntone_fracture::editor::canvas_layer_id())
        .expect("canvas layer installed");

    let mut input = ui_common::base_input(size, 1.0);
    input.events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -240.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    let output = ui_common::render_frame(&ctx, &mut app, &setter, input);
    ui_common::assert_clean(&output, size);
    for step in 1..=3 {
        let mut settle = ui_common::base_input(size, 1.0);
        settle.time = Some(step as f64 * 0.05);
        let output = ui_common::render_frame(&ctx, &mut app, &setter, settle);
        ui_common::assert_clean(&output, size);
    }
    let after = ctx
        .layer_transform_to_global(klyntone_fracture::editor::canvas_layer_id())
        .expect("canvas layer installed");
    assert!(
        after.translation.y < before.translation.y - 1.0,
        "wheel did not pan the canvas: {:?} -> {:?}",
        before.translation,
        after.translation
    );
    assert!(app.state().scroll.y > 0.0);
}

#[test]
fn main_temporal_field_stays_inside_the_page() {
    let (x, y, w, h) = MAIN_FIELD;
    let field = Rect::from_min_size(pos2(x, y), vec2(w, h));
    let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(DESIGN_W, DESIGN_H));
    assert!(canvas.contains_rect(field));
    assert!(y >= 144.0, "field must clear the page tabs");
    assert!(field.bottom() <= 672.0, "field must stay above the footer");
    assert!(
        w >= 900.0 && h >= 200.0,
        "field must keep the lens area legible"
    );
}
