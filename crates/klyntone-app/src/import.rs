//! Asynchronous media import.
//!
//! Decoding a long audio file or the audio track of a video can take tens of
//! seconds.  [`ImportJob`] moves that work to a worker thread, reports progress
//! through a channel and supports cancellation, while the UI thread stays
//! responsive and shows the progress modal.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use klyntone_core::{
    Asset, AssetId, AssetKind, Clip, Project, ProjectResult, TrackId, TrackKind, VideoInfo,
};
use klyntone_media::{
    DecodedAudio, MediaError, MediaProbe, PeakPyramid, RgbaFrame, VideoStreamInfo, compute_peaks,
};

/// Number of waveform thumbnails extracted for an imported video.
const THUMBNAIL_COUNT: usize = 8;
/// Width used for the video thumbnails shown in the timeline.
const THUMBNAIL_WIDTH: u32 = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    Audio,
    Video,
}

impl ImportKind {
    /// Lower-case noun used in status messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Video => "video",
        }
    }

    /// Upper-case noun used as the modal heading.
    #[allow(dead_code)]
    pub fn heading(self) -> &'static str {
        match self {
            Self::Audio => "Importando audio",
            Self::Video => "Importando video",
        }
    }
}

/// Fully decoded media produced by the worker.
pub struct ImportedMedia {
    pub path: PathBuf,
    pub probe: MediaProbe,
    /// Decoded audio, if the file has an editable audio stream.
    pub audio: Option<DecodedAudio>,
    /// Waveform peaks for `audio`.
    pub peaks: Option<PeakPyramid>,
    /// Pre-rendered video thumbnails (RGBA) for the timeline.
    pub thumbnails: Vec<RgbaFrame>,
    /// Non-fatal problem (for example, a video whose audio could not be
    /// decoded) that the UI should mention after applying the import.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportFailure {
    Cancelled,
    Failed(String),
}

pub enum ImportMessage {
    Progress(f32),
    Finished(Box<Result<ImportedMedia, ImportFailure>>),
}

/// A running import.  Dropping the job leaves the worker running to completion;
/// call [`ImportJob::cancel`] first when the user cancels.
pub struct ImportJob {
    pub kind: ImportKind,
    pub name: String,
    pub progress: f32,
    cancel: Arc<AtomicBool>,
    rx: Receiver<ImportMessage>,
    started: Instant,
}

impl ImportJob {
    pub fn start(kind: ImportKind, path: PathBuf, sample_rate: u32) -> Self {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(match kind {
                ImportKind::Audio => "Audio",
                ImportKind::Video => "Video",
            })
            .to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        let worker_cancel = Arc::clone(&cancel);
        let worker_path = path.clone();
        let spawned = std::thread::Builder::new()
            .name("klyntone-import".to_string())
            .spawn(move || {
                let result = run_import(kind, &worker_path, sample_rate, &worker_cancel, &tx);
                let _ = tx.send(ImportMessage::Finished(Box::new(result)));
            });
        if let Err(error) = spawned {
            // Keep the job object valid so the UI reports the failure instead of
            // hanging on a channel that never produces a message.
            let (failed_tx, failed_rx) = mpsc::channel();
            let _ = failed_tx.send(ImportMessage::Finished(Box::new(Err(
                ImportFailure::Failed(format!("No se pudo iniciar la importación: {error}")),
            ))));
            return Self {
                kind,
                name,
                progress: 0.0,
                cancel,
                rx: failed_rx,
                started: Instant::now(),
            };
        }

        Self {
            kind,
            name,
            progress: 0.0,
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

    pub fn try_recv(&self) -> Result<ImportMessage, TryRecvError> {
        self.rx.try_recv()
    }

    #[cfg(test)]
    pub fn recv_timeout(
        &self,
        timeout: Duration,
    ) -> Result<ImportMessage, std::sync::mpsc::RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }
}

fn run_import(
    kind: ImportKind,
    path: &Path,
    sample_rate: u32,
    cancel: &AtomicBool,
    tx: &Sender<ImportMessage>,
) -> Result<ImportedMedia, ImportFailure> {
    let mut reporter = ProgressReporter::new(tx);

    let probe = klyntone_media::probe(path).map_err(|error| {
        ImportFailure::Failed(format!("No se pudo analizar el {}: {error}", kind.label()))
    })?;

    if is_cancelled(cancel) {
        return Err(ImportFailure::Cancelled);
    }

    let mut warning = None;
    let mut thumbnails = Vec::new();
    let (audio, peaks) = match kind {
        ImportKind::Audio => {
            let audio = decode(path, sample_rate, cancel, |fraction| {
                reporter.report(fraction * 0.96)
            })?;
            if audio.channels == 0 || audio.samples.is_empty() {
                return Err(ImportFailure::Failed(
                    "El archivo no contiene audio".to_string(),
                ));
            }
            reporter.report(0.98);
            let peaks = compute_peaks(&audio.samples, audio.channels);
            (Some(audio), Some(peaks))
        }
        ImportKind::Video => {
            if probe.video.is_none() {
                return Err(ImportFailure::Failed(
                    "El archivo no contiene una pista de video".to_string(),
                ));
            }

            let audio = if probe.audio.is_some() {
                match decode(path, sample_rate, cancel, |fraction| {
                    reporter.report(fraction * 0.8);
                }) {
                    Ok(audio) if !audio.samples.is_empty() => Some(audio),
                    Ok(_) => None,
                    Err(ImportFailure::Cancelled) => return Err(ImportFailure::Cancelled),
                    Err(ImportFailure::Failed(message)) => {
                        // A video without editable audio is still importable;
                        // report the decode problem after applying it.
                        warning = Some(message);
                        None
                    }
                }
            } else {
                None
            };
            if is_cancelled(cancel) {
                return Err(ImportFailure::Cancelled);
            }

            reporter.report(0.82);
            let peaks = audio
                .as_ref()
                .map(|audio| compute_peaks(&audio.samples, audio.channels));

            // Frame extraction seeks through the container; doing it here keeps
            // the UI responsive for long videos.  Failures are non-fatal.
            thumbnails = extract_thumbnails(path, probe.duration_seconds, cancel, |fraction| {
                reporter.report(0.83 + fraction * 0.16);
            });
            (audio, peaks)
        }
    };

    if is_cancelled(cancel) {
        return Err(ImportFailure::Cancelled);
    }
    reporter.report(1.0);

    Ok(ImportedMedia {
        path: path.to_path_buf(),
        probe,
        audio,
        peaks,
        thumbnails,
        warning,
    })
}

fn decode(
    path: &Path,
    sample_rate: u32,
    cancel: &AtomicBool,
    on_progress: impl FnMut(f32),
) -> Result<DecodedAudio, ImportFailure> {
    klyntone_media::decode_audio_with_control(path, sample_rate, Some(cancel), on_progress).map_err(
        |error| match error {
            MediaError::Cancelled => ImportFailure::Cancelled,
            other => ImportFailure::Failed(format!("No se pudo decodificar el audio: {other}")),
        },
    )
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

/// Sends monotonic progress values to the UI.
struct ProgressReporter<'a> {
    tx: &'a Sender<ImportMessage>,
    last: f32,
}

impl<'a> ProgressReporter<'a> {
    fn new(tx: &'a Sender<ImportMessage>) -> Self {
        let _ = tx.send(ImportMessage::Progress(0.0));
        Self { tx, last: 0.0 }
    }

    fn report(&mut self, fraction: f32) {
        let fraction = fraction.clamp(self.last, 1.0);
        if fraction > self.last + 0.002 || (fraction >= 1.0 && self.last < 1.0) {
            self.last = fraction;
            let _ = self.tx.send(ImportMessage::Progress(fraction));
        }
    }
}

/// Applies the project edits for a decoded audio import.
///
/// The decoded samples are not touched here; the caller is responsible for
/// keeping them in the audio cache so the processor can mix them.
pub fn insert_audio_import(
    project: &mut Project,
    asset_id: AssetId,
    path: PathBuf,
    probe: &MediaProbe,
    audio: &DecodedAudio,
    start: i64,
) -> ProjectResult<TrackId> {
    let name = file_stem(&path, "Audio");
    let duration_samples = (audio.samples.len() / usize::from(audio.channels.max(1))) as i64;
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

    project.add_asset(asset);
    let track_id = project.add_track(TrackKind::Audio, name.clone());
    project.add_clip(track_id, Clip::new(asset_id, name, start, duration_samples))?;
    Ok(track_id)
}

/// Applies the project edits for a decoded video import.
pub fn insert_video_import(
    project: &mut Project,
    asset_id: AssetId,
    path: PathBuf,
    video: &VideoStreamInfo,
    sample_rate: u32,
    duration_samples: i64,
    audio: Option<&DecodedAudio>,
) -> ProjectResult<()> {
    let name = file_stem(&path, "Video");
    let asset = Asset {
        id: asset_id,
        path,
        kind: AssetKind::Video,
        name: name.clone(),
        sample_rate,
        channels: audio.map(|audio| audio.channels).unwrap_or(2),
        duration_samples,
        video: Some(VideoInfo {
            width: video.width,
            height: video.height,
            fps_num: video.fps_num,
            fps_den: video.fps_den,
            codec: video.codec.clone(),
            duration_samples,
        }),
    };

    project.add_asset(asset);
    let video_track = project.add_track(TrackKind::Video, format!("Video · {name}"));
    project.add_clip(
        video_track,
        Clip::new(asset_id, name.clone(), 0, duration_samples),
    )?;
    if audio.is_some() {
        let audio_track = project.add_track(TrackKind::Audio, format!("Audio · {name}"));
        project.add_clip(audio_track, Clip::new(asset_id, name, 0, duration_samples))?;
    }
    project.video_asset = Some(asset_id);
    Ok(())
}

fn file_stem(path: &Path, fallback: &str) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(fallback)
        .to_string()
}
