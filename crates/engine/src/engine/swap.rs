//! Replacing a track's instrument while audio runs.
//!
//! The UI builds the new instrument and sends it through the swap ring. The
//! audio thread installs it and sends the old one back through the retired
//! ring, so nothing is allocated or dropped on the audio thread.

use super::{Engine, EngineHandle, SendError};
use crate::external::{ExternalInstrument, RejectedSwap};
use crate::instrument::{Instrument, InstrumentKind};
use crate::track::Source;

/// A new instrument for one track.
pub struct Swap {
    track: usize,
    source: Source,
}

impl EngineHandle {
    /// Gives a track an external instrument from the next audio block on.
    /// On failure the instrument is handed back.
    pub fn set_external(
        &mut self,
        track: usize,
        instrument: Box<dyn ExternalInstrument>,
    ) -> Result<(), RejectedSwap> {
        if let Err(reason) = self.check_swap(track) {
            return Err(RejectedSwap { reason, instrument });
        }
        self.push_swap(track, Source::External(instrument));
        Ok(())
    }

    /// Gives a track one of the built-in instruments.
    pub fn set_builtin(&mut self, track: usize, kind: InstrumentKind) -> Result<(), SendError> {
        self.check_swap(track)?;
        let instrument = Box::new(Instrument::new(kind, self.sample_rate));
        self.push_swap(track, Source::BuiltIn(instrument));
        Ok(())
    }

    /// The next external instrument the audio thread has replaced, if any.
    /// Replaced built-ins are dropped here, on the calling thread.
    ///
    /// Call this regularly: while replaced instruments pile up unread, new
    /// swaps wait.
    pub fn take_retired(&mut self) -> Option<Box<dyn ExternalInstrument>> {
        while let Ok(source) = self.retired.pop() {
            if let Source::External(instrument) = source {
                return Some(instrument);
            }
        }
        None
    }

    fn check_swap(&self, track: usize) -> Result<(), SendError> {
        if track >= self.track_count() {
            Err(SendError::NoSuchTrack(track))
        } else if self.swaps.is_full() {
            Err(SendError::QueueFull)
        } else {
            Ok(())
        }
    }

    /// Only called after `check_swap`; this handle is the ring's only
    /// producer, so the slot it saw free is still free.
    fn push_swap(&mut self, track: usize, source: Source) {
        let _ = self.swaps.push(Swap { track, source });
    }
}

impl Engine {
    /// Installs queued instruments, but only while the old ones have
    /// somewhere to go.
    pub(super) fn apply_swaps(&mut self) {
        while self.retired.slots() > 0 {
            let Ok(Swap { track, source }) = self.swaps.pop() else {
                return;
            };
            let old = match self.tracks.get_mut(track) {
                Some(t) => t.replace(source),
                // The handle checks the track, so this cannot happen; send
                // the instrument straight back rather than drop it here.
                None => source,
            };
            // There is room: `slots() > 0` was checked above.
            let _ = self.retired.push(old);
        }
    }
}
