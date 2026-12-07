# Fracture — Plan de implementación: Saw Tear

Estado: **T1–T6 implementados; T7 con evidencia automatizada hecha y A/B humano pendiente**  
Alcance: añadir a Fracture el gesto de desgarro metálico con fuente saw y cortes que se ralentizan, a partir del fragmento analizado y de las audiciones de prueba.  
Referencia creativa: solo descriptor perceptual y análisis del archivo aportado por el usuario. No se copia audio, melodía, interpretación ni material de terceros.

---

## 1. Objetivo

Convertir el gesto de las audiciones `Saw Slowdown` y `Razor Slowdown` en una capacidad
real del DSP de Fracture, no en un efecto de render externo.

El gesto objetivo tiene cuatro rasgos inseparables:

1. **Fuente saw**: armónicos densos, con mordida en agudos-medios.
2. **Cortes rápidos**: una secuencia de huecos/recortes de amplitud, no un LFO sinusoidal.
3. **Desaceleración**: la repetición empieza rápida y se va frenando hasta quedar casi
   suspendida.
4. **Desgarro metálico**: el corte no es limpio; deja aspereza, parciales inarmónicos y una
   cola resonante.

La implementación debe sonar a **materia que se desgarra y pierde velocidad**, no a
tremolo de EDM, gate cuadrado, arpegio ni bitcrush.

---

## 2. Evidencia del fragmento

Archivo analizado: 13,61 s, 48 kHz, estéreo, 16-bit. El usuario pidió ignorar los golpes
graves y concentrarse en el desgarro agudo.

Datos objetivos del tramo donde el desgarro es más claro (**3,6–5,2 s**):

| Métrica | Valor observado |
| --- | ---: |
| Energía 20–60 Hz | ~4,8 % |
| Energía 60–250 Hz | ~17,0 % |
| Energía 250 Hz–2 kHz | ~45,6 % |
| Energía 2–8 kHz | ~26,9 % |
| Energía 8–20 kHz | ~5,6 % |
| Centroide 2–16 kHz | ~5,2 kHz |
| Planitud espectral 2–16 kHz | ~0,3 |
| Coherencia estéreo 2–8 kHz | ~0,26 |

Lectura: no es solo “aire” extremo ni un seno agudo. Hay una **textura ancha y áspera en
2–8 kHz**, una presencia menor pero audible en 8–20 kHz y una base tonal/armónica. La
planitud intermedia sugiere mezcla de ruido/resonancia, no ruido blanco puro ni tono fijo.
La capa grave está muy centrada; el desgarro agudo es más ancho en estéreo.

El usuario describió además el gesto como **cortes tipo tremolo que se va ralentizando** y
una fuente con **algo de saw**. Esa descripción es la que manda para el diseño temporal.

---

## 3. Decisión de producto

### 3.1 Recomendación

Implementar una nueva función de **Saw Tear** dentro de la ruta de identidad Metallic
Tearing, ejecutada por voz y no como un plugin nuevo ni un efecto externo:

- el saw puede salir del DF existente (`df_wave = Saw`) en la primera versión;
- los cortes se generan con un **TearClock** procedural;
- el desgarro metálico se obtiene con saturación suave, filtro/realce de agudos-medios y
  resonadores inarmónicos;
- la desaceleración es una **curva de fase**, no un LFO ni un buffer repetido.

### 3.2 Tres variantes sobre un solo motor

Sí se pueden las tres. No son tres DSP distintos: son **tres parameterizaciones del mismo
`TearClock` + `TearGate` + `SawTear`**. El motor es uno; lo que cambia es la tasa, la curva,
el duty, la profundidad, la inarmonicidad y la mezcla.

| Variante | Carácter | Ajuste principal |
| --- | --- | --- |
| **Saw Tear** | áspera, ancha y ruidosa | tasa 19→4,2 Hz, duty 0,64, `tearing` alto, ruido moderado |
| **Razor Shard** | tonal, resonante y cortante | tasa 26→3,1 Hz, duty 0,52, inarmonicidad y `resonance` altos |
| **Saw Tear Hybrid** | punto medio | 22→3,6 Hz, duty 0,58, mitad de ruido, cola media |

Las tres se guardan como **presets nuevos** (ver §7). El código no se triplica y no se elige
una “ganadora” antes de la escucha: las tres conviven y la A/B decide cuáles se quedan.

### 3.3 Contrato

**Decidido:** no agregar IDs nuevos. Usar los 11 `id_*` existentes y el contrato de 144 IDs.
Las tres variantes se diferencian por preset, no por parámetros nuevos.

Si durante la escucha hace falta controlar la velocidad inicial y final por separado, abrir
una decisión posterior:

- opción A: mantener 144 IDs y derivar tasas de `id_density`, `id_evolution` e
  `id_instability`;
- opción B: agregar `id_tear_rate` e `id_tear_slow` (146 IDs), lo que exige bump de
  contrato, migración y actualización de todos los docs. No hacerlo sin aprobación.

---

## 4. Arquitectura DSP

### 4.1 Ubicación

Nuevo módulo:

```text
plugins/klyntone-fracture/src/dsp/identity/tear.rs
```

Contiene:

- `TearClock`: fase, tasa instantánea, duración, curva, jitter y reinicio.
- `TearGate`: forma de los cortes, duty, profundidad, attack/release suaves.
- `SawTear`: fuente saw, filtro, saturación y mezcla con la voz.

Integración:

```text
note-on → voice (DF saw + CR + … + SawTear) → voice sum
        → A shatter → B metallic (combs) → C suction
        → D freeze → collapse → chain → E void
```

**Decidido: por voz.** El `TearClock` y el `SawTear` viven en `Voice`, no en el bus. Cada
voz tiene su propia fase, tasa y gate, y `note-on` los reinicia con determinismo. El tear se
suma a la salida de la voz antes de mezclar al bus; la capa B global (combs) sigue igual.

Punto de inserción concreto en `src/dsp/voice.rs::render_chunk`:

```text
df.render_add → copia del saw → SawTear (gate + resonadores) → mezcla a la voz
                               ↘ la copia seca sigue alimentando CR
```

La copia seca del saw mantiene la excitación de CR estable; el tear es una ruta aditiva
controlada por `id_tearing`. Así el gesto no rompe el cuerpo de la voz ni la excitación
existente.

### 4.2 Fuente saw

Primera versión:

- usar el DF existente en `df_wave = Saw`;
- subir el registro con `df_pitch` (en las audiciones, +12 st);
- limitar el contenido bajo con un paso alto de 250–500 Hz antes del tear;
- mantener el sub fuera de esta capa: el peso grave no debe entrar en el gesto agudo.

Si el saw del DF no alcanza:

- añadir un oscilador saw bandlimited en `texture_core` o `SawTear`;
- PolyBLEP/ADAA y oversampling selectivo;
- seguimiento de nota por voz para que un acorde no colapse en una sola frecuencia.

No usar una grabación de saw, ni un wavetable de terceros, ni audio del fragmento.

### 4.3 Fase y tasa desacelerada

La tasa no debe ser una senoidal. Se define una tasa instantánea que cae con el tiempo:

```text
u = clamp(t / T, 0, 1)
rate(t) = end + (start - end) * (1 - u)^curve
phase(t) = ∫ rate(t) dt + jitter(t)
```

En implementación discreta:

```text
u = t / T
phase += rate(t) * dt
phase += jitter_depth * noise_sample
cycle = phase mod 1
```

Parámetros iniciales:

| Parámetro | Rango | Default conceptual |
| --- | ---: | ---: |
| `start_hz` | 12–30 Hz | 19–26 Hz |
| `end_hz` | 2–6 Hz | 3–4 Hz |
| `T` | 1,2–5 s | 2,7–3,0 s |
| `curve` | 0,6–2,2 | 1,1–1,5 |
| `jitter` | 0–0,35 ciclo | 0,10–0,20 |
| `depth` | 0,4–1,0 | 0,82–0,96 |
| `duty` | 0,45–0,75 | 0,52–0,64 |

La fase debe ser determinista por nota/voz y reiniciarse en note-on. No usar
`Instant::now`, orden de UI ni tamaño de bloque.

### 4.4 Forma del corte

El corte no es un gate cuadrado. Para cada ciclo:

```text
if cycle < edge:
    gate = smoothstep(cycle / edge)
elif cycle < duty - edge:
    gate = 1
elif cycle < duty:
    gate = 1 - smoothstep((cycle - (duty - edge)) / edge)
else:
    gate = 1 - depth
```

- `edge` equivalente a 0,5–3 ms para evitar clicks.
- `depth` controla cuánto se apaga: no siempre a cero; el “hueco” es parte del fraseo.
- `duty` controla la proporción abierta/cerrada.
- jitter pequeño en fase y en duración para que no sea una grilla.
- el ataque del saw no se reemplaza: el corte moldea la señal viva.

En la primera implementación, el corte se aplica a la señal **después** del filtro saw y
antes de los resonadores metálicos, para que el hueco también excite la cola.

### 4.5 Desgarro metálico

Cadena propuesta:

1. Saw source.
2. High-pass 250–500 Hz.
3. Realce/peaking 2–5 kHz.
4. Saturación suave (`tanh`/ADAA) con makeup controlado.
5. Banco de 3–5 resonadores inarmónicos de corta vida (no un pad).
6. Mezcla del ruido filtrado de baja amplitud para la aspereza.
7. Cola corta; la reverb no debe llenar los huecos.

No usar bitcrush, sample-and-hold de buffer, gate de 1/16 ni un LFO cuadrado.

### 4.6 Cola y cierre

Después de la fase de cortes:

- `id_collapse` puede congelar/difuminar una parte de la resonancia;
- `id_void` puede abrir un hueco largo, no un mute aleatorio;
- la cola debe decaer de forma natural, no resetear el saw de golpe;
- si el usuario suelta la nota, el release del voice sigue mandando.

---

## 5. Mapeo a los 11 controles existentes

| Control | Papel en Saw Tear | Curva |
| --- | --- | --- |
| `id_fracture` | presencia global del gesto y etapa | S con meseta |
| `id_shatter` | profundidad de los cortes y duty | exponencial |
| `id_density` | tasa inicial del tear si se decide derivarla | logarítmica |
| `id_instability` | jitter de fase/duración y asimetría | lineal con umbral |
| `id_metallic` | cantidad de parciales inarmónicos y brillo | exponencial |
| `id_tearing` | mezcla saw/desgarro y énfasis 2–8 kHz | exponencial |
| `id_suction` | no debe dominar el tear; solo aire/impulso | cuadrática |
| `id_collapse` | cola, freeze y desintegración posterior | S con histéresis |
| `id_evolution` | duración de la desaceleración y deriva | lineal lenta |
| `id_void` | silencio/gaps largos, no los cortes | cuadrática |
| `id_resonance` | decay y cuerpo de los resonadores | logarítmica |

Regla: `id_tearing` no debe convertirse en un “mix de efecto”. Es la cantidad de materia
desgarrada; el saw y los cortes deben existir incluso con `id_shatter` bajo, pero con menos
hueco.

---

## 6. Disparo y polifonía

**Decidido: por voz.**

- `TearClock` y `SawTear` por voz, afinados con la nota de la voz.
- `note-on` reinicia fase, tasa y jitter con semilla derivada de la voz.
- `note-off` deja que la cola y los resonadores decaigan; no corta el tear en seco.
- El tear se suma a la salida de la voz antes del bus; la capa B global no cambia.
- En robo de voz, el tear sigue el `steal_fade` existente, sin reset brusco.
- Presupuesto: máximo 8 voces con tear simultáneo (las demás siguen sonando sin tear).
  Es un límite de CPU configurable, no un parámetro nuevo del contrato.
- Un acorde de 8–16 voces no debe disparar 16 relojes caros: las voces por encima del
  presupuesto comparten un tear “reducido” o se omiten con degradación suave.

El bus global solo se usa como **arnés offline de T3**, nunca como ruta de producto. El test
aislado renderiza el tear sobre una señal de prueba para medir métricas sin tocar el engine.

---

## 7. Presets nuevos

**Decidido:** sí, presets nuevos. Las tres variantes entran como presets del banco embebido.

El banco actual es `Init + 10` = 11 presets y el número está fijado en tests, validador y
documentación. Pasar a `Init + 13` = **14 presets** es un cambio de contrato de banco, no
solo de audio. Hay que actualizarlo de forma atómica.

### 7.1 Saw Tear

- Categoría `Glass`; tags `saw`, `tear`, `experimental`.
- DF saw +12 st, CR metal/glass, decay 1–2 s.
- identity: `id_tearing` 0,82, `id_metallic` 0,72, `id_shatter` 0,32,
  `id_instability` 0,18–0,25, `id_evolution` 0,30.
- tear: 19→4,2 Hz en 2,7 s, duty 0,64, depth 0,82, edge 1,5 ms.
- Sin sub ni reverb en la audición; la reverb se añade después.

### 7.2 Razor Shard

- Categoría `Glass`; tags `saw`, `razor`, `experimental`.
- DF saw/fractured, CR glass/metal con inarmonicidad alta.
- identity: `id_tearing` 0,98, `id_metallic` 0,92, `id_resonance` 0,82,
  `id_instability` 0,35, `id_evolution` 0,48.
- tear: 26→3,1 Hz en 3 s, duty 0,52, depth 0,96, edge 1,0 ms.
- Cola más larga y resonante; sin graves ni impactos.

### 7.3 Saw Tear Hybrid

- Categoría `Hybrid`; tags `saw`, `tear`, `hybrid`, `experimental`.
- Punto medio: saw con ruido moderado, resonadores medios.
- identity: `id_tearing` 0,90, `id_metallic` 0,82, `id_resonance` 0,68,
  `id_instability` 0,26, `id_evolution` 0,38.
- tear: 22→3,6 Hz en 2,8 s, duty 0,58, depth 0,88, edge 1,2 ms.

### 7.4 Archivos que hay que tocar al añadir presets

| Archivo | Cambio |
| --- | --- |
| `presets/presets.json` | 3 presets nuevos con los 144 IDs, schema v2 |
| `presets/validate.py` | `len != 11` → 14; `10` → 13; mensajes SCH-006 |
| `presets/README.md` | tabla de banco, tabla de loudness, conteo “11 presets” |
| `tests/preset_schema.rs` | `FACTORY_NAMES` de 10 a 13; `len` 11 → 14 |
| `tests/preset_render.rs` | `presets().len()` 11 → 14 |
| `tests/render_presets.rs` | `profile_for` con las tres entradas nuevas |
| `README.md` | “11 presets” → 14 |
| docs de preset spec y README | conteo y tabla del banco |

No promover ninguna variante por encima de las otras antes de T7. Las tres llevan el tag
`experimental` hasta que la A/B decida si se quedan las tres, una o ninguna.

Después de la A/B, si alguna no aporta, se retira del banco con el mismo procedimiento
atómico. No se dejan presets “muertos” ni duplicados.

---

## 8. UI y telemetría

Sin nuevos IDs en la primera fase.

- La página IDENTITY ya tiene `TEARING`; añadir un readout de estado:
  `TEAR 19→4 Hz · 2.7 s · D 0.82`.
- Añadir telemetría en `SharedState`: `tear_rate_hz`, `tear_phase`, `tear_depth`,
  `tear_active`, `tear_voice_count`.
- En ADVANCED, un pequeño “Saw Tear monitor” de solo lectura con la curva de tasa.
- No añadir un knob nuevo; si se decide la opción B, se discute por separado.

---

## 9. Tests y criterios de aceptación

### 9.1 Unitarios

- La tasa empieza en `start_hz` y termina en `end_hz` dentro de ±5 %.
- La tasa es monótona decreciente; no hay rebotes.
- `phase` es continua y determinista para la misma semilla.
- El gate no produce saltos > umbral de click con edge de 0,5–3 ms.
- `depth=0` devuelve señal seca; `depth=1` produce huecos audibles.
- `note_on` reinicia el gesto; `note_off` no corta la cola de forma abrupta.

### 9.2 Render objetivo

Estímulo: C5 sostenido 5 s; después C4+E4 y acorde de 8 voces.

| Métrica | Objetivo |
| --- | --- |
| 2–8 kHz | 20–40 % de energía en el tramo de desgarro |
| 8–16 kHz | 2–8 % |
| 20–250 Hz | < 15 % en la capa aislada |
| Centroide 2–16 kHz | 3–6 kHz |
| Cortes | tasa inicial > final × 2 |
| Regularidad | CV de intervalos > 0,15; sin grilla exacta |
| Clicks | `max_abs_diff` bajo el umbral de la suite |
| Estéreo | correlación > −0,2; mono sin cancelación |
| CPU | dentro del presupuesto de voz; 8–16 voces sin xruns |

### 9.3 A/B

- A: Saw Tear.
- B: Razor Shard.
- C: Saw Tear Hybrid.
- R: referencia aportada por el usuario, solo escucha local; no se empaqueta.
- Protocolo ciego, mismo MIDI y misma ganancia; orden rotado entre pasadas.
- Criterios: “se parece al gesto”, “los cortes se frenan”, “hay saw”, “hay metal”,
  “no suena a tremolo genérico”, “no cansa”.
- Resultado esperado: elegir una variante primaria y decidir si las otras dos se quedan
  como alternativas del banco o se retiran.

### 9.4 Regresión

- Bypass exacto con los 11 `id_*` en default.
- 144 IDs y schema v2 intactos; los 10 presets originales conservan sus valores.
- Banco de 14 validado por `validate.py` y por los tests de schema.
- Tests existentes de contrato, render, UI, preset cycles y CPU.
- El nuevo procesador no debe alterar el path de v0.2.1.

---

## 10. Fases de implementación

| Fase | Entrega | Depende de | Gate |
| --- | --- | --- | --- |
| **T0** | Congelar referencia, métricas y decisión de variante | Fragmento y audiciones | `T-G0` |
| **T1** | `TearClock` puro + tests de tasa/fase | T0 | `T-G1` |
| **T2** | `TearGate` + tests de click/duty/depth | T1 | `T-G1` |
| **T3** | `SawTear` aislado en arnés offline, sin integrar al plugin | T2 | `T-G2` |
| **T4** | Integración por voz, note-on y límite de tears | T3 | `T-G3` |
| **T5** | Mapeo a los 11 controles, 3 presets nuevos y banco de 14 | T4 | `T-G4` |
| **T6** | UI/telemetría y prueba de acorde/polifonía | T5 | `T-G5` |
| **T7** | A/B, mezcla completa, mono/CPU y promoción | T6 | `T-G6` |

### T0 — Referencia y decisión

- Conservar el fragmento solo como referencia local de escucha, fuera del repo.
- Fijar las tres parameterizaciones (Saw Tear, Razor Shard, Hybrid) y sus rangos.
- Fijar la duración, el límite de 8 tears y el protocolo A/B.

### T1 — Reloj

- Struct puro, sin audio, sin allocations.
- Tests de tasa inicial/final, monotonía, jitter y determinismo.
- No tocar el engine todavía.

### T2 — Gate

- Forma de corte con edge suave.
- Tests de discontinuidad y de duty/depth.
- Asegurar que no es un LFO sinusoidal ni un gate de 1/16.

### T3 — SawTear aislado

- Render de C5, C4+E4 y acorde en un arnés offline.
- Análisis 2–8/8–16 kHz, centroide, planitud, cortes.
- Ajustar las tres parameterizaciones antes de integrar.
- El arnés simula note-on/note-off, pero no es la ruta del plugin.

### T4 — Integración por voz

- Estado `TearClock`/`SawTear` dentro de `Voice`.
- Reset determinista en `begin_note`; cola en `note-off`; fade en robo.
- Copia seca del saw para CR; tear aditivo a la salida de la voz.
- Límite de 8 tears simultáneos con degradación suave.
- Bypass exacto con `id_tearing = 0` y convivencia con los combs actuales.

### T5 — Controles y presets

- Mapear los 11 controles a la ruta de tear.
- Crear los 3 presets experimentales: Saw Tear, Razor Shard, Saw Tear Hybrid.
- Actualizar banco a 14: JSON, validador, tests, README y docs.
- No promover ninguna variante por encima de otra antes de T7.

### T6 — UI y polifonía

- Readout de tasa y telemetría, incluyendo número de voces con tear activo.
- Probar 8–16 voces y robo de voces.
- Verificar la degradación suave por encima de 8 tears.
- Ajustar CPU y perfil de calidad; no tocar el contrato de IDs.

### T7 — QA y promoción

- A/B ciego de las tres variantes contra la referencia aportada.
- Render completo, mono y CPU en acorde.
- Decidir si se quedan las tres, una o dos; retirar las descartadas del banco.
- Quitar el tag `experimental` a las que se queden y actualizar docs.
- Solo entonces promover.

---

## 11. Archivos previstos

| Archivo | Cambio |
| --- | --- |
| `src/dsp/identity/tear.rs` | nuevo: clock, gate, saw, resonadores |
| `src/dsp/voice.rs` | estado de tear por voz, reset y mezcla aditiva |
| `src/dsp/identity/mod.rs` | solo telemetría/estado compartido; no procesa el tear |
| `src/dsp/engine.rs` | sin cambio de ruta; verificar reset y robo |
| `src/dsp/mod_matrix.rs` | mapeo de `id_tearing`/`id_evolution` |
| `src/params.rs` | sin cambio; solo si se aprueba la opción B |
| `src/dsp/shared.rs` | telemetría de tear y voz |
| `src/editor/pages.rs` | readout de tasa y voces en IDENTITY |
| `presets/presets.json` | 3 presets nuevos (banco 14) |
| `presets/validate.py` | conteo 14 y mensajes SCH-006 |
| `presets/README.md` | tabla y loudness de los 3 nuevos |
| `tests/preset_schema.rs` | nombres y conteo 14 |
| `tests/preset_render.rs` | conteo 14 |
| `tests/render_presets.rs` | perfiles de gesto nuevos |
| `tests/identity_contract.rs` | tests de tear y determinismo |
| `tests/identity_render.rs` | render aislado y por voz |
| `tests/performance.rs` | CPU de 8–16 voces con tear |
| `README.md` y docs | conteo de presets |

---

## 12. Riesgos

| Riesgo | Señal | Mitigación |
| --- | --- | --- |
| Tremolo genérico | cortes periódicos, EDM | curva no lineal, jitter, duty variable |
| Gate cuadrado | clicks y rigidez | edge 0,5–3 ms, smoothstep |
| Saw genérico | suena a supersaw/preset | filtro, saturación, inarmonicidad y cola |
| Exceso de agudos | fatiga | cupo 2–8 kHz, high shelf controlado, A/B |
| Fase/cancelación | mono débil | núcleo centrado, side controlado |
| CPU en acordes | xruns con 8–16 voces | límite de 8 tears, degradación suave, quality y perfiles |
| Banco desincronizado | tests/validador piden 11 y el JSON tiene 14 | actualización atómica y `validate.py` en CI |
| Note-on perdido | el gesto no arranca | reset por voz y test de eventos |
| Presets prematuros | identidad no aprobada | no promover antes de T-G6 |
| Referencia/legal | copia involuntaria | solo descriptor, sin audio en repo |

---

## 13. Decisiones

### Cerradas

1. **Variantes:** las tres. Un solo motor con tres parameterizaciones y tres presets.
2. **Arquitectura:** por voz desde el principio.
3. **IDs:** mantener 144; sin `id_tear_*` en la primera fase.
4. **Presets:** nuevos. Banco de `Init + 13` = 14, con tag `experimental` hasta T7.

### Abiertas

1. **Fuente saw:** DF existente o un saw dedicado en `texture_core`. Se decide en T3 según
   el render aislado; el DF es la primera opción.
2. **Nombre final del híbrido:** `Saw Tear Hybrid` es un nombre de trabajo.
3. **Supervivencia del banco:** cuántas de las tres se quedan tras la A/B.

No se implementa nada hasta cerrar T1 y confirmar el arranque con el usuario.
