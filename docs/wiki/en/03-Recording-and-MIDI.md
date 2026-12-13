**English** · [Français](../fr/03-Recording-and-MIDI.md) · [Español](../es/03-Recording-and-MIDI.md) · [中文 (简体)](../zh/03-Recording-and-MIDI.md)

# 03 · Recording & MIDI

Klyntone lets you record live audio (vocals, guitars, podcasts) and compose music using MIDI, virtual instruments, your computer keyboard, or a hardware MIDI controller.

---

## Recording Audio

### 1. Check Your Audio Settings
Open **Help → Settings… → Audio**:
- Choose your **Output** and **Input** devices.
- Pick **Channels**: `1 (mono)` (great for a single microphone) or `2 (stereo)`.
- Adjust **Buffer** size if you hear clicks/crackles (higher = more stable, lower = less delay).
- Toggle **Monitoring** if you want to hear yourself live through headphones while recording.
- Use **Latency** compensation if recorded clips need alignment.

### 2. Arm and Record
1. Select an **Audio track** (or create one with `Ctrl+T`).
2. Click **Arm** on the track header (or **Arm for recording** in the **Inspector**).
3. Select the input channel (`Mono` or `Stereo`) in the **Inspector**.
4. Click **Record** in the top transport bar to start recording, and click **Stop recording** (or press `Space`/`Esc`) when finished.

Klyntone records in high-precision **32-bit float WAV** so you won't lose detail even on quiet or loud takes.

![Audio recording on an armed track](../../screenshots/f2-recording.png)
*Live audio recording onto an armed track with real-time waveform capture.*

---

## Instrument Tracks & Virtual Instruments (VSTi)

To play synths, pianos, or orchestras:
1. Create an **Instrument track** (`Ctrl+T` → **Instrument track**).
2. In the **Inspector**, click **Add VSTi** and choose an instrument plugin—for example:
   - **Klyntone Orchestra** (SFZ orchestral sampler)
   - **Klyntone NOCTYRA** (8-voice classic 80s-inspired synth)
   - **Klyntone Fracture** (16-voice cinematic synthesizer)
   - Or any installed VST3/VST2/LV2 instrument (including **ZynAddSubFX** or **sfizz**).
3. Click **Editor** in the Inspector to open the instrument's interface and choose presets.

---

## Playing with Your Computer MIDI Keyboard

No MIDI hardware? You can play any selected Instrument track directly from your computer keyboard:

1. Turn it on via **View → Computer MIDI keyboard**, or click **MIDI Keyboard** in the top bar, or open the **Keyboard** tab in the bottom dock (`View → Show on-screen keyboard`).
2. Play notes using two rows of keys:
   - **Lower octave**: `Z`, `S`, `X`, `D`, `C`, `V`, `G`, `B`, `H`, `N`, `J`, `M`
   - **Upper octave**: `Q`, `2`, `W`, `3`, `E`, `R`, `5`, `T`, `6`, `Y`, `7`, `U`
3. Press **`[`** to shift **Octave down** and **`]`** to shift **Octave up**.
4. You can also click the keys on the on-screen piano directly.

> [!TIP]
> If you don't hear anything when pressing keys, make sure an **Instrument track** is selected, has an instrument loaded, and is not muted!

---

## Hardware MIDI Controllers & Quantize

If you have a USB MIDI keyboard or controller:
1. Open **Help → Settings…** and go to the **MIDI input** section.
2. Leave **Port** on **First available port** or pick your device (click **Refresh ports** if you plugged it in after launching Klyntone).
3. Optionally enable **Quantize** to automatically snap recorded MIDI notes to the beat grid.

---

## Editing Notes in the Piano Roll

To edit MIDI notes, select a MIDI clip (or create one with **Track → Add MIDI clip**) and open the **Piano roll**:

- **Tools**:
  - **Draw**: Click on the grid to add notes; drag the right edge of a note to resize its length.
  - **Select**: Click or drag to select notes (`Shift` adds to selection); drag to move in time or pitch.
  - **Erase**: Click notes to delete them.
- **Toolbar Actions**:
  - **Snap** & **Length**: Control the grid resolution and default note length.
  - **Quantize**: Align selected notes (or all notes) to the snap grid.
  - **Duplicate** / **Delete** / **Undo** / **Redo**.
  - **Fit range**: Automatically zooms vertically to frame all notes in the clip.
  - **Follow**: Scrolls the view automatically to follow the playhead during playback.
- **Dock or Float**: Click **Float** to pop the Piano roll out into its own resizable window, or **Dock bottom** to return it to the bottom dock.

![Docked Piano Roll MIDI editor](../../screenshots/piano-roll-dock.png)
*The dockable Piano Roll editor with Draw, Select, Erase, Snap, and Quantize controls.*

> [!TIP]
> Want to turn a MIDI performance into an audio clip (to save CPU or edit it in the Sample Editor)? Select the track and click **Render VSTi to audio** in the **Inspector**.

---

[← Audio & Video Timeline](02-Audio-and-Video-Timeline.md) · [Wiki Home](Home.md) · [Next: Mixer, Effects & Plugins →](04-Mixer-Effects-and-Plugins.md) · [Back to README](../../../README.md)
