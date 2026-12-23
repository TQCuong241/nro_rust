use crate::{clock::Instant, movement::CharacterMotion, view::LegacyCamera};
use nro_protocol::{MessageReader, ProtocolError};
use std::collections::{HashMap, VecDeque};

pub const TILE_SIZE: i32 = 24;
pub const SKILL_SHORTCUT_COUNT: usize = 10;
pub const SKILL_SHORTCUT_LABELS: [&str; SKILL_SHORTCUT_COUNT] =
    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
pub const T_TOP: i32 = 2;
pub const T_LEFT: i32 = 4;
pub const T_RIGHT: i32 = 8;
pub const T_WATERFALL: i32 = 32;
pub const T_WATERFLOW: i32 = 64;
pub const T_TOPFALL: i32 = 128;
pub const T_OUTSIDE: i32 = 256;
pub const T_BRIDGE: i32 = 1024;
pub const T_SOLIDGROUND: i32 = 4096;
pub const T_BOTTOM: i32 = 8192;
pub const VAN_HON_PHIEN_COSTUME_TEMPLATE_ID: i16 = 1813;
pub const VAN_HON_PHIEN_BANNER_TEMPLATE_ID: i16 = 1814;
pub const VAN_HON_PHIEN_COSTUME_HEAD_ID: i16 = 2340;
pub const VAN_HON_PHIEN_BANNER_BAG_ID: u8 = 144;
pub const VAN_HON_PHIEN_PROGRESS_OPTION_ID: u16 = 277;
pub const VAN_HON_PHIEN_MAX_SOULS: u16 = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScreenMode {
    Login,
    CreateChar,
    Loading,
    Game,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActivePanel {
    None,
    MainMenu,
    Inventory,
    Equipment,
    Box,
    CharacterStats,
    Skills,
    Quests,
    Clan,
    Pet,
    Trade,
    Friends,
    Enemies,
    CapsuleMap,
    BossRadar,
    Achievements,
    Radar,
    Combine,
    CombatFlag,
    PlayerMenu,
    LootHistory,
    WorldChat,
    ZoneList,
    NpcMenu,
    Shop,
    Xmap,
    ModSettings,
    PacketLog,
}

#[derive(Clone, Debug, Default)]
pub struct TileSetRule {
    pub flag: i32,
    pub indices: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct BgItemDef {
    pub id: usize,
    pub image_id: i16,
    pub layer: i8,
    pub dx: i16,
    pub dy: i16,
}

#[derive(Clone, Debug, Default)]
pub struct PlacedBgItem {
    pub def_id: i16,
    pub image_id: i16,
    pub layer: i8,
    pub x: i32,
    pub y: i32,
    pub dx: i16,
    pub dy: i16,
    /// Horizontal flip transform (`0` = normal, `2` = horizontal flip), matching `BgItem.trans`.
    pub trans: u8,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Waypoint {
    pub min_x: i16,
    pub min_y: i16,
    pub max_x: i16,
    pub max_y: i16,
    pub is_enter: bool,
    pub is_offline: bool,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct NpcTemplate {
    pub id: u8,
    pub name: String,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NpcSpriteKind {
    Character,
    FixedIcon { id: i16, bottom_offset: i16 },
    Hidden,
}

impl NpcTemplate {
    pub fn sprite_kind(&self) -> NpcSpriteKind {
        match self.id {
            3 => NpcSpriteKind::FixedIcon {
                id: 265,
                bottom_offset: 0,
            },
            6 => NpcSpriteKind::FixedIcon {
                id: 545,
                bottom_offset: 5,
            },
            4 | 50 | 51 => NpcSpriteKind::Hidden,
            _ => NpcSpriteKind::Character,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MobTemplate {
    pub id: u8,
    pub mob_type: i8,
    pub name: String,
    pub max_hp: i64,
    pub range_move: u8,
    pub speed: u8,
    pub dart_type: i8,
}

#[derive(Clone, Debug, Default)]
pub struct ItemOptionTemplate {
    pub id: u16,
    pub name: String,
    pub option_type: i8,
}

#[derive(Clone, Debug, Default)]
pub struct ItemTemplate {
    pub id: i16,
    pub item_type: i8,
    pub gender: i8,
    pub name: String,
    pub description: String,
    pub level: i8,
    pub power_required: i32,
    pub icon_id: i16,
    pub part: i16,
    pub is_up_to_up: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SkillLevelInfo {
    pub skill_id: i16,
    pub point: u8,
    pub power_required: i64,
    pub mana_use: i16,
    pub cooldown_ms: i32,
    pub dx: i16,
    pub dy: i16,
    pub max_fight: u8,
    pub damage: i16,
    pub price: i16,
    pub more_info: String,
}

#[derive(Clone, Debug, Default)]
pub struct SkillTemplate {
    pub class_id: u8,
    pub order: usize,
    pub id: i16,
    pub name: String,
    pub max_point: i8,
    pub mana_use_type: i8,
    pub skill_type: i8,
    pub icon_id: i16,
    pub damage_info: String,
    pub description: String,
    pub levels: Vec<SkillLevelInfo>,
}

#[derive(Clone, Debug, Default)]
pub struct LearnedSkill {
    pub skill_id: i16,
    pub template_id: i16,
    pub name: String,
    pub point: u8,
    pub cur_exp: u16,
    pub icon_id: i16,
    pub cooldown_ms: u64,
    pub mana_use: i16,
    pub dx: i16,
    pub dy: i16,
    pub last_used: Option<Instant>,
}

#[derive(Clone, Debug, Default)]
pub struct ItemOptionValue {
    pub option_id: u16,
    pub param: u16,
}

#[derive(Clone, Debug, Default)]
pub struct ItemEntry {
    pub slot: usize,
    pub template_id: i16,
    pub quantity: i64,
    pub info: String,
    pub content: String,
    pub options: Vec<ItemOptionValue>,
}

#[derive(Clone, Debug)]
pub struct MobEntity {
    pub index: u8,
    pub template_id: u8,
    pub level: i8,
    pub hp: i64,
    pub max_hp: i64,
    pub x: i16,
    pub y: i16,
    pub status: u8,
    pub sys: u8,
    pub level_boss: u8,
    pub is_boss: bool,
    pub boss: Option<crate::boss::BossControl>,
    pub legacy_boss: Option<crate::legacy_boss::LegacyBoss>,
    pub last_damage: Option<(i64, bool, Instant)>,
    pub x_first: i16,
    pub y_first: i16,
    pub dir: i8,
    pub dir_v: i8,
    pub p1: i16,
    pub p2: i16,
    pub p3: i16,
    pub tick: usize,
    pub frame: usize,
    pub time_status: i16,
    pub force_wait: i16,
    pub target_char_id: Option<i32>,
    pub target_mob_index: Option<u8>,
    pub target_summon_id: Option<i32>,
    pub attack_dame: i64,
    pub attack_dame_mp: i64,
    pub is_busy_attack: bool,
    pub injure_then_die: bool,
    pub conditions: MobConditions,
    pub status_effects: crate::status_effects::StatusEffects,
    pub hit_flash_ticks: u8,
    pub time_last_die: Option<Instant>,
    pub count_die: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MobConditions {
    pub disabled: bool,
    pub immobile: bool,
    pub fire: bool,
    pub ice: bool,
    pub wind: bool,
}

impl Default for MobEntity {
    fn default() -> Self {
        Self {
            index: 0,
            template_id: 0,
            level: 0,
            hp: 0,
            max_hp: 0,
            x: 0,
            y: 0,
            status: 0,
            sys: 0,
            level_boss: 0,
            is_boss: false,
            boss: None,
            legacy_boss: None,
            last_damage: None,
            x_first: 0,
            y_first: 0,
            dir: 1,
            dir_v: 1,
            p1: 0,
            p2: 0,
            p3: 0,
            tick: 0,
            frame: 0,
            time_status: 0,
            force_wait: 0,
            target_char_id: None,
            target_mob_index: None,
            target_summon_id: None,
            attack_dame: 0,
            attack_dame_mp: 0,
            is_busy_attack: false,
            injure_then_die: false,
            conditions: MobConditions::default(),
            status_effects: Default::default(),
            hit_flash_ticks: 0,
            time_last_die: None,
            count_die: 0,
        }
    }
}

impl MobEntity {
    pub fn set_attack(
        &mut self,
        target_char_id: i32,
        target_x: i16,
        target_y: i16,
        mob_w: i16,
        mob_h: i16,
        damage: i64,
        damage_mp: i64,
    ) {
        self.is_busy_attack = true;
        self.target_char_id = Some(target_char_id);
        self.target_mob_index = None;
        self.target_summon_id = None;
        self.attack_dame = damage;
        self.attack_dame_mp = damage_mp;
        self.p1 = 0;
        self.p2 = 0;
        self.status = 3;
        self.tick = 0;
        self.dir = if target_x > self.x { 1 } else { -1 };
        if (i32::from(target_x) - i32::from(self.x)).abs() < i32::from(mob_w) * 2
            && (i32::from(target_y) - i32::from(self.y)).abs() < i32::from(mob_h) * 2
        {
            if self.x < target_x {
                self.x = target_x.saturating_sub(mob_w);
            } else {
                self.x = target_x.saturating_add(mob_w);
            }
            self.p3 = 0;
        } else {
            self.p3 = 1;
        }
    }

    pub fn set_injure(&mut self, _injure_dir: i8, range_move: i16) {
        if self.hp > 0 && self.status != 3 && self.status != 7 {
            self.time_status = 4;
            self.status = 7;
            if range_move != 0 && (i32::from(self.x) - i32::from(self.x_first)).abs() < 30 {
                self.x = self.x.saturating_sub(10 * i16::from(self.dir));
            }
        }
    }

    pub fn start_die(&mut self, _injure_dir: i8) {
        // Exact port of `Pk9rPickMob.MobStartDie` (`Pk9rPickMob.cs:396-408`).
        if self.status != 1 && self.status != 0 {
            self.time_last_die = Some(Instant::now());
            self.count_die = self.count_die.saturating_add(1);
            if self.count_die > 10 {
                self.count_die = 0;
            }
        }
        self.hp = 0;
        self.injure_then_die = true;
        self.status = 1;
        self.p1 = -3;
        self.p2 = -i16::from(self.dir);
        self.p3 = 0;
        self.is_busy_attack = false;
        self.target_char_id = None;
        self.attack_dame = 0;
        self.attack_dame_mp = 0;
        self.tick = 0;
        self.conditions = MobConditions::default();
        self.status_effects = Default::default();
    }
}

#[derive(Clone, Debug, Default)]
pub struct NpcEntity {
    pub index: usize,
    pub status: u8,
    pub x: i16,
    pub y: i16,
    pub template_id: u8,
    pub avatar: i16,
}

impl NpcEntity {
    pub fn visible_after_map_load(template_id: u8, task: Option<&TaskInfo>) -> bool {
        let task_id = task.map_or(0, |task| task.task_id);
        let task_index = task.map_or(0, |task| task.index);
        template_id != 6
            && ((task_id >= 7 && (task_id != 7 || task_index > 1))
                || !matches!(template_id, 7 | 8 | 9))
            && (task_id >= 6 || template_id != 16)
    }
}

#[derive(Clone, Debug, Default)]
pub struct MapItemEntity {
    pub item_map_id: i16,
    pub template_id: i16,
    pub x: i16,
    pub y: i16,
    pub owner_id: i32,
    pub pick_attempts: u8,
}

#[derive(Clone, Debug)]
pub struct ChatBubble {
    pub text: String,
    pub expires_at: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct RemotePlayer {
    pub id: i32,
    pub clan_id: i32,
    pub name: String,
    pub gender: i8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub bag: u8,
    pub x: i16,
    pub y: i16,
    pub dir: i8,
    pub hp: i64,
    pub max_hp: i64,
    pub pk_type: i8,
    pub flag: i8,
    pub visuals: crate::character_visuals::CharacterVisuals,
    pub dead: bool,
    pub death_flight: Option<crate::combat_runtime::DeathFlight>,
    pub status_effects: crate::status_effects::StatusEffects,
    pub chat: Option<ChatBubble>,
    pub target_x: i16,
    pub target_y: i16,
    pub is_injure: u8,
    pub status_me: u8,
    pub cf: usize,
    pub cycle: usize,
    pub attack_state: Option<crate::combat::AttackState>,
    pub movement: crate::remote_movement::RemoteMotion,
    pub speed: i8,
    pub pending_hit: Option<crate::combat_runtime::PendingHit>,
    pub hit_flash_ticks: u8,
}

impl RemotePlayer {
    pub(crate) fn is_pet_actor(&self) -> bool {
        self.name.trim_start().starts_with(['$', '#'])
    }

    pub(crate) fn is_boss_actor(&self) -> bool {
        (self.id < 0 || self.pk_type == 5) && !self.is_pet_actor()
    }
}

#[derive(Clone, Debug)]
pub struct BossRadarLocation {
    pub portrait: Option<i16>,
    pub respawn_secs: Option<u32>,
    pub boss: String,
    pub map: String,
    pub zone: i16,
    pub variants: String,
    pub(crate) search_key: String,
}

#[derive(Clone, Debug, Default)]
pub struct TaskInfo {
    pub task_id: i16,
    pub index: i8,
    pub name: String,
    pub detail: String,
    pub sub_names: Vec<String>,
    pub sub_counts: Vec<i16>,
    pub sub_maps: Vec<i16>,
    pub sub_contents: Vec<String>,
    pub count: i16,
}

#[derive(Clone, Debug, Default)]
pub struct NpcDialog {
    pub npc_id: i16,
    pub avatar: Option<i16>,
    pub say: String,
    pub options: Vec<String>,
    pub selected: usize,
    pub remaining_speech_pages: Option<VecDeque<String>>,
}

impl NpcDialog {
    pub(crate) fn has_next_speech_page(&self) -> bool {
        self.remaining_speech_pages
            .as_ref()
            .is_some_and(|pages| !pages.is_empty())
    }

    pub(crate) fn next_speech_page(&mut self) -> bool {
        let Some(page) = self
            .remaining_speech_pages
            .as_mut()
            .and_then(VecDeque::pop_front)
        else {
            return false;
        };
        self.say = page;
        true
    }
}

pub(crate) const INTRINSIC_DIALOG_NPC_ID: i16 = 16;

#[derive(Clone, Debug, Default)]
pub struct ZoneEntry {
    pub zone_id: u8,
    pub status: u8,
    pub current_players: i8,
    pub max_players: i8,
    pub ranks: Option<[(String, i32); 2]>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ZoneListRequest {
    Waiting(Instant),
    Failed,
}

impl ZoneListRequest {
    pub(crate) fn is_waiting(self) -> bool {
        matches!(self, Self::Waiting(start) if start.elapsed() < std::time::Duration::from_secs(8))
    }
}

#[derive(Clone, Debug)]
pub struct ShopOffer {
    pub template_id: i16,
    pub gold_cost: i64,
    pub gem_cost: i64,
    pub icon_id: i16,
    pub special_cost: i64,
    pub potential_cost: i64,
    pub quantity: i64,
    pub reason: String,
    pub listing_id: i16,
    pub buy_type: i8,
    pub is_own: bool,
    pub options: Vec<ItemOptionValue>,
    pub is_new: bool,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub bag: i16,
}

impl Default for ShopOffer {
    fn default() -> Self {
        Self {
            template_id: 0,
            gold_cost: 0,
            gem_cost: 0,
            icon_id: 0,
            special_cost: 0,
            potential_cost: 0,
            quantity: 0,
            reason: String::new(),
            listing_id: 0,
            buy_type: 0,
            is_own: false,
            options: Vec::new(),
            is_new: false,
            head: -1,
            body: -1,
            leg: -1,
            bag: -1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShopAppearancePreview {
    pub head: Option<i16>,
    pub body: Option<i16>,
    pub leg: Option<i16>,
    pub bag: Option<u8>,
}

impl ShopAppearancePreview {
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.head.is_some()
            || self.body.is_some()
            || self.leg.is_some()
            || self.bag.is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ShopTab {
    pub name: String,
    pub page_count: u8,
    pub offers: Vec<ShopOffer>,
}

#[derive(Clone, Debug, Default)]
pub struct ShopState {
    pub shop_type: u8,
    pub tabs: Vec<ShopTab>,
    pub active_tab: usize,
    pub selected_offer: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct DetailedStatsSnapshot {
    pub available: bool,
    pub rows: Vec<(String, String)>,
    pub received_at: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerSelf {
    pub visuals: crate::character_visuals::CharacterVisuals,
    pub id: i32,
    pub name: String,
    pub gender: i8,
    pub class_id: i8,
    pub task_id: u8,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub bag: u8,
    pub x: i16,
    pub y: i16,
    pub motion: CharacterMotion,
    pub dir: i8,
    pub last_sent_x: i16,
    pub last_sent_y: i16,
    pub power: i64,
    pub potential: i64,
    pub rank: i32,
    pub activity_points: i32,
    pub intrinsic_icon: i16,
    pub intrinsic_description: String,
    pub potential_gains: [u8; 3],
    pub damage_point_cost: i16,
    pub hp_base: i64,
    pub mp_base: i64,
    pub damage_base: i64,
    pub def_base: i64,
    pub crit_base: i8,
    pub hp: i64,
    pub max_hp: i64,
    pub mp: i64,
    pub max_mp: i64,
    pub damage: i64,
    pub defense: i64,
    pub critical: i8,
    pub speed: i8,
    pub stamina: i16,
    pub max_stamina: i16,
    pub gold: i64,
    pub gold_synced: bool,
    pub gems: i64,
    pub ruby: i64,
    pub pk: i8,
    pub pk_type: i8,
    pub flag: i8,
    pub clan_id: i32,
    pub have_pet: bool,
    pub dead: bool,
    pub death_flight: Option<crate::combat_runtime::DeathFlight>,
    pub status_effects: crate::status_effects::StatusEffects,
    pub skills: Vec<LearnedSkill>,
    pub selected_skill: usize,
    pub skill_shortcuts: Option<[Option<i16>; SKILL_SHORTCUT_COUNT]>,
    pub equipment: Vec<Option<ItemEntry>>,
    pub inventory: Vec<Option<ItemEntry>>,
    pub box_items: Vec<Option<ItemEntry>>,
    pub chat: Option<ChatBubble>,
    pub is_injure: u8,
    pub attack_state: Option<crate::combat::AttackState>,
    pub pending_hit: Option<crate::combat_runtime::PendingHit>,
}

impl PlayerSelf {
    pub fn skill_shortcut(&self, slot: usize) -> Option<usize> {
        if slot >= SKILL_SHORTCUT_COUNT {
            return None;
        }
        if let Some(shortcuts) = self.skill_shortcuts.as_ref() {
            let template_id = shortcuts[slot]?;
            self.skills
                .iter()
                .position(|skill| skill.template_id == template_id)
        } else {
            (slot < self.skills.len()).then_some(slot)
        }
    }

    pub fn assign_skill_shortcut(&mut self, slot: usize, template_id: i16) -> bool {
        if slot >= SKILL_SHORTCUT_COUNT
            || !(0..=127).contains(&template_id)
            || !self
                .skills
                .iter()
                .any(|skill| skill.template_id == template_id)
        {
            return false;
        }
        let defaults = self.skill_shortcut_templates();
        let shortcuts = self.skill_shortcuts.get_or_insert(defaults);
        for shortcut in shortcuts.iter_mut() {
            if *shortcut == Some(template_id) {
                *shortcut = None;
            }
        }
        shortcuts[slot] = Some(template_id);
        true
    }

    pub fn skill_shortcut_templates(&self) -> [Option<i16>; SKILL_SHORTCUT_COUNT] {
        self.skill_shortcuts.unwrap_or_else(|| {
            std::array::from_fn(|index| self.skills.get(index).map(|skill| skill.template_id))
        })
    }

    pub fn default_parts_for_gender(gender: i8) -> (i16, i16, i16) {
        match gender {
            1 => (29, 59, 60),
            2 => (28, 57, 58),
            _ => (0, 57, 58),
        }
    }

    pub fn sync_parts_from_equipment(&mut self, item_templates: &HashMap<i16, ItemTemplate>) {
        // Server `-90` (`encode_player_appearance`) is authoritative whenever a costume
        // (slot 5) or transformation is active. Never overwrite costume body/leg with
        // underlying slot 0/1 armor (which makes full-body costumes like Vương Lâm headless).
        let has_costume = self
            .equipment
            .get(5)
            .and_then(|slot| slot.as_ref())
            .is_some();
        if self.visuals.masked && (has_costume || self.visuals.monkey != 0) {
            return;
        }
        let (_, default_body, default_leg) = Self::default_parts_for_gender(self.gender);
        self.body = default_body;
        self.leg = default_leg;
        for (idx, item) in self.equipment.iter().enumerate() {
            let Some(item) = item else { continue };
            let Some(tpl) = item_templates.get(&item.template_id) else {
                continue;
            };
            match idx {
                0 if tpl.part >= 0 => self.body = tpl.part,
                1 if tpl.part >= 0 => self.leg = tpl.part,
                5 if tpl.part >= 0 => {
                    self.head = tpl.part;
                }
                _ => {}
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MapState {
    pub map_id: i32,
    pub planet_id: i8,
    pub tile_id: u8,
    pub bg_id: i8,
    pub bg_type: i8,
    pub map_type: i8,
    pub map_name: String,
    pub zone_id: i8,
    pub tmw: usize,
    pub tmh: usize,
    pub tiles: Vec<u16>,
    pub types: Vec<i32>,
    pub waypoints: Vec<Waypoint>,
    pub received_waypoints: Vec<Waypoint>,
    pub mobs: Vec<MobEntity>,
    pub npcs: Vec<NpcEntity>,
    pub items: Vec<MapItemEntity>,
    pub bg_items: Vec<PlacedBgItem>,
    pub is_map_double: bool,
    pub is_loading: bool,
}

impl MapState {
    /// Mirrors C# `TileMap.isInAirMap()` (Thần Điện 45, Tháp Karin 46, Hành tinh Kaio 48).
    #[must_use]
    pub const fn is_in_air_map(&self) -> bool {
        matches!(self.map_id, 45 | 46 | 48)
    }

    /// Mirrors C# `TileMap.isDoubleMap()`: symmetric maps whose right-half `BgItem`s are
    /// horizontally mirrored from the left half across `pixel_width()`.
    #[must_use]
    pub const fn is_double_map(&self) -> bool {
        self.is_map_double
            || matches!(
                self.map_id,
                45 | 46
                    | 48
                    | 51
                    | 52
                    | 103
                    | 112
                    | 113
                    | 115
                    | 117
                    | 118
                    | 119
                    | 120
                    | 121
                    | 125
                    | 129
                    | 130
            )
    }

    /// Mirrors C# `Controller.cs:5057` — maps that must still draw `BgItem` even in low-graphics mode.
    #[must_use]
    pub const fn always_draws_bg_items(&self) -> bool {
        matches!(
            self.map_id,
            45 | 46 | 47 | 48 | 51 | 103 | 112 | 113 | 129 | 130
        )
    }

    #[must_use]
    pub const fn actor_y_offset(&self) -> i16 {
        match self.bg_id {
            0 if self.bg_type == 2 => 8,
            1 | 11 => 7,
            8 => 8,
            _ => 12,
        }
    }

    #[must_use]
    pub const fn pixel_width(&self) -> i32 {
        (self.tmw as i32) * TILE_SIZE
    }

    #[must_use]
    pub const fn pixel_height(&self) -> i32 {
        (self.tmh as i32) * TILE_SIZE
    }

    #[must_use]
    pub fn mob(&self, index: u8) -> Option<&MobEntity> {
        self.mobs
            .get(usize::from(index))
            .filter(|mob| mob.index == index)
            .or_else(|| self.mobs.iter().find(|mob| mob.index == index))
    }

    pub fn mob_mut(&mut self, index: u8) -> Option<&mut MobEntity> {
        let pos = self
            .mobs
            .get(usize::from(index))
            .filter(|mob| mob.index == index)
            .map(|_| usize::from(index))
            .or_else(|| self.mobs.iter().position(|mob| mob.index == index))?;
        self.mobs.get_mut(pos)
    }

    #[must_use]
    pub fn tile_at(&self, tx: i32, ty: i32) -> u16 {
        if tx < 0 || ty < 0 || (tx as usize) >= self.tmw || (ty as usize) >= self.tmh {
            return 0;
        }
        self.tiles
            .get((ty as usize) * self.tmw + (tx as usize))
            .copied()
            .unwrap_or(0)
    }

    #[must_use]
    pub fn tile_type_at(&self, tx: i32, ty: i32) -> i32 {
        if tx < 0 || ty < 0 || (tx as usize) >= self.tmw || (ty as usize) >= self.tmh {
            return 1000;
        }
        self.types
            .get((ty as usize) * self.tmw + (tx as usize))
            .copied()
            .unwrap_or(0)
    }

    #[must_use]
    pub fn tile_type_at_pixel(&self, px: i32, py: i32) -> i32 {
        self.tile_type_at(px.div_euclid(TILE_SIZE), py.div_euclid(TILE_SIZE))
    }

    #[must_use]
    pub fn is_standable_pixel(&self, px: i32, py: i32) -> bool {
        (self.tile_type_at_pixel(px, py) & T_TOP) != 0
    }

    #[must_use]
    pub fn find_ground_y(&self, px: i32, from_y: i32) -> Option<i32> {
        if self.tmw == 0 || self.tmh == 0 {
            return None;
        }
        let tx = (px / TILE_SIZE).clamp(0, (self.tmw as i32) - 1);
        let start_ty = (from_y / TILE_SIZE).clamp(0, (self.tmh as i32) - 1);
        for ty in start_ty..(self.tmh as i32) {
            if (self.tile_type_at(tx, ty) & T_TOP) != 0 {
                return Some(ty * TILE_SIZE);
            }
        }
        None
    }

    pub fn landing_between(&self, px: i32, from_y: f32, to_y: f32) -> Option<i32> {
        if to_y < from_y || self.tmw == 0 || self.tmh == 0 {
            return None;
        }
        let column = px.div_euclid(TILE_SIZE);
        let first_row = ((from_y - 0.5) / TILE_SIZE as f32).floor().max(0.0) as i32;
        let last_row = ((to_y + 0.5) / TILE_SIZE as f32)
            .floor()
            .min(self.tmh as f32 - 1.0) as i32;
        for row in first_row..=last_row {
            let surface = row * TILE_SIZE;
            if surface as f32 >= from_y - 0.5 && (self.tile_type_at(column, row) & T_TOP) != 0 {
                return Some(surface);
            }
        }
        None
    }

    pub fn apply_tile_grid(
        &mut self,
        bytes: &[u8],
        tile_sets: &[Vec<TileSetRule>],
    ) -> Result<(), ProtocolError> {
        if bytes.len() < 2 {
            return Err(ProtocolError::InvalidFrame("map grid header is missing"));
        }
        let width = usize::from(bytes[0]);
        let height = usize::from(bytes[1]);
        let count = width * height;
        if count == 0 || bytes.len() < 2 + count {
            return Err(ProtocolError::InvalidFrame(
                "map grid is empty or truncated",
            ));
        }
        self.tmw = width;
        self.tmh = height;
        self.tiles.clear();
        self.tiles.reserve(count);
        for idx in 0..count {
            let tile = bytes.get(2 + idx).copied().unwrap_or(0);
            self.tiles.push(u16::from(tile));
        }
        self.recompute_tile_types(tile_sets);
        Ok(())
    }

    pub fn recompute_tile_types(&mut self, tile_sets: &[Vec<TileSetRule>]) {
        let count = self.tiles.len();
        self.types.clear();
        self.types.resize(count, 0);
        let Some(tile_set_index) = self.tile_id.checked_sub(1).map(usize::from) else {
            return;
        };
        let Some(rules) = tile_sets.get(tile_set_index) else {
            return;
        };
        let mut lut = [0_i32; 256];
        for rule in rules {
            for &tile_idx in &rule.indices {
                lut[usize::from(tile_idx)] |= rule.flag;
            }
        }
        for (cell, &tile_val) in self.types.iter_mut().zip(self.tiles.iter()) {
            if let Ok(tile_u8) = u8::try_from(tile_val) {
                *cell = lut[usize::from(tile_u8)];
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TargetSelection {
    pub mob_index: Option<u8>,
    pub npc_index: Option<usize>,
    pub item_map_id: Option<i16>,
    pub player_id: Option<i32>,
    pub waypoint_index: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct FarmStats {
    pub started_at: Instant,
    pub mobs_killed: u64,
    pub power_gained: i64,
    pub gold_gained: i64,
}

impl Default for FarmStats {
    fn default() -> Self {
        Self {
            started_at: Instant::now(),
            mobs_killed: 0,
            power_gained: 0,
            gold_gained: 0,
        }
    }
}

impl FarmStats {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[must_use]
    pub fn elapsed_secs(&self) -> f64 {
        self.started_at.elapsed().as_secs_f64().max(1.0)
    }

    #[must_use]
    pub fn power_per_hour(&self) -> i64 {
        ((self.power_gained as f64 / self.elapsed_secs()) * 3600.0) as i64
    }

    #[must_use]
    pub fn gold_per_hour(&self) -> i64 {
        ((self.gold_gained as f64 / self.elapsed_secs()) * 3600.0) as i64
    }
}

#[derive(Clone, Debug)]
pub struct AutoTimedUseEntry {
    pub template_id: i16,
    pub interval_secs: u64,
    pub icon_id: Option<i16>,
    pub next_use_at: Instant,
    pub last_attempt_at: Option<Instant>,
    pub saw_active_buff: bool,
}

#[derive(Clone, Debug)]
pub struct AutoOpenEntry {
    pub template_id: i16,
    pub last_total_qty: i64,
    pub stalled_attempts: u8,
}

/// Default skill template IDs used by C# `Pk9rPickMob.IdSkillsBase`.
pub const PICK_MOB_ID_SKILLS_BASE: &[i16] = &[0, 2, 17, 4, 13];
/// Melee skills allowed through `PickMobController.CanUseSkill` even while on cooldown.
pub const PICK_MOB_ID_SKILLS_MELEE: &[i16] = &[0, 9, 2, 17, 4];
/// Non-attack / charge skills blocked in `PickMobController.CanUseSkill`.
pub const PICK_MOB_ID_SKILLS_CANNOT_ATTACK: &[i16] = &[10, 11, 14, 23, 7, 24, 25, 26];
/// Default blocked item template IDs in C# `Pk9rPickMob.IdItemBlockBase`.
pub const PICK_MOB_ID_ITEM_BLOCK_BASE: &[i16] =
    &[225, 353, 354, 355, 356, 357, 358, 359, 360, 362];

/// Exact 1:1 state for C# `Pk9rPickMob` & `PickMobController`.
#[derive(Clone, Debug)]
pub struct PickMobState {
    /// C# `Pk9rPickMob.IsVuotDiaHinh` (default `true`): ridge-hopping `GetPointYsdMax` in `Move`.
    pub vuot_dia_hinh: bool,
    /// C# `Pk9rPickMob.IdMobsTanSat`: whitelist of mob indices (`mobId`); empty = all mobs.
    pub id_mobs_tan_sat: Vec<u8>,
    /// C# `Pk9rPickMob.TypeMobsTanSat`: whitelist of mob template IDs; empty = all types.
    pub type_mobs_tan_sat: Vec<u8>,
    /// C# `Pk9rPickMob.IdSkillsTanSat`: skill template IDs considered by `GetSkillAttack`.
    pub id_skills_tan_sat: Vec<i16>,
    /// C# `Pk9rPickMob.IsLimitTimesPickItem` (default `true`).
    pub is_limit_times_pick_item: bool,
    /// C# `Pk9rPickMob.TimesAutoPickItemMax` (default `10`).
    pub times_auto_pick_item_max: u8,
    /// C# `Pk9rPickMob.IdItemPicks`: whitelist of item template IDs to auto-pick.
    pub id_item_picks: Vec<i16>,
    /// C# `Pk9rPickMob.IdItemBlocks`: blacklist of item template IDs not to auto-pick.
    pub id_item_blocks: Vec<i16>,
    /// C# `Pk9rPickMob.TypeItemPicks`: whitelist of item types (`ItemTemplate.item_type`).
    pub type_item_picks: Vec<i8>,
    /// C# `Pk9rPickMob.TypeItemBlock`: blacklist of item types.
    pub type_item_blocks: Vec<i8>,
    /// C# `PickMobController.IsPickingItems` / `ItemPicks` / `IndexItemPick`.
    pub is_picking_items: bool,
    pub item_picks_queue: Vec<i16>,
    pub index_item_pick: usize,
    /// C# `PickMobController.Wait(ms)` deadline.
    pub wait_until: Option<Instant>,
    /// C# `VuDang.currTimeAK` per skill template ID.
    pub last_ak_times: HashMap<i16, Instant>,
    /// Prevents repeating the `simulation_tick % 50 == 0` flying-mob snap within the same tick.
    pub last_fly_snap_tick: Option<u64>,
}

impl Default for PickMobState {
    fn default() -> Self {
        Self {
            vuot_dia_hinh: true,
            id_mobs_tan_sat: Vec::new(),
            type_mobs_tan_sat: Vec::new(),
            id_skills_tan_sat: PICK_MOB_ID_SKILLS_BASE.to_vec(),
            is_limit_times_pick_item: true,
            times_auto_pick_item_max: 10,
            id_item_picks: Vec::new(),
            id_item_blocks: PICK_MOB_ID_ITEM_BLOCK_BASE.to_vec(),
            type_item_picks: Vec::new(),
            type_item_blocks: Vec::new(),
            is_picking_items: false,
            item_picks_queue: Vec::new(),
            index_item_pick: 0,
            wait_until: None,
            last_ak_times: HashMap::new(),
            last_fly_snap_tick: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ModConfig {
    pub auto_attack: bool,
    pub auto_ak: bool,
    pub dich_chuyen_pem: bool,
    pub auto_pick: bool,
    pub auto_revive: bool,
    /// `0` = Off, `1` = Return home (`build_return_home`), `2` = Gem revive (`build_revive`).
    pub auto_revive_mode: u8,
    pub auto_skill_rotation: bool,
    pub auto_dodge_boss: bool,
    pub auto_reconnect: bool,
    pub pick_only_mine: bool,
    pub avoid_super_mob: bool,
    pub cross_terrain: bool,
    pub grid_inventory: bool,
    /// When `true`, uses the classic left-sidebar NRO menu & classic Mod popup instead of the modern 8-tab centered menu.
    pub classic_menu: bool,
    pub show_boss_notify: bool,
    pub show_world_chat: bool,
    pub show_zone_chars: bool,
    pub show_boss_line: bool,
    pub show_farm_hud: bool,
    pub hide_background: bool,
    pub hide_other_players: bool,
    pub reduce_effects: bool,
    pub enhanced_combat_fx: bool,
    pub show_fps: bool,
    pub bgm_volume: u8,
    pub sfx_volume: u8,
    pub lock_position: bool,
    pub lock_x: i16,
    pub lock_y: i16,
    pub mod_tab: usize,
    pub mobile_mode: bool,
    pub auto_bean_hp_percent: u8,
    pub auto_bean_mp_percent: u8,
    pub game_speed: f32,
    pub xmap_group: usize,
    pub xmap_target: Option<i32>,
    pub xmap_path: Vec<i32>,
    pub xmap_step: usize,
    pub xmap_wait_until: Option<Instant>,
    pub xmap_fixtl_step: u8,
    pub last_auto_step: Instant,
    pub last_pick_step: Instant,
    pub last_revive_step: Instant,
    pub last_bean_step: Option<Instant>,
    pub last_dodge_step: Instant,
    /// Active timed buff items auto-used after their duration expires (e.g., Cuồng nộ every 10m).
    pub auto_timed_uses: Vec<AutoTimedUseEntry>,
    /// Active openable capsules/boxes (e.g., CSKB 380) opened continuously until stopped.
    pub auto_open_items: Vec<AutoOpenEntry>,
    /// Automatically discard non-SKH equipment (`item_type` in `0..=4`).
    pub auto_discard_non_skh: bool,
    /// Whether non-SKH Đồ Thần Linh (`555..=567`) should also be auto-discarded.
    pub auto_discard_god_items: bool,
    /// Activation sets selected for auto-discard by their primary option ID.
    pub auto_discard_sets: std::collections::BTreeSet<u16>,
    /// `false` = Chỉ tính từ lúc bắt đầu nhặt (safe default); `true` = Vứt ngay trong hành trang.
    pub auto_discard_existing_bag: bool,
    /// Multiset snapshot of pre-existing eligible bag gear protected in pickup-only mode.
    pub discard_protected_bag: std::collections::BTreeMap<(i16, u64), usize>,
    /// Possible activation-set pickup from the immediately preceding full bag update.
    pub(crate) pending_discard_pickup: Option<(usize, (i16, u64))>,
    /// Slots whose selected activation gear was confirmed by a local pickup packet.
    pub(crate) discard_picked_sets: std::collections::BTreeMap<usize, (i16, u64)>,
    pub last_auto_open_step: Instant,
    pub last_discard_step: Instant,
    pub last_discard_attempt: Option<(usize, i16, u64, u8)>,
    /// 24/24 Auto Goback to configured Map/Zone/Coords (especially from QLTK setup).
    pub auto_goback: bool,
    pub goback_map_id: Option<i32>,
    pub goback_zone_id: Option<i8>,
    pub goback_x: Option<i16>,
    pub goback_y: Option<i16>,
    pub goback_lock_pos: bool,
    pub goback_auto_farm: bool,
    pub goback_auto_pick: bool,
    pub goback_last_check: Instant,
    /// Automatically hop to emptiest zone when current zone has >= threshold other players.
    pub auto_empty_zone: bool,
    pub auto_empty_zone_threshold: u8,
    pub silent_zone_query: bool,
    pub pending_empty_zone_switch: bool,
    pub last_empty_zone_step: Instant,
    /// Anti-stuck map & XMap watchdog trackers.
    pub xmap_last_map_id: i32,
    pub xmap_last_progress: Instant,
    pub map_loading_since: Option<Instant>,
    /// Wave 2: Auto harvest beans, clan donate/ask beans, pet-call attack, smart storage, sell <4★, auto trade.
    pub auto_harvest_beans: bool,
    pub silent_magic_tree_harvest: bool,
    pub last_harvest_bean_step: Instant,
    pub auto_donate_beans: bool,
    pub last_donate_bean_step: Instant,
    pub auto_ask_beans: bool,
    pub last_ask_bean_step: Instant,
    pub auto_attack_on_pet_call: bool,
    pub pet_last_call: Option<(String, Instant)>,
    pub last_pet_attack_pulse: Instant,
    pub auto_store_vip_to_box: bool,
    pub last_store_vip_step: Instant,
    pub last_store_vip_slot: Option<(usize, i16)>,
    pub store_vip_stall_count: u8,
    pub auto_sell_trash_under_4star: bool,
    pub last_sell_check: Instant,
    pub auto_sell_task: Option<crate::fleet_automation::AutoSellTask>,
    pub auto_trade_task: Option<crate::fleet_automation::AutoTradeTask>,
    /// Wave 3: Auto Nhiệm vụ Bò Mộng 24/24 + clean client auto-quit flag.
    pub bo_mong: crate::bo_mong::BoMongState,
    pub quit_requested: bool,
    /// Wave 4: Multi-tab Boss Scan, Focus Boss, Stick Boss, and Combo Boss.
    pub boss_hunt: crate::boss_hunt::BossHuntState,
    /// Wave 5: Auto Đập đồ, Auto Nội tại, Auto Vòng quay Thượng Đế.
    pub advanced: crate::advanced_utils::AdvancedUtilsState,
    /// Active Shop Auto Buy task (quantity-bounded).
    pub auto_buy: Option<AutoBuyTask>,
    /// C# `Pk9rPickMob` & `PickMobController` filters, skill list, and pick queue.
    pub pick_mob: PickMobState,
}

impl Default for ModConfig {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            auto_attack: false,
            auto_ak: false,
            dich_chuyen_pem: true,
            auto_pick: false,
            auto_revive: false,
            auto_revive_mode: 0,
            auto_skill_rotation: false,
            auto_dodge_boss: false,
            auto_reconnect: true,
            pick_only_mine: true,
            avoid_super_mob: false,
            cross_terrain: false,
            grid_inventory: true,
            classic_menu: false,
            show_boss_notify: true,
            show_world_chat: true,
            show_zone_chars: true,
            show_boss_line: false,
            show_farm_hud: false,
            hide_background: false,
            hide_other_players: false,
            reduce_effects: false,
            enhanced_combat_fx: true,
            show_fps: false,
            bgm_volume: 70,
            sfx_volume: 80,
            lock_position: false,
            lock_x: 0,
            lock_y: 0,
            mod_tab: 0,
            mobile_mode: cfg!(any(target_os = "android", target_os = "ios")),
            auto_bean_hp_percent: 25,
            auto_bean_mp_percent: 20,
            game_speed: 1.0,
            xmap_group: 0,
            xmap_target: None,
            xmap_path: Vec::new(),
            xmap_step: 0,
            xmap_wait_until: None,
            xmap_fixtl_step: 0,
            last_auto_step: now,
            last_pick_step: now,
            last_revive_step: now,
            last_bean_step: None,
            last_dodge_step: now - std::time::Duration::from_secs(5),
            auto_timed_uses: Vec::new(),
            auto_open_items: Vec::new(),
            auto_discard_non_skh: false,
            auto_discard_god_items: false,
            auto_discard_sets: Default::default(),
            auto_discard_existing_bag: false,
            discard_protected_bag: std::collections::BTreeMap::new(),
            pending_discard_pickup: None,
            discard_picked_sets: Default::default(),
            last_auto_open_step: now,
            last_discard_step: now,
            last_discard_attempt: None,
            auto_goback: false,
            goback_map_id: None,
            goback_zone_id: None,
            goback_x: None,
            goback_y: None,
            goback_lock_pos: false,
            goback_auto_farm: false,
            goback_auto_pick: false,
            goback_last_check: now,
            auto_empty_zone: false,
            auto_empty_zone_threshold: 2,
            silent_zone_query: false,
            pending_empty_zone_switch: false,
            last_empty_zone_step: now - std::time::Duration::from_secs(10),
            xmap_last_map_id: -1,
            xmap_last_progress: now,
            map_loading_since: None,
            auto_harvest_beans: false,
            silent_magic_tree_harvest: false,
            last_harvest_bean_step: now - std::time::Duration::from_secs(60),
            auto_donate_beans: false,
            last_donate_bean_step: now,
            auto_ask_beans: false,
            last_ask_bean_step: now - std::time::Duration::from_secs(305),
            auto_attack_on_pet_call: false,
            pet_last_call: None,
            last_pet_attack_pulse: now,
            auto_store_vip_to_box: false,
            last_store_vip_step: now,
            last_store_vip_slot: None,
            store_vip_stall_count: 0,
            auto_sell_trash_under_4star: false,
            last_sell_check: now,
            auto_sell_task: None,
            auto_trade_task: None,
            bo_mong: crate::bo_mong::BoMongState::default(),
            quit_requested: false,
            boss_hunt: crate::boss_hunt::BossHuntState::default(),
            advanced: crate::advanced_utils::AdvancedUtilsState::default(),
            auto_buy: None,
            pick_mob: PickMobState::default(),
        }
    }
}

impl ModConfig {
    #[must_use]
    pub fn any_auto_active(&self) -> bool {
        self.auto_attack
            || self.auto_ak
            || self.auto_pick
            || self.auto_revive
            || self.auto_revive_mode > 0
            || self.auto_dodge_boss
            || self.lock_position
            || self.xmap_target.is_some()
            || !self.auto_timed_uses.is_empty()
            || !self.auto_open_items.is_empty()
            || self.auto_discard_non_skh
            || self.auto_goback
            || self.auto_empty_zone
            || self.auto_harvest_beans
            || self.auto_donate_beans
            || self.auto_attack_on_pet_call
            || self.auto_store_vip_to_box
            || self.auto_sell_trash_under_4star
            || self.auto_trade_task.is_some()
            || self.auto_buy.is_some()
            || self.auto_sell_task.is_some()
            || self.bo_mong.enabled
            || self.boss_hunt.scan_task.is_some()
            || self.boss_hunt.auto_focus_boss
            || self.boss_hunt.auto_stick_boss
            || self.boss_hunt.auto_combo_mode > 0
            || self.advanced.upgrade.is_some()
            || self.advanced.intrinsic.is_some()
            || self.advanced.lucky_wheel.is_some()
    }

    pub fn apply_profile_farm(&mut self) {
        self.auto_attack = true;
        self.auto_ak = false;
        self.dich_chuyen_pem = true;
        self.auto_pick = true;
        self.auto_skill_rotation = true;
        self.auto_revive = true;
        self.auto_revive_mode = 1;
        self.auto_reconnect = true;
        self.avoid_super_mob = true;
        self.show_farm_hud = true;
        self.game_speed = 1.5;
    }

    pub fn apply_profile_boss(&mut self) {
        self.auto_attack = false;
        self.auto_dodge_boss = false;
        self.show_boss_line = true;
        self.show_boss_notify = true;
        self.show_zone_chars = true;
        self.enhanced_combat_fx = true;
        self.reduce_effects = false;
        self.hide_background = false;
        self.hide_other_players = false;
        self.auto_reconnect = true;
    }

    pub fn apply_profile_max_fps(&mut self) {
        self.hide_background = true;
        self.hide_other_players = true;
        self.reduce_effects = true;
        self.enhanced_combat_fx = false;
        self.show_fps = true;
    }
}

#[derive(Clone, Debug, Default)]
pub struct BootstrapChecklist {
    pub got_versions: bool,
    pub need_data: bool,
    pub need_map: bool,
    pub need_skill: bool,
    pub need_item: bool,
    pub sent_client_ok: bool,
}

impl BootstrapChecklist {
    pub fn is_ready_for_client_ok(&self) -> bool {
        self.got_versions
            && !self.need_data
            && !self.need_map
            && !self.need_skill
            && !self.need_item
            && !self.sent_client_ok
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum TypedInputAction {
    #[default]
    ServerPacket,
    AutoBuyShop {
        purchase_type: i8,
        item_id: i16,
        item_name: String,
    },
    AutoUpgradeCombine {
        kind: crate::advanced_utils::AutoUpgradeKind,
        target_slot: usize,
        spl_template_id: i16,
        item_name: String,
    },
}

#[derive(Clone, Debug)]
pub struct AutoBuyTask {
    pub purchase_type: i8,
    pub item_id: i16,
    pub item_name: String,
    pub target: u32,
    pub bought: u32,
    pub next_step_at: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct TypedInputField {
    pub label: String,
    pub kind: i8,
    pub value: String,
}

#[derive(Clone, Debug, Default)]
pub struct TypedInputForm {
    pub title: String,
    pub fields: Vec<TypedInputField>,
    pub active_field: usize,
    pub submit_action: TypedInputAction,
}

#[derive(Clone, Debug, Default)]
pub struct CombineState {
    pub forge: crate::crystal_forge::Forge,
    pub info_text: String,
    pub top_text: String,
    pub npc_id: i16,
    pub selected_bag_slots: Vec<i8>,
    pub last_result: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CombatFlagOption {
    pub index: i8,
    pub template_id: i16,
    pub options: Vec<ItemOptionValue>,
}

#[derive(Clone, Debug, Default)]
pub struct PlayerMenuState {
    pub player_id: i32,
    pub power: i64,
    pub caption: String,
}

#[derive(Clone, Debug)]
pub struct ItemTimeEntry {
    pub icon_id: i16,
    pub duration_secs: i32,
    pub updated_at: Instant,
}

impl ItemTimeEntry {
    #[must_use]
    pub fn remaining_secs(&self) -> i32 {
        let elapsed = i32::try_from(self.updated_at.elapsed().as_secs()).unwrap_or(i32::MAX);
        self.duration_secs.saturating_sub(elapsed).max(0)
    }

    #[must_use]
    pub fn label(&self) -> String {
        let rem = self.remaining_secs();
        let mins = rem / 60;
        if mins > 0 {
            format!("{mins}'")
        } else {
            format!("{rem}s")
        }
    }
}

#[derive(Clone, Debug)]
pub struct TextTimeEntry {
    pub id: i8,
    pub text: String,
    pub duration_secs: i32,
    pub updated_at: Instant,
}

impl TextTimeEntry {
    #[must_use]
    pub fn remaining_secs(&self) -> i32 {
        if self.duration_secs < 0 {
            return -1;
        }
        let elapsed = i32::try_from(self.updated_at.elapsed().as_secs()).unwrap_or(i32::MAX);
        self.duration_secs.saturating_sub(elapsed).max(0)
    }
}

#[derive(Clone, Debug)]
pub struct MabuEggInfo {
    pub npc_id: i16,
    pub image_id: i16,
    pub remaining_seconds: i32,
    pub updated_at: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct EventProgressBar {
    pub label: String,
    pub current: i16,
    pub maximum: i16,
    pub style: i16,
}

#[derive(Clone, Debug, Default)]
pub struct ConsignmentDraft {
    pub slot: i16,
    pub item_name: String,
    pub max_qty: i32,
    pub money_type: i8,
    pub price_text: String,
    pub qty_text: String,
    pub active_field: usize,
}

#[derive(Clone, Debug, Default)]
pub struct LootHistoryEntry {
    pub template_id: i16,
    pub name: String,
    pub icon_id: i16,
    pub detail: String,
}

/// Port of C# `InfoMe.cs` + `Info.cs` (`GameScr.info1`):
/// Flying guide companion (Puar / Namek bird / Saiyan robot) that swoops down from the top
/// of the screen beside the player with a white speech bubble and flapping wings, then flies back up.
#[derive(Clone, Debug)]
pub struct InfoGuideState {
    pub active_text: Option<String>,
    pub active_is_task: bool,
    pub queue: VecDeque<(String, bool)>,
    pub cmx: f32,
    pub cmy: f32,
    pub cmto_x: f32,
    pub cmto_y: f32,
    pub dir: i8,
    pub frame: usize,
    pub frame_timer: f32,
    pub bob_timer: f32,
    pub active_elapsed: f32,
    pub active_duration: f32,
    pub is_done: bool,
    pub needs_spawn_pos: bool,
}

impl Default for InfoGuideState {
    fn default() -> Self {
        Self {
            active_text: None,
            active_is_task: false,
            queue: VecDeque::with_capacity(12),
            cmx: 300.0,
            cmy: -60.0,
            cmto_x: 300.0,
            cmto_y: -60.0,
            dir: 1,
            frame: 0,
            frame_timer: 0.0,
            bob_timer: 0.0,
            active_elapsed: 0.0,
            active_duration: 3.0,
            is_done: true,
            needs_spawn_pos: true,
        }
    }
}

impl InfoGuideState {
    pub fn duration_for(text: &str, is_task: bool) -> f32 {
        // Exact C# `Info.cs:279-286`: speed = max(70, s.Length) ticks at ~28fps (~2.5s..6.0s),
        // with extra reading time (~4.3s..7.5s) for task guidance announcements.
        let ticks = if is_task {
            text.chars().count().clamp(120, 210) as f32
        } else {
            text.chars().count().clamp(70, 170) as f32
        };
        ticks / 28.0
    }

    /// Port of `InfoMe.addInfo(string s, int Type)` (`InfoMe.cs:321-350`).
    pub fn enqueue(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.queue.back().is_some_and(|(last, _)| last == trimmed)
            || (self.queue.is_empty()
                && self.active_text.as_deref() == Some(trimmed)
                && !self.is_done)
        {
            return;
        }
        if self.queue.len() > 10 {
            for _ in 0..5 {
                self.queue.pop_front();
            }
        }
        let owned = trimmed.to_owned();
        if self.active_text.is_none() || self.is_done {
            self.active_duration = Self::duration_for(&owned, false);
            self.active_text = Some(owned);
            self.active_is_task = false;
            self.active_elapsed = 0.0;
            self.is_done = false;
            if self.cmy <= -35.0 {
                self.needs_spawn_pos = true;
            }
        } else {
            self.queue.push_back((owned, false));
        }
    }

    /// Priority swoop-down announcement when completing a sub-task branch or receiving a new task.
    /// Immediately takes precedence over mundane pickup toasts so the helper pet flies down right away.
    pub fn enqueue_task(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.queue.back().is_some_and(|(last, _)| last == trimmed)
            || (self.queue.is_empty()
                && self.active_text.as_deref() == Some(trimmed)
                && !self.is_done)
        {
            return;
        }
        let owned = trimmed.to_owned();
        if self.active_text.is_none() || self.is_done || !self.active_is_task {
            let was_idle = self.is_done || self.active_text.is_none() || self.cmy <= -30.0;
            self.active_duration = Self::duration_for(&owned, true);
            self.active_text = Some(owned);
            self.active_is_task = true;
            self.active_elapsed = 0.0;
            self.is_done = false;
            if was_idle {
                self.needs_spawn_pos = true;
            }
        } else {
            self.queue.push_back((owned, true));
        }
    }

    pub fn is_visible(&self) -> bool {
        self.active_text.is_some() || self.cmy > -45.0
    }
}

#[derive(Clone, Debug)]
pub struct GlobalChatMessage {
    pub sender: String,
    pub text: String,
    pub player_id: i32,
    pub head: i16,
    pub head_icon: i16,
    pub is_private: bool,
    pub received_at: Instant,
    pub duration_secs: f32,
}

/// Exact port of C# `ShowBoss.cs`: parsed live boss spawn notification from `cmd 93` (`chatVip`).
#[derive(Clone, Debug)]
pub struct BossNotification {
    pub boss_name: String,
    pub map_name: String,
    pub map_id: Option<i32>,
    pub raw_text: String,
    pub spawned_at: Instant,
}

/// Case-insensitive substring search that returns exact byte ranges in `haystack`,
/// safe against Unicode case-folding length changes (e.g. `İ` -> `i\u{307}`, `ẞ` -> `ß`).
fn find_case_insensitive_span(haystack: &str, needle_lower: &str) -> Option<(usize, usize)> {
    let needle_chars: Vec<char> = needle_lower.chars().collect();
    if needle_chars.is_empty() {
        return Some((0, 0));
    }
    let hay_indices: Vec<(usize, char)> = haystack.char_indices().collect();
    if hay_indices.len() < needle_chars.len() {
        return None;
    }
    'outer: for start in 0..=(hay_indices.len() - needle_chars.len()) {
        let mut hay_pos = start;
        for &target in &needle_chars {
            let Some(&(_, ch)) = hay_indices.get(hay_pos) else {
                continue 'outer;
            };
            let mut lower = ch.to_lowercase();
            let first = lower.next()?;
            if first != target || lower.next().is_some() {
                continue 'outer;
            }
            hay_pos += 1;
        }
        let byte_start = hay_indices[start].0;
        let byte_end = hay_indices
            .get(hay_pos)
            .map_or(haystack.len(), |&(idx, _)| idx);
        return Some((byte_start, byte_end));
    }
    None
}

impl BossNotification {
    #[must_use]
    pub fn parse(raw: &str, map_names: &[String]) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches('!').trim();
        let marker = " vừa xuất hiện tại";
        let (marker_start, marker_end) = find_case_insensitive_span(trimmed, marker)?;
        let prefix = &trimmed[..marker_start];
        let boss_name = prefix
            .strip_prefix("BOSS ")
            .or_else(|| prefix.strip_prefix("Boss "))
            .or_else(|| prefix.strip_prefix("BOSS:"))
            .or_else(|| prefix.strip_prefix("Boss:"))
            .unwrap_or(prefix)
            .trim()
            .to_owned();
        if boss_name.is_empty() {
            return None;
        }
        let after_marker = &trimmed[marker_end..];
        let map_part =
            if let Some((zone_pos, _)) = find_case_insensitive_span(after_marker, " khu vực") {
                &after_marker[..zone_pos]
            } else {
                after_marker
            };
        let map_name = map_part.trim().trim_end_matches('.').trim().to_owned();
        if map_name.is_empty() {
            return None;
        }
        let target_lower = map_name.to_lowercase();
        let map_id = map_names
            .iter()
            .position(|name| name.trim().to_lowercase() == target_lower)
            .map(|id| id as i32);
        Some(Self {
            boss_name,
            map_name,
            map_id,
            raw_text: trimmed.to_owned(),
            spawned_at: Instant::now(),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PacketTrace {
    pub incoming: bool,
    pub command: i8,
    pub len: usize,
}

impl PacketTrace {
    #[must_use]
    pub fn format_line(self) -> String {
        let arrow = if self.incoming { "<<<" } else { ">>>" };
        format!("{arrow} cmd={} len={}", self.command, self.len)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ChatChannel {
    #[default]
    Zone,
    Global,
    Private(i32),
}

#[derive(Clone, Debug)]
pub struct ShenronState {
    pub map_id: i16,
    pub zone_id: i16,
    pub summoner_id: i32,
    pub summoner_name: String,
    pub rx: f32,
    pub ry: f32,
    pub dragon_kind: u8,
    pub started_at: crate::clock::Instant,
    pub departing_at: Option<crate::clock::Instant>,
}

pub struct GameState {
    pub screen: ScreenMode,
    pub active_panel: ActivePanel,
    pub server_host: String,
    pub server_port: u16,
    pub server_list_line: String,
    pub local_test_mode: bool,
    pub online_server_fallback: Option<(String, u16)>,
    pub username: String,
    pub password: String,
    pub login: crate::login::LoginFlow,
    pub new_char_name: String,
    pub new_char_gender: i8,
    pub new_char_hair: i8,
    pub status_banner: String,
    pub modal_notice: Option<String>,
    pub bootstrap: BootstrapChecklist,
    pub resources: crate::resources::ResourceBootstrap,
    pub tile_sets: Vec<Vec<TileSetRule>>,
    pub bg_item_defs: Vec<BgItemDef>,
    pub map_names: Vec<String>,
    pub npc_templates: Vec<NpcTemplate>,
    pub mob_templates: Vec<MobTemplate>,
    pub item_option_templates: Vec<ItemOptionTemplate>,
    pub item_templates: HashMap<i16, ItemTemplate>,
    pub skill_templates: HashMap<(u8, i16), SkillTemplate>,
    pub skill_levels_by_id: HashMap<i16, (i16, String, i16, SkillLevelInfo)>,
    pub caption_powers: Vec<i64>,
    pub caption_names: Vec<String>,
    pub head_avatars: HashMap<i16, i16>,
    pub player: PlayerSelf,
    pub pet: PetState,
    pub remote_players: HashMap<i32, RemotePlayer>,
    pub map: MapState,
    pub transition: crate::map_transition::MapTransition,
    pub transport: crate::transport::TransportRuntime,
    pub sound: crate::sound::SoundManager,
    pub pending_map_info: Option<Vec<u8>>,
    pub task: Option<TaskInfo>,
    pub npc_dialog: Option<NpcDialog>,
    pub(crate) npc_menu_ready_tick: u64,
    pub magic_tree: Option<crate::magic_tree::MagicTree>,
    pub zones: Vec<ZoneEntry>,
    pub(crate) zone_list_request: Option<ZoneListRequest>,
    pub shop: Option<ShopState>,
    pub shop_preview: ShopAppearancePreview,
    pub pending_sale: Option<SaleConfirmation>,
    pub pending_item_confirmation: Option<ItemConfirmation>,
    pub(crate) pending_bag_discard: Option<BagDiscardConfirmation>,
    pub clan: ClanState,
    pub trade: TradeState,
    pub friends: Vec<SocialContact>,
    pub enemies: Vec<SocialContact>,
    pub capsule_maps: Vec<CapsuleDestination>,
    pub boss_radar_locations: Vec<BossRadarLocation>,
    pub boss_radar_timers_supported: bool,
    pub boss_radar_received: Option<Instant>,
    pub boss_radar_pending: Option<Instant>,
    pub achievements: Vec<AchievementEntry>,
    pub radar_cards: Vec<RadarCardEntry>,
    pub consignment_pages: [u8; 5],
    pub typed_input: Option<TypedInputForm>,
    pub combine: CombineState,
    pub combat_flags: Vec<CombatFlagOption>,
    pub combat_flag_icons: HashMap<i8, i16>,
    pub player_menu: Option<PlayerMenuState>,
    pub mabu_egg: Option<MabuEggInfo>,
    pub(crate) auto_stat: Option<crate::stat_upgrade::AutoStat>,
    pub event_bar: Option<EventProgressBar>,
    pub item_times: Vec<ItemTimeEntry>,
    pub text_times: Vec<TextTimeEntry>,
    pub global_chat_feed: VecDeque<GlobalChatMessage>,
    pub world_chat_queue: VecDeque<GlobalChatMessage>,
    pub world_chat_active_started_at: Option<Instant>,
    pub chat_vip_queue: VecDeque<String>,
    pub chat_vip_x: f32,
    pub boss_notifications: VecDeque<BossNotification>,
    pub info_guide_sprites: [i16; 3],
    pub info_guide: InfoGuideState,
    pub info_toasts: VecDeque<(String, Instant)>,
    pub consignment_draft: Option<ConsignmentDraft>,
    pub loot_history: VecDeque<LootHistoryEntry>,
    pub chat_channel: ChatChannel,
    pub detailed_stats: [Option<DetailedStatsSnapshot>; 2],
    pub target: TargetSelection,
    pub mod_config: ModConfig,
    pub farm_stats: FarmStats,
    pub mobile_touch: crate::mobile_touch::MobileTouchState,
    pub chat_input_open: bool,
    pub chat_input: String,
    pub chat_opened_tick: u64,
    pub chat_history: VecDeque<String>,
    pub chat_history_cursor: Option<usize>,
    pub chat_backspace_held_since: Option<Instant>,
    pub chat_backspace_last_repeat: Option<Instant>,
    pub logs: VecDeque<String>,
    pub packet_history: VecDeque<PacketTrace>,
    pub selected_inventory_slot: usize,
    pub item_dialog_open: bool,
    pub dead_menu_open: bool,
    pub camera_x: f32,
    pub camera_y: f32,
    pub camera: LegacyCamera,
    pub screen_shock: u8,
    pub tick: u64,
    pub darts: Vec<crate::combat::ActiveDart>,
    pub arrows: Vec<crate::combat::ActiveArrow>,
    pub server_effects: Vec<crate::combat::ActiveServerEffect>,
    pub fly_texts: Vec<crate::combat::FlyText>,
    pub attack_impacts: Vec<crate::combat::AttackImpact>,
    pub hoa_long_effects: Vec<crate::combat::HoaLongLienHoanEffect>,
    pub soul_wisps: Vec<crate::combat::SoulWispEffect>,
    pub soul_bursts: Vec<crate::combat::SoulAbsorbBurst>,
    pub mob_last_attackers: HashMap<u8, i32>,
    pub skills: Vec<crate::assets::SkillPaint>,
    pub darts_info: Vec<crate::assets::DartInfo>,
    pub arrows_info: Vec<crate::assets::ArrowPaint>,
    pub effects_info: Vec<crate::assets::EffectCharPaint>,
    pub mob_visuals: HashMap<u8, crate::mob::MobAnimation>,
    pub combat_asset_revision: u64,
    pub simulation_tick: u64,
    pub combat_seed: u32,
    pub dust: [Option<crate::combat_runtime::GroundParticle>; 2],
    pub splashes: [Option<crate::combat_runtime::GroundParticle>; 2],
    pub world_effects: Vec<crate::world_effects::WorldEffect>,
    pub special_effects: Vec<crate::special_effects::SpecialEffect>,
    pub summoned_mobs: HashMap<i32, crate::summoned_mobs::SummonedMob>,
    pub world_effect_orders: HashMap<i16, Vec<usize>>,
    pub world_effect_status_orders: HashMap<i16, Vec<Vec<usize>>>,
    pub shenron: Option<ShenronState>,
}

impl GameState {
    pub(crate) fn intrinsic_dialog_open(&self) -> bool {
        self.active_panel == ActivePanel::Skills
            && self.npc_dialog.as_ref().is_some_and(|dialog| dialog.npc_id == INTRINSIC_DIALOG_NPC_ID)
    }

    pub(crate) fn dismiss_npc_dialog(&mut self) {
        self.npc_dialog = None;
        if self.active_panel == ActivePanel::NpcMenu {
            self.active_panel = ActivePanel::None;
        }
    }

    pub(crate) fn mabu_egg_at(&self, npc: &NpcEntity) -> Option<&MabuEggInfo> {
        self.mabu_egg.as_ref().filter(|egg| {
            i16::from(npc.template_id) == egg.npc_id
                && self.map.map_id == 21 + i32::from(self.player.gender)
                && npc.status != 15
        })
    }

    pub(crate) fn npc_interactable(&self, npc: &NpcEntity) -> bool {
        npc.status != 15 && (npc.template_id != 50 || self.mabu_egg_at(npc).is_some())
    }

    pub(crate) fn detailed_stat_rows(
        &self,
        subject: usize,
    ) -> impl Iterator<Item = (&str, &str)> + Clone {
        const GOHAN: &str = "Sét Gohan";
        const NO_SET: &str = "Sét kích hoạt";
        const COUNTS: [&str; 6] = ["", "1/5 món", "2/5 món", "3/5 món", "4/5 món", "5/5 món"];
        let is_gohan = |label: &str| matches!(label, GOHAN | "Set Gohan");
        let snapshot = self.detailed_stats[subject].as_ref().filter(|s| s.available);
        let rows = snapshot.map_or(&[][..], |s| s.rows.as_slice());
        // Older servers stop counting at the first empty body slot.
        let gohan_value = (snapshot.is_some() && subject == 0 && !self.player.equipment.is_empty())
            .then(|| {
                let pieces = self
                    .player
                    .equipment
                    .iter()
                    .take(5)
                    .flatten()
                    .filter(|item| {
                        item.options
                            .iter()
                            .find(|option| matches!(option.option_id, 233 | 234 | 263..=272))
                            .is_some_and(|option| matches!(option.option_id, 233 | 234))
                    })
                    .count();
                COUNTS[pieces]
            });
        let added_gohan = gohan_value
            .filter(|value| !value.is_empty() && !rows.iter().any(|(label, _)| is_gohan(label)));
        let appended_gohan = added_gohan
            .filter(|_| !rows.iter().any(|(label, _)| label == NO_SET))
            .map(|value| (GOHAN, value));
        rows.iter()
            .filter_map(move |(label, value)| match (gohan_value, added_gohan) {
                (Some(""), _) if is_gohan(label) => None,
                (Some(count), _) if is_gohan(label) => Some((label.as_str(), count)),
                (_, Some(count)) if label == NO_SET => Some((GOHAN, count)),
                _ => Some((label.as_str(), value.as_str())),
            })
            .chain(appended_gohan)
    }

    #[must_use]
    pub fn new(host: String, port: u16) -> Self {
        Self {
            screen: ScreenMode::Login,
            active_panel: ActivePanel::None,
            server_host: host,
            server_port: port,
            server_list_line: String::new(),
            local_test_mode: false,
            online_server_fallback: None,
            username: String::new(),
            password: String::new(),
            login: crate::login::LoginFlow::default(),
            new_char_name: String::new(),
            new_char_gender: 1,
            new_char_hair: 0,
            status_banner: "Sẵn sàng kết nối máy chủ".to_owned(),
            modal_notice: None,
            bootstrap: BootstrapChecklist::default(),
            resources: Default::default(),
            tile_sets: Vec::new(),
            bg_item_defs: Vec::new(),
            map_names: Vec::new(),
            npc_templates: Vec::new(),
            mob_templates: Vec::new(),
            item_option_templates: Vec::new(),
            item_templates: HashMap::new(),
            skill_templates: HashMap::new(),
            skill_levels_by_id: HashMap::new(),
            caption_powers: Vec::new(),
            caption_names: Vec::new(),
            head_avatars: HashMap::new(),
            player: PlayerSelf {
                dir: 1,
                speed: 4,
                ..PlayerSelf::default()
            },
            pet: PetState::default(),
            remote_players: HashMap::new(),
            map: MapState::default(),
            transition: Default::default(),
            transport: Default::default(),
            sound: Default::default(),
            pending_map_info: None,
            task: None,
            npc_dialog: None,
            npc_menu_ready_tick: 0,
            magic_tree: None,
            zones: Vec::new(),
            zone_list_request: None,
            shop: None,
            shop_preview: ShopAppearancePreview::default(),
            pending_sale: None,
            pending_item_confirmation: None,
            pending_bag_discard: None,
            clan: ClanState::default(),
            trade: TradeState::default(),
            friends: Vec::new(),
            enemies: Vec::new(),
            capsule_maps: Vec::new(),
            boss_radar_locations: Vec::new(),
            boss_radar_timers_supported: false,
            boss_radar_received: None,
            boss_radar_pending: None,
            achievements: Vec::new(),
            radar_cards: Vec::new(),
            consignment_pages: [0; 5],
            typed_input: None,
            combine: CombineState::default(),
            combat_flags: Vec::new(),
            combat_flag_icons: HashMap::new(),
            player_menu: None,
            mabu_egg: None,
            auto_stat: None,
            event_bar: None,
            item_times: Vec::new(),
            text_times: Vec::new(),
            global_chat_feed: VecDeque::with_capacity(24),
            world_chat_queue: VecDeque::with_capacity(12),
            world_chat_active_started_at: None,
            chat_vip_queue: VecDeque::with_capacity(12),
            chat_vip_x: 1024.0,
            boss_notifications: VecDeque::with_capacity(6),
            info_guide_sprites: [0; 3],
            info_guide: InfoGuideState::default(),
            info_toasts: VecDeque::with_capacity(8),
            consignment_draft: None,
            loot_history: VecDeque::with_capacity(64),
            chat_channel: ChatChannel::Zone,
            detailed_stats: [None, None],
            target: TargetSelection::default(),
            mod_config: ModConfig::default(),
            farm_stats: FarmStats::default(),
            mobile_touch: crate::mobile_touch::MobileTouchState::default(),
            chat_input_open: false,
            chat_input: String::new(),
            chat_opened_tick: 0,
            chat_history: VecDeque::with_capacity(20),
            chat_history_cursor: None,
            chat_backspace_held_since: None,
            chat_backspace_last_repeat: None,
            logs: VecDeque::with_capacity(120),
            packet_history: VecDeque::with_capacity(120),
            selected_inventory_slot: 0,
            item_dialog_open: false,
            dead_menu_open: false,
            camera_x: 0.0,
            camera_y: 0.0,
            camera: LegacyCamera::default(),
            screen_shock: 0,
            tick: 0,
            darts: Vec::new(),
            arrows: Vec::new(),
            server_effects: Vec::new(),
            fly_texts: Vec::new(),
            attack_impacts: Vec::new(),
            hoa_long_effects: Vec::new(),
            soul_wisps: Vec::new(),
            soul_bursts: Vec::new(),
            mob_last_attackers: HashMap::new(),
            skills: Vec::new(),
            darts_info: Vec::new(),
            arrows_info: Vec::new(),
            effects_info: Vec::new(),
            mob_visuals: HashMap::new(),
            combat_asset_revision: u64::MAX,
            simulation_tick: 0,
            combat_seed: 0x4355_4f4e,
            dust: [None; 2],
            splashes: [None; 2],
            world_effects: Vec::new(),
            special_effects: Vec::new(),
            summoned_mobs: HashMap::new(),
            world_effect_orders: HashMap::new(),
            world_effect_status_orders: HashMap::new(),
            shenron: None,
        }
    }

    #[must_use]
    pub fn get_skill(&self, id: i16) -> Option<&crate::assets::SkillPaint> {
        let idx = usize::try_from(id).ok()?;
        self.skills.get(idx)
    }

    pub fn open_chat(&mut self, channel: ChatChannel) {
        self.chat_channel = channel;
        self.chat_input.clear();
        self.chat_input_open = true;
        self.chat_opened_tick = self.tick;
        self.chat_history_cursor = None;
        self.chat_backspace_held_since = None;
        self.chat_backspace_last_repeat = None;
    }

    pub fn close_chat(&mut self) {
        self.chat_input.clear();
        self.chat_input_open = false;
        self.chat_history_cursor = None;
        self.chat_backspace_held_since = None;
        self.chat_backspace_last_repeat = None;
    }

    pub fn record_chat_history(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.chat_history.front().map(String::as_str) != Some(trimmed) {
            if self.chat_history.len() >= 20 {
                self.chat_history.pop_back();
            }
            self.chat_history.push_front(trimmed.to_owned());
        }
        self.chat_history_cursor = None;
    }

    pub fn push_info_toast(&mut self, text: String) {
        self.info_guide.enqueue(text.clone());
        if self.info_toasts.len() >= 6 {
            self.info_toasts.pop_front();
        }
        self.info_toasts.push_back((text, Instant::now()));
    }

    #[must_use]
    pub fn get_dart_info(&self, id: usize) -> Option<&crate::assets::DartInfo> {
        self.darts_info.get(id)
    }

    #[must_use]
    pub fn get_arrow_paint(&self, id: usize) -> Option<&crate::assets::ArrowPaint> {
        self.arrows_info.get(id)
    }

    #[must_use]
    pub fn get_effect_paint(&self, id: i16) -> Option<&crate::assets::EffectCharPaint> {
        if id <= 0 {
            return None;
        }
        let idx = (id - 1) as usize;
        if let Some(eff) = self.effects_info.get(idx).filter(|eff| eff.id_ef == id) {
            return Some(eff);
        }
        self.effects_info.iter().find(|e| e.id_ef == id)
    }

    pub fn add_fly_text(&mut self, mut text: crate::combat::FlyText) {
        if self.fly_texts.len() >= 18 {
            if let Some(pos) = self
                .fly_texts
                .iter()
                .position(|entry| entry.color != crate::combat::FlyTextColor::Fatal)
            {
                self.fly_texts.remove(pos);
            } else {
                self.fly_texts.remove(0);
            }
        }
        for previous in &self.fly_texts {
            if text.dy < 0
                && (i32::from(text.x) - i32::from(previous.x)).abs() <= 24
                && text.y_to == previous.y_to
            {
                text.y_to = text.y_to.saturating_add(12);
            }
        }
        self.fly_texts.push(text);
    }

    pub fn spawn_attack_impact(&mut self, x: i16, y: i16, critical: bool) {
        if !self.mod_config.enhanced_combat_fx || self.mod_config.reduce_effects {
            return;
        }
        if self.attack_impacts.len() >= 28 {
            self.attack_impacts.remove(0);
        }
        self.combat_seed = self
            .combat_seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.attack_impacts
            .push(crate::combat::AttackImpact::new(x, y, critical, self.combat_seed));
    }

    #[must_use]
    pub fn equipment_has_lien_hoan_set(equipment: &[Option<ItemEntry>]) -> bool {
        let Some(pieces) = equipment.get(..5) else {
            return false;
        };
        pieces.iter().all(|slot| {
            slot.as_ref().is_some_and(|item| {
                item.options
                    .iter()
                    .any(|option| matches!(option.option_id, 251 | 254))
            })
        })
    }

    pub fn spawn_hoa_long_lien_hoan(
        &mut self,
        caster_id: i32,
        caster_x: i16,
        caster_y: i16,
        target_x: i16,
        target_y: i16,
        dir: i8,
    ) {
        if self.mod_config.reduce_effects {
            return;
        }
        // Keep at most 1 active effect per caster when spamming so the golden Fire Dragon
        // chains cleanly without overlapping clutter.
        self.hoa_long_effects
            .retain(|fx| fx.caster_id != caster_id || fx.tick < 6);
        if self.hoa_long_effects.len() >= 12 {
            self.hoa_long_effects.remove(0);
        }
        self.combat_seed = self
            .combat_seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.hoa_long_effects.push(
            crate::combat::HoaLongLienHoanEffect::new(
                caster_id,
                caster_x,
                caster_y,
                target_x,
                target_y,
                dir,
                self.combat_seed,
            ),
        );
    }

    #[must_use]
    pub fn equipment_has_van_hon_phien_combo(equipment: &[Option<ItemEntry>]) -> bool {
        let has_costume = equipment
            .get(5)
            .and_then(|slot| slot.as_ref())
            .is_some_and(|item| item.template_id == VAN_HON_PHIEN_COSTUME_TEMPLATE_ID);
        let has_banner = equipment
            .get(8)
            .and_then(|slot| slot.as_ref())
            .is_some_and(|item| item.template_id == VAN_HON_PHIEN_BANNER_TEMPLATE_ID);
        has_costume && has_banner
    }

    #[must_use]
    pub fn local_has_van_hon_phien_combo(&self) -> bool {
        Self::equipment_has_van_hon_phien_combo(&self.player.equipment)
    }

    #[must_use]
    pub fn actor_has_van_hon_phien_combo(&self, actor_id: i32) -> bool {
        if actor_id == self.player.id {
            self.local_has_van_hon_phien_combo()
        } else {
            self.remote_players.get(&actor_id).is_some_and(|remote| {
                remote.head == VAN_HON_PHIEN_COSTUME_HEAD_ID
                    && remote.bag == VAN_HON_PHIEN_BANNER_BAG_ID
            })
        }
    }

    #[must_use]
    pub fn local_van_hon_phien_souls(&self) -> Option<u16> {
        let banner = self
            .player
            .equipment
            .get(8)
            .and_then(|slot| slot.as_ref())
            .filter(|item| item.template_id == VAN_HON_PHIEN_BANNER_TEMPLATE_ID)?;
        banner
            .options
            .iter()
            .find(|opt| opt.option_id == VAN_HON_PHIEN_PROGRESS_OPTION_ID)
            .map(|opt| opt.param.min(VAN_HON_PHIEN_MAX_SOULS))
    }

    #[must_use]
    pub fn van_hon_phien_flag_anchor(&self, actor_id: i32) -> Option<(f32, f32)> {
        if actor_id == self.player.id {
            Some((
                f32::from(self.player.x) - 8.0 * f32::from(self.player.dir),
                f32::from(self.player.y) - 24.0,
            ))
        } else {
            self.remote_players.get(&actor_id).map(|remote| {
                (
                    f32::from(remote.x) - 8.0 * f32::from(remote.dir),
                    f32::from(remote.y) - 24.0,
                )
            })
        }
    }

    pub fn spawn_van_hon_phien_soul_flight(
        &mut self,
        mob_x: f32,
        mob_y: f32,
        target_player_id: i32,
    ) {
        if self.mod_config.reduce_effects {
            return;
        }
        let Some((tx, ty)) = self.van_hon_phien_flag_anchor(target_player_id) else {
            return;
        };
        const SPECS: [(u8, u8, f32, f32, bool); 3] = [
            (0, 23, 1.0, 1.05, true),
            (3, 26, -1.0, 0.92, false),
            (6, 29, 0.55, 1.25, false),
        ];
        for (delay, max_ticks, arc_sign, arc_scale, is_primary) in SPECS {
            if self.soul_wisps.len() >= 72 {
                self.soul_wisps.remove(0);
            }
            self.combat_seed = self
                .combat_seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let jitter_x = (((self.combat_seed & 0x0F) as f32) - 7.5) * 0.9;
            let jitter_y = ((((self.combat_seed >> 4) & 0x0F) as f32) - 7.5) * 0.7;
            self.soul_wisps.push(crate::combat::SoulWispEffect::new(
                mob_x + jitter_x,
                mob_y + jitter_y,
                target_player_id,
                tx,
                ty,
                delay,
                max_ticks,
                arc_sign,
                arc_scale,
                is_primary,
                self.combat_seed,
            ));
        }
    }

    /// Resets transient map-scoped UI overlays, dialogs, and status effects on map/zone change.
    pub fn clear_map_scoped_state(&mut self) {
        self.mabu_egg = None;
        self.event_bar = None;
        self.npc_dialog = None;
        self.npc_menu_ready_tick = 0;
        self.shop = None;
        self.clear_shop_preview();
        self.pending_sale = None;
        self.pending_item_confirmation = None;
        self.pending_bag_discard = None;
        self.consignment_draft = None;
        self.typed_input = None;
        self.player_menu = None;
        self.trade = TradeState::default();
        self.zones.clear();
        self.item_dialog_open = false;
        self.player.status_effects = Default::default();
        self.player.chat = None;
        self.mod_config.lock_position = false;
        self.mod_config.pick_mob.is_picking_items = false;
        self.mod_config.pick_mob.item_picks_queue.clear();
        self.mod_config.pick_mob.index_item_pick = 0;
        self.mod_config.pick_mob.last_fly_snap_tick = None;
        self.close_chat();
    }

    /// Resets all per-session / per-character runtime state on disconnect, account switch, or
    /// fresh character login (`handle_player_data_sub0`) to prevent cross-account state bleed.
    pub fn reset_session_state(&mut self) {
        self.auto_stat = None;
        self.clear_combat_entities();
        self.clear_map_scoped_state();
        self.player.dead = false;
        self.player.death_flight = None;
        self.player.flag = 0;
        self.player.clan_id = -1;
        self.player.selected_skill = 0;
        self.dead_menu_open = false;
        self.active_panel = ActivePanel::None;
        self.remote_players.clear();
        self.map = MapState::default();
        self.pending_map_info = None;
        self.magic_tree = None;
        self.task = None;
        self.item_times.clear();
        self.text_times.clear();
        self.combine = CombineState::default();
        self.combat_flags.clear();
        self.combat_flag_icons.clear();
        self.target = TargetSelection::default();
        self.pet = PetState::default();
        self.clan = Default::default();
        self.friends.clear();
        self.enemies.clear();
        self.radar_cards.clear();
        self.detailed_stats = [None, None];
        self.bootstrap = BootstrapChecklist::default();
        self.transition = Default::default();
        self.transport = Default::default();
        self.mod_config.auto_attack = false;
        self.mod_config.auto_ak = false;
        self.mod_config.xmap_target = None;
        self.mod_config.xmap_path.clear();
        self.mod_config.xmap_step = 0;
        self.mod_config.xmap_wait_until = None;
        self.mod_config.xmap_fixtl_step = 0;
        self.mod_config.lock_position = false;
        self.mod_config.pending_discard_pickup = None;
        self.mod_config.discard_picked_sets.clear();
    }

    pub fn clear_shop_preview(&mut self) {
        self.shop_preview = ShopAppearancePreview::default();
    }

    /// Port of C# `Char.setPartTemp(head, body, leg, bag)` (`Char.cs:7582-7600`)
    /// plus client-side template fallback for armor (`type 0/1`) and back accessories (`type 11`)
    /// when the shop packet omits `has_appearance`.
    pub fn apply_shop_preview(&mut self, offer: &ShopOffer) -> bool {
        let head = (offer.head >= 0).then_some(offer.head);
        let mut body = (offer.body >= 0).then_some(offer.body);
        let mut leg = (offer.leg >= 0).then_some(offer.leg);
        let mut bag = (offer.bag >= 0).then_some(offer.bag);

        if let Some(template) = self.item_templates.get(&offer.template_id) {
            if template.part >= 0 {
                match template.item_type {
                    0 if body.is_none() => body = Some(template.part),
                    1 if leg.is_none() => leg = Some(template.part),
                    11 if bag.is_none() => bag = Some(template.part),
                    _ => {}
                }
            }
        }

        let mut applied = false;
        if let Some(head) = head {
            self.shop_preview.head = Some(head);
            applied = true;
        }
        if let Some(body) = body {
            self.shop_preview.body = Some(body);
            applied = true;
        }
        if let Some(leg) = leg {
            self.shop_preview.leg = Some(leg);
            applied = true;
        }
        if let Some(raw_bag) = bag {
            let mapped = if raw_bag == 83 { 205 } else { raw_bag };
            if let Ok(bag_u8) = u8::try_from(mapped) {
                self.shop_preview.bag = Some(bag_u8);
                applied = true;
            }
        }
        applied
    }

    #[must_use]
    pub(crate) fn own_pet_actor_id(&self) -> Option<i32> {
        (self.player.id > 0).then(|| -self.player.id)
    }

    pub(crate) fn pet_preview_parts(&self) -> Option<(i16, i16, i16)> {
        if !self.pet.loaded {
            return None;
        }
        let actor = self
            .own_pet_actor_id()
            .and_then(|id| self.remote_players.get(&id))
            .filter(|actor| actor.is_pet_actor());
        actor
            .map(|actor| (actor.head, actor.body, actor.leg))
            .or(self.pet.appearance)
            .or(Some((self.pet.head, self.pet.body, self.pet.leg)))
    }

    pub fn effective_player_head(&self) -> i16 {
        if self.active_panel == ActivePanel::Shop {
            self.shop_preview.head.unwrap_or(self.player.head)
        } else {
            self.player.head
        }
    }

    #[must_use]
    pub fn effective_player_body(&self) -> i16 {
        if self.active_panel == ActivePanel::Shop {
            self.shop_preview.body.unwrap_or(self.player.body)
        } else {
            self.player.body
        }
    }

    #[must_use]
    pub fn effective_player_leg(&self) -> i16 {
        if self.active_panel == ActivePanel::Shop {
            self.shop_preview.leg.unwrap_or(self.player.leg)
        } else {
            self.player.leg
        }
    }

    #[must_use]
    pub fn effective_player_bag(&self) -> u8 {
        if self.active_panel == ActivePanel::Shop {
            self.shop_preview.bag.unwrap_or(self.player.bag)
        } else {
            self.player.bag
        }
    }

    /// Clears server-scoped catalog & social caches when switching to a different server.
    pub fn reset_server_catalog(&mut self) {
        self.reset_session_state();
        self.map_names.clear();
        self.npc_templates.clear();
        self.mob_templates.clear();
        self.item_option_templates.clear();
        self.item_templates.clear();
        self.skill_templates.clear();
        self.skill_levels_by_id.clear();
        self.bg_item_defs.clear();
        self.tile_sets.clear();
        self.caption_powers.clear();
        self.caption_names.clear();
        self.head_avatars.clear();
        self.mob_visuals.clear();
        self.world_effect_orders.clear();
        self.world_effect_status_orders.clear();
        self.boss_notifications.clear();
        self.chat_vip_queue.clear();
        self.world_chat_queue.clear();
        self.world_chat_active_started_at = None;
        self.global_chat_feed.clear();
        self.loot_history.clear();
        self.info_guide = InfoGuideState::default();
        self.info_toasts.clear();
    }

    pub fn clear_combat_entities(&mut self) {
        self.transport.clear_map();
        self.sound.clear_transient();
        self.screen_shock = 0;
        self.darts.clear();
        self.arrows.clear();
        self.server_effects.clear();
        self.fly_texts.clear();
        self.attack_impacts.clear();
        self.hoa_long_effects.clear();
        self.soul_wisps.clear();
        self.soul_bursts.clear();
        self.mob_last_attackers.clear();
        self.player.attack_state = None;
        self.player.pending_hit = None;
        self.player.is_injure = 0;
        self.dust = [None; 2];
        self.splashes = [None; 2];
        self.world_effects.clear();
        self.special_effects.clear();
        self.summoned_mobs.clear();
        self.player.visuals.clear_actions();
        for player in self.remote_players.values_mut() {
            player.attack_state = None;
            player.pending_hit = None;
            player.visuals.clear_actions();
        }
    }

    pub fn push_log(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.status_banner = text.clone();
        if self.logs.len() >= 100 {
            self.logs.pop_front();
        }
        self.logs.push_back(text);
    }

    pub fn push_packet_trace(&mut self, incoming: bool, command: i8, len: usize) {
        if self.packet_history.len() >= 100 {
            self.packet_history.pop_front();
        }
        self.packet_history.push_back(PacketTrace {
            incoming,
            command,
            len,
        });
    }

    #[must_use]
    pub fn format_option(&self, opt: &ItemOptionValue) -> String {
        let direct = self
            .item_option_templates
            .get(usize::from(opt.option_id))
            .filter(|tpl| tpl.id == opt.option_id);
        if let Some(tpl) = direct
            .or_else(|| {
                self.item_option_templates
                    .iter()
                    .find(|tpl| tpl.id == opt.option_id)
            })
            .filter(|tpl| !tpl.name.trim().is_empty())
        {
            tpl.name.replace('#', &opt.param.to_string())
        } else if opt.option_id == VAN_HON_PHIEN_PROGRESS_OPTION_ID {
            format!(
                "Tích hồn: {}/{} lính (CT Vương Lâm)",
                opt.param.min(VAN_HON_PHIEN_MAX_SOULS),
                VAN_HON_PHIEN_MAX_SOULS
            )
        } else {
            format!("Opt #{}: {}", opt.option_id, opt.param)
        }
    }

    /// Port of `Char.getStrLevel()` (`Char.cs:1413-1416`) using server `caption_powers` & `caption_names` (cmd `-41`).
    #[must_use]
    pub fn player_level_text(&self) -> String {
        if self.caption_names.is_empty() || self.caption_powers.is_empty() {
            return String::new();
        }
        let power = self.player.power.max(0);
        let mut level = 0usize;
        for (idx, &threshold) in self.caption_powers.iter().enumerate() {
            if power >= threshold {
                level = idx;
            } else {
                break;
            }
        }
        let name = self
            .caption_names
            .get(level)
            .or_else(|| self.caption_names.last())
            .map_or("", String::as_str);
        if name.is_empty() {
            return String::new();
        }
        let cur_threshold = self.caption_powers.get(level).copied().unwrap_or(0);
        let percent_bp = if let Some(&next_threshold) = self.caption_powers.get(level + 1) {
            let span = next_threshold.saturating_sub(cur_threshold).max(1);
            ((power.saturating_sub(cur_threshold).max(0) as i128 * 10_000) / (span as i128))
                .clamp(0, 9999) as i64
        } else {
            0
        };
        format!("{name}+{}.{:02}%", percent_bp / 100, percent_bp % 100)
    }
}

pub fn parse_tile_set_info(bytes: &[u8]) -> Result<Vec<Vec<TileSetRule>>, ProtocolError> {
    let mut reader = MessageReader::new(bytes);
    let tile_set_count = usize::from(reader.read_u8()?);
    let mut sets = Vec::with_capacity(tile_set_count);
    for _ in 0..tile_set_count {
        let rule_count = usize::from(reader.read_u8()?);
        let mut rules = Vec::with_capacity(rule_count);
        for _ in 0..rule_count {
            let flag = reader.read_i32()?;
            let idx_count = usize::from(reader.read_u8()?);
            let mut indices = Vec::with_capacity(idx_count);
            for _ in 0..idx_count {
                indices.push(reader.read_u8()?);
            }
            rules.push(TileSetRule { flag, indices });
        }
        sets.push(rules);
    }
    Ok(sets)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaleConfirmation {
    pub item_type: i8,
    pub slot: i16,
    pub info: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemConfirmation {
    pub kind: ItemConfirmationKind,
    pub container: i8,
    pub slot: i8,
    pub template_id: i16,
    pub info: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemConfirmationKind {
    Use,
    Drop,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum BagDiscardConfirmation {
    Enable,
    ChangeScope,
    IncludeGod,
}

impl ItemConfirmationKind {
    pub fn confirm_action(self) -> i8 {
        match self {
            Self::Use => 3,
            Self::Drop => 2,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClanMember {
    pub id: i32,
    pub head: i16,
    pub head_icon: i16,
    pub leg: i16,
    pub body: i16,
    pub name: String,
    pub role: i8,
    pub power_text: String,
    pub donate: i32,
    pub receive_donate: i32,
    pub clan_point: i32,
    pub cur_clan_point: i32,
    pub join_time_sec: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClanMessageEntry {
    pub msg_type: i8,
    pub id: i32,
    pub player_id: i32,
    pub player_name: String,
    pub role: i8,
    pub time: i32,
    pub text: String,
    pub color: i8,
    pub receive: i8,
    pub max_cap: i8,
    pub new_message: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClanSummary {
    pub id: i32,
    pub name: String,
    pub slogan: String,
    pub img_id: u8,
    pub power_text: String,
    pub leader_name: String,
    pub curr_member: u8,
    pub max_member: u8,
    pub date: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClanInfo {
    pub id: i32,
    pub name: String,
    pub slogan: String,
    pub img_id: u8,
    pub power_text: String,
    pub leader_name: String,
    pub curr_member: u8,
    pub max_member: u8,
    pub my_role: i8,
    pub clan_point: i32,
    pub level: i8,
    pub next_level_exp: i32,
    pub members: Vec<ClanMember>,
    pub messages: Vec<ClanMessageEntry>,
}

impl ClanInfo {
    /// Port of `Clan.getExperienceProgress()` (`Clan.cs:36-47`).
    #[must_use]
    pub fn experience_progress(&self) -> String {
        if self.next_level_exp > 0 {
            format!("{}/{}", self.clan_point, self.next_level_exp)
        } else if self.next_level_exp == 0 {
            format!("{} (Tối đa)", self.clan_point)
        } else {
            self.clan_point.to_string()
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClanInvite {
    pub text: String,
    pub clan_id: i32,
    pub code: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClanFlagOption {
    pub id: u8,
    pub name: String,
    pub gold: i32,
    pub gems: i32,
}

#[derive(Clone, Debug, Default)]
pub struct ClanState {
    pub my_clan: Option<ClanInfo>,
    pub search_results: Vec<ClanSummary>,
    pub search_report: Option<String>,
    pub viewed_members: Vec<ClanMember>,
    pub pending_invite: Option<ClanInvite>,
    pub pending_kick_member: Option<i32>,
    pub flag_options: Vec<ClanFlagOption>,
    pub clan_images: HashMap<u8, Vec<i16>>,
    pub requested_clan_images: std::collections::HashSet<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapsuleDestination {
    pub map_name: String,
    pub planet_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AchievementEntry {
    pub info1: String,
    pub info2: String,
    pub money: i16,
    pub finished: bool,
    pub received: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RadarCardOption {
    pub option_id: u16,
    pub param: i16,
    pub required_level: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RadarPortrait {
    Mob(i16),
    Character { head: i16, body: i16, leg: i16, bag: i16 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RadarCardEntry {
    pub id: i16,
    pub icon_id: i16,
    pub rank: i8,
    pub amount: u8,
    pub max_amount: u8,
    pub portrait: RadarPortrait,
    pub name: String,
    pub info: String,
    pub level: i8,
    pub active: bool,
    pub options: Vec<RadarCardOption>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SocialContact {
    pub id: i32,
    pub head: i16,
    pub head_icon: i16,
    pub body: i16,
    pub leg: i16,
    pub bag: i16,
    pub name: String,
    pub power_text: String,
    pub online: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TradeState {
    pub pending_invite_from: Option<i32>,
    pub invite_received_at: Option<Instant>,
    pub partner_id: Option<i32>,
    pub partner_name: String,
    /// Manual selections stay editable until Lock. The wire protocol only adds items.
    pub draft_items: Vec<(i8, ItemEntry)>,
    pub back_requested: bool,
    pub my_gold: i64,
    pub my_items: Vec<(i8, ItemEntry)>,
    pub my_locked: bool,
    pub my_confirmed: bool,
    pub partner_gold: i64,
    pub partner_items: Vec<ItemEntry>,
    pub partner_locked: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PetSkillSlot {
    Learned { skill_id: i16 },
    Locked { unlock_text: String },
}

#[derive(Clone, Debug, Default)]
pub struct PetState {
    pub loaded: bool,
    pub avatar: i16,
    pub appearance: Option<(i16, i16, i16)>,
    pub head: i16,
    pub body: i16,
    pub leg: i16,
    pub equipment: Vec<Option<ItemEntry>>,
    pub base_hp: i64,
    pub base_mp: i64,
    pub base_damage: i64,
    pub base_defense: i64,
    pub base_critical: i32,
    pub hp: i64,
    pub max_hp: i64,
    pub mp: i64,
    pub max_mp: i64,
    pub damage: i64,
    pub defense: i64,
    pub critical: i8,
    pub name: String,
    pub level_text: String,
    pub power: i64,
    pub potential: i64,
    pub status: i8,
    pub stamina: i16,
    pub max_stamina: i16,
    pub skills: Vec<PetSkillSlot>,
}

impl PetState {
    pub fn sync_parts_from_equipment(&mut self, templates: &HashMap<i16, ItemTemplate>) {
        let equipped_part = |slot: usize| {
            self.equipment
                .get(slot)
                .and_then(Option::as_ref)
                .and_then(|item| templates.get(&item.template_id))
                .map(|template| template.part)
                .filter(|&part| part >= 0)
        };
        // The legacy detail packet sends the portrait ID, which can differ from
        // the real head part. A full appearance update overrides this fallback.
        let (head, body, leg) = match self.avatar {
            297 => (297, 298, 299),
            508 => (508, 509, 510),
            237 => (237, 238, 239),
            550 => (550, 880, 881),
            1476 => (1476, 1477, 1478),
            1479 => (1479, 1480, 1481),
            1482 => (1482, 1483, 1484),
            1422 => (1422, 1423, 1424),
            1485 => (1485, 1486, 1487),
            1457 => (1458, 1459, 1460),
            1362 => (1362, 1363, 1364),
            avatar => {
                let (head, body, leg) = match (avatar, self.power < 1_500_000) {
                    (305, true) => (288, 289, 290),
                    (303, true) => (282, 283, 284),
                    (304, true) => (285, 286, 287),
                    (305, false) => (305, 59, 60),
                    _ => (avatar, 57, 58),
                };
                (
                    head,
                    equipped_part(0).unwrap_or(body),
                    equipped_part(1).unwrap_or(leg),
                )
            }
        };
        self.head = equipped_part(5).unwrap_or(head);
        self.body = body;
        self.leg = leg;
    }
}

#[must_use]
pub fn format_number_vi(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if negative {
        out.push('-');
    }
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Exact port of `WideStats.FormatCompact(long value, string billionSuffix)` (`WideStats.cs:15-23`).
#[must_use]
pub fn format_wide_compact(value: i64, billion_suffix: &str) -> String {
    if value > -100_000_000_000 && value < 100_000_000_000 {
        return format_number_vi(value);
    }
    let sign = if value < 0 { "-" } else { "" };
    let hundredths = value.unsigned_abs() / 10_000_000;
    let whole = format_number_vi((hundredths / 100) as i64);
    let frac = hundredths % 100;
    let suffix = billion_suffix.trim();
    if frac == 0 {
        format!("{sign}{whole} {suffix}")
    } else if frac % 10 == 0 {
        format!("{sign}{whole},{} {suffix}", frac / 10)
    } else {
        format!("{sign}{whole},{frac:02} {suffix}")
    }
}

/// Exact port of `WideStats.BarPixels(double current, double maximum, int width)` (`WideStats.cs:25-32`).
#[must_use]
pub fn bar_pixels(current: f64, maximum: f64, width: i32) -> i32 {
    if maximum <= 0.0 || current <= 0.0 || width <= 0 || current.is_nan() || maximum.is_nan() {
        return 0;
    }
    ((current / maximum).min(1.0) * f64::from(width)) as i32
}

#[must_use]
pub fn format_compact_vi(value: i64) -> String {
    format_wide_compact(value, "Tỉ")
}

#[cfg(test)]
mod regression_tests {
    use super::*;

    #[test]
    fn boss_notification_parse_handles_unicode_case_folding_without_panic() {
        // Turkish dotted İ lowercases to 2 chars (i + combining dot), changing byte offsets.
        let text = "BOSS İİİ Cooler vừa xuất hiện tại Hang băng";
        let parsed = BossNotification::parse(text, &["Hang băng".to_owned()]);
        assert!(parsed.is_some());
        let boss = parsed.unwrap();
        assert_eq!(boss.boss_name, "İİİ Cooler");
        assert_eq!(boss.map_name, "Hang băng");
        assert_eq!(boss.map_id, Some(0));

        // Prefix without "BOSS " and with German sharp S (ẞ) + " khu vực" suffix
        let text2 = "ẞuper Broly vừa xuất hiện tại Đảo Kame khu vực 5";
        let parsed2 = BossNotification::parse(text2, &[]);
        assert!(parsed2.is_some());
        let boss2 = parsed2.unwrap();
        assert_eq!(boss2.boss_name, "ẞuper Broly");
        assert_eq!(boss2.map_name, "Đảo Kame");
    }

    #[test]
    fn map_tile_access_handles_negative_pixels_and_short_arrays() {
        let mut map = MapState {
            tmw: 4,
            tmh: 3,
            tiles: vec![1, 2], // deliberately shorter than tmw * tmh
            types: vec![T_TOP; 12],
            ..Default::default()
        };
        assert_eq!(map.tile_at(-1, 0), 0);
        assert_eq!(map.tile_at(0, -1), 0);
        assert_eq!(map.tile_at(3, 2), 0); // out of tiles.len(), must not panic
        // Negative pixel (-1, 0) must map to tile (-1, 0) -> out-of-bounds sentinel 1000, not tile (0, 0) T_TOP
        assert_eq!(map.tile_type_at_pixel(-1, 0), 1000);
        assert_eq!(map.tile_type_at_pixel(0, 0), T_TOP);
        map.types.truncate(2);
        assert_eq!(map.tile_type_at(3, 2), 0);
    }
}
