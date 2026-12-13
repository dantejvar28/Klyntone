[English](../en/07-AI-Agent-and-MCP.md) · [Français](../fr/07-AI-Agent-and-MCP.md) · **Español** · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 7. Agente AI y MCP

Klyntone incluye **Klyntone AI**, un asistente de producción integrado en el espacio de trabajo, junto con **`klyntone-mcp`**, un servidor estándar del Protocolo de Contexto de Modelo (MCP) para herramientas externas de IA.

---

## Abrir el panel de chat AI

- Haz clic en el botón **`AI`** a la derecha de la barra superior, pulsa **`Ctrl+Shift+I`**, o abre **`Ctrl+K`** y busca **`AI Agent Panel`**.
- Arrastra el borde izquierdo del panel para cambiar su ancho.
- Usa **New Chat** para iniciar una conversación nueva o **Settings** para configurar proveedores, claves API y opciones de seguridad.

---

## Elegir un proveedor

Klyntone admite tres tipos de backends de IA:

1. **APIs directas en la nube** — **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter** o cualquier endpoint compatible con OpenAI (**Base URL**).
   - Guarda tu clave en **Settings → API Key (OS Keyring)**. Las claves se almacenan en el keyring seguro del sistema operativo (o mediante `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`) y **nunca** se guardan dentro del archivo `.klyntone`.
2. **Modelos locales con Ollama** — Elige **Ollama (local)** (`http://127.0.0.1:11434`), pulsa el botón de recarga junto a **Model** para cargar tus modelos locales y trabaja sin clave API ni conexión a internet.
3. **Agentes ACP locales** — **Claude Code (ACP)** (`claude --acp`), **Codex CLI (ACP)** (`codex --acp`) y **Gemini / Antigravity (ACP)** (`gemini --experimental-acp`). Klyntone les inyecta automáticamente `klyntone-mcp --live` para reutilizar tu suscripción o sesión local sin pedir API keys.

---

## Roles musicales, contexto y seguridad

- **Roles musicales**: Elige entre **General**, **Compose**, **Sound Design / FX**, **Mix** y **Master** para orientar el flujo del asistente.
- **Contexto automático**: Cada mensaje adjunta automáticamente chips con el tempo/compás, número de pistas, pista seleccionada, clip seleccionado y notas seleccionadas en el Piano roll.
- **Deshacer por turno**: Todos los cambios de una respuesta se agrupan en una única transacción. Pulsa **`Ctrl+Z`** o haz clic en **`Undo turn`** en la tarjeta del asistente para revertir el turno completo.
- **Modo de aprobación**: Usa **Auto** para editar de forma continua, o **Confirm destructive** en **Settings** para aprobar o denegar el borrado de pistas/clips, sobrescritura de proyectos/archivos, reemplazo de la cadena Master o carga de plugins externos.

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

Para ver ejemplos completos de configuración JSON y la referencia de las 43 herramientas, consulta la **[Guía del Agente AI y MCP (EN)](../../ai-agent-guide.md)**.

---

[← Anterior: Exportación y atajos](06-Export-and-Shortcuts.md) · [Inicio de la Wiki](Home.md) · [Volver al README en español](../../i18n/README.es.md)
