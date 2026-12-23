use super::*;
use std::io::{BufRead, BufReader, BufWriter, Read};

const CHECKSUM_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const MAX_JOURNAL_LINE_BYTES: u64 = 16 * 1024 * 1024;

pub(super) struct JournalReplay {
    pub documents: Vec<StoredPlayerDocument>,
    pub committed_length: u64,
}

struct PendingJournalTx {
    tx_id: String,
    expected_count: usize,
    documents: Vec<StoredPlayerDocument>,
    accounts: HashSet<AccountId>,
    checksum: u64,
}

fn checksum_bytes(mut checksum: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        checksum = (checksum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }
    checksum
}

pub(super) fn read_journal(file_path: &Path) -> Result<JournalReplay, PersistenceError> {
    let file = File::open(file_path)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", file_path.display())))?;
    replay_journal(BufReader::new(file))
        .map_err(|error| invalid(format!("cannot recover {}: {error}", file_path.display())))
}

pub(super) fn replay_journal(mut reader: impl BufRead) -> Result<JournalReplay, PersistenceError> {
    let legacy_rebase_ms = unix_time_millis();
    let mut documents = HashMap::new();
    let mut pending: Option<PendingJournalTx> = None;
    let mut committed_length = 0;
    let mut offset = 0;
    let mut line_number = 0;
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        let size = (&mut reader)
            .take(MAX_JOURNAL_LINE_BYTES + 1)
            .read_until(b'\n', &mut buffer)
            .map_err(|error| unavailable(format!("journal read failed: {error}")))?;
        if size == 0 {
            break;
        }
        if size as u64 > MAX_JOURNAL_LINE_BYTES {
            return Err(invalid("journal record exceeds maximum line length"));
        }
        offset += size as u64;
        line_number += 1;
        if buffer.last() != Some(&b'\n') {
            break;
        }
        let line = std::str::from_utf8(&buffer)
            .map_err(|_| invalid(format!("journal line {line_number} is not UTF-8")))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if pending.is_none() {
                committed_length = offset;
            }
            continue;
        }
        let fields = parse_top_level_object_fields(trimmed)
            .map_err(|error| invalid(format!("journal line {line_number}: {error}")))?;
        let mut names = HashSet::new();
        if fields
            .iter()
            .any(|field| !names.insert(field.name.as_str()))
        {
            return Err(invalid(format!(
                "journal line {line_number} has duplicate fields"
            )));
        }
        if let Some(marker) = fields.iter().find(|field| field.name == "__tx") {
            let tx_id = extract_json_str(trimmed, "\"tx_id\":")
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    invalid(format!("journal line {line_number} has no transaction id"))
                })?;
            match marker.raw_value.as_str() {
                "\"begin\"" => {
                    if pending.is_some() {
                        return Err(invalid(format!(
                            "journal line {line_number} has a nested transaction"
                        )));
                    }
                    let expected_count = fields
                        .iter()
                        .find(|field| field.name == "count")
                        .and_then(|field| field.raw_value.parse::<usize>().ok())
                        .filter(|count| *count > 0)
                        .ok_or_else(|| invalid("journal transaction has invalid count"))?;
                    pending = Some(PendingJournalTx {
                        tx_id,
                        expected_count,
                        documents: Vec::new(),
                        accounts: HashSet::new(),
                        checksum: CHECKSUM_OFFSET,
                    });
                }
                "\"commit\"" => {
                    let transaction = pending
                        .take()
                        .ok_or_else(|| invalid("journal commit has no begin"))?;
                    if transaction.tx_id != tx_id
                        || transaction.documents.len() != transaction.expected_count
                    {
                        return Err(invalid("journal transaction id/count mismatch"));
                    }
                    if let Some(checksum) = fields.iter().find(|field| field.name == "checksum") {
                        if checksum.raw_value.parse::<u64>().ok() != Some(transaction.checksum) {
                            return Err(invalid("journal transaction checksum mismatch"));
                        }
                    }
                    for document in transaction.documents {
                        insert_latest(&mut documents, document);
                    }
                    committed_length = offset;
                }
                _ => return Err(invalid("unknown journal transaction marker")),
            }
            continue;
        }
        let legacy_protection = decode_legacy_account_protection(&fields)?;
        let mut snapshot = parse_player_line_with_fields(&fields, legacy_rebase_ms)
            .ok_or_else(|| invalid(format!("journal line {line_number} is not a valid player")))?;
        if let Some(enabled) = legacy_protection {
            snapshot.account_protection_enabled |= enabled;
        }
        snapshot.ensure_valid_capacities();
        snapshot
            .validate()
            .map_err(|error| invalid(format!("journal line {line_number}: {error}")))?;
        let document = StoredPlayerDocument {
            snapshot,
            extras: fields
                .into_iter()
                .filter(|field| !is_owned_player_field(&field.name))
                .collect(),
        };
        if let Some(transaction) = pending.as_mut() {
            if !transaction.accounts.insert(document.snapshot.account_id)
                || transaction.documents.len() >= transaction.expected_count
            {
                return Err(invalid(
                    "journal transaction has duplicate or excess players",
                ));
            }
            transaction.checksum = checksum_bytes(transaction.checksum, &buffer);
            transaction.documents.push(document);
        } else {
            insert_latest(&mut documents, document);
            committed_length = offset;
        }
    }
    Ok(JournalReplay {
        documents: documents.into_values().collect(),
        committed_length,
    })
}

fn insert_latest(
    documents: &mut HashMap<AccountId, StoredPlayerDocument>,
    document: StoredPlayerDocument,
) {
    let account_id = document.snapshot.account_id;
    if documents
        .get(&account_id)
        .is_none_or(|existing| document.snapshot.version > existing.snapshot.version)
    {
        documents.insert(account_id, document);
    }
}

pub(super) fn overlay_journal_documents(
    documents: &mut Vec<StoredPlayerDocument>,
    journal: Vec<StoredPlayerDocument>,
) {
    let mut indices: HashMap<_, _> = documents
        .iter()
        .enumerate()
        .map(|(index, document)| (document.snapshot.account_id, index))
        .collect();
    for document in journal {
        if let Some(&index) = indices.get(&document.snapshot.account_id) {
            if document.snapshot.version > documents[index].snapshot.version {
                documents[index] = document;
            }
        } else {
            indices.insert(document.snapshot.account_id, documents.len());
            documents.push(document);
        }
    }
}

pub(super) fn write_journal_transaction(
    file: &mut File,
    snapshots: &[&PlayerSnapshot],
    extras: &HashMap<AccountId, Vec<OpaquePlayerField>>,
) -> io::Result<()> {
    static TX_COUNTER: AtomicU64 = AtomicU64::new(1);
    let tx_id = format!(
        "{}_{}_{}",
        unix_time_millis(),
        std::process::id(),
        TX_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let mut writer = BufWriter::with_capacity(64 * 1024, file);
    let result = (|| {
        writeln!(
            writer,
            "{{\"__tx\":\"begin\",\"tx_id\":\"{tx_id}\",\"count\":{}}}",
            snapshots.len()
        )?;
        let mut checksum = CHECKSUM_OFFSET;
        for snapshot in snapshots {
            let line = encode_stored_player(snapshot, extras);
            if line.len() as u64 >= MAX_JOURNAL_LINE_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "player journal record exceeds recovery limit",
                ));
            }
            checksum = checksum_bytes(checksum, line.as_bytes());
            checksum = checksum_bytes(checksum, b"\n");
            writeln!(writer, "{line}")?;
        }
        writeln!(
            writer,
            "{{\"__tx\":\"commit\",\"tx_id\":\"{tx_id}\",\"checksum\":{checksum}}}"
        )?;
        writer.flush()
    })();
    let _ = writer.into_parts();
    result
}
