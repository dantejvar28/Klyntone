[English](../en/07-AI-Agent-and-MCP.md) · [Français](../fr/07-AI-Agent-and-MCP.md) · **Español** · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 7. Agente AI y MCP

Klyntone incluye **Klyntone AI**, un asistente de producción integrado en el espacio de trabajo, junto con **`klyntone-mcp`**, un servidor estándar del Protocolo de Contexto de Modelo (MCP) para herramientas externas de IA.

![Burbuja flotante y ventana de chat de Klyntone AI](../../screenshots/ai-agent-floating-chat.png)

---

## Abrir el chat flotante de IA

- Haz clic en la **burbuja circular con ícono de IA** en la esquina inferior derecha, pulsa **`Ctrl+Shift+I`**, o abre **`Ctrl+K`** y busca **`AI Agent Panel`**.
- **Ventana flotante por defecto y acoplable**: Se abre como ventana flotante e incluye un botón **`Dock` / `Float`** en la cabecera para acoplarla al panel derecho o mantenerla flotante. Arrastra o redimensiona la ventana libremente: el tamaño es siempre controlado por el usuario y las respuestas del asistente nunca redimensionan la ventana automáticamente. Pulsa **`−`** para minimizarla de nuevo a la burbuja.
- **Barra lateral izquierda**: Cambia rápidamente entre **`Chat`**, **`History`**, **`Tools`**, **`Project`** y **`Settings`**, junto con el botón dedicado de **Hum-to-MIDI (`Tararear`)** con ícono de persona cantando.
- **Renderizado Markdown y streaming**: Las respuestas del asistente muestran encabezados, negritas/cursivas, código en línea, enlaces, listas, citas y bloques de código copiables de forma limpia durante el streaming. El portapapeles (`Ctrl+C`/`Ctrl+V` + botón Copiar) funciona en todo el chat.
- **Acciones rápidas y artefactos enriquecidos por turno**:
  - Usa las píldoras de acción rápida sobre el cuadro de mensaje (**`Apply EQ`**, **`Apply Compression`**, **`Analyze Mix`**, **`More ▾`**) para lanzar tareas habituales en un clic.
  - Los cambios realizados se agrupan en una tarjeta plegable **Applied Changes** con una mini curva de frecuencia de EQ (**`20`–`10k` Hz**) y el botón **`Undo Turn`** para revertir todo el turno.
  - Una barra integrada **`Preview mix`** permite escuchar la mezcla directamente desde el chat.

---

## Entrada por voz (Speech-to-Text dual) y Tarareo a MIDI

![Pipeline de Entrada por Voz y Tarareo a MIDI](../../screenshots/ai-agent-voice-hum-to-midi.png)

### Speech-to-Text (STT) dual

Dicta instrucciones por micrófono desde el compositor, configurable en **Settings → Voice / Speech-to-Text**:

- **Selector de micrófono y vúmetro perceptual**: Elige tu dispositivo de entrada y comprueba la señal en un medidor dB perceptual en tiempo real.
- **Whisper local (`whisper-cli` / `whisper.cpp`)**: Funciona 100 % offline con modelos GGML descargables (**`tiny`**, **`base`**, **`small`**).
- **API personalizada compatible con OpenAI**: Conecta con **OpenAI**, **Groq** o servidores locales como **faster-whisper / Speaches** configurando **Base URL**, **Model**, **API Key** opcional e idioma (**Language**).

### Tarareo a MIDI (`Tararear`)

Convierte una melodía tarareada directamente en un clip MIDI limpio:

1. Pulsa el botón de **persona cantando (`Tararear`)** en la barra izquierda y tararea tu melodía al micrófono.
2. Klyntone ejecuta detección de tono **YIN** en Rust puro (con autonormalización para micrófonos de bajo volumen, compensación global de deriva tonal y detección de tonalidad **Krumhansl-Schmuckler**).
3. El análisis se envía silenciosamente en segundo plano al agente de IA, que corrige notas desafinadas o incoherentes para generar un clip MIDI musicalmente sólido.

---

## Elegir un proveedor

Klyntone admite tres tipos de backends de IA:

1. **APIs directas en la nube** — **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter** o cualquier endpoint compatible con OpenAI (**Base URL**).
   - Guarda tu clave en **Settings → API Key (OS Keyring)**. Las claves se almacenan en el keyring seguro del sistema operativo (o mediante `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`) y **nunca** se guardan dentro del archivo `.klyntone`.
2. **Modelos locales con Ollama** — Elige **Ollama (local)** (`http://127.0.0.1:11434`), pulsa el botón de recarga junto a **Model** para cargar tus modelos locales y trabaja sin clave API ni conexión a internet.
3. **Agentes ACP locales** — **Antigravity (ACP)** (`agy acp`), **OpenCode (ACP)** (`opencode acp`), **Claude Code (ACP)** (`claude --acp`), **Codex CLI (ACP)** (`codex --acp`) y **Gemini CLI (ACP)** (`gemini --experimental-acp`). Klyntone muestra su logo, estado del CLI, botón **Iniciar sesión**, un selector separado de **Esfuerzo** cuando el modelo lo soporta, e inyecta automáticamente `klyntone-mcp --live`.

![Proveedores y backends de IA compatibles con Klyntone AI](../../screenshots/ai-agent-providers.png)

---

## Roles musicales, contexto y seguridad

- **Roles musicales**: Elige entre **General**, **Compose**, **Sound Design / FX**, **Mix** y **Master** para orientar el flujo del asistente.
- **Contexto automático**: Cada mensaje adjunta automáticamente chips con el tempo/compás, número de pistas, pista seleccionada, clip seleccionado y notas seleccionadas en el Piano roll.
- **Deshacer por turno**: Todos los cambios de una respuesta se agrupan en una única transacción. Pulsa **`Ctrl+Z`** o haz clic en **`Undo Turn`** en la tarjeta del asistente para revertir el turno completo.
- **Modo de aprobación**: Usa **Auto** para editar de forma continua, o **Confirm destructive** en **Ajustes** para aprobar o denegar el borrado de pistas/clips, sobrescritura de proyectos/archivos, reemplazo de la cadena Master o carga de plugins externos.
- **Historial estrictamente por proyecto**: Los proyectos guardados conservan sus conversaciones aisladas en `~/.local/share/klyntone/agent_chats/` y se restauran al reabrir la canción. Los proyectos sin guardar mantienen su chat de forma efímera solo en memoria —nunca comparten un chat global ni se filtran a otros proyectos abiertos— y al guardar un proyecto nuevo su conversación en memoria queda vinculada a ese proyecto.

---

## Usar `klyntone-mcp` desde clientes externos

Clientes MCP externos como **T3 Code** o **Claude Desktop** pueden controlar Klyntone mediante `stdio`:

- **Modo Live** (controla la ventana abierta de Klyntone usando `~/.cache/klyntone/live-session.json`):
  ```bash
  klyntone-mcp --live
  ```
- **Modo Headless** (edita y renderiza un proyecto `.klyntone` sin abrir la interfaz):
  ```bash
  klyntone-mcp --project mi-proyecto.klyntone --render-dir /tmp/renders
  ```

![Arquitectura de Klyntone AI y MCP](../../screenshots/ai-agent-mcp-architecture.png)

Para ver ejemplos completos de configuración JSON y la referencia de las 43 herramientas, consulta la **[Guía del Agente AI y MCP (EN)](../../ai-agent-guide.md)**.

---

[← Anterior: Exportación y atajos](06-Export-and-Shortcuts.md) · [Inicio de la Wiki](Home.md) · [Volver al README en español](../../i18n/README.es.md)
