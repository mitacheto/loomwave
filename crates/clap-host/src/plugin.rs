//! The main-thread half of a hosted plugin.

use std::ffi::CString;

use clack_host::prelude::{PluginAudioConfiguration, PluginEntry, PluginInstance};
use loomwave_engine::MAX_BLOCK;

use crate::adapter::ClapInstrument;
use crate::host::{HostShared, LoomwaveHost, host_info};
use crate::ports::PortLayout;
use crate::{ClapHostError, RetireError};

/// A created, active plugin. It must stay on the main thread; its
/// [`ClapInstrument`] goes to the audio thread.
pub struct LoadedPlugin {
    instance: PluginInstance<LoomwaveHost>,
    id: String,
}

impl LoadedPlugin {
    /// Creates plugin `id` from `entry` and activates it for blocks of up to
    /// `MAX_BLOCK` frames at `sample_rate`.
    pub fn instantiate(
        entry: &PluginEntry,
        id: &str,
        sample_rate: f64,
    ) -> Result<(Self, ClapInstrument), ClapHostError> {
        let c_id = CString::new(id).map_err(|_| ClapHostError::BadPluginId(id.to_owned()))?;
        if !offers(entry, &c_id) {
            return Err(ClapHostError::PluginNotFound(id.to_owned()));
        }
        let mut instance = PluginInstance::<LoomwaveHost>::new(
            |_| HostShared::default(),
            |_| (),
            entry,
            &c_id,
            &host_info(),
        )
        .map_err(ClapHostError::Instantiate)?;
        let layout = PortLayout::read(&instance.plugin_handle())?;
        let config = PluginAudioConfiguration {
            sample_rate,
            min_frames_count: 1,
            max_frames_count: MAX_BLOCK as u32,
        };
        let processor = instance
            .activate(|_, _| (), config)
            .map_err(ClapHostError::Activate)?;
        let instrument = ClapInstrument::new(processor, &layout);
        let plugin = Self {
            instance,
            id: id.to_owned(),
        };
        Ok((plugin, instrument))
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether `instrument` is this plugin's audio-thread half.
    pub fn owns(&self, instrument: &ClapInstrument) -> bool {
        instrument.belongs_to(&self.instance)
    }

    /// Runs main-thread work the plugin asked for. Call it often, for
    /// example once per UI frame.
    pub fn poll(&mut self) {
        if self
            .instance
            .access_shared_handler(HostShared::take_callback_request)
        {
            self.instance.call_on_main_thread_callback();
        }
    }

    /// Whether the plugin asked to be restarted; Loomwave does not restart
    /// plugins yet, so the UI can only report it.
    pub fn restart_requested(&self) -> bool {
        self.instance
            .access_shared_handler(HostShared::restart_requested)
    }

    /// Stops, deactivates and destroys the plugin, on this thread. The
    /// instrument must have come back from the audio thread.
    pub fn retire(mut self, instrument: ClapInstrument) -> Result<(), Box<RetireError>> {
        if !self.owns(&instrument) {
            return Err(Box::new(RetireError {
                error: ClapHostError::WrongInstance,
                plugin: self,
                instrument,
            }));
        }
        self.instance.deactivate(instrument.into_stopped());
        Ok(())
    }
}

fn offers(entry: &PluginEntry, id: &std::ffi::CStr) -> bool {
    entry.get_plugin_factory().is_some_and(|factory| {
        factory
            .plugin_descriptors()
            .any(|d| d.id().is_some_and(|candidate| candidate == id))
    })
}
