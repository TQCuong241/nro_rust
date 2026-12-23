fn pet_point_recovery_test_response(
    master: &PlayerSnapshot,
    actor: nro_world::PetActorContext,
) -> WorldResponse {
    let zone = actor.zone;
    WorldResponse {
        updates: vec![WorldUpdate {
            recipients: vec![master.id],
            event: WorldEvent::PetPointsRecovered {
                master_id: master.id,
                pet_id: PlayerId(master.id.0.saturating_neg()),
                session_id: actor.session_id,
                zone,
                actor,
                hp: 70,
                mp: 81,
                max_hp: 100,
                status: PetStatus::Follow,
                combat_version: 9000,
            },
        }],
        location: Some(zone),
        map_items: Vec::new(),
    }
}

#[test]
fn pet_point_recovery_runtime_updates_both_vitals_and_rejects_old_sequences() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(1848), "healactor", |player| {
            let mut pet = basic_pet_snapshot(i8::from(PetStatus::Follow));
            pet.hp = 30;
            pet.mp = 40;
            player.pet = Some(pet);
        });
    let before = handler.active_player(session.id).unwrap();
    let zone = ZoneKey {
        map_id: before.map_id,
        zone_id: before.zone_id,
    };
    let source = boss_pet_actor_test_context(&handler, session, zone);
    let response = pet_point_recovery_test_response(&before, source);
    handler.apply_world_response(&response);
    let healed = handler.active_player(session.id).unwrap();
    assert_eq!(
        (
            healed.pet.as_ref().unwrap().hp,
            healed.pet.as_ref().unwrap().mp
        ),
        (70, 81)
    );
    handler.apply_world_response(&response);
    assert_eq!(handler.active_player(session.id).unwrap(), healed);
    let mut stale = response;
    let WorldEvent::PetPointsRecovered { hp, mp, actor, .. } = &mut stale.updates[0].event else {
        unreachable!()
    };
    *hp = 1;
    *mp = 2;
    actor.sequence = actor.sequence.saturating_sub(1);
    handler.apply_world_response(&stale);
    assert_eq!(handler.active_player(session.id).unwrap(), healed);
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn pet_point_recovery_runtime_rejects_wrong_identity_session_and_pet_id() {
    let (handler, session, running, worker) =
        active_test_runtime(AccountId(1849), "healguard", |player| {
            player.pet = Some(basic_pet_snapshot(i8::from(PetStatus::Follow)));
        });
    let before = handler.active_player(session.id).unwrap();
    let zone = ZoneKey {
        map_id: before.map_id,
        zone_id: before.zone_id,
    };
    for scenario in ["identity", "actor-session", "event-session", "pet-id"] {
        let source = boss_pet_actor_test_context(&handler, session, zone);
        let mut response = pet_point_recovery_test_response(&before, source);
        let WorldEvent::PetPointsRecovered {
            pet_id,
            session_id,
            actor,
            ..
        } = &mut response.updates[0].event
        else {
            unreachable!()
        };
        match scenario {
            "identity" => actor.identity = nro_world::ActorIdentity::default(),
            "actor-session" => actor.session_id += 1,
            "event-session" => *session_id += 1,
            "pet-id" => *pet_id = PlayerId(-999_999),
            _ => unreachable!(),
        }
        handler.apply_world_response(&response);
        assert_eq!(
            handler.active_player(session.id).unwrap(),
            before,
            "{scenario}"
        );
    }
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
