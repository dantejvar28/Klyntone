use std::ops::Range;

use egui::{
    Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use klyntone_core::{ClipId, TrackId};
use klyntone_dsp::{Compressor, EqBand, Gate, NoiseReducer, ParametricEq, process};
use klyntone_i18n::{TextKey, tr, tr_fmt};

use crate::theme::{font_data, palette};

/// Applies an alpha to a palette token without introducing a new hue.
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

#[derive(Debug, Default)]
pub struct SampleEditor {
    pub open: bool,
    pub title: String,
    pub track_id: Option<TrackId>,
    pub clip_id: Option<ClipId>,
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
    selection: Option<(usize, usize)>,
    scroll_frame: usize,
    pixels_per_frame: f32,
    clipboard: Vec<f32>,
    clipboard_channels: u16,
    undo: Vec<Vec<f32>>,
    redo: Vec<Vec<f32>>,
    pending_apply: bool,
    pending_cancel: bool,
    status: String,
    amplify_db: f32,
    fade_seconds: f32,
    eq_low_db: f32,
    eq_mid_db: f32,
    eq_high_db: f32,
    comp_threshold_db: f32,
    comp_ratio: f32,
    gate_threshold_db: f32,
    stretch_ratio: f64,
    pitch_semitones: f64,
    noise_strength: f32,
    hum_frequency: f32,
    loudness_target: f32,
    declick_threshold: f32,
    scope: EditScope,
    show_eq: bool,
    show_comp: bool,
    show_gate: bool,
    show_stretch: bool,
    show_noise: bool,
    show_hum: bool,
    show_loudness: bool,
    show_declick: bool,
    drag_start: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditScope {
    #[default]
    SelectionOrAll,
    WholeClip,
}

impl SampleEditor {
    pub fn open(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        title: impl Into<String>,
        sample_rate: u32,
        channels: u16,
        samples: Vec<f32>,
    ) {
        self.open = true;
        self.title = title.into();
        self.track_id = Some(track_id);
        self.clip_id = Some(clip_id);
        self.sample_rate = sample_rate.max(1);
        self.channels = channels.max(1);
        self.samples = samples;
        self.selection = None;
        self.scroll_frame = 0;
        self.pixels_per_frame = 0.01;
        self.clipboard.clear();
        self.clipboard_channels = self.channels;
        self.undo.clear();
        self.redo.clear();
        self.pending_apply = false;
        self.pending_cancel = false;
        self.status = tr(TextKey::UiSampleStatusSelectHint).to_string();
        self.amplify_db = 3.0;
        self.fade_seconds = 0.05;
        self.eq_low_db = 0.0;
        self.eq_mid_db = 0.0;
        self.eq_high_db = 0.0;
        self.comp_threshold_db = -18.0;
        self.comp_ratio = 4.0;
        self.gate_threshold_db = -50.0;
        self.stretch_ratio = 1.0;
        self.pitch_semitones = 0.0;
        self.noise_strength = 2.0;
        self.hum_frequency = 50.0;
        self.loudness_target = -16.0;
        self.declick_threshold = 0.5;
        self.scope = EditScope::SelectionOrAll;
        self.show_eq = false;
        self.show_comp = false;
        self.show_gate = false;
        self.show_stretch = false;
        self.show_noise = false;
        self.show_hum = false;
        self.show_loudness = false;
        self.show_declick = false;
        self.drag_start = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.track_id = None;
        self.clip_id = None;
        self.samples.clear();
        self.undo.clear();
        self.redo.clear();
        self.clipboard.clear();
    }

    pub fn take_apply(&mut self) -> bool {
        let value = self.pending_apply;
        self.pending_apply = false;
        value
    }

    pub fn take_cancel(&mut self) -> bool {
        let value = self.pending_cancel;
        self.pending_cancel = false;
        value
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn frame_count(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }

    pub fn selected_frames(&self) -> Option<(usize, usize)> {
        self.selection
    }

    fn selection_or_all(&self) -> (usize, usize) {
        match self.scope {
            EditScope::WholeClip => (0, self.frame_count()),
            EditScope::SelectionOrAll => self.selection.unwrap_or((0, self.frame_count())),
        }
    }

    fn sample_range(&self, frames: (usize, usize)) -> Range<usize> {
        let channels = self.channels.max(1) as usize;
        let start = frames.0.min(self.frame_count()) * channels;
        let end = frames.1.min(self.frame_count()) * channels;
        start..end.max(start)
    }

    fn push_undo(&mut self) {
        self.undo.push(self.samples.clone());
        if self.undo.len() > 30 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.samples, previous));
            self.selection = None;
            self.status = tr(TextKey::UiSampleStatusUndone).to_string();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.samples, next));
            self.selection = None;
            self.status = tr(TextKey::UiSampleStatusRedone).to_string();
        }
    }

    fn copy(&mut self) {
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        let range = self.sample_range((start, end));
        self.clipboard = self.samples[range].to_vec();
        self.clipboard_channels = self.channels;
        let count = (end - start).to_string();
        self.status = tr_fmt(TextKey::UiSampleStatusCopiedFrames, &[("count", &count)]);
    }

    fn cut(&mut self) {
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        self.copy();
        self.push_undo();
        let range = self.sample_range((start, end));
        self.samples.drain(range);
        self.selection = None;
        let count = (end - start).to_string();
        self.status = tr_fmt(TextKey::UiSampleStatusCutFrames, &[("count", &count)]);
    }

    fn delete(&mut self) {
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        self.push_undo();
        let range = self.sample_range((start, end));
        self.samples.drain(range);
        self.selection = None;
        let count = (end - start).to_string();
        self.status = tr_fmt(TextKey::UiSampleStatusDeletedFrames, &[("count", &count)]);
    }

    fn clipboard_for_channels(&self) -> Vec<f32> {
        let dst_channels = self.channels.max(1) as usize;
        let src_channels = self.clipboard_channels.max(1) as usize;
        if src_channels == dst_channels {
            return self.clipboard.clone();
        }
        let frames = self.clipboard.len() / src_channels;
        let mut out = Vec::with_capacity(frames * dst_channels);
        for frame in 0..frames {
            for channel in 0..dst_channels {
                let source_channel = channel.min(src_channels - 1);
                out.push(self.clipboard[frame * src_channels + source_channel]);
            }
        }
        out
    }

    fn paste(&mut self) {
        if self.clipboard.is_empty() {
            self.status = tr(TextKey::UiSampleStatusClipboardEmpty).to_string();
            return;
        }
        let pasted = self.clipboard_for_channels();
        let clipboard_frames = pasted.len() / self.channels.max(1) as usize;
        let (start, end) = self.selection_or_all();
        let start = start.min(self.frame_count());
        let end = end.min(self.frame_count()).max(start);
        self.push_undo();
        let range = self.sample_range((start, end));
        self.samples.splice(range, pasted);
        self.selection = Some((start, start + clipboard_frames));
        let count = clipboard_frames.to_string();
        self.status = tr_fmt(TextKey::UiSampleStatusPastedFrames, &[("count", &count)]);
    }

    fn process_selection(&mut self, action_key: TextKey, mut operation: impl FnMut(&mut [f32])) {
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        self.push_undo();
        let range = self.sample_range((start, end));
        operation(&mut self.samples[range]);
        let count = (end - start).to_string();
        self.status = tr_fmt(
            TextKey::UiSampleStatusProcessedFrames,
            &[("action", tr(action_key)), ("count", &count)],
        );
    }

    pub fn normalize(&mut self) {
        self.process_selection(TextKey::UiSampleActionNormalized, |samples| {
            process::normalize(samples, -1.0);
        });
    }

    fn amplify(&mut self) {
        let gain = self.amplify_db;
        self.process_selection(TextKey::UiSampleActionAmplified, |samples| {
            process::amplify(samples, gain);
        });
    }

    fn fade_in(&mut self) {
        let frames = (self.fade_seconds * self.sample_rate as f32).max(1.0) as usize;
        let channels = self.channels as usize;
        self.process_selection(TextKey::UiSampleActionFadeIn, |samples| {
            process::apply_fade_in(samples, channels, frames, process::FadeCurve::Linear);
        });
    }

    fn fade_out(&mut self) {
        let frames = (self.fade_seconds * self.sample_rate as f32).max(1.0) as usize;
        let channels = self.channels as usize;
        self.process_selection(TextKey::UiSampleActionFadeOut, |samples| {
            process::apply_fade_out(samples, channels, frames, process::FadeCurve::Linear);
        });
    }

    fn reverse(&mut self) {
        let channels = self.channels as usize;
        self.process_selection(TextKey::UiSampleActionReverse, |samples| {
            process::reverse_frames(samples, channels);
        });
    }

    fn invert(&mut self) {
        self.process_selection(TextKey::UiSampleActionInvert, |samples| {
            process::invert(samples);
        });
    }

    fn remove_dc(&mut self) {
        let channels = self.channels as usize;
        self.process_selection(TextKey::UiSampleActionDcOffset, |samples| {
            process::remove_dc_offset(samples, channels);
        });
    }

    fn apply_eq(&mut self) {
        let sr = self.sample_rate as f32;
        let channels = self.channels as usize;
        let low = self.eq_low_db;
        let mid = self.eq_mid_db;
        let high = self.eq_high_db;
        self.process_selection(TextKey::UiSampleActionEq, |samples| {
            let mut eq = ParametricEq::new(sr, channels);
            eq.set_bands(vec![
                EqBand::new(klyntone_dsp::FilterKind::LowShelf, 100.0, 0.707, low),
                EqBand::peaking(1_000.0, 1.0, mid),
                EqBand::new(klyntone_dsp::FilterKind::HighShelf, 8_000.0, 0.707, high),
            ]);
            eq.process_interleaved(samples);
        });
    }

    fn apply_declick(&mut self) {
        let threshold = self.declick_threshold;
        let channels = self.channels as usize;
        self.process_selection(TextKey::UiSampleActionDeclick, |samples| {
            process::declick(samples, channels, threshold);
        });
    }

    fn apply_loudness(&mut self) {
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        let range = self.sample_range((start, end));
        let segment = self.samples[range.clone()].to_vec();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("klyntone-loudness-{}-{stamp}", std::process::id()));
        if let Err(error) = std::fs::create_dir_all(&dir) {
            let err = error.to_string();
            self.status = tr_fmt(TextKey::UiSampleStatusTempDirError, &[("error", &err)]);
            return;
        }
        let input = dir.join("in.wav");
        let output = dir.join("out.wav");
        let result = (|| -> Result<Vec<f32>, String> {
            klyntone_media::write_wav_f32(&input, self.sample_rate, self.channels, &segment)
                .map_err(|error| error.to_string())?;
            klyntone_media::ffmpeg_loudnorm(
                &input,
                &output,
                self.sample_rate,
                self.channels,
                self.loudness_target as f64,
            )
            .map_err(|error| error.to_string())?;
            let decoded = klyntone_media::decode_audio(&output, self.sample_rate)
                .map_err(|error| error.to_string())?;
            Ok(decoded.samples)
        })();
        let _ = std::fs::remove_dir_all(&dir);
        match result {
            Ok(samples) => {
                let frames = samples.len() / self.channels.max(1) as usize;
                self.push_undo();
                let range = self.sample_range((start, end));
                self.samples.splice(range, samples);
                self.selection = Some((start, start + frames));
                let target = format!("{:.1}", self.loudness_target);
                self.status = tr_fmt(TextKey::UiSampleStatusLoudnessDone, &[("target", &target)]);
            }
            Err(error) => {
                self.status = tr_fmt(TextKey::UiSampleStatusLoudnessFailed, &[("error", &error)]);
            }
        }
    }

    fn apply_dehum(&mut self) {
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        let rate = self.sample_rate as f32;
        let frequency = self.hum_frequency;
        let channels = self.channels as usize;
        self.process_selection(TextKey::UiSampleActionDehum, |samples| {
            process::dehum(samples, channels, rate, frequency);
        });
    }

    fn apply_noise_reduction(&mut self) {
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        let range = self.sample_range((start, end));
        let mut segment = self.samples[range.clone()].to_vec();
        let reducer = NoiseReducer::new(
            self.sample_rate,
            self.channels as usize,
            self.noise_strength,
        );
        reducer.process(&mut segment, self.channels as usize);
        self.push_undo();
        self.samples.splice(range, segment);
        self.selection = Some((start, end));
        let strength = format!("{:.1}", self.noise_strength);
        self.status = tr_fmt(
            TextKey::UiSampleStatusNoiseDone,
            &[("strength", &strength)],
        );
    }

    fn apply_stretch(&mut self) {
        if (self.stretch_ratio - 1.0).abs() < 1e-9 && self.pitch_semitones.abs() < 1e-9 {
            self.status = tr(TextKey::UiSampleStatusStretchUnchanged).to_string();
            return;
        }
        let (start, end) = self.selection_or_all();
        if end <= start {
            self.status = tr(TextKey::UiSampleStatusNoSelection).to_string();
            return;
        }
        let range = self.sample_range((start, end));
        let segment = self.samples[range].to_vec();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("klyntone-stretch-{}-{stamp}", std::process::id()));
        if let Err(error) = std::fs::create_dir_all(&dir) {
            let err = error.to_string();
            self.status = tr_fmt(TextKey::UiSampleStatusTempDirError, &[("error", &err)]);
            return;
        }
        let input = dir.join("in.wav");
        let output = dir.join("out.wav");
        let result = (|| -> Result<Vec<f32>, String> {
            klyntone_media::write_wav_f32(&input, self.sample_rate, self.channels, &segment)
                .map_err(|error| error.to_string())?;
            klyntone_media::rubberband_stretch(
                &input,
                &output,
                self.stretch_ratio,
                self.pitch_semitones,
            )
            .map_err(|error| error.to_string())?;
            let decoded = klyntone_media::decode_audio(&output, self.sample_rate)
                .map_err(|error| error.to_string())?;
            let channels = decoded.channels.max(1) as usize;
            let target = self.channels.max(1) as usize;
            if channels == target {
                Ok(decoded.samples)
            } else if channels == 1 && target == 2 {
                Ok(decoded
                    .samples
                    .iter()
                    .flat_map(|sample| [*sample, *sample])
                    .collect())
            } else if channels == 2 && target == 1 {
                Ok(decoded
                    .samples
                    .chunks_exact(2)
                    .map(|frame| (frame[0] + frame[1]) * 0.5)
                    .collect())
            } else {
                Err(tr(TextKey::UiSampleErrorUnexpectedChannels).to_string())
            }
        })();
        let _ = std::fs::remove_dir_all(&dir);
        match result {
            Ok(samples) => {
                let frames = samples.len() / self.channels.max(1) as usize;
                self.push_undo();
                let range = self.sample_range((start, end));
                self.samples.splice(range, samples);
                self.selection = Some((start, start + frames));
                let frames_str = frames.to_string();
                let ratio = format!("{:.2}", self.stretch_ratio);
                let semitones = format!("{:+.1}", self.pitch_semitones);
                self.status = tr_fmt(
                    TextKey::UiSampleStatusStretchDone,
                    &[
                        ("frames", &frames_str),
                        ("ratio", &ratio),
                        ("semitones", &semitones),
                    ],
                );
            }
            Err(error) => {
                self.status = tr_fmt(TextKey::UiSampleStatusStretchFailed, &[("error", &error)]);
            }
        }
    }

    fn apply_gate(&mut self) {
        let sr = self.sample_rate as f32;
        let channels = self.channels as usize;
        let threshold = self.gate_threshold_db;
        self.process_selection(TextKey::UiSampleActionGate, |samples| {
            let mut gate = Gate::new(sr, channels);
            gate.set_threshold_db(threshold);
            gate.process_interleaved(samples);
        });
    }

    fn apply_compressor(&mut self) {
        let sr = self.sample_rate as f32;
        let channels = self.channels as usize;
        let threshold = self.comp_threshold_db;
        let ratio = self.comp_ratio;
        self.process_selection(TextKey::UiSampleActionCompressor, |samples| {
            let mut compressor = Compressor::new(sr, channels);
            compressor.set_params(threshold, ratio, 10.0, 120.0, 6.0, 0.0);
            compressor.process_interleaved(samples);
        });
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        let title = if self.title.is_empty() {
            tr(TextKey::UiSampleWindowTitle).to_string()
        } else {
            tr_fmt(TextKey::UiSampleWindowTitleClip, &[("title", &self.title)])
        };
        egui::Window::new(title)
            .open(&mut open)
            .default_size(vec2(980.0, 520.0))
            .min_size(vec2(640.0, 360.0))
            .show(ctx, |ui| {
                self.show_toolbar(ui);
                ui.separator();
                self.show_waveform(ui);
                ui.separator();
                self.show_status(ui);
            });
        if !open {
            self.pending_cancel = true;
        }
        self.open = true;
    }

    fn show_toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(TextKey::UiSampleBtnNormalize)).clicked() {
                self.normalize();
            }
            ui.label(tr(TextKey::UiSampleLabelGain));
            ui.add(
                egui::DragValue::new(&mut self.amplify_db)
                    .speed(0.1)
                    .range(-60.0..=24.0)
                    .suffix(" dB"),
            );
            if ui.button(tr(TextKey::UiSampleBtnAmplify)).clicked() {
                self.amplify();
            }
            ui.separator();
            ui.label(tr(TextKey::UiSampleLabelFade));
            ui.add(
                egui::DragValue::new(&mut self.fade_seconds)
                    .speed(0.01)
                    .range(0.001..=10.0)
                    .suffix(" s"),
            );
            if ui.button(tr(TextKey::UiSampleBtnFadeIn)).clicked() {
                self.fade_in();
            }
            if ui.button(tr(TextKey::UiSampleBtnFadeOut)).clicked() {
                self.fade_out();
            }
            ui.separator();
            if ui.button(tr(TextKey::UiSampleBtnReverse)).clicked() {
                self.reverse();
            }
            if ui.button(tr(TextKey::UiSampleBtnInvert)).clicked() {
                self.invert();
            }
            if ui.button(tr(TextKey::UiSampleBtnRemoveDc)).clicked() {
                self.remove_dc();
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(TextKey::UiSampleBtnCut)).clicked() {
                self.cut();
            }
            if ui.button(tr(TextKey::UiSampleBtnCopy)).clicked() {
                self.copy();
            }
            if ui.button(tr(TextKey::UiSampleBtnPaste)).clicked() {
                self.paste();
            }
            if ui.button(tr(TextKey::UiSampleBtnDelete)).clicked() {
                self.delete();
            }
            ui.separator();
            if ui
                .add_enabled(
                    !self.undo.is_empty(),
                    egui::Button::new(tr(TextKey::UiSampleBtnUndo)),
                )
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(
                    !self.redo.is_empty(),
                    egui::Button::new(tr(TextKey::UiSampleBtnRedo)),
                )
                .clicked()
            {
                self.redo();
            }
            ui.separator();
            ui.selectable_value(
                &mut self.scope,
                EditScope::SelectionOrAll,
                tr(TextKey::UiSampleScopeSelectionOrAll),
            );
            ui.selectable_value(
                &mut self.scope,
                EditScope::WholeClip,
                tr(TextKey::UiSampleScopeWholeClip),
            );
            ui.separator();
            if ui.button(tr(TextKey::UiSampleBtnEq)).clicked() {
                self.show_eq = !self.show_eq;
            }
            if ui.button(tr(TextKey::UiSampleBtnCompressor)).clicked() {
                self.show_comp = !self.show_comp;
            }
            if ui.button(tr(TextKey::UiSampleBtnGate)).clicked() {
                self.show_gate = !self.show_gate;
            }
            if ui.button(tr(TextKey::UiSampleBtnTimePitch)).clicked() {
                self.show_stretch = !self.show_stretch;
            }
            if ui.button(tr(TextKey::UiSampleBtnNoiseReduction)).clicked() {
                self.show_noise = !self.show_noise;
            }
            if ui.button(tr(TextKey::UiSampleBtnDehum)).clicked() {
                self.show_hum = !self.show_hum;
            }
            if ui.button(tr(TextKey::UiSampleBtnLoudness)).clicked() {
                self.show_loudness = !self.show_loudness;
            }
            if ui.button(tr(TextKey::UiSampleBtnDeclick)).clicked() {
                self.show_declick = !self.show_declick;
            }
        });
        if self.show_eq {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleBtnEq));
                ui.add(
                    egui::DragValue::new(&mut self.eq_low_db)
                        .speed(0.1)
                        .range(-24.0..=24.0)
                        .prefix(tr(TextKey::UiSampleEqLowPrefix)),
                );
                ui.add(
                    egui::DragValue::new(&mut self.eq_mid_db)
                        .speed(0.1)
                        .range(-24.0..=24.0)
                        .prefix(tr(TextKey::UiSampleEqMidPrefix)),
                );
                ui.add(
                    egui::DragValue::new(&mut self.eq_high_db)
                        .speed(0.1)
                        .range(-24.0..=24.0)
                        .prefix(tr(TextKey::UiSampleEqHighPrefix)),
                );
                if ui.button(tr(TextKey::UiSampleBtnApplyEq)).clicked() {
                    self.apply_eq();
                }
            });
        }
        if self.show_comp {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleBtnCompressor));
                ui.add(
                    egui::DragValue::new(&mut self.comp_threshold_db)
                        .speed(0.1)
                        .range(-60.0..=0.0)
                        .prefix(tr(TextKey::UiSampleThresholdPrefix)),
                );
                ui.add(
                    egui::DragValue::new(&mut self.comp_ratio)
                        .speed(0.1)
                        .range(1.0..=20.0)
                        .prefix(tr(TextKey::UiSampleRatioPrefix)),
                );
                if ui.button(tr(TextKey::UiSampleBtnApplyCompressor)).clicked() {
                    self.apply_compressor();
                }
            });
        }
        if self.show_gate {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleBtnGate));
                ui.add(
                    egui::DragValue::new(&mut self.gate_threshold_db)
                        .speed(0.1)
                        .range(-80.0..=0.0)
                        .prefix(tr(TextKey::UiSampleThresholdPrefix)),
                );
                if ui.button(tr(TextKey::UiSampleBtnApplyGate)).clicked() {
                    self.apply_gate();
                }
            });
        }
        if self.show_stretch {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleLabelTimeStretch));
                ui.add(
                    egui::DragValue::new(&mut self.stretch_ratio)
                        .speed(0.01)
                        .range(0.25..=4.0)
                        .prefix(tr(TextKey::UiSampleDurationPrefix)),
                );
                ui.label(tr(TextKey::UiSampleLabelPitch));
                ui.add(
                    egui::DragValue::new(&mut self.pitch_semitones)
                        .speed(0.1)
                        .range(-24.0..=24.0)
                        .suffix(" st"),
                );
                if ui.button(tr(TextKey::UiSampleBtnApplyStretch)).clicked() {
                    self.apply_stretch();
                }
            });
        }
        if self.show_noise {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleLabelNoiseReduction));
                ui.add(
                    egui::DragValue::new(&mut self.noise_strength)
                        .speed(0.1)
                        .range(0.5..=6.0)
                        .prefix(tr(TextKey::UiSampleStrengthPrefix)),
                );
                if ui.button(tr(TextKey::UiSampleBtnApplyNoise)).clicked() {
                    self.apply_noise_reduction();
                }
                ui.label(
                    RichText::new(tr(TextKey::UiSampleNoiseProfileHint))
                        .small()
                        .color(palette::N7),
                );
            });
        }
        if self.show_hum {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleBtnDehum));
                ui.selectable_value(&mut self.hum_frequency, 50.0, "50 Hz");
                ui.selectable_value(&mut self.hum_frequency, 60.0, "60 Hz");
                if ui.button(tr(TextKey::UiSampleBtnApplyDehum)).clicked() {
                    self.apply_dehum();
                }
            });
        }
        if self.show_loudness {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleBtnLoudness));
                ui.add(
                    egui::DragValue::new(&mut self.loudness_target)
                        .speed(0.1)
                        .range(-30.0..=-9.0)
                        .suffix(" LUFS"),
                );
                if ui.button(tr(TextKey::UiSampleBtnApplyLoudness)).clicked() {
                    self.apply_loudness();
                }
            });
        }
        if self.show_declick {
            ui.horizontal(|ui| {
                ui.label(tr(TextKey::UiSampleBtnDeclick));
                ui.add(
                    egui::DragValue::new(&mut self.declick_threshold)
                        .speed(0.01)
                        .range(0.05..=1.5)
                        .prefix(tr(TextKey::UiSampleThresholdPrefix)),
                );
                if ui.button(tr(TextKey::UiSampleBtnApplyDeclick)).clicked() {
                    self.apply_declick();
                }
            });
        }
    }

    fn show_waveform(&mut self, ui: &mut Ui) {
        let height = (ui.available_height() - 46.0).max(120.0);
        let (response, painter) =
            ui.allocate_painter(vec2(ui.available_width(), height), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, CornerRadius::same(4), palette::N0);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, palette::N5),
            StrokeKind::Inside,
        );

        let channels = self.channels.max(1) as usize;
        let frames = self.frame_count();
        if frames == 0 {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                tr(TextKey::UiSampleNoSamples),
                FontId::proportional(14.0),
                palette::N7,
            );
            return;
        }

        let ppf = self.pixels_per_frame.max(0.00001);
        let visible_frames = (rect.width() / ppf) as usize;
        self.scroll_frame = self
            .scroll_frame
            .min(frames.saturating_sub(visible_frames.max(1)));

        // Wheel: horizontal scroll, ctrl+wheel: zoom.
        if response.hovered() {
            let (scroll, modifiers) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers));
            if modifiers.ctrl || modifiers.command {
                if let Some(pointer) = response.hover_pos() {
                    let anchor = self.scroll_frame as f32 + (pointer.x - rect.left()) / ppf;
                    let factor = (scroll.y * 0.0025).exp();
                    self.pixels_per_frame = (ppf * factor).clamp(0.0005, 4.0);
                    let new_ppf = self.pixels_per_frame;
                    let new_scroll = anchor - (pointer.x - rect.left()) / new_ppf;
                    self.scroll_frame = new_scroll.max(0.0) as usize;
                }
            } else if scroll.y.abs() > 0.0 {
                self.scroll_frame = (self.scroll_frame as f32 - scroll.y / ppf).max(0.0) as usize;
            }
        }

        let scroll_frame = self.scroll_frame;
        let frame_to_x = move |frame: usize| -> f32 {
            rect.left() + (frame.saturating_sub(scroll_frame) as f32) * ppf
        };
        let x_to_frame = move |x: f32| -> usize {
            (scroll_frame as f32 + ((x - rect.left()) / ppf)).max(0.0) as usize
        };

        // Selection.
        if let Some((start, end)) = self.selection {
            let x0 = frame_to_x(start).clamp(rect.left(), rect.right());
            let x1 = frame_to_x(end).clamp(rect.left(), rect.right());
            painter.rect_filled(
                Rect::from_min_max(pos2(x0, rect.top()), pos2(x1.max(x0 + 1.0), rect.bottom())),
                CornerRadius::ZERO,
                with_alpha(palette::A800, 153),
            );
        }

        // Waveform.
        let center = rect.center().y;
        let half = (rect.height() * 0.5 - 8.0).max(4.0);
        let columns = rect.width().max(1.0) as usize;
        for column in 0..columns {
            let x = rect.left() + column as f32;
            let f0 = self.scroll_frame + (column as f32 / ppf) as usize;
            if f0 >= frames {
                break;
            }
            let f1 = (f0 + (1.0 / ppf).max(1.0) as usize).min(frames);
            let mut min = f32::INFINITY;
            let mut max = f32::NEG_INFINITY;
            for frame in f0..f1.max(f0 + 1) {
                for channel in 0..channels {
                    let sample = self.samples[frame * channels + channel];
                    min = min.min(sample);
                    max = max.max(sample);
                }
            }
            if min.is_finite() && max.is_finite() {
                let y0 = center - max.clamp(-1.0, 1.0) * half;
                let y1 = center - min.clamp(-1.0, 1.0) * half;
                painter.line_segment(
                    [pos2(x, y0), pos2(x, y1.max(y0 + 1.0))],
                    Stroke::new(1.0, with_alpha(palette::A500, 178)),
                );
            }
        }
        painter.line_segment(
            [pos2(rect.left(), center), pos2(rect.right(), center)],
            Stroke::new(1.0, palette::N5),
        );

        // Selection interactions.
        if response.drag_started() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let frame = x_to_frame(pointer.x).min(frames);
                self.drag_start = Some(frame);
                self.selection = Some((frame, frame));
            }
        }
        if response.dragged() {
            if let (Some(start), Some(pointer)) = (self.drag_start, response.interact_pointer_pos())
            {
                let frame = x_to_frame(pointer.x).min(frames);
                let (from, to) = if frame >= start {
                    (start, frame)
                } else {
                    (frame, start)
                };
                self.selection = Some((from, to));
            }
        }
        if response.drag_stopped() {
            self.drag_start = None;
        }

        // Ruler / info.
        let start_info = self.selection.map(|(s, _)| s).unwrap_or(0);
        let end_info = self.selection.map(|(_, e)| e).unwrap_or(frames);
        let start_str = start_info.to_string();
        let end_str = end_info.to_string();
        let frames_str = end_info.saturating_sub(start_info).to_string();
        let ms_str = format!(
            "{:.1}",
            (end_info.saturating_sub(start_info)) as f64 / self.sample_rate as f64 * 1000.0
        );
        let khz_str = format!("{:.1}", self.sample_rate as f64 / 1000.0);
        let channels_str = self.channels.to_string();
        let ppf_str = format!("{:.3}", self.pixels_per_frame);
        let info = tr_fmt(
            TextKey::UiSampleWaveformInfo,
            &[
                ("start", &start_str),
                ("end", &end_str),
                ("frames", &frames_str),
                ("ms", &ms_str),
                ("khz", &khz_str),
                ("channels", &channels_str),
                ("ppf", &ppf_str),
            ],
        );
        painter.text(
            pos2(rect.left() + 8.0, rect.bottom() - 6.0),
            Align2::LEFT_BOTTOM,
            info,
            font_data(10.0),
            palette::N7,
        );
        let zoom_str = format!("{:.2}", self.pixels_per_frame);
        painter.text(
            pos2(rect.right() - 8.0, rect.top() + 6.0),
            Align2::RIGHT_TOP,
            tr_fmt(TextKey::UiSampleZoomReadout, &[("zoom", &zoom_str)]),
            font_data(10.0),
            palette::N7,
        );

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(tr(TextKey::UiSampleBtnApplyChanges)).clicked() {
                self.pending_apply = true;
            }
            if ui.button(tr(TextKey::UiSampleBtnCancel)).clicked() {
                self.pending_cancel = true;
            }
            ui.label(
                RichText::new(tr(TextKey::UiSampleNewVersionHint))
                    .small()
                    .color(palette::N7),
            );
        });
    }

    fn show_status(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&self.status)
                    .small()
                    .color(palette::N9)
                    .monospace(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some((start, end)) = self.selection {
                    let start_str = start.to_string();
                    let end_str = end.to_string();
                    ui.label(
                        RichText::new(tr_fmt(
                            TextKey::UiSampleSelectionRange,
                            &[("start", &start_str), ("end", &end_str)],
                        ))
                        .small()
                        .color(palette::N7),
                    );
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klyntone_core::{ClipId, TrackId};

    fn editor() -> SampleEditor {
        let mut editor = SampleEditor::default();
        let mut samples = Vec::new();
        for i in 0..100 {
            let value = (i as f32 / 10.0).sin() * 0.25;
            samples.push(value);
            samples.push(-value);
        }
        editor.open(TrackId::new(), ClipId::new(), "test", 48_000, 2, samples);
        editor
    }

    #[test]
    fn selection_is_frame_based() {
        let mut editor = editor();
        editor.selection = Some((10, 20));
        assert_eq!(editor.selected_frames(), Some((10, 20)));
        assert_eq!(editor.sample_range((10, 20)), 20..40);
    }

    #[test]
    fn copy_paste_and_undo() {
        let mut editor = editor();
        editor.selection = Some((10, 20));
        editor.copy();
        assert_eq!(editor.clipboard.len(), 20);
        let before = editor.samples.clone();
        editor.selection = Some((30, 40));
        editor.paste();
        assert_eq!(editor.frame_count(), 100);
        assert_ne!(editor.samples, before);
        editor.undo();
        assert_eq!(editor.samples, before);
    }

    #[test]
    fn cut_removes_selection() {
        let mut editor = editor();
        editor.selection = Some((10, 30));
        editor.cut();
        assert_eq!(editor.frame_count(), 80);
        assert_eq!(editor.clipboard.len(), 40);
    }

    #[test]
    fn normalize_reaches_target_peak() {
        let mut editor = editor();
        editor.selection = Some((0, 100));
        editor.normalize();
        let peak = editor
            .samples
            .iter()
            .fold(0.0f32, |acc, sample| acc.max(sample.abs()));
        assert!((peak - 0.891).abs() < 0.01);
    }

    #[test]
    fn time_stretch_changes_length() {
        if std::process::Command::new("rubberband")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("rubberband not installed; skipping");
            return;
        }
        let mut editor = editor();
        editor.selection = Some((0, 100));
        editor.stretch_ratio = 2.0;
        editor.apply_stretch();
        assert!(
            editor.frame_count() > 150,
            "frames={}",
            editor.frame_count()
        );
    }

    #[test]
    fn delete_removes_selection() {
        let mut editor = editor();
        editor.selection = Some((0, 50));
        editor.delete();
        assert_eq!(editor.frame_count(), 50);
    }
}
