**English** · [Français](../fr/07-AI-Agent-and-MCP.md) · [Español](../es/07-AI-Agent-and-MCP.md) · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 07 · AI Agent & MCP

Klyntone includes **Klyntone AI**, an integrated production assistant inside the main workspace, alongside **`klyntone-mcp`**, a standard Model Context Protocol (MCP) server for external AI tools.

![Klyntone AI floating bubble and chat window](../../screenshots/ai-agent-floating-chat.png)

---

## Opening the Floating AI Chat

- Click the **circular AI sparkle bubble** in the bottom-right corner of the workspace, press **`Ctrl+Shift+I`**, or press **`Ctrl+K`** and search for **`AI Agent Panel`**.
- Drag the floating window by its header or edges to move and resize it, and click **`−`** to minimize it back into the corner bubble.
- Use **New Chat** to start a fresh conversation, **History** (clock icon) to switch between saved project conversations, or **Settings** to configure AI providers, API keys, and safety options.
- Multi-step tool activity collapses into a single compact line (click to expand), and system clipboard (`Ctrl+C`/`Ctrl+V` + Copy button) works across the prompt box and messages.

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
- **Per-Turn Undo**: Every tool edit in a response is grouped into a single undo step. Press **`Ctrl+Z`** or click **`Undo turn`** on the assistant card to revert the entire turn.
- **Per-Project Chat History**: Conversations are automatically saved per project in `~/.local/share/klyntone/agent_chats/` and restored when you reopen a song.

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
