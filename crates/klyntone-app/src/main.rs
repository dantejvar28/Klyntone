mod agent_controller;
mod app;
mod automation_editor;
mod catalog;
mod computer_keyboard;
mod editor_control_bar;
mod export_job;
mod export_settings;
mod import;
mod live_bridge;
#[cfg(target_os = "linux")]
mod midi_input;
#[cfg(not(target_os = "linux"))]
#[path = "platform/midi_windows.rs"]
mod midi_input;
#[cfg(target_os = "linux")]
mod native_editor;
#[cfg(not(target_os = "linux"))]
#[path = "platform/editor_windows.rs"]
mod native_editor;
mod platform;
mod project_load;
pub(crate) use klyntone_audio::{plugin_instances, plugin_state, project_processor};
mod screen_keyboard;
mod settings;
mod setup_check;
mod voice_capture;
#[cfg(target_os = "linux")]
mod windows_bridge;
#[cfg(not(target_os = "linux"))]
#[path = "platform/bridge_windows.rs"]
mod windows_bridge;

use std::path::PathBuf;

use app::KlyntoneApp;
use klyntone_i18n::{Language, TextKey, set_language, tr, tr_fmt};
use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("klyntone=info,warn")),
        )
        .with_target(false)
        .compact()
        .init();
    #[cfg(target_os = "windows")]
    platform::hang_watchdog::start_if_enabled();

    let settings = settings::Settings::load();
    set_language(settings.language.unwrap_or_else(Language::detect_system));

    let mut initial_project = None;
    let mut autoplay = false;
    let mut sample_editor = false;
    let mut midi_demo = false;
    let mut piano_roll = false;
    let mut render_vsti: Option<String> = None;
    let mut record_seconds: Option<f32> = None;
    let mut recover_autosave = false;
    let mut normalize_sample = false;
    let mut apply_plugin: Option<String> = None;
    let mut master_plugin: Option<String> = None;
    let mut export_audio: Option<PathBuf> = None;
    let mut export_video: Option<PathBuf> = None;
    let mut live_socket: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project" | "-p" => {
                initial_project = args.next().map(PathBuf::from);
            }
            "--live-socket" => {
                live_socket = args.next().map(PathBuf::from);
            }
            "--play" => {
                autoplay = true;
            }
            "--sample-editor" => {
                sample_editor = true;
            }
            "--midi-demo" => {
                midi_demo = true;
            }
            "--piano-roll" => {
                piano_roll = true;
            }
            "--render-vsti" => {
                render_vsti = args.next();
            }
            "--record-seconds" => {
                record_seconds = args.next().and_then(|value| value.parse().ok());
            }
            "--normalize-sample" => {
                normalize_sample = true;
            }
            "--recover-autosave" => {
                recover_autosave = true;
            }
            "--apply-plugin" => {
                apply_plugin = args.next();
            }
            "--master-plugin" => {
                master_plugin = args.next();
            }
            "--export-audio" => {
                export_audio = args.next().map(PathBuf::from);
            }
            "--export-video" => {
                export_video = args.next().map(PathBuf::from);
            }
            "--help" | "-h" => {
                println!("Klyntone {}", env!("CARGO_PKG_VERSION"));
                println!();
                println!("{}", tr(TextKey::ModCliUsageHeader));
                println!("{}", tr(TextKey::ModCliUsageProject));
                println!("{}", tr(TextKey::ModCliUsageProjectFlag));
                println!("{}", tr(TextKey::ModCliUsagePlay));
                println!("{}", tr(TextKey::ModCliUsageExportAudio));
                println!("{}", tr(TextKey::ModCliUsageExportVideo));
                println!();
                println!("{}", tr(TextKey::ModCliVarsHeader));
                println!("{}", tr(TextKey::ModCliVarRustLog));
                return Ok(());
            }
            "--version" | "-V" => {
                println!("Klyntone {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            other if !other.starts_with('-') => {
                initial_project = Some(PathBuf::from(other));
            }
            other => {
                eprintln!("{}", tr_fmt(TextKey::ModCliUnknownArg, &[("arg", other)]));
            }
        }
    }

    let wine_prefix = settings
        .windows_wine_prefix
        .clone()
        .unwrap_or_else(windows_bridge::default_wine_prefix);
    windows_bridge::ensure_wine_prefix(&wine_prefix);
    windows_bridge::ensure_bridge_path();

    if let Err(error) = klyntone_media::init() {
        tracing::error!(%error, "no se pudo inicializar FFmpeg");
    }

    if export_audio.is_some() || export_video.is_some() {
        let Some(project) = initial_project.as_ref() else {
            eprintln!("{}", tr(TextKey::ModCliMissingProject));
            std::process::exit(2);
        };
        let result = if let Some(output) = &export_audio {
            app::export_audio_project(project, output)
        } else if let Some(output) = &export_video {
            app::export_video_project(project, output)
        } else {
            unreachable!()
        };
        match result {
            Ok(()) => {
                let path = export_audio.or(export_video).unwrap();
                println!(
                    "{}",
                    tr_fmt(
                        TextKey::ModCliExported,
                        &[("path", &path.display().to_string())],
                    )
                );
                return Ok(());
            }
            Err(error) => {
                eprintln!(
                    "{}",
                    tr_fmt(TextKey::ModCliExportError, &[("error", &error.to_string())])
                );
                std::process::exit(1);
            }
        }
    }

    let app_icon = eframe::icon_data::from_png_bytes(include_bytes!(
        "../../../packaging/icons/hicolor/256x256/apps/klyntone.png"
    ))
    .expect("embedded app icon must be a valid PNG");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Klyntone")
            .with_app_id("klyntone")
            .with_inner_size(egui::vec2(1440.0, 900.0))
            .with_min_inner_size(egui::vec2(960.0, 600.0))
            .with_icon(app_icon),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "Klyntone",
        options,
        Box::new(move |cc| {
            let mut app = KlyntoneApp::new(cc, initial_project, live_socket);
            if sample_editor {
                app.open_first_clip_editor();
            }
            if midi_demo {
                app.create_midi_demo();
            }
            if piano_roll {
                app.open_first_midi_clip();
            }
            if let Some(name) = render_vsti {
                app.auto_render_vsti(&name);
            }
            if normalize_sample {
                app.auto_normalize_sample();
            }
            if recover_autosave {
                app.recover_autosave();
            }
            if let Some(name) = apply_plugin {
                app.auto_apply_plugin(&name);
            }
            if let Some(name) = master_plugin {
                app.auto_add_master_plugin(&name);
            }
            if let Some(seconds) = record_seconds {
                app.schedule_auto_record(seconds);
            } else if autoplay {
                app.start_playback();
            }
            Ok(Box::new(app))
        }),
    )
}
