//! Filesystem abstraction for native targets and persistent browser storage (IndexedDB + localStorage).

use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use std::fs::{
    create_dir, create_dir_all, read, read_to_string, remove_dir_all, remove_file, rename, write,
};
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use std::fs::{read_dir, remove_dir};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_dir(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_dir()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn remove_sibling_generation_dirs(base: &Path, keep_name: &str) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name != keep_name && name.starts_with("generation-") && path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
mod memory {
    use super::Path;
    use std::{
        cell::RefCell,
        collections::{HashMap, HashSet},
        io::{Error, ErrorKind, Result},
        path::PathBuf,
    };

    #[cfg(target_arch = "wasm32")]
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        fn nro_fs_snapshot_count() -> u32;
        fn nro_fs_snapshot_path_len(index: u32) -> u32;
        fn nro_fs_snapshot_data_len(index: u32) -> u32;
        fn nro_fs_snapshot_copy(
            index: u32,
            path_ptr: *mut u8,
            path_len: u32,
            data_ptr: *mut u8,
            data_len: u32,
        ) -> u32;
        fn nro_fs_snapshot_clear();
        fn nro_fs_put(path_ptr: *const u8, path_len: u32, data_ptr: *const u8, data_len: u32);
        fn nro_fs_delete(path_ptr: *const u8, path_len: u32);
        fn nro_fs_delete_prefix(prefix_ptr: *const u8, prefix_len: u32);
    }

    fn normalize_path(path: &Path) -> PathBuf {
        let raw = path.to_string_lossy();
        let mut parts = Vec::new();
        for part in raw.split(['/', '\\']) {
            if part.is_empty() || part == "." {
                continue;
            }
            parts.push(part);
        }
        PathBuf::from(parts.join("/"))
    }

    #[cfg(target_arch = "wasm32")]
    fn persist_put(path: &Path, bytes: &[u8]) {
        let key = path.to_string_lossy();
        let key_bytes = key.as_bytes();
        if key_bytes.is_empty() {
            return;
        }
        unsafe {
            nro_fs_put(
                key_bytes.as_ptr(),
                key_bytes.len() as u32,
                bytes.as_ptr(),
                bytes.len() as u32,
            );
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn persist_delete(path: &Path) {
        let key = path.to_string_lossy();
        let key_bytes = key.as_bytes();
        if key_bytes.is_empty() {
            return;
        }
        unsafe {
            nro_fs_delete(key_bytes.as_ptr(), key_bytes.len() as u32);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn persist_delete_prefix(path: &Path) {
        let key = path.to_string_lossy();
        let key_bytes = key.as_bytes();
        unsafe {
            nro_fs_delete_prefix(key_bytes.as_ptr(), key_bytes.len() as u32);
        }
    }

    #[derive(Default)]
    struct FileSystem {
        files: HashMap<PathBuf, Vec<u8>>,
        dirs: HashSet<PathBuf>,
    }

    impl FileSystem {
        fn parent_exists(&self, path: &Path) -> bool {
            path.parent()
                .is_none_or(|parent| parent.as_os_str().is_empty() || self.dirs.contains(parent))
        }

        fn insert_hydrated(&mut self, raw_path: &Path, data: Vec<u8>) {
            let path = normalize_path(raw_path);
            if path.as_os_str().is_empty() {
                return;
            }
            if let Some(parent) = path.parent() {
                for ancestor in parent.ancestors() {
                    if !ancestor.as_os_str().is_empty() {
                        self.dirs.insert(ancestor.to_owned());
                    }
                }
            }
            self.dirs.remove(&path);
            self.files.insert(path, data);
        }
    }

    thread_local! {
        static STORAGE: RefCell<FileSystem> = RefCell::new(FileSystem::default());
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn hydrate_from_browser() {
        let count = unsafe { nro_fs_snapshot_count() };
        if count == 0 {
            return;
        }
        STORAGE.with_borrow_mut(|fs| {
            for index in 0..count {
                let path_len = unsafe { nro_fs_snapshot_path_len(index) } as usize;
                let data_len = unsafe { nro_fs_snapshot_data_len(index) } as usize;
                if path_len == 0 {
                    continue;
                }
                let mut path_buf = vec![0u8; path_len];
                let mut data_buf = vec![0u8; data_len];
                let ok = unsafe {
                    nro_fs_snapshot_copy(
                        index,
                        path_buf.as_mut_ptr(),
                        path_len as u32,
                        data_buf.as_mut_ptr(),
                        data_len as u32,
                    )
                };
                if ok == 1 {
                    if let Ok(path_str) = String::from_utf8(path_buf) {
                        fs.insert_hydrated(Path::new(&path_str), data_buf);
                    }
                }
            }
        });
        unsafe { nro_fs_snapshot_clear() };
    }

    pub(crate) fn is_file(path: impl AsRef<Path>) -> bool {
        let path = normalize_path(path.as_ref());
        STORAGE.with_borrow(|fs| fs.files.contains_key(&path))
    }

    pub(crate) fn is_dir(path: impl AsRef<Path>) -> bool {
        let path = normalize_path(path.as_ref());
        STORAGE.with_borrow(|fs| fs.dirs.contains(&path))
    }

    pub(crate) fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
        let path = normalize_path(path.as_ref());
        STORAGE.with_borrow(|fs| {
            fs.files
                .get(&path)
                .cloned()
                .ok_or_else(|| ErrorKind::NotFound.into())
        })
    }

    pub(crate) fn read_to_string(path: impl AsRef<Path>) -> Result<String> {
        String::from_utf8(read(path)?).map_err(|error| Error::new(ErrorKind::InvalidData, error))
    }

    pub(crate) fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> Result<()> {
        let path = normalize_path(path.as_ref());
        let bytes = contents.as_ref();
        STORAGE.with_borrow_mut(|fs| -> Result<()> {
            if !fs.parent_exists(&path) {
                return Err(Error::from(ErrorKind::NotFound));
            }
            if fs.dirs.contains(&path) {
                return Err(Error::from(ErrorKind::IsADirectory));
            }
            fs.files.insert(path.clone(), bytes.to_vec());
            Ok(())
        })?;
        #[cfg(target_arch = "wasm32")]
        persist_put(&path, bytes);
        Ok(())
    }

    pub(crate) fn create_dir(path: impl AsRef<Path>) -> Result<()> {
        let path = normalize_path(path.as_ref());
        STORAGE.with_borrow_mut(|fs| {
            if !fs.parent_exists(&path) {
                return Err(ErrorKind::NotFound.into());
            }
            if fs.files.contains_key(&path) || !fs.dirs.insert(path) {
                return Err(ErrorKind::AlreadyExists.into());
            }
            Ok(())
        })
    }

    pub(crate) fn create_dir_all(path: impl AsRef<Path>) -> Result<()> {
        let path = normalize_path(path.as_ref());
        STORAGE.with_borrow_mut(|fs| {
            if path.ancestors().any(|part| fs.files.contains_key(part)) {
                return Err(ErrorKind::NotADirectory.into());
            }
            fs.dirs.extend(
                path.ancestors()
                    .filter(|part| !part.as_os_str().is_empty())
                    .map(Path::to_owned),
            );
            Ok(())
        })
    }

    pub(crate) fn remove_file(path: impl AsRef<Path>) -> Result<()> {
        let path = normalize_path(path.as_ref());
        STORAGE.with_borrow_mut(|fs| -> Result<()> {
            fs.files
                .remove(&path)
                .map(|_| ())
                .ok_or_else(|| Error::from(ErrorKind::NotFound))
        })?;
        #[cfg(target_arch = "wasm32")]
        persist_delete(&path);
        Ok(())
    }

    pub(crate) fn remove_dir_all(path: impl AsRef<Path>) -> Result<()> {
        let path = normalize_path(path.as_ref());
        STORAGE.with_borrow_mut(|fs| -> Result<()> {
            if !fs.dirs.contains(&path) {
                return Err(Error::from(ErrorKind::NotFound));
            }
            fs.files.retain(|entry, _| !entry.starts_with(&path));
            fs.dirs.retain(|entry| !entry.starts_with(&path));
            Ok(())
        })?;
        #[cfg(target_arch = "wasm32")]
        persist_delete_prefix(&path);
        Ok(())
    }

    pub(crate) fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
        let from = normalize_path(from.as_ref());
        let to = normalize_path(to.as_ref());
        let moved_bytes = STORAGE.with_borrow_mut(|fs| -> Result<Vec<u8>> {
            if !fs.parent_exists(&to) {
                return Err(Error::from(ErrorKind::NotFound));
            }
            if fs.dirs.contains(&to) {
                return Err(Error::from(ErrorKind::IsADirectory));
            }
            let contents = fs
                .files
                .remove(&from)
                .ok_or_else(|| Error::from(ErrorKind::NotFound))?;
            let copy = contents.clone();
            fs.files.insert(to.clone(), contents);
            Ok(copy)
        })?;
        #[cfg(target_arch = "wasm32")]
        {
            persist_put(&to, &moved_bytes);
            persist_delete(&from);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = moved_bytes;
        Ok(())
    }

    pub(crate) fn remove_sibling_generation_dirs(base: &Path, keep_name: &str) {
        let base = normalize_path(base);
        let stale: Vec<PathBuf> = STORAGE.with_borrow(|fs| {
            fs.dirs
                .iter()
                .filter(|dir| {
                    dir.parent() == Some(base.as_path())
                        && dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|name| name != keep_name && name.starts_with("generation-"))
                })
                .cloned()
                .collect()
        });
        for dir in stale {
            let _ = remove_dir_all(&dir);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn keeps_resource_generations_isolated_and_replaces_current_marker() {
            create_dir_all("cache/servers/a/x3").unwrap();
            create_dir("cache/servers/a/x3/incomplete").unwrap();
            write("cache/servers/a/x3/incomplete/Big0", [1, 2, 3]).unwrap();
            create_dir("cache/servers/a/x3/complete").unwrap();
            write("cache/servers/a/x3/current.txt", b"incomplete").unwrap();
            write("cache/servers/a/x3/current.tmp", b"complete").unwrap();
            rename(
                "cache/servers/a/x3/current.tmp",
                "cache/servers/a/x3/current.txt",
            )
            .unwrap();
            remove_dir_all("cache/servers/a/x3/incomplete").unwrap();
            assert!(!is_dir("cache/servers/a/x3/incomplete"));
            assert!(!is_file("cache/servers/a/x3/incomplete/Big0"));
            assert!(is_dir("cache/servers/a/x3/complete"));
            assert_eq!(
                read_to_string("cache/servers/a/x3/current.txt").unwrap(),
                "complete"
            );
            remove_file("cache/servers/a/x3/current.txt").unwrap();
            assert!(!is_file("cache/servers/a/x3/current.txt"));
        }

        #[test]
        fn hydration_rebuilds_parent_dirs_and_prunes_old_generations() {
            STORAGE.with_borrow_mut(|fs| {
                fs.insert_hydrated(
                    Path::new("./rms_cache/servers/abc/res/x3/generation-old/Big0"),
                    b"old".to_vec(),
                );
                fs.insert_hydrated(
                    Path::new("rms_cache/servers/abc/res/x3/generation-new/Big0"),
                    b"new".to_vec(),
                );
            });
            assert!(is_dir("rms_cache/servers/abc/res/x3"));
            assert!(is_file("rms_cache/servers/abc/res/x3/generation-old/Big0"));
            remove_sibling_generation_dirs(
                Path::new("rms_cache/servers/abc/res/x3"),
                "generation-new",
            );
            assert!(!is_dir("rms_cache/servers/abc/res/x3/generation-old"));
            assert!(!is_file("rms_cache/servers/abc/res/x3/generation-old/Big0"));
            assert!(is_file("rms_cache/servers/abc/res/x3/generation-new/Big0"));
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use memory::{
    create_dir, create_dir_all, hydrate_from_browser, is_dir, is_file, read, read_to_string,
    remove_dir_all, remove_file, remove_sibling_generation_dirs, rename, write,
};
