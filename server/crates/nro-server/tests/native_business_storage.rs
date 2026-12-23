#[path = "../../../tests/support/mongodb.rs"]
mod support;

use nro_database::{ImportPlan, MongoConfig, bson::doc, storage};
use nro_domain::AccountId;
use nro_persistence::{AccountRepository, MongoDbConfig, MongoDbRepository, PlayerRepository};
use nro_server::{CombineConfig, admin_runtime::*, gift_codes::*, live_ops::LiveOpsStore};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Duration};

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn business_state_commands_and_gift_claims_use_mongodb_without_json_files() {
    let fixture = support::TestDatabase::new();
    let database = &fixture.database;
    let source = std::env::var_os("NRO_TEST_MONGODB_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/mongodb"));
    ImportPlan::from_directory(&source)
        .unwrap()
        .import(database)
        .unwrap();
    storage::configure(&MongoConfig {
        uri: std::env::var("NRO_TEST_MONGODB_URI").unwrap(),
        database: database.database().name().to_owned(),
        ..MongoConfig::default()
    })
    .unwrap();
    let root = std::env::temp_dir().join(format!("nro-native-business-{}", std::process::id()));
    assert!(!root.exists());
    let runtime = root.join("runtime");
    let live = LiveOpsStore::load(&runtime, 5).unwrap();
    live.mutate(|state| {
        state.exp_rate = 17;
        Ok(())
    })
    .unwrap();
    assert_eq!(LiveOpsStore::load(&runtime, 1).unwrap().read().exp_rate, 17);
    let mut combine = CombineConfig::default();
    combine.pha_le_hoa_golds[0] += 123;
    combine.save_to_dir(&runtime).unwrap();
    assert_eq!(CombineConfig::load_from_dir(&runtime), combine);
    let catalog = nro_data::GameCatalog::from_mongodb(database).unwrap();
    let rules = nro_server::drop_rules::DropRuleStore::load_or_initialize(
        &root.join("mongodb"),
        &runtime,
        Some(&catalog),
    )
    .unwrap();
    let rule = rules.list().into_iter().next().unwrap();
    let enabled = rules.toggle(rule.id, None).unwrap();
    let reopened = nro_server::drop_rules::DropRuleStore::load_or_initialize(
        &root.join("mongodb"),
        &runtime,
        Some(&catalog),
    )
    .unwrap();
    assert_eq!(reopened.get(rule.id).unwrap().enabled, enabled);

    let repository = Arc::new(
        MongoDbRepository::connect(MongoDbConfig {
            connection_uri: std::env::var("NRO_TEST_MONGODB_URI").unwrap(),
            database_name: database.database().name().to_owned(),
            use_change_journal: false,
        })
        .unwrap(),
    );
    let accounts = storage::collection_lines("accounts").unwrap();
    repository
        .register_account("cas_probe", "probe_password_2026")
        .unwrap();
    assert!(
        storage::replace_collection_checked("accounts", &accounts, Some(&accounts), Some("stale"))
            .is_err()
    );
    assert!(repository.find_by_username("cas_probe").unwrap().is_some());
    let current = storage::collection_lines("notify").unwrap();
    let backup =
        storage::replace_collection_checked("notify", &current, Some(&current), Some("test"))
            .unwrap()
            .unwrap();
    assert!(
        database
            .collection("_nro_backups")
            .find_one(doc! {"_id":backup})
            .run()
            .unwrap()
            .is_some()
    );

    database.collection("giftcode").insert_one(doc!{"_id":900001,"code":"MONGO_CLAIM","count_left":1,"detail":[{"temp_id":-1,"quantity":10,"options":[]}],"datecreate":"2020-01-01 00:00:00","expired":"2099-12-31 23:59:59","type":0}).run().unwrap();
    let first = repository.load_by_account(AccountId(692)).unwrap().unwrap();
    let second = repository.load_by_account(AccountId(690)).unwrap().unwrap();
    let mut stale =
        prepare_gift_code_claim(&root, &catalog, &first, "mongo_claim", true, 1_000).unwrap();
    stale.commit_claim().unwrap();
    assert!(repository.save(&stale.player, first.version + 1).is_err());
    stale.rollback_claim().unwrap();
    assert_eq!(
        database
            .collection("giftcode")
            .find_one(doc! {"_id":900001})
            .run()
            .unwrap()
            .unwrap()
            .get_i32("count_left")
            .unwrap(),
        1
    );
    let mut claims = Vec::new();
    for player in [&first, &second] {
        let mut claim =
            prepare_gift_code_claim(&root, &catalog, player, "MONGO_CLAIM", true, 1_000).unwrap();
        claim.commit_claim().unwrap();
        claim.finish_claim().unwrap();
        claims.push(claim.player);
    }
    let workers: Vec<_> = claims
        .into_iter()
        .map(|candidate| {
            let repository = Arc::clone(&repository);
            std::thread::spawn(move || repository.save(&candidate, candidate.version))
        })
        .collect();
    assert_eq!(
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .filter(Result::is_ok)
            .count(),
        1
    );
    assert_eq!(
        database
            .collection("giftcode_claims")
            .count_documents(doc! {"code":"MONGO_CLAIM"})
            .run()
            .unwrap(),
        1
    );
    let first_after = repository
        .load_by_account(first.account_id)
        .unwrap()
        .unwrap();
    let second_after = repository
        .load_by_account(second.account_id)
        .unwrap()
        .unwrap();
    assert_eq!(
        first_after.gold + second_after.gold,
        first.gold + second.gold + 10
    );
    let winner = if first_after
        .used_gift_codes
        .iter()
        .any(|code| code == "MONGO_CLAIM")
    {
        &first_after
    } else {
        &second_after
    };
    assert!(matches!(
        prepare_gift_code_claim(&root, &catalog, winner, "mongo_claim", true, 1_000),
        Err(GiftCodeError::AlreadyUsed)
    ));

    let fields = BTreeMap::from([("probe".to_owned(), "one".to_owned())]);
    assert_eq!(
        submit_admin_runtime_command_with_id(
            &runtime,
            "probe",
            &fields,
            Some("mongo-command"),
            Duration::ZERO
        )
        .unwrap_err()
        .kind(),
        std::io::ErrorKind::TimedOut
    );
    let pending = claim_admin_runtime_commands(&runtime).unwrap();
    assert_eq!(pending.len(), 1);
    let PendingAdminRuntimeCommand::Valid(claimed) = pending.into_iter().next().unwrap() else {
        panic!("fresh command must be valid")
    };
    start_admin_runtime_command(&runtime, &claimed).unwrap();
    complete_admin_runtime_command(&runtime, claimed, "{\"success\":true}").unwrap();
    assert_eq!(
        submit_admin_runtime_command_with_id(
            &runtime,
            "probe",
            &fields,
            Some("mongo-command"),
            Duration::ZERO
        )
        .unwrap(),
        "{\"success\":true}"
    );
    assert!(
        submit_admin_runtime_command_with_id(
            &runtime,
            "different",
            &fields,
            Some("mongo-command"),
            Duration::ZERO
        )
        .is_err()
    );
    assert!(claim_admin_runtime_commands(&runtime).unwrap().is_empty());
    assert!(
        submit_admin_runtime_command_with_id(
            &runtime,
            "probe",
            &fields,
            Some("interrupted"),
            Duration::ZERO
        )
        .is_err()
    );
    let PendingAdminRuntimeCommand::Valid(claimed) =
        claim_admin_runtime_commands(&runtime).unwrap().remove(0)
    else {
        panic!("valid")
    };
    start_admin_runtime_command(&runtime, &claimed).unwrap();
    let PendingAdminRuntimeCommand::Interrupted(claimed) =
        claim_admin_runtime_commands(&runtime).unwrap().remove(0)
    else {
        panic!("must not replay started mutation")
    };
    complete_admin_runtime_command(&runtime, claimed, "interrupted").unwrap();

    use nro_server::runtime::trade_history::{TradeHistoryRecord, TradeHistoryStore};
    let history = TradeHistoryStore::load_from_dir(&runtime);
    let record = TradeHistoryRecord {
        trade_id: 1,
        timestamp_ms: 100,
        player_a_id: first.id.0,
        player_a_name: "MongoA".into(),
        player_b_id: second.id.0,
        player_b_name: "MongoB".into(),
        player_a_gold: 1,
        player_b_gold: 2,
        player_a_items: Vec::new(),
        player_b_items: Vec::new(),
    };
    history.record_trade(&runtime, record.clone()).unwrap();
    assert_eq!(
        TradeHistoryStore::load_from_dir(&runtime).query(None, None, 10),
        vec![record]
    );
    assert!(!runtime.join("live-ops.v1").exists());
    assert!(!runtime.join("combine_config.json").exists());
    assert!(!runtime.join("trade_history.ndjson").exists());
    assert!(!runtime.join("admin-commands").exists());
    assert!(!root.join("mongodb/drop_rules.json").exists());
    assert!(!root.join("mongodb/giftcode.json").exists());
    std::fs::remove_dir_all(root).unwrap();
}
