//! Persistent options for exporting audio, mirroring LMMS' export dialog.
//!
//! The dialog edits a copy of [`ExportSettings`]; the copy is stored in
//! [`crate::settings::Settings`] when the user accepts, so the last choice is
//! remembered across sessions.

use klyntone_i18n::{TextKey, tr};
use klyntone_media::{EncodeFormat, EncoderSupport};
use serde::{Deserialize, Serialize};

/// Sample rates offered by the dialog apart from "project rate".
pub const SAMPLE_RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
/// Bitrates offered for OGG Vorbis and MP3, in kbps.
pub const BITRATES_KBPS: [u32; 4] = [128, 192, 256, 320];
/// Highest FLAC compression level (0 is fastest, 8 is smallest).
pub const MAX_FLAC_COMPRESSION: u32 = 8;

/// Container/codec written by the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Wav16,
    Wav24,
    Wav32f,
    Flac,
    Ogg,
    Mp3,
}

impl ExportFormat {
    pub const ALL: [Self; 6] = [
        Self::Wav16,
        Self::Wav24,
        Self::Wav32f,
        Self::Flac,
        Self::Ogg,
        Self::Mp3,
    ];

    /// Text shown in the format combo.
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Wav16 => tr(TextKey::ModExportFmtWav16),
            Self::Wav24 => tr(TextKey::ModExportFmtWav24),
            Self::Wav32f => tr(TextKey::ModExportFmtWav32f),
            Self::Flac => tr(TextKey::ModExportFmtFlac),
            Self::Ogg => tr(TextKey::ModExportFmtOgg),
            Self::Mp3 => tr(TextKey::ModExportFmtMp3),
        }
    }

    /// File extension without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Wav16 | Self::Wav24 | Self::Wav32f => "wav",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
            Self::Mp3 => "mp3",
        }
    }

    /// Filter name for the save dialog.
    pub fn filter_name(self) -> &'static str {
        match self {
            Self::Wav16 | Self::Wav24 | Self::Wav32f => "WAV",
            Self::Flac => "FLAC",
            Self::Ogg => "OGG",
            Self::Mp3 => "MP3",
        }
    }

    /// Compressed format encoded through `ffmpeg`; `None` for the WAV variants
    /// written directly by `klyntone-media`.
    pub fn encode_format(self) -> Option<EncodeFormat> {
        match self {
            Self::Wav16 | Self::Wav24 | Self::Wav32f => None,
            Self::Flac => Some(EncodeFormat::Flac),
            Self::Ogg => Some(EncodeFormat::OggVorbis),
            Self::Mp3 => Some(EncodeFormat::Mp3),
        }
    }

    /// Whether the format can be produced with the installed encoders.
    pub fn is_available(self, support: EncoderSupport) -> bool {
        match self.encode_format() {
            Some(format) => support.supports(format),
            None => true,
        }
    }

    /// Default file name for this format.
    pub fn default_file_name(self, stem: &str) -> String {
        format!("{stem}.{}", self.extension())
    }
}

/// Channel layout written by the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportChannels {
    #[default]
    Stereo,
    Mono,
}

impl ExportChannels {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Stereo => tr(TextKey::ModExportChStereo),
            Self::Mono => tr(TextKey::ModExportChMono),
        }
    }
}

/// Options chosen in the "Exportar audio" dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    pub format: ExportFormat,
    /// `None` keeps the project sample rate.
    pub sample_rate: Option<u32>,
    pub channels: ExportChannels,
    /// Bitrate in kbps used for OGG and MP3.
    pub bitrate_kbps: u32,
    /// FLAC compression level, 0..=[`MAX_FLAC_COMPRESSION`].
    pub flac_compression_level: u32,
    /// Normalise the peak to -1 dBFS before writing.
    pub normalize: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            format: ExportFormat::default(),
            sample_rate: None,
            channels: ExportChannels::default(),
            bitrate_kbps: 192,
            flac_compression_level: 5,
            normalize: false,
        }
    }
}

impl ExportSettings {
    /// Sample rate to render, falling back to the project rate.
    pub fn resolved_sample_rate(&self, project_rate: u32) -> u32 {
        match self.sample_rate {
            Some(rate) if rate > 0 => rate,
            _ => project_rate,
        }
    }

    /// Clamps values loaded from disk or edited by hand to usable ranges.
    pub fn sanitized(self) -> Self {
        Self {
            bitrate_kbps: self.bitrate_kbps.clamp(32, 512),
            flac_compression_level: self.flac_compression_level.min(MAX_FLAC_COMPRESSION),
            sample_rate: self.sample_rate.filter(|rate| *rate > 0),
            ..self
        }
    }

    /// Name for the save dialog default.
    pub fn file_name(&self, stem: &str) -> String {
        self.format.default_file_name(stem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn support_all() -> EncoderSupport {
        EncoderSupport {
            flac: true,
            vorbis: true,
            mp3: true,
        }
    }

    #[test]
    fn formats_map_to_extensions_and_codecs() {
        assert_eq!(ExportFormat::Wav16.extension(), "wav");
        assert_eq!(ExportFormat::Wav24.extension(), "wav");
        assert_eq!(ExportFormat::Wav32f.extension(), "wav");
        assert_eq!(ExportFormat::Flac.extension(), "flac");
        assert_eq!(ExportFormat::Ogg.extension(), "ogg");
        assert_eq!(ExportFormat::Mp3.extension(), "mp3");

        assert_eq!(ExportFormat::Wav24.encode_format(), None);
        assert_eq!(ExportFormat::Flac.encode_format(), Some(EncodeFormat::Flac));
        assert_eq!(
            ExportFormat::Ogg.encode_format(),
            Some(EncodeFormat::OggVorbis)
        );
        assert_eq!(ExportFormat::Mp3.encode_format(), Some(EncodeFormat::Mp3));
        assert!(ExportFormat::Wav16.is_available(EncoderSupport::default()));
        assert!(!ExportFormat::Mp3.is_available(EncoderSupport::default()));
        assert_eq!(
            ExportChannels::Stereo.label(),
            tr(TextKey::ModExportChStereo)
        );
        assert_eq!(ExportChannels::Mono.label(), tr(TextKey::ModExportChMono));
        assert_eq!(
            klyntone_i18n::tr_lang(klyntone_i18n::Language::En, TextKey::ModExportChStereo),
            "Stereo"
        );
    }

    #[test]
    fn unavailable_encoders_disable_their_formats() {
        let support = EncoderSupport {
            flac: true,
            vorbis: false,
            mp3: false,
        };
        assert!(ExportFormat::Wav24.is_available(support));
        assert!(ExportFormat::Flac.is_available(support));
        assert!(!ExportFormat::Ogg.is_available(support));
        assert!(!ExportFormat::Mp3.is_available(support));
        assert!(ExportFormat::Mp3.is_available(support_all()));
    }

    #[test]
    fn settings_resolve_project_rate_and_sanitize_values() {
        let mut settings = ExportSettings {
            sample_rate: None,
            ..ExportSettings::default()
        };
        assert_eq!(settings.resolved_sample_rate(48_000), 48_000);
        settings.sample_rate = Some(96_000);
        assert_eq!(settings.resolved_sample_rate(48_000), 96_000);

        let dirty = ExportSettings {
            bitrate_kbps: 0,
            flac_compression_level: 99,
            sample_rate: Some(0),
            ..ExportSettings::default()
        }
        .sanitized();
        assert_eq!(dirty.bitrate_kbps, 32);
        assert_eq!(dirty.flac_compression_level, MAX_FLAC_COMPRESSION);
        assert_eq!(dirty.sample_rate, None);
    }

    #[test]
    fn file_name_uses_the_selected_extension() {
        let settings = ExportSettings {
            format: ExportFormat::Flac,
            ..ExportSettings::default()
        };
        assert_eq!(
            settings.file_name("klyntone-export"),
            "klyntone-export.flac"
        );
    }

    #[test]
    fn settings_round_trip_through_json() {
        let settings = ExportSettings {
            format: ExportFormat::Wav24,
            sample_rate: Some(96_000),
            channels: ExportChannels::Mono,
            bitrate_kbps: 256,
            flac_compression_level: 8,
            normalize: true,
        };
        let json = serde_json::to_string(&settings).expect("serialize");
        let decoded: ExportSettings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, settings);
    }
}
