# Fracture QA renders

Offline listening renders of the ten sound-design presets (the factory `Init`
preset is excluded). They are generated artifacts, not product content and not
part of the instrument: the plugin never reads these files and the preset bank
contains no audio.

## Reproduce

```sh
cd plugins/klyntone-fracture
cargo test --release --test render_presets -- --ignored --nocapture
```

The test writes the WAVs and `metrics.csv` next to this README. Set
`FRACTURE_RENDER_DIR=/some/dir` to write somewhere else. The render pass now
also measures LUFS-I and true peak through `ffmpeg ebur128=peak=true` and adds
correlation and the mono fold to `metrics.csv`, so `ffmpeg` must be on `PATH`.

- Format: stereo PCM 16-bit, 48 000 Hz, 10 s per preset.
- Source: the embedded preset bank applied through `apply_preset`, the same
  path the editor/host uses.
- Gesture: C3 / E3 / G3 / C4 (MIDI 48/52/55/60). Fast presets get repeated
  chord hits; Drone/Noir/Glass presets get longer overlapping entrances and
  releases so the tails are audible.
- No samples, no audio input, no external material. Every sound is synthesized.
- Rendering is deterministic; the same build and event stream produce the same
  file.

WAVs are listed in `renders/.gitignore` because they are large regenerable
artifacts; `metrics.csv` and this README are the tracked evidence.

## Measured metrics

Release build, ceiling −1 dBFS, limiter on, 2× oversampling as stored in each
preset. Peak/RMS in dBFS over both channels; DC is the mean of the whole render.

| # | Preset | Category | Gesture | File | Peak | RMS | Max Δ | DC | Out of range |
| ---: | --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | First Fracture | Impact | Strike (5 chord hits) | `01-first-fracture.wav` | −12.70 | −22.24 | 0.1919 | −70.73 | 0 |
| 2 | Obsidian Choir | Drone | Swell (4 entrances) | `02-obsidian-choir.wav` | −4.32 | −20.11 | 0.0463 | −96.56 | 0 |
| 3 | Chronos Bloom | Pulse | 20 pulses | `03-chronos-bloom.wav` | −9.43 | −20.38 | 0.2192 | −87.00 | 0 |
| 4 | Glass Cathedral | Glass | Halo arpeggio | `04-glass-cathedral.wav` | −6.99 | −20.18 | 0.0737 | −86.33 | 0 |
| 5 | Signal Requiem | Noir | Sparse notes | `05-signal-requiem.wav` | −6.73 | −24.75 | 0.1427 | −82.50 | 0 |
| 6 | Orbital Dust | Cosmic | Slow drone | `06-orbital-dust.wav` | −8.64 | −19.81 | 0.0415 | −96.64 | 0 |
| 7 | Temporal Rip | Collapse | Strike (5 chord hits) | `07-temporal-rip.wav` | −8.60 | −21.51 | 0.1738 | −90.20 | 0 |
| 8 | Carbon Aria | Hybrid | Sustained pad | `08-carbon-aria.wav` | −7.12 | −20.43 | 0.1644 | −66.49 | 0 |
| 9 | Event Horizon | Drone | Slow drone | `09-event-horizon.wav` | −10.42 | −21.13 | 0.0616 | −82.71 | 0 |
| 10 | Last Light | Noir | Sparse notes | `10-last-light.wav` | −9.43 | −20.33 | 0.0362 | −96.43 | 0 |

The exact numbers are in [`metrics.csv`](./metrics.csv), including LUFS-I,
true peak, correlation and the mono fold. All renders are finite, below full
scale and within [−1, 1]. `Max Δ` is the largest sample-to-sample step of the
whole render; the largest values are the designed transient attacks of First
Fracture and the pulses of Chronos Bloom, not discontinuities at block
boundaries (the block-split tests cover sample-accurate event timing).

## Loudness, true peak and mono compatibility

Measured on the tracked 16-bit WAVs with:

```sh
cargo test --release --test loudness_mono -- --ignored --nocapture
```

`LUFS-I` and `True peak` come from `ffmpeg -filter_complex ebur128=peak=true`.
`Correlation` is Pearson L/R over the whole render; `Mono Δ RMS` is the RMS
change when folding L+R to mono; `Mono peak` is the peak of that fold.

| # | Preset | LUFS-I | True peak | Correlation | Mono Δ RMS | Mono peak |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | First Fracture | −18.0 | −12.7 | +0.956 | −0.10 | −13.01 |
| 2 | Obsidian Choir | −18.0 | −4.3 | +0.775 | −0.52 | −6.14 |
| 3 | Chronos Bloom | −18.0 | −9.4 | +0.877 | −0.28 | −10.56 |
| 4 | Glass Cathedral | −18.0 | −7.0 | +0.548 | −1.12 | −8.28 |
| 5 | Signal Requiem | −18.0 | −6.7 | +0.898 | −0.31 | −7.90 |
| 6 | Orbital Dust | −18.0 | −8.6 | +0.652 | −0.83 | −9.34 |
| 7 | Temporal Rip | −18.0 | −8.6 | +0.389 | −1.58 | −9.73 |
| 8 | Carbon Aria | −18.0 | −7.1 | +0.715 | −0.67 | −10.22 |
| 9 | Event Horizon | −20.0 | −10.4 | +0.886 | −0.27 | −11.58 |
| 10 | Last Light | −18.0 | −9.4 | +0.819 | −0.43 | −10.73 |

All ten are below 0 dBFS true peak, correlate positively, and no preset loses
more than 6 dB when folded to mono (worst: Temporal Rip, −1.58 dB). The
integrated loudness spread is **2.0 LU** (−20.0..−18.0 LUFS), within the 3 LU
target in the test plan. The native `master_gain` of nine presets was
gain-staged to −18 LUFS; Event Horizon floors at −20.0 LUFS because its
`df_sub_level` of 0.9 requires `master_gain <= -7 dB` under coherence rule
COH-006, leaving 2.0 LU of spread. The maximum true peak is −4.3 dBFS
(Obsidian Choir), well below the −1 dBFS ceiling, so no preset drives the
limiter and the loudness change is pure gain staging, not compression.

## Notes and limits

- The gestures are QA material for listening and headroom checks, not musical
  demos. They deliberately exercise each engine and the longer tails.
- The WAVs are 16-bit, so their measured peak after quantization can differ
  by up to one LSB from the float metric in `metrics.csv`.
- Peak/RMS do not replace the loudness and mono/stereo checks above; LUFS and
  mono correlation are measured in the loudness table and the 3 LU spread
  target is now met.
- These renders do not replace a host/DAW listening pass, which the release
  plan lists as a manual gate.
