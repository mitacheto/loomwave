//! Note events with a frame offset inside the block being rendered.

/// What an instrument should do at one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoteAction {
    On {
        pitch: u8,
        velocity: f32,
    },
    Off {
        pitch: u8,
    },
    /// Release every held note; tails ring out.
    AllOff,
}

/// A [`NoteAction`] at `offset` frames into the block passed with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedEvent {
    pub offset: usize,
    pub action: NoteAction,
}
