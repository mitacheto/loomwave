//! Typed errors for scanning, loading and retiring plugins.

use std::fmt;
use std::path::PathBuf;

use clack_host::entry::PluginEntryError;
use clack_host::prelude::PluginInstanceError;

use crate::{ClapInstrument, LoadedPlugin};

/// Why a plugin could not be scanned, loaded or shut down.
#[derive(Debug)]
pub enum ClapHostError {
    /// The file is not a loadable CLAP library, or its entry failed to start.
    Load {
        path: PathBuf,
        source: PluginEntryError,
    },
    /// The library has no plugin factory, so it offers no plugins.
    NoPluginFactory(PathBuf),
    /// No plugin in the library has this id.
    PluginNotFound(String),
    /// The id contains a NUL byte, so it cannot be passed to a plugin.
    BadPluginId(String),
    /// The plugin refused to be created.
    Instantiate(PluginInstanceError),
    /// The plugin refused to be activated.
    Activate(PluginInstanceError),
    /// The plugin has no audio output, so it cannot be an instrument.
    NoAudioOutput,
    /// A port asks for more channels than Loomwave supports.
    TooManyChannels(u32),
    /// The plugin declares more ports than Loomwave supports.
    TooManyPorts(u32),
    /// The plugin declared a port it then would not describe.
    UnreadablePort(u32),
    /// The instrument came from another plugin instance.
    WrongInstance,
}

impl fmt::Display for ClapHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load { path, source } => {
                write!(f, "could not load {}: {source}", path.display())
            }
            Self::NoPluginFactory(path) => write!(f, "{} offers no plugins", path.display()),
            Self::PluginNotFound(id) => write!(f, "no plugin with id {id}"),
            Self::BadPluginId(id) => write!(f, "plugin id {id:?} is not valid"),
            Self::Instantiate(e) => write!(f, "the plugin could not start: {e}"),
            Self::Activate(e) => write!(f, "the plugin could not be activated: {e}"),
            Self::NoAudioOutput => write!(f, "the plugin has no audio output"),
            Self::TooManyChannels(n) => write!(f, "a plugin port has {n} channels; too many"),
            Self::TooManyPorts(n) => write!(f, "the plugin has {n} audio ports; too many"),
            Self::UnreadablePort(i) => write!(f, "the plugin would not describe audio port {i}"),
            Self::WrongInstance => write!(f, "the instrument belongs to another plugin"),
        }
    }
}

impl std::error::Error for ClapHostError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Load { source, .. } => Some(source),
            Self::Instantiate(e) | Self::Activate(e) => Some(e),
            _ => None,
        }
    }
}

/// A plugin file that failed during a scan.
#[derive(Debug)]
pub struct ScanFailure {
    pub path: PathBuf,
    pub error: ClapHostError,
}

impl fmt::Display for ScanFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.error)
    }
}

/// A retire that was refused, with both halves handed back.
pub struct RetireError {
    pub error: ClapHostError,
    pub plugin: LoadedPlugin,
    pub instrument: ClapInstrument,
}

impl fmt::Debug for RetireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RetireError")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for RetireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for RetireError {}
