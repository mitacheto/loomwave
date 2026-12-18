# M2 design: CLAP plugin hosting

Status: in progress on `feat/clap-hosting`. This note is for contributors: it
says how the pieces fit, which rules plugin code must follow, and what is left
for later.

## Goal

A track can play a CLAP instrument plugin instead of a built-in synth. The
engine stays free of plugin code, the audio thread stays real-time safe, and
a broken plugin can't take the app down during a scan.

## Crate layout

| Crate | Depends on | Holds |
| --- | --- | --- |
| `loomwave-engine` | rtrb, triple_buffer | Block-based stereo engine, the `ExternalInstrument` trait, swap and retire rings |
| `loomwave-clap-host` | engine, clack-host 0.2.0 | Scanning, loading, activation, the audio-thread adapter, host callbacks, typed errors |
| `loomwave-test-plugin` | clack-plugin 0.2.0 | "Loomwave Test Tone", an original sine instrument used by tests |
| `loomwave-app` | engine, clap-host, cpal, eframe | The per-track instrument picker and the swap flow |

The engine never depends on clack. The CI Linux job keeps testing the
engine alone.

## Engine: block-based stereo

- `Engine::process(out, channels)` splits the device buffer into chunks of at
  most `MAX_BLOCK` (1024) frames. Each chunk is rendered into preallocated
  per-track stereo buffers, then mixed.
- Within a chunk the scheduler walks frames with the same predicates as M1
  (`beat >= next_bar - tol` for bars, `event.beat <= position` for notes). It
  records each note event with its frame offset in the chunk and doesn't
  compute offsets by division, so timing matches M1 exactly.
- Each track's instrument then renders the whole chunk with its timed
  events. Built-in instruments render sample by sample between event offsets,
  so output doesn't depend on the block size.
- Mixdown: master gain smoothing, `tanh` and the clamp are applied per frame.
  On two or more channels, L and R go to channels 0 and 1 and extra channels
  are zeroed. On one channel the output is `(L + R) / 2`.
- Commands are drained once per `process` call, as in M1.

## External instruments

```rust
pub trait ExternalInstrument: Send {
    /// Renders `left.len()` frames. `events` are sorted by frame offset.
    fn process(&mut self, events: &[TimedEvent], left: &mut [f32], right: &mut [f32]);
    /// Called on the audio thread just before the instrument is retired.
    fn stop(&mut self);
    /// Lets the host crate recover its own type on the UI thread.
    fn into_any(self: Box<Self>) -> Box<dyn Any + Send>;
}
```

- `Command` is `Copy` and checked by value before sending, so it can't carry a
  `Box`. A second ring carries `Swap { track, instrument }` from the UI to the
  audio thread.
- On a swap, the audio thread calls `stop` on the old instrument and pushes it
  onto a **retired** ring. The UI thread drains that ring and drops the
  instrument (or hands it back to the CLAP host to deactivate). Nothing is
  allocated or dropped on the audio thread.
- Ring capacities are fixed. If the swap ring is full, the UI gets an error.
  If the retired ring is full, the audio thread keeps the old instrument
  installed and skips the swap until there is room, so nothing is ever
  dropped on the audio thread.

## Threading model

| Thread | Does |
| --- | --- |
| Main/UI | Scan, load entry, instantiate, `activate`, `deactivate`, destroy, drain retired ring, `on_main_thread` callbacks |
| Audio | `start_processing` on first use, `process`, `stop_processing` before retiring |
| Scan worker (later) | Deferred: scanning runs on the main thread for now |

`PluginInstance` stays on the main thread. Only the audio processor
(`StartedPluginAudioProcessor`) moves to the audio thread, wrapped in the
adapter that implements `ExternalInstrument`.

## Real-time rules for plugin code

- The adapter preallocates its input-event buffer, its output-event buffer and
  its channel buffers for `MAX_BLOCK` frames when it is built on the UI thread.
- `process` turns `TimedEvent`s into CLAP note events with sample times and
  calls the plugin once per chunk. It doesn't allocate, lock or print.
- If the plugin returns an error, the adapter outputs silence for that chunk.
  A panic in Rust code is still caught by the app's `catch_unwind`.
- The host callbacks don't block. `request_callback` sets an atomic flag that
  the UI polls, and `request_restart` and `request_process` are recorded the
  same way.

## Scanning

- Search paths follow the CLAP spec (`entry.h`): `~/Library/Audio/Plug-Ins/CLAP`,
  `/Library/Audio/Plug-Ins/CLAP`, then every entry in `CLAP_PATH`.
- The scanner lists `.clap` bundles, loads each entry, reads the plugin
  factory, and keeps descriptors whose features include `instrument`.
- A plugin that fails to load, has no factory or returns bad descriptors
  becomes a typed `ScanError` in the result. It is skipped and the scan
  continues.

## Test strategy

- **Engine:** pin M1 output to a reference first, then require identical
  output within 1e-6 at block sizes 1, 7, 64, 512 and 1024, plus a buffer
  bigger than `MAX_BLOCK` with an uneven remainder. Test channel mapping for
  1, 2 and 4 channels. A fake `ExternalInstrument` checks event offsets, the
  swap and the retire path.
- **CLAP host:** clack-host's `clack-plugin` feature has
  `PluginEntry::load_from_clack`, which loads a clack plugin in-process. The
  integration test uses it to load the test plugin with no bundle and no
  dynamic library. That makes it work in CI on any OS.
- **Integration test:** a note-on at offset 100 of a 512-frame block. The
  output is silent before frame 100 and not silent from frame 100. After
  note-off, the output decays to silence.
- **Scanner:** temp directories with empty, fake and broken `.clap` entries.
  The scan returns errors and never panics.
- **App:** the picker's list-building logic is unit tested. The window itself
  is checked by hand.

## Deferred

- Plugin editor windows, effect inserts, parameters and automation, plugin
  state save and load, MIDI CC.
- Out-of-process scanning. A plugin that crashes inside its own entry `init`
  or factory still crashes the scan, because the scan runs in-process. A
  separate scanner process is the fix and is planned for later.
- A clean plugin shutdown at quit and on audio restart. The engine is
  dropped with the stream, so a plugin still playing then has
  `stop_processing` called on the main thread, not the audio thread. The fix
  is to swap tracks back to built-ins and retire the plugins before the
  stream closes.
- A macOS `.clap` bundle build for the test plugin. Tests don't need it, since
  they load it in-process.
