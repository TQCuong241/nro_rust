use nro_data::GameCatalog;
use nro_domain::{AccountId, Gender, PlayerId, PlayerSnapshot, Position};
use nro_network::{CipherState, FrameCodec, TcpGameServer};
use nro_persistence::{
    AccountRecord, GameRepository, MemoryGameRepository, MongoDbConfig, MongoDbRepository,
    NewPlayer, PlayerRepository,
};
use nro_protocol::{Command, FrameLength, Message, MessageWriter};
use nro_server::{AppConfig, RuntimeHandler};
use nro_world::{World, WorldWorker, spawn_world};
use std::{
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[path = "e2e_pipeline/combat_v3.rs"]
mod combat;

fn get_test_catalog() -> (Arc<GameCatalog>, PathBuf) {
    static CATALOG: OnceLock<Arc<GameCatalog>> = OnceLock::new();
    let data_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let catalog = CATALOG.get_or_init(|| {
        Arc::new(GameCatalog::from_nosql_dir(&data_directory).expect("catalog load"))
    });
    (Arc::clone(catalog), data_directory)
}

fn copy_fixture_assets(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_fixture_assets(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        } else {
            return Err(std::io::Error::other(
                "fixture assets must not contain links",
            ));
        }
    }
    Ok(())
}

struct TestDataDirectory(PathBuf);

impl TestDataDirectory {
    fn new() -> Self {
        static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "nro-e2e-harness-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&directory).expect("create unique fixture root");
        let fixture = Self(directory.canonicalize().unwrap());
        for name in ["runtime", "mongodb"] {
            std::fs::create_dir(fixture.0.join(name)).unwrap();
        }
        for name in ["accounts.json", "players.json"] {
            std::fs::write(fixture.0.join("mongodb").join(name), b"").unwrap();
        }
        let (_, data_directory) = get_test_catalog();
        for name in ["map", "update_data"] {
            copy_fixture_assets(&data_directory.join(name), &fixture.0.join(name))
                .expect("copy immutable game assets into fixture");
        }
        fixture
    }
}

impl Drop for TestDataDirectory {
    fn drop(&mut self) {
        let safe = self.0.parent() == std::env::temp_dir().canonicalize().ok().as_deref()
            && self
                .0
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("nro-e2e-harness-"))
            && self
                .0
                .canonicalize()
                .is_ok_and(|resolved| resolved == self.0);
        let cleaned = safe && std::fs::remove_dir_all(&self.0).is_ok();
        assert!(
            cleaned || thread::panicking(),
            "failed to safely clean isolated fixture {}",
            self.0.display()
        );
    }
}

fn connect_stream(address: SocketAddr) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match TcpStream::connect(address) {
            Ok(stream) => {
                stream.set_nodelay(true).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_millis(100)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                return stream;
            }
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            Err(error) => panic!("connect failed to {address}: {error}"),
        }
    }
}

fn perform_handshake(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(&[0xE5, 0, 0]).unwrap();
    let mut header = [0_u8; 3];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(header[0], 0xE5, "expected server handshake");
    let payload_len = usize::from(u16::from_be_bytes([header[1], header[2]]));
    let mut payload = vec![0_u8; payload_len];
    stream.read_exact(&mut payload).unwrap();
    let key_len = usize::from(*payload.first().expect("handshake payload"));
    assert!(
        key_len > 0 && key_len < payload.len(),
        "invalid handshake key length"
    );
    let mut key = payload[1..=key_len].to_vec();
    for index in 1..key.len() {
        key[index] ^= key[index - 1];
    }
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    key
}

fn read_frame_remainder(
    stream: &mut TcpStream,
    buffer: &mut [u8],
    deadline: Instant,
) -> std::io::Result<()> {
    let mut offset = 0;
    while offset < buffer.len() {
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "incomplete frame deadline",
            ));
        }
        match stream.read(&mut buffer[offset..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "incomplete frame",
                ));
            }
            Ok(count) => offset += count,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn try_read_encrypted_message(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
) -> std::io::Result<Message> {
    let mut command_wire = [0_u8; 1];
    stream.read_exact(&mut command_wire)?;
    let result = (|| {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut probe = cipher.clone();
        let command = i8::from_be_bytes([probe.decrypt_read(command_wire[0])]);
        let header_len = match Command(command).server_frame_length() {
            FrameLength::Standard16 => 2,
            FrameLength::Extended24 => 3,
        };
        let mut length_wire = vec![0_u8; header_len];
        read_frame_remainder(stream, &mut length_wire, deadline)?;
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
                "oversized frame",
            ));
        }
        let mut wire = Vec::with_capacity(1 + header_len + payload_len);
        wire.extend_from_slice(&command_wire);
        wire.extend_from_slice(&length_wire);
        let payload_offset = wire.len();
        wire.resize(payload_offset + payload_len, 0);
        read_frame_remainder(stream, &mut wire[payload_offset..], deadline)?;
        codec
            .decode_server_encrypted(&wire, cipher)
            .map(|(message, _)| message)
            .map_err(std::io::Error::other)
    })();
    if result.is_err() {
        let _ = stream.shutdown(Shutdown::Both);
    }
    result
}

fn encode_login_request(username: &str, password: &str) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_utf(username).unwrap();
    writer.write_utf(password).unwrap();
    writer.into_message(-29)
}

fn encode_client_ready() -> Message {
    Message::new(-28, vec![13])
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

struct TestClient {
    stream: TcpStream,
    codec: FrameCodec,
    writer: CipherState,
    reader: CipherState,
    player_id: PlayerId,
}

impl TestClient {
    fn login(harness: &TestServerHarness, account_id: i64, username: &str, password: &str) -> Self {
        let expected = harness.player(account_id);
        let mut stream = connect_stream(harness.address);
        let key = perform_handshake(&mut stream);
        let mut client = Self {
            stream,
            codec: FrameCodec::new(16 * 1024 * 1024),
            writer: CipherState::new(&key).unwrap(),
            reader: CipherState::new(&key).unwrap(),
            player_id: expected.id,
        };
        client.send(&encode_login_request(username, password));
        client.send(&encode_client_ready());
        let mut player_seen = false;
        let mut map_seen = false;
        client.wait_for("authenticated character and map", |message| {
            player_seen |= message.command == -30
                && message.payload.len() >= 5
                && message.payload[0] == 0
                && i64::from(i32::from_be_bytes(
                    message.payload[1..5].try_into().unwrap(),
                )) == expected.id.0;
            map_seen |= message.command == -24
                && message
                    .payload
                    .first()
                    .is_some_and(|map| i16::from(*map) == expected.map_id.0);
            player_seen && map_seen
        });
        client
    }

    fn send(&mut self, message: &Message) {
        let wire = self
            .codec
            .encode_standard_encrypted(message, &mut self.writer)
            .unwrap();
        self.stream.write_all(&wire).unwrap();
    }

    fn wait_for(&mut self, context: &str, mut predicate: impl FnMut(&Message) -> bool) -> Message {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut commands = Vec::new();
        while Instant::now() < deadline {
            match try_read_encrypted_message(&mut self.stream, self.codec, &mut self.reader) {
                Ok(message) => {
                    if predicate(&message) {
                        return message;
                    }
                    if commands.len() < 32 {
                        commands.push(message.command);
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) => {}
                Err(error) => panic!("{context}: {error}; received commands {commands:?}"),
            }
        }
        panic!("timed out waiting for {context}; received commands {commands:?}");
    }

    fn expect_chat(&mut self, text: &str) {
        let player_id = self.player_id;
        let message = self.wait_for("own chat acknowledgement", |message| {
            message.command == Command::ZONE_CHAT.0
                && message
                    .reader()
                    .read_i32()
                    .is_ok_and(|sender| i64::from(sender) == player_id.0)
        });
        let mut reader = message.reader();
        assert_eq!(i64::from(reader.read_i32().unwrap()), player_id.0);
        assert_eq!(
            reader.read_utf().unwrap(),
            text,
            "chat response ordering/payload"
        );
        assert_eq!(reader.remaining(), 0);
    }
}

struct TestServerHarness {
    address: SocketAddr,
    running: Arc<AtomicBool>,
    server_thread: Option<thread::JoinHandle<Result<(), nro_network::NetworkError>>>,
    update_thread: Option<thread::JoinHandle<()>>,
    autosave_thread: Option<thread::JoinHandle<nro_server::AutosaveMetrics>>,
    world_worker: Mutex<Option<WorldWorker>>,
    world_handle: nro_world::WorldHandle,
    handler: Arc<RuntimeHandler>,
    repo: Arc<GameRepository>,
    fixture: Arc<TestDataDirectory>,
    outbound_queue_capacity: usize,
    handler_queue_capacity: usize,
}

impl TestServerHarness {
    fn spawn(outbound_queue_capacity: usize, handler_queue_capacity: usize) -> Self {
        Self::start(
            Arc::new(TestDataDirectory::new()),
            outbound_queue_capacity,
            handler_queue_capacity,
            false,
        )
    }

    fn spawn_journal() -> Self {
        Self::start(Arc::new(TestDataDirectory::new()), 32, 64, true)
    }

    fn start(
        fixture: Arc<TestDataDirectory>,
        outbound_queue_capacity: usize,
        handler_queue_capacity: usize,
        use_journal: bool,
    ) -> Self {
        Self::start_on_port(
            fixture,
            outbound_queue_capacity,
            handler_queue_capacity,
            use_journal,
            0,
        )
    }

    fn start_on_port(
        fixture: Arc<TestDataDirectory>,
        outbound_queue_capacity: usize,
        handler_queue_capacity: usize,
        use_journal: bool,
        port: u16,
    ) -> Self {
        let runtime_dir = fixture.0.join("runtime");
        let (catalog, _) = get_test_catalog();
        let probe = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let address = probe.local_addr().unwrap();
        drop(probe);
        let mut config = AppConfig::from_env().unwrap();
        config.bind_addr = address;
        config.data_directory = fixture.0.clone();
        config.mob_farm_mongodb = false;
        config.persistence.use_mongodb = use_journal;
        config.outbound_queue_capacity = outbound_queue_capacity;
        config.network_handler_queue_capacity = handler_queue_capacity;
        config.network_io_workers = 2;
        config.network_handler_workers = 2;
        config.world_tick = Duration::from_millis(10);
        config.world_queue_capacity = 64;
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
        let repo = Arc::new(if use_journal {
            GameRepository::MongoDb(Box::new(
                MongoDbRepository::from_data_dir(
                    &fixture.0.join("mongodb"),
                    MongoDbConfig {
                        use_change_journal: true,
                        ..MongoDbConfig::default()
                    },
                )
                .expect("isolated on-disk repository"),
            ))
        } else {
            GameRepository::Memory(Arc::new(MemoryGameRepository::new()))
        });
        let handler = Arc::new(
            RuntimeHandler::from_config_with_repository_and_runtime_dir(
                &config,
                world_handle.clone(),
                Arc::clone(&catalog),
                Some(Arc::clone(&repo)),
                &runtime_dir,
            )
            .expect("runtime handler"),
        );
        let update_handler = Arc::clone(&handler);
        let update_thread = thread::spawn(move || {
            while let Ok(updates) = world_updates.recv() {
                update_handler.dispatch_world_updates(updates);
            }
        });
        let autosave_thread = handler
            .spawn_autosave(Arc::clone(&running), Duration::from_millis(100))
            .expect("spawn autosave");
        let server_running = Arc::clone(&running);
        let server_handler = Arc::clone(&handler);
        let network_config = config.network_config();
        let server_thread = thread::spawn(move || {
            TcpGameServer::new_shared(network_config, server_handler).run(&server_running)
        });
        Self {
            address,
            running,
            server_thread: Some(server_thread),
            update_thread: Some(update_thread),
            autosave_thread,
            world_worker: Mutex::new(Some(world_worker)),
            world_handle,
            handler,
            repo,
            fixture,
            outbound_queue_capacity,
            handler_queue_capacity,
        }
    }

    fn add_test_user(&self, account_id: i64, username: &str, password: &str, hero_name: &str) {
        let account = AccountRecord {
            id: AccountId(account_id),
            username: username.to_owned(),
            banned: false,
            active: true,
            is_admin: false,
            vip_level: 0,
        };
        match self.repo.as_ref() {
            GameRepository::Memory(repository) => {
                repository.accounts.insert(account, password.to_owned());
            }
            GameRepository::MongoDb(_) => {
                assert!(
                    username
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                );
                assert!(password.bytes().all(|byte| byte.is_ascii_alphanumeric()));
                let mut file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(self.fixture.0.join("mongodb/accounts.json"))
                    .unwrap();
                writeln!(file, r#"{{"_id":{account_id},"username":"{username}","password":"{password}","active":1,"ban":0}}"#).unwrap();
            }
            GameRepository::MariaDb(_) => unreachable!("no external database in E2E"),
        }
        self.repo
            .create(&NewPlayer {
                account_id: AccountId(account_id),
                name: hero_name.to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .expect("create test player");
    }

    fn player(&self, account_id: i64) -> PlayerSnapshot {
        self.repo
            .load_by_account(AccountId(account_id))
            .unwrap()
            .expect("test player")
    }

    fn wait_for_saved_position(
        &self,
        account_id: i64,
        position: Position,
        initial_version: u64,
    ) -> PlayerSnapshot {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snapshot = self.player(account_id);
            if snapshot.position == position
                && snapshot.version > initial_version
                && self.handler.autosave_metrics().saved > 0
            {
                return snapshot;
            }
            assert!(
                Instant::now() < deadline,
                "movement was not persisted: actual {:?} v{}, expected {:?} after v{}",
                snapshot.position,
                snapshot.version,
                position,
                initial_version
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn stop(&mut self) -> bool {
        self.running.store(false, Ordering::Release);
        let mut healthy = true;
        let was_running = self.server_thread.is_some();
        if let Some(handle) = self.server_thread.take() {
            healthy &= matches!(handle.join(), Ok(Ok(())));
        }
        if let Some(handle) = self.autosave_thread.take() {
            healthy &= handle.join().is_ok();
        }
        if let Some(worker) = self.world_worker.get_mut().expect("worker lock").take() {
            healthy &= worker.join().is_ok();
        }
        if let Some(handle) = self.update_thread.take() {
            healthy &= handle.join().is_ok();
        }
        if was_running {
            healthy &= self.handler.shutdown_save_players().failed == 0;
        }
        healthy
    }

    fn restart(mut self) -> Self {
        assert!(matches!(self.repo.as_ref(), GameRepository::MongoDb(_)));
        assert!(
            self.stop(),
            "all old runtime workers must stop before restart"
        );
        let fixture = Arc::clone(&self.fixture);
        let outbound_queue_capacity = self.outbound_queue_capacity;
        let handler_queue_capacity = self.handler_queue_capacity;
        drop(self);
        Self::start(
            fixture,
            outbound_queue_capacity,
            handler_queue_capacity,
            true,
        )
    }

    fn shutdown(mut self) {
        assert!(self.stop(), "E2E worker failure or shutdown save failure");
    }
}

impl Drop for TestServerHarness {
    fn drop(&mut self) {
        assert!(
            self.stop() || thread::panicking(),
            "E2E worker failure during cleanup"
        );
    }
}

#[test]
fn test_e2e_full_pipeline_encrypted_tcp_to_persistence() {
    let mut harness = TestServerHarness::spawn_journal();
    harness.add_test_user(1001, "alice", "secret123", "alicehero");
    let initial = harness.player(1001);
    let mut client = TestClient::login(&harness, 1001, "alice", "secret123");
    let expected_position = Position {
        x: initial.position.x + 30,
        y: initial.position.y,
    };
    client.send(&encode_move(expected_position.x, expected_position.y));
    client.send(&encode_zone_chat("Hello E2E World"));
    client.expect_chat("Hello E2E World");
    let saved = harness.wait_for_saved_position(1001, expected_position, initial.version);
    assert!(
        harness.handler.autosave_metrics().saved > 0,
        "background disk autosave must run before disconnect"
    );
    assert_eq!(harness.handler.autosave_metrics().failed, 0);
    assert!(
        std::fs::metadata(harness.fixture.0.join("mongodb/players.journal"))
            .unwrap()
            .len()
            > 0
    );
    let tick_metrics = harness.world_handle.metrics().unwrap();
    assert_eq!(tick_metrics.dropped_update_batches, 0);
    assert!(tick_metrics.ticks > 0);
    drop(client);
    assert!(
        harness.stop(),
        "finish disconnect save before reopening data"
    );
    let stopped = harness.player(1001);
    let harness = harness.restart();
    let restored = harness.player(1001);
    assert_eq!(restored.id, initial.id);
    assert_eq!(restored.map_id, initial.map_id);
    assert_eq!(restored.position, expected_position);
    assert!(stopped.version >= saved.version);
    assert_eq!(restored.version, stopped.version);
    let mut client = TestClient::login(&harness, 1001, "alice", "secret123");
    client.send(&encode_zone_chat("after complete runtime restart"));
    client.expect_chat("after complete runtime restart");
    println!(
        "E2E_DISK_RESTART player={} saved_version={} restored_version={} position={},{}",
        restored.id.0, saved.version, restored.version, restored.position.x, restored.position.y
    );
    drop(client);
    harness.shutdown();
}

#[test]
fn test_e2e_burst_pipelining_with_backpressure() {
    let harness = TestServerHarness::spawn(16, 32);
    harness.add_test_user(2001, "bob", "secret123", "bobhero");
    let mut client = TestClient::login(&harness, 2001, "bob", "secret123");
    let burst_count = 12;
    for index in 0..burst_count {
        client.send(&encode_zone_chat(&format!("Burst {index}")));
    }
    for index in 0..burst_count {
        client.expect_chat(&format!("Burst {index}"));
    }
    assert_eq!(
        harness
            .world_handle
            .metrics()
            .unwrap()
            .dropped_update_batches,
        0
    );
    drop(client);
    harness.shutdown();
}

#[test]
fn test_e2e_slow_client_does_not_block_fast_client() {
    let harness = TestServerHarness::spawn(16, 32);
    harness.add_test_user(3001, "fast_user", "pass", "fasthero");
    harness.add_test_user(3002, "slow_user", "pass", "slowhero");
    let mut fast = TestClient::login(&harness, 3001, "fast_user", "pass");
    let mut slow = TestClient::login(&harness, 3002, "slow_user", "pass");
    for index in 0..10 {
        slow.send(&encode_zone_chat(&format!("Slow chat {index}")));
    }
    let started = Instant::now();
    for index in 0..15 {
        let text = format!("Fast chat {index}");
        fast.send(&encode_zone_chat(&text));
        fast.expect_chat(&text);
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "fast client stalled: {:?}",
        started.elapsed()
    );
    println!(
        "E2E_SLOW_READER fast_roundtrips=15 elapsed_ms={}",
        started.elapsed().as_millis()
    );
    drop(fast);
    drop(slow);
    harness.shutdown();
}

#[test]
fn test_e2e_reconnect_storm_stability() {
    let harness = Arc::new(TestServerHarness::spawn(32, 64));
    let client_count = 6;
    let cycles_per_client = 3;
    for index in 0..client_count {
        harness.add_test_user(
            4000 + index,
            &format!("reconn{index}"),
            "pass",
            &format!("hero{index:04}"),
        );
    }
    let handles: Vec<_> = (0..client_count)
        .map(|index| {
            let harness = Arc::clone(&harness);
            thread::spawn(move || {
                for cycle in 0..cycles_per_client {
                    let mut client = TestClient::login(
                        &harness,
                        4000 + index,
                        &format!("reconn{index}"),
                        "pass",
                    );
                    let text = format!("Reconnect {index} cycle {cycle}");
                    client.send(&encode_zone_chat(&text));
                    client.expect_chat(&text);
                    drop(client);
                    thread::sleep(Duration::from_millis(15));
                }
            })
        })
        .collect();
    let mut healthy = true;
    for handle in handles {
        healthy &= handle.join().is_ok();
    }
    assert!(
        healthy,
        "every reconnect must authenticate and receive its own chat"
    );
    let metrics = harness.world_handle.metrics().unwrap();
    assert_eq!(metrics.dropped_update_batches, 0);
    assert!(metrics.ticks > 0);
    println!(
        "E2E_RECONNECT confirmed_entries={}",
        client_count * cycles_per_client
    );
    Arc::try_unwrap(harness)
        .ok()
        .expect("all client threads joined")
        .shutdown();
}

#[test]
fn test_e2e_background_autosave_persists_movement() {
    let harness = TestServerHarness::spawn(32, 64);
    harness.add_test_user(5001, "pers_user", "secret123", "pershero");
    let initial = harness.player(5001);
    let mut client = TestClient::login(&harness, 5001, "pers_user", "secret123");
    for step in 1..=25_i16 {
        client.send(&encode_move(initial.position.x + step, initial.position.y));
        let text = format!("Persistence test {step}");
        client.send(&encode_zone_chat(&text));
        client.expect_chat(&text);
        thread::sleep(Duration::from_millis(10));
    }
    let expected = Position {
        x: initial.position.x + 25,
        y: initial.position.y,
    };
    let saved = harness.wait_for_saved_position(5001, expected, initial.version);
    assert_eq!(saved.name, "pershero");
    let autosave = harness.handler.autosave_metrics();
    assert!(autosave.runs >= 2 && autosave.saved > 0);
    assert_eq!(autosave.failed, 0);
    let ticks = harness.world_handle.metrics().unwrap();
    assert_eq!(ticks.dropped_update_batches, 0);
    assert!(ticks.ticks >= 20, "world ticks executed regularly");
    assert!(
        ticks.maximum_tick < Duration::from_millis(50),
        "long world tick during autosave: {:?}",
        ticks.maximum_tick
    );
    println!(
        "E2E_AUTOSAVE runs={} saved={} failed={} final_version={} ticks={}",
        autosave.runs, autosave.saved, autosave.failed, saved.version, ticks.ticks
    );
    drop(client);
    harness.shutdown();
}

#[test]
fn test_e2e_reader_preserves_fragmented_frame() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = connect_stream(listener.local_addr().unwrap());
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
    let actual: Vec<_> = messages
        .iter()
        .map(|_| try_read_encrypted_message(&mut client, codec, &mut reader))
        .collect();
    handle.join().unwrap();
    for (actual, expected) in actual.into_iter().zip(messages) {
        assert_eq!(actual.unwrap(), expected);
    }
}

#[test]
#[ignore = "starts the isolated browser preview server"]
fn serve_browser_preview_fixture() {
    let seconds = std::env::var("NRO_PREVIEW_FIXTURE_SECONDS")
        .ok()
        .map(|value| value.parse::<u64>().expect("fixture duration in seconds"))
        .unwrap_or(600);
    assert!(
        (1..=3_600).contains(&seconds),
        "fixture duration is 1–3600 seconds"
    );
    let port = std::env::var("NRO_PREVIEW_GAME_PORT")
        .ok()
        .map(|value| value.parse::<u16>().expect("fixture loopback port"))
        .unwrap_or(0);
    let fixture = Arc::new(TestDataDirectory::new());
    let (_, data_directory) = get_test_catalog();
    for name in ["res", "icon", "mob", "effect", "effdata", "img_by_name", "item_bg_temp"] {
        link_preview_assets(&data_directory.join(name), &fixture.0.join(name));
    }
    let harness = TestServerHarness::start_on_port(fixture, 128, 128, false, port);
    harness.add_test_user(1, "previewplayer", "previewpass", "PreviewHero");
    drop(connect_stream(harness.address));
    println!("NRO_PREVIEW_FIXTURE_PORT={}", harness.address.port());
    std::io::stdout().flush().unwrap();
    thread::sleep(Duration::from_secs(seconds));
}

#[cfg(windows)]
fn link_preview_assets(source: &Path, destination: &Path) {
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile", "-NonInteractive", "-Command",
            "New-Item -ItemType Junction -Path $env:NRO_PREVIEW_JUNCTION -Target $env:NRO_PREVIEW_ASSETS -ErrorAction Stop | Out-Null",
        ])
        .env("NRO_PREVIEW_JUNCTION", destination)
        .env("NRO_PREVIEW_ASSETS", source.canonicalize().expect("preview asset source").display().to_string().trim_start_matches(r"\\?\"))
        .status()
        .expect("start PowerShell to mount preview assets");
    assert!(status.success(), "mount preview assets");
}

#[cfg(unix)]
fn link_preview_assets(source: &Path, destination: &Path) {
    std::os::unix::fs::symlink(source.canonicalize().expect("preview asset source"), destination)
        .expect("mount preview assets");
}