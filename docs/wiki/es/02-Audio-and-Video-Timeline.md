[English](../en/02-Audio-and-Video-Timeline.md) · [Français](../fr/02-Audio-and-Video-Timeline.md) · **Español** · [中文 (简体)](../zh/02-Audio-and-Video-Timeline.md)

# 2. Línea de tiempo de audio y video

La línea de tiempo es tu mesa de trabajo principal. Aquí organizas voces, música, efectos de sonido y video sin modificar los archivos originales de tu disco.

## Añadir pistas

Haz clic en el botón **`+`** al pie de los encabezados de pista o pulsa **`Ctrl+T`** (también en el menú **Pista**) para elegir entre:

- **Pista de audio**: para grabaciones, música, voces y efectos en formato WAV, FLAC, MP3, OGG o M4A.
- **Pista de video**: muestra una tira de miniaturas (*filmstrip*) para sincronizar el sonido con la imagen.
- **Pista de instrumento**: para tocar sintetizadores o samplers con clips MIDI.
- **Pista de bus**: para agrupar varias pistas y controlar su volumen o efectos en conjunto.

Haz clic derecho sobre el encabezado de una pista para **Renombrar pista…**, cambiar el **Color de pista**, ajustar su altura (**pequeña**, **media**, **grande**), duplicarla, moverla arriba/abajo o eliminarla.

## Importar audio y video

- Ve a **Archivo → Importar audio…** para cargar archivos WAV, FLAC, MP3, OGG o M4A.
- Ve a **Archivo → Importar video…** para añadir un video. Klyntone cargará la pista de video con su vista previa y extraerá su audio para que puedas editarlo por separado.

## Navegar y hacer zoom

- **Mover el cabezal**: haz clic en la regla superior de tiempo o pulsa `Espacio` para reproducir y pausar.
- **Zoom horizontal**: mantén `Ctrl` y gira la rueda del ratón sobre la línea de tiempo; el zoom se centra donde esté el puntero.
- **Ajustar todo en pantalla**: pulsa **`F`** para encuadrar todo el proyecto en la ventana.

## Editar clips

- **Mover**: arrastra un clip hacia la izquierda, derecha o hacia otra pista compatible. Si está activo **Ajustar a la cuadrícula**, el clip se alineará automáticamente a los tiempos o divisiones.
- **Recortar**: arrastra el borde izquierdo o derecho de un clip para acortarlo o alargarlo.
- **Dividir**: coloca el cabezal donde quieras cortar, selecciona el clip y pulsa **`Ctrl+E`** (**Dividir en el cabezal**).
- **Fundidos (fades)**: arrastra los tiradores en las esquinas superiores del clip para suavizar la entrada o la salida del audio.
- **Eliminar**: selecciona un clip y pulsa **`Supr`**.
- **Deshacer y rehacer**: usa **`Ctrl+Z`** para deshacer y **`Ctrl+Shift+Z`** para rehacer cualquier cambio.

## Automatización de volumen y panorama

Puedes dibujar curvas de automatización directamente sobre las pistas de la línea de tiempo para variar el volumen y el panorama de forma progresiva a lo largo del proyecto.

![Curvas de automatización de volumen y panorama sobre la línea de tiempo](../../screenshots/automation.png)
*Automatización de volumen y panorama en la línea de tiempo para transiciones suaves entre clips.*

## Usar el monitor de video

El monitor de video reproduce la imagen sincronizada con el audio. Desde el menú **Ver** (o con `Ctrl+K`) puedes elegir su posición (**arriba**, **abajo**, **izquierda**, **derecha**) u **Ocultar monitor de video** si solo estás editando sonido. También puedes arrastrar el borde del monitor para cambiar su tamaño.

![Monitor de video integrado junto a la pista de video en la línea de tiempo](../../screenshots/f3-video-preview.png)
*Monitor de video sincronizado con la pista de miniaturas en la línea de tiempo.*

---

[← Anterior: Primer inicio e interfaz](01-First-Launch-and-Interface.md) · [Inicio de la Wiki](Home.md) · [Siguiente: Grabación y MIDI →](03-Recording-and-MIDI.md) · [Volver al README en español](../../i18n/README.es.md)
