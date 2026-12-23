use crate::{
    PlayerCombatAction, PlayerCombatAuthorization, PlayerCombatStateUpdate, World, WorldCommand,
    WorldError, WorldEvent, WorldPlayer, Zone, ZoneKey,
};
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, CombatStats, ManaUseType, MapId, PlayerId, Position,
    SkillSpec, SkillTemplateId, TechniqueBonuses, TechniqueCore, ZoneId,
};
use std::time::Duration;

fn skill(point: u8, cooldown_ms: u64) -> ActiveSkill {
    ActiveSkill::new(
        SkillSpec {
            template_id: SkillTemplateId(19),
            skill_id: 100 + i16::from(point),
            point,
            skill_type: 3,
            damage_percent: 0,
            mana_use: 10,
            mana_use_type: ManaUseType::Fixed,
            cooldown_ms,
        },
        None,
    )
}

fn fixture() -> (World, PlayerCombatAuthorization, ZoneKey) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut world = World::new();
    world.add_zone(Zone::new(key.map_id, key.zone_id)).unwrap();
    world.add_zone(Zone::new(key.map_id, ZoneId(1))).unwrap();
    let mut owner = WorldPlayer::new(
        PlayerId(101),
        Position { x: 500, y: 300 },
        CombatStats {
            hp: 300,
            mp: 1207,
            max_hp: 1003,
            max_mp: 1207,
            attack: 79,
            defense: 7,
            critical_percent: 3,
        },
    );
    owner.session_id = 701;
    owner.learn_skill(skill(1, 1_000));
    owner.selected_skill = Some(SkillTemplateId(19));
    let joined = world
        .execute(WorldCommand::Join {
            player: owner,
            map_id: key.map_id,
            preferred_zone: Some(key.zone_id),
        })
        .unwrap();
    let authorization = joined
        .updates
        .iter()
        .find_map(|update| match &update.event {
            WorldEvent::PlayerJoined { actor, .. } => {
                actor.publication.as_ref()?.capture_combat_authorization()
            }
            _ => None,
        })
        .unwrap();
    world.advance_time(Duration::from_millis(10_000));
    (world, authorization, key)
}

fn use_action(authorization: &PlayerCombatAuthorization) -> PlayerCombatAction {
    authorization
        .authorize(WorldCommand::ExecuteSkillNotFocus {
            player_id: PlayerId(101),
            template_id: SkillTemplateId(19),
            status: 0,
            target_id: None,
            aim: None,
            combat_state: PlayerCombatStateUpdate {
                effects: crate::PlayerCombatEffects::default(),
                stamina: 1_000,
                technique: TechniqueBonuses::default(),
                core: TechniqueCore::None,
                activation_sets: ActivationSetBonuses::default(),
            },
        })
        .unwrap()
}

#[test]
fn skill_use_commit_identifies_retained_selection_and_actual_reselection() {
    for reselect in [false, true] {
        let (mut world, authorization, key) = fixture();
        world
            .execute(WorldCommand::LearnSkill {
                player_id: PlayerId(101),
                skill: skill(2, 1_000),
            })
            .unwrap();
        if reselect {
            world
                .execute(WorldCommand::SelectSkill {
                    player_id: PlayerId(101),
                    template_id: SkillTemplateId(19),
                })
                .unwrap();
        }
        let action = use_action(&authorization);
        world
            .execute(WorldCommand::PlayerCombatAction {
                action: action.clone(),
            })
            .unwrap();
        let committed = action.committed_skill_use().unwrap();
        assert_eq!(committed.template_id, SkillTemplateId(19));
        assert_eq!(committed.learned_clock_updated, reselect);
        assert_eq!(committed.used_at_ms, 10_000);
        let owner = &world.zones[&key].players[&PlayerId(101)];
        assert_eq!(
            owner.selected_active_skill().unwrap().last_used_at_ms,
            Some(10_000)
        );
        assert_eq!(
            owner.skills[&SkillTemplateId(19)].last_used_at_ms,
            reselect.then_some(10_000)
        );
        assert_eq!(owner.combat.mp, 1197);
    }
}

#[test]
fn skill_use_commit_does_not_reuse_previous_commit_for_selection_or_rejection() {
    let (mut world, authorization, key) = fixture();
    let action = use_action(&authorization);
    world
        .execute(WorldCommand::PlayerCombatAction {
            action: action.clone(),
        })
        .unwrap();
    let previous = world.zones[&key].players[&PlayerId(101)]
        .last_skill_use
        .unwrap();
    let selected = authorization
        .authorize(WorldCommand::SelectSkill {
            player_id: PlayerId(101),
            template_id: SkillTemplateId(19),
        })
        .unwrap();
    world
        .execute(WorldCommand::PlayerCombatAction {
            action: selected.clone(),
        })
        .unwrap();
    assert_eq!(selected.committed_skill_use(), None);
    let rejected = use_action(&authorization);
    assert!(matches!(
        world.execute(WorldCommand::PlayerCombatAction {
            action: rejected.clone()
        }),
        Err(WorldError::Combat(nro_domain::CombatError::Cooldown { .. }))
    ));
    assert_eq!(rejected.committed_skill_use(), None);
    let owner = &world.zones[&key].players[&PlayerId(101)];
    assert_eq!(owner.last_skill_use, Some(previous));
    assert_eq!(
        owner.skills[&SkillTemplateId(19)].last_used_at_ms,
        Some(10_000)
    );
    assert_eq!(owner.combat.mp, 1197);
}

#[test]
fn skill_use_commit_recognizes_distinct_commits_at_the_same_tick() {
    let (mut world, authorization, key) = fixture();
    world
        .execute(WorldCommand::LearnSkill {
            player_id: PlayerId(101),
            skill: skill(1, 0),
        })
        .unwrap();
    world
        .execute(WorldCommand::SelectSkill {
            player_id: PlayerId(101),
            template_id: SkillTemplateId(19),
        })
        .unwrap();
    let mut previous = None;
    for expected_mp in [1197, 1187] {
        let action = use_action(&authorization);
        world
            .execute(WorldCommand::PlayerCombatAction {
                action: action.clone(),
            })
            .unwrap();
        let committed = action.committed_skill_use().unwrap();
        assert!(committed.learned_clock_updated);
        assert_eq!(committed.used_at_ms, 10_000);
        let owner = &world.zones[&key].players[&PlayerId(101)];
        let current = owner.last_skill_use.unwrap();
        assert!(
            previous
                .as_ref()
                .is_none_or(
                    |previous: &crate::PlayerSkillUseCommit| previous.sequence != current.sequence
                )
        );
        assert_eq!(
            current.sequence,
            previous.map_or(1, |previous| previous.sequence.wrapping_add(1))
        );
        assert_eq!(owner.combat.mp, expected_mp);
        previous = Some(current);
    }
}

#[test]
fn skill_use_commit_publication_rejects_stale_presence_and_action_replay() {
    let (mut world, authorization, key) = fixture();
    let action = use_action(&authorization);
    world
        .execute(WorldCommand::PlayerCombatAction {
            action: action.clone(),
        })
        .unwrap();
    let committed = action.committed_skill_use();
    assert_eq!(action.publish_if_current(|| 7), Some(7));
    let owner_before = world.zones[&key].players[&PlayerId(101)].clone();
    assert_eq!(
        world.execute(WorldCommand::PlayerCombatAction {
            action: action.clone()
        }),
        Err(WorldError::PlayerNotFound)
    );
    assert_eq!(world.zones[&key].players[&PlayerId(101)], owner_before);
    world
        .execute(WorldCommand::ChangeZone {
            player_id: PlayerId(101),
            zone_id: ZoneId(1),
        })
        .unwrap();
    assert_eq!(
        action.publish_if_current(|| panic!("stale skill-clock projection ran")),
        None::<()>
    );
    assert_eq!(action.committed_skill_use(), committed);
}
