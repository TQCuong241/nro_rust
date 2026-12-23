use crate::{DataError, GameCatalog};
use nro_domain::ItemTemplateId;

#[path = "noel_body_frames.rs"]
mod noel_body_frames;

pub const GIFT_BOX: i16 = 648;
pub const FIRST_COSTUME: i16 = 1833;
pub const COSTUME_NAMES: [&str; 7] = [
    "Cải trang Viêm Trụ Rengoku",
    "Cải trang Trùng Trụ Shinobu",
    "Cải trang Hà Trụ Muichiro",
    "Cải trang Thủy Trụ Giyu",
    "Cải trang Âm Trụ Tengen",
    "Cải trang Nham Trụ Gyomei",
    "Cải trang Phong Trụ Sanemi",
];
pub const LAST_COSTUME: i16 = FIRST_COSTUME + COSTUME_NAMES.len() as i16 - 1;
pub const COSTUME_CHANCE: u64 = 10;
pub const GIFT_BOX_COSTUME_CHANCE: u64 = 50;
pub const GIFT_BOX_GOLD_BARS: i64 = 10;
pub const CANDY_BOX_EVENT_POINTS: u32 = 10;
pub const CAPSULE: i16 = 1826;
pub const CANDY_BOX: i16 = 1827;
pub const CARD: i16 = 1828;
pub const CHEST: i16 = 1829;
pub const BAG: i16 = 1830;
pub const EMPTY_BAG: i16 = 1831;
pub const ARMOR: i16 = 1832;
pub const FIRST: i16 = 925;
pub const CANDY: i16 = 1464;
pub const NOEL_CHICHI_SHOP_ID: i16 = 901;
pub const NOEL_SANTA_SHOP_ID: i16 = 902;
pub const NOEL_POINTS_SHOP_ID: i16 = 903;

pub(crate) fn register(c: &mut GameCatalog) -> Result<(), DataError> {
    let Some(base) = c.items.get(&ItemTemplateId(380)).cloned() else {
        return Ok(());
    };
    if !c.items.contains_key(&ItemTemplateId(FIRST)) {
        return Ok(());
    }
    for (id, icon, name, desc) in [
        (
            CAPSULE,
            31728,
            "Capsule Ngọc Rồng Băng",
            "Mở để nhận đủ 7 viên từ 1 đến 7 sao.",
        ),
        (
            CANDY_BOX,
            31729,
            "Hộp Kẹo Giáng Sinh",
            "Hộp Kẹo Đặc Biệt: Đổi tại Bà Hạt Mít nhận +10 điểm Hộp Kẹo và 1 Hộp Quà Giáng Sinh (mở ra 10 Thỏi Vàng + 50% Trụ Cột).",
        ),
        (
            CARD,
            31730,
            "Thiệp Giáng Sinh",
            "Gửi lời chúc tại Chi Chi để tích điểm.",
        ),
        (
            CHEST,
            31731,
            "Hòm Noel 2026",
            "Mở nhận 10% Trụ Cột (30% SĐ/HP/KI + 5 dòng), 10% Pico Noel, 80% đồ ăn buff Noel.",
        ),
        (
            BAG,
            7396,
            "Túi Quà Noel",
            "Mở để nhận quà và 1 điểm xếp hạng Túi Quà.",
        ),
        (
            EMPTY_BAG,
            10853,
            "Túi Đựng Quà",
            "Hạ Tuần Lộc hoặc Gôku Santa để đổi một túi lấy 1–3 thỏi vàng.",
        ),
    ] {
        let mut t = base.clone();
        t.id = ItemTemplateId(id);
        t.name = name.into();
        t.description = desc.into();
        t.icon_id = icon;
        t.item_type = 27;
        t.is_up_to_up = true;
        t.gold = 0;
        t.gems = 0;
        t.power_required = 0;
        if c.items.get(&t.id).is_some_and(|old| old.name != t.name) {
            return Err(DataError::DuplicateId {
                kind: "Noel item",
                id: id.to_string(),
            });
        }
        c.items.insert(t.id, t);
    }
    for id in (925..=931).chain([1170, 1462, 1464, 1166, 1167, 1168, 1169, 1690, 1559, 1634]) {
        if let Some(t) = c.items.get_mut(&ItemTemplateId(id)) {
            t.is_up_to_up = true;
        }
    }
    if let Some(mut armor) = c.items.get(&ItemTemplateId(1802)).cloned() {
        armor.id = ItemTemplateId(ARMOR);
        armor.name = "Giáp tập luyện cấp 6".into();
        armor.description =
            "Giảm 40% sức đánh khi mặc. Cởi ra tăng 60% sức đánh trong thời gian đã tích.".into();
        if c.items
            .get(&armor.id)
            .is_some_and(|old| old.name != armor.name)
        {
            return Err(DataError::DuplicateId {
                kind: "Noel armor",
                id: ARMOR.to_string(),
            });
        }
        c.items.insert(armor.id, armor);
    }
    if let Some(snow) = c.mobs.get_mut(&nro_domain::MobTemplateId(110)) {
        snow.name = "Người Tuyết Băng Giá".into();
    }
    let chi = nro_domain::NpcTemplateId(79);
    if let Some(t) = c
        .npcs
        .get_mut(&chi)
        .filter(|t| t.name.trim().is_empty() || t.name == "Chi Chi")
    {
        t.name = "Chi Chi".into();
        t.head = 1350;
        t.body = 1351;
        t.leg = 1352;
        t.avatar = 12173;
        if let Some(map) = c.maps.get_mut(&nro_domain::MapId(5))
            && !map.npc_ids.contains(&chi)
        {
            map.npc_ids.push(chi);
            map.npc_spawns.push(crate::NpcSpawn {
                template_id: chi,
                position: nro_domain::Position { x: 768, y: 504 },
            });
        }
    }
    for (id, desc) in [
        (
            GIFT_BOX,
            "Hộp quà đặc biệt từ Hộp Kẹo: Mở chắc chắn nhận 10 Thỏi Vàng + 50% Trụ Cột (30% SĐ/HP/KI + 5 dòng), 15% Goku Noel, 10% Bông tuyết, 25% đồ ăn buff Noel.",
        ),
        (1166, "Tăng +10% HP trong 20 phút (dùng trong sự kiện Noel)."),
        (1167, "Tăng +10% Giáp trong 20 phút (dùng trong sự kiện Noel)."),
        (1168, "Tăng +10% Sức đánh trong 20 phút (dùng trong sự kiện Noel)."),
        (1169, "Tăng +5% Chí mạng trong 20 phút (dùng trong sự kiện Noel)."),
        (
            1115,
            "Trong 60 phút tăng gấp đôi tỷ lệ rơi Ngọc Rồng Băng khi đánh quái (0,5% -> 1%).",
        ),
        (
            1170,
            "Dùng cùng 99 Kẹo Giáng Sinh và 3 Dây kim tuyến tại Bà Hạt Mít để gói Hộp Kẹo.",
        ),
        (
            1462,
            "Dùng 3 dây cùng 99 Kẹo Giáng Sinh và 1 Gói quà tại Bà Hạt Mít để gói Hộp Kẹo.",
        ),
        (
            1467,
            "Vật phẩm đeo lưng Noel (nhận từ Ước Noel tại Bà Hạt Mít).",
        ),
        (
            1536,
            "Mở để chọn 1 món trang bị Thần Linh có Set Kích Hoạt theo hành tinh.",
        ),
    ] {
        if let Some(item) = c.items.get_mut(&ItemTemplateId(id)) {
            item.description = desc.into();
        }
    }
    register_costumes(c)?;
    register_noel_shops(c);
    for (name, frames) in [("set_eff_9_0", 2), ("set_eff_9_1", 6)] {
        c.image_frame_counts.insert(name.into(), frames);
    }
    Ok(())
}

fn register_costumes(c: &mut GameCatalog) -> Result<(), DataError> {
    for (index, &name) in COSTUME_NAMES.iter().enumerate() {
        let id = ItemTemplateId(FIRST_COSTUME + index as i16);
        let head = 2361 + 3 * index as i16;
        if c.items.get(&id).is_some_and(|old| old.name != name) {
            return Err(DataError::DuplicateId {
                kind: "Noel costume",
                id: id.0.to_string(),
            });
        }
        c.items.insert(id, crate::ItemTemplate {
            id,
            name: name.into(),
            item_type: 5,
            gender: 3,
            description: "Cải trang Trụ Cột từ Hộp Quà Giáng Sinh hoặc Hòm Noel 2026.".into(),
            level: 1,
            power_required: 0,
            icon_id: 31740 + index as i16 * 34,
            part: -1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head,
            body: head + 1,
            leg: head + 2,
        });
        if c.parts.is_empty() {
            continue;
        }
        // These match the fallback frames in data/update_data/part.
        let body = noel_body_frames::FRAMES[index].iter()
            .map(|(icon, x, y)| format!("[{icon},{x},{y}]"))
            .collect::<Vec<_>>().join(",");
        for (part_type, frames) in [
            (0, ["[2955,0,0]"; 3].join(",")),
            (1, body),
            (2, ["[2955,0,0]"; 14].join(",")),
        ] {
            let id = i32::from(head) + part_type;
            let part = crate::PartTemplate { id, part_type, data: format!("[{frames}]") };
            if c.parts.get(&id).is_some_and(|old| old != &part) {
                return Err(DataError::DuplicateId {
                    kind: "Noel costume part",
                    id: id.to_string(),
                });
            }
            c.parts.insert(id, part);
        }
    }
    Ok(())
}

fn push_noel_offer(
    c: &GameCatalog,
    offers: &mut Vec<crate::ShopOfferTemplate>,
    item_id: i16,
    icon_item_id: i16,
    cost: i64,
    options: Vec<crate::ShopItemOption>,
) {
    let tid = ItemTemplateId(item_id);
    let iid = ItemTemplateId(icon_item_id);
    if !c.items.contains_key(&tid) {
        return;
    }
    if icon_item_id != 0 && !c.items.contains_key(&iid) {
        return;
    }
    offers.push(crate::ShopOfferTemplate {
        item_id: tid,
        icon_item_id: iid,
        currency_type: 0,
        cost,
        is_new: true,
        is_sell: true,
        options,
    });
}

fn register_noel_shops(c: &mut GameCatalog) {
    // 1. Chi Chi (NPC 79) — Cửa hàng Giáng Sinh + Nguyên liệu (giao diện Shop kiểu Santa)
    let mut main_offers = Vec::new();
    push_noel_offer(c, &mut main_offers, CHEST, 457, 1, Vec::new());
    push_noel_offer(c, &mut main_offers, 1765, 77, 1, Vec::new());
    push_noel_offer(c, &mut main_offers, 1531, 457, 10, Vec::new());
    let mut mat_offers = Vec::new();
    push_noel_offer(c, &mut mat_offers, 1170, 76, 50_000, Vec::new());
    push_noel_offer(c, &mut mat_offers, 1462, 76, 10_000, Vec::new());
    let mut chichi_tabs = Vec::new();
    if !main_offers.is_empty() {
        chichi_tabs.push(crate::ShopTabTemplate {
            id: 9010,
            name: "Cửa<>hàng".into(),
            index: 0,
            offers: main_offers,
        });
    }
    if !mat_offers.is_empty() {
        chichi_tabs.push(crate::ShopTabTemplate {
            id: 9011,
            name: "Nguyên<>liệu".into(),
            index: 1,
            offers: mat_offers,
        });
    }
    if !chichi_tabs.is_empty() {
        c.shops.insert(
            NOEL_CHICHI_SHOP_ID,
            crate::ShopTemplate {
                id: NOEL_CHICHI_SHOP_ID,
                npc_id: nro_domain::NpcTemplateId(79),
                tag_name: "NOEL_CHICHI".into(),
                shop_type: 3,
                tabs: chichi_tabs,
            },
        );
    }

    // 2. Santa (NPC 39) — Cửa hàng Noel (Túi đựng quà + Máy dò Ngọc rồng sự kiện)
    let mut santa_offers = Vec::new();
    push_noel_offer(c, &mut santa_offers, EMPTY_BAG, 76, 100_000, Vec::new());
    push_noel_offer(c, &mut santa_offers, 1115, 457, 1, Vec::new());
    if !santa_offers.is_empty() {
        c.shops.insert(
            NOEL_SANTA_SHOP_ID,
            crate::ShopTemplate {
                id: NOEL_SANTA_SHOP_ID,
                npc_id: nro_domain::NpcTemplateId(39),
                tag_name: "NOEL_SANTA".into(),
                shop_type: 3,
                tabs: vec![crate::ShopTabTemplate {
                    id: 9020,
                    name: "Noel<>2026".into(),
                    index: 0,
                    offers: santa_offers,
                }],
            },
        );
    }

    // 3. Quy Lão (NPC 13) — Cửa hàng Đổi điểm săn boss Noel
    let mut points_offers = Vec::new();
    let badge = if c.items.contains_key(&ItemTemplateId(745)) { 745 } else { 0 };
    push_noel_offer(c, &mut points_offers, BAG, badge, 5, Vec::new());
    push_noel_offer(c, &mut points_offers, CHEST, badge, 20, Vec::new());
    push_noel_offer(
        c,
        &mut points_offers,
        746,
        badge,
        50,
        vec![crate::ShopItemOption {
            option_id: 93,
            param: 7,
        }],
    );
    push_noel_offer(c, &mut points_offers, 745, badge, 500, Vec::new());
    if !points_offers.is_empty() {
        c.shops.insert(
            NOEL_POINTS_SHOP_ID,
            crate::ShopTemplate {
                id: NOEL_POINTS_SHOP_ID,
                npc_id: nro_domain::NpcTemplateId(13),
                tag_name: "NOEL_POINTS".into(),
                shop_type: 3,
                tabs: vec![crate::ShopTabTemplate {
                    id: 9030,
                    name: "Điểm<>Noel".into(),
                    index: 0,
                    offers: points_offers,
                }],
            },
        );
    }
}

pub const SNOW_MAPS: [i16; 7] = [6, 18, 19, 20, 29, 33, 37];
pub fn snow_spawn(map: &crate::MapTemplate) -> Option<crate::MobSpawn> {
    if !SNOW_MAPS.contains(&map.id.0) || map.mob_spawns.len() >= 127 {
        return None;
    }
    let base = map.mob_spawns.get(map.mob_spawns.len() / 2)?;
    let mut position = base.position;
    position.x = position.x.saturating_add(24);
    Some(crate::MobSpawn {
        template_id: nro_domain::MobTemplateId(110),
        level: base.level,
        max_hp: base.max_hp.saturating_mul(5).max(5000),
        position,
    })
}
