use super::*;

struct JournalFixture(PathBuf);

impl JournalFixture {
    fn new() -> Self {
        static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "nro-journal-regression-{}-{}-{}",
            std::process::id(),
            unix_time_millis(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::write(
            root.join("accounts.json"),
            r#"{"_id":1,"username":"fixture1","password":"fixture-only","ban":0}"#,
        )
        .unwrap();
        fs::write(root.join(PLAYERS_FILE), player_line(50_000, 0)).unwrap();
        Self(root)
    }

    fn open(&self) -> Result<MongoDbRepository, PersistenceError> {
        MongoDbRepository::from_data_dir(
            &self.0,
            MongoDbConfig {
                use_change_journal: true,
                ..MongoDbConfig::default()
            },
        )
    }

    fn journal(&self, content: impl AsRef<[u8]>) {
        fs::write(self.0.join("players.journal"), content).unwrap();
    }
}

impl Drop for JournalFixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn player_line(gold: i64, version: u64) -> String {
    format!(
        r#"{{"_id":10,"account_id":1,"name":"FixtureHero","gender":0,"head":0,"power":100,"gold":{gold},"version":{version}}}"#
    )
}

fn player(repository: &MongoDbRepository) -> PlayerSnapshot {
    repository.load_by_account(AccountId(1)).unwrap().unwrap()
}

#[test]
fn journal_unfinished_transaction_does_not_swallow_next_single_save() {
    let fixture = JournalFixture::new();
    fixture.journal(format!(
        "{{\"__tx\":\"begin\",\"tx_id\":\"unfinished\",\"count\":2}}\n{}\n",
        player_line(1, 1)
    ));
    let repository = fixture.open().unwrap();
    let mut snapshot = player(&repository);
    assert_eq!(snapshot.gold, 50_000);
    snapshot.gold = 45_000;
    let committed_version = repository.save(&snapshot, snapshot.version).unwrap();
    let restored = player(&fixture.open().unwrap());
    assert_eq!(restored.gold, 45_000);
    assert_eq!(restored.version, committed_version);
}

#[test]
fn journal_corrupted_complete_line_fails_closed() {
    let fixture = JournalFixture::new();
    fixture.journal(format!(
        "{}\n{{broken}}\n{}\n",
        player_line(40_000, 1),
        player_line(30_000, 2)
    ));
    assert!(matches!(
        fixture.open(),
        Err(PersistenceError::InvalidData(_))
    ));
}

#[test]
fn journal_partial_utf8_tail_preserves_committed_prefix() {
    let fixture = JournalFixture::new();
    let mut contents = format!("{}\n", player_line(40_000, 1)).into_bytes();
    contents.extend_from_slice(b"{\"name\":\"\xe1\xbb");
    fixture.journal(contents);
    let repository = fixture.open().unwrap();
    assert_eq!(player(&repository).gold, 40_000);
    let mut snapshot = player(&repository);
    snapshot.gold = 35_000;
    repository.save(&snapshot, snapshot.version).unwrap();
    assert_eq!(player(&fixture.open().unwrap()).gold, 35_000);
}

#[test]
fn journal_invalid_commit_metadata_is_not_accepted() {
    for marker in [
        r#"{"__tx":"commit"}"#,
        r#"{"__tx":"commit","tx_id":"wrong"}"#,
    ] {
        let fixture = JournalFixture::new();
        fixture.journal(format!(
            "{{\"__tx\":\"begin\",\"tx_id\":\"correct\",\"count\":1}}\n{}\n{marker}\n",
            player_line(1, 1)
        ));
        assert!(matches!(
            fixture.open(),
            Err(PersistenceError::InvalidData(_))
        ));
    }
}

#[test]
fn journal_older_than_snapshot_cannot_rollback_snapshot() {
    let fixture = JournalFixture::new();
    fs::write(fixture.0.join(PLAYERS_FILE), player_line(30_000, 2)).unwrap();
    fixture.journal(format!("{}\n", player_line(40_000, 1)));
    let restored = player(&fixture.open().unwrap());
    assert_eq!(restored.gold, 30_000);
    assert_eq!(restored.version, 2);
}

#[test]
fn journal_compaction_refreshes_committed_disk_state() {
    let fixture = JournalFixture::new();
    let stale_repository = fixture.open().unwrap();
    let writer = fixture.open().unwrap();
    let mut snapshot = player(&writer);
    snapshot.gold = 30_000;
    let version = writer.save(&snapshot, snapshot.version).unwrap();
    stale_repository.compact_players().unwrap();
    let restored = player(&fixture.open().unwrap());
    assert_eq!(restored.gold, 30_000);
    assert_eq!(restored.version, version);
}

#[test]
fn journal_compaction_does_not_publish_an_uncommitted_snapshot() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let mut snapshot = player(&repository);
    snapshot.gold = 40_000;
    repository.save(&snapshot, snapshot.version).unwrap();
    fs::rename(
        fixture.0.join(PLAYERS_FILE),
        fixture.0.join("players.json.bak"),
    )
    .unwrap();
    fs::write(fixture.0.join(PLAYERS_FILE), player_line(1, 99)).unwrap();
    fs::write(
        fixture.0.join(TRANSACTION_MARKER),
        "0\ntransaction=players\nexisting=players.json\n",
    )
    .unwrap();
    repository.compact_players().unwrap();
    let restored = player(&fixture.open().unwrap());
    assert_eq!(restored.gold, 40_000);
    assert_eq!(restored.version, 1);
}

#[test]
fn journal_atomic_batch_rejects_duplicate_accounts() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let mut snapshot = player(&repository);
    snapshot.gold = 1;
    assert!(matches!(
        repository.save_batch_atomic(&[(&snapshot, 0), (&snapshot, 0)]),
        Err(PersistenceError::InvalidData(_))
    ));
    assert_eq!(player(&repository).gold, 50_000);
    assert_eq!(player(&fixture.open().unwrap()).gold, 50_000);
}

#[test]
fn journal_all_transaction_prefixes_replay_all_or_none() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let mut first = player(&repository);
    first.version = 1;
    first.gold = 30_000;
    let mut second = first.clone();
    second.id = PlayerId(11);
    second.account_id = AccountId(2);
    second.name = "FixturePeer".to_owned();
    second.gold = 70_000;
    let path = fixture.0.join("cut-journal");
    let mut file = File::create(&path).unwrap();
    journal::write_journal_transaction(&mut file, &[&first, &second], &HashMap::new()).unwrap();
    drop(file);
    let bytes = fs::read(&path).unwrap();
    for length in 0..bytes.len() {
        let replay = journal::replay_journal(io::Cursor::new(&bytes[..length])).unwrap();
        assert!(
            replay.documents.is_empty(),
            "partial transaction became visible at byte {length}"
        );
        assert_eq!(replay.committed_length, 0);
    }
    let replay = journal::replay_journal(io::Cursor::new(&bytes)).unwrap();
    assert_eq!(replay.documents.len(), 2);
    assert_eq!(
        replay
            .documents
            .iter()
            .map(|document| document.snapshot.gold)
            .sum::<i64>(),
        100_000
    );
    assert_eq!(replay.committed_length, bytes.len() as u64);
}

#[test]
fn journal_checksum_rejects_valid_json_with_changed_data() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let mut snapshot = player(&repository);
    snapshot.gold = 12_345;
    repository.save(&snapshot, snapshot.version).unwrap();
    let path = fixture.0.join("players.journal");
    let original = fs::read_to_string(&path).unwrap();
    let corrupted = original.replacen("12345", "92345", 1);
    assert_ne!(corrupted, original);
    fixture.journal(corrupted);
    assert!(matches!(
        fixture.open(),
        Err(PersistenceError::InvalidData(_))
    ));
    assert!(matches!(
        repository.load_by_account(AccountId(1)),
        Err(PersistenceError::InvalidData(_))
    ));
}

#[test]
fn journal_failed_append_truncates_the_written_prefix_before_retry() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let mut snapshot = player(&repository);
    snapshot.gold = 40_000;
    snapshot.version = repository.save(&snapshot, snapshot.version).unwrap();
    let path = fixture.0.join("players.journal");
    let before = fs::read(&path).unwrap();
    for partial in [
        b"{".as_slice(),
        b"{\"__tx\":\"begin\"}",
        b"{\"__tx\":\"commit\"}\n",
    ] {
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        let result =
            repository.commit_journal_append(&mut file, &path, before.len() as u64, |file| {
                file.write_all(partial)?;
                Err(io::Error::other("injected write/sync failure"))
            });
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!repository.journal_write_failed.load(Ordering::Acquire));
        assert_eq!(player(&fixture.open().unwrap()).gold, 40_000);
    }
    snapshot.gold = 35_000;
    repository.save(&snapshot, snapshot.version).unwrap();
    assert_eq!(player(&fixture.open().unwrap()).gold, 35_000);
}

#[test]
fn journal_failed_rollback_disables_further_reads_and_writes() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let snapshot = player(&repository);
    let path = fixture.0.join("players.journal");
    let mut file = File::create(&path).unwrap();
    let result = repository.commit_journal_append(
        &mut file,
        &fixture.0.join("missing-parent/journal"),
        0,
        |file| {
            file.write_all(b"broken")?;
            Err(io::Error::other("injected failure"))
        },
    );
    assert!(result.is_err());
    assert!(repository.load_by_account(AccountId(1)).is_err());
    assert!(repository.save(&snapshot, snapshot.version).is_err());
    assert!(repository.compact_players().is_err());
}

#[test]
fn journal_refuses_records_larger_than_its_recovery_limit() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let snapshot = player(&repository);
    let oversized = "x".repeat(16 * 1024 * 1024);
    let extras = HashMap::from([(
        snapshot.account_id,
        vec![OpaquePlayerField {
            name: "external_field".to_owned(),
            raw_value: format!("\"{oversized}\""),
        }],
    )]);
    let mut file = File::create(fixture.0.join("oversized-journal")).unwrap();
    assert_eq!(
        journal::write_journal_transaction(&mut file, &[&snapshot], &extras)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
    assert!(journal::replay_journal(io::Cursor::new(format!("{oversized}x"))).is_err());
}

#[test]
fn journal_batch_keeps_latest_of_repeated_account_updates() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let mut first = player(&repository);
    first.gold = 40_000;
    let mut second = first.clone();
    second.gold = 30_000;
    let results = repository.save_batch(&[(&first, 0), (&second, 1)]);
    assert_eq!(results[0].as_ref().unwrap(), &1);
    assert_eq!(results[1].as_ref().unwrap(), &2);
    let restored = player(&fixture.open().unwrap());
    assert_eq!(restored.gold, 30_000);
    assert_eq!(restored.version, 2);
}

#[test]
fn journal_failed_batch_restores_original_state_for_repeated_accounts() {
    let fixture = JournalFixture::new();
    let repository = fixture.open().unwrap();
    let mut first = player(&repository);
    first.gold = 40_000;
    let mut second = first.clone();
    second.gold = 30_000;
    fs::create_dir(fixture.0.join("players.journal")).unwrap();
    let results = repository.save_batch(&[(&first, 0), (&second, 1)]);
    assert!(results.iter().all(Result::is_err));
    assert_eq!(player(&repository).gold, 50_000);
    assert_eq!(player(&repository).version, 0);
    assert_eq!(player(&fixture.open().unwrap()).gold, 50_000);
}

#[test]
fn journal_overlay_benchmark_matches_legacy_results() {
    use std::time::Instant;
    let fixture = JournalFixture::new();
    let template = player(&fixture.open().unwrap());
    let build = |count: usize, version: u64| {
        (0..count)
            .map(|index| {
                let mut snapshot = template.clone();
                snapshot.account_id = AccountId(index as i64 + 1);
                snapshot.id = PlayerId(index as i64 + 10);
                snapshot.version = version;
                snapshot.gold = index as i64 + version as i64;
                StoredPlayerDocument {
                    snapshot,
                    extras: Vec::new(),
                }
            })
            .collect::<Vec<_>>()
    };
    for count in [1_000, 5_000] {
        let mut legacy_times = Vec::new();
        let mut indexed_times = Vec::new();
        for round in 0..5 {
            let mut legacy = build(count, 0);
            let legacy_updates = build(count, 1);
            let mut indexed = build(count, 0);
            let indexed_updates = build(count, 1);
            let legacy_run = || {
                let started = Instant::now();
                for document in legacy_updates {
                    legacy.retain(|existing| {
                        existing.snapshot.account_id != document.snapshot.account_id
                    });
                    legacy.push(document);
                }
                started.elapsed().as_micros()
            };
            let indexed_run = || {
                let started = Instant::now();
                journal::overlay_journal_documents(&mut indexed, indexed_updates);
                started.elapsed().as_micros()
            };
            if round % 2 == 0 {
                legacy_times.push(legacy_run());
                indexed_times.push(indexed_run());
            } else {
                indexed_times.push(indexed_run());
                legacy_times.push(legacy_run());
            }
            assert_eq!(legacy.len(), indexed.len());
            for (old, new) in legacy.iter().zip(&indexed) {
                assert_eq!(old.snapshot, new.snapshot);
            }
            std::hint::black_box((&legacy, &indexed, round));
        }
        legacy_times.sort_unstable();
        indexed_times.sort_unstable();
        eprintln!(
            "JOURNAL_OVERLAY_BENCH players={count} rounds=5 legacy_median_us={} indexed_median_us={}",
            legacy_times[2], indexed_times[2]
        );
    }
}
