# Klyntone — Technical Documentation

> Back to [README](../README.md) · [Documentation Wiki](wiki/en/Home.md)

This document describes Klyntone's architecture, workspace layout, audio/video/project internals, localization, plugin hosting (including the pinned `yabridge` Windows bridge), asset pipelines, packaging, and developer workflows.

---

## 1. Project Status & Planning Docs

Current implementation status: Phases **F0–F3 complete**; **F4–F7 partial**.

- [Project Plan](plan.md)
- [Status Report](status.md)
- [F0 Report](f0-report.md)
- [Platform Targets](platform-targets.md)
- [UI Redesign Plan](ui-redesign-plan.md)
- [Klyntone NOCTYRA Plan](klyntone-noctyra-plan.md)
- [Klyntone Percussion Plan](klyntone-percussion-plan.md)
- [Temporal Fracture Docs](temporal-fracture/README.md)
- [AI Agent Architecture Plan](ai-agent-plan.md)
- [AI Agent & MCP Guide](ai-agent-guide.md)
- [Screenshots](screenshots/)

---

## 2. Workspace Architecture

`Cargo.toml` defines a Rust 2024 workspace (`resolver = "3"`, version `0.1.3`) composed of 13 crates:

| Crate | Role |
| --- | --- |
| `klyntone-core` | Core domain types, project model, timeline/clips, grouped undo history, serialization |
| `klyntone-audio` | Audio engine, parallel per-level DSP graph (`ProjectProcessor`, `klyntone-dsp-*` worker pool), playback/recording (`cpal`, `alsa`, `hound`, `rtrb`, `arc-swap`), headless offline rendering (`offline`) |
| `klyntone-dsp` | Built-in DSP effects, FFT/analyzers (`rustfft`), sample processing, pure-Rust Hum-to-MIDI (`hum_to_midi`) |
| `klyntone-media` | Media decoding/encoding, video track & MP4 export (`ffmpeg-next`) |
| `klyntone-plugin` | Plugin discovery, hosting (`vst3-host`, `clack-host`/`clack-extensions`), yabridge management |
| `klyntone-plugin-lv2` | LV2 plugin hosting support |
| `klyntone-plugin-vst2` | VST2 plugin hosting support (`vst2-sys`) |
| `klyntone-ui` | `egui` / `eframe` (`wgpu`, `wayland`, `x11`) workspace UI, embedded AI workspace (`agent_panel`), streaming-safe Markdown renderer (`markdown`), themes, embedded fonts & icons |
| `klyntone-i18n` | Compile-time validated localization catalog and runtime lookup |
| `klyntone-agent-tools` | 43 JSON-Schema validated DAW tools, `ToolRegistry`, `ToolContext`, and audio analyzer (`analyze_audio` / `compare_audio_ab`) |
| `klyntone-mcp` | Standard MCP server (`klyntone-mcp`, JSON-RPC 2.0 over `stdio`) with `HeadlessExecutor`, `LiveIpcExecutor`, and local IPC transport |
| `klyntone-agent` | Async AI runtime (`tokio`), `DirectApiBackend` (OpenAI-compatible, Anthropic, Gemini, Ollama), `AcpBackend` (CLI/ACP), dual STT (`stt`: local `whisper-cli` & OpenAI-compatible API), strictly per-project chat persistence (`history_store`), OS keyring credentials |
| `klyntone-app` | Main binary entry point, CLI handling, Live Bridge IPC (`live_bridge`), agent controller (`agent_controller`), reusable `cpal` mic capture (`voice_capture`), application wiring |

### Bundled Plugins (`plugins/`)

Four first-party instruments live under `plugins/` (alongside shared crates `klyntone-plugin-common`, `klyntone-synth-core`, `sfizz-spike`, and `sfizz-sys`):

- **`plugins/klyntone-orchestra`** — VST3 sampler based on `sfizz` (requires `sfizz-lib` and `pugixml` on Linux; `build-plugins.ps1` downloads `libsfizz 1.2.3` on Windows).
- **`plugins/klyntone-noctyra`** — Klyntone NOCTYRA v0.5.0: 8-voice sample-free VST3 synthesizer inspired by the CS-80 character, with 50 original presets (including the cinematic pack and *Atomic Brass*), arpeggiator, 80s reverb, unison, 12/24 dB LPF, organic LFOs, and saturation/distortion/EQ chain.
- **`plugins/klyntone-fracture`** — Klyntone Fracture v0.2.1: 16-voice standalone cinematic synthesizer (100% DSP, sample-free) with 133 parameters, 11 presets, QA renders, sample-rate matrix, and CPU profile documented in [`plugins/klyntone-fracture/README.md`](../plugins/klyntone-fracture/README.md).
- **`plugins/klyntone-percussion`** — First-party percussion plugin (see [`docs/klyntone-percussion-plan.md`](klyntone-percussion-plan.md)).

NOCTYRA and Fracture have no external audio library dependencies.

---

## 3. Audio, Video & Project Format

### Signal Chain & DSP

- **Full project signal chain**: `clips -> inserts -> buses -> Master FX` with routing cycle detection, per-channel metering, Plugin Delay Compensation (PDC), parameter/gain/pan automation, and final Master gain and limiter.
- **Built-in effects**: 26 native effects organized across three priority tiers (**P0 / P1 / P2**) with virtual knobs, bypass, reset, live parameters, plus spectrum, peak/RMS/LUFS, and tuner analyzers.
- **Hum-to-MIDI DSP (`klyntone_dsp::hum_to_midi`)**: Pure-Rust monophonic analysis pipeline featuring DC offset removal, auto-normalization up to `+30 dB` (for signals above `-54 dBFS`) toward `0.85` peak, **YIN** pitch tracking (`65–1100 Hz`, ~46 ms window / 10 ms hop), 5-frame median filtering, circular-mean global pitch-drift compensation, hysteresis note segmentation, beat quantization, and **Krumhansl-Schmuckler** major/minor key estimation.
- **Vertical Bottom-Dock Mixer & Filtered Toasts (`klyntone_app::app`)**:
  - `BottomDockTab::Mixer` renders a vertical mixer inside a detached, clipped child UI with a pinned left Master strip (`124 px`) and horizontally scrollable vertical track strips (FX pills, routing, pan knob, fader, dual meters, M/S/R), while Inspector and Plugins remain in the right sidebar.
  - Bottom-left single-slot toast notifications (`show_toasts` / `should_show_toast`) replace rather than stack and filter out routine status-bar updates so only errors, warnings, and meaningful milestones surface.
- **Audio I/O & editing**:
  - Import: WAV, FLAC, MP3, OGG, M4A.
  - Export: WAV (headless offline export via `klyntone_audio::offline` uses the exact same rack, inserts, buses, VSTi, automation, PDC, and Master chain as real-time playback; supports full-project, `Bars`/`Beats`/`Seconds`/`Samples` ranges via `render_project_offline` / `render_project_to_wav`, and per-track stems via `render_project_stems`).
  - Recording: 1–2 inputs, software monitoring, 32-bit float WAV, manual latency compensation.
  - Sample editor: normalize, amplify, fades, reverse, invert, DC offset removal, EQ, compressor, gate, noise reduction, de-hum, de-click, EBU R128 loudness, time-stretch/pitch via Rubber Band, and cut/copy/paste/delete. Edits are written as a new version of the audio.
- **MIDI / VSTi**: Instrument tracks, MIDI clips, dockable or floating piano roll with persisted geometry, ALSA MIDI input, recording and quantization, real-time VST2/VST3 playback, and offline bounce/export.

### Video Pipeline

- Dedicated video track with timeline filmstrip and configurable embedded monitor.
- Asynchronous frame preview synchronized to the audio clock.
- MP4 export muxing the original video stream with the newly rendered project audio.

### Project Format & Cache

- Versioned JSON project format (`.klyntone`), storing media references, tracks, routing, and `master_effects`.
- **Undo & grouped transactions**: `klyntone_core::history::ProjectHistory` maintains snapshot-based undo/redo history and supports nested grouped transactions (`begin_transaction`, `commit_transaction`, `rollback_transaction`) so multi-tool AI agent turns revert in a single `Ctrl+Z`.
- **Autosave & recovery**: automatic project autosave every 30 seconds with crash recovery support.
- **Project cache**: `<project>.cache/` stores edited audio versions and recorded takes alongside the project file.

---

## 4. Localization Architecture (`klyntone-i18n`)

- **Supported languages**: 4 locales — English (`en`), French (`fr`), Spanish (`es`), and Simplified Chinese (`zh`).
- **Compile-time validation** (`crates/klyntone-i18n/build.rs`):
  - Loads root `locales/{en,fr,es,zh}.json` plus sorted domain subdirectories:
    - `crates/klyntone-i18n/locales/*.json`
    - `crates/klyntone-i18n/locales/ui/*.json`
    - `crates/klyntone-i18n/locales/modules/*.json`
    - `crates/klyntone-i18n/locales/app/*.json`
    - `crates/klyntone-i18n/locales/app_panels/*.json`
  - Enforces zero duplicate keys, exact key-set parity against `en`, non-empty translations, and matching format placeholders across all 4 locales.
- **CJK Font Fallback** (`crates/klyntone-ui/src/theme.rs`): embeds `assets/fonts/NotoSansSC-Regular.otf` as a static OpenType CFF font (verified at build/test time not to contain an `fvar` variable-font table) for Chinese glyph coverage.
- **Language Badges** (`assets/icons/lang/`): neutral language badge PNGs (`en.png`, `fr.png`, `es.png`, `zh.png`).

---

## 5. Plugin Hosting & Windows Bridge (yabridge)

### Scan Paths & Classification

- **Host formats**: VST2, VST3, and LV2 in real time on tracks, buses, and Master, with floating native editors (VST2/VST3) sharing the audio instance, persisted state/presets in sidecars, and a generic parameter panel fallback (also used for LV2). CLAP compiles and includes a probe (`clack-host` / `clack-extensions`).
- **Scanned paths**:
  - `~/.vst3`, `~/.vst`, `~/.clap`
  - `/usr/lib/vst`, `/usr/lib/vst3`, `/usr/lib/clap`, `/usr/lib/lv2`
  - yabridge folders: `~/.vst3/yabridge`, `~/.vst/yabridge`, `~/.clap/yabridge`
- **Scanner classification**: Klyntone Fracture is classified as an instrument by name without loading the plugin binary; this behavior is covered by [`crates/klyntone-plugin/tests/discovery.rs`](../crates/klyntone-plugin/tests/discovery.rs).

### Pinned `yabridge` Bridge

Klyntone ships a pinned **yabridge** build (commit `7529c2d`, which includes the updated window embedding and fixes editor mouse clicks on Wine 9.22+):

- **System package**: installs the bridge into `/usr/lib/klyntone/yabridge`.
- **User installation**: compiled once into `~/.local/share/klyntone/yabridge` via [`scripts/build-yabridge-bridge.sh`](../scripts/build-yabridge-bridge.sh):
  ```bash
  ./scripts/build-yabridge-bridge.sh
  ```
- **PATH precedence**: Klyntone prepends its bundled/user yabridge directory to `PATH` at startup so a distro-installed `yabridge` package (e.g. 5.1.1, broken on Wine 9.22+) does not override it.
- Windows VST folders can be added and synchronized directly from the integrated **Windows VST Bridge** panel; the bundled `yabridgectl` manages symlinks.

### Verified Windows & Open-Source Plugins

- **Windows plugins via yabridge**: SPAN VST3, Zebralette / Zebra2, ZRev, Zebrify, LABS, BBC Symphony Orchestra, SINE Player, and Serenity 2 Lite (sample players require their respective sample libraries).
- **MIDI / VSTi**: tested with ZynAddSubFX and ZynChorus (real-time playback and offline bounce/export).

---

## 6. AI Agent Ecosystem & Live Bridge IPC

Klyntone provides an end-to-end AI agent stack without coupling `egui` or the real-time audio thread to network I/O or async runtimes. See [AI Agent & MCP Guide](ai-agent-guide.md) for user-facing setup and the full 43-tool reference.

### Architecture

- **`klyntone-agent-tools`**: registers 43 tools in `ToolRegistry` with JSON Schemas covering project/transport/snapshots/undo, tracks/buses, MIDI clips/notes/`midi_transform`, audio clips, mixer/`klyntone-dsp` inserts/master chain, plugin discovery/params/presets, automation curves, offline rendering (`render_range`, `render_stems`, `export_master`), and objective audio analysis (`analyzer.rs`: ITU-R BS.1770-4 / EBU R128 loudness, 4x Kaiser-windowed FIR True Peak, 8192-point Welch FFT 6-band spectrum, stereo & `<150 Hz` low-end phase correlation, sanity diagnostics, and `compare_audio_ab`).
- **`klyntone-mcp`**: standalone binary exposing the `ToolRegistry` over MCP (JSON-RPC 2.0 on `stdio`) via `HeadlessExecutor` (`--project`, `--render-dir`) or `LiveIpcExecutor` (`--live`, `--socket`).
- **`klyntone-agent`**: owns a background multi-threaded `tokio` runtime (`AgentRuntime`) decoupled from `egui` via `mpsc` channels (`AgentEvent`). Implements `AgentBackend` across:
  - `DirectApiBackend`: OpenAI-compatible (OpenAI, OpenRouter, custom endpoints), Anthropic Messages, Google Gemini, and local Ollama (`http://127.0.0.1:11434`).
  - `AcpBackend`: spawns local ACP CLI agents (`agy acp`, `opencode acp`, `claude --acp`, `codex --acp`, `gemini --experimental-acp`) over JSON-RPC 2.0 `stdio` and automatically injects `klyntone-mcp --live`.
  - `stt`: dual Speech-to-Text engine (`SttBackendKind::LocalWhisper` invoking `whisper-cli` / `whisper-cpp` / `whisper` with in-app GGML downloads `tiny`/`base`/`small` stored in `~/.local/share/klyntone/stt/models/`, and `SttBackendKind::OpenAiCompatible` posting 16 kHz mono WAV multipart requests to `/audio/transcriptions` with OS keyring service `klyntone-stt`).
  - `history_store`: strictly per-project chat persistence under `$XDG_DATA_HOME/klyntone/agent_chats/`; unsaved projects (`project_path == None`) stay in memory only, opening a saved project never inherits an unsaved draft, and saving binds the active in-memory chat to that project (`bind_saved_project`).
  - `CredentialStore`: stores agent API keys in the OS keyring (service `klyntone-agent`) with env var fallbacks (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY` / `GOOGLE_API_KEY`, `OPENROUTER_API_KEY`, `KLYNTONE_AGENT_API_KEY_<PROVIDER>`); non-secret settings persist in `agent_config.json`.
- **Embedded AI Workspace (`klyntone-ui::agent_panel`, `klyntone-ui::markdown`, `klyntone-app::agent_controller`, `klyntone-app::voice_capture`)**:
  - Floating window by default (`Settings::agent_docked: false`) with a header **`Dock` / `Float`** toggle (`egui::Panel::right` when docked), using detached clipped child UIs so output never auto-resizes the window.
  - Left navigation rail (`Chat`, `History`, `Tools`, `Project`, `Settings`) + dedicated **`Tararear`** button (`CapturePurpose::HumToMidi`) that runs `hum_to_midi::analyze_hum` off-thread and dispatches `begin_background_turn` so the agent refines notes into a clean MIDI clip without cluttering the chat transcript.
  - Pure-Rust streaming-safe Markdown renderer (`klyntone_ui::markdown`) supporting headings, bold/italic/strikethrough, inline code, links, lists, blockquotes, horizontal rules, and fenced code blocks with a copy button.
  - Conversation-first bubbles with avatars, Quick Actions pill bar (`Aplicar EQ`, `Aplicar Compresión`, `Analizar Mezcla`, `Más ▾`), collapsible **Cambios aplicados** card with mini EQ curve preview (`20`–`10k` Hz) + turn undo, and inline **Preview mix** playback bar.
  - Reusable `cpal` voice capture (`VoiceCaptureHandle`) with selectable input devices and atomic smoothed RMS metering mapped to `-55..0 dBFS` in the composer footer.

### Live Bridge IPC (`klyntone-app::live_bridge`)

- Starts automatically with `klyntone` (or on an explicit path via `--live-socket <PATH>`), writing session discovery metadata (`endpoint`, UUID v4 `token`, `pid`) to `~/.cache/klyntone/live-session.json` on Linux (overridable via `KLYNTONE_LIVE_SESSION`; token overridable via `KLYNTONE_LIVE_TOKEN`).
- Transport uses a `0o600` Unix domain socket on Unix or a `127.0.0.1:<port>` loopback TCP socket on Windows, carrying newline-delimited authenticated JSON envelopes (`IpcRequestEnvelope`).
- Queued commands are drained on the main UI thread in `KlyntoneApp::ui()`, keeping the real-time audio engine lock-free (`rtrb` / `arc-swap`), wrapping agent turns in `ProjectHistory` transactions, injecting `SelectionContext`, and attaching monitoring safety warnings when gain exceeds `+12.0 dB` or jumps unsafely without an active master limiter.

---

## 7. Icons & Fonts Pipelines

### UI Icons

- Monochrome SVG masters live in `assets/icons/src/24/` (1.5 px stroke) and `assets/icons/src/16/` (redrawn at 1.25 px stroke).
- Exported via Inkscape to `assets/icons/png/{16,20,24,32}/`:
  ```bash
  ./packaging/generate-ui-icons.sh
  ```
- Style rules, quality gates, and size tables are documented in [`assets/icons/src/README.md`](../assets/icons/src/README.md) and [`docs/ui-redesign-plan.md`](ui-redesign-plan.md) §11.
- The UI embeds the PNGs in the binary and tints them according to the active theme; Inkscape is not required at runtime.

### Brand Logo & App Icons

- **Brand logo exception**: [`assets/icons/png/logo.png`](../assets/icons/png/logo.png) (alongside [`assets/icons/logo.svg`](../assets/icons/logo.svg)) is preserved as-is and is **not** regenerated by `generate-ui-icons.sh`.
- **Application icons** (Linux, Windows, macOS, and favicon) are generated from [`assets/branding/klyntone-icon.svg`](../assets/branding/klyntone-icon.svg):
  ```bash
  ./packaging/generate-icons.sh
  ```
  See [`packaging/icons/README.md`](../packaging/icons/README.md) for output sizes and files.

### Static Fonts

Because `egui` does not apply variable-font weight axes reliably, Klyntone embeds static font instances (Inter 4.1 weights 400/500/600, JetBrains Mono 2.304 weights 400/500, and Noto Sans SC Sans2.004 weight 400) generated via [`packaging/generate-fonts.sh`](../packaging/generate-fonts.sh) (supports `--download` for reproducible SHA-256-verified official static releases). All font families are distributed under SIL Open Font License 1.1 (`assets/fonts/*-OFL.txt`).

---

## 8. Build Dependencies & Packaging

### Linux (Arch / Manjaro / CachyOS)

Install system dependencies:

```bash
sudo pacman -S --needed base-devel rust ffmpeg pkgconf clang \
  alsa-lib libx11 libxkbcommon wayland vulkan-icd-loader rubberband \
  sfizz-lib pugixml
```

Build and run from source:

```bash
cargo build --release --locked
cargo run -p klyntone-app --release
```

Packaging & installation options:

- **Arch package (`PKGBUILD`)**: builds the app and Klyntone Orchestra, Klyntone NOCTYRA, and Klyntone Fracture VST3 bundles into `/usr/lib/vst3/`:
  ```bash
  makepkg -si
  ```
- **User-local install (no sudo)** — installs the app to `~/.local/bin` and the three VST3 plugins to `~/.vst3`:
  ```bash
  ./scripts/install-user.sh
  ```
- **AppDir / AppImage**:
  ```bash
  ./packaging/build-appimage.sh
  ```
  Creates `packaging/Klyntone.AppDir` (and `.AppImage` when `appimagetool` is available), bundling the VST3 plugins in `usr/lib/klyntone/plugins/` plus `install-vst3.sh` to copy them to `~/.vst3`.

### Windows (x64)

Prerequisites:
- Windows 10 22H2 / Windows 11 x64
- Stable Rust (`rustup`) with MSVC target:
  ```powershell
  rustup target add x86_64-pc-windows-msvc
  ```
- Visual Studio Build Tools 2022 (**Desktop development with C++** workload: `link.exe` and Windows SDK)
- [vcpkg](https://github.com/microsoft/vcpkg) with FFmpeg:
  ```powershell
  vcpkg install ffmpeg:x64-windows
  ```
- PowerShell 7 (`pwsh`) or Windows PowerShell 5.1
- *(Optional, for `.msi` packaging)*: .NET 8 SDK and WiX v4 (`dotnet tool install --global wix --version 4.*`)

Build & run in PowerShell:

```powershell
$vcpkgPrefix = "C:\vcpkg\installed\x64-windows"
$env:FFMPEG_DIR = $vcpkgPrefix
$env:PKG_CONFIG_PATH = "$vcpkgPrefix\lib\pkgconfig"
$env:PATH = "$vcpkgPrefix\bin;$vcpkgPrefix\tools\pkgconf;$env:PATH"

cargo build --release --locked --target x86_64-pc-windows-msvc
cargo run -p klyntone-app --release --target x86_64-pc-windows-msvc
```

Windows packaging scripts (outputs in `packaging/windows/out/`):

```powershell
# Build VST3 bundles only (downloads libsfizz 1.2.3 automatically)
pwsh -NoProfile -File packaging/windows/build-plugins.ps1

# Full build: app + FFmpeg DLLs + ffmpeg.exe/rubberband.exe + VST3 plugins + WiX MSI + portable zip
pwsh -NoProfile -File packaging/windows/build-installer.ps1
```

See [`packaging/windows/README.md`](../packaging/windows/README.md) for full parameters and verification steps.

---

## 9. CLI Usage & Automated Tests

### CLI Flags

```bash
# Open a project
klyntone my-project.klyntone

# Open and start playback immediately
klyntone --play my-project.klyntone

# Override the Live Bridge IPC socket path
klyntone --live-socket /tmp/klyntone-live.sock

# Headless audio/video export
klyntone --project my-project.klyntone --export-audio output.wav
klyntone --project my-project.klyntone --export-video output.mp4

# Standalone MCP server (Headless & Live modes)
klyntone-mcp --project my-project.klyntone --render-dir /tmp/renders
klyntone-mcp --live
```

### Verification Commands

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

---

## 10. License

Klyntone is licensed under **GPL-3.0-or-later**. See [`LICENSE`](../LICENSE) and [`THIRD_PARTY_LICENSES.md`](../THIRD_PARTY_LICENSES.md).
