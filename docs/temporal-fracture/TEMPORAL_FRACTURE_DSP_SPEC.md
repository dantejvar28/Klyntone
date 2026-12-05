# Fracture — Especificación DSP

**Producto:** Klyntone Fracture  
**Documento:** especificación DSP implementable, previa a código  
**Versión de parámetros:** 1 (133 IDs estables)  
**Fuente autoritativa:** `docs/temporal-fracture/TEMPORAL_FRACTURE_ARCHITECTURE.md` (§3, §5, §6, §7, §8, §9)  
**Ámbito:** hilo de audio del plugin VST3. UI, presets y empaquetado quedan fuera salvo donde el DSP los necesita.

## 0. Contrato

Este documento describe cómo suena y cómo se implementa Fracture. **No cambia el contrato de §7**: los 133 IDs, rangos, defaults, unidades, categorías y motores quedan intactos. Si una fórmula necesita un parámetro inexistente, se resuelve con una constante de diseño o se propone como parámetro futuro en §14.3, fuera del conteo de 133.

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
| `CONTROL_BLOCK` | 16 | frames base entre `ModFrame` |
| `MAX_OVERSAMPLE` | 4 | 1×, 2×, 4× |
| `DENORMAL_EPS` | `1e-20` | flush |
| `VOICE_SUM_GAIN` | `0.25` | suma de 16 voces |
| `SAFETY_CLAMP` | `±1.0` | clamp final post-master |

| Dominio | Rate | Contenido |
| --- | --- | --- |
| Base | `fs` (44.1/48/96/192 kHz) | transporte, control, TC, chain, limiter |
| Oversampleado | `fs_i = fs*OS` | DF, CR, CA, PT, envelopes, SVF, PolyBLEP |
| Control | `fs/16` | LFOs, step, chaos, macros, MPE suavizado |
| Eventos | sample base exacto | note-on/off, bend, pressure, sustain |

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

En `df_wave=5`, la base también es saw y `a=max(a,0.2)`. **FM/PM:** la fase warp y el self-PM cubren la fase discontinua del contrato. Un par FM de dos operadores con ratio e índice no existe en los 133; se propone en §14.3, sin simularlo con parámetros existentes.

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

No hay ADSR en los 133. Se deriva de parámetros existentes:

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

---

## 10. Mapeo de parámetros

Cada ID de §7 aparece abajo con su fórmula/comportamiento; rangos/defaults quedan en la arquitectura. Los IDs y enums no se renombran.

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

Aprobación: ningún test de estabilidad produce NaN/Inf ni crecimiento de memoria; los tests de CPU corren en release y se comparan con §13.1; toda tolerancia usa la misma ventana y rate.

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

### 14.2 Degradación segura

Si CR no puede mantener Q, el modo se apaga; no se refleja. Si TC detecta energía creciente 200 ms, baja `fb` 10 % y marca `stability_events`; no corta. Si el limiter recibe NaN, resetea su envelope y aplica 0 un bloque. Cada etapa tiene guard y reset propios: el fallo de un motor no detiene el resto.

### 14.3 Parámetros futuros (no cuentan en 133)

| ID futuro | Motivo | Alternativa v1 |
| --- | --- | --- |
| `df_fm_amount` | FM real de dos operadores; hoy solo self-PM/fracture | §2.4 |
| `df_fm_ratio` | ratio del operador FM | §2.4 |
| `env_attack_ms` | ataque de amp envelope independiente | §9.2 derivado |
| `env_release_ms` | release independiente | §9.2 derivado |
| `cr_mode_slope` | pendiente de decay por modo independiente de damping | §3.3 |
| `tc_recovery_s` | recuperación de la máquina de estados | §7.2 derivado de `tc_time` |

Si se adoptan, van al final de §7 con IDs nuevos, defaults propios y bump de schema. Nunca se reutiliza un ID.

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
| §7 IDs/rangos/defaults | §10 |
| §8 interfaces | §13 |
| §9 RT safety | §1, §14 |
| §13 CPU/alias/clicks/DC | §11, §12 |

Orden sugerido (WP3–WP8): (1) §1 primitivas + tests de pitch/PolyBLEP/SVF; (2) §2 DF + alias/THD; (3) §3 CR + T60/estabilidad; (4) §4 CA y §5 PT; (5) §6 TM + timing; (6) §7 TC + freeze/feedback; (7) §8 Chain + limiter/DC; (8) §9 voz/MPE + stealing; (9) §12 matriz y §11 benchmarks.

Cada paso debe compilar `cargo test --release` y no agregar allocations en `process`. Este documento no autoriza cambios de código: es la referencia para implementarlos.
