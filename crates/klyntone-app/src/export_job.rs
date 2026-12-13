//! Asynchronous audio export.
//!
//! Rendering a project and then encoding it can take seconds on long files.
//! [`ExportJob`] moves both steps to a worker thread, reports progress through
//! a channel and honours cancellation, so the UI keeps painting the progress
//! modal while `ffmpeg` runs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use klyntone_core::{PluginSlotId, Project};
use klyntone_media::{MediaError, encode_audio_file_with_control};

use crate::export_settings::{ExportChannels, ExportFormat, ExportSettings};

/// Progress fraction where the project render ends and post-processing starts.
const RENDER_END: f32 = 0.82;
/// Progress fraction where the file write/encode starts.
const ENCODE_START: f32 = 0.9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportStage {
    Rendering,
    Processing,
    Writing,
    Encoding,
}

impl ExportStage {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Rendering => "Renderizando la mezcla…",
            Self::Processing => "Aplicando canales, muestreo y normalización…",
            Self::Writing => "Escribiendo el archivo…",
            Self::Encoding => "Codificando con ffmpeg…",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportFailure {
    Cancelled,
    Failed(String),
}

pub enum ExportMessage {
    Progress { fraction: f32, stage: ExportStage },
    Finished(Box<Result<PathBuf, ExportFailure>>),
}

/// A running export. Dropping the job leaves the worker running to completion;
/// call [`ExportJob::cancel`] first when the user cancels.
pub struct ExportJob {
    pub name: String,
    pub progress: f32,
    pub stage: ExportStage,
    cancel: Arc<AtomicBool>,
    rx: Receiver<ExportMessage>,
    started: Instant,
}

impl ExportJob {
    pub fn start(
        project: Project,
        snapshot: klyntone_audio::MixSnapshot,
        project_path: Option<PathBuf>,
        memory: HashMap<PluginSlotId, Vec<u8>>,
        settings: ExportSettings,
        output: PathBuf,
    ) -> Self {
        let name = output
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("export")
            .to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        let worker_cancel = Arc::clone(&cancel);
        let worker_output = output.clone();
        let spawned = std::thread::Builder::new()
            .name("klyntone-export".to_string())
            .spawn(move || {
                let result = run_export(
                    &project,
                    &snapshot,
                    project_path.as_deref(),
                    &memory,
                    settings,
                    &worker_output,
                    &worker_cancel,
                    &tx,
                );
                let _ = tx.send(ExportMessage::Finished(Box::new(result)));
            });
        if let Err(error) = spawned {
            // Keep the job object valid so the UI reports the failure instead
            // of waiting forever on a channel that never produces a message.
            let (failed_tx, failed_rx) = mpsc::channel();
            let _ = failed_tx.send(ExportMessage::Finished(Box::new(Err(
                ExportFailure::Failed(format!("No se pudo iniciar la exportación: {error}")),
            ))));
            return Self {
                name,
                progress: 0.0,
                stage: ExportStage::Rendering,
                cancel,
                rx: failed_rx,
                started: Instant::now(),
            };
        }

        Self {
            name,
            progress: 0.0,
            stage: ExportStage::Rendering,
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

    pub fn try_recv(&self) -> Result<ExportMessage, TryRecvError> {
        self.rx.try_recv()
    }

    #[cfg(test)]
    pub fn recv_timeout(
        &self,
        timeout: Duration,
    ) -> Result<ExportMessage, std::sync::mpsc::RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }
}

#[allow(clippy::too_many_arguments)]
fn run_export(
    project: &Project,
    snapshot: &klyntone_audio::MixSnapshot,
    project_path: Option<&Path>,
    memory: &HashMap<PluginSlotId, Vec<u8>>,
    settings: ExportSettings,
    output: &Path,
    cancel: &AtomicBool,
    tx: &Sender<ExportMessage>,
) -> Result<PathBuf, ExportFailure> {
    let settings = settings.sanitized();
    let mut reporter = ProgressReporter::new(tx);

    let project_rate = project.sample_rate;
    let target_rate = settings.resolved_sample_rate(project_rate);

    let (samples, channels) = crate::app::render_project_mix_for_export(
        project,
        snapshot,
        project_path,
        memory,
        cancel,
        |fraction| reporter.report(ExportStage::Rendering, fraction * RENDER_END),
    )
    .map_err(|message| {
        if is_cancelled(cancel) {
            ExportFailure::Cancelled
        } else {
            ExportFailure::Failed(message)
        }
    })?;

    if is_cancelled(cancel) {
        return Err(ExportFailure::Cancelled);
    }
    if samples.is_empty() {
        return Err(ExportFailure::Failed(
            "el proyecto no tiene audio para exportar".to_string(),
        ));
    }

    reporter.report(ExportStage::Processing, RENDER_END);

    let mut samples = samples;
    let mut channels = channels;
    if settings.channels == ExportChannels::Mono && channels > 1 {
        samples = klyntone_media::downmix_to_mono(&samples, channels);
        channels = 1;
    }
    if target_rate != project_rate {
        samples = klyntone_media::resample_audio(&samples, channels, project_rate, target_rate)
            .map_err(|error| ExportFailure::Failed(error.to_string()))?;
    }
    if settings.normalize {
        klyntone_media::normalize_peak(&mut samples, -1.0);
    }
    if is_cancelled(cancel) {
        return Err(ExportFailure::Cancelled);
    }

    match settings.format {
        ExportFormat::Wav16 | ExportFormat::Wav24 | ExportFormat::Wav32f => {
            reporter.report(ExportStage::Writing, ENCODE_START);
            write_wav(settings.format, output, target_rate, channels, &samples)
                .map_err(|error| ExportFailure::Failed(error.to_string()))?;
        }
        format => {
            reporter.report(ExportStage::Encoding, ENCODE_START);
            let encode_format = format.encode_format().ok_or_else(|| {
                ExportFailure::Failed(format!("formato de exportación desconocido: {format:?}"))
            })?;
            let temp = temp_wav_path();
            if let Err(error) =
                klyntone_media::write_wav_f32(&temp, target_rate, channels, &samples)
            {
                let _ = std::fs::remove_file(&temp);
                return Err(ExportFailure::Failed(error.to_string()));
            }
            let result = encode_audio_file_with_control(
                &temp,
                output,
                encode_format,
                settings.bitrate_kbps,
                settings.flac_compression_level,
                Some(cancel),
            );
            let _ = std::fs::remove_file(&temp);
            result.map_err(|error| match error {
                MediaError::Cancelled => ExportFailure::Cancelled,
                other => ExportFailure::Failed(other.to_string()),
            })?;
        }
    }

    reporter.report(ExportStage::Writing, 1.0);
    Ok(output.to_path_buf())
}

fn write_wav(
    format: ExportFormat,
    output: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> Result<(), MediaError> {
    match format {
        ExportFormat::Wav16 => {
            klyntone_media::write_wav_pcm16(output, sample_rate, channels, samples)
        }
        ExportFormat::Wav24 => {
            klyntone_media::write_wav_pcm24(output, sample_rate, channels, samples)
        }
        ExportFormat::Wav32f => {
            klyntone_media::write_wav_f32(output, sample_rate, channels, samples)
        }
        _ => Err(MediaError::Process(format!(
            "{format:?} is not a WAV format"
        ))),
    }
}

fn temp_wav_path() -> PathBuf {
    std::env::temp_dir().join(format!("klyntone-export-{}.wav", uuid::Uuid::new_v4()))
}

fn is_cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

/// Sends monotonic progress values to the UI.
struct ProgressReporter<'a> {
    tx: &'a Sender<ExportMessage>,
    last: f32,
    stage: ExportStage,
}

impl<'a> ProgressReporter<'a> {
    fn new(tx: &'a Sender<ExportMessage>) -> Self {
        let _ = tx.send(ExportMessage::Progress {
            fraction: 0.0,
            stage: ExportStage::Rendering,
        });
        Self {
            tx,
            last: 0.0,
            stage: ExportStage::Rendering,
        }
    }

    fn report(&mut self, stage: ExportStage, fraction: f32) {
        let fraction = fraction.clamp(self.last, 1.0);
        if stage != self.stage
            || fraction > self.last + 0.002
            || (fraction >= 1.0 && self.last < 1.0)
        {
            self.last = fraction;
            self.stage = stage;
            let _ = self.tx.send(ExportMessage::Progress { fraction, stage });
        }
    }
}
