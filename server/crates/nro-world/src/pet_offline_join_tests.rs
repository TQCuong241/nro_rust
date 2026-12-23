use crate::{
    World, WorldCommand, WorldError, WorldEvent, WorldPet, WorldPetSync, WorldPlayer,
    WorldResponse, Zone, ZoneKey,
};
use nro_domain::{
    ActivationSetBonuses, CombatStats, Gender, MapId, PetStatus, PlayerId, Position, ZoneId,
};
use std::time::Duration;

fn fixture(
    master_map: MapId,
    offline: bool,
    gender: Gender,
) -> (World, ZoneKey, ZoneKey, WorldCommand, WorldResponse) {
    let master_key = ZoneKey {
        map_id: master_map,
        zone_id: ZoneId(0),
    };
    let home = ZoneKey {
        map_id: match gender {
            Gender::Earth => MapId(21),
            Gender::Namek => MapId(22),
            Gender::Saiyan => MapId(23),
        },
        zone_id: ZoneId(0),
    };
    let combat = CombatStats {
        hp: 337,
        max_hp: 337,
        mp: 779,
        max_mp: 779,
        attack: 43,
        defense: 3,
        critical_percent: 2,
    };
    let mut master = WorldPlayer::new(PlayerId(101), Position { x: 500, y: 300 }, combat.clone());
    master.session_id = 701;
    master.gender = gender;
    let identity = master.identity.clone();
    let pet = WorldPet::new(
        PlayerId(101),
        MapId(21),
        Position { x: 495, y: 300 },
        PetStatus::Protect,
        WorldPetSync {
            aura: -1,
            combat: combat.clone(),
            name: "disciple".to_owned(),
            gender: 0,
            head: 1,
            body: 2,
            leg: 3,
            level: 7,
            skills: Vec::new(),
            selected_skill: None,
            disciple_charm_active: false,
            wearing_invisibility: false,
            activation_sets: ActivationSetBonuses::default(),
        },
    )
    .unwrap();
    let command = WorldCommand::UpdateOwnerPet {
        player_id: PlayerId(101),
        session_id: 701,
        identity: identity.clone(),
        pet_identity: pet.actor_identity(),
    };
    let mut world = World::new();
    let mut zone = Zone::new(master_map, ZoneId(0));
    zone.map_type = i8::from(offline);
    world.add_zone(zone).unwrap();
    for map in [21, 22, 23] {
        let mut zone = Zone::new(MapId(map), ZoneId(0));
        zone.map_type = 1;
        world.add_zone(zone).unwrap();
    }
    world
        .execute(WorldCommand::Join {
            player: master,
            map_id: master_map,
            preferred_zone: Some(ZoneId(0)),
        })
        .unwrap();
    let observer = WorldPlayer::new(PlayerId(103), Position { x: 0, y: 0 }, combat);
    world
        .execute(WorldCommand::Join {
            player: observer,
            map_id: home.map_id,
            preferred_zone: Some(ZoneId(0)),
        })
        .unwrap();
    world
        .execute(WorldCommand::EnableOwnerPetUpdates {
            player_id: PlayerId(101),
            session_id: 701,
            identity,
        })
        .unwrap();
    let registration = world.execute(WorldCommand::RegisterPet { pet }).unwrap();
    (world, master_key, home, command, registration)
}

fn assert_hidden_registration(
    world: &World,
    master_key: ZoneKey,
    home: ZoneKey,
    response: &WorldResponse,
) {
    assert_eq!(world.pet_zone_of(PlayerId(101)), Some(home));
    assert_eq!(response.location, Some(home));
    assert!(!world.zones[&master_key].pets.contains_key(&PlayerId(101)));
    let pet = &world.zones[&home].pets[&PlayerId(101)];
    assert_eq!(pet.status, PetStatus::Protect);
    assert_eq!(pet.owner_session_id, 701);
    assert_eq!([pet.combat.hp, pet.combat.mp], [337, 779]);
    let joins = response
        .updates
        .iter()
        .filter(|update| matches!(update.event, WorldEvent::PetJoined { .. }))
        .collect::<Vec<_>>();
    assert_eq!(joins.len(), 1);
    assert!(joins[0].recipients.is_empty());
}

#[test]
fn map113_pet_joins_authoritative_master_gender_home_without_presence_packets() {
    for gender in [Gender::Earth, Gender::Namek, Gender::Saiyan] {
        let (world, master_key, home, _, response) = fixture(MapId(113), false, gender);
        assert_hidden_registration(&world, master_key, home, &response);
    }
}

#[test]
fn offline_master_routes_pet_home_without_presence_packets() {
    let (world, master_key, home, _, response) = fixture(MapId(42), true, Gender::Saiyan);
    assert_hidden_registration(&world, master_key, home, &response);
}

#[test]
fn offline_home_pet_uses_owner_snapshot_and_global_ticks_never_move_or_remove_it() {
    let (mut world, _, home, command, _) = fixture(MapId(113), false, Gender::Saiyan);
    assert!(world.advance_time(Duration::from_millis(500)).is_empty());
    world.execute(command.clone()).unwrap();
    assert!(world.zones[&home].pets[&PlayerId(101)].idle);
    assert!(world.advance_time(Duration::from_secs(1)).is_empty());
    assert_eq!(world.zones[&home].pets[&PlayerId(101)].position.x, 495);
    let response = world.execute(command).unwrap();
    let moves = response
        .updates
        .iter()
        .filter(|update| matches!(update.event, WorldEvent::PetMoved { .. }))
        .collect::<Vec<_>>();
    assert_eq!(moves.len(), 1);
    assert!(moves[0].recipients.is_empty());
    assert_eq!(
        world.zones[&home].pets[&PlayerId(101)].position,
        Position { x: 550, y: 300 }
    );
}

#[test]
fn fusion_attachment_publishes_actual_offline_home_actor_zone() {
    let (mut world, master_key, home, _, _) = fixture(MapId(113), false, Gender::Saiyan);
    let pet = world.zones[&home].pets[&PlayerId(101)].clone();
    let combat = world.zones[&master_key].players[&PlayerId(101)]
        .combat
        .clone();
    world
        .execute(WorldCommand::FusePetAndUpdateCombat {
            pet: pet.clone(),
            combat: combat.clone(),
        })
        .unwrap();
    let response = world
        .execute(WorldCommand::AttachPetNearMasterAndUpdateCombat {
            pet,
            combat,
            x_offset: 0,
        })
        .unwrap();
    assert_hidden_registration(&world, master_key, home, &response);
    let observed = response
        .updates
        .iter()
        .find_map(|update| match &update.event {
            WorldEvent::PetStateObserved { zone, actor, .. } => Some((*zone, actor.presence.zone)),
            _ => None,
        })
        .unwrap();
    assert_eq!(observed, (home, Some(home)));
}

#[test]
fn stale_owner_cannot_update_offline_home_pet_or_consume_randomness() {
    let (mut world, _, home, mut command, _) = fixture(MapId(113), false, Gender::Saiyan);
    if let WorldCommand::UpdateOwnerPet { session_id, .. } = &mut command {
        *session_id += 1;
    }
    let before = world.zones[&home].pets[&PlayerId(101)].clone();
    let draws = world.random.draws;
    assert!(matches!(
        world.execute(command),
        Err(WorldError::PetUnavailable)
    ));
    assert_eq!(world.zones[&home].pets[&PlayerId(101)], before);
    assert_eq!(world.random.draws, draws);
}

#[test]
fn private_home_isolates_player_join_move_and_allows_unlimited_solo_residents() {
    let combat = CombatStats {
        hp: 500,
        max_hp: 500,
        mp: 500,
        max_mp: 500,
        attack: 50,
        defense: 5,
        critical_percent: 2,
    };
    let mut world = World::new();
    let mut home = Zone::with_content(MapId(21), ZoneId(0), 1, Vec::new());
    home.map_type = 1;
    world.add_zone(home).unwrap();

    let p1 = WorldPlayer::new(PlayerId(201), Position { x: 200, y: 336 }, combat.clone());
    let p2 = WorldPlayer::new(PlayerId(202), Position { x: 250, y: 336 }, combat);

    let join1 = world
        .execute(WorldCommand::Join {
            player: p1,
            map_id: MapId(21),
            preferred_zone: Some(ZoneId(0)),
        })
        .unwrap();
    assert_eq!(join1.location, Some(ZoneKey { map_id: MapId(21), zone_id: ZoneId(0) }));

    // Even with max_players = 1, a second Earth player joins their own isolated home instance
    // in (21, 0) and neither receives join/move events for the other.
    let join2 = world
        .execute(WorldCommand::Join {
            player: p2,
            map_id: MapId(21),
            preferred_zone: Some(ZoneId(0)),
        })
        .unwrap();
    assert_eq!(join2.location, Some(ZoneKey { map_id: MapId(21), zone_id: ZoneId(0) }));
    for update in &join2.updates {
        assert!(
            !update.recipients.contains(&PlayerId(201)),
            "player 1 must not receive join update from player 2 in home map"
        );
    }

    let moved2 = world
        .execute(WorldCommand::Move {
            player_id: PlayerId(202),
            position: Position { x: 320, y: 336 },
        })
        .unwrap();
    for update in &moved2.updates {
        assert!(
            !update.recipients.contains(&PlayerId(201)),
            "player 1 must not receive move update from player 2 in home map"
        );
    }
}
