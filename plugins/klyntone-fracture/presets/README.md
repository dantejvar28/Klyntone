# Fracture presets

The preset bank is part of the product contract:

- **Schema:** `klyntone.fracture.presets`
- **Version:** 2
- **Value format:** native parameter values, not normalized values
- **Read-only in v2:** the host project state stores user edits; there is no
  user bank or sample editor.

Fracture never reads audio files at runtime or from presets. The bank is data
for parameters only.

## Factory bank

`presets/presets.json` is embedded at compile time (`src/presets.rs::bank()`)
and exposes `Init` plus the thirteen sound-design presets. `Init` is the
factory state (§4.1 of the preset spec) and is not counted as one of the
thirteen design presets. Every preset serializes all 144 native IDs so a future default
change cannot alter a historical preset.

| # | Preset | Category | Gesture | Mix |
| --- | --- | --- | --- | --- |
| — | Init | Hybrid | factory reset | neutral defaults |
| 1 | Temporal Shatter | Impact | rotura, metal, caída y hueco | A/B/C |
| 2 | Instability Drift | Noir | presión y hesitación | A/C |
| 3 | Shear Line | Pulse | pulso estirado sin grilla | A/B |
| 4 | Torn Steel | Glass | metal bajo tensión | B |
| 5 | Gravity Well | Drone | sub drop e implosión | C/D |
| 6 | Ash Bloom | Cosmic | polvo, freeze y memoria | D/E |
| 7 | Signal Void | Collapse | silencio con forma | D/E |
| 8 | Iron Choir | Hybrid | metal y coro congelado | B/D |
| 9 | Collapse Cascade | Drone | pérdida de tiempo acumulada | C/D/E |
| 10 | Black Horizon | Impact | sub, metal, coro congelado y silencio | C/D/E |
| 11 | Saw Tear | Glass | sierra metálica desgarrada | A/B |
| 12 | Razor Shard | Glass | esquirla resonante y cortante | B |
| 13 | Saw Tear Hybrid | Hybrid | sierra y resonadores medios | A/B |

All six macros are `0.5` in the factory bank; the tables below are the sound
actually heard on load. The envelope uses the eight categories from §1.3, in
schema order, and never references artists, films or external material.

## Validation

`presets/validate.py` parses the frozen `PARAM_SPECS` manifest directly from
`src/params.rs` and checks the bank against it:

- schema, version, `value_format: "native"`, engine and category order;
- exactly `Init` + 13 presets, unique names, descriptions, tags and categories;
- exactly 144 IDs per preset, no unknown or missing IDs;
- native JSON types (bool/int/float), ranges, enum domains and special limits;
- `Init` equal to the contract defaults and factory macros neutral;
- duplicate resolved values, optional `macros`/`values` agreement;
- coherence rules COH-001..COH-016 and macro extremes MAC-003..MAC-006;
- no audio/sample files (`.wav`, `.aif`, `.flac`, `.sfz`, `.sf2`, `.mid`, …).

```bash
python3 presets/validate.py
# OK: 14 presets (Init + 13), 144 IDs each, 8 categories, no audio assets
```

`tests/preset_schema.rs` and `tests/preset_render.rs` cover the same contract in
Rust. The render test applies each preset through `apply_preset`, renders ten
seconds of stereo audio at 48 kHz with a repeated chord gesture, and requires
finite samples, non-silence and a peak of at most −0.5 dBFS. Measured on the
current bank (release build, ceiling −1 dBFS):

| Preset | Peak | RMS | LUFS-I | True peak |
| --- | --- | --- | --- | --- |
| Temporal Shatter | -11.00 dBFS | -20.42 dBFS | -17.4 | -10.9 |
| Instability Drift | -8.14 dBFS | -20.23 dBFS | -17.9 | -8.1 |
| Shear Line | -8.63 dBFS | -20.62 dBFS | -17.8 | -8.6 |
| Torn Steel | -12.16 dBFS | -21.85 dBFS | -18.0 | -12.1 |
| Gravity Well | -8.30 dBFS | -16.40 dBFS | -17.5 | -8.2 |
| Ash Bloom | -7.00 dBFS | -19.21 dBFS | -17.3 | -7.0 |
| Signal Void | -6.79 dBFS | -20.20 dBFS | -18.0 | -6.8 |
| Iron Choir | -10.94 dBFS | -20.66 dBFS | -17.9 | -10.9 |
| Collapse Cascade | -8.10 dBFS | -18.67 dBFS | -17.2 | -8.1 |
| Black Horizon | -10.50 dBFS | -18.75 dBFS | -17.6 | -10.2 |
| Saw Tear | -13.20 dBFS | -22.35 dBFS | -18.0 | -12.3 |
| Razor Shard | -15.40 dBFS | -22.77 dBFS | -18.0 | -14.3 |
| Saw Tear Hybrid | -14.10 dBFS | -22.18 dBFS | -18.0 | -13.6 |


All thirteen presets stay below the −0.5 dBFS test ceiling and below the −1 dBFS limiter ceiling. `master_gain`
is calibrated per preset to a **−18 LUFS** target; the resulting **0.8 LU
spread** is inside the 3 LU target. That is pure gain staging, not
hidden compression; see `/tmp/opencode/fracture-presets/metrics.csv` for the
measured table.


## Parser contract

The loader is deliberately tolerant while the bank is being authored:

- unknown parameter IDs are preserved but ignored by the applier;
- missing IDs leave the current parameter value (factory default) untouched;
- JSON booleans map to `1.0`/`0.0`, numbers and numeric strings to `f32`;
- `null`, arrays and objects are skipped instead of failing the whole bank;
- a foreign `schema`, `version` or `value_format` rejects the bank;
- duplicate preset names reject the bank;
- an optional `macros` block must contain the six macro IDs and agree with
  `values`.

`apply_native_values` resolves each ID through `ParamPtr`, converts the native
value with `preview_normalized`, clamps to `0..1` and ignores non-finite
values. The applier runs on the UI/load thread, never on the audio thread.

## Frozen parameter IDs

The 144 IDs below are the v2 contract (architecture §7.2–§7.10). Their type,
range, default, unit, category and consuming engine are frozen after gate M1.
Counts by group: Main 21, Digital Fracture 15, Cinematic Resonance 14,
Cosmic Atmosphere 13, Procedural Transient 9, Temporal Modulation 18,
Temporal Collapse 15, Chain 17, Advanced 11, Identity 11.

### Main / Performance (21)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `master_gain` | Master | F32 | -60..12 | -6 | dB | Main | CHAIN |
| `master_width` | Width | F32 | 0..2 | 1 | ratio | Main | CHAIN |
| `limiter_on` | Limiter | Bool | 0..1 | true | bool | Main | CHAIN |
| `limiter_ceiling_db` | Ceiling | F32 | -12..0 | -1 | dB | Main | CHAIN |
| `voice_mode` | Voice Mode | I32 enum | 0..2 | 0 | enum | Main | GLOBAL |
| `voice_count` | Voices | I32 | 1..16 | 16 | voices | Main | GLOBAL |
| `glide_ms` | Glide | F32 | 0..2000 | 0 | ms | Main | GLOBAL |
| `pitch_bend_range` | Bend Range | F32 | 0..24 | 2 | st | Main | GLOBAL |
| `tuning_ref_hz` | Tuning | F32 | 415..465 | 440 | Hz | Main | GLOBAL |
| `key_track` | Key Track | F32 | 0..1 | 0.5 | % | Performance | GLOBAL |
| `velocity_sens` | Velocity | F32 | 0..1 | 0.65 | % | Performance | GLOBAL |
| `aftertouch_vca` | AT → VCA | F32 | 0..1 | 0.2 | % | Performance | GLOBAL |
| `aftertouch_resonance` | AT → Reso | F32 | 0..1 | 0.35 | % | Performance | CR |
| `aftertouch_collapse` | AT → Collapse | F32 | 0..1 | 0 | % | Performance | TC |
| `modwheel_collapse` | MW → Collapse | F32 | 0..1 | 0 | % | Performance | TC |
| `macro_fracture` | Macro Fracture | F32 | 0..1 | 0.5 | % | Main | DF |
| `macro_resonance` | Macro Resonance | F32 | 0..1 | 0.5 | % | Main | CR |
| `macro_atmosphere` | Macro Atmosphere | F32 | 0..1 | 0.5 | % | Main | CA |
| `macro_collapse` | Macro Collapse | F32 | 0..1 | 0.5 | % | Main | TC |
| `macro_motion` | Macro Motion | F32 | 0..1 | 0.5 | % | Main | TM |
| `macro_tone` | Macro Tone | F32 | 0..1 | 0.5 | % | Main | CHAIN |

### Digital Fracture (15)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `df_on` | DF On | Bool | 0..1 | true | bool | Synthesis | DF |
| `df_level` | DF Level | F32 | 0..1 | 0.7 | % | Synthesis | DF |
| `df_pitch` | DF Pitch | F32 | -24..24 | 0 | st | Synthesis | DF |
| `df_fine` | DF Fine | F32 | -100..100 | 0 | ct | Synthesis | DF |
| `df_wave` | DF Wave | I32 enum | 0..5 | 0 | enum | Synthesis | DF |
| `df_pulse_width` | DF Width | F32 | 0.05..0.95 | 0.5 | % | Synthesis | DF |
| `df_fracture` | Fracture | F32 | 0..1 | 0.15 | % | Synthesis | DF |
| `df_fold` | Fold | F32 | 0..1 | 0 | % | Synthesis | DF |
| `df_detune` | DF Detune | F32 | 0..50 | 7 | ct | Synthesis | DF |
| `df_phase` | DF Phase | F32 | 0..1 | 0 | % | Synthesis | DF |
| `df_sub_level` | Sub | F32 | 0..1 | 0 | % | Synthesis | DF |
| `df_sub_octave` | Sub Oct | I32 | 1..2 | 1 | oct | Synthesis | DF |
| `df_noise_level` | DF Noise | F32 | 0..1 | 0 | % | Synthesis | DF |
| `df_noise_color` | Noise Color | I32 enum | 0..1 | 0 | enum | Synthesis | DF |
| `df_drive` | DF Drive | F32 | 0..1 | 0.2 | % | Synthesis | DF |

### Cinematic Resonance (14)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `cr_on` | CR On | Bool | 0..1 | true | bool | Synthesis | CR |
| `cr_level` | CR Level | F32 | 0..1 | 0.5 | % | Synthesis | CR |
| `cr_pitch` | CR Pitch | F32 | -24..24 | 0 | st | Synthesis | CR |
| `cr_material` | Material | I32 enum | 0..4 | 0 | enum | Synthesis | CR |
| `cr_decay_s` | Decay | F32 | 0.05..20 | 3 | s | Synthesis | CR |
| `cr_damping` | Damping | F32 | 0..1 | 0.35 | % | Synthesis | CR |
| `cr_brightness` | Brightness | F32 | 0..1 | 0.5 | % | Synthesis | CR |
| `cr_inharmonic` | Inharmonic | F32 | 0..1 | 0.25 | % | Synthesis | CR |
| `cr_excitation` | Excitation | F32 | 0..1 | 0.6 | % | Synthesis | CR |
| `cr_bow` | Bow | F32 | 0..1 | 0 | % | Synthesis | CR |
| `cr_stretch` | Stretch | F32 | 0.5..2.0 | 1 | ratio | Synthesis | CR |
| `cr_spread` | Spread | F32 | 0..1 | 0.5 | % | Synthesis | CR |
| `cr_resonance` | Resonance | F32 | 0..1 | 0.5 | % | Synthesis | CR |
| `cr_key_track` | CR Key Track | F32 | 0..1 | 0.7 | % | Synthesis | CR |

### Cosmic Atmosphere (13)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ca_on` | CA On | Bool | 0..1 | true | bool | Synthesis | CA |
| `ca_level` | CA Level | F32 | 0..1 | 0.2 | % | Synthesis | CA |
| `ca_pitch` | CA Pitch | F32 | -24..24 | 0 | st | Synthesis | CA |
| `ca_detune` | CA Detune | F32 | 0..50 | 12 | ct | Synthesis | CA |
| `ca_voices` | Air Voices | I32 | 1..4 | 2 | voices | Synthesis | CA |
| `ca_formant` | Formant | F32 | 0..1 | 0.3 | % | Synthesis | CA |
| `ca_air` | Air | F32 | 0..1 | 0.5 | % | Synthesis | CA |
| `ca_noise` | CA Noise | F32 | 0..1 | 0.2 | % | Synthesis | CA |
| `ca_evolution` | Evolution | F32 | 0..1 | 0.3 | % | Synthesis | CA |
| `ca_spread` | CA Spread | F32 | 0..1 | 0.6 | % | Synthesis | CA |
| `ca_choir` | Choir | F32 | 0..1 | 0 | % | Synthesis | CA |
| `ca_octave_mix` | Octave | F32 | 0..1 | 0 | % | Synthesis | CA |
| `ca_phase` | CA Phase | F32 | 0..1 | 0 | % | Synthesis | CA |

### Procedural Transient (9)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `pt_on` | PT On | Bool | 0..1 | true | bool | Synthesis | PT |
| `pt_level` | PT Level | F32 | 0..1 | 0.4 | % | Synthesis | PT |
| `pt_character` | Character | I32 enum | 0..4 | 0 | enum | Synthesis | PT |
| `pt_decay_ms` | PT Decay | F32 | 1..2000 | 180 | ms | Synthesis | PT |
| `pt_tone` | PT Tone | F32 | 0..1 | 0.5 | % | Synthesis | PT |
| `pt_velocity` | PT Velocity | F32 | 0..1 | 0.6 | % | Synthesis | PT |
| `pt_random` | PT Random | F32 | 0..1 | 0.1 | % | Synthesis | PT |
| `pt_resonator_send` | PT → CR | F32 | 0..1 | 0.7 | % | Synthesis | PT |
| `pt_direct_send` | PT Direct | F32 | 0..1 | 0.3 | % | Synthesis | PT |

### Temporal Modulation (18)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `tm_on` | TM On | Bool | 0..1 | true | bool | Temporal | TM |
| `tm_rate_hz` | Rate | F32 | 0.01..20 | 0.5 | Hz | Temporal | TM |
| `tm_sync` | Sync | Bool | 0..1 | true | bool | Temporal | TM |
| `tm_division` | Division | I32 enum | 0..8 | 3 | enum | Temporal | TM |
| `tm_shape` | Shape | I32 enum | 0..5 | 0 | enum | Temporal | TM |
| `tm_phase` | Phase | F32 | 0..1 | 0 | % | Temporal | TM |
| `tm_pitch_depth` | Pitch Depth | F32 | 0..1 | 0.08 | % | Temporal | TM |
| `tm_cutoff_depth` | Cutoff Depth | F32 | 0..1 | 0.15 | % | Temporal | TM |
| `tm_resonance_depth` | Reso Depth | F32 | 0..1 | 0.1 | % | Temporal | TM |
| `tm_pan_depth` | Pan Depth | F32 | 0..1 | 0.2 | % | Temporal | TM |
| `tm_collapse_depth` | Collapse Depth | F32 | 0..1 | 0.15 | % | Temporal | TM |
| `tm_chaos` | Chaos | F32 | 0..1 | 0.1 | % | Temporal | TM |
| `tm_step_count` | Steps | I32 | 1..16 | 8 | steps | Temporal | TM |
| `tm_step_smooth` | Step Smooth | F32 | 0..1 | 0.5 | % | Temporal | TM |
| `tm_per_voice` | Per Voice | Bool | 0..1 | true | bool | Temporal | TM |
| `tm2_rate_hz` | Drift Rate | F32 | 0.01..2 | 0.08 | Hz | Temporal | TM |
| `tm2_shape` | Drift Shape | I32 enum | 0..5 | 1 | enum | Temporal | TM |
| `tm2_depth` | Drift Depth | F32 | 0..1 | 0.15 | % | Temporal | TM |

### Temporal Collapse (15)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `tc_on` | TC On | Bool | 0..1 | true | bool | Temporal | TC |
| `tc_amount` | Collapse | F32 | 0..1 | 0.25 | % | Temporal | TC |
| `tc_freeze` | Freeze | Bool | 0..1 | false | bool | Temporal | TC |
| `tc_freeze_amount` | Freeze Amount | F32 | 0..1 | 0.5 | % | Temporal | TC |
| `tc_time` | Time | F32 | 0..1 | 0.35 | % | Temporal | TC |
| `tc_feedback` | Feedback | F32 | 0..0.95 | 0.35 | % | Temporal | TC |
| `tc_diffusion` | Diffusion | F32 | 0..1 | 0.4 | % | Temporal | TC |
| `tc_damping` | Damping | F32 | 0..1 | 0.5 | % | Temporal | TC |
| `tc_pitch_drift` | Pitch Drift | F32 | 0..1 | 0.15 | % | Temporal | TC |
| `tc_pitch_quantize` | Quantize | I32 enum | 0..3 | 0 | enum | Temporal | TC |
| `tc_pulse_division` | Pulse Div | I32 enum | 0..8 | 4 | enum | Temporal | TC |
| `tc_pulse_depth` | Pulse Depth | F32 | 0..1 | 0 | % | Temporal | TC |
| `tc_blur` | Blur | F32 | 0..1 | 0.3 | % | Temporal | TC |
| `tc_mix` | Mix | F32 | 0..1 | 0.3 | % | Temporal | TC |
| `tc_routing` | Routing | I32 enum | 0..2 | 0 | enum | Temporal | TC |

### Chain (17)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `chain_drive` | Drive | F32 | 0..1 | 0.1 | % | Synthesis | CHAIN |
| `chain_tone` | Tone | F32 | -1..1 | 0 | bipolar | Synthesis | CHAIN |
| `chain_eq_low_db` | EQ Low | F32 | -12..12 | 0 | dB | Synthesis | CHAIN |
| `chain_eq_mid_db` | EQ Mid | F32 | -12..12 | 0 | dB | Synthesis | CHAIN |
| `chain_eq_high_db` | EQ High | F32 | -12..12 | 0 | dB | Synthesis | CHAIN |
| `chorus_on` | Chorus | Bool | 0..1 | true | bool | Synthesis | CHAIN |
| `chorus_rate` | Chorus Rate | F32 | 0.05..8 | 0.4 | Hz | Synthesis | CHAIN |
| `chorus_depth` | Chorus Depth | F32 | 0..1 | 0.3 | % | Synthesis | CHAIN |
| `chorus_mix` | Chorus Mix | F32 | 0..1 | 0.2 | % | Synthesis | CHAIN |
| `reverb_on` | Reverb | Bool | 0..1 | true | bool | Synthesis | CHAIN |
| `reverb_mode` | Reverb Mode | I32 enum | 0..2 | 0 | enum | Synthesis | CHAIN |
| `reverb_size` | Reverb Size | F32 | 0..1 | 0.6 | % | Synthesis | CHAIN |
| `reverb_decay_s` | Reverb Decay | F32 | 0.2..20 | 4 | s | Synthesis | CHAIN |
| `reverb_damping` | Reverb Damp | F32 | 0..1 | 0.5 | % | Synthesis | CHAIN |
| `reverb_predelay_ms` | Pre-Delay | F32 | 0..200 | 20 | ms | Synthesis | CHAIN |
| `reverb_mix` | Reverb Mix | F32 | 0..1 | 0.3 | % | Synthesis | CHAIN |
| `reverb_width` | Reverb Width | F32 | 0..1 | 0.9 | % | Synthesis | CHAIN |

### Advanced (11)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `oversample` | Oversample | I32 enum | 0..2 | 1 | enum | Advanced | ADV |
| `quality` | Quality | I32 enum | 0..2 | 1 | enum | Advanced | ADV |
| `rng_seed` | RNG Seed | I32 | 0..65535 | 0 | int | Advanced | ADV |
| `resonator_modes` | Modes | I32 | 4..16 | 8 | modes | Advanced | CR |
| `smoothing_ms` | Smoothing | F32 | 1..100 | 12 | ms | Advanced | ADV |
| `dc_block_on` | DC Block | Bool | 0..1 | true | bool | Advanced | ADV |
| `phase_random` | Phase Random | F32 | 0..1 | 0.4 | % | Advanced | DF |
| `voice_steal_mode` | Steal Mode | I32 enum | 0..2 | 0 | enum | Advanced | GLOBAL |
| `mono_retrigger` | Mono Retrig | Bool | 0..1 | true | bool | Performance | GLOBAL |
| `midi_channel` | MIDI Channel | I32 | 0..16 | 0 | ch | Advanced | GLOBAL |
| `osc_drift` | Osc Drift | F32 | 0..1 | 0.15 | % | Advanced | DF |

### Identity (11)

| ID | UI name | Type | Range | Default | Unit | Category | Engine |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `id_fracture` | Fracture | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_shatter` | Shatter | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_density` | Density | F32 | 0..1 | 0.5 | % | Identity | IDENTITY |
| `id_instability` | Instability | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_metallic` | Metallic | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_suction` | Suction | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_tearing` | Tearing | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_collapse` | Collapse | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_evolution` | Evolution | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_void` | Void | F32 | 0..1 | 0 | % | Identity | IDENTITY |
| `id_resonance` | Resonance | F32 | 0..1 | 0 | % | Identity | IDENTITY |

## Status

The v2 bank is schema 2, `identity_version: 1`, `Init` + 13 presets and 144
native IDs per preset. The loader still accepts schema 1 files, filling the 11
identity defaults for compatibility. WP1/WP12 created the parser and validator;
the v2 identity engine adds the 11 controls and the 144-ID contract.

