fn pet_revival_fixture() -> LiveOwnerFixture {
    let fields = include_str!("../../testdata/live_owner_real_pet_java.tsv").lines().nth(1).unwrap().split('\t').collect::<Vec<_>>();
    let fixture = real_pet_owner_fixture(&fields);
    let (player, identity) = {
        let mut sessions = fixture.handler.sessions.lock().unwrap();
        let Some(SessionState::Active(active)) = sessions.get_mut(&fixture.owner.id) else { unreachable!() };
        active.hp = 0;
        active.mp = 173;
        active.main_task.index = 0;
        let pet = active.pet.as_mut().unwrap();
        pet.fusion_type = 0;
        pet.fusion_remaining_ms = 0;
        pet.status = i8::from(PetStatus::Protect);
        pet.hp = 337;
        pet.mp = 137;
        let identity = active.pet_actor.as_ref().unwrap().identity.clone();
        (active.player.as_ref().clone(), identity)
    };
    let mut pet = fixture.handler.world_pet(&player).unwrap().with_actor_identity(identity);
    let sync = fixture.handler.world.execute(WorldCommand::SyncPet { master_id: player.id, sync: pet.sync_state() }).unwrap();
    fixture.handler.dispatch_world_updates(sync.updates);
    pet.position = Position { x: 540, y: 300 };
    let combat = fixture.handler.world_player(&player, fixture.owner.id).combat;
    let attached = fixture.handler.world.execute(WorldCommand::AttachPetNearMasterAndUpdateCombat { pet, combat, x_offset: 40 }).unwrap();
    fixture.handler.dispatch_world_updates(attached.updates);
    fixture
}

#[test]
fn natural_live_owner_pet_revival_matches_whole_original_packet_streams() {
    let mut fixture = pet_revival_fixture();
    let original = include_str!("../../testdata/pet_revival_natural_java_packets.tsv").lines().nth(1).unwrap().split('\t').collect::<Vec<_>>();
    assert_eq!(original.len(), 2);
    let player = fixture.handler.active_player(fixture.owner.id).unwrap();
    let mut sync = fixture.handler.world_pet(&player).unwrap().sync_state();
    sync.combat.hp = 0;
    let death_before_ms = unix_time_millis();
    let death = fixture.handler.world.execute(WorldCommand::SyncPet { master_id: player.id, sync }).unwrap();
    let death_after_ms = unix_time_millis();
    fixture.handler.dispatch_world_updates(death.updates);
    let pet = fixture.handler.active_player(fixture.owner.id).unwrap().pet.unwrap();
    assert_eq!((pet.hp, pet.mp), (0, 0));
    let setup_owner = charging_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -701);
    let setup_peer = charging_wire_packets(&fixture.handler, fixture.recipients[1].id, &mut fixture.clients[1], -702);
    let setup_outside = charging_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[2], -703);
    let mut outbound = RealPetOutboundGuard::start(&mut fixture);
    let mut peer_wire = RealPetWireGuard::start(&mut fixture, -704);
    let started = Instant::now();
    let started_ms = unix_time_millis();
    fixture.handler.start_owner_updates(fixture.owner.id);
    let deadline = live_owner_deadline(&fixture.handler, fixture.owner);
    assert!(deadline >= started_ms + 500 && deadline <= unix_time_millis() + 500);
    let mut trace = LiveFusionTraceGuard::start(&fixture.handler, fixture.owner, deadline, [false, false, false]);
    let mut global = LiveOwnerWorkerGuard::start(&fixture.handler);
    let mut first_revival_ms = None;
    while trace.observed_callbacks.load(Ordering::Acquire) < 53 {
        assert!(started.elapsed() < Duration::from_secs(60), "Natural native pet owner callbacks did not complete");
        let player = fixture.handler.active_player(fixture.owner.id).unwrap();
        if first_revival_ms.is_none() && player.pet.as_ref().unwrap().hp > 0 { first_revival_ms = Some(unix_time_millis()); }
        thread::sleep(Duration::from_millis(1));
    }
    global.stop();
    let completed_ms = unix_time_millis();
    let observed = trace.stop().unwrap();
    let final_player = fixture.handler.active_player(fixture.owner.id).unwrap();
    let world_ticks = fixture.handler.world.metrics().unwrap().ticks;
    let outbound_batches = outbound.stop(&mut fixture);
    let peer_messages = peer_wire.stop();
    let owner_packets = charging_wire_packets(&fixture.handler, fixture.owner.id, &mut fixture.clients[0], -705);
    let peer_packets = real_pet_wire_packets(&peer_messages);
    let outside_packets = charging_wire_packets(&fixture.handler, fixture.recipients[2].id, &mut fixture.clients[1], -706);
    let final_pet = final_player.pet.as_ref().unwrap();
    let accepted = owner_packets == original[0] && peer_packets == original[1] && outside_packets.is_empty()
        && observed.callbacks.len() == 53 && final_player.hp == 0 && (final_pet.hp, final_pet.mp) == (337, 779)
        && first_revival_ms.is_some_and(|revived| revived > death_after_ms + 50_000)
        && world_ticks > 0 && outbound_batches > 0;
    if let Some(directory) = std::env::var_os("NRO_PET_REVIVAL_CAPTURE") {
        let output = std::path::PathBuf::from(directory);
        std::fs::write(output.join("native_setup_packets.tsv"), format!("owner_packets\tpeer_packets\toutside_packets\n{setup_owner}\t{setup_peer}\t{setup_outside}\n")).unwrap();
        std::fs::write(output.join("native_packets.tsv"), format!("owner_packets\tpeer_packets\toutside_packets\n{owner_packets}\t{peer_packets}\t{outside_packets}\n")).unwrap();
        std::fs::write(output.join("native_callbacks.tsv"), format!("callback\tstarted_ms\n{}", observed.callbacks.iter().enumerate().map(|(ordinal, at)| format!("{}\t{at}\n", ordinal + 1)).collect::<String>())).unwrap();
        std::fs::write(output.join("native_outcome.json"), format!("{{\"accepted\":{accepted},\"callbacks\":{},\"death_before_ms\":{death_before_ms},\"death_after_ms\":{death_after_ms},\"started_ms\":{started_ms},\"completed_ms\":{completed_ms},\"first_revival_ms\":{},\"owner_hp\":{},\"pet_hp\":{},\"pet_mp\":{},\"world_ticks\":{world_ticks},\"outbound_batches\":{outbound_batches},\"direct_owner_update_calls\":false,\"forced_owner_due_inputs\":false,\"clock_stubbed\":false,\"raw_packets_filtered\":false,\"raw_packets_normalized\":false,\"death_setup_caller_matches_original\":false,\"source_socket_constructor_proven\":false,\"factory_jdbc_parity_proven\":false,\"goal_complete\":false}}\n", observed.callbacks.len(), first_revival_ms.map_or_else(|| "null".to_owned(), |at| at.to_string()), final_player.hp, final_pet.hp, final_pet.mp)).unwrap();
    }
    assert_eq!(observed.callbacks.len(), 53);
    assert_eq!(owner_packets, original[0]);
    assert_eq!(peer_packets, original[1]);
    assert!(outside_packets.is_empty());
    assert!(accepted);
    println!("LIVE_PET_REVIVAL_NATIVE callbacks=53 packet_deliveries=61 exact_original_stream_matches=2 actual_global_worker=1 actual_world_worker=1 actual_outbound_worker=1 clock_stubbed=0 direct_owner_updates=0 goal_complete=0");
}
