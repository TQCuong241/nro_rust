use super::{RuntimeHandler, SessionPlayerOwner, SessionState, combat_event_zone};
use crate::logging::{self, Level};
use nro_services::{
    ServiceError, TargetedMessage, encode_player_hp_mp_money, encode_targeted_world_update,
};
use nro_world::{PlayerCombatAction, WorldEvent, WorldResponse};
use std::collections::HashMap;

impl RuntimeHandler {
    pub(crate) fn dispatch_skill_use_response(
        &self,
        response: &WorldResponse,
        action: &PlayerCombatAction,
    ) -> Result<(), ServiceError> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        let owner = SessionPlayerOwner::from_authorization(action.source_authorization());
        if sessions
            .current_owner_for_session(owner.session_id)
            .as_ref()
            != Some(&owner)
            || action
                .committed_skill_use()
                .is_none_or(|committed| !matches!(committed.template_id.0, 6 | 19))
        {
            return Ok(());
        }
        let outbound = self.outbound.read().expect("outbound registry poisoned");
        let mut batches = HashMap::<
            u64,
            (
                Vec<nro_protocol::Message>,
                Vec<nro_world::PlayerPublicationAuthorization>,
            ),
        >::new();
        for update in &response.updates {
            let messages = match &update.event {
                WorldEvent::PlayerSkillPointsChanged {
                    player_id,
                    zone,
                    hp: Some(hp),
                    mp: Some(mp),
                    combat_version,
                    session_id,
                } => {
                    let Some(SessionState::Active(active)) = sessions.get(session_id) else {
                        continue;
                    };
                    if *player_id != owner.player_id
                        || *session_id != owner.session_id
                        || !update.recipients.contains(player_id)
                        || zone.map_id != active.map_id
                        || zone.zone_id != active.zone_id
                        || active.hp_combat_version != *combat_version
                        || active.mp_combat_version != *combat_version
                        || (active.hp, active.mp) != (*hp, *mp)
                    {
                        continue;
                    }
                    vec![TargetedMessage {
                        recipients: vec![*player_id],
                        message: encode_player_hp_mp_money(
                            &active.player,
                            self.client_version(*session_id),
                        ),
                    }]
                }
                WorldEvent::PlayerSkillPointsChanged { .. } => Vec::new(),
                _ => encode_targeted_world_update(update)?,
            };
            let zone = combat_event_zone(&update.event);
            for targeted in messages {
                for recipient in targeted.recipients {
                    let Some(session_id) = sessions.session_for_player(recipient) else {
                        continue;
                    };
                    let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                        continue;
                    };
                    if zone.is_some_and(|zone| {
                        zone.map_id != active.map_id || zone.zone_id != active.zone_id
                    }) || !outbound.contains_key(&session_id)
                    {
                        continue;
                    }
                    let Some(actor) = active.player_publication.actor.as_ref() else {
                        continue;
                    };
                    let Some(authorization) = actor.publication.as_ref() else {
                        continue;
                    };
                    if !authorization.authorizes(recipient, actor.zone, actor) {
                        continue;
                    }
                    let (messages, guards) = batches.entry(session_id).or_default();
                    messages.push(targeted.message.clone());
                    if !guards.contains(authorization) {
                        guards.push(authorization.clone());
                    }
                }
            }
        }
        for (session_id, (messages, guards)) in batches {
            let sender = outbound
                .get(&session_id)
                .expect("skill response sender exists");
            let Some(result) =
                action.publish_with_recipients(&guards, || sender.send_all_reliable(messages))
            else {
                continue;
            };
            if let Err(error) = result {
                logging::event(
                    Level::Warn,
                    "network",
                    "skill_response_send_rejected",
                    &[
                        ("session_id", session_id.to_string()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
        Ok(())
    }
}
