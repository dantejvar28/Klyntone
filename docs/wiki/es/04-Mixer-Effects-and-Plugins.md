[English](../en/04-Mixer-Effects-and-Plugins.md) · [Français](../fr/04-Mixer-Effects-and-Plugins.md) · **Español** · [中文 (简体)](../zh/04-Mixer-Effects-and-Plugins.md)

# 4. Mezclador, efectos y plugins

Una vez que tengas tus pistas en la línea de tiempo, usa el **Mezclador** en el **panel inferior (bottom dock)** junto con las pestañas **Inspector** y **Plugins** en la barra lateral derecha para equilibrar volúmenes, dar claridad a las voces y añadir efectos o instrumentos virtuales.

## Usar el Mezclador

Abre la pestaña **Mixer** en el **panel inferior** (junto a **Video**, **Piano Roll** y **Keyboard**) para trabajar con una vista de consola multipista:

- **Tira Master fija a la izquierda**: permanece anclada a la izquierda con medidor vertical estéreo, fader principal y píldoras de efectos **Master FX** para procesar toda la mezcla.
- **Tiras de canal verticales desplazables horizontalmente**: cada pista y bus cuenta con una barra superior de **color de pista (4 px)**, cabecera, píldoras de **FX / instrumento**, selector de **enrutamiento** (para enviar pistas a una **Pista de bus**), **perilla giratoria de panorama + botón `A` de automatización**, **fader vertical + medidores estéreo delgados**, lectura en **dB + `A`** y chips **`M` / `S` / `R`** (Silenciar, Solo y Armar grabación).
- **Automatización**: pulsa **`A`** junto al panorama o al fader de volumen (o en cualquier parámetro de efecto) para crear curvas de automatización en la línea de tiempo.

![Vista del Mezclador con tiras de canal, buses y canal Master](../../screenshots/mixer.png)
*Mezclador en el panel inferior con tira Master fija a la izquierda y tiras de canal verticales con faders, panorama, píldoras de FX, enrutamiento y medidores.*

## Efectos integrados

Klyntone incluye **26 efectos nativos** listos para usar sin instalar nada adicional:

- **Limpieza y dinámica**: ecualizadores, compresores, puerta de ruido (*gate*), limitador, *de-esser*, etc.
- **Ambiente y color**: reverberación (*reverb*), eco (*delay*), coro (*chorus*), saturación.
- **Medidores y utilidades**: analizador de espectro, medidor de pico/RMS/LUFS y afinador.

Puedes activar o desactivar (**bypass**) cada efecto al instante, restablecer sus perillas y escuchar los cambios en tiempo real.

![Panel de controles y perillas de los efectos integrados de Klyntone](../../screenshots/fx-knobs.png)
*Controles de efectos nativos con ajuste en tiempo real, bypass y restauración de parámetros.*

## Plugins VST2, VST3 y LV2

Desde la pestaña **Plugins** puedes añadir instrumentos y efectos externos en los espacios (*inserts*) de cada pista, bus o en el Master:

1. Haz clic en un espacio de *insert* en la pista que quieras procesar.
2. Elige un plugin de la lista (puedes reordenarlos arrastrándolos o desactivarlos temporalmente).
3. Haz clic para abrir su **ventana flotante** con la interfaz gráfica original del plugin (o el panel de controles genérico en plugins LV2).
4. Guarda tus ajustes favoritos como **presets de usuario**.

### Instrumentos y plugins incluidos

Klyntone trae instrumentos propios listos para producir música desde el primer día:

- **Klyntone NOCTYRA**: sintetizador polifónico de 8 voces inspirado en los sonidos clásicos de los años 80, con 50 presets originales, arpegiador, reverberación y saturación.
- **Klyntone Fracture**: sintetizador cinematográfico de 16 voces orientado a texturas, paisajes sonoros y percusión moderna.
- **Klyntone Orchestra**: sampler basado en *sfizz* para librerías orquestales.

### Plugins recomendados y puente de Windows

Si quieres ampliar tu colección, abre el menú de plugins (o usa `Ctrl+K`) y selecciona **Plugins recomendados…** para ver un catálogo de plugins gratuitos recomendados.

![Catálogo de plugins gratuitos recomendados en Klyntone](../../screenshots/catalog.png)
*Catálogo de plugins recomendados para ampliar tus efectos e instrumentos.*

Si necesitas usar plugins de Windows en Linux, abre **Puente Windows VST…** para gestionar carpetas y sincronizarlos mediante *yabridge*.

![Ventana del Puente Windows VST para gestionar plugins mediante yabridge](../../screenshots/windows-bridge.png)
*Gestor del Puente Windows VST para configurar carpetas y sincronizar plugins con yabridge.*

---

[← Anterior: Grabación y MIDI](03-Recording-and-MIDI.md) · [Inicio de la Wiki](Home.md) · [Siguiente: Editor de muestras →](05-Sample-Editor.md) · [Volver al README en español](../../i18n/README.es.md)
