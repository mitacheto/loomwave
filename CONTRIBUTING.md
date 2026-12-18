# Contributing

Thanks for helping. Loomwave is early, so small, focused changes are best.

## Setup

1. Install Rust 1.96 or newer (<https://rustup.rs>).
2. Clone the repository and run `cargo test --workspace`.
3. Run the app with `cargo run -p loomwave-app`.

## Before a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Rules

- **Real-time:** nothing on the audio thread may allocate, lock, print or
  panic. Preallocate before the engine moves to the audio thread.
- **Tests first for engine changes:** write the test, watch it fail, then fix.
- **Commits:** use conventional messages, such as `feat: add tap tempo` or
  `fix: stop notes sticking at clip end`.
- **Clean-room:** do not copy code, assets, names or UI from any other DAW.
  Write original work, and say so if you are unsure about a source.
- **Licence:** contributions are dual licensed under MIT OR Apache-2.0.

## Proposing roadmap work

Open an issue first and say which ROADMAP.md item you want. We agree on the
approach there before you write code.
