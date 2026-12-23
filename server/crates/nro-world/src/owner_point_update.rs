use crate::{ActorIdentity, World, WorldError, WorldEvent, WorldResponse, WorldUpdate, ZoneKey};
use nro_domain::{CombatStats, PlayerId};

impl World {
    pub(super) fn refresh_owner_point_stats(
        &mut self,
        player_id: PlayerId,
        session_id: u64,
        identity: ActorIdentity,
        expected_zone: ZoneKey,
        mut combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if key != expected_zone || (21..=23).contains(&key.map_id.0) {
            return Err(WorldError::PlayerNotFound);
        }
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let owner = zone
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if owner.session_id != session_id
            || owner.identity != identity
            || !owner.owner_pet_updates_active
        {
            return Err(WorldError::PlayerNotFound);
        }
        let mut actor = owner.actor_context(key);
        if !actor.seal_current(player_id) {
            return Err(WorldError::PlayerNotFound);
        }
        combat.validate()?;
        combat.hp = owner.combat.hp.clamp(0, combat.max_hp);
        combat.mp = owner.combat.mp.clamp(0, combat.max_mp);
        zone.update_player_combat(player_id, combat.clone())?;
        let recipients = if zone.map_type == 1 {
            vec![player_id]
        } else {
            zone.recipients()
        };
        let owner = zone
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        owner.combat_version = owner.combat_version.wrapping_add(1);
        let combat_version = owner.combat_version;
        let recipient_actors = recipients
            .iter()
            .filter_map(|recipient| {
                Some((*recipient, zone.players.get(recipient)?.actor_context(key)))
            })
            .collect();
        actor.seal(player_id, recipient_actors);
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients,
                event: WorldEvent::OwnerPointsRefreshed {
                    player_id,
                    zone: key,
                    actor,
                    combat,
                    combat_version,
                },
            }],
            location: Some(key),
            ..WorldResponse::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WorldCommand, WorldPlayer, Zone};
    use nro_domain::{MapId, Position, ZoneId};

    fn fixture(map_id: i16, managed: bool) -> (World, WorldCommand) {
        let key = ZoneKey {
            map_id: MapId(map_id),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
        let combat = CombatStats {
            hp: 0,
            max_hp: 1_003,
            mp: 173,
            max_mp: 1_207,
            attack: 79,
            defense: 28,
            critical_percent: 3,
        };
        let mut owner = WorldPlayer::new(PlayerId(101), Position { x: 500, y: 300 }, combat);
        owner.session_id = 701;
        let identity = owner.identity.clone();
        world
            .execute(WorldCommand::Join {
                player: owner,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        if managed {
            world
                .execute(WorldCommand::EnableOwnerPetUpdates {
                    player_id: PlayerId(101),
                    session_id: 701,
                    identity: identity.clone(),
                })
                .unwrap();
        }
        let command = WorldCommand::RefreshOwnerPointStats {
            player_id: PlayerId(101),
            session_id: 701,
            identity,
            zone: key,
            combat: CombatStats {
                hp: 300,
                max_hp: 300,
                mp: 50,
                max_mp: 101,
                attack: 158,
                defense: 28,
                critical_percent: 3,
            },
        };
        (world, command)
    }

    #[test]
    fn owner_point_refresh_preserves_authoritative_dead_vitals_and_clamps_to_new_maximums() {
        let (mut world, command) = fixture(0, true);
        let before = world.zones.values().next().unwrap().players[&PlayerId(101)].combat_version;
        let result = world.execute(command).unwrap();
        let WorldEvent::OwnerPointsRefreshed {
            player_id,
            zone,
            actor,
            combat,
            combat_version,
        } = &result.updates[0].event
        else {
            panic!("owner point observation missing");
        };
        assert_eq!(
            (
                combat.hp,
                combat.mp,
                combat.max_hp,
                combat.max_mp,
                combat.attack
            ),
            (0, 101, 300, 101, 158)
        );
        assert_eq!(*combat_version, before + 1);
        assert!(
            actor
                .publication
                .as_ref()
                .unwrap()
                .authorizes(*player_id, *zone, actor)
        );
    }

    #[test]
    fn owner_point_refresh_rejects_wrong_session_identity_and_zone_without_mutation() {
        for invalid in 0..3 {
            let (mut world, mut command) = fixture(0, true);
            let before = world.zones.values().next().unwrap().players[&PlayerId(101)].clone();
            let WorldCommand::RefreshOwnerPointStats {
                session_id,
                identity,
                zone,
                ..
            } = &mut command
            else {
                unreachable!()
            };
            match invalid {
                0 => *session_id = 702,
                1 => *identity = ActorIdentity::default(),
                _ => zone.zone_id = ZoneId(1),
            }
            assert!(world.execute(command).is_err());
            let owner = world
                .zones
                .values()
                .next()
                .unwrap()
                .players
                .get(&PlayerId(101))
                .unwrap();
            assert_eq!(owner.combat, before.combat);
            assert_eq!(owner.combat_version, before.combat_version);
        }
    }

    #[test]
    fn owner_point_refresh_rejects_home_and_unstarted_owners() {
        for (map, managed) in [(0, false), (21, true), (22, true), (23, true)] {
            let (mut world, command) = fixture(map, managed);
            let before = world.zones.values().next().unwrap().players[&PlayerId(101)].clone();
            assert!(world.execute(command).is_err());
            let owner = world
                .zones
                .values()
                .next()
                .unwrap()
                .players
                .get(&PlayerId(101))
                .unwrap();
            assert_eq!(owner.combat, before.combat);
            assert_eq!(owner.combat_version, before.combat_version);
        }
    }

    #[test]
    fn owner_point_refresh_offline_map_never_authorizes_observer_delivery() {
        let (mut world, command) = fixture(0, true);
        let key = world.location_of(PlayerId(101)).unwrap();
        world.zones.get_mut(&key).unwrap().map_type = 1;
        let mut peer = WorldPlayer::new(
            PlayerId(202),
            Position { x: 520, y: 300 },
            CombatStats {
                hp: 100,
                max_hp: 100,
                mp: 100,
                max_mp: 100,
                attack: 1,
                defense: 0,
                critical_percent: 0,
            },
        );
        peer.session_id = 702;
        world
            .execute(WorldCommand::Join {
                player: peer,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        let result = world.execute(command).unwrap();
        assert_eq!(result.updates[0].recipients, [PlayerId(101)]);
        let WorldEvent::OwnerPointsRefreshed { actor, .. } = &result.updates[0].event else {
            unreachable!()
        };
        let peer = world.zones[&key].players[&PlayerId(202)].actor_context(key);
        assert!(!actor.publication.as_ref().unwrap().authorizes_recipient(
            PlayerId(202),
            702,
            &peer
        ));
    }
}
