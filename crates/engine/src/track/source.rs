//! What a track plays: a built-in instrument or an external one.

use crate::event::TimedEvent;
use crate::external::ExternalInstrument;
use crate::instrument::Instrument;

pub enum Source {
    /// Boxed so a swap stays small to move through the ring.
    BuiltIn(Box<Instrument>),
    External(Box<dyn ExternalInstrument>),
}

impl Source {
    pub fn process(&mut self, events: &[TimedEvent], left: &mut [f32], right: &mut [f32]) {
        match self {
            Self::BuiltIn(instrument) => instrument.process(events, left, right),
            Self::External(instrument) => instrument.process(events, left, right),
        }
    }

    /// Readies the source to leave the audio thread.
    pub fn stop(&mut self) {
        if let Self::External(instrument) = self {
            instrument.stop();
        }
    }
}
