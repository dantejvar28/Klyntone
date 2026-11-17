use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, RichText, Sense, Vec2};
use klyntone_audio::{
    AudioEngine, ClipMix, EngineConfig, EngineHandle, InputConfig, InputEngine, InputHandle,
    MixSnapshot, TrackMix, list_input_devices, list_output_devices, render_block,
};
use klyntone_core::{
    Asset, AssetId, AssetKind, Clip, InputSource, Project, ProjectHistory, ProjectResult,
    TrackKind, VideoInfo, format_timecode, samples_to_seconds, seconds_to_samples,
};
use klyntone_media::{PeakPyramid, RgbaFrame};
use klyntone_plugin::{PluginCache, PluginInfo, PluginScanner};
use klyntone_ui::{
    SampleEditor, TimelineAction, TimelineState, TimelineWidget, VideoMonitor, VideoPanelPosition,
    apply_theme, theme,
};

use crate::settings::Settings;

const STATUS_DURATION: Duration = Duration::from_secs(7);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Inspector,
    Mixer,
    Plugins,
}

impl InspectorTab {
    fn label(self) -> &'static str {
        match self {
            Self::Inspector => "Inspector",
            Self::Mixer => "Mezclador",
            Self::Plugins => "Plugins",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum MenuAction {
    New,
    Open,
    Save,
    SaveAs,
    ImportAudio,
    ImportVideo,
    ExportAudio,
    ExportVideo,
    Undo,
    Redo,
    SplitAtPlayhead,
    DeleteClip,
    SampleEditor,
    AddAudioTrack,
    AddInstrumentTrack,
    AddVideoTrack,
    ZoomFit,
    SetVideoPanel(VideoPanelPosition),
    ToggleTestTone,
    Settings,
    About,
    Quit,
}

#[derive(Debug, Clone, Copy)]
enum TransportAction {
    PlayPause,
    Stop,
    ToggleRecord,
}

fn build_mix_snapshot(
    project: &Project,
    audio_cache: &HashMap<AssetId, Arc<Vec<f32>>>,
    asset_channels: &HashMap<AssetId, u16>,
) -> MixSnapshot {
    let any_solo = project.any_solo();
    let tracks = project
        .tracks
        .iter()
        .filter(|track| {
            matches!(track.kind, TrackKind::Audio | TrackKind::Instrument) && !track.muted
        })
        .map(|track| {
            let clips = track
                .clips
                .iter()
                .filter_map(|clip| {
                    let pcm = audio_cache.get(&clip.asset_id)?.clone();
                    let channels = *asset_channels.get(&clip.asset_id).unwrap_or(&2);
                    Some(ClipMix {
                        start: clip.start,
                        offset: clip.offset,
                        duration: clip.duration,
                        fade_in: clip.fade_in,
                        fade_out: clip.fade_out,
                        gain_db: clip.gain_db,
                        channels,
                        pcm,
                    })
                })
                .collect();
            TrackMix {
                gain_db: track.gain_db,
                pan: track.pan,
                muted: !(!track.muted && (!any_solo || track.solo)),
                clips,
            }
        })
        .collect();

    MixSnapshot {
        sample_rate: project.sample_rate,
        master_gain_db: project.master_gain_db,
        tracks,
    }
}

fn render_mix(snapshot: &MixSnapshot, duration_samples: i64) -> (Vec<f32>, u16) {
    let duration = duration_samples.max(0);
    let channels = 2usize;
    let mut output = vec![0.0f32; duration as usize * channels];
    let mut position = 0i64;
    while position < duration {
        let frames = ((duration - position) as usize).min(512);
        let start = position as usize * channels;
        let end = start + frames * channels;
        render_block(snapshot, position, &mut output[start..end], channels);
        position += frames as i64;
    }
    (output, channels as u16)
}

fn decode_project_assets(
    project: &Project,
) -> (HashMap<AssetId, Arc<Vec<f32>>>, HashMap<AssetId, u16>) {
    let mut audio_cache = HashMap::new();
    let mut asset_channels = HashMap::new();
    for asset in &project.assets {
        if !matches!(asset.kind, AssetKind::Audio | AssetKind::Video) {
            continue;
        }
        match klyntone_media::decode_audio(&asset.path, project.sample_rate) {
            Ok(audio) if !audio.samples.is_empty() => {
                asset_channels.insert(asset.id, audio.channels);
                audio_cache.insert(asset.id, Arc::new(audio.samples));
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(%error, path = %asset.path.display(), "asset decode failed");
            }
        }
    }
    (audio_cache, asset_channels)
}

pub fn export_audio_project(project_path: &Path, output: &Path) -> Result<(), String> {
    let project = Project::load(project_path).map_err(|error| error.to_string())?;
    let (audio_cache, asset_channels) = decode_project_assets(&project);
    let snapshot = build_mix_snapshot(&project, &audio_cache, &asset_channels);
    let (samples, channels) = render_mix(&snapshot, project.duration_samples());
    if samples.is_empty() {
        return Err("el proyecto no tiene audio para exportar".to_string());
    }
    klyntone_media::write_wav_pcm16(output, project.sample_rate, channels, &samples)
        .map_err(|error| error.to_string())
}

pub fn export_video_project(project_path: &Path, output: &Path) -> Result<(), String> {
    let project = Project::load(project_path).map_err(|error| error.to_string())?;
    let video_asset = project
        .video_asset
        .and_then(|id| project.asset(id))
        .ok_or_else(|| "el proyecto no tiene video".to_string())?;
    let video_path = video_asset.path.clone();
    let (audio_cache, asset_channels) = decode_project_assets(&project);
    let snapshot = build_mix_snapshot(&project, &audio_cache, &asset_channels);
    let (samples, channels) = render_mix(&snapshot, project.duration_samples());
    if samples.is_empty() {
        return Err("el proyecto no tiene audio para exportar".to_string());
    }
    let temp_dir = std::env::temp_dir();
    let wav_path = temp_dir.join(format!("klyntone-export-{}.wav", std::process::id()));
    klyntone_media::write_wav_pcm16(&wav_path, project.sample_rate, channels, &samples)
        .map_err(|error| error.to_string())?;
    let result = klyntone_media::mux_video_with_audio(&video_path, &wav_path, output, 256)
        .map_err(|error| error.to_string());
    let _ = std::fs::remove_file(&wav_path);
    result
}

struct VideoRequest {
    id: u64,
    path: PathBuf,
    time: f64,
    sample: i64,
}

struct VideoFrameMessage {
    id: u64,
    sample: i64,
    frame: RgbaFrame,
}

struct VideoWorker {
    path: PathBuf,
    request_tx: Sender<VideoRequest>,
    frame_rx: Receiver<VideoFrameMessage>,
    next_id: u64,
    last_accepted_id: u64,
    last_requested_sample: Option<i64>,
}

impl VideoWorker {
    fn new(path: PathBuf) -> Self {
        let (request_tx, request_rx) = mpsc::channel::<VideoRequest>();
        let (frame_tx, frame_rx) = mpsc::channel::<VideoFrameMessage>();
        std::thread::Builder::new()
            .name("klyntone-video-preview".to_string())
            .spawn(move || {
                while let Ok(mut request) = request_rx.recv() {
                    while let Ok(newer) = request_rx.try_recv() {
                        request = newer;
                    }
                    match klyntone_media::extract_frame_scaled(&request.path, request.time, 960) {
                        Ok(frame) => {
                            if frame_tx
                                .send(VideoFrameMessage {
                                    id: request.id,
                                    sample: request.sample,
                                    frame,
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(error) => {
                            tracing::warn!(%error, "video preview frame failed");
                        }
                    }
                }
            })
            .ok();
        Self {
            path,
            request_tx,
            frame_rx,
            next_id: 1,
            last_accepted_id: 0,
            last_requested_sample: None,
        }
    }

    fn request(&mut self, sample: i64, sample_rate: u32) {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.last_requested_sample = Some(sample);
        let _ = self.request_tx.send(VideoRequest {
            id,
            path: self.path.clone(),
            time: samples_to_seconds(sample.max(0), sample_rate).max(0.0),
            sample,
        });
    }

    fn should_request(&self, sample: i64, sample_rate: u32, playing: bool) -> bool {
        let Some(last) = self.last_requested_sample else {
            return true;
        };
        let threshold = if playing {
            (sample_rate as i64 / 8).max(1)
        } else {
            1
        };
        (sample - last).abs() >= threshold
    }

    fn poll(&mut self) -> Option<(i64, RgbaFrame)> {
        let mut accepted = None;
        while let Ok(message) = self.frame_rx.try_recv() {
            if message.id > self.last_accepted_id {
                self.last_accepted_id = message.id;
                accepted = Some((message.sample, message.frame));
            }
        }
        accepted
    }
}

pub struct KlyntoneApp {
    history: ProjectHistory,
    settings: Settings,
    engine: Option<AudioEngine>,
    handle: Option<EngineHandle>,
    input_engine: Option<InputEngine>,
    input_handle: Option<InputHandle>,
    audio_error: Option<String>,
    timeline: TimelineState,
    monitor: VideoMonitor,
    video_texture: Option<egui::TextureHandle>,
    video_worker: Option<VideoWorker>,
    audio_cache: HashMap<AssetId, Arc<Vec<f32>>>,
    asset_channels: HashMap<AssetId, u16>,
    peaks: HashMap<AssetId, Arc<PeakPyramid>>,
    video_thumbnails: HashMap<AssetId, Arc<Vec<egui::TextureHandle>>>,
    video_thumbnail_attempts: HashSet<AssetId>,
    plugins: Vec<PluginInfo>,
    plugins_error: Option<String>,
    sample_editor: SampleEditor,
    project_path: Option<PathBuf>,
    inspector_tab: InspectorTab,
    show_settings: bool,
    show_about: bool,
    confirm_new: bool,
    status: String,
    status_time: Instant,
    last_snapshot_revision: u64,
    recording: bool,
    record_track: Option<klyntone_core::TrackId>,
    record_start_sample: Option<i64>,
    auto_record_deadline: Option<Instant>,
    was_playing: bool,
}

impl KlyntoneApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_project: Option<PathBuf>) -> Self {
        apply_theme(&cc.egui_ctx);
        let settings = Settings::load();
        let mut project = Project::new("Sin título", settings.sample_rate);
        project.add_track(TrackKind::Audio, "Audio 1");

        let mut timeline = TimelineState::default();
        timeline.pixels_per_second = settings.timeline_zoom.clamp(2.0, 6000.0);

        let monitor = VideoMonitor {
            position: settings.video_panel,
            ..Default::default()
        };

        let mut app = Self {
            history: ProjectHistory::new(project),
            engine: None,
            handle: None,
            input_engine: None,
            input_handle: None,
            audio_error: None,
            timeline,
            monitor,
            video_texture: None,
            video_worker: None,
            audio_cache: HashMap::new(),
            asset_channels: HashMap::new(),
            peaks: HashMap::new(),
            video_thumbnails: HashMap::new(),
            video_thumbnail_attempts: HashSet::new(),
            plugins: Vec::new(),
            plugins_error: None,
            sample_editor: SampleEditor::default(),
            project_path: None,
            inspector_tab: InspectorTab::Inspector,
            show_settings: false,
            show_about: false,
            confirm_new: false,
            status: "Listo. Importá audio o video para comenzar.".to_string(),
            status_time: Instant::now(),
            last_snapshot_revision: u64::MAX,
            recording: false,
            record_track: None,
            record_start_sample: None,
            auto_record_deadline: None,
            was_playing: false,
            settings,
        };

        app.start_audio();
        app.scan_plugins_cached();
        if let Some(path) = initial_project {
            app.open_project_path(path);
        }
        app
    }

    // ------------------------------------------------------------------ audio

    fn start_audio(&mut self) {
        if self.recording {
            self.stop_recording();
        }
        self.input_engine = None;
        self.input_handle = None;
        self.engine = None;
        self.handle = None;
        let sample_rate = self.history.project().sample_rate;
        match AudioEngine::start(EngineConfig {
            sample_rate,
            buffer_size: self.settings.buffer_size,
        }) {
            Ok((engine, handle)) => {
                self.engine = Some(engine);
                self.handle = Some(handle);
                self.audio_error = None;
                self.set_status("Motor de audio iniciado");
                self.rebuild_snapshot();
            }
            Err(error) => {
                self.audio_error = Some(error.to_string());
                self.set_status(format!("Audio deshabilitado: {error}"));
                tracing::warn!(%error, "could not start audio engine");
            }
        }
    }

    fn is_playing(&self) -> bool {
        self.handle.as_ref().is_some_and(EngineHandle::is_playing)
    }

    fn playhead_samples(&self) -> i64 {
        self.handle
            .as_ref()
            .map(EngineHandle::playhead_samples)
            .unwrap_or(0)
    }

    pub fn open_first_clip_editor(&mut self) {
        let Some(track) = self
            .history
            .project()
            .tracks
            .iter()
            .find(|track| matches!(track.kind, TrackKind::Audio) && !track.clips.is_empty())
        else {
            return;
        };
        let Some(clip) = track.clips.first() else {
            return;
        };
        self.timeline.selected_track = Some(track.id);
        self.timeline.selected_clip = Some((track.id, clip.id));
        self.open_sample_editor();
    }

    pub fn start_playback(&mut self) {
        if let Some(handle) = &self.handle {
            handle.play();
        }
    }

    pub fn auto_normalize_sample(&mut self) {
        if !self.sample_editor.open {
            self.open_first_clip_editor();
        }
        if self.sample_editor.open {
            self.sample_editor.normalize();
            self.apply_sample_editor();
        }
    }

    pub fn schedule_auto_record(&mut self, seconds: f32) {
        if self.timeline.selected_track.is_none() {
            self.timeline.selected_track = self
                .history
                .project()
                .tracks
                .iter()
                .find(|track| matches!(track.kind, TrackKind::Audio | TrackKind::Instrument))
                .map(|track| track.id);
        }
        self.start_recording();
        if self.recording {
            self.auto_record_deadline =
                Some(Instant::now() + Duration::from_secs_f32(seconds.max(0.5)));
        }
    }

    fn toggle_play(&mut self) {
        if self.recording {
            self.stop_recording();
        }
        let Some(handle) = &self.handle else {
            self.set_status("No hay dispositivo de audio disponible");
            return;
        };
        if handle.is_playing() {
            handle.pause();
        } else {
            handle.play();
        }
    }

    fn stop(&mut self) {
        if self.recording {
            self.stop_recording();
        }
        if let Some(handle) = &self.handle {
            handle.stop();
            handle.seek_samples(0);
        }
        self.recording = false;
    }

    fn recording_dir(&self) -> PathBuf {
        if let Some(path) = &self.project_path {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(".klyntone.cache")
                .join("recordings")
        } else {
            std::env::temp_dir().join("klyntone-recordings")
        }
    }

    fn target_record_track(&self) -> Option<klyntone_core::TrackId> {
        let project = self.history.project();
        let is_audio = |track: &klyntone_core::Track| {
            matches!(track.kind, TrackKind::Audio | TrackKind::Instrument)
        };
        if let Some(track) = project
            .tracks
            .iter()
            .find(|track| track.armed && is_audio(track))
        {
            return Some(track.id);
        }
        self.timeline
            .selected_track
            .filter(|id| project.track(*id).is_some_and(is_audio))
    }

    fn toggle_record(&mut self) {
        if self.recording {
            self.stop_recording();
        } else {
            self.start_recording();
        }
    }

    fn start_recording(&mut self) {
        let Some(track_id) = self.target_record_track() else {
            self.set_status("Armá o seleccioná una pista de audio para grabar");
            return;
        };
        let sample_rate = self.history.project().sample_rate;
        let input_channels = self.settings.input_channels.clamp(1, 2);

        if self.input_engine.is_none() {
            let config = InputConfig {
                device_name: self.settings.input_device.clone(),
                sample_rate,
                buffer_size: self.settings.buffer_size,
                channels: input_channels,
            };
            match InputEngine::start(config) {
                Ok((input_engine, input_handle, monitor)) => {
                    let playhead = self.playhead_samples();
                    let was_playing = self.is_playing();
                    self.engine = None;
                    self.handle = None;
                    match AudioEngine::start_with_monitor(
                        EngineConfig {
                            sample_rate,
                            buffer_size: self.settings.buffer_size,
                        },
                        Some(monitor),
                    ) {
                        Ok((engine, handle)) => {
                            handle.seek_samples(playhead);
                            if was_playing {
                                handle.play();
                            }
                            self.engine = Some(engine);
                            self.handle = Some(handle);
                            self.audio_error = None;
                            self.rebuild_snapshot();
                        }
                        Err(error) => {
                            self.audio_error = Some(error.to_string());
                            tracing::warn!(%error, "could not restart output with monitoring");
                        }
                    }
                    self.input_engine = Some(input_engine);
                    self.input_handle = Some(input_handle);
                }
                Err(error) => {
                    self.set_status(format!("No se pudo abrir la entrada: {error}"));
                    return;
                }
            }
        }

        let Some(input_rate) = self.input_handle.as_ref().map(InputHandle::sample_rate) else {
            self.set_status("La entrada de audio no está disponible");
            return;
        };
        let rates_match = input_rate == sample_rate;
        let monitoring = self.settings.input_monitoring && rates_match;
        if let Some(input_handle) = &self.input_handle {
            input_handle.set_monitoring(monitoring);
        }
        if self.settings.input_monitoring && !rates_match {
            self.set_status("Monitoreo desactivado: la entrada y la salida usan tasas distintas");
        }

        let dir = self.recording_dir();
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.set_status(format!(
                "No se pudo crear el directorio de grabación: {error}"
            ));
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = dir.join(format!("recording-{stamp}.wav"));
        let Some(input_handle) = self.input_handle.as_ref() else {
            self.set_status("La entrada de audio no está disponible");
            return;
        };
        if let Err(error) = input_handle.start_recording(path) {
            self.set_status(format!("No se pudo iniciar la grabación: {error}"));
            return;
        }
        self.record_track = Some(track_id);
        self.record_start_sample = Some(self.playhead_samples());
        self.recording = true;
        if let Some(handle) = &self.handle {
            handle.play();
        }
        self.set_status("Grabando…");
    }

    fn stop_recording(&mut self) {
        let Some(input_handle) = &self.input_handle else {
            self.recording = false;
            return;
        };
        let result = input_handle.stop_recording();
        input_handle.set_monitoring(false);
        self.recording = false;
        let track_id = self.record_track.take();
        let start = self.record_start_sample.take().unwrap_or(0);
        match result {
            Ok(recording) => {
                if let Some(track_id) = track_id {
                    self.import_recording(recording, track_id, start);
                }
            }
            Err(error) => {
                self.set_status(format!("No se pudo detener la grabación: {error}"));
            }
        }
    }

    fn import_recording(
        &mut self,
        recording: klyntone_audio::RecordingResult,
        track_id: klyntone_core::TrackId,
        record_start: i64,
    ) {
        let project_rate = self.history.project().sample_rate;
        let audio = match klyntone_media::decode_audio(&recording.path, project_rate) {
            Ok(audio) if !audio.samples.is_empty() => audio,
            Ok(_) => {
                self.set_status("La grabación está vacía");
                return;
            }
            Err(error) => {
                self.set_status(format!("No se pudo decodificar la grabación: {error}"));
                return;
            }
        };
        let channels = audio.channels.max(1);
        let frames = audio.samples.len() / channels as usize;
        if frames == 0 {
            self.set_status("La grabación está vacía");
            return;
        }
        let name = recording
            .path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Grabación")
            .to_string();
        let latency_samples =
            (self.settings.input_latency_ms * project_rate as f32 / 1000.0).round() as i64;
        let start = (record_start - latency_samples).max(0);
        let asset_id = AssetId::new();
        let asset = Asset {
            id: asset_id,
            path: recording.path,
            kind: AssetKind::Audio,
            name: name.clone(),
            sample_rate: project_rate,
            channels,
            duration_samples: frames as i64,
            video: None,
        };
        let peaks = Arc::new(klyntone_media::compute_peaks(&audio.samples, channels));
        let result = self.history.edit("Grabar audio", move |project| {
            project.add_asset(asset);
            project.add_clip(track_id, Clip::new(asset_id, name, start, frames as i64))?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.audio_cache.insert(asset_id, Arc::new(audio.samples));
                self.asset_channels.insert(asset_id, channels);
                self.peaks.insert(asset_id, peaks);
                self.timeline.selected_track = Some(track_id);
                self.timeline.selected_clip = self
                    .history
                    .project()
                    .track(track_id)
                    .and_then(|track| track.clips.iter().find(|clip| clip.asset_id == asset_id))
                    .map(|clip| (track_id, clip.id));
                self.rebuild_snapshot();
                self.set_status("Grabación añadida a la timeline");
            }
            Err(error) => self.set_status(format!("No se pudo añadir la grabación: {error}")),
        }
    }

    fn build_snapshot(&self) -> MixSnapshot {
        build_mix_snapshot(
            self.history.project(),
            &self.audio_cache,
            &self.asset_channels,
        )
    }

    fn rebuild_snapshot(&mut self) {
        let revision = self.history.revision();
        let snapshot = self.build_snapshot();
        if let Some(handle) = &self.handle {
            handle.load_snapshot(Arc::new(snapshot));
        }
        self.last_snapshot_revision = revision;
    }

    fn render_project_audio(&self) -> (Vec<f32>, u16) {
        render_mix(
            &self.build_snapshot(),
            self.history.project().duration_samples().max(0),
        )
    }

    // ------------------------------------------------------------------ video

    fn update_video_frame(&mut self, ctx: &egui::Context) {
        if self.monitor.position == VideoPanelPosition::Hidden {
            return;
        }
        let (video_id, path, sample_rate, asset_duration_seconds) = {
            let project = self.history.project();
            let Some(video_id) = project.video_asset else {
                self.video_worker = None;
                return;
            };
            let Some(asset) = project.asset(video_id) else {
                return;
            };
            (
                video_id,
                asset.path.clone(),
                project.sample_rate,
                asset.duration_seconds(),
            )
        };

        let needs_worker = self
            .video_worker
            .as_ref()
            .map(|worker| worker.path != path)
            .unwrap_or(true);
        if needs_worker {
            self.video_worker = Some(VideoWorker::new(path.clone()));
        }
        if !self.video_thumbnails.contains_key(&video_id)
            && self.video_thumbnail_attempts.insert(video_id)
        {
            self.generate_video_thumbnails(ctx, video_id, &path, asset_duration_seconds);
        }

        let playhead = self.playhead_samples();
        let playing = self.is_playing();
        let frame = self.video_worker.as_mut().and_then(VideoWorker::poll);
        if let Some((sample, frame)) = frame {
            self.set_video_frame(ctx, frame, sample);
        }
        if let Some(worker) = &mut self.video_worker
            && worker.should_request(playhead, sample_rate, playing)
        {
            worker.request(playhead, sample_rate);
        }
    }

    fn generate_video_thumbnails(
        &mut self,
        ctx: &egui::Context,
        asset_id: AssetId,
        path: &Path,
        duration_seconds: f64,
    ) {
        let count = 8usize;
        let mut textures = Vec::with_capacity(count);
        for index in 0..count {
            let time = duration_seconds * index as f64 / count as f64;
            if let Ok(frame) = klyntone_media::extract_frame_scaled(path, time, 160) {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width, frame.height],
                    &frame.pixels,
                );
                textures.push(ctx.load_texture(
                    format!("klyntone-thumb-{asset_id}-{index}"),
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        if !textures.is_empty() {
            self.video_thumbnails.insert(asset_id, Arc::new(textures));
        }
    }

    fn set_video_frame(&mut self, ctx: &egui::Context, frame: RgbaFrame, sample: i64) {
        let image =
            egui::ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.pixels);
        if let Some(texture) = &mut self.video_texture {
            texture.set(image, egui::TextureOptions::LINEAR);
        } else {
            self.video_texture =
                Some(ctx.load_texture("klyntone-video-frame", image, egui::TextureOptions::LINEAR));
        }
        self.monitor.set_frame(
            frame.width as u32,
            frame.height as u32,
            samples_to_seconds(sample, self.history.project().sample_rate),
        );
    }

    // -------------------------------------------------------------- importing

    fn import_audio_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Audio",
                &[
                    "wav", "flac", "mp3", "ogg", "oga", "m4a", "aac", "opus", "aiff",
                ],
            )
            .pick_file()
        else {
            return;
        };
        self.import_audio_path(path);
    }

    fn import_audio_path(&mut self, path: PathBuf) {
        let sample_rate = self.history.project().sample_rate;
        let probe = match klyntone_media::probe(&path) {
            Ok(probe) => probe,
            Err(error) => {
                self.set_status(format!("No se pudo analizar el audio: {error}"));
                return;
            }
        };
        let audio = match klyntone_media::decode_audio(&path, sample_rate) {
            Ok(audio) => audio,
            Err(error) => {
                self.set_status(format!("No se pudo decodificar el audio: {error}"));
                return;
            }
        };
        if audio.channels == 0 || audio.samples.is_empty() {
            self.set_status("El archivo no contiene audio");
            return;
        }
        let peaks = Arc::new(klyntone_media::compute_peaks(
            &audio.samples,
            audio.channels,
        ));
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Audio")
            .to_string();
        let asset_id = AssetId::new();
        let duration_samples = (audio.samples.len() / audio.channels.max(1) as usize) as i64;
        let start = self.snap_import_position();
        let asset = Asset {
            id: asset_id,
            path,
            kind: AssetKind::Audio,
            name: name.clone(),
            sample_rate: audio.sample_rate,
            channels: audio.channels,
            duration_samples,
            video: probe.video.as_ref().map(|video| VideoInfo {
                width: video.width,
                height: video.height,
                fps_num: video.fps_num,
                fps_den: video.fps_den,
                codec: video.codec.clone(),
                duration_samples,
            }),
        };
        let result: ProjectResult<()> = self.history.edit("Importar audio", move |project| {
            project.add_asset(asset);
            let track_id = project.add_track(TrackKind::Audio, name.clone());
            project.add_clip(track_id, Clip::new(asset_id, name, start, duration_samples))?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.audio_cache.insert(asset_id, Arc::new(audio.samples));
                self.asset_channels.insert(asset_id, audio.channels);
                self.peaks.insert(asset_id, peaks);
                self.timeline.selected_track = self.history.project().tracks.last().map(|t| t.id);
                self.rebuild_snapshot();
                self.set_status("Audio importado");
            }
            Err(error) => self.set_status(format!("No se pudo importar: {error}")),
        }
    }

    fn import_video_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Video",
                &["mp4", "mkv", "mov", "avi", "webm", "m4v", "ts", "mts"],
            )
            .pick_file()
        else {
            return;
        };
        self.import_video_path(path);
    }

    fn import_video_path(&mut self, path: PathBuf) {
        let sample_rate = self.history.project().sample_rate;
        let probe = match klyntone_media::probe(&path) {
            Ok(probe) => probe,
            Err(error) => {
                self.set_status(format!("No se pudo analizar el video: {error}"));
                return;
            }
        };
        let Some(video_info) = probe.video.as_ref() else {
            self.set_status("El archivo no contiene una pista de video");
            return;
        };
        let duration_samples = (probe.duration_seconds * sample_rate as f64).round() as i64;
        if duration_samples <= 0 {
            self.set_status("El video tiene una duración inválida");
            return;
        }
        let decoded = if probe.audio.is_some() {
            match klyntone_media::decode_audio(&path, sample_rate) {
                Ok(audio) if !audio.samples.is_empty() => Some(audio),
                Ok(_) => None,
                Err(error) => {
                    self.set_status(format!("Video sin audio editable: {error}"));
                    None
                }
            }
        } else {
            None
        };
        let peaks = decoded.as_ref().map(|audio| {
            Arc::new(klyntone_media::compute_peaks(
                &audio.samples,
                audio.channels,
            ))
        });
        let has_audio = decoded.is_some();
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Video")
            .to_string();
        let asset_id = AssetId::new();
        let asset = Asset {
            id: asset_id,
            path: path.clone(),
            kind: AssetKind::Video,
            name: name.clone(),
            sample_rate,
            channels: decoded.as_ref().map(|a| a.channels).unwrap_or(2),
            duration_samples,
            video: Some(VideoInfo {
                width: video_info.width,
                height: video_info.height,
                fps_num: video_info.fps_num,
                fps_den: video_info.fps_den,
                codec: video_info.codec.clone(),
                duration_samples,
            }),
        };
        let clip_name = name.clone();
        let result: ProjectResult<()> = self.history.edit("Importar video", move |project| {
            project.add_asset(asset);
            let video_track = project.add_track(TrackKind::Video, format!("Video · {clip_name}"));
            project.add_clip(
                video_track,
                Clip::new(asset_id, clip_name.clone(), 0, duration_samples),
            )?;
            if has_audio {
                let audio_track =
                    project.add_track(TrackKind::Audio, format!("Audio · {clip_name}"));
                project.add_clip(
                    audio_track,
                    Clip::new(asset_id, clip_name.clone(), 0, duration_samples),
                )?;
            }
            project.video_asset = Some(asset_id);
            Ok(())
        });
        match result {
            Ok(()) => {
                if let Some(audio) = decoded {
                    self.asset_channels.insert(asset_id, audio.channels);
                    self.audio_cache.insert(asset_id, Arc::new(audio.samples));
                }
                if let Some(peaks) = peaks {
                    self.peaks.insert(asset_id, peaks);
                }
                self.rebuild_snapshot();
                self.set_status("Video importado");
            }
            Err(error) => self.set_status(format!("No se pudo importar el video: {error}")),
        }
    }

    fn snap_import_position(&self) -> i64 {
        let project = self.history.project();
        if project.tracks.iter().all(|track| track.clips.is_empty()) {
            0
        } else {
            let playhead = self.playhead_samples();
            if playhead > 0 {
                playhead
            } else {
                project.duration_samples()
            }
        }
    }

    // ------------------------------------------------------------- project I/O

    fn new_project(&mut self) {
        if self.recording {
            self.stop_recording();
        }
        let mut project = Project::new("Sin título", self.settings.sample_rate);
        project.add_track(TrackKind::Audio, "Audio 1");
        self.history.replace(project);
        self.audio_cache.clear();
        self.asset_channels.clear();
        self.peaks.clear();
        self.video_texture = None;
        self.monitor.last_frame_time = 0.0;
        self.project_path = None;
        self.timeline = TimelineState::default();
        self.timeline.pixels_per_second = self.settings.timeline_zoom;
        self.rebuild_snapshot();
        self.set_status("Proyecto nuevo");
    }

    fn open_project_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Klyntone", &["klyntone"])
            .pick_file()
        else {
            return;
        };
        self.open_project_path(path);
    }

    fn open_project_path(&mut self, path: PathBuf) {
        if self.recording {
            self.stop_recording();
        }
        let project = match Project::load(&path) {
            Ok(project) => project,
            Err(error) => {
                self.set_status(format!("No se pudo abrir el proyecto: {error}"));
                return;
            }
        };
        self.audio_cache.clear();
        self.asset_channels.clear();
        self.peaks.clear();
        self.video_texture = None;
        self.monitor.last_frame_time = 0.0;
        self.history.replace(project);
        let sample_rate = self.history.project().sample_rate;
        let assets: Vec<Asset> = self.history.project().assets.clone();
        for asset in assets {
            if matches!(asset.kind, AssetKind::Audio | AssetKind::Video) {
                match klyntone_media::decode_audio(&asset.path, sample_rate) {
                    Ok(audio) if !audio.samples.is_empty() => {
                        self.peaks.insert(
                            asset.id,
                            Arc::new(klyntone_media::compute_peaks(
                                &audio.samples,
                                audio.channels,
                            )),
                        );
                        self.asset_channels.insert(asset.id, audio.channels);
                        self.audio_cache.insert(asset.id, Arc::new(audio.samples));
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(%error, path = %asset.path.display(), "asset decode failed")
                    }
                }
            }
        }
        self.project_path = Some(path.clone());
        self.settings.sample_rate = self.history.project().sample_rate;
        self.settings.push_recent(path);
        self.settings.save();
        self.history.mark_saved();
        let needs_restart = self
            .engine
            .as_ref()
            .map(|engine| engine.status().sample_rate != self.history.project().sample_rate)
            .unwrap_or(false);
        if needs_restart {
            self.start_audio();
        } else {
            self.rebuild_snapshot();
        }
        self.set_status("Proyecto abierto");
    }

    fn save_project(&mut self, save_as: bool) {
        let path = if save_as || self.project_path.is_none() {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Klyntone", &["klyntone"])
                .set_file_name("proyecto.klyntone")
                .save_file()
            else {
                return;
            };
            path
        } else {
            self.project_path.clone().unwrap()
        };
        match self.history.project().save(&path) {
            Ok(()) => {
                self.project_path = Some(path.clone());
                self.settings.push_recent(path);
                self.settings.save();
                self.history.mark_saved();
                self.set_status("Proyecto guardado");
            }
            Err(error) => self.set_status(format!("No se pudo guardar: {error}")),
        }
    }

    // ---------------------------------------------------------------- export

    fn export_audio_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV", &["wav"])
            .set_file_name("klyntone-export.wav")
            .save_file()
        else {
            return;
        };
        let (samples, channels) = self.render_project_audio();
        if samples.is_empty() {
            self.set_status("No hay audio para exportar");
            return;
        }
        let sample_rate = self.history.project().sample_rate;
        match klyntone_media::write_wav_pcm16(&path, sample_rate, channels, &samples) {
            Ok(()) => self.set_status(format!("Audio exportado: {}", path.display())),
            Err(error) => self.set_status(format!("No se pudo exportar: {error}")),
        }
    }

    fn export_video_dialog(&mut self) {
        let video_path = {
            let project = self.history.project();
            let Some(video_id) = project.video_asset else {
                self.set_status("El proyecto no tiene video");
                return;
            };
            let Some(video_asset) = project.asset(video_id) else {
                return;
            };
            video_asset.path.clone()
        };

        let Some(path) = rfd::FileDialog::new()
            .add_filter("MP4", &["mp4"])
            .set_file_name("klyntone-export.mp4")
            .save_file()
        else {
            return;
        };
        let cache_dir = self
            .project_path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let wav_path = cache_dir.join("klyntone-export-audio.wav");
        let (samples, channels) = self.render_project_audio();
        if samples.is_empty() {
            self.set_status("No hay audio para exportar");
            return;
        }
        let sample_rate = self.history.project().sample_rate;
        if let Err(error) =
            klyntone_media::write_wav_pcm16(&wav_path, sample_rate, channels, &samples)
        {
            self.set_status(format!("No se pudo renderizar el audio: {error}"));
            return;
        }
        match klyntone_media::mux_video_with_audio(&video_path, &wav_path, &path, 256) {
            Ok(()) => self.set_status(format!("Video exportado: {}", path.display())),
            Err(error) => self.set_status(format!("No se pudo exportar el video: {error}")),
        }
        let _ = std::fs::remove_file(&wav_path);
    }

    // --------------------------------------------------------------- plugins

    fn scan_plugins_cached(&mut self) {
        let scanner = PluginScanner::new();
        match PluginCache::new() {
            Ok(cache) => {
                self.plugins = cache.load_or_scan(&scanner);
            }
            Err(error) => {
                self.plugins = scanner.scan();
                self.plugins_error = Some(error.to_string());
            }
        }
    }

    fn rescan_plugins(&mut self) {
        let scanner = PluginScanner::new();
        match PluginCache::new() {
            Ok(cache) => match cache.scan_and_cache(&scanner) {
                Ok(plugins) => {
                    self.plugins = plugins;
                    self.plugins_error = None;
                    self.set_status("Plugins escaneados");
                }
                Err(error) => {
                    self.plugins_error = Some(error.to_string());
                    self.set_status(format!("No se pudo guardar el cache: {error}"));
                }
            },
            Err(error) => {
                self.plugins = scanner.scan();
                self.plugins_error = Some(error.to_string());
            }
        }
    }

    // ------------------------------------------------------------------- UI

    fn set_status(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_time = Instant::now();
    }

    fn current_status(&self) -> &str {
        if self.status_time.elapsed() < STATUS_DURATION {
            &self.status
        } else if self.history.is_dirty() {
            "Cambios sin guardar"
        } else {
            "Listo"
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (space, home, escape, delete, ctrl_s, ctrl_o, ctrl_z, ctrl_shift_z, ctrl_e, f) = ctx
            .input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Delete),
                    i.modifiers.command && i.key_pressed(egui::Key::S),
                    i.modifiers.command && i.key_pressed(egui::Key::O),
                    i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    i.modifiers.command && i.key_pressed(egui::Key::E),
                    i.key_pressed(egui::Key::F),
                )
            });
        if space {
            self.toggle_play();
        }
        if home && let Some(handle) = &self.handle {
            handle.seek_samples(0);
        }
        if escape {
            self.stop();
        }
        if delete {
            self.delete_selected_clip();
        }
        if ctrl_s {
            self.save_project(false);
        }
        if ctrl_o {
            self.open_project_dialog();
        }
        if ctrl_z {
            self.undo();
        }
        if ctrl_shift_z {
            self.redo();
        }
        if ctrl_e {
            self.split_selected_at_playhead();
        }
        if f {
            self.zoom_fit();
        }
    }

    fn undo(&mut self) {
        if self.history.undo() {
            self.rebuild_snapshot();
            self.set_status("Deshacer");
        }
    }

    fn redo(&mut self) {
        if self.history.redo() {
            self.rebuild_snapshot();
            self.set_status("Rehacer");
        }
    }

    fn zoom_fit(&mut self) {
        let duration = self.history.project().duration_seconds().max(1.0);
        let width = 1000.0;
        self.timeline.zoom_to_fit(duration, width);
        self.settings.timeline_zoom = self.timeline.pixels_per_second;
    }

    fn delete_selected_clip(&mut self) {
        let Some((track_id, clip_id)) = self.timeline.selected_clip else {
            return;
        };
        let result = self.history.edit("Eliminar clip", |project| {
            project.remove_clip(track_id, clip_id)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.timeline.selected_clip = None;
                self.rebuild_snapshot();
                self.set_status("Clip eliminado");
            }
            Err(error) => self.set_status(format!("No se pudo eliminar: {error}")),
        }
    }

    fn split_selected_at_playhead(&mut self) {
        let Some((track_id, clip_id)) = self.timeline.selected_clip else {
            return;
        };
        let at = self.playhead_samples();
        let result = self.history.edit("Dividir clip", |project| {
            project.split_clip(track_id, clip_id, at)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                self.rebuild_snapshot();
                self.set_status("Clip dividido");
            }
            Err(error) => self.set_status(format!("No se pudo dividir: {error}")),
        }
    }

    fn show_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut action = None;
        let can_undo = self.history.can_undo();
        let can_redo = self.history.can_redo();
        egui::Panel::top("menu_bar")
            .frame(Frame::NONE.fill(theme::BG_PANEL))
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("Archivo", |ui| {
                        if ui.button("Nuevo proyecto").clicked() {
                            action = Some(MenuAction::New);
                            ui.close();
                        }
                        if ui.button("Abrir…").clicked() {
                            action = Some(MenuAction::Open);
                            ui.close();
                        }
                        if ui.button("Guardar").clicked() {
                            action = Some(MenuAction::Save);
                            ui.close();
                        }
                        if ui.button("Guardar como…").clicked() {
                            action = Some(MenuAction::SaveAs);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Importar audio…").clicked() {
                            action = Some(MenuAction::ImportAudio);
                            ui.close();
                        }
                        if ui.button("Importar video…").clicked() {
                            action = Some(MenuAction::ImportVideo);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Exportar audio…").clicked() {
                            action = Some(MenuAction::ExportAudio);
                            ui.close();
                        }
                        if ui.button("Exportar video…").clicked() {
                            action = Some(MenuAction::ExportVideo);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Salir").clicked() {
                            action = Some(MenuAction::Quit);
                            ui.close();
                        }
                    });
                    ui.menu_button("Editar", |ui| {
                        if ui
                            .add_enabled(can_undo, egui::Button::new("Deshacer"))
                            .clicked()
                        {
                            action = Some(MenuAction::Undo);
                            ui.close();
                        }
                        if ui
                            .add_enabled(can_redo, egui::Button::new("Rehacer"))
                            .clicked()
                        {
                            action = Some(MenuAction::Redo);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Dividir en el playhead").clicked() {
                            action = Some(MenuAction::SplitAtPlayhead);
                            ui.close();
                        }
                        if ui.button("Eliminar clip").clicked() {
                            action = Some(MenuAction::DeleteClip);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Editor de muestra…").clicked() {
                            action = Some(MenuAction::SampleEditor);
                            ui.close();
                        }
                    });
                    ui.menu_button("Pista", |ui| {
                        if ui.button("Añadir pista de audio").clicked() {
                            action = Some(MenuAction::AddAudioTrack);
                            ui.close();
                        }
                        if ui.button("Añadir pista de instrumento").clicked() {
                            action = Some(MenuAction::AddInstrumentTrack);
                            ui.close();
                        }
                        if ui.button("Añadir pista de video").clicked() {
                            action = Some(MenuAction::AddVideoTrack);
                            ui.close();
                        }
                    });
                    ui.menu_button("Ver", |ui| {
                        if ui.button("Ajustar zoom a la ventana").clicked() {
                            action = Some(MenuAction::ZoomFit);
                            ui.close();
                        }
                        ui.separator();
                        ui.label("Monitor de video");
                        for position in VideoPanelPosition::all() {
                            if ui
                                .selectable_label(
                                    self.monitor.position == position,
                                    position.label(),
                                )
                                .clicked()
                            {
                                action = Some(MenuAction::SetVideoPanel(position));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui
                            .checkbox(&mut self.settings.test_tone, "Tono de prueba 440 Hz")
                            .changed()
                        {
                            action = Some(MenuAction::ToggleTestTone);
                        }
                        ui.separator();
                        if ui.button("Ajustes…").clicked() {
                            action = Some(MenuAction::Settings);
                            ui.close();
                        }
                    });
                    ui.menu_button("Ayuda", |ui| {
                        if ui.button("Acerca de Klyntone").clicked() {
                            action = Some(MenuAction::About);
                            ui.close();
                        }
                    });
                });
            });
        if let Some(action) = action {
            self.handle_menu_action(&ctx, action);
        }
    }

    fn handle_menu_action(&mut self, ctx: &egui::Context, action: MenuAction) {
        match action {
            MenuAction::New => {
                if self.history.is_dirty() {
                    self.confirm_new = true;
                } else {
                    self.new_project();
                }
            }
            MenuAction::Open => self.open_project_dialog(),
            MenuAction::Save => self.save_project(false),
            MenuAction::SaveAs => self.save_project(true),
            MenuAction::ImportAudio => self.import_audio_dialog(),
            MenuAction::ImportVideo => self.import_video_dialog(),
            MenuAction::ExportAudio => self.export_audio_dialog(),
            MenuAction::ExportVideo => self.export_video_dialog(),
            MenuAction::Undo => self.undo(),
            MenuAction::Redo => self.redo(),
            MenuAction::SplitAtPlayhead => self.split_selected_at_playhead(),
            MenuAction::DeleteClip => self.delete_selected_clip(),
            MenuAction::SampleEditor => self.open_sample_editor(),
            MenuAction::AddAudioTrack => {
                let _ = self.history.edit("Añadir pista de audio", |project| {
                    project.add_track(TrackKind::Audio, "Audio");
                    Ok(())
                });
                self.rebuild_snapshot();
            }
            MenuAction::AddInstrumentTrack => {
                let _ = self.history.edit("Añadir pista de instrumento", |project| {
                    project.add_track(TrackKind::Instrument, "Instrumento");
                    Ok(())
                });
            }
            MenuAction::AddVideoTrack => {
                let _ = self.history.edit("Añadir pista de video", |project| {
                    project.add_track(TrackKind::Video, "Video");
                    Ok(())
                });
            }
            MenuAction::ZoomFit => self.zoom_fit(),
            MenuAction::SetVideoPanel(position) => {
                self.monitor.position = position;
                self.settings.video_panel = position;
                self.settings.save();
            }
            MenuAction::ToggleTestTone => {
                if let Some(handle) = &self.handle {
                    handle.set_test_tone(self.settings.test_tone);
                }
                self.settings.save();
            }
            MenuAction::Settings => self.show_settings = true,
            MenuAction::About => self.show_about = true,
            MenuAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    fn show_transport(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let playing = self.is_playing();
        let playhead = self.playhead_samples();
        let sample_rate = self.history.project().sample_rate;
        let mut bpm = self.history.project().tempo.bpm;
        let mut zoom = self.timeline.pixels_per_second;
        let mut snap = self.timeline.snap_enabled;
        let peaks = self
            .handle
            .as_ref()
            .map(EngineHandle::master_peak)
            .unwrap_or((0.0, 0.0));

        egui::Panel::top("transport")
            .exact_size(50.0)
            .frame(Frame::NONE.fill(theme::BG_RAISED))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(8.0);
                    let play_label = if playing { "II" } else { ">" };
                    if ui
                        .add(egui::Button::new(RichText::new(play_label).size(20.0)))
                        .on_hover_text("Reproducir / pausar (Espacio)")
                        .clicked()
                    {
                        action = Some(TransportAction::PlayPause);
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("[]").size(16.0)))
                        .on_hover_text("Detener y volver al inicio")
                        .clicked()
                    {
                        action = Some(TransportAction::Stop);
                    }
                    if ui
                        .add_enabled(
                            false,
                            egui::Button::new(
                                RichText::new("●")
                                    .size(18.0)
                                    .color(Color32::from_rgb(220, 100, 100)),
                            ),
                        )
                        .on_hover_text("Grabación disponible en F2")
                        .clicked()
                    {
                        action = Some(TransportAction::ToggleRecord);
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format_timecode(playhead, sample_rate))
                            .monospace()
                            .size(18.0)
                            .color(theme::TEXT),
                    );
                    ui.add_space(10.0);
                    ui.label(RichText::new("BPM").small().color(theme::TEXT_DIM));
                    if ui
                        .add(
                            egui::DragValue::new(&mut bpm)
                                .speed(0.1)
                                .range(20.0..=300.0),
                        )
                        .changed()
                    {
                        let _ = self.history.edit("Cambiar tempo", |project| {
                            project.tempo.bpm = bpm;
                            Ok(())
                        });
                    }
                    ui.label(
                        RichText::new(format!(
                            "{}/{}",
                            self.history.project().tempo.time_sig_num,
                            self.history.project().tempo.time_sig_den
                        ))
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                    ui.separator();
                    if ui.checkbox(&mut snap, "Snap").changed() {
                        self.timeline.snap_enabled = snap;
                    }
                    ui.label(RichText::new("Zoom").small().color(theme::TEXT_DIM));
                    if ui
                        .add(
                            egui::Slider::new(&mut zoom, 2.0..=2000.0)
                                .logarithmic(true)
                                .show_value(false),
                        )
                        .changed()
                    {
                        self.timeline.pixels_per_second = zoom;
                        self.settings.timeline_zoom = zoom;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        Self::paint_master_meter(ui, peaks);
                    });
                });
            });
        if let Some(action) = action {
            match action {
                TransportAction::PlayPause => self.toggle_play(),
                TransportAction::Stop => self.stop(),
                TransportAction::ToggleRecord => self.toggle_record(),
            }
        }
    }

    fn paint_master_meter(ui: &mut egui::Ui, peaks: (f32, f32)) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(120.0, 24.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(4), theme::BG_DARKEST);
        for (index, peak) in [peaks.0, peaks.1].into_iter().enumerate() {
            let y = rect.top() + 4.0 + index as f32 * 9.0;
            let bar =
                egui::Rect::from_min_size(egui::pos2(rect.left() + 4.0, y), Vec2::new(112.0, 6.0));
            painter.rect_filled(bar, CornerRadius::same(2), theme::BG_PANEL);
            let db = 20.0 * peak.max(1e-6).log10();
            let amount = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            let filled =
                egui::Rect::from_min_size(bar.min, Vec2::new(bar.width() * amount, bar.height()));
            let color = if db > -6.0 {
                Color32::from_rgb(220, 90, 80)
            } else if db > -18.0 {
                Color32::from_rgb(220, 180, 80)
            } else {
                Color32::from_rgb(90, 190, 130)
            };
            painter.rect_filled(filled, CornerRadius::same(2), color);
        }
        painter.text(
            egui::pos2(rect.right() - 6.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{:.0} dB", 20.0 * peaks.0.max(peaks.1).max(1e-6).log10()),
            FontId::monospace(9.0),
            theme::TEXT_DIM,
        );
    }

    fn show_video_panel(&mut self, ui: &mut egui::Ui) {
        let position = self.monitor.position;
        if position == VideoPanelPosition::Hidden {
            return;
        }
        let timecode = format_timecode(self.playhead_samples(), self.history.project().sample_rate);
        let playing = self.is_playing();
        let size = self.settings.video_panel_size.clamp(120.0, 900.0);
        let panel = match position {
            VideoPanelPosition::Bottom => egui::Panel::bottom("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(120.0),
            VideoPanelPosition::Top => egui::Panel::top("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(120.0),
            VideoPanelPosition::Right => egui::Panel::right("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(160.0),
            VideoPanelPosition::Left => egui::Panel::left("video_monitor")
                .resizable(true)
                .default_size(size)
                .min_size(160.0),
            VideoPanelPosition::Hidden => return,
        };
        let response = panel
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ui, |ui| {
                self.monitor
                    .show(ui, self.video_texture.as_ref(), &timecode, playing);
            });
        let new_size = match position {
            VideoPanelPosition::Bottom | VideoPanelPosition::Top => response.response.rect.height(),
            VideoPanelPosition::Right | VideoPanelPosition::Left => response.response.rect.width(),
            VideoPanelPosition::Hidden => size,
        };
        if (new_size - self.settings.video_panel_size).abs() > 1.0 {
            self.settings.video_panel_size = new_size;
        }
    }

    fn show_inspector(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(300.0)
            .min_size(220.0)
            .show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for tab in [
                        InspectorTab::Inspector,
                        InspectorTab::Mixer,
                        InspectorTab::Plugins,
                    ] {
                        if ui
                            .selectable_label(self.inspector_tab == tab, tab.label())
                            .clicked()
                        {
                            self.inspector_tab = tab;
                        }
                    }
                });
                ui.separator();
                match self.inspector_tab {
                    InspectorTab::Inspector => self.show_inspector_tab(ui),
                    InspectorTab::Mixer => self.show_mixer_tab(ui),
                    InspectorTab::Plugins => self.show_plugins_tab(ui),
                }
            });
    }

    fn show_inspector_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            if let Some(track_id) = self.timeline.selected_track {
                let Some(original) = self.history.project().track(track_id).cloned() else {
                    return;
                };
                let mut track = original.clone();
                ui.heading("Pista");
                ui.horizontal(|ui| {
                    ui.label("Nombre");
                    ui.text_edit_singleline(&mut track.name);
                });
                ui.horizontal(|ui| {
                    ui.label("Ganancia");
                    ui.add(
                        egui::DragValue::new(&mut track.gain_db)
                            .speed(0.1)
                            .range(-60.0..=12.0)
                            .suffix(" dB"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Pan");
                    ui.add(egui::Slider::new(&mut track.pan, -1.0..=1.0));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut track.muted, "Mute");
                    ui.checkbox(&mut track.solo, "Solo");
                    ui.checkbox(&mut track.armed, "Arm");
                });
                ui.label("Entrada");
                egui::ComboBox::from_id_salt("input_source")
                    .selected_text(input_label(&track.input))
                    .show_ui(ui, |ui| {
                        for option in [
                            InputSource::None,
                            InputSource::Mono(0),
                            InputSource::Mono(1),
                            InputSource::Stereo(0, 1),
                        ] {
                            ui.selectable_value(&mut track.input, option, input_label(&option));
                        }
                    });
                ui.separator();
                ui.label(format!(
                    "{} clips · {} efectos",
                    track.clips.len(),
                    track.effects.len()
                ));
                if track != original {
                    let _ = self.history.edit("Editar pista", |project| {
                        if let Some(slot) = project.track_mut(track_id) {
                            slot.name = track.name;
                            slot.gain_db = track.gain_db;
                            slot.pan = track.pan;
                            slot.muted = track.muted;
                            slot.solo = track.solo;
                            slot.armed = track.armed;
                            slot.input = track.input;
                        }
                        Ok(())
                    });
                    self.rebuild_snapshot();
                }
            } else {
                ui.label("Seleccioná una pista en la timeline");
            }

            ui.add_space(12.0);
            if let Some((track_id, clip_id)) = self.timeline.selected_clip {
                let Some(original) = self.history.project().clip(track_id, clip_id).cloned() else {
                    return;
                };
                let mut clip = original.clone();
                let sample_rate = self.history.project().sample_rate;
                ui.heading("Clip");
                ui.horizontal(|ui| {
                    ui.label("Nombre");
                    ui.text_edit_singleline(&mut clip.name);
                });
                ui.horizontal(|ui| {
                    ui.label("Inicio");
                    ui.label(format_timecode(clip.start, sample_rate));
                });
                ui.horizontal(|ui| {
                    ui.label("Duración");
                    ui.label(format_timecode(clip.duration, sample_rate));
                });
                ui.horizontal(|ui| {
                    ui.label("Fade in");
                    let mut fade_in = samples_to_seconds(clip.fade_in, sample_rate);
                    if ui
                        .add(
                            egui::DragValue::new(&mut fade_in)
                                .speed(0.01)
                                .range(0.0..=60.0)
                                .suffix(" s"),
                        )
                        .changed()
                    {
                        clip.fade_in =
                            seconds_to_samples(fade_in, sample_rate).clamp(0, clip.duration);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Fade out");
                    let mut fade_out = samples_to_seconds(clip.fade_out, sample_rate);
                    if ui
                        .add(
                            egui::DragValue::new(&mut fade_out)
                                .speed(0.01)
                                .range(0.0..=60.0)
                                .suffix(" s"),
                        )
                        .changed()
                    {
                        clip.fade_out =
                            seconds_to_samples(fade_out, sample_rate).clamp(0, clip.duration);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Ganancia");
                    ui.add(
                        egui::DragValue::new(&mut clip.gain_db)
                            .speed(0.1)
                            .range(-60.0..=24.0)
                            .suffix(" dB"),
                    );
                });
                ui.horizontal(|ui| {
                    if ui.button("Dividir en playhead").clicked() {
                        self.split_selected_at_playhead();
                    }
                    if ui.button("Eliminar").clicked() {
                        self.delete_selected_clip();
                    }
                });
                if clip != original {
                    let _ = self.history.edit("Editar clip", |project| {
                        if let Some(slot) = project.clip_mut(track_id, clip_id) {
                            slot.name = clip.name;
                            slot.fade_in = clip.fade_in;
                            slot.fade_out = clip.fade_out;
                            slot.gain_db = clip.gain_db;
                        }
                        Ok(())
                    });
                    self.rebuild_snapshot();
                }
            }
        });
    }

    fn show_mixer_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let tracks: Vec<_> = self
                .history
                .project()
                .tracks
                .iter()
                .filter(|track| !matches!(track.kind, TrackKind::Video))
                .cloned()
                .collect();
            for original in tracks {
                let mut track = original.clone();
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&track.name).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.checkbox(&mut track.solo, "S");
                            ui.checkbox(&mut track.muted, "M");
                        });
                    });
                    ui.add(
                        egui::Slider::new(&mut track.gain_db, -60.0..=12.0)
                            .text("Gain")
                            .suffix(" dB"),
                    );
                    ui.add(egui::Slider::new(&mut track.pan, -1.0..=1.0).text("Pan"));
                });
                if track != original {
                    let id = track.id;
                    let gain = track.gain_db;
                    let pan = track.pan;
                    let muted = track.muted;
                    let solo = track.solo;
                    let _ = self.history.edit("Mezclar", |project| {
                        if let Some(slot) = project.track_mut(id) {
                            slot.gain_db = gain;
                            slot.pan = pan;
                            slot.muted = muted;
                            slot.solo = solo;
                        }
                        Ok(())
                    });
                    self.rebuild_snapshot();
                }
            }
        });
    }

    fn show_plugins_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Reescanear").clicked() {
                self.rescan_plugins();
            }
            ui.label(format!("{} plugins", self.plugins.len()));
        });
        if let Some(error) = &self.plugins_error {
            ui.colored_label(Color32::from_rgb(220, 120, 100), error);
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for plugin in &self.plugins {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&plugin.name).strong());
                        ui.label(
                            RichText::new(plugin.format_label())
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                        if plugin.is_instrument {
                            ui.label(RichText::new("INST").small().color(theme::ACCENT_WARM));
                        }
                    });
                    ui.label(
                        RichText::new(plugin.path.display().to_string())
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                });
            }
        });
    }

    fn show_timeline(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme::BG_DARKEST))
            .show(ui, |ui| {
                let playhead = self.playhead_samples();
                let actions = {
                    let project = self.history.project();
                    TimelineWidget {
                        project,
                        state: &mut self.timeline,
                        waveforms: &self.peaks,
                        video_thumbnails: &self.video_thumbnails,
                        playhead,
                        recording: self.recording,
                    }
                    .show(ui)
                    .actions
                };
                for action in actions {
                    self.apply_timeline_action(action);
                }
            });
    }

    fn apply_timeline_action(&mut self, action: TimelineAction) {
        match action {
            TimelineAction::Seek(sample) => {
                if let Some(handle) = &self.handle {
                    handle.seek_samples(sample.max(0));
                }
            }
            TimelineAction::SelectTrack(track) => {
                self.timeline.selected_track = track;
            }
            TimelineAction::SelectClip(clip) => {
                self.timeline.selected_clip = clip;
            }
            TimelineAction::ToggleMute(track_id) => {
                let _ = self.history.edit("Mute", |project| {
                    if let Some(track) = project.track_mut(track_id) {
                        track.muted = !track.muted;
                    }
                    Ok(())
                });
                self.rebuild_snapshot();
            }
            TimelineAction::ToggleSolo(track_id) => {
                let _ = self.history.edit("Solo", |project| {
                    if let Some(track) = project.track_mut(track_id) {
                        track.solo = !track.solo;
                    }
                    Ok(())
                });
                self.rebuild_snapshot();
            }
            TimelineAction::ToggleArm(track_id) => {
                let _ = self.history.edit("Arm", |project| {
                    if let Some(track) = project.track_mut(track_id) {
                        track.armed = !track.armed;
                    }
                    Ok(())
                });
            }
            TimelineAction::MoveClip {
                track,
                clip,
                new_start,
            } => {
                let result = self.history.edit("Mover clip", |project| {
                    project.move_clip(track, clip, new_start)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo mover: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::TrimClipStart {
                track,
                clip,
                new_start,
            } => {
                let result = self.history.edit("Recortar clip", |project| {
                    project.trim_clip_start(track, clip, new_start)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo recortar: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::TrimClipEnd {
                track,
                clip,
                new_end,
            } => {
                let result = self.history.edit("Recortar clip", |project| {
                    project.trim_clip_end(track, clip, new_end)
                });
                if let Err(error) = result {
                    self.set_status(format!("No se pudo recortar: {error}"));
                }
                self.rebuild_snapshot();
            }
            TimelineAction::DeleteClip { track, clip } => {
                let result = self.history.edit("Eliminar clip", |project| {
                    project.remove_clip(track, clip)?;
                    Ok(())
                });
                if result.is_ok() {
                    self.timeline.selected_clip = None;
                    self.rebuild_snapshot();
                }
            }
            TimelineAction::OpenClip { .. } => {
                self.inspector_tab = InspectorTab::Inspector;
                self.open_sample_editor();
            }
        }
    }

    fn open_sample_editor(&mut self) {
        let Some((track_id, clip_id)) = self.timeline.selected_clip else {
            self.set_status("Seleccioná un clip de audio");
            return;
        };
        let Some(clip) = self.history.project().clip(track_id, clip_id).cloned() else {
            return;
        };
        let Some(track) = self.history.project().track(track_id) else {
            return;
        };
        if !matches!(track.kind, TrackKind::Audio | TrackKind::Instrument) {
            self.set_status("El editor de muestra solo funciona con clips de audio");
            return;
        }
        let Some(pcm) = self.audio_cache.get(&clip.asset_id).cloned() else {
            self.set_status("El audio del clip no está cargado");
            return;
        };
        let channels = *self.asset_channels.get(&clip.asset_id).unwrap_or(&2);
        if channels == 0 {
            self.set_status("El clip no tiene canales de audio");
            return;
        }
        let channels_usize = channels as usize;
        let start = (clip.offset.max(0) as usize).saturating_mul(channels_usize);
        let frames = clip.duration.max(0) as usize;
        let end = (start + frames.saturating_mul(channels_usize)).min(pcm.len());
        if end <= start {
            self.set_status("El clip está vacío");
            return;
        }
        self.sample_editor.open(
            track_id,
            clip_id,
            clip.name.clone(),
            self.history.project().sample_rate,
            channels,
            pcm[start..end].to_vec(),
        );
    }

    fn apply_sample_editor(&mut self) {
        let Some(track_id) = self.sample_editor.track_id else {
            return;
        };
        let Some(clip_id) = self.sample_editor.clip_id else {
            return;
        };
        let sample_rate = self.sample_editor.sample_rate();
        let channels = self.sample_editor.channels();
        let samples = self.sample_editor.samples().to_vec();
        if samples.is_empty() {
            self.set_status("El editor está vacío");
            return;
        }
        let frames = samples.len() / channels.max(1) as usize;
        let dir = self.sample_cache_dir();
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.set_status(format!("No se pudo crear el cache: {error}"));
            return;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = dir.join(format!("sample-{stamp}.wav"));
        if let Err(error) = klyntone_media::write_wav_f32(&path, sample_rate, channels, &samples) {
            self.set_status(format!("No se pudo escribir el audio: {error}"));
            return;
        }
        let asset_id = AssetId::new();
        let name = self
            .history
            .project()
            .clip(track_id, clip_id)
            .map(|clip| format!("{} (edit)", clip.name))
            .unwrap_or_else(|| "Audio editado".to_string());
        let asset = Asset {
            id: asset_id,
            path,
            kind: AssetKind::Audio,
            name,
            sample_rate,
            channels,
            duration_samples: frames as i64,
            video: None,
        };
        let peaks = Arc::new(klyntone_media::compute_peaks(&samples, channels));
        let result = self.history.edit("Editar muestra", move |project| {
            project.add_asset(asset);
            if let Some(clip) = project.clip_mut(track_id, clip_id) {
                clip.asset_id = asset_id;
                clip.offset = 0;
                clip.duration = frames as i64;
                clip.fade_in = clip.fade_in.clamp(0, clip.duration);
                clip.fade_out = clip.fade_out.clamp(0, clip.duration);
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                self.audio_cache.insert(asset_id, Arc::new(samples));
                self.asset_channels.insert(asset_id, channels);
                self.peaks.insert(asset_id, peaks);
                self.rebuild_snapshot();
                self.sample_editor.close();
                self.set_status("Edición aplicada como nueva versión");
            }
            Err(error) => self.set_status(format!("No se pudo aplicar: {error}")),
        }
    }

    fn sample_cache_dir(&self) -> PathBuf {
        if let Some(path) = &self.project_path {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(".klyntone.cache")
                .join("sample-edits")
        } else {
            std::env::temp_dir().join("klyntone-sample-edits")
        }
    }

    fn show_status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar")
            .exact_size(22.0)
            .frame(Frame::NONE.fill(theme::BG_DARKEST))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(self.current_status())
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(error) = &self.audio_error {
                            ui.colored_label(
                                Color32::from_rgb(220, 120, 100),
                                format!("Audio: {error}"),
                            );
                        } else if let Some(engine) = &self.engine {
                            let status = engine.status();
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} Hz · {} ch",
                                    status.device_name, status.sample_rate, status.channels
                                ))
                                .small()
                                .color(theme::TEXT_DIM),
                            );
                        }
                        if let Some(input) = &self.input_handle {
                            let peak = input.input_peak();
                            let db = 20.0 * peak.0.max(peak.1).max(1e-6).log10();
                            ui.label(RichText::new(format!("IN {db:.0} dB")).small().color(
                                if db > -6.0 {
                                    Color32::from_rgb(220, 90, 80)
                                } else {
                                    theme::TEXT_DIM
                                },
                            ));
                        }
                        if self.history.is_dirty() {
                            ui.label(RichText::new("●").color(theme::ACCENT_WARM));
                        }
                        if let Some(path) = &self.project_path {
                            ui.label(
                                RichText::new(path.display().to_string())
                                    .small()
                                    .color(theme::TEXT_DIM),
                            );
                        }
                    });
                });
            });
    }

    fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        let mut settings = self.settings.clone();
        let mut restart = false;
        egui::Window::new("Ajustes")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("Audio");
                let devices = list_output_devices();
                let selected = settings
                    .output_device
                    .clone()
                    .filter(|name| devices.contains(name))
                    .or_else(|| devices.first().cloned())
                    .unwrap_or_else(|| "Sin dispositivo".to_string());
                egui::ComboBox::from_label("Salida")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for device in &devices {
                            if ui
                                .selectable_label(
                                    settings.output_device.as_deref() == Some(device.as_str()),
                                    device,
                                )
                                .clicked()
                            {
                                settings.output_device = Some(device.clone());
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("Buffer");
                    egui::ComboBox::from_id_salt("buffer_size")
                        .selected_text(format!("{} muestras", settings.buffer_size))
                        .show_ui(ui, |ui| {
                            for size in [64u32, 128, 256, 512, 1024] {
                                ui.selectable_value(
                                    &mut settings.buffer_size,
                                    size,
                                    format!("{size} muestras"),
                                );
                            }
                        });
                });
                if ui.button("Reiniciar audio").clicked() {
                    restart = true;
                }
                ui.separator();
                ui.heading("Entrada");
                let inputs = list_input_devices();
                let selected_input = settings
                    .input_device
                    .clone()
                    .filter(|name| inputs.contains(name))
                    .or_else(|| inputs.first().cloned())
                    .unwrap_or_else(|| "Sin dispositivo".to_string());
                egui::ComboBox::from_label("Entrada")
                    .selected_text(selected_input)
                    .show_ui(ui, |ui| {
                        for device in &inputs {
                            if ui
                                .selectable_label(
                                    settings.input_device.as_deref() == Some(device.as_str()),
                                    device,
                                )
                                .clicked()
                            {
                                settings.input_device = Some(device.clone());
                            }
                        }
                    });
                egui::ComboBox::from_label("Canales de entrada")
                    .selected_text(format!("{} canal(es)", settings.input_channels))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut settings.input_channels, 1, "1 (mono)");
                        ui.selectable_value(&mut settings.input_channels, 2, "2 (estéreo)");
                    });
                ui.checkbox(&mut settings.input_monitoring, "Monitoreo por software");
                ui.add(
                    egui::DragValue::new(&mut settings.input_latency_ms)
                        .speed(0.1)
                        .range(-200.0..=200.0)
                        .suffix(" ms")
                        .prefix("Latencia "),
                );
                ui.separator();
                ui.heading("Video");
                egui::ComboBox::from_label("Posición del monitor")
                    .selected_text(settings.video_panel.label())
                    .show_ui(ui, |ui| {
                        for position in VideoPanelPosition::all() {
                            ui.selectable_value(
                                &mut settings.video_panel,
                                position,
                                position.label(),
                            );
                        }
                    });
                ui.add(
                    egui::Slider::new(&mut settings.video_panel_size, 120.0..=900.0).text("Tamaño"),
                );
                ui.separator();
                ui.checkbox(&mut settings.test_tone, "Tono de prueba 440 Hz");
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Guardar").clicked() {
                        self.settings = settings.clone();
                        self.settings.save();
                        self.monitor.position = settings.video_panel;
                        if let Some(handle) = &self.handle {
                            handle.set_test_tone(settings.test_tone);
                        }
                        if !self.recording {
                            self.input_engine = None;
                            self.input_handle = None;
                        }
                        self.set_status("Ajustes guardados");
                    }
                });
            });
        if restart {
            self.settings = settings;
            self.start_audio();
        } else {
            self.settings = settings;
        }
        self.show_settings = open;
    }

    fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let mut open = true;
        egui::Window::new("Acerca de Klyntone")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("Klyntone");
                ui.label(format!("Versión {}", env!("CARGO_PKG_VERSION")));
                ui.label("Editor de audio multipista con video integrado.");
                ui.label("Licencia GPL-3.0-or-later.");
                ui.separator();
                ui.label("Hecho con Rust, egui, cpal y FFmpeg.");
            });
        self.show_about = open;
    }

    fn show_confirm_new(&mut self, ctx: &egui::Context) {
        if !self.confirm_new {
            return;
        }
        let mut open = true;
        egui::Window::new("Cambios sin guardar")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label("El proyecto tiene cambios sin guardar.");
                ui.horizontal(|ui| {
                    if ui.button("Descartar y crear nuevo").clicked() {
                        self.confirm_new = false;
                        self.new_project();
                    }
                    if ui.button("Cancelar").clicked() {
                        self.confirm_new = false;
                    }
                });
            });
        self.confirm_new = open && self.confirm_new;
    }
}

impl eframe::App for KlyntoneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.history.revision() != self.last_snapshot_revision {
            self.rebuild_snapshot();
        }

        if let Some(deadline) = self.auto_record_deadline {
            if Instant::now() >= deadline {
                self.auto_record_deadline = None;
                if self.recording {
                    self.stop_recording();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let playing = self.is_playing();
        if playing || self.recording {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.was_playing {
            ctx.request_repaint();
        }
        self.was_playing = playing;

        self.handle_shortcuts(&ctx);
        self.update_video_frame(&ctx);

        self.show_menu(ui);
        self.show_transport(ui);
        self.show_status_bar(ui);
        self.show_video_panel(ui);
        self.show_inspector(ui);
        self.show_timeline(ui);

        self.show_settings_window(&ctx);
        self.show_about_window(&ctx);
        self.show_confirm_new(&ctx);
        self.sample_editor.show(&ctx);
        if self.sample_editor.take_apply() {
            self.apply_sample_editor();
        }
        if self.sample_editor.take_cancel() {
            self.sample_editor.close();
        }

        if let Some(handle) = &self.handle {
            handle.set_test_tone(self.settings.test_tone);
        }
    }

    fn on_exit(&mut self) {
        if self.recording {
            self.stop_recording();
        }
        self.settings.timeline_zoom = self.timeline.pixels_per_second;
        self.settings.save();
    }
}

fn input_label(input: &InputSource) -> String {
    match input {
        InputSource::None => "Ninguna".to_string(),
        InputSource::Mono(channel) => format!("Mono {}", channel + 1),
        InputSource::Stereo(left, right) => {
            format!("Estéreo {}-{}", left + 1, right + 1)
        }
    }
}
