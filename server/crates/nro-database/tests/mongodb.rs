#[path = "../../../tests/support/mongodb.rs"]
mod support;

use nro_database::{DatabaseError, ImportPlan, bson::doc, legacy_document};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use support::TestDatabase;

struct Source(PathBuf);

impl Source {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("nro-import-test-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, collection: &str, content: &str) {
        fs::write(self.0.join(format!("{collection}.json")), content).unwrap();
    }
    fn plan(&self) -> ImportPlan {
        ImportPlan::from_directory(&self.0).unwrap()
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let path = self.0.canonicalize().unwrap();
        assert_eq!(path.parent(), Some(temp.as_path()));
        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("nro-import-test-{}-", std::process::id()))
        );
        let _ = fs::remove_dir_all(&path);
    }
}

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn mongo_import_is_lossless_idempotent_and_never_overwrites_changed_balances() {
    let fixture = TestDatabase::new();
    let database = &fixture.database;
    let source = Source::new();
    source.write("players", "{\"_id\":1,\"gold\":9223372036854775807}\n");
    source.write("consignment_market", "");
    source.write(
        "skill_template",
        "{\"_id\":1,\"nclass_id\":0}\n{\"_id\":1,\"nclass_id\":1}\n",
    );
    source.write(
        "task_sub_template",
        "{\"task_main_id\":1,\"name\":\"first\"}\n{\"task_main_id\":1,\"name\":\"second\"}\n",
    );
    let plan = source.plan();
    assert_eq!(plan.import(database).unwrap(), *plan.report());
    assert_eq!(plan.import(database).unwrap(), *plan.report());
    let rows = database.read_collection("task_sub_template").unwrap();
    assert_eq!(
        legacy_document(&rows[0]).unwrap().get_str("name").unwrap(),
        "first"
    );
    assert_eq!(
        legacy_document(&rows[1]).unwrap().get_str("name").unwrap(),
        "second"
    );
    assert_eq!(
        database
            .collection("skill_template")
            .count_documents(doc! {})
            .run()
            .unwrap(),
        2
    );
    assert!(
        database
            .collection_names()
            .unwrap()
            .contains(&"consignment_market".to_owned())
    );
    database
        .collection("players")
        .update_one(doc! { "_id": 1 }, doc! { "$set": { "gold": 7_i64 } })
        .run()
        .unwrap();
    assert!(plan.verify(database).is_err());
    assert!(plan.import(database).is_err());
    assert_eq!(
        database
            .collection("players")
            .find_one(doc! { "_id": 1 })
            .run()
            .unwrap()
            .unwrap()
            .get_i64("gold")
            .unwrap(),
        7
    );
}

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn migration_conflict_rolls_back_every_preceding_collection() {
    let fixture = TestDatabase::new();
    let database = &fixture.database;
    let source = Source::new();
    source.write("aaa_first", "{\"_id\":1,\"quantity\":10}\n");
    source.write("players", "{\"_id\":1,\"gold\":100}\n");
    database
        .collection("players")
        .insert_one(doc! { "_id": 1, "gold": 200 })
        .run()
        .unwrap();
    assert!(source.plan().import(database).is_err());
    assert_eq!(
        database
            .collection("aaa_first")
            .count_documents(doc! {})
            .run()
            .unwrap(),
        0
    );
    assert_eq!(
        database
            .collection("_nro_migrations")
            .count_documents(doc! {})
            .run()
            .unwrap(),
        0
    );
    assert_eq!(
        database
            .collection("players")
            .find_one(doc! { "_id": 1 })
            .run()
            .unwrap()
            .unwrap()
            .get_i32("gold")
            .unwrap(),
        200
    );
}

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn failed_currency_transaction_does_not_debit_one_side() {
    let fixture = TestDatabase::new();
    let database = &fixture.database;
    database
        .collection("players")
        .insert_many([
            doc! { "_id": 1, "gold": 100 },
            doc! { "_id": 2, "gold": 100 },
        ])
        .run()
        .unwrap();
    let result: Result<(), DatabaseError> = database.transaction(|session| {
        database
            .collection("players")
            .update_one(doc! { "_id": 1 }, doc! { "$inc": { "gold": -50 } })
            .session(&mut *session)
            .run()?;
        Err(DatabaseError::InvalidData(
            "injected failure before recipient credit".to_owned(),
        ))
    });
    assert!(result.is_err());
    for player_id in [1, 2] {
        assert_eq!(
            database
                .collection("players")
                .find_one(doc! { "_id": player_id })
                .run()
                .unwrap()
                .unwrap()
                .get_i32("gold")
                .unwrap(),
            100
        );
    }
}

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn complete_current_database_is_imported_and_verified() {
    let fixture = TestDatabase::new();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/mongodb");
    let plan = ImportPlan::from_directory(&source).unwrap();
    let report = plan.import(&fixture.database).unwrap();
    assert_eq!(report.collections.len(), 43);
    assert!(report.documents > 8_000);
    assert_eq!(plan.verify(&fixture.database).unwrap(), report);
}

fn failpoint_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap()
}

#[test]
#[ignore = "requires an isolated MongoDB replica set with enableTestCommands"]
fn transient_write_conflict_retries_the_whole_transaction_once() {
    let _guard = failpoint_lock();
    let fixture = TestDatabase::with_application_name("nro-retry-write-test");
    let database = &fixture.database;
    database.ensure_collection("retry_test").unwrap();
    database
        .client()
        .database("admin")
        .run_command(doc! {
            "configureFailPoint": "failCommand", "mode": { "times": 1 },
            "data": { "failCommands": ["insert"], "errorCode": 112,
                "errorLabels": ["TransientTransactionError"], "appName": "nro-retry-write-test" }
        })
        .run()
        .unwrap();
    let mut attempts = 0;
    database
        .transaction(|session| {
            attempts += 1;
            database
                .collection("retry_test")
                .insert_one(doc! { "_id": 1, "gold": 50 })
                .session(session)
                .run()?;
            Ok(())
        })
        .unwrap();
    assert_eq!(attempts, 2);
    assert_eq!(
        database
            .collection("retry_test")
            .count_documents(doc! {})
            .run()
            .unwrap(),
        1
    );
}

#[test]
#[ignore = "requires an isolated MongoDB replica set with enableTestCommands"]
fn uncertain_commit_is_retried_without_reapplying_currency_mutations() {
    let _guard = failpoint_lock();
    let fixture = TestDatabase::with_application_name("nro-retry-commit-test");
    let database = &fixture.database;
    database
        .collection("players")
        .insert_one(doc! { "_id": 1, "gold": 100 })
        .run()
        .unwrap();
    database.client().database("admin").run_command(doc! {
        "configureFailPoint": "failCommand", "mode": { "times": 1 },
        "data": { "failCommands": ["commitTransaction"], "errorCode": 91,
            "errorLabels": ["UnknownTransactionCommitResult"], "appName": "nro-retry-commit-test" }
    }).run().unwrap();
    let mut attempts = 0;
    database
        .transaction(|session| {
            attempts += 1;
            database
                .collection("players")
                .update_one(doc! { "_id": 1 }, doc! { "$inc": { "gold": -50 } })
                .session(session)
                .run()?;
            Ok(())
        })
        .unwrap();
    assert_eq!(attempts, 1);
    assert_eq!(
        database
            .collection("players")
            .find_one(doc! { "_id": 1 })
            .run()
            .unwrap()
            .unwrap()
            .get_i32("gold")
            .unwrap(),
        50
    );
}
