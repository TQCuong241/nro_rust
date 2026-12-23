fn equipment_bonus_damage_sample(
    mob_bonus: i16,
    boss_bonus: i16,
    against_boss: bool,
    by_pet: bool,
) -> i64 {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut world = World::new();
    world
        .add_zone(Zone::with_content(
            key.map_id,
            key.zone_id,
            10,
            vec![ordinary_mob(0, 1_000_000)],
        ))
        .unwrap();
    let mut attacker = fighter(1, 1_000);
    attacker.targeting.pk_type = PK_ALL;
    attacker.targeting.temporary_enemies.insert(PlayerId(-28));
    attacker.combat.critical_percent = 0;
    attacker.technique.mob_damage_percent = mob_bonus;
    attacker.technique.boss_damage_percent = boss_bonus;
    world
        .execute(WorldCommand::Join {
            player: attacker,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    let mut definition = boss_definition(-28);
    definition.phases.truncate(1);
    definition.phases[0].max_hp = 1_000_000;
    definition.phases[0].defense = 0;
    definition.phases[0].attack = 0;
    definition.phases[0].start_chat.clear();
    world
        .execute(WorldCommand::RegisterBoss { definition })
        .unwrap();
    world
        .execute(WorldCommand::SpawnBoss {
            boss_id: -28,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
            position: Some(Position::default()),
        })
        .unwrap();
    if by_pet {
        let mut disciple = pet(1, PetStatus::Attack, Position::default());
        disciple.targeting.pk_type = PK_ALL;
        disciple.targeting.temporary_enemies.insert(PlayerId(-28));
        disciple.combat.attack = 1_000;
        world
            .execute(WorldCommand::RegisterPet { pet: disciple })
            .unwrap();
        let zone = world.zones.get_mut(&key).unwrap();
        let updates = if against_boss {
            zone.pet_attack_boss(PlayerId(1), -28, 0).unwrap().0
        } else {
            zone.pet_attack_mob(PlayerId(1), 0, 0).unwrap()
        };
        return updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::PetMobDamaged { damage, .. }
                | WorldEvent::PetBossDamaged { damage, .. } => Some(damage),
                _ => None,
            })
            .expect("damage event missing");
    }
    if against_boss {
        let response = world.attack_boss(PlayerId(1), -28).unwrap();
        response
            .updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::BossDamaged { damage, .. } => Some(damage),
                _ => None,
            })
            .expect("boss damage event missing")
    } else {
        prepare_mob_attack(&world.zones[&key], key, PlayerId(1), 0, 0)
            .unwrap()
            .damage
    }
}

#[test]
fn equipment_damage_bonuses_apply_only_to_their_target_kind_for_player_and_pet() {
    for by_pet in [false, true] {
        let mob_base = equipment_bonus_damage_sample(0, 0, false, by_pet);
        let boss_base = equipment_bonus_damage_sample(0, 0, true, by_pet);
        assert!(mob_base > 0 && boss_base > 0);
        assert_eq!(
            equipment_bonus_damage_sample(1_000, 0, false, by_pet),
            mob_base * 2
        );
        assert_eq!(
            equipment_bonus_damage_sample(0, 1_000, false, by_pet),
            mob_base
        );
        assert_eq!(
            equipment_bonus_damage_sample(0, 1_000, true, by_pet),
            boss_base * 2
        );
        assert_eq!(
            equipment_bonus_damage_sample(1_000, 0, true, by_pet),
            boss_base
        );
    }
}
