use crate::{ServiceError, item_use::RewardRng, player_progression::auto_increase_pet_points};
use nro_data::GameCatalog;
use nro_domain::{LearnedSkill, PetSnapshot, PetStatus, PlayerSnapshot, SkillTemplateId};

pub const PET_AUTO_STAT_ROUNDS: usize = 20;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PetTrainingOutcome {
    pub stat_upgrades: usize,
    pub potential_spent: i64,
    pub skills_unlocked: usize,
}

impl PetTrainingOutcome {
    #[must_use]
    pub fn changed(self) -> bool {
        self.stat_upgrades > 0 || self.skills_unlocked > 0
    }
}

pub struct PreparedPetProgression {
    pub pet: PetSnapshot,
    pub outcome: PetTrainingOutcome,
}

pub fn advance_pet_progression(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
    seed: u64,
) -> Result<PetTrainingOutcome, ServiceError> {
    let Some(current) = player.pet.as_ref() else {
        return Ok(PetTrainingOutcome::default());
    };
    let Some(prepared) = prepare_pet_progression(catalog, current, seed)? else {
        return Ok(PetTrainingOutcome::default());
    };
    player.pet = Some(prepared.pet);
    player.refresh_derived_vitals_at(now_ms);
    Ok(prepared.outcome)
}

pub fn prepare_pet_progression(
    catalog: &GameCatalog,
    current: &PetSnapshot,
    seed: u64,
) -> Result<Option<PreparedPetProgression>, ServiceError> {
    let mut pet = current.clone();
    let mut random = RewardRng::new(seed);
    let mut outcome = PetTrainingOutcome::default();
    if pet
        .skills
        .first()
        .is_none_or(|skill| skill.point == 0 || skill.template_id.0 < 0)
    {
        let is_admin = nro_domain::is_admin_pet_type(pet.type_pet);
        let choices: &[i16] = if is_admin {
            &[0, 2, 4, 17, 9]
        } else {
            &[0, 2, 4]
        };
        let template_id = pet
            .skills
            .first()
            .filter(|skill| {
                [0, 2, 4].contains(&skill.template_id.0)
                    || (is_admin && [17, 9].contains(&skill.template_id.0))
            })
            .map(|skill| skill.template_id)
            .unwrap_or_else(|| {
                SkillTemplateId(choices[random.range_i32(0, choices.len() as i32 - 1) as usize])
            });
        if catalog.skill_level_any_class(template_id, 1).is_none() {
            return Err(ServiceError::InvalidState(
                "pet starter skill level is not loaded",
            ));
        }
        pet.skills
            .resize_with(pet.skills.len().max(4), || LearnedSkill {
                template_id: SkillTemplateId(-1),
                point: 0,
                last_used_at_ms: 0,
                current_level: 0,
            });
        pet.skills[0] = LearnedSkill {
            template_id,
            point: 1,
            last_used_at_ms: 0,
            current_level: 0,
        };
        outcome.skills_unlocked += 1;
    }
    for (slot, power, choices) in [
        (1, 150_000_000, [(1, 40), (3, 30), (5, 30)]),
        (2, 1_500_000_000, [(6, 30), (8, 30), (9, 40)]),
        (3, 20_000_000_000, [(13, 30), (12, 30), (19, 40)]),
    ] {
        if pet.power < power {
            break;
        }
        if pet.skills.get(slot).is_some_and(|skill| skill.point > 0) {
            continue;
        }
        let mut roll = random.range_i32(1, 100);
        let mut selected = choices[0].0;
        for (template_id, weight) in choices {
            if roll <= weight {
                selected = template_id;
                break;
            }
            roll -= weight;
        }
        let template_id = SkillTemplateId(selected);
        if catalog.skill_level_any_class(template_id, 1).is_none() {
            return Err(ServiceError::InvalidState(
                "pet unlock skill level is not loaded",
            ));
        }
        pet.skills
            .resize_with(pet.skills.len().max(slot + 1), || LearnedSkill {
                template_id: SkillTemplateId(-1),
                point: 0,
                last_used_at_ms: 0,
                current_level: 0,
            });
        pet.skills[slot] = LearnedSkill {
            template_id,
            point: 1,
            last_used_at_ms: 0,
            current_level: 0,
        };
        outcome.skills_unlocked += 1;
    }
    if pet.status != i8::from(PetStatus::Fusion) && pet.fusion_type == 0 && pet.potential > 0 {
        outcome.stat_upgrades =
            auto_increase_pet_points(catalog, &mut pet, &mut random, PET_AUTO_STAT_ROUNDS)
                .map_err(|_| ServiceError::InvalidState("pet automatic stat upgrade failed"))?;
        outcome.potential_spent = current.potential - pet.potential;
    }
    Ok(outcome
        .changed()
        .then_some(PreparedPetProgression { pet, outcome }))
}

#[cfg(test)]
#[path = "pet_progression_tests.rs"]
mod tests;
