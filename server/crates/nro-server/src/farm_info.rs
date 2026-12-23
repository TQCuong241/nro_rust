use nro_content::{LegacyBossCatalog, LegacyBossManifest, LegacyBossPhase};
use nro_data::GameCatalog;
use nro_domain::{CAPSULE_2_TEMPLATE_ID, ItemTemplateId, MapId, is_cold_planet_map};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FarmItem {
    pub id: i16,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropGroup {
    pub label: String,
    pub rate: String,
    pub condition: String,
    pub quantity: String,
    pub items: Vec<FarmItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapCard {
    pub id: i16,
    pub name: String,
    pub mobs: Vec<String>,
    pub drops: Vec<DropGroup>,
}

pub struct BossCard {
    id: i32,
    name: String,
    phase: usize,
    icon_id: Option<i32>,
    maps: Vec<(i16, String)>,
    drops: Vec<DropGroup>,
    notes: Vec<String>,
}

pub struct FarmInfo {
    pub json: String,
    pub revision: u64,
    pub mtime_ms: u64,
    icon_paths: HashMap<i16, PathBuf>,
    boss_icon_paths: HashMap<i32, PathBuf>,
}

fn format_chance_percent(chance: u32) -> String {
    let percent = f64::from(chance) / 10_000.0;
    if (percent - percent.round()).abs() < 1e-6 {
        format!("{:.0}%", percent)
    } else {
        format!("{percent:.4}%")
    }
}

fn format_percent(percent: f64) -> String {
    let digits = format!("{percent:.6}");
    let trimmed = digits.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}%")
}

fn resolve_drop_rules_with_meta(
    data_dir: &Path,
    catalog: &GameCatalog,
) -> (Vec<crate::drop_rules::DropRule>, u64, u64) {
    if nro_database::storage::enabled() {
        return match nro_database::storage::collection_lines("drop_rules").and_then(|lines| {
            crate::drop_rules::parse_drop_rules_ndjson(&lines.join("\n"), Some(catalog))
                .map_err(std::io::Error::other)
        }) {
            Ok(rules) => {
                let revision = rules.values().map(|rule| rule.revision).max().unwrap_or(1);
                (rules.into_values().collect(), revision, revision)
            }
            Err(error) => {
                eprintln!("Cannot read MongoDB drop rules: {error}");
                (Vec::new(), 0, 0)
            }
        };
    }
    let direct = data_dir.join("mongodb/drop_rules.json");
    let candidate = if direct.is_file() {
        Some(direct)
    } else {
        data_dir
            .parent()
            .map(|p| p.join("mongodb/drop_rules.json"))
            .filter(|p| p.is_file())
    };
    if let Some(path) = candidate {
        let mtime_ms = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                match crate::drop_rules::parse_drop_rules_ndjson(&content, Some(catalog)) {
                    Ok(rules) => {
                        let max_rev = rules.values().map(|r| r.revision).max().unwrap_or(1);
                        return (rules.into_values().collect(), max_rev, mtime_ms);
                    }
                    Err(error) => {
                        eprintln!("Error parsing drop_rules.json in FarmInfo: {error}");
                        return (Vec::new(), 0, mtime_ms);
                    }
                }
            }
            Err(error) => {
                eprintln!("Error reading drop_rules.json in FarmInfo: {error}");
                return (Vec::new(), 0, mtime_ms);
            }
        }
    }
    let baseline = crate::drop_rules::baseline_pure_drop_rules();
    (baseline, 1, 0)
}

#[allow(dead_code)]
fn resolve_drop_rules(data_dir: &Path, catalog: &GameCatalog) -> Vec<crate::drop_rules::DropRule> {
    resolve_drop_rules_with_meta(data_dir, catalog).0
}

impl FarmInfo {
    #[must_use]
    pub fn build(catalog: &GameCatalog, data_dir: &Path) -> Self {
        let icon_dir = icon_directory(data_dir);
        let hd_icon_dir = hd_icon_directory(data_dir);
        let (rules, revision, mtime_ms) = resolve_drop_rules_with_meta(data_dir, catalog);
        let maps = build_map_cards(catalog, &rules);
        let bosses = build_boss_cards(catalog, &icon_dir, &rules);
        let json = encode_catalog(&maps, &bosses);
        let icon_paths = catalog
            .items
            .values()
            .filter_map(|item| {
                let path = resolve_icon_asset_path(&hd_icon_dir, &icon_dir, i32::from(item.icon_id))?;
                Some((item.id.0, path))
            })
            .collect();
        let boss_icon_paths = bosses
            .iter()
            .filter_map(|boss| {
                boss.icon_id.and_then(|icon_id| {
                    resolve_icon_asset_path(&hd_icon_dir, &icon_dir, icon_id)
                        .map(|path| (icon_id, path))
                })
            })
            .collect();
        Self {
            json,
            revision,
            mtime_ms,
            icon_paths,
            boss_icon_paths,
        }
    }

    pub fn reload_if_needed(&mut self, catalog: &GameCatalog, data_dir: &Path) -> bool {
        if nro_database::storage::enabled() {
            let updated = Self::build(catalog, data_dir);
            if updated.json != self.json {
                *self = updated;
                return true;
            }
            return false;
        }
        let direct = data_dir.join("mongodb/drop_rules.json");
        let candidate = if direct.is_file() {
            Some(direct)
        } else {
            data_dir
                .parent()
                .map(|p| p.join("mongodb/drop_rules.json"))
                .filter(|p| p.is_file())
        };
        let Some(path) = candidate else {
            return false;
        };
        let current_mtime = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);

        if current_mtime != self.mtime_ms {
            *self = Self::build(catalog, data_dir);
            return true;
        }
        false
    }

    #[must_use]
    pub fn icon_path(&self, item_id: i16) -> Option<&Path> {
        self.icon_paths.get(&item_id).map(PathBuf::as_path)
    }

    #[must_use]
    pub fn boss_icon_path(&self, icon_id: i32) -> Option<&Path> {
        self.boss_icon_paths.get(&icon_id).map(PathBuf::as_path)
    }
}

fn icon_directory(data_dir: &Path) -> PathBuf {
    let direct = data_dir.join("icon/x1");
    if direct.is_dir() {
        return direct;
    }
    data_dir
        .parent()
        .map_or(direct, |parent| parent.join("icon/x1"))
}

fn hd_icon_directory(data_dir: &Path) -> PathBuf {
    let direct = data_dir.join("icon/x4");
    if direct.is_dir() {
        return direct;
    }
    data_dir
        .parent()
        .map_or(direct, |parent| parent.join("icon/x4"))
}

fn resolve_icon_asset_path(hd_icon_dir: &Path, icon_dir: &Path, icon_id: i32) -> Option<PathBuf> {
    if icon_id < 0 {
        return None;
    }
    let file_name = format!("{icon_id}.png");
    let hd = hd_icon_dir.join(&file_name);
    if hd.is_file() {
        return Some(hd);
    }
    let base = icon_dir.join(file_name);
    base.is_file().then_some(base)
}

/// Shared avatar icon overrides for bosses whose legacy `head_avatar`
/// table points to a wrong sprite (e.g. Broly's boot `2892`, Super Broly -> normal Broly `2893`,
/// or Super Cumber -> unrelated portrait `11843`).
#[must_use]
pub fn boss_avatar_override(head_id: i32, name: &str) -> Option<i32> {
    let normalized = name.trim().to_lowercase();
    if head_id == 1725 && normalized == "sơn tinh" {
        Some(3115)
    } else if head_id == 1728 && normalized == "thủy tinh" {
        Some(3116)
    } else if head_id == 294 || normalized.starts_with("super broly") {
        Some(2924)
    } else if head_id == 291 || normalized == "broly" {
        Some(2893)
    } else if head_id == 1314
        || (normalized.contains("cumber")
            && (normalized.contains("super") || normalized.contains("ssj")))
    {
        Some(11530)
    } else if matches!(head_id, 1311 | 1896) || normalized.contains("cumber") {
        Some(11529)
    } else {
        None
    }
}

fn build_map_cards(catalog: &GameCatalog, rules: &[crate::drop_rules::DropRule]) -> Vec<MapCard> {
    let mut maps: Vec<_> = catalog
        .maps
        .values()
        .filter(|map| map.mob_ids.iter().any(|mob| mob.0 != 0))
        .collect();
    maps.sort_unstable_by_key(|map| map.id.0);

    maps.into_iter()
        .map(|map| {
            let mob_ids: BTreeSet<_> = map.mob_ids.iter().map(|mob| mob.0).collect();
            let mobs = mob_ids
                .iter()
                .filter_map(|id| catalog.mobs.get(&nro_domain::MobTemplateId(*id)))
                .map(|mob| mob.name.clone())
                .collect();
            let mut drops = Vec::new();
            for rule in rules.iter().filter(|r| {
                r.enabled
                    && r.source == crate::drop_rules::DropSource::Mob
                    && (r.map_id == Some(map.id.0) || (r.is_global && r.map_id.is_none()))
                    && (r.source_id.is_none()
                        || r.source_id.is_some_and(|id| {
                            i16::try_from(id).is_ok_and(|id_i16| mob_ids.contains(&id_i16))
                        }))
            }) {
                let label = if !rule.description.is_empty() {
                    rule.description.clone()
                } else {
                    "Vật phẩm rơi".to_owned()
                };
                let mut rate = format_chance_percent(rule.chance_per_million);
                let mut condition = if rule.public {
                    "Rơi công khai khi hạ quái."
                } else {
                    "Rơi riêng cho người kết liễu."
                }
                .to_owned();
                if catalog
                    .items
                    .get(&rule.template_id)
                    .is_some_and(nro_services::map_equipment_drops::is_wearable_mob_drop)
                {
                    let multiplier = nro_domain::santa_consumables::EQUIPMENT_DROP_RATE_MULTIPLIER;
                    let percent = f64::from(rule.chance_per_million) / 10_000.0;
                    rate = format!(
                        "{} cơ bản / {} khi dùng vé",
                        format_percent(percent / f64::from(multiplier)),
                        format_percent(percent),
                    );
                    condition.push_str(" Vé rơi trang bị tăng tỷ lệ trong 30 phút.");
                }
                let quantity = if rule.quantity_min == rule.quantity_max {
                    rule.quantity_min.to_string()
                } else {
                    format!("{}-{}", rule.quantity_min, rule.quantity_max)
                };
                push_group(
                    &mut drops,
                    catalog,
                    &label,
                    &[rule.template_id.0],
                    &rate,
                    &condition,
                    &quantity,
                );
            }
            drops.extend(engine_map_drops(catalog, map.id, &mob_ids));
            MapCard {
                id: map.id.0,
                name: map.name.clone(),
                mobs,
                drops,
            }
        })
        .collect()
}

#[must_use]
pub fn engine_map_drops(
    catalog: &GameCatalog,
    map_id: MapId,
    mob_ids: &BTreeSet<i16>,
) -> Vec<DropGroup> {
    let mut drops = Vec::new();
    append_map_specific_drops(catalog, map_id, mob_ids, &mut drops);
    drops
}

#[must_use]
pub fn engine_map_drops_json(catalog: &GameCatalog) -> String {
    let mut json = String::from("{");
    let mut maps: Vec<_> = catalog
        .maps
        .values()
        .filter(|map| map.mob_ids.iter().any(|mob| mob.0 != 0))
        .collect();
    maps.sort_unstable_by_key(|map| map.id.0);

    for (index, map) in maps.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        let mob_ids: BTreeSet<_> = map.mob_ids.iter().map(|mob| mob.0).collect();
        let drops = engine_map_drops(catalog, map.id, &mob_ids);
        let _ = write!(json, "\"{}\":[", map.id.0);
        push_drop_groups(&mut json, &drops);
        json.push(']');
    }
    json.push('}');
    json
}

#[allow(dead_code)]
fn common_mob_complex_drops(catalog: &GameCatalog) -> Vec<DropGroup> {
    let mut groups = Vec::new();
    push_group(
        &mut groups,
        catalog,
        "Pha lê",
        &[441, 442, 443, 444, 445, 446, 447],
        "0.142857% mỗi loại (1% tổng)",
        "Tổng tăng lên 5.95% nếu người hạ có option 110, 3.97% khi tài khoản kích hoạt; hai bonus có thể cộng dồn theo lượt quay độc lập.",
        "1",
    );
    push_group(
        &mut groups,
        catalog,
        "Đá nâng cấp",
        &[220, 221, 222, 223, 224],
        "0.05% mỗi loại (0.25% tổng)",
        "Map Tương Lai thêm lượt 1/300; tài khoản kích hoạt thêm lượt 1/200.",
        "1",
    );
    push_group(
        &mut groups,
        catalog,
        "Vật phẩm hỗ trợ",
        &[861],
        "0.5%",
        "Tài khoản kích hoạt: 1.495% (hai lượt quay 1/200 và 1/100).",
        "1",
    );
    groups
}

fn append_map_specific_drops(
    catalog: &GameCatalog,
    map_id: MapId,
    mob_ids: &BTreeSet<i16>,
    drops: &mut Vec<DropGroup>,
) {
    let equipment_ids: BTreeSet<_> = [
        nro_domain::Gender::Earth,
        nro_domain::Gender::Namek,
        nro_domain::Gender::Saiyan,
    ]
    .into_iter()
    .flat_map(|gender| {
        nro_services::map_equipment_drops::map_equipment_pool(catalog, map_id, gender)
    })
    .map(|id| id.0)
    .collect();
    if !equipment_ids.is_empty() {
        let activation_names: BTreeSet<_> = [
            nro_domain::Gender::Earth,
            nro_domain::Gender::Namek,
            nro_domain::Gender::Saiyan,
        ]
        .into_iter()
        .flat_map(nro_services::map_equipment_drops::map_equipment_activation_options)
        .filter_map(|activation| {
            catalog
                .item_options
                .iter()
                .find(|option| option.id == activation[0])
        })
        .map(|option| option.name.as_str())
        .collect();
        let levels: BTreeSet<_> = equipment_ids
            .iter()
            .filter_map(|id| catalog.items.get(&ItemTemplateId(*id)))
            .map(|item| item.level)
            .collect();
        let activation_rates = levels
            .into_iter()
            .map(|level| {
                let chance =
                    nro_services::map_equipment_drops::map_equipment_activation_basis_points(level);
                let ordinary = nro_services::map_equipment_drops::ACTIVATION_CHANCE_SCALE - chance;
                format!(
                    "cấp {level}: {:.2}% kích hoạt / {:.2}% thường",
                    chance as f64 / 100.0,
                    ordinary as f64 / 100.0
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        let condition = format!(
            "Một lượt quay mỗi quái, áp dụng cả đệ tử. Ngẫu nhiên áo, quần, găng, giày, rada/nhẫn đúng cấp bản đồ và hệ chủ nhân. Khi đã rơi trang bị, tỷ lệ theo cấp món đồ: {activation_rates}. Đây không phải tỷ lệ rơi trang bị trên mỗi quái. Không nhân tỷ lệ bởi cỏ hay may mắn. Mỗi hệ có 6 lựa chọn kích hoạt; các set theo hệ: {}.",
            activation_names.into_iter().collect::<Vec<_>>().join(", "),
        );
        let denominator = nro_services::map_equipment_drops::EQUIPMENT_DROP_DENOMINATOR;
        let normal_denominator = denominator
            * u64::from(nro_domain::santa_consumables::EQUIPMENT_DROP_RATE_MULTIPLIER);
        let rate = format!(
            "{} tổng (1/{normal_denominator}) / {} khi dùng vé (1/{denominator})",
            format_percent(100.0 / normal_denominator as f64),
            format_percent(100.0 / denominator as f64),
        );
        push_group(
            drops,
            catalog,
            "Trang bị theo bản đồ",
            &equipment_ids.into_iter().collect::<Vec<_>>(),
            &rate,
            &condition,
            "1",
        );
    }
    if is_instance_map(map_id) {
        push_group(
            drops,
            catalog,
            "Phần thưởng phụ bản",
            &[889],
            "10%",
            "Chỉ áp dụng trên các map phụ bản được cấu hình.",
            "1",
        );
    }
    if is_porata_map(map_id) {
        push_group(
            drops,
            catalog,
            "Porata hiếm",
            &[934],
            "0.5%",
            "Lượt đầu trong chuỗi Porata.",
            "1-3",
        );
        push_group(
            drops,
            catalog,
            "Porata hiếm",
            &[935],
            "0.4975%",
            "Chỉ quay khi vật phẩm 934 không rơi.",
            "1-3",
        );
        push_group(
            drops,
            catalog,
            "Porata",
            &[933],
            "9.90025%",
            "Chỉ quay khi hai vật phẩm Porata hiếm phía trước không rơi.",
            "1",
        );
    }
    if is_cold_map(map_id) {
        push_group(
            drops,
            catalog,
            "Thức ăn Thần",
            &[663, 664, 665, 666, 667],
            "0.05% mỗi loại (0.25% tổng)",
            "Chủ nhân phải mặc đủ 5 món cấp Thần.",
            "1",
        );
    }
    if is_future_map(map_id) {
        push_group(
            drops,
            catalog,
            "Thức ăn Thần",
            &[663, 664, 665, 666, 667],
            "0.02% mỗi loại (0.1% tổng)",
            "Người kết liễu phải mặc đủ set Thần; tài khoản kích hoạt thêm lượt 1/300.",
            "1",
        );
    }
    if is_plant_planet_map(map_id) {
        push_group(
            drops,
            catalog,
            "Vật phẩm Hành Tinh Thực Vật",
            &[1_066, 1_067, 1_068, 1_069, 1_070],
            "0.02% mỗi loại (0.1% tổng)",
            "Phải tự kết liễu quái và có Nhẫn Thời Gian; tài khoản kích hoạt thêm lượt 1/300.",
            "1",
        );
    }
    if is_cold_planet_map(map_id) {
        push_group(
            drops,
            catalog,
            "Máy dò Capsule cấp 2",
            &[CAPSULE_2_TEMPLATE_ID.0],
            "1,5% cơ bản",
            "Chỉ trên các map lạnh Cold (105-110), phải tự hạ quái và đang bật Máy dò Capsule cấp 2. Mở: 50% vàng 1.000-10.000.000; 40% vật phẩm cấp 2; 10% SPL HP/KI/SD (+2.000/+2.000/+500).",
            "1",
        );
    }
    if mob_ids.iter().any(|id| (58..=65).contains(id)) {
        push_group(
            drops,
            catalog,
            "Máy dò Capsule",
            &[380],
            "15% cơ bản; 23.5% khi kích hoạt",
            "Phải tự hạ quái loại 58-65 và đang bật Máy dò Capsule.",
            "1",
        );
    }
    if mob_ids.iter().any(|id| (1..=3).contains(id)) {
        push_group(
            drops,
            catalog,
            "Nhiệm vụ 2.0",
            &[73],
            "100%",
            "Chỉ khi đang làm đúng nhiệm vụ và người chơi tự kết liễu quái.",
            "1",
        );
    }
    if mob_ids.contains(&10) {
        push_group(
            drops,
            catalog,
            "Nhiệm vụ 8.1",
            &[20],
            "100% cho Xayda; thêm lượt 33.333%",
            "Đúng nhiệm vụ; lượt phụ không áp dụng nếu đệ tử kết liễu.",
            "1-2",
        );
    }
    if mob_ids.contains(&11) || mob_ids.contains(&12) {
        push_group(
            drops,
            catalog,
            "Nhiệm vụ 8.1",
            &[20],
            "100%",
            "Quái 11 dành cho Trái Đất, quái 12 dành cho Namek; phải đúng nhiệm vụ.",
            "1",
        );
    }
    for (mob_id, rate) in [
        (10, "70.370%"),
        (13, "70.370%"),
        (15, "55.556%"),
        (14, "33.333%"),
    ] {
        if mob_ids.contains(&mob_id) {
            push_group(
                drops,
                catalog,
                "Nhiệm vụ truyện tranh",
                &[85],
                rate,
                "Chỉ khi đang làm nhiệm vụ 14.1 và người chơi tự kết liễu.",
                "1",
            );
        }
    }
}

fn build_boss_cards(
    catalog: &GameCatalog,
    icon_dir: &Path,
    rules: &[crate::drop_rules::DropRule],
) -> Vec<BossCard> {
    let legacy = LegacyBossCatalog::from_catalog(catalog);
    let mut cards = Vec::new();
    for manifest in legacy
        .manifests()
        .iter()
        .copied()
        .chain([&crate::roaming_mabu::MANIFEST])
        .chain(crate::custom_world_bosses::ALL_MANIFESTS)
    {
        for (phase_index, phase) in manifest.phases.iter().enumerate() {
            let (mut drops, notes) = boss_reward_groups(catalog, manifest, phase, phase_index);
            for rule in rules.iter().filter(|r| {
                r.enabled
                    && r.source == crate::drop_rules::DropSource::Boss
                    && r.source_id == Some(manifest.legacy_id)
            }) {
                let label = if !rule.description.is_empty() {
                    rule.description.clone()
                } else {
                    "Phần thưởng rơi".to_owned()
                };
                let rate = format_chance_percent(rule.chance_per_million);
                let condition = if rule.public {
                    "Rơi công khai khi Boss bị hạ."
                } else {
                    "Rơi riêng cho người kết liễu."
                };
                let quantity = if rule.quantity_min == rule.quantity_max {
                    rule.quantity_min.to_string()
                } else {
                    format!("{}-{}", rule.quantity_min, rule.quantity_max)
                };
                push_group(
                    &mut drops,
                    catalog,
                    &label,
                    &[rule.template_id.0],
                    &rate,
                    condition,
                    &quantity,
                );
            }
            let map_ids = if manifest.legacy_id == crate::roaming_mabu::BOSS_ID
                || crate::custom_world_bosses::is_custom_boss(manifest.legacy_id)
            {
                crate::roaming_mabu::candidate_maps(catalog)
                    .into_iter()
                    .map(|id| id.0)
                    .collect::<Vec<_>>()
            } else {
                phase
                    .map_ids
                    .iter()
                    .filter_map(|id| i16::try_from(*id).ok())
                    .collect()
            };
            let maps = map_ids
                .into_iter()
                .map(|id| {
                    let name = catalog
                        .maps
                        .get(&MapId(id))
                        .map_or_else(|| format!("Map {id}"), |map| map.name.clone());
                    (id, name)
                })
                .collect();
            cards.push(BossCard {
                id: manifest.legacy_id,
                name: phase.name.to_owned(),
                phase: phase_index + 1,
                icon_id: resolve_boss_icon_id(catalog, phase, icon_dir),
                maps,
                drops,
                notes,
            });
        }
    }
    cards.sort_by(|left, right| {
        is_placeholder_boss_name(&left.name)
            .cmp(&is_placeholder_boss_name(&right.name))
            .then_with(|| left.name.cmp(&right.name))
            .then(left.phase.cmp(&right.phase))
    });
    cards
}

fn is_placeholder_boss_name(name: &str) -> bool {
    matches!(name.trim(), "" | "$")
}

fn resolve_boss_icon_id(
    catalog: &GameCatalog,
    phase: &LegacyBossPhase,
    icon_dir: &Path,
) -> Option<i32> {
    if phase.source_key == crate::roaming_mabu::MANIFEST.phases[0].source_key
        && icon_dir
            .join(format!("{}.png", crate::roaming_mabu::HEAD_ICON_ID))
            .is_file()
    {
        return Some(crate::roaming_mabu::HEAD_ICON_ID);
    }
    let head_id = phase
        .outfit
        .first()
        .copied()
        .filter(|head_id| *head_id >= 0)?;
    if let Some(override_icon) = boss_avatar_override(head_id, phase.name) {
        let hd_exists = icon_dir.parent().is_some_and(|parent| {
            parent
                .join("x4")
                .join(format!("{override_icon}.png"))
                .is_file()
        });
        if hd_exists || icon_dir.join(format!("{override_icon}.png")).is_file() {
            return Some(override_icon);
        }
    }
    let mapped_avatar = catalog.head_avatars.get(&head_id).copied();
    let costume_name = format!("Cải trang {}", phase.name);
    let named_costume = catalog
        .items
        .values()
        .filter(|item| item.name.eq_ignore_ascii_case(&costume_name))
        .map(|item| i32::from(item.icon_id))
        .min();
    let npc_avatar = catalog
        .npcs
        .values()
        .filter(|npc| i32::from(npc.head) == head_id && npc.avatar > 0)
        .map(|npc| i32::from(npc.avatar))
        .min();
    let part_icon = catalog
        .parts
        .get(&head_id)
        .and_then(|part| first_part_image_id(&part.data));

    // Outfit head IDs are part keys, not icon IDs. For incomplete event
    // outfits fall back to the detector itself, never to an unrelated face.
    let detector = catalog
        .items
        .get(&nro_domain::ItemTemplateId(1765))
        .map(|item| i32::from(item.icon_id));
    [
        mapped_avatar,
        named_costume,
        npc_avatar,
        part_icon,
        detector,
    ]
    .into_iter()
    .flatten()
    .find(|&icon_id| {
        icon_id > 0
            && (icon_dir.join(format!("{icon_id}.png")).is_file()
                || icon_dir
                    .parent()
                    .is_some_and(|d| d.join("x4").join(format!("{icon_id}.png")).is_file()))
    })
}

fn first_part_image_id(data: &str) -> Option<i32> {
    let value = data
        .trim_start_matches(|character: char| character == '[' || character.is_ascii_whitespace());
    let end = value
        .find(|character: char| !character.is_ascii_digit() && character != '-')
        .unwrap_or(value.len());
    value.get(..end)?.parse().ok()
}

#[allow(clippy::too_many_lines)]
fn boss_reward_groups(
    catalog: &GameCatalog,
    manifest: &LegacyBossManifest,
    phase: &LegacyBossPhase,
    phase_index: usize,
) -> (Vec<DropGroup>, Vec<String>) {
    let source = manifest.source;
    let mut drops = Vec::new();
    let mut notes = Vec::new();
    match source {
        crate::roaming_mabu::SOURCE => {
            push_group(&mut drops, catalog, "Trứng Mabư", &[568], "30%", "Tỷ lệ cơ bản; nhận bởi người kết liễu boss.", "1");
            push_group(&mut drops, catalog, "Thỏi vàng", &[457], "100%", "Chỉ rơi từ boss, không bật lại rơi từ quái thường.", "1");
            push_group(&mut drops, catalog, "Xu NRO Chill", &[1705], "100%", "Nhận bởi người kết liễu boss.", "10-20");
            push_group(&mut drops, catalog, "Cải trang Mabư nhí", &[1601], "5%", "Vĩnh viễn; tỷ lệ cơ bản, quay độc lập với trứng.", "1");
            notes.push("1 tỷ HP, 20.000 sức đánh. Một boss trên ba hành tinh; đổi map sau mỗi đợt, hồi lại sau 5 phút. Chỉ các map thường có quái từ 1.500 HP. Tỷ lệ vật phẩm hiếm tăng theo may mắn và tỷ lệ rơi đồ.".to_owned());
        }
        crate::custom_world_bosses::VUONG_LAM_SOURCE => {
            push_group(&mut drops, catalog, "Cải trang Vương Lâm", &[1813], "100%", "+30% SD/HP/KI + 5 dòng ngẫu nhiên, HSD 7 ngày tới vĩnh viễn.", "1");
            push_group(&mut drops, catalog, "Ngọc Rồng 1 sao & 2 sao", &[14, 15], "100%", "Rơi cả 2 viên khi hạ Vương Lâm.", "2");
            push_group(&mut drops, catalog, "Vạn Hồn Phiên", &[1814], "50%", "Tích đủ 10.000 quái sẽ tự động hóa thành Nhân Hoàng Cờ.", "1");
            notes.push("1 tỷ HP, xuất hiện cùng Lý Mộ Uyển. Khi mặc Cải trang Vương Lâm + Nhân Hoàng Cờ + đệ tử mặc Cải trang Lý Mộ Uyển sẽ hóa thành Vương Lâm VIP.".to_owned());
        }
        crate::custom_world_bosses::LY_MO_UYEN_SOURCE => {
            push_group(&mut drops, catalog, "Cải trang Lý Mộ Uyển", &[1815], "100%", "+30% SD/HP/KI + 5 dòng ngẫu nhiên, HSD 7 ngày tới vĩnh viễn.", "1");
        }
        crate::custom_world_bosses::LUFFY_SOURCE => {
            push_group(&mut drops, catalog, "Cải trang Luffy Gear 4", &[1817], "100%", "+30% SD/HP/KI + 5 dòng ngẫu nhiên, HSD 7 ngày tới vĩnh viễn.", "1");
        }
        "boss.boss_manifest.Android.Android13"
        | "boss.boss_manifest.Android.Android14"
        | "boss.boss_manifest.Android.Android15" => push_group(
            &mut drops,
            catalog,
            "Vật phẩm thời hạn",
            &[382],
            "15%",
            "Quay một lần khi boss bị hạ.",
            "1",
        ),
        "boss.boss_manifest.Android.Android19"
        | "boss.boss_manifest.Android.DrKore"
        | "boss.boss_manifest.Android.KingKong"
        | "boss.boss_manifest.Android.Pic"
        | "boss.boss_manifest.Android.Poc"
        | "boss.boss_manifest.Cell.XENCON1"
        | "boss.boss_manifest.Cell.XENCON2"
        | "boss.boss_manifest.Cell.XENCON3"
        | "boss.boss_manifest.Cell.XENCON4"
        | "boss.boss_manifest.Cell.XENCON5"
        | "boss.boss_manifest.Cell.XENCON6"
        | "boss.boss_manifest.Cell.XENCON7" => {
            push_group(&mut drops, catalog, "Vật phẩm thời hạn", &[382], "15%", "Quay một lần khi boss bị hạ.", "1");
            push_secret_books(&mut drops, catalog, "10%", "25-50");
        }
        "boss.boss_manifest.Cell.XenBoHung" => {
            push_group(&mut drops, catalog, "Ngọc Rồng", &[16], "100%", "Rơi cố định.", "1");
            push_secret_books(&mut drops, catalog, "10%", "25-50");
        }
        "boss.boss_manifest.Cell.SieuBoHung" => push_secret_books(&mut drops, catalog, "10%", "25-50"),
        "boss.boss_manifest.Black.BlackGoku" => {
            push_group(&mut drops, catalog, "Nhiệm vụ Black Goku", &[992], "100% khi đủ điều kiện", "Chỉ người đang ở nhiệm vụ 31.0 nhận được.", "1");
            append_spirit_equipment_groups(&mut drops, catalog, ["1.5%", "1.35%", "1.575%", "1.1025%", "0.4725%"], "Tổng tỷ lệ ra một món Thần Linh là 15%.");
            push_secret_books(&mut drops, catalog, "10%", "25-50");
        }
        "boss.boss_manifest.Cooler.Cooler" => {
            push_group(&mut drops, catalog, "Phần thưởng Cooler", &[702], "100%", "Rơi cố định.", "1");
            push_group(&mut drops, catalog, "Trang bị Raiti", &[281], "5.230769%", "Gồm nhánh ưu tiên riêng và lượt chọn trong bộ 13 món.", "1");
            push_group(&mut drops, catalog, "Trang bị Raiti", &[233, 237, 241, 245, 249, 253, 257, 261, 265, 269, 273, 277], "1.230769% mỗi món", "Tổng nhánh trang bị là 20%.", "1");
            push_group(&mut drops, catalog, "Vật phẩm thời hạn", &[381, 382, 383, 384, 385], "3.2% mỗi món", "Chỉ quay nhánh này khi nhánh trang bị 20% thất bại.", "1");
        }
        "boss.boss_manifest.Cumber.Cumber" => {
            append_spirit_equipment_groups(&mut drops, catalog, ["1.5%", "1.35%", "1.575%", "1.1025%", "0.4725%"], "Tổng tỷ lệ ra một món Thần Linh là 15%.");
            if phase.outfit.first().copied() == Some(1_311) {
                push_group(&mut drops, catalog, "Trang bị Super Cumber", &[1_274], "100%", "Chỉ phase có đầu 1311.", "1");
            }
        }
        "boss.boss_manifest.Cuong.CuongBro" => {
            append_spirit_equipment_groups(&mut drops, catalog, ["4%", "3.6%", "4.2%", "2.94%", "1.26%"], "Tổng tỷ lệ ra một món Thần Linh là 40%.");
            push_secret_books(&mut drops, catalog, "100%", "25-50");
        }
        "boss.boss_manifest.GoldenFrieza.GoldenFrieza" => {
            push_group(&mut drops, catalog, "Nhánh Hủy Diệt", &[629], "50%", "Nếu trúng nhánh này sẽ kèm các bãi vàng.", "1");
            push_group(&mut drops, catalog, "Vàng", &[76], "50%", "Chỉ trong nhánh Hủy Diệt; tạo 3-10 bãi, mỗi bãi 20.000-30.000.", "3-10 bãi");
            push_group(&mut drops, catalog, "Ngọc", &[77], "50%", "Nhánh còn lại; tạo 3-10 bãi, mỗi bãi 10-20.", "3-10 bãi");
        }
        "boss.boss_manifest.Frieza.Fide" => {
            push_group(&mut drops, catalog, "Ngọc Rồng", &[16, 17, 18, 19], "3.75% mỗi loại", "15% tổng, chọn đều một trong bốn loại.", "1");
            push_standard_boss_bonus(&mut drops, catalog);
        }
        "boss.boss_manifest.GinyuForce.SO1"
        | "boss.boss_manifest.GinyuForce.SO2"
        | "boss.boss_manifest.GinyuForce.SO3"
        | "boss.boss_manifest.GinyuForce.SO4"
        | "boss.boss_manifest.GinyuForce.TDT" => {
            if phase_index != 1 {
                push_standard_boss_bonus(&mut drops, catalog);
            } else {
                notes.push("Phase 2 không quay thưởng boss chuẩn.".to_owned());
            }
        }
        "boss.boss_manifest.Nappa.Kuku"
        | "boss.boss_manifest.Nappa.MapDauDinh"
        | "boss.boss_manifest.Nappa.Rambo" => push_standard_boss_bonus(&mut drops, catalog),
        "boss.boss_manifest.Earth.BUJIN" => push_bojack_groups(&mut drops, catalog, 423, false, true),
        "boss.boss_manifest.Earth.KOGU" => push_bojack_groups(&mut drops, catalog, 424, false, false),
        "boss.boss_manifest.Earth.ZANGYA" => push_bojack_groups(&mut drops, catalog, 425, false, false),
        "boss.boss_manifest.Earth.BIDO" => push_bojack_groups(&mut drops, catalog, 426, false, false),
        "boss.boss_manifest.Earth.BOJACK" => push_bojack_groups(&mut drops, catalog, 427, true, false),
        "boss.boss_manifest.Earth.SUPER_BOJACK" => push_bojack_groups(&mut drops, catalog, 428, true, false),
        "boss.boss_manifest.Commeson.NhanBan" => push_group(&mut drops, catalog, "Phần thưởng Commeson", &[638], "100%", "Rơi cố định.", "1"),
        "boss.boss_manifest.RedRibbonHQ.NinjaAoTim"
        | "boss.boss_manifest.RedRibbonHQ.NinjaClone"
        | "boss.boss_manifest.RedRibbonHQ.RobotVeSi"
        | "boss.boss_manifest.RedRibbonHQ.TrungUyThep"
        | "boss.boss_manifest.RedRibbonHQ.TrungUyTrang" => push_group(&mut drops, catalog, "Ngọc Rồng", &[16, 17, 18, 19, 20], "20% mỗi loại", "Luôn chọn một trong năm loại.", "1"),
        "boss.boss_manifest.RedRibbonHQ.TrungUyXanhLo" => {
            push_group(&mut drops, catalog, "Ngọc Rồng", &[16, 17, 18, 19, 20], "20% mỗi loại", "Luôn chọn một trong năm loại.", "1");
            push_group(&mut drops, catalog, "Phần thưởng Trung Úy Xanh Lơ", &[611], "100%", "Rơi cố định.", "1-2");
        }
        "boss.boss_manifest.SnakeWay.SAIBAMEN" | "boss.boss_manifest.SnakeWay.NADIC" => push_group(&mut drops, catalog, "Ngọc Rồng", &[19], "100%", "Rơi cố định.", "1"),
        "boss.boss_manifest.SnakeWay.CADICH" => {
            push_group(&mut drops, catalog, "Trang bị Cadic", &[459], "50%", "Hai vật phẩm cùng rơi khi trúng nhánh 50%.", "1");
            push_group(&mut drops, catalog, "Phần thưởng Cadic", &[706], "50%", "Hai vật phẩm cùng rơi khi trúng nhánh 50%.", "1");
        }
        "boss.boss_manifest.TreasureUnderSea.TrungUyXanhLo" => push_group(&mut drops, catalog, "Phần thưởng Kho Báu", &[705], "100%", "Rơi cố định.", "1"),
        "boss.boss_manifest.MajinBuu12H.Mabu" => {
            push_group(&mut drops, catalog, "Phần thưởng Mabư 12h", &[521], "100%", "Điểm phụ bản cộng thêm phụ thuộc trạng thái trận Mabư đang chạy.", "2-3");
            notes.push("Phần điểm fightMabu không phải vật phẩm rơi và cần trạng thái phụ bản.".to_owned());
        }
        "boss.boss_manifest.MajinBuu12H.BuiBui"
        | "boss.boss_manifest.MajinBuu12H.BuiBui2"
        | "boss.boss_manifest.MajinBuu12H.Cadic"
        | "boss.boss_manifest.MajinBuu12H.Drabura"
        | "boss.boss_manifest.MajinBuu12H.Drabura2"
        | "boss.boss_manifest.MajinBuu12H.Drabura3"
        | "boss.boss_manifest.MajinBuu12H.Goku"
        | "boss.boss_manifest.MajinBuu12H.Yacon" => notes.push("Boss cộng điểm phụ bản, không có vật phẩm cố định trong bảng thưởng hiện tại.".to_owned()),
        "boss.boss_manifest.MajinBuu14H.Mabu2H" | "boss.boss_manifest.MajinBuu14H.SuperBu" => append_spirit_equipment_groups(&mut drops, catalog, ["1.5%", "1.35%", "1.575%", "1.1025%", "0.4725%"], "Tổng tỷ lệ ra một món Thần Linh là 15%."),
        _ if source.starts_with("boss.boss_manifest.Yardart.") => push_group(&mut drops, catalog, "Phần thưởng Yardrat", &[590], "20%", "Quay một lần khi boss bị hạ.", "1"),
        "boss.boss_manifest.AnTrom.AnTrom" | "boss.boss_manifest.AnTrom.AnTromTV" => notes.push("Vàng chỉ rơi nếu boss đã trộm được vàng trong lúc chiến đấu; số lượng phụ thuộc vàng đã trộm.".to_owned()),
        "boss.boss_manifest.HungVuongEvent.SonTinh" => push_group(&mut drops, catalog, "Trang bị Sơn Tinh", &[422], "100%", "Rơi cố định khi sự kiện hoạt động.", "1"),
        "boss.boss_manifest.HungVuongEvent.ThuyTinh" => push_group(&mut drops, catalog, "Trang bị Thủy Tinh", &[421], "100%", "Rơi cố định khi sự kiện hoạt động.", "1"),
        "boss.boss_manifest.TrungThuEvent.NhatThan" => push_group(&mut drops, catalog, "Trang bị Nhật Thần", &[2_123], "100%", "Rơi cố định khi sự kiện hoạt động.", "1"),
        "boss.boss_manifest.TrungThuEvent.NguyetThan" => push_group(&mut drops, catalog, "Trang bị Nguyệt Thần", &[2_124], "100%", "Rơi cố định khi sự kiện hoạt động.", "1"),
        "boss.boss_manifest.Broly.SuperBroly"
        | "nro.boss.list.Broly.SuperBroly"
        | "nro.boss.list.Broly.SuperBrolyZone0"
        | "nro.boss.list.Broly.SuperBrolyNew" => notes.push("Xuất hiện với HP tối đa ngẫu nhiên từ 1 triệu đến 16 triệu và đầy máu. Sát thương bằng 50% sát thương gốc (gấp 5 lần mức giảm trước đây), dùng tối đa 2 chiêu mỗi giây. Nếu chưa có đệ tử, người kết liễu nhận đệ tử Broly thay vì vật phẩm.".to_owned()),
        "boss.boss_manifest.BossGirf.BossGirf" => notes.push("Thưởng là đệ tử Adr Bãi biển và yêu cầu người chơi đã có đệ tử thường.".to_owned()),
        "boss.boss_manifest.BrolyVip.BrolyVip" => {
            push_group(&mut drops, catalog, "Vật phẩm đặc biệt", &[2026], &format!("{}%", crate::roaming_mabu::EGG_CHANCE_PERCENT), "Tỷ lệ cơ bản bằng trứng Mabư; tăng theo tỷ lệ rơi đồ và may mắn.", "1");
            notes.push("Có cơ hội rơi 1 Trứng Admin cho người kết liễu, không tự thay đệ tử. Sử dụng khi đệ tử Ma Bư đạt 60 tỷ sức mạnh; nếu đã có đệ tử Admin thì cần xác nhận đổi đệ tử mới.".to_owned());
            notes.push("Xuất hiện ngẫu nhiên trong các map đã cấu hình trên Trái Đất, Namec và Xayda, chọn khu ngẫu nhiên từ khu 2 trở lên. Hồi lại sau 2 giờ và đổi map, không cố định tại Đảo Kamê.".to_owned());
        }
        "boss.boss_manifest.DestronGas.DrLychee" | "boss.boss_manifest.DestronGas.Hatchiyack" => notes.push("Thưởng phụ thuộc cấp phụ bản và số người còn sống; hai trạng thái này chưa được nối vào world Rust.".to_owned()),
        "boss.boss_manifest.Broly.Broly" => notes.push("Broly tăng 25% HP tối đa mỗi lần hồi khi dưới 1 triệu HP; từ 1 triệu HP trở lên tăng theo tốc độ thường. Tự hồi 25% HP mỗi 10 giây kể cả khi đứng một mình, sát thương bằng 50% sát thương gốc (gấp 5 lần mức giảm trước đây) và dùng tối đa 2 chiêu mỗi giây. Khi HP tối đa vượt 1 triệu và bị tiêu diệt, Super Broly xuất hiện cùng vị trí với 1 triệu đến 16 triệu HP.".to_owned()),
        _ => notes.push("Không có vật phẩm rơi cố định trong logic boss hiện tại.".to_owned()),
    }
    if phase_index.checked_add(1) == Some(manifest.phases.len())
        && !crate::world_bosses::is_karin_or_training_boss(manifest.legacy_id)
    {
        push_group(&mut drops, catalog, "Capsule Ngọc Rồng Băng", &[nro_data::noel::CAPSULE],
            "20% khi mở Noel", "Chỉ quay ở giai đoạn cuối của boss. Mở nhận đủ bộ 7 viên từ 1 đến 7 sao.", "1");
        if matches!(source, crate::custom_world_bosses::VUONG_LAM_SOURCE | crate::custom_world_bosses::LUFFY_SOURCE | crate::custom_world_bosses::LY_MO_UYEN_SOURCE) {
            let chance = if source == crate::custom_world_bosses::LY_MO_UYEN_SOURCE { "35% ngoài Noel" } else { "50% ngoài Noel" };
            push_group(&mut drops, catalog, "Capsule Bí Ngô", &[1822], chance, "Tạm ngưng khi Noel mở.", "1");
        }
    }
    (drops, notes)
}

fn push_standard_boss_bonus(drops: &mut Vec<DropGroup>, catalog: &GameCatalog) {
    push_group(
        drops,
        catalog,
        "Thưởng boss chuẩn",
        &[1_194],
        "50%",
        "Lượt quay độc lập.",
        "1",
    );
    push_group(
        drops,
        catalog,
        "Mảnh nâng cấp",
        &[748, 749, 750, 751],
        "7.5% mỗi loại (30% tổng)",
        "Chọn đều một trong bốn loại khi trúng lượt 30%.",
        "1",
    );
}

fn push_secret_books(
    drops: &mut Vec<DropGroup>,
    catalog: &GameCatalog,
    rate: &str,
    quantity: &str,
) {
    push_group(
        drops,
        catalog,
        "Mưa Bí Kíp",
        &[1_229],
        rate,
        "Khi trúng sẽ rải nhiều Bí Kíp quanh vị trí boss.",
        quantity,
    );
}

fn push_bojack_groups(
    drops: &mut Vec<DropGroup>,
    catalog: &GameCatalog,
    equipment_id: i16,
    wide: bool,
    fixed_ruby_quantity: bool,
) {
    push_group(
        drops,
        catalog,
        "Mảnh vỡ",
        &[821],
        "66.667% có ít nhất 1",
        "Số bãi được chọn đều từ 0 đến 2; mỗi bãi chứa 1-3 mảnh.",
        "1-3 mỗi bãi; 1-2 bãi",
    );
    let ruby_quantity = if fixed_ruby_quantity {
        "20 mỗi bãi"
    } else if wide {
        "10-20 mỗi bãi"
    } else {
        "1-20 mỗi bãi"
    };
    push_group(
        drops,
        catalog,
        "Hồng ngọc",
        &[77],
        "100%",
        if wide {
            "Rải 6-30 bãi ở hai phía của boss."
        } else {
            "Rải 6-20 bãi ở hai phía của boss."
        },
        ruby_quantity,
    );
    push_group(
        drops,
        catalog,
        "Trang bị Bojack",
        &[equipment_id],
        "100%",
        "Rơi cố định theo từng boss.",
        "1",
    );
}

fn append_spirit_equipment_groups(
    drops: &mut Vec<DropGroup>,
    catalog: &GameCatalog,
    rates: [&str; 5],
    condition: &str,
) {
    push_group(
        drops,
        catalog,
        "Thần Linh - phụ kiện",
        &[561],
        rates[0],
        condition,
        "1",
    );
    push_group(
        drops,
        catalog,
        "Thần Linh - găng",
        &[562, 564, 566],
        &format!("{} mỗi món", rates[1]),
        condition,
        "1",
    );
    push_group(
        drops,
        catalog,
        "Thần Linh - quần",
        &[556, 558, 560],
        &format!("{} mỗi món", rates[2]),
        condition,
        "1",
    );
    push_group(
        drops,
        catalog,
        "Thần Linh - áo",
        &[555, 557, 559],
        &format!("{} mỗi món", rates[3]),
        condition,
        "1",
    );
    push_group(
        drops,
        catalog,
        "Thần Linh - giày",
        &[563, 565, 567],
        &format!("{} mỗi món", rates[4]),
        condition,
        "1",
    );
}

fn push_group(
    groups: &mut Vec<DropGroup>,
    catalog: &GameCatalog,
    label: &str,
    item_ids: &[i16],
    rate: &str,
    condition: &str,
    quantity: &str,
) {
    let items = item_ids
        .iter()
        .filter_map(|id| {
            catalog
                .items
                .get(&ItemTemplateId(*id))
                .map(|item| FarmItem {
                    id: *id,
                    name: item.name.clone(),
                })
        })
        .collect::<Vec<_>>();
    if !items.is_empty() {
        groups.push(DropGroup {
            label: label.to_owned(),
            rate: rate.to_owned(),
            condition: condition.to_owned(),
            quantity: quantity.to_owned(),
            items,
        });
    }
}

fn encode_catalog(maps: &[MapCard], bosses: &[BossCard]) -> String {
    let group_count = maps
        .iter()
        .map(|map| map.drops.len())
        .chain(bosses.iter().map(|boss| boss.drops.len()))
        .sum::<usize>();
    let mut json = String::with_capacity(512 * 1024);
    let _ = write!(
        json,
        "{{\"success\":true,\"summary\":{{\"maps\":{},\"bosses\":{},\"drop_groups\":{}}},\"maps\":[",
        maps.len(),
        bosses.len(),
        group_count
    );
    for (index, map) in maps.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        let _ = write!(json, "{{\"id\":{},\"name\":", map.id);
        push_json_string(&mut json, &map.name);
        json.push_str(",\"mobs\":[");
        push_string_array(&mut json, &map.mobs);
        json.push_str("],\"drops\":[");
        push_drop_groups(&mut json, &map.drops);
        json.push_str("]}");
    }
    json.push_str("],\"bosses\":[");
    for (index, boss) in bosses.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        let _ = write!(json, "{{\"id\":{},\"name\":", boss.id);
        push_json_string(&mut json, &boss.name);
        let _ = write!(json, ",\"phase\":{},\"icon\":", boss.phase);
        if let Some(icon_id) = boss.icon_id {
            let _ = write!(json, "\"/assets/boss-icon/{icon_id}.png\"");
        } else {
            json.push_str("null");
        }
        json.push_str(",\"maps\":[");
        for (map_index, (id, name)) in boss.maps.iter().enumerate() {
            if map_index > 0 {
                json.push(',');
            }
            let _ = write!(json, "{{\"id\":{},\"name\":", id);
            push_json_string(&mut json, name);
            json.push('}');
        }
        json.push_str("],\"drops\":[");
        push_drop_groups(&mut json, &boss.drops);
        json.push_str("],\"notes\":[");
        push_string_array(&mut json, &boss.notes);
        json.push_str("]}");
    }
    json.push_str("]}");
    json
}

pub fn push_drop_groups(json: &mut String, groups: &[DropGroup]) {
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("{\"label\":");
        push_json_string(json, &group.label);
        json.push_str(",\"rate\":");
        push_json_string(json, &group.rate);
        json.push_str(",\"condition\":");
        push_json_string(json, &group.condition);
        json.push_str(",\"quantity\":");
        push_json_string(json, &group.quantity);
        json.push_str(",\"items\":[");
        for (item_index, item) in group.items.iter().enumerate() {
            if item_index > 0 {
                json.push(',');
            }
            let _ = write!(json, "{{\"id\":{},\"name\":", item.id);
            push_json_string(json, &item.name);
            let _ = write!(json, ",\"icon\":\"/assets/item-icon/{}.png\"}}", item.id);
        }
        json.push_str("]}");
    }
}

fn push_string_array(json: &mut String, values: &[String]) {
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        push_json_string(json, value);
    }
}

fn push_json_string(json: &mut String, input: &str) {
    json.push('"');
    for character in input.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            value if value.is_control() => {
                let _ = write!(json, "\\u{:04x}", value as u32);
            }
            value => json.push(value),
        }
    }
    json.push('"');
}

const fn is_cold_map(map_id: MapId) -> bool {
    is_cold_planet_map(map_id)
}

const fn is_future_map(map_id: MapId) -> bool {
    matches!(map_id.0, 92..=94 | 96..=100 | 102 | 103)
}

const fn is_plant_planet_map(map_id: MapId) -> bool {
    matches!(map_id.0, 160..=163)
}

const fn is_porata_map(map_id: MapId) -> bool {
    matches!(map_id.0, 156..=159)
}

const fn is_instance_map(map_id: MapId) -> bool {
    matches!(map_id.0, 53..=62 | 135..=138 | 141..=144 | 147..=149 | 151..=152)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_two_guide_is_on_all_cold_maps_and_nowhere_else() {
        let mut catalog = GameCatalog::default();
        catalog.items.insert(
            CAPSULE_2_TEMPLATE_ID,
            nro_data::ItemTemplate {
                id: CAPSULE_2_TEMPLATE_ID,
                name: "Viên Capsule kì bí cấp 2".to_owned(),
                item_type: 27,
                gender: 3,
                description: String::new(),
                level: 2,
                power_required: 0,
                icon_id: nro_domain::CAPSULE_2_ICON_ID,
                part: -1,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
        for map_id in 0..=200 {
            let mut groups = Vec::new();
            append_map_specific_drops(&catalog, MapId(map_id), &BTreeSet::new(), &mut groups);
            let capsule = groups.iter().find(|group| {
                group
                    .items
                    .iter()
                    .any(|item| item.id == CAPSULE_2_TEMPLATE_ID.0)
            });
            assert_eq!(capsule.is_some(), (105..=110).contains(&map_id));
            if let Some(capsule) = capsule {
                assert_eq!(capsule.rate, "1,5% cơ bản");
                assert!(capsule.condition.contains("1.000-10.000.000"));
                assert!(capsule.condition.contains("+500"));
            }
        }
    }

    #[test]
    fn map_activation_drop_guide_lists_normal_and_ticket_rates_and_supported_sets() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let mut drops = Vec::new();
        append_map_specific_drops(&catalog, MapId(1), &BTreeSet::new(), &mut drops);
        let activation = drops
            .iter()
            .find(|group| group.label == "Trang bị theo bản đồ")
            .unwrap();
        assert_eq!(activation.rate, "0.01% tổng (1/10000) / 1% khi dùng vé (1/100)");
        for option_id in [233, 237, 241, 245, 252] {
            let option = catalog
                .item_options
                .iter()
                .find(|option| option.id == option_id)
                .unwrap();
            assert!(
                activation.condition.contains(&option.name),
                "{}",
                option.name
            );
        }
        assert!(activation.condition.contains("Mỗi hệ có 6 lựa chọn"));
        assert!(
            activation
                .condition
                .contains("100.00% kích hoạt / 0.00% thường")
        );
    }

    #[test]
    fn map_equipment_guide_separates_tier_activation_ratios_from_total_drop_rate() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        for (map, expected) in [
            (67, "cấp 9: 70.00% kích hoạt / 30.00% thường"),
            (72, "cấp 10: 56.25% kích hoạt / 43.75% thường"),
            (77, "cấp 11: 42.50% kích hoạt / 57.50% thường"),
            (77, "cấp 12: 28.75% kích hoạt / 71.25% thường"),
            (105, "cấp 13: 15.00% kích hoạt / 85.00% thường"),
        ] {
            let mut drops = Vec::new();
            append_map_specific_drops(&catalog, MapId(map), &BTreeSet::new(), &mut drops);
            let equipment = drops
                .iter()
                .find(|group| group.label == "Trang bị theo bản đồ")
                .unwrap();
            assert_eq!(equipment.rate, "0.01% tổng (1/10000) / 1% khi dùng vé (1/100)");
            assert!(
                equipment.condition.contains(expected),
                "map={map}: {}",
                equipment.condition
            );
            assert!(!equipment.condition.contains("tự có dòng kích hoạt"));
        }
    }

    #[test]
    fn admin_egg_guide_names_the_boss_source_and_actual_usage_requirements() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let bosses = build_boss_cards(&catalog, &icon_directory(&data), &[]);
        let boss = bosses.iter().find(|boss| boss.id == -241003).unwrap();
        let egg = boss
            .drops
            .iter()
            .find(|group| group.items.iter().any(|item| item.id == 2026))
            .unwrap();
        assert_eq!(egg.rate, "30%");
        assert_eq!(egg.quantity, "1");
        assert!(egg.condition.contains("Mabư"));
        assert!(egg.condition.contains("may mắn"));
        assert!(boss.notes.iter().any(|note| note.contains("60 tỷ")));
        assert!(boss.notes.iter().any(|note| note.contains("xác nhận")));
        assert!(boss.notes.iter().any(|note| note.contains("ngẫu nhiên")));
        assert!(
            boss.notes
                .iter()
                .any(|note| note.contains("2 giờ và đổi map"))
        );
    }

    #[test]
    fn full_catalog_produces_searchable_map_boss_and_icon_data() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let farm = FarmInfo::build(&catalog, &data);

        assert!(farm.json.contains("\"name\":\"Đông Karin\""));
        assert!(farm.json.contains("\"name\":\"Cooler\""));
        assert!(farm.json.contains("/assets/item-icon/702.png"));
        assert!(farm.json.contains("/assets/boss-icon/3145.png"));
        assert!(farm.json.contains("Thần Linh"));
        let obsolete_label = ["Thiên", "Sứ"].join(" ");
        assert!(!farm.json.contains(&obsolete_label));
        assert!(farm.icon_path(702).is_some());
        assert!(farm.boss_icon_path(3145).is_some());
    }

    #[test]
    fn roaming_mabu_guide_matches_the_loot_table_and_eligible_home_maps() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let cards = build_boss_cards(&catalog, &icon_directory(&data), &[]);
        let boss = cards
            .iter()
            .find(|boss| boss.id == crate::roaming_mabu::BOSS_ID)
            .unwrap();
        assert_eq!(boss.phase, 1);
        assert_eq!(boss.icon_id, Some(4197));
        let maps = boss
            .maps
            .iter()
            .map(|(id, _)| MapId(*id))
            .collect::<Vec<_>>();
        assert_eq!(maps, crate::roaming_mabu::candidate_maps(&catalog));
        assert!(!maps.is_empty());
        for (item_id, chance, quantity) in [
            (568, "30%", "1"),
            (457, "100%", "1"),
            (1705, "100%", "10-20"),
            (1601, "5%", "1"),
        ] {
            let group = boss
                .drops
                .iter()
                .find(|group| group.items.iter().any(|item| item.id == item_id))
                .unwrap();
            assert_eq!(group.rate, chance);
            assert_eq!(group.quantity, quantity);
        }
    }

    #[test]
    fn every_visible_drop_item_has_an_icon() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let rules = resolve_drop_rules(&data, &catalog);
        let maps = build_map_cards(&catalog, &rules);
        let icon_dir = icon_directory(&data);
        let bosses = build_boss_cards(&catalog, &icon_dir, &rules);

        let items = maps
            .iter()
            .flat_map(|map| &map.drops)
            .chain(bosses.iter().flat_map(|boss| &boss.drops))
            .flat_map(|group| &group.items);
        for item in items {
            let template = catalog.items.get(&ItemTemplateId(item.id)).unwrap();
            let path = icon_dir.join(format!("{}.png", template.icon_id));
            assert!(
                path.is_file(),
                "missing icon for item {} at {}",
                item.id,
                path.display()
            );
        }
    }

    #[test]
    fn boss_icons_use_real_avatar_or_outfit_assets_when_available() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let icon_dir = icon_directory(&data);
        let rules = resolve_drop_rules(&data, &catalog);
        let bosses = build_boss_cards(&catalog, &icon_dir, &rules);
        let bosses_with_icons = bosses
            .iter()
            .filter_map(|boss| boss.icon_id.map(|icon_id| (boss, icon_id)))
            .collect::<Vec<_>>();

        assert_eq!(bosses_with_icons.len(), bosses.len());
        for (boss, icon_id) in bosses_with_icons {
            assert!(
                icon_dir.join(format!("{icon_id}.png")).is_file(),
                "missing icon for boss {} phase {}",
                boss.name,
                boss.phase
            );
        }
    }

    #[test]
    fn placeholder_bosses_at_dong_karin_are_listed_last() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let rules = resolve_drop_rules(&data, &catalog);
        let bosses = build_boss_cards(&catalog, &icon_directory(&data), &rules);
        let first_placeholder = bosses
            .iter()
            .position(|boss| is_placeholder_boss_name(&boss.name))
            .unwrap();

        assert!(first_placeholder > 0);
        assert!(
            bosses[..first_placeholder]
                .iter()
                .all(|boss| !is_placeholder_boss_name(&boss.name))
        );
        assert!(
            bosses[first_placeholder..]
                .iter()
                .all(|boss| is_placeholder_boss_name(&boss.name))
        );
    }

    #[test]
    fn part_icon_parser_reads_the_first_outfit_frame() {
        assert_eq!(first_part_image_id("[[3145,7,0],[3146,4,0]]"), Some(3145));
        assert_eq!(first_part_image_id("  [[-1,0,0]]"), Some(-1));
        assert_eq!(first_part_image_id("[]"), None);
    }

    #[test]
    fn engine_map_drops_json_separates_porata_and_normal_maps() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let catalog = GameCatalog::from_nosql_dir(&data).unwrap();
        let json = engine_map_drops_json(&catalog);

        // Map 156 has Porata drops
        assert!(json.contains(r#""156":["#));
        assert!(json.contains("Porata"));

        // Map 1 (Đồi hoa cúc) does not have Porata
        let map1_start = json.find(r#""1":["#).unwrap();
        let map1_end = json[map1_start..].find(']').unwrap() + map1_start;
        let map1_chunk = &json[map1_start..map1_end];
        assert!(!map1_chunk.contains("Porata"));
    }

    #[test]
    fn broly_super_broly_and_cumber_resolve_explicit_x4_avatars() {
        assert_eq!(boss_avatar_override(291, "Broly"), Some(2893));
        assert_eq!(boss_avatar_override(1359, "Broly"), Some(2893));
        assert_eq!(boss_avatar_override(294, "Super Broly"), Some(2924));
        assert_eq!(boss_avatar_override(294, "Super Broly mới"), Some(2924));
        assert_eq!(boss_avatar_override(1311, "Cumber"), Some(11529));
        assert_eq!(boss_avatar_override(1314, "Super Cumber"), Some(11530));
        assert_eq!(boss_avatar_override(1896, "Cumber"), Some(11529));
        assert_eq!(boss_avatar_override(326, "Siêu Bojack"), None);
        assert_eq!(boss_avatar_override(1725, "Sơn Tinh"), Some(3115));
        assert_eq!(boss_avatar_override(1728, "Thủy Tinh"), Some(3116));

        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let hd_dir = hd_icon_directory(&data);
        let base_dir = icon_directory(&data);
        for id in [2893, 2924, 11529, 11530] {
            let path = resolve_icon_asset_path(&hd_dir, &base_dir, id)
                .expect("boss icon path must exist");
            assert!(
                path.ends_with(format!("x4/{id}.png")) || path.ends_with(format!("x4\\{id}.png")),
                "expected HD x4 path for {id}, got {}",
                path.display()
            );
        }
    }
}
