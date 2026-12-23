use nro_database::{ImportPlan, MongoConfig, MongoDatabase};
use nro_domain::AccountId;
use nro_persistence::{
    AccountRegistrationOutcome, AccountRepository, MongoDbConfig, MongoDbRepository,
    PersistenceError, PlayerRepository,
};
use std::{path::PathBuf, sync::Arc};

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn native_repository_persists_and_serializes_concurrent_writers() {
    let uri = std::env::var("NRO_TEST_MONGODB_URI").expect("test MongoDB URI");
    let database_name = format!("nro_native_test_{}", std::process::id());
    let config = MongoConfig {
        uri: uri.clone(),
        database: database_name.clone(),
        ..MongoConfig::default()
    };
    let database = MongoDatabase::connect(&config).unwrap();
    assert!(
        database.collection_names().unwrap().is_empty(),
        "test database must be empty"
    );
    let source = std::env::var_os("NRO_TEST_MONGODB_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/mongodb"));
    ImportPlan::from_directory(&source)
        .unwrap()
        .import(&database)
        .unwrap();
    let repository_config = MongoDbConfig {
        connection_uri: uri,
        database_name,
        use_change_journal: false,
    };
    let repository = Arc::new(MongoDbRepository::connect(repository_config.clone()).unwrap());
    let mut first = repository.load_by_account(AccountId(692)).unwrap().unwrap();
    let second = repository.load_by_account(AccountId(690)).unwrap().unwrap();
    let before = first.version;
    first.position.x += 1;
    let next = repository.save(&first, before).unwrap();
    assert_eq!(next, before + 1);
    assert!(matches!(
        repository.save(&first, before),
        Err(PersistenceError::Conflict { .. })
    ));
    first.version = next;
    assert!(
        repository
            .save_batch_atomic(&[(&first, next), (&second, second.version + 1)])
            .is_err()
    );
    assert_eq!(
        repository
            .load_by_account(first.account_id)
            .unwrap()
            .unwrap()
            .version,
        next
    );
    let reopened = MongoDbRepository::connect(repository_config).unwrap();
    assert_eq!(
        reopened
            .load_by_account(first.account_id)
            .unwrap()
            .unwrap()
            .position,
        first.position
    );
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let repository = Arc::clone(&repository);
            std::thread::spawn(move || {
                repository
                    .register_account("native_probe", "probe_password_2026")
                    .unwrap()
            })
        })
        .collect();
    let created = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .filter(|outcome| matches!(outcome, AccountRegistrationOutcome::Created(_)))
        .count();
    assert_eq!(created, 1);
    assert!(
        reopened
            .authenticate("NATIVE_PROBE", "probe_password_2026")
            .unwrap()
            .is_some()
    );
    reopened
        .update_login_metadata(AccountId(692), 1, Some("127.0.0.1"), Some("native-test"))
        .unwrap();
    let account = database
        .collection("accounts")
        .find_one(nro_database::bson::doc! {"_id":692})
        .run()
        .unwrap()
        .unwrap();
    assert_eq!(account.get_str("last_time_login").unwrap(), "native-test");
    assert!(database.collection("accounts").insert_one(nro_database::bson::doc!{"_id":9999999,"username":"NATIVE_PROBE","_nro_username_key":"native_probe"}).run().is_err());
    let backup_name = std::path::Path::new("native-test-backup");
    reopened.create_backup(backup_name).unwrap();
    let mut before_restore = reopened.load_by_account(first.account_id).unwrap().unwrap();
    let original_position = before_restore.position;
    before_restore.position.x += 7;
    reopened
        .save(&before_restore, before_restore.version)
        .unwrap();
    reopened.restore_backup(backup_name).unwrap();
    assert_eq!(
        reopened
            .load_by_account(first.account_id)
            .unwrap()
            .unwrap()
            .position,
        original_position
    );
    database.database().drop().run().unwrap();
}
