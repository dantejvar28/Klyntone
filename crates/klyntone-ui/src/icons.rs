use egui::{
    Color32, Context, CornerRadius, Painter, Rect, Response, Sense, TextureHandle, TextureOptions,
    Ui, Vec2, pos2, vec2,
};

use crate::theme::{ACCENT, BG_RAISED, TEXT_DIM};

/// Embedded vector icons, exported from `assets/icons/*.svg` with Inkscape.
pub struct IconSet {
    pub play: TextureHandle,
    pub pause: TextureHandle,
    pub stop: TextureHandle,
    pub record: TextureHandle,
    pub skip_start: TextureHandle,
    pub close: TextureHandle,
    pub mute: TextureHandle,
    pub solo: TextureHandle,
    pub arm: TextureHandle,
}

impl IconSet {
    pub fn load(ctx: &Context) -> Self {
        Self {
            play: load(
                ctx,
                "play",
                include_bytes!("../../../assets/icons/png/play.png"),
            ),
            pause: load(
                ctx,
                "pause",
                include_bytes!("../../../assets/icons/png/pause.png"),
            ),
            stop: load(
                ctx,
                "stop",
                include_bytes!("../../../assets/icons/png/stop.png"),
            ),
            record: load(
                ctx,
                "record",
                include_bytes!("../../../assets/icons/png/record.png"),
            ),
            skip_start: load(
                ctx,
                "skip-start",
                include_bytes!("../../../assets/icons/png/skip-start.png"),
            ),
            close: load(
                ctx,
                "close",
                include_bytes!("../../../assets/icons/png/close.png"),
            ),
            mute: load(
                ctx,
                "mute",
                include_bytes!("../../../assets/icons/png/mute.png"),
            ),
            solo: load(
                ctx,
                "solo",
                include_bytes!("../../../assets/icons/png/solo.png"),
            ),
            arm: load(
                ctx,
                "arm",
                include_bytes!("../../../assets/icons/png/arm.png"),
            ),
        }
    }
}

fn load(ctx: &Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let image = image::load_from_memory(bytes)
        .expect("embedded icon must decode")
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    ctx.load_texture(
        format!("klyntone-icon-{name}"),
        color,
        TextureOptions::LINEAR,
    )
}

/// Paints a white icon texture with the given tint.
pub fn paint_icon(painter: &Painter, texture: &TextureHandle, rect: Rect, tint: Color32) {
    painter.image(
        texture.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
}

/// Square icon button with a subtle hover background.
pub fn icon_button(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: f32,
    tint: Color32,
    tooltip: &str,
) -> Response {
    icon_button_impl(ui, texture, size, tint, tooltip, false, true)
}

/// Icon button that can show an active background and be disabled.
pub fn icon_button_active(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: f32,
    tint: Color32,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    icon_button_impl(ui, texture, size, tint, tooltip, active, enabled)
}

fn icon_button_impl(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: f32,
    tint: Color32,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(size + 12.0, size + 8.0), sense);
    let hovered = enabled && response.hovered();
    let background = if active {
        ACCENT.gamma_multiply(0.20)
    } else if hovered {
        BG_RAISED
    } else {
        Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), background);
    let icon_tint = if enabled {
        tint
    } else {
        TEXT_DIM.gamma_multiply(0.45)
    };
    paint_icon(
        ui.painter(),
        texture,
        Rect::from_center_size(rect.center(), Vec2::splat(size)),
        icon_tint,
    );
    response.on_hover_text(tooltip)
}
