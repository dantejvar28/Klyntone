**English** · [Français](../fr/01-First-Launch-and-Interface.md) · [Español](../es/01-First-Launch-and-Interface.md) · [中文 (简体)](../zh/01-First-Launch-and-Interface.md)

# 01 · First Launch & Interface

This chapter covers your first launch of Klyntone, how to change the language, how to verify system tools, and how the main workspace is organized.

---

## Choosing Your Language

When you open Klyntone for the first time, a welcome dialog asks you to choose your interface language:
- **English**
- **Français**
- **Español**
- **中文 (简体)**

Your operating system's language is highlighted with a **System default** badge. Click **Continue** to enter the workspace.

> [!TIP]
> **Accidentally picked a language you don't understand?**
> Look for the **globe icon 🌐** between **View** and **Help** in the top menu bar! Click it and pick your language—the entire interface updates immediately. You can also change it under **Help → Settings… → Language**.

---

## Checking Dependencies

Klyntone uses system tools like **FFmpeg** (for importing/exporting audio and video) and **Rubber Band** (for time-stretching and pitch-shifting).

To verify everything is ready:
1. Open **Help → Check dependencies…** (or search *"Check dependencies"* in `Ctrl+K`).
2. Check that items show **OK**. If anything is marked **Missing**, the dialog explains what it is used for and how to install it.

---

## Workspace Overview

Klyntone keeps everything in one clean, dark-themed window:

![Klyntone workspace layout](../../screenshots/ui-redesign/main-after.png)
*Overview of the Klyntone interface: top menu and transport bar, central timeline, right-hand Inspector/Mixer/Plugins tabs, and bottom dock.*

1. **Top Menu Bar** — `File · Edit · Track · View · Language (🌐) · Help`
   - Also shows your audio engine status (`Audio active` / `Audio inactive`) and a quick **MIDI Keyboard** toggle.
2. **Transport & Control Bar** — Play/Pause (`Space`), Stop (`Esc`), Go to start (`Home`), **Record**, **Snap to grid**, Tempo (BPM), and the **Master** volume slider with level meter.
3. **Timeline (Center)** — Where your audio, video, instrument (MIDI), and bus tracks live.
4. **Video Monitor (Dockable)** — Shows synchronized video playback. Move it to the **Bottom**, **Top**, **Right**, **Left**, or **Hide** it from the **View** menu, and drag its border to resize it.
5. **Right Panel** — Three tabs for detailed control:
   - **Inspector**: Settings, gain/pan, inputs, and insert effects for the currently selected track or clip.
   - **Mixer**: Channel faders, bus routing, meters, and the **Master** strip.
   - **Plugins**: Browse, scan, and manage VST3/VST2/LV2 plugins and Master FX.
6. **Bottom Dock** — Houses the on-screen **Keyboard** tab and the dockable **Piano roll** for editing MIDI notes.

---

## The Command Palette (`Ctrl+K`)

Press **`Ctrl+K`** anywhere in Klyntone (even while typing in a text box) to open **Search commands**.

- Type a few letters of any command (e.g., `split`, `export`, `piano`, `video`).
- Use `↑` and `↓` to navigate, `Enter` to run, or `Esc` to close.
- Your **Most used** and **Recent** commands appear at the top for quick access.

---

## Saving, Autosave & Recovery

- **Save**: Press **`Ctrl+S`** (or **File → Save**). First-time saves ask where to store your `.klyntone` project file.
- **Save As**: Use **File → Save as…** to save a copy under a new name.
- **Open**: Press **`Ctrl+O`** (or **File → Open…**).
- **Autosave**: Klyntone automatically saves a backup every **30 seconds**. If the app ever closes unexpectedly, use **File → Recover autosave** to restore your work.

> [!NOTE]
> Klyntone projects (`.klyntone`) store references to your media files and keep edited audio versions and recordings in a `<project>.cache/` folder next to your project file.

---

[← Wiki Home](Home.md) · [Wiki Home](Home.md) · [Next: Audio & Video Timeline →](02-Audio-and-Video-Timeline.md) · [Back to README](../../../README.md)
