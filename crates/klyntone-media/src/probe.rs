use std::path::Path;

use ffmpeg_next::{Stream, codec, ffi::AV_TIME_BASE, format, media};

use crate::MediaError;

/// Audio stream properties discovered by [`probe`].
#[derive(Debug, Clone, PartialEq)]
pub struct AudioStreamInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub codec: String,
}

/// Video stream properties discovered by [`probe`].
#[derive(Debug, Clone, PartialEq)]
pub struct VideoStreamInfo {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub codec: String,
    pub duration_seconds: f64,
}

/// Basic container/stream information for a media file.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaProbe {
    pub duration_seconds: f64,
    pub audio: Option<AudioStreamInfo>,
    pub video: Option<VideoStreamInfo>,
}

/// Inspects a media file and returns its duration and best audio/video streams.
///
/// The container duration is preferred; if it is unavailable (or zero) the
/// longest stream duration is used as a fallback.
pub fn probe(path: &Path) -> Result<MediaProbe, MediaError> {
    crate::init()?;

    let input = format::input(path)?;

    let mut duration_seconds = if input.duration() > 0 {
        input.duration() as f64 / f64::from(AV_TIME_BASE)
    } else {
        0.0
    };

    let audio = input
        .streams()
        .best(media::Type::Audio)
        .map(|stream| audio_info(&stream));

    let video = input
        .streams()
        .best(media::Type::Video)
        .map(|stream| video_info(&stream, duration_seconds));

    if !duration_seconds.is_finite() || duration_seconds <= 0.0 {
        duration_seconds = 0.0;
        for stream in input.streams() {
            if let Some(seconds) = stream_duration_seconds(&stream) {
                duration_seconds = duration_seconds.max(seconds);
            }
        }
    }

    Ok(MediaProbe {
        duration_seconds,
        audio,
        video,
    })
}

fn audio_info(stream: &Stream<'_>) -> AudioStreamInfo {
    let parameters = stream.parameters();
    let codec = parameters.id().name().to_string();

    // SAFETY: `parameters` keeps the underlying `AVCodecParameters` alive for
    // as long as `parameters` is in scope.
    let raw = unsafe { parameters.as_ptr() };
    let mut sample_rate = unsafe { (*raw).sample_rate }.max(0) as u32;
    let mut channels = unsafe { (*raw).ch_layout.nb_channels }.max(0) as u16;

    // Some demuxers leave the channel layout/sample rate unset in
    // `AVCodecParameters`; opening the decoder is a cheap last resort.
    if (sample_rate == 0 || channels == 0)
        && let Ok(context) = codec::context::Context::from_parameters(parameters)
        && let Ok(decoder) = context.decoder().audio()
    {
        if sample_rate == 0 {
            sample_rate = decoder.rate();
        }
        if channels == 0 {
            channels = decoder.channels();
        }
    }

    AudioStreamInfo {
        sample_rate,
        channels,
        codec,
    }
}

fn video_info(stream: &Stream<'_>, fallback_duration: f64) -> VideoStreamInfo {
    let parameters = stream.parameters();
    let codec = parameters.id().name().to_string();

    // SAFETY: see `audio_info`.
    let raw = unsafe { parameters.as_ptr() };
    let mut width = unsafe { (*raw).width }.max(0) as u32;
    let mut height = unsafe { (*raw).height }.max(0) as u32;

    let mut fps = stream.avg_frame_rate();
    if fps.numerator() <= 0 || fps.denominator() <= 0 {
        fps = stream.rate();
    }

    // A decoder is opened only when the demuxer did not supply dimensions.
    if (width == 0 || height == 0)
        && let Ok(context) = codec::context::Context::from_parameters(parameters)
        && let Ok(decoder) = context.decoder().video()
    {
        if width == 0 {
            width = decoder.width();
        }
        if height == 0 {
            height = decoder.height();
        }
    }

    let duration_seconds = stream_duration_seconds(stream).unwrap_or(fallback_duration);
    let (fps_num, fps_den) = if fps.numerator() > 0 && fps.denominator() > 0 {
        (fps.numerator() as u32, fps.denominator() as u32)
    } else {
        (0, 1)
    };

    VideoStreamInfo {
        width,
        height,
        fps_num,
        fps_den,
        codec,
        duration_seconds,
    }
}

fn stream_duration_seconds(stream: &Stream<'_>) -> Option<f64> {
    let duration = stream.duration();
    let time_base = stream.time_base();
    if duration <= 0 || time_base.numerator() <= 0 || time_base.denominator() <= 0 {
        return None;
    }

    let seconds =
        duration as f64 * f64::from(time_base.numerator()) / f64::from(time_base.denominator());
    seconds.is_finite().then_some(seconds)
}
