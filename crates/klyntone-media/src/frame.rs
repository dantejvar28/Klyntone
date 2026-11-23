use std::path::{Path, PathBuf};

use ffmpeg_next::ffi::{self, AV_TIME_BASE};
use ffmpeg_next::format::Pixel;
use ffmpeg_next::{Rational, codec, color, format, frame, media, software};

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
    validate_time(time_seconds)?;

    // One-shot extraction reuses the persistent reader so both paths share the
    // same demux/decode/scaling logic.
    let mut reader = VideoFrameReader::open(path)?;
    reader
        .frame_at_impl(time_seconds, max_width)
        .map(|decoded| decoded.frame)
}

/// A decoded frame together with the stream timestamp it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoFrame {
    pub frame: RgbaFrame,
    /// Presentation time in seconds, relative to the start of the video stream.
    pub timestamp_seconds: f64,
}

/// Forward requests farther than this from the current position re-seek
/// instead of decoding every intermediate frame.
const FORWARD_SEEK_THRESHOLD_SECONDS: f64 = 0.5;

/// A persistent video decoder that keeps the demuxer and codec open between
/// frame requests.
///
/// Opening a file and seeking to a keyframe costs hundreds of milliseconds on
/// HD footage, so this reader only seeks when the requested time moves
/// backwards or jumps ahead by more than 0.5 seconds. Forward requests are
/// served by decoding and discarding intermediate frames (without scaling or
/// converting them), and only the frame that is actually displayed is
/// converted to RGBA.
pub struct VideoFrameReader {
    path: PathBuf,
    input: format::context::Input,
    stream_index: usize,
    time_base: Rational,
    stream_start: i64,
    frame_interval: f64,
    decoder: codec::decoder::Video,
    current_time: Option<f64>,
    eof: bool,
    file_opens: u64,
    /// Last converted frame, keyed by the requested `max_width`, so repeated or
    /// slightly backward requests do not decode again.
    cached: Option<(Option<u32>, f64, RgbaFrame)>,
    /// Last decoded native frame, reused when the requested time is past the
    /// end of the stream (the one-shot path also returns the last frame there).
    last_native: Option<frame::Video>,
}

impl VideoFrameReader {
    /// Opens `path` and keeps its demuxer and video decoder alive until the
    /// reader is dropped.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, MediaError> {
        crate::init()?;

        let path = path.as_ref().to_path_buf();
        let stream = OpenStream::open(&path)?;

        Ok(Self {
            path,
            input: stream.input,
            stream_index: stream.stream_index,
            time_base: stream.time_base,
            stream_start: stream.stream_start,
            frame_interval: stream.frame_interval,
            decoder: stream.decoder,
            current_time: None,
            eof: false,
            file_opens: 1,
            cached: None,
            last_native: None,
        })
    }

    /// The file this reader was opened from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Number of times the input file was opened. Sequential playback should
    /// keep this at `1`; it only grows when a container cannot seek and the
    /// reader has to reopen.
    pub fn file_opens(&self) -> u64 {
        self.file_opens
    }

    /// Seeks only when `time_seconds` is behind the current position or more
    /// than half a second ahead of it. Returns whether a seek was performed.
    pub fn seek_to(&mut self, time_seconds: f64) -> Result<bool, MediaError> {
        validate_time(time_seconds)?;

        let needs_seek = match self.current_time {
            None => time_seconds > FORWARD_SEEK_THRESHOLD_SECONDS,
            Some(current) => {
                time_seconds < current - self.frame_interval * 1.5
                    || time_seconds - current > FORWARD_SEEK_THRESHOLD_SECONDS
            }
        };

        if needs_seek {
            self.seek_to_internal(time_seconds)?;
        }

        Ok(needs_seek)
    }

    /// Decodes the next frame in stream order and scales it to at most
    /// `max_width` pixels wide. Returns `None` once the stream is exhausted.
    pub fn next_frame_scaled(&mut self, max_width: u32) -> Result<Option<VideoFrame>, MediaError> {
        validate_max_width(max_width)?;

        let Some(frame) = self.next_decoded_frame()? else {
            return Ok(None);
        };

        self.finish_frame(frame, Some(max_width)).map(Some)
    }

    /// Returns the frame at (or immediately after) `time_seconds`, scaled to at
    /// most `max_width` pixels wide.
    ///
    /// This is the playback path: nearby forward requests decode sequentially
    /// and skip intermediate frames, while backward or far-forward requests
    /// seek once and reuse the already-open decoder.
    pub fn frame_at(
        &mut self,
        time_seconds: f64,
        max_width: u32,
    ) -> Result<VideoFrame, MediaError> {
        validate_time(time_seconds)?;
        validate_max_width(max_width)?;

        self.frame_at_impl(time_seconds, Some(max_width))
    }

    fn frame_at_impl(
        &mut self,
        time_seconds: f64,
        max_width: Option<u32>,
    ) -> Result<VideoFrame, MediaError> {
        if let Some(cached) = self.cached_frame(time_seconds, max_width) {
            return Ok(cached);
        }

        // Past the end of the stream: keep returning the last decoded frame
        // instead of seeking (or failing) on every playback tick.
        if self.eof
            && let Some(current) = self.current_time
            && time_seconds >= current - self.frame_interval * 1.5
            && self.last_native.is_some()
        {
            let frame = self.last_native.take().expect("checked above");
            let decoded = self.convert_frame(&frame, max_width)?;
            self.last_native = Some(frame);
            return Ok(decoded);
        }

        self.seek_to(time_seconds)?;

        let target_timestamp =
            target_stream_timestamp(time_seconds, self.stream_start, self.time_base);
        let mut fallback: Option<frame::Video> = None;
        let mut inspected = 0usize;

        loop {
            let Some(frame) = self.next_decoded_frame()? else {
                break;
            };

            inspected += 1;
            if inspected > MAX_FRAMES_AFTER_SEEK {
                return Err(MediaError::Decode(
                    "too many frames were inspected without reaching the target timestamp".into(),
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
                return self.finish_frame(frame, max_width);
            }

            // Keep only the last pre-target frame (in case the target is past
            // the end of the stream) and avoid converting skipped frames.
            fallback = Some(frame);
        }

        if let Some(frame) = fallback {
            return self.finish_frame(frame, max_width);
        }

        Err(MediaError::Decode(
            "could not decode a video frame from the input".into(),
        ))
    }

    fn cached_frame(&self, time_seconds: f64, max_width: Option<u32>) -> Option<VideoFrame> {
        let (cached_width, cached_time, frame) = self.cached.as_ref()?;

        if *cached_width != max_width || time_seconds > cached_time + f64::EPSILON {
            return None;
        }
        if cached_time - time_seconds > self.frame_interval * 1.5 {
            return None;
        }

        Some(VideoFrame {
            frame: frame.clone(),
            timestamp_seconds: *cached_time,
        })
    }

    fn finish_frame(
        &mut self,
        frame: frame::Video,
        max_width: Option<u32>,
    ) -> Result<VideoFrame, MediaError> {
        let decoded = self.convert_frame(&frame, max_width)?;
        self.last_native = Some(frame);
        Ok(decoded)
    }

    fn convert_frame(
        &mut self,
        frame: &frame::Video,
        max_width: Option<u32>,
    ) -> Result<VideoFrame, MediaError> {
        let timestamp_seconds = frame
            .timestamp()
            .or_else(|| frame.pts())
            .map(|timestamp| self.timestamp_seconds(timestamp))
            .unwrap_or_else(|| self.current_time.unwrap_or(0.0));

        let rgba = rgba_from_frame(frame, max_width)?;
        self.current_time = Some(timestamp_seconds);
        self.cached = Some((max_width, timestamp_seconds, rgba.clone()));

        Ok(VideoFrame {
            frame: rgba,
            timestamp_seconds,
        })
    }

    fn timestamp_seconds(&self, timestamp: i64) -> f64 {
        let ticks = timestamp.saturating_sub(self.stream_start.max(0)) as f64;
        let seconds =
            ticks * f64::from(self.time_base.numerator()) / f64::from(self.time_base.denominator());

        if seconds.is_finite() { seconds } else { 0.0 }
    }

    fn seek_to_internal(&mut self, time_seconds: f64) -> Result<(), MediaError> {
        // `avformat_seek_file` targets the closest keyframe at/before the
        // requested timestamp; frames are then decoded forward and filtered by
        // PTS, exactly like the one-shot extraction path.
        let seek_target = seek_timestamp(time_seconds);
        if self.input.seek(seek_target, ..).is_ok() {
            self.decoder.flush();
            self.reset_after_seek();
            return Ok(());
        }

        // Some containers cannot seek. Reopening is the only way to start over
        // and still produce the requested frame.
        self.reopen()
    }

    fn reopen(&mut self) -> Result<(), MediaError> {
        let stream = OpenStream::open(&self.path)?;

        self.input = stream.input;
        self.stream_index = stream.stream_index;
        self.time_base = stream.time_base;
        self.stream_start = stream.stream_start;
        self.frame_interval = stream.frame_interval;
        self.decoder = stream.decoder;
        self.file_opens += 1;
        self.reset_after_seek();

        Ok(())
    }

    fn reset_after_seek(&mut self) {
        self.current_time = None;
        self.eof = false;
        self.cached = None;
        self.last_native = None;
    }

    /// Returns the next decoded frame in presentation order, reading and
    /// sending packets as needed. The demuxer and decoder stay open across
    /// calls.
    fn next_decoded_frame(&mut self) -> Result<Option<frame::Video>, MediaError> {
        if let Some(frame) = self.receive_frame()? {
            return Ok(Some(frame));
        }
        if self.eof {
            return Ok(None);
        }

        loop {
            let mut video_packet = None;
            for (stream, packet) in self.input.packets() {
                if stream.index() == self.stream_index {
                    video_packet = Some(packet);
                    break;
                }
            }

            let Some(packet) = video_packet else {
                self.eof = true;
                let _ = self.decoder.send_eof();
                return self.receive_frame();
            };

            let mut retries = 0;
            loop {
                match self.decoder.send_packet(&packet) {
                    Ok(()) => {
                        if let Some(frame) = self.receive_frame()? {
                            return Ok(Some(frame));
                        }
                        break;
                    }
                    Err(ref error) if is_again(error) => {
                        if let Some(frame) = self.receive_frame()? {
                            return Ok(Some(frame));
                        }
                        retries += 1;
                        if retries > 16 {
                            return Err(MediaError::Decode(
                                "video decoder rejected a packet without making progress".into(),
                            ));
                        }
                    }
                    Err(ffmpeg_next::Error::Eof) => {
                        self.eof = true;
                        return Ok(None);
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
    }

    fn receive_frame(&mut self) -> Result<Option<frame::Video>, MediaError> {
        let mut frame = frame::Video::empty();

        match self.decoder.receive_frame(&mut frame) {
            Ok(()) => Ok(Some(frame)),
            Err(ref error) if is_again(error) => Ok(None),
            Err(ffmpeg_next::Error::Eof) => {
                self.eof = true;
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
}

/// The demuxer and decoder state needed to (re)create a [`VideoFrameReader`].
struct OpenStream {
    input: format::context::Input,
    stream_index: usize,
    time_base: Rational,
    stream_start: i64,
    frame_interval: f64,
    decoder: codec::decoder::Video,
}

impl OpenStream {
    fn open(path: &Path) -> Result<Self, MediaError> {
        let input = format::input(path)?;

        let (stream_index, time_base, stream_start, frame_interval, decoder) = {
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

            let rate = stream.avg_frame_rate();
            let frame_interval = if rate.numerator() > 0 && rate.denominator() > 0 {
                (f64::from(rate.denominator()) / f64::from(rate.numerator()))
                    .clamp(1.0 / 240.0, 1.0)
            } else {
                1.0 / 30.0
            };

            let context = codec::context::Context::from_parameters(stream.parameters())?;
            let mut decoder = context.decoder().video()?;
            decoder.set_packet_time_base(time_base);

            (
                stream.index(),
                time_base,
                stream.start_time(),
                frame_interval,
                decoder,
            )
        };

        Ok(Self {
            input,
            stream_index,
            time_base,
            stream_start,
            frame_interval,
            decoder,
        })
    }
}

fn validate_time(time_seconds: f64) -> Result<(), MediaError> {
    if !time_seconds.is_finite() || time_seconds < 0.0 {
        return Err(MediaError::Decode(
            "frame timestamp must be a finite, non-negative number".into(),
        ));
    }

    Ok(())
}

fn validate_max_width(max_width: u32) -> Result<(), MediaError> {
    if max_width == 0 {
        return Err(MediaError::Scale(
            "max_width must be greater than zero".into(),
        ));
    }

    Ok(())
}

fn seek_timestamp(time_seconds: f64) -> i64 {
    let target = (time_seconds * f64::from(AV_TIME_BASE)).round();

    if target.is_finite() && target > 0.0 {
        target.min(i64::MAX as f64) as i64
    } else {
        0
    }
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

/// Maps a deprecated full-range (`YUVJ*`) pixel format to the equivalent
/// range-neutral one. Returns the format to hand to swscale and whether the
/// source planes carry full-range (JPEG) samples.
fn scaler_source_format(format: Pixel) -> (Pixel, bool) {
    match format {
        Pixel::YUVJ420P => (Pixel::YUV420P, true),
        Pixel::YUVJ422P => (Pixel::YUV422P, true),
        Pixel::YUVJ444P => (Pixel::YUV444P, true),
        Pixel::YUVJ440P => (Pixel::YUV440P, true),
        other => (other, false),
    }
}

/// Declares the source range/colour matrix to swscale when the frame uses the
/// full range. Without this, mapped `YUVJ*` frames would be interpreted as
/// limited-range and darken; the return value of `sws_setColorspaceDetails` is
/// allowed to be negative (unsupported conversion) and keeps swscale defaults.
fn set_source_colorspace(
    scaler: &mut software::scaling::Context,
    source: &frame::Video,
    deprecated_full_range: bool,
) {
    let full_range = deprecated_full_range || source.color_range() == color::Range::JPEG;
    if !full_range {
        return;
    }

    let matrix = match source.color_space() {
        color::Space::BT709 => ffi::SWS_CS_ITU709,
        color::Space::BT2020NCL | color::Space::BT2020CL => ffi::SWS_CS_BT2020,
        color::Space::SMPTE240M => ffi::SWS_CS_SMPTE240M,
        color::Space::FCC => ffi::SWS_CS_FCC,
        _ => ffi::SWS_CS_DEFAULT,
    };

    unsafe {
        let coefficients = ffi::sws_getCoefficients(matrix);
        // YUV source and RGBA destination both use the full range here;
        // brightness 0 and contrast/saturation 1.0 in 16.16 fixed point.
        ffi::sws_setColorspaceDetails(
            scaler.as_mut_ptr(),
            coefficients,
            1,
            coefficients,
            1,
            0,
            1 << 16,
            1 << 16,
        );
    }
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

    // The full-range `YUVJ*` formats are deprecated in FFmpeg. Handing them to
    // swscale logs "deprecated pixel format used..." for every frame and makes
    // the range handling implicit, so use the range-neutral equivalent and set
    // the source range explicitly instead.
    let (scaler_format, deprecated_full_range) = scaler_source_format(source.format());
    let mut scaler = software::scaling::Context::get(
        scaler_format,
        source_width,
        source_height,
        Pixel::RGBA,
        target_width,
        target_height,
        software::scaling::Flags::BILINEAR,
    )
    .map_err(|error| MediaError::Scale(error.to_string()))?;
    set_source_colorspace(&mut scaler, source, deprecated_full_range);

    let mut converted = frame::Video::new(Pixel::RGBA, target_width, target_height);
    if converted.planes() == 0 {
        return Err(MediaError::Scale(
            "failed to allocate the RGBA conversion frame".into(),
        ));
    }
    // `Context::run` rejects a frame whose format tag differs from the one the
    // scaler was created with, which is exactly what we want for the mapped
    // `YUVJ*` formats (same layout, different tag), so call sws_scale directly.
    let scaled = unsafe {
        ffi::sws_scale(
            scaler.as_mut_ptr(),
            (*source.as_ptr()).data.as_ptr() as *const *const u8,
            (*source.as_ptr()).linesize.as_ptr(),
            0,
            source_height as i32,
            (*converted.as_mut_ptr()).data.as_ptr(),
            (*converted.as_mut_ptr()).linesize.as_ptr(),
        )
    };
    if scaled < 0 {
        return Err(MediaError::Scale(
            "libswscale failed to convert the frame".into(),
        ));
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deprecated_yuvj_formats_are_mapped_to_range_neutral_formats() {
        assert_eq!(
            scaler_source_format(Pixel::YUVJ420P),
            (Pixel::YUV420P, true)
        );
        assert_eq!(
            scaler_source_format(Pixel::YUVJ422P),
            (Pixel::YUV422P, true)
        );
        assert_eq!(
            scaler_source_format(Pixel::YUVJ444P),
            (Pixel::YUV444P, true)
        );
        assert_eq!(
            scaler_source_format(Pixel::YUVJ440P),
            (Pixel::YUV440P, true)
        );
    }

    #[test]
    fn regular_formats_keep_their_range_and_format() {
        for format in [Pixel::YUV420P, Pixel::YUV422P, Pixel::YUV444P, Pixel::RGB24] {
            assert_eq!(scaler_source_format(format), (format, false));
        }
    }
}
