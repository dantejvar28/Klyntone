use std::path::Path;

use ffmpeg_next::ffi::AV_TIME_BASE;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::{Rational, codec, format, frame, media, software};

use crate::MediaError;
use crate::error::is_again;

/// A decoded video frame converted to 8-bit RGBA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaFrame {
    pub width: usize,
    pub height: usize,
    /// `width * height * 4` bytes in row-major RGBA order.
    pub pixels: Vec<u8>,
}

/// Upper bound on a single converted frame (256 MiB of RGBA data).
const MAX_RGBA_BYTES: usize = 256 * 1024 * 1024;

/// Maximum number of decoded frames inspected after a seek before giving up.
const MAX_FRAMES_AFTER_SEEK: usize = 100_000;

/// Extracts the frame at (or immediately after) `time_seconds`, converted to
/// RGBA8 at the video's native resolution.
///
/// The demuxer is seeked to the keyframe at/before the target, then frames are
/// decoded forward until the requested timestamp is reached. If the timestamp
/// lies beyond the end of the stream, the last decoded frame is returned.
pub fn extract_frame(path: &Path, time_seconds: f64) -> Result<RgbaFrame, MediaError> {
    extract_frame_impl(path, time_seconds, None)
}

/// Like [`extract_frame`], but scales the result down to at most `max_width`
/// pixels while preserving the display aspect ratio.
///
/// Images narrower than `max_width` are returned at their native size (this
/// function never upscales).
pub fn extract_frame_scaled(
    path: &Path,
    time_seconds: f64,
    max_width: u32,
) -> Result<RgbaFrame, MediaError> {
    if max_width == 0 {
        return Err(MediaError::Scale(
            "max_width must be greater than zero".into(),
        ));
    }

    extract_frame_impl(path, time_seconds, Some(max_width))
}

fn extract_frame_impl(
    path: &Path,
    time_seconds: f64,
    max_width: Option<u32>,
) -> Result<RgbaFrame, MediaError> {
    crate::init()?;

    if !time_seconds.is_finite() || time_seconds < 0.0 {
        return Err(MediaError::Decode(
            "frame timestamp must be a finite, non-negative number".into(),
        ));
    }

    let mut input = format::input(path)?;

    let (stream_index, time_base, stream_start, mut decoder) = {
        let stream = input
            .streams()
            .best(media::Type::Video)
            .ok_or(MediaError::NoVideoStream)?;

        let time_base = stream.time_base();
        if time_base.numerator() <= 0 || time_base.denominator() <= 0 {
            return Err(MediaError::Decode(
                "video stream has an invalid time base".into(),
            ));
        }

        let context = codec::context::Context::from_parameters(stream.parameters())?;
        let mut decoder = context.decoder().video()?;
        decoder.set_packet_time_base(time_base);

        (stream.index(), time_base, stream.start_time(), decoder)
    };

    let seek_target = (time_seconds * f64::from(AV_TIME_BASE)).round();
    let seek_target = if seek_target.is_finite() && seek_target > 0.0 {
        seek_target.min(i64::MAX as f64) as i64
    } else {
        0
    };

    // `avformat_seek_file` seeks to the closest keyframe at/before the
    // requested timestamp. Seeking before the target is intentional: frames
    // are decoded forward and filtered by PTS below.
    let seeked = seek_target > 0 && input.seek(seek_target, ..).is_ok();
    if seeked {
        decoder.flush();
    }

    let target_timestamp = target_stream_timestamp(time_seconds, stream_start, time_base);
    let mut fallback: Option<frame::Video> = None;
    let mut inspected = 0usize;

    for (stream, packet) in input.packets() {
        if stream.index() != stream_index {
            continue;
        }

        let mut retries = 0;
        loop {
            match decoder.send_packet(&packet) {
                Ok(()) => break,
                Err(ref error) if is_again(error) => {
                    let progressed = drain_video_frames(
                        &mut decoder,
                        target_timestamp,
                        max_width,
                        &mut fallback,
                        &mut inspected,
                    )?;
                    if let Some(result) = progressed {
                        return Ok(result);
                    }
                    retries += 1;
                    if retries > 16 {
                        return Err(MediaError::Decode(
                            "video decoder rejected a packet without making progress".into(),
                        ));
                    }
                }
                Err(ffmpeg_next::Error::Eof) => break,
                Err(error) => return Err(error.into()),
            }
        }

        if let Some(result) = drain_video_frames(
            &mut decoder,
            target_timestamp,
            max_width,
            &mut fallback,
            &mut inspected,
        )? {
            return Ok(result);
        }
    }

    let _ = decoder.send_eof();
    if let Some(result) = drain_video_frames(
        &mut decoder,
        target_timestamp,
        max_width,
        &mut fallback,
        &mut inspected,
    )? {
        return Ok(result);
    }

    if let Some(frame) = fallback {
        return rgba_from_frame(&frame, max_width);
    }

    Err(MediaError::Decode(
        "could not decode a video frame from the input".into(),
    ))
}

/// Drains all currently-decodable video frames. Returns `Ok(Some(frame))` as
/// soon as a frame at/after the target timestamp is found. Frames decoded
/// before the target are retained as a fallback (the last one wins).
fn drain_video_frames(
    decoder: &mut codec::decoder::Video,
    target_timestamp: i64,
    max_width: Option<u32>,
    fallback: &mut Option<frame::Video>,
    inspected: &mut usize,
) -> Result<Option<RgbaFrame>, MediaError> {
    let mut frame = frame::Video::empty();

    loop {
        match decoder.receive_frame(&mut frame) {
            Ok(()) => {
                *inspected += 1;
                if *inspected > MAX_FRAMES_AFTER_SEEK {
                    return Err(MediaError::Decode(
                        "too many frames were inspected without reaching the target timestamp"
                            .into(),
                    ));
                }

                let timestamp = frame.timestamp().or_else(|| frame.pts());
                let matches = match timestamp {
                    Some(timestamp) => timestamp >= target_timestamp,
                    // Without a timestamp there is no way to refine the seek;
                    // take the first frame the decoder produces.
                    None => true,
                };

                if matches {
                    return rgba_from_frame(&frame, max_width).map(Some);
                }

                // Keep the last pre-target frame in case the target is past
                // the end of the stream.
                *fallback = Some(std::mem::replace(&mut frame, frame::Video::empty()));
            }
            Err(ref error) if is_again(error) => break,
            Err(ffmpeg_next::Error::Eof) => break,
            Err(error) => return Err(error.into()),
        }
    }

    Ok(None)
}

fn target_stream_timestamp(time_seconds: f64, stream_start: i64, time_base: Rational) -> i64 {
    let start = stream_start.max(0);
    let ticks = (time_seconds * f64::from(time_base.denominator())
        / f64::from(time_base.numerator()))
    .round();

    if !ticks.is_finite() {
        return start;
    }

    start.saturating_add(ticks.clamp(0.0, i64::MAX as f64) as i64)
}

fn rgba_from_frame(source: &frame::Video, max_width: Option<u32>) -> Result<RgbaFrame, MediaError> {
    let source_width = source.width();
    let source_height = source.height();
    if source_width == 0 || source_height == 0 {
        return Err(MediaError::Scale(
            "decoded frame has zero dimensions".into(),
        ));
    }

    let (target_width, target_height) = match max_width {
        Some(max_width) if source_width > max_width => {
            let height = ((u64::from(source_height) * u64::from(max_width)
                + u64::from(source_width) / 2)
                / u64::from(source_width))
            .max(1) as u32;
            (max_width, height)
        }
        _ => (source_width, source_height),
    };

    let row_bytes = (target_width as usize)
        .checked_mul(4)
        .ok_or_else(|| MediaError::Scale("scaled frame row size overflowed".into()))?;
    let total_bytes = row_bytes
        .checked_mul(target_height as usize)
        .ok_or_else(|| MediaError::Scale("scaled frame size overflowed".into()))?;
    if total_bytes > MAX_RGBA_BYTES {
        return Err(MediaError::Scale(format!(
            "scaled frame would require {total_bytes} bytes, exceeding the safety limit"
        )));
    }

    if source.format() == Pixel::None {
        return Err(MediaError::Scale(
            "decoded frame has no pixel format".into(),
        ));
    }
    if source.planes() == 0 {
        return Err(MediaError::Scale(
            "decoded frame has no image planes".into(),
        ));
    }

    let mut scaler = software::scaling::Context::get(
        source.format(),
        source_width,
        source_height,
        Pixel::RGBA,
        target_width,
        target_height,
        software::scaling::Flags::BILINEAR,
    )
    .map_err(|error| MediaError::Scale(error.to_string()))?;

    let mut converted = frame::Video::new(Pixel::RGBA, target_width, target_height);
    if converted.planes() == 0 {
        return Err(MediaError::Scale(
            "failed to allocate the RGBA conversion frame".into(),
        ));
    }
    scaler
        .run(source, &mut converted)
        .map_err(|error| MediaError::Scale(error.to_string()))?;

    let stride = converted.stride(0);
    if stride < row_bytes {
        return Err(MediaError::Scale(
            "RGBA frame has an invalid row stride".into(),
        ));
    }

    let data = converted.data(0);
    let mut pixels = Vec::with_capacity(total_bytes);
    for row in 0..target_height as usize {
        let start = row
            .checked_mul(stride)
            .ok_or_else(|| MediaError::Scale("RGBA row offset overflowed".into()))?;
        let end = start
            .checked_add(row_bytes)
            .ok_or_else(|| MediaError::Scale("RGBA row offset overflowed".into()))?;
        let row_data = data
            .get(start..end)
            .ok_or_else(|| MediaError::Scale("RGBA frame is smaller than expected".into()))?;
        pixels.extend_from_slice(row_data);
    }

    Ok(RgbaFrame {
        width: target_width as usize,
        height: target_height as usize,
        pixels,
    })
}
