use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const DEFAULT_LOG_FILE: &str = "logs/nro-server.log";
const DEFAULT_MAX_BYTES: u64 = 20 * 1024 * 1024;
const DEFAULT_RETAINED_FILES: usize = 5;
const MAX_RETAINED_FILES: u64 = 100;
const MAX_LINE_BYTES: usize = 64 * 1024;
const LOG_BUFFER_BYTES: usize = 64 * 1024;

const LOG_QUEUE_CAPACITY: usize = 8192;

enum LogMessage {
    Line {
        line: String,
        flush: bool,
        console: bool,
        to_stderr: bool,
    },
    Flush(std::sync::mpsc::SyncSender<()>),
}

struct AsyncLogger {
    sender: std::sync::mpsc::SyncSender<LogMessage>,
    path: PathBuf,
}

static ASYNC_LOGGER: OnceLock<AsyncLogger> = OnceLock::new();
static MIN_LEVEL: AtomicU8 = AtomicU8::new(Level::Info.rank());
static CONSOLE_ENABLED: AtomicBool = AtomicBool::new(true);
static FILE_ERROR_REPORTED: AtomicBool = AtomicBool::new(false);
static DROPPED_LOGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[must_use]
pub fn dropped_logs_count() -> u64 {
    DROPPED_LOGS.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    const fn rank(self) -> u8 {
        match self {
            Self::Debug => 10,
            Self::Info => 20,
            Self::Warn => 30,
            Self::Error => 40,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LogConfig {
    pub path: PathBuf,
    pub max_bytes: u64,
    /// Total number of files to keep, including the active log file.
    pub retained_files: usize,
}

impl LogConfig {
    fn from_env() -> io::Result<(Self, u8, bool)> {
        let path = env::var_os("NRO_LOG_FILE")
            .filter(|value| !value.is_empty())
            .map_or_else(|| PathBuf::from(DEFAULT_LOG_FILE), PathBuf::from);
        let max_bytes = parse_positive_env("NRO_LOG_MAX_BYTES", DEFAULT_MAX_BYTES)?;
        let retained_files = parse_positive_env(
            "NRO_LOG_FILES",
            u64::try_from(DEFAULT_RETAINED_FILES).unwrap_or(5),
        )?;
        if retained_files > MAX_RETAINED_FILES {
            return Err(invalid_input(format!(
                "NRO_LOG_FILES cannot exceed {MAX_RETAINED_FILES}"
            )));
        }
        let retained_files = usize::try_from(retained_files)
            .map_err(|_| invalid_input("NRO_LOG_FILES is too large for this operating system"))?;
        let min_level = parse_level_env()?;
        let console_enabled = parse_bool_env("NRO_LOG_CONSOLE", true)?;
        Ok((
            Self {
                path,
                max_bytes,
                retained_files,
            },
            min_level,
            console_enabled,
        ))
    }
}

struct FileSink {
    config: LogConfig,
    file: Option<BufWriter<File>>,
    bytes_written: u64,
}

impl FileSink {
    fn open(config: LogConfig) -> io::Result<Self> {
        create_parent_directory(&config.path)?;
        let file = open_append(&config.path)?;
        let bytes_written = file.metadata()?.len();
        Ok(Self {
            config,
            file: Some(BufWriter::with_capacity(LOG_BUFFER_BYTES, file)),
            bytes_written,
        })
    }

    fn write_line(&mut self, line: &str, flush: bool, sync: bool) -> io::Result<()> {
        self.ensure_open()?;
        let record_bytes = u64::try_from(line.len().saturating_add(1)).unwrap_or(u64::MAX);
        if self.bytes_written > 0
            && self.bytes_written.saturating_add(record_bytes) > self.config.max_bytes
        {
            self.rotate()?;
        }
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| io::Error::other("log file is not open"))?;
        writeln!(file, "{line}")?;
        if flush {
            file.flush()?;
        }
        if sync {
            file.get_ref().sync_data()?;
        }
        self.bytes_written = self.bytes_written.saturating_add(record_bytes);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
            file.get_ref().sync_data()?;
        }
        Ok(())
    }

    fn ensure_open(&mut self) -> io::Result<()> {
        if self.file.is_some() {
            return Ok(());
        }
        create_parent_directory(&self.config.path)?;
        let file = open_append(&self.config.path)?;
        self.bytes_written = file.metadata()?.len();
        self.file = Some(BufWriter::with_capacity(LOG_BUFFER_BYTES, file));
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        if let Some(mut file) = self.file.take() {
            file.flush()?;
            file.get_ref().sync_data()?;
        }

        let rotation = self.rotate_closed_file();
        let file = open_append(&self.config.path)?;
        self.bytes_written = file.metadata()?.len();
        self.file = Some(BufWriter::with_capacity(LOG_BUFFER_BYTES, file));
        rotation
    }

    fn rotate_closed_file(&self) -> io::Result<()> {
        if self.config.retained_files == 1 {
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&self.config.path)?;
            return Ok(());
        }

        for index in (1..self.config.retained_files).rev() {
            let destination = backup_path(&self.config.path, index);
            if destination.exists() {
                fs::remove_file(&destination)?;
            }
            let source = if index == 1 {
                self.config.path.clone()
            } else {
                backup_path(&self.config.path, index - 1)
            };
            if source.exists() {
                fs::rename(source, destination)?;
            }
        }
        Ok(())
    }
}

/// Initializes the process-wide file logger from environment variables.
///
/// `NRO_LOG_FILE` selects the file, `NRO_LOG_LEVEL` accepts
/// `DEBUG|INFO|WARN|ERROR|OFF`, `NRO_LOG_MAX_BYTES` controls rotation size, and
/// `NRO_LOG_FILES` controls the total number of retained files, and
/// `NRO_LOG_CONSOLE` controls whether records are duplicated to stdout/stderr.
pub fn init_from_env() -> io::Result<PathBuf> {
    if let Some(logger) = ASYNC_LOGGER.get() {
        return Ok(logger.path.clone());
    }

    let (config, min_level, console_enabled) = LogConfig::from_env()?;
    let path = config.path.clone();
    let mut sink = FileSink::open(config)?;
    MIN_LEVEL.store(min_level, Ordering::Release);
    CONSOLE_ENABLED.store(console_enabled, Ordering::Release);

    let (sender, receiver) = std::sync::mpsc::sync_channel::<LogMessage>(LOG_QUEUE_CAPACITY);
    let _worker = std::thread::Builder::new()
        .name("nro-log-worker".to_owned())
        .spawn(move || {
            while let Ok(msg) = receiver.recv() {
                match msg {
                    LogMessage::Line {
                        line,
                        flush,
                        console,
                        to_stderr,
                    } => {
                        if console {
                            if to_stderr {
                                eprintln!("{line}");
                            } else {
                                println!("{line}");
                            }
                        }
                        if sink.write_line(&line, flush, false).is_err()
                            && !FILE_ERROR_REPORTED.swap(true, Ordering::AcqRel)
                        {
                            eprintln!("nro-server: failed writing to log file");
                        }
                    }
                    LogMessage::Flush(ack) => {
                        let _ = sink.flush();
                        let _ = ack.send(());
                    }
                }
            }
            let _ = sink.flush();
        })?;

    let async_logger = AsyncLogger {
        sender,
        path: path.clone(),
    };
    if ASYNC_LOGGER.set(async_logger).is_err() {
        return ASYNC_LOGGER
            .get()
            .map(|l| l.path.clone())
            .ok_or_else(|| io::Error::other("async logger initialization conflict"));
    }
    Ok(path)
}

pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let message = panic_info.payload().downcast_ref::<&str>().map_or_else(
            || {
                panic_info
                    .payload()
                    .downcast_ref::<String>()
                    .map_or("non-string panic payload", String::as_str)
            },
            |message| *message,
        );
        let location = panic_info.location().map_or_else(
            || "unknown".to_owned(),
            |location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            },
        );
        event(
            Level::Error,
            "process",
            "panic",
            &[("location", location), ("message", message.to_owned())],
        );
        let _ = flush();
        previous(panic_info);
    }));
}

#[must_use]
pub fn enabled(level: Level) -> bool {
    level.rank() >= MIN_LEVEL.load(Ordering::Relaxed)
}

pub fn event(level: Level, target: &str, name: &str, fields: &[(&str, String)]) {
    if !enabled(level) {
        return;
    }

    let line = format_event(level, target, name, fields);
    let console = CONSOLE_ENABLED.load(Ordering::Relaxed);
    let to_stderr = level == Level::Error;

    let Some(logger) = ASYNC_LOGGER.get() else {
        if console {
            if to_stderr {
                eprintln!("{line}");
            } else {
                println!("{line}");
            }
        }
        return;
    };
    let msg = LogMessage::Line {
        line,
        flush: matches!(level, Level::Warn | Level::Error),
        console,
        to_stderr,
    };
    match logger.sender.try_send(msg) {
        Ok(()) => FILE_ERROR_REPORTED.store(false, Ordering::Release),
        Err(std::sync::mpsc::TrySendError::Full(_)) => {
            DROPPED_LOGS.fetch_add(1, Ordering::Relaxed);
            if !FILE_ERROR_REPORTED.swap(true, Ordering::AcqRel) {
                eprintln!("nro-server: log queue capacity exceeded; dropping log lines");
            }
        }
        Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {}
    }
}

pub fn flush() -> io::Result<()> {
    let Some(logger) = ASYNC_LOGGER.get() else {
        return Ok(());
    };
    let (ack_tx, ack_rx) = std::sync::mpsc::sync_channel(1);
    if logger.sender.send(LogMessage::Flush(ack_tx)).is_ok() {
        let _ = ack_rx.recv_timeout(std::time::Duration::from_secs(5));
    }
    Ok(())
}

fn format_event(level: Level, target: &str, name: &str, fields: &[(&str, String)]) -> String {
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis());
    let thread = std::thread::current();
    let thread_name = thread.name().unwrap_or("unnamed");
    let thread_id = format!("{:?}", thread.id());
    let mut line = format!(
        "ts_ms={timestamp_ms} level={} pid={} thread={} thread_id={} target={} event={}",
        level.as_str(),
        std::process::id(),
        clean(thread_name),
        clean(&thread_id),
        clean(target),
        clean(name)
    );
    for (key, value) in fields {
        line.push(' ');
        line.push_str(&clean(key));
        line.push('=');
        line.push_str(&quote(value));
    }
    truncate_line(line)
}

fn truncate_line(mut line: String) -> String {
    const SUFFIX: &str = " truncated=true";

    if line.len() <= MAX_LINE_BYTES {
        return line;
    }
    let mut end = MAX_LINE_BYTES.saturating_sub(SUFFIX.len());
    while !line.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    line.truncate(end);
    line.push_str(SUFFIX);
    line
}

fn create_parent_directory(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

fn backup_path(path: &Path, index: usize) -> PathBuf {
    let mut value: OsString = path.as_os_str().to_os_string();
    value.push(format!(".{index}"));
    PathBuf::from(value)
}

fn parse_positive_env(name: &str, default: u64) -> io::Result<u64> {
    let Some(raw) = env::var_os(name) else {
        return Ok(default);
    };
    let raw = raw
        .into_string()
        .map_err(|_| invalid_input(format!("{name} must contain valid UTF-8")))?;
    let value = raw
        .parse::<u64>()
        .map_err(|_| invalid_input(format!("{name} must be a positive integer")))?;
    if value == 0 {
        return Err(invalid_input(format!("{name} must be greater than zero")));
    }
    Ok(value)
}

fn parse_level_env() -> io::Result<u8> {
    let Some(raw) = env::var_os("NRO_LOG_LEVEL") else {
        return Ok(Level::Info.rank());
    };
    let raw = raw
        .into_string()
        .map_err(|_| invalid_input("NRO_LOG_LEVEL must contain valid UTF-8"))?;
    match raw.trim().to_ascii_uppercase().as_str() {
        "DEBUG" => Ok(Level::Debug.rank()),
        "INFO" => Ok(Level::Info.rank()),
        "WARN" | "WARNING" => Ok(Level::Warn.rank()),
        "ERROR" => Ok(Level::Error.rank()),
        "OFF" => Ok(u8::MAX),
        _ => Err(invalid_input(
            "NRO_LOG_LEVEL must be DEBUG, INFO, WARN, ERROR, or OFF",
        )),
    }
}

fn parse_bool_env(name: &str, default: bool) -> io::Result<bool> {
    let Some(raw) = env::var_os(name) else {
        return Ok(default);
    };
    let raw = raw
        .into_string()
        .map_err(|_| invalid_input(format!("{name} must contain valid UTF-8")))?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(invalid_input(format!(
            "{name} must be true, false, 1, 0, yes, no, on, or off"
        ))),
    }
}

fn invalid_input(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn clean(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || "._-".contains(character) {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn quote(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace(['\r', '\n', '\t'], " ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_FILE: AtomicU64 = AtomicU64::new(1);

    fn test_path(name: &str) -> PathBuf {
        let suffix = NEXT_TEST_FILE.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "nro-server-logging-{}-{name}-{suffix}.log",
            std::process::id()
        ))
    }

    fn test_config(path: PathBuf, max_bytes: u64, retained_files: usize) -> LogConfig {
        LogConfig {
            path,
            max_bytes,
            retained_files,
        }
    }

    #[test]
    fn sanitizes_log_keys_and_values() {
        assert_eq!(clean("peer addr"), "peer_addr");
        assert_eq!(quote("a\nb\tc"), "\"a b c\"");
        let line = format_event(
            Level::Warn,
            "auth target",
            "login failed",
            &[("reason text", "bad\nrecord".to_owned())],
        );
        assert!(line.contains("level=WARN"));
        assert!(line.contains("target=auth_target"));
        assert!(line.contains("event=login_failed"));
        assert!(line.contains("reason_text=\"bad record\""));
        assert!(!line.contains('\n'));
    }

    #[test]
    fn truncates_long_lines_on_a_utf8_boundary() {
        let line = truncate_line("é".repeat(MAX_LINE_BYTES));
        assert!(line.len() <= MAX_LINE_BYTES);
        assert!(line.ends_with(" truncated=true"));
    }

    #[test]
    fn file_sink_appends_instead_of_overwriting() {
        let path = test_path("append");
        {
            let mut sink = FileSink::open(test_config(path.clone(), 1024, 2)).unwrap();
            sink.write_line("first", false, false).unwrap();
        }
        {
            let mut sink = FileSink::open(test_config(path.clone(), 1024, 2)).unwrap();
            sink.write_line("second", false, false).unwrap();
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "first\nsecond\n");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_sink_flushes_warning_records_immediately() {
        let path = test_path("warning-flush");
        let mut sink = FileSink::open(test_config(path.clone(), 1024, 2)).unwrap();
        sink.write_line("warning", true, false).unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "warning\n");
        drop(sink);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_sink_rotates_and_keeps_configured_file_count() {
        let path = test_path("rotate");
        let mut sink = FileSink::open(test_config(path.clone(), 13, 3)).unwrap();
        sink.write_line("first", false, false).unwrap();
        sink.write_line("second", false, false).unwrap();
        sink.write_line("third", false, false).unwrap();
        sink.write_line("fourth", false, false).unwrap();
        sink.write_line("fifth", false, false).unwrap();
        sink.write_line("sixth", false, false).unwrap();
        sink.flush().unwrap();
        drop(sink);

        assert_eq!(fs::read_to_string(&path).unwrap(), "fifth\nsixth\n");
        assert_eq!(
            fs::read_to_string(backup_path(&path, 1)).unwrap(),
            "third\nfourth\n"
        );
        assert_eq!(
            fs::read_to_string(backup_path(&path, 2)).unwrap(),
            "first\nsecond\n"
        );
        assert!(!backup_path(&path, 3).exists());

        fs::remove_file(&path).unwrap();
        fs::remove_file(backup_path(&path, 1)).unwrap();
        fs::remove_file(backup_path(&path, 2)).unwrap();
    }
}
