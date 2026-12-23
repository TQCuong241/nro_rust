use crate::ServiceError;
use nro_data::{GameCatalog, ItemTemplate, SkillLevel};
use nro_protocol::{Command, Message, MessageWriter, ProtocolError};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

pub const DATA_VERSION: u8 = 60;
pub const MAP_VERSION: u8 = 65;
pub const SKILL_VERSION: u8 = 7;
pub const ITEM_VERSION: u8 = 55;
pub const RESOURCE_VERSION: i32 = 8_022_162;
pub const MAX_SMALL_VERSION: u16 = i16::MAX as u16;
const MAX_RESOURCE_FILE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameVersions {
    pub data_version: u8,
    pub map_version: u8,
    pub skill_version: u8,
    pub item_version: u8,
    pub resource_version: i32,
}

impl Default for GameVersions {
    fn default() -> Self {
        Self {
            data_version: DATA_VERSION,
            map_version: MAP_VERSION,
            skill_version: SKILL_VERSION,
            item_version: ITEM_VERSION,
            resource_version: RESOURCE_VERSION,
        }
    }
}

fn read_data_file(path: &Path) -> Result<Vec<u8>, ServiceError> {
    std::fs::read(path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("cannot read {}: {error}", path.display()),
        )
        .into()
    })
}

#[must_use]
pub fn encode_resource_version() -> Message {
    encode_resource_version_with(RESOURCE_VERSION)
}

#[must_use]
pub fn encode_resource_version_with(resource_version: i32) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i32(resource_version);
    writer.into_message(-74)
}

pub fn encode_server_list(
    server_name: &str,
    advertised_host: &str,
    advertised_port: u16,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(2);
    writer.write_utf(&format!(
        "{server_name}:{advertised_host}:{advertised_port}:0,0,0"
    ))?;
    writer.write_u8(1);
    Ok(writer.into_message(-29))
}

pub fn encode_login_bootstrap(
    catalog: &GameCatalog,
    data_directory: &Path,
) -> Result<Vec<Message>, ServiceError> {
    encode_login_bootstrap_with(catalog, data_directory, GameVersions::default())
}

pub fn encode_login_bootstrap_with(
    catalog: &GameCatalog,
    data_directory: &Path,
    versions: GameVersions,
) -> Result<Vec<Message>, ServiceError> {
    Ok(vec![
        encode_small_versions(),
        encode_background_versions(catalog),
        encode_game_versions_with(catalog, versions)?,
        encode_background_data(catalog),
        encode_tile_set_info(data_directory)?,
    ])
}

#[must_use]
pub fn encode_small_versions() -> Message {
    let mut writer = MessageWriter::with_capacity(usize::from(MAX_SMALL_VERSION) + 2);
    writer.write_u16(MAX_SMALL_VERSION);
    writer.write_bytes(&vec![0; usize::from(MAX_SMALL_VERSION)]);
    writer.into_message(-77)
}

#[must_use]
pub fn encode_background_versions(catalog: &GameCatalog) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u16(java_u16(catalog.background_items.len()));
    for item in &catalog.background_items {
        writer.write_u8(java_u8_i16(item.id));
    }
    writer.into_message(-93)
}

pub fn encode_game_versions(catalog: &GameCatalog) -> Result<Message, ServiceError> {
    encode_game_versions_with(catalog, GameVersions::default())
}

pub fn encode_game_versions_with(
    catalog: &GameCatalog,
    versions: GameVersions,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(4);
    writer.write_u8(versions.data_version);
    writer.write_u8(versions.map_version);
    writer.write_u8(versions.skill_version);
    writer.write_u8(versions.item_version);
    writer.write_u8(0);
    writer.write_u8(java_u8(catalog.caption_powers.len()));
    for power in &catalog.caption_powers {
        writer.write_i64(*power);
    }
    Ok(writer.into_message(-28))
}

pub fn encode_captions(catalog: &GameCatalog, gender: i8) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(java_u8(catalog.captions.len()));
    for caption in &catalog.captions {
        writer.write_utf(caption.text_for_gender(gender))?;
    }
    Ok(writer.into_message(Command::CAPTION.0))
}

#[must_use]
pub fn encode_background_data(catalog: &GameCatalog) -> Message {
    let mut writer = MessageWriter::new();
    writer.write_u16(java_u16(catalog.background_items.len()));
    for item in &catalog.background_items {
        writer.write_i16(item.image_id);
        writer.write_i8(item.layer);
        writer.write_i16(item.dx);
        writer.write_i16(item.dy);
        writer.write_u8(0);
    }
    writer.into_message(-31)
}

pub fn encode_tile_set_info(data_directory: &Path) -> Result<Message, ServiceError> {
    let payload = read_data_file(&data_directory.join("map").join("tile_set_info"))?;
    Ok(Message::new(-82, payload))
}

pub fn encode_data_update(data_directory: &Path) -> Result<Message, ServiceError> {
    encode_data_update_with(data_directory, DATA_VERSION)
}

pub fn encode_data_update_with(
    data_directory: &Path,
    data_version: u8,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(data_version);
    for name in ["dart", "arrow", "effect", "image", "part", "skill"] {
        let data = read_data_file(&data_directory.join("update_data").join(name))?;
        writer.write_i32(java_i32(data.len()));
        writer.write_bytes(&data);
    }
    Ok(writer.into_message(-87))
}

pub fn encode_resource_size(
    data_directory: &Path,
    zoom_level: u8,
) -> Result<Message, ServiceError> {
    let directory = resource_directory(data_directory, zoom_level)?;
    let count = resource_files(&directory)?.len();
    let count = u16::try_from(count).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "resource directory {} contains too many files",
                directory.display()
            ),
        )
    })?;
    let mut writer = MessageWriter::new();
    writer.write_u8(1);
    writer.write_u16(count);
    Ok(writer.into_message(-74))
}

pub fn encode_resource_data(
    data_directory: &Path,
    zoom_level: u8,
) -> Result<Vec<Message>, ServiceError> {
    encode_resource_data_with(data_directory, zoom_level, RESOURCE_VERSION)
}

pub fn encode_resource_data_with(
    data_directory: &Path,
    zoom_level: u8,
    resource_version: i32,
) -> Result<Vec<Message>, ServiceError> {
    let mut messages = Vec::new();
    stream_resource_data_with(data_directory, zoom_level, resource_version, |message| {
        messages.push(message);
        Ok(())
    })?;
    Ok(messages)
}

pub fn stream_resource_data(
    data_directory: &Path,
    zoom_level: u8,
    emit: impl FnMut(Message) -> Result<(), ServiceError>,
) -> Result<(), ServiceError> {
    stream_resource_data_with(data_directory, zoom_level, RESOURCE_VERSION, emit)
}

pub fn stream_resource_data_with(
    data_directory: &Path,
    zoom_level: u8,
    resource_version: i32,
    mut emit: impl FnMut(Message) -> Result<(), ServiceError>,
) -> Result<(), ServiceError> {
    let directory = resource_directory(data_directory, zoom_level)?;
    for entry in resource_files(&directory)? {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let bytes = read_resource_file(&entry.path())?;
        let mut writer = MessageWriter::new();
        writer.write_u8(2);
        writer.write_utf(&file_name)?;
        writer.write_i32(java_i32(bytes.len()));
        writer.write_bytes(&bytes);
        emit(writer.into_message(-74))?;
    }
    emit(encode_resource_data_complete_with(resource_version))
}

fn resource_files(directory: &Path) -> Result<Vec<std::fs::DirEntry>, ServiceError> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.push(entry);
        }
    }
    files.sort_unstable_by_key(std::fs::DirEntry::file_name);
    Ok(files)
}

#[must_use]
pub fn encode_resource_data_complete() -> Message {
    encode_resource_data_complete_with(RESOURCE_VERSION)
}

#[must_use]
pub fn encode_resource_data_complete_with(resource_version: i32) -> Message {
    encode_resource_data_terminal(resource_version)
}

fn read_resource_file(path: &Path) -> Result<Vec<u8>, ServiceError> {
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_RESOURCE_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_RESOURCE_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "resource file {} exceeds the {} byte limit",
                path.display(),
                MAX_RESOURCE_FILE_BYTES
            ),
        )
        .into());
    }
    Ok(bytes)
}

#[must_use]
pub fn encode_resource_data_retry() -> Message {
    encode_resource_data_terminal(0)
}

fn encode_resource_data_terminal(version_number: i32) -> Message {
    let mut version = MessageWriter::new();
    version.write_u8(3);
    version.write_i32(version_number);
    version.into_message(-74)
}

pub fn encode_icon_template(
    data_directory: &Path,
    zoom_level: u8,
    id: i32,
) -> Result<Message, ServiceError> {
    let zoom_path = data_directory
        .join("icon")
        .join(format!("x{zoom_level}"))
        .join(format!("{id}.png"));
    let bytes = match std::fs::read(&zoom_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && zoom_level != 1 => {
            std::fs::read(
                data_directory
                    .join("icon")
                    .join("x1")
                    .join(format!("{id}.png")),
            )?
        }
        Err(error) => return Err(error.into()),
    };
    let mut writer = MessageWriter::new();
    writer.write_i32(id);
    writer.write_i32(java_i32(bytes.len()));
    writer.write_bytes(&bytes);
    Ok(writer.into_message(-67))
}

pub fn encode_icon_template_hd(
    data_directory: &Path,
    id: i32,
) -> Result<Message, ServiceError> {
    let mut last_not_found = None;
    let mut resolved = None;
    for zoom in [4_u8, 3, 2, 1] {
        let path = data_directory
            .join("icon")
            .join(format!("x{zoom}"))
            .join(format!("{id}.png"));
        match std::fs::read(&path) {
            Ok(bytes) => {
                resolved = Some((zoom, bytes));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                last_not_found = Some(error);
            }
            Err(error) => return Err(error.into()),
        }
    }
    let Some((actual_zoom, bytes)) = resolved else {
        return Err(last_not_found
            .unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "icon not found"))
            .into());
    };
    let mut writer = MessageWriter::new();
    writer.write_i32(id);
    writer.write_i32(java_i32(bytes.len()));
    writer.write_bytes(&bytes);
    writer.write_u8(actual_zoom);
    Ok(writer.into_message(-67))
}

pub fn encode_image_by_name(
    data_directory: &Path,
    zoom_level: u8,
    name: &str,
    frame_count: u8,
) -> Result<Message, ServiceError> {
    validate_asset_name(name)?;
    let path = data_directory
        .join("img_by_name")
        .join(format!("x{zoom_level}"))
        .join(format!("{name}.png"));
    let bytes = std::fs::read(path)?;
    let mut writer = MessageWriter::new();
    writer.write_utf(name)?;
    writer.write_u8(frame_count);
    writer.write_i32(java_i32(bytes.len()));
    writer.write_bytes(&bytes);
    Ok(writer.into_message(66))
}

pub fn encode_image_by_name_hd(
    data_directory: &Path,
    name: &str,
    frame_count: u8,
) -> Result<Message, ServiceError> {
    validate_asset_name(name)?;
    let mut last_not_found = None;
    let mut resolved = None;
    for zoom in [4_u8, 3, 2, 1] {
        let path = data_directory
            .join("img_by_name")
            .join(format!("x{zoom}"))
            .join(format!("{name}.png"));
        match std::fs::read(&path) {
            Ok(bytes) => {
                resolved = Some((zoom, bytes));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                last_not_found = Some(error);
            }
            Err(error) => return Err(error.into()),
        }
    }
    let Some((actual_zoom, bytes)) = resolved else {
        return Err(last_not_found
            .unwrap_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "named image not found")
            })
            .into());
    };
    let mut writer = MessageWriter::new();
    writer.write_utf(name)?;
    writer.write_u8(frame_count);
    writer.write_i32(java_i32(bytes.len()));
    writer.write_bytes(&bytes);
    writer.write_u8(actual_zoom);
    Ok(writer.into_message(66))
}

pub fn encode_effect_template(
    data_directory: &Path,
    zoom_level: u8,
    requested_id: i16,
    template_id: i16,
    client_version: u16,
) -> Result<Message, ServiceError> {
    let data_path = data_directory
        .join("effdata")
        .join(format!("DataEffect_{template_id}"));
    let data = read_data_file(&data_path)?;
    let image = read_effect_image(data_directory, zoom_level, template_id)?;
    let mut writer = MessageWriter::new();
    writer.write_i16(requested_id);
    writer.write_i32(java_i32(data.len()));
    writer.write_bytes(&data);
    if client_version > 216 {
        writer.write_u8(u8::from(template_id == 60) * 2);
    }
    writer.write_i32(java_i32(image.len()));
    writer.write_bytes(&image);
    Ok(writer.into_message(-66))
}

fn read_effect_image(
    data_directory: &Path,
    requested_zoom: u8,
    template_id: i16,
) -> Result<Vec<u8>, ServiceError> {
    let mut zoom_levels = vec![requested_zoom, 1, 2, 3, 4];
    zoom_levels.sort_unstable_by_key(|zoom| {
        (
            zoom.abs_diff(requested_zoom),
            u8::from(*zoom > requested_zoom),
        )
    });
    zoom_levels.dedup();

    let mut attempted = Vec::with_capacity(zoom_levels.len());
    for zoom in zoom_levels {
        let path = data_directory
            .join("effect")
            .join(format!("x{zoom}"))
            .join(format!("ImgEffect_{template_id}.png"));
        match std::fs::read(&path) {
            Ok(image) => return Ok(image),
            Err(error) if error.kind() == io::ErrorKind::NotFound => attempted.push(path),
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("cannot read {}: {error}", path.display()),
                )
                .into());
            }
        }
    }

    let attempted = attempted
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("effect image {template_id} is missing; tried {attempted}"),
    )
    .into())
}

pub fn encode_item_background_template(
    data_directory: &Path,
    zoom_level: u8,
    id: i16,
) -> Result<Message, ServiceError> {
    let path = data_directory
        .join("item_bg_temp")
        .join(format!("x{zoom_level}"))
        .join(format!("{id}.png"));
    let bytes = std::fs::read(path)?;
    let mut writer = MessageWriter::new();
    writer.write_i16(id);
    writer.write_i32(java_i32(bytes.len()));
    writer.write_bytes(&bytes);
    Ok(writer.into_message(-32))
}

fn resource_directory(data_directory: &Path, zoom_level: u8) -> Result<PathBuf, ServiceError> {
    if !(1..=4).contains(&zoom_level) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "zoom level must be between 1 and 4",
        )
        .into());
    }
    Ok(data_directory.join("res").join(format!("x{zoom_level}")))
}

fn validate_asset_name(name: &str) -> Result<(), ServiceError> {
    if name.is_empty()
        || name.len() > 128
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid asset name").into(),
        );
    }
    Ok(())
}

pub fn encode_map_update(catalog: &GameCatalog) -> Result<Message, ServiceError> {
    encode_map_update_with(catalog, MAP_VERSION)
}

pub fn encode_map_update_with(
    catalog: &GameCatalog,
    map_version: u8,
) -> Result<Message, ServiceError> {
    let mut maps: Vec<_> = catalog.maps.values().collect();
    maps.sort_unstable_by_key(|map| map.id);
    let mut npcs: Vec<_> = catalog.npcs.values().collect();
    npcs.sort_unstable_by_key(|npc| npc.id);
    let mut mobs: Vec<_> = catalog.mobs.values().collect();
    mobs.sort_unstable_by_key(|mob| mob.id);

    let mut writer = MessageWriter::new();
    writer.write_u8(6);
    writer.write_u8(map_version);
    writer.write_u8(java_u8(maps.len()));
    for map in maps {
        writer.write_utf(&map.name)?;
    }
    writer.write_u8(java_u8(npcs.len()));
    for npc in npcs {
        writer.write_utf(&npc.name)?;
        writer.write_i16(npc.head);
        writer.write_i16(npc.body);
        writer.write_i16(npc.leg);
        writer.write_u8(0);
    }
    writer.write_u8(java_u8(mobs.len()));
    for mob in mobs {
        writer.write_i8(mob.mob_type);
        writer.write_utf(&mob.name)?;
        writer.write_i32(java_i32_i64(mob.hp));
        writer.write_u8(java_u8_i16(mob.range_move));
        writer.write_u8(java_u8_i16(mob.speed));
        writer.write_u8(java_u8_i16(mob.dart_type));
    }
    Ok(writer.into_message(-28))
}

pub fn encode_skill_update(catalog: &GameCatalog) -> Result<Message, ServiceError> {
    encode_skill_update_with(catalog, SKILL_VERSION)
}

pub fn encode_skill_update_with(
    catalog: &GameCatalog,
    skill_version: u8,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(7);
    writer.write_u8(skill_version);
    writer.write_u8(0);
    writer.write_u8(3);

    for (class_id, class_name) in [(0, "Trái Đất"), (1, "Namếc"), (2, "Xayda")] {
        writer.write_utf(class_name)?;
        let mut skills: Vec<_> = catalog
            .skills
            .values()
            .filter(|skill| skill.class_id == class_id)
            .collect();
        skills.sort_unstable_by_key(|skill| skill.slot);
        writer.write_u8(java_u8(skills.len()));
        for skill in skills {
            writer.write_u8(java_u8_i16(skill.id.0));
            writer.write_utf(&skill.name)?;
            writer.write_i8(skill.max_point);
            writer.write_i8(skill.mana_use_type);
            writer.write_i8(skill.skill_type);
            writer.write_i16(skill.icon_id);
            writer.write_utf(&skill.damage_info)?;
            writer.write_utf("Ngojc")?;
            let extra = usize::from(class_id == 0 && skill.id.0 == 0) * 2;
            writer.write_u8(java_u8(skill.levels.len() + extra));
            for level in &skill.levels {
                write_skill_level(&mut writer, level)?;
            }
            if extra != 0 {
                write_empty_skill(&mut writer, 105)?;
                write_empty_skill(&mut writer, 106)?;
            }
        }
    }
    Ok(writer.into_message(-28))
}

pub fn encode_item_updates(catalog: &GameCatalog) -> Result<Vec<Message>, ServiceError> {
    encode_item_updates_with(catalog, ITEM_VERSION)
}

pub fn encode_item_updates_with(
    catalog: &GameCatalog,
    item_version: u8,
) -> Result<Vec<Message>, ServiceError> {
    let mut messages = Vec::with_capacity(4);

    let mut options = MessageWriter::new();
    options.write_u8(8);
    options.write_u8(item_version);
    options.write_u8(0);
    options.write_u8(java_u8(catalog.item_options.len().min(255)));
    for option in catalog.item_options.iter().take(255) {
        options.write_utf(&option.name)?;
        options.write_i8(option.option_type);
    }
    let legacy_options = options.into_message(-28);
    if catalog.item_options.len() > 255 {
        let mut extended_options = MessageWriter::new();
        extended_options.write_u8(8);
        extended_options.write_u8(item_version);
        extended_options.write_u8(0);
        extended_options.write_u8(0);
        extended_options.write_u16(
            u16::try_from(catalog.item_options.len())
                .map_err(|_| ProtocolError::InvalidFrame("too many item option templates"))?,
        );
        for option in &catalog.item_options {
            extended_options.write_utf(&option.name)?;
            extended_options.write_i8(option.option_type);
        }
        messages
            .push(legacy_options.with_item_option_extension(extended_options.into_message(-28)));
    } else {
        messages.push(legacy_options);
    }

    let mut heads = MessageWriter::new();
    heads.write_u8(8);
    heads.write_u8(item_version);
    heads.write_u8(100);
    heads.write_u16(java_u16(catalog.head_frame_sets.len()));
    for set in &catalog.head_frame_sets {
        heads.write_u8(java_u8(set.frames.len()));
        for frame in &set.frames {
            heads.write_i16(*frame);
        }
    }
    messages.push(heads.into_message(-28));

    let empty_item = ItemTemplate {
        id: nro_domain::ItemTemplateId(-1),
        name: String::new(),
        item_type: -1,
        gender: 3,
        description: String::new(),
        level: 0,
        power_required: 0,
        icon_id: -1,
        part: -1,
        is_up_to_up: false,
        gold: 0,
        gems: 0,
        head: -1,
        body: -1,
        leg: -1,
    };
    let last_id = catalog.items.keys().map(|id| id.0).max().unwrap_or(-1);
    let items: Vec<_> = (0..=last_id)
        .map(|id| {
            catalog
                .items
                .get(&nro_domain::ItemTemplateId(id))
                .unwrap_or(&empty_item)
        })
        .collect();
    let item_sizes = items
        .chunks(1)
        .map(|item| {
            encode_item_chunk_with(item, 1, 0, 1, item_version)
                .map(|message| message.payload.len() - 5)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut first_size = 5;
    let mut second_size = 7 + item_sizes.iter().sum::<usize>();
    let mut smallest_maximum = usize::MAX;
    let mut split = items.len();
    for (index, size) in item_sizes
        .iter()
        .take(items.len().saturating_sub(1))
        .enumerate()
    {
        first_size += size;
        second_size -= size;
        let maximum = first_size.max(second_size);
        if maximum < smallest_maximum {
            smallest_maximum = maximum;
            split = index + 1;
        }
    }
    messages.push(encode_item_chunk_with(
        &items[..split],
        1,
        0,
        split,
        item_version,
    )?);
    if split < items.len() {
        messages.push(encode_item_chunk_with(
            &items[split..],
            2,
            split,
            items.len(),
            item_version,
        )?);
    }
    for message in &messages {
        if message.payload.len() > usize::from(u16::MAX) {
            return Err(nro_protocol::ProtocolError::PayloadTooLarge {
                size: message.payload.len(),
                maximum: usize::from(u16::MAX),
            }
            .into());
        }
    }
    Ok(messages)
}

pub fn encode_map_template(data_directory: &Path, map_id: u8) -> Result<Message, ServiceError> {
    let data = std::fs::read(
        data_directory
            .join("map")
            .join("tile_map_data")
            .join(map_id.to_string()),
    )?;
    let mut writer = MessageWriter::new();
    writer.write_u8(10);
    writer.write_bytes(&data);
    Ok(writer.into_message(-28))
}

pub fn encode_mob_template(
    data_directory: &Path,
    zoom_level: u8,
    mob_id: u8,
) -> Result<Message, ServiceError> {
    let data = std::fs::read(
        data_directory
            .join("mob")
            .join(format!("x{zoom_level}"))
            .join(mob_id.to_string()),
    )?;
    let mut writer = MessageWriter::new();
    writer.write_u8(mob_id);
    writer.write_bytes(&data);
    Ok(writer.into_message(11))
}

#[allow(dead_code)]
fn encode_item_chunk(
    items: &[&ItemTemplate],
    mode: u8,
    start: usize,
    end: usize,
) -> Result<Message, ServiceError> {
    encode_item_chunk_with(items, mode, start, end, ITEM_VERSION)
}

fn encode_item_chunk_with(
    items: &[&ItemTemplate],
    mode: u8,
    start: usize,
    end: usize,
    item_version: u8,
) -> Result<Message, ServiceError> {
    let mut writer = MessageWriter::new();
    writer.write_u8(8);
    writer.write_u8(item_version);
    writer.write_u8(mode);
    if mode == 1 {
        writer.write_u16(java_u16(end));
    } else {
        writer.write_u16(java_u16(start));
        writer.write_u16(java_u16(end));
    }
    for item in items {
        writer.write_i8(item.item_type);
        writer.write_i8(item.gender);
        writer.write_utf(&item.name)?;
        writer.write_utf(&item.description)?;
        writer.write_i8(item.level);
        writer.write_i32(item.power_required);
        writer.write_i16(item.icon_id);
        writer.write_i16(item.part);
        writer.write_bool(item.is_up_to_up);
    }
    Ok(writer.into_message(-28))
}

fn write_skill_level(writer: &mut MessageWriter, level: &SkillLevel) -> Result<(), ServiceError> {
    writer.write_i16(level.skill_id);
    writer.write_u8(level.point);
    writer.write_i64(level.power_required);
    writer.write_i16(java_i16_i64(level.mana_use));
    writer.write_i32(java_i32_u64(level.cooldown_ms));
    writer.write_i16(java_i16_i32(level.dx));
    writer.write_i16(java_i16_i32(level.dy));
    writer.write_u8(java_u8_i32(level.max_fight));
    writer.write_i16(java_i16_i64(level.damage));
    writer.write_i16(level.price);
    writer.write_utf(&level.more_info)?;
    Ok(())
}

fn write_empty_skill(writer: &mut MessageWriter, skill_id: i16) -> Result<(), ServiceError> {
    writer.write_i16(skill_id);
    writer.write_u8(0);
    writer.write_i64(0);
    writer.write_i16(0);
    writer.write_i32(0);
    writer.write_i16(0);
    writer.write_i16(0);
    writer.write_u8(0);
    writer.write_i16(0);
    writer.write_i16(0);
    writer.write_utf("")?;
    Ok(())
}

fn java_u8(value: usize) -> u8 {
    value.to_le_bytes()[0]
}

fn java_u8_i16(value: i16) -> u8 {
    value.to_be_bytes()[1]
}

fn java_u8_i32(value: i32) -> u8 {
    value.to_be_bytes()[3]
}

fn java_u16(value: usize) -> u16 {
    let bytes = value.to_be_bytes();
    u16::from_be_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]])
}

fn java_i16_i32(value: i32) -> i16 {
    let bytes = value.to_be_bytes();
    i16::from_be_bytes([bytes[2], bytes[3]])
}

fn java_i16_i64(value: i64) -> i16 {
    let bytes = value.to_be_bytes();
    i16::from_be_bytes([bytes[6], bytes[7]])
}

fn java_i32(value: usize) -> i32 {
    let bytes = value.to_be_bytes();
    i32::from_be_bytes([
        bytes[bytes.len() - 4],
        bytes[bytes.len() - 3],
        bytes[bytes.len() - 2],
        bytes[bytes.len() - 1],
    ])
}

fn java_i32_i64(value: i64) -> i32 {
    let bytes = value.to_be_bytes();
    i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
}

fn java_i32_u64(value: u64) -> i32 {
    let bytes = value.to_be_bytes();
    i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn real_paths() -> (GameCatalog, PathBuf) {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        (GameCatalog::from_nosql_dir(&data).unwrap(), data)
    }

    #[test]
    fn login_catalog_updates_fit_standard_frames() {
        let (catalog, _) = real_paths();
        let mut messages = vec![
            encode_map_update(&catalog).unwrap(),
            encode_skill_update(&catalog).unwrap(),
        ];
        messages.extend(encode_item_updates(&catalog).unwrap());
        for (index, message) in messages.iter().enumerate() {
            assert!(
                message.payload.len() <= usize::from(u16::MAX),
                "catalog update {index}: command {}, subtype {:?}, payload {} exceeds {}",
                message.command,
                &message.payload[..message.payload.len().min(3)],
                message.payload.len(),
                u16::MAX,
            );
        }
    }

    #[test]
    fn item_updates_balance_encoded_bytes_and_keep_two_client_cache_chunks() {
        let (mut catalog, _) = real_paths();
        let template = catalog.items[&nro_domain::ItemTemplateId(0)].clone();
        let descriptions = [
            "\0\u{1f409}".repeat(4_300),
            "\0\u{1f409}".repeat(4_300),
            "s".repeat(8_000),
            "s".repeat(8_000),
        ];
        catalog.items.clear();
        for (index, description) in descriptions.iter().enumerate() {
            let mut item = template.clone();
            item.id = nro_domain::ItemTemplateId(i16::try_from(index).unwrap());
            item.description = description.clone();
            catalog.items.insert(item.id, item);
        }
        let messages = encode_item_updates_with(&catalog, 77).unwrap();
        assert_eq!(messages.len(), 4);
        for (message, (mode, start, end)) in messages[2..].iter().zip([(1, 0, 1), (2, 1, 4)]) {
            assert_eq!(message.command, -28);
            assert!(message.payload.len() <= usize::from(u16::MAX));
            let mut reader = message.reader();
            assert_eq!(reader.read_u8().unwrap(), 8);
            assert_eq!(reader.read_u8().unwrap(), 77);
            assert_eq!(reader.read_u8().unwrap(), mode);
            if mode == 2 {
                assert_eq!(usize::from(reader.read_u16().unwrap()), start);
            }
            assert_eq!(usize::from(reader.read_u16().unwrap()), end);
            for description in &descriptions[start..end] {
                assert_eq!(reader.read_i8().unwrap(), template.item_type);
                assert_eq!(reader.read_i8().unwrap(), template.gender);
                assert_eq!(reader.read_utf().unwrap(), template.name);
                assert_eq!(&reader.read_utf().unwrap(), description);
                assert_eq!(reader.read_i8().unwrap(), template.level);
                assert_eq!(reader.read_i32().unwrap(), template.power_required);
                assert_eq!(reader.read_i16().unwrap(), template.icon_id);
                assert_eq!(reader.read_i16().unwrap(), template.part);
                assert_eq!(reader.read_bool().unwrap(), template.is_up_to_up);
            }
            assert_eq!(reader.remaining(), 0);
        }

        for item in catalog.items.values_mut() {
            item.description = "s".repeat(34_000);
        }
        assert!(matches!(
            encode_item_updates(&catalog),
            Err(ServiceError::Protocol(
                nro_protocol::ProtocolError::PayloadTooLarge {
                    maximum: 65_535,
                    ..
                }
            ))
        ));

        catalog.items.retain(|id, _| id.0 < 2);
        for item in catalog.items.values_mut() {
            item.name.clear();
            item.description = "s".repeat(if item.id.0 == 0 { 65_514 } else { 65_512 });
        }
        let messages = encode_item_updates(&catalog).unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[2].payload.len(), usize::from(u16::MAX));
        assert_eq!(messages[3].payload.len(), usize::from(u16::MAX));
    }

    #[test]
    fn handshake_and_server_list_match_java_envelopes() {
        assert_eq!(
            encode_resource_version(),
            Message::new(-74, vec![0, 0, 0x7A, 0x68, 0x92])
        );
        let list = encode_server_list("Ngọc Rồng Chill", "game.shademe.io.vn", 14445).unwrap();
        assert_eq!(list.command, -29);
        let mut reader = list.reader();
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(
            reader.read_utf().unwrap(),
            "Ngọc Rồng Chill:game.shademe.io.vn:14445:0,0,0"
        );
        assert_eq!(reader.read_u8().unwrap(), 1);
    }

    #[test]
    fn resource_retry_terminal_keeps_the_client_version_stale() {
        let retry = encode_resource_data_retry();
        assert_eq!(retry.command, -74);
        let mut reader = retry.reader();
        assert_eq!(reader.read_u8().unwrap(), 3);
        assert_eq!(reader.read_i32().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn resource_size_and_stream_count_only_readable_files() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let data = std::env::temp_dir().join(format!(
            "nro-services-resource-files-{}-{unique}",
            std::process::id()
        ));
        let resources = data.join("res").join("x1");
        std::fs::create_dir_all(resources.join("nested")).unwrap();
        std::fs::write(resources.join("alpha"), [1_u8, 2]).unwrap();
        std::fs::write(resources.join("beta"), [3_u8]).unwrap();

        let size = encode_resource_size(&data, 1).unwrap();
        let mut size_reader = size.reader();
        assert_eq!(size_reader.read_u8().unwrap(), 1);
        assert_eq!(size_reader.read_u16().unwrap(), 2);
        let streamed = encode_resource_data(&data, 1).unwrap();
        assert_eq!(streamed.len(), 3);
        assert_eq!(streamed.last(), Some(&encode_resource_data_complete()));

        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn good_child_ticket_template_update_sends_stack_flag_at_correct_client_index() {
        let (catalog, _) = real_paths();
        let template = &catalog.items[&nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID];
        let message = encode_item_chunk_with(&[template], 2, 1194, 1195, ITEM_VERSION).unwrap();
        assert_eq!(message.command, -28);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 8);
        assert_eq!(
            reader.read_u8().unwrap(),
            GameVersions::default().item_version
        );
        assert_eq!(reader.read_u8().unwrap(), 2);
        assert_eq!(reader.read_u16().unwrap(), 1194);
        assert_eq!(reader.read_u16().unwrap(), 1195);
        assert_eq!(reader.read_i8().unwrap(), template.item_type);
        assert_eq!(reader.read_i8().unwrap(), template.gender);
        assert_eq!(reader.read_utf().unwrap(), template.name);
        assert_eq!(reader.read_utf().unwrap(), template.description);
        assert_eq!(reader.read_i8().unwrap(), template.level);
        assert_eq!(reader.read_i32().unwrap(), template.power_required);
        assert_eq!(reader.read_i16().unwrap(), template.icon_id);
        assert_eq!(reader.read_i16().unwrap(), template.part);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn admin_egg_template_update_preserves_sparse_ids_and_existing_client_indices() {
        let (catalog, _) = real_paths();
        let messages = encode_item_updates_with(&catalog, 77).unwrap();
        let mut decoded_count = 0;
        for message in messages.iter().skip(2) {
            assert_eq!(message.command, -28);
            let mut reader = message.reader();
            assert_eq!(reader.read_u8().unwrap(), 8);
            assert_eq!(reader.read_u8().unwrap(), 77);
            let mode = reader.read_u8().unwrap();
            let start = match mode {
                1 => 0,
                2 => usize::from(reader.read_u16().unwrap()),
                _ => panic!("unexpected item template chunk mode"),
            };
            let end = usize::from(reader.read_u16().unwrap());
            assert_eq!(start, decoded_count);
            for index in start..end {
                let observed = (
                    reader.read_i8().unwrap(),
                    reader.read_i8().unwrap(),
                    reader.read_utf().unwrap(),
                    reader.read_utf().unwrap(),
                    reader.read_i8().unwrap(),
                    reader.read_i32().unwrap(),
                    reader.read_i16().unwrap(),
                    reader.read_i16().unwrap(),
                    reader.read_u8().unwrap() != 0,
                );
                if let Some(template) = catalog
                    .items
                    .get(&nro_domain::ItemTemplateId(i16::try_from(index).unwrap()))
                {
                    assert_eq!(
                        observed,
                        (
                            template.item_type,
                            template.gender,
                            template.name.clone(),
                            template.description.clone(),
                            template.level,
                            template.power_required,
                            template.icon_id,
                            template.part,
                            template.is_up_to_up,
                        ),
                        "client item index {index}"
                    );
                } else {
                    assert_eq!(observed.0, -1, "client item index {index}");
                    assert!(observed.2.is_empty());
                    assert!(!observed.8);
                }
                decoded_count += 1;
            }
            assert_eq!(reader.remaining(), 0);
        }
        assert_eq!(decoded_count, 2027);
        assert_eq!(
            catalog.items[&nro_domain::ItemTemplateId(2026)].name,
            "Trứng Admin"
        );
        assert_eq!(
            catalog.items[&nro_domain::TRAINING_ARMOR_5_TEMPLATE_ID].icon_id,
            nro_domain::TRAINING_ARMOR_5_ICON_ID,
        );
    }

    #[test]
    #[ignore = "requires external binary asset pack"]
    fn real_catalog_encodes_complete_update_sequence() {
        let (catalog, data) = real_paths();
        let login = encode_login_bootstrap(&catalog, &data).unwrap();
        assert_eq!(
            login
                .iter()
                .map(|message| message.command)
                .collect::<Vec<_>>(),
            [-77, -93, -28, -31, -82]
        );
        assert_eq!(login[0].payload.len(), usize::from(MAX_SMALL_VERSION) + 2);
        assert_eq!(
            &login[2].payload[..6],
            &[4, DATA_VERSION, MAP_VERSION, SKILL_VERSION, ITEM_VERSION, 0]
        );
        assert_eq!(encode_map_update(&catalog).unwrap().payload[0], 6);
        assert_eq!(encode_map_update(&catalog).unwrap().payload[1], MAP_VERSION);
        assert_eq!(encode_skill_update(&catalog).unwrap().payload[0], 7);
        assert_eq!(
            encode_skill_update(&catalog).unwrap().payload[1],
            SKILL_VERSION
        );
        let item_updates = encode_item_updates(&catalog).unwrap();
        assert_eq!(item_updates.len(), 4);
        assert!(item_updates.iter().all(|message| message.command == -28));
        assert!(
            item_updates
                .iter()
                .all(|message| message.payload[0] == 8 && message.payload[1] == ITEM_VERSION)
        );
        assert_eq!(encode_data_update(&data).unwrap().command, -87);
        assert_eq!(encode_data_update(&data).unwrap().payload[0], DATA_VERSION);
    }

    #[test]
    fn caption_packet_matches_java_gender_order() {
        let (catalog, _) = real_paths();
        for gender in 0..=2 {
            let message = encode_captions(&catalog, gender).unwrap();
            assert_eq!(message.command, -41);
            let mut reader = message.reader();
            assert_eq!(
                usize::from(reader.read_u8().unwrap()),
                catalog.captions.len()
            );
            for caption in &catalog.captions {
                assert_eq!(reader.read_utf().unwrap(), caption.text_for_gender(gender));
            }
            assert_eq!(reader.remaining(), 0);
        }
    }

    #[test]
    #[ignore = "requires external binary asset pack"]
    fn dynamic_asset_packets_match_java_envelopes() {
        let (_catalog, data) = real_paths();
        let size = encode_resource_size(&data, 1).unwrap();
        let mut size_reader = size.reader();
        assert_eq!(size.command, -74);
        assert_eq!(size_reader.read_u8().unwrap(), 1);
        assert!(size_reader.read_u16().unwrap() > 0);

        let icon = encode_icon_template(&data, 1, 0).unwrap();
        let mut icon_reader = icon.reader();
        assert_eq!(icon.command, -67);
        assert_eq!(icon_reader.read_i32().unwrap(), 0);
        let icon_len = usize::try_from(icon_reader.read_i32().unwrap()).unwrap();
        assert_eq!(icon_reader.remaining(), icon_len);

        let effect = encode_effect_template(&data, 1, 0, 0, 231).unwrap();
        assert_eq!(effect.command, -66);
        let image = encode_image_by_name(&data, 1, "aura_0_0", 0).unwrap();
        assert_eq!(image.command, 66);
        let background = encode_item_background_template(&data, 1, 0).unwrap();
        assert_eq!(background.command, -32);
    }

    #[test]
    fn missing_zoom_icon_falls_back_to_x1() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let data = std::env::temp_dir().join(format!(
            "nro-services-icon-fallback-{}-{unique}",
            std::process::id()
        ));
        let x1 = data.join("icon").join("x1");
        std::fs::create_dir_all(&x1).unwrap();
        let expected = [1_u8, 2, 3, 4];
        std::fs::write(x1.join("42.png"), expected).unwrap();

        let icon = encode_icon_template(&data, 2, 42).unwrap();
        let mut reader = icon.reader();
        assert_eq!(icon.command, -67);
        assert_eq!(reader.read_i32().unwrap(), 42);
        assert_eq!(
            reader.read_i32().unwrap(),
            i32::try_from(expected.len()).unwrap()
        );
        assert_eq!(reader.read_remaining(), expected);
        assert_eq!(reader.remaining(), 0);

        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn missing_effect_zoom_uses_the_closest_available_image() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let data = std::env::temp_dir().join(format!(
            "nro-services-effect-fallback-{}-{unique}",
            std::process::id()
        ));
        let effdata = data.join("effdata");
        let x2 = data.join("effect").join("x2");
        std::fs::create_dir_all(&effdata).unwrap();
        std::fs::create_dir_all(&x2).unwrap();
        let effect_data = [9_u8, 8];
        let effect_image = [1_u8, 2, 3, 4];
        std::fs::write(effdata.join("DataEffect_1027"), effect_data).unwrap();
        std::fs::write(x2.join("ImgEffect_1027.png"), effect_image).unwrap();

        let message = encode_effect_template(&data, 4, 77, 1027, 231).unwrap();
        assert_eq!(message.command, -66);
        assert_eq!(
            message.payload.as_ref(),
            &[0, 77, 0, 0, 0, 2, 9, 8, 0, 0, 0, 0, 4, 1, 2, 3, 4]
        );

        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn dynamic_asset_names_reject_path_traversal() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        assert!(encode_image_by_name(&data, 1, "../secret", 0).is_err());
        assert!(encode_image_by_name(&data, 1, "a/b", 0).is_err());
        assert!(encode_image_by_name_hd(&data, "../secret", 0).is_err());
        assert!(encode_image_by_name_hd(&data, "a/b", 0).is_err());
    }

    #[test]
    fn hd_icon_and_named_image_prefer_x4_and_append_actual_zoom() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let data = std::env::temp_dir().join(format!(
            "nro-services-hd-assets-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(data.join("icon/x4")).unwrap();
        std::fs::create_dir_all(data.join("icon/x2")).unwrap();
        std::fs::create_dir_all(data.join("img_by_name/x4")).unwrap();
        std::fs::create_dir_all(data.join("img_by_name/x2")).unwrap();
        std::fs::write(data.join("icon/x4/100.png"), [10_u8, 20, 30, 40]).unwrap();
        std::fs::write(data.join("icon/x2/100.png"), [1_u8, 2]).unwrap();
        std::fs::write(data.join("icon/x2/101.png"), [5_u8, 6, 7]).unwrap();
        std::fs::write(data.join("img_by_name/x4/aura_0_0.png"), [9_u8, 8, 7]).unwrap();
        std::fs::write(data.join("img_by_name/x2/aura_only_x2.png"), [4_u8, 5]).unwrap();

        let icon_x4 = encode_icon_template_hd(&data, 100).unwrap();
        assert_eq!(icon_x4.command, -67);
        let mut r = nro_protocol::MessageReader::new(&icon_x4.payload);
        assert_eq!(r.read_i32().unwrap(), 100);
        assert_eq!(r.read_i32().unwrap(), 4);
        assert_eq!(r.read_remaining(), &[10, 20, 30, 40, 4]);

        let icon_fallback = encode_icon_template_hd(&data, 101).unwrap();
        let mut r = nro_protocol::MessageReader::new(&icon_fallback.payload);
        assert_eq!(r.read_i32().unwrap(), 101);
        assert_eq!(r.read_i32().unwrap(), 3);
        assert_eq!(r.read_remaining(), &[5, 6, 7, 2]);

        let aura_x4 = encode_image_by_name_hd(&data, "aura_0_0", 4).unwrap();
        assert_eq!(aura_x4.command, 66);
        let mut r = nro_protocol::MessageReader::new(&aura_x4.payload);
        assert_eq!(r.read_utf().unwrap(), "aura_0_0");
        assert_eq!(r.read_u8().unwrap(), 4);
        assert_eq!(r.read_i32().unwrap(), 3);
        assert_eq!(r.read_remaining(), &[9, 8, 7, 4]);

        let aura_fallback = encode_image_by_name_hd(&data, "aura_only_x2", 2).unwrap();
        let mut r = nro_protocol::MessageReader::new(&aura_fallback.payload);
        assert_eq!(r.read_utf().unwrap(), "aura_only_x2");
        assert_eq!(r.read_u8().unwrap(), 2);
        assert_eq!(r.read_i32().unwrap(), 2);
        assert_eq!(r.read_remaining(), &[4, 5, 2]);

        std::fs::remove_dir_all(data).unwrap();
    }
    #[test]
    fn custom_game_versions_are_respected() {
        let custom = GameVersions {
            data_version: 12,
            map_version: 34,
            skill_version: 56,
            item_version: 78,
            resource_version: 123_456,
        };
        assert_eq!(
            encode_resource_version_with(custom.resource_version),
            Message::new(-74, vec![0, 0, 1, 0xE2, 0x40])
        );
        let (catalog, data) = real_paths();
        let versions_msg = encode_game_versions_with(&catalog, custom).unwrap();
        assert_eq!(&versions_msg.payload[..6], &[4, 12, 34, 56, 78, 0]);
        let data_msg = encode_data_update_with(&data, custom.data_version).unwrap();
        assert_eq!(data_msg.payload[0], 12);
        let map_msg = encode_map_update_with(&catalog, custom.map_version).unwrap();
        assert_eq!(map_msg.payload[1], 34);
        let skill_msg = encode_skill_update_with(&catalog, custom.skill_version).unwrap();
        assert_eq!(skill_msg.payload[1], 56);
        let item_msgs = encode_item_updates_with(&catalog, custom.item_version).unwrap();
        assert!(item_msgs.iter().all(|m| m.payload[1] == 78));
    }
}
