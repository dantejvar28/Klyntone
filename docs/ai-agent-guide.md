# Klyntone AI Agent & MCP Guide

> Back to [README](../README.md) · [Technical Documentation](TECHNICAL.md) · [User Wiki](wiki/en/Home.md)

Klyntone includes a complete AI production ecosystem that allows AI agents to **compose, design sound/FX, mix, and master** directly inside your project. You can interact with the agent in two ways:

1. **Embedded AI Chat Panel (`Klyntone AI`)** inside the Klyntone desktop app — supports direct API providers (OpenAI, Anthropic, Google Gemini, OpenRouter, Ollama) and local ACP CLI agents (Antigravity, OpenCode, Claude Code, Codex CLI, Gemini CLI).
2. **Standalone MCP Server (`klyntone-mcp`)** — exposes the same 43 DAW tools over JSON-RPC 2.0 `stdio` to external MCP clients such as **T3 Code**, **Claude Desktop**, or custom agent harnesses in either **Live** mode (controlling a running Klyntone window) or **Headless** mode (CLI/batch processing on `.klyntone` files).

![Klyntone AI and MCP architecture](screenshots/ai-agent-mcp-architecture.png)

---

## 1. Embedded AI Chat Panel

### Opening & Navigating the Floating AI Bubble

![Klyntone AI floating bubble and chat window](screenshots/ai-agent-floating-chat.png)

- Click the circular **AI sparkle bubble** in the bottom-right corner of the workspace, press **`Ctrl+Shift+I`**, or open the Command Palette (**`Ctrl+K`**) and search for **`AI Agent Panel`**.
- The chat opens as a **movable, resizable floating window** over the DAW; click **`−`** in its header (or press **`Ctrl+Shift+I`**) to minimize it back to the floating bubble (with live connection, busy pulse, and auth/approval attention badges).
- **Header controls**:
  - **Connection dot**: indicates whether the agent is connected to the live DAW session (`Live`) or running in offline fallback.
  - **New Chat**: saves the active conversation and starts a fresh session.
  - **History (clock icon)**: opens the **Project Chat History** view to switch between, resume, or delete saved conversations for the current project.
  - **Settings**: switches to the inline provider, model, approval mode, and OS keyring credential view.
  - **Provider & Role dropdowns**: pick your AI backend (each with its vector brand logo: `Antigravity (ACP)`, `OpenCode (ACP)`, `Claude Code (ACP)`, `Codex CLI (ACP)`, `Gemini CLI (ACP)`, `OpenAI`, `Anthropic`, `Google Gemini`, `OpenRouter`, `Ollama (local)`) and your musical role preset.
  - **Model & Effort selectors**: pick a base model (and its reasoning **Effort** such as `Low`, `Medium`, `High`, or `Max` in the separate effort dropdown when supported), type a custom model ID, or click the refresh icon to query the provider for available models.
- **Clipboard & Compact Activity**:
  - Full system clipboard copy/paste (`Ctrl+C`, `Ctrl+V`, `Ctrl+X`) works in the prompt box and selectable chat messages, plus a quick **Copy** icon on assistant replies.
  - Multi-step background tool calls collapse into a single compact line (both while running and once completed) — click it to expand individual steps or JSON details.
- **Per-Project Chat Persistence**:
  - Conversations are automatically saved per project under `$XDG_DATA_HOME/klyntone/agent_chats/` (or `~/.local/share/klyntone/agent_chats/`) without bloating `.klyntone` project files, and are restored automatically when reopening a project.

### Automatic Context Chips

Whenever you send a message, Klyntone automatically attaches live project and UI selection context shown as chips above the chat input:

- **Tempo & Time Signature** (e.g., `120 BPM · 4/4`)
- **Track count** (e.g., `4 tracks`)
- **Selected track** (`Track: <name>`)
- **Selected clip** (`Audio: <name>` or `MIDI: <name>`)
- **Selected Piano Roll notes** (`<N> notes`) plus active audio sample selection / playhead position in the prompt summary.

### Musical Role Presets

The role selector injects a specialized system prompt tuned for the task:

| Preset | Focus & Recommended Tools |
| :--- | :--- |
| **General** | Balanced production assistant; inspects project state with `project_get_summary` and verifies changes with `render_range` and `analyze_audio`. |
| **Compose** | Songwriting and arrangement: creates instrument tracks (`track_create`), loads Klyntone native instruments (`klyntone-orchestra`, `klyntone-noctyra`, `klyntone-fracture`, `klyntone-percussion`), writes clips/notes (`midi_clip_create`, `midi_notes_set`), and humanizes/quantizes (`midi_transform`). |
| **Sound Design / FX** | Synthesis and effects sculpting: discovers and loads plugins (`catalog_list_plugins`, `plugin_load`), adjusts parameters (`plugin_params_list`, `plugin_params_set`), inserts native DSP (`dsp_insert_add`, `dsp_insert_update`), writes automation (`automation_set_curve`), and auditions short renders. |
| **Mix** | Balancing, routing, and clarity: adjusts channel gain/pan/bus routing (`mixer_set_channel`), shapes tone/dynamics with built-in DSP, renders 4–8 bar loops (`render_range`) or individual tracks (`render_stems`), and checks masking/phase with `analyze_audio` and `compare_audio_ab`. |
| **Master** | Loudness, headroom, and final delivery: inspects and updates the master bus (`master_chain_get`, `master_chain_set`), targets safe True Peak headroom (`< -1.0 dBTP`), checks BS.1770-4 LUFS/LRA/spectrum/stereo correlation, and exports with `export_master`. |

### Providers & Credentials

![Supported AI providers and backends in Klyntone AI](screenshots/ai-agent-providers.png)

#### Direct API Providers

Built-in presets include:

| Provider | Protocol | Default Base URL | Environment Variable Fallback |
| :--- | :--- | :--- | :--- |
| **OpenAI** | OpenAI-compatible | `https://api.openai.com/v1` | `OPENAI_API_KEY` |
| **Anthropic** | Anthropic Messages | `https://api.anthropic.com` | `ANTHROPIC_API_KEY` |
| **Google Gemini** | Gemini API | `https://generativelanguage.googleapis.com` | `GEMINI_API_KEY` (or `GOOGLE_API_KEY`) |
| **OpenRouter** | OpenAI-compatible | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` |
| **Ollama (local)** | Ollama | `http://127.0.0.1:11434` | *(None required)* |

- Any custom OpenAI-compatible endpoint (such as LM Studio, vLLM, or self-hosted gateways) can be configured by editing **Base URL** and **Default Model** in **Settings** and saving.
- For custom providers, Klyntone also checks `KLYNTONE_AGENT_API_KEY_<PROVIDER_ID>` (uppercased, non-alphanumeric characters replaced with `_`).

> [!IMPORTANT]
> **API keys are never stored in `.klyntone` project files or `agent_config.json`.** Keys saved in **Settings** are stored securely in your operating system's keyring (Secret Service on Linux, Credential Manager on Windows, Keychain on macOS) under the service `klyntone-agent`. Non-secret preferences (providers, default models, approval mode, and active preset) are saved in your OS config directory as `agent_config.json` (for example `~/.config/klyntone/agent_config.json` on Linux).

#### Local Ollama Setup

1. Start Ollama locally (default port `11434`) and pull a tool-capable model (e.g., `ollama pull qwen2.5:14b` or `ollama pull llama3.2`).
2. Select **`Ollama (local)`** in the provider dropdown. No API key is needed.
3. Click the refresh icon next to the **Model** field to load your locally installed Ollama models.

#### Local ACP Providers (Antigravity, OpenCode, Claude Code, Codex CLI, Gemini CLI)

Klyntone supports the **Agent Client Protocol (ACP)** over JSON-RPC 2.0 `stdio`, allowing you to reuse existing local CLI subscriptions without managing API keys (and includes a **Sign in** button + CLI detection badge for interactive login):

| Preset | Default Command | Default Arguments | Login Command |
| :--- | :--- | :--- | :--- |
| **Antigravity (ACP)** | `agy` | `acp` | `agy login` |
| **OpenCode (ACP)** | `opencode` | `acp` | `opencode auth login` |
| **Claude Code (ACP)** | `claude` | `--acp` | `claude login` |
| **Codex CLI (ACP)** | `codex` | `--acp` | `codex login` |
| **Gemini CLI (ACP)** | `gemini` | `--experimental-acp` | `gemini` |

When an ACP provider starts a session while Klyntone is running, Klyntone automatically injects **`klyntone-mcp --live`** (pointed at the active Live Bridge socket/endpoint and session token) into the child agent's MCP server configuration. Klyntone resolves ACP binaries on `PATH` as well as common user directories (`~/.local/bin`, `~/.opencode/bin`, `~/.cargo/bin`).

### Safety, Approval Modes & Per-Turn Undo

- **Grouped Undo per Turn**: Every tool mutation made during an agent turn is wrapped in a single `ProjectHistory` transaction. Press **`Ctrl+Z`** or click **`Undo turn`** directly on the assistant's response card to revert the entire turn in one step.
- **Approval Modes** (configured in **Settings**):
  - **Auto** *(default)*: executes tools automatically inside a grouped undo transaction.
  - **Confirm destructive**: pauses and renders an **Approval required** banner (with **Inspect parameters**, **Approve**, and **Deny**) before executing potentially destructive operations:
    - Deleting tracks, MIDI clips, plugin slots, or DSP inserts (`track_delete`, `midi_clip_delete`, `plugin_remove`, `dsp_insert_remove`)
    - Creating, opening, saving, or restoring whole projects (`project_create`, `project_open`, `project_save`, `project_snapshot_restore`)
    - Exporting masters or replacing the entire master chain (`export_master`, `master_chain_set`)
    - Loading external (non-native) plugins (`plugin_load` when not a `klyntone-*` / `builtin` plugin)
- **Monitoring Safety Warnings**: The Live Bridge evaluates gain changes on tracks and the master bus. Setting gain above **`+12.0 dB`** or increasing gain in a single step by **`+12.0 dB`** (or **`+6.0 dB`** when crossing above **`+6.0 dB`**) without an active limiter on the master bus attaches a monitoring safety warning to the tool output.

---

## 2. External MCP Server (`klyntone-mcp`)

The `klyntone-mcp` binary speaks standard **MCP (JSON-RPC 2.0 over `stdio`)** and exposes the same 43 tools for external clients.

### CLI Options & Environment Variables

```text
klyntone-mcp [OPTIONS]

OPTIONS:
    --project <PATH>       Load an existing .klyntone project file at startup (Headless mode)
    --render-dir <DIR>     Directory used for render_range / render_stems WAV outputs
    --live                 Connect to a running klyntone-app IPC session
    --socket <PATH>        Override IPC socket/pipe/session path for --live mode
    -h, --help             Print help message
    -V, --version          Print version information
```

- `--project` cannot be combined with `--live`.
- **Live Session Discovery**: When `klyntone` runs, its Live Bridge writes a session discovery file (`live-session.json`) in Klyntone's cache directory (e.g. `~/.cache/klyntone/live-session.json` on Linux) containing `endpoint`, a random UUID v4 `token`, and `pid`.
  - On Unix, the Live Bridge listens on a private Unix domain socket (`0o600` permissions).
  - On Windows, the Live Bridge binds an ephemeral loopback TCP socket (`127.0.0.1:<port>`) and records it in `live-session.json`.
  - Override the discovery file path with **`KLYNTONE_LIVE_SESSION`**, or pass a token directly with **`KLYNTONE_LIVE_TOKEN`**.
  - You can also launch Klyntone with a custom IPC socket path via `klyntone --live-socket <PATH>`.

### Example Client Configurations

#### Live Mode (Control a Running Klyntone Session)

Start Klyntone normally (`klyntone`), then configure your MCP client (`claude_desktop_config.json`, T3 Code MCP settings, or `~/.config/...`):

```json
{
  "mcpServers": {
    "klyntone-live": {
      "command": "klyntone-mcp",
      "args": ["--live"]
    }
  }
}
```

If you launched Klyntone with `--live-socket /tmp/klyntone.sock`, pass `"--socket", "/tmp/klyntone.sock"` in `args`.

#### Headless Mode (Batch / Offline Editing & Rendering)

Run without opening the GUI—ideal for automated composition, batch stem rendering, or CI audio QA:

```json
{
  "mcpServers": {
    "klyntone-headless": {
      "command": "klyntone-mcp",
      "args": [
        "--project", "/path/to/my-song.klyntone",
        "--render-dir", "/tmp/klyntone-renders"
      ]
    }
  }
}
```

Omit `--project` to start from a fresh `Untitled` 48 kHz project (and use `project_create`, `project_open`, and `project_save` during the session).

---

## 3. Complete Tool Reference (43 Tools)

### Project, Transport, Snapshots & Undo (8)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `project_get_summary` | No | Returns tempo, time signature, sample rate, tracks, buses, master FX, history state, and active UI selection. |
| `project_create` | Yes | Creates a new empty project, replacing the current session project. |
| `project_open` | Yes | Opens an existing `.klyntone` project file from disk. |
| `project_save` | Yes | Saves the current project to disk in `.klyntone` JSON format. |
| `project_set_transport` | Yes | Updates tempo (BPM), time signature, and/or session loop range. |
| `project_snapshot_create` | Yes | Saves an in-memory restore snapshot before major edits. |
| `project_snapshot_restore` | Yes | Restores a previously saved in-memory snapshot (recorded in undo history). |
| `agent_undo_last_turn` | Yes | Undoes the last committed edit or grouped agent turn in `ProjectHistory`. |

### Tracks & Buses (3)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `track_create` | Yes | Creates a new `audio`, `instrument`, `video`, or `bus` track. |
| `track_update` | Yes | Updates track name, gain, pan, mute, solo, armed state, color, or bus output routing. |
| `track_delete` | Yes | Deletes a track or bus by ID (reroutes child tracks back to `master`). |

### MIDI Clips, Notes & Transform (9)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `midi_clip_create` | Yes | Creates a MIDI clip on an instrument track, optionally populated with notes. |
| `midi_clip_move` | Yes | Moves a MIDI clip to a new timeline position (beats, bars, or samples). |
| `midi_clip_resize` | Yes | Resizes or trims a MIDI clip by duration or explicit start/end bounds. |
| `midi_clip_delete` | Yes | Deletes a MIDI clip from a track. |
| `midi_notes_get` | No | Reads all MIDI notes (`pitch`, `start_beat`, `duration_beats`, `velocity`) in a clip. |
| `midi_notes_set` | Yes | Replaces all MIDI notes in a clip with a new batch. |
| `midi_notes_add` | Yes | Appends a batch of MIDI notes to an existing clip. |
| `midi_notes_remove` | Yes | Removes MIDI notes by explicit `note_ids` or pitch/beat range filter. |
| `midi_transform` | Yes | Quantizes (strength & swing), humanizes (timing & velocity), transposes, and/or snaps notes to a musical scale. |

### Audio Clips (2)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `audio_clip_import` | Yes | Imports a WAV/FLAC/OGG/MP3 asset and places a clip on an audio track. |
| `audio_clip_edit` | Yes | Moves, trims/offsets, adjusts gain, sets fades, renames, or splits an audio clip. |

### Mixer, Native DSP & Master Chain (6)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `mixer_set_channel` | Yes | Sets `gain_db`, `pan`, `muted`, `solo`, and `output` bus routing for a track or `master`. |
| `dsp_insert_add` | Yes | Adds a built-in `klyntone-dsp` insert effect to a track or `master`. |
| `dsp_insert_update` | Yes | Updates parameters, bypass state, or slot index of a built-in DSP insert. |
| `dsp_insert_remove` | Yes | Removes an effect insert slot from a track or `master`. |
| `master_chain_get` | No | Inspects the master bus gain and ordered master FX chain with parameter metadata. |
| `master_chain_set` | Yes | Sets master bus gain and/or replaces the master FX chain atomically. |

### Plugins & Presets (8)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `catalog_list_plugins` | No | Scans/lists VST2, VST3, CLAP, LV2, Klyntone native instruments, and optionally built-in DSP effects. |
| `plugin_load` | Yes | Inserts a native or external plugin (by `plugin_id`, name, or `path`) into an instrument or effect slot. |
| `plugin_remove` | Yes | Removes a plugin slot from a track or `master`. |
| `plugin_bypass` | Yes | Sets or toggles bypass on a plugin slot. |
| `plugin_params_list` | No | Lists parameters of a plugin slot with query filtering and pagination (headless timeout safety). |
| `plugin_params_set` | Yes | Updates one or more parameters by ID or name and persists plugin state for offline rendering. |
| `plugin_presets_list` | No | Lists Klyntone saved presets, `.vstpreset` files, and VST3 factory programs. |
| `plugin_preset_load` | Yes | Loads a preset by `preset_path`, `preset_name`, or VST3 `program_index`. |

### Automation (2)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `automation_get_curve` | No | Reads automation lane points and metadata for track gain, track pan, or a plugin/DSP parameter. |
| `automation_set_curve` | Yes | Writes or updates automation points (in beats) for track gain, pan, or a plugin/DSP parameter. |

### Offline Rendering & Export (3)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `render_range` | No | Renders the full project or a specific range (`bars`, `beats`, `seconds`, `samples`) offline to WAV in `render_dir`. |
| `render_stems` | No | Renders selected (or all audio/instrument) tracks individually to separate WAV files in `render_dir`. |
| `export_master` | Yes | Exports the full project mix to a WAV file (`pcm16`, `pcm24`, or `float32`). |

### Audio Analysis — "Agent Ears" (2)

| Tool | Mutating | Description |
| :--- | :---: | :--- |
| `analyze_audio` | No | Analyzes a WAV file or inline-rendered project range: **ITU-R BS.1770-4 / EBU R128** loudness (integrated/short-term/momentary LUFS, LRA), **4x Kaiser FIR True Peak** (dBTP), sample peak/RMS/crest factor, **6-band Welch FFT spectrum** (Sub 20–60 Hz, Bass 60–250 Hz, Low-Mid 250–500 Hz, Mid 500–2000 Hz, High-Mid 2–6 kHz, Presence/Air 6–20 kHz) + dominant resonant peaks, **stereo/low-end (<150 Hz) phase correlation & L/R balance**, and diagnostic warnings (clipping, DC offset, silence). |
| `compare_audio_ab` | No | Compares two WAV files (`path_a` vs `path_b`) and returns full reports plus exact `B - A` deltas for LUFS, True Peak, crest factor, spectral bands, and stereo correlation. |

---

## 4. Recommended Workflows by Role

### Composition & Arrangement (`Compose`)
1. Inspect existing tracks, tempo, and time signature with `project_get_summary` (or adjust via `project_set_transport`).
2. Create instrument tracks with `track_create` and load bundled instruments (`klyntone-orchestra`, `klyntone-noctyra`, `klyntone-fracture`, `klyntone-percussion`) or external VSTi/LV2 via `catalog_list_plugins` + `plugin_load`.
3. Create MIDI clips (`midi_clip_create`) and populate chord progressions, basslines, drums, or melodies in batches (`midi_notes_set` / `midi_notes_add`).
4. Refine feel with `midi_transform` (quantize with swing, scale-snap, and humanize timing/velocity).
5. Render a short loop (`render_range` over 4–8 bars) and inspect levels with `analyze_audio`.

### Sound Design & FX (`Sound Design / FX`)
1. Snapshot the project (`project_snapshot_create`) before experimental sound design.
2. Load a synth or effect (`plugin_load`) or native DSP module (`dsp_insert_add`).
3. Browse presets (`plugin_presets_list` / `plugin_preset_load`) or inspect/tweak parameters (`plugin_params_list` / `plugin_params_set`).
4. Add motion over time using `automation_set_curve` (e.g., filter cutoff sweeps, send swells, or pan movement).
5. Audition via `render_range` and verify spectral balance and resonant peaks with `analyze_audio`.

### Mixing (`Mix`)
1. Create bus tracks (`track_create` with `kind: "bus"`) and route grouped tracks (`mixer_set_channel` with `output`).
2. Render a 4–8 bar dense section (`render_range`) and stems (`render_stems`) to inspect individual track spectra and identify frequency masking.
3. Apply subtractive/tonal EQ and dynamics (`dsp_insert_add` / `dsp_insert_update` or external plugins), and balance gain/pan (`mixer_set_channel`).
4. Re-render the same passage and run `compare_audio_ab` against the pre-mix render to confirm improved headroom, spectral clarity, and low-end mono compatibility (`low_end_correlation` near `+1.0`).

### Mastering (`Master`)
1. Inspect the current master bus (`master_chain_get`) and render a pre-master reference (`render_range`).
2. Build or update the master chain (`master_chain_set` or `dsp_insert_add` on `"master"`)—for example, gentle bus EQ, glue compression, and a peak limiter.
3. Validate loudness, dynamics, and inter-sample peaks with `analyze_audio`: keep **True Peak safely below `-1.0 dBTP`**, avoid clipping warnings, and check integrated LUFS / LRA against your target delivery spec.
4. Run `compare_audio_ab` between the pre-master and mastered renders to verify you gained loudness without crushing transients or skewing tonal balance, then deliver with `export_master`.
