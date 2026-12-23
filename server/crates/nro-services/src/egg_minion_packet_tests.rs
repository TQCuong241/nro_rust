use super::*;
use nro_domain::{MapId, PlayerId, ZoneId};
use nro_world::ZoneKey;

fn egg_update(event: WorldEvent) -> WorldUpdate {
    WorldUpdate {
        recipients: vec![PlayerId(1), PlayerId(2)],
        event,
    }
}

fn egg_zone() -> ZoneKey {
    ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    }
}

#[test]
fn egg_minion_cast_animation_uses_java_skill_activation_packet() {
    let update = WorldUpdate {
        recipients: vec![PlayerId(2)],
        event: WorldEvent::SkillActivated {
            player_id: PlayerId(1),
            skill_id: 79,
            zone: egg_zone(),
        },
    };
    let messages = encode_targeted_world_update(&update).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].recipients, [PlayerId(2)]);
    assert_eq!(
        messages[0].message,
        Message::new(-45, vec![8, 0, 0, 0, 1, 0, 79])
    );
}

#[test]
fn egg_minion_lifecycle_uses_java_packets_for_players_and_pets() {
    for owner_id in [PlayerId(1), PlayerId(-1)] {
        let spawn = egg_update(WorldEvent::EggMinionSpawned {
            owner_id,
            zone: egg_zone(),
            template_id: 50,
            hp: i64::MAX,
        });
        let messages = encode_targeted_world_update(&spawn).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, spawn.recipients);
        assert_eq!(messages[0].message.command, -95);
        let mut reader = messages[0].message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), owner_id.0 as i32);
        assert_eq!(reader.read_i16().unwrap(), 50);
        assert_eq!(reader.read_i32().unwrap(), i32::MAX);
        assert_eq!(reader.remaining(), 0);

        for (event, subcommand) in [
            (
                WorldEvent::EggMinionDied {
                    owner_id,
                    zone: egg_zone(),
                },
                6,
            ),
            (
                WorldEvent::EggMinionLeft {
                    owner_id,
                    zone: egg_zone(),
                },
                7,
            ),
        ] {
            let update = egg_update(event);
            let messages = encode_targeted_world_update(&update).unwrap();
            assert_eq!(messages.len(), 1);
            assert_eq!(messages[0].recipients, update.recipients);
            assert_eq!(messages[0].message.command, -95);
            let mut reader = messages[0].message.reader();
            assert_eq!(reader.read_u8().unwrap(), subcommand);
            assert_eq!(reader.read_i32().unwrap(), owner_id.0 as i32);
            assert_eq!(reader.remaining(), 0);
        }
    }
}

#[test]
fn egg_minion_mob_hit_uses_full_mob_id_and_java_hp_damage_order() {
    for owner_id in [PlayerId(1), PlayerId(-1)] {
        let update = egg_update(WorldEvent::EggMinionAttackedMob {
            owner_id,
            zone: egg_zone(),
            mob_index: 300,
            mob_hp: 850,
            damage: 150,
        });
        let messages = encode_targeted_world_update(&update).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, update.recipients);
        assert_eq!(messages[0].message.command, -95);
        let mut reader = messages[0].message.reader();
        assert_eq!(reader.read_u8().unwrap(), 3);
        assert_eq!(reader.read_i32().unwrap(), owner_id.0 as i32);
        assert_eq!(reader.read_i32().unwrap(), 300);
        assert_eq!(reader.read_i32().unwrap(), 850);
        assert_eq!(reader.read_i32().unwrap(), 150);
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn egg_minion_player_pet_and_boss_hits_use_java_damage_hp_order() {
    for (target_id, pet_master_id) in [
        (PlayerId(2), None),
        (PlayerId(-2), Some(PlayerId(2))),
        (PlayerId(-1_000), None),
    ] {
        let update = egg_update(WorldEvent::EggMinionAttackedPlayer {
            owner_id: PlayerId(-1),
            target_id,
            zone: egg_zone(),
            damage: i64::MAX,
            target_hp: 0,
            combat_version: 1,
            session_id: 0,
            pet_master_id,
        });
        let messages = encode_targeted_world_update(&update).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, update.recipients);
        assert_eq!(messages[0].message.command, -95);
        let mut reader = messages[0].message.reader();
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(reader.read_i32().unwrap(), target_id.0 as i32);
        assert_eq!(reader.read_i32().unwrap(), i32::MAX);
        assert_eq!(reader.read_i32().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
    }
}

#[test]
fn egg_minion_recast_removes_old_minion_before_spawning_replacement() {
    let response = WorldResponse {
        updates: vec![
            egg_update(WorldEvent::EggMinionDied {
                owner_id: PlayerId(1),
                zone: egg_zone(),
            }),
            egg_update(WorldEvent::EggMinionSpawned {
                owner_id: PlayerId(1),
                zone: egg_zone(),
                template_id: 8,
                hp: 30,
            }),
        ],
        ..WorldResponse::default()
    };
    let messages = encode_world_response(&response).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0], Message::new(-95, vec![6, 0, 0, 0, 1]));
    assert_eq!(
        messages[1],
        Message::new(-95, vec![0, 0, 0, 0, 1, 0, 8, 0, 0, 0, 30])
    );
}
