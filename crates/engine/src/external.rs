//! Instruments that live outside the engine, such as plugins.

use std::any::Any;
use std::fmt;

use crate::engine::SendError;
use crate::event::TimedEvent;

/// Swaps the UI can queue before the audio thread takes them.
pub const SWAP_CAPACITY: usize = 16;
/// Replaced instruments the audio thread can hold for the UI. While this is
/// full, swaps wait, so nothing is ever dropped on the audio thread.
pub const RETIRED_CAPACITY: usize = 16;

/// A sound source the engine plays without knowing what it is.
///
/// Built on the UI thread and moved to the audio thread by
/// [`EngineHandle::set_external`](crate::EngineHandle::set_external). Its
/// methods run on the audio thread, so they must not allocate, lock or block.
pub trait ExternalInstrument: Send {
    /// Renders `left.len()` frames (at most [`MAX_BLOCK`](crate::MAX_BLOCK)).
    /// `events` are sorted by offset, and every offset is below `left.len()`.
    ///
    /// Rarely the block is empty but `events` is not: then they belong at
    /// the start of the next block.
    fn process(&mut self, events: &[TimedEvent], left: &mut [f32], right: &mut [f32]);

    /// Called on the audio thread once, just before the instrument is
    /// replaced. It comes back to the UI through
    /// [`EngineHandle::take_retired`](crate::EngineHandle::take_retired).
    fn stop(&mut self);

    /// Lets the code that built the instrument get its own type back.
    fn into_any(self: Box<Self>) -> Box<dyn Any + Send>;
}

/// A swap the handle refused, with the instrument handed back so its owner
/// can shut it down properly.
pub struct RejectedSwap {
    pub reason: SendError,
    pub instrument: Box<dyn ExternalInstrument>,
}

impl fmt::Debug for RejectedSwap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RejectedSwap")
            .field("reason", &self.reason)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for RejectedSwap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.reason.fmt(f)
    }
}

impl std::error::Error for RejectedSwap {}
