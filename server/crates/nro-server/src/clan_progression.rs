use crate::live_ops::{LiveOpsState, StoredAdminReward};
use nro_data::GameCatalog;
use nro_domain::{ClanBonuses, ItemOption, ItemTemplateId};
use nro_persistence::ClanRecord;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const DAY_MS: u64 = 86_400_000;
const WEEK_MS: u64 = 7 * DAY_MS;
const VIETNAM_OFFSET_MS: u64 = 7 * 3_600_000;
pub(crate) const MOB_KILLS_PER_CLAN_XP: u16 = 1_000;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClanConfig {
    pub enabled: bool,
    pub point_thresholds: [i32; 9],
    pub base_member_slots: u8,
    pub critical_chance: u16,
    pub hp_leech_percent: u16,
    pub mp_leech_percent: u16,
    pub eligible_boss_ids: Vec<i32>,
    pub weekly_rewards: Vec<WeeklyRankReward>,
}

impl Default for ClanConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            point_thresholds: [10, 20, 40, 80, 160, 320, 640, 1_280, 2_560],
            base_member_slots: 10,
            critical_chance: 5,
            hp_leech_percent: 5,
            mp_leech_percent: 5,
            eligible_boss_ids: vec![
                -100, -101, -135, -136, -29, -203, -502, -10106, -366, -2, -64, -66, -500, -241003,
                -320, -321, -10104, -10105, -236, -214, -55,
                -163, -157, -158, -186, -183, crate::roaming_mabu::BOSS_ID,
                crate::custom_world_bosses::VUONG_LAM_BOSS_ID,
                crate::custom_world_bosses::LY_MO_UYEN_BOSS_ID,
                crate::custom_world_bosses::LUFFY_BOSS_ID,
                crate::custom_world_bosses::WORLD_BOSS_100B_ID,
            ],
            weekly_rewards: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeeklyRankReward {
    pub rank: u8,
    pub items: Vec<WeeklyRewardItem>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WeeklyRewardItem {
    pub template_id: i16,
    pub quantity: i32,
    #[serde(default)]
    pub options: Vec<WeeklyRewardOption>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WeeklyRewardOption {
    pub option_id: i16,
    pub param: i32,
}

impl ClanConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.point_thresholds[0] <= 0
            || self
                .point_thresholds
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return Err(
                "clan.point_thresholds must contain nine increasing positive totals".into(),
            );
        }
        if self.base_member_slots == 0 || self.base_member_slots > 246 {
            return Err("clan.base_member_slots must be between 1 and 246".into());
        }
        if [
            self.critical_chance,
            self.hp_leech_percent,
            self.mp_leech_percent,
        ]
        .iter()
        .any(|percent| *percent > 100)
        {
            return Err("clan critical/leech percentages must be between 0 and 100".into());
        }
        let mut bosses = HashSet::new();
        if self.eligible_boss_ids.len() > 1_000
            || self
                .eligible_boss_ids
                .iter()
                .any(|id| *id == 0 || !bosses.insert(*id))
        {
            return Err("clan.eligible_boss_ids contains invalid or duplicate IDs".into());
        }
        let mut ranks = HashSet::new();
        for reward in &self.weekly_rewards {
            if !(1..=10).contains(&reward.rank)
                || !ranks.insert(reward.rank)
                || reward.items.is_empty()
                || reward.items.len() > 32
            {
                return Err("clan.weekly_rewards needs unique ranks 1..10 with 1..32 items".into());
            }
            for item in &reward.items {
                if item.template_id < 0
                    || !(1..=100_000_000).contains(&item.quantity)
                    || item.options.len() > 32
                    || item
                        .options
                        .iter()
                        .any(|option| option.option_id < 0 || option.param < 0)
                    || (item.template_id == 861 && !item.options.is_empty())
                {
                    return Err(
                        "clan.weekly_rewards has an invalid item, ruby quantity or option".into(),
                    );
                }
            }
        }
        Ok(())
    }

    pub fn validate_catalog(&self, catalog: &GameCatalog) -> Result<(), String> {
        self.validate()?;
        for reward in &self.weekly_rewards {
            for item in &reward.items {
                if !catalog
                    .items
                    .contains_key(&ItemTemplateId(item.template_id))
                {
                    return Err(format!(
                        "Unknown clan weekly reward item {}",
                        item.template_id
                    ));
                }
                for option in &item.options {
                    if !catalog
                        .item_options
                        .iter()
                        .any(|template| template.id == option.option_id)
                    {
                        return Err(format!(
                            "Unknown clan weekly reward option {}",
                            option.option_id
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn level_for_points(&self, points: i32) -> u8 {
        self.point_thresholds
            .iter()
            .filter(|threshold| points >= **threshold)
            .count() as u8
    }

    #[must_use]
    pub fn bonuses(&self, level: u8) -> ClanBonuses {
        if !self.enabled {
            return ClanBonuses::default();
        }
        let percent = match level.min(9) {
            1 | 2 => 5,
            3..=5 => 10,
            6 => 15,
            7 => 20,
            8 => 25,
            9 => 35,
            _ => 0,
        };
        ClanBonuses {
            attack_percent: percent,
            hp_percent: if level >= 2 { percent } else { 0 },
            mp_percent: if level >= 2 { percent } else { 0 },
            critical_chance: if level >= 4 { self.critical_chance } else { 0 },
            critical_damage_percent: if level >= 6 { percent } else { 0 },
            hp_leech_percent: if level >= 5 { self.hp_leech_percent } else { 0 },
            mp_leech_percent: if level >= 5 { self.mp_leech_percent } else { 0 },
            mob_gold_percent: match level.min(9) {
                7 | 8 => 100,
                9 => 200,
                _ => 0,
            },
            luck_percent: if level >= 9 { 100 } else { 0 },
        }
    }

    pub fn update_clan(&self, clan: &mut ClanRecord) {
        clan.level = self.level_for_points(clan.clan_point);
        clan.max_member = self.base_member_slots.saturating_add(clan.level);
    }
}

#[must_use]
pub fn week_id(now_ms: u64) -> u64 {
    now_ms
        .saturating_add(VIETNAM_OFFSET_MS)
        .saturating_add(3 * DAY_MS)
        / WEEK_MS
}

fn clan_key(clan: &ClanRecord) -> String {
    format!("{}:{}:{}", clan.id.0, clan.create_time, clan.name)
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct ClanLifetimeProgress {
    pub points: i32,
    pub member_points: BTreeMap<i64, i32>,
    #[serde(default)]
    pub member_mob_kills: BTreeMap<i64, u16>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
pub struct ClanWeeklyScore {
    pub clan_id: i64,
    pub name: String,
    pub kills: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
pub struct ClanWeeklyWinner {
    pub rank: u8,
    pub clan_id: i64,
    pub name: String,
    pub kills: u64,
    pub member_ids: Vec<i64>,
    pub rewards_queued: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
pub struct ClanProgressionState {
    pub lifetime: BTreeMap<String, ClanLifetimeProgress>,
    pub weeks: BTreeMap<u64, BTreeMap<String, ClanWeeklyScore>>,
    pub settlements: BTreeMap<u64, Vec<ClanWeeklyWinner>>,
}

impl ClanProgressionState {
    pub fn mob_kill_remainder(&self, clan: &ClanRecord, player_id: i64) -> u16 {
        self.lifetime
            .get(&clan_key(clan))
            .and_then(|progress| progress.member_mob_kills.get(&player_id))
            .copied()
            .unwrap_or(0)
    }

    pub fn record_mob_kill(&mut self, clan: &ClanRecord, player_id: i64) -> bool {
        let Some(member) = clan.members.iter().find(|member| member.id.0 == player_id) else {
            return false;
        };
        let lifetime = self.lifetime.entry(clan_key(clan)).or_default();
        let kills = lifetime.member_mob_kills.entry(player_id).or_default();
        *kills = kills.saturating_add(1);
        if *kills < MOB_KILLS_PER_CLAN_XP {
            return false;
        }
        *kills %= MOB_KILLS_PER_CLAN_XP;
        lifetime.points = lifetime.points.max(clan.clan_point).saturating_add(1);
        let points = lifetime.member_points.entry(player_id).or_default();
        *points = (*points).max(member.clan_point).saturating_add(1);
        true
    }

    pub fn record_kill(&mut self, clan: &ClanRecord, player_id: i64, now_ms: u64) {
        let key = clan_key(clan);
        let lifetime = self.lifetime.entry(key.clone()).or_default();
        lifetime.points = lifetime.points.max(clan.clan_point).saturating_add(1);
        let previous = clan
            .members
            .iter()
            .find(|member| member.id.0 == player_id)
            .map_or(0, |member| member.clan_point);
        let member_points = lifetime.member_points.entry(player_id).or_insert(previous);
        *member_points = member_points.saturating_add(1);
        let score = self
            .weeks
            .entry(week_id(now_ms))
            .or_default()
            .entry(key)
            .or_insert_with(|| ClanWeeklyScore {
                clan_id: clan.id.0,
                name: clan.name.clone(),
                kills: 0,
            });
        score.kills = score.kills.saturating_add(1);
    }

    pub fn restore_clan(&self, config: &ClanConfig, clan: &mut ClanRecord) {
        if let Some(progress) = self.lifetime.get(&clan_key(clan)) {
            clan.clan_point = clan.clan_point.max(progress.points);
            for member in &mut clan.members {
                if let Some(points) = progress.member_points.get(&member.id.0) {
                    member.clan_point = member.clan_point.max(*points);
                }
            }
        }
        config.update_clan(clan);
    }

    pub fn ranking(&self, week: u64, clans: &[ClanRecord]) -> Vec<ClanWeeklyScore> {
        let active = clans.iter().map(clan_key).collect::<HashSet<_>>();
        let mut scores = self
            .weeks
            .get(&week)
            .into_iter()
            .flat_map(|scores| scores.iter())
            .filter(|(key, score)| active.contains(*key) && score.kills > 0)
            .map(|(_, score)| score.clone())
            .collect::<Vec<_>>();
        scores.sort_by(|left, right| {
            right
                .kills
                .cmp(&left.kills)
                .then(left.clan_id.cmp(&right.clan_id))
        });
        scores.truncate(10);
        scores
    }

    pub fn needs_settlement(&self, now_ms: u64, config: &ClanConfig) -> bool {
        self.weeks.keys().any(|week| *week < week_id(now_ms))
            || self.settlements.values().flatten().any(|winner| {
                !winner.rewards_queued
                    && config
                        .weekly_rewards
                        .iter()
                        .any(|reward| reward.rank == winner.rank)
            })
    }
}

pub fn settle_weeks(
    state: &mut LiveOpsState,
    config: &ClanConfig,
    clans: &[ClanRecord],
    now_ms: u64,
) {
    let current = week_id(now_ms);
    let completed = state
        .clan_progression
        .weeks
        .keys()
        .copied()
        .filter(|week| *week < current)
        .collect::<Vec<_>>();
    for week in completed {
        let ranking = state.clan_progression.ranking(week, clans);
        let winners = ranking
            .iter()
            .enumerate()
            .map(|(index, score)| ClanWeeklyWinner {
                rank: (index + 1) as u8,
                clan_id: score.clan_id,
                name: score.name.clone(),
                kills: score.kills,
                member_ids: clans
                    .iter()
                    .find(|clan| clan.id.0 == score.clan_id)
                    .map_or_else(Vec::new, |clan| {
                        clan.members.iter().map(|member| member.id.0).collect()
                    }),
                rewards_queued: false,
            })
            .collect();
        state
            .clan_progression
            .settlements
            .entry(week)
            .or_insert(winners);
        state.clan_progression.weeks.remove(&week);
    }
    for (week, winners) in &mut state.clan_progression.settlements {
        for winner in winners.iter_mut().filter(|winner| !winner.rewards_queued) {
            let Some(package) = config
                .weekly_rewards
                .iter()
                .find(|reward| reward.rank == winner.rank)
            else {
                continue;
            };
            for player_id in &winner.member_ids {
                let pending = state.pending_rewards.entry(*player_id).or_default();
                for (index, item) in package.items.iter().enumerate() {
                    let id = format!(
                        "clan-week-{week}-{}-{}-{index}-{player_id}",
                        winner.rank, winner.clan_id
                    );
                    if pending.iter().any(|reward| reward.id == id) {
                        continue;
                    }
                    pending.push_back(StoredAdminReward {
                        id,
                        template_id: ItemTemplateId(item.template_id),
                        quantity: i64::from(item.quantity),
                        options: item
                            .options
                            .iter()
                            .map(|option| ItemOption {
                                option_id: option.option_id,
                                param: option.param,
                            })
                            .collect(),
                        message: format!(
                            "Quà top {} bang săn boss tuần: {} ({} boss)",
                            winner.rank, winner.name, winner.kills
                        ),
                    });
                }
            }
            winner.rewards_queued = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clan(id: i64, points: i32) -> ClanRecord {
        ClanRecord {
            id: nro_domain::ClanId(id),
            name: format!("clan-{id}"),
            name2: String::new(),
            slogan: String::new(),
            img_id: 0,
            power_point: 1_000,
            max_member: 10,
            clan_point: points,
            level: 0,
            create_time: 1,
            members: vec![nro_persistence::ClanMemberRecord {
                id: nro_domain::PlayerId(id * 10),
                name: format!("member-{id}"),
                head: 0,
                body: 0,
                leg: 0,
                role: 0,
                power: 1_000,
                donate: 0,
                receive_donate: 0,
                clan_point: 0,
                member_point: 0,
                join_time: 1,
                ask_pea_time: 0,
            }],
        }
    }

    fn reward_config() -> ClanConfig {
        ClanConfig {
            weekly_rewards: vec![WeeklyRankReward {
                rank: 1,
                items: vec![
                    WeeklyRewardItem {
                        template_id: 457,
                        quantity: 10,
                        options: Vec::new(),
                    },
                    WeeklyRewardItem {
                        template_id: 861,
                        quantity: 500,
                        options: Vec::new(),
                    },
                    WeeklyRewardItem {
                        template_id: 1705,
                        quantity: 20,
                        options: Vec::new(),
                    },
                    WeeklyRewardItem {
                        template_id: 405,
                        quantity: 1,
                        options: vec![WeeklyRewardOption {
                            option_id: 50,
                            param: 17,
                        }],
                    },
                ],
            }],
            ..ClanConfig::default()
        }
    }

    #[test]
    fn weekly_top_ten_is_sorted_by_kills_then_stable_clan_id() {
        let clans = (1..=12).map(|id| clan(id, 0)).collect::<Vec<_>>();
        let mut state = ClanProgressionState::default();
        for clan in &clans {
            state.record_kill(clan, clan.members[0].id.0, 0);
        }
        state.record_kill(&clans[11], clans[11].members[0].id.0, 0);
        let top = state.ranking(week_id(0), &clans);
        assert_eq!(top.len(), 10);
        assert_eq!(top[0].clan_id, 12);
        assert_eq!(top[1].clan_id, 1);
        assert_eq!(top[9].clan_id, 9);
    }

    #[test]
    fn weekly_rewards_are_durable_idempotent_and_independent_from_clan_buffs() {
        let store = crate::live_ops::LiveOpsStore::ephemeral(1);
        let mut state = store.read().clone();
        let clan = clan(1, 9);
        state.clan_progression.record_kill(&clan, 10, 0);
        let config = reward_config();
        let previous_bonuses = config.bonuses(1);
        settle_weeks(&mut state, &config, std::slice::from_ref(&clan), WEEK_MS);
        assert_eq!(state.pending_rewards[&10].len(), 4);
        assert_eq!(
            state.pending_rewards[&10][3].options,
            vec![ItemOption {
                option_id: 50,
                param: 17
            }]
        );
        assert_eq!(config.bonuses(1), previous_bonuses);
        let pending = state.pending_rewards.clone();
        settle_weeks(&mut state, &config, std::slice::from_ref(&clan), WEEK_MS);
        assert_eq!(state.pending_rewards, pending);
        let mut restored = clan.clone();
        state.clan_progression.restore_clan(&config, &mut restored);
        assert_eq!(restored.clan_point, 10);
        assert_eq!(restored.level, 1);
        assert_eq!(restored.max_member, 11);
        assert!(state.clan_progression.weeks.is_empty());
        assert_eq!(state.clan_progression.settlements[&week_id(0)][0].kills, 1);
    }

    #[test]
    fn unconfigured_rewards_remain_claimable_after_config_is_completed() {
        let store = crate::live_ops::LiveOpsStore::ephemeral(1);
        let mut state = store.read().clone();
        let clan = clan(1, 0);
        state.clan_progression.record_kill(&clan, 10, 0);
        settle_weeks(
            &mut state,
            &ClanConfig::default(),
            std::slice::from_ref(&clan),
            WEEK_MS,
        );
        assert!(state.pending_rewards.is_empty());
        assert!(!state.clan_progression.settlements[&week_id(0)][0].rewards_queued);
        settle_weeks(&mut state, &reward_config(), &[clan], WEEK_MS);
        assert_eq!(state.pending_rewards[&10].len(), 4);
    }

    #[test]
    fn deleted_or_recreated_clan_does_not_inherit_old_points_or_top() {
        let mut state = ClanProgressionState::default();
        let original = clan(1, 0);
        state.record_kill(&original, 10, 0);
        let mut recreated = original.clone();
        recreated.create_time += 1;
        state.restore_clan(&ClanConfig::default(), &mut recreated);
        assert_eq!(recreated.clan_point, 0);
        assert!(state.ranking(week_id(0), &[recreated]).is_empty());
        assert!(state.ranking(week_id(0), &[]).is_empty());
    }

    #[test]
    fn clan_mob_xp_counts_each_member_independently_and_preserves_boss_ranking() {
        let config = ClanConfig::default();
        let mut clan = clan(1, 9);
        let mut second = clan.members[0].clone();
        second.id = nro_domain::PlayerId(20);
        clan.members.push(second);
        let mut state = ClanProgressionState::default();
        for _ in 0..999 {
            assert!(!state.record_mob_kill(&clan, 10));
        }
        assert!(!state.record_mob_kill(&clan, 20));
        state.restore_clan(&config, &mut clan);
        assert_eq!((clan.clan_point, clan.level), (9, 0));
        assert_eq!(state.mob_kill_remainder(&clan, 10), 999);
        assert_eq!(state.mob_kill_remainder(&clan, 20), 1);
        assert!(state.record_mob_kill(&clan, 10));
        state.restore_clan(&config, &mut clan);
        assert_eq!((clan.clan_point, clan.level, clan.max_member), (10, 1, 11));
        assert_eq!(clan.members[0].clan_point, 1);
        assert_eq!(clan.members[1].clan_point, 0);
        assert_eq!(state.mob_kill_remainder(&clan, 10), 0);
        for _ in 0..999 {
            assert!(!state.record_mob_kill(&clan, 10));
        }
        assert!(state.record_mob_kill(&clan, 10));
        state.restore_clan(&config, &mut clan);
        assert_eq!(clan.clan_point, 11);
        assert_eq!(clan.members[0].clan_point, 2);
        assert!(state.weeks.is_empty());
        assert!(state.settlements.is_empty());
        state.record_kill(&clan, 10, 0);
        state.restore_clan(&config, &mut clan);
        assert_eq!(clan.clan_point, 12);
        assert_eq!(state.ranking(week_id(0), &[clan])[0].kills, 1);
    }

    #[test]
    fn clan_mob_xp_ignores_outsiders_and_isolates_clan_changes_and_recreation() {
        let mut original = clan(1, 0);
        let mut state = ClanProgressionState::default();
        for _ in 0..999 {
            assert!(!state.record_mob_kill(&original, 10));
        }
        for _ in 0..1_000 {
            assert!(!state.record_mob_kill(&original, 99));
        }
        assert_eq!(state.mob_kill_remainder(&original, 99), 0);
        let member = original.members.pop().unwrap();
        assert!(!state.record_mob_kill(&original, 10));
        assert_eq!(state.mob_kill_remainder(&original, 10), 999);
        let mut other = clan(2, 0);
        other.members = vec![member.clone()];
        assert!(!state.record_mob_kill(&other, 10));
        assert_eq!(state.mob_kill_remainder(&other, 10), 1);
        let mut recreated = clan(1, 0);
        recreated.create_time += 1;
        assert_eq!(state.mob_kill_remainder(&recreated, 10), 0);
        assert!(!state.record_mob_kill(&recreated, 10));
        original.members.push(member);
        assert!(state.record_mob_kill(&original, 10));
        state.restore_clan(&ClanConfig::default(), &mut original);
        assert_eq!(original.clan_point, 1);
        assert_eq!(state.mob_kill_remainder(&other, 10), 1);
    }

    #[test]
    fn clan_mob_xp_saturates_existing_experience_without_losing_the_counter() {
        let mut clan = clan(1, i32::MAX);
        clan.members[0].clan_point = i32::MAX;
        let mut state = ClanProgressionState::default();
        for _ in 0..1_000 {
            state.record_mob_kill(&clan, 10);
        }
        state.restore_clan(&ClanConfig::default(), &mut clan);
        assert_eq!(clan.clan_point, i32::MAX);
        assert_eq!(clan.members[0].clan_point, i32::MAX);
        assert_eq!(clan.level, 9);
        assert_eq!(state.mob_kill_remainder(&clan, 10), 0);
    }

    #[test]
    fn clan_level_thresholds_are_total_points_and_capped_at_nine() {
        let config = ClanConfig::default();
        assert_eq!(config.level_for_points(0), 0);
        for (index, threshold) in config.point_thresholds.iter().enumerate() {
            assert_eq!(config.level_for_points(threshold - 1), index as u8);
            assert_eq!(config.level_for_points(*threshold), (index + 1) as u8);
        }
        assert_eq!(config.level_for_points(i32::MAX), 9);
    }

    #[test]
    fn clan_bonus_milestones_do_not_stack_previous_levels() {
        let config = ClanConfig::default();
        assert_eq!(config.bonuses(0), ClanBonuses::default());
        assert_eq!(config.bonuses(1).attack_percent, 5);
        assert_eq!(config.bonuses(1).hp_percent, 0);
        assert_eq!(config.bonuses(2).hp_percent, 5);
        assert_eq!(config.bonuses(3).attack_percent, 10);
        assert_eq!(config.bonuses(4).critical_chance, 5);
        assert_eq!(config.bonuses(5).hp_leech_percent, 5);
        assert_eq!(config.bonuses(6).critical_damage_percent, 15);
        assert_eq!(config.bonuses(7).mob_gold_percent, 100);
        assert_eq!(config.bonuses(8).hp_percent, 25);
        assert_eq!(config.bonuses(9).attack_percent, 35);
        assert_eq!(config.bonuses(9).mob_gold_percent, 200);
        assert_eq!(config.bonuses(9).luck_percent, 100);
    }

    #[test]
    fn weekly_reset_is_monday_midnight_vietnam_not_utc() {
        let monday_midnight = 1_792_342_800_000;
        assert_eq!(week_id(monday_midnight - 1) + 1, week_id(monday_midnight));
        assert_eq!(
            week_id(monday_midnight),
            week_id(monday_midnight + WEEK_MS - 1)
        );
    }

    #[test]
    fn invalid_weekly_packages_are_rejected() {
        let config: ClanConfig = serde_json::from_str(
            r#"{"weekly_rewards":[{"rank":1,"items":[{"template_id":457,"quantity":0}]}]}"#,
        )
        .unwrap();
        assert!(config.validate().is_err());
    }
}
