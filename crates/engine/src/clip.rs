//! A clip's note events and the cursor that plays them in a loop.

use crate::project::ClipDef;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventKind {
    NoteOff,
    NoteOn { velocity: f32 },
}

/// A note starting or ending, at a beat counted from the clip start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteEvent {
    pub beat: f64,
    pub pitch: u8,
    pub kind: EventKind,
}

/// Events sorted by time, ready to play. Built before audio starts.
#[derive(Clone, Debug)]
pub struct Clip {
    length: f64,
    events: Vec<NoteEvent>,
}

impl Clip {
    pub fn from_def(def: &ClipDef) -> Self {
        let length = def.length_beats;
        let spans = note_spans(def);
        let mut events = Vec::with_capacity(spans.len() * 2);
        for span in spans {
            let on = EventKind::NoteOn {
                velocity: span.velocity,
            };
            events.push(NoteEvent {
                beat: span.start,
                pitch: span.pitch,
                kind: on,
            });
            events.push(NoteEvent {
                beat: span.end,
                pitch: span.pitch,
                kind: EventKind::NoteOff,
            });
        }
        events.sort_by(|a, b| {
            a.beat
                .total_cmp(&b.beat)
                .then_with(|| rank(a).cmp(&rank(b)))
        });
        Self { length, events }
    }

    #[cfg(test)]
    pub fn length(&self) -> f64 {
        self.length
    }

    #[cfg(test)]
    pub fn events(&self) -> &[NoteEvent] {
        &self.events
    }
}

struct Span {
    start: f64,
    end: f64,
    pitch: u8,
    velocity: f32,
}

/// Each note's start and end, cut to the clip and to the next note of the same
/// pitch, so a later note is never released by an earlier one. A note whose
/// successor starts at the same beat is dropped.
fn note_spans(def: &ClipDef) -> Vec<Span> {
    let mut notes = def.notes.clone();
    notes.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.start.total_cmp(&b.start)));
    let mut spans: Vec<Span> = Vec::with_capacity(notes.len());
    for note in &notes {
        if let Some(last) = spans.last_mut().filter(|s| s.pitch == note.pitch) {
            if note.start <= last.start {
                spans.pop();
            } else {
                last.end = last.end.min(note.start);
            }
        }
        let end = (note.start + note.length).min(def.length_beats);
        let end = if end > note.start {
            end
        } else {
            note.start.next_up()
        };
        spans.push(Span {
            start: note.start,
            end,
            pitch: note.pitch,
            velocity: note.velocity,
        });
    }
    spans
}

/// Note-offs sort first so a repeated pitch releases before it restarts.
fn rank(event: &NoteEvent) -> u8 {
    match event.kind {
        EventKind::NoteOff => 0,
        EventKind::NoteOn { .. } => 1,
    }
}

/// Loops a cursor replays one by one; a bigger jump skips straight ahead.
const MAX_CATCH_UP_LOOPS: u64 = 4;

/// Where a track is in its current clip.
#[derive(Clone, Copy, Debug)]
pub struct ClipCursor {
    start_beat: f64,
    next: usize,
    loop_index: u64,
}

impl ClipCursor {
    pub fn new(start_beat: f64) -> Self {
        Self {
            start_beat,
            next: 0,
            loop_index: 0,
        }
    }

    /// Fires every event due at `beat`, looping the clip as needed.
    pub fn advance(&mut self, clip: &Clip, beat: f64, tol: f64, mut fire: impl FnMut(NoteEvent)) {
        let elapsed = beat - self.start_beat + tol;
        if elapsed < 0.0 {
            return;
        }
        let loops_done = (elapsed / clip.length).floor();
        let position = elapsed - loops_done * clip.length;
        if !position.is_finite() {
            return;
        }
        let loop_now = loops_done as u64;
        if loop_now.saturating_sub(self.loop_index) > MAX_CATCH_UP_LOOPS {
            // Release what the current loop still owes, then skip the rest.
            for event in &clip.events[self.next..] {
                fire(*event);
            }
            self.next = 0;
            self.loop_index = loop_now;
        }
        while self.loop_index < loop_now {
            for event in &clip.events[self.next..] {
                fire(*event);
            }
            self.next = 0;
            self.loop_index += 1;
        }
        while let Some(event) = clip.events.get(self.next) {
            if event.beat > position {
                break;
            }
            fire(*event);
            self.next += 1;
        }
    }
}

#[cfg(test)]
mod tests;
