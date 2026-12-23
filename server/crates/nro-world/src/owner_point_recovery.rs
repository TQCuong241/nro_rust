use crate::commands::OwnerPointRecoveryRequest;
use crate::{ActorIdentity, World, WorldError, WorldEvent, WorldResponse, WorldUpdate, ZoneKey};
use nro_domain::PlayerId;

impl World {
    pub(super) fn recover_owner_points(
        &mut self,
        player_id: PlayerId,
        session_id: u64,
        identity: ActorIdentity,
        expected_zone: ZoneKey,
        recovery: OwnerPointRecoveryRequest,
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
        let vitals_recovered = recovery.heal_due && owner.combat.alive();
        let mut combat = owner.combat.clone();
        if vitals_recovered {
            (combat.hp, combat.mp) =
                recovery
                    .rates
                    .recover_vitals(combat.hp, combat.mp, combat.max_hp, combat.max_mp);
            zone.update_player_combat(player_id, combat.clone())?;
        }
        let owner = zone
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if vitals_recovered {
            owner.combat_version = owner.combat_version.wrapping_add(1);
        }
        let stamina_recovered = recovery.stamina_due && owner.stamina < recovery.max_stamina;
        if stamina_recovered {
            owner.stamina += 1;
        }
        let stamina = owner.stamina;
        let combat_version = owner.combat_version;
        let recipients = if zone.map_type == 1 {
            vec![player_id]
        } else {
            zone.recipients()
        };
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
                event: WorldEvent::OwnerPointsRecovered {
                    player_id,
                    zone: key,
                    actor,
                    combat,
                    combat_version,
                    stamina,
                    vitals_recovered,
                    stamina_recovered,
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
    use nro_domain::{CombatStats, MapId, PointRecoveryRates, Position, ZoneId};

    fn fixture(
        map_id: i16,
        map_type: i8,
        managed: bool,
        hp: i64,
        mp: i64,
        stamina: i16,
    ) -> (World, WorldCommand) {
        let key = ZoneKey {
            map_id: MapId(map_id),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        let mut zone = Zone::new(key.map_id, key.zone_id);
        zone.map_type = map_type;
        world.add_zone(zone).unwrap();
        let mut owner = WorldPlayer::new(
            PlayerId(101),
            Position { x: 500, y: 300 },
            CombatStats {
                hp,
                mp,
                max_hp: 1003,
                max_mp: 1207,
                attack: 79,
                defense: 7,
                critical_percent: 3,
            },
        );
        owner.session_id = 701;
        owner.stamina = stamina;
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
        (
            world,
            WorldCommand::RecoverOwnerPoints {
                player_id: PlayerId(101),
                session_id: 701,
                identity,
                zone: key,
                recovery: OwnerPointRecoveryRequest {
                    rates: PointRecoveryRates { hp: 10, mp: 12 },
                    max_stamina: 1000,
                    heal_due: true,
                    stamina_due: true,
                },
            },
        )
    }

    #[test]
    fn owner_recovery_uses_authoritative_vitals_and_preserves_dead_mp() {
        for (hp, mp, stamina, expected) in [
            (300, 700, 998, (310, 712, 999, true, true)),
            (1003, 1207, 998, (1003, 1207, 999, true, true)),
            (0, 173, 998, (0, 173, 999, false, true)),
            (300, 700, 1000, (310, 712, 1000, true, false)),
        ] {
            let (mut world, command) = fixture(0, 0, true, hp, mp, stamina);
            let response = world.execute(command).unwrap();
            let WorldEvent::OwnerPointsRecovered {
                combat,
                stamina,
                vitals_recovered,
                stamina_recovered,
                ..
            } = &response.updates[0].event
            else {
                unreachable!()
            };
            assert_eq!(
                (
                    combat.hp,
                    combat.mp,
                    *stamina,
                    *vitals_recovered,
                    *stamina_recovered
                ),
                expected
            );
        }
    }

    #[test]
    fn owner_recovery_independent_due_flags_leave_the_other_component_unchanged() {
        for (heal_due, stamina_due) in [(false, false), (true, false), (false, true)] {
            let (mut world, mut command) = fixture(0, 0, true, 300, 700, 998);
            let WorldCommand::RecoverOwnerPoints { recovery, .. } = &mut command else {
                unreachable!()
            };
            recovery.heal_due = heal_due;
            recovery.stamina_due = stamina_due;
            let response = world.execute(command).unwrap();
            let WorldEvent::OwnerPointsRecovered {
                combat,
                stamina,
                vitals_recovered,
                stamina_recovered,
                ..
            } = &response.updates[0].event
            else {
                unreachable!()
            };
            assert_eq!(
                (combat.hp, combat.mp, *stamina),
                (
                    if heal_due { 310 } else { 300 },
                    if heal_due { 712 } else { 700 },
                    if stamina_due { 999 } else { 998 }
                )
            );
            assert_eq!(
                (*vitals_recovered, *stamina_recovered),
                (heal_due, stamina_due)
            );
        }
    }

    #[test]
    fn owner_recovery_rejects_unstarted_home_wrong_identity_session_and_zone_without_mutation() {
        for scenario in 0..8 {
            let map_id = match scenario {
                1 => 21,
                2 => 22,
                3 => 23,
                _ => 0,
            };
            let (mut world, mut command) = fixture(map_id, 0, scenario != 0, 300, 700, 998);
            let key = world.location_of(PlayerId(101)).unwrap();
            let before = world.zones[&key].players[&PlayerId(101)].clone();
            let WorldCommand::RecoverOwnerPoints {
                session_id,
                identity,
                zone,
                ..
            } = &mut command
            else {
                unreachable!()
            };
            match scenario {
                4 => *session_id = 702,
                5 => *identity = ActorIdentity::default(),
                6 => zone.zone_id = ZoneId(1),
                7 => zone.map_id = MapId(1),
                _ => {}
            }
            assert!(world.execute(command).is_err());
            let after = &world.zones[&key].players[&PlayerId(101)];
            assert_eq!(
                (&after.combat, after.stamina, after.combat_version),
                (&before.combat, before.stamina, before.combat_version)
            );
        }
    }

    #[test]
    fn owner_recovery_suppresses_real_offline_observers_but_not_regular_map113() {
        for (map_id, map_type) in [(0, 0), (113, 0), (39, 1)] {
            let (mut world, command) = fixture(map_id, map_type, true, 300, 700, 998);
            let key = world.location_of(PlayerId(101)).unwrap();
            let mut peer = WorldPlayer::new(
                PlayerId(102),
                Position { x: 0, y: 0 },
                CombatStats {
                    hp: 650,
                    mp: 700,
                    max_hp: 1003,
                    max_mp: 1207,
                    attack: 79,
                    defense: 7,
                    critical_percent: 3,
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
            let response = world.execute(command).unwrap();
            let update = &response.updates[0];
            let WorldEvent::OwnerPointsRecovered { actor, .. } = &update.event else {
                unreachable!()
            };
            let mut peer = world.zones[&key].players[&PlayerId(102)].actor_context(key);
            assert!(peer.seal_current(PlayerId(102)));
            assert_eq!(update.recipients.contains(&PlayerId(102)), map_type != 1);
            assert_eq!(
                actor
                    .publication
                    .as_ref()
                    .unwrap()
                    .authorizes_recipient(PlayerId(102), 702, &peer),
                map_type != 1
            );
        }
    }
}
