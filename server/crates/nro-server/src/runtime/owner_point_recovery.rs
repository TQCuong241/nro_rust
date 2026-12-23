use super::{
    RuntimeHandler, SessionPlayerOwner, SessionRegistry, SessionState,
    player_publication::publish_player_batch, unix_time_millis,
};
use nro_network::SessionSender;
use nro_services::{
    encode_player_hp, encode_player_hp_observer, encode_player_mp, encode_player_stamina,
};
use nro_world::{
    World, WorldCommand, WorldEvent, WorldResponse, WorldTask, ZoneKey,
    commands::OwnerPointRecoveryRequest,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, RwLock},
};

impl RuntimeHandler {
    pub(super) fn update_owner_point_recovery(&self, session_id: u64) {
        self.recover_owner_point_phases(session_id, unix_time_millis);
    }

    #[cfg(test)]
    pub(super) fn update_owner_point_recovery_with_clock(
        &self,
        session_id: u64,
        clock: impl FnMut() -> u64 + Send + 'static,
    ) {
        self.recover_owner_point_phases(session_id, clock);
    }

    fn recover_owner_point_phases(
        &self,
        session_id: u64,
        mut clock: impl FnMut() -> u64 + Send + 'static,
    ) {
        let request = {
            let Ok(sessions) = self.sessions.try_lock() else {
                return;
            };
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return;
            };
            if active.owner_next_update_at_ms == u64::MAX || (21..=23).contains(&active.map_id.0) {
                return;
            }
            let mut first_due = None;
            for healing_phase in [true, false] {
                let now_ms = clock();
                let due = if healing_phase {
                    now_ms.saturating_sub(active.owner_point_recovery_at_ms) > 30_000
                } else {
                    now_ms.saturating_sub(active.owner_stamina_recovery_at_ms) > 60_000
                };
                if due {
                    first_due = Some((healing_phase, now_ms));
                    break;
                }
            }
            let Some((healing_phase, now_ms)) = first_due else {
                return;
            };
            let Some(owner) = sessions.current_owner_for_session(session_id) else {
                return;
            };
            (owner, healing_phase, now_ms)
        };
        let sessions = Arc::clone(&self.sessions);
        let outbound = Arc::clone(&self.outbound);
        let _ = self
            .world
            .execute(WorldCommand::MaintenanceTask(WorldTask::new(
                move |world| {
                    Self::recover_owner_points_on_world(
                        world, &sessions, &outbound, request, clock,
                    );
                    Ok(WorldResponse::default())
                },
            )));
    }

    fn recover_owner_points_on_world(
        world: &mut World,
        sessions: &Mutex<SessionRegistry>,
        outbound: &RwLock<HashMap<u64, SessionSender>>,
        (request_owner, first_healing_phase, first_now_ms): (SessionPlayerOwner, bool, u64),
        mut clock: impl FnMut() -> u64,
    ) {
        let Ok(mut sessions) = sessions.try_lock() else {
            return;
        };
        let Ok(outbound) = outbound.try_read() else {
            return;
        };
        let session_id = request_owner.session_id;
        let mut first_now_ms = Some(first_now_ms);
        for healing_phase in [true, false]
            .into_iter()
            .skip(usize::from(!first_healing_phase))
        {
            let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
                return;
            };
            if active.owner_next_update_at_ms == u64::MAX
                || (21..=23).contains(&active.map_id.0)
                || !request_owner.matches(active)
            {
                return;
            }
            let now_ms = first_now_ms.take().unwrap_or_else(&mut clock);
            let recovery = OwnerPointRecoveryRequest {
                rates: active.point_recovery_rates(),
                max_stamina: active.max_stamina,
                heal_due: healing_phase
                    && now_ms.saturating_sub(active.owner_point_recovery_at_ms) > 30_000,
                stamina_due: !healing_phase
                    && now_ms.saturating_sub(active.owner_stamina_recovery_at_ms) > 60_000,
            };
            if !recovery.heal_due && !recovery.stamina_due {
                continue;
            }
            let Some(owner) = active.player_publication.actor.as_ref() else {
                return;
            };
            let Some(source) = owner.publication.as_ref() else {
                return;
            };
            let zone = ZoneKey {
                map_id: active.map_id,
                zone_id: active.zone_id,
            };
            if active.session_id != session_id
                || owner.session_id != session_id
                || !source.authorizes(active.id, zone, owner)
            {
                return;
            }
            let Ok(response) = world.execute(WorldCommand::RecoverOwnerPoints {
                player_id: active.id,
                session_id,
                identity: owner.identity.clone(),
                zone,
                recovery,
            }) else {
                return;
            };
            let Some(update) = response.updates.first() else {
                return;
            };
            let WorldEvent::OwnerPointsRecovered {
                player_id,
                zone: observed_zone,
                actor,
                combat,
                combat_version,
                stamina,
                vitals_recovered,
                stamina_recovered,
            } = &update.event
            else {
                return;
            };
            let Some(authorization) = actor.publication.as_ref() else {
                return;
            };
            if *player_id != active.id
                || *observed_zone != zone
                || actor.session_id != session_id
                || actor.identity != owner.identity
                || !authorization.authorizes(active.id, zone, actor)
                || *vitals_recovered && !recovery.heal_due
                || *stamina_recovered && !recovery.stamina_due
            {
                return;
            }
            if (active.hp, active.mp, active.stamina) != (combat.hp, combat.mp, *stamina) {
                let mut next = active.player.as_ref().clone();
                next.hp = combat.hp;
                next.mp = combat.mp;
                next.stamina = *stamina;
                **active = next;
            }
            active.hp_combat_version = *combat_version;
            active.mp_combat_version = *combat_version;
            if *stamina_recovered {
                active.owner_stamina_recovery_at_ms = clock();
            }
            let observer = encode_player_hp_observer(active);
            let mut owner_packets = Vec::new();
            if *vitals_recovered {
                owner_packets.push(encode_player_hp(active));
                owner_packets.push(encode_player_mp(active));
            }
            if *stamina_recovered {
                owner_packets.push(encode_player_stamina(*stamina));
            }
            if *vitals_recovered {
                for recipient_id in &update.recipients {
                    if *recipient_id == *player_id {
                        continue;
                    }
                    let Some(recipient_session) = sessions.session_for_player(*recipient_id) else {
                        continue;
                    };
                    let Some(SessionState::Active(recipient)) = sessions.get(&recipient_session)
                    else {
                        continue;
                    };
                    let Some(recipient_actor) = recipient.player_publication.actor.as_ref() else {
                        continue;
                    };
                    let Some(recipient_source) = recipient_actor.publication.as_ref() else {
                        continue;
                    };
                    if !authorization.authorizes_recipient(
                        *recipient_id,
                        recipient_session,
                        recipient_actor,
                    ) || !recipient_source.authorizes(*recipient_id, zone, recipient_actor)
                    {
                        continue;
                    }
                    if let Some(sender) = outbound.get(&recipient_session) {
                        let _ = publish_player_batch(
                            &[authorization.clone(), recipient_source.clone()],
                            || {
                                let _ = sender.send(observer.clone());
                            },
                        );
                    }
                }
            }
            if !owner_packets.is_empty()
                && let Some(sender) = outbound.get(&session_id)
            {
                let _ = publish_player_batch(std::slice::from_ref(authorization), || {
                    for packet in owner_packets {
                        let _ = sender.send(packet);
                    }
                });
            }
            if recovery.heal_due {
                let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
                    return;
                };
                active.owner_point_recovery_at_ms = clock();
            }
        }
    }
}
