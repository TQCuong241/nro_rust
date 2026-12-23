use crate::{ServiceError, TaskProgressUpdate, task_packets::advance_power_task};
use nro_data::GameCatalog;
use nro_domain::{
    CharmState, ItemStack, ItemTemplateId, MapId, PlayerSnapshot, activation_set_bonuses,
};
use nro_protocol::{Message, MessageWriter};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobProgressionModifiers {
    pub flag: i8,
    pub chibi_type: Option<i8>,
    pub holy_water_multiplier: u8,
    pub intrinsic_bonus_percent: i16,
    pub event_multiplier: u8,
    pub server_rate: u16,
    effects: u8,
}

impl Default for MobProgressionModifiers {
    fn default() -> Self {
        Self {
            flag: 0,
            chibi_type: None,
            holy_water_multiplier: 0,
            intrinsic_bonus_percent: 0,
            event_multiplier: 1,
            server_rate: 1,
            effects: 0,
        }
    }
}

impl MobProgressionModifiers {
    const VIP: u8 = 1 << 0;
    const DEMON_TAIL: u8 = 1 << 1;
    const MASK: u8 = 1 << 2;
    const SATELLITE_INTELLIGENT: u8 = 1 << 3;
    const PET_DOUBLE: u8 = 1 << 4;

    #[must_use]
    pub const fn with_flag(mut self, flag: i8) -> Self {
        self.flag = flag;
        self
    }

    #[must_use]
    pub const fn with_chibi_type(mut self, chibi_type: Option<i8>) -> Self {
        self.chibi_type = chibi_type;
        self
    }

    #[must_use]
    pub const fn with_vip(self, active: bool) -> Self {
        self.with_effect(Self::VIP, active)
    }

    #[must_use]
    pub const fn with_demon_tail(self, active: bool) -> Self {
        self.with_effect(Self::DEMON_TAIL, active)
    }

    #[must_use]
    pub const fn with_mask(self, active: bool) -> Self {
        self.with_effect(Self::MASK, active)
    }

    #[must_use]
    pub const fn with_holy_water_multiplier(mut self, multiplier: u8) -> Self {
        self.holy_water_multiplier = multiplier;
        self
    }

    #[must_use]
    pub const fn with_satellite_intelligent(self, active: bool) -> Self {
        self.with_effect(Self::SATELLITE_INTELLIGENT, active)
    }

    #[must_use]
    pub const fn with_intrinsic_bonus_percent(mut self, percent: i16) -> Self {
        self.intrinsic_bonus_percent = percent;
        self
    }

    #[must_use]
    pub const fn with_event_multiplier(mut self, multiplier: u8) -> Self {
        self.event_multiplier = multiplier;
        self
    }

    #[must_use]
    pub const fn with_server_rate(mut self, rate: u16) -> Self {
        self.server_rate = rate;
        self
    }

    #[must_use]
    pub const fn with_pet_double(self, active: bool) -> Self {
        self.with_effect(Self::PET_DOUBLE, active)
    }

    const fn with_effect(mut self, effect: u8, active: bool) -> Self {
        if active {
            self.effects |= effect;
        } else {
            self.effects &= !effect;
        }
        self
    }

    const fn has_effect(self, effect: u8) -> bool {
        self.effects & effect != 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobProgressionSource {
    pub map_id: MapId,
    pub map_type: i8,
    pub mob_level: i8,
    pub mob_max_hp: i64,
    pub mob_max_potential: i64,
    pub damage: i64,
    pub modifiers: MobProgressionModifiers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MobProgressionOutcome {
    pub amount: i64,
    pub task_update: TaskProgressUpdate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PetProgressionOutcome {
    pub pet_amount: i64,
    pub master_amount: i64,
    pub task_update: TaskProgressUpdate,
}

#[derive(Clone, Copy)]
struct ProgressionActor<'a> {
    power: i64,
    limit_power: i8,
    charms: CharmState,
    equipment: &'a [ItemStack],
    pet_master: Option<PetMasterProgression<'a>>,
}

#[derive(Clone, Copy)]
struct PetMasterProgression<'a> {
    charms: CharmState,
    equipment: &'a [ItemStack],
}

pub fn apply_mob_progression(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    source: MobProgressionSource,
    now_ms: u64,
) -> Result<Option<MobProgressionOutcome>, ServiceError> {
    let actor = ProgressionActor {
        power: player.power,
        limit_power: player.limit_power,
        charms: player.charms,
        equipment: &player.equipment,
        pet_master: None,
    };
    let amount = calculate_mob_progression(catalog, actor, source, now_ms)?;
    if amount <= 0 {
        return Ok(None);
    }

    let mut updated = player.clone();
    updated.power = updated
        .power
        .checked_add(amount)
        .ok_or(ServiceError::InvalidState("power gain overflowed"))?;
    updated.potential = updated
        .potential
        .checked_add(amount)
        .ok_or(ServiceError::InvalidState("potential gain overflowed"))?;
    let task_update = advance_power_task(catalog, &mut updated, now_ms)?;
    *player = updated;
    Ok(Some(MobProgressionOutcome {
        amount,
        task_update,
    }))
}

/// Apply Java's mob progression path when the attacker is a disciple.
///
/// The pet receives the calculated amount first. The master then receives the
/// normal post-reduction share, which is the amount shown by packet `-3`.
pub fn apply_pet_mob_progression(
    catalog: &GameCatalog,
    master: &mut PlayerSnapshot,
    source: MobProgressionSource,
    now_ms: u64,
) -> Result<Option<PetProgressionOutcome>, ServiceError> {
    if source.damage == 0 {
        return Ok(None);
    }
    let Some(pet) = master.pet.as_ref() else {
        return Ok(None);
    };

    let actor = ProgressionActor {
        power: pet.power,
        limit_power: pet.limit_power,
        charms: CharmState::default(),
        equipment: &pet.equipment,
        pet_master: Some(PetMasterProgression {
            charms: master.charms,
            equipment: &master.equipment,
        }),
    };
    let pet_amount = calculate_mob_progression(catalog, actor, source, now_ms)?;
    if pet_amount <= 0 {
        return Ok(None);
    }

    let mut updated = master.clone();
    let pet = updated.pet.as_mut().ok_or(ServiceError::InvalidState(
        "disciple disappeared during progression",
    ))?;
    let limit_index = usize::try_from(pet.limit_power)
        .map_err(|_| ServiceError::InvalidState("power limit is invalid"))?;
    let power_limit = catalog
        .power_limits
        .get(limit_index)
        .or_else(|| catalog.power_limits.last())
        .map_or(i64::MAX, |limit| limit.power);
    if pet.power < power_limit {
        pet.power = pet
            .power
            .checked_add(pet_amount)
            .ok_or(ServiceError::InvalidState("disciple power gain overflowed"))?
            .min(power_limit);
    }
    pet.potential = pet
        .potential
        .checked_add(pet_amount)
        .ok_or(ServiceError::InvalidState(
            "disciple potential gain overflowed",
        ))?;

    let master_amount = reduce_for_power(updated.power, pet_amount);
    if master_amount > 0 {
        let limit_index = usize::try_from(updated.limit_power)
            .map_err(|_| ServiceError::InvalidState("power limit is invalid"))?;
        let master_limit = catalog
            .power_limits
            .get(limit_index)
            .ok_or(ServiceError::InvalidState("power limit is missing"))?
            .power;
        if updated.power < master_limit {
            updated.power = updated
                .power
                .checked_add(master_amount)
                .ok_or(ServiceError::InvalidState("master power gain overflowed"))?;
        }
        updated.potential =
            updated
                .potential
                .checked_add(master_amount)
                .ok_or(ServiceError::InvalidState(
                    "master potential gain overflowed",
                ))?;
    }
    let task_update = advance_power_task(catalog, &mut updated, now_ms)?;
    *master = updated;
    Ok(Some(PetProgressionOutcome {
        pet_amount,
        master_amount,
        task_update,
    }))
}

#[must_use]
pub fn encode_power_potential_gain(amount: i64) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(2);
    writer.write_stat_i64(amount);
    writer.into_message(-3)
}

fn calculate_mob_progression(
    catalog: &GameCatalog,
    actor: ProgressionActor<'_>,
    source: MobProgressionSource,
    now_ms: u64,
) -> Result<i64, ServiceError> {
    if source.mob_max_hp <= 0 || source.mob_max_potential < 0 || source.damage < 0 {
        return Err(ServiceError::InvalidState(
            "mob progression input is invalid",
        ));
    }
    validate_modifiers(source.modifiers)?;
    if source.map_type == 3 {
        return Ok(0);
    }

    let limit_index = usize::try_from(actor.limit_power)
        .map_err(|_| ServiceError::InvalidState("power limit is invalid"))?;
    let power_limit = catalog
        .power_limits
        .get(limit_index)
        .or_else(|| catalog.power_limits.last())
        .map_or(i64::MAX, |limit| limit.power);
    if actor.power >= power_limit && actor.pet_master.is_none() {
        return Ok(0);
    }

    let mut amount = base_mob_progression(actor.power, source);
    amount = apply_equipment_progression(amount, actor.equipment);
    if source.modifiers.flag != 0 {
        amount = apply_percent(amount, if source.modifiers.flag == 8 { 10 } else { 5 });
    }

    let base = amount;
    amount = apply_actor_progression_modifiers(amount, base, actor, source.modifiers, now_ms);
    amount = apply_world_progression_multipliers(amount, source);
    amount = reduce_for_power(actor.power, amount).max(map_tnsm_factor(source.map_id));
    Ok(amount)
}

fn validate_modifiers(modifiers: MobProgressionModifiers) -> Result<(), ServiceError> {
    if modifiers.server_rate == 0
        || modifiers.event_multiplier == 0
        || !matches!(modifiers.holy_water_multiplier, 0 | 2 | 5 | 7 | 10 | 15)
    {
        return Err(ServiceError::InvalidState(
            "mob progression modifiers are invalid",
        ));
    }
    Ok(())
}

fn base_mob_progression(power: i64, source: MobProgressionSource) -> i64 {
    let mut level_difference =
        i16::from(java_player_level(power)).saturating_sub(i16::from(source.mob_level));
    if power < 80_000_000_000 || is_treasure_map(source.map_id) {
        level_difference = 0;
    }

    let mut amount = if source.mob_max_hp > 0 {
        (i128::from(source.damage) * i128::from(source.mob_max_potential)
            / i128::from(source.mob_max_hp))
        .clamp(1, i128::from(i64::MAX)) as i64
    } else {
        1
    };
    if level_difference >= 0 {
        for _ in 0..level_difference {
            let reduction = (amount.saturating_mul(10) / 100).max(1);
            amount = amount.saturating_sub(reduction);
        }
    } else {
        for _ in 0..level_difference.saturating_abs() {
            let bonus = (amount.saturating_mul(10) / 100).max(1);
            amount = amount.saturating_add(bonus);
        }
    }
    amount.max(1)
}

fn apply_actor_progression_modifiers(
    mut amount: i64,
    base: i64,
    actor: ProgressionActor<'_>,
    modifiers: MobProgressionModifiers,
    now_ms: u64,
) -> i64 {
    if actor.charms.active_at(ItemTemplateId(213), now_ms) {
        amount = amount.saturating_add(base);
    }
    if actor.charms.active_at(ItemTemplateId(671), now_ms) {
        amount = amount.saturating_add(base.saturating_mul(2));
    }
    if actor.charms.active_at(ItemTemplateId(672), now_ms) {
        // The Java source applies tdTriTue4 twice, so the wire-compatible total is x7.
        amount = amount.saturating_add(base.saturating_mul(3));
        amount = amount.saturating_add(base.saturating_mul(3));
    }
    if modifiers.chibi_type == Some(2) {
        amount = amount.saturating_add(base.saturating_mul(2));
    }
    if modifiers.has_effect(MobProgressionModifiers::VIP) {
        amount = amount.saturating_add(base.saturating_mul(3));
    }
    if modifiers.has_effect(MobProgressionModifiers::DEMON_TAIL) {
        amount = amount.saturating_add(base.saturating_mul(2));
    }
    if modifiers.has_effect(MobProgressionModifiers::MASK) {
        amount = amount.saturating_add(base.saturating_mul(5) / 100);
    }
    if modifiers.holy_water_multiplier > 0 {
        amount =
            amount.saturating_add(base.saturating_mul(i64::from(modifiers.holy_water_multiplier)));
    }
    let activation = activation_set_bonuses(actor.equipment);
    if activation.potential_multiplier > 0 {
        amount =
            amount.saturating_add(base.saturating_mul(i64::from(activation.potential_multiplier)));
    }
    if modifiers.has_effect(MobProgressionModifiers::SATELLITE_INTELLIGENT) {
        amount = amount.saturating_add(base / 5);
    }
    if modifiers.intrinsic_bonus_percent != 0 {
        amount = apply_percent(amount, i64::from(modifiers.intrinsic_bonus_percent));
    }
    if actor.power >= 60_000_000_000 {
        amount = amount.saturating_sub(amount.saturating_mul(80) / 100);
    }
    if let Some(master) = actor.pet_master {
        if master.charms.active_at(ItemTemplateId(522), now_ms) {
            amount = amount.saturating_add(base.saturating_mul(2));
        }
        if modifiers.has_effect(MobProgressionModifiers::PET_DOUBLE) {
            amount = amount.saturating_add(base.saturating_mul(2));
        }
        let pet_bonus = pet_progression_bonus_percent(master.equipment);
        if pet_bonus > 0 {
            amount =
                amount.saturating_add(base.saturating_mul(pet_bonus.saturating_add(100)) / 100);
        }
    }
    amount
}

fn apply_world_progression_multipliers(mut amount: i64, source: MobProgressionSource) -> i64 {
    amount = amount.saturating_mul(i64::from(source.modifiers.event_multiplier));
    if is_five_mountains_map(source.map_id) {
        amount = amount.saturating_mul(3);
    }
    if is_treasure_map(source.map_id) {
        amount = amount.saturating_mul(10);
    }
    let map_factor = map_tnsm_factor(source.map_id);
    amount = amount.saturating_mul(map_factor);
    amount = amount.saturating_mul(i64::from(source.modifiers.server_rate));
    amount
}

const fn map_tnsm_factor(map_id: MapId) -> i64 {
    let base = match map_id.0 {
        105..=110 => 2,
        155 | 165 | 167 => 3,
        _ => 1,
    };
    base * 5
}

pub(crate) fn apply_equipment_progression(mut amount: i64, equipment: &[ItemStack]) -> i64 {
    let last_slot = equipment.iter().map(|item| item.slot).max();
    for slot in 0..=last_slot.unwrap_or_default() {
        let Some(item) = equipment.iter().find(|item| item.slot == slot) else {
            continue;
        };
        for option in &item.options {
            if matches!(option.option_id, 88 | 101 | 156) {
                amount = apply_percent(amount, i64::from(option.param));
            }
        }
    }
    amount
}

fn pet_progression_bonus_percent(equipment: &[ItemStack]) -> i64 {
    equipment
        .iter()
        .flat_map(|item| &item.options)
        .filter(|option| option.option_id == 160)
        .fold(0_i64, |total, option| {
            total.saturating_add(i64::from(option.param))
        })
}

fn apply_percent(value: i64, percent: i64) -> i64 {
    value.saturating_add(value.saturating_mul(percent) / 100)
}

fn reduce_for_power(power: i64, amount: i64) -> i64 {
    let mut reduced = amount.saturating_mul(75) / 100;
    if power >= 150_000_000_000 {
        reduced /= 60;
    } else if power >= 130_000_000_000 {
        reduced /= 55;
    } else if power >= 100_000_000_000 {
        reduced /= 50;
    } else if power >= 80_000_000_000 {
        reduced /= 40;
    } else if power >= 60_000_000_000 {
        reduced /= 35;
    } else if power >= 40_000_000_000 {
        reduced /= 30;
    }
    reduced.max(1)
}

fn java_player_level(power: i64) -> i8 {
    const THRESHOLDS: [i64; 20] = [
        3_000,
        15_000,
        40_000,
        90_000,
        170_000,
        340_000,
        700_000,
        1_500_000,
        15_000_000,
        150_000_000,
        1_500_000_000,
        5_000_000_000,
        10_000_000_000,
        40_000_000_000,
        50_010_000_000,
        60_010_000_000,
        70_010_000_000,
        80_010_000_000,
        100_010_000_000,
        11_100_010_000_000,
    ];
    i8::try_from(THRESHOLDS.partition_point(|threshold| power >= *threshold)).unwrap_or(20)
}

fn is_treasure_map(map_id: MapId) -> bool {
    matches!(map_id.0, 135..=138)
}

fn is_five_mountains_map(map_id: MapId) -> bool {
    matches!(map_id.0, 122..=124)
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("pet_mob_equipment_progression_tests.rs");
    use nro_data::PowerLimitTemplate;
    use nro_domain::{AccountId, Gender, ItemOption, ItemTemplateId, PetSnapshot};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(19),
                name: "mobgain".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        repository.load_by_account(AccountId(19)).unwrap().unwrap()
    }

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.power_limits.push(PowerLimitTemplate {
            id: 1,
            power: 18_000_000_000,
            hp: 220_000,
            mp: 220_000,
            damage: 11_000,
            defense: 550,
            critical: 5,
        });
        catalog
    }

    fn source() -> MobProgressionSource {
        MobProgressionSource {
            map_id: MapId(0),
            map_type: 0,
            mob_level: 0,
            mob_max_hp: 1_000,
            mob_max_potential: 500,
            damage: 100,
            modifiers: MobProgressionModifiers::default(),
        }
    }

    fn progression_item(options: &[(i16, i32)]) -> ItemStack {
        ItemStack {
            slot: 0,
            template_id: ItemTemplateId(1),
            quantity: 1,
            options: options
                .iter()
                .map(|(option_id, param)| ItemOption {
                    option_id: *option_id,
                    param: *param,
                })
                .collect(),
            created_at_ms: 0,
        }
    }

    #[test]
    fn wide_stats_mob_progression_does_not_cap_base_rewards_or_overflow_product() {
        let mut reward = source();
        reward.mob_max_hp = 10_000_000_000;
        reward.mob_max_potential = 8_000_000_000;
        reward.damage = 10_000_000_000;
        assert_eq!(base_mob_progression(0, reward), 8_000_000_000);
        let mut player = player();
        let old_power = player.power;
        let old_potential = player.potential;
        let outcome = apply_mob_progression(&catalog(), &mut player, reward, 1)
            .unwrap()
            .unwrap();
        assert!(outcome.amount > i64::from(i32::MAX));
        assert_eq!(player.power, old_power + outcome.amount);
        assert_eq!(player.potential, old_potential + outcome.amount);
    }

    #[test]
    fn wide_stats_power_potential_gain_packet_matches_the_64_bit_gain() {
        let message = encode_power_potential_gain(5_000_000_000);
        assert_eq!(message.payload.len(), 5);
        let wide = message.with_wide_stats();
        let mut reader = wide.reader();
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_i64().unwrap(), 5_000_000_000);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn wisdom_charms_match_the_java_stacking_order() {
        let catalog = catalog();

        let mut normal = player();
        let normal_gain = apply_mob_progression(&catalog, &mut normal, source(), 1)
            .unwrap()
            .unwrap();
        assert_eq!(normal_gain.amount, 187);

        let mut wisdom = player();
        wisdom.charms.wisdom_until_ms = 2;
        let wisdom_gain = apply_mob_progression(&catalog, &mut wisdom, source(), 1)
            .unwrap()
            .unwrap();
        assert_eq!(wisdom_gain.amount, 375);

        let mut wisdom_x3 = player();
        wisdom_x3.charms.wisdom_x3_until_ms = 2;
        let wisdom_x3_gain = apply_mob_progression(&catalog, &mut wisdom_x3, source(), 1)
            .unwrap()
            .unwrap();
        assert_eq!(wisdom_x3_gain.amount, 562);

        let mut wisdom_x4 = player();
        wisdom_x4.charms.wisdom_x4_until_ms = 2;
        let wisdom_x4_gain = apply_mob_progression(&catalog, &mut wisdom_x4, source(), 1)
            .unwrap()
            .unwrap();
        assert_eq!(wisdom_x4_gain.amount, 1_312);
    }

    #[test]
    fn equipment_and_flag_progression_follow_java_integer_order() {
        let catalog = catalog();
        let mut player = player();
        player.equipment = vec![progression_item(&[(88, 10), (101, 20), (156, 30)])];
        let mut source = source();
        source.modifiers.flag = 8;

        let outcome = apply_mob_progression(&catalog, &mut player, source, 1)
            .unwrap()
            .unwrap();

        assert_eq!(outcome.amount, 348);
    }

    #[test]
    fn transient_progression_modifiers_keep_the_java_application_order() {
        let catalog = catalog();
        let mut player = player();
        let mut source = source();
        source.modifiers = MobProgressionModifiers::default()
            .with_chibi_type(Some(2))
            .with_vip(true)
            .with_demon_tail(true)
            .with_mask(true)
            .with_holy_water_multiplier(2)
            .with_satellite_intelligent(true)
            .with_intrinsic_bonus_percent(10)
            .with_event_multiplier(2)
            .with_server_rate(2);

        let outcome = apply_mob_progression(&catalog, &mut player, source, 1)
            .unwrap()
            .unwrap();

        assert_eq!(outcome.amount, 8_445);
    }

    #[test]
    fn mob_progression_updates_power_and_potential_atomically() {
        let catalog = catalog();
        let mut player = player();
        let power_before = player.power;
        let potential_before = player.potential;
        let outcome = apply_mob_progression(&catalog, &mut player, source(), 1)
            .unwrap()
            .unwrap();
        assert_eq!(player.power, power_before + outcome.amount);
        assert_eq!(player.potential, potential_before + outcome.amount);

        player.power = catalog.power_limits[0].power;
        let before = player.clone();
        assert_eq!(
            apply_mob_progression(&catalog, &mut player, source(), 1).unwrap(),
            None
        );
        assert_eq!(player, before);
    }

    #[test]
    fn five_mountains_and_training_map_rules_match_java() {
        let catalog = catalog();
        let mut mountains = player();
        let mut mountain_source = source();
        mountain_source.map_id = MapId(122);
        let outcome = apply_mob_progression(&catalog, &mut mountains, mountain_source, 1)
            .unwrap()
            .unwrap();
        assert_eq!(outcome.amount, 562);

        let mut training = player();
        let mut training_source = source();
        training_source.map_type = 3;
        assert_eq!(
            apply_mob_progression(&catalog, &mut training, training_source, 1).unwrap(),
            None
        );
    }

    #[test]
    fn power_potential_packet_matches_java_command_minus_three() {
        assert_eq!(
            encode_power_potential_gain(262),
            Message::new(-3, vec![2, 0, 0, 1, 6])
        );
    }

    #[test]
    fn disciple_progression_updates_pet_and_master_with_charm_522() {
        fn pet() -> PetSnapshot {
            PetSnapshot {
                type_pet: 0,
                gender: 0,
                name: "Disciple".to_owned(),
                fusion_type: 0,
                fusion_remaining_ms: 0,
                status: 2,
                limit_power: 0,
                power: 1_000,
                potential: 0,
                stamina: 1_000,
                max_stamina: 1_000,
                base_hp: 100,
                base_mp: 100,
                base_damage: 10,
                base_defense: 1,
                base_critical: 1,
                point_state: nro_domain::PointCalculationState::default(),
                hp: 100,
                mp: 100,
                equipment: Vec::new(),
                equipment_capacity: 0,
                equipment_slot_created_at_ms: Vec::new(),
                skills: Vec::new(),
            }
        }

        let catalog = catalog();
        let mut normal = player();
        normal.pet = Some(pet());
        let normal_power_before = normal.power;
        let normal_outcome = apply_pet_mob_progression(&catalog, &mut normal, source(), 1)
            .unwrap()
            .unwrap();
        assert_eq!(normal_outcome.pet_amount, 187);
        assert_eq!(normal_outcome.master_amount, 140);
        assert_eq!(normal.pet.as_ref().unwrap().power, 1_187);
        assert_eq!(normal.power, normal_power_before + 140);

        let mut charmed = player();
        charmed.pet = Some(pet());
        charmed.charms.disciple_until_ms = 2;
        let charmed_power_before = charmed.power;
        let charmed_outcome = apply_pet_mob_progression(&catalog, &mut charmed, source(), 1)
            .unwrap()
            .unwrap();
        assert_eq!(charmed_outcome.pet_amount, 562);
        assert_eq!(charmed_outcome.master_amount, 421);
        assert_eq!(charmed.pet.as_ref().unwrap().power, 1_562);
        assert_eq!(charmed.power, charmed_power_before + 421);
    }

    #[test]
    fn disciple_equipment_and_master_option_160_modify_pet_progression() {
        let catalog = catalog();
        let mut master = player();
        master.equipment = vec![progression_item(&[(160, 20)])];
        master.charms.disciple_until_ms = 2;
        let mut pet = PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 2,
            limit_power: 0,
            power: 1_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 1,
            base_critical: 1,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: vec![progression_item(&[(101, 20)])],
            equipment_capacity: 1,
            equipment_slot_created_at_ms: vec![0],
            skills: Vec::new(),
        };
        pet.equipment[0].slot = 0;
        master.pet = Some(pet);
        let mut source = source();
        source.mob_max_potential = 5_000;
        source.modifiers = source.modifiers.with_pet_double(true);

        let outcome = apply_pet_mob_progression(&catalog, &mut master, source, 1)
            .unwrap()
            .unwrap();

        assert_eq!(outcome.pet_amount, 13_950);
        assert_eq!(outcome.master_amount, 10_462);
    }

    #[test]
    fn disciple_charm_is_applied_after_the_java_high_power_penalty() {
        let mut catalog = GameCatalog::default();
        catalog.power_limits.push(PowerLimitTemplate {
            id: 1,
            power: 200_000_000_000,
            hp: 1,
            mp: 1,
            damage: 1,
            defense: 1,
            critical: 1,
        });
        let mut master = player();
        master.charms.disciple_until_ms = 2;
        let mut pet = PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 2,
            limit_power: 0,
            power: 60_000_000_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 1,
            base_critical: 1,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: Vec::new(),
        };
        pet.refresh_derived_vitals();
        master.pet = Some(pet);
        let mut source = source();
        source.mob_level = 15;
        source.mob_max_potential = 5_000;

        let outcome = apply_pet_mob_progression(&catalog, &mut master, source, 1)
            .unwrap()
            .unwrap();

        assert_eq!(outcome.pet_amount, 117);
    }

    #[test]
    fn goten_activation_set_adds_five_times_original_potential() {
        let equipment = (0..5_u16)
            .map(|slot| ItemStack {
                slot,
                template_id: nro_domain::ItemTemplateId(i16::try_from(slot).unwrap()),
                quantity: 1,
                options: vec![nro_domain::ItemOption {
                    option_id: 263, // Goten set
                    param: 0,
                }],
                created_at_ms: 0,
            })
            .collect::<Vec<_>>();

        let base_amount = 100;
        let actor = ProgressionActor {
            power: 10_000,
            limit_power: 0,
            charms: CharmState::default(),
            equipment: &equipment,
            pet_master: None,
        };
        let modified = apply_actor_progression_modifiers(
            base_amount,
            base_amount,
            actor,
            MobProgressionModifiers::default(),
            0,
        );
        // Base 100 + 5 * 100 = 600
        assert_eq!(modified, 600);
    }

    #[test]
    fn server_rate_five_multiplies_progression_five_fold() {
        let catalog = catalog();
        let mut player1 = player();
        let mut player2 = player();
        let mut source_x1 = source();
        source_x1.mob_level = 15;
        source_x1.mob_max_potential = 5_000;
        source_x1.modifiers.server_rate = 1;

        let mut source_x5 = source_x1;
        source_x5.modifiers.server_rate = 5;

        let res_x1 = apply_mob_progression(&catalog, &mut player1, source_x1, 1)
            .unwrap()
            .unwrap();
        let res_x5 = apply_mob_progression(&catalog, &mut player2, source_x5, 1)
            .unwrap()
            .unwrap();

        assert_eq!(res_x5.amount, res_x1.amount * 5);
    }
}
