use egui::{
    Color32, Context, CornerRadius, CursorIcon, Painter, Rect, Response, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};

use crate::theme::{ACCENT, BG_HOVER, BG_PANEL, GRID_FAINT, TEXT_DIM};

// The app draws icons at 15–16 logical px, so the embedded PNGs are the 32 px
// export (2× of the redrawn 16 px master): sharp at 1× and on HiDPI.
// Masters live in `assets/icons/src/{24,16}` and PNGs in
// `assets/icons/png/{16,20,24,32}`; regenerate with
// `packaging/generate-ui-icons.sh`.

/// Embedded vector icons, generated from `assets/icons/src/*` with Inkscape.
/// Style: 1.5 px stroke on a 24 px grid, 20 × 20 optical area, round caps and
/// joins, no fills except the record dot. The 16 px versions are redrawn with
/// a 1.25 px stroke and a 14 × 14 area, not scaled.
macro_rules! icon_set {
    ($($field:ident => $file:literal,)*) => {
        pub struct IconSet {
            /// Brand wordmark. Not part of the regenerated UI icon set.
            pub logo: TextureHandle,
            $(
                #[doc = concat!("`assets/icons/src/24/", $file, ".svg`")]
                pub $field: TextureHandle,
            )*
        }

        impl IconSet {
            pub fn load(ctx: &Context) -> Self {
                Self {
                    logo: load(
                        ctx,
                        "logo",
                        include_bytes!("../../../assets/icons/png/logo.png"),
                    ),
                    $(
                        $field: load(
                            ctx,
                            $file,
                            include_bytes!(concat!(
                                "../../../assets/icons/png/32/", $file, ".png"
                            )),
                        ),
                    )*
                }
            }
        }
    };
}

icon_set! {
    // ------------------------------------------------------------ transport
    volume => "volume",
    play => "play",
    pause => "pause",
    stop => "stop",
    record => "record",
    skip_start => "skip-start",
    close => "close",
    // ------------------------------------------------------- channel strip
    mute => "mute",
    solo => "solo",
    arm => "arm",
    pan_center => "pan-center",
    pan_left => "pan-left",
    pan_right => "pan-right",
    zoom_out => "zoom-out",
    zoom_in => "zoom-in",
    snap => "snap",
    gain => "gain",
    plus => "plus",
    minus => "minus",
    // ---------------------------------------------------------------- files
    save => "save",
    save_as => "save-as",
    file_plus => "file-plus",
    folder_open => "folder-open",
    history_restore => "history-restore",
    audio_import => "audio-import",
    film_import => "film-import",
    audio_export => "audio-export",
    film_export => "film-export",
    log_out => "log-out",
    // ----------------------------------------------------------------- edit
    undo => "undo",
    redo => "redo",
    scissors => "scissors",
    trash => "trash",
    // --------------------------------------------------------------- tracks
    track_add_audio => "track-add-audio",
    track_add_instrument => "track-add-instrument",
    track_add_video => "track-add-video",
    track_add_bus => "track-add-bus",
    midi_clip => "midi-clip",
    waveform_edit => "waveform-edit",
    piano => "piano",
    // ----------------------------------------------------------------- view
    fit_width => "fit-width",
    keyboard => "keyboard",
    settings => "settings",
    shield_check => "shield-check",
    puzzle => "puzzle",
    plug_bridge => "plug-bridge",
    info => "info",
    waveform_down => "waveform-down",
    chevron_up => "chevron-up",
    chevron_down => "chevron-down",
    rotate_ccw => "rotate-ccw",
    curve => "curve",
    // -------------------------------------------------------------- presets
    preset_save => "preset-save",
    preset_load => "preset-load",
    // ----------------------------------------------------------------- misc
    download => "download",
    folder => "folder",
    external_link => "external-link",
    copy => "copy",
    refresh => "refresh",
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
        (BG_HOVER, Stroke::new(1.2, ACCENT.gamma_multiply(0.55)))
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
