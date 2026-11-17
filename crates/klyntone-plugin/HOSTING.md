# Plugin hosting spike: VST3 + CLAP

Status: **VST3 works end-to-end on this machine; CLAP compiles but has no plugin to
load.** Recommendation below, with the probe evidence that supports it.

Machine: Arch Linux, rustc 1.100, FFmpeg 9, SPAN 3.24 through yabridge 5.1.1
(Wine 11.22), native VST2 plugins in `/usr/lib/vst`, no `.clap` plugins installed.

## Decision

| Format | Crate | Version | Features |
| --- | --- | --- | --- |
| VST3 | `vst3-host` | 0.11.1 | `default-features = false, features = ["process-isolation"]` |
| CLAP | `clack-host` + `clack-extensions` | 0.2 | `clack-extensions` features: `clack-host`, `audio-ports`, `params`, `state` |

Do **not** use the low-level `vst3` crate directly and do **not** use `truce-rack`
for VST3. `vst3-host` already wraps `vst3` 0.3 with the VST3 lifecycle done
correctly, and its API covers everything Klyntone needs (metadata, parameters,
state, offline/real-time processing, MIDI, transport, latency/tail, bus layouts,
native editor, crash isolation).

`clack-host`/`clack-extensions` is the safe, low-level CLAP host stack. It is
more work than a one-call wrapper, but it is the maintained reference Rust host
implementation and exposes the whole CLAP ABI. A full CLAP host is out of scope
for this spike; the compile-only probe is `src/bin/klyntone-clap-probe.rs`.

## Evidence

### `vst3-host` + SPAN (in-process)

`cargo run -p klyntone-plugin --bin klyntone-vst3-probe`:

```text
name        : SPAN
vendor      : Voxengo
version     : 3.24
category    : Fx|Analyzer
uid         : 584EDC40D3864AA19F0CD33B971765B1
buses       : 1 audio in / 1 audio out, midi in: true, midi out: false, gui: true
sample rate : 48000
block size  : 512
latency     : 0 samples
tail        : 0 samples
editor      : has_editor=true
editor size : 842x546
bus layout  : AudioBusLayout { inputs: [AudioBusConfig { channel_count: 2, active: true }], outputs: [AudioBusConfig { channel_count: 2, active: true }] }
parameters  : 3
  id=0    name=Meterin                      value=0.0000 display=dBFS             default=0.0000 flags=0x1
  id=1    name=Bypass                       value=0.0000 display=Off              default=0.0000 flags=0x10001
  id=999  name=Program                      value=0.0000 display=Default          default=0.0000 flags=0x8008
state save  : 1105 bytes
state test  : param 0 0.000 -> 0.750 (set)
state test  : restored 0.000000
render      : 32 blocks x 512 frames @ 48000 Hz (0.341 s)
input peak  : 0.250000
output peak : 0.250000
output rms  : 0.176799
silence peak: 0.000000
transport   : tempo/time-signature setters -> Ok(()) / Ok(())
transport   : set_playing -> Ok(())
bus toggle  : Ok(())
simple API  : loaded `SPAN` (vendor `Voxengo`)
OK
```

The render is an offline `Plugin::process_audio` loop, no cpal device. SPAN is an
analyzer, so passing the 440 Hz sine through unchanged (peak 0.25 in, 0.25 out) and
producing silence for silent input is the expected result. State round-trips.

### `vst3-host` + process isolation

Built `vst3-host-helper` and ran the probe with `--isolate` and
`VST3_HOST_HELPER_PATH` pointing at it. Same metadata, parameters, state, render
and `OK`; the helper loaded the yabridge plugin in a separate process. This proves
the crash-isolation path works on Linux, including with bridged plugins. Note that
the library side of process isolation is compiled even with
`default-features = false`; the feature gates the helper binary and
`Vst3Host::probe_plugin`.

### `truce-rack` 1.0/1.1.5

`truce-rack = "1.0"` (default CLAP + VST3) compiles in ~8 s in a scratch project,
but the VST3 runtime probe **aborts** on the same SPAN bundle:

```text
truce-probe: ../yabridge/src/chainloader/vst3-chainloader.cpp:156:
PluginFactory* GetPluginFactory(): Assertion `bridge' failed.
```

Cause: `truce-rack-vst3`'s non-macOS loader `dlopen`s the bundle binary and calls
`GetPluginFactory` without calling the VST3 `ModuleEntry`/`ModuleExit` exports
first. `vst3-host` calls `ModuleEntry(dlopen_handle)` as the VST3 spec requires and
loads the same plugin fine. The rest of `truce-rack-vst3` is also thinner:
stereo-only bus layout (`vec![BusLayout::stereo()]`), its scanner reports empty
vendor, version 0, category `Effect`, and `has_editor`/`accepts_midi` false, it
loads every plugin in-process just to read metadata, it has no crash isolation,
and its `process` allocates `Vec`s per block. It also has very low adoption
(under 1k downloads). Not suitable for the real app.

### CLAP

No `.clap` files exist under `/usr/lib/clap`, `~/.clap`, `~/.local/lib/clap`, or
anywhere else on the machine. `clack-host`/`clack-extensions` compile
(`cargo build -p klyntone-plugin --features clap-host --bin klyntone-clap-probe`)
and the probe reports:

```text
no CLAP plugin at /home/daniel/.clap; runtime testing blocked (none installed under ~/.clap or /usr/lib/clap)
probe compiled successfully; pass a .clap path to exercise it
```

The probe contains the exact load → params → state → activate/process sequence in
`render_skeleton`. Runtime CLAP behaviour is blocked until a `.clap` plugin
(e.g. Surge XT) is installed.

## API surface Klyntone should wrap

### VST3 (`vst3_host`)

Control thread / lifecycle:

```rust
use vst3_host::{Vst3Host, plugin::ProcessMode};

let mut host = Vst3Host::builder()
    .sample_rate(48_000.0)
    .block_size(512)
    .input_channels(2)
    .output_channels(2)
    .with_process_isolation(true)      // ship vst3-host-helper next to the app
    .auto_recover_plugins(true)        // optional: respawn + retry
    .build()?;

let mut plugin = host.load_plugin(bundle_path)?;
let info = plugin.info();              // name, vendor, version, category, uid,
                                       // audio_inputs/outputs, has_midi_input,
                                       // has_midi_output, has_gui

let params = plugin.get_parameters()?; // Vec<Parameter>: id, name, value (0..=1),
                                       // default, unit, step_count, flags
plugin.set_parameter(id, 0.75)?;       // normalized 0..=1
let display = plugin.format_parameter(id, value)?;
plugin.begin_host_edit(id)?;
plugin.end_host_edit(id)?;
```

State and presets:

```rust
let blob: Vec<u8> = plugin.save_state()?;
plugin.load_state(&blob)?;
plugin.save_vstpreset(path)?;
plugin.load_vstpreset(path)?;
```

Processing:

```rust
plugin.set_process_mode(ProcessMode::Offline)?; // or Realtime
plugin.start_processing()?;

let mut buffers = AudioBuffers::new(2, 2, 512, 48_000.0); // in, out, block, sr
buffers.inputs[0].fill(0.0);
plugin.process_audio(&mut buffers)?;
let peak = buffers.outputs[0].iter().fold(0.0f32, |m, s| m.max(s.abs()));

plugin.stop_processing()?;
```

For multi-bus / surround, use `plugin.create_bus_audio_buffers(block)` and
`plugin.process_bus_audio(&mut bus_buffers)` instead of `AudioBuffers`.

MIDI, transport and timing:

```rust
plugin.send_midi_event_at(MidiEvent::NoteOn { .. }, sample_offset)?;
plugin.note_on_at(MidiChannel::Ch1, 60, 100, offset)?;
plugin.send_midi_cc(7, 100, MidiChannel::Ch1)?;
plugin.set_tempo(120.0)?;
plugin.set_time_signature(4, 4)?;
plugin.set_playing(true)?;
plugin.set_transport_position(position)?;
let latency = plugin.latency_samples();
let tail = plugin.tail_samples();
```

For the audio thread, use `RealtimePluginRunner::new(plugin, capacity)` and
`runner.process(&mut buffers)`; control changes go through `RtControl` over a
lock-free SPSC ring. `MidiEvent::ProgramChange` is unsupported — use
`plugin.select_program(unit_id, index)`.

Editor (in-process only):

```rust
if plugin.has_editor() {
    let (w, h) = plugin.get_editor_size()?;
    plugin.open_editor(WindowHandle::from_x11(x11_window_id))?;
    plugin.service_run_loop();   // drive timers / fds for the editor
    plugin.close_editor()?;
}
```

Errors: `vst3_host::Error::PluginCrashed` / `PluginTimeout` on the isolated path;
`plugin.recover()` respawns and reloads, then re-apply `load_state`.

### CLAP (`clack_host` + `clack_extensions`)

```rust
let entry = unsafe { PluginEntry::load(path)? };
let factory = entry.get_factory::<PluginFactory>().unwrap();
let descriptor = factory.plugin_descriptors().next().unwrap();

let mut instance = PluginInstance::<Host>::new(
    |_| shared, |_| main_thread,
    &entry, descriptor.id().unwrap(), &HostInfo::new(
        "Klyntone", "Klyntone contributors",
        "https://example.invalid/klyntone", "0.1.0",
    )?,
)?;

let handle = instance.plugin_handle();
if let Some(params) = handle.get_extension::<PluginParams>() {
    let count = params.count(&handle);
    let mut info = ParamInfoBuffer::new();
    let p = params.get_info(&handle, 0, &mut info).unwrap();
    let value = params.get_value(&handle, p.id);
    let text = params.value_to_text(&handle, p.id, value.unwrap(), &mut buf)?;
}
if let Some(state) = handle.get_extension::<PluginState>() {
    state.save(&handle, &mut blob)?;   // and state.load(&handle, &mut reader)
}
let processor = instance.activate(|_, _| (), PluginAudioConfiguration {
    sample_rate: 48_000.0,
    min_frames_count: 512,
    max_frames_count: 512,
})?;
let mut processor = processor.start_processing()?;
processor.process(&input_audio, &mut output_audio,
                  &input_events, &mut output_events, Some(0), None)?;
```

`clack` gives no crash isolation and no GUI-window management. Both must be
provided by Klyntone or run in a helper process.

## Linux support and stability

- **Version churn:** `vst3-host` is pre-1.0 and moving fast (0.1 in June 2026 to
  0.11.1 in November 2026). Pin an exact version, keep the wrapper behind
  Klyntone's own trait, and expect occasional API breaks. License is MIT, which is
  GPL-3.0-compatible; `clack` is MIT/Apache-2.0.
- **Loading:** solid for native and yabridge VST3. yabridge adds ~20 s Wine startup
  on the first load and prints a lot of stderr, but the VST3 object behaves.
- **Crash safety:** in-process `load_plugin` can abort on a bad plugin. For the real
  app use `with_process_isolation(true)` and ship `vst3-host-helper` beside the
  executable (or set `VST3_HOST_HELPER_PATH`). Recover resets plugin state; reload
  the last `save_state` blob.
- **GUI:** the biggest gap. `open_editor` needs a real X11 parent window
  (`WindowHandle::from_x11`). The crate's docs say Linux GUI code compiles but is
  not runtime-verified; `EmbeddedEditor` is macOS-only; editor opening across the
  isolation boundary is macOS-only. Klyntone's egui app therefore needs a small
  xcb child-window layer, or an isolation-friendly generic parameter UI. The probe
  only reports `has_editor`/size and does not open it.
- **Parameters/state:** complete and verified (normalized values, display
  formatting, begin/end edit, opaque state, `.vstpreset` files).
- **MIDI/transport:** complete; sample-offset MIDI, CC, pitch bend, aftertouch,
  MPE note expressions, tempo/time signature/playing/seek. Program change goes
  through `select_program`.
- **Real-time:** `RealtimePluginRunner` avoids locks in the callback, but the crate
  is explicit that it is not yet a fully RT-audited, zero-allocation engine. Keep
  processing on a dedicated audio thread, never call control methods from it, and
  treat the plugin's own `process` as the only RT-safe call.
- **Threading:** `Plugin` is `Send` but not `Sync`. Load/configure/destroy on one
  control thread; hand the plugin to the audio thread only via
  `RealtimePluginRunner` (which returns it for teardown).
- **Dependency weight:** `vst3-host` pulls `vst3` 0.3, `libloading` 0.8,
  `rtrb 0.3`, `crossbeam-queue`, and `xcb` (already needed by eframe/x11). No
  Steinberg SDK, no cpal with `default-features = false`, no ASIO.

## Rejected options

- **`vst3` 0.3 directly:** correct but very low-level; we would reimplement the
  module/component/controller lifecycle, event lists, parameter queues, bus
  negotiation, and state streams. `vst3-host` already does this and is tested
  against real plugins.
- **`truce-rack`:** aborts on yabridge VST3 (missing `ModuleEntry`), stereo-only,
  metadata loss, per-block allocations, no crash isolation, low adoption. Its CLAP
  wrapper uses raw `clap-sys` rather than `clack`. Revisit only if a unified
  format trait becomes more valuable than correctness.
- **Custom C++/JUCE wrapper:** unnecessary; `vst3-host` covers the VST3 surface.

## Follow-ups

1. Ship `vst3-host-helper` with the Klyntone bundle and add a startup check for it.
2. Add an X11 child-window editor host (or decide to ship a generic parameter UI).
3. Install a CLAP plugin and run `klyntone-clap-probe` to replace the compile-only
   CLAP evidence with runtime evidence.
4. Put both formats behind one Klyntone trait (`PluginHost`) so the audio graph does
   not depend on VST3/CLAP types.
