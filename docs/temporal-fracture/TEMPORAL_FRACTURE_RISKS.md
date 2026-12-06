# Fracture — Registro de riesgos y plan de validación

| Campo | Valor |
| --- | --- |
| Producto | Klyntone Fracture |
| Documento | Registro operativo de riesgos, decisiones abiertas y validación temprana |
| Versión | 2.0 |
| Fecha | 2026-12-05 |
| Fuente principal | [`TEMPORAL_FRACTURE_ARCHITECTURE.md`](./TEMPORAL_FRACTURE_ARCHITECTURE.md) §1, §9, §14 y §15; [`TEMPORAL_FRACTURE_SONIC_IDENTITY.md`](./TEMPORAL_FRACTURE_SONIC_IDENTITY.md) y [`TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md`](./TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md) para la ola v2 |
| Fuentes secundarias | Repo Klyntone, evidencia de release v0.2.1, experiencia de NOCTYRA (CPU, resize/zoom, VST3) |
| Estado | Vivo; baseline v0.2.1 cerrado, ola v2 R0–R10 implementada en el árbol hasta R9; R10 perceptual y empaquetado pendientes |
| Alcance | No implementa DSP, UI ni packaging; define qué puede fallar, cómo se detecta, qué se hace y quién responde. |

---

## 0. Cómo leer este documento

### 0.1 Propósito

La arquitectura de Fracture es ambiciosa en tres ejes que ya mostraron
costo real en NOCTYRA: **CPU polifónica**, **estabilidad de DSP con feedback** y
**superficie de producto** (133 parámetros, 8 páginas, VST3 en tres plataformas).
Este documento convierte esos ejes en un registro accionable. No reemplaza §15
de la arquitectura: lo operacionaliza con IDs, triggers observables, planes de
contingencia, owners y gates de validación.

La versión 2.0 agrega la **ola v2 “Cinematic Temporal Distortion”**: cinco capas
perceptuales (A–E), cinco etapas, scheduler multi-reloj, 11 controles de
identidad, contrato de 144 IDs y un protocolo perceptual ciego. La Fase A
(v0.2.1, WP0–WP14) queda como baseline cerrado; la ola v2 se ejecuta de forma
aditiva y reversible.

Un riesgo sin **trigger observable** no es accionable. Un riesgo sin
**contingencia** es una intención, no un plan. Un riesgo sin **owner** no se
cierra.

### 0.2 Escalas

Probabilidad (`P`) e impacto (`I`). En las tablas se usa `A` = Alto, `M` =
Medio y `B` = Bajo:

| Valor | Probabilidad | Impacto |
| --- | --- | --- |
| **A** | Alta: > 50 %, o ya ocurrió en NOCTYRA/repo | Alto: bloquea release, rompe audio, identidad o entrega |
| **M** | Media: 20–50 %, plausible en el primer prototipo | Medio: degrada calidad, requiere rework acotado |
| **B** | Baja: < 20 %, requiere condición rara | Bajo: molestia, documentación o pulido |

Score = `P × I`, con A=3, M=2, B=1:

| Score | Nivel | Regla de gestión |
| ---: | --- | --- |
| 9 | **Crítico** | Gate obligatorio antes de WP9/WP11; no se acepta sin evidencia |
| 6 | **Alto** | Spike o test obligatorio antes del WP afectado |
| 4 | **Medio** | Test dentro del WP; revisión en gate |
| 2–3 | **Bajo** | Seguimiento documental; se acepta con nota |
| 1 | **Mínimo** | Solo registrar |

### 0.3 Owners

Los owners son **roles**, no agentes. En un proyecto de un solo agente varios
roles recaen en el mismo agente; eso es precisamente el riesgo `PROJ-01`.

| Código | Rol | Responsabilidad |
| --- | --- | --- |
| **ARQ** | Arquitecto / tech lead | Contratos, decisiones estructurales, ADRs |
| **DSP** | DSP lead | Motores, estabilidad, alias, determinismo |
| **RT** | RT/perf lead | Allocations, locks, CPU, memoria, latencia |
| **UI** | UI lead | Editor, resize, accesibilidad, visualizadores |
| **PROD** | Producto/QA | Identidad, presets, escucha, loudness, mono |
| **BUILD** | Build/release | CI, bundles, PKGBUILD, AppImage, probe |
| **PM** | Project lead | Scope, dependencias, evidencia |
| **LEGAL** | Legal/licencias | GPL, VST3 SDK, marcas, originalidad |

### 0.4 Work packages y olas

La Fase A usa la numeración WP0–WP14 del plan de implementación (no la WP0–WP12
de §14.1 de la arquitectura):

| Fase | IDs | Alcance | Fuente autoritativa |
| --- | --- | --- | --- |
| **Fase A — baseline v0.2.1** | WP0–WP14 | Scaffolding, contrato 133, motores, colapso, cadena, plugin, UI, presets, packaging, QA | Plan de implementación §0.6 y §2 |
| **Fase B — ola v2** | R0–R10 | Research/A-B, contrato 144/bypass, capas A–E, choreography/11 controles, integración, UI/presets, QA perceptual | Plan de implementación §12 |

No se usa un WP nuevo para la ola v2. Los IDs `R0`–`R10` son los únicos
autorizados para la identidad; los riesgos de ejecución de la Fase A usan
`XR1`–`XR18` en el plan §10.1 para no colisionar. Un riesgo de este registro cita `R` cuando afecta
la ola v2 y `WP` cuando afecta el baseline.

### 0.5 Estados de un riesgo

`Abierto` → `Mitigado` (hay evidencia) → `Aceptado` (decisión explícita) o
`Cerrado` (ya no aplica). Si el trigger se cumple: `Materializado` y se activa
la contingencia. Ningún riesgo crítico del baseline puede quedar en `Abierto` al
pasar el gate G1; ningún riesgo crítico de la ola v2 puede quedar en `Abierto` al
pasar `V-G6`.

### 0.6 Advertencia sobre los presupuestos

Las cifras de CPU de §13 son **presupuestos de arquitectura**, no mediciones.
La experiencia de NOCTYRA es la referencia: 8 notas × 5 unison a 2× midieron
**47,38 %** de un núcleo en la mejor pasada y **49,37 %** en la peor. Un
instrumento de 16 voces con cuatro motores, banco modal y colapso no puede
asumir que entra en CPU solo porque la suma teórica lo permita. El riesgo
`CPU-01` es el riesgo número uno del baseline.

La ola v2 agrega un scheduler multi-reloj y cinco capas sobre ese mismo techo.
No se asume que el scheduler sea gratis: `CPU-06` exige medir desde R2 y tratar
cada capa como un costo nuevo, no como un “efecto” sin presupuesto.

---

## 1. Registro de riesgos

La **categoría** de cada riesgo está dada por la subsección (técnico, producto,
proyecto, legal); la matriz de §6.2 la repite en una columna para permitir el
orden global. Cada fila incluye trigger observable, mitigación, contingencia,
owner sugerido y WP relacionado.

### 1.1 Riesgos técnicos

| ID | Riesgo | P | I | Trigger observable | Mitigación | Contingencia | Owner | WP |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `CPU-01` | 16 voces con 16 modos y 4 air voices a 2× exceden el presupuesto global | A | A | `cpu_profile_16_voices` > 55 % (objetivo) u > 70 % (fallo) con 8 modos; > 75 % con 16 modos | Presupuesto por motor, medir desde WP4, `quality`/`resonator_modes`/`voice_count` como válvulas; no diseñar UI final antes de S1 | Default 12 voces u 8 modos; 1× con ADAA; recortar CA a 2 air voices | RT | WP12, WP4 |
| `CPU-02` | El banco modal per-voice domina el costo: 1,6 %/voz con 8 modos y 2,8 %/voz con 16 | A | A | CR aislado > 26 % con 16 voces/8 modos o > 45 % con 16 modos | TPT SVF barato, modos apagados por material, normalización de ganancia, benchmark de 4/8/16 modos antes de UI | Banco compartido por bus solo si S1 demuestra que la identidad por nota se conserva; si no, bajar voces | DSP | WP4, WP12 |
| `CPU-03` | 4× y buffers de colapso/reverb producen cache pressure y picos > 90 % | M | A | 8 voces/4× > 55 % o 16 voces/4× > 90 %; picos de CPU por bloque | Reservar buffers al máximo en `prepare`; 4× solo opcional; perfilado con `perf`; medir cache misses | 2× máximo en v1; 4× como modo offline/standalone | RT | WP12 |
| `CPU-04` | Bloques pequeños (64/128) y control-rate de 16 frames agregan overhead por voz | M | M | Bloque 64 > 10 % más caro que bloque 512 en el mismo patch | Chunks de control alineados; evitar ramas por sample; medir 1/32/64/512/2048 | Subir `CONTROL_BLOCK` a 32 solo si el zipper lo permite | RT | WP12, WP2 |
| `CPU-05` | Varias instancias en una sesión real (2–4) saturan el núcleo | M | M | 2 instancias con 16 voces > 80 % total; host reporta overloads | Modo `quality` conservador por defecto; CPU meter visible; documentar presupuesto por instancia | Limitar voces por instancia o recomendar 8 voces en sesiones múltiples | RT | WP12, WP9 |
| `RT-01` | Allocations, locks, I/O o `format!` se cuelan en `process` | M | A | Allocator counter > 0; lock detector; `Vec`/`Box`/`String`/`println!` en ruta de audio; `Instant` por sample | Reglas de §9.1, arrays fijos, `prepare` para todo, SPSC/atómicos; test `realtime_safety.rs` desde WP2 | Rediseñar la ruta que aloca; si el costo es alto, mover a `prepare` o a un ring lock-free | RT | WP12, WP1 |
| `RT-02` | Un panic, NaN o Inf en audio mata la instancia o el host | M | A | `nan_events` > 0; panic en soak; muestra no finita en 10 min | Índices acotados, `get`/clamp, guardas por etapa, `kill()` de voz, reset de efecto; test de 10 min | Silenciar la voz/etapa y publicar contador; nunca `unwrap` en audio | DSP | WP2, WP12 |
| `RT-03` | Denormals en colas de resonadores y reverb disparan CPU | M | M | `flush_denormal` no aplicado; pico de CPU en tail; muestras < 1e-20 | `flush_denormal` en estados y salidas, DC blocker, test de cola larga | Forzar flush global al final del bloque; acortar colas máximas | DSP | WP4, WP8 |
| `DSP-01` | Banco modal inestable con Q alto, feedback 0,85 y material inarmónico | M | A | Salida de CR crece > 0 dBFS en 10 min; autooscilación; NaN; DC | TPT SVF, Q máx. 80, feedback ≤ 0,85, normalización por modo, DC blocker; soak con peor caso | Bajar feedback máximo a 0,75; limitar modos; reset del banco al detectar no finito | DSP | WP4 |
| `DSP-02` | Colapso con feedback 0,95 se descontrola, acumula DC o autooscila | M | A | Crecimiento de salida o DC > −80 dBFS; NaN con freeze; cola infinita | Límite duro 0,95, damping en el lazo, DC blocker, `is_finite`, presupuesto de ganancia por etapa; soak de 10 min | Bajar feedback a 0,90; freeze con ganancia compensada; reset de buffers | DSP | WP7 |
| `DSP-03` | La interacción CR → TC → reverb acumula energía y “embarra” el sonido | M | M | Tail crece > +3 dB en 60 s con freeze y reverb; mezcla sin retorno a −60 dB | Orden de cadena, damping, límites de feedback, medir energía por etapa; presets extremos como test | Ruteo send/parallel con corte; limitar freeze; reverb pre-TC si la identidad lo permite | DSP | WP7, WP8 |
| `DSP-04` | Modos de CR por encima de Nyquist se pliegan o se vuelven inestables | M | M | Frecuencia de modo > 0,45 × sample rate; alias medido en CR; pitch errático en notas altas | Clamp a 0,45 × SR, omitir modos fuera de banda, `cr_key_track` acotado; test a 44,1/192 kHz | Reducir `mode_count` en registros altos; folding controlado | DSP | WP4 |
| `ALIAS-01` | Wavefold/fracture de DF aliasa por encima de los objetivos | A | M | Residual > −55 dB a 2× o > −70 dB a 4× para fold/fracture | 2×/4×, ADAA, límite de fold, PolyBLEP, test de alias desde WP3 | Limitar rango de fold/fracture; agregar 2× local en DF; suavizar discontinuidad | DSP | WP3 |
| `ALIAS-02` | La saturación de la cadena a rate base aliasa | M | M | Drive alto con señal brillante > −60 dB de alias a 2× | ADAA/tanh, oversampling local 2× si el test falla, filtro de entrada | Bajar drive máximo o insertar stage 2× con compensación de latencia | DSP | WP8 |
| `LAT-01` | Latencia/PDC mal reportada al cambiar oversample | M | A | Probe/host reporta distinto de 0 o 50 samples; desalineación > 1 sample | `latency_samples()` único, `set_latency_samples` en `activate` y al cambiar; test en host | Forzar 2× fijo en v1; deshabilitar cambio runtime | ARQ | WP7, WP11 |
| `LAT-02` | Limiter zero-lookahead no controla peaks ni evita clipping | M | M | Peak > −1 dBFS; muestras fuera de [−1, 1]; pumping audible | Soft-knee, ceiling, medición de peak por bloque, test de acorde 16 voces | Subir ceiling o añadir saturación final; limiter con 1 ms de lookahead si el host lo compensa | DSP | WP8 |
| `RNG-01` | RNG no determinista o streams correlacionados entre motores | M | M | Dos renders difieren más allá de FMA; correlación > 0,5 entre streams; seeds dependientes de tiempo/dirección | `XorShift32`, semilla por voz de §9.4, offsets por stream, sin `rand`, test de determinismo | Aislar streams por motor; fijar seed en tests; documentar límite FMA | DSP | WP2, WP6 |
| `DET-01` | El render depende del block size, del orden de eventos o del transporte | M | M | Bloque 1 vs 2048 difiere > −60 dB; mismo MIDI da distinto resultado; fase de LFO salta | Procesar por sample/timing, estado independiente del block, transporte snapshot, tests de matriz | Subdividir a 2048 y fijar orden; free-run si el transporte no es confiable | DSP | WP12, WP6 |
| `MUS-01` | El colapso no comunica “tiempo roto”: suena a reverb rara o a loop | A | A | Test ciego < 70 % lo distingue de reverb/loop; feedback “esto es un delay” | Prototipo A/B de freeze, difusión y pitch drift antes de integrar; presets extremos; criterio de “no caos gratuito” | Simplificar a una firma clara: freeze + time-warp + pulso, sin capas ambiguas; renombrar el control si no cumple | DSP/PROD | WP7, WP10 |
| `FRZ-01` | Freeze deja el instrumento “trabado” o con estado ambiguo | A | M | Freeze on/off no vuelve a −60 dB en 2 s; UI no refleja el estado; usuario no sabe cómo salir | `tc_freeze` toggle, `tc_freeze_amount`, panic/reset, reset al cambiar preset, indicador UI | Freeze momentary en vez de latching; botón “release” dedicado; fade de salida | DSP/UI | WP7, WP9 |
| `OVS-01` | Decidir oversampling por motor vs bus demasiado tarde fuerza rework de latencia y CPU | M | A | Cambio de topología después de WP3/WP7; latencia por motor > 50 samples; CPU sube > 10 % | Prototipo S3 con bus y por-motor; medir alias, latencia y CPU; decidir antes de WP7 | Si por-motor gana, compensar latencia por etapa o fijar 2× bus como única opción v1 | ARQ | WP3, WP7, WP12 |
| `PAR-01` | 133 parámetros y 6 macros generan colisiones, defaults no musicales o automatización inmanejable | M | M | Test de contrato falla; un macro mueve > 1 parámetro con conflicto; default < −30 dBFS o clip | Tabla §7.11 como contrato, test de contrato WP1, auditoría de macros, defaults medidos | Reducir alcance de macros; mover parámetros a Advanced; no cambiar IDs | ARQ | WP1 |
| `PAR-02` | Deriva de IDs entre docs, código, presets y tests | M | M | `parameter_contract.rs` falla; ID en doc ausente en código; preset con ID desconocido | IDs estables, test de conteo/unicidad, `validate.py`, revisión de §7 en cada WP | Migración con bump de schema; mantener alias deprecated | ARQ | WP1, WP10 |
| `PRES-01` | Schema o loudness de presets inconsistente; saltos al cambiar preset | M | A | Peak > −0,5 dBFS; spread > 3 LU; warnings de `validate.py`; clip al cambiar | 10 presets, peak/RMS/LUFS, limiter, normalización por preset, `validate.py` en CI | Re-medir y normalizar; si el spread no baja, agrupar por categoría con gain trim | PROD | WP10 |
| `UI-01` | 8 páginas y 133 parámetros producen sobrecarga y baja descubribilidad | A | M | Test de usabilidad < 4/5 tareas; usuarios no encuentran collapse/macros; > 2 min al primer sonido | Macros siempre visibles, páginas por motor, Advanced drawer, jerarquía visual, test de snapshot y tareas | Fusionar páginas; convertir controles secundarios en drawer; presets como onboarding | UI | WP9 |
| `UI-02` | Resize/zoom/HiDPI recorta controles o rompe el canvas | M | M | Control clippeado a 1000×640; 125/150/200 % DPI; snapshot no coincide; host rechaza resize | Canvas 1280×800, mínimo 1000×640, scroll si alto < 640, layout relativo, tests de resize | Fijar tamaño mínimo; reflow de páginas; letterbox consistente | UI | WP9 |
| `HOST-01` | El host no manda transporte o manda tempo inválido | M | M | `transport()` es `None`; tempo ≤ 0; LFO sync deriva > 1 ms | Fallback 120 BPM, free-run con fase acumulada, UI indica “free” | Deshabilitar sync y mostrar estado; no bloquear nota | ARQ | WP6 |
| `HOST-02` | Saltos o loops de transporte producen discontinuidad de fase o click | M | M | Salto de fase > 0,02 por sample al loop; click audible | Detectar `pos_beats` discontinuo, re-sincronizar con fade, fase continua si free-run | Ignorar sync en el bloque de salto y recuperar suave | DSP | WP6 |
| `MPE-01` | Colisiones de canal/note ID y retriggers duplicados en MPE | M | M | Notas perdidas o duplicadas en test de 32 note-ons; note ID colisiona; expresión va a la voz equivocada | Master 1/16, miembros 2–15, `VoiceID::id()` o fallback, retrigger si misma ID, 64 slots | Desactivar MPE y usar canal único; mapear pressure a channel pressure | DSP | WP2 |
| `MPE-02` | Host no-MPE o pressure de canal se interpreta mal | M | M | Pressure ignorada; aftertouch mueve todas las voces; pitch bend global | Fallback documentado, `MidiConfig::MidiCCs`, tests con y sin MPE | Mapear pressure a modulación global; no prometer MPE en host no-MPE | DSP | WP2 |
| `STATE-01` | Migración de estado rompe proyectos guardados | M | A | Proyecto guardado con ID viejo carga mal; round-trip de estado falla; preset con semántica cambiada | IDs estables, schema versionado, migrador en `presets.rs`, test de round-trip | Mantener ID deprecated oculto; no reutilizar IDs; documentar migración | ARQ | WP1, WP10 |
| `FMT-01` | El scanner clasifica Fracture como efecto o el bundle pierde identidad | A | M | Probe/host reporta categoría distinta de `Instrument/Synth`; scanner lo lista como efecto | Agregar `"fracture"` a `INSTRUMENT_HINTS`; `VST3_SUBCATEGORIES`; probe como criterio | Incluir “Synth” en display name como fallback; corregir cache del scanner | BUILD | WP11 |
| `FMT-02` | CLAP opcional se entrega sin validar y rompe soporte | M | B | `klyntone-clap-probe` falla; estado/editor distinto; crash en host CLAP | Feature `clap` separada; no packaging hasta probe; VST3 primero | Dejar CLAP como feature de desarrollo para v0.2 | BUILD | WP11 |
| `PLT-01` | Solo Linux en CI; Windows/macOS divergen en build, paths o DSP | A | M | Build Win/macOS falla; tests de sample rate distintos; bundle no carga | CI multi-OS, tests de paths, evitar suposiciones de endianness/alineación, documentar toolchain | Limitar v1 a Linux oficial y declarar Win/macOS “experimental” | BUILD | WP0, WP12 |
| `PLT-02` | Scanner, resize o editor tienen quirks por host | M | M | Editor no abre; resize rechazado; scanner lento; host congela al escanear | Probe + matriz de hosts, editor sin locks, cache, tamaño estable | Fallback a editor fijo; excluir host problemático del soporte v1 | BUILD/UI | WP11, WP9 |
| `PKG-01` | Packaging/CI no incluye Fracture; instalación limpia no encuentra el bundle | A | M | `install-user.sh`/PKGBUILD/AppImage no copian Fracture; CI no compila el workspace | Agregar job de plugin, scripts de bundle, instalación en prefijo limpio; probar `~/.vst3` y `/usr/lib/vst3` | Instalación manual documentada; bundle-only release | BUILD | WP0, WP11 |
| `MEM-01` | Memoria > 40 MiB a 4× o crecimiento por bloque | M | M | > 24 MiB a 2×; > 40 MiB a 4×; RSS crece entre bloques | Buffers reservados al máximo en `prepare`, sin realloc, medir RSS | Bajar 4×; compartir buffers entre voces donde sea seguro | RT | WP12 |
| `VOICE-01` | Voice stealing produce clicks o notas perdidas | M | M | `max_abs_diff` > 0,05 en 32 note-ons; picos > 0,1; nota nueva no suena | Fade 2 ms, reset de fase en cruce por cero, envelope a 0 antes de reutilizar, tests | Fade 5 ms; robo con crossfade; limitar polifonía efectiva | DSP | WP2 |
| `SYNC-01` | Modulación control-rate (16 frames) produce zipper en pitch/cutoff | M | M | Zipper > −60 dB en barrido rápido; escalones audibles | Interpolación lineal, smoothing 12–30 ms, profundidades acotadas, test de macro/cutoff | Bajar `CONTROL_BLOCK` a 8; suavizar más; limitar rate de LFO | DSP | WP6 |
| `SAMPLE-01` | 192 kHz inestable o 44,1 kHz con alias/pitch incorrecto | M | M | Error de pitch > 1 cent; envelope fuera de 2 %; NaN a 192 kHz | Coeficientes desde SR, clamp 0,45 × SR, test 44,1/48/96/192 y bloques 1–2048 | Limitar SR soportado a 96 kHz; documentar | DSP | WP12 |
| `DEP-01` | `klyntone-synth-core` cambia de API o diverge de NOCTYRA | M | M | Cambio de API obliga a tocar > 2 WPs; primitivas duplicadas con resultados distintos | Versión 0.1 sin promesa estable, tests de primitivas, NOCTYRA no se toca en v1 | Copiar primitivas a Fracture y congelar; adoptar el crate después | ARQ | WP0, WP3 |
| `PERF-01` | La metodología de benchmark da falsos positivos por carga de máquina o `Instant` mal usado | M | M | Resultados varían > 20 % entre pasadas; medición con `Instant` por sample | Máquina de referencia, 3 pasadas, mediana, contador de ciclos, documentar carga | Repetir en máquina aislada; usar peor pasada para decidir | RT | WP12 |

### 1.2 Riesgos de producto y calidad

| ID | Riesgo | P | I | Trigger observable | Mitigación | Contingencia | Owner | WP |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `PROD-01` | Identidad sonora débil: “otro synth cinematográfico” sin firma reconocible | A | A | Test ciego: < 60 % lo identifica como Fracture; comentarios “genérico” | Tres firmas obligatorias: gesto de colapso, material resonante, transient+shatter; A/B contra referencias; presets extremos | Reducir alcance a una firma fuerte (colapso) y simplificar el resto; no competir en amplitud | PROD | WP10, WP7 |
| `PROD-02` | Los 10 presets no demuestran el motor; todos suenan al mismo patch | A | A | < 7/10 presets usan de forma audible CR/CA/TC; testers no distinguen categorías | Matriz de cobertura por motor y categoría; presets con ajustes clave de §11.3; escucha comparativa | Rehacer el banco; agregar 2 presets extremos y 1 “dry” de contraste | PROD | WP10 |
| `PROD-03` | “Glitch genérico”: fracture/wavefold se usa como ruido o efecto barato | A | M | > 30 % de feedback “ruido/glitch”; el gesto no es musical; fold siempre al máximo | Fracture como modificador tímbrico, no fuente de ruido; límites de fold; intervalos musicales; presets que muestren control | Restringir rango de fold; añadir cuantización musical al collapse; quitar presets “caóticos” | PROD | WP3, WP10 |
| `PROD-04` | Fatiga auditiva por dureza, densidad o energía constante en 4–8 kHz | A | M | Sesión de 30 min: fatiga > 3/5; quejas de “harsh”; energía espectral alta sostenida | Damping, limiter, default −6 dB, tilt/eq, presets con espacio; test de fatiga | Bajar brillo por defecto; suavizar transient; rebalancear presets | PROD | WP10, WP8 |
| `PROD-05` | Incompatibilidad mono por spread, chorus y reverb en oposición de fase | M | M | Suma mono con notch > 6 dB o pérdida > 3 dB; correlación negativa | Medir mono en todos los presets; M/S, width acotado, chorus con fase controlada; bass mono | Reducir width máximo; corregir chorus; limitar spread de CR | PROD | WP8, WP10 |
| `PROD-06` | Loudness inconsistente y limiter pumping entre presets/velocity | M | M | Spread > 3 LU; gain reduction > 6 dB; salto al cambiar preset | Peak/RMS/LUFS por preset, gain trim, limiter, velocity curve; test de cambio | Normalizar por categoría; bajar master; rediseñar limiter | PROD | WP10, WP8 |
| `PROD-07` | Curva de aprendizaje alta; documentación insuficiente; accesibilidad débil | M | M | Usuario no encuentra collapse/macros; > 2 min al primer sonido; teclado incompleto | Onboarding por presets, tooltips, `WidgetInfo`, navegación por teclado, README y guía | Tutorial embebido; simplificar página Perform; atajos visibles | UI | WP9, WP11 |
| `PROD-08` | “Autónomo” se interpreta como generador MIDI/arpegiador | M | M | Usuarios piden MIDI out/arp; expectativa equivocada en README | Lenguaje explícito en README/UI: autonomía de timbre, no de eventos; no llamarlo “generative” | Añadir FAQ; renombrar “autonomous” en marketing | PROD | WP11 |

### 1.3 Riesgos de proyecto

| ID | Riesgo | P | I | Trigger observable | Mitigación | Contingencia | Owner | WP |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `PROJ-01` | Dependencia de un solo agente: bus factor 1, contexto perdido o fallo de handoff bloquea todo | A | A | Un solo agente puede build/release; no hay handoff; nadie más retoma el trabajo | Documentar decisiones, scripts reproducibles, ADRs, tests; handoff drill: otro agente build desde docs en una sesión | Reducir scope a v0.1 Linux VST3; congelar features; priorizar docs y CI | PM | Todos |
| `PROJ-02` | Interfaces inestables (`ParamSnapshot`, `SynthEvent`, `Voice`, `ModFrame`, `SharedState`) causan rework | A | M | Cambio de interfaz después de WP2 obliga a tocar > 1 WP; tests rotos por firma | Congelar contratos al final de WP1/WP2; contract tests; ADR para cambios;_versionado_ | Adaptador temporal; no romper IDs; aceptar deuda acotada | ARQ | WP1, WP2 |
| `PROJ-03` | Docs desactualizadas: arquitectura, §7, presets y código divergen | A | M | Dos revisiones consecutivas con mismatch; ID en doc ausente; README viejo | Docs-as-code: cada WP actualiza §7/§15 y este registro; checklist de PR; `validate.py` | Congelar docs en release; generar tabla de IDs desde código | PM | WP1, WP11 |
| `PROJ-04` | Scope creep: user presets, CLAP, arp, más motores, MPE extras, más modos | A | A | Feature fuera de §1.4 aceptada sin WP/gate; scope +10 %; “ya que estamos” | Lista de no objetivos §1.4 visible; change request con impacto; defer list explícita | Cortar a v0.1: VST3 Linux, 10 presets, sin user bank, sin CLAP | PM | Todos |
| `PROJ-05` | Camino crítico subestimado; WP0→1→2→4→7→10→11 se serializa | A | M | S1/S2 no dan evidencia; UI empieza antes de CPU; interfaces se reabren | Complejidad declarada por WP, spikes antes de UI, gates G0–G3, no paralelizar lo que depende de CPU | Reducir voces/modos; recortar páginas; posponer packaging no-Linux | PM | Todos |
| `PROJ-06` | Regresión en NOCTYRA o workspace raíz por cambios de infraestructura | B | M | `cargo test --workspace` falla; NOCTYRA no compila; bundle roto | No tocar engine de NOCTYRA; crate nuevo; CI separado; tests de ambos | Revertir cambio; aislar en workspace independiente | BUILD | WP0 |
| `PROJ-07` | Evidencia de QA no reproducible (renders, benchmarks, snapshots) | M | M | No se puede repetir un resultado; falta commit/máquina; WAVs sin README | Guardar comando, commit, specs, 3 pasadas, artefactos en `renders/` y logs | Re-medir en máquina de referencia; marcar evidencia como no concluyente | RT | WP12 |

### 1.4 Riesgos legales y de licencias

| ID | Riesgo | P | I | Trigger observable | Mitigación | Contingencia | Owner | WP |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `LEG-01` | Incompatibilidad GPL-3.0-or-later con VST3 SDK o con la distribución | B | A | Binario sin oferta de fuente; aviso VST3 ausente; licencia contradictoria | Usar opción GPL-3.0 del SDK; `THIRD_PARTY_LICENSES.md`; fuente disponible; aviso de marca Steinberg | Publicar solo fuente + build script; revisar con legal antes de binario | LEGAL | WP11 |
| `LEG-02` | Auditoría de licencias incompleta (nice-plug, egui, serde, png, CLAP, fonts) | M | M | Dependencia sin entrada; licencia desconocida en `cargo metadata`; falta aviso | Inventario por dependencia; `cargo deny`/revisión; notificaciones en el repo | Retirar dependencia problemática; reemplazar por alternativa compatible | LEGAL | WP0, WP11 |
| `LEG-03` | Código o algoritmo de terceros copiado sin procedencia | M | A | Similitud con fuente externa; falta nota de origen; copia de NOCTYRA sin trazabilidad | Implementación propia desde papers/diseño; registro de referencias; revisión de similitud; NOCTYRA se reutiliza con licencia y nota | Reescribir la parte afectada; documentar clean-room; retirar el código | LEGAL/DSP | WP0, WP3 |
| `LEG-04` | Nombres de presets o metadatos infringen marcas, películas o artistas | B | M | Nombre igual a film/track/artista; queja de marca; tag engañoso | Nombres originales; revisión de lista; sin marcas de terceros; tags descriptivos | Renombrar preset; actualizar metadata; no usar “inspired by X” | PROD | WP10 |
| `LEG-05` | Samples o grabaciones se cuelan en assets, presets o QA | B | A | Archivo `.wav/.sfz/.sf2/.mp3/.flac` en repo; audio input; preset con sample | Límite duro §1.2; chequeo CI de extensiones; QA renders fuera del producto; revisión de assets | Eliminar archivo; regenerar; auditar historial | LEGAL/PROD | WP10, WP12 |
| `LEG-06` | Patente o trade dress sobre síntesis modal, time-stretch o estética | B | M | Reclamo de patente; diseño confundible con producto existente | Algoritmos genéricos/publicaciones; diseño original; revisión de libertad de operación | Rediseñar la etapa; licenciar; retirar el gesto conflictivo | LEGAL | WP0 |
| `LEG-07` | Conflicto de marca con “Fracture” o “Klyntone” | B | M | Oposición/takedown; búsqueda de marca con conflicto | Búsqueda USPTO/EUIPO antes de v0.1; nombre descriptivo/original; sin logos ajenos | Renombrar producto; mantener IDs internos; comunicar cambio | LEGAL | WP11 |

### 1.5 Riesgos de identidad y migración v2

Estos riesgos nacen con la ola v2. No reemplazan los del baseline: los extienden
con triggers perceptuales, de contrato y de CPU propios de las capas A–E y del
scheduler multi-reloj.

| ID | Riesgo | P | I | Trigger observable | Mitigación | Contingencia | Owner | WP/R |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `IDN-01` | El motor v2 suena a **glitch genérico**: bleeps, repeats, stutter de edición o pared de efectos | A | A | ≥ 30 % de oyentes describe “glitch/ruido”; IOI CV < 0,15 o histograma con pico estrecho; no hay etapa reconocible en 20 s; A/B no lo distingue de un plugin de glitch | Scheduler C0–C4 con offsets de fase; log-normal; pitch/pan/duración variables por evento; silencio compuesto; una capa domina; A/B ciego desde R0 | Recortar SHATTER/DENSITY; reducir capas simultáneas a 2; volver a tres firmas (impacto, tearing, void); no promover presets | PROD/DSP | R2, R3, R7, R10 |
| `IDN-02` | **Stutter predecible**: grilla 1/16 disfrazada, C0 domina, C1–C4 en fase, densidad constante | A | A | IOI CV < 0,25 en Fracture; pico en 125 ms/1/16; el oyente marca el pulso; densidad constante ±10 %; lag-1 autocorrelación > 0,3 | C1–C4 desfasados por stream; σ 0,18–0,83; refractory 6–12 ms; aceleración/desaceleración no lineal; lock 0,2–2 s; EVOLUTION modula densidad | Bajar DENSITY, subir INSTABILITY, agregar gaps; si persiste, cambiar la topología de relojes, no agregar capas | DSP | R2, R7 |
| `IDN-03` | **Capas desbalanceadas**: A/B/C/D/E compiten, “demo de features”, high-mid constante | A | M | ≥ 3 capas dentro de 3 dB; el oyente no puede nombrar 3 funciones; energía 4–8 kHz constante > 30 s; la suma mono se hunde | Matriz de presencia por etapa; una domina, una contrapunta, una desaparece; ducking por evento; separación espectral; cupos de high-mid | Bajar capas simultáneas a 2; mutear D durante el ataque; recortar RESONANCE; rebalancear presets | DSP/PROD | R2–R7 |
| `CPU-06` | **Exceso de CPU de la ola v2**: el scheduler y las cinco capas superan el presupuesto y el baseline | A | A | 16 voces/2× > 65 % en la máquina de referencia o > 10 puntos sobre v0.2.1; picos > 90 %; 1 voz > 7 %; denormals en colas | Presupuesto de eventos por bloque; scheduler control-rate con onsets sample-accurate; A/B por voz y C/E globales; capas apagables; `quality`; medir desde R2 | Bajar densidad máxima a 18/s; desactivar D con 16 voces; 12 voces; 1× con ADAA; recortar capas | RT | R2–R8, R10 |
| `MIG-01` | **144 IDs y migración**: colisión, default incorrecto, preset v1 con semántica cambiada, estado roto | M | A | `parameter_contract` falla; ID duplicado o fuera de orden; preset v1 suena distinto con `id_fracture=0`; state round-trip falla; probe reporta ≠ 144 | Append-only al final; golden de IDs/defaults; `identity_version`; parser tolerante; migrador explícito; test de contrato y de preset v1; no renombrar `macro_*` | Revertir a 133 + feature flag; mantener IDs nuevos ocultos; bump de schema y migración manual | ARQ | R1, R8 |
| `MIG-02` | **Bypass `id_fracture=0` no exacto**: null test falla, click al conmutar, CPU no se libera | M | A | Null test > −120 dBFS; diferencia audible/click al pasar 0↔0,01; CPU en bypass > baseline + 1 %; estado no restaura | Ruta baseline separada; gate en frontera de bloque; crossfade 10–30 ms; bypass estático por preset; null test con misma semilla/MIDI; telemetría | Hacer bypass solo por preset (no automatizable); deshabilitar conmutación runtime; documentar | DSP/ARQ | R1, R8 |
| `REF-01` | **La referencia creativa se cuela**: samples, melodías, nombres, audio de la película, presets “inspired by” | M | A | Archivo de audio en repo/presets; nombre igual a film/artista; A/B usa audio comercial; similitud melódica; queja legal | Abstracción de relaciones perceptuales; sin samples; nombres originales; referencias solo públicas/descriptivas; revisión legal; checklist de originalidad | Eliminar contenido, renombrar, rehacer preset, auditar historial | LEGAL/PROD | R0, R9 |
| `VAL-01` | **Validación perceptual no concluyente**: pocos oyentes, sesgo de orden, métricas verdes pero identidad no | A | A | < 6 oyentes; no ciego; orden fijo; descripciones antes de rúbrica ausentes; < 70 % identidad/tiempo; > 30 % genérico | Protocolo §9: 6–10 oyentes, 2 sin contexto, 3 sistemas, orden aleatorio, descripción libre, métricas objetivas; baseline v0.2.1; mismo seed/MIDI/ganancia | Repetir con más oyentes; tratar como fallo; no promover presets; simplificar identidad | PROD | R0, R10 |
| `UI-03` | **UI sobrecargada**: 11 controles + 133 parámetros, página IDENTITY ilegible, usuarios no encuentran FRACTURE/VOID | A | M | > 2 min al primer sonido; usuarios no encuentran 3 controles; snapshot con > 2 grupos compitiendo; 11 knobs al mismo nivel; overflow a 1280×800 | Rail IDENTITY 2×6 con FRACTURE héroe y cuatro grupos (GESTO/TIEMPO/MATERIA/GRAVEDAD); progressive disclosure en ADVANCED; test de tareas; snapshot | Rail reducida + drawer; ocultar controles avanzados; no agregar páginas | UI | R9 |

---

## 2. Análisis de los riesgos técnicos dominantes

### 2.1 CPU: la suma teórica ya está al límite

Presupuesto por motor según §6 y §13, a 48 kHz y 2×, contando un núcleo como
100 %:

| Etapa | Costo por voz | 16 voces, 8 modos, 2 air | 16 voces, 16 modos, 4 air |
| --- | ---: | ---: | ---: |
| Digital Fracture | 0,7 % | 11,2 % | 11,2 % |
| Cinematic Resonance | 1,6 % / 2,8 % | 25,6 % | 44,8 % |
| Cosmic Atmosphere | 0,5 % / 0,9 % | 8,0 % | 14,4 % |
| Procedural Transient | < 0,1 % | ≤ 1,6 % | ≤ 1,6 % |
| Temporal Modulation | < 0,05 % | 0,8 % | 0,8 % |
| **Subtotal voces** | | **47,2 %** | **72,8 %** |
| Temporal Collapse | global | 1,5 % | 1,5 % |
| Chain (reverb incluida) | global | 2,0–3,0 % | 2,0–3,0 % |
| Limiter/master | global | 0,3 % | 0,3 % |
| **Total estimado** | | **51,0–52,0 %** | **76,6–77,6 %** |

Lectura:

- El caso “16 voces, 8 modos, 2 air” queda apenas **3–4 puntos** por debajo del
  objetivo de 55 % de §13.1. Cualquier overhead de host, control-rate,
  contabilidad de CPU o una pasada más de optimización lo saca del objetivo.
- El caso “16 voces, 16 modos, 4 air” **supera el objetivo de 75 %** antes de
  sumar overhead del host. El límite de fallo de 90 % queda a 12–13 puntos, y
  una sesión real con otra instancia o un buffer chico lo alcanza.
- La cadena y el colapso no escalan con voces, pero la reverb es la parte más
  cara de la cadena y compite por cache con los buffers de delay.
- El presupuesto no incluye el costo de `VoiceManager`, el split por evento, la
  modulación por voz ni el copiado/mezcla estéreo. Son costos pequeños, pero
  existen.

Conclusión: `CPU-01` y `CPU-02` son críticos y deben resolverse con medición
antes de WP9. La arquitectura debe estar preparada para que el default sea
**8 modos y 12 voces** si el benchmark no da margen; bajar `MAX_VOICES` es un
cambio de constante, no de schema, y la UI ya soporta 16.

### 2.2 Estabilidad de resonadores y colapso

Los dos motores con feedback son los que pueden romper el audio:

- **CR:** 16 modos en paralelo, Q hasta 80, feedback de `cr_resonance` hasta
  0,85, materiales inarmónicos y tracking de pitch. La combinación de Q alto,
  modos cercanos y feedback puede acumular energía en una banda. Mitigación:
  TPT SVF (estable por construcción), ganancia normalizada por modo, límite de
  feedback, DC blocker y `kill()` si la voz deja de ser finita. La contingencia
  es bajar el feedback máximo y limitar el número de modos en registros altos.
- **TC:** feedback hasta 0,95, delay modulado, allpass de difusión y freeze. Es
  el motor con más probabilidad de autooscilación o DC. Mitigación: límite duro,
  damping en el lazo, compensación de ganancia, `is_finite`, reset de buffers y
  soak de 10 minutos con freeze y feedback máximo. La contingencia es bajar a
  0,90 y hacer el freeze momentary.
- **Interacción:** CR alimenta TC y TC alimenta la reverb. Un freeze con reverb
  larga puede crecer durante minutos. Hay que medir energía por etapa y definir
  un techo de cola; no alcanza con que cada etapa sea estable por separado.

### 2.3 Real-time safety

La arquitectura prohíbe allocations, locks, I/O y `format!` en audio. El riesgo
no es de diseño, es de **implementación**: es fácil introducir un `Vec` en el
voice manager, un `Mutex` en el shared state, un `println!` de debug o un
`Instant::now()` por sample. NOCTYRA ya demostró el patrón correcto
(`prepare`, arrays fijos, atómicos, ring SPSC), pero también demuestra que el
patrón se rompe si no hay un test que lo impida.

Medidas obligatorias:

- `realtime_safety.rs` con allocator counter y detector de locks desde WP2.
- `nice-plug/assert_process_allocs` cuando esté disponible.
- Prohibir `Vec`, `Box`, `String`, `format!`, `HashMap`, `Mutex`, `RwLock`,
  `parking_lot`, `Instant` por sample en la ruta de audio.
- Presets y JSON se parsean en UI/background, nunca en `process`.
- El estado compartido publica con atómicos y ring; la UI no bloquea el audio.

### 2.4 Determinismo y RNG

La semilla por voz de §9.4 es correcta, pero hay tres formas de perder
determinismo:

1. **Estado global compartido** entre voces (el mismo RNG para todo) que hace
   que el resultado dependa del orden de asignación.
2. **Streams correlacionados** (`phase_random`, `pt_random`, `tm_chaos`,
   `ca_evolution`) que suenan como un solo random en todos los motores.
3. **Dependencia del block size o del transporte** que cambia la fase de LFO o
   el momento de los eventos.

Mitigación: streams separados por offset, semilla por voz de §9.4, tests de
determinismo con el mismo MIDI a bloques 1/32/512/2048, y comparación con
tolerancia FMA documentada. La contingencia es fijar la semilla en tests y
aceptar diferencias mínimas de FMA, nunca diferencias musicales.

### 2.5 Colapso musical y semántica de freeze

`MUS-01` y `FRZ-01` son los riesgos de identidad. Un colapso puede fallar de
tres maneras:

- **Suena a reverb:** la difusión y el damping se comen el gesto; no hay
  sensación de tiempo detenido.
- **Suena a loop:** el freeze repite un fragmento y el oyente lo reconoce como
  delay, no como material congelado.
- **Suena a caos gratuito:** el pitch drift y el pulse no están acotados y el
  resultado es ruido, no música.

Criterios de diseño:

- El gesto debe ser reconocible en A/B contra una reverb y contra un delay: el
  oyente debe poder decir “el tiempo se detuvo”, no “hay un efecto”.
- El freeze debe tener entrada y salida claras, con `tc_freeze_amount` y un
  release audible; nunca debe dejar el instrumento mudo sin explicación.
- El pitch drift debe estar cuantizado o limitado; el pulse debe sincronizar
  con el transporte o free-run a 120 BPM, sin saltos.
- “No caos gratuito”: `tm_chaos` es un random walk lento, no ruido audio-rate;
  las profundidades están acotadas por §6.6; el colapso no debe romper la
  estabilidad ni el determinismo.

### 2.6 Oversampling: bus vs motor

La arquitectura elige **bus** con decimador FIR (201 taps a 2×, 401 a 4×, 50
samples de latencia). Es la opción correcta para latencia y CPU, pero tiene dos
consecuencias:

- La saturación de la cadena corre a rate base; si aliasa, hay que agregar un
  stage 2× local y compensar latencia (`ALIAS-02`).
- El colapso y la reverb corren a rate base; si el freeze/delay modulado genera
  alias, no lo cubre el oversampling del bus.

`OVS-01` exige prototipar antes de WP7:

| Opción | Ventaja | Costo | Criterio |
| --- | --- | --- | --- |
| Bus 2×/4× | Una latencia, un decimador, CPU acotada | Cadena/TC a rate base | Alias de DF/CR/PT cumple; cadena con ADAA cumple |
| Por motor | Cada motor optimizado | Latencia por etapa, más CPU, PDC compleja | Solo si bus no cumple alias y el costo se justifica |
| 1× + ADAA | 0 latencia, menos CPU | Alias alto en fold/fracture | Solo si alias ≤ objetivo y hay margen de CPU |

La decisión se toma con S3 y se congela antes de WP7. Cambiar después obliga a
rehacer latencia, buffers y tests de host.

### 2.7 Parámetros, presets y UI

**Parameter explosion.** 133 IDs es un contrato grande pero manejable si hay
test de contrato y categorías. El riesgo real es la **explosión de macros y
automatización**: un macro que mueve 12 parámetros puede producir valores
incoherentes, y el host expone 133 parámetros sin jerarquía. Mitigación: tabla
§7.11 como contrato, defaults medidos, Advanced drawer, y un test que verifique
que cada macro tiene un rango musical.

**Preset explosion.** La v1 tiene 10 presets y no tiene user bank. El riesgo es
que el banco no demuestre el motor (`PROD-02`) o que el schema derive
(`PRES-01`). La mitigación es cobertura por motor/categoría, `validate.py` en CI
y loudness medido. User presets quedan fuera de v1 (`D-06`); si se agregan,
necesitan carpeta XDG, validación y migración.

**UI overload.** 8 páginas, 133 parámetros, 6 macros, visualizadores y browser
en 1280×800. La experiencia de NOCTYRA con canvas 1100×700 y resize muestra que
el canvas escalable funciona, pero una página densa no se arregla solo con
escalado. Mitigación: macros siempre visibles, una página por motor, Advanced
drawer, test de tareas y snapshot. La contingencia es fusionar páginas o mover
controles secundarios a un drawer.

### 2.8 Host, MPE, estado, formatos, plataformas, scanner y packaging

- **Host tempo/transport:** nice-plug entrega `ProcessContext::transport()` con
  tempo, playing, `pos_beats`, `pos_samples` y compás. Si falta, fallback 120
  BPM y free-run. El riesgo es que el host mande posición discontinua por loop o
  salto; hay que detectar y re-sincronizar con fade (`HOST-02`).
- **MPE:** always-on, master 1/16, miembros 2–15, pressure/tuning/timbre por
  nota, 64 slots de expresión. El riesgo es colisión de note ID y retrigger
  duplicado (`MPE-01`), y el fallback en hosts no-MPE (`MPE-02`).
- **State migration:** el estado viaja en el estado VST3, sin sidecar. Un ID
  renombrado o reutilizado rompe proyectos guardados (`STATE-01`). La regla es
  no renombrar ni reutilizar; un ID obsoleto queda hidden/deprecated; un cambio
  semántico bumpea schema y migra.
- **VST3/CLAP:** VST3 es obligatorio y se valida con `klyntone-vst3-probe`.
  CLAP es opcional y no entra a packaging hasta que `klyntone-clap-probe` pase
  (`FMT-02`). El riesgo de CLAP es bajo impacto, pero puede consumir capacidad de
  integración.
- **Linux/Windows/macOS:** el CI raíz solo compila el workspace raíz; los
  workspaces de plugins no se compilan. Fracture necesita jobs explícitos y
  tests multi-OS (`PLT-01`). El riesgo real es que Linux pase y macOS/Windows
  fallen por paths, alineación o bundle.
- **Scanner/resize:** `INSTRUMENT_HINTS` no incluye `"fracture"`; el bundle se
  clasificaría como efecto (`FMT-01`). El editor 1280×800 con mínimo 1000×640
  necesita tests de resize y HiDPI (`UI-02`). NOCTYRA ya sufrió el costo de
  ajustar canvas y bundle; Fracture debe presupuestarlo desde WP9/WP11.
- **Packaging:** PKGBUILD, `install-user.sh` y AppImage hoy instalan Orchestra y
  NOCTYRA; Fracture no está. El CI no construye el workspace del plugin. Sin
  `PKG-01`, el producto puede estar terminado y no instalarse.

---

## 3. Riesgos de producto y calidad: criterios de aceptación

### 3.1 Identidad sonora

Fracture debe tener tres firmas auditivas verificables:

1. **Colapso:** un acorde sostenido que se estira, congela y se recompone; el
   oyente lo describe como tiempo, no como reverb.
2. **Cuerpo resonante:** materiales (vidrio, metal, madera, piedra) con decay y
   pitch tracking reconocibles; no un filtro con cola.
3. **Ataque procedural:** click/strike/bow/breath/shatter con carácter, no un
   transient genérico.

Test: A/B ciego contra 3 referencias cinematográficas propias o licenciadas, con
al menos 5 oyentes externos si es posible. Criterio de continuar: ≥ 60 % puede
identificar la firma de Fracture y ≥ 70 % describe el colapso como “tiempo
detenido”. Si no, `PROD-01` se materializa y se simplifica el alcance.

### 3.2 Presets que demuestren el motor

Los 10 presets de §11.3 deben cubrir, como mínimo:

| Motor | Presets que lo demuestran | Evidencia |
| --- | --- | --- |
| Digital Fracture | First Fracture, Temporal Rip | fold/fracture audible, no solo ruido |
| Cinematic Resonance | Glass Cathedral, Carbon Aria | material y decay distinguibles |
| Cosmic Atmosphere | Obsidian Choir, Orbital Dust | coro/aire, no reverb |
| Procedural Transient | First Fracture, Last Light | ataque con carácter |
| Temporal Collapse | Temporal Rip, Event Horizon | freeze/smear/pulse reconocibles |
| Chain | Todos | loudness y espacio consistentes |

Criterio: al menos 7/10 presets deben hacer audible su motor principal en una
escucha de 10 s. Si no, se rehace el banco antes de WP11.

### 3.3 “Glitch genérico” y caos gratuito

Reglas:

- `df_fracture` y `df_fold` son modificadores tímbricos, no una fuente de ruido.
  El rango debe tener un punto musical claro y un extremo controlado.
- `tm_chaos` es un random walk de baja frecuencia, no ruido audio-rate.
- El colapso no debe producir pitch drift sin cuantizar en todos los presets;
  al menos los presets “Noir” y “Collapse” deben tener una versión musical.
- Ningún preset debe depender de un valor al azar no determinista.

Criterio: en una sesión de 30 minutos, ≤ 30 % del feedback puede describir el
resultado como “ruido/glitch”; el resto debe poder describir un gesto musical.

### 3.4 Fatiga auditiva

La densidad espectral de 16 voces con resonadores, air voices y reverb puede ser
agotadora. Medidas:

- Default `master_gain = −6 dB` y limiter con ceiling ≤ −1 dBFS.
- Damping y tilt para evitar energía constante en 4–8 kHz.
- Presets con espacio y contraste; no todos al máximo.
- Test de fatiga: 30 minutos de escucha, rating de dureza/fatiga; si > 3/5, se
  ajusta el balance espectral antes de release.

### 3.5 Compatibilidad mono

Todos los presets se suman a mono y se miden:

- Sin notch > 6 dB entre 100 Hz y 8 kHz.
- Pérdida de nivel ≤ 3 dB respecto de estéreo.
- Correlación no negativa en el cuerpo del sonido.
- Bass (debajo de 120 Hz) preferentemente mono.

Si falla, se reduce `master_width`, se corrige el chorus o se limita el spread de
CR. La contingencia es un modo “mono safe” que colapsa width y ajusta fase.

### 3.6 Identidad v2: invariantes y rechazo

La ola v2 no se acepta por “suena bien”. Se acepta si cumple las cinco
invariantes perceptuales de `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §1.2 y el
protocolo §9:

| # | Invariante | Qué se escucha | Medición | Rechazo |
| --- | --- | --- | --- | --- |
| I1 | **Gravedad** | Presión subgrave que baja de pitch | 20–60 Hz; centro baja ≥ 20 % | Sub plano o ausente |
| I2 | **Cizalladura temporal** | El pulso se estira, se adelanta o se pierde | IOI CV 0,25–0,70 en Fracture | CV < 0,15 (grilla) o > 0,95 (caos) |
| I3 | **Desgarro metálico** | Altura inestable con parciales inarmónicos | Inharmonicidad > 0,35; crest 6–14 dB | Material estático o bitcrush |
| I4 | **Implosión** | La energía converge y cae | Centro baja mientras la amplitud sube y luego cae | Riser de ruido blanco |
| I5 | **Espacio negativo** | El silencio tiene duración y forma | Silencio 5–30 %; ducking ≥ 12 dB | Reverb wash o mute |

Criterios de rechazo adicionales (si uno se cumple, no hay promoción):

- el oyente solo puede describirlo como “ruido” o “glitch”;
- el stutter se reconoce como grilla de 1/16;
- el sub no se siente o está ausente;
- el silencio no existe o la reverb lo llena;
- el metal suena a bitcrusher;
- la densidad es constante;
- el gesto no cambia en 20 s;
- el mono se hunde más de 3 dB;
- la fatiga aparece antes de 10 min;
- el bypass `id_fracture=0` no es exacto.

Estos criterios son los mismos que usa `VAL-01`; no se negocian en el gate.

---

## 4. Riesgos de proyecto: gobierno y controles

### 4.1 Dependencia de un solo agente

`PROJ-01` es el riesgo que amplifica a todos los demás. Controles:

- **Handoff drill:** otro agente debe poder clonar, build, testear y
  generar el bundle siguiendo el README en una sesión de trabajo.
- **ADRs cortos:** cada decisión estructural (oversampling, freeze, CR per-voice,
  arquitectura de estados) tiene un registro con contexto, decisión y
  consecuencias.
- **Scripts reproducibles:** build, bundle, probe, benchmarks y presets.
- **Evidencia:** logs, capturas, WAVs de QA y tablas de CPU con commit y máquina.

### 4.2 Interfaces inestables

Congelar al final de WP1/WP2:

- `FractureParams` y `ParamSnapshot` (IDs, tipos, rangos, defaults).
- `SynthEvent`, `NoteContext`, `TransportSnapshot`.
- `ModFrame`, `ModClock`.
- `Voice` y `VoiceManager` (firma pública).
- `SharedState` y `CommandRing`.

Cualquier cambio posterior requiere ADR, test de contrato actualizado y revisión
de los WPs que dependen. La contingencia es un adaptador temporal, no un
refactor masivo.

### 4.3 Docs desactualizadas

La arquitectura tiene 2.700 líneas y 133 parámetros; es fácil que §7 y el código
diverjan. Controles:

- Cada WP actualiza §7, §15 y este registro en el mismo cambio.
- `parameter_contract.rs` y `validate.py` son la verdad ejecutable.
- Checklist de PR: IDs, docs, tests, allocations, presets.
- Revisión de drift en cada gate: comparar tabla de §7 con `param_map()`.

### 4.4 Scope creep

No objetivos de §1.4 que no se negocian en v1:

- sin capas duales/split;
- sin arpegiador;
- sin edición de samples;
- sin user preset bank;
- sin MIDI out;
- sin multi-out;
- sin sidechain;
- sin VST2/LV2.

Cualquier feature nueva entra con: WP, gate de aprobación, impacto en
CPU/UI/schema y aprobación explícita. La contingencia es cortar a v0.1 y mover a
v0.2.

### 4.5 Camino crítico y contención

El camino crítico es WP0 → WP1 → WP2 → WP4 → WP7 → WP10 → WP11. WP3, WP5 y WP8
pueden ir en paralelo después de WP2, pero **la UI no debe empezar antes de S1**
(CPU modal) y **el packaging no debe empezar antes de S7** (host/format). Si S1 o
S2 no dan evidencia, se replanifica el alcance antes de WP9, no después. La
respuesta es recortar alcance o serializar el frente afectado, no agregar agentes
sobre un punto de contención.

### 4.6 Evidencia de QA

Cada benchmark/renders debe registrar:

- commit y rama;
- máquina (CPU, núcleos, GHz, RAM, OS);
- sample rate, buffer, oversample, voice count, modos;
- comando exacto;
- 3 pasadas y mediana/peor;
- artefactos (WAV, PNG, logs) y ruta.

Sin esto, `PROJ-07` se materializa y las decisiones de CPU/alias no son
defendibles.

---

## 5. Decisiones abiertas que requieren prototipo

Estas son las 10 decisiones de §15.2, con hipótesis, criterio y fallback. Ninguna
se decide “por opinión”: se decide con el spike indicado.

| ID | Decisión | Hipótesis actual | Spike | Criterio para decidir | Fallback si no hay evidencia |
| --- | --- | --- | --- | --- | --- |
| `D-01` | Semántica de freeze: mute de entrada, buffer congelado o coeficientes congelados | Mutear entrada y subir feedback; `tc_freeze_amount` mezcla | S2 | A/B ciego ≥ 70 % lo distingue de reverb/loop; estable 10 min a 0,95; release audible; CPU < 1,5 % | Freeze momentary con mute + feedback; renombrar si no comunica “tiempo detenido” |
| `D-02` | CR per-voice vs banco compartido por bus | Per-voice, por polifonía real | S1 | 16 voces/8 modos ≤ 55 %; 16 modos ≤ 75 %; identidad por nota (pitch/decay) se conserva | Banco por bus solo si el CPU no alcanza; documentar pérdida de identidad y bajar voces |
| `D-03` | 16 vs 12 voces | 16, con válvula a 12 | S1 | 16 voces/8 modos ≤ 55 % y peor pasada ≤ 70 %; 16 modos ≤ 75 % | 12 voces default; `MAX_VOICES` cambia sin tocar schema |
| `D-04` | Oversample por defecto: 2×, 1×+ADAA o 2× con 8 modos | 2×, 8 modos | S1, S3 | Alias cumple; CPU 16 voces ≤ 55 % con margen ≥ 10 puntos | 1×+ADAA si alias cumple; 2× con 8 modos si el CPU no da |
| `D-05` | Profundidades de macros de §7.11 | Tabla actual es hipótesis musical | S9 | A/B de presets: ≥ 70 % prefiere el macro actual; sin clipping; rango musical | Ajustar depths sin cambiar IDs; congelar antes de WP11 |
| `D-06` | User presets en v1 | Fuera de v1 | — | Scope y dependencias lo permiten; schema estable; carpeta XDG definida | Posponer a v0.2; solo banco embebido |
| `D-07` | Nombre del bundle y clasificación del scanner | Mantener “Klyntone Fracture” y arreglar hint | S8 | Probe y scanner lo clasifican `Instrument/Synth`; nombre limpio | Incluir “Synth” en display name como fallback |
| `D-08` | CLAP en v0.1 o v0.2 | v0.2, feature de desarrollo | S7 | `klyntone-clap-probe` pasa; estado/editor OK; no retrasa VST3 | Dejar CLAP fuera de packaging v0.1 |
| `D-09` | Visualizador DF: fase o audio | Fase, para no mentir sobre el buffer del host | S6 | 60 fps a 1280×800; no bloquea audio; la fase explica el sonido | Scope de fase; si no, medidor espectral simple |
| `D-10` | Reverb: adaptar FDN de NOCTYRA o diseñar nuevo | Adaptar algoritmo, no dependencia | S9/S10 | Estabilidad, CPU ≤ 3 %, identidad, mono; sin allocs | FDN propio más simple; plate/hall/gated mínimos |

**Decisiones de la ola v2 (D-11–D-18):**

| ID | Decisión | Hipótesis actual | Spike | Criterio para decidir | Fallback si no hay evidencia |
| --- | --- | --- | --- | --- | --- |
| `D-11` | ¿11 IDs nuevos (144) o 3 reutilizados (141)? | 144, append-only | S12 | v1 presets intactos; contrato 144; bypass exacto; sin colisión | 141 solo si se acepta remapear presets v1; no recomendado |
| `D-12` | Bypass: estático por preset o conmutable en runtime | Estático exacto + crossfade si se conmuta | S12 | Null test ≤ −120 dBFS; sin click; CPU 0 en bypass | Solo estático por preset; no automatizar |
| `D-13` | Scheduler: por voz o global | A/B por voz; C/E globales | S13/S16 | Identidad por nota; CPU dentro de `CPU-06`; sin duplicar eventos | Global para A/B si el CPU no entra; perder identidad por nota |
| `D-14` | Freeze: granular o espectral | Híbrido: freeze de magnitud + grano | S15 | Freeze ≠ reverb; fase cambia; recuperación; CPU | Freeze espectral simple con release; sin grano |
| `D-15` | Silencio: corta la reverb o la deja | `id_void` decide; por defecto corte parcial | S15 | Silencio 5–30 %; reverb duckeada; sin wash | Corte total; si suena a mute, agregar bloom |
| `D-16` | UI: 11 knobs o 4 macros + 7 avanzados | Rail IDENTITY de 11 (FRACTURE héroe); legacy en ADVANCED | S17 | < 2 min al primer sonido; cobertura 144; sin overflow | Rail reducida + drawer; ocultar avanzados |
| `D-17` | Pitch de A: libre o cuantizado | Libre por defecto; quantize fuera de identidad | S13 | Sin escala reconocible; IOI CV; no arpegio | Cuantización opcional solo en `tc_pitch_quantize` |
| `D-18` | ¿Cuándo se promueve un preset v2? | Solo tras `V-G6` completo | S18 | G-SI-1–6; fatiga; mono; métricas; aprobación PROD/QA | Queda experimental; no se empaqueta |

Regla: si un spike no produce evidencia dentro de su criterio de corte, se aplica
el fallback y se registra como riesgo aceptado. No se deja la decisión abierta
hasta WP11 ni hasta R9.

---

## 6. Matriz de riesgos priorizada

### 6.1 Distribución

| Nivel | Cantidad | IDs |
| --- | ---: | --- |
| Crítico (9) | 11 | CPU-01, CPU-02, MUS-01, PROD-01, PROD-02, PROJ-01, PROJ-04, **IDN-01, IDN-02, CPU-06, VAL-01** |
| Alto (6) | 26 | CPU-03, RT-01, RT-02, DSP-01, DSP-02, ALIAS-01, LAT-01, FRZ-01, OVS-01, PRES-01, UI-01, STATE-01, FMT-01, PLT-01, PKG-01, PROD-03, PROD-04, PROJ-02, PROJ-03, PROJ-05, LEG-03, **IDN-03, MIG-01, MIG-02, REF-01, UI-03** |
| Medio (4) | 29 | CPU-04, CPU-05, RT-03, DSP-03, DSP-04, ALIAS-02, LAT-02, RNG-01, DET-01, PAR-01, PAR-02, UI-02, HOST-01, HOST-02, MPE-01, MPE-02, PLT-02, VOICE-01, SYNC-01, SAMPLE-01, DEP-01, PERF-01, PROD-05, PROD-06, PROD-07, PROD-08, PROJ-07, LEG-02, MEM-01 |
| Bajo (2–3) | 7 | FMT-02, PROJ-06, LEG-01, LEG-04, LEG-05, LEG-06, LEG-07 |
| **Total** | **73** | 64 baseline + 9 de la ola v2 |

Nota: la tabla de distribución es orientativa; la matriz completa de §6.2
(baseline) y §6.3 (v2) es la fuente de verdad y puede tener ajustes de tie-break.

### 6.2 Matriz completa — baseline v0.2.1 (64 riesgos)

Orden: score descendente. Dentro del mismo score se prioriza el riesgo que
bloquea un gate temprano o la identidad del producto; la matriz no es un
ranking estricto de P × I. La columna `Gate` indica dónde debe estar mitigado o
aceptado.

| # | ID | Categoría | P | I | Score | Nivel | WP | Owner | Gate |
| ---: | --- | --- | --- | --- | ---: | --- | --- | --- | --- |
| 1 | `CPU-01` | Técnico | A | A | 9 | Crítico | WP12, WP4 | RT | G0/G1 |
| 2 | `CPU-02` | Técnico | A | A | 9 | Crítico | WP4, WP12 | DSP | G1 |
| 3 | `MUS-01` | Técnico | A | A | 9 | Crítico | WP7, WP10 | DSP/PROD | G1 |
| 4 | `PROD-01` | Producto | A | A | 9 | Crítico | WP10, WP7 | PROD | G2 |
| 5 | `PROD-02` | Producto | A | A | 9 | Crítico | WP10 | PROD | G2 |
| 6 | `PROJ-01` | Proyecto | A | A | 9 | Crítico | Todos | PM | G0–G3 |
| 7 | `PROJ-04` | Proyecto | A | A | 9 | Crítico | Todos | PM | G0–G3 |
| 8 | `RT-01` | Técnico | M | A | 6 | Alto | WP12, WP1 | RT | G1 |
| 9 | `FRZ-01` | Técnico | A | M | 6 | Alto | WP7, WP9 | DSP/UI | G1 |
| 10 | `OVS-01` | Técnico | M | A | 6 | Alto | WP3, WP7, WP12 | ARQ | G1 |
| 11 | `ALIAS-01` | Técnico | A | M | 6 | Alto | WP3 | DSP | G1 |
| 12 | `UI-01` | Técnico | A | M | 6 | Alto | WP9 | UI | G2 |
| 13 | `PROJ-02` | Proyecto | A | M | 6 | Alto | WP1, WP2 | ARQ | G1 |
| 14 | `PROJ-03` | Proyecto | A | M | 6 | Alto | WP1, WP11 | PM | G2 |
| 15 | `PROJ-05` | Proyecto | A | M | 6 | Alto | Todos | PM | G0–G3 |
| 16 | `FMT-01` | Técnico | A | M | 6 | Alto | WP11 | BUILD | G2 |
| 17 | `PKG-01` | Técnico | A | M | 6 | Alto | WP0, WP11 | BUILD | G3 |
| 18 | `PLT-01` | Técnico | A | M | 6 | Alto | WP0, WP12 | BUILD | G2/G3 |
| 19 | `DSP-02` | Técnico | M | A | 6 | Alto | WP7 | DSP | G1 |
| 20 | `DSP-01` | Técnico | M | A | 6 | Alto | WP4 | DSP | G1 |
| 21 | `LAT-01` | Técnico | M | A | 6 | Alto | WP7, WP11 | ARQ | G2 |
| 22 | `PRES-01` | Técnico | M | A | 6 | Alto | WP10 | PROD | G2 |
| 23 | `STATE-01` | Técnico | M | A | 6 | Alto | WP1, WP10 | ARQ | G2 |
| 24 | `CPU-03` | Técnico | M | A | 6 | Alto | WP12 | RT | G1 |
| 25 | `RT-02` | Técnico | M | A | 6 | Alto | WP2, WP12 | DSP | G1 |
| 26 | `PROD-03` | Producto | A | M | 6 | Alto | WP3, WP10 | PROD | G2 |
| 27 | `PROD-04` | Producto | A | M | 6 | Alto | WP10, WP8 | PROD | G2 |
| 28 | `LEG-03` | Legal | M | A | 6 | Alto | WP0, WP3 | LEGAL/DSP | G0 |
| 29 | `DSP-03` | Técnico | M | M | 4 | Medio | WP7, WP8 | DSP | G2 |
| 30 | `MEM-01` | Técnico | M | M | 4 | Medio | WP12 | RT | G1 |
| 31 | `CPU-04` | Técnico | M | M | 4 | Medio | WP12, WP2 | RT | G1 |
| 32 | `CPU-05` | Técnico | M | M | 4 | Medio | WP12, WP9 | RT | G2 |
| 33 | `RT-03` | Técnico | M | M | 4 | Medio | WP4, WP8 | DSP | G1 |
| 34 | `DSP-04` | Técnico | M | M | 4 | Medio | WP4 | DSP | G1 |
| 35 | `ALIAS-02` | Técnico | M | M | 4 | Medio | WP8 | DSP | G2 |
| 36 | `LAT-02` | Técnico | M | M | 4 | Medio | WP8 | DSP | G2 |
| 37 | `RNG-01` | Técnico | M | M | 4 | Medio | WP2, WP6 | DSP | G1 |
| 38 | `DET-01` | Técnico | M | M | 4 | Medio | WP12, WP6 | DSP | G1 |
| 39 | `PAR-01` | Técnico | M | M | 4 | Medio | WP1 | ARQ | G1 |
| 40 | `PAR-02` | Técnico | M | M | 4 | Medio | WP1, WP10 | ARQ | G1 |
| 41 | `UI-02` | Técnico | M | M | 4 | Medio | WP9 | UI | G2 |
| 42 | `HOST-01` | Técnico | M | M | 4 | Medio | WP6 | ARQ | G2 |
| 43 | `HOST-02` | Técnico | M | M | 4 | Medio | WP6 | DSP | G2 |
| 44 | `MPE-01` | Técnico | M | M | 4 | Medio | WP2 | DSP | G2 |
| 45 | `MPE-02` | Técnico | M | M | 4 | Medio | WP2 | DSP | G2 |
| 46 | `PLT-02` | Técnico | M | M | 4 | Medio | WP11, WP9 | BUILD/UI | G2 |
| 47 | `VOICE-01` | Técnico | M | M | 4 | Medio | WP2 | DSP | G1 |
| 48 | `SYNC-01` | Técnico | M | M | 4 | Medio | WP6 | DSP | G2 |
| 49 | `SAMPLE-01` | Técnico | M | M | 4 | Medio | WP12 | DSP | G1 |
| 50 | `DEP-01` | Técnico | M | M | 4 | Medio | WP0, WP3 | ARQ | G1 |
| 51 | `PERF-01` | Técnico | M | M | 4 | Medio | WP12 | RT | G0 |
| 52 | `PROD-05` | Producto | M | M | 4 | Medio | WP8, WP10 | PROD | G2 |
| 53 | `PROD-06` | Producto | M | M | 4 | Medio | WP10, WP8 | PROD | G2 |
| 54 | `PROD-07` | Producto | M | M | 4 | Medio | WP9, WP11 | UI | G2 |
| 55 | `PROD-08` | Producto | M | M | 4 | Medio | WP11 | PROD | G2 |
| 56 | `PROJ-07` | Proyecto | M | M | 4 | Medio | WP12 | RT | G0–G3 |
| 57 | `LEG-02` | Legal | M | M | 4 | Medio | WP0, WP11 | LEGAL | G0 |
| 58 | `LEG-01` | Legal | B | A | 3 | Bajo | WP11 | LEGAL | G3 |
| 59 | `LEG-05` | Legal | B | A | 3 | Bajo | WP10, WP12 | LEGAL/PROD | G3 |
| 60 | `FMT-02` | Técnico | M | B | 2 | Bajo | WP11 | BUILD | G3 |
| 61 | `PROJ-06` | Proyecto | B | M | 2 | Bajo | WP0 | BUILD | G1 |
| 62 | `LEG-04` | Legal | B | M | 2 | Bajo | WP10 | PROD | G3 |
| 63 | `LEG-06` | Legal | B | M | 2 | Bajo | WP0 | LEGAL | G3 |
| 64 | `LEG-07` | Legal | B | M | 2 | Bajo | WP11 | LEGAL | G3 |

### 6.3 Matriz de la ola v2 (9 riesgos nuevos)

| # | ID | Categoría | P | I | Score | Nivel | R | Owner | Gate |
| ---: | --- | --- | --- | --- | ---: | --- | --- | --- | --- |
| 1 | `IDN-01` | Identidad | A | A | 9 | Crítico | R2, R3, R7, R10 | PROD/DSP | V-G2/V-G3/V-G6 |
| 2 | `IDN-02` | Identidad | A | A | 9 | Crítico | R2, R7 | DSP | V-G2/V-G4 |
| 3 | `CPU-06` | Técnico | A | A | 9 | Crítico | R2–R8, R10 | RT | V-G2–V-G6 |
| 4 | `VAL-01` | Validación | A | A | 9 | Crítico | R0, R10 | PROD | V-G0/V-G6 |
| 5 | `IDN-03` | Identidad | A | M | 6 | Alto | R2–R7 | DSP/PROD | V-G3/V-G4 |
| 6 | `MIG-01` | Migración | M | A | 6 | Alto | R1, R8 | ARQ | V-G1 |
| 7 | `MIG-02` | Migración | M | A | 6 | Alto | R1, R8 | DSP/ARQ | V-G1 |
| 8 | `REF-01` | Legal | M | A | 6 | Alto | R0, R9 | LEGAL/PROD | V-G0/V-G5 |
| 9 | `UI-03` | UI | A | M | 6 | Alto | R9 | UI | V-G5 |

### 6.4 Top 10 vigente (v2)

| Rank | ID | Por qué está en el top | Primera acción | Gate |
| ---: | --- | --- | --- | --- |
| 1 | `IDN-01` | Si suena a glitch genérico, la identidad no existe aunque el DSP sea correcto | A/B ciego temprano en R0; IOI y descripción libre; recortar capas si falla | V-G2/V-G6 |
| 2 | `IDN-02` | El stutter predecible es la forma más rápida de sonar a plugin de glitch | S13: IOI CV, histograma y autocorrelación con C1–C4 desfasados | V-G2 |
| 3 | `IDN-03` | Cinco capas al mismo nivel convierten el gesto en “demo de features” | Matriz de presencia por etapa; una domina, una cede; medir high-mid | V-G3 |
| 4 | `CPU-06` | El scheduler y las capas pueden romper el presupuesto que el baseline ya roza | Medir CPU desde R2; presupuesto de eventos; capas apagables | V-G2–V-G5 |
| 5 | `MIG-01` | 144 IDs y migración mal hechos rompen presets y proyectos guardados | Contrato golden, append-only, schema v2 y test de v1 intacto | V-G1 |
| 6 | `MIG-02` | Un bypass no exacto invalida la comparación A/B y la promesa de compatibilidad | Null test contra v0.2.1 y conmutación sin click | V-G1 |
| 7 | `VAL-01` | Sin protocolo ciego, “pasa” puede significar solo que el equipo se acostumbró | S11/S18: 6–10 oyentes, 3 sistemas, orden aleatorio, baseline | V-G0/V-G6 |
| 8 | `UI-03` | 11 controles nuevos sobre 133 parámetros pueden volver ilegible la identidad | Rail IDENTITY 2×6, FRACTURE héroe, cuatro grupos; test de tareas | V-G5 |
| 9 | `MUS-01` | El colapso sigue siendo la firma; si no comunica tiempo, la ola v2 no tiene centro | R7: etapas, freeze con recuperación y A/B contra reverb/loop | V-G4 |
| 10 | `CPU-01` | El baseline ya está al límite; la ola v2 no puede ignorar el techo polifónico | Mantener la válvula 12 voces/8 modos y medir antes de prometer 16/16 | V-G4/V-G5 |

### 6.5 Watchlist 11–20

| ID | Riesgo | Por qué se vigila |
| --- | --- | --- |
| `REF-01` | La referencia creativa se cuela | Aunque el diseño sea original, un nombre o un audio de A/B puede contaminar el release |
| `PROD-03` | “Glitch genérico” del baseline | La ola v2 lo hereda; `IDN-01` lo reemplaza como trigger principal |
| `PROD-04` | Fatiga auditiva | La densidad de eventos de A puede agravar la fatiga de 4–8 kHz |
| `FRZ-01` | Freeze deja el instrumento trabado | La capa D y R7 agregan más estados de freeze |
| `DSP-01` | Banco modal inestable | R3 hace el material dinámico; el feedback sigue siendo crítico |
| `DSP-02` | Colapso con feedback 0,95 | R7 rehace la choreography; la estabilidad no se negocia |
| `ALIAS-01` | Fold/fracture aliasa | R2/R3 agregan discontinuidad de fase y PM |
| `STATE-01` | Migración de estado | R1 agrega 11 IDs y `identity_version` |
| `OVS-01` | Oversampling decidido tarde | R2–R6 heredan la topología del baseline |
| `PROJ-04` | Scope creep | La identidad es un imán de “agreguemos una capa más” |

### 6.6 Mapa de calor P × I (v2)

| P \ I | Bajo (1) | Medio (2) | Alto (3) |
| --- | --- | --- | --- |
| **Alta (3)** | — | `IDN-03`, `UI-03`, `FRZ-01`, `ALIAS-01`, `PROD-03`, `PROD-04` | `IDN-01`, `IDN-02`, `CPU-06`, `VAL-01`, `CPU-01`, `MUS-01`, `PROJ-01` |
| **Media (2)** | — | — | `MIG-01`, `MIG-02`, `REF-01`, `DSP-01`, `DSP-02`, `STATE-01`, `OVS-01` |
| **Baja (1)** | — | — | — |

La matriz del baseline (64 riesgos) sigue en §6.2; esta vista solo agrega los
nueve riesgos de la ola v2 y los baseline que la condicionan directamente.

---

## 7. Plan de validación temprana

### 7.1 Principios

- **Spike no es producción:** el código de spike puede ser descartable, pero el
  resultado debe ser reproducible.
- **Criterio de corte:** cada spike declara antes de empezar qué evidencia lo
  hace continuar y qué resultado lo mata o lo replanifica. No se mide por
  duración.
- **Evidencia primero:** sin comando, commit, máquina y artefacto, el spike no
  cuenta.
- **No UI antes de S1/S2:** la UI de 8 páginas es cara; no se construye sobre un
  motor que no entra en CPU o un colapso que no convence.
- **Un fallo no se tapa con más DSP:** si el colapso no funciona, se simplifica;
  si el CPU no entra, se bajan voces/modos.

### 7.2 Spikes

| Spike | Objetivo | Método | Continuar si | Matar/replanificar si | Artefacto | WP/R | Complejidad |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `S0` | Banco de pruebas y presupuesto | Harness offline: render, CPU, allocator counter, alias, WAV/PNG; máquina de referencia documentada | El harness reproduce un render de NOCTYRA y mide CPU/alloc/alias de forma estable | No se puede medir de forma reproducible; varianza > 20 % | `tests/`, README de benchmark, baseline | WP12/WP0 | Baja |
| `S1` | CPU del banco modal y polifonía | Prototipo de CR 4/8/16 modos, 12/16 voces, 2×/4×, 48 kHz; medir 3 pasadas | 16 voces/8 modos/2× ≤ 55 %; 16 modos ≤ 75 %; 12 voces con margen ≥ 10 puntos | 8 modos > 70 % o 16 modos > 90 % tras 2 pasadas de optimización | Tabla CPU + decisión de voces/modos | WP4/WP12 | Alta |
| `S2` | Colapso y freeze musical | 3 variantes: mute+feedback, buffer freeze, coeficientes freeze; A/B ciego contra reverb y loop; soak 10 min a 0,95 | ≥ 70 % distingue “tiempo detenido”; sin NaN/DC; release audible; CPU < 1,5 % | Indistinguible de reverb/loop tras 3 iteraciones; inestable a 0,95 | 6 renders A/B + veredicto | WP7 | Alta |
| `S3` | Alias de DF/fold y cadena | Render de saw/fracture/fold/transient a 1×/2×/4×; análisis residual no armónico | 2× saw ≤ −60 dB, fold ≤ −55 dB; 4× ≤ −75/−70 dB; cadena con ADAA ≤ −60 dB | Fold > −55 dB a 2× tras ADAA/límite; cadena > −60 dB | Tabla de alias + espectros | WP3/WP8 | Media |
| `S4` | RT safety | Allocator counter, lock detector, 2048 eventos, preset load en audio, bloque 1..2048 | Cero allocations, locks, panics e I/O en `process` | Cualquier allocation/lock en ruta de audio que no se pueda mover a `prepare` | Log de test + revisión de código | WP2/WP12 | Media |
| `S5` | Voice/MPE/stealing | 32 note-ons con 16 voces, MPE sweep, sustain, note ID, retrigger | `max_abs_diff` ≤ 0,05; stealing ≤ 0,1; sin notas perdidas/duplicadas | Clicks que exigen fade > 5 ms; notas perdidas consistentes | Test + WAV de estrés | WP2 | Alta |
| `S6` | UI resize/zoom/HiDPI | Editor 1000×640, 1280×800, 1920×1200; 125/150/200 %; scroll; 8 páginas | Ningún control clippeado; snapshot estable; navegación por teclado; 60 fps | Páginas no entran ni con drawer; controles críticos fuera de vista | PNGs + checklist de tareas | WP9 | Media |
| `S7` | Host/format matrix | Klyntone probe + 3 hosts VST3 (REAPER/Ardour/Bitwig o equivalente) + CLAP probe; estado, transporte, PDC, resize | State round-trip, transporte/fallback, latencia correcta, resize, sin crash | VST3 falla en 2 hosts; CLAP inestable | Matriz host × feature | WP11 | Media |
| `S8` | Packaging/CI | PKGBUILD, install-user, AppImage, prefijo limpio, scanner, bundle symbols | Instala en `~/.vst3` y `/usr/lib/vst3`; scanner lo ve como instrumento; probe OK | No instala o scanner lo clasifica como efecto sin fix | Log de instalación + probe | WP0/WP11 | Media |
| `S9` | Presets, loudness y mono | 10 presets, 4 s, peak/RMS/LUFS, suma mono, cambio de preset | Peak ≤ −0,5 dBFS; spread ≤ 3 LU; mono sin notch > 6 dB; sin NaN | < 7/10 demuestran el motor; spread > 3 LU tras normalizar | Banco + tabla + WAVs | WP10 | Media |
| `S10` | Soak y estabilidad | 10 min, 16 voces, feedback máximo, freeze, 4 SR × 5 bloques, 100 preset loads | Sin NaN/Inf/denormals; memoria estable; sin clicks; CPU dentro de límite | Cualquier NaN/Inf recurrente; crecimiento de memoria; crash | Log de soak + gráficos | WP12 | Baja |
| `S11` | Baseline perceptual y protocolo A/B | Harness de R0: S1–S8, 11 presets baseline, máscaras A/B, rúbrica, métricas | Dos pasadas reproducen el mismo render; 6–10 oyentes posibles; manifiesto completo | No hay forma ciega ni baseline reproducible | `renders/v2/baseline/`, `manifest.json`, `rubric.md` | R0 | Media |
| `S12` | Contrato 144 y bypass exacto | Extender params/presets; null test contra v0.2.1; state round-trip; migrador explícito | 144 IDs; v1 intacto; null test ≤ −120 dBFS; sin click; probe 144 | Cualquier cambio audible en v1; bypass no exacto; colisión de IDs | Contrato golden + WAV nulo + probe | R1 | Alta |
| `S13` | `texture_core` + Shatter | Burst generator, IOI log-normal, refractory, variación por evento, high-mid, CPU | IOI CV 0,25–0,70; densidad 6–18; sin machine-gun; CPU en presupuesto | Grilla 1/16; eventos idénticos; CPU > `CPU-06` | IOI/CSV + renders A + CPU | R2 | Alta |
| `S14` | Tearing y Suction | PM/modal inarmónico; sub drop 55→28; width 1→0,05; ducking B/D | Inharmonicidad > 0,35; sub drop ≥ 20 %; no riser; mono | Bitcrush; riser; sub ausente; inestabilidad modal | Renders B/C + espectros | R3–R4 | Alta |
| `S15` | Disintegration e Impact/Void | Freeze/grano vs reverb; silencio con corte/hold/release/bloom; ducking | Freeze ≠ reverb; silencio 5–30 %; ducking ≥ 12 dB; reverb duckeada | Reverb wash; mute sin forma; freeze trabado | Renders D/E + envolventes | R5–R6 | Alta |
| `S16` | Choreography y 11 controles | Etapas con histéresis/dwell/crossfade; mapeo de 11 controles; freeze recovery; A/B | 5 etapas; no Void→Instability; 11 controles audibles; sin zipper; bypass | Etapas no se sostienen; controles decorativos; zipper | Renders de barrido + test de controles | R7 | Alta |
| `S17` | UI IDENTITY y presets experimentales | Rail 2×6 con 11 knobs y 4 grupos; legacy en ADVANCED; cobertura 144; test de tareas; schema v2 | < 2 min al primer sonido; sin overflow; 144 cubiertos; v1 intacto | 11 knobs ilegibles; overflow; presets v2 promovidos antes de tiempo | PNG + checklist + `validate.py` | R9 | Alta |
| `S18` | Protocolo perceptual completo | S1–S8, A/B ciego contra v0.2.1, 6–10 oyentes, 3 sistemas, fatiga 30 min, métricas | G-SI-1–6; identidad/tiempo ≥ 70 %; genérico ≤ 30 %; preferencia ≥ 60 %; fatiga ≥ 70 % | Cualquier rechazo de §9.6; < 6 oyentes; orden no ciego | `ab_report.md`, `metrics.csv`, `verdict.md` | R10 | Alta |

Paralelización: `S0` es la base del baseline; `S11`–`S18` son la base de la ola
v2. `S12`–`S16` pueden prepararse en paralelo cuando su R compila, pero `S18` no
se adelanta: necesita R8/R9 y el protocolo de R0. `S11` y `S18` son gates
perceptuales y no se sustituyen con tests numéricos.

### 7.3 Gates

**Gates del baseline v0.2.1 (cerrados):**

| Gate | Entrada | Criterio de salida | Si falla |
| --- | --- | --- | --- |
| `G0` | WP0, S0 | Harness reproducible; licencias inventariadas; CI de plugin; baseline de CPU | No empezar DSP; arreglar medición/CI |
| `G1` | S1–S5 | CPU con margen; colapso convincente; alias en objetivo; RT safety; voice/MPE sin clicks | Replanificar voces/modos/colapso; no pasar a UI |
| `G2` | S6–S9 | UI usable; host matrix OK; presets/loudness/mono OK; scanner fix | Recortar páginas, presets o formatos; no packaging final |
| `G3` | S10, WP11 | Soak estable; instalación limpia; probe OK; legal clearance | No release; hotfix o postergar |

**Gates de la ola v2 (`V-G0`–`V-G6`):**

| Gate | Entrada | Criterio de salida | Si falla |
| --- | --- | --- | --- |
| `V-G0` | R0, S11 | Baseline S1–S8 + 11 presets reproducible; protocolo ciego y rúbrica aprobados; sin audio de terceros | No empezar R1; arreglar harness/protocolo |
| `V-G1` | R1, S12 | 144 IDs; defaults; null test ≤ −120 dBFS; v1 intacto; state round-trip; probe 144 | No empezar capas; corregir contrato/bypass |
| `V-G2` | R2, S13 | IOI CV 0,25–0,70; densidad 6–18; variación por evento; high-mid; CPU; bypass 0 | No empezar R3–R6; corregir A |
| `V-G3` | R3–R6, S14/S15 | Inharmonicidad > 0,35; sub drop ≥ 20 %; freeze ≠ reverb; silencio 5–30 %; ducking; mono | Replanificar la capa que falla; no pasar a R7 |
| `V-G4` | R7, S16 | 5 etapas/histéresis; 11 controles audibles; no Void→Instability; freeze recovery; bypass | No integrar; simplificar etapas/controles |
| `V-G5` | R8–R9, S17 | Bypass exacto; 16 voces; state; probe; UI 144; presets experimentales; sin promoción | No promover; recortar UI o integración |
| `V-G6` | R10, S18 | G-SI-1–6; fatiga 30 min; mono; soak; sample rates | No promover presets ni release de identidad; repetir protocolo |

Regla de promoción: un preset v2 solo deja `experimental` si `V-G6` pasa
completo. La promoción exige identidad ≥ 70 %, tiempo ≥ 70 %, no-genérico
≤ 30 %, preferencia ≥ 60 %, fatiga ≥ 70 %, métricas objetivas dentro de §9.3 de
la identidad, mono ≤ 3 dB de pérdida y aprobación de PROD/QA. Si falla un solo
criterio, el preset queda experimental o se descarta.

### 7.4 Reglas de parada

- Si `CPU-01` se materializa en S1 con 8 modos > 70 %: **parar** y decidir 12
  voces, 1× o recorte de motores antes de escribir UI.
- Si `MUS-01` no se resuelve en 3 iteraciones de S2: **simplificar** el colapso a
  una firma clara y renombrar el control; no seguir agregando capas.
- Si `RT-01` no se puede eliminar en S4: **rediseñar** la ruta de audio; no
  aceptar allocations “pequeñas”.
- Si `ALIAS-01` no baja de −55 dB a 2× tras ADAA y límite: **limitar** el rango
  de fold/fracture o subir el default a 4× con CPU recalculada.
- Si `PROD-02` no llega a 7/10 presets: **rehacer** el banco antes de WP11.
- Si dos gates consecutivos fallan por la misma causa: **cambiar la
  arquitectura**, no el messaging.

Reglas de parada de la ola v2:

- Si `IDN-01` se materializa en `V-G2`/`V-G3`: **parar** y reducir capas o
  reescribir el scheduler antes de R7; no se compensa con más densidad.
- Si `IDN-02` no baja de CV 0,25 con C1–C4 desfasados: **cambiar la topología de
  relojes**, no agregar jitter aleatorio.
- Si `CPU-06` supera el techo: **bajar densidad/capas o voces** antes de tocar
  la UI; no se acepta “CPU alta pero suena bien”.
- Si `MIG-02` no da null test: **no hay A/B válido**; se bloquea la promoción
  hasta corregir el bypass.
- Si `VAL-01` no alcanza 6 oyentes o el orden no es ciego: **tratar como fallo**,
  no como aprobación condicional.
- Si `UI-03` no permite encontrar FRACTURE/VOID en < 2 min: **rail reducida + drawer**;
  no se agregan páginas.

### 7.5 Evidencia y cadencia

- Guardar artefactos en `docs/temporal-fracture/evidence/` o en el directorio de
  QA del plugin, con subcarpeta por spike.
- Cada spike produce: README de 1 página, comando, commit, specs de máquina,
  tabla de resultados, artefactos y veredicto (`continuar`, `matar`,
  `replanificar`).
- Revisión de riesgos: en cada gate y al cierre de cada WP. En cada revisión se
  actualizan estado, trigger y evidencia.
- Un riesgo crítico solo pasa a `Aceptado` con firma del owner y gate de
  aprobación.

---

## 8. Riesgos legales y de licencias

> Este apartado es una guía de ingeniería, no asesoría legal. Antes de publicar
> un binario, la revisión legal es obligatoria.

### 8.1 Inventario de licencias

| Componente | Licencia | Obligación / riesgo | Acción |
| --- | --- | --- | --- |
| Código de Klyntone Fracture | GPL-3.0-or-later | Distribuir fuente o oferta escrita; sin restricciones adicionales; avisos | `LICENSE`, headers, source offer en release |
| `nice-plug` 0.4.2 / core / egui / derive | ISC | Mantener copyright y permiso | Incluir en `THIRD_PARTY_LICENSES.md` |
| VST3 SDK vía `vst3` | GPL-3.0 o licencia propietaria Steinberg (dual) | Si se usa GPL-3.0, el plugin debe ser GPL-compatible; aviso de marca VST | Usar opción GPL; aviso “VST es marca de Steinberg; Klyntone no está afiliado” |
| `egui` / `eframe` / `egui-wgpu` | MIT OR Apache-2.0 | Aviso de licencia y copyright | Incluir avisos |
| `raw-window-handle` / `winit` | MIT OR Apache-2.0 | Aviso | Incluir avisos |
| `serde` / `serde_json` | MIT OR Apache-2.0 | Aviso | Incluir avisos |
| `png` (dev-dependency) | MIT OR Apache-2.0 | Solo tests; no release | Documentar como dev |
| CLAP (si se adopta) | MIT | Aviso; no obliga a abrir el plugin | Incluir aviso si se distribuye `.clap` |
| `klyntone-plugin-common` | GPL-3.0-or-later (interno) | Compatible con el plugin | Aviso interno |
| Fuentes Inter / JetBrains Mono | OFL-1.1 | Se pueden embeber; no vender las fuentes por separado; mantener OFL | Incluir OFL y aviso |
| Presets del banco | Originales de Klyntone | No hay licencia de terceros | Declarar autoría y año |

### 8.2 Obligaciones de distribución

- **GPL:** el binario debe ir acompañado de la fuente correspondiente o de una
  oferta escrita válida; no se puede imponer una restricción adicional sobre el
  código; los scripts de build/instalación también son GPL.
- **VST3:** mantener el aviso de Steinberg y la marca; no usar logos de Steinberg
  ni sugerir afiliación. Si se distribuye CLAP, su licencia MIT es independiente.
- **THIRD_PARTY_LICENSES.md:** debe existir en el repo y en el bundle; incluir
  todas las dependencias de runtime, no solo las obvias.
- **AppImage/PKGBUILD:** deben apuntar a la fuente y respetar la licencia; el
  `install-user.sh` no puede relicenciar el binario.
- **Fuentes:** mantener el texto OFL y no subsetear de forma que impida la
  atribución.

### 8.3 Originalidad y procedencia

Reglas:

1. **No copiar código de terceros.** Los algoritmos se implementan desde
   papers, libros o diseño propio; se registra la referencia.
2. **NOCTYRA se reutiliza con licencia y trazabilidad.** Es el mismo proyecto y
   la misma licencia, pero cada primitiva extraída a `klyntone-synth-core` debe
   tener nota de origen y test.
3. **No copiar presets, nombres ni sound design de Arturia, Yamaha, Spectrasonics
   u otros.** La inspiración es estética, no de contenido.
4. **No copiar la UI.** La distribución de páginas y el lenguaje visual son
   originales de Klyntone; el panel de referencia solo inspira.
5. **Registro de similitud:** si una implementación se parece demasiado a una
   fuente, se rewrites o se documenta la licencia compatible.

### 8.4 Samples y contenido de terceros

El límite de §1.2 es absoluto: **cero samples, cero grabaciones, cero audio
importado**. Controles:

- Chequeo CI de extensiones `.wav`, `.aif`, `.aiff`, `.flac`, `.mp3`, `.ogg`,
  `.sfz`, `.sf2` en `presets/`, `assets/` y `src/`.
- Los WAVs de QA (`renders/`) son artefactos de validación, no contenido; no se
  empaquetan en el bundle.
- No se usan grabaciones de referencia dentro del producto; si se usan para
  análisis, son propias o licenciadas y no se distribuyen.
- Los presets no contienen rutas a archivos ni blobs de audio.

Si aparece un archivo de audio en el repo, `LEG-05` se materializa: se elimina,
se regenera el artefacto y se audita el historial antes de release.

### 8.5 Nombres y marcas

- “Fracture” y “Klyntone” deben buscarse en USPTO/EUIPO antes de v0.1.
- Los nombres de presets son originales; no se usan títulos de películas,
  canciones, artistas, compositores ni marcas.
- No se usa “inspired by [artista]” en metadata, README o tags.
- No se usan logos de Steinberg, VST, CLAP ni de otros fabricantes.
- Si hay conflicto, se renombra el producto y se mantienen los IDs internos.

### 8.6 Patentes y trade dress

La síntesis modal, el delay modulado y el time-stretch son técnicas con mucha
literatura y patentes históricas. El riesgo es bajo, pero existe. Medidas:

- Implementar desde fuentes públicas y diseño propio; evitar copiar una
  implementación patentada paso a paso.
- Revisar libertad de operación si el colapso usa una técnica muy específica.
- Diseño visual original; no imitar el layout de un producto existente.
- Si hay reclamo, la contingencia es rediseñar la etapa o licenciar.

### 8.7 Presets de usuario y contenido de terceros

La v1 no tiene user bank. Si se agrega:

- El usuario es dueño de sus presets; Klyntone no reclama licencia sobre ellos.
- No se incluyen bancos de terceros sin permiso.
- El formato de export es el mismo schema; no se empaquetan samples.
- La carpeta XDG y la validación se documentan.

### 8.8 Checklist de clearance antes de v0.1

- [ ] `THIRD_PARTY_LICENSES.md` completo y presente en el bundle.
- [ ] Fuente GPL disponible y aviso VST3/Steinberg.
- [ ] `cargo metadata` sin licencias desconocidas.
- [ ] Sin archivos de audio en `presets/`, `assets/` ni `src/`.
- [ ] Sin nombres de películas/artistas/marcas en presets o metadata.
- [ ] Búsqueda de marca de “Fracture” y “Klyntone” hecha.
- [ ] Revisión de similitud de código y procedencia de primitivas.
- [ ] Diseño de UI original documentado.
- [ ] Presets originales con autoría declarada.
- [ ] Revisión legal final antes de publicar el binario.

---

## 9. Seguimiento y gobierno del registro

### 9.1 Cadencia

- **WP0–WP2:** revisión en cada gate; los riesgos críticos se revisan en cada
  merge de interfaz.
- **WP3–WP10:** revisión al cierre de cada WP; foco en CPU, alias, colapso y
  presets.
- **WP11–WP12:** revisión al cierre de cada WP; foco en packaging, host, soak y
  legal.
- **R0–R10:** revisión al cierre de cada R y en `V-G0`–`V-G6`; foco en identidad,
  IOI, capas, CPU, bypass y validación perceptual.
- **Post-release:** revisión por release; los triggers de campo (crash, CPU,
  quejas de fatiga) se agregan como riesgos nuevos.

### 9.2 Cambios de estado

| Transición | Requisito |
| --- | --- |
| Abierto → Mitigado | Evidencia de test/spike con comando y artefacto |
| Mitigado → Cerrado | Test en CI o release; no reaparece en 2 gates consecutivos |
| Abierto → Aceptado | Owner + gate + justificación; solo para score ≤ 4 |
| Cualquiera → Materializado | Trigger cumplido; contingencia activada; se registra impacto |
| Materializado → Mitigado | Corrección verificada y test de regresión |

### 9.3 Plantilla para un riesgo nuevo

```text
ID:
Categoría:
Riesgo:
P: A/M/B
I: A/M/B
Trigger observable:
Mitigación:
Contingencia:
Owner:
WP/R:
Gate:
Evidencia:
Estado:
```

### 9.4 Señales de que el registro está fallando

- Hay riesgos sin trigger numérico.
- Hay riesgos críticos “aceptados” sin spike.
- Los benchmarks no se pueden repetir.
- La tabla de §7 y el código divergen.
- Se agregan features sin WP/R ni impacto.
- Un riesgo de identidad se cierra sin A/B ciego.
- El agente responsable dice “después lo vemos” sobre CPU, alias, colapso o
  fatiga.

---

## Apéndice A — Mapa WP/R → riesgos

### A.1 Baseline v0.2.1

| WP | Riesgos principales |
| --- | --- |
| WP0 | `PROJ-01`, `PROJ-06`, `PLT-01`, `DEP-01`, `LEG-02`, `LEG-03` |
| WP1 | `PAR-01`, `PAR-02`, `STATE-01`, `PROJ-02`, `PROJ-03` |
| WP2 | `RT-01`, `MPE-01`, `MPE-02`, `VOICE-01`, `RNG-01`, `PROJ-02` |
| WP3 | `ALIAS-01`, `DEP-01`, `PROD-03`, `LEG-03` |
| WP4 | `CPU-02`, `DSP-01`, `DSP-04`, `RT-03`, `D-02`, `D-03` |
| WP5 | `CPU-01`, `PROD-04` |
| WP6 | `HOST-01`, `HOST-02`, `SYNC-01`, `RNG-01`, `DET-01` |
| WP7 | `MUS-01`, `FRZ-01`, `DSP-02`, `DSP-03`, `OVS-01`, `LAT-01` |
| WP8 | `ALIAS-02`, `LAT-02`, `PROD-05`, `PROD-06`, `RT-03` |
| WP9 | `UI-01`, `UI-02`, `PROD-07`, `PLT-02` |
| WP10 | `PROD-01`, `PROD-02`, `PROD-03`, `PRES-01`, `STATE-01`, `LEG-04`, `LEG-05` |
| WP11 | `FMT-01`, `FMT-02`, `PKG-01`, `PLT-01`, `PLT-02`, `LEG-01`, `LEG-07` |
| WP12 | `CPU-01`, `CPU-03`, `RT-01`, `RT-02`, `MEM-01`, `PERF-01`, `SAMPLE-01`, `PROJ-07` |
| WP13 | `PKG-01`, `FMT-01`, `PLT-01`, `LEG-01`, `LEG-07` |
| WP14 | `CPU-01`, `CPU-03`, `RT-01`, `RT-02`, `MEM-01`, `PERF-01`, `SAMPLE-01`, `ALIAS-01`, `PROJ-07` |

### A.2 Ola v2 R0–R10

| R | Riesgos principales |
| --- | --- |
| R0 | `VAL-01`, `REF-01`, `PROJ-07` |
| R1 | `MIG-01`, `MIG-02`, `PAR-01`, `PAR-02`, `STATE-01` |
| R2 | `IDN-01`, `IDN-02`, `IDN-03`, `CPU-06`, `ALIAS-01` |
| R3 | `IDN-01`, `IDN-03`, `DSP-01`, `DSP-04`, `ALIAS-01` |
| R4 | `IDN-01`, `IDN-03`, `CPU-06`, `PROD-05` |
| R5 | `IDN-01`, `IDN-03`, `DSP-03`, `CPU-06`, `FRZ-01` |
| R6 | `IDN-03`, `MUS-01`, `FRZ-01`, `LAT-02`, `CPU-06` |
| R7 | `IDN-01`, `IDN-02`, `IDN-03`, `MUS-01`, `FRZ-01`, `CPU-06` |
| R8 | `MIG-02`, `CPU-06`, `RT-01`, `RT-02`, `LAT-01` |
| R9 | `UI-03`, `UI-01`, `PAR-01`, `PRES-01`, `REF-01` |
| R10 | `VAL-01`, `IDN-01`, `IDN-02`, `IDN-03`, `PROD-04`, `PROD-05` |

## Apéndice B — Umbrales de dashboard

### B.1 Baseline v0.2.1

| Métrica | Objetivo | Fallo | Fuente |
| --- | --- | --- | --- |
| CPU 16 voces/8 modos/2× | ≤ 55 % | > 70 % | S1/§13.1 |
| CPU 16 voces/16 modos/2× | ≤ 75 % | > 90 % | S1/§13.1 |
| CPU 8 voces/4×/8 modos | ≤ 55 % | > 70 % | S1/§13.1 |
| Latencia 1× | 0 samples | > 0 | S7/§13.2 |
| Latencia 2×/4× | 50 samples | ≠ 50 | S7/§13.2 |
| Memoria 2× | ≤ 24 MiB | > 24 MiB | S10/§13.3 |
| Memoria 4× | ≤ 40 MiB | > 40 MiB | S10/§13.3 |
| Allocations en `process` | 0 | > 0 | S4/§13.3 |
| Alias saw 2× | ≤ −60 dB | > −60 dB | S3/§13.4 |
| Alias fold 2× | ≤ −55 dB | > −55 dB | S3/§13.4 |
| Alias fold 4× | ≤ −70 dB | > −70 dB | S3/§13.4 |
| Click en cambio | ≤ 0,05 | > 0,05 | S5/§13.5 |
| Stealing | ≤ 0,1 | > 0,1 | S5/§13.5 |
| DC tras release | ≤ −80 dBFS | > −80 dBFS | S10/§13.6 |
| Peak con limiter | ≤ −1 dBFS | > −1 dBFS | S9/§13.6 |
| NaN/Inf en 10 min | 0 | > 0 | S10/§13.7 |
| Presets con peak | ≤ −0,5 dBFS | > −0,5 dBFS | S9/§13.8 |
| Spread de loudness | ≤ 3 LU | > 3 LU | S9 |
| Mono notch | ≤ 6 dB | > 6 dB | S9 |

### B.2 Ola v2

| Métrica | Objetivo | Fallo | Fuente |
| --- | --- | --- | --- |
| IOI CV en Fracture | 0,25–0,70 | < 0,15 o > 0,95 | S13/S18 |
| Densidad en Fracture | 6–18 eventos/s | > 32/s sostenido | S13/S18 |
| Gap ratio | 8–35 % | < 3 % | S18 |
| Silence ratio en Void | 5–30 % | < 2 % | S15/S18 |
| Sub 20–60 Hz | −6 a −18 dB rel. | > −3 dB o < −24 dB | S14/S18 |
| Inharmonicidad B | > 0,35 | < 0,15 | S14 |
| Crest B | 6–14 dB | < 4 dB | S14 |
| Centro espectral Fracture | 2–8 kHz | > 10 kHz sostenido | S18 |
| Correlación mono | > −0,2; sub > 0,8 | < −0,5 | S18 |
| Pérdida mono | ≤ 3 dB | > 6 dB | S18 |
| LUFS | −20 a −14 | > −10 | S18 |
| True peak | ≤ −1 dBFS | > 0 dBFS | S18 |
| Fatiga 4–8 kHz | −6 a −12 dB rel. | > −3 dB constante | S18 |
| Bypass null test | ≤ −120 dBFS | > −120 dBFS | S12 |
| CPU v2 vs baseline | ≤ +10 puntos | > +10 puntos o > 65 % a 16/2×/8 | S13/S18 |
| Identidad / tiempo | ≥ 70 % | < 70 % | S18 |
| No-genérico | ≤ 30 % “glitch” | > 30 % | S18 |
| Preferencia A/B | ≥ 60 % | < 60 % | S18 |
| Fatiga 30 min | ≥ 70 % sin dureza | < 70 % | S18 |

## Apéndice C — Fuentes y trazabilidad

| Afirmación | Fuente |
| --- | --- |
| Límites duros: sin samples, sin audio input, sin slicing | Arquitectura §1.2 |
| 16 voces, MPE always-on, stealing determinista | Arquitectura §6.1 |
| Presupuesto CPU por motor y objetivos | Arquitectura §6.2–6.8, §13.1 |
| Reglas RT, preasignación, RNG, oversampling, latencia | Arquitectura §9.1–9.10 |
| Work packages y camino crítico | Arquitectura §14 |
| Riesgos y decisiones abiertas originales | Arquitectura §15.1–15.2 |
| 133 parámetros y schema de presets | Arquitectura §7, §11 |
| Scanner sin hint `fracture` | Arquitectura §2.4 |
| Canvas 1280×800 y mínimo 1000×640 | Arquitectura §3.5, §10.1 |
| Capas A–E, etapas, C0–C4, 11 controles, 144 IDs, bypass, protocolo A/B | `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §1–§11 |
| Recetas por capa, gain staging, ducking, curvas y presets v2 | `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` §1–§11 |
| Evidencia de release v0.2.1 y desviaciones | `TEMPORAL_FRACTURE_STATUS.md` |
| CPU de NOCTYRA: 47,38 % mejor pasada, 49,37 % peor | `docs/klyntone-noctyra-plan.md` §11.4 |
| Licencias de NOCTYRA y VST3 SDK | `plugins/klyntone-noctyra/THIRD_PARTY_LICENSES.md` |
| Empaquetado actual Orchestra/NOCTYRA | Arquitectura §2.6, §12 |

---

**Fin del documento.** Este registro se actualiza en cada WP/R; los cambios de
riesgo, evidencia y decisión deben quedar en el mismo commit que el cambio de
código o diseño que los motiva.
