//! One track: an instrument, a column of clips and what is playing now.

mod block;
mod source;

use crate::clip::{Clip, ClipCursor, EventKind, NoteEvent};
use crate::command::{Pending, TrackStatus};
use crate::event::NoteAction;
use crate::instrument::Instrument;
use crate::project::TrackDef;
use block::BlockBuffer;
pub use source::Source;

pub struct Track {
    instrument: Source,
    slots: Vec<Option<Clip>>,
    active: Option<(usize, ClipCursor)>,
    pending: Pending,
    block: BlockBuffer,
}

impl Track {
    pub fn new(def: &TrackDef, sample_rate: f64) -> Self {
        Self {
            instrument: Source::BuiltIn(Box::new(Instrument::new(def.instrument, sample_rate))),
            slots: def
                .slots
                .iter()
                .map(|s| s.as_ref().map(Clip::from_def))
                .collect(),
            active: None,
            pending: Pending::Nothing,
            block: BlockBuffer::new(),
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

    /// Carries out the pending action at frame `offset` of this block,
    /// starting any new clip at `bar_beat`.
    pub fn apply_pending(&mut self, bar_beat: f64, offset: usize) {
        match std::mem::take(&mut self.pending) {
            Pending::Nothing => {}
            Pending::Clip(slot) => {
                self.block
                    .push(&mut self.instrument, offset, NoteAction::AllOff);
                self.active = Some((slot, ClipCursor::new(bar_beat)));
            }
            Pending::Stop => {
                self.block
                    .push(&mut self.instrument, offset, NoteAction::AllOff);
                self.active = None;
            }
        }
    }

    /// Stops the clip from the start of the next block and forgets any
    /// pending action. Tails ring out.
    pub fn stop_now(&mut self) {
        self.pending = Pending::Nothing;
        self.active = None;
        self.block.push(&mut self.instrument, 0, NoteAction::AllOff);
    }

    /// Queues the events due at `beat` for frame `offset`, reporting each to `observe`.
    pub fn tick(&mut self, beat: f64, tol: f64, offset: usize, mut observe: impl FnMut(NoteEvent)) {
        let Some((slot, cursor)) = self.active.as_mut() else {
            return;
        };
        let Some(Some(clip)) = self.slots.get(*slot) else {
            return;
        };
        let (instrument, block) = (&mut self.instrument, &mut self.block);
        cursor.advance(clip, beat, tol, |event| {
            block.push(instrument, offset, to_action(event));
            observe(event);
        });
    }

    /// Puts `source` in place of the current instrument, which is stopped
    /// and returned. Notes still queued for this block go to `source`.
    pub fn replace(&mut self, mut source: Source) -> Source {
        std::mem::swap(&mut self.instrument, &mut source);
        source.stop();
        source
    }

    /// Renders the rest of this block, `frames` long.
    pub fn finish_block(&mut self, frames: usize) {
        self.block.flush(&mut self.instrument, frames);
    }

    /// One frame of the block just finished, as (left, right).
    pub fn output(&self, frame: usize) -> (f32, f32) {
        self.block.output(frame)
    }

    /// Readies the track for the next block.
    pub fn begin_block(&mut self) {
        self.block.reset();
    }

    pub fn status(&self) -> TrackStatus {
        TrackStatus {
            playing: self.active.map(|(slot, _)| slot),
            pending: self.pending,
        }
    }
}

fn to_action(event: NoteEvent) -> NoteAction {
    match event.kind {
        EventKind::NoteOn { velocity } => NoteAction::On {
            pitch: event.pitch,
            velocity,
        },
        EventKind::NoteOff => NoteAction::Off { pitch: event.pitch },
    }
}
