use super::*;
use std::path::PathBuf;

#[test]
fn prison_balance_reduces_hp_and_proportional_attack_tenfold_in_all_zones() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let catalog = GameCatalog::from_nosql_dir(&root).unwrap();
    let world = World::from_catalog(&catalog).unwrap();
    for (map_id, expected_hp) in [
        (
            155,
            vec![30_000_000; 5]
                .into_iter()
                .chain(vec![20_000_000; 7])
                .collect::<Vec<_>>(),
        ),
        (165, vec![50_000_000; 9]),
        (
            167,
            vec![
                5_000_000, 5_000_000, 5_000_000, 5_000_000, 7_000_000, 7_000_000, 2_000_000,
                2_000_000, 2_000_000,
            ],
        ),
    ] {
        let map = &catalog.maps[&MapId(map_id)];
        assert_eq!(
            map.mob_spawns
                .iter()
                .map(|spawn| spawn.max_hp)
                .collect::<Vec<_>>(),
            expected_hp
        );
        for zone_id in 0..map.zones {
            let zone = &world.zones[&ZoneKey {
                map_id: map.id,
                zone_id: ZoneId(zone_id),
            }];
            for mob in &zone.mobs {
                assert_eq!(mob.max_hp, expected_hp[usize::try_from(mob.index).unwrap()]);
                assert_eq!(mob.hp, mob.max_hp);
                let mut original = mob.clone();
                original.max_hp *= 10;
                original.hp = original.max_hp;
                for seed in 0..10 {
                    let before = mob_base_attack_damage(&original, 0, &mut JavaRandom::new(seed));
                    let after = mob_base_attack_damage(mob, 0, &mut JavaRandom::new(seed));
                    assert!((before - after * 10).abs() <= 100);
                }
            }
        }
    }
}
