# Fracture — Sound design reference

| Campo | Valor |
| --- | --- |
| Producto | Klyntone Fracture |
| Documento | Referencia de diseño de sonido |
| Versión de referencia | v0.2.1 (baseline `814f645`) |
| Estado | Diseño, no implementación |
| Alcance | Recetas por capa, cadena de señal, curvas de control, presets, diagnóstico y detección de modo genérico |
| Documento hermano | `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` |

## 0. Cómo usar este documento

Este documento traduce la identidad de
`TEMPORAL_FRACTURE_SONIC_IDENTITY.md` a decisiones de diseño de sonido. No es
código, no es una spec de parámetros host y no autoriza cambios en el plugin.
Los valores son **conceptuales**: sirven para prototipar, comparar y validar, no
para copiarlos a ciegas en un preset final.

### 0.1 Convenciones

| Símbolo | Significado |
| --- | --- |
| `f0` | Frecuencia fundamental de la nota |
| `st` | Semitonos |
| `ct` | Cents |
| `ms`, `s` | Milisegundos, segundos |
| `dBFS` | dB relativo a full scale |
| `dB rel.` | dB relativo al pico del gesto |
| `Q` | Factor de calidad del resonador |
| `T60` | Tiempo de caída a −60 dB |
| `IOI` | Intervalo entre onsets |
| `CV` | Coeficiente de variación |
| `L/R` | Canales izquierdo/derecho |
| `M/S` | Mid/side |

### 0.2 Reglas de originalidad y seguridad

- Sin samples, sin IRs, sin wavetables grabadas, sin audio embebido.
- Sin melodías, riffs, leitmotifs ni citas de la referencia.
- Sin nombres de películas, artistas, compositores o marcas.
- Sin extractos de la referencia en presets, demos o tests distribuidos.
- Todo el material se sintetiza; las recetas describen **procesos**, no
  grabaciones.

### 0.3 Qué debe producir una receta

Cada receta debe declarar:

1. intención perceptual;
2. etapa y capas activas;
3. fuentes y ratios;
4. envolventes y filtros;
5. saturación y estéreo;
6. reverb y ducking;
7. objetivo espectral;
8. qué escuchar para aprobar;
9. qué evitar para no caer en el modo genérico.

## 1. Cadena de señal

### 1.1 Cadena completa

```text
                         ┌──────────────────────────────────────────────┐
                         │ EVENT SCHEDULER (C0–C4)                      │
                         │ grid · jitter · fracture · suction · drift   │
                         └───────┬───────────────┬───────────────┬──────┘
                                 │ control       │ control       │ control
                                 ▼               ▼               ▼
 MIDI/MPE ──▶ VOICE ALLOC ──▶ ┌─────────┐   ┌─────────┐   ┌─────────┐
                              │ A       │   │ B       │   │ C       │
                              │ SHATTER │   │ TEARING │   │ SUCTION │
                              └────┬────┘   └────┬────┘   └────┬────┘
                                   │             │             │
             ┌─────────────────────┼─────────────┼─────────────┼──────────┐
             │ DF source ──────────┤             │             │          │
             │  osc + sub + noise  │             │             │          │
             │        │            │             │             │          │
             │        ▼            │             │             │          │
             │   CR modal bank ────┘             │             │          │
             │        │                          │             │          │
             │   PT attack ──────────────────────┘             │          │
             │        │                                        │          │
             │   CA drone ──────────────▶ D DISINTEGRATION ◀────┘          │
             │                              │                             │
             └──────────────────────────────┼─────────────────────────────┘
                                            ▼
                                   ┌─────────────────┐
                                   │ LAYER MIX A/B/C/D│
                                   └────────┬────────┘
                                            ▼
                                   ┌─────────────────┐
                                   │ E IMPACT/SILENCE│
                                   │ ducking + gate  │
                                   └────────┬────────┘
                                            ▼
                                   ┌─────────────────┐
                                   │ VOICE SUM       │
                                   └────────┬────────┘
                                            ▼
                                   ┌─────────────────┐
                                   │ TC TIME STAGE   │
                                   │ delay/freeze    │
                                   └────────┬────────┘
                                            ▼
                                   ┌─────────────────┐
                                   │ CHAIN           │
                                   │ drive/EQ/verb   │
                                   └────────┬────────┘
                                            ▼
                                   ┌─────────────────┐
                                   │ LIMITER/MASTER  │
                                   └─────────────────┘
```

El scheduler es un **plano de control**, no una etapa de audio. Sus eventos
modifican fases, ganancias, frecuencias, filtros y envíos. La señal nunca se
corta y se vuelve a reproducir desde un buffer.

### 1.2 Etapas y responsabilidades

| Etapa | Función | No debe hacer |
| --- | --- | --- |
| **Voice alloc** | Asignar nota, MPE, glide, stealing | Generar timbre |
| **DF** | Fuente digital, sub, ruido, excitación | Ser el stutter |
| **CR** | Cuerpo modal, material, cola | Ser reverb |
| **PT** | Ataque procedural | Ser un loop de granos |
| **CA** | Aire, coro, drone | Llenar todo el espectro |
| **A/B/C/D** | Funciones perceptuales | Competir por la misma banda |
| **E** | Impacto, silencio, ducking | Ser un gate rítmico |
| **TC** | Tiempo, freeze, difusión | Ser un sampler |
| **Chain** | Mezcla, espacio, limpieza | Tapar la identidad |
| **Limiter** | Seguridad y headroom | Ser un efecto creativo |

### 1.3 Puntos de inserción por capa

| Capa | Entra después de | Sale hacia | Control principal |
| --- | --- | --- | --- |
| A Temporal Shatter | DF/PT (fuente viva) | Bus A + excitación de B | SHATTER |
| B Metallic Tearing | CR + DF fold | Bus B + envío a D | METALLIC/TEARING |
| C Spatial Suction | Sub de DF + ruido | Bus C + ducking de E | SUCTION |
| D Spectral Disintegration | B + CA | Bus D + TC | COLLAPSE/EVOLUTION |
| E Impact/Silence | Bus A/B/C/D | Bus master + TC | VOID |

### 1.4 Gain staging

| Punto | Objetivo | Nota |
| --- | --- | --- |
| A pico | −18 dBFS | Eventos cortos; no dominar RMS |
| B pico | −12 dBFS | Cuerpo metálico; cuidar 2–8 kHz |
| C sub | −9 dBFS | Mono; limitar con HP en A/B/D |
| D RMS | −24 dBFS | Capa de fondo; no tapar A/B |
| E impacto | −3 a 0 dBFS | Único pico permitido |
| Suma de voz | −9 a −6 dBFS | Antes de TC |
| TC wet | −12 a −6 dBFS | No subir el dry |
| Master | −1 dBFS true peak | Limiter siempre activo |

El sub no se normaliza con el resto. Si el gesto tiene un impacto de 0 dBFS y un
sub de −9 dBFS, el oyente siente el sub; si el sub está a 0 dBFS, el limiter
come el impacto y el gesto pierde dinámica.

### 1.5 Separación espectral

| Banda | Dueño principal | Dueño secundario | Carve | Ducking |
| --- | --- | --- | --- | --- |
| 20–60 Hz | C | E | A/B/D high-pass 60 Hz | E −6 dB |
| 60–250 Hz | C | B | A high-pass 120 Hz | E −6 dB |
| 250 Hz–2 kHz | B | D | A carve −3 dB en 800 Hz | E −9 dB |
| 2–8 kHz | B | A | D carve −4 dB en 4 kHz | A −3 dB cuando B domina |
| 8–20 kHz | A | D | B low-pass 14 kHz en Collapse | E −12 dB |

Reglas:

- A y B pueden coexistir en 2–8 kHz, pero A debe ser transitorio y B sostenido.
- D nunca compite con B en el mismo centro; se mueve ±2 octavas.
- C no tiene componentes por encima de 250 Hz salvo el aire de succión.
- El high-mid se controla con damping dinámico, no con un EQ estático.

### 1.6 Matriz de ducking

| Fuente | Destino | Profundidad | Ataque | Release | Condición |
| --- | --- | ---: | ---: | ---: | --- |
| E impacto | A/B/C/D | −18 a −30 dB | 0,5–2 ms | 80–400 ms | Siempre |
| E silencio | A/B/C/D | −30 a −60 dB | 5–40 ms | 0,3–3 s | VOID > 0,4 |
| C succión | B/D | −6 dB | 50–200 ms | 0,5–2 s | Antes del pico |
| A burst | D | −3 dB | 1–5 ms | 40–150 ms | D activo |
| B tearing | A | −3 dB | 5–20 ms | 30–120 ms | B domina |
| TC freeze | Chain reverb | −6 a −12 dB | 20–100 ms | 0,5–2 s | Freeze activo |

El ducking no es una sidechain de compresor genérica: es una **escritura de
ganancia por evento**, con forma y duración. La diferencia se oye en el release:
un compresor bombea; un evento respira.

### 1.7 El silencio como instrumento

```text
nivel
 0 dB ┤        █
      │       ███
−12   ┤      █████
      │     ███████
−24   ┤    █████████
      │   ███████████
−48   ┤  █████████████
−60   ┤ ███████████████         ██████
      └──────────────────────────────────▶ t
        ataque   cuerpo   silencio   bloom
```

Un silencio de Fracture tiene cuatro partes:

1. **Corte:** 0,5–20 ms para que no haya click.
2. **Hold:** 40–600 ms; el oyente espera.
3. **Release:** 0,3–3 s; la reverb vuelve o no.
4. **Bloom:** 0,5–4 s; la materia se recompone.

Si el silencio es solo un fader a cero, suena a mute. Si tiene corte, hold,
release y bloom, suena a vacío.

## 2. Capa A — Temporal Shatter: recetas

### 2.1 Objetivo

Producir micro-eventos con altura, no clicks sin cuerpo. A debe ser **seca,
corta y variable**. Su belleza está en la diferencia entre un evento y el
siguiente.

### 2.2 Banco de fuentes

| Fuente | Ratio / ajuste | Uso | Nota |
| --- | --- | --- | --- |
| **FM/PM par** | Carrier `f0`, modulador `1,41`, `1,73`, `2,37`; índice 0,5–6 | Ataque con pitch | Ratios no enteros para evitar armonía |
| **Additive** | 6–12 parciales `[1, 2.03, 3.17, 4.41, 5.83, 7.29]`; amplitud `1/n^0.8` | Vidrio, hielo | Fase aleatoria por evento |
| **Modal** | 4–8 BP en 1,2–8 kHz; Q 40–400; T60 8–60 ms | Chispa con cuerpo | Excitación corta |
| **Noise** | Blanco/rosa; BP 1–8 kHz; Q 0,7–2 | Aire, descarga | 0,5–6 ms |
| **Subharmonics** | `f0/2`, `f0/3`, `f0/5` | Peso escondido | Nivel bajo, no melodía |

### 2.3 Receta A1 — Ice splinter

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | FM/PM + modal | Carrier seno, modulador 1,73 |
| Índice PM | 2,5 → 0,5 en 6 ms | Ataque brillante, decay rápido |
| Duración | 4–18 ms | Micro-pulso |
| Envolvente | A 0,3 ms; D 6–14 ms; sin sustain | Exponencial |
| Filtro | BP 2,5 kHz, Q 2; barrido a 1,2 kHz en 8 ms | Vidrio |
| Resonador | 3 modos en 3,1/5,4/8,9 kHz; T60 20 ms | Cuerpo |
| Saturación | `tanh` 6 dB; mix 30 % | Diente, no distorsión |
| Estéreo | Pan por evento ±0,6; Haas 0–4 ms | Discreto |
| Reverb | Plate 0,8 s; mix 8 % | Solo aire |
| Nivel | −18 dBFS pico | No domina |

**Escuchar:** “un trozo de hielo que se rompe y tiene una nota”. Si suena a
click de metrónomo, falta cuerpo; si suena a campana, sobra cola.

### 2.4 Receta A2 — Static discharge

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | Ruido blanco + BP | Sin pitch fijo |
| BP | 4–9 kHz; Q 0,8 | Chispa |
| Duración | 2–8 ms | Muy corto |
| Envolvente | A 0,2 ms; D 3–6 ms | Impulso |
| Saturación | 12 dB; mix 50 % | Electricidad |
| Estéreo | Pan aleatorio ±0,8; width 0,4 | Evento puntual |
| Reverb | Ninguna o 0,3 s | No lavar |
| Nivel | −20 dBFS | Detalle |

**Escuchar:** “una descarga en el aire”. Si suena a hi-hat, el BP está demasiado
bajo; si suena a ruido blanco, falta Q.

### 2.5 Receta A3 — Glass rain

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | Additive 10 parciales | Inarmónico |
| Ratios | 1, 2.03, 3.17, 4.41, 5.83, 7.29, 9.11, 11.3 | Vidrio |
| Amplitud | `1/n^0.8`; fase random | No campana |
| Duración | 8–30 ms | Grano |
| Envolvente | A 0,5 ms; D 10–25 ms | Corto |
| Filtro | HP 800 Hz; LP 12 kHz | Quitar lodo |
| Estéreo | 3 eventos con pan L/C/R | Lluvia |
| Reverb | Plate 1,2 s; mix 12 % | Espacio |
| Nivel | −19 dBFS | Textura |

**Escuchar:** “varios vidrios pequeños, no uno grande”. La variación de pan y de
ratios es lo que evita el machine-gun.

### 2.6 Procesamiento común de A

HP 120–300 Hz; LP 12–16 kHz; transient shaper +3 a +6 dB; saturación 6–12 dB
(mix 20–50 %); pan por evento, width 0,2–0,6; reverb 0,3–1,2 s (mix 5–15 %);
A duckea D −3 dB.

### 2.7 Traducción al motor actual

| Concepto | Implementación actual | Cambio necesario |
| --- | --- | --- |
| FM/PM | `df_fracture` self-PM acotado | Agregar índice y ratio por evento |
| Additive | No existe como banco | Agregar banco de parciales o aproximar con CR |
| Modal | `cr_material`, `cr_decay_s` | Excitación corta y Q alto |
| Noise | `df_noise_level`, `df_noise_color` | BP y envolvente por evento |
| Burst | `pt_character = Shatter` solo note-on | Burst generator continuo |
| Pan | `cr_spread`, `tm_pan_depth` | Pan por evento, no LFO |

## 3. Capa B — Metallic Tearing: recetas

### 3.1 Objetivo

Un material que **tiene pitch pero no está afinado**. Debe sonar a metal bajo
tensión, no a distorsión. La clave es la inarmonicidad dinámica: los parciales
se mueven, no solo cambian de nivel.

### 3.2 Banco de fuentes

| Fuente | Ratio / ajuste | Uso | Nota |
| --- | --- | --- | --- |
| **FM/PM metal** | Carrier `f0`; modulador `2,32`, `2,76`, `4,25`, `6,63`; índice 2–12 | Ataque metálico | Ratios de la tabla de metal |
| **Additive inharmónico** | 8–16 parciales de Metal/Glass; stretch 1,0–1,3 | Cuerpo | Amplitud `1/n^0.7` |
| **Modal** | 8–16 modos; Q 200–3000; T60 0,3–4 s | Resonancia | Excitación corta |
| **Comb noise** | Delay 2–15 ms con damping; feedback 0,2–0,6 | Raspado | Pitch por delay |
| **Subharmonics** | `f0/3`, `f0/4` | Growl | Nivel bajo |

### 3.3 Receta B1 — Torn steel

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | FM/PM metal + CR | Carrier `f0`, modulador 2,76 |
| Índice PM | 8 → 3 en 80 ms; LFO 8–24 Hz ±1,5 | Inestable |
| Ratios CR | Metal `[1, 2.32, 4.25, 6.63, 9.38…]` | Inarmónico |
| Inharmonicidad | 0,45–0,75 | Metal |
| T60 | 0,8–2,5 s | Cuerpo |
| Q | 400–2000 | Resonante |
| Envolvente | A 2–8 ms; D 0,4–1,2 s; sustain 0,3 | No pad |
| Filtro | BP 1,2–8 kHz; Q 1,5; barrido ±1 octava | Desgarro |
| Saturación | Wavefold 1,2× + `tanh` 10 dB; mix 40 % | Diente |
| Estéreo | Pares L, impares R; width 0,8 | Ancho |
| Reverb | Plate 1,8 s; mix 18 % | Espacio |
| Nivel | −12 dBFS | Cuerpo |

**Escuchar:** “una viga de metal que se dobla y vuelve”. Si suena a guitarra
distorsionada, falta movimiento de parciales; si suena a ruido, falta pitch.

### 3.4 Receta B2 — Strained glass

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | Additive Glass + modal | Vidrio |
| Ratios | `[1, 2.76, 5.40, 8.93, 13.34]` | Glass |
| Inharmonicidad | 0,7–0,95 | Muy inarmónico |
| T60 | 0,4–1,5 s | Corto |
| Q | 800–4000 | Agudo |
| Envolvente | A 1–4 ms; D 0,3–0,8 s | Frágil |
| Filtro | HP 1,5 kHz; LP 14 kHz | Brillante |
| Saturación | 6 dB; mix 25 % | Diente |
| Estéreo | Width 0,9; decorrelación 3–8 ms | Vidrio |
| Reverb | Plate 2,2 s; mix 22 % | Catedral |
| Nivel | −14 dBFS | Brillo |

**Escuchar:** “vidrio que se agrieta, no que se rompe”. Si duele en 4–6 kHz,
bajar Q o damping.

### 3.5 Receta B3 — Iron scream

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | FM/PM con feedback + subharmónico | Grito |
| Ratio | 3,93; índice 10–16 | Duro |
| Feedback | 0,15–0,3 | Sucio |
| Subharmónico | `f0/3`, nivel 0,2 | Pecho |
| Envolvente | A 8–20 ms; D 0,6–2 s | Sostenido |
| Filtro | BP 800 Hz–6 kHz; Q 2 | Formante |
| Saturación | 14–20 dB; mix 50 % | Rabia |
| Estéreo | Width 0,7; mid mono | No perder centro |
| Reverb | Hall 2,5 s; mix 20 % | Profundidad |
| Nivel | −13 dBFS | Presencia |

**Escuchar:** “metal con voz”, no “voz con metal”. El subharmónico da cuerpo; el
FM da el grito.

### 3.6 Procesamiento común de B

HP 120–200 Hz; LP dinámico 10–14 kHz (baja en Collapse); −3 dB en 4 kHz si A
está activo; wavefold + tanh 8–16 dB; pares/impares, width 0,6–1,0; reverb
1,5–2,5 s (mix 15–25 %); B duckea A −3 dB cuando domina.

## 4. Capa C — Spatial Suction: recetas

### 4.1 Objetivo

Hacer que el oyente sienta que el sonido **cae hacia adentro**. No es un riser:
el pitch baja, el estéreo se cierra, el aire se convierte en succión y el gesto
termina en un hueco.

### 4.2 Componentes

| Componente | Rango | Función |
| --- | --- | --- |
| Sub | 28–55 Hz | Presión |
| Pitch envelope | 60→28 Hz en 0,4–2,5 s | Caída |
| Reverse swell | 0,3–3 s; BP 200 Hz→8 kHz | Inhala |
| Noise suction | Ruido rosa + BP descendente | Aire |
| Comb | Delay 3–20 ms; feedback 0,2–0,5 | Vórtice |
| Width | 1,0→0,05 en el pico; 0,8–1,2 después | Implosión |
| Reverb | Hall 4–8 s; predelay 40–120 ms | Espacio |
| Ducking | −6 dB a B/D antes del pico | Enfoque |

### 4.3 Receta C1 — Gravity well

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Sub | Seno 55→30 Hz en 1,6 s | Caída |
| Saturación sub | `tanh` 8 dB | Armónicos 60–120 Hz |
| Reverse swell | Ruido rosa; BP 300 Hz→6 kHz; 1,2 s | Inhala |
| Amplitud swell | Exponencial, no lineal | Llega al pico y cae |
| Width | 0,9→0,05 en 0,2 s; 0,05→0,9 en 0,8 s | Implosión |
| Reverb | Hall 6 s; predelay 80 ms; mix 30 % | Peso |
| Impacto | E a −3 dBFS; silencio 250 ms | Destino |
| Nivel | Sub −6 dBFS; swell −12 dBFS | Balance |

**Escuchar:** “el aire se va y el suelo se abre”. Si el pitch no baja, es un
riser; si el estéreo no se cierra, es un pad.

### 4.4 Receta C2 — Reverse inhale

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | CA + ruido | Aire |
| Reverse | Envolvente 2,5 s; ataque exponencial | Inhala |
| Formante | 300→2,5 kHz | Boca |
| Comb | 8 ms; feedback 0,35 | Vórtice |
| Width | 0,2→1,0 | Apertura |
| Reverb | Hall 8 s; mix 35 % | Vacío |
| Silencio | 400 ms después | Corte |
| Nivel | −14 dBFS | Fondo |

**Escuchar:** “una respiración al revés, enorme”. Si suena a white-noise sweep,
faltan formantes y comb.

### 4.5 Procesamiento común de C

Sub mono < 120 Hz con HP 20 Hz; saturación 8–12 dB (mix 30–50 %); estéreo se
cierra en el pico y se abre después; reverb con predelay 40–120 ms; C duckea
B/D −6 dB; limiter y DC block por seguridad.

## 5. Capa D — Spectral Disintegration: recetas

### 5.1 Objetivo

Convertir el evento en **materia que recuerda**, no en reverb. D conserva
parciales pero pierde ritmo. Debe aparecer después de A/B, no durante el ataque.

### 5.2 Componentes

| Componente | Rango | Función |
| --- | --- | --- |
| Freeze espectral | 0,5–8 s | Magnitud congelada |
| Grain | 20–120 ms; overlap 2–8 | Polvo |
| Additive cluster | 24–48 parciales | Coro |
| Noise wash | Rosa; tilt −3 dB/oct | Aire |
| Phase randomization | 20–60 ms por frame | Desintegración |
| Width | 0,8–1,2 | Difuso |
| Reverb | Hall 6–12 s; mix 30–45 % | Espacio |
| Ducking | E −18 dB | Silencio |

### 5.3 Receta D1 — Ash cloud

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | B + CA | Material |
| Freeze | 2–5 s; 40 % magnitud | Memoria |
| Grain | 40–80 ms; overlap 4 | Polvo |
| Pitch scatter | ±0–7 st | Inestable |
| Filtro | LP 8 kHz; HP 300 Hz | Suave |
| Saturación | 4 dB; mix 15 % | Cálido |
| Width | 1,0 | Difuso |
| Reverb | Hall 8 s; mix 40 % | Disolución |
| Nivel | −24 dBFS RMS | Fondo |

**Escuchar:** “ceniza que flota”. Si suena a reverb, el freeze no está
congelando; si suena a ruido, falta pitch.

### 5.4 Receta D2 — Frozen choir

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | CA formantes + CR Glass | Coro |
| Freeze | 4–8 s | Largo |
| Parciales | 24–32; ratios armónicos 1–8 | Coro |
| Detune | ±3–9 ct | Humanidad |
| Formante | A/E/I/O/U lento | Voz |
| Width | 1,1 | Envolvente |
| Reverb | Hall 10 s; mix 45 % | Catedral |
| Nivel | −26 dBFS RMS | Aire |

**Escuchar:** “un coro congelado en vidrio”. Si suena a órgano, faltan formantes;
si suena a pad, falta freeze.

### 5.5 Receta D3 — Dust field

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Fuente | Ruido rosa + granos | Polvo |
| Grain | 20–60 ms; overlap 6 | Denso |
| Pitch | ±12 st; sin escala | Aleatorio |
| Filtro | BP 500 Hz–8 kHz | Aire |
| Width | 1,2 | Muy ancho |
| Reverb | Hall 6 s; mix 35 % | Espacio |
| Nivel | −28 dBFS RMS | Textura |

**Escuchar:** “polvo en el aire”, no “ruido blanco”. La granulación debe tener
movimiento.

### 5.6 Procesamiento común de D

HP 250–300 Hz; LP 8–14 kHz; phase random 20–60 ms; width 0,8–1,2; reverb
6–12 s (mix 30–45 %); E duckea D −18 a −30 dB.

## 6. Capa E — Cinematic Impact / Silence: recetas

### 6.1 Objetivo

Dar forma al contraste. E es la capa que hace que las otras cuatro se puedan
leer. Sin E, todo es una pared; con E, hay historia.

### 6.2 Componentes

| Componente | Rango | Función |
| --- | --- | --- |
| Click | 1–3 ms; 1–8 kHz | Ataque |
| Body | 80–300 ms; 60–250 Hz | Golpe |
| Sub | 30–55 Hz; 0,15–1,2 s | Presión |
| Pitch drop | 1,5× en 80–300 ms | Gravedad |
| Silence | 40–600 ms | Vacío |
| Bloom | 0,5–4 s | Reaparición |
| Ducking | −18 a −60 dB | Contraste |

### 6.3 Receta E1 — Event horizon hit

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Click | 2 ms; BP 3 kHz | Ataque |
| Body | Seno 90→60 Hz; 180 ms | Golpe |
| Sub | Seno 55→30 Hz; 0,8 s | Presión |
| Saturación | `tanh` 10 dB | Audible |
| Silencio | 250 ms; corte 1 ms | Vacío |
| Bloom | Ruido + CA; 2 s | Reaparición |
| Reverb | Hall 6 s; duckeada | Cola |
| Nivel | 0 dBFS pico; limiter −1 | Seguro |

**Escuchar:** “un golpe y después el universo se queda quieto”. Si no hay
silencio, es un kick con reverb.

### 6.4 Receta E2 — Cut to void

| Parámetro | Valor conceptual | Comentario |
| --- | --- | --- |
| Corte | 5 ms | No click |
| Hold | 500 ms | Espera |
| Release | 2 s | Vuelta |
| Reverb | Cortada o −12 dB | Vacío |
| Bloom | 1,5 s; 4–8 kHz | Aire |
| Nivel | −60 dB durante hold | Silencio |

**Escuchar:** “el sonido se apagó y el aire quedó”. Si la reverb sigue igual, no
hay void.

### 6.5 Procesamiento común de E

Sub mono con HP 20 Hz; click con HP 1 kHz; ducking de A/B/C/D; reverb duckeada
o cortada; limiter con ceiling −1 dBFS.

## 7. Curvas de los 11 controles

### 7.1 Convenciones

- Todos los controles son 0–1 salvo los que se indican.
- Los valores de la tabla son **perceptuales**, no voltajes.
- Un control en 0 no debe producir el efecto; en 1, debe ser el máximo musical
  usable, no el máximo absoluto del DSP.
- Los macros pueden tener mesetas; los motores tienen curvas monótonas.

### 7.2 FRACTURE

| Valor | Etapa | Qué se oye | Densidad | Capas |
| ---: | --- | --- | ---: | --- |
| 0,00 | Bypass | Sonido v0.2.1 | Base | Ninguna nueva |
| 0,10 | Instability | Respiración irregular | 1–2/s | A tenue |
| 0,25 | Temporal Distortion | El pulso se adelanta | 3–5/s | A/B |
| 0,50 | Fracture | Rotura clara | 8–12/s | A/B/C |
| 0,70 | Fracture/Collapse | Gravedad | 14–20/s | B/C/D |
| 0,90 | Void | Silencio con forma | 0–2/s | D/E |

```text
stage = smoothstep(0,00, 0,18, x) · 1
      + smoothstep(0,18, 0,42, x) · 2
      + smoothstep(0,42, 0,68, x) · 3
      + smoothstep(0,68, 0,88, x) · 4
      + smoothstep(0,88, 1,00, x) · 5
```

La suma se normaliza; las mesetas evitan que un pequeño movimiento cruce dos
etapas.

### 7.3 SHATTER

| Valor | Qué se oye | Bursts | Pulsos/burst | Nivel A |
| ---: | --- | ---: | ---: | ---: |
| 0,00 | Nada | 0 | 0 | −∞ |
| 0,25 | Chispa ocasional | 1/2 s | 1–2 | −24 dB |
| 0,50 | Vidrio roto | 2/s | 2–4 | −18 dB |
| 0,75 | Ráfaga clara | 4/s | 3–6 | −15 dB |
| 1,00 | Tormenta de vidrio | 6/s | 4–7 | −12 dB |

Curva: `A = 20·log10(x^1.6)`; el máximo se limita con el cupo de high-mid.

### 7.4 DENSITY

| Valor | Factor | Ejemplo base 12/s | Carácter |
| ---: | ---: | ---: | --- |
| 0,00 | 0,50× | 6/s | Casi silencio |
| 0,25 | 0,71× | 8,5/s | Frases |
| 0,50 | 1,00× | 12/s | Base |
| 0,75 | 1,41× | 17/s | Denso |
| 1,00 | 2,00× | 24/s | Muy denso |

Curva: `λ = λ_stage · 2^(2·(x−0,5))`. La etapa puede limitar el máximo a 32/s.

### 7.5 INSTABILITY

| Valor | σ | p_reset | Carácter |
| ---: | ---: | ---: | --- |
| 0,00 | 0,18 | 0,03 | Casi estable |
| 0,25 | 0,34 | 0,17 | Humano |
| 0,50 | 0,51 | 0,31 | Inestable |
| 0,75 | 0,67 | 0,44 | Roto |
| 1,00 | 0,83 | 0,58 | Caos controlado |

Curva lineal con umbral audible en 0,15. Por encima de 0,75, bajar densidad.

### 7.6 METALLIC

| Valor | Material | Inharmonicidad | High-mid |
| ---: | --- | ---: | ---: |
| 0,00 | Madera/orgánico | 0,15 | −18 dB |
| 0,25 | Cuerda | 0,30 | −14 dB |
| 0,50 | Glass | 0,55 | −10 dB |
| 0,75 | Metal | 0,75 | −7 dB |
| 1,00 | Metal tenso | 0,90 | −5 dB |

Curva: mezcla de tablas + `x^1.4` en high-mid. Siempre con damping.

### 7.7 SUCTION

| Valor | Rise | Sub drop | Width pico | Carácter |
| ---: | ---: | ---: | ---: | --- |
| 0,00 | 0 | 0 | 1,0 | Nada |
| 0,25 | 0,5 s | 5 Hz | 0,6 | Sombra |
| 0,50 | 1,0 s | 12 Hz | 0,3 | Caída |
| 0,75 | 2,0 s | 20 Hz | 0,1 | Implosión |
| 1,00 | 3,0 s | 27 Hz | 0,05 | Agujero |

Curva cuadrática; el pico siempre debe tener un destino (impacto o silencio).

### 7.8 TEARING

| Valor | PM index | Phase reset | High-mid | Carácter |
| ---: | ---: | ---: | ---: | --- |
| 0,00 | 0,5 | 0,03 | −12 dB | Limpio |
| 0,25 | 2,0 | 0,15 | −10 dB | Tensión |
| 0,50 | 4,0 | 0,30 | −8 dB | Desgarro |
| 0,75 | 7,0 | 0,45 | −6 dB | Rotura |
| 1,00 | 10,0 | 0,58 | −4 dB | Extremo |

Curva exponencial; a 1,0 exige LP dinámico y cupo de high-mid.

### 7.9 COLLAPSE

| Valor | TC amount | Freeze | Blur | Centro | Carácter |
| ---: | ---: | ---: | ---: | ---: | --- |
| 0,00 | 0,00 | 0 % | 0 % | 3 kHz | Sin colapso |
| 0,25 | 0,25 | 0 % | 20 % | 2,5 kHz | Smear |
| 0,50 | 0,50 | 10 % | 40 % | 2 kHz | Estiramiento |
| 0,75 | 0,75 | 40 % | 65 % | 1,5 kHz | Congelamiento |
| 1,00 | 0,95 | 80 % | 90 % | 1 kHz | Agujero |

Curva S con histéresis; el freeze nunca es total sin recuperación.

### 7.10 EVOLUTION

| Valor | Deriva | Etapa | Carácter |
| ---: | ---: | --- | --- |
| 0,00 | 0 | Fija | Estático |
| 0,25 | 0,01 Hz | Lenta | Respira |
| 0,50 | 0,05 Hz | Neutra | Deriva |
| 0,75 | 0,12 Hz | Media | Cambia |
| 1,00 | 0,20 Hz | Rápida | Inestable |

Curva lineal; por encima de 0,75 la etapa puede no sostenerse.

### 7.11 VOID

| Valor | Silencio | Ducking | Reverb | Carácter |
| ---: | ---: | ---: | ---: | --- |
| 0,00 | 0 % | 0 dB | 20 % | Presente |
| 0,25 | 5 % | −6 dB | 25 % | Aire |
| 0,50 | 12 % | −12 dB | 30 % | Huecos |
| 0,75 | 22 % | −24 dB | 35 % | Vacío |
| 1,00 | 35 % | −48 dB | 40 % | Silencio |

Curva cuadrática; el silencio máximo es 600 ms por evento.

### 7.12 RESONANCE

| Valor | CR level | Decay | Brightness | Carácter |
| ---: | ---: | ---: | ---: | --- |
| 0,00 | 0,20 | 0,5 s | 0,3 | Seco |
| 0,25 | 0,35 | 1,5 s | 0,4 | Cuerpo |
| 0,50 | 0,50 | 3,0 s | 0,5 | Base |
| 0,75 | 0,70 | 6,0 s | 0,65 | Catedral |
| 1,00 | 0,90 | 12,0 s | 0,8 | Enorme |

Curva logarítmica; a 1,0 puede tapar el tiempo si VOID no lo corta.

## 8. Presets y gestos

Los presets son **configuraciones**, no contenido. El banco canónico es
`Init + 10` y vive en
[`TEMPORAL_FRACTURE_PRESET_SPEC.md`](TEMPORAL_FRACTURE_PRESET_SPEC.md) §3: allí
están los 144 valores, los deltas, las capas y los criterios de cada preset. Si
un valor de esta sección difiere, manda el preset spec.

Esta sección documenta **siete recetas de escucha y ajuste** que cubren las
cinco etapas y las capas A–E. Sirven para programar, depurar y comparar; no
reemplazan el banco.

| Receta | Etapa | Capas | Para qué |
| --- | --- | --- | --- |
| 8.1 Temporal Shatter | Fracture | A/B/C | Gesto de firma |
| 8.2 Instability Drift | Instability | A/C | Hesitación y presión |
| 8.3 Shear Line | Temporal Distortion | A/B | Pulso estirado, sin grilla |
| 8.4 Torn Steel | Fracture | B | Tearing metálico puro |
| 8.5 Gravity Well | Collapse | C/D | Sub drop e implosión |
| 8.6 Ash Bloom | Void | D/E | Memoria, polvo y silencio |
| 8.7 Iron Choir | Collapse | B/D | Metal + coro congelado |

### 8.1 Temporal Shatter — firma

| Campo | Valor |
| --- | --- |
| Intención | El gesto de firma: rotura, metal, caída, hueco |
| Etapa | Fracture (0,62) |
| Capas | A 0,70; B 0,75; C 0,45; D 0,25; E 0,20 |
| FRACTURE | 0,62 |
| SHATTER | 0,72 |
| DENSITY | 0,58 |
| INSTABILITY | 0,46 |
| METALLIC | 0,62 |
| SUCTION | 0,35 |
| TEARING | 0,58 |
| COLLAPSE | 0,42 |
| EVOLUTION | 0,50 |
| VOID | 0,28 |
| RESONANCE | 0,55 |

**Objetivo espectral:**

| Banda | Objetivo | Comentario |
| --- | ---: | --- |
| Sub 20–60 | −8 dB | 35 Hz dominante |
| Low-mid 60–250 | −6 dB | Cuerpo |
| Mid 250–2k | −5 dB | Material |
| High-mid 2–8k | −6 dB | Desgarro |
| High 8–20k | −16 dB | Aire |

**Comportamiento temporal:**

- 0–80 ms: shatter de hielo, 3–4 pulsos.
- 80–600 ms: metal que se tensa; pitch ±3 st.
- 0,6–1,6 s: sub drop 55→35 Hz; succión.
- 1,6–2,4 s: gap de 25–40 ms; phase reset.
- 2,4–3,2 s: silencio de 180 ms; reverb duckeada.
- 3,2–6 s: bloom de polvo; D aparece.
- 6–8 s: cola; el gesto se apaga.

**Escuchar:** “se rompió, cayó y quedó un hueco”. **Evitar:** exceso de clicks,
sub ausente, reverb que llena el silencio.

### 8.2 Instability Drift — hesitación

| Campo | Valor |
| --- | --- |
| Intención | Presión y hesitación: el pulso todavía no se rompe, pero algo falla |
| Etapa | Instability (0,12) |
| Capas | A 0,15; B 0,12; C 0,08; D 0,06; E 0,00 |
| FRACTURE | 0,12 |
| SHATTER | 0,18 |
| DENSITY | 0,28 |
| INSTABILITY | 0,30 |
| METALLIC | 0,20 |
| SUCTION | 0,10 |
| TEARING | 0,12 |
| COLLAPSE | 0,08 |
| EVOLUTION | 0,35 |
| VOID | 0,10 |
| RESONANCE | 0,35 |

**Objetivo espectral:** sub −18 dB; low-mid −10 dB; mid −7 dB; high-mid
−12 dB; high −20 dB. Centro 600 Hz–1,5 kHz. El interés está en la microdinámica,
no en el brillo.

**Comportamiento temporal:** eventos escasos (2–5/s), IOI CV 0,30–0,45, jitter
de 8–20 ms, gaps de 20–60 ms. La etapa no se dispara: se insinúa. Cada 2–4 s un
evento “falla” y se recupera.

**Escuchar:** “algo se está por romper, pero todavía no”. **Evitar:** impacto,
densidad alta, reverb que disimule la hesitación.

### 8.3 Shear Line — tiempo estirado

| Campo | Valor |
| --- | --- |
| Intención | El tiempo se estira y se adelanta: pulsos irregulares, filtro que respira |
| Etapa | Temporal Distortion (0,30) |
| Capas | A 0,35; B 0,30; C 0,15; D 0,15; E 0,05 |
| FRACTURE | 0,30 |
| SHATTER | 0,40 |
| DENSITY | 0,62 |
| INSTABILITY | 0,34 |
| METALLIC | 0,30 |
| SUCTION | 0,12 |
| TEARING | 0,28 |
| COLLAPSE | 0,18 |
| EVOLUTION | 0,45 |
| VOID | 0,12 |
| RESONANCE | 0,30 |

**Objetivo espectral:** sub −14 dB; low-mid −8 dB; mid −6 dB; high-mid −8 dB;
high −14 dB. Centro 1–4 kHz, con movimiento de 200–800 ms.

**Comportamiento temporal:** IOI CV 0,35–0,55; eventos de 4–12/s; ningún
intervalo se repite exacto. La fase se adelanta 10–30 ms y se recupera en
200–600 ms. Sin 1/16, sin arpegio, sin LFO de cutoff cuadrado.

**Escuchar:** “el pulso se estira como una cinta”. **Evitar:** grid audible,
notas con altura fija, gate periódico.

### 8.4 Torn Steel — metal bajo tensión

| Campo | Valor |
| --- | --- |
| Intención | Metal que se dobla y se rompe: pitch inestable, parciales inarmónicos |
| Etapa | Fracture (0,55) |
| Capas | A 0,30; B 0,85; C 0,20; D 0,20; E 0,10 |
| FRACTURE | 0,55 |
| SHATTER | 0,35 |
| DENSITY | 0,50 |
| INSTABILITY | 0,42 |
| METALLIC | 0,82 |
| SUCTION | 0,18 |
| TEARING | 0,78 |
| COLLAPSE | 0,25 |
| EVOLUTION | 0,40 |
| VOID | 0,10 |
| RESONANCE | 0,62 |

**Objetivo espectral:** sub −12 dB; low-mid −4 dB; mid −5 dB; high-mid −3 dB;
high −10 dB. Centro 2–8 kHz; parciales entre 1,37 y 2,41× la fundamental.

**Comportamiento temporal:** pitch bend de ±5 st en 80–400 ms; los parciales
se mueven en direcciones opuestas; la energía alta sube antes del gap y cae
después. Sin bitcrush, sin distorsión de guitarra.

**Escuchar:** “una placa de acero que se dobla hasta romperse”. **Evitar:**
aliasing 8-bit, saturación estática, metal genérico.

### 8.5 Gravity Well — sub drop e implosión

| Campo | Valor |
| --- | --- |
| Intención | Caída lenta hacia adentro: sub drop, width que se cierra, implosión |
| Etapa | Collapse (0,74) |
| Capas | A 0,18; B 0,38; C 0,90; D 0,65; E 0,55 |
| FRACTURE | 0,74 |
| SHATTER | 0,20 |
| DENSITY | 0,38 |
| INSTABILITY | 0,50 |
| METALLIC | 0,45 |
| SUCTION | 0,85 |
| TEARING | 0,30 |
| COLLAPSE | 0,68 |
| EVOLUTION | 0,55 |
| VOID | 0,40 |
| RESONANCE | 0,68 |

**Objetivo espectral:** sub −4 dB en 28–40 Hz; low-mid −7 dB; mid −10 dB;
high-mid −14 dB; high −20 dB. El centro baja de 1,5 kHz a 400 Hz; el width cae
de 1,0 a 0,1 y vuelve a 0,7 después del hueco.

**Comportamiento temporal:** sub drop no lineal de 55→28 Hz en 1,5–3 s; el
aire se estrecha; un silencio de 250–400 ms; la reverb se corta antes del
silencio. Sin riser de ruido, sin sweep lineal.

**Escuchar:** “el suelo se abre y el aire entra”. **Evitar:** riser de festival,
sub estático, reverb constante.

### 8.6 Ash Bloom — memoria y vacío

| Campo | Valor |
| --- | --- |
| Intención | Lo que queda después del evento: polvo, freeze y memoria |
| Etapa | Void (0,90) |
| Capas | A 0,08; B 0,18; C 0,15; D 0,85; E 0,70 |
| FRACTURE | 0,90 |
| SHATTER | 0,12 |
| DENSITY | 0,18 |
| INSTABILITY | 0,38 |
| METALLIC | 0,25 |
| SUCTION | 0,20 |
| TEARING | 0,15 |
| COLLAPSE | 0,55 |
| EVOLUTION | 0,62 |
| VOID | 0,78 |
| RESONANCE | 0,55 |

**Objetivo espectral:** sub −12 dB; low-mid −10 dB; mid −6 dB; high-mid −8 dB;
high −6 dB (polvo 4–8 kHz). Centro 1–5 kHz. El silencio ocupa 25–35 % de la
ventana de escucha.

**Comportamiento temporal:** freeze de 2–6 s; granos de 3–15 ms con densidad
descendente; la reverb se duckea 12–24 dB durante los gaps; la recuperación es
lenta y no vuelve al estado anterior.

**Escuchar:** “el vacío sigue sonando”. **Evitar:** llenar el silencio con
reverb, pad continuo, densidad alta.

### 8.7 Iron Choir — metal congelado

| Campo | Valor |
| --- | --- |
| Intención | Metal y coro congelado: material inarmónico con formantes y cola que no avanza |
| Etapa | Collapse (0,70) |
| Capas | A 0,12; B 0,65; C 0,30; D 0,70; E 0,35 |
| FRACTURE | 0,70 |
| SHATTER | 0,15 |
| DENSITY | 0,30 |
| INSTABILITY | 0,45 |
| METALLIC | 0,70 |
| SUCTION | 0,30 |
| TEARING | 0,55 |
| COLLAPSE | 0,58 |
| EVOLUTION | 0,50 |
| VOID | 0,30 |
| RESONANCE | 0,75 |

**Objetivo espectral:** sub −10 dB; low-mid −6 dB; mid −4 dB; high-mid −6 dB;
high −14 dB. Formantes A/E/I entre 300 Hz y 2,5 kHz; parciales inarmónicos
hasta 9 kHz; centro 1–2,5 kHz.

**Comportamiento temporal:** freeze de 4–6 s; los formantes se mueven sin que
la fase avance; el metal se rompe en eventos de 20–80 ms; la cola se corta con
VOID. No es un órgano ni un pad.

**Escuchar:** “un coro atrapado en vidrio”. **Evitar:** órgano, pad genérico,
reverb sin freeze.

## 9. Diagnóstico y medición

### 9.1 Setup de medición

- Render offline, 48 kHz, 24-bit, misma semilla y mismo MIDI.
- Analizar con FFT 4096–8192, ventana Hann, overlap 75 %.
- Medir por etapas, no solo el todo.
- Guardar waveform, espectrograma y lista de eventos.
- Comparar siempre contra v0.2.1 y contra un preset genérico de control.

### 9.2 Stutter irregular

| Métrica | Fórmula / método | Objetivo | Lectura |
| --- | --- | --- | --- |
| IOI CV | `σ(IOI)/μ(IOI)` | 0,25–0,70 | Bajo = grilla; alto = caos |
| Allan deviation | Desviación de diferencias de IOI | 5–40 ms | Deriva de reloj |
| Lag-1 autocorr. | `corr(IOI_n, IOI_n+1)` | −0,2 a 0,3 | Sin periodicidad |
| Densidad | Eventos/s en ventanas de 1 s | 6–18/s | Constante = genérico |
| Gap ratio | `sum(gaps)/duración` | 8–35 % | Bajo = pared |
| Reset rate | Resets/s | 0,5–6/s | Alto = ruido |
| Refractory | Mínimo IOI | 6–12 ms | Bajo = solapamiento |

Procedimiento:

1. Detectar onsets con envolvente de energía y umbral −30 dBFS.
2. Exportar tiempos.
3. Calcular IOI, CV, histograma y autocorrelación.
4. Comparar el histograma con una log-normal; si hay un pico estrecho, es
   grilla.
5. Escuchar el segmento con el CV más alto y el más bajo.

### 9.3 Riqueza metálica

| Métrica | Método | Objetivo | Lectura |
| --- | --- | --- | --- |
| Inharmonicidad | Energía de parciales no enteros / total | > 0,35 | Bajo = campana |
| Spectral flatness | Media geométrica / aritmética en 2–8 kHz | 0,2–0,5 | Muy alto = ruido |
| Crest factor | Pico/RMS en dB | 6–14 dB | Bajo = pared |
| Centro espectral | FFT | 2–8 kHz | Alto = fatiga |
| Decay slope | dB/s en 1–8 kHz | −20 a −80 dB/s | Plano = estático |
| Odd/even | Energía impar/par | 1,0–2,0 | Muy alto = hueco |
| HNR | Armónico/ruido | 0–10 dB | Bajo = ruido |

**Waveform esperada:** ataques definidos, no una meseta. **Espectrograma
esperado:** parciales que se mueven, no líneas rectas.

### 9.4 Sub

| Métrica | Método | Objetivo | Lectura |
| --- | --- | --- | --- |
| Energía 20–60 Hz | FFT | −6 a −18 dB rel. | Bajo = sin peso |
| Fundamental | Peak picking | 28–55 Hz | Alto = kick |
| Pitch drop | Centro en ventanas | ≥ 20 % | Plano = sin gravedad |
| THD | Armónicos 2–5 | 5–20 % | Bajo = inaudible |
| Correlación < 120 Hz | L/R | > 0,8 | Bajo = fase |
| True peak | Medidor | ≤ −1 dBFS | Alto = clip |

**Sistema pequeño:** el sub debe tener armónicos 60–120 Hz para traducirse. Si
solo hay 30 Hz, en un teléfono no existe.

### 9.5 Desintegración

| Métrica | Método | Objetivo | Lectura |
| --- | --- | --- | --- |
| Spectral flux | `sqrt(Σ(\lvert X_n \rvert−\lvert X_{n−1} \rvert)²)` | 0,1–0,6 | Bajo = estático |
| Spectral entropy | Entropía normalizada | 0,5–0,8 | Bajo = tonal |
| HNR | Armónico/ruido | 0–10 dB | Alto = coro |
| Freeze length | Tiempo sin cambio de magnitud | 0,5–8 s | Largo = congelado |
| Grain rate | Granos/s | 12–50/s | Bajo = reverb |
| Width | Correlación L/R | 0,1–0,5 | Alto = mono |

**Espectrograma esperado:** bandas congeladas con fase que cambia, no una cola
que se apaga.

### 9.6 Dinámica

| Métrica | Método | Objetivo | Lectura |
| --- | --- | --- | --- |
| LUFS integrado | Medidor | −20 a −14 | Alto = comprimido |
| LRA | Medidor | 6–18 LU | Bajo = pared |
| Short-term range | 3 s | 6–20 LU | Bajo = constante |
| Crest | Pico/RMS | 8–20 dB | Bajo = limitado |
| Silence ratio | Muestras < −60 dBFS | 5–30 % | Bajo = sin espacio |
| True peak | Medidor | ≤ −1 dBFS | Alto = clip |

### 9.7 Lectura de waveform y espectrograma

```text
WAVEFORM — identidad buena
 0 dB ┤      █
      │     ███        █
−12   ┤    █████      ███       ██
      │   ███████    █████     ████
−24   ┤  █████████  ███████   ██████
      │ ███████████████████████████████
−60   ┤ █  █   ██  █   ██  █    █   ██
      └────────────────────────────────▶ t
        ataque  cuerpo  gap  impacto  cola

WAVEFORM — genérico
 0 dB ┤ ███████████████████████████████
−12   ┤ ███████████████████████████████
−24   ┤ ███████████████████████████████
−60   ┤ ███████████████████████████████
      └────────────────────────────────▶ t
        pared constante, sin gaps
```

```text
ESPECTROGRAMA — identidad buena
20k ┤        ░░      ░░░
8k  ┤   ░░  ░░░░    ░░░░░      ░░
2k  ┤  ░░░░░░░░░░  ░░░░░░░░   ░░░░
250 ┤ ░░░░░░░░░░░░░░░░░░░░░░░░░░░
60  ┤ ████████████████████████████
20  ┤ ████████████████████████████
    └────────────────────────────────▶ t
      A   B    C     E    D

ESPECTROGRAMA — genérico
20k ┤ ░░░░░░░░░░░░░░░░░░░░░░░░░░░░
8k  ┤ ░░░░░░░░░░░░░░░░░░░░░░░░░░░░
2k  ┤ ░░░░░░░░░░░░░░░░░░░░░░░░░░░░
250 ┤ ░░░░░░░░░░░░░░░░░░░░░░░░░░░░
60  ┤ ████████████████████████████
    └────────────────────────────────▶ t
      pared continua en high-mid
```

### 9.8 Fixtures de diagnóstico

F1 C2 vel 110/8 s (impacto, sub, silencio); F2 acorde/24 s (etapas); F3 120 BPM/16 s (IOI); F4 freeze/12 s; F5 solo E/6 s; F6 16 voces/8 s; F7 mono de F2; F8 30 min (fatiga).

## 10. Detección del modo genérico

### 10.1 Firmas del modo genérico

| Firma | Cómo se detecta | Por qué es genérica | Corrección |
| --- | --- | --- | --- |
| **Grilla 1/16** | IOI CV < 0,15; pico en 125 ms | Es un arpegiador/gate | Subir jitter, log-normal |
| **Gate cuadrado** | Envolvente rectangular | Sidechain/trance | Rampas y gaps asimétricos |
| **Machine-gun** | Eventos idénticos | Fatiga | Variar duración, pitch, pan |
| **Bitcrush** | Espejos espectrales estables | Textura digital | Phase reset + tear |
| **Wobble** | LFO 2–8 Hz en cutoff | Dubstep | Pitch dive no lineal |
| **Noise wash** | Flatness > 0,7 constante | Ruido | Volver a parciales |
| **Pared high-mid** | 4–8 kHz constante | Fatiga | Damping y gaps |
| **Sin sub** | 20–60 Hz < −24 dB | No hay gravedad | Sub drop y saturación |
| **Sin silencio** | Silence ratio < 2 % | No hay contraste | VOID y ducking |
| **Estéreo estático** | Width constante | Decoración | Cerrar/abrir por evento |
| **Reverb-only** | Cola sin freeze | No hay tiempo | Freeze/grano |
| **Demo de features** | Capas todas al mismo nivel | No hay historia | Una domina, una cede |

### 10.2 Checklist de escucha

- [ ] ¿Pulso perdido/recuperado, silencio, sub con drop?
- [ ] ¿Metal inarmónico, freeze real, reverb duckeada?
- [ ] ¿Estéreo se cierra, densidad cambia, high-mid descansa?
- [ ] ¿Se puede describir una historia sin decir “glitch”?

Si hay tres o más “no”, el diseño está en modo genérico.

### 10.3 Movimientos correctivos

| Problema | Movimiento |
| --- | --- |
| Suena a metralleta | Bajar DENSITY, subir INSTABILITY, variar SHATTER |
| Suena a LFO | Bajar periodicidad, desfasar relojes, agregar gaps |
| Suena a reverb | Bajar reverb, subir freeze, duckear E |
| Suena a bitcrush | Bajar drive/fold, subir phase reset, LP 12 kHz |
| Suena a riser | Bajar SUCTION, agregar sub drop y silencio |
| Suena a pared | Subir VOID, bajar capas simultáneas, separar bandas |
| Suena a pad | Agregar A/B, reducir RESONANCE, acortar decay |
| Suena a caos | Subir C0, bajar INSTABILITY, agregar lock |

## 11. Mapa conceptual al motor actual

| Control nuevo | Parámetros actuales que lo alimentan | Nuevo destino | Nota |
| --- | --- | --- | --- |
| FRACTURE | `macro_fracture`, `df_fracture`, `tm_chaos`, `tc_amount` | Etapa + capas A/B/C | No reemplaza los params; los modula |
| SHATTER | `pt_character`, `pt_decay_ms`, `pt_random`, `df_fracture` | Burst generator A | Continuo, no solo note-on |
| DENSITY | `tm_rate_hz`, `tm_division`, `tm_step_count` | Scheduler λ | Log-normal, no step |
| INSTABILITY | `tm_chaos`, `tm2_depth`, `phase_random` | Clocks C1–C4 + reset | Determinista |
| METALLIC | `cr_material`, `cr_inharmonic`, `df_fold`, `chain_eq_high_db` | B + CR | Material dinámico |
| SUCTION | `df_sub_level`, `tc_time`, `tc_pitch_drift`, `reverb_predelay_ms` | C | Sub drop + reverse |
| TEARING | `df_fracture`, `df_fold`, `cr_resonance`, `df_drive` | B + PM/fase | Desgarro, no bitcrush |
| COLLAPSE | `tc_amount`, `tc_freeze`, `tc_blur`, `tc_feedback` | TC + D | Freeze con recuperación |
| EVOLUTION | `ca_evolution`, `tm2_rate_hz`, `tm2_depth` | Etapa + drift | Lento, no LFO |
| VOID | `reverb_mix`, `tc_freeze`, `master_gain`, `pt_level` | E + reverb | Silencio compuesto |
| RESONANCE | `cr_level`, `cr_decay_s`, `cr_brightness`, `cr_excitation` | CR + B/D | Cuerpo, no reverb |

## Apéndice A — Fórmulas de referencia

### A.1 Frecuencia y pitch

```text
f = f_ref · 2^((n − 69)/12)
n = 69 + 12 · log2(f / f_ref)
```

### A.2 Decay y Q

```text
T60 = decay_s
Q = clamp(π · f · T60 / ln(1000), 0,5, 8000)
```

### A.3 Envolvente exponencial

```text
env(t) = exp(−6,9078 · t / T60)
```

### A.4 IOI log-normal

```text
Δ_n = Δ_ref · exp(σ · z_n − σ²/2)
CV = sqrt(exp(σ²) − 1)
```

### A.5 Densidad

```text
λ = 0,5 · 2^(6·DENSITY)
Δ_ref = 1000 / λ
```

### A.6 Sub drop

```text
f_sub(t) = f_end + (f_start − f_end) · exp(−t/τ)
τ = 0,2–1,2 s
```

### A.7 Crest factor

```text
Crest_dB = 20 · log10(peak / rms)
```

### A.8 Spectral flatness

```text
SF = exp(mean(ln(|X(k)|))) / mean(|X(k)|)
```

### A.9 Inharmonicidad

```text
I = 1 − Σ E_parciales_enteros / Σ E_total
```

## Apéndice B — Tablas de conversión

### B.1 dB a ratio

| dB | Ratio |
| ---: | ---: |
| 0 | 1,000 |
| −3 | 0,708 |
| −6 | 0,501 |
| −12 | 0,251 |
| −18 | 0,126 |
| −24 | 0,063 |
| −30 | 0,032 |
| −60 | 0,001 |

## Apéndice C — Schema conceptual de preset

```json
{
  "name": "Temporal Shatter", "schema": 2, "identity_version": 1,
  "stage_hint": "fracture",
  "controls": {
    "id_fracture": 0.62, "id_shatter": 0.72, "id_density": 0.58,
    "id_instability": 0.46, "id_metallic": 0.62, "id_suction": 0.35,
    "id_tearing": 0.58, "id_collapse": 0.42, "id_evolution": 0.50,
    "id_void": 0.28, "id_resonance": 0.55
  },
  "layers": {
    "a_shatter": 0.70, "b_tearing": 0.75, "c_suction": 0.45,
    "d_disintegration": 0.25, "e_impact_silence": 0.20
  },
  "spectral_target": {
    "sub_db": -8, "low_mid_db": -6, "mid_db": -5,
    "high_mid_db": -6, "high_db": -16
  },
  "notes": "Gesto original; sin samples, sin melodía, sin material de terceros."
}
```

El schema es conceptual. No se implementa en este documento. Los valores son
nativos del diseño, no normalizados por el host.

## Apéndice D — Checklist de receta

- [ ] Fuente con pitch y ruido en proporción musical; envolvente no rectangular.
- [ ] Filtro movido por el evento; saturación no como único interés.
- [ ] Estéreo con función; reverb duckeada o cortada; sub mono y audible.
- [ ] High-mid con descanso; silencio o gap; evento distinto del anterior.
- [ ] Gesto descriptible sin “glitch”; sin samples ni melodías de terceros.

## Apéndice E — Trazabilidad

| Fuente | Uso |
| --- | --- |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` | Capas, etapas, controles, criterios |
| `TEMPORAL_FRACTURE_DSP_SPEC.md` | DF/CR/CA/PT/TM/TC/Chain, fórmulas reales |
| `TEMPORAL_FRACTURE_ARCHITECTURE.md` | Contrato de parámetros y macros |
| `TEMPORAL_FRACTURE_PRESET_SPEC.md` | Nombres, categorías, prohibiciones |
| `TEMPORAL_FRACTURE_TEST_PLAN.md` | Métricas y umbrales |
| `TEMPORAL_FRACTURE_RISKS.md` | Glitch genérico, fatiga, mono |
| `plugins/klyntone-fracture/src/dsp/` | Verificación de v0.2.1 |
