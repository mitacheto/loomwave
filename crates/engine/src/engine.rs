//! The audio engine and the handle the UI uses to steer it.

use std::fmt;

use rtrb::{Consumer, Producer, RingBuffer};
use triple_buffer::{Input, Output, triple_buffer};

use crate::command::{Command, MAX_TRACKS, Pending, Status, TrackStatus};
use crate::project::{Project, ProjectError, tempo_in_range};
use crate::track::Track;
use crate::transport::{BEATS_PER_BAR, Transport};

#[cfg(test)]
use crate::clip::{EventKind, NoteEvent};

const COMMAND_CAPACITY: usize = 256;
const DEFAULT_MASTER_GAIN: f32 = 0.5;
/// Master gain moves about 63% of the way to its target in this long.
const GAIN_SMOOTHING_SECONDS: f64 = 0.01;

/// Gain differences below this snap to the target, avoiding denormals.
const GAIN_SNAP: f32 = 1e-6;

/// Soft output limit: silence for NaN or infinity, otherwise within -1..1.
fn sanitize(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Why an engine could not be created.
#[derive(Clone, Debug, PartialEq)]
pub enum CreateError {
    Project(ProjectError),
    BadSampleRate(f64),
}

impl fmt::Display for CreateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(e) => write!(f, "invalid project: {e}"),
            Self::BadSampleRate(r) => write!(f, "sample rate {r} is not usable"),
        }
    }
}

impl std::error::Error for CreateError {}

impl From<ProjectError> for CreateError {
    fn from(error: ProjectError) -> Self {
        Self::Project(error)
    }
}

/// Why a command was refused before reaching the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum SendError {
    QueueFull,
    NoSuchTrack(usize),
    NoSuchSlot { track: usize, slot: usize },
    EmptySlot { track: usize, slot: usize },
    NoSuchRow(usize),
    TempoOutOfRange(f64),
    GainOutOfRange(f32),
}

impl fmt::Display for SendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QueueFull => write!(f, "the audio engine is not keeping up; try again"),
            Self::NoSuchTrack(t) => write!(f, "there is no track {t}"),
            Self::NoSuchSlot { track, slot } => write!(f, "track {track} has no slot {slot}"),
            Self::EmptySlot { track, slot } => write!(f, "track {track} slot {slot} is empty"),
            Self::NoSuchRow(r) => write!(f, "there is no row {r}"),
            Self::TempoOutOfRange(t) => write!(f, "tempo {t} is out of range"),
            Self::GainOutOfRange(g) => write!(f, "gain {g} must be between 0 and 1"),
        }
    }
}

impl std::error::Error for SendError {}

/// The UI's end of the engine: sends commands and reads status.
pub struct EngineHandle {
    commands: Producer<Command>,
    statuses: Output<Status>,
    /// For each track, which slots hold a clip.
    filled: Vec<Vec<bool>>,
    rows: usize,
}

impl EngineHandle {
    pub fn track_count(&self) -> usize {
        self.filled.len()
    }

    pub fn slot_count(&self) -> usize {
        self.rows
    }

    /// Checks a command against the project, then queues it.
    pub fn send(&mut self, command: Command) -> Result<(), SendError> {
        self.validate(command)?;
        self.commands
            .push(command)
            .map_err(|_| SendError::QueueFull)
    }

    fn validate(&self, command: Command) -> Result<(), SendError> {
        match command {
            Command::Launch { track, slot } => {
                let slots = self
                    .filled
                    .get(track)
                    .ok_or(SendError::NoSuchTrack(track))?;
                match slots.get(slot) {
                    None => Err(SendError::NoSuchSlot { track, slot }),
                    Some(false) => Err(SendError::EmptySlot { track, slot }),
                    Some(true) => Ok(()),
                }
            }
            Command::StopTrack(track) if track >= self.filled.len() => {
                Err(SendError::NoSuchTrack(track))
            }
            Command::LaunchScene(row) if row >= self.rows => Err(SendError::NoSuchRow(row)),
            Command::SetTempo(t) if !tempo_in_range(t) => Err(SendError::TempoOutOfRange(t)),
            Command::SetMasterGain(g) if !(g.is_finite() && (0.0..=1.0).contains(&g)) => {
                Err(SendError::GainOutOfRange(g))
            }
            _ => Ok(()),
        }
    }

    /// The newest snapshot, if the engine has published one since the last call.
    pub fn latest_status(&mut self) -> Option<Status> {
        self.statuses
            .update()
            .then(|| *self.statuses.output_buffer())
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct LoggedEvent {
    pub frame: u64,
    pub track: usize,
    pub event: NoteEvent,
}

/// The real-time half: owned by the audio thread.
pub struct Engine {
    transport: Transport,
    tracks: Vec<Track>,
    next_bar: f64,
    gain_target: f32,
    gain: f32,
    gain_coef: f32,
    commands: Consumer<Command>,
    statuses: Input<Status>,
    frame: u64,
    #[cfg(test)]
    pub(crate) note_log: Vec<LoggedEvent>,
}

/// Builds an engine for the audio thread and a handle for the UI.
pub fn create(project: &Project, sample_rate: f64) -> Result<(Engine, EngineHandle), CreateError> {
    project.validate()?;
    if !(sample_rate.is_finite() && sample_rate > 0.0) {
        return Err(CreateError::BadSampleRate(sample_rate));
    }
    let (command_tx, command_rx) = RingBuffer::new(COMMAND_CAPACITY);
    let initial = Status {
        playing: false,
        beat: 0.0,
        tempo: project.tempo,
        tracks: [TrackStatus::default(); MAX_TRACKS],
    };
    let (status_tx, status_rx) = triple_buffer(&initial);
    let engine = Engine {
        transport: Transport::new(sample_rate, project.tempo),
        tracks: project
            .tracks
            .iter()
            .map(|t| Track::new(t, sample_rate))
            .collect(),
        next_bar: 0.0,
        gain_target: DEFAULT_MASTER_GAIN,
        gain: 0.0,
        gain_coef: (1.0 - (-1.0 / (GAIN_SMOOTHING_SECONDS * sample_rate)).exp()) as f32,
        commands: command_rx,
        statuses: status_tx,
        frame: 0,
        #[cfg(test)]
        note_log: Vec::with_capacity(4096),
    };
    let handle = EngineHandle {
        commands: command_tx,
        statuses: status_rx,
        filled: project
            .tracks
            .iter()
            .map(|t| t.slots.iter().map(Option::is_some).collect())
            .collect(),
        rows: project.slot_count(),
    };
    Ok((engine, handle))
}

impl Engine {
    /// Fills `out` with interleaved audio: the same mono mix on every channel.
    pub fn process(&mut self, out: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        self.drain_commands();
        let mut frames = out.chunks_exact_mut(channels);
        for frame in &mut frames {
            let sample = self.next_sample();
            frame.fill(sample);
        }
        frames.into_remainder().fill(0.0);
        self.publish_status();
    }

    fn next_sample(&mut self) -> f32 {
        if self.transport.is_playing() {
            self.tick_tracks();
        }
        let mix: f32 = self.tracks.iter_mut().map(Track::render).sum();
        self.gain += (self.gain_target - self.gain) * self.gain_coef;
        if (self.gain_target - self.gain).abs() < GAIN_SNAP {
            self.gain = self.gain_target;
        }
        self.transport.advance();
        self.frame += 1;
        sanitize((mix * self.gain).tanh())
    }

    fn tick_tracks(&mut self) {
        let beat = self.transport.beat();
        let tol = self.transport.tolerance();
        if beat >= self.next_bar - tol {
            for track in &mut self.tracks {
                track.apply_pending(self.next_bar);
            }
            self.next_bar += BEATS_PER_BAR;
        }
        for (index, track) in self.tracks.iter_mut().enumerate() {
            track.tick(beat, tol, |event| {
                #[cfg(test)]
                self.note_log.push(LoggedEvent {
                    frame: self.frame,
                    track: index,
                    event,
                });
                #[cfg(not(test))]
                let _ = (index, event);
            });
        }
    }

    fn drain_commands(&mut self) {
        while let Ok(command) = self.commands.pop() {
            self.apply(command);
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Play => {
                if !self.transport.is_playing() {
                    self.stop_all_clips();
                    self.start_transport();
                }
            }
            Command::Stop => {
                self.transport.stop();
                self.stop_all_clips();
            }
            Command::SetTempo(tempo) => {
                if tempo_in_range(tempo) {
                    self.transport.set_tempo(tempo);
                }
            }
            Command::Launch { track, slot } => {
                if let Some(t) = self.tracks.get_mut(track) {
                    t.queue_clip(slot);
                    self.start_if_stopped();
                }
            }
            Command::StopTrack(track) => {
                if let (true, Some(t)) = (self.transport.is_playing(), self.tracks.get_mut(track)) {
                    t.queue_stop();
                }
            }
            Command::LaunchScene(row) => {
                for t in &mut self.tracks {
                    t.queue_clip(row);
                }
                self.start_if_stopped();
            }
            Command::SetMasterGain(gain) => {
                if gain.is_finite() {
                    self.gain_target = gain.clamp(0.0, 1.0);
                }
            }
        }
    }

    fn stop_all_clips(&mut self) {
        for track in &mut self.tracks {
            track.stop_now();
        }
    }

    fn start_transport(&mut self) {
        self.transport.start();
        self.next_bar = 0.0;
    }

    fn start_if_stopped(&mut self) {
        if !self.transport.is_playing() {
            self.start_transport();
        }
    }

    fn publish_status(&mut self) {
        let mut tracks = [TrackStatus {
            playing: None,
            pending: Pending::Nothing,
        }; MAX_TRACKS];
        for (slot, track) in tracks.iter_mut().zip(&self.tracks) {
            *slot = track.status();
        }
        let status = Status {
            playing: self.transport.is_playing(),
            beat: self.transport.beat(),
            tempo: self.transport.tempo(),
            tracks,
        };
        self.statuses.write(status);
    }
}

#[cfg(test)]
mod tests;
