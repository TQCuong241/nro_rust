use super::*;
use nro_domain::{MapId, PlayerId, ZoneId};
use nro_world::ZoneKey;

fn monkey_zone() -> ZoneKey {
    ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    }
}

fn monkey_update(event: WorldEvent) -> WorldUpdate {
    WorldUpdate {
        recipients: vec![PlayerId(1), PlayerId(2)],
        event,
    }
}

fn assert_monkey_effect(message: &Message, effect: u8, player_id: PlayerId, skill_id: i16) {
    assert_eq!(message.command, -45);
    let mut reader = message.reader();
    assert_eq!(reader.read_u8().unwrap(), effect);
    assert_eq!(reader.read_i32().unwrap(), player_id.0 as i32);
    assert_eq!(reader.read_i16().unwrap(), skill_id);
    assert_eq!(reader.remaining(), 0);
}

fn assert_monkey_appearance(message: &Message, player_id: PlayerId, parts: [i16; 3], monkey: bool) {
    assert_eq!(message.command, -90);
    let mut reader = message.reader();
    assert_eq!(reader.read_u8().unwrap(), 1);
    assert_eq!(reader.read_i32().unwrap(), player_id.0 as i32);
    for part in parts {
        assert_eq!(reader.read_i16().unwrap(), part);
    }
    assert_eq!(reader.read_u8().unwrap(), u8::from(monkey));
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn monkey_preparation_broadcasts_java_animation_and_freezes_only_the_caster() {
    let update = monkey_update(WorldEvent::MonkeyPreparing {
        player_id: PlayerId(1),
        skill_id: 86,
        zone: monkey_zone(),
    });
    let messages = encode_targeted_world_update(&update).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].recipients, update.recipients);
    assert_monkey_effect(&messages[0].message, 6, PlayerId(1), 86);
    assert_eq!(messages[1].recipients, [PlayerId(1)]);
    assert_eq!(
        messages[1].message,
        Message::new(-30, vec![8, 0, 0, 0, 1, 0])
    );
}

#[test]
fn monkey_preparation_observers_pets_and_bosses_do_not_freeze_a_viewer() {
    for event in [
        WorldEvent::MonkeyPreparing {
            player_id: PlayerId(3),
            skill_id: 86,
            zone: monkey_zone(),
        },
        WorldEvent::MonkeyPreparing {
            player_id: PlayerId(-1),
            skill_id: 86,
            zone: monkey_zone(),
        },
        WorldEvent::MonkeyCastStarted {
            player_id: PlayerId(-28),
            skill_id: 223,
            zone: monkey_zone(),
        },
    ] {
        let update = monkey_update(event);
        let messages = encode_targeted_world_update(&update).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, update.recipients);
        assert_eq!(messages[0].message.command, -45);
        assert_eq!(messages[0].message.payload[0], 6);
    }
}

#[test]
fn monkey_transformation_sends_java_effect_and_appearance_for_every_actor_kind() {
    for player_id in [PlayerId(1), PlayerId(-1), PlayerId(-28)] {
        let update = monkey_update(WorldEvent::MonkeyTransformed {
            player_id,
            skill_id: 223,
            zone: monkey_zone(),
            level: 7,
            duration_ms: 120_000,
            monkey_head: 198,
            head: 198,
            body: 193,
            leg: 194,
        });
        let messages = encode_targeted_world_update(&update).unwrap();
        assert_eq!(messages.len(), 2);
        assert!(
            messages
                .iter()
                .all(|message| message.recipients == update.recipients)
        );
        assert_monkey_effect(&messages[0].message, 6, player_id, 223);
        assert_monkey_appearance(&messages[1].message, player_id, [198, 193, 194], true);
    }
}

#[test]
fn monkey_map_arrival_preserves_visible_overlays_without_replaying_the_cast() {
    let update = monkey_update(WorldEvent::MonkeyAppearanceObserved {
        player_id: PlayerId(3),
        zone: monkey_zone(),
        head: 1221,
        body: 1222,
        leg: 1223,
    });
    let messages = encode_targeted_world_update(&update).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].recipients, update.recipients);
    assert_monkey_appearance(&messages[0].message, PlayerId(3), [1221, 1222, 1223], true);
}

#[test]
fn monkey_reversion_ends_charge_clears_the_monkey_flag_and_restores_original_parts() {
    for player_id in [PlayerId(1), PlayerId(-1), PlayerId(-28)] {
        let update = monkey_update(WorldEvent::MonkeyReverted {
            player_id,
            zone: monkey_zone(),
            selected_skill_id: Some(4),
            monkey_skill_id: Some(223),
            head: 10,
            body: 11,
            leg: 12,
        });
        let messages = encode_targeted_world_update(&update).unwrap();
        assert_eq!(messages.len(), 4);
        assert!(
            messages
                .iter()
                .all(|message| message.recipients == update.recipients)
        );
        assert_monkey_effect(&messages[0].message, 5, player_id, 4);
        assert_monkey_effect(&messages[1].message, 6, player_id, 223);
        assert_eq!(messages[2].message.command, -90);
        let mut reader = messages[2].message.reader();
        assert_eq!(reader.read_i8().unwrap(), -1);
        assert_eq!(reader.read_i32().unwrap(), player_id.0 as i32);
        assert_eq!(reader.remaining(), 0);
        assert_monkey_appearance(&messages[3].message, player_id, [10, 11, 12], false);
    }
}

#[test]
fn monkey_reversion_without_learned_skills_still_restores_the_visible_form() {
    let update = monkey_update(WorldEvent::MonkeyReverted {
        player_id: PlayerId(1),
        zone: monkey_zone(),
        selected_skill_id: None,
        monkey_skill_id: None,
        head: 10,
        body: 11,
        leg: 12,
    });
    let messages = encode_targeted_world_update(&update).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(
        messages[0].message,
        Message::new(-90, vec![255, 0, 0, 0, 1])
    );
    assert_monkey_appearance(&messages[1].message, PlayerId(1), [10, 11, 12], false);
}

#[test]
fn monkey_hp_observation_sends_current_and_max_hp_only_to_observers() {
    let update = monkey_update(WorldEvent::PlayerHpObserved {
        player_id: PlayerId(1),
        zone: monkey_zone(),
        hp: 1_000,
        max_hp: i64::MAX,
    });
    let messages = encode_targeted_world_update(&update).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].recipients, [PlayerId(2)]);
    assert_eq!(messages[0].message.command, -30);
    let mut reader = messages[0].message.reader();
    assert_eq!(reader.read_u8().unwrap(), 14);
    assert_eq!(reader.read_i32().unwrap(), 1);
    assert_eq!(reader.read_i32().unwrap(), 1_000);
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_i32().unwrap(), i32::MAX);
    assert_eq!(reader.remaining(), 0);
}
