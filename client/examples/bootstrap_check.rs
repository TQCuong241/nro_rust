use cuongbro_client_rust::{
    assets::AssetStore,
    controller::dispatch_server_message,
    network::{NetworkEvent, NetworkSession},
    resources::{self, ResourcePhase},
    state::GameState,
};
use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let option = |name: &str| {
        args.windows(2)
            .find(|pair| pair[0] == name)
            .map(|pair| pair[1].clone())
    };
    let host = option("--host").unwrap_or_else(|| "127.0.0.1".to_owned());
    let port = option("--port")
        .map(|port| port.parse())
        .transpose()?
        .unwrap_or(14445);
    let zoom = option("--zoom")
        .map(|zoom| zoom.parse::<u8>())
        .transpose()?
        .unwrap_or(2)
        .clamp(1, 4);
    let root = option("--cache-dir")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("cuongbro-bootstrap-check"));
    let timeout = option("--timeout")
        .map(|timeout| timeout.parse::<u64>())
        .transpose()?
        .unwrap_or(120);
    let mut state = GameState::new(host.clone(), port);
    let mut assets = AssetStore::standalone(zoom, &root);
    assets.configure_server(&host, port);
    let mut network = NetworkSession::new();
    state.resources.begin_connection();
    network.connect(&host, port, 1024, 600, zoom);
    let started = Instant::now();
    let mut last_progress = 101;
    loop {
        for event in network.poll_events() {
            match event {
                NetworkEvent::HandshakeComplete(_) => {
                    resources::connected(&mut state, &mut assets, &mut network)
                }
                NetworkEvent::Message(message) => {
                    dispatch_server_message(&mut state, &mut assets, &mut network, &message)
                }
                NetworkEvent::Error(error) | NetworkEvent::Disconnected(error) => {
                    return Err(error.into());
                }
                _ => {}
            }
        }
        resources::update(&mut state, &mut network);
        if state.resources.phase == ResourcePhase::Failed {
            for line in &state.logs {
                eprintln!("{line}");
            }
            return Err("resource bootstrap failed".into());
        }
        if state.resources.phase == ResourcePhase::Ready {
            println!(
                "Ready: version={}, files={}, bytes={}, elapsed={:.3}s, source_trees=false, authenticated=false",
                state.resources.version.unwrap_or_default(),
                state.resources.received,
                state.resources.bytes,
                started.elapsed().as_secs_f64()
            );
            println!("Cache: {}", assets.cache_dir.display());
            network.close();
            return Ok(());
        }
        let progress = state.resources.percent() / 10;
        if state.resources.total > 0 && progress != last_progress {
            last_progress = progress;
            println!(
                "Download: {}% ({}/{})",
                state.resources.percent(),
                state.resources.received,
                state.resources.total
            );
        }
        if started.elapsed() > Duration::from_secs(timeout) {
            return Err("bootstrap check timed out".into());
        }
        thread::sleep(Duration::from_millis(2));
    }
}
