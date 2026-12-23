use super::{RuntimeHandler, black_ball_clock};
use crate::{
    boss_rewards::{BossDropOwner, BossRewardDrop, BossRewardOutcome, RewardRng},
    logging::{self, Level},
    world_bosses::duplicate_legacy_boss_definition,
};
use nro_domain::{ItemTemplateId, MapId, ZoneId};
use nro_world::{WorldBossAppearType, WorldCommand, ZoneKey};

pub(super) const BOSS_ID: i32 = -4_000_022;
pub(super) const MAP_ID: MapId = MapId(19);
const OPEN_SECOND: u64 = 22 * 3_600;
const CLOSE_SECOND: u64 = 23 * 3_600;

pub(super) fn egg_drop_wins(seed: u64, item_drop_rate_percent: u16) -> bool {
    let mut rng = RewardRng::from_seed(seed);
    if item_drop_rate_percent == 100 {
        rng.chance(1, 2)
    } else {
        rng.chance(u32::from(item_drop_rate_percent), 200)
    }
}

#[derive(Debug, Default)]
pub(super) struct NightlyMabuState {
    pub(super) last_spawn_day: Option<u64>,
    pub(super) active_day: Option<u64>,
    retry_at_ms: u64,
}

impl RuntimeHandler {
    pub(super) fn tick_nightly_mabu(&self, now_ms: u64) {
        if !self.boss_events_enabled {
            return;
        }
        let clock = black_ball_clock(now_ms);
        if !(OPEN_SECOND..CLOSE_SECOND).contains(&clock.second_of_day) {
            let active_day = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .nightly_mabu
                .active_day;
            if active_day.is_some() {
                match self
                    .world
                    .execute(WorldCommand::RemoveBoss { boss_id: BOSS_ID })
                {
                    Ok(response) => {
                        let mut scheduled = self
                            .scheduled
                            .lock()
                            .expect("scheduled runtime state poisoned");
                        if scheduled.nightly_mabu.active_day == active_day {
                            scheduled.nightly_mabu.active_day = None;
                        }
                        drop(scheduled);
                        self.dispatch_world_response(&response);
                    }
                    Err(nro_world::WorldError::BossNotFound(_)) => {
                        self.scheduled
                            .lock()
                            .expect("scheduled runtime state poisoned")
                            .nightly_mabu
                            .active_day = None;
                    }
                    Err(error) => {
                        logging::event(
                            Level::Warn,
                            "boss",
                            "nightly_mabu_remove_failed",
                            &[("error", error.to_string())],
                        );
                    }
                }
            }
            return;
        }
        if self
            .live_ops
            .read()
            .nightly_mabu_completed_day
            .is_some_and(|day| day >= clock.day)
        {
            return;
        }
        {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            let state = &mut scheduled.nightly_mabu;
            if state.last_spawn_day == Some(clock.day) || now_ms < state.retry_at_ms {
                return;
            }
            state.last_spawn_day = Some(clock.day);
        }
        let result = (|| -> Result<(), String> {
            let catalog = self.catalog();
            if !catalog.maps.contains_key(&MAP_ID)
                || !catalog.items.contains_key(&ItemTemplateId(568))
            {
                return Err("missing Vegeta map or Mabu egg template".to_owned());
            }
            let mut definition = duplicate_legacy_boss_definition(&catalog, -236, BOSS_ID)?;
            definition.canonical_id = Some(BOSS_ID);
            definition.notify_disabled = false;
            definition.zone_01_spawn_disabled = false;
            definition.phases.truncate(1);
            for phase in &mut definition.phases {
                phase.name = "Mabư 22 giờ".to_owned();
                phase.map_id = MAP_ID;
                phase.candidate_map_ids = vec![MAP_ID];
                phase.respawn_delay_ms = u64::MAX;
                phase.lifetime_ms = Some((CLOSE_SECOND - clock.second_of_day) * 1_000);
                phase.appear_type = WorldBossAppearType::CallByAnother;
                phase.start_chat = vec![
                    "Hạ ta có 50% cơ hội cơ bản nhận trứng Mabư, tăng theo may mắn!".to_owned(),
                ];
            }
            let _ = self
                .world
                .execute(WorldCommand::RemoveBoss { boss_id: BOSS_ID });
            self.world
                .execute(WorldCommand::RegisterBoss { definition })
                .map_err(|error| error.to_string())?;
            let response = self
                .world
                .execute(WorldCommand::SpawnBoss {
                    boss_id: BOSS_ID,
                    map_id: MAP_ID,
                    preferred_zone: Some(ZoneId(0)),
                    position: None,
                })
                .map_err(|error| error.to_string())?;
            self.scheduled
                .lock()
                .expect("scheduled runtime state poisoned")
                .nightly_mabu
                .active_day = Some(clock.day);
            self.dispatch_world_response(&response);
            Ok(())
        })();
        if let Err(error) = result {
            let mut scheduled = self
                .scheduled
                .lock()
                .expect("scheduled runtime state poisoned");
            scheduled.nightly_mabu.last_spawn_day = None;
            scheduled.nightly_mabu.retry_at_ms = now_ms.saturating_add(30_000);
            logging::event(
                Level::Warn,
                "boss",
                "nightly_mabu_spawn_failed",
                &[("error", error)],
            );
        }
    }

    pub(super) fn nightly_mabu_rewards(
        &self,
        boss_id: i32,
        zone: ZoneKey,
        phase_index: usize,
        seed: u64,
        item_drop_rate_percent: u16,
    ) -> BossRewardOutcome {
        let mut outcome = BossRewardOutcome::default();
        if boss_id != BOSS_ID
            || zone.map_id != MAP_ID
            || zone.zone_id != ZoneId(0)
            || phase_index != 0
        {
            return outcome;
        }
        let day = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned")
            .nightly_mabu
            .active_day;
        let Some(day) = day else {
            return outcome;
        };
        let mut claimed = false;
        let result = self.live_ops.mutate(|state| {
            if state
                .nightly_mabu_completed_day
                .is_none_or(|completed| completed < day)
            {
                state.nightly_mabu_completed_day = Some(day);
                claimed = true;
            }
            Ok(())
        });
        if let Err(error) = result {
            logging::event(
                Level::Error,
                "boss",
                "nightly_mabu_reward_save_failed",
                &[("error", error)],
            );
            outcome
                .notices
                .push("Chưa thể lưu thưởng boss Mabư 22h, vui lòng báo quản trị viên".to_owned());
            return outcome;
        }
        if claimed && egg_drop_wins(seed, item_drop_rate_percent) {
            outcome.drops.push(BossRewardDrop {
                template_id: ItemTemplateId(568),
                quantity: 1,
                x_offset: 0,
                owner: BossDropOwner::Killer,
                options: Vec::new(),
            });
        }
        outcome
    }
}
