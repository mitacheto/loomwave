//! The plugin's audio ports, read once on the main thread before activation.

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, PluginAudioPorts};
use clack_host::prelude::PluginMainThreadHandle;

use crate::ClapHostError;

/// Most channels Loomwave gives one port.
pub const MAX_PORT_CHANNELS: u32 = 8;
/// Most ports Loomwave accepts in each direction.
pub const MAX_PORTS: u32 = 16;

/// How many channels each port has, and which output is the main one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortLayout {
    pub inputs: Vec<usize>,
    pub outputs: Vec<usize>,
    pub main_output: usize,
}

impl PortLayout {
    /// What CLAP assumes when a plugin has no audio-ports extension.
    fn default_stereo() -> Self {
        Self {
            inputs: Vec::new(),
            outputs: vec![2],
            main_output: 0,
        }
    }

    pub fn read(plugin: &PluginMainThreadHandle) -> Result<Self, ClapHostError> {
        let Some(ports) = plugin.get_extension::<PluginAudioPorts>() else {
            return Ok(Self::default_stereo());
        };
        let mut buffer = AudioPortInfoBuffer::new();
        let mut layout = Self {
            inputs: Vec::new(),
            outputs: Vec::new(),
            main_output: 0,
        };
        for is_input in [true, false] {
            let count = ports.count(plugin, is_input);
            if count > MAX_PORTS {
                return Err(ClapHostError::TooManyPorts(count));
            }
            for index in 0..count {
                let info = ports
                    .get(plugin, index, is_input, &mut buffer)
                    .ok_or(ClapHostError::UnreadablePort(index))?;
                if info.channel_count > MAX_PORT_CHANNELS {
                    return Err(ClapHostError::TooManyChannels(info.channel_count));
                }
                let channels = info.channel_count as usize;
                if is_input {
                    layout.inputs.push(channels);
                } else {
                    if info.flags.contains(AudioPortFlags::IS_MAIN) {
                        layout.main_output = layout.outputs.len();
                    }
                    layout.outputs.push(channels);
                }
            }
        }
        match layout.outputs.get(layout.main_output) {
            Some(channels) if *channels > 0 => Ok(layout),
            _ => Err(ClapHostError::NoAudioOutput),
        }
    }
}
