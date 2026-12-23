use super::{OpenNpcMenu, OpenNpcMenuContext, RuntimeHandler, SOCIAL_MENU_NPC_ID};
use nro_content::{LegacyBossCatalog, LegacyBossType};
use nro_domain::{ItemTemplateId, NpcTemplateId, PlayerSnapshot};
use nro_network::SessionContext;
use nro_protocol::{Command, Message, MessageWriter, ProtocolError};
use nro_services::encode_npc_menu;
use nro_world::{WorldCommand, WorldEvent, ZoneKey, boss_ginyu_role};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

pub(super) const BOSS_RADAR_TEMPLATE_ID: i16 = 1765;
const BOSSES_PER_PAGE: usize = 5;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum BossRadarGroupKey {
    Boss(i32),
    BlackGoku,
    GinyuForce,
    Frieza,
    Broly,
}

impl BossRadarGroupKey {
    const fn priority(self) -> u8 {
        match self {
            Self::BlackGoku => 0,
            Self::GinyuForce => 1,
            Self::Frieza => 2,
            Self::Broly => 3,
            Self::Boss(_) => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BossRadarMenu {
    List {
        page: usize,
        choices: [Option<BossRadarGroupKey>; BOSSES_PER_PAGE],
    },
    Locations {
        group: BossRadarGroupKey,
        page: usize,
        list_page: usize,
    },
}

struct BossRadarEntry {
    group: BossRadarGroupKey,
    zone: ZoneKey,
    name: String,
    head: i16,
    remaining_ms: Option<u64>,
}

fn owns_boss_radar(player: &PlayerSnapshot) -> bool {
    player
        .inventory
        .iter()
        .any(|item| item.template_id == ItemTemplateId(BOSS_RADAR_TEMPLATE_ID) && item.quantity > 0)
}

fn group_name(group: BossRadarGroupKey, legacy: &LegacyBossCatalog, fallback: &str) -> String {
    match group {
        BossRadarGroupKey::BlackGoku => "Black Goku".to_owned(),
        BossRadarGroupKey::GinyuForce => "Tiểu đội sát thủ".to_owned(),
        BossRadarGroupKey::Frieza => "Fide".to_owned(),
        BossRadarGroupKey::Broly => "Broly".to_owned(),
        BossRadarGroupKey::Boss(boss_id) => legacy
            .manifest_for_id(boss_id)
            .and_then(|manifest| manifest.phases.first())
            .map_or(fallback, |phase| phase.name)
            .to_owned(),
    }
}

fn family_group(boss_id: i32) -> BossRadarGroupKey {
    if boss_ginyu_role(boss_id).is_some() {
        return BossRadarGroupKey::GinyuForce;
    }
    match boss_id {
        -203 | -183 => BossRadarGroupKey::BlackGoku,
        -28 | -126 | -502 | -10106 => BossRadarGroupKey::Frieza,
        -1 | -2 | -66..=-63 | -500 => BossRadarGroupKey::Broly,
        _ => BossRadarGroupKey::Boss(boss_id),
    }
}

fn boss_radar_groups(legacy: &LegacyBossCatalog) -> BTreeMap<i32, BossRadarGroupKey> {
    let mut parents = BTreeMap::new();
    for manifest in legacy.manifests() {
        let Some((family, _)) = manifest.source.rsplit_once('.') else {
            continue;
        };
        for companion_id in manifest.phases.iter().flat_map(|phase| phase.companions) {
            let companion_family = legacy
                .manifest_for_id(*companion_id)
                .and_then(|companion| companion.source.rsplit_once('.'))
                .map(|(family, _)| family);
            if companion_family == Some(family) {
                parents.entry(*companion_id).or_insert(manifest.legacy_id);
            }
        }
    }
    legacy
        .manifests()
        .iter()
        .map(|manifest| {
            let mut leader_id = manifest.legacy_id;
            let mut visited = BTreeSet::new();
            while visited.insert(leader_id) {
                let Some(parent_id) = parents.get(&leader_id) else {
                    break;
                };
                leader_id = *parent_id;
            }
            (manifest.legacy_id, family_group(leader_id))
        })
        .collect()
}

impl RuntimeHandler {
    pub(super) fn client_boss_radar(&self, session_id: u64) -> bool {
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session_id)
            .is_some_and(nro_services::ClientProfile::supports_boss_radar)
    }

    fn boss_radar_live_entries(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
    ) -> Result<Vec<BossRadarEntry>, Vec<Message>> {
        self.boss_radar_entries(session, player, false)
    }

    fn boss_radar_entries(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        timers: bool,
    ) -> Result<Vec<BossRadarEntry>, Vec<Message>> {
        if !owns_boss_radar(player) {
            return Err(Self::notice("Bạn cần có Máy dò boss trong hành trang."));
        }
        let response = self
            .world
            .execute(if timers {
                WorldCommand::InspectBossRadar
            } else {
                WorldCommand::InspectBosses
            })
            .map_err(|error| Self::protocol_failure(session, "boss_radar", &error))?;
        let catalog = self.catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let groups = boss_radar_groups(&legacy);
        let mut seen_boss_ids = BTreeSet::new();
        let mut entries: Vec<BossRadarEntry> = response
            .updates
            .into_iter()
            .filter_map(|update| {
                let (boss_id, zone, name, head, remaining_ms) = match update.event {
                    WorldEvent::BossJoined {
                        boss_id,
                        zone,
                        name,
                        head,
                        hp,
                        ..
                    } if hp > 0 => (boss_id, zone, name, head, None),
                    WorldEvent::BossRadarRespawn {
                        boss_id,
                        zone,
                        name,
                        head,
                        remaining_ms,
                    } if timers => (boss_id, zone, name, head, Some(remaining_ms)),
                    _ => return None,
                };
                if name.trim_start().starts_with(['$', '#']) {
                    return None;
                }
                let canonical_id = self.canonical_instance_boss_id(boss_id);
                if legacy
                    .manifest_for_id(canonical_id)
                    .is_some_and(|boss| boss.boss_type == LegacyBossType::SkillSummoned)
                {
                    return None;
                }
                seen_boss_ids.insert(canonical_id);
                let group = groups
                    .get(&canonical_id)
                    .copied()
                    .unwrap_or_else(|| family_group(canonical_id));
                Some(BossRadarEntry {
                    group,
                    zone,
                    name,
                    head,
                    remaining_ms,
                })
            })
            .collect();
        if timers {
            let now_ms = super::unix_time_millis();
            for (boss_id, previous_map, remaining_ms) in self.pending_roaming_boss_respawns(now_ms)
            {
                if seen_boss_ids.contains(&boss_id) {
                    continue;
                }
                let Some(manifest) = legacy.manifest_for_id(boss_id).or_else(|| {
                    std::iter::once(&crate::roaming_mabu::MANIFEST)
                        .chain(crate::custom_world_bosses::ALL_MANIFESTS)
                        .find(|m| m.legacy_id == boss_id)
                }) else {
                    continue;
                };
                let Some(phase) = manifest.phases.first() else {
                    continue;
                };
                let head = phase
                    .outfit
                    .first()
                    .copied()
                    .and_then(|value| i16::try_from(value).ok())
                    .unwrap_or(-1);
                let map_id = previous_map
                    .or_else(|| {
                        phase
                            .map_ids
                            .first()
                            .and_then(|value| i16::try_from(*value).ok())
                            .map(nro_domain::MapId)
                    })
                    .unwrap_or(nro_domain::MapId(5));
                let group = groups
                    .get(&boss_id)
                    .copied()
                    .unwrap_or_else(|| family_group(boss_id));
                entries.push(BossRadarEntry {
                    group,
                    zone: ZoneKey {
                        map_id,
                        zone_id: nro_domain::ZoneId(0),
                    },
                    name: phase.name.to_owned(),
                    head,
                    remaining_ms: Some(remaining_ms),
                });
            }
        }
        Ok(entries)
    }

    pub(super) fn refresh_boss_radar(&self, session: SessionContext) -> Vec<Message> {
        if !self.client_boss_radar(session.id) {
            return Vec::new();
        }
        self.active_player(session.id)
            .map_or_else(Vec::new, |player| {
                self.handle_boss_radar_snapshot(session, &player, false)
            })
    }

    pub(super) fn handle_boss_radar_snapshot(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        open: bool,
    ) -> Vec<Message> {
        let (timers, icons) = self
            .client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session.id)
            .map_or((false, false), |profile| {
                (
                    profile.supports_boss_timers(),
                    profile.supports_boss_icons(),
                )
            });
        let bosses = match self.boss_radar_entries(session, player, timers) {
            Ok(bosses) => bosses,
            Err(messages) => return messages,
        };
        let catalog = self.catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut locations = BTreeMap::<(BossRadarGroupKey, ZoneKey), BTreeSet<&str>>::new();
        let mut waiting = BTreeSet::new();
        let mut portraits = BTreeMap::new();
        let mut icon_cache = BTreeMap::new();
        let icon_dir = self.data_directory.join("icon/x1");
        let mut portrait = |head: i16, name: &str| {
            *icon_cache
                .entry((head, name.to_owned()))
                .or_insert_with(|| {
                    super::admin_boss_status::resolve_boss_icon_id(&catalog, &icon_dir, head, name)
                        .and_then(|id| i16::try_from(id).ok())
                        .unwrap_or(-1)
                })
        };
        for boss in &bosses {
            if let Some(ms) = boss.remaining_ms {
                if let Ok(secs) = i32::try_from(ms.div_ceil(1_000)) {
                    waiting.insert((secs, boss.group, boss.zone, boss.name.as_str(), boss.head));
                }
                continue;
            }
            if timers && icons {
                // Choose a deterministic representative for a shared zone.
                let preferred = boss.name == "Broly" || boss.name.starts_with("Tiểu đội trưởng");
                let key = (boss.group, boss.zone);
                let candidate = (!preferred, boss.name.as_str(), boss.head);
                let slot = portraits.entry(key).or_insert(candidate);
                *slot = (*slot).min(candidate);
            }
            locations
                .entry((boss.group, boss.zone))
                .or_default()
                .insert(&boss.name);
        }
        let mut rows: Vec<_> = locations
            .into_iter()
            .map(|((group, zone), members)| {
                let boss = group_name(group, &legacy, members.first().copied().unwrap_or_default());
                let map = catalog.maps.get(&zone.map_id).map_or_else(
                    || format!("Bản đồ {}", zone.map_id.0),
                    |map| map.name.clone(),
                );
                let variants = members
                    .into_iter()
                    .filter(|name| *name != boss)
                    .collect::<Vec<_>>()
                    .join(", ");
                (group, boss, map, zone, variants)
            })
            .collect();
        rows.sort_by_cached_key(|(group, boss, map, zone, _)| {
            (
                group.priority(),
                boss.to_lowercase(),
                map.to_lowercase(),
                *zone,
            )
        });
        let message = (|| -> Result<Message, ProtocolError> {
            let mut writer = MessageWriter::new();
            writer.write_bool(open);
            writer.write_u16(
                u16::try_from(rows.len())
                    .map_err(|_| ProtocolError::InvalidFrame("too many boss radar locations"))?,
            );
            let mut icon_ids = Vec::new();
            for (group, boss, map, zone, variants) in rows {
                if let Some(&(_, name, head)) = portraits.get(&(group, zone)) {
                    icon_ids.push(portrait(head, name));
                }
                writer.write_utf(&boss)?;
                writer.write_utf(&map)?;
                writer.write_i16(zone.zone_id.0);
                writer.write_utf(&variants)?;
            }
            // The legacy client rejects trailing data. Only send this extension
            // to clients advertising bosstimers in their login profile.
            if timers {
                writer.write_u8(2);
                writer.write_u16(
                    u16::try_from(waiting.len())
                        .map_err(|_| ProtocolError::InvalidFrame("too many boss respawns"))?,
                );
                for (secs, group, zone, name, head) in waiting {
                    if icons {
                        icon_ids.push(portrait(head, name));
                    }
                    let boss = group_name(group, &legacy, name);
                    let map = catalog.maps.get(&zone.map_id).map_or_else(
                        || format!("Bản đồ {}", zone.map_id.0),
                        |map| map.name.clone(),
                    );
                    writer.write_utf(&boss)?;
                    writer.write_utf(&map)?;
                    writer.write_i16(zone.zone_id.0);
                    writer.write_utf(if name == boss { "" } else { name })?;
                    writer.write_i32(secs);
                }
                // One i16 per row in wire order, including pending phases.
                // Clients without bossicons get exactly their original packet.
                if icons {
                    writer.write_u8(3);
                    for icon in icon_ids {
                        writer.write_i16(icon);
                    }
                }
            }
            Ok(writer.into_message(Command::BOSS_RADAR.0))
        })();
        message.map_or_else(
            |err| Self::protocol_failure(session, "boss_radar_snapshot", &err),
            |message| vec![message],
        )
    }

    fn open_boss_radar_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        title: &str,
        buttons: &[String],
        context: BossRadarMenu,
    ) -> Vec<Message> {
        let npc = NpcTemplateId(SOCIAL_MENU_NPC_ID);
        let menu = match encode_npc_menu(npc, title, buttons.iter().map(String::as_str)) {
            Ok(message) => message,
            Err(error) => return Self::protocol_failure(session, "boss_radar_menu", &error),
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::BossRadar(context),
                },
            );
        vec![menu]
    }

    pub(super) fn handle_boss_radar_use(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        requested_page: usize,
    ) -> Vec<Message> {
        let bosses = match self.boss_radar_live_entries(session, player) {
            Ok(bosses) => bosses,
            Err(messages) => return messages,
        };
        let catalog = self.catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let mut grouped = BTreeMap::new();
        for boss in &bosses {
            grouped
                .entry(boss.group)
                .or_insert_with(|| group_name(boss.group, &legacy, &boss.name));
        }
        let mut groups = grouped.into_iter().collect::<Vec<_>>();
        groups.sort_unstable_by(|(left_key, left_name), (right_key, right_name)| {
            left_key
                .priority()
                .cmp(&right_key.priority())
                .then_with(|| left_name.to_lowercase().cmp(&right_name.to_lowercase()))
                .then_with(|| left_key.cmp(right_key))
        });
        let pages = groups.len().div_ceil(BOSSES_PER_PAGE).max(1);
        let page = requested_page.min(pages - 1);
        let start = page * BOSSES_PER_PAGE;
        let choices = std::array::from_fn(|index| groups.get(start + index).map(|(key, _)| *key));
        let mut buttons = groups
            .iter()
            .skip(start)
            .take(BOSSES_PER_PAGE)
            .map(|(_, name)| name.clone())
            .collect::<Vec<_>>();
        buttons.extend(["Trang trước", "Trang sau", "Làm mới", "Đóng"].map(str::to_owned));
        let mut title = format!(
            "Máy dò boss\nĐang sống: {} boss | {} nhóm\nTrang {}/{}",
            bosses.len(),
            groups.len(),
            page + 1,
            pages,
        );
        if bosses.is_empty() {
            title.push_str("\nHiện không có boss nào còn sống.");
        } else {
            title.push_str("\nChọn nhóm boss để xem bản đồ và khu vực.");
        }
        title.push_str("\nVật phẩm không bị mất khi sử dụng.");
        self.open_boss_radar_menu(
            session,
            player,
            &title,
            &buttons,
            BossRadarMenu::List { page, choices },
        )
    }

    fn handle_boss_radar_locations(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        group: BossRadarGroupKey,
        requested_page: usize,
        list_page: usize,
    ) -> Vec<Message> {
        let bosses = match self.boss_radar_live_entries(session, player) {
            Ok(bosses) => bosses,
            Err(messages) => return messages,
        };
        let selected = bosses
            .iter()
            .filter(|boss| boss.group == group)
            .collect::<Vec<_>>();
        let catalog = self.catalog();
        let legacy = LegacyBossCatalog::from_catalog(&catalog);
        let name = group_name(
            group,
            &legacy,
            selected
                .first()
                .map_or("Boss đã chọn", |boss| boss.name.as_str()),
        );
        let mut locations = BTreeMap::<ZoneKey, Vec<&str>>::new();
        for boss in &selected {
            locations
                .entry(boss.zone)
                .or_default()
                .push(boss.name.as_str());
        }
        let pages = locations.len().div_ceil(BOSSES_PER_PAGE).max(1);
        let page = requested_page.min(pages - 1);
        let mut title = format!(
            "Máy dò boss - {name}\nĐang sống: {} boss | {} khu vực\nTrang {}/{}",
            selected.len(),
            locations.len(),
            page + 1,
            pages,
        );
        for (index, (zone, members)) in locations
            .iter_mut()
            .enumerate()
            .skip(page * BOSSES_PER_PAGE)
            .take(BOSSES_PER_PAGE)
        {
            let map_name = catalog.maps.get(&zone.map_id).map_or_else(
                || format!("Bản đồ {}", zone.map_id.0),
                |map| map.name.clone(),
            );
            members.sort_unstable();
            members.dedup();
            let _ = write!(
                title,
                "\n{}. {} - Khu {}\n{}",
                index + 1,
                map_name,
                zone.zone_id.0,
                members.join(", ")
            );
        }
        if selected.is_empty() {
            title.push_str(
                "\nBoss đã chọn hiện không còn sống. Hãy làm mới hoặc quay lại danh sách.",
            );
        }
        let buttons =
            ["Trang trước", "Trang sau", "Làm mới", "Quay lại", "Đóng"].map(str::to_owned);
        self.open_boss_radar_menu(
            session,
            player,
            &title,
            &buttons,
            BossRadarMenu::Locations {
                group,
                page,
                list_page,
            },
        )
    }

    pub(super) fn handle_boss_radar_selection(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        menu: BossRadarMenu,
        selection: usize,
    ) -> Vec<Message> {
        if !owns_boss_radar(player) {
            return Self::notice("Bạn cần có Máy dò boss trong hành trang.");
        }
        match menu {
            BossRadarMenu::List { page, choices } => {
                if let Some(group) = choices.get(selection).copied().flatten() {
                    return self.handle_boss_radar_locations(session, player, group, 0, page);
                }
                match selection.checked_sub(choices.iter().flatten().count()) {
                    Some(0) => self.handle_boss_radar_use(session, player, page.saturating_sub(1)),
                    Some(1) => self.handle_boss_radar_use(session, player, page.saturating_add(1)),
                    Some(2) => self.handle_boss_radar_use(session, player, page),
                    Some(3) => Vec::new(),
                    _ => Self::notice("Chức năng Máy dò boss không hợp lệ."),
                }
            }
            BossRadarMenu::Locations {
                group,
                page,
                list_page,
            } => match selection {
                0 => self.handle_boss_radar_locations(
                    session,
                    player,
                    group,
                    page.saturating_sub(1),
                    list_page,
                ),
                1 => self.handle_boss_radar_locations(
                    session,
                    player,
                    group,
                    page.saturating_add(1),
                    list_page,
                ),
                2 => self.handle_boss_radar_locations(session, player, group, page, list_page),
                3 => self.handle_boss_radar_use(session, player, list_page),
                4 => Vec::new(),
                _ => Self::notice("Chức năng Máy dò boss không hợp lệ."),
            },
        }
    }
}
