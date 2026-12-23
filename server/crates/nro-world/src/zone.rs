//! Zone entity simulation, local mob AI, combat resolution, map items, and satellite management.

use crate::boss_target::{BossTargetCandidate, BossTargetKey};
use crate::{
    BOSS_MIDDLE_CHAT_INTERVAL_MS, JavaRandom, MOB_FALLBACK_ATTACK_COOLDOWN_MS,
    MOB_FALLBACK_TARGET_RANGE, MOB_TEMPORARY_ATTACK_COOLDOWN_MS, MOB_TEMPORARY_TARGET_RANGE,
    MafubaCasterStats, MafubaSeal, PET_GO_HOME_DELAY_MS, PK_ALL, WorldSkillTarget,
    add_combat_percent, append_boss_respawn_updates, apply_outgoing_activation_damage,
    boss_appearance_update, boss_joined_update, clean_boss_chat,
    commands::{WorldEvent, WorldUpdate},
    deterministic_percent, deterministic_variance, distance_squared, egg_minion_can_attack_player,
    elite_mob_hp, ensure_generic_attack_skill,
    error::WorldError,
    injure_world_player, injure_world_player_by_boss, is_java_big_boss, is_java_instance_map,
    java_boss_skill_attack_range, java_boss_within_attack_range, java_egg_minion_damage,
    java_egg_minion_stat, java_kaioken_hp_after_use, java_mob_respawn_deadline,
    java_skill_attack_range, java_teleport_damage_rolls, mafuba_outfit, mark_boss_dead,
    mob_base_attack_damage, mob_can_auto_attack, mob_has_fallback_player_target,
    model::{
        BossState, CombatTargeting, HoldingState, MapItem, MapItemOwnership, MobAiState, MobState,
        MobTarget, PetRecharge, WorldBoss, WorldBossAppearType, WorldCompanion, WorldEggMinion,
        WorldPet, WorldPetSync, WorldPlayer, ZoneKey,
    },
    move_towards, nearest_living_mob, nearest_pet_boss, nearest_pet_player,
    position_within_satellite_radius, remove_combat_percent, within_range,
};
use nro_domain::{
    ActiveSkill, CombatError, CombatStats, DamageResult, ItemOption, ItemTemplateId, MapId,
    MobTemplateId, PetStatus, PlayerId, Position, SkillTemplateId, ZoneId, calculate_java_damage,
    calculate_java_teleport_damage,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HumanoidKey {
    Player(PlayerId),
    Pet(PlayerId),
    Boss(i32),
}

#[derive(Clone, Copy)]
enum PetUpdateMode<'owner> {
    World(&'owner HashSet<PlayerId>),
    Owner(&'owner WorldPlayer),
}

impl PetUpdateMode<'_> {
    fn includes(self, master_id: PlayerId) -> bool {
        match self {
            Self::World(managed) => !managed.contains(&master_id),
            Self::Owner(master) => master.id == master_id,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Zone {
    pub key: ZoneKey,
    pub(crate) max_players: usize,
    pub(crate) map_type: i8,
    pub(crate) players: HashMap<PlayerId, WorldPlayer>,
    pub(crate) cached_recipients: Vec<PlayerId>,
    pub(crate) boss_target_order: Vec<BossTargetKey>,
    pub(crate) humanoid_order: Vec<HumanoidKey>,
    pub(crate) pets: HashMap<PlayerId, WorldPet>,
    pub(crate) companions: HashMap<PlayerId, WorldCompanion>,
    pub(crate) mobs: Vec<MobState>,
    pub(crate) mob_ai: HashMap<i16, MobAiState>,
    pub(crate) dead_mobs_count: usize,
    pub(crate) bosses: HashMap<i32, WorldBoss>,
    pub(crate) items: Vec<MapItem>,
    pub(crate) next_item_id: i32,
    pub(crate) reserved_item_ids: HashSet<i32>,
    pub(crate) tick: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DamagedMobAreaResult {
    pub(crate) index: i16,
    pub(crate) template_id: MobTemplateId,
    pub(crate) position: Position,
    pub(crate) level: i8,
    pub(crate) max_hp: i64,
    pub(crate) max_potential: i64,
    pub(crate) applied_damage: i64,
    pub(crate) hp_remaining: i64,
    pub(crate) died: bool,
}

pub(crate) fn boss_target_candidates(
    order: &[BossTargetKey],
    players: &HashMap<PlayerId, WorldPlayer>,
    pets: &HashMap<PlayerId, WorldPet>,
) -> Vec<BossTargetCandidate> {
    order
        .iter()
        .filter_map(|key| match *key {
            BossTargetKey::Player(id) => players.get(&id).map(|player| BossTargetCandidate {
                key: *key,
                identity: player.identity.clone(),
                id: player.id,
                position: player.position,
                alive: player.combat.alive(),
                invisible: player.is_invisible(),
                holding_mabu: player.holding_mabu,
                held_by_mabu: player.held_by_mabu,
                owned_by_boss: false,
            }),
            BossTargetKey::Pet(master_id) => pets.get(&master_id).map(|pet| BossTargetCandidate {
                key: *key,
                identity: pet.identity.clone(),
                id: pet.id,
                position: pet.position,
                alive: pet.combat.alive(),
                invisible: pet.is_invisible(),
                holding_mabu: pet.holding_mabu,
                held_by_mabu: pet.held_by_mabu,
                owned_by_boss: false,
            }),
        })
        .collect()
}

impl Zone {
    #[must_use]
    pub fn new(map_id: MapId, zone_id: ZoneId) -> Self {
        Self::with_content(map_id, zone_id, usize::MAX, Vec::new())
    }

    #[must_use]
    pub fn with_content(
        map_id: MapId,
        zone_id: ZoneId,
        max_players: usize,
        mobs: Vec<MobState>,
    ) -> Self {
        let mob_ai = mobs
            .iter()
            .map(|mob| (mob.index, MobAiState::default()))
            .collect();
        let dead_mobs_count = mobs
            .iter()
            .filter(|mob| !mob.alive && mob.respawn_at_ms.is_some())
            .count();
        Self {
            key: ZoneKey { map_id, zone_id },
            max_players,
            map_type: 0,
            players: HashMap::new(),
            cached_recipients: Vec::new(),
            boss_target_order: Vec::new(),
            humanoid_order: Vec::new(),
            pets: HashMap::new(),
            companions: HashMap::new(),
            mobs,
            mob_ai,
            dead_mobs_count,
            bosses: HashMap::new(),
            items: Vec::new(),
            next_item_id: 0,
            reserved_item_ids: HashSet::new(),
            tick: 0,
        }
    }

    pub fn join(&mut self, player: WorldPlayer) -> Result<(), WorldError> {
        if !nro_domain::is_home_map(self.key.map_id) && self.players.len() >= self.max_players {
            return Err(WorldError::ZoneFull(self.key));
        }
        if self.players.contains_key(&player.id) {
            return Err(WorldError::AlreadyPresent);
        }
        let id = player.id;
        self.players.insert(id, player);
        self.boss_target_order.push(BossTargetKey::Player(id));
        self.humanoid_order.push(HumanoidKey::Player(id));
        if let Err(idx) = self.cached_recipients.binary_search(&id) {
            self.cached_recipients.insert(idx, id);
        }
        Ok(())
    }

    pub fn leave(&mut self, player_id: PlayerId) -> Result<WorldPlayer, WorldError> {
        let mut player = self
            .players
            .remove(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.pending_mafuba = None;
        self.boss_target_order
            .retain(|target| *target != BossTargetKey::Player(player_id));
        self.humanoid_order
            .retain(|target| *target != HumanoidKey::Player(player_id));
        if let Ok(idx) = self.cached_recipients.binary_search(&player_id) {
            self.cached_recipients.remove(idx);
        }
        for state in self.mob_ai.values_mut() {
            state.temporary_enemies.remove(&player_id);
        }
        Ok(player)
    }

    pub(crate) fn join_pet(&mut self, pet: WorldPet) -> Result<(), WorldError> {
        if !self.players.contains_key(&pet.master_id) {
            return Err(WorldError::PlayerNotFound);
        }
        self.join_home_pet(pet)
    }

    pub(crate) fn join_home_pet(&mut self, pet: WorldPet) -> Result<(), WorldError> {
        if self.pets.contains_key(&pet.master_id) {
            return Err(WorldError::AlreadyPresent);
        }
        self.boss_target_order
            .push(BossTargetKey::Pet(pet.master_id));
        self.humanoid_order.push(HumanoidKey::Pet(pet.master_id));
        self.pets.insert(pet.master_id, pet);
        Ok(())
    }

    pub(crate) fn leave_pet(&mut self, master_id: PlayerId) -> Option<WorldPet> {
        self.boss_target_order
            .retain(|target| *target != BossTargetKey::Pet(master_id));
        self.humanoid_order
            .retain(|target| *target != HumanoidKey::Pet(master_id));
        self.pets.remove(&master_id)
    }

    pub(crate) fn join_companion(&mut self, companion: WorldCompanion) -> Result<(), WorldError> {
        if !self.players.contains_key(&companion.master_id) {
            return Err(WorldError::PlayerNotFound);
        }
        if self.companions.contains_key(&companion.master_id) {
            return Err(WorldError::AlreadyPresent);
        }
        self.companions.insert(companion.master_id, companion);
        Ok(())
    }

    pub(crate) fn leave_companion(&mut self, master_id: PlayerId) -> Option<WorldCompanion> {
        self.companions.remove(&master_id)
    }

    pub(crate) fn sync_companion(
        &mut self,
        companion: WorldCompanion,
    ) -> Result<WorldCompanion, WorldError> {
        let current = self
            .companions
            .get_mut(&companion.master_id)
            .ok_or(WorldError::CompanionNotFound(companion.master_id))?;
        if current.id != companion.id {
            return Err(WorldError::CompanionUnavailable);
        }
        current.name = companion.name;
        current.gender = companion.gender;
        current.head = companion.head;
        current.body = companion.body;
        current.leg = companion.leg;
        current.level = companion.level;
        current.hp = companion.hp;
        current.max_hp = companion.max_hp;
        Ok(current.clone())
    }

    pub(crate) fn change_pet_status(
        &mut self,
        master_id: PlayerId,
        status: PetStatus,
        now_ms: u64,
    ) -> Result<WorldPet, WorldError> {
        if !status.is_world_present() && status != PetStatus::GoHome {
            return Err(WorldError::PetStatusUnsupported(status));
        }
        let pet = self
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.go_home_at_ms.is_some() {
            return Err(WorldError::PetGoingHome(master_id));
        }
        if pet.status == PetStatus::GoHome && status == PetStatus::GoHome {
            return Ok(pet.clone());
        }
        pet.status = status;
        if !matches!(status, PetStatus::Protect | PetStatus::Attack) {
            pet.recharge = None;
        }
        pet.go_home_at_ms =
            (status == PetStatus::GoHome).then(|| now_ms.saturating_add(PET_GO_HOME_DELAY_MS));
        if status != PetStatus::GoHome {
            pet.last_home_move_at_ms = None;
            pet.home_direction = -1;
        }
        Ok(pet.clone())
    }

    pub(crate) fn sync_pet(
        &mut self,
        master_id: PlayerId,
        sync: WorldPetSync,
        now_ms: u64,
    ) -> Result<WorldPet, WorldError> {
        sync.combat.validate().map_err(WorldError::Combat)?;
        let pet = self
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        pet.sync_from(sync, now_ms)?;
        Ok(pet.clone())
    }

    pub fn move_player(
        &mut self,
        player_id: PlayerId,
        position: Position,
    ) -> Result<(), WorldError> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if player.position != position {
            player.prepare_laser_at_ms = None;
            player.prepare_qckk_at_ms = None;
            player.prepare_bomb_at_ms = None;
            player.prepare_special_skill_at_ms = None;
            player.special_skill_template_id = None;
            player.special_skill_dir = None;
        }
        player.position = position;
        Ok(())
    }

    pub fn update_player_combat(
        &mut self,
        player_id: PlayerId,
        combat: CombatStats,
    ) -> Result<(), WorldError> {
        combat.validate()?;
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.combat = combat;
        if player.whistle_until_ms.is_some() && player.whistle_percent != 0 {
            player.whistle_base_max_hp = Some(remove_combat_percent(
                player.combat.max_hp,
                i64::from(player.whistle_percent),
            ));
        }
        if player.monkey_until_ms.is_some() && player.monkey_level != 0 {
            let hp_without_whistle = player.whistle_base_max_hp.unwrap_or(player.combat.max_hp);
            player.monkey_base_max_hp = Some(remove_combat_percent(
                hp_without_whistle,
                i64::from(player.monkey_level + 3) * 10,
            ));
            player.monkey_base_attack = Some(remove_combat_percent(
                player.combat.attack,
                i64::from(player.monkey_level + 3),
            ));
        }
        Ok(())
    }

    pub(crate) fn update_player_targeting(
        &mut self,
        player_id: PlayerId,
        pk_type: i8,
        flag: i8,
        kill_target: Option<PlayerId>,
        pvp_opponents: Vec<PlayerId>,
    ) -> Result<WorldPlayer, WorldError> {
        CombatTargeting::validate_pk_type(pk_type)?;
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.targeting.pk_type = pk_type;
        player.targeting.flag = flag;
        player.targeting.kill_target = kill_target;
        player.targeting.pvp_opponents = pvp_opponents.into_iter().collect();
        Ok(player.clone())
    }

    pub(crate) fn update_player_flag(
        &mut self,
        player_id: PlayerId,
        flag: i8,
    ) -> Result<Option<PlayerId>, WorldError> {
        CombatTargeting::validate_flag(flag)?;
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(WorldError::PlayerNotFound)?;
        player.targeting.flag = flag;
        Ok(self.pets.get_mut(&player_id).map(|pet| {
            pet.targeting.flag = flag;
            pet.id
        }))
    }

    pub(crate) fn set_temporary_enemy(
        &mut self,
        victim_id: PlayerId,
        attacker_id: PlayerId,
    ) -> Result<(), WorldError> {
        let victim = self
            .players
            .get_mut(&victim_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if victim_id != attacker_id {
            victim.targeting.temporary_enemies.insert(attacker_id);
        }
        Ok(())
    }

    pub(crate) fn damage_mob(
        &mut self,
        mob_index: i16,
        damage: i64,
        now_ms: u64,
        attacker_id: PlayerId,
    ) -> Result<(i64, i64, bool, MobTemplateId, Position), WorldError> {
        self.damage_mob_with_options(mob_index, damage, now_ms, attacker_id, false)
    }

    pub(crate) fn damage_mob_with_options(
        &mut self,
        mob_index: i16,
        damage: i64,
        now_ms: u64,
        attacker_id: PlayerId,
        allow_one_shot: bool,
    ) -> Result<(i64, i64, bool, MobTemplateId, Position), WorldError> {
        let aura_charm_active = self
            .players
            .get(&attacker_id)
            .is_some_and(|player| player.effects.aura());
        let bulon_can_respawn = self.red_ribbon_bulon_can_respawn();
        let result = {
            let mob = self
                .mobs
                .iter_mut()
                .find(|mob| mob.index == mob_index)
                .ok_or(WorldError::MobNotFound(mob_index))?;
            if mob.hp <= 0 {
                return Ok((0, mob.hp, true, mob.template_id, mob.position));
            }
            let applied = mob_injury_damage(mob, damage, allow_one_shot, aura_charm_active);
            mob.hp = mob
                .hp
                .checked_sub(applied)
                .ok_or(WorldError::ArithmeticOverflow)?;
            let was_alive = mob.alive;
            mob.alive = mob.hp > 0;
            if was_alive && !mob.alive {
                mob.respawn_at_ms = if bulon_can_respawn && mob.template_id == MobTemplateId(22) {
                    Some(now_ms.saturating_add(7_000))
                } else {
                    java_mob_respawn_deadline(self.key.map_id, now_ms)
                };
                self.dead_mobs_count = self.dead_mobs_count.saturating_add(1);
            }
            (applied, mob.hp, !mob.alive, mob.template_id, mob.position)
        };
        let has_attacker = self.mob_recognizes_attacker(attacker_id);
        let ai = self.mob_ai.entry(mob_index).or_default();
        if result.2 {
            ai.temporary_enemies.clear();
            ai.recovery_at_ms = now_ms;
        } else if has_attacker {
            ai.temporary_enemies.insert(attacker_id);
        }
        Ok(result)
    }

    pub(crate) fn damage_mobs_in_area(
        &mut self,
        caster_pos: Position,
        aim_dir: i8,
        range: i32,
        damage: i64,
        now_ms: u64,
        attacker_id: PlayerId,
        allow_one_shot: bool,
    ) -> Vec<DamagedMobAreaResult> {
        let aura_charm_active = self
            .players
            .get(&attacker_id)
            .is_some_and(|player| player.effects.aura());
        let mut results = Vec::new();
        let mut ai_updates = Vec::new();
        let has_attacker = self.mob_recognizes_attacker(attacker_id);
        let bulon_can_respawn = self.red_ribbon_bulon_can_respawn();
        for mob in &mut self.mobs {
            if !mob.alive || !within_range(caster_pos, mob.position, range) {
                continue;
            }
            if (aim_dir > 0 && mob.position.x < caster_pos.x)
                || (aim_dir <= 0 && mob.position.x > caster_pos.x)
            {
                continue;
            }
            let applied = mob_injury_damage(mob, damage, allow_one_shot, aura_charm_active);
            mob.hp = mob.hp.saturating_sub(applied);
            let was_alive = mob.alive;
            mob.alive = mob.hp > 0;
            let died = was_alive && !mob.alive;
            if died {
                mob.respawn_at_ms = if bulon_can_respawn && mob.template_id == MobTemplateId(22) {
                    Some(now_ms.saturating_add(7_000))
                } else {
                    java_mob_respawn_deadline(self.key.map_id, now_ms)
                };
                self.dead_mobs_count = self.dead_mobs_count.saturating_add(1);
            }
            results.push(DamagedMobAreaResult {
                index: mob.index,
                template_id: mob.template_id,
                position: mob.position,
                level: mob.level,
                max_hp: mob.max_hp,
                max_potential: mob.max_potential,
                applied_damage: applied,
                hp_remaining: mob.hp,
                died,
            });
            ai_updates.push((mob.index, died));
        }
        for (mob_index, died) in ai_updates {
            let ai = self.mob_ai.entry(mob_index).or_default();
            if died {
                ai.temporary_enemies.clear();
                ai.recovery_at_ms = now_ms;
            } else if has_attacker {
                ai.temporary_enemies.insert(attacker_id);
            }
        }
        results
    }

    fn mob_recognizes_attacker(&self, attacker_id: PlayerId) -> bool {
        self.players.contains_key(&attacker_id)
            || self
                .pets
                .get(&PlayerId(attacker_id.0.saturating_neg()))
                .is_some_and(|pet| pet.id == attacker_id)
    }

    pub(crate) fn damage_player_from_mob(
        &mut self,
        mob_index: i16,
        player_id: PlayerId,
        raw_damage: i64,
        now_ms: u64,
        random: &mut JavaRandom,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        let mob = self
            .mobs
            .iter()
            .find(|mob| mob.index == mob_index)
            .ok_or(WorldError::MobNotFound(mob_index))?;
        if !mob.alive {
            return Err(WorldError::MobDead(mob_index));
        }
        if self.mob_attack_prevented_by_effect(mob_index, now_ms) {
            return Err(WorldError::MobStunned(mob_index));
        }
        let elite_behavior = mob.elite_level > 0 && !is_java_instance_map(self.key.map_id);
        let (damage, hp_remaining, died, status_removals, combat_version, session_id) = {
            let player = self
                .players
                .get_mut(&player_id)
                .ok_or(WorldError::PlayerNotFound)?;
            if !player.combat.alive() {
                return Err(CombatError::Dead.into());
            }
            let dodged =
                random.is_true(i64::from(player.technique.dodge_chance).min(900) / 10, 100);
            if dodged
                || (player.effects.heroic() && elite_behavior)
                || player.shield_active(now_ms)
                || player.revive_protected_at(now_ms)
            {
                if !dodged {
                    player.combat_version = player.combat_version.wrapping_add(1);
                }
                (
                    0,
                    player.combat.hp,
                    false,
                    Vec::new(),
                    player.combat_version,
                    player.session_id,
                )
            } else {
                let mut adjusted_damage = if player.effects.armor() {
                    raw_damage / 2
                } else {
                    raw_damage
                };
                if elite_behavior {
                    adjusted_damage = player.combat.max_hp.saturating_mul(10) / 100;
                }
                if player.satellite_defend_active(now_ms) {
                    adjusted_damage = adjusted_damage.saturating_sub(adjusted_damage / 5);
                }
                if player.effects.commeson() {
                    adjusted_damage = adjusted_damage.saturating_add(5) / 10;
                }
                let tl_giap =
                    i64::from(player.technique.damage_reduction_percent / 10).clamp(0, 86);
                let reduced = adjusted_damage - (adjusted_damage / 100) * tl_giap;
                let mut defended = reduced - player.combat.defense;
                if defended < 0 {
                    defended = 1;
                }
                let cell_armor = player.effects.cell_armor_reduction_percent();
                let damage = if cell_armor == 60 {
                    (defended / 100) * 40
                } else if cell_armor == 50 {
                    defended / 2
                } else {
                    defended
                };
                let minimum_hp = i64::from(player.effects.immortality());
                let final_damage = if minimum_hp > 0 && damage >= player.combat.hp {
                    (player.combat.hp - minimum_hp).max(0)
                } else {
                    damage
                };
                let hp_loss = final_damage;
                player.combat.hp = player.combat.hp.saturating_sub(hp_loss).max(0);
                let died = player.combat.hp == 0;
                let mut status_removals = Vec::new();
                if died {
                    let _death_bomb_roll =
                        random.next_long(100).expect("positive death-bomb bound");
                    let _gold_loss_roll =
                        10 + random.next_int(91).expect("positive gold-loss bound");
                    player.combat.mp = 0;
                    player.prepare_qckk_at_ms = None;
                    player.prepare_laser_at_ms = None;
                    player.prepare_bomb_at_ms = None;
                    player.targeting.pk_type = crate::PK_NON;
                    if player.blinded_until_ms.take().is_some() {
                        status_removals.push(40);
                    }
                    if player.sleep_until_ms.take().is_some() {
                        player.sleep_caster_id = None;
                        status_removals.push(41);
                    }
                    if player.teleport_blinded_until_ms.take().is_some() {
                        status_removals.push(40);
                    }
                }
                if final_damage > 0 || died {
                    player.combat_version = player.combat_version.wrapping_add(1);
                }
                (
                    final_damage,
                    player.combat.hp,
                    died,
                    status_removals,
                    player.combat_version,
                    player.session_id,
                )
            }
        };
        let reflection_percent = self.players[&player_id].technique.reflect_damage_percent;
        let recipients = self.recipients();
        let mut updates = Vec::new();
        if died {
            for effect_id in status_removals {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PlayerDeathEffectRemoved {
                        player_id,
                        zone: self.key,
                        effect_id,
                        combat_version,
                        session_id,
                    },
                });
            }
            let player = &self.players[&player_id];
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PlayerDied {
                    player_id,
                    zone: self.key,
                    position: player.position,
                    max_hp: player.combat.max_hp,
                    combat_version,
                    session_id,
                },
            });
        }
        updates.push(WorldUpdate {
            recipients: recipients.clone(),
            event: WorldEvent::PlayerDamaged {
                attacker_id: None,
                skill_id: None,
                source_mob_index: Some(mob_index),
                target_id: player_id,
                zone: self.key,
                damage,
                hp_remaining,
                attacker_mp: None,
                critical: false,
                died,
                combat_version,
                session_id,
            },
        });
        if reflection_percent != 0 {
            let mob = self
                .mobs
                .iter_mut()
                .find(|mob| mob.index == mob_index)
                .expect("damaged mob was already verified");
            let raw_reflected = damage.saturating_mul(i64::from(reflection_percent)) / 1_000;
            let reflected = raw_reflected.min(mob.hp.saturating_sub(1));
            let applied = mob_injury_damage(mob, reflected, true, false);
            let before_hp = mob.hp;
            mob.hp = mob.hp.saturating_sub(applied);
            let damage_reflected = before_hp.saturating_sub(mob.hp);
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::MobInjured {
                    zone: self.key,
                    mob_index,
                    damage: damage_reflected,
                    hp_remaining: mob.hp,
                },
            });
            updates.push(WorldUpdate {
                recipients,
                event: WorldEvent::MobDamageReflected {
                    zone: self.key,
                    mob_index,
                    damage: damage_reflected,
                    hp_remaining: mob.hp,
                },
            });
        }
        Ok(updates)
    }

    #[must_use]
    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    #[must_use]
    pub fn mob_count(&self) -> usize {
        self.mobs.len()
    }

    #[must_use]
    pub fn boss_count(&self) -> usize {
        self.bosses.len()
    }

    #[must_use]
    pub fn pet_count(&self) -> usize {
        self.pets.len()
    }

    #[must_use]
    pub fn companion_count(&self) -> usize {
        self.companions.len()
    }

    #[must_use]
    pub fn map_items(&self) -> &[MapItem] {
        &self.items
    }

    #[must_use]
    pub fn recipients(&self) -> Vec<PlayerId> {
        self.cached_recipients.clone()
    }

    pub(crate) fn has_capacity(&self) -> bool {
        nro_domain::is_home_map(self.key.map_id) || self.players.len() < self.max_players
    }

    pub(crate) fn needs_update(&self) -> bool {
        !self.players.is_empty()
            || !self.pets.is_empty()
            || !self.bosses.is_empty()
            || !self.items.is_empty()
            || self.dead_mobs_count > 0
    }

    pub(crate) fn join_boss(
        &mut self,
        boss: WorldBoss,
        now_ms: u64,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        if boss.zone != self.key {
            return Err(WorldError::BossMapMismatch {
                boss_id: boss.id,
                expected: boss.zone.map_id,
                actual: self.key.map_id,
            });
        }
        if self.bosses.contains_key(&boss.id) {
            return Err(WorldError::BossAlreadyActive(boss.id));
        }
        self.humanoid_order.push(HumanoidKey::Boss(boss.id));
        let recipients = self.recipients();
        let appearance = boss_appearance_update(&boss, self.key);
        if recipients.is_empty() {
            self.bosses.insert(boss.id, boss);
            return Ok(appearance.into_iter().collect());
        }
        let mut updates = vec![boss_joined_update(
            &boss,
            self.key,
            recipients.clone(),
            now_ms,
        )];
        if let Some(text) = boss.phase().start_chat.first() {
            updates.push(WorldUpdate {
                recipients,
                event: WorldEvent::BossChat {
                    boss_id: boss.id,
                    zone: self.key,
                    text: clean_boss_chat(text),
                },
            });
        }
        self.bosses.insert(boss.id, boss);
        updates.extend(appearance);
        Ok(updates)
    }

    pub(crate) fn leave_boss(&mut self, boss_id: i32) -> Result<Vec<WorldUpdate>, WorldError> {
        let held_by = self
            .bosses
            .get(&boss_id)
            .ok_or(WorldError::BossNotFound(boss_id))?
            .held_by;
        let mut updates = self.release_holds_by(PlayerId(i64::from(boss_id)));
        if let Some(caster_id) = held_by {
            updates.extend(self.release_holds_by(caster_id));
        }
        self.bosses
            .remove(&boss_id)
            .ok_or(WorldError::BossNotFound(boss_id))?;
        self.humanoid_order
            .retain(|target| *target != HumanoidKey::Boss(boss_id));
        let recipients = self.recipients();
        if recipients.is_empty() {
            return Ok(Vec::new());
        }
        updates.push(WorldUpdate {
            recipients,
            event: WorldEvent::BossLeft {
                boss_id,
                zone: self.key,
            },
        });
        Ok(updates)
    }
    pub(crate) fn boss_presence_updates(
        &self,
        player_id: PlayerId,
        now_ms: u64,
    ) -> Vec<WorldUpdate> {
        let mut bosses: Vec<_> = self.bosses.values().filter(|boss| boss.alive).collect();
        bosses.sort_unstable_by_key(|boss| boss.id);
        bosses
            .into_iter()
            .map(|boss| boss_joined_update(boss, self.key, vec![player_id], now_ms))
            .collect()
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn update_bosses(
        &mut self,
        now_ms: u64,
        joined_bosses: &mut Vec<(i32, ZoneKey)>,
        combat_enabled: bool,
        random: &mut JavaRandom,
    ) -> Vec<WorldUpdate> {
        if self.bosses.is_empty() {
            return Vec::new();
        }
        let recipients = self.recipients();
        let mut updates = Vec::new();
        let mut retired_holders = Vec::new();
        for boss in self.bosses.values_mut() {
            boss.mp = boss.phase().max_mp;
            let lifetime_expired = boss.phase().lifetime_ms.map_or(false, |lifetime| {
                now_ms.saturating_sub(boss.spawned_at_ms) >= lifetime
            });
            if boss.alive && lifetime_expired {
                mark_boss_dead(boss, now_ms);
                retired_holders.push(PlayerId(i64::from(boss.id)));
                if !recipients.is_empty() {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::BossLeft {
                            boss_id: boss.id,
                            zone: self.key,
                        },
                    });
                }
            }
        }
        if !retired_holders.is_empty() {
            updates.extend(self.update_skill_effects(now_ms));
        }
        for caster_id in retired_holders {
            updates.extend(self.release_holds_by(caster_id));
        }
        let key = self.key;
        let players = &mut self.players;
        let pets = &mut self.pets;
        let mut interrupted_holders = Vec::new();
        for boss in self.bosses.values_mut() {
            let boss_id = boss.id;
            if !boss.alive {
                if boss.phase().appear_type != WorldBossAppearType::AppearWithAnother
                    && boss
                        .respawn_at_ms
                        .is_some_and(|deadline| now_ms >= deadline)
                {
                    append_boss_respawn_updates(boss, key, &recipients, now_ms, &mut updates);
                    joined_bosses.push((boss_id, key));
                }
                continue;
            }

            if let Some(preparation) = boss.cadich_monkey_preparation.take() {
                if now_ms < preparation.finishes_at_ms {
                    boss.cadich_monkey_preparation = Some(preparation);
                    continue;
                }
                let base_hp = boss.max_hp;
                let base_attack = boss.attack;
                boss.monkey_base_max_hp = Some(base_hp);
                boss.monkey_base_attack = Some(base_attack);
                boss.max_hp = add_combat_percent(base_hp, 40);
                boss.attack = add_combat_percent(base_attack, 4);
                boss.hp = base_hp.saturating_mul(2).min(boss.max_hp);
                boss.monkey_until_ms = Some(now_ms.saturating_add(100_000));
                boss.monkey_level = 1;
                boss.monkey_head = Some(192);
                let [head, body, leg] = boss.transformation_parts(now_ms);
                let target_name = players
                    .get(&preparation.target_id)
                    .map_or(preparation.target_name.as_str(), |target| {
                        target.name.as_str()
                    });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossChat {
                        boss_id, zone: key,
                        text: format!("Thế nào {target_name}? Mi đã thấy phép biến hình của người Xayda rồi chứ?"),
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MonkeyTransformed {
                        player_id: PlayerId(i64::from(boss_id)),
                        skill_id: boss.monkey_skill_id().unwrap_or(-1),
                        zone: key,
                        level: 1,
                        duration_ms: 100_000,
                        monkey_head: 192,
                        head,
                        body,
                        leg,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossVitalsRefreshed {
                        boss_id,
                        zone: key,
                        hp: boss.hp,
                        max_hp: boss.max_hp,
                    },
                });
                continue;
            }

            if boss.blind_until_ms().is_some_and(|until| now_ms <= until)
                || boss.sleep_until_ms.is_some_and(|until| now_ms <= until)
                || boss.held_until_ms.is_some_and(|until| now_ms <= until)
                || boss.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms)
            {
                continue;
            }

            let middle_chat = (!boss.phase().middle_chat.is_empty()
                && now_ms.saturating_sub(boss.last_chat_at_ms) >= BOSS_MIDDLE_CHAT_INTERVAL_MS)
                .then(|| {
                    let chat_index = boss.middle_chat_index % boss.phase().middle_chat.len();
                    clean_boss_chat(&boss.phase().middle_chat[chat_index])
                });
            if let Some(text) = middle_chat {
                boss.last_chat_at_ms = now_ms;
                boss.middle_chat_index = boss.middle_chat_index.wrapping_add(1);
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossChat {
                        boss_id,
                        zone: key,
                        text,
                    },
                });
            }

            if boss.holding_until_ms.is_some_and(|until| now_ms <= until) {
                continue;
            }
            if boss.is_broly()
                && now_ms.saturating_sub(boss.last_special_ms.max(boss.spawned_at_ms))
                    >= crate::BROLY_RECHARGE_INTERVAL_MS
            {
                boss.last_special_ms = now_ms;
                boss.grow_broly_max_hp(now_ms);
                boss.selected_skill_id = None;
                boss.selected_skill_index = None;
                boss.last_skill_selection_at_ms = Some(now_ms);
                recover_boss_energy(boss, now_ms, 25, key, &recipients, &mut updates);
                interrupted_holders.push(PlayerId(i64::from(boss_id)));
                continue;
            }
            let candidates = boss_target_candidates(&self.boss_target_order, players, pets);
            if boss.is_snake_way_cadich() && combat_enabled && boss.effective_pk_type() == PK_ALL {
                if now_ms.saturating_sub(boss.last_attack_at_ms) <= 100 {
                    continue;
                }
                boss.last_attack_at_ms = now_ms;
                let Some(target) = boss
                    .target_cache
                    .select(Some(&candidates), now_ms, random)
                    .filter(|target| target.alive)
                else {
                    continue;
                };
                if boss.hp < boss.max_hp / 2 && !boss.cadich_monkey_used {
                    boss.cadich_monkey_used = true;
                    boss.cadich_monkey_preparation = Some(crate::model::CadichMonkeyPreparation {
                        finishes_at_ms: now_ms.saturating_add(2_000),
                        target_id: target.id,
                        target_name: match target.key {
                            BossTargetKey::Player(id) => players[&id].name.clone(),
                            BossTargetKey::Pet(master_id) => pets[&master_id].name.clone(),
                        },
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::BossChat {
                            boss_id,
                            zone: key,
                            text: "Ha ha ha, ha ha ha".to_owned(),
                        },
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MonkeyCastStarted {
                            player_id: PlayerId(i64::from(boss_id)),
                            skill_id: boss.monkey_skill_id().unwrap_or(-1),
                            zone: key,
                        },
                    });
                    continue;
                }
            }
            if !combat_enabled || boss.effective_pk_type() != PK_ALL {
                continue;
            }
            let available_skills = if boss.is_snake_way_cadich() {
                &boss.phase().skills[..boss.phase().skills.len().min(3)]
            } else {
                &boss.phase().skills
            };
            let skill_count = available_skills.len();
            let uses_defined_skill = !available_skills.is_empty();
            let base_attack_prepared = uses_defined_skill && !boss.is_snake_way_cadich();
            let (target, skill_index) = if base_attack_prepared {
                let Some(plan) = boss.prepare_base_attack(Some(&candidates), now_ms, random) else {
                    continue;
                };
                if let Some(position) = plan.movement {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::BossMoved {
                            boss_id,
                            zone: key,
                            position,
                        },
                    });
                }
                if !plan.within_range {
                    continue;
                }
                (plan.target, Some(plan.skill_index))
            } else {
                if uses_defined_skill && !boss.try_skill_selection_attempt(now_ms) {
                    continue;
                }
                let Some(target) = boss
                    .target_cache
                    .select(Some(&candidates), now_ms, random)
                    .filter(|target| target.alive)
                else {
                    continue;
                };
                let skill_index = if uses_defined_skill {
                    boss.select_defined_skill(skill_count, random)
                } else {
                    None
                };
                if uses_defined_skill && skill_index.is_none() {
                    continue;
                }
                (target, skill_index)
            };
            let target_id = target.id;
            let target_position = target.position;
            let (
                skill_id,
                attack_cooldown_ms,
                damage_percent,
                attack_range,
                is_recharge,
                is_hypnosis,
                hypnosis_duration_ms,
                hold_duration_ms,
                teleport_stun_duration_ms,
                solar_flare_point,
                monkey_point,
            ) = if !uses_defined_skill {
                (
                    boss.phase().skill_id,
                    boss.phase().attack_cooldown_ms,
                    100_i16,
                    500_i32,
                    false,
                    false,
                    0,
                    None,
                    None,
                    None,
                    None,
                )
            } else {
                let skill_idx = skill_index.unwrap();
                let skill = &boss.phase().skills[skill_idx];
                let is_recharge = skill.template_id.0 == 8;
                let is_hypnosis = skill.template_id.0 == 22;
                let range = java_boss_skill_attack_range(skill.template_id);
                (
                    skill.skill_id,
                    skill.cooldown_ms,
                    skill.damage_percent,
                    range,
                    is_recharge,
                    is_hypnosis,
                    if is_hypnosis {
                        (skill.point.max(1) as u64 + 4) * 1_000
                    } else {
                        0
                    },
                    (skill.template_id.0 == 23).then_some(skill.point.max(1) as u64 * 5_000),
                    (skill.template_id.0 == 20).then_some((skill.point.max(1) as u64 + 1) * 500),
                    (skill.template_id.0 == 6).then_some(skill.point.max(1)),
                    (skill.template_id.0 == 13).then_some(skill.point.clamp(1, 7) as u8),
                )
            };
            if skill_id < 0 {
                continue;
            }
            boss.selected_skill_id = Some(skill_id);
            boss.selected_skill_index = skill_index;
            let cooling = if let Some(index) = skill_index {
                boss.skill_is_cooling(index, attack_cooldown_ms, now_ms)
            } else {
                let cooldown_ms = boss.scaled_broly_cooldown_ms(attack_cooldown_ms);
                now_ms.saturating_sub(boss.last_attack_at_ms) < cooldown_ms
            };
            if cooling {
                continue;
            }
            if skill_index.is_some_and(|index| !boss.can_use_skill_with_mana(index)) {
                continue;
            }
            let is_ginyu_leader = matches!(
                crate::model::boss_ginyu_role(boss.legacy_id()),
                Some(crate::model::GinyuRole::Leader)
            );
            if is_ginyu_leader && now_ms.saturating_sub(boss.last_special_ms) >= 10_000 {
                boss.last_special_ms = now_ms;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossChat {
                        boss_id,
                        zone: key,
                        text: "Úm ba la xì bùa".to_owned(),
                    },
                });
                {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectApplied {
                            caster_id: PlayerId(i64::from(boss_id)),
                            player_id: target_id,
                            zone: key,
                            effect_id: 38,
                            duration_ms: 10_000,
                        },
                    });
                }
            }
            if is_hypnosis {
                if base_attack_prepared
                    || java_boss_within_attack_range(boss.position, target_position, attack_range)
                {
                    let deadline = Some(now_ms.saturating_add(hypnosis_duration_ms));
                    let caster = Some(PlayerId(i64::from(boss_id)));
                    match target.key {
                        BossTargetKey::Player(id) => {
                            let target =
                                players.get_mut(&id).expect("cached player is in this zone");
                            target.sleep_until_ms = deadline;
                            target.sleep_caster_id = caster;
                        }
                        BossTargetKey::Pet(master_id) => {
                            let target = pets
                                .get_mut(&master_id)
                                .expect("cached pet is in this zone");
                            target.sleep_until_ms = deadline;
                            target.sleep_caster_id = caster;
                        }
                    }
                    boss.last_attack_at_ms = now_ms;
                    boss.record_selected_skill_use(now_ms);
                    boss.attack_count = boss.attack_count.wrapping_add(1);
                    interrupted_holders.push(PlayerId(i64::from(boss_id)));
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::SkillActivated {
                            player_id: PlayerId(i64::from(boss_id)),
                            skill_id,
                            zone: key,
                        },
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::BossChat {
                            boss_id,
                            zone: key,
                            text: "Các ngươi không nhúc nhích được sao?".to_owned(),
                        },
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectApplied {
                            caster_id: PlayerId(i64::from(boss_id)),
                            player_id: target_id,
                            zone: key,
                            effect_id: 41,
                            duration_ms: hypnosis_duration_ms,
                        },
                    });
                    continue;
                }
            }
            if is_recharge {
                if boss.is_broly() {
                    continue;
                }
                let legacy_id = boss.legacy_id();
                let is_broly_family =
                    matches!(legacy_id, -1 | -2 | -63 | -64 | -65 | -700 | -241003)
                        || (legacy_id <= -100_000
                            && (legacy_id % 100_000 == -1 || legacy_id % 100_000 == -2));
                if is_broly_family {
                    if now_ms.saturating_sub(boss.last_special_ms) < 10_000 {
                        boss.last_attack_at_ms = now_ms;
                        boss.record_selected_skill_use(now_ms);
                        continue;
                    }
                    boss.last_special_ms = now_ms;
                    boss.grow_broly_max_hp(now_ms);
                }
                recover_boss_energy(boss, now_ms, 10, key, &recipients, &mut updates);
                interrupted_holders.push(PlayerId(i64::from(boss_id)));
                continue;
            }
            if !base_attack_prepared
                && !java_boss_within_attack_range(boss.position, target_position, attack_range)
            {
                const BOSS_MOVE_CADENCE_MS: u64 = 400;
                if now_ms.saturating_sub(boss.last_move_at_ms) >= BOSS_MOVE_CADENCE_MS {
                    boss.last_move_at_ms = now_ms;
                    let position = move_towards(boss.position, target_position, 35);
                    boss.position = position;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::BossMoved {
                            boss_id,
                            zone: key,
                            position,
                        },
                    });
                }
                continue;
            }
            if let Some(point) = monkey_point {
                const MONKEY_HEADS: [i16; 7] = [192, 195, 196, 199, 197, 200, 198];
                let monkey_head = MONKEY_HEADS[usize::from(point - 1)];
                let duration_ms = (u64::from(point) + 5) * 10_000;
                let base_hp = boss.monkey_base_max_hp.unwrap_or(boss.max_hp);
                let base_attack = boss.monkey_base_attack.unwrap_or(boss.attack);
                boss.monkey_base_max_hp = Some(base_hp);
                boss.monkey_base_attack = Some(base_attack);
                boss.max_hp = add_combat_percent(base_hp, i64::from(point + 3) * 10);
                boss.attack = add_combat_percent(base_attack, i64::from(point + 3));
                boss.hp = boss.hp.saturating_mul(2).min(boss.max_hp);
                boss.monkey_until_ms = Some(now_ms.saturating_add(duration_ms));
                boss.monkey_level = point;
                boss.monkey_head = Some(monkey_head);
                boss.last_attack_at_ms = now_ms;
                boss.record_selected_skill_use(now_ms);
                boss.attack_count = boss.attack_count.wrapping_add(1);
                let [head, body, leg] = boss.transformation_parts(now_ms);
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MonkeyCastStarted {
                        player_id: PlayerId(i64::from(boss_id)),
                        skill_id,
                        zone: key,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MonkeyTransformed {
                        player_id: PlayerId(i64::from(boss_id)),
                        skill_id,
                        zone: key,
                        level: point,
                        duration_ms,
                        monkey_head,
                        head,
                        body,
                        leg,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossVitalsChanged {
                        boss_id,
                        zone: key,
                        hp: boss.hp,
                        max_hp: boss.max_hp,
                    },
                });
                continue;
            }
            if let Some(duration_ms) = hold_duration_ms {
                let caster_id = PlayerId(i64::from(boss_id));
                let mut released = boss.holding.active || boss.holding_until_ms.is_some();
                let previous_target = boss.holding.target.take();
                boss.holding.active = false;
                for player in players.values_mut() {
                    if player.held_by == Some(caster_id)
                        || previous_target == Some(WorldSkillTarget::Player(player.id))
                    {
                        player.held_until_ms = None;
                        player.held_by = None;
                        released = true;
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EffectRemoved {
                                player_id: player.id,
                                zone: key,
                                effect_id: 32,
                            },
                        });
                    }
                }
                for pet in pets.values_mut() {
                    if pet.held_by == Some(caster_id)
                        || previous_target == Some(WorldSkillTarget::Pet(pet.master_id))
                    {
                        pet.held_until_ms = None;
                        pet.held_by = None;
                        released = true;
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EffectRemoved {
                                player_id: pet.id,
                                zone: key,
                                effect_id: 32,
                            },
                        });
                    }
                }
                if released {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectRemoved {
                            player_id: caster_id,
                            zone: key,
                            effect_id: 32,
                        },
                    });
                }
                boss.last_attack_at_ms = now_ms;
                boss.record_selected_skill_use(now_ms);
                boss.attack_count = boss.attack_count.wrapping_add(1);
                boss.holding_until_ms = Some(now_ms.saturating_add(duration_ms));
                boss.holding = HoldingState {
                    active: true,
                    started_at_ms: now_ms,
                    duration_ms,
                    target: None,
                };
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::SkillActivated {
                        player_id: caster_id,
                        skill_id,
                        zone: key,
                    },
                });
                let deadline = Some(now_ms.saturating_add(duration_ms));
                let applied = match target.key {
                    BossTargetKey::Player(id) => {
                        let target = players.get_mut(&id).expect("cached player is in this zone");
                        if target.prepare_qckk_at_ms.is_none()
                            && target.prepare_laser_at_ms.is_none()
                            && target.prepare_bomb_at_ms.is_none()
                        {
                            target.held_until_ms = deadline;
                            target.held_by = Some(caster_id);
                            true
                        } else {
                            false
                        }
                    }
                    BossTargetKey::Pet(master_id) => {
                        let target = pets
                            .get_mut(&master_id)
                            .expect("cached pet is in this zone");
                        target.held_until_ms = deadline;
                        target.held_by = Some(caster_id);
                        true
                    }
                };
                if applied {
                    boss.holding.target = Some(match target.key {
                        BossTargetKey::Player(id) => WorldSkillTarget::Player(id),
                        BossTargetKey::Pet(master_id) => WorldSkillTarget::Pet(master_id),
                    });
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectApplied {
                            caster_id,
                            player_id: target_id,
                            zone: key,
                            effect_id: 32,
                            duration_ms,
                        },
                    });
                }
                continue;
            }
            if let Some(point) = solar_flare_point {
                let duration_ms = (u64::try_from(point).unwrap_or(1) + 2) * 1_000;
                let deadline = now_ms.saturating_add(duration_ms);
                let radius = 120 + point.saturating_mul(30);
                let mut affected_players = Vec::new();
                for target in players.values_mut() {
                    if target.combat.alive()
                        && !target.activation_sets.solar_flare_immune
                        && within_range(boss.position, target.position, radius)
                    {
                        target.blinded_until_ms = Some(deadline);
                        affected_players.push(target.id);
                    }
                }
                for pet in pets.values_mut() {
                    if pet.combat.alive()
                        && pet.status != PetStatus::GoHome
                        && !pet.activation_sets.solar_flare_immune
                        && within_range(boss.position, pet.position, radius)
                    {
                        pet.blinded_until_ms = Some(deadline);
                        affected_players.push(pet.id);
                    }
                }
                affected_players.sort_unstable_by_key(|player_id| player_id.0);
                boss.last_attack_at_ms = now_ms;
                boss.record_selected_skill_use(now_ms);
                boss.attack_count = boss.attack_count.wrapping_add(1);
                interrupted_holders.push(PlayerId(i64::from(boss_id)));
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::SolarFlare {
                        caster_id: PlayerId(i64::from(boss_id)),
                        skill_id,
                        duration_ms,
                        zone: key,
                        affected_players: affected_players.clone(),
                        affected_mobs: Vec::new(),
                    },
                });
                for target_id in affected_players {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectApplied {
                            caster_id: target_id,
                            player_id: target_id,
                            zone: key,
                            effect_id: 40,
                            duration_ms,
                        },
                    });
                }
                continue;
            }
            if skill_index
                .is_some_and(|index| boss.phase().skills[index].template_id == SkillTemplateId(9))
            {
                boss.consume_kaioken_hp();
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossVitalsChanged {
                        boss_id,
                        zone: key,
                        hp: boss.hp,
                        max_hp: boss.max_hp,
                    },
                });
            }
            let critical = teleport_stun_duration_ms.is_some()
                || boss.critical_after_teleport
                || boss.is_monkey(now_ms);
            let base_damage = if teleport_stun_duration_ms.is_some() {
                let (first_roll, final_roll, subtract_final_variance) =
                    java_teleport_damage_rolls(now_ms, i64::from(boss_id), target_id.0);
                calculate_java_teleport_damage(
                    boss.attack,
                    first_roll,
                    final_roll,
                    subtract_final_variance,
                )
                .unwrap_or(i64::MAX)
            } else if critical {
                calculate_java_damage(
                    boss.attack,
                    i64::from(damage_percent.max(0)),
                    true,
                    deterministic_variance(now_ms, i64::from(boss_id), target_id.0),
                )
                .unwrap_or(i64::MAX)
            } else if damage_percent > 0 {
                boss.attack.saturating_mul(i64::from(damage_percent)) / 100
            } else {
                boss.attack
            };
            let misses_after_movement = key.map_id != MapId(113)
                && skill_index.is_some_and(|index| {
                    matches!(boss.phase().skills[index].template_id.0, 0 | 2 | 4 | 9 | 17)
                })
                && !java_boss_within_attack_range(boss.position, target_position, 100);
            let hit_damage = if misses_after_movement {
                0
            } else {
                base_damage.max(1)
            };
            if teleport_stun_duration_ms.is_some() {
                boss.position = target_position;
                boss.last_move_at_ms = now_ms;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossChat {
                        boss_id,
                        zone: key,
                        text: "Dịch chuyển tức thời".to_owned(),
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PlayerTeleported {
                        player_id: PlayerId(i64::from(boss_id)),
                        zone: key,
                        position: target_position,
                    },
                });
            }
            let damage_event = match target.key {
                BossTargetKey::Player(target_id) => {
                    let target = players
                        .get_mut(&target_id)
                        .expect("target came from the same zone");
                    let reflection_percent = target.technique.reflect_damage_percent;
                    let result = injure_world_player_by_boss(
                        target,
                        hit_damage,
                        false,
                        self.key.map_id,
                        0,
                        now_ms,
                        boss_id,
                    );
                    let (damage, hp_remaining, died, combat_version, session_id) = match result {
                        Ok(result) => {
                            target
                                .targeting
                                .temporary_enemies
                                .insert(PlayerId(i64::from(boss_id)));
                            if result.damage > 0 && target.sleep_until_ms.take().is_some() {
                                target.sleep_caster_id = None;
                                updates.push(WorldUpdate {
                                    recipients: recipients.clone(),
                                    event: WorldEvent::EffectRemoved {
                                        player_id: target.id,
                                        zone: key,
                                        effect_id: 41,
                                    },
                                });
                            }
                            (
                                result.damage,
                                result.hp_remaining,
                                result.died,
                                target.combat_version,
                                target.session_id,
                            )
                        }
                        Err(_) => continue,
                    };
                    if reflection_percent > 0 && damage > 0 {
                        let raw_reflected =
                            damage.saturating_mul(i64::from(reflection_percent)) / 1_000;
                        let reflected = raw_reflected.min(boss.hp.saturating_sub(1).max(0));
                        let applied = boss.damage_after_immunity(reflected);
                        boss.hp = boss.hp.saturating_sub(applied);
                        let recovered = boss.recover_broly_after_damage(applied, now_ms);
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::BossDamageReflected {
                                boss_id,
                                zone: key,
                                damage: applied,
                                hp_remaining: boss.hp,
                            },
                        });
                        if recovered {
                            updates.push(WorldUpdate {
                                recipients: recipients.clone(),
                                event: WorldEvent::BossVitalsChanged {
                                    boss_id,
                                    zone: key,
                                    hp: boss.hp,
                                    max_hp: boss.max_hp,
                                },
                            });
                        }
                    }
                    WorldEvent::BossPlayerDamaged {
                        boss_id,
                        skill_id,
                        target_id,
                        zone: key,
                        damage,
                        hp_remaining,
                        critical,
                        died,
                        combat_version,
                        session_id,
                    }
                }
                BossTargetKey::Pet(master_id) => {
                    let target = pets
                        .get_mut(&master_id)
                        .expect("cached pet is in this zone");
                    let shield_active = target.shield_until_ms.is_some_and(|until| now_ms <= until);
                    let revive_protected = target.revive_protected_at(now_ms);
                    let reduction = i64::from(
                        target
                            .activation_sets
                            .damage_reduction_percent
                            .clamp(0, 100),
                    );
                    let damage = if revive_protected {
                        0
                    } else {
                        hit_damage.saturating_sub(hit_damage.saturating_mul(reduction) / 100)
                    };
                    target.invisibility.record_boss_hit(now_ms);
                    let result = if revive_protected {
                        Ok(DamageResult {
                            damage: 0,
                            hp_remaining: target.combat.hp,
                            died: false,
                        })
                    } else {
                        target.combat.injure(
                            if shield_active {
                                if is_java_instance_map(key.map_id) {
                                    10
                                } else {
                                    1
                                }
                            } else {
                                damage
                            },
                            shield_active,
                        )
                    };
                    let Ok(result) = result else {
                        continue;
                    };
                    if result.died {
                        target.record_death(now_ms);
                    }
                    if result.damage > 0 && target.sleep_until_ms.take().is_some() {
                        target.sleep_caster_id = None;
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EffectRemoved {
                                player_id: target.id,
                                zone: key,
                                effect_id: 41,
                            },
                        });
                    }
                    if target.shield_until_ms.is_some()
                        && ((shield_active
                            && damage.saturating_sub(target.combat.defense) > target.combat.max_hp)
                            || result.died)
                    {
                        target.shield_until_ms = None;
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::EffectRemoved {
                                player_id: target.id,
                                zone: key,
                                effect_id: 33,
                            },
                        });
                    }
                    target
                        .targeting
                        .temporary_enemies
                        .insert(PlayerId(i64::from(boss_id)));
                    target.combat_version = target.combat_version.wrapping_add(1);
                    WorldEvent::BossPetDamaged {
                        boss_id,
                        skill_id,
                        master_id,
                        pet_id: target.id,
                        zone: key,
                        actor: target.actor_context(key),
                        damage: result.damage,
                        hp_remaining: result.hp_remaining,
                        critical,
                        died: result.died,
                        combat_version: target.combat_version,
                        session_id: target.owner_session_id,
                    }
                }
            };
            boss.last_attack_at_ms = now_ms;
            boss.record_selected_skill_use(now_ms);
            boss.attack_count = boss.attack_count.wrapping_add(1);
            boss.critical_after_teleport = teleport_stun_duration_ms.is_some();
            interrupted_holders.push(PlayerId(i64::from(boss_id)));
            let died = matches!(
                &damage_event,
                WorldEvent::BossPlayerDamaged { died: true, .. }
                    | WorldEvent::BossPetDamaged { died: true, .. }
            );
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: damage_event,
            });
            if let Some(duration_ms) = teleport_stun_duration_ms.filter(|_| !died) {
                let deadline = Some(now_ms.saturating_add(duration_ms));
                match target.key {
                    BossTargetKey::Player(id) => {
                        players
                            .get_mut(&id)
                            .expect("cached player is in this zone")
                            .teleport_blinded_until_ms = deadline
                    }
                    BossTargetKey::Pet(master_id) => {
                        pets.get_mut(&master_id)
                            .expect("cached pet is in this zone")
                            .teleport_blinded_until_ms = deadline
                    }
                }
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectApplied {
                        caster_id: PlayerId(i64::from(boss_id)),
                        player_id: target_id,
                        zone: key,
                        effect_id: 40,
                        duration_ms,
                    },
                });
                if matches!(target.key, BossTargetKey::Player(_)) {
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
            }
        }
        for caster_id in interrupted_holders {
            updates.extend(self.release_holds_by(caster_id));
        }
        updates.retain(|update| {
            !update.recipients.is_empty()
                || matches!(
                    update.event,
                    WorldEvent::BossPetDamaged { .. } | WorldEvent::BossAppeared { .. }
                )
        });
        updates
    }

    pub(crate) fn update_satellites(&mut self, now_ms: u64) -> Vec<WorldUpdate> {
        if self.players.is_empty() || self.items.is_empty() {
            return Vec::new();
        }
        let satellites: Vec<_> = self
            .items
            .iter()
            .filter(|item| item.item_type == 22 && matches!(item.template_id.0, 342..=345))
            .map(|item| (item.template_id, item.position, item.owner, item.clan_id))
            .collect();
        if satellites.is_empty() {
            return Vec::new();
        }

        let mut updates = Vec::new();
        for player in self.players.values_mut() {
            if !player.combat.alive() {
                continue;
            }
            let mut hp_recovered = 0_i64;
            let mut mp_recovered = 0_i64;
            for template_id in [342_i16, 343, 344, 345].map(ItemTemplateId) {
                let in_range = satellites
                    .iter()
                    .any(|(candidate, position, owner, clan_id)| {
                        *candidate == template_id
                            && (*owner == Some(player.id)
                                || clan_id.is_some() && *clan_id == player.clan_id)
                            && position_within_satellite_radius(player.position, *position)
                    });
                if !in_range {
                    continue;
                }
                let (hp, mp) = player.refresh_satellite_effect(template_id, now_ms);
                hp_recovered = hp_recovered.saturating_add(hp);
                mp_recovered = mp_recovered.saturating_add(mp);
            }
            if hp_recovered > 0 || mp_recovered > 0 {
                player.combat_version = player.combat_version.wrapping_add(1);
                updates.push(WorldUpdate {
                    recipients: vec![player.id],
                    event: WorldEvent::SatelliteVitalsRestored {
                        player_id: player.id,
                        zone: self.key,
                        hp: player.combat.hp,
                        mp: player.combat.mp,
                        hp_recovered,
                        mp_recovered,
                        combat_version: player.combat_version,
                    },
                });
            }
        }
        updates
    }

    pub(crate) fn damage_pet_from_mob(
        &mut self,
        mob_index: i16,
        master_id: PlayerId,
        raw_damage: i64,
        now_ms: u64,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        if raw_damage < 0 {
            return Err(CombatError::InvalidDamage.into());
        }
        let mob = self
            .mobs
            .iter()
            .find(|mob| mob.index == mob_index)
            .ok_or(WorldError::MobNotFound(mob_index))?;
        if !mob.alive {
            return Err(WorldError::MobDead(mob_index));
        }
        if self.mob_is_blinded(mob_index, now_ms) {
            return Err(WorldError::MobStunned(mob_index));
        }
        let elite_behavior = mob.elite_level > 0 && !is_java_instance_map(self.key.map_id);
        let pet = self
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if !pet.combat.alive() {
            return Err(CombatError::Dead.into());
        }
        let mut adjusted_damage = if pet.disciple_charm_active {
            raw_damage / 2
        } else {
            raw_damage
        };
        if elite_behavior {
            adjusted_damage = pet.combat.max_hp.saturating_mul(10) / 100;
        }
        let result = if pet.shield_until_ms.is_some_and(|until| now_ms <= until)
            || pet.revive_protected_at(now_ms)
        {
            DamageResult {
                damage: 0,
                hp_remaining: pet.combat.hp,
                died: false,
            }
        } else {
            pet.combat.injure(adjusted_damage, false)?
        };
        if result.died {
            pet.record_death(now_ms);
        }
        pet.combat_version = pet.combat_version.wrapping_add(1);
        let event = WorldEvent::PetDamaged {
            master_id,
            pet_id: pet.id,
            source_mob_index: mob_index,
            zone: self.key,
            damage: result.damage,
            hp_remaining: result.hp_remaining,
            died: result.died,
            combat_version: pet.combat_version,
        };
        Ok(vec![WorldUpdate {
            recipients: self.recipients(),
            event,
        }])
    }

    pub(crate) fn select_mob_target(&self, mob: &MobState, now_ms: u64) -> Option<MobTarget> {
        let temporary_enemies = self
            .mob_ai
            .get(&mob.index)
            .map(|state| &state.temporary_enemies);
        let fallback_enabled = mob_has_fallback_player_target(mob);
        let mut temporary_distance = i64::from(MOB_TEMPORARY_TARGET_RANGE);
        let mut fallback_distance = i64::from(MOB_FALLBACK_TARGET_RANGE);
        let mut nearest_temporary = None;
        let mut nearest_fallback = None;
        for member in &self.humanoid_order {
            let (target_id, pet_master_id, position) = match member {
                HumanoidKey::Player(player_id) => {
                    let Some(player) = self.players.get(player_id) else {
                        continue;
                    };
                    if !player.combat.alive() || player.satellite_defend_active(now_ms) {
                        continue;
                    }
                    (player.id, None, player.position)
                }
                HumanoidKey::Pet(master_id) => {
                    let Some(pet) = self.pets.get(master_id) else {
                        continue;
                    };
                    if !pet.combat.alive() || pet.is_invisible() {
                        continue;
                    }
                    (pet.id, Some(*master_id), pet.position)
                }
                HumanoidKey::Boss(_) => continue,
            };
            let distance = distance_squared(mob.position, position).isqrt();
            if distance <= temporary_distance
                && temporary_enemies.is_some_and(|enemies| enemies.contains(&target_id))
            {
                temporary_distance = distance;
                nearest_temporary = Some((target_id, pet_master_id));
            }
            if fallback_enabled && distance <= fallback_distance {
                fallback_distance = distance;
                nearest_fallback = Some((target_id, pet_master_id));
            }
        }
        if let Some((player_id, pet_master_id)) = nearest_temporary {
            return Some(MobTarget {
                player_id,
                pet_master_id,
                cooldown_ms: MOB_TEMPORARY_ATTACK_COOLDOWN_MS,
            });
        }
        nearest_fallback.map(|(player_id, pet_master_id)| MobTarget {
            player_id,
            pet_master_id,
            cooldown_ms: MOB_FALLBACK_ATTACK_COOLDOWN_MS,
        })
    }

    pub(crate) fn mob_is_blinded(&self, mob_index: i16, now_ms: u64) -> bool {
        self.mob_ai.get(&mob_index).is_some_and(|state| {
            state.blind_until_ms().is_some_and(|until| now_ms <= until)
                || state.sleep_until_ms.is_some_and(|until| now_ms <= until)
                || state.held_until_ms.is_some_and(|until| now_ms <= until)
                || state.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms)
        })
    }

    pub(crate) fn mob_attack_prevented_by_effect(&self, mob_index: i16, now_ms: u64) -> bool {
        self.mob_ai.get(&mob_index).is_some_and(|state| {
            state.blind_until_ms().is_some_and(|until| now_ms <= until)
                || state.sleep_until_ms.is_some_and(|until| now_ms <= until)
                || state.held_until_ms.is_some_and(|until| now_ms <= until)
        })
    }

    #[cfg(test)]
    pub(crate) fn update_mob_attacks(&mut self, now_ms: u64) -> Vec<WorldUpdate> {
        self.update_mob_attacks_with_random(now_ms, &mut JavaRandom::new(0))
    }

    pub(crate) fn update_mob_attacks_with_random(
        &mut self,
        now_ms: u64,
        random: &mut JavaRandom,
    ) -> Vec<WorldUpdate> {
        let mut updates = Vec::new();
        for mob_index in 0..self.mobs.len() {
            let mob = self.mobs[mob_index];
            if !mob_can_auto_attack(&mob, self.key.map_id)
                || self.mob_attack_prevented_by_effect(mob.index, now_ms)
            {
                continue;
            }
            let last_attack_at_ms = self
                .mob_ai
                .get(&mob.index)
                .and_then(|state| state.last_attack_at_ms);
            // Both Java target modes have at least this cooldown. Checking the
            // lower bound before target selection avoids scanning every player
            // on the intervening world ticks.
            if last_attack_at_ms
                .is_some_and(|last| now_ms.saturating_sub(last) < MOB_TEMPORARY_ATTACK_COOLDOWN_MS)
            {
                continue;
            }
            let Some(target) = self.select_mob_target(&mob, now_ms) else {
                if last_attack_at_ms.is_none_or(|last| {
                    now_ms.saturating_sub(last) > MOB_FALLBACK_ATTACK_COOLDOWN_MS
                }) {
                    self.mob_ai.entry(mob.index).or_default().last_attack_at_ms = Some(now_ms);
                }
                continue;
            };
            let due = last_attack_at_ms
                .is_none_or(|last| now_ms.saturating_sub(last) > target.cooldown_ms);
            if !due {
                continue;
            }
            let fixed_damage = self
                .mob_ai
                .get(&mob.index)
                .map_or(0, |state| state.fixed_attack_damage);
            let raw_damage = mob_base_attack_damage(&mob, fixed_damage, random);
            let mob_updates = if let Some(master_id) = target.pet_master_id {
                self.damage_pet_from_mob(mob.index, master_id, raw_damage, now_ms)
            } else {
                self.damage_player_from_mob(mob.index, target.player_id, raw_damage, now_ms, random)
            };
            let Ok(mob_updates) = mob_updates else {
                continue;
            };
            self.mob_ai.entry(mob.index).or_default().last_attack_at_ms = Some(now_ms);
            updates.extend(mob_updates);
        }
        updates
    }

    fn red_ribbon_bulon_can_respawn(&self) -> bool {
        self.key.map_id == MapId(59)
            && self.bosses.values().any(|boss| boss.alive && boss.legacy_id() == -4)
    }

    pub(crate) fn update_mob_respawns(
        &mut self,
        now_ms: u64,
        random: &mut JavaRandom,
    ) -> Vec<WorldUpdate> {
        if self.dead_mobs_count == 0 {
            return Vec::new();
        }
        let mut updates = Vec::new();
        let mut elite_present = self.mobs.iter().any(|mob| mob.elite_level > 0);
        let bulon_can_respawn = self.red_ribbon_bulon_can_respawn();
        for mob in &mut self.mobs {
            if mob.alive || mob.respawn_at_ms.is_none_or(|deadline| now_ms <= deadline) {
                continue;
            }
            if self.key.map_id == MapId(59) && mob.template_id == MobTemplateId(22) && !bulon_can_respawn {
                mob.respawn_at_ms = None;
                self.dead_mobs_count = self.dead_mobs_count.saturating_sub(1);
                continue;
            }
            mob.hp = mob.max_hp;
            let percent = i32::from(mob.potential_percent) + random.next_int(5).unwrap() - 2;
            mob.max_potential = (i128::from(mob.max_hp) * i128::from(percent) / 100)
                .clamp(0, i128::from(i64::MAX)) as i64;
            mob.alive = true;
            mob.respawn_at_ms = None;
            self.dead_mobs_count = self.dead_mobs_count.saturating_sub(1);
            updates.push(mob_respawn_update(
                mob,
                self.key,
                &self.cached_recipients,
                &mut elite_present,
                random,
            ));
            let state = self.mob_ai.entry(mob.index).or_default();
            if !matches!(self.map_type, 2 | 4 | 6 | 7 | 8)
                && !is_java_big_boss(mob.template_id)
                && mob.hp > 0
                && now_ms.saturating_sub(state.recovery_at_ms) > 30_000
            {
                state.recovery_at_ms = now_ms;
                if mob.hp < mob.max_hp {
                    let healing = mob.max_hp / 10;
                    mob.hp = mob.hp.wrapping_add(healing);
                    updates.push(WorldUpdate {
                        recipients: self.cached_recipients.clone(),
                        event: WorldEvent::MobHealthRecovered {
                            zone: self.key,
                            mob_index: mob.index,
                            hp_remaining: mob.hp,
                            reported_damage: if healing > 0 {
                                1
                            } else {
                                healing.wrapping_abs()
                            },
                        },
                    });
                } else {
                    updates.push(mob_respawn_update(
                        mob,
                        self.key,
                        &self.cached_recipients,
                        &mut elite_present,
                        random,
                    ));
                }
            }
        }
        updates
    }

    pub(crate) fn update_map_items(&mut self, now_ms: u64) -> Vec<WorldUpdate> {
        let mut updates = Vec::new();
        let key = self.key;
        let players = &self.players;
        let recipients = &self.cached_recipients;
        self.items.retain_mut(|item| {
            let age_ms = now_ms.saturating_sub(item.created_at_ms);
            let owner_left_special_map = key.map_id.0 == 52
                && item.template_id.0 == 726
                && item
                    .owner
                    .is_some_and(|owner| !players.contains_key(&owner));
            let temporary_marker_expired = item.template_id.0 == 460
                && item.owner == Some(PlayerId(123_456_789))
                && age_ms >= 5_000;
            if owner_left_special_map || temporary_marker_expired {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MapItemDisappeared {
                        zone: key,
                        item_id: item.id,
                    },
                });
                return false;
            }
            if is_black_ball(item.template_id) {
                return true;
            }
            if age_ms >= 45_000 && item.item_type != 22 && !matches!(item.template_id.0, 726 | 992)
            {
                item.owner = None;
            }
            let timed_out = (age_ms >= 50_000 && item.item_type != 22) || age_ms >= 180_000;
            if timed_out && map_item_can_expire(key.map_id, item) {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MapItemDisappeared {
                        zone: key,
                        item_id: item.id,
                    },
                });
                return false;
            }
            true
        });
        updates
    }

    pub(crate) fn release_holds_by(&mut self, caster_id: PlayerId) -> Vec<WorldUpdate> {
        let recipients = self.recipients();
        let mut updates = Vec::new();
        let boss_caster_id = i32::try_from(caster_id.0)
            .ok()
            .filter(|id| self.bosses.contains_key(id));
        let boss_was_holding = boss_caster_id
            .and_then(|id| self.bosses.get_mut(&id))
            .and_then(|boss| boss.holding_until_ms.take())
            .is_some();
        let holding = self
            .players
            .get_mut(&caster_id)
            .map(|caster| &mut caster.holding)
            .or_else(|| {
                boss_caster_id
                    .and_then(|id| self.bosses.get_mut(&id))
                    .map(|caster| &mut caster.holding)
            });
        let mut caster_was_holding = boss_was_holding;
        let linked_target = holding.and_then(|holding| {
            caster_was_holding |= holding.active;
            holding.active = false;
            holding.target.take()
        });
        if let Some(target) = linked_target {
            let event = match target {
                WorldSkillTarget::Player(id) => self.players.get_mut(&id).map(|target| {
                    target.held_until_ms = None;
                    target.held_by = None;
                    WorldEvent::EffectRemoved {
                        player_id: target.id,
                        zone: self.key,
                        effect_id: 32,
                    }
                }),
                WorldSkillTarget::Pet(master_id) => self.pets.get_mut(&master_id).map(|target| {
                    target.held_until_ms = None;
                    target.held_by = None;
                    WorldEvent::EffectRemoved {
                        player_id: target.id,
                        zone: self.key,
                        effect_id: 32,
                    }
                }),
                WorldSkillTarget::Boss(id) => self.bosses.get_mut(&id).map(|target| {
                    target.held_until_ms = None;
                    target.held_by = None;
                    WorldEvent::EffectRemoved {
                        player_id: PlayerId(i64::from(target.id)),
                        zone: self.key,
                        effect_id: 32,
                    }
                }),
                WorldSkillTarget::Mob(index) => self.mob_ai.get_mut(&index).map(|target| {
                    target.held_until_ms = None;
                    target.held_by = None;
                    WorldEvent::MobEffectRemoved {
                        mob_index: index,
                        zone: self.key,
                        effect_id: 32,
                    }
                }),
            };
            if let Some(event) = event {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event,
                });
            }
        }
        for player in self.players.values_mut() {
            if player.held_by == Some(caster_id) {
                player.held_until_ms = None;
                player.held_by = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: player.id,
                        zone: self.key,
                        effect_id: 32,
                    },
                });
            }
        }
        for pet in self.pets.values_mut() {
            if pet.held_by == Some(caster_id) {
                pet.held_until_ms = None;
                pet.held_by = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: pet.id,
                        zone: self.key,
                        effect_id: 32,
                    },
                });
            }
        }
        for boss in self.bosses.values_mut() {
            if boss.held_by == Some(caster_id) {
                boss.held_until_ms = None;
                boss.held_by = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: PlayerId(i64::from(boss.id)),
                        zone: self.key,
                        effect_id: 32,
                    },
                });
            }
        }
        for (mob_index, state) in &mut self.mob_ai {
            if state.held_by == Some(caster_id) {
                state.held_until_ms = None;
                state.held_by = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobEffectRemoved {
                        mob_index: *mob_index,
                        zone: self.key,
                        effect_id: 32,
                    },
                });
            }
        }
        if (!updates.is_empty() || caster_was_holding)
            && (self.players.contains_key(&caster_id) || boss_caster_id.is_some())
        {
            updates.push(WorldUpdate {
                recipients,
                event: WorldEvent::EffectRemoved {
                    player_id: caster_id,
                    zone: self.key,
                    effect_id: 32,
                },
            });
        }
        updates
    }

    fn holding_target_dead(&self, target: Option<WorldSkillTarget>) -> bool {
        match target {
            Some(WorldSkillTarget::Player(id)) => self
                .players
                .get(&id)
                .is_none_or(|target| !target.combat.alive()),
            Some(WorldSkillTarget::Pet(id)) => self
                .pets
                .get(&id)
                .is_none_or(|target| !target.combat.alive()),
            Some(WorldSkillTarget::Boss(id)) => {
                self.bosses.get(&id).is_none_or(|target| !target.alive)
            }
            Some(WorldSkillTarget::Mob(_)) | None => false,
        }
    }

    pub(crate) fn update_holding_effects(&mut self, now_ms: u64) -> Vec<WorldUpdate> {
        let holder_available = |caster_id: PlayerId| {
            self.players
                .get(&caster_id)
                .is_some_and(|caster| caster.combat.alive() && !caster.is_blinded(now_ms))
                || i32::try_from(caster_id.0)
                    .ok()
                    .and_then(|id| self.bosses.get(&id))
                    .is_some_and(|caster| {
                        caster.alive
                            && caster.holding_until_ms.is_some_and(|until| now_ms <= until)
                            && caster.blind_until_ms().is_none_or(|until| now_ms > until)
                            && caster.sleep_until_ms.is_none_or(|until| now_ms > until)
                            && caster.held_until_ms.is_none_or(|until| now_ms > until)
                            && caster
                                .mafuba_seal
                                .is_none_or(|seal| now_ms >= seal.until_ms)
                    })
        };
        let expired = |deadline: Option<u64>, caster_id: Option<PlayerId>, alive: bool| {
            caster_id.filter(|&caster_id| {
                !alive
                    || deadline.is_none_or(|until| now_ms > until)
                    || !holder_available(caster_id)
            })
        };
        let mut expired_holders: Vec<_> = self
            .players
            .values()
            .filter_map(|player| {
                expired(player.held_until_ms, player.held_by, player.combat.alive())
            })
            .chain(
                self.pets
                    .values()
                    .filter_map(|pet| expired(pet.held_until_ms, pet.held_by, pet.combat.alive())),
            )
            .chain(
                self.bosses
                    .values()
                    .filter_map(|boss| expired(boss.held_until_ms, boss.held_by, boss.alive)),
            )
            .chain(
                self.players
                    .values()
                    .filter(|caster| {
                        caster.holding.active
                            && (now_ms > caster.holding.deadline_ms()
                                || !holder_available(caster.id)
                                || self.holding_target_dead(caster.holding.target))
                    })
                    .map(|caster| caster.id),
            )
            .chain(
                self.bosses
                    .values()
                    .filter(|caster| {
                        caster.holding_until_ms.is_some()
                            && (!holder_available(PlayerId(i64::from(caster.id)))
                                || self.holding_target_dead(caster.holding.target))
                    })
                    .map(|caster| PlayerId(i64::from(caster.id))),
            )
            .chain(self.mob_ai.values().filter_map(|state| {
                state
                    .held_by
                    .filter(|&caster_id| !holder_available(caster_id))
            }))
            .collect();
        expired_holders.sort_unstable();
        expired_holders.dedup();
        let mut updates = Vec::new();
        for caster_id in expired_holders {
            updates.extend(self.release_holds_by(caster_id));
        }
        updates
    }

    pub(crate) fn update_mob_control_effects(&mut self, now_ms: u64) -> Vec<WorldUpdate> {
        let recipients = self.recipients();
        let mut updates = Vec::new();
        let mut mob_liveness = HashMap::with_capacity(self.mobs.len());
        let mut mob_order = Vec::with_capacity(self.mob_ai.len());
        for mob in &self.mobs {
            if !mob_liveness.contains_key(&mob.index) {
                mob_order.push(mob.index);
            }
            let state = mob_liveness.entry(mob.index).or_insert((false, false));
            state.0 |= mob.alive;
            state.1 |= !mob.alive;
            if !mob.alive {
                self.mob_ai.entry(mob.index).or_default();
            }
        }
        mob_order.extend(
            self.mob_ai
                .keys()
                .filter(|index| !mob_liveness.contains_key(index))
                .copied(),
        );
        for mob_index in mob_order {
            let Some(state) = self.mob_ai.get_mut(&mob_index) else {
                continue;
            };
            let (alive, actual_dead_mob) = mob_liveness
                .get(&mob_index)
                .copied()
                .unwrap_or((false, false));
            for (deadline, caster_id, effect_id, remove_on_death, ends_on_death) in [
                (
                    &mut state.blinded_until_ms,
                    &mut state.blind_caster_id,
                    40,
                    false,
                    !alive,
                ),
                (
                    &mut state.sleep_until_ms,
                    &mut state.sleep_caster_id,
                    41,
                    false,
                    !alive && actual_dead_mob,
                ),
                (
                    &mut state.teleport_blinded_until_ms,
                    &mut state.teleport_blind_caster_id,
                    40,
                    actual_dead_mob,
                    !alive,
                ),
            ] {
                if remove_on_death || deadline.is_some_and(|until| ends_on_death || now_ms > until)
                {
                    *deadline = None;
                    *caster_id = None;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MobEffectRemoved {
                            mob_index,
                            zone: self.key,
                            effect_id,
                        },
                    });
                }
            }
            if actual_dead_mob && state.chocolate_until_ms.take().is_some() {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobBodyChanged {
                        mob_index,
                        zone: self.key,
                        icon_id: None,
                    },
                });
            }
            if state
                .held_until_ms
                .is_some_and(|until| !alive || now_ms > until)
            {
                state.held_until_ms = None;
                state.held_by = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobEffectRemoved {
                        mob_index,
                        zone: self.key,
                        effect_id: 32,
                    },
                });
            }
            if actual_dead_mob && state.mafuba_seal.take().is_some() {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobBodyChanged {
                        mob_index,
                        zone: self.key,
                        icon_id: None,
                    },
                });
            }
        }
        updates
    }

    pub(crate) fn update_skill_effects(&mut self, now_ms: u64) -> Vec<WorldUpdate> {
        let mut updates = Vec::new();
        let recipients = self.recipients();

        for player in self.players.values_mut() {
            if player.whistle_until_ms.is_some_and(|until| now_ms > until) {
                player.whistle_until_ms = None;
                player.whistle_percent = 0;
                if let Some(base) = player.whistle_base_max_hp.take() {
                    player.combat.max_hp = base;
                    player.combat.hp = player.combat.hp.min(base);
                }
                player.combat_version = player.combat_version.wrapping_add(1);
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: player.id,
                        zone: self.key,
                        effect_id: 39,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: vec![player.id],
                    event: WorldEvent::WhistleStatsChanged {
                        player_id: player.id,
                        zone: self.key,
                        percent: 0,
                        duration_ms: 0,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: vec![player.id],
                    event: WorldEvent::PlayerVitalsChanged {
                        player_id: player.id,
                        zone: self.key,
                        hp: Some(player.combat.hp),
                        mp: None,
                        combat_version: player.combat_version,
                        session_id: player.session_id,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients
                        .iter()
                        .copied()
                        .filter(|id| *id != player.id)
                        .collect(),
                    event: WorldEvent::PlayerHpObserved {
                        player_id: player.id,
                        zone: self.key,
                        hp: player.combat.hp,
                        max_hp: player.combat.max_hp,
                    },
                });
            }
        }
        for pet in self.pets.values_mut() {
            if pet.whistle_until_ms.is_some_and(|until| now_ms > until) {
                pet.whistle_until_ms = None;
                pet.whistle_percent = 0;
                if let Some(base) = pet.whistle_base_max_hp.take() {
                    pet.combat.max_hp = base;
                    pet.combat.hp = pet.combat.hp.min(base);
                }
                pet.combat_version = pet.combat_version.wrapping_add(1);
                updates.push(WorldUpdate {
                    recipients: vec![pet.master_id],
                    event: WorldEvent::PetVitalsChanged {
                        master_id: pet.master_id,
                        zone: self.key,
                        hp: pet.combat.hp,
                        combat_version: pet.combat_version,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: pet.id,
                        zone: self.key,
                        effect_id: 39,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PlayerHpObserved {
                        player_id: pet.id,
                        zone: self.key,
                        hp: pet.combat.hp,
                        max_hp: pet.combat.max_hp,
                    },
                });
            }
        }

        for boss in self.bosses.values_mut() {
            if boss
                .monkey_until_ms
                .is_none_or(|until| now_ms <= until && boss.alive)
            {
                continue;
            }
            if let Some(base) = boss.monkey_base_max_hp.take() {
                boss.max_hp = base;
            }
            if let Some(base) = boss.monkey_base_attack.take() {
                boss.attack = base;
            }
            boss.hp = boss.hp.min(boss.max_hp);
            boss.monkey_until_ms = None;
            boss.monkey_level = 0;
            boss.monkey_head = None;
            let [head, body, leg] = boss.transformation_parts(now_ms);
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::MonkeyReverted {
                    player_id: PlayerId(i64::from(boss.id)),
                    zone: self.key,
                    selected_skill_id: boss.selected_skill_id,
                    monkey_skill_id: boss.monkey_skill_id(),
                    head,
                    body,
                    leg,
                },
            });
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: if boss.is_snake_way_cadich() {
                    WorldEvent::BossVitalsRefreshed {
                        boss_id: boss.id,
                        zone: self.key,
                        hp: boss.hp,
                        max_hp: boss.max_hp,
                    }
                } else {
                    WorldEvent::BossVitalsChanged {
                        boss_id: boss.id,
                        zone: self.key,
                        hp: boss.hp,
                        max_hp: boss.max_hp,
                    }
                },
            });
        }

        for player in self.players.values_mut() {
            if player
                .chocolate_until_ms
                .is_some_and(|until| now_ms > until)
            {
                player.chocolate_until_ms = None;
                if player.mafuba_seal.is_some()
                    || player.is_monkey(now_ms)
                    || player
                        .original_head
                        .zip(player.original_body)
                        .zip(player.original_leg)
                        .is_some()
                {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: player.transformation_event(self.key, now_ms),
                    });
                }
            }
        }
        for pet in self.pets.values_mut() {
            if pet.chocolate_until_ms.is_some_and(|until| now_ms > until) {
                pet.chocolate_until_ms = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: pet.transformation_event(self.key, now_ms),
                });
            }
        }
        for boss in self.bosses.values_mut() {
            if boss.chocolate_until_ms.is_some_and(|until| now_ms > until) {
                boss.chocolate_until_ms = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: boss.transformation_event(self.key, now_ms),
                });
            }
        }
        let dead_mob_indices = self
            .mobs
            .iter()
            .filter(|mob| !mob.alive)
            .map(|mob| mob.index)
            .collect::<HashSet<_>>();
        for (mob_index, state) in &mut self.mob_ai {
            if !dead_mob_indices.contains(mob_index)
                && state.chocolate_until_ms.is_some_and(|until| now_ms > until)
            {
                state.chocolate_until_ms = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobBodyChanged {
                        mob_index: *mob_index,
                        zone: self.key,
                        icon_id: None,
                    },
                });
            }
        }

        updates.extend(self.update_holding_effects(now_ms));

        let expired_shield: Vec<_> = self
            .players
            .values()
            .filter(|player| {
                player.shield_visual_active
                    && (!player.combat.alive() || !player.shield_active(now_ms))
            })
            .map(|player| player.id)
            .collect();

        for player_id in expired_shield {
            if let Some(player) = self.players.get_mut(&player_id) {
                let clear_timer = !player.combat.alive() || player.shield_until_ms.is_none();
                player.shield_until_ms = None;
                player.shield_visual_active = false;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id,
                        zone: self.key,
                        effect_id: 33,
                    },
                });
                if clear_timer {
                    updates.push(WorldUpdate {
                        recipients: vec![player_id],
                        event: WorldEvent::PlayerItemTimerChanged {
                            player_id,
                            zone: self.key,
                            icon_id: 3784,
                            duration_ms: 0,
                        },
                    });
                }
            }
        }

        for pet in self.pets.values_mut() {
            if pet
                .shield_until_ms
                .is_some_and(|until| now_ms > until || !pet.combat.alive())
            {
                pet.shield_until_ms = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: pet.id,
                        zone: self.key,
                        effect_id: 33,
                    },
                });
            }
        }

        let expired_sleep: Vec<_> = self
            .players
            .values()
            .filter(|player| {
                player
                    .sleep_until_ms
                    .is_some_and(|until| !player.combat.alive() || now_ms > until)
            })
            .map(|player| player.id)
            .collect();
        for player_id in expired_sleep {
            if let Some(player) = self.players.get_mut(&player_id) {
                player.sleep_until_ms = None;
                player.sleep_caster_id = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id,
                        zone: self.key,
                        effect_id: 41,
                    },
                });
            }
        }

        for pet in self.pets.values_mut() {
            if pet
                .sleep_until_ms
                .is_some_and(|until| !pet.combat.alive() || now_ms > until)
            {
                pet.sleep_until_ms = None;
                pet.sleep_caster_id = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: pet.id,
                        zone: self.key,
                        effect_id: 41,
                    },
                });
            }
        }
        for boss in self.bosses.values_mut() {
            if boss
                .sleep_until_ms
                .is_some_and(|until| !boss.alive || now_ms > until)
            {
                boss.sleep_until_ms = None;
                boss.sleep_caster_id = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EffectRemoved {
                        player_id: PlayerId(i64::from(boss.id)),
                        zone: self.key,
                        effect_id: 41,
                    },
                });
            }
        }

        for player in self.players.values_mut() {
            let alive = player.combat.alive();
            for deadline in [
                &mut player.blinded_until_ms,
                &mut player.teleport_blinded_until_ms,
            ] {
                if deadline.is_some_and(|until| !alive || now_ms > until) {
                    *deadline = None;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectRemoved {
                            player_id: player.id,
                            zone: self.key,
                            effect_id: 40,
                        },
                    });
                }
            }
        }
        for pet in self.pets.values_mut() {
            let alive = pet.combat.alive();
            for deadline in [
                &mut pet.blinded_until_ms,
                &mut pet.teleport_blinded_until_ms,
            ] {
                if deadline.is_some_and(|until| !alive || now_ms > until) {
                    *deadline = None;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectRemoved {
                            player_id: pet.id,
                            zone: self.key,
                            effect_id: 40,
                        },
                    });
                }
            }
        }
        for boss in self.bosses.values_mut() {
            for deadline in [
                &mut boss.blinded_until_ms,
                &mut boss.teleport_blinded_until_ms,
            ] {
                if deadline.is_some_and(|until| !boss.alive || now_ms > until) {
                    *deadline = None;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::EffectRemoved {
                            player_id: PlayerId(i64::from(boss.id)),
                            zone: self.key,
                            effect_id: 40,
                        },
                    });
                }
            }
        }
        updates.extend(self.update_mob_control_effects(now_ms));

        for player in self.players.values_mut() {
            let Some(ready_at_ms) = player.monkey_prepare_until_ms else {
                continue;
            };
            if now_ms <= ready_at_ms && player.combat.alive() {
                continue;
            }
            player.monkey_prepare_until_ms = None;
            updates.push(WorldUpdate {
                recipients: vec![player.id],
                event: WorldEvent::MonkeyPreparationFinished {
                    player_id: player.id,
                    zone: self.key,
                },
            });
            if !player.combat.alive() {
                continue;
            }
            let Ok(selected) = player.selected_active_skill() else {
                continue;
            };
            let point = selected.spec.point;
            let Some(monkey_skill) = player.skills.get(&SkillTemplateId(13)) else {
                continue;
            };
            let skill_id = monkey_skill.spec.skill_id;
            let mut duration_ms = (u64::from(point) + 5) * 10_000;
            if player.activation_sets.monkey_duration_percent > 0 {
                duration_ms = duration_ms.saturating_mul(5);
            }
            const MONKEY_HEADS: [i16; 7] = [192, 195, 196, 199, 197, 200, 198];
            let head = MONKEY_HEADS[(point.saturating_sub(1) as usize).min(6)];
            let base_hp = player
                .monkey_base_max_hp
                .unwrap_or_else(|| player.whistle_base_max_hp.unwrap_or(player.combat.max_hp));
            let base_attack = player.monkey_base_attack.unwrap_or(player.combat.attack);
            player.monkey_base_max_hp = Some(base_hp);
            player.monkey_base_attack = Some(base_attack);
            let monkey_max_hp = add_combat_percent(base_hp, i64::from(point + 3) * 10);
            player.combat.max_hp = if player.whistle_until_ms.is_some_and(|until| now_ms <= until) {
                player.whistle_base_max_hp = Some(monkey_max_hp);
                add_combat_percent(monkey_max_hp, i64::from(player.whistle_percent))
            } else {
                monkey_max_hp
            };
            player.combat.hp = player.combat.hp.saturating_mul(2).min(player.combat.max_hp);
            player.combat.attack = add_combat_percent(base_attack, i64::from(point + 3));
            player.monkey_until_ms = Some(now_ms.saturating_add(duration_ms));
            player.monkey_level = point;
            player.monkey_head = Some(head);
            player.combat_version = player.combat_version.wrapping_add(1);
            let monkey_head = head;
            let [head, body, leg] = player.transformation_parts(now_ms);
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::MonkeyTransformed {
                    player_id: player.id,
                    skill_id,
                    zone: self.key,
                    level: point,
                    duration_ms,
                    monkey_head,
                    head,
                    body,
                    leg,
                },
            });
            updates.push(WorldUpdate {
                recipients: vec![player.id],
                event: WorldEvent::PlayerVitalsChanged {
                    player_id: player.id,
                    zone: self.key,
                    hp: Some(player.combat.hp),
                    mp: None,
                    combat_version: player.combat_version,
                    session_id: player.session_id,
                },
            });
            updates.push(WorldUpdate {
                recipients: recipients
                    .iter()
                    .copied()
                    .filter(|id| *id != player.id)
                    .collect(),
                event: WorldEvent::PlayerHpObserved {
                    player_id: player.id,
                    zone: self.key,
                    hp: player.combat.hp,
                    max_hp: player.combat.max_hp,
                },
            });
        }

        for pet in self.pets.values_mut() {
            let Some(ready_at_ms) = pet.monkey_prepare_until_ms else {
                continue;
            };
            if now_ms <= ready_at_ms && pet.combat.alive() {
                continue;
            }
            pet.monkey_prepare_until_ms = None;
            if !pet.combat.alive()
                || pet
                    .skill_at(3)
                    .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(13))
            {
                continue;
            }
            let Some(skill) = pet.skill_at(3) else {
                continue;
            };
            let point = skill.spec.point;
            let skill_id = skill.spec.skill_id;
            let mut duration_ms = (u64::from(point) + 5) * 10_000;
            if pet.activation_sets.monkey_duration_percent > 0 {
                duration_ms = duration_ms.saturating_mul(5);
            }
            const MONKEY_HEADS: [i16; 7] = [192, 195, 196, 199, 197, 200, 198];
            let head = MONKEY_HEADS[(point.saturating_sub(1) as usize).min(6)];
            let base_hp = pet.whistle_base_max_hp.unwrap_or(pet.combat.max_hp);
            let base_attack = pet.combat.attack;
            pet.monkey_base_max_hp = Some(base_hp);
            pet.monkey_base_attack = Some(base_attack);
            let monkey_max_hp = add_combat_percent(base_hp, i64::from(point + 3) * 10);
            pet.combat.max_hp = if pet.whistle_until_ms.is_some_and(|until| now_ms <= until) {
                pet.whistle_base_max_hp = Some(monkey_max_hp);
                add_combat_percent(monkey_max_hp, i64::from(pet.whistle_percent))
            } else {
                monkey_max_hp
            };
            pet.combat.hp = pet.combat.hp.saturating_mul(2).min(pet.combat.max_hp);
            pet.combat.attack = add_combat_percent(base_attack, i64::from(point + 3));
            pet.monkey_until_ms = Some(now_ms.saturating_add(duration_ms));
            pet.monkey_level = point;
            pet.monkey_head = Some(head);
            pet.combat_version = pet.combat_version.wrapping_add(1);
            let monkey_head = head;
            let [head, body, leg] = pet.transformation_parts(now_ms);
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::MonkeyTransformed {
                    player_id: pet.id,
                    skill_id,
                    zone: self.key,
                    level: point,
                    duration_ms,
                    monkey_head,
                    head,
                    body,
                    leg,
                },
            });
            updates.push(WorldUpdate {
                recipients: vec![pet.master_id],
                event: WorldEvent::PetVitalsChanged {
                    master_id: pet.master_id,
                    zone: self.key,
                    hp: pet.combat.hp,
                    combat_version: pet.combat_version,
                },
            });
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PlayerHpObserved {
                    player_id: pet.id,
                    zone: self.key,
                    hp: pet.combat.hp,
                    max_hp: pet.combat.max_hp,
                },
            });
        }

        let expired_monkey: Vec<_> = self
            .players
            .values()
            .filter(|player| {
                player.monkey_until_ms.is_some()
                    && (!player.combat.alive() || !player.is_monkey(now_ms))
            })
            .map(|player| player.id)
            .collect();

        for player_id in expired_monkey {
            if let Some(player) = self.players.get_mut(&player_id) {
                if let Some(base) = player.monkey_base_max_hp.take() {
                    player.combat.max_hp =
                        if player.whistle_until_ms.is_some_and(|until| now_ms <= until) {
                            player.whistle_base_max_hp = Some(base);
                            add_combat_percent(base, i64::from(player.whistle_percent))
                        } else {
                            base
                        };
                }
                player.combat.hp = player.combat.hp.min(player.combat.max_hp);
                if let Some(base) = player.monkey_base_attack.take() {
                    player.combat.attack = base;
                }
                player.monkey_until_ms = None;
                player.monkey_head = None;
                player.monkey_level = 0;
                player.combat_version = player.combat_version.wrapping_add(1);

                let [head, body, leg] = player
                    .mafuba_seal
                    .filter(|seal| now_ms < seal.until_ms)
                    .map(|seal| mafuba_outfit(seal.type_item))
                    .or_else(|| {
                        player
                            .chocolate_until_ms
                            .filter(|until| now_ms <= *until)
                            .map(|_| [412, 413, 414])
                    })
                    .unwrap_or([
                        player.original_head.unwrap_or(0),
                        player.original_body.unwrap_or(0),
                        player.original_leg.unwrap_or(0),
                    ]);
                let hp = player.combat.hp;
                let combat_version = player.combat_version;
                let session_id = player.session_id;

                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MonkeyReverted {
                        player_id,
                        zone: self.key,
                        selected_skill_id: player
                            .selected_active_skill()
                            .ok()
                            .map(|skill| skill.spec.skill_id),
                        monkey_skill_id: player
                            .skills
                            .get(&SkillTemplateId(13))
                            .map(|skill| skill.spec.skill_id),
                        head,
                        body,
                        leg,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: vec![player_id],
                    event: WorldEvent::PlayerVitalsChanged {
                        player_id,
                        zone: self.key,
                        hp: Some(hp),
                        mp: None,
                        combat_version,
                        session_id,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients
                        .iter()
                        .copied()
                        .filter(|id| *id != player_id)
                        .collect(),
                    event: WorldEvent::PlayerHpObserved {
                        player_id,
                        zone: self.key,
                        hp,
                        max_hp: player.combat.max_hp,
                    },
                });
            }
        }

        for pet in self.pets.values_mut() {
            if pet.monkey_until_ms.is_none_or(|until| {
                pet.monkey_level == 0 || (now_ms <= until && pet.combat.alive())
            }) {
                continue;
            }
            if let Some(base) = pet.monkey_base_max_hp.take() {
                pet.combat.max_hp = if pet.whistle_until_ms.is_some_and(|until| now_ms <= until) {
                    pet.whistle_base_max_hp = Some(base);
                    add_combat_percent(base, i64::from(pet.whistle_percent))
                } else {
                    base
                };
            }
            pet.combat.hp = pet.combat.hp.min(pet.combat.max_hp);
            if let Some(base) = pet.monkey_base_attack.take() {
                pet.combat.attack = base;
            }
            pet.monkey_until_ms = None;
            pet.monkey_head = None;
            pet.monkey_level = 0;
            pet.combat_version = pet.combat_version.wrapping_add(1);
            let [head, body, leg] = pet
                .mafuba_seal
                .filter(|seal| now_ms < seal.until_ms)
                .map(|seal| mafuba_outfit(seal.type_item))
                .or_else(|| {
                    pet.chocolate_until_ms
                        .filter(|until| now_ms <= *until)
                        .map(|_| [412, 413, 414])
                })
                .unwrap_or([pet.head, pet.body, pet.leg]);
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::MonkeyReverted {
                    player_id: pet.id,
                    zone: self.key,
                    head,
                    body,
                    leg,
                    selected_skill_id: pet.selected_skill_id(),
                    monkey_skill_id: pet.skill_at(3).map(|skill| skill.spec.skill_id),
                },
            });
            updates.push(WorldUpdate {
                recipients: vec![pet.master_id],
                event: WorldEvent::PetVitalsChanged {
                    master_id: pet.master_id,
                    zone: self.key,
                    hp: pet.combat.hp,
                    combat_version: pet.combat_version,
                },
            });
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PlayerHpObserved {
                    player_id: pet.id,
                    zone: self.key,
                    hp: pet.combat.hp,
                    max_hp: pet.combat.max_hp,
                },
            });
        }

        let expired_minion: Vec<_> = self
            .players
            .values()
            .filter(|player| {
                player.egg_minion.as_ref().is_some_and(|m| {
                    !player.combat.alive() || m.expires_at_ms.is_some_and(|exp| now_ms >= exp)
                })
            })
            .map(|player| player.id)
            .collect();

        for player_id in expired_minion {
            if let Some(player) = self.players.get_mut(&player_id) {
                player.egg_minion = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EggMinionDied {
                        owner_id: player_id,
                        zone: self.key,
                    },
                });
            }
        }
        for pet in self.pets.values_mut() {
            if pet.egg_minion.as_ref().is_some_and(|minion| {
                !pet.combat.alive() || minion.expires_at_ms.is_some_and(|until| now_ms >= until)
            }) {
                pet.egg_minion = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::EggMinionDied {
                        owner_id: pet.id,
                        zone: self.key,
                    },
                });
            }
        }

        for player in self.players.values_mut() {
            if !player.combat.alive() {
                player.prepare_laser_at_ms = None;
                player.prepare_qckk_at_ms = None;
                player.prepare_bomb_at_ms = None;
                player.prepare_special_skill_at_ms = None;
                player.special_skill_template_id = None;
                player.special_skill_dir = None;
            } else if player
                .prepare_special_skill_at_ms
                .is_some_and(|started_at_ms| now_ms.saturating_sub(started_at_ms) > 10_000)
            {
                player.prepare_special_skill_at_ms = None;
                player.special_skill_template_id = None;
                player.special_skill_dir = None;
            }
        }

        updates
    }

    #[cfg(test)]
    pub(crate) fn update_mafuba(&mut self, now_ms: u64) -> Vec<WorldUpdate> {
        let caster_stats: HashMap<_, _> = self
            .players
            .iter()
            .filter_map(|(&player_id, player)| {
                let skill = player.skills.get(&SkillTemplateId(26))?;
                Some((
                    player_id,
                    MafubaCasterStats {
                        max_hp: player.combat.max_hp,
                        point: skill.spec.point,
                        type_item: player.mafuba_type_item,
                        revive_protection_until_ms: player.revive_protection_until_ms(),
                    },
                ))
            })
            .collect();
        self.update_mafuba_with_casters(now_ms, &caster_stats)
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn update_mafuba_with_casters(
        &mut self,
        now_ms: u64,
        caster_stats: &HashMap<PlayerId, MafubaCasterStats>,
    ) -> Vec<WorldUpdate> {
        let recipients = self.recipients();
        let mut updates = Vec::new();
        let ready: Vec<_> = self
            .players
            .iter_mut()
            .filter_map(|(&caster_id, caster)| {
                if !caster.combat.alive() {
                    caster.pending_mafuba = None;
                    return None;
                }
                caster
                    .pending_mafuba
                    .as_ref()
                    .is_some_and(|pending| now_ms >= pending.finish_at_ms)
                    .then(|| {
                        (
                            caster_id,
                            caster.position,
                            caster.pending_mafuba.take().unwrap(),
                        )
                    })
            })
            .collect();
        for (caster_id, position, pending) in ready {
            let caster_revive_protected = self
                .players
                .get(&caster_id)
                .is_some_and(|caster| caster.revive_protected_at(now_ms));
            let duration_ms = if pending.type_item == 0 {
                11_000
            } else {
                22_000
            };
            let until_ms = now_ms.saturating_add(duration_ms);
            let seal = MafubaSeal {
                until_ms,
                next_tick_ms: now_ms.saturating_add(500),
                damage: pending.damage,
                caster_id,
                skill_id: pending.skill_id,
                type_item: pending.type_item,
            };
            let outfit = if pending.type_item == 0 {
                [1221, 1222, 1223]
            } else {
                [1218, 1219, 1220]
            };
            let icon_id = if pending.type_item == 0 { 11175 } else { 11166 };
            let landing = Position {
                x: position
                    .x
                    .saturating_add(if pending.direction < 0 { -50 } else { 50 }),
                y: position.y,
            };
            for target in pending.targets {
                match target {
                    WorldSkillTarget::Player(target_id) => {
                        let Some(target) = self.players.get_mut(&target_id).filter(|target| {
                            target.combat.alive()
                                && !caster_revive_protected
                                && !target.revive_protected_at(now_ms)
                        }) else {
                            continue;
                        };
                        target.mafuba_seal = Some(seal);
                        target.mafuba_type_item = seal.type_item;
                        if !matches!(self.key.map_id.0, 85..=91) {
                            target.position = landing;
                            updates.push(WorldUpdate {
                                recipients: recipients.clone(),
                                event: WorldEvent::PlayerTeleported {
                                    player_id: target_id,
                                    zone: self.key,
                                    position: landing,
                                },
                            });
                        }
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: target.transformation_event(self.key, now_ms),
                        });
                        updates.push(WorldUpdate {
                            recipients: vec![target_id],
                            event: WorldEvent::PlayerItemTimerChanged {
                                player_id: target_id,
                                zone: self.key,
                                icon_id,
                                duration_ms,
                            },
                        });
                    }
                    WorldSkillTarget::Pet(master_id) => {
                        let Some(pet) = self.pets.get_mut(&master_id).filter(|pet| {
                            pet.combat.alive()
                                && !caster_revive_protected
                                && !pet.revive_protected_at(now_ms)
                        }) else {
                            continue;
                        };
                        pet.mafuba_seal = Some(seal);
                        if !matches!(self.key.map_id.0, 85..=91) {
                            pet.position = landing;
                            updates.push(WorldUpdate {
                                recipients: if self.map_type == 1 {
                                    Vec::new()
                                } else {
                                    recipients.clone()
                                },
                                event: WorldEvent::PetMoved {
                                    pet_id: pet.id,
                                    master_id,
                                    zone: self.key,
                                    position: landing,
                                },
                            });
                        }
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: pet.transformation_event(self.key, now_ms),
                        });
                    }
                    WorldSkillTarget::Boss(boss_id) => {
                        let Some(boss) = self.bosses.get_mut(&boss_id).filter(|boss| boss.alive)
                        else {
                            continue;
                        };
                        boss.mafuba_seal = Some(seal);
                        if !matches!(self.key.map_id.0, 85..=91) {
                            boss.position = landing;
                            updates.push(WorldUpdate {
                                recipients: recipients.clone(),
                                event: WorldEvent::BossMoved {
                                    boss_id,
                                    zone: self.key,
                                    position: landing,
                                },
                            });
                        }
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::CharacterAppearanceChanged {
                                player_id: PlayerId(i64::from(boss_id)),
                                zone: self.key,
                                head: outfit[0],
                                body: outfit[1],
                                leg: outfit[2],
                            },
                        });
                    }
                    WorldSkillTarget::Mob(mob_index) => {
                        if !self
                            .mobs
                            .iter()
                            .any(|mob| mob.index == mob_index && mob.alive)
                        {
                            continue;
                        }
                        let mob_duration_ms = if self.players[&caster_id].mafuba_type_item == 0 {
                            11_000
                        } else {
                            22_000
                        };
                        let state = self.mob_ai.entry(mob_index).or_default();
                        state.mafuba_seal = Some(MafubaSeal {
                            until_ms: now_ms.saturating_add(mob_duration_ms),
                            next_tick_ms: state.mafuba_last_tick_ms.saturating_add(500),
                            ..seal
                        });
                        updates.push(WorldUpdate {
                            recipients: recipients.clone(),
                            event: WorldEvent::MobBodyChanged {
                                mob_index,
                                zone: self.key,
                                icon_id: Some(icon_id),
                            },
                        });
                    }
                }
            }
        }

        for player in self.players.values_mut() {
            let Some(mut seal) = player.mafuba_seal else {
                continue;
            };
            if now_ms >= seal.until_ms || !player.combat.alive() {
                player.mafuba_seal = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: player.transformation_event(self.key, now_ms),
                });
                continue;
            }
            refresh_mafuba_damage(&mut seal, caster_stats);
            let damage_blocked_until_ms = player.revive_protection_until_ms().max(
                caster_stats
                    .get(&seal.caster_id)
                    .map_or(0, |caster| caster.revive_protection_until_ms),
            );
            let damage = mafuba_tick_damage(
                &mut seal,
                player.combat.hp,
                100,
                now_ms,
                damage_blocked_until_ms,
            );
            player.mafuba_seal = Some(seal);
            if damage > 0 && !player.revive_protected_at(now_ms) {
                player.combat.hp -= damage;
                player.combat_version = player.combat_version.wrapping_add(1);
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PlayerDamaged {
                        attacker_id: Some(seal.caster_id),
                        skill_id: Some(seal.skill_id),
                        source_mob_index: None,
                        target_id: player.id,
                        zone: self.key,
                        damage,
                        hp_remaining: player.combat.hp,
                        attacker_mp: None,
                        critical: false,
                        died: false,
                        combat_version: player.combat_version,
                        session_id: player.session_id,
                    },
                });
            }
        }
        for pet in self.pets.values_mut() {
            let Some(mut seal) = pet.mafuba_seal else {
                continue;
            };
            if now_ms >= seal.until_ms || !pet.combat.alive() {
                pet.mafuba_seal = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: pet.transformation_event(self.key, now_ms),
                });
                continue;
            }
            refresh_mafuba_damage(&mut seal, caster_stats);
            let damage_blocked_until_ms = pet.revive_protection_until_ms().max(
                caster_stats
                    .get(&seal.caster_id)
                    .map_or(0, |caster| caster.revive_protection_until_ms),
            );
            let damage = mafuba_tick_damage(
                &mut seal,
                pet.combat.hp,
                100,
                now_ms,
                damage_blocked_until_ms,
            );
            pet.mafuba_seal = Some(seal);
            if damage > 0 && !pet.revive_protected_at(now_ms) {
                pet.combat.hp -= damage;
                pet.combat_version = pet.combat_version.wrapping_add(1);
                updates.push(WorldUpdate {
                    recipients: vec![pet.master_id],
                    event: WorldEvent::PetVitalsChanged {
                        master_id: pet.master_id,
                        zone: self.key,
                        hp: pet.combat.hp,
                        combat_version: pet.combat_version,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PlayerHpObserved {
                        player_id: pet.id,
                        zone: self.key,
                        hp: pet.combat.hp,
                        max_hp: pet.combat.max_hp,
                    },
                });
            }
        }
        for boss in self.bosses.values_mut() {
            let Some(mut seal) = boss.mafuba_seal else {
                continue;
            };
            if now_ms >= seal.until_ms || !boss.alive {
                boss.mafuba_seal = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: boss.transformation_event(self.key, now_ms),
                });
                continue;
            }
            refresh_mafuba_damage(&mut seal, caster_stats);
            let damage =
                boss.damage_after_immunity(mafuba_tick_damage(&mut seal, boss.hp, 100, now_ms, 0));
            boss.mafuba_seal = Some(seal);
            if damage > 0 {
                boss.hp -= damage;
                let recovered = boss.recover_broly_after_damage(damage, now_ms);
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossDamaged {
                        player_id: seal.caster_id,
                        boss_id: boss.id,
                        boss_name: boss.name.clone(),
                        skill_id: seal.skill_id,
                        zone: self.key,
                        boss_position: boss.position,
                        phase_index: boss.phase_index,
                        boss_max_hp: boss.max_hp,
                        damage,
                        hp_remaining: boss.hp,
                        attacker_mp: 0,
                        critical: false,
                        died: false,
                    },
                });
                if recovered {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::BossVitalsChanged {
                            boss_id: boss.id,
                            zone: self.key,
                            hp: boss.hp,
                            max_hp: boss.max_hp,
                        },
                    });
                }
            }
        }
        updates.extend(self.update_alive_mob_effects(now_ms, caster_stats));
        updates
    }

    fn update_alive_mob_effects(
        &mut self,
        now_ms: u64,
        caster_stats: &HashMap<PlayerId, MafubaCasterStats>,
    ) -> Vec<WorldUpdate> {
        let recipients = self.recipients();
        let mut updates = Vec::new();
        for mob in &mut self.mobs {
            if !mob.alive {
                continue;
            }
            let Some(state) = self.mob_ai.get_mut(&mob.index) else {
                continue;
            };
            let Some(mut seal) = state.mafuba_seal else {
                continue;
            };
            for (deadline, caster_id, effect_id) in [
                (&mut state.blinded_until_ms, &mut state.blind_caster_id, 40),
                (&mut state.sleep_until_ms, &mut state.sleep_caster_id, 41),
                (
                    &mut state.teleport_blinded_until_ms,
                    &mut state.teleport_blind_caster_id,
                    40,
                ),
            ] {
                if deadline.is_some_and(|until| now_ms > until) {
                    *deadline = None;
                    *caster_id = None;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MobEffectRemoved {
                            mob_index: mob.index,
                            zone: self.key,
                            effect_id,
                        },
                    });
                }
            }
            if state.chocolate_until_ms.is_some_and(|until| now_ms > until) {
                state.chocolate_until_ms = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobBodyChanged {
                        mob_index: mob.index,
                        zone: self.key,
                        icon_id: None,
                    },
                });
            }
            if state.held_until_ms.is_some_and(|until| now_ms > until) {
                state.held_until_ms = None;
                state.held_by = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobEffectRemoved {
                        mob_index: mob.index,
                        zone: self.key,
                        effect_id: 32,
                    },
                });
            }
            if now_ms > seal.until_ms {
                state.mafuba_seal = None;
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::MobBodyChanged {
                        mob_index: mob.index,
                        zone: self.key,
                        icon_id: None,
                    },
                });
            }
            if now_ms.saturating_sub(state.mafuba_last_tick_ms) > 500 {
                if let Some(caster) = caster_stats.get(&seal.caster_id) {
                    let damage = ((i128::from(caster.max_hp)
                        * i128::from(caster.point)
                        * if caster.type_item == 0 { 1 } else { 2 }
                        / 100)
                        .clamp(0, i128::from(i64::MAX)) as i64)
                        .min(mob.hp.saturating_sub(1));
                    let applied = mob_injury_damage(mob, damage, false, false);
                    mob.hp -= applied;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::MobInjured {
                            zone: self.key,
                            mob_index: mob.index,
                            damage: applied,
                            hp_remaining: mob.hp,
                        },
                    });
                }
                state.mafuba_last_tick_ms = now_ms;
                if state.mafuba_seal.is_some() {
                    seal.next_tick_ms = now_ms.saturating_add(500);
                    state.mafuba_seal = Some(seal);
                }
            }
        }
        updates
    }

    pub(crate) fn update(
        &mut self,
        now_ms: u64,
        combat_enabled: bool,
        mafuba_casters: &HashMap<PlayerId, MafubaCasterStats>,
        random: &mut JavaRandom,
    ) -> Vec<WorldUpdate> {
        self.tick = self.tick.wrapping_add(1);
        if !(21..=23).contains(&self.key.map_id.0) {
            for player in self.players.values_mut() {
                player
                    .invisibility
                    .update(player.effects.wearing_invisibility(), now_ms);
            }
            for pet in self.pets.values_mut() {
                pet.invisibility.update(pet.wearing_invisibility, now_ms);
            }
        }
        let mut updates = self.update_mafuba_with_casters(now_ms, mafuba_casters);
        updates.extend(self.update_satellites(now_ms));
        updates.extend(self.update_mob_respawns(now_ms, random));
        if combat_enabled {
            updates.extend(self.update_mob_attacks_with_random(now_ms, random));
        }
        updates.extend(self.update_map_items(now_ms));
        updates.extend(self.update_skill_effects(now_ms));
        updates
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn update_pets(
        &mut self,
        now_ms: u64,
        killed_bosses: &mut Vec<(i32, Vec<i32>)>,
        combat_enabled: bool,
    ) -> Vec<WorldUpdate> {
        let managed = self
            .players
            .values()
            .filter(|master| master.owner_pet_updates_active)
            .map(|master| master.id)
            .collect();
        self.update_unowned_pets(now_ms, killed_bosses, combat_enabled, &managed)
    }

    pub(crate) fn update_unowned_pets(
        &mut self,
        now_ms: u64,
        killed_bosses: &mut Vec<(i32, Vec<i32>)>,
        combat_enabled: bool,
        managed: &HashSet<PlayerId>,
    ) -> Vec<WorldUpdate> {
        self.update_pets_in_scope(
            now_ms,
            killed_bosses,
            combat_enabled,
            PetUpdateMode::World(managed),
            &mut JavaRandom::new(0),
        )
    }

    pub(crate) fn update_pet_for_owner(
        &mut self,
        master: &WorldPlayer,
        now_ms: u64,
        killed_bosses: &mut Vec<(i32, Vec<i32>)>,
        combat_enabled: bool,
        random: &mut JavaRandom,
    ) -> Vec<WorldUpdate> {
        self.update_pets_in_scope(
            now_ms,
            killed_bosses,
            combat_enabled,
            PetUpdateMode::Owner(master),
            random,
        )
    }

    fn update_pets_in_scope(
        &mut self,
        now_ms: u64,
        killed_bosses: &mut Vec<(i32, Vec<i32>)>,
        combat_enabled: bool,
        mode: PetUpdateMode<'_>,
        random: &mut JavaRandom,
    ) -> Vec<WorldUpdate> {
        if self.pets.is_empty() {
            return Vec::new();
        }
        let recipients = self.recipients();
        let movement_recipients = if self.map_type == 1 {
            Vec::new()
        } else {
            recipients.clone()
        };
        let mut updates = Vec::new();
        let key = self.key;
        let players = &self.players;
        let mobs = &self.mobs;
        let bosses = &self.bosses;
        let mut returning_pets = HashSet::new();
        self.pets.retain(|master_id, pet| {
            let master_id = *master_id;
            if !mode.includes(master_id) {
                return true;
            }
            if matches!(mode, PetUpdateMode::World(_)) && players.contains_key(&master_id) {
                updates.extend(pet.revive_if_due(now_ms, key, recipients.clone()));
                updates.extend(pet.take_revival_chat(key));
            }
            if let PetUpdateMode::Owner(master) = mode
                && (!master.combat.alive()
                    || !pet.combat.alive()
                    || pet.blind_until_ms().is_some_and(|until| now_ms <= until)
                    || pet.sleep_until_ms.is_some_and(|until| now_ms <= until)
                    || pet.held_until_ms.is_some_and(|until| now_ms <= until)
                    || pet.monkey_prepare_until_ms.is_some()
                    || pet.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms))
            {
                return true;
            }
            let home_move = (pet.home_patrol_due(now_ms) && pet.move_at_home(key.map_id, now_ms))
                .then_some((pet.id, pet.position));
            if let Some((pet_id, position)) = home_move {
                updates.push(WorldUpdate {
                    recipients: movement_recipients.clone(),
                    event: WorldEvent::PetMoved {
                        master_id,
                        pet_id,
                        zone: key,
                        position,
                    },
                });
                updates.push(WorldUpdate {
                    recipients: vec![master_id],
                    event: WorldEvent::PetHomePatrolChat {
                        master_id,
                        pet_id,
                        zone: key,
                    },
                });
                return true;
            }
            if pet.status == PetStatus::GoHome {
                return true;
            }
            let Some(master) = (match mode {
                PetUpdateMode::Owner(master) => Some(master),
                PetUpdateMode::World(_) => players.get(&master_id),
            }) else {
                return false;
            };
            if !master.combat.alive()
                || !pet.combat.alive()
                || pet.blind_until_ms().is_some_and(|until| now_ms <= until)
                || pet.sleep_until_ms.is_some_and(|until| now_ms <= until)
                || pet.held_until_ms.is_some_and(|until| now_ms <= until)
                || pet.monkey_prepare_until_ms.is_some()
                || pet.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms)
            {
                return true;
            }
            pet.targeting.pk_type = master.targeting.pk_type;
            pet.targeting.flag = master.targeting.flag;
            pet.targeting.kill_target = master.targeting.kill_target;
            pet.targeting
                .pvp_opponents
                .clone_from(&master.targeting.pvp_opponents);
            let guarding_target = pet.status == PetStatus::Protect
                && (nearest_living_mob(mobs, pet.position, 300).is_some()
                    || nearest_pet_player(players, pet, master_id, now_ms).is_some()
                    || nearest_pet_boss(bosses, players, pet, master_id).is_some());
            let follow_distance = if guarding_target {
                crate::PET_PROTECT_DISTANCE
            } else {
                crate::PET_FOLLOW_DISTANCE
            };
            let should_return = matches!(pet.status, PetStatus::Follow | PetStatus::Protect)
                && distance_squared(pet.position, master.position)
                    >= i64::from(follow_distance).pow(2);
            let moved = if should_return {
                pet.idle = false;
                returning_pets.insert(master_id);
                pet.move_near_master(master.position)
            } else if matches!(mode, PetUpdateMode::Owner(_)) {
                pet.move_idle_for_owner(master.position, now_ms, random)
            } else {
                false
            };
            if moved {
                if pet.recharge.take().is_some() {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::PetRechargeStopped {
                            pet_id: pet.id,
                            zone: key,
                        },
                    });
                }
                updates.push(WorldUpdate {
                    recipients: movement_recipients.clone(),
                    event: WorldEvent::PetMoved {
                        pet_id: pet.id,
                        master_id,
                        zone: key,
                        position: pet.position,
                    },
                });
            }
            true
        });
        updates.extend(self.tick_pet_recharges(now_ms, mode));
        // Combat is intentionally run after movement so a pet uses its new
        // position and never borrows the player map while mutating mobs.
        if combat_enabled {
            let pet_masters: Vec<_> = self.pets.keys().copied().collect();
            for master_id in pet_masters {
                if !mode.includes(master_id) || returning_pets.contains(&master_id) {
                    continue;
                }
                let can_act = self.pets.get(&master_id).is_some_and(|pet| {
                    matches!(
                        pet.status,
                        PetStatus::Follow | PetStatus::Protect | PetStatus::Attack
                    ) && (match mode {
                        PetUpdateMode::Owner(master) => Some(master),
                        PetUpdateMode::World(_) => self.players.get(&master_id),
                    })
                    .is_some_and(|master| master.combat.alive())
                        && pet.combat.alive()
                        && pet.blind_until_ms().is_none_or(|until| now_ms > until)
                        && pet.sleep_until_ms.is_none_or(|until| now_ms > until)
                        && pet.held_until_ms.is_none_or(|until| now_ms > until)
                        && pet.mafuba_seal.is_none_or(|seal| now_ms >= seal.until_ms)
                        && pet.monkey_prepare_until_ms.is_none()
                });
                if !can_act {
                    continue;
                }
                if let Some(pet) = self.pets.get(&master_id)
                    && pet.status == PetStatus::Follow
                {
                    if let Some(target_id) =
                        nearest_pet_player(&self.players, pet, master_id, now_ms)
                    {
                        updates.extend(self.pet_auto_attack_player(master_id, target_id, now_ms));
                    }
                    continue;
                }
                if let Some(recharge) = self.try_pet_recharge(master_id, now_ms) {
                    updates.extend(recharge);
                    continue;
                }
                if let Some(solar_flare) = self.try_pet_solar_flare(master_id, now_ms) {
                    updates.extend(solar_flare);
                    continue;
                }
                if let Some(kaioken) = self.try_pet_kaioken(master_id, now_ms, killed_bosses) {
                    updates.extend(kaioken);
                    continue;
                }
                if let Some(monkey) = self.try_pet_monkey(master_id, now_ms) {
                    updates.extend(monkey);
                    continue;
                }
                if let Some(shield) = self.try_pet_shield(master_id, now_ms) {
                    updates.extend(shield);
                    continue;
                }
                if let Some(egg) = self.try_pet_egg(master_id, now_ms) {
                    updates.extend(egg);
                    continue;
                }
                if let Some(skill7) = self.try_pet_skill7(master_id, now_ms, killed_bosses) {
                    updates.extend(skill7);
                    continue;
                }
                let Some(pet) = self.pets.get(&master_id) else {
                    continue;
                };
                if let Some(target_id) = nearest_pet_player(&self.players, pet, master_id, now_ms) {
                    updates.extend(self.pet_auto_attack_player(master_id, target_id, now_ms));
                    continue;
                }
                if let Some(boss_id) = nearest_pet_boss(&self.bosses, &self.players, pet, master_id)
                {
                    let mut attack = self.pet_attack_boss(master_id, boss_id, now_ms);
                    if matches!(attack, Err(WorldError::TargetOutOfRange)) {
                        if let Some(position) = self.bosses.get(&boss_id).map(|boss| boss.position)
                        {
                            updates.extend(self.move_pet_to_attack_target(master_id, position));
                            attack = self.pet_attack_boss(master_id, boss_id, now_ms);
                        }
                    }
                    if let Ok((update, companion_ids)) = attack {
                        if let Some(stopped) = self.stop_pet_recharge(master_id) {
                            updates.push(stopped);
                        }
                        updates.extend(update);
                        if let Some(companion_ids) = companion_ids {
                            killed_bosses.push((boss_id, companion_ids));
                        }
                    }
                    continue;
                }
                let Some(mob_index) = nearest_living_mob(&self.mobs, pet.position, 300) else {
                    if matches!(mode, PetUpdateMode::Owner(_)) {
                        self.pets
                            .get_mut(&master_id)
                            .expect("selected pet existed")
                            .idle = true;
                    }
                    continue;
                };
                let mut attack = self.pet_attack_mob(master_id, mob_index, now_ms);
                if matches!(attack, Err(WorldError::TargetOutOfRange)) {
                    if let Some(position) = self
                        .mobs
                        .iter()
                        .find(|mob| mob.index == mob_index)
                        .map(|mob| mob.position)
                    {
                        updates.extend(self.move_pet_to_attack_target(master_id, position));
                        attack = self.pet_attack_mob(master_id, mob_index, now_ms);
                    }
                }
                if let Ok(update) = attack {
                    if let Some(stopped) = self.stop_pet_recharge(master_id) {
                        updates.push(stopped);
                    }
                    updates.extend(update);
                }
            }
        } else if let PetUpdateMode::Owner(master) = mode
            && let Some(pet) = self.pets.get(&master.id)
            && matches!(pet.status, PetStatus::Protect | PetStatus::Attack)
            && master.combat.alive()
            && pet.combat.alive()
            && pet.blind_until_ms().is_none_or(|until| now_ms > until)
            && pet.sleep_until_ms.is_none_or(|until| now_ms > until)
            && pet.held_until_ms.is_none_or(|until| now_ms > until)
            && pet.monkey_prepare_until_ms.is_none()
            && pet.mafuba_seal.is_none_or(|seal| now_ms >= seal.until_ms)
            && nearest_pet_player(&self.players, pet, master.id, now_ms).is_none()
            && nearest_pet_boss(&self.bosses, &self.players, pet, master.id).is_none()
            && nearest_living_mob(&self.mobs, pet.position, 300).is_none()
        {
            self.pets
                .get_mut(&master.id)
                .expect("selected pet existed")
                .idle = true;
        }
        for pet in self.pets.values_mut() {
            if !mode.includes(pet.master_id) {
                continue;
            }
            let master = match mode {
                PetUpdateMode::Owner(master) => Some(master),
                PetUpdateMode::World(_) => self.players.get(&pet.master_id),
            };
            if master.is_some_and(|master| master.combat.alive())
                && let Some(chat) = pet.ki_chat_if_due(now_ms, key, &recipients)
            {
                updates.push(chat);
            }
        }
        updates
    }

    fn pet_auto_attack_player(
        &mut self,
        master_id: PlayerId,
        target_id: PlayerId,
        now_ms: u64,
    ) -> Vec<WorldUpdate> {
        let mut updates = Vec::new();
        let mut attack = self.pet_attack_player(master_id, target_id, now_ms);
        if matches!(attack, Err(WorldError::TargetOutOfRange))
            && let Some(position) = self.players.get(&target_id).map(|target| target.position)
        {
            updates.extend(self.move_pet_to_attack_target(master_id, position));
            attack = self.pet_attack_player(master_id, target_id, now_ms);
        }
        if let Ok(attack) = attack {
            if let Some(stopped) = self.stop_pet_recharge(master_id) {
                updates.push(stopped);
            }
            updates.extend(attack);
        }
        updates
    }

    fn tick_pet_recharges(&mut self, now_ms: u64, mode: PetUpdateMode<'_>) -> Vec<WorldUpdate> {
        let recipients = self.recipients();
        let mut updates = Vec::new();
        for pet in self.pets.values_mut() {
            if !mode.includes(pet.master_id) {
                continue;
            }
            let Some(mut recharge) = pet.recharge.take() else {
                continue;
            };
            let can_charge = matches!(pet.status, PetStatus::Protect | PetStatus::Attack)
                && pet.combat.alive()
                && self
                    .players
                    .get(&pet.master_id)
                    .is_some_and(|master| master.combat.alive())
                && pet.blind_until_ms().is_none_or(|until| now_ms > until)
                && pet.sleep_until_ms.is_none_or(|until| now_ms > until)
                && pet.held_until_ms.is_none_or(|until| now_ms > until)
                && pet.monkey_prepare_until_ms.is_none()
                && pet.mafuba_seal.is_none_or(|seal| now_ms >= seal.until_ms);
            let mut active = can_charge
                && (pet.combat.hp < pet.combat.max_hp || pet.combat.mp < pet.combat.max_mp);
            while active
                && (matches!(mode, PetUpdateMode::Owner(_))
                    || now_ms.saturating_sub(recharge.last_tick_at_ms) >= 1_000)
            {
                recharge.last_tick_at_ms = if matches!(mode, PetUpdateMode::Owner(_)) {
                    now_ms
                } else {
                    recharge.last_tick_at_ms.saturating_add(1_000)
                };
                let percent = i64::from(recharge.point.max(1)) + 3;
                let hp_recovered = (pet.combat.max_hp / 100).saturating_mul(percent);
                let mp_recovered = (pet.combat.max_mp / 100).saturating_mul(percent);
                pet.combat.hp = pet
                    .combat
                    .hp
                    .saturating_add(hp_recovered)
                    .min(pet.combat.max_hp);
                pet.combat.mp = pet
                    .combat
                    .mp
                    .saturating_add(mp_recovered)
                    .min(pet.combat.max_mp);
                pet.combat_version = pet.combat_version.wrapping_add(1);
                updates.push(WorldUpdate {
                    recipients: vec![pet.master_id],
                    event: WorldEvent::PetRecharged {
                        master_id: pet.master_id,
                        zone: self.key,
                        hp: pet.combat.hp,
                        mp: pet.combat.mp,
                        combat_version: pet.combat_version,
                    },
                });
                if hp_recovered > 0 {
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::PlayerHpObserved {
                            player_id: pet.id,
                            zone: self.key,
                            hp: pet.combat.hp,
                            max_hp: pet.combat.max_hp,
                        },
                    });
                }
                if recharge.ticks_completed.is_multiple_of(3) {
                    let hp_percent = pet.combat.hp.saturating_mul(100) / pet.combat.max_hp;
                    updates.push(WorldUpdate {
                        recipients: recipients.clone(),
                        event: WorldEvent::PetChat {
                            pet_id: pet.id,
                            zone: self.key,
                            text: format!("Phục hồi năng lượng {hp_percent}%"),
                        },
                    });
                }
                recharge.ticks_completed += 1;
                active = recharge.ticks_completed < 10
                    && (pet.combat.hp < pet.combat.max_hp || pet.combat.mp < pet.combat.max_mp);
                if matches!(mode, PetUpdateMode::Owner(_)) {
                    break;
                }
            }
            if active {
                pet.recharge = Some(recharge);
            } else {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::PetRechargeStopped {
                        pet_id: pet.id,
                        zone: self.key,
                    },
                });
            }
        }
        updates
    }

    fn stop_pet_recharge(&mut self, master_id: PlayerId) -> Option<WorldUpdate> {
        let pet = self.pets.get_mut(&master_id)?;
        pet.recharge.take()?;
        let pet_id = pet.id;
        Some(WorldUpdate {
            recipients: self.recipients(),
            event: WorldEvent::PetRechargeStopped {
                pet_id,
                zone: self.key,
            },
        })
    }

    fn try_pet_recharge(&mut self, master_id: PlayerId, now_ms: u64) -> Option<Vec<WorldUpdate>> {
        let recipients = self.recipients();
        let pet = self.pets.get_mut(&master_id)?;
        pet.select_skill_slot(2);
        if pet
            .skill_at(2)
            .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(8))
        {
            return None;
        }
        if let Some(recharge) = pet.recharge {
            return (recharge.ticks_completed < recharge.stop_after_ticks).then_some(Vec::new());
        }
        let hp_percent = pet.combat.hp.saturating_mul(100) / pet.combat.max_hp;
        let mp_percent = pet.combat.mp.saturating_mul(100) / pet.combat.max_mp;
        if hp_percent > 20 && mp_percent > 20 {
            return None;
        }
        let skill = pet.skill_at(2)?;
        let mana_cost = skill.ensure_ready(&pet.combat, now_ms).ok()?;
        let skill_id = skill.spec.skill_id;
        let point = skill.spec.point;
        pet.skills
            .get_mut(2)?
            .as_mut()?
            .commit_use(&mut pet.combat, now_ms, mana_cost)
            .ok()?;
        pet.recharge = Some(PetRecharge {
            skill_id,
            point,
            last_tick_at_ms: now_ms,
            ticks_completed: 0,
            stop_after_ticks: 3 + ((pet.id.0.unsigned_abs() + now_ms / 1_000) % 3) as u8,
        });
        Some(vec![
            WorldUpdate {
                recipients: vec![master_id],
                event: WorldEvent::PetSkillUsed {
                    master_id,
                    zone: self.key,
                    skill_template_id: SkillTemplateId(8),
                    skill_index: 2,
                    pet_mp: pet.combat.mp,
                    used_at_ms: now_ms,
                },
            },
            WorldUpdate {
                recipients,
                event: WorldEvent::PetRechargeStarted {
                    pet_id: pet.id,
                    skill_id,
                    zone: self.key,
                },
            },
        ])
    }

    pub(crate) fn try_pet_solar_flare(
        &mut self,
        master_id: PlayerId,
        now_ms: u64,
    ) -> Option<Vec<WorldUpdate>> {
        let pet = self.pets.get_mut(&master_id)?;
        pet.select_skill_slot(2);
        if pet
            .skill_at(2)
            .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(6))
        {
            return None;
        }
        let skill = pet.skill_at(2)?;
        let mana_cost = skill.ensure_ready(&pet.combat, now_ms).ok()?;
        let point = skill.spec.point;
        let skill_id = skill.spec.skill_id;
        let pet_id = pet.id;
        let position = pet.position;
        let targeting = pet.targeting.clone();
        let caster_revive_protected = pet.revive_protected_at(now_ms)
            || self
                .players
                .get(&master_id)
                .is_some_and(|master| master.revive_protected_at(now_ms));
        let duration_bonus =
            u64::try_from(pet.activation_sets.solar_flare_duration_percent.max(0)).ok()?;
        let duration_ms = (u64::from(point) + 2) * 1_000;
        let duration_ms =
            duration_ms.saturating_add(duration_ms.saturating_mul(duration_bonus) / 100);
        let deadline = now_ms.saturating_add(duration_ms);
        let range = 120 + i32::from(point) * 30;
        let pet = self.pets.get_mut(&master_id)?;
        pet.skills
            .get_mut(2)?
            .as_mut()?
            .commit_use(&mut pet.combat, now_ms, mana_cost)
            .ok()?;
        let pet_mp = pet.combat.mp;
        let mut affected_players = Vec::new();
        if self.map_type != 1 {
            for (&target_id, target) in &mut self.players {
                if target_id != master_id
                    && target.combat.alive()
                    && !caster_revive_protected
                    && !target.revive_protected_at(now_ms)
                    && !target.activation_sets.solar_flare_immune
                    && targeting.can_attack_player(pet_id, target_id, &target.targeting)
                    && within_range(position, target.position, range)
                {
                    target.blinded_until_ms = Some(deadline);
                    affected_players.push(target_id);
                }
            }
            for (&other_master, target) in &mut self.pets {
                if other_master != master_id
                    && target.combat.alive()
                    && !caster_revive_protected
                    && !target.revive_protected_at(now_ms)
                    && target.status != PetStatus::GoHome
                    && !target.activation_sets.solar_flare_immune
                    && targeting.can_attack_player(pet_id, target.id, &target.targeting)
                    && within_range(position, target.position, range)
                {
                    target.blinded_until_ms = Some(deadline);
                    affected_players.push(target.id);
                }
            }
            for boss in self.bosses.values_mut() {
                if boss.alive
                    && boss.state != BossState::Waiting
                    && within_range(position, boss.position, range)
                {
                    boss.blinded_until_ms = Some(deadline);
                    affected_players.push(PlayerId(i64::from(boss.id)));
                }
            }
        }
        let mut affected_mobs = Vec::new();
        for mob in &self.mobs {
            if mob.alive && within_range(position, mob.position, range) {
                affected_mobs.push(mob.index);
                let ai = self.mob_ai.entry(mob.index).or_default();
                ai.blinded_until_ms = Some(deadline);
                ai.blind_caster_id = Some(pet_id);
            }
        }
        affected_players.sort_unstable_by_key(|target| target.0);
        let recipients = self.recipients();
        let mut updates = vec![
            WorldUpdate {
                recipients: vec![master_id],
                event: WorldEvent::PetSkillUsed {
                    master_id,
                    zone: self.key,
                    skill_template_id: SkillTemplateId(6),
                    skill_index: 2,
                    pet_mp,
                    used_at_ms: now_ms,
                },
            },
            WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::SolarFlare {
                    caster_id: pet_id,
                    skill_id,
                    duration_ms,
                    zone: self.key,
                    affected_players: affected_players.clone(),
                    affected_mobs,
                },
            },
        ];
        for target_id in affected_players {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::EffectApplied {
                    caster_id: target_id,
                    player_id: target_id,
                    zone: self.key,
                    effect_id: 40,
                    duration_ms,
                },
            });
        }
        Some(updates)
    }

    fn try_pet_kaioken(
        &mut self,
        master_id: PlayerId,
        now_ms: u64,
        killed_bosses: &mut Vec<(i32, Vec<i32>)>,
    ) -> Option<Vec<WorldUpdate>> {
        let pet = self.pets.get_mut(&master_id)?;
        pet.select_skill_slot(2);
        if pet
            .skill_at(2)
            .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(9))
        {
            return None;
        }
        pet.skill_at(2)?.ensure_ready(&pet.combat, now_ms).ok()?;
        let percent = if pet.activation_sets.kaioken_hp_cost_percent > 0 {
            i64::from(pet.activation_sets.kaioken_hp_cost_percent)
        } else {
            10
        };
        java_kaioken_hp_after_use(&pet.combat, percent).ok()?;
        let target = if let Some(target_id) =
            nearest_pet_player(&self.players, pet, master_id, now_ms)
        {
            let position = self.players.get(&target_id)?.position;
            (WorldSkillTarget::Player(target_id), position)
        } else if let Some(boss_id) = nearest_pet_boss(&self.bosses, &self.players, pet, master_id)
        {
            let position = self.bosses.get(&boss_id)?.position;
            (WorldSkillTarget::Boss(boss_id), position)
        } else {
            let mob_index = nearest_living_mob(&self.mobs, pet.position, 300)?;
            let position = self
                .mobs
                .iter()
                .find(|mob| mob.index == mob_index)?
                .position;
            (WorldSkillTarget::Mob(mob_index), position)
        };
        let mut updates = if within_range(pet.position, target.1, 50) {
            Vec::new()
        } else {
            self.move_pet_to_attack_target(master_id, target.1)
        };
        let mut did_attack = false;
        match target.0 {
            WorldSkillTarget::Player(target_id) => {
                if let Ok(attack) =
                    self.pet_attack_player_with_skill(master_id, target_id, now_ms, Some(2))
                {
                    updates.extend(attack);
                    did_attack = true;
                }
            }
            WorldSkillTarget::Boss(boss_id) => {
                if let Ok((attack, companions)) =
                    self.pet_attack_boss_with_skill(master_id, boss_id, now_ms, Some(2))
                {
                    updates.extend(attack);
                    did_attack = true;
                    if let Some(companions) = companions {
                        killed_bosses.push((boss_id, companions));
                    }
                }
            }
            WorldSkillTarget::Mob(mob_index) => {
                if let Ok(attack) =
                    self.pet_attack_mob_with_skill(master_id, mob_index, now_ms, Some(2))
                {
                    updates.extend(attack);
                    did_attack = true;
                }
            }
            WorldSkillTarget::Pet(_) => return None,
        }
        if did_attack
            && let Some(pet) = self.pets.get_mut(&master_id)
            && let Some(first_skill) = pet.skills.first_mut().and_then(Option::as_mut)
        {
            first_skill.last_used_at_ms = Some(now_ms);
            updates.push(WorldUpdate {
                recipients: vec![master_id],
                event: WorldEvent::PetSkillUsed {
                    master_id,
                    zone: self.key,
                    skill_template_id: first_skill.spec.template_id,
                    skill_index: 0,
                    pet_mp: pet.combat.mp,
                    used_at_ms: now_ms,
                },
            });
        }
        Some(updates)
    }

    fn try_pet_skill7(
        &mut self,
        master_id: PlayerId,
        now_ms: u64,
        killed_bosses: &mut Vec<(i32, Vec<i32>)>,
    ) -> Option<Vec<WorldUpdate>> {
        let pet = self.pets.get_mut(&master_id)?;
        if !pet.select_skill_slot(6) {
            return None;
        }
        pet.skill_at(6)?.ensure_ready(&pet.combat, now_ms).ok()?;
        if let Some(target_id) = nearest_pet_player(&self.players, pet, master_id, now_ms) {
            return Some(
                self.pet_attack_player_with_skill(master_id, target_id, now_ms, Some(6))
                    .unwrap_or_default(),
            );
        }
        let boss_id = nearest_pet_boss(&self.bosses, &self.players, pet, master_id)?;
        let (updates, companions) = self
            .pet_attack_boss_with_skill(master_id, boss_id, now_ms, Some(6))
            .unwrap_or_default();
        if let Some(companions) = companions {
            killed_bosses.push((boss_id, companions));
        }
        Some(updates)
    }

    fn try_pet_monkey(&mut self, master_id: PlayerId, now_ms: u64) -> Option<Vec<WorldUpdate>> {
        let recipients = self.recipients();
        let pet = self.pets.get_mut(&master_id)?;
        pet.select_skill_slot(3);
        if pet
            .skill_at(3)
            .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(13))
            || pet.monkey_prepare_until_ms.is_some()
            || pet.monkey_until_ms.is_some()
        {
            return None;
        }
        let skill = pet.skill_at(3)?;
        let mana_cost = skill.ensure_ready(&pet.combat, now_ms).ok()?;
        let skill_id = skill.spec.skill_id;
        pet.skills
            .get_mut(3)?
            .as_mut()?
            .commit_use(&mut pet.combat, now_ms, mana_cost)
            .ok()?;
        pet.monkey_prepare_until_ms = Some(now_ms.saturating_add(1_500));
        let mut updates = Vec::new();
        if pet.recharge.take().is_some() {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PetRechargeStopped {
                    pet_id: pet.id,
                    zone: self.key,
                },
            });
        }
        updates.extend([
            WorldUpdate {
                recipients: vec![master_id],
                event: WorldEvent::PetSkillUsed {
                    master_id,
                    zone: self.key,
                    skill_template_id: SkillTemplateId(13),
                    skill_index: 3,
                    pet_mp: pet.combat.mp,
                    used_at_ms: now_ms,
                },
            },
            WorldUpdate {
                recipients,
                event: WorldEvent::MonkeyPreparing {
                    player_id: pet.id,
                    skill_id,
                    zone: self.key,
                },
            },
        ]);
        Some(updates)
    }

    fn try_pet_egg(&mut self, master_id: PlayerId, now_ms: u64) -> Option<Vec<WorldUpdate>> {
        let recipients = self.recipients();
        let pet = self.pets.get_mut(&master_id)?;
        pet.select_skill_slot(3);
        if pet
            .skill_at(3)
            .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(12))
            || pet.egg_minion.is_some()
        {
            return None;
        }
        let skill = pet.skill_at(3)?;
        let mana_cost = skill.ensure_ready(&pet.combat, now_ms).ok()?;
        let skill_id = skill.spec.skill_id;
        let point = skill.spec.point;
        let templates = [8, 11, 32, 25, 43, 49, 50];
        let template_id = templates[(point.saturating_sub(1) as usize).min(6)];
        let hp = java_egg_minion_stat(pet.combat.max_hp, point).max(1);
        let bonus = pet
            .activation_sets
            .skill_damage_percent(SkillTemplateId(12));
        let damage = java_egg_minion_damage(pet.combat.attack, point, bonus);
        let duration_ms = (u64::from(point) + 5) * 20_000;
        pet.skills
            .get_mut(3)?
            .as_mut()?
            .commit_use(&mut pet.combat, now_ms, mana_cost)
            .ok()?;
        pet.egg_minion = Some(WorldEggMinion {
            template_id,
            hp,
            max_hp: hp,
            damage,
            expires_at_ms: (!pet.activation_sets.immortal_egg_minion)
                .then_some(now_ms.saturating_add(duration_ms)),
        });
        let mut updates = Vec::new();
        if pet.recharge.take().is_some() {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PetRechargeStopped {
                    pet_id: pet.id,
                    zone: self.key,
                },
            });
        }
        updates.extend([
            WorldUpdate {
                recipients: vec![master_id],
                event: WorldEvent::PetSkillUsed {
                    master_id,
                    zone: self.key,
                    skill_template_id: SkillTemplateId(12),
                    skill_index: 3,
                    pet_mp: pet.combat.mp,
                    used_at_ms: now_ms,
                },
            },
            WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::SkillActivated {
                    player_id: pet.id,
                    skill_id,
                    zone: self.key,
                },
            },
            WorldUpdate {
                recipients,
                event: WorldEvent::EggMinionSpawned {
                    owner_id: pet.id,
                    zone: self.key,
                    template_id,
                    hp,
                },
            },
        ]);
        Some(updates)
    }

    fn try_pet_shield(&mut self, master_id: PlayerId, now_ms: u64) -> Option<Vec<WorldUpdate>> {
        let pet = self.pets.get_mut(&master_id)?;
        pet.select_skill_slot(3);
        if pet
            .skill_at(3)
            .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(19))
        {
            return None;
        }
        if pet.shield_until_ms.is_some_and(|until| now_ms <= until) {
            return None;
        }
        let skill = pet.skill_at(3)?;
        let mana_cost = skill.ensure_ready(&pet.combat, now_ms).ok()?;
        let skill_id = skill.spec.skill_id;
        let duration_ms = (u64::from(skill.spec.point) + 2) * 5_000;
        pet.skills
            .get_mut(3)?
            .as_mut()?
            .commit_use(&mut pet.combat, now_ms, mana_cost)
            .ok()?;
        pet.shield_until_ms = Some(now_ms.saturating_add(duration_ms));
        let pet_id = pet.id;
        let pet_mp = pet.combat.mp;
        let was_charging = pet.recharge.take().is_some();
        let recipients = self.recipients();
        let mut updates = Vec::new();
        if was_charging {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::PetRechargeStopped {
                    pet_id,
                    zone: self.key,
                },
            });
        }
        updates.extend([
            WorldUpdate {
                recipients: vec![master_id],
                event: WorldEvent::PetSkillUsed {
                    master_id,
                    zone: self.key,
                    skill_template_id: SkillTemplateId(19),
                    skill_index: 3,
                    pet_mp,
                    used_at_ms: now_ms,
                },
            },
            WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::SkillActivated {
                    player_id: pet_id,
                    skill_id,
                    zone: self.key,
                },
            },
            WorldUpdate {
                recipients,
                event: WorldEvent::EffectApplied {
                    caster_id: pet_id,
                    player_id: pet_id,
                    zone: self.key,
                    effect_id: 33,
                    duration_ms,
                },
            },
        ]);
        Some(updates)
    }

    fn move_pet_to_attack_target(
        &mut self,
        master_id: PlayerId,
        target: Position,
    ) -> Vec<WorldUpdate> {
        let recipients = if self.map_type == 1 {
            Vec::new()
        } else {
            self.recipients()
        };
        let Some(pet) = self.pets.get_mut(&master_id) else {
            return Vec::new();
        };
        let x = if pet.position.x <= target.x {
            target.x.saturating_sub(40)
        } else {
            target.x.saturating_add(40)
        };
        let position = Position { x, y: target.y };
        if matches!(pet.status, PetStatus::Follow | PetStatus::Protect)
            && self.players.get(&master_id).is_some_and(|master| {
                !within_range(master.position, position, crate::PET_PROTECT_DISTANCE)
            })
        {
            return Vec::new();
        }
        if position == pet.position {
            return Vec::new();
        }
        pet.position = position;
        vec![WorldUpdate {
            recipients,
            event: WorldEvent::PetMoved {
                master_id,
                pet_id: pet.id,
                zone: self.key,
                position,
            },
        }]
    }

    pub(crate) fn pet_attack_player(
        &mut self,
        master_id: PlayerId,
        target_id: PlayerId,
        now_ms: u64,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        self.pet_attack_player_with_skill(master_id, target_id, now_ms, None)
    }

    fn pet_attack_player_with_skill(
        &mut self,
        master_id: PlayerId,
        target_id: PlayerId,
        now_ms: u64,
        requested_skill: Option<usize>,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        let pet = self
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.revive_protected_at(now_ms)
            || self
                .players
                .get(&master_id)
                .is_some_and(|master| master.revive_protected_at(now_ms))
        {
            return Err(WorldError::ReviveProtection);
        }
        if pet.monkey_prepare_until_ms.is_some()
            || pet.blind_until_ms().is_some_and(|until| now_ms <= until)
        {
            return Err(WorldError::PlayerStunned);
        }
        if pet.sleep_until_ms.is_some_and(|until| now_ms <= until) {
            return Err(WorldError::PlayerStunned);
        }
        if pet.held_until_ms.is_some_and(|until| now_ms <= until) {
            return Err(WorldError::PlayerStunned);
        }
        let target = self
            .players
            .get(&target_id)
            .ok_or(WorldError::PlayerNotFound)?;
        if !target.combat.alive() {
            return Err(WorldError::PlayerDead(target_id));
        }
        if target.revive_protected_at(now_ms) {
            return Err(WorldError::ReviveProtection);
        }
        if target_id == master_id
            || !within_range(pet.position, target.position, 500)
            || !(pet.targeting.temporary_enemies.contains(&target_id)
                || self
                    .players
                    .get(&master_id)
                    .is_some_and(|master| master.targeting.temporary_enemies.contains(&target_id)))
            || !(pet
                .targeting
                .can_attack_player(pet.id, target_id, &target.targeting)
                || pet
                    .targeting
                    .can_attack_player(master_id, target_id, &target.targeting))
        {
            return Err(WorldError::PlayerTargetNotAllowed(target_id));
        }
        let (skill_index, skill, mana_cost) =
            pet_attack_skill(pet, target.position, now_ms, requested_skill)?;
        let skill_template_id = skill.spec.template_id;
        let critical =
            deterministic_percent(now_ms, pet.id.0, target_id.0, pet.combat.critical_percent);
        let damage = if skill_template_id.0 == 11 {
            let base = (pet.combat.max_mp.saturating_mul(skill.spec.damage_percent) / 100).max(1);
            apply_outgoing_activation_damage(pet.activation_sets, skill_template_id, base, critical)
        } else {
            let dmg = calculate_java_damage(
                pet.combat.attack,
                skill.spec.damage_percent,
                critical,
                deterministic_variance(now_ms, pet.id.0, target_id.0),
            )?;
            apply_outgoing_activation_damage(pet.activation_sets, skill_template_id, dmg, critical)
        };
        let skill_id = skill.spec.skill_id;
        let damage = pet.equipment_effects.attack_damage(damage, critical, 0);
        let committed_pet = commit_pet_attack_skill(pet, skill_index, now_ms, mana_cost)?;
        let result = injure_world_player(
            self.players
                .get_mut(&target_id)
                .ok_or(WorldError::PlayerNotFound)?,
            damage,
            skill_template_id.0 == 11,
            self.key.map_id,
            0,
            now_ms,
            committed_pet.id.0,
        )?;
        // Java's Player.injured records the attacking pet as a temporary enemy
        // before applying the hit, allowing the target's disciple to retaliate.
        self.players
            .get_mut(&target_id)
            .ok_or(WorldError::PlayerNotFound)?
            .targeting
            .temporary_enemies
            .insert(committed_pet.id);
        let pet_mp = committed_pet.combat.mp;
        self.pets.insert(master_id, committed_pet);
        let (combat_version, session_id) = self
            .players
            .get(&target_id)
            .map_or((1, 0), |p| (p.combat_version, p.session_id));
        let mut updates = self.pet_kaioken_vitals(master_id, skill_template_id);
        updates.push(WorldUpdate {
            recipients: self.recipients(),
            event: WorldEvent::PetPlayerDamaged {
                master_id,
                pet_id: PlayerId(master_id.0.saturating_neg()),
                skill_template_id,
                skill_index,
                skill_id,
                used_at_ms: now_ms,
                zone: self.key,
                target_id,
                damage: result.damage,
                hp_remaining: result.hp_remaining,
                pet_mp,
                critical,
                died: result.died,
                combat_version,
                session_id,
            },
        });
        updates.extend(self.recover_pet_attack_vitals(master_id, result.damage, false));
        updates.extend(self.pet_egg_attack_player(master_id, target_id, now_ms));
        Ok(updates)
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn pet_attack_boss(
        &mut self,
        master_id: PlayerId,
        boss_id: i32,
        now_ms: u64,
    ) -> Result<(Vec<WorldUpdate>, Option<Vec<i32>>), WorldError> {
        self.pet_attack_boss_with_skill(master_id, boss_id, now_ms, None)
    }

    fn pet_attack_boss_with_skill(
        &mut self,
        master_id: PlayerId,
        boss_id: i32,
        now_ms: u64,
        requested_skill: Option<usize>,
    ) -> Result<(Vec<WorldUpdate>, Option<Vec<i32>>), WorldError> {
        let pet = self
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.monkey_prepare_until_ms.is_some()
            || pet.blind_until_ms().is_some_and(|until| now_ms <= until)
        {
            return Err(WorldError::PlayerStunned);
        }
        if pet.sleep_until_ms.is_some_and(|until| now_ms <= until) {
            return Err(WorldError::PlayerStunned);
        }
        if pet.held_until_ms.is_some_and(|until| now_ms <= until) {
            return Err(WorldError::PlayerStunned);
        }
        let boss = self
            .bosses
            .get(&boss_id)
            .ok_or(WorldError::BossNotFound(boss_id))?;
        if !boss.alive {
            return Err(WorldError::BossDead(boss_id));
        }
        if boss.state == BossState::Waiting {
            return Err(WorldError::BossWaitingTurn);
        }
        let boss_target = PlayerId(i64::from(boss_id));
        if !within_range(pet.position, boss.position, 500)
            || !(pet.targeting.temporary_enemies.contains(&boss_target)
                || self.players.get(&master_id).is_some_and(|master| {
                    master.targeting.temporary_enemies.contains(&boss_target)
                }))
        {
            return Err(WorldError::PlayerTargetNotAllowed(boss_target));
        }
        let (skill_index, skill, mana_cost) =
            pet_attack_skill(pet, boss.position, now_ms, requested_skill)?;
        let skill_template_id = skill.spec.template_id;
        let critical = deterministic_percent(
            now_ms,
            pet.id.0,
            i64::from(boss_id),
            pet.combat.critical_percent,
        );
        let raw_damage = if skill_template_id.0 == 11 {
            let base = (pet.combat.max_mp.saturating_mul(skill.spec.damage_percent) / 100).max(1);
            apply_outgoing_activation_damage(pet.activation_sets, skill_template_id, base, critical)
        } else {
            let dmg = calculate_java_damage(
                pet.combat.attack,
                skill.spec.damage_percent,
                critical,
                deterministic_variance(now_ms, pet.id.0, i64::from(boss_id)),
            )?;
            apply_outgoing_activation_damage(pet.activation_sets, skill_template_id, dmg, critical)
        };
        let master_boss_bonus = self
            .players
            .get(&master_id)
            .map_or(0, |m| m.technique.boss_damage_percent);
        let damage = if master_boss_bonus > 0 {
            raw_damage
                .saturating_add(raw_damage.saturating_mul(i64::from(master_boss_bonus)) / 1_000)
        } else {
            raw_damage
        };
        let damage = pet.equipment_effects.attack_damage(
            damage,
            critical,
            pet.equipment_effects.boss_damage_percent,
        );
        let skill_id = skill.spec.skill_id;
        let committed_pet = commit_pet_attack_skill(pet, skill_index, now_ms, mana_cost)?;
        let pet_id = committed_pet.id;
        let pet_mp = committed_pet.combat.mp;
        let (
            boss_name,
            boss_position,
            phase_index,
            boss_max_hp,
            applied,
            hp_remaining,
            died,
            end_chat,
            companion_ids,
            boss_vitals_updated,
            custom_chat,
        ) = {
            let boss = self
                .bosses
                .get_mut(&boss_id)
                .ok_or(WorldError::BossNotFound(boss_id))?;
            let net_damage = if skill_template_id.0 == 11 || boss.defense <= 0 {
                damage
            } else {
                match damage.cmp(&boss.defense) {
                    std::cmp::Ordering::Less => 1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => damage - boss.defense,
                }
            };
            let mut net_damage = net_damage;
            let legacy_id = boss.legacy_id();
            let is_broly_family = legacy_id == -1
                || legacy_id == -2
                || (legacy_id <= -100_000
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
                || (legacy_id <= -100_000 && legacy_id % 100_000 == -1))
                && applied >= boss.hp
                && boss.max_hp <= crate::BROLY_SUPER_THRESHOLD_HP;
            let mut boss_vitals_updated = false;
            let mut custom_chat = None;

            if let Some(role) = crate::model::boss_android_role(legacy_id) {
                if matches!(skill_template_id.0, 1 | 3 | 5) {
                    let hp_absorbed = match role {
                        crate::model::AndroidRole::Android19 => {
                            (damage.saturating_mul(80) / 100).max(1)
                        }
                        crate::model::AndroidRole::DrKore => damage.max(1),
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
            let companion_ids = died.then(|| boss.phase().companion_ids.clone());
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
                companion_ids,
                boss_vitals_updated,
                custom_chat,
            )
        };
        self.pets.insert(master_id, committed_pet);
        let recipients = self.recipients();
        let mut updates = self.pet_kaioken_vitals(master_id, skill_template_id);
        updates.push(WorldUpdate {
            recipients: recipients.clone(),
            event: WorldEvent::PetBossDamaged {
                master_id,
                pet_id,
                skill_template_id,
                skill_index,
                skill_id,
                used_at_ms: now_ms,
                zone: self.key,
                boss_position,
                boss_id,
                boss_name,
                phase_index,
                boss_max_hp,
                damage: applied,
                hp_remaining,
                pet_mp,
                critical,
                died,
            },
        });
        if let Some(text) = end_chat {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::BossChat {
                    boss_id,
                    zone: self.key,
                    text,
                },
            });
        }
        updates.extend(self.recover_pet_attack_vitals(master_id, applied, false));
        if died {
            updates.push(WorldUpdate {
                recipients,
                event: WorldEvent::BossLeft {
                    boss_id,
                    zone: self.key,
                },
            });
        }
        if boss_vitals_updated {
            updates.push(WorldUpdate {
                recipients: self.recipients(),
                event: WorldEvent::BossVitalsChanged {
                    boss_id,
                    zone: self.key,
                    hp: hp_remaining,
                    max_hp: boss_max_hp,
                },
            });
        }
        if let Some(text) = custom_chat {
            updates.push(WorldUpdate {
                recipients: self.recipients(),
                event: WorldEvent::BossChat {
                    boss_id,
                    zone: self.key,
                    text,
                },
            });
        }
        if died {
            updates.extend(self.advance_ginyu_turn_on_death(boss_id, now_ms));
            updates.extend(self.advance_android_turn_on_death(boss_id, now_ms));
        }
        let (egg_updates, egg_companions) = self.pet_egg_attack_boss(master_id, boss_id, now_ms);
        updates.extend(egg_updates);
        Ok((updates, companion_ids.or(egg_companions)))
    }

    pub(crate) fn advance_ginyu_turn_on_death(
        &mut self,
        dead_boss_id: i32,
        now_ms: u64,
    ) -> Vec<WorldUpdate> {
        let Some(dead_role) = crate::model::boss_ginyu_role(dead_boss_id) else {
            return Vec::new();
        };
        let mut updates = Vec::new();
        match dead_role {
            crate::model::GinyuRole::So4 => {
                for boss in self.bosses.values_mut() {
                    if boss.alive
                        && crate::model::boss_ginyu_role(boss.legacy_id())
                            == Some(crate::model::GinyuRole::So3)
                    {
                        boss.state = crate::model::BossState::Active;
                        boss.last_attack_at_ms = now_ms;
                        updates.push(WorldUpdate {
                            recipients: self.cached_recipients.clone(),
                            event: WorldEvent::BossChat {
                                boss_id: boss.id,
                                zone: self.key,
                                text: "Để tao xử nó cho!".to_owned(),
                            },
                        });
                        break;
                    }
                }
            }
            crate::model::GinyuRole::So3 => {
                for boss in self.bosses.values_mut() {
                    if boss.alive
                        && matches!(
                            crate::model::boss_ginyu_role(boss.legacy_id()),
                            Some(crate::model::GinyuRole::So2 | crate::model::GinyuRole::So1)
                        )
                    {
                        boss.state = crate::model::BossState::Active;
                        boss.last_attack_at_ms = now_ms;
                        updates.push(WorldUpdate {
                            recipients: self.cached_recipients.clone(),
                            event: WorldEvent::BossChat {
                                boss_id: boss.id,
                                zone: self.key,
                                text: "Đến lượt chúng ta rồi!".to_owned(),
                            },
                        });
                    }
                }
            }
            crate::model::GinyuRole::So2 | crate::model::GinyuRole::So1 => {
                let pair_alive = self.bosses.values().any(|b| {
                    b.alive
                        && b.id != dead_boss_id
                        && matches!(
                            crate::model::boss_ginyu_role(b.id),
                            Some(crate::model::GinyuRole::So2 | crate::model::GinyuRole::So1)
                        )
                });
                if !pair_alive {
                    for boss in self.bosses.values_mut() {
                        if boss.alive
                            && crate::model::boss_ginyu_role(boss.legacy_id())
                                == Some(crate::model::GinyuRole::Leader)
                        {
                            boss.state = crate::model::BossState::Active;
                            boss.last_attack_at_ms = now_ms;
                            updates.push(WorldUpdate {
                                recipients: self.cached_recipients.clone(),
                                event: WorldEvent::BossChat {
                                    boss_id: boss.id,
                                    zone: self.key,
                                    text: "Các ngươi khá lắm, giờ đến lượt ta!".to_owned(),
                                },
                            });
                            break;
                        }
                    }
                }
            }
            crate::model::GinyuRole::Leader => {}
        }
        updates
    }

    pub(crate) fn advance_android_turn_on_death(
        &mut self,
        dead_boss_id: i32,
        now_ms: u64,
    ) -> Vec<WorldUpdate> {
        let Some(dead_role) = crate::model::boss_android_role(dead_boss_id) else {
            return Vec::new();
        };
        let mut updates = Vec::new();
        match dead_role {
            crate::model::AndroidRole::Android19 => {
                for boss in self.bosses.values_mut() {
                    if boss.alive
                        && crate::model::boss_android_role(boss.legacy_id())
                            == Some(crate::model::AndroidRole::DrKore)
                    {
                        boss.state = crate::model::BossState::Active;
                        boss.last_attack_at_ms = now_ms;
                        updates.push(WorldUpdate {
                            recipients: self.cached_recipients.clone(),
                            event: WorldEvent::BossChat {
                                boss_id: boss.id,
                                zone: self.key,
                                text: "Mau đền mạng cho thằng em trai ta!".to_owned(),
                            },
                        });
                        break;
                    }
                }
            }
            crate::model::AndroidRole::Pic17 => {
                for boss in self.bosses.values_mut() {
                    if boss.alive
                        && crate::model::boss_android_role(boss.legacy_id())
                            == Some(crate::model::AndroidRole::Poc18)
                    {
                        boss.state = crate::model::BossState::Active;
                        boss.last_attack_at_ms = now_ms;
                        updates.push(WorldUpdate {
                            recipients: self.cached_recipients.clone(),
                            event: WorldEvent::BossChat {
                                boss_id: boss.id,
                                zone: self.key,
                                text: "Pic tiêu rồi, tớ lên trước nhé!".to_owned(),
                            },
                        });
                        break;
                    }
                }
            }
            crate::model::AndroidRole::Poc18 => {
                for boss in self.bosses.values_mut() {
                    if boss.alive
                        && crate::model::boss_android_role(boss.legacy_id())
                            == Some(crate::model::AndroidRole::KingKong16)
                    {
                        boss.state = crate::model::BossState::Active;
                        boss.last_attack_at_ms = now_ms;
                        updates.push(WorldUpdate {
                            recipients: self.cached_recipients.clone(),
                            event: WorldEvent::BossChat {
                                boss_id: boss.id,
                                zone: self.key,
                                text: "Mau đền mạng cho những người bạn của ta!".to_owned(),
                            },
                        });
                        break;
                    }
                }
            }
            crate::model::AndroidRole::DrKore | crate::model::AndroidRole::KingKong16 => {}
        }
        updates
    }

    pub(crate) fn pet_attack_mob(
        &mut self,
        master_id: PlayerId,
        mob_index: i16,
        now_ms: u64,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        self.pet_attack_mob_with_skill(master_id, mob_index, now_ms, None)
    }

    fn pet_attack_mob_with_skill(
        &mut self,
        master_id: PlayerId,
        mob_index: i16,
        now_ms: u64,
        requested_skill: Option<usize>,
    ) -> Result<Vec<WorldUpdate>, WorldError> {
        let pet = self
            .pets
            .get_mut(&master_id)
            .ok_or(WorldError::PetNotFound(master_id))?;
        if pet.monkey_prepare_until_ms.is_some()
            || pet.blind_until_ms().is_some_and(|until| now_ms <= until)
        {
            return Err(WorldError::PlayerStunned);
        }
        if pet.sleep_until_ms.is_some_and(|until| now_ms <= until) {
            return Err(WorldError::PlayerStunned);
        }
        if pet.held_until_ms.is_some_and(|until| now_ms <= until) {
            return Err(WorldError::PlayerStunned);
        }
        let (mob_level, mob_max_hp, mob_max_potential, mob_alive, mob_position, mob_elite_level) =
            self.mobs
                .iter()
                .find(|mob| mob.index == mob_index)
                .map(|mob| {
                    (
                        mob.level,
                        mob.max_hp,
                        mob.max_potential,
                        mob.alive,
                        mob.position,
                        mob.elite_level,
                    )
                })
                .ok_or(WorldError::MobNotFound(mob_index))?;
        if !mob_alive {
            return Err(WorldError::MobDead(mob_index));
        }
        let (skill_index, skill, mana_cost) =
            pet_attack_skill(pet, mob_position, now_ms, requested_skill)?;
        let skill_template_id = skill.spec.template_id;
        let critical = deterministic_percent(
            now_ms,
            pet.id.0,
            i64::from(mob_index),
            pet.combat.critical_percent,
        );
        let mut damage = calculate_java_damage(
            pet.combat.attack,
            skill.spec.damage_percent,
            critical,
            deterministic_variance(now_ms, pet.id.0, i64::from(mob_index)),
        )?;
        damage = apply_outgoing_activation_damage(
            pet.activation_sets,
            skill_template_id,
            damage,
            critical,
        );
        let master_mob_bonus = self
            .players
            .get(&master_id)
            .map_or(0, |master| master.technique.mob_damage_percent);
        damage = crate::add_tenths_percent_saturating(damage, master_mob_bonus);
        damage = pet.equipment_effects.attack_damage(
            damage,
            critical,
            pet.equipment_effects.mob_damage_percent,
        );
        if pet.disciple_charm_active {
            damage = damage
                .checked_mul(2)
                .ok_or(WorldError::ArithmeticOverflow)?;
        }
        let skill_id = skill.spec.skill_id;
        let committed_pet = commit_pet_attack_skill(pet, skill_index, now_ms, mana_cost)?;
        let pet_id = pet.id;
        let elite_retaliates = damage > 0
            && mob_elite_level > 0
            && !is_java_instance_map(self.key.map_id)
            && !self.mob_is_blinded(mob_index, now_ms);
        let retaliation_damage = committed_pet.combat.max_hp.saturating_mul(10) / 100;
        self.pets.insert(master_id, committed_pet);
        let mut updates = self.pet_kaioken_vitals(master_id, skill_template_id);
        if elite_retaliates {
            updates.extend(self.damage_pet_from_mob(
                mob_index,
                master_id,
                retaliation_damage,
                now_ms,
            )?);
        }
        let pet_mp = self.pets[&master_id].combat.mp;
        let (applied, hp_remaining, died, mob_template_id, mob_position) =
            self.damage_mob(mob_index, damage, now_ms, pet_id)?;
        let drops = Vec::new();
        updates.push(WorldUpdate {
            recipients: self.recipients(),
            event: WorldEvent::PetMobDamaged {
                master_id,
                pet_id: PlayerId(master_id.0.saturating_neg()),
                skill_template_id,
                skill_index,
                skill_id,
                used_at_ms: now_ms,
                zone: self.key,
                mob_index,
                mob_template_id,
                mob_position,
                mob_level,
                mob_max_hp,
                mob_max_potential,
                damage: applied,
                hp_remaining,
                pet_mp,
                critical,
                died,
                drops,
            },
        });
        if self.pets[&master_id].combat.alive() {
            updates.extend(self.recover_pet_attack_vitals(master_id, applied, true));
            updates.extend(self.pet_egg_attack_mob(master_id, mob_index, now_ms));
        }
        Ok(updates)
    }

    fn pet_egg_attack_mob(
        &mut self,
        master_id: PlayerId,
        mob_index: i16,
        now_ms: u64,
    ) -> Vec<WorldUpdate> {
        let Some(pet) = self.pets.get(&master_id) else {
            return Vec::new();
        };
        let Some(minion) = pet.egg_minion.as_ref().filter(|minion| minion.hp > 0) else {
            return Vec::new();
        };
        if !self
            .mobs
            .iter()
            .any(|mob| mob.index == mob_index && mob.alive && mob.hp > minion.damage)
        {
            return Vec::new();
        }
        let pet_id = pet.id;
        let damage = minion.damage;
        let Ok((damage, mob_hp, ..)) = self.damage_mob(mob_index, damage, now_ms, pet_id) else {
            return Vec::new();
        };
        vec![WorldUpdate {
            recipients: self.recipients(),
            event: WorldEvent::EggMinionAttackedMob {
                owner_id: pet_id,
                zone: self.key,
                mob_index,
                mob_hp,
                damage,
            },
        }]
    }

    fn pet_egg_attack_player(
        &mut self,
        master_id: PlayerId,
        target_id: PlayerId,
        now_ms: u64,
    ) -> Vec<WorldUpdate> {
        let Some(pet) = self.pets.get(&master_id) else {
            return Vec::new();
        };
        if pet.revive_protected_at(now_ms)
            || self
                .players
                .get(&master_id)
                .is_some_and(|master| master.revive_protected_at(now_ms))
        {
            return Vec::new();
        }
        let Some(minion) = pet.egg_minion.as_ref().filter(|minion| minion.hp > 0) else {
            return Vec::new();
        };
        let pet_id = pet.id;
        let damage = minion.damage;
        let immortal = pet.activation_sets.immortal_egg_minion;
        let Some(target) = self.players.get_mut(&target_id).filter(|target| {
            target.combat.alive()
                && !target.revive_protected_at(now_ms)
                && egg_minion_can_attack_player(
                    target.combat.hp,
                    target.combat.max_hp,
                    damage,
                    immortal,
                )
        }) else {
            return Vec::new();
        };
        let Ok(hit) =
            injure_world_player(target, damage, true, self.key.map_id, 0, now_ms, pet_id.0)
        else {
            return Vec::new();
        };
        let combat_version = target.combat_version;
        let session_id = target.session_id;
        vec![WorldUpdate {
            recipients: self.recipients(),
            event: WorldEvent::EggMinionAttackedPlayer {
                owner_id: pet_id,
                target_id,
                zone: self.key,
                damage: hit.damage,
                target_hp: hit.hp_remaining,
                combat_version,
                session_id,
                pet_master_id: None,
            },
        }]
    }

    fn pet_egg_attack_boss(
        &mut self,
        master_id: PlayerId,
        boss_id: i32,
        now_ms: u64,
    ) -> (Vec<WorldUpdate>, Option<Vec<i32>>) {
        let Some(pet) = self.pets.get(&master_id) else {
            return (Vec::new(), None);
        };
        let Some(minion) = pet.egg_minion.as_ref().filter(|minion| minion.hp > 0) else {
            return (Vec::new(), None);
        };
        let pet_id = pet.id;
        let damage = minion.damage;
        let immortal = pet.activation_sets.immortal_egg_minion;
        let Some(boss) = self.bosses.get_mut(&boss_id).filter(|boss| {
            boss.alive && egg_minion_can_attack_player(boss.hp, boss.max_hp, damage, immortal)
        }) else {
            return (Vec::new(), None);
        };
        let damage = boss.damage_after_immunity(damage.min(boss.hp));
        boss.hp = boss.hp.saturating_sub(damage);
        let recovered = boss.recover_broly_after_damage(damage, now_ms);
        let boss_max_hp = boss.max_hp;
        let died = boss.hp == 0;
        let damage = boss.reported_damage(damage);
        let boss_hp = boss.hp;
        let boss_name = boss.name.clone();
        let boss_position = boss.position;
        let phase_index = boss.phase_index;
        let companion_ids = died.then(|| boss.phase().companion_ids.clone());
        let end_chat = died
            .then(|| {
                boss.phase()
                    .end_chat
                    .first()
                    .map(|text| clean_boss_chat(text))
            })
            .flatten();
        if died {
            mark_boss_dead(boss, now_ms);
        }
        let recipients = self.recipients();
        let mut updates = vec![WorldUpdate {
            recipients: recipients.clone(),
            event: WorldEvent::EggMinionAttackedPlayer {
                owner_id: pet_id,
                target_id: PlayerId(i64::from(boss_id)),
                zone: self.key,
                damage,
                target_hp: boss_hp,
                combat_version: 0,
                session_id: 0,
                pet_master_id: None,
            },
        }];
        if recovered {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::BossVitalsChanged {
                    boss_id,
                    zone: self.key,
                    hp: boss_hp,
                    max_hp: boss_max_hp,
                },
            });
        }
        if died {
            updates.push(WorldUpdate {
                recipients: recipients.clone(),
                event: WorldEvent::EggMinionKilledBoss {
                    owner_id: master_id,
                    boss_id,
                    boss_name,
                    phase_index,
                    boss_position,
                    zone: self.key,
                },
            });
            if let Some(text) = end_chat {
                updates.push(WorldUpdate {
                    recipients: recipients.clone(),
                    event: WorldEvent::BossChat {
                        boss_id,
                        zone: self.key,
                        text,
                    },
                });
            }
            updates.extend(self.advance_ginyu_turn_on_death(boss_id, now_ms));
            updates.extend(self.advance_android_turn_on_death(boss_id, now_ms));
            updates.push(WorldUpdate {
                recipients,
                event: WorldEvent::BossLeft {
                    boss_id,
                    zone: self.key,
                },
            });
        }
        (updates, companion_ids)
    }

    fn pet_kaioken_vitals(
        &self,
        master_id: PlayerId,
        skill_template_id: SkillTemplateId,
    ) -> Vec<WorldUpdate> {
        if skill_template_id != SkillTemplateId(9) {
            return Vec::new();
        }
        let Some(pet) = self.pets.get(&master_id) else {
            return Vec::new();
        };
        vec![
            WorldUpdate {
                recipients: vec![master_id],
                event: WorldEvent::PetVitalsChanged {
                    master_id,
                    zone: self.key,
                    hp: pet.combat.hp,
                    combat_version: pet.combat_version,
                },
            },
            WorldUpdate {
                recipients: self.recipients(),
                event: WorldEvent::PlayerHpObserved {
                    player_id: pet.id,
                    zone: self.key,
                    hp: pet.combat.hp,
                    max_hp: pet.combat.max_hp,
                },
            },
        ]
    }

    pub(crate) fn add_map_item(
        &mut self,
        template: &nro_data::ItemTemplate,
        quantity: i32,
        position: Position,
        ownership: MapItemOwnership,
        options: Vec<ItemOption>,
        now_ms: u64,
    ) -> Result<MapItem, WorldError> {
        if quantity <= 0 {
            return Err(WorldError::InvalidItemQuantity);
        }
        Ok(self.insert_map_item(template, quantity, position, ownership, options, now_ms))
    }

    pub(crate) fn insert_map_item(
        &mut self,
        template: &nro_data::ItemTemplate,
        quantity: i32,
        position: Position,
        ownership: MapItemOwnership,
        options: Vec<ItemOption>,
        now_ms: u64,
    ) -> MapItem {
        const MAX_MAP_ITEM_ID: i32 = i16::MAX as i32;
        let mut chosen_id = self.next_item_id;
        for _ in 0..=MAX_MAP_ITEM_ID {
            let candidate = self.next_item_id;
            self.next_item_id = if self.next_item_id >= MAX_MAP_ITEM_ID {
                0
            } else {
                self.next_item_id + 1
            };
            if !self.items.iter().any(|item| item.id == candidate)
                && !self.reserved_item_ids.contains(&candidate)
            {
                chosen_id = candidate;
                break;
            }
        }
        let item = MapItem {
            id: chosen_id,
            template_id: template.id,
            template_name: template.name.clone(),
            item_type: template.item_type,
            quantity,
            position,
            owner: ownership.player_id,
            clan_id: ownership.clan_id,
            options,
            created_at_ms: now_ms,
        };
        self.items.insert(0, item.clone());
        item
    }
}

fn recover_boss_energy(
    boss: &mut WorldBoss,
    now_ms: u64,
    heal_percent: i64,
    zone: ZoneKey,
    recipients: &[PlayerId],
    updates: &mut Vec<WorldUpdate>,
) {
    let hp_recovered = (boss.max_hp.saturating_mul(heal_percent) / 100).max(1);
    boss.hp = boss.hp.saturating_add(hp_recovered).min(boss.max_hp);
    boss.last_attack_at_ms = now_ms;
    boss.record_selected_skill_use(now_ms);
    boss.attack_count = boss.attack_count.wrapping_add(1);
    let percent_hp = boss.hp.saturating_mul(100) / boss.max_hp.max(1);
    updates.push(WorldUpdate {
        recipients: recipients.to_vec(),
        event: WorldEvent::BossChat {
            boss_id: boss.id,
            zone,
            text: format!("Phục hồi năng lượng {}%", percent_hp),
        },
    });
    updates.push(WorldUpdate {
        recipients: recipients.to_vec(),
        event: WorldEvent::BossVitalsChanged {
            boss_id: boss.id,
            zone,
            hp: boss.hp,
            max_hp: boss.max_hp,
        },
    });
}

fn commit_pet_attack_skill(
    pet: &WorldPet,
    skill_index: usize,
    now_ms: u64,
    mana_cost: i64,
) -> Result<WorldPet, WorldError> {
    let mut committed = pet.clone();
    let skill = pet
        .skill_at(skill_index)
        .ok_or(WorldError::SkillNotSelected)?;
    let skill_template_id = skill.spec.template_id;
    if skill_template_id == SkillTemplateId(9) && !skill.is_resource_cost_exempt() {
        let percent = if pet.activation_sets.kaioken_hp_cost_percent > 0 {
            i64::from(pet.activation_sets.kaioken_hp_cost_percent)
        } else {
            10
        };
        let (_, remaining_hp) =
            java_kaioken_hp_after_use(&pet.combat, percent).map_err(WorldError::Combat)?;
        committed.combat.hp = remaining_hp;
        committed.combat_version = committed.combat_version.wrapping_add(1);
    }
    committed
        .skills
        .get_mut(skill_index)
        .and_then(Option::as_mut)
        .ok_or(WorldError::SkillNotSelected)?
        .commit_use(&mut committed.combat, now_ms, mana_cost)
        .map_err(WorldError::Combat)?;
    committed
        .invisibility
        .record_skill_attack(skill_template_id, now_ms);
    Ok(committed)
}

fn pet_attack_skill(
    pet: &mut WorldPet,
    target_position: Position,
    now_ms: u64,
    requested_skill: Option<usize>,
) -> Result<(usize, ActiveSkill, i64), WorldError> {
    let mut skill_index = requested_skill
        .unwrap_or_else(|| usize::from(!within_range(pet.position, target_position, 50)));
    if requested_skill.is_none() && skill_index == 1 && pet.skill_at(1).is_none() {
        skill_index = 0;
    }
    if requested_skill.is_none()
        && skill_index == 1
        && pet
            .skill_at(0)
            .is_some_and(ActiveSkill::is_resource_cost_exempt)
        && pet.skill_at(1).is_some_and(|skill| {
            matches!(
                skill.ensure_ready(&pet.combat, now_ms),
                Err(CombatError::InsufficientMana { .. })
            )
        })
    {
        skill_index = 0;
    }
    if !pet.select_skill_slot(skill_index) {
        return Err(WorldError::SkillNotSelected);
    }
    let skill = pet
        .skill_at(skill_index)
        .ok_or(WorldError::SkillNotSelected)?
        .clone();
    let skill_template_id = skill.spec.template_id;
    ensure_generic_attack_skill(&skill)?;
    let mana_cost = skill
        .ensure_ready(&pet.combat, now_ms)
        .map_err(WorldError::Combat)?;
    let range = if matches!(skill_template_id.0, 0 | 2 | 4 | 9 | 17) {
        50
    } else {
        java_skill_attack_range(skill_template_id).min(200)
    };
    if !within_range(pet.position, target_position, range) {
        return Err(WorldError::TargetOutOfRange);
    }
    Ok((skill_index, skill, mana_cost))
}

fn is_black_ball(template_id: ItemTemplateId) -> bool {
    (372..=378).contains(&template_id.0)
}

fn mob_respawn_update(
    mob: &mut MobState,
    zone: ZoneKey,
    recipients: &[PlayerId],
    elite_present: &mut bool,
    random: &mut JavaRandom,
) -> WorldUpdate {
    let mut reported_elite = 0;
    if !*elite_present {
        let becomes_elite =
            mob.template_id.0 > 18 && !is_java_big_boss(mob.template_id) && random.is_true(10, 100);
        mob.elite_level = i8::from(becomes_elite);
        reported_elite = mob.elite_level;
        mob.hp = if becomes_elite {
            elite_mob_hp(mob.max_hp)
        } else {
            mob.max_hp
        };
        *elite_present |= becomes_elite;
    }
    WorldUpdate {
        recipients: recipients.to_vec(),
        event: WorldEvent::MobRespawned {
            zone,
            mob_index: mob.index,
            template_id: mob.template_id,
            elite_level: reported_elite,
            hp: mob.hp,
        },
    }
}

fn mob_injury_damage(
    mob: &MobState,
    damage: i64,
    allow_one_shot: bool,
    aura_charm_active: bool,
) -> i64 {
    let mut applied = damage.min(mob.hp);
    if !allow_one_shot && !aura_charm_active && mob.hp == mob.max_hp && applied >= mob.hp {
        applied = mob.hp.saturating_sub(1);
    }
    if !allow_one_shot && matches!(mob.template_id.0, 0 | 103) {
        applied = applied.min(mob.max_hp / 10);
    }
    applied
}

fn refresh_mafuba_damage(
    seal: &mut MafubaSeal,
    caster_stats: &HashMap<PlayerId, MafubaCasterStats>,
) {
    if let Some(caster) = caster_stats.get(&seal.caster_id) {
        seal.damage = caster
            .max_hp
            .saturating_mul(i64::from(caster.point))
            .saturating_mul(if seal.type_item == 0 { 1 } else { 2 })
            / 100;
    }
}

fn mafuba_tick_damage(
    seal: &mut MafubaSeal,
    hp: i64,
    minimum_hp: i64,
    now_ms: u64,
    damage_blocked_until_ms: u64,
) -> i64 {
    if now_ms < seal.next_tick_ms {
        return 0;
    }
    let ticks = now_ms.saturating_sub(seal.next_tick_ms) / 500 + 1;
    let last_tick_ms = seal
        .next_tick_ms
        .saturating_add(ticks.saturating_sub(1).saturating_mul(500));
    seal.next_tick_ms = seal.next_tick_ms.saturating_add(ticks.saturating_mul(500));
    let ticks = if last_tick_ms < damage_blocked_until_ms {
        0
    } else {
        ticks.min(last_tick_ms.saturating_sub(damage_blocked_until_ms) / 500 + 1)
    };
    let ticks = i64::try_from(ticks).unwrap_or(i64::MAX);
    seal.damage
        .saturating_mul(ticks)
        .min(hp.saturating_sub(minimum_hp))
        .max(0)
}

fn is_namec_ball(template_id: ItemTemplateId) -> bool {
    (353..=360).contains(&template_id.0)
}

fn map_item_can_expire(map_id: MapId, item: &MapItem) -> bool {
    if is_namec_ball(item.template_id)
        || matches!(map_id.0, 21..=23)
        || matches!(item.template_id.0, 78 | 726)
    {
        return false;
    }
    !((53..=62).contains(&map_id.0) && (14..=20).contains(&item.template_id.0))
}
