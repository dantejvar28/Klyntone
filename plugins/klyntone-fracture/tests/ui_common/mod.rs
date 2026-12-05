//! Shared headless harness for the Fracture UI tests.
#![allow(dead_code)]
#![allow(clippy::chunks_exact_to_as_chunks)]

use std::sync::Arc;

use egui::{Color32, ColorImage, Pos2, Rect, pos2};
use nice_plug::context::gui::{GuiContext, GuiContextInner};
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::*;

use klyntone_fracture::editor::FractureEditorApp;

pub struct DummyGuiContext;

impl GuiContextInner for DummyGuiContext {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }

    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        unsafe {
            param._internal_set_normalized_value(normalized);
        }
    }

    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}

    fn get_state(&self) -> PluginState {
        PluginState {
            version: "0.1.0".to_owned(),
            params: Default::default(),
            fields: Default::default(),
        }
    }

    fn set_state(&self, _state: PluginState) {}

    fn request_restart(&self) {}
}

pub fn gui_context() -> GuiContext {
    GuiContext::new(Arc::new(DummyGuiContext))
}

pub fn base_input(size: egui::Vec2, ppp: f32) -> egui::RawInput {
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        time: Some(0.0),
        focused: true,
        ..Default::default()
    };
    if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
        viewport.native_pixels_per_point = Some(ppp);
    }
    input
}

pub fn render_frame(
    ctx: &egui::Context,
    app: &mut FractureEditorApp,
    setter: &ParamSetter<'_>,
    input: egui::RawInput,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, |ui| app.draw(ui, setter));
    output.textures_delta.clear();
    output
}

pub fn render_frame_raw(
    ctx: &egui::Context,
    app: &mut FractureEditorApp,
    setter: &ParamSetter<'_>,
    input: egui::RawInput,
) -> egui::FullOutput {
    ctx.run_ui(input, |ui| app.draw(ui, setter))
}

/// Asserts every shape is finite and stays inside the viewport clip.
pub fn assert_clean(output: &egui::FullOutput, size: egui::Vec2) {
    let allowed = Rect::from_min_size(Pos2::ZERO, size).expand(2.0);
    for (index, clipped) in output.shapes.iter().enumerate() {
        if matches!(&clipped.shape, egui::Shape::Noop) {
            continue;
        }
        if let egui::Shape::Rect(rect) = &clipped.shape
            && rect.fill.a() == 0
            && (rect.stroke.width <= 0.0 || rect.stroke.color.a() == 0)
        {
            continue;
        }
        let bounds = clipped.shape.visual_bounding_rect();
        assert!(
            bounds.is_finite(),
            "non-finite shape {index} at {size:?}: {bounds:?}"
        );
        if clipped.clip_rect.is_positive() {
            assert!(
                allowed.contains_rect(clipped.clip_rect),
                "clip {:?} escaped the {size:?} viewport",
                clipped.clip_rect
            );
        }
    }
}

pub fn assert_tessellates(ctx: &egui::Context, output: &egui::FullOutput) {
    let primitives = ctx.tessellate(output.shapes.clone(), 1.0);
    assert!(!primitives.is_empty(), "editor tessellated to nothing");
    for primitive in primitives {
        if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
            assert!(!mesh.indices.is_empty());
            for vertex in mesh.vertices {
                assert!(vertex.pos.is_finite());
            }
        }
    }
}

pub fn apply_textures(
    textures: &mut std::collections::HashMap<egui::TextureId, ColorImage>,
    delta: &egui::TexturesDelta,
) {
    for (id, image_deltas) in &delta.set {
        for image_delta in image_deltas {
            let egui::ImageData::Color(image) = &image_delta.image;
            match image_delta.pos {
                None => {
                    textures.insert(*id, (**image).clone());
                }
                Some([x, y]) => {
                    if let Some(target) = textures.get_mut(id) {
                        for row in 0..image.size[1] {
                            for col in 0..image.size[0] {
                                let tx = x + col;
                                let ty = y + row;
                                if tx < target.size[0] && ty < target.size[1] {
                                    target.pixels[ty * target.size[0] + tx] =
                                        image.pixels[row * image.size[0] + col];
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn rasterize(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    primitives: &[egui::ClippedPrimitive],
    textures: &std::collections::HashMap<egui::TextureId, ColorImage>,
) {
    for clipped in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
            continue;
        };
        let texture = textures.get(&mesh.texture_id);
        let clip = clipped.clip_rect;
        for triangle in mesh.indices.chunks_exact(3) {
            let v0 = &mesh.vertices[triangle[0] as usize];
            let v1 = &mesh.vertices[triangle[1] as usize];
            let v2 = &mesh.vertices[triangle[2] as usize];
            let area = edge(v0.pos, v1.pos, v2.pos);
            if area.abs() < 1.0e-6 {
                continue;
            }
            let min_x = v0
                .pos
                .x
                .min(v1.pos.x)
                .min(v2.pos.x)
                .floor()
                .max(clip.left());
            let max_x = v0
                .pos
                .x
                .max(v1.pos.x)
                .max(v2.pos.x)
                .ceil()
                .min(clip.right());
            let min_y = v0.pos.y.min(v1.pos.y).min(v2.pos.y).floor().max(clip.top());
            let max_y = v0
                .pos
                .y
                .max(v1.pos.y)
                .max(v2.pos.y)
                .ceil()
                .min(clip.bottom());
            for y in min_y.max(0.0) as usize..max_y.min(height as f32) as usize {
                for x in min_x.max(0.0) as usize..max_x.min(width as f32) as usize {
                    let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = edge(v1.pos, v2.pos, p) / area;
                    let w1 = edge(v2.pos, v0.pos, p) / area;
                    let w2 = edge(v0.pos, v1.pos, p) / area;
                    if w0 < -0.0001 || w1 < -0.0001 || w2 < -0.0001 {
                        continue;
                    }
                    let uv = pos2(
                        v0.uv.x * w0 + v1.uv.x * w1 + v2.uv.x * w2,
                        v0.uv.y * w0 + v1.uv.y * w1 + v2.uv.y * w2,
                    );
                    let color = color_lerp(v0.color, v1.color, v2.color, w0, w1, w2);
                    let texel = texture
                        .map(|image| sample_texture(image, uv.x, uv.y))
                        .unwrap_or([255, 255, 255, 255]);
                    let src = [
                        (color[0] as u16 * texel[0] as u16 / 255) as u8,
                        (color[1] as u16 * texel[1] as u16 / 255) as u8,
                        (color[2] as u16 * texel[2] as u16 / 255) as u8,
                        (color[3] as u16 * texel[3] as u16 / 255) as u8,
                    ];
                    blend(&mut pixels[(y * width + x) * 4..][..4], src);
                }
            }
        }
    }
}

fn edge(a: Pos2, b: Pos2, c: Pos2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn color_lerp(c0: Color32, c1: Color32, c2: Color32, w0: f32, w1: f32, w2: f32) -> [u8; 4] {
    let channel = |a: u8, b: u8, c: u8| {
        ((a as f32 * w0 + b as f32 * w1 + c as f32 * w2).clamp(0.0, 255.0)) as u8
    };
    [
        channel(c0.r(), c1.r(), c2.r()),
        channel(c0.g(), c1.g(), c2.g()),
        channel(c0.b(), c1.b(), c2.b()),
        channel(c0.a(), c1.a(), c2.a()),
    ]
}

fn sample_texture(image: &ColorImage, u: f32, v: f32) -> [u8; 4] {
    let x = (u.clamp(0.0, 1.0) * (image.size[0].saturating_sub(1)) as f32).round() as usize;
    let y = (v.clamp(0.0, 1.0) * (image.size[1].saturating_sub(1)) as f32).round() as usize;
    let color = image.pixels[y * image.size[0] + x];
    [color.r(), color.g(), color.b(), color.a()]
}

fn blend(dst: &mut [u8], src: [u8; 4]) {
    let alpha = src[3] as f32 / 255.0;
    for channel in 0..3 {
        dst[channel] = (src[channel] as f32 * alpha + dst[channel] as f32 * (1.0 - alpha)) as u8;
    }
    dst[3] = 255;
}

/// Seeds a plausible performance state for screenshots.
pub fn seed_shared(shared: &klyntone_fracture::dsp::SharedState) {
    for (index, note) in [52_u8, 59, 64, 67].iter().enumerate() {
        shared.publish_voice(index, *note, 0.0, 1);
    }
    for (index, pressure) in [0.0_f32, 0.55, 0.92, 0.18].iter().enumerate() {
        shared.publish_voice(index, 52 + index as u8, *pressure, 1);
    }
    shared.set_active_voices(4);
    shared.set_cpu(9.0);
    shared.set_peaks(0.72, 0.61);
    shared.set_tempo(120.0);
}

pub fn write_png(path: &std::path::Path, width: usize, height: usize, pixels: &[u8]) {
    use std::io::BufWriter;
    let file = std::fs::File::create(path).expect("create snapshot");
    let mut encoder = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer.write_image_data(pixels).expect("png pixels");
}
