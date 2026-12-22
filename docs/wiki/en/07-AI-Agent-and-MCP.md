**English** · [Français](../fr/07-AI-Agent-and-MCP.md) · [Español](../es/07-AI-Agent-and-MCP.md) · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 07 · AI Agent & MCP

Klyntone includes **Klyntone AI**, an integrated production assistant inside the main workspace, alongside **`klyntone-mcp`**, a standard Model Context Protocol (MCP) server for external AI tools.

![Klyntone AI floating bubble and chat window](../../screenshots/ai-agent-floating-chat.png)

---

## Opening the Floating AI Chat

- Click the **circular AI sparkle bubble** in the bottom-right corner of the workspace, press **`Ctrl+Shift+I`**, or press **`Ctrl+K`** and search for **`AI Agent Panel`**.
- **Floating by Default & Dockable**: The workspace opens as a floating window by default with a **`Dock` / `Float`** toggle in the header so you can pin it into the right workspace panel or keep it floating. Drag its header or edges to move and resize it freely—your window size stays user-controlled and agent output never auto-resizes it. Click **`−`** to minimize back into the corner bubble.
- **Left Navigation Rail**: Switch cleanly between **`Chat`**, **`History`**, **`Tools`**, **`Project`**, and **`Settings`**, plus a dedicated **Hum-to-MIDI (`Tararear`)** button with a singing-person icon.
- **Markdown Rendering & Streaming**: Assistant replies render headings, bold/italic text, inline code, clickable links, lists, blockquotes, and copyable code blocks cleanly while streaming. System clipboard (`Ctrl+C`/`Ctrl+V` + Copy button) works across the prompt box and messages.
- **Quick Actions & Rich Turn Artifacts**:
  - Use quick action pills above the composer (**`Apply EQ`**, **`Apply Compression`**, **`Analyze Mix`**, **`More ▾`**) to launch common production tasks in one click.
  - Multi-step tool activity collapses into a compact **Applied Changes** summary card—expand it to inspect parameter edits, view an inline mini **EQ frequency curve (`20`–`10k` Hz)**, or click **`Undo Turn`** to revert the entire response.
  - An inline **`Preview mix`** transport playback bar lets you audition changes immediately from inside the chat.

---

## Voice Input (Dual Speech-to-Text) & Hum-to-MIDI

![Voice Input & Hum-to-MIDI Pipeline](../../screenshots/ai-agent-voice-hum-to-midi.png)

### Dual Speech-to-Text (STT)

Dictate prompts hands-free from the composer microphone button, configured under **Settings → Voice / Speech-to-Text**:

- **Microphone & Live Meter**: Pick your input device and monitor levels on a live perceptual dB VU meter.
- **Local Whisper (`whisper-cli` / `whisper.cpp`)**: Runs completely offline using downloadable GGML models (**`tiny`**, **`base`**, **`small`**) with automatic `PATH` detection or an optional binary path override.
- **Custom OpenAI-Compatible API**: Point Klyntone to **OpenAI**, **Groq**, or a local **faster-whisper / Speaches** server using **Base URL**, **Model**, optional **API Key**, and **Language**.

### Hum-to-MIDI (`Tararear`)

Turn a hummed vocal idea directly into an arranged MIDI clip:

1. Click the **singing-person (`Tararear`)** button in the left navigation rail and hum your melody into your microphone.
2. Klyntone runs pure-Rust **YIN pitch tracking** (automatically normalized for quiet microphones, with global pitch-drift compensation and **Krumhansl-Schmuckler** key detection) to extract raw pitch and timing.
3. The detected contour is sent silently in the background to **Klyntone AI**, which cleans up out-of-tune or fragmented notes and writes a musically coherent MIDI clip onto your timeline.

---

## Choosing a Provider

Klyntone supports three types of AI backends:

1. **Cloud Direct APIs** — **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, or any custom OpenAI-compatible **Base URL**.
   - Enter your API key under **Settings → API Key (OS Keyring)**. Keys are stored in your operating system's secure keyring (or read from `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`) and are **never** saved inside `.klyntone` project files.
2. **Local Models via Ollama** — Select **Ollama (local)** (`http://127.0.0.1:11434`), click the refresh button next to **Model** to load your installed models, and chat without an API key or internet connection.
3. **Local ACP Agents** — **Antigravity (ACP)** (`agy acp`), **OpenCode (ACP)** (`opencode acp`), **Claude Code (ACP)** (`claude --acp`), **Codex CLI (ACP)** (`codex --acp`), and **Gemini CLI (ACP)** (`gemini --experimental-acp`). Klyntone shows a CLI detection badge, a **Sign in** button when authentication is needed, a separate **Effort** selector when supported, and automatically connects them using `klyntone-mcp --live`.

![Supported AI providers and backends in Klyntone AI](../../screenshots/ai-agent-providers.png)

---

## Musical Roles, Context & Safety

- **Musical Role Presets**: Switch between **General**, **Compose**, **Sound Design / FX**, **Mix**, and **Master** to tailor the assistant's workflow and audio targets.
- **Automatic Context Chips**: Your active tempo/time signature, track count, selected track, selected clip, and selected Piano Roll notes are attached automatically to each prompt.
- **Per-Turn Undo**: Every tool edit in a response is grouped into a single undo step. Press **`Ctrl+Z`** or click **`Undo Turn`** on the assistant card to revert the entire turn.
- **Strictly Per-Project Chat History**: Saved projects store their own isolated conversations in `~/.local/share/klyntone/agent_chats/` and restore them when reopened. Unsaved projects keep their chat strictly ephemeral in memory—they never share a global chat or leak into newly opened projects, and saving an unsaved project binds its in-memory chat to that project.

---

## Using `klyntone-mcp` from External Clients

External MCP clients (such as **T3 Code** or **Claude Desktop**) can control Klyntone over `stdio`:

- **Live Mode** (controls the open Klyntone window via `~/.cache/klyntone/live-session.json`):
  ```bash
  klyntone-mcp --live
  ```
- **Headless Mode** (edits and renders a `.klyntone` file without opening the UI):
  ```bash
  klyntone-mcp --project my-project.klyntone --render-dir /tmp/renders
  ```

![Klyntone AI and MCP architecture](../../screenshots/ai-agent-mcp-architecture.png)

For full MCP JSON configuration examples and the complete 43-tool reference, see the **[AI Agent & MCP Guide](../../ai-agent-guide.md)**.

---

[← Export & Shortcuts](06-Export-and-Shortcuts.md) · [Wiki Home](Home.md) · [Back to README](../../../README.md)
