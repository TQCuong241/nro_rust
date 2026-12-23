use crate::web_fs as fs;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;

pub const MAX_RESOURCE_FILES: usize = 16_384;
pub const MAX_RESOURCE_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_RESOURCE_FILE_BYTES: usize = 8 * 1024 * 1024 - 512;
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

pub fn content_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

pub fn server_cache_directory(root: &Path, host: &str, port: u16) -> PathBuf {
    let endpoint = format!("{}:{port}", host.to_ascii_lowercase());
    root.join("servers")
        .join(format!("{:016x}", content_hash(endpoint.as_bytes())))
}

pub fn resource_name(original: &str) -> io::Result<&str> {
    if original.contains(['\\', ':']) || original.split('/').any(|part| part == ".." || part == ".")
    {
        return Err(invalid("unsafe resource path"));
    }
    let name = original.rsplit('/').next().unwrap_or_default();
    if name.is_empty()
        || name.len() > 180
        || name.ends_with('.')
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_$.-".contains(&byte))
        || name.starts_with('.')
    {
        return Err(invalid("invalid resource filename"));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "manifest.txt" | "current.txt"
    ) || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
    {
        return Err(invalid("reserved resource filename"));
    }
    Ok(name)
}

fn zoom_directory(root: &Path, zoom: u8) -> PathBuf {
    root.join("res").join(format!("x{}", zoom.clamp(1, 4)))
}

pub fn current_directory(root: &Path, zoom: u8) -> Option<PathBuf> {
    let base = zoom_directory(root, zoom);
    let name = fs::read_to_string(base.join("current.txt")).ok()?;
    let name = name.trim();
    if !name.starts_with("generation-")
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-' || byte.is_ascii_lowercase())
    {
        return None;
    }
    let directory = base.join(name);
    fs::is_file(directory.join("manifest.txt")).then_some(directory)
}

pub fn validated_directory(root: &Path, zoom: u8, version: i32) -> Option<PathBuf> {
    let directory = current_directory(root, zoom)?;
    let manifest = fs::read_to_string(directory.join("manifest.txt")).ok()?;
    let mut lines = manifest.lines();
    if lines.next()? != format!("version={version}") {
        return None;
    }
    let expected = lines
        .next()?
        .strip_prefix("count=")?
        .parse::<usize>()
        .ok()?;
    if expected == 0 || expected > MAX_RESOURCE_FILES {
        return None;
    }
    let mut seen = BTreeMap::new();
    let mut total = 0_usize;
    for line in lines {
        let mut fields = line.split('\t');
        let name = fields.next()?;
        if resource_name(name).ok()? != name || seen.insert(name.to_ascii_lowercase(), ()).is_some()
        {
            return None;
        }
        let length = fields.next()?.parse::<usize>().ok()?;
        let hash = u64::from_str_radix(fields.next()?, 16).ok()?;
        if fields.next().is_some() || length == 0 || length > MAX_RESOURCE_FILE_BYTES {
            return None;
        }
        total = total.checked_add(length)?;
        if total > MAX_RESOURCE_BYTES {
            return None;
        }
        let bytes = fs::read(directory.join(name)).ok()?;
        if bytes.len() != length || content_hash(&bytes) != hash {
            return None;
        }
    }
    (seen.len() == expected).then_some(directory)
}

#[cfg(target_arch = "wasm32")]
fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(path, bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        GENERATION.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub struct ResourceDownload {
    base: PathBuf,
    directory: PathBuf,
    expected: usize,
    entries: BTreeMap<String, (usize, u64)>,
    pub bytes: usize,
    published: bool,
}

impl ResourceDownload {
    pub fn start(root: &Path, zoom: u8, expected: usize) -> io::Result<Self> {
        if expected == 0 || expected > MAX_RESOURCE_FILES {
            return Err(invalid("invalid resource count"));
        }
        let base = zoom_directory(root, zoom);
        fs::create_dir_all(&base)?;
        #[cfg(not(target_arch = "wasm32"))]
        let unique_prefix = format!(
            "{}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            std::process::id(),
        );
        #[cfg(target_arch = "wasm32")]
        let unique_prefix = format!("browser-{}", crate::clock::unix_time().as_millis());
        let directory = loop {
            let name = format!(
                "generation-{unique_prefix}-{}",
                GENERATION.fetch_add(1, Ordering::Relaxed)
            );
            let candidate = base.join(name);
            if !fs::is_dir(&candidate) {
                break candidate;
            }
        };
        fs::create_dir(&directory)?;
        Ok(Self {
            base,
            directory,
            expected,
            entries: BTreeMap::new(),
            bytes: 0,
            published: false,
        })
    }

    pub fn received(&self) -> usize {
        self.entries.len()
    }

    pub fn write(&mut self, original: &str, bytes: &[u8]) -> io::Result<()> {
        let name = resource_name(original)?;
        if self.entries.len() >= self.expected
            || self
                .entries
                .keys()
                .any(|existing| existing.eq_ignore_ascii_case(name))
        {
            return Err(invalid("duplicate or excess resource"));
        }
        if bytes.is_empty()
            || bytes.len() > MAX_RESOURCE_FILE_BYTES
            || self.bytes.saturating_add(bytes.len()) > MAX_RESOURCE_BYTES
        {
            return Err(invalid("invalid resource length"));
        }
        fs::write(self.directory.join(name), bytes)?;
        self.entries
            .insert(name.to_owned(), (bytes.len(), content_hash(bytes)));
        self.bytes += bytes.len();
        Ok(())
    }

    pub fn complete(mut self, version: i32) -> io::Result<PathBuf> {
        if version <= 0 || self.received() != self.expected {
            return Err(invalid("incomplete resource download"));
        }
        let mut manifest = format!("version={version}\ncount={}\n", self.expected);
        for (name, (length, hash)) in &self.entries {
            manifest.push_str(&format!("{name}\t{length}\t{hash:016x}\n"));
        }
        atomic_write(&self.directory.join("manifest.txt"), manifest.as_bytes())?;
        let name = self
            .directory
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("invalid cache generation"))?;
        atomic_write(&self.base.join("current.txt"), name.as_bytes())?;
        fs::remove_sibling_generation_dirs(&self.base, name);
        self.published = true;
        Ok(self.directory.clone())
    }
}

impl Drop for ResourceDownload {
    fn drop(&mut self) {
        if !self.published
            && self.directory.parent() == Some(self.base.as_path())
            && self
                .directory
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("generation-"))
        {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }
}

#[cfg(test)]
#[path = "resource_cache_tests.rs"]
mod tests;
