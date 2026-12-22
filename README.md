<div align="center">

<img src="packaging/icons/hicolor/128x128/apps/klyntone.png" alt="Klyntone Logo" width="128" />

# Klyntone

**A modern, non-destructive multitrack audio & video timeline editor with VST3, VST2, and LV2 plugin support.**

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Platform: Linux · Windows](https://img.shields.io/badge/Platform-Linux%20%C2%B7%20Windows-lightgrey.svg)](#installation)
[![Languages: EN · FR · ES · 中文](https://img.shields.io/badge/Languages-EN%20%C2%B7%20FR%20%C2%B7%20ES%20%C2%B7%20%E4%B8%AD%E6%96%87-informational.svg)](#why-klyntone)
[![Built with Rust & egui](https://img.shields.io/badge/Built%20with-Rust%20%26%20egui-orange.svg)](docs/TECHNICAL.md)

**English** · [Français](docs/i18n/README.fr.md) · [Español](docs/i18n/README.es.md) · [中文 (简体)](docs/i18n/README.zh.md)

[⬇️ Releases](https://github.com/dantejvar28/Klyntone/releases) · [📖 User Wiki](docs/wiki/en/Home.md) · [🤖 AI Agent & MCP](docs/ai-agent-guide.md) · [⚙️ Technical Docs (EN)](docs/TECHNICAL.md)

</div>

---

> [!NOTE]
> **Release `v0.1.4`** — Introduces the **redesigned Klyntone AI Workspace** (floating by default with `Dock`/`Float` toggle, left nav rail, streaming-safe Markdown, Quick Actions, collapsible EQ/changes card, inline mix preview, and strictly per-project chat persistence), **Dual Speech-to-Text (STT)** (local offline `whisper-cli` or OpenAI-compatible APIs), **Hum-to-MIDI (`Tararear`)** with pure-Rust YIN pitch tracking and silent AI musical refinement, the **vertical bottom-dock Mixer** (pinned left Master strip, horizontal-scrolling vertical track strips), and **bottom-left single-slot relevant-only toast notifications**! Prebuilt binaries for **Windows (MSI & portable ZIP)**, **Linux (AppImage)**, and **Arch Linux (`.pkg.tar.zst`)** are available on **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases/tag/v0.1.4)**. If you run into any issues or have feedback, feel free to open an [issue](https://github.com/dantejvar28/Klyntone/issues).

Klyntone is designed for editing audio alongside video in a fast, native desktop workspace: import a video, preview it in sync with your multitrack timeline, sculpt your mix with built-in or external plugins, and export standalone audio or the original video with your new mix.

## Screenshots

<div align="center">

| Main Timeline & Mixer | Sample Editor |
| :---: | :---: |
| <img src="docs/screenshots/ui-redesign/main-after.png" alt="Klyntone Main Workspace" width="100%" /> | <img src="docs/screenshots/ui-redesign/sample-editor-after.png" alt="Klyntone Sample Editor" width="100%" /> |

</div>

## Why Klyntone?

| | |
| :--- | :--- |
| 🎬 **Audio & Video Together** | Synced embedded video monitor with an async preview pipeline, filmstrip timeline track, and direct MP4 export with your mixed audio. |
| 🎚️ **Non-Destructive Multitrack Timeline, Vertical Mixer & Sample Editor** | Zoomable multitrack timeline with snap, fades, bus routing, automation, and undo/redo; a vertical bottom-dock Mixer with a pinned Master strip and horizontally scrollable track strips (while Inspector & Plugins stay in the right sidebar); plus a non-destructive Sample Editor with Rubber Band time-stretch/pitch, EBU R128 loudness, noise reduction, de-hum, and de-click. |
| 🎛️ **Built-in Effects & Instruments** | 26 native effects (EQ, dynamics, analyzers, tuner) plus three bundled VST3 instruments: **Klyntone Orchestra** (sfizz sampler), **Klyntone NOCTYRA** (8-voice analog-inspired synth), and **Klyntone Fracture** (16-voice cinematic synth). |
| 🔌 **Open Plugin Support** | Real-time VST2, VST3, and LV2 hosting with floating native editors, per-track/bus/Master inserts, plugin delay compensation (PDC), and an integrated Windows VST bridge via **yabridge** on Linux. |
| 🎹 **MIDI & Piano Roll** | Dockable or floating Piano Roll with persisted window geometry, hardware MIDI input, computer-keyboard playing, recording, and quantization. |
| 🤖 **Klyntone AI Workspace, Voice STT, Hum-to-MIDI & MCP** | Floating-or-dockable AI workspace (`Ctrl+Shift+I`) with 43 DAW tools, streaming-safe Markdown, Quick Actions, offline/cloud Speech-to-Text, **Tararear** (Hum-to-MIDI with YIN pitch tracking & AI refinement), audio analysis ("Agent Ears"), and a standalone `klyntone-mcp` server. |
| 🌍 **Multilingual Interface** | Full UI and documentation available in **English**, **Français**, **Español**, and **中文 (简体)**. |

---

## Installation

### Prebuilt Releases (Recommended)

Download ready-to-use installers and packages from **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases)**:

- **Windows (x64)**: `.msi` installer or portable `.zip`
- **Linux (x86_64)**: `.AppImage`
- **Arch Linux / CachyOS**: `.pkg.tar.zst` package

### Linux (Local Packaging)

- **Arch / Manjaro / CachyOS (`PKGBUILD`)** — builds and installs Klyntone along with the Klyntone Orchestra, NOCTYRA, and Fracture VST3 plugins:
  ```bash
  makepkg -si
  ```
- **User Install (no `sudo`)** — installs the application to `~/.local/bin` and the three bundled VST3 plugins to `~/.vst3`:
  ```bash
  ./scripts/install-user.sh
  ```
- **AppImage / AppDir** — generates `packaging/Klyntone.AppDir` (and a `.AppImage` if `appimagetool` is installed):
  ```bash
  ./packaging/build-appimage.sh
  ```

### Windows (x64)

Build the complete Windows bundle (app, FFmpeg DLLs, `ffmpeg.exe` / `rubberband.exe`, bundled VST3 plugins, WiX v4 `.msi` installer, and portable `.zip` in `packaging/windows/out/`):

```powershell
pwsh -NoProfile -File packaging/windows/build-installer.ps1
```

See [packaging/windows/README.md](packaging/windows/README.md) for packaging parameters and verification details.

---

## Building from Source

### Linux (Arch / CachyOS)

1. Install system dependencies:
   ```bash
   sudo pacman -S --needed base-devel rust ffmpeg pkgconf clang \
     alsa-lib libx11 libxkbcommon wayland vulkan-icd-loader rubberband \
     sfizz-lib pugixml
   ```
2. Build and run:
   ```bash
   cargo build --release --locked
   cargo run -p klyntone-app --release
   ```

### Windows (PowerShell)

1. **Prerequisites**:
   - Windows 10 22H2 or Windows 11 (x64)
   - Stable Rust (`rustup`) with the MSVC target:
     ```powershell
     rustup target add x86_64-pc-windows-msvc
     ```
   - Visual Studio Build Tools 2022 with the **Desktop development with C++** workload (`link.exe` and Windows SDK)
   - [vcpkg](https://github.com/microsoft/vcpkg) with FFmpeg for `x64-windows`:
     ```powershell
     vcpkg install ffmpeg:x64-windows
     ```
   - PowerShell 7 (`pwsh`) or Windows PowerShell 5.1 *(optional for MSI packaging: .NET 8 SDK and WiX v4 via `dotnet tool install --global wix --version 4.*`)*

2. **Configure FFmpeg environment variables, build, and run** (adjust `C:\vcpkg` if installed elsewhere):
   ```powershell
   $vcpkgPrefix = "C:\vcpkg\installed\x64-windows"
   $env:FFMPEG_DIR = $vcpkgPrefix
   $env:PKG_CONFIG_PATH = "$vcpkgPrefix\lib\pkgconfig"
   $env:PATH = "$vcpkgPrefix\bin;$vcpkgPrefix\tools\pkgconf;$env:PATH"

   cargo build --release --locked --target x86_64-pc-windows-msvc
   cargo run -p klyntone-app --release --target x86_64-pc-windows-msvc
   ```

---

## AI Agent & MCP

Klyntone includes an embedded **Klyntone AI** assistant and a standalone **MCP server (`klyntone-mcp`)** powered by 43 structured DAW tools (MIDI composition, native DSP & VST/LV2 control, automation, offline rendering, and BS.1770-4 / FFT audio analysis):

- **Embedded AI Workspace**: Click the bottom-right AI bubble or press **`Ctrl+Shift+I`** to open the floating workspace (with a **`Dock`/`Float`** toggle for right-side docking, left navigation rail for `Chat`, `History`, `Tools`, `Project`, `Settings`, streaming-safe Markdown, Quick Actions, collapsible change/EQ preview cards with one-click turn undo, inline **Preview mix** playback, and strictly per-project chat persistence). Supports **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, local **Ollama**, and local **ACP** CLIs (**Antigravity**, **OpenCode**, **Claude Code**, **Codex CLI**, **Gemini CLI**) with musical role presets (*General*, *Compose*, *Sound Design / FX*, *Mix*, *Master*) and OS keyring credential storage.
- **Voice Dictation (STT) & Hum-to-MIDI (`Tararear`)**: Dictate prompts using selectable `cpal` microphone capture with a live dBFS VU meter via either **local offline `whisper-cli` (`whisper.cpp`)** (with in-app `tiny`/`base`/`small` GGML model downloads) or any **OpenAI-compatible STT API** (OpenAI, Groq, faster-whisper, Speaches, etc.). Click **Tararear** in the left rail to hum a melody—Klyntone runs pure-Rust **YIN** pitch tracking and key estimation, then sends the analysis silently in the background so the AI refines pitch/rhythm/harmony and writes a clean MIDI clip.
- **External MCP (`klyntone-mcp`)**: Connect **T3 Code**, **Claude Desktop**, or any MCP client over `stdio` in **Live** mode (`klyntone-mcp --live`) to control an open Klyntone window in real time, or **Headless** mode (`klyntone-mcp --project ...`) for automated editing and rendering.

See **[docs/ai-agent-guide.md](docs/ai-agent-guide.md)** for setup instructions, MCP configuration examples, and the complete tool reference.

---

## User Wiki

> **Looking for step-by-step usage guides?**
> Visit the **[Klyntone User Wiki](docs/wiki/en/Home.md)** to learn how to create projects, edit audio and video tracks, use the Sample Editor, route buses, set up MIDI & VST plugins, and export your final mix.

---

## Technical Documentation

Developer and maintainer documentation is available in English at **[docs/TECHNICAL.md](docs/TECHNICAL.md)**, covering workspace architecture, plugin scanning internals, pinned yabridge integration, icon and font pipelines, CLI flags, and test/lint commands.

---

## License

Klyntone is free software licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for details.
