//! Finding CLAP plugins on disk, following the CLAP spec's `entry.h`.

use std::collections::HashSet;
use std::ffi::{CString, OsStr};
use std::path::{Path, PathBuf};

use clack_host::plugin::features::INSTRUMENT;
use clack_host::prelude::PluginEntry;

use crate::{ClapHostError, ScanFailure};

/// An instrument plugin found on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub vendor: String,
    /// The `.clap` file or bundle it came from.
    pub path: PathBuf,
}

/// What a scan found, and what failed along the way.
#[derive(Debug, Default)]
pub struct ScanReport {
    pub plugins: Vec<PluginInfo>,
    pub errors: Vec<ScanFailure>,
}

/// The standard directories for this system, plus `CLAP_PATH`.
pub fn standard_search_paths() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let clap_path = std::env::var_os("CLAP_PATH");
    search_paths(home.as_deref(), clap_path.as_deref())
}

/// The directories to scan: the user's, then the system's, then each entry
/// of `clap_path` (separated like `PATH`). Relative entries are skipped.
pub fn search_paths(home: Option<&Path>, clap_path: Option<&OsStr>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(home) = home {
            paths.push(home.join("Library/Audio/Plug-Ins/CLAP"));
        }
        paths.push(PathBuf::from("/Library/Audio/Plug-Ins/CLAP"));
    } else if cfg!(windows) {
        for var in ["LOCALAPPDATA", "COMMONPROGRAMFILES"] {
            if let Some(base) = std::env::var_os(var) {
                let sub = if var == "LOCALAPPDATA" {
                    "Programs/Common/CLAP"
                } else {
                    "CLAP"
                };
                paths.push(PathBuf::from(base).join(sub));
            }
        }
    } else {
        if let Some(home) = home {
            paths.push(home.join(".clap"));
        }
        paths.push(PathBuf::from("/usr/lib/clap"));
    }
    if let Some(list) = clap_path {
        paths.extend(std::env::split_paths(list).filter(|p| p.is_absolute()));
    }
    paths
}

/// Every `.clap` file or bundle under `dirs`, searched recursively, sorted.
/// Missing directories are skipped, and bundles are not searched inside.
pub fn find_bundles(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        if seen.insert(dir.clone()) {
            walk(dir, &mut found);
        }
    }
    found.sort();
    found.dedup();
    found
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if path.extension().is_some_and(|e| e == "clap") {
            found.push(path);
        } else if kind.is_dir() {
            walk(&path, found);
        }
    }
}

/// Loads each `.clap` under `dirs` and lists its instruments. A plugin that
/// fails to load becomes an entry in [`ScanReport::errors`].
///
/// Loading runs the plugin's own start-up code in this process, so a plugin
/// that crashes there still takes the process down.
pub fn scan(dirs: &[PathBuf]) -> ScanReport {
    let mut report = ScanReport::default();
    for path in find_bundles(dirs) {
        match load_entry(&path).and_then(|entry| instruments_in(&entry, &path)) {
            Ok(plugins) => report.plugins.extend(plugins),
            Err(error) => report.errors.push(ScanFailure { path, error }),
        }
    }
    report
}

/// Loads the CLAP entry of a `.clap` file or bundle.
pub fn load_entry(path: &Path) -> Result<PluginEntry, ClapHostError> {
    // SAFETY: loading a plugin runs its code; that is what hosting means.
    // The path is a `.clap` the user installed, and clack checks the entry's
    // version and calls its `init` once.
    unsafe { PluginEntry::load(path) }.map_err(|source| ClapHostError::Load {
        path: path.to_path_buf(),
        source,
    })
}

/// The instruments an entry offers. Plugins with no valid id, or without
/// the `instrument` feature, are left out.
pub fn instruments_in(entry: &PluginEntry, path: &Path) -> Result<Vec<PluginInfo>, ClapHostError> {
    let factory = entry
        .get_plugin_factory()
        .ok_or_else(|| ClapHostError::NoPluginFactory(path.to_path_buf()))?;
    let lossy = |s: Option<&std::ffi::CStr>| s.map(|s| s.to_string_lossy().into_owned());
    Ok(factory
        .plugin_descriptors()
        .filter(|d| d.features().any(|f| f == INSTRUMENT))
        .filter_map(|d| {
            let id = d.id()?.to_str().ok()?.to_owned();
            CString::new(id.as_str()).ok()?;
            Some(PluginInfo {
                name: lossy(d.name()).unwrap_or_else(|| id.clone()),
                vendor: lossy(d.vendor()).unwrap_or_default(),
                path: path.to_path_buf(),
                id,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests;
