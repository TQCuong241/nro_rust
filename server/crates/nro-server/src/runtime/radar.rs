use super::{RuntimeHandler, SessionPlayerOwner, SessionState, unix_time_millis};
use nro_domain::PlayerSnapshot;
use nro_network::SessionContext;
use nro_protocol::Message;
use nro_services::{
    BagItemSelection, encode_item_bag_update, encode_player_aura, encode_player_hp,
    encode_player_hp_observer, encode_player_mp, encode_player_stats,
    radar::{
        collect_radar_card, encode_radar_card_updates, encode_radar_collection, toggle_radar_card,
    },
};
use nro_world::WorldCommand;

enum RadarChange {
    Collect(BagItemSelection),
    Toggle(i16),
}

impl RuntimeHandler {
    pub(crate) fn handle_radar_request(
        &self,
        session: SessionContext,
        card_id: Option<i16>,
    ) -> Vec<Message> {
        let (owner, player) = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            let Some(owner) = sessions.current_owner_for_session(session.id) else {
                return Vec::new();
            };
            let Some(SessionState::Active(player)) = sessions.get(&session.id) else {
                return Vec::new();
            };
            (owner, player.as_ref().clone())
        };
        if let Some(card_id) = card_id {
            self.apply_radar_change(session, &owner, &player, RadarChange::Toggle(card_id))
        } else {
            match encode_radar_collection(&self.catalog(), &player) {
                Ok(message) => vec![message],
                Err(error) => Self::protocol_failure(session, "radar_collection", &error),
            }
        }
    }

    pub(crate) fn handle_radar_card_use(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        current: &PlayerSnapshot,
        selection: BagItemSelection,
    ) -> Vec<Message> {
        self.apply_radar_change(session, owner, current, RadarChange::Collect(selection))
    }

    fn apply_radar_change(
        &self,
        session: SessionContext,
        owner: &SessionPlayerOwner,
        expected: &PlayerSnapshot,
        change: RadarChange,
    ) -> Vec<Message> {
        let catalog = self.catalog();
        let mut sessions = self.sessions.lock().expect("session state poisoned");
        if sessions.current_owner_for_session(session.id).as_ref() != Some(owner) {
            return Vec::new();
        }
        let Some(SessionState::Active(current)) = sessions.get_mut(&session.id) else {
            return Vec::new();
        };
        if current.as_ref() != expected || current.hp <= 0 {
            return Vec::new();
        }
        let mut next = expected.clone();
        let now_ms = unix_time_millis();
        let template_id = match change {
            RadarChange::Collect(selection) => {
                match collect_radar_card(&catalog, &mut next, selection, now_ms) {
                    Ok(template_id) => template_id.0,
                    Err(error) => return Self::notice(&error),
                }
            }
            RadarChange::Toggle(id) => match toggle_radar_card(&catalog, &mut next, id, now_ms) {
                Ok(()) => id,
                Err(error) => return Self::notice(&error),
            },
        };
        let Some(card) = next
            .radar_cards
            .iter()
            .find(|card| card.template_id.0 == template_id)
        else {
            return Vec::new();
        };
        let mut messages = encode_radar_card_updates(card);
        match encode_item_bag_update(&catalog, &next) {
            Ok(message) => messages.push(message),
            Err(error) => return Self::protocol_failure(session, "radar_bag", &error),
        }
        let aura = encode_player_aura(&catalog, &next);
        messages.extend([
            encode_player_stats(&next),
            encode_player_hp(&next),
            encode_player_mp(&next),
            aura.clone(),
        ]);
        if self
            .world
            .execute(WorldCommand::UpdateCombat {
                player_id: next.id,
                combat: Self::combat_stats(&next),
            })
            .is_err()
        {
            return Self::notice(
                "Chưa thể đồng bộ Radar, vật phẩm được giữ nguyên; vui lòng thử lại",
            );
        }
        **current = next.clone();
        drop(sessions);
        let observer_hp = encode_player_hp_observer(&next);
        for (recipient_session, _) in self.visible_player_senders(&next) {
            self.send_session_messages(
                recipient_session,
                vec![aura.clone(), observer_hp.clone()],
                "radar_broadcast",
            );
        }
        messages
    }
}
