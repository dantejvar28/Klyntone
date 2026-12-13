**English** · [Français](../fr/05-Sample-Editor.md) · [Español](../es/05-Sample-Editor.md) · [中文 (简体)](../zh/05-Sample-Editor.md)

# 05 · Sample Editor

The **Sample Editor** lets you clean up, repair, and transform individual audio clips in detail—without touching your original audio files on disk.

---

## Opening the Sample Editor

1. Click an audio clip on the timeline to select it.
2. Open **Edit → Sample editor…** (or press `Ctrl+K` and search **Sample editor…**).

![Klyntone Sample Editor window](../../screenshots/ui-redesign/sample-editor-after.png)
*The Sample Editor showing the clip waveform, range selection, restoration tools, EQ, loudness, and Time/Pitch controls.*

> [!NOTE]
> **Non-destructive versioning:** When you click **Apply changes**, Klyntone creates a **new version** of the audio in your project's `.cache/` folder. Your original file is never overwritten, and you can undo (`Ctrl+Z`) at any time.

---

## Selecting & Basic Editing

- **Select a range**: Drag across the waveform with your mouse. If nothing is selected, most processors apply to the **Whole clip**.
- **Zoom**: Zoom in on the waveform for sample-accurate edits.
- **Clipboard**: Use **Cut**, **Copy**, **Paste**, and **Delete** to remove breaths, clicks, or unwanted pauses.
- **Undo / Redo**: The Sample Editor has its own **Undo** and **Redo** buttons while you work.

---

## Level, Fades & Utility Tools

- **Normalize**: Raises the peak level cleanly without clipping.
- **Amplify**: Boost or reduce volume by a specific gain amount.
- **Fade in** / **Fade out**: Smoothly ramp volume in or out over your selection.
- **Reverse**: Flips the audio backward (great for creative risers and transitions).
- **Invert**: Flips the audio phase polarity.
- **Remove DC**: Centers an off-center waveform to prevent clicks at edit points.

---

## Audio Cleanup & Restoration

- **Noise reduction**:
  1. Select a short (~0.5 second) section that contains **only background noise** (like room hiss or fan hum) as your profile.
  2. Click **Noise reduction**, adjust the strength, and click **Apply reduction**.
- **De-hum**: Removes steady electrical hum (50/60 Hz and harmonics).
- **De-click**: Automatically smooths out sharp mouth clicks, pops, or vinyl crackle.
- **Gate**: Silences quiet background noise below a chosen threshold.

---

## Tone, Dynamics & Loudness

- **EQ**: Quick 3-band (**Low**, **Mid**, **High**) tonal shaping directly on the clip.
- **Compressor**: Evens out loud and quiet parts of a vocal or instrument take.
- **Loudness**: Normalizes the clip to a target **EBU R128 LUFS** loudness standard (ideal for podcasts, streaming, and broadcast dialogue).

---

## Time-Stretch & Pitch (`Time/Pitch`)

Powered by **Rubber Band**, **Time/Pitch** lets you:
- **Time-stretch**: Speed up or slow down a clip (`Duration ×`) without changing its pitch.
- **Pitch**: Shift the pitch up or down in semitones without changing the clip's duration.

When you are happy with your edits, click **Apply changes** to update the clip on the timeline.

---

[← Mixer, Effects & Plugins](04-Mixer-Effects-and-Plugins.md) · [Wiki Home](Home.md) · [Next: Export & Shortcuts →](06-Export-and-Shortcuts.md) · [Back to README](../../../README.md)
