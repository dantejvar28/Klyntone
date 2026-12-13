[English](../en/03-Recording-and-MIDI.md) · [Français](../fr/03-Recording-and-MIDI.md) · **Español** · [中文 (简体)](../zh/03-Recording-and-MIDI.md)

# 3. Grabación y MIDI

Puedes grabar voz o instrumentos reales con tu micrófono o interfaz de audio, y también crear música con instrumentos virtuales usando un teclado MIDI o el teclado de tu computadora.

## Grabar audio paso a paso

1. **Configura tu entrada**: abre **Archivo → Configuración…** (o usa `Ctrl+K` y busca `Configuración`) y entra en **Audio**. Selecciona tu dispositivo de **Entrada**, elige **1 (mono)** para un micrófono o **2 (estéreo)** para una línea estéreo, y activa **Monitoreo** si deseas escucharte mientras grabas.
2. **Prepara la pista**: crea o selecciona una **Pista de audio** y haz clic en el botón **Armar** en su encabezado (o en el menú contextual de la pista).
3. **Graba**: coloca el cabezal donde quieras empezar y haz clic en el botón **Grabar** de la barra de transporte. Cuando termines, haz clic en **Detener grabación** o pulsa `Espacio`.

Klyntone graba en formato WAV de alta precisión (32-bit float) y permite ajustar la compensación de latencia desde la configuración de audio si notas un pequeño desfase.

![Pista de audio armada y grabación en curso en la línea de tiempo](../../screenshots/f2-recording.png)
*Grabación de audio en una pista armada con monitoreo de nivel en la línea de tiempo.*

## Pistas de instrumento y teclado MIDI

1. Pulsa **`Ctrl+T`** y elige **Pista de instrumento**.
2. Asigna un instrumento virtual en la pestaña **Plugins** (por ejemplo, **Klyntone NOCTYRA**, **Klyntone Fracture** o **Klyntone Orchestra**).
3. Si tienes un controlador MIDI USB conectado, selecciónalo en **Configuración → MIDI → Entrada MIDI**.

### Tocar con el teclado de la computadora

¿No tienes un teclado MIDI a mano? Activa el botón **Teclado MIDI** en la barra superior (o desde **Ver → Teclado MIDI de computadora**):

- Usa las filas de teclas **`Z / S / X…`** y **`Q / 2 / W…`** para tocar notas musicales.
- Pulsa **`[`** para bajar una octava y **`]`** para subir una octava.
- Puedes ver el piano en pantalla en la pestaña **Teclado**.

## Editar notas en el Piano roll

Para escribir o corregir notas MIDI, añade un clip MIDI (**Pista → Añadir clip MIDI**) y haz doble clic sobre él (o haz clic derecho → **Abrir piano roll**).

- **Herramientas**: elige **Lápiz** para dibujar notas (haz clic para añadir y arrastra el borde derecho para cambiar la duración), **Seleccionar** para mover o copiar notas, o **Borrar** para eliminarlas.
- **Cuantizar**: haz clic en **Cuantizar** para alinear automáticamente el inicio y la duración de las notas a la cuadrícula rítmica.
- **Zoom y navegación**: mantén **`Ctrl+Shift`** y gira la rueda del ratón sobre la cuadrícula para hacer zoom vertical. Usa **Ajustar rango** para encuadrar todas las notas y marca **Seguir** si quieres que la vista avance junto con el cabezal.
- **Acoplar o flotar**: puedes mantener el Piano roll acoplado en la parte inferior o abrirlo como ventana flotante.

![Editor Piano roll acoplado en la parte inferior de la ventana](../../screenshots/piano-roll-dock.png)
*Piano roll acoplado en la parte inferior para dibujar, mover y cuantizar notas MIDI.*

---

[← Anterior: Línea de tiempo de audio y video](02-Audio-and-Video-Timeline.md) · [Inicio de la Wiki](Home.md) · [Siguiente: Mezclador, efectos y plugins →](04-Mixer-Effects-and-Plugins.md) · [Volver al README en español](../../i18n/README.es.md)
