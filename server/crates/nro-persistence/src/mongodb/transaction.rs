use super::helpers::{invalid, unavailable};
use crate::PersistenceError;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(crate) const PLAYERS_FILE: &str = "players.json";
pub(crate) const CONSIGNMENT_FILE: &str = "consignment.json";
pub(crate) const CLANS_FILE: &str = "clans.json";
pub(crate) const ACCOUNTS_FILE: &str = "accounts.json";
pub(crate) const TRANSACTION_MARKER: &str = ".nro-persistence.transaction";
pub(crate) const ACCOUNT_TRANSACTION_TEMPORARY: &str = ".nro-account-registration.tmp";
pub(crate) const ACCOUNT_TRANSACTION_BACKUP: &str = ".nro-account-registration.bak";
pub(crate) const ACCOUNT_TRANSACTION_MARKER: &str = ".nro-account-registration.tx";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FileFingerprint {
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PersistenceTransaction {
    Players,
    Consignment,
    Clans,
    PlayersAndConsignment,
    PlayersAndClans,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TransactionPhase {
    Prepared,
    Committed,
}

#[derive(Debug)]
pub(crate) struct TransactionMarker {
    transaction: PersistenceTransaction,
    phase: TransactionPhase,
    existing_files: Vec<String>,
}

impl PersistenceTransaction {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Players => "players",
            Self::Consignment => "consignment",
            Self::Clans => "clans",
            Self::PlayersAndConsignment => "players+consignment",
            Self::PlayersAndClans => "players+clans",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "players" => Some(Self::Players),
            "consignment" => Some(Self::Consignment),
            "clans" => Some(Self::Clans),
            "players+consignment" => Some(Self::PlayersAndConsignment),
            "players+clans" => Some(Self::PlayersAndClans),
            _ => None,
        }
    }

    pub(crate) const fn file_names(self) -> &'static [&'static str] {
        match self {
            Self::Players => &[PLAYERS_FILE],
            Self::Consignment => &[CONSIGNMENT_FILE],
            Self::Clans => &[CLANS_FILE],
            Self::PlayersAndConsignment => &[PLAYERS_FILE, CONSIGNMENT_FILE],
            Self::PlayersAndClans => &[PLAYERS_FILE, CLANS_FILE],
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StagedFile {
    destination: PathBuf,
    temporary: PathBuf,
    backup: PathBuf,
}

impl StagedFile {
    pub(crate) fn new(data_dir: &Path, file_name: &str) -> Self {
        Self {
            destination: data_dir.join(file_name),
            temporary: data_dir.join(format!("{file_name}.tmp")),
            backup: data_dir.join(format!("{file_name}.bak")),
        }
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn write_staged_file(
    staged: &StagedFile,
    write_contents: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), PersistenceError> {
    remove_if_exists(&staged.temporary)?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&staged.temporary)
        .map_err(|error| {
            unavailable(format!(
                "cannot create {}: {error}",
                staged.temporary.display()
            ))
        })?;
    if let Err(error) = write_contents(&mut file).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&staged.temporary);
        return Err(unavailable(format!(
            "cannot write {}: {error}",
            staged.temporary.display()
        )));
    }
    Ok(())
}

pub(crate) fn commit_staged_files(
    data_dir: &Path,
    transaction: PersistenceTransaction,
    staged_files: &[StagedFile],
) -> Result<(), PersistenceError> {
    let marker = data_dir.join(TRANSACTION_MARKER);
    let mut existing_files = Vec::new();
    for staged in staged_files {
        let file_name = staged
            .destination
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                invalid(format!(
                    "{} does not have a valid UTF-8 file name",
                    staged.destination.display()
                ))
            })?;
        if staged.destination.is_file() {
            existing_files.push(file_name.to_owned());
        }
    }
    let transaction_marker = TransactionMarker {
        transaction,
        phase: TransactionPhase::Prepared,
        existing_files,
    };
    write_transaction_marker(&marker, &transaction_marker)?;

    let result: Result<(), PersistenceError> = (|| {
        for staged in staged_files {
            remove_if_exists(&staged.backup)?;
            if staged.destination.is_file() {
                fs::rename(&staged.destination, &staged.backup).map_err(|error| {
                    unavailable(format!(
                        "cannot back up {} to {}: {error}",
                        staged.destination.display(),
                        staged.backup.display()
                    ))
                })?;
            }
        }
        for staged in staged_files {
            fs::rename(&staged.temporary, &staged.destination).map_err(|error| {
                unavailable(format!(
                    "cannot move {} to {}: {error}",
                    staged.temporary.display(),
                    staged.destination.display()
                ))
            })?;
        }
        Ok(())
    })();

    if let Err(error) = result {
        if let Err(rollback_error) =
            rollback_staged_files(staged_files, &transaction_marker.existing_files)
        {
            return Err(unavailable(format!(
                "{error}; rollback also failed: {rollback_error}"
            )));
        }
        remove_if_exists(&marker)?;
        return Err(error);
    }

    sync_directory(data_dir)?;
    mark_transaction_committed(&marker)?;
    let _ = cleanup_committed_transaction(data_dir, staged_files, &marker);
    Ok(())
}

pub(crate) fn write_transaction_marker(
    marker: &Path,
    transaction: &TransactionMarker,
) -> Result<(), PersistenceError> {
    let existing_files = transaction.existing_files.join(",");
    let contents = format!(
        "0\ntransaction={}\nexisting={existing_files}\n",
        transaction.transaction.name()
    );
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot create {}: {error}", marker.display())))?;
    file.write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot write {}: {error}", marker.display())))
}

pub(crate) fn mark_transaction_committed(marker: &Path) -> Result<(), PersistenceError> {
    let mut file = OpenOptions::new()
        .write(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", marker.display())))?;
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.write_all(b"1"))
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot commit {}: {error}", marker.display())))
}

pub(crate) fn rollback_staged_files(
    staged_files: &[StagedFile],
    existing_files: &[String],
) -> Result<(), PersistenceError> {
    for staged in staged_files {
        if staged.backup.is_file() {
            remove_if_exists(&staged.destination)?;
            fs::rename(&staged.backup, &staged.destination).map_err(|error| {
                unavailable(format!(
                    "cannot restore {} from {}: {error}",
                    staged.destination.display(),
                    staged.backup.display()
                ))
            })?;
        } else if !staged_file_existed(staged, existing_files) {
            remove_if_exists(&staged.destination)?;
        }
        remove_if_exists(&staged.temporary)?;
    }
    Ok(())
}

pub(crate) fn recover_incomplete_transaction(data_dir: &Path) -> Result<(), PersistenceError> {
    let marker = data_dir.join(TRANSACTION_MARKER);
    if !marker.is_file() {
        return Ok(());
    }
    let marker_contents = fs::read_to_string(&marker)
        .map_err(|error| unavailable(format!("cannot read {}: {error}", marker.display())))?;
    let transaction_marker = parse_transaction_marker(&marker, &marker_contents)?;
    let staged_files = transaction_marker
        .transaction
        .file_names()
        .iter()
        .map(|file_name| StagedFile::new(data_dir, file_name))
        .collect::<Vec<_>>();
    match transaction_marker.phase {
        TransactionPhase::Prepared => {
            rollback_staged_files(&staged_files, &transaction_marker.existing_files)?;
            remove_if_exists(&marker)?;
            sync_directory(data_dir)
        }
        TransactionPhase::Committed => {
            cleanup_committed_transaction(data_dir, &staged_files, &marker)
        }
    }
}

pub(crate) fn parse_transaction_marker(
    marker_path: &Path,
    contents: &str,
) -> Result<TransactionMarker, PersistenceError> {
    let mut transaction = None;
    let mut phase = None;
    let mut existing_files = Vec::new();
    for (index, line) in contents.lines().enumerate() {
        if index == 0 {
            phase = match line {
                "0" => Some(TransactionPhase::Prepared),
                "1" => Some(TransactionPhase::Committed),
                _ => None,
            };
            continue;
        }
        if let Some(value) = line.strip_prefix("transaction=") {
            transaction = PersistenceTransaction::parse(value);
        } else if let Some(value) = line.strip_prefix("existing=") {
            existing_files.extend(
                value
                    .split(',')
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    let transaction = transaction.ok_or_else(|| {
        invalid(format!(
            "{} contains an invalid transaction marker",
            marker_path.display()
        ))
    })?;
    let phase = phase.ok_or_else(|| {
        invalid(format!(
            "{} contains an invalid transaction phase",
            marker_path.display()
        ))
    })?;
    for file_name in &existing_files {
        if !transaction.file_names().contains(&file_name.as_str()) {
            return Err(invalid(format!(
                "{} references an unexpected file: {file_name}",
                marker_path.display()
            )));
        }
    }
    Ok(TransactionMarker {
        transaction,
        phase,
        existing_files,
    })
}

pub(crate) fn cleanup_committed_transaction(
    data_dir: &Path,
    staged_files: &[StagedFile],
    marker: &Path,
) -> Result<(), PersistenceError> {
    for staged in staged_files {
        remove_if_exists(&staged.backup)?;
        remove_if_exists(&staged.temporary)?;
    }
    remove_if_exists(marker)?;
    sync_directory(data_dir)
}

pub(crate) fn staged_file_existed(staged: &StagedFile, existing_files: &[String]) -> bool {
    staged
        .destination
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| existing_files.iter().any(|existing| existing == name))
}

pub(crate) fn remove_if_exists(path: &Path) -> Result<(), PersistenceError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(unavailable(format!(
            "cannot remove {}: {error}",
            path.display()
        ))),
    }
}

#[cfg(windows)]
pub(crate) fn sync_directory(data_dir: &Path) -> Result<(), PersistenceError> {
    fs::metadata(data_dir)
        .map(|_| ())
        .map_err(|error| unavailable(format!("cannot inspect {}: {error}", data_dir.display())))
}

#[cfg(not(windows))]
pub(crate) fn sync_directory(data_dir: &Path) -> Result<(), PersistenceError> {
    File::open(data_dir)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| unavailable(format!("cannot sync {}: {error}", data_dir.display())))
}

pub(crate) fn resolve_mongodb_data_dir(data_dir: &Path) -> Result<PathBuf, PersistenceError> {
    let nested = data_dir.join("mongodb");
    for candidate in [nested.as_path(), data_dir] {
        if candidate.join("accounts.json").is_file()
            && (candidate.join(PLAYERS_FILE).is_file()
                || candidate.join(format!("{PLAYERS_FILE}.bak")).is_file())
        {
            return Ok(candidate.to_path_buf());
        }
    }
    Err(unavailable(format!(
        "NoSQL files were not found; expected accounts.json and players.json in {} or {}",
        nested.display(),
        data_dir.display()
    )))
}

pub(crate) fn acquire_exclusive_file_lock(path: &Path) -> Result<File, PersistenceError> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", path.display())))?;
    file.lock()
        .map_err(|error| unavailable(format!("cannot lock {}: {error}", path.display())))?;
    Ok(file)
}

pub(crate) fn replace_accounts_file(data_dir: &Path, documents: &[String]) -> Result<(), PersistenceError> {
    let destination = data_dir.join(ACCOUNTS_FILE);
    let temporary = data_dir.join(ACCOUNT_TRANSACTION_TEMPORARY);
    let backup = data_dir.join(ACCOUNT_TRANSACTION_BACKUP);
    let marker = data_dir.join(ACCOUNT_TRANSACTION_MARKER);
    remove_if_exists(&temporary)?;
    remove_if_exists(&backup)?;

    let mut temporary_file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|error| unavailable(format!("cannot create {}: {error}", temporary.display())))?;
    let write_result = (|| -> io::Result<()> {
        for document in documents {
            writeln!(temporary_file, "{document}")?;
        }
        temporary_file.sync_all()
    })();
    if let Err(error) = write_result {
        drop(temporary_file);
        let _ = fs::remove_file(&temporary);
        return Err(unavailable(format!(
            "cannot write {}: {error}",
            temporary.display()
        )));
    }
    drop(temporary_file);

    write_account_transaction_marker(&marker)?;
    if let Err(error) = fs::rename(&destination, &backup) {
        let _ = fs::remove_file(&temporary);
        let _ = fs::remove_file(&marker);
        return Err(unavailable(format!(
            "cannot back up {} to {}: {error}",
            destination.display(),
            backup.display()
        )));
    }
    if let Err(error) = fs::rename(&temporary, &destination) {
        let rollback = fs::rename(&backup, &destination);
        let _ = fs::remove_file(&marker);
        return match rollback {
            Ok(()) => Err(unavailable(format!(
                "cannot replace {}: {error}",
                destination.display()
            ))),
            Err(rollback_error) => Err(unavailable(format!(
                "cannot replace {}: {error}; rollback failed: {rollback_error}",
                destination.display()
            ))),
        };
    }
    sync_directory(data_dir)?;
    mark_account_transaction_committed(&marker)?;
    let _ = remove_if_exists(&backup);
    let _ = remove_if_exists(&temporary);
    let _ = remove_if_exists(&marker);
    let _ = sync_directory(data_dir);
    Ok(())
}

pub(crate) fn write_account_transaction_marker(marker: &Path) -> Result<(), PersistenceError> {
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot create {}: {error}", marker.display())))?;
    file.write_all(b"0\n")
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot write {}: {error}", marker.display())))
}

pub(crate) fn mark_account_transaction_committed(marker: &Path) -> Result<(), PersistenceError> {
    let mut file = OpenOptions::new()
        .write(true)
        .open(marker)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", marker.display())))?;
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.write_all(b"1"))
        .and_then(|()| file.sync_all())
        .map_err(|error| unavailable(format!("cannot commit {}: {error}", marker.display())))
}

pub(crate) fn recover_account_transaction(data_dir: &Path) -> Result<(), PersistenceError> {
    let destination = data_dir.join(ACCOUNTS_FILE);
    let temporary = data_dir.join(ACCOUNT_TRANSACTION_TEMPORARY);
    let backup = data_dir.join(ACCOUNT_TRANSACTION_BACKUP);
    let marker = data_dir.join(ACCOUNT_TRANSACTION_MARKER);
    if !marker.is_file() {
        if !destination.is_file() && backup.is_file() {
            fs::rename(&backup, &destination).map_err(|error| {
                unavailable(format!(
                    "cannot restore {} from {}: {error}",
                    destination.display(),
                    backup.display()
                ))
            })?;
        } else if destination.is_file() {
            remove_if_exists(&backup)?;
        }
        remove_if_exists(&temporary)?;
        return Ok(());
    }

    let phase = fs::read_to_string(&marker)
        .map_err(|error| unavailable(format!("cannot read {}: {error}", marker.display())))?;
    match phase.lines().next() {
        Some("0") => {
            if backup.is_file() {
                remove_if_exists(&destination)?;
                fs::rename(&backup, &destination).map_err(|error| {
                    unavailable(format!(
                        "cannot restore {} from {}: {error}",
                        destination.display(),
                        backup.display()
                    ))
                })?;
            }
        }
        Some("1") if destination.is_file() => {}
        Some("1") => {
            return Err(invalid(format!(
                "committed account transaction is missing {}",
                destination.display()
            )));
        }
        _ => {
            return Err(invalid(format!(
                "{} contains an invalid account transaction phase",
                marker.display()
            )));
        }
    }
    remove_if_exists(&temporary)?;
    remove_if_exists(&backup)?;
    remove_if_exists(&marker)?;
    sync_directory(data_dir)
}
