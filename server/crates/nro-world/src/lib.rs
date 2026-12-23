//! Single-owner world state, zone routing, and bounded tick scheduling.

use nro_data::GameCatalog;
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, CombatError, CombatStats, DamageResult, Gender, ItemOption,
    ItemTemplateId, MapId, MobTemplateId, PetStatus, PlayerId, Position, SkillTemplateId,
    TechniqueBonuses, TechniqueCore, ZoneId, apply_java_damage_variance, calculate_java_damage,
    calculate_java_teleport_base_damage,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const PLAYER_ATTACKS_PER_STAMINA: u16 = 500;
pub(crate) const PET_GO_HOME_DELAY_MS: u64 = 2_000;
pub(crate) const PET_HOME_PATROL_INTERVAL_MS: u64 = 5_000;
pub const PET_FOLLOW_DISTANCE: i32 = 60;
pub const PET_PROTECT_DISTANCE: i32 = 130;
pub(crate) const BOSS_MIDDLE_CHAT_INTERVAL_MS: u64 = 5_000;
pub const DEFAULT_BOSS_LIFETIME_MS: u64 = 15 * 60 * 1_000;
pub const BROLY_SUPER_THRESHOLD_HP: i64 = 1_000_000;
pub(crate) const SUPER_BROLY_MAX_SPAWN_HP: i64 = 16_000_000;
pub(crate) const BROLY_ATTACK_INTERVAL_MS: u64 = 500;
pub(crate) const BROLY_RECHARGE_INTERVAL_MS: u64 = 10_000;
pub(crate) const SATELLITE_EFFECT_DURATION_MS: u64 = 3_000;
pub(crate) const SATELLITE_RADIUS: i64 = 200;
pub(crate) const MAX_SATELLITES_PER_ZONE: usize = 3;
pub(crate) const MOB_TEMPORARY_TARGET_RANGE: i32 = 300;
pub(crate) const MOB_FALLBACK_TARGET_RANGE: i32 = 100;
pub(crate) const MOB_TEMPORARY_ATTACK_COOLDOWN_MS: u64 = 1_000;
pub(crate) const MOB_FALLBACK_ATTACK_COOLDOWN_MS: u64 = 2_000;
pub(crate) const PLAYER_MAX_ATTACK_RANGE: i32 = 600;

pub mod commands;
pub use commands::{PlayerCombatStateUpdate, SpecialSkillAim};
pub mod error;
mod java_random;
mod map_item_claim;
#[cfg(test)]
mod map_item_claim_tests;
use java_random::JavaRandom;
pub use map_item_claim::MapItemClaim;
mod boss_target;
pub use boss_target::ActorIdentity;
mod charging_point_recovery;
mod owner_point_recovery;
mod owner_point_update;
mod pet_departure;
mod pet_equipment;
mod pet_ki_chat;
pub use pet_equipment::PetEquipmentEffects;
#[cfg(test)]
mod pet_behavior_tests;
#[cfg(test)]
mod pet_offline_join_tests;
mod pet_owner_update;
mod pet_revival;
#[cfg(test)]
#[path = "pet_revival_tests_v2.rs"]
mod pet_revival_tests;
#[cfg(test)]
mod pet_snapshot_sync_tests;
mod point_recovery;
mod revive_protection;
pub use pet_departure::PetDepartureAuthorization;
mod player_publication;
pub use player_publication::{
    PlayerActorContext, PlayerPresenceContext, PlayerPublicationAuthorization,
    PlayerPublicationWitness,
};
mod combat_observation;
pub use combat_observation::{PlayerCombatConsumer, PlayerCombatObservation};
mod player_combat_action;
pub use player_combat_action::{
    PlayerCombatAction, PlayerCombatAuthorization, PlayerSkillUseCommit,
};
mod boss_attack;
pub mod model;
#[cfg(test)]
mod player_skill_use_commit_tests;
#[cfg(test)]
mod player_skill_use_publication_tests;
mod task;
pub mod worker;
pub use task::WorldTask;
mod latency;
pub use latency::DurationHistogram;

pub use commands::{EntityCoalesceKey, WorldCommand, WorldEvent, WorldResponse, WorldUpdate};
pub use error::WorldError;
pub use model::MobState;
pub use model::{
    AndroidRole, BossState, CombatTargeting, GinyuRole, MapItem, PK_ALL, PK_NON, PK_PVP, PK_PVP_2,
    PetActorContext, PetPresenceContext, PetSkillSelection, PlayerCombatEffects, WorldBoss,
    WorldBossAppearType, WorldBossDefinition, WorldBossPhase, WorldBossSkill, WorldCompanion,
    WorldEggMinion, WorldMobConfiguration, WorldPet, WorldPetSync, WorldPlayer, WorldSkillTarget,
    ZoneKey, android_role, boss_android_role, boss_ginyu_role, ginyu_role,
    is_legacy_boss_instance_id,
};
pub(crate) use model::{
    MafubaCasterStats, MafubaSeal, MapItemOwnership, PendingMafuba, mafuba_outfit,
};
pub use worker::{TickMetrics, WorldHandle, WorldWorker, spawn_world};

pub mod zone;
use zone::HumanoidKey;
pub use zone::Zone;

/// Zone storage with an O(active) index so `World::tick` only visits zones that have
/// players, pets, bosses, map items, or respawning mobs instead of scanning thousands of empty zones.
#[derive(Clone, Debug, Default)]
struct ZoneTable {
    zones: HashMap<ZoneKey, Zone>,
    active: HashSet<ZoneKey>,
}

impl ZoneTable {
    fn new() -> Self {
        Self::default()
    }

    fn insert(&mut self, key: ZoneKey, zone: Zone) -> Option<Zone> {
        if zone.needs_update() {
            self.active.insert(key);
        }
        self.zones.insert(key, zone)
    }

    fn get(&self, key: &ZoneKey) -> Option<&Zone> {
        self.zones.get(key)
    }

    fn get_mut(&mut self, key: &ZoneKey) -> Option<&mut Zone> {
        if let Some(zone) = self.zones.get_mut(key) {
            self.active.insert(*key);
            Some(zone)
        } else {
            None
        }
    }

    fn contains_key(&self, key: &ZoneKey) -> bool {
        self.zones.contains_key(key)
    }

    fn len(&self) -> usize {
        self.zones.len()
    }

    fn keys(&self) -> std::collections::hash_map::Keys<'_, ZoneKey, Zone> {
        self.zones.keys()
    }

    fn values(&self) -> std::collections::hash_map::Values<'_, ZoneKey, Zone> {
        self.zones.values()
    }

    fn values_mut(&mut self) -> std::collections::hash_map::ValuesMut<'_, ZoneKey, Zone> {
        self.active.extend(self.zones.keys().copied());
        self.zones.values_mut()
    }

    fn iter(&self) -> std::collections::hash_map::Iter<'_, ZoneKey, Zone> {
        self.zones.iter()
    }

    fn iter_mut(&mut self) -> std::collections::hash_map::IterMut<'_, ZoneKey, Zone> {
        self.active.extend(self.zones.keys().copied());
        self.zones.iter_mut()
    }

    fn active_keys(&self, out: &mut Vec<ZoneKey>) {
        out.clear();
        out.extend(self.active.iter().copied());
    }

    fn get_mut_raw(&mut self, key: &ZoneKey) -> Option<&mut Zone> {
        self.zones.get_mut(key)
    }

    fn deactivate(&mut self, key: &ZoneKey) {
        self.active.remove(key);
    }
}

impl std::ops::Index<&ZoneKey> for ZoneTable {
    type Output = Zone;

    fn index(&self, key: &ZoneKey) -> &Self::Output {
        &self.zones[key]
    }
}

impl std::ops::IndexMut<&ZoneKey> for ZoneTable {
    fn index_mut(&mut self, key: &ZoneKey) -> &mut Self::Output {
        self.active.insert(*key);
        self.zones.get_mut(key).expect("no entry found for key")
    }
}

#[derive(Clone, Debug)]
pub struct World {
    zones: ZoneTable,
    active_tick_scratch: Vec<ZoneKey>,
    player_locations: HashMap<PlayerId, ZoneKey>,
    detached_pets: HashMap<PlayerId, WorldPet>,
    item_templates: HashMap<ItemTemplateId, nro_data::ItemTemplate>,
    boss_definitions: HashMap<i32, WorldBossDefinition>,
    boss_locations: HashMap<i32, ZoneKey>,
    map_item_claims: Vec<map_item_claim::PendingMapItemClaim>,
    now_ms: u64,
    pet_event_sequence: u64,
    player_event_sequence: u64,
    pet_presence: HashMap<PlayerId, (ActorIdentity, u64, PetPresenceContext)>,
    combat_enabled: bool,
    random: JavaRandom,
    random_seed_explicit: bool,
    realtime_clock: Option<RealtimeClock>,
    skill_effect_clock: SkillEffectClock,
}

#[derive(Clone, Debug)]
struct RealtimeClock {
    origin: Instant,
    epoch_ms: u64,
}

#[derive(Clone, Debug, Default)]
struct SkillEffectClock {
    replay_samples: VecDeque<u64>,
}

impl SkillEffectClock {
    fn read_ms(&mut self, simulation_time_ms: u64, realtime: Option<&RealtimeClock>) -> u64 {
        self.replay_samples.pop_front().unwrap_or_else(|| {
            realtime.map_or(simulation_time_ms, |clock| {
                let elapsed_ms =
                    u64::try_from(clock.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
                clock.epoch_ms.saturating_add(elapsed_ms)
            })
        })
    }
}

#[derive(Clone, Copy)]
enum ControlTarget {
    Player(PlayerId),
    Pet(PlayerId),
    Boss(i32),
    Mob(i16),
}

impl Default for World {
    fn default() -> Self {
        Self {
            zones: ZoneTable::new(),
            active_tick_scratch: Vec::with_capacity(64),
            player_locations: HashMap::new(),
            detached_pets: HashMap::new(),
            item_templates: HashMap::new(),
            boss_definitions: HashMap::new(),
            boss_locations: HashMap::new(),
            map_item_claims: Vec::new(),
            now_ms: 0,
            pet_event_sequence: 0,
            player_event_sequence: 0,
            pet_presence: HashMap::new(),
            combat_enabled: true,
            random: JavaRandom::new(0),
            random_seed_explicit: false,
            realtime_clock: None,
            skill_effect_clock: SkillEffectClock::default(),
        }
    }
}

impl World {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_random_seed(seed: i64) -> Self {
        Self {
            random: JavaRandom::new(seed),
            random_seed_explicit: true,
            ..Self::default()
        }
    }

    /// Workers use a monotonic wall clock so sub-second skills are not tied to
    /// the world update tick. Direct `World` users keep the deterministic clock
    /// used by simulation tests.
    fn enable_realtime_clock(&mut self) {
        let epoch_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            });
        self.now_ms = epoch_ms;
        if !self.random_seed_explicit {
            self.random = JavaRandom::new(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(epoch_ms as i64, |duration| duration.as_nanos() as i64),
            );
        }
        // Catalog-provided map items use zero as a timeless creation marker.
        // Rebase that marker so switching the worker to epoch time does not
        // make every static item look decades old on the first tick.
        for zone in self.zones.values_mut() {
            for item in &mut zone.items {
                if item.created_at_ms == 0 {
                    item.created_at_ms = epoch_ms;
                }
            }
            // Bosses are bootstrapped before the worker clock starts. Keep
            // them from expiring, attacking, or chatting immediately when zero
            // changes from simulation time to the Unix epoch.
            for boss in zone.bosses.values_mut() {
                if boss.spawned_at_ms == 0 {
                    boss.spawned_at_ms = epoch_ms;
                }
                if boss.last_attack_at_ms == 0 {
                    boss.last_attack_at_ms = epoch_ms;
                }
                if boss.last_chat_at_ms == 0 {
                    boss.last_chat_at_ms = epoch_ms;
                }
            }
        }
        self.realtime_clock = Some(RealtimeClock {
            origin: Instant::now(),
            epoch_ms,
        });
    }

    fn refresh_realtime_clock(&mut self) {
        let Some(clock) = &self.realtime_clock else {
            return;
        };
        let elapsed_ms = u64::try_from(clock.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.now_ms = clock.epoch_ms.saturating_add(elapsed_ms);
    }

    pub fn from_catalog(catalog: &GameCatalog) -> Result<Self, WorldError> {
        let mut world = Self::new();
        world.item_templates.clone_from(&catalog.items);
        let mut maps: Vec<_> = catalog.maps.values().collect();
        maps.sort_unstable_by_key(|map| map.id);
        for map in maps {
            let mobs: Result<Vec<_>, WorldError> =
                map.mob_spawns
                    .iter()
                    .enumerate()
                    .map(|(index, spawn)| {
                        let template = catalog.mobs.get(&spawn.template_id).ok_or(
                            WorldError::InvalidCatalog("map references a missing mob template"),
                        )?;
                        let mob_index = i16::try_from(index)
                            .map_err(|_| WorldError::InvalidCatalog("too many mobs in map"))?;
                        Ok(MobState {
                            index: mob_index,
                            template_id: spawn.template_id,
                            mob_type: template.mob_type,
                            hp: spawn.max_hp,
                            max_hp: spawn.max_hp,
                            alive: true,
                            level: spawn.level,
                            elite_level: 0,
                            damage_percent: template.damage_percent,
                            potential_percent: template.potential_percent,
                            max_potential: java_mob_max_potential(
                                spawn.max_hp,
                                template.potential_percent,
                                0,
                                map.id,
                                mob_index,
                            ),
                            position: spawn.position,
                            respawn_at_ms: None,
                        })
                    })
                    .collect();
            let mobs = mobs?;
            let static_items = java_static_map_items(map.id, &world.item_templates);
            for zone in 0..map.zones {
                let mut zone_obj = Zone::with_content(
                    map.id,
                    ZoneId(zone),
                    usize::try_from(map.max_players_per_zone)
                        .map_err(|_| WorldError::InvalidCatalog("negative map capacity"))?,
                    mobs.clone(),
                );
                zone_obj.map_type = map.map_type;
                if !static_items.is_empty() {
                    zone_obj.items.clone_from(&static_items);
                    zone_obj.next_item_id = i32::try_from(static_items.len()).unwrap_or(1);
                }
                world.add_zone(zone_obj)?;
            }
        }
        Ok(world)
    }

    pub fn add_zone(&mut self, zone: Zone) -> Result<(), WorldError> {
        if self.zones.insert(zone.key, zone).is_some() {
            return Err(WorldError::DuplicateZone);
        }
        Ok(())
    }

    pub fn register_item_template(&mut self, template: nro_data::ItemTemplate) {
        self.item_templates.insert(template.id, template);
    }

    pub fn set_combat_enabled(&mut self, enabled: bool) {
        self.combat_enabled = enabled;
    }

    pub fn set_mob_fixed_damage(
        &mut self,
        zone_key: ZoneKey,
        mob_index: i16,
        fixed_damage: i64,
    ) -> Result<(), WorldError> {
        if fixed_damage < 0 {
            return Err(WorldError::InvalidMobOverride);
        }
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        if !zone.mobs.iter().any(|mob| mob.index == mob_index) {
            return Err(WorldError::MobNotFound(mob_index));
        }
        zone.mob_ai
            .entry(mob_index)
            .or_default()
            .fixed_attack_damage = fixed_damage;
        Ok(())
    }

    #[must_use]
    pub fn zone_count(&self) -> usize {
        self.zones.len()
    }

    #[must_use]
    pub fn player_count(&self) -> usize {
        self.player_locations.len()
    }

    #[must_use]
    pub fn mob_count(&self) -> usize {
        self.zones.values().map(Zone::mob_count).sum()
    }

    #[must_use]
    pub fn boss_count(&self) -> usize {
        self.zones.values().map(Zone::boss_count).sum()
    }

    #[must_use]
    pub fn registered_boss_count(&self) -> usize {
        self.boss_definitions.len()
    }

    #[must_use]
    pub fn is_boss_registered(&self, boss_id: i32) -> bool {
        self.boss_definitions.contains_key(&boss_id)
    }

    #[must_use]
    pub fn is_boss_spawned(&self, boss_id: i32) -> bool {
        self.boss_locations.contains_key(&boss_id)
    }

    #[must_use]
    pub fn boss_location_of(&self, boss_id: i32) -> Option<ZoneKey> {
        self.boss_locations.get(&boss_id).copied()
    }

    #[must_use]
    pub fn pet_count(&self) -> usize {
        self.zones.values().map(Zone::pet_count).sum()
    }

    #[must_use]
    pub fn companion_count(&self) -> usize {
        self.zones.values().map(Zone::companion_count).sum()
    }

    #[must_use]
    pub fn location_of(&self, player_id: PlayerId) -> Option<ZoneKey> {
        self.player_locations.get(&player_id).copied()
    }

    fn pet_zone_of(&self, master_id: PlayerId) -> Option<ZoneKey> {
        if let Some(&key) = self.player_locations.get(&master_id)
            && self
                .zones
                .get(&key)
                .is_some_and(|zone| zone.pets.contains_key(&master_id))
        {
            return Some(key);
        }
        self.zones
            .iter()
            .find_map(|(key, zone)| zone.pets.contains_key(&master_id).then_some(*key))
    }

    fn companion_zone_of(&self, master_id: PlayerId) -> Option<ZoneKey> {
        if let Some(&key) = self.player_locations.get(&master_id)
            && self
                .zones
                .get(&key)
                .is_some_and(|zone| zone.companions.contains_key(&master_id))
        {
            return Some(key);
        }
        self.zones
            .iter()
            .find_map(|(key, zone)| zone.companions.contains_key(&master_id).then_some(*key))
    }

    fn has_pet(&self, master_id: PlayerId) -> bool {
        self.detached_pets.contains_key(&master_id) || self.pet_zone_of(master_id).is_some()
    }

    #[allow(clippy::too_many_lines)]
    pub fn execute(&mut self, command: WorldCommand) -> Result<WorldResponse, WorldError> {
        let attacker_id = match &command {
            WorldCommand::AttackMob { player_id, .. }
            | WorldCommand::AttackMobWithState { player_id, .. }
            | WorldCommand::ExecuteSkillNotFocus { player_id, .. } => Some(*player_id),
            WorldCommand::AttackPlayer { attacker_id, .. }
            | WorldCommand::AttackPlayerWithState { attacker_id, .. } => Some(*attacker_id),
            WorldCommand::PlayerCombatAction { action } => action.attacker_id(),
            _ => None,
        };
        let mut response = self.execute_command(command)?;
        if let Some(attacker_id) = attacker_id
            && !response.updates.iter().any(|update| {
                matches!(
                    update.event,
                    WorldEvent::EffectApplied { caster_id, effect_id: 32, .. }
                        | WorldEvent::MobEffectApplied { caster_id, effect_id: 32, .. }
                        if caster_id == attacker_id
                )
            })
            && let Some(zone_key) = self.location_of(attacker_id)
            && let Some(zone) = self.zones.get_mut(&zone_key)
        {
            response.updates.extend(zone.release_holds_by(attacker_id));
        }
        if response.updates.iter().any(|update| {
            matches!(
                update.event,
                WorldEvent::PlayerDamaged { .. }
                    | WorldEvent::BossPlayerDamaged { .. }
                    | WorldEvent::BossPetDamaged { .. }
                    | WorldEvent::BossDamaged { .. }
                    | WorldEvent::PetBossDamaged { .. }
                    | WorldEvent::PetPlayerDamaged { .. }
                    | WorldEvent::PetDamaged { .. }
                    | WorldEvent::PlayerPetDamaged { .. }
                    | WorldEvent::EggMinionAttackedPlayer { .. }
                    | WorldEvent::EggMinionKilledBoss { .. }
                    | WorldEvent::PlayerVitalsChanged { .. }
                    | WorldEvent::PlayerSkillPointsChanged { hp: Some(0), .. }
            )
        }) && let Some(zone_key) = response.location
            && let Some(zone) = self.zones.get_mut(&zone_key)
        {
            response
                .updates
                .extend(zone.update_skill_effects(self.now_ms));
        }
        self.advance_immediate_boss_forms(&mut response.updates);
        isolate_private_home_updates(&mut response.updates);
        self.stamp_player_updates(&mut response.updates);
        self.stamp_pet_updates(&mut response.updates);
        self.stamp_combat_observations(&mut response.updates);
        Ok(response)
    }

    fn advance_immediate_boss_forms(&mut self, updates: &mut Vec<WorldUpdate>) {
        // A zero-delay transformation reuses the boss ID. Publish it in the
        // same response as BossLeft so the tick cannot send the join first.
        let departed = updates
            .iter()
            .filter_map(|update| match update.event {
                WorldEvent::BossLeft { boss_id, zone } => Some((boss_id, zone)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let mut visited = HashSet::new();
        for (boss_id, key) in departed {
            let Some(zone) = self.zones.get_mut(&key) else {
                continue;
            };
            let Some(boss) = zone.bosses.get(&boss_id) else {
                continue;
            };
            if boss.alive
                || boss.phase().appear_type == WorldBossAppearType::AppearWithAnother
                || boss.respawn_at_ms != Some(self.now_ms)
                || !boss
                    .definition
                    .phases
                    .get(boss.phase_index + 1)
                    .is_some_and(|next| {
                        next.map_id == key.map_id
                            && next.appear_type == WorldBossAppearType::AnotherLevel
                    })
            {
                continue;
            }
            let recipients = zone.recipients();
            let boss = zone.bosses.get_mut(&boss_id).expect("boss is in the zone");
            append_boss_respawn_updates(boss, key, &recipients, self.now_ms, updates);
            self.spawn_boss_companions(boss_id, key, &mut visited, updates);
        }
    }

    fn stamp_combat_observations(&self, updates: &mut Vec<WorldUpdate>) {
        let observations = updates
            .iter()
            .enumerate()
            .filter_map(|(event_index, update)| {
                let (player_id, zone_key) = combat_observation::combat_event_source(&update.event)?;
                if self.location_of(player_id) != Some(zone_key) {
                    return None;
                }
                let player = self.zones.get(&zone_key)?.players.get(&player_id)?;
                let mut actor = player.actor_context(zone_key);
                if !actor.seal_current(player_id) {
                    return None;
                }
                let boss_canonical_id = combat_observation::combat_event_boss(&update.event)
                    .and_then(|boss_id| self.boss_definitions.get(&boss_id)?.canonical_id);
                Some(WorldUpdate {
                    recipients: Vec::new(),
                    event: WorldEvent::PlayerCombatObserved {
                        observation: PlayerCombatObservation::issue(
                            actor,
                            update.event.clone(),
                            event_index,
                            boss_canonical_id,
                            player.combat_observation_scope.clone(),
                        ),
                    },
                })
            })
            .collect::<Vec<_>>();
        updates.extend(observations);
    }

    fn stamp_player_updates(&mut self, updates: &mut [WorldUpdate]) {
        for update in updates.iter_mut() {
            let (actor, presence) = match &mut update.event {
                WorldEvent::PlayerJoined { zone, actor, .. } => (actor, Some(*zone)),
                WorldEvent::PlayerLeft { zone, actor, .. } => {
                    if self
                        .zones
                        .get(zone)
                        .is_some_and(|source| source.map_type == 1)
                    {
                        update.recipients.clear();
                    }
                    (actor, None)
                }
                _ => continue,
            };
            self.player_event_sequence = self
                .player_event_sequence
                .checked_add(1)
                .expect("player event sequence exhausted");
            actor.issue(self.player_event_sequence, presence);
        }
        for update in updates {
            let (player_id, actor) = match &mut update.event {
                WorldEvent::PlayerJoined {
                    player_id, actor, ..
                }
                | WorldEvent::PlayerLeft {
                    player_id, actor, ..
                } => (*player_id, actor),
                _ => continue,
            };
            let recipients = update
                .recipients
                .iter()
                .filter_map(|recipient| {
                    let zone = self.zones.get(&self.location_of(*recipient)?)?;
                    Some((
                        *recipient,
                        zone.players.get(recipient)?.actor_context(zone.key),
                    ))
                })
                .collect();
            actor.seal(player_id, recipients);
        }
    }

    fn stamp_pet_updates(&mut self, updates: &mut [WorldUpdate]) {
        for update in updates {
            let (master_id, actor, change, visible_fallback, departing_pet_id) =
                match &mut update.event {
                    WorldEvent::PetJoined {
                        master_id,
                        zone,
                        actor,
                        ..
                    } => (*master_id, actor, Some(Some(*zone)), false, None),
                    WorldEvent::PetLeft {
                        master_id,
                        pet_id,
                        zone,
                        actor,
                    } => {
                        if self
                            .zones
                            .get(zone)
                            .is_some_and(|source| source.map_type == 1)
                        {
                            update.recipients.clear();
                        }
                        (*master_id, actor, Some(None), false, Some(*pet_id))
                    }
                    WorldEvent::PetStatusChanged {
                        master_id, actor, ..
                    }
                    | WorldEvent::PetStateObserved {
                        master_id, actor, ..
                    } => (*master_id, actor, None, false, None),
                    WorldEvent::PetPointsRecovered {
                        master_id, actor, ..
                    } => (*master_id, actor, None, true, None),
                    WorldEvent::PetRevived {
                        master_id, actor, ..
                    }
                    | WorldEvent::PetRevivalChat {
                        master_id, actor, ..
                    } => (*master_id, actor, None, false, None),
                    WorldEvent::BossPetDamaged {
                        master_id, actor, ..
                    } => (*master_id, actor, None, true, None),
                    _ => continue,
                };
            self.pet_event_sequence = self
                .pet_event_sequence
                .checked_add(1)
                .expect("pet event sequence exhausted");
            actor.sequence = self.pet_event_sequence;
            let presence = if let Some(zone) = change {
                PetPresenceContext {
                    sequence: actor.sequence,
                    zone,
                }
            } else {
                self.pet_presence
                    .get(&master_id)
                    .filter(|(identity, session_id, _)| {
                        *identity == actor.identity && *session_id == actor.session_id
                    })
                    .map_or_else(
                        || {
                            if visible_fallback {
                                PetPresenceContext {
                                    sequence: actor.sequence,
                                    zone: Some(actor.zone),
                                }
                            } else {
                                PetPresenceContext::default()
                            }
                        },
                        |(_, _, presence)| *presence,
                    )
            };
            actor.presence = presence;
            actor.departure = departing_pet_id
                .map(|pet_id| PetDepartureAuthorization::new(master_id, pet_id, actor));
            self.pet_presence.insert(
                master_id,
                (actor.identity.clone(), actor.session_id, presence),
            );
        }
        let locations = &self.player_locations;
        self.pet_presence
            .retain(|master_id, _| locations.contains_key(master_id));
    }

    fn execute_command(&mut self, command: WorldCommand) -> Result<WorldResponse, WorldError> {
        if !self.combat_enabled {
            match &command {
                WorldCommand::AttackMob { .. }
                | WorldCommand::AttackMobWithState { .. }
                | WorldCommand::AttackPlayer { .. }
                | WorldCommand::AttackPlayerWithState { .. }
                | WorldCommand::MobAttackPlayer { .. }
                | WorldCommand::MobAttackPet { .. }
                | WorldCommand::ValidateSkillChannel { .. }
                | WorldCommand::BeginChargingSkill { .. }
                | WorldCommand::RecoverChargingPoints { .. }
                | WorldCommand::ExecuteSkillNotFocus { .. } => {
                    return Err(WorldError::CombatDisabled);
                }
                _ => {}
            }
        }
        match command {
            WorldCommand::RegisterBoss { definition } => self.register_boss(definition),
            WorldCommand::MaintenanceTask(task) => task.execute(self),
            WorldCommand::SpawnBoss {
                boss_id,
                map_id,
                preferred_zone,
                position,
            } => self.spawn_boss(boss_id, map_id, preferred_zone, position),
            WorldCommand::DespawnBoss { boss_id } => self.despawn_boss(boss_id),
            WorldCommand::RespawnBoss { boss_id } => self.respawn_boss(boss_id),
            WorldCommand::ConfigureBoss {
                boss_id,
                max_hp,
                attack,
                respawn_delay_ms,
            } => self.configure_boss(boss_id, max_hp, attack, respawn_delay_ms),
            WorldCommand::RemoveBoss { boss_id } => self.remove_boss(boss_id),
            WorldCommand::NoelMobs{spawns,active}=>{
                for (key,zone) in self.zones.iter_mut(){
                    if key.zone_id.0<2 {continue;}
                    let Some(&(_,index,position,hp,level))=spawns.iter().find(|entry|entry.0==key.map_id) else{continue;};
                    if active && zone.mobs.len()==index as usize{
                        zone.mobs.push(MobState{index,template_id:nro_domain::MobTemplateId(110),mob_type:1,hp,max_hp:hp,alive:true,level,elite_level:0,damage_percent:5,potential_percent:0,max_potential:0,position,respawn_at_ms:None});
                        zone.mob_ai.entry(index).or_default();
                    } else if !active && zone.mobs.last().is_some_and(|m|m.index==index&&m.template_id.0==110){
                        zone.mobs.pop();
                        zone.mob_ai.remove(&index);
                        zone.dead_mobs_count=zone.mobs.iter().filter(|mob|!mob.alive&&mob.respawn_at_ms.is_some()).count();
                    }
                }
                Ok(WorldResponse::default())
            }
            WorldCommand::ConfigureMobs {
                map_id,
                template_id,
                max_hp,
                damage_percent,
                potential_percent,
            } => self.configure_mobs(
                map_id,
                template_id,
                max_hp,
                damage_percent,
                potential_percent,
            ),
            WorldCommand::ConfigureZoneMobs {
                zone,
                configurations,
            } => self.configure_zone_mobs(zone, configurations),
            WorldCommand::ListBosses { player_id } => self.list_bosses(player_id),
            WorldCommand::ListPlayerSkillEffects { player_id } => {
                self.list_player_skill_effects(player_id)
            }
            WorldCommand::ValidateSkillChannel { player_id } => {
                self.validate_skill_channel(player_id)
            }
            WorldCommand::BeginChargingSkill {
                player_id,
                session_id,
                identity,
                zone,
                now_ms,
            } => self.begin_charging_skill(player_id, session_id, identity, zone, now_ms),
            WorldCommand::InspectBosses => Ok(self.inspect_bosses()),
            WorldCommand::InspectBossRadar => Ok(self.inspect_boss_radar()),
            WorldCommand::InspectZoneMobs { zone } => {
                let alive_mobs = self
                    .zones
                    .get(&zone)
                    .map_or(0, |z| z.mobs.iter().filter(|m| m.alive).count());
                Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients: Vec::new(),
                        event: WorldEvent::ZoneMobSummary { zone, alive_mobs },
                    }],
                    location: Some(zone),
                    map_items: Vec::new(),
                })
            }
            WorldCommand::Join {
                player,
                map_id,
                preferred_zone,
            } => self.join_player(player, map_id, preferred_zone),
            WorldCommand::RegisterPet { pet } => self.register_pet(pet),
            WorldCommand::RemovePet { master_id } => self.remove_pet(master_id),
            WorldCommand::RegisterCompanion { companion } => self.register_companion(companion),
            WorldCommand::RemoveCompanion { master_id } => self.remove_companion(master_id),
            WorldCommand::SyncCompanion { companion } => self.sync_companion(companion),
            WorldCommand::DetachPetAndUpdateCombat { master_id, combat } => {
                self.detach_pet_and_update_combat(master_id, combat)
            }
            WorldCommand::FusePetAndUpdateCombat { pet, combat } => {
                self.fuse_pet_and_update_combat(pet, combat)
            }
            WorldCommand::AttachPetAndUpdateCombat { pet, combat } => {
                self.attach_pet_and_update_combat(pet, combat, None)
            }
            WorldCommand::AttachPetNearMasterAndUpdateCombat {
                pet,
                combat,
                x_offset,
            } => self.attach_pet_and_update_combat(pet, combat, Some(x_offset)),
            WorldCommand::ReplacePetAndUpdateCombat { pet, combat } => {
                self.replace_pet_and_update_combat(pet, combat)
            }
            WorldCommand::ChangePetStatus { master_id, status } => {
                self.change_pet_status(master_id, status)
            }
            WorldCommand::SetPetFusionWaiting {
                master_id,
                identity,
                session_id,
            } => self.set_pet_fusion_waiting(master_id, identity, session_id),
            WorldCommand::SetPetPointRecoveryRates {
                master_id,
                identity,
                session_id,
                rates,
            } => self.set_pet_point_recovery_rates(master_id, identity, session_id, rates),
            WorldCommand::EnableOwnerPetUpdates {
                player_id,
                session_id,
                identity,
            } => self.enable_owner_pet_updates(player_id, session_id, identity),
            WorldCommand::UpdateOwnerPet {
                player_id,
                session_id,
                identity,
                pet_identity,
            } => self.update_owner_pet(player_id, session_id, identity, pet_identity),
            WorldCommand::FeedOwnerPet {
                master_id,
                session_id,
                pet_identity,
                zone,
                recovery,
                restore_stamina,
            } => self.feed_owner_pet(
                master_id,
                session_id,
                pet_identity,
                zone,
                recovery,
                restore_stamina,
            ),
            WorldCommand::SyncPet { master_id, sync } => self.sync_pet(master_id, sync),
            WorldCommand::SyncPetProgression {
                master_id,
                session_id,
                identity,
                sync,
            } => self.sync_pet_progression(master_id, session_id, identity, sync),
            WorldCommand::UpdatePetCombatState {
                master_id,
                disciple_charm_active,
                equipment_effects,
            } => self.update_pet_combat_state(master_id, disciple_charm_active, equipment_effects),
            WorldCommand::Leave { player_id } => self.leave_player(player_id),
            WorldCommand::LeaveSession {
                player_id,
                session_id,
            } => self.leave_player_session(player_id, session_id),
            WorldCommand::PlayerAction {
                authorization,
                command,
            } => {
                let (player_id, session_id, identity) = authorization.source_owner();
                let action_player = match command.as_ref() {
                    WorldCommand::ChangeMap { player_id, .. }
                    | WorldCommand::ChangeMapInZone { player_id, .. }
                    | WorldCommand::ChangeZone { player_id, .. }
                    | WorldCommand::RevivePlayerIfDead { player_id, .. }
                    | WorldCommand::UpdatePlayerFlag { player_id, .. }
                    | WorldCommand::UpdateCombat { player_id, .. } => Some(*player_id),
                    WorldCommand::ClaimMapItem { player_id, .. } => Some(*player_id),
                    WorldCommand::SetPlayerCombatScope { player_id, .. } => Some(*player_id),
                    _ => None,
                };
                let key = self
                    .location_of(player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                let player = self
                    .zones
                    .get(&key)
                    .and_then(|zone| zone.players.get(&player_id))
                    .ok_or(WorldError::PlayerNotFound)?;
                if action_player != Some(player_id)
                    || player.session_id != session_id
                    || player.identity != identity
                    || authorization.latest_presence().zone != Some(key)
                    || !authorization.is_current()
                {
                    return Err(WorldError::PlayerNotFound);
                }
                self.execute_command(*command)
            }
            WorldCommand::PlayerCombatAction { action } => {
                let authorization = action.source_authorization();
                let (player_id, session_id, identity) = authorization.source_owner();
                let key = self
                    .location_of(player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                let player = self
                    .zones
                    .get(&key)
                    .and_then(|zone| zone.players.get(&player_id))
                    .ok_or(WorldError::PlayerNotFound)?;
                if player.session_id != session_id
                    || player.identity != identity
                    || authorization.latest_presence().zone != Some(key)
                {
                    return Err(WorldError::PlayerNotFound);
                }
                let scope_source = player.combat_observation_scope.clone();
                let previous_use = player.last_skill_use;
                action
                    .execute_if_current(&scope_source, |command| {
                        let response = self.execute_command(command)?;
                        if let Some(committed) = self
                            .zones
                            .get(&key)
                            .and_then(|zone| zone.players.get(&player_id))
                            .and_then(|player| player.last_skill_use.as_ref())
                            && previous_use.as_ref() != Some(committed)
                        {
                            action.record_skill_use(*committed);
                        }
                        Ok(response)
                    })
                    .ok_or(WorldError::PlayerNotFound)?
            }
            WorldCommand::SetPlayerCombatScope { player_id, scope } => {
                let zone = self
                    .zones
                    .get(
                        &self
                            .location_of(player_id)
                            .ok_or(WorldError::PlayerNotFound)?,
                    )
                    .ok_or(WorldError::PlayerNotFound)?;
                let player = zone
                    .players
                    .get(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                player.combat_observation_scope.bind(scope);
                Ok(WorldResponse::default())
            }
            WorldCommand::Move {
                player_id,
                position,
            } => self.move_player(player_id, position),
            WorldCommand::ChangeZone { player_id, zone_id } => {
                let current = self
                    .location_of(player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                self.relocate(player_id, current.map_id, Some(zone_id), None)
            }
            WorldCommand::ChangeMap {
                player_id,
                map_id,
                position,
                preferred_zone,
            } => self.relocate(player_id, map_id, preferred_zone, Some(position)),
            WorldCommand::ChangeMapInZone {
                player_id,
                zone,
                position,
            } => {
                let destination = self.zones.get(&zone).ok_or(WorldError::ZoneNotFound)?;
                if self.location_of(player_id) != Some(zone) && !destination.has_capacity() {
                    return Err(WorldError::ZoneFull(zone));
                }
                self.relocate_to(player_id, zone, Some(position))
            }
            WorldCommand::ReplacePetAndChangeMap {
                pet,
                map_id,
                position,
                preferred_zone,
            } => self.replace_pet_and_change_map(pet, map_id, preferred_zone, position),
            WorldCommand::SelectSkill {
                player_id,
                template_id,
            } => self.select_skill(player_id, template_id),
            WorldCommand::LearnSkill { player_id, skill } => {
                self.learn_player_skill(player_id, skill)
            }
            WorldCommand::UpdateCombat { player_id, combat } => {
                self.update_player_combat(player_id, combat)
            }
            WorldCommand::RefreshOwnerPointStats {
                player_id,
                session_id,
                identity,
                zone,
                combat,
            } => self.refresh_owner_point_stats(player_id, session_id, identity, zone, combat),
            WorldCommand::RecoverOwnerPoints {
                player_id,
                session_id,
                identity,
                zone,
                recovery,
            } => self.recover_owner_points(player_id, session_id, identity, zone, recovery),
            WorldCommand::RecoverChargingPoints {
                player_id,
                session_id,
                identity,
                zone,
            } => self.recover_charging_points(player_id, session_id, identity, zone),
            WorldCommand::ForcePlayerDeath { player_id } => self.force_player_death(player_id),
            WorldCommand::UpdatePlayerTechnique {
                player_id,
                technique,
                core,
                activation_sets,
            } => self.update_player_technique(player_id, technique, core, activation_sets),
            WorldCommand::UpdatePlayerCombatState {
                player_id,
                effects,
                stamina,
            } => self.update_player_combat_state(player_id, effects, stamina),
            WorldCommand::UpdatePlayerTargeting {
                player_id,
                pk_type,
                flag,
                kill_target,
                pvp_opponents,
            } => self.update_player_targeting(player_id, pk_type, flag, kill_target, pvp_opponents),
            WorldCommand::UpdatePlayerFlag { player_id, flag } => {
                self.update_player_flag(player_id, flag)
            }
            WorldCommand::InspectPlayerTargeting { player_id } => {
                self.inspect_player_targeting(player_id)
            }
            WorldCommand::SetTemporaryEnemy {
                victim_id,
                attacker_id,
            } => self.set_temporary_enemy(victim_id, attacker_id),
            WorldCommand::AttackMob {
                player_id,
                mob_index,
            } => self.attack_mob(player_id, mob_index),
            WorldCommand::AttackMobWithState {
                player_id,
                mob_index,
                combat_state,
            } => {
                self.apply_player_combat_state_update(player_id, combat_state)?;
                self.attack_mob(player_id, mob_index)
            }
            WorldCommand::AttackPlayer {
                attacker_id,
                target_id,
            } => self.attack_player(attacker_id, target_id),
            WorldCommand::AttackPlayerWithState {
                attacker_id,
                target_id,
                combat_state,
            } => {
                self.apply_player_combat_state_update(attacker_id, combat_state)?;
                self.attack_player(attacker_id, target_id)
            }
            WorldCommand::MobAttackPlayer {
                mob_index,
                player_id,
                raw_damage,
            } => self.mob_attack_player(mob_index, player_id, raw_damage),
            WorldCommand::MobAttackPet {
                mob_index,
                master_id,
                raw_damage,
            } => self.mob_attack_pet(mob_index, master_id, raw_damage),
            WorldCommand::RevivePlayer { player_id } => self.revive_player(player_id),
            WorldCommand::RevivePlayerAt { player_id, hp, mp } => {
                self.revive_player_at(player_id, hp, mp)
            }
            WorldCommand::RevivePlayerIfDead {
                player_id,
                full_vitals,
            } => self.revive_player_if_dead(player_id, full_vitals),
            WorldCommand::ListMapItems { player_id } => self.list_map_items(player_id),
            WorldCommand::InspectMapItem { player_id, item_id } => {
                self.inspect_map_item(player_id, item_id)
            }
            WorldCommand::PickMapItem { player_id, item_id } => {
                self.pick_map_item(player_id, item_id)
            }
            WorldCommand::ClaimMapItem {
                player_id,
                zone,
                expected,
                claim,
            } => self.claim_map_item(player_id, zone, &expected, claim),
            WorldCommand::ExecuteSkillNotFocus {
                player_id,
                template_id,
                status,
                target_id,
                aim,
                combat_state,
            } => {
                self.apply_player_combat_state_update(player_id, combat_state)?;
                self.execute_skill_not_focus(player_id, template_id, status, target_id, aim)
            }
            WorldCommand::DropMapItem {
                zone,
                template_id,
                quantity,
                position,
                owner,
                options,
            } => self.drop_map_item(zone, template_id, quantity, position, owner, options),
            WorldCommand::DropUnownedMapItems { items } => {
                let checkpoint = self.clone();
                let mut response = WorldResponse::default();
                for (zone, template, position) in items {
                    match self.drop_map_item(zone, template, 1, position, None, Vec::new()) {
                        Ok(dropped) => {
                            response.updates.extend(dropped.updates);
                            response.map_items.extend(dropped.map_items);
                        }
                        Err(error) => {
                            *self = checkpoint;
                            return Err(error);
                        }
                    }
                }
                Ok(response)
            }
            WorldCommand::ClearMapItems { zone } => self.clear_map_items(zone),
            WorldCommand::PlaceSatellite {
                player_id,
                template_id,
                options,
            } => self.place_satellite(player_id, template_id, options),
            WorldCommand::EnsureOwnedMapItem {
                player_id,
                map_id,
                template_id,
                quantity,
                position,
                options,
            } => self.ensure_owned_map_item(
                player_id,
                map_id,
                template_id,
                quantity,
                position,
                options,
            ),
            WorldCommand::UpdateItemTemplates { templates } => {
                for template in templates {
                    self.register_item_template(template);
                }
                Ok(WorldResponse::default())
            }
        }
    }

    fn register_boss(
        &mut self,
        definition: WorldBossDefinition,
    ) -> Result<WorldResponse, WorldError> {
        if definition.id >= 0 {
            return Err(WorldError::BossDefinitionInvalid(
                "boss id must use the negative player-id range",
            ));
        }
        if self.boss_definitions.contains_key(&definition.id) {
            return Err(WorldError::BossAlreadyRegistered(definition.id));
        }
        if definition.phases.is_empty() {
            return Err(WorldError::BossDefinitionInvalid("boss has no phases"));
        }
        for phase in &definition.phases {
            if phase.name.trim().is_empty() || phase.max_hp <= 0 || phase.attack < 0 {
                return Err(WorldError::BossDefinitionInvalid("invalid phase stats"));
            }
            if !self.zones.keys().any(|key| key.map_id == phase.map_id) {
                return Err(WorldError::ZoneNotFound);
            }
        }
        let boss_id = definition.id;
        self.boss_definitions.insert(boss_id, definition);
        Ok(WorldResponse::default())
    }

    fn spawn_boss(
        &mut self,
        boss_id: i32,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
        position: Option<Position>,
    ) -> Result<WorldResponse, WorldError> {
        if self.boss_locations.contains_key(&boss_id) {
            return Err(WorldError::BossAlreadyActive(boss_id));
        }
        let mut definition = self
            .boss_definitions
            .get(&boss_id)
            .cloned()
            .ok_or(WorldError::BossNotFound(boss_id))?;
        let phase_map_id = definition
            .phases
            .first()
            .ok_or(WorldError::BossDefinitionInvalid("boss has no first phase"))?
            .map_id;
        let is_candidate = definition
            .phases
            .first()
            .is_some_and(|p| p.candidate_map_ids.contains(&map_id));
        if phase_map_id != map_id {
            if !is_candidate {
                return Err(WorldError::BossMapMismatch {
                    boss_id,
                    expected: phase_map_id,
                    actual: map_id,
                });
            }
            definition.phases[0].map_id = map_id;
        }
        let zone_key = self.select_boss_zone(map_id, preferred_zone)?;
        let spawn_position = position.unwrap_or_else(|| self.default_boss_position(zone_key));
        let mut updates =
            self.spawn_registered_boss_phase(definition, 0, zone_key, spawn_position)?;
        let mut visited = HashSet::new();
        self.spawn_boss_companions(boss_id, zone_key, &mut visited, &mut updates);
        Ok(WorldResponse {
            updates,
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn spawn_registered_boss_phase(
        &mut self,
        definition: WorldBossDefinition,
        phase_index: usize,
        zone_key: ZoneKey,
        position: Position,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        let boss_id = definition.id;
        let mut boss =
            WorldBoss::from_definition(definition, phase_index, zone_key, position, self.now_ms)?;
        boss.last_chat_at_ms = self.now_ms;
        if let Some(role) = boss_ginyu_role(boss.legacy_id()) {
            match role {
                GinyuRole::So4 => {
                    boss.state = BossState::Active;
                }
                _ => {
                    boss.state = BossState::Waiting;
                }
            }
        }
        if let Some(role) = boss_android_role(boss.legacy_id()) {
            match role {
                AndroidRole::Android19 | AndroidRole::Pic17 => {
                    boss.state = BossState::Active;
                }
                AndroidRole::DrKore | AndroidRole::Poc18 | AndroidRole::KingKong16 => {
                    boss.state = BossState::Waiting;
                }
            }
        }
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let updates = zone.join_boss(boss, self.now_ms)?;
        self.boss_locations.insert(boss_id, zone_key);
        Ok(updates)
    }

    fn spawn_boss_companions(
        &mut self,
        boss_id: i32,
        zone_key: ZoneKey,
        visited: &mut HashSet<i32>,
        updates: &mut Vec<WorldUpdate>,
    ) {
        if !visited.insert(boss_id) {
            return;
        }
        let Some(parent) = self
            .zones
            .get(&zone_key)
            .and_then(|zone| zone.bosses.get(&boss_id))
        else {
            return;
        };
        if !parent.alive {
            return;
        }
        let parent_position = parent.position;
        let companion_ids = parent.phase().companion_ids.clone();

        for (index, companion_id) in companion_ids.into_iter().enumerate() {
            if visited.contains(&companion_id) {
                continue;
            }
            let current_phase = self.boss_locations.get(&companion_id).and_then(|location| {
                self.zones
                    .get(location)
                    .and_then(|zone| zone.bosses.get(&companion_id))
                    .map(|boss| boss.phase_index)
            });
            let Some(mut definition) = self.boss_definitions.get(&companion_id).cloned() else {
                continue;
            };
            let phase_index =
                current_phase.map_or(0, |phase| phase.saturating_add(1) % definition.phases.len());
            let Some(phase) = definition.phases.get_mut(phase_index) else {
                continue;
            };
            if phase.appear_type != WorldBossAppearType::AppearWithAnother
                || (phase.map_id != zone_key.map_id
                    && !phase.candidate_map_ids.contains(&zone_key.map_id))
            {
                continue;
            }
            phase.map_id = zone_key.map_id;

            if let Some(old_key) = self.boss_locations.remove(&companion_id)
                && let Some(old_zone) = self.zones.get_mut(&old_key)
                && let Ok(left) = old_zone.leave_boss(companion_id)
            {
                updates.extend(left);
            }
            let offset = i16::try_from(index.saturating_add(1))
                .unwrap_or(i16::MAX)
                .saturating_mul(30);
            let position = Position {
                x: parent_position.x.saturating_sub(offset),
                y: parent_position.y,
            };
            let Ok(joined) =
                self.spawn_registered_boss_phase(definition, phase_index, zone_key, position)
            else {
                continue;
            };
            updates.extend(joined);
            self.spawn_boss_companions(companion_id, zone_key, visited, updates);
        }
    }

    fn despawn_boss_companions(
        &mut self,
        boss_id: i32,
        visited: &mut HashSet<i32>,
        updates: &mut Vec<WorldUpdate>,
    ) {
        if !visited.insert(boss_id) {
            return;
        }
        let companion_ids = self
            .boss_locations
            .get(&boss_id)
            .and_then(|zone_key| self.zones.get(zone_key))
            .and_then(|zone| zone.bosses.get(&boss_id))
            .map_or_else(Vec::new, |boss| boss.phase().companion_ids.clone());

        self.despawn_boss_companion_ids(&companion_ids, visited, updates);
    }

    fn despawn_boss_companion_ids(
        &mut self,
        companion_ids: &[i32],
        visited: &mut HashSet<i32>,
        updates: &mut Vec<WorldUpdate>,
    ) {
        for &companion_id in companion_ids {
            if visited.contains(&companion_id) {
                continue;
            }
            self.despawn_boss_companions(companion_id, visited, updates);
            let Some(zone_key) = self.boss_locations.remove(&companion_id) else {
                continue;
            };
            let Some(zone) = self.zones.get_mut(&zone_key) else {
                continue;
            };
            if let Ok(left) = zone.leave_boss(companion_id) {
                updates.extend(left);
            }
        }
    }

    fn despawn_boss(&mut self, boss_id: i32) -> Result<WorldResponse, WorldError> {
        let mut updates = Vec::new();
        self.despawn_boss_companions(boss_id, &mut HashSet::new(), &mut updates);
        let zone_key = self
            .boss_locations
            .remove(&boss_id)
            .ok_or(WorldError::BossNotFound(boss_id))?;
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        updates.extend(zone.leave_boss(boss_id)?);
        Ok(WorldResponse {
            updates,
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn respawn_boss(&mut self, boss_id: i32) -> Result<WorldResponse, WorldError> {
        let definition = self
            .boss_definitions
            .get(&boss_id)
            .cloned()
            .ok_or(WorldError::BossNotFound(boss_id))?;
        let map_id = definition
            .phases
            .first()
            .ok_or(WorldError::BossDefinitionInvalid("boss has no first phase"))?
            .map_id;
        let preferred_zone = definition
            .zone_01_spawn_disabled
            .then_some(ZoneId(2))
            .filter(|zone_id| {
                self.zones.contains_key(&ZoneKey {
                    map_id,
                    zone_id: *zone_id,
                })
            });
        let mut updates = Vec::new();
        if self.boss_locations.contains_key(&boss_id) {
            updates.extend(self.despawn_boss(boss_id)?.updates);
        }
        let spawned = self.spawn_boss(boss_id, map_id, preferred_zone, None)?;
        updates.extend(spawned.updates);
        Ok(WorldResponse {
            updates,
            location: spawned.location,
            map_items: Vec::new(),
        })
    }

    fn configure_boss(
        &mut self,
        boss_id: i32,
        max_hp: Option<i64>,
        attack: Option<i64>,
        respawn_delay_ms: Option<u64>,
    ) -> Result<WorldResponse, WorldError> {
        if max_hp.is_some_and(|value| value <= 0) || attack.is_some_and(|value| value < 0) {
            return Err(WorldError::BossDefinitionInvalid("invalid live boss stats"));
        }
        let definition = self
            .boss_definitions
            .get_mut(&boss_id)
            .ok_or(WorldError::BossNotFound(boss_id))?;
        for phase in &mut definition.phases {
            if let Some(value) = max_hp {
                phase.max_hp = value;
            }
            if let Some(value) = attack {
                phase.attack = value;
            }
            if let Some(value) = respawn_delay_ms {
                phase.respawn_delay_ms = value;
            }
        }
        if self.boss_locations.contains_key(&boss_id) {
            self.respawn_boss(boss_id)
        } else {
            Ok(WorldResponse::default())
        }
    }

    fn remove_boss(&mut self, boss_id: i32) -> Result<WorldResponse, WorldError> {
        if !self.boss_definitions.contains_key(&boss_id) {
            return Err(WorldError::BossNotFound(boss_id));
        }
        let response = if self.boss_locations.contains_key(&boss_id) {
            self.despawn_boss(boss_id)?
        } else {
            WorldResponse::default()
        };
        self.boss_definitions.remove(&boss_id);
        Ok(response)
    }

    fn configure_mobs(
        &mut self,
        map_id: MapId,
        template_id: Option<MobTemplateId>,
        max_hp: Option<i64>,
        damage_percent: Option<i16>,
        potential_percent: Option<i16>,
    ) -> Result<WorldResponse, WorldError> {
        if max_hp.is_some_and(|value| value <= 0)
            || damage_percent.is_some_and(|value| value < 0)
            || potential_percent.is_some_and(|value| value < 0)
        {
            return Err(WorldError::InvalidMobOverride);
        }
        let mut map_found = false;
        let mut mob_found = false;
        let mut updates = Vec::new();
        let now_ms = self.now_ms;
        for (zone_key, zone) in self
            .zones
            .iter_mut()
            .filter(|(key, _)| key.map_id == map_id)
        {
            map_found = true;
            let recipients = zone.recipients();
            for mob in zone
                .mobs
                .iter_mut()
                .filter(|mob| template_id.is_none_or(|template_id| mob.template_id == template_id))
            {
                mob_found = true;
                if let Some(value) = max_hp {
                    mob.max_hp = value;
                    if mob.alive {
                        mob.hp = value;
                    }
                }
                if let Some(value) = damage_percent {
                    mob.damage_percent = value;
                }
                if let Some(value) = potential_percent {
                    mob.potential_percent = value;
                }
                mob.max_potential = java_mob_max_potential(
                    mob.max_hp,
                    mob.potential_percent,
                    now_ms,
                    map_id,
                    mob.index,
                );
                if mob.alive {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MobRespawned {
                            zone: *zone_key,
                            mob_index: mob.index,
                            template_id: mob.template_id,
                            elite_level: mob.elite_level,
                            hp: mob.hp,
                        },
                    });
                }
            }
        }
        if !map_found {
            return Err(WorldError::ZoneNotFound);
        }
        if !mob_found {
            return Err(
                template_id.map_or(WorldError::InvalidMobOverride, |template_id| {
                    WorldError::MobTemplateNotFound(template_id)
                }),
            );
        }
        Ok(WorldResponse {
            updates,
            location: None,
            map_items: Vec::new(),
        })
    }

    fn configure_zone_mobs(
        &mut self,
        zone_key: ZoneKey,
        configurations: Vec<WorldMobConfiguration>,
    ) -> Result<WorldResponse, WorldError> {
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let mut by_index = HashMap::with_capacity(configurations.len());
        for configuration in configurations {
            if configuration.max_hp <= 0
                || configuration.damage_percent < 0
                || configuration.potential_percent < 0
                || configuration.elite_level < 0
                || by_index
                    .insert(configuration.index, configuration)
                    .is_some()
            {
                return Err(WorldError::InvalidMobOverride);
            }
        }
        if by_index
            .keys()
            .any(|index| !zone.mobs.iter().any(|mob| mob.index == *index))
        {
            return Err(WorldError::InvalidMobOverride);
        }

        let recipients = zone.recipients();
        let mut updates = Vec::with_capacity(by_index.len());
        for mob in &mut zone.mobs {
            let Some(configuration) = by_index.get(&mob.index) else {
                continue;
            };
            mob.max_hp = configuration.max_hp;
            mob.hp = configuration.max_hp;
            mob.alive = true;
            mob.level = configuration.level;
            mob.elite_level = configuration.elite_level;
            mob.damage_percent = configuration.damage_percent;
            mob.potential_percent = configuration.potential_percent;
            mob.max_potential = java_mob_max_potential(
                mob.max_hp,
                mob.potential_percent,
                self.now_ms,
                zone_key.map_id,
                mob.index,
            );
            mob.respawn_at_ms = None;
            zone.mob_ai.remove(&mob.index);
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::MobRespawned {
                    zone: zone_key,
                    mob_index: mob.index,
                    template_id: mob.template_id,
                    elite_level: mob.elite_level,
                    hp: mob.hp,
                },
            });
        }
        zone.dead_mobs_count = zone.mobs.iter().filter(|mob| !mob.alive).count();
        Ok(WorldResponse {
            updates,
            location: None,
            map_items: Vec::new(),
        })
    }

    fn list_bosses(&self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let zone_key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get(&zone_key).ok_or(WorldError::ZoneNotFound)?;
        Ok(WorldResponse {
            updates: zone.boss_presence_updates(player_id, self.now_ms),
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn validate_skill_channel(&self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let zone_key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get(&zone_key).ok_or(WorldError::ZoneNotFound)?;
        let player = zone
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if !player.combat.alive() {
            return Err(WorldError::PlayerDead(player_id));
        }
        if player.is_blinded(self.now_ms) {
            return Err(WorldError::PlayerStunned);
        }
        Ok(WorldResponse {
            location: Some(zone_key),
            ..WorldResponse::default()
        })
    }

    fn list_player_skill_effects(&self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let zone_key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get(&zone_key).ok_or(WorldError::ZoneNotFound)?;
        let mut updates: Vec<_> = zone
            .players
            .values()
            .filter(|player| player.combat.alive())
            .flat_map(|player| {
                [
                    (33, player.shield_until_ms),
                    (40, player.blind_until_ms()),
                    (41, player.sleep_until_ms),
                    (32, player.held_until_ms),
                    (39, player.whistle_until_ms),
                ]
                .into_iter()
                .filter(move |(_, deadline)| deadline.is_some_and(|until| self.now_ms <= until))
                .map(move |(effect_id, deadline)| WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::EffectApplied {
                        caster_id: if effect_id == 41 {
                            player.sleep_caster_id.unwrap_or(player.id)
                        } else if effect_id == 32 {
                            player.held_by.unwrap_or(player.id)
                        } else {
                            player.id
                        },
                        player_id: player.id,
                        zone: zone_key,
                        effect_id,
                        duration_ms: deadline.unwrap_or(self.now_ms).saturating_sub(self.now_ms),
                    },
                })
            })
            .collect();
        updates.extend(
            zone.players
                .values()
                .filter(|player| player.combat.alive() && player.is_monkey(self.now_ms))
                .map(|player| WorldUpdate {
                    recipients: vec![player_id],
                    event: player.transformation_event(zone_key, self.now_ms),
                }),
        );
        updates.extend(
            zone.players
                .values()
                .filter(|player| player.combat.alive() && player.monkey_prepare_until_ms.is_some())
                .filter_map(|player| {
                    Some(WorldUpdate {
                        recipients: vec![player_id],
                        event: WorldEvent::MonkeyPreparing {
                            player_id: player.id,
                            zone: zone_key,
                            skill_id: player.skills.get(&SkillTemplateId(13))?.spec.skill_id,
                        },
                    })
                }),
        );
        if let Some(until) = zone
            .players
            .get(&player_id)
            .filter(|target| target.combat.alive())
            .and_then(|target| target.teleport_blinded_until_ms)
            .filter(|until| self.now_ms <= *until)
        {
            updates.push(WorldUpdate {
                recipients: vec![player_id],
                event: WorldEvent::PlayerItemTimerChanged {
                    player_id,
                    zone: zone_key,
                    icon_id: 3779,
                    duration_ms: until.saturating_sub(self.now_ms),
                },
            });
        }
        updates.extend(
            zone.pets
                .values()
                .filter(|pet| pet.combat.alive())
                .flat_map(|pet| {
                    [
                        (33, pet.shield_until_ms),
                        (40, pet.blind_until_ms()),
                        (41, pet.sleep_until_ms),
                        (32, pet.held_until_ms),
                        (39, pet.whistle_until_ms),
                    ]
                    .into_iter()
                    .filter(move |(_, deadline)| deadline.is_some_and(|until| self.now_ms <= until))
                    .map(move |(effect_id, deadline)| WorldUpdate {
                        recipients: vec![player_id],
                        event: WorldEvent::EffectApplied {
                            caster_id: match effect_id {
                                32 => pet.held_by.unwrap_or(pet.id),
                                41 => pet.sleep_caster_id.unwrap_or(pet.id),
                                _ => pet.id,
                            },
                            player_id: pet.id,
                            zone: zone_key,
                            effect_id,
                            duration_ms: deadline
                                .unwrap_or(self.now_ms)
                                .saturating_sub(self.now_ms),
                        },
                    })
                }),
        );
        updates.extend(zone.pets.values().filter_map(|pet| {
            pet.recharge.map(|recharge| WorldUpdate {
                recipients: vec![player_id],
                event: WorldEvent::PetRechargeStarted {
                    pet_id: pet.id,
                    skill_id: recharge.skill_id,
                    zone: zone_key,
                },
            })
        }));
        updates.extend(zone.pets.values().filter_map(|pet| {
            let skill_id = pet.skill_at(3)?.spec.skill_id;
            if pet
                .monkey_prepare_until_ms
                .is_some_and(|until| self.now_ms <= until)
            {
                Some(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::MonkeyPreparing {
                        player_id: pet.id,
                        skill_id,
                        zone: zone_key,
                    },
                })
            } else {
                pet.monkey_until_ms.filter(|until| self.now_ms <= *until)?;
                Some(WorldUpdate {
                    recipients: vec![player_id],
                    event: pet.transformation_event(zone_key, self.now_ms),
                })
            }
        }));
        updates.extend(
            zone.players
                .values()
                .map(|player| (player.id, &player.egg_minion))
                .chain(zone.pets.values().map(|pet| (pet.id, &pet.egg_minion)))
                .filter_map(|(owner_id, minion)| {
                    let minion = minion.as_ref()?;
                    Some(WorldUpdate {
                        recipients: vec![player_id],
                        event: WorldEvent::EggMinionSpawned {
                            owner_id,
                            zone: zone_key,
                            template_id: minion.template_id,
                            hp: minion.hp,
                        },
                    })
                }),
        );
        updates.extend(
            zone.bosses
                .values()
                .filter(|boss| boss.alive)
                .flat_map(|boss| {
                    let boss_id = PlayerId(i64::from(boss.id));
                    [
                        (40, boss.blind_until_ms()),
                        (41, boss.sleep_until_ms),
                        (32, boss.held_until_ms),
                    ]
                    .into_iter()
                    .filter(move |(_, deadline)| deadline.is_some_and(|until| self.now_ms <= until))
                    .map(move |(effect_id, deadline)| WorldUpdate {
                        recipients: vec![player_id],
                        event: WorldEvent::EffectApplied {
                            caster_id: match effect_id {
                                32 => boss.held_by.unwrap_or(boss_id),
                                41 => boss.sleep_caster_id.unwrap_or(boss_id),
                                _ => boss_id,
                            },
                            player_id: boss_id,
                            zone: zone_key,
                            effect_id,
                            duration_ms: deadline
                                .unwrap_or(self.now_ms)
                                .saturating_sub(self.now_ms),
                        },
                    })
                }),
        );
        for event in zone
            .players
            .values()
            .filter(|target| {
                target
                    .chocolate_until_ms
                    .is_some_and(|until| self.now_ms <= until)
            })
            .map(|target| target.transformation_event(zone_key, self.now_ms))
            .chain(
                zone.pets
                    .values()
                    .filter(|target| {
                        target
                            .chocolate_until_ms
                            .is_some_and(|until| self.now_ms <= until)
                    })
                    .map(|target| target.transformation_event(zone_key, self.now_ms)),
            )
            .chain(
                zone.bosses
                    .values()
                    .filter(|target| {
                        target.alive
                            && (target.is_monkey(self.now_ms)
                                || target
                                    .chocolate_until_ms
                                    .is_some_and(|until| self.now_ms <= until))
                    })
                    .map(|target| target.transformation_event(zone_key, self.now_ms)),
            )
        {
            updates.push(WorldUpdate {
                recipients: vec![player_id],
                event,
            });
        }
        for (mob_index, state) in &zone.mob_ai {
            if !zone
                .mobs
                .iter()
                .any(|mob| mob.index == *mob_index && mob.alive)
            {
                continue;
            }
            let (blind_deadline, blind_caster_id) = state.blind_effect();
            for (effect_id, deadline, caster_id) in [
                (40, blind_deadline, blind_caster_id),
                (41, state.sleep_until_ms, state.sleep_caster_id),
                (32, state.held_until_ms, state.held_by),
            ] {
                if let Some(caster_id) =
                    caster_id.filter(|_| deadline.is_some_and(|until| self.now_ms <= until))
                {
                    updates.push(WorldUpdate {
                        recipients: vec![player_id],
                        event: WorldEvent::MobEffectApplied {
                            caster_id,
                            mob_index: *mob_index,
                            zone: zone_key,
                            effect_id,
                        },
                    });
                }
            }
            if state
                .chocolate_until_ms
                .is_some_and(|until| self.now_ms <= until)
            {
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::MobBodyChanged {
                        mob_index: *mob_index,
                        zone: zone_key,
                        icon_id: Some(4133),
                    },
                });
            }
        }
        if let Some(until) = zone
            .players
            .get(&player_id)
            .and_then(|target| target.chocolate_until_ms)
        {
            if self.now_ms < until {
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::PlayerItemTimerChanged {
                        player_id,
                        zone: zone_key,
                        icon_id: 4133,
                        duration_ms: until.saturating_sub(self.now_ms),
                    },
                });
            }
        }
        for (target_id, seal) in zone
            .players
            .values()
            .filter_map(|target| target.mafuba_seal.map(|seal| (target.id, seal)))
            .chain(
                zone.pets
                    .values()
                    .filter_map(|target| target.mafuba_seal.map(|seal| (target.id, seal))),
            )
            .chain(zone.bosses.values().filter_map(|target| {
                target
                    .mafuba_seal
                    .map(|seal| (PlayerId(i64::from(target.id)), seal))
            }))
        {
            if self.now_ms < seal.until_ms {
                let outfit = mafuba_outfit(seal.type_item);
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: zone
                        .players
                        .get(&target_id)
                        .map(|target| target.transformation_event(zone_key, self.now_ms))
                        .or_else(|| {
                            zone.pets
                                .values()
                                .find(|pet| pet.id == target_id)
                                .map(|pet| pet.transformation_event(zone_key, self.now_ms))
                        })
                        .or_else(|| {
                            i32::try_from(target_id.0)
                                .ok()
                                .and_then(|boss_id| zone.bosses.get(&boss_id))
                                .map(|boss| boss.transformation_event(zone_key, self.now_ms))
                        })
                        .unwrap_or(WorldEvent::CharacterAppearanceChanged {
                            player_id: target_id,
                            zone: zone_key,
                            head: outfit[0],
                            body: outfit[1],
                            leg: outfit[2],
                        }),
                });
                if target_id == player_id {
                    updates.push(WorldUpdate {
                        recipients: vec![player_id],
                        event: WorldEvent::PlayerItemTimerChanged {
                            player_id,
                            zone: zone_key,
                            icon_id: if seal.type_item == 0 { 11175 } else { 11166 },
                            duration_ms: seal.until_ms.saturating_sub(self.now_ms),
                        },
                    });
                }
            }
        }
        for (&mob_index, state) in &zone.mob_ai {
            if let Some(seal) = state.mafuba_seal.filter(|seal| self.now_ms < seal.until_ms) {
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::MobBodyChanged {
                        mob_index,
                        zone: zone_key,
                        icon_id: Some(if seal.type_item == 0 { 11175 } else { 11166 }),
                    },
                });
            }
        }
        Ok(WorldResponse {
            updates,
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn inspect_boss_radar(&self) -> WorldResponse {
        let mut snapshot = self.inspect_bosses();
        for (key, zone) in self.zones.iter() {
            for boss in zone.bosses.values() {
                let Some(deadline) = boss.respawn_at_ms else {
                    continue;
                };
                if boss.alive
                    || deadline == u64::MAX
                    || boss.phase().appear_type == WorldBossAppearType::AppearWithAnother
                {
                    continue;
                }
                let next = &boss.definition.phases[next_boss_phase(boss)];
                snapshot.updates.push(WorldUpdate {
                    recipients: Vec::new(),
                    event: WorldEvent::BossRadarRespawn {
                        boss_id: boss.id,
                        zone: *key,
                        name: next.name.clone(),
                        head: next.head,
                        remaining_ms: deadline.saturating_sub(self.now_ms),
                    },
                });
            }
        }
        snapshot
    }

    fn inspect_bosses(&self) -> WorldResponse {
        let mut zones: Vec<_> = self.zones.iter().collect();
        zones.sort_unstable_by_key(|(key, _)| **key);
        let updates = zones
            .into_iter()
            .flat_map(|(_, zone)| zone.boss_presence_updates(PlayerId(0), self.now_ms))
            .collect();
        WorldResponse {
            updates,
            location: None,
            map_items: Vec::new(),
        }
    }

    fn select_boss_zone(
        &self,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
    ) -> Result<ZoneKey, WorldError> {
        if let Some(zone_id) = preferred_zone {
            let key = ZoneKey { map_id, zone_id };
            if self.zones.contains_key(&key) {
                return Ok(key);
            }
            return Err(WorldError::ZoneNotFound);
        }
        self.zones
            .keys()
            .filter(|key| key.map_id == map_id)
            .min()
            .copied()
            .ok_or(WorldError::ZoneNotFound)
    }

    fn default_boss_position(&self, zone_key: ZoneKey) -> Position {
        self.zones
            .get(&zone_key)
            .and_then(|zone| zone.mobs.first().map(|mob| mob.position))
            .unwrap_or(Position { x: 100, y: 336 })
    }

    fn join_player(
        &mut self,
        player: WorldPlayer,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
    ) -> Result<WorldResponse, WorldError> {
        if self.player_locations.contains_key(&player.id) {
            return Err(WorldError::AlreadyInWorld);
        }
        let target = self.select_zone(map_id, preferred_zone)?;
        let player_id = player.id;
        let position = player.position;
        let actor = player.actor_context(target);
        let zone = self
            .zones
            .get_mut(&target)
            .ok_or(WorldError::ZoneNotFound)?;
        zone.join(player)?;
        let recipients = zone.recipients();
        self.player_locations.insert(player_id, target);
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients,
                event: WorldEvent::PlayerJoined {
                    player_id,
                    zone: target,
                    actor,
                    position,
                },
            }],
            location: Some(target),
            map_items: Vec::new(),
        })
    }

    fn pet_join_destination(&self, pet: &WorldPet) -> Result<(ZoneKey, bool), WorldError> {
        let master_key = self
            .location_of(pet.master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let master_zone = self
            .zones
            .get(&master_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let master = master_zone
            .players
            .get(&pet.master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let routes_home = master.owner_pet_updates_active
            && pet.combat.alive()
            && !matches!(pet.status, PetStatus::GoHome | PetStatus::Fusion)
            && (master_key.map_id == MapId(113) || master_zone.map_type == 1);
        if !routes_home {
            return Ok((master_key, false));
        }
        let map_id = match master.gender {
            Gender::Earth => MapId(21),
            Gender::Namek => MapId(22),
            Gender::Saiyan => MapId(23),
        };
        let home = ZoneKey {
            map_id,
            zone_id: nro_domain::ZoneId(0),
        };
        if !self.zones.contains_key(&home) {
            return Err(WorldError::ZoneNotFound);
        }
        Ok((home, true))
    }

    fn register_pet(&mut self, mut pet: WorldPet) -> Result<WorldResponse, WorldError> {
        if self.has_pet(pet.master_id) {
            return Err(WorldError::AlreadyPresent);
        }
        let master_key = self
            .location_of(pet.master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let (zone_key, routes_home) = self.pet_join_destination(&pet)?;
        let master = self
            .zones
            .get(&master_key)
            .and_then(|zone| zone.players.get(&pet.master_id))
            .ok_or(WorldError::PlayerNotFound)?;
        pet.owner_session_id = master.session_id;
        let master_targeting = master.targeting.clone();
        pet.targeting.pk_type = master_targeting.pk_type;
        pet.targeting.flag = master_targeting.flag;
        pet.targeting.kill_target = master_targeting.kill_target;
        pet.targeting.pvp_opponents = master_targeting.pvp_opponents;
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let pet_id = pet.id;
        let master_id = pet.master_id;
        let position = pet.position;
        let name = pet.name.clone();
        let gender = pet.gender;
        let head = pet.head;
        let body = pet.body;
        let leg = pet.leg;
        let level = pet.level;
        let spaceship_model = pet.spaceship_model;
        let aura = pet.aura;
        let hp = pet.combat.hp;
        let max_hp = pet.combat.max_hp;
        let pk_type = pet.targeting.pk_type;
        let flag = pet.targeting.flag;
        let status = pet.status;
        let flag_bag = pet.equipment_effects.flag_bag.unwrap_or(-1);
        let mount_id = pet.equipment_effects.mount_id.unwrap_or(-1);
        let egg_minion = pet.egg_minion.clone();
        let actor = pet.actor_context(zone_key);
        if zone_key == master_key {
            zone.join_pet(pet)?;
        } else {
            zone.join_home_pet(pet)?;
        }
        let mut updates = vec![WorldUpdate {
            recipients: if routes_home {
                Vec::new()
            } else {
                zone.recipients()
            },
            event: WorldEvent::PetJoined {
                master_id,
                pet_id,
                zone: zone_key,
                position,
                name,
                gender,
                head,
                body,
                leg,
                level,
                hp,
                max_hp,
                pk_type,
                flag,
                actor: actor.clone(),
                spaceship_model,
                aura,
                flag_bag,
                mount_id,
            },
        }];
        if let Some(minion) = &egg_minion {
            updates.push(egg_minion_spawn_update(
                pet_id,
                minion,
                zone_key,
                zone.recipients(),
            ));
        }
        updates.push(WorldUpdate {
            recipients: vec![master_id],
            event: WorldEvent::PetStatusChanged {
                master_id,
                pet_id,
                zone: zone_key,
                status,
                actor,
            },
        });
        Ok(WorldResponse {
            updates,
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn remove_pet(&mut self, master_id: PlayerId) -> Result<WorldResponse, WorldError> {
        self.take_pet(master_id).map(|(_, response)| response)
    }

    fn take_pet(&mut self, master_id: PlayerId) -> Result<(WorldPet, WorldResponse), WorldError> {
        let player_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if let Some(pet) = self.detached_pets.remove(&master_id) {
            return Ok((
                pet,
                WorldResponse {
                    location: Some(player_zone),
                    ..WorldResponse::default()
                },
            ));
        }
        let zone_key = self
            .pet_zone_of(master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let held_by = zone.pets.get(&master_id).and_then(|pet| pet.held_by);
        let mut updates =
            held_by.map_or_else(Vec::new, |caster_id| zone.release_holds_by(caster_id));
        let pet = zone
            .leave_pet(master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.egg_minion.is_some() {
            updates.push(egg_minion_left_update(pet.id, zone_key, zone.recipients()));
        }
        updates.push(WorldUpdate {
            recipients: zone.recipients(),
            event: WorldEvent::PetLeft {
                master_id,
                pet_id: pet.id,
                zone: zone_key,
                actor: pet.actor_context(zone_key),
            },
        });
        Ok((
            pet,
            WorldResponse {
                updates,
                location: Some(zone_key),
                map_items: Vec::new(),
            },
        ))
    }

    fn register_companion(
        &mut self,
        mut companion: WorldCompanion,
    ) -> Result<WorldResponse, WorldError> {
        if self.companion_zone_of(companion.master_id).is_some() {
            return Err(WorldError::AlreadyPresent);
        }
        let zone_key = self
            .location_of(companion.master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let master_position = zone
            .players
            .get(&companion.master_id)
            .ok_or(WorldError::PlayerNotFound)?
            .position;
        companion.place_near_master(master_position, 10);
        let update = companion_joined_update(&companion, zone_key, zone.recipients());
        zone.join_companion(companion)?;
        Ok(WorldResponse {
            updates: vec![update],
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn remove_companion(&mut self, master_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let zone_key = self
            .companion_zone_of(master_id)
            .ok_or(WorldError::CompanionNotFound(master_id))?;
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let companion = zone
            .leave_companion(master_id)
            .ok_or(WorldError::CompanionNotFound(master_id))?;
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::CompanionLeft {
                    master_id,
                    companion_id: companion.id,
                    zone: zone_key,
                },
            }],
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn sync_companion(&mut self, companion: WorldCompanion) -> Result<WorldResponse, WorldError> {
        let master_id = companion.master_id;
        let zone_key = self
            .companion_zone_of(master_id)
            .ok_or(WorldError::CompanionNotFound(master_id))?;
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let companion = zone.sync_companion(companion)?;
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::CompanionAppearanceChanged {
                    master_id,
                    companion_id: companion.id,
                    zone: zone_key,
                    head: companion.head,
                    body: companion.body,
                    leg: companion.leg,
                },
            }],
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn detach_pet_and_update_combat(
        &mut self,
        master_id: PlayerId,
        combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        let checkpoint = self.clone();
        let result = self.try_detach_pet_and_update_combat(master_id, combat);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn try_detach_pet_and_update_combat(
        &mut self,
        master_id: PlayerId,
        combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        combat.validate()?;
        let master_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.pet_is_going_home(master_id) {
            return Err(WorldError::PetGoingHome(master_id));
        }
        let mut response = if self.has_pet(master_id) {
            self.remove_pet(master_id)?
        } else {
            WorldResponse {
                location: Some(master_zone),
                ..WorldResponse::default()
            }
        };
        self.update_player_combat(master_id, combat)?;
        response.location = Some(master_zone);
        Ok(response)
    }

    fn fuse_pet_and_update_combat(
        &mut self,
        fallback: WorldPet,
        combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        let checkpoint = self.clone();
        let result = self.try_fuse_pet_and_update_combat(fallback, combat);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn try_fuse_pet_and_update_combat(
        &mut self,
        fallback: WorldPet,
        combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        combat.validate()?;
        let master_id = fallback.master_id;
        let master_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.pet_is_going_home(master_id) {
            return Err(WorldError::PetGoingHome(master_id));
        }
        let was_visible = self.pet_zone_of(master_id).is_some();
        let (mut pet, mut response) = if self.has_pet(master_id) {
            let (pet, response) = self.take_pet(master_id)?;
            if pet.identity != fallback.identity {
                return Err(WorldError::PetUnavailable);
            }
            (pet, response)
        } else {
            (
                fallback,
                WorldResponse {
                    location: Some(master_zone),
                    ..WorldResponse::default()
                },
            )
        };
        if !pet.combat.alive() || (pet.status == PetStatus::Fusion && !was_visible) {
            return Err(WorldError::PetUnavailable);
        }
        pet.owner_session_id = self.zones[&master_zone].players[&master_id].session_id;
        pet.status = PetStatus::Fusion;
        pet.combat_version = pet.combat_version.wrapping_add(1);
        response
            .updates
            .push(pet_state_observed_update(&pet, master_zone));
        self.detached_pets.insert(master_id, pet);
        self.update_player_combat(master_id, combat)?;
        response.location = Some(master_zone);
        Ok(response)
    }

    fn attach_pet_and_update_combat(
        &mut self,
        pet: WorldPet,
        combat: CombatStats,
        x_offset: Option<i16>,
    ) -> Result<WorldResponse, WorldError> {
        let checkpoint = self.clone();
        let result = self.try_attach_pet_and_update_combat(pet, combat, x_offset);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn try_attach_pet_and_update_combat(
        &mut self,
        pet: WorldPet,
        combat: CombatStats,
        x_offset: Option<i16>,
    ) -> Result<WorldResponse, WorldError> {
        let master_id = pet.master_id;
        let master_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.pet_is_going_home(master_id) {
            return Err(WorldError::PetGoingHome(master_id));
        }
        let master_position = self.zones[&master_zone].players[&master_id].position;
        let mut pet = if let Some(mut retained) = self.detached_pets.remove(&master_id) {
            if retained.identity != pet.identity {
                return Err(WorldError::PetUnavailable);
            }
            let mut sync = pet.sync_state();
            sync.combat.hp = retained.combat.hp.min(sync.combat.max_hp);
            sync.combat.mp = retained.combat.mp.min(sync.combat.max_mp);
            retained.sync_from(sync, self.now_ms)?;
            prepare_pet_near_master(&mut retained, master_position, pet.status);
            retained.spaceship_model = pet.spaceship_model;
            retained
        } else {
            pet
        };
        if let Some(x_offset) = x_offset {
            pet.position = Position {
                x: master_position.x.saturating_add(x_offset),
                y: master_position.y,
            };
        }
        pet.owner_session_id = self.zones[&master_zone].players[&master_id].session_id;
        pet.combat_version = pet.combat_version.wrapping_add(1);
        let observed_zone = if pet.combat.alive() {
            self.pet_join_destination(&pet)?.0
        } else {
            master_zone
        };
        let observed = pet_state_observed_update(&pet, observed_zone);
        let mut response = if pet.combat.alive() {
            self.register_pet(pet)?
        } else {
            self.detached_pets.insert(master_id, pet);
            WorldResponse {
                location: Some(master_zone),
                ..WorldResponse::default()
            }
        };
        response.updates.push(observed);
        self.update_player_combat(master_id, combat)?;
        Ok(response)
    }

    fn replace_pet_and_update_combat(
        &mut self,
        pet: WorldPet,
        combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        let checkpoint = self.clone();
        let result = self.try_replace_pet_and_update_combat(pet, combat);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn try_replace_pet_and_update_combat(
        &mut self,
        pet: WorldPet,
        combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        combat.validate()?;
        if !pet.status.is_world_present() || pet.name.is_empty() {
            return Err(WorldError::PetUnavailable);
        }
        let master_id = pet.master_id;
        let mut updates = if self.has_pet(master_id) {
            self.remove_pet(master_id)?.updates
        } else {
            Vec::new()
        };
        let registered = self.register_pet(pet)?;
        updates.extend(registered.updates);
        self.update_player_combat(master_id, combat)?;
        Ok(WorldResponse {
            updates,
            location: registered.location,
            map_items: Vec::new(),
        })
    }

    fn pet_is_going_home(&self, master_id: PlayerId) -> bool {
        self.detached_pets
            .get(&master_id)
            .is_some_and(|pet| pet.go_home_at_ms.is_some())
            || self
                .pet_zone_of(master_id)
                .and_then(|zone| self.zones.get(&zone))
                .and_then(|zone| zone.pets.get(&master_id))
                .is_some_and(|pet| pet.go_home_at_ms.is_some())
    }

    fn set_pet_fusion_waiting(
        &mut self,
        master_id: PlayerId,
        identity: ActorIdentity,
        session_id: u64,
    ) -> Result<WorldResponse, WorldError> {
        let master_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let master = self
            .zones
            .get(&master_zone)
            .and_then(|zone| zone.players.get(&master_id))
            .ok_or(WorldError::PlayerNotFound)?;
        if master.session_id != session_id {
            return Err(WorldError::PetUnavailable);
        }
        let pet_zone = self
            .pet_zone_of(master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        let pet = self
            .zones
            .get_mut(&pet_zone)
            .and_then(|zone| zone.pets.get_mut(&master_id))
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.identity != identity || pet.owner_session_id != session_id || !pet.combat.alive() {
            return Err(WorldError::PetUnavailable);
        }
        if pet.go_home_at_ms.is_some() {
            return Err(WorldError::PetGoingHome(master_id));
        }
        pet.status = PetStatus::Fusion;
        Ok(pet_status_response(pet, pet_zone, PetStatus::Fusion))
    }

    fn change_pet_status(
        &mut self,
        master_id: PlayerId,
        status: PetStatus,
    ) -> Result<WorldResponse, WorldError> {
        if !status.is_world_present() && status != PetStatus::GoHome {
            return Err(WorldError::PetStatusUnsupported(status));
        }
        let master_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let Some(pet_zone) = self.pet_zone_of(master_id) else {
            return self.change_detached_pet_status(master_id, master_zone, status);
        };

        if status.is_world_present() && pet_zone != master_zone {
            return self.return_pet_to_master(master_id, pet_zone, master_zone, status);
        }

        let zone = self
            .zones
            .get_mut(&pet_zone)
            .ok_or(WorldError::ZoneNotFound)?;
        let had_recharge = zone
            .pets
            .get(&master_id)
            .is_some_and(|pet| pet.recharge.is_some());
        let pet = zone.change_pet_status(master_id, status, self.now_ms)?;
        let mut response = pet_status_response(&pet, pet_zone, status);
        if had_recharge && pet.recharge.is_none() {
            response.updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PetRechargeStopped {
                    pet_id: pet.id,
                    zone: pet_zone,
                },
            });
        }
        Ok(response)
    }

    fn change_detached_pet_status(
        &mut self,
        master_id: PlayerId,
        master_zone: ZoneKey,
        status: PetStatus,
    ) -> Result<WorldResponse, WorldError> {
        let mut pet = self
            .detached_pets
            .remove(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.status == PetStatus::Fusion {
            self.detached_pets.insert(master_id, pet);
            return Err(WorldError::PetUnavailable);
        }
        if pet.go_home_at_ms.is_some() {
            self.detached_pets.insert(master_id, pet);
            return Err(WorldError::PetGoingHome(master_id));
        }
        if status == PetStatus::GoHome {
            pet.status = status;
            let response = pet_status_response(&pet, master_zone, status);
            self.detached_pets.insert(master_id, pet);
            return Ok(response);
        }

        let original_pet = pet.clone();
        let master = &self.zones[&master_zone].players[&master_id];
        prepare_pet_near_master(&mut pet, master.position, status);
        pet.targeting.flag = master.targeting.flag;
        pet.targeting.pk_type = master.targeting.pk_type;
        let join_result = {
            let target = self
                .zones
                .get_mut(&master_zone)
                .ok_or(WorldError::ZoneNotFound)?;
            target.join_pet(pet.clone()).map(|()| target.recipients())
        };
        let recipients = match join_result {
            Ok(recipients) => recipients,
            Err(error) => {
                self.detached_pets.insert(master_id, original_pet);
                return Err(error);
            }
        };
        let mut updates = vec![pet_joined_update(&pet, master_zone, recipients.clone())];
        if let Some(minion) = &pet.egg_minion {
            updates.push(egg_minion_spawn_update(
                pet.id,
                minion,
                master_zone,
                recipients,
            ));
        }
        updates.push(pet_status_update(&pet, master_zone, status));
        Ok(WorldResponse {
            updates,
            location: Some(master_zone),
            map_items: Vec::new(),
        })
    }

    fn return_pet_to_master(
        &mut self,
        master_id: PlayerId,
        pet_zone: ZoneKey,
        master_zone: ZoneKey,
        status: PetStatus,
    ) -> Result<WorldResponse, WorldError> {
        let (mut pet, old_recipients) = {
            let old_zone = self
                .zones
                .get_mut(&pet_zone)
                .ok_or(WorldError::ZoneNotFound)?;
            let pet = old_zone
                .leave_pet(master_id)
                .ok_or(WorldError::PetNotFound(master_id))?;
            (pet, old_zone.recipients())
        };
        if pet.go_home_at_ms.is_some() {
            self.restore_pet_to_zone(pet_zone, pet);
            return Err(WorldError::PetGoingHome(master_id));
        }

        let original_pet = pet.clone();
        let master = &self.zones[&master_zone].players[&master_id];
        prepare_pet_near_master(&mut pet, master.position, status);
        pet.targeting.flag = master.targeting.flag;
        pet.targeting.pk_type = master.targeting.pk_type;
        let join_result = {
            let target = self
                .zones
                .get_mut(&master_zone)
                .ok_or(WorldError::ZoneNotFound)?;
            target.join_pet(pet.clone()).map(|()| target.recipients())
        };
        let recipients = match join_result {
            Ok(recipients) => recipients,
            Err(error) => {
                self.restore_pet_to_zone(pet_zone, original_pet);
                return Err(error);
            }
        };
        let mut updates = Vec::new();
        if pet.egg_minion.is_some() {
            updates.push(egg_minion_left_update(
                pet.id,
                pet_zone,
                old_recipients.clone(),
            ));
        }
        updates.push(WorldUpdate {
            recipients: old_recipients,
            event: WorldEvent::PetLeft {
                master_id,
                pet_id: pet.id,
                zone: pet_zone,
                actor: pet.actor_context(pet_zone),
            },
        });
        updates.push(pet_joined_update(&pet, master_zone, recipients.clone()));
        if let Some(minion) = &pet.egg_minion {
            updates.push(egg_minion_spawn_update(
                pet.id,
                minion,
                master_zone,
                recipients,
            ));
        }
        updates.push(pet_status_update(&pet, master_zone, status));
        Ok(WorldResponse {
            updates,
            location: Some(master_zone),
            map_items: Vec::new(),
        })
    }

    fn restore_pet_to_zone(&mut self, zone_key: ZoneKey, pet: WorldPet) {
        self.zones
            .get_mut(&zone_key)
            .expect("pet source zone existed")
            .join_home_pet(pet)
            .expect("pet source rollback must succeed");
    }

    fn sync_pet(
        &mut self,
        master_id: PlayerId,
        sync: WorldPetSync,
    ) -> Result<WorldResponse, WorldError> {
        let player_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let Some(zone_key) = self.pet_zone_of(master_id) else {
            sync.combat.validate().map_err(WorldError::Combat)?;
            let pet = self
                .detached_pets
                .get_mut(&master_id)
                .ok_or(WorldError::PetNotFound(master_id))?;
            pet.sync_from(sync, self.now_ms)?;
            pet.combat_version = pet.combat_version.wrapping_add(1);
            return Ok(WorldResponse {
                updates: vec![pet_state_observed_update(pet, player_zone)],
                location: Some(player_zone),
                ..WorldResponse::default()
            });
        };
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let had_shield = zone
            .pets
            .get(&master_id)
            .is_some_and(|pet| pet.shield_until_ms.is_some());
        let had_recharge = zone
            .pets
            .get(&master_id)
            .is_some_and(|pet| pet.recharge.is_some());
        let had_monkey = zone
            .pets
            .get(&master_id)
            .is_some_and(|pet| pet.monkey_until_ms.is_some());
        let had_egg = zone
            .pets
            .get(&master_id)
            .is_some_and(|pet| pet.egg_minion.is_some());
        let pet = zone.sync_pet(master_id, sync, self.now_ms)?;
        let appearance = pet.transformation_parts(self.now_ms);
        let event = if pet.is_monkey(self.now_ms) {
            pet.transformation_event(zone_key, self.now_ms)
        } else {
            WorldEvent::PetAppearanceChanged {
                master_id,
                pet_id: pet.id,
                zone: zone_key,
                head: appearance[0],
                body: appearance[1],
                leg: appearance[2],
            }
        };
        let mut updates = vec![WorldUpdate {
            recipients: zone.recipients(),
            event,
        }];
        let observed = {
            let current = zone.pets.get_mut(&master_id).expect("synced pet exists");
            current.combat_version = current.combat_version.wrapping_add(1);
            pet_state_observed_update(current, zone_key)
        };
        updates.push(observed);
        if had_shield && pet.shield_until_ms.is_none() {
            updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::EffectRemoved {
                    player_id: pet.id,
                    zone: zone_key,
                    effect_id: 33,
                },
            });
        }
        if had_recharge && pet.recharge.is_none() {
            updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PetRechargeStopped {
                    pet_id: pet.id,
                    zone: zone_key,
                },
            });
        }
        if had_monkey && pet.monkey_until_ms.is_none() {
            updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::MonkeyReverted {
                    player_id: pet.id,
                    zone: zone_key,
                    selected_skill_id: pet.selected_skill_id(),
                    monkey_skill_id: pet.skill_at(3).map(|skill| skill.spec.skill_id),
                    head: appearance[0],
                    body: appearance[1],
                    leg: appearance[2],
                },
            });
        }
        if had_egg && pet.egg_minion.is_none() {
            updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::EggMinionDied {
                    owner_id: pet.id,
                    zone: zone_key,
                },
            });
        }
        Ok(WorldResponse {
            updates,
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn leave_player_session(
        &mut self,
        player_id: PlayerId,
        session_id: u64,
    ) -> Result<WorldResponse, WorldError> {
        let Some(key) = self.location_of(player_id) else {
            return Ok(WorldResponse::default());
        };
        let zone = self.zones.get(&key).ok_or(WorldError::ZoneNotFound)?;
        let current = zone
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if current.session_id != session_id {
            return Ok(WorldResponse::default());
        }
        self.leave_player(player_id)
    }

    fn leave_player(&mut self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let key = self
            .player_locations
            .remove(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        self.detached_pets.remove(&player_id);
        let remote_pet_key = self
            .pet_zone_of(player_id)
            .filter(|pet_key| *pet_key != key);
        let remote_pet = remote_pet_key.and_then(|pet_key| {
            let zone = self.zones.get_mut(&pet_key)?;
            let pet = zone.leave_pet(player_id)?;
            Some((pet_key, pet, zone.recipients()))
        });
        let remote_companion_key = self
            .companion_zone_of(player_id)
            .filter(|companion_key| *companion_key != key);
        let remote_companion = remote_companion_key.and_then(|companion_key| {
            let zone = self.zones.get_mut(&companion_key)?;
            let companion = zone.leave_companion(player_id)?;
            Some((companion_key, companion, zone.recipients()))
        });
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let held_by = zone
            .players
            .get(&player_id)
            .and_then(|player| player.held_by);
        let pet_held_by = zone.pets.get(&player_id).and_then(|pet| pet.held_by);
        let mut updates = zone.release_holds_by(player_id);
        for caster_id in held_by.into_iter().chain(pet_held_by) {
            updates.extend(zone.release_holds_by(caster_id));
        }
        let pet = zone.leave_pet(player_id);
        let companion = zone.leave_companion(player_id);
        let player = zone.leave(player_id)?;
        let recipients = zone.recipients();
        updates.push(WorldUpdate {
            recipients: recipients.clone(),
            event: WorldEvent::PlayerLeft {
                player_id,
                zone: key,
                actor: player.actor_context(key),
            },
        });
        if player.egg_minion.is_some() {
            updates.push(egg_minion_left_update(player_id, key, recipients.clone()));
        }
        if let Some((pet_key, pet, pet_recipients)) = remote_pet {
            if pet.egg_minion.is_some() {
                updates.push(egg_minion_left_update(
                    pet.id,
                    pet_key,
                    pet_recipients.clone(),
                ));
            }
            updates.push(WorldUpdate {
                recipients: pet_recipients,
                event: WorldEvent::PetLeft {
                    master_id: player_id,
                    pet_id: pet.id,
                    zone: pet_key,
                    actor: pet.actor_context(pet_key),
                },
            });
        }
        if let Some((companion_key, companion, companion_recipients)) = remote_companion {
            updates.push(WorldUpdate {
                recipients: companion_recipients,
                event: WorldEvent::CompanionLeft {
                    master_id: player_id,
                    companion_id: companion.id,
                    zone: companion_key,
                },
            });
        }
        if let Some(pet) = pet {
            if pet.egg_minion.is_some() {
                updates.push(egg_minion_left_update(pet.id, key, recipients.clone()));
            }
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PetLeft {
                    master_id: player_id,
                    pet_id: pet.id,
                    zone: key,
                    actor: pet.actor_context(key),
                },
            });
        }
        if let Some(companion) = companion {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::CompanionLeft {
                    master_id: player_id,
                    companion_id: companion.id,
                    zone: key,
                },
            });
        }
        Ok(WorldResponse {
            updates,
            location: None,
            map_items: Vec::new(),
        })
    }

    fn move_player(
        &mut self,
        player_id: PlayerId,
        position: Position,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let player = zone
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if !player.combat.alive() {
            return Err(WorldError::PlayerDead(player_id));
        }
        if player.is_blinded(self.now_ms) {
            return Err(WorldError::PlayerStunned);
        }
        zone.move_player(player_id, position)?;
        let companion_move = zone.companions.get_mut(&player_id).and_then(|companion| {
            companion
                .follow_master(position)
                .then_some((companion.id, companion.position))
        });
        let recipients = zone.recipients();
        let mut updates = Vec::with_capacity(usize::from(companion_move.is_some()) + 1);
        if let Some((companion_id, companion_position)) = companion_move {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::CompanionMoved {
                    master_id: player_id,
                    companion_id,
                    zone: key,
                    position: companion_position,
                },
            });
        }
        updates.push(WorldUpdate {
            recipients,
            event: WorldEvent::PlayerMoved {
                player_id,
                zone: key,
                position,
            },
        });
        Ok(WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn select_skill(
        &mut self,
        player_id: PlayerId,
        template_id: SkillTemplateId,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let player = zone
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if !player.skills.contains_key(&template_id) {
            return Err(WorldError::SkillNotLearned(template_id));
        }
        player.bind_selected_skill(template_id);
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: vec![player_id],
                event: WorldEvent::SkillSelected {
                    player_id,
                    template_id,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn learn_player_skill(
        &mut self,
        player_id: PlayerId,
        skill: ActiveSkill,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let player = zone
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.learn_skill(skill);
        Ok(WorldResponse {
            updates: Vec::new(),
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn update_player_combat(
        &mut self,
        player_id: PlayerId,
        combat: CombatStats,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let died = !combat.alive();
        zone.update_player_combat(player_id, combat)?;
        Ok(WorldResponse {
            updates: if died {
                zone.update_skill_effects(self.now_ms)
            } else {
                Vec::new()
            },
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn force_player_death(&mut self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let (damage, combat_version, session_id) = {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            let damage = player.combat.hp.max(0);
            player.combat.hp = 0;
            player.combat_version = player.combat_version.wrapping_add(1);
            (damage, player.combat_version, player.session_id)
        };
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerDamaged {
                    attacker_id: None,
                    skill_id: None,
                    source_mob_index: None,
                    target_id: player_id,
                    zone: key,
                    damage,
                    hp_remaining: 0,
                    attacker_mp: None,
                    critical: false,
                    died: true,
                    combat_version,
                    session_id,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn update_player_technique(
        &mut self,
        player_id: PlayerId,
        technique: TechniqueBonuses,
        core: TechniqueCore,
        activation_sets: ActivationSetBonuses,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let player = self
            .zones
            .get_mut(&key)
            .ok_or(WorldError::ZoneNotFound)?
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.technique = technique;
        player.technique_core = core;
        player.activation_sets = activation_sets;
        Ok(WorldResponse {
            updates: Vec::new(),
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn update_player_combat_state(
        &mut self,
        player_id: PlayerId,
        effects: PlayerCombatEffects,
        stamina: i16,
    ) -> Result<WorldResponse, WorldError> {
        if stamina < 0 {
            return Err(WorldError::InvalidStamina);
        }
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let player = self
            .zones
            .get_mut(&key)
            .ok_or(WorldError::ZoneNotFound)?
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.effects = effects;
        player.stamina = stamina;
        Ok(WorldResponse {
            updates: Vec::new(),
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn update_player_targeting(
        &mut self,
        player_id: PlayerId,
        pk_type: i8,
        flag: i8,
        kill_target: Option<PlayerId>,
        pvp_opponents: Vec<PlayerId>,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let player =
            zone.update_player_targeting(player_id, pk_type, flag, kill_target, pvp_opponents)?;
        if let Some(pet) = zone.pets.get_mut(&player_id) {
            pet.targeting.pk_type = player.targeting.pk_type;
            pet.targeting.flag = player.targeting.flag;
            pet.targeting.kill_target = player.targeting.kill_target;
            pet.targeting
                .pvp_opponents
                .clone_from(&player.targeting.pvp_opponents);
        }
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerPkChanged {
                    player_id,
                    zone: key,
                    pk_type,
                    flag,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn update_player_flag(
        &mut self,
        player_id: PlayerId,
        flag: i8,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let pet_id = zone.update_player_flag(player_id, flag)?;
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerFlagChanged {
                    player_id,
                    pet_id,
                    zone: key,
                    flag,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn inspect_player_targeting(&self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let player = self
            .zones
            .get(&key)
            .ok_or(WorldError::ZoneNotFound)?
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: Vec::new(),
                event: WorldEvent::PlayerPkChanged {
                    player_id,
                    zone: key,
                    pk_type: player.targeting.pk_type,
                    flag: player.targeting.flag,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn set_temporary_enemy(
        &mut self,
        victim_id: PlayerId,
        attacker_id: PlayerId,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(victim_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.location_of(attacker_id) != Some(key) && attacker_id.0 >= 0 {
            return Err(WorldError::TargetNotInZone);
        }
        self.zones
            .get_mut(&key)
            .ok_or(WorldError::ZoneNotFound)?
            .set_temporary_enemy(victim_id, attacker_id)?;
        Ok(WorldResponse {
            updates: Vec::new(),
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    pub(crate) fn apply_player_combat_state_update(
        &mut self,
        player_id: PlayerId,
        update: PlayerCombatStateUpdate,
    ) -> Result<(), WorldError> {
        let location = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self
            .zones
            .get_mut(&location)
            .ok_or(WorldError::ZoneNotFound)?;
        let player = zone
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.effects = update.effects;
        player.stamina = update.stamina;
        player.technique = update.technique;
        player.technique_core = update.core;
        player.activation_sets = update.activation_sets;
        Ok(())
    }

    fn execute_skill_not_focus(
        &mut self,
        player_id: PlayerId,
        template_id: SkillTemplateId,
        status: i8,
        target_id: Option<PlayerId>,
        aim: Option<SpecialSkillAim>,
    ) -> Result<WorldResponse, WorldError> {
        if !matches!(template_id.0, 6 | 7 | 12 | 13 | 14 | 19 | 21 | 24..=26) {
            return Err(WorldError::SkillRequiresSpecialHandling(template_id));
        }
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;

        let (
            mana_cost,
            skill_id,
            skill_point,
            caster_pos,
            caster_attack,
            caster_max_hp,
            damage,
            critical,
        ) = {
            let player = zone
                .players
                .get(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if player.is_blinded(now_ms) {
                return Err(WorldError::PlayerStunned);
            }
            player.ensure_attack_stamina()?;
            let skill = player.skill_for_use(template_id)?;
            if template_id.0 == 21 && skill.spec.skill_type != 3 {
                return Err(WorldError::SkillCannotAttack {
                    template_id,
                    skill_type: skill.spec.skill_type,
                });
            }
            let mana_cost =
                ensure_player_skill_ready(player, skill, now_ms).map_err(WorldError::Combat)?;
            let critical = player_attack_critical(player, now_ms, player_id.0, 0);
            let raw_dmg = calculate_java_damage(
                player.combat.attack,
                skill.spec.damage_percent,
                critical,
                deterministic_variance(now_ms, player_id.0, i64::from(template_id.0)),
            )?;
            let damage =
                apply_outgoing_technique_damage(player, template_id, raw_dmg, critical, now_ms);
            (
                mana_cost,
                skill.spec.skill_id,
                skill.spec.point,
                player.position,
                player.combat.attack,
                player.combat.max_hp,
                damage,
                critical,
            )
        };
        let caster_hp = zone.players.get(&player_id).map_or(0, |p| p.combat.hp);
        let caster_revive_protected = zone.players[&player_id].revive_protected_at(now_ms);

        if template_id.0 == 7 {
            let heal_target_id = target_id.unwrap_or(player_id);
            let target = zone
                .players
                .get(&heal_target_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if heal_target_id != player_id {
                if !within_range(caster_pos, target.position, 300) {
                    return Err(WorldError::TargetOutOfRange);
                }
                let caster = zone
                    .players
                    .get(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                if !caster.targeting.can_support_player(
                    player_id,
                    heal_target_id,
                    &target.targeting,
                ) {
                    return Err(WorldError::PlayerTargetNotAllowed(heal_target_id));
                }
            }
        }

        if template_id.0 == 14 {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if let Some(started_at_ms) = player.prepare_bomb_at_ms {
                let elapsed_ms = now_ms.saturating_sub(started_at_ms);
                if elapsed_ms <= 10_000 {
                    if elapsed_ms < 2_000 {
                        return Err(WorldError::SkillCharging);
                    }
                    player.prepare_bomb_at_ms = None;
                } else {
                    player.prepare_bomb_at_ms = Some(now_ms);
                }
            } else {
                player.prepare_bomb_at_ms = Some(now_ms);
            }
            if player.prepare_bomb_at_ms.is_some() {
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::BombPrepared {
                            player_id,
                            skill_id,
                            zone: key,
                            duration_ms: 2000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            }
        }

        let mut special_skill_dir = None;
        let mut special_skill_target = None;
        let mut special_skill_type_item = 0;
        if matches!(template_id.0, 24..=26) {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if status == 20 {
                if player
                    .prepare_special_skill_at_ms
                    .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) <= 10_000)
                {
                    return Err(WorldError::SkillCharging);
                }
                let dir = aim.map_or(1, |value| if value.dir < 0 { -1 } else { 1 });
                player.prepare_special_skill_at_ms = Some(now_ms);
                player.special_skill_template_id = Some(template_id);
                player.special_skill_dir = Some(dir);
                player.special_skill_target = aim.and_then(|value| {
                    (value.x >= 0 && value.y >= 0).then_some(Position {
                        x: value.x,
                        y: value.y,
                    })
                });
                player.special_skill_type_item = if player.effects.rice_cooker() { 2 } else { 0 };
                let type_item = player.special_skill_type_item;
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients: zone.recipients(),
                        event: WorldEvent::SpecialSkillCharged {
                            player_id,
                            template_id,
                            zone: key,
                            dir,
                            time_gong_ms: 2_000,
                            type_item,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            }
            let ready = status == 21
                && player.special_skill_template_id == Some(template_id)
                && player
                    .prepare_special_skill_at_ms
                    .is_some_and(|started_at_ms| {
                        (2_000..=10_000).contains(&now_ms.saturating_sub(started_at_ms))
                    });
            if !ready {
                return Err(WorldError::SkillCharging);
            }
            special_skill_dir = player.special_skill_dir.take();
            special_skill_target = player.special_skill_target.take();
            special_skill_type_item = std::mem::take(&mut player.special_skill_type_item);
            player.prepare_special_skill_at_ms = None;
            player.special_skill_template_id = None;
        }

        let intrinsic_attack_before_use = zone
            .players
            .get(&player_id)
            .map_or(0, |player| player.next_intrinsic_attack_percent);
        let caster_mp = {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            player.commit_skill_use(template_id, now_ms, mana_cost)?;
            player.invisibility.record_skill_attack(template_id, now_ms);
            player.combat.mp
        };

        let recipients = zone.recipients();

        match template_id.0 {
            6 => {
                let caster = zone
                    .players
                    .get(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                let targeting = caster.targeting.clone();
                let stun_range = 120 + i32::from(skill_point) * 30;
                let base_duration_ms = (u64::from(skill_point) + 2) * 1_000;
                let duration_bonus =
                    u64::try_from(caster.activation_sets.solar_flare_duration_percent.max(0))
                        .unwrap_or_default();
                let stun_duration_ms = base_duration_ms
                    .saturating_add(base_duration_ms.saturating_mul(duration_bonus) / 100);
                let stun_deadline = now_ms.saturating_add(stun_duration_ms);
                let humanoids_enabled =
                    zone.map_type != 1 && !nro_domain::is_home_map(key.map_id);
                let mut affected_players = Vec::new();
                if humanoids_enabled {
                    for target in &zone.humanoid_order {
                        match *target {
                            HumanoidKey::Player(other_id) => {
                                let Some(other) = zone.players.get_mut(&other_id) else {
                                    continue;
                                };
                                if other_id != player_id
                                    && other.combat.alive()
                                    && !caster_revive_protected
                                    && !other.revive_protected_at(now_ms)
                                    && !other.activation_sets.solar_flare_immune
                                    && targeting.can_attack_player(
                                        player_id,
                                        other_id,
                                        &other.targeting,
                                    )
                                    && java_boss_within_attack_range(
                                        caster_pos,
                                        other.position,
                                        stun_range,
                                    )
                                {
                                    other.blinded_until_ms = Some(stun_deadline);
                                    affected_players.push(other_id);
                                }
                            }
                            HumanoidKey::Pet(master_id) => {
                                let Some(pet) = zone.pets.get_mut(&master_id) else {
                                    continue;
                                };
                                if pet.combat.alive()
                                    && !caster_revive_protected
                                    && !pet.revive_protected_at(now_ms)
                                    && !pet.activation_sets.solar_flare_immune
                                    && targeting.can_attack_player(
                                        player_id,
                                        pet.id,
                                        &pet.targeting,
                                    )
                                    && java_boss_within_attack_range(
                                        caster_pos,
                                        pet.position,
                                        stun_range,
                                    )
                                {
                                    pet.blinded_until_ms = Some(stun_deadline);
                                    affected_players.push(pet.id);
                                }
                            }
                            HumanoidKey::Boss(boss_id) => {
                                let Some(boss) = zone.bosses.get_mut(&boss_id) else {
                                    continue;
                                };
                                if boss.alive
                                    && boss.state != BossState::Waiting
                                    && java_boss_within_attack_range(
                                        caster_pos,
                                        boss.position,
                                        stun_range,
                                    )
                                {
                                    boss.blinded_until_ms = Some(stun_deadline);
                                    affected_players.push(PlayerId(i64::from(boss.id)));
                                }
                            }
                        }
                    }
                }
                let mut affected_mobs = Vec::new();
                for mob in &zone.mobs {
                    if java_boss_within_attack_range(caster_pos, mob.position, stun_range) {
                        affected_mobs.push(mob.index);
                        let ai = zone.mob_ai.entry(mob.index).or_default();
                        ai.blinded_until_ms = Some(stun_deadline);
                        ai.blind_caster_id = Some(player_id);
                    }
                }
                let effect_targets = affected_players.clone();
                let event = WorldEvent::SolarFlare {
                    caster_id: player_id,
                    skill_id,
                    duration_ms: stun_duration_ms,
                    zone: key,
                    affected_players,
                    affected_mobs,
                };
                let caster_version = zone.players.get_mut(&player_id).map_or(1, |p| {
                    p.combat_version = p.combat_version.wrapping_add(1);
                    p.combat_version
                });
                let caster_session_id = zone.players.get(&player_id).map_or(0, |p| p.session_id);
                let vitals_event = WorldEvent::PlayerSkillPointsChanged {
                    player_id,
                    zone: key,
                    hp: Some(caster_hp),
                    mp: Some(caster_mp),
                    combat_version: caster_version,
                    session_id: caster_session_id,
                };
                let mut updates = Vec::new();
                let victim_chats = ["Mắt của ta", "Chói mắt quá", "Đui mắt rồi", "Mù mắt rồi"];
                for target_id in effect_targets {
                    let text = victim_chats[self
                        .random
                        .index(victim_chats.len())
                        .expect("nonempty victim chats")];
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::ActorChat {
                            actor_id: target_id,
                            zone: key,
                            text: text.to_owned(),
                        },
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectApplied {
                            caster_id: target_id,
                            player_id: target_id,
                            zone: key,
                            effect_id: 40,
                            duration_ms: stun_duration_ms,
                        },
                    });
                }
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event,
                });
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: vitals_event,
                });
                Ok(WorldResponse {
                    updates,
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            7 => {
                let heal_target_id = target_id.unwrap_or(player_id);
                let heal_percent = (i64::from(skill_point) + 9) * 5;
                let caster_targeting = zone
                    .players
                    .get(&player_id)
                    .map(|p| p.targeting.clone())
                    .ok_or(WorldError::PlayerNotFound)?;
                let mut targets_to_heal = vec![heal_target_id];
                if skill_point > 1 {
                    for (&other_id, other_player) in &zone.players {
                        if other_id != player_id
                            && other_id != heal_target_id
                            && within_range(caster_pos, other_player.position, 300)
                            && caster_targeting.can_support_player(
                                player_id,
                                other_id,
                                &other_player.targeting,
                            )
                        {
                            targets_to_heal.push(other_id);
                        }
                    }
                }

                let mut updates = Vec::new();
                let mut observed_ids = targets_to_heal.clone();
                for tid in targets_to_heal {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::PlayerHealAnimation {
                            caster_id: player_id,
                            skill_id,
                            target_id: tid,
                            zone: key,
                        },
                    });
                    let target = zone
                        .players
                        .get_mut(&tid)
                        .ok_or(WorldError::PlayerNotFound)?;
                    let heal_hp = (target.combat.max_hp.saturating_mul(heal_percent) / 100).max(1);
                    let heal_mp = (target.combat.max_mp.saturating_mul(heal_percent) / 100).max(1);
                    let was_dead = !target.combat.alive();
                    if was_dead {
                        target.combat.hp = heal_hp;
                        target.combat.mp = heal_mp;
                        target.last_revived_at_ms = Some(now_ms);
                        target.combat_version = target.combat_version.wrapping_add(1);
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::PlayerRevived {
                                player_id: tid,
                                zone: key,
                                hp: heal_hp,
                                mp: heal_mp,
                                position: target.position,
                                combat_version: target.combat_version,
                            },
                        });
                    } else {
                        target.combat.hp = target
                            .combat
                            .hp
                            .saturating_add(heal_hp)
                            .min(target.combat.max_hp);
                        target.combat.mp = target
                            .combat
                            .mp
                            .saturating_add(heal_mp)
                            .min(target.combat.max_mp);
                        target.combat_version = target.combat_version.wrapping_add(1);
                    }
                    let target_session_id = target.session_id;
                    updates.push(WorldUpdate {
                        recipients: vec![tid],
                        event: WorldEvent::PlayerVitalsChanged {
                            player_id: tid,
                            zone: key,
                            hp: Some(target.combat.hp),
                            mp: Some(target.combat.mp),
                            combat_version: target.combat_version,
                            session_id: target_session_id,
                        },
                    });
                }

                let caster = zone
                    .players
                    .get_mut(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                let caster_heal = (caster.combat.max_hp.saturating_mul(heal_percent) / 100).max(1);
                caster.combat.hp = caster
                    .combat
                    .hp
                    .saturating_add(caster_heal)
                    .min(caster.combat.max_hp);
                caster.combat_version = caster.combat_version.wrapping_add(1);
                let caster_session_id = caster.session_id;
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::PlayerVitalsChanged {
                        player_id,
                        zone: key,
                        hp: Some(caster.combat.hp),
                        mp: Some(caster.combat.mp),
                        combat_version: caster.combat_version,
                        session_id: caster_session_id,
                    },
                });

                if !observed_ids.contains(&player_id) {
                    observed_ids.push(player_id);
                }
                for observed_id in observed_ids {
                    let observed = zone
                        .players
                        .get(&observed_id)
                        .ok_or(WorldError::PlayerNotFound)?;
                    updates.push(WorldUpdate {
                        recipients: recipients
                            .iter()
                            .copied()
                            .filter(|id| *id != observed_id)
                            .collect(),
                        event: WorldEvent::PlayerHpObserved {
                            player_id: observed_id,
                            zone: key,
                            hp: observed.combat.hp,
                            max_hp: observed.combat.max_hp,
                        },
                    });
                }

                Ok(WorldResponse {
                    updates,
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            12 => {
                let caster = zone
                    .players
                    .get_mut(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                let replacing_egg = caster.egg_minion.is_some();
                const MINION_TEMPLATES: [i16; 7] = [8, 11, 32, 25, 43, 49, 50];
                let minion_template =
                    MINION_TEMPLATES[(skill_point.saturating_sub(1) as usize).min(6)];
                let minion_hp = java_egg_minion_stat(caster_max_hp, skill_point).max(1);
                let egg_bonus = caster.activation_sets.skill_damage_percent(template_id);
                let minion_damage = java_egg_minion_damage(caster_attack, skill_point, egg_bonus);
                let duration_ms = (u64::from(skill_point) + 5) * 20_000;
                let expires_at_ms = if caster.activation_sets.immortal_egg_minion {
                    None
                } else {
                    Some(now_ms.saturating_add(duration_ms))
                };

                caster.egg_minion = Some(WorldEggMinion {
                    template_id: minion_template,
                    hp: minion_hp,
                    max_hp: minion_hp,
                    damage: minion_damage,
                    expires_at_ms,
                });
                caster.combat_version = caster.combat_version.wrapping_add(1);
                let caster_version = caster.combat_version;
                let caster_session_id = caster.session_id;

                let mut updates = vec![WorldUpdate {
                    recipients: recipients
                        .iter()
                        .copied()
                        .filter(|recipient| *recipient != player_id)
                        .collect(),
                    event: WorldEvent::SkillActivated {
                        player_id,
                        skill_id,
                        zone: key,
                    },
                }];
                if replacing_egg {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EggMinionDied {
                            owner_id: player_id,
                            zone: key,
                        },
                    });
                }
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EggMinionSpawned {
                        owner_id: player_id,
                        zone: key,
                        template_id: minion_template,
                        hp: minion_hp,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::PlayerVitalsChanged {
                        player_id,
                        zone: key,
                        hp: Some(caster_hp),
                        mp: Some(caster_mp),
                        combat_version: caster_version,
                        session_id: caster_session_id,
                    },
                });
                Ok(WorldResponse {
                    updates,
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            13 => {
                let caster = zone
                    .players
                    .get_mut(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                caster.monkey_prepare_until_ms = Some(now_ms.saturating_add(1_500));
                if caster.selected_skill != Some(template_id) {
                    caster.bind_selected_skill(template_id);
                }

                Ok(WorldResponse {
                    updates: vec![
                        WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::MonkeyPreparing {
                                player_id,
                                skill_id,
                                zone: key,
                            },
                        },
                        WorldUpdate {
                            recipients: vec![player_id],
                            event: WorldEvent::PlayerVitalsChanged {
                                player_id,
                                zone: key,
                                hp: Some(caster_hp),
                                mp: Some(caster_mp),
                                combat_version: caster.combat_version,
                                session_id: caster.session_id,
                            },
                        },
                    ],
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            14 => {
                let caster = zone
                    .players
                    .get(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                let range_bonus = i32::from(caster.activation_sets.self_destruct_range_bonus);
                let bomb_range = 400 + i32::from(skill_point) * 30 + range_bonus;
                let bomb_damage = add_percent_saturating(
                    apply_outgoing_technique_damage(
                        caster,
                        template_id,
                        caster_max_hp,
                        false,
                        now_ms,
                    ),
                    intrinsic_attack_before_use,
                );
                let is_monkey = caster.is_monkey(now_ms);

                if let Some(player) = zone.players.get_mut(&player_id) {
                    player.combat.hp = 0;
                    player.combat_version = player.combat_version.wrapping_add(1);
                }
                let caster_version = zone.players.get(&player_id).map_or(1, |p| p.combat_version);
                let caster_session_id = zone.players.get(&player_id).map_or(0, |p| p.session_id);
                let mut updates = Vec::new();
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PlayerDamaged {
                        attacker_id: Some(player_id),
                        skill_id: Some(skill_id),
                        source_mob_index: None,
                        target_id: player_id,
                        zone: key,
                        damage: bomb_damage,
                        hp_remaining: 0,
                        attacker_mp: Some(caster_mp),
                        critical: false,
                        died: true,
                        combat_version: caster_version,
                        session_id: caster_session_id,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::PlayerVitalsChanged {
                        player_id,
                        zone: key,
                        hp: Some(0),
                        mp: Some(caster_mp),
                        combat_version: caster_version,
                        session_id: caster_session_id,
                    },
                });

                let target_mob_indices: Vec<i16> = zone
                    .mobs
                    .iter()
                    .filter(|mob| mob.alive && within_range(caster_pos, mob.position, bomb_range))
                    .map(|mob| mob.index)
                    .collect();
                for mob_index in target_mob_indices {
                    let mob_info = zone
                        .mobs
                        .iter()
                        .find(|m| m.index == mob_index)
                        .map(|m| (m.level, m.max_hp, m.max_potential));
                    if let Ok((applied, hp_remaining, died, mob_template_id, mob_position)) = zone
                        .damage_mob_with_options(mob_index, bomb_damage, now_ms, player_id, true)
                    {
                        let (mob_level, mob_max_hp, mob_max_potential) =
                            mob_info.unwrap_or((1, bomb_damage, 500));
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::MobDamaged {
                                player_id,
                                skill_id,
                                zone: key,
                                mob_index,
                                mob_template_id,
                                mob_position,
                                mob_level,
                                mob_max_hp,
                                mob_max_potential,
                                damage: applied,
                                hp_remaining,
                                attacker_mp: caster_mp,
                                critical: false,
                                satellite_intelligent: false,
                                died,
                                drops: Vec::new(),
                            },
                        });
                    }
                }

                let caster_targeting = zone.players.get(&player_id).map(|p| p.targeting.clone());
                if let Some(targeting) = caster_targeting {
                    let target_players: Vec<PlayerId> = zone
                        .players
                        .iter()
                        .filter(|(target_id, target_player)| {
                            **target_id != player_id
                                && target_player.combat.alive()
                                && !caster_revive_protected
                                && !target_player.revive_protected_at(now_ms)
                                && targeting.can_attack_player(
                                    player_id,
                                    **target_id,
                                    &target_player.targeting,
                                )
                                && within_range(caster_pos, target_player.position, bomb_range)
                        })
                        .map(|(&target_id, _)| target_id)
                        .collect();
                    for target_id in target_players {
                        if let Some(target) = zone.players.get_mut(&target_id) {
                            if let Ok(result) = injure_world_player(
                                target,
                                bomb_damage,
                                false,
                                key.map_id,
                                0,
                                now_ms,
                                player_id.0,
                            ) {
                                target.targeting.temporary_enemies.insert(player_id);
                                updates.push(WorldUpdate {
                                    recipients: recipients.clone(),
                                    event: WorldEvent::PlayerDamaged {
                                        attacker_id: Some(player_id),
                                        skill_id: Some(skill_id),
                                        source_mob_index: None,
                                        target_id,
                                        zone: key,
                                        damage: result.damage,
                                        hp_remaining: result.hp_remaining,
                                        attacker_mp: None,
                                        critical: false,
                                        died: result.died,
                                        combat_version: target.combat_version,
                                        session_id: target.session_id,
                                    },
                                });
                            }
                        }
                    }
                }

                let boss_damage = if is_monkey {
                    bomb_damage / 3
                } else {
                    bomb_damage / 2
                };
                let target_boss_ids: Vec<i32> = zone
                    .bosses
                    .iter()
                    .filter(|(_, boss)| {
                        boss.alive
                            && boss.state != BossState::Waiting
                            && within_range(caster_pos, boss.position, bomb_range)
                    })
                    .map(|(&boss_id, _)| boss_id)
                    .collect();
                for b_id in target_boss_ids {
                    if let Some(boss) = zone.bosses.get_mut(&b_id) {
                        let net = if boss.defense <= 0 {
                            boss_damage
                        } else {
                            boss_damage.saturating_sub(boss.defense).max(1)
                        };
                        let net = boss.damage_after_immunity(net);
                        boss.hp = boss.hp.saturating_sub(net).max(0);
                        boss.recover_broly_after_damage(net, now_ms);
                        let died = boss.hp == 0;
                        if died {
                            mark_boss_dead(boss, now_ms);
                            boss.state = BossState::Dying;
                        }
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::BossDamaged {
                                player_id,
                                boss_id: b_id,
                                boss_name: boss.name.clone(),
                                skill_id,
                                zone: key,
                                boss_position: boss.position,
                                phase_index: boss.phase_index,
                                boss_max_hp: boss.max_hp,
                                damage: boss.reported_damage(net),
                                hp_remaining: boss.hp,
                                attacker_mp: caster_mp,
                                critical: false,
                                died,
                            },
                        });
                        if !died {
                            updates.push(WorldUpdate {
                                recipients: recipients.clone(),
                                event: WorldEvent::BossVitalsChanged {
                                    boss_id: b_id,
                                    zone: key,
                                    hp: boss.hp,
                                    max_hp: boss.max_hp,
                                },
                            });
                        }
                    }
                }

                Ok(WorldResponse {
                    updates,
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            19 => {
                let shield_duration_ms = (u64::from(skill_point) + 2) * 5_000;
                if let Some(player) = zone.players.get_mut(&player_id) {
                    player.shield_until_ms = Some(now_ms.saturating_add(shield_duration_ms));
                    player.shield_visual_active = true;
                }
                let caster_version = zone.players.get_mut(&player_id).map_or(1, |p| {
                    p.combat_version = p.combat_version.wrapping_add(1);
                    p.combat_version
                });
                let caster_session_id = zone.players.get(&player_id).map_or(0, |p| p.session_id);
                Ok(WorldResponse {
                    updates: vec![
                        WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EffectApplied {
                                caster_id: player_id,
                                player_id,
                                zone: key,
                                effect_id: 33,
                                duration_ms: shield_duration_ms,
                            },
                        },
                        WorldUpdate {
                            recipients: vec![player_id],
                            event: WorldEvent::PlayerSkillPointsChanged {
                                player_id,
                                zone: key,
                                hp: Some(caster_hp),
                                mp: Some(caster_mp),
                                combat_version: caster_version,
                                session_id: caster_session_id,
                            },
                        },
                    ],
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            21 => {
                let percent = u16::from(skill_point.saturating_add(3)) * 10;
                let duration_ms = 30_000;
                let deadline = now_ms.saturating_add(duration_ms);
                let caster_flag = zone.players[&player_id].targeting.flag;
                let offline = zone.map_type == 1 || nro_domain::is_home_map(key.map_id);
                let mut updates = Vec::new();
                for target in zone.players.values_mut() {
                    if !target.combat.alive()
                        || (offline && target.id != player_id)
                        || (!offline && target.targeting.flag != caster_flag)
                    {
                        continue;
                    }
                    if target.gender == Gender::Namek && !offline {
                        if target.revive_protected_at(now_ms)
                            || (caster_revive_protected && target.id != player_id)
                        {
                            continue;
                        }
                        target.combat.hp = target.combat.max_hp / 10;
                    } else {
                        apply_whistle_to_combat(
                            &mut target.combat,
                            &mut target.whistle_base_max_hp,
                            percent,
                        );
                        target.whistle_percent = percent;
                        target.whistle_until_ms = Some(deadline);
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EffectApplied {
                                caster_id: target.id,
                                player_id: target.id,
                                zone: key,
                                effect_id: 39,
                                duration_ms,
                            },
                        });
                        updates.push(WorldUpdate {
                            recipients: vec![target.id],
                            event: WorldEvent::WhistleStatsChanged {
                                player_id: target.id,
                                zone: key,
                                percent,
                                duration_ms,
                            },
                        });
                    }
                    target.combat_version = target.combat_version.wrapping_add(1);
                    updates.push(WorldUpdate {
                        recipients: vec![target.id],
                        event: WorldEvent::PlayerVitalsChanged {
                            player_id: target.id,
                            zone: key,
                            hp: Some(target.combat.hp),
                            mp: Some(target.combat.mp),
                            combat_version: target.combat_version,
                            session_id: target.session_id,
                        },
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients
                            .iter()
                            .copied()
                            .filter(|id| *id != target.id)
                            .collect(),
                        event: WorldEvent::PlayerHpObserved {
                            player_id: target.id,
                            zone: key,
                            hp: target.combat.hp,
                            max_hp: target.combat.max_hp,
                        },
                    });
                }
                for pet in zone.pets.values_mut() {
                    if offline || !pet.combat.alive() || pet.targeting.flag != caster_flag {
                        continue;
                    }
                    if pet.gender == 1 {
                        if pet.revive_protected_at(now_ms)
                            || (caster_revive_protected && pet.master_id != player_id)
                        {
                            continue;
                        }
                        pet.combat.hp = pet.combat.max_hp / 10;
                    } else {
                        apply_whistle_to_combat(
                            &mut pet.combat,
                            &mut pet.whistle_base_max_hp,
                            percent,
                        );
                        pet.whistle_percent = percent;
                        pet.whistle_until_ms = Some(deadline);
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EffectApplied {
                                caster_id: pet.id,
                                player_id: pet.id,
                                zone: key,
                                effect_id: 39,
                                duration_ms,
                            },
                        });
                    }
                    pet.combat_version = pet.combat_version.wrapping_add(1);
                    updates.push(WorldUpdate {
                        recipients: vec![pet.master_id],
                        event: WorldEvent::PetVitalsChanged {
                            master_id: pet.master_id,
                            zone: key,
                            hp: pet.combat.hp,
                            combat_version: pet.combat_version,
                        },
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::PlayerHpObserved {
                            player_id: pet.id,
                            zone: key,
                            hp: pet.combat.hp,
                            max_hp: pet.combat.max_hp,
                        },
                    });
                }
                Ok(WorldResponse {
                    updates,
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            26 => {
                let direction = special_skill_dir.unwrap_or(1);
                let range_by_point = [83_i32, 95, 107, 119, 130, 142, 154, 165, 177, 188];
                let range = range_by_point[usize::from(skill_point.saturating_sub(1)).min(9)];
                let origin = Position {
                    x: caster_pos
                        .x
                        .saturating_add(if direction < 0 { -24 } else { 24 }),
                    y: caster_pos.y,
                };
                let caster_targeting = zone.players[&player_id].targeting.clone();
                let max_targets = usize::from((skill_point / 2).max(1));
                let mut targets = Vec::new();
                let mut player_ids: Vec<_> = zone.players.keys().copied().collect();
                player_ids.sort_unstable();
                for target_id in player_ids {
                    let target = &zone.players[&target_id];
                    if target_id != player_id
                        && target.combat.alive()
                        && !caster_revive_protected
                        && !target.revive_protected_at(now_ms)
                        && caster_targeting.can_attack_player(
                            player_id,
                            target_id,
                            &target.targeting,
                        )
                        && within_range(origin, target.position, range)
                    {
                        targets.push(WorldSkillTarget::Player(target_id));
                    }
                    if targets.len() == max_targets {
                        break;
                    }
                }
                if targets.len() < max_targets {
                    let mut pet_ids: Vec<_> = zone.pets.keys().copied().collect();
                    pet_ids.sort_unstable();
                    for master_id in pet_ids {
                        let target = &zone.pets[&master_id];
                        if master_id != player_id
                            && target.combat.alive()
                            && !caster_revive_protected
                            && !target.revive_protected_at(now_ms)
                            && caster_targeting.can_attack_player(
                                player_id,
                                target.id,
                                &target.targeting,
                            )
                            && within_range(origin, target.position, range)
                        {
                            targets.push(WorldSkillTarget::Pet(master_id));
                        }
                        if targets.len() == max_targets {
                            break;
                        }
                    }
                }
                if targets.len() < max_targets {
                    let mut boss_ids: Vec<_> = zone.bosses.keys().copied().collect();
                    boss_ids.sort_unstable();
                    for boss_id in boss_ids {
                        let boss = &zone.bosses[&boss_id];
                        if boss.alive
                            && boss.state != BossState::Waiting
                            && within_range(origin, boss.position, range)
                        {
                            targets.push(WorldSkillTarget::Boss(boss_id));
                        }
                        if targets.len() == max_targets {
                            break;
                        }
                    }
                }
                if targets.len() < max_targets {
                    for mob in &zone.mobs {
                        if mob.alive && within_range(origin, mob.position, range) {
                            targets.push(WorldSkillTarget::Mob(mob.index));
                        }
                        if targets.len() == max_targets {
                            break;
                        }
                    }
                }
                let type_item = special_skill_type_item;
                let multiplier = if type_item == 0 { 1 } else { 2 };
                let caster = zone
                    .players
                    .get_mut(&player_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                caster.pending_mafuba = Some(PendingMafuba {
                    finish_at_ms: now_ms.saturating_add(3_500),
                    direction,
                    targets: targets.clone(),
                    damage: caster_max_hp
                        .saturating_mul(i64::from(skill_point))
                        .saturating_mul(multiplier)
                        / 100,
                    skill_id,
                    type_item,
                });
                caster.combat_version = caster.combat_version.wrapping_add(1);
                let caster_version = caster.combat_version;
                let caster_session_id = caster.session_id;
                Ok(WorldResponse {
                    updates: vec![
                        WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::SpecialSkillFired {
                                player_id,
                                template_id,
                                zone: key,
                                x: caster_pos.x.saturating_add(if direction < 0 {
                                    -50
                                } else {
                                    50
                                }),
                                y: caster_pos.y,
                                dir: direction,
                                duration_ms: 5_000,
                                range: i16::try_from(range).unwrap_or(i16::MAX),
                                type_item,
                                targets,
                            },
                        },
                        WorldUpdate {
                            recipients: vec![player_id],
                            event: WorldEvent::PlayerVitalsChanged {
                                player_id,
                                zone: key,
                                hp: Some(caster_hp),
                                mp: Some(caster_mp),
                                combat_version: caster_version,
                                session_id: caster_session_id,
                            },
                        },
                    ],
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            24..=25 => {
                let aim_dir = special_skill_dir.unwrap_or(1);
                let skill_range = 500_i32;
                let (fx_x, fx_y, fx_range) = if template_id.0 == 24 {
                    (
                        (i32::from(caster_pos.x) + i32::from(aim_dir) * skill_range)
                            .clamp(0, i32::from(i16::MAX)) as i16,
                        caster_pos.y,
                        500_i16,
                    )
                } else {
                    let target_pos = special_skill_target.unwrap_or(Position {
                        x: (i32::from(caster_pos.x) + i32::from(aim_dir) * 180)
                            .clamp(0, i32::from(i16::MAX)) as i16,
                        y: caster_pos.y,
                    });
                    (target_pos.x, target_pos.y, 80_i16)
                };
                let mut updates = Vec::new();
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::SpecialSkillFired {
                        player_id,
                        template_id,
                        zone: key,
                        x: fx_x,
                        y: fx_y,
                        dir: aim_dir,
                        duration_ms: 3_000,
                        range: fx_range,
                        type_item: special_skill_type_item,
                        targets: Vec::new(),
                    },
                });
                let damaged_mobs = zone.damage_mobs_in_area(
                    caster_pos,
                    aim_dir,
                    skill_range,
                    damage,
                    now_ms,
                    player_id,
                    true,
                );
                for hit in damaged_mobs {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MobDamaged {
                            player_id,
                            skill_id,
                            zone: key,
                            mob_index: hit.index,
                            mob_template_id: hit.template_id,
                            mob_position: hit.position,
                            mob_level: hit.level,
                            mob_max_hp: hit.max_hp,
                            mob_max_potential: hit.max_potential,
                            damage: hit.applied_damage,
                            hp_remaining: hit.hp_remaining,
                            attacker_mp: caster_mp,
                            critical,
                            satellite_intelligent: false,
                            died: hit.died,
                            drops: Vec::new(),
                        },
                    });
                }
                let caster_targeting = zone.players.get(&player_id).map(|p| p.targeting.clone());
                if let Some(targeting) = caster_targeting {
                    let target_players: Vec<PlayerId> = zone
                        .players
                        .iter()
                        .filter(|(target_id, target_player)| {
                            **target_id != player_id
                                && target_player.combat.alive()
                                && !caster_revive_protected
                                && !target_player.revive_protected_at(now_ms)
                                && targeting.can_attack_player(
                                    player_id,
                                    **target_id,
                                    &target_player.targeting,
                                )
                                && within_range(caster_pos, target_player.position, skill_range)
                                && ((aim_dir > 0 && target_player.position.x >= caster_pos.x)
                                    || (aim_dir <= 0 && target_player.position.x <= caster_pos.x))
                        })
                        .map(|(&target_id, _)| target_id)
                        .collect();
                    for target_id in target_players {
                        if let Some(target) = zone.players.get_mut(&target_id) {
                            if let Ok(result) = injure_world_player(
                                target,
                                damage,
                                false,
                                key.map_id,
                                0,
                                now_ms,
                                player_id.0,
                            ) {
                                target.targeting.temporary_enemies.insert(player_id);
                                updates.push(WorldUpdate {
                                    recipients: recipients.clone(),
                                    event: WorldEvent::PlayerDamaged {
                                        attacker_id: Some(player_id),
                                        skill_id: Some(skill_id),
                                        source_mob_index: None,
                                        target_id,
                                        zone: key,
                                        damage: result.damage,
                                        hp_remaining: result.hp_remaining,
                                        attacker_mp: None,
                                        critical,
                                        died: result.died,
                                        combat_version: target.combat_version,
                                        session_id: target.session_id,
                                    },
                                });
                            }
                        }
                    }
                }
                let target_boss_ids: Vec<i32> = zone
                    .bosses
                    .iter()
                    .filter(|(_, boss)| {
                        boss.alive
                            && boss.state != BossState::Waiting
                            && within_range(caster_pos, boss.position, skill_range)
                            && ((aim_dir > 0 && boss.position.x >= caster_pos.x)
                                || (aim_dir <= 0 && boss.position.x <= caster_pos.x))
                    })
                    .map(|(&boss_id, _)| boss_id)
                    .collect();
                for b_id in target_boss_ids {
                    if let Some(boss) = zone.bosses.get_mut(&b_id) {
                        let net = if boss.defense <= 0 {
                            damage
                        } else {
                            damage.saturating_sub(boss.defense).max(1)
                        };
                        let net = boss.damage_after_immunity(net);
                        boss.hp = boss.hp.saturating_sub(net).max(0);
                        boss.recover_broly_after_damage(net, now_ms);
                        let died = boss.hp == 0;
                        if died {
                            mark_boss_dead(boss, now_ms);
                            boss.state = BossState::Dying;
                        }
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::BossDamaged {
                                player_id,
                                boss_id: b_id,
                                boss_name: boss.name.clone(),
                                skill_id,
                                zone: key,
                                boss_position: boss.position,
                                phase_index: boss.phase_index,
                                boss_max_hp: boss.max_hp,
                                damage: boss.reported_damage(net),
                                hp_remaining: boss.hp,
                                attacker_mp: caster_mp,
                                critical,
                                died,
                            },
                        });
                        if !died {
                            updates.push(WorldUpdate {
                                recipients: recipients.clone(),
                                event: WorldEvent::BossVitalsChanged {
                                    boss_id: b_id,
                                    zone: key,
                                    hp: boss.hp,
                                    max_hp: boss.max_hp,
                                },
                            });
                        }
                    }
                }
                let caster_version = zone.players.get_mut(&player_id).map_or(1, |p| {
                    p.combat_version = p.combat_version.wrapping_add(1);
                    p.combat_version
                });
                let caster_session_id = zone.players.get(&player_id).map_or(0, |p| p.session_id);
                let vitals_event = WorldEvent::PlayerVitalsChanged {
                    player_id,
                    zone: key,
                    hp: Some(caster_hp),
                    mp: Some(caster_mp),
                    combat_version: caster_version,
                    session_id: caster_session_id,
                };
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: vitals_event,
                });
                Ok(WorldResponse {
                    updates,
                    location: Some(key),
                    map_items: Vec::new(),
                })
            }
            _ => Err(WorldError::SkillRequiresSpecialHandling(template_id)),
        }
    }
    fn attack_with_control(
        &mut self,
        attacker_id: PlayerId,
        target: ControlTarget,
        template_id: SkillTemplateId,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(attacker_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let (skill_id, mana_cost, duration_ms, position, targeting) = {
            let attacker = zone
                .players
                .get(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if matches!(target, ControlTarget::Player(_) | ControlTarget::Pet(_))
                && attacker.revive_protected_at(now_ms)
            {
                return Err(WorldError::ReviveProtection);
            }
            if attacker.is_blinded(now_ms) {
                return Err(WorldError::PlayerStunned);
            }
            attacker.ensure_attack_stamina()?;
            let skill = attacker.skill_for_use(template_id)?;
            if attacker.selected_skill != Some(template_id) || skill.spec.skill_type != 1 {
                return Err(WorldError::SkillCannotAttack {
                    template_id,
                    skill_type: skill.spec.skill_type,
                });
            }
            let mana_cost =
                ensure_player_skill_ready(attacker, skill, now_ms).map_err(WorldError::Combat)?;
            (
                skill.spec.skill_id,
                mana_cost,
                if template_id.0 == 18 {
                    30_000
                } else if template_id.0 == 22 {
                    (u64::from(skill.spec.point) + 4) * 1_000
                } else {
                    u64::from(skill.spec.point) * 5_000
                },
                attacker.position,
                attacker.targeting.clone(),
            )
        };
        let target_position = match target {
            ControlTarget::Player(target_id) => {
                let victim = zone
                    .players
                    .get(&target_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                if !victim.combat.alive() {
                    return Err(WorldError::PlayerDead(target_id));
                }
                if victim.revive_protected_at(now_ms) {
                    return Err(WorldError::ReviveProtection);
                }
                if !targeting.can_attack_player(attacker_id, target_id, &victim.targeting) {
                    return Err(WorldError::PlayerTargetNotAllowed(target_id));
                }
                if template_id.0 == 23
                    && (victim.prepare_qckk_at_ms.is_some()
                        || victim.prepare_laser_at_ms.is_some()
                        || victim.prepare_bomb_at_ms.is_some())
                {
                    return Err(WorldError::SkillCharging);
                }
                victim.position
            }
            ControlTarget::Pet(master_id) => {
                let victim = zone
                    .pets
                    .get(&master_id)
                    .ok_or(WorldError::PetNotFound(master_id))?;
                if !victim.combat.alive() {
                    return Err(WorldError::PlayerDead(victim.id));
                }
                if victim.revive_protected_at(now_ms) {
                    return Err(WorldError::ReviveProtection);
                }
                if !targeting.can_attack_player(attacker_id, victim.id, &victim.targeting) {
                    return Err(WorldError::PlayerTargetNotAllowed(victim.id));
                }
                victim.position
            }
            ControlTarget::Boss(boss_id) => {
                let victim = zone
                    .bosses
                    .get(&boss_id)
                    .ok_or(WorldError::BossNotFound(boss_id))?;
                if !victim.alive {
                    return Err(WorldError::BossDead(boss_id));
                }
                if victim.state == BossState::Waiting {
                    return Err(WorldError::BossWaitingTurn);
                }
                victim.position
            }
            ControlTarget::Mob(mob_index) => {
                let victim = zone
                    .mobs
                    .iter()
                    .find(|mob| mob.index == mob_index)
                    .ok_or(WorldError::MobNotFound(mob_index))?;
                if !victim.alive {
                    return Err(WorldError::MobDead(mob_index));
                }
                victim.position
            }
        };
        let range = if key.map_id.0 == 113 && matches!(target, ControlTarget::Player(_)) {
            PLAYER_MAX_ATTACK_RANGE
        } else {
            java_skill_attack_range(template_id)
        };
        if !within_range(position, target_position, range) {
            return Err(WorldError::TargetOutOfRange);
        }

        let (_, mut updates) = commit_skill_attack(
            key,
            attacker_id,
            zone.players
                .get_mut(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?,
            template_id,
            now_ms,
            mana_cost,
        )?;
        updates.extend(zone.release_holds_by(attacker_id));
        let recipients = zone.recipients();
        updates.push(WorldUpdate {
            recipients: recipients
                .iter()
                .copied()
                .filter(|recipient| *recipient != attacker_id)
                .collect(),
            event: WorldEvent::SkillActivated {
                player_id: attacker_id,
                skill_id,
                zone: key,
            },
        });
        let deadline = now_ms.saturating_add(duration_ms);
        if template_id.0 == 18 {
            let (event, timer_target) = match target {
                ControlTarget::Player(target_id) => {
                    let victim = zone
                        .players
                        .get_mut(&target_id)
                        .ok_or(WorldError::PlayerNotFound)?;
                    victim.chocolate_until_ms = Some(deadline);
                    (victim.transformation_event(key, now_ms), Some(target_id))
                }
                ControlTarget::Pet(master_id) => {
                    let pet = zone
                        .pets
                        .get_mut(&master_id)
                        .ok_or(WorldError::PetNotFound(master_id))?;
                    pet.chocolate_until_ms = Some(deadline);
                    (pet.transformation_event(key, now_ms), Some(pet.id))
                }
                ControlTarget::Boss(boss_id) => {
                    let boss = zone
                        .bosses
                        .get_mut(&boss_id)
                        .ok_or(WorldError::BossNotFound(boss_id))?;
                    boss.chocolate_until_ms = Some(deadline);
                    let target_id = PlayerId(i64::from(boss_id));
                    (boss.transformation_event(key, now_ms), Some(target_id))
                }
                ControlTarget::Mob(mob_index) => {
                    let state = zone.mob_ai.entry(mob_index).or_default();
                    state.chocolate_until_ms = Some(deadline);
                    let icon_id = state
                        .mafuba_seal
                        .filter(|seal| now_ms < seal.until_ms)
                        .map_or(4133, |seal| if seal.type_item == 0 { 11175 } else { 11166 });
                    (
                        WorldEvent::MobBodyChanged {
                            mob_index,
                            zone: key,
                            icon_id: Some(icon_id),
                        },
                        None,
                    )
                }
            };
            updates.push(WorldUpdate { recipients, event });
            if let Some(player_id) = timer_target {
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::PlayerItemTimerChanged {
                        player_id,
                        zone: key,
                        icon_id: 4133,
                        duration_ms,
                    },
                });
            }
            return Ok(WorldResponse {
                updates,
                location: Some(key),
                map_items: Vec::new(),
            });
        }
        let effect_id = if template_id.0 == 22 { 41 } else { 32 };
        let deadline = if template_id.0 == 23 {
            let target = match target {
                ControlTarget::Player(id) => WorldSkillTarget::Player(id),
                ControlTarget::Pet(id) => WorldSkillTarget::Pet(id),
                ControlTarget::Boss(id) => WorldSkillTarget::Boss(id),
                ControlTarget::Mob(index) => WorldSkillTarget::Mob(index),
            };
            let started_at_ms = self
                .skill_effect_clock
                .read_ms(now_ms, self.realtime_clock.as_ref());
            zone.players
                .get_mut(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?
                .holding = model::HoldingState {
                active: true,
                started_at_ms,
                duration_ms,
                target: Some(target),
            };
            self.skill_effect_clock
                .read_ms(now_ms, self.realtime_clock.as_ref())
                .saturating_add(duration_ms)
        } else {
            deadline
        };
        let event = match target {
            ControlTarget::Player(target_id) => {
                let victim = zone
                    .players
                    .get_mut(&target_id)
                    .ok_or(WorldError::PlayerNotFound)?;
                if template_id.0 == 22 {
                    victim.sleep_until_ms = Some(deadline);
                    victim.sleep_caster_id = Some(attacker_id);
                } else {
                    victim.held_until_ms = Some(deadline);
                    victim.held_by = Some(attacker_id);
                }
                WorldEvent::EffectApplied {
                    caster_id: attacker_id,
                    player_id: target_id,
                    zone: key,
                    effect_id,
                    duration_ms,
                }
            }
            ControlTarget::Pet(master_id) => {
                let victim = zone
                    .pets
                    .get_mut(&master_id)
                    .ok_or(WorldError::PetNotFound(master_id))?;
                if template_id.0 == 22 {
                    victim.sleep_until_ms = Some(deadline);
                    victim.sleep_caster_id = Some(attacker_id);
                } else {
                    victim.held_until_ms = Some(deadline);
                    victim.held_by = Some(attacker_id);
                }
                WorldEvent::EffectApplied {
                    caster_id: attacker_id,
                    player_id: victim.id,
                    zone: key,
                    effect_id,
                    duration_ms,
                }
            }
            ControlTarget::Boss(boss_id) => {
                let victim = zone
                    .bosses
                    .get_mut(&boss_id)
                    .ok_or(WorldError::BossNotFound(boss_id))?;
                if template_id.0 == 22 {
                    victim.sleep_until_ms = Some(deadline);
                    victim.sleep_caster_id = Some(attacker_id);
                } else {
                    victim.held_until_ms = Some(deadline);
                    victim.held_by = Some(attacker_id);
                }
                WorldEvent::EffectApplied {
                    caster_id: attacker_id,
                    player_id: PlayerId(i64::from(boss_id)),
                    zone: key,
                    effect_id,
                    duration_ms,
                }
            }
            ControlTarget::Mob(mob_index) => {
                let state = zone.mob_ai.entry(mob_index).or_default();
                if template_id.0 == 22 {
                    state.sleep_until_ms = Some(deadline);
                    state.sleep_caster_id = Some(attacker_id);
                } else {
                    state.held_until_ms = Some(deadline);
                    state.held_by = Some(attacker_id);
                }
                WorldEvent::MobEffectApplied {
                    caster_id: attacker_id,
                    mob_index,
                    zone: key,
                    effect_id,
                }
            }
        };
        updates.push(WorldUpdate { recipients, event });
        Ok(WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn attack_mob(
        &mut self,
        player_id: PlayerId,
        mob_index: i16,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if let Some(template_id @ SkillTemplateId(18 | 22 | 23)) = self
            .zones
            .get(&key)
            .and_then(|zone| zone.players.get(&player_id))
            .and_then(|player| player.selected_skill)
        {
            return self.attack_with_control(player_id, ControlTarget::Mob(mob_index), template_id);
        }
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        if zone
            .players
            .get(&player_id)
            .is_some_and(|player| player.is_blinded(now_ms))
        {
            return Err(WorldError::PlayerStunned);
        }

        let satellite_intelligent = zone
            .players
            .get(&player_id)
            .is_some_and(|player| player.satellite_intelligent_active(now_ms));
        let attack = prepare_mob_attack(zone, key, player_id, mob_index, now_ms)?;

        if attack.skill_template_id.0 == 11 {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if player
                .prepare_laser_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 3_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if player.prepare_laser_at_ms.is_none()
                || player
                    .prepare_laser_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                player.prepare_laser_at_ms = Some(now_ms);
                player
                    .invisibility
                    .record_skill_attack(attack.skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id,
                            skill_id: attack.skill_id,
                            template_id: attack.skill_template_id,
                            zone: key,
                            duration_ms: 3000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                player.prepare_laser_at_ms = None;
            }
        } else if attack.skill_template_id.0 == 10 {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if player
                .prepare_qckk_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 4_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if player.prepare_qckk_at_ms.is_none()
                || player
                    .prepare_qckk_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                player.prepare_qckk_at_ms = Some(now_ms);
                player
                    .invisibility
                    .record_skill_attack(attack.skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id,
                            skill_id: attack.skill_id,
                            template_id: attack.skill_template_id,
                            zone: key,
                            duration_ms: 4000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                player.prepare_qckk_at_ms = None;
            }
        }

        let committed = commit_mob_attack(zone, key, player_id, attack, now_ms)?;

        let (applied, hp_remaining, died, mob_template_id, mob_position) =
            zone.damage_mob(mob_index, attack.damage, now_ms, player_id)?;

        let drops = Vec::new();

        let recipients = zone.recipients();
        let mut updates: Vec<_> = committed.side_updates;

        if attack.needs_snap {
            if let Some(player) = zone.players.get_mut(&player_id) {
                player.position = mob_position;
            }
        }
        if attack.skill_template_id.0 == 20 {
            if let Some(player) = zone.players.get_mut(&player_id) {
                player.position = mob_position;
            }
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PlayerTeleported {
                    player_id,
                    zone: key,
                    position: mob_position,
                },
            });
        }

        if let Some(retaliation) = committed.retaliation {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PlayerDamaged {
                    attacker_id: None,
                    skill_id: None,
                    source_mob_index: Some(mob_index),
                    target_id: player_id,
                    zone: key,
                    damage: retaliation.damage,
                    hp_remaining: retaliation.hp_remaining,
                    attacker_mp: None,
                    critical: false,
                    died: retaliation.died,
                    combat_version: retaliation.combat_version,
                    session_id: retaliation.session_id,
                },
            });
        }
        updates.push(WorldUpdate {
            recipients: recipients.clone(),
            event: WorldEvent::MobDamaged {
                player_id,
                skill_id: attack.skill_id,
                zone: key,
                mob_index,
                mob_template_id,
                mob_position,
                mob_level: attack.mob_level,
                mob_max_hp: attack.mob_max_hp,
                mob_max_potential: attack.mob_max_potential,
                damage: applied,
                hp_remaining,
                attacker_mp: committed.attacker_mp,
                critical: attack.critical,
                satellite_intelligent,
                died,
                drops,
            },
        });

        if attack.skill_template_id.0 == 20 && !died {
            let duration_ms = (u64::from(attack.skill_point) + 1) * 500;
            let state = zone.mob_ai.entry(mob_index).or_default();
            state.teleport_blinded_until_ms = Some(now_ms.saturating_add(duration_ms));
            state.teleport_blind_caster_id = Some(player_id);
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::MobEffectApplied {
                    caster_id: player_id,
                    mob_index,
                    zone: key,
                    effect_id: 40,
                },
            });
        }
        if attack.skill_template_id.0 == 10 {
            let splash_range = 350 + i32::from(attack.skill_point) * 30;
            let splash_mobs: Vec<i16> = zone
                .mobs
                .iter()
                .filter(|m| {
                    m.index != mob_index
                        && m.alive
                        && within_range(mob_position, m.position, splash_range)
                })
                .map(|m| m.index)
                .collect();
            for s_idx in splash_mobs {
                let m_info = zone
                    .mobs
                    .iter()
                    .find(|m| m.index == s_idx)
                    .map(|m| (m.level, m.max_hp, m.max_potential));
                if let Ok((s_applied, s_hp, s_died, s_template, s_pos)) =
                    zone.damage_mob(s_idx, attack.damage, now_ms, player_id)
                {
                    let (s_level, s_max_hp, s_max_pot) = m_info.unwrap_or((1, attack.damage, 500));
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MobDamaged {
                            player_id,
                            skill_id: attack.skill_id,
                            zone: key,
                            mob_index: s_idx,
                            mob_template_id: s_template,
                            mob_position: s_pos,
                            mob_level: s_level,
                            mob_max_hp: s_max_hp,
                            mob_max_potential: s_max_pot,
                            damage: s_applied,
                            hp_remaining: s_hp,
                            attacker_mp: committed.attacker_mp,
                            critical: attack.critical,
                            satellite_intelligent: false,
                            died: s_died,
                            drops: Vec::new(),
                        },
                    });
                }
            }
        }

        if let Some(minion) = zone
            .players
            .get(&player_id)
            .and_then(|p| p.egg_minion.clone())
        {
            if minion.hp > 0
                && zone
                    .mobs
                    .iter()
                    .any(|m| m.index == mob_index && m.alive && m.hp > minion.damage)
            {
                if let Ok((minion_damage, mob_hp, ..)) =
                    zone.damage_mob(mob_index, minion.damage, now_ms, player_id)
                {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EggMinionAttackedMob {
                            owner_id: player_id,
                            zone: key,
                            mob_index,
                            mob_hp,
                            damage: minion_damage,
                        },
                    });
                }
            }
        }

        Ok(WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    #[allow(clippy::too_many_lines)]
    fn attack_player(
        &mut self,
        attacker_id: PlayerId,
        target_id: PlayerId,
    ) -> Result<WorldResponse, WorldError> {
        if attacker_id == target_id {
            return Err(WorldError::CannotAttackSelf);
        }
        if let Ok(boss_id) = i32::try_from(target_id.0)
            && self.boss_locations.contains_key(&boss_id)
        {
            return self.attack_boss(attacker_id, boss_id);
        }
        if target_id.0 < 0 {
            return self.attack_pet(attacker_id, target_id);
        }
        let key = self
            .location_of(attacker_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.location_of(target_id) != Some(key) {
            return Err(WorldError::TargetNotInZone);
        }
        if let Some(template_id @ SkillTemplateId(18 | 22 | 23)) = self
            .zones
            .get(&key)
            .and_then(|zone| zone.players.get(&attacker_id))
            .and_then(|player| player.selected_skill)
        {
            return self.attack_with_control(
                attacker_id,
                ControlTarget::Player(target_id),
                template_id,
            );
        }
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        if zone
            .players
            .get(&attacker_id)
            .is_some_and(|player| player.is_blinded(now_ms))
        {
            return Err(WorldError::PlayerStunned);
        }

        if [attacker_id, target_id].into_iter().any(|player_id| {
            zone.players
                .get(&player_id)
                .is_some_and(|player| player.revive_protected_at(now_ms))
        }) {
            return Err(WorldError::ReviveProtection);
        }

        let (
            skill_template_id,
            skill_id,
            skill_point,
            mana_cost,
            damage,
            critical,
            target_position,
        ) = {
            let attacker = zone
                .players
                .get(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            attacker.ensure_attack_stamina()?;
            let skill_template_id = attacker
                .selected_skill
                .ok_or(WorldError::SkillNotSelected)?;
            let skill = attacker.selected_active_skill()?;
            let mana_cost = ensure_player_attack_skill_ready(attacker, skill, now_ms)?;
            let target = zone
                .players
                .get(&target_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if !target.combat.alive() {
                return Err(WorldError::PlayerDead(target_id));
            }
            let attack_range = if key.map_id.0 == 113 {
                PLAYER_MAX_ATTACK_RANGE
            } else {
                java_skill_attack_range(skill_template_id)
            };
            if !within_range(attacker.position, target.position, attack_range) {
                return Err(WorldError::TargetOutOfRange);
            }
            if !attacker
                .targeting
                .can_attack_player(attacker_id, target_id, &target.targeting)
            {
                return Err(WorldError::PlayerTargetNotAllowed(target_id));
            }
            let critical = if skill_template_id.0 == 20 {
                true
            } else {
                player_attack_critical(attacker, now_ms, attacker_id.0, target_id.0)
            };
            let damage = if skill_template_id.0 == 20 {
                player_teleport_attack_damage(attacker, now_ms, target_id.0)?
            } else if skill_template_id.0 == 11 {
                let base = (attacker
                    .combat
                    .max_mp
                    .saturating_mul(skill.spec.damage_percent)
                    / 100)
                    .max(1);
                apply_outgoing_technique_damage(attacker, skill_template_id, base, critical, now_ms)
            } else {
                let dmg = calculate_java_damage(
                    attacker.combat.attack,
                    skill.spec.damage_percent,
                    critical,
                    deterministic_variance(now_ms, attacker_id.0, target_id.0),
                )?;
                apply_outgoing_technique_damage(attacker, skill_template_id, dmg, critical, now_ms)
            };
            (
                skill_template_id,
                skill.spec.skill_id,
                skill.spec.point,
                mana_cost,
                damage,
                critical,
                target.position,
            )
        };

        if skill_template_id.0 == 11 {
            let attacker = zone
                .players
                .get_mut(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if attacker
                .prepare_laser_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 3_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if attacker.prepare_laser_at_ms.is_none()
                || attacker
                    .prepare_laser_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                attacker.prepare_laser_at_ms = Some(now_ms);
                attacker
                    .invisibility
                    .record_skill_attack(skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id: attacker_id,
                            skill_id,
                            template_id: skill_template_id,
                            zone: key,
                            duration_ms: 3000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                attacker.prepare_laser_at_ms = None;
            }
        } else if skill_template_id.0 == 10 {
            let attacker = zone
                .players
                .get_mut(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if attacker
                .prepare_qckk_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 4_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if attacker.prepare_qckk_at_ms.is_none()
                || attacker
                    .prepare_qckk_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                attacker.prepare_qckk_at_ms = Some(now_ms);
                attacker
                    .invisibility
                    .record_skill_attack(skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id: attacker_id,
                            skill_id,
                            template_id: skill_template_id,
                            zone: key,
                            duration_ms: 4000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                attacker.prepare_qckk_at_ms = None;
            }
        }

        let attacker = zone
            .players
            .get_mut(&attacker_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let (attacker_mp, mut side_updates) = commit_skill_attack(
            key,
            attacker_id,
            attacker,
            skill_template_id,
            now_ms,
            mana_cost,
        )?;
        if skill_template_id.0 == 20 {
            if let Some(attacker) = zone.players.get_mut(&attacker_id) {
                attacker.position = target_position;
            }
            side_updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerTeleported {
                    player_id: attacker_id,
                    zone: key,
                    position: target_position,
                },
            });
        }
        let result = injure_world_player(
            zone.players
                .get_mut(&target_id)
                .ok_or(WorldError::PlayerNotFound)?,
            damage,
            skill_template_id.0 == 11,
            key.map_id,
            0,
            now_ms,
            attacker_id.0,
        )?;
        zone.players
            .get_mut(&target_id)
            .ok_or(WorldError::PlayerNotFound)?
            .targeting
            .temporary_enemies
            .insert(attacker_id);
        let reflected = zone
            .players
            .get(&target_id)
            .map_or(0, |target| reflected_pvp_damage(target, result.damage));
        let reflection = if reflected > 0 {
            let attacker = zone
                .players
                .get_mut(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            let res = attacker.combat.injure(reflected, true)?;
            attacker.combat_version = attacker.combat_version.wrapping_add(1);
            Some((res, attacker.combat_version, attacker.session_id))
        } else {
            None
        };
        let (target_version, target_session_id) = zone
            .players
            .get(&target_id)
            .map_or((1, 0), |p| (p.combat_version, p.session_id));

        let recipients = zone.recipients();
        let mut updates: Vec<_> = side_updates;
        updates.push(WorldUpdate {
            recipients: recipients.clone(),
            event: WorldEvent::PlayerDamaged {
                attacker_id: Some(attacker_id),
                skill_id: Some(skill_id),
                source_mob_index: None,
                target_id,
                zone: key,
                damage: result.damage,
                hp_remaining: result.hp_remaining,
                attacker_mp: Some(attacker_mp),
                critical,
                died: result.died,
                combat_version: target_version,
                session_id: target_session_id,
            },
        });
        if skill_template_id.0 == 20 && !result.died {
            let duration_ms = (u64::from(skill_point) + 1) * 500;
            zone.players
                .get_mut(&target_id)
                .ok_or(WorldError::PlayerNotFound)?
                .teleport_blinded_until_ms = Some(now_ms.saturating_add(duration_ms));
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::EffectApplied {
                    caster_id: attacker_id,
                    player_id: target_id,
                    zone: key,
                    effect_id: 40,
                    duration_ms,
                },
            });
            updates.push(WorldUpdate {
                recipients: vec![target_id],
                event: WorldEvent::PlayerItemTimerChanged {
                    player_id: target_id,
                    zone: key,
                    icon_id: 3779,
                    duration_ms,
                },
            });
        }
        if let Some((reflection, attacker_version, attacker_session_id)) = reflection {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PlayerDamaged {
                    attacker_id: Some(target_id),
                    skill_id: None,
                    source_mob_index: None,
                    target_id: attacker_id,
                    zone: key,
                    damage: reflection.damage,
                    hp_remaining: reflection.hp_remaining,
                    attacker_mp: None,
                    critical: false,
                    died: reflection.died,
                    combat_version: attacker_version,
                    session_id: attacker_session_id,
                },
            });
        }

        if skill_template_id.0 == 10 {
            let splash_range = 350 + i32::from(skill_point) * 30;
            let caster_targeting = zone.players.get(&attacker_id).map(|p| p.targeting.clone());
            if let Some(targeting) = caster_targeting {
                let splash_players: Vec<PlayerId> = zone
                    .players
                    .iter()
                    .filter(|(tid, t)| {
                        **tid != attacker_id
                            && **tid != target_id
                            && t.combat.alive()
                            && !t.revive_protected_at(now_ms)
                            && targeting.can_attack_player(attacker_id, **tid, &t.targeting)
                            && within_range(target_position, t.position, splash_range)
                    })
                    .map(|(&tid, _)| tid)
                    .collect();
                for s_tid in splash_players {
                    if let Some(t) = zone.players.get_mut(&s_tid) {
                        if let Ok(res) = injure_world_player(
                            t,
                            damage,
                            false,
                            key.map_id,
                            0,
                            now_ms,
                            attacker_id.0,
                        ) {
                            t.targeting.temporary_enemies.insert(attacker_id);
                            updates.push(WorldUpdate {
                                recipients: recipients.clone(),
                                event: WorldEvent::PlayerDamaged {
                                    attacker_id: Some(attacker_id),
                                    skill_id: Some(skill_id),
                                    source_mob_index: None,
                                    target_id: s_tid,
                                    zone: key,
                                    damage: res.damage,
                                    hp_remaining: res.hp_remaining,
                                    attacker_mp: None,
                                    critical,
                                    died: res.died,
                                    combat_version: t.combat_version,
                                    session_id: t.session_id,
                                },
                            });
                        }
                    }
                }
            }
        }

        if let Some(minion) = zone
            .players
            .get(&attacker_id)
            .and_then(|p| p.egg_minion.clone())
        {
            let immortal_egg = zone
                .players
                .get(&attacker_id)
                .is_some_and(|player| player.activation_sets.immortal_egg_minion);
            if minion.hp > 0
                && zone.players.get(&target_id).is_some_and(|target| {
                    target.combat.alive()
                        && egg_minion_can_attack_player(
                            target.combat.hp,
                            target.combat.max_hp,
                            minion.damage,
                            immortal_egg,
                        )
                })
            {
                if let Some(target) = zone.players.get_mut(&target_id) {
                    if let Ok(res) = injure_world_player(
                        target,
                        minion.damage,
                        true,
                        key.map_id,
                        0,
                        now_ms,
                        attacker_id.0,
                    ) {
                        target.targeting.temporary_enemies.insert(attacker_id);
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EggMinionAttackedPlayer {
                                owner_id: attacker_id,
                                target_id,
                                zone: key,
                                damage: res.damage,
                                target_hp: res.hp_remaining,
                                combat_version: target.combat_version,
                                session_id: target.session_id,
                                pet_master_id: None,
                            },
                        });
                    }
                }
            }
        }

        Ok(WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    #[allow(clippy::too_many_lines)]
    fn attack_boss(
        &mut self,
        attacker_id: PlayerId,
        boss_id: i32,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(attacker_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.boss_locations.get(&boss_id).copied() != Some(key) {
            return Err(WorldError::TargetNotInZone);
        }
        if let Some(template_id @ SkillTemplateId(18 | 22 | 23)) = self
            .zones
            .get(&key)
            .and_then(|zone| zone.players.get(&attacker_id))
            .and_then(|player| player.selected_skill)
        {
            return self.attack_with_control(
                attacker_id,
                ControlTarget::Boss(boss_id),
                template_id,
            );
        }
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        if zone
            .players
            .get(&attacker_id)
            .is_some_and(|player| player.is_blinded(now_ms))
        {
            return Err(WorldError::PlayerStunned);
        }
        let (skill_template_id, skill_id, skill_point, mana_cost, damage, critical, boss_pos) = {
            let attacker = zone
                .players
                .get(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            attacker.ensure_attack_stamina()?;
            let skill_template_id = attacker
                .selected_skill
                .ok_or(WorldError::SkillNotSelected)?;
            let skill = attacker.selected_active_skill()?;
            let mana_cost = ensure_player_attack_skill_ready(attacker, skill, now_ms)?;
            let boss = zone
                .bosses
                .get(&boss_id)
                .ok_or(WorldError::BossNotFound(boss_id))?;
            if !boss.alive {
                return Err(WorldError::BossDead(boss_id));
            }
            if boss.state == BossState::Waiting {
                return Err(WorldError::BossWaitingTurn);
            }
            let attack_range = java_skill_attack_range(skill_template_id);
            if !within_range(attacker.position, boss.position, attack_range) {
                return Err(WorldError::TargetOutOfRange);
            }
            let critical = if skill_template_id.0 == 20 {
                true
            } else {
                player_attack_critical(attacker, now_ms, attacker_id.0, i64::from(boss_id))
            };
            let damage = if skill_template_id.0 == 20 {
                player_teleport_attack_damage(attacker, now_ms, i64::from(boss_id))?
            } else if skill_template_id.0 == 11 {
                let base = (attacker
                    .combat
                    .max_mp
                    .saturating_mul(skill.spec.damage_percent)
                    / 100)
                    .max(1);
                apply_outgoing_technique_damage(attacker, skill_template_id, base, critical, now_ms)
            } else {
                let dmg = calculate_java_damage(
                    attacker.combat.attack,
                    skill.spec.damage_percent,
                    critical,
                    deterministic_variance(now_ms, attacker_id.0, i64::from(boss_id)),
                )?;
                apply_outgoing_technique_damage(attacker, skill_template_id, dmg, critical, now_ms)
            };
            let damage = if attacker.technique.boss_damage_percent > 0 {
                damage.saturating_add(
                    damage.saturating_mul(i64::from(attacker.technique.boss_damage_percent))
                        / 1_000,
                )
            } else {
                damage
            };
            (
                skill_template_id,
                skill.spec.skill_id,
                skill.spec.point,
                mana_cost,
                damage,
                critical,
                boss.position,
            )
        };

        if skill_template_id.0 == 11 {
            let attacker = zone
                .players
                .get_mut(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if attacker
                .prepare_laser_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 3_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if attacker.prepare_laser_at_ms.is_none()
                || attacker
                    .prepare_laser_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                attacker.prepare_laser_at_ms = Some(now_ms);
                attacker
                    .invisibility
                    .record_skill_attack(skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id: attacker_id,
                            skill_id,
                            template_id: skill_template_id,
                            zone: key,
                            duration_ms: 3000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                attacker.prepare_laser_at_ms = None;
            }
        } else if skill_template_id.0 == 10 {
            let attacker = zone
                .players
                .get_mut(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if attacker
                .prepare_qckk_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 4_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if attacker.prepare_qckk_at_ms.is_none()
                || attacker
                    .prepare_qckk_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                attacker.prepare_qckk_at_ms = Some(now_ms);
                attacker
                    .invisibility
                    .record_skill_attack(skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id: attacker_id,
                            skill_id,
                            template_id: skill_template_id,
                            zone: key,
                            duration_ms: 4000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                attacker.prepare_qckk_at_ms = None;
            }
        }

        let attacker = zone
            .players
            .get_mut(&attacker_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let (attacker_mp, mut side_updates) = commit_skill_attack(
            key,
            attacker_id,
            attacker,
            skill_template_id,
            now_ms,
            mana_cost,
        )?;
        if skill_template_id.0 == 20 {
            attacker.position = boss_pos;
        }
        attacker
            .targeting
            .temporary_enemies
            .insert(PlayerId(i64::from(boss_id)));
        if skill_template_id.0 == 20 {
            let recipients = zone.recipients();
            side_updates.push(WorldUpdate {
                recipients,
                event: WorldEvent::PlayerTeleported {
                    player_id: attacker_id,
                    zone: key,
                    position: boss_pos,
                },
            });
        }
        let (
            boss_name,
            boss_position,
            phase_index,
            boss_max_hp,
            applied,
            hp_remaining,
            died,
            end_chat,
            boss_vitals_updated,
            custom_chat,
        ) = {
            let boss = zone
                .bosses
                .get_mut(&boss_id)
                .ok_or(WorldError::BossNotFound(boss_id))?;
            if !boss.alive {
                return Err(WorldError::BossDead(boss_id));
            }
            let mut net_damage = if skill_template_id.0 == 11 || boss.defense <= 0 {
                damage
            } else {
                match damage.cmp(&boss.defense) {
                    std::cmp::Ordering::Less => 1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => damage - boss.defense,
                }
            };
            let legacy_id = boss.legacy_id();
            let is_broly_family = legacy_id == -1
                || legacy_id == -2
                || (is_legacy_boss_instance_id(legacy_id)
                    && (legacy_id % 100_000 == -1 || legacy_id % 100_000 == -2));
            let is_piercing = skill_template_id.0 == 11;
            let is_self_destruct = skill_template_id.0 == 14;
            if is_broly_family && !is_piercing && !is_self_destruct {
                let max_allowed = (boss.max_hp / 100).max(1);
                if net_damage > max_allowed {
                    net_damage = max_allowed;
                }
            }
            let mut applied = boss.damage_after_immunity(net_damage.min(boss.hp));
            let grows_into_super_broly = (legacy_id == -1
                || (is_legacy_boss_instance_id(legacy_id) && legacy_id % 100_000 == -1))
                && applied >= boss.hp
                && boss.max_hp <= BROLY_SUPER_THRESHOLD_HP;
            let mut boss_vitals_updated = false;
            let mut custom_chat = None;

            if let Some(role) = boss_android_role(legacy_id) {
                if matches!(skill_template_id.0, 1 | 3 | 5) {
                    let hp_absorbed = match role {
                        AndroidRole::Android19 => (damage.saturating_mul(80) / 100).max(1),
                        AndroidRole::DrKore => damage.max(1),
                        _ => 0,
                    };
                    if hp_absorbed > 0 {
                        applied = 0;
                        boss.hp = (boss.hp.saturating_add(hp_absorbed)).min(boss.max_hp);
                        boss_vitals_updated = true;
                        custom_chat = Some("Hấp thụ.. các ngươi nghĩ sao vậy?".to_owned());
                    }
                }
            }

            if grows_into_super_broly {
                applied = boss.hp.saturating_sub(1);
                boss.grow_broly_max_hp(now_ms);
                boss.hp = boss.max_hp;
                boss_vitals_updated = true;
            } else {
                boss.hp = boss
                    .hp
                    .checked_sub(applied)
                    .ok_or(WorldError::ArithmeticOverflow)?;
                boss_vitals_updated |= boss.recover_broly_after_damage(applied, now_ms);
            }
            let died = !grows_into_super_broly && boss.hp == 0;
            if died {
                mark_boss_dead(boss, now_ms);
            }
            (
                boss.name.clone(),
                boss.position,
                boss.phase_index,
                boss.max_hp,
                boss.reported_damage(applied),
                boss.hp,
                died,
                died.then(|| {
                    boss.phase()
                        .end_chat
                        .first()
                        .map(|text| clean_boss_chat(text))
                })
                .flatten(),
                boss_vitals_updated,
                custom_chat,
            )
        };
        let recipients = zone.recipients();
        let mut updates: Vec<_> = side_updates;
        if let Some(text) = custom_chat {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::BossChat {
                    boss_id,
                    zone: key,
                    text,
                },
            });
        }
        updates.push(WorldUpdate {
            recipients: recipients.clone(),
            event: WorldEvent::BossDamaged {
                player_id: attacker_id,
                boss_id,
                boss_name: boss_name.clone(),
                skill_id,
                zone: key,
                boss_position,
                phase_index,
                boss_max_hp,
                damage: applied,
                hp_remaining,
                attacker_mp,
                critical,
                died,
            },
        });
        if boss_vitals_updated {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::BossVitalsChanged {
                    boss_id,
                    zone: key,
                    hp: hp_remaining,
                    max_hp: boss_max_hp,
                },
            });
        }
        if skill_template_id.0 == 20 && !died {
            let duration_ms = (u64::from(skill_point) + 1) * 500;
            zone.bosses
                .get_mut(&boss_id)
                .ok_or(WorldError::BossNotFound(boss_id))?
                .teleport_blinded_until_ms = Some(now_ms.saturating_add(duration_ms));
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::EffectApplied {
                    caster_id: attacker_id,
                    player_id: PlayerId(i64::from(boss_id)),
                    zone: key,
                    effect_id: 40,
                    duration_ms,
                },
            });
        }
        if let Some(text) = end_chat {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::BossChat {
                    boss_id,
                    zone: key,
                    text,
                },
            });
        }

        if skill_template_id.0 == 10 {
            let splash_range = 350 + i32::from(skill_point) * 30;
            let splash_mobs: Vec<i16> = {
                let zone_ref = self.zones.get(&key).unwrap();
                zone_ref
                    .mobs
                    .iter()
                    .filter(|m| m.alive && within_range(boss_pos, m.position, splash_range))
                    .map(|m| m.index)
                    .collect()
            };
            for s_idx in splash_mobs {
                let zone_mut = self.zones.get_mut(&key).unwrap();
                let m_info = zone_mut
                    .mobs
                    .iter()
                    .find(|m| m.index == s_idx)
                    .map(|m| (m.level, m.max_hp, m.max_potential));
                if let Ok((s_applied, s_hp, s_died, s_template, s_pos)) =
                    zone_mut.damage_mob(s_idx, damage, now_ms, attacker_id)
                {
                    let (s_level, s_max_hp, s_max_pot) = m_info.unwrap_or((1, damage, 500));
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MobDamaged {
                            player_id: attacker_id,
                            skill_id,
                            zone: key,
                            mob_index: s_idx,
                            mob_template_id: s_template,
                            mob_position: s_pos,
                            mob_level: s_level,
                            mob_max_hp: s_max_hp,
                            mob_max_potential: s_max_pot,
                            damage: s_applied,
                            hp_remaining: s_hp,
                            attacker_mp,
                            critical,
                            satellite_intelligent: false,
                            died: s_died,
                            drops: Vec::new(),
                        },
                    });
                }
            }
        }

        let mut died = died;
        if !died {
            let zone_mut = self.zones.get_mut(&key).unwrap();
            if let Some(minion) = zone_mut
                .players
                .get(&attacker_id)
                .and_then(|p| p.egg_minion.clone())
            {
                let immortal_egg = zone_mut
                    .players
                    .get(&attacker_id)
                    .is_some_and(|player| player.activation_sets.immortal_egg_minion);
                if minion.hp > 0 {
                    if let Some(boss) = zone_mut.bosses.get_mut(&boss_id) {
                        if boss.alive
                            && egg_minion_can_attack_player(
                                boss.hp,
                                boss.max_hp,
                                minion.damage,
                                immortal_egg,
                            )
                        {
                            let minion_dmg = boss.damage_after_immunity(minion.damage.min(boss.hp));
                            boss.hp = boss.hp.saturating_sub(minion_dmg);
                            let recovered = boss.recover_broly_after_damage(minion_dmg, now_ms);
                            let boss_died = boss.hp == 0;
                            let minion_dmg = boss.reported_damage(minion_dmg);
                            let egg_end_chat = boss_died
                                .then(|| {
                                    boss.phase()
                                        .end_chat
                                        .first()
                                        .map(|text| clean_boss_chat(text))
                                })
                                .flatten();
                            if boss_died {
                                mark_boss_dead(boss, now_ms);
                                died = true;
                            }
                            let boss_hp = boss.hp;
                            if recovered {
                                updates.push(WorldUpdate {
                                    recipients: recipients.clone(),
                                    event: WorldEvent::BossVitalsChanged {
                                        boss_id,
                                        zone: key,
                                        hp: boss_hp,
                                        max_hp: boss.max_hp,
                                    },
                                });
                            }
                            updates.push(WorldUpdate {
                                recipients: recipients.clone(),
                                event: WorldEvent::EggMinionAttackedPlayer {
                                    owner_id: attacker_id,
                                    target_id: PlayerId(i64::from(boss_id)),
                                    zone: key,
                                    damage: minion_dmg,
                                    target_hp: boss_hp,
                                    combat_version: 0,
                                    session_id: 0,
                                    pet_master_id: None,
                                },
                            });
                            if boss_died {
                                updates.push(WorldUpdate {
                                    recipients: recipients.clone(),
                                    event: WorldEvent::EggMinionKilledBoss {
                                        owner_id: attacker_id,
                                        boss_id,
                                        boss_name: boss_name.clone(),
                                        phase_index,
                                        boss_position,
                                        zone: key,
                                    },
                                });
                            }
                            if let Some(text) = egg_end_chat {
                                updates.push(WorldUpdate {
                                    recipients: recipients.clone(),
                                    event: WorldEvent::BossChat {
                                        boss_id,
                                        zone: key,
                                        text,
                                    },
                                });
                            }
                        }
                    }
                }
            }
        }
        if died {
            let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
            updates.extend(zone.advance_ginyu_turn_on_death(boss_id, now_ms));
            updates.extend(zone.advance_android_turn_on_death(boss_id, now_ms));
            updates.push(WorldUpdate {
                recipients,
                event: WorldEvent::BossLeft { boss_id, zone: key },
            });
        }
        let mut response = WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        };
        if died {
            self.despawn_boss_companions(boss_id, &mut HashSet::new(), &mut response.updates);
        }
        Ok(response)
    }

    fn attack_pet(
        &mut self,
        attacker_id: PlayerId,
        pet_id: PlayerId,
    ) -> Result<WorldResponse, WorldError> {
        let master_id = PlayerId(pet_id.0.saturating_neg());
        if attacker_id == master_id {
            return Err(WorldError::CannotAttackOwnPet);
        }
        let key = self
            .location_of(attacker_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self.pet_zone_of(master_id) != Some(key) {
            return Err(WorldError::TargetNotInZone);
        }
        if let Some(template_id @ SkillTemplateId(18 | 22 | 23)) = self
            .zones
            .get(&key)
            .and_then(|zone| zone.players.get(&attacker_id))
            .and_then(|player| player.selected_skill)
        {
            return self.attack_with_control(
                attacker_id,
                ControlTarget::Pet(master_id),
                template_id,
            );
        }
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        if zone
            .players
            .get(&attacker_id)
            .is_some_and(|player| player.is_blinded(now_ms))
        {
            return Err(WorldError::PlayerStunned);
        }
        let (skill_template_id, skill_id, skill_point, mana_cost, damage, critical) = {
            let attacker = zone
                .players
                .get(&attacker_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if attacker.revive_protected_at(now_ms) {
                return Err(WorldError::ReviveProtection);
            }
            attacker.ensure_attack_stamina()?;
            let skill_template_id = attacker
                .selected_skill
                .ok_or(WorldError::SkillNotSelected)?;
            let skill = attacker.selected_active_skill()?;
            let mana_cost = ensure_player_attack_skill_ready(attacker, skill, now_ms)?;
            let pet = zone
                .pets
                .get(&master_id)
                .ok_or(WorldError::PetNotFound(master_id))?;
            if !pet.combat.alive() {
                return Err(CombatError::Dead.into());
            }
            if pet.revive_protected_at(now_ms) {
                return Err(WorldError::ReviveProtection);
            }
            let attack_range = java_skill_attack_range(skill_template_id);
            if !within_range(attacker.position, pet.position, attack_range) {
                return Err(WorldError::TargetOutOfRange);
            }
            if !attacker
                .targeting
                .can_attack_player(attacker_id, pet.id, &pet.targeting)
            {
                return Err(WorldError::PlayerTargetNotAllowed(pet.id));
            }
            let critical = if skill_template_id.0 == 20 {
                true
            } else {
                player_attack_critical(attacker, now_ms, attacker_id.0, pet.id.0)
            };
            let damage = if skill_template_id.0 == 20 {
                player_teleport_attack_damage(attacker, now_ms, pet.id.0)?
            } else if skill_template_id.0 == 11 {
                let base = (attacker
                    .combat
                    .max_mp
                    .saturating_mul(skill.spec.damage_percent)
                    / 100)
                    .max(1);
                apply_outgoing_technique_damage(attacker, skill_template_id, base, critical, now_ms)
            } else {
                let dmg = calculate_java_damage(
                    attacker.combat.attack,
                    skill.spec.damage_percent,
                    critical,
                    deterministic_variance(now_ms, attacker_id.0, pet.id.0),
                )?;
                apply_outgoing_technique_damage(attacker, skill_template_id, dmg, critical, now_ms)
            };
            (
                skill_template_id,
                skill.spec.skill_id,
                skill.spec.point,
                mana_cost,
                damage,
                critical,
            )
        };

        let pet_position = {
            let pet = zone
                .pets
                .get(&master_id)
                .ok_or(WorldError::PetNotFound(master_id))?;
            pet.position
        };
        let attacker = zone
            .players
            .get_mut(&attacker_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if skill_template_id.0 == 20 {
            attacker.position = pet_position;
        }
        if skill_template_id.0 == 11 {
            if attacker
                .prepare_laser_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 3_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if attacker.prepare_laser_at_ms.is_none()
                || attacker
                    .prepare_laser_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                attacker.prepare_laser_at_ms = Some(now_ms);
                attacker
                    .invisibility
                    .record_skill_attack(skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id: attacker_id,
                            skill_id,
                            template_id: skill_template_id,
                            zone: key,
                            duration_ms: 3000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                attacker.prepare_laser_at_ms = None;
            }
        } else if skill_template_id.0 == 10 {
            if attacker
                .prepare_qckk_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) < 4_000)
            {
                return Err(WorldError::SkillCharging);
            }
            if attacker.prepare_qckk_at_ms.is_none()
                || attacker
                    .prepare_qckk_at_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > 10_000)
            {
                attacker.prepare_qckk_at_ms = Some(now_ms);
                attacker
                    .invisibility
                    .record_skill_attack(skill_template_id, now_ms);
                let recipients = zone.recipients();
                return Ok(WorldResponse {
                    updates: vec![WorldUpdate {
                        recipients,
                        event: WorldEvent::SkillCharging {
                            player_id: attacker_id,
                            skill_id,
                            template_id: skill_template_id,
                            zone: key,
                            duration_ms: 4000,
                        },
                    }],
                    location: Some(key),
                    map_items: Vec::new(),
                });
            } else {
                attacker.prepare_qckk_at_ms = None;
            }
        }
        let (attacker_mp, mut side_updates) = commit_skill_attack(
            key,
            attacker_id,
            attacker,
            skill_template_id,
            now_ms,
            mana_cost,
        )?;
        if skill_template_id.0 == 20 {
            side_updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerTeleported {
                    player_id: attacker_id,
                    zone: key,
                    position: pet_position,
                },
            });
        }
        let pet = zone
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        let shield_active =
            pet.shield_until_ms.is_some_and(|until| now_ms <= until) && skill_template_id.0 != 11;
        let shield_damage = if is_java_instance_map(key.map_id) {
            10
        } else {
            1
        };
        let result = pet.combat.injure(
            if shield_active { shield_damage } else { damage },
            skill_template_id.0 == 11 || shield_active,
        )?;
        if result.died {
            pet.record_death(now_ms);
        }
        let shield_removed = pet.shield_until_ms.is_some()
            && ((shield_active && damage > pet.combat.max_hp) || result.died);
        if shield_removed {
            pet.shield_until_ms = None;
        }
        pet.combat_version = pet.combat_version.wrapping_add(1);
        let pet_combat_version = pet.combat_version;
        pet.targeting.temporary_enemies.insert(attacker_id);

        let recipients = zone.recipients();
        let mut updates: Vec<_> = side_updates;
        if shield_removed {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::EffectRemoved {
                    player_id: pet_id,
                    zone: key,
                    effect_id: 33,
                },
            });
        }
        updates.push(WorldUpdate {
            recipients,
            event: WorldEvent::PlayerPetDamaged {
                attacker_id,
                master_id,
                pet_id,
                skill_id,
                zone: key,
                damage: result.damage,
                hp_remaining: result.hp_remaining,
                attacker_mp,
                critical,
                died: result.died,
                combat_version: pet_combat_version,
            },
        });
        if skill_template_id.0 == 20 && !result.died {
            let duration_ms = (u64::from(skill_point) + 1) * 500;
            zone.pets
                .get_mut(&master_id)
                .ok_or(WorldError::PetNotFound(master_id))?
                .teleport_blinded_until_ms = Some(now_ms.saturating_add(duration_ms));
            updates.push(WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::EffectApplied {
                    caster_id: attacker_id,
                    player_id: pet_id,
                    zone: key,
                    effect_id: 40,
                    duration_ms,
                },
            });
        }
        if let Some(minion) = zone
            .players
            .get(&attacker_id)
            .and_then(|p| p.egg_minion.clone())
        {
            let immortal_egg = zone
                .players
                .get(&attacker_id)
                .is_some_and(|player| player.activation_sets.immortal_egg_minion);
            if minion.hp > 0 {
                if let Some(target_pet) = zone.pets.get_mut(&master_id) {
                    if target_pet.combat.alive()
                        && egg_minion_can_attack_player(
                            target_pet.combat.hp,
                            target_pet.combat.max_hp,
                            minion.damage,
                            immortal_egg,
                        )
                    {
                        if let Ok(res) = target_pet.combat.injure(minion.damage, true) {
                            if res.died {
                                target_pet.record_death(now_ms);
                            }
                            target_pet.combat_version = target_pet.combat_version.wrapping_add(1);
                            let combat_version = target_pet.combat_version;
                            updates.push(WorldUpdate {
                                recipients: zone.recipients(),
                                event: WorldEvent::EggMinionAttackedPlayer {
                                    owner_id: attacker_id,
                                    target_id: pet_id,
                                    zone: key,
                                    damage: res.damage,
                                    target_hp: res.hp_remaining,
                                    combat_version,
                                    session_id: 0,
                                    pet_master_id: Some(master_id),
                                },
                            });
                        }
                    }
                }
            }
        }
        Ok(WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn mob_attack_player(
        &mut self,
        mob_index: i16,
        player_id: PlayerId,
        raw_damage: i64,
    ) -> Result<WorldResponse, WorldError> {
        if raw_damage < 0 {
            return Err(CombatError::InvalidDamage.into());
        }
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let updates = zone.damage_player_from_mob(
            mob_index,
            player_id,
            raw_damage,
            now_ms,
            &mut self.random,
        )?;
        Ok(WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn update_pet_combat_state(
        &mut self,
        master_id: PlayerId,
        disciple_charm_active: bool,
        equipment_effects: PetEquipmentEffects,
    ) -> Result<WorldResponse, WorldError> {
        let player_zone = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let location = if let Some(zone_key) = self.pet_zone_of(master_id) {
            let pet = self
                .zones
                .get_mut(&zone_key)
                .ok_or(WorldError::ZoneNotFound)?
                .pets
                .get_mut(&master_id)
                .ok_or(WorldError::PetNotFound(master_id))?;
            pet.disciple_charm_active = disciple_charm_active;
            pet.equipment_effects = equipment_effects;
            zone_key
        } else {
            let pet = self
                .detached_pets
                .get_mut(&master_id)
                .ok_or(WorldError::PetNotFound(master_id))?;
            pet.disciple_charm_active = disciple_charm_active;
            pet.equipment_effects = equipment_effects;
            player_zone
        };
        Ok(WorldResponse {
            location: Some(location),
            ..WorldResponse::default()
        })
    }

    fn mob_attack_pet(
        &mut self,
        mob_index: i16,
        master_id: PlayerId,
        raw_damage: i64,
    ) -> Result<WorldResponse, WorldError> {
        if raw_damage < 0 {
            return Err(CombatError::InvalidDamage.into());
        }
        let key = self
            .pet_zone_of(master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let updates = zone.damage_pet_from_mob(mob_index, master_id, raw_damage, self.now_ms)?;
        Ok(WorldResponse {
            updates,
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn revive_player(&mut self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let now_ms = self.now_ms;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let (hp, mp, position, combat_version) = {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            player.combat.revive_full();
            player.last_revived_at_ms = Some(now_ms);
            player.combat_version = player.combat_version.wrapping_add(1);
            (
                player.combat.hp,
                player.combat.mp,
                player.position,
                player.combat_version,
            )
        };
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerRevived {
                    player_id,
                    zone: key,
                    hp,
                    mp,
                    position,
                    combat_version,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn revive_player_at(
        &mut self,
        player_id: PlayerId,
        hp: i64,
        mp: i64,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let (hp, mp, position, combat_version) = {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if hp <= 0 || mp <= 0 || hp > player.combat.max_hp || mp > player.combat.max_mp {
                return Err(CombatError::InvalidStats.into());
            }
            player.combat.hp = hp;
            player.combat.mp = mp;
            player.combat.validate()?;
            player.last_revived_at_ms = Some(self.now_ms);
            player.combat_version = player.combat_version.wrapping_add(1);
            (hp, mp, player.position, player.combat_version)
        };
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerRevived {
                    player_id,
                    zone: key,
                    hp,
                    mp,
                    position,
                    combat_version,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn revive_player_if_dead(
        &mut self,
        player_id: PlayerId,
        full_vitals: bool,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let (hp, mp, position, combat_version) = {
            let player = zone
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if player.combat.alive() {
                return Ok(WorldResponse {
                    location: Some(key),
                    ..WorldResponse::default()
                });
            }
            let hp = if full_vitals { player.combat.max_hp } else { 1 };
            let mp = if full_vitals { player.combat.max_mp } else { 1 };
            player.combat.hp = hp;
            player.combat.mp = mp;
            player.combat.validate()?;
            player.last_revived_at_ms = Some(self.now_ms);
            player.combat_version = player.combat_version.wrapping_add(1);
            (hp, mp, player.position, player.combat_version)
        };
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::PlayerRevived {
                    player_id,
                    zone: key,
                    hp,
                    mp,
                    position,
                    combat_version,
                },
            }],
            location: Some(key),
            map_items: Vec::new(),
        })
    }

    fn list_map_items(&self, player_id: PlayerId) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get(&key).ok_or(WorldError::ZoneNotFound)?;
        Ok(WorldResponse {
            updates: Vec::new(),
            location: Some(key),
            map_items: zone
                .map_items()
                .iter()
                .filter(|item| item.template_id.0 != 726 || item.owner == Some(player_id))
                .cloned()
                .collect(),
        })
    }

    fn inspect_map_item(
        &self,
        player_id: PlayerId,
        item_id: i16,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let zone = self.zones.get(&key).ok_or(WorldError::ZoneNotFound)?;
        let item = map_item_for_player(zone, player_id, item_id)?.clone();
        Ok(WorldResponse {
            updates: Vec::new(),
            location: Some(key),
            map_items: vec![item],
        })
    }

    fn pick_map_item(
        &mut self,
        player_id: PlayerId,
        item_id: i16,
    ) -> Result<WorldResponse, WorldError> {
        let key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if self
            .map_item_claims
            .iter()
            .any(|pending| pending.matches(key, item_id))
        {
            return Err(WorldError::MapItemNotFound(item_id));
        }
        let zone = self.zones.get_mut(&key).ok_or(WorldError::ZoneNotFound)?;
        let item = map_item_for_player(zone, player_id, item_id)?.clone();
        if !map_item_remains_after_pick(key.map_id, item.template_id) {
            zone.items.retain(|candidate| candidate.id != item.id);
        }
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::MapItemPicked {
                    player_id,
                    zone: key,
                    item: item.clone(),
                },
            }],
            location: Some(key),
            map_items: vec![item],
        })
    }

    fn drop_map_item(
        &mut self,
        zone_key: ZoneKey,
        template_id: ItemTemplateId,
        quantity: i32,
        position: Position,
        owner: Option<PlayerId>,
        options: Vec<ItemOption>,
    ) -> Result<WorldResponse, WorldError> {
        let template = self
            .item_templates
            .get(&template_id)
            .cloned()
            .ok_or(WorldError::UnknownItemTemplate(template_id))?;
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let item = zone.add_map_item(
            &template,
            quantity,
            position,
            MapItemOwnership::player(owner),
            options,
            self.now_ms,
        )?;
        let recipients = if template_id.0 == 726 {
            owner.map_or_else(|| zone.recipients(), |player_id| vec![player_id])
        } else {
            zone.recipients()
        };
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients,
                event: WorldEvent::MapItemDropped {
                    zone: zone_key,
                    item: item.clone(),
                },
            }],
            location: Some(zone_key),
            map_items: vec![item],
        })
    }

    fn clear_map_items(&mut self, zone_key: ZoneKey) -> Result<WorldResponse, WorldError> {
        let claimed_ids = self.clear_map_item_claims(zone_key);
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        let recipients = zone.recipients();
        let item_ids = zone
            .items
            .iter()
            .map(|item| item.id)
            .chain(claimed_ids)
            .collect::<Vec<_>>();
        zone.items.clear();
        Ok(WorldResponse {
            updates: item_ids
                .into_iter()
                .map(|item_id| WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MapItemDisappeared {
                        zone: zone_key,
                        item_id,
                    },
                })
                .collect(),
            location: Some(zone_key),
            map_items: Vec::new(),
        })
    }

    fn place_satellite(
        &mut self,
        player_id: PlayerId,
        template_id: ItemTemplateId,
        options: Vec<ItemOption>,
    ) -> Result<WorldResponse, WorldError> {
        let zone_key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let template = self
            .item_templates
            .get(&template_id)
            .cloned()
            .ok_or(WorldError::UnknownItemTemplate(template_id))?;
        if template.item_type != 22 || !matches!(template_id.0, 342..=345) {
            return Err(WorldError::InvalidSatelliteTemplate(template_id));
        }
        let zone = self
            .zones
            .get_mut(&zone_key)
            .ok_or(WorldError::ZoneNotFound)?;
        if zone
            .items
            .iter()
            .filter(|item| item.item_type == 22)
            .count()
            >= MAX_SATELLITES_PER_ZONE
        {
            return Err(WorldError::SatelliteLimitReached(zone_key));
        }
        let player = zone
            .players
            .get(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        let position = player.position;
        let clan_id = player.clan_id;
        let item = zone.add_map_item(
            &template,
            1,
            position,
            MapItemOwnership::satellite(player_id, clan_id),
            options,
            self.now_ms,
        )?;
        Ok(WorldResponse {
            updates: vec![WorldUpdate {
                recipients: zone.recipients(),
                event: WorldEvent::MapItemDropped {
                    zone: zone_key,
                    item: item.clone(),
                },
            }],
            location: Some(zone_key),
            map_items: vec![item],
        })
    }

    fn ensure_owned_map_item(
        &mut self,
        player_id: PlayerId,
        map_id: MapId,
        template_id: ItemTemplateId,
        quantity: i32,
        position: Position,
        options: Vec<ItemOption>,
    ) -> Result<WorldResponse, WorldError> {
        let zone_key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if zone_key.map_id != map_id {
            return Ok(WorldResponse {
                location: Some(zone_key),
                ..WorldResponse::default()
            });
        }
        let zone = self.zones.get(&zone_key).ok_or(WorldError::ZoneNotFound)?;
        if let Some(item) = zone
            .items
            .iter()
            .find(|item| item.template_id == template_id && item.owner == Some(player_id))
            .cloned()
        {
            return Ok(WorldResponse {
                location: Some(zone_key),
                map_items: vec![item],
                ..WorldResponse::default()
            });
        }
        self.drop_map_item(
            zone_key,
            template_id,
            quantity,
            position,
            Some(player_id),
            options,
        )
    }

    fn replace_pet_and_change_map(
        &mut self,
        mut pet: WorldPet,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
        position: Position,
    ) -> Result<WorldResponse, WorldError> {
        let checkpoint = self.clone();
        let result =
            self.try_replace_pet_and_change_map(&mut pet, map_id, preferred_zone, position);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn try_replace_pet_and_change_map(
        &mut self,
        pet: &mut WorldPet,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
        position: Position,
    ) -> Result<WorldResponse, WorldError> {
        pet.combat.validate().map_err(WorldError::Combat)?;
        if !pet.status.is_world_present() || pet.name.is_empty() {
            return Err(WorldError::PetUnavailable);
        }
        let master_id = pet.master_id;
        let current = self
            .location_of(master_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if current.map_id == map_id {
            return Err(WorldError::InvalidCatalog(
                "pet replacement requires a different destination map",
            ));
        }

        let removed_updates = match self.remove_pet(master_id) {
            Ok(response) => response.updates,
            Err(WorldError::PetNotFound(_)) => Vec::new(),
            Err(error) => return Err(error),
        };
        let master_position = self
            .zones
            .get(&current)
            .and_then(|zone| zone.players.get(&master_id))
            .map(|master| master.position)
            .ok_or(WorldError::PlayerNotFound)?;
        let status = pet.status;
        prepare_pet_near_master(pet, master_position, status);
        pet.owner_session_id = self.zones[&current].players[&master_id].session_id;
        self.zones
            .get_mut(&current)
            .ok_or(WorldError::ZoneNotFound)?
            .join_pet(pet.clone())?;

        let relocated = self.relocate(master_id, map_id, preferred_zone, Some(position))?;
        let mut updates = removed_updates;
        // The fresh pet was inserted only as transaction state, so clients
        // must not receive an exit for a pet they never saw in the old zone.
        updates.extend(relocated.updates.into_iter().filter(|update| {
            !matches!(
                update.event,
                WorldEvent::PetLeft {
                    master_id: event_master,
                    ..
                } if event_master == master_id
            ) && !matches!(
                update.event,
                WorldEvent::EggMinionLeft { owner_id, zone }
                    if owner_id == pet.id && zone == current
            )
        }));
        Ok(WorldResponse {
            updates,
            location: relocated.location,
            map_items: relocated.map_items,
        })
    }

    fn relocate(
        &mut self,
        player_id: PlayerId,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
        position: Option<Position>,
    ) -> Result<WorldResponse, WorldError> {
        let target = self.select_zone(map_id, preferred_zone)?;
        self.relocate_to(player_id, target, position)
    }

    fn relocate_to(
        &mut self,
        player_id: PlayerId,
        target: ZoneKey,
        position: Option<Position>,
    ) -> Result<WorldResponse, WorldError> {
        let checkpoint = self.clone();
        let result = self.try_relocate(player_id, target, position);
        if result.is_err() {
            *self = checkpoint;
        }
        result
    }

    fn try_relocate(
        &mut self,
        player_id: PlayerId,
        target: ZoneKey,
        position: Option<Position>,
    ) -> Result<WorldResponse, WorldError> {
        let old_key = self
            .location_of(player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if target == old_key {
            return match position {
                Some(position) => self.move_player(player_id, position),
                None => Ok(WorldResponse {
                    updates: Vec::new(),
                    location: Some(old_key),
                    map_items: Vec::new(),
                }),
            };
        }

        let (mut player, pet, companion, old_recipients, released_updates) = {
            let old_zone = self
                .zones
                .get_mut(&old_key)
                .ok_or(WorldError::ZoneNotFound)?;
            let held_by = old_zone
                .players
                .get(&player_id)
                .and_then(|player| player.held_by);
            let pet_held_by = old_zone.pets.get(&player_id).and_then(|pet| pet.held_by);
            let mut released_updates = old_zone.release_holds_by(player_id);
            for caster_id in held_by.into_iter().chain(pet_held_by) {
                released_updates.extend(old_zone.release_holds_by(caster_id));
            }
            let player = old_zone.leave(player_id)?;
            let pet = old_zone.leave_pet(player_id);
            let companion = old_zone.leave_companion(player_id);
            (
                player,
                pet,
                companion,
                old_zone.recipients(),
                released_updates,
            )
        };
        player.prepare_laser_at_ms = None;
        player.prepare_qckk_at_ms = None;
        player.prepare_bomb_at_ms = None;
        player.prepare_special_skill_at_ms = None;
        player.special_skill_template_id = None;
        player.special_skill_dir = None;
        player.special_skill_target = None;
        if let Some(position) = position {
            player.position = position;
        }
        let new_position = player.position;
        let player_actor = player.actor_context(old_key);
        let player_egg = player.egg_minion.clone();
        let transformed = player
            .chocolate_until_ms
            .is_some_and(|until| self.now_ms <= until);
        self.zones
            .get_mut(&target)
            .ok_or(WorldError::ZoneNotFound)?
            .join(player)?;
        let mut pet_left = None;
        let mut pet_joined = None;
        if let Some(mut pet) = pet {
            pet_left = Some(pet.clone());
            if pet.go_home_at_ms.is_some() {
                self.detached_pets.insert(player_id, pet);
            } else {
                pet.position = Position {
                    x: new_position.x.saturating_sub(50),
                    y: new_position.y,
                };
                self.zones
                    .get_mut(&target)
                    .expect("target zone existed during relocation")
                    .join_pet(pet.clone())?;
                pet_joined = Some(pet);
            }
        }
        let mut companion_left = None;
        let mut companion_joined = None;
        if let Some(mut companion) = companion {
            companion_left = Some(companion.clone());
            companion.place_near_master(new_position, 10);
            self.zones
                .get_mut(&target)
                .expect("target zone existed during relocation")
                .join_companion(companion.clone())?;
            companion_joined = Some(companion);
        }
        let new_recipients = self.zones[&target].recipients();
        self.player_locations.insert(player_id, target);
        let mut updates = released_updates;
        updates.extend(build_relocation_updates(
            old_key,
            target,
            player_id,
            new_position,
            player_actor,
            old_recipients,
            new_recipients,
            player_egg,
            (pet_left, pet_joined),
            (companion_left, companion_joined),
        ));
        if transformed {
            updates.push(WorldUpdate {
                recipients: self.zones[&target].recipients(),
                event: WorldEvent::CharacterAppearanceChanged {
                    player_id,
                    zone: target,
                    head: 412,
                    body: 413,
                    leg: 414,
                },
            });
        }
        Ok(WorldResponse {
            updates,
            location: Some(target),
            map_items: Vec::new(),
        })
    }

    fn select_zone(
        &self,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
    ) -> Result<ZoneKey, WorldError> {
        if nro_domain::is_home_map(map_id) {
            let home_zero = ZoneKey {
                map_id,
                zone_id: ZoneId(0),
            };
            if self.zones.contains_key(&home_zero) {
                return Ok(home_zero);
            }
        }
        if let Some(zone_id) = preferred_zone {
            let key = ZoneKey { map_id, zone_id };
            let zone = self.zones.get(&key).ok_or(WorldError::ZoneNotFound)?;
            if zone.has_capacity() {
                return Ok(key);
            }
        }
        self.zones
            .iter()
            .filter(|(key, zone)| key.map_id == map_id && zone.has_capacity())
            .map(|(key, _)| *key)
            .min()
            .ok_or(WorldError::NoAvailableZone(map_id))
    }

    fn select_pet_home_zone(&self, map_id: MapId) -> Option<ZoneKey> {
        self.zones
            .keys()
            .filter(|key| key.map_id == map_id)
            .copied()
            .min()
    }

    fn expire_detached_pet_eggs(&mut self) -> Vec<WorldUpdate> {
        let mut updates = Vec::new();
        for (master_id, pet) in &mut self.detached_pets {
            if pet.egg_minion.as_ref().is_some_and(|minion| {
                minion
                    .expires_at_ms
                    .is_some_and(|until| self.now_ms >= until)
            }) {
                pet.egg_minion = None;
                if let Some(zone) = self.player_locations.get(master_id) {
                    updates.push(WorldUpdate {
                        recipients: vec![*master_id],
                        event: WorldEvent::EggMinionDied {
                            owner_id: pet.id,
                            zone: *zone,
                        },
                    });
                }
            }
        }
        updates
    }

    fn finish_due_pet_home_transitions(&mut self) -> Vec<WorldUpdate> {
        let mut due: Vec<(Option<ZoneKey>, PlayerId)> = self
            .zones
            .iter()
            .flat_map(|(key, zone)| {
                zone.pets.iter().filter_map(|(master_id, pet)| {
                    pet.go_home_at_ms
                        .is_some_and(|deadline| self.now_ms >= deadline)
                        .then_some((Some(*key), *master_id))
                })
            })
            .collect();
        due.extend(self.detached_pets.iter().filter_map(|(master_id, pet)| {
            pet.go_home_at_ms
                .is_some_and(|deadline| self.now_ms >= deadline)
                .then_some((None, *master_id))
        }));

        let mut updates = Vec::new();
        for (source_key, master_id) in due {
            let (mut pet, old_recipients) = if let Some(source_key) = source_key {
                let source = self
                    .zones
                    .get_mut(&source_key)
                    .expect("pet source zone existed when GOHOME became due");
                let pet = source
                    .leave_pet(master_id)
                    .expect("due GOHOME pet still existed in its source zone");
                (pet, Some(source.recipients()))
            } else {
                let pet = self
                    .detached_pets
                    .remove(&master_id)
                    .expect("due detached GOHOME pet still existed");
                (pet, None)
            };
            pet.go_home_at_ms = None;
            pet.status = PetStatus::GoHome;
            pet.last_home_move_at_ms = None;
            pet.home_direction = -1;
            let had_egg = pet.egg_minion.is_some();
            if pet.egg_minion.as_ref().is_some_and(|minion| {
                minion
                    .expires_at_ms
                    .is_some_and(|until| self.now_ms >= until)
            }) {
                pet.egg_minion = None;
            }

            if let (Some(source_key), Some(recipients)) = (source_key, old_recipients) {
                if had_egg {
                    updates.push(egg_minion_left_update(
                        pet.id,
                        source_key,
                        recipients.clone(),
                    ));
                }
                updates.push(WorldUpdate {
                    recipients,
                    event: WorldEvent::PetLeft {
                        master_id,
                        pet_id: pet.id,
                        zone: source_key,
                        actor: pet.actor_context(source_key),
                    },
                });
            }

            let Some(target_key) = self.select_pet_home_zone(pet.home_map_id) else {
                continue;
            };
            let target = self
                .zones
                .get_mut(&target_key)
                .expect("selected pet home zone existed");
            target
                .join_home_pet(pet.clone())
                .expect("a master cannot own two live pets");
            updates.push(pet_joined_update(&pet, target_key, target.recipients()));
            if let Some(minion) = &pet.egg_minion {
                updates.push(egg_minion_spawn_update(
                    pet.id,
                    minion,
                    target_key,
                    target.recipients(),
                ));
            }
        }
        updates
    }

    pub fn advance_time(&mut self, elapsed: Duration) -> Vec<WorldUpdate> {
        self.now_ms = self
            .now_ms
            .saturating_add(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX));
        let mut updates = self.resolve_map_item_claims();
        updates.extend(self.expire_detached_pet_eggs());
        updates.extend(self.update_pet_point_recovery());
        updates.extend(self.finish_due_pet_home_transitions());
        let expired_boss_ids: Vec<_> = self
            .boss_locations
            .iter()
            .filter_map(|(&boss_id, zone_key)| {
                let boss = self.zones.get(zone_key)?.bosses.get(&boss_id)?;
                (boss.alive
                    && boss.phase().lifetime_ms.is_some_and(|lifetime| {
                        self.now_ms.saturating_sub(boss.spawned_at_ms) >= lifetime
                    }))
                .then_some(boss_id)
            })
            .collect();
        for boss_id in expired_boss_ids {
            let is_companion = self
                .boss_locations
                .get(&boss_id)
                .and_then(|k| self.zones.get(k))
                .and_then(|z| z.bosses.get(&boss_id))
                .is_some_and(|b| b.phase().appear_type == WorldBossAppearType::AppearWithAnother);
            if is_companion {
                continue;
            }
            let mut visited = HashSet::new();
            self.despawn_boss_companions(boss_id, &mut visited, &mut updates);
        }
        let mut joined_bosses = Vec::new();
        let mut pet_killed_bosses = Vec::new();
        let mut managed_pet_owners = HashSet::new();
        let mut mafuba_casters = HashMap::new();
        for (&player_id, zone_key) in &self.player_locations {
            let Some(player) = self
                .zones
                .get(zone_key)
                .and_then(|zone| zone.players.get(&player_id))
            else {
                continue;
            };
            if player.owner_pet_updates_active {
                managed_pet_owners.insert(player_id);
            }
            if let Some(skill) = player.skills.get(&SkillTemplateId(26)) {
                mafuba_casters.insert(
                    player_id,
                    MafubaCasterStats {
                        max_hp: player.combat.max_hp,
                        point: skill.spec.point,
                        type_item: player.mafuba_type_item,
                        revive_protection_until_ms: player.revive_protection_until_ms(),
                    },
                );
            }
        }
        let mut active_keys = std::mem::take(&mut self.active_tick_scratch);
        self.zones.active_keys(&mut active_keys);
        for key in &active_keys {
            let Some(zone) = self.zones.get_mut_raw(key) else {
                self.zones.deactivate(key);
                continue;
            };
            if !zone.needs_update() {
                self.zones.deactivate(key);
                continue;
            }
            let update_start = updates.len();
            updates.extend(zone.update(
                self.now_ms,
                self.combat_enabled,
                &mafuba_casters,
                &mut self.random,
            ));
            updates.extend(zone.update_bosses(
                self.now_ms,
                &mut joined_bosses,
                self.combat_enabled,
                &mut self.random,
            ));
            if managed_pet_owners.is_empty() {
                updates.extend(zone.update_pets(
                    self.now_ms,
                    &mut pet_killed_bosses,
                    self.combat_enabled,
                ));
            } else {
                updates.extend(zone.update_unowned_pets(
                    self.now_ms,
                    &mut pet_killed_bosses,
                    self.combat_enabled,
                    &managed_pet_owners,
                ));
            }
            if updates[update_start..].iter().any(|update| {
                matches!(
                    &update.event,
                    WorldEvent::PlayerDamaged { died: true, .. }
                        | WorldEvent::BossPlayerDamaged { died: true, .. }
                        | WorldEvent::BossPetDamaged { died: true, .. }
                        | WorldEvent::PetPlayerDamaged { died: true, .. }
                        | WorldEvent::PlayerPetDamaged { died: true, .. }
                        | WorldEvent::PetDamaged { died: true, .. }
                        | WorldEvent::BossDamaged { died: true, .. }
                        | WorldEvent::PetBossDamaged { died: true, .. }
                        | WorldEvent::EggMinionKilledBoss { .. }
                        | WorldEvent::PlayerVitalsChanged { hp: Some(0), .. }
                        | WorldEvent::PetVitalsChanged { hp: 0, .. }
                        | WorldEvent::EggMinionAttackedPlayer { target_hp: 0, .. }
                )
            }) {
                updates.extend(zone.update_skill_effects(self.now_ms));
            }
            if !zone.needs_update() {
                self.zones.deactivate(key);
            }
        }
        self.active_tick_scratch = active_keys;
        if self.combat_enabled {
            let due_special_skills: Vec<_> = self
                .player_locations
                .iter()
                .filter_map(|(&player_id, zone_key)| {
                    let player = self.zones.get(zone_key)?.players.get(&player_id)?;
                    let started_at_ms = player.prepare_special_skill_at_ms?;
                    let template_id = player.special_skill_template_id?;
                    (player.combat.alive()
                        && (2_000..=10_000).contains(&self.now_ms.saturating_sub(started_at_ms)))
                    .then_some((player.id, template_id))
                })
                .collect();
            for (player_id, template_id) in due_special_skills {
                match self.execute_skill_not_focus(player_id, template_id, 21, None, None) {
                    Ok(response) => updates.extend(response.updates),
                    Err(_) => {
                        if let Some(player) = self
                            .location_of(player_id)
                            .and_then(|key| self.zones.get_mut(&key))
                            .and_then(|zone| zone.players.get_mut(&player_id))
                        {
                            player.prepare_special_skill_at_ms = None;
                            player.special_skill_template_id = None;
                            player.special_skill_dir = None;
                            player.special_skill_target = None;
                        }
                    }
                }
            }
        }
        let mut cleanup_visited = HashSet::new();
        for (boss_id, companion_ids) in pet_killed_bosses {
            if !cleanup_visited.insert(boss_id) {
                continue;
            }
            self.despawn_boss_companion_ids(&companion_ids, &mut cleanup_visited, &mut updates);
        }
        let mut visited = HashSet::new();
        for (boss_id, zone) in joined_bosses {
            self.spawn_boss_companions(boss_id, zone, &mut visited, &mut updates);
        }
        isolate_private_home_updates(&mut updates);
        self.stamp_pet_updates(&mut updates);
        self.stamp_combat_observations(&mut updates);
        updates
    }
}

fn isolate_private_home_updates(updates: &mut [WorldUpdate]) {
    for update in updates {
        let Some(allowed_owner) = private_home_event_owner(&update.event) else {
            continue;
        };
        match allowed_owner {
            Some(owner_id) => update.recipients.retain(|recipient| *recipient == owner_id),
            None => update.recipients.clear(),
        }
    }
}

fn private_home_event_owner(event: &WorldEvent) -> Option<Option<PlayerId>> {
    let zone = match event {
        WorldEvent::PlayerJoined { zone, .. }
        | WorldEvent::PlayerLeft { zone, .. }
        | WorldEvent::PlayerMoved { zone, .. }
        | WorldEvent::PetJoined { zone, .. }
        | WorldEvent::PetLeft { zone, .. }
        | WorldEvent::PetStateObserved { zone, .. }
        | WorldEvent::PetPointsRecovered { zone, .. }
        | WorldEvent::PetMoved { zone, .. }
        | WorldEvent::PetRevived { zone, .. }
        | WorldEvent::PetRevivalChat { zone, .. }
        | WorldEvent::PetHomePatrolChat { zone, .. }
        | WorldEvent::PetStatusChanged { zone, .. }
        | WorldEvent::PlayerPkChanged { zone, .. }
        | WorldEvent::PlayerFlagChanged { zone, .. }
        | WorldEvent::PetAppearanceChanged { zone, .. }
        | WorldEvent::CompanionJoined { zone, .. }
        | WorldEvent::CompanionLeft { zone, .. }
        | WorldEvent::CompanionMoved { zone, .. }
        | WorldEvent::CompanionAppearanceChanged { zone, .. }
        | WorldEvent::PlayerVitalsChanged { zone, .. }
        | WorldEvent::PlayerSkillPointsChanged { zone, .. }
        | WorldEvent::PlayerHealAnimation { zone, .. }
        | WorldEvent::PlayerHpObserved { zone, .. }
        | WorldEvent::OwnerPointsRefreshed { zone, .. }
        | WorldEvent::OwnerPointsRecovered { zone, .. }
        | WorldEvent::ChargingPointsRecovered { zone, .. }
        | WorldEvent::MobDamaged { zone, .. }
        | WorldEvent::PetMobDamaged { zone, .. }
        | WorldEvent::PetPlayerDamaged { zone, .. }
        | WorldEvent::PlayerPetDamaged { zone, .. }
        | WorldEvent::BossDamaged { zone, .. }
        | WorldEvent::PetBossDamaged { zone, .. }
        | WorldEvent::BossPlayerDamaged { zone, .. }
        | WorldEvent::BossPetDamaged { zone, .. }
        | WorldEvent::PlayerDeathEffectRemoved { zone, .. }
        | WorldEvent::PlayerDied { zone, .. }
        | WorldEvent::PlayerDamaged { zone, .. }
        | WorldEvent::PetDamaged { zone, .. }
        | WorldEvent::PlayerRevived { zone, .. }
        | WorldEvent::MapItemDropped { zone, .. }
        | WorldEvent::MapItemPicked { zone, .. }
        | WorldEvent::MapItemDisappeared { zone, .. }
        | WorldEvent::SatelliteVitalsRestored { zone, .. }
        | WorldEvent::ActorChat { zone, .. }
        | WorldEvent::SolarFlare { zone, .. }
        | WorldEvent::EffectApplied { zone, .. }
        | WorldEvent::EffectRemoved { zone, .. }
        | WorldEvent::MobEffectApplied { zone, .. }
        | WorldEvent::CharacterAppearanceChanged { zone, .. }
        | WorldEvent::PlayerItemTimerChanged { zone, .. }
        | WorldEvent::WhistleStatsChanged { zone, .. }
        | WorldEvent::PetVitalsChanged { zone, .. }
        | WorldEvent::PetSkillUsed { zone, .. }
        | WorldEvent::PetRechargeStarted { zone, .. }
        | WorldEvent::PetRechargeStopped { zone, .. }
        | WorldEvent::PetRecharged { zone, .. }
        | WorldEvent::PetChat { zone, .. }
        | WorldEvent::MonkeyPreparing { zone, .. }
        | WorldEvent::MonkeyCastStarted { zone, .. }
        | WorldEvent::MonkeyPreparationFinished { zone, .. }
        | WorldEvent::SkillActivated { zone, .. }
        | WorldEvent::MonkeyTransformed { zone, .. }
        | WorldEvent::MonkeyAppearanceObserved { zone, .. }
        | WorldEvent::MonkeyReverted { zone, .. }
        | WorldEvent::EggMinionSpawned { zone, .. }
        | WorldEvent::EggMinionDied { zone, .. }
        | WorldEvent::EggMinionLeft { zone, .. }
        | WorldEvent::EggMinionAttackedMob { zone, .. }
        | WorldEvent::EggMinionAttackedPlayer { zone, .. }
        | WorldEvent::EggMinionKilledBoss { zone, .. }
        | WorldEvent::BombPrepared { zone, .. }
        | WorldEvent::SkillCharging { zone, .. }
        | WorldEvent::SpecialSkillCharged { zone, .. }
        | WorldEvent::SpecialSkillFired { zone, .. }
        | WorldEvent::PlayerTeleported { zone, .. }
        | WorldEvent::SkillPrepared { zone, .. } => *zone,
        _ => return None,
    };
    if !nro_domain::is_home_map(zone.map_id) {
        return None;
    }
    let owner = match event {
        WorldEvent::PlayerLeft { .. } | WorldEvent::PetLeft { .. } | WorldEvent::MapItemDisappeared { .. } => {
            None
        }
        WorldEvent::MapItemDropped { item, .. } => item.owner,
        WorldEvent::PlayerJoined { player_id, .. }
        | WorldEvent::PlayerMoved { player_id, .. }
        | WorldEvent::PlayerPkChanged { player_id, .. }
        | WorldEvent::PlayerFlagChanged { player_id, .. }
        | WorldEvent::PlayerVitalsChanged { player_id, .. }
        | WorldEvent::PlayerSkillPointsChanged { player_id, .. }
        | WorldEvent::PlayerHpObserved { player_id, .. }
        | WorldEvent::OwnerPointsRefreshed { player_id, .. }
        | WorldEvent::OwnerPointsRecovered { player_id, .. }
        | WorldEvent::ChargingPointsRecovered { player_id, .. }
        | WorldEvent::MobDamaged { player_id, .. }
        | WorldEvent::BossDamaged { player_id, .. }
        | WorldEvent::PlayerDeathEffectRemoved { player_id, .. }
        | WorldEvent::PlayerDied { player_id, .. }
        | WorldEvent::PlayerRevived { player_id, .. }
        | WorldEvent::MapItemPicked { player_id, .. }
        | WorldEvent::SatelliteVitalsRestored { player_id, .. }
        | WorldEvent::EffectRemoved { player_id, .. }
        | WorldEvent::CharacterAppearanceChanged { player_id, .. }
        | WorldEvent::PlayerItemTimerChanged { player_id, .. }
        | WorldEvent::WhistleStatsChanged { player_id, .. }
        | WorldEvent::MonkeyPreparing { player_id, .. }
        | WorldEvent::MonkeyCastStarted { player_id, .. }
        | WorldEvent::MonkeyPreparationFinished { player_id, .. }
        | WorldEvent::SkillActivated { player_id, .. }
        | WorldEvent::MonkeyTransformed { player_id, .. }
        | WorldEvent::MonkeyAppearanceObserved { player_id, .. }
        | WorldEvent::MonkeyReverted { player_id, .. }
        | WorldEvent::BombPrepared { player_id, .. }
        | WorldEvent::SkillCharging { player_id, .. }
        | WorldEvent::SpecialSkillCharged { player_id, .. }
        | WorldEvent::SpecialSkillFired { player_id, .. }
        | WorldEvent::PlayerTeleported { player_id, .. }
        | WorldEvent::SkillPrepared { player_id, .. } => Some(*player_id),
        WorldEvent::PetJoined { master_id, .. }
        | WorldEvent::PetStateObserved { master_id, .. }
        | WorldEvent::PetPointsRecovered { master_id, .. }
        | WorldEvent::PetMoved { master_id, .. }
        | WorldEvent::PetRevived { master_id, .. }
        | WorldEvent::PetRevivalChat { master_id, .. }
        | WorldEvent::PetHomePatrolChat { master_id, .. }
        | WorldEvent::PetStatusChanged { master_id, .. }
        | WorldEvent::PetAppearanceChanged { master_id, .. }
        | WorldEvent::CompanionJoined { master_id, .. }
        | WorldEvent::CompanionLeft { master_id, .. }
        | WorldEvent::CompanionMoved { master_id, .. }
        | WorldEvent::CompanionAppearanceChanged { master_id, .. }
        | WorldEvent::PetMobDamaged { master_id, .. }
        | WorldEvent::PetPlayerDamaged { master_id, .. }
        | WorldEvent::PlayerPetDamaged { master_id, .. }
        | WorldEvent::PetBossDamaged { master_id, .. }
        | WorldEvent::BossPetDamaged { master_id, .. }
        | WorldEvent::PetDamaged { master_id, .. }
        | WorldEvent::PetVitalsChanged { master_id, .. }
        | WorldEvent::PetSkillUsed { master_id, .. }
        | WorldEvent::PetRecharged { master_id, .. } => Some(*master_id),
        WorldEvent::PetRechargeStarted { pet_id, .. }
        | WorldEvent::PetRechargeStopped { pet_id, .. }
        | WorldEvent::PetChat { pet_id, .. } => Some(PlayerId(pet_id.0.abs())),
        WorldEvent::ActorChat { actor_id, .. } => Some(PlayerId(actor_id.0.abs())),
        WorldEvent::PlayerHealAnimation { caster_id, .. }
        | WorldEvent::SolarFlare { caster_id, .. }
        | WorldEvent::EffectApplied { caster_id, .. }
        | WorldEvent::MobEffectApplied { caster_id, .. } => Some(*caster_id),
        WorldEvent::BossPlayerDamaged { target_id, .. }
        | WorldEvent::PlayerDamaged { target_id, .. } => Some(*target_id),
        WorldEvent::EggMinionSpawned { owner_id, .. }
        | WorldEvent::EggMinionDied { owner_id, .. }
        | WorldEvent::EggMinionLeft { owner_id, .. }
        | WorldEvent::EggMinionAttackedMob { owner_id, .. }
        | WorldEvent::EggMinionAttackedPlayer { owner_id, .. }
        | WorldEvent::EggMinionKilledBoss { owner_id, .. } => Some(PlayerId(owner_id.0.abs())),
        _ => return None,
    };
    Some(owner)
}

fn pet_state_observed_update(pet: &WorldPet, zone: ZoneKey) -> WorldUpdate {
    WorldUpdate {
        recipients: Vec::new(),
        event: WorldEvent::PetStateObserved {
            master_id: pet.master_id,
            zone,
            actor: pet.actor_context(zone),
            hp: pet.combat.hp,
            mp: pet.combat.mp,
            status: pet.status,
            combat_version: pet.combat_version,
        },
    }
}

fn pet_joined_update(pet: &WorldPet, zone: ZoneKey, recipients: Vec<PlayerId>) -> WorldUpdate {
    WorldUpdate {
        recipients,
        event: WorldEvent::PetJoined {
            master_id: pet.master_id,
            pet_id: pet.id,
            zone,
            actor: pet.actor_context(zone),
            position: pet.position,
            name: pet.name.clone(),
            gender: pet.gender,
            head: pet.head,
            body: pet.body,
            leg: pet.leg,
            level: pet.level,
            aura: pet.aura,
            spaceship_model: pet.spaceship_model,
            hp: pet.combat.hp,
            max_hp: pet.combat.max_hp,
            pk_type: pet.targeting.pk_type,
            flag: pet.targeting.flag,
            flag_bag: pet.equipment_effects.flag_bag.unwrap_or(-1),
            mount_id: pet.equipment_effects.mount_id.unwrap_or(-1),
        },
    }
}

fn egg_minion_spawn_update(
    owner_id: PlayerId,
    minion: &WorldEggMinion,
    zone: ZoneKey,
    recipients: Vec<PlayerId>,
) -> WorldUpdate {
    WorldUpdate {
        recipients,
        event: WorldEvent::EggMinionSpawned {
            owner_id,
            zone,
            template_id: minion.template_id,
            hp: minion.hp,
        },
    }
}

fn egg_minion_left_update(
    owner_id: PlayerId,
    zone: ZoneKey,
    recipients: Vec<PlayerId>,
) -> WorldUpdate {
    WorldUpdate {
        recipients,
        event: WorldEvent::EggMinionLeft { owner_id, zone },
    }
}

fn companion_joined_update(
    companion: &WorldCompanion,
    zone: ZoneKey,
    recipients: Vec<PlayerId>,
) -> WorldUpdate {
    WorldUpdate {
        recipients,
        event: WorldEvent::CompanionJoined {
            master_id: companion.master_id,
            companion_id: companion.id,
            zone,
            position: companion.position,
            name: companion.name.clone(),
            gender: companion.gender,
            head: companion.head,
            body: companion.body,
            leg: companion.leg,
            level: companion.level,
            hp: companion.hp,
            max_hp: companion.max_hp,
            pk_type: companion.pk_type,
            flag: companion.flag,
        },
    }
}

fn pet_status_update(pet: &WorldPet, zone: ZoneKey, status: PetStatus) -> WorldUpdate {
    WorldUpdate {
        recipients: vec![pet.master_id],
        event: WorldEvent::PetStatusChanged {
            master_id: pet.master_id,
            pet_id: pet.id,
            zone,
            status,
            actor: pet.actor_context(zone),
        },
    }
}

fn pet_status_response(pet: &WorldPet, zone: ZoneKey, status: PetStatus) -> WorldResponse {
    WorldResponse {
        updates: vec![pet_status_update(pet, zone, status)],
        location: Some(zone),
        map_items: Vec::new(),
    }
}

pub(crate) fn boss_appearance_update(boss: &WorldBoss, zone: ZoneKey) -> Option<WorldUpdate> {
    let suppress_second_phase =
        boss.phase_index == 1 && matches!(boss.legacy_id(), -321 | -319..=-311 | -27..=-23);
    if boss.definition.notify_disabled || suppress_second_phase {
        return None;
    }
    Some(WorldUpdate {
        recipients: Vec::new(),
        event: WorldEvent::BossAppeared {
            boss_id: boss.id,
            zone,
            name: boss.name.clone(),
        },
    })
}

pub(crate) fn boss_joined_update(
    boss: &WorldBoss,
    zone: ZoneKey,
    recipients: Vec<PlayerId>,
    now_ms: u64,
) -> WorldUpdate {
    let [head, body, leg] = boss.transformation_parts(now_ms);
    WorldUpdate {
        recipients,
        event: WorldEvent::BossJoined {
            boss_id: boss.id,
            zone,
            position: boss.position,
            name: boss.name.clone(),
            gender: boss.gender,
            head,
            body,
            leg,
            flag_bag: boss.flag_bag,
            aura: boss.aura,
            effect_front: boss.effect_front,
            pk_type: boss.effective_pk_type(),
            flag: boss.flag,
            phase_index: boss.phase_index,
            hp: boss.hp,
            max_hp: boss.max_hp,
        },
    }
}

pub(crate) fn append_boss_respawn_updates(
    boss: &mut WorldBoss,
    zone: ZoneKey,
    recipients: &[PlayerId],
    now_ms: u64,
    updates: &mut Vec<WorldUpdate>,
) {
    respawn_boss_state(boss, now_ms);
    updates.push(boss_joined_update(boss, zone, recipients.to_vec(), now_ms));
    updates.extend(boss_appearance_update(boss, zone));
    if let Some(text) = boss.phase().start_chat.first() {
        updates.push(WorldUpdate {
            recipients: recipients.to_vec(),
            event: WorldEvent::BossChat {
                boss_id: boss.id,
                zone,
                text: clean_boss_chat(text),
            },
        });
    }
}

fn next_boss_phase(boss: &WorldBoss) -> usize {
    let mut next_phase = boss.phase_index.saturating_add(1);
    if next_phase >= boss.definition.phases.len()
        || boss
            .definition
            .phases
            .get(next_phase)
            .is_none_or(|phase| phase.map_id != boss.zone.map_id)
    {
        next_phase = 0;
    }
    next_phase
}

pub(crate) fn respawn_boss_state(boss: &mut WorldBoss, now_ms: u64) {
    let next_phase = next_boss_phase(boss);
    let phase = boss
        .definition
        .phases
        .get(next_phase)
        .expect("boss definition always contains at least one phase");
    boss.phase_index = next_phase;
    boss.name.clone_from(&phase.name);
    boss.gender = phase.gender;
    boss.head = phase.head;
    boss.body = phase.body;
    boss.leg = phase.leg;
    boss.flag_bag = phase.flag_bag;
    boss.aura = phase.aura;
    boss.effect_front = phase.effect_front;
    boss.flag = phase.flag;
    boss.attack = phase.attack;
    boss.max_hp = phase.max_hp;
    boss.hp = phase.max_hp;
    boss.attack = boss.scaled_broly_attack(boss.attack);
    boss.reset_super_broly_spawn_hp(now_ms);
    boss.alive = true;
    if let Some(role) = boss_ginyu_role(boss.legacy_id()) {
        boss.state = if role == GinyuRole::So4 {
            BossState::Active
        } else {
            BossState::Waiting
        };
    }
    boss.blinded_until_ms = None;
    boss.teleport_blinded_until_ms = None;
    boss.sleep_until_ms = None;
    boss.sleep_caster_id = None;
    boss.held_until_ms = None;
    boss.held_by = None;
    boss.chocolate_until_ms = None;
    boss.mafuba_seal = None;
    boss.selected_skill_id = None;
    boss.selected_skill_index = None;
    boss.skill_last_used_at_ms.clear();
    boss.last_skill_selection_at_ms = None;
    boss.skill_selection_count = 0;
    boss.cadich_monkey_preparation = None;
    boss.monkey_until_ms = None;
    boss.monkey_level = 0;
    boss.monkey_head = None;
    boss.monkey_base_max_hp = None;
    boss.monkey_base_attack = None;
    boss.critical_after_teleport = false;
    boss.holding_until_ms = None;
    boss.spawned_at_ms = now_ms;
    boss.last_attack_at_ms = now_ms;
    boss.last_move_at_ms = now_ms;
    boss.attack_count = 0;
    boss.respawn_at_ms = None;
    boss.last_attack_at_ms = 0;
    boss.last_chat_at_ms = now_ms;
    boss.last_special_ms = now_ms;
    boss.middle_chat_index = 0;
}

pub(crate) fn mark_boss_dead(boss: &mut WorldBoss, now_ms: u64) {
    let respawn_delay_ms = boss.phase().respawn_delay_ms;
    boss.cadich_monkey_preparation = None;
    boss.hp = 0;
    boss.alive = false;
    boss.blinded_until_ms = None;
    boss.teleport_blinded_until_ms = None;
    boss.sleep_until_ms = None;
    boss.sleep_caster_id = None;
    boss.held_until_ms = None;
    boss.held_by = None;
    boss.chocolate_until_ms = None;
    boss.mafuba_seal = None;
    boss.critical_after_teleport = false;
    boss.respawn_at_ms = Some(now_ms.saturating_add(respawn_delay_ms));
}

pub(crate) fn clean_boss_chat(text: &str) -> String {
    let Some(rest) = text.strip_prefix('|') else {
        return text.to_owned();
    };
    rest.find('|')
        .map_or_else(|| text.to_owned(), |index| rest[index + 1..].to_owned())
}

fn prepare_pet_near_master(pet: &mut WorldPet, master_position: Position, status: PetStatus) {
    pet.status = status;
    pet.position = Position {
        x: master_position.x.saturating_sub(50),
        y: master_position.y,
    };
    pet.last_home_move_at_ms = None;
    pet.home_direction = -1;
}

#[allow(clippy::too_many_arguments)]
fn build_relocation_updates(
    old_key: ZoneKey,
    target: ZoneKey,
    player_id: PlayerId,
    position: Position,
    player_actor: PlayerActorContext,
    old_recipients: Vec<PlayerId>,
    new_recipients: Vec<PlayerId>,
    player_egg: Option<WorldEggMinion>,
    (pet_left, pet_joined): (Option<WorldPet>, Option<WorldPet>),
    (companion_left, companion_joined): (Option<WorldCompanion>, Option<WorldCompanion>),
) -> Vec<WorldUpdate> {
    let arriving_observers = new_recipients
        .iter()
        .copied()
        .filter(|recipient| *recipient != player_id)
        .collect::<Vec<_>>();
    let mut updates = vec![WorldUpdate {
        recipients: old_recipients.clone(),
        event: WorldEvent::PlayerLeft {
            player_id,
            zone: old_key,
            actor: player_actor.clone(),
        },
    }];
    if player_egg.is_some() {
        updates.insert(
            0,
            egg_minion_left_update(player_id, old_key, old_recipients.clone()),
        );
    }
    if let Some(pet) = pet_left {
        updates.insert(
            0,
            WorldUpdate {
                recipients: old_recipients.clone(),
                event: WorldEvent::PetLeft {
                    master_id: player_id,
                    pet_id: pet.id,
                    zone: old_key,
                    actor: pet.actor_context(old_key),
                },
            },
        );
        if pet.egg_minion.is_some() {
            updates.insert(
                0,
                egg_minion_left_update(pet.id, old_key, old_recipients.clone()),
            );
        }
    }
    if let Some(companion) = companion_left {
        updates.insert(
            0,
            WorldUpdate {
                recipients: old_recipients,
                event: WorldEvent::CompanionLeft {
                    master_id: player_id,
                    companion_id: companion.id,
                    zone: old_key,
                },
            },
        );
    }
    let pet_egg_spawn = pet_joined.as_ref().and_then(|pet| {
        pet.egg_minion.as_ref().map(|minion| {
            egg_minion_spawn_update(pet.id, minion, target, arriving_observers.clone())
        })
    });
    if let Some(pet) = pet_joined {
        updates.push(WorldUpdate {
            recipients: new_recipients.clone(),
            event: WorldEvent::PetJoined {
                master_id: player_id,
                pet_id: pet.id,
                zone: target,
                actor: pet.actor_context(target),
                position: pet.position,
                name: pet.name,
                gender: pet.gender,
                head: pet.head,
                body: pet.body,
                leg: pet.leg,
                level: pet.level,
                aura: pet.aura,
                spaceship_model: pet.spaceship_model,
                hp: pet.combat.hp,
                max_hp: pet.combat.max_hp,
                pk_type: pet.targeting.pk_type,
                flag: pet.targeting.flag,
                flag_bag: pet.equipment_effects.flag_bag.unwrap_or(-1),
                mount_id: pet.equipment_effects.mount_id.unwrap_or(-1),
            },
        });
    }
    if let Some(companion) = companion_joined {
        updates.push(companion_joined_update(
            &companion,
            target,
            new_recipients.clone(),
        ));
    }
    updates.push(WorldUpdate {
        recipients: new_recipients,
        event: WorldEvent::PlayerJoined {
            player_id,
            zone: target,
            actor: PlayerActorContext {
                zone: target,
                ..player_actor
            },
            position,
        },
    });
    if let Some(update) = pet_egg_spawn {
        updates.push(update);
    }
    if let Some(minion) = &player_egg {
        updates.push(egg_minion_spawn_update(
            player_id,
            minion,
            target,
            arriving_observers,
        ));
    }
    updates
}

fn map_item_for_player(
    zone: &Zone,
    player_id: PlayerId,
    wire_item_id: i16,
) -> Result<&MapItem, WorldError> {
    let target_id = i32::from(wire_item_id);
    let item = zone
        .items
        .iter()
        .find(|item| {
            item.id == target_id || (target_id < 0 && item.id == (wire_item_id as u16 as i32))
        })
        .ok_or(WorldError::MapItemNotFound(wire_item_id))?;
    if item.item_type == 22 {
        return Err(WorldError::MapItemUnpickable(item.id));
    }
    if item
        .owner
        .is_some_and(|owner| !java_item_owner_matches(owner, player_id))
    {
        return Err(WorldError::MapItemOwnedByAnotherPlayer(item.id));
    }
    Ok(item)
}

pub(crate) fn position_within_satellite_radius(player: Position, satellite: Position) -> bool {
    let dx = i64::from(player.x) - i64::from(satellite.x);
    let dy = i64::from(player.y) - i64::from(satellite.y);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
        < SATELLITE_RADIUS.saturating_mul(SATELLITE_RADIUS)
}

fn java_item_owner_matches(owner: PlayerId, player_id: PlayerId) -> bool {
    let owner_wire = i32::try_from(owner.0).unwrap_or_else(|_| {
        let bytes = owner.0.to_be_bytes();
        i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
    });
    let normalized = if owner.0 > 100_000_000 {
        1_000_000_000_i32.wrapping_sub(owner_wire).wrapping_abs()
    } else {
        owner_wire.wrapping_abs()
    };
    i64::from(normalized) == player_id.0 || owner == player_id
}

fn map_item_remains_after_pick(map_id: MapId, template_id: ItemTemplateId) -> bool {
    matches!((map_id.0, template_id.0), (21..=23, 74) | (42..=44, 78))
}

#[derive(Clone, Copy)]
struct PreparedMobAttack {
    skill_template_id: SkillTemplateId,
    skill_id: i16,
    skill_point: u8,
    mana_cost: i64,
    damage: i64,
    critical: bool,
    mob_level: i8,
    mob_max_hp: i64,
    mob_max_potential: i64,
    elite_retaliates: bool,
    needs_snap: bool,
}

struct MobRetaliation {
    damage: i64,
    hp_remaining: i64,
    died: bool,
    combat_version: u64,
    session_id: u64,
}

struct CommittedMobAttack {
    attacker_mp: i64,
    side_updates: Vec<WorldUpdate>,
    retaliation: Option<MobRetaliation>,
}

fn prepare_mob_attack(
    zone: &Zone,
    key: ZoneKey,
    player_id: PlayerId,
    mob_index: i16,
    now_ms: u64,
) -> Result<PreparedMobAttack, WorldError> {
    let player = zone
        .players
        .get(&player_id)
        .ok_or(WorldError::PlayerNotFound)?;
    player.ensure_attack_stamina()?;
    let skill_template_id = player.selected_skill.ok_or(WorldError::SkillNotSelected)?;
    let skill = player.selected_active_skill()?;
    let mana_cost = ensure_player_attack_skill_ready(player, skill, now_ms)?;
    let mob = zone
        .mobs
        .iter()
        .find(|mob| mob.index == mob_index)
        .ok_or(WorldError::MobNotFound(mob_index))?;
    if !mob.alive {
        return Err(WorldError::MobDead(mob_index));
    }
    let attack_range = java_skill_attack_range(skill_template_id).saturating_add(150);
    let mut needs_snap = false;
    if !within_range(player.position, mob.position, attack_range) {
        if player.effects.endurance() || within_range(player.position, mob.position, 500) {
            needs_snap = true;
        } else {
            return Err(WorldError::TargetOutOfRange);
        }
    }
    let critical = if skill_template_id.0 == 20 {
        true
    } else {
        player_attack_critical(player, now_ms, player_id.0, i64::from(mob_index))
    };
    let variance = deterministic_variance(now_ms, player_id.0, i64::from(mob_index));
    let mut damage = if skill_template_id.0 == 20 {
        player_teleport_attack_damage(player, now_ms, i64::from(mob_index))?
    } else if skill_template_id.0 == 11 {
        let base = (player
            .combat
            .max_mp
            .saturating_mul(skill.spec.damage_percent)
            / 100)
            .max(1);
        apply_outgoing_technique_damage(player, skill_template_id, base, critical, now_ms)
    } else {
        let dmg = calculate_java_damage(
            player.combat.attack,
            skill.spec.damage_percent,
            critical,
            variance,
        )?;
        apply_outgoing_technique_damage(player, skill_template_id, dmg, critical, now_ms)
    };
    damage = add_tenths_percent_saturating(damage, player.technique.mob_damage_percent);
    if player.effects.mask() {
        damage = add_percent_saturating(damage, 10);
    }
    if player.effects.immortality() && player.combat.hp <= 1 {
        damage = 0;
    } else if player.effects.strength() {
        damage = apply_strength_charm(damage)?;
    }
    let elite_retaliates = damage > 0
        && mob.elite_level > 0
        && !is_java_instance_map(key.map_id)
        && !player.effects.heroic();
    if elite_retaliates {
        damage = elite_forced_player_damage(mob.max_hp);
    }
    Ok(PreparedMobAttack {
        skill_template_id,
        skill_id: skill.spec.skill_id,
        skill_point: skill.spec.point,
        mana_cost,
        damage,
        critical,
        mob_level: mob.level,
        mob_max_hp: mob.max_hp,
        mob_max_potential: mob.max_potential,
        elite_retaliates,
        needs_snap,
    })
}

fn commit_mob_attack(
    zone: &mut Zone,
    key: ZoneKey,
    player_id: PlayerId,
    attack: PreparedMobAttack,
    now_ms: u64,
) -> Result<CommittedMobAttack, WorldError> {
    let player = zone
        .players
        .get_mut(&player_id)
        .ok_or(WorldError::PlayerNotFound)?;
    let (attacker_mp, side_updates) = commit_skill_attack(
        key,
        player_id,
        player,
        attack.skill_template_id,
        now_ms,
        attack.mana_cost,
    )?;
    let retaliation = if attack.elite_retaliates {
        if player.shield_active(now_ms) {
            Some(MobRetaliation {
                damage: 0,
                hp_remaining: player.combat.hp,
                died: false,
                combat_version: player.combat_version,
                session_id: player.session_id,
            })
        } else {
            let mut raw_damage = player.combat.max_hp.saturating_mul(10) / 100;
            if player.satellite_defend_active(now_ms) {
                raw_damage = raw_damage.saturating_sub(raw_damage / 5);
            }
            let minimum_hp = i64::from(player.effects.immortality());
            let result = injure_world_player(
                player,
                raw_damage,
                false,
                key.map_id,
                minimum_hp,
                now_ms,
                i64::from(attack.skill_id),
            )?;
            Some(MobRetaliation {
                damage: result.damage,
                hp_remaining: result.hp_remaining,
                died: result.died,
                combat_version: player.combat_version,
                session_id: player.session_id,
            })
        }
    } else {
        None
    };
    Ok(CommittedMobAttack {
        attacker_mp,
        side_updates,
        retaliation,
    })
}

fn commit_skill_attack(
    zone_key: ZoneKey,
    player_id: PlayerId,
    player: &mut WorldPlayer,
    skill_template_id: SkillTemplateId,
    now_ms: u64,
    mana_cost: i64,
) -> Result<(i64, Vec<WorldUpdate>), WorldError> {
    let mut hp_cost = 0;
    if skill_template_id.0 == 9 {
        let cost_pct = if player.activation_sets.kaioken_hp_cost_percent > 0 {
            i64::from(player.activation_sets.kaioken_hp_cost_percent)
        } else {
            10
        };
        let (cost, remaining_hp) =
            java_kaioken_hp_after_use(&player.combat, cost_pct).map_err(WorldError::Combat)?;
        hp_cost = cost;
        player.combat.hp = remaining_hp;
    }
    player.commit_skill_use(skill_template_id, now_ms, mana_cost)?;
    player
        .invisibility
        .record_skill_attack(skill_template_id, now_ms);
    if matches!(skill_template_id.0, 0..=5 | 9..=11 | 17 | 20) {
        player.critical_after_teleport = skill_template_id.0 == 20;
    }
    let mut side_updates = Vec::new();
    if hp_cost > 0 || mana_cost > 0 {
        player.combat_version = player.combat_version.wrapping_add(1);
        let session_id = player.session_id;
        side_updates.push(WorldUpdate {
            recipients: vec![player_id],
            event: WorldEvent::PlayerVitalsChanged {
                player_id,
                zone: zone_key,
                hp: Some(player.combat.hp),
                mp: Some(player.combat.mp),
                combat_version: player.combat_version,
                session_id,
            },
        });
    }
    if let Some(stamina_update) = player.record_attack_stamina().then(|| WorldUpdate {
        recipients: vec![player_id],
        event: WorldEvent::PlayerStaminaChanged {
            player_id,
            stamina: player.stamina,
        },
    }) {
        side_updates.push(stamina_update);
    }
    Ok((player.combat.mp, side_updates))
}

pub(crate) fn java_kaioken_hp_after_use(
    combat: &CombatStats,
    percent: i64,
) -> Result<(i64, i64), CombatError> {
    let java_max = i64::from(i32::MAX);
    let available = combat.hp.min(java_max);
    let minimum_hp = (combat.max_hp / 100).saturating_mul(10).min(java_max);
    if available <= minimum_hp {
        return Err(CombatError::InsufficientHp {
            required: minimum_hp,
            available,
        });
    }
    let hp_cost = (combat.max_hp / 100).saturating_mul(percent).min(java_max);
    if available <= hp_cost {
        return Err(CombatError::InsufficientHp {
            required: hp_cost,
            available,
        });
    }
    Ok((hp_cost, combat.hp.saturating_sub(hp_cost).min(java_max)))
}

pub(crate) fn java_egg_minion_stat(value: i64, point: u8) -> i64 {
    let percent = i64::from(point.clamp(1, 7) + 2) * 10;
    value.clamp(0, i64::from(i32::MAX)).saturating_mul(percent) / 100
}

pub(crate) fn java_egg_minion_damage(attack: i64, point: u8, set_bonus_percent: i16) -> i64 {
    java_egg_minion_stat(add_percent_saturating(attack, set_bonus_percent), point).max(1)
}

fn apply_strength_charm(damage: i64) -> Result<i64, WorldError> {
    let bonus = damage
        .checked_mul(150)
        .and_then(|value| value.checked_div(100))
        .ok_or(WorldError::ArithmeticOverflow)?;
    damage
        .checked_add(bonus)
        .ok_or(WorldError::ArithmeticOverflow)
}

fn apply_whistle_to_combat(combat: &mut CombatStats, base_max_hp: &mut Option<i64>, percent: u16) {
    let base = *base_max_hp.get_or_insert(combat.max_hp);
    combat.max_hp = add_combat_percent(base, i64::from(percent));
    combat.hp = add_combat_percent(combat.hp, i64::from(percent)).min(combat.max_hp);
}

fn add_combat_percent(value: i64, percent: i64) -> i64 {
    value.saturating_add(value.saturating_mul(percent) / 100)
}

fn remove_combat_percent(value: i64, percent: i64) -> i64 {
    let mut base = ((i128::from(value) * 100) / i128::from(100 + percent)) as i64;
    if add_combat_percent(base, percent) < value {
        base = base.saturating_add(1);
    }
    base
}

pub(crate) fn is_java_instance_map(map_id: MapId) -> bool {
    matches!(map_id.0, 53..=62 | 135..=138 | 141..=144 | 147..=149 | 151..=152)
}

pub(crate) fn java_mob_respawn_deadline(map_id: MapId, now_ms: u64) -> Option<u64> {
    if is_java_instance_map(map_id) {
        None
    } else {
        Some(now_ms.saturating_add(5_000))
    }
}

pub(crate) fn mob_can_auto_attack(mob: &MobState, map_id: MapId) -> bool {
    mob.alive
        && is_regular_mob_template(mob.template_id)
        && (mob.elite_level < 1 || is_java_instance_map(map_id))
}

#[must_use]
pub fn is_regular_mob_template(template_id: MobTemplateId) -> bool {
    !matches!(template_id.0, 0 | 76 | 103) && !is_java_big_boss(template_id)
}

pub(crate) fn mob_has_fallback_player_target(mob: &MobState) -> bool {
    mob.template_id.0 > 18 || (mob.template_id.0 > 9 && mob.mob_type == 4)
}

pub(crate) fn mob_base_attack_damage(
    mob: &MobState,
    fixed_damage: i64,
    random: &mut JavaRandom,
) -> i64 {
    let damage = if fixed_damage != 0 {
        let variance = fixed_damage / 100;
        fixed_damage.saturating_add(
            random
                .next_long(variance * 2 + 1)
                .expect("positive fixed mob variance")
                - variance,
        )
    } else {
        let percent = i64::from(mob.damage_percent) - 1 + i64::from(random.next_int(3).unwrap());
        let level_variance = i32::from(mob.level) * 10;
        let base_damage = (i128::from(mob.max_hp) * i128::from(percent) / 100)
            .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
        base_damage.saturating_add(i64::from(
            random
                .next_int(level_variance * 2 + 1)
                .expect("nonnegative mob level")
                - level_variance,
        ))
    };
    damage
}

pub(crate) fn is_java_big_boss(template_id: MobTemplateId) -> bool {
    matches!(template_id.0, 70..=72 | 77 | 82..=85 | 92 | 93)
}

pub(crate) fn elite_mob_hp(max_hp: i64) -> i64 {
    if max_hp <= 20_000_000 {
        max_hp.saturating_mul(10)
    } else {
        2_000_000_000
    }
}

fn elite_forced_player_damage(max_hp: i64) -> i64 {
    elite_mob_hp(max_hp) / 10
}

pub(crate) fn java_mob_max_potential(
    max_hp: i64,
    potential_percent: i16,
    now_ms: u64,
    map_id: MapId,
    mob_index: i16,
) -> i64 {
    let percent = i64::from(potential_percent)
        .saturating_add(i64::from(deterministic_potential_variance(
            now_ms, map_id, mob_index,
        )))
        .max(0);
    max_hp.saturating_mul(percent) / 100
}

fn ensure_player_skill_ready(
    player: &WorldPlayer,
    skill: &ActiveSkill,
    now_ms: u64,
) -> Result<i64, CombatError> {
    let mut effective = skill.clone();
    effective.spec.cooldown_ms = skill.spec.effective_cooldown_ms(
        &player.activation_sets,
        player.technique_core,
        player.technique.intrinsic,
    );
    effective.ensure_ready(&player.combat, now_ms)
}

fn ensure_player_attack_skill_ready(
    player: &WorldPlayer,
    skill: &ActiveSkill,
    now_ms: u64,
) -> Result<i64, WorldError> {
    ensure_generic_attack_skill(skill)?;
    ensure_player_skill_ready(player, skill, now_ms).map_err(WorldError::Combat)
}

pub(crate) fn ensure_generic_attack_skill(skill: &ActiveSkill) -> Result<(), WorldError> {
    if skill.spec.skill_type != 1 {
        return Err(WorldError::SkillCannotAttack {
            template_id: skill.spec.template_id,
            skill_type: skill.spec.skill_type,
        });
    }
    if skill.spec.requires_java_special_attack_handling()
        && !matches!(skill.spec.template_id.0, 9 | 10 | 11 | 20)
    {
        return Err(WorldError::SkillRequiresSpecialHandling(
            skill.spec.template_id,
        ));
    }
    Ok(())
}

fn player_teleport_attack_damage(
    player: &WorldPlayer,
    now_ms: u64,
    target_id: i64,
) -> Result<i64, WorldError> {
    let (first_roll, final_roll, subtract_final_variance) =
        java_teleport_damage_rolls(now_ms, player.id.0, target_id);
    let mut damage =
        calculate_java_teleport_base_damage(player.combat.attack, first_roll)?.saturating_mul(2);
    damage = add_percent_saturating(damage, player.next_intrinsic_attack_percent);
    damage =
        apply_outgoing_activation_damage(player.activation_sets, SkillTemplateId(20), damage, true);
    let critical_bonus = i64::from(player.technique.critical_damage_percent.max(0))
        + if player.effects.critical_meal() {
            50
        } else {
            0
        };
    damage = damage.saturating_add(damage.saturating_mul(critical_bonus) / 1_000);
    Ok(apply_java_damage_variance(
        damage,
        final_roll,
        subtract_final_variance,
    )?)
}

pub(crate) fn java_teleport_damage_rolls(
    now_ms: u64,
    attacker_id: i64,
    target_id: i64,
) -> (u64, u64, bool) {
    let mixed = now_ms
        ^ u64::from_le_bytes(attacker_id.to_le_bytes()).rotate_left(11)
        ^ u64::from_le_bytes(target_id.to_le_bytes()).rotate_left(29);
    (
        mixed.wrapping_mul(0xD6E8_FD9D_50A9_5A4D),
        mixed.rotate_left(17).wrapping_mul(0x9E37_79B9_7F4A_7C15),
        deterministic_percent(now_ms, attacker_id, target_id, 50),
    )
}

fn apply_outgoing_technique_damage(
    player: &WorldPlayer,
    skill: SkillTemplateId,
    mut damage: i64,
    critical: bool,
    now_ms: u64,
) -> i64 {
    let core_percent = match (player.technique_core, skill.0) {
        (TechniqueCore::Destruction, 14)
        | (TechniqueCore::Light, 3 | 11)
        | (TechniqueCore::Truth, 1)
        | (TechniqueCore::Combo, 17 | 25) => 150,
        _ => 0,
    };
    damage = add_percent_saturating(damage, core_percent);
    if !matches!(skill.0, 10 | 11) {
        damage = add_percent_saturating(
            damage,
            player
                .technique
                .intrinsic
                .damage_percent(skill, player.is_monkey(now_ms)),
        );
        damage = add_percent_saturating(damage, player.next_intrinsic_attack_percent);
    }
    damage = apply_outgoing_activation_damage(player.activation_sets, skill, damage, critical);
    if matches!(skill.0, 0 | 2 | 4) && player.activation_sets.punch_max_hp_percent > 0 {
        let hp_bonus = player
            .combat
            .max_hp
            .saturating_mul(i64::from(player.activation_sets.punch_max_hp_percent))
            / 100;
        damage = damage.saturating_add(hp_bonus);
    }
    if critical {
        damage = add_tenths_percent_saturating(damage, player.technique.critical_damage_percent);
        if player.effects.critical_meal() {
            damage = add_percent_saturating(damage, 5);
        }
    }
    damage
}

pub(crate) fn apply_outgoing_activation_damage(
    activation_sets: ActivationSetBonuses,
    skill: SkillTemplateId,
    mut damage: i64,
    critical: bool,
) -> i64 {
    damage = add_percent_saturating(damage, activation_sets.skill_damage_percent(skill));
    if critical {
        damage = add_percent_saturating(damage, activation_sets.critical_damage_percent);
    }
    damage
}

pub(crate) fn egg_minion_can_attack_player(
    hp: i64,
    max_hp: i64,
    damage: i64,
    immortal_egg: bool,
) -> bool {
    immortal_egg || (hp > damage && i128::from(hp) * 20 > i128::from(max_hp))
}

pub(crate) fn injure_world_player_by_boss(
    player: &mut WorldPlayer,
    raw_damage: i64,
    piercing: bool,
    map_id: MapId,
    minimum_hp: i64,
    now_ms: u64,
    boss_id: i32,
) -> Result<DamageResult, CombatError> {
    if player.combat.alive() {
        player.invisibility.record_boss_hit(now_ms);
    }
    injure_world_player(
        player,
        raw_damage,
        piercing,
        map_id,
        minimum_hp,
        now_ms,
        i64::from(boss_id),
    )
}

pub(crate) fn injure_world_player(
    player: &mut WorldPlayer,
    raw_damage: i64,
    piercing: bool,
    map_id: MapId,
    minimum_hp: i64,
    now_ms: u64,
    source: i64,
) -> Result<DamageResult, CombatError> {
    let dodge = u16::try_from(player.technique.dodge_chance.clamp(0, 1_000)).unwrap_or_default();
    let dodged = dodge > 0 && deterministic_per_mille(now_ms, source, player.id.0, dodge);
    injure_world_player_with_dodge(
        player, raw_damage, piercing, map_id, minimum_hp, now_ms, dodged,
    )
}

pub(crate) fn injure_world_player_with_dodge(
    player: &mut WorldPlayer,
    raw_damage: i64,
    piercing: bool,
    map_id: MapId,
    minimum_hp: i64,
    now_ms: u64,
    dodged: bool,
) -> Result<DamageResult, CombatError> {
    if dodged || player.revive_protected_at(now_ms) {
        return Ok(DamageResult {
            damage: 0,
            hp_remaining: player.combat.hp,
            died: false,
        });
    }
    let reduction = i64::from(player.technique.damage_reduction_percent.clamp(0, 900));
    let mut adjusted = raw_damage.saturating_sub(raw_damage.saturating_mul(reduction) / 1_000);
    let set_reduction = i64::from(
        player
            .activation_sets
            .damage_reduction_percent
            .clamp(0, 100),
    );
    if set_reduction > 0 {
        adjusted = adjusted.saturating_sub(adjusted.saturating_mul(set_reduction) / 100);
    }
    let cell_armor = player.effects.cell_armor_reduction_percent();
    let (applied_damage, is_piercing) = if !piercing && cell_armor > 0 {
        let defended = adjusted
            .checked_sub(player.combat.defense)
            .map_or(1, |damage| if damage < 0 { 1 } else { damage });
        (defended.saturating_mul(100 - cell_armor) / 100, true)
    } else {
        (adjusted, piercing)
    };

    let (final_damage, final_piercing) = if !piercing && player.shield_active(now_ms) {
        let defended = if is_piercing {
            applied_damage
        } else {
            applied_damage
                .checked_sub(player.combat.defense)
                .map_or(1, |damage| if damage < 0 { 1 } else { damage })
        };
        if defended > player.combat.max_hp {
            player.shield_until_ms = None;
        }
        (if is_java_instance_map(map_id) { 10 } else { 1 }, true)
    } else {
        (applied_damage, is_piercing)
    };

    let result = player
        .combat
        .injure_with_hp_floor(final_damage, final_piercing, minimum_hp)?;
    if result.damage > 0 || result.died {
        player.combat_version = player.combat_version.wrapping_add(1);
    }
    if result.died {
        player.shield_until_ms = None;
    }
    Ok(result)
}

fn reflected_pvp_damage(player: &WorldPlayer, received_damage: i64) -> i64 {
    received_damage.saturating_mul(i64::from(
        player.technique.reflect_damage_percent.clamp(0, 1_000),
    )) / 1_000
}

fn add_percent_saturating(value: i64, percent: i16) -> i64 {
    value.saturating_add(value.saturating_mul(i64::from(percent.max(0))) / 100)
}

fn add_tenths_percent_saturating(value: i64, percent_tenths: i16) -> i64 {
    value.saturating_add(value.saturating_mul(i64::from(percent_tenths.max(0))) / 1_000)
}

fn player_attack_critical(player: &WorldPlayer, now_ms: u64, left: i64, right: i64) -> bool {
    if player
        .technique
        .intrinsic
        .guarantees_critical(player.combat.hp, player.combat.max_hp)
    {
        return true;
    }
    if player.critical_after_teleport || player.is_monkey(now_ms) {
        return true;
    }
    if matches!(player.technique_core, TechniqueCore::Rage)
        && player.combat.max_hp > 0
        && player.combat.hp.saturating_mul(100) <= player.combat.max_hp.saturating_mul(30)
    {
        return true;
    }

    let chance = u16::from(player.combat.critical_percent)
        .saturating_mul(10)
        .saturating_add(
            u16::try_from(player.technique.critical_chance.clamp(0, 1_000)).unwrap_or_default(),
        )
        .min(1_000);
    deterministic_per_mille(now_ms, left, right, chance)
}

pub(crate) fn deterministic_percent(now_ms: u64, left: i64, right: i64, percent: u8) -> bool {
    if percent == 0 {
        return false;
    }
    let mixed = now_ms
        ^ u64::from_le_bytes(left.to_le_bytes()).rotate_left(17)
        ^ u64::from_le_bytes(right.to_le_bytes()).rotate_left(39);
    mixed.wrapping_mul(0x9E37_79B9_7F4A_7C15) % 100 < u64::from(percent)
}

fn deterministic_per_mille(now_ms: u64, left: i64, right: i64, per_mille: u16) -> bool {
    if per_mille == 0 {
        return false;
    }
    let mixed = now_ms
        ^ u64::from_le_bytes(left.to_le_bytes()).rotate_left(17)
        ^ u64::from_le_bytes(right.to_le_bytes()).rotate_left(39);
    mixed.wrapping_mul(0x9E37_79B9_7F4A_7C15) % 1_000 < u64::from(per_mille)
}

pub(crate) fn nearest_living_mob(mobs: &[MobState], position: Position, range: i32) -> Option<i16> {
    let range = i64::from(range);
    let range_squared = range.saturating_mul(range);
    mobs.iter()
        .filter(|mob| mob.alive)
        .filter_map(|mob| {
            let dx = i64::from(mob.position.x) - i64::from(position.x);
            let dy = i64::from(mob.position.y) - i64::from(position.y);
            if dx.abs() > range || dy.abs() > range {
                return None;
            }
            let distance_squared = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));
            (distance_squared <= range_squared).then_some((distance_squared, mob.index))
        })
        .min_by_key(|(distance_squared, index)| (*distance_squared, *index))
        .map(|(_, index)| index)
}

pub(crate) fn nearest_pet_player(
    players: &HashMap<PlayerId, WorldPlayer>,
    pet: &WorldPet,
    master_id: PlayerId,
    now_ms: u64,
) -> Option<PlayerId> {
    if pet.revive_protected_at(now_ms)
        || players
            .get(&master_id)
            .is_some_and(|master| master.revive_protected_at(now_ms))
    {
        return None;
    }
    let master_enemies = players
        .get(&master_id)
        .map(|master| &master.targeting.temporary_enemies);
    players
        .values()
        .filter(|target| target.id != master_id && target.combat.alive())
        .filter(|target| !target.revive_protected_at(now_ms))
        .filter(|target| within_range(pet.position, target.position, 500))
        .filter(|target| {
            pet.targeting.temporary_enemies.contains(&target.id)
                || master_enemies.is_some_and(|enemies| enemies.contains(&target.id))
        })
        .filter(|target| {
            pet.targeting
                .can_attack_player(pet.id, target.id, &target.targeting)
                || pet
                    .targeting
                    .can_attack_player(master_id, target.id, &target.targeting)
        })
        .min_by_key(|target| (distance_squared(pet.position, target.position), target.id))
        .map(|target| target.id)
}

pub(crate) fn nearest_pet_boss(
    bosses: &HashMap<i32, WorldBoss>,
    players: &HashMap<PlayerId, WorldPlayer>,
    pet: &WorldPet,
    master_id: PlayerId,
) -> Option<i32> {
    let master_enemies = players
        .get(&master_id)
        .map(|master| &master.targeting.temporary_enemies);
    bosses
        .values()
        .filter(|boss| {
            boss.alive
                && boss.state == BossState::Active
                && within_range(pet.position, boss.position, 500)
        })
        .filter(|boss| {
            let target = PlayerId(i64::from(boss.id));
            pet.targeting.temporary_enemies.contains(&target)
                || master_enemies.is_some_and(|enemies| enemies.contains(&target))
        })
        .min_by_key(|boss| (distance_squared(pet.position, boss.position), boss.id))
        .map(|boss| boss.id)
}

pub(crate) fn within_range(first: Position, second: Position, range: i32) -> bool {
    let range = i64::from(range);
    let dx = i64::from(first.x) - i64::from(second.x);
    let dx = dx.abs();
    if dx > range {
        return false;
    }
    let dy = i64::from(first.y) - i64::from(second.y);
    let dy = dy.abs();
    if dy > range {
        return false;
    }
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) <= range.saturating_mul(range)
}

pub(crate) fn java_boss_within_attack_range(first: Position, second: Position, range: i32) -> bool {
    let exclusive_bound = i64::from(range) + 1;
    range >= 0 && distance_squared(first, second) < exclusive_bound * exclusive_bound
}

pub(crate) fn distance_squared(first: Position, second: Position) -> i64 {
    let dx = i64::from(first.x) - i64::from(second.x);
    let dy = i64::from(first.y) - i64::from(second.y);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

pub(crate) fn move_towards(from: Position, to: Position, step: i16) -> Position {
    let move_axis = |current: i16, target: i16| {
        let delta = target.saturating_sub(current);
        current.saturating_add(delta.clamp(-step, step))
    };
    Position {
        x: move_axis(from.x, to.x),
        y: move_axis(from.y, to.y),
    }
}

pub(crate) fn deterministic_variance(now_ms: u64, left: i64, right: i64) -> i8 {
    let mixed = now_ms
        ^ u64::from_le_bytes(left.to_le_bytes()).rotate_left(11)
        ^ u64::from_le_bytes(right.to_le_bytes()).rotate_left(29);
    i8::try_from(mixed.wrapping_mul(0xD6E8_FD9D_50A9_5A4D) % 11).unwrap_or(0) - 5
}

pub(crate) fn deterministic_potential_variance(now_ms: u64, map_id: MapId, mob_index: i16) -> i8 {
    let mixed = now_ms
        ^ u64::from(u16::from_le_bytes(map_id.0.to_le_bytes())).rotate_left(7)
        ^ u64::from(u16::from_le_bytes(mob_index.to_le_bytes())).rotate_left(23);
    i8::try_from(mixed.wrapping_mul(0xA24B_AED4_963E_E407) % 5).unwrap_or(0) - 2
}

fn java_static_map_items(
    map_id: MapId,
    item_templates: &HashMap<ItemTemplateId, nro_data::ItemTemplate>,
) -> Vec<MapItem> {
    let (template_id, x, y) = match map_id.0 {
        21 => (74, 633, 315),
        22 => (74, 56, 315),
        23 => (74, 633, 320),
        42 | 44 => (78, 70, 288),
        43 => (78, 70, 264),
        85 => (372, 1044, 360),
        86 => (373, 765, 336),
        87 => (374, 780, 384),
        88 => (375, 780, 336),
        89 => (376, 924, 192),
        90 => (377, 804, 240),
        91 => (378, 804, 120),
        _ => return Vec::new(),
    };
    let template = item_templates.get(&ItemTemplateId(template_id));
    let template_name = template.map_or("Vật phẩm", |t| t.name.as_str()).to_owned();
    let item_type = template.map_or(0, |t| t.item_type);

    vec![MapItem {
        id: 0,
        template_id: ItemTemplateId(template_id),
        template_name,
        item_type,
        quantity: 1,
        position: Position { x, y },
        owner: None,
        clan_id: None,
        options: Vec::new(),
        created_at_ms: 0,
    }]
}

#[cfg(test)]
#[cfg(test)]
#[path = "tests_with_solar_target_order_v19.rs"]
mod tests;

#[cfg(test)]
mod ginyu_force_spawn_tests;

#[cfg(test)]
#[path = "combat_audit_tests_v5.rs"]
mod combat_audit_tests;

#[cfg(test)]
mod java_seed_realtime_lifecycle_tests_v1;

#[cfg(test)]
#[path = "mob_respawn_boundary_tests_v3.rs"]
mod mob_respawn_boundary_tests_v1;

#[cfg(test)]
#[path = "mob_attack_boundary_tests_v4.rs"]
mod mob_attack_boundary_tests_v1;

#[cfg(test)]
#[path = "mob_injury_retained_state_tests_v2.rs"]
mod mob_injury_retained_state_tests_v1;

#[cfg(test)]
mod mob_training_injury_tests_v1;

#[cfg(test)]
#[path = "owner_linked_mob_death_callback_tests_v7.rs"]
mod owner_linked_mob_death_callback_tests_v1;

#[cfg(test)]
#[path = "mob_body_death_callback_tests_v1.rs"]
mod mob_body_death_callback_tests_v1;

#[cfg(test)]
#[path = "mob_mafuba_alive_callback_tests_v2.rs"]
mod mob_mafuba_alive_callback_tests_v1;

#[cfg(test)]
#[path = "mob_natural_recovery_callback_tests_v2.rs"]
mod mob_natural_recovery_callback_tests_v1;

#[cfg(test)]
#[path = "mob_natural_recovery_wide_hp_callback_tests_v1.rs"]
mod mob_natural_recovery_wide_hp_callback_tests_v1;

#[cfg(test)]
#[path = "mob_mafuba_finish_callback_tests_v1.rs"]
mod mob_mafuba_finish_callback_tests_v1;

#[cfg(test)]
#[path = "mob_attack_rng_callback_tests_v3.rs"]
mod mob_attack_rng_callback_tests_v1;

#[cfg(test)]
#[path = "mob_attack_reflection_callback_tests_v2.rs"]
mod mob_attack_reflection_callback_tests_v1;

#[cfg(test)]
mod mob_target_selection_tests_v1;

#[cfg(test)]
mod mob_pet_combat_tests;

#[cfg(test)]
mod prison_balance_tests;

#[cfg(test)]
mod wide_stats_tests;

#[cfg(test)]
mod mob_damage_profile_callback_tests_v1;

#[cfg(test)]
mod mob_lethal_damage_callback_tests_v1;

#[cfg(test)]
mod mob_death_status_callback_tests_v2;

#[must_use]
pub(crate) const fn java_boss_skill_attack_range(template_id: SkillTemplateId) -> i32 {
    match template_id.0 {
        0 | 2 | 4 | 9 | 17 => 100,
        1 | 3 | 5 => 300,
        _ => 500,
    }
}

#[must_use]
pub fn java_skill_attack_range(template_id: SkillTemplateId) -> i32 {
    match template_id.0 {
        0 | 2 | 4 | 9 | 17 => 100, // Chiêu đấm: Dragon, Demon, Galick, Kaioken, Liên hoàn
        1 | 3 | 5 => 300,          // Chiêu chưởng: Kamejoko, Masenko, Antomic
        11 => 1000,                // Makankosappo: tầm xa 1000
        20 => 5000,                // Dịch chuyển tức thời: toàn map
        22 => 200,
        _ => PLAYER_MAX_ATTACK_RANGE,
    }
}

#[cfg(test)]
mod zone_table_tests {
    use super::*;

    #[test]
    fn zone_table_tracks_only_active_zones_and_deactivates_when_idle() {
        let mut table = ZoneTable::new();
        let k1 = ZoneKey {
            map_id: MapId(0),
            zone_id: ZoneId(0),
        };
        let k2 = ZoneKey {
            map_id: MapId(1),
            zone_id: ZoneId(0),
        };
        table.insert(k1, Zone::new(k1.map_id, k1.zone_id));
        table.insert(k2, Zone::new(k2.map_id, k2.zone_id));

        let mut scratch = Vec::new();
        table.active_keys(&mut scratch);
        assert!(scratch.is_empty(), "empty zones must not be active at bootstrap");

        // Accessing mutably wakes only that zone
        assert!(table.get_mut(&k2).is_some());
        table.active_keys(&mut scratch);
        assert_eq!(scratch, vec![k2]);

        // Deactivating clears it cleanly
        table.deactivate(&k2);
        table.active_keys(&mut scratch);
        assert!(scratch.is_empty());
    }
}
