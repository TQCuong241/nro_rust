use crate::{
    DataError, FlagBagTemplate, GameCatalog, ItemOptionTemplate, ItemTemplate, PartTemplate,
};
use nro_domain::van_hon_phien::{
    BANNER_TEMPLATE_ID, COSTUME_TEMPLATE_ID, NHAN_HOANG_CO_FLAG_BAG_ID, NHAN_HOANG_CO_FRAME_COUNT,
    NHAN_HOANG_CO_FRAME_FIRST_ICON_ID, NHAN_HOANG_CO_ICON_ID, NHAN_HOANG_CO_TEMPLATE_ID,
    PROGRESS_OPTION_ID, VUONG_LAM_VIP_BODY_FIRST_ICON_ID, VUONG_LAM_VIP_BODY_PART_ID,
    VUONG_LAM_VIP_COSTUME_TEMPLATE_ID, VUONG_LAM_VIP_HEAD_PART_ID, VUONG_LAM_VIP_ICON_ID,
    VUONG_LAM_VIP_LEG_PART_ID,
};

pub(super) const PROGRESS_OPTION_NAME: &str = "Tích hồn: #/10000 lính (CT Vương Lâm)";

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    if catalog
        .item_options
        .iter()
        .any(|option| option.id == PROGRESS_OPTION_ID && option.name != PROGRESS_OPTION_NAME)
    {
        return Err(DataError::InvalidTemplate {
            kind: "item option",
            reason: "Vạn Hồn Phiên progress option ID is already assigned to another option",
        });
    }
    for id in 0..=PROGRESS_OPTION_ID {
        if catalog.item_options.iter().any(|option| option.id == id) {
            continue;
        }
        let is_progress = id == PROGRESS_OPTION_ID;
        catalog.item_options.push(ItemOptionTemplate {
            id,
            name: if is_progress {
                PROGRESS_OPTION_NAME.to_owned()
            } else {
                String::new()
            },
            option_type: if is_progress { 10 } else { 0 },
        });
    }
    catalog.item_options.sort_by_key(|option| option.id);

    register_nhan_hoang_co_and_vuong_lam_vip(catalog);
    Ok(())
}

fn register_nhan_hoang_co_and_vuong_lam_vip(catalog: &mut GameCatalog) {
    let icon_data = (0..NHAN_HOANG_CO_FRAME_COUNT)
        .map(|offset| (NHAN_HOANG_CO_FRAME_FIRST_ICON_ID + offset).to_string())
        .collect::<Vec<_>>()
        .join(",");
    catalog.flag_bags.insert(
        i32::from(NHAN_HOANG_CO_FLAG_BAG_ID),
        FlagBagTemplate {
            id: i32::from(NHAN_HOANG_CO_FLAG_BAG_ID),
            icon_data,
            name: "Nhân Hoàng Cờ".to_owned(),
            gold: -1,
            gem: -1,
            icon_id: i32::from(NHAN_HOANG_CO_ICON_ID),
        },
    );

    if let Some(base_banner) = catalog.items.get(&BANNER_TEMPLATE_ID).cloned() {
        let mut item = base_banner;
        item.id = NHAN_HOANG_CO_TEMPLATE_ID;
        item.name = "Nhân Hoàng Cờ".to_owned();
        item.icon_id = NHAN_HOANG_CO_ICON_ID;
        item.part = NHAN_HOANG_CO_FLAG_BAG_ID;
        item.description = concat!(
            "Tiến hóa từ Vạn Hồn Phiên sau khi tích đủ 10.000 lính.",
            "\nTrang bị cùng Cải trang Vương Lâm: +55% HP, KI, sức đánh; +40% sát thương chí mạng; +15% chí mạng, hút HP và hút KI.",
            "\nKhi đệ tử mặc Cải trang Lý Mộ Uyển: biến hóa thành Cải trang Vương Lâm VIP!"
        )
        .to_owned();
        catalog.items.insert(NHAN_HOANG_CO_TEMPLATE_ID, item);
    }

    if let Some(base_costume) = catalog.items.get(&COSTUME_TEMPLATE_ID).cloned() {
        let mut vip = base_costume;
        vip.id = VUONG_LAM_VIP_COSTUME_TEMPLATE_ID;
        vip.name = "Cải trang Vương Lâm VIP".to_owned();
        vip.icon_id = VUONG_LAM_VIP_ICON_ID;
        vip.head = VUONG_LAM_VIP_HEAD_PART_ID;
        vip.body = VUONG_LAM_VIP_BODY_PART_ID;
        vip.leg = VUONG_LAM_VIP_LEG_PART_ID;
        vip.description = "Hình thái tối thượng của Vương Lâm khi kích hoạt Nhân Hoàng Cờ cùng đệ tử mặc Lý Mộ Uyển."
            .to_owned();
        catalog.items.insert(VUONG_LAM_VIP_COSTUME_TEMPLATE_ID, vip);
    } else if !catalog.items.is_empty() {
        catalog.items.insert(
            VUONG_LAM_VIP_COSTUME_TEMPLATE_ID,
            ItemTemplate {
                id: VUONG_LAM_VIP_COSTUME_TEMPLATE_ID,
                name: "Cải trang Vương Lâm VIP".to_owned(),
                item_type: 5,
                gender: 3,
                description: "Hình thái tối thượng của Vương Lâm khi kích hoạt Nhân Hoàng Cờ cùng đệ tử mặc Lý Mộ Uyển."
                    .to_owned(),
                level: 1,
                power_required: 0,
                icon_id: VUONG_LAM_VIP_ICON_ID,
                part: -1,
                is_up_to_up: false,
                gold: 0,
                gems: 0,
                head: VUONG_LAM_VIP_HEAD_PART_ID,
                body: VUONG_LAM_VIP_BODY_PART_ID,
                leg: VUONG_LAM_VIP_LEG_PART_ID,
            },
        );
    }

    if !catalog.parts.is_empty() {
        let empty = 2955_i16;
        let head_data = format!("[[{empty},0,0],[{empty},0,0],[{empty},0,0]]");
        let f = VUONG_LAM_VIP_BODY_FIRST_ICON_ID;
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
            i32::from(VUONG_LAM_VIP_HEAD_PART_ID),
            PartTemplate {
                id: i32::from(VUONG_LAM_VIP_HEAD_PART_ID),
                part_type: 0,
                data: head_data,
            },
        );
        catalog.parts.insert(
            i32::from(VUONG_LAM_VIP_BODY_PART_ID),
            PartTemplate {
                id: i32::from(VUONG_LAM_VIP_BODY_PART_ID),
                part_type: 1,
                data: body_data,
            },
        );
        catalog.parts.insert(
            i32::from(VUONG_LAM_VIP_LEG_PART_ID),
            PartTemplate {
                id: i32::from(VUONG_LAM_VIP_LEG_PART_ID),
                part_type: 2,
                data: leg_data,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn van_hon_phien_progress_option_is_dense_and_idempotent() {
        let mut catalog = GameCatalog::default();
        crate::beerus_set::register(&mut catalog).unwrap();
        register(&mut catalog).unwrap();
        let options = catalog.item_options.clone();
        register(&mut catalog).unwrap();
        assert_eq!(catalog.item_options, options);
        assert_eq!(options.len(), usize::try_from(PROGRESS_OPTION_ID + 1).unwrap());
        assert_eq!(
            options[usize::try_from(PROGRESS_OPTION_ID).unwrap()].name,
            PROGRESS_OPTION_NAME
        );
        assert_eq!(
            options[usize::try_from(PROGRESS_OPTION_ID).unwrap()].option_type,
            10
        );
    }
}
