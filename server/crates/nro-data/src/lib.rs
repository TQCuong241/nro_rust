//! Immutable templates and bootstrap data.

mod admin_egg;
mod aura_charm;
mod beerus_set;
mod cooler_capsule;
mod costume_awakening;
mod mabu_costume;
mod nosql;
mod records;
mod santa_consumables;
pub mod noel;
mod senzu_bean;
mod training_armor;
mod van_hon_phien;
mod world_boss_rewards;

use records::CatalogRecord;

use nro_domain::{
    ItemTemplateId, MAX_EQUIPMENT_STARS, MapId, MobTemplateId, NpcTemplateId, Position,
    SkillTemplateId, is_equipment_star_option,
};
use std::fmt::Write as _;
use std::{collections::HashMap, fmt, path::Path, path::PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemTemplate {
    pub id: ItemTemplateId,
    pub name: String,
    pub item_type: i8,
    pub gender: i8,
    pub description: String,
    pub level: i8,
    pub power_required: i32,
    pub icon_id: i16,
    pub part: i16,
    pub is_up_to_up: bool,
    pub gold: i64,
    pub gems: i64,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShopTemplate {
    pub id: i16,
    pub npc_id: NpcTemplateId,
    pub tag_name: String,
    pub shop_type: i8,
    pub tabs: Vec<ShopTabTemplate>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShopTabTemplate {
    pub id: i16,
    pub name: String,
    pub index: i16,
    pub offers: Vec<ShopOfferTemplate>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShopOfferTemplate {
    pub item_id: ItemTemplateId,
    pub icon_item_id: ItemTemplateId,
    pub currency_type: i8,
    pub cost: i64,
    pub is_new: bool,
    pub is_sell: bool,
    pub options: Vec<ShopItemOption>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShopItemOption {
    pub option_id: i16,
    pub param: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillTemplate {
    pub class_id: i8,
    pub id: SkillTemplateId,
    pub name: String,
    pub max_point: i8,
    pub mana_use_type: i8,
    pub skill_type: i8,
    pub icon_id: i16,
    pub damage_info: String,
    pub slot: i16,
    pub levels: Vec<SkillLevel>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillLevel {
    pub skill_id: i16,
    pub point: u8,
    pub power_required: i64,
    pub mana_use: i64,
    pub cooldown_ms: u64,
    pub dx: i32,
    pub dy: i32,
    pub max_fight: i32,
    pub damage: i64,
    pub price: i16,
    pub more_info: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MobTemplate {
    pub id: MobTemplateId,
    pub name: String,
    pub hp: i64,
    pub mob_type: i8,
    pub range_move: i16,
    pub speed: i16,
    pub dart_type: i16,
    pub damage_percent: i16,
    pub potential_percent: i16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NpcTemplate {
    pub id: NpcTemplateId,
    pub name: String,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub avatar: i16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskMainTemplate {
    pub id: i16,
    pub name: String,
    pub detail: String,
    pub power_potential_reward: i64,
    pub sub_tasks: Vec<TaskSubTemplate>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskSubTemplate {
    pub name: String,
    pub max_count: i16,
    pub notify: String,
    pub npc_id: i8,
    pub map_id: i16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MapTemplate {
    pub id: MapId,
    pub name: String,
    pub planet: i8,
    pub zones: i16,
    pub max_players_per_zone: i16,
    pub map_type: i8,
    pub bg_type: i8,
    pub tile_id: i8,
    pub bg_id: i8,
    pub mob_spawns: Vec<MobSpawn>,
    pub mob_ids: Vec<MobTemplateId>,
    pub waypoints: Vec<Waypoint>,
    pub npc_spawns: Vec<NpcSpawn>,
    pub npc_ids: Vec<NpcTemplateId>,
    pub effects: Vec<MapEffect>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackgroundItemTemplate {
    pub id: i16,
    pub image_id: i16,
    pub layer: i8,
    pub dx: i16,
    pub dy: i16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemOptionTemplate {
    pub id: i16,
    pub name: String,
    pub option_type: i8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeadFrameSet {
    pub id: i16,
    pub frames: Vec<i16>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MobSpawn {
    pub template_id: MobTemplateId,
    pub level: i8,
    pub max_hp: i64,
    pub position: Position,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Waypoint {
    pub name: String,
    pub min_x: i16,
    pub min_y: i16,
    pub max_x: i16,
    pub max_y: i16,
    pub is_enter: bool,
    pub is_offline: bool,
    pub target_map_id: MapId,
    pub target_position: Position,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NpcSpawn {
    pub template_id: NpcTemplateId,
    pub position: Position,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MapEffect {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CaptionTemplate {
    pub id: i16,
    pub earth: String,
    pub saiyan: String,
    pub namek: String,
    pub power: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PowerLimitTemplate {
    pub id: i16,
    pub power: i64,
    pub hp: i64,
    pub mp: i64,
    pub damage: i64,
    pub defense: i64,
    pub critical: i8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AchievementTemplate {
    pub id: i32,
    pub info1: String,
    pub info2: String,
    pub money: i64,
    pub max_count: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskRangeTemplate {
    pub id: i32,
    pub name: String,
    pub max_count_by_level: [String; 5],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntrinsicTemplate {
    pub id: i32,
    pub name: String,
    pub param_from_1: i32,
    pub param_to_1: i32,
    pub param_from_2: i32,
    pub param_to_2: i32,
    pub icon: i32,
    pub gender: i16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RadarTemplate {
    pub id: i32,
    pub icon_id: i32,
    pub rank: i8,
    pub max: i32,
    pub radar_type: i32,
    pub mob_id: i32,
    pub body: String,
    pub name: String,
    pub info: String,
    pub options: String,
    pub aura_id: i16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventTemplate {
    pub id: i32,
    pub name: String,
    pub data: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FlagBagTemplate {
    pub id: i32,
    pub icon_data: String,
    pub name: String,
    pub gold: i64,
    pub gem: i64,
    pub icon_id: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PartTemplate {
    pub id: i32,
    pub part_type: i32,
    pub data: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OptionTemplate {
    pub id: i64,
    pub name: String,
    pub option_type: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemTypeTemplate {
    pub id: i32,
    pub name: String,
    pub index_body: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShopSellTypeTemplate {
    pub id: i32,
    pub name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RewardTableTemplate {
    pub id: i32,
    pub info: String,
    pub detail: String,
}

impl CaptionTemplate {
    #[must_use]
    pub fn text_for_gender(&self, gender: i8) -> &str {
        match gender {
            1 => &self.namek,
            2 => &self.saiyan,
            _ => &self.earth,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GameCatalog {
    pub noel_active: bool,
    pub items: HashMap<ItemTemplateId, ItemTemplate>,
    pub shops: HashMap<i16, ShopTemplate>,
    pub skills: HashMap<(i8, SkillTemplateId), SkillTemplate>,
    pub mobs: HashMap<MobTemplateId, MobTemplate>,
    pub npcs: HashMap<NpcTemplateId, NpcTemplate>,
    pub maps: HashMap<MapId, MapTemplate>,
    pub tasks: HashMap<i16, TaskMainTemplate>,
    pub background_items: Vec<BackgroundItemTemplate>,
    pub item_options: Vec<ItemOptionTemplate>,
    pub head_frame_sets: Vec<HeadFrameSet>,
    pub captions: Vec<CaptionTemplate>,
    pub caption_powers: Vec<i64>,
    pub power_limits: Vec<PowerLimitTemplate>,
    pub image_frame_counts: HashMap<String, u8>,
    pub static_table_rows: HashMap<String, usize>,
    // Extended legacy tables are typed here so later services do not need to
    // Parse catalog JSON once at startup so request handling only reads typed data.
    pub achievements: HashMap<i32, AchievementTemplate>,
    pub clan_tasks: HashMap<i32, TaskRangeTemplate>,
    pub side_tasks: HashMap<i32, TaskRangeTemplate>,
    pub intrinsics: HashMap<i32, IntrinsicTemplate>,
    pub radars: HashMap<i32, RadarTemplate>,
    pub events: HashMap<i32, EventTemplate>,
    pub flag_bags: HashMap<i32, FlagBagTemplate>,
    pub head_avatars: HashMap<i32, i32>,
    pub parts: HashMap<i32, PartTemplate>,
    pub option_definitions: HashMap<i64, OptionTemplate>,
    pub item_types: HashMap<i32, ItemTypeTemplate>,
    pub shop_sell_types: HashMap<i32, ShopSellTypeTemplate>,
    pub moc_nap: HashMap<i32, RewardTableTemplate>,
    pub moc_nap_top: HashMap<i32, RewardTableTemplate>,
    pub moc_suc_manh: HashMap<i32, RewardTableTemplate>,
    pub moc_suc_manh_top: HashMap<i32, RewardTableTemplate>,
}

enum CatalogSource<'a> {
    ImportFiles(&'a Path),
    MongoDb {
        database: &'a nro_database::MongoDatabase,
        collections: &'a std::collections::HashSet<String>,
    },
}

impl CatalogSource<'_> {
    fn required(&self, table: &str) -> Result<Vec<CatalogRecord>, DataError> {
        self.collection(table, true)
    }

    fn optional(&self, table: &str) -> Result<Vec<CatalogRecord>, DataError> {
        self.collection(table, false)
    }

    fn collection(&self, table: &str, required: bool) -> Result<Vec<CatalogRecord>, DataError> {
        let Self::MongoDb {
            database,
            collections,
        } = self
        else {
            let Self::ImportFiles(directory) = self else {
                unreachable!()
            };
            return nosql::parse_collection(directory, table, required);
        };
        let location = format!("MongoDB:{}/{table}", database.database().name());
        if !collections.contains(table) {
            return if required {
                Err(DataError::MissingCollection(location))
            } else {
                Ok(Vec::new())
            };
        }
        let documents = database
            .read_collection(table)
            .map_err(DataError::Database)?;
        if required && documents.is_empty() {
            return Err(DataError::MissingCollection(format!("{location} is empty")));
        }
        documents
            .iter()
            .enumerate()
            .map(|(index, document)| {
                let json = nro_database::legacy_json(document).map_err(DataError::Database)?;
                nosql::parse_document(Path::new(&location), table, index + 1, &json)
            })
            .collect()
    }
}

impl GameCatalog {
    #[must_use]
    pub fn skill_level(
        &self,
        class_id: i8,
        template_id: SkillTemplateId,
        point: u8,
    ) -> Option<(&SkillTemplate, &SkillLevel)> {
        self.skills
            .get(&(class_id, template_id))
            .and_then(|template| {
                template
                    .levels
                    .iter()
                    .find(|level| level.point == point)
                    .map(|level| (template, level))
            })
    }

    /// Match Java's `SkillUtil.findSkillTemplate`, which searches all three
    /// classes in a fixed order instead of tying a disciple skill to its race.
    #[must_use]
    pub fn skill_level_any_class(
        &self,
        template_id: SkillTemplateId,
        point: u8,
    ) -> Option<(&SkillTemplate, &SkillLevel)> {
        (0..=2).find_map(|class_id| self.skill_level(class_id, template_id, point))
    }

    pub fn validate(&self) -> Result<(), DataError> {
        validate_names(self.items.values().map(|value| value.name.as_str()), "item")?;
        validate_names(
            self.skills.values().map(|value| value.name.as_str()),
            "skill",
        )?;
        validate_names(self.mobs.values().map(|value| value.name.as_str()), "mob")?;
        // Java keeps placeholder NPC rows 79-95 with empty names.
        validate_names(self.maps.values().map(|value| value.name.as_str()), "map")?;
        validate_names(self.tasks.values().map(|value| value.name.as_str()), "task")?;
        validate_names(
            self.tasks
                .values()
                .flat_map(|task| task.sub_tasks.iter().map(|sub_task| sub_task.name.as_str())),
            "sub task",
        )?;
        validate_names(
            self.captions.iter().flat_map(|caption| {
                [
                    caption.earth.as_str(),
                    caption.saiyan.as_str(),
                    caption.namek.as_str(),
                ]
            }),
            "caption",
        )?;

        for map in self.maps.values() {
            if map.zones <= 0 || map.max_players_per_zone <= 0 {
                return Err(DataError::InvalidTemplate {
                    kind: "map",
                    reason: "Giới hạn vùng phải là số dương",
                });
            }
            for mob_id in &map.mob_ids {
                if !self.mobs.contains_key(mob_id) {
                    return Err(DataError::BrokenReference {
                        owner: format!("map {}", map.id),
                        target: format!("mob {mob_id}"),
                    });
                }
            }
            if map
                .mob_spawns
                .iter()
                .any(|spawn| spawn.max_hp <= 0 || spawn.level < 0)
            {
                return Err(DataError::InvalidTemplate {
                    kind: "map mob",
                    reason: "mob hp phải là số dương và level phải là số không âm",
                });
            }
            for npc_id in &map.npc_ids {
                if !self.npcs.contains_key(npc_id) {
                    return Err(DataError::BrokenReference {
                        owner: format!("map {}", map.id),
                        target: format!("npc {npc_id}"),
                    });
                }
            }
            for waypoint in &map.waypoints {
                if waypoint.target_map_id.0 >= 0 && !self.maps.contains_key(&waypoint.target_map_id)
                {
                    return Err(DataError::BrokenReference {
                        owner: format!("map {}", map.id),
                        target: format!("map {}", waypoint.target_map_id),
                    });
                }
            }
        }
        for shop in self.shops.values() {
            if !self.npcs.contains_key(&shop.npc_id) {
                return Err(DataError::BrokenReference {
                    owner: format!("shop {}", shop.id),
                    target: format!("npc {}", shop.npc_id),
                });
            }
            for tab in &shop.tabs {
                for offer in &tab.offers {
                    if !self.items.contains_key(&offer.item_id) {
                        return Err(DataError::BrokenReference {
                            owner: format!("shop {} tab {}", shop.id, tab.id),
                            target: format!("item {}", offer.item_id),
                        });
                    }
                    if offer.icon_item_id.0 != 0 && !self.items.contains_key(&offer.icon_item_id) {
                        return Err(DataError::BrokenReference {
                            owner: format!("shop {} tab {}", shop.id, tab.id),
                            target: format!("icon item {}", offer.icon_item_id),
                        });
                    }
                }
            }
        }
        if self.tasks.values().any(|task| task.sub_tasks.is_empty()) {
            return Err(DataError::InvalidTemplate {
                kind: "task",
                reason: "nhiệm vụ chính phải có ít nhất 1 nhiệm vụ phụ",
            });
        }
        Ok(())
    }

    pub fn from_nosql_dir(data_directory: &Path) -> Result<Self, DataError> {
        let directory = resolve_catalog_directory(data_directory)?;
        Self::from_source(&CatalogSource::ImportFiles(&directory))
    }

    pub fn from_mongodb(database: &nro_database::MongoDatabase) -> Result<Self, DataError> {
        let collections = database
            .collection_names()
            .map_err(DataError::Database)?
            .into_iter()
            .collect();
        let source = CatalogSource::MongoDb {
            database,
            collections: &collections,
        };
        Self::from_source(&source)
    }

    fn from_source(source: &CatalogSource<'_>) -> Result<Self, DataError> {
        let mut catalog = Self::default();

        load_items(source, &mut catalog)?;
        load_skills(source, &mut catalog)?;
        load_mobs(source, &mut catalog)?;
        load_npcs(source, &mut catalog)?;
        load_maps(source, &mut catalog)?;
        load_tasks(source, &mut catalog)?;
        load_shops(source, &mut catalog)?;
        load_client_bootstrap_tables(source, &mut catalog)?;
        load_power_limits(source, &mut catalog)?;
        load_image_frame_counts(source, &mut catalog)?;
        load_extended_static_tables(source, &mut catalog)?;
        load_static_row_counts(source, &mut catalog)?;

        aura_charm::register(&mut catalog)?;
        admin_egg::register(&mut catalog)?;
        training_armor::register(&mut catalog)?;
        beerus_set::register(&mut catalog)?;
        van_hon_phien::register(&mut catalog)?;
        mabu_costume::register(&mut catalog)?;
        senzu_bean::register(&mut catalog)?;
        cooler_capsule::register(&mut catalog)?;
        santa_consumables::register(&mut catalog)?;
        noel::register(&mut catalog)?;
        costume_awakening::register(&mut catalog)?;
        world_boss_rewards::register(&mut catalog)?;
        ensure_kami_time_chamber_portals(&mut catalog);
        ensure_time_ring_planet_maps(&mut catalog);
        catalog.validate()?;
        Ok(catalog)
    }

    fn extended_typed_summary(&self) -> (usize, usize) {
        let counts = [
            self.achievements.len(),
            self.clan_tasks.len(),
            self.side_tasks.len(),
            self.intrinsics.len(),
            self.radars.len(),
            self.events.len(),
            self.flag_bags.len(),
            self.head_avatars.len(),
            self.parts.len(),
            self.option_definitions.len(),
            self.item_types.len(),
            self.shop_sell_types.len(),
            self.moc_nap.len(),
            self.moc_nap_top.len(),
            self.moc_suc_manh.len(),
            self.moc_suc_manh_top.len(),
        ];
        (
            counts.iter().filter(|count| **count > 0).count(),
            counts.iter().sum(),
        )
    }

    #[must_use]
    pub fn summary(&self) -> CatalogSummary {
        let mut checksum = Fnv64::default();
        hash_templates(&mut checksum, &self.items, |item| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                item.id,
                item.name,
                item.item_type,
                item.gender,
                item.description,
                item.level,
                item.power_required,
                item.icon_id,
                item.part,
                item.is_up_to_up,
                item.gold,
                item.gems,
                item.head,
                item.body,
                item.leg
            )
        });
        hash_templates(&mut checksum, &self.shops, serialize_shop);
        hash_templates(&mut checksum, &self.skills, |skill| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}",
                skill.class_id,
                skill.id,
                skill.name,
                skill.max_point,
                skill.icon_id,
                skill.damage_info,
                skill.slot
            )
        });
        hash_templates(&mut checksum, &self.mobs, |mob| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}",
                mob.id, mob.name, mob.hp, mob.mob_type, mob.range_move, mob.speed, mob.dart_type
            )
        });
        hash_templates(&mut checksum, &self.npcs, |npc| {
            format!(
                "{}|{}|{}|{}|{}|{}",
                npc.id, npc.name, npc.head, npc.body, npc.leg, npc.avatar
            )
        });
        hash_templates(&mut checksum, &self.maps, |map| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}",
                map.id,
                map.name,
                map.planet,
                map.zones,
                map.max_players_per_zone,
                map.map_type,
                map.bg_type,
                map.tile_id,
                map.bg_id,
                map.mob_ids,
                map.npc_ids
            )
        });
        hash_templates(&mut checksum, &self.tasks, serialize_task);
        let (extended_typed_groups, extended_typed_rows) = self.extended_typed_summary();
        CatalogSummary {
            items: self.items.len(),
            shops: self.shops.len(),
            shop_tabs: self.shops.values().map(|shop| shop.tabs.len()).sum(),
            shop_offers: self
                .shops
                .values()
                .flat_map(|shop| shop.tabs.iter())
                .map(|tab| tab.offers.len())
                .sum(),
            skills: self.skills.len(),
            skill_levels: self.skills.values().map(|skill| skill.levels.len()).sum(),
            mobs: self.mobs.len(),
            npcs: self.npcs.len(),
            maps: self.maps.len(),
            tasks: self.tasks.len(),
            task_subs: self.tasks.values().map(|task| task.sub_tasks.len()).sum(),
            background_items: self.background_items.len(),
            item_options: self.item_options.len(),
            head_frame_sets: self.head_frame_sets.len(),
            captions: self.captions.len(),
            static_tables: self.static_table_rows.len(),
            static_rows: self.static_table_rows.values().sum(),
            extended_typed_groups,
            extended_typed_rows,
            fnv1a64: checksum.0,
        }
    }
}

fn resolve_catalog_directory(data_directory: &Path) -> Result<PathBuf, DataError> {
    let mut candidates = vec![
        data_directory.join("mongodb"),
        data_directory.to_path_buf(),
        data_directory.join("../../data/mongodb"),
        data_directory.join("../../../data/mongodb"),
    ];
    if let Some(override_dir) = std::env::var_os("NRO_TEST_CATALOG_DIR") {
        let base = PathBuf::from(override_dir);
        candidates.push(base.join("mongodb"));
        candidates.push(base);
    }
    candidates
        .into_iter()
        .find(|directory| directory.join("item_template.json").is_file())
        .ok_or_else(|| {
            DataError::MissingDirectory(format!(
                "Không tìm thấy data tại {}",
                data_directory.display()
            ))
        })
}

fn serialize_shop(shop: &ShopTemplate) -> String {
    let mut serialized = format!(
        "{}|{}|{}|{}",
        shop.id, shop.npc_id, shop.tag_name, shop.shop_type
    );
    for tab in &shop.tabs {
        write!(&mut serialized, "|{}|{}|{}", tab.id, tab.name, tab.index)
            .expect("Không thể ghi dữ liệu checksum của shop");
        for offer in &tab.offers {
            write!(
                &mut serialized,
                "|{}|{}|{}|{}|{}|{}",
                offer.item_id,
                offer.icon_item_id,
                offer.currency_type,
                offer.cost,
                offer.is_new,
                offer.is_sell
            )
            .expect("Không thể ghi dữ liệu checksum của shop");
            for option in &offer.options {
                write!(&mut serialized, "|{}|{}", option.option_id, option.param)
                    .expect("Không thể ghi dữ liệu checksum của shop");
            }
        }
    }
    serialized
}

fn serialize_task(task: &TaskMainTemplate) -> String {
    let mut serialized = format!("{}|{}|{}|{}", task.id, task.name, task.detail, task.power_potential_reward);
    for sub_task in &task.sub_tasks {
        write!(
            &mut serialized,
            "|{}|{}|{}|{}|{}",
            sub_task.name, sub_task.max_count, sub_task.notify, sub_task.npc_id, sub_task.map_id
        )
        .expect("Không thể ghi dữ liệu checksum của nhiệm vụ");
    }
    serialized
}

fn load_items(source: &CatalogSource<'_>, catalog: &mut GameCatalog) -> Result<(), DataError> {
    for insert in source.required("item_template")? {
        for row in &insert.rows {
            let id = ItemTemplateId(insert.i16(row, "id")?);
            let mut description = insert.text(row, "description")?.to_owned();
            if id == nro_domain::van_hon_phien::BANNER_TEMPLATE_ID {
                if !description.trim().is_empty() {
                    description.push('\n');
                } else {
                    description.clear();
                }
                description.push_str(concat!(
                    "Trang bị cùng Cải trang Vương Lâm: +15% HP, KI và sức đánh.",
                    "\nMỗi 1.000 lính hạ khi mặc đủ bộ (tối đa 10.000 lính): +3% HP, KI, sức đánh và sát thương chí mạng,",
                    " +1% chí mạng, hút HP và hút KI.",
                ));
            }
            let template = ItemTemplate {
                id,
                name: insert.text(row, "name")?.to_owned(),
                item_type: insert.i8(row, "type")?,
                gender: insert.i8(row, "gender")?,
                description,
                level: insert.i8(row, "level")?,
                power_required: insert.i32(row, "power_require")?,
                icon_id: insert.i16(row, "icon_id")?,
                part: insert.i16(row, "part")?,
                is_up_to_up: insert.i8(row, "is_up_to_up")? != 0
                    || id == nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID,
                gold: insert.i64(row, "gold")?,
                gems: insert.i64(row, "gem")?,
                head: insert.i16(row, "head")?,
                body: insert.i16(row, "body")?,
                leg: insert.i16(row, "leg")?,
            };
            insert_unique(&mut catalog.items, template.id, template, "item")?;
        }
    }
    Ok(())
}

fn load_skills(source: &CatalogSource<'_>, catalog: &mut GameCatalog) -> Result<(), DataError> {
    for insert in source.required("skill_template")? {
        for row in &insert.rows {
            let template = SkillTemplate {
                class_id: insert.i8(row, "nclass_id")?,
                id: SkillTemplateId(insert.i16(row, "id")?),
                name: insert.text(row, "name")?.to_owned(),
                max_point: insert.i8(row, "max_point")?,
                mana_use_type: insert.i8(row, "mana_use_type")?,
                skill_type: insert.i8(row, "type")?,
                icon_id: insert.i16(row, "icon_id")?,
                damage_info: insert.text(row, "dam_info")?.to_owned(),
                slot: insert.i16(row, "slot")?,
                levels: parse_skill_levels(insert.text(row, "skills")?)?,
            };
            insert_unique(
                &mut catalog.skills,
                (template.class_id, template.id),
                template,
                "skill",
            )?;
        }
    }
    Ok(())
}

fn load_mobs(source: &CatalogSource<'_>, catalog: &mut GameCatalog) -> Result<(), DataError> {
    for insert in source.required("mob_template")? {
        for row in &insert.rows {
            let template = MobTemplate {
                id: MobTemplateId(insert.i16(row, "id")?),
                name: insert.text(row, "name")?.to_owned(),
                hp: insert.i64(row, "hp")?,
                mob_type: insert.i8(row, "type")?,
                range_move: insert.i16(row, "range_move")?,
                speed: insert.i16(row, "speed")?,
                dart_type: insert.i16(row, "dart_type")?,
                damage_percent: insert.i16(row, "percent_dame")?,
                potential_percent: insert.i16(row, "percent_tiem_nang")?,
            };
            insert_unique(&mut catalog.mobs, template.id, template, "mob")?;
        }
    }
    Ok(())
}

fn load_npcs(source: &CatalogSource<'_>, catalog: &mut GameCatalog) -> Result<(), DataError> {
    for insert in source.required("npc_template")? {
        for row in &insert.rows {
            let template = NpcTemplate {
                id: NpcTemplateId(insert.i16(row, "id")?),
                name: insert.text(row, "name")?.to_owned(),
                head: insert.i16(row, "head")?,
                body: insert.i16(row, "body")?,
                leg: insert.i16(row, "leg")?,
                avatar: insert.i16(row, "avatar")?,
            };
            insert_unique(&mut catalog.npcs, template.id, template, "npc")?;
        }
    }
    Ok(())
}

fn load_maps(source: &CatalogSource<'_>, catalog: &mut GameCatalog) -> Result<(), DataError> {
    for insert in source.required("map_template")? {
        for row in &insert.rows {
            let mob_spawns = parse_mob_spawns(insert.text(row, "mobs")?)?;
            let npc_spawns = parse_npc_spawns(insert.text(row, "npcs")?)?;
            let template = MapTemplate {
                id: MapId(insert.i16(row, "id")?),
                name: insert.text(row, "name")?.to_owned(),
                planet: insert.i8(row, "planet_id")?,
                zones: insert.i16(row, "zones")?,
                max_players_per_zone: insert.i16(row, "max_player")?,
                map_type: insert.i8(row, "type")?,
                bg_type: insert.i8(row, "bg_type")?,
                tile_id: insert.i8(row, "tile_id")?,
                bg_id: insert.i8(row, "bg_id")?,
                mob_ids: mob_spawns.iter().map(|spawn| spawn.template_id).collect(),
                mob_spawns,
                waypoints: parse_waypoints(insert.text(row, "waypoints")?)?,
                npc_ids: npc_spawns.iter().map(|spawn| spawn.template_id).collect(),
                npc_spawns,
                effects: parse_map_effects(insert.text(row, "effect")?)?,
            };
            insert_unique(&mut catalog.maps, template.id, template, "map")?;
        }
    }
    let referee = NpcTemplateId(22);
    if catalog.npcs.contains_key(&referee)
        && let Some(arena) = catalog.maps.get_mut(&MapId(130))
        && arena.name == "130"
        && arena.npc_spawns.is_empty()
    {
        arena.name = "Đại hội võ thuật Vũ Trụ".to_owned();
        arena.npc_ids.push(referee);
        arena.npc_spawns.extend([295, 474].map(|x| NpcSpawn {
            template_id: referee,
            position: Position { x, y: 360 },
        }));
    }
    Ok(())
}

fn ensure_kami_time_chamber_portals(catalog: &mut GameCatalog) {
    if !catalog.maps.contains_key(&MapId(49)) {
        return;
    }
    let Some(kami_palace) = catalog.maps.get_mut(&MapId(45)) else {
        return;
    };
    if kami_palace
        .waypoints
        .iter()
        .any(|waypoint| waypoint.target_map_id == MapId(49))
    {
        return;
    }
    // Original SQL (`black_server.sql` map 45) declares two right-edge portals
    // from Thần điện (45) into Phòng tập thời gian (49).
    kami_palace.waypoints.push(Waypoint {
        name: "Phòng tập thời gian".to_owned(),
        min_x: 696,
        min_y: 264,
        max_x: 720,
        max_y: 288,
        is_enter: false,
        is_offline: false,
        target_map_id: MapId(49),
        target_position: Position { x: 48, y: 456 },
    });
    kami_palace.waypoints.push(Waypoint {
        name: "Phòng tập thời gian".to_owned(),
        min_x: 696,
        min_y: 216,
        max_x: 720,
        max_y: 240,
        is_enter: false,
        is_offline: false,
        target_map_id: MapId(49),
        target_position: Position { x: 48, y: 456 },
    });
}

fn ensure_time_ring_planet_maps(catalog: &mut GameCatalog) {
    // Original Plant Planet maps 160..=163 (`black_server.sql`) use tile_set 31 (33 tiles)
    // and background 18 (`b180..b183`). Imported data erroneously had tile_id 37 (22 tiles,
    // marking grass tiles 14..=18 & 22 as solid walls) and bg_id 24.
    for id in 160..=163 {
        if let Some(map) = catalog.maps.get_mut(&MapId(id)) {
            if map.tile_id == 37 {
                map.tile_id = 31;
            }
            if map.bg_id == 24 {
                map.bg_id = 18;
            }
        }
    }
}

fn load_tasks(source: &CatalogSource<'_>, catalog: &mut GameCatalog) -> Result<(), DataError> {
    for insert in source.required("task_main_template")? {
        for row in &insert.rows {
            let template = TaskMainTemplate {
                id: insert.i16(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
                detail: insert.text(row, "detail")?.to_owned(),
                power_potential_reward: main_task_reward(insert.i16(row, "id")?),
                sub_tasks: Vec::new(),
            };
            insert_unique(&mut catalog.tasks, template.id, template, "task")?;
        }
    }
    for insert in source.required("task_sub_template")? {
        for row in &insert.rows {
            let task_id = insert.i16(row, "task_main_id")?;
            let sub_task = TaskSubTemplate {
                name: insert.text(row, "name")?.to_owned(),
                max_count: insert.i16(row, "max_count")?,
                notify: insert.text(row, "notify")?.to_owned(),
                npc_id: insert.i8(row, "npc_id")?,
                map_id: insert.i16(row, "map")?,
            };
            let task =
                catalog
                    .tasks
                    .get_mut(&task_id)
                    .ok_or_else(|| DataError::BrokenReference {
                        owner: format!("nhiệm vụ phụ {task_id}"),
                        target: format!("nhiệm vụ {task_id}"),
                    })?;
            task.sub_tasks.push(sub_task);
        }
    }

    // These markers depend on the NPC and boss placements of this server.
    for (id, index, map, npc) in [
        (4, 0, 2, -1), (4, 1, 9, -1), (4, 2, 16, -1),
        (5, 0, 9, -1), (5, 1, 2, -1), (5, 2, 16, -1),
        (6, 0, 16, -1), (6, 1, 2, -1), (6, 2, 9, -1),
        (8, 1, -10, -1), (14, 1, -11, -1),
        (24, 1, 27, 38), (29, 0, 46, 18),
        (30, 1, 114, -1), (30, 2, 115, -1), (30, 3, 117, -1),
        (30, 4, 118, -1), (30, 5, 119, -1), (30, 6, 120, -1),
        (31, 2, 160, 70), (31, 3, 161, -1), (31, 4, 160, 70),
        (31, 5, 160, 71), (31, 6, 160, 70), (31, 7, 161, -1),
        (31, 8, 161, -1), (31, 9, 160, 70),
    ] {
        if let Some(step) = catalog.tasks.get_mut(&id).and_then(|task| task.sub_tasks.get_mut(index)) {
            step.map_id = map;
            step.npc_id = npc;
            if id == 30 {
                // Each floor has one encounter; the original quest requires one win.
                step.max_count = 1;
            }
            if (id, index) == (31, 8) && step.max_count == 1000 {
                step.name = step.name.replace("10.000", "1.000");
            }
        }
    }
    if let Some(task) = catalog.tasks.get_mut(&12) {
        task.detail = task.detail.replace(
            "Báo cáo với %2 khi bang của bạn\r\ncó từ 5 thành viên trở lên",
            "Gia nhập một bang hội, sau đó báo cáo với %10",
        );
    }
    Ok(())
}

// The imported task tables split requirements from descriptions and omit the
// reward column. These TNSM values follow the current catalog descriptions.
fn main_task_reward(task_id: i16) -> i64 {
    match task_id {
        1 => 500,
        2 => 1_000,
        3 => 2_000,
        4..=6 => 4_000,
        7 => 8_000,
        8 | 10 => 15_000,
        12 => 20_000,
        14 => 80_000,
        15 | 16 => 150_000,
        17 => 200_000,
        18 => 500_000,
        19 => 5_000_000,
        20 => 50_000_000,
        21..=23 => 20_000_000,
        24..=29 => 1_000_000,
        31 => 10_000_000,
        _ => 0,
    }
}

fn load_shops(source: &CatalogSource<'_>, catalog: &mut GameCatalog) -> Result<(), DataError> {
    for insert in source.required("shop")? {
        for row in &insert.rows {
            let shop = ShopTemplate {
                id: insert.i16(row, "id")?,
                npc_id: NpcTemplateId(insert.i16(row, "npc_id")?),
                tag_name: insert.text(row, "tag_name")?.to_owned(),
                shop_type: insert.i8(row, "type_shop")?,
                tabs: Vec::new(),
            };
            insert_unique(&mut catalog.shops, shop.id, shop, "shop")?;
        }
    }
    for insert in source.required("tab_shop")? {
        for row in &insert.rows {
            let shop_id = insert.i16(row, "shop_id")?;
            let tab = ShopTabTemplate {
                id: insert.i16(row, "id")?,
                name: insert.text(row, "tab_name")?.replace("<>", "\n"),
                index: insert.i16(row, "tab_index")?,
                offers: parse_shop_offers(insert.text(row, "items")?)?,
            };
            let shop =
                catalog
                    .shops
                    .get_mut(&shop_id)
                    .ok_or_else(|| DataError::BrokenReference {
                        owner: format!("shop tab {}", tab.id),
                        target: format!("shop {shop_id}"),
                    })?;
            if shop.tabs.iter().any(|existing| existing.id == tab.id) {
                return Err(DataError::DuplicateId {
                    kind: "shop tab",
                    id: tab.id.to_string(),
                });
            }
            shop.tabs.push(tab);
        }
    }
    for shop in catalog.shops.values_mut() {
        shop.tabs.sort_unstable_by_key(|tab| (tab.index, tab.id));
    }
    Ok(())
}

fn load_client_bootstrap_tables(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    load_background_items(source, catalog)?;
    load_item_options(source, catalog)?;
    load_head_frame_sets(source, catalog)?;
    load_caption_powers(source, catalog)
}

fn load_background_items(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.required("bg_item_template")? {
        for row in &insert.rows {
            catalog.background_items.push(BackgroundItemTemplate {
                id: insert.i16(row, "id")?,
                image_id: insert.i16(row, "image_id")?,
                layer: insert.i8(row, "layer")?,
                dx: insert.i16(row, "dx")?,
                dy: insert.i16(row, "dy")?,
            });
        }
    }
    catalog
        .background_items
        .sort_unstable_by_key(|item| item.id);
    Ok(())
}

fn load_item_options(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.required("item_option_template")? {
        for row in &insert.rows {
            catalog.item_options.push(ItemOptionTemplate {
                id: insert.i16(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
                option_type: insert.i8(row, "type")?,
            });
        }
    }
    catalog
        .item_options
        .sort_unstable_by_key(|option| option.id);
    Ok(())
}

fn load_head_frame_sets(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.required("array_head_2_frames")? {
        for row in &insert.rows {
            let frames = extract_numeric_arrays(insert.text(row, "data")?)
                .into_iter()
                .next()
                .unwrap_or_default()
                .into_iter()
                .map(|value| narrow_embedded(value, "array_head_2_frames.data"))
                .collect::<Result<Vec<_>, _>>()?;
            catalog.head_frame_sets.push(HeadFrameSet {
                id: insert.i16(row, "id")?,
                frames,
            });
        }
    }
    catalog.head_frame_sets.sort_unstable_by_key(|set| set.id);
    Ok(())
}

fn load_caption_powers(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.required("caption")? {
        let mut rows: Vec<_> = insert
            .rows
            .iter()
            .map(|row| {
                Ok(CaptionTemplate {
                    id: insert.i16(row, "id")?,
                    earth: insert.text(row, "earth")?.to_owned(),
                    saiyan: insert.text(row, "saiya")?.to_owned(),
                    namek: insert.text(row, "namek")?.to_owned(),
                    power: insert.i64(row, "power")?,
                })
            })
            .collect::<Result<_, DataError>>()?;
        rows.sort_unstable_by_key(|caption| caption.id);
        catalog
            .caption_powers
            .extend(rows.iter().map(|caption| caption.power));
        catalog.captions.extend(rows);
    }
    Ok(())
}

fn load_power_limits(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.required("power_limit")? {
        for row in &insert.rows {
            catalog.power_limits.push(PowerLimitTemplate {
                id: insert.i16(row, "id")?,
                power: insert.i64(row, "power")?,
                hp: insert.i64(row, "hp")?,
                mp: insert.i64(row, "mp")?,
                damage: insert.i64(row, "damage")?,
                defense: insert.i64(row, "defense")?,
                critical: insert.i8(row, "critical")?,
            });
        }
    }
    catalog.power_limits.sort_unstable_by_key(|limit| limit.id);
    Ok(())
}

fn load_image_frame_counts(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.required("img_by_name")? {
        for row in &insert.rows {
            let name = insert.text(row, "name")?.to_owned();
            let frame_count =
                u8::try_from(insert.i16(row, "n_frame")?).map_err(|_| DataError::InvalidValue {
                    table: "img_by_name".to_owned(),
                    column: "n_frame".to_owned(),
                    value: insert.text(row, "n_frame").unwrap_or("NULL").to_owned(),
                })?;
            if catalog
                .image_frame_counts
                .insert(name.clone(), frame_count)
                .is_some()
            {
                return Err(DataError::DuplicateId {
                    kind: "image by name",
                    id: name,
                });
            }
        }
    }
    Ok(())
}

fn load_extended_static_tables(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    load_achievement_templates(source, catalog)?;
    load_range_tasks(source, "clan_task_template", &mut catalog.clan_tasks)?;
    load_range_tasks(source, "side_task_template", &mut catalog.side_tasks)?;
    load_intrinsic_templates(source, catalog)?;
    load_radar_templates(source, catalog)?;
    load_event_templates(source, catalog)?;
    load_flag_bag_templates(source, catalog)?;
    load_head_avatars(source, catalog)?;
    load_part_templates(source, catalog)?;
    load_option_definitions(source, catalog)?;
    load_item_type_templates(source, catalog)?;
    load_shop_sell_type_templates(source, catalog)?;
    load_reward_tables(source, "moc_nap", &mut catalog.moc_nap)?;
    load_reward_tables(source, "moc_nap_top", &mut catalog.moc_nap_top)?;
    load_reward_tables(source, "moc_suc_manh", &mut catalog.moc_suc_manh)?;
    load_reward_tables(source, "moc_suc_manh_top", &mut catalog.moc_suc_manh_top)?;
    Ok(())
}

fn load_achievement_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("achievement_template")? {
        for row in &insert.rows {
            let value = AchievementTemplate {
                id: insert.i32(row, "id")?,
                info1: insert.text(row, "info1")?.to_owned(),
                info2: insert.text(row, "info2")?.to_owned(),
                money: insert.i64(row, "money")?,
                max_count: insert.i64(row, "max_count")?,
            };
            if catalog.achievements.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "achievement",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_intrinsic_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("intrinsic")? {
        for row in &insert.rows {
            let value = IntrinsicTemplate {
                id: insert.i32(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
                param_from_1: insert.i32(row, "param_from_1")?,
                param_to_1: insert.i32(row, "param_to_1")?,
                param_from_2: insert.i32(row, "param_from_2")?,
                param_to_2: insert.i32(row, "param_to_2")?,
                icon: insert.i32(row, "icon")?,
                gender: insert.i16(row, "gender")?,
            };
            if catalog.intrinsics.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "intrinsic",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_radar_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("radar")? {
        for row in &insert.rows {
            let value = RadarTemplate {
                id: insert.i32(row, "id")?,
                icon_id: insert.i32(row, "iconId")?,
                rank: insert.i8(row, "rank")?,
                max: insert.i32(row, "max")?,
                radar_type: insert.i32(row, "type")?,
                mob_id: insert.i32(row, "mob_id")?,
                body: insert.text(row, "body")?.to_owned(),
                name: insert.text(row, "name")?.to_owned(),
                info: insert.text(row, "info")?.to_owned(),
                options: insert.text(row, "options")?.to_owned(),
                aura_id: insert.i16(row, "aura_id")?,
            };
            if catalog.radars.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "radar",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_event_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("event")? {
        for row in &insert.rows {
            let value = EventTemplate {
                id: insert.i32(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
                data: insert.text(row, "data")?.to_owned(),
            };
            if catalog.events.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "event",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_flag_bag_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("flag_bag")? {
        for row in &insert.rows {
            let value = FlagBagTemplate {
                id: insert.i32(row, "id")?,
                icon_data: insert.text(row, "icon_data")?.to_owned(),
                name: insert.text(row, "name")?.to_owned(),
                gold: insert.i64(row, "gold")?,
                gem: insert.i64(row, "gem")?,
                icon_id: insert.i32(row, "icon_id")?,
            };
            if catalog.flag_bags.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "flag bag",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_head_avatars(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("head_avatar")? {
        for row in &insert.rows {
            let head_id = insert.i32(row, "head_id")?;
            let avatar_id = insert.i32(row, "avatar_id")?;
            if catalog.head_avatars.insert(head_id, avatar_id).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "head avatar",
                    id: head_id.to_string(),
                });
            }
        }
    }
    Ok(())
}

fn load_part_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("part")? {
        for row in &insert.rows {
            let value = PartTemplate {
                id: insert.i32(row, "id")?,
                part_type: insert.i32(row, "type")?,
                data: insert.text(row, "data")?.to_owned(),
            };
            if catalog.parts.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "part",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_option_definitions(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("options")? {
        for row in &insert.rows {
            let value = OptionTemplate {
                id: insert.i64(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
                option_type: insert.i64(row, "type")?,
            };
            if catalog.option_definitions.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "option definition",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_item_type_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("type_item")? {
        for row in &insert.rows {
            let value = ItemTypeTemplate {
                id: insert.i32(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
                index_body: insert.i32(row, "index_body")?,
            };
            if catalog.item_types.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "item type",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_shop_sell_type_templates(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for insert in source.optional("type_sell_item_shop")? {
        for row in &insert.rows {
            let value = ShopSellTypeTemplate {
                id: insert.i32(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
            };
            if catalog.shop_sell_types.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "shop sell type",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_range_tasks(
    source: &CatalogSource<'_>,
    table: &str,
    target: &mut HashMap<i32, TaskRangeTemplate>,
) -> Result<(), DataError> {
    for insert in source.optional(table)? {
        for row in &insert.rows {
            let value = TaskRangeTemplate {
                id: insert.i32(row, "id")?,
                name: insert.text(row, "name")?.to_owned(),
                max_count_by_level: [
                    insert.text(row, "max_count_lv1")?.to_owned(),
                    insert.text(row, "max_count_lv2")?.to_owned(),
                    insert.text(row, "max_count_lv3")?.to_owned(),
                    insert.text(row, "max_count_lv4")?.to_owned(),
                    insert.text(row, "max_count_lv5")?.to_owned(),
                ],
            };
            if target.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "range task",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_reward_tables(
    source: &CatalogSource<'_>,
    table: &str,
    target: &mut HashMap<i32, RewardTableTemplate>,
) -> Result<(), DataError> {
    for insert in source.optional(table)? {
        for row in &insert.rows {
            let value = RewardTableTemplate {
                id: insert.i32(row, "id")?,
                info: insert.text(row, "info")?.to_owned(),
                detail: insert.text(row, "detail")?.to_owned(),
            };
            if target.insert(value.id, value).is_some() {
                return Err(DataError::DuplicateId {
                    kind: "reward table",
                    id: insert.text(row, "id")?.to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn load_static_row_counts(
    source: &CatalogSource<'_>,
    catalog: &mut GameCatalog,
) -> Result<(), DataError> {
    for table in STATIC_TABLES {
        let rows = source
            .required(table)?
            .into_iter()
            .map(|insert| insert.rows.len())
            .sum();
        catalog.static_table_rows.insert((*table).to_owned(), rows);
    }
    Ok(())
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CatalogSummary {
    pub items: usize,
    pub shops: usize,
    pub shop_tabs: usize,
    pub shop_offers: usize,
    pub skills: usize,
    pub skill_levels: usize,
    pub mobs: usize,
    pub npcs: usize,
    pub maps: usize,
    pub tasks: usize,
    pub task_subs: usize,
    pub background_items: usize,
    pub item_options: usize,
    pub head_frame_sets: usize,
    pub captions: usize,
    pub static_tables: usize,
    pub static_rows: usize,
    pub extended_typed_groups: usize,
    pub extended_typed_rows: usize,
    pub fnv1a64: u64,
}

const STATIC_TABLES: &[&str] = &[
    "achievement_template",
    "array_head_2_frames",
    "bg_item_template",
    "caption",
    "clan_task_template",
    "flag_bag",
    "head_avatar",
    "img_by_name",
    "intrinsic",
    "item_option_template",
    "item_template",
    "map_template",
    "mob_template",
    "npc_template",
    "part",
    "power_limit",
    "radar",
    "shop",
    "side_task_template",
    "skill_template",
    "tab_shop",
    "task_main_template",
    "task_sub_template",
    "type_item",
    "type_sell_item_shop",
];

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DataDirectorySummary {
    pub files: u64,
    pub bytes: u64,
}

pub fn summarize_data_directory(root: &Path) -> Result<DataDirectorySummary, DataError> {
    if !root.is_dir() {
        return Err(DataError::MissingDirectory(root.display().to_string()));
    }
    let mut summary = DataDirectorySummary::default();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).map_err(DataError::Io)? {
            let entry = entry.map_err(DataError::Io)?;
            let metadata = entry.metadata().map_err(DataError::Io)?;
            if metadata.is_dir() {
                pending.push(entry.path());
            } else if metadata.is_file() {
                summary.files += 1;
                summary.bytes = summary.bytes.saturating_add(metadata.len());
            }
        }
    }
    Ok(summary)
}

fn validate_names<'a>(
    names: impl Iterator<Item = &'a str>,
    kind: &'static str,
) -> Result<(), DataError> {
    if names.into_iter().any(str::is_empty) {
        return Err(DataError::InvalidTemplate {
            kind,
            reason: "empty name",
        });
    }
    Ok(())
}

#[derive(Debug)]
pub enum DataError {
    Io(std::io::Error),
    Database(nro_database::DatabaseError),
    MissingDirectory(String),
    MissingCollection(String),
    NoSql {
        path: String,
        document: usize,
        reason: String,
    },
    InvalidTemplate {
        kind: &'static str,
        reason: &'static str,
    },
    MissingColumn {
        table: String,
        column: String,
    },
    InvalidValue {
        table: String,
        column: String,
        value: String,
    },
    DuplicateId {
        kind: &'static str,
        id: String,
    },
    BrokenReference {
        owner: String,
        target: String,
    },
}

impl fmt::Display for DataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "data I/O error: {error}"),
            Self::Database(error) => error.fmt(formatter),
            Self::MissingDirectory(path) => {
                write!(formatter, "data directory does not exist: {path}")
            }
            Self::MissingCollection(path) => {
                write!(formatter, "NoSQL catalog collection does not exist: {path}")
            }
            Self::NoSql {
                path,
                document,
                reason,
            } => write!(
                formatter,
                "invalid NoSQL document {document} in {path}: {reason}"
            ),
            Self::InvalidTemplate { kind, reason } => {
                write!(formatter, "invalid {kind} template: {reason}")
            }
            Self::MissingColumn { table, column } => {
                write!(formatter, "table {table} is missing column {column}")
            }
            Self::InvalidValue {
                table,
                column,
                value,
            } => write!(formatter, "invalid {table}.{column} value: {value}"),
            Self::DuplicateId { kind, id } => write!(formatter, "duplicate {kind} id {id}"),
            Self::BrokenReference { owner, target } => {
                write!(formatter, "{owner} references missing {target}")
            }
        }
    }
}

impl std::error::Error for DataError {}

fn insert_unique<K, V>(
    values: &mut HashMap<K, V>,
    id: K,
    value: V,
    kind: &'static str,
) -> Result<(), DataError>
where
    K: Copy + Eq + std::hash::Hash + fmt::Debug,
{
    if values.insert(id, value).is_some() {
        return Err(DataError::DuplicateId {
            kind,
            id: format!("{id:?}"),
        });
    }
    Ok(())
}

fn parse_mob_spawns(value: &str) -> Result<Vec<MobSpawn>, DataError> {
    extract_numeric_arrays(value)
        .into_iter()
        .map(|values| {
            if values.len() != 5 {
                return Err(invalid_embedded("map_template", "mobs", value));
            }
            Ok(MobSpawn {
                template_id: MobTemplateId(narrow_embedded(values[0], "mobs.template_id")?),
                level: narrow_embedded(values[1], "mobs.level")?,
                max_hp: values[2],
                position: Position {
                    x: narrow_embedded(values[3], "mobs.x")?,
                    y: narrow_embedded(values[4], "mobs.y")?,
                },
            })
        })
        .collect()
}

fn parse_npc_spawns(value: &str) -> Result<Vec<NpcSpawn>, DataError> {
    extract_numeric_arrays(value)
        .into_iter()
        .map(|values| {
            if values.len() < 3 {
                return Err(invalid_embedded("map_template", "npcs", value));
            }
            Ok(NpcSpawn {
                template_id: NpcTemplateId(narrow_embedded(values[0], "npcs.template_id")?),
                position: Position {
                    x: narrow_embedded(values[1], "npcs.x")?,
                    y: narrow_embedded(values[2], "npcs.y")?,
                },
            })
        })
        .collect()
}

fn parse_waypoints(value: &str) -> Result<Vec<Waypoint>, DataError> {
    let bytes = value.as_bytes();
    let mut waypoints = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = value[cursor..].find("[\"") {
        let start = cursor + relative;
        let name_start = start + 2;
        if bytes.get(name_start) == Some(&b'[') {
            cursor = name_start;
            continue;
        }
        let name_end = value[name_start..]
            .find('"')
            .map(|relative| name_start + relative)
            .ok_or_else(|| invalid_embedded("map_template", "waypoints", value))?;
        let values_start = name_end + 1;
        let values_end = value[values_start..]
            .find(']')
            .map(|relative| values_start + relative)
            .ok_or_else(|| invalid_embedded("map_template", "waypoints", value))?;
        let values: Result<Vec<i64>, _> = value[values_start..values_end]
            .trim_start_matches(',')
            .split(',')
            .map(str::trim)
            .map(str::parse)
            .collect();
        let values = values.map_err(|_| invalid_embedded("map_template", "waypoints", value))?;
        if values.len() != 9 {
            return Err(invalid_embedded("map_template", "waypoints", value));
        }
        waypoints.push(Waypoint {
            name: value[name_start..name_end].to_owned(),
            min_x: narrow_embedded(values[0], "waypoints.min_x")?,
            min_y: narrow_embedded(values[1], "waypoints.min_y")?,
            max_x: narrow_embedded(values[2], "waypoints.max_x")?,
            max_y: narrow_embedded(values[3], "waypoints.max_y")?,
            is_enter: values[4] != 0,
            is_offline: values[5] != 0,
            target_map_id: MapId(narrow_embedded(values[6], "waypoints.target_map")?),
            target_position: Position {
                x: narrow_embedded(values[7], "waypoints.target_x")?,
                y: narrow_embedded(values[8], "waypoints.target_y")?,
            },
        });
        cursor = values_end + 1;
    }
    Ok(waypoints)
}

fn parse_map_effects(value: &str) -> Result<Vec<MapEffect>, DataError> {
    let mut effects = Vec::new();
    let mut cursor = 0;
    while let Some(relative_start) = value[cursor..].find('{') {
        let start = cursor + relative_start;
        let relative_end = value[start..]
            .find('}')
            .ok_or_else(|| invalid_embedded("map_template", "effect", value))?;
        let object = &value[start..=start + relative_end];
        effects.push(MapEffect {
            key: embedded_string(object, "key")?,
            value: embedded_string(object, "value")?,
        });
        cursor = start + relative_end + 1;
    }
    Ok(effects)
}

fn parse_skill_levels(value: &str) -> Result<Vec<SkillLevel>, DataError> {
    let mut levels = Vec::new();
    let mut cursor = 0;
    while let Some(relative_start) = value[cursor..].find('{') {
        let start = cursor + relative_start;
        let relative_end = value[start..]
            .find('}')
            .ok_or_else(|| invalid_embedded("skill_template", "skills", value))?;
        let object = &value[start..=start + relative_end];
        levels.push(SkillLevel {
            skill_id: embedded_number(object, "id")?,
            point: embedded_number(object, "point")?,
            power_required: embedded_number(object, "power_require")?,
            mana_use: embedded_number(object, "mana_use")?,
            cooldown_ms: embedded_number(object, "cool_down")?,
            dx: embedded_number(object, "dx")?,
            dy: embedded_number(object, "dy")?,
            max_fight: embedded_number(object, "max_fight")?,
            damage: embedded_number(object, "damage")?,
            price: embedded_number(object, "price")?,
            more_info: embedded_string(object, "info")?,
        });
        cursor = start + relative_end + 1;
    }
    if levels.is_empty() {
        return Err(invalid_embedded("skill_template", "skills", value));
    }
    Ok(levels)
}

fn parse_shop_offers(value: &str) -> Result<Vec<ShopOfferTemplate>, DataError> {
    let mut offers = Vec::new();
    let mut cursor = 0;
    while let Some((start, end)) = next_json_object(value, cursor) {
        let object = &value[start..=end];
        if object.contains("\"temp_id\"") {
            let options = parse_shop_options(object)?;
            offers.push(ShopOfferTemplate {
                item_id: ItemTemplateId(embedded_number_flexible(object, "temp_id", "tab_shop")?),
                icon_item_id: ItemTemplateId(embedded_number_flexible(
                    object,
                    "item_spec",
                    "tab_shop",
                )?),
                currency_type: embedded_number_flexible(object, "type_sell", "tab_shop")?,
                cost: embedded_number_flexible(object, "cost", "tab_shop")?,
                is_new: embedded_bool_flexible(object, "is_new", "tab_shop")?,
                is_sell: embedded_bool_flexible(object, "is_sell", "tab_shop")?,
                options,
            });
        }
        cursor = end.saturating_add(1);
    }
    if offers.is_empty() {
        return Err(invalid_embedded("tab_shop", "items", value));
    }
    Ok(offers)
}

fn parse_shop_options(object: &str) -> Result<Vec<ShopItemOption>, DataError> {
    let Some(options_key) = object.find("\"options\"") else {
        return Ok(Vec::new());
    };
    let Some(open_relative) = object[options_key..].find('[') else {
        return Err(invalid_embedded("tab_shop", "options", object));
    };
    let open = options_key + open_relative;
    let close = matching_json_delimiter(object, open, b'[', b']')
        .ok_or_else(|| invalid_embedded("tab_shop", "options", object))?;
    let mut options = Vec::new();
    let mut cursor = open + 1;
    while let Some((start, end)) = next_json_object(&object[open..=close], cursor - open) {
        let item = &object[open + start..=open + end];
        let option_id: i16 = embedded_number_flexible(item, "id", "tab_shop")?;
        let mut param: i32 = embedded_number_flexible(item, "param", "tab_shop")?;
        if is_equipment_star_option(option_id) {
            param = param.clamp(0, MAX_EQUIPMENT_STARS);
        }
        options.push(ShopItemOption { option_id, param });
        cursor = open + end + 1;
    }
    Ok(options)
}

fn next_json_object(value: &str, from: usize) -> Option<(usize, usize)> {
    let start = value[from..].find('{')? + from;
    let bytes = value.as_bytes();
    let mut depth = 0_u32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, &byte) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth = depth.saturating_add(1),
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((start, index));
                }
            }
            _ => {}
        }
    }
    None
}

fn matching_json_delimiter(
    value: &str,
    open: usize,
    open_byte: u8,
    close_byte: u8,
) -> Option<usize> {
    let bytes = value.as_bytes();
    let mut depth = 0_u32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, &byte) in bytes.iter().enumerate().skip(open) {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            byte if byte == open_byte => depth = depth.saturating_add(1),
            byte if byte == close_byte => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn embedded_number_flexible<T>(object: &str, key: &str, table: &str) -> Result<T, DataError>
where
    T: std::str::FromStr,
{
    let pattern = format!("\"{key}\"");
    let key_start = object
        .find(&pattern)
        .ok_or_else(|| invalid_embedded(table, key, object))?;
    let bytes = object.as_bytes();
    let mut cursor = key_start + pattern.len();
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b':') {
        return Err(invalid_embedded(table, key, object));
    }
    cursor += 1;
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    let number_start = cursor;
    if bytes.get(cursor) == Some(&b'-') {
        cursor += 1;
    }
    while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
        cursor += 1;
    }
    object[number_start..cursor]
        .parse()
        .map_err(|_| invalid_embedded(table, key, object))
}

fn embedded_bool_flexible(object: &str, key: &str, table: &str) -> Result<bool, DataError> {
    let pattern = format!("\"{key}\"");
    let key_start = object
        .find(&pattern)
        .ok_or_else(|| invalid_embedded(table, key, object))?;
    let bytes = object.as_bytes();
    let mut cursor = key_start + pattern.len();
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b':') {
        return Err(invalid_embedded(table, key, object));
    }
    cursor += 1;
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    if object[cursor..].starts_with("true") {
        Ok(true)
    } else if object[cursor..].starts_with("false") {
        Ok(false)
    } else {
        Err(invalid_embedded(table, key, object))
    }
}

fn embedded_string(object: &str, key: &str) -> Result<String, DataError> {
    let pattern = format!("\"{key}\":");
    let start = object
        .find(&pattern)
        .map(|index| index + pattern.len())
        .ok_or_else(|| invalid_embedded("skill_template", key, object))?;
    let bytes = object.as_bytes();
    let mut cursor = start;
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'"') {
        return Err(invalid_embedded("skill_template", key, object));
    }
    cursor += 1;
    let mut output = Vec::new();
    while let Some(&byte) = bytes.get(cursor) {
        cursor += 1;
        match byte {
            b'\"' => {
                return String::from_utf8(output)
                    .map_err(|_| invalid_embedded("skill_template", key, object));
            }
            b'\\' => {
                let escaped = *bytes
                    .get(cursor)
                    .ok_or_else(|| invalid_embedded("skill_template", key, object))?;
                cursor += 1;
                output.push(match escaped {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'\"' => b'\"',
                    b'\\' => b'\\',
                    other => other,
                });
            }
            other => output.push(other),
        }
    }
    Err(invalid_embedded("skill_template", key, object))
}

fn embedded_number<T>(object: &str, key: &str) -> Result<T, DataError>
where
    T: std::str::FromStr,
{
    let pattern = format!("\"{key}\":");
    let start = object
        .find(&pattern)
        .map(|index| index + pattern.len())
        .ok_or_else(|| invalid_embedded("skill_template", key, object))?;
    let bytes = object.as_bytes();
    let mut cursor = start;
    while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    let number_start = cursor;
    if bytes.get(cursor) == Some(&b'-') {
        cursor += 1;
    }
    while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
        cursor += 1;
    }
    object[number_start..cursor]
        .parse()
        .map_err(|_| invalid_embedded("skill_template", key, object))
}

fn extract_numeric_arrays(value: &str) -> Vec<Vec<i64>> {
    let bytes = value.as_bytes();
    let mut arrays = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'[' {
            cursor += 1;
            continue;
        }
        let mut item_cursor = cursor + 1;
        while bytes.get(item_cursor).is_some_and(u8::is_ascii_whitespace) {
            item_cursor += 1;
        }
        if !bytes
            .get(item_cursor)
            .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'-')
        {
            cursor += 1;
            continue;
        }
        let mut values = Vec::new();
        let mut valid = true;
        loop {
            while bytes.get(item_cursor).is_some_and(u8::is_ascii_whitespace) {
                item_cursor += 1;
            }
            let number_start = item_cursor;
            if bytes.get(item_cursor) == Some(&b'-') {
                item_cursor += 1;
            }
            while bytes.get(item_cursor).is_some_and(u8::is_ascii_digit) {
                item_cursor += 1;
            }
            if let Ok(number) = value[number_start..item_cursor].parse() {
                values.push(number);
            } else {
                valid = false;
                break;
            }
            while bytes.get(item_cursor).is_some_and(u8::is_ascii_whitespace) {
                item_cursor += 1;
            }
            match bytes.get(item_cursor) {
                Some(b',') => item_cursor += 1,
                Some(b']') => {
                    item_cursor += 1;
                    break;
                }
                _ => {
                    valid = false;
                    break;
                }
            }
        }
        if valid {
            arrays.push(values);
            cursor = item_cursor;
        } else {
            cursor += 1;
        }
    }
    arrays
}

fn narrow_embedded<T>(value: i64, field: &str) -> Result<T, DataError>
where
    T: TryFrom<i64>,
{
    T::try_from(value).map_err(|_| invalid_embedded("map_template", field, &value.to_string()))
}

fn invalid_embedded(table: &str, column: &str, value: &str) -> DataError {
    DataError::InvalidValue {
        table: table.to_owned(),
        column: column.to_owned(),
        value: value.to_owned(),
    }
}

fn hash_templates<K, V>(
    checksum: &mut Fnv64,
    values: &HashMap<K, V>,
    serialize: impl Fn(&V) -> String,
) where
    K: Ord,
{
    let mut entries: Vec<_> = values.iter().collect();
    entries.sort_unstable_by_key(|(key, _)| *key);
    for (_, value) in entries {
        checksum.update(serialize(value).as_bytes());
        checksum.update(&[0]);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Fnv64(u64);

impl Default for Fnv64 {
    fn default() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }
}

impl Fnv64 {
    fn update(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_child_tickets_override_legacy_nonstackable_catalog_flag_only_for_1194() {
        let directory = std::env::temp_dir().join(format!(
            "nro-ticket-catalog-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("item_template.json");
        let documents = [1194, 1195]
            .map(|id| {
                format!(
                    r#"{{"_id":{id},"name":"ticket","type":27,"gender":3,"description":"","level":0,"power_require":0,"icon_id":1,"part":-1,"is_up_to_up":0,"gold":0,"gem":0,"head":-1,"body":-1,"leg":-1}}"#
                )
            })
            .join("\n");
        std::fs::write(&path, documents).unwrap();
        let mut catalog = GameCatalog::default();
        let result = load_items(&CatalogSource::ImportFiles(&directory), &mut catalog);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&directory).unwrap();
        result.unwrap();
        assert!(catalog.items[&nro_domain::GOOD_CHILD_TICKET_TEMPLATE_ID].is_up_to_up);
        assert!(!catalog.items[&ItemTemplateId(1195)].is_up_to_up);
    }

    #[test]
    fn empty_catalog_is_valid() {
        assert!(GameCatalog::default().validate().is_ok());
    }

    #[test]
    fn extracts_numeric_arrays_from_java_json_shapes() {
        assert_eq!(
            extract_numeric_arrays(r#"[\"[1,2,200,3,4]\",\"[7,4,5,6,7]\"]"#),
            [vec![1, 2, 200, 3, 4], vec![7, 4, 5, 6, 7]]
        );
        assert_eq!(
            extract_numeric_arrays("[[6,100,200],[77,300,400]]"),
            [vec![6, 100, 200], vec![77, 300, 400]]
        );
    }

    #[test]
    fn shop_options_cap_equipment_stars_at_eight() {
        let options = parse_shop_options(
            r#"{"options":[{"id":107,"param":12},{"id":102,"param":-1},{"id":50,"param":99}]}"#,
        )
        .unwrap();

        assert_eq!(options[0].param, MAX_EQUIPMENT_STARS);
        assert_eq!(options[1].param, 0);
        assert_eq!(options[2].param, 99);
    }

    #[test]
    fn loads_catalog_from_native_nosql_collections() {
        let data_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data_directory).unwrap();

        assert!(catalog.items.contains_key(&ItemTemplateId(194)));
        assert!(catalog.maps.contains_key(&MapId(154)));
    }
}
