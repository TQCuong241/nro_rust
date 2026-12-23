use super::{MabuPlayerRuntime, RuntimeHandler, SessionPlayerOwner, SessionState};
use nro_domain::{NpcTemplateId, PlayerSnapshot};
use nro_protocol::Message;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct MabuHomeCountdown {
    pub(super) pending: bool,
    pub(super) remaining_seconds: i32,
    pub(super) last_update_at_ms: u64,
}

pub(super) struct MabuHomeStep {
    pub(super) messages: Vec<Message>,
    pub(super) go_home: bool,
    pub(super) menu_opened: bool,
}

pub(super) struct SpaceshipArrival {
    pub(super) animate: bool,
    pub(super) landing_x: Option<i16>,
    pub(super) owner: Option<SessionPlayerOwner>,
}

impl MabuHomeCountdown {
    pub(super) fn begin(&mut self) {
        self.pending = true;
        self.remaining_seconds = 30;
    }

    pub(super) fn advance(&mut self, now_ms: u64) -> MabuHomeStep {
        let mut step = MabuHomeStep {
            messages: Vec::new(),
            go_home: false,
            menu_opened: false,
        };
        if !self.pending || now_ms.saturating_sub(self.last_update_at_ms) <= 3_000 {
            return step;
        }
        if self.remaining_seconds == 30 {
            let menu = nro_services::encode_npc_menu(
                NpcTemplateId(5),
                "Trận chiến đã kết thúc, chúng ta phải rời khỏi đây ngay",
                ["OK"],
            )
            .expect("static Mabu home menu is encodable");
            let mut payload = menu.payload.to_vec();
            payload.extend_from_slice(&4_390_i16.to_be_bytes());
            step.messages.push(Message::new(menu.command, payload));
            step.menu_opened = true;
        }
        if self.remaining_seconds > 0 {
            step.messages.extend(RuntimeHandler::notice(&format!(
                "Về nhà sau {} giây nữa",
                self.remaining_seconds
            )));
        }
        self.remaining_seconds = self.remaining_seconds.wrapping_sub(3);
        if self.remaining_seconds <= 0 {
            self.pending = false;
            step.go_home = true;
        }
        self.last_update_at_ms = now_ms;
        step
    }
}

impl RuntimeHandler {
    pub(super) fn mabu_player_for_run(
        &self,
        progress: &MabuPlayerRuntime,
    ) -> Option<PlayerSnapshot> {
        let scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let current = scheduled.mabu.players.get(&progress.owner.player_id)?;
        if current.identity != progress.identity || current.owner != progress.owner {
            return None;
        }
        let sessions = self.sessions.lock().expect("session state poisoned");
        if sessions
            .current_owner_for_session(progress.owner.session_id)
            .as_ref()
            != Some(&progress.owner)
        {
            return None;
        }
        let SessionState::Active(active) = sessions.get(&progress.owner.session_id)? else {
            return None;
        };
        super::is_mabu_map(active.map_id).then(|| active.as_ref().clone())
    }

    pub(super) fn remove_mabu_run(&self, progress: &MabuPlayerRuntime) {
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        if scheduled
            .mabu
            .players
            .get(&progress.owner.player_id)
            .is_some_and(|current| {
                current.identity == progress.identity && current.owner == progress.owner
            })
        {
            scheduled.mabu.players.remove(&progress.owner.player_id);
            scheduled.mabu.descend_menus.retain(|_, menu| {
                menu.owner != progress.owner || menu.identity != progress.identity
            });
        }
    }
}
