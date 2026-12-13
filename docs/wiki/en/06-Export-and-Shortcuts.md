**English** · [Français](../fr/06-Export-and-Shortcuts.md) · [Español](../es/06-Export-and-Shortcuts.md) · [中文 (简体)](../zh/06-Export-and-Shortcuts.md)

# 06 · Export & Shortcuts

When your mix is ready, you can export your project as a standalone audio file or as a video with your new audio mix baked in.

---

## Exporting Audio (`File → Export audio…`)

1. Go to **File → Export audio…** (or search *"Export audio"* in `Ctrl+K`).
2. Choose your **Format**:
   - **WAV · 16-bit PCM** (standard CD/video audio)
   - **WAV · 24-bit PCM** (high-resolution studio master)
   - **WAV · 32-bit float** (maximum headroom)
   - **FLAC · lossless** (compressed without quality loss)
   - **MP3 · LAME** (compact, universal sharing)
   - **OGG · Vorbis** (open-source compressed audio)
3. Set **Channels** (**Stereo** or **Mono (downmix)**) and **Sample rate** (defaults to your project rate).
4. Optionally check **Normalize peak to -1 dBFS** to ensure a loud, clip-free master.
5. Click **Export** and choose where to save the file. Klyntone exports in the background so the interface stays responsive.

![Master FX chain ready for audio and video export](../../screenshots/f4-master-fx.png)
*Master bus processing and effects chain applied to the final mix when exporting audio or MP4 video.*

---

## Exporting Video (`File → Export video…`)

If your project includes a video track:
1. Go to **File → Export video…**.
2. Choose the output `.mp4` filename.
3. Klyntone renders your full audio mix and combines it with your video into a ready-to-share **MP4** file.

> [!TIP]
> **Exporting from the terminal:** You can also export a saved project without opening the UI:
> ```bash
> klyntone --project my-project.klyntone --export-audio output.wav
> klyntone --project my-project.klyntone --export-video output.mp4
> ```

---

## Complete Keyboard Shortcuts

### General & Project
| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` | Open **Command Palette** (`Search commands`) |
| `Ctrl+Shift+I` | Toggle **AI Agent Panel** |
| `Ctrl+O` | Open project |
| `Ctrl+S` | Save project |
| `Ctrl+Z` | Undo |
| `Ctrl+Shift+Z` | Redo |

### Transport & Navigation
| Shortcut | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `Esc` | Stop |
| `Home` | Go to start |
| `Ctrl+Scroll` | Zoom in / out (anchored at mouse pointer) |
| `F` | Fit zoom to window |

### Tracks & Timeline Editing
| Shortcut | Action |
| :--- | :--- |
| `Ctrl+T` | Add track (opens track type menu) |
| `Ctrl+E` | Split selected clip at playhead |
| `Del` | Delete selected clip |

### Computer MIDI Keyboard
| Shortcut | Action |
| :--- | :--- |
| `Z / S / X / D / C / V / G / B / H / N / J / M` | Play lower octave notes |
| `Q / 2 / W / 3 / E / R / 5 / T / 6 / Y / 7 / U` | Play upper octave notes |
| `[` | Octave down |
| `]` | Octave up |

---

[← Sample Editor](05-Sample-Editor.md) · [Wiki Home](Home.md) · [Next: AI Agent & MCP →](07-AI-Agent-and-MCP.md) · [Back to README](../../../README.md)
