use std::fs;
use std::path::{Path, PathBuf};

use super::*;

/// A fresh, empty directory under the system temp folder.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("loomwave-scan-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn search_paths_put_user_then_system_then_clap_path() {
    let paths = search_paths(
        Some(Path::new("/Users/me")),
        Some("/a/clap:/b/clap".as_ref()),
    );
    let expected: Vec<PathBuf> = if cfg!(target_os = "macos") {
        vec![
            "/Users/me/Library/Audio/Plug-Ins/CLAP".into(),
            "/Library/Audio/Plug-Ins/CLAP".into(),
            "/a/clap".into(),
            "/b/clap".into(),
        ]
    } else if cfg!(windows) {
        paths.clone() // Windows paths depend on the environment; only check no panic.
    } else {
        vec![
            "/Users/me/.clap".into(),
            "/usr/lib/clap".into(),
            "/a/clap".into(),
            "/b/clap".into(),
        ]
    };
    assert_eq!(paths, expected);
}

#[test]
fn search_paths_skip_empty_clap_path_entries_and_a_missing_home() {
    let paths = search_paths(None, Some("::/only".as_ref()));
    assert!(paths.contains(&PathBuf::from("/only")));
    assert!(paths.iter().all(|p| !p.as_os_str().is_empty()));
    assert!(paths.iter().all(|p| p.is_absolute()));
}

#[test]
fn bundles_are_found_recursively_but_not_inside_other_bundles() {
    let root = temp_dir("find");
    fs::create_dir_all(root.join("vendor/Synth.clap/Contents/Inner.clap")).unwrap();
    fs::write(root.join("Flat.clap"), b"").unwrap();
    fs::write(root.join("vendor/readme.txt"), b"").unwrap();
    let found = find_bundles(&[root.clone(), root.join("does-not-exist")]);
    assert_eq!(
        found,
        vec![root.join("Flat.clap"), root.join("vendor/Synth.clap")]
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
