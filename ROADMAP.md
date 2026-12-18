# Roadmap

Plans change. To work on an item, open an issue first (see CONTRIBUTING.md).

## M1: Clip launcher (done)

- [x] Engine crate with a real-time safe `process` call
- [x] Transport with tempo changes and bar-synced launching
- [x] Clips, scenes and per-track stop
- [x] Built-in drums, bass and keys instruments
- [x] cpal output and an egui window
- [x] `--smoke` check, demo project and CI-ready tests

## M2: CLAP plugin hosting

Design: [docs/design/m2-clap-hosting.md](docs/design/m2-clap-hosting.md)

- [ ] Block-based stereo engine
- [ ] Plugin scanning
- [ ] Instrument plugins first
- [ ] Floating plugin editor windows
- [ ] A small original test plugin

## M3: Mixer

- [ ] Volume, pan, mute, solo and meters per track
- [ ] CLAP effect inserts
- [ ] Sends and returns

## M4: Editing

- [ ] Piano roll or step editor
- [ ] Create, duplicate and delete clips
- [ ] Undo and redo

## M5: Audio

- [ ] Sample clips (symphonia decoding, rubato resampling)
- [ ] Audio input recording

## M6: Arrangement

- [ ] Arrangement timeline
- [ ] Automation

## M7: Projects and I/O

- [ ] Own save format
- [ ] MIDI input and controller mapping (midir)
- [ ] MIDI clock
- [ ] Read-only importer for clip and note data from other DAWs' open formats

## M8: Ship

- [ ] Offline WAV export
- [ ] Signed macOS app (hardened runtime plus the entitlements plugin hosting needs)
- [ ] Linux and Windows support

## Good first issues

- [ ] More drum sounds (clap, rim, toms, cowbell)
- [ ] Colour themes
- [ ] Keyboard shortcuts for launching rows and stopping tracks
- [ ] Linux CI for the app crate, once its system packages are known
- [ ] A tempo tap button
- [ ] Show a per-track level meter in the grid
- [ ] A second demo project in a different style
- [ ] Rename and recolour tracks in the UI
