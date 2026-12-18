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

    /// Queues `action` at frame `offset` of the block. A full queue makes
    /// room first by rendering up to `offset`, so the queue never grows.
    pub fn push(&mut self, source: &mut Source, offset: usize, action: NoteAction) {
        let offset = offset.clamp(self.rendered, MAX_BLOCK);
        if self.events.len() == self.events.capacity() {
            self.make_room(source, offset);
        }
        self.events.push(TimedEvent {
            offset: offset - self.rendered,
            action,
        });
    }

    /// Renders up to `offset` with the events before it. Events at `offset`
    /// stay queued, so no event lands on the end of a block. If they still
    /// fill the queue, they go out with an empty block, which applies them
    /// right at `offset`.
    fn make_room(&mut self, source: &mut Source, offset: usize) {
        let split = offset - self.rendered;
        let before = self.events.partition_point(|e| e.offset < split);
        let from = self.rendered;
        source.process(
            &self.events[..before],
            &mut self.left[from..offset],
            &mut self.right[from..offset],
        );
        self.events.drain(..before);
        for event in &mut self.events {
            event.offset -= split;
        }
        self.rendered = offset;
        if self.events.len() == self.events.capacity() {
            source.process(&self.events, &mut [], &mut []);
            self.events.clear();
        }
    }

    /// Renders from where the block stands up to frame `to`.
    pub fn flush(&mut self, source: &mut Source, to: usize) {
        let to = to.clamp(self.rendered, MAX_BLOCK);
        let from = self.rendered;
        source.process(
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

    /// Each call's block length and event offsets.
    type Calls = std::sync::Arc<std::sync::Mutex<Vec<(usize, Vec<usize>)>>>;

    struct Recorder(Calls);

    impl crate::external::ExternalInstrument for Recorder {
        fn process(&mut self, events: &[TimedEvent], left: &mut [f32], _: &mut [f32]) {
            let offsets = events.iter().map(|e| e.offset).collect();
            self.0.lock().unwrap().push((left.len(), offsets));
        }
        fn stop(&mut self) {}
        fn into_any(self: Box<Self>) -> Box<dyn std::any::Any + Send> {
            self
        }
    }

    /// An instrument never gets an event at or past the end of its block,
    /// except in an empty block; and no event is lost.
    #[test]
    fn a_split_never_leaves_an_event_at_the_end_of_a_block() {
        let calls: Calls = Default::default();
        let mut source = Source::External(Box::new(Recorder(std::sync::Arc::clone(&calls))));
        let mut block = BlockBuffer::new();
        let off = NoteAction::Off { pitch: 1 };
        for _ in 0..EVENT_CAPACITY + 10 {
            block.push(&mut source, 50, off);
        }
        for _ in 0..EVENT_CAPACITY {
            block.push(&mut source, 300, off);
        }
        block.flush(&mut source, 512);
        let calls = calls.lock().unwrap();
        let mut delivered = 0;
        for (len, offsets) in calls.iter() {
            delivered += offsets.len();
            assert!(
                offsets.iter().all(|o| *o < *len || *len == 0),
                "{len}: {offsets:?}"
            );
        }
        assert_eq!(delivered, 2 * EVENT_CAPACITY + 10);
        let frames: usize = calls.iter().map(|(len, _)| len).sum();
        assert_eq!(frames, 512);
    }
}
