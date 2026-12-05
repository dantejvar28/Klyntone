# klyntone-synth-core

Reusable, deterministic DSP primitives shared by Klyntone synthesizers. This
crate is the handoff from **WP0** of the Fracture implementation plan.

- **No dependencies.** No audio, UI, egui, logging or async crates.
- **No `unsafe`.** `#![forbid(unsafe_code)]`.
- **No `std::sync`.** No locks anywhere in the crate.
- **No allocation in the audio path.** `Decimator::prepare` allocates its FIR
  coefficients and delay line; every other primitive is a fixed-size value.
- **Deterministic.** The RNG is xorshift32 with a `u32` state and no
  system-time or address entropy.

## Modules

| Module | Types / functions |
| --- | --- |
| `osc` | `PolyBlepOsc`, `Waveform`, `Drift`, `sine`, `ratio_to_cents`, `cents_to_ratio` |
| `filter` | `TptSvf`, `SvfMode`, `OnePole` |
| `env` | `Adsr`, `EnvSettings`, `EnvStage` |
| `rng` | `XorShift32` |
| `noise` | `Noise` |
| `decimator` | `Decimator` |
| `util` | `midi_note_to_hz`, `flush_denormal`, `db_to_gain`, `gain_to_db` |

## API

### `PolyBlepOsc`

```rust
let mut osc = PolyBlepOsc::new(48_000.0);
osc.prepare(48_000.0);              // only when the host sample rate changes
osc.reset(0.0);                     // optional phase reset
let sample = osc.next(440.0, Waveform::Saw, 0.5);
```

Frequency is clamped to `[0.01, 0.98 × Nyquist]`. Saw, square and pulse use
PolyBLEP; triangle and sine are naive. `Pulse` reads `pulse_width` and clamps it
to `0.03..0.97`.

`Drift` is a slow random walk in cents. Call `next(amount_cents)` once per
control block, not per sample:

```rust
let mut drift = Drift::new(seed);
let cents = drift.next(7.0);
```

### `TptSvf` / `OnePole`

```rust
let mut filter = TptSvf::default();
let out = filter.process(input, 1_200.0, 2.0, 48_000.0, SvfMode::BandPass);
```

Cutoff is clamped to `[15 Hz, 0.45 × sample_rate]` and Q to `0.5..80`. The
filter resets itself if state ever becomes non-finite.

`OnePole` is a smoothed control value:

```rust
let mut smoother = OnePole::from_time_ms(12.0, 0.0, 48_000.0);
let value = smoother.process(target);
```

### `Adsr`

```rust
let mut env = Adsr::new(EnvSettings {
    attack_ms: 10.0,
    decay_ms: 200.0,
    sustain: 0.7,
    release_ms: 400.0,
}, 48_000.0);
env.note_on();
let value = env.process();
env.note_off();
```

The output is always finite and in `0..=1`. Release reaches exactly zero and
then the stage becomes `EnvStage::Idle`.

### `XorShift32` / `Noise`

```rust
let mut rng = XorShift32::new(0x1234_5678);
let unit = rng.next_f32();          // [0, 1)
let bipolar = rng.next_bipolar();   // [-1, 1)

let mut noise = Noise::new(seed);
let white = noise.next(false);
let pink = noise.next(true);
```

Seed `0` is remapped to a non-zero constant so the generator can never be stuck.

### `Decimator`

```rust
let mut decimator = Decimator::new();
decimator.prepare(48_000.0);        // allocate once, in prepare
decimator.set_factor(2);            // 1×, 2× or 4×
decimator.push(oversampled_sample); // once per oversampled frame
let base_rate_sample = decimator.output(); // once per factor pushes
```

The FIR is a Kaiser-windowed sinc with 201 taps at 2× and 401 at 4×. Reported
latency is **0 samples at 1×** and **50 base-rate samples at 2× and 4×**.

### Utilities

```rust
assert_eq!(midi_note_to_hz(69.0, 440.0), 440.0);
assert_eq!(flush_denormal(1e-30), 0.0);
```

`flush_denormal` only zeroes finite values below `1e-20`; NaN/Inf are returned
unchanged so stage-level guards can reset them.

## Validation

Run from this directory:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo build --release --locked
```

The test suite lives in `tests/primitives.rs`.

## Non-goals

- Modal resonators, formant filters, collapse delays and the Fracture engines
  belong to `plugins/klyntone-fracture`, not here.
- The API is `0.1.0` and may grow additively while Fracture is built. NOCTYRA
  continues to use its internal copy until it adopts this crate with its own
  regression tests.
