use crate::logging::{self, Level};
use std::{
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

const ADMIN_BOSS_STATUS_INTERVAL: Duration = Duration::from_secs(1);
pub(crate) const ADMIN_REPLACEMENT_MARKERS: [&str; 3] = [
    ".nro-admin-replacement.staging",
    ".nro-admin-replacement.prepared",
    ".nro-admin-replacement.committed",
];
const ADMIN_RECOVERY_RETRY_INTERVAL: Duration = Duration::from_millis(100);
const ADMIN_RECOVERY_RETRY_ATTEMPTS: usize = 100;

pub(crate) struct AdminOnlineMarker {
    path: PathBuf,
    server_lock: fs::File,
    running: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl AdminOnlineMarker {
    pub(crate) fn create(data_directory: &Path) -> io::Result<Self> {
        let runtime_directory = data_directory.join("runtime");
        fs::create_dir_all(&runtime_directory)?;
        let server_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(runtime_directory.join(".nro-server.lock"))?;
        server_lock.try_lock().map_err(|error| match error {
            fs::TryLockError::Error(error) => error,
            fs::TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                format!(
                    "another game server is already using data directory {}",
                    data_directory.display()
                ),
            ),
        })?;

        let path = runtime_directory.join("server.online");
        refresh_admin_online_marker(&path)?;
        let running = Arc::new(AtomicBool::new(true));
        let heartbeat_running = Arc::clone(&running);
        let heartbeat_path = path.clone();
        let worker = match thread::Builder::new()
            .name("nro-admin-online".to_owned())
            .spawn(move || {
                while heartbeat_running.load(Ordering::Acquire) {
                    thread::sleep(ADMIN_BOSS_STATUS_INTERVAL);
                    if heartbeat_running.load(Ordering::Acquire)
                        && let Err(error) = refresh_admin_online_marker(&heartbeat_path)
                    {
                        logging::event(
                            Level::Warn,
                            "admin",
                            "online_marker_write_failed",
                            &[("error", error.to_string())],
                        );
                    }
                }
            }) {
            Ok(worker) => worker,
            Err(error) => {
                let _ = fs::remove_file(&path);
                return Err(error);
            }
        };
        Ok(Self {
            path,
            server_lock,
            running,
            worker: Some(worker),
        })
    }
}

impl Drop for AdminOnlineMarker {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = fs::remove_file(&self.path);
        let _ = self.server_lock.unlock();
    }
}

pub(crate) fn refresh_admin_online_marker(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        path,
        format!(
            r#"{{"online":true,"pid":{},"updated_at_ms":{}}}"#,
            std::process::id(),
            super::unix_time_millis()
        ),
    )
}

pub(crate) fn wait_for_admin_mutation(data_directory: &Path) -> io::Result<()> {
    let mongodb_directory = if data_directory.join("mongodb").is_dir() {
        data_directory.join("mongodb")
    } else {
        data_directory.to_path_buf()
    };
    let lock_path = mongodb_directory.join(".nro-admin-mutation.lock");
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)?;
    for attempt in 0..=ADMIN_RECOVERY_RETRY_ATTEMPTS {
        lock_file.lock()?;
        let mut unresolved = None;
        for marker in ADMIN_REPLACEMENT_MARKERS {
            let marker_path = mongodb_directory.join(marker);
            if marker_path.try_exists()? {
                unresolved = Some(marker_path);
                break;
            }
        }
        lock_file.unlock()?;
        let Some(marker_path) = unresolved else {
            return Ok(());
        };
        if attempt == ADMIN_RECOVERY_RETRY_ATTEMPTS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "unresolved admin data transaction {}; NRO Data Studio could not recover it within 10 seconds",
                    marker_path.display()
                ),
            ));
        }
        thread::sleep(ADMIN_RECOVERY_RETRY_INTERVAL);
    }
    unreachable!("admin recovery retry loop always returns")
}
