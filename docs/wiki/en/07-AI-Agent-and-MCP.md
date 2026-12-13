**English** · [Français](../fr/07-AI-Agent-and-MCP.md) · [Español](../es/07-AI-Agent-and-MCP.md) · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 07 · AI Agent & MCP

Klyntone includes **Klyntone AI**, an integrated production assistant inside the main workspace, alongside **`klyntone-mcp`**, a standard Model Context Protocol (MCP) server for external AI tools.

---

## Opening the Embedded AI Panel

- Click the **`AI`** button on the right side of the top control bar, press **`Ctrl+Shift+I`**, or press **`Ctrl+K`** and search for **`AI Agent Panel`**.
- Drag the panel's left border to resize it.
- Use **New Chat** to start a fresh conversation, or **Settings** to configure AI providers, API keys, and safety options.

---

## Choosing a Provider

Klyntone supports three types of AI backends:

1. **Cloud Direct APIs** — **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, or any custom OpenAI-compatible **Base URL**.
   - Enter your API key under **Settings → API Key (OS Keyring)**. Keys are stored in your operating system's secure keyring (or read from `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`) and are **never** saved inside `.klyntone` project files.
2. **Local Models via Ollama** — Select **Ollama (local)** (`http://127.0.0.1:11434`), click the refresh button next to **Model** to load your installed models, and chat without an API key or internet connection.
3. **Local ACP Agents** — **Claude Code (ACP)** (`claude --acp`), **Codex CLI (ACP)** (`codex --acp`), and **Gemini / Antigravity (ACP)** (`gemini --experimental-acp`). Klyntone automatically connects them to your open session using `klyntone-mcp --live`, reusing your existing CLI login without API keys.

---

## Musical Roles, Context & Safety

- **Musical Role Presets**: Switch between **General**, **Compose**, **Sound Design / FX**, **Mix**, and **Master** to tailor the assistant's workflow and audio targets.
- **Automatic Context Chips**: Your active tempo/time signature, track count, selected track, selected clip, and selected Piano Roll notes are attached automatically to each prompt.
- **Per-Turn Undo**: Every tool edit in a response is grouped into a single undo step. Press **`Ctrl+Z`** or click **`Undo turn`** on the assistant card to revert the entire turn.
- **Approval Mode**: Choose **Auto** for uninterrupted editing, or **Confirm destructive** in **Settings** to approve/deny deleting tracks or clips, overwriting files/projects, replacing the master chain, or loading external plugins.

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

For full MCP JSON configuration examples and the complete 43-tool reference, see the **[AI Agent & MCP Guide](../../ai-agent-guide.md)**.

---

[← Export & Shortcuts](06-Export-and-Shortcuts.md) · [Wiki Home](Home.md) · [Back to README](../../../README.md)
