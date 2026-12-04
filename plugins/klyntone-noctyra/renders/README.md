# Renders de escucha — Klyntone NOCTYRA v0.5.0

Renders offline de 15 segundos para auditar el pack cinematográfico y el
arpegiador con oído, no solo con tests. Son **audio original generado por el
DSP de NOCTYRA**: no contienen samples, melodías, presets ni grabaciones de
terceros. El banco aplicado es `presets/presets.json` (50 presets × 132 IDs).

## Archivos

Todos son WAV **PCM 16-bit, 48 kHz, estéreo**, 15.00 s (720 000 frames),
generados sin normalización agresiva ni dither. El peak y el RMS se miden sobre
el buffer float antes de cuantizar a 16-bit.

| Archivo | Preset | Banco | Duración | Peak | RMS | Gesto |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `41_atomic_brass.wav` | Atomic Brass | 41 | 15 s | −6.96 dBFS (0.449) | −20.30 dBFS (0.0966) | Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s |
| `42_basalt_brass.wav` | Basalt Brass | 42 | 15 s | −8.45 dBFS (0.378) | −20.86 dBFS (0.0905) | Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s |
| `43_carbon_fanfare.wav` | Carbon Fanfare | 43 | 15 s | −8.36 dBFS (0.382) | −19.14 dBFS (0.1104) | Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s |
| `45_aether_bloom.wav` | Aether Bloom | 45 | 15 s | −11.74 dBFS (0.259) | −26.15 dBFS (0.0492) | Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s |
| `49_signal_ash.wav` | Signal Ash | 49 | 15 s | −8.89 dBFS (0.359) | −22.85 dBFS (0.0721) | Acorde C3/E3/G3/C4 sostenido 10 s; release + reverb 5 s |
| `31_circuit_ladder_arp.wav` | Circuit Ladder | 31 | 15 s | −14.34 dBFS (0.192) | −25.72 dBFS (0.0518) | Acorde C3/E3/G3/C4 mantenido; arp 1/16, 2 octavas, 120 BPM |

**Validación:** los seis archivos tienen peak ≤ 1.0 (máximo 0.449), ningún
sample no finito y ninguna cola muda. El render aplica el preset por el mismo
camino que el editor (`preview_normalized` + `_internal_set_normalized_value`),
incluye el reverb global del preset y usa el tempo de host por defecto
(120 BPM) para el arpegiador.

> Nota de numeración: el brief menciona “Aether Bloom (46)”, pero en este banco
> Aether Bloom es el preset **45**; el 46 es Obsidian Choir. Se renderizó Aether
> Bloom por nombre.

## Cómo escuchar

```sh
cd plugins/klyntone-noctyra/renders

# PipeWire/PulseAudio
paplay 41_atomic_brass.wav

# ALSA directo
aplay -D default 41_atomic_brass.wav

# ffmpeg / mpv
ffplay -autoexit 41_atomic_brass.wav
mpv 41_atomic_brass.wav
```

También se pueden arrastrar a Klyntone, Reaper, Ardour o cualquier reproductor.
Para comparar el carácter: Atomic Brass y Basalt Brass son el mismo acorde con
distinto peso de unison/filtro; Carbon Fanfare tiene un ataque más rápido;
Aether Bloom es el lado pad; Signal Ash es la textura más sucia; Circuit Ladder
muestra el arp con el acorde mantenido.

## Cómo regenerar

El generador vive en `tests/render_presets.rs` y está ignorado por defecto
porque escribe archivos y tarda ~30 s:

```sh
cd plugins/klyntone-noctyra
cargo test --release --test render_presets -- --ignored --nocapture
```

El mismo test imprime la tabla de peak/RMS. El perfil de CPU se corre aparte:

```sh
cargo test --release --test render_presets cpu_profile_atomic_brass_eight_notes \
  -- --ignored --nocapture
```

## CPU de referencia

Atomic Brass con **8 notas simultáneas × 5 unison, 2× oversampling, LPF 24 dB**,
48 kHz, bloque 512, una sesión de 5 s por pasada (3 pasadas):

| Métrica | Resultado |
| --- | ---: |
| Mejor pasada | **47.38 %** de un núcleo |
| Mediana | **47.76 %** de un núcleo |
| Peor pasada | **49.37 %** de un núcleo |

Queda por debajo del umbral de riesgo del 90 %. Es una cifra de una máquina de
desarrollo; el test de CPU del motor sigue fallando si el caso deja de ser
realtime (< 100 %).
