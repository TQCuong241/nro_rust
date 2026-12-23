use crate::ContentError;
use nro_domain::MapId;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DailySchedule {
    pub start_minute: u16,
    pub duration_minutes: u16,
    pub utc_offset_minutes: i16,
}

impl DailySchedule {
    pub fn validate(self) -> Result<Self, ContentError> {
        if self.start_minute >= 1_440 || self.duration_minutes == 0 || self.duration_minutes > 1_440
        {
            return Err(ContentError::InvalidConfiguration("lịch không hợp lệ"));
        }
        Ok(self)
    }

    #[must_use]
    pub fn is_active(self, unix_seconds: i64) -> bool {
        let local_seconds = unix_seconds
            .saturating_add(i64::from(self.utc_offset_minutes) * 60)
            .rem_euclid(SECONDS_PER_DAY);
        let minute = u16::try_from(local_seconds / 60).unwrap_or_default();
        let elapsed = (i32::from(minute) - i32::from(self.start_minute)).rem_euclid(1_440);
        elapsed < i32::from(self.duration_minutes)
    }

    #[must_use]
    pub fn next_start_seconds(self, unix_seconds: i64) -> i64 {
        let offset = i64::from(self.utc_offset_minutes) * 60;
        let local_seconds = unix_seconds.saturating_add(offset);
        let day_start = (local_seconds / SECONDS_PER_DAY) * SECONDS_PER_DAY;
        let target_local = day_start + i64::from(self.start_minute) * 60;
        let target_utc = target_local.saturating_sub(offset);
        if target_utc > unix_seconds {
            target_utc
        } else {
            target_utc + SECONDS_PER_DAY
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventSchedule {
    pub id: String,
    pub daily: DailySchedule,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameEventDefinition {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub schedule: Option<DailySchedule>,
    pub exclusivity_group: Option<String>,
    pub priority: i32,
    pub maps: Vec<MapId>,
    pub boss_ids: Vec<i32>,
    pub reward_multiplier: u8,
    pub description: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScheduleEvent {
    Started(String),
    Ended(String),
}

#[derive(Clone, Debug, Default)]
pub struct EventScheduler {
    definitions: BTreeMap<String, GameEventDefinition>,
    schedules: BTreeMap<String, DailySchedule>,
    active: BTreeSet<String>,
}

impl EventScheduler {
    #[must_use]
    pub fn len(&self) -> usize {
        self.definitions.len().max(self.schedules.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.definitions.is_empty() && self.schedules.is_empty()
    }

    pub fn register(&mut self, schedule: EventSchedule) -> Result<(), ContentError> {
        if schedule.id.is_empty() {
            return Err(ContentError::InvalidConfiguration("id sự kiện bị trống"));
        }
        let daily = schedule.daily.validate()?;
        if self.schedules.insert(schedule.id.clone(), daily).is_some() {
            return Err(ContentError::DuplicateDefinition);
        }
        self.definitions.insert(
            schedule.id.clone(),
            GameEventDefinition {
                id: schedule.id,
                name: "Event".to_owned(),
                enabled: true,
                schedule: Some(daily),
                exclusivity_group: None,
                priority: 0,
                maps: Vec::new(),
                boss_ids: Vec::new(),
                reward_multiplier: 1,
                description: String::new(),
            },
        );
        Ok(())
    }

    pub fn register_event(&mut self, event: GameEventDefinition) -> Result<(), ContentError> {
        if event.id.is_empty() {
            return Err(ContentError::InvalidConfiguration("id sự kiện bị trống"));
        }
        if let Some(schedule) = event.schedule {
            schedule.validate()?;
            self.schedules.insert(event.id.clone(), schedule);
        }
        self.definitions.insert(event.id.clone(), event);
        Ok(())
    }

    pub fn toggle_event(
        &mut self,
        id: &str,
        enabled: bool,
    ) -> Result<Option<ScheduleEvent>, ContentError> {
        let Some(def) = self.definitions.get_mut(id) else {
            return Err(ContentError::InvalidConfiguration("Không tìm thấy sự kiện"));
        };
        def.enabled = enabled;
        if !enabled && self.active.contains(id) {
            self.active.remove(id);
            return Ok(Some(ScheduleEvent::Ended(id.to_owned())));
        }
        Ok(None)
    }

    #[must_use]
    pub fn is_active(&self, id: &str) -> bool {
        self.active.contains(id)
    }

    #[must_use]
    pub fn active_events(&self) -> Vec<String> {
        self.active.iter().cloned().collect()
    }

    #[must_use]
    pub fn get_definition(&self, id: &str) -> Option<&GameEventDefinition> {
        self.definitions.get(id)
    }

    #[must_use]
    pub fn definitions(&self) -> Vec<&GameEventDefinition> {
        self.definitions.values().collect()
    }

    #[must_use]
    pub fn next_run_seconds(&self, id: &str, now_seconds: i64) -> Option<i64> {
        let def = self.definitions.get(id)?;
        if !def.enabled {
            return None;
        }
        def.schedule.map(|s| s.next_start_seconds(now_seconds))
    }

    pub fn bootstrap(&mut self, unix_seconds: i64) -> Vec<ScheduleEvent> {
        self.active.clear();
        self.tick(unix_seconds)
    }

    pub fn tick(&mut self, unix_seconds: i64) -> Vec<ScheduleEvent> {
        let mut candidates_by_exclusivity: HashMap<Option<String>, Vec<&GameEventDefinition>> =
            HashMap::new();

        for def in self.definitions.values() {
            if !def.enabled {
                continue;
            }
            let is_scheduled_now = def.schedule.map_or(true, |s| s.is_active(unix_seconds));
            if is_scheduled_now {
                candidates_by_exclusivity
                    .entry(def.exclusivity_group.clone())
                    .or_default()
                    .push(def);
            }
        }

        let mut desired_active: BTreeSet<String> = BTreeSet::new();

        for (group, mut group_events) in candidates_by_exclusivity {
            if group.is_some() {
                // Exclusive group: only pick the highest priority event
                group_events.sort_by_key(|e| -e.priority);
                if let Some(winner) = group_events.first() {
                    desired_active.insert(winner.id.clone());
                }
            } else {
                // Independent events can all run concurrently
                for event in group_events {
                    desired_active.insert(event.id.clone());
                }
            }
        }

        // Also check legacy schedules not registered through GameEventDefinition
        for (id, schedule) in &self.schedules {
            if !self.definitions.contains_key(id) && schedule.is_active(unix_seconds) {
                desired_active.insert(id.clone());
            }
        }

        let mut events = Vec::new();

        // Started events
        for id in &desired_active {
            if !self.active.contains(id) {
                events.push(ScheduleEvent::Started(id.clone()));
            }
        }

        // Ended events
        for id in &self.active {
            if !desired_active.contains(id) {
                events.push(ScheduleEvent::Ended(id.clone()));
            }
        }

        self.active = desired_active;
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bangkok_daily_window_handles_midnight_and_restart() {
        let schedule = DailySchedule {
            start_minute: 23 * 60 + 30,
            duration_minutes: 90,
            utc_offset_minutes: 7 * 60,
        }
        .validate()
        .unwrap();
        assert!(schedule.is_active(16 * 3_600 + 45 * 60));
        assert!(schedule.is_active(17 * 3_600 + 30 * 60));
        assert!(!schedule.is_active(18 * 3_600 + 1));

        let mut scheduler = EventScheduler::default();
        scheduler
            .register(EventSchedule {
                id: "night-event".to_owned(),
                daily: schedule,
            })
            .unwrap();
        assert_eq!(
            scheduler.bootstrap(16 * 3_600 + 45 * 60),
            vec![ScheduleEvent::Started("night-event".to_owned())]
        );
    }

    #[test]
    fn live_toggle_on_off_emits_immediate_end_event() {
        let mut scheduler = EventScheduler::default();
        scheduler
            .register_event(GameEventDefinition {
                id: "test_live".to_owned(),
                name: "Live Event".to_owned(),
                enabled: true,
                schedule: None, // Always active when enabled
                exclusivity_group: None,
                priority: 0,
                maps: Vec::new(),
                boss_ids: Vec::new(),
                reward_multiplier: 2,
                description: "Kiểm tra bật tắt event".to_owned(),
            })
            .unwrap();

        let events = scheduler.tick(1_000);
        assert_eq!(events, vec![ScheduleEvent::Started("test_live".to_owned())]);
        assert!(scheduler.is_active("test_live"));

        // Toggle off
        let end = scheduler.toggle_event("test_live", false).unwrap();
        assert_eq!(end, Some(ScheduleEvent::Ended("test_live".to_owned())));
        assert!(!scheduler.is_active("test_live"));

        // Tick after toggle off produces no duplicate events
        let after_off = scheduler.tick(2_000);
        assert!(after_off.is_empty());
    }

    #[test]
    fn exclusivity_group_prevents_simultaneous_execution_and_prefers_higher_priority() {
        let mut scheduler = EventScheduler::default();
        scheduler
            .register_event(GameEventDefinition {
                id: "pvp_tournament".to_owned(),
                name: "Tournament".to_owned(),
                enabled: true,
                schedule: None,
                exclusivity_group: Some("arena".to_owned()),
                priority: 10,
                maps: Vec::new(),
                boss_ids: Vec::new(),
                reward_multiplier: 1,
                description: String::new(),
            })
            .unwrap();
        scheduler
            .register_event(GameEventDefinition {
                id: "clan_war".to_owned(),
                name: "Clan War".to_owned(),
                enabled: true,
                schedule: None,
                exclusivity_group: Some("arena".to_owned()),
                priority: 20, // Higher priority wins!
                maps: Vec::new(),
                boss_ids: Vec::new(),
                reward_multiplier: 1,
                description: String::new(),
            })
            .unwrap();

        let events = scheduler.tick(1_000);
        assert!(scheduler.is_active("clan_war"));
        assert!(!scheduler.is_active("pvp_tournament"));
        assert_eq!(events, vec![ScheduleEvent::Started("clan_war".to_owned())]);
    }

    #[test]
    fn next_run_time_calculation_is_accurate() {
        let schedule = DailySchedule {
            start_minute: 12 * 60, // 12:00 Bangkok time (05:00 UTC)
            duration_minutes: 60,
            utc_offset_minutes: 7 * 60,
        };
        let mut scheduler = EventScheduler::default();
        scheduler
            .register_event(GameEventDefinition {
                id: "noon_boss".to_owned(),
                name: "Noon Boss".to_owned(),
                enabled: true,
                schedule: Some(schedule),
                exclusivity_group: None,
                priority: 0,
                maps: Vec::new(),
                boss_ids: Vec::new(),
                reward_multiplier: 1,
                description: String::new(),
            })
            .unwrap();

        // At 04:00 UTC (11:00 Bangkok), next start is 05:00 UTC (3600 seconds later)
        let now = 4 * 3_600;
        let next = scheduler.next_run_seconds("noon_boss", now).unwrap();
        assert_eq!(next, 5 * 3_600);
    }
}
