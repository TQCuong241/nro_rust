use crate::ContentError;
use nro_domain::MapId;
use std::{collections::HashMap, time::Duration};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BossDefinition {
    pub id: i32,
    pub name: String,
    pub map_id: MapId,
    pub max_hp: i64,
    pub attack: i64,
    pub respawn_delay: Duration,
}

impl BossDefinition {
    fn validate(&self) -> Result<(), ContentError> {
        if self.name.is_empty() || self.max_hp <= 0 || self.attack < 0 {
            return Err(ContentError::InvalidConfiguration("invalid boss stats"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BossPhase {
    Dormant,
    Fighting { hp: i64 },
    Dead { respawn_at_ms: u64 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BossRuntime {
    pub definition: BossDefinition,
    pub phase: BossPhase,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BossEvent {
    Spawned { id: i32, map_id: MapId, hp: i64 },
    Damaged { id: i32, damage: i64, hp: i64 },
    Died { id: i32, respawn_at_ms: u64 },
}

#[derive(Clone, Debug, Default)]
pub struct BossManager {
    bosses: HashMap<i32, BossRuntime>,
}

impl BossManager {
    #[must_use]
    pub fn contains(&self, id: i32) -> bool {
        self.bosses.contains_key(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.bosses.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bosses.is_empty()
    }

    pub fn register(&mut self, definition: BossDefinition) -> Result<(), ContentError> {
        definition.validate()?;
        let id = definition.id;
        if self
            .bosses
            .insert(
                id,
                BossRuntime {
                    definition,
                    phase: BossPhase::Dormant,
                },
            )
            .is_some()
        {
            return Err(ContentError::DuplicateDefinition);
        }
        Ok(())
    }

    pub fn spawn(&mut self, id: i32) -> Result<BossEvent, ContentError> {
        let boss = self
            .bosses
            .get_mut(&id)
            .ok_or(ContentError::MissingDefinition)?;
        if !matches!(boss.phase, BossPhase::Dormant) {
            return Err(ContentError::InvalidState("Boss đã sống"));
        }
        boss.phase = BossPhase::Fighting {
            hp: boss.definition.max_hp,
        };
        Ok(BossEvent::Spawned {
            id,
            map_id: boss.definition.map_id,
            hp: boss.definition.max_hp,
        })
    }

    pub fn damage(
        &mut self,
        id: i32,
        raw_damage: i64,
        now_ms: u64,
    ) -> Result<BossEvent, ContentError> {
        if raw_damage < 0 {
            return Err(ContentError::InvalidConfiguration("Boss không thể bị đánh"));
        }
        let boss = self
            .bosses
            .get_mut(&id)
            .ok_or(ContentError::MissingDefinition)?;
        let BossPhase::Fighting { hp } = &mut boss.phase else {
            return Err(ContentError::InvalidState("Boss không sống"));
        };
        let damage = raw_damage.min(*hp);
        *hp = hp
            .checked_sub(damage)
            .ok_or(ContentError::ArithmeticOverflow)?;
        if *hp == 0 {
            let delay =
                u64::try_from(boss.definition.respawn_delay.as_millis()).unwrap_or(u64::MAX);
            let respawn_at_ms = now_ms.saturating_add(delay);
            boss.phase = BossPhase::Dead { respawn_at_ms };
            Ok(BossEvent::Died { id, respawn_at_ms })
        } else {
            Ok(BossEvent::Damaged {
                id,
                damage,
                hp: *hp,
            })
        }
    }

    pub fn tick(&mut self, now_ms: u64) -> Vec<BossEvent> {
        let mut ids: Vec<_> = self.bosses.keys().copied().collect();
        ids.sort_unstable();
        let mut events = Vec::new();
        for id in ids {
            let boss = self.bosses.get_mut(&id).expect("boss đã xuất hiện");
            if matches!(boss.phase, BossPhase::Dead { respawn_at_ms } if now_ms >= respawn_at_ms) {
                boss.phase = BossPhase::Fighting {
                    hp: boss.definition.max_hp,
                };
                events.push(BossEvent::Spawned {
                    id,
                    map_id: boss.definition.map_id,
                    hp: boss.definition.max_hp,
                });
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_death_and_respawn_are_restart_safe_state() {
        let mut manager = BossManager::default();
        manager
            .register(BossDefinition {
                id: 1,
                name: "Broly".to_owned(),
                map_id: MapId(5),
                max_hp: 100,
                attack: 10,
                respawn_delay: Duration::from_secs(5),
            })
            .unwrap();
        manager.spawn(1).unwrap();
        assert_eq!(
            manager.damage(1, 500, 1_000).unwrap(),
            BossEvent::Died {
                id: 1,
                respawn_at_ms: 6_000
            }
        );
        assert!(manager.tick(5_999).is_empty());
        assert!(matches!(
            manager.tick(6_000)[0],
            BossEvent::Spawned { hp: 100, .. }
        ));
    }
}
