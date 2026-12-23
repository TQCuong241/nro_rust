use nro_domain::{Gender, PetStatus, PlayerId, PlayerSnapshot};
use nro_protocol::{Message, MessageWriter};
use std::fmt;

pub const PET_FUSION_TYPE: i8 = 4;
pub const PET_PORATA_FUSION_TYPE: i8 = 6;
pub const PET_PORATA2_FUSION_TYPE: i8 = 8;
pub const PET_FUSION_DURATION_MS: u64 = 600_000;
pub const PET_UNFUSION_COOLDOWN_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PetFusionOutcome {
    pub duration_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HtvvOutcome {
    pub potential_gain: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PetFusionError {
    MissingPet,
    PetDead,
    AlreadyFused,
    NotFused,
    HtvvRequiresNamek,
    InvalidState,
    ArithmeticOverflow,
}

impl fmt::Display for PetFusionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPet => formatter.write_str("Cần đệ tử còn sống để hợp thể"),
            Self::PetDead => formatter.write_str("Đệ tử đã hy sinh, không thể hợp thể"),
            Self::AlreadyFused => formatter.write_str("Bạn đang ở trạng thái hợp thể"),
            Self::NotFused => formatter.write_str("Bạn chưa ở trạng thái hợp thể"),
            Self::HtvvRequiresNamek => {
                formatter.write_str("Hợp thể Vô Ma chỉ dành cho người Namếc")
            }
            Self::InvalidState => formatter.write_str("Dữ liệu hợp thể không hợp lệ"),
            Self::ArithmeticOverflow => formatter.write_str("Chỉ số hợp thể vượt giới hạn"),
        }
    }
}

impl std::error::Error for PetFusionError {}

/// Apply the ten-minute Java disciple fusion to a cloned aggregate and commit
/// only after the resulting player validates.
pub fn begin_pet_fusion(player: &mut PlayerSnapshot) -> Result<PetFusionOutcome, PetFusionError> {
    begin_fusion_with_type(player, PET_FUSION_TYPE, PET_FUSION_DURATION_MS)
}

pub fn begin_porata_fusion(
    player: &mut PlayerSnapshot,
) -> Result<PetFusionOutcome, PetFusionError> {
    begin_fusion_with_type(player, PET_PORATA_FUSION_TYPE, 0)
}

pub fn begin_porata2_fusion(
    player: &mut PlayerSnapshot,
) -> Result<PetFusionOutcome, PetFusionError> {
    begin_fusion_with_type(player, PET_PORATA2_FUSION_TYPE, 0)
}

fn begin_fusion_with_type(
    player: &mut PlayerSnapshot,
    fusion_type: i8,
    duration_ms: u64,
) -> Result<PetFusionOutcome, PetFusionError> {
    player
        .validate()
        .map_err(|_| PetFusionError::InvalidState)?;
    let pet = player.pet.as_ref().ok_or(PetFusionError::MissingPet)?;
    let status = PetStatus::try_from(pet.status).map_err(|_| PetFusionError::InvalidState)?;
    if pet.fusion_type != 0 || matches!(status, PetStatus::Fusion | PetStatus::Htvv) {
        return Err(PetFusionError::AlreadyFused);
    }
    if pet.hp <= 0 {
        return Err(PetFusionError::PetDead);
    }

    let player_stats = player.derived_stats();
    let pet_stats = pet.derived_stats();
    player_stats
        .max_hp
        .checked_add(pet_stats.max_hp)
        .and_then(|_| player_stats.max_mp.checked_add(pet_stats.max_mp))
        .and_then(|_| player_stats.attack.checked_add(pet_stats.attack))
        .ok_or(PetFusionError::ArithmeticOverflow)?;

    let mut next = player.clone();
    let next_pet = next.pet.as_mut().ok_or(PetFusionError::MissingPet)?;
    next_pet.fusion_type = fusion_type;
    next_pet.fusion_remaining_ms = duration_ms;
    next_pet.status = i8::from(PetStatus::Fusion);
    next.refresh_derived_vitals();
    next.hp = next.max_hp;
    next.mp = next.max_mp;
    next.refresh_derived_vitals();
    next.validate().map_err(|_| PetFusionError::InvalidState)?;
    *player = next;
    Ok(PetFusionOutcome { duration_ms })
}

/// Remove the temporary fusion projection and restore the disciple in protect
/// mode. The caller registers the pet in the live world before committing.
pub fn finish_pet_fusion(player: &mut PlayerSnapshot) -> Result<(), PetFusionError> {
    player
        .validate()
        .map_err(|_| PetFusionError::InvalidState)?;
    let pet = player.pet.as_ref().ok_or(PetFusionError::MissingPet)?;
    if !matches!(
        pet.fusion_type,
        PET_FUSION_TYPE | PET_PORATA_FUSION_TYPE | PET_PORATA2_FUSION_TYPE
    ) {
        return Err(PetFusionError::NotFused);
    }

    let mut next = player.clone();
    let next_pet = next.pet.as_mut().ok_or(PetFusionError::MissingPet)?;
    next_pet.fusion_type = 0;
    next_pet.fusion_remaining_ms = 0;
    next_pet.status = i8::from(PetStatus::Protect);
    next.refresh_derived_vitals();
    next.validate().map_err(|_| PetFusionError::InvalidState)?;
    *player = next;
    Ok(())
}

/// Namek HTVV permanently exchanges the current disciple for its power as
/// potential. Java accidentally leaves other classes stuck in status 5; Rust
/// rejects those classes instead.
pub fn absorb_pet_with_htvv(player: &mut PlayerSnapshot) -> Result<HtvvOutcome, PetFusionError> {
    player
        .validate()
        .map_err(|_| PetFusionError::InvalidState)?;
    if player.gender != Gender::Namek {
        return Err(PetFusionError::HtvvRequiresNamek);
    }
    let pet = player.pet.as_ref().ok_or(PetFusionError::MissingPet)?;
    if pet.fusion_type != 0 {
        return Err(PetFusionError::AlreadyFused);
    }
    PetStatus::try_from(pet.status).map_err(|_| PetFusionError::InvalidState)?;
    let potential_gain = pet.power;
    let potential = player
        .potential
        .checked_add(potential_gain)
        .ok_or(PetFusionError::ArithmeticOverflow)?;

    let mut next = player.clone();
    next.potential = potential;
    next.pet = None;
    next.refresh_derived_vitals();
    next.validate().map_err(|_| PetFusionError::InvalidState)?;
    *player = next;
    Ok(HtvvOutcome { potential_gain })
}

#[must_use]
pub fn fusion_item_icon(gender: Gender) -> i16 {
    if gender == Gender::Namek {
        3_901
    } else {
        3_790
    }
}

#[must_use]
pub fn encode_fusion_effect(fusion_type: i8, player_id: PlayerId) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(fusion_type);
    writer.write_i32(java_i32(player_id.0));
    writer.into_message(125)
}

#[must_use]
pub fn encode_fusion_item_time(gender: Gender, remaining_ms: u64) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(fusion_item_icon(gender));
    writer.write_i16(i16::try_from(remaining_ms / 1_000).unwrap_or(i16::MAX));
    writer.into_message(-106)
}

#[must_use]
pub fn encode_htvv_potential_gain(amount: i64) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(1);
    writer.write_i32(java_i32(amount));
    writer.into_message(-3)
}

fn java_i32(value: i64) -> i32 {
    let bytes = value.to_be_bytes();
    i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_domain::{AccountId, PetSnapshot};
    use nro_persistence::{MemoryPlayerRepository, NewPlayer, PlayerRepository};

    fn player(gender: Gender) -> PlayerSnapshot {
        let repository = MemoryPlayerRepository::new();
        repository
            .create(&NewPlayer {
                account_id: AccountId(1),
                name: "fusioner".to_owned(),
                gender,
                head: 0,
            })
            .unwrap();
        let mut player = repository.load_by_account(AccountId(1)).unwrap().unwrap();
        player.base_hp = 200;
        player.base_mp = 300;
        player.base_damage = 40;
        player.pet = Some(PetSnapshot {
            type_pet: 0,
            gender: 0,
            name: "Disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: i8::from(PetStatus::Protect),
            limit_power: 0,
            power: 1_500,
            potential: 0,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 120,
            base_damage: 25,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            hp: 100,
            mp: 120,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: Vec::new(),
        });
        player.refresh_derived_vitals();
        player
    }

    #[test]
    fn fusion_adds_pet_vitals_and_attack_then_restores_and_clamps() {
        let mut player = player(Gender::Earth);
        let base_stats = player.derived_stats();
        assert_eq!(
            (player.max_hp, player.max_mp),
            (base_stats.max_hp, base_stats.max_mp)
        );

        assert_eq!(
            begin_pet_fusion(&mut player),
            Ok(PetFusionOutcome {
                duration_ms: PET_FUSION_DURATION_MS
            })
        );
        let pet = player.pet.as_ref().unwrap();
        assert_eq!(
            (pet.fusion_type, pet.fusion_remaining_ms, pet.status),
            (PET_FUSION_TYPE, PET_FUSION_DURATION_MS, 4)
        );
        let pet_stats = player.pet.as_ref().unwrap().derived_stats();
        assert_eq!(
            (player.max_hp, player.max_mp, player.hp, player.mp),
            (
                base_stats.max_hp + pet_stats.max_hp,
                base_stats.max_mp + pet_stats.max_mp,
                base_stats.max_hp + pet_stats.max_hp,
                base_stats.max_mp + pet_stats.max_mp
            )
        );
        assert_eq!(
            player.derived_stats().attack,
            base_stats.attack + pet_stats.attack
        );

        player.hp = 250;
        player.mp = 400;
        finish_pet_fusion(&mut player).unwrap();
        let pet = player.pet.as_ref().unwrap();
        assert_eq!(
            (pet.fusion_type, pet.fusion_remaining_ms, pet.status),
            (0, 0, 1)
        );
        assert_eq!(
            (player.max_hp, player.max_mp),
            (base_stats.max_hp, base_stats.max_mp)
        );
        assert_eq!(player.derived_stats().attack, base_stats.attack);
    }

    #[test]
    fn rejected_fusion_and_htvv_leave_the_aggregate_unchanged() {
        let mut dead = player(Gender::Earth);
        dead.pet.as_mut().unwrap().hp = 0;
        let original = dead.clone();
        assert_eq!(begin_pet_fusion(&mut dead), Err(PetFusionError::PetDead));
        assert_eq!(dead, original);

        let mut earth = player(Gender::Earth);
        let original = earth.clone();
        assert_eq!(
            absorb_pet_with_htvv(&mut earth),
            Err(PetFusionError::HtvvRequiresNamek)
        );
        assert_eq!(earth, original);

        let mut overflow = player(Gender::Namek);
        overflow.potential = i64::MAX;
        let original = overflow.clone();
        assert_eq!(
            absorb_pet_with_htvv(&mut overflow),
            Err(PetFusionError::ArithmeticOverflow)
        );
        assert_eq!(overflow, original);
    }

    #[test]
    fn namek_htvv_removes_the_pet_and_adds_only_potential() {
        let mut player = player(Gender::Namek);
        let power = player.power;
        let potential = player.potential;
        assert_eq!(
            absorb_pet_with_htvv(&mut player),
            Ok(HtvvOutcome {
                potential_gain: 1_500
            })
        );
        assert!(player.pet.is_none());
        assert_eq!(player.power, power);
        assert_eq!(player.potential, potential + 1_500);
    }

    #[test]
    fn fusion_packets_match_java_byte_order() {
        let effect = encode_fusion_effect(4, PlayerId(0x0102_0304));
        assert_eq!(effect, Message::new(125, vec![4, 1, 2, 3, 4]));
        assert_eq!(
            encode_fusion_item_time(Gender::Namek, 600_000),
            Message::new(-106, vec![0x0F, 0x3D, 0x02, 0x58])
        );
        assert_eq!(
            encode_htvv_potential_gain(1_500),
            Message::new(-3, vec![1, 0, 0, 5, 0xDC])
        );
    }

    #[test]
    fn departure_packets_match_48_executed_java_rows() {
        let mut checked = 0;
        for row in include_str!("../testdata/pet_departure_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 12, "{row}");
            let pet_id = PlayerId(fields[2].parse().unwrap());
            let master_id = PlayerId(-pet_id.0);
            let power = fields[3].parse::<i64>().unwrap();
            let zone = nro_world::ZoneKey {
                map_id: nro_domain::MapId(fields[1].parse().unwrap()),
                zone_id: nro_domain::ZoneId(0),
            };
            let departure = nro_world::WorldUpdate {
                recipients: vec![master_id],
                event: nro_world::WorldEvent::PetLeft {
                    master_id,
                    pet_id,
                    zone,
                    actor: nro_world::PetActorContext {
                        identity: nro_world::ActorIdentity::default(),
                        session_id: 1,
                        zone,
                        sequence: 1,
                        departure: None,
                        presence: nro_world::PetPresenceContext {
                            sequence: 1,
                            zone: None,
                        },
                    },
                },
            };
            let visible = fields[1] != "21";
            let mut owner = Vec::new();
            let mut observer = Vec::new();
            match fields[0] {
                "htvv" => {
                    let mut player = player(Gender::Namek);
                    player.id = master_id;
                    player.pet.as_mut().unwrap().power = power;
                    let potential = player.potential;
                    let result = absorb_pet_with_htvv(&mut player).unwrap();
                    assert_eq!(result.potential_gain, power, "{row}");
                    assert_eq!(player.potential - potential, power, "{row}");
                    let effect = encode_fusion_effect(PET_FUSION_TYPE, master_id);
                    owner.push(effect.clone());
                    if visible {
                        observer.push(effect);
                        let packets = crate::encode_targeted_world_update(&departure).unwrap();
                        owner.extend(packets.iter().map(|packet| packet.message.clone()));
                        observer.extend(packets.into_iter().map(|packet| packet.message));
                    }
                    if result.potential_gain > 0 {
                        owner.push(encode_htvv_potential_gain(result.potential_gain));
                    }
                    owner.push(crate::encode_have_pet(&player));
                    assert_eq!(fields[6], "false", "{row}");
                    assert_eq!(fields[9], "false", "{row}");
                    assert_eq!(
                        fields[10].parse::<i64>().unwrap(),
                        result.potential_gain,
                        "{row}"
                    );
                }
                "disconnect" => {
                    if visible {
                        let response = nro_world::WorldResponse {
                            updates: vec![
                                nro_world::WorldUpdate {
                                    recipients: vec![master_id],
                                    event: nro_world::WorldEvent::PlayerLeft {
                                        player_id: master_id,
                                        zone,
                                        actor: nro_world::PlayerActorContext::for_encoding(zone),
                                    },
                                },
                                departure,
                            ],
                            ..nro_world::WorldResponse::default()
                        };
                        observer = crate::encode_world_response(&response).unwrap();
                    }
                    assert_eq!(fields[9], "true", "{row}");
                    assert_eq!(fields[10], "0", "{row}");
                }
                mode => panic!("unexpected departure mode: {mode}"),
            }
            let decode = |text: &str| {
                text.split(';')
                    .filter(|packet| !packet.is_empty())
                    .map(|packet| {
                        let (command, payload) = packet.split_once(':').unwrap();
                        Message::new(command.parse().unwrap(), hex_bytes(payload))
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(owner, decode(fields[4]), "owner: {row}");
            assert_eq!(observer, decode(fields[5]), "observer: {row}");
            assert_eq!(fields[7], "true", "{row}");
            let zone_cleared = if fields[0] == "htvv" && !visible {
                "false"
            } else {
                "true"
            };
            assert_eq!(fields[8], zone_cleared, "{row}");
            checked += 1;
        }
        assert_eq!(checked, 48);
    }

    #[test]
    fn fusion_control_and_vitals_match_16_executed_java_rows() {
        let mut checked = 0;
        for row in include_str!("../../nro-world/testdata/pet_fusion_java.tsv")
            .lines()
            .skip(1)
        {
            let fields = row.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 15, "{row}");
            let porata = fields[1].parse::<bool>().unwrap();
            let mut player = player(Gender::Earth);
            player.id = PlayerId(42);
            let pet = player.pet.as_mut().unwrap();
            pet.status = fields[2].parse().unwrap();
            pet.base_mp = 100;
            pet.hp = fields[5].parse().unwrap();
            pet.mp = fields[6].parse().unwrap();
            player.refresh_derived_vitals();
            let original = player.clone();
            let result = if porata {
                begin_porata_fusion(&mut player)
            } else {
                begin_pet_fusion(&mut player)
            };
            if fields[0] == "dead" {
                assert_eq!(result, Err(PetFusionError::PetDead), "{row}");
                assert_eq!(player, original, "{row}");
                assert_eq!((fields[13], fields[14]), ("none", "none"), "{row}");
            } else {
                let outcome = result.unwrap();
                let pet = player.pet.as_ref().unwrap();
                assert_eq!(pet.fusion_type, fields[3].parse::<i8>().unwrap(), "{row}");
                assert_eq!(
                    outcome.duration_ms > 0,
                    fields[4].parse::<bool>().unwrap(),
                    "{row}"
                );
                assert_eq!(pet.fusion_remaining_ms, outcome.duration_ms, "{row}");
                assert_eq!(
                    (pet.hp, pet.mp),
                    (fields[5].parse().unwrap(), fields[6].parse().unwrap()),
                    "{row}"
                );
                assert_eq!(
                    player.hp == player.max_hp && player.mp == player.max_mp,
                    fields[12].parse::<bool>().unwrap(),
                    "{row}"
                );
                let packet = encode_fusion_effect(pet.fusion_type, player.id);
                assert_eq!(packet, Message::new(125, hex_bytes(fields[13])), "{row}");
                if fields[0] == "late_hit" {
                    player.pet.as_mut().unwrap().hp -= 30;
                }
                if fields[0] == "late_death" {
                    player.pet.as_mut().unwrap().hp = 0;
                }
                finish_pet_fusion(&mut player).unwrap();
                let packet = encode_fusion_effect(0, player.id);
                assert_eq!(packet, Message::new(125, hex_bytes(fields[14])), "{row}");
            }
            let pet = player.pet.as_ref().unwrap();
            assert_eq!(
                (pet.hp, pet.mp, pet.status),
                (
                    fields[7].parse().unwrap(),
                    fields[8].parse().unwrap(),
                    fields[9].parse().unwrap()
                ),
                "{row}"
            );
            assert_eq!(pet.fusion_type, 0, "{row}");
            checked += 1;
        }
        assert_eq!(checked, 16);
    }

    fn hex_bytes(text: &str) -> Vec<u8> {
        assert_eq!(text.len() % 2, 0);
        text.as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }
}
