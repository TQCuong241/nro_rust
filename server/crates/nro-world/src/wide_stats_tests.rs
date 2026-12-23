use super::*;
use nro_domain::{ManaUseType, SkillSpec};

fn wide_mob() -> MobState {
    MobState {
        index: 0,
        template_id: MobTemplateId(19),
        mob_type: 1,
        hp: 10_000_000_000,
        max_hp: 10_000_000_000,
        alive: true,
        level: 1,
        elite_level: 0,
        damage_percent: 50,
        potential_percent: 50,
        max_potential: 5_000_000_000,
        position: Position::default(),
        respawn_at_ms: None,
    }
}

fn wide_world() -> (World, ZoneKey) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut player = WorldPlayer::new(
        PlayerId(1),
        Position::default(),
        CombatStats {
            hp: 20_000_000_000,
            max_hp: 20_000_000_000,
            mp: 5_000_000_000,
            max_mp: 5_000_000_000,
            attack: 3_000_000_000,
            defense: 0,
            critical_percent: 0,
        },
    );
    player.learn_skill(ActiveSkill::new(
        SkillSpec {
            template_id: SkillTemplateId(0),
            skill_id: 0,
            point: 1,
            skill_type: 1,
            damage_percent: 100,
            mana_use: 1,
            mana_use_type: ManaUseType::Fixed,
            cooldown_ms: 500,
        },
        None,
    ));
    player.selected_skill = Some(SkillTemplateId(0));
    let mut world = World::new();
    world
        .add_zone(Zone::with_content(
            key.map_id,
            key.zone_id,
            10,
            vec![wide_mob()],
        ))
        .unwrap();
    world
        .execute(WorldCommand::Join {
            player,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    (world, key)
}

#[test]
fn wide_stats_mobs_can_deal_more_than_two_billion_damage() {
    let mob = wide_mob();
    for seed in 0..100 {
        let damage = mob_base_attack_damage(&mob, 0, &mut JavaRandom::new(seed));
        assert!((4_899_999_990..=5_100_000_010).contains(&damage));
        let fixed = mob_base_attack_damage(&mob, 4_000_000_000, &mut JavaRandom::new(seed));
        assert!((3_960_000_000..=4_040_000_000).contains(&fixed));
    }
}

#[test]
fn wide_stats_player_hits_apply_full_damage_above_java_int() {
    let (mut world, key) = wide_world();
    let response = world
        .execute(WorldCommand::AttackMob {
            player_id: PlayerId(1),
            mob_index: 0,
        })
        .unwrap();
    let damage = response
        .updates
        .iter()
        .find_map(|update| match update.event {
            WorldEvent::MobDamaged { damage, .. } => Some(damage),
            _ => None,
        })
        .unwrap();
    assert!(damage > i64::from(i32::MAX));
    assert_eq!(world.zones[&key].mobs[0].hp, 10_000_000_000 - damage);
}

#[test]
fn wide_stats_mob_retaliation_removes_full_large_hp_amount() {
    let (mut world, key) = wide_world();
    let response = world
        .execute(WorldCommand::MobAttackPlayer {
            mob_index: 0,
            player_id: PlayerId(1),
            raw_damage: 4_000_000_000,
        })
        .unwrap();
    assert!(response.updates.iter().any(|update| matches!(
        update.event,
        WorldEvent::PlayerDamaged {
            damage: 4_000_000_000,
            hp_remaining: 16_000_000_000,
            ..
        }
    )));
    assert_eq!(
        world.zones[&key].players[&PlayerId(1)].combat.hp,
        16_000_000_000
    );
}

#[test]
fn wide_stats_mob_respawn_potential_uses_the_full_64_bit_hp() {
    let (mut world, key) = wide_world();
    let zone = world.zones.get_mut(&key).unwrap();
    zone.mobs[0].alive = false;
    zone.mobs[0].hp = 0;
    zone.mobs[0].respawn_at_ms = Some(0);
    zone.dead_mobs_count = 1;
    world.advance_time(Duration::from_millis(1));
    let mob = &world.zones[&key].mobs[0];
    assert!(mob.alive);
    assert_eq!(mob.hp, 10_000_000_000);
    assert!((4_800_000_000..=5_200_000_000).contains(&mob.max_potential));
}
