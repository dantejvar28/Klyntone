# Fracture — Especificación DSP

**Producto:** Klyntone Fracture  
**Identidad:** Cinematic Temporal Distortion  
**Documento:** especificación DSP implementable, previa a código  
**Versión de parámetros:** 2 (144 IDs estables: 133 heredados + 11 de identidad)  
**Fuentes autoritativas:** `TEMPORAL_FRACTURE_ARCHITECTURE.md` (§3, §5–§9), `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` (capas A–E, etapas, controles) y `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` (recetas y rangos).  
**Ámbito:** hilo de audio del plugin VST3. UI, presets y empaquetado quedan fuera salvo donde el DSP los necesita.

## 0. Contrato

Este documento describe cómo suena y cómo se implementa Fracture. El contrato pasa de **133 a 144 IDs**: los 133 IDs heredados conservan ID, rango, default, unidad, categoría y motor; los 11 `id_*` de identidad se agregan al final sin renombrar ni reutilizar nada. La §16 define el rediseño v2 que extiende DF/CR/CA/PT con las capas A–E; las §2–§8 siguen siendo la referencia del camino heredado y de los motores que v2 reutiliza. Si una fórmula necesita un valor que no es parámetro host, se resuelve con una constante de diseño documentada o se propone como parámetro futuro en §14.3, fuera del conteo de 144.

| # | Invariante |
| --- | --- |
| I1 | 100 % DSP; cero samples, cero audio input, cero slicing/granular externo. |
| I2 | Una salida estéreo, 0 entradas. |
| I3 | `process` no asigna, no toma locks, no hace I/O, no usa `Vec`/`String`. |
| I4 | Frecuencias, tiempos y coeficientes se derivan de `sample_rate`. |
| I5 | Salida finita; denormals flush; NaN/Inf contenido por etapa. |
| I6 | Misma semilla + mismos eventos ⇒ mismo render (bit-exact salvo FMA). |
| I7 | Parámetros del host por bloque y suavizados; modulación interna a control-rate interpolada. |
| I8 | Ningún motor lee `nice-plug`: recibe `*Params` y `ModFrame`. |
| I9 | Bypass heredado: con `id_fracture=0`, `id_density=0.5` y los demás `id_*` en 0, el render debe ser el de v0.2.1. |
| I10 | Irregularidad determinista: todo jitter, reset y evento usa semilla de voz/stream; nunca tiempo de pared, orden de UI ni block size. |
| I11 | Separación A–E: máximo dos capas dominantes por banda; el sub es mono y el impacto es mono. |
| I12 | RT safety v2: scheduler, granos, freeze y relojes usan arrays preasignados; cero allocaciones y cero locks en audio. |

| Magnitud | Unidad interna | Conversión |
| --- | --- | --- |
| Pitch | semitonos | `f = f_ref * 2^((st-69)/12)` |
| Detune | cents | `f *= 2^(ct/1200)` |
| Filtro | Hz | `g = tan(pi*f/fs_i)` |
| Tiempo | segundos | `ms/1000` |
| Amplitud | lineal | dB solo en UI/presets |
| Fase | ciclos `[0,1)` | acumulador `f64` |
| Pan | `[-1,+1]` | equal-power |

---

## 1. Convenciones DSP

### 1.1 Rates, bloque y constantes

| Constante | Valor | Uso |
| --- | --- | --- |
| `MAX_VOICES` | 16 | voces físicas |
| `MAX_RESONATOR_MODES` | 16 | modos por voz |
| `MAX_AIR_VOICES` | 4 | air voices por voz |
| `MAX_BLOCK_FRAMES` | 2048 | frames base por bloque |
| `MAX_EVENTS` | 2048 | eventos MIDI por bloque |
| `MAX_CLOCKS` | 5 | C0–C4 del scheduler v2 |
| `MAX_SCHED_EVENTS` | 256 | cola fija global de eventos temporales |
| `MAX_VOICE_EVENTS` | 64 | eventos activos por voz |
| `MAX_GRAINS` | 8 | granos simultáneos por voz |
| `MAX_PARTIALS` | 24 | parciales additivos por voz (Normal; High 32) |
| `MAX_FREEZE_BANDS` | 16 | bandas del freeze espectral de baja latencia |
| `FREEZE_BUFFER_SEC` | 2.0 | buffer circular de grano/freeze por voz |
| `CONTROL_BLOCK` | 16 | frames base entre `ModFrame` |
| `MAX_OVERSAMPLE` | 4 | 1×, 2×, 4× |
| `DENORMAL_EPS` | `1e-20` | flush |
| `VOICE_SUM_GAIN` | `0.25` | suma de 16 voces |
| `SAFETY_CLAMP` | `±1.0` | clamp final post-master |

| Dominio | Rate | Contenido |
| --- | --- | --- |
| Base | `fs` (44.1/48/96/192 kHz) | transporte, TC, D freeze/granos, E, chain, limiter |
| Oversampleado | `fs_i = fs*OS` | texture_core, A, B, C, envelopes, SVF, FM/PM, PolyBLEP |
| Control | `fs/16` | relojes C0–C4, macros, evolución, MPE suavizado, jitter |
| Eventos | sample base exacto | note-on/off, bend, pressure, sustain, scheduler A–E |

La ruta v2 renderiza texture_core/A/B/C a `fs_i`; D, E, TC y chain a `fs`. El scheduler corre a control-rate pero sus eventos caen en el sample base exacto; ninguna decisión depende de `CONTROL_BLOCK`.

`OS ∈ {1,2,4}`. El bus de voces se renderiza a `fs_i`; el decimador vuelve a `fs` antes de `TemporalCollapse` y `Chain`. Los envelopes corren a `fs_i` para que el ataque no dependa del oversampling.

### 1.2 Eventos y sub-bloques

1. `lib.rs` convierte `NoteEvent` a `[SynthEvent; 2048]` con `timing` en samples base y orden estable.
2. `Engine::process_block` ordena por `timing` (inserción sobre array fijo, sin alloc), clampea a `[0,frames)` y parte el bloque en cada `timing`. El evento se aplica antes del span que empieza en ese sample.
3. Cada span se parte en chunks de 16 frames base. Por chunk se calcula `ModFrame` y se interpola linealmente entre el frame anterior y el actual.
4. El step sequencer puede pedir un corte interno: `min(16, samples_to_step_boundary)`.

Bloques >2048 se subdividen. Un bloque de 1 frame es válido. Eventos con el mismo `timing` conservan orden de llegada.

### 1.3 Oversampling selectivo

| `oversample` | Factor | Decimador | Latencia |
| --- | --- | --- | --- |
| 0 | 1× | ninguno | 0 samples |
| 1 | 2× | FIR Kaiser 201 taps | 50 samples |
| 2 | 4× | FIR Kaiser 401 taps | 50 samples |

El decimador se aplica una vez al bus estéreo, no por voz. Diseño: cutoff `0.475*fs` base, Kaiser `beta=7.86`, stopband ≈80 dB, group delay 50 samples base a 2× y 4×. Estado FIR y buffer de 401 muestras por canal, preasignados.

Cambio de `oversample` en runtime: boundary de bloque, crossfade 10 ms, reset de decimador/líneas de delay/coeficientes, nueva latencia reportada al siguiente bloque. `quality` no cambia `oversample`.

**Oversampling selectivo v2.** No todo el grafo se oversamplea: texture_core, A, B y C corren a `fs_i` porque contienen FM/PM, wavefold, additivos y resonadores; D (freeze/grano), E (impacto/silencio), TC, chain y limiter corren a `fs` para no duplicar buffers ni latencia. La frontera es el decimador único del bus de voces. Un evento de A/B/C se calcula a `fs_i` y se convierte a `fs` con el mismo FIR Kaiser de §1.3; un evento de E se calcula a `fs` y duckea el bus ya decimado. Esta separación evita pagar 4× por reverb y freeze, y mantiene el alias de FM/PM bajo control.

### 1.4 Primitivas

**PolyBLEP.** Para fase `t∈[0,1)`, `dt=f/fs_i`:

```text
blep(t,dt) = if t < dt:        x=t/dt;       x+x-x*x-1
             if t > 1-dt:      x=(t-1)/dt;   x*x+x+x+1
             else:             0
saw(t)      = 2t-1 - blep(t,dt)
square(t)   = (t<0.5?+1:-1) + blep(t,dt) - blep(frac(t+0.5),dt)
pulse(t,pw) = (t<pw?+1:-1) + blep(t,dt) - blep(frac(t+1-pw),dt) - (2pw-1)
sine(t)     = sin(2*pi*t)
```

Triángulo por integración de la cuadrada band-limited: `tri += 4*dt*square_bl; tri *= (1 - 2*pi*5/fs_i); tri *= 0.5`. El leak de 5 Hz elimina DC y es constante de diseño.

**SVF TPT.** Coeficientes en `f64`, estado `f32`:

```text
g=tan(pi*f/fs_i); k=1/Q; a1=1/(1+g*(g+k)); a2=g*a1; a3=g*a2
v3=x-ic2; v1=a1*ic1+a2*v3; v2=ic2+a2*ic1+a3*v3
ic1=2*v1-ic1; ic2=2*v2-ic2
lp=v2; bp=v1; hp=x-k*v1-v2; bp_norm=k*v1
```

`f` clamp `[10,0.45*fs_i]`; `Q` clamp `[0.5,Q_MAX]`.

**One-pole.** `a=1-exp(-1/(tau*fs)); y+=a*(x-y)`. Pitch y cutoff se suavizan en log2/semitonos. `tau=0` se reemplaza por 1 sample. Los smoothers se inicializan con el valor actual en `prepare`/`reset`.

**RNG.** `x^=x<<13; x^=x>>17; x^=x<<5`; `u01=x*2.3283064365386963e-10`; `bipolar=2*u01-1`. Semilla por voz:

```text
voice_seed = rng_seed ^ (note<<8) ^ (channel<<16) ^ seq
stream_seed(base,id) = splitmix32(base ^ (id*0x9E3779B9))
```

Streams: 0 DF phase, 1 DF drift, 2 DF noise, 3 CR, 4 CA, 5 PT, 6 TM chaos, 7 TM random. Sin tiempo del sistema ni direcciones de memoria.

**Ruido.** Blanco `bipolar(rng)`. Rosa (Paul Kellet, 7 polos), normalizada a ~0.11 RMS:

```text
b0=0.99886*b0+w*0.0555179; b1=0.99332*b1+w*0.0750759
b2=0.96900*b2+w*0.1538520; b3=0.86650*b3+w*0.3104856
b4=0.55000*b4+w*0.5329522; b5=-0.7616*b5-w*0.0168980
pink=(b0+b1+b2+b3+b4+b5+b6+w*0.5362)*0.11; b6=w*0.115926
```

**Denormals/DC.** `flush(x)=|x|<1e-20?0:x` al final de cada estado recursivo. DC blocker: `y=x-x1+R*y1`, `R=1-2*pi*fc/fs`; `fc=5 Hz` tras el bus de voces, `10 Hz` dentro de TC y reverb.

**ADAA.** `F(x)=|x|+ln1p(exp(-2|x|))-ln2`; `y=(F(x)-F(x1))/(x-x1)`, con fallback `tanh(0.5(x+x1))` si `|x-x1|<1e-6`. `x1` por etapa.

**Ganancia.** Motores a ~±1; suma de voces `0.25`; `master_gain=10^(dB/20)`; clamp final `±1` (seguridad, no limiter). 16 voces coherentes pueden llegar a +12 dB; limiter y master lo gestionan. No se normaliza por número de voces para que el nivel sea predecible.

---

## 2. Digital Fracture (DF)

### 2.1 Topología y estado

DF es la fuente principal y la excitación de CR. Por voz: oscilador principal (`phase_main`), copia fracturada (`phase_fracture`), sub (`phase_sub`), ruido, wavefolder, drive ADAA, filtro de tono interno y DC blocker. El bloque es mono; el estéreo se decide en `Voice` y CR/CA. Estado: tres fases `f64`, dos drift LFOs, RNG, ruido blanco/rosa, estados de triángulo/ADAA/tone/DC, `note`, `velocity`, `active`.

### 2.2 Pitch

```text
note_st = note + tuning + bend_st + glide_st
f0 = tuning_ref_hz * 2^((note_st-69)/12)
f_main = f0 * 2^((df_pitch+df_fine/100)/12) * 2^((drift_main-df_detune/2)/1200)
f_frac = f0 * 2^((df_pitch+df_fine/100)/12) * 2^((drift_frac+df_detune/2)/1200)
```

`df_pitch` en semitonos, `df_fine` en cents, `df_detune` reparte ±`detune/2` cents. `drift_main/frac` son random walks lentos (0.05–0.2 Hz) de profundidad `15*osc_drift` cents, independientes. `f` clamp `[0.01,0.45*fs_i]`.

### 2.3 Formas

| `df_wave` | Forma | Implementación |
| --- | --- | --- |
| 0 | Saw | PolyBLEP |
| 1 | Square | PolyBLEP, duty 0.5 |
| 2 | Pulse | PolyBLEP, duty `df_pulse_width` |
| 3 | Triangle | integración de square band-limited |
| 4 | Sine | `sin(2*pi*t)` |
| 5 | Fractured | saw con phase warp y discontinuidad |

`df_pulse_width` solo afecta Pulse; Square usa 0.5 fijo. La compensación DC de Pulse es obligatoria.

### 2.4 Fracture, phase distortion y PM

Con `a=df_fracture_eff` (el valor efectivo de §10.1, que ya incluye macro, timbre y bias de keytrack):

```text
warp = 1 + 0.75*a
pm   = 0.08*a*sin(2*pi*ph_main)
ph_f = frac(ph_main*warp + df_phase + phase_offset + pm)
```

`phase_offset = phase_random*rand01()` al note-on. `pm` es self-PM acotado; no hay operador FM externo en v1.

```text
d = 0.5 + 0.25*sin(2*pi*seed_phase)      // fijo por nota
w = 0.01 + 0.04*a
fr = wave(ph_f) * tanh(frac(ph_f-d)/w)
df_sig = (1-a)*wave(ph_main) + a*fr
```

En `df_wave=5`, la base también es saw y `a=max(a,0.2)`. **FM/PM heredado:** la fase warp y el self-PM cubren la fase discontinua del camino v0.2.1. No hay un parámetro host de FM de dos operadores en los 133 heredados; el par FM/PM de v2 es interno (§16.3), con ratio e índice derivados de `id_metallic`, `id_tearing` y `id_shatter`, y no agrega IDs al contrato.

### 2.5 Fold, drive y tono

```text
g = 1+4*df_fold
df_sig = (1-df_fold)*df_sig + df_fold*sin(0.5*pi*g*df_sig)   // identidad en fold=0
pre = 10^(18*df_drive/20)
df_sig = adaa_tanh(df_sig*pre, prev) / sqrt(pre)
fc_tone = clamp(18000*2^mods.cutoff_octaves, 500, 0.45*fs_i)
df_sig = onepole_lp(df_sig, fc_tone); df_sig = dc_block(df_sig,5)
```

El drive vive en el path oversampleado. `cutoff_octaves` da a TM un destino audible en DF; el filtro de 18 kHz es constante de diseño, no parámetro. No hay cutoff de DF en §7.

### 2.6 Sub y ruido

Sub: cuadrada band-limited a `f0/2^df_sub_octave`, ganancia `0.5*df_sub_level`. Ruido blanco/rosa según `df_noise_color`, ganancia `0.5*df_noise_level`, sumado antes del drive para que este lo coloree.

### 2.7 Retrigger, reset y anti-aliasing

En note-on: `phase_main=phase_random*rand01()`; `phase_fracture=frac(phase_main+df_phase+phase_random*rand01())`; `phase_sub=0`; estados de triángulo/ADAA/DC a 0; drift con fase derivada de `voice_seed` (no 0, para que dos notas no sean idénticas). En stealing, reset en el primer cruce por cero dentro de 1 ms; si no, fase 0 al final del fade.

Anti-aliasing: PolyBLEP en bordes duros, triángulo integrado, fold/fracture dentro de 2×/4×, drive ADAA. El ruido no necesita band-limiting, pero el drive posterior sí.

### 2.8 Pseudocódigo de una voz

```text
fn df_sample(state,p,mods) -> (out, excitation):
  note_st = state.note + state.tuning + state.bend + state.glide
  f0 = REF*pow2((note_st-69)/12)
  fm = f0*pow2((p.pitch+p.fine/100)/12)*pow2((drift_main-p.detune/2)/1200)
  ff = f0*pow2((p.pitch+p.fine/100)/12)*pow2((drift_frac+p.detune/2)/1200)
  ph_main=frac(ph_main+fm/fs_i); ph_frac=frac(ph_frac+ff/fs_i)
  ph_sub=frac(ph_sub+(f0/pow2(p.sub_octave))/fs_i)

  base=wave(p.wave,ph_main,p.width,tri)
  a=(p.wave==5)?max(p.fracture,0.2):p.fracture
  phf=frac(ph_frac*(1+0.75*a)+p.phase+state.phase_off+0.08*a*sin(2*pi*ph_frac))
  fr=wave(p.wave,phf,p.width,tri)*tanh(frac(phf-state.fracture_pos)/(0.01+0.04*a))
  sig=(1-a)*base+a*fr

  sig=(1-p.fold)*sig+p.fold*sin(0.5*pi*(1+4*p.fold)*sig)
  sig+=0.5*p.sub_level*square_bl(ph_sub,f0/pow2(p.sub_octave)/fs_i)
  sig+=0.5*p.noise_level*(p.noise_color==0?white():pink())
  sig=adaa_tanh(sig*pow10(18*p.drive/20),state.adaa)/sqrt(pow10(18*p.drive/20))
  sig=onepole_lp(sig,clamp(18000*pow2(mods.cutoff_octaves),500,0.45*fs_i))
  sig=dc_block(flush(sig),5)
  return (sig*p.level, sig)        // excitation pre-level para CR
```

### 2.9 Rol v2 — texture_core y capa A

DF no se borra: se convierte en el **source heredado** de `texture_core` (§16.3). En la ruta v2, `df_on`, `df_level`, `df_wave`, `df_pulse_width`, `df_detune`, `df_phase`, `df_sub_*`, `df_noise_*` y `df_drive` siguen alimentando el oscilador, el sub, el ruido y la excitación, pero la discontinuidad temporal ya no depende de `df_fracture` como warp estático: la producen los eventos de A (§16.4) con phase resets, bursts y gaps. `df_fracture`, `df_fold` y `df_drive` pasan a ser **color y excitación** de A/B, no el scheduler. Con `id_fracture=0` y defaults de identidad, DF se comporta exactamente como §2.

---

## 3. Cinematic Resonance (CR)

### 3.1 Topología

Banco de hasta 16 resonadores modales paralelos por voz. Cada modo: `f_m`, `Q_m` derivado de `T60_m`, ganancia `g_m`, SVF TPT bandpass por canal (`svf_l`, `svf_r`), pan estático y estado de excitación. CR es un cuerpo paralelo, no un filtro obligatorio: puede sonar solo con `df_level` bajo y `cr_excitation` alto.

### 3.2 Ratios, inharmonicidad, stretch y keytrack

| Material | Ratios (16 modos) |
| --- | --- |
| String | `1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16` |
| Glass | `1.000,2.760,5.400,8.930,13.340,18.640,24.820,31.880,39.820,48.640,58.340,68.920,80.380,92.720,105.940,120.040` |
| Metal | `1.000,2.320,4.250,6.630,9.380,12.500,15.990,19.850,24.080,28.680,33.650,38.990,44.700,50.780,57.230,64.050` |
| Wood | `1.000,3.900,9.200,15.100,22.300,30.800,40.600,51.700,64.100,77.800,92.800,109.100,126.700,145.600,165.800,187.300` |
| Stone | `1.000,1.700,3.100,5.200,7.800,10.900,14.500,18.600,23.200,28.300,33.900,40.000,46.600,53.700,61.300,69.400` |

```text
ratio_eff[m] = (1-cr_inharmonic)*(m+1) + cr_inharmonic*material_ratio[m]
f_m = f0 * (1 + (ratio_eff[m]-1)*cr_stretch)
kt_bias = key_track - 0.5
kt_cr = clamp(cr_key_track + kt_bias, 0, 1)
tracked_st = 60 + (note+tuning+bend-60)*kt_cr + cr_pitch
f0 = tuning_ref_hz * 2^((tracked_st-69)/12)
```

`cr_stretch` estira la serie preservando el fundamental; la lectura literal (multiplicar todo) duplicaría `cr_pitch` (supuesto §14.4). `f_m` clamp `[20,0.45*fs_i]`; un modo sobre Nyquist se apaga (`g_m=0`), no se refleja.

### 3.3 Decay, damping y Q

```text
T60[m] = cr_decay_s * exp(-4*cr_damping*m/(M-1))
Q[m] = clamp(pi*f_m*T60[m]/ln(1000), 0.5, Q_MAX)
Q_MAX = 8000
```

El modo 0 decae `cr_decay_s`; los agudos decaen más rápido con damping. §9.7 sugiere Q=80 "por ejemplo", pero 3 s a 262 Hz ya requiere Q≈357. El banco modal usa Q alto para que `cr_decay_s` sea real; 8000 es estable en TPT con coeficientes `f64` y cubre 20 s hasta ~1 kHz. Los filtros de bow/tone usan Q≤2.

Coeficientes recalculados al cambiar decay/damping/pitch/stretch/inharmonic/material/keytrack/tuning o pitch de voz; suavizado 20 ms en log2.

### 3.4 Ganancia por modo y brightness

```text
g_raw[m] = ratio_eff[m]^(-(1.5-cr_brightness))
g[m] = g_raw[m]/sum(g_raw)
```

Brightness 0→pendiente 1.5 (oscuro); 0.5→1.0; 1.0→0.5 (brillante). La normalización mantiene el nivel del banco.

### 3.5 Excitación

```text
x_exc = df_excitation*cr_excitation + pt_resonator_send + bow_noise
bow_noise = 0.5*cr_bow*bp_noise(f0,Q=2)*(0.7+0.3*sin(2*pi*4*t))
fb = 0.40*cr_res_eff                  // 0..0.40, incluye macro/AT/TM
x_in = x_exc + fb*cr_out_prev
```

`df_excitation` es DF antes de `df_level`: CR suena aunque DF esté silenciado en el mix. `pt_resonator_send` aporta el impulso/ruido del ataque (click, strike, shatter) y ya incluye `pt_level` y el send. `bow_noise` es ruido filtrado continuo, no sample: cubre la excitación de arco. `cr_resonance` realimenta una fracción; con ganancias normalizadas a suma 1, `fb≤0.4` es estable.

### 3.6 Estéreo y spread

```text
s[m] = (m%2==0)?-1:+1
pan[m] = clamp(cr_spread*s[m],-1,1)
L_gain=cos((pan+1)*pi/4); R_gain=sin((pan+1)*pi/4)
```

Pares a la izquierda, nones a la derecha; `spread=0` centra todo. La suma M no cambia con spread (equal-power).

### 3.7 Estabilidad, note-off y reset

`Q≤8000`, `fb≤0.40`, `g` normalizado. Salida clampeada a `±8`; si se alcanza >10 ms, `fb` baja 10 % y se marca `stability_events`. En note-off no se cambia el banco: la cola sigue con T60. La voz se libera cuando amp envelope y energía del banco están bajo `-90 dBFS` (`3.16e-5`). Reset/robo limpia `ic1/ic2` y resiembra CR. `!is_finite` ⇒ limpiar banco, salida 0, `nan_events++`.

### 3.8 Pseudocódigo

```text
fn cr_render(state,p,mods,df_exc,pt_send,frames):
  update_coeffs_if_dirty(state,p,mods)
  for n in 0..frames:
    bow=0.5*p.bow*bp_noise(state.bow_noise,state.f0,Q=2)*(0.7+0.3*sin(2*pi*4*n/fs_i))
    x=df_exc[n]*p.excitation+pt_send[n]+bow+state.fb*state.prev_out
    l=0; r=0
    for m in 0..state.mode_count:
      bl=svf_bp(state.svf_l[m],x,state.f[m],state.Q[m])
      br=svf_bp(state.svf_r[m],x,state.f[m],state.Q[m])
      l+=state.g[m]*bl*state.pan_l[m]; r+=state.g[m]*br*state.pan_r[m]
    l=clamp(l,-8,8); r=clamp(r,-8,8)
    state.prev_out=0.5*(l+r)
    out_l[n]=dc_block(l*p.level,5); out_r[n]=dc_block(r*p.level,5)
```

`svf_bp` devuelve `bp_norm=k*v1`. Cada modo tiene estado L/R independiente.

### 3.9 Rol v2 — capa B (Metallic Tearing)

CR sigue siendo el **banco modal de B**: aporta cuerpo, material, T60 y Q. En v2 se le agregan tres cosas que no cambian sus IDs: (1) modulación dinámica de `f_m` y `Q_m` por una señal de tearing irregular de 8–60 Hz; (2) excitación por evento de A/B en vez de solo note-on; (3) freeze de magnitud y grano en D a partir de la cola de B. `cr_material`, `cr_inharmonic`, `cr_stretch`, `cr_decay_s`, `cr_damping`, `cr_brightness`, `cr_resonance`, `cr_spread` y `cr_key_track` se mapean a B/D según §16.11. La estabilidad sigue limitada por `Q≤8000`, `fb≤0.40` y ganancias normalizadas.

---

## 4. Cosmic Atmosphere (CA)

### 4.1 Topología y pitch

Capa paralela de aire/coro: hasta 4 air voices, 3 formantes, ruido blanco/rosa. No pasa por CR ni se excita por DF; se dispara con la nota y evoluciona con LFOs lentos.

```text
offset[i] = (N==1)?0:(2*i/(N-1)-1)
f_i = f0*2^((ca_pitch+ca_detune*offset[i]/100+drift_i)/12)
air_i = sin(2*pi*ph_i)+0.15*sin(4*pi*ph_i)
```

`drift_i` es random walk 0.03–0.2 Hz con profundidad `(5+20*ca_evolution)` cents, stream propio por air voice. `ca_octave_mix` añade una copia a +1 octava con ganancia `0.5*mix`. Las fases iniciales se dispersan con `ca_phase`.

**Drones y subharmónicos.** Cada air voice es un drone. La suma pasa por un shaper suave `tanh(1.2*x)` que genera intermodulación y diferencias de frecuencia. Además, un acumulador de fase propio a `f0/2` produce una copia subharmónica con ganancia `0.15*ca_level*(0.3+0.7*ca_choir)`, que refuerza el drone; no es un parámetro nuevo, no es un sample y solo es audible con `ca_choir`/`ca_level` altos.

### 4.2 Formantes

| Vocal | F1 | F2 | F3 |
| --- | --- | --- | --- |
| A | 800 | 1150 | 2900 |
| E | 400 | 1600 | 2700 |
| I | 350 | 1700 | 2700 |
| O | 450 | 800 | 2830 |
| U | 325 | 700 | 2530 |

`ca_formant` recorre la tabla con interpolación lineal: 0=A, 0.25=E, 0.5=I, 0.75=O, 1=U. `Q=8` para F1/F2, `Q=12` para F3. `mods.cutoff_octaves` desplaza los centros `2^oct` con clamp `[80,0.45*fs_i]`.

```text
formant=(0.60*bp1+0.30*bp2+0.15*bp3)/1.05
voice_i=(1-ca_choir)*air_i + ca_choir*formant
```

### 4.3 Air, noise y evolución

- `ca_air`: ruido blanco high-pass 4 kHz + low-pass `0.45*fs_i`, ganancia `0.3*air`.
- `ca_noise`: blanco/rosa de banda completa, ganancia `0.25*noise`.
- `ca_evolution`: random walk a 20 Hz, interpolado. Afecta pitch ±`(5+20*ev)` cents, amplitud ±`10%*ev`, formantes ±`0.1*ev`, pan ±`0.05*ev`. No es ruido audio-rate.

### 4.4 Estéreo y pseudocódigo

```text
pan_i=clamp(ca_spread*offset[i]*0.9,-1,1)
L_i=cos((pan_i+1)*pi/4); R_i=sin((pan_i+1)*pi/4)
```

```text
fn ca_render(state,p,mods,frames):
  N=clamp(p.voices,1,4)
  for n in 0..frames:
    l=0; r=0
    for i in 0..N:
      ph[i]=frac(ph[i]+f[i]/fs_i)
      osc=sin(2*pi*ph[i])+0.15*sin(4*pi*ph[i])
      if p.octave_mix>0: osc+=0.5*p.octave_mix*sin(4*pi*ph[i])
      form=0.60*bp1(osc)+0.30*bp2(osc)+0.15*bp3(osc)
      v=(1-p.choir)*osc+p.choir*form
      v*=1+0.10*p.evolution*slow_random(i)
      l+=v*pan_l[i]; r+=v*pan_r[i]
    l/=sqrt(N); r/=sqrt(N)
    state.sub_phase=frac(state.sub_phase+(f0/2)/fs_i)
    sub=0.15*(0.3+0.7*p.choir)*sin(2*pi*state.sub_phase)
    l+=sub; r+=sub
    l+=0.3*p.air*hp_noise(air_hp_l); r+=0.3*p.air*hp_noise(air_hp_r)
    l+=0.25*p.noise*white_or_pink(noise_l); r+=0.25*p.noise*white_or_pink(noise_r)
    out_l[n]=l*p.level; out_r[n]=r*p.level
```

### 4.5 Rol v2 — capa D (Spectral Disintegration)

CA es el **material de D**: el drone, los formantes y el aire se convierten en polvo, freeze y grano. v2 conserva `ca_*` y agrega un buffer circular de 2 s por voz, lectura granular con overlap 2–8, freeze de magnitud por banco de 16 bandas (Normal) o STFT 1024 (High), y phase randomization de 20–60 ms. CA ya no llena el espectro: D se duckea con E y se limita a 250 Hz–16 kHz. Con `id_fracture=0`, CA sigue como §4.

---

## 5. Procedural Transient (PT)

### 5.1 Disparo, envelope y caracteres

PT solo existe en el ataque. `trigger()` en note-on (y retrigger legato si `mono_retrigger`). `T60=pt_decay_ms/1000`; `decay_coef=exp(-6.9078/(T60*fs_i))`; `env*=decay_coef`. El ataque se deriva del carácter, no es parámetro.

| Carácter | Ataque | Decay base | Gesto |
| --- | --- | --- | --- |
| Click | 0.5 ms | 8–25 ms | impulso + HP 2 kHz |
| Strike | 2 ms | 60–400 ms | ruido BP + thump grave |
| Bow | 30–120 ms | 0.3–2 s | ruido friccionado + AM 5 Hz |
| Breath | 20–60 ms | 0.2–1.2 s | rosa + formante Q=6 |
| Shatter | 1 ms/grano | 40–300 ms | 5–11 granos dispersos |

**Click:** impulso de 1–3 samples con signo alternado, HP 2 kHz. **Strike:** ruido por BP en `f0*r`, `r∈[1,4]` por RNG, más seno a `0.5*f0`. **Bow:** ruido BP ancho en `f0`, ataque lento, AM 5 Hz; alimenta CR. **Breath:** rosa por formante F1/F2. **Shatter:** `K=5+floor(6*pt_random)` granos de 2–15 ms, inicios exponenciales en `[0,0.15 s]`, BP aleatorio `[0.5,6]*f0`, amplitud decreciente. Sin samples ni audio externo.

### 5.2 Tono, velocity, random y envíos

```text
fc_pt = 200*(12000/200)^pt_tone
fc_pt *= 2^(2*pt_velocity*(velocity-0.5))
fc_pt = clamp(fc_pt,80,0.45*fs_i)
amp = (1-pt_velocity)+pt_velocity*velocity^1.5
```

**Barridos y FM.** Strike y Shatter barren el bandpass de `1.5*f0` a `0.6*f0` en 30–120 ms con curva exponencial. El "thump" de Strike usa self-FM (`sin(2*pi*f0*t + 0.5*sin(2*pi*0.5*f0*t))`) para dar cuerpo metálico; no hay operador FM externo. Click y Breath no usan FM.

`pt_random` varía por note-on, determinista: fase de ruido, `fc` ±1 octava, decay ±50 %, tiempos de grano, posición del primer modo de CR. Salidas:

```text
direct_l/r = 0.9*sig*pt_level*pt_direct_send, spread ±0.15
resonator_send = 0.9*sig*pt_level*pt_resonator_send
```

`pt_level` se aplica una vez; los sends son ganancias independientes.

### 5.3 Pseudocódigo

```text
fn pt_trigger(state,ctx,p):
  state.active=true; state.t=0; state.env=0; state.character=p.character
  state.decay=p.decay_ms/1000*(1+0.5*p.random*rand_bipolar())
  state.fc=tone_to_hz(p.tone)*2^(2*p.velocity*(ctx.velocity-0.5))*2^(p.random*rand_bipolar())
  state.grain_count=5+floor(6*p.random)
  state.grain_times=deterministic_exponential(state.grain_count)
  state.noise.reset(stream_seed(ctx.seed,5))

fn pt_render(state,p,frames):
  for n in 0..frames:
    if !state.active: return silent
    state.t+=1/fs_i
    attack=character_attack(state.character,p)
    state.env=(state.t<attack)?state.t/attack:state.env*exp(-6.9078/(state.decay*fs_i))
    sig=character_signal(state,p,n)      // click/strike/bow/breath/shatter
    sig=svf_bp(sig,state.fc,Q=1.2)*state.env
    sig=flush(sig)
```

El RNG se consume en `trigger()` y en eventos de grano, no por sample, para que el render no dependa del block size.

### 5.4 Rol v2 — semilla de A y click de E

PT sigue siendo el ataque procedural de note-on, pero en v2 se parte en dos destinos: (1) **semilla de A**, que entrega el primer burst, la fase de ruido y el carácter del evento inicial; (2) **click de E**, que aporta el transitorio de 1–3 ms del impacto. A extiende PT durante todo el sostenido con el burst generator de §16.4; PT no se convierte en loop ni en sampler. `pt_character`, `pt_decay_ms`, `pt_tone`, `pt_velocity`, `pt_random`, `pt_resonator_send` y `pt_direct_send` conservan su fórmula y se mapean a A/B/E.

---

## 6. Temporal Modulation (TM)

### 6.1 Reloj y sync

TM es control-rate, pero el scheduler de pasos es sample-accurate. Fase en ciclos `[0,1)` y contador de samples hasta el próximo boundary. Divisiones:

| `tm_division` | Beats/ciclo | Etiqueta |
| --- | --- | --- |
| 0 | 4.0 | 1/1 |
| 1 | 2.0 | 1/2 |
| 2 | 1.0 | 1/4 |
| 3 | 0.5 | 1/8 |
| 4 | 0.25 | 1/16 |
| 5 | 2/3 | 1/4T |
| 6 | 1/3 | 1/8T |
| 7 | 1/6 | 1/16T |
| 8 | 0.125 | 1/32 |

```text
cycle_beats = DIV[tm_division]
sync: phase=frac(pos_beats/cycle_beats+tm_phase)
      samples_per_cycle=cycle_beats*60/tempo*fs
free: rate=(tm_sync&&tempo_valid)?(tempo/60)/cycle_beats:tm_rate_hz
      phase=frac(phase+rate*frames/fs); samples_per_cycle=fs/rate
```

Tempo inválido/0/NaN ⇒ 120 BPM. Salto de `pos_beats` >1 ciclo ⇒ re-sync con crossfade 5 ms.

### 6.2 Formas y step sequencer

| Shape | Forma |
| --- | --- |
| 0 | `sin(2*pi*phase)` |
| 1 | `1-4*|frac(phase+0.25)-0.5|` |
| 2 | `2*phase-1` |
| 3 | `1-2*phase` |
| 4 | `phase<0.5?+1:-1` |
| 5 | random S&H suavizado |

Las formas duras se suavizan con one-pole 2 ms: la discontinuidad de fase de square/saw no debe producir click. **Patrones:** el patrón es el array determinista de 16 valores; no hay editor de patrones de usuario en v1. **Irregularidad:** `tm_chaos`, shape Random y el offset por voz; no se usa `rand` ni tiempo del sistema. `N=tm_step_count`; `tm_seed=stream_seed(rng_seed,6)`; `step_pos=phase*N`; `step_index=min(floor(step_pos),N-1)`; `step_frac=step_pos-step_index`. Valor: `h=hash32(tm_seed^(index*0x9E3779B9)); v=2*(h*2^-32)-1`. Interpolación: `smooth_frac=max(tm_step_smooth,0.002)`; `w=smoothstep(clamp(step_frac/smooth_frac,0,1))`; `value=lerp(v[i],v[next],w)`. `smooth=0` ⇒ hold con de-click 0.2 %.

Scheduler:

```text
pos=phase*step_count; next=floor(pos)+1
delta=next/step_count-phase
samples_to_boundary=ceil(delta*samples_per_cycle)
```

`Engine` corta en `min(16,samples_to_boundary)`: el paso cae en el sample exacto, no en el boundary de control.

### 6.3 Chaos, per-voice y ModFrame

Chaos es random walk lento, no ruido audio-rate:

```text
target=bipolar(chaos_rng); a=1-exp(-1/(0.8*fs_control))
walk+=a*(target-walk); walk=clamp(walk,-1,1)
```

Se actualiza a 200 Hz y se interpola. Shape 5 usa otro stream y un one-pole de 5 ms. Si `tm_per_voice`, `phase_v=frac(phase+u01(stream_seed(voice_seed,7)))`; si no, fase global. `global_frame` no aplica offset (para TC).

```text
pitch_semitones = 2*tm_pitch_depth*l1 + 0.5*tm2_depth*l2 + 0.25*tm_chaos*ch
cutoff_octaves  = 4*tm_cutoff_depth*l1 + 0.5*tm2_depth*l2 + 0.25*tm_chaos*ch
resonance       = tm_resonance_depth*l1
pan             = tm_pan_depth*l1
collapse        = tm_collapse_depth*l1
```

El step suma `0.5*tm_cutoff_depth` a cutoff y `0.25*tm_pan_depth` a pan; no suma a pitch por defecto (evita desafinar). **Gating:** TM no inserta audio; las formas square/saw producen gating de modulación, y el gating de amplitud real ocurre en el pulse de TC. `ModFrame` se calcula por chunk y se interpola linealmente.

### 6.4 Pseudocódigo

```text
fn tm_update(state,transport,p,frames):
  if p.sync and transport.position_valid and transport.playing:
    cycle=DIV[p.division]; target=frac(transport.pos_beats/cycle+p.phase)
    if jump>1 cycle: crossfade=5ms
    state.phase=target; state.spc=cycle*60/tempo*fs
  else:
    rate=p.sync?(tempo/60)/DIV[p.division]:p.rate_hz
    state.phase=frac(state.phase+rate*frames/fs); state.spc=fs/rate
  state.phase2=frac(state.phase2+p.tm2_rate_hz*frames/fs)
  state.lfo1=shape(p.shape,state.phase); state.lfo2=shape(p.tm2_shape,state.phase2)
  state.step=step_value(state); state.chaos=chaos_update(state)
  return ModClock{lfo1,lfo2,step,chaos,phase}
```

`phase2` es un acumulador propio; `tm2_rate_hz` es deriva lenta, no ritmo.

### 6.5 Rol v2 — relojes C0–C4 y scheduler

TM sigue existiendo como modulación heredada y como offset de performance. En v2, cuando la identidad está activa, el movimiento temporal lo gobierna el **scheduler multi-reloj C0–C4** de §16.9: C0 conserva la referencia de tempo, C1–C4 producen jitter, fractura, succión y deriva independientes. `tm_*` no se elimina: se usa como modulación adicional y como compatibilidad; `tm_chaos` alimenta la inestabilidad, `tm_pitch_depth`/`tm_cutoff_depth` colorean A/B, y `tm_per_voice` decide si el offset de fase es por voz. El gate rítmico regular de `tm_shape` no reemplaza al scheduler.

---

## 7. Temporal Collapse (TC)

### 7.1 Topología y estado

TC es global, estéreo, post-decimador, pre-chain. Cadena: `in → input gain (freeze) → 4 allpass → 2 delays/canal → feedback+damping → blur → pulse → routing`. Corre a `fs` base, latencia 0. Estado: allpass, 2 delays/canal de 500 ms máx, filtros de damping, fase de pulse, freeze, smoothers, DC blockers y máquina musical. No recibe audio externo.

### 7.2 `tc_amount` y máquina de estados

```text
amount_eff = clamp(tc_amount + mods.collapse + at_collapse*pressure + mw_collapse*modwheel,0,1)
```

`tc_amount` es intensidad de colapso, no un mix: escala diffusion, feedback, drift, blur y tiempo.

| Estado | Entrada | Salida | Carácter |
| --- | --- | --- | --- |
| Stable | `<0.30` | `>0.38` | delay corto, poca difusión |
| Tension | `>0.38` | `>0.62` | difusión/drift crecientes |
| Collapse | `>0.62` | `freeze || >0.85` | feedback alto, blur, drift |
| Suspended | freeze o `>0.85` | `!freeze && <0.72` | cola congelada |
| Recovery | salida de Suspended/Collapse | `<0.30` durante `T_rec` | retorno suave |

Histéresis 0.30/0.38, 0.62/0.72, 0.85/0.80; dwell mínimo 100 ms. `T_rec=0.5+3.5*tc_time` (0.5–4 s). Intensidad objetivo: Stable `0.15+0.25a`; Tension `0.45+0.25a`; Collapse `0.80+0.15a`; Suspended `1.0`; Recovery `I_prev*exp(-t/T_rec)`. `I` se suaviza 50 ms. Los targets se multiplican por `I` salvo `time`, que se estira.

### 7.3 Time-warp, difusión y blur

```text
time_ms=5*100^tc_time                 // 5..500 ms
L=time_ms/1000*fs
speed=clamp(1+0.06*tc_pitch_drift*I*lfo_drift,0.5,2.0)
read=write-L*speed
```

Dos líneas/canal con longitudes `L` y `L*1.07`, lectura Hermite cúbica. `lfo_drift` es LFO lenta 0.05–0.5 Hz del RNG de TC. `tc_pitch_drift` es un efecto de cinta/Doppler: la velocidad de lectura se desvía, no hay transposición estable indefinida. Quantize: `drift_st=12*log2(speed)`; 0 off, 1 semitono, 2 quinta (múltiplos de 7), 3 octava (12); `speed_q=2^(q/12)`, crossfade 20 ms. El test mide la desviación instantánea en una ventana corta, no un intervalo sostenido.

Allpass `y=-g*x+d; d=x+g*y`. 4 etapas/canal con delays L/R: `(7.3,7.9)`, `(11.9,12.7)`, `(19.7,21.1)`, `(31.1,33.7)` ms. `g=0.55*tc_diffusion*(0.5+0.5I)`, máx 0.7. Blur: 6 allpass de 3–17 ms con `g=0.5*tc_blur*I` + low-pass.

### 7.4 Feedback, damping, freeze, pulse y routing

```text
fb=clamp(tc_feedback*(0.6+0.4*amount_eff)+0.18*freeze_amt+0.10*(I-0.5),0,0.95)
fc_damp=800+15000*(1-tc_damping)^2
l_in=x_l+fb*(0.70*d_l+0.30*d_r); r_in=x_r+fb*(0.70*d_r+0.30*d_l)
```

`fb≤0.95`; DC blocker 10 Hz en el lazo. Freeze: `freeze_amt=tc_freeze?tc_freeze_amount:0`; `in_gain=1-freeze_amt`; `fb+=0.10*freeze_amt`; crossfade 10 ms. No es sampler: no hay slicing ni playback. Al soltar, wet duckea 5 dB durante 100 ms.

Pulse: `cycle=DIV[tc_pulse_division]`; `phase_p=frac(pos_beats/cycle)`; `pulse=smooth_pulse(phase_p,0.5,0.01)`; `gain=1-tc_pulse_depth*I*(1-pulse)`. Sin transporte, 120 BPM.

| `tc_routing` | Salida |
| --- | --- |
| 0 Serial | `(1-mix)*dry+mix*wet`, `mix=tc_mix*I` |
| 1 Send | `dry+mix*wet*0.7` |
| 2 Parallel | `cos(pi/2*mix)*dry+sin(pi/2*mix)*wet` |

Wet normalizado a ~1.2 para que parallel no suba 6 dB.

### 7.5 Interacción y anti-caos

TM suma `tm_collapse_depth*l1` a `amount` y usa `global_frame`. DF/CR/PT entran ya mezclados; un `df_level` alto entra más al colapso. `cr_decay_s` largo + freeze produce suspendido. AT/MW son offsets de performance, no reemplazan `tc_amount`. Freeze no cambia el estado de las voces.

Anti-caos: `fb≤0.95`; `g_ap≤0.7`; `speed∈[0.5,2]`; DC 10 Hz; energy limiter (RMS 64 samples, si `rms>1.5` baja a `1.5/rms` con release 50 ms); `!is_finite` ⇒ limpiar buffers, salida 0 un bloque, `nan_events++`; panic+freeze ⇒ limpiar delays.

### 7.6 Pseudocódigo

```text
fn tc_process(state,p,transport,mods,frames):
  amount=clamp(p.amount+mods.collapse+at+mw,0,1)
  state.update_machine(amount,p.freeze); I=onepole(state.I,state.I_target,50ms)
  L=5*pow(100,p.time)/1000*fs
  fb=clamp(p.feedback*(0.6+0.4*amount)+0.18*freeze_amt+0.10*(I-0.5),0,0.95)
  g_ap=min(0.7,0.55*p.diffusion*(0.5+0.5*I))
  fc=800+15000*pow(1-p.damping,2)
  for n in 0..frames:
    x_l=in_l[n]*(1-freeze_amt); x_r=in_r[n]*(1-freeze_amt)
    x_l=allpass4(x_l,g_ap,ap_l); x_r=allpass4(x_r,g_ap,ap_r)
    d_l=onepole_lp(read_hermite(delay_l,L*speed_l),fc)
    d_r=onepole_lp(read_hermite(delay_r,L*speed_r),fc)
    delay_l.write(x_l+fb*(0.7*d_l+0.3*d_r))
    delay_r.write(x_r+fb*(0.7*d_r+0.3*d_l))
    wl=blur_l(d_l)*pulse_gain(n); wr=blur_r(d_r)*pulse_gain(n)
    out_l[n],out_r[n]=route(in_l[n],in_r[n],clamp(wl,-4,4),clamp(wr,-4,4),p.routing,p.mix*I)
    out_l[n]=dc_block(out_l[n],10); out_r[n]=dc_block(out_r[n],10)
```

### 7.7 Rol v2 — tiempo, freeze y recuperación

TC sigue siendo la etapa de tiempo post-bus, pero en v2 su `tc_pulse_depth` deja de ser el gate rítmico principal: los gaps y silencios los escribe el scheduler (§16.9) y E (§16.8). `tc_freeze` y `tc_blur` alimentan D; `tc_amount`, `tc_feedback`, `tc_diffusion`, `tc_damping`, `tc_time`, `tc_pitch_drift` y `tc_mix` conservan su fórmula y se mapean a D/TC. La máquina de estados y la recuperación `T_rec=0.5+3.5*tc_time` se mantienen; el freeze nunca es total sin recuperación y no congela el scheduler.

---

## 8. Chain

### 8.1 Orden y fórmulas

Entrada: bus de voces ya sumado (`VOICE_SUM_GAIN`) y decimado a `fs` base.

```text
in → Drive → Tone tilt → EQ 3 bandas → Chorus → Reverb → Width → Limiter → Master → clamp
```

Drive: `pre=10^(24*chain_drive/20)`; `y=adaa_tanh(x*pre,prev)/sqrt(pre)`. A drive 0 es transparente salvo ADAA.

Tone tilt (split 700 Hz): `low=onepole_lp(x,700); high=x-low; y=low*10^(-6*tone/20)+high*10^(+6*tone/20)`.

EQ: low shelf 120 Hz Q0.707, peak 1 kHz Q0.9, high shelf 8 kHz Q0.707; ganancias `chain_eq_*_db` clamp ±12. Coeficientes solo al cambiar EQ/`fs`.

### 8.2 Chorus, reverb, width y limiter

Chorus: 2 taps/canal, `base=12 ms`, `depth=7*chorus_depth ms`, `rate` 0.05–8 Hz; L y R en cuadratura. `out=(1-mix)*dry+mix*wet`, sin feedback.

Reverb FDN de 8 líneas, matriz Householder `y_i=x_i-(2/8)sum(x)`. Delays base ms `[29.7,37.1,41.1,43.7,53.3,59.9,67.7,73.1]`; `L_i=base_i*(0.4+1.6*size)`; `g_i=min(0.999,10^(-3L_i/(T60*fs)))`; damping one-pole `fc=12000*(1-damping)^2+500`; 4 allpass de entrada 5–23 ms; predelay 0–200 ms; salida alterna L/R. Modos: Plate denso/brillante, Hall 1.2× tamaño/damping alto, Gated T60~0.4 s con gate 80 ms hold+30 ms release. Mezcla equal-power `cos(pi/2*mix)*dry+sin(pi/2*mix)*wet`.

Width: `M=0.5(L+R); S=0.5(L-R)*master_width; L=M+S; R=M-S`.

Limiter zero-lookahead: `ceiling=10^(dB/20)`; `target=min(1,ceiling/max(peak,1e-9))`; ataque instantáneo (`g=target` si baja), release `g+=(target-g)*(1-exp(-1/(0.08fs)))`. `limiter_on=false` ⇒ bypass crossfade 5 ms.

Master: `L*=10^(master_gain/20); R*=...; clamp(±1)`. `master_gain` va después del limiter; el clamp es seguridad, no segundo limiter. DC global 5 Hz antes de Drive; `dc_block_on=false` lo bypassa.

### 8.3 Pseudocódigo

```text
fn chain_process(state,p,l,r,frames):
  drive(l,r,p.drive); tone(l,r,p.tone); eq(l,r,p.eq_low,p.eq_mid,p.eq_high)
  chorus(l,r,p.chorus_on,p.chorus_rate,p.chorus_depth,p.chorus_mix)
  reverb(l,r,p.reverb_on,p.reverb_mode,p.reverb_size,p.reverb_decay_s,
         p.reverb_damping,p.reverb_predelay_ms,p.reverb_mix,p.reverb_width)
  width(l,r,p.master_width); limiter(l,r,p.limiter_on,p.limiter_ceiling_db)
  master(l,r,p.master_gain); clamp(l,r,-1,1)
```

Cada etapa tiene `reset()` y `tail_active()`; la reverb/chorus mantienen `tail_active` hasta `-90 dBFS`.

### 8.4 Rol v2 — ducking, corte de reverb y master

La chain v2 conserva el orden de §8.1 y agrega una **escritura de ganancia por evento** antes de la reverb: E duckea A/B/C/D y el envío a reverb con profundidad, ataque y release de §16.10; D se duckea antes del impacto; el freeze de TC duckea la reverb −6 a −12 dB. La reverb puede cortarse o duckearse durante el silencio; `reverb_mix` no se usa como “más espacio” cuando `id_void` sube, sino como cola que sobrevive al corte. Drive, tone, EQ, chorus, width, limiter y master mantienen sus fórmulas. El limiter sigue siendo seguridad, no efecto, y el ceiling −1 dBFS es obligatorio en v2.

---

## 9. Voz, polifonía y MPE

### 9.1 Asignación y stealing

Orden: voz `Free` de índice menor → `Released` más antigua → `Active` según `voice_steal_mode`. Si la note ID ya está activa, es retrigger, no voz nueva.

| Modo | Criterio | Desempate |
| --- | --- | --- |
| 0 Oldest | menor `seq` | índice menor |
| 1 Quietest | menor `amp_env*velocity` | `seq` menor |
| 2 Lowest | menor `note` | `seq` menor |

`voice_count` limita voces usables; al bajarlo se roban las sobrantes con fade 2 ms. Stealing: `g=1-t/2ms`, estado `Stealing`; al terminar se resetea y arranca la nota nueva (espera ≤2 ms). Reset de fase DF en el primer cruce por cero dentro de 1 ms; si no, fase 0. CR se re-excita desde cero, CA arranca con fase nueva, PT se dispara. El envelope de la voz robada baja a 0 antes de reutilizar el slot.

### 9.2 Envelope implícito, note-off y sustain

No hay ADSR en el contrato de 144. Se deriva de parámetros existentes:

```text
attack_ms=8
if pt_character==Bow: attack_ms=max(attack_ms,40+120*cr_bow)
if pt_character==Breath: attack_ms=max(attack_ms,25)
if cr_bow>0.3: attack_ms=max(attack_ms,40+120*cr_bow)
release_s=clamp(0.05+0.25*cr_decay_s+0.0002*pt_decay_ms,0.05,20)
```

Ataque lineal 0→1, sustain 1.0, release `env*=exp(-6.9078/(release_s*fs_i))`. La voz se libera con `env<3.16e-5` y cola CR/CA bajo el mismo umbral. Note-off: release de amp, CR sigue T60, PT idle, CA sigue release. CC64 retiene; al soltar, note-off a las que no están down. CC120/123: fade 5 ms y reset. `Plugin::reset` limpia voces, delays, reverb, RNG y contadores.

### 9.3 MPE, bend, presión, timbre y glide

MPE always-on: master 1, miembros 2–15; `midi_channel=0` es requisito. Con canal distinto, MPE off y filtro por canal.

| Entrada | Destino |
| --- | --- |
| Bend master | todos, ±`pitch_bend_range` st |
| Bend miembro | solo notes de ese canal |
| `PolyTuning` | semitonos por note ID |
| Pressure | `aftertouch_vca`, `aftertouch_resonance`, `aftertouch_collapse` |
| CC74 / `PolyBrightness` | `df_fracture`, `cutoff_octaves` |
| Velocity | amplitud/brillo DF y PT |

```text
bend_st=bend*pitch_bend_range
timbre_bip=2*(timbre-0.5)
df_timbre_bias=0.10*(key_track-0.5)*(note-60)/12
df_fracture_eff=clamp(df_fracture+0.25*timbre_bip+df_timbre_bias,0,1)
cutoff_bonus=1.0*timbre_bip
```

Presión suavizada 10 ms; bend 5 ms. Sin modulación audio-rate.

```text
target_st=note+tuning+bend_st
glide_st = (glide_ms==0)?target_st
         : glide_st+(target_st-glide_st)*(1-exp(-1/((glide_ms/1000)*fs)))
```

Poly arranca en target; Mono/Legato desliza desde la nota anterior. `mono_retrigger=true` re-dispara envelopes; `false` en Legato cambia pitch sin retrigger.

### 9.4 Determinismo y mezcla

`seq` se incrementa por note-on; semilla `rng_seed^(note<<8)^(channel<<16)^seq`. Streams por motor con ID fijo. Orden de asignación y suma fijo (índice ascendente). Cambiar `rng_seed` solo afecta notas nuevas. `phase_random` usa el RNG de la voz, no tiempo/memoria.

```text
voice=df*df_level+cr*cr_level+ca*ca_level+pt_direct*pt_level
voice*=amp_env*velocity_amp*(1+aftertouch_vca*pressure)
pan=clamp(mods.pan,-1,1)
L=voice_l*cos((pan+1)*pi/4)*sqrt(2)*VOICE_SUM_GAIN
R=voice_r*sin((pan+1)*pi/4)*sqrt(2)*VOICE_SUM_GAIN
velocity_amp=(1-velocity_sens)+velocity_sens*velocity^1.5
```

Velocity 0 se trata como `1/127`. DF es mono y se centra; CR/CA/PT directo ya son estéreo; el pan es balance de la suma.

**Mezcla v2.** Cuando la identidad está activa, la suma de voz es
`voice = a_mix + b_mix + c_mix + d_mix + pt_direct*pt_level`, donde cada `*_mix` ya incluye su nivel de capa, el pan por evento y el ducking de E. La ley de mezcla no es “todas al mismo nivel”: la etapa define una capa dominante y las demás ceden (§16.2). `VOICE_SUM_GAIN=0.25` se mantiene; la normalización no depende del número de capas activas para que el nivel sea predecible.

---

## 10. Mapeo de parámetros (133 heredados)

Esta sección conserva la fórmula/comportamiento de los **133 IDs heredados**; rangos/defaults quedan en la arquitectura. El mapeo canónico de los **144 IDs** (los 133 de esta sección más los 11 `id_*`), con capa v2, curva y smoothing, está en §16.11. Los IDs y enums no se renombran; los 11 nuevos se agregan al final y no cambian el significado de los existentes.

### 10.1 Main, Performance y macros

| IDs | Fórmula / comportamiento |
| --- | --- |
| `master_gain`, `master_width`, `limiter_on`, `limiter_ceiling_db` | gain post-limiter `10^(dB/20)`; M/S width; bypass 5 ms; `ceiling=10^(dB/20)` |
| `voice_mode`, `voice_count`, `glide_ms`, `pitch_bend_range`, `tuning_ref_hz` | 0 Poly/1 Mono/2 Legato; máximo de voces; tau de glide; ±st; `f_ref` |
| `key_track` | bias `key_track-0.5` para CR y timbre DF (§3.2/§2) |
| `velocity_sens`, `aftertouch_vca`, `aftertouch_resonance`, `aftertouch_collapse`, `modwheel_collapse` | curva de velocity; `amp*=1+v*pressure`; `cr_res+=v*pressure`; `amount+=v*pressure`; `amount+=v*mw` |
| `macro_fracture` | `df_level+=d`, `df_fracture+=0.6d`, `df_fold+=0.5d` |
| `macro_resonance` | `cr_level+=d`, `cr_excitation+=0.5d`, `cr_decay_s*=2^(1.5d)` |
| `macro_atmosphere` | `ca_level+=d`, `ca_air+=0.5d`, `ca_evolution+=0.4d` |
| `macro_collapse` | `tc_amount+=d`, `tc_feedback+=0.35d`, `tc_blur+=0.5d` |
| `macro_motion` | `tm_cutoff_depth+=0.5d`, `tm_pitch_depth+=0.5d`, `tm_chaos+=0.35d`, `tm_rate_hz*=2^(2d)` |
| `macro_tone` | `chain_tone+=d`, `chain_eq_high_db+=6d`, `reverb_damping-=0.4d`, `df_drive+=0.3d` |

`d=2*(macro-0.5)`, neutro en 0.5; resultados clamp a §7. Se calculan una vez por bloque en `mod_matrix.rs` y se aplican antes de los efectivos; **no se suman dos veces**. Efectivos (los macros ya están en el valor base):

```text
tc_amount_eff=clamp(tc_amount+mods.collapse+at_collapse+mw_collapse,0,1)
cr_res_eff=clamp(cr_resonance+mods.resonance+at_resonance,0,0.85)
df_timbre_bias=0.10*(key_track-0.5)*(note-60)/12
df_fracture_eff=clamp(df_fracture+0.25*timbre_bip+df_timbre_bias,0,1)
cutoff_eff_oct=mods.cutoff_octaves+1.0*timbre_bip
```

Los motores consumen los valores efectivos (`df_fracture_eff`, `cr_res_eff`, `tc_amount_eff`, `cutoff_eff_oct`), no los crudos. Los niveles (`df_level`, `cr_level`, etc.) ya llevan el macro aplicado.

### 10.2 DF

| IDs | Fórmula / comportamiento |
| --- | --- |
| `df_on`, `df_level` | bypass 5 ms con estado conservado; ganancia lineal directa |
| `df_pitch`, `df_fine`, `df_detune`, `df_phase` | st; cents/100; ±detune/2 cents; offset de fase de la copia |
| `df_wave`, `df_pulse_width` | enum §2.3; duty de Pulse clamp 0.05..0.95, DC compensado |
| `df_fracture`, `df_fold` | `a` de warp/mezcla; fold `(1-f)x+f*sin(0.5*pi*(1+4f)x)` |
| `df_sub_level`, `df_sub_octave` | `0.5*level`; 1 o 2 octavas abajo |
| `df_noise_level`, `df_noise_color` | `0.5*level`; 0 blanco, 1 rosa |
| `df_drive` | `pre=10^(18*drive/20)`, ADAA, `makeup=1/sqrt(pre)` |

`osc_drift` y `phase_random` (§10.9) también afectan DF.

### 10.3 CR

| IDs | Fórmula / comportamiento |
| --- | --- |
| `cr_on`, `cr_level` | bypass 5 ms con cola; ganancia estéreo |
| `cr_pitch`, `cr_material`, `cr_inharmonic`, `cr_stretch`, `cr_key_track` | semitonos; tabla; lerp armónico/material; estiramiento de serie; tracking con bias |
| `cr_decay_s`, `cr_damping` | `T60` modo 0; `T60[m]=decay*exp(-4*damping*m/(M-1))` |
| `cr_brightness` | exponente `g_raw=ratio^(-(1.5-brightness))` |
| `cr_excitation`, `cr_bow` | ganancia de `df_excitation`; ganancia de ruido friccionado |
| `cr_spread`, `cr_resonance` | pan por paridad; `fb=0.40*cr_res_eff` |

### 10.4 CA

| IDs | Fórmula / comportamiento |
| --- | --- |
| `ca_on`, `ca_level`, `ca_pitch` | bypass 5 ms; ganancia; semitonos |
| `ca_detune`, `ca_voices`, `ca_phase` | spread de cents; 1..4 voces normalizadas `1/sqrt(N)`; dispersión de fase |
| `ca_formant`, `ca_choir` | posición 0..1 en tabla de vocales; mezcla oscilador/formantes |
| `ca_air`, `ca_noise` | `0.3*air` HP; `0.25*noise` banda completa |
| `ca_evolution`, `ca_spread`, `ca_octave_mix` | drift/AM/formante; pan por voz; copia +1 octava `0.5*mix` |

### 10.5 PT

| IDs | Fórmula / comportamiento |
| --- | --- |
| `pt_on`, `pt_level` | disparo en note-on; ganancia global |
| `pt_character`, `pt_decay_ms` | 0 Click/1 Strike/2 Bow/3 Breath/4 Shatter; `T60` |
| `pt_tone`, `pt_velocity`, `pt_random` | `fc=200*(60)^tone`; amplitud/brillo; jitter determinista |
| `pt_resonator_send`, `pt_direct_send` | ganancia del envío mono a CR; ganancia del directo estéreo |

### 10.6 TM

| IDs | Fórmula / comportamiento |
| --- | --- |
| `tm_on`, `tm_rate_hz`, `tm_sync`, `tm_division`, `tm_phase` | activo; Hz free-run; sync; tabla beats; offset 0..1 |
| `tm_shape`, `tm2_shape` | formas §6.2 |
| `tm_pitch_depth`, `tm_cutoff_depth`, `tm_resonance_depth`, `tm_pan_depth`, `tm_collapse_depth` | ±2 st; ±4 oct; suma a CR; ±1 pan; suma a `tc_amount` |
| `tm_chaos`, `tm_step_count`, `tm_step_smooth`, `tm_per_voice` | random walk; 1..16 pasos; hold→rampa; offset por voz |
| `tm2_rate_hz`, `tm2_depth` | deriva 0.01..2 Hz; profundidad de deriva |

### 10.7 TC

| IDs | Fórmula / comportamiento |
| --- | --- |
| `tc_on`, `tc_amount` | bypass 10 ms; intensidad y máquina de estados |
| `tc_freeze`, `tc_freeze_amount` | mutea entrada y sube feedback; freeze parcial 0..1 |
| `tc_time`, `tc_feedback` | `5*100^time` ms; `fb` base clamp 0..0.95 |
| `tc_diffusion`, `tc_damping` | `g=0.55*diff*(0.5+0.5I)`; `fc=800+15000*(1-damp)^2` |
| `tc_pitch_drift`, `tc_pitch_quantize` | velocidad ±6 %; 0 off/1 st/2 fifth/3 octave |
| `tc_pulse_division`, `tc_pulse_depth` | tabla beats; profundidad del gate |
| `tc_blur`, `tc_mix`, `tc_routing` | difusión espectral; crossfade/send/balance; 0 serial/1 send/2 parallel |

### 10.8 Chain

| IDs | Fórmula / comportamiento |
| --- | --- |
| `chain_drive`, `chain_tone`, `chain_eq_low_db`, `chain_eq_mid_db`, `chain_eq_high_db` | ADAA + makeup; tilt ±6 dB; shelves/peak §8.1 |
| `chorus_on`, `chorus_rate`, `chorus_depth`, `chorus_mix` | bypass; 0.05–8 Hz; 0–7 ms; mezcla |
| `reverb_on`, `reverb_mode`, `reverb_size`, `reverb_decay_s`, `reverb_damping`, `reverb_predelay_ms`, `reverb_mix`, `reverb_width` | bypass; Plate/Hall/Gated; escala delays; T60; damping; 0–200 ms; equal-power; M/S wet |
| `master_width` | M/S width (también en §10.1) |

### 10.9 Advanced

| IDs | Fórmula / comportamiento |
| --- | --- |
| `oversample`, `quality` | 1×/2×/4×; Draft/Normal/High, solo baja recursos |
| `rng_seed`, `phase_random`, `osc_drift` | semilla de voces nuevas; fase inicial DF; drift ±15 cents |
| `resonator_modes`, `smoothing_ms` | límite duro 4..16; tau 1..100 ms |
| `dc_block_on` | bypass del DC global |
| `voice_steal_mode`, `mono_retrigger`, `midi_channel` | 0 oldest/1 quietest/2 lowest; retrigger mono; 0 Omni o filtro |

`quality` no cambia el valor guardado de `resonator_modes`; solo el efectivo (§11.2).

---

## 11. Complejidad CPU

Referencia x86_64, 3.5 GHz, release, 48 kHz, 2×, 8 modos, 2 air voices:

| Motor | % núcleo/voz | Notas |
| --- | --- | --- |
| DF | 0.70 | 2 osc + sub + ruido + fold + drive |
| CR | 1.60 | 8 modos × 2 canales |
| CA | 0.50 | 2 air voices + 3 formantes |
| PT | <0.10 | solo ataque |
| TM | <0.05 | control-rate |
| Voice overhead | 0.10 | envelope, pan, suma |
| **Total** | **≈3.05** | 16 voces ≈48.8 % |

16 modos + 4 air voices: `0.70+2.80+0.90+0.10+0.05+0.10=4.65` %/voz; 16 voces ≈74.4 %, dentro de ≤75 %. A 4× los motores audio-rate duplican el costo respecto de 2×: ≈5.9 %/voz; 8 voces ≈47 %. Global: TC 1.5 %, Chain 2–3 %, limiter 0.2 %, decimador 0.3–0.6 %; no escalan con voces.

| `quality` | Modos efectivos | Control | CA drift | Reverb mod | Chorus |
| --- | --- | --- | --- | --- | --- |
| 0 Draft | `min(4,resonator_modes)` | 32 frames | 64 frames | off | 1 tap |
| 1 Normal | `min(8,resonator_modes)` | 16 frames | 32 frames | on | 2 taps |
| 2 High | `min(16,resonator_modes)` | 16 frames | 16 frames | on | 2 taps |

`quality` no cambia `oversample` ni `ca_voices` ni tiempos de envelope. La reducción es solo hacia abajo.

| Config | 1 voz | 8 voces | 16 voces |
| --- | --- | --- | --- |
| 4 modos, 2× | 2.2 % | 17.6 % | 35.2 % |
| 8 modos, 2× | 3.05 % | 24.4 % | 48.8 % |
| 16 modos, 2× | 4.65 % | 37.2 % | 74.4 % |
| 8 modos, 4× | 5.9 % | 47.2 % | 94.4 % |

La última fila excede el objetivo a 16 voces; el benchmark usa 8 voces a 4×. Palancas: `voice_count`, `quality`, `resonator_modes`.

### 11.1 Presupuesto v2 (capas A–E)

Presupuesto objetivo, no medición: 48 kHz, release, x86_64; se valida con el benchmark de §12.5. La ruta v2 **reutiliza** DF/CR/CA/PT y agrega `texture_core` + capas A–D; no duplica motores. Los valores siguen el presupuesto de la arquitectura §6.12: 16 voces a 2× con 8 modos y capas activas ≤60 % de un núcleo; límite de fallo 75 %.

| Bloque v2 | % núcleo/voz | Notas |
| --- | ---: | --- |
| DF | 0.70 | Baseline, fuente de `texture_core` |
| CR | 1.60 | 8 modos baseline |
| CA | 0.50 | 2 air voices baseline |
| PT | 0.10 | Solo ataque |
| `texture_core` | 0.10 | Compartido: modal, ruido, grano, fase |
| A–D | 0.30 | Suma de capas; modulan motores existentes |
| Voice overhead | 0.10 | envelope, pan, suma |
| **Total Normal 2×** | **3.40** | 16 voces = 54.4 % |

| Bloque global | % núcleo | Notas |
| --- | ---: | --- |
| Scheduler | 0.10 | Control-rate |
| Etapa | 0.05 | Control-rate |
| E | 0.20 | Ducking + impacto |
| TC | 1.50 | Baseline |
| Chain | 2.50 | Baseline |
| Limiter | 0.20 | Seguridad |
| Decimador | 0.50 | FIR 2×/4× |
| **Total global** | **5.05** | No escala con voces |

| Config v2 | 1 voz | 8 voces | 12 voces | 16 voces |
| --- | ---: | ---: | ---: | ---: |
| Draft 1× | 6.8 % | 18.7 % | 25.5 % | 32.3 % |
| Normal 2× | 8.5 % | 32.3 % | 45.9 % | 59.5 % |
| High 2× | 10.1 % | 45.1 % | 65.1 % | 85.1 % |
| Normal 4× | 11.9 % | 59.5 % | 86.7 % | 113.9 % |

Normal 2× a 16 voces queda en ≈59,5 %, dentro del objetivo ≤60 % de la arquitectura. High 2× a 16 voces y Normal 4× a 12+ exceden el 75 %: el benchmark usa 8 voces a 4× o 12 voces a High. Palancas: `voice_count`, `quality`, `resonator_modes`, `oversample`. La calidad reduce primero parciales, granos y bandas de freeze; nunca cambia el pitch ni el timing del scheduler.

| `quality` | Parciales | Modos | Granos | Freeze | Relojes |
| --- | ---: | ---: | ---: | --- | ---: |
| 0 Draft | 6 | `min(4,resonator_modes)` | 2 | 8 bandas | 32 frames |
| 1 Normal | 12 | `min(8,resonator_modes)` | 4 | 16 bandas | 16 frames |
| 2 High | 24–32 | `min(16,resonator_modes)` | 8 | STFT 1024 | 16 frames |

---

## 12. Tests DSP

Métricas: FFT 2^16 Blackman-Harris e interpolación parabólica; THD `sqrt(sum(H2..H10)^2)/H1`; alias = energía residual no armónica tras remover fundamental/armónicos; T60 por integración de Schroeder o ajuste lineal -5..-35 dB; click = `max_abs_diff` en 1 ms; DC = media de 10 s; determinismo = dos renders con misma semilla. 48 kHz salvo la matriz de rates.

### 12.1 DF

| Test | Setup | Métrica | Tolerancia |
| --- | --- | --- | --- |
| `df_pitch_sine` | sine A4, 1× | frecuencia | ±0.5 cents |
| `df_pitch_waves` | 6 formas, A4, 2× | frecuencia | ±1 cent |
| `df_alias_saw` | saw 1 kHz, 2×/4× | residual | ≤-60/≤-75 dB |
| `df_alias_fold` | fold 1, 2×/4× | residual | ≤-55/≤-70 dB |
| `df_drive_thd` | drive 0/0.5/1 | THD | ≤0.05 %, creciente, 5–25 % |
| `df_detune` | detune 50 ct, A4 | batido | `440*(2^(25/1200)-2^(-25/1200))` Hz ±2 % |
| `df_sub` | octave 1/2 | frecuencia | ±0.1 % |
| `df_phase_determinism` | seed fija, 10 notas | fase/render | idéntico y reproducible |

### 12.2 CR y CA

| Test | Setup | Métrica | Tolerancia |
| --- | --- | --- | --- |
| `cr_t60_mode0` | impulso, decay 3 s, damping 0 | T60 | 3 s ±10 % |
| `cr_t60_damping` | decay 3 s, damping 0.7 | T60 modo 8 | `3*exp(-2.8)` s ±20 % |
| `cr_material_peaks` | Glass, inharmonic 1 | picos | ±2 % tabla |
| `cr_inharmonic` | 0.5, Glass | pico 2 | entre extremos ±3 % |
| `cr_stability` | Q máx/fb máx, 10 min | NaN/peak | 0 eventos, <+6 dB |
| `cr_spread` | spread 0.8 | correlación L/R | <0.8 |
| `cr_keytrack` | note 48/72, kt 1 | ratio f0 | 2^(24/12) ±1 % |
| `ca_formant` | formant 0/0.5/1 | F1/F2/F3 | ±5 % tabla |
| `ca_detune` | 4 voces, 50 ct | separación | 50 ct ±10 % |
| `ca_evolution` | ev 1, 30 s | drift | 5–25 cents |

### 12.3 PT, TM y TC

| Test | Setup | Métrica | Tolerancia |
| --- | --- | --- | --- |
| `pt_click` | Click, 20 ms | tiempo a -60 dB | ±30 % |
| `pt_bow_attack` | Bow | tiempo a 90 % | 30–120 ms |
| `pt_shatter` | random 0.5 | número de picos | 5–11 |
| `pt_velocity` | vel 0.2/1.0 | RMS | ratio >2 |
| `tm_step_timing` | 120 BPM, 1/4, 8 pasos | boundary | ±1 sample |
| `tm_step_count` | 1/8/16 | boundaries/ciclo | exacto |
| `tm_transport_jump` | salto 4 beats | click LFO | ≤0.02 |
| `tm_free_run` | 0.5 Hz | período | 2.0 s ±1 % |
| `tm_chaos` | chaos 1, 60 s | rango | [-1,1], sin deriva |
| `tc_freeze_mute` | freeze 1, señal continua | atenuación | >60 dB a 50 ms |
| `tc_feedback_max` | fb 0.95, 10 min | peak/NaN | <+6 dB, 0 NaN |
| `tc_time` | time 0/0.5/1 | delay | 5/50/500 ms ±5 % |
| `tc_quantize` | drift 0.5, q 1/2/3, ventana 50 ms | desviación instantánea | st/fifth/octave ±5 % |
| `tc_pulse` | depth 1, 1/8 | AM | 100 % ±5 % |
| `tc_routing` | serial/send/parallel | suma M | ±1 dB |

### 12.4 Chain, voz y sistema

| Test | Setup | Métrica | Tolerancia |
| --- | --- | --- | --- |
| `chain_limiter` | 16 voces, ceiling -1 dB | peak | ≤-0.95 dBFS |
| `chain_clip` | 16 voces, master 0 | fuera [-1,1] | 0 |
| `chain_dc` | 10 s release | DC | ≤-80 dBFS |
| `chain_reverb_t60` | decay 4 s | T60 | ±20 % |
| `chain_eq_flat` | EQ 0 | respuesta | ±0.1 dB |
| `voice_steal` | 32 note-on/16 voces | max_abs_diff | ≤0.05 |
| `voice_bend` | +1, range 2 | pitch | +2 st ±1 cent |
| `voice_mpe_tuning` | PolyTuning +1 | pitch | +1 st ±1 cent |
| `voice_sustain` | CC64 on/off | note-off | exacto |
| `voice_determinism` | 2 renders | buffer | idéntico |
| `sample_rate_matrix` | 44.1/48/96/192k, blocks 1/32/64/512/2048 | pitch/T60 | ±1 cent; ±2 % |
| `denormal` | silencio tras release | estado/CPU | sin denormals |
| `nan_injection` | NaN en CR/TC | recuperación | salida 0, sin propagación |

Aprobación: ningún test de estabilidad produce NaN/Inf ni crecimiento de memoria; los tests de CPU corren en release y se comparan con §11; toda tolerancia usa la misma ventana y rate.

### 12.5 v2 Redesign — capas A–E y stutter irregular

Los tests v2 usan la misma métrica y ventana que §12, más el fixture de eventos de §16.12. Cada test corre con `id_fracture>0` y la etapa indicada; el bypass heredado se prueba aparte con todos los `id_*` en default.

| Test | Setup | Métrica | Tolerancia |
| --- | --- | --- | --- |
| `a_burst_count` | SHATTER 0/0.5/1.0, 100 bursts | `K` | 1/4/7 ±1 |
| `a_ioi_cv` | DENSITY 0.5, INSTABILITY 0.5 | `σ(IOI)/μ(IOI)` | 0,25–0,70 |
| `a_refractory` | densidad máxima, 10 s | mínimo IOI | ≥6 ms |
| `a_event_variation` | 100 eventos | σ pitch/pan/duración | >5 % cada uno; sin dos eventos idénticos |
| `a_gap_ramp` | gap 80 ms | `max_abs_diff` 1 ms | ≤0,02 |
| `a_no_machinegun` | 60 s, SHATTER 0.8 | autocorr. lag-1 de IOI | −0,2 a 0,3 |
| `b_inharmonicity` | METALLIC 0.75, TEARING 0.5 | energía no entera/total | >0,35 |
| `b_pitch_motion` | TEARING 0.8, 200 ms | derivada de pitch | ≥0,5 st/100 ms y retorno |
| `b_fm_index` | METALLIC 0.5/1.0 | sidebands | creciente, ±10 % del índice |
| `b_modal_t60` | decay 3 s, damping 0.7 | T60 modo 8 | `3·exp(−2,8)` s ±20 % |
| `b_alias` | Metal, 2×/4× | residual no armónico | ≤−60/≤−75 dB |
| `b_crest` | acorde 4 voces | pico/RMS | 8–14 dB |
| `b_mono` | B width 0.9, suma M | correlación L/R | >−0,2 |
| `c_sub_drop` | SUCTION 0.8 | `f_sub` inicio/fin | 55→28 Hz ±10 %; caída ≥20 % |
| `c_pitch_first` | C1, 2 s | pitch vs amplitud | pitch baja ≥50 ms antes del pico |
| `c_width` | SUCTION 0.9 | width pico | 0,05–0,1; recuperación 0,8–1,2 |
| `c_mono_sub` | C1 | correlación <120 Hz | >0,8 |
| `c_no_riser` | C1, 3 s | centro espectral | baja al menos 20 %; no sube |
| `d_freeze_hold` | COLLAPSE 0.75, 5 s | magnitud 1–8 kHz | plana ±2 dB; fase cambia |
| `d_grain_rate` | D activo | granos/s | 12–50/s |
| `d_flux_entropy` | D activo, 4 s | flux / entropía | 0,1–0,6 / 0,5–0,8 |
| `d_recovery` | freeze 8 s, release | retorno a dry | ≤2 s, sin click |
| `d_width` | D activo | correlación L/R | 0,1–0,5 |
| `e_silence` | VOID 0.8, impacto | hold y ratio | 40–600 ms; 5–30 % del gesto |
| `e_ducking` | impacto + silencio | ganancia A–D | −18 a −60 dB |
| `e_click` | corte 0,5 ms | `max_abs_diff` 1 ms | ≤0,05 |
| `e_peak` | impacto, limiter −1 dB | true peak | ≤−0,95 dBFS |
| `e_reverb_cut` | VOID 0.8 | energía reverb en hold | ≤−12 dB vs antes |
| `sched_clock_independence` | C0–C4, 30 s | correlación de fases | <0,2; ninguna fase igual |
| `sched_sample_accuracy` | 120 BPM, 1/16 | muestra del evento | ±1 sample |
| `sched_priority` | impacto y burst coinciden | ganador | impacto; burst + refractory |
| `sched_accel` | COLLAPSE 0.8, 2 s | λ(t) vs exp | ±5 % |
| `sched_lock` | reset en t=0 | fase vs master | ≥95 % en `T_lock` |
| `sched_determinism` | misma semilla, 2 renders | buffer | idéntico |
| `sched_density` | DENSITY 0/0.5/1 | eventos/s | 6/12/24 ±10 % (base 12/s) |
| `v2_contract_144` | catálogo | conteo/unicidad | 144 exactos; 11 `id_*` |
| `v2_no_alloc` | 10 min, 16 voces | alloc/lock | 0 |
| `v2_cpu` | 8 voces, Normal 2× | % núcleo | ≤ presupuesto §11.1 |
| `v2_cpu_16` | 16 voces, Normal 2×, 8 modos | % núcleo | ≤60 % |
| `v2_cpu_4x` | 8 voces, Normal 4× | % núcleo | ≤75 % |
| `v2_oversample_boundary` | cambio 1×/2×/4× | click | ≤0,02; latencia correcta |
| `v2_nan` | NaN en A/B/C/D | propagación | 0; `nan_events++` |
| `v2_denormal` | release largo | estado/CPU | sin denormals |
| `v2_legacy_bypass` | `id_*` default | buffer vs v0.2.1 | idéntico salvo FMA |

### 12.6 Criterios de aceptación v2

| Gate | Condición | Acción |
| --- | --- | --- |
| **G-V2-1** | A y B pasan identidad, IOI y no-machine-gun en S1/S2 | Continuar |
| **G-V2-2** | Stutter irregular pasa CV, autocorrelación y refractory en S3 | Ajustar scheduler |
| **G-V2-3** | C pasa sub drop, pitch-first y width en S1/S2 | Ajustar C |
| **G-V2-4** | D pasa freeze, flux y recuperación en S4 | Ajustar D/TC |
| **G-V2-5** | E pasa silencio, ducking y reverb cut en S5 | Ajustar E |
| **G-V2-6** | S6/S7 pasan estéreo y mono; S8 pasa fatiga | Ajustar width/ducking |
| **G-V2-7** | RT safety, CPU, NaN y oversampling pasan | Bloquear release |
| **G-V2-8** | Contrato 144, defaults y bypass heredado pasan | Bloquear release |

Se rechaza v2 si: el stutter se reconoce como grilla de 1/16; A suena a metralleta; B suena a bitcrusher o wobble; C suena a riser; D suena a reverb; E no tiene silencio; el sub no baja de pitch; la densidad es constante; el freeze no se recupera; el mono se hunde más de 3 dB; o la fatiga aparece antes de 10 min.

---

## 13. Interfaces Rust propuestas

Firmas objetivo, sin implementación. Dispatch estático, sin `dyn` en audio; se alinean con §8 de la arquitectura.

```rust
pub const MAX_VOICES: usize = 16;
pub const MAX_RESONATOR_MODES: usize = 16;
pub const MAX_AIR_VOICES: usize = 4;
pub const MAX_BLOCK_FRAMES: usize = 2048;
pub const CONTROL_BLOCK: usize = 16;
pub const MAX_OVERSAMPLE: usize = 4;

pub struct DspContext {
    pub sample_rate: f32, pub inv_sample_rate: f32,
    pub oversample: usize, pub oversampled_rate: f32,
    pub inv_oversampled_rate: f32, pub control_block: usize,
}
impl DspContext {
    pub fn prepare(sample_rate: f32, oversample: usize) -> Self;
    pub fn samples_to_ms(&self, samples: usize) -> f32;
    pub fn ms_to_samples(&self, ms: f32) -> usize;
}

pub struct DfParams {
    pub on: bool, pub level: f32, pub pitch_st: f32, pub fine_ct: f32,
    pub wave: u8, pub pulse_width: f32, pub fracture: f32, pub fold: f32,
    pub detune_ct: f32, pub phase: f32, pub sub_level: f32, pub sub_octave: u8,
    pub noise_level: f32, pub noise_color: u8, pub drive: f32,
    pub osc_drift: f32, pub phase_random: f32,
}
pub struct CrParams {
    pub on: bool, pub level: f32, pub pitch_st: f32, pub material: u8,
    pub decay_s: f32, pub damping: f32, pub brightness: f32, pub inharmonic: f32,
    pub excitation: f32, pub bow: f32, pub stretch: f32, pub spread: f32,
    pub resonance: f32, pub key_track: f32, pub modes: usize,
}
pub struct CaParams {
    pub on: bool, pub level: f32, pub pitch_st: f32, pub detune_ct: f32,
    pub voices: u8, pub formant: f32, pub air: f32, pub noise: f32,
    pub evolution: f32, pub spread: f32, pub choir: f32, pub octave_mix: f32,
    pub phase: f32,
}
pub struct PtParams {
    pub on: bool, pub level: f32, pub character: u8, pub decay_ms: f32,
    pub tone: f32, pub velocity: f32, pub random: f32,
    pub resonator_send: f32, pub direct_send: f32,
}
pub struct TmParams {
    pub on: bool, pub rate_hz: f32, pub sync: bool, pub division: u8,
    pub shape: u8, pub phase: f32, pub pitch_depth: f32, pub cutoff_depth: f32,
    pub resonance_depth: f32, pub pan_depth: f32, pub collapse_depth: f32,
    pub chaos: f32, pub step_count: u8, pub step_smooth: f32, pub per_voice: bool,
    pub tm2_rate_hz: f32, pub tm2_shape: u8, pub tm2_depth: f32,
}
pub struct TcParams {
    pub on: bool, pub amount: f32, pub freeze: bool, pub freeze_amount: f32,
    pub time: f32, pub feedback: f32, pub diffusion: f32, pub damping: f32,
    pub pitch_drift: f32, pub pitch_quantize: u8, pub pulse_division: u8,
    pub pulse_depth: f32, pub blur: f32, pub mix: f32, pub routing: u8,
}
pub struct ChainParams {
    pub drive: f32, pub tone: f32, pub eq_low_db: f32, pub eq_mid_db: f32,
    pub eq_high_db: f32, pub chorus_on: bool, pub chorus_rate: f32,
    pub chorus_depth: f32, pub chorus_mix: f32, pub reverb_on: bool,
    pub reverb_mode: u8, pub reverb_size: f32, pub reverb_decay_s: f32,
    pub reverb_damping: f32, pub reverb_predelay_ms: f32, pub reverb_mix: f32,
    pub reverb_width: f32,
}
pub struct TransientFrame {
    pub direct_l: f32, pub direct_r: f32,
    pub resonator_send: f32, pub active: bool,
}

// v2: contrato de identidad (11 IDs nuevos, al final del catálogo)
pub struct IdentityParams {
    pub fracture: f32, pub shatter: f32, pub density: f32,
    pub instability: f32, pub metallic: f32, pub suction: f32,
    pub tearing: f32, pub collapse: f32, pub evolution: f32,
    pub void: f32, pub resonance: f32,
}
pub struct LayerMix {
    pub a_shatter: f32, pub b_tearing: f32, pub c_suction: f32,
    pub d_disintegration: f32, pub e_impact_silence: f32,
    pub stage: f32, pub dominant: u8,
}
pub struct ClockState {
    pub phase: f64, pub rate_hz: f32, pub jitter_sigma: f32,
    pub drift: f32, pub period_samples: f32, pub countdown: u32,
    pub seed: u32, pub locked: f32,
}
pub struct SchedEvent {
    pub due_sample: u64, pub kind: u8, pub layer: u8, pub priority: u8,
    pub duration_samples: u32, pub seed: u32, pub payload: u32,
}
pub struct LayerRender {
    pub a_l: f32, pub a_r: f32, pub b_l: f32, pub b_r: f32,
    pub c_l: f32, pub c_r: f32, pub d_l: f32, pub d_r: f32,
    pub e_gain: f32, pub e_click_l: f32, pub e_click_r: f32,
}
```

`MainParams`, `AdvParams` y `FractureParams` siguen §8.2 y §7.2/§7.10 de la arquitectura. `NoteContext`, `TransportSnapshot` y `ModFrame` son los de §8.1. El pseudocódigo usa nombres cortos (`p.pitch`, `p.fine`, `p.detune`, `p.width`); equivalen a `pitch_st`, `fine_ct`, `detune_ct`, `pulse_width` en `DfParams`.

```rust
pub trait VoiceEngine<P: Copy> {
    fn prepare(&mut self, ctx: &DspContext);
    fn reset(&mut self);
    fn note_on(&mut self, note: &NoteContext, params: &P);
    fn note_off(&mut self);
    fn set_params(&mut self, params: &P);
    fn render_add(&mut self, left: &mut [f32], right: &mut [f32], frames: usize,
                  params: &P, mods: &ModFrame);
    fn tail_active(&self) -> bool;
}

pub trait StereoStage<P: Copy> {
    fn prepare(&mut self, ctx: &DspContext);
    fn reset(&mut self);
    fn set_params(&mut self, params: &P);
    fn process(&mut self, left: &mut [f32], right: &mut [f32], frames: usize,
               transport: &TransportSnapshot, mods: &ModFrame);
    fn tail_active(&self) -> bool;
}

pub struct VoiceRenderContext<'a> {
    pub ctx: &'a DspContext, pub transport: &'a TransportSnapshot,
    pub params: &'a FractureParams, pub mods: &'a ModFrame, pub note: &'a NoteContext,
}
pub struct RenderSpan { pub start: usize, pub frames: usize }

pub trait VoiceScheduler {
    fn next_boundary(&self, frames: usize) -> usize;
    fn advance(&mut self, frames: usize);
}

pub enum DspError {
    InvalidSampleRate, InvalidBlockSize, NonFiniteState, FeedbackLimit, UnknownEnum,
}
pub struct DspTelemetry {
    pub nan_events: u32, pub denormal_flushes: u32,
    pub stability_events: u32, pub dropped_events: u32, pub max_voice_peak: f32,
    pub sched_dropped: u32, pub clock_resyncs: u32, pub freeze_resets: u32,
}
```

| Función | Entrada | Salida | Invariante |
| --- | --- | --- | --- |
| `DfEngine::render_add` | span, `DfParams`, `ModFrame` | suma mono L/R | `df_level` una vez |
| `CrEngine::render_add` | span, `CrParams`, `ModFrame`, `df_exc`, `pt_send` | suma estéreo | `fb≤0.4`, `Q≤8000` |
| `CaEngine::render_add` | span, `CaParams`, `ModFrame` | suma estéreo | `N≤4`, `1/sqrt(N)` |
| `PtEngine::render` | span, `PtParams` | `TransientFrame` | solo ataque/cola |
| `TmEngine::frame_for_voice` | `voice_seed`, `TmParams` | `ModFrame` | determinista, sin alloc |
| `TcEngine::process` | buffers, `TcParams`, transport, `ModFrame` | in-place estéreo | `fb≤0.95`, NaN guard |
| `Chain::process` | buffers, `ChainParams` | in-place estéreo | ceiling, clamp final |
| `VoiceManager::render_add` | buffers, `FractureParams`, `TmEngine` | suma de voces | 16 voces, sin alloc |
| `TextureCore::render` | span, `DfParams`, `CrParams`, `CaParams`, `IdentityParams` | excitación + material | fuentes limitadas a Nyquist |
| `ShatterScheduler::process` | span, `IdentityParams`, `ClockState[5]`, `SchedEvent[256]` | eventos sample-accurate | cola fija, prioridad, refractory |
| `LayerA::render` | span, eventos, `TextureCore` | `a_l/a_r` | burst K≤7, sin loop |
| `LayerB::render` | span, `CrParams`, `DfParams`, `IdentityParams` | `b_l/b_r` | `Q≤8000`, inharmónico |
| `LayerC::render` | span, `DfParams`, `IdentityParams` | `c_l/c_r` | sub mono, pitch-first |
| `LayerD::render` | span, `CaParams`, `TcParams`, `IdentityParams` | `d_l/d_r` | freeze con recuperación |
| `LayerE::render` | span, eventos, `IdentityParams` | `e_gain`, click | ducking y silencio |

Precondiciones: buffers `len≥frames`, `frames≤2048`, `mods` finito. Postcondiciones: `render_add` suma; no asigna; salida finita; estado listo para el próximo span. `DspError` solo en `prepare`/tests; en audio se corrige y se incrementa telemetría.

---

## 14. Errores, casos límite y supuestos

### 14.1 Casos límite

| Caso | Detección | Acción |
| --- | --- | --- |
| `sample_rate≤0` o `>384 kHz` | `prepare` | clamp; `InvalidSampleRate`; tests a 48 kHz |
| Bloque >2048 | `process_block` | subdividir; no realloc |
| `timing` fuera del bloque | parser | clamp `[0,frames)`; `dropped_events++` |
| Tempo 0/negativo/NaN | TM/TC | 120 BPM |
| `pos_beats` negativo o salto >1 ciclo | TM | `frac`; re-sync con crossfade 5 ms |
| Stop/start de transporte | TM | free-run/re-sync sin click |
| Note 0/127, velocity 0 | MIDI | válidos; velocity 0 ⇒ `1/127` |
| `note_id` colisión | MPE | retrigger, no duplicar |
| `midi_channel≠0` con MPE | manager | MPE off; filtro por canal |
| `voice_count` baja | manager | robar con fade 2 ms |
| `oversample` cambia | engine | crossfade 10 ms, reset, nueva latencia |
| `resonator_modes`/`material` cambia | CR | crossfade 5 ms; modos apagados a 0 |
| Freeze + panic | TC | limpiar delays; salir de freeze |
| `tc_feedback>0.95` | clamp | limitar; `FeedbackLimit` |
| Frecuencia >0.45 fs | SVF/osc | clamp; modo apagado en Nyquist |
| NaN/Inf | por etapa | reset, salida 0, `nan_events++` |
| Denormal | estados | flush a 0 |
| `master_gain=+12` | master | clamp final ±1 |
| `limiter_ceiling=-12` con señal caliente | limiter | gain reduction, sin overshoot |
| `reverb_size=0` | reverb | delays mínimos 5 ms |
| `dc_block_on=false` | master | bypass; DC posible; test solo con on |
| Preset load mid-note | engine | reset determinista en boundary |
| `rng_seed` cambia mid-note | RNG | solo notas nuevas |
| `phase_random=1` | DF | fase distinta por nota, determinista |
| Cola de eventos v2 llena | scheduler | descartar el evento de menor prioridad; `sched_dropped++`; nunca bloquear audio |
| Reloj C1–C4 con fase igual a C0 | scheduler | re-sembrar stream del reloj; `clock_resyncs++` |
| Evento cae en boundary de bloque | scheduler | due sample exacto; partir el span, no redondear |
| Gap + silence solapados | E/scheduler | silence gana; gap se recorta al inicio del silence |
| Freeze >8 s | D/TC | recuperación forzada 0,5–2 s; `freeze_resets++` |
| Grano con pitch <20 Hz o >0,45 fs | D | clamp; grano muteado si no hay banda útil |
| Sub drop <20 Hz | C | clamp 20 Hz; conservar armónicos 60–120 Hz |
| Reset durante gap | A | phase reset ocurre, salida muteada; no click |
| E impacto durante freeze | E/TC | impacto permitido; freeze no congela E ni el scheduler |
| `id_fracture` cruza 0 en runtime | engine | crossfade 20 ms entre bypass heredado y v2 |

### 14.2 Degradación segura

Si CR no puede mantener Q, el modo se apaga; no se refleja. Si TC detecta energía creciente 200 ms, baja `fb` 10 % y marca `stability_events`; no corta. Si el limiter recibe NaN, resetea su envelope y aplica 0 un bloque. Cada etapa tiene guard y reset propios: el fallo de un motor no detiene el resto. En v2, si el scheduler pierde un evento, la capa sigue con el último estado y no se detiene el audio; si D no puede mantener el freeze, vuelve a grano; si B supera el cupo de high-mid, el damping dinámico baja antes de tocar el nivel.

### 14.3 Parámetros futuros (no cuentan en 144)

| ID futuro | Motivo | Alternativa actual |
| --- | --- | --- |
| `env_attack_ms` | ataque de amp envelope independiente | §9.2 derivado |
| `env_release_ms` | release independiente | §9.2 derivado |
| `cr_mode_slope` | pendiente de decay por modo independiente de damping | §3.3 |
| `tc_recovery_s` | recuperación de la máquina de estados | §7.2 derivado de `tc_time` |
| `sched_swing` | swing explícito del scheduler | §16.9 deriva de C0/C1 |
| `freeze_mode` | elegir grano vs STFT como parámetro host | §16.7 lo deriva de `quality` |

El par FM/PM ya no es un parámetro futuro: v2 lo implementa internamente (§16.3) con ratio e índice derivados de `id_metallic`/`id_tearing`, sin ID host. Si se adoptan los futuros, van al final del contrato con IDs nuevos, defaults propios y bump de schema. Nunca se reutiliza un ID.

### 14.4 Supuestos que requieren prototipo

1. **`key_track`**: la arquitectura dice que se suma a `cr_key_track` y al tracking de DF. Se interpreta como bias `[-0.5,+0.5]` para CR y bias timbral para DF, manteniendo el pitch de DF 1:1. Si el prototipo pide tracking de pitch puro, se ajusta la fórmula sin cambiar el ID.
2. **`cr_stretch`**: se implementa como estiramiento de serie (`1+(ratio-1)*stretch`) para no duplicar `cr_pitch`; validar A/B contra la lectura literal.
3. **`Q_MAX=8000`**: §9.7 sugiere 80 como ejemplo; el banco modal necesita Q alto para T60 largos. Si la precisión/CPU no alcanza, bajar a 4000 y documentar el acortamiento.
4. **Envelope implícito**: no hay ADSR en el contrato; §9.2 lo deriva de PT/CR. Validar con impacto, drone y bow.
5. **Freeze**: mutea entrada y sube feedback, como §15.2 de la arquitectura. Decidir si suena a tiempo detenido o a loop; no cambia el contrato, solo la curva.
6. **CR per-voice**: se mantiene. Si el CPU de 16 voces no entra, evaluar banco compartido; sería cambio de arquitectura, no de parámetros.
7. **Umbrales de TC**: 0.30/0.38/0.62/0.72/0.85 son hipótesis musical; se ajustan por escucha sin cambiar IDs.
8. **`tc_pitch_quantize`**: decidir en prototipo entre drift Doppler (una lectura, como §7.3) y un shifter de dos taps con crossfade para intervalos sostenidos. El contrato del parámetro no cambia; sí la estabilidad del pitch.
9. **Carácter de fracture**: `tanh` + self-PM es una elección tímbrica; comparar con phase distortion pura.
10. **Reverb FDN**: longitudes y damping se calibran por modo; es adaptación de patrón, no copia de NOCTYRA.
11. **16 vs 12 voces**: lo decide el benchmark; `MAX_VOICES` es la única constante que cambia, no el schema.
12. **Freeze híbrido**: Normal usa banco de 16 bandas con magnitud retenida y fase random; High usa STFT 1024/hop 256. Validar que ambos suenen a “tiempo congelado” y no a reverb; el modo no es parámetro host.
13. **Relojes v2**: C0–C4 corren a control-rate, pero el evento se agenda en sample base. Validar que un bloque de 1 frame y uno de 2048 den el mismo evento; si no, el scheduler no es sample-accurate.
14. **Duck de E**: la profundidad de −18 a −60 dB se escribe por evento, no con compresor. Validar release 80–400 ms en impacto y 0,3–3 s en silencio.
15. **Capa C**: la regla “primero baja el pitch, después sube el nivel” se mide con centro de pitch y envolvente de amplitud en ventanas de 50 ms. Si el pico de amplitud llega antes, la receta está mal.

---

## 15. Trazabilidad y orden

| Arquitectura | Aquí |
| --- | --- |
| §5.1 flujo | §1.2, §9.4 |
| §5.2 serie/paralelo | §2.1, §3.1, §7.1, §8.1 |
| §5.3 motores | §3.5, §4.1, §5.2 |
| §5.4 timing | §1.2, §6.1, §6.2 |
| §6.1 voz/MPE | §9 |
| §6.2–6.8 motores | §2–§8 |
| §7 IDs/rangos/defaults | §10, §16.11 |
| §8 interfaces | §13 |
| §9 RT safety | §1, §14, §16.13 |
| §13 CPU/alias/clicks/DC | §11, §12, §16.12 |
| `SONIC_IDENTITY` §2 capas A–E | §16.2–§16.8 |
| `SONIC_IDENTITY` §3–§6 tiempo y stutter | §16.9 |
| `SONIC_IDENTITY` §7 controles | §16.11.1 |
| `SOUND_DESIGN_REFERENCE` §1–§7 recetas | §16.3–§16.10 |
| `SOUND_DESIGN_REFERENCE` §9–§10 diagnóstico | §12.5–§12.6 |

Orden sugerido (WP3–WP9): (1) §1 primitivas + tests de pitch/PolyBLEP/SVF; (2) §2 DF + alias/THD; (3) §3 CR + T60/estabilidad; (4) §4 CA y §5 PT; (5) §6 TM + timing; (6) §7 TC + freeze/feedback; (7) §8 Chain + limiter/DC; (8) §9 voz/MPE + stealing; (9) §16 texture_core/A/B/C/D/E + scheduler; (10) §12 matriz, §11 benchmarks y §16.12 gates. Cada paso debe compilar `cargo test --release` y no agregar allocations en `process`.

## 16. v2 Redesign — Cinematic Temporal Distortion

### 16.1 Identidad, activación y flujo

#### 16.1.1 Qué cambia

v2 no es “un synth con efectos”: es un **objeto que pierde y recupera el tiempo**. La identidad se define por cinco funciones perceptuales (A–E), no por un molde genérico ni por una referencia de audio. La referencia creativa es una idea física —la gravedad deformando el tiempo—, no una grabación: no se copian melodía, armonía, ritmo ni samples. No se usan samples, IRs, grabaciones ni melodías de terceros; todo se sintetiza y toda irregularidad es determinista.

La unidad de diseño es el **evento temporal**: un burst, un gap, un reset, una succión, un freeze, un impacto o un silencio. Cada evento tiene duración, envolvente, pitch, centro espectral, pan y semilla propios. El scheduler decide **cuándo** ocurre; las capas deciden **qué** suena. Esa separación es la diferencia entre Fracture y un glitch de buffer.

#### 16.1.2 Activación y compatibilidad

```text
identity_active = (id_fracture > 0)
               || (id_shatter > 0) || (id_instability > 0)
               || (id_metallic > 0) || (id_suction > 0)
               || (id_tearing > 0) || (id_collapse > 0)
               || (id_evolution > 0) || (id_void > 0)
               || (id_resonance > 0)
```

- `identity_active=false`: ruta heredada exacta de §2–§8; `id_density=0.5` es neutro y no hay scheduler v2.
- `identity_active=true`: crossfade de 20 ms entre la suma heredada y la suma v2; no se reinicia la voz ni se corta la cola.
- Los 6 macros heredados siguen siendo offsets de performance; los 11 `id_*` se suman encima, no los reemplazan.
- `id_fracture` manda la etapa; `id_evolution` solo la modula. Un `id_*` en 0 no produce su efecto; en 1 llega al máximo musical usable, no al máximo absoluto del DSP.

#### 16.1.3 Flujo completo v2

```text
MIDI/MPE ─▶ VOICE ALLOC ─▶ TEXTURE_CORE ──┬─▶ A SHATTER ──────┐
                                          ├─▶ B METALLIC ─────┤
                                          ├─▶ C SUCTION ──────┤
                                          └─▶ D DISINTEGRATION┤
                                                               ▼
                                                    ┌──────────────────┐
                                                    │ LAYER MIX A/B/C/D│
                                                    └────────┬─────────┘
                                                             ▼
                                                    ┌──────────────────┐
                                                    │ E IMPACT/SILENCE │
                                                    │ write-gain/duck  │
                                                    └────────┬─────────┘
                                                             ▼
                                                    ┌──────────────────┐
                                                    │ VOICE SUM (0.25) │
                                                    └────────┬─────────┘
                                                             ▼
                                                    ┌──────────────────┐
                                                    │ TC TIME/FREEZE   │
                                                    └────────┬─────────┘
                                                             ▼
                                                    ┌──────────────────┐
                                                    │ CHAIN + REVERB   │
                                                    └────────┬─────────┘
                                                             ▼
                                                    ┌──────────────────┐
                                                    │ LIMITER/MASTER   │
                                                    └──────────────────┘

SCHEDULER C0–C4 ── control ──▶ A/B/C/D/E (fases, gains, filtros, envíos)
```

El scheduler es un **plano de control**, no una etapa de audio. Nunca reproduce un buffer grabado; modifica fases, frecuencias, ganancias, filtros y envíos de la síntesis viva.

### 16.2 Capas A–E y reemplazo de DF/CR/CA/PT

#### 16.2.1 Stack perceptual

| Capa | Rol | Banda | Tiempo | Dinámica | Estéreo | Ancla heredada |
| --- | --- | --- | --- | --- | --- | --- |
| **A Temporal Shatter** | Micro-eventos, chispas, bursts; el ataque que no llega a ser nota | 300 Hz–9 kHz; transitorio 60 Hz–16 kHz | 2–30 ms; bursts 40–200 ms; IOI 8–120 ms | Crest 8–18 dB; ±6 dB por evento | Pan por evento ±0,7; width 0,2–0,6 | DF/PT/TM |
| **B Metallic Tearing** | Estrés estructural; pitch inestable y parciales inarmónicos | Fundamental 120–800 Hz; parciales 800 Hz–14 kHz; centro 2–8 kHz | 40–400 ms; decay 0,2–3 s; tear 8–60 Hz | Crest 8–14 dB | Pares/impares; width 0,6–1,0 | CR/DF |
| **C Spatial Suction** | Gravedad e implosión; el oyente cae con el sonido | Sub 20–60 Hz; cuerpo 60–250 Hz; aire 1–8 kHz | Rise 0,3–3 s; drop 0,4–2,5 s; silencio 80–600 ms | 10–20 dB; termina en hueco | Se estrecha a 0–0,1 y se abre a 0,8–1,2 | DF/TC/reverb |
| **D Spectral Disintegration** | Memoria y polvo; el tiempo deja de ser lineal | 250 Hz–16 kHz; bandas congeladas | Freeze 0,5–8 s; granos 20–120 ms; evolución 2–20 s | Crest 3–8 dB; swell lento | Width 0,8–1,2; decorrelación L/R | CA/TC/reverb |
| **E Impact/Silence** | Puntuación; hace legibles las otras capas | Impacto 20–60 Hz; click 1–8 kHz; silencio full-band | Impacto 0,15–1,2 s; silencio 40–600 ms | 18–30 dB; el punto más fuerte y el más callado | Sub/impacto mono; cola ancha | Limiter/master/TC |

#### 16.2.2 Reemplazo y extensión

| Bloque heredado | v2 | Se conserva | Se reemplaza / agrega |
| --- | --- | --- | --- |
| **DF** | `texture_core` + A | Oscilador PolyBLEP, sub, ruido, fold, drive, fase | `df_fracture` deja de ser warp estático; A agrega bursts, gaps, resets y eventos continuos |
| **CR** | B | Banco modal, materiales, T60, Q, inharmónico | Modulación dinámica de parciales, excitación por evento y freeze de la cola |
| **CA** | D | Air voices, formantes, aire, coro, drift | Buffer de grano, freeze de magnitud, phase randomization y desintegración |
| **PT** | A + E | Click/strike/bow/breath/shatter de note-on | A extiende el ataque durante el sostenido; E usa el click como transitorio de impacto |
| **TM** | C0–C4 | LFO/step/chaos como modulación heredada | Scheduler multi-reloj con jitter, prioridad, refractory y fase recuperable |
| **TC** | D/TC | Delay, difusión, freeze, blur, recuperación | `tc_pulse_depth` deja de ser el gate principal; los gaps los escribe el scheduler |
| **Chain** | E + chain | Drive, EQ, chorus, FDN, width, limiter | Ducking por evento, corte de reverb, gain staging v2 |

#### 16.2.3 Presencia por etapa

| Etapa | `id_fracture` | A | B | C | D | E |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Instability | 0,00–0,18 | 0,15 | 0,10 | 0,05 | 0,05 | 0,00 |
| Temporal Distortion | 0,18–0,42 | 0,35 | 0,30 | 0,15 | 0,15 | 0,05 |
| Fracture | 0,42–0,68 | 0,55 | 0,75 | 0,45 | 0,25 | 0,30 |
| Collapse | 0,68–0,88 | 0,35 | 0,55 | 0,85 | 0,70 | 0,65 |
| Void | 0,88–1,00 | 0,05 | 0,10 | 0,20 | 0,45 | 1,00 |

Los valores son **presencia perceptual**, no ganancia lineal. La regla de mezcla es: una capa domina, una contrapunta, una desaparece. Si A, B, C y D están al mismo nivel, el oído no distingue ninguna y aparece el modo genérico.

La tabla es la **base de la etapa**. Un macro de capa puede elevar su propia presencia sin cambiar la etapa: `presence_A=max(base_A,0.55*id_shatter)`, `presence_B=max(base_B,0.55*max(id_metallic,id_tearing,id_resonance))`, `presence_C=max(base_C,0.55*id_suction)`, `presence_D=max(base_D,0.55*max(id_collapse,id_resonance))`, `presence_E=max(base_E,0.55*id_void)`. Esto permite usar un macro aislado sin falsear la dramaturgia; `id_fracture` sigue mandando la etapa y `id_evolution` solo la modula. `id_density` aislado no activa el scheduler: necesita `id_fracture>0` o un macro de capa activo.

### 16.3 texture_core — fuentes compartidas

`texture_core` es la fuente común de A/B/C/D. No es un parámetro host: es el bloque que combina DF, FM/PM, additivo, modal, subharmónicos, ruido y comb. Cada fuente tiene gain propio; A/B se normalizan juntas, C conserva su sub mono y D recibe el material ya excitado. Además de fuentes, `texture_core` expone operaciones deterministas compartidas: phase reset con crossfade 0,5–4 ms, event envelope, grain engine de 20–120 ms, shaper (`tanh`/wavefold) y streams RNG. A, B y D las consumen; no se duplica estado ni se crea un segundo banco modal. La ubicación de módulo no cambia el contrato: FM/PM y additive pueden vivir en `layers/tearing.rs`/`shatter.rs`; `texture_core` provee el banco modal, ruido, grano, fase, shaper y envelopes que todos comparten.

```text
w_fm    = 0.35 + 0.65*id_metallic
w_add   = 0.25 + 0.50*id_tearing
w_modal = 0.20 + 0.60*id_resonance
w_sub   = 0.15 + 0.85*id_suction
w_noise = 0.10 + 0.50*id_shatter
w_df    = 0.20 + 0.80*(1-id_metallic)
norm    = 1/max(1, w_fm+w_add+w_noise+w_df)
w_fm,w_add,w_noise,w_df *= norm
```

#### 16.3.1 FM/PM

```text
y_pm(t) = sin(2*pi*f_c*t + I(t)*sin(2*pi*f_m*t + phi_m) + phi_c)
ratio   = fm_ratio_table[event]
I(t)    = clamp(0.5 + 11.5*id_tearing^1.3 + 4*id_metallic, 0.2, 16)
```

| Uso | Ratios | Índice | Carácter |
| --- | --- | --- | --- |
| A / hielo | 1,41 · 1,73 · 2,37 | 0,5–6 | Ataque con pitch, no campana |
| B / metal | 2,32 · 2,76 · 4,25 · 6,63 · 9,38 | 2–12 | Metal, no distorsión |
| B / grito | 3,93 | 10–16 + feedback 0,15–0,30 | Cuerpo y rabia |
| C / vórtice | 0,5 · 1,0 | 0,2–2 | Movimiento, no melodía |

El índice se suaviza 10 ms. La fase del modulador recibe jitter por evento (`±0,02–0,35` ciclos) para que dos eventos no sean idénticos. La frecuencia se limita a `0,45*fs_i`; un ratio que la exceda se apaga, no se refleja. FM/PM corre a `fs_i` (2× o 4×) y el índice se limita para que el alias quede bajo −60/−75 dB.

#### 16.3.2 Additive / inarmónico

```text
N        = 6 (Draft) | 12 (Normal) | 24–32 (High)
I_h      = 0.15 + 0.75*id_metallic
r_n      = (1-I_h)*(n+1) + I_h*material_ratio[n]
r_n      = 1 + (r_n-1)*cr_stretch
A_n      = (1/n^p) * exp(-n/(0.8*N)),  p = 0.70–1.00
phase_n  = 2*pi*rand01(stream_A) + n*phi_event
```

`material_ratio[n]` usa las tablas de §3.2 (String/Glass/Metal/Wood/Stone). La amplitud se normaliza a suma 1; los parciales con `f_n>0,45*fs_i` se apagan. La fase aleatoria por evento es obligatoria: sin ella, el additivo suena a órgano o a campana.

#### 16.3.3 Modal

Se reutiliza el banco de §3 con tres extensiones:

```text
T60_m(t) = cr_decay_s * exp(-4*cr_damping*m/(M-1))
Q_m      = clamp(pi*f_m*T60_m/ln(1000), 0.5, 8000)
f_m(t)   = f_m0 * 2^(tear_st(t)/12)
tear_st  = 0.05 + 0.35*id_tearing  (semitonos, señal irregular 8–60 Hz)
```

La modulación de `f_m` es lo que convierte “material” en “desgarro”. No se modula la envolvente de voz; se modula la frecuencia y, en menor medida, el damping. `Q≤8000` y `fb≤0.40` siguen siendo límites duros.

#### 16.3.4 Subharmónicos

```text
f_sub   = f0 / 2^df_sub_octave
f_extra = f0/3, f0/4, f0/5
g_sub   = 0.50*df_sub_level
g_extra = 0.05 + 0.20*id_suction
```

Los subharmónicos dan peso escondido; no se usan como melodía ni se cuantizan a escala. El sub principal es mono por debajo de 120 Hz; los extras se filtran a la banda de C.

#### 16.3.5 Ruido, filtros y resonadores

| Fuente | Rango | Uso | Regla |
| --- | --- | --- | --- |
| Blanco | full-band | Chispa, descarga | BP 1–8 kHz en A; no AA necesario, drive posterior sí |
| Rosa | full-band, −3 dB/oct | Succión, polvo, aire | BP descendente en C; tilt en D |
| Comb | Delay 2–20 ms; fb 0,2–0,6 | Vórtice, raspado | Damping en el lazo; fb clamp |
| SVF TPT | 20 Hz–0,45 fs_i | HP/LP/BP, formantes | `Q` 0,5–8 fuera del banco modal |
| Modal | 4–16 modos | Cuerpo B/D | `Q≤8000`, modos sobre Nyquist off |

Filtros por capa: A HP 120–300 Hz + LP 12–16 kHz; B HP 120–200 Hz + LP dinámico 10–14 kHz; C HP 20 Hz, sub mono, aire 1–8 kHz; D HP 250–300 Hz + LP 8–14 kHz; E click HP 1 kHz y sub mono.

#### 16.3.6 Pseudocódigo

```text
fn texture_core_sample(state,p,id,event) -> (exc_l, exc_r, material):
  f0 = note_freq(state) * 2^(p.df_pitch/12 + p.df_fine/1200)
  fm = fm_pair(f0, event.ratio, event.index, event.phase_jitter)
  add = additive_bank(f0, p.cr_material, p.cr_inharmonic, p.cr_stretch,
                      id.metallic, event.phase)
  mod = modal_bank(f0, p.cr_material, p.cr_decay_s, p.cr_damping,
                   p.cr_brightness, event.excite)
  sub = subharmonics(f0, p.df_sub_octave, p.df_sub_level, id.suction)
  noi = noise_source(p.df_noise_color, event.band, event.env)
  df  = df_legacy_sample(state,p)            // §2, sin scheduler
  exc = w_fm*fm + w_add*add + w_noise*noi + w_df*df
  mat = w_modal*mod + w_sub*sub
  return (soft_limit(exc, 1.2), soft_limit(mat, 1.2), mat)
```

`soft_limit` es `tanh` con makeup; no es un limiter de master. La salida de `texture_core` se usa como excitación de A/B y como material de D; C toma el sub de DF y una copia del ruido.

### 16.4 Capa A — Temporal Shatter

#### 16.4.1 Modelo de eventos

A no reproduce un buffer: dispara eventos sobre `texture_core`. Cada evento elige fuente, duración, centro, pan, pitch y envolvente. Los tipos son:

| Evento | Duración | Fuente | Efecto |
| --- | --- | --- | --- |
| `Spark` | 2–8 ms | Ruido BP / FM corto | Chispa, descarga |
| `Burst` | 40–200 ms | FM/PM + additivo | Grupo de K micro-pulsos |
| `Gap` | 5–80 ms | silencio de salida | Corte con rampa |
| `Reset` | 0,5–4 ms | fase | Pérdida de tiempo |
| `TearSeed` | 10–40 ms | FM + modal | Excita B |

`Burst` es el evento central. Un burst no es un “roll” de la misma muestra: cada pulso re-evalúa el oscilador, el resonador y el pan en su estado actual.

#### 16.4.2 Burst generator

```text
K   = 1 + floor(6*id_shatter*u0)                 // 1..7
d_k = 2 + 28*u_k^1.7                             // ms
a_k = 0.2 + 1.8*u_k                              // ms
r_k = 0.5 + 3.0*u_k                              // ms
g_k = 0.2 + 0.8*u_k                              // ganancia relativa
c_k = c_event * 2^(1.6*(u_k-0.5))                // centro espectral, ±1,6 oct
p_k = p_event + 2*(u_k-0.5)                      // pan por pulso
st_k= st_event + 24*(u_k-0.5)*id_shatter         // ±12 st como máximo
```

El burst dura `sum(d_k)` y se limita a 40–200 ms; si excede, se comprime el último pulso, no se alarga el evento. `K` nunca supera 7. La probabilidad de burst por ciclo de C2 es `p_burst = 0.10 + 0.80*id_shatter`.

#### 16.4.3 Envolventes por evento

```text
env(t) = (t/a)^p                 0 <= t < a
env(t) = exp(-(t-a)/r)           t >= a
a = 0.2–3 ms, r = 2–80 ms, p = 0.7–1.5
```

La envolvente de voz sigue siendo la dueña del note-on/note-off; la de evento solo da forma al micro-evento. Un burst no corta la cola de B; un gap no libera la voz.

#### 16.4.4 Pitch, centro, pan y duración

| Parámetro | Distribución | Rango | Regla |
| --- | --- | --- | --- |
| Pitch | Triangular centrada | ±(1+23·SHATTER) st | Sin cuantizar a escala |
| Centro | Log-normal | ±2 octavas | Se mueve con TEARING |
| Índice PM | Uniforme | 0,2–8 | Aumenta con METALLIC |
| Pan | Uniforme | ±0,7 | Se reduce con VOID |
| Duración | Log-normal | 0,5–2× nominal | Aumenta con INSTABILITY |

#### 16.4.5 Recetas A

| Receta | Fuente | Valores | Escuchar / evitar |
| --- | --- | --- | --- |
| **A1 Ice splinter** | FM/PM + modal | Carrier `f0`, mod 1,73; índice 2,5→0,5 en 6 ms; 4–18 ms; A 0,3 ms, D 6–14 ms; BP 2,5→1,2 kHz Q2; modos 3,1/5,4/8,9 kHz T60 20 ms; tanh 6 dB 30 %; pan ±0,6; Plate 0,8 s 8 %; −18 dBFS | “Hielo con nota”; si suena a click, falta cuerpo; si suena a campana, sobra cola |
| **A2 Static discharge** | Ruido blanco + BP | 4–9 kHz Q0,8; 2–8 ms; A 0,2 ms, D 3–6 ms; tanh 12 dB 50 %; pan ±0,8; width 0,4; reverb 0–0,3 s; −20 dBFS | “Descarga en el aire”; si suena a hi-hat, el BP está bajo |
| **A3 Glass rain** | Additive 10 parciales | 1, 2,03, 3,17, 4,41, 5,83, 7,29, 9,11, 11,3; `1/n^0,8`; fase random; 8–30 ms; A 0,5 ms, D 10–25 ms; HP 800 Hz, LP 12 kHz; 3 eventos L/C/R; Plate 1,2 s 12 %; −19 dBFS | “Varios vidrios, no uno grande”; la variación evita machine-gun |

Procesamiento común de A: HP 120–300 Hz; LP 12–16 kHz; transient shaper +3 a +6 dB; saturación 6–12 dB (mix 20–50 %); pan por evento; width 0,2–0,6; reverb 0,3–1,2 s (mix 5–15 %); A duckea D −3 dB.

#### 16.4.6 Pseudocódigo

```text
fn layer_a_render(state, events, core, frames):
  for each event in events where event.layer==A:
    if event.kind==Burst:
      K = 1 + floor(6*id.shatter*event.u0)
      for k in 0..K:
        at = event.t + sum(d[0..k])
        e  = event_env(at, a[k], r[k], p[k])
        src= core.sample(event.ratio[k], event.center[k], event.pitch[k])
        pan= event.pan[k]
        out_l[at..] += src*e*g[k]*cos((pan+1)*pi/4)
        out_r[at..] += src*e*g[k]*sin((pan+1)*pi/4)
    if event.kind==Gap:
      apply_gap(event.t, event.dur, ramp_in=0.3–2 ms, ramp_out=0.5–3 ms)
    if event.kind==Reset:
      phase_reset(event.t, crossfade=0.5–4 ms)
```

A escribe en su bus, no en el bus de voz; el mix de capa y el ducking se aplican en §16.10.

### 16.5 Capa B — Metallic Tearing

#### 16.5.1 Objetivo

B tiene pitch pero no está afinado. La distorsión agrega armónicos estables; el desgarro **mueve** los parciales y pierde la relación armónica. La diferencia se mide con inarmonicidad y derivada de pitch, no con THD.

#### 16.5.2 Fuentes y fórmulas

| Fuente | Fórmula / ajuste | Uso |
| --- | --- | --- |
| FM/PM metal | `y=sin(2πf_c t+I sin(2πf_m t+φ))`; ratios 2,32/2,76/4,25/6,63/9,38; `I=2–12` | Ataque metálico |
| Additive inharmónico | `r_n=(1-I_h)(n+1)+I_h*M_n`; `A_n=1/n^0.7`; 8–16 parciales | Cuerpo |
| Modal | 8–16 modos; `Q=200–3000`; `T60=0.3–4 s` | Resonancia |
| Comb noise | Delay 2–15 ms; fb 0,2–0,6; damping | Raspado |
| Subharmónicos | `f0/3`, `f0/4`; nivel 0,15–0,30 | Growl |

```text
I_h(t) = clamp(0.15 + 0.75*id_metallic + 0.25*tear(t), 0, 0.98)
tear(t)= 0.3*sin(2*pi*f_tear*t) + 0.7*logistic_noise(8–60 Hz)
f_m(t) = f_m0 * 2^(0.05+0.35*id_tearing)*tear(t)/12
```

`tear(t)` es irregular, no un LFO: se genera con un random walk a control-rate y se interpola. La modulación de `f_m` se aplica a modos pares/impares de forma alterna para que el centro no se mueva en bloque.

#### 16.5.3 Filtros, saturación y estéreo

- Filtro: BP 1,2–8 kHz Q 1,5 con barrido ±1 octava; HP 120–200 Hz; LP dinámico 10–14 kHz (baja en Collapse).
- Saturación: wavefold 1,2× + `tanh` 10 dB; ADAA; mix 40 %; drive 8–16 dB.
- Estéreo: pares L, impares R; width 0,6–1,0; comprobar que la suma M no se hunda.
- High-mid: cupo −6 dB relativo al pico; damping dinámico antes de subir nivel.

#### 16.5.4 Recetas B

| Receta | Fuente | Valores | Escuchar / evitar |
| --- | --- | --- | --- |
| **B1 Torn steel** | FM/PM metal + CR | Carrier `f0`, mod 2,76; índice 8→3 en 80 ms + LFO 8–24 Hz ±1,5; ratios Metal; inharm 0,45–0,75; T60 0,8–2,5 s; Q 400–2000; A 2–8 ms, D 0,4–1,2 s, sustain 0,3; BP 1,2–8 kHz ±1 oct; wavefold 1,2× + tanh 10 dB 40 %; width 0,8; Plate 1,8 s 18 %; −12 dBFS | “Viga que se dobla y vuelve”; si suena a guitarra, falta movimiento de parciales |
| **B2 Strained glass** | Additive Glass + modal | Ratios 1, 2,76, 5,40, 8,93, 13,34; inharm 0,7–0,95; T60 0,4–1,5 s; Q 800–4000; A 1–4 ms, D 0,3–0,8 s; HP 1,5 kHz, LP 14 kHz; 6 dB 25 %; width 0,9; Plate 2,2 s 22 %; −14 dBFS | “Vidrio que se agrieta”; si duele en 4–6 kHz, bajar Q |
| **B3 Iron scream** | FM/PM feedback + subharmónico | Ratio 3,93; índice 10–16; feedback 0,15–0,30; `f0/3` nivel 0,2; A 8–20 ms, D 0,6–2 s; BP 800 Hz–6 kHz Q2; tanh 14–20 dB 50 %; width 0,7; Hall 2,5 s 20 %; −13 dBFS | “Metal con voz”; el subharmónico da pecho, el FM da grito |

Procesamiento común de B: HP 120–200 Hz; LP dinámico 10–14 kHz; −3 dB en 4 kHz si A está activo; wavefold + tanh 8–16 dB; reverb 1,5–2,5 s (mix 15–25 %); B duckea A −3 dB cuando domina.

#### 16.5.5 Pseudocódigo

```text
fn layer_b_render(state, core, p, id, frames):
  for n in 0..frames:
    tear = tear_walk.next()                       // 8–60 Hz irregular
    I    = clamp(0.5 + 11.5*id.tearing^1.3 + 4*id.metallic, 0.2, 16)
    fm   = sin(2*pi*phase_c + I*sin(2*pi*phase_m + phi_m))
    add  = sum_n A_n*sin(2*pi*r_n*phase_c + phase_n)
    mod  = modal_bank_sample(core.material, tear)
    sig  = w_fm*fm + w_add*add + w_modal*mod
    sig  = wavefold(sig, 1.2) * mix + sig*(1-mix)
    sig  = adaa_tanh(sig*pre)/sqrt(pre)
    sig  = svf_bp(sig, fc, Q)
    l,r  = pan_modes(sig, tear, p.cr_spread)
    out_l[n]+=l*p.cr_level; out_r[n]+=r*p.cr_level
```

### 16.6 Capa C — Spatial Suction

#### 16.6.1 Objetivo y regla dura

Hacer que el sonido caiga hacia adentro. **Primero baja el pitch, después sube el nivel**; nunca al revés. Si el pico de amplitud llega antes que la caída de pitch, es un riser y está mal.

#### 16.6.2 Componentes y fórmulas

| Componente | Fórmula / rango | Función |
| --- | --- | --- |
| Sub | Seno 55→28 Hz; `τ=0.2–1.2 s`; mono <120 Hz | Presión |
| Pitch dive | `f(t)=f0*2^(-dive_st*(1-exp(-t/τ))/12)`; dive 0–24 st | Caída |
| Reverse swell | Ruido rosa; BP 200 Hz→8 kHz; 0,3–3 s; env `t^γ` | Inhala |
| Noise suction | BP descendente Q 0,7–2 | Aire |
| Comb | Delay 3–20 ms; fb 0,2–0,5 | Vórtice |
| Width | 1,0→0,05 en el pico; 0,8–1,2 después | Implosión |
| Reverb | Hall 4–8 s; predelay 40–120 ms | Espacio |
| Ducking | B/D −6 dB antes del pico | Enfoque |

```text
f_sub(t) = f_end + (f_start-f_end)*exp(-t/tau)
amp_sub(t) = A0*(1-exp(-t/tau_a)) * exp(-max(0,t-t_peak)/tau_r)
tau_a = 0.3–1.2 s; t_peak = 0.4–2.5 s
```

La amplitud del sub se retrasa respecto del pitch: `t_amp_peak >= t_pitch_start + 50 ms`. La saturación `tanh(8–12 dB)` genera armónicos 60–120 Hz para que el sub se escuche en sistemas pequeños.

#### 16.6.3 Recetas C

| Receta | Valores | Escuchar / evitar |
| --- | --- | --- |
| **C1 Gravity well** | Sub 55→30 Hz en 1,6 s; tanh 8 dB; reverse swell rosa BP 300 Hz→6 kHz 1,2 s; env exponencial; width 0,9→0,05 en 0,2 s y 0,05→0,9 en 0,8 s; Hall 6 s predelay 80 ms 30 %; E impacto −3 dBFS + silencio 250 ms; sub −6 dBFS, swell −12 dBFS | “El aire se va y el suelo se abre”; si el pitch no baja, es riser |
| **C2 Reverse inhale** | CA + ruido; reverse 2,5 s; formante 300→2,5 kHz; comb 8 ms fb 0,35; width 0,2→1,0; Hall 8 s 35 %; silencio 400 ms; −14 dBFS | “Respiración al revés, enorme”; si es white-noise sweep, faltan formantes |

Procesamiento común de C: sub mono con HP 20 Hz; saturación 8–12 dB (mix 30–50 %); estéreo se cierra en el pico y se abre después; reverb con predelay 40–120 ms; C duckea B/D −6 dB; limiter y DC block por seguridad.

#### 16.6.4 Pseudocódigo

```text
fn layer_c_render(state, p, id, frames):
  for n in 0..frames:
    t = state.t
    f_sub = f_end + (f_start-f_end)*exp(-t/tau)
    ph_sub= frac(ph_sub + f_sub/fs)
    sub   = tanh(8*sin(2*pi*ph_sub))               // armónicos 60–120 Hz
    amp   = A0*(1-exp(-t/tau_a))*exp(-max(0,t-t_peak)/tau_r)
    swell = pink_bp(200 + (8000-200)*sweep(t), Q=0.9)
    comb  = comb_read(delay=3–20 ms, fb=0.2–0.5)
    sig   = 0.7*sub*amp + 0.3*swell*swell_env + 0.2*comb
    width = 1.0 - 0.95*implosion(t)               // 1.0→0.05
    l,r   = ms_width(sig, width)
    out_l[n]+=l*p.df_sub_level; out_r[n]+=r*p.df_sub_level
```

### 16.7 Capa D — Spectral Disintegration

#### 16.7.1 Objetivo

D conserva pitch pero pierde ritmo. No es reverb: es memoria. Aparece después de A/B, no durante el ataque. El freeze no avanza; el grano sí respira.

#### 16.7.2 Freeze y grano

```text
freeze_amt = clamp(id_collapse*tc_freeze_amount + 0.5*tc_blur, 0, 1)
grain_ms   = 20 + 100*u^1.3                    // 20–120 ms
overlap    = 2 + 6*u                           // 2–8
pitch_grain= 2^(scatter_st/12); scatter_st = ±(0–12) st
```

- **Normal:** banco de 16 bandas (250 Hz–16 kHz), envolvente de magnitud retenida; la fase de cada banda avanza con un random walk de 20–60 ms. Coste bajo, latencia 0.
- **High:** STFT 1024, hop 256, ventana Hann; `|X[k]|` se congela y `φ_k += Δφ_k` (random walk); overlap-add. Latencia 1024 samples, declarada.
- **Freeze máximo:** 8 s; después, recuperación forzada 0,5–2 s. No hay freeze total sin retorno.
- **Grano:** buffer circular de 2 s por voz, lectura con ventana Hann, 2–8 granos, pan y pitch por grano.

#### 16.7.3 Additive, phase random y blur

```text
N_cluster = 24–48 (Normal 24, High 48)
detune    = ±3–9 ct
phase_rand= 20–60 ms por frame
blur      = 6 allpass 3–17 ms, g=0.5*tc_blur
width     = 0.8–1.2
```

El cluster additivo usa ratios armónicos 1–8 para el coro, inarmónicos para ceniza. La phase randomization es lo que evita que el freeze suene a “cola quieta”; el blur es lo que evita que suene a reverb.

#### 16.7.4 Recetas D

| Receta | Valores | Escuchar / evitar |
| --- | --- | --- |
| **D1 Ash cloud** | B + CA; freeze 2–5 s 40 % magnitud; grano 40–80 ms overlap 4; pitch scatter ±0–7 st; LP 8 kHz HP 300 Hz; 4 dB 15 %; width 1,0; Hall 8 s 40 %; −24 dBFS RMS | “Ceniza que flota”; si suena a reverb, el freeze no congela |
| **D2 Frozen choir** | CA formantes + CR Glass; freeze 4–8 s; 24–32 parciales armónicos 1–8; detune ±3–9 ct; formante A/E/I lento; width 1,1; Hall 10 s 45 %; −26 dBFS RMS | “Coro congelado en vidrio”; si suena a órgano, faltan formantes |
| **D3 Dust field** | Ruido rosa + granos; 20–60 ms overlap 6; pitch ±12 st; BP 500 Hz–8 kHz; width 1,2; Hall 6 s 35 %; −28 dBFS RMS | “Polvo en el aire”; la granulación debe moverse |

Procesamiento común de D: HP 250–300 Hz; LP 8–14 kHz; phase random 20–60 ms; width 0,8–1,2; reverb 6–12 s (mix 30–45 %); E duckea D −18 a −30 dB.

#### 16.7.5 Pseudocódigo

```text
fn layer_d_render(state, p, id, frames):
  if quality==High: freeze = stft_freeze(state.buf, freeze_amt, phase_walk)
  else:            freeze = band_freeze(state.bands, freeze_amt, phase_walk)
  for n in 0..frames:
    g = grain_cloud(state.buf, grain_ms, overlap, pitch_grain, phase_rand)
    c = additive_cluster(state.cluster, detune, width)
    d = 0.6*freeze + 0.3*g + 0.1*c
    d = blur(d, tc_blur) * (1 - e_duck)
    out_l[n]+=d*p.ca_level; out_r[n]+=d*p.ca_level
```

### 16.8 Capa E — Impact / Silence / Void

#### 16.8.1 Componentes

| Componente | Rango | Función |
| --- | --- | --- |
| Click | 1–3 ms; 1–8 kHz | Ataque |
| Body | 80–300 ms; 60–250 Hz | Golpe |
| Sub | 30–55 Hz; 0,15–1,2 s | Presión |
| Pitch drop | 1,5× en 80–300 ms | Gravedad |
| Silence | 40–600 ms | Vacío |
| Bloom | 0,5–4 s | Reaparición |
| Ducking | −18 a −60 dB | Contraste |

```text
silence_ms = 40 + 560*id_void*u
p_silence  = 0.02 + 0.40*id_void
p_gap      = 0.05 + 0.55*id_void + 0.20*id_instability
```

Un silencio tiene cuatro partes: corte 0,5–20 ms; hold 40–600 ms; release 0,3–3 s; bloom 0,5–4 s. Si es solo un fader a cero, suena a mute; con las cuatro, suena a vacío.

#### 16.8.2 Recetas E

| Receta | Valores | Escuchar / evitar |
| --- | --- | --- |
| **E1 Event horizon hit** | Click 2 ms BP 3 kHz; body seno 90→60 Hz 180 ms; sub 55→30 Hz 0,8 s; tanh 10 dB; silencio 250 ms corte 1 ms; bloom ruido + CA 2 s; Hall 6 s duckeada; 0 dBFS pico, limiter −1 | “Un golpe y el universo se queda quieto”; sin silencio es un kick con reverb |
| **E2 Cut to void** | Corte 5 ms; hold 500 ms; release 2 s; reverb cortada o −12 dB; bloom 1,5 s 4–8 kHz; −60 dB durante hold | “El sonido se apagó y el aire quedó”; si la reverb sigue igual, no hay void |

Procesamiento común de E: sub mono HP 20 Hz; click HP 1 kHz; ducking de A/B/C/D; reverb duckeada o cortada; limiter ceiling −1 dBFS.

#### 16.8.3 Pseudocódigo

```text
fn layer_e_render(state, events, frames):
  for each event in events where event.layer==E:
    if event.kind==Impact:
      click = bp_impulse(2 ms, 3 kHz)
      body  = sin(2*pi*(90->60 Hz))*env(180 ms)
      sub   = sin(2*pi*(55->30 Hz))*env(0.8 s)
      write_duck(all_layers, depth=-18..-30 dB, attack=0.5–2 ms, release=80–400 ms)
      schedule_silence(event.t+event.dur, 40–600 ms)
    if event.kind==Silence:
      write_gain_envelope(all_layers, cut=0.5–20 ms, hold=40–600 ms,
                          release=0.3–3 s, bloom=0.5–4 s)
      reverb_gain = id_void>0.4 ? cut_or_duck(-12..-60 dB) : hold
```

El ducking de E no es un compresor genérico: es una **escritura de ganancia por evento**, con forma y duración. La diferencia se oye en el release: un compresor bombea; un evento respira.

### 16.9 Algoritmo de stutter multi-reloj

#### 16.9.1 Relojes independientes (clocks)

| Reloj | Función | Rango | Jitter | Uso | Semilla |
| --- | --- | --- | --- | --- | --- |
| **C0 Grid** | Memoria del tempo | 1/4–1/32 | 0–5 ms | Referencia de recuperación | `stream_seed(base,8)` |
| **C1 Jitter** | Desvío del grid | ±5–60 ms | σ 0,10–0,90 | A, B | `stream_seed(base,9)` |
| **C2 Fracture** | Reloj libre de eventos | 0,3–7 Hz | σ 0,20–0,70 | A, C | `stream_seed(base,10)` |
| **C3 Suction** | Swell lento | 0,05–0,80 Hz | σ 0,05 | C | `stream_seed(base,11)` |
| **C4 Drift** | Deriva de etapa | 0,01–0,20 Hz | σ 0,02 | D, EVOLUTION | `stream_seed(base,12)` |

Los **clocks independientes** son la base del algoritmo. C0 existe para que el oyente tenga algo que perder. C1–C4 existen para que lo pierda de formas distintas. Si todos comparten fase, el resultado es un LFO; si ninguno tiene referencia, es ruido. Cada reloj tiene fase, semilla y contador propios; ninguno se reinicia cuando otro lo hace, salvo el lock explícito de C0.

#### 16.9.2 Matemática de reloj

```text
walk_c   = onepole(rand_bipolar(stream_c), tau=0.5–3 s)
drift_depth_c = 0.02–0.20
rate_c   = rate_base_c * 2^(drift_depth_c*walk_c)
period_c = fs / rate_c
phase_c  = frac(phase_c + rate_c/fs)
countdown_c = countdown_c - 1
```

En control-rate se actualiza `walk_c`; en audio-rate solo se decrementa `countdown_c`. Cuando `countdown_c<=0`, se emite el evento y se calcula el próximo intervalo. La fase es `f64` para que 30 min a 48 kHz no pierdan precisión.

Intervalo irregular (log-normal truncada):

```text
Δ_n = Δ_ref * exp(σ*z_n - σ²/2)
Δ_ref = 1000/λ
z_n   = clamp((u1+u2+u3+u4+u5+u6-3)*sqrt(2), -3.5, 3.5)
σ     = 0.18 + 0.65*id_instability
CV    = sqrt(exp(σ²)-1)
```

| σ | CV | Carácter |
| ---: | ---: | --- |
| 0,10 | 0,10 | Casi grilla; evitar en Fracture |
| 0,25 | 0,25 | Pulso humano |
| 0,40 | 0,42 | Irregular musical |
| 0,55 | 0,59 | Inestable, Fracture |
| 0,75 | 0,85 | Muy roto, Collapse |

Se aplica un **refractory** de 6–12 ms: dos eventos no se solapan sin intención y no se acumulan clicks. El refractory es por capa; un impacto de E puede caer durante un burst de A porque su prioridad es mayor, pero el burst se retrasa, no se descarta.

#### 16.9.3 Tipos de evento y prioridad

| Tipo | Duración | Capa | Prioridad | Efecto |
| --- | --- | --- | ---: | --- |
| `Impact` | 0,15–1,2 s | E | 0 | Sub + click; puede disparar silencio |
| `Silence` | 40–600 ms | E | 1 | Ducking de todas las capas |
| `Suction` | 0,3–3 s | C | 2 | Reverse swell + sub drop |
| `Tear` | 40–400 ms | B | 3 | Inharmónico + pitch bend |
| `Burst` | 2–30 ms × K | A | 4 | Micro-pulsos |
| `Gap` | 5–80 ms | A/E | 5 | Corte de salida |
| `Reset` | 0,5–4 ms | A/B | 6 | Reinicio de fase |
| `Bloom` | 0,5–4 s | D | 7 | Apertura espectral |

Prioridad 0 es la más alta. Si dos eventos coinciden, el de prioridad más alta gana el bus; el otro se retrasa un refractory, no se descarta. Si la cola está llena, se descarta el de menor prioridad y se incrementa `sched_dropped`; el audio nunca se bloquea.

#### 16.9.4 Event scheduler

```text
struct ClockBank {
  clocks: [ClockState; 5],
  events: [SchedEvent; 256],
  len: usize,
}

fn schedule_tick(now_sample, id, transport):
  for c in 0..5:
    if clocks[c].countdown == 0:
      e = make_event(c, now_sample, id)
      push_priority(e)
      clocks[c].countdown = next_interval(c, id)
    clocks[c].countdown -= 1

fn push_priority(e):
  if len == 256:
    if e.priority < events[worst].priority: replace_worst(e)
    else: sched_dropped++
  else:
    heap_push(e)

fn consume_due(now_sample):
  while heap_peek().due_sample <= now_sample:
    e = heap_pop()
    if now_sample - e.due_sample > refractory(e.layer):
      e.due_sample = now_sample                 // late event, no time travel
    apply_event(e)                              // sample-accurate
```

`apply_event` no renderiza audio: escribe un evento en el estado de la capa (fase, ganancia, filtro, envío). La capa lo consume en su próximo span. El scheduler se evalúa en cada sample base o en el boundary exacto; el bloque puede partirse en `min(16, next_due-now)` para que el evento caiga en el sample correcto.

#### 16.9.5 Burst generator

```text
K   = 1 + floor(6*id_shatter*u0)
d_k = 2 + 28*u_k^1.7
a_k = 0.2 + 1.8*u_k
r_k = 0.5 + 3.0*u_k
g_k = 0.2 + 0.8*u_k
sum(d_k) <= 200 ms
```

Cada pulso tiene centro, pitch, pan y longitud propios. La suma del burst dura 40–200 ms. El burst no es un “roll” de una misma muestra: cada pulso re-evalúa el oscilador y el resonador en su estado actual. `K` se limita a 7 y la densidad de bursts se limita a 6/s para no caer en machine-gun.

#### 16.9.6 Phase resets y recuperación

```text
p_reset = 0.03 + 0.55*id_instability
Δφ      = 0.5 + 0.5*u
φ_new   = frac(φ_old + Δφ)
lock(t) = 1 - exp(-t/T_lock),  T_lock = 0.2–2 s
φ_eff   = φ_free*(1-lock) + φ_master*lock
```

Se resetean: fase del oscilador principal, fase de la copia fracturada, fase de excitación del banco modal y fase de grano. **No** se resetean: envolvente de amplitud, estado del filtro ni buffer de reverb. El reset se aplica con crossfade de 0,5–4 ms. En el instante del reset, `lock=0`; luego recupera hacia C0 en `T_lock`. Sin recuperación es caos; sin pérdida es un LFO. La identidad vive en la alternancia.

#### 16.9.7 Envolventes por evento (envelopes)

```text
env(t) = (t/a)^p            0 <= t < a
env(t) = exp(-(t-a)/r)      t >= a
a = 0.2–3 ms, r = 2–80 ms, p = 0.7–1.5
```

Las **envelopes por evento** son independientes de la envolvente de voz. La envolvente de voz sigue siendo la dueña del note-on/note-off. La de evento solo da forma al micro-evento. Un burst no corta la cola de B; un gap no libera la voz; un reset no reinicia la envolvente de voz.

#### 16.9.8 Variación de pitch y espectro

| Parámetro | Distribución | Rango | Regla |
| --- | --- | --- | --- |
| Pitch por evento | Triangular centrada | ±(1+23·SHATTER) st | Sin cuantizar a escala |
| Centro espectral | Log-normal | ±2 octavas | Se mueve con TEARING |
| Índice PM | Uniforme | 0,2–8 | Aumenta con METALLIC |
| Pan | Uniforme | ±0,7 | Se reduce con VOID |
| Duración | Log-normal | 0,5–2× nominal | Aumenta con INSTABILITY |

No se cuantiza el pitch a semitonos por defecto: una escala reconocible convierte el gesto en arpegio. La cuantización solo existe como opción de `tc_pitch_quantize`, fuera de la identidad base.

#### 16.9.9 Densidad, gaps y silencio

```text
λ = λ_stage * 2^(2*(id_density-0.5))
λ = clamp(λ, 0.5, 32)                 // eventos/s
λ_stage = 8–18/s en Fracture
Δ_ref = 1000/λ

g_n   = g_min + (g_max-g_min)*u^γ
γ     = 1.5–3.0
g_min = 5 ms, g_max = 80 ms
p_gap = 0.05 + 0.55*id_void + 0.20*id_instability

p_silence  = 0.02 + 0.40*id_void
silence_ms = 40 + 560*id_void*u
```

Un gap no es un gate cuadrado: es un corte con rampa de 0,3–2 ms de ataque y 0,5–3 ms de release. Durante el gap, los osciladores y relojes siguen corriendo; solo se muta la salida. Al volver, la fase puede estar re-alineada o no, según `id_instability`. Un silencio es de 40–600 ms, ocurre entre eventos y duckea todas las capas; `id_void` decide si la reverb sobrevive o se corta.

La densidad nunca es constante: la etapa define una base, `id_evolution` la modula lentamente y `id_instability` cambia la distribución. Si `λ>18/s` y `id_instability<0.3`, se aplica una compensación automática `σ += 0.15*(λ/18-1)` para que no suene a metralleta.

#### 16.9.10 Aceleración y desaceleración no lineal

```text
// hacia el colapso
λ(t) = λ_0 * exp(t/τ)                 // τ = 0.4–4 s
Δ_n  = Δ_0 * (1-a)^n                  // a = 0.02–0.18

// hacia el vacío
λ(t) = λ_min + (λ_0-λ_min)*exp(-t/τ)
Δ_n  = Δ_max - (Δ_max-Δ_0)*exp(-n/N)
transition = smoothstep(0.3–2.5 s)
```

`τ` se deriva de `id_collapse` y `id_evolution`: más colapso ⇒ `τ` más corto; más evolución ⇒ más lento. La transición entre ambas curvas es un `smoothstep` de 0,3–2,5 s para que no haya un salto de densidad audible como “cambio de preset”. La etapa se calcula con histéresis y dwell:

```text
stage_target = clamp(id_fracture + 0.25*(id_evolution-0.5), 0, 1)
stage_smooth = onepole(stage_target, T=0.3–2.5 s)
```

#### 16.9.11 Determinismo

- Semilla por voz y por stream (`voice_seed`, `stream_seed`).
- Nada depende de `Instant::now`, del block size ni del orden de la UI.
- El scheduler se evalúa en bloques de control, pero los eventos caen en el sample exacto.
- Dos renders con la misma semilla, parámetros y MIDI deben ser idénticos.

Streams v2: 0 DF phase, 1 DF drift, 2 DF noise, 3 CR, 4 CA, 5 PT, 6 TM chaos, 7 TM random, 8 C0, 9 C1, 10 C2, 11 C3, 12 C4, 13 scheduler, 14 A burst, 15 B tear, 16 C suction, 17 D grain, 18 E impact. `stream_seed(base,id)=splitmix32(base ^ (id*0x9E3779B9))`. El normal determinista se genera con suma de uniformes, no con `ln(0)`; si `u=0`, se reemplaza por `1/2^32`.

#### 16.9.12 Fallos del algoritmo

| Fallo | Síntoma | Corrección |
| --- | --- | --- |
| Todos los relojes en fase | LFO/wobble | Desfasar C1–C4 por stream |
| Reset sin crossfade | Click | Rampa 0,5–4 ms |
| Densidad sin refractory | Solapamiento y saturación | Refractory 6–12 ms |
| Gaps demasiado largos | Pierde el pulso | Limitar a 80 ms; silencio aparte |
| Demasiados eventos agudos | Fatiga | Damping y cupo de high-mid |
| Sin C0 | Ruido sin referencia | Grid audible en la mezcla |
| Reloj con deriva infinita | Nunca recupera | Lock y clamp de `walk` |
| Evento tarde por bloque grande | Pulsación irregular | Partir el span en el due sample |

### 16.10 Cadena, sidechain/ducking y reverb

#### 16.10.1 Orden y fórmulas

```text
voice sum → E gain → TC → Drive → Tone tilt → EQ 3 bandas → Chorus
          → Reverb → Width → Limiter → Master → clamp
```

| Etapa | Fórmula | Rango |
| --- | --- | --- |
| Drive | `pre=10^(24*chain_drive/20)`; `y=adaa_tanh(x*pre)/sqrt(pre)` | 0–1; 0 transparente |
| Tone tilt | split 700 Hz; `low=LP(x,700)`; `y=low*10^(-6*tone/20)+high*10^(+6*tone/20)` | `tone` −1..1 |
| EQ | low shelf 120 Hz Q0,707; peak 1 kHz Q0,9; high shelf 8 kHz Q0,707 | ±12 dB |
| Chorus | 2 taps/canal; base 12 ms; depth 7 ms; rate 0,05–8 Hz; L/R cuadratura | mix 0–1 |
| Reverb | FDN 8 líneas; Householder; delays 29,7–73,1 ms; `L_i=base_i*(0.4+1.6*size)`; `g_i=10^(-3L_i/(T60*fs))` | ver §16.10.3 |
| Width | `M=0.5(L+R)`; `S=0.5(L-R)*width`; `L=M+S`; `R=M-S` | 0–2 |
| Limiter | `ceiling=10^(dB/20)`; attack instantáneo; release 80 ms | ceiling −12..0 dB |
| Master | `10^(master_gain/20)`; clamp ±1 | −60..+12 dB |

La reverb v2 conserva la topología FDN de §8.2, pero su ganancia de retorno se escribe por evento: E puede cortarla, duckearla o dejarla viva. `reverb_mix` no compensa el silencio; el silencio es una función, no un fallo de mezcla.

#### 16.10.2 Matriz de sidechain/ducking

| Fuente | Destino | Profundidad | Ataque | Release | Condición |
| --- | --- | ---: | ---: | ---: | --- |
| E impacto | A/B/C/D | −18 a −30 dB | 0,5–2 ms | 80–400 ms | Siempre |
| E silencio | A/B/C/D | −30 a −60 dB | 5–40 ms | 0,3–3 s | `id_void>0.4` |
| E silencio | Reverb | −12 a −60 dB | 1–20 ms | 0,3–3 s | `id_void>0.4` |
| C succión | B/D | −6 dB | 50–200 ms | 0,5–2 s | Antes del pico |
| A burst | D | −3 dB | 1–5 ms | 40–150 ms | D activo |
| B tearing | A | −3 dB | 5–20 ms | 30–120 ms | B domina |
| TC freeze | Reverb | −6 a −12 dB | 20–100 ms | 0,5–2 s | Freeze activo |

```text
duck(t) = depth * exp(-(t-t0)/release)        // después del ataque
depth_db = target_db * id_void^1.2
```

El ducking se aplica como ganancia por evento, no como compresor de programa. La suma de ducks simultáneos se toma por el mínimo (el más profundo), no por suma, para no cancelar el gesto.

#### 16.10.3 Reverb v2

| Modo | Carácter | T60 | Size | Damping | Predelay | Mix típico |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Plate | Denso, brillante, corto | 0,8–2,5 s | 0,3–0,7 | 0,2–0,5 | 0–40 ms | 8–22 % |
| Hall | Grande, oscuro, cola | 2,5–12 s | 0,6–1,0 | 0,4–0,8 | 40–120 ms | 20–45 % |
| Gated | Corte corto, impacto | 0,3–0,6 s | 0,2–0,5 | 0,1–0,4 | 0–20 ms | 10–30 % |

Recetas:

| Uso | Reverb | Ajuste |
| --- | --- | --- |
| A / chispa | Plate | 0,8–1,2 s; mix 5–15 %; HP 300 Hz |
| B / metal | Plate/Hall | 1,5–2,5 s; mix 15–25 %; duck A −3 dB |
| C / gravedad | Hall | 4–8 s; predelay 40–120 ms; mix 30–35 %; cortar en el impacto |
| D / polvo | Hall | 6–12 s; mix 30–45 %; width 0,8–1,2 |
| E / impacto | Hall | 6 s; duckeada −12 a −30 dB; bloom 2 s |
| Void | Hall/Gated | cola cortada o −12 dB; silencio 40–600 ms |

#### 16.10.4 Gain staging y separación espectral

| Punto | Objetivo | Regla |
| --- | --- | --- |
| A pico | −18 dBFS | No dominar RMS |
| B pico | −12 dBFS | Cuidar 2–8 kHz |
| C sub | −9 dBFS | Mono <120 Hz; HP 20 Hz |
| D RMS | −24 dBFS | No tapar A/B |
| E impacto | −3 a 0 dBFS | Único pico permitido |
| Suma de voz | −9 a −6 dBFS | Antes de TC |
| TC wet | −12 a −6 dBFS | No subir dry |
| Master | −1 dBFS true peak | Limiter activo |

| Banda | Dueño | Secundario | Carve / duck |
| --- | --- | --- | --- |
| 20–60 Hz | C | E | A/B/D HP 60 Hz; E −6 dB |
| 60–250 Hz | C | B | A HP 120 Hz; E −6 dB |
| 250 Hz–2 kHz | B | D | A carve −3 dB en 800 Hz; E −9 dB |
| 2–8 kHz | B | A | D carve −4 dB en 4 kHz; A −3 dB si B domina |
| 8–20 kHz | A | D | B LP 14 kHz en Collapse; E −12 dB |

Reglas: máximo dos capas dominantes por banda; el sub nunca se modula con el resto; el high-mid tiene gaps y damping; el movimiento es por centro, no solo por ganancia; el estéreo sigue la función (A discreto, B ancho, C estrecho, D difuso, E mono en impacto).

### 16.11 Mapeo del contrato 144

#### 16.11.1 Los 11 controles de identidad

| Control | Tipo | ID | Rango | Default | Destino principal | Efecto audible | Curva | Smoothing |
| --- | --- | --- | --- | ---: | --- | --- | --- | ---: |
| **FRACTURE** | M | `id_fracture` | 0–1 | 0,00 | Etapa + A/B/C | De estable a roto | S con meseta 0,42–0,68 | 0,3–2,5 s |
| **SHATTER** | E | `id_shatter` | 0–1 | 0,00 | A / burst | Más micro-pulsos y bursts | Exponencial | 10–20 ms |
| **DENSITY** | E | `id_density` | 0–1 | 0,50 | Scheduler | Más eventos/s | Logarítmica | 50–200 ms |
| **INSTABILITY** | E | `id_instability` | 0–1 | 0,00 | C0–C4 + resets | Más jitter y pérdida de fase | Lineal con umbral 0,15 | 20–80 ms |
| **METALLIC** | E | `id_metallic` | 0–1 | 0,00 | B/texture_core | Más metal inarmónico | Exponencial | 10–30 ms |
| **SUCTION** | E | `id_suction` | 0–1 | 0,00 | C | Más reverse/implosión | Cuadrática | 20–100 ms |
| **TEARING** | E | `id_tearing` | 0–1 | 0,00 | B / PM + fase | Más desgarro espectral | Exponencial | 10–20 ms |
| **COLLAPSE** | M | `id_collapse` | 0–1 | 0,00 | TC + D | Más freeze, smear y caída | S con histéresis | 20–100 ms |
| **EVOLUTION** | M | `id_evolution` | 0–1 | 0,00 | Etapa / drift | El gesto deriva solo | Lineal lenta | 50–200 ms |
| **VOID** | M | `id_void` | 0–1 | 0,00 | E + reverb | Más silencio y espacio negativo | Cuadrática | 20–100 ms |
| **RESONANCE** | H | `id_resonance` | 0–1 | 0,00 | B/D + CR | Más cuerpo y cola modal | Logarítmica | 20–50 ms |

Los defaults preservan v0.2.1: `id_density=0.50` es neutro porque el scheduler solo existe con `id_fracture>0`; el resto en 0,00. `id_collapse` y `id_void` son macros de tiempo/espacio, no “mix”. `id_resonance` es híbrido: modula CR y la cola de B/D.

Destinos efectivos (alineados con arquitectura §7.12): `id_fracture` → etapa, presencia A/B/C, `λ` base, tilt y `p_reset`; `id_shatter` → `K`, `p_burst`, ganancia A y variación de duración; `id_density` → `λ`, `Δ_ref` y refractory; `id_instability` → `σ`, `p_reset`, drift C1–C4 y `phase_random`; `id_metallic` → `cr_material`, `cr_inharmonic`, `df_fold` y EQ high; `id_suction` → `df_sub_level`, `tc_time`, `tc_pitch_drift` y predelay; `id_tearing` → `df_fracture`, `df_fold`, `cr_resonance` y `df_drive`; `id_collapse` → `tc_amount`, `tc_freeze`, `tc_blur` y `tc_feedback`; `id_evolution` → `ca_evolution`, `tm2_rate_hz`, `tm2_depth` y etapa; `id_void` → `reverb_mix`, `tc_freeze`, `master_gain` y `pt_level`; `id_resonance` → `cr_level`, `cr_decay_s`, `cr_brightness` y `cr_excitation`.

#### 16.11.2 Clases de curva y smoothing

| Clase | Uso | Curva | Smoothing |
| --- | --- | --- | --- |
| **G** | Ganancias/niveles | lineal en dB o % | one-pole 10–20 ms |
| **P** | Pitch/detune/fase | log2, semitonos/cents | one-pole 10–20 ms |
| **F** | Frecuencia/cutoff | log2 | one-pole 15–25 ms |
| **T** | Tiempos/decay | logarítmica | one-pole 20–30 ms |
| **R** | Ratios/tiempos de reloj | logarítmica | one-pole 20 ms |
| **M** | Mezclas/morph | lineal | 15 ms |
| **E** | Enums/bools | paso | boundary de bloque; 5 ms si afecta audio |
| **S** | Scheduler/eventos | paso | sample-accurate; sin smoothing |
| **X** | Interno/global | según tabla | 5–50 ms |

#### 16.11.3 Los 133 IDs heredados y su destino v2

**Main y Performance (21).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `master_gain` | E/master | G | post-limiter |
| `master_width` | E/C/D | G | M/S |
| `limiter_on` | E/master | E | bypass 5 ms |
| `limiter_ceiling_db` | E/master | G | ceiling |
| `voice_mode` | GLOBAL | E | poly/mono/legato |
| `voice_count` | GLOBAL | E | 1–16 |
| `glide_ms` | GLOBAL | T | pitch glide |
| `pitch_bend_range` | GLOBAL | P | ±st |
| `tuning_ref_hz` | GLOBAL | F | f_ref |
| `key_track` | B/C | R | bias CR/timbre |
| `velocity_sens` | A/E | G | amplitud/brillo |
| `aftertouch_vca` | E | G | `amp*=1+v*p` |
| `aftertouch_resonance` | B | G | `cr_res+=v*p` |
| `aftertouch_collapse` | D | G | `amount+=v*p` |
| `modwheel_collapse` | D | G | `amount+=v*mw` |
| `macro_fracture` | A/C legacy | G | offset |
| `macro_resonance` | B/D legacy | G | offset |
| `macro_atmosphere` | D legacy | G | offset |
| `macro_collapse` | D legacy | G | offset |
| `macro_motion` | scheduler legacy | G | offset |
| `macro_tone` | chain | G | offset |

**Digital Fracture (15).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `df_on` | A source | E | bypass |
| `df_level` | A source | G | gain |
| `df_pitch` | A/B | P | st |
| `df_fine` | A/B | P | ct |
| `df_wave` | A source | E | 0–5 |
| `df_pulse_width` | A source | M | duty |
| `df_fracture` | A texture | M | color, no scheduler |
| `df_fold` | B | M | wavefold |
| `df_detune` | A/B | P | ct |
| `df_phase` | A | P | offset |
| `df_sub_level` | C | G | gain |
| `df_sub_octave` | C | E | 1/2 |
| `df_noise_level` | A/C | G | gain |
| `df_noise_color` | A/C | E | white/pink |
| `df_drive` | B | G | ADAA |

**Cinematic Resonance (14).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `cr_on` | B | E | bypass |
| `cr_level` | B | G | gain |
| `cr_pitch` | B | P | st |
| `cr_material` | B | E | 5 tablas |
| `cr_decay_s` | B/D | T | T60 |
| `cr_damping` | B | G | decay por modo |
| `cr_brightness` | B | G | pendiente |
| `cr_inharmonic` | B | R | 0–1 |
| `cr_excitation` | B | G | ganancia |
| `cr_bow` | B | G | ruido friccionado |
| `cr_stretch` | B | R | serie |
| `cr_spread` | B | M | pan |
| `cr_resonance` | B | G | fb≤0,40 |
| `cr_key_track` | B | R | tracking |

**Cosmic Atmosphere (13).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `ca_on` | D | E | bypass |
| `ca_level` | D | G | gain |
| `ca_pitch` | D | P | st |
| `ca_detune` | D | P | ct |
| `ca_voices` | D | E | 1–4 |
| `ca_formant` | D | F | A/E/I/O/U |
| `ca_air` | D | G | HP noise |
| `ca_noise` | D | G | white/pink |
| `ca_evolution` | D | T | drift |
| `ca_spread` | D | M | pan |
| `ca_choir` | D | M | formantes |
| `ca_octave_mix` | D | M | +1 oct |
| `ca_phase` | D | P | offset |

**Procedural Transient (9).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `pt_on` | A/E | E | bypass |
| `pt_level` | A/E | G | gain |
| `pt_character` | A/E | E | 0–4 |
| `pt_decay_ms` | A/E | T | T60 |
| `pt_tone` | A | F | `fc=200*(60)^tone` |
| `pt_velocity` | A/E | G | amplitud/brillo |
| `pt_random` | A | R | jitter determinista |
| `pt_resonator_send` | B | G | send |
| `pt_direct_send` | A/E | G | send |

**Temporal Modulation (18).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `tm_on` | legacy mod | E | bypass |
| `tm_rate_hz` | scheduler/legacy | F | free-run |
| `tm_sync` | scheduler | E | sync |
| `tm_division` | scheduler | E | tabla |
| `tm_shape` | legacy mod | E | 0–5 |
| `tm_phase` | legacy mod | P | offset |
| `tm_pitch_depth` | A/B | G | ±2 st |
| `tm_cutoff_depth` | B | G | ±4 oct |
| `tm_resonance_depth` | B | G | suma CR |
| `tm_pan_depth` | A/D | G | ±1 |
| `tm_collapse_depth` | D | G | suma amount |
| `tm_chaos` | scheduler | G | inestabilidad |
| `tm_step_count` | scheduler | E | 1–16 |
| `tm_step_smooth` | scheduler | M | hold→rampa |
| `tm_per_voice` | scheduler | E | offset por voz |
| `tm2_rate_hz` | D | F | drift |
| `tm2_shape` | D | E | 0–5 |
| `tm2_depth` | D | G | profundidad |

**Temporal Collapse (15).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `tc_on` | D/TC | E | bypass |
| `tc_amount` | D/TC | G | intensidad |
| `tc_freeze` | D/TC | E | freeze |
| `tc_freeze_amount` | D/TC | G | 0–1 |
| `tc_time` | D/TC | T | 5–500 ms |
| `tc_feedback` | D/TC | G | ≤0,95 |
| `tc_diffusion` | D/TC | M | allpass |
| `tc_damping` | D/TC | G | LP |
| `tc_pitch_drift` | D/TC | P | ±6 % |
| `tc_pitch_quantize` | D/TC | E | 0–3 |
| `tc_pulse_division` | E/scheduler | E | tabla |
| `tc_pulse_depth` | E/scheduler | M | gate heredado |
| `tc_blur` | D/TC | M | blur |
| `tc_mix` | D/TC | M | routing |
| `tc_routing` | D/TC | E | 0–2 |

**Chain (17).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `chain_drive` | B/E | G | ADAA |
| `chain_tone` | chain | G | tilt |
| `chain_eq_low_db` | chain | G | shelf |
| `chain_eq_mid_db` | chain | G | peak |
| `chain_eq_high_db` | chain | G | shelf |
| `chorus_on` | chain | E | bypass |
| `chorus_rate` | chain | F | 0,05–8 Hz |
| `chorus_depth` | chain | G | 0–7 ms |
| `chorus_mix` | chain | M | mix |
| `reverb_on` | E/chain | E | bypass |
| `reverb_mode` | chain | E | Plate/Hall/Gated |
| `reverb_size` | chain | R | delays |
| `reverb_decay_s` | chain | T | T60 |
| `reverb_damping` | chain | G | LP |
| `reverb_predelay_ms` | chain | T | 0–200 ms |
| `reverb_mix` | E/chain | M | mix |
| `reverb_width` | chain | M | M/S wet |

**Advanced (11).**

| ID | Capa/motor v2 | Clase | Nota |
| --- | --- | --- | --- |
| `oversample` | RT | E | 1×/2×/4× |
| `quality` | RT | E | Draft/Normal/High |
| `rng_seed` | RNG | E | semilla |
| `resonator_modes` | B | E | 4–16 |
| `smoothing_ms` | RT | T | 1–100 ms |
| `dc_block_on` | RT | E | bypass |
| `phase_random` | A | M | fase inicial |
| `voice_steal_mode` | GLOBAL | E | 0–2 |
| `mono_retrigger` | GLOBAL | E | mono |
| `midi_channel` | GLOBAL | E | 0–16 |
| `osc_drift` | A/B | G | ±15 cents |

#### 16.11.4 Validación del contrato

| Grupo | IDs | Total |
| --- | ---: | ---: |
| Main y Performance | 21 | 21 |
| Digital Fracture | 15 | 36 |
| Cinematic Resonance | 14 | 50 |
| Cosmic Atmosphere | 13 | 63 |
| Procedural Transient | 9 | 72 |
| Temporal Modulation | 18 | 90 |
| Temporal Collapse | 15 | 105 |
| Chain | 17 | 122 |
| Advanced | 11 | 133 |
| Identidad v2 | 11 | **144** |

`parameter_contract.rs` debe verificar: 144 IDs únicos; 11 `id_*` con default `id_density=0.50` y el resto 0,00; ningún ID heredado renombrado; ningún rango/default cambiado; los 11 nuevos al final del orden estable. Un fallo de conteo, unicidad o rango rompe el build.

#### 16.11.5 Curvas, RNG, anti-aliasing, oversampling y RT safety

- **Curvas y smoothing:** cada ID usa una clase de §16.11.2. Las ganancias se suavizan 10–20 ms; los tiempos 20–30 ms; las frecuencias en log2 15–25 ms; los enums hacen snap en boundary con crossfade de 5 ms si afectan audio; el scheduler no se suaviza porque es sample-accurate.
- **RNG:** semilla por voz `rng_seed^(note<<8)^(channel<<16)^seq`; streams 0–18 de §16.9.11; normal determinista por suma de uniformes; sin `Instant::now`, direcciones de memoria ni orden de UI. Cambiar `rng_seed` solo afecta notas nuevas.
- **Anti-aliasing:** PolyBLEP en DF; FM/PM a 2×/4× con índice limitado; parciales additivos solo si `f<0,45*fs_i`; modos sobre Nyquist apagados (no reflejados); wavefold y drive con ADAA; grano con ventana Hann; freeze STFT con ventana y hop; limiter/drive de chain con ADAA.
- **Oversampling selectivo:** 1×/2×/4× solo en texture_core/A/B/C; D/E/TC/chain a `fs`. Decimador FIR Kaiser único al bus; 2× 201 taps, 4× 401 taps; latencia 50 samples base; cambio en boundary con crossfade 10 ms. `quality` no cambia `oversample`.
- **RT safety:** arrays fijos (`MAX_CLOCKS=5`, `MAX_SCHED_EVENTS=256`, `MAX_GRAINS=8`, `MAX_PARTIALS=24/32`), cero alloc/locks/I/O, cero `Vec`/`String`, cola con drop de menor prioridad, NaN/denormal guards por etapa, clamping de feedback y frecuencia, y límites de CPU de §11.1.

### 16.12 Tests DSP v2 y criterios de aceptación

Los tests canónicos de capas A–E y stutter irregular están en §12.5; los gates en §12.6. Esta sección fija el **fixture** y el protocolo para que los resultados sean comparables.

#### 16.12.1 Fixtures

| ID | Estímulo | Duración | Qué evalúa |
| --- | --- | --- | --- |
| **F1** | Impacto C2, vel 110 | 8 s | Ataque, sub, silencio, cola |
| **F2** | Acorde C2+G2+C3 sostenido, barrido `id_fracture` 0→1→0 | 24 s | Etapas, transiciones, fatiga |
| **F3** | Pulso C2 a 120 BPM, 8 compases | 16 s | Stutter, grid, musicalidad |
| **F4** | Freeze/colapso sobre acorde | 12 s | Congelamiento, recuperación |
| **F5** | Solo E/silencio tras impacto | 6 s | Espacio negativo, reverb |
| **F6** | Acorde de 16 voces | 8 s | Máscara, estéreo, mono |
| **F7** | Versión mono de F2 | 24 s | Compatibilidad mono |
| **F8** | Sesión de fatiga de 30 min | 30 min | Dureza, 4–8 kHz, repetitividad |

Cada fixture se renderiza con la misma semilla, MIDI y ganancia para v0.2.1 y v2. No se normaliza a mano entre versiones; se mide LUFS y se aplica la misma ganancia de comparación.

#### 16.12.2 Métricas de stutter irregular

| Métrica | Fórmula / método | Objetivo | Rechazo |
| --- | --- | --- | --- |
| IOI CV | `σ(IOI)/μ(IOI)` | 0,25–0,70 | <0,15 o >0,95 |
| Allan deviation | Desviación de diferencias de IOI | 5–40 ms | >60 ms |
| Lag-1 autocorr. | `corr(IOI_n,IOI_n+1)` | −0,2 a 0,3 | >0,5 |
| Densidad | Eventos/s en ventanas de 1 s | 6–18/s en Fracture | >32/s sostenido |
| Gap ratio | `sum(gaps)/duración` | 8–35 % | <3 % |
| Reset rate | Resets/s | 0,5–6/s | >10/s |
| Refractory | Mínimo IOI | 6–12 ms | <5 ms |
| Silencio | % del gesto | 5–30 % en Void | <2 % |
| Sub 20–60 Hz | FFT | −6 a −18 dB rel. | >−3 dB o <−24 dB |
| Inharmonicidad | Parciales no enteros/total | >0,35 en B | <0,15 |
| Crest B | Pico/RMS | 6–14 dB | <4 dB |
| Centro | FFT | 2–8 kHz en Fracture | >10 kHz sostenido |
| Correlación mono | Medidor | >−0,2; sub >0,8 | <−0,5 |
| LUFS | Medidor | −20 a −14 | >−10 |
| True peak | Medidor | ≤−1 dBFS | >0 dBFS |
| Fatiga 4–8 kHz | Espectro | −6 a −12 dB rel. | >−3 dB constante |

Procedimiento: detectar onsets con envolvente de energía y umbral −30 dBFS; exportar tiempos; calcular IOI, CV, histograma y autocorrelación; comparar el histograma con una log-normal (un pico estrecho es grilla); escuchar el segmento de CV más alto y el más bajo.

#### 16.12.3 Criterios perceptuales

| Criterio | Pregunta | Aprobación |
| --- | --- | --- |
| Identidad | ¿Se reconoce Fracture sin ver la UI? | ≥70 % de oyentes |
| Tiempo | ¿Describe el gesto como tiempo, no textura? | ≥70 % |
| Capas | ¿Puede nombrar al menos 3 de las 5 funciones? | ≥60 % |
| No genérico | ¿Lo describe como “glitch genérico”? | ≤30 % |
| Preferencia | ¿Prefiere v2 sobre v0.2.1? | ≥60 % |
| Musicalidad | ¿Lo usaría en una escena sin pedir otro sonido? | ≥50 % |
| Fatiga | ¿Puede escuchar 30 min sin dureza? | ≥70 % |
| Contraste | ¿El silencio se siente intencional? | ≥70 % |

#### 16.12.4 Rechazo automático

Se rechaza v2 si: el oyente solo puede describirlo como “ruido” o “glitch”; el stutter se reconoce como 1/16; el sub no se siente o no baja de pitch; el silencio no existe o la reverb lo llena; el metal suena a bitcrusher; la densidad es constante; el gesto no cambia en 20 s; el mono se hunde más de 3 dB; la fatiga aparece antes de 10 min; o el freeze no se recupera.

### 16.13 RT safety e implementación

#### 16.13.1 Reglas absolutas

1. `process` no asigna, no toma locks, no hace I/O, no usa `Vec`/`String`, no llama `Instant::now`.
2. Toda memoria se reserva en `prepare`: buffers de grano, colas, FFT, bancos, delays, allpass y tablas.
3. El scheduler usa una cola fija de 256 eventos; si se llena, descarta el de menor prioridad y marca telemetría.
4. Cada etapa tiene `reset()` y `tail_active()`; un fallo no detiene el resto.
5. Los buffers de audio tienen `len>=frames`; `frames<=2048`; bloques mayores se subdividen sin realloc.
6. Los parámetros host llegan por bloque y se suavizan; la modulación interna se interpola a control-rate.
7. Los eventos se aplican antes del span que empieza en su sample; un evento tarde no viaja al pasado.
8. El cambio de `oversample` se hace en boundary con crossfade 10 ms y reset de decimador; la latencia se reporta.
9. NaN/Inf: reset de la etapa, salida 0, `nan_events++`; denormals: flush a 0.
10. El limiter y el clamp final son seguridad, no creatividad; el ceiling es −1 dBFS.

#### 16.13.2 Determinismo y block size

```text
voice_seed = rng_seed ^ (note<<8) ^ (channel<<16) ^ seq
stream_seed(base,id) = splitmix32(base ^ (id*0x9E3779B9))
```

Dos renders con la misma semilla, parámetros, MIDI y sample rate deben ser idénticos. El resultado no debe cambiar con block size 1, 32, 64, 512 o 2048. El scheduler se evalúa por sample base; la UI no escribe estado de audio directamente.

#### 16.13.3 Degradación

| Fallo | Respuesta |
| --- | --- |
| Cola llena | Drop de menor prioridad; `sched_dropped++` |
| Reloj desincronizado | Re-seed del stream; `clock_resyncs++` |
| Freeze >8 s | Recuperación forzada; `freeze_resets++` |
| Q inestable | Modo apagado; no se refleja |
| Feedback alto | Clamp; `stability_events++` |
| NaN | Reset de etapa; salida 0 |
| CPU alta | `quality`/`voice_count`/`oversample`; nunca cambiar pitch/timing |

### 16.14 Migración, originalidad y anti-targets

#### 16.14.1 Contrato y presets

- Total **144 IDs**: 133 heredados + 11 `id_*`; los nuevos van al final.
- Defaults de compatibilidad: `id_density=0.50`; el resto 0,00.
- Un preset v1 carga con los `id_*` en default y suena como v0.2.1; la migración a identidad es explícita, no automática.
- Schema 2 para presets de identidad; `identity_version=1`; los valores se guardan nativos, no normalizados.
- No se renombra ni se reutiliza ningún ID. Un parámetro obsoleto se mantiene hidden/deprecated o se elimina solo con bump de schema y migración.

#### 16.14.2 Originalidad

- Sin samples, sin IRs, sin wavetables grabadas, sin audio embebido.
- Sin melodías, riffs, leitmotifs ni citas de la referencia.
- Sin nombres de películas, artistas, compositores o marcas.
- Sin extractos de la referencia en presets, demos o tests distribuidos.
- Nombres de capas, presets y gestos son originales.

#### 16.14.3 Anti-targets

| Anti-target | Cómo se detecta | Reemplazo v2 |
| --- | --- | --- |
| Arpegiador | Pitch cuantizado, IOI exacto | Pitch libre, IOI log-normal |
| Gate cuadrado | Envolvente rectangular | Rampas 0,3–3 ms, gaps asimétricos |
| Machine-gun | Eventos idénticos | Variación de pitch/pan/duración + refractory |
| Bitcrusher | Espejos espectrales estables | Phase reset + tearing, sin reducir sample rate |
| Dubstep | LFO periódico 2–8 Hz | Pitch dive no lineal y formantes |
| Glitch genérico | Repeticiones de buffer | Scheduler multi-reloj con pérdida/recuperación |
| Braam | Acorde estático | Sub drop + tearing + implosión + silencio |
| Reverb wash | Cola constante | Ducking, corte y VOID |

La identidad no se define por un molde genérico ni por copiar una referencia: se define por las relaciones perceptuales A–E, por el contraste y por el tiempo que se pierde y se recupera.

### 16.15 Trazabilidad v2

| Fuente | Uso |
| --- | --- |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §2 | Capas A–E, presencia por etapa, interacción |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §3–§6 | Escalas, relojes, scheduler, bursts, resets, envelopes |
| `TEMPORAL_FRACTURE_SONIC_IDENTITY.md` §7 | 11 controles, prioridad, migración 144 |
| `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` §1–§6 | Cadena, recetas A–E, ducking, reverb |
| `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` §7 | Curvas de los 11 controles |
| `TEMPORAL_FRACTURE_SOUND_DESIGN_REFERENCE.md` §9–§10 | Métricas, fixtures, detección de modo genérico |
| `TEMPORAL_FRACTURE_ARCHITECTURE.md` §7 | 133 IDs heredados, rangos, defaults, motores |
| `TEMPORAL_FRACTURE_ARCHITECTURE.md` §8–§9 | Interfaces, RT safety |

Este documento no autoriza cambios de código: es la referencia para implementar v2. Cualquier divergencia entre §16 y las fuentes autoritativas se resuelve a favor de las fuentes y se corrige aquí antes de tocar el plugin.
