**English** · [Français](../fr/04-Mixer-Effects-and-Plugins.md) · [Español](../es/04-Mixer-Effects-and-Plugins.md) · [中文 (简体)](../zh/04-Mixer-Effects-and-Plugins.md)

# 04 · Mixer, Effects & Plugins

Once your tracks are on the timeline, use the **Mixer** tab in the bottom dock alongside the **Inspector** and **Plugins** tabs in the right sidebar to shape your sound.

---

## Using the Mixer

Open the **Mixer** tab in the **bottom dock** (alongside **Video**, **Piano Roll**, and **Keyboard**) for a console-style mixing view:
- **Pinned Master strip**: Anchored on the left with a stereo vertical meter, Master fader, and **Master FX** pills for effects applied to the entire mix.
- **Horizontally scrollable vertical channel strips**: Each track and bus gets a vertical strip featuring a **4 px track color bar**, track header, **FX / instrument pills**, output **routing selector** (route multiple tracks into a **Bus track** for shared volume and effects), **rotary pan knob + automation `A`**, **vertical fader + dual slim meters**, **dB readout + `A`**, and **`M` / `S` / `R`** chips (Mute, Solo, Record Arm).

![Klyntone Mixer with channel strips and Master bus](../../screenshots/mixer.png)
*The bottom-dock Mixer showing the pinned left Master strip and horizontally scrollable channel strips with faders, pan knobs, FX pills, routing, and meters.*

---

## Automation

Automation lets volume, pan, or effect knobs change over time during playback:
- In the **Mixer**, click **Automate gain** or **Automate pan** to create an automation lane on that track.
- In any effect editor, click **Create automation** (or the **A** button on a parameter) to automate that parameter.
- Click and drag points in the automation lane on the timeline to shape fades, swells, or filter sweeps.

---

## Built-in Klyntone Effects

Klyntone includes **26 built-in effects** ready to use out of the box—no downloads required:
- **Dynamics**: Compressors, gates, limiters
- **EQ & Analysis**: Parametric EQ, Spectrum analyzer, Peak/RMS/LUFS meters, Tuner
- **Space & Modulation**: Reverbs, delays, chorus/modulation
- **Distortion & Utility**: Saturation, gain, stereo utilities

To add an effect:
1. Select a track and click **+ Add effect** under **Inserts** in the **Inspector** (or **+ Add effect to master** in the **Mixer**).
2. Pick an effect from **Klyntone Effects**.
3. Adjust the virtual knobs in real time, toggle **Bypass**, **Reset**, or save and load your own **Presets**.

![Built-in Klyntone effects parameter knobs](../../screenshots/fx-knobs.png)
*Real-time rotary knob controls, bypass toggle, and preset management for built-in effects.*

---

## External Plugins (VST3, VST2, LV2)

Klyntone hosts external **VST3**, **VST2**, and **LV2** plugins on tracks, buses, and the Master strip:
- **Scan & Browse**: Open the **Plugins** tab to see all detected plugins.
- **Native Editors**: Click **Editor** / **Open native editor** to open a plugin's own graphical window. If a plugin doesn't have a native UI (common with some LV2 plugins), Klyntone automatically provides a clean parameter knob panel.
- **Reorder & Bypass**: Drag or reorder inserts in the chain, bypass individual plugins, or save user presets.
- **Apply to Clip**: In the **Plugins** tab, you can also click **Apply to selected clip** to render an effect directly into a new version of an audio clip.

---

## Open-Source Plugin Catalog

Looking for free, high-quality synths, effects, or orchestral libraries?
- Press `Ctrl+K` and search **Recommended plugins…** (or click **Plugin catalog…** in the **Plugins** tab).
- Browse categories like **Instruments**, **Effects**, **Drums**, **Orchestra**, and **LV2** (including Surge XT, Dragonfly Reverb, LSP Plugins, sfizz, and free orchestral libraries like VSCO and Sonatina).

![Open-Source Recommended Plugins Catalog](../../screenshots/catalog.png)
*The built-in Plugin Catalog for discovering free open-source instruments, effects, and orchestral libraries.*

---

## Windows VST Plugins on Linux (yabridge)

If you are on Linux and want to run Windows VST2/VST3 plugins:
1. Press `Ctrl+K` and open **Windows VST bridge…**.
2. Click **Install yabridge + Wine** (or install them via your distribution's package manager).
3. Add your Windows plugin folders (**Add plugin folder…**) or run a `.exe`/`.msi` installer directly with **Choose installer (.exe/.msi)…**.
4. If text in a Windows installer or plugin window looks broken or missing, click **Install fonts (corefonts)** in the **Windows Fonts** section.
5. Click **Sync bridges** and **Scan plugins**—your Windows plugins will appear alongside native plugins!

![Windows VST Bridge setup dialog on Linux](../../screenshots/windows-bridge.png)
*The Windows VST Bridge manager for configuring yabridge, Wine, plugin folders, and corefonts on Linux.*

---

[← Recording & MIDI](03-Recording-and-MIDI.md) · [Wiki Home](Home.md) · [Next: Sample Editor →](05-Sample-Editor.md) · [Back to README](../../../README.md)
