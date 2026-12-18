//! The project description the UI builds and the engine loads.

use std::fmt;

use crate::command::{MAX_SLOTS, MAX_TEMPO, MAX_TRACKS, MIN_TEMPO};
use crate::instrument::InstrumentKind;

/// Longest clip allowed, in beats (64 bars of 4/4).
pub const MAX_CLIP_BEATS: f64 = 256.0;

/// Shortest clip allowed, in beats.
pub const MIN_CLIP_BEATS: f64 = 0.25;
/// Shortest note allowed, in beats (a 64th of a beat).
pub const MIN_NOTE_BEATS: f64 = 1.0 / 64.0;

/// One note in a clip. Times are in beats from the clip start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub start: f64,
    pub length: f64,
    pub pitch: u8,
    /// From just above 0.0 to 1.0.
    pub velocity: f32,
}

/// A looping pattern of notes.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipDef {
    pub name: String,
    pub length_beats: f64,
    pub notes: Vec<Note>,
}

/// A track: one instrument and a column of clip slots.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackDef {
    pub name: String,
    pub instrument: InstrumentKind,
    pub slots: Vec<Option<ClipDef>>,
}

/// Everything the engine needs to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub tempo: f64,
    pub tracks: Vec<TrackDef>,
}

/// Why a project can't be loaded.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectError {
    NoTracks,
    TooManyTracks(usize),
    TooManySlots {
        track: usize,
        slots: usize,
    },
    TempoOutOfRange(f64),
    BadClipLength {
        track: usize,
        slot: usize,
        length: f64,
    },
    BadNote {
        track: usize,
        slot: usize,
        note: usize,
        reason: &'static str,
    },
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTracks => write!(f, "the project has no tracks"),
            Self::TooManyTracks(n) => write!(f, "{n} tracks; the most is {MAX_TRACKS}"),
            Self::TooManySlots { track, slots } => {
                write!(
                    f,
                    "track {track} has {slots} slots; the most is {MAX_SLOTS}"
                )
            }
            Self::TempoOutOfRange(t) => {
                write!(f, "tempo {t} is outside {MIN_TEMPO}-{MAX_TEMPO} BPM")
            }
            Self::BadClipLength {
                track,
                slot,
                length,
            } => write!(
                f,
                "clip at track {track}, slot {slot} is {length} beats; it must be {MIN_CLIP_BEATS} to {MAX_CLIP_BEATS}"
            ),
            Self::BadNote {
                track,
                slot,
                note,
                reason,
            } => {
                write!(f, "note {note} in track {track}, slot {slot}: {reason}")
            }
        }
    }
}

impl std::error::Error for ProjectError {}

impl Project {
    /// Checks every limit the engine relies on.
    pub fn validate(&self) -> Result<(), ProjectError> {
        if self.tracks.is_empty() {
            return Err(ProjectError::NoTracks);
        }
        if self.tracks.len() > MAX_TRACKS {
            return Err(ProjectError::TooManyTracks(self.tracks.len()));
        }
        if !tempo_in_range(self.tempo) {
            return Err(ProjectError::TempoOutOfRange(self.tempo));
        }
        for (track, def) in self.tracks.iter().enumerate() {
            validate_track(track, def)?;
        }
        Ok(())
    }

    /// The number of slot rows: the longest track's slot count.
    pub fn slot_count(&self) -> usize {
        self.tracks.iter().map(|t| t.slots.len()).max().unwrap_or(0)
    }
}

pub(crate) fn tempo_in_range(tempo: f64) -> bool {
    tempo.is_finite() && (MIN_TEMPO..=MAX_TEMPO).contains(&tempo)
}

fn validate_track(track: usize, def: &TrackDef) -> Result<(), ProjectError> {
    if def.slots.len() > MAX_SLOTS {
        return Err(ProjectError::TooManySlots {
            track,
            slots: def.slots.len(),
        });
    }
    for (slot, clip) in def.slots.iter().enumerate() {
        let Some(clip) = clip else { continue };
        let length = clip.length_beats;
        if !(length.is_finite() && (MIN_CLIP_BEATS..=MAX_CLIP_BEATS).contains(&length)) {
            return Err(ProjectError::BadClipLength {
                track,
                slot,
                length,
            });
        }
        for (index, note) in clip.notes.iter().enumerate() {
            validate_note(note, length).map_err(|reason| ProjectError::BadNote {
                track,
                slot,
                note: index,
                reason,
            })?;
        }
    }
    Ok(())
}

fn validate_note(note: &Note, clip_length: f64) -> Result<(), &'static str> {
    if !(note.start.is_finite() && note.start >= 0.0 && note.start < clip_length) {
        return Err("start must be inside the clip");
    }
    if !(note.length.is_finite() && note.length >= MIN_NOTE_BEATS) {
        return Err("length must be at least 1/64 beat");
    }
    if note.pitch > 127 {
        return Err("pitch must be 0-127");
    }
    if !(note.velocity.is_finite() && note.velocity > 0.0 && note.velocity <= 1.0) {
        return Err("velocity must be above 0 and at most 1");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_with(notes: Vec<Note>, length_beats: f64) -> Project {
        Project {
            tempo: 120.0,
            tracks: vec![TrackDef {
                name: "t".into(),
                instrument: InstrumentKind::Bass,
                slots: vec![Some(ClipDef {
                    name: "c".into(),
                    length_beats,
                    notes,
                })],
            }],
        }
    }

    fn note(start: f64, pitch: u8, velocity: f32) -> Note {
        Note {
            start,
            length: 1.0,
            pitch,
            velocity,
        }
    }

    #[test]
    fn accepts_a_valid_project() {
        assert_eq!(
            project_with(vec![note(0.0, 60, 0.8)], 4.0).validate(),
            Ok(())
        );
    }

    #[test]
    fn rejects_bad_notes_and_lengths() {
        let start_outside = project_with(vec![note(4.0, 60, 0.8)], 4.0);
        assert!(matches!(
            start_outside.validate(),
            Err(ProjectError::BadNote { .. })
        ));
        let bad_pitch = project_with(vec![note(0.0, 128, 0.8)], 4.0);
        assert!(matches!(
            bad_pitch.validate(),
            Err(ProjectError::BadNote { .. })
        ));
        let silent = project_with(vec![note(0.0, 60, 0.0)], 4.0);
        assert!(matches!(
            silent.validate(),
            Err(ProjectError::BadNote { .. })
        ));
        let empty_clip = project_with(vec![], 0.0);
        assert!(matches!(
            empty_clip.validate(),
            Err(ProjectError::BadClipLength { .. })
        ));
    }

    #[test]
    fn rejects_clips_and_notes_below_the_minimums() {
        let short_clip = project_with(vec![], MIN_CLIP_BEATS / 2.0);
        assert!(matches!(
            short_clip.validate(),
            Err(ProjectError::BadClipLength { .. })
        ));
        let tiny = Note {
            start: 0.0,
            length: MIN_NOTE_BEATS / 2.0,
            pitch: 60,
            velocity: 0.5,
        };
        assert!(matches!(
            project_with(vec![tiny], 4.0).validate(),
            Err(ProjectError::BadNote { .. })
        ));
        let edge = Note {
            length: MIN_NOTE_BEATS,
            ..tiny
        };
        assert_eq!(project_with(vec![edge], MIN_CLIP_BEATS).validate(), Ok(()));
    }

    #[test]
    fn rejects_bad_tempo_and_track_counts() {
        let mut project = project_with(vec![], 4.0);
        project.tempo = f64::NAN;
        assert!(matches!(
            project.validate(),
            Err(ProjectError::TempoOutOfRange(_))
        ));
        project.tempo = 120.0;
        project.tracks = vec![project.tracks[0].clone(); MAX_TRACKS + 1];
        assert_eq!(
            project.validate(),
            Err(ProjectError::TooManyTracks(MAX_TRACKS + 1))
        );
        project.tracks.clear();
        assert_eq!(project.validate(), Err(ProjectError::NoTracks));
    }
}
