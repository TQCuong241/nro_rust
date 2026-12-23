use super::{RuntimeHandler, SessionState, unix_time_millis};
use crate::logging::{self, Level};
use nro_domain::{AccountId, Gender, PlayerId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_persistence::{AccountRecord, AccountRepository, NewPlayer, PlayerRepository};
use nro_protocol::Message;
use nro_services::{
    AuthService, CreatePlayerOutcome, LoginOutcome, encode_background_data,
    encode_create_character_prompt, encode_game_versions_with, encode_have_pet,
    encode_intrinsic_info, encode_login_bootstrap_with, encode_login_player_state,
    encode_main_task, encode_max_stamina, encode_nang_dong, encode_ok_notice,
    encode_player_stamina, encode_top_rank,
};
use nro_world::WorldCommand;
use std::{
    sync::{Arc, Mutex, atomic::Ordering},
    time::{Duration, Instant},
};

pub(crate) const LOGIN_ATTEMPT_WINDOW: Duration = Duration::from_mins(1);
pub(crate) const LOGIN_ATTEMPTS_PER_IP: usize = 10;
pub(crate) const LOGIN_GATE_COUNT: usize = 64;
#[cfg(test)]
#[path = "post_fix_audit.rs"]
mod post_fix_audit;
static LOGIN_GATES: [Mutex<()>; LOGIN_GATE_COUNT] = [const { Mutex::new(()) }; LOGIN_GATE_COUNT];

pub(crate) fn account_login_gate(account_id: AccountId) -> &'static Mutex<()> {
    let gate_count = u64::try_from(LOGIN_GATE_COUNT).expect("login gate count fits u64");
    let index = usize::try_from(account_id.0.unsigned_abs() % gate_count)
        .expect("login gate index fits usize");
    &LOGIN_GATES[index]
}

impl RuntimeHandler {
    pub(crate) fn record_login_failure(&self, ip: std::net::IpAddr) {
        self.login_attempts
            .lock()
            .expect("login attempt limiter poisoned")
            .record(ip, Instant::now(), LOGIN_ATTEMPT_WINDOW);
    }

    pub(crate) fn has_newer_account_session(&self, account_id: AccountId, session_id: u64) -> bool {
        self.sessions
            .lock()
            .expect("session state poisoned")
            .sessions_for_account(account_id)
            .into_iter()
            .any(|candidate| candidate > session_id)
    }

    pub(crate) fn session_request_gate(&self, session_id: u64) -> Arc<Mutex<()>> {
        self.session_request_gates.gate(session_id)
    }

    pub(crate) fn session_is_closing(&self, session_id: u64) -> bool {
        self.outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session_id)
            .is_some_and(|sender| !sender.is_active())
    }

    pub(crate) fn request_session_close(&self, session_id: u64) {
        let sender = self
            .outbound
            .read()
            .expect("outbound registry poisoned")
            .get(&session_id)
            .cloned();
        if let Some(sender) = sender {
            let _ = sender.request_close();
        }
    }

    pub(crate) fn clear_session_runtime_state(&self, session_id: u64) {
        self.interrupt_energy_recharge(session_id, "session_cleared");
        self.resource_downloads
            .lock()
            .expect("resource download limiter poisoned")
            .finish(session_id);
        self.last_zone_changes
            .lock()
            .expect("zone change registry poisoned")
            .remove(&session_id);
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .remove(&session_id);
        self.pending_inputs
            .lock()
            .expect("pending input registry poisoned")
            .remove(&session_id);
        self.global_chat
            .lock()
            .expect("global chat state poisoned")
            .remove_session(session_id);
        self.last_private_chats
            .lock()
            .expect("private chat cooldown registry poisoned")
            .remove(&session_id);
        self.last_pea_uses
            .lock()
            .expect("pea cooldown registry poisoned")
            .remove(&session_id);
        self.last_item_picks
            .lock()
            .expect("map item cooldown registry poisoned")
            .remove(&session_id);
        self.update_session_vip(session_id, None);
        self.update_session_account_active(session_id, false);
        let departed = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .remove_session(session_id);
        if let Some(summon) = departed {
            self.notify_shenron_departure(summon);
        }
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .remove(&session_id);
    }

    pub(crate) fn rollback_login_session(&self, session: SessionContext) {
        self.sync_pet_fusion_remaining_for_session(session.id, Instant::now());
        self.cancel_trade_for_disconnected_session(session.id);
        let state = {
            let _save_guard = self
                .persistence_lock
                .lock()
                .expect("persistence lock poisoned");
            let state = self
                .sessions
                .lock()
                .expect("session state poisoned")
                .remove(session.id);
            if let (Some(repository), Some(SessionState::Active(player))) =
                (&self.repository, &state)
            {
                match repository.save(player, player.version) {
                    Ok(_) => {
                        self.pending_saves
                            .lock()
                            .expect("pending save registry poisoned")
                            .remove(&player.id);
                    }
                    Err(error) => {
                        self.queue_pending_save(player);
                        logging::event(
                            Level::Error,
                            "persistence",
                            "login_rollback_save_failed",
                            &[
                                ("session_id", session.id.to_string()),
                                ("player_id", player.id.to_string()),
                                ("queued_retry", true.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                    }
                }
            }
            state
        };
        self.clear_session_runtime_state(session.id);
        if let Some(SessionState::Active(player)) = state {
            if let Some(owner) = super::SessionPlayerOwner::from_active(&player) {
                self.remove_mabu_for_owner(&owner);
            }
            match self.world.execute(WorldCommand::LeaveSession {
                player_id: player.id,
                session_id: session.id,
            }) {
                Ok(response) => self.dispatch_world_updates(response.updates),
                Err(error) => logging::event(
                    Level::Error,
                    "world",
                    "login_rollback_world_leave_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                ),
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn evict_existing_account_sessions(
        &self,
        replacement_session_id: u64,
        account_id: AccountId,
        player_id: Option<PlayerId>,
    ) {
        let matching_ids = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let mut matching_ids = sessions.sessions_for_account(account_id);
            if let Some(player_id) = player_id
                && let Some(session_id) = sessions.session_for_player(player_id)
                && !matching_ids.contains(&session_id)
            {
                matching_ids.push(session_id);
            }
            matching_ids.retain(|session_id| *session_id != replacement_session_id);
            matching_ids
        };

        for old_sid in &matching_ids {
            self.kick_session(
                *old_sid,
                "Tài khoản của bạn đã bị đăng xuất do có người đăng nhập ở nơi khác.",
            );
        }

        for old_sid in matching_ids {
            let request_gate = self.session_request_gate(old_sid);
            let _request_guard = request_gate.lock().expect("session request gate poisoned");
            self.sync_pet_fusion_remaining_for_session(old_sid, Instant::now());
            self.cancel_trade_for_disconnected_session(old_sid);
            let state = {
                let _save_guard = self
                    .persistence_lock
                    .lock()
                    .expect("persistence lock poisoned");
                let state = self
                    .sessions
                    .lock()
                    .expect("session state poisoned")
                    .remove(old_sid);
                if let (Some(repository), Some(SessionState::Active(player))) =
                    (&self.repository, &state)
                {
                    match repository.save(player, player.version) {
                        Ok(_) => {
                            self.pending_saves
                                .lock()
                                .expect("pending save registry poisoned")
                                .remove(&player.id);
                        }
                        Err(error) => {
                            self.queue_pending_save(player);
                            logging::event(
                                Level::Error,
                                "persistence",
                                "evict_save_failed",
                                &[
                                    ("old_session_id", old_sid.to_string()),
                                    ("account_id", player.account_id.to_string()),
                                    ("player_id", player.id.to_string()),
                                    ("player_name", player.name.clone()),
                                    ("map_id", player.map_id.to_string()),
                                    ("zone_id", player.zone_id.to_string()),
                                    (
                                        "position",
                                        format!("{},{}", player.position.x, player.position.y),
                                    ),
                                    ("version", player.version.to_string()),
                                    ("queued_retry", true.to_string()),
                                    ("error", error.to_string()),
                                ],
                            );
                        }
                    }
                }
                state
            };
            let Some(state) = state else {
                continue;
            };
            self.clear_session_runtime_state(old_sid);
            logging::event(
                Level::Info,
                "auth",
                "account_session_evicted",
                &[
                    ("old_session_id", old_sid.to_string()),
                    ("replacement_session_id", replacement_session_id.to_string()),
                    ("account_id", account_id.to_string()),
                ],
            );
            if let SessionState::Active(player) = &state {
                if let Some(owner) = super::SessionPlayerOwner::from_active(player) {
                    self.remove_mabu_for_owner(&owner);
                }
            }

            if let SessionState::Active(player) = state {
                match self.world.execute(WorldCommand::LeaveSession {
                    player_id: player.id,
                    session_id: old_sid,
                }) {
                    Ok(response) => self.dispatch_world_updates(response.updates),
                    Err(error) => logging::event(
                        Level::Error,
                        "world",
                        "evict_world_leave_failed",
                        &[
                            ("old_session_id", old_sid.to_string()),
                            ("account_id", player.account_id.to_string()),
                            ("player_id", player.id.to_string()),
                            ("player_name", player.name.clone()),
                            ("map_id", player.map_id.to_string()),
                            ("zone_id", player.zone_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    #[allow(dead_code)]
    pub(crate) fn handle_register_account(
        &self,
        session: SessionContext,
        username: &str,
        password: &str,
    ) -> Vec<Message> {
        let Some(repository) = &self.repository else {
            return encode_ok_notice("Hệ thống database tạm thời không khả dụng.")
                .map_or_else(|_| Vec::new(), |m| vec![m]);
        };
        let username = username.trim();
        let password = password.trim();
        if username.len() < 4 || username.len() > 20 {
            return encode_ok_notice("Tài khoản phải từ 4 đến 20 ký tự.")
                .map_or_else(|_| Vec::new(), |m| vec![m]);
        }
        if password.len() < 5 || password.len() > 32 {
            return encode_ok_notice("Mật khẩu phải từ 5 đến 32 ký tự.")
                .map_or_else(|_| Vec::new(), |m| vec![m]);
        }
        match repository.register_account(username, password) {
            Ok(nro_persistence::AccountRegistrationOutcome::Created(_)) => {
                logging::event(
                    Level::Info,
                    "auth",
                    "account_registered",
                    &[
                        ("session_id", session.id.to_string()),
                        ("username", username.to_owned()),
                    ],
                );
                encode_ok_notice("Đăng ký tài khoản thành công! Bạn có thể đăng nhập ngay.")
                    .map_or_else(|_| Vec::new(), |m| vec![m])
            }
            Ok(nro_persistence::AccountRegistrationOutcome::UsernameTaken) => {
                encode_ok_notice("Tài khoản đã tồn tại. Vui lòng chọn tên khác.")
                    .map_or_else(|_| Vec::new(), |m| vec![m])
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "auth",
                    "account_registration_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("username", username.to_owned()),
                        ("error", error.to_string()),
                    ],
                );
                encode_ok_notice("Đăng ký thất bại, vui lòng thử lại sau.")
                    .map_or_else(|_| Vec::new(), |m| vec![m])
            }
        }
    }

    pub(crate) fn handle_login(
        &self,
        session: SessionContext,
        username: &str,
        password: &str,
    ) -> Vec<Message> {
        let started_at = Instant::now();
        let ip_str = session.peer_addr.ip().to_string();
        logging::event(
            Level::Info,
            "auth",
            "login_started",
            &[
                ("session_id", session.id.to_string()),
                ("ip", ip_str.clone()),
                ("peer", ip_str.clone()),
                ("username", username.to_owned()),
            ],
        );
        if self
            .sessions
            .lock()
            .expect("session state poisoned")
            .get(&session.id)
            .is_some()
        {
            logging::event(
                Level::Warn,
                "auth",
                "login_wrong_state",
                &[
                    ("session_id", session.id.to_string()),
                    ("ip", ip_str.clone()),
                    ("peer", ip_str.clone()),
                    ("username", username.to_owned()),
                    ("reason", "session_already_authenticated".to_owned()),
                ],
            );
            return Self::login_failure_messages("Kết nối này đã đăng nhập rồi.");
        }
        if self.maintenance.load(Ordering::Acquire) {
            let message = self
                .maintenance_message
                .read()
                .expect("maintenance message poisoned")
                .clone();
            return self.reject_login(
                session,
                username,
                "login_maintenance_rejected",
                "maintenance",
                None,
                &message,
            );
        }
        if self
            .login_attempts
            .lock()
            .expect("login attempt limiter poisoned")
            .is_blocked(
                session.peer_addr.ip(),
                Instant::now(),
                LOGIN_ATTEMPTS_PER_IP,
                LOGIN_ATTEMPT_WINDOW,
            )
        {
            return self.reject_login(
                session,
                username,
                "login_rate_limited",
                "rate_limited",
                None,
                "Bạn đăng nhập quá nhiều lần. Vui lòng thử lại sau 1 phút.",
            );
        }
        let Some(repository) = &self.repository else {
            return self.reject_login(
                session,
                username,
                "database_not_configured",
                "persistence_not_configured",
                None,
                "Máy chủ chưa cấu hình dữ liệu đăng nhập.",
            );
        };
        let service = AuthService::new(Arc::clone(repository), Arc::clone(repository));
        match service.login_detailed(username, password) {
            Ok(LoginOutcome::PasswordMismatch) => {
                self.record_login_failure(session.peer_addr.ip());
                self.reject_login(
                    session,
                    username,
                    "invalid_credentials",
                    "password_mismatch",
                    Some(true),
                    "Tài khoản hoặc mật khẩu không chính xác.",
                )
            }
            Ok(LoginOutcome::AccountNotFound) => {
                let username_trimmed = username.trim();
                let password_trimmed = password.trim();
                if (3..=20).contains(&username_trimmed.len())
                    && (3..=32).contains(&password_trimmed.len())
                {
                    if let Ok(nro_persistence::AccountRegistrationOutcome::Created(new_account)) =
                        repository.register_account(username_trimmed, password_trimmed)
                    {
                        logging::event(
                            Level::Info,
                            "auth",
                            "auto_account_registered_on_login",
                            &[
                                ("session_id", session.id.to_string()),
                                ("username", username.to_owned()),
                            ],
                        );
                        return self.handle_character_required(session, &new_account);
                    }
                }
                self.record_login_failure(session.peer_addr.ip());
                self.reject_login(
                    session,
                    username,
                    "invalid_credentials",
                    "account_missing",
                    Some(false),
                    "Tài khoản hoặc mật khẩu không chính xác.",
                )
            }
            Ok(LoginOutcome::InvalidCredentials) => {
                self.record_login_failure(session.peer_addr.ip());
                self.reject_login(
                    session,
                    username,
                    "invalid_credentials",
                    "credential_check_unavailable",
                    None,
                    "Tài khoản hoặc mật khẩu không chính xác.",
                )
            }
            Ok(LoginOutcome::Banned) => {
                self.record_login_failure(session.peer_addr.ip());
                self.reject_login(
                    session,
                    username,
                    "account_banned",
                    "account_banned",
                    Some(true),
                    "Tài khoản đã bị khóa.",
                )
            }
            Ok(LoginOutcome::NeedsCharacter(account)) => {
                self.handle_character_required(session, &account)
            }
            Ok(LoginOutcome::Ready { account, player }) => {
                self.handle_login_ready(session, &account, player)
            }
            Err(error) => {
                logging::event(
                    Level::Error,
                    "auth",
                    "login_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("ip", ip_str.clone()),
                        ("peer", ip_str.clone()),
                        ("username", username.to_owned()),
                        ("stage", "authenticate_or_player_load".to_owned()),
                        ("elapsed_ms", started_at.elapsed().as_millis().to_string()),
                        ("error", error.to_string()),
                    ],
                );
                self.reject_login(
                    session,
                    username,
                    "login_persistence_unavailable",
                    "authenticate_or_player_load_failed",
                    None,
                    "Không thể kiểm tra tài khoản lúc này. Vui lòng thử lại sau.",
                )
            }
        }
    }

    pub(crate) fn reject_login(
        &self,
        session: SessionContext,
        username: &str,
        event: &'static str,
        reason: &'static str,
        account_found: Option<bool>,
        notice: &str,
    ) -> Vec<Message> {
        self.update_session_vip(session.id, None);
        self.update_session_account_active(session.id, false);
        let ip_str = session.peer_addr.ip().to_string();
        let mut fields = vec![
            ("session_id", session.id.to_string()),
            ("ip", ip_str.clone()),
            ("peer", ip_str),
            ("username", username.to_owned()),
            ("reason", reason.to_owned()),
        ];
        if let Some(account_found) = account_found {
            fields.push(("account_found", account_found.to_string()));
        }
        logging::event(Level::Warn, "auth", event, &fields);
        Self::login_failure_messages(notice)
    }

    pub(crate) fn handle_character_required(
        &self,
        session: SessionContext,
        account: &AccountRecord,
    ) -> Vec<Message> {
        let login_guard = account_login_gate(account.id)
            .lock()
            .expect("account login gate poisoned");
        if self.has_newer_account_session(account.id, session.id) {
            logging::event(
                Level::Info,
                "auth",
                "stale_login_superseded",
                &[
                    ("session_id", session.id.to_string()),
                    ("account_id", account.id.to_string()),
                    ("username", account.username.clone()),
                ],
            );
            self.kick_session(
                session.id,
                "Tài khoản của bạn đã bị đăng xuất do có người đăng nhập ở nơi khác.",
            );
            return Vec::new();
        }
        self.evict_existing_account_sessions(session.id, account.id, None);
        if let Some(repository) = &self.repository {
            match repository.load_by_account(account.id) {
                Ok(Some(player)) => {
                    logging::event(
                        Level::Info,
                        "auth",
                        "character_required_refreshed_to_ready",
                        &[
                            ("session_id", session.id.to_string()),
                            ("account_id", account.id.to_string()),
                            ("username", account.username.clone()),
                            ("player_id", player.id.to_string()),
                        ],
                    );
                    drop(login_guard);
                    return self.handle_login_ready(session, account, Box::new(player));
                }
                Ok(None) => {}
                Err(error) => {
                    logging::event(
                        Level::Error,
                        "persistence",
                        "character_required_refresh_failed",
                        &[
                            ("session_id", session.id.to_string()),
                            ("account_id", account.id.to_string()),
                            ("username", account.username.clone()),
                            ("error", error.to_string()),
                        ],
                    );
                    drop(login_guard);
                    return self.reject_login(
                        session,
                        &account.username,
                        "character_required_refresh_failed",
                        "player_refresh_failed",
                        Some(true),
                        "Không thể kiểm tra dữ liệu nhân vật. Vui lòng thử lại sau.",
                    );
                }
            }
        }
        self.update_session_vip(session.id, Some(account.vip_level));
        self.update_session_account_active(session.id, account.active);
        if let Some(repository) = &self.repository {
            let ip_str = session.peer_addr.ip().to_string();
            let now_str = unix_time_millis().to_string();
            let _ = repository.update_login_metadata(account.id, 1, Some(&ip_str), Some(&now_str));
        }
        self.sessions
            .lock()
            .expect("session state poisoned")
            .insert(session.id, SessionState::NeedsCharacter(account.id));
        logging::event(
            Level::Info,
            "auth",
            "character_required",
            &[("session_id", session.id.to_string())],
        );
        encode_game_versions_with(&self.catalog(), self.game_versions).map_or_else(
            |error| {
                logging::event(
                    Level::Error,
                    "protocol",
                    "character_prompt_encode_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("account_id", account.id.to_string()),
                        ("username", account.username.clone()),
                        ("error", error.to_string()),
                    ],
                );
                self.rollback_login_session(session);
                Self::login_failure_messages(
                    "Không thể chuẩn bị dữ liệu đăng nhập. Vui lòng thử lại.",
                )
            },
            |version| {
                vec![
                    version,
                    encode_background_data(&self.catalog()),
                    encode_create_character_prompt(),
                ]
            },
        )
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn handle_login_ready(
        &self,
        session: SessionContext,
        account: &AccountRecord,
        mut player: Box<PlayerSnapshot>,
    ) -> Vec<Message> {
        let _login_guard = account_login_gate(account.id)
            .lock()
            .expect("account login gate poisoned");
        if self.has_newer_account_session(account.id, session.id) {
            logging::event(
                Level::Info,
                "auth",
                "stale_login_superseded",
                &[
                    ("session_id", session.id.to_string()),
                    ("account_id", account.id.to_string()),
                    ("username", account.username.clone()),
                ],
            );
            self.kick_session(
                session.id,
                "Tài khoản của bạn đã bị đăng xuất do có người đăng nhập ở nơi khác.",
            );
            return Vec::new();
        }
        self.evict_existing_account_sessions(session.id, account.id, Some(player.id));
        if let Some(repository) = &self.repository {
            match self.retry_pending_player(repository, player.id) {
                Ok(Some(pending)) => player = Box::new(pending),
                Ok(None) => match repository.load_by_account(account.id) {
                    Ok(Some(fresh)) => player = Box::new(fresh),
                    Ok(None) => {
                        logging::event(
                            Level::Error,
                            "persistence",
                            "login_player_reload_missing",
                            &[
                                ("session_id", session.id.to_string()),
                                ("account_id", account.id.to_string()),
                                ("username", account.username.clone()),
                                ("player_id", player.id.to_string()),
                            ],
                        );
                        return self.reject_login(
                            session,
                            &account.username,
                            "player_reload_missing",
                            "player_reload_missing",
                            Some(true),
                            "Không tìm thấy dữ liệu nhân vật. Vui lòng liên hệ quản trị viên.",
                        );
                    }
                    Err(error) => {
                        logging::event(
                            Level::Error,
                            "persistence",
                            "login_player_reload_failed",
                            &[
                                ("session_id", session.id.to_string()),
                                ("account_id", account.id.to_string()),
                                ("username", account.username.clone()),
                                ("player_id", player.id.to_string()),
                                ("error", error.to_string()),
                            ],
                        );
                        return self.reject_login(
                            session,
                            &account.username,
                            "player_reload_failed",
                            "player_reload_failed",
                            Some(true),
                            "Không thể tải dữ liệu nhân vật. Vui lòng thử lại sau.",
                        );
                    }
                },
                Err(error) => {
                    logging::event(
                        Level::Error,
                        "persistence",
                        "login_pending_save_failed",
                        &[
                            ("session_id", session.id.to_string()),
                            ("player_id", player.id.to_string()),
                            ("error", error.to_string()),
                        ],
                    );
                    return self.reject_login(
                        session,
                        &account.username,
                        "pending_save_unavailable",
                        "pending_save_unavailable",
                        Some(true),
                        "Phiên chơi trước vẫn đang được lưu. Vui lòng thử lại sau.",
                    );
                }
            }
        }
        self.update_session_vip(session.id, Some(account.vip_level));
        self.update_session_account_active(session.id, account.active);
        if let Some(repository) = &self.repository {
            let ip_str = session.peer_addr.ip().to_string();
            let now_str = unix_time_millis().to_string();
            let _ = repository.update_login_metadata(account.id, 1, Some(&ip_str), Some(&now_str));
        }
        let mut player = player;
        self.reconcile_player_clan_membership(&mut player);
        if (super::RED_RIBBON_FIRST_MAP..=super::RED_RIBBON_LAST_MAP).contains(&player.map_id.0) {
            player.map_id = nro_domain::MapId(27);
            player.zone_id = nro_domain::ZoneId(0);
            player.position = nro_domain::Position { x: 1_452, y: 336 };
        } else if matches!(player.map_id.0, 113 | 129) && player.zone_id.0 != 0 {
            player.zone_id = nro_domain::ZoneId(0);
            player.position = nro_domain::Position { x: 384, y: 360 };
        }
        let player_id = player.id;
        let player_account_id = player.account_id;
        let player_name = player.name.clone();
        let player_map_id = player.map_id;
        let player_zone_id = player.zone_id;
        let player_position = player.position;
        let player_version = player.version;
        if !self.activate_player(session, player) {
            self.update_session_vip(session.id, None);
            self.update_session_account_active(session.id, false);
            logging::event(
                Level::Error,
                "auth",
                "login_player_activation_failed",
                &[
                    ("session_id", session.id.to_string()),
                    ("account_id", player_account_id.to_string()),
                    ("username", account.username.clone()),
                    ("player_id", player_id.to_string()),
                    ("player_name", player_name),
                    ("map_id", player_map_id.to_string()),
                    ("zone_id", player_zone_id.to_string()),
                    (
                        "position",
                        format!("{},{}", player_position.x, player_position.y),
                    ),
                    ("version", player_version.to_string()),
                ],
            );
            return self.reject_login(
                session,
                &account.username,
                "player_activation_failed",
                "world_activation_failed",
                Some(true),
                "Máy chủ chưa thể đưa nhân vật vào game. Vui lòng thử lại.",
            );
        }
        let messages = self.active_player(session.id).map_or_else(
            || {
                self.reject_login(
                    session,
                    &account.username,
                    "player_session_vanished",
                    "active_session_missing",
                    Some(true),
                    "Phiên đăng nhập đã hết hiệu lực. Vui lòng đăng nhập lại.",
                )
            },
            |snapshot| {
                logging::event(
                    Level::Info,
                    "auth",
                    "login_ready",
                    &[
                        ("session_id", session.id.to_string()),
                        ("account_id", account.id.to_string()),
                        ("username", account.username.clone()),
                        ("player_id", player_id.to_string()),
                        ("player_name", snapshot.name.clone()),
                        ("map_id", snapshot.map_id.to_string()),
                        ("zone_id", snapshot.zone_id.to_string()),
                        (
                            "position",
                            format!("{},{}", snapshot.position.x, snapshot.position.y),
                        ),
                        ("version", snapshot.version.to_string()),
                    ],
                );
                self.login_messages(session, &snapshot)
            },
        );
        self.start_owner_updates(session.id);
        messages
    }

    pub(crate) fn handle_create_character(
        &self,
        session: SessionContext,
        name: &str,
        gender: i8,
        hair: i8,
    ) -> Vec<Message> {
        let Some(repository) = &self.repository else {
            return Self::notice("Máy chủ chưa cấu hình cơ sở dữ liệu để tạo nhân vật");
        };
        let account_id = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            if let Some(SessionState::NeedsCharacter(account_id)) = sessions.get(&session.id) {
                *account_id
            } else {
                logging::event(
                    Level::Warn,
                    "auth",
                    "create_character_wrong_state",
                    &[("session_id", session.id.to_string())],
                );
                return Self::notice("Phiên đăng nhập hiện tại không cho phép tạo nhân vật");
            }
        };
        let still_waiting_for_character = matches!(
            self.sessions
                .lock()
                .expect("session state poisoned")
                .get(&session.id),
            Some(SessionState::NeedsCharacter(current_account_id))
                if *current_account_id == account_id
        );
        if !still_waiting_for_character || self.has_newer_account_session(account_id, session.id) {
            logging::event(
                Level::Info,
                "auth",
                "stale_character_create_superseded",
                &[
                    ("session_id", session.id.to_string()),
                    ("account_id", account_id.to_string()),
                ],
            );
            self.kick_session(
                session.id,
                "Tài khoản của bạn đã bị đăng xuất do có người đăng nhập ở nơi khác.",
            );
            return Vec::new();
        }
        // Acquire `account_login_gate` without AB-BA deadlocking against an incoming
        // login on another session that holds `account_login_gate` and waits on this
        // session's `session_request_gate` after marking this session closing.
        let _login_guard = loop {
            if self.session_is_closing(session.id)
                || self.has_newer_account_session(account_id, session.id)
            {
                self.request_session_close(session.id);
                return Vec::new();
            }
            match account_login_gate(account_id).try_lock() {
                Ok(guard) => break guard,
                Err(std::sync::TryLockError::WouldBlock) => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(std::sync::TryLockError::Poisoned(error)) => {
                    panic!("account login gate poisoned: {error}");
                }
            }
        };
        let still_waiting_for_character = matches!(
            self.sessions
                .lock()
                .expect("session state poisoned")
                .get(&session.id),
            Some(SessionState::NeedsCharacter(current_account_id))
                if *current_account_id == account_id
        );
        if !still_waiting_for_character || self.has_newer_account_session(account_id, session.id) {
            self.request_session_close(session.id);
            return Vec::new();
        }
        let Ok(gender) = Gender::try_from(gender) else {
            logging::event(
                Level::Warn,
                "auth",
                "invalid_character_gender",
                &[("session_id", session.id.to_string())],
            );
            return Self::notice("Hành tinh của nhân vật không hợp lệ");
        };
        let player = NewPlayer {
            account_id,
            name: name.trim().to_owned(),
            gender,
            head: i16::from(hair),
        };
        let service = AuthService::new(Arc::clone(repository), Arc::clone(repository));
        match service.create_character(&player) {
            Ok(CreatePlayerOutcome::Created(created)) => {
                let player_id = created.id;
                if !self.activate_player(session, created) {
                    return Self::notice("Không thể đưa nhân vật mới vào trò chơi");
                }
                logging::event(
                    Level::Info,
                    "auth",
                    "character_created",
                    &[
                        ("session_id", session.id.to_string()),
                        ("player_id", player_id.to_string()),
                    ],
                );
                let messages = self
                    .with_active_player(session.id, |snapshot| {
                        self.login_messages(session, snapshot)
                    })
                    .unwrap_or_else(|| {
                        Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại")
                    });
                self.start_owner_updates(session.id);
                messages
            }
            Ok(CreatePlayerOutcome::AccountAlreadyHasPlayer) => {
                logging::event(
                    Level::Warn,
                    "auth",
                    "account_already_has_player",
                    &[("session_id", session.id.to_string())],
                );
                Self::notice("Tài khoản này đã có nhân vật")
            }
            Err(error) => {
                logging::event(
                    Level::Warn,
                    "auth",
                    "character_create_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                Self::notice("Tạo nhân vật thất bại")
            }
        }
    }

    pub(crate) fn login_messages(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        // Java sends these packets in login() then sendInfo() before the client sends ClientReady:
        // -77 small versions, -93 bg versions, -28 game versions, -31 background data (login_bootstrap)
        // -82 tile set info (login_bootstrap)
        // 112 intrinsic, -42 player stats, 40 task main, -22 clear map, -53 clan state,
        // -69 max stamina, -68 current stamina, -97 nang dong, -107 have pet, -119 top rank
        let bootstrap = if self.login_bootstrap().is_empty() {
            encode_login_bootstrap_with(&self.catalog(), &self.data_directory, self.game_versions)
        } else {
            Ok(self.login_bootstrap())
        };
        match bootstrap {
            Ok(mut messages) => {
                // -42 player stats (also part of encode_login_player_state)
                // -22 clear map
                messages.extend(encode_login_player_state(player));
                messages.push(nro_services::encode_clan_id(player.id, player.clan_id));

                // 112 intrinsic info
                match encode_intrinsic_info(&self.catalog(), player) {
                    Ok(intrinsic) => messages.push(intrinsic),
                    Err(error) => logging::event(
                        Level::Warn,
                        "protocol",
                        "login_intrinsic_encode_failed",
                        &[
                            ("session_id", session.id.to_string()),
                            ("player_id", player.id.to_string()),
                            ("map_id", player.map_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }

                // 40 task main
                match encode_main_task(&self.catalog(), player) {
                    Ok(task) => messages.push(task),
                    Err(error) => logging::event(
                        Level::Warn,
                        "protocol",
                        "login_main_task_encode_failed",
                        &[
                            ("session_id", session.id.to_string()),
                            ("player_id", player.id.to_string()),
                            ("map_id", player.map_id.to_string()),
                            ("error", error.to_string()),
                        ],
                    ),
                }

                // -53 current clan and its transient request messages.
                let clan = {
                    let clans = self.clans.lock().expect("clans lock poisoned");
                    player
                        .clan_id
                        .and_then(|clan_id| clans.get(&clan_id).cloned())
                };
                let clan_messages = player.clan_id.map_or_else(Vec::new, |clan_id| {
                    self.interactions
                        .lock()
                        .expect("interaction registry poisoned")
                        .clan_messages
                        .messages_for(clan_id)
                });
                messages.push(self.clan_info_message(clan.as_ref(), player.id, &clan_messages));

                // -69 max stamina
                messages.push(encode_max_stamina(player.max_stamina));

                // -68 current stamina
                messages.push(encode_player_stamina(player.stamina));

                // -97 nang dong (always 0 in Java)
                messages.push(encode_nang_dong());

                // -107 have pet
                messages.push(encode_have_pet(player));

                // -119 top rank (0 = no rank)
                messages.push(encode_top_rank(0));

                messages
            }
            Err(error) => {
                logging::event(
                    Level::Error,
                    "protocol",
                    "login_bootstrap_encode_failed",
                    &[
                        ("session_id", session.id.to_string()),
                        ("account_id", player.account_id.to_string()),
                        ("player_id", player.id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
                self.rollback_login_session(session);
                Self::login_failure_messages(
                    "Không thể chuẩn bị dữ liệu đăng nhập. Vui lòng thử lại.",
                )
            }
        }
    }
}
