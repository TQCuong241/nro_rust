use crate::{DataError, GameCatalog, ItemTemplate, PartTemplate};
use nro_domain::ItemTemplateId;

const ADMIN_EGG_ID: ItemTemplateId = ItemTemplateId(2026);
pub const BROLY_CHIBI_COSTUME_ID: ItemTemplateId = ItemTemplateId(1824);
pub const BROLY_CHIBI_ICON_ID: i16 = 22_876;
pub const BROLY_CHIBI_HEAD_PART_ID: i16 = 2355;
pub const BROLY_CHIBI_BODY_PART_ID: i16 = 2356;
pub const BROLY_CHIBI_LEG_PART_ID: i16 = 2357;
pub const BROLY_CHIBI_BODY_FIRST_ICON_ID: i16 = 22_877;
pub const DARK_GOGETA_COSTUME_ID: ItemTemplateId = ItemTemplateId(1825);
pub const DARK_GOGETA_ICON_ID: i16 = 23_063;
pub const DARK_GOGETA_HEAD_PART_ID: i16 = 2358;
pub const DARK_GOGETA_BODY_PART_ID: i16 = 2359;
pub const DARK_GOGETA_LEG_PART_ID: i16 = 2360;
pub const DARK_GOGETA_BODY_FIRST_ICON_ID: i16 = 23_064;

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    register_broly_chibi(catalog);
    register_dark_gogeta(catalog);

    if let Some(existing) = catalog.items.get(&ADMIN_EGG_ID) {
        if existing.item_type != 27 || !existing.name.to_lowercase().contains("admin") {
            return Err(DataError::InvalidTemplate {
                kind: "item",
                reason: "Admin egg item ID is already assigned to another item",
            });
        }
        return Ok(());
    }
    let Some(mut egg) = catalog.items.get(&ItemTemplateId(568)).cloned() else {
        return Ok(());
    };
    egg.id = ADMIN_EGG_ID;
    egg.name = "Trứng Admin".to_owned();
    egg.description = "Dùng khi đệ tử Ma Bư đạt 60 tỷ sức mạnh để đổi thành đệ tử Admin. Nếu đã có đệ tử Admin, cần xác nhận trước khi đổi sang đệ tử Admin mới.".to_owned();
    egg.power_required = 0;
    egg.is_up_to_up = true;
    egg.gold = 0;
    egg.gems = 0;
    catalog.items.insert(egg.id, egg);
    Ok(())
}

fn register_broly_chibi(catalog: &mut GameCatalog) {
    if catalog.items.is_empty() {
        return;
    }
    catalog.items.entry(BROLY_CHIBI_COSTUME_ID).or_insert_with(|| ItemTemplate {
        id: BROLY_CHIBI_COSTUME_ID,
        name: "Cải trang Broly Chibi".to_owned(),
        item_type: 5,
        gender: 3,
        description: "Cải trang Broly Chibi nhỏ gọn dành cho đệ tử Admin và chiến binh."
            .to_owned(),
        level: 1,
        power_required: 0,
        icon_id: BROLY_CHIBI_ICON_ID,
        part: -1,
        is_up_to_up: false,
        gold: 0,
        gems: 0,
        head: BROLY_CHIBI_HEAD_PART_ID,
        body: BROLY_CHIBI_BODY_PART_ID,
        leg: BROLY_CHIBI_LEG_PART_ID,
    });
    catalog
        .head_avatars
        .insert(i32::from(BROLY_CHIBI_HEAD_PART_ID), i32::from(BROLY_CHIBI_ICON_ID));
    if !catalog.parts.is_empty() {
        let empty = 2955_i16;
        let f = BROLY_CHIBI_BODY_FIRST_ICON_ID;
        let head_data = format!("[[{empty},0,0],[{empty},0,0],[{empty},0,0]]");
        let body_frames: [(i16, i8, i8); 17] = [
            (f, -13, -17),
            (f + 1, -9, -26),
            (f + 2, -10, -26),
            (f + 3, -7, -27),
            (f + 4, -11, -25),
            (f + 5, -9, -25),
            (f + 6, -10, -26),
            (f + 7, -7, -17),
            (f + 8, -3, -13),
            (f + 9, -11, -11),
            (f + 10, -11, -23),
            (f + 11, -6, -23),
            (f + 12, -8, -16),
            (f + 13, -6, -26),
            (f + 14, -10, -24),
            (f + 15, -8, -23),
            (empty, 0, 0),
        ];
        let body_data = format!(
            "[{}]",
            body_frames
                .iter()
                .map(|(icon, dx, dy)| format!("[{icon},{dx},{dy}]"))
                .collect::<Vec<_>>()
                .join(",")
        );
        let leg_data = format!(
            "[{}]",
            std::iter::repeat_n(format!("[{empty},0,0]"), 14)
                .collect::<Vec<_>>()
                .join(",")
        );
        catalog.parts.insert(
            i32::from(BROLY_CHIBI_HEAD_PART_ID),
            PartTemplate {
                id: i32::from(BROLY_CHIBI_HEAD_PART_ID),
                part_type: 0,
                data: head_data,
            },
        );
        catalog.parts.insert(
            i32::from(BROLY_CHIBI_BODY_PART_ID),
            PartTemplate {
                id: i32::from(BROLY_CHIBI_BODY_PART_ID),
                part_type: 1,
                data: body_data,
            },
        );
        catalog.parts.insert(
            i32::from(BROLY_CHIBI_LEG_PART_ID),
            PartTemplate {
                id: i32::from(BROLY_CHIBI_LEG_PART_ID),
                part_type: 2,
                data: leg_data,
            },
        );
    }
}

fn register_dark_gogeta(catalog: &mut GameCatalog) {
    if catalog.items.is_empty() {
        return;
    }
    catalog
        .items
        .entry(DARK_GOGETA_COSTUME_ID)
        .or_insert_with(|| ItemTemplate {
            id: DARK_GOGETA_COSTUME_ID,
            name: "Cải trang Hợp Thể Đen Đỏ".to_owned(),
            item_type: 5,
            gender: 3,
            description: "Hình thái Hợp Thể Gogeta Hắc Ám (kích hoạt khi hợp thể cùng Đệ tử Admin)."
                .to_owned(),
            level: 1,
            power_required: 0,
            icon_id: DARK_GOGETA_ICON_ID,
            part: -1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head: DARK_GOGETA_HEAD_PART_ID,
            body: DARK_GOGETA_BODY_PART_ID,
            leg: DARK_GOGETA_LEG_PART_ID,
        });
    catalog.head_avatars.insert(
        i32::from(DARK_GOGETA_HEAD_PART_ID),
        i32::from(DARK_GOGETA_ICON_ID),
    );
    if !catalog.parts.is_empty() {
        let empty = 2955_i16;
        let f = DARK_GOGETA_BODY_FIRST_ICON_ID;
        let head_data = format!("[[{empty},0,0],[{empty},0,0],[{empty},0,0]]");
        let body_frames: [(i16, i8, i8); 17] = [
            (f, -17, -28),
            (f + 1, -13, -37),
            (f + 2, -14, -37),
            (f + 3, -11, -38),
            (f + 4, -15, -36),
            (f + 5, -13, -36),
            (f + 6, -14, -37),
            (f + 7, -11, -28),
            (f + 8, -7, -24),
            (f + 9, -15, -22),
            (f + 10, -15, -34),
            (f + 11, -10, -34),
            (f + 12, -12, -27),
            (f + 13, -10, -37),
            (f + 14, -14, -35),
            (f + 15, -12, -34),
            (empty, 0, 0),
        ];
        let body_data = format!(
            "[{}]",
            body_frames
                .iter()
                .map(|(icon, dx, dy)| format!("[{icon},{dx},{dy}]"))
                .collect::<Vec<_>>()
                .join(",")
        );
        let leg_data = format!(
            "[{}]",
            std::iter::repeat_n(format!("[{empty},0,0]"), 14)
                .collect::<Vec<_>>()
                .join(",")
        );
        catalog.parts.insert(
            i32::from(DARK_GOGETA_HEAD_PART_ID),
            PartTemplate {
                id: i32::from(DARK_GOGETA_HEAD_PART_ID),
                part_type: 0,
                data: head_data,
            },
        );
        catalog.parts.insert(
            i32::from(DARK_GOGETA_BODY_PART_ID),
            PartTemplate {
                id: i32::from(DARK_GOGETA_BODY_PART_ID),
                part_type: 1,
                data: body_data,
            },
        );
        catalog.parts.insert(
            i32::from(DARK_GOGETA_LEG_PART_ID),
            PartTemplate {
                id: i32::from(DARK_GOGETA_LEG_PART_ID),
                part_type: 2,
                data: leg_data,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn catalog() -> GameCatalog {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        GameCatalog::from_nosql_dir(&data).unwrap()
    }

    #[test]
    fn admin_egg_is_registered_with_a_real_icon_and_usage_requirements() {
        let catalog = catalog();
        let egg = &catalog.items[&ADMIN_EGG_ID];
        assert_eq!(egg.name, "Trứng Admin");
        assert_eq!(egg.item_type, 27);
        assert_eq!(egg.gender, 3);
        assert_eq!(egg.icon_id, catalog.items[&ItemTemplateId(568)].icon_id);
        assert_eq!(egg.power_required, 0);
        assert!(egg.is_up_to_up);
        assert!(egg.description.contains("60 tỷ"));
        assert!(egg.description.contains("xác nhận"));
    }

    #[test]
    fn admin_egg_registration_is_idempotent_and_preserves_custom_catalog_data() {
        let mut catalog = catalog();
        catalog.items.remove(&ADMIN_EGG_ID);
        register(&mut catalog).unwrap();
        catalog.items.get_mut(&ADMIN_EGG_ID).unwrap().description = "Custom admin egg".to_owned();
        let before = catalog.items.clone();
        register(&mut catalog).unwrap();
        assert_eq!(catalog.items, before);
    }

    #[test]
    fn admin_egg_registration_rejects_an_item_id_collision_without_overwriting_it() {
        let mut catalog = catalog();
        catalog.items.get_mut(&ADMIN_EGG_ID).unwrap().name = "Another item".to_owned();
        let before = catalog.items.clone();
        assert!(register(&mut catalog).is_err());
        assert_eq!(catalog.items, before);
    }

    #[test]
    fn admin_egg_registration_leaves_minimal_catalogs_without_a_base_egg_unchanged() {
        let mut catalog = GameCatalog::default();
        register(&mut catalog).unwrap();
        assert!(catalog.items.is_empty());
    }
}
