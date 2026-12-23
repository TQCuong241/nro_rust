use super::*;
use crate::{
    mob::{MobAnimation, tick_mobs},
    state::{MobTemplate, RemotePlayer, T_TOP},
};
use nro_protocol::MessageWriter;

fn fixture() -> GameState {
    let mut state = GameState::new("summon-test".into(), 14445);
    state.player.id = 90001;
    state.player.x = 240;
    state.player.y = 240;
    state.player.dir = 1;
    state.player.hp = 1000;
    state.player.max_hp = 1000;
    state.map.tmw = 40;
    state.map.tmh = 20;
    state.map.types = vec![0; 800];
    state.map.types[400..440].fill(T_TOP);
    state.remote_players.insert(
        90002,
        RemotePlayer {
            id: 90002,
            x: 300,
            y: 240,
            hp: 1000,
            max_hp: 1000,
            dir: -1,
            ..Default::default()
        },
    );
    state.mob_templates.push(MobTemplate {
        id: 10,
        mob_type: 1,
        speed: 2,
        range_move: 120,
        ..Default::default()
    });
    state.mob_visuals.insert(10, MobAnimation::original(10));
    state.map.mobs.push(MobEntity {
        index: 0,
        x: 300,
        y: 240,
        x_first: 300,
        y_first: 240,
        hp: 1000,
        max_hp: 1000,
        status: 5,
        conditions: crate::state::MobConditions {
            immobile: true,
            ..Default::default()
        },
        ..Default::default()
    });
    state
}

fn packet(action: u8, id: i32, fields: impl FnOnce(&mut MessageWriter)) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(action);
    writer.write_i32(id);
    fields(&mut writer);
    writer.into_message(-95)
}

fn spawn(state: &mut GameState, owner: i32) {
    handle_packet(
        state,
        &packet(0, owner, |writer| {
            writer.write_i16(10);
            writer.write_i64(500);
        }),
    )
    .unwrap();
}

#[test]
fn egg_cast_uses_its_shortcut_and_accepts_both_server_stat_widths() {
    use nro_domain::{MapId, PlayerId, ZoneId};
    use nro_world::{WorldEvent, WorldUpdate, ZoneKey};

    let mut state = fixture();
    state.player.stamina = 100;
    state.player.mp = 90;
    state.player.skills.push(crate::state::LearnedSkill {
        template_id: 12,
        skill_id: 85,
        cooldown_ms: 12_000,
        mana_use: 80,
        ..Default::default()
    });
    let (mut net, packets) = crate::network::NetworkSession::recording();
    crate::gameplay::select_skill_shortcut(&mut state, &mut net, 0);
    assert_eq!(packets.try_recv().unwrap(), crate::protocol::build_select_skill(12));
    assert!(matches!(
        nro_services::decode_request(packets.try_recv().unwrap()).unwrap(),
        nro_services::ClientRequest::SkillNotFocus { status: 8, skill_id: 12, .. }
    ));
    assert_eq!(state.player.mp, 90);
    assert!(state.player.skills[0].last_used.is_none());
    crate::gameplay::select_skill_shortcut(&mut state, &mut net, 0);
    assert!(packets.try_recv().is_err());
    let mut writer = MessageWriter::new();
    writer.write_i16(85);
    writer.write_i32(3_000);
    crate::special_skills::handle_cooldown(&mut state, &writer.into_message(-94)).unwrap();
    assert!(state.player.skills[0].last_used.unwrap().elapsed() >= std::time::Duration::from_secs(9));
    assert_eq!(state.player.mp, 90);
    assert!(state.player.visuals.pending_egg_cast.is_none());
    assert_eq!(state.info_toasts.back().unwrap().0, "Đẻ trứng hồi sau 0:03");
    crate::gameplay::select_skill_shortcut(&mut state, &mut net, 0);
    assert!(packets.try_recv().is_err());

    let owner = PlayerId(i64::from(state.player.id));
    let zone = ZoneKey { map_id: MapId(0), zone_id: ZoneId(0) };
    let event = |event| {
        nro_services::encode_targeted_world_update(&WorldUpdate { recipients: vec![owner], event })
            .unwrap()
            .remove(0)
            .message
    };
    let hp = 5_000_000_000;
    let spawn = event(WorldEvent::EggMinionSpawned { owner_id: owner, zone, template_id: 10, hp });
    let hit = event(WorldEvent::EggMinionAttackedMob {
        owner_id: owner, zone, mob_index: 0, mob_hp: 700, damage: 300,
    });
    state.player.skills[0].last_used = None;
    crate::gameplay::select_skill_shortcut(&mut state, &mut net, 0);
    assert!(state.player.visuals.pending_egg_cast.is_some());
    assert!(state.player.skills[0].last_used.is_none());
    for (spawn, hit, expected_hp) in [
        (spawn.clone(), hit.clone(), i64::from(i32::MAX)),
        (spawn.with_wide_stats(), hit.with_wide_stats(), hp),
    ] {
        handle_packet(&mut state, &spawn).unwrap();
        assert_eq!(state.summoned_mobs[&state.player.id].mob.hp, expected_hp);
        handle_packet(&mut state, &hit).unwrap();
        assert_eq!(state.map.mobs[0].hp, 700);
    }
    assert!(state.player.visuals.pending_egg_cast.is_none());
    assert!(state.player.skills[0].last_used.is_some());
}

#[test]
fn summon_uses_full_character_id_and_never_collides_with_map_mob_zero() {
    let mut state = fixture();
    spawn(&mut state, 90001);
    spawn(&mut state, 90002);
    assert_eq!(state.summoned_mobs.len(), 2);
    assert_eq!(state.map.mobs.len(), 1);
    assert_eq!(
        (
            state.summoned_mobs[&90001].mob.x,
            state.summoned_mobs[&90001].mob.y
        ),
        (280, 240)
    );
    assert_eq!(
        (
            state.summoned_mobs[&90002].mob.x,
            state.summoned_mobs[&90002].mob.y
        ),
        (300, 240)
    );
    assert_eq!(state.summoned_mobs[&90001].birth_ticks, 30);
    assert_eq!(state.world_effects[0].id, 18);
}

#[test]
fn summon_follows_using_integer_quarters_after_source_birth_delay() {
    let mut state = fixture();
    spawn(&mut state, 90001);
    let mut summon = state.summoned_mobs.remove(&90001).unwrap();
    for _ in 0..29 {
        follow(&state, 90001, &mut summon);
    }
    assert_eq!((summon.mob.x, summon.mob.y), (280, 240));
    follow(&state, 90001, &mut summon);
    assert_eq!((summon.mob.x_first, summon.mob.y_first), (210, 180));
    assert_eq!((summon.mob.x, summon.mob.y), (263, 225));
}

#[test]
fn summon_melee_delays_damage_to_attack_pose_and_applies_authoritative_hp_once() {
    let mut state = fixture();
    spawn(&mut state, 90001);
    handle_packet(
        &mut state,
        &packet(2, 90001, |writer| {
            writer.write_i32(90002);
            writer.write_i64(100);
            writer.write_i64(850);
        }),
    )
    .unwrap();
    assert_eq!(state.remote_players[&90002].hp, 1000);
    for index in 0..20 {
        state.simulation_tick = index;
        tick_mobs(&mut state);
    }
    assert_eq!(state.remote_players[&90002].hp, 850);
    assert!(state.summoned_mobs[&90001].pending_hp.is_none());
    assert_eq!(state.map.mobs.len(), 1);
}

#[test]
fn summon_mob_hit_keeps_server_hp_and_plays_the_target_injury() {
    let mut state = fixture();
    spawn(&mut state, 90001);
    handle_packet(
        &mut state,
        &packet(3, 90001, |writer| {
            writer.write_i32(0);
            writer.write_i64(900);
            writer.write_i64(100);
        }),
    )
    .unwrap();
    assert_eq!(state.map.mobs[0].hp, 900);
    for index in 0..4 {
        state.simulation_tick = index;
        tick_mobs(&mut state);
    }
    assert_eq!(state.map.mobs[0].hp, 900);
    assert!(!state.fly_texts.is_empty());
    assert_eq!(state.summoned_mobs[&90001].mob.target_mob_index, Some(0));
}

#[test]
fn summon_die_and_remove_are_separate_and_map_cleanup_clears_both() {
    let mut state = fixture();
    spawn(&mut state, 90001);
    spawn(&mut state, 90002);
    handle_packet(&mut state, &packet(6, 90001, |_| {})).unwrap();
    assert_eq!(state.summoned_mobs[&90001].mob.status, 1);
    handle_packet(&mut state, &packet(7, 90002, |_| {})).unwrap();
    assert!(state.summoned_mobs.contains_key(&90001));
    assert!(!state.summoned_mobs.contains_key(&90002));
    state.clear_combat_entities();
    assert!(state.summoned_mobs.is_empty());
    assert_eq!(state.map.mobs.len(), 1);
}

#[test]
fn truncated_spawn_never_inserts_partial_summons_and_empty_action_four_is_valid() {
    let mut state = fixture();
    let packet = packet(0, 90001, |writer| {
        writer.write_i16(10);
        writer.write_i64(500);
    });
    for size in 0..packet.payload.len() {
        // A 4-byte HP field is a complete packet for a legacy session.
        if size == packet.payload.len() - 4 {
            continue;
        }
        assert!(
            handle_packet(
                &mut state,
                &Message::new(-95, packet.payload[..size].to_vec())
            )
            .is_err()
        );
        assert!(state.summoned_mobs.is_empty());
    }
    handle_packet(&mut state, &Message::new(-95, vec![4])).unwrap();
}

#[test]
fn summoned_ranged_hit_carries_authoritative_hp_on_the_projectile() {
    let mut state = fixture();
    spawn(&mut state, 90001);
    state.remote_players.get_mut(&90002).unwrap().x = 600;
    state.darts_info = vec![crate::assets::DartInfo {
        n_update: 2,
        va: 1024,
        tail: vec![0; 5],
        ..Default::default()
    }];
    state.mob_templates[0].dart_type = 0;
    handle_packet(
        &mut state,
        &packet(2, 90001, |writer| {
            writer.write_i32(90002);
            writer.write_i64(100);
            writer.write_i64(850);
        }),
    )
    .unwrap();
    for index in 0..4 {
        state.simulation_tick = index;
        tick_mobs(&mut state);
    }
    assert_eq!(state.darts.len(), 1);
    assert_eq!(state.darts[0].authoritative_hp, Some((90002, 850)));
    assert!(state.summoned_mobs[&90001].pending_hp.is_none());
    state.summoned_mobs.get_mut(&90001).unwrap().pending_hp = Some((90002, 700));
    let (mut net, _packets) = crate::network::NetworkSession::recording();
    for _ in 0..100 {
        crate::combat_runtime::tick_projectiles(&mut state, &mut net);
    }
    assert!(state.darts.is_empty());
    assert_eq!(state.remote_players[&90002].hp, 850);
    assert_eq!(state.summoned_mobs[&90001].pending_hp, Some((90002, 700)));
}

#[test]
fn summoned_mob_targets_another_summon_without_truncating_its_owner_id() {
    let mut state = fixture();
    spawn(&mut state, 90001);
    spawn(&mut state, 90002);
    handle_packet(
        &mut state,
        &packet(3, 90001, |writer| {
            writer.write_i32(90002);
            writer.write_i64(400);
            writer.write_i64(100);
        }),
    )
    .unwrap();
    assert_eq!(
        state.summoned_mobs[&90001].mob.target_summon_id,
        Some(90002)
    );
    assert_eq!(state.summoned_mobs[&90001].mob.target_mob_index, None);
    assert_eq!(state.summoned_mobs[&90002].mob.hp, 400);
    assert_eq!(state.map.mobs[0].hp, 1000);
    for _ in 0..4 {
        tick_mobs(&mut state);
    }
    assert_eq!(state.summoned_mobs[&90002].mob.status, 7);
    assert_eq!(state.remote_players[&90002].hp, 1000);
}

#[test]
fn character_attack_on_summon_keeps_native_projectiles_and_never_sends_u8_target() {
    let mut state = fixture();
    spawn(&mut state, 90002);
    let mut assets = crate::assets::AssetStore::discover(2);
    state.skills = std::mem::take(&mut assets.skills);
    state.darts_info = std::mem::take(&mut assets.darts);
    state.arrows_info = std::mem::take(&mut assets.arrows);
    handle_packet(
        &mut state,
        &packet(5, 90001, |writer| {
            writer.write_u8(7);
            writer.write_i32(90002);
            writer.write_i64(100);
            writer.write_i64(400);
        }),
    )
    .unwrap();
    assert_eq!(
        state.player.attack_state.as_ref().unwrap().target_summon_id,
        Some(90002)
    );
    assert_eq!(state.summoned_mobs[&90002].mob.hp, 400);
    let (mut net, packets) = crate::network::NetworkSession::recording();
    let mut spawned = false;
    for _ in 0..100 {
        crate::combat_runtime::tick(&mut state, &mut net);
        spawned |= state
            .darts
            .iter()
            .any(|dart| dart.target_summon_id == Some(90002))
            || state
                .arrows
                .iter()
                .any(|arrow| arrow.target_summon_id == Some(90002));
    }
    assert!(spawned);
    assert!(state.player.attack_state.is_none());
    assert!(
        packets
            .try_iter()
            .all(|packet| packet.command != 54 && packet.command != -60)
    );
    assert_eq!(state.map.mobs[0].hp, 1000);
    assert_eq!(state.remote_players[&90002].hp, 1000);
}
