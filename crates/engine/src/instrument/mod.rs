//! The built-in sound sources.

mod drums;
mod envelope;
mod synth;

use crate::event::{NoteAction, TimedEvent};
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

    /// Renders a block, applying each event at its frame. The sound is mono,
    /// so both channels get the same samples.
    pub fn process(&mut self, events: &[TimedEvent], left: &mut [f32], right: &mut [f32]) {
        let mut frame = 0;
        for event in events {
            let until = event.offset.clamp(frame, left.len());
            self.render_into(&mut left[frame..until], &mut right[frame..until]);
            frame = until;
            self.apply(event.action);
        }
        self.render_into(&mut left[frame..], &mut right[frame..]);
    }

    fn render_into(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let sample = self.render();
            *l = sample;
            *r = sample;
        }
    }

    fn apply(&mut self, action: NoteAction) {
        match action {
            NoteAction::On { pitch, velocity } => self.note_on(pitch, velocity),
            NoteAction::Off { pitch } => self.note_off(pitch),
            NoteAction::AllOff => self.all_notes_off(),
        }
    }
}

#[cfg(test)]
mod tests;
