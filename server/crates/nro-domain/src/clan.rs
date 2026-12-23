use super::{DerivedPlayerStats, PlayerSnapshot};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ClanBonuses {
    pub attack_percent: u16,
    pub hp_percent: u16,
    pub mp_percent: u16,
    pub critical_chance: u16,
    pub critical_damage_percent: u16,
    pub hp_leech_percent: u16,
    pub mp_leech_percent: u16,
    pub mob_gold_percent: u16,
    pub luck_percent: u16,
}

impl ClanBonuses {
    pub(super) fn apply_stats(self, stats: &mut DerivedPlayerStats) {
        stats.attack = increase_percent(stats.attack, self.attack_percent);
        stats.max_hp = increase_percent(stats.max_hp, self.hp_percent);
        stats.max_mp = increase_percent(stats.max_mp, self.mp_percent);
        if stats.critical < 100 {
            stats.critical = stats
                .critical
                .saturating_add(i64::from(self.critical_chance))
                .min(100);
        }
    }

    #[must_use]
    pub fn item_drop_rate(self, base_percent: u16) -> u16 {
        let rate = u64::from(base_percent) * (100 + u64::from(self.luck_percent)) / 100;
        u16::try_from(rate).unwrap_or(u16::MAX)
    }
}

fn increase_percent(value: i64, percent: u16) -> i64 {
    let increased = i128::from(value) * (100 + i128::from(percent)) / 100;
    i64::try_from(increased).unwrap_or(i64::MAX)
}

impl PlayerSnapshot {
    #[must_use]
    pub fn clan_bonuses(&self) -> ClanBonuses {
        if self.clan_id.is_some() {
            self.point_state.clan_bonuses()
        } else {
            ClanBonuses::default()
        }
    }

    pub fn set_clan_bonuses(&mut self, bonuses: ClanBonuses) {
        self.point_state.set_clan_bonuses(bonuses);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clan_stats_are_multiplicative_and_critical_chance_is_capped() {
        let mut stats = DerivedPlayerStats {
            max_hp: 1_000,
            max_mp: 2_000,
            attack: 300,
            defense: 50,
            critical: 98,
        };
        ClanBonuses {
            hp_percent: 35,
            mp_percent: 35,
            attack_percent: 35,
            critical_chance: 5,
            ..ClanBonuses::default()
        }
        .apply_stats(&mut stats);
        assert_eq!(stats.max_hp, 1_350);
        assert_eq!(stats.max_mp, 2_700);
        assert_eq!(stats.attack, 405);
        assert_eq!(stats.defense, 50);
        assert_eq!(stats.critical, 100);
    }

    #[test]
    fn default_clan_bonuses_preserve_existing_stats_and_critical_ranges() {
        for critical in [-10, 0, 98, 100, 150, i64::from(i32::MAX)] {
            let mut stats = DerivedPlayerStats {
                max_hp: 1_000,
                max_mp: 2_000,
                attack: 300,
                defense: 50,
                critical,
            };
            let original = stats;
            ClanBonuses::default().apply_stats(&mut stats);
            assert_eq!(stats, original);
        }
    }

    #[test]
    fn clan_critical_bonus_never_reduces_an_existing_above_cap_value() {
        let mut stats = DerivedPlayerStats {
            max_hp: 1_000,
            max_mp: 2_000,
            attack: 300,
            defense: 50,
            critical: 150,
        };
        ClanBonuses {
            critical_chance: 5,
            ..ClanBonuses::default()
        }
        .apply_stats(&mut stats);
        assert_eq!(stats.critical, 150);
    }

    #[test]
    fn clan_luck_multiplies_existing_drop_rate_without_overflow() {
        let bonuses = ClanBonuses {
            luck_percent: 100,
            ..ClanBonuses::default()
        };
        assert_eq!(bonuses.item_drop_rate(1_000), 2_000);
        assert_eq!(bonuses.item_drop_rate(u16::MAX), u16::MAX);
    }
}
