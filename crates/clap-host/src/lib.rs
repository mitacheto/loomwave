//! CLAP instrument hosting for Loomwave, built on clack-host 0.2.0.
//!
//! - [`scan`] finds `.clap` files in the standard places and lists the
//!   instruments in them. A plugin that fails to load becomes an error in the
//!   report; the scan goes on.
//! - [`LoadedPlugin::instantiate`] creates and activates a plugin on the main
//!   thread and returns a [`ClapInstrument`]: the audio-thread half, which
//!   implements the engine's `ExternalInstrument`.
//! - When the engine hands the instrument back, [`LoadedPlugin::retire`]
//!   deactivates and destroys the plugin on the main thread.
//!
//! See `docs/design/m2-clap-hosting.md` for the threading model.

mod adapter;
mod error;
mod host;
mod plugin;
mod ports;
mod scan;

pub use adapter::{ClapInstrument, EVENT_CAPACITY};
/// A loaded CLAP library entry, from clack-host.
pub use clack_host::prelude::PluginEntry;
pub use error::{ClapHostError, RetireError, ScanFailure};
pub use plugin::LoadedPlugin;
pub use scan::{
    PluginInfo, ScanReport, find_bundles, instruments_in, load_entry, scan, search_paths,
    standard_search_paths,
};
