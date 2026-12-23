use crate::PersistenceError;
use nro_domain::{
    AccountId, BlackBallRewardState, CharmState, ClanId, EventPointState, FragmentAffix,
    FragmentQuality, FragmentStat, Gender, IntrinsicState, ItemOption, ItemStack, ItemTemplateId,
    ItemTimeState, LearnedSkill, MabuEggState, MagicTreeState, MainTaskProgress, MapId,
    PetSnapshot, PlayerId, PlayerSnapshot, Position, SkillTemplateId, SocialContact,
    TECHNIQUE_STORAGE_VERSION, TechniqueCore, TechniqueFragment, TechniqueState, ZoneId,
    cap_equipment_star_options,
};
use std::fmt::Write as _;

pub fn decode_player_row(fields: &[String]) -> Result<PlayerSnapshot, PersistenceError> {
    decode_player_row_at(fields, unix_time_millis())
}

pub fn decode_player_row_at(
    fields: &[String],
    now_ms: u64,
) -> Result<PlayerSnapshot, PersistenceError> {
    if fields.len() < 18 {
        return Err(invalid(format!(
            "player query returned {} fields instead of at least 18",
            fields.len()
        )));
    }
    if fields.len() == 26 {
        return Err(invalid(
            "player query returned a friend column without the matching enemy column",
        ));
    }
    let inventory = parse_integer_array(&decode_hex(&fields[5])?)?;
    let location = parse_integer_array(&decode_hex(&fields[6])?)?;
    let points = parse_integer_array(&decode_hex(&fields[7])?)?;
    let (equipment, mut equipment_slot_created_at_ms) = parse_items(&decode_hex(&fields[8])?)?;
    let (items, mut slot_created_at_ms) = parse_items(&decode_hex(&fields[9])?)?;
    let (box_items, mut box_slot_created_at_ms) = parse_items(&decode_hex(&fields[10])?)?;
    let task = parse_main_task(&decode_hex(&fields[11])?)?;
    let pet = fields.get(18).map_or(Ok(None), |value| {
        decode_hex(value).and_then(|value| parse_pet(&value))
    })?;
    let intrinsic = fields
        .get(19)
        .map_or(Ok(IntrinsicState::default()), |value| {
            decode_hex(value).and_then(|value| parse_intrinsic(&value))
        })?;
    let item_time = fields
        .get(20)
        .map_or(Ok(ItemTimeState::default()), |value| {
            decode_hex(value).and_then(|value| parse_item_time(&value, now_ms))
        })?;
    let skill_shortcuts = fields.get(21).map_or(Ok([-1; 10]), |value| {
        decode_hex(value).and_then(|value| parse_skill_shortcuts(&value))
    })?;
    let clan_id = fields.get(22).map_or(Ok(None), |value| {
        let clan_id = parse(value, "player.clan_id")?;
        Ok((clan_id >= 0).then_some(ClanId(clan_id)))
    })?;
    let (friends, enemies) = if fields.len() >= 27 {
        (
            decode_social_contacts(&decode_hex(&fields[25])?)?,
            decode_social_contacts(&decode_hex(&fields[26])?)?,
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let account_protection_enabled = fields.get(27).map_or(Ok(false), |value| {
        decode_hex(value).and_then(|value| decode_account_protection_enabled(&value))
    })?;
    let black_ball_rewards = fields
        .get(28)
        .map_or(Ok(BlackBallRewardState::default()), |value| {
            decode_hex(value).and_then(|value| parse_black_ball_rewards(&value))
        })?;
    let event_points = decode_event_points(fields)?;
    let equipment_capacity =
        normalize_slot_times(&equipment, &mut equipment_slot_created_at_ms, 13);
    let inventory_capacity = normalize_slot_times(&items, &mut slot_created_at_ms, 20);
    let box_capacity = normalize_slot_times(&box_items, &mut box_slot_created_at_ms, 20);

    let mut snapshot = build_query_snapshot(fields, &inventory, &location, &points)?;
    snapshot.clan_id = clan_id;
    snapshot.magic_tree = parse_magic_tree(&decode_hex(&fields[16])?)?;
    snapshot.charms = parse_charms(&decode_hex(&fields[17])?)?;
    snapshot.intrinsic = intrinsic;
    snapshot.fusion_points = decode_fusion_points(fields, 30)?;
    snapshot.item_time = item_time;
    snapshot.event_points = event_points;
    snapshot.friends = friends;
    snapshot.enemies = enemies;
    snapshot.account_protection_enabled = account_protection_enabled;
    snapshot.black_ball_rewards = black_ball_rewards;
    snapshot.radar_cards = fields.get(33).map_or(Ok(Vec::new()), |value| {
        decode_hex(value).and_then(|value| crate::decode_radar_cards(&value))
    })?;
    snapshot.equipment = equipment;
    snapshot.equipment_capacity = equipment_capacity;
    snapshot.equipment_slot_created_at_ms = equipment_slot_created_at_ms;
    snapshot.inventory = items;
    snapshot.inventory_capacity = inventory_capacity;
    snapshot.inventory_slot_created_at_ms = slot_created_at_ms;
    snapshot.box_items = box_items;
    snapshot.box_capacity = box_capacity;
    snapshot.box_slot_created_at_ms = box_slot_created_at_ms;
    snapshot.main_task = task;
    snapshot.mabu_egg = parse_mabu_egg(&decode_hex(&fields[13])?)?;
    snapshot.pet = pet;
    snapshot.skills = parse_skills(&decode_hex(&fields[12])?)?;
    snapshot.skill_shortcuts = skill_shortcuts;
    Ok(snapshot)
}

fn build_query_snapshot(
    fields: &[String],
    inventory: &[i64],
    location: &[i64],
    points: &[i64],
) -> Result<PlayerSnapshot, PersistenceError> {
    let hp = at(points, 11, "data_point.hp")?;
    let mp = at(points, 12, "data_point.mp")?;
    let base_health = at(points, 5, "data_point.base_hp")?;
    let base_energy = at(points, 6, "data_point.base_mp")?;
    let gender_code: i8 = parse(&fields[3], "player.gender")?;
    let rebirth_count = decode_rebirth_count(points)?;
    Ok(PlayerSnapshot {
        id: PlayerId(parse(&fields[0], "player.id")?),
        account_id: AccountId(parse(&fields[1], "player.account_id")?),
        clan_id: None,
        name: decode_hex(&fields[2])?,
        gender: Gender::try_from(gender_code).map_err(|error| invalid(error.to_string()))?,
        head: parse(&fields[4], "player.head")?,
        has_tennis_spaceship: parse_bool(&fields[14], "player.have_tennis_space_ship")?,
        account_protection_enabled: false,
        rebirth_count,
        magic_tree: MagicTreeState::default(),
        charms: CharmState::default(),
        fusion_points: nro_domain::FusionPointBonuses::default(),
        intrinsic: IntrinsicState::default(),
        item_time: ItemTimeState::default(),
        map_id: MapId(narrow(at(location, 0, "data_location.map")?, "map id")?),
        zone_id: ZoneId(0),
        position: Position {
            x: narrow(at(location, 1, "data_location.x")?, "location x")?,
            y: narrow(at(location, 2, "data_location.y")?, "location y")?,
        },
        hp,
        max_hp: base_health.max(hp).max(1),
        mp,
        max_mp: base_energy.max(mp).max(1),
        limit_power: narrow(at(points, 0, "data_point.limit_power")?, "limit power")?,
        power: at(points, 1, "data_point.power")?,
        potential: at(points, 2, "data_point.potential")?,
        stamina: narrow(at(points, 3, "data_point.stamina")?, "stamina")?,
        max_stamina: narrow(at(points, 4, "data_point.max_stamina")?, "max stamina")?,
        base_hp: base_health,
        base_mp: base_energy,
        base_damage: at(points, 7, "data_point.base_damage")?,
        base_defense: at(points, 8, "data_point.base_defense")?,
        base_critical: narrow(at(points, 9, "data_point.base_critical")?, "base critical")?,
        point_state: nro_domain::PointCalculationState::default(),
        activity_points: at(points, 10, "data_point.activity_points")?,
        gold: at(inventory, 0, "data_inventory.gold")?,
        gems: at(inventory, 1, "data_inventory.gems")?,
        ruby: at(inventory, 2, "data_inventory.ruby")?,
        coupon: inventory.get(3).copied().unwrap_or_default(),
        event_currency: inventory.get(4).copied().unwrap_or_default(),
        event_points: EventPointState::default(),
        black_ball_rewards: BlackBallRewardState::default(),
        used_gift_codes: Vec::new(),
        radar_cards: Vec::new(),
        friends: Vec::new(),
        enemies: Vec::new(),
        equipment: Vec::new(),
        equipment_capacity: 13,
        equipment_slot_created_at_ms: vec![0; 13],
        inventory: Vec::new(),
        inventory_capacity: 20,
        inventory_slot_created_at_ms: vec![0; 20],
        box_items: Vec::new(),
        box_capacity: 20,
        box_slot_created_at_ms: vec![0; 20],
        main_task: MainTaskProgress::default(),
        mabu_egg: None,
        pet: None,
        skills: Vec::new(),
        skill_shortcuts: [-1; 10],
        selected_skill: None,
        version: parse(&fields[15], "player.version")?,
    })
}

fn normalize_slot_times(items: &[ItemStack], slot_times: &mut Vec<u64>, minimum: usize) -> usize {
    let highest_occupied_slot = items
        .iter()
        .map(|item| usize::from(item.slot) + 1)
        .max()
        .unwrap_or_default();
    let capacity = highest_occupied_slot.max(slot_times.len()).max(minimum);
    slot_times.resize(capacity, 0);
    capacity
}

#[must_use]
pub fn encode_main_task(player: &PlayerSnapshot) -> String {
    format!(
        "[{},{},{},{}]",
        player.main_task.id,
        player.main_task.index,
        player.main_task.count,
        player.main_task.last_updated_at_ms
    )
}

#[must_use]
pub fn encode_magic_tree(player: &PlayerSnapshot) -> String {
    format!(
        "[{},{},{},{},{}]",
        player.magic_tree.level,
        player.magic_tree.current_peas,
        u8::from(player.magic_tree.is_upgrading),
        player.magic_tree.last_harvest_at_ms,
        player.magic_tree.last_upgrade_at_ms
    )
}

#[must_use]
pub fn encode_charms(player: &PlayerSnapshot) -> String {
    let charms = player.charms;
    let mut encoded = format!(
        "[{},{},{},{},{},{},{},{},{},{}]",
        charms.wisdom_until_ms,
        charms.strength_until_ms,
        charms.armor_until_ms,
        charms.heroic_until_ms,
        charms.immortality_until_ms,
        charms.endurance_until_ms,
        charms.attraction_until_ms,
        charms.disciple_until_ms,
        charms.wisdom_x3_until_ms,
        charms.wisdom_x4_until_ms
    );
    if charms.aura_until_ms != 0 {
        encoded.pop();
        write!(encoded, ",{}]", charms.aura_until_ms).expect("writing to String cannot fail");
    }
    encoded
}

#[must_use]
pub fn encode_black_ball_rewards(player: &PlayerSnapshot) -> String {
    let values = (0..7)
        .map(|index| {
            format!(
                "[{},{},{}]",
                player.black_ball_rewards.expires_at_ms[index],
                player.black_ball_rewards.last_claimed_at_ms[index],
                player.black_ball_rewards.quantities[index]
            )
        })
        .collect::<Vec<_>>();
    encode_json_string_array(&values)
}

#[must_use]
pub fn encode_intrinsic(player: &PlayerSnapshot) -> String {
    let intrinsic = player.intrinsic;
    let mut encoded = format!(
        "[{},{},{},{},{},{},{},{},{}",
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
        let _ = write!(encoded, ",{}", fragment.reroll_count);
        for affix in fragment.affixes {
            let _ = write!(
                encoded,
                ",{},{},{},{}",
                affix.stat as u8,
                affix.value,
                affix.quality as u8,
                u8::from(affix.locked)
            );
        }
    }
    let _ = write!(encoded, ",{TECHNIQUE_STORAGE_VERSION}");
    encoded.push(']');
    encoded
}

#[must_use]
pub fn encode_item_time(player: &PlayerSnapshot) -> String {
    encode_item_time_at(player, unix_time_millis())
}

#[must_use]
pub fn encode_item_time_at(player: &PlayerSnapshot, now_ms: u64) -> String {
    let values = player.item_time.legacy_values_at(now_ms);
    let values = values.strip_suffix(&[0]).unwrap_or(&values);
    let values = values.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    format!("[{values}]")
}

#[must_use]
pub fn encode_mabu_egg(player: &PlayerSnapshot) -> String {
    player.mabu_egg.map_or_else(
        || "[]".to_owned(),
        |egg| format!("[{},{}]", egg.created_at_ms, egg.incubation_ms),
    )
}

#[must_use]
pub fn encode_pet(player: &PlayerSnapshot) -> String {
    let Some(pet) = &player.pet else {
        return "[]".to_owned();
    };
    let pet_name = escape_json_string(&pet.name);
    let info = format!(
        "[{},{},\"{}\",{},{},{}]",
        pet.type_pet, pet.gender, pet_name, pet.fusion_type, pet.fusion_remaining_ms, pet.status
    );
    let point = format!(
        "[{},{},{},{},{},{},{},{},{},{},{},{}]",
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
    encode_json_string_array(&[
        info,
        point,
        encode_item_slots(&pet.equipment, &pet.equipment_slot_created_at_ms),
        encode_skills_for_values(&pet.skills),
    ])
}

#[must_use]
pub fn encode_skills(player: &PlayerSnapshot) -> String {
    encode_skills_for_values(&player.skills)
}

#[must_use]
pub fn encode_skill_shortcuts(player: &PlayerSnapshot) -> String {
    let values = player
        .skill_shortcuts
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("[{values}]")
}

fn encode_skills_for_values(skills: &[LearnedSkill]) -> String {
    let values: Vec<_> = skills
        .iter()
        .map(|skill| {
            format!(
                "[{},{},{},{}]",
                skill.template_id.0, skill.point, skill.last_used_at_ms, skill.current_level
            )
        })
        .collect();
    encode_json_string_array(&values)
}

#[must_use]
pub fn encode_items_bag(player: &PlayerSnapshot) -> String {
    encode_item_slots(&player.inventory, &player.inventory_slot_created_at_ms)
}

#[must_use]
pub fn encode_items_body(player: &PlayerSnapshot) -> String {
    encode_item_slots(&player.equipment, &player.equipment_slot_created_at_ms)
}

#[must_use]
pub fn encode_items_box(player: &PlayerSnapshot) -> String {
    encode_item_slots(&player.box_items, &player.box_slot_created_at_ms)
}

fn encode_item_slots(items: &[ItemStack], slot_created_at_ms: &[u64]) -> String {
    let mut slots: Vec<_> = slot_created_at_ms
        .iter()
        .map(|created_at_ms| format!("[-1,0,\"[]\",{created_at_ms}]"))
        .collect();
    for item in items {
        let options: Vec<_> = item
            .options
            .iter()
            .map(|option| format!("[{},{}]", option.option_id, option.param))
            .collect();
        let encoded = format!(
            "[{},{},\"{}\",{}]",
            item.template_id.0,
            item.quantity,
            encode_json_string_array(&options)
                .replace('\\', "\\\\")
                .replace('\"', "\\\""),
            item.created_at_ms
        );
        if let Some(slot) = slots.get_mut(usize::from(item.slot)) {
            *slot = encoded;
        }
    }
    encode_json_string_array(&slots)
}

#[must_use]
pub fn encode_inventory(player: &PlayerSnapshot) -> String {
    format!(
        "[{},{},{},{},{}]",
        player.gold, player.gems, player.ruby, player.coupon, player.event_currency
    )
}

#[must_use]
pub fn encode_location(player: &PlayerSnapshot) -> String {
    format!(
        "[{},{},{}]",
        player.map_id.0, player.position.x, player.position.y
    )
}

#[must_use]
pub fn encode_points(player: &PlayerSnapshot) -> String {
    let mut encoded = format!(
        "[{},{},{},{},{},{},{},{},{},{},{},{},{}]",
        player.limit_power,
        player.power,
        player.potential,
        player.stamina,
        player.max_stamina,
        player.base_hp,
        player.base_mp,
        player.base_damage,
        player.base_defense,
        player.base_critical,
        player.activity_points,
        player.hp,
        player.mp
    );
    if player.rebirth_count > 0 {
        encoded.pop();
        write!(&mut encoded, ",{}]", player.rebirth_count).expect("writing to String cannot fail");
    }
    encoded
}

fn decode_rebirth_count(points: &[i64]) -> Result<u8, PersistenceError> {
    let count = narrow(points.get(13).copied().unwrap_or(0), "rebirth count")?;
    if count > nro_domain::MAX_REBIRTHS {
        return Err(invalid("rebirth count exceeds 10"));
    }
    Ok(count)
}

fn parse_integer_array(value: &str) -> Result<Vec<i64>, PersistenceError> {
    let value = value.trim();
    let inner = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| invalid("legacy numeric array must use brackets"))?;
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(|value| parse(value.trim(), "legacy numeric array"))
        .collect()
}

pub(crate) fn decode_social_contacts(value: &str) -> Result<Vec<SocialContact>, PersistenceError> {
    parse_strict_json_string_array(value)?
        .into_iter()
        .map(|encoded| parse_social_contact(&encoded))
        .collect()
}

#[must_use]
pub fn encode_social_contacts(contacts: &[SocialContact]) -> String {
    let encoded = contacts
        .iter()
        .map(|contact| {
            format!(
                r#"[{},"{}",{},{},{},{},{}]"#,
                contact.id.0,
                escape_json_string(&contact.name),
                contact.head,
                contact.body,
                contact.leg,
                contact.bag,
                contact.power
            )
        })
        .collect::<Vec<_>>();
    encode_json_string_array(&encoded)
}

fn parse_social_contact(value: &str) -> Result<SocialContact, PersistenceError> {
    let bytes = value.as_bytes();
    let mut cursor = 0;
    skip_json_whitespace(bytes, &mut cursor);
    expect_json_byte(
        bytes,
        &mut cursor,
        b'[',
        "social contact must start with '['",
    )?;

    let id = parse_json_integer(value, &mut cursor, "social contact id")?;
    expect_json_comma(bytes, &mut cursor)?;
    let name = parse_json_string(bytes, &mut cursor)?;
    expect_json_comma(bytes, &mut cursor)?;
    let head = parse_json_integer(value, &mut cursor, "social contact head")?;
    expect_json_comma(bytes, &mut cursor)?;
    let body = parse_json_integer(value, &mut cursor, "social contact body")?;
    expect_json_comma(bytes, &mut cursor)?;
    let leg = parse_json_integer(value, &mut cursor, "social contact leg")?;
    expect_json_comma(bytes, &mut cursor)?;
    let bag = parse_json_integer(value, &mut cursor, "social contact bag")?;
    expect_json_comma(bytes, &mut cursor)?;
    let power = parse_json_integer(value, &mut cursor, "social contact power")?;

    skip_json_whitespace(bytes, &mut cursor);
    expect_json_byte(bytes, &mut cursor, b']', "social contact must end with ']'")?;
    skip_json_whitespace(bytes, &mut cursor);
    if cursor != bytes.len() {
        return Err(invalid("social contact contains trailing data"));
    }

    let id: i32 = narrow(id, "social contact id")?;
    Ok(SocialContact {
        id: PlayerId(i64::from(id)),
        name,
        head: narrow(head, "social contact head")?,
        body: narrow(body, "social contact body")?,
        leg: narrow(leg, "social contact leg")?,
        bag: narrow(bag, "social contact bag")?,
        power,
    })
}

fn parse_strict_json_string_array(value: &str) -> Result<Vec<String>, PersistenceError> {
    let bytes = value.as_bytes();
    let mut cursor = 0;
    skip_json_whitespace(bytes, &mut cursor);
    expect_json_byte(
        bytes,
        &mut cursor,
        b'[',
        "social contact list must start with '['",
    )?;
    skip_json_whitespace(bytes, &mut cursor);
    if bytes.get(cursor) == Some(&b']') {
        cursor += 1;
        skip_json_whitespace(bytes, &mut cursor);
        if cursor == bytes.len() {
            return Ok(Vec::new());
        }
        return Err(invalid("social contact list contains trailing data"));
    }

    let mut values = Vec::new();
    loop {
        values.push(parse_json_string(bytes, &mut cursor)?);
        skip_json_whitespace(bytes, &mut cursor);
        match bytes.get(cursor) {
            Some(b',') => {
                cursor += 1;
                skip_json_whitespace(bytes, &mut cursor);
                if bytes.get(cursor) == Some(&b']') {
                    return Err(invalid("social contact list has a trailing comma"));
                }
            }
            Some(b']') => {
                cursor += 1;
                skip_json_whitespace(bytes, &mut cursor);
                if cursor != bytes.len() {
                    return Err(invalid("social contact list contains trailing data"));
                }
                return Ok(values);
            }
            _ => return Err(invalid("social contacts must be separated by commas")),
        }
    }
}

fn parse_json_integer(
    value: &str,
    cursor: &mut usize,
    field: &str,
) -> Result<i64, PersistenceError> {
    let bytes = value.as_bytes();
    skip_json_whitespace(bytes, cursor);
    let start = *cursor;
    if bytes.get(*cursor) == Some(&b'-') {
        *cursor += 1;
    }
    let digit_start = *cursor;
    while bytes.get(*cursor).is_some_and(u8::is_ascii_digit) {
        *cursor += 1;
    }
    if *cursor == digit_start {
        return Err(invalid(format!("invalid {field} value")));
    }
    if *cursor - digit_start > 1 && bytes.get(digit_start) == Some(&b'0') {
        return Err(invalid(format!("invalid {field} leading zero")));
    }
    value[start..*cursor]
        .parse()
        .map_err(|_| invalid(format!("invalid {field} value")))
}

pub(crate) fn decode_account_protection_enabled(value: &str) -> Result<bool, PersistenceError> {
    let value = value.trim();
    if value == "[]" {
        // This is the schema default and Java also treats it as protection off.
        return Ok(false);
    }

    let bytes = value.as_bytes();
    let mut cursor = 0;
    skip_json_whitespace(bytes, &mut cursor);
    expect_json_byte(
        bytes,
        &mut cursor,
        b'[',
        "account protection must start with '['",
    )?;
    let code = parse_json_integer(value, &mut cursor, "account protection code")?;
    let _: i32 = narrow(code, "account protection code")?;
    skip_json_whitespace(bytes, &mut cursor);
    expect_json_byte(
        bytes,
        &mut cursor,
        b',',
        "account protection fields must be separated by commas",
    )?;
    skip_json_whitespace(bytes, &mut cursor);
    let enabled = if bytes.get(cursor..cursor.saturating_add(4)) == Some(b"true") {
        cursor += 4;
        true
    } else if bytes.get(cursor..cursor.saturating_add(5)) == Some(b"false") {
        cursor += 5;
        false
    } else {
        return Err(invalid("invalid account protection enabled flag"));
    };
    skip_json_whitespace(bytes, &mut cursor);
    expect_json_byte(
        bytes,
        &mut cursor,
        b',',
        "account protection fields must be separated by commas",
    )?;
    let updated_at = parse_json_integer(value, &mut cursor, "account protection timestamp")?;
    let _: u64 = narrow(updated_at, "account protection timestamp")?;
    skip_json_whitespace(bytes, &mut cursor);
    expect_json_byte(
        bytes,
        &mut cursor,
        b']',
        "account protection must end with ']'",
    )?;
    skip_json_whitespace(bytes, &mut cursor);
    if cursor != bytes.len() {
        return Err(invalid("account protection contains trailing data"));
    }
    Ok(enabled)
}

fn expect_json_comma(bytes: &[u8], cursor: &mut usize) -> Result<(), PersistenceError> {
    skip_json_whitespace(bytes, cursor);
    expect_json_byte(
        bytes,
        cursor,
        b',',
        "social contact fields must be separated by commas",
    )
}

fn expect_json_byte(
    bytes: &[u8],
    cursor: &mut usize,
    expected: u8,
    reason: &'static str,
) -> Result<(), PersistenceError> {
    if bytes.get(*cursor) != Some(&expected) {
        return Err(invalid(reason));
    }
    *cursor += 1;
    Ok(())
}

fn skip_json_whitespace(bytes: &[u8], cursor: &mut usize) {
    while bytes
        .get(*cursor)
        .is_some_and(|byte| matches!(*byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        *cursor += 1;
    }
}

fn parse_json_string(bytes: &[u8], cursor: &mut usize) -> Result<String, PersistenceError> {
    skip_json_whitespace(bytes, cursor);
    if bytes.get(*cursor) != Some(&b'"') {
        return Err(invalid("social contact JSON value must be a string"));
    }
    *cursor += 1;
    let mut decoded = Vec::new();
    loop {
        let byte = *bytes
            .get(*cursor)
            .ok_or_else(|| invalid("unterminated social contact JSON string"))?;
        *cursor += 1;
        match byte {
            b'"' => {
                return String::from_utf8(decoded)
                    .map_err(|_| invalid("social contact JSON string is not UTF-8"));
            }
            b'\\' => decode_json_escape(bytes, cursor, &mut decoded)?,
            0x00..=0x1f => {
                return Err(invalid(
                    "social contact JSON string contains a control byte",
                ));
            }
            other => decoded.push(other),
        }
    }
}

fn decode_json_escape(
    bytes: &[u8],
    cursor: &mut usize,
    decoded: &mut Vec<u8>,
) -> Result<(), PersistenceError> {
    let escaped = *bytes
        .get(*cursor)
        .ok_or_else(|| invalid("truncated social contact JSON escape"))?;
    *cursor += 1;
    match escaped {
        b'"' | b'\\' | b'/' => decoded.push(escaped),
        b'b' => decoded.push(0x08),
        b'f' => decoded.push(0x0c),
        b'n' => decoded.push(b'\n'),
        b'r' => decoded.push(b'\r'),
        b't' => decoded.push(b'\t'),
        b'u' => decode_json_unicode_escape(bytes, cursor, decoded)?,
        _ => return Err(invalid("unsupported social contact JSON escape")),
    }
    Ok(())
}

fn decode_json_unicode_escape(
    bytes: &[u8],
    cursor: &mut usize,
    decoded: &mut Vec<u8>,
) -> Result<(), PersistenceError> {
    let first = parse_json_hex_quad(bytes, cursor)?;
    let code_point = if (0xd800..=0xdbff).contains(&first) {
        if bytes.get(*cursor) != Some(&b'\\') || bytes.get(*cursor + 1) != Some(&b'u') {
            return Err(invalid(
                "social contact JSON high surrogate has no low surrogate",
            ));
        }
        *cursor += 2;
        let second = parse_json_hex_quad(bytes, cursor)?;
        if !(0xdc00..=0xdfff).contains(&second) {
            return Err(invalid("social contact JSON surrogate pair is invalid"));
        }
        0x1_0000 + (u32::from(first - 0xd800) << 10) + u32::from(second - 0xdc00)
    } else if (0xdc00..=0xdfff).contains(&first) {
        return Err(invalid(
            "social contact JSON contains an isolated low surrogate",
        ));
    } else {
        u32::from(first)
    };
    let character = char::from_u32(code_point)
        .ok_or_else(|| invalid("social contact JSON Unicode escape is invalid"))?;
    let mut utf8 = [0; 4];
    decoded.extend_from_slice(character.encode_utf8(&mut utf8).as_bytes());
    Ok(())
}

fn parse_json_hex_quad(bytes: &[u8], cursor: &mut usize) -> Result<u16, PersistenceError> {
    let end = (*cursor)
        .checked_add(4)
        .ok_or_else(|| invalid("social contact JSON Unicode escape overflow"))?;
    let digits = bytes
        .get(*cursor..end)
        .ok_or_else(|| invalid("truncated social contact JSON Unicode escape"))?;
    let text = std::str::from_utf8(digits)
        .map_err(|_| invalid("social contact JSON Unicode escape is not ASCII"))?;
    let value = u16::from_str_radix(text, 16)
        .map_err(|_| invalid("social contact JSON Unicode escape is invalid"))?;
    *cursor = end;
    Ok(value)
}

fn decode_event_points(fields: &[String]) -> Result<EventPointState, PersistenceError> {
    Ok(EventPointState {
        boss_hunt: fields
            .get(29)
            .map_or(Ok(0), |value| parse(value, "player.event_point_boss"))?,
        fireworks: fields
            .get(23)
            .map_or(Ok(0), |value| parse(value, "player.phaobong"))?,
        lucky_money: fields
            .get(24)
            .map_or(Ok(0), |value| parse(value, "player.lixi"))?,
    })
}

fn decode_fusion_points(
    fields: &[String],
    start: usize,
) -> Result<nro_domain::FusionPointBonuses, PersistenceError> {
    if fields.len() <= start {
        return Ok(nro_domain::FusionPointBonuses::default());
    }
    if fields.len() < start + 3 {
        return Err(invalid(
            "player query returned incomplete fusion-point columns",
        ));
    }
    Ok(nro_domain::FusionPointBonuses {
        hp: parse(&fields[start], "player.hp_point_fusion")?,
        mp: parse(&fields[start + 1], "player.mp_point_fusion")?,
        damage: parse(&fields[start + 2], "player.dame_point_fusion")?,
    })
}

pub(crate) fn parse_black_ball_rewards(
    value: &str,
) -> Result<BlackBallRewardState, PersistenceError> {
    let entries = parse_json_string_array(value)?;
    if entries.is_empty() {
        return Ok(BlackBallRewardState::default());
    }
    if entries.len() != 7 {
        return Err(invalid(
            "legacy black-ball reward state must contain 7 stars",
        ));
    }
    let mut state = BlackBallRewardState::default();
    for (index, entry) in entries.iter().enumerate() {
        let fields = parse_integer_array(entry)?;
        if !(2..=3).contains(&fields.len()) {
            return Err(invalid(
                "legacy black-ball reward entry must contain 2 or 3 fields",
            ));
        }
        state.expires_at_ms[index] = narrow(fields[0], "black-ball reward deadline")?;
        state.last_claimed_at_ms[index] = narrow(fields[1], "black-ball reward last claim")?;
        state.quantities[index] = fields
            .get(2)
            .copied()
            .map_or_else(
                || i32::from(state.expires_at_ms[index] > 0),
                |value| i32::try_from(value).unwrap_or(i32::MAX),
            )
            .max(0);
    }
    Ok(state)
}

fn parse_skills(value: &str) -> Result<Vec<LearnedSkill>, PersistenceError> {
    parse_json_string_array(value)?
        .into_iter()
        .map(|encoded| {
            let fields = parse_integer_array(&encoded)?;
            if !(3..=4).contains(&fields.len()) {
                return Err(invalid("legacy skill must have 3 or 4 fields"));
            }
            Ok(LearnedSkill {
                template_id: SkillTemplateId(narrow(fields[0], "skill template id")?),
                point: narrow(fields[1], "skill point")?,
                last_used_at_ms: narrow(fields[2], "skill last use")?,
                current_level: fields
                    .get(3)
                    .copied()
                    .map_or(Ok(0), |value| narrow(value, "skill current level"))?,
            })
        })
        .collect()
}

fn parse_main_task(value: &str) -> Result<MainTaskProgress, PersistenceError> {
    let fields = parse_integer_array(value)?;
    if !(3..=4).contains(&fields.len()) {
        return Err(invalid("legacy main task must have 3 or 4 fields"));
    }
    Ok(MainTaskProgress {
        id: narrow(fields[0], "main task id")?,
        index: narrow(fields[1], "main task index")?,
        count: narrow(fields[2], "main task count")?,
        last_updated_at_ms: fields
            .get(3)
            .copied()
            .map_or(Ok(0), |value| narrow(value, "main task last update"))?,
    })
}

fn parse_magic_tree(value: &str) -> Result<MagicTreeState, PersistenceError> {
    let fields = parse_integer_array(value)?;
    if fields.len() != 5 {
        return Err(invalid("legacy magic tree must have 5 fields"));
    }
    let is_upgrading = match fields[2] {
        0 => false,
        1 => true,
        _ => return Err(invalid("legacy magic tree upgrade flag is invalid")),
    };
    let state = MagicTreeState {
        level: narrow(fields[0], "magic tree level")?,
        current_peas: narrow(fields[1], "magic tree current peas")?,
        is_upgrading,
        last_harvest_at_ms: narrow(fields[3], "magic tree last harvest")?,
        last_upgrade_at_ms: narrow(fields[4], "magic tree last upgrade")?,
    };
    state
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    Ok(state)
}

fn parse_charms(value: &str) -> Result<CharmState, PersistenceError> {
    let fields = parse_integer_array(value)?;
    if !matches!(fields.len(), 10 | 11) {
        return Err(invalid("legacy charm state must have 10 or 11 fields"));
    }
    Ok(CharmState {
        wisdom_until_ms: narrow(fields[0], "wisdom charm deadline")?,
        strength_until_ms: narrow(fields[1], "strength charm deadline")?,
        armor_until_ms: narrow(fields[2], "armor charm deadline")?,
        heroic_until_ms: narrow(fields[3], "heroic charm deadline")?,
        immortality_until_ms: narrow(fields[4], "immortality charm deadline")?,
        endurance_until_ms: narrow(fields[5], "endurance charm deadline")?,
        attraction_until_ms: narrow(fields[6], "attraction charm deadline")?,
        disciple_until_ms: narrow(fields[7], "disciple charm deadline")?,
        wisdom_x3_until_ms: narrow(fields[8], "wisdom x3 charm deadline")?,
        wisdom_x4_until_ms: narrow(fields[9], "wisdom x4 charm deadline")?,
        aura_until_ms: fields
            .get(10)
            .map_or(Ok(0), |value| narrow(*value, "aura charm deadline"))?,
    })
}

fn parse_intrinsic(value: &str) -> Result<IntrinsicState, PersistenceError> {
    let fields = parse_mixed_array(value)?;
    if fields.is_empty() {
        return Ok(IntrinsicState::default());
    }
    if !(4..=8).contains(&fields.len()) && !matches!(fields.len(), 61 | 62) {
        return Err(invalid(
            "legacy intrinsic state must have 4 to 8 fields or 61/62 technique fields",
        ));
    }
    let technique = if matches!(fields.len(), 61 | 62) {
        parse_technique_fields(&fields[8..])?
    } else {
        TechniqueState::default()
    };
    Ok(IntrinsicState {
        id: parse(&fields[0], "intrinsic id")?,
        param1: parse(&fields[1], "intrinsic param 1")?,
        param2: parse(&fields[2], "intrinsic param 2")?,
        count_open: parse(&fields[3], "intrinsic open count")?,
        effect_active: fields.get(4).map_or(Ok(false), |value| {
            parse_legacy_bool(value, "intrinsic effect")
        })?,
        skill_id: fields
            .get(5)
            .map_or(Ok(0), |value| parse(value, "intrinsic skill id"))?,
        cooldown_ms: fields
            .get(6)
            .map_or(Ok(0), |value| parse(value, "intrinsic cooldown"))?,
        last_used_at_ms: fields
            .get(7)
            .map_or(Ok(0), |value| parse(value, "intrinsic last use"))?,
        technique,
    })
}

fn parse_technique_fields(fields: &[String]) -> Result<TechniqueState, PersistenceError> {
    if !matches!(fields.len(), 53 | 54) {
        return Err(invalid("technique state must have 53 or 54 fields"));
    }
    let versioned = fields.len() == 54;
    if versioned
        && parse::<i64>(&fields[53], "technique storage version")? != TECHNIQUE_STORAGE_VERSION
    {
        return Err(invalid("unsupported technique storage version"));
    }
    let core = TechniqueCore::try_from(parse::<u8>(&fields[0], "technique core")?)
        .map_err(|error| invalid(error.to_string()))?;
    let mut fragments = [TechniqueFragment::default(); 4];
    let mut cursor = 1;
    for fragment in &mut fragments {
        fragment.reroll_count = parse(&fields[cursor], "fragment reroll count")?;
        cursor += 1;
        for affix in &mut fragment.affixes {
            let stat = FragmentStat::try_from(parse::<u8>(&fields[cursor], "fragment stat")?)
                .map_err(|error| invalid(error.to_string()))?;
            let stored_value: i16 = parse(&fields[cursor + 1], "fragment value")?;
            let value = if versioned {
                stored_value
            } else {
                stored_value.saturating_mul(10)
            };
            let quality =
                FragmentQuality::try_from(parse::<u8>(&fields[cursor + 2], "fragment quality")?)
                    .map_err(|error| invalid(error.to_string()))?;
            let locked = parse_legacy_bool(&fields[cursor + 3], "fragment lock")?;
            *affix = FragmentAffix {
                stat,
                value,
                quality,
                locked,
            };
            cursor += 4;
        }
    }
    Ok(TechniqueState { core, fragments })
}

fn parse_item_time(value: &str, now_ms: u64) -> Result<ItemTimeState, PersistenceError> {
    let fields = parse_integer_array(value)?;
    if fields.is_empty() {
        return Ok(ItemTimeState::default());
    }
    ItemTimeState::from_legacy(&fields, now_ms).map_err(|error| invalid(error.to_string()))
}

fn parse_skill_shortcuts(value: &str) -> Result<[i8; 10], PersistenceError> {
    let fields = parse_integer_array(value)?;
    if fields.len() != 10 {
        return Err(invalid("legacy skill shortcuts must have 10 fields"));
    }
    let mut shortcuts = [-1; 10];
    for (index, value) in fields.into_iter().enumerate() {
        shortcuts[index] = i8::try_from(value)
            .map_err(|_| invalid("legacy skill shortcut is outside byte range"))?;
    }
    Ok(shortcuts)
}

fn parse_mabu_egg(value: &str) -> Result<Option<MabuEggState>, PersistenceError> {
    let fields = parse_integer_array(value)?;
    if fields.is_empty() {
        return Ok(None);
    }
    if fields.len() != 2 {
        return Err(invalid("legacy Mabu egg must have 0 or 2 fields"));
    }
    Ok(Some(MabuEggState {
        created_at_ms: narrow(fields[0], "Mabu egg create time")?,
        incubation_ms: narrow(fields[1], "Mabu egg incubation time")?,
    }))
}

fn parse_pet(value: &str) -> Result<Option<PetSnapshot>, PersistenceError> {
    let parts = parse_json_string_array(value)?;
    if parts.is_empty() {
        return Ok(None);
    }
    if parts.len() != 4 {
        return Err(invalid("legacy pet must have 0 or 4 sections"));
    }

    let info = parse_mixed_array(&parts[0])?;
    if info.len() != 6 {
        return Err(invalid("legacy pet info must have 6 fields"));
    }
    let point = parse_integer_array(&parts[1])?;
    if point.len() != 12 {
        return Err(invalid("legacy pet points must have 12 fields"));
    }
    let (equipment, mut equipment_slot_created_at_ms) = parse_items(&parts[2])?;
    let max_pet_equipment_slot = equipment
        .iter()
        .map(|item| usize::from(item.slot))
        .max()
        .map_or(0, |max| max + 1);
    let pet_equipment_capacity = max_pet_equipment_slot
        .max(equipment_slot_created_at_ms.len())
        .max(6);
    equipment_slot_created_at_ms.resize(pet_equipment_capacity, 0);
    let pet = PetSnapshot {
        type_pet: parse(&info[0], "pet type")?,
        gender: parse(&info[1], "pet gender")?,
        name: info[2].clone(),
        fusion_type: parse(&info[3], "pet fusion type")?,
        fusion_remaining_ms: parse(&info[4], "pet fusion remaining")?,
        status: parse(&info[5], "pet status")?,
        limit_power: narrow(point[0], "pet limit power")?,
        power: point[1],
        potential: point[2],
        stamina: narrow(point[3], "pet stamina")?,
        max_stamina: narrow(point[4], "pet max stamina")?,
        base_hp: point[5],
        base_mp: point[6],
        base_damage: point[7],
        base_defense: point[8],
        base_critical: narrow(point[9], "pet base critical")?,
        point_state: nro_domain::PointCalculationState::default(),
        hp: point[10],
        mp: point[11],
        equipment,
        equipment_capacity: pet_equipment_capacity,
        equipment_slot_created_at_ms,
        skills: parse_skills(&parts[3])?,
    };
    pet.validate().map_err(|error| invalid(error.to_string()))?;
    Ok(Some(pet))
}

fn parse_items(value: &str) -> Result<(Vec<ItemStack>, Vec<u64>), PersistenceError> {
    let encoded_slots = parse_json_string_array(value)?;
    let mut items = Vec::new();
    let mut slot_created_at_ms = Vec::with_capacity(encoded_slots.len());
    for (slot, encoded) in encoded_slots.iter().enumerate() {
        let fields = parse_mixed_array(encoded)?;
        if fields.len() != 4 {
            return Err(invalid("legacy item must have 4 fields"));
        }
        let template_id: i16 = parse(&fields[0], "item template id")?;
        let quantity: i64 = parse(&fields[1], "item quantity")?;
        let created_at_ms: u64 = parse(&fields[3], "item create time")?;
        slot_created_at_ms.push(created_at_ms);
        if template_id < 0 {
            continue;
        }
        if quantity <= 0 {
            return Err(invalid("non-empty legacy item has invalid quantity"));
        }
        let mut options = parse_json_string_array(&fields[2])?
            .into_iter()
            .map(|encoded_option| {
                let values = parse_integer_array(&encoded_option)?;
                if values.len() != 2 {
                    return Err(invalid("legacy item option must have 2 fields"));
                }
                Ok(ItemOption {
                    option_id: narrow(values[0], "item option id")?,
                    param: narrow(values[1], "item option param")?,
                })
            })
            .collect::<Result<Vec<_>, PersistenceError>>()?;
        cap_equipment_star_options(&mut options);
        items.push(ItemStack {
            slot: u16::try_from(slot).map_err(|_| invalid("item slot is out of range"))?,
            template_id: ItemTemplateId(template_id),
            quantity,
            options,
            created_at_ms,
        });
    }
    Ok((items, slot_created_at_ms))
}

fn parse_mixed_array(value: &str) -> Result<Vec<String>, PersistenceError> {
    let bytes = value.as_bytes();
    let mut cursor = 0;
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'[') {
        return Err(invalid("legacy mixed array must start with '['"));
    }
    cursor += 1;
    let mut values = Vec::new();
    loop {
        while bytes
            .get(cursor)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',')
        {
            cursor += 1;
        }
        if bytes.get(cursor) == Some(&b']') {
            return Ok(values);
        }
        if bytes.get(cursor) == Some(&b'\"') {
            values.push(parse_quoted_string(bytes, &mut cursor)?);
        } else {
            let start = cursor;
            while bytes
                .get(cursor)
                .is_some_and(|byte| *byte != b',' && *byte != b']')
            {
                cursor += 1;
            }
            let atom = value[start..cursor].trim();
            if atom.is_empty() {
                return Err(invalid("empty legacy array value"));
            }
            values.push(atom.to_owned());
        }
    }
}

fn parse_json_string_array(value: &str) -> Result<Vec<String>, PersistenceError> {
    let bytes = value.as_bytes();
    let mut cursor = 0;
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'[') {
        return Err(invalid("legacy string array must start with '['"));
    }
    cursor += 1;
    let mut values = Vec::new();
    loop {
        while bytes
            .get(cursor)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',')
        {
            cursor += 1;
        }
        if bytes.get(cursor) == Some(&b']') {
            return Ok(values);
        }
        if bytes.get(cursor) != Some(&b'\"') {
            return Err(invalid("legacy string array contains a non-string value"));
        }
        values.push(parse_quoted_string(bytes, &mut cursor)?);
    }
}

fn parse_quoted_string(bytes: &[u8], cursor: &mut usize) -> Result<String, PersistenceError> {
    if bytes.get(*cursor) != Some(&b'\"') {
        return Err(invalid("legacy string does not start with a quote"));
    }
    *cursor += 1;
    let mut decoded = Vec::new();
    let mut closed = false;
    while let Some(&byte) = bytes.get(*cursor) {
        *cursor += 1;
        match byte {
            b'\"' => {
                closed = true;
                break;
            }
            b'\\' => {
                let escaped = *bytes
                    .get(*cursor)
                    .ok_or_else(|| invalid("truncated JSON escape"))?;
                *cursor += 1;
                decoded.push(match escaped {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'\"' => b'\"',
                    b'\\' => b'\\',
                    _ => return Err(invalid("unsupported JSON escape")),
                });
            }
            other => decoded.push(other),
        }
    }
    if !closed {
        return Err(invalid("unterminated legacy string"));
    }
    String::from_utf8(decoded).map_err(|_| invalid("legacy string is not UTF-8"))
}

fn encode_json_string_array(values: &[String]) -> String {
    let encoded: Vec<_> = values
        .iter()
        .map(|value| format!("\"{}\"", escape_json_string(value)))
        .collect();
    format!("[{}]", encoded.join(","))
}

pub(crate) fn escape_json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\u{0008}' => escaped.push_str("\\b"),
            '\u{000c}' => escaped.push_str("\\f"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character < '\u{0020}' => {
                write!(escaped, "\\u{:04x}", u32::from(character))
                    .expect("writing to String cannot fail");
            }
            character => escaped.push(character),
        }
    }
    escaped
}

fn decode_hex(value: &str) -> Result<String, PersistenceError> {
    let unescaped = value.trim().replace("\\\"", "\"").replace("\\\\", "\\");
    let trimmed = unescaped.as_str();
    if trimmed.starts_with('[') || trimmed.starts_with('{') || trimmed == "null" {
        return Ok(trimmed.to_string());
    }
    if !trimmed.len().is_multiple_of(2) {
        return Err(invalid("hex field has odd length"));
    }
    let mut bytes = Vec::with_capacity(trimmed.len() / 2);
    for pair in trimmed.as_bytes().chunks_exact(2) {
        let text = std::str::from_utf8(pair).map_err(|_| invalid("hex field is not ASCII"))?;
        bytes.push(u8::from_str_radix(text, 16).map_err(|_| invalid("invalid hex field"))?);
    }
    String::from_utf8(bytes).map_err(|_| invalid("hex field is not UTF-8"))
}

fn parse<T>(value: &str, field: &str) -> Result<T, PersistenceError>
where
    T: std::str::FromStr,
{
    let clean = value.trim().trim_matches('\'').trim_matches('"').trim();
    clean
        .parse()
        .map_err(|_| invalid(format!("invalid {field} value")))
}

fn parse_bool(value: &str, field: &str) -> Result<bool, PersistenceError> {
    let clean = value.trim().trim_matches('\'').trim_matches('"').trim();
    match clean {
        "0" | "false" | "FALSE" => Ok(false),
        "1" | "true" | "TRUE" => Ok(true),
        _ => Err(invalid(format!("invalid {field} value"))),
    }
}

fn parse_legacy_bool(value: &str, field: &str) -> Result<bool, PersistenceError> {
    match value {
        "0" | "false" => Ok(false),
        "1" | "true" => Ok(true),
        _ => Err(invalid(format!("invalid {field} value"))),
    }
}

fn at(values: &[i64], index: usize, field: &str) -> Result<i64, PersistenceError> {
    values
        .get(index)
        .copied()
        .ok_or_else(|| invalid(format!("missing {field}")))
}

fn narrow<T>(value: i64, field: &str) -> Result<T, PersistenceError>
where
    T: TryFrom<i64>,
{
    T::try_from(value).map_err(|_| invalid(format!("{field} is out of range")))
}

fn invalid(reason: impl Into<String>) -> PersistenceError {
    PersistenceError::InvalidData(reason.into())
}

fn unix_time_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

pub fn decode_player_dump_row(
    fields: &[String],
    now_ms: u64,
) -> Result<PlayerSnapshot, PersistenceError> {
    if let Some(snapshot) = decode_short_dump_row(fields, now_ms)? {
        return Ok(snapshot);
    }
    let name = fields[2]
        .trim()
        .trim_matches('\'')
        .trim_matches('"')
        .to_string();
    let head = parse::<i16>(&fields[3], "player.head")?;
    let gender = Gender::try_from(
        i8::try_from(parse::<u8>(&fields[4], "player.gender")?).unwrap_or_default(),
    )
    .unwrap_or(Gender::Earth);
    let has_tennis_spaceship = parse_bool(&fields[5], "player.have_tennis_space_ship")?;
    let clan_id = parse::<i32>(&fields[6], "player.clan_id")?;
    let DumpCoreArrays {
        inventory,
        location,
        points,
    } = parse_dump_core_arrays(fields)?;
    let (equipment, equipment_capacity, equipment_slot_created_at_ms) =
        parse_dump_items(&fields[11], 13)?;
    let (items, inventory_capacity, slot_created_at_ms) = parse_dump_items(&fields[12], 20)?;
    let (box_items, box_capacity, box_slot_created_at_ms) = parse_dump_items(&fields[13], 20)?;
    let (map_id, zone_id, position) = dump_location(&location);
    let (hp, maximum_health, mp, maximum_energy) = dump_vitals(&points);

    let extended = parse_dump_extended_state(fields, now_ms)?;
    let account_protection_enabled = fields
        .get(32)
        .map_or(Ok(false), |value| decode_account_protection_enabled(value))?;

    let limit_power = i8::try_from(*points.first().unwrap_or(&0)).unwrap_or(0);
    let power = *points.get(1).unwrap_or(&0);
    let potential = *points.get(2).unwrap_or(&0);
    let stamina = i16::try_from(*points.get(3).unwrap_or(&1000)).unwrap_or(1000);
    let max_stamina = i16::try_from(*points.get(4).unwrap_or(&1000)).unwrap_or(1000);
    let base_health = *points.get(5).unwrap_or(&1);
    let base_energy = *points.get(6).unwrap_or(&1);
    let base_damage = *points.get(7).unwrap_or(&0);
    let base_defense = *points.get(8).unwrap_or(&0);
    let base_critical = i32::try_from(*points.get(9).unwrap_or(&0)).unwrap_or(0);
    let activity_points = *points.get(10).unwrap_or(&0);
    Ok(PlayerSnapshot {
        id: PlayerId(i64::from(parse::<i32>(&fields[0], "player.id")?)),
        account_id: AccountId(i64::from(parse::<i32>(&fields[1], "player.account_id")?)),
        clan_id: (clan_id >= 0).then_some(ClanId(i64::from(clan_id))),
        name,
        gender,
        head,
        has_tennis_spaceship,
        account_protection_enabled,
        rebirth_count: decode_rebirth_count(&points)?,
        magic_tree: extended.magic_tree,
        charms: extended.charms,
        intrinsic: extended.intrinsic,
        fusion_points: decode_fusion_points(fields, 60)?,
        item_time: extended.item_time,
        map_id,
        zone_id,
        position,
        hp,
        max_hp: maximum_health,
        mp,
        max_mp: maximum_energy,
        limit_power,
        power,
        potential,
        stamina,
        max_stamina,
        base_hp: base_health,
        base_mp: base_energy,
        base_damage,
        base_defense,
        base_critical,
        point_state: nro_domain::PointCalculationState::default(),
        activity_points,
        gold: *inventory.first().unwrap_or(&0),
        gems: *inventory.get(1).unwrap_or(&0),
        ruby: *inventory.get(2).unwrap_or(&0),
        coupon: 0,
        event_currency: 0,
        event_points: EventPointState {
            boss_hunt: fields
                .get(56)
                .map_or(Ok(0), |value| parse(value, "player.event_point_boss"))?,
            fireworks: fields
                .get(65)
                .map_or(Ok(0), |value| parse(value, "player.phaobong"))?,
            lucky_money: fields
                .get(66)
                .map_or(Ok(0), |value| parse(value, "player.lixi"))?,
        },
        black_ball_rewards: extended.black_ball_rewards,
        used_gift_codes: Vec::new(),
        radar_cards: Vec::new(),
        friends: extended.friends,
        enemies: extended.enemies,
        equipment,
        equipment_capacity,
        equipment_slot_created_at_ms,
        inventory: items,
        inventory_capacity,
        inventory_slot_created_at_ms: slot_created_at_ms,
        box_items,
        box_capacity,
        box_slot_created_at_ms,
        main_task: extended.task,
        mabu_egg: extended.mabu_egg,
        pet: extended.pet,
        skills: extended.skills,
        skill_shortcuts: extended.skill_shortcuts,
        selected_skill: None,
        version: 0,
    })
}

struct DumpExtendedState {
    magic_tree: MagicTreeState,
    charms: CharmState,
    intrinsic: IntrinsicState,
    item_time: ItemTimeState,
    task: MainTaskProgress,
    mabu_egg: Option<MabuEggState>,
    pet: Option<PetSnapshot>,
    skills: Vec<LearnedSkill>,
    skill_shortcuts: [i8; 10],
    friends: Vec<SocialContact>,
    enemies: Vec<SocialContact>,
    black_ball_rewards: BlackBallRewardState,
}

fn parse_dump_extended_state(
    fields: &[String],
    now_ms: u64,
) -> Result<DumpExtendedState, PersistenceError> {
    Ok(DumpExtendedState {
        magic_tree: parse_magic_tree(&fields[10])?,
        friends: decode_social_contacts(&fields[17])?,
        enemies: decode_social_contacts(&fields[18])?,
        intrinsic: parse_intrinsic(&fields[19])?,
        item_time: parse_item_time(&fields[20], now_ms)?,
        task: parse_main_task(&fields[21])?,
        mabu_egg: parse_mabu_egg(&fields[22])?,
        charms: parse_charms(&fields[23])?,
        skills: parse_skills(&fields[24])?,
        skill_shortcuts: parse_skill_shortcuts(&fields[25])?,
        pet: parse_pet(&fields[26])?,
        black_ball_rewards: fields
            .get(27)
            .map_or(Ok(BlackBallRewardState::default()), |value| {
                parse_black_ball_rewards(value)
            })?,
    })
}

fn decode_short_dump_row(
    fields: &[String],
    now_ms: u64,
) -> Result<Option<PlayerSnapshot>, PersistenceError> {
    let current_projection = matches!(fields.len(), 27..=33)
        && fields
            .get(14)
            .is_some_and(|flag| matches!(flag.trim(), "0" | "1" | "true" | "false"));
    if fields.len() < 27 || current_projection {
        return decode_player_row_at(fields, now_ms).map(Some);
    }
    Ok(None)
}

struct DumpCoreArrays {
    inventory: Vec<i64>,
    location: Vec<i64>,
    points: Vec<i64>,
}

fn parse_dump_core_arrays(fields: &[String]) -> Result<DumpCoreArrays, PersistenceError> {
    // Dump parsing already removed the MySQL escape layer; decoding it again
    // would corrupt nested Java JSON strings.
    Ok(DumpCoreArrays {
        inventory: parse_integer_array(&fields[7])?,
        location: parse_integer_array(&fields[8])?,
        points: parse_integer_array(&fields[9])?,
    })
}

fn parse_dump_items(
    value: &str,
    minimum_capacity: usize,
) -> Result<(Vec<ItemStack>, usize, Vec<u64>), PersistenceError> {
    let (items, mut slot_times) = parse_items(value)?;
    let capacity = normalize_slot_times(&items, &mut slot_times, minimum_capacity);
    Ok((items, capacity, slot_times))
}

fn dump_location(location: &[i64]) -> (MapId, ZoneId, Position) {
    if location.len() == 3 {
        return (
            MapId(i16::try_from(location[0]).unwrap_or(0)),
            ZoneId(0),
            Position {
                x: i16::try_from(location[1]).unwrap_or(0),
                y: i16::try_from(location[2]).unwrap_or(0),
            },
        );
    }
    (
        MapId(i16::try_from(*location.first().unwrap_or(&0)).unwrap_or(0)),
        ZoneId(i16::try_from(*location.get(1).unwrap_or(&0)).unwrap_or(0)),
        Position {
            x: i16::try_from(*location.get(2).unwrap_or(&0)).unwrap_or(0),
            y: i16::try_from(*location.get(3).unwrap_or(&0)).unwrap_or(0),
        },
    )
}

fn dump_vitals(points: &[i64]) -> (i64, i64, i64, i64) {
    let base_health = *points.get(5).unwrap_or(&1);
    let base_energy = *points.get(6).unwrap_or(&1);
    let hp = *points.get(11).unwrap_or(&base_health);
    let mp = *points.get(12).unwrap_or(&base_energy);
    (
        hp,
        base_health.max(hp).max(1),
        mp,
        base_energy.max(mp).max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_stack_limit_9999_survives_legacy_storage_round_trip() {
        let items = vec![ItemStack {
            slot: 0,
            template_id: ItemTemplateId(194),
            quantity: 9_999,
            options: Vec::new(),
            created_at_ms: 123,
        }];
        let encoded = encode_item_slots(&items, &[123]);
        let (decoded, times) = parse_items(&encoded).unwrap();
        assert_eq!(decoded, items);
        assert_eq!(times, [123]);
    }
    use crate::{NewPlayer, new_player_snapshot};
    use std::fmt::Write;

    #[test]
    fn signed_charm_deadlines_preserve_json_and_sql_projection() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1_899),
                name: "charmsql99".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(899),
        );
        for deadline in [i64::MIN, -1, 0, 1, 1_800_000_000_000, i64::MAX] {
            player.charms = CharmState {
                wisdom_until_ms: deadline,
                strength_until_ms: deadline,
                armor_until_ms: deadline,
                heroic_until_ms: deadline,
                immortality_until_ms: deadline,
                endurance_until_ms: deadline,
                attraction_until_ms: deadline,
                disciple_until_ms: deadline,
                wisdom_x3_until_ms: deadline,
                wisdom_x4_until_ms: deadline,
                aura_until_ms: deadline,
            };
            assert_eq!(
                parse_charms(&encode_charms(&player)).unwrap(),
                player.charms
            );
            let row = vec![
                player.id.0.to_string(),
                player.account_id.0.to_string(),
                hex(&player.name),
                (player.gender as i8).to_string(),
                player.head.to_string(),
                hex(&encode_inventory(&player)),
                hex(&encode_location(&player)),
                hex(&encode_points(&player)),
                hex(&encode_items_body(&player)),
                hex(&encode_items_bag(&player)),
                hex(&encode_items_box(&player)),
                hex(&encode_main_task(&player)),
                hex(&encode_skills(&player)),
                hex(&encode_mabu_egg(&player)),
                "0".to_owned(),
                "0".to_owned(),
                hex(&encode_magic_tree(&player)),
                hex(&encode_charms(&player)),
                hex(&encode_pet(&player)),
                hex(&encode_intrinsic(&player)),
                hex(&encode_item_time_at(&player, 0)),
                hex(&encode_skill_shortcuts(&player)),
                "-1".to_owned(),
                "0".to_owned(),
                "0".to_owned(),
                hex("[]"),
                hex("[]"),
                hex("[]"),
                hex("[]"),
                "0".to_owned(),
            ];
            assert_eq!(decode_player_row_at(&row, 0).unwrap().charms, player.charms);
            assert_eq!(
                decode_player_dump_row(&row, 0).unwrap().charms,
                player.charms
            );
        }
    }

    #[test]
    fn black_ball_rewards_round_trip_legacy_data_black_ball() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1),
                name: "BlackBall".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(1),
        );
        player.black_ball_rewards = BlackBallRewardState {
            expires_at_ms: [11, 22, 33, 44, 55, 66, 77],
            last_claimed_at_ms: [1, 2, 3, 4, 5, 6, 7],
            quantities: [7, 6, 5, 4, 3, 2, 1],
        };

        let encoded = encode_black_ball_rewards(&player);
        assert_eq!(
            parse_black_ball_rewards(&encoded).unwrap(),
            player.black_ball_rewards
        );
        assert_eq!(
            parse_black_ball_rewards("[]").unwrap(),
            BlackBallRewardState::default()
        );
    }

    #[test]
    fn decodes_legacy_projection_and_round_trips_owned_arrays() {
        let items_body = r#"["[2,1,\"[\\\"[47,3]\\\"]\",100]","[8,1,\"[\\\"[6,20]\\\"]\",101]"]"#;
        let items_bag = r#"["[194,1,\"[\\\"[30,1]\\\"]\",123]","[-1,0,\"[]\",456]"]"#;
        let items_box = r#"["[12,1,\"[\\\"[14,1]\\\"]\",789]","[-1,0,\"[]\",790]"]"#;
        let pet_body = r#"["[9,1,\"[\\\"[47,2]\\\"]\",55]","[-1,0,\"[]\",56]"]"#;
        let pet_skills = r#"["[4,1,12345,2]"]"#;
        let pet = encode_json_string_array(&[
            "[1,2,\"Disciple\",0,1234,1]".to_owned(),
            "[1,5000,6000,1000,1000,100,120,20,3,4,50,60]".to_owned(),
            pet_body.to_owned(),
            pet_skills.to_owned(),
        ]);
        let mut row = vec![
            "45".to_owned(),
            "691".to_owned(),
            "62726F6C79".to_owned(),
            "2".to_owned(),
            "29".to_owned(),
            "5B3130302C322C332C342C355D".to_owned(),
            "5B302C3436352C3333365D".to_owned(),
            "5B302C313030302C323030302C313030302C313030302C313530302C3230302C3230332C302C302C302C313430302C3139305D".to_owned(),
            hex(items_body),
            hex(items_bag),
            hex(items_box),
            hex("[3,1,0,1234]"),
            "5B225B342C312C302C305D225D".to_owned(),
            hex("[1000,86400000]"),
            "1".to_owned(),
            "7".to_owned(),
            hex("[7,12,1,111,222]"),
            hex("[1,2,3,4,5,6,7,8,9,10]"),
            hex(&pet),
        ];
        row.push(hex("[24,15,2,3,true,25,5000,123456]"));
        let mut item_time = [0_i64; 33];
        item_time[19] = 120_000;
        item_time[25] = 60_000;
        item_time[26] = 180_000;
        append_projection_tail(&mut row, &item_time, 77);
        row.push("13".to_owned());
        row.push("17".to_owned());
        let friends = vec![SocialContact {
            id: PlayerId(46),
            name: "Bulma \"Brief\" \\ VIP".to_owned(),
            head: 101,
            body: 102,
            leg: 103,
            bag: 4,
            power: 4_567_890,
        }];
        let enemies = vec![SocialContact {
            id: PlayerId(47),
            name: "Tấm 😀".to_owned(),
            head: -1,
            body: 12,
            leg: 13,
            bag: -1,
            power: 9_876_543_210,
        }];
        row.push(hex(&encode_social_contacts(&friends)));
        row.push(hex(&encode_social_contacts(&enemies)));
        assert!(decode_player_row_at(&row[..26], 1_000).is_err());
        row.push(hex("[123456,true,1743934405466]"));
        let player = decode_player_row_at(&row, 1_000).unwrap();
        assert_loaded_projection(&player, &row);
        assert_eq!(decode_player_dump_row(&row, 1_000).unwrap(), player);
        assert_eq!(player.friends, friends);
        assert_eq!(player.enemies, enemies);
        assert!(player.account_protection_enabled);
        assert_eq!(
            decode_social_contacts(&encode_social_contacts(&player.friends)).unwrap(),
            player.friends
        );
        assert_eq!(
            decode_social_contacts(&encode_social_contacts(&player.enemies)).unwrap(),
            player.enemies
        );
    }

    fn assert_loaded_projection(player: &PlayerSnapshot, row: &[String]) {
        assert_eq!(player.name, "broly");
        assert_eq!(player.clan_id, Some(ClanId(77)));
        assert_eq!(player.head, 29);
        assert!(player.has_tennis_spaceship);
        assert_eq!(
            player.magic_tree,
            MagicTreeState {
                level: 7,
                current_peas: 12,
                is_upgrading: true,
                last_harvest_at_ms: 111,
                last_upgrade_at_ms: 222,
            }
        );
        assert_eq!(player.position, Position { x: 465, y: 336 });
        assert_eq!(player.version, 7);
        assert_eq!(player.skills[0].template_id, SkillTemplateId(4));
        assert_eq!(player.equipment[0].template_id, ItemTemplateId(2));
        assert_eq!(player.equipment[1].template_id, ItemTemplateId(8));
        assert_eq!(player.equipment_capacity, 13);
        assert_eq!(player.equipment_slot_created_at_ms[..2], [100, 101]);
        assert_eq!(player.equipment_slot_created_at_ms.len(), 13);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(194));
        assert_eq!(player.inventory_capacity, 20);
        assert_eq!(player.box_items[0].template_id, ItemTemplateId(12));
        assert_eq!(player.box_capacity, 20);
        assert_eq!(player.box_slot_created_at_ms[..2], [789, 790]);
        assert_eq!(player.box_slot_created_at_ms.len(), 20);
        assert_eq!(player.main_task.java_code(), Some(6_146));
        assert_eq!(player.intrinsic.id, 24);
        assert_eq!(player.intrinsic.progression_bonus_percent(), 0);
        assert_eq!(player.intrinsic.technique, TechniqueState::default());
        assert!(player.item_time.demon_tail_active(60_999));
        assert!(!player.item_time.disciple_double_active(61_000));
        assert!(player.item_time.mask_active(61_000));
        let encoded_intrinsic = encode_intrinsic(player);
        assert_eq!(parse_mixed_array(&encoded_intrinsic).unwrap().len(), 62);
        assert_eq!(
            parse_intrinsic(&encoded_intrinsic).unwrap(),
            player.intrinsic
        );
        let mut technique_player = player.clone();
        technique_player.intrinsic.technique.core = TechniqueCore::Truth;
        technique_player.intrinsic.technique.fragments[2].reroll_count = 11;
        technique_player.intrinsic.technique.fragments[2].affixes[1] = FragmentAffix {
            stat: FragmentStat::DamageReductionPercent,
            value: 7,
            quality: FragmentQuality::Orange,
            locked: true,
        };
        let encoded_technique = encode_intrinsic(&technique_player);
        assert_eq!(
            parse_intrinsic(&encoded_technique).unwrap(),
            technique_player.intrinsic
        );
        assert_eq!(
            encode_item_time_at(player, 1_000),
            decode_hex(&row[20]).unwrap()
        );
        let loaded_pet = player.pet.as_ref().unwrap();
        assert_eq!(loaded_pet.name, "Disciple");
        assert_eq!(loaded_pet.power, 5_000);
        assert_eq!(loaded_pet.equipment_capacity, 6);
        assert_eq!(loaded_pet.equipment[0].template_id, ItemTemplateId(9));
        assert_eq!(loaded_pet.skills[0].template_id, SkillTemplateId(4));
        assert_eq!(loaded_pet.skills[0].last_used_at_ms, 12_345);
        assert_eq!(encode_main_task(player), "[3,1,0,1234]");
        assert_eq!(encode_magic_tree(player), "[7,12,1,111,222]");
        assert_eq!(encode_charms(player), "[1,2,3,4,5,6,7,8,9,10]");
        assert_eq!(encode_mabu_egg(player), "[1000,86400000]");
        assert_eq!(encode_inventory(player), "[100,2,3,4,5]");
        assert_eq!(encode_location(player), "[0,465,336]");
        assert_eq!(
            encode_points(player),
            "[0,1000,2000,1000,1000,1500,200,203,0,0,0,1400,190]"
        );
        assert_eq!(encode_skills(player), "[\"[4,1,0,0]\"]");
        assert_eq!(
            parse_items(&encode_items_body(player)).unwrap().0,
            player.equipment
        );
        assert_eq!(
            parse_items(&encode_items_bag(player)).unwrap().0,
            player.inventory
        );
        assert_eq!(
            parse_items(&encode_items_box(player)).unwrap().0,
            player.box_items
        );
        assert_eq!(
            parse_pet(&encode_pet(player)).unwrap().unwrap().equipment,
            loaded_pet.equipment
        );
    }

    #[test]
    fn decodes_event_points_from_existing_mariadb_columns() {
        let item_time = (0..33).map(|_| "0").collect::<Vec<_>>().join(",");
        let row = vec![
            "1".to_owned(),
            "2".to_owned(),
            hex("tester"),
            "0".to_owned(),
            "0".to_owned(),
            hex("[0,0,0,0,0]"),
            hex("[0,0,0]"),
            hex("[0,1000,0,1000,1000,100,100,10,0,0,0,100,100]"),
            hex("[]"),
            hex("[]"),
            hex("[]"),
            hex("[21,0,0]"),
            hex("[]"),
            hex("[]"),
            "0".to_owned(),
            "4".to_owned(),
            hex("[1,5,0,0,0]"),
            hex("[0,0,0,0,0,0,0,0,0,0]"),
            hex("[]"),
            hex("[]"),
            hex(&format!("[{item_time}]")),
            hex("[-1,-1,-1,-1,-1,-1,-1,-1,-1,-1]"),
            "77".to_owned(),
            "13".to_owned(),
            "17".to_owned(),
        ];

        let player = decode_player_row_at(&row, 1_000).unwrap();
        assert_eq!(player.clan_id, Some(ClanId(77)));
        assert_eq!(
            (
                player.event_points.fireworks,
                player.event_points.lucky_money
            ),
            (13, 17)
        );
    }

    #[test]
    fn boss_hunt_sql_projection_preserves_the_named_counter_and_old_wallet() {
        let mut player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1_847),
                name: "bhmsql847".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(847),
        );
        player.event_currency = 400;
        for point in [i32::MIN, -1, 0, 40, i32::MAX] {
            let row = vec![
                player.id.0.to_string(),
                player.account_id.0.to_string(),
                hex(&player.name),
                (player.gender as i8).to_string(),
                player.head.to_string(),
                hex(&encode_inventory(&player)),
                hex(&encode_location(&player)),
                hex(&encode_points(&player)),
                hex(&encode_items_body(&player)),
                hex(&encode_items_bag(&player)),
                hex(&encode_items_box(&player)),
                hex(&encode_main_task(&player)),
                hex(&encode_skills(&player)),
                hex(&encode_mabu_egg(&player)),
                "0".to_owned(),
                "0".to_owned(),
                hex(&encode_magic_tree(&player)),
                hex(&encode_charms(&player)),
                hex(&encode_pet(&player)),
                hex(&encode_intrinsic(&player)),
                hex(&encode_item_time_at(&player, 0)),
                hex(&encode_skill_shortcuts(&player)),
                "-1".to_owned(),
                "909".to_owned(),
                "1010".to_owned(),
                hex("[]"),
                hex("[]"),
                hex("[]"),
                hex("[]"),
                point.to_string(),
            ];
            let decoded = decode_player_row_at(&row, 0).unwrap();
            assert_eq!(decoded.event_points.boss_hunt, point);
            assert_eq!(decoded.event_currency, 400);
            assert_eq!(
                (
                    decoded.event_points.fireworks,
                    decoded.event_points.lucky_money
                ),
                (909, 1010)
            );
            assert_eq!(decode_player_dump_row(&row, 0).unwrap(), decoded);
            let historical = decode_player_row_at(&row[..29], 0).unwrap();
            assert_eq!(historical.event_points.boss_hunt, 0);
            assert_eq!(historical.event_currency, 400);
            let mut dump = vec!["0".to_owned(); 67];
            for (index, value) in [
                (0, player.id.0.to_string()),
                (1, player.account_id.0.to_string()),
                (2, player.name.clone()),
                (3, player.head.to_string()),
                (4, (player.gender as i8).to_string()),
                (5, "0".to_owned()),
                (6, "-1".to_owned()),
                (7, "[123,456,789]".to_owned()),
                (8, encode_location(&player)),
                (9, encode_points(&player)),
                (10, encode_magic_tree(&player)),
                (11, encode_items_body(&player)),
                (12, encode_items_bag(&player)),
                (13, encode_items_box(&player)),
                (17, "[]".to_owned()),
                (18, "[]".to_owned()),
                (19, encode_intrinsic(&player)),
                (20, encode_item_time_at(&player, 0)),
                (21, encode_main_task(&player)),
                (22, encode_mabu_egg(&player)),
                (23, encode_charms(&player)),
                (24, encode_skills(&player)),
                (25, encode_skill_shortcuts(&player)),
                (26, encode_pet(&player)),
                (27, "[]".to_owned()),
                (32, "[]".to_owned()),
                (56, point.to_string()),
                (65, "909".to_owned()),
                (66, "1010".to_owned()),
            ] {
                dump[index] = value;
            }
            let imported = decode_player_dump_row(&dump, 0).unwrap();
            assert_eq!(
                imported.event_points,
                EventPointState {
                    boss_hunt: point,
                    fireworks: 909,
                    lucky_money: 1010
                }
            );
            assert_eq!(
                (
                    imported.gold,
                    imported.gems,
                    imported.ruby,
                    imported.event_currency
                ),
                (123, 456, 789, 0)
            );
            for invalid in ["2147483648", "-2147483649", "broken"] {
                let mut changed = row.clone();
                changed[29] = invalid.to_owned();
                assert!(decode_player_row_at(&changed, 0).is_err());
                let mut changed = dump.clone();
                changed[56] = invalid.to_owned();
                assert!(decode_player_dump_row(&changed, 0).is_err());
            }
        }
    }

    #[test]
    fn fusion_points_sql_and_dump_preserve_signed_java_columns_and_reject_partial_rows() {
        let player = new_player_snapshot(
            &NewPlayer {
                account_id: AccountId(1_906),
                name: "FusionSql".to_owned(),
                gender: Gender::Earth,
                head: 0,
            },
            PlayerId(906),
        );
        for value in [i32::MIN, -53, 0, 13, i32::MAX] {
            let coefficients = nro_domain::FusionPointBonuses {
                hp: value,
                mp: value.wrapping_neg(),
                damage: value.wrapping_add(1),
            };
            let mut row = vec![
                player.id.0.to_string(),
                player.account_id.0.to_string(),
                hex(&player.name),
                (player.gender as i8).to_string(),
                player.head.to_string(),
                hex(&encode_inventory(&player)),
                hex(&encode_location(&player)),
                hex(&encode_points(&player)),
                hex(&encode_items_body(&player)),
                hex(&encode_items_bag(&player)),
                hex(&encode_items_box(&player)),
                hex(&encode_main_task(&player)),
                hex(&encode_skills(&player)),
                hex(&encode_mabu_egg(&player)),
                "0".to_owned(),
                "0".to_owned(),
                hex(&encode_magic_tree(&player)),
                hex(&encode_charms(&player)),
                hex(&encode_pet(&player)),
                hex(&encode_intrinsic(&player)),
                hex(&encode_item_time_at(&player, 0)),
                hex(&encode_skill_shortcuts(&player)),
                "-1".to_owned(),
                "0".to_owned(),
                "0".to_owned(),
                hex("[]"),
                hex("[]"),
                hex("[]"),
                hex("[]"),
                "0".to_owned(),
                coefficients.hp.to_string(),
                coefficients.mp.to_string(),
                coefficients.damage.to_string(),
            ];
            let decoded = decode_player_row_at(&row, 0).unwrap();
            assert_eq!(decoded.fusion_points, coefficients);
            assert_eq!(decode_player_dump_row(&row, 0).unwrap(), decoded);
            assert_eq!(
                decode_player_row_at(&row[..30], 0).unwrap().fusion_points,
                nro_domain::FusionPointBonuses::default()
            );
            for length in [31, 32] {
                assert!(decode_player_row_at(&row[..length], 0).is_err());
                assert!(decode_player_dump_row(&row[..length], 0).is_err());
            }
            let mut dump = vec!["0".to_owned(); 67];
            for (index, entry) in [
                (0, player.id.0.to_string()),
                (1, player.account_id.0.to_string()),
                (2, player.name.clone()),
                (3, player.head.to_string()),
                (4, (player.gender as i8).to_string()),
                (5, "0".to_owned()),
                (6, "-1".to_owned()),
                (7, encode_inventory(&player)),
                (8, encode_location(&player)),
                (9, encode_points(&player)),
                (10, encode_magic_tree(&player)),
                (11, encode_items_body(&player)),
                (12, encode_items_bag(&player)),
                (13, encode_items_box(&player)),
                (17, "[]".to_owned()),
                (18, "[]".to_owned()),
                (19, encode_intrinsic(&player)),
                (20, encode_item_time_at(&player, 0)),
                (21, encode_main_task(&player)),
                (22, encode_mabu_egg(&player)),
                (23, encode_charms(&player)),
                (24, encode_skills(&player)),
                (25, encode_skill_shortcuts(&player)),
                (26, encode_pet(&player)),
                (27, "[]".to_owned()),
                (32, "[]".to_owned()),
                (60, coefficients.hp.to_string()),
                (61, coefficients.mp.to_string()),
                (62, coefficients.damage.to_string()),
            ] {
                dump[index] = entry;
            }
            assert_eq!(
                decode_player_dump_row(&dump, 0).unwrap().fusion_points,
                coefficients
            );
            for coefficient_index in 0..3 {
                for invalid in ["2147483648", "-2147483649", "broken", "1.5"] {
                    let mut changed = row.clone();
                    changed[30 + coefficient_index] = invalid.to_owned();
                    assert!(decode_player_row_at(&changed, 0).is_err());
                    let mut changed = dump.clone();
                    changed[60 + coefficient_index] = invalid.to_owned();
                    assert!(decode_player_dump_row(&changed, 0).is_err());
                }
            }
            row.truncate(30);
            assert_eq!(
                decode_player_dump_row(&row, 0).unwrap().fusion_points,
                nro_domain::FusionPointBonuses::default()
            );
        }
    }

    #[test]
    fn pet_name_round_trips_json_quotes_and_backslashes() {
        let mut player = decode_player_row(&{
            let pet = encode_json_string_array(&[
                r#"[1,2,"Disciple",0,1234,1]"#.to_owned(),
                "[1,5000,6000,1000,1000,100,120,20,3,4,150,125]".to_owned(),
                "[]".to_owned(),
                "[]".to_owned(),
            ]);
            vec![
                "45".to_owned(),
                "691".to_owned(),
                "62726F6C79".to_owned(),
                "2".to_owned(),
                "29".to_owned(),
                hex("[100,2,3,4,5]"),
                hex("[0,465,336]"),
                hex("[0,1000,2000,1000,1000,1500,200,203,0,0,0,1400,190]"),
                hex("[]"),
                hex("[]"),
                hex("[]"),
                hex("[3,1,0,1234]"),
                hex("[]"),
                hex("[]"),
                "0".to_owned(),
                "0".to_owned(),
                hex("[1,0,0,0,0]"),
                hex("[0,0,0,0,0,0,0,0,0,0]"),
                hex(&pet),
            ]
        })
        .unwrap();
        player.pet.as_mut().unwrap().name = r#"Rong "Chill" \ VIP"#.to_owned();
        player.pet.as_mut().unwrap().status = 3;

        let encoded = encode_pet(&player);
        let decoded = parse_pet(&encoded).unwrap().unwrap();

        assert_eq!(decoded.name, r#"Rong "Chill" \ VIP"#);
        assert_eq!(decoded.status, 3);
        assert_eq!(decoded.hp, 150);
        assert_eq!(decoded.mp, 125);
    }

    #[test]
    fn social_contacts_use_the_legacy_array_of_json_strings_shape() {
        let contacts = vec![
            SocialContact {
                id: PlayerId(45),
                name: "Bulma".to_owned(),
                head: 101,
                body: 102,
                leg: 103,
                bag: 0,
                power: 4_567_890,
            },
            SocialContact {
                id: PlayerId(i64::from(i32::MAX)),
                name: "Trần \"Goku\" \\ VIP\n😀".to_owned(),
                head: i16::MIN,
                body: i16::MAX,
                leg: -1,
                bag: i8::MIN,
                power: i64::MAX,
            },
        ];

        let encoded = encode_social_contacts(&contacts);

        assert_eq!(
            encode_social_contacts(&contacts[..1]),
            r#"["[45,\"Bulma\",101,102,103,0,4567890]"]"#
        );
        assert_eq!(decode_social_contacts(&encoded).unwrap(), contacts);
        assert_eq!(
            decode_social_contacts(r#"["[1,\"T\\u1ea5m \\ud83d\\ude00\",2,3,4,5,6]"]"#).unwrap()[0]
                .name,
            "Tấm 😀"
        );
    }

    #[test]
    fn malformed_social_contacts_fail_closed() {
        for malformed in [
            r#"[[1,"Bad",2,3,4,5,6]]"#,
            r#"["[1,\"Bad\",2,3,4,5]"]"#,
            r#"["[1,\"Bad\",2,3,4,5,6,7]"]"#,
            r#"["[2147483648,\"Bad\",2,3,4,5,6]"]"#,
            r#"["[1,\"Bad\",2,3,4,128,6]"]"#,
            r#"["[1,\"Bad\",2,3,4,5,6]",]"#,
            r#"["[1,\"Bad\",2,3,4,5,6]"] trailing"#,
            r#"["[1,\"Bad\",2,3,4,5,6]" "[2,\"Bad\",2,3,4,5,6]"]"#,
            r#"["[1,\"Bad\\q\",2,3,4,5,6]"]"#,
            r#"["[1,\"Bad \\udc00\",2,3,4,5,6]"]"#,
            "[\u{000b}]",
        ] {
            assert!(
                decode_social_contacts(malformed).is_err(),
                "accepted malformed contacts: {malformed}"
            );
        }
    }

    #[test]
    fn expands_legacy_eleven_and_twelve_slot_bodies_to_thirteen() {
        for original_capacity in [11, 12] {
            let slots = vec!["[-1,0,\"[]\",0]".to_owned(); original_capacity];
            let items_body = encode_json_string_array(&slots);
            let row = vec![
                "45".to_owned(),
                "691".to_owned(),
                "62726F6C79".to_owned(),
                "2".to_owned(),
                "29".to_owned(),
                "5B3130302C322C335D".to_owned(),
                "5B302C3436352C3333365D".to_owned(),
                "5B302C313030302C323030302C313030302C313030302C313530302C3230302C3230332C302C302C302C313430302C3139305D".to_owned(),
                hex(&items_body),
                hex("[]"),
                hex("[]"),
                hex("[21,0,0]"),
                "5B5D".to_owned(),
                hex("[]"),
                "0".to_owned(),
                "7".to_owned(),
                hex("[1,5,0,0,0]"),
                hex("[0,0,0,0,0,0,0,0,0,0]"),
            ];

            let player = decode_player_row(&row).unwrap();
            assert_eq!(player.clan_id, None);
            assert_eq!(player.equipment_capacity, 13);
            assert_eq!(player.equipment_slot_created_at_ms.len(), 13);
            assert!(
                player
                    .equipment_slot_created_at_ms
                    .iter()
                    .all(|value| *value == 0)
            );
        }
    }

    #[test]
    fn decodes_sql_dump_fields_after_mysql_escapes_are_removed() {
        let empty_body = vec!["[-1,0,\"[]\",0]".to_owned(); 13];
        let friends = vec![SocialContact {
            id: PlayerId(46),
            name: "Dump Friend".to_owned(),
            head: 111,
            body: 112,
            leg: 113,
            bag: 5,
            power: 999_888_777,
        }];
        let enemies = vec![SocialContact {
            id: PlayerId(47),
            name: "Dump Enemy".to_owned(),
            head: 211,
            body: 212,
            leg: 213,
            bag: 6,
            power: 777_888_999,
        }];
        let mut fields = vec![
            "45".to_owned(),
            "691".to_owned(),
            "Dump Player".to_owned(),
            "29".to_owned(),
            "1".to_owned(),
            "0".to_owned(),
            "-1".to_owned(),
            "[1494892573,99982500,107777779,0,0]".to_owned(),
            "[0,465,336]".to_owned(),
            "[0,2434075,262975,1000,1000,1500,200,203,0,0,7,3228,421]".to_owned(),
            "[10,0,0,1743937770749,1743937669099]".to_owned(),
            encode_json_string_array(&empty_body),
            encode_json_string_array(&[r#"[194,1,"[\"[30,1]\"]",123]"#.to_owned()]),
            "[]".to_owned(),
            "[]".to_owned(),
            "[]".to_owned(),
            "[]".to_owned(),
            encode_social_contacts(&friends),
            encode_social_contacts(&enemies),
            "[0,0,0,0,false,0,0,0]".to_owned(),
            format!("[{}]", vec!["0"; 33].join(",")),
            "[21,0,0,1743934405466]".to_owned(),
            "[]".to_owned(),
            "[0,0,0,0,0,0,0,0,0,0]".to_owned(),
            r#"["[2,1,1743937897633,0]"]"#.to_owned(),
            "[2,-1,-1,-1,-1,-1,-1,-1,-1,-1]".to_owned(),
            "[]".to_owned(),
        ];
        fields.extend([
            "[]".to_owned(),
            "[]".to_owned(),
            "2025-04-06 10:13:25".to_owned(),
            "2025-04-06 10:13:25".to_owned(),
            "null".to_owned(),
            "[654321,true,1743934405466]".to_owned(),
        ]);

        let player = decode_player_dump_row(&fields, 0).unwrap();
        assert_eq!(player.gold, 1_494_892_573);
        assert_eq!(player.gems, 99_982_500);
        assert_eq!(player.ruby, 107_777_779);
        assert_eq!(player.power, 2_434_075);
        assert_eq!(player.potential, 262_975);
        assert_eq!(player.stamina, 1_000);
        assert_eq!(player.max_stamina, 1_000);
        assert_eq!(player.base_hp, 1_500);
        assert_eq!(player.base_mp, 200);
        assert_eq!(player.hp, 3_228);
        assert_eq!(player.mp, 421);
        assert_eq!(player.activity_points, 7);
        assert_eq!(player.inventory[0].template_id, ItemTemplateId(194));
        assert_eq!(player.inventory[0].options[0].option_id, 30);
        assert_eq!(player.inventory[0].options[0].param, 1);
        assert_eq!(player.equipment_capacity, 13);
        assert_eq!(player.friends, friends);
        assert_eq!(player.enemies, enemies);
        assert!(player.account_protection_enabled);
    }

    #[test]
    fn account_protection_decoder_is_strict_and_accepts_schema_default() {
        assert!(!decode_account_protection_enabled("[]").unwrap());
        assert!(!decode_account_protection_enabled("[0,false,1]").unwrap());
        assert!(decode_account_protection_enabled("[123456, true, 99]").unwrap());
        for invalid in [
            "[123456,1,99]",
            "[123456,true]",
            "[123456,true,-1]",
            "[123456,true,99,0]",
            "[123456,true,99] trailing",
        ] {
            assert!(
                decode_account_protection_enabled(invalid).is_err(),
                "{invalid}"
            );
        }
    }

    fn hex(value: &str) -> String {
        value.as_bytes().iter().fold(
            String::with_capacity(value.len() * 2),
            |mut output, byte| {
                write!(output, "{byte:02X}").unwrap();
                output
            },
        )
    }

    fn append_projection_tail(row: &mut Vec<String>, item_time: &[i64; 33], clan_id: i64) {
        row.push(hex(&format!(
            "[{}]",
            item_time.map(|value| value.to_string()).join(",")
        )));
        row.push(hex("[-1,-1,-1,-1,-1,-1,-1,-1,-1,-1]"));
        row.push(clan_id.to_string());
    }

    #[test]
    fn legacy_item_decode_caps_equipment_stars_at_eight() {
        let encoded = encode_json_string_array(&[
            r#"[1,1,"[\"[107,12]\",\"[102,15]\",\"[50,99]\"]",0]"#.to_owned(),
        ]);

        let items = parse_items(&encoded).unwrap().0;

        assert_eq!(items[0].options[0].param, nro_domain::MAX_EQUIPMENT_STARS);
        assert_eq!(items[0].options[1].param, nro_domain::MAX_EQUIPMENT_STARS);
        assert_eq!(items[0].options[2].param, 99);
    }
}
