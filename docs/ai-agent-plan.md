# Plan de Arquitectura e Implementación: Agente AI y Herramientas para Klyntone

> [!NOTE]
> **Estado de implementación: Completado (Fases 0–6).**
> Todas las fases descritas en este plan —el renderizador offline reutilizable y las transacciones en `ProjectHistory`, las 43 herramientas de `klyntone-agent-tools` (incluyendo el analizador de audio), el servidor `klyntone-mcp` (Headless y Live), el Live Bridge IPC en `klyntone-app`, `klyntone-agent` (API directa, Ollama y ACP), el panel de chat embebido (`Ctrl+Shift+I`), los roles musicales, la traducción i18n y la documentación— ya están implementadas.
>
> Para la guía de uso, configuración de proveedores/MCP y referencia de herramientas, consulta **[docs/ai-agent-guide.md](ai-agent-guide.md)** y **[docs/TECHNICAL.md](TECHNICAL.md)**.

## 1. Visión y Objetivos

Dotar a **Klyntone** de un ecosistema completo para que agentes de IA puedan **componer, diseñar sonido/FX, mezclar y masterizar** —desde un *one-shot* o efecto puntual hasta una pieza musical completa— con dos puntos de entrada integrados:

1. **Chat embebido en Klyntone (`egui`)**: un panel dockeable dentro del DAW que se conecta a proveedores de IA tanto por **API directa** (OpenAI-compatible, Anthropic, Gemini, Ollama/locales) como por **ACP / CLIs locales** (Claude Code, Codex CLI, Gemini/Antigravity ACP, OpenCode), de forma análoga a T3 Code.
2. **Servidor MCP estándar (`klyntone-mcp`)**: expone exactamente las mismas herramientas para uso **headless** (CLI/batch) o **en vivo** (conectado a una sesión abierta de `klyntone-app`) desde clientes externos como T3 Code, Claude Desktop u otros agentes.

---

## 2. Arquitectura General

Aprovechando la separación actual del workspace (`klyntone-core`, `klyntone-dsp`, `klyntone-audio`, `klyntone-plugin`, `klyntone-ui`, `klyntone-app`), se proponen **tres crates nuevos** y una integración acotada en `klyntone-ui` y `klyntone-app`:

```text
┌─────────────────────────────────────────────────────────────────────────┐
│                          klyntone-app (eframe/egui)                     │
│  ┌──────────────────────┐        ┌───────────────────────────────────┐  │
│  │  klyntone-ui         │        │  Live Command Bridge (main thread)│  │
│  │  - agent_panel.rs    │◄──────►│  - Transacciones Undo (history.rs)│  │
│  │  - contexto activo   │  mpsc  │  - Snapshots & safety limiter     │  │
│  └──────────┬───────────┘        └──────────────────┬────────────────┘  │
└─────────────┼───────────────────────────────────────┼───────────────────┘
              │                                       │ IPC (Unix socket / Named pipe)
              ▼                                       ▼
┌───────────────────────────┐            ┌────────────────────────────────┐
│      klyntone-agent       │            │         klyntone-mcp           │
│  - trait AgentBackend     │            │  - JSON-RPC MCP (stdio)        │
│    ├─ DirectApiBackend    │            │  - Modo Headless (archivo)     │
│    │  (OpenAI/Anthropic/  │            │  - Modo Live (IPC a app)       │
│    │   Gemini/Ollama)     │            └───────────────┬────────────────┘
│    └─ AcpBackend          │                            │
│       (Claude/Codex/      │◄─────────── inyecta MCP ───┘
│        Gemini ACP/CLIs)   │
│  - Keyring OS & sesiones  │
└─────────────┬─────────────┘
              │
              ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                         klyntone-agent-tools                            │
│  - Registro de tools + JSON Schema + validación                         │
│  - Operaciones sobre klyntone-core, klyntone-dsp, klyntone-plugin       │
│  - Render offline (completo, rango de compases, stems)                  │
│  - Audio Analyzer ("Oídos del agente": LUFS, True Peak, FFT, Stereo)    │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Catálogo de Herramientas (`klyntone-agent-tools`)

Todas las herramientas devuelven JSON estructurado, validan rangos antes de mutar y son idempotentes o reversibles.

### 3.1 Proyecto, Navegación y Seguridad
- `project_get_summary`: BPM, métrica, duración, lista de pistas, buses, master FX y selección actual en UI (en modo Live).
- `project_create` / `project_open` / `project_save` (en modo Headless).
- `project_set_transport`: tempo, compás, rango de loop.
- `project_snapshot_create` / `project_snapshot_restore`: punto de restauración antes de cambios grandes.
- `agent_undo_last_turn`: revierte todas las mutaciones del último turno del agente usando `klyntone-core::history`.

### 3.2 Composición, Arreglo y MIDI
- `track_create` / `track_update` / `track_delete`: crear pistas MIDI, audio o bus; nombre, color, mute/solo, ruteo.
- `midi_clip_create` / `midi_clip_move` / `midi_clip_resize` / `midi_clip_delete`.
- `midi_notes_get`: lee notas de un clip (pitch, start_beat, duration_beats, velocity).
- `midi_notes_set` / `midi_notes_add` / `midi_notes_remove`: edición por lotes para escribir acordes, melodías, bajos o baterías en una sola llamada.
- `midi_transform`: cuantizar (con porcentaje/swing), humanizar (micro-timing y velocity), transponer o ajustar a escala.
- `audio_clip_import` / `audio_clip_edit`: importar WAV/FLAC, recortar, fade in/out, ganancia de clip.

### 3.3 Instrumentos, Plugins y Diseño Sonoro (FX)
- `catalog_list_plugins`: busca instrumentos y efectos instalados (nativos de Klyntone: `klyntone-orchestra`, `klyntone-noctyra`, `klyntone-fracture`, `klyntone-percussion`, más VST2/VST3/CLAP/LV2 del catálogo).
- `plugin_load` / `plugin_remove` / `plugin_bypass`: cargar instrumento o inserto de efecto en una pista o en el master.
- `plugin_params_list`: devuelve parámetros (id, nombre, valor normalizado, valor formateado, rango) con filtro por texto para plugins con cientos de controles.
- `plugin_params_set`: actualiza uno o varios parámetros a la vez.
- `plugin_presets_list` / `plugin_preset_load`: explorar y cargar presets de fábrica o de usuario.
- `automation_get_curve` / `automation_set_curve`: escribir puntos y curvas de automatización (`klyntone-core::automation`) sobre volumen, pan o cualquier parámetro de plugin/DSP.

### 3.4 Mezcla y Masterización (DSP Nativo + Mixer)
- `mixer_set_channel`: volumen (dB), pan, mute, solo, fase, envíos a buses.
- `dsp_insert_add` / `dsp_insert_update` / `dsp_insert_remove`: control directo de `klyntone-dsp` (EQ paramétrico, dinámica/compresor, filtros biquad, generador de ruido).
- `master_chain_get` / `master_chain_set`: gestionar la cadena de masterización (`master_fx.rs`).

### 3.5 Render y "Oídos del Agente" (Análisis de Audio)
Un LLM no puede mezclar ni masterizar a ciegas; estas herramientas cierran el loop de feedback:
- `render_range`: renderiza offline a WAV un rango corto de compases (ej. compases 17–25) o el proyecto completo.
- `render_stems`: renderiza pistas seleccionadas por separado para detectar enmascaramiento entre instrumentos.
- `analyze_audio`: calcula métricas objetivas sobre un WAV renderizado (usando `rustfft` ya presente en el workspace):
  - **Loudness (ITU-R BS.1770):** LUFS integrado, short-term máx, momentary máx, Loudness Range (LRA).
  - **Dinámica:** True Peak (dBTP), Sample Peak, RMS y Crest Factor.
  - **Espectro por bandas:** energía promedio y pico en Sub (20–60 Hz), Bass (60–250 Hz), Low-Mid (250–500 Hz), Mid (500 Hz–2 kHz), High-Mid (2–6 kHz), Presence/Air (6–20 kHz) + detección de resonancias dominantes.
  - **Imagen estéreo:** correlación de fase (-1 a +1), balance L/R y ancho estéreo en graves (mono-compatibilidad).
  - **Sanidad:** detección de clipping, DC offset y silencios inesperados.
- `compare_audio_ab`: compara dos renders (antes/después o pista vs. referencia) devolviendo deltas de LUFS, dinámica y espectro por bandas.
- `export_master`: exporta el resultado final (WAV/FLAC, bit depth, sample rate, dither).

---

## 4. Conectividad a Proveedores (`klyntone-agent`)

El crate `klyntone-agent` corre sobre `tokio` en un hilo dedicado, desacoplado del loop de `egui` y del audio thread, comunicándose con la UI mediante canales `mpsc`.

### 4.1 Trait unificado `AgentBackend`
```rust
#[async_trait]
pub trait AgentBackend: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn send_turn(
        &self,
        session: &mut AgentSession,
        prompt: UserTurn,
        event_tx: mpsc::Sender<AgentEvent>, // TextDelta, ToolCall, ToolResult, Done, Error
    ) -> Result<()>;
    async fn cancel(&self) -> Result<()>;
}
```

### 4.2 Backends soportados
1. **`DirectApiBackend` (HTTP/SSE con `reqwest`)**:
   - **OpenAI-compatible**: cubre OpenAI, OpenRouter, Ollama, LM Studio, Groq, DeepSeek y servidores locales con un solo adaptador configurable (`base_url`, `api_key`, `model`).
   - **Anthropic Messages API**: soporte nativo de tool use y streaming.
   - **Google Gemini API**: soporte nativo de function calling y streaming.
2. **`AcpBackend` (Agent Client Protocol / CLIs locales)**:
   - Lanza y gestiona procesos locales compatibles con ACP (Claude Code, Codex CLI, Gemini/Antigravity ACP, OpenCode) vía JSON-RPC sobre `stdio`.
   - Inyecta automáticamente `klyntone-mcp` (conectado por IPC a la sesión actual de Klyntone) como servidor MCP del agente.
   - Permite reutilizar las suscripciones ya autenticadas del usuario sin pedir API keys.

### 4.3 Seguridad y Credenciales
- Las API keys se almacenan en el **keyring del sistema operativo** (Secret Service en Linux, Credential Manager en Windows, Keychain en macOS), nunca dentro del archivo del proyecto ni en logs.
- **Modos de aprobación configurables:**
  - *Automático* (ediciones no destructivas con Undo agrupado).
  - *Pedir confirmación* antes de borrar pistas, sobrescribir archivos o cargar plugins externos.

---

## 5. Chat Embebido en `klyntone-ui` (`agent_panel.rs`)

- **Panel lateral dockeable** (toggle desde la barra superior o atajo de teclado) siguiendo el `theme.rs` y `ui_kit.rs` existentes.
- **Header del panel:** selector de proveedor/backend (API directa o ACP), selector de modelo, botón de nueva conversación y botón de configuración de proveedores.
- **Contexto musical automático:** chips visibles con el contexto que se adjunta al turno (ej. `Track: Lead Synth`, `Compases 9–16`, `128 BPM`).
- **Stream de mensajes y tarjetas de herramientas:**
  - Markdown básico con streaming fluido.
  - Tarjetas colapsables por cada tool call (ej. `midi_notes_set (32 notas)`, `analyze_audio (-13.8 LUFS, -1.1 dBTP)`).
  - Botón rápido **"Deshacer turno"** en cada respuesta del agente que haya modificado el proyecto.
- **Atajos rápidos / presets de rol:** Componer, Diseñar FX, Mezclar selección, Masterizar.

---

## 6. Concurrencia, Rendimiento y Seguridad en Audio

1. **Aislamiento del Audio Thread:** el agente nunca muta el grafo de audio directamente. En modo Live, cada herramienta envía un comando al hilo principal de `klyntone-app`, que actualiza `Project` y sincroniza el motor de audio por los mecanismos lock-free existentes (`rtrb` / `arc-swap`).
2. **Transacciones de Undo:** al iniciar un turno del agente se abre un grupo en `history.rs`; todas las mutaciones del turno se consolidan en un único `Ctrl+Z`.
3. **Protección de monitoreo:** en modo Live, se verifica/advierte si el master no tiene limitador activo o si un cambio de ganancia supera umbrales seguros (ej. `+12 dB` de golpe).
4. **Estabilidad con plugins externos:** timeouts al instanciar plugins VST/LV2/`yabridge` y manejo limpio de errores si un plugin requiere display gráfico en modo headless.
5. **Iteración rápida:** fomentar `render_range` (4–8 compases) durante mezcla/diseño sonoro antes de hacer un render completo.

---

## 7. Plan de Implementación por Fases

### Fase 0 — Preparación del Core y Render Reutilizable
- Verificar que la lógica de render offline (`export_job.rs` / `project_processor.rs`) pueda invocarse sin depender de `egui`/`eframe`.
- Añadir soporte de **transacciones agrupadas** en `klyntone-core::history` (si aún no existe) para deshacer un turno completo del agente en un paso.
- **Verificación:** test de integración que carga un proyecto existente y renderiza un rango de 4 compases a WAV en headless.

### Fase 1 — `klyntone-agent-tools` (Core, MIDI, Mixer y DSP)
- Crear el crate `crates/klyntone-agent-tools` y añadirlo al workspace.
- Implementar el registro de herramientas con JSON Schema y las tools de Proyecto, Pistas, MIDI, Mixer y `klyntone-dsp`.
- Implementar `render_range` y `render_stems`.
- **Verificación:** tests unitarios y de integración creando una secuencia MIDI multi-pista con EQ/compresión y renderizando a WAV.

### Fase 2 — "Oídos del Agente" (Análisis de Audio)
- Implementar el módulo `analyzer` en `klyntone-agent-tools` (LUFS BS.1770, True Peak, RMS/Crest, FFT por bandas con `rustfft`, correlación estéreo, clipping/silencio) y `compare_audio_ab`.
- **Verificación:** tests contra señales de prueba conocidas (senoide a -14 dBFS, ruido rosa, señal invertida en fase, señal clipeada).

### Fase 3 — Plugins, Automatización y `klyntone-mcp` (Headless)
- Añadir tools de catálogo de plugins, carga/bypass, introspección/edición de parámetros, presets y curvas de automatización.
- Crear `crates/klyntone-mcp` exponiendo todas las tools por MCP sobre `stdio` en modo Headless.
- **Verificación:** conectar `klyntone-mcp` a T3 Code y generar un FX o loop completo usando los plugins nativos de Klyntone (`klyntone-noctyra`, `klyntone-fracture`, `klyntone-percussion`, `klyntone-orchestra`) + análisis de mezcla.

### Fase 4 — Live Bridge (IPC con `klyntone-app`)
- Añadir un servidor IPC local en `klyntone-app` (Unix domain socket en Linux/macOS, named pipe en Windows) con token de sesión local.
- Conectar `klyntone-mcp --live` al IPC para editar el proyecto abierto en tiempo real con transacciones de Undo y refresco automático de la UI.
- **Verificación:** editar MIDI, mixer y master FX desde un agente externo viendo los cambios en vivo en Klyntone y revirtiéndolos con `Ctrl+Z`.

### Fase 5 — `klyntone-agent` + Chat Embebido en `klyntone-ui`
- Crear `crates/klyntone-agent` con `DirectApiBackend` (OpenAI-compatible/Ollama, Anthropic, Gemini) y almacenamiento de keys en keyring.
- Implementar `crates/klyntone-ui/src/agent_panel.rs` e integrarlo en `klyntone-app` con contexto automático de selección y tarjetas de tool calls.
- Añadir `AcpBackend` para conectar agentes locales (Claude Code, Codex, Gemini/Antigravity ACP) inyectando `klyntone-mcp --live`.
- **Verificación:** flujo completo dentro de Klyntone (sin herramientas externas) probando al menos un proveedor API directa, un modelo local (Ollama) y un proveedor ACP.

### Fase 6 — Pulido Musical, Prompts de Sistema e i18n
- Crear prompts de sistema especializados (Composición, Sound Design/FX, Mezcla, Masterización) con conocimiento de los plugins nativos de Klyntone y targets de loudness/espectro.
- Traducir la UI del panel de chat en `klyntone-i18n` (`en`, `es`, `fr`, `zh`).
- Documentar configuración de proveedores y uso de `klyntone-mcp` en `docs/` y la wiki.
