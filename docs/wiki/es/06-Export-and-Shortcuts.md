[English](../en/06-Export-and-Shortcuts.md) · [Français](../fr/06-Export-and-Shortcuts.md) · **Español** · [中文 (简体)](../zh/06-Export-and-Shortcuts.md)

# 6. Exportación y atajos

Cuando tu mezcla esté lista, puedes exportarla como un archivo de audio independiente o generar un video nuevo con el audio editado.

## Exportar solo audio

1. Ve a **Archivo → Exportar audio…** (o usa `Ctrl+K` y escribe `Exportar audio`).
2. Elige el **Formato** que necesites:
   - **WAV**: máxima calidad sin compresión, ideal para edición posterior.
   - **FLAC · sin pérdida**: misma calidad que WAV, pero ocupando menos espacio.
   - **MP3** u **OGG**: archivos ligeros listos para compartir o subir a internet.
3. Ajusta las opciones según tu proyecto:
   - **Canales**: **Estéreo** o **Mono (downmix)**.
   - **Muestreo**: deja **Del proyecto** o elige otra frecuencia si lo necesitas.
   - **Calidad** / **Compresión FLAC**: según el formato elegido.
   - **Normalizar pico a -1 dBFS**: evita picos de distorsión y deja un volumen seguro al exportar.
4. Haz clic en **Exportar** y elige dónde guardar el archivo. La interfaz sigue respondiendo mientras Klyntone procesa la mezcla.

## Exportar video con el audio nuevo

Si estás editando el audio de un video:

1. Ve a **Archivo → Exportar video…**.
2. Klyntone conservará la imagen de tu video original y la combinará con toda tu mezcla de audio (voces, música, efectos y automatizaciones) en un archivo **MP4** listo para publicar.

![Cadena de efectos en el canal Master antes de exportar la mezcla](../../screenshots/f4-master-fx.png)
*Procesamiento final en el canal Master antes de exportar tu mezcla de audio o video.*

---

## Atajos de teclado principales

Puedes consultar estos atajos en **Configuración → Atajos** o buscar cualquier comando con `Ctrl+K`.

| Atajo | Acción |
| :--- | :--- |
| **`Ctrl+K`** | Abrir **Buscar comandos** (búsqueda rápida de cualquier acción) |
| **`Ctrl+Shift+I`** | Mostrar / ocultar el panel **Klyntone AI** |
| **`Ctrl+O`** | Abrir proyecto (`Abrir…`) |
| **`Ctrl+S`** | Guardar proyecto (`Guardar`) |
| **`Ctrl+T`** | Añadir pista |
| **`Ctrl+Z`** | Deshacer |
| **`Ctrl+Shift+Z`** | Rehacer |
| **`Ctrl+E`** | Dividir en el cabezal (corta el clip seleccionado en la posición del cabezal) |
| **`Supr`** | Eliminar el clip seleccionado |
| **`Espacio`** | Reproducir / pausar |
| **`F`** | Ajustar zoom a la ventana (ver todo el proyecto) |
| **`Ctrl` + rueda del ratón** | Zoom horizontal en la línea de tiempo (centrado en el puntero) |
| **`Ctrl+Shift` + rueda del ratón** | Zoom vertical en el Piano roll |
| **`[` / `]`** | Bajar / subir octava en el teclado MIDI de computadora |

> [!TIP]
> **Recordatorio rápido:** Si alguna vez necesitas cambiar el idioma de la interfaz, haz clic en el **ícono del globo 🌐** entre **Ver** y **Ayuda** en la barra superior.

---

[← Anterior: Editor de muestras](05-Sample-Editor.md) · [Inicio de la Wiki](Home.md) · [Siguiente: Agente AI y MCP →](07-AI-Agent-and-MCP.md) · [Volver al README en español](../../i18n/README.es.md)
