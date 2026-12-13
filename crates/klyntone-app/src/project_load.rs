//! Asynchronous project loading.
//!
//! Opening a project decodes every audio/video asset at the project sample
//! rate, computes their waveform peaks and extracts video thumbnails.  For a
//! project with several long files that takes seconds and used to freeze the
//! UI thread.  [`ProjectLoadJob`] moves the work to a worker thread, reports
//! monotonic progress with the current phase and supports cancellation, so the
//! UI can keep painting the progress modal.  Nothing is applied to the running
//! app until the worker finishes successfully: cancelling discards the loaded
//! project and leaves the current one untouched.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use klyntone_core::{Asset, AssetId, AssetKind, Project};
use klyntone_media::{MediaError, PeakPyramid, RgbaFrame, compute_peaks};

/// Number of waveform thumbnails extracted for each video asset.
const THUMBNAIL_COUNT: usize = 8;
/// Width used for the video thumbnails shown in the timeline.
const THUMBNAIL_WIDTH: u32 = 160;

/// Progress fraction at which the (fast) JSON read is done.
const READ_END: f32 = 0.05;
/// Progress fraction at which the last asset is decoded.
const MEDIA_END: f32 = 0.9;

/// Phase of the load shown in the modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectLoadStage {
    Reading,
    Media { index: usize, total: usize },
    Thumbnails { index: usize, total: usize },
    Finishing,
}

impl ProjectLoadStage {
    /// Localised text for the modal.
    #[allow(dead_code)]
    pub fn label(&self) -> String {
        match self {
            Self::Reading => "Leyendo proyecto…".to_string(),
            Self::Media { index, total } => format!("Cargando medios {index}/{total}"),
            Self::Thumbnails { index, total } => {
                format!("Generando miniaturas {index}/{total}")
            }
            Self::Finishing => "Iniciando motor de audio…".to_string(),
        }
    }
}

/// One asset decoded by the worker.
#[derive(Debug)]
pub struct LoadedAsset {
    pub asset_id: AssetId,
    pub channels: u16,
    /// Interleaved samples at the project sample rate.
    pub samples: Vec<f32>,
    pub peaks: PeakPyramid,
}

/// Thumbnails produced for one video asset.
#[derive(Debug)]
pub struct LoadedThumbnails {
    pub asset_id: AssetId,
    pub frames: Vec<RgbaFrame>,
}

/// Everything the main thread needs to install a loaded project.
#[derive(Debug)]
pub struct LoadedProject {
    pub path: PathBuf,
    pub project: Project,
    pub assets: Vec<LoadedAsset>,
    pub thumbnails: Vec<LoadedThumbnails>,
    /// Non-fatal problems (missing files, undecodable assets) that must be
    /// mentioned in the status bar without aborting the load.
    pub warnings: Vec<String>,
    /// The stage at which the load finished; useful for tests and logs.
    pub last_stage: ProjectLoadStage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectLoadFailure {
    Cancelled,
    Failed(String),
}

pub enum ProjectLoadMessage {
    Progress {
        fraction: f32,
        stage: ProjectLoadStage,
    },
    Finished(Box<Result<LoadedProject, ProjectLoadFailure>>),
}

/// A running project load.  Dropping the job leaves the worker running to
/// completion; call [`ProjectLoadJob::cancel`] first when the user cancels.
pub struct ProjectLoadJob {
    pub name: String,
    pub progress: f32,
    pub stage: ProjectLoadStage,
    cancel: Arc<AtomicBool>,
    rx: Receiver<ProjectLoadMessage>,
    started: Instant,
}

impl ProjectLoadJob {
    pub fn start(path: PathBuf) -> Self {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Proyecto")
            .to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        let worker_cancel = Arc::clone(&cancel);
        let worker_path = path.clone();
        let spawned = std::thread::Builder::new()
            .name("klyntone-project-load".to_string())
            .spawn(move || {
                let result = run_load(&worker_path, &worker_cancel, &tx);
                let _ = tx.send(ProjectLoadMessage::Finished(Box::new(result)));
            });
        if let Err(error) = spawned {
            // Keep the job valid so the UI reports the failure instead of
            // waiting forever on a channel that never produces a message.
            let (failed_tx, failed_rx) = mpsc::channel();
            let _ = failed_tx.send(ProjectLoadMessage::Finished(Box::new(Err(
                ProjectLoadFailure::Failed(format!(
                    "No se pudo iniciar la apertura del proyecto: {error}"
                )),
            ))));
            return Self {
                name,
                progress: 0.0,
                stage: ProjectLoadStage::Reading,
                cancel,
                rx: failed_rx,
                started: Instant::now(),
            };
        }

        Self {
            name,
            progress: 0.0,
            stage: ProjectLoadStage::Reading,
            cancel,
            rx,
            started: Instant::now(),
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn try_recv(&self) -> Result<ProjectLoadMessage, TryRecvError> {
        self.rx.try_recv()
    }

    #[cfg(test)]
    pub fn recv_timeout(
        &self,
        timeout: Duration,
    ) -> Result<ProjectLoadMessage, std::sync::mpsc::RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }
}

fn run_load(
    path: &Path,
    cancel: &AtomicBool,
    tx: &Sender<ProjectLoadMessage>,
) -> Result<LoadedProject, ProjectLoadFailure> {
    let mut reporter = ProgressReporter::new(tx);

    // Phase 1: read and parse the JSON.  Fast, so it gets a small slice.
    let project = Project::load(path).map_err(|error| {
        ProjectLoadFailure::Failed(format!("No se pudo abrir el proyecto: {error}"))
    })?;
    if is_cancelled(cancel) {
        return Err(ProjectLoadFailure::Cancelled);
    }
    reporter.stage(ProjectLoadStage::Reading, READ_END);

    // Phase 2: decode every asset that has editable media.
    let sample_rate = project.sample_rate;
    let media_assets: Vec<Asset> = project
        .assets
        .iter()
        .filter(|asset| matches!(asset.kind, AssetKind::Audio | AssetKind::Video))
        .cloned()
        .collect();
    let media_total = media_assets.len();
    let media_span = (MEDIA_END - READ_END).max(0.0);
    let mut assets = Vec::with_capacity(media_total);
    let mut warnings = Vec::new();

    for (index, asset) in media_assets.iter().enumerate() {
        if is_cancelled(cancel) {
            return Err(ProjectLoadFailure::Cancelled);
        }
        let base = READ_END + media_span * index as f32 / media_total.max(1) as f32;
        let slice = media_span / media_total.max(1) as f32;
        reporter.stage(
            ProjectLoadStage::Media {
                index: index + 1,
                total: media_total,
            },
            base,
        );

        if !asset.path.is_file() {
            warnings.push(format!(
                "No se encontró el archivo «{}»",
                asset.path.display()
            ));
            reporter.advance(base + slice);
            continue;
        }

        let result = klyntone_media::decode_audio_with_control(
            &asset.path,
            sample_rate,
            Some(cancel),
            |fraction| reporter.advance(base + fraction * slice * 0.95),
        );
        match result {
            Ok(audio) if !audio.samples.is_empty() => {
                let peaks = compute_peaks(&audio.samples, audio.channels);
                assets.push(LoadedAsset {
                    asset_id: asset.id,
                    channels: audio.channels,
                    samples: audio.samples,
                    peaks,
                });
            }
            Ok(_) => {
                warnings.push(format!(
                    "El medio «{}» no contiene audio editable",
                    asset.name
                ));
            }
            Err(MediaError::Cancelled) => return Err(ProjectLoadFailure::Cancelled),
            Err(MediaError::NoAudioStream) if asset.kind == AssetKind::Video => {
                // A silent video is perfectly valid: only its picture matters.
                tracing::debug!(path = %asset.path.display(), "video without audio stream");
            }
            Err(error) => {
                warnings.push(format!("No se pudo decodificar «{}»: {error}", asset.name));
            }
        }
        reporter.advance(base + slice);
    }

    if is_cancelled(cancel) {
        return Err(ProjectLoadFailure::Cancelled);
    }

    // Phase 3: timeline thumbnails for the video assets.
    let video_assets: Vec<&Asset> = media_assets
        .iter()
        .filter(|asset| asset.kind == AssetKind::Video)
        .collect();
    let video_total = video_assets.len();
    let thumbnail_start = MEDIA_END;
    let thumbnail_end = 1.0;
    let thumbnail_span = (thumbnail_end - thumbnail_start).max(0.0);
    let mut thumbnails = Vec::with_capacity(video_total);

    for (index, asset) in video_assets.iter().enumerate() {
        if is_cancelled(cancel) {
            return Err(ProjectLoadFailure::Cancelled);
        }
        let base = thumbnail_start + thumbnail_span * index as f32 / video_total.max(1) as f32;
        let slice = thumbnail_span / video_total.max(1) as f32;
        reporter.stage(
            ProjectLoadStage::Thumbnails {
                index: index + 1,
                total: video_total,
            },
            base,
        );
        let frames = if asset.path.is_file() {
            extract_thumbnails(&asset.path, asset.duration_seconds(), cancel, |fraction| {
                reporter.advance(base + fraction * slice)
            })
        } else {
            Vec::new()
        };
        if !frames.is_empty() {
            thumbnails.push(LoadedThumbnails {
                asset_id: asset.id,
                frames,
            });
        }
    }

    if is_cancelled(cancel) {
        return Err(ProjectLoadFailure::Cancelled);
    }
    let last_stage = ProjectLoadStage::Finishing;
    reporter.stage(last_stage.clone(), 1.0);

    Ok(LoadedProject {
        path: path.to_path_buf(),
        project,
        assets,
        thumbnails,
        warnings,
        last_stage,
    })
}

fn extract_thumbnails(
    path: &Path,
    duration_seconds: f64,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(f32),
) -> Vec<RgbaFrame> {
    let mut frames = Vec::with_capacity(THUMBNAIL_COUNT);
    if !duration_seconds.is_finite() || duration_seconds <= 0.0 {
        return frames;
    }

    for index in 0..THUMBNAIL_COUNT {
        if is_cancelled(cancel) {
            break;
        }
        let time = duration_seconds * index as f64 / THUMBNAIL_COUNT as f64;
        match klyntone_media::extract_frame_scaled(path, time, THUMBNAIL_WIDTH) {
            Ok(frame) => frames.push(frame),
            Err(error) => {
                tracing::warn!(%error, time, "video thumbnail extraction failed");
            }
        }
        on_progress((index + 1) as f32 / THUMBNAIL_COUNT as f32);
    }

    frames
}

fn is_cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

/// Sends monotonic progress values plus the current phase to the UI.
struct ProgressReporter<'a> {
    tx: &'a Sender<ProjectLoadMessage>,
    last: f32,
    stage: ProjectLoadStage,
}

impl<'a> ProgressReporter<'a> {
    fn new(tx: &'a Sender<ProjectLoadMessage>) -> Self {
        let stage = ProjectLoadStage::Reading;
        let _ = tx.send(ProjectLoadMessage::Progress {
            fraction: 0.0,
            stage: stage.clone(),
        });
        Self {
            tx,
            last: 0.0,
            stage,
        }
    }

    /// Publishes a new phase even when the fraction barely moves, so the modal
    /// text ("Cargando medios 2/5") always matches the work being done.
    fn stage(&mut self, stage: ProjectLoadStage, fraction: f32) {
        self.last = fraction.clamp(self.last, 1.0);
        self.stage = stage;
        let _ = self.tx.send(ProjectLoadMessage::Progress {
            fraction: self.last,
            stage: self.stage.clone(),
        });
    }

    fn advance(&mut self, fraction: f32) {
        let fraction = fraction.clamp(self.last, 1.0);
        if fraction > self.last + 0.002 || (fraction >= 1.0 && self.last < 1.0) {
            self.last = fraction;
            let _ = self.tx.send(ProjectLoadMessage::Progress {
                fraction,
                stage: self.stage.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klyntone_core::{Clip, TrackKind};

    fn write_sine_wav(path: &Path, frequency: f32) {
        let frames = 44_100usize / 4;
        let mut samples = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let phase = 2.0 * std::f32::consts::PI * frequency * frame as f32 / 44_100.0;
            let value = phase.sin() * 0.5;
            samples.push(value);
            samples.push(value);
        }
        klyntone_media::write_wav_pcm16(path, 44_100, 2, &samples).expect("write wav");
    }

    fn test_project_directory(label: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "klyntone-project-load-{label}-{}-{}",
            std::process::id(),
            AssetId::new()
        ));
        std::fs::create_dir_all(&directory).expect("create temp dir");
        directory
    }

    /// Builds and saves a project with `count` real WAV assets.
    fn save_project_with_wavs(label: &str, count: usize) -> (PathBuf, Vec<AssetId>) {
        let directory = test_project_directory(label);
        let project_rate = 48_000;
        let mut project = Project::new("prueba", project_rate);
        let mut ids = Vec::with_capacity(count);
        for index in 0..count {
            let wav_path = directory.join(format!("sine-{index}.wav"));
            write_sine_wav(&wav_path, 220.0 + index as f32 * 110.0);
            let asset_id = AssetId::new();
            let frames = 44_100i64 / 4;
            project.add_asset(Asset {
                id: asset_id,
                path: wav_path,
                kind: AssetKind::Audio,
                name: format!("sine {index}"),
                sample_rate: 44_100,
                channels: 2,
                duration_samples: frames,
                video: None,
            });
            let track = project.add_track(TrackKind::Audio, format!("sine {index}"));
            project
                .add_clip(
                    track,
                    Clip::new(asset_id, format!("sine {index}"), 0, frames),
                )
                .expect("add clip");
            ids.push(asset_id);
        }
        let project_path = directory.join("carga.klyntone");
        project.save(&project_path).expect("save project");
        (project_path, ids)
    }

    #[test]
    fn progress_is_monotonic_and_finishes_at_one() {
        let (project_path, ids) = save_project_with_wavs("progress", 2);
        let job = ProjectLoadJob::start(project_path);
        let mut fractions = Vec::new();
        let loaded = loop {
            match job
                .recv_timeout(Duration::from_secs(30))
                .expect("loader reply")
            {
                ProjectLoadMessage::Progress { fraction, .. } => fractions.push(fraction),
                ProjectLoadMessage::Finished(result) => break result.expect("load succeeds"),
            }
        };

        assert!(
            fractions.windows(2).all(|pair| pair[0] <= pair[1]),
            "progress must never go backwards: {fractions:?}"
        );
        assert_eq!(
            fractions.last().copied(),
            Some(1.0),
            "the final progress must be 100 %"
        );
        assert_eq!(loaded.assets.len(), ids.len());
        assert_eq!(
            loaded
                .assets
                .iter()
                .map(|asset| asset.asset_id)
                .collect::<Vec<_>>(),
            ids
        );
        assert!(
            loaded.warnings.is_empty(),
            "unexpected warnings: {:?}",
            loaded.warnings
        );
        assert_eq!(loaded.last_stage, ProjectLoadStage::Finishing);
        assert!(!loaded.assets[0].peaks.levels.is_empty());
        assert!(!loaded.assets[0].samples.is_empty());

        let _ = std::fs::remove_dir_all(loaded.path.parent().unwrap());
    }

    #[test]
    fn cancelling_produces_no_project_to_apply() {
        let (project_path, _) = save_project_with_wavs("cancel", 1);
        let (tx, rx) = mpsc::channel();
        let cancel = AtomicBool::new(true);

        // Simulates a cancellation that arrives before anything is applied:
        // the worker returns `Cancelled` and no `LoadedProject` exists, so the
        // caller cannot touch the running project.
        let result = run_load(&project_path, &cancel, &tx);
        assert_eq!(result.err(), Some(ProjectLoadFailure::Cancelled));
        assert!(
            rx.try_iter()
                .all(|message| matches!(message, ProjectLoadMessage::Progress { .. })),
            "a cancelled load must never deliver a finished project"
        );

        let _ = std::fs::remove_dir_all(project_path.parent().unwrap());
    }

    #[test]
    fn invalid_project_json_returns_an_error() {
        let directory = test_project_directory("invalid");
        let project_path = directory.join("roto.klyntone");
        std::fs::write(&project_path, "{ esto no es un proyecto").expect("write invalid json");

        let job = ProjectLoadJob::start(project_path);
        let failure = loop {
            match job
                .recv_timeout(Duration::from_secs(10))
                .expect("loader reply")
            {
                ProjectLoadMessage::Progress { .. } => continue,
                ProjectLoadMessage::Finished(result) => {
                    break result.expect_err("invalid json must fail");
                }
            }
        };
        match failure {
            ProjectLoadFailure::Failed(message) => assert!(
                message.contains("No se pudo abrir el proyecto"),
                "unclear error: {message}"
            ),
            ProjectLoadFailure::Cancelled => panic!("invalid json must not report cancellation"),
        }

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn missing_asset_is_a_warning_and_does_not_abort_the_load() {
        let (project_path, ids) = save_project_with_wavs("missing", 2);
        std::fs::remove_file(project_path.with_file_name("sine-0.wav")).expect("remove asset");

        let job = ProjectLoadJob::start(project_path.clone());
        let loaded = loop {
            match job
                .recv_timeout(Duration::from_secs(30))
                .expect("loader reply")
            {
                ProjectLoadMessage::Progress { .. } => continue,
                ProjectLoadMessage::Finished(result) => break result.expect("load succeeds"),
            }
        };

        assert_eq!(loaded.assets.len(), 1, "only the present asset is decoded");
        assert_eq!(loaded.assets[0].asset_id, ids[1]);
        assert_eq!(loaded.warnings.len(), 1);
        assert!(loaded.warnings[0].contains("No se encontró"));

        let _ = std::fs::remove_dir_all(project_path.parent().unwrap());
    }
}
