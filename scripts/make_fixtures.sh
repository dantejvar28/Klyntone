#!/usr/bin/env bash
# Generates local test fixtures for Klyntone under ./test-media.
# Requires ffmpeg with libx264 and aac.
set -euo pipefail

OUT="${1:-test-media}"
mkdir -p "$OUT"

echo "==> 1080p30 test video with stereo audio (10 s)"
ffmpeg -hide_banner -loglevel error -y \
  -f lavfi -i "testsrc2=size=1920x1080:rate=30:duration=10" \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=10" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p \
  -c:a aac -b:a 192k -shortest \
  "$OUT/test-1080p.mp4"

echo "==> 48 kHz stereo WAV (5 s, 440 Hz left / 660 Hz right)"
ffmpeg -hide_banner -loglevel error -y \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=5" \
  -f lavfi -i "sine=frequency=660:sample_rate=48000:duration=5" \
  -filter_complex "[0:a][1:a]join=inputs=2:channel_layout=stereo[a]" \
  -map "[a]" -c:a pcm_s24le "$OUT/test-stereo.wav"

echo "==> MP3 (5 s)"
ffmpeg -hide_banner -loglevel error -y \
  -i "$OUT/test-stereo.wav" -c:a libmp3lame -b:a 256k "$OUT/test-stereo.mp3"

echo "==> FLAC (5 s)"
ffmpeg -hide_banner -loglevel error -y \
  -i "$OUT/test-stereo.wav" -c:a flac "$OUT/test-stereo.flac"

echo "Done: $OUT"
