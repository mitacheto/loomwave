//! The plugins loaded for tracks, kept on the UI thread.
//!
//! A plugin's audio half goes to the engine; its main-thread half stays
//! here until the engine hands the audio half back, then both are retired.

use loomwave_clap_host::{ClapInstrument, LoadedPlugin, PluginEntry, PluginInfo, load_entry};
use loomwave_engine::{EngineHandle, InstrumentKind};

use crate::picker::Choice;

#[derive(Default)]
pub struct Rack {
    plugins: Vec<LoadedPlugin>,
}

impl Rack {
    /// Puts `choice` on `track`. Plugins are loaded and activated here, on
    /// the UI thread. Returns a message for the user on failure.
    pub fn choose(
        &mut self,
        handle: &mut EngineHandle,
        track: usize,
        choice: &Choice,
        sample_rate: f64,
    ) -> Result<(), String> {
        match choice {
            Choice::BuiltIn(kind) => self.choose_builtin(handle, track, *kind),
            Choice::Plugin(info) => {
                let entry = load_entry(&info.path).map_err(|e| e.to_string())?;
                self.choose_plugin(handle, track, &entry, info, sample_rate)
            }
        }
    }

    fn choose_builtin(
        &mut self,
        handle: &mut EngineHandle,
        track: usize,
        kind: InstrumentKind,
    ) -> Result<(), String> {
        handle.set_builtin(track, kind).map_err(|e| e.to_string())
    }

    /// Loads plugin `info` from an entry that is already open.
    pub fn choose_plugin(
        &mut self,
        handle: &mut EngineHandle,
        track: usize,
        entry: &PluginEntry,
        info: &PluginInfo,
        sample_rate: f64,
    ) -> Result<(), String> {
        let (plugin, instrument) = LoadedPlugin::instantiate(entry, &info.id, sample_rate)
            .map_err(|e| format!("{}: {e}", info.name))?;
        match handle.set_external(track, Box::new(instrument)) {
            Ok(()) => {
                self.plugins.push(plugin);
                Ok(())
            }
            Err(rejected) => {
                if let Ok(instrument) = ClapInstrument::from_retired(rejected.instrument) {
                    // Never reached the engine, so it can be shut down now.
                    let _ = plugin.retire(instrument);
                }
                Err(rejected.reason.to_string())
            }
        }
    }

    /// Retires every plugin the engine has handed back. Returns messages
    /// for anything that could not be shut down cleanly.
    pub fn collect_retired(&mut self, handle: &mut EngineHandle) -> Vec<String> {
        let mut problems = Vec::new();
        while let Some(old) = handle.take_retired() {
            let Ok(instrument) = ClapInstrument::from_retired(old) else {
                continue;
            };
            match self.plugins.iter().position(|p| p.owns(&instrument)) {
                Some(index) => {
                    if let Err(e) = self.plugins.swap_remove(index).retire(instrument) {
                        problems.push(e.to_string());
                    }
                }
                None => problems.push("a plugin came back that this window did not load".into()),
            }
        }
        problems
    }

    /// Lets each plugin run the main-thread work it asked for.
    pub fn poll(&mut self) {
        for plugin in &mut self.plugins {
            plugin.poll();
        }
    }

    #[cfg(test)]
    pub fn loaded(&self) -> usize {
        self.plugins.len()
    }

    /// Drops every plugin. Only call this once the engine that played them
    /// is gone, as when audio restarts.
    pub fn clear(&mut self) {
        self.plugins.clear();
    }
}

#[cfg(test)]
mod tests;
