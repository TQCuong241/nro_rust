#[path = "../../../tests/support/mongodb.rs"]
mod support;

use nro_data::GameCatalog;
use nro_database::ImportPlan;
use std::path::Path;
use support::TestDatabase;

#[test]
#[ignore = "requires an isolated MongoDB replica set"]
fn mongo_catalog_matches_all_legacy_data_and_task_order_without_file_reads() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let legacy = GameCatalog::from_nosql_dir(&root).unwrap();
    let fixture = TestDatabase::new();
    ImportPlan::from_directory(&root)
        .unwrap()
        .import(&fixture.database)
        .unwrap();
    let catalog = GameCatalog::from_mongodb(&fixture.database).unwrap();
    assert_eq!(catalog.summary(), legacy.summary());
    for (task_id, expected) in &legacy.tasks {
        let actual = &catalog.tasks[task_id];
        assert_eq!(actual.sub_tasks.len(), expected.sub_tasks.len());
        for (actual, expected) in actual.sub_tasks.iter().zip(&expected.sub_tasks) {
            assert_eq!(actual.name, expected.name);
            assert_eq!(actual.max_count, expected.max_count);
            assert_eq!(actual.map_id, expected.map_id);
        }
    }
    assert_eq!(catalog.skills.len(), legacy.skills.len());
    for skill_key in legacy.skills.keys() {
        assert!(catalog.skills.contains_key(skill_key));
    }
    assert_eq!(catalog.head_avatars, legacy.head_avatars);
}
