use crate::{
    assets::AssetStore,
    network::NetworkSession,
    protocol::build_resource_request,
    resource_cache::{ResourceDownload, validated_directory},
    state::GameState,
};
use nro_protocol::{Message, ProtocolError};
use crate::clock::Instant;
use std::time::Duration;

pub const RESOURCE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ResourcePhase {
    #[default]
    Idle,
    Checking,
    AwaitingSize,
    Downloading,
    Ready,
    Failed,
}

#[derive(Default)]
pub struct ResourceBootstrap {
    pub phase: ResourcePhase,
    pub version: Option<i32>,
    pub total: usize,
    pub received: usize,
    pub bytes: usize,
    pub last_activity: Option<Instant>,
    pub pending_login: Option<Message>,
    download: Option<ResourceDownload>,
}

impl ResourceBootstrap {
    pub fn busy(&self) -> bool {
        matches!(
            self.phase,
            ResourcePhase::Checking | ResourcePhase::AwaitingSize | ResourcePhase::Downloading
        )
    }

    pub fn percent(&self) -> usize {
        if self.total == 0 {
            0
        } else {
            self.received.saturating_mul(100) / self.total
        }
    }

    pub fn begin_connection(&mut self) {
        self.phase = ResourcePhase::Checking;
        self.last_activity = Some(Instant::now());
        self.version = None;
        self.download = None;
        self.total = 0;
        self.received = 0;
        self.bytes = 0;
    }
}

pub fn connected(state: &mut GameState, assets: &mut AssetStore, net: &mut NetworkSession) {
    assets.configure_server(&state.server_host, state.server_port);
    assets.reset_pending_requests();
    state.resources.begin_connection();
    net.send(build_resource_request(0));
}

pub fn handle_message(
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    message: &Message,
) -> Result<(), ProtocolError> {
    if state.login.offline_preview || state.resources.phase == ResourcePhase::Failed {
        return Ok(());
    }
    assets.configure_server(&state.server_host, state.server_port);
    let mut reader = message.reader();
    let action = reader.read_u8()?;
    state.resources.last_activity = Some(Instant::now());
    match action {
        0 => {
            let version = reader.read_i32()?;
            if version <= 0 {
                return Err(ProtocolError::InvalidFrame("invalid resource version"));
            }
            if state.resources.version == Some(version)
                && matches!(
                    state.resources.phase,
                    ResourcePhase::AwaitingSize | ResourcePhase::Downloading | ResourcePhase::Ready
                )
            {
                return Ok(());
            }
            if state.resources.phase == ResourcePhase::Downloading {
                return Err(ProtocolError::InvalidFrame(
                    "resource version changed during download",
                ));
            }
            state.resources.version = Some(version);
            if let Some(directory) =
                validated_directory(&assets.cache_dir, assets.zoom_level, version)
            {
                if assets.resource_dir.as_ref() != Some(&directory) {
                    assets.install_resources(Some(directory));
                }
                ready(state, net);
            } else {
                state.resources.phase = ResourcePhase::AwaitingSize;
                net.send(build_resource_request(1));
                state.push_log("Đang tải dữ liệu gốc từ máy chủ...");
            }
        }
        1 => {
            if state.resources.phase != ResourcePhase::AwaitingSize {
                return Err(ProtocolError::InvalidFrame("unexpected resource count"));
            }
            let count = usize::from(reader.read_u16()?);
            let download = ResourceDownload::start(&assets.cache_dir, assets.zoom_level, count)
                .map_err(|_| {
                    ProtocolError::InvalidFrame("cannot create resource download cache")
                })?;
            state.resources.download = Some(download);
            state.resources.total = count;
            state.resources.received = 0;
            state.resources.bytes = 0;
            state.resources.phase = ResourcePhase::Downloading;
            net.send(build_resource_request(2));
        }
        2 => {
            if state.resources.phase != ResourcePhase::Downloading {
                return Err(ProtocolError::InvalidFrame("unexpected resource file"));
            }
            let name = reader.read_utf()?;
            let length = usize::try_from(reader.read_i32()?)
                .map_err(|_| ProtocolError::InvalidFrame("negative resource length"))?;
            let bytes = reader.read_remaining();
            if bytes.len() != length {
                return Err(ProtocolError::InvalidFrame("resource length mismatch"));
            }
            let download = state
                .resources
                .download
                .as_mut()
                .ok_or(ProtocolError::InvalidFrame("resource download not started"))?;
            download.write(&name, bytes).map_err(|_| {
                ProtocolError::InvalidFrame("invalid resource or cache write failed")
            })?;
            state.resources.received = download.received();
            state.resources.bytes = download.bytes;
        }
        3 => {
            let version = reader.read_i32()?;
            if version <= 0 || Some(version) != state.resources.version {
                return Err(ProtocolError::InvalidFrame(
                    "resource download interrupted by server",
                ));
            }
            let download = state
                .resources
                .download
                .take()
                .ok_or(ProtocolError::InvalidFrame(
                    "resource completion without download",
                ))?;
            let directory = download.complete(version).map_err(|_| {
                ProtocolError::InvalidFrame("resource download incomplete or cannot publish cache")
            })?;
            assets.install_resources(Some(directory));
            state.push_log(format!(
                "Đã tải {} tệp res, phiên bản {version}",
                state.resources.received
            ));
            ready(state, net);
        }
        _ => return Err(ProtocolError::InvalidFrame("unknown resource action")),
    }
    Ok(())
}

fn ready(state: &mut GameState, net: &mut NetworkSession) {
    net.send(build_resource_request(3));
    state.resources.phase = ResourcePhase::Ready;
    state.resources.last_activity = None;
    if let Some(packet) = state.resources.pending_login.take() {
        state.login.waiting_since = Some(Instant::now());
        if !net.send(packet) {
            crate::login::connection_failed(state, "Không thể gửi đăng nhập. Vui lòng thử lại.");
        }
    }
}

pub fn failed(state: &mut GameState, net: &mut NetworkSession, reason: &str) {
    crate::login::connection_failed(state, reason);
    state.resources.phase = ResourcePhase::Failed;
    state.modal_notice = Some(reason.to_owned());
    net.close();
}

pub fn disconnected(state: &mut GameState) {
    state.resources.download = None;
    state.resources.pending_login = None;
    state.resources.phase = ResourcePhase::Idle;
    state.resources.last_activity = None;
}

pub fn cancel(state: &mut GameState, net: &mut NetworkSession) {
    disconnected(state);
    state.login.finish();
    net.close();
}

pub fn update(state: &mut GameState, net: &mut NetworkSession) {
    if state.resources.busy()
        && state
            .resources
            .last_activity
            .is_some_and(|activity| activity.elapsed() >= RESOURCE_TIMEOUT)
    {
        failed(
            state,
            net,
            "Tải dữ liệu quá lâu hoặc kết nối bị gián đoạn. Vui lòng thử lại.",
        );
    }
}

#[cfg(test)]
#[path = "resources_tests.rs"]
mod tests;
