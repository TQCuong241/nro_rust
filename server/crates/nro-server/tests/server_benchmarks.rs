#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::uninlined_format_args
)]

use nro_data::GameCatalog;
use nro_domain::{AccountId, Gender, PlayerId, Position};
use nro_network::{
    CipherState, FrameCodec, ServerConfig, SessionContext, SessionHandler, TcpGameServer,
};
use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
use nro_protocol::Message;
use nro_services::{
    ClientRequest, decode_request, encode_data_update, encode_game_versions, encode_item_updates,
    encode_login_bootstrap, encode_map_update, encode_player_move, encode_skill_update,
};
use std::{
    collections::HashSet,
    hint::black_box,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn get_catalog_and_data() -> (GameCatalog, PathBuf) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest.join("../..");
    let data_directory = workspace.join("data");
    let catalog = GameCatalog::from_nosql_dir(&data_directory).expect("failed to load catalog");
    (catalog, data_directory)
}

fn percentile(latencies: &[Duration], p: usize) -> Duration {
    if latencies.is_empty() {
        return Duration::ZERO;
    }
    let index = latencies
        .len()
        .saturating_mul(p)
        .div_ceil(100)
        .saturating_sub(1)
        .min(latencies.len() - 1);
    latencies[index]
}

#[test]
#[ignore = "manual performance benchmark"]
fn bench_1_login_bootstrap_throughput() {
    let (catalog, data_directory) = get_catalog_and_data();
    let warmup_iterations = 20;
    let measure_iterations = 200;

    // --- Part A: Uncached / Fresh Encode (Baseline) ---
    for _ in 0..warmup_iterations {
        black_box(encode_login_bootstrap(&catalog, &data_directory).unwrap());
        black_box(encode_game_versions(&catalog).unwrap());
        black_box(encode_data_update(&data_directory).unwrap());
        black_box(encode_map_update(&catalog).unwrap());
        black_box(encode_skill_update(&catalog).unwrap());
        black_box(encode_item_updates(&catalog).unwrap());
    }

    let mut latencies = Vec::with_capacity(measure_iterations);
    let start = Instant::now();

    for _ in 0..measure_iterations {
        let iter_start = Instant::now();
        black_box(encode_login_bootstrap(&catalog, &data_directory).unwrap());
        black_box(encode_game_versions(&catalog).unwrap());
        black_box(encode_data_update(&data_directory).unwrap());
        black_box(encode_map_update(&catalog).unwrap());
        black_box(encode_skill_update(&catalog).unwrap());
        black_box(encode_item_updates(&catalog).unwrap());
        latencies.push(iter_start.elapsed());
    }

    let elapsed = start.elapsed();
    latencies.sort_unstable();
    let ops_per_sec = (measure_iterations as f64) / elapsed.as_secs_f64();
    let p50 = percentile(&latencies, 50);
    let p95 = percentile(&latencies, 95);
    let p99 = percentile(&latencies, 99);
    let max = latencies.last().copied().unwrap_or_default();

    println!(
        "\n[BENCH 1A: Login Bootstrap Fresh Encode (Baseline)] Iterations: {} | Elapsed: {:.2?} | Throughput: {:.1} ops/s | P50: {:.2?} | P95: {:.2?} | P99: {:.2?} | Max: {:.2?}",
        measure_iterations, elapsed, ops_per_sec, p50, p95, p99, max
    );

    // --- Part B: Runtime Cached Static Packets (Group A Optimized) ---
    let cached_data = Arc::new(vec![encode_data_update(&data_directory).unwrap()]);
    let cached_maps = Arc::new(vec![encode_map_update(&catalog).unwrap()]);
    let cached_skills = Arc::new(vec![encode_skill_update(&catalog).unwrap()]);
    let cached_items = Arc::new(encode_item_updates(&catalog).unwrap());
    let cached_login = Arc::new(encode_login_bootstrap(&catalog, &data_directory).unwrap());
    let cached_versions = Arc::new(vec![encode_game_versions(&catalog).unwrap()]);

    let cached_iterations = 20_000_usize;
    let mut cached_latencies = Vec::with_capacity(cached_iterations);
    let cached_start = Instant::now();
    for _ in 0..cached_iterations {
        let iter_start = Instant::now();
        black_box(cached_login.clone());
        black_box(cached_versions.clone());
        black_box(cached_data.clone());
        black_box(cached_maps.clone());
        black_box(cached_skills.clone());
        black_box(cached_items.clone());
        cached_latencies.push(iter_start.elapsed());
    }
    let cached_elapsed = cached_start.elapsed();
    cached_latencies.sort_unstable();
    let cached_ops = (cached_iterations as f64) / cached_elapsed.as_secs_f64();
    let c_p50 = percentile(&cached_latencies, 50);
    let c_p95 = percentile(&cached_latencies, 95);
    let c_p99 = percentile(&cached_latencies, 99);
    let c_max = cached_latencies.last().copied().unwrap_or_default();

    println!(
        "[BENCH 1B: Login Bootstrap Runtime Cached (Group A)] Iterations: {} | Elapsed: {:.2?} | Throughput: {:.1} ops/s | P50: {:.2?} | P95: {:.2?} | P99: {:.2?} | Max: {:.2?}",
        cached_iterations, cached_elapsed, cached_ops, c_p50, c_p95, c_p99, c_max
    );
}

#[test]
#[ignore = "manual performance benchmark"]
fn bench_2_packet_decode_and_response_encode() {
    let (catalog, data_directory) = get_catalog_and_data();
    let catalog = Arc::new(catalog);
    let data_dir = Arc::new(data_directory);

    let messages = vec![
        Message::new(-28, vec![6]),     // DataUpdate
        Message::new(-28, vec![7]),     // MapUpdate
        Message::new(-28, vec![8]),     // SkillUpdate
        Message::new(-28, vec![10, 0]), // ItemUpdate
        Message::new(11, vec![0]),      // Captions
    ];

    let total_operations = 100_000_usize;
    let thread_count = 4_usize;
    let ops_per_thread = total_operations / thread_count;

    let start = Instant::now();
    let mut handles = Vec::new();

    for _ in 0..thread_count {
        let msg_set = messages.clone();
        let cached_d = Arc::new(vec![encode_data_update(&data_dir).unwrap()]);
        let cached_m = Arc::new(vec![encode_map_update(&catalog).unwrap()]);
        let cached_s = Arc::new(vec![encode_skill_update(&catalog).unwrap()]);
        let cached_it = Arc::new(encode_item_updates(&catalog).unwrap());

        handles.push(thread::spawn(move || {
            let mut latencies = Vec::with_capacity(ops_per_thread);
            let num_msgs = msg_set.len();
            for i in 0..ops_per_thread {
                let msg = &msg_set[i % num_msgs];
                let op_start = Instant::now();
                if let Ok(req) = decode_request(msg.clone()) {
                    match req {
                        ClientRequest::DataUpdate => {
                            black_box(cached_d.clone());
                        }
                        ClientRequest::MapUpdate => {
                            black_box(cached_m.clone());
                        }
                        ClientRequest::SkillUpdate => {
                            black_box(cached_s.clone());
                        }
                        ClientRequest::ItemUpdate => {
                            black_box(cached_it.clone());
                        }
                        _ => {}
                    }
                }
                latencies.push(op_start.elapsed());
            }
            latencies
        }));
    }

    let mut all_latencies = Vec::with_capacity(total_operations);
    for h in handles {
        all_latencies.extend(h.join().unwrap());
    }

    let elapsed = start.elapsed();
    all_latencies.sort_unstable();
    let ops_per_sec = (total_operations as f64) / elapsed.as_secs_f64();
    let p50 = percentile(&all_latencies, 50);
    let p95 = percentile(&all_latencies, 95);
    let p99 = percentile(&all_latencies, 99);
    let max = all_latencies.last().copied().unwrap_or_default();

    println!(
        "[BENCH 2: Packet Decode & Response Encode] Operations: {} | Elapsed: {:.2?} | Throughput: {:.1} ops/s | P50: {:.2?} | P95: {:.2?} | P99: {:.2?} | Max: {:.2?}",
        total_operations, elapsed, ops_per_sec, p50, p95, p99, max
    );
}

#[test]
#[ignore = "manual performance benchmark"]
fn bench_3_zone_broadcast_fanout() {
    let player_count = 128_usize;
    let broadcast_events = 2_000_usize;

    let recipients: Vec<PlayerId> = (1..=player_count as i64).map(PlayerId).collect();
    let codec = FrameCodec::new(4_096);
    let mut ciphers = (0..player_count)
        .map(|index| {
            let mut key = [0x5A_u8; 24];
            key[0] = u8::try_from(index).unwrap_or(u8::MAX);
            CipherState::new(&key).unwrap()
        })
        .collect::<Vec<_>>();

    let start = Instant::now();
    let mut total_messages_encoded = 0_usize;
    let mut total_bytes_encoded = 0_usize;
    let mut latencies = Vec::with_capacity(broadcast_events);

    for event_idx in 0..broadcast_events {
        let op_start = Instant::now();
        let moving_player_id = PlayerId((event_idx % player_count + 1) as i64);
        let new_pos = Position {
            x: 100 + ((event_idx * 7) % 1000) as i16,
            y: 384,
        };

        let move_msg = encode_player_move(moving_player_id, new_pos);
        for (&recipient, cipher) in recipients.iter().zip(&mut ciphers) {
            if recipient != moving_player_id {
                let wire = codec.encode_standard_encrypted(&move_msg, cipher).unwrap();
                total_messages_encoded += 1;
                total_bytes_encoded = total_bytes_encoded.saturating_add(wire.len());
                black_box(wire);
            }
        }
        latencies.push(op_start.elapsed());
    }

    let elapsed = start.elapsed();
    latencies.sort_unstable();
    let ops_per_sec = (broadcast_events as f64) / elapsed.as_secs_f64();
    let msg_throughput = (total_messages_encoded as f64) / elapsed.as_secs_f64();
    let p50 = percentile(&latencies, 50);
    let p95 = percentile(&latencies, 95);
    let p99 = percentile(&latencies, 99);
    let max = latencies.last().copied().unwrap_or_default();

    println!(
        "[BENCH 3: Zone Broadcast Encode Fanout] Events: {} | Messages: {} | Bytes: {} | Elapsed: {:.2?} | Event Rate: {:.1} ev/s | Encode Rate: {:.1} msg/s | P50: {:.2?} | P95: {:.2?} | P99: {:.2?} | Max: {:.2?}",
        broadcast_events,
        total_messages_encoded,
        total_bytes_encoded,
        elapsed,
        ops_per_sec,
        msg_throughput,
        p50,
        p95,
        p99,
        max
    );
}

#[test]
#[ignore = "manual performance benchmark"]
fn bench_4_autosave_detection_cost() {
    let repo = MemoryPlayerRepository::new();
    let player_count = 500_usize;
    let mut snapshots = Vec::with_capacity(player_count);

    for i in 0..player_count {
        let account_id = AccountId(i as i64 + 10_000);
        repo.create(&NewPlayer {
            account_id,
            name: format!("user{:05}", i),
            gender: Gender::Earth,
            head: 0,
        })
        .unwrap();
        let player = repo.load_by_account(account_id).unwrap().unwrap();
        snapshots.push(player);
    }

    // Measure: Full batch save (all 500 saved)
    let save_requests: Vec<_> = snapshots.iter().map(|p| (p, p.version)).collect();
    let start_all = Instant::now();
    let results = repo.save_batch(&save_requests);
    let elapsed_all = start_all.elapsed();
    assert_eq!(results.len(), player_count);

    // Measure: Deep comparison of 500 unchanged players (200 rounds to get reliable timing)
    let cached_snapshots = snapshots.clone();
    let start_compare_clean = Instant::now();
    let rounds = 200_usize;
    let mut clean_dirty_count = 0;
    for _ in 0..rounds {
        for (current, cached) in snapshots.iter().zip(cached_snapshots.iter()) {
            if current != cached {
                clean_dirty_count += 1;
            }
        }
    }
    let elapsed_compare_clean = start_compare_clean.elapsed();
    assert_eq!(clean_dirty_count, 0);

    // Measure: Deep comparison when 10% are dirty
    let mut modified_snapshots = snapshots.clone();
    for i in (0..player_count).step_by(10) {
        modified_snapshots[i].gold += 100;
        modified_snapshots[i].power += 500;
    }
    let start_compare_10p = Instant::now();
    let mut dirty_10p_count = 0;
    for _ in 0..rounds {
        for (current, cached) in modified_snapshots.iter().zip(cached_snapshots.iter()) {
            if current != cached {
                dirty_10p_count += 1;
            }
        }
    }
    let elapsed_compare_10p = start_compare_10p.elapsed();
    assert_eq!(dirty_10p_count, 50 * rounds);

    let mut generations = vec![(1_u64, 1_u64); player_count];
    for generation in generations.iter_mut().step_by(10) {
        generation.0 = generation.0.wrapping_add(1);
    }
    let start_generation_check = Instant::now();
    let mut generation_dirty_count = 0_usize;
    for _ in 0..rounds {
        for &(dirty_generation, saved_generation) in &generations {
            generation_dirty_count += usize::from(dirty_generation != saved_generation);
        }
    }
    let elapsed_generation_check = start_generation_check.elapsed();
    assert_eq!(generation_dirty_count, 50 * rounds);
    black_box(generation_dirty_count);

    println!(
        "[BENCH 4: Autosave Detection Cost] 500 Players Batch Save: {:.2?} | Clean Deep Compare ({} rounds): {:.2?} ({:.2?}/round) | 10% Dirty Deep Compare: {:.2?} ({:.2?}/round) | 10% Dirty Generation Check: {:.2?} ({:.2?}/round)",
        elapsed_all,
        rounds,
        elapsed_compare_clean,
        elapsed_compare_clean / (rounds as u32),
        elapsed_compare_10p,
        elapsed_compare_10p / (rounds as u32),
        elapsed_generation_check,
        elapsed_generation_check / (rounds as u32)
    );
}

struct BackpressureEchoHandler;

impl SessionHandler for BackpressureEchoHandler {
    fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
        vec![message]
    }
}

#[test]
#[ignore = "manual performance benchmark"]
fn bench_5_slow_client_backpressure() {
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = probe.local_addr().unwrap();
    drop(probe);

    let running = Arc::new(AtomicBool::new(true));
    let server_running = Arc::clone(&running);
    let server = thread::spawn(move || {
        TcpGameServer::new(
            ServerConfig {
                bind_addr: address,
                max_connections: 32,
                max_connections_per_ip: 32,
                max_payload: 4096,
                read_timeout: Duration::from_secs(3),
                write_timeout: Duration::from_secs(3),
                frame_timeout: None,
                accept_poll_interval: Duration::from_millis(1),
                outbound_queue_capacity: 32,
                max_outbound_bytes_per_session: 2 * 1024 * 1024,
                io_worker_threads: 2,
                handler_worker_threads: 2,
                handler_queue_capacity: 64,
                max_connect_rate_per_ip: None,
                connect_rate_window: Duration::from_secs(10),
                max_packets_per_second: None,
                packet_flood_burst: None,
                trusted_proxies: HashSet::from([
                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                    IpAddr::V6(Ipv6Addr::LOCALHOST),
                ]),
            },
            BackpressureEchoHandler,
        )
        .run(&server_running)
        .unwrap();
    });

    let fast_clients_count = 8_usize;
    let slow_clients_count = 8_usize;
    let fast_ops = 500_usize;

    let fast_start = Instant::now();
    let mut fast_handles = Vec::new();
    for client_id in 0..fast_clients_count {
        fast_handles.push(thread::spawn(move || {
            let mut stream = connect_stream(address);
            let session_key = perform_handshake(&mut stream);
            let codec = FrameCodec::new(4096);
            let mut writer = CipherState::new(&session_key).unwrap();
            let mut reader = CipherState::new(&session_key).unwrap();

            let mut latencies = Vec::with_capacity(fast_ops);
            for op in 0..fast_ops {
                let op_start = Instant::now();
                let msg = Message::new(1, vec![client_id as u8, (op & 0xFF) as u8]);
                let wire = codec.encode_standard_encrypted(&msg, &mut writer).unwrap();
                stream.write_all(&wire).unwrap();
                let resp = read_encrypted_message(&mut stream, codec, &mut reader);
                assert_eq!(resp.command, 1);
                latencies.push(op_start.elapsed());
            }
            latencies
        }));
    }

    let mut slow_handles = Vec::new();
    for _ in 0..slow_clients_count {
        slow_handles.push(thread::spawn(move || {
            let mut stream = connect_stream(address);
            let session_key = perform_handshake(&mut stream);
            let codec = FrameCodec::new(4096);
            let mut writer = CipherState::new(&session_key).unwrap();

            // Send messages but read very slowly
            for op in 0..10 {
                let msg = Message::new(1, vec![0xFF, op as u8]);
                let wire = codec.encode_standard_encrypted(&msg, &mut writer).unwrap();
                let _ = stream.write_all(&wire);
                thread::sleep(Duration::from_millis(20));
            }
        }));
    }

    let total_fast_ops = fast_clients_count * fast_ops;
    let mut all_fast_latencies = Vec::with_capacity(total_fast_ops);
    for h in fast_handles {
        all_fast_latencies.extend(h.join().unwrap());
    }
    let fast_elapsed = fast_start.elapsed();
    let fast_ops_per_sec = (total_fast_ops as f64) / fast_elapsed.as_secs_f64();
    all_fast_latencies.sort_unstable();
    let p50 = percentile(&all_fast_latencies, 50);
    let p95 = percentile(&all_fast_latencies, 95);
    let p99 = percentile(&all_fast_latencies, 99);
    let max = all_fast_latencies.last().copied().unwrap_or_default();

    running.store(false, Ordering::Release);
    for h in slow_handles {
        let _ = h.join();
    }
    server.join().unwrap();

    println!(
        "[BENCH 5: Slow Client Backpressure] Fast Clients: {} | Ops: {} | Fast Elapsed: {:.2?} | Fast Rate: {:.1} ops/s | P50: {:.2?} | P95: {:.2?} | P99: {:.2?} | Max: {:.2?}",
        fast_clients_count, total_fast_ops, fast_elapsed, fast_ops_per_sec, p50, p95, p99, max
    );
}

fn connect_stream(address: SocketAddr) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match TcpStream::connect(address) {
            Ok(stream) => return stream,
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(2)),
            Err(e) => panic!("connect failed: {e}"),
        }
    }
}

fn perform_handshake(stream: &mut TcpStream) -> Vec<u8> {
    stream.write_all(&[0xE5, 0, 0]).unwrap();
    let mut header = [0_u8; 3];
    stream.read_exact(&mut header).unwrap();
    let payload_len = usize::from(u16::from_be_bytes([header[1], header[2]]));
    let mut payload = vec![0_u8; payload_len];
    stream.read_exact(&mut payload).unwrap();
    let key_len = usize::from(payload[0]);
    let mut key = payload[1..=key_len].to_vec();
    for i in 1..key.len() {
        key[i] ^= key[i - 1];
    }
    key
}

fn read_encrypted_message(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
) -> Message {
    let mut cmd_wire = [0_u8; 1];
    stream.read_exact(&mut cmd_wire).unwrap();
    let mut probe = cipher.clone();
    let _cmd = i8::from_be_bytes([probe.decrypt_read(cmd_wire[0])]);
    let mut len_wire = [0_u8; 2];
    stream.read_exact(&mut len_wire).unwrap();
    let payload_len = usize::from(u16::from_be_bytes([
        probe.decrypt_read(len_wire[0]),
        probe.decrypt_read(len_wire[1]),
    ]));
    let mut payload_wire = vec![0_u8; payload_len];
    stream.read_exact(&mut payload_wire).unwrap();
    let mut wire = Vec::with_capacity(3 + payload_len);
    wire.extend_from_slice(&cmd_wire);
    wire.extend_from_slice(&len_wire);
    wire.extend_from_slice(&payload_wire);
    codec.decode_server_encrypted(&wire, cipher).unwrap().0
}

#[test]
#[ignore = "manual performance benchmark"]
fn bench_6_packet_decode_microbenchmark() {
    let client_scales = [1, 10, 20, 50];
    let ops_per_client = 100;

    println!(
        "========================================================================================="
    );
    println!("BENCHMARK 6: Packet Decode Microbenchmark (Attack, Skill Switch, Boss/Mob Packets)");
    println!("Environment: Windows PowerShell | Target: Packet Parser Only");
    println!(
        "========================================================================================="
    );

    for &clients_count in &client_scales {
        let mut total_success = 0usize;
        let mut total_errors = 0usize;

        // Run 3 sequential trials per client count
        let total_ops = clients_count * ops_per_client;
        for trial in 1..=3 {
            let start = Instant::now();
            let mut trial_latencies = Vec::with_capacity(total_ops);

            for _ in 0..clients_count {
                for op in 0..ops_per_client {
                    let op_start = Instant::now();
                    let dummy_msg = if op % 5 == 0 {
                        // Skill switch via status 20
                        let mut w = nro_protocol::MessageWriter::new();
                        w.write_i8(20);
                        w.write_i8(1);
                        w.write_i16(0);
                        w.write_i16(0);
                        w.write_i8(1);
                        w.write_i16(100);
                        w.write_i16(100);
                        Message::new(-45, w.into_inner())
                    } else if op % 2 == 0 {
                        // Attack mob
                        Message::new(54, vec![0])
                    } else {
                        // Attack boss
                        let mut w = nro_protocol::MessageWriter::new();
                        w.write_i32(-20);
                        Message::new(-60, w.into_inner())
                    };

                    let req = decode_request(dummy_msg);
                    if req.is_ok() {
                        total_success += 1;
                    } else {
                        total_errors += 1;
                    }
                    trial_latencies.push(op_start.elapsed());
                }
            }

            let elapsed = start.elapsed();
            trial_latencies.sort_unstable();
            let p50 = percentile(&trial_latencies, 50);
            let p95 = percentile(&trial_latencies, 95);
            let p99 = percentile(&trial_latencies, 99);
            let max = trial_latencies.last().copied().unwrap_or_default();
            let ops_sec = (total_ops as f64) / elapsed.as_secs_f64();

            println!(
                "[Scale: {:2} clients | Trial {}/3] Total Ops: {:5} (ok={}, err={}) | Elapsed: {:8.2?} | Rate: {:9.1} ops/s | P50: {:7.2?} | P95: {:7.2?} | P99: {:7.2?} | Max: {:7.2?}",
                clients_count,
                trial,
                total_ops,
                total_success,
                total_errors,
                elapsed,
                ops_sec,
                p50,
                p95,
                p99,
                max
            );
        }
    }
}

#[test]
#[ignore = "manual performance benchmark"]
fn bench_7_real_combat_runtime_pipeline() {
    let mut world = nro_world::World::new();
    let zone_key = nro_world::ZoneKey {
        map_id: nro_domain::MapId(0),
        zone_id: nro_domain::ZoneId(0),
    };
    let mob = nro_world::model::MobState {
        index: 0,
        template_id: nro_domain::MobTemplateId(0),
        mob_type: 0,
        hp: 1_000_000_000,
        max_hp: 1_000_000_000,
        alive: true,
        level: 1,
        elite_level: 0,
        damage_percent: 5,
        potential_percent: 50,
        max_potential: 500_000,
        position: Position { x: 0, y: 0 },
        respawn_at_ms: None,
    };
    world
        .add_zone(nro_world::Zone::with_content(
            zone_key.map_id,
            zone_key.zone_id,
            100,
            vec![mob],
        ))
        .unwrap();
    let running = Arc::new(AtomicBool::new(true));
    let worker =
        nro_world::spawn_world(world, Arc::clone(&running), Duration::from_millis(20), 4096)
            .unwrap();
    let handle = worker.handle();

    for id in 1..=10 {
        let mut p = nro_world::WorldPlayer::new(
            PlayerId(id),
            Position { x: 0, y: 0 },
            nro_domain::CombatStats {
                hp: 10_000,
                max_hp: 10_000,
                mp: 10_000,
                max_mp: 10_000,
                attack: 100,
                defense: 10,
                critical_percent: 5,
            },
        );
        p.targeting.pk_type = nro_world::PK_ALL;
        p.learn_skill(nro_domain::ActiveSkill::new(
            nro_domain::SkillSpec {
                template_id: nro_domain::SkillTemplateId(0),
                skill_id: 0,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: nro_domain::ManaUseType::Fixed,
                cooldown_ms: 0,
            },
            None,
        ));
        p.selected_skill = Some(nro_domain::SkillTemplateId(0));
        handle
            .execute(nro_world::WorldCommand::Join {
                player: p,
                map_id: zone_key.map_id,
                preferred_zone: Some(zone_key.zone_id),
            })
            .unwrap();
    }

    println!(
        "========================================================================================="
    );
    println!(
        "BENCHMARK 7: Real Combat Runtime Pipeline (World Worker + Damage Resolve + Packet Encode)"
    );
    println!("Environment: Windows PowerShell | Target: Live World Worker + Real Entity Mutations");
    println!(
        "========================================================================================="
    );

    let iterations = 1000;
    let mut latencies = Vec::with_capacity(iterations);
    let start = Instant::now();
    let mut successes = 0;

    for i in 0..iterations {
        let player_id = PlayerId(i64::try_from((i % 10) + 1).unwrap());
        let op_start = Instant::now();
        let cmd = nro_world::WorldCommand::AttackMob {
            player_id,
            mob_index: 0,
        };
        let res = handle.execute(cmd);
        if let Ok(response) = res {
            let encoded = nro_services::encode_targeted_world_response(&response);
            if encoded.is_ok() {
                successes += 1;
            }
        }
        latencies.push(op_start.elapsed());
    }

    let elapsed = start.elapsed();
    latencies.sort_unstable();
    let p50 = percentile(&latencies, 50);
    let p95 = percentile(&latencies, 95);
    let p99 = percentile(&latencies, 99);
    let max = latencies.last().copied().unwrap_or_default();
    let ops_sec = (iterations as f64) / elapsed.as_secs_f64();

    println!(
        "Total Ops: {} (success: {}) | Elapsed: {:8.2?} | Rate: {:9.1} ops/s | P50: {:7.2?} | P95: {:7.2?} | P99: {:7.2?} | Max: {:7.2?}",
        iterations, successes, elapsed, ops_sec, p50, p95, p99, max
    );

    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
