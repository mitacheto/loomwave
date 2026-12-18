//! Loomwave Test Tone: a small, original CLAP sine instrument.
//!
//! It exists to test Loomwave's plugin hosting. It has one stereo output,
//! one CLAP note input, no parameters and no editor.
#![deny(unsafe_code)]

mod tone;

use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts,
    PluginAudioPortsImpl,
};
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfo, NotePortInfoWriter, PluginNotePorts,
    PluginNotePortsImpl,
};
use clack_plugin::events::Match;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use tone::ToneBank;

/// The plugin's CLAP id.
pub const PLUGIN_ID: &str = "dev.loomwave.test-tone";

/// The plugin type.
pub struct TestTone;

/// The plugin's entry type. Hosts built with clack-host's `clack-plugin`
/// feature can load it in-process with `PluginEntry::load_from_clack::<TestToneEntry>`.
pub type TestToneEntry = SinglePluginEntry<TestTone>;

impl Plugin for TestTone {
    type AudioProcessor<'a> = TestToneProcessor;
    type Shared<'a> = ();
    type MainThread<'a> = TestToneMainThread;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&()>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>();
    }
}

impl DefaultPluginFactory for TestTone {
    fn get_descriptor() -> PluginDescriptor {
        use clack_plugin::plugin::features::{INSTRUMENT, STEREO, SYNTHESIZER};
        PluginDescriptor::new(PLUGIN_ID, "Loomwave Test Tone")
            .with_vendor("Loomwave")
            .with_features([INSTRUMENT, SYNTHESIZER, STEREO])
    }

    fn new_shared(_host: HostSharedHandle<'_>) -> Result<(), PluginError> {
        Ok(())
    }

    fn new_main_thread<'a>(
        _host: HostMainThreadHandle<'a>,
        _shared: &'a (),
    ) -> Result<TestToneMainThread, PluginError> {
        Ok(TestToneMainThread)
    }
}

/// The audio-thread half: a bank of sine voices.
pub struct TestToneProcessor {
    tones: ToneBank,
}

impl<'a> PluginAudioProcessor<'a, (), TestToneMainThread> for TestToneProcessor {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &TestToneMainThread,
        _shared: &'a (),
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        Ok(Self {
            tones: ToneBank::new(config.sample_rate),
        })
    }

    fn process(
        &mut self,
        _process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        let mut port = audio
            .output_port(0)
            .ok_or(PluginError::Message("no output port"))?;
        let mut channels = port
            .channels()?
            .into_f32()
            .ok_or(PluginError::Message("expected f32 output"))?;
        let first = channels
            .channel_mut(0)
            .ok_or(PluginError::Message("expected an output channel"))?;
        for batch in events.input.batch() {
            for event in batch.events() {
                self.handle(event);
            }
            self.tones.render(&mut first[batch.sample_bounds()]);
        }
        if channels.channel_count() > 1 {
            let (first, others) = channels.split_at_mut(1);
            let first = first
                .channel(0)
                .ok_or(PluginError::Message("expected an output channel"))?;
            for other in others {
                other.copy_from_slice(first);
            }
        }
        Ok(if self.tones.is_active() {
            ProcessStatus::Continue
        } else {
            ProcessStatus::Sleep
        })
    }

    fn stop_processing(&mut self) {
        self.tones.stop_all();
    }
}

impl TestToneProcessor {
    fn handle(&mut self, event: &UnknownEvent) {
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(e)) => {
                if let Match::Specific(key) = e.key() {
                    self.tones.note_on(key_u8(key), e.velocity() as f32);
                }
            }
            Some(CoreEventSpace::NoteOff(e)) => match e.key() {
                Match::Specific(key) => self.tones.note_off(key_u8(key)),
                Match::All => self.tones.release_all(),
            },
            Some(CoreEventSpace::NoteChoke(_)) => self.tones.stop_all(),
            _ => {}
        }
    }
}

fn key_u8(key: u16) -> u8 {
    u8::try_from(key.min(127)).unwrap_or(127)
}

/// The main-thread half, which only describes the ports.
pub struct TestToneMainThread;

impl<'a> PluginMainThread<'a, ()> for TestToneMainThread {}

impl PluginAudioPortsImpl for TestToneMainThread {
    fn count(&self, is_input: bool) -> u32 {
        u32::from(!is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if !is_input && index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(1),
                name: b"main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl PluginNotePortsImpl for TestToneMainThread {
    fn count(&self, is_input: bool) -> u32 {
        u32::from(is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if is_input && index == 0 {
            writer.set(&NotePortInfo {
                id: ClapId::new(1),
                name: b"notes",
                preferred_dialect: Some(NoteDialect::Clap),
                supported_dialects: NoteDialects::CLAP,
            });
        }
    }
}

clack_export_entry!(SinglePluginEntry<TestTone>);
