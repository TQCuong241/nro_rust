use crate::{ActivationSetBonuses, IntrinsicBonuses, SkillTemplateId, TechniqueCore};
use std::fmt;

pub const JAVA_COOLDOWN_TOLERANCE_MS: u64 = 50;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManaUseType {
    Fixed,
    PercentMax,
    All,
}

impl TryFrom<i8> for ManaUseType {
    type Error = CombatError;

    fn try_from(value: i8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Fixed),
            1 => Ok(Self::PercentMax),
            2 => Ok(Self::All),
            _ => Err(CombatError::InvalidManaUseType(value)),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillSpec {
    pub template_id: SkillTemplateId,
    pub skill_id: i16,
    pub point: u8,
    pub skill_type: i8,
    pub damage_percent: i64,
    pub mana_use: i64,
    pub mana_use_type: ManaUseType,
    pub cooldown_ms: u64,
}

impl SkillSpec {
    #[must_use]
    pub fn effective_cooldown_ms(
        &self,
        sets: &ActivationSetBonuses,
        core: TechniqueCore,
        intrinsic: IntrinsicBonuses,
    ) -> u64 {
        let set_percent = sets.cooldown_reduction_percent(self.template_id).max(0) as u64;
        let mut cooldown = self
            .cooldown_ms
            .saturating_sub(self.cooldown_ms.saturating_mul(set_percent) / 100);
        if core == TechniqueCore::Rebirth && matches!(self.template_id.0, 6 | 7) {
            cooldown -= cooldown / 2;
        }
        let intrinsic_percent = intrinsic.cooldown_reduction_percent(self.template_id) as u64;
        cooldown.saturating_sub(self.cooldown_ms.saturating_mul(intrinsic_percent) / 100)
    }

    /// Java type-1 skills that cannot use the generic instant-damage path.
    /// They either have a preparation phase, move the caster, consume HP, or
    /// apply a status instead of direct damage in `SkillService.useSkillAttack`.
    #[must_use]
    pub const fn requires_java_special_attack_handling(&self) -> bool {
        self.skill_type == 1 && matches!(self.template_id.0, 9 | 10 | 11 | 18 | 20 | 22 | 23)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveSkill {
    pub spec: SkillSpec,
    pub last_used_at_ms: Option<u64>,
    resource_cost_exempt: bool,
}

impl ActiveSkill {
    #[must_use]
    pub const fn new(spec: SkillSpec, last_used_at_ms: Option<u64>) -> Self {
        Self {
            spec,
            last_used_at_ms,
            resource_cost_exempt: false,
        }
    }

    #[must_use]
    pub const fn without_resource_cost(mut self) -> Self {
        self.resource_cost_exempt = true;
        self
    }

    #[must_use]
    pub const fn is_resource_cost_exempt(&self) -> bool {
        self.resource_cost_exempt
    }

    #[must_use]
    pub fn cooldown_remaining_ms(&self, now_ms: u64) -> u64 {
        let required = self
            .spec
            .cooldown_ms
            .saturating_sub(JAVA_COOLDOWN_TOLERANCE_MS);
        self.last_used_at_ms.map_or(0, |last_used| {
            required.saturating_sub(now_ms.saturating_sub(last_used))
        })
    }

    pub fn ensure_ready(&self, stats: &CombatStats, now_ms: u64) -> Result<i64, CombatError> {
        if !stats.alive() {
            return Err(CombatError::Dead);
        }
        if self.spec.mana_use < 0 {
            return Err(CombatError::InvalidStats);
        }
        let remaining = self.cooldown_remaining_ms(now_ms);
        if remaining != 0 {
            return Err(CombatError::Cooldown {
                remaining_ms: remaining,
            });
        }
        if self.resource_cost_exempt {
            return Ok(0);
        }
        let mana_cost = self.mana_cost(stats)?;
        if mana_cost < 0 {
            return Err(CombatError::InvalidDamage);
        }
        if stats.mp < mana_cost || (self.spec.mana_use_type == ManaUseType::All && stats.mp == 0) {
            return Err(CombatError::InsufficientMana {
                required: mana_cost.max(1),
                available: stats.mp,
            });
        }
        Ok(mana_cost)
    }

    pub fn commit_use(
        &mut self,
        stats: &mut CombatStats,
        now_ms: u64,
        mana_cost: i64,
    ) -> Result<(), CombatError> {
        if mana_cost < 0 {
            return Err(CombatError::InvalidDamage);
        }
        let mana_cost = if self.resource_cost_exempt {
            0
        } else {
            mana_cost
        };
        if stats.mp < mana_cost {
            return Err(CombatError::InvalidDamage);
        }
        stats.mp = stats
            .mp
            .checked_sub(mana_cost)
            .ok_or(CombatError::ArithmeticOverflow)?;
        self.last_used_at_ms = Some(now_ms);
        Ok(())
    }

    fn mana_cost(&self, stats: &CombatStats) -> Result<i64, CombatError> {
        match self.spec.mana_use_type {
            ManaUseType::Fixed => Ok(self.spec.mana_use),
            ManaUseType::PercentMax => checked_percent(stats.max_mp, self.spec.mana_use),
            ManaUseType::All => Ok(stats.mp),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatStats {
    pub hp: i64,
    pub max_hp: i64,
    pub mp: i64,
    pub max_mp: i64,
    pub attack: i64,
    pub defense: i64,
    pub critical_percent: u8,
}

impl CombatStats {
    pub fn validate(&self) -> Result<(), CombatError> {
        if self.max_hp <= 0
            || self.max_mp <= 0
            || !(0..=self.max_hp).contains(&self.hp)
            || !(0..=self.max_mp).contains(&self.mp)
            || self.attack < 0
            || self.defense < 0
            || self.critical_percent > 100
        {
            return Err(CombatError::InvalidStats);
        }
        Ok(())
    }

    #[must_use]
    pub const fn alive(&self) -> bool {
        self.hp > 0
    }

    pub fn injure(&mut self, raw_damage: i64, piercing: bool) -> Result<DamageResult, CombatError> {
        self.injure_with_hp_floor(raw_damage, piercing, 0)
    }

    pub fn injure_with_hp_floor(
        &mut self,
        raw_damage: i64,
        piercing: bool,
        minimum_hp: i64,
    ) -> Result<DamageResult, CombatError> {
        if !self.alive() {
            return Err(CombatError::Dead);
        }
        if raw_damage < 0 || !(0..=self.hp).contains(&minimum_hp) {
            return Err(CombatError::InvalidDamage);
        }
        let damage = if piercing {
            raw_damage
        } else {
            // Java leaves one damage only when defense exceeds the hit; equal values deal zero.
            raw_damage
                .checked_sub(self.defense)
                .map_or(1, |reduced| if reduced < 0 { 1 } else { reduced })
        };
        let applied = damage.min(self.hp.saturating_sub(minimum_hp));
        self.hp = self
            .hp
            .checked_sub(applied)
            .ok_or(CombatError::ArithmeticOverflow)?;
        Ok(DamageResult {
            damage: applied,
            hp_remaining: self.hp,
            died: self.hp == 0,
        })
    }

    pub fn revive_full(&mut self) {
        self.hp = self.max_hp;
        self.mp = self.max_mp;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DamageResult {
    pub damage: i64,
    pub hp_remaining: i64,
    pub died: bool,
}

pub fn calculate_java_damage(
    base_attack: i64,
    skill_damage_percent: i64,
    critical: bool,
    variance_percent: i8,
) -> Result<i64, CombatError> {
    if base_attack < 0 || !(-5..=5).contains(&variance_percent) {
        return Err(CombatError::InvalidDamage);
    }
    let mut damage = i128::from(base_attack);
    if skill_damage_percent != 0 {
        damage = damage
            .checked_mul(i128::from(skill_damage_percent))
            .ok_or(CombatError::ArithmeticOverflow)?
            / 100;
    }
    if critical {
        damage = damage
            .checked_mul(2)
            .ok_or(CombatError::ArithmeticOverflow)?;
    }
    damage = damage
        .checked_add(
            damage
                .checked_mul(i128::from(variance_percent))
                .ok_or(CombatError::ArithmeticOverflow)?
                / 100,
        )
        .ok_or(CombatError::ArithmeticOverflow)?;
    i64::try_from(damage.max(0)).map_err(|_| CombatError::ArithmeticOverflow)
}

pub fn calculate_java_teleport_damage(
    base_attack: i64,
    first_roll: u64,
    final_roll: u64,
    subtract_final_variance: bool,
) -> Result<i64, CombatError> {
    let damage = calculate_java_teleport_base_damage(base_attack, first_roll)?.saturating_mul(2);
    apply_java_damage_variance(damage, final_roll, subtract_final_variance)
}

pub fn calculate_java_teleport_base_damage(
    base_attack: i64,
    first_roll: u64,
) -> Result<i64, CombatError> {
    if base_attack < 0 {
        return Err(CombatError::InvalidDamage);
    }
    let attack = i128::from(base_attack);
    let cap = i128::from(i64::MAX);
    let first_variance = attack / 100 * 5;
    let minimum_attack = (attack - first_variance).min(cap);
    let maximum_attack = (attack + first_variance).min(cap);
    let first_range = u64::try_from(maximum_attack - minimum_attack + 1)
        .map_err(|_| CombatError::ArithmeticOverflow)?;
    i64::try_from(minimum_attack + i128::from(first_roll % first_range))
        .map_err(|_| CombatError::ArithmeticOverflow)
}

pub fn apply_java_damage_variance(
    damage: i64,
    final_roll: u64,
    subtract_final_variance: bool,
) -> Result<i64, CombatError> {
    if damage < 0 {
        return Err(CombatError::InvalidDamage);
    }
    let damage = i128::from(damage);
    let final_range =
        u64::try_from((damage / 100 * 5).max(1)).map_err(|_| CombatError::ArithmeticOverflow)?;
    let final_variance = i128::from(final_roll % final_range);
    let damage = if subtract_final_variance {
        damage - final_variance + 1
    } else {
        damage + final_variance + 1
    };
    i64::try_from(damage.min(i128::from(i64::MAX))).map_err(|_| CombatError::ArithmeticOverflow)
}

fn checked_percent(value: i64, percent: i64) -> Result<i64, CombatError> {
    let result = i128::from(value)
        .checked_mul(i128::from(percent))
        .ok_or(CombatError::ArithmeticOverflow)?
        / 100;
    i64::try_from(result).map_err(|_| CombatError::ArithmeticOverflow)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CombatError {
    InvalidManaUseType(i8),
    InvalidStats,
    InvalidDamage,
    Dead,
    Cooldown { remaining_ms: u64 },
    InsufficientMana { required: i64, available: i64 },
    InsufficientHp { required: i64, available: i64 },
    ArithmeticOverflow,
}

impl fmt::Display for CombatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidManaUseType(value) => {
                write!(formatter, "Kiểu tiêu hao KI không hợp lệ: {value}")
            }
            Self::InvalidStats => formatter.write_str("Chỉ số chiến đấu không hợp lệ"),
            Self::InvalidDamage => formatter.write_str("Sát thương không hợp lệ"),
            Self::Dead => formatter.write_str("Nhân vật đã bị hạ"),
            Self::Cooldown { remaining_ms } => {
                write!(formatter, "Kỹ năng còn {remaining_ms} mili giây hồi chiêu")
            }
            Self::InsufficientMana {
                required,
                available,
            } => write!(
                formatter,
                "Không đủ KI: cần {required}, hiện có {available}"
            ),
            Self::InsufficientHp {
                required,
                available,
            } => write!(
                formatter,
                "Không đủ HP: cần {required}, hiện có {available}"
            ),
            Self::ArithmeticOverflow => {
                formatter.write_str("Giá trị chiến đấu vượt quá giới hạn cho phép")
            }
        }
    }
}

impl std::error::Error for CombatError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats() -> CombatStats {
        CombatStats {
            hp: 100,
            max_hp: 100,
            mp: 100,
            max_mp: 200,
            attack: 100,
            defense: 20,
            critical_percent: 0,
        }
    }

    #[test]
    fn java_damage_uses_integer_order_and_critical() {
        assert_eq!(calculate_java_damage(101, 150, true, 0).unwrap(), 302);
        assert_eq!(calculate_java_damage(100, 100, false, -5).unwrap(), 95);
        assert_eq!(calculate_java_damage(100, 100, false, 5).unwrap(), 105);
    }

    #[test]
    fn java_teleport_damage_matches_executed_reference_vectors() {
        let cases = [
            (0, 0, 0, true, 1),
            (10, 123, 456, false, 21),
            (99, 0, 4, false, 203),
            (99, 0, 4, true, 195),
            (100, 0, 4, true, 187),
            (100, 10, 9, false, 220),
            (199, 0, 14, true, 375),
            (199, 10, 19, false, 428),
            (1_000_000, 100_000, 104_999, false, 2_205_000),
            (1_000_000, 100_000, 104_999, true, 1_995_002),
            (1_900_000_000, 0, 0, true, 3_610_000_001),
            (10_000_000_000, u64::MAX, u64::MAX, false, 19_624_046_761),
            (1_000_000, u64::MAX, u64::MAX, true, 2_010_048),
        ];
        for (attack, first_roll, final_roll, subtract_final_variance, expected) in cases {
            assert_eq!(
                calculate_java_teleport_damage(
                    attack,
                    first_roll,
                    final_roll,
                    subtract_final_variance,
                ),
                Ok(expected)
            );
        }
    }

    #[test]
    fn java_teleport_critical_bonus_precedes_final_variance_in_executed_reference_vectors() {
        for (attack, first_roll, final_roll, subtract, bonus_percent, expected) in [
            (10, 0, 0, false, 8, 22),
            (99, 0, 0, true, 8, 214),
            (1_000, 0, 99, false, 8, 2_152),
            (1_000, 0, 99, true, 8, 1_954),
            (100, 10, 14, false, 20, 257),
        ] {
            let mut damage = calculate_java_teleport_base_damage(attack, first_roll).unwrap() * 2;
            damage += damage * bonus_percent / 100;
            assert_eq!(
                apply_java_damage_variance(damage, final_roll, subtract),
                Ok(expected)
            );
        }
    }

    #[test]
    fn java_damage_stages_preserve_bounds_and_reject_negative_inputs() {
        assert_eq!(calculate_java_teleport_base_damage(100, 0), Ok(95));
        assert_eq!(calculate_java_teleport_base_damage(100, 10), Ok(105));
        assert_eq!(calculate_java_teleport_base_damage(100, 11), Ok(95));
        assert_eq!(
            calculate_java_teleport_base_damage(-1, 0),
            Err(CombatError::InvalidDamage)
        );
        assert_eq!(
            apply_java_damage_variance(-1, 0, false),
            Err(CombatError::InvalidDamage)
        );
        assert_eq!(apply_java_damage_variance(0, u64::MAX, true), Ok(1));
        assert_eq!(
            apply_java_damage_variance(i64::MAX, u64::MAX, false),
            Ok(i64::MAX)
        );
    }

    #[test]
    fn java_teleport_damage_rejects_negative_attack_and_safely_caps_extreme_stats() {
        assert_eq!(
            calculate_java_teleport_damage(-1, 0, 0, false),
            Err(CombatError::InvalidDamage)
        );
        assert_eq!(
            calculate_java_teleport_damage(i64::MAX, u64::MAX, u64::MAX, true),
            Ok(9_223_372_036_854_775_793)
        );
    }

    #[test]
    fn java_special_attack_skills_are_not_generic_instant_damage() {
        let mut spec = SkillSpec {
            template_id: SkillTemplateId(0),
            skill_id: 0,
            point: 1,
            skill_type: 1,
            damage_percent: 100,
            mana_use: 1,
            mana_use_type: ManaUseType::Fixed,
            cooldown_ms: 500,
        };
        for template_id in [9, 10, 11, 18, 20, 22, 23] {
            spec.template_id = SkillTemplateId(template_id);
            assert!(spec.requires_java_special_attack_handling());
        }
        for template_id in [0, 1, 2, 3, 4, 5, 17] {
            spec.template_id = SkillTemplateId(template_id);
            assert!(!spec.requires_java_special_attack_handling());
        }
    }

    #[test]
    fn cooldown_keeps_java_fifty_millisecond_tolerance() {
        let skill = ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(0),
                skill_id: 0,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 1,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            Some(1_000),
        );
        assert_eq!(skill.cooldown_remaining_ms(1_449), 1);
        assert_eq!(skill.cooldown_remaining_ms(1_450), 0);
    }

    #[test]
    fn demon_and_combo_keep_their_individual_fast_cooldowns() {
        let skill = |template_id, cooldown_ms| {
            ActiveSkill::new(
                SkillSpec {
                    template_id: SkillTemplateId(template_id),
                    skill_id: 0,
                    point: 1,
                    skill_type: 1,
                    damage_percent: 100,
                    mana_use: 1,
                    mana_use_type: ManaUseType::Fixed,
                    cooldown_ms,
                },
                Some(0),
            )
        };

        // Demon is 400ms in the catalog, so Java's 50ms tolerance opens it at
        // 350ms. Combo level one is 350ms and opens at 300ms.
        assert_eq!(skill(2, 400).cooldown_remaining_ms(349), 1);
        assert_eq!(skill(2, 400).cooldown_remaining_ms(350), 0);
        assert_eq!(skill(17, 350).cooldown_remaining_ms(299), 1);
        assert_eq!(skill(17, 350).cooldown_remaining_ms(300), 0);
    }

    #[test]
    fn percent_and_all_mana_match_java_modes() {
        let mut combat = stats();
        let mut percent = ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(1),
                skill_id: 1,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: 25,
                mana_use_type: ManaUseType::PercentMax,
                cooldown_ms: 0,
            },
            None,
        );
        let cost = percent.ensure_ready(&combat, 0).unwrap();
        assert_eq!(cost, 50);
        percent.commit_use(&mut combat, 0, cost).unwrap();
        assert_eq!(combat.mp, 50);

        let all = ActiveSkill::new(
            SkillSpec {
                mana_use_type: ManaUseType::All,
                ..percent.spec
            },
            None,
        );
        assert_eq!(all.ensure_ready(&combat, 0).unwrap(), 50);
    }

    #[test]
    fn defense_never_reduces_a_hit_below_one() {
        let mut combat = stats();
        let result = combat.injure(5, false).unwrap();
        assert_eq!(result.damage, 1);
        assert_eq!(combat.hp, 99);
    }

    #[test]
    fn java_defense_allows_zero_damage_when_the_values_are_equal() {
        let mut combat = stats();
        let result = combat.injure(20, false).unwrap();
        assert_eq!(result.damage, 0);
        assert_eq!(combat.hp, 100);
    }

    #[test]
    fn hp_floor_keeps_immortality_targets_alive() {
        let mut combat = stats();
        let result = combat.injure_with_hp_floor(1_000, false, 1).unwrap();
        assert_eq!(result.damage, 99);
        assert_eq!(result.hp_remaining, 1);
        assert!(!result.died);
    }

    #[test]
    fn resource_exempt_skills_use_no_ki_for_any_mana_mode_and_still_obey_cooldowns() {
        for mana_use_type in [
            ManaUseType::Fixed,
            ManaUseType::PercentMax,
            ManaUseType::All,
        ] {
            for starting_mp in [0, 100] {
                let mut skill = ActiveSkill::new(
                    SkillSpec {
                        template_id: SkillTemplateId(9),
                        skill_id: 51,
                        point: 1,
                        skill_type: 1,
                        damage_percent: 100,
                        mana_use: 25,
                        mana_use_type,
                        cooldown_ms: 500,
                    },
                    None,
                );
                let mut combat = stats();
                combat.mp = starting_mp;
                assert!(!skill.is_resource_cost_exempt());
                if starting_mp == 0 {
                    assert!(matches!(
                        skill.ensure_ready(&combat, 1_000),
                        Err(CombatError::InsufficientMana { .. })
                    ));
                }
                skill = skill.without_resource_cost();
                assert!(skill.is_resource_cost_exempt());
                assert_eq!(skill.ensure_ready(&combat, 1_000), Ok(0));
                let before = combat.clone();
                skill.commit_use(&mut combat, 1_000, 25).unwrap();
                assert_eq!(combat, before);
                assert_eq!(skill.last_used_at_ms, Some(1_000));
                assert_eq!(
                    skill.ensure_ready(&combat, 1_449),
                    Err(CombatError::Cooldown { remaining_ms: 1 })
                );
                assert_eq!(skill.ensure_ready(&combat, 1_450), Ok(0));
                combat.hp = 0;
                assert_eq!(skill.ensure_ready(&combat, 1_450), Err(CombatError::Dead));
            }
        }
    }

    #[test]
    fn negative_mana_costs_are_rejected() {
        let mut skill = ActiveSkill::new(
            SkillSpec {
                template_id: SkillTemplateId(0),
                skill_id: 0,
                point: 1,
                skill_type: 1,
                damage_percent: 100,
                mana_use: -10,
                mana_use_type: ManaUseType::Fixed,
                cooldown_ms: 500,
            },
            None,
        );
        let mut combat = stats();
        assert!(matches!(
            skill.ensure_ready(&combat, 0),
            Err(CombatError::InvalidStats)
        ));
        assert!(matches!(
            skill.commit_use(&mut combat, 0, -10),
            Err(CombatError::InvalidDamage)
        ));
        assert_eq!(combat.mp, 100);
    }
}
