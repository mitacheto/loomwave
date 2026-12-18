//! A track's preallocated stereo buffers and the events queued for them.

use super::source::Source;
use crate::command::MAX_BLOCK;
use crate::event::{NoteAction, TimedEvent};

/// Events a track holds before it renders early to make room.
const EVENT_CAPACITY: usize = 256;

pub struct BlockBuffer {
    /// Pending events, offsets counted from `rendered`.
    events: Vec<TimedEvent>,
    /// Frames of the current block already rendered.
    rendered: usize,
    left: Box<[f32]>,
    right: Box<[f32]>,
}

impl BlockBuffer {
    pub fn new() -> Self {
        Self {
            events: Vec::with_capacity(EVENT_CAPACITY),
            rendered: 0,
            left: vec![0.0; MAX_BLOCK].into_boxed_slice(),
            right: vec![0.0; MAX_BLOCK].into_boxed_slice(),
        }
    }

    /// Queues `action` at frame `offset` of the block. A full queue is
    /// rendered up to `offset` first, splitting the block there, so the
    /// queue never grows.
    pub fn push(&mut self, instrument: &mut Source, offset: usize, action: NoteAction) {
        let offset = offset.clamp(self.rendered, MAX_BLOCK);
        if self.events.len() == self.events.capacity() {
            self.flush(instrument, offset);
        }
        self.events.push(TimedEvent {
            offset: offset - self.rendered,
            action,
        });
    }

    /// Renders from where the block stands up to frame `to`.
    pub fn flush(&mut self, instrument: &mut Source, to: usize) {
        let to = to.clamp(self.rendered, MAX_BLOCK);
        let from = self.rendered;
        instrument.process(
            &self.events,
            &mut self.left[from..to],
            &mut self.right[from..to],
        );
        self.events.clear();
        self.rendered = to;
    }

    pub fn output(&self, frame: usize) -> (f32, f32) {
        (self.left[frame], self.right[frame])
    }

    pub fn reset(&mut self) {
        self.events.clear();
        self.rendered = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Instrument, InstrumentKind};

    /// More events than the queue holds: the block splits early, but the
    /// sound is the same as rendering every event in one pass.
    #[test]
    fn a_full_queue_splits_the_block_without_changing_the_sound() {
        let actions: Vec<TimedEvent> = (0..600)
            .map(|i| TimedEvent {
                offset: i * MAX_BLOCK / 600,
                action: if i % 2 == 0 {
                    NoteAction::On {
                        pitch: 48 + (i % 24) as u8,
                        velocity: 0.8,
                    }
                } else {
                    NoteAction::Off {
                        pitch: 48 + ((i - 1) % 24) as u8,
                    }
                },
            })
            .collect();

        let mut direct = Instrument::new(InstrumentKind::Keys, 48_000.0);
        let (mut l, mut r) = (vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK]);
        direct.process(&actions, &mut l, &mut r);

        let mut queued = Source::BuiltIn(Box::new(Instrument::new(InstrumentKind::Keys, 48_000.0)));
        let mut block = BlockBuffer::new();
        for event in &actions {
            block.push(&mut queued, event.offset, event.action);
        }
        block.flush(&mut queued, MAX_BLOCK);

        assert!(l.iter().any(|s| s.abs() > 1e-3));
        for (frame, expected) in l.iter().enumerate() {
            assert_eq!(block.output(frame), (*expected, r[frame]), "frame {frame}");
        }
    }
}
