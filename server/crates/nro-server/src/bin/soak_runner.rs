//! Soak Test Runner for Ngoc Rong Chill Rust Server.
//! Supports 2 to 8 hours (or custom duration) soak testing under realistic load:
//! - Steady-state active gameplay clients (movement + zone chat)
//! - Reconnect storm clients (rapid connect, handshake, login, disconnect cycles)
//! - Slow client backpressure simulation (slow reads inducing server write queueing)
//! - Live telemetry: world ticks, tick duration, dropped batches, autosave health, active sessions

#![allow(clippy::all, clippy::pedantic)]

use nro_data::GameCatalog;
use nro_domain::{AccountId, Gender};
use nro_network::{CipherState, FrameCodec, TcpGameServer};
use nro_persistence::{
    AccountRecord, GameRepository, MemoryGameRepository, NewPlayer, PlayerRepository,
};
use nro_protocol::{Command, FrameLength, Message, MessageWriter};
use nro_server::{AppConfig, RuntimeHandler};
use nro_world::{World, spawn_world};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn get_catalog_and_data() -> (Arc<GameCatalog>, PathBuf) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest.join("../..");
    let data_directory = workspace.join("data");
    let catalog = GameCatalog::from_nosql_dir(&data_directory).expect("failed to load catalog");
    (Arc::new(catalog), data_directory)
}

fn connect_stream(addr: SocketAddr) -> Result<TcpStream, std::io::Error> {
    let stream = TcpStream::connect(addr)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    Ok(stream)
}

fn try_perform_handshake(stream: &mut TcpStream) -> Result<Vec<u8>, std::io::Error> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    stream.write_all(&[0xE5_u8, 0x00, 0x00])?;
    let mut header = [0_u8; 3];
    stream.read_exact(&mut header)?;
    if header[0] != 0xE5_u8 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid handshake magic",
        ));
    }
    let payload_len = usize::from(u16::from_be_bytes([header[1], header[2]]));
    let mut payload = vec![0_u8; payload_len];
    stream.read_exact(&mut payload)?;
    let key_len = usize::from(
        *payload
            .first()
            .ok_or_else(|| std::io::Error::other("empty handshake"))?,
    );
    if key_len == 0 || payload.len() <= key_len {
        return Err(std::io::Error::other("invalid handshake key length"));
    }
    let mut key = payload[1..=key_len].to_vec();
    for i in 1..key.len() {
        key[i] ^= key[i - 1];
    }
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    Ok(key)
}

fn try_read_encrypted_message(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
) -> Result<Message, std::io::Error> {
    let mut command_wire = [0_u8; 1];
    stream.read_exact(&mut command_wire)?;
    let mut probe = cipher.clone();
    let command = i8::from_be_bytes([probe.decrypt_read(command_wire[0])]);
    let header_len = match Command(command).server_frame_length() {
        FrameLength::Standard16 => 2,
        FrameLength::Extended24 => 3,
    };
    let mut length_wire = vec![0_u8; header_len];
    read_frame_remainder(stream, &mut length_wire)?;
    let payload_len = match Command(command).server_frame_length() {
        FrameLength::Standard16 => usize::from(u16::from_be_bytes([
            probe.decrypt_read(length_wire[0]),
            probe.decrypt_read(length_wire[1]),
        ])),
        FrameLength::Extended24 => {
            let low = usize::from(probe.decrypt_read(length_wire[0].wrapping_add(128)));
            let middle = usize::from(probe.decrypt_read(length_wire[1].wrapping_add(128)));
            let high = usize::from(probe.decrypt_read(length_wire[2].wrapping_add(128)));
            low | (middle << 8) | (high << 16)
        }
    };
    if payload_len > 16 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut payload_wire = vec![0_u8; payload_len];
    read_frame_remainder(stream, &mut payload_wire)?;
    let mut wire = Vec::with_capacity(1 + header_len + payload_len);
    wire.extend_from_slice(&command_wire);
    wire.extend_from_slice(&length_wire);
    wire.extend_from_slice(&payload_wire);
    codec
        .decode_server_encrypted(&wire, cipher)
        .map(|(message, _)| message)
        .map_err(std::io::Error::other)
}

fn read_frame_remainder(stream: &mut TcpStream, buffer: &mut [u8]) -> std::io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut offset = 0;
    while offset < buffer.len() {
        match stream.read(&mut buffer[offset..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "incomplete frame",
                ));
            }
            Ok(read) => offset += read,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                if Instant::now() >= deadline {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "frame deadline exceeded",
                    ));
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn confirms_player(message: &Message, expected_id: i64) -> bool {
    message.command == -30
        && message.payload.len() >= 5
        && message.payload[0] == 0
        && i64::from(i32::from_be_bytes(
            message.payload[1..5].try_into().unwrap(),
        )) == expected_id
}

fn wait_for_authenticated_map(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
    expected_id: i64,
    expected_map: i32,
) -> std::io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut player_seen = false;
    let mut map_seen = false;
    while Instant::now() < deadline {
        match try_read_encrypted_message(stream, codec, cipher) {
            Ok(message) => {
                player_seen |= confirms_player(&message, expected_id);
                map_seen |= message.command == -24
                    && message
                        .payload
                        .first()
                        .is_some_and(|map| i32::from(*map) == expected_map);
                if player_seen && map_seen {
                    return Ok(());
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        "authenticated player and map packets not received",
    ))
}

fn copy_fixture_assets(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(std::io::Error::other(
                "fixture assets may not contain symlinks",
            ));
        }
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_fixture_assets(&entry.path(), &destination)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

fn read_encrypted_message(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
) -> Option<Message> {
    match try_read_encrypted_message(stream, codec, cipher) {
        Ok(message) => Some(message),
        Err(error) => {
            if !matches!(
                error.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ) {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
            None
        }
    }
}

fn send_encrypted_message(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
    msg: &Message,
) -> bool {
    if let Ok(wire) = codec.encode_standard_encrypted(msg, cipher) {
        stream.write_all(&wire).is_ok()
    } else {
        false
    }
}

fn encode_login_request(username: &str, password: &str) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_utf(username).unwrap();
    writer.write_utf(password).unwrap();
    writer.into_message(-29)
}

fn encode_client_ready() -> Message {
    Message::new(Command::CREATE_CHARACTER.0, vec![13])
}

fn encode_move(x: i16, y: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i16(x);
    writer.write_i16(y);
    writer.into_message(-7)
}

fn encode_zone_chat(text: &str) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_utf(text).unwrap();
    writer.into_message(Command::ZONE_CHAT.0)
}

fn encode_attack_mob(mob_index: i8) -> Message {
    Message::new(54, vec![mob_index as u8])
}

fn encode_select_skill(template_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(template_id);
    writer.into_message(Command::SELECT_SKILL.0)
}

struct SoakHarness {
    address: SocketAddr,
    running: Arc<AtomicBool>,
    server_thread: Option<thread::JoinHandle<Result<(), nro_network::NetworkError>>>,
    world_worker: std::sync::Mutex<Option<nro_world::WorldWorker>>,
    update_thread: Option<thread::JoinHandle<()>>,
    autosave_thread: Option<thread::JoinHandle<nro_server::AutosaveMetrics>>,
    #[allow(dead_code)]
    world_handle: nro_world::WorldHandle,
    handler: Arc<RuntimeHandler>,
    repo: Arc<MemoryGameRepository>,
    base_dir: PathBuf,
}

impl SoakHarness {
    fn spawn() -> Self {
        let base_dir = std::env::temp_dir().join(format!(
            "nro-soak-runner-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&base_dir).expect("unique fixture directory");
        let runtime_dir = base_dir.join("runtime");
        let mongodb_dir = base_dir.join("mongodb");
        let _ = std::fs::create_dir_all(&runtime_dir);
        let _ = std::fs::create_dir_all(&mongodb_dir);

        let (catalog, data_directory) = get_catalog_and_data();
        for asset in ["map", "update_data"] {
            copy_fixture_assets(&data_directory.join(asset), &base_dir.join(asset))
                .expect("copy immutable fixture assets");
        }
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = probe.local_addr().unwrap();
        drop(probe);

        let mut config = AppConfig::from_env().unwrap();
        config.bind_addr = address;
        config.data_directory = base_dir.clone();
        config.persistence.use_mongodb = false;
        config.outbound_queue_capacity = 256;
        config.network_handler_queue_capacity = 256;
        config.network_io_workers = 4;
        config.network_handler_workers = 4;
        config.world_tick = Duration::from_millis(10);
        config.world_queue_capacity = 256;
        config.autosave_interval = Duration::from_secs(5);

        let world = World::from_catalog(&catalog).expect("world from catalog");
        let running = Arc::new(AtomicBool::new(true));
        let mut world_worker = spawn_world(
            world,
            Arc::clone(&running),
            config.world_tick,
            config.world_queue_capacity,
        )
        .expect("world spawn");
        let world_handle = world_worker.handle();
        let world_updates = world_worker.take_updates().expect("updates receiver");

        let repo = Arc::new(MemoryGameRepository::new());
        let game_repo = Some(Arc::new(GameRepository::Memory(Arc::clone(&repo))));
        let handler = Arc::new(
            RuntimeHandler::from_config_with_repository_and_runtime_dir(
                &config,
                world_handle.clone(),
                Arc::clone(&catalog),
                game_repo,
                &runtime_dir,
            )
            .expect("runtime handler"),
        );

        let autosave_thread = handler
            .spawn_autosave(Arc::clone(&running), config.autosave_interval)
            .expect("spawn autosave");

        let update_handler = Arc::clone(&handler);
        let update_running = Arc::clone(&running);
        let update_thread = thread::Builder::new()
            .name("soak-world-outbound".to_owned())
            .spawn(move || {
                while update_running.load(Ordering::Acquire) {
                    if let Ok(updates) = world_updates.recv_timeout(Duration::from_millis(20)) {
                        update_handler.dispatch_world_updates(updates);
                    }
                }
            })
            .expect("spawn update thread");

        let net_config = config.network_config();
        let server_handler = Arc::clone(&handler);
        let server_running = Arc::clone(&running);
        let server_thread = thread::Builder::new()
            .name("soak-net-listener".to_owned())
            .spawn(move || {
                let server = TcpGameServer::new_shared(net_config, server_handler);
                server.run(&server_running)
            })
            .expect("spawn net server");

        thread::sleep(Duration::from_millis(150));

        Self {
            address,
            running,
            server_thread: Some(server_thread),
            world_worker: std::sync::Mutex::new(Some(world_worker)),
            update_thread: Some(update_thread),
            autosave_thread,
            world_handle,
            handler,
            repo,
            base_dir,
        }
    }

    fn add_test_user(&self, account_id: i64, username: &str, secret: &str, player_name: &str) {
        self.repo.accounts.insert(
            AccountRecord {
                id: AccountId(account_id),
                username: username.to_owned(),
                banned: false,
                active: true,
                is_admin: false,
                vip_level: 0,
            },
            secret.to_owned(),
        );
        self.repo
            .players
            .create(&NewPlayer {
                account_id: AccountId(account_id),
                name: player_name.to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .expect("create test player");
    }

    fn shutdown(mut self) -> (u64, u64, bool) {
        self.running.store(false, Ordering::Release);
        let mut healthy = true;
        if let Some(handle) = self.server_thread.take() {
            healthy &= matches!(handle.join(), Ok(Ok(())));
        }
        if let Some(handle) = self.update_thread.take() {
            healthy &= handle.join().is_ok();
        }
        if let Some(handle) = self.autosave_thread.take() {
            healthy &= handle.join().is_ok();
        }
        if let Some(worker) = self
            .world_worker
            .get_mut()
            .expect("world worker lock")
            .take()
        {
            healthy &= worker.join().is_ok();
        }
        let saved = self.handler.shutdown_save_players();
        healthy &= std::fs::remove_dir_all(&self.base_dir).is_ok();
        (saved.saved, saved.failed, healthy)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut duration = Duration::from_secs(2 * 3600); // default 2 hours
    let mut active_client_count = 20_usize;
    let mut reconnect_worker_count = 6_usize;
    let mut slow_client_count = 4_usize;
    let mut report_interval_secs = 10_u64;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--hours" | "-h" => {
                if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<f64>().ok()) {
                    duration = Duration::from_secs_f64(val * 3600.0);
                    i += 1;
                }
            }
            "--seconds" | "-s" => {
                if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                    duration = Duration::from_secs(val);
                    i += 1;
                }
            }
            "--active-clients" | "--active" => {
                if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<usize>().ok()) {
                    active_client_count = val;
                    i += 1;
                }
            }
            "--reconnect-workers" | "--reconnect" => {
                if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<usize>().ok()) {
                    reconnect_worker_count = val;
                    i += 1;
                }
            }
            "--slow-clients" | "--slow" => {
                if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<usize>().ok()) {
                    slow_client_count = val;
                    i += 1;
                }
            }
            "--report-interval" | "--report" => {
                if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                    report_interval_secs = val;
                    i += 1;
                }
            }
            "--help" => {
                println!(
                    "Soak Runner - Ngoc Rong Chill Rust Server\n\
                     Usage: soak_runner [OPTIONS]\n\n\
                     Options:\n\
                       --hours, -h <HOURS>            Duration in hours (e.g. 2, 4, 8) [default: 2]\n\
                       --seconds, -s <SECONDS>        Override duration in seconds (for smoke tests)\n\
                       --active-clients <N>           Number of continuous gameplay clients [default: 20]\n\
                       --reconnect-workers <N>        Number of reconnect storm workers [default: 6]\n\
                       --slow-clients <N>             Number of slow reading clients [default: 4]\n\
                       --report-interval <SECS>       Interval between live telemetry logs [default: 10]\n"
                );
                return;
            }
            unexpected => {
                eprintln!("Unknown argument: {unexpected}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    println!("================================================================================");
    println!("  Starting Soak Test Runner: Ngoc Rong Chill Rust Server");
    println!("  Duration:          {:?}", duration);
    println!("  Active Clients:    {}", active_client_count);
    println!("  Reconnect Workers: {}", reconnect_worker_count);
    println!("  Slow Clients:      {}", slow_client_count);
    println!("  Report Interval:   {}s", report_interval_secs);
    println!("================================================================================");

    let harness = Arc::new(SoakHarness::spawn());

    // Pre-create accounts and characters
    println!("  [+] Initializing test accounts and players...");
    for id in 1..=(active_client_count + reconnect_worker_count * 10 + slow_client_count) {
        let aid = 10000 + (id as i64);
        harness.add_test_user(
            aid,
            &format!("soakuser{id}"),
            "password123",
            &format!("hero{id:04}"),
        );
    }

    let running = Arc::new(AtomicBool::new(true));
    let reconnect_counter = Arc::new(AtomicU64::new(0));
    let authenticated_logins = Arc::new(AtomicU64::new(0));
    let active_authenticated_logins = Arc::new(AtomicU64::new(0));
    let slow_authenticated_logins = Arc::new(AtomicU64::new(0));
    let mut worker_handles = Vec::new();

    // 1. Spawn Active Gameplay Clients
    println!(
        "  [+] Launching {} active gameplay clients...",
        active_client_count
    );
    for id in 1..=active_client_count {
        let harness = Arc::clone(&harness);
        let running = Arc::clone(&running);
        let auth_counter = Arc::clone(&authenticated_logins);
        let active_counter = Arc::clone(&active_authenticated_logins);
        worker_handles.push(thread::spawn(move || {
            let expected = harness
                .repo
                .players
                .load_by_account(AccountId(10_000 + id as i64))
                .unwrap()
                .unwrap();
            let Ok(mut stream) = connect_stream(harness.address) else {
                return;
            };
            let Ok(session_key) = try_perform_handshake(&mut stream) else {
                return;
            };
            let codec = FrameCodec::new(16 * 1024 * 1024);
            let Ok(mut writer) = CipherState::new(&session_key) else {
                return;
            };
            let Ok(mut reader) = CipherState::new(&session_key) else {
                return;
            };

            send_encrypted_message(
                &mut stream,
                codec,
                &mut writer,
                &encode_login_request(&format!("soakuser{id}"), "password123"),
            );
            send_encrypted_message(&mut stream, codec, &mut writer, &encode_client_ready());
            if wait_for_authenticated_map(
                &mut stream,
                codec,
                &mut reader,
                expected.id.0,
                i32::from(expected.map_id.0),
            )
            .is_err()
            {
                return;
            }
            auth_counter.fetch_add(1, Ordering::Relaxed);
            active_counter.fetch_add(1, Ordering::Relaxed);

            let mut step = 0_i16;
            while running.load(Ordering::Acquire) {
                step = (step + 1) % 50;
                if !send_encrypted_message(
                    &mut stream,
                    codec,
                    &mut writer,
                    &encode_move(100 + step, 384),
                ) {
                    break;
                }
                if step % 7 == 0 {
                    send_encrypted_message(&mut stream, codec, &mut writer, &encode_attack_mob(0));
                }
                if step % 15 == 0 {
                    send_encrypted_message(
                        &mut stream,
                        codec,
                        &mut writer,
                        &encode_select_skill(0),
                    );
                }
                if step % 5 == 0 {
                    if !send_encrypted_message(
                        &mut stream,
                        codec,
                        &mut writer,
                        &encode_zone_chat(&format!("Client {id} step {step}")),
                    ) {
                        break;
                    }
                    let _ = read_encrypted_message(&mut stream, codec, &mut reader);
                }
                thread::sleep(Duration::from_millis(50));
            }
        }));
    }

    // 2. Spawn Reconnect Storm Workers
    println!(
        "  [+] Launching {} reconnect storm workers...",
        reconnect_worker_count
    );
    for worker_id in 1..=reconnect_worker_count {
        let harness = Arc::clone(&harness);
        let running = Arc::clone(&running);
        let reconnect_counter = Arc::clone(&reconnect_counter);
        let auth_counter = Arc::clone(&authenticated_logins);
        worker_handles.push(thread::spawn(move || {
            let codec = FrameCodec::new(16 * 1024 * 1024);
            let mut cycle = 0_usize;
            while running.load(Ordering::Acquire) {
                cycle += 1;
                let user_id = active_client_count + ((worker_id - 1) * 10) + (cycle % 10) + 1;
                let expected = harness
                    .repo
                    .players
                    .load_by_account(AccountId(10_000 + user_id as i64))
                    .unwrap()
                    .unwrap();
                if let Ok(mut stream) = TcpStream::connect(harness.address) {
                    let _ = stream.set_nodelay(true);
                    if let Ok(session_key) = try_perform_handshake(&mut stream) {
                        if let (Ok(mut writer), Ok(mut reader)) = (
                            CipherState::new(&session_key),
                            CipherState::new(&session_key),
                        ) {
                            send_encrypted_message(
                                &mut stream,
                                codec,
                                &mut writer,
                                &encode_login_request(&format!("soakuser{user_id}"), "password123"),
                            );
                            send_encrypted_message(
                                &mut stream,
                                codec,
                                &mut writer,
                                &encode_client_ready(),
                            );
                            if wait_for_authenticated_map(
                                &mut stream,
                                codec,
                                &mut reader,
                                expected.id.0,
                                i32::from(expected.map_id.0),
                            )
                            .is_err()
                            {
                                thread::sleep(Duration::from_millis(30));
                                continue;
                            }
                            auth_counter.fetch_add(1, Ordering::Relaxed);
                            send_encrypted_message(
                                &mut stream,
                                codec,
                                &mut writer,
                                &encode_move(120, 384),
                            );
                        }
                        drop(stream);
                        reconnect_counter.fetch_add(1, Ordering::Relaxed);
                    }
                }
                thread::sleep(Duration::from_millis(30));
            }
        }));
    }

    // 3. Spawn Slow Clients
    println!(
        "  [+] Launching {} slow clients (backpressure test)...",
        slow_client_count
    );
    for slow_id in 1..=slow_client_count {
        let harness = Arc::clone(&harness);
        let running = Arc::clone(&running);
        let slow_counter = Arc::clone(&slow_authenticated_logins);
        worker_handles.push(thread::spawn(move || {
            let user_id = active_client_count + reconnect_worker_count * 10 + slow_id;
            let expected = harness
                .repo
                .players
                .load_by_account(AccountId(10_000 + user_id as i64))
                .unwrap()
                .unwrap();
            let Ok(mut stream) = connect_stream(harness.address) else {
                return;
            };
            let Ok(session_key) = try_perform_handshake(&mut stream) else {
                return;
            };
            let codec = FrameCodec::new(16 * 1024 * 1024);
            let Ok(mut writer) = CipherState::new(&session_key) else {
                return;
            };
            let Ok(mut reader) = CipherState::new(&session_key) else {
                return;
            };

            send_encrypted_message(
                &mut stream,
                codec,
                &mut writer,
                &encode_login_request(&format!("soakuser{user_id}"), "password123"),
            );
            send_encrypted_message(&mut stream, codec, &mut writer, &encode_client_ready());
            if wait_for_authenticated_map(
                &mut stream,
                codec,
                &mut reader,
                expected.id.0,
                i32::from(expected.map_id.0),
            )
            .is_err()
            {
                return;
            }
            slow_counter.fetch_add(1, Ordering::Relaxed);

            while running.load(Ordering::Acquire) {
                // Sleep 250ms before reading, causing backpressure on server socket
                thread::sleep(Duration::from_millis(250));
                let _ = try_read_encrypted_message(&mut stream, codec, &mut reader);
            }
        }));
    }

    println!("\n  [+] All load generators active. Running soak test...\n");

    let start_time = Instant::now();
    let mut last_report = Instant::now();

    while start_time.elapsed() < duration {
        thread::sleep(Duration::from_millis(500));
        if last_report.elapsed() >= Duration::from_secs(report_interval_secs) {
            last_report = Instant::now();
            let m = harness.handler.live_metrics();
            let reconnects = reconnect_counter.load(Ordering::Relaxed);
            let elapsed = start_time.elapsed();
            let remaining = duration.saturating_sub(elapsed);

            println!(
                "  [SOAK {:02}:{:02}:{:02} | Rem: {:02}:{:02}:{:02}] Ticks: {} | Overruns: {} | QDepth: {}/{} | MaxTick: {:.2?} | DropBatches: {} | Coalesced: {} | Reconnects: {} | Sessions: {} | Autosave: {}/{} (failed: {})",
                elapsed.as_secs() / 3600,
                (elapsed.as_secs() % 3600) / 60,
                elapsed.as_secs() % 60,
                remaining.as_secs() / 3600,
                (remaining.as_secs() % 3600) / 60,
                remaining.as_secs() % 60,
                m.world_ticks,
                m.world_tick_overruns,
                m.world_queue_depth,
                m.world_maximum_queue_depth,
                m.world_maximum_tick,
                m.world_dropped_update_batches,
                m.world_coalesced_updates,
                reconnects,
                m.active_sessions,
                m.autosave_saved,
                m.autosave_attempted,
                m.autosave_failed,
            );

            if m.world_dropped_update_batches > 0 {
                eprintln!(
                    "  [\x1b[31mCRITICAL\x1b[0m] World dropped update batches detected: {}",
                    m.world_dropped_update_batches
                );
            }
        }
    }

    println!("\n  [+] Target duration reached. Shutting down worker threads...");
    running.store(false, Ordering::Release);
    let mut worker_panics = 0;
    for handle in worker_handles {
        if handle.join().is_err() {
            worker_panics += 1;
        }
    }

    let final_metrics = harness.handler.live_metrics();
    let total_reconnects = reconnect_counter.load(Ordering::Relaxed);
    let total_elapsed = start_time.elapsed();

    println!("\n================================================================================");
    println!("  SOAK TEST FINAL HEALTH REPORT");
    println!("================================================================================");
    println!("  Total Elapsed Time:        {:.2?}", total_elapsed);
    println!("  Total World Ticks:         {}", final_metrics.world_ticks);
    println!(
        "  Tick Overruns:             {}",
        final_metrics.world_tick_overruns
    );
    println!(
        "  Max Tick Duration:         {:.2?}",
        final_metrics.world_maximum_tick
    );
    println!(
        "  Max World Queue Depth:     {}",
        final_metrics.world_maximum_queue_depth
    );
    println!(
        "  Dropped Update Batches:    {}",
        final_metrics.world_dropped_update_batches
    );
    println!(
        "  Coalesced Updates:         {}",
        final_metrics.world_coalesced_updates
    );
    println!(
        "  Retried Update Batches:    {}",
        final_metrics.world_retried_update_batches
    );
    println!(
        "  Autosave Runs:             {}",
        final_metrics.autosave_runs
    );
    println!(
        "  Autosave Records Saved:    {}",
        final_metrics.autosave_saved
    );
    println!(
        "  Autosave Failures:         {}",
        final_metrics.autosave_failed
    );
    let total_authenticated = authenticated_logins.load(Ordering::Relaxed);
    let active_authenticated = active_authenticated_logins.load(Ordering::Relaxed);
    let slow_authenticated = slow_authenticated_logins.load(Ordering::Relaxed);
    println!("  Required Active Logins:    {active_authenticated}/{active_client_count}");
    println!("  Required Slow Logins:      {slow_authenticated}/{slow_client_count}");
    println!("  Worker Panics:             {worker_panics}");
    println!("  Authenticated Sessions:    {}", total_authenticated);
    println!("  Total Reconnect Cycles:    {}", total_reconnects);
    println!("================================================================================");

    let harness_owned = Arc::try_unwrap(harness).ok().expect("all threads joined");
    let (shutdown_saved, shutdown_failed, shutdown_healthy) = harness_owned.shutdown();
    println!(
        "  Shutdown Save:             saved={shutdown_saved}, failed={shutdown_failed}, workers_ok={shutdown_healthy}"
    );
    let total_saved = final_metrics.autosave_saved + shutdown_saved;
    let success = final_metrics.world_dropped_update_batches == 0
        && final_metrics.autosave_failed == 0
        && shutdown_failed == 0
        && shutdown_healthy
        && total_authenticated > 0
        && active_authenticated == active_client_count as u64
        && slow_authenticated == slow_client_count as u64
        && worker_panics == 0
        && (reconnect_worker_count == 0 || total_reconnects > 0)
        && total_saved > 0;

    if success {
        println!(
            "  [\x1b[32mSUCCESS\x1b[0m] TCP smoke passed: {} verified player/map entries, {} memory saves. Combat, trade, disk durability and restart NOT verified.",
            total_authenticated, total_saved
        );
        std::process::exit(0);
    } else {
        eprintln!(
            "  [\x1b[31mFAILURE\x1b[0m] TCP smoke failed: authenticated={}, saved={}, drop_batches={}, autosave_fail={}.",
            total_authenticated,
            total_saved,
            final_metrics.world_dropped_update_batches,
            final_metrics.autosave_failed + shutdown_failed
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_confirmation_requires_the_expected_character() {
        assert!(!confirms_player(&Message::new(-25, vec![0; 20]), 42));
        assert!(!confirms_player(&Message::new(-102, vec![]), 42));
        assert!(!confirms_player(&Message::new(-30, vec![0]), 42));
        let mut payload = vec![0];
        payload.extend_from_slice(&42_i32.to_be_bytes());
        assert!(!confirms_player(&Message::new(-30, payload.clone()), 99));
        assert!(confirms_player(&Message::new(-30, payload), 42));
    }

    #[test]
    fn skill_selection_uses_the_actual_protocol_command() {
        assert!(matches!(
            nro_services::decode_request(encode_client_ready()).unwrap(),
            nro_services::ClientRequest::ClientReady
        ));
        assert!(matches!(
            nro_services::decode_request(encode_select_skill(0)).unwrap(),
            nro_services::ClientRequest::SelectSkill { template_id: 0 }
        ));
        assert!(matches!(
            nro_services::decode_request(encode_attack_mob(0)).unwrap(),
            nro_services::ClientRequest::AttackMob {
                mob_index: 0,
                master_id: None
            }
        ));
    }

    #[test]
    fn fragmented_frames_survive_intermediate_socket_timeouts() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = connect_stream(listener.local_addr().unwrap()).unwrap();
        client
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        let (mut server, _) = listener.accept().unwrap();
        let codec = FrameCodec::new(16 * 1024 * 1024);
        let mut writer = CipherState::new(b"fixture-key").unwrap();
        let messages = [
            Message::new(-74, vec![7; 100]),
            Message::new(-30, vec![0, 0, 0, 0, 42]),
        ];
        let frames: Vec<_> = messages
            .iter()
            .map(|message| codec.encode_server_encrypted(message, &mut writer).unwrap())
            .collect();
        server.write_all(&frames[0][..1]).unwrap();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(70));
            server.write_all(&frames[0][1..7]).unwrap();
            thread::sleep(Duration::from_millis(70));
            server.write_all(&frames[0][7..]).unwrap();
            server.write_all(&frames[1]).unwrap();
        });
        let mut reader = CipherState::new(b"fixture-key").unwrap();
        for expected in messages {
            assert_eq!(
                try_read_encrypted_message(&mut client, codec, &mut reader).unwrap(),
                expected
            );
        }
        handle.join().unwrap();
    }
}
