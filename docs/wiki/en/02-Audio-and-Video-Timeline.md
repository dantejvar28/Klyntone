**English** · [Français](../fr/02-Audio-and-Video-Timeline.md) · [Español](../es/02-Audio-and-Video-Timeline.md) · [中文 (简体)](../zh/02-Audio-and-Video-Timeline.md)

# 02 · Audio & Video Timeline

The timeline is the heart of Klyntone. All timeline editing is **non-destructive**, meaning your original audio and video files on disk are never modified.

---

## Adding Tracks

Press **`Ctrl+T`** or click the **`+` (Add track)** button at the bottom of the track headers (or use the **Track** menu) to create:

- **Audio track** — For imported audio files and microphone/line recordings.
- **Instrument track** — For MIDI clips and virtual instruments (VSTi).
- **Video track** — Displays a filmstrip preview of your video synchronized with the audio timeline.
- **Bus track** — Groups multiple tracks together so you can control their volume or add shared effects.

---

## Importing Audio & Video

- **Import Audio**: Go to **File → Import audio…** (supports **WAV, FLAC, MP3, OGG, and M4A**).
- **Import Video**: Go to **File → Import video…** to load a video file. Klyntone creates a Video track with a filmstrip preview and places its audio on an Audio track so you can edit, clean up, or replace the sound freely.

> [!TIP]
> You can import multiple audio files onto different tracks to layer dialogue, music, and sound effects while watching your video stay in sync.

---

## Navigating the Timeline

| Action | How to Do It |
| :--- | :--- |
| **Play / Pause** | Press `Space` |
| **Stop** | Press `Esc` |
| **Go to start** | Press `Home` |
| **Move playhead** | Click anywhere on the top time ruler |
| **Zoom in / out** | Hold **`Ctrl` + Mouse Wheel** (zooms toward your mouse pointer) |
| **Fit project to window** | Press **`F`** (or **View → Fit zoom to window**) |
| **Snap to grid** | Toggle the **Snap to grid** button in the transport bar |

---

## Editing Clips

Click any clip on the timeline to select it and view its details in the **Inspector** tab:

- **Move**: Drag a clip left or right along its track (or onto another compatible track).
- **Trim**: Drag the left or right edge of a clip to shorten or extend it.
- **Split at playhead**: Move the playhead where you want to cut, select the clip, and press **`Ctrl+E`** (or **Edit → Split at playhead**).
- **Fades**: Adjust fade-in and fade-out directly on the clip handles.
- **Delete**: Select a clip and press **`Del`** (or **Edit → Delete clip**).
- **Undo / Redo**: Press **`Ctrl+Z`** to undo and **`Ctrl+Shift+Z`** to redo.

---

## Volume & Pan Automation

You can animate track volume and stereo pan over time directly on the timeline:
- Click **Automate gain** or **Automate pan** in the **Mixer** to reveal an automation lane beneath the track.
- Click and drag points along the curve to create smooth fades, ducking, or panning movements.

![Volume and pan automation lanes on the timeline](../../screenshots/automation.png)
*Track automation lanes showing volume and pan curves edited directly on the timeline.*

---

## Managing Tracks

Right-click a track header (or use the track header buttons) to:
- **Mute** / **Solo** the track
- **Arm** the track for recording
- **Rename track…** or change **Track color**
- Change **Height** (`Small`, `Medium`, `Large`)
- **Reset waveform amplitude** if you scaled the visual waveform
- **Duplicate track**, **Move up / Move down**, or **Delete track…**

---

## Working with the Video Monitor

When you import a video, the **Video Monitor** shows the image synchronized to the audio clock:
- Move the monitor to **Bottom**, **Top**, **Right**, **Left**, or **Hide** it via **View** (or `Ctrl+K` → *"Video monitor"*).
- Drag the monitor's border in the main window to resize it—or set the size in **Help → Settings… → Video**.

![Synchronized Video Monitor and video filmstrip track](../../screenshots/f3-video-preview.png)
*The Video Monitor displaying synchronized playback alongside the video filmstrip and audio tracks.*

---

[← First Launch & Interface](01-First-Launch-and-Interface.md) · [Wiki Home](Home.md) · [Next: Recording & MIDI →](03-Recording-and-MIDI.md) · [Back to README](../../../README.md)
