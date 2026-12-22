<div align="center">

<img src="../../packaging/icons/hicolor/128x128/apps/klyntone.png" alt="Logo de Klyntone" width="128" />

# Klyntone

**Editor de audio multipista moderno y no destructivo con línea de tiempo de video integrada y soporte para plugins VST3, VST2 y LV2.**

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](../../LICENSE)
[![Platform: Linux · Windows](https://img.shields.io/badge/Platform-Linux%20%C2%B7%20Windows-lightgrey.svg)](#instalación)
[![Languages: EN · FR · ES · 中文](https://img.shields.io/badge/Languages-EN%20%C2%B7%20FR%20%C2%B7%20ES%20%C2%B7%20%E4%B8%AD%E6%96%87-informational.svg)](#por-qué-klyntone)
[![Built with Rust & egui](https://img.shields.io/badge/Built%20with-Rust%20%26%20egui-orange.svg)](../../docs/TECHNICAL.md)

[English](../../README.md) · [Français](README.fr.md) · **Español** · [中文 (简体)](README.zh.md)

[⬇️ Descargas (Releases)](https://github.com/dantejvar28/Klyntone/releases) · [📖 Wiki de Usuario](../../docs/wiki/es/Home.md) · [🤖 Agente AI y MCP (EN)](../../docs/ai-agent-guide.md) · [⚙️ Documentación Técnica (EN)](../../docs/TECHNICAL.md)

</div>

---

> [!NOTE]
> **Lanzamiento `v0.1.3`** — ¡Incluye el **espacio de trabajo Klyntone AI rediseñado** (ventana flotante por defecto con botón `Dock`/`Float`, barra lateral de navegación, Markdown seguro para streaming, Quick Actions, tarjeta colapsable de cambios con mini curva EQ, barra de previsualización de mezcla e historial estrictamente por proyecto), **Speech-to-Text (STT) dual** (`whisper-cli` local offline o APIs compatibles con OpenAI), **Tararear (Hum-to-MIDI)** con seguimiento tonal YIN y refinamiento musical por el agente, el **Mezclador vertical en el dock inferior** (Master fijo a la izquierda y canales verticales desplazables) y **notificaciones toast únicas abajo a la izquierda**! Descarga los binarios precompilados para **Windows (instalador MSI y ZIP portable)**, **Linux (AppImage)** y **Arch Linux (`.pkg.tar.zst`)** en **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases/tag/v0.1.3)**. Si encuentras algún error o quieres dejar comentarios, puedes abrir un [issue](https://github.com/dantejvar28/Klyntone/issues).

Klyntone está diseñado para editar audio junto con video en un entorno de escritorio nativo y ágil: importa un video, previsualízalo sincronizado con tu línea de tiempo multipista, moldea tu mezcla con efectos integrados o externos y exporta el audio solo o el video original con la nueva mezcla.

## Capturas de pantalla

<div align="center">

| Línea de tiempo principal y Mezclador | Editor de muestras |
| :---: | :---: |
| <img src="../../docs/screenshots/ui-redesign/main-after.png" alt="Espacio de trabajo principal de Klyntone" width="100%" /> | <img src="../../docs/screenshots/ui-redesign/sample-editor-after.png" alt="Editor de muestras de Klyntone" width="100%" /> |

</div>

## ¿Por qué Klyntone?

| | |
| :--- | :--- |
| 🎬 **Audio y Video juntos** | Monitor de video integrado y sincronizado con previsualización asíncrona, pista de tira de fotogramas (*filmstrip*) y exportación directa a MP4 con el nuevo audio mezclado. |
| 🎚️ **Línea de tiempo multipista, Mezclador vertical y Editor de muestras** | Línea de tiempo multipista no destructiva con zoom, ajuste (*snap*), fundidos, ruteo a buses, automatización y deshacer/rehacer; Mezclador vertical en el dock inferior con Master fijo a la izquierda y canales desplazables (Inspector y Plugins se mantienen en el panel derecho); además de un Editor de muestras con Rubber Band, sonoridad EBU R128, reducción de ruido, *de-hum* y *de-click*. |
| 🎛️ **Efectos e Instrumentos integrados** | 26 efectos nativos (ecualización, dinámica, analizadores, afinador) y tres instrumentos VST3 incluidos: **Klyntone Orchestra** (sampler sfizz), **Klyntone NOCTYRA** (sintetizador de 8 voces de inspiración analógica) y **Klyntone Fracture** (sintetizador cinematográfico de 16 voces). |
| 🔌 **Soporte abierto de plugins** | Alojamiento en tiempo real de plugins VST2, VST3 y LV2 con editores nativos flotantes, inserciones por pista/bus/Master, compensación de latencia (PDC) y puente integrado para VST de Windows mediante **yabridge** en Linux. |
| 🎹 **MIDI y Piano Roll** | Piano Roll acoplable o flotante con geometría persistente, entrada MIDI por hardware, interpretación con teclado de computadora, grabación y cuantización. |
| 🤖 **Espacio de trabajo Klyntone AI, STT por voz, Tararear (Hum-to-MIDI) y MCP** | Espacio de trabajo AI flotante o acoplable (`Ctrl+Shift+I`) con 43 herramientas de DAW, renderizado Markdown, Quick Actions, dictado Speech-to-Text local/API, botón **Tararear** (Hum-to-MIDI con YIN y refinamiento musical por IA), análisis de audio ("Oídos del agente") y servidor `klyntone-mcp`. |
| 🌍 **Interfaz multilingüe** | Interfaz y documentación completas disponibles en **English**, **Français**, **Español** y **中文 (简体)**. |

---

## Instalación

### Versiones precompiladas (Recomendado)

Descarga los instaladores y paquetes listos para usar desde **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases)**:

- **Windows (x64)**: instalador `.msi` o archivo `.zip` portable
- **Linux (x86_64)**: `.AppImage`
- **Arch Linux / CachyOS**: paquete `.pkg.tar.zst`

### Linux (Empaquetado local)

- **Arch / Manjaro / CachyOS (`PKGBUILD`)** — compila e instala Klyntone junto con los plugins VST3 Klyntone Orchestra, NOCTYRA y Fracture:
  ```bash
  makepkg -si
  ```
- **Instalación de usuario (sin `sudo`)** — instala la aplicación en `~/.local/bin` y los tres plugins VST3 incluidos en `~/.vst3`:
  ```bash
  ./scripts/install-user.sh
  ```
- **AppImage / AppDir** — genera `packaging/Klyntone.AppDir` (y un archivo `.AppImage` si `appimagetool` está instalado):
  ```bash
  ./packaging/build-appimage.sh
  ```

### Windows (x64)

Compila el paquete completo de Windows (aplicación, DLLs de FFmpeg, herramientas `ffmpeg.exe` / `rubberband.exe`, plugins VST3 propios, instalador `.msi` con WiX v4 y `.zip` portable en `packaging/windows/out/`):

```powershell
pwsh -NoProfile -File packaging/windows/build-installer.ps1
```

Consulta [packaging/windows/README.md](../../packaging/windows/README.md) para ver los parámetros de empaquetado y los detalles de verificación.

---

## Compilar desde el código fuente

### Linux (Arch / CachyOS)

1. Instala las dependencias del sistema:
   ```bash
   sudo pacman -S --needed base-devel rust ffmpeg pkgconf clang \
     alsa-lib libx11 libxkbcommon wayland vulkan-icd-loader rubberband \
     sfizz-lib pugixml
   ```
2. Compila y ejecuta:
   ```bash
   cargo build --release --locked
   cargo run -p klyntone-app --release
   ```

### Windows (PowerShell)

1. **Requisitos previos**:
   - Windows 10 22H2 o Windows 11 (x64)
   - Rust estable (`rustup`) con el target MSVC:
     ```powershell
     rustup target add x86_64-pc-windows-msvc
     ```
   - Visual Studio Build Tools 2022 con la carga de trabajo **Desktop development with C++** (`link.exe` y Windows SDK)
   - [vcpkg](https://github.com/microsoft/vcpkg) con FFmpeg para `x64-windows`:
     ```powershell
     vcpkg install ffmpeg:x64-windows
     ```
   - PowerShell 7 (`pwsh`) o Windows PowerShell 5.1 *(opcional para empaquetar el MSI: .NET 8 SDK y WiX v4 mediante `dotnet tool install --global wix --version 4.*`)*

2. **Configura las variables de entorno de FFmpeg, compila y ejecuta** (ajusta `C:\vcpkg` si lo instalaste en otra ruta):
   ```powershell
   $vcpkgPrefix = "C:\vcpkg\installed\x64-windows"
   $env:FFMPEG_DIR = $vcpkgPrefix
   $env:PKG_CONFIG_PATH = "$vcpkgPrefix\lib\pkgconfig"
   $env:PATH = "$vcpkgPrefix\bin;$vcpkgPrefix\tools\pkgconf;$env:PATH"

   cargo build --release --locked --target x86_64-pc-windows-msvc
   cargo run -p klyntone-app --release --target x86_64-pc-windows-msvc
   ```

---

## Agente AI y MCP

Klyntone incorpora el asistente embebido **Klyntone AI** y un servidor estándar **MCP (`klyntone-mcp`)** respaldados por 43 herramientas estructuradas de DAW (composición MIDI, DSP nativo y plugins VST/LV2, automatización, render offline y análisis objetivo de audio BS.1770-4 / FFT):

- **Espacio de trabajo AI embebido**: Haz clic en la burbuja AI inferior derecha o pulsa **`Ctrl+Shift+I`** para abrir la ventana flotante (con botón **`Dock`/`Float`** para acoplarla a la derecha, rail izquierdo con `Chat`, `History`, `Tools`, `Project` y `Settings`, Markdown seguro en streaming, Quick Actions, tarjeta colapsable de **Cambios aplicados** con curva EQ y deshacer por turno, barra **Preview mix** y persistencia estrictamente por proyecto). Compatible con **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, **Ollama** local y CLIs **ACP** (**Antigravity**, **OpenCode**, **Claude Code**, **Codex CLI**, **Gemini CLI**), con roles musicales (*General*, *Compose*, *Sound Design / FX*, *Mix*, *Master*) y almacenamiento seguro en el keyring del sistema.
- **Dictado por voz (STT) y Tararear (Hum-to-MIDI)**: Selecciona tu micrófono con vúmetro dBFS en vivo y dicta instrucciones usando **Whisper local (`whisper-cli` / `whisper.cpp`)** offline (con descarga integrada de modelos GGML `tiny`, `base`, `small`) o cualquier **API compatible con OpenAI** (OpenAI, Groq, faster-whisper, Speaches, etc.). Pulsa **Tararear** en el rail izquierdo para grabar una melodía: Klyntone ejecuta seguimiento tonal **YIN** y estimación de tonalidad en Rust puro, y envía el análisis en segundo plano al agente para afinar notas, ritmo y armonía en un clip MIDI limpio.
- **MCP externo (`klyntone-mcp`)**: Conecta **T3 Code**, **Claude Desktop** u otros clientes MCP por `stdio` en modo **Live** (`klyntone-mcp --live`) para editar en vivo una sesión abierta de Klyntone, o en modo **Headless** (`klyntone-mcp --project ...`) para edición y renderizado automatizados.

Consulta **[docs/ai-agent-guide.md](../../docs/ai-agent-guide.md)** *(en inglés)* para ver la configuración detallada, ejemplos de MCP y la tabla completa de herramientas.

---

## Wiki de Usuario

> **¿Buscas guías de uso paso a paso?**
> Visita el **[Wiki de Usuario de Klyntone](../../docs/wiki/es/Home.md)** para aprender a crear proyectos, editar pistas de audio y video, usar el Editor de muestras, configurar buses, trabajar con MIDI y plugins VST, y exportar tu mezcla final.

---

## Documentación Técnica

La documentación para desarrolladores y mantenedores está disponible en inglés en **[docs/TECHNICAL.md](../../docs/TECHNICAL.md)**, donde se detallan la arquitectura del workspace, el escaneo interno de plugins, la integración fijada de yabridge, los flujos de iconos y fuentes, las opciones de CLI y los comandos de prueba.

---

## Licencia

Klyntone es software libre bajo la licencia **GPL-3.0-or-later**. Consulta [LICENSE](../../LICENSE) y [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md) para más detalles.
