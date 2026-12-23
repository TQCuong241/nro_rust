use super::PET_KI_CHAT_COOLDOWN_MS;
use crate::{
    JavaRandom, PetSkillSelection, WorldEvent, WorldPet, WorldPetSync, WorldPlayer, WorldUpdate,
    Zone,
};
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, CombatStats, ManaUseType, MapId, PetStatus, PlayerId,
    Position, SkillSpec, SkillTemplateId, ZoneId,
};

fn fixture(status: PetStatus, owner_managed: bool) -> Zone {
    let combat = CombatStats {
        hp: 100,
        max_hp: 100,
        mp: 100,
        max_mp: 100,
        attack: 10,
        defense: 0,
        critical_percent: 0,
    };
    let mut zone = Zone::new(MapId(0), ZoneId(0));
    let mut master = WorldPlayer::new(PlayerId(1), Position { x: 100, y: 0 }, combat.clone());
    master.owner_pet_updates_active = owner_managed;
    zone.join(master).unwrap();
    zone.join(WorldPlayer::new(
        PlayerId(2),
        Position { x: 110, y: 0 },
        combat.clone(),
    ))
    .unwrap();
    let mut pet = WorldPet::new(
        PlayerId(1),
        MapId(21),
        Position { x: 100, y: 0 },
        status,
        WorldPetSync {
            combat,
            aura: -1,
            name: "disciple".to_owned(),
            gender: 0,
            head: 1,
            body: 2,
            leg: 3,
            level: 1,
            skills: Vec::new(),
            selected_skill: None,
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    pet.combat.mp = 0;
    zone.pets.insert(pet.master_id, pet);
    zone
}

fn tick(
    zone: &mut Zone,
    owner_managed: bool,
    now_ms: u64,
    combat_enabled: bool,
) -> Vec<WorldUpdate> {
    let mut killed = Vec::new();
    let mut updates = zone.update_pets(now_ms, &mut killed, combat_enabled);
    if owner_managed {
        assert!(chats(&updates).is_empty());
        let master = zone.players[&PlayerId(1)].clone();
        updates.extend(zone.update_pet_for_owner(
            &master,
            now_ms,
            &mut killed,
            combat_enabled,
            &mut JavaRandom::new(42),
        ));
    }
    updates
}

fn chats(updates: &[WorldUpdate]) -> Vec<&WorldUpdate> {
    updates
        .iter()
        .filter(|update| matches!(update.event, WorldEvent::PetChat { .. }))
        .collect()
}

#[test]
fn empty_ki_chats_for_all_active_statuses_and_both_update_modes() {
    for owner_managed in [false, true] {
        for status in [PetStatus::Follow, PetStatus::Protect, PetStatus::Attack] {
            let mut zone = fixture(status, owner_managed);
            let updates = tick(&mut zone, owner_managed, 0, false);
            let messages = chats(&updates);
            assert_eq!(messages.len(), 1);
            let mut recipients = messages[0].recipients.clone();
            recipients.sort();
            assert_eq!(recipients, [PlayerId(1), PlayerId(2)]);
            assert!(
                matches!(&messages[0].event, WorldEvent::PetChat { pet_id: PlayerId(-1), zone: key, text }
                if *key == zone.key && text == "S\u{01b0} ph\u{1ee5} \u{01a1}i cho con \u{0111}\u{1ead}u th\u{1ea7}n nh\u{00e9}")
            );
            assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 0);
        }
    }
}

#[test]
fn empty_ki_chat_is_throttled_from_time_zero_without_world_owner_duplicates() {
    for owner_managed in [false, true] {
        let mut zone = fixture(PetStatus::Follow, owner_managed);
        assert_eq!(chats(&tick(&mut zone, owner_managed, 0, false)).len(), 1);
        for now_ms in (1..PET_KI_CHAT_COOLDOWN_MS).step_by(20) {
            assert!(chats(&tick(&mut zone, owner_managed, now_ms, false)).is_empty());
        }
        assert_eq!(
            chats(&tick(
                &mut zone,
                owner_managed,
                PET_KI_CHAT_COOLDOWN_MS,
                false
            ))
            .len(),
            1
        );
        assert!(
            chats(&tick(
                &mut zone,
                owner_managed,
                PET_KI_CHAT_COOLDOWN_MS,
                false
            ))
            .is_empty()
        );
    }
}

#[test]
fn ki_refill_and_snapshot_sync_do_not_reset_the_chat_cooldown() {
    let mut zone = fixture(PetStatus::Follow, false);
    assert_eq!(chats(&tick(&mut zone, false, 0, false)).len(), 1);
    let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
    let mut sync = pet.sync_state();
    sync.combat.mp = 1;
    pet.sync_from(sync, 1).unwrap();
    assert!(chats(&tick(&mut zone, false, 1, false)).is_empty());
    zone.pets.get_mut(&PlayerId(1)).unwrap().combat.mp = 0;
    assert!(chats(&tick(&mut zone, false, 2, false)).is_empty());
    zone.pets.get_mut(&PlayerId(1)).unwrap().combat.mp = 1;
    assert!(chats(&tick(&mut zone, false, PET_KI_CHAT_COOLDOWN_MS, false)).is_empty());
    zone.pets.get_mut(&PlayerId(1)).unwrap().combat.mp = 0;
    assert_eq!(
        chats(&tick(&mut zone, false, PET_KI_CHAT_COOLDOWN_MS + 1, false)).len(),
        1
    );
}

#[test]
fn dead_home_fused_and_disabled_pets_do_not_request_beans() {
    for owner_managed in [false, true] {
        for blocked in 0..8 {
            let mut zone = fixture(PetStatus::Follow, owner_managed);
            if blocked == 0 {
                zone.players.get_mut(&PlayerId(1)).unwrap().combat.hp = 0;
            } else {
                let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
                match blocked {
                    1 => pet.combat.hp = 0,
                    2 => pet.status = PetStatus::GoHome,
                    3 => pet.status = PetStatus::Fusion,
                    4 => pet.sleep_until_ms = Some(1_000),
                    5 => pet.held_until_ms = Some(1_000),
                    6 => pet.blinded_until_ms = Some(1_000),
                    7 => pet.monkey_prepare_until_ms = Some(1_000),
                    _ => unreachable!(),
                }
            }
            assert!(
                chats(&tick(&mut zone, owner_managed, 0, false)).is_empty(),
                "mode={owner_managed} blocked={blocked}"
            );
        }
    }
}

#[test]
fn pet_requests_beans_in_the_same_update_that_spends_its_last_ki() {
    for owner_managed in [false, true] {
        let mut zone = fixture(PetStatus::Follow, owner_managed);
        zone.players
            .get_mut(&PlayerId(1))
            .unwrap()
            .targeting
            .pk_type = crate::PK_ALL;
        zone.players
            .get_mut(&PlayerId(1))
            .unwrap()
            .targeting
            .temporary_enemies
            .insert(PlayerId(2));
        let pet = zone.pets.get_mut(&PlayerId(1)).unwrap();
        pet.combat.mp = 1;
        pet.skills.push(Some(ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(0),
                skill_id: 4,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        )));
        pet.selected_skill = Some(PetSkillSelection {
            slot: 0,
            skill_id: 4,
        });
        let updates = tick(&mut zone, owner_managed, 1_000, true);
        assert!(
            updates
                .iter()
                .any(|update| matches!(update.event, WorldEvent::PetPlayerDamaged { .. }))
        );
        assert_eq!(zone.pets[&PlayerId(1)].combat.mp, 0);
        assert_eq!(chats(&updates).len(), 1);
    }
}
