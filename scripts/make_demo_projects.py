#!/usr/bin/env python3
"""Generates demo Klyntone projects from scripts/make_fixtures.sh output."""
import argparse
import json
import uuid
from pathlib import Path


def audio_project(fixtures: Path) -> dict:
    files = [
        ("test-stereo.wav", "Audio WAV", [61, 156, 190]),
        ("test-stereo.mp3", "Audio MP3", [94, 148, 112]),
        ("test-stereo.flac", "Audio FLAC", [181, 138, 74]),
    ]
    assets, tracks = [], []
    duration = 240_000
    for index, (filename, label, color) in enumerate(files):
        asset_id, track_id, clip_id = (str(uuid.uuid4()) for _ in range(3))
        assets.append({
            "id": asset_id,
            "path": str(fixtures / filename),
            "kind": "audio",
            "name": filename,
            "sample_rate": 48_000,
            "channels": 2,
            "duration_samples": duration,
        })
        tracks.append({
            "id": track_id,
            "name": label,
            "kind": "audio",
            "gain_db": 0.0,
            "pan": 0.0,
            "muted": False,
            "solo": False,
            "armed": False,
            "input": "none",
            "height": 110.0,
            "color": color,
            "clips": [{
                "id": clip_id,
                "asset_id": asset_id,
                "name": filename,
                "start": index * 96_000,
                "offset": 0,
                "duration": duration,
                "fade_in": 4_800,
                "fade_out": 4_800,
                "gain_db": 0.0,
            }],
            "effects": [],
        })
    return {
        "schema_version": 1,
        "name": "Demo F1 - 3 audios",
        "sample_rate": 48_000,
        "tempo": {"bpm": 120.0, "time_sig_num": 4, "time_sig_den": 4},
        "master_gain_db": 0.0,
        "tracks": tracks,
        "assets": assets,
        "master_effects": [],
        "markers": [{
            "id": str(uuid.uuid4()),
            "position": 240_000,
            "name": "Marcador",
            "color": [235, 190, 80],
        }],
        "video_asset": None,
    }


def video_project(fixtures: Path) -> dict:
    video = fixtures / "test-1080p.mp4"
    asset_id, video_track, audio_track = (str(uuid.uuid4()) for _ in range(3))
    video_clip, audio_clip = str(uuid.uuid4()), str(uuid.uuid4())
    duration = 480_000
    clip = lambda clip_id, asset: {
        "id": clip_id,
        "asset_id": asset,
        "name": "test-1080p",
        "start": 0,
        "offset": 0,
        "duration": duration,
        "fade_in": 0,
        "fade_out": 0,
        "gain_db": 0.0,
    }
    return {
        "schema_version": 1,
        "name": "Demo 1080p",
        "sample_rate": 48_000,
        "tempo": {"bpm": 120.0, "time_sig_num": 4, "time_sig_den": 4},
        "master_gain_db": 0.0,
        "tracks": [
            {
                "id": video_track,
                "name": "Video · test-1080p",
                "kind": "video",
                "gain_db": 0.0, "pan": 0.0, "muted": False, "solo": False,
                "armed": False, "input": "none", "height": 132.0,
                "color": [128, 103, 181],
                "clips": [clip(video_clip, asset_id)],
                "effects": [],
            },
            {
                "id": audio_track,
                "name": "Audio · test-1080p",
                "kind": "audio",
                "gain_db": 0.0, "pan": 0.0, "muted": False, "solo": False,
                "armed": False, "input": "none", "height": 88.0,
                "color": [61, 156, 190],
                "clips": [clip(audio_clip, asset_id)],
                "effects": [],
            },
        ],
        "assets": [{
            "id": asset_id,
            "path": str(video),
            "kind": "video",
            "name": "test-1080p",
            "sample_rate": 48_000,
            "channels": 2,
            "duration_samples": duration,
            "video": {
                "width": 1920,
                "height": 1080,
                "fps_num": 30,
                "fps_den": 1,
                "codec": "h264",
                "duration_samples": duration,
            },
        }],
        "master_effects": [],
        "markers": [],
        "video_asset": asset_id,
    }


def midi_project() -> dict:
    track_id = str(uuid.uuid4())
    clip_id = str(uuid.uuid4())
    notes = []
    for index, pitch in enumerate([60, 64, 67, 72]):
        notes.append({
            "id": str(uuid.uuid4()),
            "pitch": pitch,
            "velocity": 100,
            "start_beats": 1.0 + index * 0.5,
            "duration_beats": 1.0,
        })
    return {
        "schema_version": 1,
        "name": "Demo MIDI",
        "sample_rate": 48_000,
        "tempo": {"bpm": 120.0, "time_sig_num": 4, "time_sig_den": 4},
        "master_gain_db": 0.0,
        "tracks": [{
            "id": track_id,
            "name": "Instrumento MIDI",
            "kind": "instrument",
            "gain_db": 0.0, "pan": 0.0, "muted": False, "solo": False,
            "armed": False, "input": "none", "height": 110.0,
            "color": [181, 138, 74],
            "clips": [],
            "midi_clips": [{
                "id": clip_id,
                "name": "Demo MIDI",
                "start": 0,
                "duration": 384_000,
                "notes": notes,
            }],
            "effects": [],
        }],
        "assets": [],
        "master_effects": [],
        "markers": [],
        "video_asset": None,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--fixtures", default="/tmp/klyntone-fixtures")
    parser.add_argument("--out", default="/tmp")
    args = parser.parse_args()
    fixtures = Path(args.fixtures).expanduser().resolve()
    out = Path(args.out).expanduser().resolve()
    out.mkdir(parents=True, exist_ok=True)
    for name, project in [
        ("klyntone-audio-demo.klyntone", audio_project(fixtures)),
        ("klyntone-demo.klyntone", video_project(fixtures)),
        ("klyntone-midi-demo.klyntone", midi_project()),
    ]:
        path = out / name
        path.write_text(json.dumps(project, indent=2))
        print(path)


if __name__ == "__main__":
    main()
