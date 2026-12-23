use crate::{ServiceError, mob_farm::boosted_mob_gold_quantity};
use nro_domain::{
    ActivationSetBonuses, ActivationSetKind, LegacyItemTimeEffect, PlayerSnapshot, SkillTemplateId,
};
use nro_protocol::{Message, MessageWriter};
use nro_world::PetEquipmentEffects;

pub fn encode_detailed_stats(
    player: &PlayerSnapshot,
    pet_subject: bool,
    now_ms: u64,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_u8(u8::from(pet_subject));
    let pet = pet_subject.then_some(player.pet.as_ref()).flatten();
    let available = !pet_subject || pet.is_some();
    writer.write_bool(available);
    if !available {
        writer.write_u8(0);
        return Ok(writer.into_message(111));
    }
    let stats = pet.map_or_else(
        || player.derived_stats_at(now_ms),
        |pet| pet.derived_stats(),
    );
    let sets = pet.map_or_else(
        || player.activation_set_bonuses(),
        |pet| pet.activation_set_bonuses(),
    );
    let technique = player.combat_technique_bonuses_at(now_ms);
    let (critical, reduction, dodge, hp_leech, mp_leech, boss, mob, reflect) =
        if let Some(pet) = pet {
            let effects = PetEquipmentEffects::from_equipment(&pet.equipment);
            (
                compound_percent(
                    i64::from(sets.critical_damage_percent) * 10,
                    effects.critical_damage_percent * 10,
                ),
                i64::from(sets.damage_reduction_percent.clamp(0, 100)) * 10,
                0,
                effects.hp_leech_percent * 10,
                effects.mp_leech_percent * 10,
                compound_percent(
                    i64::from(technique.boss_damage_percent),
                    effects.boss_damage_percent * 10,
                ),
                effects.mob_damage_percent * 10,
                0,
            )
        } else {
            let mut critical = compound_percent(
                i64::from(sets.critical_damage_percent) * 10,
                i64::from(technique.critical_damage_percent),
            );
            if player
                .item_time
                .legacy_effect_active(LegacyItemTimeEffect::Meal2, now_ms)
                && player
                    .item_time
                    .legacy_effect_icon(LegacyItemTimeEffect::Meal2)
                    == Some(8_061)
            {
                critical = compound_percent(critical, 50);
            }
            (
                critical,
                1_000
                    - (1_000 - i64::from(technique.damage_reduction_percent.clamp(0, 900)))
                        * (100 - i64::from(sets.damage_reduction_percent.clamp(0, 100)))
                        / 100,
                i64::from(technique.dodge_chance.clamp(0, 1_000)),
                i64::from(technique.hp_leech_percent.max(0)),
                i64::from(technique.mp_leech_percent.max(0)),
                i64::from(technique.boss_damage_percent.max(0)),
                i64::from(technique.mob_damage_percent.max(0)),
                i64::from(technique.reflect_damage_percent.max(0)),
            )
        };
    let equipment = pet.map_or(player.equipment.as_slice(), |pet| pet.equipment.as_slice());
    let equipment_factor =
        crate::mob_progression::apply_equipment_progression(1_000_000, equipment);
    let progression =
        equipment_factor.saturating_mul(1 + i64::from(sets.potential_multiplier.max(0))) / 1_000
            - 1_000;
    let mut rows: Vec<(&str, String)> = vec![
        ("HP", grouped(stats.max_hp)),
        ("KI", grouped(stats.max_mp)),
        ("Sức đánh", grouped(stats.attack)),
        ("Chí mạng", percent(stats.critical.clamp(0, 100) * 10)),
        ("ST chí mạng", percent(critical)),
        ("Giáp", grouped(stats.defense)),
        ("Giảm ST", percent(reduction)),
        ("ST boss", percent(boss)),
        ("ST quái", percent(mob)),
        ("Né đòn", percent(dodge)),
        ("Hút máu", percent(hp_leech)),
        ("Hút KI", percent(mp_leech)),
        ("Phản sát thương", percent(reflect)),
        ("TNSM trang bị", percent(progression)),
        (
            "May mắn",
            percent(
                i64::from(pet.map_or_else(
                    || player.effective_luck_percent(),
                    |pet| pet.effective_luck_percent(),
                )) * 10,
            ),
        ),
        (
            if pet_subject {
                "Vàng về sư phụ"
            } else {
                "Vàng từ quái"
            },
            percent(i64::from(boosted_mob_gold_quantity(player, 10_000, now_ms)) / 10 - 1_000),
        ),
    ];
    if pet_subject {
        rows.push((
            "May mắn về sư phụ",
            percent(i64::from(player.effective_luck_percent()) * 10),
        ));
    }
    append_set_rows(
        &mut rows,
        sets,
        |kind| {
            pet.map_or_else(
                || player.activation_set_piece_count(kind),
                |pet| pet.activation_set_piece_count(kind),
            )
        },
        nro_domain::beerus_set_piece_count(equipment),
    );
    if let Some(pet) = pet {
        let effects = PetEquipmentEffects::from_equipment(&pet.equipment);
        if effects.mob_hp_leech_percent > 0 {
            rows.push(("Hút HP quái", percent(effects.mob_hp_leech_percent * 10)));
        }
    }
    writer.write_u8(
        u8::try_from(rows.len())
            .map_err(|_| ServiceError::InvalidState("too many stat detail rows"))?,
    );
    for (label, value) in rows {
        writer.write_utf(label)?;
        writer.write_utf(&value)?;
    }
    Ok(writer.into_message(111))
}

fn append_set_rows(
    rows: &mut Vec<(&str, String)>,
    sets: ActivationSetBonuses,
    piece_count: impl Fn(ActivationSetKind) -> u8,
    beerus_pieces: u8,
) {
    let first_set_row = rows.len();
    for (kind, name) in [
        (ActivationSetKind::Songoku, "Sét Songoku"),
        (ActivationSetKind::TienShinhan, "Sét Thiên Xin Hăng"),
        (ActivationSetKind::Kirin, "Sét Krillin"),
        (ActivationSetKind::Picolo, "Sét Picolo"),
        (ActivationSetKind::OcTieu, "Sét Ốc Tiêu"),
        (ActivationSetKind::PikkoroDaimao, "Sét Pikkoro Daimao"),
        (ActivationSetKind::Kakarot, "Sét Kakarot"),
        (ActivationSetKind::Cadic, "Sét Cadic"),
        (ActivationSetKind::Nappa, "Sét Nappa"),
        (ActivationSetKind::Kaioken, "Sét Kaioken"),
        (ActivationSetKind::Slug, "Sét Slug"),
        (ActivationSetKind::DamageReduction, "Sét Broly"),
        (ActivationSetKind::Nail, "Sét Nail"),
        (ActivationSetKind::CadicM, "Sét Cadic M"),
        (ActivationSetKind::UniverseKaio, "Sét Kaio vũ trụ"),
        (ActivationSetKind::Gohan, "Sét Gohan"),
        (ActivationSetKind::Goten, "Sét Goten"),
        (ActivationSetKind::Frieza, "Sét Frieza"),
        (ActivationSetKind::Cumber, "Sét Cumber"),
        (ActivationSetKind::Champa, "Sét Champa"),
    ] {
        let pieces = piece_count(kind);
        if pieces > 0 {
            rows.push((name, format!("{pieces}/5 món")));
        }
    }
    if beerus_pieces > 0 {
        rows.push(("Sét Beerus", format!("{beerus_pieces}/5 món")));
    }
    if rows.len() == first_set_row {
        rows.push(("Sét kích hoạt", "Không có".to_owned()));
    }
    for (skill, name) in [
        (1, "ST Kamejoko bộ"),
        (2, "ST Đấm Demon bộ"),
        (3, "ST Masenko bộ"),
        (4, "ST Galick bộ"),
        (9, "ST Kaioken bộ"),
        (10, "ST Quả cầu bộ"),
        (11, "ST Makankosappo bộ"),
        (12, "ST Trứng bộ"),
        (14, "ST Tự sát bộ"),
        (17, "ST Liên hoàn bộ"),
    ] {
        let bonus = sets.skill_damage_percent(SkillTemplateId(skill));
        if bonus > 0 {
            rows.push((name, format!("+{}", percent(i64::from(bonus) * 10))));
        }
    }
    for (name, bonus) in [
        ("HP bộ", sets.max_hp_percent),
        ("KI bộ", sets.max_mp_percent),
        ("Sức đánh bộ", sets.attack_percent),
        ("Chí mạng bộ", sets.critical_percent),
        ("ST chí mạng bộ", sets.critical_damage_percent),
        ("Giảm ST bộ", sets.damage_reduction_percent),
        ("May mắn bộ", sets.luck_bonus),
        ("Vàng bộ", sets.gold_drop_percent),
        ("Thời gian TDHS bộ", sets.solar_flare_duration_percent),
        ("Thời gian khỉ bộ", sets.monkey_duration_percent),
        ("Giảm hồi Masenko", sets.masenko_cooldown_reduction_percent),
        ("Giảm hồi Frieza", sets.frieza_cooldown_reduction_percent),
    ] {
        if bonus > 0 {
            rows.push((name, format!("+{}", percent(i64::from(bonus) * 10))));
        }
    }
}

fn compound_percent(first: i64, second: i64) -> i64 {
    (1_000 + first.max(0)).saturating_mul(1_000 + second.max(0)) / 1_000 - 1_000
}

fn percent(tenths: i64) -> String {
    if tenths % 10 == 0 {
        format!("{}%", tenths / 10)
    } else {
        format!("{},{:01}%", tenths / 10, tenths.abs() % 10)
    }
}

fn grouped(value: i64) -> String {
    let digits = value.to_string();
    let mut output = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            output.push('.');
        }
        output.push(digit);
    }
    output
}
