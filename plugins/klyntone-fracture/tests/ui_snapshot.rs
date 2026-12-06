//! Headless 1280 × 800 editor snapshot (`design/editor-real.png`).
//!
//! A tiny software rasterizer consumes egui's tessellated meshes, so the test
//! needs no window, GPU or audio device. It also validates that every shape is
//! finite and clipped to the canvas.
#![allow(clippy::chunks_exact_to_as_chunks)]

mod ui_common;

use std::collections::HashMap;
use std::sync::Arc;

use egui::{ColorImage, Vec2, vec2};

use klyntone_fracture::dsp::SharedState;
use klyntone_fracture::editor::FractureEditorApp;
use klyntone_fracture::params::FractureParamsNicePlug;
use nice_plug::prelude::*;

fn render_main_pixels() -> (Vec<u8>, usize, usize) {
    render_main_pixels_with(|_| {})
}

fn render_main_pixels_with(
    configure: impl FnOnce(&FractureParamsNicePlug),
) -> (Vec<u8>, usize, usize) {
    let size = vec2(1280.0, 800.0);
    let params = Arc::new(FractureParamsNicePlug::default());
    configure(&params);
    let shared = Arc::new(SharedState::new());
    ui_common::seed_shared(&shared);
    let mut app = FractureEditorApp::with_state(params, shared);
    app.state_mut().page = klyntone_fracture::editor::UiPage::Main;

    let gui = ui_common::gui_context();
    let setter = gui.param_setter();
    let ctx = egui::Context::default();
    klyntone_fracture::theme::apply_theme(&ctx);

    let mut textures: HashMap<egui::TextureId, ColorImage> = HashMap::new();
    let mut last_primitives = Vec::new();
    for frame in 0..3 {
        let mut input = ui_common::base_input(size, 1.0);
        input.time = Some(frame as f64 * 0.05);
        let output = ui_common::render_frame_raw(&ctx, &mut app, &setter, input);
        ui_common::assert_clean(&output, size);
        ui_common::apply_textures(&mut textures, &output.textures_delta);
        let mut output = output;
        output.textures_delta.clear();
        last_primitives = ctx.tessellate(output.shapes, 1.0);
    }
    assert!(!last_primitives.is_empty(), "editor drew nothing");

    let width = size.x.round() as usize;
    let height = size.y.round() as usize;
    let mut pixels = vec![0u8; width * height * 4];
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[0x0B, 0x07, 0x14, 0xFF]);
    }
    ui_common::rasterize(&mut pixels, width, height, &last_primitives, &textures);
    (pixels, width, height)
}

#[test]
fn ui_snapshot_writes_editor_real_png() {
    let (pixels, width, height) = render_main_pixels();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("design")
        .join("editor-real.png");
    ui_common::write_png(&path, width, height, &pixels);
    let meta = std::fs::metadata(&path).expect("snapshot exists");
    assert!(meta.len() > 20_000, "snapshot is suspiciously small");
    println!("wrote {}", path.display());
}

#[test]
fn temporal_field_shows_the_lensing_palette() {
    let (pixels, width, _height) = render_main_pixels();
    let mut cyan = 0usize;
    let mut magenta = 0usize;
    let mut amber = 0usize;
    let mut horizon = 0usize;
    for y in 144..384usize {
        for x in 252..1256usize {
            let i = (y * width + x) * 4;
            let (r, g, b) = (pixels[i], pixels[i + 1], pixels[i + 2]);
            if g > 120 && b > 150 && r < 120 {
                cyan += 1;
            }
            if r > 120 && b > 130 && g < 125 {
                magenta += 1;
            }
            if r > 140 && g > 95 && b < 110 {
                amber += 1;
            }
            if r < 4 && g < 4 && b < 4 {
                horizon += 1;
            }
        }
    }
    assert!(cyan > 300, "cyan lensing/disk pixels missing: {cyan}");
    assert!(magenta > 300, "magenta disk pixels missing: {magenta}");
    assert!(amber > 250, "amber disk/flare pixels missing: {amber}");
    assert!(horizon > 900, "event horizon is not dark enough: {horizon}");
}

#[test]
fn snapshot_is_stable_at_125_and_2x() {
    // The canvas is scale-to-fit; the ppp only changes tessellation density.
    for (size, ppp) in [(vec2(1600.0, 1000.0), 1.25), (vec2(1280.0, 800.0), 2.0)] {
        let params = Arc::new(FractureParamsNicePlug::default());
        let shared = Arc::new(SharedState::new());
        ui_common::seed_shared(&shared);
        let mut app = FractureEditorApp::with_state(params, shared);
        let gui = ui_common::gui_context();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        klyntone_fracture::theme::apply_theme(&ctx);
        let output =
            ui_common::render_frame(&ctx, &mut app, &setter, ui_common::base_input(size, ppp));
        ui_common::assert_clean(&output, size);
        ui_common::assert_tessellates(&ctx, &output);
        assert!((ctx.zoom_factor() - 1.0).abs() < 1.0e-6);
    }
}

#[test]
fn snapshot_dimensions_are_the_design_canvas() {
    let dims = Vec2::new(
        klyntone_fracture::editor::DESIGN_W,
        klyntone_fracture::editor::DESIGN_H,
    );
    assert_eq!(dims, vec2(1280.0, 800.0));
}

#[test]
#[ignore = "QA: writes every page to /tmp/opencode/fracture-pages"]
fn qa_all_pages() {
    let dir = std::path::Path::new("/tmp/opencode/fracture-pages");
    std::fs::create_dir_all(dir).expect("create qa dir");
    for page in klyntone_fracture::editor::UiPage::ALL {
        let size = vec2(1280.0, 800.0);
        let params = Arc::new(FractureParamsNicePlug::default());
        let shared = Arc::new(SharedState::new());
        ui_common::seed_shared(&shared);
        let mut app = FractureEditorApp::with_state(params, shared);
        app.state_mut().page = page;
        let gui = ui_common::gui_context();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        klyntone_fracture::theme::apply_theme(&ctx);
        let mut textures: HashMap<egui::TextureId, ColorImage> = HashMap::new();
        let mut last = Vec::new();
        for frame in 0..3 {
            let mut input = ui_common::base_input(size, 1.0);
            input.time = Some(frame as f64 * 0.05);
            let mut output = ui_common::render_frame_raw(&ctx, &mut app, &setter, input);
            ui_common::apply_textures(&mut textures, &output.textures_delta);
            output.textures_delta.clear();
            last = ctx.tessellate(output.shapes, 1.0);
        }
        let width = size.x as usize;
        let height = size.y as usize;
        let mut pixels = vec![0u8; width * height * 4];
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0x0B, 0x07, 0x14, 0xFF]);
        }
        ui_common::rasterize(&mut pixels, width, height, &last, &textures);
        let name = format!("{:?}.png", page).to_lowercase();
        ui_common::write_png(&dir.join(name), width, height, &pixels);
    }

    for (tag, page, browser, adv, init) in [
        (
            "browser",
            klyntone_fracture::editor::UiPage::Main,
            true,
            false,
            false,
        ),
        (
            "browser-scrolled",
            klyntone_fracture::editor::UiPage::Main,
            true,
            false,
            false,
        ),
        (
            "advanced",
            klyntone_fracture::editor::UiPage::Fracture,
            false,
            true,
            false,
        ),
        (
            "init",
            klyntone_fracture::editor::UiPage::Main,
            false,
            false,
            true,
        ),
        (
            "collapse",
            klyntone_fracture::editor::UiPage::Temporal,
            false,
            false,
            false,
        ),
    ] {
        let size = vec2(1280.0, 800.0);
        let params = Arc::new(FractureParamsNicePlug::default());
        let shared = Arc::new(SharedState::new());
        ui_common::seed_shared(&shared);
        let mut app = FractureEditorApp::with_state(params, shared);
        app.state_mut().page = page;
        app.state_mut().browser_open = browser;
        app.state_mut().adv_open = adv;
        app.state_mut().init_confirm = init;
        if tag == "collapse" {
            app.state_mut().temporal_tab = klyntone_fracture::editor::TemporalTab::Collapse;
        }
        if tag == "browser-scrolled" {
            app.state_mut().browser_scroll = 170.0;
        }
        let gui = ui_common::gui_context();
        let setter = gui.param_setter();
        let ctx = egui::Context::default();
        klyntone_fracture::theme::apply_theme(&ctx);
        let mut textures: HashMap<egui::TextureId, ColorImage> = HashMap::new();
        let mut last = Vec::new();
        for frame in 0..3 {
            let mut input = ui_common::base_input(size, 1.0);
            input.time = Some(frame as f64 * 0.05);
            let mut output = ui_common::render_frame_raw(&ctx, &mut app, &setter, input);
            ui_common::apply_textures(&mut textures, &output.textures_delta);
            output.textures_delta.clear();
            last = ctx.tessellate(output.shapes, 1.0);
        }
        let width = size.x as usize;
        let height = size.y as usize;
        let mut pixels = vec![0u8; width * height * 4];
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0x0B, 0x07, 0x14, 0xFF]);
        }
        ui_common::rasterize(&mut pixels, width, height, &last, &textures);
        ui_common::write_png(&dir.join(format!("{tag}.png")), width, height, &pixels);
    }
}

#[test]
fn temporal_field_reacts_to_freeze_and_collapse() {
    let (base, width, _height) = render_main_pixels();
    let (variant, _variant_width, _variant_height) = render_main_pixels_with(|params| unsafe {
        params
            .tc_freeze
            .as_ptr()
            ._internal_set_normalized_value(1.0);
        params
            .tc_amount
            .as_ptr()
            ._internal_set_normalized_value(0.9);
        params
            .macro_collapse
            .as_ptr()
            ._internal_set_normalized_value(1.0);
        params
            .tm_rate_hz
            .as_ptr()
            ._internal_set_normalized_value(0.8);
    });
    let mut changed = 0usize;
    for y in 144..384usize {
        for x in 252..1256usize {
            let i = (y * width + x) * 4;
            if (base[i] as i16 - variant[i] as i16).abs() > 8
                || (base[i + 1] as i16 - variant[i + 1] as i16).abs() > 8
                || (base[i + 2] as i16 - variant[i + 2] as i16).abs() > 8
            {
                changed += 1;
            }
        }
    }
    assert!(
        changed > 1_500,
        "freeze/collapse/TM did not visibly change the field: {changed} px"
    );
}
