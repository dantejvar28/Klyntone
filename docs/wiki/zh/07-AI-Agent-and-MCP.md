[English](../en/07-AI-Agent-and-MCP.md) · [Français](../fr/07-AI-Agent-and-MCP.md) · [Español](../es/07-AI-Agent-and-MCP.md) · **中文 (简体)**

# 7. AI 助手与 MCP

Klyntone 在主工作区中内置了 **Klyntone AI** 制作助手，并提供独立的标准模型上下文协议（MCP）服务器 **`klyntone-mcp`**，方便外部 AI 客户端接入。

![Klyntone AI 悬浮气泡与聊天窗口](../../screenshots/ai-agent-floating-chat.png)

---

## 打开悬浮 AI 聊天窗口

- 点击工作区右下角的**圆形 AI 图标气泡**、按 **`Ctrl+Shift+I`**，或按 **`Ctrl+K`** 搜索 **`AI Agent Panel`**。
- 聊天界面以可拖动、可调整大小的**悬浮窗**打开；点击标题栏的 **`−`** 可将其最小化回右下角气泡。
- 点击 **新对话** 开启新对话，点击 **历史**（时钟图标）切换或删除当前项目的历史对话，点击 **设置** 配置 AI 提供方、API 密钥与安全选项。
- 后台多步工具调用会自动折叠为单行摘要（点击可展开详情），并在输入框与消息区支持系统剪贴板（`Ctrl+C`/`Ctrl+V` 与复制按钮）。

---

## 选择提供商

Klyntone 支持三类 AI 后端：

1. **云端直连 API** — **OpenAI**、**Anthropic**、**Google Gemini**、**OpenRouter** 或任意兼容 OpenAI 的自定义 **Base URL**。
   - 在 **Settings → API Key (OS Keyring)** 中保存密钥。密钥存放在操作系统安全密钥链中（或通过 `OPENAI_API_KEY`、`ANTHROPIC_API_KEY`、`GEMINI_API_KEY`、`OPENROUTER_API_KEY` 环境变量读取），**绝不会**写入 `.klyntone` 工程文件。
2. **Ollama 本地模型** — 选择 **Ollama (local)**（`http://127.0.0.1:11434`），点击 **Model** 旁的刷新按钮即可加载本地模型，无需 API 密钥或联网。
3. **本地 ACP 命令行代理** — **Antigravity (ACP)**（`agy acp`）、**OpenCode (ACP)**（`opencode acp`）、**Claude Code (ACP)**（`claude --acp`）、**Codex CLI (ACP)**（`codex --acp`）与 **Gemini CLI (ACP)**（`gemini --experimental-acp`）。界面会显示对应品牌图标、CLI 检测状态、**登录**按钮以及独立的**推理强度**选择器，并自动注入 `klyntone-mcp --live`。

![Klyntone AI 支持的提供方与后端](../../screenshots/ai-agent-providers.png)

---

## 音乐角色、上下文与安全机制

- **音乐角色预设**：可在 **General**、**Compose**、**Sound Design / FX**、**Mix** 与 **Master** 之间切换，自动调整系统提示词与制作目标。
- **自动上下文标签**：每次发送消息时，当前工程速度/拍号、音轨数量、选中音轨、选中片段及钢琴卷帘选中音符都会自动附带。
- **按轮次单步撤销**：助手单轮对话中的所有工具修改都会合并为一笔撤销事务。按 **`Ctrl+Z`** 或点击助手卡片上的 **`Undo turn`** 即可整轮回退。
- **审批模式**：默认为 **Auto** 自动执行；也可在 **设置** 中切换为 **Confirm destructive**，在删除音轨/片段、覆盖工程/文件、替换主控链或加载外部插件前弹出确认。
- **按项目保存对话历史**：对话会自动按项目保存在 `~/.local/share/klyntone/agent_chats/`，重新打开工程时自动恢复。

---

## 从外部客户端使用 `klyntone-mcp`

外部 MCP 客户端（如 **T3 Code** 或 **Claude Desktop**）可通过 `stdio` 控制 Klyntone：

- **Live 模式**（通过 `~/.cache/klyntone/live-session.json` 实时控制正在运行的 Klyntone 窗口）：
  ```bash
  klyntone-mcp --live
  ```
- **Headless 无头模式**（不打开界面，直接编辑并渲染 `.klyntone` 文件）：
  ```bash
  klyntone-mcp --project my-project.klyntone --render-dir /tmp/renders
  ```

![Klyntone AI 与 MCP 架构图](../../screenshots/ai-agent-mcp-architecture.png)

完整的 MCP JSON 配置示例与全部 43 个工具参考请参阅 **[AI 助手与 MCP 指南（英文）](../../ai-agent-guide.md)**。

---

[← 上一页：导出成品与快捷键速查](06-Export-and-Shortcuts.md) · [维基首页](Home.md) · [返回中文自述文件](../../i18n/README.zh.md)
