//! Loomwave's audio engine: transport, clip launching and built-in instruments.
//!
//! The engine runs on the real-time audio thread. [`Engine::process`] never
//! allocates, locks or blocks; the UI talks to it through lock-free ring
//! buffers via [`EngineHandle`].

mod clip;
mod command;
mod demo;
mod engine;
mod event;
mod external;
mod instrument;
mod project;
mod track;
mod transport;

pub use command::{
    Command, MAX_BLOCK, MAX_SLOTS, MAX_TEMPO, MAX_TRACKS, MIN_TEMPO, Pending, Status, TrackStatus,
};
pub use demo::demo_project;
pub use engine::{CreateError, Engine, EngineHandle, SendError, create};
pub use event::{NoteAction, TimedEvent};
pub use external::{ExternalInstrument, RETIRED_CAPACITY, RejectedSwap, SWAP_CAPACITY};
pub use instrument::InstrumentKind;
pub use project::{
    ClipDef, MAX_CLIP_BEATS, MIN_CLIP_BEATS, MIN_NOTE_BEATS, Note, Project, ProjectError, TrackDef,
};
pub use transport::BEATS_PER_BAR;
