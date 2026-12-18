//! The built-in sound sources.

mod drums;
mod envelope;
mod synth;

use crate::clip::{EventKind, NoteEvent};
use drums::DrumKit;
use synth::Synth;

/// Which sound a track plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstrumentKind {
    Drums,
    Bass,
    Keys,
}

/// A track's sound source. An enum, so calls need no dynamic dispatch.
#[derive(Clone, Debug)]
pub enum Instrument {
    Drums(DrumKit),
    /// Boxed (once, at load) because it is much larger than the drum kit.
    Synth(Box<Synth>),
}

impl Instrument {
    pub fn new(kind: InstrumentKind, sample_rate: f64) -> Self {
        match kind {
            InstrumentKind::Drums => Self::Drums(DrumKit::new(sample_rate)),
            InstrumentKind::Bass | InstrumentKind::Keys => {
                Self::Synth(Box::new(Synth::new(kind, sample_rate)))
            }
        }
    }

    pub fn handle(&mut self, event: NoteEvent) {
        match event.kind {
            EventKind::NoteOn { velocity } => self.note_on(event.pitch, velocity),
            EventKind::NoteOff => self.note_off(event.pitch),
        }
    }

    pub fn note_on(&mut self, pitch: u8, velocity: f32) {
        match self {
            Self::Drums(kit) => kit.note_on(pitch, velocity),
            Self::Synth(synth) => synth.note_on(pitch, velocity),
        }
    }

    pub fn note_off(&mut self, pitch: u8) {
        if let Self::Synth(synth) = self {
            synth.note_off(pitch);
        }
    }

    pub fn all_notes_off(&mut self) {
        if let Self::Synth(synth) = self {
            synth.all_notes_off();
        }
    }

    pub fn render(&mut self) -> f32 {
        match self {
            Self::Drums(kit) => kit.render(),
            Self::Synth(synth) => synth.render(),
        }
    }
}

#[cfg(test)]
mod tests;
