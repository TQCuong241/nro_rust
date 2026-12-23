use nro_domain::{ItemStack, LearnedSkill, PetSnapshot, PlayerSnapshot, TECHNIQUE_STORAGE_VERSION};
use std::fmt::{Display, Write as _};

macro_rules! append {
    ($target:expr, $($argument:tt)*) => {
        write!($target, $($argument)*).expect("writing to String cannot fail")
    };
}

/// Encode the complete player snapshot so the `NoSQL` admin does not expose only
/// the small runtime projection used by the old dashboard.
#[must_use]
pub fn encode_player_document(player: &PlayerSnapshot) -> String {
    let mut json = String::with_capacity(4_096);
    let mut first = true;
    json.push('{');

    display_field(&mut json, &mut first, "_id", player.id.0);
    display_field(&mut json, &mut first, "account_id", player.account_id.0);
    string_field(&mut json, &mut first, "name", &player.name);
    display_field(&mut json, &mut first, "gender", gender_code(player));
    display_field(&mut json, &mut first, "head", player.head);
    field_prefix(&mut json, &mut first, "clan_id");
    if let Some(clan_id) = player.clan_id {
        append!(&mut json, "{}", clan_id.0);
    } else {
        json.push_str("null");
    }
    display_field(
        &mut json,
        &mut first,
        "has_tennis_spaceship",
        player.has_tennis_spaceship,
    );
    display_field(
        &mut json,
        &mut first,
        "account_protection_enabled",
        player.account_protection_enabled,
    );
    write_scalar_projection(&mut json, &mut first, player);
    write_structured_projection(&mut json, &mut first, player);

    json.push('}');
    json
}

/// Append repository-validated opaque top-level fields to the canonical player
/// document. The `NoSQL` repository uses this to round-trip Java fields that are
/// not represented by [`PlayerSnapshot`] yet.
pub(crate) fn encode_player_document_with_raw_fields<'a>(
    player: &PlayerSnapshot,
    fields: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> String {
    let mut json = encode_player_document(player);
    let closing_brace = json.pop();
    debug_assert_eq!(closing_brace, Some('}'));
    for (name, raw_value) in fields {
        json.push(',');
        write_json_string(&mut json, name);
        json.push(':');
        json.push_str(raw_value);
    }
    json.push('}');
    json
}

fn write_scalar_projection(json: &mut String, first: &mut bool, player: &PlayerSnapshot) {
    // Preserve the familiar scalar fields for existing admin scripts.
    display_field(json, first, "gold", player.gold);
    display_field(json, first, "gems", player.gems);
    display_field(json, first, "ruby", player.ruby);
    display_field(json, first, "coupon", player.coupon);
    display_field(json, first, "event_currency", player.event_currency);
    display_field(json, first, "power", player.power);
    display_field(json, first, "rebirth_count", player.rebirth_count);
    display_field(json, first, "potential", player.potential);
    display_field(json, first, "stamina", player.stamina);
    display_field(json, first, "max_stamina", player.max_stamina);
    display_field(json, first, "hp", player.hp);
    display_field(json, first, "max_hp", player.max_hp);
    display_field(json, first, "mp", player.mp);
    display_field(json, first, "max_mp", player.max_mp);
    display_field(json, first, "inventory_count", player.inventory.len());
    display_field(json, first, "equipment_count", player.equipment.len());
    display_field(json, first, "box_count", player.box_items.len());
}

fn write_structured_projection(json: &mut String, first: &mut bool, player: &PlayerSnapshot) {
    field_prefix(json, first, "location");
    write_location(json, player);
    field_prefix(json, first, "wallet");
    write_wallet(json, player);
    field_prefix(json, first, "stats");
    write_stats(json, player);
    field_prefix(json, first, "fusion_points");
    append!(
        json,
        r#"{{"hp":{},"mp":{},"damage":{}}}"#,
        player.fusion_points.hp,
        player.fusion_points.mp,
        player.fusion_points.damage
    );
    field_prefix(json, first, "friends");
    json.push_str(&crate::encode_social_contacts(&player.friends));
    field_prefix(json, first, "enemies");
    json.push_str(&crate::encode_social_contacts(&player.enemies));
    field_prefix(json, first, "equipment");
    write_item_collection(
        json,
        &player.equipment,
        player.equipment_capacity,
        &player.equipment_slot_created_at_ms,
    );
    field_prefix(json, first, "inventory");
    write_item_collection(
        json,
        &player.inventory,
        player.inventory_capacity,
        &player.inventory_slot_created_at_ms,
    );
    field_prefix(json, first, "box_items");
    write_item_collection(
        json,
        &player.box_items,
        player.box_capacity,
        &player.box_slot_created_at_ms,
    );
    field_prefix(json, first, "magic_tree");
    write_magic_tree(json, player);
    field_prefix(json, first, "charms");
    write_charms(json, player);
    field_prefix(json, first, "intrinsic");
    write_intrinsic(json, player);
    field_prefix(json, first, "item_time");
    write_item_time(json, player);
    field_prefix(json, first, "main_task");
    write_main_task(json, player);
    field_prefix(json, first, "mabu_egg");
    write_mabu_egg(json, player);
    field_prefix(json, first, "pet");
    write_pet(json, player.pet.as_ref());
    field_prefix(json, first, "skills");
    write_skills(json, &player.skills);
    field_prefix(json, first, "skill_shortcuts");
    write_display_array(json, player.skill_shortcuts);
    field_prefix(json, first, "selected_skill");
    if let Some(skill) = player.selected_skill {
        append!(json, "{}", skill.0);
    } else {
        json.push_str("null");
    }
    field_prefix(json, first, "event_points");
    append!(
        json,
        r#"{{"lucky_money":{},"fireworks":{},"boss_hunt":{}}}"#,
        player.event_points.lucky_money,
        player.event_points.fireworks,
        player.event_points.boss_hunt
    );
    field_prefix(json, first, "black_ball_rewards");
    write_black_ball_rewards(json, player);
    field_prefix(json, first, "used_gift_codes");
    write_string_array(json, &player.used_gift_codes);
    field_prefix(json, first, "radar_cards");
    json.push_str(&crate::encode_radar_cards(player));
    let practice = player.practice();
    if !practice.is_default() {
        field_prefix(json, first, "practice");
        append!(
            json,
            r#"{{"progress":{},"auto_train_registered":{},"auto_train_map_id":{},"last_logout_ms":{},"super_divine_water_claimed":{},"cdrd_status":{},"cdrd_day":{},"cdrd_entries_today":{},"lucky_spin_count":{}}}"#,
            practice.progress,
            practice.auto_train_registered,
            practice.auto_train_map_id,
            practice.last_logout_ms,
            practice.super_divine_water_claimed,
            practice.cdrd_status,
            practice.cdrd_day,
            practice.cdrd_entries_today,
            practice.lucky_spin_count
        );
    }
    let martial_arts = player.item_time.martial_arts;
    if martial_arts != nro_domain::MartialArtsProgress::default() {
        field_prefix(json, first, "martial_arts");
        append!(
            json,
            r#"{{"day":{},"round":{},"chest_claimed":{},"super_losses_today":{}}}"#,
            martial_arts.day, martial_arts.round, martial_arts.chest_claimed, martial_arts.super_losses_today
        );
    }
    let n = player.item_time.noel;
    if n!=nro_domain::NoelProgress::default(){
        field_prefix(json,first,"noel_2026");
        append!(json,r#"{{"day":{},"candy":{},"today":{},"total":{},"free":{},"radar":{},"npc":{},"boss":{},"stars":{}"#,n.day,n.candies,n.hard_today,n.hard_total,u8::from(n.free_wish),n.detector_until,n.npc_gifts,n.boss_points,n.stars);
        append!(json,r#","milestones":{},"claimed":{},"destruction":{},"blue_boxes":{}"#,n.milestones,n.claimed,n.destruction,n.blue_boxes);
        append!(json,r#","costume_mask":{},"chosen_costume":{},"legacy_ice_ring":{},"dup_points":{}"#, n.costume_mask, n.chosen_costume, u8::from(n.legacy_ice_ring), n.dup_points);
        for (i,x) in n.balls.iter().enumerate(){append!(json,r#","b{}":{}"#,i,x);}
        for (i,x) in n.scores.iter().enumerate(){append!(json,r#","s{}":{}"#,i,x);}
        for (i,x) in n.buffs.iter().enumerate(){append!(json,r#","f{}":{}"#,i,x);}
        json.push('}');
    }
    let daily = player.item_time.daily_task;
    if daily != nro_domain::DailyTaskProgress::default() {
        field_prefix(json, first, "daily_task");
        append!(json, r#"{{"day":{},"claimed":{}"#, daily.day, daily.claimed);
        if let Some(task) = daily.assignment {
            append!(
                json,
                r#","template_id":{},"difficulty":{},"mob_id":{},"count":{},"target":{}"#,
                task.template_id, task.difficulty, task.mob_id.map_or(-1, |id| id.0),
                task.count, task.target
            );
        }
        json.push('}');
    }
    display_field(json, first, "version", player.version);
}

fn write_string_array(json: &mut String, values: &[String]) {
    json.push('[');
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        write_json_string(json, value);
    }
    json.push(']');
}

fn field_prefix(json: &mut String, first: &mut bool, name: &str) {
    if !*first {
        json.push(',');
    }
    *first = false;
    append!(json, "\"{name}\":");
}

fn display_field<T: Display>(json: &mut String, first: &mut bool, name: &str, value: T) {
    field_prefix(json, first, name);
    append!(json, "{value}");
}

fn string_field(json: &mut String, first: &mut bool, name: &str, value: &str) {
    field_prefix(json, first, name);
    write_json_string(json, value);
}

fn gender_code(player: &PlayerSnapshot) -> i8 {
    match player.gender {
        nro_domain::Gender::Earth => 0,
        nro_domain::Gender::Namek => 1,
        nro_domain::Gender::Saiyan => 2,
    }
}

fn write_json_string(output: &mut String, value: &str) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character < '\u{0020}' => {
                append!(output, "\\u{:04x}", u32::from(character));
            }
            character => output.push(character),
        }
    }
    output.push('"');
}

fn write_display_array<T: Display>(json: &mut String, values: impl IntoIterator<Item = T>) {
    json.push('[');
    let mut first = true;
    for value in values {
        if !first {
            json.push(',');
        }
        first = false;
        append!(json, "{value}");
    }
    json.push(']');
}

fn write_location(json: &mut String, player: &PlayerSnapshot) {
    append!(
        json,
        r#"{{"map_id":{},"zone_id":{},"x":{},"y":{}}}"#,
        player.map_id.0,
        player.zone_id.0,
        player.position.x,
        player.position.y
    );
}

fn write_wallet(json: &mut String, player: &PlayerSnapshot) {
    append!(
        json,
        r#"{{"gold":{},"gems":{},"ruby":{},"coupon":{},"event_currency":{}}}"#,
        player.gold,
        player.gems,
        player.ruby,
        player.coupon,
        player.event_currency
    );
}

fn write_stats(json: &mut String, player: &PlayerSnapshot) {
    append!(
        json,
        r#"{{"limit_power":{},"power":{},"potential":{},"stamina":{},"max_stamina":{},"hp":{},"max_hp":{},"mp":{},"max_mp":{},"base_hp":{},"base_mp":{},"base_damage":{},"base_defense":{},"base_critical":{},"activity_points":{}}}"#,
        player.limit_power,
        player.power,
        player.potential,
        player.stamina,
        player.max_stamina,
        player.hp,
        player.max_hp,
        player.mp,
        player.max_mp,
        player.base_hp,
        player.base_mp,
        player.base_damage,
        player.base_defense,
        player.base_critical,
        player.activity_points
    );
}

fn write_item_collection(json: &mut String, items: &[ItemStack], capacity: usize, slots: &[u64]) {
    append!(
        json,
        r#"{{"capacity":{},"occupied":{},"items":"#,
        capacity,
        items.len()
    );
    write_items(json, items);
    json.push_str(",\"slot_created_at_ms\":");
    write_display_array(json, slots);
    json.push('}');
}

fn write_items(json: &mut String, items: &[ItemStack]) {
    json.push('[');
    for (index, item) in items.iter().enumerate() {
        if index != 0 {
            json.push(',');
        }
        write_item(json, item);
    }
    json.push(']');
}

fn write_item(json: &mut String, item: &ItemStack) {
    append!(
        json,
        r#"{{"slot":{},"template_id":{},"quantity":{},"options":"#,
        item.slot,
        item.template_id.0,
        item.quantity
    );
    json.push('[');
    for (index, option) in item.options.iter().enumerate() {
        if index != 0 {
            json.push(',');
        }
        append!(
            json,
            r#"{{"id":{},"param":{}}}"#,
            option.option_id,
            option.param
        );
    }
    json.push_str("],\"created_at_ms\":");
    append!(json, "{}", item.created_at_ms);
    json.push('}');
}

fn write_magic_tree(json: &mut String, player: &PlayerSnapshot) {
    let tree = player.magic_tree;
    append!(
        json,
        r#"{{"level":{},"current_peas":{},"is_upgrading":{},"last_harvest_at_ms":{},"last_upgrade_at_ms":{}}}"#,
        tree.level,
        tree.current_peas,
        tree.is_upgrading,
        tree.last_harvest_at_ms,
        tree.last_upgrade_at_ms
    );
}

fn write_charms(json: &mut String, player: &PlayerSnapshot) {
    let charms = player.charms;
    append!(
        json,
        r#"{{"wisdom_until_ms":{},"strength_until_ms":{},"armor_until_ms":{},"heroic_until_ms":{},"immortality_until_ms":{},"endurance_until_ms":{},"attraction_until_ms":{},"disciple_until_ms":{},"wisdom_x3_until_ms":{},"wisdom_x4_until_ms":{},"aura_until_ms":{}}}"#,
        charms.wisdom_until_ms,
        charms.strength_until_ms,
        charms.armor_until_ms,
        charms.heroic_until_ms,
        charms.immortality_until_ms,
        charms.endurance_until_ms,
        charms.attraction_until_ms,
        charms.disciple_until_ms,
        charms.wisdom_x3_until_ms,
        charms.wisdom_x4_until_ms,
        charms.aura_until_ms
    );
}

fn write_black_ball_rewards(json: &mut String, player: &PlayerSnapshot) {
    json.push_str("{\"expires_at_ms\":");
    write_display_array(json, player.black_ball_rewards.expires_at_ms);
    json.push_str(",\"last_claimed_at_ms\":");
    write_display_array(json, player.black_ball_rewards.last_claimed_at_ms);
    json.push_str(",\"quantities\":");
    write_display_array(json, player.black_ball_rewards.quantities);
    json.push('}');
}

fn write_intrinsic(json: &mut String, player: &PlayerSnapshot) {
    let intrinsic = player.intrinsic;
    append!(
        json,
        r#"{{"id":{},"param1":{},"param2":{},"count_open":{},"effect_active":{},"skill_id":{},"cooldown_ms":{},"last_used_at_ms":{},"technique":[{}"#,
        intrinsic.id,
        intrinsic.param1,
        intrinsic.param2,
        intrinsic.count_open,
        intrinsic.effect_active,
        intrinsic.skill_id,
        intrinsic.cooldown_ms,
        intrinsic.last_used_at_ms,
        intrinsic.technique.core as u8
    );
    for fragment in intrinsic.technique.fragments {
        append!(json, ",{}", fragment.reroll_count);
        for affix in fragment.affixes {
            append!(
                json,
                ",{},{},{},{}",
                affix.stat as u8,
                affix.value,
                affix.quality as u8,
                u8::from(affix.locked)
            );
        }
    }
    append!(json, ",{TECHNIQUE_STORAGE_VERSION}");
    json.push_str("]}");
}

fn write_item_time(json: &mut String, player: &PlayerSnapshot) {
    let rebased_at_ms = player.item_time.rebased_at_ms();
    let values = player.item_time.legacy_values_at(rebased_at_ms);
    // Keep the previous storage width when there is no equipment-drop ticket to save.
    let values = values.strip_suffix(&[0]).unwrap_or(&values);
    json.push_str("{\"legacy_values\":");
    write_display_array(json, values);
    append!(
        json,
        ",\"rebased_at_ms\":{},\"holy_water_multiplier\":{},\"holy_water_until_ms\":{}",
        rebased_at_ms,
        player.item_time.persisted_holy_water_multiplier(),
        player.item_time.holy_water_until_ms()
    );
    json.push('}');
}

fn write_main_task(json: &mut String, player: &PlayerSnapshot) {
    let task = player.main_task;
    append!(
        json,
        r#"{{"id":{},"index":{},"count":{},"last_updated_at_ms":{},"java_code":"#,
        task.id,
        task.index,
        task.count,
        task.last_updated_at_ms
    );
    if let Some(code) = task.java_code() {
        append!(json, "{code}");
    } else {
        json.push_str("null");
    }
    json.push('}');
}

fn write_mabu_egg(json: &mut String, player: &PlayerSnapshot) {
    if let Some(egg) = &player.mabu_egg {
        append!(
            json,
            r#"{{"created_at_ms":{},"incubation_ms":{}}}"#,
            egg.created_at_ms,
            egg.incubation_ms
        );
    } else {
        json.push_str("null");
    }
}

fn write_pet(json: &mut String, pet: Option<&PetSnapshot>) {
    let Some(pet) = pet else {
        json.push_str("null");
        return;
    };
    append!(
        json,
        r#"{{"type_pet":{},"gender":{},"name":"#,
        pet.type_pet,
        pet.gender
    );
    write_json_string(json, &pet.name);
    append!(
        json,
        r#", "fusion_type":{},"fusion_remaining_ms":{},"status":{},"limit_power":{},"power":{},"potential":{},"stamina":{},"max_stamina":{},"base_hp":{},"base_mp":{},"base_damage":{},"base_defense":{},"base_critical":{},"hp":{},"mp":{},"equipment":"#,
        pet.fusion_type,
        pet.fusion_remaining_ms,
        pet.status,
        pet.limit_power,
        pet.power,
        pet.potential,
        pet.stamina,
        pet.max_stamina,
        pet.base_hp,
        pet.base_mp,
        pet.base_damage,
        pet.base_defense,
        pet.base_critical,
        pet.hp,
        pet.mp
    );
    write_item_collection(
        json,
        &pet.equipment,
        pet.equipment_capacity,
        &pet.equipment_slot_created_at_ms,
    );
    json.push_str(",\"skills\":");
    write_skills(json, &pet.skills);
    json.push('}');
}

fn write_skills(json: &mut String, skills: &[LearnedSkill]) {
    json.push('[');
    for (index, skill) in skills.iter().enumerate() {
        if index != 0 {
            json.push(',');
        }
        append!(
            json,
            r#"{{"template_id":{},"point":{},"last_used_at_ms":{},"current_level":{}}}"#,
            skill.template_id.0,
            skill.point,
            skill.last_used_at_ms,
            skill.current_level
        );
    }
    json.push(']');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewPlayer, new_player_snapshot};
    use nro_domain::{AccountId, Gender, PlayerId};

    #[test]
    fn full_document_contains_editable_player_groups() {
        let player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(691),
                name: "Snapshot".to_string(),
                gender: Gender::Namek,
                head: 29,
            },
            PlayerId(45),
        );
        let document = encode_player_document(&player);
        assert!(document.contains("\"equipment\":{"));
        assert!(document.contains("\"inventory\":{"));
        assert!(document.contains("\"box_items\":{"));
        assert!(document.contains("\"stats\":{"));
        assert!(document.contains("\"friends\":[]"));
        assert!(document.contains("\"enemies\":[]"));
        assert!(document.contains("\"skills\":["));
        assert!(document.contains("\"main_task\":{"));
        assert!(document.contains("\"rebased_at_ms\":0"));
        assert!(document.contains("\"holy_water_multiplier\":0"));
        assert!(document.contains("\"holy_water_until_ms\":0"));
    }
}
