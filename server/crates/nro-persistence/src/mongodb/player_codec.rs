use super::helpers::invalid;
use crate::{PersistenceError, new_player_snapshot};
use super::{
    json_cursor::{
        balanced_json_slice, extract_json_bool, extract_json_num, extract_json_str,
        json_array_slice, json_last_object_slice, json_number_or, json_object_slice,
        json_optional_number, json_value_is_null, parse_integer_array, parse_json_string_at,
        parse_json_string_values, parse_technique_values, JsonCursor, OptionalJsonNumber,
    },
    transaction::PLAYERS_FILE,
};
use nro_domain::{
    AccountId, CharmState, ClanId, FragmentAffix, FragmentQuality, FragmentStat, Gender,
    IntrinsicState, ItemTimeState, MabuEggState, PetSnapshot, PlayerId, PlayerSnapshot,
    SkillTemplateId, TechniqueCore, TechniqueFragment, TechniqueState, cap_equipment_star_options,
    equipment_star_param_within_limit,
};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(crate) struct OpaquePlayerField {
    name: String,
    raw_value: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct StoredPlayerDocument {
    snapshot: PlayerSnapshot,
    extras: Vec<OpaquePlayerField>,
}

pub(crate) struct PasswordWorkGuard<'a>(&'a AtomicUsize);

impl Drop for PasswordWorkGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl StagedFile {
    fn new(data_dir: &Path, file_name: &str) -> Self {
        Self {
            destination: data_dir.join(file_name),
            temporary: data_dir.join(format!("{file_name}.tmp")),
            backup: data_dir.join(format!("{file_name}.bak")),
        }
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn read_json_documents(file_path: &Path) -> Result<Vec<String>, PersistenceError> {
    let content = std::fs::read_to_string(file_path)
        .map_err(|error| unavailable(format!("cannot open {}: {error}", file_path.display())))?;
    let trimmed = content.strip_prefix('\u{feff}').unwrap_or(&content).trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut docs = Vec::new();
    let mut current_obj = String::new();
    let mut depth = 0_usize;
    let mut delimiters = Vec::new();
    let mut in_string = false;
    let mut escape = false;
    let mut top_level_array = false;
    let mut array_closed = false;
    let mut array_expects_value = false;
    let mut ndjson_separator_seen = true;

    for ch in trimmed.chars() {
        if escape {
            escape = false;
            if depth > 0 {
                current_obj.push(ch);
            }
            continue;
        }
        if ch == '\\' && in_string {
            escape = true;
            if depth > 0 {
                current_obj.push(ch);
            }
            continue;
        }
        if ch == '"' {
            if depth == 0 {
                return Err(invalid(format!(
                    "{} contains a top-level value that is not an object",
                    file_path.display()
                )));
            }
            in_string = !in_string;
            current_obj.push(ch);
            continue;
        }
        if !in_string {
            if depth == 0 && !top_level_array && ch.is_whitespace() {
                if !docs.is_empty() {
                    ndjson_separator_seen = true;
                }
                continue;
            }
            if ch == '{' {
                if depth == 0 {
                    if array_closed || (top_level_array && !array_expects_value) {
                        return Err(invalid(format!(
                            "{} contains invalid top-level JSON object separation",
                            file_path.display()
                        )));
                    }
                    if !top_level_array && !docs.is_empty() && !ndjson_separator_seen {
                        return Err(invalid(format!(
                            "{} contains adjacent top-level JSON objects without a separator",
                            file_path.display()
                        )));
                    }
                    ndjson_separator_seen = false;
                    if top_level_array {
                        array_expects_value = false;
                    }
                }
                delimiters.push(ch);
                depth += 1;
                current_obj.push(ch);
                continue;
            } else if ch == '}' {
                if delimiters.pop() != Some('{') || depth == 0 {
                    return Err(invalid(format!(
                        "{} contains an unmatched closing brace",
                        file_path.display()
                    )));
                }
                depth -= 1;
                current_obj.push(ch);
                if depth == 0 {
                    docs.push(current_obj.clone());
                    current_obj.clear();
                }
                continue;
            } else if ch == '[' {
                if depth == 0 {
                    if top_level_array || array_closed || !docs.is_empty() {
                        return Err(invalid(format!(
                            "{} contains an invalid top-level array",
                            file_path.display()
                        )));
                    }
                    top_level_array = true;
                    array_expects_value = true;
                }
                delimiters.push(ch);
                if depth > 0 {
                    current_obj.push(ch);
                }
                continue;
            } else if ch == ']' {
                if delimiters.pop() != Some('[') {
                    return Err(invalid(format!(
                        "{} contains an unmatched closing bracket",
                        file_path.display()
                    )));
                }
                if depth > 0 {
                    current_obj.push(ch);
                } else {
                    if !top_level_array || array_closed || (array_expects_value && !docs.is_empty())
                    {
                        return Err(invalid(format!(
                            "{} contains an invalid top-level array ending",
                            file_path.display()
                        )));
                    }
                    array_closed = true;
                }
                continue;
            } else if depth == 0 && ch == ',' {
                if !top_level_array || array_closed || array_expects_value || docs.is_empty() {
                    return Err(invalid(format!(
                        "{} contains an invalid top-level comma",
                        file_path.display()
                    )));
                }
                array_expects_value = true;
                continue;
            } else if depth == 0 && !ch.is_whitespace() {
                return Err(invalid(format!(
                    "{} contains data outside a JSON object",
                    file_path.display()
                )));
            }
        }
        if depth > 0 {
            current_obj.push(ch);
        }
    }
    if depth != 0 || !delimiters.is_empty() || in_string || escape {
        return Err(invalid(format!(
            "{} contains a truncated or unbalanced JSON document",
            file_path.display()
        )));
    }
    if top_level_array && !array_closed {
        return Err(invalid(format!(
            "{} contains an unterminated top-level array",
            file_path.display()
        )));
    }
    Ok(docs)
}

pub(crate) fn read_player_documents(file_path: &Path) -> Result<Vec<StoredPlayerDocument>, PersistenceError> {
    read_player_documents_at(file_path, unix_time_millis())
}

pub(crate) fn read_player_documents_at(
    file_path: &Path,
    legacy_rebase_ms: u64,
) -> Result<Vec<StoredPlayerDocument>, PersistenceError> {
    let docs = read_json_documents(file_path)?;
    let players: Vec<StoredPlayerDocument> = docs
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let top_level_fields = parse_top_level_object_fields(line).map_err(|error| {
                invalid(format!(
                    "{} document {} is malformed: {error}",
                    file_path.display(),
                    index + 1
                ))
            })?;
            let legacy_account_protection = decode_legacy_account_protection(&top_level_fields)?;
            let mut player = parse_player_line_with_fields(&top_level_fields, legacy_rebase_ms)
                .ok_or_else(|| {
                    invalid(format!(
                        "{} document {} is not a supported player document",
                        file_path.display(),
                        index + 1
                    ))
                })?;
            if let Some(enabled) = legacy_account_protection {
                // Until Rust owns the full `baovetaikhoan` tuple, either
                // representation can only enable protection. This prevents a
                // stale false projection from failing open while preserving the
                // raw Java field byte-for-byte.
                player.account_protection_enabled |= enabled;
            }
            // Repair legacy slot metadata before enforcing runtime invariants.
            player.ensure_valid_capacities();
            player.validate().map_err(|error| {
                invalid(format!(
                    "{} document {} contains an invalid player snapshot \
                     (player_id={}, account_id={}, name={:?}): {error}",
                    file_path.display(),
                    index + 1,
                    player.id,
                    player.account_id,
                    player.name,
                ))
            })?;
            let extras = top_level_fields
                .into_iter()
                .filter(|field| !is_owned_player_field(&field.name))
                .collect();
            Ok(StoredPlayerDocument {
                snapshot: player,
                extras,
            })
        })
        .collect::<Result<_, _>>()?;
    let mut account_ids = HashSet::with_capacity(players.len());
    let mut player_ids = HashSet::with_capacity(players.len());
    let mut player_names = HashSet::with_capacity(players.len());
    for document in &players {
        let player = &document.snapshot;
        if !account_ids.insert(player.account_id) {
            return Err(invalid(format!(
                "{} contains duplicate account id {}",
                file_path.display(),
                player.account_id
            )));
        }
        if !player_ids.insert(player.id) {
            return Err(invalid(format!(
                "{} contains duplicate player id {}",
                file_path.display(),
                player.id
            )));
        }
        if !player_names.insert(crate::player_name_key(&player.name)) {
            return Err(invalid(format!(
                "{} contains duplicate player name {}",
                file_path.display(),
                player.name
            )));
        }
    }
    Ok(players)
}

#[cfg(test)]
pub(crate) fn read_player_snapshots(file_path: &Path) -> Result<Vec<PlayerSnapshot>, PersistenceError> {
    read_player_documents(file_path).map(|documents| {
        documents
            .into_iter()
            .map(|document| document.snapshot)
            .collect()
    })
}

// Canonical order matters because the legacy projection helpers scan from the
// start of a document. Rebuilding only these fields in encoder order prevents
// nested keys inside opaque values from shadowing canonical player fields.
const OWNED_PLAYER_FIELDS: &[&str] = &[
    "_id",
    "account_id",
    "name",
    "gender",
    "head",
    "clan_id",
    "has_tennis_spaceship",
    "account_protection_enabled",
    "gold",
    "gems",
    "ruby",
    "coupon",
    "event_currency",
    "power",
    "potential",
    "stamina",
    "max_stamina",
    "hp",
    "max_hp",
    "mp",
    "max_mp",
    "inventory_count",
    "equipment_count",
    "box_count",
    "location",
    "wallet",
    "stats",
    "friends",
    "enemies",
    "equipment",
    "inventory",
    "box_items",
    "magic_tree",
    "charms",
    "intrinsic",
    "item_time",
    "main_task",
    "mabu_egg",
    "pet",
    "skills",
    "skill_shortcuts",
    "selected_skill",
    "event_points",
    "black_ball_rewards",
    "used_gift_codes",
    "practice",
    "version",
    // Legacy aliases that this parser actually projects into the canonical
    // fields above. Other Java fields stay opaque until they have a real
    // PlayerSnapshot projection.
    "have_tennis_space_ship",
    "data_inventory",
    "data_item_time",
    "data_black_ball",
    "giftcode",
    "map_id",
    "zone_id",
    "x",
    "y",
];

pub(crate) fn owned_player_field_rank(name: &str) -> Option<usize> {
    OWNED_PLAYER_FIELDS
        .iter()
        .position(|candidate| *candidate == name)
}

pub(crate) fn is_owned_player_field(name: &str) -> bool {
    owned_player_field_rank(name).is_some()
}

pub(crate) fn typed_player_document(fields: &[OpaquePlayerField]) -> String {
    let mut fields = fields
        .iter()
        .enumerate()
        .filter_map(|(index, field)| {
            owned_player_field_rank(&field.name).map(|rank| (rank, index, field))
        })
        .collect::<Vec<_>>();
    fields.sort_unstable_by_key(|(rank, index, _)| (*rank, *index));

    let mut document = String::from("{");
    for (index, (_, _, field)) in fields.into_iter().enumerate() {
        if index > 0 {
            document.push(',');
        }
        write_player_json_string(&mut document, &field.name);
        document.push(':');
        document.push_str(&field.raw_value);
    }
    document.push('}');
    document
}

pub(crate) fn write_player_json_string(output: &mut String, value: &str) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{000c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            control if control <= '\u{001f}' => {
                write!(output, "\\u{:04x}", u32::from(control))
                    .expect("writing to a String cannot fail");
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

pub(crate) fn encode_stored_player(
    player: &PlayerSnapshot,
    extras: &HashMap<AccountId, Vec<OpaquePlayerField>>,
) -> String {
    let fields = extras
        .get(&player.account_id)
        .into_iter()
        .flatten()
        .map(|field| (field.name.as_str(), field.raw_value.as_str()));
    crate::nosql_player::encode_player_document_with_raw_fields(player, fields)
}

pub(crate) fn decode_legacy_account_protection(
    fields: &[OpaquePlayerField],
) -> Result<Option<bool>, PersistenceError> {
    let mut values = fields.iter().filter(|field| field.name == "baovetaikhoan");
    let Some(field) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(invalid(
            "player document contains duplicate baovetaikhoan fields",
        ));
    }
    crate::legacy_player::decode_account_protection_enabled(&field.raw_value).map(Some)
}

pub(crate) fn parse_player_line(line: &str) -> Option<PlayerSnapshot> {
    parse_player_line_at(line, unix_time_millis())
}

#[cfg(test)]
pub(crate) fn parse_player_line_at(line: &str, legacy_rebase_ms: u64) -> Option<PlayerSnapshot> {
    let fields = parse_top_level_object_fields(line).ok()?;
    let legacy_account_protection = decode_legacy_account_protection(&fields).ok()?;
    let mut player = parse_player_line_with_fields(&fields, legacy_rebase_ms)?;
    if let Some(enabled) = legacy_account_protection {
        player.account_protection_enabled |= enabled;
    }
    Some(player)
}

pub(crate) fn parse_player_line_with_fields(
    fields: &[OpaquePlayerField],
    legacy_rebase_ms: u64,
) -> Option<PlayerSnapshot> {
    let typed_document = typed_player_document(fields);
    let line = typed_document.as_str();
    let id_val = extract_json_num(line, r#""_id":"#)?;
    let account_id_val = extract_json_num(line, r#""account_id":"#)?;
    let name = extract_json_str(line, r#""name":"#)?;
    let gender_num = json_number_or(line, r#""gender":"#, 0_i8)?;
    let head = json_number_or(line, r#""head":"#, 0_i16)?;

    let gender = Gender::try_from(gender_num).unwrap_or(Gender::Earth);
    let new_player = NewPlayer {
        account_id: AccountId(account_id_val),
        name,
        gender,
        head,
    };
    let mut snapshot = new_player_snapshot(&new_player, PlayerId(id_val));
    parse_player_scalars(line, &mut snapshot)?;
    parse_player_collections(line, &mut snapshot)?;
    parse_player_states(line, &mut snapshot)?;
    parse_player_progression(line, &mut snapshot, legacy_rebase_ms)?;
    let mut account_protection = fields
        .iter()
        .filter(|field| field.name == "account_protection_enabled");
    if let Some(field) = account_protection.next() {
        snapshot.account_protection_enabled = match field.raw_value.trim() {
            "true" => true,
            "false" => false,
            _ => return None,
        };
        if account_protection.next().is_some() {
            return None;
        }
    }
    Some(snapshot)
}

pub(crate) fn parse_player_scalars(line: &str, snapshot: &mut PlayerSnapshot) -> Option<()> {
    snapshot.has_tennis_spaceship = extract_json_bool(line, r#""has_tennis_spaceship":"#)
        .unwrap_or_else(|| {
            extract_json_num(line, r#""have_tennis_space_ship":"#).unwrap_or(0) != 0
        });

    if line.contains(r#""data_inventory":"#) {
        let nums = parse_integer_array(json_array_slice(line, r#""data_inventory":"#)?)?;
        if !(3..=5).contains(&nums.len()) {
            return None;
        }
        snapshot.gold = nums[0];
        snapshot.gems = nums[1];
        snapshot.ruby = nums[2];
        snapshot.coupon = nums.get(3).copied().unwrap_or_default();
        snapshot.event_currency = nums.get(4).copied().unwrap_or_default();
    }
    if let Some(gold) = extract_json_num(line, r#""gold":"#) {
        snapshot.gold = gold;
    }
    if let Some(gems) = extract_json_num(line, r#""gems":"#) {
        snapshot.gems = gems;
    }
    if let Some(ruby) = extract_json_num(line, r#""ruby":"#) {
        snapshot.ruby = ruby;
    }
    if let Some(coupon) = extract_json_num(line, r#""coupon":"#) {
        snapshot.coupon = coupon;
    }
    if let Some(event_currency) = extract_json_num(line, r#""event_currency":"#) {
        snapshot.event_currency = event_currency;
    }
    if let Some(power) = extract_json_num(line, r#""power":"#) {
        snapshot.power = power;
    }
    if let Some(potential) = extract_json_num(line, r#""potential":"#) {
        snapshot.potential = potential;
    }
    if let Some(stamina) = extract_json_num(line, r#""stamina":"#) {
        snapshot.stamina = i16::try_from(stamina).ok()?;
    }
    if let Some(max_stamina) = extract_json_num(line, r#""max_stamina":"#) {
        snapshot.max_stamina = i16::try_from(max_stamina).ok()?;
    }
    if let Some(hp) = extract_json_num(line, r#""hp":"#) {
        snapshot.hp = hp;
    }
    if let Some(max_hp) = extract_json_num(line, r#""max_hp":"#) {
        snapshot.max_hp = max_hp;
    }
    if let Some(mp) = extract_json_num(line, r#""mp":"#) {
        snapshot.mp = mp;
    }
    if let Some(max_mp) = extract_json_num(line, r#""max_mp":"#) {
        snapshot.max_mp = max_mp;
    }
    if line.contains(r#""version":"#) {
        snapshot.version = json_number_or(line, r#""version":"#, snapshot.version)?;
    }
    if let Some(map_id) = extract_json_num(line, r#""map_id":"#) {
        snapshot.map_id = nro_domain::MapId(i16::try_from(map_id).ok()?);
    }
    if let Some(zone_id) = extract_json_num(line, r#""zone_id":"#) {
        let safe_zone = if zone_id > 30 {
            0
        } else {
            i16::try_from(zone_id).ok()?
        };
        snapshot.zone_id = nro_domain::ZoneId(safe_zone);
    }
    if let Some(x) = extract_json_num(line, r#""x":"#) {
        snapshot.position.x = i16::try_from(x).ok()?;
    }
    if let Some(y) = extract_json_num(line, r#""y":"#) {
        snapshot.position.y = i16::try_from(y).ok()?;
    }

    if let Some(stats) = json_object_slice(line, r#""stats":"#) {
        snapshot.limit_power = json_number_or(stats, r#""limit_power":"#, 0_i8)?;
        snapshot.base_hp = extract_json_num(stats, r#""base_hp":"#).unwrap_or(snapshot.base_hp);
        snapshot.base_mp = extract_json_num(stats, r#""base_mp":"#).unwrap_or(snapshot.base_mp);
        snapshot.base_damage =
            extract_json_num(stats, r#""base_damage":"#).unwrap_or(snapshot.base_damage);
        snapshot.base_defense = json_number_or(stats, r#""base_defense":"#, snapshot.base_defense)?;
        snapshot.base_critical =
            json_number_or(stats, r#""base_critical":"#, snapshot.base_critical)?;
        snapshot.activity_points =
            extract_json_num(stats, r#""activity_points":"#).unwrap_or(snapshot.activity_points);
    }
    Some(())
}

pub(crate) fn parse_player_collections(line: &str, snapshot: &mut PlayerSnapshot) -> Option<()> {
    if line.contains(r#""friends":"#) {
        snapshot.friends =
            crate::legacy_player::decode_social_contacts(json_array_slice(line, r#""friends":"#)?)
                .ok()?;
    }
    if line.contains(r#""enemies":"#) {
        snapshot.enemies =
            crate::legacy_player::decode_social_contacts(json_array_slice(line, r#""enemies":"#)?)
                .ok()?;
    }
    if line.contains(r#""equipment":"#) {
        let (items, capacity, slot_times) = parse_item_collection(line, r#""equipment":"#, 13)?;
        snapshot.equipment = items;
        snapshot.equipment_capacity = capacity;
        snapshot.equipment_slot_created_at_ms = slot_times;
    }
    if line.contains(r#""inventory":"#) {
        let (items, capacity, slot_times) = parse_item_collection(line, r#""inventory":"#, 20)?;
        snapshot.inventory = items;
        snapshot.inventory_capacity = capacity;
        snapshot.inventory_slot_created_at_ms = slot_times;
    }
    if line.contains(r#""box_items":"#) {
        let (items, capacity, slot_times) = parse_item_collection(line, r#""box_items":"#, 20)?;
        snapshot.box_items = items;
        snapshot.box_capacity = capacity;
        snapshot.box_slot_created_at_ms = slot_times;
    }
    Some(())
}

pub(crate) fn parse_player_states(line: &str, snapshot: &mut PlayerSnapshot) -> Option<()> {
    if let Some(clan_val) = extract_json_num(line, r#""clan_id":"#)
        && clan_val >= 0
    {
        snapshot.clan_id = Some(ClanId(clan_val));
    }

    if line.contains(r#""magic_tree":"#) {
        let tree_str = json_object_slice(line, r#""magic_tree":"#)?;
        snapshot.magic_tree.level =
            json_number_or(tree_str, r#""level":"#, snapshot.magic_tree.level)?;
        snapshot.magic_tree.current_peas = json_number_or(
            tree_str,
            r#""current_peas":"#,
            snapshot.magic_tree.current_peas,
        )?;
        snapshot.magic_tree.is_upgrading =
            extract_json_bool(tree_str, r#""is_upgrading":"#).unwrap_or(false);
        snapshot.magic_tree.last_harvest_at_ms = json_number_or(
            tree_str,
            r#""last_harvest_at_ms":"#,
            snapshot.magic_tree.last_harvest_at_ms,
        )?;
        snapshot.magic_tree.last_upgrade_at_ms = json_number_or(
            tree_str,
            r#""last_upgrade_at_ms":"#,
            snapshot.magic_tree.last_upgrade_at_ms,
        )?;
    }

    if line.contains(r#""charms":"#) {
        let charms = json_object_slice(line, r#""charms":"#)?;
        snapshot.charms = CharmState {
            wisdom_until_ms: json_number_or(charms, r#""wisdom_until_ms":"#, 0_u64)?,
            strength_until_ms: json_number_or(charms, r#""strength_until_ms":"#, 0_u64)?,
            armor_until_ms: json_number_or(charms, r#""armor_until_ms":"#, 0_u64)?,
            heroic_until_ms: json_number_or(charms, r#""heroic_until_ms":"#, 0_u64)?,
            immortality_until_ms: json_number_or(charms, r#""immortality_until_ms":"#, 0_u64)?,
            endurance_until_ms: json_number_or(charms, r#""endurance_until_ms":"#, 0_u64)?,
            attraction_until_ms: json_number_or(charms, r#""attraction_until_ms":"#, 0_u64)?,
            disciple_until_ms: json_number_or(charms, r#""disciple_until_ms":"#, 0_u64)?,
            wisdom_x3_until_ms: json_number_or(charms, r#""wisdom_x3_until_ms":"#, 0_u64)?,
            wisdom_x4_until_ms: json_number_or(charms, r#""wisdom_x4_until_ms":"#, 0_u64)?,
        };
    }

    if line.contains(r#""intrinsic":"#) {
        let intrinsic = json_object_slice(line, r#""intrinsic":"#)?;
        let technique = if intrinsic.contains(r#""technique":"#) {
            let values = parse_integer_array(json_array_slice(intrinsic, r#""technique":"#)?)?;
            parse_technique_values(&values)?
        } else {
            TechniqueState::default()
        };
        snapshot.intrinsic = IntrinsicState {
            id: json_number_or(intrinsic, r#""id":"#, 0_i16)?,
            param1: json_number_or(intrinsic, r#""param1":"#, 0_i16)?,
            param2: json_number_or(intrinsic, r#""param2":"#, 0_i16)?,
            count_open: json_number_or(intrinsic, r#""count_open":"#, 0_u8)?,
            effect_active: extract_json_bool(intrinsic, r#""effect_active":"#).unwrap_or(false),
            skill_id: json_number_or(intrinsic, r#""skill_id":"#, 0_i32)?,
            cooldown_ms: json_number_or(intrinsic, r#""cooldown_ms":"#, 0_i32)?,
            last_used_at_ms: json_number_or(intrinsic, r#""last_used_at_ms":"#, 0_u64)?,
            technique,
        };
    }
    Some(())
}

pub(crate) fn parse_item_time_projection(
    line: &str,
    key: &str,
    legacy_rebase_ms: u64,
) -> Option<ItemTimeState> {
    let value_start = json_value_start(line, key)?;
    match line.as_bytes().get(value_start).copied()? {
        b'[' => {
            let values = parse_integer_array(json_array_slice(line, key)?)?;
            ItemTimeState::from_legacy(&values, legacy_rebase_ms).ok()
        }
        b'{' => {
            let object = json_object_slice(line, key)?;
            let fields = parse_top_level_object_fields(object).ok()?;
            if fields.iter().any(|field| {
                !matches!(
                    field.name.as_str(),
                    "legacy_values"
                        | "rebased_at_ms"
                        | "holy_water_multiplier"
                        | "holy_water_until_ms"
                )
            }) {
                return None;
            }
            let values =
                parse_integer_array(unique_raw_json_field(&fields, "legacy_values").ok()??)?;
            let rebased_at_ms = unique_raw_json_field(&fields, "rebased_at_ms")
                .ok()?
                .map_or(Some(legacy_rebase_ms), |raw| raw.parse::<u64>().ok())?;
            let holy_water_multiplier =
                unique_raw_json_field(&fields, "holy_water_multiplier").ok()?;
            let holy_water_until_ms = unique_raw_json_field(&fields, "holy_water_until_ms").ok()?;
            let (holy_water_multiplier, holy_water_until_ms) =
                match (holy_water_multiplier, holy_water_until_ms) {
                    (None, None) => (0, 0),
                    (Some(multiplier), Some(until_ms)) => (
                        multiplier.parse::<u8>().ok()?,
                        until_ms.parse::<u64>().ok()?,
                    ),
                    _ => return None,
                };
            ItemTimeState::from_persisted(
                &values,
                rebased_at_ms,
                holy_water_multiplier,
                holy_water_until_ms,
            )
            .ok()
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DuplicateJsonField;

pub(crate) fn unique_raw_json_field<'a>(
    fields: &'a [OpaquePlayerField],
    name: &str,
) -> Result<Option<&'a str>, DuplicateJsonField> {
    let mut matches = fields.iter().filter(|field| field.name == name);
    let value = matches.next().map(|field| field.raw_value.as_str());
    if matches.next().is_some() {
        Err(DuplicateJsonField)
    } else {
        Ok(value)
    }
}

pub(crate) fn parse_player_progression(
    line: &str,
    snapshot: &mut PlayerSnapshot,
    legacy_rebase_ms: u64,
) -> Option<()> {
    if json_value_start(line, r#""item_time":"#).is_some() {
        snapshot.item_time = parse_item_time_projection(line, r#""item_time":"#, legacy_rebase_ms)?;
    } else if json_value_start(line, r#""data_item_time":"#).is_some() {
        snapshot.item_time =
            parse_item_time_projection(line, r#""data_item_time":"#, legacy_rebase_ms)?;
    }

    if line.contains(r#""main_task":"#) {
        let task_str = json_object_slice(line, r#""main_task":"#)?;
        snapshot.main_task.id = json_number_or(task_str, r#""id":"#, snapshot.main_task.id)?;
        snapshot.main_task.index =
            json_number_or(task_str, r#""index":"#, snapshot.main_task.index)?;
        snapshot.main_task.count =
            json_number_or(task_str, r#""count":"#, snapshot.main_task.count)?;
        snapshot.main_task.last_updated_at_ms = json_number_or(
            task_str,
            r#""last_updated_at_ms":"#,
            snapshot.main_task.last_updated_at_ms,
        )?;
    }

    if line.contains(r#""mabu_egg":"#) && !json_value_is_null(line, r#""mabu_egg":"#) {
        let egg = json_object_slice(line, r#""mabu_egg":"#)?;
        snapshot.mabu_egg = Some(MabuEggState {
            created_at_ms: json_number_or(egg, r#""created_at_ms":"#, 0_u64)?,
            incubation_ms: json_number_or(egg, r#""incubation_ms":"#, 0_u64)?,
        });
    }

    if let Some(position) = line.rfind(r#""pet":"#) {
        let pet_value = &line[position..];
        if !json_value_is_null(pet_value, r#""pet":"#) {
            snapshot.pet = Some(parse_pet_json(line)?);
        }
    }

    if let Some(position) = line.rfind(r#""skills":"#) {
        // The player document also contains pet.skills. The player-level field is
        // written later, so parse the last occurrence instead of the nested one.
        let player_progression = &line[position..];
        let skills = json_array_slice(player_progression, r#""skills":"#)?;
        snapshot.skills = parse_skills_json(skills)?;
    }
    if line.contains(r#""skill_shortcuts":"#) {
        let shortcuts = parse_integer_array(json_array_slice(line, r#""skill_shortcuts":"#)?)?;
        if shortcuts.len() == 10 {
            for (slot, value) in snapshot.skill_shortcuts.iter_mut().zip(shortcuts) {
                *slot = i8::try_from(value).ok()?;
            }
        } else {
            return None;
        }
    }
    snapshot.selected_skill = match json_optional_number::<i16>(line, r#""selected_skill":"#)? {
        OptionalJsonNumber::MissingOrNull => None,
        OptionalJsonNumber::Value(value) => Some(SkillTemplateId(value)),
    };

    if line.contains(r#""event_points":"#) {
        let points = json_object_slice(line, r#""event_points":"#)?;
        snapshot.event_points.lucky_money = json_number_or(
            points,
            r#""lucky_money":"#,
            snapshot.event_points.lucky_money,
        )?;
        snapshot.event_points.fireworks =
            json_number_or(points, r#""fireworks":"#, snapshot.event_points.fireworks)?;
    }
    if line.contains(r#""black_ball_rewards":"#) {
        let rewards = json_object_slice(line, r#""black_ball_rewards":"#)?;
        let expires = parse_integer_array(json_array_slice(rewards, r#""expires_at_ms":"#)?)?;
        let claimed = parse_integer_array(json_array_slice(rewards, r#""last_claimed_at_ms":"#)?)?;
        let quantities = parse_integer_array(json_array_slice(rewards, r#""quantities":"#)?)?;
        if expires.len() != 7 || claimed.len() != 7 || quantities.len() != 7 {
            return None;
        }
        for index in 0..7 {
            snapshot.black_ball_rewards.expires_at_ms[index] =
                u64::try_from(expires[index]).ok()?;
            snapshot.black_ball_rewards.last_claimed_at_ms[index] =
                u64::try_from(claimed[index]).ok()?;
            snapshot.black_ball_rewards.quantities[index] =
                i32::try_from(quantities[index]).ok()?.max(0);
        }
    } else if line.contains(r#""data_black_ball":"#) {
        let legacy = json_array_slice(line, r#""data_black_ball":"#)
            .map(str::to_owned)
            .or_else(|| extract_json_str(line, r#""data_black_ball":"#))?;
        snapshot.black_ball_rewards =
            crate::legacy_player::parse_black_ball_rewards(&legacy).ok()?;
    }
    let used_gift_codes = if line.contains(r#""used_gift_codes":"#) {
        parse_json_string_values(json_array_slice(line, r#""used_gift_codes":"#)?)?
    } else if line.contains(r#""giftcode":"#) {
        if let Some(array) = json_array_slice(line, r#""giftcode":"#) {
            parse_json_string_values(array)?
        } else {
            let encoded = extract_json_str(line, r#""giftcode":"#)?;
            parse_json_string_values(&encoded)?
        }
    } else {
        Vec::new()
    };
    let mut seen_gift_codes = HashSet::with_capacity(used_gift_codes.len());
    snapshot.used_gift_codes = used_gift_codes
        .into_iter()
        .map(|code| code.trim().to_ascii_uppercase())
        .filter(|code| {
            !code.is_empty()
                && code.len() <= 40
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                && seen_gift_codes.insert(code.clone())
        })
        .collect();
    if line.contains(r#""practice":"#) {
        let obj = json_object_slice(line, r#""practice":"#)?;
        let practice = snapshot.practice_mut();
        practice.progress = json_number_or(obj, r#""progress":"#, practice.progress)?
            .min(nro_domain::PracticeState::MAX_PROGRESS);
        practice.auto_train_registered =
            extract_json_bool(obj, r#""auto_train_registered":"#).unwrap_or(false);
        practice.auto_train_map_id =
            json_number_or(obj, r#""auto_train_map_id":"#, practice.auto_train_map_id)?;
        practice.last_logout_ms =
            json_number_or(obj, r#""last_logout_ms":"#, practice.last_logout_ms)?;
        practice.super_divine_water_claimed =
            extract_json_bool(obj, r#""super_divine_water_claimed":"#).unwrap_or(false);
        practice.cdrd_status = json_number_or(obj, r#""cdrd_status":"#, practice.cdrd_status)?;
        practice.cdrd_day = json_number_or(obj, r#""cdrd_day":"#, practice.cdrd_day)?;
        practice.cdrd_entries_today =
            json_number_or(obj, r#""cdrd_entries_today":"#, practice.cdrd_entries_today)?;
        practice.lucky_spin_count =
            json_number_or(obj, r#""lucky_spin_count":"#, practice.lucky_spin_count)?;
    }
    if line.contains(r#""martial_arts":"#) {
        let obj = json_object_slice(line, r#""martial_arts":"#)?;
        snapshot.item_time.martial_arts = nro_domain::MartialArtsProgress {
            day: json_number_or(obj, r#""day":"#, 0)?,
            round: json_number_or::<u8>(obj, r#""round":"#, 0)?.min(11),
            chest_claimed: extract_json_bool(obj, r#""chest_claimed":"#).unwrap_or(false),
            super_losses_today: json_number_or::<u8>(obj, r#""super_losses_today":"#, 0)?.min(3),
        };
    }
    Some(())
}
