use cuongbro_client_rust::{
    assets::AssetStore, controller::dispatch_server_message, network::NetworkSession,
    state::GameState,
};
use nro_data::GameCatalog;
use nro_domain::{MapId, PlayerSnapshot, Position};
use nro_protocol::Message;
use nro_services::{
    ClientRequest, ServiceError, decode_request, encode_clear_map, encode_map_info,
    encode_map_template, encode_notice,
};
use std::{path::Path, sync::mpsc::Receiver};

pub struct PreviewMapServer {
    player: PlayerSnapshot,
    pub map_changes: usize,
}

impl PreviewMapServer {
    pub fn new(player: PlayerSnapshot) -> Self {
        Self {
            player,
            map_changes: 0,
        }
    }

    pub fn poll(
        &mut self,
        catalog: &GameCatalog,
        data: &Path,
        requests: &Receiver<Message>,
        state: &mut GameState,
        assets: &mut AssetStore,
        network: &mut NetworkSession,
    ) -> Vec<String> {
        let mut errors = Vec::new();
        while let Ok(request) = requests.try_recv() {
            let command = request.command;
            let responses = match self.respond(catalog, data, request) {
                Ok(responses) => responses,
                Err(error) => {
                    let text = format!("Offline map request {command}: {error}");
                    errors.push(text.clone());
                    if state.transition.receiving {
                        network.close();
                        cuongbro_client_rust::login::connection_failed(state, &text);
                        break;
                    }
                    vec![encode_notice(&text).expect("offline map notice")]
                }
            };
            for response in responses {
                let response = response
                    .with_wide_numbers(true, true)
                    .with_extended_item_options(true);
                dispatch_server_message(state, assets, network, &response);
            }
        }
        errors
    }

    fn respond(
        &mut self,
        catalog: &GameCatalog,
        data: &Path,
        request: Message,
    ) -> Result<Vec<Message>, ServiceError> {
        if !matches!(request.command, -7 | -23 | -28 | -33 | -34 | 111) {
            return Ok(Vec::new());
        }
        match decode_request(request)? {
            ClientRequest::DetailedStats { pet } => Ok(vec![nro_services::encode_detailed_stats(
                &self.player,
                pet,
                0,
            )?]),
            ClientRequest::MagicTree { action: 2 } => {
                Ok(vec![nro_services::encode_magic_tree_state(
                    &self.player,
                    0,
                )?])
            }
            ClientRequest::MagicTree { .. } => Ok(vec![nro_services::encode_magic_tree_menu(
                self.player.magic_tree,
            )?]),
            ClientRequest::Move { x, y, .. } => {
                self.player.position.x = x;
                if let Some(y) = y {
                    self.player.position.y = y;
                }
                Ok(Vec::new())
            }
            ClientRequest::MapTemplate { map_id } => Ok(vec![encode_map_template(data, map_id)?]),
            ClientRequest::ChangeMapWaypoint => {
                let (map_id, position) = self.destination(catalog)?;
                let mut arriving = self.player.clone();
                arriving.map_id = map_id;
                arriving.position = position;
                let responses = vec![
                    encode_clear_map(),
                    encode_map_info(catalog, data, &arriving)?,
                ];
                self.player = arriving;
                self.map_changes += 1;
                Ok(responses)
            }
            _ => Ok(Vec::new()),
        }
    }

    fn destination(&self, catalog: &GameCatalog) -> Result<(MapId, Position), ServiceError> {
        if matches!(self.player.map_id.0, 45 | 46) && self.player.position.y >= 540 {
            return Ok((
                MapId(self.player.map_id.0 + 1),
                Position {
                    x: if self.player.map_id.0 == 45 { 420 } else { 636 },
                    y: 150,
                },
            ));
        }
        let waypoint = catalog
            .maps
            .get(&self.player.map_id)
            .and_then(|map| {
                map.waypoints.iter().find(|gate| {
                    self.player.position.x >= gate.min_x
                        && self.player.position.x <= gate.max_x
                        && self.player.position.y >= gate.min_y
                        && self.player.position.y <= gate.max_y
                })
            })
            .filter(|gate| gate.target_map_id.0 >= 0)
            .ok_or(ServiceError::InvalidState(
                "no available gate at this position",
            ))?;
        Ok((waypoint.target_map_id, waypoint.target_position))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuongbro_client_rust::{
        map_transition,
        protocol::{build_change_map_waypoint, build_get_map_offline, build_move},
        state::ScreenMode,
    };
    use nro_domain::{AccountId, Gender};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};
    use std::{fs, path::PathBuf, sync::OnceLock, time::SystemTime};

    fn data() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../server/data")
    }

    fn catalog() -> &'static GameCatalog {
        static CATALOG: OnceLock<GameCatalog> = OnceLock::new();
        CATALOG.get_or_init(|| GameCatalog::from_nosql_dir(&data()).unwrap())
    }

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(77),
                name: "MapPreview".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(77)).unwrap().unwrap();
        player.map_id = MapId(39);
        player.position = Position { x: 400, y: 384 };
        player
    }

    #[test]
    fn map_requests_follow_received_position_and_catalog_gate_targets() {
        let mut server = PreviewMapServer::new(player());
        for (source, target) in [(39, 21), (21, 0), (0, 21)] {
            let gate = catalog().maps[&MapId(source)]
                .waypoints
                .iter()
                .find(|gate| gate.target_map_id == MapId(target))
                .unwrap_or_else(|| panic!("missing catalog gate {source} -> {target}"));
            server
                .respond(
                    catalog(),
                    &data(),
                    build_move(gate.max_x, gate.max_y, false, true),
                )
                .unwrap();
            let response = server
                .respond(
                    catalog(),
                    &data(),
                    if source == 39 || gate.is_offline {
                        build_get_map_offline()
                    } else {
                        build_change_map_waypoint()
                    },
                )
                .unwrap();
            assert_eq!(
                response
                    .iter()
                    .map(|packet| packet.command)
                    .collect::<Vec<_>>(),
                [-22, -24]
            );
            assert_eq!(server.player.map_id, MapId(target));
            assert_eq!(server.player.position, gate.target_position);
        }
        assert_eq!(server.map_changes, 3);
    }

    #[test]
    fn invalid_portal_request_preserves_the_current_map_and_position() {
        let initial = player();
        let mut server = PreviewMapServer::new(initial.clone());
        assert!(
            server
                .respond(catalog(), &data(), build_get_map_offline())
                .is_err()
        );
        assert_eq!(server.player.map_id, initial.map_id);
        assert_eq!(server.player.position, initial.position);
        assert_eq!(server.map_changes, 0);
    }

    #[test]
    fn air_map_drops_use_the_live_server_destinations() {
        for (source, x) in [(45, 420), (46, 636)] {
            let mut player = player();
            player.map_id = MapId(source);
            player.position.y = 540;
            let server = PreviewMapServer::new(player);
            assert_eq!(
                server.destination(catalog()).unwrap(),
                (MapId(source + 1), Position { x, y: 150 })
            );
        }
    }

    #[test]
    fn cold_offline_portals_load_templates_and_release_controls_in_one_poll() {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("cuongbro-offline-map-{stamp}"));
        let mut assets = AssetStore::standalone(2, &root);
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.login.offline_preview = true;
        let (mut network, requests) = NetworkSession::local();
        let player = player();
        let mut packets = nro_services::encode_login_bootstrap(catalog(), &data()).unwrap();
        packets.push(nro_services::encode_map_update(catalog()).unwrap());
        packets
            .extend(nro_services::encode_client_ready(catalog(), &data(), &player, 237).unwrap());
        for packet in packets {
            dispatch_server_message(
                &mut state,
                &mut assets,
                &mut network,
                &packet.with_wide_numbers(true, true),
            );
        }
        let mut server = PreviewMapServer::new(player);
        assert!(
            server
                .poll(
                    catalog(),
                    &data(),
                    &requests,
                    &mut state,
                    &mut assets,
                    &mut network
                )
                .is_empty()
        );
        assert!(!state.map.is_loading);
        assert!(state.pending_map_info.is_none());
        assert_eq!(state.screen, ScreenMode::Game);

        map_transition::request(&mut state, &mut network, None);
        assert!(state.map.is_loading);
        let errors = server.poll(
            catalog(),
            &data(),
            &requests,
            &mut state,
            &mut assets,
            &mut network,
        );
        assert_eq!(errors.len(), 1);
        assert_eq!(state.map.map_id, 39);
        assert!(!state.map.is_loading);
        assert!(state.modal_notice.take().is_some());
        assert_eq!(state.screen, ScreenMode::Game);

        let gate = state
            .map
            .waypoints
            .iter()
            .max_by_key(|gate| gate.max_x)
            .unwrap()
            .clone();
        state.player.x = gate.max_x;
        state.player.y = gate.max_y;
        map_transition::request(&mut state, &mut network, Some(&gate));
        assert!(state.map.is_loading);
        assert!(assets.load_local_tile_map_data(21).is_none());
        assert!(
            server
                .poll(
                    catalog(),
                    &data(),
                    &requests,
                    &mut state,
                    &mut assets,
                    &mut network
                )
                .is_empty()
        );
        assert_eq!(state.map.map_id, 21);
        assert!(!state.map.is_loading);
        assert!(state.transition.started_at.is_none());
        assert!(state.pending_map_info.is_none());
        assert!(state.map.tmw > 0 && !state.map.tiles.is_empty());
        assert!(assets.load_local_tile_map_data(21).is_some());
        assert_eq!(server.map_changes, 1);
        assert!(requests.try_recv().is_err());
        for target in [0, 21] {
            let catalog_gate = catalog().maps[&MapId(state.map.map_id as i16)]
                .waypoints
                .iter()
                .find(|gate| gate.target_map_id == MapId(target))
                .unwrap();
            let gate = state
                .map
                .waypoints
                .iter()
                .find(|gate| {
                    gate.min_x == catalog_gate.min_x
                        && gate.max_x == catalog_gate.max_x
                        && gate.min_y == catalog_gate.min_y
                        && gate.max_y == catalog_gate.max_y
                })
                .unwrap()
                .clone();
            state.task = None;
            state.target = Default::default();
            state.player.x = ((i32::from(gate.min_x) + i32::from(gate.max_x)) / 2) as i16;
            state.player.y = gate.max_y;
            if gate.is_enter {
                cuongbro_client_rust::gameplay::interact_primary_target(&mut state, &mut network);
            } else {
                cuongbro_client_rust::gameplay::enter_waypoint(&mut state, &mut network, &gate);
            }
            assert!(state.map.is_loading);
            assert!(
                server
                    .poll(
                        catalog(),
                        &data(),
                        &requests,
                        &mut state,
                        &mut assets,
                        &mut network
                    )
                    .is_empty()
            );
            assert_eq!(state.map.map_id, i32::from(target));
            assert!(!state.map.is_loading);
        }
        assert_eq!(server.map_changes, 3);
        drop(assets);
        fs::remove_dir_all(root).unwrap();
    }
}
