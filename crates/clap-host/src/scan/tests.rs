use std::fs;
use std::path::PathBuf;

use super::*;

/// A fresh, empty directory under the system temp folder.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("loomwave-scan-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The separator `CLAP_PATH` uses on this system, like `PATH`.
const LIST_SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };

#[test]
fn search_paths_put_user_then_system_then_clap_path() {
    let home = std::env::temp_dir().join("home");
    let (a, b) = (
        std::env::temp_dir().join("a-clap"),
        std::env::temp_dir().join("b-clap"),
    );
    let list = std::env::join_paths([&a, &b]).unwrap();
    let paths = search_paths(Some(&home), Some(&list));
    assert!(paths.ends_with(&[a.clone(), b.clone()]), "{paths:?}");
    let standard = &paths[..paths.len() - 2];
    if cfg!(target_os = "macos") {
        assert_eq!(
            standard,
            [
                home.join("Library/Audio/Plug-Ins/CLAP"),
                PathBuf::from("/Library/Audio/Plug-Ins/CLAP"),
            ]
        );
    } else if cfg!(windows) {
        // These come from LOCALAPPDATA and COMMONPROGRAMFILES.
        assert!(standard.iter().all(|p| p.ends_with("CLAP")), "{standard:?}");
    } else {
        assert_eq!(
            standard,
            [home.join(".clap"), PathBuf::from("/usr/lib/clap")]
        );
    }
}

#[test]
fn search_paths_skip_empty_and_relative_clap_path_entries() {
    let only = std::env::temp_dir().join("only-clap");
    let list = format!(
        "{sep}{sep}relative{sep}{}",
        only.display(),
        sep = LIST_SEPARATOR
    );
    let paths = search_paths(None, Some(list.as_ref()));
    assert_eq!(paths.last(), Some(&only));
    assert!(paths.iter().all(|p| !p.as_os_str().is_empty()));
    assert!(paths.iter().all(|p| p.is_absolute()), "{paths:?}");
}

#[test]
fn bundles_are_found_recursively_but_not_inside_other_bundles() {
    let root = temp_dir("find");
    fs::create_dir_all(
        root.join("vendor")
            .join("Synth.clap")
            .join("Contents")
            .join("Inner.clap"),
    )
    .unwrap();
    fs::write(root.join("Flat.clap"), b"").unwrap();
    fs::write(root.join("vendor").join("readme.txt"), b"").unwrap();
    let found = find_bundles(&[root.clone(), root.join("does-not-exist")]);
    assert_eq!(
        found,
        vec![
            root.join("Flat.clap"),
            root.join("vendor").join("Synth.clap")
        ]
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_directory_listed_twice_is_scanned_once() {
    let root = temp_dir("twice");
    fs::write(root.join("One.clap"), b"").unwrap();
    assert_eq!(find_bundles(&[root.clone(), root.clone()]).len(), 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn broken_plugins_become_errors_and_the_scan_goes_on() {
    let root = temp_dir("broken");
    fs::write(root.join("Garbage.clap"), b"this is not a library").unwrap();
    fs::create_dir_all(root.join("Empty.clap")).unwrap();
    let report = scan(std::slice::from_ref(&root));
    assert!(report.plugins.is_empty());
    assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
    for failure in &report.errors {
        assert!(failure.path.starts_with(&root));
        assert!(matches!(failure.error, ClapHostError::Load { .. }));
        assert!(!failure.to_string().is_empty());
    }
    let _ = fs::remove_dir_all(&root);
}
