use crate::{ActorIdentity, World, WorldError, WorldEvent, WorldResponse, WorldUpdate, ZoneKey};
use nro_domain::{PlayerId, PointRecoveryRates};

impl World {
    pub(super) fn begin_charging_skill(
        &mut self,
        player_id: PlayerId,
        session_id: u64,
        identity: ActorIdentity,
        expected_zone: ZoneKey,
        now_ms: u64,
    ) -> Result<WorldResponse, WorldError> {
        if let Err(error) = self.validate_skill_channel(player_id) {
            if !matches!(error, WorldError::PlayerDead(_)) {
                return Err(error);
            }
        }
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if key != expected_zone {
            return Err(WorldError::PlayerNotFound);
        }
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let owner = zone
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if owner.session_id != session_id || owner.identity != identity {
            return Err(WorldError::PlayerNotFound);
        }
        let mut actor = owner.actor_context(key);
        if !actor.seal_current(player_id) {
            return Err(WorldError::PlayerNotFound);
        }
        let template_id = nro_domain::SKILL_TAI_TAO_NANG_LUONG;
        let selected = owner.selected_active_skill()?;
        if selected.spec.template_id != template_id {
            return Err(WorldError::SkillNotSelected);
        }
        let remaining_ms = selected.cooldown_remaining_ms(now_ms);
        if remaining_ms != 0 {
            return Err(nro_domain::CombatError::Cooldown { remaining_ms }.into());
        }
        let learned = owner
            .skills
            .get(&template_id)
            .filter(|skill| skill.spec.point > 0)
            .ok_or(WorldError::SkillNotLearned(template_id))?;
        let learned_point = learned.spec.point;
        let skill_id = learned.spec.skill_id;
        let learned_clock_updated = std::ptr::eq(selected, learned);
        let used_at_ms = now_ms.saturating_sub(1);
        owner.commit_skill_use(template_id, used_at_ms, 0)?;
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![player_id],
                event: WorldEvent::ChargingSkillUsed {
                    player_id,
                    learned_point,
                    skill_id,
                    learned_clock_updated,
                    used_at_ms,
                },
            }],
            location: Some(key),
            ..WorldResponse::default()
        })
    }

    pub(super) fn recover_charging_points(
        &mut self,
        player_id: PlayerId,
        session_id: u64,
        identity: ActorIdentity,
        expected_zone: ZoneKey,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if key != expected_zone {
            return Err(WorldError::PlayerNotFound);
        }
        let zone = self.zones.get(&key).ok_or(WorldError::ZoneNotFound)?;
        let owner = zone
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if owner.session_id != session_id || owner.identity != identity {
            return Err(WorldError::PlayerNotFound);
        }
        self.validate_skill_channel(player_id)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let owner = zone
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let mut actor = owner.actor_context(key);
        if !actor.seal_current(player_id) {
            return Err(WorldError::PlayerNotFound);
        }
        let selected_skill = owner.selected_active_skill()?;
        let percent = i64::from(selected_skill.spec.point) + 3;
        let before = owner.combat.clone();
        let mut combat = before.clone();
        if before.hp < before.max_hp || before.mp < before.max_mp {
            let rates = PointRecoveryRates {
                hp: (before.max_hp / 100).saturating_mul(percent),
                mp: (before.max_mp / 100).saturating_mul(percent),
            };
            (combat.hp, combat.mp) =
                rates.recover_vitals(before.hp, before.mp, before.max_hp, before.max_mp);
            zone.update_player_combat(player_id, combat.clone())?;
            let owner = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            owner.combat_version = owner.combat_version.wrapping_add(1);
        }
        let combat_version = zone.players[&player_id].combat_version;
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
                event: WorldEvent::ChargingPointsRecovered {
                    player_id,
                    zone: key,
                    actor,
                    before,
                    combat,
                    combat_version,
                    charge_percent: percent,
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
    use nro_domain::{
        ActiveSkill, CombatStats, ManaUseType, MapId, Position, SkillSpec, SkillTemplateId, ZoneId,
    };

    fn charge_skill(template_id: i16, point: u8) -> ActiveSkill {
        ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(template_id),
                skill_id: 56,
                point,
                skill_type: 2,
                damage_percent: 0,
                mana_use: 0,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        )
    }

    fn fixture(hp: i64, mp: i64) -> (World, WorldCommand) {
        let key = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let mut world = World::new();
        world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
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
        owner.combat_version = 0;
        owner.stamina = 998;
        owner.learn_skill(charge_skill(8, 1));
        owner.selected_skill = Some(SkillTemplateId(8));
        let identity = owner.identity.clone();
        world
            .execute(WorldCommand::Join {
                player: owner,
                map_id: key.map_id,
                preferred_zone: Some(key.zone_id),
            })
            .unwrap();
        (
            world,
            WorldCommand::RecoverChargingPoints {
                player_id: PlayerId(101),
                session_id: 701,
                identity,
                zone: key,
            },
        )
    }

    #[test]
    fn charge_uses_current_authoritative_vitals_and_skips_already_full_without_changing_stamina() {
        for (hp, mp, expected) in [
            (600, 700, (640, 748)),
            (40, 700, (80, 748)),
            (300, 173, (340, 221)),
            (1002, 1206, (1003, 1207)),
            (1003, 1207, (1003, 1207)),
        ] {
            let (mut world, command) = fixture(hp, mp);
            let response = world.execute(command).unwrap();
            let WorldEvent::ChargingPointsRecovered {
                before,
                combat,
                combat_version,
                zone,
                actor,
                ..
            } = &response.updates[0].event
            else {
                unreachable!()
            };
            assert_eq!((before.hp, before.mp), (hp, mp));
            assert_eq!((combat.hp, combat.mp), expected);
            assert_eq!(*combat_version, u64::from((hp, mp) != (1003, 1207)));
            assert_eq!(world.zones[zone].players[&PlayerId(101)].stamina, 998);
            assert!(
                actor
                    .publication
                    .as_ref()
                    .unwrap()
                    .authorizes(PlayerId(101), *zone, actor)
            );
        }
    }

    #[test]
    fn charge_rejects_wrong_session_identity_and_zone_without_combat_mutation() {
        for scenario in 0..4 {
            let (mut world, mut command) = fixture(300, 700);
            let key = world.location_of(PlayerId(101)).unwrap();
            let before = world.zones[&key].players[&PlayerId(101)].clone();
            let WorldCommand::RecoverChargingPoints {
                session_id,
                identity,
                zone,
                ..
            } = &mut command
            else {
                unreachable!()
            };
            match scenario {
                0 => *session_id = 702,
                1 => *identity = ActorIdentity::default(),
                2 => zone.zone_id = ZoneId(1),
                _ => zone.map_id = MapId(1),
            }
            assert!(world.execute(command).is_err());
            let after = &world.zones[&key].players[&PlayerId(101)];
            assert_eq!(
                (&after.combat, after.combat_version, after.stamina),
                (&before.combat, before.combat_version, before.stamina)
            );
        }
    }

    #[test]
    fn charge_rejects_dead_or_disabled_combat_without_recovery() {
        for disabled in [false, true] {
            let (mut world, command) = fixture(if disabled { 300 } else { 0 }, 173);
            let key = world.location_of(PlayerId(101)).unwrap();
            let before = world.zones[&key].players[&PlayerId(101)].clone();
            world.combat_enabled = !disabled;
            let error = world.execute(command).unwrap_err();
            assert_eq!(
                error,
                if disabled {
                    WorldError::CombatDisabled
                } else {
                    WorldError::PlayerDead(PlayerId(101))
                }
            );
            let after = &world.zones[&key].players[&PlayerId(101)];
            assert_eq!(
                (&after.combat, after.combat_version, after.stamina),
                (&before.combat, before.combat_version, before.stamina)
            );
        }
    }

    #[test]
    fn charge_uses_current_authoritative_selected_skill_level_and_template() {
        for (template_id, point, percent, expected) in
            [(8, 7, 10, (400, 820)), (0, 3, 6, (360, 772))]
        {
            let (mut world, command) = fixture(300, 700);
            world
                .execute(WorldCommand::LearnSkill {
                    player_id: PlayerId(101),
                    skill: charge_skill(template_id, point),
                })
                .unwrap();
            world
                .execute(WorldCommand::SelectSkill {
                    player_id: PlayerId(101),
                    template_id: SkillTemplateId(template_id),
                })
                .unwrap();
            let response = world.execute(command).unwrap();
            let WorldEvent::ChargingPointsRecovered {
                charge_percent,
                before,
                combat,
                ..
            } = &response.updates[0].event
            else {
                unreachable!()
            };
            assert_eq!(*charge_percent, percent);
            assert_eq!((before.hp, before.mp), (300, 700));
            assert_eq!((combat.hp, combat.mp), expected);
        }
    }

    #[test]
    fn charge_rejects_missing_current_selected_skill_without_vitals_mutation() {
        for missing_selection in [true, false] {
            let (mut world, command) = fixture(300, 700);
            let key = world.location_of(PlayerId(101)).unwrap();
            let owner = world
                .zones
                .get_mut(&key)
                .unwrap()
                .players
                .get_mut(&PlayerId(101))
                .unwrap();
            let before = (owner.combat.clone(), owner.combat_version, owner.stamina);
            if missing_selection {
                owner.selected_skill = None;
            } else {
                owner.skills.clear();
            }
            let error = world.execute(command).unwrap_err();
            assert_eq!(
                error,
                if missing_selection {
                    WorldError::SkillNotSelected
                } else {
                    WorldError::SkillNotLearned(SkillTemplateId(8))
                }
            );
            let after = &world.zones[&key].players[&PlayerId(101)];
            assert_eq!(
                (after.combat.clone(), after.combat_version, after.stamina),
                before
            );
        }
    }

    #[test]
    fn charge_retains_selected_reference_after_upgrade_until_explicit_reselection() {
        for (reselect, percent, expected) in [(false, 4, (340, 748)), (true, 5, (350, 760))] {
            let (mut world, command) = fixture(300, 700);
            let mut upgraded = charge_skill(8, 2);
            upgraded.spec.skill_id = 57;
            world
                .execute(WorldCommand::LearnSkill {
                    player_id: PlayerId(101),
                    skill: upgraded,
                })
                .unwrap();
            if reselect {
                world
                    .execute(WorldCommand::SelectSkill {
                        player_id: PlayerId(101),
                        template_id: SkillTemplateId(8),
                    })
                    .unwrap();
            }
            let response = world.execute(command).unwrap();
            let WorldEvent::ChargingPointsRecovered {
                charge_percent,
                before,
                combat,
                ..
            } = &response.updates[0].event
            else {
                unreachable!()
            };
            assert_eq!(*charge_percent, percent);
            assert_eq!((before.hp, before.mp), (300, 700));
            assert_eq!((combat.hp, combat.mp), expected);
            let key = world.location_of(PlayerId(101)).unwrap();
            assert_eq!(
                world.zones[&key].players[&PlayerId(101)].skills[&SkillTemplateId(8)]
                    .spec
                    .point,
                2
            );
        }
    }

    #[test]
    fn selected_reference_preserves_full_spec_and_independent_use_clock_until_reselected() {
        let (mut world, _) = fixture(300, 700);
        let key = world.location_of(PlayerId(101)).unwrap();
        let owner = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(101))
            .unwrap();
        let original = owner.selected_active_skill().unwrap().clone();
        let mut replacement = charge_skill(8, 2);
        replacement.spec.skill_id = 57;
        replacement.spec.damage_percent = 150;
        replacement.spec.mana_use = 40;
        replacement.spec.cooldown_ms = 20_000;
        let new_spec = replacement.spec.clone();
        owner.learn_skill(replacement);
        assert_eq!(owner.selected_active_skill().unwrap(), &original);
        assert_eq!(owner.skills[&SkillTemplateId(8)].spec, new_spec);
        owner
            .commit_skill_use(SkillTemplateId(8), 123_000, 0)
            .unwrap();
        assert_eq!(
            owner.selected_active_skill().unwrap().last_used_at_ms,
            Some(123_000)
        );
        assert_eq!(owner.skills[&SkillTemplateId(8)].last_used_at_ms, None);
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(101),
                template_id: SkillTemplateId(8),
            })
            .unwrap();
        let selected = world.zones[&key].players[&PlayerId(101)]
            .selected_active_skill()
            .unwrap();
        assert_eq!(selected.spec, new_spec);
        assert_eq!(selected.last_used_at_ms, None);
    }

    #[test]
    fn selected_reference_survives_repeated_replacements_without_affecting_other_templates() {
        let (mut world, _) = fixture(300, 700);
        let key = world.location_of(PlayerId(101)).unwrap();
        let owner = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(101))
            .unwrap();
        owner.learn_skill(charge_skill(8, 2));
        owner.learn_skill(charge_skill(0, 7));
        owner.learn_skill(charge_skill(8, 3));
        assert_eq!(owner.selected_active_skill().unwrap().spec.point, 1);
        assert_eq!(
            owner.skill_for_use(SkillTemplateId(0)).unwrap().spec.point,
            7
        );
        assert_eq!(owner.skills[&SkillTemplateId(8)].spec.point, 3);
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(101),
                template_id: SkillTemplateId(0),
            })
            .unwrap();
        assert_eq!(
            world.zones[&key].players[&PlayerId(101)]
                .selected_active_skill()
                .unwrap()
                .spec
                .point,
            7
        );
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(101),
                template_id: SkillTemplateId(8),
            })
            .unwrap();
        let owner = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(101))
            .unwrap();
        assert_eq!(owner.selected_active_skill().unwrap().spec.point, 3);
        owner.learn_skill(charge_skill(8, 4));
        assert_eq!(owner.selected_active_skill().unwrap().spec.point, 3);
        assert_eq!(owner.skills[&SkillTemplateId(8)].spec.point, 4);
    }

    fn begin_command(world: &World, now_ms: u64) -> WorldCommand {
        let key = world.location_of(PlayerId(101)).unwrap();
        let owner = &world.zones[&key].players[&PlayerId(101)];
        WorldCommand::BeginChargingSkill {
            player_id: PlayerId(101),
            session_id: owner.session_id,
            identity: owner.identity.clone(),
            zone: key,
            now_ms,
        }
    }

    #[test]
    fn charge_start_retains_selected_cooldown_and_use_clock_until_explicit_reselection() {
        let (mut world, _) = fixture(300, 700);
        let key = world.location_of(PlayerId(101)).unwrap();
        let owner = world
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(101))
            .unwrap();
        let original = owner.skills.get_mut(&SkillTemplateId(8)).unwrap();
        original.spec.cooldown_ms = 55_000;
        original.last_used_at_ms = Some(10_000);
        let mut replacement = charge_skill(8, 2);
        replacement.spec.skill_id = 57;
        replacement.spec.cooldown_ms = 50_000;
        owner.learn_skill(replacement);
        assert_eq!(
            world.execute(begin_command(&world, 64_949)),
            Err(nro_domain::CombatError::Cooldown { remaining_ms: 1 }.into())
        );
        let response = world.execute(begin_command(&world, 64_950)).unwrap();
        assert!(matches!(
            response.updates[0].event,
            WorldEvent::ChargingSkillUsed {
                learned_point: 2,
                skill_id: 57,
                learned_clock_updated: false,
                used_at_ms: 64_949,
                ..
            }
        ));
        let owner = &world.zones[&key].players[&PlayerId(101)];
        assert_eq!(
            owner.selected_active_skill().unwrap().last_used_at_ms,
            Some(64_949)
        );
        assert_eq!(owner.skills[&SkillTemplateId(8)].last_used_at_ms, None);
        assert_eq!(
            (owner.combat.hp, owner.combat.mp, owner.stamina),
            (300, 700, 998)
        );
        assert_eq!(
            world.execute(begin_command(&world, 64_950)),
            Err(nro_domain::CombatError::Cooldown {
                remaining_ms: 54_949
            }
            .into())
        );
        world
            .execute(WorldCommand::SelectSkill {
                player_id: PlayerId(101),
                template_id: SkillTemplateId(8),
            })
            .unwrap();
        let response = world.execute(begin_command(&world, 64_950)).unwrap();
        assert!(matches!(
            response.updates[0].event,
            WorldEvent::ChargingSkillUsed {
                learned_point: 2,
                skill_id: 57,
                learned_clock_updated: true,
                used_at_ms: 64_949,
                ..
            }
        ));
        assert_eq!(
            world.zones[&key].players[&PlayerId(101)].skills[&SkillTemplateId(8)].last_used_at_ms,
            Some(64_949)
        );
    }

    #[test]
    fn charge_start_rejects_wrong_session_and_zone_without_changing_the_skill_clock() {
        for wrong_zone in [false, true] {
            let (mut world, _) = fixture(300, 700);
            let mut command = begin_command(&world, 60_000);
            let WorldCommand::BeginChargingSkill {
                session_id, zone, ..
            } = &mut command
            else {
                unreachable!()
            };
            if wrong_zone {
                zone.zone_id = ZoneId(1);
            } else {
                *session_id += 1;
            }
            assert_eq!(world.execute(command), Err(WorldError::PlayerNotFound));
            let key = world.location_of(PlayerId(101)).unwrap();
            let owner = &world.zones[&key].players[&PlayerId(101)];
            assert_eq!(owner.selected_active_skill().unwrap().last_used_at_ms, None);
            assert_eq!(
                (owner.combat.hp, owner.combat.mp, owner.stamina),
                (300, 700, 998)
            );
        }
    }

    #[test]
    fn charge_start_preserves_dead_start_policy_but_rejects_control_and_disabled_combat() {
        let (mut dead, _) = fixture(0, 700);
        assert!(dead.execute(begin_command(&dead, 60_000)).is_ok());
        let (mut disabled, _) = fixture(300, 700);
        disabled.set_combat_enabled(false);
        assert_eq!(
            disabled.execute(begin_command(&disabled, 60_000)),
            Err(WorldError::CombatDisabled)
        );
        let (mut controlled, _) = fixture(300, 700);
        let key = controlled.location_of(PlayerId(101)).unwrap();
        controlled
            .zones
            .get_mut(&key)
            .unwrap()
            .players
            .get_mut(&PlayerId(101))
            .unwrap()
            .sleep_until_ms = Some(1_000);
        assert_eq!(
            controlled.execute(begin_command(&controlled, 60_000)),
            Err(WorldError::PlayerStunned)
        );
        assert_eq!(
            controlled.zones[&key].players[&PlayerId(101)]
                .selected_active_skill()
                .unwrap()
                .last_used_at_ms,
            None
        );
    }
}
