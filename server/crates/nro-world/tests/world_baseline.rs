use nro_data::GameCatalog;
use nro_world::World;
use std::path::Path;

#[test]
fn real_catalog_builds_all_zones_and_mob_instances() {
    let data_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let catalog = GameCatalog::from_nosql_dir(&data_directory).unwrap();
    let world = World::from_catalog(&catalog).unwrap();
    assert_eq!(world.zone_count(), 3_315);
    assert_eq!(world.mob_count(), 20_074);
    assert_eq!(world.player_count(), 0);
}
