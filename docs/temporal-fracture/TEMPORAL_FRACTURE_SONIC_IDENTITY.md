# Fracture — Identidad sonora: cinematic temporal distortion

| Campo | Valor |
| --- | --- |
| Producto | Klyntone Fracture |
| Documento | Identidad sonora objetivo |
| Versión de referencia | v0.2.1 (baseline `814f645`) |
| Estado | Diseño, no implementación |
| Alcance | Identidad perceptual, capas, tiempo, bandas, etapas, algoritmo de stutter, controles, migración y validación |
| Fuera de alcance | Código, cambios de parámetros, cambios de UI, cambios de presets, audio de terceros |

## 0. Propósito, procedencia y límites

Este documento define **qué debe sonar Fracture**, no cómo se implementa. La
implementación actual v0.2.1 se usa como punto de partida y como inventario de
lo que ya existe; ninguna afirmación de este documento autoriza a tocar el
plugin.

### 0.1 Referencia creativa

La referencia es la **descripción pública** de una secuencia cinematográfica de
agujero negro: presión grave, tiempo que se estira, estructura metálica que se
desgarra, implosión y silencio. No se usa el audio, la melodía, la armonía, el
ritmo ni la composición de esa referencia. No se descargan samples. No se
transcribe nada. El resultado debe ser una **identidad original** inspirada en
una idea física y perceptual: la gravedad deformando el tiempo.

Nombres de capas, presets, gestos y controles son originales. Cualquier
coincidencia de nombre con material de terceros es accidental y debe corregirse.

### 0.2 Definición de éxito

Fracture no debe sonar a “un sintetizador con efectos”. Debe sonar a **un
objeto que pierde y recupera el tiempo**:

1. se reconoce una presión física grave antes de reconocer una nota;
2. se escucha una discontinuidad temporal, no solo un timbre raro;
3. hay un momento de desgarro metálico con altura inestable;
4. hay una implosión y un silencio con forma;
5. la cola no es reverb: es memoria del evento.

Si al quitar la reverb el sonido sigue pareciendo “tiempo roto”, la identidad
está funcionando. Si al quitarla queda un pad con LFOs, no.

### 0.3 Reglas duras de esta identidad

| Regla | Implicación |
| --- | --- |
| Tiempo, no textura | El evento temporal debe ser audible sin depender de saturación ni reverb. |
| Irregularidad controlada | La irregularidad es una distribución, no un valor aleatorio por sample. |
| Contraste | Debe haber silencio, impacto y densidad; no una pared constante. |
| Reproducibilidad | Toda irregularidad usa semillas deterministas, no tiempo de pared. |
| Originalidad | Sin samples, sin melodías, sin citas, sin nombres de terceros. |
| Separación espectral | Cada capa tiene una banda y una función; no todas compiten en 2–8 kHz. |
| Mono seguro | El sub y el impacto son mono; el ancho no destruye la suma. |

## 1. Análisis perceptual del target y anti-targets

### 1.1 Target en una frase

> El sonido de un objeto masivo que dobla el tiempo: primero se resiste, luego
> se desgarra, después cae hacia adentro, y al final queda un vacío que sigue
> sonando.

### 1.2 Cinco invariantes perceptuales

| # | Invariante | Qué se escucha | Cómo se prueba |
| --- | --- | --- | --- |
| I1 | **Gravedad** | Presión subgrave que baja de pitch y se siente antes de oírse | Analizar 20–60 Hz; el centro baja ≥ 20 % durante el gesto |
| I2 | **Cizalladura temporal** | El pulso se estira, se adelanta o se pierde; no es un LFO | Medir IOI; CV ≥ 0,25 en etapa Fracture |
| I3 | **Desgarro metálico** | Altura inestable con parciales inarmónicos, no distorsión estática | Inharmonicidad > 0,35; centro 2–8 kHz con crest 6–14 dB |
| I4 | **Implosión** | La energía converge y cae; no es un riser que sube | El centro espectral baja mientras la amplitud sube y luego cae |
| I5 | **Espacio negativo** | El silencio tiene duración y forma; la reverb se corta | Relación de silencio 5–30 % del gesto; ducking ≥ 12 dB |

### 1.3 Descomposición de la referencia pública

La secuencia se describe públicamente como una caída hacia un agujero negro:
primero una masa invisible, luego una distorsión del espacio, después materia
que se estira y se rompe, y finalmente un silencio que pesa. Esa descripción se
traduce a seis comportamientos, no a un sonido concreto:

| Comportamiento | Traducción a Fracture | Capa principal |
| --- | --- | --- |
| Masa invisible | Sub 20–60 Hz con descenso lento y saturación armónica | C |
| Tiempo que se estira | Relojes que derivan, fase que se reinicia, eventos que se separan | A / scheduler |
| Estructura que falla | Parciales inarmónicos, desgarro, pitch que se dobla | B |
| Materia que se comprime | Succión inversa, estrechamiento estéreo, caída de centro | C |
| Vacío | Corte de reverb, silencio, ducking, aire | E |
| Memoria | Freeze espectral, polvo, cola que no avanza | D |

No se copia la secuencia: se abstraen **relaciones perceptuales**. La diferencia
es la misma que entre “una caverna” y una grabación de una caverna.

### 1.4 Anti-targets

| Anti-target | Cómo suena | Por qué falla | Detección | Reemplazo |
| --- | --- | --- | --- | --- |
| **Arpegiador** | Notas en 1/16 con altura fija | Convierte el tiempo en una melodía recognizable | Histograma de pitch con picos discretos y periodicidad exacta | Eventos de banda ancha con pitch disperso, sin escala |
| **Gate cuadrado** | On/off a tempo, 50 % duty | Suena a sidechain/trance, no a tiempo roto | Envolvente rectangular, IOI = división exacta | Envolventes asimétricas, gaps irregulares, rampas 0,3–3 ms |
| **Machine-gun** | 30–60 clicks idénticos por segundo | Fatiga y ausencia de intención | Eventos consecutivos con misma longitud y mismo timbre | Dosis, jitter, variación por evento, refractory |
| **Bitcrusher** | Cuantización, aliasing, sabor 8-bit | Es una textura digital, no una deformación temporal | Armónicos espejo, ruido de cuantización estable | Discontinuidad de fase y desgarro espectral, sin reducir sample rate |
| **Dubstep** | Wobble de cutoff a 1/8 | Ritmo de género, no gravedad | LFO periódico sobre cutoff, 2–8 Hz | Caída de pitch no lineal y formantes que se desplazan |
| **Glitch genérico** | Bleeps, repeats de buffer, stutter de edición | Suena a plugin de glitch, no a un objeto | Repeticiones de buffer idénticas, ritmo de 1/16 | Scheduler multi-reloj con pérdida/recuperación de fase |
| **Braam de trailer** | Acorde de metales estático y enorme | Épica genérica, sin tiempo | Ataque lento, espectro armónico fijo | Sub drop + desgarro + implosión + silencio |
| **Reverb wash** | Cola constante que llena todo | Tapa la identidad y crea fatiga | Energía 2–8 kHz constante, sin gaps | Reverb duckeada, gated, con silencio activo |

### 1.5 La prueba “tiempo, no textura”

Aplicar a cualquier render:

1. **Prueba seca:** bajar reverb y chorus a cero. ¿Sigue habiendo una historia
   temporal? Si no, el gesto depende del espacio.
2. **Prueba de sustitución:** reemplazar mentalmente el sonido por un plugin de
   glitch rítmico. ¿Mejora la claridad? Si sí, el diseño es genérico.
3. **Prueba de descripción:** pedir a alguien que describa lo que oye sin decir
   “ruido”, “glitch” o “raro”. Debe poder decir “se está cayendo”, “se rompió”,
   “se congeló”, “quedó vacío”.
4. **Prueba de silencio:** cortar la reverb en el pico. ¿El silencio es parte
   del gesto o un accidente?

## 2. Modelo de capas A–E

### 2.1 Stack perceptual

```text
                         ┌──────────────────────────────┐
                         │ E  CINEMATIC IMPACT / SILENCE│  ← punctuación
                         └──────────────┬───────────────┘
                                        │ ducking / gate
┌──────────────┐   ┌──────────────┐   ┌─▼──────────────┐   ┌────────────────┐
│ A TEMPORAL   │   │ B METALLIC   │   │ C SPATIAL      │   │ D SPECTRAL     │
│ SHATTER      │──▶│ TEARING      │──▶│ SUCTION        │──▶│ DISINTEGRATION │
│ micro-eventos│   │ parciales    │   │ sub/implosión  │   │ freeze/smear   │
└──────┬───────┘   └──────┬───────┘   └──────┬─────────┘   └───────┬────────┘
       │                  │                  │                     │
       └──────────────────┴──────────┬───────┴─────────────────────┘
                                     ▼
                         ┌──────────────────────────┐
                         │ SUMA DE VOZ / BUS ESTÉREO│
                         └────────────┬─────────────┘
                                      ▼
                         ┌──────────────────────────┐
                         │ TC: tiempo / freeze      │
                         └────────────┬─────────────┘
                                      ▼
                         ┌──────────────────────────┐
                         │ CHAIN: drive, EQ, reverb │
                         └──────────────────────────┘
```

Las capas no son “presets paralelos”. Son **funciones perceptuales** que pueden
compartir motores. Una misma voz puede aportar A y B; D puede alimentarse de B;
E puede duckear a todas.

### 2.2 Capa A — Temporal Shatter

| Atributo | Especificación |
| --- | --- |
| **Rol** | Hacer que el tiempo “salte” en el borde de lo audible. Es el ataque que no llega a ser nota. |
| **Rango espectral** | Núcleo 300 Hz–9 kHz; transitorio 60 Hz–16 kHz; centro 1,5–6 kHz. |
| **Comportamiento temporal** | Micro-pulsos de 2–30 ms; clusters de 40–200 ms; IOI 8–120 ms; probabilidad de evento, no grilla fija. |
| **Textura** | Hielo, descarga, vidrio roto, “tic” con altura. Seco, sin cola tonal. |
| **Dinámica** | Crest 8–18 dB; variación por evento ±6 dB; no comprimir a pared. |
| **Estéreo** | Eventos discretos con pan por evento (±0,7); ancho 0,2–0,6; reverb corta o nula. |
| **Cómo se distingue** | Cada evento tiene centro y longitud distintos; se oye “varias roturas”, no un loop. |
| **Fallo típico** | Machine-gun si todos los eventos son iguales o si la densidad es constante. |
| **Ancla actual** | `pt_character = Shatter` (solo note-on), `df_fracture` (warp estático), `tm` (LFO/step). |

A es la capa más expuesta al ridículo: si suena a metralleta, toda la identidad
cae. Por eso su diseño se basa en **dosis**, **jitter** y **variación por
evento**, no en subir la densidad.

### 2.3 Capa B — Metallic Tearing

| Atributo | Especificación |
| --- | --- |
| **Rol** | Estrés estructural: metal que se estira y se rompe. Da la sensación de “materia”. |
| **Rango espectral** | Fundamental 120–800 Hz; parciales 800 Hz–14 kHz; centro 2–8 kHz; ratios inarmónicos. |
| **Comportamiento temporal** | Eventos de 40–400 ms; decay 0,2–3 s; modulación de desgarro 8–60 Hz irregular. |
| **Textura** | Metal raspado, cuerda tensa, vidrio bajo presión. Tiene pitch, pero no estabilidad. |
| **Dinámica** | Crest 8–14 dB; la distorsión aumenta con el nivel, no con el tiempo. |
| **Estéreo** | Parciales pares/impares repartidos; ancho 0,6–1,0; comprobar mono. |
| **Cómo se distingue** | El pitch se dobla y se recupera; no es un acorde ni un ruido blanco. |
| **Fallo típico** | Sonar a bitcrusher o a wobble de dubstep si la modulación es periódica. |
| **Ancla actual** | `cr_material = Metal/Glass`, `cr_inharmonic`, `df_fold`, `df_drive`, `chain_drive`. |

B no es “distorsión”. La distorsión agrega armónicos estables; el desgarro
**mueve** los parciales y pierde la relación armónica. La diferencia se mide con
inarmonicidad y con derivada de pitch, no con THD.

### 2.4 Capa C — Spatial Suction

| Atributo | Especificación |
| --- | --- |
| **Rol** | Gravedad e implosión. Prepara el impacto y hace que el oyente “caiga” con el sonido. |
| **Rango espectral** | Sub 20–60 Hz; cuerpo 60–250 Hz; aire 1–8 kHz; el centro baja durante la caída. |
| **Comportamiento temporal** | Rise 0,3–3 s; sub drop 0,4–2,5 s; silencio posterior 80–600 ms. |
| **Textura** | Inhala, presión, vacío; no es un riser de EDM. La energía va hacia adentro y hacia abajo. |
| **Dinámica** | 10–20 dB; termina en un hueco, no en un pico sostenido. |
| **Estéreo** | Se estrecha a mono en el pico (width 0–0,1) y se abre después (0,8–1,2). |
| **Cómo se distingue** | El pitch baja mientras la amplitud sube; el aire se vuelve ruido de succión. |
| **Fallo típico** | White-noise riser con fade-in; suena a transición de festival. |
| **Ancla actual** | `df_sub_level`, `tc_time`, `tc_pitch_drift`, `reverb_predelay`, `tc_freeze`. |

C es la capa que más se acerca a la referencia y la que más riesgo tiene de
sonar a “efecto”. La regla es: **primero baja el pitch, después sube el nivel**;
nunca al revés.

### 2.5 Capa D — Spectral Disintegration

| Atributo | Especificación |
| --- | --- |
| **Rol** | Memoria del evento: el tiempo deja de ser lineal y la materia se convierte en polvo. |
| **Rango espectral** | 250 Hz–16 kHz; bandas congeladas; centro 1–5 kHz; entropía alta. |
| **Comportamiento temporal** | Freeze/blur 0,5–8 s; granos 20–120 ms; evolución 2–20 s. |
| **Textura** | Polvo, coro de parciales, vidrio congelado, aire granulado; no reverb. |
| **Dinámica** | Crest 3–8 dB; swell lento; no golpea. |
| **Estéreo** | Muy ancho 0,8–1,2; decorrelación L/R; comprobar que el centro no se hunda. |
| **Cómo se distingue** | Conserva pitch pero pierde ritmo; el freeze no avanza. |
| **Fallo típico** | Reverb larga o “spectral blur” que solo embarra. |
| **Ancla actual** | `ca_air`, `ca_evolution`, `tc_blur`, `tc_freeze`, `reverb_mode = Hall`, `cr_decay_s`. |

D no debe usarse para “tapar” los huecos de A/B. Su función es aparecer
**después** de un evento, no durante el ataque.

### 2.6 Capa E — Cinematic Impact / Silence

| Atributo | Especificación |
| --- | --- |
| **Rol** | Puntuación. Hace legibles las otras capas y convierte el caos en dramaturgia. |
| **Rango espectral** | Impacto 20–60 Hz; click 1–8 kHz; silencio de banda completa. |
| **Comportamiento temporal** | Impacto 0,15–1,2 s; silencio 40–600 ms; recuperación 0,3–3 s. |
| **Textura** | Golpe físico + vacío; la reverb se corta o se duckea. |
| **Dinámica** | 18–30 dB; el punto más fuerte y el más silencioso del gesto. |
| **Estéreo** | Sub mono; impacto centrado; cola ancha. |
| **Cómo se distingue** | La ausencia se escucha; no es un gate, es un agujero con forma. |
| **Fallo típico** | Reverb constante que llena el silencio; el gesto pierde contraste. |
| **Ancla actual** | `limiter`, `master_gain`, `tc_freeze`, `reverb_mix`, `pt` (no hay capa de silencio). |

E es la capa que hoy no existe como función. Hay limiter y reverb, pero no
**silencio compuesto**. Sin E, las otras cuatro capas suenan a “efectos”.

### 2.7 Matriz de interacción

| Origen → destino | A | B | C | D | E |
| --- | --- | --- | --- | --- | --- |
| **A Temporal Shatter** | — | Excita parciales (transitorio) | Dispara succión | Siembra granos | Puede disparar impacto |
| **B Metallic Tearing** | Alimenta nuevos eventos | — | Aporta cuerpo | Alimenta freeze | Puede preceder silencio |
| **C Spatial Suction** | Ralentiza eventos | Baja el pitch de B | — | Congela la cola | Dispara impacto/silencio |
| **D Spectral Disintegration** | Difumina ataques | Rodea parciales | Llena el vacío | — | Se duckea |
| **E Impact/Silence** | Corta o acentúa | Corta o acentúa | Prepara y cierra | Corta o deja cola | — |

Regla de mezcla: **una capa domina, una contrapunta, una desaparece**. Si A, B,
C y D están al mismo nivel, el oído no distingue ninguna y aparece el “glitch
genérico”.

### 2.8 Presencia por etapa

| Etapa | A | B | C | D | E |
| --- | --- | --- | --- | --- | --- |
| Instability | 0,15 | 0,10 | 0,05 | 0,05 | 0,00 |
| Temporal Distortion | 0,35 | 0,30 | 0,15 | 0,15 | 0,05 |
| Fracture | 0,55 | 0,75 | 0,45 | 0,25 | 0,30 |
| Collapse | 0,35 | 0,55 | 0,85 | 0,70 | 0,65 |
| Void | 0,05 | 0,10 | 0,20 | 0,45 | 1,00 |

Los valores son presencia perceptual, no ganancia lineal. La tabla se usa para
componer, no para sumar dB.

## 3. Escalas de tiempo y distribución irregular

### 3.1 Escalas canónicas

| Escala | Rango | Percepción | Capa | Control principal |
| --- | --- | --- | --- | --- |
| Micro-pulso | 2–30 ms | “Tick”, chispa, discontinuidad | A | SHATTER |
| Burst | 40–200 ms | “Ráfaga”, evento compuesto | A / B | SHATTER, DENSITY |
| Gap | 5–80 ms | “Falta”, salto, respiración | A / E | VOID, DENSITY |
| Cluster | 0,2–2 s | Frase de eventos | Scheduler | DENSITY |
| Evolución | 2–20 s | Deriva, transformación | D / C | EVOLUTION |
| Colapso | 0,2–8 s | Pérdida de tiempo | TC / C | COLLAPSE |
| Etapa | 4–40 s | Dramaturgia | Global | FRACTURE |

La regla es que **ninguna escala domina sola**. Un gesto de 8 s debe tener
micro-eventos, bursts, gaps y una evolución; si solo tiene una escala, suena
estático o nervioso.

### 3.2 Distribución de intervalos

El scheduler no usa una grilla fija ni un random uniforme por sample. Usa una
distribución log-normal truncada, que produce intervalos con cola larga y evita
el “metralleta”:

```text
Δ_n = Δ_ref · exp(σ · z_n − σ²/2)
Δ_ref = 1000 / λ
z_n ~ N(0,1) determinista
σ = 0,18 + 0,65 · INSTABILITY
```

`Δ_n` es el intervalo entre eventos en ms; `λ` es la densidad objetivo en
eventos/s. La media de `Δ_n` es `Δ_ref`. El coeficiente de variación es:

```text
CV = sqrt(exp(σ²) − 1)
```

| σ | CV | Carácter |
| ---: | ---: | --- |
| 0,10 | 0,10 | Casi grilla; evitar en Fracture |
| 0,25 | 0,25 | Pulso humano, aceptable en Temporal Distortion |
| 0,40 | 0,42 | Irregular musical |
| 0,55 | 0,59 | Inestable, Fracture |
| 0,75 | 0,85 | Muy roto, Collapse |

Se aplica un **refractory** de 6–12 ms para que dos eventos no se solapen sin
intención y para evitar clicks acumulados.

### 3.3 Densidad y mapeo del control

```text
λ = λ_stage · 2^(2 · (DENSITY − 0,5))
λ_stage = base de la etapa (8–18/s en Fracture)
λ = clamp(λ, 0,5, 32)                // eventos/s
Δ_ref = 1000 / λ                     // ms
```

| DENSITY | Factor | Ejemplo base 12/s | Carácter |
| ---: | ---: | ---: | --- |
| 0,00 | 0,50× | 6,0/s | Esparce, deja silencio |
| 0,25 | 0,71× | 8,5/s | Frases lentas |
| 0,50 | 1,00× | 12,0/s | Base de la etapa |
| 0,75 | 1,41× | 17,0/s | Denso pero legible |
| 1,00 | 2,00× | 24,0/s | Muy denso; exige más jitter |

La densidad nunca debe ser constante durante un gesto. La etapa define una
base; `EVOLUTION` la modula lentamente y `INSTABILITY` cambia la distribución.

### 3.4 Aceleración y desaceleración no lineal

El tiempo percibido no acelera linealmente. Se usan dos curvas:

**Aceleración exponencial (hacia el colapso):**

```text
λ(t) = λ_0 · exp(t / τ)              // τ = 0,4–4 s
Δ_n = Δ_0 · (1 − a)^n                // a = 0,02–0,18
```

**Desaceleración con asíntota (hacia el vacío):**

```text
λ(t) = λ_min + (λ_0 − λ_min) · exp(−t / τ)
Δ_n = Δ_max − (Δ_max − Δ_0) · exp(−n / N)
```

`τ` se deriva de `COLLAPSE` y `EVOLUTION`: a más colapso, `τ` más corto; a más
evolución, más lento. La transición entre ambas curvas es un `smoothstep` de
0,3–2,5 s para que no haya un salto de densidad audible como “cambio de preset”.

### 3.5 Gaps: silencio dentro del evento

Un gap no es un gate de amplitud cuadrado. Es un **corte con rampa**:

```text
g_n = g_min + (g_max − g_min) · u^γ
u ∈ [0,1], γ = 1,5–3,0 (sesgo a gaps cortos)
g_min = 5 ms, g_max = 80 ms
p_gap = 0,05 + 0,55 · VOID + 0,20 · INSTABILITY
```

Rampas: 0,3–2 ms de ataque y 0,5–3 ms de release. Durante el gap, los
osciladores y relojes **siguen corriendo**; solo se muta la salida. Eso es
distinto de un sampler: el tiempo interno no se detiene, se oculta. Al volver,
la fase puede estar re-alineada o no, según `INSTABILITY`.

### 3.6 Pérdida y recuperación del tiempo

El modelo perceptual tiene dos estados:

1. **Pérdida:** un evento de phase reset borra la memoria de fase. El oyente
   siente que el pulso “se cayó”.
2. **Recuperación:** el reloj maestro vuelve a enganchar la fase en 0,2–2 s con
   una curva de lock. El oyente siente que el pulso “vuelve”.

```text
lock(t) = 1 − exp(−t / T_lock)       // T_lock = 0,2–2 s
φ_eff = φ_free · (1 − lock) + φ_master · lock
```

Sin recuperación, el resultado es caos. Sin pérdida, el resultado es un LFO. La
identidad vive en la **alternancia** entre ambos.

## 4. Arquitectura de bandas

### 4.1 Bandas canónicas

| Banda | Rango | Función perceptual | Capas típicas | Nivel relativo | Movimiento | Estéreo |
| --- | --- | --- | --- | --- | --- | --- |
| **Sub** | 20–60 Hz | Presión, gravedad, “sala” física | C, E | −6 a −18 dB | 0,2–2,5 s | Mono (< 120 Hz) |
| **Low-mid** | 60–250 Hz | Cuerpo, peso, amenaza | C, B | 0 a −12 dB | 0,2–2 s | Centrado |
| **Mid** | 250 Hz–2 kHz | Identidad, pitch, material | B, D | −3 a −9 dB | 0,1–1 s | 0,3–0,7 |
| **High-mid** | 2–8 kHz | Desgarro, claridad, “metal” | A, B | −6 a −12 dB | 10–300 ms | 0,5–1,0 |
| **High** | 8–20 kHz | Aire, chispa, polvo | A, D | −12 a −24 dB | 5–100 ms | 0,7–1,2 |

### 4.2 Separación y movimiento

Reglas:

1. **Máximo dos capas dominantes por banda.** Si A y B pelean en 4–6 kHz, una
   de las dos se mueve o se duckea.
2. **El sub nunca se modula con el resto.** C puede bajar de pitch; A/B/D no
   deben meter energía por debajo de 60 Hz.
3. **El high-mid es el área de fatiga.** La energía 4–8 kHz debe tener gaps y
   damping; no puede ser constante.
4. **El movimiento es por centro, no por ganancia.** A mueve su centro en
   10–300 ms; B en 50–400 ms; C en 0,5–3 s; D en 2–20 s.
5. **El estéreo sigue la función.** A es discreto; B es ancho; C se estrecha;
   D es difuso; E es mono en el impacto.

### 4.3 Objetivos espectrales por etapa

| Etapa | Sub | Low-mid | Mid | High-mid | High | Centro |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Instability | −14 dB | −8 dB | −6 dB | −12 dB | −22 dB | 1,2 kHz |
| Temporal Distortion | −10 dB | −6 dB | −5 dB | −9 dB | −18 dB | 1,8 kHz |
| Fracture | −6 dB | −4 dB | −5 dB | −6 dB | −14 dB | 3,0 kHz |
| Collapse | −4 dB | −3 dB | −7 dB | −8 dB | −16 dB | 2,2 kHz |
| Void | −8 dB | −10 dB | −12 dB | −18 dB | −26 dB | 1,0 kHz |

Los valores son relativos al pico del gesto y sirven como brújula de mezcla, no
como verdad absoluta. En Fracture el centro sube; en Collapse baja mientras el
sub sube; en Void todo se retira.

## 5. Dramaturgia de cinco etapas

### 5.1 Etapas

| Etapa | FRACTURE | Intención | Densidad | Gap | Burst | Sub | Metal | Void |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **1 Instability** | 0,00–0,18 | Presión, algo no está bien | 1–3/s | 0–10 ms | 0,1 | 0,20 | 0,10 | 0,00 |
| **2 Temporal Distortion** | 0,18–0,42 | El tiempo se estira y se adelanta | 3–8/s | 10–30 ms | 0,3 | 0,30 | 0,30 | 0,05 |
| **3 Fracture** | 0,42–0,68 | La estructura se rompe | 8–18/s | 15–50 ms | 0,7 | 0,50 | 0,80 | 0,10 |
| **4 Collapse** | 0,68–0,88 | Todo cae hacia adentro | 12–30/s | 30–80 ms | 0,5 | 1,00 | 0,55 | 0,40 |
| **5 Void** | 0,88–1,00 | Silencio que sigue sonando | 0–3/s | 120–600 ms | 0,05 | 0,30 | 0,10 | 1,00 |

`FRACTURE = 0,00` exacto es bypass de compatibilidad con v0.2.1; cualquier valor
entre 0,01 y 0,18 ya pertenece a Instability.

### 5.2 Curva de dramaturgia

```text
FRACTURE  0.00      0.18      0.42      0.68      0.88      1.00
          │         │         │         │         │         │
ETAPA     │INSTAB.  │DISTORT. │FRACTURE │COLLAPSE │VOID     │
          │         │         │         │         │         │
DENSIDAD  ▁▁▁▁▂▂▂▂▂▂▃▃▃▃▃▃▅▅▅▅▅▅▇▇▇▇▇▇▇▇▂▂▂▁▁▁▁▁▁▁▁▁▁▁
GAP       ▁▁▁▁▁▁▂▂▂▂▂▃▃▃▃▃▃▄▄▄▄▄▄▅▅▅▅▅▅▇▇▇▇▇▇▇▇▇▇▇
SUB       ▂▂▂▂▂▂▂▃▃▃▃▃▃▃▃▄▄▄▄▄▄▄▅▅▅▅▅▅▇▇▇▇▇▇▇▇▂▂▂▂▂▂
METAL     ▁▁▁▁▁▁▁▂▂▂▂▂▂▂▂▃▃▃▃▃▃▃▇▇▇▇▇▇▇▅▅▅▅▅▅▁▁▁▁▁▁
VOID      ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▂▂▂▂▂▂▂▃▃▃▃▃▃▅▅▅▅▅▅▇▇▇▇▇▇
          └─ tensión ─┘└─ rotura ─┘└─ caída ─┘└─ vacío ─┘
```

La curva no es un slider lineal. Es una **partitura de estados** con histéresis.

### 5.3 Eventos por etapa

| Etapa | Eventos obligatorios | Eventos prohibidos |
| --- | --- | --- |
| Instability | Hesitación de fase, 1–3 micro-gaps por 4 s, sub lento | Bursts densos, impactos |
| Temporal Distortion | Primer reverse swell, drift de reloj, Pitch ±2–7 st | Freeze largo, silencio total |
| Fracture | Tearing, phase resets, micro-bursts, sub drop inicial | Reverb wash, densidad constante |
| Collapse | Implosión, freeze, ducking, caída de centro | Nuevos ataques brillantes |
| Void | Impacto final, silencio 120–600 ms, bloom | Densidad alta, click seco |

### 5.4 Transiciones, histéresis y dwell

| Transición | Umbral subida | Umbral bajada | Dwell mínimo | Crossfade | Evento de transición |
| --- | ---: | ---: | ---: | ---: | --- |
| Instability → Temporal Distortion | 0,18 | 0,14 | 300 ms | 1,2 s | Primer gap audible |
| Temporal Distortion → Fracture | 0,42 | 0,36 | 250 ms | 0,8 s | Primer tearing |
| Fracture → Collapse | 0,68 | 0,60 | 200 ms | 0,6 s | Sub drop |
| Collapse → Void | 0,88 | 0,80 | 400 ms | 0,4 s | Corte de reverb |
| Void → Collapse | 0,72 | 0,80 | 800 ms | 2,5 s | Bloom inverso |
| Collapse → Fracture | 0,58 | 0,62 | 500 ms | 1,5 s | Reconstrucción |

Reglas:

- No se salta de Void a Instability: siempre se vuelve por Collapse.
- La subida puede ser rápida; la bajada siempre es más lenta.
- Un cambio de etapa no cambia el preset: cambia la **mezcla de capas** y la
  densidad, con crossfade.
- `EVOLUTION` puede recorrer las etapas automáticamente, pero solo si el usuario
  lo pide; no es un random walk por defecto.

### 5.5 Automatización de etapa (sin “subir random”)

```text
stage_target = clamp(FRACTURE + 0,25 · (EVOLUTION − 0,5), 0, 1)
stage_smooth = one_pole(stage_target, T = 0,3–2,5 s)
```

`EVOLUTION` no es un LFO de caos: es la velocidad y la profundidad de una
**trayectoria**. A 0,5 es neutro; por debajo, la etapa se queda; por encima, la
etapa deriva lentamente. La dirección de la deriva la decide la última
transición, no un número aleatorio.

## 6. Algoritmo de stutter: especificación conceptual

### 6.1 Qué es y qué no es

El stutter de Fracture no es un efecto de buffer slicing. Es un **s scheduler de
eventos temporales** que actúa sobre la síntesis en curso. No reproduce audio
grabado, no lee un buffer de la salida, no hace loop de una región.

| Stutter de buffer | Stutter de Fracture |
| --- | --- |
| Repite una región grabada | Dispara eventos sobre osciladores/resonadores vivos |
| Longitud fija en samples | Duración y IOI variables por evento |
| Pitch shift por resampleo | Pitch por cambio de frecuencia/fase, sin artefacto de resampleo |
| Loop recognizable | Cada repetición es nueva y puede evolucionar |
| No hay silencio interno | Hay gaps y phase resets con recuperación |
| Suena a edición | Suena a tiempo que se pierde y vuelve |

### 6.2 Relojes independientes

| Reloj | Función | Rango | Jitter | Uso |
| --- | --- | --- | --- | --- |
| **C0 Grid** | Memoria del tempo | 1/4–1/32 | 0–5 ms | Referencia de recuperación |
| **C1 Jitter** | Desvío del grid | ±5–60 ms | σ 0,1–0,9 | A, B |
| **C2 Fracture** | Reloj libre de eventos | 0,3–7 Hz | σ 0,2–0,7 | A, C |
| **C3 Suction** | Swell lento | 0,05–0,8 Hz | σ 0,05 | C |
| **C4 Drift** | Deriva de etapa | 0,01–0,2 Hz | σ 0,02 | D, EVOLUTION |

C0 existe para que el oyente tenga algo que perder. C1–C4 existen para que lo
pierda de formas distintas. Si todos los relojes comparten fase, el resultado es
un LFO; si ninguno tiene referencia, es ruido.

### 6.3 Event scheduler

El scheduler es determinista y sin allocaciones. Mantiene una lista fija de
próximos eventos por reloj, elige el más cercano y aplica prioridad en caso de
empate.

| Tipo de evento | Duración | Capa | Prioridad | Efecto |
| --- | --- | --- | ---: | --- |
| `Impact` | 0,15–1,2 s | E | 0 | Sub + click; puede disparar silencio |
| `Silence` | 40–600 ms | E | 1 | Ducking de todas las capas |
| `Suction` | 0,3–3 s | C | 2 | Reverse swell + sub drop |
| `Tear` | 40–400 ms | B | 3 | Inharmónico + pitch bend |
| `Burst` | 2–30 ms × K | A | 4 | Micro-pulsos |
| `Gap` | 5–80 ms | A/E | 5 | Corte de salida |
| `Reset` | 0,5–4 ms | A/B | 6 | Reinicio de fase |
| `Bloom` | 0,5–4 s | D | 7 | Apertura espectral |

Prioridad 0 es la más alta. Si dos eventos coinciden, el de prioridad más alta
gana el bus; el otro se retrasa un refractory, no se descarta.

### 6.4 Burst generator

Un burst es un grupo de `K` micro-pulsos:

```text
K = 1 + floor(6 · SHATTER · u)          // 1–7
d_k = 2 + 28 · u_k^1,7                  // ms
a_k = 0,2 + 1,8 · u_k                   // ms
r_k = 0,5 + 3,0 · u_k                   // ms
g_k = 0,2 + 0,8 · u_k                   // ganancia relativa
```

Cada pulso tiene su propio centro espectral, pan y longitud. La suma del burst
dura 40–200 ms. El burst no es un “roll” de una misma muestra: cada pulso
re-evalúa el oscilador y el resonador en su estado actual.

### 6.5 Phase resets

Un reset de fase es la operación que crea la sensación de “perder el tiempo”.

```text
p_reset = 0,03 + 0,55 · INSTABILITY
Δφ = 0,5 + 0,5 · u                    // media vuelta a vuelta completa
φ_new = frac(φ_old + Δφ)
```

Se resetean: fase del oscilador principal, fase de la copia fracturada, fase de
excitación del banco modal y fase de grano. **No** se resetean: la envolvente de
amplitud, el estado del filtro ni el buffer de reverb. El reset se aplica con un
crossfade de 0,5–4 ms para no producir click.

### 6.6 Envolventes por evento

Cada evento tiene una envolvente local, independiente de la envolvente de la
voz:

```text
env(t) = (t/a)^p            para 0 ≤ t < a
env(t) = exp(−(t−a)/r)      para t ≥ a
a = 0,2–3 ms, r = 2–80 ms, p = 0,7–1,5
```

La envolvente de voz sigue siendo la dueña del note-on/note-off. La envolvente
de evento solo da forma al micro-evento. Esto evita que un burst corte la cola
de un resonador o que un gap libere la voz.

### 6.7 Variación de pitch y espectro

| Parámetro | Distribución | Rango | Regla |
| --- | --- | --- | --- |
| Pitch por evento | Triangular centrada | ±(1 + 23·SHATTER) st | Sin cuantizar a escala |
| Centro espectral | Log-normal | ±2 octavas | Se mueve con TEARING |
| Índice PM | Uniforme | 0,2–8 | Aumenta con METALLIC |
| Pan | Uniforme | ±0,7 | Se reduce con VOID |
| Duración | Log-normal | 0,5–2× nominal | Aumenta con INSTABILITY |

No se cuantiza el pitch a semitonos por defecto: una escala recognoscible
convierte el gesto en arpegio. La cuantización solo existe como opción de
`tc_pitch_quantize`, fuera de la identidad base.

### 6.8 Densidad, gaps y silencio

```text
p_gap = 0,05 + 0,55·VOID + 0,20·INSTABILITY
p_silence = 0,02 + 0,40·VOID
silence_ms = 40 + 560·VOID·u
```

Un silencio no es un gap: el gap es de 5–80 ms y ocurre dentro de un evento; el
silencio es de 40–600 ms y ocurre entre eventos, con ducking de todas las capas.
El silencio puede dejar la reverb viva o cortarla; `VOID` decide.

### 6.9 Por qué suena a “perder/recuperar el tiempo”

1. C0 mantiene una referencia de tempo.
2. C1–C4 producen eventos que se adelantan o se atrasan.
3. Un reset borra la fase; el oyente pierde la referencia.
4. El lock de 0,2–2 s vuelve a enganchar la fase; el oyente la recupera.
5. Un gap oculta el pulso sin detener los relojes; el oyente siente que el
   tiempo siguió sin él.
6. Un freeze espectral conserva la materia pero detiene el ritmo; el oyente
   siente que el tiempo se congeló.

La combinación de estos seis mecanismos es lo que diferencia a Fracture de un
stutter de buffer.

### 6.10 Determinismo

- Semilla por voz y por stream (`voice_seed`, `stream_seed`).
- Nada depende de `Instant::now`, del block size ni del orden de la UI.
- El scheduler se evalúa en bloques de control, pero los eventos caen en el
  sample exacto.
- Dos renders con la misma semilla, parámetros y MIDI deben ser idénticos.

### 6.11 Fallos del algoritmo

| Fallo | Síntoma | Corrección |
| --- | --- | --- |
| Todos los relojes en fase | LFO/wobble | Desfasar C1–C4 por stream |
| Reset sin crossfade | Click | Rampa 0,5–4 ms |
| Densidad sin refractory | Solapamiento y saturación | Refractory 6–12 ms |
| Gaps demasiado largos | Pierde el pulso | Limitar a 80 ms; silencio aparte |
| Demasiados eventos agudos | Fatiga | Damping y cupo de high-mid |
| Sin C0 | Ruido sin referencia | Grid audible en la mezcla |

## 7. Los 11 controles

### 7.1 Taxonomía

| Tipo | Definición | Dónde vive | Ejemplo |
| --- | --- | --- | --- |
| **M — Macro** | Gesto de performance; mueve varios destinos; neutral 0,5 o 0 | Página IDENTITY | FRACTURE, COLLAPSE |
| **E — Motor** | Parámetro directo de una capa o scheduler; respuesta predecible | Página IDENTITY / ADVANCED | SHATTER, DENSITY |
| **H — Híbrido** | Macro con lectura directa en un motor | IDENTITY + motor | RESONANCE |

Los macros no reemplazan a los parámetros de motor: los **modulan**. Un macro
en 0,5 no debe sonar igual que un motor en 0,5 si el motor tiene otra curva.

### 7.2 Tabla maestra

| Control | Tipo | ID propuesto | Rango | Default | Destino principal | Efecto audible | Curva |
| --- | --- | --- | --- | ---: | --- | --- | --- |
| **FRACTURE** | M | `id_fracture` | 0–1 | 0,00 | Etapa + capas A/B/C | Lleva el gesto de estable a roto | S, con meseta en 0,42–0,68 |
| **SHATTER** | E | `id_shatter` | 0–1 | 0,00 | Capa A / burst generator | Más micro-pulsos y bursts | Exponencial |
| **DENSITY** | E | `id_density` | 0–1 | 0,50 | Scheduler | Más eventos por segundo | Logarítmica |
| **INSTABILITY** | E | `id_instability` | 0–1 | 0,00 | Clocks + resets | Más jitter y pérdida de fase | Lineal con umbral |
| **METALLIC** | E | `id_metallic` | 0–1 | 0,00 | Capa B + CR | Más metal inarmónico | Exponencial |
| **SUCTION** | E | `id_suction` | 0–1 | 0,00 | Capa C | Más reverse/implosión | Cuadrática |
| **TEARING** | E | `id_tearing` | 0–1 | 0,00 | Capa B / PM + fase | Más desgarro espectral | Exponencial |
| **COLLAPSE** | M | `id_collapse` | 0–1 | 0,00 | TC + capa C/D | Más freeze, smear y caída | S, con histéresis |
| **EVOLUTION** | M | `id_evolution` | 0–1 | 0,00 | Etapa / drift | El gesto deriva solo | Lineal lenta |
| **VOID** | M | `id_void` | 0–1 | 0,00 | Capa E + reverb | Más silencio y espacio negativo | Cuadrática |
| **RESONANCE** | H | `id_resonance` | 0–1 | 0,00 | CR + capa B/D | Más cuerpo y cola modal | Logarítmica |

Defaults en 0,00 para compatibilidad con v0.2.1: con todos los `id_*` en 0, el
motor nuevo está en bypass y el sonido debe ser el actual. `DENSITY` es la
excepción: 0,50 es neutro porque el scheduler existe solo cuando FRACTURE > 0.

### 7.3 FRACTURE — macro de etapa

- **Efecto audible:** a 0,10 el sonido “respira mal”; a 0,30 el pulso se
  adelanta; a 0,55 se rompe; a 0,75 cae; a 0,95 queda el vacío.
- **Mapeo:** etapa (`stage_target`), presencia de A/B/C, densidad base, tilt
  espectral, probabilidad de reset.
- **Curva:** `smoothstep` por tramos, con meseta en Fracture para que el usuario
  pueda sostener el momento de rotura sin que se escape a Collapse.
- **No hace:** no es un “drive” ni un “mix”. A 0 no debe haber stutter.

### 7.4 SHATTER — motor de micro-eventos

- **Efecto:** más cantidad y más contraste de micro-pulsos; de “chispa” a
  “vidrio roto”.
- **Mapeo:** `K` del burst, ganancia de A, probabilidad de burst, variación de
  duración.
- **Curva:** exponencial; 0,5 ya es claramente audible; 1,0 exige límite de
  high-mid para no fatigar.
- **Interacción:** DENSITY decide cuántos bursts; SHATTER decide cuántos pulsos
  dentro de cada burst.

### 7.5 DENSITY — motor de scheduler

- **Efecto:** cambia la frecuencia de eventos, no su timbre.
- **Mapeo:** factor 0,5×–2× sobre la base de etapa; 0,5–32 eventos/s absolutos.
- **Curva:** logarítmica; los primeros 0,3 son los más útiles.
- **Interacción:** a densidad alta, INSTABILITY debe subir para que no suene a
  metralleta; el sistema puede aplicar una compensación automática de jitter.

### 7.6 INSTABILITY — motor de relojes

- **Efecto:** el pulso “se cae” y vuelve; más jitter, más resets, más deriva.
- **Mapeo:** `σ` de 0,18 a 0,83; `p_reset` de 0,03 a 0,58; drift de C1–C4.
- **Curva:** lineal con umbral audible a partir de 0,15; por debajo, solo
  micro-desvío.
- **Interacción:** sin INSTABILITY, FRACTURE suena a edición rítmica; con
  demasiada, pierde el pulso. El punto musical está en 0,35–0,55.

### 7.7 METALLIC — motor de material

- **Efecto:** de cuerpo de madera a metal/glass; más parciales inarmónicos y
  más high-mid.
- **Mapeo:** mezcla de tablas de material, `cr_inharmonic`, ganancia de B,
  índice PM, tilt 2–8 kHz.
- **Curva:** exponencial; 0,0 es material orgánico, 1,0 es metal tenso.
- **Interacción:** TEARING mueve los parciales; METALLIC decide cuánto metal hay.

### 7.8 SUCTION — motor de gravedad

- **Efecto:** reverse swell, caída de sub, estrechamiento estéreo, implosión.
- **Mapeo:** nivel de C, duración del rise, profundidad del sub drop, width
  target, ducking previo al impacto.
- **Curva:** cuadrática; a 0,2 es una sombra, a 0,8 es una caída.
- **Interacción:** sin E (impacto/silencio), SUCTION suena a riser; siempre debe
  tener un destino.

### 7.9 TEARING — motor de desgarro

- **Efecto:** los parciales se estiran, se rompen y se recuperan; más ruido
  granular y más discontinuidad de fase.
- **Mapeo:** índice PM, profundidad de phase reset, ganancia de banda 2–8 kHz,
  modulación de pitch no lineal.
- **Curva:** exponencial; 0,3 ya se oye; 0,8 es extremo y necesita damping.
- **Interacción:** METALLIC da el material; TEARING lo rompe.

### 7.10 COLLAPSE — macro de tiempo

- **Efecto:** el sonido se estira, se congela, se difumina y cae.
- **Mapeo:** `tc_amount`, `tc_freeze`, `tc_time`, feedback, blur, capa D,
  descenso de centro.
- **Curva:** S con histéresis de las cinco etapas; no es lineal.
- **Interacción:** VOID puede cortar la cola; COLLAPSE sin VOID llena el espacio.

### 7.11 EVOLUTION — macro de trayectoria

- **Efecto:** el gesto cambia solo en 2–20 s; no es un LFO rápido.
- **Mapeo:** velocidad de etapa, drift de D, movimiento de centro, probabilidad
  de transición.
- **Curva:** lineal lenta; 0,5 neutro; por encima, deriva; por debajo, se queda.
- **Interacción:** sin EVOLUTION, el gesto es estático; con demasiada, no se
  puede sostener una etapa.

### 7.12 VOID — macro de espacio negativo

- **Efecto:** más silencio, más ducking, más cola; el sonido se retira.
- **Mapeo:** `p_silence`, duración del silencio, ducking de A/B/C, reverb mix,
  corte de high-mid.
- **Curva:** cuadrática; a 0,5 ya hay huecos; a 1,0 el silencio es protagonista.
- **Interacción:** VOID no es “reverb”; si solo sube reverb, está mal mapeado.

### 7.13 RESONANCE — híbrido de cuerpo

- **Efecto:** más cuerpo modal, más cola, más material; de “seco” a “catedral”.
- **Mapeo:** `cr_level`, `cr_decay_s`, `cr_brightness`, `cr_excitation`, capa B,
  capa D.
- **Curva:** logarítmica; 0,5 es el cuerpo actual; 1,0 es una catedral que puede
  tapar el tiempo.
- **Interacción:** RESONANCE y VOID compiten por el espacio; la mezcla debe
  dejar uno dominante.

### 7.14 Prioridad y override

```text
prioridad: E (impacto/silencio) > C (succión) > A (shatter) > B (tearing) > D
```

- Un silencio de E siempre gana; no se puede “saltear” con densidad.
- Un impacto de E puede disparar un ducking de 12–30 dB.
- Un reset de A/B no reinicia la envolvente de voz.
- Un freeze de COLLAPSE no congela el scheduler; el tiempo interno sigue.

### 7.15 IDs y migración

**Recomendación primaria: 11 IDs nuevos, contrato 144.**

| ID | Estado | Motivo |
| --- | --- | --- |
| `id_fracture` | Nuevo | No reutilizar `macro_fracture` para no cambiar el significado de presets v1 |
| `id_shatter` | Nuevo | No existe |
| `id_density` | Nuevo | No existe |
| `id_instability` | Nuevo | No existe |
| `id_metallic` | Nuevo | No existe |
| `id_suction` | Nuevo | No existe |
| `id_tearing` | Nuevo | No existe |
| `id_collapse` | Nuevo | No reutilizar `macro_collapse` |
| `id_evolution` | Nuevo | No existe |
| `id_void` | Nuevo | No existe |
| `id_resonance` | Nuevo | No reutilizar `macro_resonance` |

- Total: 133 + 11 = **144 IDs**.
- Los 6 macros actuales (`macro_fracture`, `macro_resonance`,
  `macro_atmosphere`, `macro_collapse`, `macro_motion`, `macro_tone`) se
  conservan como offsets de performance y compatibilidad.
- Los 11 nuevos se agregan al final del contrato; no se renombra ni se reutiliza
  ningún ID.
- Los presets v1 cargan con los `id_*` en su default de compatibilidad
  (`id_density` 0,50; el resto 0,00) y suenan igual que v0.2.1.
- Un preset v1 se puede “migrar a identidad” con una herramienta explícita que
  proponga valores, pero la migración no es automática.

**Alternativa: 141 IDs reutilizando `macro_fracture`, `macro_resonance` y
`macro_collapse`.**

- Ventaja: menos IDs.
- Riesgo: cambia el significado de presets v1; exige remapear cada preset y
  aceptar que `macro_* = 0,5` ya no sea neutro.
- No recomendada para release.

### 7.16 Agrupación UI propuesta

| Grupo | Controles | Función |
| --- | --- | --- |
| **GESTO** | FRACTURE, EVOLUTION, VOID | Dramaturgia |
| **TIEMPO** | DENSITY, INSTABILITY, COLLAPSE | Scheduler y relojes |
| **MATERIA** | SHATTER, METALLIC, TEARING | Textura y rotura |
| **GRAVEDAD** | SUCTION, RESONANCE | Sub, cuerpo, implosión |

No se agregan páginas: los 11 viven en una página IDENTITY o en la rail de
macros, con los macros legacy en ADVANCED.

## 8. Relación con la implementación actual v0.2.1

### 8.1 Inventario de lo que existe

| Bloque | Qué hace hoy | Qué aporta | Qué le falta para la identidad |
| --- | --- | --- | --- |
| **DF** | Saw/square/pulse/tri/sine/fractured; phase warp, fold, drive, sub, noise | Fuente y excitación | El “fracture” es un warp periódico, no un evento temporal |
| **CR** | Banco modal de 16 modos; materiales; decay, damping, inharmonic | Cuerpo y material | Material estático; no hay tearing ni freeze |
| **CA** | 4 air voices, formantes, aire, coro, drift | Aire y drone | No hay desintegración espectral ni grano |
| **PT** | Click/strike/bow/breath/shatter en note-on | Ataque | Shatter solo en note-on; no hay bursts continuos |
| **TM** | LFO1, LFO2, step de 16, chaos lento | Movimiento | Grilla y LFO regulares; no hay multi-reloj |
| **TC** | Delay, difusión, freeze, blur, pulse sincronizado | Colapso | El pulse es un gate regular; el freeze no es granular |
| **Chain** | Drive, EQ, chorus, FDN reverb, width, limiter | Espacio y mezcla | Reverb constante; no hay ducking ni silencio compuesto |

### 8.2 Conservar, reemplazar, agregar

| Acción | Elemento | Razón |
| --- | --- | --- |
| **Conservar** | DF como fuente | PolyBLEP, fold, drive y sub son útiles; no hay que reescribir el oscilador |
| **Conservar** | CR como cuerpo | Los materiales y Q son la base de B; se necesita control dinámico |
| **Conservar** | CA como aire | El drone es útil para D; se necesita grano/freeze |
| **Conservar** | PT como ataque | Click/strike/bow/breath siguen siendo válidos |
| **Conservar** | TC delay/diffusion/freeze | La topología es estable; se cambia el control, no el corazón |
| **Conservar** | Reverb FDN | Plate/Hall/Gated son útiles; se agrega ducking y corte |
| **Reemplazar** | `tc_pulse_depth` como gate rítmico | Un gate regular suena a sidechain/trance; pasa a scheduler de gaps |
| **Reemplazar** | `tm` step/LFO como único movimiento | Un LFO no es tiempo roto; pasa a multi-reloj + etapa |
| **Reemplazar** | `df_fracture` como warp estático | Debe ser un evento con phase reset y variación |
| **Reemplazar** | `pt_character = Shatter` como único shatter | Debe existir un burst generator continuo |
| **Agregar** | Capa A | Micro-eventos y bursts |
| **Agregar** | Capa B | Tearing inarmónico dinámico |
| **Agregar** | Capa C | Succión, sub drop, implosión |
| **Agregar** | Capa D | Freeze/grano/desintegración |
| **Agregar** | Capa E | Impacto, silencio, ducking |
| **Agregar** | Event scheduler | Cinco relojes, cola determinista, prioridad |
| **Agregar** | Análisis de etapa | Histéresis, dwell, transiciones |
| **Agregar** | 11 controles de identidad | Dramaturgia y acceso musical |

### 8.3 Por qué el resultado actual suena genérico

1. **El movimiento es periódico.** TM usa LFO y step; TC usa pulse sincronizado.
   El oído detecta la grilla y lo clasifica como “efecto rítmico”.
2. **El fracture es tímbrico, no temporal.** `df_fracture` hace phase warp con
   una posición fija; suena a waveshaping, no a tiempo que se rompe.
3. **No hay silencio compuesto.** La reverb llena los huecos; el gesto no tiene
   contraste.
4. **No hay impacto/implosión.** El sub existe, pero no hay una caída de pitch
   con destino y silencio.
5. **El material es estático.** CR elige un material al note-on; no se desgarra
   ni se recupera.
6. **La densidad es constante.** No hay una curva de eventos que acelere,
   decelere y se detenga.
7. **Los macros son offsets lineales.** No hay etapas, histéresis ni
   dramaturgia; subir un macro no cuenta una historia.
8. **El estéreo es decorativo.** Spread fijo; no hay estrechamiento por
   gravedad ni apertura después del impacto.
9. **El ataque es solo note-on.** PT no genera eventos durante el sostenido; el
   tiempo se queda quieto después del ataque.
10. **Todo está en 2–8 kHz.** A, B y el aire de CA compiten; el oído lo percibe
    como “brillo” genérico.

### 8.4 Camino de migración sin romper el contrato

1. Congelar v0.2.1 como baseline de comparación.
2. Agregar los 11 IDs al final del contrato (144) con default 0,00.
3. Implementar el scheduler y las capas detrás de `id_fracture > 0`.
4. Mantener el path actual intacto cuando `id_fracture = 0` y el resto está en default.
5. Medir A/B v0.2.1 vs nueva identidad con el protocolo de §9.
6. Solo después de pasar los criterios, promover la nueva página IDENTITY.
7. No cambiar presets v1; crear presets nuevos con nombres originales.
8. Versionar el schema y documentar la migración.

## 9. Protocolo de escucha A/B

### 9.1 Estímulos

| ID | Estímulo | Duración | Qué evalúa |
| --- | --- | --- | --- |
| **S1** | Impacto C2, vel 110 | 8 s | Ataque, sub, silencio, cola |
| **S2** | Acorde C2+G2+C3 sostenido, barrido de FRACTURE 0→1→0 | 24 s | Etapas, transiciones, fatiga |
| **S3** | Pulso C2 a 120 BPM, 8 compases | 16 s | Stutter, grid, musicalidad |
| **S4** | Freeze/colapso sobre acorde | 12 s | Congelamiento, recuperación |
| **S5** | Solo silencio/void tras impacto | 6 s | Espacio negativo, reverb |
| **S6** | Acorde de 16 voces | 8 s | Máscara, estéreo, mono |
| **S7** | Versión mono de S2 | 24 s | Compatibilidad mono |
| **S8** | Sesión de fatiga de 30 min | 30 min | Dureza, 4–8 kHz, repetitividad |

Cada estímulo se renderiza con la misma semilla, mismo MIDI y misma ganancia
para v0.2.1 y para la identidad nueva. No se normaliza a mano entre versiones;
se mide LUFS y se aplica la misma ganancia de comparación.

### 9.2 Protocolo ciego

1. Dos carpetas: `A` y `B`; el orden se aleatoriza por oyente.
2. El oyente no sabe qué versión es cuál ni qué capa se cambió.
3. Se escucha en tres pasadas: monitoreo cercano, campo lejano y auriculares.
4. Se permite repetir, pero no cambiar el orden.
5. Se recogen descripciones libres antes de mostrar la rúbrica.
6. Mínimo 6 oyentes; ideal 10; al menos 2 sin contexto de diseño de sonido.
7. No se usan extractos de la referencia en el producto ni en los presets; si
   se usa una referencia para A/B, debe ser material propio o licenciado y no se
   distribuye.

### 9.3 Métricas objetivas

| Métrica | Herramienta | Objetivo | Rechazo |
| --- | --- | --- | --- |
| IOI CV | Análisis de eventos | 0,25–0,70 en Fracture | < 0,15 (grilla) o > 0,95 (caos) |
| Densidad | Eventos/s | 6–18/s en Fracture | > 32/s sostenido |
| Gap ratio | % del gesto | 8–35 % en Fracture/Collapse | < 3 % |
| Silencio | % del gesto | 5–30 % en Void | < 2 % |
| Sub 20–60 Hz | FFT | −6 a −18 dB rel. | > −3 dB o < −24 dB |
| Inharmonicidad | Parciales | > 0,35 en B | < 0,15 |
| Crest | Waveform | 6–14 dB en B | < 4 dB |
| Centro espectral | FFT | 2–8 kHz en Fracture | > 10 kHz sostenido |
| Correlación mono | Medidor | > −0,2; sub > 0,8 | < −0,5 |
| LUFS | Medidor | −20 a −14 | > −10 |
| True peak | Medidor | ≤ −1 dBFS | > 0 dBFS |
| Fatiga 4–8 kHz | Espectro | −6 a −12 dB rel. | > −3 dB constante |

### 9.4 Criterios perceptuales de aceptación

| Criterio | Pregunta | Aprobación |
| --- | --- | --- |
| Identidad | ¿Se reconoce Fracture sin ver la UI? | ≥ 70 % de oyentes |
| Tiempo | ¿Describe el gesto como tiempo, no como textura? | ≥ 70 % |
| Capas | ¿Puede nombrar al menos 3 de las 5 funciones? | ≥ 60 % |
| No genérico | ¿Lo describe como “glitch genérico”? | ≤ 30 % |
| Preferencia | ¿Prefiere la identidad nueva sobre v0.2.1? | ≥ 60 % |
| Musicalidad | ¿Lo usaría en una escena sin pedir otro sonido? | ≥ 50 % |
| Fatiga | ¿Puede escuchar 30 min sin dureza? | ≥ 70 % |
| Contraste | ¿El silencio se siente intencional? | ≥ 70 % |

### 9.5 Matriz de aceptación

| Gate | Condición | Acción |
| --- | --- | --- |
| **G-SI-1** | S1 y S2 pasan identidad y tiempo | Continuar |
| **G-SI-2** | S3 pasa no-genérico y musicalidad | Ajustar scheduler |
| **G-SI-3** | S4 y S5 pasan freeze/silencio | Ajustar TC/VOID |
| **G-SI-4** | S6 y S7 pasan estéreo/mono | Ajustar width/ducking |
| **G-SI-5** | S8 pasa fatiga | Ajustar high-mid/damping |
| **G-SI-6** | A/B global ≥ 60 % preferencia | Release de identidad |

### 9.6 Criterios de rechazo

Se rechaza el diseño si:

- el oyente solo puede describirlo como “ruido” o “glitch”;
- el stutter se reconoce como una grilla de 1/16;
- el sub no se siente o está ausente;
- el silencio no existe o la reverb lo llena;
- el metal suena a bitcrusher;
- la densidad es constante;
- el gesto no cambia en 20 s;
- el mono se hunde más de 3 dB;
- la fatiga aparece antes de 10 min.

## 10. Riesgos de sonar a glitch genérico

### 10.1 Registro de riesgos

| Riesgo | Síntoma | Causa | Mitigación | Test |
| --- | --- | --- | --- | --- |
| **R1 Grilla disfrazada** | Stutter predecible | C0 domina, C1–C4 en fase | Jitter por stream, densidad log-normal | IOI CV |
| **R2 Metralleta** | Clicks idénticos | Sin variación por evento | Variación de duración, pitch, pan | Histograma de eventos |
| **R3 Gate cuadrado** | On/off a tempo | `tc_pulse` regular | Gaps asimétricos + rampas | Envolvente |
| **R4 Bitcrush** | Aliasing 8-bit | Drive/fold estático | Phase reset + spectral tear | Espectro |
| **R5 Dubstep** | Wobble 1/8 | LFO sobre cutoff | Pitch dive no lineal | Centro vs tiempo |
| **R6 Reverb wash** | Cola constante | Reverb mix alto | Ducking + corte + VOID | Energía 2–8 kHz |
| **R7 Pared espectral** | Fatiga | A/B/D al mismo nivel | Separación por bandas | Espectro |
| **R8 Caos sin memoria** | Ruido | Sin C0 | Grid audible + lock | Descripción |
| **R9 Impacto genérico** | Braam | Acorde estático | Sub drop + tearing + silence | A/B |
| **R10 Loop de buffer** | Repetición reconocible | Buffer slicing | Síntesis viva, no buffer | Escucha |

### 10.2 Heurísticas de detección

1. Si el histograma de IOI tiene un pico estrecho, es grilla.
2. Si la envolvente es rectangular, es gate.
3. Si el espectro tiene espejos estables, es bitcrush/alias.
4. Si el centro espectral sube y baja con un LFO periódico, es wobble.
5. Si la energía 4–8 kHz no baja en 30 s, es fatiga.
6. Si el silencio dura menos de 2 % del gesto, no hay espacio negativo.
7. Si el sub no baja de pitch en un gesto de caída, no hay gravedad.
8. Si el metal no cambia de inarmonicidad, es material estático.
9. Si el freeze no cambia de fase, es reverb.
10. Si el oyente dice “otra vez el mismo glitch”, no hay etapas.

### 10.3 Guardrails de diseño

- Cupo de densidad: 32 eventos/s absoluto; 18/s en Fracture.
- Cupo de high-mid: −6 dB relativo al pico; damping obligatorio.
- Cupo de reverb: 35 % en Collapse; 45 % en Void; ducking antes del impacto.
- Cupo de sub: −6 a −18 dB; mono por debajo de 120 Hz.
- Cupo de silencio: 5–30 % del gesto; no más de 600 ms sin eventos.
- Cupo de freeze: 8 s; después, recuperación obligatoria.
- Cupo de phase reset: 58 % de probabilidad; siempre con crossfade.
- Cupo de capas simultáneas: 3 dominantes; una debe ceder.

## 11. Decisiones abiertas

| # | Decisión | Opciones | Recomendación |
| --- | --- | --- | --- |
| D1 | ¿11 IDs nuevos o 3 reutilizados? | 144 vs 141 | 144, por compatibilidad |
| D2 | ¿La etapa se controla solo por FRACTURE o también por EVOLUTION? | Manual vs automática | FRACTURE manda; EVOLUTION modula |
| D3 | ¿El freeze es granular o espectral? | Grano vs fase | Híbrido: freeze de magnitud + grano |
| D4 | ¿El silencio corta la reverb o la deja? | Corte vs cola | VOID decide; por defecto corte parcial |
| D5 | ¿El sub drop es parte de C o de E? | C vs E | C lo genera; E lo punctuá |
| D6 | ¿El pitch de A se cuantiza? | Libre vs escala | Libre por defecto |
| D7 | ¿La UI muestra 11 knobs o 4 macros + 7 avanzados? | Ambos | Rail IDENTITY de 11 (FRACTURE héroe); legacy en ADVANCED |
| D8 | ¿El scheduler corre por voz o global? | Voz vs bus | Por voz para A/B; global para C/E |

## Apéndice A — Glosario

| Término | Definición |
| --- | --- |
| **Capa** | Función perceptual, no un motor único |
| **Evento** | Acción temporal del scheduler (burst, gap, reset, etc.) |
| **IOI** | Intervalo entre onsets |
| **CV** | Coeficiente de variación (σ/μ) |
| **Etapa** | Estado de dramaturgia (Instability…Void) |
| **Macro** | Control de performance que modula varios destinos |
| **Motor** | Bloque DSP que genera o procesa audio |
| **Phase reset** | Reinicio de fase con crossfade para “perder tiempo” |
| **Lock** | Recuperación gradual de fase hacia el reloj maestro |
| **Void** | Silencio compuesto, no reverb |

## Apéndice B — Trazabilidad

| Fuente | Uso en este documento |
| --- | --- |
| `TEMPORAL_FRACTURE_ARCHITECTURE.md` §6–§7 | Inventario de motores, parámetros y macros |
| `TEMPORAL_FRACTURE_DSP_SPEC.md` §2–§8 | Comportamiento real de DF/CR/CA/PT/TM/TC/Chain |
| `TEMPORAL_FRACTURE_PRESET_SPEC.md` §1–§3 | Filosofía, prohibiciones y presets existentes |
| `TEMPORAL_FRACTURE_RISKS.md` §3 | Identidad, glitch genérico y fatiga |
| `TEMPORAL_FRACTURE_TEST_PLAN.md` §6 | Métricas de audio y umbrales |
| `plugins/klyntone-fracture/src/dsp/` | Verificación de lo implementado en v0.2.1 |

## Apéndice C — Checklist de identidad

- [ ] El gesto se describe como tiempo, no como textura.
- [ ] Hay sub audible y mono.
- [ ] Hay al menos un silencio con forma.
- [ ] El metal es inarmónico, no bitcrush.
- [ ] El stutter tiene IOI CV ≥ 0,25.
- [ ] La densidad no es constante.
- [ ] El freeze se recupera.
- [ ] El estéreo se estrecha y se abre.
- [ ] La reverb se duckea.
- [ ] El mono no se hunde.
- [ ] La fatiga aparece después de 30 min, no antes de 10.
- [ ] Ningún preset depende de audio externo.
- [ ] Ningún nombre copia material de terceros.
