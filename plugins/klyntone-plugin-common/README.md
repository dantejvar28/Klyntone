# klyntone-plugin-common

Shared **Klyntone NOCTYRA** synthwave UI language and widgets for plugin editors.
It is a plain `egui 0.37` library: no `nice-plug`, no audio engine, no image
assets, no runtime file loading.

The crate lives in its own workspace so NOCTYRA can be built, versioned and
packaged without pulling the Klyntone DAW workspace:

```toml
# plugins/klyntone-plugin-common/Cargo.toml
[workspace]
members = ["."]
```

```toml
# plugins/klyntone-noctyra/Cargo.toml
[dependencies]
klyntone-plugin-common = { path = "../klyntone-plugin-common" }
```

The visual source of truth is
`plugins/klyntone-noctyra/design/README.md` §16 (synthwave) plus §1, §5–§11 for
the layout, zones and states. This crate implements that language; it does not
copy any logo, artwork, preset or reference asset.

---

## 1. Quick start

```rust
let ctx = egui::Context::default();

// Fonts + egui visuals + 120 ms transitions.
klyntone_plugin_common::theme::apply_theme(&ctx);

// Later, every frame:
klyntone_plugin_common::demo::gallery(ui); // optional reference screen
```

`apply_theme` calls `theme::install_fonts`, so an editor only needs one setup
call. If the host already owns the style, call `install_fonts` alone and use the
tokens/widgets with the host style.

### Fonts

`bundled-fonts` is enabled by default and embeds the static Klyntone instances:

| Helper | Family | Bundled file |
| --- | --- | --- |
| `font_ui` | Inter 400 | `assets/fonts/Inter-Regular.ttf` |
| `font_ui_medium` | Inter 500 | `assets/fonts/Inter-Medium.ttf` |
| `font_ui_semibold` | Inter 600 | `assets/fonts/Inter-SemiBold.ttf` |
| `font_data` | JetBrains Mono 400 | `assets/fonts/JetBrainsMono-Regular.ttf` |
| `font_data_medium` | JetBrains Mono 500 | `assets/fonts/JetBrainsMono-Medium.ttf` |
| `font_display` | Inter SemiBold | same as `font_ui_semibold` |
| `font_wordmark` | optional Cinzel | none (falls back to SemiBold) |

If the crate is vendored without the repository `assets/` directory, disable the
feature:

```toml
klyntone-plugin-common = { path = "...", default-features = false }
```

Then every helper falls back to `FontFamily::Proportional` / `Monospace`. To use
Cinzel for the wordmark, register it explicitly:

```rust
const CINZEL: &[u8] = include_bytes!("../assets/Cinzel-Regular.ttf");
klyntone_plugin_common::theme::apply_theme(&ctx);
klyntone_plugin_common::theme::install_fonts_with(&ctx, Some(("Cinzel", CINZEL)));
```

Call `install_fonts_with` **after** `apply_theme`, because `apply_theme` installs
the default font set. Re-registering only replaces the font definitions; the
egui style set by `apply_theme` stays in place.

Synthwave uses Inter SemiBold for card titles; Cinzel is reserved for the
wordmark, exactly as §16.8 specifies.

---

## 2. Tokens

### Surfaces

| Token | Hex | Use |
| --- | --- | --- |
| `palette::BG` | `#0B0714` | Window, ribbon bed, keyboard bed |
| `palette::BG_CENTER` | `#120A24` | Center background behind the sun |
| `palette::PANEL` | `#0A1018` | Base panel fill |
| `palette::PANEL_TOP` | `#1E1134` | Top of the card gradient |
| `palette::PANEL_BOTTOM` | `#150A24` | Bottom of the card gradient |
| `palette::PANEL_HOVER` | `#101B26` | Hover surface |
| `palette::WELL` | `#0B0616` | Displays, knob wells, preset box |
| `palette::LINE` | `#3A2352` | Base border, knob track |
| `palette::LINE_BRIGHT` | `#6B4A8A` | Ticks and quiet dividers (decorative) |

Cards use the gradient at **94 % alpha**, so the sun and skyline bleed through
without touching text contrast.

### Neon accents

| Token | Hex | Use |
| --- | --- | --- |
| `palette::CYAN` | `#22D3EE` | Primary: VCO A, filters, FX, focus, LEDs |
| `palette::CYAN_DARK` | `#0E7490` | Deep fill and glow base |
| `palette::CYAN_LIGHT` | `#8CF4FF` | Curve cores, active glyphs |
| `palette::MAGENTA` | `#C04CF0` | Secondary: VCO B, mixer, VCA, master |
| `palette::MAGENTA_DARK` | `#7A2E9E` | Magenta border/fill |
| `palette::MAGENTA_LIGHT` | `#E3B4F7` | Magenta curve core |
| `palette::PINK` | `#FF5CA8` | Sun, horizon, high keys, right trail |
| `palette::PINK_DARK` | `#B0307A` | Pink pressed fill |
| `palette::PINK_LIGHT` | `#FFD1F2` | Horizon core |
| `palette::VIOLET` | `#7C4DFF` | Glow washes, middle gradient stop, LEDs |
| `palette::AMBER` | `#DC9E4C` | Aftertouch, velocity, peaks, warning |
| `palette::AMBER_LIGHT` | `#FFD08A` | Amber highlight |

`VIOLET` (4.0:1 on the panel) is **decorative**: LED dots, gradients and washes.
It is never used for normal text. The same rule applies to `DIM` (3.8:1), which
is limited to ticks and disabled glyphs.

### Text

| Token | Hex | Use |
| --- | --- | --- |
| `palette::TEXT` | `#E8F7FA` | Primary text |
| `palette::TEXT_BRIGHT` | `#F5EEFF` | Wordmark and bright display |
| `palette::MUTED` | `#7FA3B8` | Labels, units, secondary |
| `palette::DIM` | `#4E7484` | Ticks / disabled only |
| `palette::MIST` | `#F3F8FB` | Ribbon core, peak marks |

### Accent bundles

Widgets that need three stops take an `Accent`:

```rust
pub struct Accent { pub base: Color32, pub dark: Color32, pub light: Color32 }

accent::CYAN;    // #22D3EE / #0E7490 / #8CF4FF
accent::MAGENTA; // #C04CF0 / #7A2E9E / #E3B4F7
accent::PINK;    // #FF5CA8 / #B0307A / #FFD1F2
accent::AMBER;   // #DC9E4C / #DC9E4C / #FFD08A
```

### Radius, spacing, sizes

```rust
radius::PANEL   // 8  — cards, popovers
radius::CONTROL // 6  — buttons, chips, segmented, ribbon handle
radius::WELL    // 4  — displays, knob wells
radius::PILL    // u8::MAX

spacing::XS = 4.0; spacing::SM = 8.0; spacing::MD = 12.0;
spacing::LG = 16.0; spacing::XL = 24.0;
spacing::WINDOW_W = 1100.0; spacing::WINDOW_H = 700.0;
spacing::MIN_W = 1000.0;    spacing::MIN_H = 640.0;
spacing::CARD_GAP = 8.0;

sizes::KNOB_SM = 38.0; sizes::KNOB_MD = 52.0; sizes::KNOB_LG = 78.0;
sizes::BUTTON_H = 26.0; sizes::SLIDER_TRACK = 5.0;
sizes::RIBBON_H = 28.0; sizes::AT_BAR = 14.0; sizes::KEY_H = 72.0;
```

The grid is 4 px. Any new layout should land on a multiple of 4.

### Type scale

| Role | Helper | Size / weight |
| --- | --- | --- |
| Wordmark | `font_wordmark` | 22 px, optional Cinzel |
| Brand / HUD | `font_data` | 7 px, tracking by `RichText` if needed |
| Card title | `font_ui_semibold` | 10.5–12 px |
| Preset title | `font_ui_medium` | 13–14 px |
| Parameter label | `font_data` | 6–8 px, uppercase |
| Value | `font_data` | 7.2–9.5 px |
| Big value | `font_data` | 16 px |
| Key label | `font_data` | 6.5 px |

Live values (dB, CPU, aftertouch, ribbon) are always mono so digits do not
shift horizontally.

---

## 3. Widget catalogue

All interactive widgets use the same convention:

- `&dyn Fn() -> T` reads the current value once per frame.
- `&mut dyn FnMut(T)` reports a change; it is only called when the value
  actually changed.
- The widget owns no audio state and no global state.
- IDs are explicit (`IdSalt`-style) so two instances of the same control never
  collide.

### Knob

270° arc with a cyan → violet → magenta gradient, 11 scale marks, optional
12 o'clock detent, two-layer glow and a white pointer.

```rust
use klyntone_plugin_common::widgets::Knob;
use klyntone_plugin_common::theme::{accent, ValueText};

let get = || cutoff.value();          // f32
let mut set = |v| cutoff.set(v);

Knob::new("cutoff", &get, &mut set)
    .range(20.0, 20_000.0)
    .default_value(1_200.0)
    .label("CUTOFF")
    .unit("Hz")
    .decimals(0)
    .size(46.0)
    .accent(accent::CYAN)
    .show(ui);
```

Interaction:

| Gesture | Result |
| --- | --- |
| Drag vertically | 1 px = 1/180 of the range; up increases |
| Shift + drag | 10× finer |
| Wheel | 1 % steps (Shift: 0.1 %) |
| Double click | Restores `default_value` |
| Arrow keys (focus) | 1 % steps |
| Home / End (focus) | Minimum / maximum |
| Hover | Arc and ticks brighten, subtle halo |
| Disabled | Track, pointer and text dim to 47 % |

If the getter and setter both need the same mutable state, copy the value out
first (the gallery does this):

```rust
let current = state.cutoff;
let mut next = current;
Knob::new("cutoff", &|| current, &mut |v| next = v).show(ui);
state.cutoff = next;
```

### NeonSlider

5 px track, clipped cyan → magenta → pink gradient, circular handle and halo.

```rust
NeonSlider::new("env", &get, &mut set)
    .range(0.0, 100.0)
    .label("ENV AMOUNT")
    .unit("%")
    .decimals(0)
    .width(ui.available_width())
    .show(ui);
```

Click/drag sets the value from the pointer position; double click restores the
default; arrow keys work when focused. The gradient is painted across the full
track and clipped to the value, so a 10 % slider is still cyan, not magenta.

### Segmented

```rust
Segmented::new(
    "preset-category",
    &["PAD", "BRASS", "STRINGS"],
    &|| category(),
    &mut |index| set_category(index),
)
.accent(accent::MAGENTA)
.width(210.0)
.show(ui);
```

The selected cell gets a fill **and** a 2 px top bar. Left/Right/Home/End change
the selection when the control has focus.

### NeonButton / NeonTag

```rust
NeonButton::new(("wave", 0), "SAW")
    .selected(index == 0)
    .size(vec2(58.0, 22.0))
    .show(ui)
    .clicked();

NeonTag::new("AT · MPE").accent(accent::AMBER).show(ui);
```

`NeonButton` supports rest, hover, pressed, selected, focus and disabled.
`SAW`/`SQR`/`PLS`/`TRI` are the intended size (`58 × 22`). `NeonTag` uses the
rounded or 45° chamfered HUD shape.

### GlowPanel

```rust
GlowPanel::new(palette::CYAN)
    .size(vec2(304.0, 160.0))
    .title("VCO A")
    .meta("SAW")
    .index("01")
    .show(ui, |ui| {
        // Knobs, sliders, buttons…
    });
```

The panel paints the halo, 94 % gradient, top sheen and 1 px accent border
before the content, then gives the closure a padded, clipped child UI. Fixed
cards that overflow in a debug build trigger a `debug_assert!`, which keeps the
gallery honest without affecting release builds.

Use `.halo(false)` for dense secondary cards and `.fill(top, bottom)` for a
custom gradient.

### SectionHeader

HUD header with a 2 px accent bar, optional mono index, title, right metadata and
a fading underline:

```rust
SectionHeader::new("FILTER ENV")
    .index("02")
    .meta("IL / AL")
    .accent(palette::MAGENTA)
    .show(ui);
```

`GlowPanel::title` / `meta` / `index` use this widget internally.

### VoiceLeds

Eight fixed LEDs (`widgets::VOICES == 8`):

```rust
VoiceLeds::new(
    &|voice| engine.voice_active(voice),
    &|voice| engine.voice_pressure(voice),
)
.label(true)
.show(ui);
```

A sounding voice uses the cyan/violet/magenta cycle; pressure above 60 % turns
it amber. Idle voices are unlit, so the state does not depend on hue.

### AftertouchBars

Eight fixed bars, amber by default, optional synthwave cycle:

```rust
AftertouchBars::new(&|voice| aftertouch[voice])
    .cycle(true) // cyan / magenta / amber per voice
    .show(ui);
```

Values are clamped to `0..1` and grow from the bottom with a two-stop amber
gradient.

### Ribbon

```rust
Ribbon::new("ribbon", &|| pitch(), &mut |v| set_pitch(v))
    .width(984.0)
    .semitones(12.0)      // readout = value × 12
    .accent(accent::CYAN)
    .show(ui);
```

The stored value is `-1..1`. Drag maps x to the range; double click centers at
0; Left/Right move 0.1 (Shift: 0.01); Home centers. The trail grows from the
drag origin, brightens with drag velocity and fades in **300 ms** after release.
A low-alpha static fill from the left keeps the control readable at rest.

### PianoKeyboard

Two octaves, C3–B4 by default (MIDI 48–71):

```rust
let mut on_event = |event| match event {
    NoteEvent::On { note, velocity } => engine.note_on(note, velocity),
    NoteEvent::Off { note } => engine.note_off(note),
};

PianoKeyboard::new("audition", 48, &|note| engine.held(note), &mut on_event)
    .width(954.0)
    .height(76.0)
    .show(ui);
```

- 14 white keys + 10 black keys, drawn with vectors and a continuous
  cyan → lavender → pink gradient.
- The **black keys win the hit test** wherever they overlap a white key.
- `NoteTracker` guarantees one `On` per press, no retrigger while holding, and
  one `Off` on release. Dragging across keys emits `Off(old)` + `On(new)`.
- Velocity is derived from the vertical press position (0.45 at the top,
  1.0 at the bottom).
- White hover adds a light veil; active keys add a top bar and glow; disabled
  keyboards are dimmed.

Pure helpers are exported for tests and custom painting: `white_keys`,
`black_keys`, `hit_test`, `NoteTracker`, `NoteEvent`.

### StereoMeter

```rust
StereoMeter::new("stereo-out", (peak_l_db, peak_r_db))
    .height(132.0)
    .scale(true)
    .show(ui);
```

Scale is 0 / −6 / −12 / −30 / −60 dB. The fill uses
`CYAN_DARK → CYAN → CYAN_LIGHT → AMBER`, with amber restricted to the top 10 %.
Peak lines are `MIST`, decay at 20 px/s and reset on click. Pure helpers:
`db_to_norm`, `norm_to_db`.

### Shape helpers

```rust
use klyntone_plugin_common::widgets::shape;

// 45° cuts in TL + BR, as in the HUD variant.
shape::paint_chamfer(&painter, rect, 4.0, fill, stroke);

// Four-corner chamfer and rounded wrappers.
shape::paint_chamfer_all_fill(&painter, rect, 4.0, fill);
shape::paint_chamfer_all_stroke(&painter, rect, 4.0, stroke);
shape::paint_rounded_fill(&painter, rect, radius::CONTROL, fill);
shape::paint_rounded_stroke(&painter, rect, radius::CONTROL, stroke);
```

`chamfer_points(rect, cut)` and `chamfer_points_all(rect, cut)` return stack
arrays, so tests and custom painters can reuse the geometry without allocating.

### Backdrop

Optional vector scene, original geometry only:

```rust
SynthwaveBackdrop::new()
    .intensity(1.0)
    .paint(ui.painter(), canvas_rect);
```

It paints a violet sky, striped sun, horizon glow and a fixed abstract skyline.
There is no texture, no rain/scanline loop and no per-frame random number
generation. Set `intensity(0.0)` below the compact breakpoint.

---

## 4. States

The shared table follows §11 and the synthwave override:

| State | Fill | Border | Text / glyph |
| --- | --- | --- | --- |
| Rest | `PANEL` / card gradient | `LINE` | `TEXT` |
| Hover | `PANEL_HOVER` | accent at 55–80 % | `TEXT_BRIGHT` |
| Active (pressed/drag) | accent dark | accent | accent light |
| Focus (keyboard) | unchanged | 2 px `CYAN` ring + 1 px gap | unchanged |
| Selected / on | accent dark at 60 % | accent | accent light + top bar |
| Disabled | `PANEL` | `LINE` at 50 % | `MUTED` at 50 % |

Rules:

- Focus is always **cyan**; magenta never means focus.
- Selection never relies on color alone: selected buttons and segments add a
  top bar; active keys add a top bar; lit voice LEDs differ from unlit ones in
  fill and glow.
- Transitions are `0.12 s` (`apply_theme` sets `animation_time`).
- Hover and active states are animated through `animate_bool_with_time`; the
  paint code itself stays stateless.

---

## 5. Contrast and glow

Measured with the WCAG 2.1 formula (`theme::contrast_ratio`):

| Pair | Ratio | Level |
| --- | --- | --- |
| `TEXT` on `PANEL` | 17.4:1 | AAA |
| `TEXT` on `BG` | 18.1:1 | AAA |
| `MUTED` on `PANEL` | 7.1:1 | AAA |
| `MUTED` on `PANEL_TOP` | 6.6:1 | AAA |
| `CYAN` on `PANEL` | 10.6:1 | AAA |
| `MAGENTA` on `PANEL` | 5.0:1 | AA |
| `PINK` on `PANEL` | 6.7:1 | AA |
| `AMBER` on `PANEL` | 8.2:1 | AAA |
| `INK` on cyan key (`#7DF9FF`) | 16.5:1 | AAA |
| `INK` on pink key | 7.2:1 | AA |

`DIM` (3.8:1) and `VIOLET` (4.0:1) are below the text threshold and are used
only for ticks, disabled glyphs, LED dots and gradients.

**Glow rule:** two translucent strokes, never blur and never behind text.

- Knob arc: a 5 px halo at ~30 % alpha, then the crisp 3 px arc.
- Cards: three expanded strokes at ≤ 30 % alpha, outside the border.
- Active curves/keys: a wider low-alpha copy plus the crisp line.
- The only text with a halo is the wordmark, and it is drawn as a copy *behind*
  the glyphs.

This keeps the neon look while preserving the ratios above. Glow that would
overlap a label is clipped or reduced instead of being painted through it.

---

## 6. Layout and responsive behavior

Reference canvas: **1100 × 700**, minimum recommended **1000 × 640**, 4 px grid.

| Zone | Reference |
| --- | --- |
| Header | `0, 0, 1100 × 64` |
| Left column | `16, 78, 304` wide |
| Center | `332, 78, 470` wide |
| Right column | `814, 78, 266` wide |
| Ribbon | `y = 548`, 32 px strip |
| Aftertouch | `y = 586`, 18 px strip |
| Keyboard + wheels | `y = 612`, 76 px |

Responsive rules used by the gallery and recommended for NOCTYRA:

1. Below **1000 px** width, drop the backdrop intensity to 0 and reduce the
   right column to 240 px.
2. Below **640 px** height, hide the wheels and the ribbon label, but keep the
   ribbon track.
3. Sliders, ribbon and keyboard read `ui.available_width()` unless an explicit
   `.width()` is given, so they reflow without changing their API.
4. Cards are fixed-size in the reference screen. For a compact editor, switch
   to a single scrolling column and keep the same card widths.
5. Pixel values are logical points; egui scales the vectors at any
   `pixels_per_point`. There is no raster asset to re-export.

---

## 7. How NOCTYRA consumes it

Recommended editor structure:

1. Create the egui context, call `theme::apply_theme(&ctx)`.
2. Build the editor struct with a `UiState` containing the active preset
   category, voice activity, aftertouch values, ribbon value and meter peaks.
3. Map every DSP parameter to a getter/setter pair. nice-plug parameters are
   usually interior-mutable, so both closures can borrow the same handle.
4. Lay out the cards at the reference coordinates, or reflow for compact mode.
5. Feed the keyboard events to the voice allocator; feed `VoiceLeds` and
   `AftertouchBars` from the engine snapshot; feed `StereoMeter` from the output
   peak detector.

Example parameter adapters:

```rust
let cutoff_get = || cutoff.value();
let mut cutoff_set = |v| cutoff.set_value(v);

Knob::new("vcf-cutoff", &cutoff_get, &mut cutoff_set)
    .range(20.0, 20_000.0)
    .label("CUTOFF")
    .unit("Hz")
    .decimals(0)
    .accent(accent::CYAN)
    .show(ui);
```

Ribbon → pitch:

```rust
let pitch_get = || ribbon.value();
let mut pitch_set = |v| ribbon.set_value(v);
Ribbon::new("ribbon", &pitch_get, &mut pitch_set)
    .width(ui.available_width())
    .semitones(12.0)
    .show(ui);
```

Keyboard → voices:

```rust
let mut event = |event| match event {
    NoteEvent::On { note, velocity } => {
        voices.note_on(note, velocity);
        poly_aftertouch.reset(note);
    }
    NoteEvent::Off { note } => voices.note_off(note),
};
PianoKeyboard::new("audition", 48, &|n| voices.is_held(n), &mut event)
    .width(ui.available_width())
    .show(ui);
```

Engine snapshot → status widgets:

```rust
VoiceLeds::new(
    &|v| voices.is_active(v),
    &|v| voices.pressure(v),
).label(true).show(ui);

AftertouchBars::new(&|v| voices.pressure(v)).show(ui);

StereoMeter::new("out", (peak_l_db, peak_r_db))
    .height(132.0)
    .show(ui);
```

Do **not** put the DSP inside these closures; callbacks should only update
parameters or enqueue MIDI/voice events. The widgets are UI-only.

---

## 8. Tests and validation

```sh
cd plugins/klyntone-plugin-common
cargo fmt --all -- --check
cargo test --release
cargo check
```

The suite covers:

- Palette hex values and WCAG contrast pairs.
- Number formatting without an intermediate `String`.
- Knob normalization, 270° angles, drag direction, Shift precision and clamps.
- Keyboard layout (14 + 10 keys, C3–B4), black-key priority, note tracker
  attack/hold/release transitions.
- Slider/value x mapping, ribbon ±1 mapping and trail rect direction, dB
  conversion, aftertouch fill height, chamfer geometry, gradient stops.
- A headless gallery at **1100 × 700**: two frames, every widget, finite shape
  bounds, clip rects inside the canvas and a full tessellation pass with finite
  vertices. Debug builds also assert that each fixed `GlowPanel`'s content fits
  its padded rect.

The gallery lives in `src/demo.rs` and returns the canvas rect:

```rust
let canvas = klyntone_plugin_common::demo::gallery(ui);
```

---

## 9. Boundaries

- No images, textures, logos or copied assets. The backdrop, sun, skyline,
  knobs, keys and meters are vectors.
- No `nice-plug` dependency; the host owns the plugin format.
- No audio state or buffers in this crate.
- No global mutable state except the one-time font registry flags; widget state
  is explicit or stored in egui's per-context data by ID.
- The palette, radii and states are shared. New synthwave variants should add a
  token module, not hard-code colors in widgets.
