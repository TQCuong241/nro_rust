use super::*;
use crate::world_bosses::{bootstrap_world_bosses, duplicate_legacy_boss_definition};
use nro_data::{ItemTemplate, MapTemplate, MobSpawn, MobTemplate};
use nro_domain::{MobTemplateId, Position};
use nro_world::{World, WorldCommand, WorldEvent};
use std::collections::HashSet;

fn catalog() -> GameCatalog {
    let mut catalog = GameCatalog::default();
    catalog.mobs.insert(
        MobTemplateId(1),
        MobTemplate {
            id: MobTemplateId(1),
            name: "Test mob".to_owned(),
            hp: 1_500,
            mob_type: 1,
            range_move: 50,
            speed: 1,
            dart_type: 0,
            damage_percent: 1,
            potential_percent: 1,
        },
    );
    for raw_id in MANIFEST.phases[0].map_ids.iter().copied().chain([1, 92]) {
        let id = MapId(raw_id as i16);
        catalog.maps.insert(
            id,
            MapTemplate {
                id,
                name: format!("Map {raw_id}"),
                planet: 0,
                zones: 30,
                max_players_per_zone: 12,
                map_type: 0,
                bg_type: 0,
                tile_id: 0,
                bg_id: 0,
                mob_spawns: vec![MobSpawn {
                    template_id: MobTemplateId(1),
                    level: 5,
                    max_hp: 1_500,
                    position: Position { x: 100, y: 100 },
                }],
                mob_ids: vec![MobTemplateId(1)],
                waypoints: Vec::new(),
                npc_spawns: Vec::new(),
                npc_ids: Vec::new(),
                effects: Vec::new(),
            },
        );
    }
    for id in [457, 568, 1601, 1705] {
        catalog.items.insert(
            ItemTemplateId(id),
            ItemTemplate {
                id: ItemTemplateId(id),
                name: format!("Item {id}"),
                item_type: if id == 1601 { 5 } else { 27 },
                gender: 3,
                description: String::new(),
                level: 1,
                power_required: 0,
                icon_id: 1,
                part: -1,
                is_up_to_up: id != 1601,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
    }
    catalog
}

#[test]
fn roaming_mabu_maps_use_spawn_hp_and_exclude_other_planets_and_instances() {
    let mut catalog = catalog();
    assert_eq!(candidate_maps(&catalog).len(), 17);
    catalog.maps.get_mut(&MapId(6)).unwrap().mob_spawns[0].max_hp = 1_499;
    catalog.maps.get_mut(&MapId(10)).unwrap().planet = 3;
    catalog.maps.get_mut(&MapId(13)).unwrap().map_type = 1;
    catalog.maps.get_mut(&MapId(19)).unwrap().zones = 0;
    let maps = candidate_maps(&catalog);
    assert_eq!(maps.len(), 13);
    for rejected in [1, 6, 10, 13, 19, 92] {
        assert!(!maps.contains(&MapId(rejected)));
    }
    assert!(maps.contains(&MapId(27)));
    catalog.maps.get_mut(&MapId(27)).unwrap().mob_spawns.clear();
    assert!(!candidate_maps(&catalog).contains(&MapId(27)));
}

#[test]
fn roaming_mabu_random_spawns_cover_all_maps_and_avoid_the_previous_map() {
    let catalog = catalog();
    let mut seen = HashSet::new();
    for seed in 0..1_000 {
        let (map, zone) = spawn_location(&catalog, Some(MapId(6)), seed).unwrap();
        assert_ne!(map, MapId(6));
        assert!((2..30).contains(&zone.0));
        seen.insert(map);
    }
    assert_eq!(seen.len(), 16);
    let mut only_one = catalog;
    only_one.maps.retain(|id, _| *id == MapId(27));
    only_one.maps.get_mut(&MapId(27)).unwrap().zones = 1;
    assert_eq!(
        spawn_location(&only_one, Some(MapId(27)), 99),
        Some((MapId(27), ZoneId(0)))
    );
    assert_eq!(spawn_location(&GameCatalog::default(), None, 0), None);
}

#[test]
fn roaming_mabu_definition_and_bootstrap_use_the_correct_stats_and_parts() {
    let catalog = catalog();
    let definition = duplicate_legacy_boss_definition(&catalog, BOSS_ID, BOSS_ID).unwrap();
    assert_eq!(definition.id, BOSS_ID);
    assert_eq!(definition.canonical_id, Some(BOSS_ID));
    assert!(!definition.notify_disabled);
    assert_eq!(definition.phases.len(), 1);
    let phase = &definition.phases[0];
    assert_eq!((phase.head, phase.body, phase.leg), (421, 422, 423));
    assert_eq!(phase.max_hp, 1_000_000_000);
    assert_eq!(phase.attack, 20_000);
    assert_eq!(phase.respawn_delay_ms, u64::MAX);
    assert_eq!(phase.lifetime_ms, Some(900_000));
    assert_eq!(phase.candidate_map_ids, candidate_maps(&catalog));
    assert!(phase.companion_ids.is_empty());
    assert!(crate::config::DEFAULT_BOSS_SPAWN_IDS.contains(&BOSS_ID));

    let mut world = World::from_catalog(&catalog).unwrap();
    let report = bootstrap_world_bosses(&mut world, &catalog, &[BOSS_ID]);
    assert_eq!(report.spawned, 1);
    assert_eq!(report.instance_canonical_map.get(&BOSS_ID), Some(&BOSS_ID));
    let bosses = world.execute(WorldCommand::InspectBosses).unwrap();
    let active = bosses.updates.iter().filter(|update| matches!(update.event,
        WorldEvent::BossJoined { boss_id, max_hp: 1_000_000_000, head: 421, body: 422, leg: 423, .. }
        if boss_id == BOSS_ID
    )).count();
    assert_eq!(active, 1);
}

#[test]
fn roaming_mabu_rewards_have_independent_thirty_percent_eggs_and_five_percent_costumes() {
    let catalog = catalog();
    let mut eggs = 0;
    let mut costumes = 0;
    let mut both = 0;
    let mut coin_quantities = HashSet::new();
    for seed in 0..10_000 {
        let rewards = roll_rewards(&catalog, 0, seed, 100);
        let has_egg = rewards.drops.iter().any(|drop| drop.template_id == EGG_ID);
        let has_costume = rewards
            .drops
            .iter()
            .any(|drop| drop.template_id == COSTUME_ID);
        eggs += usize::from(has_egg);
        costumes += usize::from(has_costume);
        both += usize::from(has_egg && has_costume);
        assert!(
            rewards
                .drops
                .iter()
                .all(|drop| drop.owner == BossDropOwner::Killer)
        );
        let bars = rewards
            .drops
            .iter()
            .find(|drop| drop.template_id == ItemTemplateId(457))
            .unwrap();
        assert_eq!(bars.quantity, 1);
        let coins = rewards
            .drops
            .iter()
            .find(|drop| drop.template_id == ItemTemplateId(1705))
            .unwrap();
        assert!((10..=20).contains(&coins.quantity));
        coin_quantities.insert(coins.quantity);
        assert_eq!(
            rewards.drops.len(),
            2 + usize::from(has_egg) + usize::from(has_costume)
        );
    }
    assert!((2_800..=3_200).contains(&eggs), "eggs: {eggs}");
    assert!((400..=600).contains(&costumes), "costumes: {costumes}");
    assert!(both > 0);
    assert_eq!(coin_quantities.len(), 11);
}

#[test]
fn roaming_mabu_reward_rate_scales_only_rare_rewards_and_rejects_wrong_phases() {
    let catalog = catalog();
    let mut boosted_eggs = 0;
    for seed in 0..10_000 {
        let no_rare = roll_rewards(&catalog, 0, seed, 0);
        assert_eq!(no_rare.drops.len(), 2);
        let boosted = roll_rewards(&catalog, 0, seed, 200);
        boosted_eggs += usize::from(boosted.drops.iter().any(|drop| drop.template_id == EGG_ID));
        assert_eq!(roll_rewards(&catalog, 0, seed, u16::MAX).drops.len(), 4);
    }
    assert!(
        (5_800..=6_200).contains(&boosted_eggs),
        "boosted eggs: {boosted_eggs}"
    );
    assert!(roll_rewards(&catalog, 1, 0, 100).drops.is_empty());
    assert!(
        roll_rewards(&GameCatalog::default(), 0, 0, 100)
            .drops
            .is_empty()
    );
}
