#[path = "../../../tests/support/mongodb.rs"]
mod support;

use nro_data::GameCatalog;
use nro_database::{ImportPlan, bson::doc};
use nro_server::AppConfig;
use std::path::Path;
use support::TestDatabase;

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn configured_catalog_reads_only_mongodb_and_observes_database_edits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let expected = GameCatalog::from_nosql_dir(&root).unwrap();
    let fixture = TestDatabase::new();
    ImportPlan::from_directory(&root)
        .unwrap()
        .import(&fixture.database)
        .unwrap();
    let mut config = AppConfig::from_env().unwrap();
    config.mongodb_uri = std::env::var("NRO_TEST_MONGODB_URI").unwrap();
    config.mongodb_database = fixture.database.database().name().to_owned();
    config.data_directory =
        std::env::temp_dir().join(format!("nro-no-catalog-files-{}", std::process::id()));
    assert!(!config.data_directory.exists());
    let loaded = config.load_catalog().unwrap();
    assert_eq!(loaded.summary(), expected.summary());
    let item_id = *expected.items.keys().next().unwrap();
    fixture
        .database
        .collection("item_template")
        .update_one(
            doc! { "_id": i32::from(item_id.0) },
            doc! { "$set": { "name": "MongoDB live catalog" } },
        )
        .run()
        .unwrap();
    let reloaded = config.load_catalog().unwrap();
    assert_eq!(reloaded.items[&item_id].name, "MongoDB live catalog");
    assert_ne!(reloaded.summary().fnv1a64, expected.summary().fnv1a64);
    assert!(!config.data_directory.exists());
}
