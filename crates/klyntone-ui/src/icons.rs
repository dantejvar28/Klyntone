use egui::{
    Color32, Context, CornerRadius, CursorIcon, Painter, Rect, Response, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};

use crate::theme::{ACCENT, BG_PANEL, GRID_FAINT, TEXT_DIM};

/// Embedded vector icons, exported from `assets/icons/*.svg` with Inkscape.
pub struct IconSet {
    pub logo: TextureHandle,
    pub volume: TextureHandle,
    pub play: TextureHandle,
    pub pause: TextureHandle,
    pub stop: TextureHandle,
    pub record: TextureHandle,
    pub skip_start: TextureHandle,
    pub close: TextureHandle,
    pub mute: TextureHandle,
    pub solo: TextureHandle,
    pub arm: TextureHandle,
    pub pan_center: TextureHandle,
    pub pan_left: TextureHandle,
    pub pan_right: TextureHandle,
    pub zoom_out: TextureHandle,
    pub zoom_in: TextureHandle,
    pub snap: TextureHandle,
    pub gain: TextureHandle,
    pub plus: TextureHandle,
}

impl IconSet {
    pub fn load(ctx: &Context) -> Self {
        Self {
            logo: load(
                ctx,
                "logo",
                include_bytes!("../../../assets/icons/png/logo.png"),
            ),
            volume: load(
                ctx,
                "volume",
                include_bytes!("../../../assets/icons/png/volume.png"),
            ),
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
            pan_center: load(
                ctx,
                "pan-center",
                include_bytes!("../../../assets/icons/png/pan-center.png"),
            ),
            pan_left: load(
                ctx,
                "pan-left",
                include_bytes!("../../../assets/icons/png/pan-left.png"),
            ),
            pan_right: load(
                ctx,
                "pan-right",
                include_bytes!("../../../assets/icons/png/pan-right.png"),
            ),
            zoom_out: load(
                ctx,
                "zoom-out",
                include_bytes!("../../../assets/icons/png/zoom-out.png"),
            ),
            zoom_in: load(
                ctx,
                "zoom-in",
                include_bytes!("../../../assets/icons/png/zoom-in.png"),
            ),
            snap: load(
                ctx,
                "snap",
                include_bytes!("../../../assets/icons/png/snap.png"),
            ),
            gain: load(
                ctx,
                "gain",
                include_bytes!("../../../assets/icons/png/gain.png"),
            ),
            plus: load(
                ctx,
                "plus",
                include_bytes!("../../../assets/icons/png/plus.png"),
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

/// Small non-interactive icon used as a control label.
pub fn icon_label(ui: &mut Ui, texture: &TextureHandle, size: f32, tint: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_icon(ui.painter(), texture, rect, tint);
    response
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

/// Square icon button with a hover/pressed background.
pub fn icon_button(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: f32,
    tint: Color32,
    tooltip: &str,
) -> Response {
    icon_button_impl(ui, texture, size, tint, tooltip, false, true, false, ACCENT)
}

/// Icon button with a visible framed base, hover/pressed state and an optional
/// active state with its own highlight colour.
pub fn icon_button_framed(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: f32,
    tint: Color32,
    tooltip: &str,
    active: bool,
    active_color: Color32,
) -> Response {
    icon_button_impl(
        ui,
        texture,
        size,
        tint,
        tooltip,
        active,
        true,
        true,
        active_color,
    )
}

/// Unframed icon button with an active state (used by compact controls).
pub fn icon_button_active(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: f32,
    tint: Color32,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    icon_button_impl(
        ui, texture, size, tint, tooltip, active, enabled, false, ACCENT,
    )
}

fn icon_button_impl(
    ui: &mut Ui,
    texture: &TextureHandle,
    size: f32,
    tint: Color32,
    tooltip: &str,
    active: bool,
    enabled: bool,
    framed: bool,
    active_color: Color32,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(size + 12.0, size + 8.0), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, stroke) = if active {
        (
            active_color.gamma_multiply(0.28),
            Stroke::new(1.2, active_color),
        )
    } else if pressed {
        (ACCENT.gamma_multiply(0.42), Stroke::new(1.5, ACCENT))
    } else if hovered {
        (
            Color32::from_rgb(53, 62, 75),
            Stroke::new(1.2, ACCENT.gamma_multiply(0.55)),
        )
    } else if framed {
        (BG_PANEL, Stroke::new(1.0, GRID_FAINT))
    } else {
        (Color32::TRANSPARENT, Stroke::NONE)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), fill);
    if stroke != Stroke::NONE {
        painter.rect_stroke(rect, CornerRadius::same(5), stroke, StrokeKind::Inside);
    }
    let icon_tint = if !enabled {
        TEXT_DIM.gamma_multiply(0.45)
    } else if active || pressed {
        Color32::WHITE
    } else {
        tint
    };
    paint_icon(
        painter,
        texture,
        Rect::from_center_size(rect.center(), Vec2::splat(size)),
        icon_tint,
    );
    response.on_hover_text(tooltip).on_hover_cursor(if enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::Default
    })
}
