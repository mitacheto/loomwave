//! One track: an instrument, a column of clips and what is playing now.

use crate::clip::{Clip, ClipCursor, NoteEvent};
use crate::command::{Pending, TrackStatus};
use crate::instrument::Instrument;
use crate::project::TrackDef;

pub struct Track {
    instrument: Instrument,
    slots: Vec<Option<Clip>>,
    active: Option<(usize, ClipCursor)>,
    pending: Pending,
}

impl Track {
    pub fn new(def: &TrackDef, sample_rate: f64) -> Self {
        Self {
            instrument: Instrument::new(def.instrument, sample_rate),
            slots: def
                .slots
                .iter()
                .map(|s| s.as_ref().map(Clip::from_def))
                .collect(),
            active: None,
            pending: Pending::Nothing,
        }
    }

    /// Plans to start a slot at the next bar. An empty slot means stop.
    pub fn queue_clip(&mut self, slot: usize) {
        let filled = self.slots.get(slot).is_some_and(Option::is_some);
        self.pending = if filled {
            Pending::Clip(slot)
        } else {
            Pending::Stop
        };
    }

    pub fn queue_stop(&mut self) {
        self.pending = Pending::Stop;
    }

    /// Carries out the pending action, starting any new clip at `bar_beat`.
    pub fn apply_pending(&mut self, bar_beat: f64) {
        match std::mem::take(&mut self.pending) {
            Pending::Nothing => {}
            Pending::Clip(slot) => {
                self.instrument.all_notes_off();
                self.active = Some((slot, ClipCursor::new(bar_beat)));
            }
            Pending::Stop => {
                self.instrument.all_notes_off();
                self.active = None;
            }
        }
    }

    /// Stops the clip and forgets any pending action. Tails ring out.
    pub fn stop_now(&mut self) {
        self.pending = Pending::Nothing;
        self.active = None;
        self.instrument.all_notes_off();
    }

    /// Plays the events due at `beat`, reporting each to `observe`.
    pub fn tick(&mut self, beat: f64, tol: f64, mut observe: impl FnMut(NoteEvent)) {
        let Some((slot, cursor)) = self.active.as_mut() else {
            return;
        };
        let Some(Some(clip)) = self.slots.get(*slot) else {
            return;
        };
        let instrument = &mut self.instrument;
        cursor.advance(clip, beat, tol, |event| {
            instrument.handle(event);
            observe(event);
        });
    }

    pub fn render(&mut self) -> f32 {
        self.instrument.render()
    }

    pub fn status(&self) -> TrackStatus {
        TrackStatus {
            playing: self.active.map(|(slot, _)| slot),
            pending: self.pending,
        }
    }
}
