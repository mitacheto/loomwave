//! Opens the default output device and runs the engine on its callback.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use loomwave_engine::{Command, CreateError, EngineHandle, Project, create};

/// Time for the engine to fade to silence before the stream is dropped.
const FADE_OUT_WAIT: Duration = Duration::from_millis(80);

#[derive(Debug)]
pub enum AudioError {
    NoDevice,
    UnsupportedFormat(cpal::SampleFormat),
    Engine(CreateError),
    Device(cpal::Error),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDevice => write!(f, "no audio output device found"),
            Self::UnsupportedFormat(format) => {
                write!(
                    f,
                    "the output device uses {format:?} samples; only f32 is supported"
                )
            }
            Self::Engine(e) => write!(f, "could not start the engine: {e}"),
            Self::Device(e) => write!(f, "audio device error: {e}"),
        }
    }
}

impl std::error::Error for AudioError {}

impl From<cpal::Error> for AudioError {
    fn from(error: cpal::Error) -> Self {
        Self::Device(error)
    }
}

impl From<CreateError> for AudioError {
    fn from(error: CreateError) -> Self {
        Self::Engine(error)
    }
}

/// Counters the audio callback updates, plus the last stream error.
#[derive(Default)]
pub struct AudioHealth {
    pub callbacks: AtomicU64,
    pub frames: AtomicU64,
    /// Set once the engine has panicked; the callback then plays silence.
    pub panicked: AtomicBool,
    /// Written only by the error callback, never by the data callback.
    last_error: Mutex<Option<String>>,
}

impl AudioHealth {
    pub fn callbacks(&self) -> u64 {
        self.callbacks.load(Ordering::Relaxed)
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// Why the audio stopped, if it did: a stream error or an engine panic.
    pub fn last_error(&self) -> Option<String> {
        if self.panicked.load(Ordering::Relaxed) {
            return Some("the audio engine crashed".to_owned());
        }
        self.last_error.lock().ok().and_then(|e| e.clone())
    }

    fn set_error(&self, message: String) {
        if let Ok(mut slot) = self.last_error.lock() {
            *slot = Some(message);
        }
    }
}

/// Keeps the stream alive; dropping it stops the sound.
pub struct AudioOutput {
    _stream: cpal::Stream,
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub health: Arc<AudioHealth>,
}

pub fn start(project: &Project) -> Result<(AudioOutput, EngineHandle), AudioError> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or(AudioError::NoDevice)?;
    let supported = device.default_output_config()?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(AudioError::UnsupportedFormat(supported.sample_format()));
    }
    let config = supported.config();
    let channels = usize::from(config.channels);
    let (mut engine, handle) = create(project, f64::from(config.sample_rate))?;

    let health = Arc::new(AudioHealth::default());
    let data_health = Arc::clone(&health);
    let error_health = Arc::clone(&health);
    let stream = device.build_output_stream::<f32, _, _>(
        config,
        move |data: &mut [f32], _| {
            run_guarded(&data_health, data, |out| engine.process(out, channels));
            data_health.callbacks.fetch_add(1, Ordering::Relaxed);
            data_health
                .frames
                .fetch_add((data.len() / channels) as u64, Ordering::Relaxed);
        },
        move |error| error_health.set_error(error.to_string()),
        None,
    )?;
    stream.play()?;

    let device_name = device
        .description()
        .map_or_else(|_| "unknown device".to_owned(), |d| d.name().to_owned());
    let output = AudioOutput {
        _stream: stream,
        device_name,
        sample_rate: config.sample_rate,
        channels: config.channels,
        health,
    };
    Ok((output, handle))
}

/// Runs one audio block, turning a panic into silence from then on.
fn run_guarded(health: &AudioHealth, data: &mut [f32], process: impl FnOnce(&mut [f32])) {
    if health.panicked.load(Ordering::Relaxed) {
        data.fill(0.0);
        return;
    }
    if catch_unwind(AssertUnwindSafe(|| process(data))).is_err() {
        data.fill(0.0);
        health.panicked.store(true, Ordering::Relaxed);
    }
}

/// Fades the sound out, then stops the stream, so quitting does not cut it off.
pub fn shutdown(output: AudioOutput, handle: &mut EngineHandle) {
    // Failures are ignored: the stream is about to be dropped anyway.
    let _ = handle.send(Command::Stop);
    let _ = handle.send(Command::SetMasterGain(0.0));
    std::thread::sleep(FADE_OUT_WAIT);
    drop(output);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_becomes_silence_and_stays_silent() {
        let health = AudioHealth::default();
        let mut data = [0.5f32; 8];
        run_guarded(&health, &mut data, |_| panic!("boom"));
        assert_eq!(data, [0.0; 8]);
        assert!(health.last_error().is_some());
        let mut again = [0.5f32; 8];
        run_guarded(&health, &mut again, |out| out.fill(0.9));
        assert_eq!(again, [0.0; 8]);
    }

    #[test]
    fn normal_blocks_pass_through() {
        let health = AudioHealth::default();
        let mut data = [0.0f32; 4];
        run_guarded(&health, &mut data, |out| out.fill(0.25));
        assert_eq!(data, [0.25; 4]);
        assert_eq!(health.last_error(), None);
    }
}
