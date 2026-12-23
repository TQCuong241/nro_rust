use nro_domain::{LearnedSkill, PetSnapshot, PlayerSnapshot, SkillTemplateId};
use std::fmt;

pub const MABU_HATCH_REQUIRED_PET_POWER: i64 = 40_000_000_000;

const MABU_PET_POWER: i64 = 1_500_000;
const MABU_PET_BODY_SLOTS: usize = 6;
const MABU_PET_SKILL_SLOTS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MabuHatchOutcome {
    pub selected_skill_template_id: SkillTemplateId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MabuHatchError {
    MissingEgg,
    EggNotReady,
    MissingPet,
    InsufficientPetPower,
    InvalidGender(i8),
    InvalidState,
}

impl fmt::Display for MabuHatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEgg => formatter.write_str("Chưa có trứng Ma Bư"),
            Self::EggNotReady => formatter.write_str("Trứng Ma Bư chưa sẵn sàng nở"),
            Self::MissingPet => formatter.write_str("Cần có đệ tử trước khi ấp trứng Ma Bư"),
            Self::InsufficientPetPower => {
                formatter.write_str("Đệ tử cần đạt ít nhất 40 tỷ sức mạnh để mở trứng Ma Bư")
            }
            Self::InvalidGender(gender) => {
                write!(formatter, "Hành tinh đệ tử Mabu không hợp lệ: {gender}")
            }
            Self::InvalidState => formatter.write_str("Dữ liệu ấp trứng Ma Bư không hợp lệ"),
        }
    }
}

impl std::error::Error for MabuHatchError {}

pub fn validate_mabu_hatch_pet(player: &PlayerSnapshot) -> Result<(), MabuHatchError> {
    let pet = player.pet.as_ref().ok_or(MabuHatchError::MissingPet)?;
    if pet.power < MABU_HATCH_REQUIRED_PET_POWER {
        return Err(MabuHatchError::InsufficientPetPower);
    }
    Ok(())
}

/// Replace the current disciple with the Java Mabu-pet shape on a clone, then
/// commit only after the complete player aggregate validates.
pub fn replace_pet_with_mabu(
    player: &mut PlayerSnapshot,
    pet_gender: i8,
    now_ms: u64,
    seed: u64,
) -> Result<MabuHatchOutcome, MabuHatchError> {
    if !(0..=2).contains(&pet_gender) {
        return Err(MabuHatchError::InvalidGender(pet_gender));
    }
    player
        .validate()
        .map_err(|_| MabuHatchError::InvalidState)?;
    let egg = player.mabu_egg.ok_or(MabuHatchError::MissingEgg)?;
    if now_ms < egg.created_at_ms.saturating_add(egg.incubation_ms) {
        return Err(MabuHatchError::EggNotReady);
    }
    validate_mabu_hatch_pet(player)?;
    let limit_power = player
        .pet
        .as_ref()
        .ok_or(MabuHatchError::MissingPet)?
        .limit_power;

    let mut roller = PetRoller::new(seed);
    // The Java ternary in createNewPet currently routes Mabu through
    // getDataPetPic(), so these are the observed source ranges.
    let base_hp = roller.inclusive(40, 115).saturating_mul(20);
    let base_mana = roller.inclusive(40, 115).saturating_mul(20);
    let base_damage = roller.inclusive(70, 140);
    let base_defense = roller.inclusive(9, 50);
    let base_critical =
        i32::try_from(roller.inclusive(0, 2)).map_err(|_| MabuHatchError::InvalidState)?;
    let selected_skill_template_id = SkillTemplateId(
        i16::try_from(roller.inclusive(0, 2).saturating_mul(2))
            .map_err(|_| MabuHatchError::InvalidState)?,
    );

    let mut skills = Vec::with_capacity(MABU_PET_SKILL_SLOTS);
    skills.push(LearnedSkill {
        template_id: selected_skill_template_id,
        point: 1,
        last_used_at_ms: 0,
        // Java's Skill copy constructor does not copy currLevel.
        current_level: 0,
    });
    skills.extend((1..MABU_PET_SKILL_SLOTS).map(|_| LearnedSkill {
        template_id: SkillTemplateId(-1),
        point: 0,
        last_used_at_ms: 0,
        current_level: 0,
    }));

    let mut next = player.clone();
    next.mabu_egg = None;
    next.pet = Some(PetSnapshot {
        type_pet: 1,
        gender: pet_gender,
        name: "$Mabư".to_owned(),
        fusion_type: 0,
        fusion_remaining_ms: 0,
        status: 0,
        limit_power,
        power: MABU_PET_POWER,
        potential: 0,
        stamina: 1_000,
        max_stamina: 1_000,
        base_hp,
        base_mp: base_mana,
        base_damage,
        base_defense,
        base_critical,
        point_state: nro_domain::PointCalculationState::default(),
        hp: base_hp,
        mp: base_mana,
        equipment: Vec::new(),
        equipment_capacity: MABU_PET_BODY_SLOTS,
        equipment_slot_created_at_ms: vec![0; MABU_PET_BODY_SLOTS],
        skills,
    });
    next.validate().map_err(|_| MabuHatchError::InvalidState)?;
    *player = next;
    Ok(MabuHatchOutcome {
        selected_skill_template_id,
    })
}

struct PetRoller {
    state: u64,
}

impl PetRoller {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn inclusive(&mut self, minimum: i64, maximum: i64) -> i64 {
        self.state = splitmix64(self.state);
        let span = u64::try_from(maximum.saturating_sub(minimum).saturating_add(1)).unwrap_or(1);
        minimum.saturating_add(i64::try_from(self.state % span).unwrap_or_default())
    }
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, Gender, MabuEggState, PetStatus};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn player() -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "mabuhatch".to_owned(),
                gender: Gender::Earth,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        player.mabu_egg = Some(MabuEggState {
            created_at_ms: 1_000,
            incubation_ms: 1_000,
        });
        player.pet = Some(PetSnapshot {
            type_pet: 4,
            gender: 2,
            name: "$Old".to_owned(),
            fusion_type: 3,
            fusion_remaining_ms: 9_999,
            status: i8::from(PetStatus::GoHome),
            limit_power: 7,
            power: MABU_HATCH_REQUIRED_PET_POWER,
            potential: 88,
            stamina: 500,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 120,
            base_damage: 20,
            base_defense: 3,
            base_critical: 1,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 120,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: Vec::new(),
        });
        player
    }

    #[test]
    fn hatch_replaces_pet_atomically_and_preserves_only_limit_power() {
        let mut player = player();
        player.fusion_points = nro_domain::FusionPointBonuses {
            hp: 7,
            mp: 11,
            damage: 13,
        };
        let outcome = replace_pet_with_mabu(&mut player, 1, 2_000, 7).unwrap();
        let pet = player.pet.as_ref().unwrap();

        assert!(player.mabu_egg.is_none());
        assert_eq!(
            player.fusion_points,
            nro_domain::FusionPointBonuses {
                hp: 7,
                mp: 11,
                damage: 13
            }
        );
        assert_eq!(pet.type_pet, 1);
        assert_eq!(pet.gender, 1);
        assert_eq!(pet.name, "$Mabư");
        assert_eq!(
            (pet.fusion_type, pet.fusion_remaining_ms, pet.status),
            (0, 0, 0)
        );
        assert_eq!(pet.limit_power, 7);
        assert_eq!((pet.power, pet.potential), (1_500_000, 0));
        assert!((800..=2_300).contains(&pet.base_hp));
        assert!((800..=2_300).contains(&pet.base_mp));
        assert!((70..=140).contains(&pet.base_damage));
        assert!((9..=50).contains(&pet.base_defense));
        assert!((0..=2).contains(&pet.base_critical));
        assert_eq!((pet.hp, pet.mp), (pet.base_hp, pet.base_mp));
        assert_eq!(pet.equipment_capacity, 6);
        assert_eq!(pet.equipment_slot_created_at_ms, [0; 6]);
        assert_eq!(pet.skills.len(), 4);
        assert_eq!(
            pet.skills[0].template_id,
            outcome.selected_skill_template_id
        );
        assert!([0, 2, 4].contains(&pet.skills[0].template_id.0));
        assert_eq!(pet.skills[0].point, 1);
        assert_eq!(pet.skills[0].current_level, 0);
        assert!(
            pet.skills[1..]
                .iter()
                .all(|skill| skill.template_id.0 == -1)
        );
    }

    #[test]
    fn hatch_rejects_low_disciple_power_even_with_high_owner_power_and_potential() {
        for power in [0, MABU_HATCH_REQUIRED_PET_POWER - 1] {
            let mut player = player();
            player.power = 120_000_000_000;
            let pet = player.pet.as_mut().unwrap();
            pet.power = power;
            pet.potential = 120_000_000_000;
            let original = player.clone();

            assert_eq!(
                replace_pet_with_mabu(&mut player, 0, 2_000, 1),
                Err(MabuHatchError::InsufficientPetPower)
            );
            assert_eq!(player, original);
        }
    }

    #[test]
    fn hatch_accepts_disciple_power_at_or_above_forty_billion_without_owner_power() {
        for power in [
            MABU_HATCH_REQUIRED_PET_POWER,
            MABU_HATCH_REQUIRED_PET_POWER + 1,
        ] {
            let mut player = player();
            player.power = 0;
            let pet = player.pet.as_mut().unwrap();
            pet.power = power;
            pet.potential = 0;

            replace_pet_with_mabu(&mut player, 0, 2_000, 1).unwrap();

            assert!(player.mabu_egg.is_none());
            assert_eq!(player.pet.as_ref().unwrap().type_pet, 1);
        }
    }

    #[test]
    fn rejected_hatch_never_changes_the_player_aggregate() {
        let mut not_ready = player();
        let original = not_ready.clone();
        assert_eq!(
            replace_pet_with_mabu(&mut not_ready, 0, 1_999, 1),
            Err(MabuHatchError::EggNotReady)
        );
        assert_eq!(not_ready, original);

        let mut missing_pet = player();
        missing_pet.pet = None;
        let original = missing_pet.clone();
        assert_eq!(
            replace_pet_with_mabu(&mut missing_pet, 0, 2_000, 1),
            Err(MabuHatchError::MissingPet)
        );
        assert_eq!(missing_pet, original);

        let mut invalid_gender = player();
        let original = invalid_gender.clone();
        assert_eq!(
            replace_pet_with_mabu(&mut invalid_gender, 3, 2_000, 1),
            Err(MabuHatchError::InvalidGender(3))
        );
        assert_eq!(invalid_gender, original);
    }
}
