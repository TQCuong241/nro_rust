use crate::model::{
    MapItem, PetActorContext, PlayerCombatEffects, WorldBossDefinition, WorldCompanion,
    WorldMobConfiguration, WorldPet, WorldPetSync, WorldPlayer, WorldSkillTarget, ZoneKey,
};
use nro_domain::{
    ActivationSetBonuses, ActiveSkill, CombatStats, ItemOption, ItemTemplateId, MapId,
    MobTemplateId, PetStatus, PlayerId, Position, SkillTemplateId, TechniqueBonuses, TechniqueCore,
    ZoneId,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum EntityCoalesceKey {
    Player(PlayerId, ZoneKey),
    Pet(PlayerId, PlayerId, ZoneKey),
    Companion(PlayerId, PlayerId, ZoneKey),
    Boss(i32, ZoneKey),
    PlayerStamina(PlayerId),
    PlayerFlag(PlayerId, ZoneKey),
    PlayerPk(PlayerId, ZoneKey),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorldEvent {
    PlayerCombatObserved {
        observation: crate::PlayerCombatObservation,
    },
    PlayerJoined {
        player_id: PlayerId,
        zone: ZoneKey,
        actor: crate::PlayerActorContext,
        position: Position,
    },
    PlayerLeft {
        player_id: PlayerId,
        zone: ZoneKey,
        actor: crate::PlayerActorContext,
    },
    PlayerMoved {
        player_id: PlayerId,
        zone: ZoneKey,
        position: Position,
    },
    PetJoined {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: PetActorContext,
        position: Position,
        name: String,
        gender: i8,
        head: i16,
        body: i16,
        leg: i16,
        level: u8,
        aura: i16,
        spaceship_model: i8,
        hp: i64,
        max_hp: i64,
        pk_type: i8,
        flag: i8,
        flag_bag: i16,
        mount_id: i16,
    },
    PetLeft {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: PetActorContext,
    },
    PetStateObserved {
        master_id: PlayerId,
        zone: ZoneKey,
        actor: PetActorContext,
        hp: i64,
        mp: i64,
        status: PetStatus,
        combat_version: u64,
    },
    PetPointsRecovered {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: PetActorContext,
        session_id: u64,
        hp: i64,
        mp: i64,
        max_hp: i64,
        status: PetStatus,
        combat_version: u64,
    },
    PetMoved {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        position: Position,
    },
    PetRevived {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: PetActorContext,
        session_id: u64,
        hp: i64,
        mp: i64,
        max_hp: i64,
        status: PetStatus,
        position: Position,
        combat_version: u64,
    },
    PetRevivalChat {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: PetActorContext,
        session_id: u64,
    },
    PetHomePatrolChat {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
    },
    PetStatusChanged {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        status: PetStatus,
        actor: PetActorContext,
    },
    PlayerPkChanged {
        player_id: PlayerId,
        zone: ZoneKey,
        pk_type: i8,
        flag: i8,
    },
    ZoneMobSummary {
        zone: ZoneKey,
        alive_mobs: usize,
    },
    PlayerFlagChanged {
        player_id: PlayerId,
        pet_id: Option<PlayerId>,
        zone: ZoneKey,
        flag: i8,
    },
    PetAppearanceChanged {
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        head: i16,
        body: i16,
        leg: i16,
    },
    CompanionJoined {
        master_id: PlayerId,
        companion_id: PlayerId,
        zone: ZoneKey,
        position: Position,
        name: String,
        gender: i8,
        head: i16,
        body: i16,
        leg: i16,
        level: u8,
        hp: i64,
        max_hp: i64,
        pk_type: i8,
        flag: i8,
    },
    CompanionLeft {
        master_id: PlayerId,
        companion_id: PlayerId,
        zone: ZoneKey,
    },
    CompanionMoved {
        master_id: PlayerId,
        companion_id: PlayerId,
        zone: ZoneKey,
        position: Position,
    },
    CompanionAppearanceChanged {
        master_id: PlayerId,
        companion_id: PlayerId,
        zone: ZoneKey,
        head: i16,
        body: i16,
        leg: i16,
    },
    SkillSelected {
        player_id: PlayerId,
        template_id: SkillTemplateId,
    },
    ChargingSkillUsed {
        player_id: PlayerId,
        learned_point: u8,
        skill_id: i16,
        learned_clock_updated: bool,
        used_at_ms: u64,
    },
    PlayerStaminaChanged {
        player_id: PlayerId,
        stamina: i16,
    },
    PlayerVitalsChanged {
        player_id: PlayerId,
        zone: ZoneKey,
        hp: Option<i64>,
        mp: Option<i64>,
        combat_version: u64,
        session_id: u64,
    },
    PlayerSkillPointsChanged {
        player_id: PlayerId,
        zone: ZoneKey,
        hp: Option<i64>,
        mp: Option<i64>,
        combat_version: u64,
        session_id: u64,
    },
    PlayerHealAnimation {
        caster_id: PlayerId,
        skill_id: i16,
        target_id: PlayerId,
        zone: ZoneKey,
    },
    PlayerHpObserved {
        player_id: PlayerId,
        zone: ZoneKey,
        hp: i64,
        max_hp: i64,
    },
    OwnerPointsRefreshed {
        player_id: PlayerId,
        zone: ZoneKey,
        actor: crate::PlayerActorContext,
        combat: CombatStats,
        combat_version: u64,
    },
    OwnerPointsRecovered {
        player_id: PlayerId,
        zone: ZoneKey,
        actor: crate::PlayerActorContext,
        combat: CombatStats,
        combat_version: u64,
        stamina: i16,
        vitals_recovered: bool,
        stamina_recovered: bool,
    },
    ChargingPointsRecovered {
        player_id: PlayerId,
        zone: ZoneKey,
        actor: crate::PlayerActorContext,
        before: CombatStats,
        combat: CombatStats,
        combat_version: u64,
        charge_percent: i64,
    },
    MobInjured {
        zone: ZoneKey,
        mob_index: i16,
        damage: i64,
        hp_remaining: i64,
    },
    MobDamageReflected {
        zone: ZoneKey,
        mob_index: i16,
        damage: i64,
        hp_remaining: i64,
    },
    BossDamageReflected {
        boss_id: i32,
        zone: ZoneKey,
        damage: i64,
        hp_remaining: i64,
    },
    MobHealthRecovered {
        zone: ZoneKey,
        mob_index: i16,
        hp_remaining: i64,
        reported_damage: i64,
    },
    MobDamaged {
        player_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
        mob_index: i16,
        mob_template_id: MobTemplateId,
        mob_position: Position,
        mob_level: i8,
        mob_max_hp: i64,
        mob_max_potential: i64,
        damage: i64,
        hp_remaining: i64,
        attacker_mp: i64,
        critical: bool,
        satellite_intelligent: bool,
        died: bool,
        drops: Vec<MapItem>,
    },
    PetMobDamaged {
        master_id: PlayerId,
        pet_id: PlayerId,
        skill_template_id: SkillTemplateId,
        skill_index: usize,
        skill_id: i16,
        used_at_ms: u64,
        zone: ZoneKey,
        mob_index: i16,
        mob_template_id: MobTemplateId,
        mob_position: Position,
        mob_level: i8,
        mob_max_hp: i64,
        mob_max_potential: i64,
        damage: i64,
        hp_remaining: i64,
        pet_mp: i64,
        critical: bool,
        died: bool,
        drops: Vec<MapItem>,
    },
    PetPlayerDamaged {
        master_id: PlayerId,
        pet_id: PlayerId,
        skill_template_id: SkillTemplateId,
        skill_index: usize,
        skill_id: i16,
        used_at_ms: u64,
        zone: ZoneKey,
        target_id: PlayerId,
        damage: i64,
        hp_remaining: i64,
        pet_mp: i64,
        critical: bool,
        died: bool,
        combat_version: u64,
        session_id: u64,
    },
    PlayerPetDamaged {
        attacker_id: PlayerId,
        master_id: PlayerId,
        pet_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
        damage: i64,
        hp_remaining: i64,
        attacker_mp: i64,
        critical: bool,
        died: bool,
        combat_version: u64,
    },
    MobRespawned {
        zone: ZoneKey,
        mob_index: i16,
        template_id: MobTemplateId,
        elite_level: i8,
        hp: i64,
    },
    BossAppeared {
        boss_id: i32,
        zone: ZoneKey,
        name: String,
    },
    /// Query result only. Never sent as an in-zone spawn or broadcast.
    BossRadarRespawn {
        boss_id: i32,
        zone: ZoneKey,
        name: String,
        head: i16,
        remaining_ms: u64,
    },
    BossJoined {
        boss_id: i32,
        zone: ZoneKey,
        position: Position,
        name: String,
        gender: i8,
        head: i16,
        body: i16,
        leg: i16,
        flag_bag: i16,
        aura: i16,
        effect_front: i8,
        pk_type: i8,
        flag: i8,
        phase_index: usize,
        hp: i64,
        max_hp: i64,
    },
    BossLeft {
        boss_id: i32,
        zone: ZoneKey,
    },
    BossMoved {
        boss_id: i32,
        zone: ZoneKey,
        position: Position,
    },
    BossChat {
        boss_id: i32,
        zone: ZoneKey,
        text: String,
    },
    BossVitalsChanged {
        boss_id: i32,
        zone: ZoneKey,
        hp: i64,
        max_hp: i64,
    },
    BossVitalsRefreshed {
        boss_id: i32,
        zone: ZoneKey,
        hp: i64,
        max_hp: i64,
    },
    BossDamaged {
        player_id: PlayerId,
        boss_id: i32,
        boss_name: String,
        skill_id: i16,
        zone: ZoneKey,
        boss_position: Position,
        phase_index: usize,
        boss_max_hp: i64,
        damage: i64,
        hp_remaining: i64,
        attacker_mp: i64,
        critical: bool,
        died: bool,
    },
    PetBossDamaged {
        master_id: PlayerId,
        pet_id: PlayerId,
        skill_template_id: SkillTemplateId,
        skill_index: usize,
        skill_id: i16,
        used_at_ms: u64,
        zone: ZoneKey,
        boss_position: Position,
        boss_id: i32,
        boss_name: String,
        phase_index: usize,
        boss_max_hp: i64,
        damage: i64,
        hp_remaining: i64,
        pet_mp: i64,
        critical: bool,
        died: bool,
    },
    BossPlayerDamaged {
        boss_id: i32,
        skill_id: i16,
        target_id: PlayerId,
        zone: ZoneKey,
        damage: i64,
        hp_remaining: i64,
        critical: bool,
        died: bool,
        combat_version: u64,
        session_id: u64,
    },
    BossPetDamaged {
        boss_id: i32,
        skill_id: i16,
        master_id: PlayerId,
        pet_id: PlayerId,
        zone: ZoneKey,
        actor: PetActorContext,
        damage: i64,
        hp_remaining: i64,
        critical: bool,
        died: bool,
        combat_version: u64,
        session_id: u64,
    },
    PlayerDeathEffectRemoved {
        player_id: PlayerId,
        zone: ZoneKey,
        effect_id: u8,
        combat_version: u64,
        session_id: u64,
    },
    PlayerDied {
        player_id: PlayerId,
        zone: ZoneKey,
        position: Position,
        max_hp: i64,
        combat_version: u64,
        session_id: u64,
    },
    PlayerDamaged {
        attacker_id: Option<PlayerId>,
        skill_id: Option<i16>,
        source_mob_index: Option<i16>,
        target_id: PlayerId,
        zone: ZoneKey,
        damage: i64,
        hp_remaining: i64,
        attacker_mp: Option<i64>,
        critical: bool,
        died: bool,
        combat_version: u64,
        session_id: u64,
    },
    PetDamaged {
        master_id: PlayerId,
        pet_id: PlayerId,
        source_mob_index: i16,
        zone: ZoneKey,
        damage: i64,
        hp_remaining: i64,
        died: bool,
        combat_version: u64,
    },
    PlayerRevived {
        player_id: PlayerId,
        zone: ZoneKey,
        hp: i64,
        mp: i64,
        position: Position,
        combat_version: u64,
    },
    MapItemDropped {
        zone: ZoneKey,
        item: MapItem,
    },
    MapItemPicked {
        player_id: PlayerId,
        zone: ZoneKey,
        item: MapItem,
    },
    MapItemDisappeared {
        zone: ZoneKey,
        item_id: i32,
    },
    SatelliteVitalsRestored {
        player_id: PlayerId,
        zone: ZoneKey,
        hp: i64,
        mp: i64,
        hp_recovered: i64,
        mp_recovered: i64,
        combat_version: u64,
    },
    ActorChat {
        actor_id: PlayerId,
        zone: ZoneKey,
        text: String,
    },
    SolarFlare {
        caster_id: PlayerId,
        skill_id: i16,
        duration_ms: u64,
        zone: ZoneKey,
        affected_players: Vec<PlayerId>,
        affected_mobs: Vec<i16>,
    },
    EffectApplied {
        caster_id: PlayerId,
        player_id: PlayerId,
        zone: ZoneKey,
        effect_id: u8,
        duration_ms: u64,
    },
    EffectRemoved {
        player_id: PlayerId,
        zone: ZoneKey,
        effect_id: u8,
    },
    MobEffectApplied {
        caster_id: PlayerId,
        mob_index: i16,
        zone: ZoneKey,
        effect_id: u8,
    },
    MobEffectRemoved {
        mob_index: i16,
        zone: ZoneKey,
        effect_id: u8,
    },
    CharacterAppearanceChanged {
        player_id: PlayerId,
        zone: ZoneKey,
        head: i16,
        body: i16,
        leg: i16,
    },
    MobBodyChanged {
        mob_index: i16,
        zone: ZoneKey,
        icon_id: Option<i16>,
    },
    PlayerItemTimerChanged {
        player_id: PlayerId,
        zone: ZoneKey,
        icon_id: i16,
        duration_ms: u64,
    },
    WhistleStatsChanged {
        player_id: PlayerId,
        zone: ZoneKey,
        percent: u16,
        duration_ms: u64,
    },
    PetVitalsChanged {
        master_id: PlayerId,
        zone: ZoneKey,
        hp: i64,
        combat_version: u64,
    },
    PetSkillUsed {
        master_id: PlayerId,
        zone: ZoneKey,
        skill_template_id: SkillTemplateId,
        skill_index: usize,
        pet_mp: i64,
        used_at_ms: u64,
    },
    PetRechargeStarted {
        pet_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
    },
    PetRechargeStopped {
        pet_id: PlayerId,
        zone: ZoneKey,
    },
    PetRecharged {
        master_id: PlayerId,
        zone: ZoneKey,
        hp: i64,
        mp: i64,
        combat_version: u64,
    },
    PetChat {
        pet_id: PlayerId,
        zone: ZoneKey,
        text: String,
    },
    MonkeyPreparing {
        player_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
    },
    MonkeyCastStarted {
        player_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
    },
    MonkeyPreparationFinished {
        player_id: PlayerId,
        zone: ZoneKey,
    },
    SkillActivated {
        player_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
    },
    MonkeyTransformed {
        player_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
        level: u8,
        duration_ms: u64,
        monkey_head: i16,
        head: i16,
        body: i16,
        leg: i16,
    },
    MonkeyAppearanceObserved {
        player_id: PlayerId,
        zone: ZoneKey,
        head: i16,
        body: i16,
        leg: i16,
    },
    MonkeyReverted {
        player_id: PlayerId,
        zone: ZoneKey,
        selected_skill_id: Option<i16>,
        monkey_skill_id: Option<i16>,
        head: i16,
        body: i16,
        leg: i16,
    },
    EggMinionSpawned {
        owner_id: PlayerId,
        zone: ZoneKey,
        template_id: i16,
        hp: i64,
    },
    EggMinionDied {
        owner_id: PlayerId,
        zone: ZoneKey,
    },
    EggMinionLeft {
        owner_id: PlayerId,
        zone: ZoneKey,
    },
    EggMinionAttackedMob {
        owner_id: PlayerId,
        zone: ZoneKey,
        mob_index: i16,
        mob_hp: i64,
        damage: i64,
    },
    EggMinionAttackedPlayer {
        owner_id: PlayerId,
        target_id: PlayerId,
        zone: ZoneKey,
        damage: i64,
        target_hp: i64,
        combat_version: u64,
        session_id: u64,
        pet_master_id: Option<PlayerId>,
    },
    EggMinionKilledBoss {
        owner_id: PlayerId,
        boss_id: i32,
        boss_name: String,
        phase_index: usize,
        boss_position: Position,
        zone: ZoneKey,
    },
    BombPrepared {
        player_id: PlayerId,
        skill_id: i16,
        zone: ZoneKey,
        duration_ms: u16,
    },
    SkillCharging {
        player_id: PlayerId,
        skill_id: i16,
        template_id: SkillTemplateId,
        zone: ZoneKey,
        duration_ms: u16,
    },
    SpecialSkillCharged {
        player_id: PlayerId,
        template_id: SkillTemplateId,
        zone: ZoneKey,
        dir: i8,
        time_gong_ms: u16,
        type_item: u8,
    },
    SpecialSkillFired {
        player_id: PlayerId,
        template_id: SkillTemplateId,
        zone: ZoneKey,
        x: i16,
        y: i16,
        dir: i8,
        duration_ms: u16,
        range: i16,
        type_item: u8,
        targets: Vec<WorldSkillTarget>,
    },
    PlayerTeleported {
        player_id: PlayerId,
        zone: ZoneKey,
        position: Position,
    },
    SkillPrepared {
        player_id: PlayerId,
        template_id: SkillTemplateId,
        zone: ZoneKey,
        duration_ms: u64,
    },
}

impl WorldEvent {
    #[must_use]
    pub fn is_coalescable(&self) -> bool {
        matches!(
            self,
            Self::PlayerMoved { .. }
                | Self::PetMoved { .. }
                | Self::CompanionMoved { .. }
                | Self::BossMoved { .. }
        )
    }

    #[must_use]
    pub fn coalesce_key(&self) -> Option<EntityCoalesceKey> {
        match self {
            Self::PlayerMoved {
                player_id, zone, ..
            } => Some(EntityCoalesceKey::Player(*player_id, *zone)),
            Self::PetMoved {
                master_id,
                pet_id,
                zone,
                ..
            } => Some(EntityCoalesceKey::Pet(*master_id, *pet_id, *zone)),
            Self::CompanionMoved {
                master_id,
                companion_id,
                zone,
                ..
            } => Some(EntityCoalesceKey::Companion(
                *master_id,
                *companion_id,
                *zone,
            )),
            Self::BossMoved { boss_id, zone, .. } => Some(EntityCoalesceKey::Boss(*boss_id, *zone)),
            Self::PlayerStaminaChanged { player_id, .. } => {
                Some(EntityCoalesceKey::PlayerStamina(*player_id))
            }
            Self::PlayerFlagChanged {
                player_id, zone, ..
            } => Some(EntityCoalesceKey::PlayerFlag(*player_id, *zone)),
            Self::PlayerPkChanged {
                player_id, zone, ..
            } => Some(EntityCoalesceKey::PlayerPk(*player_id, *zone)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldUpdate {
    pub recipients: Vec<PlayerId>,
    pub event: WorldEvent,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorldResponse {
    pub updates: Vec<WorldUpdate>,
    pub location: Option<ZoneKey>,
    pub map_items: Vec<MapItem>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerCombatStateUpdate {
    pub effects: PlayerCombatEffects,
    pub stamina: i16,
    pub technique: TechniqueBonuses,
    pub core: TechniqueCore,
    pub activation_sets: ActivationSetBonuses,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SpecialSkillAim {
    pub dir: i8,
    pub dx: i16,
    pub dy: i16,
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnerPointRecoveryRequest {
    pub rates: nro_domain::PointRecoveryRates,
    pub max_stamina: i16,
    pub heal_due: bool,
    pub stamina_due: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorldCommand {
    MaintenanceTask(crate::WorldTask),
    RegisterBoss {
        definition: WorldBossDefinition,
    },
    SpawnBoss {
        boss_id: i32,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
        position: Option<Position>,
    },
    DespawnBoss {
        boss_id: i32,
    },
    RespawnBoss {
        boss_id: i32,
    },
    ConfigureBoss {
        boss_id: i32,
        max_hp: Option<i64>,
        attack: Option<i64>,
        respawn_delay_ms: Option<u64>,
    },
    RemoveBoss {
        boss_id: i32,
    },
    NoelMobs { spawns: Vec<(MapId,i16,Position,i64,i8)>, active:bool },
    ConfigureMobs {
        map_id: MapId,
        template_id: Option<MobTemplateId>,
        max_hp: Option<i64>,
        damage_percent: Option<i16>,
        potential_percent: Option<i16>,
    },
    ConfigureZoneMobs {
        zone: ZoneKey,
        configurations: Vec<WorldMobConfiguration>,
    },
    ListBosses {
        player_id: PlayerId,
    },
    InspectBosses,
    /// Private snapshot for the item radar. Includes scheduled respawns.
    InspectBossRadar,
    InspectZoneMobs {
        zone: ZoneKey,
    },
    ListPlayerSkillEffects {
        player_id: PlayerId,
    },
    ValidateSkillChannel {
        player_id: PlayerId,
    },
    BeginChargingSkill {
        player_id: PlayerId,
        session_id: u64,
        identity: crate::ActorIdentity,
        zone: ZoneKey,
        now_ms: u64,
    },
    Join {
        player: WorldPlayer,
        map_id: MapId,
        preferred_zone: Option<ZoneId>,
    },
    RegisterPet {
        pet: WorldPet,
    },
    RemovePet {
        master_id: PlayerId,
    },
    RegisterCompanion {
        companion: WorldCompanion,
    },
    RemoveCompanion {
        master_id: PlayerId,
    },
    SyncCompanion {
        companion: WorldCompanion,
    },
    DetachPetAndUpdateCombat {
        master_id: PlayerId,
        combat: CombatStats,
    },
    FusePetAndUpdateCombat {
        pet: WorldPet,
        combat: CombatStats,
    },
    AttachPetAndUpdateCombat {
        pet: WorldPet,
        combat: CombatStats,
    },
    AttachPetNearMasterAndUpdateCombat {
        pet: WorldPet,
        combat: CombatStats,
        x_offset: i16,
    },
    ReplacePetAndUpdateCombat {
        pet: WorldPet,
        combat: CombatStats,
    },
    ChangePetStatus {
        master_id: PlayerId,
        status: PetStatus,
    },
    SetPetFusionWaiting {
        master_id: PlayerId,
        identity: crate::ActorIdentity,
        session_id: u64,
    },
    SetPetPointRecoveryRates {
        master_id: PlayerId,
        identity: crate::ActorIdentity,
        session_id: u64,
        rates: nro_domain::PointRecoveryRates,
    },
    EnableOwnerPetUpdates {
        player_id: PlayerId,
        session_id: u64,
        identity: crate::ActorIdentity,
    },
    UpdateOwnerPet {
        player_id: PlayerId,
        session_id: u64,
        identity: crate::ActorIdentity,
        pet_identity: crate::ActorIdentity,
    },
    FeedOwnerPet {
        master_id: PlayerId,
        session_id: u64,
        pet_identity: crate::ActorIdentity,
        zone: ZoneKey,
        recovery: i64,
        restore_stamina: bool,
    },
    SyncPet {
        master_id: PlayerId,
        sync: WorldPetSync,
    },
    SyncPetProgression {
        master_id: PlayerId,
        session_id: u64,
        identity: crate::ActorIdentity,
        sync: WorldPetSync,
    },
    UpdatePetCombatState {
        master_id: PlayerId,
        disciple_charm_active: bool,
        equipment_effects: crate::PetEquipmentEffects,
    },
    Leave {
        player_id: PlayerId,
    },
    LeaveSession {
        player_id: PlayerId,
        session_id: u64,
    },
    PlayerAction {
        authorization: crate::PlayerPublicationAuthorization,
        command: Box<WorldCommand>,
    },
    PlayerCombatAction {
        action: crate::PlayerCombatAction,
    },
    SetPlayerCombatScope {
        player_id: PlayerId,
        scope: crate::ActorIdentity,
    },
    Move {
        player_id: PlayerId,
        position: Position,
    },
    ChangeZone {
        player_id: PlayerId,
        zone_id: ZoneId,
    },
    ChangeMap {
        player_id: PlayerId,
        map_id: MapId,
        position: Position,
        preferred_zone: Option<ZoneId>,
    },
    ChangeMapInZone {
        player_id: PlayerId,
        zone: ZoneKey,
        position: Position,
    },
    ReplacePetAndChangeMap {
        pet: WorldPet,
        map_id: MapId,
        position: Position,
        preferred_zone: Option<ZoneId>,
    },
    SelectSkill {
        player_id: PlayerId,
        template_id: SkillTemplateId,
    },
    LearnSkill {
        player_id: PlayerId,
        skill: ActiveSkill,
    },
    UpdateCombat {
        player_id: PlayerId,
        combat: CombatStats,
    },
    RefreshOwnerPointStats {
        player_id: PlayerId,
        session_id: u64,
        identity: crate::ActorIdentity,
        zone: ZoneKey,
        combat: CombatStats,
    },
    RecoverOwnerPoints {
        player_id: PlayerId,
        session_id: u64,
        identity: crate::ActorIdentity,
        zone: ZoneKey,
        recovery: OwnerPointRecoveryRequest,
    },
    RecoverChargingPoints {
        player_id: PlayerId,
        session_id: u64,
        identity: crate::ActorIdentity,
        zone: ZoneKey,
    },
    ForcePlayerDeath {
        player_id: PlayerId,
    },
    UpdatePlayerTechnique {
        player_id: PlayerId,
        technique: TechniqueBonuses,
        core: TechniqueCore,
        activation_sets: ActivationSetBonuses,
    },
    UpdatePlayerCombatState {
        player_id: PlayerId,
        effects: PlayerCombatEffects,
        stamina: i16,
    },
    UpdatePlayerTargeting {
        player_id: PlayerId,
        pk_type: i8,
        flag: i8,
        kill_target: Option<PlayerId>,
        pvp_opponents: Vec<PlayerId>,
    },
    UpdatePlayerFlag {
        player_id: PlayerId,
        flag: i8,
    },
    InspectPlayerTargeting {
        player_id: PlayerId,
    },
    SetTemporaryEnemy {
        victim_id: PlayerId,
        attacker_id: PlayerId,
    },
    AttackMob {
        player_id: PlayerId,
        mob_index: i16,
    },
    AttackMobWithState {
        player_id: PlayerId,
        mob_index: i16,
        combat_state: PlayerCombatStateUpdate,
    },
    AttackPlayer {
        attacker_id: PlayerId,
        target_id: PlayerId,
    },
    AttackPlayerWithState {
        attacker_id: PlayerId,
        target_id: PlayerId,
        combat_state: PlayerCombatStateUpdate,
    },
    MobAttackPlayer {
        mob_index: i16,
        player_id: PlayerId,
        raw_damage: i64,
    },
    MobAttackPet {
        mob_index: i16,
        master_id: PlayerId,
        raw_damage: i64,
    },
    RevivePlayer {
        player_id: PlayerId,
    },
    RevivePlayerAt {
        player_id: PlayerId,
        hp: i64,
        mp: i64,
    },
    RevivePlayerIfDead {
        player_id: PlayerId,
        full_vitals: bool,
    },
    ListMapItems {
        player_id: PlayerId,
    },
    InspectMapItem {
        player_id: PlayerId,
        item_id: i16,
    },
    PickMapItem {
        player_id: PlayerId,
        item_id: i16,
    },
    ClaimMapItem {
        player_id: PlayerId,
        zone: ZoneKey,
        expected: MapItem,
        claim: crate::MapItemClaim,
    },
    ExecuteSkillNotFocus {
        player_id: PlayerId,
        template_id: SkillTemplateId,
        status: i8,
        target_id: Option<PlayerId>,
        aim: Option<SpecialSkillAim>,
        combat_state: PlayerCombatStateUpdate,
    },
    DropMapItem {
        zone: ZoneKey,
        template_id: ItemTemplateId,
        quantity: i32,
        position: Position,
        owner: Option<PlayerId>,
        options: Vec<ItemOption>,
    },
    DropUnownedMapItems {
        items: Vec<(ZoneKey, ItemTemplateId, Position)>,
    },
    ClearMapItems {
        zone: ZoneKey,
    },
    PlaceSatellite {
        player_id: PlayerId,
        template_id: ItemTemplateId,
        options: Vec<ItemOption>,
    },
    EnsureOwnedMapItem {
        player_id: PlayerId,
        map_id: MapId,
        template_id: ItemTemplateId,
        quantity: i32,
        position: Position,
        options: Vec<ItemOption>,
    },
    UpdateItemTemplates {
        templates: Vec<nro_data::ItemTemplate>,
    },
}
