use super::{
    RuntimeHandler, SessionState, reserve_zone_change_wait, same_clan_instance_family,
    unix_time_millis, zone_change_is_restricted,
};
use crate::logging::{self, Level};
use nro_domain::{MapId, PlayerSnapshot, Position, ZoneId};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    TaskDirectionContext, TaskProgressUpdate, advance_go_to_map_task, encode_hide_wait_dialog,
    encode_main_task, encode_next_sub_task, encode_notice, encode_player_death, encode_player_hp,
    encode_task_count_update, encode_zone_list, task_direction_hint_with_map_width,
};
use nro_world::{WorldCommand, WorldError};
use std::time::{Duration, Instant};

impl RuntimeHandler {
    pub(crate) fn handle_open_zone_list(&self, session: SessionContext) -> Vec<Message> {
        let Some((_, map_id, _, position)) = self.active_player_location(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi đổi khu");
        };
        self.anti_cheat.reset_position(session.id, position);
        let catalog = self.catalog();
        let Some(map) = catalog.maps.get(&map_id) else {
            return Self::notice("Bản đồ hiện tại không khả dụng");
        };
        if zone_change_is_restricted(map.id, map.map_type) {
            return Self::notice("Không thể đổi khu tại bản đồ này");
        }
        let populations = self
            .sessions
            .lock()
            .expect("session state poisoned")
            .zone_populations(map_id);
        vec![encode_zone_list(map, &populations)]
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn handle_move(
        &self,
        session: SessionContext,
        x: i16,
        y: Option<i16>,
    ) -> Vec<Message> {
        let (player_id, map_id, mut position, previous_position) = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            if player.hp <= 0 {
                return vec![
                    encode_player_hp(player),
                    encode_player_death(player.id, player.position),
                ];
            }
            (
                player.id,
                player.map_id,
                nro_domain::Position {
                    x,
                    y: y.unwrap_or(player.position.y),
                },
                player.position,
            )
        };
        self.interrupt_energy_recharge(session.id, "moved");
        let (mut bound_max_x, mut bound_max_y) = (4096_i16, 4096_i16);
        if let Some(map) = self.catalog().maps.get(&map_id) {
            match self.map_geometries.load(map_id, map.tile_id) {
                Ok(geometry) => {
                    let max_x = geometry.width_pixels().saturating_sub(24).max(24);
                    let max_y = if matches!(map_id.0, 45 | 46) {
                        i16::MAX
                    } else {
                        geometry.height_pixels().saturating_add(24)
                    };
                    bound_max_x = max_x;
                    bound_max_y = max_y;
                    position.x = position.x.clamp(24, max_x);
                    position.y = position.y.clamp(-24, max_y);
                }
                Err(error) => logging::event(
                    Level::Warn,
                    "world",
                    "move_geometry_unavailable",
                    &[
                        ("player_id", player_id.to_string()),
                        ("map_id", map_id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
        match self.anti_cheat.check_move(
            session.id,
            player_id,
            x,
            y.unwrap_or(previous_position.y),
            bound_max_x,
            bound_max_y,
        ) {
            crate::runtime::anti_cheat::MoveCheckResult::Allow => {}
            crate::runtime::anti_cheat::MoveCheckResult::Drop => return Vec::new(),
            crate::runtime::anti_cheat::MoveCheckResult::Kick => {
                self.kick_session(session.id, "Phát hiện hành vi di chuyển bất thường.");
                return Vec::new();
            }
        }
        match self.world.execute(WorldCommand::Move {
            player_id,
            position,
        }) {
            Ok(response) => {
                if let Some(SessionState::Active(player)) = self
                    .sessions
                    .lock()
                    .expect("session state poisoned")
                    .get_mut(&session.id)
                {
                    player.position = position;
                }
                self.update_black_ball_holder_position(player_id, position);
                self.dispatch_world_updates(response.updates);
                if logging::enabled(Level::Debug) {
                    logging::event(
                        Level::Debug,
                        "world",
                        "move_accepted",
                        &[
                            ("session_id", session.id.to_string()),
                            ("player_id", player_id.to_string()),
                            ("map_id", map_id.to_string()),
                            (
                                "from",
                                format!("{},{}", previous_position.x, previous_position.y),
                            ),
                            ("to", format!("{},{}", position.x, position.y)),
                        ],
                    );
                }
                let personal_drop_player = {
                    let mut sessions = self.sessions.lock().expect("session state poisoned");
                    match sessions.get_mut(&session.id) {
                        Some(SessionState::Active(player)) => {
                            player.refresh_magic_tree_at(unix_time_millis());
                            (map_id == MapId(52)).then(|| player.clone())
                        }
                        _ => None,
                    }
                };
                let mut responses = personal_drop_player.map_or_else(Vec::new, |player| {
                    self.personal_drop_update_messages(session, &player)
                });
                responses.extend(self.apply_go_to_map_task(session));
                responses
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "move_rejected",
                    &[
                        ("player_id", player_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                if matches!(error, WorldError::PlayerDead(id) if id == player_id)
                    && let Some(player) = self.active_player(session.id)
                    && player.id == player_id
                    && player.map_id == map_id
                    && player.hp <= 0
                {
                    return vec![
                        encode_player_hp(&player),
                        encode_player_death(player.id, player.position),
                    ];
                }
                Vec::new()
            }
        }
    }

    pub(crate) fn handle_finish_load_map(&self, session: SessionContext) -> Vec<Message> {
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập để hoàn tất tải bản đồ");
        };
        logging::event(
            Level::Info,
            "world",
            "map_load_finished",
            &[
                ("session_id", session.id.to_string()),
                ("player_id", player.id.to_string()),
                ("map_id", player.map_id.to_string()),
                ("zone_id", player.zone_id.to_string()),
                (
                    "position",
                    format!("{},{}", player.position.x, player.position.y),
                ),
            ],
        );
        let mut responses = vec![self.task_count_message(&player)];
        responses.extend(self.apply_go_to_map_task(session));
        if let Some(current) = self.active_player(session.id)
            && current.map_id == MapId(47)
            && matches!((current.main_task.id, current.main_task.index), (9, 1) | (10, 1))
        {
            self.ensure_karin_quest_boss_spawned(&current, crate::world_bosses::TAU_PAY_PAY_BOSS_ID);
        }
        self.append_own_pet_presence(&player, &mut responses);
        if player.hp <= 0 {
            responses.push(encode_player_hp(&player));
            responses.push(encode_player_death(player.id, player.position));
        }
        responses
    }

    pub(crate) fn apply_go_to_map_task(&self, session: SessionContext) -> Vec<Message> {
        let (player, update) = {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(player)) = sessions.get_mut(&session.id) else {
                return Vec::new();
            };
            let update = match advance_go_to_map_task(&self.catalog(), player, unix_time_millis()) {
                Ok(update) => update,
                Err(error) => {
                    logging::event(
                        Level::Warn,
                        "task",
                        "go_to_map_progress_rejected",
                        &[
                            ("player_id", player.id.to_string()),
                            ("map_id", player.map_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    return Vec::new();
                }
            };
            match update {
                TaskProgressUpdate::NoChange => return Vec::new(),
                TaskProgressUpdate::NextSubTask => return vec![encode_next_sub_task()],
                TaskProgressUpdate::CountUpdated | TaskProgressUpdate::NextMainTask => {}
            }
            (player.as_ref().clone(), update)
        };

        self.task_progress_messages(session, &player, update, "go_to_map_task_progress")
    }

    pub(crate) fn task_progress_messages(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        update: TaskProgressUpdate,
        failure_context: &'static str,
    ) -> Vec<Message> {
        match update {
            TaskProgressUpdate::NoChange => Vec::new(),
            TaskProgressUpdate::CountUpdated => vec![self.task_count_message(player)],
            TaskProgressUpdate::NextSubTask => vec![encode_next_sub_task()],
            TaskProgressUpdate::NextMainTask => match encode_main_task(&self.catalog(), player) {
                Ok(message) => vec![message],
                Err(error) => Self::protocol_failure(session, failure_context, &error),
            },
        }
    }

    pub(crate) fn task_count_message(&self, player: &PlayerSnapshot) -> Message {
        let hint = task_direction_hint_with_map_width(&self.catalog(), player, |map_id| {
            self.map_geometries.map_width_pixels(map_id)
        });
        encode_task_count_update(player.main_task.count, hint.x, hint.y)
    }

    pub(super) fn owner_task_count_message(&self, session_id: u64) -> Option<Message> {
        let context =
            self.with_active_player(session_id, |player| TaskDirectionContext::from(player))?;
        let hint = context.hint_with_map_width(&self.catalog(), |map_id| {
            self.map_geometries.map_width_pixels(map_id)
        });
        Some(encode_task_count_update(
            context.main_task.count,
            hint.x,
            hint.y,
        ))
    }

    pub(crate) fn zone_change_cooldown_messages(remaining: Duration) -> Vec<Message> {
        let wait_secs = remaining.as_millis().div_ceil(1_000).max(1);
        let mut messages = vec![encode_hide_wait_dialog()];
        if let Ok(notice) = encode_notice(&format!(
            "Không thể chuyển khu lúc này, vui lòng chờ {wait_secs} giây nữa."
        )) {
            messages.push(notice);
        }
        messages
    }

    pub(crate) fn handle_change_zone(&self, session: SessionContext, zone: i8) -> Vec<Message> {
        self.interrupt_energy_recharge(session.id, "zone_change");
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi đổi khu");
        };
        self.anti_cheat.reset_position(session.id, player.position);
        let catalog = self.catalog();
        let Some(map) = catalog.maps.get(&player.map_id) else {
            return Self::notice("Bản đồ hiện tại không khả dụng");
        };
        if zone_change_is_restricted(map.id, map.map_type) {
            return Self::notice("Không thể đổi khu tại bản đồ này");
        }
        if let Some(remaining) = reserve_zone_change_wait(
            &mut self
                .last_zone_changes
                .lock()
                .expect("zone change registry poisoned"),
            session.id,
            Instant::now(),
        ) {
            return Self::zone_change_cooldown_messages(remaining);
        }
        let player_id = player.id;
        match self.world.execute(WorldCommand::ChangeZone {
            player_id,
            zone_id: ZoneId(i16::from(zone)),
        }) {
            Ok(response) => {
                if let Some(location) = response.location {
                    self.sessions
                        .lock()
                        .expect("session state poisoned")
                        .set_location(session.id, location.map_id, location.zone_id, None);
                }
                self.dispatch_world_updates_except_player(response.updates, player_id);
                self.active_player(session.id).map_or_else(
                    || Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại"),
                    |player| self.map_arrival_messages(session, &player),
                )
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "change_zone_rejected",
                    &[
                        ("player_id", player_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Khu này không khả dụng hoặc đã đầy")
            }
        }
    }

    pub(crate) fn handle_change_map_waypoint(&self, session: SessionContext) -> Vec<Message> {
        self.interrupt_energy_recharge(session.id, "waypoint_change");
        let Some(player) = self.active_player(session.id) else {
            return Self::notice("Bạn cần đăng nhập trước khi chuyển bản đồ");
        };
        self.anti_cheat.reset_position(session.id, player.position);
        let karin_vertical_drop = if matches!(player.map_id.0, 45 | 46) && player.position.y >= 540
        {
            let next_map = MapId(player.map_id.0 + 1);
            let next_pos = if player.map_id.0 == 45 {
                Position { x: 420, y: 150 }
            } else {
                Position { x: 636, y: 150 }
            };
            Some((next_map, next_pos))
        } else {
            None
        };

        let waypoint = if karin_vertical_drop.is_none() {
            self.catalog()
                .maps
                .get(&player.map_id)
                .and_then(|map| {
                    map.waypoints.iter().find(|waypoint| {
                        player.position.x >= waypoint.min_x
                            && player.position.x <= waypoint.max_x
                            && player.position.y >= waypoint.min_y
                            && player.position.y <= waypoint.max_y
                    })
                })
                .cloned()
        } else {
            None
        };

        let (target_map, target_position) = if let Some(wp) = waypoint {
            if wp.target_map_id.0 < 0 {
                return Self::notice("Lối chuyển bản đồ này không khả dụng");
            }
            (wp.target_map_id, wp.target_position)
        } else if let Some((drop_map, drop_pos)) = karin_vertical_drop {
            (drop_map, drop_pos)
        } else {
            return Self::notice("Hãy đến lối đi trước khi chuyển bản đồ");
        };

        if nro_domain::is_home_map(target_map)
            && target_map != nro_domain::home_map_for_gender(player.gender)
        {
            return Self::notice("Không thể vào nhà của người khác");
        }

        if (super::RED_RIBBON_FIRST_MAP..=super::RED_RIBBON_LAST_MAP).contains(&target_map.0) {
            if !same_clan_instance_family(player.map_id, target_map)
                || !self.red_ribbon_zone_is_active(&player, unix_time_millis())
            {
                return Self::notice("Hãy gặp Lính canh để vào Doanh trại của bang hội");
            }
            return self
                .handle_clan_instance_map_change(
                    session,
                    &player,
                    target_map,
                    player.zone_id,
                    target_position,
                )
                .1;
        }
        match self.world.execute(WorldCommand::ChangeMap {
            player_id: player.id,
            map_id: target_map,
            position: target_position,
            preferred_zone: same_clan_instance_family(player.map_id, target_map)
                .then_some(player.zone_id),
        }) {
            Ok(response) => {
                if let Some(location) = response.location {
                    self.sessions
                        .lock()
                        .expect("session state poisoned")
                        .set_location(
                            session.id,
                            location.map_id,
                            location.zone_id,
                            Some(target_position),
                        );
                }
                self.dispatch_world_updates_except_player(response.updates, player.id);
                self.active_player(session.id).map_or_else(
                    || Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại"),
                    |active| self.map_arrival_messages(session, &active),
                )
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "world",
                    "change_map_rejected",
                    &[
                        ("player_id", player.id.to_string()),
                        ("target_map", target_map.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Bản đồ đích không khả dụng hoặc đã đầy")
            }
        }
    }
}
