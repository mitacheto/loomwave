use super::*;
use crate::demo::demo_project;
use crate::instrument::InstrumentKind;
use crate::project::{ClipDef, Note, TrackDef};

const SR: f64 = 48_000.0;
const BAR: u64 = 96_000;

fn clip(name: &str, pitch: u8, length: f64) -> Option<ClipDef> {
    Some(ClipDef {
        name: name.into(),
        length_beats: 4.0,
        notes: vec![Note {
            start: 0.0,
            length,
            pitch,
            velocity: 0.9,
        }],
    })
}

fn test_project() -> Project {
    Project {
        tempo: 120.0,
        tracks: vec![
            TrackDef {
                name: "Drums".into(),
                instrument: InstrumentKind::Drums,
                slots: vec![clip("Kick", 36, 0.25), clip("Snare", 38, 0.25), None],
            },
            TrackDef {
                name: "Bass".into(),
                instrument: InstrumentKind::Bass,
                slots: vec![clip("A", 45, 1.0), None, None],
            },
        ],
    }
}

fn start() -> (Engine, EngineHandle) {
    create(&test_project(), SR).expect("test project is valid")
}

/// Renders mono frames in blocks of `block`, ending exactly at `target` frames.
fn render_to(engine: &mut Engine, block: usize, target: u64) -> Vec<f32> {
    let mut all = Vec::new();
    while engine.frame < target {
        let n = block.min((target - engine.frame) as usize);
        let mut buf = vec![0.0; n];
        engine.process(&mut buf, 1);
        all.extend(buf);
    }
    all
}

/// Renders one more block and returns the snapshot it published.
///
/// The status queue holds 64 snapshots and drops new ones when full, so stale
/// ones are drained first.
fn fresh_status(engine: &mut Engine, handle: &mut EngineHandle) -> Status {
    handle.latest_status();
    render_to(engine, 64, engine.frame + 64);
    handle.latest_status().expect("one snapshot per block")
}

fn ons(engine: &Engine, track: usize) -> Vec<(u64, u8)> {
    engine
        .note_log
        .iter()
        .filter(|l| l.track == track && matches!(l.event.kind, EventKind::NoteOn { .. }))
        .map(|l| (l.frame, l.event.pitch))
        .collect()
}

#[test]
fn launch_while_stopped_starts_on_frame_zero() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 1, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 64);
    assert_eq!(ons(&engine, 1), vec![(0, 45)]);
    let status = handle.latest_status().expect("a status per block");
    assert!(status.playing);
    assert_eq!(status.tracks[1].playing, Some(0));
}

#[test]
fn launch_timing_is_independent_of_block_size() {
    for block in [1, 64, 441, 512] {
        let (mut engine, mut handle) = start();
        handle.send(Command::Launch { track: 0, slot: 0 }).unwrap();
        render_to(&mut engine, block, 36_000);
        handle.send(Command::Launch { track: 1, slot: 0 }).unwrap();
        render_to(&mut engine, block, 100_000);
        assert_eq!(ons(&engine, 1), vec![(BAR, 45)], "block {block}");
        assert_eq!(ons(&engine, 0), vec![(0, 36), (BAR, 36)], "block {block}");
    }
}

#[test]
fn tempo_change_mid_bar_moves_the_next_bar() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 0, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 24_000);
    handle.send(Command::SetTempo(60.0)).unwrap();
    handle.send(Command::Launch { track: 1, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 200_000);
    assert_eq!(ons(&engine, 1), vec![(168_000, 45)]);
}

#[test]
fn play_after_stop_restarts_with_nothing_playing() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 0, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 1000);
    handle.send(Command::Stop).unwrap();
    render_to(&mut engine, 64, 2000);
    let before = engine.note_log.len();
    handle.send(Command::Play).unwrap();
    render_to(&mut engine, 64, 2000 + 63);
    let status = fresh_status(&mut engine, &mut handle);
    assert_eq!(engine.note_log.len(), before);
    assert!(status.playing);
    assert!(status.tracks.iter().all(|t| t.playing.is_none()));
    assert!(status.beat < 0.01, "beat {}", status.beat);
}

#[test]
fn play_while_playing_is_ignored() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 0, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 24_000);
    handle.send(Command::Play).unwrap();
    let status = fresh_status(&mut engine, &mut handle);
    assert!(status.beat > 0.99, "beat {}", status.beat);
    assert_eq!(status.tracks[0].playing, Some(0));
}

#[test]
fn status_is_always_the_newest_even_if_unread() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 0, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 200 * 64);
    let status = handle.latest_status().unwrap();
    let expected = (200 * 64) as f64 / 24_000.0;
    assert!(
        (status.beat - expected).abs() < 1e-6,
        "beat {} vs {expected}",
        status.beat
    );
    assert_eq!(
        handle.latest_status(),
        None,
        "nothing new since the last read"
    );
}

#[test]
fn non_finite_samples_become_silence() {
    assert_eq!(sanitize(f32::NAN), 0.0);
    assert_eq!(sanitize(f32::INFINITY), 0.0);
    assert_eq!(sanitize(3.0), 1.0);
    assert_eq!(sanitize(-0.25), -0.25);
}

#[test]
fn smoothed_gain_lands_exactly_on_its_target() {
    let (mut engine, mut handle) = start();
    handle.send(Command::SetMasterGain(0.0)).unwrap();
    render_to(&mut engine, 512, 48_000);
    assert_eq!(engine.gain, 0.0);
}

#[test]
fn replacement_waits_for_the_next_bar() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 0, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 24_000);
    handle.send(Command::Launch { track: 0, slot: 1 }).unwrap();
    let status = fresh_status(&mut engine, &mut handle);
    assert_eq!(status.tracks[0].playing, Some(0));
    assert_eq!(status.tracks[0].pending, Pending::Clip(1));
    render_to(&mut engine, 64, 200_000);
    assert_eq!(ons(&engine, 0), vec![(0, 36), (BAR, 38), (2 * BAR, 38)]);
}

#[test]
fn stop_track_waits_for_the_bar() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 0, slot: 0 }).unwrap();
    render_to(&mut engine, 64, 1000);
    handle.send(Command::StopTrack(0)).unwrap();
    let status = fresh_status(&mut engine, &mut handle);
    assert_eq!(status.tracks[0].playing, Some(0));
    assert_eq!(status.tracks[0].pending, Pending::Stop);
    render_to(&mut engine, 64, 250_000);
    assert_eq!(ons(&engine, 0), vec![(0, 36)]);
    assert_eq!(
        fresh_status(&mut engine, &mut handle).tracks[0].playing,
        None
    );
}

#[test]
fn stop_track_while_stopped_does_nothing() {
    let (mut engine, mut handle) = start();
    handle.send(Command::StopTrack(0)).unwrap();
    render_to(&mut engine, 64, 64);
    assert!(!handle.latest_status().unwrap().playing);
}

#[test]
fn scene_launch_while_stopped_plays_filled_slots_only() {
    let (mut engine, mut handle) = start();
    handle.send(Command::LaunchScene(1)).unwrap();
    render_to(&mut engine, 64, 64);
    assert_eq!(ons(&engine, 0), vec![(0, 38)]);
    assert!(ons(&engine, 1).is_empty());
    let status = handle.latest_status().unwrap();
    assert!(status.playing);
    assert_eq!(status.tracks[0].playing, Some(1));
    assert_eq!(status.tracks[1].playing, None);
}

#[test]
fn demo_renders_clean_audio_then_decays_to_silence() {
    let project = demo_project();
    let (mut engine, mut handle) = create(&project, SR).unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    let bars = 4 * BAR;
    let out = render_to(&mut engine, 512, bars);
    assert!(out.iter().all(|s| s.is_finite()));
    assert!(out.iter().all(|s| s.abs() <= 1.0));
    let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt();
    assert!(rms > 0.01, "rms {rms}");
    handle.send(Command::Stop).unwrap();
    let tail = render_to(&mut engine, 512, bars + 96_000);
    let last_half_second = &tail[tail.len() - 24_000..];
    assert!(last_half_second.iter().all(|s| s.abs() < 1e-4));
}

#[test]
fn handle_rejects_commands_that_do_not_fit_the_project() {
    let (_engine, mut handle) = start();
    assert_eq!(
        handle.send(Command::Launch { track: 5, slot: 0 }),
        Err(SendError::NoSuchTrack(5))
    );
    assert_eq!(
        handle.send(Command::Launch { track: 0, slot: 9 }),
        Err(SendError::NoSuchSlot { track: 0, slot: 9 })
    );
    assert_eq!(
        handle.send(Command::Launch { track: 1, slot: 1 }),
        Err(SendError::EmptySlot { track: 1, slot: 1 })
    );
    assert_eq!(
        handle.send(Command::StopTrack(2)),
        Err(SendError::NoSuchTrack(2))
    );
    assert_eq!(
        handle.send(Command::LaunchScene(3)),
        Err(SendError::NoSuchRow(3))
    );
    assert_eq!(
        handle.send(Command::SetTempo(5.0)),
        Err(SendError::TempoOutOfRange(5.0))
    );
    assert!(matches!(
        handle.send(Command::SetTempo(f64::NAN)),
        Err(SendError::TempoOutOfRange(_))
    ));
    assert_eq!(
        handle.send(Command::SetMasterGain(1.5)),
        Err(SendError::GainOutOfRange(1.5))
    );
    assert!(matches!(
        handle.send(Command::SetMasterGain(f32::NAN)),
        Err(SendError::GainOutOfRange(_))
    ));
    assert_eq!(handle.send(Command::SetTempo(140.0)), Ok(()));
}

#[test]
fn queue_reports_full_after_256_unprocessed_commands() {
    let (_engine, mut handle) = start();
    for _ in 0..256 {
        handle.send(Command::Stop).unwrap();
    }
    assert_eq!(handle.send(Command::Stop), Err(SendError::QueueFull));
}

#[test]
fn bad_sample_rates_are_rejected() {
    for rate in [0.0, -44_100.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            create(&test_project(), rate),
            Err(CreateError::BadSampleRate(_))
        ));
    }
}

#[test]
fn invalid_projects_are_rejected() {
    let mut project = test_project();
    project.tracks.clear();
    assert!(matches!(
        create(&project, SR),
        Err(CreateError::Project(ProjectError::NoTracks))
    ));
}

#[test]
fn process_handles_odd_buffers() {
    let (mut engine, _handle) = start();
    let mut none: [f32; 0] = [];
    engine.process(&mut none, 2);
    let mut zero_channels = [1.0f32; 4];
    engine.process(&mut zero_channels, 0);
    assert_eq!(zero_channels, [1.0; 4]);
    let mut partial = [1.0f32; 5];
    engine.process(&mut partial, 2);
    assert_eq!(partial[4], 0.0);
}

#[test]
fn built_in_instruments_play_the_same_on_left_and_right() {
    let (mut engine, mut handle) = start();
    handle.send(Command::Launch { track: 1, slot: 0 }).unwrap();
    let mut buf = vec![0.0f32; 2 * 2000];
    engine.process(&mut buf, 2);
    assert!(buf.iter().any(|s| s.abs() > 1e-3));
    assert!(buf.as_chunks::<2>().0.iter().all(|f| f[0] == f[1]));
}
