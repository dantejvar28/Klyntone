[English](../en/07-AI-Agent-and-MCP.md) · [Français](../fr/07-AI-Agent-and-MCP.md) · [Español](../es/07-AI-Agent-and-MCP.md) · **中文 (简体)**

# 7. AI 助手与 MCP

Klyntone 在主工作区中内置了 **Klyntone AI** 制作助手，并提供独立的标准模型上下文协议（MCP）服务器 **`klyntone-mcp`**，方便外部 AI 客户端接入。

![Klyntone AI 悬浮气泡与聊天窗口](../../screenshots/ai-agent-floating-chat.png)

---

## 打开悬浮 AI 聊天窗口

- 点击工作区右下角的**圆形 AI 图标气泡**、按 **`Ctrl+Shift+I`**，或按 **`Ctrl+K`** 搜索 **`AI Agent Panel`**。
- **默认悬浮且支持停靠**：聊天界面默认以**悬浮窗**打开，标题栏提供 **`Dock` / `Float`** 切换按钮，可随时停靠到右侧面板或保持悬浮。窗口大小完全由用户拖动控制，助手流式输出**绝不会**自动改变窗口尺寸；点击 **`−`** 可将其最小化回右下角气泡。
- **左侧导航栏**：可在 **`Chat`**、**`History`**、**`Tools`**、**`Project`** 与 **`Settings`** 之间切换，并设有带歌唱人物图标的专用 **哼唱转 MIDI（`Tararear`）** 按钮。
- **流式 Markdown 渲染**：助手回复在流式生成过程中即可干净地渲染标题、粗体/斜体、行内代码、链接、列表、引用块以及可一键复制的代码块；输入框与消息区均支持系统剪贴板（`Ctrl+C`/`Ctrl+V` 与复制按钮）。
- **快捷操作与富媒体轮次卡片**：
  - 输入框上方提供快捷操作按钮（**`Apply EQ`**、**`Apply Compression`**、**`Analyze Mix`**、**`More ▾`**），一键触发常见制作任务。
  - 工具修改会汇总到可折叠的 **Applied Changes** 卡片中，内置迷你 **EQ 频率曲线（`20`–`10k` Hz）** 与 **`Undo Turn`** 按钮，可整轮回退改动。
  - 卡片内嵌 **`Preview mix`** 走带试听条，无需离开聊天即可试听混音变化。

---

## 语音输入（双模语音转文字）与哼唱转 MIDI

![语音输入与哼唱转 MIDI 流程](../../screenshots/ai-agent-voice-hum-to-midi.png)

### 双模语音转文字（Speech-to-Text）

可在输入框通过麦克风按钮直接语音输入，并在 **Settings → Voice / Speech-to-Text** 中配置：

- **麦克风选择与实时响度表**：选择录音设备并通过实时感知 dB VU 表查看输入电平。
- **本地 Whisper（`whisper-cli` / `whisper.cpp`）**：完全离线运行，支持下载 GGML 模型（**`tiny`**、**`base`**、**`small`**）。
- **自定义 OpenAI 兼容 API**：支持 **OpenAI**、**Groq** 或本地 **faster-whisper / Speaches** 服务，可配置 **Base URL**、**Model**、可选 **API Key** 与 **Language**。

### 哼唱转 MIDI（Hum-to-MIDI / `Tararear`）

直接把脑海中的哼唱旋律转换成规整的 MIDI 片段：

1. 点击左侧导航栏中**歌唱人物图标（`Tararear`）**按钮并对着麦克风哼唱旋律。
2. Klyntone 使用纯 Rust 编写的 **YIN 音高追踪**（针对低音量麦克风自动归一化、支持全局音高漂移补偿，并结合 **Krumhansl-Schmuckler** 调性识别）分析音频。
3. 识别结果会在后台静默发送给 AI 助手，由助手修正走音或零碎音符，生成音乐上连贯准确的 MIDI 片段。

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
- **按轮次单步撤销**：助手单轮对话中的所有工具修改都会合并为一笔撤销事务。按 **`Ctrl+Z`** 或点击助手卡片上的 **`Undo Turn`** 即可整轮回退。
- **审批模式**：默认为 **Auto** 自动执行；也可在 **设置** 中切换为 **Confirm destructive**，在删除音轨/片段、覆盖工程/文件、替换主控链或加载外部插件前弹出确认。
- **严格按项目隔离对话历史**：已保存的工程会在 `~/.local/share/klyntone/agent_chats/` 中独立保存各自对话，并在重新打开工程时自动恢复；未保存的工程仅在内存中保留临时对话，绝不会共享全局聊天或串入其他打开的工程，保存未保存工程时会将其当前内存对话绑定到该工程。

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
