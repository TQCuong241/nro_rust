//! Persistent runtime overrides controlled by the local admin dashboard.

use nro_domain::{
    ItemOption, ItemTemplateId, MAX_EQUIPMENT_STARS, cap_equipment_star_options,
    equipment_star_param_within_limit,
};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    Mutex, RwLock, RwLockReadGuard,
    atomic::{AtomicBool, Ordering},
};

const LIVE_OPS_VERSION: &str = "1";
const MAX_LIVE_OPS_BYTES: u64 = 8 * 1024 * 1024;
const LIVE_OPS_COLLECTION: &str = "_nro_live_ops";
const CORE_DOC_ID: &str = "core";
const CLAN_PROGRESSION_DOC_ID: &str = "clan_progression";

#[cfg(test)]
#[path = "live_ops_clan_tests.rs"]
mod clan_tests;

pub use crate::drop_rules::{
    DropOptionProfile, DropRule as LiveDropRule, DropSource as LiveDropSource,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveMobOverride {
    pub map_id: i16,
    /// `None` applies to every mob on the map.
    pub mob_template_id: Option<i16>,
    pub max_hp: Option<i64>,
    pub damage_percent: Option<i16>,
    pub potential_percent: Option<i16>,
    /// Per-mob multiplier in percent, applied after the global server rate.
    pub reward_rate_percent: u16,
}

impl LiveMobOverride {
    pub fn validate(&self) -> Result<(), String> {
        if self.max_hp.is_some_and(|value| value <= 0) {
            return Err("HP quái phải lớn hơn 0".to_owned());
        }
        if self.damage_percent.is_some_and(|value| value < 0)
            || self.potential_percent.is_some_and(|value| value < 0)
        {
            return Err("Phần trăm quái không được âm".to_owned());
        }
        if self.reward_rate_percent == 0 || self.reward_rate_percent > 10_000 {
            return Err("Tỷ lệ thưởng quái phải từ 1% đến 10.000%".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveBossOverride {
    pub boss_id: i32,
    pub max_hp: Option<i64>,
    pub attack: Option<i64>,
    pub respawn_delay_ms: Option<u64>,
}

impl LiveBossOverride {
    pub fn validate(&self) -> Result<(), String> {
        if self.max_hp.is_some_and(|value| value <= 0) {
            return Err("HP boss phải lớn hơn 0".to_owned());
        }
        if self.attack.is_some_and(|value| value < 0) {
            return Err("Sức đánh boss không được âm".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveCustomBoss {
    pub id: i32,
    pub name: String,
    pub gender: i8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub map_id: i16,
    pub zone_id: Option<i16>,
    pub x: i16,
    pub y: i16,
    pub max_hp: i64,
    pub attack: i64,
    pub respawn_delay_ms: u64,
    pub skill_id: i16,
    pub attack_cooldown_ms: u64,
}

impl LiveCustomBoss {
    pub fn validate(&self) -> Result<(), String> {
        if self.id >= 0 {
            return Err("Boss tùy chỉnh phải dùng ID âm để không trùng Player ID".to_owned());
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 50 {
            return Err("Tên boss phải có từ 1 đến 50 ký tự".to_owned());
        }
        if self.max_hp <= 0 || self.attack < 0 || self.attack_cooldown_ms < 100 {
            return Err("Chỉ số boss tùy chỉnh không hợp lệ".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredAdminReward {
    /// Stable delivery key. Retries of the same admin command must reuse this id.
    pub id: String,
    pub template_id: ItemTemplateId,
    pub quantity: i64,
    pub options: Vec<ItemOption>,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveShopOfferOverride {
    pub shop_id: i16,
    pub tab_id: i16,
    pub item_id: ItemTemplateId,
    pub icon_item_id: ItemTemplateId,
    pub currency_type: i8,
    pub cost: i64,
    pub is_new: bool,
    pub is_sell: bool,
    pub options: Vec<ItemOption>,
    pub removed: bool,
}

impl LiveShopOfferOverride {
    pub fn validate(&self) -> Result<(), String> {
        if self.cost < 0 {
            return Err("Giá vật phẩm shop không được âm".to_owned());
        }
        if self.options.len() > 30 {
            return Err("Mỗi vật phẩm shop tối đa 30 option".to_owned());
        }
        validate_equipment_star_options(&self.options)?;
        Ok(())
    }
}

fn validate_equipment_star_options(options: &[ItemOption]) -> Result<(), String> {
    if options.iter().all(equipment_star_param_within_limit) {
        Ok(())
    } else {
        Err(format!(
            "Số sao trang bị phải từ 0 đến {MAX_EQUIPMENT_STARS}"
        ))
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LiveRankingStats {
    pub noel:[u32;3],
    pub player_name: String,
    pub mission_id: u16,
    pub mission_index: u8,
    pub mission_count: i32,
    pub master_power: u64,
    pub disciple_power: u64,
    pub gold_bars_spent: u64,
    pub boss_kills: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveBoxRewardRule {
    pub id: u64,
    pub box_template_id: ItemTemplateId,
    pub reward_template_id: ItemTemplateId,
    pub quantity_min: i32,
    pub quantity_max: i32,
    pub chance_per_million: u32,
    pub options: Vec<ItemOption>,
}

impl LiveBoxRewardRule {
    pub fn validate(&self) -> Result<(), String> {
        if self.quantity_min <= 0 || self.quantity_max < self.quantity_min {
            return Err("Số lượng phần thưởng không hợp lệ".to_owned());
        }
        if self.chance_per_million == 0 || self.chance_per_million > 1_000_000 {
            return Err("Tỷ lệ rơi phải từ 1 đến 1.000.000 (phần triệu)".to_owned());
        }
        validate_equipment_star_options(&self.options)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveEvent {
    pub id: i32,
    pub name: String,
    pub active: bool,
    pub exp_rate: u16,
    pub gold_rate: u16,
    pub description: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveMapGoldOverride {
    pub map_id: i16,
    pub gold_min: i32,
    pub gold_max: i32,
    pub drop_chance_percent: u8,
}

impl LiveMapGoldOverride {
    pub fn validate(&self) -> Result<(), String> {
        if self.map_id < 0 {
            return Err("Map ID không hợp lệ".to_owned());
        }
        if self.gold_min <= 0 || self.gold_max < self.gold_min {
            return Err("Khoảng vàng rơi (tối thiểu / tối đa) không hợp lệ".to_owned());
        }
        if self.drop_chance_percent > 100 {
            return Err("Tỷ lệ rơi vàng trên map phải từ 0 đến 100%".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveCustomNpc {
    pub id: i16,
    pub name: String,
    pub map_id: i16,
    pub x: i16,
    pub y: i16,
    pub avatar_id: i16,
    pub shop_id: Option<i16>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveOpsState {
    pub exp_rate: u16,
    pub disciple_exp_rate: u16,
    pub gold_rate_percent: u16,
    pub item_drop_rate_percent: u16,
    pub activation_drop_rate_percent: u16,
    pub god_drop_rate_percent: u16,
    pub next_drop_rule_id: u64,
    pub drop_rules: BTreeMap<u64, LiveDropRule>,
    pub box_reward_rules: BTreeMap<u64, LiveBoxRewardRule>,
    pub events: BTreeMap<i32, LiveEvent>,
    pub custom_npcs: BTreeMap<i16, LiveCustomNpc>,
    pub mob_overrides: BTreeMap<(i16, Option<i16>), LiveMobOverride>,
    pub boss_overrides: BTreeMap<i32, LiveBossOverride>,
    pub custom_bosses: BTreeMap<i32, LiveCustomBoss>,
    pub shop_overrides: BTreeMap<(i16, i16), LiveShopOfferOverride>,
    pub map_gold_overrides: BTreeMap<i16, LiveMapGoldOverride>,
    pub pending_rewards: BTreeMap<i64, VecDeque<StoredAdminReward>>,
    pub ranking_stats: BTreeMap<i64, LiveRankingStats>,
    pub red_ribbon_last_day: BTreeMap<i64, u64>,
    pub martial_ranks: BTreeMap<i64, (u64, u32, u32)>,
    pub treasure_visits: BTreeMap<i64, (u64, u8, u64)>,
    pub nightly_mabu_completed_day: Option<u64>,
    pub clan_progression: crate::clan_progression::ClanProgressionState,
}

impl LiveOpsState {
    fn defaults(exp_rate: u16) -> Self {
        Self {
            exp_rate: exp_rate.max(1),
            disciple_exp_rate: exp_rate.max(1),
            gold_rate_percent: 100,
            item_drop_rate_percent: 100,
            activation_drop_rate_percent: 100,
            god_drop_rate_percent: 100,
            next_drop_rule_id: 1,
            drop_rules: BTreeMap::new(),
            box_reward_rules: BTreeMap::new(),
            events: BTreeMap::new(),
            custom_npcs: BTreeMap::new(),
            mob_overrides: BTreeMap::new(),
            boss_overrides: BTreeMap::new(),
            custom_bosses: BTreeMap::new(),
            shop_overrides: BTreeMap::new(),
            map_gold_overrides: BTreeMap::new(),
            pending_rewards: BTreeMap::new(),
            ranking_stats: BTreeMap::new(),
            red_ribbon_last_day: BTreeMap::new(),
            martial_ranks: BTreeMap::new(),
            treasure_visits: BTreeMap::new(),
            nightly_mabu_completed_day: None,
            clan_progression: crate::clan_progression::ClanProgressionState::default(),
        }
    }

    fn apply_rates(&mut self, rates: crate::system_config::RuntimeRates) {
        self.exp_rate = rates.tnsm;
        self.disciple_exp_rate = rates.disciple_tnsm;
        self.gold_rate_percent = rates.gold_percent;
        self.item_drop_rate_percent = rates.item_drop_percent;
    }

    #[must_use]
    pub fn pending_reward_count(&self) -> usize {
        self.pending_rewards.values().map(VecDeque::len).sum()
    }
}
pub struct LiveOpsStore {
    path: Option<PathBuf>,
    state: RwLock<LiveOpsState>,
    write_gate: Mutex<()>,
    mob_farm: crate::mob_farm_store::MobFarmRuleStore,
    clan_mob_kills_dirty: AtomicBool,
    dirty_rankings: Mutex<HashSet<i64>>,
}

impl LiveOpsStore {
    pub fn load(runtime_directory: &Path, default_exp_rate: u16) -> io::Result<Self> {
        fs::create_dir_all(runtime_directory)?;
        let path = runtime_directory.join("live-ops.v1");
        recover_atomic_file(&path)?;
        let mut state = if nro_database::storage::enabled() {
            load_granular_mongo_state(&path, default_exp_rate)?
        } else {
            match read_limited_file(&path, MAX_LIVE_OPS_BYTES) {
                Ok(body) => decode_state(&body, default_exp_rate)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    LiveOpsState::defaults(default_exp_rate)
                }
                Err(error) => return Err(error),
            }
        };
        let mongodb_directory = runtime_directory
            .parent()
            .map(|p| p.join("mongodb"))
            .unwrap_or_else(|| runtime_directory.to_path_buf());
        let drop_store = crate::drop_rules::DropRuleStore::load_or_initialize(
            &mongodb_directory,
            runtime_directory,
            None,
        )
        .map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Không thể nạp cấu hình drop_rules.json: {err}"),
            )
        })?;
        state.drop_rules.clear();
        for rule in drop_store.list() {
            state.next_drop_rule_id = state.next_drop_rule_id.max(rule.id.saturating_add(1));
            state.drop_rules.insert(rule.id, rule);
        }
        Ok(Self {
            path: Some(path),
            state: RwLock::new(state),
            write_gate: Mutex::new(()),
            mob_farm: crate::mob_farm_store::MobFarmRuleStore::default(),
            clan_mob_kills_dirty: AtomicBool::new(false),
            dirty_rankings: Mutex::new(HashSet::new()),
        })
    }

    pub(crate) fn load_for_config(
        runtime_directory: &Path,
        config: &crate::AppConfig,
    ) -> io::Result<Self> {
        let mut store = Self::load(runtime_directory, config.exp_rate)?;
        store.mob_farm = crate::mob_farm_store::MobFarmRuleStore::from_config(config)?;
        if let Some(mut rates) = config.runtime_rates {
            rates.tnsm = config.exp_rate;
            let state = store.state.get_mut().expect("live ops state poisoned");
            state.apply_rates(rates);
            if let Some(path) = &store.path {
                if nro_database::storage::enabled() {
                    persist_core_mongo(state)?;
                } else {
                    persist_state(path, state)?;
                }
            }
        }
        Ok(store)
    }

    pub(crate) fn mob_farm_rules(&self) -> std::sync::Arc<nro_services::mob_farm::MobFarmRules> {
        self.mob_farm.snapshot()
    }

    #[cfg(test)]
    pub(crate) fn ephemeral(default_exp_rate: u16) -> Self {
        Self {
            path: None,
            state: RwLock::new(LiveOpsState::defaults(default_exp_rate)),
            write_gate: Mutex::new(()),
            mob_farm: crate::mob_farm_store::MobFarmRuleStore::default(),
            clan_mob_kills_dirty: AtomicBool::new(false),
            dirty_rankings: Mutex::new(HashSet::new()),
        }
    }

    pub fn read(&self) -> RwLockReadGuard<'_, LiveOpsState> {
        self.state.read().expect("live ops state poisoned")
    }

    /// Updates a player's derived ranking snapshot in memory and marks it dirty for
    /// batched persistence during autosave/shutdown — zero disk or MongoDB I/O on login.
    pub(crate) fn record_ranking_snapshot_deferred(
        &self,
        player_id: i64,
        update: impl FnOnce(&mut LiveRankingStats),
    ) {
        let changed = {
            let mut state = self.state.write().expect("live ops state poisoned");
            let entry = state.ranking_stats.entry(player_id).or_default();
            let before = entry.clone();
            update(entry);
            *entry != before
        };
        if changed {
            self.dirty_rankings
                .lock()
                .expect("dirty rankings lock poisoned")
                .insert(player_id);
        }
    }

    /// Updates multiple players' derived ranking snapshots in memory and marks changed
    /// entries dirty for batched persistence.
    pub(crate) fn record_ranking_snapshots_deferred<'a, T: 'a>(
        &self,
        items: impl IntoIterator<Item = (i64, &'a T)>,
        mut apply: impl FnMut(&mut LiveRankingStats, &T),
    ) {
        let mut changed_ids = Vec::new();
        {
            let mut state = self.state.write().expect("live ops state poisoned");
            for (player_id, item) in items {
                let entry = state.ranking_stats.entry(player_id).or_default();
                let before = entry.clone();
                apply(entry, item);
                if *entry != before {
                    changed_ids.push(player_id);
                }
            }
        }
        if !changed_ids.is_empty() {
            let mut dirty = self
                .dirty_rankings
                .lock()
                .expect("dirty rankings lock poisoned");
            dirty.extend(changed_ids);
        }
    }

    /// Durably updates a single player's ranking counters (e.g. boss kills, gold bars spent)
    /// without cloning the full `LiveOpsState` or blocking concurrent readers.
    pub(crate) fn update_ranking_counter(
        &self,
        player_id: i64,
        update: impl FnOnce(&mut LiveRankingStats),
    ) -> Result<(), String> {
        let _write_guard = self.write_gate.lock().expect("live ops write gate poisoned");
        let mut candidate = {
            let state = self.state.read().expect("live ops state poisoned");
            state
                .ranking_stats
                .get(&player_id)
                .cloned()
                .unwrap_or_default()
        };
        update(&mut candidate);
        if let Some(path) = &self.path {
            if nro_database::storage::enabled() {
                persist_ranking_mongo(player_id, &candidate)
                    .map_err(|error| format!("Không thể lưu xếp hạng người chơi: {error}"))?;
            } else {
                let mut next = self.state.read().expect("live ops state poisoned").clone();
                next.ranking_stats.insert(player_id, candidate.clone());
                persist_state(path, &next)
                    .map_err(|error| format!("Không thể lưu cấu hình Live Ops: {error}"))?;
                *self.state.write().expect("live ops state poisoned") = next;
                self.clan_mob_kills_dirty.store(false, Ordering::Release);
                self.dirty_rankings
                    .lock()
                    .expect("dirty rankings lock poisoned")
                    .clear();
                return Ok(());
            }
        }
        self.state
            .write()
            .expect("live ops state poisoned")
            .ranking_stats
            .insert(player_id, candidate);
        self.dirty_rankings
            .lock()
            .expect("dirty rankings lock poisoned")
            .remove(&player_id);
        Ok(())
    }

    pub(crate) fn record_clan_mob_kill(
        &self,
        config: &crate::clan_progression::ClanConfig,
        clan: &nro_persistence::ClanRecord,
        player_id: i64,
    ) -> Result<Option<nro_persistence::ClanRecord>, String> {
        if !config.enabled || !clan.members.iter().any(|member| member.id.0 == player_id) {
            return Ok(None);
        }
        let _write_guard = self.write_gate.lock().expect("live ops write gate poisoned");
        {
            let mut current = self.state.write().expect("live ops state poisoned");
            if current.clan_progression.mob_kill_remainder(clan, player_id)
                < crate::clan_progression::MOB_KILLS_PER_CLAN_XP - 1
            {
                current.clan_progression.record_mob_kill(clan, player_id);
                self.clan_mob_kills_dirty.store(true, Ordering::Release);
                return Ok(None);
            }
        }
        let mut next_clan_progression = self
            .state
            .read()
            .expect("live ops state poisoned")
            .clan_progression
            .clone();
        next_clan_progression.record_mob_kill(clan, player_id);
        let mut updated = clan.clone();
        next_clan_progression.restore_clan(config, &mut updated);
        if let Some(path) = &self.path {
            if nro_database::storage::enabled() {
                persist_clan_progression_mongo(&next_clan_progression)
                    .map_err(|error| format!("Cannot save clan mob XP: {error}"))?;
            } else {
                let mut next = self.state.read().expect("live ops state poisoned").clone();
                next.clan_progression = next_clan_progression.clone();
                persist_state(path, &next)
                    .map_err(|error| format!("Cannot save clan mob XP: {error}"))?;
            }
        }
        self.state
            .write()
            .expect("live ops state poisoned")
            .clan_progression = next_clan_progression;
        self.clan_mob_kills_dirty.store(false, Ordering::Release);
        Ok(Some(updated))
    }

    pub(crate) fn flush_clan_mob_kills(&self) -> Result<(), String> {
        self.flush_deferred()
    }

    /// Flushes any deferred ranking snapshots and clan mob kill remainders cleanly
    /// without blocking concurrent readers.
    pub(crate) fn flush_deferred(&self) -> Result<(), String> {
        let _write_guard = self.write_gate.lock().expect("live ops write gate poisoned");
        let clan_dirty = self.clan_mob_kills_dirty.load(Ordering::Acquire);
        let ranking_ids: Vec<i64> = {
            let dirty = self
                .dirty_rankings
                .lock()
                .expect("dirty rankings lock poisoned");
            dirty.iter().copied().collect()
        };
        if !clan_dirty && ranking_ids.is_empty() {
            return Ok(());
        }
        if let Some(path) = &self.path {
            if nro_database::storage::enabled() {
                if clan_dirty {
                    let snapshot = self
                        .state
                        .read()
                        .expect("live ops state poisoned")
                        .clan_progression
                        .clone();
                    persist_clan_progression_mongo(&snapshot)
                        .map_err(|error| format!("Cannot save clan mob kill progress: {error}"))?;
                    self.clan_mob_kills_dirty.store(false, Ordering::Release);
                }
                if !ranking_ids.is_empty() {
                    let entries: Vec<(i64, LiveRankingStats)> = {
                        let state = self.state.read().expect("live ops state poisoned");
                        ranking_ids
                            .iter()
                            .filter_map(|id| {
                                state.ranking_stats.get(id).cloned().map(|stats| (*id, stats))
                            })
                            .collect()
                    };
                    for (player_id, stats) in entries {
                        persist_ranking_mongo(player_id, &stats)
                            .map_err(|error| format!("Cannot save ranking snapshot: {error}"))?;
                        self.dirty_rankings
                            .lock()
                            .expect("dirty rankings lock poisoned")
                            .remove(&player_id);
                    }
                }
                return Ok(());
            }
            let snapshot = self.state.read().expect("live ops state poisoned").clone();
            persist_state(path, &snapshot)
                .map_err(|error| format!("Cannot save clan mob kill progress: {error}"))?;
        }
        self.clan_mob_kills_dirty.store(false, Ordering::Release);
        self.dirty_rankings
            .lock()
            .expect("dirty rankings lock poisoned")
            .clear();
        Ok(())
    }

    pub fn mutate<T>(
        &self,
        mutation: impl FnOnce(&mut LiveOpsState) -> Result<T, String>,
    ) -> Result<T, String> {
        let _write_guard = self.write_gate.lock().expect("live ops write gate poisoned");
        let current_snapshot = self.state.read().expect("live ops state poisoned").clone();
        let mut next = current_snapshot.clone();
        let result = mutation(&mut next)?;
        let mongo_enabled = nro_database::storage::enabled();
        let clan_changed = current_snapshot.clan_progression != next.clan_progression;
        let persisted_rankings: Vec<i64> = if mongo_enabled {
            next.ranking_stats
                .iter()
                .filter_map(|(&id, stats)| {
                    (current_snapshot.ranking_stats.get(&id) != Some(stats)).then_some(id)
                })
                .collect()
        } else {
            Vec::new()
        };
        if let Some(path) = &self.path {
            if mongo_enabled {
                persist_diff_mongo(&current_snapshot, &next)
                    .map_err(|error| format!("Không thể lưu cấu hình Live Ops: {error}"))?;
            } else {
                persist_state(path, &next)
                    .map_err(|error| format!("Không thể lưu cấu hình Live Ops: {error}"))?;
            }
        }
        *self.state.write().expect("live ops state poisoned") = next;
        if !mongo_enabled {
            self.clan_mob_kills_dirty.store(false, Ordering::Release);
            self.dirty_rankings
                .lock()
                .expect("dirty rankings lock poisoned")
                .clear();
        } else {
            if clan_changed {
                self.clan_mob_kills_dirty.store(false, Ordering::Release);
            }
            if !persisted_rankings.is_empty() {
                let mut dirty = self
                    .dirty_rankings
                    .lock()
                    .expect("dirty rankings lock poisoned");
                for id in persisted_rankings {
                    dirty.remove(&id);
                }
            }
        }
        Ok(result)
    }

    /// Durably queues an item for the recipient snapshot before any player/currency mutation.
    /// Reusing the same command reward id is idempotent for each player.
    pub fn queue_admin_reward_for_players(
        &self,
        player_ids: &[i64],
        reward: &StoredAdminReward,
    ) -> Result<usize, String> {
        if reward.id.is_empty() || reward.id.len() > 128 || reward.quantity <= 0 {
            return Err("Quà admin đang chờ không hợp lệ".to_owned());
        }
        self.mutate(|state| {
            let mut inserted = 0_usize;
            for player_id in player_ids {
                let mut reward = reward.clone();
                reward.id = format!("{}-{player_id}", reward.id);
                let pending = state.pending_rewards.entry(*player_id).or_default();
                if !pending.iter().any(|item| item.id == reward.id) {
                    pending.push_back(reward);
                    inserted = inserted.saturating_add(1);
                }
            }
            Ok(inserted)
        })
    }
}

fn encode_core_state(state: &LiveOpsState) -> String {
    let mut body = format!("version\t{LIVE_OPS_VERSION}\n");
    if let Some(day) = state.nightly_mabu_completed_day {
        body.push_str(&format!("nightly-mabu-completed\t{day}\n"));
    }
    body.push_str(&format!(
        "rates\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        state.exp_rate,
        state.gold_rate_percent,
        state.next_drop_rule_id,
        state.disciple_exp_rate,
        state.activation_drop_rate_percent,
        state.god_drop_rate_percent,
        state.item_drop_rate_percent
    ));
    for rule in state.drop_rules.values() {
        body.push_str(&format!(
            "drop\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            rule.id,
            rule.source.as_str(),
            encode_optional(rule.source_id),
            encode_optional(rule.map_id),
            rule.template_id.0,
            rule.quantity_min,
            rule.quantity_max,
            rule.chance_per_million,
            u8::from(rule.public),
            encode_options(&rule.options),
        ));
    }
    for value in state.mob_overrides.values() {
        body.push_str(&format!(
            "mob\t{}\t{}\t{}\t{}\t{}\t{}\n",
            value.map_id,
            encode_optional(value.mob_template_id),
            encode_optional(value.max_hp),
            encode_optional(value.damage_percent),
            encode_optional(value.potential_percent),
            value.reward_rate_percent,
        ));
    }
    for value in state.boss_overrides.values() {
        body.push_str(&format!(
            "boss\t{}\t{}\t{}\t{}\n",
            value.boss_id,
            encode_optional(value.max_hp),
            encode_optional(value.attack),
            encode_optional(value.respawn_delay_ms),
        ));
    }
    for value in state.custom_bosses.values() {
        body.push_str(&format!(
            "custom-boss\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            value.id,
            percent_encode(&value.name),
            value.gender,
            value.head,
            value.body,
            value.leg,
            value.map_id,
            encode_optional(value.zone_id),
            value.x,
            value.y,
            value.max_hp,
            value.attack,
            value.respawn_delay_ms,
            value.skill_id,
            value.attack_cooldown_ms,
        ));
    }
    for value in state.shop_overrides.values() {
        body.push_str(&format!(
            "shop-offer\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            value.shop_id,
            value.tab_id,
            value.item_id.0,
            value.icon_item_id.0,
            value.currency_type,
            value.cost,
            u8::from(value.is_new),
            u8::from(value.is_sell),
            encode_options(&value.options),
            u8::from(value.removed),
        ));
    }
    for value in state.map_gold_overrides.values() {
        body.push_str(&format!(
            "map-gold\t{}\t{}\t{}\t{}\n",
            value.map_id, value.gold_min, value.gold_max, value.drop_chance_percent,
        ));
    }
    for (clan_id, day) in &state.red_ribbon_last_day {
        body.push_str(&format!("red-day\t{clan_id}\t{day}\n"));
    }
    for (player_id, (rank, wins, losses)) in &state.martial_ranks {
        body.push_str(&format!("martial-rank\t{player_id}\t{rank}\t{wins}\t{losses}\n"));
    }
    for (player_id, (day, count, last_opened_at_ms)) in &state.treasure_visits {
        body.push_str(&format!(
            "treasure-visit\t{player_id}\t{day}\t{count}\t{last_opened_at_ms}\n"
        ));
    }
    body
}

fn encode_reward_line(player_id: i64, reward: &StoredAdminReward) -> String {
    format!(
        "reward\t{}\t{}\t{}\t{}\t{}\t{}",
        player_id,
        reward.template_id.0,
        reward.quantity,
        encode_options(&reward.options),
        percent_encode(&reward.message),
        percent_encode(&reward.id),
    )
}

fn encode_ranking_line(player_id: i64, stats: &LiveRankingStats) -> String {
    format!(
        "rank\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        player_id,
        percent_encode(&stats.player_name),
        stats.mission_id,
        stats.mission_index,
        stats.mission_count,
        stats.master_power,
        stats.disciple_power,
        stats.gold_bars_spent,
        stats.boss_kills,stats.noel[0],stats.noel[1],stats.noel[2],
    )
}

fn encode_state(state: &LiveOpsState) -> String {
    let mut body = encode_core_state(state);
    for (player_id, rewards) in &state.pending_rewards {
        for reward in rewards {
            body.push_str(&encode_reward_line(*player_id, reward));
            body.push('\n');
        }
    }
    for (player_id, stats) in &state.ranking_stats {
        body.push_str(&encode_ranking_line(*player_id, stats));
        body.push('\n');
    }
    body.push_str("clan-progression\t");
    body.push_str(
        &serde_json::to_string(&state.clan_progression).expect("clan progression serializes"),
    );
    body.push('\n');
    body
}

fn core_fields_changed(before: &LiveOpsState, after: &LiveOpsState) -> bool {
    before.exp_rate != after.exp_rate
        || before.disciple_exp_rate != after.disciple_exp_rate
        || before.gold_rate_percent != after.gold_rate_percent
        || before.item_drop_rate_percent != after.item_drop_rate_percent
        || before.activation_drop_rate_percent != after.activation_drop_rate_percent
        || before.god_drop_rate_percent != after.god_drop_rate_percent
        || before.next_drop_rule_id != after.next_drop_rule_id
        || before.drop_rules != after.drop_rules
        || before.box_reward_rules != after.box_reward_rules
        || before.events != after.events
        || before.custom_npcs != after.custom_npcs
        || before.mob_overrides != after.mob_overrides
        || before.boss_overrides != after.boss_overrides
        || before.custom_bosses != after.custom_bosses
        || before.shop_overrides != after.shop_overrides
        || before.map_gold_overrides != after.map_gold_overrides
        || before.red_ribbon_last_day != after.red_ribbon_last_day
        || before.martial_ranks != after.martial_ranks
        || before.treasure_visits != after.treasure_visits
        || before.nightly_mabu_completed_day != after.nightly_mabu_completed_day
}

fn mongo_db() -> io::Result<&'static nro_database::MongoDatabase> {
    nro_database::storage::database()
        .ok_or_else(|| io::Error::other("MongoDB storage is not configured"))
}

fn persist_core_mongo(state: &LiveOpsState) -> io::Result<()> {
    let database = mongo_db()?;
    let body = encode_core_state(state);
    database
        .collection(LIVE_OPS_COLLECTION)
        .update_one(
            nro_database::bson::doc! { "_id": CORE_DOC_ID },
            nro_database::bson::doc! {
                "$set": {
                    "kind": "core",
                    "body": body,
                    "updated_at": nro_database::bson::DateTime::now(),
                }
            },
        )
        .upsert(true)
        .run()
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

fn persist_clan_progression_mongo(
    progression: &crate::clan_progression::ClanProgressionState,
) -> io::Result<()> {
    let database = mongo_db()?;
    let json = serde_json::to_string(progression).map_err(io::Error::other)?;
    database
        .collection(LIVE_OPS_COLLECTION)
        .update_one(
            nro_database::bson::doc! { "_id": CLAN_PROGRESSION_DOC_ID },
            nro_database::bson::doc! {
                "$set": {
                    "kind": "clan_progression",
                    "json": json,
                    "updated_at": nro_database::bson::DateTime::now(),
                }
            },
        )
        .upsert(true)
        .run()
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

fn persist_ranking_mongo(player_id: i64, stats: &LiveRankingStats) -> io::Result<()> {
    let database = mongo_db()?;
    let doc_id = format!("rank:{player_id}");
    let line = encode_ranking_line(player_id, stats);
    let master_power = i64::try_from(stats.master_power).unwrap_or(i64::MAX);
    let boss_kills = i64::try_from(stats.boss_kills).unwrap_or(i64::MAX);
    let gold_bars_spent = i64::try_from(stats.gold_bars_spent).unwrap_or(i64::MAX);
    database
        .collection(LIVE_OPS_COLLECTION)
        .update_one(
            nro_database::bson::doc! { "_id": doc_id },
            nro_database::bson::doc! {
                "$set": {
                    "kind": "rank",
                    "player_id": player_id,
                    "line": line,
                    "master_power": master_power,
                    "boss_kills": boss_kills,
                    "gold_bars_spent": gold_bars_spent,
                    "updated_at": nro_database::bson::DateTime::now(),
                }
            },
        )
        .upsert(true)
        .run()
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

fn delete_ranking_mongo(player_id: i64) -> io::Result<()> {
    let database = mongo_db()?;
    database
        .collection(LIVE_OPS_COLLECTION)
        .delete_one(nro_database::bson::doc! { "_id": format!("rank:{player_id}") })
        .run()
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

fn persist_rewards_mongo(player_id: i64, rewards: &VecDeque<StoredAdminReward>) -> io::Result<()> {
    let database = mongo_db()?;
    let doc_id = format!("reward:{player_id}");
    if rewards.is_empty() {
        database
            .collection(LIVE_OPS_COLLECTION)
            .delete_one(nro_database::bson::doc! { "_id": doc_id })
            .run()
            .map_err(|error| io::Error::other(error.to_string()))?;
        return Ok(());
    }
    let lines: Vec<String> = rewards
        .iter()
        .map(|reward| encode_reward_line(player_id, reward))
        .collect();
    database
        .collection(LIVE_OPS_COLLECTION)
        .update_one(
            nro_database::bson::doc! { "_id": doc_id },
            nro_database::bson::doc! {
                "$set": {
                    "kind": "reward",
                    "player_id": player_id,
                    "lines": lines,
                    "updated_at": nro_database::bson::DateTime::now(),
                }
            },
        )
        .upsert(true)
        .run()
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

fn persist_all_granular_mongo(state: &LiveOpsState) -> io::Result<()> {
    persist_core_mongo(state)?;
    persist_clan_progression_mongo(&state.clan_progression)?;
    for (&player_id, stats) in &state.ranking_stats {
        persist_ranking_mongo(player_id, stats)?;
    }
    for (&player_id, rewards) in &state.pending_rewards {
        if !rewards.is_empty() {
            persist_rewards_mongo(player_id, rewards)?;
        }
    }
    Ok(())
}

fn persist_diff_mongo(before: &LiveOpsState, after: &LiveOpsState) -> io::Result<()> {
    if core_fields_changed(before, after) {
        persist_core_mongo(after)?;
    }
    if before.clan_progression != after.clan_progression {
        persist_clan_progression_mongo(&after.clan_progression)?;
    }
    let mut ranking_ids: HashSet<i64> = HashSet::new();
    for (&id, stats) in &after.ranking_stats {
        if before.ranking_stats.get(&id) != Some(stats) {
            ranking_ids.insert(id);
        }
    }
    for &id in before.ranking_stats.keys() {
        if !after.ranking_stats.contains_key(&id) {
            ranking_ids.insert(id);
        }
    }
    for id in ranking_ids {
        if let Some(stats) = after.ranking_stats.get(&id) {
            persist_ranking_mongo(id, stats)?;
        } else {
            delete_ranking_mongo(id)?;
        }
    }
    let mut reward_ids: HashSet<i64> = HashSet::new();
    for (&id, rewards) in &after.pending_rewards {
        if before.pending_rewards.get(&id) != Some(rewards) {
            reward_ids.insert(id);
        }
    }
    for &id in before.pending_rewards.keys() {
        if !after.pending_rewards.contains_key(&id) {
            reward_ids.insert(id);
        }
    }
    let empty_queue = VecDeque::new();
    for id in reward_ids {
        let queue = after.pending_rewards.get(&id).unwrap_or(&empty_queue);
        persist_rewards_mongo(id, queue)?;
    }
    Ok(())
}

fn load_granular_mongo_state(path: &Path, default_exp_rate: u16) -> io::Result<LiveOpsState> {
    let database = mongo_db()?;
    database
        .ensure_collection(LIVE_OPS_COLLECTION)
        .map_err(|error| io::Error::other(error.to_string()))?;
    let _ = database
        .database()
        .run_command(nro_database::bson::doc! {
            "createIndexes": LIVE_OPS_COLLECTION,
            "indexes": [{
                "key": { "kind": 1, "player_id": 1 },
                "name": "live_ops_kind_player_idx",
            }]
        })
        .run();
    let collection = database.collection(LIVE_OPS_COLLECTION);
    let core_doc = collection
        .find_one(nro_database::bson::doc! { "_id": CORE_DOC_ID })
        .run()
        .map_err(|error| io::Error::other(error.to_string()))?;
    let Some(core_doc) = core_doc else {
        // First boot after upgrade: transparently migrate legacy `_nro_state/runtime/live-ops.v1`.
        return match read_limited_file(path, MAX_LIVE_OPS_BYTES) {
            Ok(body) => {
                let state = decode_state(&body, default_exp_rate)?;
                persist_all_granular_mongo(&state)?;
                Ok(state)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let state = LiveOpsState::defaults(default_exp_rate);
                persist_core_mongo(&state)?;
                Ok(state)
            }
            Err(error) => Err(error),
        };
    };
    let core_body = core_doc
        .get_str("body")
        .map_err(|error| invalid_data(format!("invalid live ops core document: {error}")))?;
    let mut state = decode_state(core_body, default_exp_rate)?;
    let cursor = collection
        .find(nro_database::bson::doc! { "_id": { "$ne": CORE_DOC_ID } })
        .run()
        .map_err(|error| io::Error::other(error.to_string()))?;
    for row in cursor {
        let doc = row.map_err(|error| io::Error::other(error.to_string()))?;
        let kind = doc.get_str("kind").unwrap_or("");
        match kind {
            "clan_progression" => {
                let json = doc.get_str("json").map_err(|error| {
                    invalid_data(format!("invalid live ops clan_progression doc: {error}"))
                })?;
                state.clan_progression = serde_json::from_str(json).map_err(|error| {
                    invalid_data(format!("invalid live ops clan_progression json: {error}"))
                })?;
            }
            "rank" => {
                let line = doc.get_str("line").map_err(|error| {
                    invalid_data(format!("invalid live ops rank doc: {error}"))
                })?;
                let synthetic = format!("version\t{LIVE_OPS_VERSION}\n{line}\n");
                let parsed = decode_state(&synthetic, default_exp_rate)?;
                state.ranking_stats.extend(parsed.ranking_stats);
            }
            "reward" => {
                let lines = doc.get_array("lines").map_err(|error| {
                    invalid_data(format!("invalid live ops reward doc: {error}"))
                })?;
                let mut synthetic = format!("version\t{LIVE_OPS_VERSION}\n");
                for entry in lines {
                    let line = entry.as_str().ok_or_else(|| {
                        invalid_data("invalid live ops reward entry type")
                    })?;
                    synthetic.push_str(line);
                    synthetic.push('\n');
                }
                let parsed = decode_state(&synthetic, default_exp_rate)?;
                for (player_id, rewards) in parsed.pending_rewards {
                    state
                        .pending_rewards
                        .entry(player_id)
                        .or_default()
                        .extend(rewards);
                }
            }
            _ => {}
        }
    }
    Ok(state)
}

fn decode_state(body: &str, default_exp_rate: u16) -> io::Result<LiveOpsState> {
    let mut state = LiveOpsState::defaults(default_exp_rate);
    let mut version_seen = false;
    let mut clan_progression_seen = false;
    for (line_index, line) in body.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let fields = line.split('\t').collect::<Vec<_>>();
        match fields.first().copied() {
            Some("version") if fields.len() == 2 => {
                if fields[1] != LIVE_OPS_VERSION || version_seen {
                    return Err(invalid_data("unsupported or duplicate live ops version"));
                }
                version_seen = true;
            }
            Some("nightly-mabu-completed") if fields.len() == 2 => {
                if state.nightly_mabu_completed_day.is_some() {
                    return Err(invalid_data("duplicate nightly Mabu completion"));
                }
                state.nightly_mabu_completed_day = Some(parse(fields[1], "nightly Mabu day")?);
            }
            Some("rates") if fields.len() >= 4 => {
                let parsed_exp_rate: u16 = parse(fields[1], "exp rate")?;
                state.exp_rate = if default_exp_rate > 1 {
                    parsed_exp_rate.max(default_exp_rate)
                } else {
                    parsed_exp_rate
                };
                state.gold_rate_percent = parse(fields[2], "gold rate")?;
                state.next_drop_rule_id = parse(fields[3], "next drop rule id")?;
                if fields.len() > 4 {
                    let parsed_disciple_rate: u16 = parse(fields[4], "disciple exp rate")?;
                    state.disciple_exp_rate = if default_exp_rate > 1 {
                        parsed_disciple_rate.max(default_exp_rate)
                    } else {
                        parsed_disciple_rate
                    };
                }
                if fields.len() > 5 {
                    state.activation_drop_rate_percent = parse(fields[5], "activation drop rate")?;
                }
                if fields.len() > 6 {
                    state.god_drop_rate_percent = parse(fields[6], "god drop rate")?;
                }
                if fields.len() > 7 {
                    state.item_drop_rate_percent = parse(fields[7], "item drop rate")?;
                }
            }
            Some("drop") if fields.len() == 11 => {
                let source = LiveDropSource::parse(fields[2]).map_err(invalid_data)?;
                let map_id: Option<i16> = parse_optional(fields[4], "drop map id")?;
                let rule = LiveDropRule {
                    id: parse(fields[1], "drop id")?,
                    enabled: true,
                    source,
                    source_id: parse_optional(fields[3], "drop source id")?,
                    map_id,
                    is_global: source == LiveDropSource::Boss || map_id.is_none(),
                    min_level: None,
                    max_level: None,
                    template_id: ItemTemplateId(parse(fields[5], "drop item id")?),
                    quantity_min: parse(fields[6], "drop minimum quantity")?,
                    quantity_max: parse(fields[7], "drop maximum quantity")?,
                    chance_per_million: parse(fields[8], "drop chance")?,
                    public: parse_bool(fields[9])?,
                    options: decode_options(fields[10])?,
                    option_profile: None,
                    description: String::new(),
                    account_active_required: None,
                    required_option: None,
                    revision: 1,
                };
                rule.validate(None).map_err(invalid_data)?;
                state.next_drop_rule_id = state.next_drop_rule_id.max(rule.id.saturating_add(1));
                state.drop_rules.insert(rule.id, rule);
            }
            Some("mob") if fields.len() == 7 => {
                let value = LiveMobOverride {
                    map_id: parse(fields[1], "mob map id")?,
                    mob_template_id: parse_optional(fields[2], "mob template id")?,
                    max_hp: parse_optional(fields[3], "mob max hp")?,
                    damage_percent: parse_optional(fields[4], "mob damage percent")?,
                    potential_percent: parse_optional(fields[5], "mob potential percent")?,
                    reward_rate_percent: parse(fields[6], "mob reward rate")?,
                };
                value.validate().map_err(invalid_data)?;
                state
                    .mob_overrides
                    .insert((value.map_id, value.mob_template_id), value);
            }
            Some("boss") if fields.len() == 5 => {
                let value = LiveBossOverride {
                    boss_id: parse(fields[1], "boss id")?,
                    max_hp: parse_optional(fields[2], "boss max hp")?,
                    attack: parse_optional(fields[3], "boss attack")?,
                    respawn_delay_ms: parse_optional(fields[4], "boss respawn delay")?,
                };
                value.validate().map_err(invalid_data)?;
                state.boss_overrides.insert(value.boss_id, value);
            }
            Some("custom-boss") if fields.len() == 16 => {
                let value = LiveCustomBoss {
                    id: parse(fields[1], "custom boss id")?,
                    name: percent_decode(fields[2])?,
                    gender: parse(fields[3], "custom boss gender")?,
                    head: parse(fields[4], "custom boss head")?,
                    body: parse(fields[5], "custom boss body")?,
                    leg: parse(fields[6], "custom boss leg")?,
                    map_id: parse(fields[7], "custom boss map")?,
                    zone_id: parse_optional(fields[8], "custom boss zone")?,
                    x: parse(fields[9], "custom boss x")?,
                    y: parse(fields[10], "custom boss y")?,
                    max_hp: parse(fields[11], "custom boss hp")?,
                    attack: parse(fields[12], "custom boss attack")?,
                    respawn_delay_ms: parse(fields[13], "custom boss respawn")?,
                    skill_id: parse(fields[14], "custom boss skill")?,
                    attack_cooldown_ms: parse(fields[15], "custom boss cooldown")?,
                };
                value.validate().map_err(invalid_data)?;
                state.custom_bosses.insert(value.id, value);
            }
            Some("shop-offer") if fields.len() == 11 => {
                let value = LiveShopOfferOverride {
                    shop_id: parse(fields[1], "shop id")?,
                    tab_id: parse(fields[2], "shop tab id")?,
                    item_id: ItemTemplateId(parse(fields[3], "shop item id")?),
                    icon_item_id: ItemTemplateId(parse(fields[4], "shop icon item id")?),
                    currency_type: parse(fields[5], "shop currency type")?,
                    cost: parse(fields[6], "shop cost")?,
                    is_new: parse_bool(fields[7])?,
                    is_sell: parse_bool(fields[8])?,
                    options: decode_options(fields[9])?,
                    removed: parse_bool(fields[10])?,
                };
                value.validate().map_err(invalid_data)?;
                state
                    .shop_overrides
                    .insert((value.shop_id, value.item_id.0), value);
            }
            Some("map-gold") if fields.len() == 5 => {
                let value = LiveMapGoldOverride {
                    map_id: parse(fields[1], "map gold map id")?,
                    gold_min: parse(fields[2], "map gold min")?,
                    gold_max: parse(fields[3], "map gold max")?,
                    drop_chance_percent: parse(fields[4], "map gold chance")?,
                };
                value.validate().map_err(invalid_data)?;
                state.map_gold_overrides.insert(value.map_id, value);
            }
            Some("reward") if matches!(fields.len(), 6 | 7) => {
                let player_id = parse(fields[1], "reward player id")?;
                let reward = StoredAdminReward {
                    id: if fields.len() == 7 {
                        percent_decode(fields[6])?
                    } else {
                        format!("legacy-{player_id}-{}", line_index.saturating_add(1))
                    },
                    template_id: ItemTemplateId(parse(fields[2], "reward item id")?),
                    quantity: parse(fields[3], "reward quantity")?,
                    options: decode_options(fields[4])?,
                    message: percent_decode(fields[5])?,
                };
                if reward.id.is_empty() || reward.id.len() > 192 {
                    return Err(invalid_data("stored reward id is invalid"));
                }
                if reward.quantity <= 0 {
                    return Err(invalid_data("stored reward quantity is invalid"));
                }
                state
                    .pending_rewards
                    .entry(player_id)
                    .or_default()
                    .push_back(reward);
            }
            Some("rank") if fields.len() == 5 => {
                let player_id = parse(fields[1], "ranking player id")?;
                state.ranking_stats.insert(
                    player_id,
                    LiveRankingStats {
                        player_name: percent_decode(fields[2])?,
                        gold_bars_spent: parse(fields[3], "gold bars spent")?,
                        boss_kills: parse(fields[4], "boss kills")?,
                        ..LiveRankingStats::default()
                    },
                );
            }
            Some("rank") if matches!(fields.len(),10|13) => {
                let player_id = parse(fields[1], "ranking player id")?;
                state.ranking_stats.insert(
                    player_id,
                    LiveRankingStats {
                        player_name: percent_decode(fields[2])?,
                        mission_id: parse(fields[3], "mission id")?,
                        mission_index: parse(fields[4], "mission index")?,
                        mission_count: parse(fields[5], "mission count")?,
                        master_power: parse(fields[6], "master power")?,
                        disciple_power: parse(fields[7], "disciple power")?,
                        gold_bars_spent: parse(fields[8], "gold bars spent")?,
                        boss_kills: parse(fields[9], "boss kills")?,
                        noel: if fields.len()==13 { [parse(fields[10],"noel candy")?,parse(fields[11],"noel bags")?,parse(fields[12],"noel cards")?] } else {[0;3]},
                    },
                );
            }
            Some("clan-progression") if fields.len() == 2 => {
                if clan_progression_seen {
                    return Err(invalid_data("duplicate clan progression state"));
                }
                state.clan_progression = serde_json::from_str(fields[1])
                    .map_err(|error| invalid_data(format!("invalid clan progression: {error}")))?;
                clan_progression_seen = true;
            }
            Some("red-day") if fields.len() == 3 => {
                state.red_ribbon_last_day.insert(
                    parse(fields[1], "red ribbon clan id")?,
                    parse(fields[2], "red ribbon day")?,
                );
            }
            Some("martial-rank") if fields.len() == 5 => {
                state.martial_ranks.insert(
                    parse(fields[1], "martial arts player id")?,
                    (parse(fields[2], "martial arts rank")?, parse(fields[3], "martial arts wins")?, parse(fields[4], "martial arts losses")?),
                );
            }
            Some("treasure-visit") if fields.len() == 5 => {
                let player_id = parse(fields[1], "treasure player id")?;
                let day = parse(fields[2], "treasure visit day")?;
                let count = parse(fields[3], "treasure visit count")?;
                let last_opened_at_ms = parse(fields[4], "treasure last opened time")?;
                state
                    .treasure_visits
                    .insert(player_id, (day, count, last_opened_at_ms));
            }
            _ => {
                return Err(invalid_data(format!(
                    "invalid live ops record at line {}",
                    line_index.saturating_add(1)
                )));
            }
        }
    }
    if !version_seen {
        return Err(invalid_data("live ops version is missing"));
    }
    if state.exp_rate == 0
        || state.gold_rate_percent == 0
        || state.gold_rate_percent > 10_000
        || state.item_drop_rate_percent == 0
        || state.item_drop_rate_percent > 10_000
        || state.activation_drop_rate_percent > 10_000
        || state.god_drop_rate_percent > 10_000
    {
        return Err(invalid_data("live ops server rates are invalid"));
    }
    Ok(state)
}

fn encode_options(options: &[ItemOption]) -> String {
    options
        .iter()
        .map(|option| format!("{}:{}", option.option_id, option.param))
        .collect::<Vec<_>>()
        .join(",")
}

fn decode_options(value: &str) -> io::Result<Vec<ItemOption>> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let mut options = value
        .split(',')
        .map(|entry| {
            let (option_id, param) = entry
                .split_once(':')
                .ok_or_else(|| invalid_data("stored item option is malformed"))?;
            Ok(ItemOption {
                option_id: parse(option_id, "item option id")?,
                param: parse(param, "item option param")?,
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    cap_equipment_star_options(&mut options);
    Ok(options)
}

fn encode_optional<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

fn parse_optional<T: std::str::FromStr>(value: &str, label: &str) -> io::Result<Option<T>> {
    if value == "-" {
        Ok(None)
    } else {
        parse(value, label).map(Some)
    }
}

fn parse<T: std::str::FromStr>(value: &str, label: &str) -> io::Result<T> {
    value
        .parse()
        .map_err(|_| invalid_data(format!("invalid {label}")))
}

fn parse_bool(value: &str) -> io::Result<bool> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(invalid_data("invalid stored boolean")),
    }
}

fn percent_encode(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(char::from(byte));
        } else {
            output.push('%');
            output.push(hex_digit(byte >> 4));
            output.push(hex_digit(byte & 0x0F));
        }
    }
    output
}

fn percent_decode(value: &str) -> io::Result<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes.get(index + 1).and_then(|byte| hex_value(*byte));
            let low = bytes.get(index + 2).and_then(|byte| hex_value(*byte));
            let (Some(high), Some(low)) = (high, low) else {
                return Err(invalid_data("invalid stored percent encoding"));
            };
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| invalid_data("stored value is not UTF-8"))
}

const fn hex_digit(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        _ => (b'A' + value - 10) as char,
    }
}

const fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

fn persist_state(path: &Path, state: &LiveOpsState) -> io::Result<()> {
    let body = encode_state(state);
    if u64::try_from(body.len()).unwrap_or(u64::MAX) > MAX_LIVE_OPS_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "live ops state exceeds its maximum size",
        ));
    }
    if nro_database::storage::enabled() {
        return nro_database::storage::write(path, &body);
    }
    let temporary = sibling_path(path, "new")?;
    let backup = sibling_path(path, "backup")?;
    remove_if_exists(&temporary)?;
    remove_if_exists(&backup)?;
    write_new_file(&temporary, body.as_bytes())?;
    if path.try_exists()? {
        fs::rename(path, &backup)?;
    }
    if let Err(error) = fs::rename(&temporary, path) {
        if backup.try_exists()? {
            let _ = fs::rename(&backup, path);
        }
        return Err(error);
    }
    remove_if_exists(&backup)
}

fn recover_atomic_file(path: &Path) -> io::Result<()> {
    if nro_database::storage::enabled() {
        return Ok(());
    }
    let temporary = sibling_path(path, "new")?;
    let backup = sibling_path(path, "backup")?;
    if !path.try_exists()? && backup.try_exists()? {
        fs::rename(&backup, path)?;
    }
    remove_if_exists(&temporary)?;
    if path.try_exists()? {
        remove_if_exists(&backup)?;
    }
    Ok(())
}

fn sibling_path(path: &Path, suffix: &str) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid live ops path"))?;
    Ok(path.with_file_name(format!(".{name}.{suffix}")))
}

fn write_new_file(path: &Path, body: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(body)?;
    file.sync_all()
}

fn read_limited_file(path: &Path, limit: u64) -> io::Result<String> {
    if nro_database::storage::enabled() {
        let body = nro_database::storage::read(path)?;
        if body.len() as u64 > limit {
            return Err(invalid_data("live ops state exceeds its maximum size"));
        }
        return Ok(body);
    }
    let file = File::open(path)?;
    if file.metadata()?.len() > limit {
        return Err(invalid_data("live ops state exceeds its maximum size"));
    }
    let mut body = String::new();
    file.take(limit.saturating_add(1))
        .read_to_string(&mut body)?;
    if u64::try_from(body.len()).unwrap_or(u64::MAX) > limit {
        return Err(invalid_data("live ops state exceeds its maximum size"));
    }
    Ok(body)
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_ops_state_round_trips_all_runtime_records() {
        let mut state = LiveOpsState::defaults(2);
        state.nightly_mabu_completed_day = Some(20_747);
        state.next_drop_rule_id = 2;
        state.gold_rate_percent = 350;
        state.item_drop_rate_percent = 300;
        state.drop_rules.insert(
            1,
            LiveDropRule {
                id: 1,
                enabled: true,
                source: LiveDropSource::Mob,
                source_id: Some(7),
                map_id: Some(3),
                is_global: false,
                min_level: None,
                max_level: None,
                template_id: ItemTemplateId(457),
                quantity_min: 1,
                quantity_max: 2,
                chance_per_million: 1_500,
                public: false,
                options: vec![ItemOption {
                    option_id: 30,
                    param: 0,
                }],
                option_profile: None,
                description: String::new(),
                account_active_required: None,
                required_option: None,
                revision: 1,
            },
        );
        state.pending_rewards.insert(
            99,
            VecDeque::from([StoredAdminReward {
                id: "test-reward-1".to_owned(),
                template_id: ItemTemplateId(457),
                quantity: 3,
                options: Vec::new(),
                message: "Quà Cường Bro".to_owned(),
            }]),
        );
        state.shop_overrides.insert(
            (12, 3),
            LiveShopOfferOverride {
                shop_id: 12,
                tab_id: 4,
                item_id: ItemTemplateId(3),
                icon_item_id: ItemTemplateId(457),
                currency_type: 1,
                cost: 25_000,
                is_new: true,
                is_sell: false,
                options: vec![ItemOption {
                    option_id: 6,
                    param: 10,
                }],
                removed: false,
            },
        );
        state.ranking_stats.insert(
            99,
            LiveRankingStats {
                player_name: "Cường Bro".to_owned(),
                mission_id: 24,
                mission_index: 3,
                mission_count: 17,
                master_power: 15_000_000_000,
                disciple_power: 8_000_000_000,
                gold_bars_spent: 125,
                boss_kills: 42,
                noel:[2,3,5],
            },
        );
        state.red_ribbon_last_day.insert(7, 20_260_823);
        state.martial_ranks.insert(12, (2, 6, 3));
        state.treasure_visits.insert(99, (20_260_823, 2, 123_456));

        assert_eq!(decode_state(&encode_state(&state), 1).unwrap(), state);
    }

    #[test]
    fn central_rates_replace_saved_event_rates_without_erasing_other_live_ops() {
        let mut state = decode_state("version\t1\nrates\t20\t300\t26\t20\t200\t300\n", 2).unwrap();
        assert_eq!(state.exp_rate, 20);
        assert_eq!(state.item_drop_rate_percent, 100);
        state.apply_rates(crate::system_config::RuntimeRates {
            tnsm: 2,
            disciple_tnsm: 3,
            gold_percent: 100,
            item_drop_percent: 200,
        });
        assert_eq!(state.exp_rate, 2);
        assert_eq!(state.disciple_exp_rate, 3);
        assert_eq!(state.gold_rate_percent, 100);
        assert_eq!(state.item_drop_rate_percent, 200);
        assert_eq!(state.next_drop_rule_id, 26);
        assert_eq!(state.activation_drop_rate_percent, 200);
        assert_eq!(state.god_drop_rate_percent, 300);
        assert_eq!(decode_state(&encode_state(&state), 1).unwrap(), state);
    }

    #[test]
    fn live_ops_reads_legacy_ranking_records() {
        let state = decode_state(
            "version\t1\nrates\t1\t100\t1\nrank\t7\tCuong%20Bro\t9\t11\n",
            1,
        )
        .unwrap();

        assert_eq!(
            state.ranking_stats.get(&7),
            Some(&LiveRankingStats {
                player_name: "Cuong Bro".to_owned(),
                gold_bars_spent: 9,
                boss_kills: 11,
                ..LiveRankingStats::default()
            })
        );
    }

    #[test]
    fn live_ops_assigns_stable_ids_to_legacy_pending_rewards() {
        let body = "version\t1\nrates\t1\t100\t1\nreward\t7\t457\t2\t\tQua%20cu\n";

        let first = decode_state(body, 1).unwrap();
        let second = decode_state(body, 1).unwrap();

        let first_reward = first.pending_rewards.get(&7).unwrap().front().unwrap();
        let second_reward = second.pending_rewards.get(&7).unwrap().front().unwrap();
        assert_eq!(first_reward.id, second_reward.id);
        assert!(first_reward.id.starts_with("legacy-7-"));
        assert_eq!(decode_state(&encode_state(&first), 1).unwrap(), first);
    }

    #[test]
    fn broadcast_items_are_durable_and_idempotent_before_player_mutation() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "nro-live-ops-admin-reward-{}-{nonce}",
            std::process::id()
        ));
        let runtime = base.join("runtime");
        let reward = StoredAdminReward {
            id: "broadcast-command-1".to_owned(),
            template_id: ItemTemplateId(457),
            quantity: 2,
            options: Vec::new(),
            message: "Quà bền vững".to_owned(),
        };
        {
            let store = LiveOpsStore::load(&runtime, 1).unwrap();
            assert_eq!(
                store
                    .queue_admin_reward_for_players(&[7, 8], &reward)
                    .unwrap(),
                2
            );
            assert_eq!(
                store
                    .queue_admin_reward_for_players(&[7, 8], &reward)
                    .unwrap(),
                0
            );
        }

        let restarted = LiveOpsStore::load(&runtime, 1).unwrap();
        let state = restarted.read();
        assert_eq!(state.pending_reward_count(), 2);
        assert_eq!(
            state.pending_rewards[&7].front().unwrap().id,
            "broadcast-command-1-7"
        );
        drop(state);
        drop(restarted);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn deferred_ranking_snapshots_coalesce_and_flush_cleanly() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "nro-live-ops-deferred-rank-{}-{nonce}",
            std::process::id()
        ));
        let runtime = base.join("runtime");
        let store = LiveOpsStore::load(&runtime, 1).unwrap();
        store.record_ranking_snapshot_deferred(42, |stats| {
            stats.player_name = "Hero".to_owned();
            stats.master_power = 9_999_999;
        });
        // No synchronous disk I/O occurred on login snapshot!
        assert!(!runtime.join("live-ops.v1").exists());
        assert_eq!(store.read().ranking_stats[&42].master_power, 9_999_999);

        // Flush writes cleanly and survives reload.
        store.flush_deferred().unwrap();
        assert!(runtime.join("live-ops.v1").exists());
        drop(store);

        let reloaded = LiveOpsStore::load(&runtime, 1).unwrap();
        assert_eq!(reloaded.read().ranking_stats[&42].player_name, "Hero");
        assert_eq!(reloaded.read().ranking_stats[&42].master_power, 9_999_999);
        drop(reloaded);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn update_ranking_counter_persists_without_clobbering_other_players() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "nro-live-ops-counter-{}-{nonce}",
            std::process::id()
        ));
        let runtime = base.join("runtime");
        let store = LiveOpsStore::load(&runtime, 1).unwrap();
        store
            .update_ranking_counter(10, |stats| {
                stats.player_name = "Alpha".to_owned();
                stats.boss_kills = 3;
            })
            .unwrap();
        store
            .update_ranking_counter(20, |stats| {
                stats.player_name = "Beta".to_owned();
                stats.gold_bars_spent = 50;
            })
            .unwrap();
        drop(store);

        let reloaded = LiveOpsStore::load(&runtime, 1).unwrap();
        let state = reloaded.read();
        assert_eq!(state.ranking_stats[&10].boss_kills, 3);
        assert_eq!(state.ranking_stats[&20].gold_bars_spent, 50);
        drop(state);
        drop(reloaded);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn rwlock_allows_multiple_concurrent_readers() {
        let store = std::sync::Arc::new(LiveOpsStore::ephemeral(2));
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let store = std::sync::Arc::clone(&store);
                let barrier = std::sync::Arc::clone(&barrier);
                std::thread::spawn(move || {
                    let guard = store.read();
                    barrier.wait();
                    assert_eq!(guard.exp_rate, 2);
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
    }

    #[test]
    #[ignore = "requires an isolated MongoDB replica set"]
    fn live_ops_mongo_granular_migration_and_single_doc_updates() {
        let uri = std::env::var("NRO_TEST_MONGODB_URI").expect("test MongoDB URI");
        let db_name = format!("nro_test_liveops_{}", std::process::id());
        nro_database::storage::configure(&nro_database::MongoConfig {
            uri: uri.clone(),
            database: db_name.clone(),
            ..nro_database::MongoConfig::default()
        })
        .unwrap();
        let database = nro_database::storage::database().unwrap();
        database.ensure_collection("drop_rules").unwrap();
        let base = std::env::temp_dir().join(format!("nro-liveops-mongo-{}", std::process::id()));
        let runtime = base.join("runtime");
        let legacy_path = runtime.join("live-ops.v1");

        // Seed legacy monolithic `_nro_state` record.
        let mut legacy = LiveOpsState::defaults(3);
        legacy.ranking_stats.insert(
            101,
            LiveRankingStats {
                player_name: "LegacyHero".to_owned(),
                boss_kills: 7,
                ..LiveRankingStats::default()
            },
        );
        legacy.pending_rewards.insert(
            101,
            VecDeque::from([StoredAdminReward {
                id: "legacy-reward-1".to_owned(),
                template_id: ItemTemplateId(457),
                quantity: 5,
                options: Vec::new(),
                message: "Quà cũ".to_owned(),
            }]),
        );
        nro_database::storage::write(&legacy_path, &encode_state(&legacy)).unwrap();

        // First load auto-migrates legacy blob into `_nro_live_ops` granular documents.
        let store = LiveOpsStore::load(&runtime, 1).unwrap();
        assert_eq!(store.read().exp_rate, 3);
        assert_eq!(store.read().ranking_stats[&101].boss_kills, 7);
        assert_eq!(store.read().pending_reward_count(), 1);
        assert!(
            database
                .collection(LIVE_OPS_COLLECTION)
                .find_one(nro_database::bson::doc! { "_id": CORE_DOC_ID })
                .run()
                .unwrap()
                .is_some()
        );
        assert!(
            database
                .collection(LIVE_OPS_COLLECTION)
                .find_one(nro_database::bson::doc! { "_id": "rank:101" })
                .run()
                .unwrap()
                .is_some()
        );

        // Single-doc counter update + deferred ranking flush.
        store
            .update_ranking_counter(202, |stats| {
                stats.player_name = "BossSlayer".to_owned();
                stats.boss_kills = 12;
            })
            .unwrap();
        store.record_ranking_snapshot_deferred(303, |stats| {
            stats.player_name = "LoginHero".to_owned();
            stats.master_power = 55_000_000;
        });
        assert!(
            database
                .collection(LIVE_OPS_COLLECTION)
                .find_one(nro_database::bson::doc! { "_id": "rank:303" })
                .run()
                .unwrap()
                .is_none(),
            "deferred login ranking must not hit MongoDB before flush"
        );
        store.flush_deferred().unwrap();
        assert!(
            database
                .collection(LIVE_OPS_COLLECTION)
                .find_one(nro_database::bson::doc! { "_id": "rank:303" })
                .run()
                .unwrap()
                .is_some()
        );

        // Reload from granular MongoDB docs and verify exact state!
        drop(store);
        let reloaded = LiveOpsStore::load(&runtime, 1).unwrap();
        let state = reloaded.read();
        assert_eq!(state.exp_rate, 3);
        assert_eq!(state.ranking_stats[&101].boss_kills, 7);
        assert_eq!(state.ranking_stats[&202].boss_kills, 12);
        assert_eq!(state.ranking_stats[&303].master_power, 55_000_000);
        assert_eq!(state.pending_reward_count(), 1);
        drop(state);
        drop(reloaded);

        database.database().drop().run().unwrap();
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn map_gold_overrides_and_activation_drop_rate_roundtrip() {
        let mut state = LiveOpsState::defaults(1);
        state.activation_drop_rate_percent = 500;
        state.god_drop_rate_percent = 250;
        state.map_gold_overrides.insert(
            1,
            LiveMapGoldOverride {
                map_id: 1,
                gold_min: 50_000,
                gold_max: 200_000,
                drop_chance_percent: 60,
            },
        );
        state.map_gold_overrides.insert(
            105,
            LiveMapGoldOverride {
                map_id: 105,
                gold_min: 1_000_000,
                gold_max: 3_000_000,
                drop_chance_percent: 100,
            },
        );

        let encoded = encode_core_state(&state);
        let decoded = decode_state(&encoded, 1).expect("core state with map-gold must decode");
        assert_eq!(decoded.activation_drop_rate_percent, 500);
        assert_eq!(decoded.god_drop_rate_percent, 250);
        assert_eq!(decoded.map_gold_overrides, state.map_gold_overrides);
    }
}
