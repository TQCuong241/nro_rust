use nro_data::GameCatalog;
use nro_domain::{Gender, PlayerSnapshot, SkillTemplateId};
use std::fmt;

const JAVA_SKILL_MAX_POINT: u8 = 7;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkillUpgradeOutcome {
    pub skill_template_id: SkillTemplateId,
    pub skill_id: i16,
    pub point: u8,
    pub gem_cost: i64,
    pub cooldown_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SkillUpgradeError {
    InvalidSlot,
    SkillUnavailable(SkillTemplateId),
    AlreadyMaxed,
    InvalidQuotedCost { expected: i16, quoted: i16 },
    InsufficientGems,
    InvalidState,
}

impl fmt::Display for SkillUpgradeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSlot => formatter.write_str("Kỹ năng không hợp lệ"),
            Self::SkillUnavailable(_) => {
                formatter.write_str("Không tìm thấy cấp kỹ năng tiếp theo")
            }
            Self::AlreadyMaxed => formatter.write_str("Kĩ năng đã đạt cấp tối đa!"),
            Self::InvalidQuotedCost { .. } => {
                formatter.write_str("Giá nâng cấp kỹ năng không hợp lệ")
            }
            Self::InsufficientGems => formatter.write_str("Bạn không đủ ngọc để nâng cấp!"),
            Self::InvalidState => formatter.write_str("Dữ liệu kỹ năng không hợp lệ"),
        }
    }
}

impl std::error::Error for SkillUpgradeError {}

pub fn upgrade_player_skill_with_gems(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    skill_slot: usize,
    quoted_cost: i16,
) -> Result<SkillUpgradeOutcome, SkillUpgradeError> {
    player
        .validate()
        .map_err(|_| SkillUpgradeError::InvalidState)?;
    let mut next = player.clone();
    let learned = next
        .skills
        .get_mut(skill_slot)
        .ok_or(SkillUpgradeError::InvalidSlot)?;
    let point = next_point(learned.point)?;
    let skill_template_id = learned.template_id;
    let (_, level) = catalog
        .skill_level(gender_code(next.gender), skill_template_id, point)
        .ok_or(SkillUpgradeError::SkillUnavailable(skill_template_id))?;
    let gem_cost = validate_price(level.price, quoted_cost, next.gems)?;

    learned.point = point;
    learned.last_used_at_ms = 0;
    learned.current_level = 0;
    next.gems -= gem_cost;
    next.validate()
        .map_err(|_| SkillUpgradeError::InvalidState)?;

    let outcome = SkillUpgradeOutcome {
        skill_template_id,
        skill_id: level.skill_id,
        point,
        gem_cost,
        cooldown_ms: if skill_slot == 1 {
            1_000
        } else {
            level.cooldown_ms
        },
    };
    *player = next;
    Ok(outcome)
}

pub fn upgrade_pet_skill_with_gems(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    skill_slot: usize,
    quoted_cost: i16,
) -> Result<SkillUpgradeOutcome, SkillUpgradeError> {
    player
        .validate()
        .map_err(|_| SkillUpgradeError::InvalidState)?;
    let mut next = player.clone();
    let learned = next
        .pet
        .as_mut()
        .ok_or(SkillUpgradeError::InvalidState)?
        .skills
        .get_mut(skill_slot)
        .ok_or(SkillUpgradeError::InvalidSlot)?;
    let point = next_point(learned.point)?;
    let skill_template_id = learned.template_id;
    let (_, level) = catalog
        .skill_level_any_class(skill_template_id, point)
        .ok_or(SkillUpgradeError::SkillUnavailable(skill_template_id))?;
    let gem_cost = validate_price(level.price, quoted_cost, next.gems)?;

    learned.point = point;
    learned.last_used_at_ms = 0;
    learned.current_level = 0;
    next.gems -= gem_cost;
    next.validate()
        .map_err(|_| SkillUpgradeError::InvalidState)?;

    let outcome = SkillUpgradeOutcome {
        skill_template_id,
        skill_id: level.skill_id,
        point,
        gem_cost,
        cooldown_ms: if skill_slot == 1 {
            1_000
        } else {
            level.cooldown_ms
        },
    };
    *player = next;
    Ok(outcome)
}

fn next_point(current: u8) -> Result<u8, SkillUpgradeError> {
    let point = current
        .checked_add(1)
        .ok_or(SkillUpgradeError::AlreadyMaxed)?;
    if point > JAVA_SKILL_MAX_POINT {
        return Err(SkillUpgradeError::AlreadyMaxed);
    }
    Ok(point)
}

fn validate_price(
    expected: i16,
    quoted: i16,
    available_gems: i64,
) -> Result<i64, SkillUpgradeError> {
    if expected < 0 || quoted != expected {
        return Err(SkillUpgradeError::InvalidQuotedCost { expected, quoted });
    }
    let cost = i64::from(expected);
    if available_gems < cost {
        return Err(SkillUpgradeError::InsufficientGems);
    }
    Ok(cost)
}

const fn gender_code(gender: Gender) -> i8 {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::{SkillLevel, SkillTemplate};
    use nro_domain::{LearnedSkill, PetSnapshot, PetStatus};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.skills.insert(
            (0, SkillTemplateId(0)),
            SkillTemplate {
                class_id: 0,
                id: SkillTemplateId(0),
                name: "Punch".to_owned(),
                max_point: 7,
                mana_use_type: 0,
                skill_type: 1,
                icon_id: 0,
                damage_info: String::new(),
                slot: 0,
                levels: vec![
                    skill_level(0, 1, 0, 500),
                    skill_level(1, 2, 10, 750),
                    skill_level(2, 3, 50, 900),
                ],
            },
        );
        catalog
    }

    fn skill_level(skill_id: i16, point: u8, price: i16, cooldown_ms: u64) -> SkillLevel {
        SkillLevel {
            skill_id,
            point,
            power_required: 0,
            mana_use: 1,
            cooldown_ms,
            dx: 0,
            dy: 0,
            max_fight: 1,
            damage: 100,
            price,
            more_info: String::new(),
        }
    }

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: nro_domain::AccountId(1),
                name: "upgrade".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository
            .load_by_account(nro_domain::AccountId(1))
            .unwrap()
            .unwrap();
        player.gems = 100;
        player.skills = vec![LearnedSkill {
            template_id: SkillTemplateId(0),
            point: 1,
            last_used_at_ms: 99,
            current_level: 2,
        }];
        player
    }

    #[test]
    fn player_upgrade_uses_catalog_price_and_resets_runtime_state() {
        let mut player = player();
        let outcome = upgrade_player_skill_with_gems(&catalog(), &mut player, 0, 10).unwrap();

        assert_eq!(outcome.point, 2);
        assert_eq!(outcome.skill_id, 1);
        assert_eq!(outcome.gem_cost, 10);
        assert_eq!(player.gems, 90);
        assert_eq!(player.skills[0].point, 2);
        assert_eq!(player.skills[0].last_used_at_ms, 0);
        assert_eq!(player.skills[0].current_level, 0);
    }

    #[test]
    fn forged_price_leaves_player_unchanged() {
        let mut player = player();
        let before = player.clone();

        assert_eq!(
            upgrade_player_skill_with_gems(&catalog(), &mut player, 0, 1),
            Err(SkillUpgradeError::InvalidQuotedCost {
                expected: 10,
                quoted: 1,
            })
        );
        assert_eq!(player, before);
    }

    #[test]
    fn pet_second_slot_uses_java_one_second_cooldown() {
        let mut player = player();
        player.pet = Some(PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: i8::from(PetStatus::Follow),
            limit_power: 0,
            power: 1_000,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 100,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: vec![
                LearnedSkill {
                    template_id: SkillTemplateId(0),
                    point: 1,
                    last_used_at_ms: 0,
                    current_level: 0,
                },
                LearnedSkill {
                    template_id: SkillTemplateId(0),
                    point: 1,
                    last_used_at_ms: 0,
                    current_level: 0,
                },
            ],
        });

        let outcome = upgrade_pet_skill_with_gems(&catalog(), &mut player, 1, 10).unwrap();
        assert_eq!(outcome.cooldown_ms, 1_000);
        assert_eq!(player.pet.unwrap().skills[1].point, 2);
    }
}
