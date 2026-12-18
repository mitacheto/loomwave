//! A small starter set so the app makes sound with no samples or files.

use crate::instrument::InstrumentKind;
use crate::project::{ClipDef, Note, Project, TrackDef};

const KICK: u8 = 36;
const SNARE: u8 = 38;
const CLOSED_HAT: u8 = 42;
const OPEN_HAT: u8 = 46;

fn note(start: f64, length: f64, pitch: u8, velocity: f32) -> Note {
    Note {
        start,
        length,
        pitch,
        velocity,
    }
}

fn clip(name: &str, length_beats: f64, notes: Vec<Note>) -> Option<ClipDef> {
    Some(ClipDef {
        name: name.to_owned(),
        length_beats,
        notes,
    })
}

/// Three tracks (drums, bass, keys) in A minor, three rows of clips.
pub fn demo_project() -> Project {
    Project {
        tempo: 122.0,
        tracks: vec![
            TrackDef {
                name: "Drums".into(),
                instrument: InstrumentKind::Drums,
                slots: vec![pulse(), broken(), hats_only(), None],
            },
            TrackDef {
                name: "Bass".into(),
                instrument: InstrumentKind::Bass,
                slots: vec![offbeat_bass(), climbing_bass(), sub_hold(), None],
            },
            TrackDef {
                name: "Keys".into(),
                instrument: InstrumentKind::Keys,
                slots: vec![held_chords(), chord_stabs(), None, None],
            },
        ],
    }
}

fn pulse() -> Option<ClipDef> {
    let mut notes = Vec::new();
    for beat in 0..4 {
        let b = f64::from(beat);
        notes.push(note(b, 0.25, KICK, 1.0));
        notes.push(note(b + 0.5, 0.25, OPEN_HAT, 0.55));
        notes.push(note(b + 0.25, 0.1, CLOSED_HAT, 0.35));
        notes.push(note(b + 0.75, 0.1, CLOSED_HAT, 0.3));
    }
    notes.push(note(1.0, 0.25, SNARE, 0.8));
    notes.push(note(3.0, 0.25, SNARE, 0.8));
    clip("Pulse", 4.0, notes)
}

fn broken() -> Option<ClipDef> {
    let mut notes = vec![
        note(0.0, 0.25, KICK, 1.0),
        note(0.75, 0.25, KICK, 0.7),
        note(2.5, 0.25, KICK, 0.9),
        note(1.0, 0.25, SNARE, 0.85),
        note(3.0, 0.25, SNARE, 0.85),
        note(3.75, 0.1, SNARE, 0.35),
    ];
    for step in 0..8 {
        notes.push(note(f64::from(step) * 0.5, 0.1, CLOSED_HAT, 0.4));
    }
    clip("Broken", 4.0, notes)
}

fn hats_only() -> Option<ClipDef> {
    let notes = (0..16)
        .map(|step| {
            let accent = if step % 4 == 2 { 0.6 } else { 0.3 };
            note(f64::from(step) * 0.25, 0.1, CLOSED_HAT, accent)
        })
        .collect();
    clip("Hats only", 4.0, notes)
}

fn offbeat_bass() -> Option<ClipDef> {
    let notes = (0..4)
        .map(|b| note(f64::from(b) + 0.5, 0.4, 45, 0.85))
        .collect();
    clip("Offbeat A", 4.0, notes)
}

fn climbing_bass() -> Option<ClipDef> {
    let line = [
        (0.0, 0.75, 45),
        (1.0, 0.5, 45),
        (1.5, 0.5, 48),
        (2.0, 0.75, 50),
        (3.0, 0.5, 52),
        (3.5, 0.5, 50),
        (4.0, 0.75, 41),
        (5.0, 0.5, 41),
        (5.5, 0.5, 43),
        (6.0, 1.0, 45),
        (7.0, 0.5, 43),
        (7.5, 0.5, 40),
    ];
    let notes = line.iter().map(|&(s, l, p)| note(s, l, p, 0.8)).collect();
    clip("Climb", 8.0, notes)
}

fn sub_hold() -> Option<ClipDef> {
    clip(
        "Sub hold",
        8.0,
        vec![note(0.0, 3.5, 33, 0.9), note(4.0, 3.5, 29, 0.9)],
    )
}

/// A minor, F, C over G, G: one bar each.
const PROGRESSION: [[u8; 3]; 4] = [[57, 60, 64], [53, 57, 60], [55, 60, 64], [55, 59, 62]];

fn held_chords() -> Option<ClipDef> {
    let notes = chord_notes(|bar| vec![(bar * 4.0, 3.5)]);
    clip("Chords", 16.0, notes)
}

fn chord_stabs() -> Option<ClipDef> {
    let notes = chord_notes(|bar| vec![(bar * 4.0 + 0.5, 0.25), (bar * 4.0 + 2.5, 0.25)]);
    clip("Stabs", 16.0, notes)
}

fn chord_notes(hits: impl Fn(f64) -> Vec<(f64, f64)>) -> Vec<Note> {
    let mut notes = Vec::new();
    for (bar, chord) in PROGRESSION.iter().enumerate() {
        for (start, length) in hits(bar as f64) {
            notes.extend(chord.iter().map(|&p| note(start, length, p, 0.6)));
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_project_is_valid() {
        assert_eq!(demo_project().validate(), Ok(()));
    }
}
