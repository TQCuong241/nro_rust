//! Durable command channel between the admin web and game runtime.

#[path = "admin_runtime_mongodb.rs"]
mod native;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COMMAND_DIRECTORY: &str = "admin-commands";
const INBOX_DIRECTORY: &str = "inbox";
const OUTBOX_DIRECTORY: &str = "outbox";
const JOURNAL_DIRECTORY: &str = "journal";
const MAX_COMMAND_BYTES: u64 = 64 * 1024;
const MAX_RESPONSE_BYTES: u64 = 512 * 1024;
const MAX_JOURNAL_BYTES: u64 = MAX_RESPONSE_BYTES + 4 * 1024;
static NEXT_COMMAND_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminRuntimeCommand {
    pub id: String,
    pub action: String,
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct ClaimedAdminRuntimeCommand {
    pub command: AdminRuntimeCommand,
    processing_path: PathBuf,
}

#[derive(Debug)]
pub struct RejectedAdminRuntimeCommand {
    pub id: String,
    pub error: String,
    processing_path: PathBuf,
}

#[derive(Debug)]
pub enum PendingAdminRuntimeCommand {
    Valid(ClaimedAdminRuntimeCommand),
    Replay {
        command: ClaimedAdminRuntimeCommand,
        response: String,
    },
    Interrupted(ClaimedAdminRuntimeCommand),
    Invalid(RejectedAdminRuntimeCommand),
}

pub fn submit_admin_runtime_command(
    runtime_directory: &Path,
    action: &str,
    fields: &BTreeMap<String, String>,
    timeout: Duration,
) -> io::Result<String> {
    submit_admin_runtime_command_with_id(runtime_directory, action, fields, None, timeout)
}

pub fn submit_admin_runtime_command_with_id(
    runtime_directory: &Path,
    action: &str,
    fields: &BTreeMap<String, String>,
    request_id: Option<&str>,
    timeout: Duration,
) -> io::Result<String> {
    validate_token("action", action)?;
    for key in fields.keys() {
        validate_token("field name", key)?;
    }
    if nro_database::storage::enabled() {
        return native::submit(action, fields, request_id, timeout);
    }
    let directories = ensure_command_directories(runtime_directory)?;
    let id = match request_id {
        Some(id) => {
            validate_token("command id", id)?;
            id.to_owned()
        }
        None => next_command_id(),
    };
    let command = AdminRuntimeCommand {
        id: id.clone(),
        action: action.to_owned(),
        fields: fields.clone(),
    };
    if let Some(response) = completed_response(&directories.journal, &command)? {
        let _ = remove_file_if_exists(&directories.outbox.join(format!("{id}.response")));
        return Ok(response);
    }
    let inbox = &directories.inbox;
    let outbox = &directories.outbox;
    let request_path = inbox.join(format!("{id}.request"));
    let temporary_path = inbox.join(format!(".{id}.request.tmp"));
    let response_path = outbox.join(format!("{id}.response"));
    let processing_path = inbox.join(format!("{id}.processing"));
    let body = encode_command(&command);
    if request_path.try_exists()? {
        ensure_same_command(&request_path, &command)?;
    } else if processing_path.try_exists()? {
        ensure_same_command(&processing_path, &command)?;
    } else {
        remove_file_if_exists(&temporary_path)?;
        write_new_file(&temporary_path, body.as_bytes())?;
        if let Err(error) = fs::rename(&temporary_path, &request_path) {
            let _ = fs::remove_file(&temporary_path);
            if request_path.try_exists()? {
                ensure_same_command(&request_path, &command)?;
            } else if processing_path.try_exists()? {
                ensure_same_command(&processing_path, &command)?;
            } else {
                return Err(error);
            }
        }
    }

    let deadline = Instant::now() + timeout;
    loop {
        if let Some(response) = completed_response(&directories.journal, &command)? {
            let _ = remove_file_if_exists(&response_path);
            return Ok(response);
        }
        match read_limited_file(&response_path, MAX_RESPONSE_BYTES) {
            Ok(response) => {
                remove_file_if_exists(&response_path)?;
                return Ok(response);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "game server did not answer admin command {id} in time; the command remains queued and retrying with the same request id is safe"
                ),
            ));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

pub fn claim_admin_runtime_commands(
    runtime_directory: &Path,
) -> io::Result<Vec<PendingAdminRuntimeCommand>> {
    if nro_database::storage::enabled() {
        return native::claim();
    }
    let directories = ensure_command_directories(runtime_directory)?;
    let inbox = &directories.inbox;
    let mut processing = fs::read_dir(inbox)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "processing")
        })
        .collect::<Vec<_>>();
    processing.sort_unstable();
    let mut processing_ids = processing
        .iter()
        .filter_map(|path| path.file_stem().and_then(|name| name.to_str()))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let mut requests = fs::read_dir(inbox)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "request")
        })
        .collect::<Vec<_>>();
    requests.sort_unstable();

    for request_path in requests {
        let Some(file_stem) = request_path.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
        let id = file_stem.to_owned();
        if processing_ids.contains(&id) {
            continue;
        }
        let processing_path = inbox.join(format!("{id}.processing"));
        match fs::rename(&request_path, &processing_path) {
            Ok(()) => {
                processing_ids.insert(id);
                processing.push(processing_path);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
    }
    processing.sort_unstable();

    let mut commands = Vec::with_capacity(processing.len());
    for processing_path in processing {
        let Some(file_stem) = processing_path.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
        let id = file_stem.to_owned();
        let parsed = read_limited_file(&processing_path, MAX_COMMAND_BYTES)
            .and_then(|body| decode_command(&body));
        match parsed {
            Ok(command) if command.id == id => {
                let claimed = ClaimedAdminRuntimeCommand {
                    command,
                    processing_path,
                };
                commands.push(classify_claim(&directories.journal, claimed)?);
            }
            Ok(_) => commands.push(PendingAdminRuntimeCommand::Invalid(
                RejectedAdminRuntimeCommand {
                    id,
                    error: "command id does not match its file name".to_owned(),
                    processing_path,
                },
            )),
            Err(error) => commands.push(PendingAdminRuntimeCommand::Invalid(
                RejectedAdminRuntimeCommand {
                    id,
                    error: error.to_string(),
                    processing_path,
                },
            )),
        }
    }
    Ok(commands)
}

pub fn complete_admin_runtime_command(
    runtime_directory: &Path,
    command: ClaimedAdminRuntimeCommand,
    response: &str,
) -> io::Result<()> {
    if nro_database::storage::enabled() {
        return native::complete(&command.command, response);
    }
    let directories = ensure_command_directories(runtime_directory)?;
    persist_completed_response(&directories.journal, &command.command, response)?;
    publish_response_and_cleanup(
        &directories,
        &command.command.id,
        &command.processing_path,
        response,
    )
}

pub fn start_admin_runtime_command(
    runtime_directory: &Path,
    command: &ClaimedAdminRuntimeCommand,
) -> io::Result<()> {
    if nro_database::storage::enabled() {
        return native::start(&command.command);
    }
    let directories = ensure_command_directories(runtime_directory)?;
    persist_started(&directories.journal, &command.command)
}

pub fn reject_admin_runtime_command(
    runtime_directory: &Path,
    command: RejectedAdminRuntimeCommand,
    response: &str,
) -> io::Result<()> {
    if nro_database::storage::enabled() {
        return native::reject(&command.id, response);
    }
    let directories = ensure_command_directories(runtime_directory)?;
    publish_response_and_cleanup(
        &directories,
        &command.id,
        &command.processing_path,
        response,
    )
}

fn publish_response_and_cleanup(
    directories: &CommandDirectories,
    id: &str,
    processing_path: &Path,
    response: &str,
) -> io::Result<()> {
    let response_path = directories.outbox.join(format!("{id}.response"));
    write_atomic_immutable(&response_path, response.as_bytes())?;
    remove_file_if_exists(&directories.journal.join(format!("{id}.started")))?;
    remove_file_if_exists(processing_path)?;
    remove_file_if_exists(&directories.inbox.join(format!("{id}.request")))
}

struct CommandDirectories {
    inbox: PathBuf,
    outbox: PathBuf,
    journal: PathBuf,
}

fn ensure_command_directories(runtime_directory: &Path) -> io::Result<CommandDirectories> {
    let base = runtime_directory.join(COMMAND_DIRECTORY);
    let inbox = base.join(INBOX_DIRECTORY);
    let outbox = base.join(OUTBOX_DIRECTORY);
    let journal = base.join(JOURNAL_DIRECTORY);
    fs::create_dir_all(&inbox)?;
    fs::create_dir_all(&outbox)?;
    fs::create_dir_all(&journal)?;
    Ok(CommandDirectories {
        inbox,
        outbox,
        journal,
    })
}

fn classify_claim(
    journal: &Path,
    command: ClaimedAdminRuntimeCommand,
) -> io::Result<PendingAdminRuntimeCommand> {
    if let Some(response) = completed_response(journal, &command.command)? {
        return Ok(PendingAdminRuntimeCommand::Replay { command, response });
    }
    let started_path = journal.join(format!("{}.started", command.command.id));
    if started_path.try_exists()? {
        verify_started(&started_path, &command.command)?;
        return Ok(PendingAdminRuntimeCommand::Interrupted(command));
    }
    Ok(PendingAdminRuntimeCommand::Valid(command))
}

fn persist_started(journal: &Path, command: &AdminRuntimeCommand) -> io::Result<()> {
    let body = format!(
        "version=1\nid={}\nsignature={:016x}\n",
        command.id,
        command_signature(command)
    );
    write_atomic_immutable(
        &journal.join(format!("{}.started", command.id)),
        body.as_bytes(),
    )
}

fn verify_started(path: &Path, command: &AdminRuntimeCommand) -> io::Result<()> {
    let body = read_limited_file(path, 4 * 1024)?;
    let values = decode_journal_header(&body)?;
    verify_journal_identity(&values, command)
}

fn persist_completed_response(
    journal: &Path,
    command: &AdminRuntimeCommand,
    response: &str,
) -> io::Result<()> {
    if u64::try_from(response.len()).unwrap_or(u64::MAX) > MAX_RESPONSE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin runtime response is too large",
        ));
    }
    let header = format!(
        "version=1\nid={}\nsignature={:016x}\nresponse_bytes={}\n\n",
        command.id,
        command_signature(command),
        response.len()
    );
    let mut body = Vec::with_capacity(header.len().saturating_add(response.len()));
    body.extend_from_slice(header.as_bytes());
    body.extend_from_slice(response.as_bytes());
    write_atomic_immutable(&journal.join(format!("{}.result", command.id)), &body)
}

fn completed_response(journal: &Path, command: &AdminRuntimeCommand) -> io::Result<Option<String>> {
    let path = journal.join(format!("{}.result", command.id));
    let body = match read_limited_file(&path, MAX_JOURNAL_BYTES) {
        Ok(body) => body,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let (header, response) = body.split_once("\n\n").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "admin command result journal is malformed",
        )
    })?;
    let values = decode_journal_header(header)?;
    verify_journal_identity(&values, command)?;
    let response_bytes = values
        .get("response_bytes")
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "admin command result length is missing",
            )
        })?
        .parse::<usize>()
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "admin command result length is invalid",
            )
        })?;
    if response.len() != response_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin command result length does not match its journal",
        ));
    }
    Ok(Some(response.to_owned()))
}

fn decode_journal_header(body: &str) -> io::Result<BTreeMap<String, String>> {
    let mut values = BTreeMap::new();
    for line in body.lines().filter(|line| !line.is_empty()) {
        let (key, value) = line.split_once('=').ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "admin command journal header is malformed",
            )
        })?;
        if values.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "admin command journal header contains a duplicate field",
            ));
        }
    }
    if values.get("version").map(String::as_str) != Some("1") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin command journal version is unsupported",
        ));
    }
    Ok(values)
}

fn verify_journal_identity(
    values: &BTreeMap<String, String>,
    command: &AdminRuntimeCommand,
) -> io::Result<()> {
    let signature = format!("{:016x}", command_signature(command));
    if values.get("id") != Some(&command.id) || values.get("signature") != Some(&signature) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin command id was reused with different content",
        ));
    }
    Ok(())
}

fn command_signature(command: &AdminRuntimeCommand) -> u64 {
    // A stable FNV-1a fingerprint prevents an idempotency key from being reused with a
    // different action or payload. The command channel is local and authenticated; this is
    // an integrity guard, not a cryptographic authentication primitive.
    encode_command(command)
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
}

fn ensure_same_command(path: &Path, expected: &AdminRuntimeCommand) -> io::Result<()> {
    let body = read_limited_file(path, MAX_COMMAND_BYTES)?;
    let actual = decode_command(&body)?;
    if actual != *expected {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "admin command id is already used by a different request",
        ));
    }
    Ok(())
}

fn write_atomic_immutable(path: &Path, body: &[u8]) -> io::Result<()> {
    if path.try_exists()? {
        return ensure_same_file(path, body);
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid journal path"))?;
    let temporary = path.with_file_name(format!(".{name}.tmp"));
    remove_file_if_exists(&temporary)?;
    write_new_file(&temporary, body)?;
    match fs::rename(&temporary, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = remove_file_if_exists(&temporary);
            if path.try_exists()? {
                ensure_same_file(path, body)
            } else {
                Err(error)
            }
        }
    }
}

fn ensure_same_file(path: &Path, expected: &[u8]) -> io::Result<()> {
    let actual = fs::read(path)?;
    if actual == expected {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "admin runtime journal entry already exists with different content",
        ))
    }
}

fn next_command_id() -> String {
    let nonce = NEXT_COMMAND_ID.fetch_add(1, Ordering::Relaxed);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{timestamp}-{}-{nonce}", std::process::id())
}

const PAYLOAD_FIELD_ESCAPE_PREFIX: &str = "field.";

fn encode_command(command: &AdminRuntimeCommand) -> String {
    let mut body = String::from("version=1\n");
    body.push_str("id=");
    body.push_str(&percent_encode(&command.id));
    body.push('\n');
    body.push_str("action=");
    body.push_str(&percent_encode(&command.action));
    body.push('\n');
    for (key, value) in &command.fields {
        if matches!(key.as_str(), "version" | "id" | "action")
            || key.starts_with(PAYLOAD_FIELD_ESCAPE_PREFIX)
        {
            body.push_str(PAYLOAD_FIELD_ESCAPE_PREFIX);
        }
        body.push_str(key);
        body.push('=');
        body.push_str(&percent_encode(value));
        body.push('\n');
    }
    body
}

fn decode_command(body: &str) -> io::Result<AdminRuntimeCommand> {
    let mut values = BTreeMap::new();
    for line in body.lines() {
        if line.is_empty() {
            continue;
        }
        let (key, raw_value) = line.split_once('=').ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "admin command line is malformed",
            )
        })?;
        validate_token("field name", key)?;
        if values
            .insert(key.to_owned(), percent_decode(raw_value)?)
            .is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "admin command contains a duplicate field",
            ));
        }
    }
    if values.remove("version").as_deref() != Some("1") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin command version is unsupported",
        ));
    }
    let id = values
        .remove("id")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "admin command id is missing"))?;
    let action = values.remove("action").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "admin command action is missing",
        )
    })?;
    validate_token("command id", &id)?;
    validate_token("action", &action)?;
    let mut fields = BTreeMap::new();
    for (key, value) in values {
        let decoded_key = key
            .strip_prefix(PAYLOAD_FIELD_ESCAPE_PREFIX)
            .unwrap_or(&key)
            .to_owned();
        if fields.insert(decoded_key, value).is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "admin command contains a duplicate field",
            ));
        }
    }
    Ok(AdminRuntimeCommand { id, action, fields })
}

fn validate_token(label: &str, value: &str) -> io::Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid admin command {label}"),
        ));
    }
    Ok(())
}

fn percent_encode(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(char::from(byte));
        } else {
            output.push('%');
            output.push(hex_digit(byte >> 4));
            output.push(hex_digit(byte & 0x0F));
        }
    }
    output
}

fn percent_decode(value: &str) -> io::Result<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes.get(index + 1).and_then(|byte| hex_value(*byte));
            let low = bytes.get(index + 2).and_then(|byte| hex_value(*byte));
            let (Some(high), Some(low)) = (high, low) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "admin command percent encoding is invalid",
                ));
            };
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "admin command value is not UTF-8",
        )
    })
}

const fn hex_digit(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        _ => (b'A' + value - 10) as char,
    }
}

const fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

fn write_new_file(path: &Path, body: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(body)?;
    file.sync_all()
}

fn read_limited_file(path: &Path, limit: u64) -> io::Result<String> {
    let file = File::open(path)?;
    if file.metadata()?.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin runtime message is too large",
        ));
    }
    let mut body = String::new();
    file.take(limit.saturating_add(1))
        .read_to_string(&mut body)?;
    if u64::try_from(body.len()).unwrap_or(u64::MAX) > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "admin runtime message is too large",
        ));
    }
    Ok(body)
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "nro-admin-runtime-{label}-{}-{}",
                std::process::id(),
                next_command_id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn test_command(id: &str, action: &str) -> AdminRuntimeCommand {
        AdminRuntimeCommand {
            id: id.to_owned(),
            action: action.to_owned(),
            fields: BTreeMap::from([("target".to_owned(), "tester".to_owned())]),
        }
    }

    fn write_processing(runtime: &Path, command: &AdminRuntimeCommand) -> PathBuf {
        let directories = ensure_command_directories(runtime).unwrap();
        let path = directories.inbox.join(format!("{}.processing", command.id));
        write_new_file(&path, encode_command(command).as_bytes()).unwrap();
        path
    }

    #[test]
    fn command_encoding_round_trips_unicode_and_newlines() {
        let command = AdminRuntimeCommand {
            id: "123-45-6".to_owned(),
            action: "player.adjust".to_owned(),
            fields: BTreeMap::from([
                ("target".to_owned(), "Cường Bro".to_owned()),
                ("message".to_owned(), "Dòng 1\nDòng 2".to_owned()),
            ]),
        };

        assert_eq!(decode_command(&encode_command(&command)).unwrap(), command);
    }

    #[test]
    fn malformed_percent_encoding_is_rejected() {
        assert!(percent_decode("hello%2").is_err());
        assert!(percent_decode("hello%XX").is_err());
    }

    #[test]
    fn stale_processing_file_is_recovered_after_restart() {
        let runtime = TestDirectory::new("recover-processing");
        let command = test_command("recover-1", "player.item");
        write_processing(&runtime.0, &command);

        let claimed = claim_admin_runtime_commands(&runtime.0).unwrap();

        assert_eq!(claimed.len(), 1);
        let PendingAdminRuntimeCommand::Valid(claimed) = &claimed[0] else {
            panic!("stale processing command was not recovered");
        };
        assert_eq!(claimed.command, command);
    }

    #[test]
    fn interrupted_non_idempotent_command_is_not_claimed_for_execution_again() {
        let runtime = TestDirectory::new("interrupted");
        let command = test_command("interrupted-1", "broadcast.reward");
        write_processing(&runtime.0, &command);
        let mut first_claim = claim_admin_runtime_commands(&runtime.0).unwrap();
        let PendingAdminRuntimeCommand::Valid(claimed) = first_claim.remove(0) else {
            panic!("new command was not executable");
        };
        start_admin_runtime_command(&runtime.0, &claimed).unwrap();
        drop(claimed);

        let mut recovered = claim_admin_runtime_commands(&runtime.0).unwrap();

        let PendingAdminRuntimeCommand::Interrupted(recovered) = recovered.remove(0) else {
            panic!("interrupted command would have been executed twice");
        };
        assert_eq!(recovered.command, command);
        complete_admin_runtime_command(&runtime.0, recovered, "interrupted-result").unwrap();
        assert!(claim_admin_runtime_commands(&runtime.0).unwrap().is_empty());
        assert_eq!(
            completed_response(
                &ensure_command_directories(&runtime.0).unwrap().journal,
                &command
            )
            .unwrap()
            .as_deref(),
            Some("interrupted-result")
        );
    }

    #[test]
    fn durable_result_is_replayed_without_reexecuting_command() {
        let runtime = TestDirectory::new("result-replay");
        let command = test_command("replay-1", "player.item");
        let processing_path = write_processing(&runtime.0, &command);
        let directories = ensure_command_directories(&runtime.0).unwrap();
        persist_started(&directories.journal, &command).unwrap();
        persist_completed_response(&directories.journal, &command, "saved-result").unwrap();
        assert!(
            processing_path.exists(),
            "simulated crash window must remain"
        );

        let mut recovered = claim_admin_runtime_commands(&runtime.0).unwrap();

        let PendingAdminRuntimeCommand::Replay {
            command: recovered,
            response,
        } = recovered.remove(0)
        else {
            panic!("durable result was not replayed");
        };
        assert_eq!(recovered.command, command);
        assert_eq!(response, "saved-result");
        complete_admin_runtime_command(&runtime.0, recovered, &response).unwrap();
        assert!(!processing_path.exists());
    }

    #[test]
    fn retry_with_same_request_id_returns_the_durable_result() {
        let runtime = TestDirectory::new("same-id-retry");
        let command = test_command("browser-retry-1", "player.item");
        let directories = ensure_command_directories(&runtime.0).unwrap();
        persist_completed_response(&directories.journal, &command, "first-result").unwrap();

        let response = submit_admin_runtime_command_with_id(
            &runtime.0,
            &command.action,
            &command.fields,
            Some(&command.id),
            Duration::ZERO,
        )
        .unwrap();

        assert_eq!(response, "first-result");
        assert!(fs::read_dir(directories.inbox).unwrap().next().is_none());
    }

    #[test]
    fn request_id_cannot_be_reused_for_different_payload() {
        let runtime = TestDirectory::new("id-conflict");
        let original = test_command("conflict-1", "player.item");
        let mut changed = original.clone();
        changed
            .fields
            .insert("quantity".to_owned(), "999".to_owned());
        let directories = ensure_command_directories(&runtime.0).unwrap();
        persist_completed_response(&directories.journal, &original, "done").unwrap();

        let error = submit_admin_runtime_command_with_id(
            &runtime.0,
            &changed.action,
            &changed.fields,
            Some(&changed.id),
            Duration::ZERO,
        )
        .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn payload_fields_named_id_version_or_action_roundtrip_without_header_collision() {
        let mut command = test_command("cmd-41", "drop.upsert");
        command.fields.insert("id".to_owned(), "41".to_owned());
        command
            .fields
            .insert("action".to_owned(), "override".to_owned());
        command.fields.insert("version".to_owned(), "2".to_owned());
        command
            .fields
            .insert("field.nested".to_owned(), "keep".to_owned());

        let encoded = encode_command(&command);
        let decoded = decode_command(&encoded).unwrap();

        assert_eq!(decoded, command);
    }
}
