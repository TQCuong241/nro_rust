use crate::{ItemTemplateId, MapId, NpcTemplateId};

pub const COOLER_BUNMA_MAP_ID: MapId = MapId(110);
pub const COOLER_BUNMA_NPC_ID: NpcTemplateId = NpcTemplateId(111);
pub const COOLER_BUNMA_SHOP_ID: i16 = 36;
pub const COOLER_BUNMA_SHOP_TAB_ID: i16 = 55;
pub const CAPSULE_2_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1804);
pub const CAPSULE_DETECTOR_2_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1805);
pub const CAPSULE_2_ICON_ID: i16 = 31_725;
pub const CAPSULE_DETECTOR_2_ICON_ID: i16 = 31_726;
pub const CAPSULE_DETECTOR_2_PRICE: i64 = 100_000_000;
pub const CAPSULE_2_DROP_PER_THOUSAND: u32 = 15;
pub const CAPSULE_2_MIN_GOLD: i32 = 1_000;
pub const CAPSULE_2_MAX_GOLD: i32 = 10_000_000;
pub const CAPSULE_2_BUFF_IDS: [i16; 5] = [1150, 1151, 1152, 1153, 1154];
pub const CAPSULE_2_CRYSTALS: [(i16, i16, i32); 3] =
    [(1790, 6, 2_000), (1791, 7, 2_000), (1792, 0, 500)];

#[must_use]
pub const fn is_cold_planet_map(map_id: MapId) -> bool {
    matches!(map_id.0, 105..=110)
}
