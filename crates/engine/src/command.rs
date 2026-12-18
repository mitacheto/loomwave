//! Messages between the UI and the audio thread.

/// Most tracks a project can hold.
pub const MAX_TRACKS: usize = 8;
/// Most clip slots a track can hold.
pub const MAX_SLOTS: usize = 8;
/// Slowest tempo the transport accepts, in beats per minute.
pub const MIN_TEMPO: f64 = 20.0;
/// Fastest tempo the transport accepts, in beats per minute.
pub const MAX_TEMPO: f64 = 300.0;

/// A request from the UI to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Start the transport from bar 1, with no clips playing.
    Play,
    /// Stop the transport and every clip.
    Stop,
    /// Change the tempo, in beats per minute.
    SetTempo(f64),
    /// Start a clip at the next bar, or at once if the transport is stopped.
    Launch { track: usize, slot: usize },
    /// Stop a track's clip at the next bar.
    StopTrack(usize),
    /// Launch one slot row on every track. Tracks with an empty slot there stop.
    LaunchScene(usize),
    /// Set the master output gain, from 0.0 to 1.0.
    SetMasterGain(f32),
}

/// What a track will do at the next bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pending {
    #[default]
    Nothing,
    Clip(usize),
    Stop,
}

/// One track's state, as the audio thread last saw it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackStatus {
    pub playing: Option<usize>,
    pub pending: Pending,
}

/// A snapshot the audio thread sends to the UI once per audio block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Status {
    pub playing: bool,
    pub beat: f64,
    pub tempo: f64,
    pub tracks: [TrackStatus; MAX_TRACKS],
}

/// Most frames the engine renders in one pass; bigger buffers are split.
pub const MAX_BLOCK: usize = 1024;
