use super::RuntimeHandler;
use crate::{
    logging::{self, Level},
    roaming_mabu,
    world_bosses::{self, duplicate_legacy_boss_definition},
};
use nro_domain::MapId;
use nro_world::{WorldCommand, WorldEvent};

#[derive(Debug, Default)]
pub(super) struct RoamingBossState {
    next_check_at_ms: u64,
    next_spawn_at_ms: Option<u64>,
    previous_map: Option<MapId>,
}

impl RuntimeHandler {
    pub(super) fn tick_roaming_mabu(&self, now_ms: u64) {
        self.tick_roaming_boss(
            now_ms,
            roaming_mabu::BOSS_ID,
            roaming_mabu::RESPAWN_DELAY_MS,
        );
        self.tick_roaming_boss(
            now_ms,
            crate::custom_world_bosses::VUONG_LAM_BOSS_ID,
            crate::custom_world_bosses::RESPAWN_DELAY_MS,
        );
        self.tick_roaming_boss(
            now_ms,
            crate::custom_world_bosses::LUFFY_BOSS_ID,
            crate::custom_world_bosses::RESPAWN_DELAY_MS,
        );
        self.tick_roaming_boss(
            now_ms,
            crate::custom_world_bosses::WORLD_BOSS_100B_ID,
            crate::custom_world_bosses::WORLD_BOSS_100B_RESPAWN_DELAY_MS,
        );
    }

    pub(super) fn tick_super_admin(&self, now_ms: u64) {
        self.tick_roaming_boss(
            now_ms,
            world_bosses::SUPER_ADMIN_BOSS_ID,
            world_bosses::SUPER_ADMIN_RESPAWN_DELAY_MS,
        );
    }

    pub(super) fn pending_roaming_boss_respawns(&self, now_ms: u64) -> Vec<(i32, Option<MapId>, u64)> {
        let scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        scheduled
            .roaming_bosses
            .iter()
            .filter_map(|(&boss_id, state)| {
                if !self.managed_boss_ids.contains(&boss_id) {
                    return None;
                }
                let deadline = state.next_spawn_at_ms?;
                let remaining_ms = deadline.saturating_sub(now_ms);
                (remaining_ms > 0).then_some((boss_id, state.previous_map, remaining_ms))
            })
            .collect()
    }

    fn tick_roaming_boss(&self, now_ms: u64, boss_id: i32, respawn_delay_ms: u64) {
        if !self.managed_boss_ids.contains(&boss_id) {
            return;
        }
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let state = scheduled.roaming_bosses.entry(boss_id).or_default();
            if now_ms < state.next_check_at_ms {
                return;
            }
            state.next_check_at_ms = now_ms.saturating_add(1_000);
        }
        let inspection = match self.world.execute(WorldCommand::InspectBosses) {
            Ok(response) => response,
            Err(_) => return,
        };
        let active_map = inspection
            .updates
            .iter()
            .find_map(|update| match update.event {
                WorldEvent::BossJoined {
                    boss_id: active_id,
                    zone,
                    ..
                } if active_id == boss_id => Some(zone.map_id),
                _ => None,
            });
        if let Some(map_id) = active_map {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let state = scheduled.roaming_bosses.entry(boss_id).or_default();
            state.previous_map = Some(map_id);
            state.next_spawn_at_ms = None;
            return;
        }
        let (deadline, previous_map, remove_previous) = {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let state = scheduled.roaming_bosses.entry(boss_id).or_default();
            let remove_previous = state.next_spawn_at_ms.is_none();
            let deadline = *state
                .next_spawn_at_ms
                .get_or_insert_with(|| now_ms.saturating_add(respawn_delay_ms));
            (deadline, state.previous_map, remove_previous)
        };
        if remove_previous {
            match self.world.execute(WorldCommand::RemoveBoss { boss_id }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(nro_world::WorldError::BossNotFound(_)) => {}
                Err(_) => {
                    self.scheduled
                        .lock()
                        .expect("scheduled runtime state poisoned")
                        .roaming_bosses
                        .entry(boss_id)
                        .or_default()
                        .next_spawn_at_ms = None;
                    return;
                }
            }
        }
        if now_ms < deadline {
            return;
        }
        let result = (|| -> Result<MapId, String> {
            let catalog = self.catalog();
            let seed = self.next_drop_entropy();
            let location = if boss_id == world_bosses::SUPER_ADMIN_BOSS_ID {
                world_bosses::super_admin_spawn_location(&catalog, previous_map, seed)
            } else {
                roaming_mabu::spawn_location(&catalog, previous_map, seed)
            };
            let (map_id, zone_id) =
                location.ok_or_else(|| "no eligible roaming boss map".to_owned())?;
            match self.world.execute(WorldCommand::RemoveBoss { boss_id }) {
                Ok(response) => self.dispatch_world_response(&response),
                Err(nro_world::WorldError::BossNotFound(_)) => {}
                Err(error) => return Err(error.to_string()),
            }
            let definition = duplicate_legacy_boss_definition(&catalog, boss_id, boss_id)?;
            if boss_id == crate::custom_world_bosses::VUONG_LAM_BOSS_ID {
                let companion_id = crate::custom_world_bosses::LY_MO_UYEN_BOSS_ID;
                let _ = self.world.execute(WorldCommand::RemoveBoss {
                    boss_id: companion_id,
                });
                if let Ok(companion_def) =
                    duplicate_legacy_boss_definition(&catalog, companion_id, companion_id)
                {
                    let _ = self.world.execute(WorldCommand::RegisterBoss {
                        definition: companion_def,
                    });
                }
            }
            self.world
                .execute(WorldCommand::RegisterBoss { definition })
                .map_err(|error| error.to_string())?;
            let response = self
                .world
                .execute(WorldCommand::SpawnBoss {
                    boss_id,
                    map_id,
                    preferred_zone: Some(zone_id),
                    position: None,
                })
                .map_err(|error| error.to_string())?;
            self.dispatch_world_response(&response);
            Ok(map_id)
        })();
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let state = scheduled.roaming_bosses.entry(boss_id).or_default();
        match result {
            Ok(map_id) => {
                state.previous_map = Some(map_id);
                state.next_spawn_at_ms = None;
            }
            Err(error) => {
                state.next_spawn_at_ms = Some(now_ms.saturating_add(30_000));
                logging::event(
                    Level::Warn,
                    "boss",
                    "roaming_boss_spawn_failed",
                    &[("boss_id", boss_id.to_string()), ("error", error)],
                );
            }
        }
    }
}
