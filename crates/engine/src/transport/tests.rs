use super::*;

const SR: f64 = 48_000.0;

fn playing(tempo: f64) -> Transport {
    let mut t = Transport::new(SR, tempo);
    t.start();
    t
}

#[test]
fn beats_per_frame_matches_tempo_and_rate() {
    let t = Transport::new(SR, 120.0);
    assert!((t.beats_per_frame() - 1.0 / 24_000.0).abs() < 1e-15);
}

#[test]
fn one_beat_takes_24000_frames_at_120_bpm() {
    let mut t = playing(120.0);
    for _ in 0..24_000 {
        t.advance();
    }
    assert!((t.beat() - 1.0).abs() < 1e-9);
}

#[test]
fn stopped_transport_does_not_move() {
    let mut t = Transport::new(SR, 120.0);
    for _ in 0..1000 {
        t.advance();
    }
    assert_eq!(t.beat(), 0.0);
    assert!(!t.is_playing());
}

#[test]
fn tempo_change_keeps_position_and_changes_speed() {
    let mut t = playing(120.0);
    for _ in 0..24_000 {
        t.advance();
    }
    t.set_tempo(60.0);
    assert!((t.beat() - 1.0).abs() < 1e-9);
    for _ in 0..48_000 {
        t.advance();
    }
    assert!((t.beat() - 2.0).abs() < 1e-9);
}

#[test]
fn stop_then_start_returns_to_beat_zero() {
    let mut t = playing(120.0);
    for _ in 0..5000 {
        t.advance();
    }
    t.stop();
    assert!(!t.is_playing());
    t.start();
    assert!(t.is_playing());
    assert_eq!(t.beat(), 0.0);
}

#[test]
fn tolerance_is_half_a_frame() {
    let t = Transport::new(SR, 120.0);
    assert!((t.tolerance() - 0.5 / 24_000.0).abs() < 1e-15);
}
