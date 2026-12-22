<div align="center">

<img src="../../packaging/icons/hicolor/128x128/apps/klyntone.png" alt="Klyntone Logo" width="128" />

# Klyntone

**现代化的非破坏性多轨音频与视频时间轴编辑器，支持 VST3、VST2 和 LV2 插件。**

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](../../LICENSE)
[![Platform: Linux · Windows](https://img.shields.io/badge/Platform-Linux%20%C2%B7%20Windows-lightgrey.svg)](#安装)
[![Languages: EN · FR · ES · 中文](https://img.shields.io/badge/Languages-EN%20%C2%B7%20FR%20%C2%B7%20ES%20%C2%B7%20%E4%B8%AD%E6%96%87-informational.svg)](#为什么选择-klyntone)
[![Built with Rust & egui](https://img.shields.io/badge/Built%20with-Rust%20%26%20egui-orange.svg)](../../docs/TECHNICAL.md)

[English](../../README.md) · [Français](README.fr.md) · [Español](README.es.md) · **中文 (简体)**

[⬇️ 下载发布版 (Releases)](https://github.com/dantejvar28/Klyntone/releases) · [📖 用户百科 (Wiki)](../../docs/wiki/zh/Home.md) · [🤖 AI 助手与 MCP (EN)](../../docs/ai-agent-guide.md) · [⚙️ 技术文档 (EN)](../../docs/TECHNICAL.md)

</div>

---

> [!NOTE]
> **版本发布（`v0.1.4`）** — 带来**全新设计的 Klyntone AI 工作区**（默认浮动窗口并支持 `Dock`/`Float` 右侧停靠切换、左侧导航栏、流式安全 Markdown 渲染、快捷操作胶囊、可折叠变更与 EQ 曲线预览卡、内嵌混音试听条以及严格按工程隔离的对话持久化）、**双模式语音转文字（STT）**（本地离线 `whisper-cli` 或 OpenAI 兼容接口）、基于纯 Rust YIN 音高追踪与后台 AI 音乐润色的 **Hum-to-MIDI（`Tararear` 哼唱转 MIDI）**、**底部停靠栏垂直混音台**（左侧固定 Master 通道与可横向滚动的垂直轨道条），以及**左下角单槽位精准通知弹窗**！**Windows（MSI 安装包与便携 ZIP）**、**Linux（AppImage）** 及 **Arch Linux（`.pkg.tar.zst`）** 预编译包均可在 **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases/tag/v0.1.4)** 下载。如有任何问题或建议，欢迎提交 [Issue](https://github.com/dantejvar28/Klyntone/issues)。

Klyntone 专为在原生桌面工作区中协同编辑视频与音频而设计：导入视频后，在多轨时间轴中同步预览画面，使用内置或第三方插件精细混音，并直接导出纯音频或带有全新混音的原视频。

## 界面预览

<div align="center">

| 主时间轴与混音器 | 采样编辑器 |
| :---: | :---: |
| <img src="../../docs/screenshots/ui-redesign/main-after.png" alt="Klyntone 主工作区" width="100%" /> | <img src="../../docs/screenshots/ui-redesign/sample-editor-after.png" alt="Klyntone 采样编辑器" width="100%" /> |

</div>

## 为什么选择 Klyntone？

| | |
| :--- | :--- |
| 🎬 **音视频协同工作流** | 内置与音频时钟同步的视频监视器、异步画面预览、胶片缩略图轨道，支持直接导出包含新混音的 MP4 视频。 |
| 🎚️ **非破坏性多轨时间轴、垂直混音台与采样编辑器** | 支持缩放、吸附、淡入淡出、总线路由、自动化与撤销/重做；底部停靠栏垂直混音台配备左侧固定 Master 条与可横向滚动的音轨条（检查器与插件面板保留在右侧边栏）；内置非破坏性采样编辑器，集成 Rubber Band 变速/变调、EBU R128 响度标准化、降噪、去交流声与去咔嗒声。 |
| 🎛️ **内置效果器与音源插件** | 内置 26 款原生效果器（均衡、动态、频谱分析、调音器），并附带三款 VST3 乐器：**Klyntone Orchestra**（sfizz 采样器）、**Klyntone NOCTYRA**（8 复音模拟风格合成器）与 **Klyntone Fracture**（16 复音电影感合成器）。 |
| 🔌 **开放的插件生态** | 实时宿主支持 VST2、VST3 与 LV2，提供独立浮动原生界面、轨道/总线/总输出插槽、插件延迟补偿（PDC），并在 Linux 下内置基于 **yabridge** 的 Windows VST 桥接管理。 |
| 🎹 **MIDI 与钢琴卷帘** | 支持停靠或浮动且记忆窗口位置的钢琴卷帘、硬件 MIDI 输入、电脑键盘演奏、实时录制与量化。 |
| 🤖 **Klyntone AI 工作区、语音 STT、哼唱转 MIDI 与 MCP** | 默认浮动、支持右侧停靠的 AI 工作区（`Ctrl+Shift+I`），提供 43 个 DAW 工具、流式 Markdown、快捷操作、离线/云端语音转文字、**Tararear**（YIN 音高追踪 + AI 润色哼唱转 MIDI）、音频分析（“Agent Ears”）及独立 `klyntone-mcp` 服务器。 |
| 🌍 **多语言界面** | 界面与文档完整支持 **English**、**Français**、**Español** 与 **中文 (简体)**。 |

---

## 安装

### 预编译发布版（推荐）

前往 **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases)** 下载开箱即用的安装包与发行包：

- **Windows (x64)**：`.msi` 安装程序或 `.zip` 便携版
- **Linux (x86_64)**：`.AppImage`
- **Arch Linux / CachyOS**：`.pkg.tar.zst` 软件包

### Linux（本地打包）

- **Arch / Manjaro / CachyOS (`PKGBUILD`)** — 编译并安装 Klyntone 以及 Klyntone Orchestra、NOCTYRA 和 Fracture VST3 插件：
  ```bash
  makepkg -si
  ```
- **用户级安装（无需 `sudo`）** — 将应用程序安装到 `~/.local/bin`，并将三款内置 VST3 插件安装到 `~/.vst3`：
  ```bash
  ./scripts/install-user.sh
  ```
- **AppImage / AppDir** — 生成 `packaging/Klyntone.AppDir`（若已安装 `appimagetool`，则同时生成 `.AppImage`）：
  ```bash
  ./packaging/build-appimage.sh
  ```

### Windows (x64)

构建完整的 Windows 发行包（包含主程序、FFmpeg DLL、`ffmpeg.exe` / `rubberband.exe`、内置 VST3 插件、WiX v4 `.msi` 安装包以及便携版 `.zip`，输出至 `packaging/windows/out/`）：

```powershell
pwsh -NoProfile -File packaging/windows/build-installer.ps1
```

有关打包参数与验证详情，请参阅 [packaging/windows/README.md](../../packaging/windows/README.md)。

---

## 从源码构建

### Linux (Arch / CachyOS)

1. 安装系统依赖：
   ```bash
   sudo pacman -S --needed base-devel rust ffmpeg pkgconf clang \
     alsa-lib libx11 libxkbcommon wayland vulkan-icd-loader rubberband \
     sfizz-lib pugixml
   ```
2. 编译并运行：
   ```bash
   cargo build --release --locked
   cargo run -p klyntone-app --release
   ```

### Windows (PowerShell)

1. **前置准备**：
   - Windows 10 22H2 或 Windows 11 (x64)
   - 带有 MSVC 工具链的稳定版 Rust (`rustup`)：
     ```powershell
     rustup target add x86_64-pc-windows-msvc
     ```
   - Visual Studio Build Tools 2022（勾选 **使用 C++ 的桌面开发** 工作负载，包含 `link.exe` 与 Windows SDK）
   - 通过 [vcpkg](https://github.com/microsoft/vcpkg) 安装 `x64-windows` 版 FFmpeg：
     ```powershell
     vcpkg install ffmpeg:x64-windows
     ```
   - PowerShell 7 (`pwsh`) 或 Windows PowerShell 5.1 *（仅打包 MSI 时需要：.NET 8 SDK 与 WiX v4，可通过 `dotnet tool install --global wix --version 4.*` 安装）*

2. **配置 FFmpeg 环境变量、编译并运行**（如 `vcpkg` 安装在其他路径，请相应修改 `C:\vcpkg`）：
   ```powershell
   $vcpkgPrefix = "C:\vcpkg\installed\x64-windows"
   $env:FFMPEG_DIR = $vcpkgPrefix
   $env:PKG_CONFIG_PATH = "$vcpkgPrefix\lib\pkgconfig"
   $env:PATH = "$vcpkgPrefix\bin;$vcpkgPrefix\tools\pkgconf;$env:PATH"

   cargo build --release --locked --target x86_64-pc-windows-msvc
   cargo run -p klyntone-app --release --target x86_64-pc-windows-msvc
   ```

---

## AI 助手与 MCP

Klyntone 内置了 **Klyntone AI** 聊天助手与独立的 **MCP 服务器（`klyntone-mcp`）**，提供 43 个结构化 DAW 工具（MIDI 编曲、内置 DSP 与 VST/LV2 插件控制、自动化、离线渲染以及 BS.1770-4 / FFT 客观音频分析）：

- **内置 AI 工作区**：点击右下角 AI 悬浮气泡或按 **`Ctrl+Shift+I`** 打开浮动工作区（支持 **`Dock`/`Float`** 切换为右侧停靠、左侧 `Chat`/`History`/`Tools`/`Project`/`Settings` 导航栏、流式安全 Markdown 渲染、快捷操作胶囊、带迷你 EQ 曲线预览与整轮撤销的可折叠变更卡片、内嵌 **Preview mix** 试听播放条，以及严格按工程隔离的对话持久化）。支持 **OpenAI**、**Anthropic**、**Google Gemini**、**OpenRouter**、本地 **Ollama** 与 **ACP** 命令行代理（**Antigravity**、**OpenCode**、**Claude Code**、**Codex CLI**、**Gemini CLI**），配备音乐角色预设（*General*、*Compose*、*Sound Design / FX*、*Mix*、*Master*）与系统密钥链凭证存储。
- **语音听写（STT）与哼唱转 MIDI（`Tararear`）**：支持选择 `cpal` 麦克风输入设备并显示实时 dBFS 电平表，可在**本地离线 `whisper-cli`（`whisper.cpp`）**（内置下载 `tiny`/`base`/`small` GGML 模型）或任意 **OpenAI 兼容 STT 接口**（OpenAI、Groq、faster-whisper、Speaches 等）之间切换。点击左侧导航栏中的 **Tararear** 按钮即可录制哼唱，由纯 Rust **YIN** 音高追踪与调性估计算法分析后静默发送至后台 AI 润色音高、节奏与和声，生成干净的 MIDI 片段。
- **外部 MCP（`klyntone-mcp`）**：通过 `stdio` 连接 **T3 Code**、**Claude Desktop** 或任意 MCP 客户端——可使用 **Live 模式**（`klyntone-mcp --live`）实时控制正在运行的 Klyntone 窗口，或使用 **Headless 无头模式**（`klyntone-mcp --project ...`）进行自动化批处理与渲染。

配置说明、MCP 示例与完整工具列表请参阅 **[docs/ai-agent-guide.md](../../docs/ai-agent-guide.md)**（英文）。

---

## 用户百科 (Wiki)

> **需要分步操作指南？**
> 请访问 **[Klyntone 用户百科](../../docs/wiki/zh/Home.md)**，了解如何创建工程、编辑音视频轨道、使用采样编辑器、配置总线路由、连接 MIDI 与 VST 插件以及导出最终混音。

---

## 技术文档

面向开发者与维护者的技术文档（英文）位于 **[docs/TECHNICAL.md](../../docs/TECHNICAL.md)**，涵盖工作区架构、插件扫描内部机制、内置 yabridge 桥接细节、图标与字体管线、命令行参数及测试命令。

---

## 许可证

Klyntone 是基于 **GPL-3.0-or-later** 协议发布的自由软件。详情请参阅 [LICENSE](../../LICENSE) 与 [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md)。
