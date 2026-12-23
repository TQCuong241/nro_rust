mod post_fix_audit {
    use super::*;

    fn make_player(account: i64, name: &str) -> PlayerSnapshot {
        new_player_snapshot(&NewPlayer {
            account_id: AccountId(account),
            name: name.to_owned(),
            gender: Gender::Earth,
            head: 1,
        }, PlayerId(10_000 + account))
    }

    fn swap_and_attempt_duplicate(use_change_journal: bool) {
        let root = test_data_dir("post-fix-identity-swap");
        fs::create_dir_all(&root).unwrap();
        let first = make_player(1, "AuditAlpha");
        let second = make_player(2, "AuditBeta");
        let reserved = make_player(3, "Reserved");
        write_accounts_for_players(&root, &[first.clone(), second.clone(), reserved]);
        write_players(&root, &[first.clone(), second.clone()]);
        let config = MongoDbConfig { use_change_journal, ..MongoDbConfig::default() };
        let repository = MongoDbRepository::from_data_dir(&root, config.clone()).unwrap();
        let mut renamed_first = first;
        let mut renamed_second = second;
        std::mem::swap(&mut renamed_first.name, &mut renamed_second.name);
        write_players(&root, &[renamed_first.clone(), renamed_second.clone()]);
        std::fs::OpenOptions::new().append(true).open(root.join(PLAYERS_FILE)).unwrap().write_all(b"\n").unwrap();
        assert_eq!(repository.load_by_account(AccountId(1)).unwrap().unwrap().name, "AuditBeta");
        assert_eq!(repository.load_by_account(AccountId(2)).unwrap().unwrap().name, "AuditAlpha");
        let indexed_owner = repository.player_name_index.read().unwrap().get("auditbeta").copied();
        let created = repository.create(&NewPlayer {
            account_id: AccountId(3),
            name: "AuditBeta".to_owned(),
            gender: Gender::Earth,
            head: 1,
        });
        let duplicates = repository.players.read().unwrap().values().filter(|player| player.name == "AuditBeta").count();
        drop(repository);
        let reopened = MongoDbRepository::from_data_dir(&root, config.clone());
        eprintln!("swap journal={use_change_journal}: indexed_owner_before_create={indexed_owner:?}, create={created:?}, duplicated_name_count={duplicates}, reopen_error={:?}, fixture={}", reopened.as_ref().err(), root.display());
        if use_change_journal {
            let compacted = reopened.as_ref().unwrap().compact_players();
            let after_compaction = MongoDbRepository::from_data_dir(&root, config);
            eprintln!("journal compaction={compacted:?}, post_compaction_reopen_error={:?}", after_compaction.as_ref().err());
        }
        assert!(matches!(created, Err(PersistenceError::DuplicateName)), "valid external name swap allowed a duplicate character name to be persisted");
        assert!(reopened.is_ok(), "repository failed to reopen after create");
    }

    #[test]
    fn post_fix_audit_name_swap_preserves_uniqueness_legacy() {
        swap_and_attempt_duplicate(false);
    }

    #[test]
    fn post_fix_audit_name_swap_preserves_uniqueness_journal() {
        swap_and_attempt_duplicate(true);
    }

    #[test]
    fn post_fix_audit_single_rename_control() {
        let root = test_data_dir("post-fix-single-rename");
        fs::create_dir_all(&root).unwrap();
        let mut first = make_player(1, "AuditAlpha");
        write_accounts_for_players(&root, &[first.clone(), make_player(2, "AuditBeta")]);
        write_players(&root, &[first.clone()]);
        let repository = MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).unwrap();
        first.name = "AuditRenamed".to_owned();
        write_players(&root, &[first]);
        assert!(repository.load_by_name("AuditAlpha").unwrap().is_none());
        repository.create(&NewPlayer {
            account_id: AccountId(2),
            name: "AuditAlpha".to_owned(),
            gender: Gender::Earth,
            head: 1,
        }).unwrap();
        assert!(MongoDbRepository::from_data_dir(&root, MongoDbConfig::default()).is_ok());
    }
}
