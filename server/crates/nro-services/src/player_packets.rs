use crate::intrinsic::{
    FragmentSlot, TECHNIQUE_CORES, fragment_affix_description, fragment_slot_icon,
    fragment_slot_name, intrinsic_description, intrinsic_name, intrinsic_templates_for_gender,
    technique_bonuses_description, technique_core_description, technique_core_icon,
    technique_core_name,
};
use crate::{
    PET_FUSION_TYPE, PET_PORATA_FUSION_TYPE, PET_PORATA2_FUSION_TYPE, ServiceError,
    item_use::active_timed_item_states,
};
use nro_data::{GameCatalog, MapTemplate};
use nro_domain::{
    Gender, ItemOption, ItemStack, PetSnapshot, PlayerId, PlayerSnapshot, Position, ZoneId,
};
use nro_protocol::{Message, MessageWriter, ProtocolError};
use nro_world::MapItem;
use std::{collections::HashMap, hash::BuildHasher, path::Path};

const COMBAT_FLAG_TEMPLATE_IDS: [i16; 12] =
    [363, 364, 365, 366, 367, 368, 369, 370, 371, 519, 520, 747];
const COMBAT_FLAG_ICON_IDS: [i16; 12] = [
    2761, 2330, 2323, 2327, 2326, 2324, 2329, 2328, 2331, 4386, 4385, 2325,
];
pub const COMBAT_FLAG_COUNT: i8 = 12;
const CADIC_BLUE_COSTUME_ID: i16 = 1763;
const GOGETA_BLUE_COSTUME_ID: i16 = 1764;
const GOKU_GOD_COSTUME_ID: i16 = 1787;
const GOGETA_BLUE_PARTS: (i16, i16, i16) = (2193, 2196, 2197);

#[must_use]
pub fn encode_login_player_state(player: &PlayerSnapshot) -> Vec<Message> {
    vec![encode_player_stats(player), encode_clear_map()]
}

pub fn encode_client_ready(
    catalog: &GameCatalog,
    data_directory: &Path,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Result<Vec<Message>, ServiceError> {
    encode_client_ready_with_items(catalog, data_directory, player, client_version, &[])
}

pub fn encode_client_ready_with_items(
    catalog: &GameCatalog,
    data_directory: &Path,
    player: &PlayerSnapshot,
    client_version: u16,
    map_items: &[MapItem],
) -> Result<Vec<Message>, ServiceError> {
    Ok(vec![
        encode_clear_map(),
        encode_map_info_with_items(catalog, data_directory, player, map_items)?,
        encode_player_data(catalog, player, client_version)?,
        encode_player_stats(player),
        encode_have_pet(player),
    ])
}

pub fn encode_player_data(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Result<Message, ServiceError> {
    let (head, _, _) = player_appearance_parts(catalog, player);
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i32(java_i32(player.id.0));
    writer.write_u8(java_u8_i16(player.main_task.id));
    let gender = gender_code(player.gender);
    writer.write_i8(gender);
    writer.write_i16(head);
    writer.write_utf(&player.name)?;
    writer.write_u8(0);
    writer.write_u8(0);
    writer.write_i64(player.power);
    writer.write_i16(0);
    writer.write_i16(0);
    writer.write_i8(gender);

    let skills: Vec<_> = player
        .skills
        .iter()
        .filter(|skill| skill.point > 0)
        .filter_map(|skill| {
            catalog
                .skill_level(gender, skill.template_id, skill.point)
                .map(|(_, level)| level.skill_id)
        })
        .collect();
    writer.write_u8(java_u8(skills.len()));
    for skill_id in skills {
        writer.write_i16(skill_id);
    }

    if client_version >= 214 {
        writer.write_i64(player.gold);
    } else {
        writer.write_economy_i64(player.gold);
    }
    writer.write_economy_i64(player.ruby);
    writer.write_economy_i64(player.gems);

    write_item_slots(
        &mut writer,
        catalog,
        &player.equipment,
        player.equipment_capacity,
    )?;
    write_inventory_bag(&mut writer, catalog, player)?;
    write_item_slots(&mut writer, catalog, &player.box_items, player.box_capacity)?;

    let mut head_avatars: Vec<_> = catalog.head_avatars.iter().collect();
    head_avatars.sort_unstable_by_key(|(head_id, _)| **head_id);
    writer.write_u16(java_u16(head_avatars.len()));
    for (head_id, avatar_id) in head_avatars {
        writer.write_i16(java_i16(*head_id));
        writer.write_i16(java_i16(*avatar_id));
    }
    let mascot = match player.gender {
        Gender::Earth => [281, 361, 351],
        Gender::Namek => [512, 513, 536],
        Gender::Saiyan => [514, 515, 537],
    };
    for part in mascot {
        writer.write_i16(part);
    }
    writer.write_u8(u8::from(
        player.pet.as_ref().is_some_and(|pet| pet.fusion_type != 0),
    ));
    writer.write_i32(0);
    writer.write_u8(0);
    writer.write_i16(player_aura(catalog, player));
    writer.write_i8(player_front_effect(player));
    writer.write_i16(-1);
    Ok(writer.into_message(-30))
}

#[must_use]
pub fn encode_player_stats(player: &PlayerSnapshot) -> Message {
    let derived = player.derived_stats();
    let mut writer = MessageWriter::new();
    for value in [
        player.base_hp,
        player.base_mp,
        player.base_damage,
        derived.max_hp,
        derived.max_mp,
        player.hp.min(derived.max_hp),
        player.mp.min(derived.max_mp),
    ] {
        writer.write_stat_i64(value);
    }
    writer.write_u8(5);
    writer.write_u8(20);
    writer.write_u8(20);
    writer.write_u8(1);
    writer.write_stat_i64(derived.attack);
    writer.write_stat_i64(derived.defense);
    writer.write_i8(clamp_i8(derived.critical));
    writer.write_i64(player.potential);
    writer.write_i16(100);
    writer.write_stat_i64(player.base_defense);
    writer.write_i8(clamp_i8(i64::from(player.base_critical)));
    writer.into_message(-42)
}

/// Encode the Java command 112 packet for the currently selected intrinsic.
pub fn encode_intrinsic_info(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let template = catalog
        .intrinsics
        .get(&i32::from(player.intrinsic.id))
        .or_else(|| catalog.intrinsics.get(&0))
        .ok_or(ServiceError::InvalidState("intrinsic template is missing"))?;
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i16(java_i16(template.icon));
    writer.write_utf(&intrinsic_name(template, player.intrinsic))?;
    Ok(writer.into_message(112))
}

pub fn encode_intrinsic_list(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let templates = intrinsic_templates_for_gender(catalog, player.gender);
    let mut writer = MessageWriter::new();
    writer.write_i8(1);
    writer.write_i8(1);
    writer.write_utf("Nội tại")?;
    writer.write_u8(java_u8(templates.len()));
    for template in templates {
        writer.write_i16(java_i16(template.icon));
        writer.write_utf(&intrinsic_description(template))?;
    }
    Ok(writer.into_message(112))
}

pub fn encode_technique_info(
    _catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let core = player.intrinsic.technique.core;
    let rolled_affixes = player
        .intrinsic
        .technique
        .fragments
        .iter()
        .flat_map(|fragment| fragment.affixes)
        .filter(|affix| !matches!(affix.stat, nro_domain::FragmentStat::Empty))
        .count();
    let mut writer = MessageWriter::new();
    writer.write_i8(0);
    writer.write_i16(technique_core_icon(core));
    writer.write_utf(&format!(
        "{}\n{}\n4 lõi chỉ số: {rolled_affixes}/12 dòng đã tẩy\n{}",
        technique_core_name(core),
        technique_core_description(core),
        technique_bonuses_description(player.intrinsic.technique_bonuses())
    ))?;
    Ok(writer.into_message(112))
}

/// Encode the Java intrinsic selection list used by the client detail screen.
pub fn encode_technique_list(
    _catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(1);
    writer.write_i8(5);
    writer.write_utf("Lõi Chiêu Thức")?;
    writer.write_u8(java_u8(TECHNIQUE_CORES.len()));
    for core in TECHNIQUE_CORES {
        let selected = if player.intrinsic.technique.core == core {
            " [Đang dùng]"
        } else {
            ""
        };
        writer.write_i16(technique_core_icon(core));
        writer.write_utf(&format!(
            "{}{}\n{}",
            technique_core_name(core),
            selected,
            technique_core_description(core)
        ))?;
    }
    for slot_index in 0..4 {
        let slot = FragmentSlot::try_from(slot_index)
            .map_err(|_| ServiceError::InvalidState("invalid technique fragment slot"))?;
        writer.write_utf(fragment_slot_name(slot))?;
        writer.write_u8(3);
        let fragment = player.intrinsic.technique.fragments[slot_index];
        for affix in fragment.affixes {
            writer.write_i16(fragment_slot_icon(slot));
            writer.write_utf(&fragment_affix_description(affix))?;
        }
    }
    Ok(writer.into_message(112))
}

#[must_use]
pub fn encode_item_time(icon_id: i16, remaining_ms: u64) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(icon_id);
    writer.write_i16(i16::try_from(remaining_ms / 1_000).unwrap_or(i16::MAX));
    writer.into_message(-106)
}

#[must_use]
pub fn encode_auto_training_status(enabled: bool) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(u8::from(enabled));
    writer.into_message(-116)
}

/// Standard NRO `Service.HideNpc(npcId, isHide)` packet (`cmd -73`):
/// writes `[npc_id: u8, visible: u8]` where `0` = hidden and `1` = visible.
#[must_use]
pub fn encode_hide_npc(npc_id: i16, hidden: bool) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(u8::try_from(npc_id.clamp(0, 255)).unwrap_or(0));
    writer.write_u8(u8::from(!hidden));
    writer.into_message(-73)
}

/// Standard NRO Lucky Spin result packet (`cmd -127`):
/// subcommand `1` + reward icon IDs rolled by Thượng Đế's Vòng quay may mắn.
#[must_use]
pub fn encode_lucky_spin_result(icon_ids: &[i16]) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    let count = u8::try_from(icon_ids.len().min(usize::from(u8::MAX))).unwrap_or(u8::MAX);
    writer.write_u8(count);
    for &icon_id in icon_ids.iter().take(usize::from(count)) {
        writer.write_i16(icon_id);
    }
    writer.into_message(-127)
}

#[must_use]
pub fn encode_supported_item_times(player: &PlayerSnapshot, now_ms: u64) -> Vec<Message> {
    let mut messages = Vec::new();
    let auto_training_remaining = player.item_time.auto_training_remaining_ms(now_ms);
    if auto_training_remaining > 0 {
        messages.push(encode_item_time(4_387, auto_training_remaining));
    }
    for state in active_timed_item_states(player, now_ms) {
        messages.push(encode_item_time(state.icon_id, state.remaining_ms));
    }
    messages
}

#[must_use]
pub fn encode_skill_book_result(skill_id: i16, learned_new: bool) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(if learned_new { 23 } else { 62 });
    writer.write_i16(skill_id);
    writer.into_message(-30)
}

pub fn encode_skill_shortcuts(player: &PlayerSnapshot) -> Result<Vec<Message>, ServiceError> {
    ["KSkill", "OSkill"]
        .into_iter()
        .map(|name| {
            let mut writer = MessageWriter::new();
            writer.write_u8(61);
            writer.write_utf(name)?;
            writer.write_i32(10);
            for shortcut in player.skill_shortcuts {
                writer.write_i8(shortcut);
            }
            Ok(writer.into_message(-30))
        })
        .collect()
}

#[must_use]
pub fn encode_player_hp(player: &PlayerSnapshot) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(5);
    writer.write_stat_i64(player.hp);
    writer.into_message(-30)
}

#[must_use]
pub fn encode_player_mp(player: &PlayerSnapshot) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(6);
    writer.write_stat_i64(player.mp);
    writer.into_message(-30)
}

#[must_use]
pub fn encode_player_stamina(stamina: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(stamina);
    writer.into_message(-68)
}

/// Encode the Java `-69` max stamina packet sent in `sendInfo`.
#[must_use]
pub fn encode_max_stamina(max_stamina: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(max_stamina);
    writer.into_message(-69)
}

/// Encode the Java `-97` năng động packet sent in `sendInfo`.
/// The Java server always writes `writeInt(0)` here.
#[must_use]
pub fn encode_nang_dong() -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(0);
    writer.into_message(-97)
}

/// Encode the Java `-119` top rank packet sent in `sendInfo`.
/// Rank is 0 when no rank has been assigned yet.
#[must_use]
pub fn encode_top_rank(rank: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(rank);
    writer.into_message(-119)
}

#[must_use]
pub fn encode_player_ate_bean(player: &PlayerSnapshot) -> Message {
    encode_entity_ate_bean(player.id, player.hp, player.max_hp)
}

#[must_use]
pub fn encode_pet_ate_bean(master_id: PlayerId, pet: &PetSnapshot) -> Message {
    encode_entity_ate_bean(
        PlayerId(master_id.0.saturating_neg()),
        pet.hp,
        pet.derived_stats().max_hp,
    )
}

fn encode_entity_ate_bean(entity_id: PlayerId, hp: i64, max_hp: i64) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(14);
    writer.write_i32(java_i32(entity_id.0));
    writer.write_stat_i64(hp);
    writer.write_u8(1);
    writer.write_stat_i64(max_hp);
    writer.into_message(-30)
}

pub fn encode_item_action_confirmation(
    action: i8,
    container: i8,
    slot: i8,
    text: &str,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(action);
    writer.write_i8(container);
    writer.write_i8(slot);
    writer.write_utf(text)?;
    Ok(writer.into_message(-43))
}

#[must_use]
pub fn encode_flag_bag(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player.id.0));
    writer.write_i8(java_byte(client_flag_bag(catalog, player, client_version)));
    writer.into_message(-64)
}

#[must_use]
pub fn encode_flag_bag_value(player_id: PlayerId, flag_bag: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    writer.write_i8(java_byte(flag_bag));
    writer.into_message(-64)
}

#[must_use]
pub fn encode_combat_flag_menu() -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_u8(
        u8::try_from(COMBAT_FLAG_TEMPLATE_IDS.len()).expect("combat flag count must fit u8"),
    );
    for template_id in COMBAT_FLAG_TEMPLATE_IDS {
        writer.write_i16(template_id);
        writer.write_u8(1);
        match template_id {
            363 => {
                writer.write_u8(73);
                writer.write_i16(0);
            }
            371 => {
                writer.write_u8(88);
                writer.write_i16(10);
            }
            _ => {
                writer.write_u8(88);
                writer.write_i16(5);
            }
        }
    }
    writer.into_message(-103)
}

#[must_use]
pub fn encode_combat_flag_entity(entity_id: PlayerId, flag: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i32(java_i32(entity_id.0));
    writer.write_i8(flag);
    writer.into_message(-103)
}

pub fn encode_combat_flag_icon(flag: i8) -> Result<Message, ServiceError> {
    let icon_id = usize::try_from(flag)
        .ok()
        .and_then(|index| COMBAT_FLAG_ICON_IDS.get(index))
        .copied()
        .ok_or(ServiceError::InvalidState("combat flag index is invalid"))?;
    let mut writer = MessageWriter::new();
    writer.write_u8(2);
    writer.write_i8(flag);
    writer.write_i16(icon_id);
    Ok(writer.into_message(-103))
}

#[must_use]
pub fn encode_call_dragon_appear(player: &PlayerSnapshot, dragon_kind: u8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i16(player.map_id.0);
    writer.write_i16(player.zone_id.0);
    writer.write_i32(java_i32(player.id.0));
    writer.write_i16(player.position.x);
    writer.write_i16(player.position.y);
    writer.write_u8(dragon_kind);
    let _ = writer.write_utf(&player.name);
    writer.into_message(-83)
}

#[must_use]
pub fn encode_call_dragon_depart() -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.into_message(-83)
}

#[must_use]
pub fn encode_player_appearance(catalog: &GameCatalog, player: &PlayerSnapshot) -> Message {
    let (head, body, leg) = player_appearance_parts(catalog, player);
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i32(java_i32(player.id.0));
    writer.write_i16(head);
    writer.write_i16(body);
    writer.write_i16(leg);
    writer.write_u8(0);
    writer.into_message(-90)
}

#[must_use]
pub fn equipped_pet_follow(catalog: &GameCatalog, player: &PlayerSnapshot) -> Option<i16> {
    player
        .equipment
        .iter()
        .find(|item| item.slot == 10)
        .and_then(|item| catalog.items.get(&item.template_id))
        .map(|template| template.icon_id.wrapping_sub(1))
}

#[must_use]
pub fn encode_pet_follow(player_id: PlayerId, small_id: Option<i16>) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    let Some(small_id) = small_id.filter(|small_id| *small_id != 0) else {
        writer.write_u8(0);
        return writer.into_message(31);
    };

    writer.write_u8(1);
    writer.write_i16(small_id);
    writer.write_u8(1);
    writer.write_u8(8);
    for frame in 0..8 {
        writer.write_u8(frame);
    }
    let size = if small_id == 15_067 { 65 } else { 75 };
    writer.write_i16(size);
    writer.write_i16(size);
    writer.into_message(31)
}

#[must_use]
pub fn equipped_player_effects(catalog: &GameCatalog, player: &PlayerSnapshot) -> Vec<(i16, i8)> {
    [(11, 1), (12, 0)]
        .into_iter()
        .filter_map(|(slot, layer)| {
            player
                .equipment
                .iter()
                .find(|item| item.slot == slot)
                .and_then(|item| catalog.items.get(&item.template_id))
                .map(|template| (template.part, layer))
                .filter(|(effect_id, _)| *effect_id >= 0)
        })
        .collect()
}

#[must_use]
pub fn encode_player_effect(player_id: PlayerId, effect_id: i16, layer: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i32(java_i32(player_id.0));
    writer.write_i16(effect_id);
    writer.write_i8(layer);
    writer.write_i8(-1);
    writer.write_i16(1);
    writer.write_u8(0);
    writer.into_message(-128)
}

#[must_use]
pub fn encode_remove_player_effect(player_id: PlayerId, effect_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i32(java_i32(player_id.0));
    writer.write_i16(effect_id);
    writer.into_message(-128)
}
#[must_use]
pub fn encode_start_charge(player_id: PlayerId, skill_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(1);
    writer.write_i32(java_i32(player_id.0));
    writer.write_i16(skill_id);
    writer.into_message(-45)
}

#[must_use]
pub fn encode_stop_charge(player_id: PlayerId) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(3);
    writer.write_i32(java_i32(player_id.0));
    writer.into_message(-45)
}

#[must_use]
pub fn encode_clear_map() -> Message {
    Message::new(-22, Vec::new())
}

#[must_use]
pub fn encode_have_pet(player: &PlayerSnapshot) -> Message {
    Message::new(-107, vec![u8::from(player.pet.is_some())])
}

/// Encode the two packets Java sends when the client opens the pet panel.
///
/// The legacy server sends base values in `-109` first, followed by the
/// detailed `-107` mode `2` packet. `cn.readInt` is enabled in this source,
/// so the five base values and derived vitals use Java `int` width.
pub fn encode_pet_information(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Result<Vec<Message>, ServiceError> {
    let Some(pet) = player.pet.as_ref() else {
        return Ok(Vec::new());
    };
    Ok(vec![
        encode_pet_base_stats(pet),
        encode_pet_detail(catalog, pet, client_version)?,
    ])
}

#[must_use]
pub fn encode_pet_base_stats(pet: &PetSnapshot) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_stat_i64(pet.base_hp);
    writer.write_stat_i64(pet.base_mp);
    writer.write_stat_i64(pet.base_damage);
    writer.write_stat_i64(pet.base_defense);
    writer.write_i32(pet.base_critical);
    writer.into_message(-109)
}

pub fn encode_pet_detail(
    catalog: &GameCatalog,
    pet: &PetSnapshot,
    client_version: u16,
) -> Result<Message, ServiceError> {
    let derived = pet.derived_stats();
    let mut writer = MessageWriter::new();
    writer.write_u8(2);
    writer.write_i16(pet_avatar(pet));
    write_item_slots(&mut writer, catalog, &pet.equipment, pet.equipment_capacity)?;

    // V239 is the only Java client version that repeats the base pet stats in
    // the detail packet; V231 (the target client here) skips this section.
    if client_version == 239 {
        writer.write_stat_i64(pet.base_hp);
        writer.write_stat_i64(pet.base_mp);
        writer.write_stat_i64(pet.base_damage);
        writer.write_stat_i64(pet.base_defense);
        writer.write_i32(pet.base_critical);
    }
    writer.write_stat_i64(pet.hp);
    writer.write_stat_i64(derived.max_hp);
    writer.write_stat_i64(pet.mp);
    writer.write_stat_i64(derived.max_mp);
    writer.write_stat_i64(derived.attack);
    writer.write_utf(&pet.name)?;
    writer.write_utf(&pet_level_text(pet.gender, pet.power))?;
    writer.write_i64(pet.power);
    writer.write_i64(pet.potential);
    writer.write_i8(pet.status);
    writer.write_i16(pet.stamina);
    writer.write_i16(pet.max_stamina);
    writer.write_i8(java_i8(derived.critical));
    writer.write_stat_i64_legacy_i16(derived.defense);
    writer.write_u8(4);
    for index in 0..4 {
        let skill = pet.skills.get(index);
        if let Some(skill) = skill.filter(|skill| skill.point > 0 && skill.template_id.0 >= 0) {
            let Some((_, level)) = catalog.skill_level_any_class(skill.template_id, skill.point)
            else {
                return Err(ServiceError::InvalidState("pet skill level is not loaded"));
            };
            writer.write_i16(level.skill_id);
        } else {
            writer.write_i16(-1);
            writer.write_utf(pet_skill_unlock_text(index))?;
        }
    }
    Ok(writer.into_message(-107))
}

fn pet_avatar(pet: &PetSnapshot) -> i16 {
    match pet.type_pet {
        1 => 297,
        2 => 508,
        3 => 237,
        4 => 550,
        5 => 1_476,
        6 => 1_479,
        7 => 1_482,
        8 => 1_422,
        9 => 1_485,
        10 => 1_457,
        11 => 2_355,
        _ => match pet.gender {
            1 => 305,
            2 => 303,
            _ => 304,
        },
    }
}

fn pet_level_text(gender: i8, power: i64) -> String {
    let level = match power {
        ..=2_999 => 0,
        3_000..=14_999 => 1,
        15_000..=39_999 => 2,
        40_000..=89_999 => 3,
        90_000..=169_999 => 4,
        170_000..=339_999 => 5,
        340_000..=699_999 => 6,
        700_000..=1_499_999 => 7,
        1_500_000..=14_999_999 => 8,
        15_000_000..=149_999_999 => 9,
        150_000_000..=1_499_999_999 => 10,
        1_500_000_000..=4_999_999_999 => 11,
        5_000_000_000..=9_999_999_999 => 12,
        10_000_000_000..=39_999_999_999 => 13,
        40_000_000_000..=50_009_999_999 => 14,
        50_010_000_000..=60_009_999_999 => 15,
        60_010_000_000..=70_009_999_999 => 16,
        70_010_000_000..=80_009_999_999 => 17,
        80_010_000_000..=100_009_999_999 => 18,
        100_010_000_000..=11_100_009_999_999 => 19,
        _ => 20,
    };
    let planet = match gender {
        1 => "Namếc",
        2 => "Xayda",
        _ => "Trái Đất",
    };
    match level {
        0 => "Tân thủ".to_owned(),
        1 => "Tập sự sơ cấp".to_owned(),
        2 => "Tập sự trung cấp".to_owned(),
        3 => "Tập sự cao cấp".to_owned(),
        4 => "Tân binh".to_owned(),
        5 => "Chiến binh".to_owned(),
        6 => "Chiến binh cao cấp".to_owned(),
        7 => "Vệ binh".to_owned(),
        8 => "Vệ binh hoàng gia".to_owned(),
        9..=12 => format!(
            "Siêu {} cấp {}",
            if gender == 0 { "nhân" } else { planet },
            level - 8
        ),
        13..=15 => format!("Thần {planet} cấp {}", level - 12),
        16 => "Giới Vương Thần cấp 1".to_owned(),
        17 => "Giới Vương Thần cấp 2".to_owned(),
        18 => "Giới Vương Thần cấp 3".to_owned(),
        19 => "Thần hủy diệt cấp 1".to_owned(),
        _ => "Thần hủy diệt cấp 2".to_owned(),
    }
}

fn pet_skill_unlock_text(index: usize) -> &'static str {
    match index {
        0 => "Kỹ năng cơ bản của đệ tử",
        1 => "Cần đạt sức mạnh 150tr để mở",
        2 => "Cần đạt sức mạnh 1tỷ5 để mở",
        _ => "Cần đạt sức mạnh 20tỷ để mở",
    }
}

#[must_use]
pub fn encode_currency(player: &PlayerSnapshot, client_version: u16) -> Message {
    let mut writer = MessageWriter::new();
    if client_version >= 214 {
        writer.write_i64(player.gold);
    } else {
        writer.write_economy_i64(player.gold);
    }
    writer.write_economy_i64(player.gems);
    writer.write_economy_i64(player.ruby);
    writer.into_message(6)
}

pub fn encode_item_bag_update(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    write_inventory_bag(&mut writer, catalog, player)?;
    Ok(writer.into_message(-36))
}

pub fn encode_item_body_update(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let (head, _, _) = player_appearance_parts(catalog, player);
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i16(head);
    write_item_slots_for_update(
        &mut writer,
        catalog,
        &player.equipment,
        player.equipment_capacity,
    )?;
    Ok(writer.into_message(-37))
}

pub fn encode_item_box_update(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    write_item_slots(&mut writer, catalog, &player.box_items, player.box_capacity)?;
    Ok(writer.into_message(-35))
}

#[must_use]
pub fn encode_open_item_box() -> Message {
    Message::new(-35, vec![1])
}

#[must_use]
pub fn encode_open_item_effect(source_icon_id: i16, reward_icon_id: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(6);
    writer.write_i16(source_icon_id);
    writer.write_i16(reward_icon_id);
    writer.into_message(-81)
}

pub fn encode_player_presence(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    client_version: u16,
) -> Result<Message, ServiceError> {
    encode_player_presence_with_targeting_and_transport(catalog, player, client_version, 0, 0, 0)
}

pub fn encode_player_presence_with_targeting(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    client_version: u16,
    pk_type: i8,
    flag: i8,
) -> Result<Message, ServiceError> {
    encode_player_presence_with_targeting_and_transport(
        catalog,
        player,
        client_version,
        pk_type,
        flag,
        0,
    )
}

pub fn encode_player_presence_with_targeting_and_transport(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
    client_version: u16,
    pk_type: i8,
    flag: i8,
    spaceship_model: i8,
) -> Result<Message, ServiceError> {
    let (head, body, leg) = player_appearance_parts(catalog, player);
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player.id.0));
    writer.write_i32(player.clan_id.map_or(-1, |cid| java_i32(cid.0)));
    writer.write_u8(caption_level(catalog, player.power));
    writer.write_bool(false);
    writer.write_i8(pk_type);
    let gender = gender_code(player.gender);
    writer.write_i8(gender);
    writer.write_i8(gender);
    writer.write_i16(head);
    writer.write_utf(&player.name)?;
    writer.write_stat_i64(player.hp);
    writer.write_stat_i64(player.max_hp);
    writer.write_i16(body);
    writer.write_i16(leg);
    writer.write_i8(java_byte(client_flag_bag(catalog, player, client_version)));
    writer.write_i8(-1);
    writer.write_i16(player.position.x);
    writer.write_i16(player.position.y);
    writer.write_i16(0);
    writer.write_i16(0);
    writer.write_u8(0);
    writer.write_i8(spaceship_model);
    writer.write_u8(0);
    writer.write_i16(equipped_mount(catalog, player));
    writer.write_i8(flag);
    writer.write_u8(u8::from(
        player.pet.as_ref().is_some_and(|pet| pet.fusion_type != 0),
    ));
    writer.write_i16(player_aura(catalog, player));
    writer.write_i8(player_front_effect(player));
    writer.write_i16(-1);
    Ok(writer.into_message(-5))
}

#[must_use]
pub fn encode_player_exit(player_id: PlayerId) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    writer.into_message(-6)
}

#[must_use]
pub fn encode_player_move(player_id: PlayerId, position: Position) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    writer.write_i16(position.x);
    writer.write_i16(position.y);
    writer.into_message(-7)
}

#[must_use]
pub fn encode_player_death(player_id: PlayerId, position: Position) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i8(java_i8(player_id.0));
    writer.write_i16(position.x);
    writer.write_i16(position.y);
    writer.into_message(-17)
}

#[must_use]
pub fn encode_player_death_observer(player_id: PlayerId, position: Position) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(java_i16(java_i32(player_id.0)));
    writer.write_u8(0);
    writer.write_i16(position.x);
    writer.write_i16(position.y);
    writer.into_message(-8)
}

#[must_use]
pub fn encode_spaceship_arrival(player_id: PlayerId, has_tennis_spaceship: bool) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    writer.write_u8(if has_tennis_spaceship { 3 } else { 1 });
    writer.into_message(-65)
}

#[must_use]
pub fn encode_time_transport(max_time_seconds: i16, transport_type: i8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i16(max_time_seconds);
    writer.write_i8(transport_type);
    writer.into_message(-105)
}

pub fn encode_capsule_map_list(maps: &[(&MapTemplate, bool)]) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(
        u8::try_from(maps.len())
            .map_err(|_| ServiceError::InvalidState("capsule map list exceeds byte capacity"))?,
    );
    for (map, is_previous) in maps {
        let name = if *is_previous {
            format!("Về chỗ cũ: {}", map.name)
        } else if matches!(map.name.as_str(), "Nhà Broly" | "Nhà Gôhan" | "Nhà Moori") {
            "Về nhà".to_owned()
        } else {
            map.name.clone()
        };
        writer.write_utf(&name)?;
        writer.write_utf(capsule_planet_name(map))?;
    }
    Ok(writer.into_message(-91))
}

#[must_use]
pub fn encode_zone_list<S: BuildHasher>(
    map: &MapTemplate,
    populations: &HashMap<ZoneId, usize, S>,
) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(java_u8_i16(map.zones));
    for zone in 0..map.zones {
        let zone_id = ZoneId(zone);
        let players = populations.get(&zone_id).copied().unwrap_or_default();
        let status = if players < 5 {
            0
        } else if players < 8 {
            1
        } else {
            2
        };
        writer.write_u8(java_u8_i16(zone));
        writer.write_u8(status);
        writer.write_u8(java_u8(players));
        writer.write_u8(java_u8_i16(map.max_players_per_zone));
        writer.write_u8(0);
    }
    writer.into_message(29)
}

// The map template planet is also used for scenery. Display the destination
// here without mutating travel permissions, map rendering or packet indices.
fn capsule_planet_name(map: &MapTemplate) -> &str {
    match map.id.0 {
        0..=6 | 21 | 24 | 27..=30 | 39 | 42 | 45..=47 | 111 | 146 | 164 => "Trái Đất",
        7..=13 | 22 | 25 | 31..=34 | 40 | 43 => "Namếc",
        14..=20 | 23 | 26 | 35..=38 | 41 | 44 => "Xayda",
        48 | 50 | 116 => "Hành tinh Kaio",
        84 | 104 => "Siêu thị",
        85..=91 | 151 | 154 | 166 | 175 | 176 => &map.name,
        131..=133 => "Hành tinh Yardart",
        139 | 140 => "Hành tinh Potaufeu",
        155 | 165 | 167 => "Hành tinh ngục tù",
        105..=110 => "Hành tinh Cold",
        160..=163 => "Hành tinh Plant",
        _ => planet_name(map.planet),
    }
}

const fn planet_name(planet: i8) -> &'static str {
    match planet {
        0 => "Trái Đất",
        1 => "Namếc",
        2 => "Xayda",
        _ => "",
    }
}

pub fn encode_map_info(
    catalog: &GameCatalog,
    data_directory: &Path,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    encode_map_info_with_items(catalog, data_directory, player, &[])
}

pub fn encode_map_info_with_items(
    catalog: &GameCatalog,
    data_directory: &Path,
    player: &PlayerSnapshot,
    map_items: &[MapItem],
) -> Result<Message, ServiceError> {
    encode_map_info_with_items_and_transport(catalog, data_directory, player, map_items, 0)
}

pub fn encode_map_info_with_items_and_transport(
    catalog: &GameCatalog,
    data_directory: &Path,
    player: &PlayerSnapshot,
    map_items: &[MapItem],
    spaceship_model: i8,
) -> Result<Message, ServiceError> {
    let map = catalog
        .maps
        .get(&player.map_id)
        .ok_or(ServiceError::InvalidState("player map template is missing"))?;
    let mut writer = MessageWriter::new();
    writer.write_u8(java_u8_i16(map.id.0));
    writer.write_i8(map.planet);
    writer.write_i8(map.tile_id);
    writer.write_i8(map.bg_id);
    writer.write_i8(map.map_type);
    writer.write_utf(&map.name)?;
    writer.write_u8(java_u8_i16(player.zone_id.0));
    writer.write_i16(player.position.x);
    writer.write_i16(player.position.y);

    writer.write_u8(java_u8(map.waypoints.len()));
    for waypoint in &map.waypoints {
        writer.write_i16(waypoint.min_x);
        writer.write_i16(waypoint.min_y);
        writer.write_i16(waypoint.max_x);
        writer.write_i16(waypoint.max_y);
        writer.write_bool(waypoint.is_enter);
        writer.write_bool(waypoint.is_offline);
        writer.write_utf(&waypoint.name)?;
    }

    let snow=if catalog.noel_active && player.zone_id.0>=2 {
        nro_data::noel::snow_spawn(map)
    }else{None};
    writer.write_u8(java_u8(map.mob_spawns.len()+usize::from(snow.is_some())));
    for spawn in map.mob_spawns.iter().chain(snow.iter()) {
        for _ in 0..5 {
            writer.write_bool(false);
        }
        writer.write_u8(java_u8_i16(spawn.template_id.0));
        writer.write_u8(0);
        writer.write_stat_i64(spawn.max_hp);
        writer.write_i8(spawn.level);
        writer.write_stat_i64(spawn.max_hp);
        writer.write_i16(spawn.position.x);
        writer.write_i16(spawn.position.y);
        writer.write_u8(5);
        writer.write_u8(0);
        writer.write_bool(false);
    }

    writer.write_u8(0);
    let npc_spawns = map
        .npc_spawns
        .iter()
        .filter(|spawn| (spawn.template_id.0!=79||catalog.noel_active) && java_npc_visible_to_player(player, spawn.template_id));
    let npc_count = npc_spawns.clone().count();
    writer.write_u8(java_u8(npc_count));
    for spawn in npc_spawns {
        let template = catalog
            .npcs
            .get(&spawn.template_id)
            .ok_or(ServiceError::InvalidState("map NPC template is missing"))?;
        writer.write_u8(1);
        writer.write_i16(spawn.position.x);
        writer.write_i16(spawn.position.y);
        writer.write_u8(java_u8_i16(spawn.template_id.0));
        writer.write_i16(template.avatar);
    }

    writer.write_u8(java_u8(map_items.len()));
    for item in map_items {
        writer.write_i16(java_i16(item.id));
        writer.write_i16(item.template_id.0);
        writer.write_i16(item.position.x);
        writer.write_i16(item.position.y);
        writer.write_i32(item.owner.map_or(-1, |owner| java_i32(owner.0)));
    }
    if let Some(background) = load_cached_map_item_bg(data_directory, map.id.0) {
        writer.write_bytes(&background);
    } else {
        writer.write_u16(0);
    }
    writer.write_u16(java_u16(map.effects.len()));
    for effect in &map.effects {
        writer.write_utf(&effect.key)?;
        writer.write_utf(&effect.value)?;
    }
    writer.write_i8(map.bg_type);
    writer.write_i8(spaceship_model);
    writer.write_u8(u8::from(map.id.0 == 148));
    Ok(writer.into_message(-24))
}

fn load_cached_map_item_bg(
    data_directory: &Path,
    map_id: i16,
) -> Option<std::sync::Arc<[u8]>> {
    use std::sync::{Arc, OnceLock, RwLock};
    static MAP_BG_CACHE: OnceLock<RwLock<HashMap<(std::path::PathBuf, i16), Option<Arc<[u8]>>>>> =
        OnceLock::new();
    let cache = MAP_BG_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let key = (data_directory.to_path_buf(), map_id);
    if let Ok(guard) = cache.read()
        && let Some(entry) = guard.get(&key)
    {
        return entry.clone();
    }
    let loaded: Option<Arc<[u8]>> = std::fs::read(
        data_directory
            .join("map")
            .join("item_bg_map_data")
            .join(map_id.to_string()),
    )
    .ok()
    .map(Arc::from);
    if let Ok(mut guard) = cache.write() {
        if guard.len() >= 1_024 {
            guard.clear();
        }
        guard.insert(key, loaded.clone());
    }
    loaded
}

#[must_use]
pub fn encode_no_clan() -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(-1);
    writer.into_message(-53)
}

#[must_use]
pub fn encode_empty_clan_list() -> Message {
    Message::new(-47, vec![0])
}

pub fn encode_player_menu(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player.id.0));
    writer.write_i64(player.power);
    let caption = catalog
        .captions
        .get(usize::from(caption_level(catalog, player.power)))
        .map_or("", |caption| {
            caption.text_for_gender(gender_code(player.gender))
        });
    writer.write_utf(caption)?;
    Ok(writer.into_message(-79))
}

pub fn encode_player_submenu() -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(63);
    writer.write_u8(1);
    writer.write_utf("Chức năng khác")?;
    writer.write_utf("Oẳn tù tì, cứu sát, mua skin,...")?;
    writer.write_i16(504);
    Ok(writer.into_message(-30))
}

pub fn java_npc_visible_to_player(
    player: &PlayerSnapshot,
    npc_id: nro_domain::NpcTemplateId,
) -> bool {
    if npc_id.0 == 38
        && player.map_id != nro_domain::MapId(102)
        && player.main_task.id < 24
    {
        return false;
    }
    if npc_id.0 == 39 && !matches!(player.map_id.0, 0 | 5 | 7 | 13 | 14 | 20) {
        return false;
    }
    npc_id.0 != 50
        || player.mabu_egg.is_some()
        || player.map_id.0 != 21 + i16::from(gender_code(player.gender))
}

pub fn encode_notice(text: &str) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(text)?;
    Ok(writer.into_message(-25))
}

pub fn encode_server_notification(text: &str) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(text)?;
    Ok(writer.into_message(93))
}

#[must_use]
pub fn encode_login_failed() -> Message {
    Message::new(-102, vec![0])
}

#[must_use]
pub fn encode_create_character_prompt() -> Message {
    Message::new(2, Vec::new())
}

fn write_inventory_bag(
    writer: &mut MessageWriter,
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<(), ServiceError> {
    write_item_slots_for_update(
        writer,
        catalog,
        &player.inventory,
        player.inventory_capacity,
    )
}

fn write_item_slots(
    writer: &mut MessageWriter,
    catalog: &GameCatalog,
    items: &[ItemStack],
    capacity: usize,
) -> Result<(), ServiceError> {
    let items: HashMap<_, _> = items
        .iter()
        .map(|item| (usize::from(item.slot), item))
        .collect();
    writer.write_u8(java_u8(capacity));
    for slot in 0..capacity {
        if let Some(item) = items.get(&slot) {
            write_item(writer, catalog, item, false)?;
        } else {
            writer.write_i16(-1);
        }
    }
    Ok(())
}

fn write_item_slots_for_update(
    writer: &mut MessageWriter,
    catalog: &GameCatalog,
    items: &[ItemStack],
    capacity: usize,
) -> Result<(), ServiceError> {
    let items: HashMap<_, _> = items
        .iter()
        .map(|item| (usize::from(item.slot), item))
        .collect();
    writer.write_u8(java_u8(capacity));
    for slot in 0..capacity {
        if let Some(item) = items.get(&slot) {
            write_item(writer, catalog, item, true)?;
        } else {
            writer.write_i16(-1);
        }
    }
    Ok(())
}

fn write_item(
    writer: &mut MessageWriter,
    catalog: &GameCatalog,
    item: &ItemStack,
    normalize_large_option: bool,
) -> Result<(), ServiceError> {
    writer.write_i16(item.template_id.0);
    writer.write_economy_i64(item.quantity);
    let template = catalog.items.get(&item.template_id);
    let mut item_options = crate::public_item_options_for_item(item.template_id, &item.options);
    if template.is_some_and(|template| template.item_type == 5) {
        crate::test_game::sort_costume_options(&mut item_options);
    }
    if item_options.is_empty() && (item.template_id.0 == 457 || item.template_id.0 == 1705) {
        item_options.push(ItemOption {
            option_id: 30,
            param: 1,
        });
    }
    let info = item_options
        .iter()
        .filter_map(|option| {
            catalog
                .item_options
                .iter()
                .find(|template| template.id == option.option_id)
                .map(|template| template.name.replace('#', &option.param.to_string()))
        })
        .collect::<String>();
    writer.write_utf(&info)?;
    let content = template.map_or_else(String::new, |template| {
        format!("Yêu cầu sức mạnh {} trở lên", template.power_required)
    });
    writer.write_utf(&content)?;
    writer.write_u8(java_u8(item_options.len()));
    for option in &item_options {
        let (option_id, param) = if normalize_large_option && option.option_id == 213 {
            if option.param > 1_000_000 {
                (223, option.param / 1_000_000)
            } else if option.param > 1_000 {
                (222, option.param / 1_000)
            } else {
                (option.option_id, option.param)
            }
        } else {
            (option.option_id, option.param)
        };
        writer.write_item_option_id(option_id);
        writer.write_i16(java_i16(param));
    }
    Ok(())
}

fn gender_code(gender: Gender) -> i8 {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

fn default_player_parts(gender: Gender) -> (i16, i16) {
    match gender {
        Gender::Namek => (59, 60),
        Gender::Earth | Gender::Saiyan => (57, 58),
    }
}

pub fn equipped_player_parts(catalog: &GameCatalog, player: &PlayerSnapshot) -> (i16, i16) {
    let defaults = default_player_parts(player.gender);
    let equipped_part = |slot: u16| {
        player
            .equipment
            .iter()
            .find(|item| item.slot == slot)
            .and_then(|item| catalog.items.get(&item.template_id))
            .map(|template| template.part)
            .filter(|part| *part >= 0)
    };
    // Java gives a costume (body slot 5) precedence over armor slots 0/1.
    // Some event costumes only override one or two of the three parts.
    let costume = player
        .equipment
        .iter()
        .find(|item| item.slot == 5)
        .and_then(|item| catalog.items.get(&item.template_id));
    let body = costume
        .and_then(|template| (template.body >= 0).then_some(template.body))
        .or_else(|| equipped_part(0))
        .unwrap_or(defaults.0);
    let leg = costume
        .and_then(|template| (template.leg >= 0).then_some(template.leg))
        .or_else(|| equipped_part(1))
        .unwrap_or(defaults.1);
    (body, leg)
}

#[must_use]
pub fn is_goku_costume(id: i16) -> bool {
    matches!(
        id,
        1553 | 1587
            | 1588
            | 1589
            | 1590
            | 1593
            | 1595
            | 1498
            | 1454
            | 1424
            | 1384
            | 1155
            | 968
            | 957
            | 945
            | 938
            | 922
            | 904
    )
}

#[must_use]
pub fn is_cadic_costume(id: i16) -> bool {
    matches!(
        id,
        CADIC_BLUE_COSTUME_ID | 1693 | 1500 | 875 | 959 | 970 | 1156 | 1378
    )
}

fn is_blue_goku_cadic_fusion(owner_costume: Option<i16>, pet_costume: Option<i16>) -> bool {
    matches!(
        (owner_costume, pet_costume),
        (Some(1590), Some(CADIC_BLUE_COSTUME_ID)) | (Some(CADIC_BLUE_COSTUME_ID), Some(1590))
    )
}

#[must_use]
pub fn is_goku_cadic_fusion(c1: Option<i16>, c2: Option<i16>) -> bool {
    match (c1, c2) {
        (Some(a), Some(b)) => {
            (is_goku_costume(a) && is_cadic_costume(b))
                || (is_cadic_costume(a) && is_goku_costume(b))
        }
        _ => false,
    }
}

pub fn player_appearance_parts(catalog: &GameCatalog, player: &PlayerSnapshot) -> (i16, i16, i16) {
    if nro_domain::van_hon_phien::is_vuong_lam_vip_combo(player) {
        return nro_domain::van_hon_phien::VUONG_LAM_VIP_PARTS;
    }
    if let Some(pet) = player.pet.as_ref().filter(|pet| pet.fusion_type != 0) {
        let player_costume = player
            .equipment
            .iter()
            .find(|item| item.slot == 5)
            .map(|item| item.template_id.0);
        let pet_costume = pet
            .equipment
            .iter()
            .find(|item| item.slot == 5)
            .map(|item| item.template_id.0);
        if is_blue_goku_cadic_fusion(player_costume, pet_costume) {
            return GOGETA_BLUE_PARTS;
        }
        if is_goku_cadic_fusion(player_costume, pet_costume) {
            return (1578, 1581, 1582);
        }
        if nro_domain::is_admin_pet_type(pet.type_pet) {
            return (2358, 2359, 2360);
        }
        match (pet.fusion_type, player.gender) {
            (PET_FUSION_TYPE | PET_PORATA_FUSION_TYPE, Gender::Namek) => return (391, 392, 393),
            (PET_FUSION_TYPE, Gender::Earth | Gender::Saiyan) => return (380, 381, 382),
            (PET_PORATA_FUSION_TYPE, Gender::Earth | Gender::Saiyan) => return (383, 384, 385),
            (PET_PORATA2_FUSION_TYPE, Gender::Earth) => return (870, 871, 872),
            (PET_PORATA2_FUSION_TYPE, Gender::Namek) => return (873, 874, 875),
            (PET_PORATA2_FUSION_TYPE, Gender::Saiyan) => return (867, 868, 869),
            _ => {}
        }
    }
    let (body, leg) = equipped_player_parts(catalog, player);
    let costume_head = player
        .equipment
        .iter()
        .find(|item| item.slot == 5)
        .and_then(|item| catalog.items.get(&item.template_id))
        .and_then(|template| (template.head >= 0).then_some(template.head));
    (costume_head.unwrap_or(player.head), body, leg)
}

fn custom_costume_aura(template_id: i16) -> Option<i16> {
    match template_id {
        1762 | 1767 => Some(37),
        GOGETA_BLUE_COSTUME_ID => Some(90),
        1766 => Some(87),
        1768 => Some(10),
        1769 => Some(80),
        1770 => Some(89),
        1771 => Some(31),
        1772 | 1789 => Some(5),
        1773 => Some(12),
        1774 => Some(20),
        1775 => Some(2),
        1776 | 1777 => Some(22),
        1778 | 1779 | 1795 => Some(16),
        1783 => Some(77),
        GOKU_GOD_COSTUME_ID => Some(13),
        1796 => Some(24),
        1797 => Some(14),
        1798 => Some(95),
        1816 => Some(96),
        1817 => Some(95),
        1823 => Some(95),
        1825 => Some(95),
        1766..=1789 | 1793..=1798 => Some(60),
        _ => None,
    }
}

pub fn player_aura(catalog: &GameCatalog, player: &PlayerSnapshot) -> i16 {
    if nro_domain::van_hon_phien::is_vuong_lam_vip_combo(player) {
        return 95;
    }
    if let Some(pet) = player.pet.as_ref().filter(|pet| pet.fusion_type != 0) {
        let player_costume = player
            .equipment
            .iter()
            .find(|item| item.slot == 5)
            .map(|item| item.template_id.0);
        let pet_costume = pet
            .equipment
            .iter()
            .find(|item| item.slot == 5)
            .map(|item| item.template_id.0);
        if is_blue_goku_cadic_fusion(player_costume, pet_costume) {
            return 90;
        }
        if is_goku_cadic_fusion(player_costume, pet_costume) {
            return 91;
        }
        if nro_domain::is_admin_pet_type(pet.type_pet) {
            return 95;
        }
    }
    let costume_aura = player
        .equipment
        .iter()
        .find(|item| item.slot == 5)
        .and_then(|item| catalog.items.get(&item.template_id))
        .and_then(|template| match template.id.0 {
            1735 => Some(83),
            1087 => Some(26),
            1088 | 1089 => Some(25),
            1090 => Some(27),
            1091 => Some(24),
            1208 => Some(6),
            1209 => Some(7),
            1210 => Some(13),
            1234..=1236 => Some(29),
            1255 | 1257 | 1265 => Some(19),
            1274 | 1275 => Some(10),
            1276 | 1590 | CADIC_BLUE_COSTUME_ID => Some(60),
            1277 | 1593 => Some(61),
            1302 => Some(1),
            1309 => Some(2),
            1371 | 1378 | 1380 | 1381 => Some(3),
            1383..=1385 | 1391 | 1587 | 1595 => Some(57),
            1396 => Some(36),
            1424 | 1436 | 1437 | 1454 => Some(37),
            1442 => Some(31),
            1450 => Some(59),
            1553 | 1693 => Some(84),
            1632 | 1657 => Some(56),
            1658..=1663 | 1667 => Some(88),
            1674 | 1697 => Some(91),
            1684 => Some(86),
            1685 => Some(85),
            1698 | 1700 => Some(90),
            1761 => Some(28),
            template_id => custom_costume_aura(template_id),
        });
    let radar_aura = player
        .radar_cards
        .iter()
        .find(|card| card.active && card.level >= nro_domain::MAX_RADAR_LEVEL)
        .and_then(|card| catalog.radars.get(&i32::from(card.template_id.0)))
        .map(|template| template.aura_id)
        .filter(|aura| *aura >= 0);
    costume_aura.or(radar_aura).unwrap_or(match player.power {
        180_000_000_000.. => 84,
        120_000_000_000.. => 83,
        110_000_000_000.. => 82,
        80_000_000_000.. => 6,
        _ => -1,
    })
}

fn player_front_effect(player: &PlayerSnapshot) -> i8 {
    if player.item_time.noel.has_ice_ring() {return 9;}
    if player.equipment_capacity < 10 {
        return -1;
    }
    let minimum_level = (0..5_u16)
        .map(|slot| {
            player
                .equipment
                .iter()
                .find(|item| item.slot == slot)
                .and_then(|item| {
                    item.options
                        .iter()
                        .find(|option| option.option_id == 72)
                        .map(|option| option.param)
                })
        })
        .collect::<Option<Vec<_>>>()
        .and_then(|levels| levels.into_iter().min());
    match minimum_level {
        Some(8..) => 8,
        Some(7) => 7,
        Some(6) => 6,
        Some(5) => 5,
        Some(4) => 4,
        _ => -1,
    }
}

pub(crate) fn equipped_flag_bag(catalog: &GameCatalog, player: &PlayerSnapshot) -> i16 {
    player
        .equipment
        .iter()
        .find(|item| item.slot == 8)
        .and_then(|item| catalog.items.get(&item.template_id))
        .map_or(-1, |template| template.part)
}

fn client_flag_bag(catalog: &GameCatalog, player: &PlayerSnapshot, client_version: u16) -> i16 {
    let flag_bag = equipped_flag_bag(catalog, player);
    if client_version >= 228 && flag_bag == 83 {
        205
    } else {
        flag_bag
    }
}

fn equipped_mount(catalog: &GameCatalog, player: &PlayerSnapshot) -> i16 {
    let Some(template) = player
        .equipment
        .iter()
        .find(|item| item.slot == 9)
        .and_then(|item| catalog.items.get(&item.template_id))
    else {
        return -1;
    };
    match template.item_type {
        24 => {
            let gender = gender_code(player.gender);
            if template.gender < 3 && template.gender != gender {
                -1
            } else {
                template.id.0
            }
        }
        23 if template.id.0 < 500 => template.id.0,
        23 if template.part >= 0 => template.part.checked_add(30_000).unwrap_or(-1),
        _ => -1,
    }
}

fn caption_level(catalog: &GameCatalog, power: i64) -> u8 {
    catalog
        .caption_powers
        .iter()
        .rposition(|required| power >= *required)
        .map_or(0, java_u8)
}

#[cfg(test)]
fn clamp_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value.is_negative() {
        i32::MIN
    } else {
        i32::MAX
    })
}

fn clamp_i8(value: i64) -> i8 {
    i8::try_from(value).unwrap_or(if value.is_negative() {
        i8::MIN
    } else {
        i8::MAX
    })
}

fn java_i8(value: i64) -> i8 {
    let bytes = value.to_be_bytes();
    i8::from_be_bytes([bytes[7]])
}

fn java_i32(value: i64) -> i32 {
    let bytes = value.to_be_bytes();
    i32::from_be_bytes(bytes[4..].try_into().expect("four-byte slice"))
}

fn java_i16(value: i32) -> i16 {
    let bytes = value.to_be_bytes();
    i16::from_be_bytes(bytes[2..].try_into().expect("two-byte slice"))
}

fn java_u8(value: usize) -> u8 {
    value.to_le_bytes()[0]
}

pub(crate) fn java_byte(value: i16) -> i8 {
    (value & 0xFF) as i8
}

fn java_u8_i16(value: i16) -> u8 {
    value.to_le_bytes()[0]
}

fn java_u16(value: usize) -> u16 {
    let bytes = value.to_le_bytes();
    u16::from_le_bytes([bytes[0], bytes[1]])
}

#[must_use]
pub fn encode_create_clan_flags(catalog: &GameCatalog) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    let flag_ids = [
        0, 8, 7, 6, 5, 4, 3, 2, 1, 18, 17, 16, 15, 14, 13, 12, 11, 10, 9, 27, 26, 25, 24, 23, 36,
        32, 33, 34, 35, 19, 22, 21, 20, 29,
    ];
    let flags: Vec<_> = flag_ids
        .iter()
        .filter_map(|id| catalog.flag_bags.get(id))
        .collect();
    writer.write_u8(java_u8(flags.len()));
    for flag in flags {
        writer.write_u8(java_u8(usize::try_from(flag.id).unwrap_or(0)));
        let _ = writer.write_utf(&flag.name);
        writer.write_i32(java_i32(flag.gold));
        writer.write_i32(java_i32(flag.gem));
    }
    writer.into_message(-46)
}

#[must_use]
pub fn encode_clan_list(clans: &[nro_persistence::ClanRecord], search: &str) -> Message {
    let search_lower = search.to_lowercase();
    let matches: Vec<_> = clans
        .iter()
        .filter(|clan| search_lower.is_empty() || clan.name.to_lowercase().contains(&search_lower))
        .take(20)
        .collect();

    let mut writer = MessageWriter::new();
    writer.write_u8(java_u8(matches.len()));
    for clan in matches {
        let leader_name = clan
            .members
            .iter()
            .find(|m| m.role == 0)
            .map_or("", |m| &m.name);
        writer.write_i32(java_i32(clan.id.0));
        let _ = writer.write_utf(&clan.name);
        let _ = writer.write_utf(&clan.slogan);
        writer.write_u8(clan.img_id);
        let _ = writer.write_utf(&clan.power_point.to_string());
        let _ = writer.write_utf(leader_name);
        writer.write_u8(java_u8(clan.members.len()));
        writer.write_u8(clan.max_member);
        writer.write_i32(clan.create_time);
    }
    writer.into_message(-47)
}

#[must_use]
pub fn encode_clan_member_list(clan: &nro_persistence::ClanRecord) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(java_u8(clan.members.len()));
    for member in &clan.members {
        writer.write_i32(java_i32(member.id.0));
        writer.write_i16(member.head);
        writer.write_i16(-1);
        writer.write_i16(member.leg);
        writer.write_i16(member.body);
        let _ = writer.write_utf(&member.name);
        writer.write_u8(member.role);
        let _ = writer.write_utf(&format_clan_power(member.power));
        writer.write_i32(member.donate);
        writer.write_i32(member.receive_donate);
        writer.write_i32(member.clan_point);
        writer.write_i32(member.join_time);
    }
    writer.into_message(-50)
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClanMessagePacket {
    pub id: i32,
    pub message_type: u8,
    pub player_id: nro_domain::PlayerId,
    pub player_name: String,
    pub role: u8,
    pub time: i32,
    pub text: String,
    pub color: u8,
    pub receive_donate: u8,
    pub max_donate: u8,
    pub is_new: u8,
}

pub fn encode_clan_message(message: &ClanMessagePacket) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    write_clan_message_body(&mut writer, message)?;
    Ok(writer.into_message(-51))
}

#[must_use]
pub fn encode_my_clan(
    clan: Option<&nro_persistence::ClanRecord>,
    player_id: nro_domain::PlayerId,
) -> Message {
    encode_my_clan_with_messages(clan, player_id, &[])
}

#[must_use]
pub fn encode_my_clan_with_messages(
    clan: Option<&nro_persistence::ClanRecord>,
    player_id: nro_domain::PlayerId,
    messages: &[ClanMessagePacket],
) -> Message {
    encode_my_clan_packet(clan, player_id, messages, None)
}

#[must_use]
pub fn encode_my_clan_with_progress(
    clan: Option<&nro_persistence::ClanRecord>,
    player_id: nro_domain::PlayerId,
    messages: &[ClanMessagePacket],
    next_level_experience: Option<i32>,
) -> Message {
    encode_my_clan_packet(
        clan,
        player_id,
        messages,
        Some(next_level_experience.unwrap_or(0)),
    )
}

fn encode_my_clan_packet(
    clan: Option<&nro_persistence::ClanRecord>,
    player_id: nro_domain::PlayerId,
    messages: &[ClanMessagePacket],
    next_level_experience: Option<i32>,
) -> Message {
    let mut writer = MessageWriter::new();
    let Some(clan) = clan else {
        writer.write_i32(-1);
        return writer.into_message(-53);
    };

    let leader_name = clan
        .members
        .iter()
        .find(|m| m.role == 0)
        .map_or("", |m| &m.name);
    let my_role = clan
        .members
        .iter()
        .find(|m| m.id == player_id)
        .map_or(1, |m| m.role);

    writer.write_i32(java_i32(clan.id.0));
    let _ = writer.write_utf(&clan.name);
    let _ = writer.write_utf(&clan.slogan);
    writer.write_u8(clan.img_id);
    let _ = writer.write_utf(&clan.power_point.to_string());
    let _ = writer.write_utf(leader_name);
    writer.write_u8(java_u8(clan.members.len()));
    writer.write_u8(clan.max_member);
    writer.write_u8(my_role);
    writer.write_i32(clan.clan_point);
    writer.write_u8(clan.level);

    for member in &clan.members {
        writer.write_i32(java_i32(member.id.0));
        writer.write_i16(member.head);
        writer.write_i16(-1);
        writer.write_i16(member.leg);
        writer.write_i16(member.body);
        let _ = writer.write_utf(&member.name);
        writer.write_u8(member.role);
        let _ = writer.write_utf(&format_clan_power(member.power));
        writer.write_i32(member.donate);
        writer.write_i32(member.receive_donate);
        writer.write_i32(member.clan_point);
        writer.write_i32(member.member_point);
        writer.write_i32(member.join_time);
    }
    writer.write_u8(java_u8(messages.len()));
    for message in messages.iter().take(usize::from(u8::MAX)) {
        let _ = write_clan_message_body(&mut writer, message);
    }
    if let Some(experience) = next_level_experience {
        writer.write_i32(experience);
    }
    writer.into_message(-53)
}

fn write_clan_message_body(
    writer: &mut MessageWriter,
    message: &ClanMessagePacket,
) -> Result<(), ServiceError> {
    writer.write_u8(message.message_type);
    writer.write_i32(message.id);
    writer.write_i32(java_i32(message.player_id.0));
    writer.write_utf(&message.player_name)?;
    writer.write_u8(message.role);
    writer.write_i32(message.time);
    match message.message_type {
        0 => {
            writer.write_utf(&message.text)?;
            writer.write_u8(message.color);
        }
        1 => {
            writer.write_u8(message.receive_donate);
            writer.write_u8(message.max_donate);
            writer.write_u8(message.is_new);
        }
        2 => {}
        _ => {}
    }
    Ok(())
}

pub fn format_clan_power(value: i64) -> String {
    [(1_000_000_000, 'B'), (1_000_000, 'M'), (1_000, 'K')]
        .into_iter()
        .find(|(unit, _)| value >= *unit)
        .map_or_else(
            || value.to_string(),
            |(unit, suffix)| format_scaled(value, unit, suffix),
        )
}

fn format_scaled(value: i64, unit: i64, suffix: char) -> String {
    let hundredths = value.saturating_mul(100).saturating_add(unit / 2) / unit;
    format!("{}.{:02}{suffix}", hundredths / 100, hundredths % 100)
}

pub fn flag_bag_effect_icons(template: &nro_data::FlagBagTemplate) -> Vec<i16> {
    template
        .icon_data
        .split(',')
        .map(|s| s.trim().trim_matches(|c| c == '[' || c == ']'))
        .filter_map(|s| s.parse::<i16>().ok())
        .collect()
}

#[must_use]
pub fn encode_icon_flag_choose(template: &nro_data::FlagBagTemplate) -> Message {
    let mut writer = MessageWriter::new();
    let effects = flag_bag_effect_icons(template);
    writer.write_u8(java_u8(usize::try_from(template.id).unwrap_or(0)));
    writer.write_u8(java_u8(effects.len() + 1));
    writer.write_i16(java_i16(template.icon_id));
    for effect_icon in effects {
        writer.write_i16(effect_icon);
    }
    writer.into_message(-62)
}

#[must_use]
pub fn encode_icon_effect_flag(template: &nro_data::FlagBagTemplate) -> Message {
    let mut writer = MessageWriter::new();
    let effects = flag_bag_effect_icons(template);
    writer.write_u8(java_u8(usize::try_from(template.id).unwrap_or(0)));
    writer.write_u8(java_u8(effects.len()));
    for effect_icon in effects {
        writer.write_i16(effect_icon);
    }
    writer.into_message(-63)
}

#[must_use]
pub fn encode_clan_id(
    player_id: nro_domain::PlayerId,
    clan_id: Option<nro_domain::ClanId>,
) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    writer.write_i32(clan_id.map_or(-1, |cid| java_i32(cid.0)));
    writer.into_message(-61)
}

#[must_use]
pub fn encode_player_aura(catalog: &GameCatalog, player: &PlayerSnapshot) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(4);
    writer.write_i32(java_i32(player.id.0));
    writer.write_i16(player_aura(catalog, player));
    writer.write_i8(player_front_effect(player));
    writer.into_message(127)
}

pub fn encode_clan_invite(
    inviter_name: &str,
    clan_name: &str,
    clan_id: i32,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(&format!("{inviter_name} mời bạn vào bang {clan_name}"))?;
    writer.write_i32(clan_id);
    writer.write_i32(758435);
    Ok(writer.into_message(-57))
}

pub fn encode_ok_notice(text: &str) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_utf(text)?;
    Ok(writer.into_message(-26))
}

pub fn encode_compacted_item_bag_update(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ServiceError> {
    encode_item_bag_update(catalog, player)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AchievementEntry {
    pub info1: String,
    pub info2: String,
    pub money: i32,
    pub is_finish: bool,
    pub is_receive: bool,
}

pub fn encode_achievement_list(entries: &[AchievementEntry]) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_u8(u8::try_from(entries.len()).unwrap_or(u8::MAX));
    for entry in entries {
        writer.write_utf(&entry.info1)?;
        writer.write_utf(&entry.info2)?;
        writer.write_i16(i16::try_from(entry.money).unwrap_or(0));
        writer.write_bool(entry.is_finish);
        writer.write_bool(entry.is_receive);
    }
    Ok(writer.into_message(-76))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TopEntry {
    pub rank: i32,
    pub player_id: i32,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub name: String,
    pub info1: String,
    pub info2: String,
}

pub fn encode_top_list(
    title: &str,
    entries: &[TopEntry],
    client_version: u16,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_utf(title)?;
    writer.write_u8(u8::try_from(entries.len()).unwrap_or(u8::MAX));
    for entry in entries {
        writer.write_i32(entry.rank);
        writer.write_i32(entry.player_id);
        writer.write_i16(entry.head);
        if client_version >= 214 {
            writer.write_i16(-1);
        }
        writer.write_i16(entry.body);
        writer.write_i16(entry.leg);
        writer.write_utf(&entry.name)?;
        writer.write_utf(&entry.info1)?;
        writer.write_utf(&entry.info2)?;
    }
    Ok(writer.into_message(-96))
}

#[must_use]
pub fn encode_monkey_presence(player_id: PlayerId, head: i16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_i32(java_i32(player_id.0));
    writer.write_i16(head);
    writer.write_i16(193);
    writer.write_i16(194);
    writer.write_u8(1);
    writer.into_message(-90)
}

#[must_use]
pub fn encode_player_hp_observer(player: &PlayerSnapshot) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(14);
    writer.write_i32(java_i32(player.id.0));
    writer.write_stat_i64(player.hp);
    writer.write_u8(0);
    writer.into_message(-30)
}

#[must_use]
pub fn encode_player_speed(player_id: PlayerId, speed: u8) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(8);
    writer.write_i32(java_i32(player_id.0));
    writer.write_u8(speed);
    writer.into_message(-30)
}

#[must_use]
pub fn encode_player_hp_mp_money(player: &PlayerSnapshot, client_version: u16) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(4);
    if client_version >= 214 {
        writer.write_i64(player.gold);
    } else {
        writer.write_economy_i64(player.gold);
    }
    writer.write_economy_i64(player.gems);
    writer.write_stat_i64(player.hp);
    writer.write_stat_i64(player.mp);
    writer.write_economy_i64(player.ruby);
    writer.into_message(-30)
}

#[must_use]
pub fn encode_chienlinh(player_id: PlayerId, small_id: Option<i16>) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_i32(java_i32(player_id.0));
    let Some(small_id) = small_id.filter(|small_id| *small_id != 0) else {
        writer.write_u8(0);
        return writer.into_message(31);
    };
    writer.write_u8(1);
    writer.write_i16(small_id);
    writer.write_u8(1);
    writer.write_u8(8);
    for i in 0..8_u8 {
        writer.write_u8(i);
    }
    let size = if small_id == 15067 { 65 } else { 225 };
    writer.write_i16(size);
    writer.write_i16(size);
    writer.into_message(31)
}

#[must_use]
pub fn encode_pet_aura(player_id: PlayerId, pet: &PetSnapshot) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(4);
    writer.write_i32(java_i32(-player_id.0));
    writer.write_i16(pet_aura(pet));
    writer.write_i8(-1);
    writer.into_message(127)
}

#[must_use]
pub fn pet_aura(pet: &PetSnapshot) -> i16 {
    let costume_aura = pet
        .equipment
        .iter()
        .find(|item| item.slot == 5)
        .and_then(|item| match item.template_id.0 {
            1590 | CADIC_BLUE_COSTUME_ID => Some(60),
            1593 => Some(61),
            1553 | 1693 => Some(84),
            1697 => Some(91),
            template_id => custom_costume_aura(template_id),
        });
    costume_aura.unwrap_or(match pet.power {
        80_000_000_000.. => 13,
        60_000_000_000.. => 12,
        40_000_000_000.. => 11,
        _ => -1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("detailed_stats_tests.rs");
    include!("player_display_restoration_tests.rs");
    include!("player_fusion_appearance_tests.rs");
    include!("player_costume_aura_tests.rs");
    include!("wide_stats_packet_tests.rs");
    include!("santa_location_tests.rs");
    use nro_data::MapTemplate;
    use nro_domain::{
        AccountId, FragmentAffix, FragmentQuality, FragmentStat, ItemOption, ItemStack,
        ItemTemplateId, LearnedSkill, MapId, PlayerId, Position, SkillTemplateId, TechniqueCore,
        ZoneId,
    };

    fn player() -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId(45),
            account_id: AccountId(691),
            clan_id: None,
            name: "broly".to_owned(),
            gender: Gender::Saiyan,
            head: 29,
            has_tennis_spaceship: false,
            account_protection_enabled: false,
            rebirth_count: 0,
            magic_tree: nro_domain::MagicTreeState::default(),
            charms: nro_domain::CharmState::default(),
            intrinsic: nro_domain::IntrinsicState::default(),
            item_time: nro_domain::ItemTimeState::default(),
            map_id: MapId(0),
            zone_id: ZoneId(0),
            position: Position { x: 465, y: 336 },
            hp: 1_400,
            max_hp: 1_500,
            mp: 190,
            max_mp: 200,
            limit_power: 0,
            power: 1_000,
            potential: 2_000,
            stamina: 1_000,
            max_stamina: 1_000,
            base_hp: 1_500,
            base_mp: 200,
            base_damage: 203,
            base_defense: 0,
            base_critical: 0,
            point_state: nro_domain::PointCalculationState::default(),
            fusion_points: nro_domain::FusionPointBonuses::default(),
            activity_points: 0,
            gold: 100,
            gems: 2,
            ruby: 3,
            coupon: 0,
            event_currency: 0,
            event_points: nro_domain::EventPointState::default(),
            black_ball_rewards: nro_domain::BlackBallRewardState::default(),
            used_gift_codes: Vec::new(),
            radar_cards: Vec::new(),
            friends: Vec::new(),
            enemies: Vec::new(),
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            inventory: Vec::new(),
            inventory_capacity: 2,
            inventory_slot_created_at_ms: vec![0; 2],
            box_items: Vec::new(),
            box_capacity: 0,
            box_slot_created_at_ms: Vec::new(),
            main_task: nro_domain::MainTaskProgress::default(),
            mabu_egg: None,
            pet: None,
            skills: Vec::new(),
            skill_shortcuts: [-1; 10],
            selected_skill: None,
            version: 0,
        }
    }

    fn packet_pet() -> PetSnapshot {
        PetSnapshot {
            type_pet: 1,
            gender: 2,
            name: "Đệ tử".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 1,
            limit_power: 0,
            power: 1_500_000,
            potential: 2_000,
            stamina: 900,
            max_stamina: 1_000,
            point_state: nro_domain::PointCalculationState::default(),
            base_hp: 100,
            base_mp: 120,
            base_damage: 20,
            base_defense: 3,
            base_critical: 4,
            hp: 90,
            mp: 100,
            equipment: vec![ItemStack {
                slot: 0,
                template_id: ItemTemplateId(9),
                quantity: 1,
                options: vec![
                    ItemOption {
                        option_id: 6,
                        param: 30,
                    },
                    ItemOption {
                        option_id: 7,
                        param: 5,
                    },
                    ItemOption {
                        option_id: 14,
                        param: 3,
                    },
                    ItemOption {
                        option_id: 47,
                        param: 2,
                    },
                    ItemOption {
                        option_id: 50,
                        param: 10,
                    },
                ],
                created_at_ms: 0,
            }],
            equipment_capacity: 2,
            equipment_slot_created_at_ms: vec![0, 0],
            skills: vec![
                LearnedSkill {
                    template_id: SkillTemplateId(4),
                    point: 1,
                    last_used_at_ms: 0,
                    current_level: 1,
                },
                LearnedSkill {
                    template_id: SkillTemplateId(-1),
                    point: 0,
                    last_used_at_ms: 0,
                    current_level: 0,
                },
                LearnedSkill {
                    template_id: SkillTemplateId(-1),
                    point: 0,
                    last_used_at_ms: 0,
                    current_level: 0,
                },
                LearnedSkill {
                    template_id: SkillTemplateId(-1),
                    point: 0,
                    last_used_at_ms: 0,
                    current_level: 0,
                },
            ],
        }
    }

    #[test]
    fn login_failed_packet_clears_client_login_state() {
        assert_eq!(encode_login_failed(), Message::new(-102, vec![0]));
    }

    #[test]
    fn supported_item_time_packets_match_java_command_minus_106() {
        let mut player = player();
        player.item_time.activate_holy_water(5, 1_801_000).unwrap();
        player.item_time.activate_capsule_detector(1_000);
        player.item_time.activate_disciple_double(1_000);
        player.item_time.activate_mask(1_000);
        player.item_time.activate_demon_tail(1_000);
        let messages = encode_supported_item_times(&player, 1_000);
        assert_eq!(messages.len(), 5);
        assert!(messages.iter().all(|message| message.command == -106));
        assert_eq!(
            messages[0],
            Message::new(-106, vec![0x55, 0x76, 0x07, 0x08])
        );
        assert_eq!(
            messages[1],
            Message::new(-106, vec![0x0A, 0xC6, 0x07, 0x08])
        );
        assert_eq!(
            messages[2],
            Message::new(-106, vec![0x13, 0xD0, 0x07, 0x08])
        );
        assert_eq!(
            messages[3],
            Message::new(-106, vec![0x34, 0xE4, 0x07, 0x08])
        );
        assert_eq!(
            messages[4],
            Message::new(-106, vec![0x1B, 0xED, 0x07, 0x08])
        );
    }

    #[test]
    fn technique_packets_preserve_the_separate_core_and_fragment_views() {
        let catalog = test_catalog();
        let mut player = player();
        player.intrinsic.technique.core = TechniqueCore::Truth;
        player.intrinsic.technique.fragments[0].affixes[0] = FragmentAffix {
            stat: FragmentStat::AttackPercent,
            value: 13,
            quality: FragmentQuality::Orange,
            locked: true,
        };

        let info = encode_technique_info(&catalog, &player).unwrap();
        assert_eq!(info.command, 112);
        let mut reader = info.reader();
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_i16().unwrap(), 569);
        let summary = reader.read_utf().unwrap();
        assert!(summary.contains("Lõi Nguyên Thần"));
        assert!(summary.contains("4 lõi chỉ số: 1/12 dòng đã tẩy"));
        assert!(summary.contains("Tổng chỉ số 4 mảnh:\n+1.3% Sức đánh"));
        assert_eq!(reader.remaining(), 0);

        let list = encode_technique_list(&catalog, &player).unwrap();
        let mut reader = list.reader();
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_i8().unwrap(), 5);
        assert_eq!(reader.read_utf().unwrap(), "Lõi Chiêu Thức");
        assert_eq!(reader.read_u8().unwrap(), 8);
        for index in 0..8 {
            let _icon = reader.read_i16().unwrap();
            let description = reader.read_utf().unwrap();
            if index == 2 {
                assert!(description.contains("Lõi Nguyên Thần [Đang dùng]"));
            }
        }
        for (slot_index, expected_name) in [
            "Mảnh Thần Khí",
            "Mảnh Vô Cực",
            "Mảnh Hủy Diệt",
            "Mảnh Sáng Tạo",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(reader.read_utf().unwrap(), expected_name);
            assert_eq!(reader.read_u8().unwrap(), 3);
            for affix_index in 0..3 {
                let _icon = reader.read_i16().unwrap();
                let description = reader.read_utf().unwrap();
                if slot_index == 0 && affix_index == 0 {
                    assert_eq!(description, "[Cam] +1.3% Sức đánh [Đã khóa]");
                }
            }
        }
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn skill_shortcut_packets_match_java_subcommand_61_shapes() {
        let mut player = player();
        player.skill_shortcuts = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        let messages = encode_skill_shortcuts(&player).unwrap();
        assert_eq!(messages.len(), 2);
        for (message, name) in messages.iter().zip(["KSkill", "OSkill"]) {
            assert_eq!(message.command, -30);
            let mut reader = message.reader();
            assert_eq!(reader.read_u8().unwrap(), 61);
            assert_eq!(reader.read_utf().unwrap(), name);
            assert_eq!(reader.read_i32().unwrap(), 10);
            for expected in 0..10 {
                assert_eq!(reader.read_i8().unwrap(), expected);
            }
            assert_eq!(reader.remaining(), 0);
        }
    }

    fn test_catalog() -> GameCatalog {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        GameCatalog::from_nosql_dir(&dump).unwrap()
    }

    #[test]
    fn player_packet_uses_long_gold_for_v231_and_preserves_slot_count() {
        let message = encode_player_data(&GameCatalog::default(), &player(), 231).unwrap();
        assert_eq!(message.command, -30);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 29);
        assert_eq!(reader.read_utf().unwrap(), "broly");
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i64().unwrap(), 1_000);
        assert_eq!(reader.read_i16().unwrap(), 0);
        assert_eq!(reader.read_i16().unwrap(), 0);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i64().unwrap(), 100);
        assert_eq!(reader.read_i32().unwrap(), 3);
        assert_eq!(reader.read_i32().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_u8().unwrap(), 0);

        let currency = encode_currency(&player(), 231);
        assert_eq!(currency.command, 6);
        let mut currency_reader = currency.reader();
        assert_eq!(currency_reader.read_i64().unwrap(), 100);
        assert_eq!(currency_reader.read_i32().unwrap(), 2);
        assert_eq!(currency_reader.read_i32().unwrap(), 3);
    }

    #[test]
    fn player_packet_serializes_task_and_sorted_head_avatar_mappings() {
        let mut catalog = GameCatalog::default();
        catalog.head_avatars.insert(9, 90);
        catalog.head_avatars.insert(2, 20);
        let mut player = player();
        player.main_task.id = 17;

        let message = encode_player_data(&catalog, &player, 231).unwrap();
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_u8().unwrap(), 17);
        reader.read_i8().unwrap();
        reader.read_i16().unwrap();
        reader.read_utf().unwrap();
        reader.read_u8().unwrap();
        reader.read_u8().unwrap();
        reader.read_i64().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_i8().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 0);
        reader.read_i64().unwrap();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u16().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 20);
        assert_eq!(reader.read_i16().unwrap(), 9);
        assert_eq!(reader.read_i16().unwrap(), 90);
    }

    #[test]
    fn fusion_outfit_is_serialized_across_player_packets() {
        let catalog = GameCatalog::default();
        for (fusion_type, gender, expected_parts) in FUSION_APPEARANCE_CASES {
            let mut player = player();
            player.gender = gender;
            player.main_task.id = 21;
            let mut pet = packet_pet();
            pet.fusion_type = fusion_type;
            pet.fusion_remaining_ms = if fusion_type == 4 { 600_000 } else { 0 };
            pet.status = 4;
            player.pet = Some(pet);

            let data = encode_player_data(&catalog, &player, 231).unwrap();
            let mut reader = data.reader();
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert_eq!(reader.read_i32().unwrap(), 45);
            assert_eq!(reader.read_u8().unwrap(), 21);
            reader.read_i8().unwrap();
            assert_eq!(reader.read_i16().unwrap(), expected_parts.0);
            reader.read_utf().unwrap();
            reader.read_u8().unwrap();
            reader.read_u8().unwrap();
            reader.read_i64().unwrap();
            reader.read_i16().unwrap();
            reader.read_i16().unwrap();
            reader.read_i8().unwrap();
            assert_eq!(reader.read_u8().unwrap(), 0);
            reader.read_i64().unwrap();
            reader.read_i32().unwrap();
            reader.read_i32().unwrap();
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert_eq!(reader.read_u8().unwrap(), 2);
            assert_eq!(reader.read_i16().unwrap(), -1);
            assert_eq!(reader.read_i16().unwrap(), -1);
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert_eq!(reader.read_u16().unwrap(), 0);
            for _ in 0..3 {
                reader.read_i16().unwrap();
            }
            assert_eq!(reader.read_u8().unwrap(), 1);

            let presence = encode_player_presence(&catalog, &player, 231).unwrap();
            let mut reader = presence.reader();
            reader.read_i32().unwrap();
            reader.read_i32().unwrap();
            reader.read_u8().unwrap();
            reader.read_bool().unwrap();
            reader.read_u8().unwrap();
            reader.read_i8().unwrap();
            reader.read_i8().unwrap();
            assert_eq!(reader.read_i16().unwrap(), expected_parts.0);
            reader.read_utf().unwrap();
            reader.read_i32().unwrap();
            reader.read_i32().unwrap();
            assert_eq!(reader.read_i16().unwrap(), expected_parts.1);
            assert_eq!(reader.read_i16().unwrap(), expected_parts.2);

            let body = encode_item_body_update(&catalog, &player).unwrap();
            let mut reader = body.reader();
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert_eq!(reader.read_i16().unwrap(), expected_parts.0);

            let appearance = encode_player_appearance(&catalog, &player);
            let mut reader = appearance.reader();
            assert_eq!(reader.read_u8().unwrap(), 1);
            assert_eq!(reader.read_i32().unwrap(), 45);
            assert_eq!(reader.read_i16().unwrap(), expected_parts.0);
            assert_eq!(reader.read_i16().unwrap(), expected_parts.1);
            assert_eq!(reader.read_i16().unwrap(), expected_parts.2);
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert_eq!(reader.remaining(), 0);
        }
    }

    #[test]
    fn current_event_costume_overrides_java_player_parts_and_aura() {
        let catalog = test_catalog();
        let mut player = player();
        player.equipment_capacity = 13;
        player.equipment_slot_created_at_ms = vec![0; 13];
        player.equipment.push(ItemStack {
            slot: 5,
            template_id: ItemTemplateId(1371),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 1,
        });

        assert_eq!(
            player_appearance_parts(&catalog, &player),
            (1317, 1318, 1319)
        );
        assert_eq!(equipped_player_parts(&catalog, &player), (1318, 1319));
        assert_eq!(player_aura(&catalog, &player), 3);
        assert_eq!(player_front_effect(&player), -1);

        let player_data = encode_player_data(&catalog, &player, 231).unwrap();
        assert!(
            player_data
                .payload
                .ends_with(&[0_u8, 3, u8::MAX, u8::MAX, u8::MAX])
        );
        let presence = encode_player_presence(&catalog, &player, 231).unwrap();
        assert!(
            presence
                .payload
                .ends_with(&[0_u8, 3, u8::MAX, u8::MAX, u8::MAX])
        );
    }

    #[test]
    fn java_aura_power_and_front_equipment_effect_are_serialized() {
        let catalog = GameCatalog::default();
        let mut player = player();
        player.power = 120_000_000_000;
        assert_eq!(player_aura(&catalog, &player), 83);

        player.equipment_capacity = 13;
        player.equipment_slot_created_at_ms = vec![0; 13];
        for slot in 0..5_u16 {
            player.equipment.push(ItemStack {
                slot,
                template_id: ItemTemplateId(i16::try_from(slot).unwrap()),
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 72,
                    param: 7,
                }],
                created_at_ms: 1,
            });
        }
        assert_eq!(player_front_effect(&player), 7);
        player.equipment[2].options[0].param = 3;
        assert_eq!(player_front_effect(&player), -1);
    }

    #[test]
    fn point_packet_uses_java_int_compatibility_mode() {
        let message = encode_player_stats(&player());
        assert_eq!(message.command, -42);
        assert_eq!(message.payload.len(), 56);
        let mut reader = message.reader();
        assert_eq!(reader.read_i32().unwrap(), 1_500);
        assert_eq!(reader.read_i32().unwrap(), 200);
        assert_eq!(reader.read_i32().unwrap(), 203);
    }

    #[test]
    fn bean_vital_packets_match_java_subcommands() {
        let player = player();
        let hp = encode_player_hp(&player);
        assert_eq!(hp.command, -30);
        let mut reader = hp.reader();
        assert_eq!(reader.read_u8().unwrap(), 5);
        assert_eq!(reader.read_i32().unwrap(), 1_400);
        assert_eq!(reader.remaining(), 0);

        let mp = encode_player_mp(&player);
        let mut reader = mp.reader();
        assert_eq!(reader.read_u8().unwrap(), 6);
        assert_eq!(reader.read_i32().unwrap(), 190);
        assert_eq!(reader.remaining(), 0);

        let effect = encode_player_ate_bean(&player);
        let mut reader = effect.reader();
        assert_eq!(reader.read_u8().unwrap(), 14);
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_i32().unwrap(), 1_400);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 1_500);
        assert_eq!(reader.remaining(), 0);

        let pet = PetSnapshot {
            point_state: nro_domain::PointCalculationState::default(),
            type_pet: 0,
            gender: 0,
            name: "disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 0,
            limit_power: 0,
            power: 1_000,
            potential: 0,
            stamina: 100,
            max_stamina: 1_000,
            base_hp: 100,
            base_mp: 100,
            base_damage: 10,
            base_defense: 0,
            base_critical: 0,
            hp: 75,
            mp: 80,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: Vec::new(),
        };
        let pet_effect = encode_pet_ate_bean(player.id, &pet);
        let mut pet_reader = pet_effect.reader();
        assert_eq!(pet_reader.read_u8().unwrap(), 14);
        assert_eq!(pet_reader.read_i32().unwrap(), -45);
        assert_eq!(pet_reader.read_i32().unwrap(), 75);
        assert_eq!(pet_reader.read_u8().unwrap(), 1);
        assert_eq!(pet_reader.read_i32().unwrap(), 100);
        assert_eq!(pet_reader.remaining(), 0);

        let stamina = encode_player_stamina(700);
        assert_eq!(stamina.command, -68);
        let mut stamina_reader = stamina.reader();
        assert_eq!(stamina_reader.read_i16().unwrap(), 700);
        assert_eq!(stamina_reader.remaining(), 0);
    }

    #[test]
    fn have_pet_packet_matches_java_presence_flag() {
        let mut player = player();
        assert_eq!(encode_have_pet(&player), Message::new(-107, vec![0]));

        player.pet = Some(nro_domain::PetSnapshot {
            point_state: nro_domain::PointCalculationState::default(),
            type_pet: 0,
            gender: 0,
            name: "disciple".to_owned(),
            fusion_type: 0,
            fusion_remaining_ms: 0,
            status: 1,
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
            hp: 100,
            mp: 100,
            equipment: Vec::new(),
            equipment_capacity: 0,
            equipment_slot_created_at_ms: Vec::new(),
            skills: Vec::new(),
        });
        assert_eq!(encode_have_pet(&player), Message::new(-107, vec![1]));
    }

    #[test]
    fn pet_information_matches_java_v231_order_and_widths() {
        let catalog = test_catalog();
        let mut player = player();
        player.pet = Some(packet_pet());
        let responses = encode_pet_information(&catalog, &player, 231).unwrap();
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[0].command, -109);
        assert_eq!(responses[1].command, -107);

        let mut base = responses[0].reader();
        assert_eq!(base.read_i32().unwrap(), 100);
        assert_eq!(base.read_i32().unwrap(), 120);
        assert_eq!(base.read_i32().unwrap(), 20);
        assert_eq!(base.read_i32().unwrap(), 3);
        assert_eq!(base.read_i32().unwrap(), 4);
        assert_eq!(base.remaining(), 0);

        let mut detail = responses[1].reader();
        assert_eq!(detail.read_u8().unwrap(), 2);
        assert_eq!(detail.read_i16().unwrap(), 297);
        assert_eq!(detail.read_u8().unwrap(), 2);
        assert_eq!(detail.read_i16().unwrap(), 9);
        assert_eq!(detail.read_i32().unwrap(), 1);
        assert_eq!(
            detail.read_utf().unwrap(),
            "HP+30KI+5Chí mạng+3%Giáp+2Sức đánh+10%"
        );
        assert_eq!(detail.read_utf().unwrap(), "Yêu cầu sức mạnh 22000 trở lên");
        assert_eq!(detail.read_u8().unwrap(), 5);
        for expected in [(6, 30), (7, 5), (14, 3), (47, 2), (50, 10)] {
            assert_eq!(detail.read_u8().unwrap(), expected.0);
            assert_eq!(detail.read_i16().unwrap(), expected.1);
        }
        assert_eq!(detail.read_i16().unwrap(), -1);
        assert_eq!(detail.read_i32().unwrap(), 90);
        assert_eq!(detail.read_i32().unwrap(), 130);
        assert_eq!(detail.read_i32().unwrap(), 100);
        assert_eq!(detail.read_i32().unwrap(), 125);
        assert_eq!(detail.read_i32().unwrap(), 22);
        assert_eq!(detail.read_utf().unwrap(), "Đệ tử");
        assert_eq!(detail.read_utf().unwrap(), "Vệ binh hoàng gia");
        assert_eq!(detail.read_i64().unwrap(), 1_500_000);
        assert_eq!(detail.read_i64().unwrap(), 2_000);
        assert_eq!(detail.read_i8().unwrap(), 1);
        assert_eq!(detail.read_i16().unwrap(), 900);
        assert_eq!(detail.read_i16().unwrap(), 1_000);
        assert_eq!(detail.read_i8().unwrap(), 7);
        assert_eq!(detail.read_i16().unwrap(), 14);
        assert_eq!(detail.read_u8().unwrap(), 4);
        assert_eq!(detail.read_i16().unwrap(), 28);
        assert_eq!(detail.read_i16().unwrap(), -1);
        assert_eq!(detail.read_utf().unwrap(), "Cần đạt sức mạnh 150tr để mở");
        assert_eq!(detail.read_i16().unwrap(), -1);
        assert_eq!(detail.read_utf().unwrap(), "Cần đạt sức mạnh 1tỷ5 để mở");
        assert_eq!(detail.read_i16().unwrap(), -1);
        assert_eq!(detail.read_utf().unwrap(), "Cần đạt sức mạnh 20tỷ để mở");
        assert_eq!(detail.remaining(), 0);
    }

    #[test]
    fn pet_information_v239_repeats_base_stats_before_derived_vitals() {
        let catalog = test_catalog();
        let mut player = player();
        player.pet = Some(packet_pet());
        let responses = encode_pet_information(&catalog, &player, 239).unwrap();
        let mut reader = responses[1].reader();
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 297);
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 9);
        assert_eq!(reader.read_i32().unwrap(), 1);
        assert_eq!(
            reader.read_utf().unwrap(),
            "HP+30KI+5Chí mạng+3%Giáp+2Sức đánh+10%"
        );
        assert_eq!(reader.read_utf().unwrap(), "Yêu cầu sức mạnh 22000 trở lên");
        assert_eq!(reader.read_u8().unwrap(), 5);
        for _ in 0..5 {
            reader.read_u8().unwrap();
            reader.read_i16().unwrap();
        }
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.read_i32().unwrap(), 100);
        assert_eq!(reader.read_i32().unwrap(), 120);
        assert_eq!(reader.read_i32().unwrap(), 20);
        assert_eq!(reader.read_i32().unwrap(), 3);
        assert_eq!(reader.read_i32().unwrap(), 4);
        assert_eq!(reader.read_i32().unwrap(), 90);
        assert_eq!(reader.read_i32().unwrap(), 130);
    }

    #[test]
    fn discard_confirmation_matches_java_item_action_packet() {
        let message =
            encode_item_action_confirmation(1, 1, 7, "Bạn chắc chắn muốn vứt Đậu?").unwrap();
        assert_eq!(message.command, -43);
        let mut reader = message.reader();
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_i8().unwrap(), 7);
        assert_eq!(reader.read_utf().unwrap(), "Bạn chắc chắn muốn vứt Đậu?");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn flag_bag_packet_uses_body_slot_eight_and_v228_part_remap() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.equipment_capacity = 10;
        player.equipment_slot_created_at_ms = vec![0; 10];
        player.equipment.extend([
            ItemStack {
                slot: 8,
                template_id: ItemTemplateId(1109),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            },
            ItemStack {
                slot: 9,
                template_id: ItemTemplateId(733),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            },
        ]);

        let legacy = encode_flag_bag(&catalog, &player, 227);
        assert_eq!(legacy.command, -64);
        let mut reader = legacy.reader();
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_u8().unwrap(), 83);
        assert_eq!(reader.remaining(), 0);

        let modern = encode_flag_bag(&catalog, &player, 228);
        let mut reader = modern.reader();
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_u8().unwrap(), 205);
        assert_eq!(reader.remaining(), 0);

        let presence = encode_player_presence(&catalog, &player, 228).unwrap();
        let mut reader = presence.reader();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        reader.read_u8().unwrap();
        reader.read_bool().unwrap();
        reader.read_u8().unwrap();
        reader.read_i8().unwrap();
        reader.read_i8().unwrap();
        reader.read_i16().unwrap();
        reader.read_utf().unwrap();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 205);
        assert_eq!(reader.read_i8().unwrap(), -1);
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i16().unwrap(), 30_001);
    }

    #[test]
    fn pet_follow_packet_uses_java_body_slot_ten_and_command_31() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.equipment_capacity = 13;
        player.equipment_slot_created_at_ms = vec![0; 13];
        player.equipment.push(ItemStack {
            slot: 10,
            template_id: ItemTemplateId(1044),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });

        let small_id = equipped_pet_follow(&catalog, &player);
        assert_eq!(small_id, Some(11_562));
        let message = encode_pet_follow(player.id, small_id);
        assert_eq!(message.command, 31);
        let mut reader = message.reader();
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 11_562);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 8);
        for frame in 0..8 {
            assert_eq!(reader.read_u8().unwrap(), frame);
        }
        assert_eq!(reader.read_i16().unwrap(), 75);
        assert_eq!(reader.read_i16().unwrap(), 75);
        assert_eq!(reader.remaining(), 0);

        let removed = encode_pet_follow(player.id, None);
        assert_eq!(removed.payload, vec![0, 0, 0, 45, 0]);
    }

    #[test]
    fn player_presence_move_and_exit_match_java_envelopes() {
        let player = player();
        let presence = encode_player_presence(&GameCatalog::default(), &player, 231).unwrap();
        assert_eq!(presence.command, -5);
        let mut reader = presence.reader();
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_i32().unwrap(), -1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert!(!reader.read_bool().unwrap());
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 29);
        assert_eq!(reader.read_utf().unwrap(), "broly");
        assert_eq!(reader.read_i32().unwrap(), 1_400);
        assert_eq!(reader.read_i32().unwrap(), 1_500);
        assert_eq!(reader.read_i16().unwrap(), 57);
        assert_eq!(reader.read_i16().unwrap(), 58);
        assert_eq!(reader.read_u8().unwrap(), u8::MAX);

        assert_eq!(
            encode_player_move(player.id, player.position),
            Message::new(-7, vec![0, 0, 0, 45, 1, 209, 1, 80])
        );
        assert_eq!(
            encode_player_exit(player.id),
            Message::new(-6, vec![0, 0, 0, 45])
        );
    }

    #[test]
    fn combat_flag_menu_and_change_packets_match_java() {
        let menu = encode_combat_flag_menu();
        assert_eq!(menu.command, -103);
        let mut reader = menu.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 12);
        for (index, template_id) in COMBAT_FLAG_TEMPLATE_IDS.into_iter().enumerate() {
            assert_eq!(reader.read_i16().unwrap(), template_id);
            assert_eq!(reader.read_u8().unwrap(), 1);
            assert_eq!(reader.read_u8().unwrap(), if index == 0 { 73 } else { 88 });
            assert_eq!(
                reader.read_i16().unwrap(),
                if index == 0 {
                    0
                } else if index == 8 {
                    10
                } else {
                    5
                }
            );
        }
        assert_eq!(reader.remaining(), 0);

        assert_eq!(
            encode_combat_flag_entity(PlayerId(45), 8),
            Message::new(-103, vec![1, 0, 0, 0, 45, 8])
        );
        assert_eq!(
            encode_combat_flag_icon(8).unwrap(),
            Message::new(-103, vec![2, 8, 9, 27])
        );
        assert!(encode_combat_flag_icon(COMBAT_FLAG_COUNT).is_err());
    }

    #[test]
    fn spaceship_packet_uses_java_default_and_tennis_models() {
        for (has_tennis_spaceship, expected_model) in [(false, 1), (true, 3)] {
            let message = encode_spaceship_arrival(PlayerId(45), has_tennis_spaceship);
            assert_eq!(message.command, -65);
            let mut reader = message.reader();
            assert_eq!(reader.read_i32().unwrap(), 45);
            assert_eq!(reader.read_u8().unwrap(), expected_model);
            assert_eq!(reader.remaining(), 0);
        }

        let transport = encode_time_transport(5, 2);
        assert_eq!(transport.command, -105);
        let mut reader = transport.reader();
        assert_eq!(reader.read_i16().unwrap(), 5);
        assert_eq!(reader.read_i8().unwrap(), 2);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn spaceship_model_is_embedded_in_presence_and_map_info() {
        let catalog = test_catalog();
        let player = player();
        let presence =
            encode_player_presence_with_targeting_and_transport(&catalog, &player, 231, 0, 0, 3)
                .unwrap();
        let mut reader = presence.reader();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        reader.read_u8().unwrap();
        reader.read_bool().unwrap();
        reader.read_i8().unwrap();
        reader.read_i8().unwrap();
        reader.read_i8().unwrap();
        reader.read_i16().unwrap();
        reader.read_utf().unwrap();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_u8().unwrap();
        assert_eq!(reader.read_i8().unwrap(), -1);
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i8().unwrap(), 3);

        let map = encode_map_info_with_items_and_transport(
            &catalog,
            Path::new("__missing_spaceship_map_data__"),
            &player,
            &[],
            3,
        )
        .unwrap();
        assert_eq!(map.payload[map.payload.len() - 2], 3);
    }

    #[test]
    fn clan_player_menu_and_death_packets_match_java_shapes() {
        assert_eq!(
            encode_no_clan(),
            Message::new(-53, vec![255, 255, 255, 255])
        );
        assert_eq!(encode_empty_clan_list(), Message::new(-47, vec![0]));

        let mut catalog = GameCatalog::default();
        catalog.caption_powers.push(0);
        catalog.captions.push(nro_data::CaptionTemplate {
            id: 0,
            earth: "Earth".to_owned(),
            saiyan: "Saiyan".to_owned(),
            namek: "Namek".to_owned(),
            power: 0,
        });
        let player = player();
        let menu = encode_player_menu(&catalog, &player).unwrap();
        assert_eq!(menu.command, -79);
        let mut reader = menu.reader();
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_i64().unwrap(), 1_000);
        assert_eq!(reader.read_utf().unwrap(), "Saiyan");
        assert_eq!(reader.remaining(), 0);

        let submenu = encode_player_submenu().unwrap();
        let mut reader = submenu.reader();
        assert_eq!(reader.read_u8().unwrap(), 63);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert!(!reader.read_utf().unwrap().is_empty());
        assert!(!reader.read_utf().unwrap().is_empty());
        assert_eq!(reader.read_i16().unwrap(), 504);
        assert_eq!(reader.remaining(), 0);

        let position = Position { x: 300, y: 336 };
        assert_eq!(
            encode_player_death(PlayerId(45), position),
            Message::new(-17, vec![45, 1, 44, 1, 80])
        );
        assert_eq!(
            encode_player_death_observer(PlayerId(45), position),
            Message::new(-8, vec![0, 45, 0, 1, 44, 1, 80])
        );
    }

    #[test]
    fn my_clan_packet_contains_current_progress_and_preserves_the_legacy_layout() {
        let member = nro_persistence::ClanMemberRecord {
            id: PlayerId(45),
            name: "Leader".to_owned(),
            head: 1,
            body: 2,
            leg: 3,
            role: 0,
            power: 1_000,
            donate: 4,
            receive_donate: 5,
            clan_point: 6,
            member_point: 7,
            join_time: 123,
            ask_pea_time: 0,
        };
        let mut clan = nro_persistence::ClanRecord {
            id: nro_domain::ClanId(8),
            name: "Test clan".to_owned(),
            name2: String::new(),
            slogan: "Original slogan".to_owned(),
            img_id: 9,
            power_point: 1_000,
            max_member: 10,
            clan_point: 0,
            level: 0,
            members: vec![member.clone()],
            create_time: 123,
        };
        let pea = ClanMessagePacket {
            id: 11,
            message_type: 1,
            player_id: member.id,
            player_name: member.name.clone(),
            role: member.role,
            time: 456,
            receive_donate: 2,
            max_donate: 5,
            is_new: 1,
            ..Default::default()
        };
        for (experience, level) in [
            (0, 0),
            (5, 0),
            (9, 0),
            (10, 1),
            (1_280, 8),
            (2_560, 9),
            (3_000, 9),
            (i32::MAX, 9),
        ] {
            clan.clan_point = experience;
            clan.level = level;
            for messages in [Vec::new(), vec![pea.clone()]] {
                let packet = encode_my_clan_with_messages(Some(&clan), member.id, &messages);
                assert_eq!(packet.command, -53);
                let mut reader = packet.reader();
                assert_eq!(reader.read_i32().unwrap(), 8);
                assert_eq!(reader.read_utf().unwrap(), clan.name);
                assert_eq!(reader.read_utf().unwrap(), clan.slogan);
                assert_eq!(reader.read_u8().unwrap(), clan.img_id);
                assert_eq!(reader.read_utf().unwrap(), "1000");
                assert_eq!(reader.read_utf().unwrap(), member.name);
                assert_eq!(reader.read_u8().unwrap(), 1);
                assert_eq!(reader.read_u8().unwrap(), clan.max_member);
                assert_eq!(reader.read_u8().unwrap(), member.role);
                assert_eq!(reader.read_i32().unwrap(), experience);
                assert_eq!(reader.read_u8().unwrap(), level);
                assert_eq!(reader.read_i32().unwrap(), 45);
                assert_eq!(reader.read_i16().unwrap(), member.head);
                assert_eq!(reader.read_i16().unwrap(), -1);
                assert_eq!(reader.read_i16().unwrap(), member.leg);
                assert_eq!(reader.read_i16().unwrap(), member.body);
                assert_eq!(reader.read_utf().unwrap(), member.name);
                assert_eq!(reader.read_u8().unwrap(), member.role);
                assert_eq!(reader.read_utf().unwrap(), "1.00K");
                assert_eq!(reader.read_i32().unwrap(), member.donate);
                assert_eq!(reader.read_i32().unwrap(), member.receive_donate);
                assert_eq!(reader.read_i32().unwrap(), member.clan_point);
                assert_eq!(reader.read_i32().unwrap(), member.member_point);
                assert_eq!(reader.read_i32().unwrap(), member.join_time);
                assert_eq!(reader.read_u8().unwrap(), messages.len() as u8);
                if !messages.is_empty() {
                    assert_eq!(reader.read_u8().unwrap(), pea.message_type);
                    assert_eq!(reader.read_i32().unwrap(), pea.id);
                    assert_eq!(reader.read_i32().unwrap(), 45);
                    assert_eq!(reader.read_utf().unwrap(), pea.player_name);
                    assert_eq!(reader.read_u8().unwrap(), pea.role);
                    assert_eq!(reader.read_i32().unwrap(), pea.time);
                    assert_eq!(reader.read_u8().unwrap(), pea.receive_donate);
                    assert_eq!(reader.read_u8().unwrap(), pea.max_donate);
                    assert_eq!(reader.read_u8().unwrap(), pea.is_new);
                }
                assert_eq!(reader.remaining(), 0);
                let next_level_experience = [10, 20, 40, 80, 160, 320, 640, 1_280, 2_560]
                    .get(usize::from(level))
                    .copied();
                let extended = encode_my_clan_with_progress(
                    Some(&clan),
                    member.id,
                    &messages,
                    next_level_experience,
                );
                let mut expected = packet.payload.to_vec();
                expected.extend_from_slice(&next_level_experience.unwrap_or(0).to_be_bytes());
                assert_eq!(extended, Message::new(-53, expected));
            }
        }
    }

    #[test]
    fn my_clan_progress_packet_without_membership_keeps_the_legacy_sentinel() {
        for next_level_experience in [None, Some(10)] {
            assert_eq!(
                encode_my_clan_with_progress(None, PlayerId(45), &[], next_level_experience),
                encode_my_clan(None, PlayerId(45)),
            );
        }
    }

    #[test]
    fn clan_pea_message_matches_the_legacy_type_one_shape() {
        let message = encode_clan_message(&ClanMessagePacket {
            id: 7,
            message_type: 1,
            player_id: PlayerId(45),
            player_name: "Xin đậu".to_owned(),
            role: 1,
            time: 765_432_100,
            receive_donate: 2,
            max_donate: 5,
            is_new: 1,
            ..Default::default()
        })
        .unwrap();

        assert_eq!(message.command, -51);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 7);
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_utf().unwrap(), "Xin đậu");
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 765_432_100);
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 5);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn clan_join_request_and_chat_messages_match_exact_nro_wire_layout() {
        let join_req = encode_clan_message(&ClanMessagePacket {
            id: 9,
            message_type: 2,
            player_id: PlayerId(99),
            player_name: "Super Kame (10.00K)".to_owned(),
            role: 255,
            time: 123_456,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(join_req.command, -51);
        let mut r = join_req.reader();
        assert_eq!(r.read_u8().unwrap(), 2);
        assert_eq!(r.read_i32().unwrap(), 9);
        assert_eq!(r.read_i32().unwrap(), 99);
        assert_eq!(r.read_utf().unwrap(), "Super Kame (10.00K)");
        assert_eq!(r.read_u8().unwrap(), 255);
        assert_eq!(r.read_i32().unwrap(), 123_456);
        // Critical: type 2 join requests MUST NOT append extra receive/max/is_new bytes.
        assert_eq!(r.remaining(), 0);

        let chat = encode_clan_message(&ClanMessagePacket {
            id: 10,
            message_type: 0,
            player_id: PlayerId(45),
            player_name: "Leader".to_owned(),
            role: 0,
            time: 123_457,
            text: "Chào anh em!".to_owned(),
            color: 0,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(chat.command, -51);
        let mut cr = chat.reader();
        assert_eq!(cr.read_u8().unwrap(), 0);
        assert_eq!(cr.read_i32().unwrap(), 10);
        assert_eq!(cr.read_i32().unwrap(), 45);
        assert_eq!(cr.read_utf().unwrap(), "Leader");
        assert_eq!(cr.read_u8().unwrap(), 0);
        assert_eq!(cr.read_i32().unwrap(), 123_457);
        assert_eq!(cr.read_utf().unwrap(), "Chào anh em!");
        assert_eq!(cr.read_u8().unwrap(), 0);
        assert_eq!(cr.remaining(), 0);
    }

    #[test]
    fn van_hon_phien_emits_visible_progress_option_clamped_to_max_kills() {
        use nro_domain::van_hon_phien::{
            BANNER_TEMPLATE_ID, KILL_COUNT_OPTION_ID, MAX_KILLS, PROGRESS_OPTION_ID,
        };

        let catalog = GameCatalog::default();
        let mut banner = ItemStack {
            slot: 8,
            template_id: BANNER_TEMPLATE_ID,
            quantity: 1,
            options: vec![ItemOption {
                option_id: 50,
                param: 15,
            }],
            created_at_ms: 0,
        };
        let decode_options = |item: &ItemStack| -> Vec<(u16, i16)> {
            let mut writer = MessageWriter::new();
            write_item(&mut writer, &catalog, item, true).unwrap();
            let msg = writer.into_message(-37).with_extended_item_options(true);
            let mut reader = msg.reader();
            assert_eq!(reader.read_i16().unwrap(), BANNER_TEMPLATE_ID.0);
            let _ = reader.read_i32().unwrap();
            let _ = reader.read_utf().unwrap();
            let _ = reader.read_utf().unwrap();
            let count = usize::from(reader.read_u8().unwrap());
            let mut parsed = Vec::with_capacity(count);
            for _ in 0..count {
                let first = reader.read_u8().unwrap();
                let id = if first == u8::MAX {
                    u16::try_from(reader.read_i16().unwrap()).unwrap()
                } else {
                    u16::from(first)
                };
                let param = reader.read_i16().unwrap();
                parsed.push((id, param));
            }
            parsed
        };
        assert_eq!(
            decode_options(&banner),
            vec![(50, 15), (PROGRESS_OPTION_ID as u16, 0)]
        );
        banner.options.push(ItemOption {
            option_id: KILL_COUNT_OPTION_ID,
            param: 2_345,
        });
        assert_eq!(
            decode_options(&banner),
            vec![(50, 15), (PROGRESS_OPTION_ID as u16, 2_345)]
        );
        banner.options[1].param = 100_500;
        assert_eq!(
            decode_options(&banner),
            vec![(50, 15), (PROGRESS_OPTION_ID as u16, MAX_KILLS as i16)]
        );
    }

    #[test]
    fn equipped_items_are_serialized_and_drive_presence_parts() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.equipment_capacity = 2;
        player.equipment = vec![
            ItemStack {
                slot: 0,
                template_id: ItemTemplateId(2),
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 47,
                    param: 3,
                }],
                created_at_ms: 0,
            },
            ItemStack {
                slot: 1,
                template_id: ItemTemplateId(8),
                quantity: 1,
                options: vec![ItemOption {
                    option_id: 6,
                    param: 20,
                }],
                created_at_ms: 0,
            },
        ];

        let mut equipment = MessageWriter::new();
        write_item_slots(
            &mut equipment,
            &catalog,
            &player.equipment,
            player.equipment_capacity,
        )
        .unwrap();
        let equipment_message = equipment.into_message(0);
        let mut equipment_reader = equipment_message.reader();
        assert_eq!(equipment_reader.read_u8().unwrap(), 2);
        assert_eq!(equipment_reader.read_i16().unwrap(), 2);
        assert_eq!(equipment_reader.read_i32().unwrap(), 1);
        assert_eq!(equipment_reader.read_utf().unwrap(), "Giáp+3");
        assert_eq!(
            equipment_reader.read_utf().unwrap(),
            "Yêu cầu sức mạnh 1200 trở lên"
        );
        assert_eq!(equipment_reader.read_u8().unwrap(), 1);
        assert_eq!(equipment_reader.read_u8().unwrap(), 47);
        assert_eq!(equipment_reader.read_i16().unwrap(), 3);
        assert_eq!(equipment_reader.read_i16().unwrap(), 8);

        let presence = encode_player_presence(&catalog, &player, 231).unwrap();
        let mut reader = presence.reader();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        reader.read_u8().unwrap();
        reader.read_bool().unwrap();
        reader.read_u8().unwrap();
        reader.read_i8().unwrap();
        reader.read_i8().unwrap();
        reader.read_i16().unwrap();
        reader.read_utf().unwrap();
        reader.read_i32().unwrap();
        reader.read_i32().unwrap();
        assert_eq!(reader.read_i16().unwrap(), 16);
        assert_eq!(reader.read_i16().unwrap(), 17);

        let appearance = encode_player_appearance(&catalog, &player);
        assert_eq!(appearance.command, -90);
        let mut reader = appearance.reader();
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_i16().unwrap(), 29);
        assert_eq!(reader.read_i16().unwrap(), 16);
        assert_eq!(reader.read_i16().unwrap(), 17);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn equipped_title_effect_packets_match_java_command_minus_128() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.equipment_capacity = 13;
        player.equipment_slot_created_at_ms = vec![0; 13];
        player.equipment.extend([
            ItemStack {
                slot: 11,
                template_id: ItemTemplateId(1288),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            },
            ItemStack {
                slot: 12,
                template_id: ItemTemplateId(1733),
                quantity: 1,
                options: Vec::new(),
                created_at_ms: 0,
            },
        ]);

        assert_eq!(
            equipped_player_effects(&catalog, &player),
            [(89, 1), (1018, 0)]
        );
        let effect = encode_player_effect(player.id, 89, 1);
        assert_eq!(effect.command, -128);
        let mut reader = effect.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 45);
        assert_eq!(reader.read_i16().unwrap(), 89);
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_i8().unwrap(), -1);
        assert_eq!(reader.read_i16().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);

        let remove = encode_remove_player_effect(player.id, 89);
        assert_eq!(remove.command, -128);
        assert_eq!(remove.payload, vec![1, 0, 0, 0, 45, 0, 89]);
    }

    #[test]
    fn item_container_updates_match_java_envelopes() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let mut player = player();
        player.inventory = vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(194),
            quantity: 2,
            options: vec![ItemOption {
                option_id: 213,
                param: 2_000_000,
            }],
            created_at_ms: 0,
        }];
        player.equipment_capacity = 1;
        player.equipment_slot_created_at_ms = vec![0];
        player.equipment = vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(2),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        }];
        player.box_capacity = 1;
        player.box_slot_created_at_ms = vec![0];

        let bag = encode_item_bag_update(&catalog, &player).unwrap();
        assert_eq!(bag.command, -36);
        let mut bag_reader = bag.reader();
        assert_eq!(bag_reader.read_u8().unwrap(), 0);
        assert_eq!(bag_reader.read_u8().unwrap(), 2);
        assert_eq!(bag_reader.read_i16().unwrap(), 194);
        assert_eq!(bag_reader.read_i32().unwrap(), 2);
        assert!(!bag_reader.read_utf().unwrap().is_empty());
        assert_eq!(bag_reader.read_utf().unwrap(), "Yêu cầu sức mạnh 0 trở lên");
        assert_eq!(bag_reader.read_u8().unwrap(), 1);
        assert_eq!(bag_reader.read_u8().unwrap(), 223);
        assert_eq!(bag_reader.read_i16().unwrap(), 2);
        assert_eq!(bag_reader.read_i16().unwrap(), -1);

        let body = encode_item_body_update(&catalog, &player).unwrap();
        assert_eq!(body.command, -37);
        let mut body_reader = body.reader();
        assert_eq!(body_reader.read_u8().unwrap(), 0);
        assert_eq!(body_reader.read_i16().unwrap(), player.head);
        assert_eq!(body_reader.read_u8().unwrap(), 1);
        assert_eq!(body_reader.read_i16().unwrap(), 2);

        let box_update = encode_item_box_update(&catalog, &player).unwrap();
        assert_eq!(box_update.command, -35);
        assert_eq!(box_update.payload, vec![0, 1, 255, 255]);
        assert_eq!(encode_open_item_box(), Message::new(-35, vec![1]));
    }

    #[test]
    fn open_item_effect_packet_matches_java_subtype_and_icon_widths() {
        let message = encode_open_item_effect(12_345, 23_456);
        assert_eq!(message.command, -81);
        assert_eq!(message.payload, vec![6, 0x30, 0x39, 0x5B, 0xA0]);
    }

    #[test]
    fn special_capsule_map_list_matches_java_names_and_planets() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let message = encode_capsule_map_list(&[
            (&catalog.maps[&MapId(21)], false),
            (&catalog.maps[&MapId(47)], true),
        ])
        .unwrap();

        assert_eq!(message.command, -91);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_utf().unwrap(), "Về nhà");
        assert_eq!(reader.read_utf().unwrap(), "Trái Đất");
        assert_eq!(reader.read_utf().unwrap(), "Về chỗ cũ: Rừng Karin");
        assert_eq!(reader.read_utf().unwrap(), "Trái Đất");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn capsule_destinations_use_the_travel_planet_even_for_return_shortcuts() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dir).unwrap();
        for (id, planet) in [
            (0, "Trái Đất"),
            (7, "Namếc"),
            (14, "Xayda"),
            (21, "Trái Đất"),
            (22, "Namếc"),
            (23, "Xayda"),
            (24, "Trái Đất"),
            (25, "Namếc"),
            (26, "Xayda"),
            (47, "Trái Đất"),
            (105, "Hành tinh Cold"),
            (154, "Hành tinh Bill"),
            (45, "Trái Đất"),
            (5, "Trái Đất"),
            (20, "Xayda"),
            (13, "Namếc"),
            (27, "Trái Đất"),
            (19, "Xayda"),
            (79, "Xayda"),
            (84, "Siêu thị"),
            (132, "Hành tinh Yardart"),
            (140, "Hành tinh Potaufeu"),
            (167, "Hành tinh ngục tù"),
            (175, "Hành Tinh Vampa"),
        ] {
            for previous in [false, true] {
                let map = &catalog.maps[&MapId(id)];
                let message = encode_capsule_map_list(&[(map, previous)]).unwrap();
                let mut reader = message.reader();
                assert_eq!(reader.read_u8().unwrap(), 1);
                let label = reader.read_utf().unwrap();
                assert_eq!(label.starts_with("Về chỗ cũ:"), previous);
                assert_eq!(reader.read_utf().unwrap(), planet, "{id}");
                assert_eq!(reader.remaining(), 0);
            }
        }
    }

    #[test]
    fn zone_list_reports_population_and_capacity() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let map = &catalog.maps[&MapId(0)];
        let populations = HashMap::from([(ZoneId(0), 6), (ZoneId(1), 9)]);
        let message = encode_zone_list(map, &populations);
        assert_eq!(message.command, 29);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 30);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 6);
        assert_eq!(reader.read_u8().unwrap(), 12);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_u8().unwrap(), 9);
        assert_eq!(reader.read_u8().unwrap(), 12);
        assert_eq!(reader.read_u8().unwrap(), 0);
    }

    #[test]
    fn map_packet_uses_catalog_waypoints_npcs_and_effects() {
        let dump = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&dump).unwrap();
        let map = &catalog.maps[&MapId(0)];
        let message = encode_map_info(
            &catalog,
            Path::new("__missing_map_packet_data__"),
            &player(),
        )
        .unwrap();
        assert_eq!(message.command, -24);

        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i8().unwrap(), map.planet);
        assert_eq!(reader.read_i8().unwrap(), map.tile_id);
        assert_eq!(reader.read_i8().unwrap(), map.bg_id);
        assert_eq!(reader.read_i8().unwrap(), map.map_type);
        assert_eq!(reader.read_utf().unwrap(), map.name);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i16().unwrap(), 465);
        assert_eq!(reader.read_i16().unwrap(), 336);

        assert_eq!(usize::from(reader.read_u8().unwrap()), map.waypoints.len());
        for waypoint in &map.waypoints {
            assert_eq!(reader.read_i16().unwrap(), waypoint.min_x);
            assert_eq!(reader.read_i16().unwrap(), waypoint.min_y);
            assert_eq!(reader.read_i16().unwrap(), waypoint.max_x);
            assert_eq!(reader.read_i16().unwrap(), waypoint.max_y);
            assert_eq!(reader.read_bool().unwrap(), waypoint.is_enter);
            assert_eq!(reader.read_bool().unwrap(), waypoint.is_offline);
            assert_eq!(reader.read_utf().unwrap(), waypoint.name);
        }

        assert_eq!(usize::from(reader.read_u8().unwrap()), map.mob_spawns.len());
        for spawn in &map.mob_spawns {
            for _ in 0..5 {
                assert!(!reader.read_bool().unwrap());
            }
            assert_eq!(reader.read_u8().unwrap(), java_u8_i16(spawn.template_id.0));
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert_eq!(reader.read_i32().unwrap(), clamp_i32(spawn.max_hp));
            assert_eq!(reader.read_i8().unwrap(), spawn.level);
            assert_eq!(reader.read_i32().unwrap(), clamp_i32(spawn.max_hp));
            assert_eq!(reader.read_i16().unwrap(), spawn.position.x);
            assert_eq!(reader.read_i16().unwrap(), spawn.position.y);
            assert_eq!(reader.read_u8().unwrap(), 5);
            assert_eq!(reader.read_u8().unwrap(), 0);
            assert!(!reader.read_bool().unwrap());
        }

        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(usize::from(reader.read_u8().unwrap()), map.npc_spawns.len());
        for spawn in &map.npc_spawns {
            let template = &catalog.npcs[&spawn.template_id];
            assert_eq!(reader.read_u8().unwrap(), 1);
            assert_eq!(reader.read_i16().unwrap(), spawn.position.x);
            assert_eq!(reader.read_i16().unwrap(), spawn.position.y);
            assert_eq!(reader.read_u8().unwrap(), java_u8_i16(spawn.template_id.0));
            assert_eq!(reader.read_i16().unwrap(), template.avatar);
        }

        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u16().unwrap(), 0);
        assert_eq!(usize::from(reader.read_u16().unwrap()), map.effects.len());
        for effect in &map.effects {
            assert_eq!(reader.read_utf().unwrap(), effect.key);
            assert_eq!(reader.read_utf().unwrap(), effect.value);
        }
        assert_eq!(reader.read_i8().unwrap(), map.bg_type);
        assert_eq!(reader.read_i8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn map_packet_embeds_live_map_items_in_java_order() {
        let mut catalog = GameCatalog::default();
        catalog.maps.insert(
            MapId(0),
            MapTemplate {
                id: MapId(0),
                name: "map".to_owned(),
                planet: 0,
                zones: 1,
                max_players_per_zone: 10,
                map_type: 0,
                bg_type: 0,
                tile_id: 0,
                bg_id: 0,
                mob_spawns: Vec::new(),
                mob_ids: Vec::new(),
                waypoints: Vec::new(),
                npc_spawns: Vec::new(),
                npc_ids: Vec::new(),
                effects: Vec::new(),
            },
        );
        let item = MapItem {
            id: 7,
            template_id: ItemTemplateId(18),
            template_name: "item 18".to_owned(),
            item_type: 12,
            quantity: 1,
            position: Position { x: 100, y: 200 },
            owner: Some(PlayerId(45)),
            clan_id: None,
            options: Vec::new(),
            created_at_ms: 0,
        };
        let message = encode_map_info_with_items(
            &catalog,
            Path::new("__missing_map_packet_data__"),
            &player(),
            &[item],
        )
        .unwrap();
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        for _ in 0..4 {
            reader.read_i8().unwrap();
        }
        assert_eq!(reader.read_utf().unwrap(), "map");
        reader.read_u8().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 7);
        assert_eq!(reader.read_i16().unwrap(), 18);
        assert_eq!(reader.read_i16().unwrap(), 100);
        assert_eq!(reader.read_i16().unwrap(), 200);
        assert_eq!(reader.read_i32().unwrap(), 45);
    }

    #[test]
    fn home_map_hides_mabu_egg_npc_until_the_player_owns_an_egg() {
        let mut catalog = GameCatalog::default();
        catalog.npcs.insert(
            nro_domain::NpcTemplateId(3),
            nro_data::NpcTemplate {
                id: nro_domain::NpcTemplateId(3),
                name: "NPC".to_owned(),
                head: -1,
                body: -1,
                leg: -1,
                avatar: 10,
            },
        );
        catalog.npcs.insert(
            nro_domain::NpcTemplateId(50),
            nro_data::NpcTemplate {
                id: nro_domain::NpcTemplateId(50),
                name: "Quả trứng".to_owned(),
                head: -1,
                body: -1,
                leg: -1,
                avatar: -1,
            },
        );
        catalog.maps.insert(
            MapId(21),
            MapTemplate {
                id: MapId(21),
                name: "Nhà Gôhan".to_owned(),
                planet: 0,
                zones: 1,
                max_players_per_zone: 10,
                map_type: 1,
                bg_type: 0,
                tile_id: 0,
                bg_id: 0,
                mob_spawns: Vec::new(),
                mob_ids: Vec::new(),
                waypoints: Vec::new(),
                npc_spawns: vec![
                    nro_data::NpcSpawn {
                        template_id: nro_domain::NpcTemplateId(3),
                        position: Position { x: 84, y: 336 },
                    },
                    nro_data::NpcSpawn {
                        template_id: nro_domain::NpcTemplateId(50),
                        position: Position { x: 700, y: 336 },
                    },
                ],
                npc_ids: vec![nro_domain::NpcTemplateId(3), nro_domain::NpcTemplateId(50)],
                effects: Vec::new(),
            },
        );
        let mut earth = player();
        earth.gender = Gender::Earth;
        earth.map_id = MapId(21);

        let hidden =
            encode_map_info(&catalog, Path::new("__missing_mabu_egg_map_data__"), &earth).unwrap();
        assert_eq!(map_packet_npc_ids(&hidden), [3]);

        earth.mabu_egg = Some(nro_domain::MabuEggState {
            created_at_ms: 1,
            incubation_ms: 86_400_000,
        });
        let visible =
            encode_map_info(&catalog, Path::new("__missing_mabu_egg_map_data__"), &earth).unwrap();
        assert_eq!(map_packet_npc_ids(&visible), [3, 50]);
    }

    fn map_packet_npc_ids(message: &Message) -> Vec<i16> {
        let mut reader = message.reader();
        reader.read_u8().unwrap();
        for _ in 0..4 {
            reader.read_i8().unwrap();
        }
        reader.read_utf().unwrap();
        reader.read_u8().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        for _ in 0..reader.read_u8().unwrap() {
            for _ in 0..4 {
                reader.read_i16().unwrap();
            }
            reader.read_bool().unwrap();
            reader.read_bool().unwrap();
            reader.read_utf().unwrap();
        }
        for _ in 0..reader.read_u8().unwrap() {
            for _ in 0..5 {
                reader.read_bool().unwrap();
            }
            reader.read_u8().unwrap();
            reader.read_u8().unwrap();
            reader.read_i32().unwrap();
            reader.read_i8().unwrap();
            reader.read_i32().unwrap();
            reader.read_i16().unwrap();
            reader.read_i16().unwrap();
            reader.read_u8().unwrap();
            reader.read_u8().unwrap();
            reader.read_bool().unwrap();
        }
        reader.read_u8().unwrap();
        (0..reader.read_u8().unwrap())
            .map(|_| {
                reader.read_u8().unwrap();
                reader.read_i16().unwrap();
                reader.read_i16().unwrap();
                let id = i16::from(reader.read_u8().unwrap());
                reader.read_i16().unwrap();
                id
            })
            .collect()
    }

    #[test]
    fn goku_and_cadic_fusion_transforms_into_gogeta_with_aura_91() {
        let catalog = test_catalog();
        let mut player = player();
        let mut pet = packet_pet();

        // Player equips Goku SSJ Blue (1590) in slot 5
        player.equipment.push(ItemStack {
            slot: 5,
            template_id: ItemTemplateId(1590),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });

        // Pet equips Cadic SSJ4 (1693) in slot 5
        pet.equipment.push(ItemStack {
            slot: 5,
            template_id: ItemTemplateId(1693),
            quantity: 1,
            options: Vec::new(),
            created_at_ms: 0,
        });
        player.pet = Some(pet);

        // Before fusion: normal appearance and normal aura (60 for Goku Blue)
        let (head, body, leg) = player_appearance_parts(&catalog, &player);
        assert_eq!((head, body, leg), (1457, 1459, 1460));
        assert_eq!(player_aura(&catalog, &player), 60);

        // Porata fusion active (fusion_type = 6)
        player.pet.as_mut().unwrap().fusion_type = 6;
        let (head, body, leg) = player_appearance_parts(&catalog, &player);
        assert_eq!(
            (head, body, leg),
            (1578, 1581, 1582),
            "Must transform into Gogeta parts"
        );
        assert_eq!(
            player_aura(&catalog, &player),
            91,
            "Must have Gogeta aura 91"
        );

        // Luong Long Nhat The fusion active (fusion_type = 4)
        player.pet.as_mut().unwrap().fusion_type = 4;
        let (head, body, leg) = player_appearance_parts(&catalog, &player);
        assert_eq!(
            (head, body, leg),
            (1578, 1581, 1582),
            "Gogeta overrides default fusion parts"
        );
        assert_eq!(player_aura(&catalog, &player), 91);

        // Reverse: Player equips Cadic (1693) and Pet equips Goku (1590)
        player
            .equipment
            .iter_mut()
            .find(|it| it.slot == 5)
            .unwrap()
            .template_id = ItemTemplateId(1693);
        player
            .pet
            .as_mut()
            .unwrap()
            .equipment
            .iter_mut()
            .find(|it| it.slot == 5)
            .unwrap()
            .template_id = ItemTemplateId(1590);
        player.pet.as_mut().unwrap().fusion_type = 8; // Porata 2
        let (head, body, leg) = player_appearance_parts(&catalog, &player);
        assert_eq!((head, body, leg), (1578, 1581, 1582));
        assert_eq!(player_aura(&catalog, &player), 91);

        // Unfused (fusion_type = 0) reverts to master's costume (Cadic: 1575, 1576, 1577, aura 84)
        player.pet.as_mut().unwrap().fusion_type = 0;
        let (head, body, leg) = player_appearance_parts(&catalog, &player);
        assert_eq!((head, body, leg), (1575, 1576, 1577));
        assert_eq!(player_aura(&catalog, &player), 84);
    }
}
