use crate::boss_target::{ActorIdentity, BossTargetCache};
use crate::{
    PET_HOME_PATROL_INTERVAL_MS, PLAYER_ATTACKS_PER_STAMINA, SATELLITE_EFFECT_DURATION_MS,
    distance_squared, error::WorldError,
};
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, ClanId, CombatStats, Gender, ItemOption, ItemTemplateId,
    MapId, MobTemplateId, PetStatus, PlayerId, Position, SkillTemplateId, TechniqueBonuses,
    TechniqueCore, ZoneId,
};
use std::collections::{HashMap, HashSet};

pub const PK_NON: i8 = 0;
pub const PK_PVP: i8 = 3;
pub const PK_PVP_2: i8 = 4;
pub const PK_ALL: i8 = 5;

/// Transient Java-compatible rules used to decide whether a player target is
/// attackable. The lists are intentionally world-owned and are never persisted.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CombatTargeting {
    pub pk_type: i8,
    pub flag: i8,
    pub kill_target: Option<PlayerId>,
    pub temporary_enemies: HashSet<PlayerId>,
    pub pvp_opponents: HashSet<PlayerId>,
}

impl CombatTargeting {
    pub(crate) fn validate_pk_type(pk_type: i8) -> Result<(), WorldError> {
        if matches!(pk_type, PK_NON | PK_PVP | PK_PVP_2 | PK_ALL) {
            Ok(())
        } else {
            Err(WorldError::InvalidPkType(pk_type))
        }
    }

    pub(crate) fn validate_flag(flag: i8) -> Result<(), WorldError> {
        if (0..=11).contains(&flag) {
            Ok(())
        } else {
            Err(WorldError::InvalidFlag(flag))
        }
    }

    pub(crate) fn can_attack_player(
        &self,
        attacker_id: PlayerId,
        target_id: PlayerId,
        target: &Self,
    ) -> bool {
        self.pk_type == PK_ALL
            || target.pk_type == PK_ALL
            || self.kill_target == Some(target_id)
            || target.kill_target == Some(attacker_id)
            || (self.flag != 0
                && target.flag != 0
                && (self.flag == 8 || target.flag == 8 || self.flag != target.flag))
            || self.pvp_opponents.contains(&target_id)
            || target.pvp_opponents.contains(&attacker_id)
    }

    pub(crate) fn can_support_player(
        &self,
        caster_id: PlayerId,
        target_id: PlayerId,
        target: &Self,
    ) -> bool {
        if caster_id == target_id {
            return true;
        }
        if self.pk_type == PK_ALL || target.pk_type == PK_ALL {
            return false;
        }
        if self.kill_target == Some(target_id) || target.kill_target == Some(caster_id) {
            return false;
        }
        if self.pvp_opponents.contains(&target_id) || target.pvp_opponents.contains(&caster_id) {
            return false;
        }
        if self.flag != 0 {
            if target.flag != 0 && (self.flag == 8 || target.flag == 8 || self.flag != target.flag)
            {
                return false;
            }
        } else if target.flag != 0 {
            return false;
        }
        true
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlayerCombatEffects(u16);

impl PlayerCombatEffects {
    const STRENGTH: u16 = 1 << 0;
    const ARMOR: u16 = 1 << 1;
    const HEROIC: u16 = 1 << 2;
    const IMMORTALITY: u16 = 1 << 3;
    const ENDURANCE: u16 = 1 << 4;
    const CELL_ARMOR: u16 = 1 << 5;
    const SUPER_CELL_ARMOR: u16 = 1 << 6;
    const COMMESON: u16 = 1 << 7;
    const MASK: u16 = 1 << 8;
    const CRITICAL_MEAL: u16 = 1 << 9;
    const RICE_COOKER: u16 = 1 << 10;
    const WEARING_INVISIBILITY: u16 = 1 << 11;
    const AURA: u16 = 1 << 12;

    #[must_use]
    pub const fn strength(self) -> bool {
        self.0 & Self::STRENGTH != 0
    }

    #[must_use]
    pub const fn armor(self) -> bool {
        self.0 & Self::ARMOR != 0
    }

    #[must_use]
    pub const fn heroic(self) -> bool {
        self.0 & Self::HEROIC != 0
    }

    #[must_use]
    pub const fn immortality(self) -> bool {
        self.0 & Self::IMMORTALITY != 0
    }

    #[must_use]
    pub const fn endurance(self) -> bool {
        self.0 & Self::ENDURANCE != 0
    }

    #[must_use]
    pub const fn cell_armor_reduction_percent(self) -> i64 {
        if self.0 & Self::SUPER_CELL_ARMOR != 0 {
            60
        } else if self.0 & Self::CELL_ARMOR != 0 {
            50
        } else {
            0
        }
    }

    #[must_use]
    pub const fn commeson(self) -> bool {
        self.0 & Self::COMMESON != 0
    }

    #[must_use]
    pub const fn mask(self) -> bool {
        self.0 & Self::MASK != 0
    }

    #[must_use]
    pub const fn critical_meal(self) -> bool {
        self.0 & Self::CRITICAL_MEAL != 0
    }

    #[must_use]
    pub const fn rice_cooker(self) -> bool {
        self.0 & Self::RICE_COOKER != 0
    }

    #[must_use]
    pub const fn wearing_invisibility(self) -> bool {
        self.0 & Self::WEARING_INVISIBILITY != 0
    }

    #[must_use]
    pub const fn aura(self) -> bool {
        self.0 & Self::AURA != 0
    }

    #[must_use]
    pub const fn with_aura(self, active: bool) -> Self {
        self.with_flag(Self::AURA, active)
    }

    #[must_use]
    pub const fn with_strength(self, active: bool) -> Self {
        self.with_flag(Self::STRENGTH, active)
    }

    #[must_use]
    pub const fn with_armor(self, active: bool) -> Self {
        self.with_flag(Self::ARMOR, active)
    }

    #[must_use]
    pub const fn with_heroic(self, active: bool) -> Self {
        self.with_flag(Self::HEROIC, active)
    }

    #[must_use]
    pub const fn with_immortality(self, active: bool) -> Self {
        self.with_flag(Self::IMMORTALITY, active)
    }

    #[must_use]
    pub const fn with_endurance(self, active: bool) -> Self {
        self.with_flag(Self::ENDURANCE, active)
    }

    #[must_use]
    pub const fn with_cell_armor(self, active: bool, super_active: bool) -> Self {
        self.with_flag(Self::CELL_ARMOR, active)
            .with_flag(Self::SUPER_CELL_ARMOR, super_active)
    }

    #[must_use]
    pub const fn with_commeson(self, active: bool) -> Self {
        self.with_flag(Self::COMMESON, active)
    }

    #[must_use]
    pub const fn with_mask(self, active: bool) -> Self {
        self.with_flag(Self::MASK, active)
    }

    #[must_use]
    pub const fn with_critical_meal(self, active: bool) -> Self {
        self.with_flag(Self::CRITICAL_MEAL, active)
    }

    #[must_use]
    pub const fn with_rice_cooker(self, active: bool) -> Self {
        self.with_flag(Self::RICE_COOKER, active)
    }

    #[must_use]
    pub const fn with_wearing_invisibility(self, active: bool) -> Self {
        self.with_flag(Self::WEARING_INVISIBILITY, active)
    }

    const fn with_flag(mut self, flag: u16, active: bool) -> Self {
        if active {
            self.0 |= flag;
        } else {
            self.0 &= !flag;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ZoneKey {
    pub map_id: MapId,
    pub zone_id: ZoneId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PetActorContext {
    pub identity: ActorIdentity,
    pub departure: Option<crate::PetDepartureAuthorization>,
    pub session_id: u64,
    pub zone: ZoneKey,
    pub sequence: u64,
    pub presence: PetPresenceContext,
}

impl PetActorContext {
    #[must_use]
    pub fn for_encoding(zone: ZoneKey) -> Self {
        Self {
            identity: ActorIdentity::default(),
            departure: None,
            session_id: 0,
            zone,
            sequence: 0,
            presence: PetPresenceContext::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PetPresenceContext {
    pub sequence: u64,
    pub zone: Option<ZoneKey>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldEggMinion {
    pub template_id: i16,
    pub hp: i64,
    pub max_hp: i64,
    pub damage: i64,
    pub expires_at_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldSkillTarget {
    Player(PlayerId),
    Pet(PlayerId),
    Boss(i32),
    Mob(i16),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct HoldingState {
    pub(crate) active: bool,
    pub(crate) started_at_ms: u64,
    pub(crate) duration_ms: u64,
    pub(crate) target: Option<WorldSkillTarget>,
}

impl HoldingState {
    pub(crate) fn deadline_ms(&self) -> u64 {
        self.started_at_ms.saturating_add(self.duration_ms)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PendingMafuba {
    pub(crate) finish_at_ms: u64,
    pub(crate) direction: i8,
    pub(crate) targets: Vec<WorldSkillTarget>,
    pub(crate) damage: i64,
    pub(crate) skill_id: i16,
    pub(crate) type_item: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MafubaCasterStats {
    pub(crate) max_hp: i64,
    pub(crate) point: u8,
    pub(crate) type_item: u8,
    pub(crate) revive_protection_until_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MafubaSeal {
    pub(crate) until_ms: u64,
    pub(crate) next_tick_ms: u64,
    pub(crate) damage: i64,
    pub(crate) caster_id: PlayerId,
    pub(crate) skill_id: i16,
    pub(crate) type_item: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct InvisibilityState {
    pub(crate) active: bool,
    pub(crate) last_attack_at_ms: u64,
    pub(crate) last_boss_hit_at_ms: u64,
}

impl InvisibilityState {
    pub(crate) fn update(&mut self, wearing: bool, now_ms: u64) {
        self.active = wearing
            && now_ms.saturating_sub(self.last_attack_at_ms) > 5_000
            && now_ms.saturating_sub(self.last_boss_hit_at_ms) > 5_000;
    }

    pub(crate) fn record_skill_attack(&mut self, template_id: SkillTemplateId, now_ms: u64) {
        if matches!(template_id.0, 0..=5 | 9..=11 | 17 | 20) {
            self.last_attack_at_ms = now_ms;
        }
    }

    pub(crate) fn record_boss_hit(&mut self, now_ms: u64) {
        self.active = false;
        self.last_boss_hit_at_ms = now_ms;
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldPlayer {
    pub(crate) identity: ActorIdentity,
    pub(crate) publication_source: crate::player_publication::PlayerPublicationSource,
    pub(crate) combat_observation_scope: crate::combat_observation::CombatObservationScopeSource,
    pub(crate) holding_mabu: bool,
    pub(crate) held_by_mabu: bool,
    pub id: PlayerId,
    pub name: String,
    pub gender: Gender,
    pub clan_id: Option<ClanId>,
    pub position: Position,
    pub combat: CombatStats,
    pub targeting: CombatTargeting,
    pub effects: PlayerCombatEffects,
    pub(crate) invisibility: InvisibilityState,
    pub stamina: i16,
    pub technique: TechniqueBonuses,
    pub technique_core: TechniqueCore,
    pub activation_sets: ActivationSetBonuses,
    pub skills: HashMap<SkillTemplateId, ActiveSkill>,
    pub selected_skill: Option<SkillTemplateId>,
    retained_selected_skill: Option<ActiveSkill>,
    pub(crate) holding: HoldingState,
    pub(crate) last_skill_use: Option<crate::PlayerSkillUseCommit>,
    pub last_revived_at_ms: Option<u64>,
    pub(crate) critical_after_teleport: bool,
    pub(crate) next_intrinsic_attack_percent: i16,
    pub(crate) attacks_since_stamina_loss: u16,
    pub(crate) prepare_laser_at_ms: Option<u64>,
    pub(crate) prepare_qckk_at_ms: Option<u64>,
    pub combat_version: u64,
    pub session_id: u64,
    pub(crate) owner_pet_updates_active: bool,
    pub(crate) blinded_until_ms: Option<u64>,
    pub(crate) teleport_blinded_until_ms: Option<u64>,
    pub(crate) sleep_until_ms: Option<u64>,
    pub(crate) sleep_caster_id: Option<PlayerId>,
    pub(crate) held_until_ms: Option<u64>,
    pub(crate) held_by: Option<PlayerId>,
    pub(crate) chocolate_until_ms: Option<u64>,
    pub(crate) mafuba_seal: Option<MafubaSeal>,
    pub(crate) pending_mafuba: Option<PendingMafuba>,
    pub(crate) mafuba_type_item: u8,
    pub(crate) whistle_until_ms: Option<u64>,
    pub(crate) whistle_percent: u16,
    pub(crate) whistle_base_max_hp: Option<i64>,
    pub(crate) shield_until_ms: Option<u64>,
    pub(crate) shield_visual_active: bool,
    pub(crate) monkey_prepare_until_ms: Option<u64>,
    pub(crate) monkey_until_ms: Option<u64>,
    pub(crate) monkey_level: u8,
    pub(crate) monkey_head: Option<i16>,
    pub(crate) monkey_base_max_hp: Option<i64>,
    pub(crate) monkey_base_attack: Option<i64>,
    pub original_head: Option<i16>,
    pub original_body: Option<i16>,
    pub original_leg: Option<i16>,
    pub(crate) prepare_bomb_at_ms: Option<u64>,
    pub(crate) prepare_special_skill_at_ms: Option<u64>,
    pub(crate) special_skill_template_id: Option<SkillTemplateId>,
    pub(crate) special_skill_dir: Option<i8>,
    pub(crate) special_skill_target: Option<Position>,
    pub(crate) special_skill_type_item: u8,
    pub(crate) egg_minion: Option<WorldEggMinion>,
    satellite_hp_until_ms: u64,
    satellite_mp_until_ms: u64,
    satellite_intelligent_until_ms: u64,
    satellite_defend_until_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PetRecharge {
    pub skill_id: i16,
    pub point: u8,
    pub last_tick_at_ms: u64,
    pub ticks_completed: u8,
    pub stop_after_ticks: u8,
}

/// Live disciple entity owned by a player. It is kept separate from the
/// player-capacity map so a disciple never consumes a normal player slot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldPet {
    pub(crate) identity: ActorIdentity,
    pub(crate) point_recovery: Option<crate::point_recovery::PetPointRecovery>,
    pub(crate) owner_session_id: u64,
    pub(crate) holding_mabu: bool,
    pub(crate) held_by_mabu: bool,
    pub id: PlayerId,
    pub master_id: PlayerId,
    pub position: Position,
    pub combat: CombatStats,
    pub name: String,
    pub gender: i8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub level: u8,
    pub aura: i16,
    pub spaceship_model: i8,
    pub status: PetStatus,
    pub targeting: CombatTargeting,
    pub skills: Vec<Option<ActiveSkill>>,
    pub selected_skill: Option<PetSkillSelection>,
    pub disciple_charm_active: bool,
    pub wearing_invisibility: bool,
    pub(crate) invisibility: InvisibilityState,
    pub activation_sets: ActivationSetBonuses,
    pub combat_version: u64,
    pub(crate) last_die_at_ms: u64,
    pub equipment_effects: crate::PetEquipmentEffects,
    pub(crate) last_revived_at_ms: Option<u64>,
    pub(crate) last_ki_chat_at_ms: Option<u64>,
    pub(crate) just_revived: bool,
    pub(crate) blinded_until_ms: Option<u64>,
    pub(crate) teleport_blinded_until_ms: Option<u64>,
    pub(crate) sleep_until_ms: Option<u64>,
    pub(crate) sleep_caster_id: Option<PlayerId>,
    pub(crate) held_until_ms: Option<u64>,
    pub(crate) held_by: Option<PlayerId>,
    pub(crate) chocolate_until_ms: Option<u64>,
    pub(crate) mafuba_seal: Option<MafubaSeal>,
    pub(crate) whistle_until_ms: Option<u64>,
    pub(crate) whistle_percent: u16,
    pub(crate) whistle_base_max_hp: Option<i64>,
    pub(crate) shield_until_ms: Option<u64>,
    pub(crate) recharge: Option<PetRecharge>,
    pub(crate) monkey_prepare_until_ms: Option<u64>,
    pub(crate) monkey_until_ms: Option<u64>,
    pub(crate) monkey_level: u8,
    pub(crate) monkey_head: Option<i16>,
    pub(crate) monkey_base_max_hp: Option<i64>,
    pub(crate) monkey_base_attack: Option<i64>,
    pub(crate) egg_minion: Option<WorldEggMinion>,
    pub(crate) home_map_id: MapId,
    pub(crate) go_home_at_ms: Option<u64>,
    pub(crate) last_home_move_at_ms: Option<u64>,
    pub(crate) home_direction: i8,
    pub(crate) idle: bool,
    pub(crate) last_idle_move_at_ms: u64,
    pub(crate) idle_move_interval_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldPetSync {
    pub combat: CombatStats,
    pub name: String,
    pub gender: i8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub level: u8,
    pub aura: i16,
    pub skills: Vec<Option<ActiveSkill>>,
    pub selected_skill: Option<PetSkillSelection>,
    pub disciple_charm_active: bool,
    pub wearing_invisibility: bool,
    pub activation_sets: ActivationSetBonuses,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PetSkillSelection {
    pub slot: usize,
    pub skill_id: i16,
}

/// Non-combat companion created by Java item type 21. It is a player-shaped
/// entity but does not consume player capacity or participate in combat.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldCompanion {
    pub id: PlayerId,
    pub master_id: PlayerId,
    pub position: Position,
    pub name: String,
    pub gender: i8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub level: u8,
    pub hp: i64,
    pub max_hp: i64,
    pub pk_type: i8,
    pub flag: i8,
}

impl WorldCompanion {
    pub fn new(
        id: PlayerId,
        master_id: PlayerId,
        position: Position,
        gender: i8,
        head: i16,
        body: i16,
        leg: i16,
    ) -> Result<Self, WorldError> {
        if id.0 >= 0 || id == master_id {
            return Err(WorldError::CompanionUnavailable);
        }
        Ok(Self {
            id,
            master_id,
            position,
            name: "$".to_owned(),
            gender,
            head,
            body,
            leg,
            level: 0,
            hp: 500_000,
            max_hp: 500_000,
            pk_type: 0,
            flag: 0,
        })
    }

    pub(crate) fn place_near_master(&mut self, master_position: Position, distance: i16) {
        self.position = Position {
            x: master_position.x.saturating_sub(distance),
            y: master_position.y,
        };
    }

    pub(crate) fn follow_master(&mut self, master_position: Position) -> bool {
        if distance_squared(self.position, master_position) < 2_500 {
            return false;
        }
        let offset = if self.position.x <= master_position.x {
            -50
        } else {
            50
        };
        self.position = Position {
            x: master_position.x.saturating_add(offset),
            y: master_position.y,
        };
        true
    }
}

pub(crate) const fn mafuba_outfit(type_item: u8) -> [i16; 3] {
    match type_item {
        0 => [1221, 1222, 1223],
        2 => [1218, 1219, 1220],
        _ => [-1, -1, -1],
    }
}

fn transformation_parts(
    original: [i16; 3],
    seal: Option<MafubaSeal>,
    monkey: Option<(u64, i16)>,
    chocolate_until_ms: Option<u64>,
    now_ms: u64,
) -> [i16; 3] {
    if let Some(seal) = seal.filter(|seal| now_ms < seal.until_ms) {
        mafuba_outfit(seal.type_item)
    } else if let Some((_, head)) = monkey.filter(|(until, _)| now_ms <= *until) {
        [head, 193, 194]
    } else if chocolate_until_ms.is_some_and(|until| now_ms <= until) {
        [412, 413, 414]
    } else {
        original
    }
}

fn transformation_event(
    player_id: PlayerId,
    zone: ZoneKey,
    [head, body, leg]: [i16; 3],
    monkey: bool,
) -> crate::WorldEvent {
    if monkey {
        crate::WorldEvent::MonkeyAppearanceObserved {
            player_id,
            zone,
            head,
            body,
            leg,
        }
    } else {
        crate::WorldEvent::CharacterAppearanceChanged {
            player_id,
            zone,
            head,
            body,
            leg,
        }
    }
}

impl WorldPet {
    pub(crate) fn record_death(&mut self, now_ms: u64) {
        self.combat.hp = 0;
        self.combat.mp = 0;
        self.targeting.pk_type = 0;
        self.record_death_clock(now_ms);
    }

    fn record_death_clock(&mut self, now_ms: u64) {
        self.last_die_at_ms = now_ms;
        self.just_revived = false;
    }

    pub(crate) fn is_monkey(&self, now_ms: u64) -> bool {
        self.monkey_until_ms.is_some_and(|until| now_ms <= until)
    }

    pub(crate) fn transformation_parts(&self, now_ms: u64) -> [i16; 3] {
        transformation_parts(
            [self.head, self.body, self.leg],
            self.mafuba_seal,
            self.monkey_until_ms.zip(self.monkey_head),
            self.chocolate_until_ms,
            now_ms,
        )
    }

    pub(crate) fn transformation_event(&self, zone: ZoneKey, now_ms: u64) -> crate::WorldEvent {
        transformation_event(
            self.id,
            zone,
            self.transformation_parts(now_ms),
            self.is_monkey(now_ms),
        )
    }

    pub(crate) fn blind_until_ms(&self) -> Option<u64> {
        self.blinded_until_ms.max(self.teleport_blinded_until_ms)
    }

    pub fn new(
        master_id: PlayerId,
        home_map_id: MapId,
        position: Position,
        status: PetStatus,
        sync: WorldPetSync,
    ) -> Result<Self, WorldError> {
        sync.combat.validate().map_err(WorldError::Combat)?;
        if !status.is_world_present() || sync.name.is_empty() {
            return Err(WorldError::PetUnavailable);
        }
        let selected_skill = sync.selected_skill;
        Ok(Self {
            identity: ActorIdentity::default(),
            owner_session_id: 0,
            point_recovery: None,
            holding_mabu: false,
            held_by_mabu: false,
            id: PlayerId(master_id.0.saturating_neg()),
            master_id,
            position,
            combat: sync.combat,
            name: sync.name,
            gender: sync.gender,
            head: sync.head,
            body: sync.body,
            leg: sync.leg,
            level: sync.level,
            aura: sync.aura,
            spaceship_model: -1,
            status,
            targeting: CombatTargeting::default(),
            skills: sync.skills,
            selected_skill,
            disciple_charm_active: sync.disciple_charm_active,
            wearing_invisibility: sync.wearing_invisibility,
            invisibility: InvisibilityState::default(),
            activation_sets: sync.activation_sets,
            combat_version: 1,
            last_die_at_ms: 0,
            equipment_effects: crate::PetEquipmentEffects::default(),
            last_revived_at_ms: None,
            last_ki_chat_at_ms: None,
            just_revived: false,
            blinded_until_ms: None,
            teleport_blinded_until_ms: None,
            sleep_until_ms: None,
            sleep_caster_id: None,
            held_until_ms: None,
            held_by: None,
            chocolate_until_ms: None,
            mafuba_seal: None,
            whistle_until_ms: None,
            whistle_percent: 0,
            whistle_base_max_hp: None,
            shield_until_ms: None,
            recharge: None,
            monkey_prepare_until_ms: None,
            monkey_until_ms: None,
            monkey_level: 0,
            monkey_head: None,
            monkey_base_max_hp: None,
            monkey_base_attack: None,
            egg_minion: None,
            home_map_id,
            go_home_at_ms: None,
            last_home_move_at_ms: None,
            home_direction: -1,
            idle: false,
            last_idle_move_at_ms: 0,
            idle_move_interval_ms: 0,
        })
    }

    #[must_use]
    pub fn actor_identity(&self) -> ActorIdentity {
        self.identity.clone()
    }

    #[must_use]
    pub fn with_actor_identity(mut self, identity: ActorIdentity) -> Self {
        if self.identity != identity {
            self.point_recovery = None;
        }
        self.identity = identity;
        self
    }

    pub(crate) fn actor_context(&self, zone: ZoneKey) -> PetActorContext {
        PetActorContext {
            identity: self.identity.clone(),
            session_id: self.owner_session_id,
            zone,
            sequence: 0,
            departure: None,
            presence: PetPresenceContext::default(),
        }
    }

    #[must_use]
    pub fn sync_state(&self) -> WorldPetSync {
        WorldPetSync {
            combat: self.combat.clone(),
            name: self.name.clone(),
            gender: self.gender,
            head: self.head,
            body: self.body,
            leg: self.leg,
            level: self.level,
            aura: self.aura,
            skills: self.skills.clone(),
            selected_skill: self.selected_skill,
            disciple_charm_active: self.disciple_charm_active,
            wearing_invisibility: self.wearing_invisibility,
            activation_sets: self.activation_sets,
        }
    }

    pub(crate) fn sync_from(&mut self, sync: WorldPetSync, now_ms: u64) -> Result<(), WorldError> {
        sync.combat.validate().map_err(WorldError::Combat)?;
        let previous_hp = self.combat.hp;
        let previous_max_hp = self.combat.max_hp;
        let previous_attack = self.combat.attack;
        let keep_monkey = sync.combat.alive()
            && sync
                .skills
                .get(3)
                .and_then(Option::as_ref)
                .is_some_and(|skill| skill.spec.template_id == SkillTemplateId(13));
        self.combat = sync.combat;
        if previous_hp > 0 && !self.combat.alive() {
            self.record_death_clock(now_ms);
        }
        if !self.combat.alive() {
            self.shield_until_ms = None;
            self.recharge = None;
        }
        if !self.combat.alive()
            || sync
                .skills
                .get(3)
                .and_then(Option::as_ref)
                .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(12))
        {
            self.egg_minion = None;
        }
        if !keep_monkey {
            self.monkey_prepare_until_ms = None;
            self.monkey_until_ms = None;
            self.monkey_level = 0;
            self.monkey_head = None;
            self.monkey_base_max_hp = None;
            self.monkey_base_attack = None;
        } else if self.monkey_until_ms.is_some() {
            let base_hp = if self.combat.max_hp == previous_max_hp {
                self.monkey_base_max_hp.unwrap_or(self.combat.max_hp)
            } else {
                self.combat.max_hp
            };
            let base_attack = if self.combat.attack == previous_attack {
                self.monkey_base_attack.unwrap_or(self.combat.attack)
            } else {
                self.combat.attack
            };
            self.monkey_base_max_hp = Some(base_hp);
            self.monkey_base_attack = Some(base_attack);
            self.combat.max_hp =
                crate::add_combat_percent(base_hp, i64::from(self.monkey_level) * 10 + 30);
            self.combat.attack =
                crate::add_combat_percent(base_attack, i64::from(self.monkey_level) + 3);
            self.combat.hp = previous_hp.max(self.combat.hp).min(self.combat.max_hp);
        }
        if self.combat.alive() && self.whistle_until_ms.is_some() && self.whistle_percent != 0 {
            let base = self.combat.max_hp;
            self.whistle_base_max_hp = Some(base);
            self.combat.max_hp =
                base.saturating_add(base.saturating_mul(i64::from(self.whistle_percent)) / 100);
            self.combat.hp = previous_hp.max(self.combat.hp).min(self.combat.max_hp);
        }
        self.name = sync.name;
        self.gender = sync.gender;
        self.head = sync.head;
        self.body = sync.body;
        self.leg = sync.leg;
        self.level = sync.level;
        self.aura = sync.aura;
        self.sync_skills(sync.skills);
        if self
            .skill_at(2)
            .is_none_or(|skill| skill.spec.template_id != SkillTemplateId(8))
        {
            self.recharge = None;
        }
        self.disciple_charm_active = sync.disciple_charm_active;
        self.wearing_invisibility = sync.wearing_invisibility;
        self.activation_sets = sync.activation_sets;
        Ok(())
    }

    #[must_use]
    pub fn skill_at(&self, slot: usize) -> Option<&ActiveSkill> {
        self.skills.get(slot)?.as_ref()
    }

    #[must_use]
    pub const fn is_invisible(&self) -> bool {
        self.invisibility.active
    }

    pub fn select_skill_slot(&mut self, slot: usize) -> bool {
        if slot >= self.skills.len() {
            return false;
        }
        self.selected_skill = Some(PetSkillSelection {
            slot,
            skill_id: self.skill_at(slot).map_or(-1, |skill| skill.spec.skill_id),
        });
        true
    }

    #[must_use]
    pub fn selected_skill_id(&self) -> Option<i16> {
        self.selected_skill.map(|selection| selection.skill_id)
    }

    #[must_use]
    pub fn selected_skill_slot(&self) -> Option<usize> {
        self.selected_skill.map(|selection| selection.slot)
    }

    pub(crate) fn sync_skills(&mut self, mut skills: Vec<Option<ActiveSkill>>) {
        for (slot, incoming) in skills.iter_mut().enumerate() {
            if let Some(incoming) = incoming
                && let Some(current) = self.skills.get(slot).and_then(Option::as_ref)
                && incoming.spec.skill_id == current.spec.skill_id
            {
                incoming.last_used_at_ms = incoming.last_used_at_ms.max(current.last_used_at_ms);
            }
        }
        self.skills = skills;
    }

    pub(crate) fn move_near_master(&mut self, master_position: Position) -> bool {
        let dx = i32::from(self.position.x) - i32::from(master_position.x);
        let x = if dx < 0 {
            master_position.x.saturating_sub(50)
        } else {
            master_position.x.saturating_add(50)
        };
        let next = Position {
            x: x.max(0),
            y: master_position.y,
        };
        if next == self.position {
            return false;
        }
        self.position = next;
        true
    }

    pub(crate) fn move_idle_for_owner(
        &mut self,
        master_position: Position,
        now_ms: u64,
        random: &mut crate::JavaRandom,
    ) -> bool {
        if matches!(
            self.status,
            PetStatus::GoHome | PetStatus::Fusion | PetStatus::Htvv
        ) || !self.idle
            || now_ms.saturating_sub(self.last_idle_move_at_ms) <= self.idle_move_interval_ms
        {
            return false;
        }
        self.position = Position {
            x: if self.position.x <= master_position.x {
                master_position.x.saturating_add(50)
            } else {
                master_position.x.saturating_sub(50)
            },
            y: master_position.y,
        };
        self.last_idle_move_at_ms = now_ms;
        self.idle_move_interval_ms =
            5_000 + u64::try_from(random.next_int(3_001).unwrap_or_default()).unwrap_or_default();
        self.idle = false;
        true
    }

    pub(crate) fn home_patrol_due(&self, now_ms: u64) -> bool {
        self.go_home_at_ms.is_none()
            && self.status == PetStatus::GoHome
            && self
                .last_home_move_at_ms
                .is_none_or(|last| now_ms.saturating_sub(last) > PET_HOME_PATROL_INTERVAL_MS)
    }

    pub(crate) fn move_at_home(&mut self, map_id: MapId, now_ms: u64) -> bool {
        let (first_x, second_x) = match map_id.0 {
            21 | 23 => (250, 200),
            22 => (500, 452),
            _ => return false,
        };
        let x = if self.home_direction == -1 {
            self.home_direction = 1;
            first_x
        } else {
            self.home_direction = -1;
            second_x
        };
        self.position = Position { x, y: 336 };
        self.last_home_move_at_ms = Some(now_ms);
        true
    }
}

impl WorldPlayer {
    pub(crate) fn actor_context(&self, zone: ZoneKey) -> crate::PlayerActorContext {
        crate::PlayerActorContext {
            identity: self.identity.clone(),
            session_id: self.session_id,
            zone,
            sequence: 0,
            presence: crate::PlayerPresenceContext::default(),
            publication: None,
            source: self.publication_source.clone(),
            scope_source: self.combat_observation_scope.clone(),
        }
    }

    #[must_use]
    pub const fn is_invisible(&self) -> bool {
        self.invisibility.active
    }

    pub(crate) fn transformation_parts(&self, now_ms: u64) -> [i16; 3] {
        transformation_parts(
            [
                self.original_head.unwrap_or(0),
                self.original_body.unwrap_or(0),
                self.original_leg.unwrap_or(0),
            ],
            self.mafuba_seal,
            self.monkey_until_ms.zip(self.monkey_head),
            self.chocolate_until_ms,
            now_ms,
        )
    }

    pub(crate) fn transformation_event(&self, zone: ZoneKey, now_ms: u64) -> crate::WorldEvent {
        transformation_event(
            self.id,
            zone,
            self.transformation_parts(now_ms),
            self.is_monkey(now_ms),
        )
    }

    pub(crate) fn blind_until_ms(&self) -> Option<u64> {
        self.blinded_until_ms.max(self.teleport_blinded_until_ms)
    }

    #[must_use]
    pub fn new(id: PlayerId, position: Position, combat: CombatStats) -> Self {
        Self {
            identity: ActorIdentity::default(),
            publication_source: crate::player_publication::PlayerPublicationSource::default(),
            combat_observation_scope:
                crate::combat_observation::CombatObservationScopeSource::default(),
            holding_mabu: false,
            held_by_mabu: false,
            id,
            name: String::new(),
            gender: Gender::Earth,
            clan_id: None,
            position,
            combat,
            targeting: CombatTargeting::default(),
            effects: PlayerCombatEffects::default(),
            invisibility: InvisibilityState::default(),
            stamina: 1_000,
            technique: TechniqueBonuses::default(),
            technique_core: TechniqueCore::None,
            activation_sets: ActivationSetBonuses::default(),
            skills: HashMap::new(),
            selected_skill: None,
            retained_selected_skill: None,
            holding: HoldingState::default(),
            last_skill_use: None,
            last_revived_at_ms: None,
            critical_after_teleport: false,
            next_intrinsic_attack_percent: 0,
            attacks_since_stamina_loss: 0,
            prepare_laser_at_ms: None,
            prepare_qckk_at_ms: None,
            combat_version: 1,
            session_id: 0,
            owner_pet_updates_active: false,
            blinded_until_ms: None,
            teleport_blinded_until_ms: None,
            sleep_until_ms: None,
            sleep_caster_id: None,
            held_until_ms: None,
            held_by: None,
            chocolate_until_ms: None,
            mafuba_seal: None,
            pending_mafuba: None,
            mafuba_type_item: 0,
            whistle_until_ms: None,
            whistle_percent: 0,
            whistle_base_max_hp: None,
            shield_until_ms: None,
            shield_visual_active: false,
            monkey_prepare_until_ms: None,
            monkey_until_ms: None,
            monkey_level: 0,
            monkey_head: None,
            monkey_base_max_hp: None,
            monkey_base_attack: None,
            original_head: None,
            original_body: None,
            original_leg: None,
            prepare_bomb_at_ms: None,
            prepare_special_skill_at_ms: None,
            special_skill_template_id: None,
            special_skill_dir: None,
            special_skill_target: None,
            special_skill_type_item: 0,
            egg_minion: None,
            satellite_hp_until_ms: 0,
            satellite_mp_until_ms: 0,
            satellite_intelligent_until_ms: 0,
            satellite_defend_until_ms: 0,
        }
    }

    pub(crate) fn satellite_intelligent_active(&self, now_ms: u64) -> bool {
        self.satellite_intelligent_until_ms > now_ms
    }

    pub(crate) fn satellite_defend_active(&self, now_ms: u64) -> bool {
        self.satellite_defend_until_ms > now_ms
    }

    #[must_use]
    pub fn with_status_effects(
        mut self,
        blinded_until_ms: Option<u64>,
        sleep_until_ms: Option<u64>,
        sleep_caster_id: Option<PlayerId>,
    ) -> Self {
        self.blinded_until_ms = blinded_until_ms;
        self.sleep_until_ms = sleep_until_ms;
        self.sleep_caster_id = sleep_caster_id;
        self
    }

    #[must_use]
    pub fn blinded_until_ms(&self) -> Option<u64> {
        self.blinded_until_ms
    }

    #[must_use]
    pub fn sleep_until_ms(&self) -> Option<u64> {
        self.sleep_until_ms
    }

    #[must_use]
    pub fn with_teleport_blind(mut self, until_ms: Option<u64>) -> Self {
        self.teleport_blinded_until_ms = until_ms;
        self
    }

    #[must_use]
    pub fn is_monkey(&self, now_ms: u64) -> bool {
        self.monkey_until_ms.is_some_and(|until| now_ms <= until)
    }

    #[must_use]
    pub fn egg_minion(&self) -> Option<&WorldEggMinion> {
        self.egg_minion.as_ref()
    }

    pub(crate) fn is_blinded(&self, now_ms: u64) -> bool {
        self.monkey_prepare_until_ms.is_some()
            || self.blind_until_ms().is_some_and(|until| now_ms <= until)
            || self.sleep_until_ms.is_some_and(|until| now_ms <= until)
            || self.held_until_ms.is_some_and(|until| now_ms <= until)
            || self.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms)
    }

    pub(crate) fn shield_active(&self, now_ms: u64) -> bool {
        self.shield_until_ms.is_some_and(|until| now_ms <= until)
    }

    pub(crate) fn refresh_satellite_effect(
        &mut self,
        template_id: ItemTemplateId,
        now_ms: u64,
    ) -> (i64, i64) {
        let until_ms = now_ms.saturating_add(SATELLITE_EFFECT_DURATION_MS);
        match template_id.0 {
            342 if self.satellite_mp_until_ms <= now_ms => {
                self.satellite_mp_until_ms = until_ms;
                let before = self.combat.mp;
                self.combat.mp = self
                    .combat
                    .mp
                    .saturating_add(self.combat.max_mp / 10)
                    .min(self.combat.max_mp);
                (0, self.combat.mp.saturating_sub(before))
            }
            343 if self.satellite_intelligent_until_ms <= now_ms => {
                self.satellite_intelligent_until_ms = until_ms;
                (0, 0)
            }
            344 if self.satellite_defend_until_ms <= now_ms => {
                self.satellite_defend_until_ms = until_ms;
                (0, 0)
            }
            345 if self.satellite_hp_until_ms <= now_ms => {
                self.satellite_hp_until_ms = until_ms;
                let before = self.combat.hp;
                self.combat.hp = self
                    .combat
                    .hp
                    .saturating_add(self.combat.max_hp / 10)
                    .min(self.combat.max_hp);
                (self.combat.hp.saturating_sub(before), 0)
            }
            _ => (0, 0),
        }
    }

    pub fn learn_skill(&mut self, skill: ActiveSkill) {
        let template_id = skill.spec.template_id;
        if self.selected_skill == Some(template_id)
            && self
                .retained_selected_skill
                .as_ref()
                .is_none_or(|selected| selected.spec.template_id != template_id)
        {
            self.retained_selected_skill = self.skills.get(&template_id).cloned();
        }
        self.skills.insert(skill.spec.template_id, skill);
    }

    pub(crate) fn bind_selected_skill(&mut self, template_id: SkillTemplateId) {
        self.selected_skill = Some(template_id);
        self.retained_selected_skill = None;
    }

    pub(crate) fn selected_active_skill(&self) -> Result<&ActiveSkill, WorldError> {
        let template_id = self.selected_skill.ok_or(WorldError::SkillNotSelected)?;
        self.skill_for_use(template_id)
    }

    pub(crate) fn skill_for_use(
        &self,
        template_id: SkillTemplateId,
    ) -> Result<&ActiveSkill, WorldError> {
        let learned = self
            .skills
            .get(&template_id)
            .ok_or(WorldError::SkillNotLearned(template_id))?;
        Ok(self
            .retained_selected_skill
            .as_ref()
            .filter(|selected| {
                self.selected_skill == Some(template_id) && selected.spec.template_id == template_id
            })
            .unwrap_or(learned))
    }

    pub(crate) fn commit_skill_use(
        &mut self,
        template_id: SkillTemplateId,
        now_ms: u64,
        mana_cost: i64,
    ) -> Result<(), WorldError> {
        if !self.skills.contains_key(&template_id) {
            return Err(WorldError::SkillNotLearned(template_id));
        }
        let retained = self.selected_skill == Some(template_id)
            && self
                .retained_selected_skill
                .as_ref()
                .is_some_and(|selected| selected.spec.template_id == template_id);
        let skill = if retained {
            self.retained_selected_skill.as_mut()
        } else {
            self.skills.get_mut(&template_id)
        }
        .ok_or(WorldError::SkillNotLearned(template_id))?;
        skill.commit_use(&mut self.combat, now_ms, mana_cost)?;
        if matches!(template_id.0, 0..=5 | 9 | 14 | 17 | 20 | 24..=26) {
            self.next_intrinsic_attack_percent = 0;
        }
        let next_attack = self.technique.intrinsic.next_attack_percent(template_id);
        if next_attack > 0 {
            self.next_intrinsic_attack_percent = next_attack;
        }
        self.last_skill_use = Some(crate::PlayerSkillUseCommit {
            sequence: self
                .last_skill_use
                .map_or(1, |previous| previous.sequence.wrapping_add(1)),
            template_id,
            learned_clock_updated: !retained,
            used_at_ms: now_ms,
        });
        Ok(())
    }

    pub(crate) fn ensure_attack_stamina(&self) -> Result<(), WorldError> {
        if self.stamina <= 0 {
            return Err(WorldError::StaminaExhausted);
        }
        Ok(())
    }

    pub(crate) fn record_attack_stamina(&mut self) -> bool {
        if self.effects.endurance() {
            return false;
        }
        self.attacks_since_stamina_loss = self.attacks_since_stamina_loss.saturating_add(1);
        if self.attacks_since_stamina_loss < PLAYER_ATTACKS_PER_STAMINA {
            return false;
        }
        self.attacks_since_stamina_loss = 0;
        self.stamina = self.stamina.saturating_sub(1);
        true
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobState {
    pub index: i16,
    pub template_id: MobTemplateId,
    pub mob_type: i8,
    pub hp: i64,
    pub max_hp: i64,
    pub alive: bool,
    pub level: i8,
    pub elite_level: i8,
    pub damage_percent: i16,
    pub potential_percent: i16,
    pub max_potential: i64,
    pub position: Position,
    pub respawn_at_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldMobConfiguration {
    pub index: i16,
    pub max_hp: i64,
    pub level: i8,
    pub elite_level: i8,
    pub damage_percent: i16,
    pub potential_percent: i16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct MobAiState {
    pub(crate) fixed_attack_damage: i64,
    pub(crate) temporary_enemies: HashSet<PlayerId>,
    pub(crate) last_attack_at_ms: Option<u64>,
    pub(crate) blinded_until_ms: Option<u64>,
    pub(crate) blind_caster_id: Option<PlayerId>,
    pub(crate) teleport_blinded_until_ms: Option<u64>,
    pub(crate) teleport_blind_caster_id: Option<PlayerId>,
    pub(crate) sleep_until_ms: Option<u64>,
    pub(crate) sleep_caster_id: Option<PlayerId>,
    pub(crate) held_until_ms: Option<u64>,
    pub(crate) held_by: Option<PlayerId>,
    pub(crate) chocolate_until_ms: Option<u64>,
    pub(crate) mafuba_seal: Option<MafubaSeal>,
    pub(crate) mafuba_last_tick_ms: u64,
    pub(crate) recovery_at_ms: u64,
}

impl MobAiState {
    pub(crate) fn blind_until_ms(&self) -> Option<u64> {
        self.blinded_until_ms.max(self.teleport_blinded_until_ms)
    }

    pub(crate) fn blind_effect(&self) -> (Option<u64>, Option<PlayerId>) {
        if self.teleport_blinded_until_ms > self.blinded_until_ms {
            (
                self.teleport_blinded_until_ms,
                self.teleport_blind_caster_id,
            )
        } else {
            (self.blinded_until_ms, self.blind_caster_id)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MobTarget {
    pub(crate) player_id: PlayerId,
    pub(crate) pet_master_id: Option<PlayerId>,
    pub(crate) cooldown_ms: u64,
}

/// A boss phase projected from the Java `BossData` aggregate.
///
/// Bosses are player-like entities in the legacy protocol (rather than mobs),
/// so the world keeps their appearance and combat lifecycle separately from
/// `MobState`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorldBossAppearType {
    #[default]
    Default,
    AppearWithAnother,
    AnotherLevel,
    CallByAnother,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorldBossSkill {
    pub skill_id: i16,
    pub template_id: SkillTemplateId,
    pub point: i32,
    pub mana_use: i64,
    pub mana_use_type: i8,
    pub cooldown_ms: u64,
    pub weight: u32,
    pub damage_percent: i16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BossState {
    #[default]
    Waiting,
    Spawning,
    Intro,
    Active,
    Moving,
    Attacking,
    ChangingPhase,
    Dying,
    Rewarding,
    Leaving,
    Respawning,
    Disabled,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldBossPhase {
    pub name: String,
    pub gender: i8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub flag_bag: i16,
    pub aura: i16,
    pub effect_front: i8,
    pub flag: i8,
    pub attack: i64,
    pub max_hp: i64,
    pub max_mp: i64,
    pub defense: i64,
    pub map_id: MapId,
    pub candidate_map_ids: Vec<MapId>,
    pub respawn_delay_ms: u64,
    pub lifetime_ms: Option<u64>,
    pub skill_id: i16,
    pub attack_cooldown_ms: u64,
    pub skills: Vec<WorldBossSkill>,
    pub start_chat: Vec<String>,
    pub middle_chat: Vec<String>,
    pub end_chat: Vec<String>,
    pub appear_type: WorldBossAppearType,
    pub companion_ids: Vec<i32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldBossDefinition {
    pub id: i32,
    pub canonical_id: Option<i32>,
    pub notify_disabled: bool,
    pub zone_01_spawn_disabled: bool,
    pub phases: Vec<WorldBossPhase>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CadichMonkeyPreparation {
    pub(crate) finishes_at_ms: u64,
    pub(crate) target_id: PlayerId,
    pub(crate) target_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldBoss {
    pub(crate) target_cache: BossTargetCache,
    pub pk_type: i8,
    pub id: i32,
    pub phase_index: usize,
    pub name: String,
    pub gender: i8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub flag_bag: i16,
    pub aura: i16,
    pub effect_front: i8,
    pub flag: i8,
    pub attack: i64,
    pub hp: i64,
    pub max_hp: i64,
    pub mp: i64,
    pub max_mp: i64,
    pub defense: i64,
    pub state: BossState,
    pub candidate_maps: Vec<MapId>,
    pub position: Position,
    pub zone: ZoneKey,
    pub alive: bool,
    pub spawned_at_ms: u64,
    pub respawn_at_ms: Option<u64>,
    pub last_attack_at_ms: u64,
    pub last_move_at_ms: u64,
    pub last_chat_at_ms: u64,
    pub last_special_ms: u64,
    pub(crate) blinded_until_ms: Option<u64>,
    pub(crate) teleport_blinded_until_ms: Option<u64>,
    pub(crate) sleep_until_ms: Option<u64>,
    pub(crate) sleep_caster_id: Option<PlayerId>,
    pub(crate) held_until_ms: Option<u64>,
    pub(crate) held_by: Option<PlayerId>,
    pub(crate) chocolate_until_ms: Option<u64>,
    pub(crate) mafuba_seal: Option<MafubaSeal>,
    pub middle_chat_index: usize,
    pub(crate) selected_skill_id: Option<i16>,
    pub(crate) selected_skill_index: Option<usize>,
    pub(crate) skill_last_used_at_ms: HashMap<usize, u64>,
    pub(crate) last_skill_selection_at_ms: Option<u64>,
    pub(crate) skill_selection_count: usize,
    pub(crate) cadich_monkey_preparation: Option<CadichMonkeyPreparation>,
    pub(crate) cadich_monkey_used: bool,
    pub(crate) monkey_until_ms: Option<u64>,
    pub(crate) monkey_level: u8,
    pub(crate) monkey_head: Option<i16>,
    pub(crate) monkey_base_max_hp: Option<i64>,
    pub(crate) monkey_base_attack: Option<i64>,
    pub(crate) critical_after_teleport: bool,
    pub(crate) holding_until_ms: Option<u64>,
    pub(crate) holding: HoldingState,
    pub attack_count: usize,
    pub(crate) definition: WorldBossDefinition,
}

impl WorldBoss {
    pub(crate) const fn effective_pk_type(&self) -> i8 {
        if matches!(self.state, BossState::Waiting) {
            PK_NON
        } else {
            self.pk_type
        }
    }

    pub(crate) fn legacy_id(&self) -> i32 {
        self.definition.canonical_id.unwrap_or(self.id)
    }

    pub(crate) fn is_snake_way_cadich(&self) -> bool {
        self.definition.canonical_id == Some(-15)
    }

    pub(crate) fn damage_after_immunity(&self, damage: i64) -> i64 {
        if self.cadich_monkey_preparation.is_some() {
            0
        } else {
            damage
        }
    }

    pub(crate) fn is_broly(&self) -> bool {
        let legacy_id = self.legacy_id();
        matches!(legacy_id, -1 | -2)
            || (is_legacy_boss_instance_id(legacy_id) && matches!(legacy_id % 100_000, -1 | -2))
    }

    pub(crate) fn scaled_broly_attack(&self, attack: i64) -> i64 {
        if self.is_broly() && attack > 0 {
            (attack / 10).max(1).saturating_mul(5)
        } else {
            attack
        }
    }

    pub(crate) fn scaled_broly_cooldown_ms(&self, cooldown_ms: u64) -> u64 {
        if self.is_broly() {
            (cooldown_ms / 2).max(crate::BROLY_ATTACK_INTERVAL_MS)
        } else {
            cooldown_ms
        }
    }

    pub(crate) fn reset_super_broly_spawn_hp(&mut self, now_ms: u64) {
        let legacy_id = self.legacy_id();
        if legacy_id != -2 && !(is_legacy_boss_instance_id(legacy_id) && legacy_id % 100_000 == -2)
        {
            return;
        }
        let seed = now_ms
            ^ (i64::from(self.id) as u64).rotate_left(17)
            ^ (i64::from(self.zone.map_id.0) as u64).rotate_left(31)
            ^ (i64::from(self.zone.zone_id.0) as u64).rotate_left(39);
        let mut random = crate::JavaRandom::new(seed as i64);
        let range = crate::SUPER_BROLY_MAX_SPAWN_HP - crate::BROLY_SUPER_THRESHOLD_HP + 1;
        self.max_hp = crate::BROLY_SUPER_THRESHOLD_HP
            + random
                .next_long(range)
                .expect("positive Super Broly HP range");
        self.hp = self.max_hp;
    }

    pub(crate) fn grow_broly_max_hp(&mut self, now_ms: u64) {
        let rand_factor = 80 + (now_ms % 21) as i64;
        let hp_increase = (self.max_hp / rand_factor).max(1);
        let fast_growth = self.max_hp < crate::BROLY_SUPER_THRESHOLD_HP && self.is_broly();
        self.max_hp = if fast_growth {
            self.max_hp
                .saturating_add((self.max_hp / 4).max(1))
                .min(crate::BROLY_SUPER_THRESHOLD_HP)
        } else {
            self.max_hp.saturating_add(hp_increase).min(16_070_777)
        };
        self.attack = self.scaled_broly_attack((self.max_hp / 10).max(1));
    }

    pub(crate) fn is_crowd_controlled(&self, now_ms: u64) -> bool {
        self.blind_until_ms().is_some_and(|until| now_ms <= until)
            || self.sleep_until_ms.is_some_and(|until| now_ms <= until)
            || self.held_until_ms.is_some_and(|until| now_ms <= until)
            || self.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms)
    }

    pub(crate) fn recover_broly_after_damage(&mut self, damage: i64, now_ms: u64) -> bool {
        if !self.is_broly()
            || damage <= 0
            || self.hp <= 0
            || self.is_crowd_controlled(now_ms)
            || now_ms.saturating_sub(self.last_special_ms) < 8_000
            || !crate::deterministic_percent(
                now_ms,
                i64::from(self.id),
                self.attack_count as i64,
                4,
            )
        {
            return false;
        }
        self.last_special_ms = now_ms;
        self.grow_broly_max_hp(now_ms);
        self.hp = self
            .hp
            .saturating_add((self.max_hp / 4).max(1))
            .min(self.max_hp);
        true
    }

    pub(crate) fn reported_damage(&self, damage: i64) -> i64 {
        if self.is_snake_way_cadich() && self.hp == 0 {
            0
        } else {
            damage
        }
    }

    pub(crate) fn skill_is_cooling(
        &self,
        skill_index: usize,
        cooldown_ms: u64,
        now_ms: u64,
    ) -> bool {
        self.scaled_broly_cooldown_ms(cooldown_ms)
            .checked_sub(50)
            .is_some_and(|threshold| {
                self.skill_last_used_at_ms
                    .get(&skill_index)
                    .is_some_and(|last_used| now_ms.saturating_sub(*last_used) <= threshold)
            })
    }

    pub(crate) fn try_skill_selection_attempt(&mut self, now_ms: u64) -> bool {
        let selection_cooling = if self.is_broly() {
            now_ms.saturating_sub(
                self.last_skill_selection_at_ms
                    .unwrap_or(self.spawned_at_ms),
            ) < crate::BROLY_ATTACK_INTERVAL_MS
        } else {
            now_ms.saturating_sub(self.last_skill_selection_at_ms.unwrap_or(0)) <= 100
        };
        if !self.alive
            || self.effective_pk_type() != PK_ALL
            || self.cadich_monkey_preparation.is_some()
            || self.blind_until_ms().is_some_and(|until| now_ms <= until)
            || self.sleep_until_ms.is_some_and(|until| now_ms <= until)
            || self.held_until_ms.is_some_and(|until| now_ms <= until)
            || self.mafuba_seal.is_some_and(|seal| now_ms < seal.until_ms)
            || self.holding_until_ms.is_some_and(|until| now_ms <= until)
            || selection_cooling
        {
            return false;
        }
        self.last_skill_selection_at_ms = Some(now_ms);
        self.last_attack_at_ms = now_ms;
        true
    }

    pub(crate) fn record_selected_skill_use(&mut self, now_ms: u64) {
        if let Some(index) = self.selected_skill_index {
            let Some(skill) = self.phase().skills.get(index).copied() else {
                return;
            };
            let cost = match skill.mana_use_type {
                0 => skill.mana_use,
                1 => java_boss_int_value(self.max_mp.wrapping_mul(skill.mana_use) / 100),
                2 => self.mp,
                _ => return,
            };
            self.mp = java_boss_int_value(self.mp.wrapping_sub(cost)).max(0);
            self.skill_last_used_at_ms.insert(index, now_ms);
        }
    }

    pub(crate) fn select_defined_skill(
        &mut self,
        count: usize,
        random: &mut crate::JavaRandom,
    ) -> Option<usize> {
        let index = random.index(count)?;
        self.selected_skill_index = Some(index);
        self.selected_skill_id = Some(self.phase().skills[index].skill_id);
        self.skill_selection_count = self.skill_selection_count.wrapping_add(1);
        Some(index)
    }

    pub(crate) fn can_use_skill_with_mana(&self, skill_index: usize) -> bool {
        let Some(skill) = self.phase().skills.get(skill_index) else {
            return false;
        };
        if skill.template_id == SkillTemplateId(9)
            && java_boss_int_value(self.hp) <= self.kaioken_hp_cost()
        {
            return false;
        }
        let available = java_boss_int_value(self.mp);
        match skill.mana_use_type {
            0 => available >= skill.mana_use,
            1 => available >= java_boss_int_value(self.max_mp.wrapping_mul(skill.mana_use) / 100),
            2 => available > 0,
            _ => false,
        }
    }

    pub(crate) fn consume_kaioken_hp(&mut self) {
        self.hp = java_boss_int_value(self.hp.wrapping_sub(self.kaioken_hp_cost())).max(0);
    }

    fn kaioken_hp_cost(&self) -> i64 {
        java_boss_int_value(self.max_hp / 100 * 10)
    }

    pub(crate) fn is_monkey(&self, now_ms: u64) -> bool {
        self.monkey_until_ms.is_some_and(|until| now_ms <= until)
    }

    pub(crate) fn transformation_parts(&self, now_ms: u64) -> [i16; 3] {
        transformation_parts(
            [self.head, self.body, self.leg],
            self.mafuba_seal,
            self.monkey_until_ms.zip(self.monkey_head),
            None,
            now_ms,
        )
    }

    pub(crate) fn transformation_event(&self, zone: ZoneKey, now_ms: u64) -> crate::WorldEvent {
        transformation_event(
            PlayerId(i64::from(self.id)),
            zone,
            self.transformation_parts(now_ms),
            self.is_monkey(now_ms),
        )
    }

    pub(crate) fn monkey_skill_id(&self) -> Option<i16> {
        self.phase()
            .skills
            .iter()
            .find(|skill| skill.template_id == SkillTemplateId(13))
            .map(|skill| skill.skill_id)
    }

    pub(crate) fn blind_until_ms(&self) -> Option<u64> {
        self.blinded_until_ms.max(self.teleport_blinded_until_ms)
    }

    pub(crate) fn from_definition(
        definition: WorldBossDefinition,
        phase_index: usize,
        zone: ZoneKey,
        position: Position,
        spawned_at_ms: u64,
    ) -> Result<Self, WorldError> {
        let phase = definition
            .phases
            .get(phase_index)
            .ok_or(WorldError::BossDefinitionInvalid("phase is missing"))?;
        if phase.map_id != zone.map_id {
            return Err(WorldError::BossMapMismatch {
                boss_id: definition.id,
                expected: phase.map_id,
                actual: zone.map_id,
            });
        }
        if phase.name.trim().is_empty() || phase.max_hp <= 0 || phase.attack < 0 {
            return Err(WorldError::BossDefinitionInvalid("invalid phase stats"));
        }
        let mut boss = Self {
            id: definition.id,
            target_cache: BossTargetCache::default(),
            pk_type: PK_ALL,
            phase_index,
            name: phase.name.clone(),
            gender: phase.gender,
            head: phase.head,
            body: phase.body,
            leg: phase.leg,
            flag_bag: phase.flag_bag,
            aura: phase.aura,
            effect_front: phase.effect_front,
            flag: phase.flag,
            attack: phase.attack,
            hp: phase.max_hp,
            max_hp: phase.max_hp,
            mp: phase.max_mp,
            max_mp: phase.max_mp,
            defense: phase.defense,
            state: BossState::Active,
            candidate_maps: phase.candidate_map_ids.clone(),
            position,
            zone,
            alive: true,
            spawned_at_ms,
            respawn_at_ms: None,
            last_attack_at_ms: 0,
            last_move_at_ms: 0,
            last_chat_at_ms: 0,
            last_special_ms: 0,
            blinded_until_ms: None,
            teleport_blinded_until_ms: None,
            sleep_until_ms: None,
            sleep_caster_id: None,
            held_until_ms: None,
            held_by: None,
            chocolate_until_ms: None,
            mafuba_seal: None,
            middle_chat_index: 0,
            selected_skill_id: None,
            selected_skill_index: None,
            skill_last_used_at_ms: HashMap::new(),
            last_skill_selection_at_ms: None,
            skill_selection_count: 0,
            cadich_monkey_preparation: None,
            cadich_monkey_used: false,
            monkey_until_ms: None,
            monkey_level: 0,
            monkey_head: None,
            monkey_base_max_hp: None,
            monkey_base_attack: None,
            critical_after_teleport: false,
            holding_until_ms: None,
            holding: HoldingState::default(),
            attack_count: 0,
            definition,
        };
        boss.attack = boss.scaled_broly_attack(boss.attack);
        boss.reset_super_broly_spawn_hp(spawned_at_ms);
        Ok(boss)
    }

    pub(crate) fn phase(&self) -> &WorldBossPhase {
        self.definition
            .phases
            .get(self.phase_index)
            .expect("active boss phase must remain valid")
    }
}

fn java_boss_int_value(value: i64) -> i64 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MapItem {
    pub id: i32,
    pub template_id: ItemTemplateId,
    pub template_name: String,
    pub item_type: i8,
    pub quantity: i32,
    pub position: Position,
    pub owner: Option<PlayerId>,
    pub clan_id: Option<ClanId>,
    pub options: Vec<ItemOption>,
    pub created_at_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GinyuRole {
    So4,
    So3,
    So2,
    So1,
    Leader,
}

#[must_use]
pub fn ginyu_role(canonical_id: i32) -> Option<GinyuRole> {
    match canonical_id {
        -23 | -311 | -121 | -144 => Some(GinyuRole::So4),
        -24 | -312 | -122 | -145 => Some(GinyuRole::So3),
        -25 | -313 | -123 | -146 => Some(GinyuRole::So2),
        -26 | -314 | -124 | -147 => Some(GinyuRole::So1),
        -27 | -315 | -125 | -148 => Some(GinyuRole::Leader),
        _ => None,
    }
}

/// Returns `true` for runtime multi-zone copies of legacy bosses (`canonical_id - k * 100_000`),
/// excluding standalone custom boss IDs reserved at `<= -4_000_000` (e.g. Roaming Mabư, Vương Lâm,
/// Lý Mộ Uyển, Luffy Gear 4).
#[must_use]
pub const fn is_legacy_boss_instance_id(boss_id: i32) -> bool {
    boss_id <= -100_000 && boss_id > -4_000_000
}

#[must_use]
pub fn boss_ginyu_role(boss_id: i32) -> Option<GinyuRole> {
    if let Some(role) = ginyu_role(boss_id) {
        Some(role)
    } else if is_legacy_boss_instance_id(boss_id) {
        ginyu_role(boss_id % 100_000)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AndroidRole {
    Android19,
    DrKore,
    Pic17,
    Poc18,
    KingKong16,
}

#[must_use]
pub fn android_role(canonical_id: i32) -> Option<AndroidRole> {
    match canonical_id {
        -30 => Some(AndroidRole::Android19),
        -31 => Some(AndroidRole::DrKore),
        -35 | -132 | -33 => Some(AndroidRole::Pic17),
        -36 | -133 | -32 => Some(AndroidRole::Poc18),
        -37 | -134 | -34 => Some(AndroidRole::KingKong16),
        _ => None,
    }
}

#[must_use]
pub fn boss_android_role(boss_id: i32) -> Option<AndroidRole> {
    if let Some(role) = android_role(boss_id) {
        Some(role)
    } else if is_legacy_boss_instance_id(boss_id) {
        android_role(boss_id % 100_000)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct MapItemOwnership {
    pub(crate) player_id: Option<PlayerId>,
    pub(crate) clan_id: Option<ClanId>,
}

impl MapItemOwnership {
    pub(crate) const fn player(player_id: Option<PlayerId>) -> Self {
        Self {
            player_id,
            clan_id: None,
        }
    }

    pub(crate) const fn satellite(player_id: PlayerId, clan_id: Option<ClanId>) -> Self {
        Self {
            player_id: Some(player_id),
            clan_id,
        }
    }
}
