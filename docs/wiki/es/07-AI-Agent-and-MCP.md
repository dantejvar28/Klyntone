[English](../en/07-AI-Agent-and-MCP.md) · [Français](../fr/07-AI-Agent-and-MCP.md) · **Español** · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 7. Agente AI y MCP

Klyntone incluye **Klyntone AI**, un asistente de producción integrado en el espacio de trabajo, junto con **`klyntone-mcp`**, un servidor estándar del Protocolo de Contexto de Modelo (MCP) para herramientas externas de IA.

![Burbuja flotante y ventana de chat de Klyntone AI](../../screenshots/ai-agent-floating-chat.png)

---

## Abrir el chat flotante de IA

- Haz clic en la **burbuja circular con ícono de IA** en la esquina inferior derecha, pulsa **`Ctrl+Shift+I`**, o abre **`Ctrl+K`** y busca **`AI Agent Panel`**.
- Arrastra o redimensiona la ventana flotante libremente, y pulsa **`−`** para minimizarla de nuevo a la burbuja.
- Usa **Nuevo chat** para iniciar una conversación nueva, **Historial** (ícono de reloj) para retomar o eliminar hilos guardados del proyecto actual, o **Ajustes** para configurar proveedores, claves API y seguridad.
- Las llamadas a herramientas en segundo plano se compactan en una sola línea (clic para expandir) y el portapapeles (`Ctrl+C`/`Ctrl+V` + botón Copiar) funciona en todo el chat.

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
- **Deshacer por turno**: Todos los cambios de una respuesta se agrupan en una única transacción. Pulsa **`Ctrl+Z`** o haz clic en **`Undo turn`** en la tarjeta del asistente para revertir el turno completo.
- **Modo de aprobación**: Usa **Auto** para editar de forma continua, o **Confirm destructive** en **Ajustes** para aprobar o denegar el borrado de pistas/clips, sobrescritura de proyectos/archivos, reemplazo de la cadena Master o carga de plugins externos.
- **Historial por proyecto**: Las conversaciones se guardan automáticamente por proyecto en `~/.local/share/klyntone/agent_chats/` y se restauran al volver a abrir tu canción.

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
