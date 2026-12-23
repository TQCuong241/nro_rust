use super::*;
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

fn temporary_cache() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "cuongbro-res-test-{stamp}-{}",
        GENERATION.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn fresh_cache_publishes_only_after_all_files_and_checks_content_on_reuse() {
    let root = temporary_cache();
    let mut download = ResourceDownload::start(&root, 2, 2).unwrap();
    download.write("res/x2/Big0", b"atlas").unwrap();
    assert!(current_directory(&root, 2).is_none());
    download.write("1$1", b"tile").unwrap();
    let directory = download.complete(42).unwrap();
    assert_eq!(validated_directory(&root, 2, 42), Some(directory.clone()));
    assert!(validated_directory(&root, 1, 42).is_none());
    assert!(validated_directory(&root, 2, 43).is_none());
    fs::write(directory.join("Big0"), b"wrong").unwrap();
    assert!(validated_directory(&root, 2, 42).is_none());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancelled_or_failed_update_keeps_previous_complete_generation() {
    let root = temporary_cache();
    let mut old = ResourceDownload::start(&root, 2, 1).unwrap();
    old.write("b63", b"old").unwrap();
    let directory = old.complete(1).unwrap();
    let mut update = ResourceDownload::start(&root, 2, 2).unwrap();
    update.write("b63", b"new").unwrap();
    assert!(update.complete(2).is_err());
    assert_eq!(validated_directory(&root, 2, 1), Some(directory));
    assert!(validated_directory(&root, 2, 2).is_none());
    assert_eq!(fs::read_dir(zoom_directory(&root, 2)).unwrap().count(), 2);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn completed_update_atomically_replaces_the_active_manifest_pointer() {
    let root = temporary_cache();
    for version in [1, 2] {
        let mut download = ResourceDownload::start(&root, 2, 1).unwrap();
        download.write("b63", &[version as u8]).unwrap();
        let current = download.complete(version).unwrap();
        assert_eq!(validated_directory(&root, 2, version), Some(current));
    }
    assert!(validated_directory(&root, 2, 1).is_none());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resource_paths_and_duplicate_names_cannot_escape_cache() {
    for path in [
        "../escape",
        "a/../../escape",
        "C:/evil",
        "a\\evil",
        "a/./evil",
        "NUL",
        "con.png",
        "file.",
        ".hidden",
        "current.txt/..",
        "a\nfile",
    ] {
        assert!(resource_name(path).is_err(), "{path}");
    }
    let root = temporary_cache();
    let mut download = ResourceDownload::start(&root, 2, 2).unwrap();
    download.write("Big0", b"data").unwrap();
    assert!(download.write("Big0", b"data").is_err());
    assert!(download.write("big0", b"data").is_err());
    assert!(download.write("../escape", b"data").is_err());
    drop(download);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn endpoint_cache_is_namespaced_without_using_host_as_a_path() {
    let root = Path::new("cache");
    let first = server_cache_directory(root, "localhost", 14445);
    assert_eq!(first, server_cache_directory(root, "LOCALHOST", 14445));
    assert_ne!(first, server_cache_directory(root, "localhost", 14446));
    assert_ne!(first, server_cache_directory(root, "other", 14445));
    assert_eq!(
        server_cache_directory(root, "../../escape", 14445).parent(),
        Some(root.join("servers").as_path())
    );
}
