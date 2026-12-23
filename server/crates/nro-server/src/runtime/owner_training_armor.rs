use super::{
    RuntimeHandler, SessionPlayerOwner, SessionRegistry, SessionState,
    player_publication::publish_player_batch, shop_inventory::compact_shop_bag, unix_time_millis,
};
use nro_data::GameCatalog;
use nro_network::SessionSender;
use nro_services::{
    encode_compacted_item_bag_update, encode_item_body_update, encode_player_appearance,
    encode_player_hp_observer, encode_player_stats,
};
use nro_world::{World, WorldCommand, WorldEvent, WorldResponse, WorldTask, ZoneKey};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, RwLock},
};

struct OwnerArmorSweep {
    owner: SessionPlayerOwner,
    now_ms: u64,
    sweep_at_ms: u64,
}

impl RuntimeHandler {
    pub(super) fn update_owner_training_armor(&self, session_id: u64) {
        self.sweep_owner_training_armor_phase(session_id, unix_time_millis);
    }

    #[cfg(test)]
    pub(super) fn update_owner_training_armor_with_clock(
        &self,
        session_id: u64,
        clock: impl FnMut() -> u64,
    ) {
        self.sweep_owner_training_armor_phase(session_id, clock);
    }

    fn sweep_owner_training_armor_phase(&self, session_id: u64, mut clock: impl FnMut() -> u64) {
        let (owner, now_ms) = {
            let Ok(sessions) = self.sessions.try_lock() else {
                return;
            };
            let Some(SessionState::Active(active)) = sessions.get(&session_id) else {
                return;
            };
            let now_ms = clock();
            if now_ms.saturating_sub(active.owner_train_armor_sweep_at_ms) <= 60_000
                || active.owner_next_update_at_ms == u64::MAX
                || (21..=23).contains(&active.map_id.0)
            {
                return;
            }
            let Some(owner) = sessions.current_owner_for_session(session_id) else {
                return;
            };
            (owner, now_ms)
        };
        let request = OwnerArmorSweep {
            owner,
            now_ms,
            sweep_at_ms: clock(),
        };
        let sessions = Arc::clone(&self.sessions);
        let outbound = Arc::clone(&self.outbound);
        let catalog = self.catalog();
        let _ = self
            .world
            .execute(WorldCommand::MaintenanceTask(WorldTask::new(
                move |world| {
                    Self::sweep_training_armor_on_world(
                        world, &sessions, &outbound, &catalog, request,
                    );
                    Ok(WorldResponse::default())
                },
            )));
    }

    fn sweep_training_armor_on_world(
        world: &mut World,
        sessions: &Mutex<SessionRegistry>,
        outbound: &RwLock<HashMap<u64, SessionSender>>,
        catalog: &GameCatalog,
        request: OwnerArmorSweep,
    ) {
        let session_id = request.owner.session_id;
        let Ok(mut sessions) = sessions.try_lock() else {
            return;
        };
        let Some(SessionState::Active(active)) = sessions.get_mut(&session_id) else {
            return;
        };
        let now_ms = request.now_ms;
        if now_ms.saturating_sub(active.owner_train_armor_sweep_at_ms) <= 60_000
            || active.owner_next_update_at_ms == u64::MAX
            || (21..=23).contains(&active.map_id.0)
            || !request.owner.matches(active)
        {
            return;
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
        if owner.session_id != session_id || !source.authorizes(active.id, zone, owner) {
            return;
        }
        let mut next = active.player.as_ref().clone();
        next.sweep_training_armor();
        let body_changed = next.charge_training_armor_after_attack(now_ms);
        let sweep_at_ms = request.sweep_at_ms;
        compact_shop_bag(&mut next);
        next.refresh_derived_vitals_at(sweep_at_ms);
        let Ok(bag) = encode_compacted_item_bag_update(catalog, &next) else {
            return;
        };
        let (body, appearance) = if body_changed {
            let Ok(body) = encode_item_body_update(catalog, &next) else {
                return;
            };
            (Some(body), Some(encode_player_appearance(catalog, &next)))
        } else {
            (None, None)
        };
        let Ok(outbound) = outbound.try_read() else {
            return;
        };
        let Ok(response) = world.execute(WorldCommand::RefreshOwnerPointStats {
            player_id: active.id,
            session_id,
            identity: owner.identity.clone(),
            zone,
            combat: Self::combat_stats(&next),
        }) else {
            return;
        };
        let Some(update) = response.updates.first() else {
            return;
        };
        let WorldEvent::OwnerPointsRefreshed {
            player_id,
            zone: observed_zone,
            actor,
            combat,
            combat_version,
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
        {
            return;
        }
        next.hp = combat.hp;
        next.mp = combat.mp;
        **active = next;
        active.hp_combat_version = *combat_version;
        active.mp_combat_version = *combat_version;
        active.owner_train_armor_sweep_at_ms = sweep_at_ms;
        let stats = encode_player_stats(active);
        let observer = encode_player_hp_observer(active);
        if let Some(sender) = outbound.get(&session_id) {
            let _ = publish_player_batch(std::slice::from_ref(authorization), || {
                let _ = sender.send(bag);
                if let Some(body) = body {
                    let _ = sender.send(body);
                }
                if let Some(appearance) = appearance {
                    let _ = sender.send(appearance);
                }
                let _ = sender.send(stats);
            });
        }
        for recipient_id in &update.recipients {
            if *recipient_id == *player_id {
                continue;
            }
            let Some(recipient_session) = sessions.session_for_player(*recipient_id) else {
                continue;
            };
            let Some(SessionState::Active(recipient)) = sessions.get(&recipient_session) else {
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
}
