use crate::{
    BossDefinition, BossEvent, BossManager, EventScheduler, LegacyBossCatalog, NpcMenuRegistry,
    ScheduleEvent,
};
use nro_data::GameCatalog;
use nro_domain::MapId;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ContentSummary {
    pub npc_templates: usize,
    pub npc_menus: usize,
    pub bosses: usize,
    pub event_schedules: usize,
    pub boss_manifests: usize,
    pub boss_phases: usize,
    pub boss_dynamic_phases: usize,
    pub boss_missing_maps: usize,
    pub boss_unresolved_skills: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContentTick {
    pub boss_events: Vec<BossEvent>,
    pub schedule_events: Vec<ScheduleEvent>,
}

impl ContentTick {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.boss_events.is_empty() && self.schedule_events.is_empty()
    }

    #[must_use]
    pub fn event_count(&self) -> usize {
        self.boss_events.len() + self.schedule_events.len()
    }
}

#[derive(Clone, Debug)]
pub struct ContentRuntime {
    pub npc_menus: NpcMenuRegistry,
    pub bosses: BossManager,
    pub legacy_bosses: LegacyBossCatalog,
    pub events: EventScheduler,
}

impl ContentRuntime {
    #[must_use]
    pub fn from_catalog(catalog: &GameCatalog) -> Self {
        let legacy_bosses = LegacyBossCatalog::from_catalog(catalog);
        let mut bosses = BossManager::default();
        // Register the first Java phase as a dormant runtime definition. The
        // full phase/chat/companion data remains available in legacy_bosses;
        // dormant registration avoids spawning every boss during bootstrap.
        for manifest in legacy_bosses.manifests() {
            let Some(phase) = manifest.phases.first() else {
                continue;
            };
            let Some(&raw_map_id) = phase.map_ids.first() else {
                continue;
            };
            let Ok(map_id) = i16::try_from(raw_map_id) else {
                continue;
            };
            if !catalog.maps.contains_key(&MapId(map_id)) {
                continue;
            }
            let Some(&raw_hp) = phase.hp.first() else {
                continue;
            };
            if phase.dynamic_stats
                || raw_hp <= 0
                || phase.attack < 0
                || bosses.contains(manifest.legacy_id)
            {
                continue;
            }
            let _ = bosses.register(BossDefinition {
                id: manifest.legacy_id,
                name: phase.name.to_owned(),
                map_id: MapId(map_id),
                max_hp: raw_hp,
                attack: phase.attack,
                respawn_delay: Duration::from_secs(
                    u64::try_from(phase.rest_seconds.max(0)).unwrap_or(u64::MAX),
                ),
            });
        }
        Self {
            npc_menus: NpcMenuRegistry::from_catalog(catalog),
            bosses,
            legacy_bosses,
            events: EventScheduler::default(),
        }
    }

    #[must_use]
    pub fn summary(&self) -> ContentSummary {
        ContentSummary {
            npc_templates: self.npc_menus.npc_count(),
            npc_menus: self.npc_menus.menu_count(),
            bosses: self.bosses.len(),
            event_schedules: self.events.len(),
            boss_manifests: self.legacy_bosses.len(),
            boss_phases: self.legacy_bosses.phase_count(),
            boss_dynamic_phases: self.legacy_bosses.dynamic_phase_count(),
            boss_missing_maps: self.legacy_bosses.missing_map_references(),
            boss_unresolved_skills: self.legacy_bosses.unresolved_skill_references(),
        }
    }

    pub fn bootstrap(&mut self, unix_time_ms: u64) -> ContentTick {
        ContentTick {
            boss_events: self.bosses.tick(unix_time_ms),
            schedule_events: self.events.bootstrap(milliseconds_to_seconds(unix_time_ms)),
        }
    }

    pub fn tick(&mut self, unix_time_ms: u64) -> ContentTick {
        ContentTick {
            boss_events: self.bosses.tick(unix_time_ms),
            schedule_events: self.events.tick(milliseconds_to_seconds(unix_time_ms)),
        }
    }
}

fn milliseconds_to_seconds(milliseconds: u64) -> i64 {
    i64::try_from(milliseconds / 1_000).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BossDefinition, DailySchedule, EventSchedule};
    use nro_data::NpcTemplate;
    use nro_domain::{MapId, NpcTemplateId};
    use std::time::Duration;

    #[test]
    fn runtime_bootstraps_catalog_and_restart_sensitive_state() {
        let mut catalog = GameCatalog::default();
        catalog.npcs.insert(
            NpcTemplateId(7),
            NpcTemplate {
                id: NpcTemplateId(7),
                name: "Tester".to_owned(),
                head: 1,
                body: 2,
                leg: 3,
                avatar: 4,
            },
        );
        let mut runtime = ContentRuntime::from_catalog(&catalog);
        runtime
            .bosses
            .register(BossDefinition {
                id: 1,
                name: "Boss".to_owned(),
                map_id: MapId(1),
                max_hp: 10,
                attack: 1,
                respawn_delay: Duration::from_secs(1),
            })
            .unwrap();
        runtime.bosses.spawn(1).unwrap();
        runtime.bosses.damage(1, 10, 1_000).unwrap();
        runtime
            .events
            .register(EventSchedule {
                id: "always".to_owned(),
                daily: DailySchedule {
                    start_minute: 0,
                    duration_minutes: 1_440,
                    utc_offset_minutes: 420,
                },
            })
            .unwrap();

        let summary = runtime.summary();
        assert_eq!(summary.npc_templates, 1);
        assert_eq!(summary.npc_menus, 0);
        assert_eq!(summary.bosses, 1);
        assert_eq!(summary.event_schedules, 1);
        assert_eq!(summary.boss_manifests, 337);
        assert_eq!(summary.boss_phases, 364);
        assert_eq!(summary.boss_dynamic_phases, 44);
        assert!(summary.boss_missing_maps > 0);
        assert!(summary.boss_unresolved_skills > 0);
        let tick = runtime.bootstrap(2_000);
        assert_eq!(tick.boss_events.len(), 1);
        assert_eq!(tick.schedule_events.len(), 1);
    }
}
