use super::*;
use nro_network::{NetworkError, SessionHandler};
use nro_services::{ClientProfile, ClientRequest};
use std::sync::atomic::AtomicBool;

fn fixture() -> (RuntimeHandler, Arc<AtomicBool>, nro_world::WorldWorker) {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("nro-auth-audit-{}-{suffix}", std::process::id()));
    std::fs::create_dir_all(root.join("map")).unwrap();
    std::fs::create_dir_all(root.join("update_data")).unwrap();
    std::fs::write(root.join("map/tile_set_info"), []).unwrap();
    for name in ["dart", "arrow", "effect", "image", "part", "skill"] {
        std::fs::write(root.join("update_data").join(name), []).unwrap();
    }
    let mut config = crate::AppConfig::from_env().unwrap();
    config.data_directory = root;
    config.boss_spawn_ids.clear();
    config.test_game.enabled = false;
    let running = Arc::new(AtomicBool::new(true));
    let worker = nro_world::spawn_world(
        nro_world::World::new(),
        Arc::clone(&running),
        Duration::from_millis(10),
        64,
    )
    .unwrap();
    let memory = nro_persistence::MemoryGameRepository::new();
    let repository = Arc::new(nro_persistence::GameRepository::Memory(Arc::new(memory)));
    let handler = RuntimeHandler::from_config_with_repository(
        &config,
        worker.handle(),
        Arc::new(nro_data::GameCatalog::default()),
        Some(repository),
    )
    .unwrap();
    (handler, running, worker)
}

fn login_trial(address: &str) -> usize {
    crate::logging::init_from_env().unwrap();
    let (handler, running, worker) = fixture();
    let expected = RuntimeHandler::login_failure_messages(
        "Bạn đăng nhập quá nhiều lần. Vui lòng thử lại sau 1 phút.",
    );
    let started = Instant::now();
    let mut limited = 0;
    for session_id in 1..=40 {
        let session = SessionContext {
            id: session_id,
            peer_addr: address.parse().unwrap(),
        };
        let response = handler.handle_login(session, "auditmissing", "incorrect");
        if response == expected {
            limited += 1;
        }
    }
    handler.failed(
        SessionContext {
            id: 99,
            peer_addr: address.parse().unwrap(),
        },
        &NetworkError::FloodDetected {
            rate: 60,
            limit: 120,
        },
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
    crate::logging::flush().unwrap();
    eprintln!(
        "auth peer={address}, attempts=40, rate_limited={limited}, elapsed={:?}",
        started.elapsed()
    );
    assert!(started.elapsed() < LOGIN_ATTEMPT_WINDOW);
    limited
}

#[test]
fn post_fix_audit_direct_auth_limiter_control() {
    assert_eq!(login_trial("198.51.100.9:12345"), 30);
}

#[test]
fn post_fix_audit_proxy_backend_auth_must_remain_rate_limited() {
    assert_eq!(
        login_trial("127.0.0.1:12345"),
        30,
        "TCP proxy peer is exempt from the authentication limiter"
    );
}

#[test]
fn character_required_sends_full_bootstrap_packets_before_prompt() {
    let (handler, running, worker) = fixture();
    let session = SessionContext {
        id: 100,
        peer_addr: "192.168.1.6:12345".parse().unwrap(),
    };
    let account = AccountRecord {
        id: AccountId(999),
        username: "newuser".to_owned(),
        banned: false,
        active: false,
        is_admin: false,
        vip_level: 0,
    };
    let messages = handler.handle_character_required(session, &account);
    assert_eq!(messages.len(), 3, "Expected 3 messages: -28, -31, 2");
    assert_eq!(
        messages[0].command, -28,
        "Message 0 must be -28 (game versions)"
    );
    assert_eq!(messages[1].command, -31, "Message 1 must be -31 (bg data)");
    assert_eq!(
        messages[2].command, 2,
        "Message 2 must be 2 (create character prompt)"
    );
    running.store(false, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn bootstrap_login2_and_resource_packets() {
    let (handler, running, worker) = fixture();
    let session = SessionContext {
        id: 101,
        peer_addr: "192.168.1.6:12345".parse().unwrap(),
    };

    // Login2 (-101) -> Message(42, [0])
    let msgs = handler
        .handle_bootstrap_request(session, ClientRequest::Login2)
        .unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].command, 42);
    assert_eq!(msgs[0].payload, vec![0]);

    // ResourceVersion (-74, 0) -> Message(-74) with action 0
    let msgs = handler
        .handle_bootstrap_request(session, ClientRequest::ResourceVersion)
        .unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].command, -74);
    assert_eq!(msgs[0].payload[0], 0);

    // ResourceDataComplete (-74, 3) -> Empty vec
    let msgs = handler
        .handle_bootstrap_request(session, ClientRequest::ResourceDataComplete)
        .unwrap();
    assert!(msgs.is_empty());

    // Remote peer advertised IP detection
    let profile = ClientProfile {
        client_type: 1,
        zoom_level: 2,
        is_gprs: false,
        width: 800,
        height: 600,
        is_qwerty: false,
        is_touch: true,
        platform: "Test|231".to_owned(),
    };
    let msgs = handler.handle_client_profile(session, profile);
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].command, -29);
    let mut reader = msgs[0].reader();
    let _code = reader.read_u8().unwrap();
    let server_str = reader.read_utf().unwrap();
    assert!(
        !server_str.contains("127.0.0.1"),
        "Remote client must not receive 127.0.0.1 in server list: {server_str}"
    );

    running.store(false, Ordering::Release);
    worker.join().unwrap();
}
