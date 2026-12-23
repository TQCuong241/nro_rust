#[test]
fn committed_skill_clock_rejects_missing_commit_and_changed_runtime_binding() {
    use nro_domain::{Gender, LearnedSkill, SkillTemplateId, ZoneId};
    use nro_world::WorldCommand;

    for transition in ["selection-only", "actual-upgrade", "owner-rejoin", "zone-roundtrip"] {
        let mut source = passive_source_fields("initial");
        source[2] = "0";
        source[3] = "300";
        source[4] = "1207";
        source[5] = "998";
        source[13] = "zero";
        source[14] = "zero";
        let mut fixture = passive_owner_fixture(&source);
        let catalog = fixture.handler.catalog();
        let (_, next_skill) = catalog.skill_level(0, SkillTemplateId(19), 2).unwrap();
        {
            let mut sessions = fixture.handler.sessions.lock().unwrap();
            let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
            active.gender = Gender::Earth;
            active.skills = vec![LearnedSkill { template_id: SkillTemplateId(19), point: 1, last_used_at_ms: 0, current_level: 0 }];
            active.selected_skill = Some(SkillTemplateId(19));
            active.power = 2_000_000.max(next_skill.power_required);
            active.gems = 10_999;
        }
        reset_charging_world_player(&fixture.handler, fixture.owner);
        drain_training_armor_setup(&mut fixture);
        let context = fixture.handler.capture_combat_context(fixture.owner.id).unwrap();
        let command = if transition == "selection-only" {
            WorldCommand::SelectSkill { player_id: context.player_id(), template_id: SkillTemplateId(19) }
        } else {
            WorldCommand::ExecuteSkillNotFocus {
                player_id: context.player_id(), template_id: SkillTemplateId(19), status: 0,
                target_id: None, aim: None, combat_state: context.combat_state,
            }
        };
        let action = context.authorization.authorize(command).unwrap();
        let owner = super::super::super::SessionPlayerOwner::from_authorization(action.source_authorization());
        let learned_before = fixture.handler.active_player(fixture.owner.id).unwrap().skills;
        fixture.handler.world.execute(WorldCommand::PlayerCombatAction { action: action.clone() }).unwrap();
        assert_eq!(action.committed_skill_use().is_some(), transition != "selection-only");
        match transition {
            "actual-upgrade" => {
                let mut request = nro_protocol::MessageWriter::new();
                request.write_i8(17);
                request.write_i8(0);
                request.write_i16(next_skill.price);
                let replies = fixture.handler.handle(fixture.owner, request.into_message(-30));
                assert_eq!(replies.iter().map(|message| message.command).collect::<Vec<_>>(), [6, -30]);
                assert_eq!(fixture.handler.active_player(fixture.owner.id).unwrap().skills[0].point, 2);
            }
            "owner-rejoin" => reset_charging_world_player(&fixture.handler, fixture.owner),
            "zone-roundtrip" => {
                fixture.handler.world.execute(WorldCommand::ChangeZone { player_id: owner.player_id, zone_id: ZoneId(1) }).unwrap();
                fixture.handler.world.execute(WorldCommand::ChangeZone { player_id: owner.player_id, zone_id: ZoneId(0) }).unwrap();
            }
            "selection-only" => {}
            _ => unreachable!(),
        }
        let before = fixture.handler.active_player(fixture.owner.id).unwrap();
        assert_eq!(before.skills[0].last_used_at_ms, 0, "{transition}");
        fixture.handler.apply_committed_skill_clock(&owner, &action, &learned_before);
        assert_eq!(fixture.handler.active_player(fixture.owner.id).unwrap(), before, "{transition}");
    }
}
