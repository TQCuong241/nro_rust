use super::*;
use crate::{controller::dispatch_server_message, protocol::build_login};
use nro_protocol::MessageWriter;
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture() -> (PathBuf, GameState, AssetStore) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("cuongbro-bootstrap-test-{stamp}"));
    let state = GameState::new("mock-server".to_owned(), 14445);
    let mut assets = AssetStore::standalone(2, &root);
    assets.configure_server(&state.server_host, state.server_port);
    (root, state, assets)
}

fn version(value: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i32(value);
    writer.into_message(-74)
}

fn count(value: u16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_u16(value);
    writer.into_message(-74)
}

fn resource(name: &str, bytes: &[u8]) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(2);
    writer.write_utf(name).unwrap();
    writer.write_i32(bytes.len() as i32);
    writer.write_bytes(bytes);
    writer.into_message(-74)
}

fn complete(value: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(3);
    writer.write_i32(value);
    writer.into_message(-74)
}

#[test]
fn clean_client_requests_original_resource_sequence_and_releases_login_only_after_complete() {
    let (root, mut state, mut assets) = fixture();
    assert!(assets.server_data_dir.is_none() && assets.unity_resources_dir.is_none());
    let (mut net, sent) = NetworkSession::recording();
    connected(&mut state, &mut assets, &mut net);
    assert_eq!(sent.try_recv().unwrap(), build_resource_request(0));
    let login = build_login("synthetic-test-user", "synthetic-test-password", 0).unwrap();
    state.resources.pending_login = Some(login.clone());
    dispatch_server_message(&mut state, &mut assets, &mut net, &version(42));
    assert_eq!(sent.try_recv().unwrap(), build_resource_request(1));
    dispatch_server_message(&mut state, &mut assets, &mut net, &version(42));
    assert!(sent.try_recv().is_err());
    dispatch_server_message(&mut state, &mut assets, &mut net, &count(2));
    assert_eq!(sent.try_recv().unwrap(), build_resource_request(2));
    dispatch_server_message(
        &mut state,
        &mut assets,
        &mut net,
        &resource("Big0", b"atlas"),
    );
    assert_eq!(state.resources.percent(), 50);
    assert!(!state.login.waiting());
    assert!(sent.try_recv().is_err());
    dispatch_server_message(&mut state, &mut assets, &mut net, &resource("1$1", b"tile"));
    dispatch_server_message(&mut state, &mut assets, &mut net, &complete(42));
    assert_eq!(state.resources.phase, ResourcePhase::Ready);
    assert_eq!(sent.try_recv().unwrap(), build_resource_request(3));
    assert_eq!(sent.try_recv().unwrap(), login);
    assert!(state.login.waiting());
    assert!(validated_directory(&assets.cache_dir, 2, 42).is_some());
    disconnected(&mut state);
    connected(&mut state, &mut assets, &mut net);
    assert_eq!(sent.try_recv().unwrap(), build_resource_request(0));
    dispatch_server_message(&mut state, &mut assets, &mut net, &version(42));
    assert_eq!(sent.try_recv().unwrap(), build_resource_request(3));
    assert!(sent.try_recv().is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn interrupted_retry_terminal_does_not_write_version_zero_or_send_pending_login() {
    for terminal in [0, 7, 42] {
        let (root, mut state, mut assets) = fixture();
        let (mut net, sent) = NetworkSession::recording();
        state.resources.pending_login = Some(build_login("test", "test", 0).unwrap());
        for packet in [
            version(42),
            count(2),
            resource("Big0", b"atlas"),
            complete(terminal),
        ] {
            dispatch_server_message(&mut state, &mut assets, &mut net, &packet);
        }
        assert_eq!(state.resources.phase, ResourcePhase::Failed);
        assert!(state.resources.pending_login.is_none());
        assert!(crate::resource_cache::current_directory(&assets.cache_dir, 2).is_none());
        assert!(sent.try_iter().all(|packet| packet.command == -74));
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn disconnect_or_cancel_cleans_partial_files_and_restores_login_controls() {
    let (root, mut state, mut assets) = fixture();
    let (mut net, _) = NetworkSession::recording();
    for packet in [version(42), count(2), resource("Big0", b"atlas")] {
        dispatch_server_message(&mut state, &mut assets, &mut net, &packet);
    }
    cancel(&mut state, &mut net);
    assert!(!state.resources.busy());
    assert_eq!(state.resources.phase, ResourcePhase::Idle);
    assert!(!state.login.waiting());
    assert_eq!(
        fs::read_dir(assets.cache_dir.join("res/x2"))
            .unwrap()
            .count(),
        0
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resource_timeout_does_not_consume_login_timeout_while_progress_continues() {
    let (root, mut state, mut assets) = fixture();
    let (mut net, _) = NetworkSession::recording();
    connected(&mut state, &mut assets, &mut net);
    state.resources.last_activity = Some(Instant::now() - RESOURCE_TIMEOUT);
    update(&mut state, &mut net);
    assert_eq!(state.resources.phase, ResourcePhase::Failed);
    assert!(state.modal_notice.is_some());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_resource_filename_aborts_instead_of_saving_outside_cache() {
    let (root, mut state, mut assets) = fixture();
    let (mut net, _) = NetworkSession::recording();
    for packet in [version(42), count(1), resource("../escape", b"data")] {
        dispatch_server_message(&mut state, &mut assets, &mut net, &packet);
    }
    assert_eq!(state.resources.phase, ResourcePhase::Failed);
    assert!(!root.join("escape").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reconnect_retries_icons_and_backgrounds_that_were_pending_when_connection_dropped() {
    let (root, mut state, mut assets) = fixture();
    assets.requested_icons.insert(7);
    assets.requested_bg_items.insert(9);
    let (mut network, _) = NetworkSession::recording();
    connected(&mut state, &mut assets, &mut network);
    assert!(assets.requested_icons.is_empty());
    assert!(assets.requested_bg_items.is_empty());
    fs::remove_dir_all(root).unwrap();
}
