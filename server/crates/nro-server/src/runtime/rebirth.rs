use super::{OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler, SessionState, unix_time_millis};
use crate::logging::{self, Level};
use nro_data::GameCatalog;
use nro_domain::{MAX_REBIRTHS, MapId, NpcTemplateId, PlayerSnapshot, RebirthError};
use nro_network::SessionContext;
use nro_persistence::PlayerRepository;
use nro_protocol::Message;
use nro_services::{
    encode_npc_menu, encode_player_data, encode_player_hp, encode_player_hp_observer,
    encode_player_mp, encode_player_stats,
};
use nro_world::WorldCommand;

pub(super) fn power_limit_text(catalog: &GameCatalog, limit_power: i8) -> String {
    let Some(limit) = usize::try_from(limit_power)
        .ok()
        .and_then(|index| catalog.power_limits.get(index))
        .filter(|limit| limit.power >= 0)
    else {
        return "Chưa xác định".to_owned();
    };
    let digits = limit.power.to_string();
    let grouped = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(String::from_utf8_lossy)
        .collect::<Vec<_>>()
        .join(".");
    format!("{grouped} SM")
}

pub(super) fn king_menu_title(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    original: &str,
) -> String {
    let player_limit = power_limit_text(catalog, player.limit_power);
    let pet_limit = player.pet.as_ref().map_or_else(
        || "Chưa có đệ tử".to_owned(),
        |pet| power_limit_text(catalog, pet.limit_power),
    );
    format!(
        "{original}\nGiới hạn sức mạnh hiện tại:\nBản thân: {player_limit}\nĐệ tử: {pet_limit}\nChuyển sinh: {}/{}\nBuff vĩnh viễn: +{}% HP, KI, SĐ\nMỗi lần chuyển sinh cần đạt 120 tỷ sức mạnh.",
        player.rebirth_count,
        MAX_REBIRTHS,
        player.rebirth_bonus_percent(),
    )
}

fn rejection_message(error: RebirthError) -> &'static str {
    match error {
        RebirthError::InsufficientPower => "Bạn cần đạt ít nhất 120 tỷ sức mạnh để chuyển sinh.",
        RebirthError::MaximumReached => {
            "Bạn đã chuyển sinh tối đa 10 lần, buff đạt 50% HP, KI, SĐ."
        }
        RebirthError::PlayerDead => "Bạn cần hồi sinh trước khi chuyển sinh.",
    }
}

impl RuntimeHandler {
    pub(super) fn open_rebirth_confirmation(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        if player.map_id != MapId(43) {
            return Self::notice("Hãy đến Quốc Vương để chuyển sinh.");
        }
        if let Err(error) = player.check_rebirth() {
            return Self::notice(rejection_message(error));
        }
        let next_count = player.rebirth_count + 1;
        let next_bonus = next_count * nro_domain::REBIRTH_BONUS_PERCENT;
        let title = format!(
            "Chuyển sinh lần {next_count}/{MAX_REBIRTHS}\nBuff vĩnh viễn: +{}% -> +{next_bonus}% HP, KI, SĐ (không nhân chồng).\nSức mạnh sẽ về 0. HP, KI, sức đánh gốc, giáp gốc và chí mạng gốc về mặc định theo hành tinh.\nGiữ nguyên toàn bộ tiềm năng: {}. Không hoàn lại tiềm năng đã cộng vào chỉ số.\nTrang bị, vật phẩm, kỹ năng, nhiệm vụ, đệ tử và giới hạn sức mạnh đã mở đều được giữ lại.\nCon có chắc chắn muốn chuyển sinh?",
            player.rebirth_bonus_percent(),
            player.potential,
        );
        let message =
            match encode_npc_menu(NpcTemplateId(42), &title, ["Đồng ý\nChuyển sinh", "Hủy"])
            {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "rebirth_confirmation", &error);
                }
            };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc: NpcTemplateId(42),
                    context: OpenNpcMenuContext::RebirthConfirmation {
                        expected_count: player.rebirth_count,
                    },
                },
            );
        vec![message]
    }

    pub(super) fn handle_rebirth_confirmation(
        &self,
        session: SessionContext,
        expected: &PlayerSnapshot,
        expected_count: u8,
        selection: usize,
    ) -> Vec<Message> {
        if selection == 1 {
            return Vec::new();
        }
        if selection != 0 {
            return Self::notice("Lựa chọn chuyển sinh không hợp lệ.");
        }
        let catalog = self.catalog();
        let client_version = self.client_version(session.id);
        let now_ms = unix_time_millis();
        let (player, mut messages) = {
            let _save_guard = self
                .persistence_lock
                .lock()
                .expect("persistence lock poisoned");
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Self::notice("Phiên đăng nhập đã hết hiệu lực, vui lòng đăng nhập lại.");
            };
            if active.id != expected.id
                || active.map_id != MapId(43)
                || active.rebirth_count != expected_count
            {
                return Self::notice(
                    "Xác nhận chuyển sinh đã hết hiệu lực, hãy mở lại tại Quốc Vương.",
                );
            }
            let mut next = active.as_ref().clone();
            if let Err(error) = next.rebirth(now_ms) {
                return Self::notice(rejection_message(error));
            }
            if let Err(error) = next.validate() {
                return Self::notice(&format!("Không thể chuyển sinh: {error}"));
            }
            let player_data = match encode_player_data(&catalog, &next, client_version) {
                Ok(message) => message,
                Err(error) => {
                    return Self::protocol_failure(session, "rebirth_player_data", &error);
                }
            };
            let messages = vec![
                player_data,
                encode_player_stats(&next),
                encode_player_hp(&next),
                encode_player_mp(&next),
            ];
            if self
                .world
                .execute(WorldCommand::UpdateCombat {
                    player_id: next.id,
                    combat: Self::combat_stats(&next),
                })
                .is_err()
            {
                return Self::notice(
                    "Chưa thể đồng bộ chuyển sinh, sức mạnh và chỉ số được giữ nguyên.",
                );
            }
            if let Some(repository) = &self.repository {
                match repository.save(&next, next.version) {
                    Ok(version) => next.version = version,
                    Err(error) => {
                        let rollback = self.world.execute(WorldCommand::UpdateCombat {
                            player_id: active.id,
                            combat: Self::combat_stats(active),
                        });
                        logging::event(
                            Level::Error,
                            "rebirth",
                            "save_failed",
                            &[
                                ("player_id", next.id.to_string()),
                                ("error", error.to_string()),
                                ("world_rollback_ok", rollback.is_ok().to_string()),
                            ],
                        );
                        return Self::notice(
                            "Chưa lưu được chuyển sinh, sức mạnh và chỉ số được giữ nguyên; hãy thử lại sau.",
                        );
                    }
                }
                active.replace_persisted(next.clone());
            } else {
                active.replace_dirty(next.clone());
            }
            drop(sessions);
            if self.repository.is_some() {
                self.pending_saves
                    .lock()
                    .expect("pending save registry poisoned")
                    .remove(&next.id);
            }
            (next, messages)
        };
        let observer_hp = encode_player_hp_observer(&player);
        for (recipient, _) in self.visible_player_senders(&player) {
            self.send_session_messages(recipient, vec![observer_hp.clone()], "rebirth_hp");
        }
        logging::event(
            Level::Info,
            "rebirth",
            "completed",
            &[
                ("player_id", player.id.to_string()),
                ("count", player.rebirth_count.to_string()),
                ("bonus_percent", player.rebirth_bonus_percent().to_string()),
            ],
        );
        messages.extend(Self::notice(&format!(
            "Chuyển sinh lần {}/{} thành công! Buff vĩnh viễn +{}% HP, KI, SĐ. Sức mạnh về 0, tiềm năng được giữ nguyên.",
            player.rebirth_count, MAX_REBIRTHS, player.rebirth_bonus_percent(),
        )));
        messages
    }
}
