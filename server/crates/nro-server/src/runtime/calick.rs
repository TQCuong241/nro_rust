use super::{RuntimeHandler, SessionPlayerOwner, SessionState, SpaceshipArrival, unix_time_nanos};
use nro_domain::{MapId, NpcTemplateId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_world::ZoneKey;
use std::time::{Duration, Instant};

const FUTURE_MAP: MapId = MapId(102);
const FUTURE_TRANSPORT_SECONDS: i16 = 60;
const CALICK_REQUIRED_TASK_ID: i16 = 24;
const CALICK_STORY: &str = concat!(
    "20 năm trước bọn Android sát thủ đã đánh bại nhóm bảo vệ trái đất của Sôngoku và Cađíc, Pôcôlô ...\n",
    "Riêng Sôngoku vì bệnh tim nên đã chết trước đó nên không thể tham gia trận đánh...\n",
    "Từ đó đến nay bọn chúng tàn phá Trái Đất không hề thương tiếc\n",
    "Cháu và mẹ may mắn sống sót nhờ lẩn trốn tại tần hầm của công ty Capsule...\n",
    "Cháu tuy cũng là siêu xayda nhưng cũng không thể làm gì được bọn Android sát thủ...\n",
    "Chỉ có Sôngoku mới có thể đánh bại bọn chúng\n",
    "mẹ cháu đã chế tạo thành công cỗ máy thời gian\n",
    "và cháu quay về quá khứ để cứu Sôngoku...\n",
    "Bệnh của Gôku ở quá khứ là nan y, nhưng với trình độ y học tương lai chỉ cần uống thuốc là khỏi...\n",
    "Hãy đi theo cháu đến tương lai giúp nhóm của Gôku đánh bạn bọn Android sát thủ\n",
    "Khi nào chú cần sự giúp đỡ của cháu hãy đến đây nhé",
);

#[derive(Clone, Debug)]
pub(super) struct PendingCalickTransport {
    session: SessionContext,
    owner: SessionPlayerOwner,
    source: ZoneKey,
    completes_at: Instant,
}

impl RuntimeHandler {
    pub(super) fn calick_story_messages(
        &self,
        session: SessionContext,
        npc: NpcTemplateId,
    ) -> Vec<Message> {
        let avatar = self
            .catalog()
            .npcs
            .get(&npc)
            .map(|template| template.avatar);
        match nro_services::encode_tutorial(npc, CALICK_STORY, avatar) {
            Ok(message) => vec![message],
            Err(error) => Self::protocol_failure(session, "calick_story", &error),
        }
    }

    pub(super) fn handle_calick_future(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Vec<Message> {
        if player.map_id == FUTURE_MAP {
            return Self::notice("Không thể thực hiện");
        }
        if player.main_task.id < CALICK_REQUIRED_TASK_ID {
            return Self::notice(
                "Cần đạt nhiệm vụ Chú bé đến từ tương lai (NV 24) mới có thể đến Tương lai",
            );
        }
        let owner = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Vec::new();
            };
            let Some(SessionState::Active(active)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            if active.id != player.id
                || active.map_id != player.map_id
                || active.zone_id != player.zone_id
            {
                return Vec::new();
            }
            owner
        };
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        if scheduled
            .pending_calick_transports
            .contains_key(&session.id)
        {
            return Vec::new();
        }
        scheduled.pending_time_ring_transports.remove(&session.id);
        scheduled.pending_calick_transports.insert(
            session.id,
            PendingCalickTransport {
                session,
                owner,
                source: ZoneKey {
                    map_id: player.map_id,
                    zone_id: player.zone_id,
                },
                completes_at: Instant::now() + Duration::from_secs(FUTURE_TRANSPORT_SECONDS as u64),
            },
        );
        vec![
            nro_services::encode_spaceship_arrival(player.id, player.has_tennis_spaceship),
            nro_services::encode_time_transport(FUTURE_TRANSPORT_SECONDS, 0),
        ]
    }

    pub(super) fn handle_complete_transport(&self, session: SessionContext) -> Vec<Message> {
        let pending = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pending_calick_transports
            .get(&session.id)
            .cloned();
        match pending {
            Some(pending) => self.complete_calick_transport(&pending),
            None => self.handle_complete_time_ring_transport(session),
        }
    }

    fn complete_calick_transport(&self, pending: &PendingCalickTransport) -> Vec<Message> {
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            if !scheduled
                .pending_calick_transports
                .get(&pending.session.id)
                .is_some_and(|current| {
                    current.owner == pending.owner && current.completes_at == pending.completes_at
                })
            {
                return Vec::new();
            }
            scheduled
                .pending_calick_transports
                .remove(&pending.session.id);
        }
        let player = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            if sessions
                .current_owner_for_session(pending.session.id)
                .as_ref()
                != Some(&pending.owner)
            {
                return Vec::new();
            }
            let Some(SessionState::Active(active)) = sessions.get(&pending.session.id) else {
                return Vec::new();
            };
            if active.map_id != pending.source.map_id
                || active.zone_id != pending.source.zone_id
                || active.main_task.id < CALICK_REQUIRED_TASK_ID
            {
                return Vec::new();
            }
            active.as_ref().clone()
        };
        let landing_x = 60 + (unix_time_nanos() % 141) as i16;
        self.handle_spaceship_map_change_with_options(
            pending.session,
            &player,
            FUTURE_MAP,
            None,
            SpaceshipArrival {
                animate: true,
                landing_x: Some(landing_x),
                owner: Some(pending.owner.clone()),
            },
        )
    }

    pub(super) fn tick_calick_transports(&self, now: Instant) {
        let due = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .pending_calick_transports
            .values()
            .filter(|pending| pending.completes_at <= now)
            .cloned()
            .collect::<Vec<_>>();
        for pending in due {
            let gate = self.session_request_gate(pending.session.id);
            let _guard = gate.lock().expect("session request gate poisoned");
            let messages = self.complete_calick_transport(&pending);
            self.send_current_owner_messages(&pending.owner, messages, "calick_transport_rejected");
        }
    }
}
