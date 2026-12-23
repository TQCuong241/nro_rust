use crate::{TaskProgressUpdate, advance_use_potential_task};
use nro_data::{GameCatalog, PowerLimitTemplate};
use nro_domain::{PetSnapshot, PlayerSnapshot};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PointUpgradeOutcome {
    pub potential_spent: i64,
    pub task_update: TaskProgressUpdate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PointUpgradeError {
    InvalidPoint,
    UnsupportedType,
    MissingPowerLimit,
    LimitReached(&'static str),
    InsufficientPotential,
    ArithmeticOverflow,
}

impl fmt::Display for PointUpgradeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPoint => formatter.write_str("Số điểm nâng cấp phải lớn hơn 0"),
            Self::UnsupportedType => formatter.write_str("Chỉ số không hỗ trợ nâng cấp"),
            Self::MissingPowerLimit => formatter.write_str("Chưa nạp giới hạn sức mạnh"),
            Self::LimitReached(stat) => {
                let name = match *stat {
                    "damage" => "Sức đánh",
                    "defense" => "Giáp",
                    "critical" => "Chí mạng",
                    _ => *stat,
                };
                write!(formatter, "{name} đã đạt giới hạn sức mạnh")
            }
            Self::InsufficientPotential => formatter.write_str("Bạn không đủ tiềm năng"),
            Self::ArithmeticOverflow => {
                formatter.write_str("Giá trị cộng chỉ số vượt quá giới hạn cho phép")
            }
        }
    }
}

impl std::error::Error for PointUpgradeError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PetPointStat {
    Health,
    Energy,
    Damage,
    Defense,
    Critical,
}

impl fmt::Display for PetPointStat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Health => "HP",
            Self::Energy => "KI",
            Self::Damage => "sức đánh",
            Self::Defense => "giáp",
            Self::Critical => "chí mạng",
        })
    }
}

impl TryFrom<i8> for PetPointStat {
    type Error = PetPointUpgradeError;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Health),
            1 => Ok(Self::Energy),
            2 => Ok(Self::Damage),
            3 => Ok(Self::Defense),
            4 => Ok(Self::Critical),
            _ => Err(PetPointUpgradeError::InvalidStatType(value)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PetPointUpgradeOutcome {
    pub stat: PetPointStat,
    pub requested_points: i16,
    pub stat_increase: i64,
    pub potential_spent: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PetPointUpgradeError {
    InvalidAmount(i16),
    InvalidStatType(i8),
    NoPet,
    InvalidPetState,
    MissingPowerLimit(i8),
    LimitReached(PetPointStat),
    InsufficientPotential { required: i64, available: i64 },
    ArithmeticOverflow,
}

impl fmt::Display for PetPointUpgradeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAmount(amount) => {
                write!(
                    formatter,
                    "Số điểm cộng cho đệ tử phải lớn hơn 0, đã nhập {amount}"
                )
            }
            Self::InvalidStatType(stat_type) => {
                write!(formatter, "Chỉ số đệ tử {stat_type} không được hỗ trợ")
            }
            Self::NoPet => formatter.write_str("Bạn chưa có đệ tử"),
            Self::InvalidPetState => formatter.write_str("Dữ liệu đệ tử không hợp lệ"),
            Self::MissingPowerLimit(limit_power) => {
                write!(formatter, "Chưa nạp giới hạn sức mạnh đệ tử {limit_power}")
            }
            Self::LimitReached(stat) => {
                write!(formatter, "Chỉ số {stat} của đệ tử đã đạt giới hạn")
            }
            Self::InsufficientPotential {
                required,
                available,
            } => write!(
                formatter,
                "Đệ tử cần {required} tiềm năng nhưng hiện chỉ có {available}"
            ),
            Self::ArithmeticOverflow => {
                formatter.write_str("Giá trị cộng chỉ số đệ tử vượt quá giới hạn cho phép")
            }
        }
    }
}

impl std::error::Error for PetPointUpgradeError {}

/// Applies Java's `Controller -30/sub 18` pet-stat purchase atomically.
///
/// The requested amount is the client's signed Java `short`. Health and
/// energy gain 20 base points per requested point; the other stats gain the
/// requested amount directly. In particular, manual pet defense upgrades do
/// not use the player-only `point / 2` adjustment in `NPoint.increasePoint`.
pub fn increase_pet_point(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    stat_type: i8,
    point: i16,
) -> Result<PetPointUpgradeOutcome, PetPointUpgradeError> {
    if point <= 0 {
        return Err(PetPointUpgradeError::InvalidAmount(point));
    }
    let stat = PetPointStat::try_from(stat_type)?;
    let pet = player.pet.as_ref().ok_or(PetPointUpgradeError::NoPet)?;
    validate_pet_point_state(pet)?;

    let limit_index = usize::try_from(pet.limit_power)
        .map_err(|_| PetPointUpgradeError::MissingPowerLimit(pet.limit_power))?;
    let limit = catalog
        .power_limits
        .get(limit_index)
        .ok_or(PetPointUpgradeError::MissingPowerLimit(pet.limit_power))?;

    let mut updated = pet.clone();
    let (potential_spent, stat_increase) =
        apply_pet_stat_upgrade(&mut updated, limit, stat, point)?;
    if updated.potential < potential_spent {
        return Err(PetPointUpgradeError::InsufficientPotential {
            required: potential_spent,
            available: updated.potential,
        });
    }
    updated.potential = updated
        .potential
        .checked_sub(potential_spent)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;

    player.pet = Some(updated);
    Ok(PetPointUpgradeOutcome {
        stat,
        requested_points: point,
        stat_increase,
        potential_spent,
    })
}

fn validate_pet_point_state(pet: &PetSnapshot) -> Result<(), PetPointUpgradeError> {
    if pet.potential < 0
        || pet.base_hp < 0
        || pet.base_mp < 0
        || pet.base_damage < 0
        || pet.base_defense < 0
        || pet.base_critical < 0
    {
        return Err(PetPointUpgradeError::InvalidPetState);
    }
    Ok(())
}

fn apply_pet_stat_upgrade(
    pet: &mut PetSnapshot,
    limit: &PowerLimitTemplate,
    stat: PetPointStat,
    point: i16,
) -> Result<(i64, i64), PetPointUpgradeError> {
    match stat {
        PetPointStat::Health => upgrade_pet_health(pet, limit.hp, point),
        PetPointStat::Energy => upgrade_pet_energy(pet, limit.mp, point),
        PetPointStat::Damage => upgrade_pet_damage(pet, limit.damage, point),
        PetPointStat::Defense => upgrade_pet_defense(pet, limit.defense, point),
        PetPointStat::Critical => upgrade_pet_critical(pet, i32::from(limit.critical), point),
    }
}

fn upgrade_pet_health(
    pet: &mut PetSnapshot,
    limit: i64,
    point: i16,
) -> Result<(i64, i64), PetPointUpgradeError> {
    let increase = pet_vital_increase(point)?;
    let cost = pet_linear_cost(pet.base_hp, increase, point)?;
    let new_value = pet
        .base_hp
        .checked_add(increase)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit.min(nro_domain::MAX_GAME_VALUE) {
        return Err(PetPointUpgradeError::LimitReached(PetPointStat::Health));
    }
    pet.base_hp = new_value;
    Ok((cost, increase))
}

fn upgrade_pet_energy(
    pet: &mut PetSnapshot,
    limit: i64,
    point: i16,
) -> Result<(i64, i64), PetPointUpgradeError> {
    let increase = pet_vital_increase(point)?;
    let cost = pet_linear_cost(pet.base_mp, increase, point)?;
    let new_value = pet
        .base_mp
        .checked_add(increase)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit.min(nro_domain::MAX_GAME_VALUE) {
        return Err(PetPointUpgradeError::LimitReached(PetPointStat::Energy));
    }
    pet.base_mp = new_value;
    Ok((cost, increase))
}

fn pet_vital_increase(point: i16) -> Result<i64, PetPointUpgradeError> {
    i64::from(point)
        .checked_mul(20)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)
}

fn pet_linear_cost(base: i64, increase: i64, point: i16) -> Result<i64, PetPointUpgradeError> {
    let series_end = base
        .checked_add(1_000)
        .and_then(|value| value.checked_mul(2))
        .and_then(|value| value.checked_add(increase))
        .and_then(|value| value.checked_sub(20))
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    i64::from(point)
        .checked_mul(series_end)
        .map(|cost| cost / 2)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)
}

fn upgrade_pet_damage(
    pet: &mut PetSnapshot,
    limit: i64,
    point: i16,
) -> Result<(i64, i64), PetPointUpgradeError> {
    let increase = i64::from(point);
    let cost = pet_damage_cost(pet.base_damage, point)?;
    let new_value = pet
        .base_damage
        .checked_add(increase)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit.min(nro_domain::MAX_GAME_VALUE) {
        return Err(PetPointUpgradeError::LimitReached(PetPointStat::Damage));
    }
    pet.base_damage = new_value;
    Ok((cost, increase))
}

fn pet_damage_cost(base_damage: i64, point: i16) -> Result<i64, PetPointUpgradeError> {
    let increase = i64::from(point);
    let series_end = base_damage
        .checked_mul(2)
        .and_then(|value| value.checked_add(increase))
        .and_then(|value| value.checked_sub(1))
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    increase
        .checked_mul(series_end)
        .and_then(|value| value.checked_div(2))
        .and_then(|value| value.checked_mul(100))
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)
}

pub(crate) fn auto_increase_pet_points(
    catalog: &GameCatalog,
    pet: &mut PetSnapshot,
    random: &mut crate::item_use::RewardRng,
    rounds: usize,
) -> Result<usize, PetPointUpgradeError> {
    validate_pet_point_state(pet)?;
    let limit = usize::try_from(pet.limit_power)
        .ok()
        .and_then(|index| catalog.power_limits.get(index))
        .ok_or(PetPointUpgradeError::MissingPowerLimit(pet.limit_power))?;
    let mut upgrades = 0;
    for _ in 0..rounds {
        if pet.potential <= 0 {
            break;
        }
        let first_stat = random.range_i32(0, 2);
        let requested = i16::try_from(random.range_i32(1, 100)).unwrap_or(1);
        let mut upgraded = false;
        for offset in 0..3 {
            let stat = PetPointStat::try_from(((first_stat + offset) % 3) as i8)?;
            let (base, cap, step) = match stat {
                PetPointStat::Health => (pet.base_hp, limit.hp, 20),
                PetPointStat::Energy => (pet.base_mp, limit.mp, 20),
                PetPointStat::Damage => (pet.base_damage, limit.damage, 1),
                _ => unreachable!(),
            };
            let room = cap.saturating_sub(base).max(0) / step;
            let mut low = 0_i16;
            let mut high = requested.min(i16::try_from(room).unwrap_or(i16::MAX));
            while low < high {
                let point = low + (high - low + 1) / 2;
                let cost = match stat {
                    PetPointStat::Damage => pet_damage_cost(base, point),
                    _ => pet_linear_cost(base, pet_vital_increase(point)?, point),
                };
                if cost.is_ok_and(|cost| cost <= pet.potential) {
                    low = point;
                } else {
                    high = point - 1;
                }
            }
            if low == 0 {
                continue;
            }
            let (cost, _) = apply_pet_stat_upgrade(pet, limit, stat, low)?;
            pet.potential -= cost;
            upgrades += 1;
            upgraded = true;
            break;
        }
        if !upgraded {
            break;
        }
    }
    Ok(upgrades)
}

fn upgrade_pet_defense(
    pet: &mut PetSnapshot,
    limit: i64,
    point: i16,
) -> Result<(i64, i64), PetPointUpgradeError> {
    let increase = i64::from(point);
    let cost = i64::from(pet.base_defense)
        .checked_add(5)
        .and_then(|value| value.checked_mul(100_000))
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    let new_value = pet
        .base_defense
        .checked_add(increase)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit.min(nro_domain::MAX_GAME_VALUE) {
        return Err(PetPointUpgradeError::LimitReached(PetPointStat::Defense));
    }
    pet.base_defense = new_value;
    Ok((cost, i64::from(increase)))
}

fn upgrade_pet_critical(
    pet: &mut PetSnapshot,
    limit: i32,
    point: i16,
) -> Result<(i64, i64), PetPointUpgradeError> {
    let exponent =
        u32::try_from(pet.base_critical).map_err(|_| PetPointUpgradeError::InvalidPetState)?;
    let cost = 5_i64
        .checked_pow(exponent)
        .and_then(|multiplier| multiplier.checked_mul(50_000_000))
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    let increase = i32::from(point);
    let new_value = pet
        .base_critical
        .checked_add(increase)
        .ok_or(PetPointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit {
        return Err(PetPointUpgradeError::LimitReached(PetPointStat::Critical));
    }
    pet.base_critical = new_value;
    Ok((cost, i64::from(increase)))
}

pub fn increase_player_point(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    stat_type: i8,
    point: i16,
    now_ms: u64,
) -> Result<PointUpgradeOutcome, PointUpgradeError> {
    validate_point_request(stat_type, point)?;
    let limit_index =
        usize::try_from(player.limit_power).map_err(|_| PointUpgradeError::MissingPowerLimit)?;
    let limit = catalog
        .power_limits
        .get(limit_index)
        .or_else(|| catalog.power_limits.last())
        .ok_or(PointUpgradeError::MissingPowerLimit)?;

    let mut updated = player.clone();
    let potential_spent = apply_stat_upgrade(&mut updated, limit, stat_type, point)?;

    if updated.potential < potential_spent {
        return Err(PointUpgradeError::InsufficientPotential);
    }
    updated.potential -= potential_spent;
    updated.refresh_derived_vitals();
    let task_update = advance_use_potential_task(catalog, &mut updated, now_ms)
        .map_err(|_| PointUpgradeError::ArithmeticOverflow)?;
    *player = updated;
    Ok(PointUpgradeOutcome {
        potential_spent,
        task_update,
    })
}

fn validate_point_request(stat_type: i8, point: i16) -> Result<(), PointUpgradeError> {
    if point <= 0 {
        return Err(PointUpgradeError::InvalidPoint);
    }
    if !(0..=4).contains(&stat_type) {
        return Err(PointUpgradeError::UnsupportedType);
    }
    Ok(())
}

fn apply_stat_upgrade(
    player: &mut PlayerSnapshot,
    limit: &PowerLimitTemplate,
    stat_type: i8,
    point: i16,
) -> Result<i64, PointUpgradeError> {
    match stat_type {
        0 => upgrade_hp(player, limit.hp, point),
        1 => upgrade_mp(player, limit.mp, point),
        2 => upgrade_damage(player, limit.damage, point),
        3 => upgrade_defense(player, limit.defense, point),
        4 => upgrade_critical(player, limit.critical, point),
        _ => Err(PointUpgradeError::UnsupportedType),
    }
}

fn upgrade_hp(
    player: &mut PlayerSnapshot,
    limit: i64,
    point: i16,
) -> Result<i64, PointUpgradeError> {
    let points = i64::from(point)
        .checked_mul(20)
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    let new_value = player
        .base_hp
        .checked_add(points)
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit.min(nro_domain::MAX_GAME_VALUE) {
        return Err(PointUpgradeError::LimitReached("HP"));
    }
    let cost = java_linear_cost(player.base_hp, points, point)?;
    player.base_hp = new_value;
    Ok(cost)
}

fn upgrade_mp(
    player: &mut PlayerSnapshot,
    limit: i64,
    point: i16,
) -> Result<i64, PointUpgradeError> {
    let points = i64::from(point)
        .checked_mul(20)
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    let new_value = player
        .base_mp
        .checked_add(points)
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit.min(nro_domain::MAX_GAME_VALUE) {
        return Err(PointUpgradeError::LimitReached("KI"));
    }
    let cost = java_linear_cost(player.base_mp, points, point)?;
    player.base_mp = new_value;
    Ok(cost)
}

fn java_linear_cost(base: i64, points: i64, point: i16) -> Result<i64, PointUpgradeError> {
    i64::from(point)
        .checked_mul(
            2_i64
                .checked_mul(
                    base.checked_add(1_000)
                        .ok_or(PointUpgradeError::ArithmeticOverflow)?,
                )
                .ok_or(PointUpgradeError::ArithmeticOverflow)?
                .checked_add(points)
                .ok_or(PointUpgradeError::ArithmeticOverflow)?
                .checked_sub(20)
                .ok_or(PointUpgradeError::ArithmeticOverflow)?,
        )
        .ok_or(PointUpgradeError::ArithmeticOverflow)
        .map(|cost| cost / 2)
}

fn upgrade_damage(
    player: &mut PlayerSnapshot,
    limit: i64,
    point: i16,
) -> Result<i64, PointUpgradeError> {
    let points = i64::from(point);
    let new_value = player
        .base_damage
        .checked_add(points)
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    if new_value > limit.min(nro_domain::MAX_GAME_VALUE) {
        return Err(PointUpgradeError::LimitReached("damage"));
    }
    let cost = points
        .checked_mul(
            2_i64
                .checked_mul(player.base_damage)
                .ok_or(PointUpgradeError::ArithmeticOverflow)?
                .checked_add(points)
                .ok_or(PointUpgradeError::ArithmeticOverflow)?
                .checked_sub(1)
                .ok_or(PointUpgradeError::ArithmeticOverflow)?,
        )
        .and_then(|cost| cost.checked_div(2))
        .and_then(|cost| cost.checked_mul(100))
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    player.base_damage = new_value;
    Ok(cost)
}

fn upgrade_defense(
    player: &mut PlayerSnapshot,
    limit: i64,
    point: i16,
) -> Result<i64, PointUpgradeError> {
    let points = i64::from(point);
    if i64::from(player.base_defense)
        .checked_add(points)
        .ok_or(PointUpgradeError::ArithmeticOverflow)?
        > limit.min(nro_domain::MAX_GAME_VALUE)
    {
        return Err(PointUpgradeError::LimitReached("defense"));
    }
    let cost = i64::from(
        player
            .base_defense
            .checked_add(5)
            .ok_or(PointUpgradeError::ArithmeticOverflow)?,
    )
    .checked_mul(100_000)
    .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    let applied = (point / 2).max(1);
    player.base_defense = player
        .base_defense
        .checked_add(i64::from(applied))
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    Ok(cost)
}

fn upgrade_critical(
    player: &mut PlayerSnapshot,
    limit: i8,
    point: i16,
) -> Result<i64, PointUpgradeError> {
    let new_value = i64::from(player.base_critical)
        .checked_add(i64::from(point))
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    if new_value > i64::from(limit) {
        return Err(PointUpgradeError::LimitReached("critical"));
    }
    let exponent = u32::try_from(player.base_critical.max(0)).unwrap_or_default();
    let cost = 50_000_000_i64
        .checked_mul(
            5_i64
                .checked_pow(exponent)
                .ok_or(PointUpgradeError::ArithmeticOverflow)?,
        )
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    player.base_critical = player
        .base_critical
        .checked_add(i32::from(point))
        .ok_or(PointUpgradeError::ArithmeticOverflow)?;
    Ok(cost)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::PowerLimitTemplate;
    use nro_domain::{AccountId, Gender, MainTaskProgress, PetSnapshot};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(9),
                name: "points".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        repository.load_by_account(AccountId(9)).unwrap().unwrap()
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

    fn pet() -> PetSnapshot {
        PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 1,
            limit_power: 0,
            power: 2_000,
            potential: 1_000_000_000,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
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

    fn player_with_pet() -> PlayerSnapshot {
        let mut player = player();
        player.pet = Some(pet());
        player
    }

    #[test]
    fn wide_stats_manual_player_and_pet_upgrades_work_above_two_billion() {
        let mut catalog = catalog();
        let limit = &mut catalog.power_limits[0];
        limit.hp = i64::MAX;
        limit.mp = i64::MAX;
        limit.damage = i64::MAX;
        limit.defense = i64::MAX;
        for stat_type in 0..=3 {
            let mut owner = player_with_pet();
            owner.potential = 1_000_000_000_000_000_000;
            owner.base_hp = 3_000_000_000;
            owner.base_mp = 3_000_000_000;
            owner.base_damage = 3_000_000_000;
            owner.base_defense = 3_000_000_000;
            let upgraded = increase_player_point(&catalog, &mut owner, stat_type, 1, 0).unwrap();
            assert!(upgraded.potential_spent > 0);
            assert_eq!(
                owner.potential,
                1_000_000_000_000_000_000 - upgraded.potential_spent
            );
            let values = [
                owner.base_hp,
                owner.base_mp,
                owner.base_damage,
                owner.base_defense,
            ];
            assert_eq!(
                values[stat_type as usize],
                3_000_000_000 + if stat_type < 2 { 20 } else { 1 }
            );

            let disciple = owner.pet.as_mut().unwrap();
            disciple.potential = 1_000_000_000_000_000_000;
            disciple.base_hp = 3_000_000_000;
            disciple.base_mp = 3_000_000_000;
            disciple.base_damage = 3_000_000_000;
            disciple.base_defense = 3_000_000_000;
            let upgraded = increase_pet_point(&catalog, &mut owner, stat_type, 1).unwrap();
            let disciple = owner.pet.as_ref().unwrap();
            assert_eq!(
                disciple.potential,
                1_000_000_000_000_000_000 - upgraded.potential_spent
            );
            let values = [
                disciple.base_hp,
                disciple.base_mp,
                disciple.base_damage,
                disciple.base_defense,
            ];
            assert_eq!(
                values[stat_type as usize],
                3_000_000_000 + if stat_type < 2 { 20 } else { 1 }
            );
        }
    }

    #[test]
    fn wide_stats_upgrades_reach_two_trillion_and_reject_next_purchase_atomically() {
        let mut catalog = catalog();
        catalog.power_limits[0].hp = nro_domain::MAX_GAME_VALUE;
        catalog.power_limits[0].mp = nro_domain::MAX_GAME_VALUE;
        catalog.power_limits[0].damage = nro_domain::MAX_GAME_VALUE;
        for stat_type in 0..=2 {
            let step = if stat_type < 2 { 20 } else { 1 };
            let mut owner = player_with_pet();
            owner.potential = i64::MAX;
            owner.base_hp = nro_domain::MAX_GAME_VALUE - step;
            owner.base_mp = nro_domain::MAX_GAME_VALUE - step;
            owner.base_damage = nro_domain::MAX_GAME_VALUE - step;
            increase_player_point(&catalog, &mut owner, stat_type, 1, 0).unwrap();
            assert_eq!(
                [owner.base_hp, owner.base_mp, owner.base_damage][stat_type as usize],
                nro_domain::MAX_GAME_VALUE
            );
            let before = owner.clone();
            assert!(increase_player_point(&catalog, &mut owner, stat_type, 1, 0).is_err());
            assert_eq!(owner, before);
            let disciple = owner.pet.as_mut().unwrap();
            disciple.potential = i64::MAX;
            disciple.base_hp = nro_domain::MAX_GAME_VALUE - step;
            disciple.base_mp = nro_domain::MAX_GAME_VALUE - step;
            disciple.base_damage = nro_domain::MAX_GAME_VALUE - step;
            increase_pet_point(&catalog, &mut owner, stat_type, 1).unwrap();
            let disciple = owner.pet.as_ref().unwrap();
            assert_eq!(
                [disciple.base_hp, disciple.base_mp, disciple.base_damage][stat_type as usize],
                nro_domain::MAX_GAME_VALUE
            );
            let before = owner.clone();
            assert!(increase_pet_point(&catalog, &mut owner, stat_type, 1).is_err());
            assert_eq!(owner, before);
        }
    }

    #[test]
    fn wide_stats_above_ceiling_damage_upgrades_fail_without_spending() {
        let mut player = player();
        player.base_damage = i64::MAX / 4;
        player.potential = i64::MAX;
        let before = player.clone();
        let mut catalog = catalog();
        catalog.power_limits[0].damage = i64::MAX;
        assert_eq!(
            increase_player_point(&catalog, &mut player, 2, 1, 0),
            Err(PointUpgradeError::LimitReached("damage"))
        );
        assert_eq!(player, before);
    }

    #[test]
    fn stat_upgrade_matches_java_cost_and_advances_potential_task_atomically() {
        let mut catalog = catalog();
        catalog.tasks.insert(
            3,
            nro_data::TaskMainTemplate {
                id: 3,
                name: "Potential".to_owned(),
                detail: String::new(),
                power_potential_reward: 0,
                sub_tasks: vec![nro_data::TaskSubTemplate {
                    name: "Spend".to_owned(),
                    max_count: 1,
                    notify: String::new(),
                    npc_id: -1,
                    map_id: -1,
                }],
            },
        );
        catalog.tasks.insert(
            4,
            nro_data::TaskMainTemplate {
                id: 4,
                name: "Next".to_owned(),
                detail: String::new(),
                power_potential_reward: 0,
                sub_tasks: vec![nro_data::TaskSubTemplate {
                    name: "Next".to_owned(),
                    max_count: 1,
                    notify: String::new(),
                    npc_id: -1,
                    map_id: -1,
                }],
            },
        );
        let mut player = player();
        player.main_task = MainTaskProgress {
            id: 3,
            index: 0,
            count: 0,
            last_updated_at_ms: 7,
        };
        player.base_damage = 10;
        player.potential = 10_000;
        let outcome = increase_player_point(&catalog, &mut player, 2, 2, 123).unwrap();
        assert_eq!(outcome.potential_spent, 2_100);
        assert_eq!(player.base_damage, 12);
        assert_eq!(player.potential, 7_900);
        assert_eq!(outcome.task_update, TaskProgressUpdate::NextMainTask);
    }

    #[test]
    fn stat_upgrade_rolls_back_when_potential_is_insufficient_or_limit_is_reached() {
        let catalog = catalog();
        let mut player = player();
        player.base_damage = 10;
        player.potential = 1;
        let before = player.clone();
        assert_eq!(
            increase_player_point(&catalog, &mut player, 2, 2, 123),
            Err(PointUpgradeError::InsufficientPotential)
        );
        assert_eq!(player, before);

        player.potential = 1_000_000;
        player.base_damage = 11_000;
        assert_eq!(
            increase_player_point(&catalog, &mut player, 2, 1, 123),
            Err(PointUpgradeError::LimitReached("damage"))
        );
    }

    #[test]
    fn pet_stat_upgrades_match_java_costs_and_manual_defense_behavior() {
        let catalog = catalog();

        let mut health = player_with_pet();
        let health_outcome = increase_pet_point(&catalog, &mut health, 0, 2).unwrap();
        assert_eq!(
            health_outcome,
            PetPointUpgradeOutcome {
                stat: PetPointStat::Health,
                requested_points: 2,
                stat_increase: 40,
                potential_spent: 2_220,
            }
        );
        assert_eq!(health.pet.as_ref().unwrap().base_hp, 140);
        assert_eq!(health.pet.as_ref().unwrap().potential, 999_997_780);

        let mut energy = player_with_pet();
        let energy_outcome = increase_pet_point(&catalog, &mut energy, 1, 2).unwrap();
        assert_eq!(energy_outcome.potential_spent, 2_220);
        assert_eq!(energy_outcome.stat_increase, 40);
        assert_eq!(energy.pet.as_ref().unwrap().base_mp, 140);

        let mut damage = player_with_pet();
        let damage_outcome = increase_pet_point(&catalog, &mut damage, 2, 2).unwrap();
        assert_eq!(damage_outcome.potential_spent, 2_100);
        assert_eq!(damage_outcome.stat_increase, 2);
        assert_eq!(damage.pet.as_ref().unwrap().base_damage, 12);

        let mut defense = player_with_pet();
        let defense_outcome = increase_pet_point(&catalog, &mut defense, 3, 3).unwrap();
        assert_eq!(defense_outcome.potential_spent, 500_000);
        assert_eq!(defense_outcome.stat_increase, 3);
        assert_eq!(defense.pet.as_ref().unwrap().base_defense, 3);

        let mut critical = player_with_pet();
        let critical_outcome = increase_pet_point(&catalog, &mut critical, 4, 2).unwrap();
        assert_eq!(critical_outcome.potential_spent, 250_000_000);
        assert_eq!(critical_outcome.stat_increase, 2);
        assert_eq!(critical.pet.as_ref().unwrap().base_critical, 3);
    }

    #[test]
    fn pet_stat_upgrade_rejects_invalid_amount_and_type_without_mutation() {
        let catalog = catalog();
        let mut player = player_with_pet();
        let before = player.clone();

        assert_eq!(
            increase_pet_point(&catalog, &mut player, 0, 0),
            Err(PetPointUpgradeError::InvalidAmount(0))
        );
        assert_eq!(player, before);
        assert_eq!(
            increase_pet_point(&catalog, &mut player, 0, -1),
            Err(PetPointUpgradeError::InvalidAmount(-1))
        );
        assert_eq!(player, before);
        assert_eq!(
            increase_pet_point(&catalog, &mut player, 5, 1),
            Err(PetPointUpgradeError::InvalidStatType(5))
        );
        assert_eq!(player, before);
    }

    #[test]
    fn pet_stat_upgrade_rejects_missing_pet_and_exact_missing_limit() {
        let catalog = catalog();
        let mut without_pet = player();
        let before = without_pet.clone();
        assert_eq!(
            increase_pet_point(&catalog, &mut without_pet, 0, 1),
            Err(PetPointUpgradeError::NoPet)
        );
        assert_eq!(without_pet, before);

        let mut missing_limit = player_with_pet();
        missing_limit.pet.as_mut().unwrap().limit_power = 1;
        let before = missing_limit.clone();
        assert_eq!(
            increase_pet_point(&catalog, &mut missing_limit, 0, 1),
            Err(PetPointUpgradeError::MissingPowerLimit(1))
        );
        assert_eq!(missing_limit, before);
    }

    #[test]
    fn pet_stat_upgrade_is_atomic_when_potential_is_insufficient() {
        let catalog = catalog();
        let mut player = player_with_pet();
        player.pet.as_mut().unwrap().potential = 2_099;
        let before = player.clone();

        assert_eq!(
            increase_pet_point(&catalog, &mut player, 2, 2),
            Err(PetPointUpgradeError::InsufficientPotential {
                required: 2_100,
                available: 2_099,
            })
        );
        assert_eq!(player, before);
    }

    #[test]
    fn pet_stat_upgrade_honors_the_cap_at_the_exact_boundary() {
        let catalog = catalog();
        let mut player = player_with_pet();
        let pet = player.pet.as_mut().unwrap();
        pet.base_defense = 548;
        pet.potential = 100_000_000;

        let outcome = increase_pet_point(&catalog, &mut player, 3, 2).unwrap();
        assert_eq!(outcome.potential_spent, 55_300_000);
        assert_eq!(player.pet.as_ref().unwrap().base_defense, 550);

        let before = player.clone();
        assert_eq!(
            increase_pet_point(&catalog, &mut player, 3, 1),
            Err(PetPointUpgradeError::LimitReached(PetPointStat::Defense))
        );
        assert_eq!(player, before);
    }

    #[test]
    fn pet_stat_upgrade_rejects_cost_overflow_without_mutation() {
        let mut catalog = catalog();
        catalog.power_limits[0].critical = i8::MAX;
        let mut player = player_with_pet();
        let pet = player.pet.as_mut().unwrap();
        pet.base_critical = 17;
        pet.potential = i64::MAX;
        let before = player.clone();

        assert_eq!(
            increase_pet_point(&catalog, &mut player, 4, 1),
            Err(PetPointUpgradeError::ArithmeticOverflow)
        );
        assert_eq!(player, before);
    }
}
