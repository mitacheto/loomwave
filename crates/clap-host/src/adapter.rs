//! The audio-thread half of a hosted plugin.
//!
//! Every buffer is allocated when the instrument is built, on the main
//! thread. `process` only fills them, so it does not allocate, lock or print.

use std::any::Any;

use clack_host::events::Match;
use clack_host::events::event_types::{NoteOffEvent, NoteOnEvent};
use clack_host::prelude::{
    AudioPortBuffer, AudioPortBufferType, AudioPorts, EventBuffer, InputChannel, OutputEvents,
    Pckn, PluginAudioProcessor, PluginInstance, StoppedPluginAudioProcessor,
};
use loomwave_engine::{ExternalInstrument, MAX_BLOCK, NoteAction, TimedEvent};

use crate::host::LoomwaveHost;
use crate::ports::PortLayout;

/// Most CLAP events queued for one plugin call: one block's events plus
/// the note-offs that `AllOff` adds. Past this, note-ons are dropped first,
/// so the buffer never grows on the audio thread.
pub const EVENT_CAPACITY: usize = 1024;
/// Room kept for note-offs once note-ons stop being queued.
const NOTE_OFF_RESERVE: usize = 128;
const KEYS: usize = 128;
/// Every note goes to the plugin's first note port, channel 0.
const NOTE_PORT: u16 = 0;
const NOTE_CHANNEL: u16 = 0;

/// A plugin as the engine sees it. Build it with
/// [`LoadedPlugin::instantiate`](crate::LoadedPlugin::instantiate).
pub struct ClapInstrument {
    processor: PluginAudioProcessor<LoomwaveHost>,
    events: EventBuffer,
    /// Events from an empty block, kept for the next one.
    carried: bool,
    held: [bool; KEYS],
    input_ports: AudioPorts,
    output_ports: AudioPorts,
    inputs: Vec<Vec<Box<[f32]>>>,
    outputs: Vec<Vec<Box<[f32]>>>,
    main_output: usize,
    steady_time: u64,
}

impl ClapInstrument {
    pub(crate) fn new(
        processor: StoppedPluginAudioProcessor<LoomwaveHost>,
        layout: &PortLayout,
    ) -> Self {
        let buffers = |ports: &[usize]| -> Vec<Vec<Box<[f32]>>> {
            ports
                .iter()
                .map(|&n| {
                    (0..n)
                        .map(|_| vec![0.0; MAX_BLOCK].into_boxed_slice())
                        .collect()
                })
                .collect()
        };
        Self {
            processor: processor.into(),
            events: EventBuffer::with_capacity(EVENT_CAPACITY),
            carried: false,
            held: [false; KEYS],
            input_ports: AudioPorts::with_capacity(layout.inputs.iter().sum(), layout.inputs.len()),
            output_ports: AudioPorts::with_capacity(
                layout.outputs.iter().sum(),
                layout.outputs.len(),
            ),
            inputs: buffers(&layout.inputs),
            outputs: buffers(&layout.outputs),
            main_output: layout.main_output,
            steady_time: 0,
        }
    }

    /// Gets a `ClapInstrument` back from the engine's retired ring. Anything
    /// else is handed back unchanged.
    pub fn from_retired(
        instrument: Box<dyn ExternalInstrument>,
    ) -> Result<Self, Box<dyn Any + Send>> {
        instrument.into_any().downcast::<Self>().map(|boxed| *boxed)
    }

    pub(crate) fn belongs_to(&self, instance: &PluginInstance<LoomwaveHost>) -> bool {
        self.processor.matches(instance)
    }

    pub(crate) fn into_stopped(self) -> StoppedPluginAudioProcessor<LoomwaveHost> {
        self.processor.into_stopped()
    }

    /// Turns the engine's events into CLAP note events at their frame.
    fn queue_events(&mut self, events: &[TimedEvent], frames: usize) {
        let last = frames.saturating_sub(1);
        for event in events {
            let time = event.offset.min(last) as u32;
            match event.action {
                NoteAction::On { pitch, velocity } => {
                    let key = usize::from(pitch);
                    if key >= KEYS || self.queued_events() >= EVENT_CAPACITY - NOTE_OFF_RESERVE {
                        continue;
                    }
                    self.held[key] = true;
                    self.events
                        .push(&NoteOnEvent::new(time, note(pitch), f64::from(velocity)));
                }
                NoteAction::Off { pitch } => self.note_off(time, pitch),
                NoteAction::AllOff => {
                    for key in 0..KEYS as u8 {
                        if self.held[usize::from(key)] {
                            self.note_off(time, key);
                        }
                    }
                }
            }
        }
    }

    fn note_off(&mut self, time: u32, pitch: u8) {
        let key = usize::from(pitch);
        if key >= KEYS || self.queued_events() >= EVENT_CAPACITY {
            return;
        }
        self.held[key] = false;
        self.events.push(&NoteOffEvent::new(time, note(pitch), 0.0));
    }

    /// CLAP events waiting for the next plugin call.
    pub fn queued_events(&self) -> usize {
        self.events.len() as usize
    }

    /// Runs the plugin over `frames` frames. Returns false if it failed.
    fn run_plugin(&mut self, frames: usize) -> bool {
        let Ok(processor) = self.processor.ensure_processing_started() else {
            return false;
        };
        let inputs = self
            .input_ports
            .with_input_buffers(self.inputs.iter_mut().map(|port| {
                AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_input_only(
                        port.iter_mut()
                            .map(|c| InputChannel::constant(&mut c[..frames])),
                    ),
                }
            }));
        let mut outputs = self
            .output_ports
            .with_output_buffers(self.outputs.iter_mut().map(|port| AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f32_output_only(
                    port.iter_mut().map(|c| &mut c[..frames]),
                ),
            }));
        processor
            .process(
                &inputs,
                &mut outputs,
                &self.events.as_input(),
                &mut OutputEvents::void(),
                Some(self.steady_time),
                None,
            )
            .is_ok()
    }

    /// Copies the main output to left and right; a mono port feeds both.
    fn copy_main_output(&self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len();
        let port = &self.outputs[self.main_output];
        left.copy_from_slice(&port[0][..frames]);
        right.copy_from_slice(&port[port.len().min(2) - 1][..frames]);
    }
}

fn note(pitch: u8) -> Pckn {
    Pckn::new(NOTE_PORT, NOTE_CHANNEL, u16::from(pitch), Match::All)
}

impl ExternalInstrument for ClapInstrument {
    fn process(&mut self, events: &[TimedEvent], left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len()).min(MAX_BLOCK);
        if !self.carried {
            self.events.clear();
        }
        self.queue_events(events, frames);
        if frames == 0 {
            self.carried = true;
            return;
        }
        self.carried = false;
        for port in &mut self.inputs {
            for channel in port {
                channel[..frames].fill(0.0);
            }
        }
        if self.run_plugin(frames) {
            self.copy_main_output(&mut left[..frames], &mut right[..frames]);
        } else {
            left.fill(0.0);
            right.fill(0.0);
        }
        self.events.clear();
        self.steady_time += frames as u64;
    }

    fn stop(&mut self) {
        self.processor.ensure_processing_stopped();
        self.held = [false; KEYS];
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any + Send> {
        self
    }
}
