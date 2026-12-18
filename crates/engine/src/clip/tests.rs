use super::*;
use crate::project::{ClipDef, Note};

const TOL: f64 = 1e-9;

fn def(length: f64, notes: &[(f64, f64, u8)]) -> ClipDef {
    ClipDef {
        name: "t".into(),
        length_beats: length,
        notes: notes
            .iter()
            .map(|&(start, length, pitch)| Note {
                start,
                length,
                pitch,
                velocity: 0.8,
            })
            .collect(),
    }
}

fn is_on(e: &NoteEvent) -> bool {
    matches!(e.kind, EventKind::NoteOn { .. })
}

/// Steps a fresh cursor from `from` to `to` inclusive and returns "on"/"off" flags.
fn run(clip: &Clip, start: f64, from: f64, to: f64, step: f64) -> Vec<bool> {
    let mut cursor = ClipCursor::new(start);
    let mut fired = Vec::new();
    let mut beat = from;
    while beat <= to + 1e-12 {
        cursor.advance(clip, beat, TOL, |e| fired.push(is_on(&e)));
        beat += step;
    }
    fired
}

#[test]
fn events_sort_by_beat_with_off_before_on() {
    let clip = Clip::from_def(&def(4.0, &[(1.0, 1.0, 60), (0.0, 1.0, 62)]));
    let ev = clip.events();
    assert_eq!(ev.len(), 4);
    let beats: Vec<f64> = ev.iter().map(|e| e.beat).collect();
    assert_eq!(beats, vec![0.0, 1.0, 1.0, 2.0]);
    assert!(
        !is_on(&ev[1]),
        "off at beat 1 must come before on at beat 1"
    );
    assert!(is_on(&ev[2]));
}

#[test]
fn note_past_clip_end_is_cut_at_the_end() {
    let clip = Clip::from_def(&def(2.0, &[(1.5, 4.0, 60)]));
    assert_eq!(clip.length(), 2.0);
    assert_eq!(clip.events().last().map(|e| e.beat), Some(2.0));
}

#[test]
fn two_beat_clip_loops_on_off_on_off_on() {
    let clip = Clip::from_def(&def(2.0, &[(0.0, 1.0, 60)]));
    assert_eq!(
        run(&clip, 0.0, 0.0, 4.0, 0.25),
        vec![true, false, true, false, true]
    );
}

#[test]
fn note_ending_at_clip_end_releases_before_next_loop() {
    let clip = Clip::from_def(&def(1.0, &[(0.0, 1.0, 60)]));
    assert_eq!(
        run(&clip, 0.0, 0.0, 2.0, 0.5),
        vec![true, false, true, false, true]
    );
}

#[test]
fn cursor_fires_nothing_before_its_start() {
    let clip = Clip::from_def(&def(1.0, &[(0.0, 0.5, 60)]));
    assert!(run(&clip, 4.0, 0.0, 3.75, 0.25).is_empty());
}

#[test]
fn jumping_ahead_still_fires_every_loop() {
    let clip = Clip::from_def(&def(1.0, &[(0.0, 0.5, 60)]));
    let mut cursor = ClipCursor::new(0.0);
    let mut ons = 0;
    for beat in [0.0, 3.0] {
        cursor.advance(&clip, beat, TOL, |e| ons += usize::from(is_on(&e)));
    }
    assert_eq!(ons, 4);
}

#[test]
fn velocity_is_carried_on_note_on() {
    let clip = Clip::from_def(&def(1.0, &[(0.0, 0.5, 60)]));
    assert_eq!(clip.events()[0].kind, EventKind::NoteOn { velocity: 0.8 });
}

#[test]
fn enormous_jump_returns_at_once_and_holds_nothing() {
    let clip = Clip::from_def(&def(1.0, &[(0.0, 0.5, 60)]));
    let mut cursor = ClipCursor::new(0.0);
    let mut held = 0i32;
    let mut fired = 0usize;
    let mut count = |e: NoteEvent| {
        held += if is_on(&e) { 1 } else { -1 };
        fired += 1;
    };
    cursor.advance(&clip, 0.0, TOL, &mut count);
    cursor.advance(&clip, 1.0e6 + 0.75, TOL, &mut count);
    assert_eq!(held, 0);
    assert!(fired < 20, "fired {fired} events");
}

#[test]
fn jump_mid_note_releases_what_was_sounding() {
    let clip = Clip::from_def(&def(1.0, &[(0.0, 0.75, 60)]));
    let mut cursor = ClipCursor::new(0.0);
    let mut held = 0i32;
    for beat in [0.5, 5.0e5 + 0.9] {
        cursor.advance(&clip, beat, TOL, |e| held += if is_on(&e) { 1 } else { -1 });
    }
    assert_eq!(held, 0);
}

#[test]
fn overlapping_same_pitch_notes_cut_the_earlier_one_short() {
    let clip = Clip::from_def(&def(4.0, &[(0.0, 3.0, 60), (1.0, 1.0, 60)]));
    let seq: Vec<(f64, bool)> = clip.events().iter().map(|e| (e.beat, is_on(e))).collect();
    assert_eq!(
        seq,
        vec![(0.0, true), (1.0, false), (1.0, true), (2.0, false)]
    );
}

#[test]
fn notes_always_end_after_they_start() {
    let clip = Clip::from_def(&def(
        4.0,
        &[(1.0, 1.0e-300, 60), (2.0, 1.0, 62), (2.0, 0.5, 62)],
    ));
    let mut open = std::collections::HashMap::new();
    for e in clip.events() {
        if is_on(e) {
            assert!(open.insert(e.pitch, e.beat).is_none(), "double on");
        } else {
            let on = open.remove(&e.pitch).expect("off without on");
            assert!(e.beat > on, "off at {} not after on at {on}", e.beat);
        }
    }
    assert!(open.is_empty());
}
