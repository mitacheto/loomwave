# Loomwave

Loomwave is an original, clip-launching DAW written in Rust. You launch looping
clips on tracks, bar-synced, and hear them through built-in instruments.

**Status: early (milestone 1).** It works, but it is small and the sound design
is untuned. Expect rough edges and changes.

## Features so far

- Clip grid: up to 8 tracks and 8 slots, launched on the next bar
- Scene launch, per-track stop, play/stop, tempo (20-300 BPM)
- Built-in drums, bass and keys synths (no samples or plugins)
- Sample-accurate timing that does not depend on the audio block size
- A demo project, so it makes sound at once

## Build and run

You need Rust 1.96 or newer (the version the dependencies require; it is
developed on 1.100). macOS is the first-class platform; other systems are not
tested yet.

```sh
cargo run -p loomwave-app            # open the window
cargo run -p loomwave-app -- --smoke # play the demo briefly and check audio works
cargo test --workspace
```

`--smoke` plays sound on your default output device.

## Architecture

- `crates/engine` has no audio I/O. It is a plain library that renders blocks.
- `crates/app` opens the audio device (cpal) and the window (egui/eframe).
- The audio callback never allocates, locks, prints or panics in normal use.
- The UI sends commands through an `rtrb` ring buffer. The engine publishes
  its status through a `triple_buffer`, so the UI always reads the newest one.

## Clean-room

Loomwave is original. No code, assets or UI have been taken from any other DAW,
and contributions must follow the same rule.

## More

- [ROADMAP.md](ROADMAP.md): where the project is going
- [CONTRIBUTING.md](CONTRIBUTING.md): how to help

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this work, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
