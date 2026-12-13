[English](../en/05-Sample-Editor.md) · [Français](../fr/05-Sample-Editor.md) · **Español** · [中文 (简体)](../zh/05-Sample-Editor.md)

# 5. Editor de muestras

El **Editor de muestras** te permite editar y reparar directamente la forma de onda de un clip de audio (quitar ruido de fondo, igualar el volumen, recortar silencios o cambiar la velocidad y el tono).

![Editor de muestras de Klyntone mostrando la forma de onda y las herramientas de edición](../../screenshots/ui-redesign/sample-editor-after.png)
*Editor de muestras con la forma de onda del clip y las herramientas de limpieza, dinámica y tono.*

> [!NOTE]
> **Edición segura:** Klyntone nunca sobrescribe tu archivo original en el disco. Al confirmar con **Aplicar cambios**, genera una **nueva versión del audio** para ese clip, y siempre puedes usar **Deshacer** / **Rehacer** dentro del editor.

## Cómo abrirlo

1. Haz clic en un clip de audio en la línea de tiempo para seleccionarlo.
2. Abre **Editar → Editor de muestra…** (o pulsa `Ctrl+K` y busca `Editor de muestra`).

## Seleccionar y navegar

- **Seleccionar un tramo**: haz clic y arrastra con el ratón sobre la forma de onda para elegir una parte específica. Si no seleccionas nada, los procesos se aplicarán a **Todo el clip** según el selector superior (**Selección o todo** / **Todo el clip**).
- **Cortar, copiar, pegar y eliminar**: usa los botones **Cortar**, **Copiar**, **Pegar** y **Eliminar** en la barra superior del editor para quitar pausas largas, respiraciones o errores.

## Herramientas disponibles

### Volumen y dinámica
- **Normalizar**: sube el volumen máximo del clip de manera uniforme sin distorsionar.
- **Amplificar**: sube o baja la ganancia en decibelios (dB).
- **Sonoridad**: ajusta el volumen percibido al estándar profesional EBU R128 (LUFS), muy útil para pódcast y videos de YouTube.
- **Compresor**: reduce la diferencia entre las partes más fuertes y las más suaves.
- **Puerta**: atenúa el sonido cuando cae por debajo de cierto umbral (ideal para silenciar pausas entre frases).

### Limpieza y reparación
- **Reducir ruido**: selecciona primero un fragmento de unos **0,5 segundos** donde solo se oiga el ruido de fondo (por ejemplo, el zumbido del aire o de la habitación), ajusta la fuerza y pulsa **Aplicar reducción**.
- **De-hum**: elimina zumbidos eléctricos constantes (50/60 Hz).
- **De-click**: reduce clics o chasquidos breves en grabaciones de voz.
- **Quitar DC**: centra la forma de onda si está desplazada verticalmente.

### Tono, tiempo y efectos
- **EQ**: ecualizador sencillo de **Graves**, **Medios** y **Agudos** para dar cuerpo o brillo.
- **Tiempo/Tono**: cambia la duración (**Time-stretch**) sin alterar el tono, o sube/baja el **Tono** en semitonos sin cambiar la velocidad.
- **Fundido entrada / Fundido salida**: suaviza el comienzo o el final de la selección.
- **Reversa** e **Invertir**: reproduce el audio al revés o invierte su polaridad.

Cuando estés satisfecho con el resultado, haz clic en **Aplicar cambios** para actualizar el clip en tu línea de tiempo.

---

[← Anterior: Mezclador, efectos y plugins](04-Mixer-Effects-and-Plugins.md) · [Inicio de la Wiki](Home.md) · [Siguiente: Exportación y atajos →](06-Export-and-Shortcuts.md) · [Volver al README en español](../../i18n/README.es.md)
