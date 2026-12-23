use nro_database::{MongoConfig, MongoDatabase, bson::doc};
use nro_domain::Gender;
use nro_persistence::{
    AccountRegistrationOutcome, AccountRepository, MongoDbConfig, MongoDbRepository, NewPlayer,
    PersistenceError, PlayerRepository,
};
use std::sync::Arc;

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn native_hot_paths_are_indexed_scoped_and_atomic() {
    let uri = std::env::var("NRO_TEST_MONGODB_URI").expect("test MongoDB URI");
    let name = format!("nro_test_scoped_{}", std::process::id());
    let database = MongoDatabase::connect(&MongoConfig {
        uri: uri.clone(),
        database: name.clone(),
        ..MongoConfig::default()
    })
    .unwrap();
    assert!(database.collection_names().unwrap().is_empty());
    database.ensure_collection("accounts").unwrap();
    database.ensure_collection("players").unwrap();
    let repository = Arc::new(
        MongoDbRepository::connect(MongoDbConfig {
            connection_uri: uri,
            database_name: name,
            use_change_journal: false,
        })
        .unwrap(),
    );
    let mut players = Vec::new();
    for index in 0..2 {
        let username = format!("scoped_user_{index}");
        let AccountRegistrationOutcome::Created(account) = repository
            .register_account(&username, "isolated_test_only")
            .unwrap()
        else {
            panic!("new account");
        };
        repository
            .create(&NewPlayer {
                account_id: account.id,
                name: format!("Scope{index}"),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        players.push(repository.load_by_account(account.id).unwrap().unwrap());
    }
    let first = &players[0];
    let original = database
        .collection("players")
        .find_one(doc! {"_id": first.id.0})
        .run()
        .unwrap()
        .unwrap();
    let mut unrelated = Vec::new();
    for index in 0..1_000_i64 {
        let mut document = original.clone();
        document.insert("_id", 1_000_000 + index);
        document.insert("account_id", 1_000_000 + index);
        document.insert("name", format!("Unrelated{index}"));
        document.insert("_nro_name_key", format!("unrelated{index}"));
        unrelated.push(document);
    }
    database
        .collection("players")
        .insert_many(unrelated)
        .run()
        .unwrap();
    database
        .collection("players")
        .update_one(
            doc! {"_id": first.id.0},
            doc! {"$set": {"extension_from_admin": {"keep": 123}}},
        )
        .run()
        .unwrap();
    database
        .collection("clan")
        .insert_one(doc! {"_id": 999, "unrelated_probe": true})
        .run()
        .unwrap();
    let revision = database
        .collection("_nro_repository")
        .find_one(doc! {"_id": "state"})
        .run()
        .unwrap()
        .unwrap()
        .get_i64("revision")
        .unwrap();
    database
        .database()
        .run_command(doc! {"profile": 2, "slowms": 0})
        .run()
        .unwrap();

    assert_eq!(
        repository
            .load_by_account(first.account_id)
            .unwrap()
            .unwrap()
            .id,
        first.id
    );
    assert_eq!(
        repository.load_by_id(first.id).unwrap().unwrap().id,
        first.id
    );
    assert_eq!(
        repository
            .load_by_name(&first.name.to_uppercase())
            .unwrap()
            .unwrap()
            .id,
        first.id
    );
    assert_eq!(
        repository
            .find_by_username("SCOPED_USER_0")
            .unwrap()
            .unwrap()
            .id,
        first.account_id
    );
    assert!(
        repository
            .authenticate("scoped_user_0", "isolated_test_only")
            .unwrap()
            .is_some()
    );
    repository
        .update_login_metadata(first.account_id, 1, Some("127.0.0.2"), Some("scoped-test"))
        .unwrap();

    let mut changed = first.clone();
    changed.gold += 123;
    let version = repository.save(&changed, changed.version).unwrap();
    assert!(matches!(
        repository.save(&changed, changed.version),
        Err(PersistenceError::Conflict { .. })
    ));
    changed.version = version;
    let mut second = players[1].clone();
    second.gold += 456;
    assert!(
        repository
            .save_batch_atomic(&[(&changed, version), (&second, second.version + 1)])
            .is_err()
    );
    assert_eq!(
        repository.load_by_id(changed.id).unwrap().unwrap().version,
        version
    );
    assert_eq!(
        repository.load_by_id(second.id).unwrap().unwrap().gold,
        players[1].gold
    );
    let versions = repository
        .save_batch_atomic(&[(&changed, version), (&second, second.version)])
        .unwrap();
    changed.version = versions[0];
    second.version = versions[1];

    let writers: Vec<_> = [changed.clone(), second.clone()]
        .into_iter()
        .map(|mut player| {
            let repository = Arc::clone(&repository);
            std::thread::spawn(move || {
                player.gold += 1;
                repository.save(&player, player.version)
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap().unwrap();
    }
    let stored = database
        .collection("players")
        .find_one(doc! {"_id": first.id.0})
        .run()
        .unwrap()
        .unwrap();
    assert_eq!(
        stored
            .get_document("extension_from_admin")
            .unwrap()
            .get_i32("keep")
            .unwrap(),
        123
    );
    assert_eq!(
        database
            .collection("players")
            .count_documents(doc! {})
            .run()
            .unwrap(),
        1_002
    );
    assert_eq!(
        database
            .collection("_nro_repository")
            .find_one(doc! {"_id": "state"})
            .run()
            .unwrap()
            .unwrap()
            .get_i64("revision")
            .unwrap(),
        revision
    );
    database
        .database()
        .run_command(doc! {"profile": 0})
        .run()
        .unwrap();
    let profiles: Vec<_> = database
        .collection("system.profile")
        .find(doc! {})
        .run()
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for profile in &profiles {
        let Some(command) = profile.get_document("command").ok() else {
            continue;
        };
        assert_ne!(command.get_str("find").ok(), Some("clan"));
        assert_ne!(command.get_str("find").ok(), Some("consignment_market"));
        if command.get_str("find").ok() == Some("players") {
            assert!(!command.get_document("filter").unwrap().is_empty());
            let examined = profile
                .get_i32("docsExamined")
                .map(i64::from)
                .or_else(|_| profile.get_i64("docsExamined"))
                .unwrap_or(0);
            assert!(examined <= 2, "unbounded player read: {profile:?}");
        }
    }
    let cas_writes = profiles
        .iter()
        .filter(|profile| {
            profile
                .get_str("ns")
                .is_ok_and(|namespace| namespace.ends_with(".players"))
        })
        .filter(|profile| profile.get_str("op").ok() == Some("update"))
        .filter_map(|profile| profile.get_document("command").ok())
        .filter_map(|command| command.get_document("q").ok())
        .filter(|filter| filter.contains_key("version"))
        .count();
    assert!(
        cas_writes >= 1,
        "player writes must use a version predicate"
    );
    database.database().drop().run().unwrap();
}

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn native_phase2_clan_consignment_register_create_are_scoped() {
    use nro_domain::{ClanId, ItemTemplateId};
    use nro_persistence::{
        AdminAccountMutation, ClanMemberRecord, ClanRecord, ClanRepository, ConsignmentRecord,
        ConsignmentRepository,
    };

    let uri = std::env::var("NRO_TEST_MONGODB_URI").expect("test MongoDB URI");
    let name = format!("nro_test_phase2_{}", std::process::id());
    let database = MongoDatabase::connect(&MongoConfig {
        uri: uri.clone(),
        database: name.clone(),
        ..MongoConfig::default()
    })
    .unwrap();
    assert!(database.collection_names().unwrap().is_empty());
    database.ensure_collection("accounts").unwrap();
    database.ensure_collection("players").unwrap();
    let repository = Arc::new(
        MongoDbRepository::connect(MongoDbConfig {
            connection_uri: uri,
            database_name: name,
            use_change_journal: false,
        })
        .unwrap(),
    );

    // Seed 1 real account/player to clone 1,000 unrelated accounts/players + 50 unrelated clans.
    let AccountRegistrationOutcome::Created(seed_account) = repository
        .register_account("seed_user", "seed_password_2026")
        .unwrap()
    else {
        panic!("expected seed account");
    };
    let seed_player_id = repository
        .create(&NewPlayer {
            account_id: seed_account.id,
            name: "SeedPlayer".to_owned(),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
    let seed_account_doc = database
        .collection("accounts")
        .find_one(doc! { "_id": seed_account.id.0 })
        .run()
        .unwrap()
        .unwrap();
    let seed_player_doc = database
        .collection("players")
        .find_one(doc! { "_id": seed_player_id.0 })
        .run()
        .unwrap()
        .unwrap();

    let mut unrelated_accounts = Vec::with_capacity(500);
    let mut unrelated_players = Vec::with_capacity(500);
    for idx in 0..500_i64 {
        let mut acc = seed_account_doc.clone();
        acc.insert("_id", 2_000_000 + idx);
        acc.insert("username", format!("bulk_acc_{idx}"));
        acc.insert("_nro_username_key", format!("bulk_acc_{idx}"));
        unrelated_accounts.push(acc);

        let mut pl = seed_player_doc.clone();
        pl.insert("_id", 2_000_000 + idx);
        pl.insert("account_id", 2_000_000 + idx);
        pl.insert("name", format!("BulkPlayer{idx}"));
        pl.insert("_nro_name_key", format!("bulkplayer{idx}"));
        unrelated_players.push(pl);
    }
    database
        .collection("accounts")
        .insert_many(unrelated_accounts)
        .run()
        .unwrap();
    database
        .collection("players")
        .insert_many(unrelated_players)
        .run()
        .unwrap();

    let mut unrelated_clans = Vec::with_capacity(50);
    for idx in 0..50_i64 {
        unrelated_clans.push(doc! {
            "_id": 500_000 + idx,
            "name": format!("BulkClan{idx}"),
            "name_2": "",
            "slogan": "",
            "img_id": 0_i32,
            "power_point": 0_i64,
            "max_member": 10_i32,
            "clan_point": 0_i32,
            "level": 1_i32,
            "create_time": 1_i64,
            "members": "[]",
        });
    }
    database
        .collection("clan")
        .insert_many(unrelated_clans)
        .run()
        .unwrap();

    // Reconnect repository so sync_id_counters picks up the bulk high-water marks in O(1).
    let repository = Arc::new(
        MongoDbRepository::connect(MongoDbConfig {
            connection_uri: std::env::var("NRO_TEST_MONGODB_URI").unwrap(),
            database_name: database.database().name().to_owned(),
            use_change_journal: false,
        })
        .unwrap(),
    );

    // Enable profiler AFTER setup.
    database
        .database()
        .run_command(doc! { "profile": 2, "slowms": 0 })
        .run()
        .unwrap();

    // 1. Concurrent register_account race (must create exactly 1, never scan 500 accounts).
    let reg_workers: Vec<_> = (0..4)
        .map(|_| {
            let repo = Arc::clone(&repository);
            std::thread::spawn(move || {
                repo.register_account("phase2_hero", "strong_pass_2026")
                    .unwrap()
            })
        })
        .collect();
    let created_accounts: Vec<_> = reg_workers
        .into_iter()
        .filter_map(|handle| match handle.join().unwrap() {
            AccountRegistrationOutcome::Created(account) => Some(account),
            AccountRegistrationOutcome::UsernameTaken => None,
        })
        .collect();
    assert_eq!(created_accounts.len(), 1);
    let hero_account = &created_accounts[0];
    assert!(hero_account.id.0 > 2_000_499);

    // 2. PlayerRepository::create (must reject duplicate name & never scan 500 players).
    let hero_id = repository
        .create(&NewPlayer {
            account_id: hero_account.id,
            name: "Phase2Hero".to_owned(),
            gender: Gender::Namek,
            head: 1,
        })
        .unwrap();
    assert!(hero_id.0 > 2_000_499);
    assert!(matches!(
        repository.create(&NewPlayer {
            account_id: seed_account.id,
            name: "phase2hero".to_owned(),
            gender: Gender::Namek,
            head: 1,
        }),
        Err(PersistenceError::InvalidData(_) | PersistenceError::DuplicateName)
    ));

    // 3. admin_mutate_account by username (single account doc).
    let mutation = repository
        .admin_mutate_account(Some("phase2_hero"), &AdminAccountMutation::SetActive(true))
        .unwrap();
    assert_eq!(mutation.affected, 1);

    // 4. ClanRepository::save_clan (create + update) and delete_clan.
    let mut clan = ClanRecord {
        id: ClanId(-1),
        name: "Phase2Clan".to_owned(),
        name2: String::new(),
        slogan: "Scalable".to_owned(),
        img_id: 1,
        power_point: 1_000,
        max_member: 10,
        clan_point: 0,
        level: 1,
        create_time: 100,
        members: vec![ClanMemberRecord {
            id: hero_id,
            name: "Phase2Hero".to_owned(),
            head: 1,
            body: 1,
            leg: 1,
            role: 0,
            power: 1_000,
            donate: 0,
            receive_donate: 0,
            clan_point: 0,
            member_point: 0,
            join_time: 100,
            ask_pea_time: 0,
        }],
    };
    let allocated_clan_id = repository.save_clan(&clan).unwrap();
    assert!(allocated_clan_id.0 > 500_049);
    clan.id = allocated_clan_id;
    clan.slogan = "Updated".to_owned();
    assert_eq!(repository.save_clan(&clan).unwrap(), allocated_clan_id);
    repository.delete_clan(allocated_clan_id).unwrap();

    // 5. save_player_and_clan (create + update) and save_player_and_delete_clan.
    let mut hero = repository.load_by_id(hero_id).unwrap().unwrap();
    let new_clan = ClanRecord {
        id: ClanId(-1),
        ..clan.clone()
    };
    let (v1, atomic_clan_id) = repository
        .save_player_and_clan(&hero, hero.version, &new_clan)
        .unwrap();
    assert!(atomic_clan_id.0 > allocated_clan_id.0);
    hero.version = v1;
    hero.clan_id = Some(atomic_clan_id);
    let v2 = repository
        .save_player_and_delete_clan(&hero, hero.version, atomic_clan_id)
        .unwrap();
    hero.version = v2;
    hero.clan_id = None;

    // 6. ConsignmentRepository::save_consignment + save_player_and_consignment.
    let listing = ConsignmentRecord {
        id: 1,
        player_id: hero_id,
        tab: 0,
        item_id: ItemTemplateId(457),
        gold_price: 10_000,
        ruby_price: 0,
        quantity: 1,
        options: Vec::new(),
        listed_at_ms: 1_795_750_000_000,
        sold: false,
    };
    repository.save_consignment(&[listing.clone()]).unwrap();
    let v3 = repository
        .save_player_and_consignment(&hero, hero.version, &[])
        .unwrap();
    assert_eq!(v3, hero.version + 1);

    // Disable profiler and verify zero full-collection scans on accounts / players / clan!
    database
        .database()
        .run_command(doc! { "profile": 0 })
        .run()
        .unwrap();
    let profiles: Vec<_> = database
        .collection("system.profile")
        .find(doc! {})
        .run()
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for profile in &profiles {
        let Some(command) = profile.get_document("command").ok() else {
            continue;
        };
        let Some(collection) = command.get_str("find").ok() else {
            continue;
        };
        if matches!(collection, "accounts" | "players" | "clan") {
            let examined = profile
                .get_i32("docsExamined")
                .map(i64::from)
                .or_else(|_| profile.get_i64("docsExamined"))
                .unwrap_or(0);
            assert!(
                examined <= 2,
                "Phase 2 regression: unbounded scan on `{collection}` examined {examined} docs: {profile:?}"
            );
        }
    }

    database.database().drop().run().unwrap();
}
