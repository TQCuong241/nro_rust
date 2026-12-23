use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ItemOptionValue, ItemTemplate};

    fn item(template_id: i16, option_id: u16, param: u16) -> ItemEntry {
        ItemEntry {
            template_id,
            quantity: 1,
            options: vec![ItemOptionValue { option_id, param }],
            ..Default::default()
        }
    }

    #[test]
    fn inventory_menu_uses_the_selected_container_and_template_type() {
        use InventoryAction::*;
        assert_eq!(
            inventory_actions(
                ItemContainer::Bag,
                ActivePanel::Inventory,
                false,
                true,
                false
            ),
            [Use, Drop],
        );
        assert_eq!(
            inventory_actions(
                ItemContainer::Bag,
                ActivePanel::Inventory,
                true,
                false,
                false
            ),
            [Equip, Drop],
        );
        assert_eq!(
            inventory_actions(
                ItemContainer::Bag,
                ActivePanel::Inventory,
                true,
                true,
                false
            ),
            [Equip, EquipPet, Drop],
        );
        assert_eq!(
            inventory_actions(
                ItemContainer::Equipment,
                ActivePanel::Inventory,
                true,
                true,
                false
            ),
            [TakeOff, Drop],
        );
        assert_eq!(
            inventory_actions(
                ItemContainer::Equipment,
                ActivePanel::Box,
                true,
                true,
                false
            ),
            [StoreEquipment],
        );
        assert_eq!(
            inventory_actions(ItemContainer::Bag, ActivePanel::Shop, true, true, false),
            [Equip, EquipPet, Sell],
        );
    }

    #[test]
    fn inventory_actions_encode_transfer_and_confirmation_requests() {
        use InventoryAction::*;
        for (action, container, command, payload) in [
            (Equip, ItemContainer::Bag, -40, vec![4, 37]),
            (EquipPet, ItemContainer::Bag, -40, vec![6, 37]),
            (TakeOff, ItemContainer::Equipment, -40, vec![5, 37]),
            (Use, ItemContainer::Bag, -43, vec![0, 1, 37]),
            (Drop, ItemContainer::Bag, -43, vec![1, 1, 37]),
            (Drop, ItemContainer::Equipment, -43, vec![1, 0, 37]),
        ] {
            let packet = action.packet(container, 37).unwrap();
            assert_eq!(packet.command, command);
            assert_eq!(packet.payload, payload);
        }
        assert!(Drop.packet(ItemContainer::Bag, 128).is_none());
    }

    #[test]
    fn set_bonus_option_lines_dim_until_required_piece_threshold_is_equipped() {
        let beerus_piece = || ItemEntry {
            template_id: 273,
            quantity: 1,
            options: vec![
                ItemOptionValue { option_id: 273, param: 0 },
                ItemOptionValue { option_id: 274, param: 0 },
                ItemOptionValue { option_id: 275, param: 0 },
                ItemOptionValue { option_id: 276, param: 0 },
            ],
            ..Default::default()
        };
        let gohan_piece = || ItemEntry {
            template_id: 237,
            quantity: 1,
            options: vec![
                ItemOptionValue { option_id: 233, param: 0 },
                ItemOptionValue { option_id: 234, param: 0 },
            ],
            ..Default::default()
        };

        let line2 = "$[2] Tăng 20% sức đánh và sát thương chí mạng";
        let line4 = "$[4] Tăng 35% sức đánh và sát thương chí mạng";
        let line5 = "$[5] Tăng 60% sức đánh và sát thương chí mạng";
        let gohan5 = "$(5 món +500% may mắn +250% vàng rơi từ quái)";

        // Wearing 2 Beerus + 3 Gohan:
        // - Beerus $[2] is ACTIVE (not gray), $[4] and $[5] are INACTIVE (gray)
        // - Set header (273) is never dimmed
        // - Gohan $(5 món) is INACTIVE (3 < 5 -> gray)
        let mut equip = vec![
            Some(gohan_piece()),
            Some(beerus_piece()),
            Some(gohan_piece()),
            Some(beerus_piece()),
            Some(gohan_piece()),
        ];
        assert!(!is_inactive_set_bonus_option(&equip, 273, "Set Thần hủy diệt Beerus"));
        assert!(!is_inactive_set_bonus_option(&equip, 274, line2));
        assert!(is_inactive_set_bonus_option(&equip, 275, line4));
        assert!(is_inactive_set_bonus_option(&equip, 276, line5));
        assert!(is_inactive_set_bonus_option(&equip, 234, gohan5));

        // Wearing 4 Beerus: $[2] and $[4] ACTIVE, $[5] INACTIVE (gray)
        equip[0] = Some(beerus_piece());
        equip[2] = Some(beerus_piece());
        assert!(!is_inactive_set_bonus_option(&equip, 274, line2));
        assert!(!is_inactive_set_bonus_option(&equip, 275, line4));
        assert!(is_inactive_set_bonus_option(&equip, 276, line5));

        // Wearing 5 Beerus: all 3 lines ACTIVE
        equip[4] = Some(beerus_piece());
        assert!(!is_inactive_set_bonus_option(&equip, 274, line2));
        assert!(!is_inactive_set_bonus_option(&equip, 275, line4));
        assert!(!is_inactive_set_bonus_option(&equip, 276, line5));
    }

    #[test]
    fn comparison_normalizes_both_hp_and_ki_options_without_mutating_items() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.item_templates.insert(
            1,
            ItemTemplate {
                item_type: 1,
                ..Default::default()
            },
        );
        state.item_templates.insert(
            2,
            ItemTemplate {
                item_type: 1,
                ..Default::default()
            },
        );
        for option_id in [22, 23] {
            state.player.equipment = vec![Some(item(1, option_id, 2))];
            let candidate = item(2, option_id, 1);
            assert_eq!(compare(&state, &candidate), Some(-1000));
            assert_eq!(candidate.options[0].param, 1);
            assert_eq!(
                state.player.equipment[0].as_ref().unwrap().options[0].param,
                2
            );
            let equivalent = item(2, if option_id == 22 { 6 } else { 7 }, 2500);
            assert_eq!(compare(&state, &equivalent), Some(500));
        }
    }

    #[test]
    fn comparison_ignores_unrelated_equipment_and_handles_missing_data() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let candidate = item(2, 0, 15);
        assert_eq!(compare(&state, &candidate), None);
        state.item_templates.insert(
            2,
            ItemTemplate {
                item_type: 0,
                ..Default::default()
            },
        );
        assert_eq!(compare(&state, &candidate), Some(15));
        state.item_templates.insert(
            1,
            ItemTemplate {
                item_type: 1,
                ..Default::default()
            },
        );
        state.player.equipment = vec![Some(item(1, 0, 300))];
        assert_eq!(compare(&state, &candidate), Some(15));
        let mut empty = candidate.clone();
        empty.options.clear();
        assert_eq!(compare(&state, &empty), None);
        state.item_templates.get_mut(&2).unwrap().item_type = 6;
        assert_eq!(compare(&state, &candidate), None);
    }

    #[test]
    fn hsd_formatting_handles_days_hours_and_minutes_options() {
        assert_eq!(hsd_suffix(&item(1, 93, 29)), " [HSD 29D]");
        assert_eq!(hsd_suffix(&item(1, 63, 7)), " [HSD 7D]");
        assert_eq!(hsd_suffix(&item(1, 64, 12)), " [HSD 12H]");
        assert_eq!(hsd_suffix(&item(1, 65, 45)), " [HSD 45P]");
        assert_eq!(hsd_compact_badge(&item(1, 93, 14)).as_deref(), Some("14D"));
        assert_eq!(hsd_suffix(&item(1, 0, 50)), "");
    }

    #[test]
    fn item_option_styles_match_requested_color_categories() {
        // Attack / Damage / Crit / Crit Damage -> animated 7-color rainbow
        assert_eq!(
            classify_option_style(0, "Tấn công+13256"),
            OptionTextStyle::RainbowWave
        );
        assert_eq!(
            classify_option_style(50, "Sức đánh+30%"),
            OptionTextStyle::RainbowWave
        );
        assert_eq!(
            classify_option_style(5, "+30% sức đánh chí mạng"),
            OptionTextStyle::RainbowWave
        );
        assert_eq!(
            classify_option_style(14, "Chí mạng+10%"),
            OptionTextStyle::RainbowWave
        );
        // HP / +% HP -> animated red + purple
        assert_eq!(
            classify_option_style(77, "HP+30%"),
            OptionTextStyle::RedPurpleWave
        );
        assert_eq!(
            classify_option_style(6, "HP+5000"),
            OptionTextStyle::RedPurpleWave
        );
        // KI / +% KI -> animated ocean blue + bright cyan
        assert_eq!(
            classify_option_style(103, "KI +30%"),
            OptionTextStyle::OceanCyanWave
        );
        assert_eq!(
            classify_option_style(7, "KI+5000"),
            OptionTextStyle::OceanCyanWave
        );
        // HP/KI leech -> animated blue + red (takes priority over "tấn công" / "HP" / "KI")
        assert_eq!(
            classify_option_style(95, "Biến 25% tấn công thành HP"),
            OptionTextStyle::BlueRedWave
        );
        assert_eq!(
            classify_option_style(96, "Biến 20% tấn công thành KI"),
            OptionTextStyle::BlueRedWave
        );
        // Gold + Lucky drop -> gold
        assert_eq!(
            classify_option_style(100, "+387% vàng rơi"),
            OptionTextStyle::Gold
        );
        assert_eq!(
            classify_option_style(155, "+486% May mắn"),
            OptionTextStyle::Gold
        );
        // TNSM -> emerald green
        assert_eq!(
            classify_option_style(101, "+135% tiềm năng, sức mạnh"),
            OptionTextStyle::TnsmGreen
        );
        assert_eq!(
            classify_option_style(160, "+76% TN, SM cho đệ tử khi sư phụ mặc"),
            OptionTextStyle::TnsmGreen
        );
        // HSD & Không thể bán lại / Khóa giao dịch -> crisp outlined white
        assert_eq!(
            classify_option_style(93, "HSD 29 ngày"),
            OptionTextStyle::WhiteOutlined
        );
        assert_eq!(
            classify_option_style(63, "Còn lại 7 ngày"),
            OptionTextStyle::WhiteOutlined
        );
        assert_eq!(
            classify_option_style(30, "Không thể giao dịch"),
            OptionTextStyle::WhiteOutlined
        );
        assert_eq!(
            classify_option_style(30, "Khóa giao dịch"),
            OptionTextStyle::WhiteOutlined
        );
        assert_eq!(
            classify_option_style(209, "Không thể bán lại"),
            OptionTextStyle::WhiteOutlined
        );
        // Special Awakening lines (278..=293) must ALWAYS take priority over HP / Crit / Attack
        for option_id in 278..=293 {
            assert_eq!(
                classify_option_style(option_id, "[Đặc biệt] +95% sát thương Liên Hoàn"),
                OptionTextStyle::SpecialAwakening
            );
        }
        assert_eq!(
            classify_option_style(290, "[Đặc biệt] Đấm cộng thêm 5% HP tối đa"),
            OptionTextStyle::SpecialAwakening
        );
        assert_eq!(
            classify_option_style(293, "[Đặc biệt] +35% sát thương chí mạng đặc biệt"),
            OptionTextStyle::SpecialAwakening
        );
        assert_eq!(
            strip_special_awakening_prefix("[Đặc biệt] +95% sát thương Liên Hoàn"),
            "+95% sát thương Liên Hoàn"
        );
    }
}

pub(super) fn option(item: &ItemEntry, id: u16) -> Option<u16> {
    item.options
        .iter()
        .find(|value| value.option_id == id)
        .map(|value| value.param)
}

/// Expiry badge from server HSD options:
/// `93` (`HSD # ngày`), `63` (`Còn lại # ngày`), `64` (`Còn lại # giờ`), `65` (`Còn lại # phút`).
pub(super) fn hsd_compact_badge(item: &ItemEntry) -> Option<String> {
    if let Some(days) = option(item, 93).or_else(|| option(item, 63)) {
        return Some(format!("{days}D"));
    }
    if let Some(hours) = option(item, 64) {
        return Some(format!("{hours}H"));
    }
    if let Some(minutes) = option(item, 65) {
        return Some(format!("{minutes}P"));
    }
    None
}

pub(super) fn hsd_suffix(item: &ItemEntry) -> String {
    hsd_compact_badge(item).map_or(String::new(), |badge| format!(" [HSD {badge}]"))
}

/// Port of `Panel.cs:6381-6428`: compact red `%SĐ/%HP/%KI/...` summary on starred equipment.
pub(super) fn special_stat_summary(state: &GameState, item: &ItemEntry) -> String {
    if option(item, 102).is_none() || item.options.len() <= 1 {
        return String::new();
    }
    let is_equip = state
        .item_templates
        .get(&item.template_id)
        .is_some_and(|t| t.item_type <= 4 || t.item_type == 32);
    if !is_equip {
        return String::new();
    }
    let mut out = String::new();
    for opt in &item.options {
        let suffix = match opt.option_id {
            212 => Some("%SĐ"),
            213 => Some("%HP"),
            214 => Some("%KI"),
            224 => Some("%EXP"),
            223 => Some("%Gold"),
            218 => Some("%HM"),
            219 => Some("%HK"),
            220 => Some("%PST"),
            _ => None,
        };
        if let Some(suffix) = suffix {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&format!("{}{suffix}", opt.param));
        }
    }
    out
}

fn first_value(item: &ItemEntry) -> Option<i64> {
    let first = item.options.first()?;
    Some(match first.option_id {
        22 | 23 => i64::from(first.param) * 1000,
        _ => i64::from(first.param),
    })
}

pub(super) fn compare(state: &GameState, item: &ItemEntry) -> Option<i64> {
    let template = state.item_templates.get(&item.template_id)?;
    if !is_equipment_type(template.item_type) {
        return None;
    }
    let value = first_value(item)?;
    let equipped = state.player.equipment.iter().flatten().find(|equipped| {
        state
            .item_templates
            .get(&equipped.template_id)
            .is_some_and(|other| other.item_type == template.item_type)
    });
    Some(value - equipped.and_then(first_value).unwrap_or(0))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InventoryAction {
    Use,
    Equip,
    EquipPet,
    TakeOff,
    Withdraw,
    StoreBag,
    StoreEquipment,
    Drop,
    Sell,
    Consign,
    AutoUseTimed,
    AutoOpen,
}

impl InventoryAction {
    fn label(self) -> &'static str {
        match self {
            Self::Use | Self::Equip => "Sử dụng",
            Self::EquipPet => "Cho đệ tử",
            Self::TakeOff | Self::Withdraw => "Lấy ra",
            Self::StoreBag | Self::StoreEquipment => "Cất rương",
            Self::Drop => "Bỏ ra",
            Self::Sell => "Bán",
            Self::Consign => "Ký gửi",
            Self::AutoUseTimed => "Auto sử dụng",
            Self::AutoOpen => "Auto mở",
        }
    }

    fn packet(self, container: ItemContainer, slot: usize) -> Option<nro_protocol::Message> {
        use crate::protocol::{build_item_action, build_transfer_item, build_use_bag_item};
        let container_code = if container == ItemContainer::Equipment {
            0
        } else {
            1
        };
        if self == Self::Sell {
            return Some(build_sale_item(
                0,
                container_code,
                i16::try_from(slot).ok()?,
            ));
        }
        let slot = i8::try_from(slot).ok()?;
        Some(match self {
            Self::Use => build_use_bag_item(slot),
            Self::Equip => build_transfer_item(4, slot),
            Self::EquipPet => build_transfer_item(6, slot),
            Self::TakeOff => build_transfer_item(5, slot),
            Self::Withdraw => build_transfer_item(0, slot),
            Self::StoreBag => build_transfer_item(1, slot),
            Self::StoreEquipment => build_transfer_item(3, slot),
            Self::Drop => build_item_action(1, container_code, slot),
            Self::Sell | Self::Consign | Self::AutoUseTimed | Self::AutoOpen => return None,
        })
    }
}

fn is_equipment_type(item_type: i8) -> bool {
    matches!(item_type, 0..=5 | 11 | 21 | 23 | 24 | 32 | 72 | 74 | 75)
}

fn inventory_actions(
    container: ItemContainer,
    panel: ActivePanel,
    equippable: bool,
    have_pet: bool,
    consignment: bool,
) -> Vec<InventoryAction> {
    use InventoryAction::*;
    let use_action = if equippable { Equip } else { Use };
    match (panel, container) {
        (_, ItemContainer::Box) => vec![Withdraw],
        (ActivePanel::Box, ItemContainer::Bag) => vec![StoreBag, use_action],
        (ActivePanel::Box, ItemContainer::Equipment) => vec![StoreEquipment],
        (ActivePanel::Shop, ItemContainer::Bag) if consignment => vec![Consign, use_action],
        (ActivePanel::Shop, ItemContainer::Equipment) if consignment => vec![TakeOff],
        (ActivePanel::Shop, ItemContainer::Bag) => {
            let mut actions = vec![use_action];
            if equippable && have_pet {
                actions.push(EquipPet);
            }
            actions.push(Sell);
            actions
        }
        (ActivePanel::Shop, ItemContainer::Equipment) => vec![TakeOff, Sell],
        (_, ItemContainer::Bag) if equippable && have_pet => vec![Equip, EquipPet, Drop],
        (_, ItemContainer::Bag) => vec![use_action, Drop],
        (_, ItemContainer::Equipment) => vec![TakeOff, Drop],
    }
}

pub(super) fn draw_item_detail(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let Some(selected) = ui.panel_ui.item else {
        return;
    };
    let item = items(state, selected.container)
        .get(selected.slot)
        .and_then(Option::as_ref);
    if !selected.matches(item) {
        close_detail(ui, state);
        return;
    }
    if state.player.dead && state.active_panel != ActivePanel::Box {
        close_detail(ui, state);
        state.modal_notice = Some("Không thể thực hiện khi đang kiệt sức".to_owned());
        return;
    }
    let item = item.unwrap().clone();
    let template = state.item_templates.get(&item.template_id);
    let in_shop = state.active_panel == ActivePanel::Shop;
    let mut actions = if in_shop
        && !ui.panel_ui.item_align_right
        && state.shop.as_ref().is_some_and(|shop| shop.shop_type == 0)
    {
        vec![InventoryAction::Sell]
    } else {
        inventory_actions(
            selected.container,
            state.active_panel,
            template.is_some_and(|template| is_equipment_type(template.item_type)),
            state.player.have_pet,
            in_shop && state.shop.as_ref().is_some_and(|shop| shop.shop_type == 2),
        )
    };
    // Add Auto sử dụng (ONLY for timed buff items) or Auto mở (for CSKB / openable boxes)
    // when viewing items in normal Bag inventory.
    if selected.container == ItemContainer::Bag
        && !matches!(state.active_panel, ActivePanel::Box | ActivePanel::Shop)
    {
        if crate::auto_items::timed_item_spec(item.template_id).is_some() {
            actions.push(InventoryAction::AutoUseTimed);
        } else if crate::auto_items::is_auto_openable_item(item.template_id, template) {
            actions.push(InventoryAction::AutoOpen);
        }
    }
    let captions = actions
        .iter()
        .map(|action| match action {
            InventoryAction::AutoUseTimed => {
                if crate::auto_items::is_auto_timed_active(state, item.template_id) {
                    "Tắt Auto SD".to_owned()
                } else {
                    "Auto sử dụng".to_owned()
                }
            }
            InventoryAction::AutoOpen => {
                if crate::auto_items::is_auto_open_active(state, item.template_id) {
                    "Tắt Auto mở".to_owned()
                } else {
                    "Auto mở".to_owned()
                }
            }
            _ => action.label().to_owned(),
        })
        .collect::<Vec<_>>();
    let align_right =
        (state.active_panel == ActivePanel::Box || in_shop) && ui.panel_ui.item_align_right;
    let index = match draw_item_popup_aligned(ui, state, assets, net, &item, &captions, align_right)
    {
        Some(ContextMenuEvent::Action(index)) => index,
        Some(ContextMenuEvent::Dismiss) => {
            close_detail(ui, state);
            return;
        }
        _ => return,
    };
    let Some(action) = actions.get(index).copied() else {
        return;
    };
    if action == InventoryAction::AutoUseTimed {
        crate::auto_items::toggle_auto_timed_use(state, net, item.template_id, Some(selected.slot));
        close_detail(ui, state);
        return;
    }
    if action == InventoryAction::AutoOpen {
        crate::auto_items::toggle_auto_open(state, item.template_id);
        close_detail(ui, state);
        return;
    }
    if action == InventoryAction::Consign {
        if let Ok(slot) = i16::try_from(selected.slot) {
            let item_name = state.item_templates.get(&item.template_id).map_or_else(
                || format!("Vật phẩm #{}", item.template_id),
                |template| template.name.clone(),
            );
            state.consignment_draft = Some(crate::state::ConsignmentDraft {
                slot,
                item_name,
                max_qty: item.quantity.clamp(1, i64::from(i32::MAX)) as i32,
                money_type: 0,
                price_text: "1000".to_owned(),
                qty_text: "1".to_owned(),
                active_field: 0,
            });
            close_detail(ui, state);
        }
        return;
    }
    let Some(packet) = action.packet(selected.container, selected.slot) else {
        state.modal_notice =
            Some("Ô vật phẩm này vượt giới hạn của giao thức máy chủ hiện tại.".to_owned());
        return;
    };
    if net.send(packet) {
        close_detail(ui, state);
        if action == InventoryAction::Use && matches!(item.template_id, 193 | 194) {
            state.active_panel = ActivePanel::None;
        }
    } else {
        state.modal_notice = Some("Chưa kết nối máy chủ. Vật phẩm chưa được thay đổi.".to_owned());
    }
}

pub(in crate::render) fn draw_item_confirmation(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
) {
    let Some(pending) = state.pending_item_confirmation.as_ref() else {
        ui.item_confirmation_text.clear();
        return;
    };
    if ui.item_confirmation_text != pending.info {
        ui.item_confirmation_text.clone_from(&pending.info);
        ui.item_confirmation_scroll = ScrollState::default();
    }
    let unit = SidebarLayout::new(ui.view).unit;
    let width = (350.0 * unit).min(ui.view.width - 24.0);
    let message = lines(ui, &pending.info, width - 28.0 * unit, 15.0 * unit, false);
    let line_h = 19.0 * unit;
    let content_h = line_h * message.len() as f32;
    let height = ((100.0 * unit) + content_h).min(ui.view.height - 24.0);
    let popup = Rect::new(
        (ui.view.width - width) * 0.5,
        (ui.view.height - height) * 0.5,
        width,
        height,
    );
    ui.pointer_captured.set(true);
    let screen = ui.full_screen_rect();
    draw_rectangle(
        screen.x,
        screen.y,
        screen.w,
        screen.h,
        Color::from_rgba(8, 12, 22, 138),
    );
    rounded(popup, 10.0 * unit, rgb(0x852f20));
    let inner = Rect::new(popup.x + 2.0, popup.y + 2.0, popup.w - 4.0, popup.h - 4.0);
    rounded(inner, 8.0 * unit, rgb(0xfff2d6));
    let dropping = pending.kind == crate::state::ItemConfirmationKind::Drop;
    text(
        ui,
        if dropping {
            "Xác nhận bỏ vật phẩm"
        } else {
            "Xác nhận sử dụng"
        },
        vec2(popup.center().x, popup.y + 12.0 * unit),
        16.0 * unit,
        true,
        rgb(0x852f20),
        2,
    );
    let body = Rect::new(
        popup.x + 12.0 * unit,
        popup.y + 36.0 * unit,
        popup.w - 24.0 * unit,
        popup.h - 90.0 * unit,
    );
    let pointer = input(ui, false);
    ui.item_confirmation_scroll.update(body, content_h, false, pointer);
    if ui.input_enabled.get() {
        let page = i32::from(is_key_pressed(KeyCode::PageDown))
            - i32::from(is_key_pressed(KeyCode::PageUp));
        if page != 0 {
            ui.item_confirmation_scroll.set_offset(
                (ui.item_confirmation_scroll.offset + page as f32 * body.h)
                    .clamp(0.0, (content_h - body.h).max(0.0)),
            );
        }
    }
    let offset = ui.item_confirmation_scroll.offset;
    clip(ui, Some(body));
    for (index, line) in message.iter().enumerate() {
        let top = body.y + index as f32 * line_h - offset;
        if top + line_h < body.y || top >= body.bottom() {
            continue;
        }
        text(
            ui,
            line,
            vec2(popup.center().x, top),
            15.0 * unit,
            false,
            rgb(0x563220),
            2,
        );
    }
    clip(ui, None);
    scrollbar(ui, body, offset, content_h, unit);
    let button_w = (popup.w - 40.0 * unit) * 0.5;
    let yes = Rect::new(
        popup.x + 14.0 * unit,
        popup.bottom() - 45.0 * unit,
        button_w,
        32.0 * unit,
    );
    let no = Rect::new(yes.right() + 12.0 * unit, yes.y, button_w, yes.h);
    let yes_color = if dropping {
        rgb(0xb82e24)
    } else {
        rgb(0x2e8b46)
    };
    let confirmed = ui.button(yes, if dropping { "Bỏ" } else { "Có" }, yes_color);
    let cancelled = ui.button(no, "Hủy", rgb(0x72533b));
    let keyboard = ui.input_enabled.get() && !state.chat_input_open;
    if cancelled || (keyboard && is_key_pressed(KeyCode::Escape)) {
        state.pending_item_confirmation = None;
        ui.item_confirmation_text.clear();
    } else if confirmed
        || (!dropping
            && keyboard
            && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)))
    {
        let Some(pending) = state.pending_item_confirmation.take() else {
            return;
        };
        ui.item_confirmation_text.clear();
        let container = match pending.container {
            0 => ItemContainer::Equipment,
            2 => ItemContainer::Box,
            _ => ItemContainer::Bag,
        };
        let matches = usize::try_from(pending.slot)
            .ok()
            .and_then(|slot| items(state, container).get(slot))
            .and_then(Option::as_ref)
            .is_some_and(|item| item.template_id == pending.template_id && item.quantity > 0);
        if !matches {
            state.push_info_toast("Vị trí vật phẩm đã thay đổi, thao tác đã được hủy.".to_owned());
        } else if !net.send(crate::protocol::build_item_action(
            pending.kind.confirm_action(),
            pending.container,
            pending.slot,
        )) {
            state.modal_notice =
                Some("Chưa kết nối máy chủ. Vật phẩm chưa được thay đổi.".to_owned());
        }
    }
}

fn format_power_requirement(power: i64) -> String {
    if power >= 1_000_000_000 {
        if power % 1_000_000_000 == 0 {
            format!("{} Tỉ", power / 1_000_000_000)
        } else {
            format!("{:.1} Tỉ", power as f64 / 1_000_000_000.0)
        }
    } else if power >= 1_000_000 && power % 1_000_000 == 0 {
        format!("{} Tr", power / 1_000_000)
    } else {
        format_number_vi(power)
    }
}

fn draw_white_rounded_card(rect: Rect) {
    let r = 10.0_f32.min(rect.w * 0.25).min(rect.h * 0.25);
    // Subtle drop shadow
    let shadow = Color::from_rgba(0, 0, 0, 55);
    draw_rectangle(rect.x + 3.0, rect.y + 3.0, rect.w, rect.h, shadow);
    // White rounded body
    draw_rectangle(rect.x + r, rect.y, rect.w - r * 2.0, rect.h, WHITE);
    draw_rectangle(rect.x, rect.y + r, rect.w, rect.h - r * 2.0, WHITE);
    let corners = [
        vec2(rect.x + r, rect.y + r),
        vec2(rect.right() - r, rect.y + r),
        vec2(rect.right() - r, rect.bottom() - r),
        vec2(rect.x + r, rect.bottom() - r),
    ];
    for c in corners {
        draw_circle(c.x, c.y, r, WHITE);
    }
    // Crisp black 2px rounded border
    let stroke = 2.0;
    draw_line(rect.x + r, rect.y, rect.right() - r, rect.y, stroke, BLACK);
    draw_line(
        rect.x + r,
        rect.bottom(),
        rect.right() - r,
        rect.bottom(),
        stroke,
        BLACK,
    );
    draw_line(rect.x, rect.y + r, rect.x, rect.bottom() - r, stroke, BLACK);
    draw_line(
        rect.right(),
        rect.y + r,
        rect.right(),
        rect.bottom() - r,
        stroke,
        BLACK,
    );
    let arc_angles = [
        (std::f32::consts::PI, std::f32::consts::FRAC_PI_2 * 3.0),
        (std::f32::consts::FRAC_PI_2 * 3.0, std::f32::consts::TAU),
        (0.0, std::f32::consts::FRAC_PI_2),
        (std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
    ];
    for (c, (a0, a1)) in corners.iter().zip(arc_angles) {
        let steps = 6usize;
        for s in 0..steps {
            let t0 = a0 + (a1 - a0) * (s as f32 / steps as f32);
            let t1 = a0 + (a1 - a0) * ((s + 1) as f32 / steps as f32);
            draw_line(
                c.x + t0.cos() * r,
                c.y + t0.sin() * r,
                c.x + t1.cos() * r,
                c.y + t1.sin() * r,
                stroke,
                BLACK,
            );
        }
    }
}

fn draw_outlined_title(ui: &UiController, value: &str, pos: Vec2, size: f32, color: Color) {
    let s = if size <= 14.5 { 1.0 } else { 1.35 };
    let d = s * 0.72;
    for (dx, dy) in [
        (-s, 0.0),
        (s, 0.0),
        (0.0, -s),
        (0.0, s),
        (-d, -d),
        (d, -d),
        (-d, d),
        (d, d),
    ] {
        text(ui, value, pos + vec2(dx, dy), size, true, BLACK, 0);
    }
    text(ui, value, pos, size, true, color, 0);
}

fn draw_delta_arrow(center: Vec2, up: bool, color: Color) {
    if up {
        draw_triangle(
            vec2(center.x, center.y - 6.0),
            vec2(center.x - 6.0, center.y + 1.0),
            vec2(center.x + 6.0, center.y + 1.0),
            color,
        );
        draw_rectangle(center.x - 3.0, center.y, 6.0, 6.0, color);
    } else {
        draw_rectangle(center.x - 3.0, center.y - 6.0, 6.0, 6.0, color);
        draw_triangle(
            vec2(center.x, center.y + 6.0),
            vec2(center.x - 6.0, center.y - 1.0),
            vec2(center.x + 6.0, center.y - 1.0),
            color,
        );
    }
}

fn draw_glossy_star(center: Vec2, outer_r: f32, filled: bool, super_star: bool) {
    let inner_r = outer_r * 0.44;
    let mut pts = [Vec2::ZERO; 10];
    for (i, pt) in pts.iter_mut().enumerate() {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * (std::f32::consts::PI / 5.0);
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        *pt = center + vec2(angle.cos() * r, angle.sin() * r);
    }
    let (base_fill, light_fill, dark_fill, stroke) = if !filled {
        (
            Color::from_rgba(232, 232, 232, 255),
            Color::from_rgba(248, 248, 248, 255),
            Color::from_rgba(198, 198, 198, 255),
            Color::from_rgba(70, 70, 70, 240),
        )
    } else if super_star {
        (
            Color::from_rgba(245, 190, 28, 255),
            Color::from_rgba(255, 242, 148, 255),
            Color::from_rgba(186, 118, 10, 255),
            Color::from_rgba(18, 42, 12, 255),
        )
    } else {
        (
            Color::from_rgba(32, 198, 46, 255),
            Color::from_rgba(156, 255, 126, 255),
            Color::from_rgba(14, 126, 22, 255),
            Color::from_rgba(10, 56, 12, 255),
        )
    };
    // Subtle drop shadow under star
    for i in 0..10 {
        let next = (i + 1) % 10;
        draw_triangle(
            center + vec2(0.0, 2.0),
            pts[i] + vec2(0.0, 2.0),
            pts[next] + vec2(0.0, 2.0),
            Color::from_rgba(0, 0, 0, 42),
        );
    }
    // Star body facets (light top facets + darker lower facets for glossy look)
    for i in 0..10 {
        let next = (i + 1) % 10;
        let color = if i < 3 || i >= 8 {
            light_fill
        } else if i % 2 == 0 {
            base_fill
        } else {
            dark_fill
        };
        draw_triangle(center, pts[i], pts[next], color);
    }
    // Crisp dark outline
    for i in 0..10 {
        let next = (i + 1) % 10;
        draw_line(pts[i].x, pts[i].y, pts[next].x, pts[next].y, 1.8, stroke);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OptionTextStyle {
    Solid,
    Outlined,
    /// Tấn công / Sức đánh / Chí mạng / SĐCM — 7 sắc cầu vồng có hiệu ứng động.
    RainbowWave,
    /// +% HP, HP — đỏ + tím có hiệu ứng động.
    RedPurpleWave,
    /// +% KI, KI — xanh biển + xanh ngọc sáng có hiệu ứng động.
    OceanCyanWave,
    /// Hút máu / Hút KI — xanh + đỏ có hiệu ứng động.
    BlueRedWave,
    /// Vàng rơi + May mắn — màu vàng nổi bật trên nền trắng.
    Gold,
    /// Tiềm năng, sức mạnh — màu xanh lục.
    TnsmGreen,
    /// Hạn sử dụng + Không thể bán lại / Khóa giao dịch — chữ trắng viền đen rõ nét trên nền trắng.
    WhiteOutlined,
    /// Dòng Thức Tỉnh Đặc Biệt (option 278..=293, `[Đặc biệt] ...`) — khung huyền thoại + chữ lớn rực lửa vàng kim.
    SpecialAwakening,
}

const SPECIAL_AWAKENING_OPTION_FIRST: u16 = 278;
const SPECIAL_AWAKENING_OPTION_LAST: u16 = 293;

pub(super) fn is_special_awakening_option(option_id: u16, formatted: &str) -> bool {
    if (SPECIAL_AWAKENING_OPTION_FIRST..=SPECIAL_AWAKENING_OPTION_LAST).contains(&option_id) {
        return true;
    }
    let lower = formatted.trim().to_lowercase();
    lower.starts_with("[đặc biệt]") || lower.starts_with("[dac biet]")
}

pub(super) fn strip_special_awakening_prefix(formatted: &str) -> &str {
    let trimmed = formatted.trim();
    for prefix in ["[Đặc biệt]", "[Đặc Biệt]", "[ĐẶC BIỆT]", "[Dac biet]", "[DAC BIET]"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim();
        }
    }
    trimmed
}

fn set_bonus_required_pieces(option_id: u16, formatted: &str) -> Option<usize> {
    let trimmed = formatted.trim();
    if let Some(rest) = trimmed.strip_prefix("$[") {
        if let Some(end) = rest.find(']') {
            if let Ok(count) = rest[..end].trim().parse::<usize>() {
                if (1..=5).contains(&count) {
                    return Some(count);
                }
            }
        }
    }
    if trimmed.starts_with("$(5 món") || trimmed.starts_with("$(5 mon") {
        return Some(5);
    }
    match option_id {
        238 | 242 | 246 | 270 | 274 => Some(2),
        239 | 243 | 247 | 271 | 275 => Some(4),
        136..=144 | 234 | 240 | 244 | 248 | 253..=255 | 264 | 266 | 268 | 272 | 276 => Some(5),
        _ => None,
    }
}

fn is_inactive_set_bonus_option(
    equipment: &[Option<ItemEntry>],
    option_id: u16,
    formatted: &str,
) -> bool {
    let Some(required) = set_bonus_required_pieces(option_id, formatted) else {
        return false;
    };
    let equipped_count = unified_menu_ui::count_equipped_activation_set_pieces(equipment, option_id);
    equipped_count < required
}

fn is_van_hon_phien_costume_equipped(equipment: &[Option<ItemEntry>]) -> bool {
    equipment
        .get(5)
        .and_then(|slot| slot.as_ref())
        .is_some_and(|item| item.template_id == crate::state::VAN_HON_PHIEN_COSTUME_TEMPLATE_ID)
}

fn van_hon_phien_progress_detail(
    equipment: &[Option<ItemEntry>],
    souls: u16,
) -> (bool, OptionTextStyle, String) {
    let souls = souls.min(crate::state::VAN_HON_PHIEN_MAX_SOULS);
    if !is_van_hon_phien_costume_equipped(equipment) {
        return (
            false,
            OptionTextStyle::Solid,
            "→ Cần mặc CT Vương Lâm để tích & kích hoạt".to_owned(),
        );
    }
    let tier = i32::from(souls / 1_000);
    let stat_pct = 15 + tier * 3;
    if souls >= crate::state::VAN_HON_PHIEN_MAX_SOULS {
        (
            true,
            OptionTextStyle::RainbowWave,
            "→ MAX 1 VẠN HỒN: +45% HP/KI/SĐ, +30% SĐCM, +10% CM/Hút".to_owned(),
        )
    } else if tier == 0 {
        (
            true,
            OptionTextStyle::RedPurpleWave,
            "→ Đang kích hoạt CT Vương Lâm: +15% HP/KI/SĐ (Bậc 0/10)".to_owned(),
        )
    } else {
        (
            true,
            OptionTextStyle::RedPurpleWave,
            format!(
                "→ Bậc {tier}/10: +{stat_pct}% HP/KI/SĐ, +{}% SĐCM, +{tier}% CM/Hút",
                tier * 3
            ),
        )
    }
}

fn classify_option_style(option_id: u16, formatted: &str) -> OptionTextStyle {
    // -1. Dòng Thức Tỉnh Đặc Biệt (278..=293 / `[Đặc biệt]`) phải ưu tiên cao nhất
    //     để không bị nhận nhầm thành HP / Chí mạng / Sức đánh thường.
    if is_special_awakening_option(option_id, formatted) {
        return OptionTextStyle::SpecialAwakening;
    }
    let lower = formatted.trim().to_lowercase();
    // 0. Hạn sử dụng & Không thể bán lại / Không giao dịch -> trắng viền đen
    if matches!(option_id, 9 | 30 | 63 | 64 | 65 | 93 | 209)
        || lower.contains("hạn sử dụng")
        || lower.contains("hsd")
        || lower.contains("hiệu lực")
        || lower.contains("còn lại")
        || lower.contains("không thể bán lại")
        || lower.contains("không bán lại")
        || lower.contains("không thể giao dịch")
        || lower.contains("không giao dịch")
        || lower.contains("khóa giao dịch")
    {
        return OptionTextStyle::WhiteOutlined;
    }
    // 1. Hút máu / Hút KI (must run before Tấn công / HP / KI because "Biến X% tấn công thành HP/KI" contains both!)
    if matches!(option_id, 95 | 96 | 218 | 219)
        || lower.contains("thành hp")
        || lower.contains("thành ki")
        || lower.contains("hút máu")
        || lower.contains("hút hp")
        || lower.contains("hút ki")
    {
        return OptionTextStyle::BlueRedWave;
    }
    // 2. TNSM (Tiềm năng, sức mạnh) -> xanh lục
    if matches!(option_id, 101 | 160 | 224)
        || lower.contains("tiềm năng")
        || lower.contains("tn, sm")
        || lower.contains("tnsm")
    {
        return OptionTextStyle::TnsmGreen;
    }
    // 3. Vàng rơi + May mắn -> vàng
    if matches!(option_id, 100 | 155 | 223)
        || lower.contains("vàng")
        || lower.contains("may mắn")
        || lower.contains("rơi đồ")
    {
        return OptionTextStyle::Gold;
    }
    // 4. Tấn công / Sức đánh / Chí mạng / SĐCM -> 7 sắc cầu vồng động
    if matches!(option_id, 0 | 5 | 14 | 50 | 147 | 212)
        || lower.contains("tấn công")
        || lower.contains("sức đánh")
        || lower.contains("chí mạng")
    {
        return OptionTextStyle::RainbowWave;
    }
    // 5. HP / +% HP -> đỏ + tím động
    if matches!(option_id, 6 | 22 | 77 | 213)
        || lower.starts_with("hp")
        || lower.contains("+% hp")
        || lower.contains(" hp")
    {
        return OptionTextStyle::RedPurpleWave;
    }
    // 6. KI / +% KI -> xanh biển + xanh ngọc động
    if matches!(option_id, 7 | 23 | 103 | 214)
        || lower.starts_with("ki")
        || lower.contains("+% ki")
        || lower.contains(" ki")
    {
        return OptionTextStyle::OceanCyanWave;
    }
    OptionTextStyle::Solid
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn sample_cyclic_palette(palette: &[Color], phase: f32) -> Color {
    let n = palette.len();
    let scaled = phase.rem_euclid(1.0) * n as f32;
    let i0 = (scaled.floor() as usize) % n;
    let i1 = (i0 + 1) % n;
    let frac = scaled - scaled.floor();
    lerp_color(palette[i0], palette[i1], frac)
}

/// Draws a line with a smooth animated per-character color gradient wave using fixed `FONT_RASTER_PX`.
fn draw_animated_wave_text(
    ui: &UiController,
    value: &str,
    pos: Vec2,
    size: f32,
    bold: bool,
    palette: &[Color],
    speed: f32,
    char_step: f32,
) {
    let time = get_time() as f32;
    let f = font(ui, bold);
    let scale = ui.ui_font_scale(size, bold);
    let baseline = ui.font_baseline(bold, scale);
    let density = ui.view.scale;
    let mut cursor_x = 0.0_f32;
    let mut ch_buf = [0u8; 4];
    for (idx, ch) in value.chars().enumerate() {
        let s: &str = ch.encode_utf8(&mut ch_buf);
        let advance = measure_text(s, f, FONT_RASTER_PX, scale).width;
        if !ch.is_whitespace() {
            let phase = (time * speed - idx as f32 * char_step).rem_euclid(1.0);
            let color = sample_cyclic_palette(palette, phase);
            let shadow_pos = snap_to_pixel(
                vec2(pos.x + cursor_x + 0.7, pos.y + baseline + 0.7),
                density,
            );
            draw_text_ex(
                s,
                shadow_pos.x,
                shadow_pos.y,
                TextParams {
                    font: f,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color: Color::from_rgba(32, 22, 16, 75),
                    ..Default::default()
                },
            );
            let char_pos = snap_to_pixel(vec2(pos.x + cursor_x, pos.y + baseline), density);
            draw_text_ex(
                s,
                char_pos.x,
                char_pos.y,
                TextParams {
                    font: f,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color,
                    ..Default::default()
                },
            );
        }
        cursor_x += advance;
    }
}

/// Draws a crisp geometric 4-point star sparkle (no font glyph dependency).
fn draw_sparkle_star(center: Vec2, radius: f32, color: Color) {
    if radius <= 0.4 || color.a <= 0.02 {
        return;
    }
    let inner = (radius * 0.28).max(0.7);
    let top = vec2(center.x, center.y - radius);
    let bottom = vec2(center.x, center.y + radius);
    let left = vec2(center.x - radius, center.y);
    let right = vec2(center.x + radius, center.y);
    let tl = vec2(center.x - inner, center.y - inner);
    let tr = vec2(center.x + inner, center.y - inner);
    let bl = vec2(center.x - inner, center.y + inner);
    let br = vec2(center.x + inner, center.y + inner);
    draw_triangle(top, tl, tr, color);
    draw_triangle(bottom, br, bl, color);
    draw_triangle(left, bl, tl, color);
    draw_triangle(right, tr, br, color);
    draw_rectangle(
        center.x - inner,
        center.y - inner,
        inner * 2.0,
        inner * 2.0,
        color,
    );
}

/// Draws bold mythic fire-gold animated wave text with a thick dark outline and warm glow.
fn draw_mythic_awakening_text(
    ui: &UiController,
    value: &str,
    pos: Vec2,
    size: f32,
) {
    const MYTHIC_PALETTE: [Color; 5] = [
        Color::from_rgba(255, 250, 206, 255), // Vàng bạch kim chói
        Color::from_rgba(255, 214, 54, 255),  // Vàng kim rực
        Color::from_rgba(255, 140, 28, 255),  // Cam lửa
        Color::from_rgba(255, 92, 134, 255),  // Đỏ hồng thần thoại
        Color::from_rgba(255, 214, 54, 255),  // Lặp mượt về vàng kim
    ];
    let time = get_time() as f32;
    let f = font(ui, true);
    let scale = ui.ui_font_scale(size, true);
    let baseline = ui.font_baseline(true, scale);
    let density = ui.view.scale;
    let glow_pulse = 0.5 + 0.5 * (time * 3.6).sin();
    let glow_alpha = ((58.0 + glow_pulse * 44.0) as u8).min(120);
    let glow_color = Color::from_rgba(255, 168, 24, glow_alpha);
    let outline_color = Color::from_rgba(24, 6, 18, 248);

    let mut cursor_x = 0.0_f32;
    let mut ch_buf = [0u8; 4];
    for (idx, ch) in value.chars().enumerate() {
        let s: &str = ch.encode_utf8(&mut ch_buf);
        let advance = measure_text(s, f, FONT_RASTER_PX, scale).width;
        if !ch.is_whitespace() {
            let phase = (time * 0.72 - idx as f32 * 0.055).rem_euclid(1.0);
            let color = sample_cyclic_palette(&MYTHIC_PALETTE, phase);
            // Soft outer warm aura
            for (dx, dy) in [(-1.8, 0.0), (1.8, 0.0), (0.0, -1.8), (0.0, 1.8)] {
                let p = snap_to_pixel(
                    vec2(pos.x + cursor_x + dx, pos.y + baseline + dy),
                    density,
                );
                draw_text_ex(
                    s,
                    p.x,
                    p.y,
                    TextParams {
                        font: f,
                        font_size: FONT_RASTER_PX,
                        font_scale: scale,
                        color: glow_color,
                        ..Default::default()
                    },
                );
            }
            // Crisp 8-direction obsidian outline for maximum contrast
            for (dx, dy) in [
                (-1.15, 0.0),
                (1.15, 0.0),
                (0.0, -1.15),
                (0.0, 1.15),
                (-0.85, -0.85),
                (0.85, -0.85),
                (-0.85, 0.85),
                (0.85, 0.85),
            ] {
                let p = snap_to_pixel(
                    vec2(pos.x + cursor_x + dx, pos.y + baseline + dy),
                    density,
                );
                draw_text_ex(
                    s,
                    p.x,
                    p.y,
                    TextParams {
                        font: f,
                        font_size: FONT_RASTER_PX,
                        font_scale: scale,
                        color: outline_color,
                        ..Default::default()
                    },
                );
            }
            // Main glowing gradient glyph
            let char_pos = snap_to_pixel(vec2(pos.x + cursor_x, pos.y + baseline), density);
            draw_text_ex(
                s,
                char_pos.x,
                char_pos.y,
                TextParams {
                    font: f,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color,
                    ..Default::default()
                },
            );
        }
        cursor_x += advance;
    }
}

/// Renders a full-width mythic banner for Special Awakening options (`278..=293`).
/// Does NOT mutate scissor clip state so it is safe inside scrollable panels.
pub(super) fn draw_special_awakening_banner(
    ui: &UiController,
    banner: Rect,
    wrapped_lines: &[String],
    header_size: f32,
    header_h: f32,
    text_size: f32,
    line_step: f32,
    pad_x: f32,
    pad_y: f32,
) {
    let time = get_time() as f32;
    let pulse = 0.5 + 0.5 * (time * 3.1).sin();
    let radius = 8.0_f32.min(banner.h * 0.28);

    // 1. Soft pulsing ambient golden-crimson outer halo
    let halo_outer = Rect::new(
        banner.x - 2.0,
        banner.y - 2.0,
        banner.w + 4.0,
        banner.h + 4.0,
    );
    rounded(
        halo_outer,
        radius + 2.0,
        Color::from_rgba(255, 168, 28, (54.0 + pulse * 58.0) as u8),
    );

    // 2. Pulsing molten-gold outer border
    let border_col = lerp_color(
        Color::from_rgba(255, 184, 34, 255),
        Color::from_rgba(255, 238, 136, 255),
        pulse,
    );
    rounded(banner, radius, border_col);

    // 3. Rich royal obsidian-violet / dark crimson interior
    let inner = Rect::new(
        banner.x + 1.8,
        banner.y + 1.8,
        (banner.w - 3.6).max(4.0),
        (banner.h - 3.6).max(4.0),
    );
    rounded(
        inner,
        (radius - 1.5).max(2.0),
        Color::from_rgba(36, 10, 48, 248),
    );

    // Warm crimson-magenta lower energy tint + top glossy highlight band
    let inner_inset_x = inner.x + 3.0;
    let inner_inset_w = (inner.w - 6.0).max(2.0);
    draw_rectangle(
        inner_inset_x,
        inner.y + inner.h * 0.50,
        inner_inset_w,
        (inner.h * 0.44).max(2.0),
        Color::from_rgba(128, 18, 62, (62.0 + pulse * 30.0) as u8),
    );
    draw_rectangle(
        inner_inset_x,
        inner.y + 1.2,
        inner_inset_w,
        (inner.h * 0.28).max(2.0),
        Color::from_rgba(255, 226, 148, 24),
    );

    // 4. Sweeping golden-white glossy shimmer beam (purely clamped inside `inner`, no clip change!)
    let sweep_cycle = (time * 0.44).rem_euclid(1.0);
    if sweep_cycle < 0.72 {
        let progress = sweep_cycle / 0.72;
        let band_w = (inner.w * 0.26).clamp(24.0, 68.0);
        let center_x = inner.x - band_w + progress * (inner.w + band_w * 2.0);
        let clamp_left = inner.x + 2.0;
        let clamp_right = inner.right() - 2.0;
        let y0 = inner.y + 1.5;
        let h0 = (inner.h - 3.0).max(1.0);

        for (half_w, alpha) in [
            (band_w * 0.50, 26_u8),
            (band_w * 0.24, 52_u8),
            (band_w * 0.08, 92_u8),
        ] {
            let x0 = (center_x - half_w).max(clamp_left);
            let x1 = (center_x + half_w).min(clamp_right);
            if x1 > x0 + 0.5 {
                draw_rectangle(
                    x0,
                    y0,
                    x1 - x0,
                    h0,
                    Color::from_rgba(255, 246, 200, alpha),
                );
            }
        }
    }

    // 5. Thin bright gold corner accent lines
    let accent = Color::from_rgba(255, 224, 118, (150.0 + pulse * 85.0) as u8);
    let corner_len = 10.0_f32.min(inner.w * 0.14);
    draw_line(inner.x + 3.0, inner.y + 3.0, inner.x + 3.0 + corner_len, inner.y + 3.0, 1.3, accent);
    draw_line(inner.right() - 3.0 - corner_len, inner.y + 3.0, inner.right() - 3.0, inner.y + 3.0, 1.3, accent);
    draw_line(inner.x + 3.0, inner.bottom() - 3.0, inner.x + 3.0 + corner_len, inner.bottom() - 3.0, 1.3, accent);
    draw_line(inner.right() - 3.0 - corner_len, inner.bottom() - 3.0, inner.right() - 3.0, inner.bottom() - 3.0, 1.3, accent);

    // 6. Header badge label: `[sparkle] DÒNG ĐẶC BIỆT [sparkle]`
    let header_label = "DÒNG ĐẶC BIỆT";
    let header_scale = ui.ui_font_scale(header_size, true);
    let header_w = measure_text(header_label, font(ui, true), FONT_RASTER_PX, header_scale).width;
    let header_y = banner.y + pad_y;
    let header_x = banner.x + (banner.w - header_w) * 0.5;
    let header_color = lerp_color(
        Color::from_rgba(255, 214, 96, 255),
        Color::from_rgba(255, 248, 210, 255),
        pulse,
    );
    text(
        ui,
        header_label,
        vec2(header_x + 0.8, header_y + 0.8),
        header_size,
        true,
        Color::from_rgba(18, 4, 16, 220),
        0,
    );
    text(
        ui,
        header_label,
        vec2(header_x, header_y),
        header_size,
        true,
        header_color,
        0,
    );

    // Twinkling flanking 4-point stars next to the header + subtle corner glints
    let star_mid_y = header_y + header_h * 0.44;
    let left_star_r = 3.2 + 1.5 * (0.5 + 0.5 * (time * 4.2).sin());
    let right_star_r = 3.2 + 1.5 * (0.5 + 0.5 * (time * 4.2 + 1.6).sin());
    draw_sparkle_star(
        vec2((header_x - 8.5).max(inner.x + 7.0), star_mid_y),
        left_star_r,
        Color::from_rgba(255, 242, 168, 255),
    );
    draw_sparkle_star(
        vec2((header_x + header_w + 8.5).min(inner.right() - 7.0), star_mid_y),
        right_star_r,
        Color::from_rgba(255, 242, 168, 255),
    );
    let glint_a = 0.5 + 0.5 * (time * 3.7 + 0.8).sin();
    let glint_b = 0.5 + 0.5 * (time * 3.7 + 2.7).sin();
    draw_sparkle_star(
        vec2(inner.x + 8.5, inner.bottom() - 8.5),
        2.0 + 1.8 * glint_a,
        Color::from_rgba(255, 212, 128, (110.0 + 140.0 * glint_a) as u8),
    );
    draw_sparkle_star(
        vec2(inner.right() - 8.5, inner.y + 8.5),
        2.0 + 1.8 * glint_b,
        Color::from_rgba(255, 248, 214, (110.0 + 140.0 * glint_b) as u8),
    );

    // Subtle glowing gold divider between header and HUGE stat text
    let div_y = header_y + header_h + 1.0;
    let div_pad = (banner.w * 0.12).clamp(12.0, 28.0);
    draw_line(
        banner.x + div_pad,
        div_y,
        banner.right() - div_pad,
        div_y,
        1.0,
        Color::from_rgba(255, 206, 86, (105.0 + pulse * 65.0) as u8),
    );

    // 7. HUGE centered animated mythic stat lines
    let body_start_y = div_y + 3.0;
    let text_scale = ui.ui_font_scale(text_size, true);
    for (idx, line) in wrapped_lines.iter().enumerate() {
        let line_w = measure_text(line, font(ui, true), FONT_RASTER_PX, text_scale).width;
        let line_x = (banner.x + (banner.w - line_w) * 0.5).max(banner.x + pad_x);
        let line_y = body_start_y + idx as f32 * line_step;
        draw_mythic_awakening_text(ui, line, vec2(line_x, line_y), text_size);
    }
}

fn draw_styled_option_line(
    ui: &UiController,
    line: &str,
    pos: Vec2,
    size: f32,
    bold: bool,
    style: OptionTextStyle,
    fallback_color: Color,
) {
    const RAINBOW_7: [Color; 7] = [
        Color::from_rgba(232, 24, 38, 255),  // Đỏ
        Color::from_rgba(242, 114, 0, 255),  // Cam
        Color::from_rgba(218, 164, 0, 255),  // Vàng đậm
        Color::from_rgba(16, 174, 58, 255),  // Lục
        Color::from_rgba(0, 162, 196, 255),  // Lam
        Color::from_rgba(34, 82, 232, 255),  // Chàm
        Color::from_rgba(154, 34, 228, 255), // Tím
    ];
    const RED_PURPLE: [Color; 4] = [
        Color::from_rgba(228, 20, 44, 255),  // Đỏ tươi
        Color::from_rgba(206, 24, 128, 255), // Đỏ hồng tím
        Color::from_rgba(128, 28, 220, 255), // Tím đậm
        Color::from_rgba(206, 24, 128, 255), // Chuyển mượt về đỏ
    ];
    const OCEAN_CYAN: [Color; 4] = [
        Color::from_rgba(8, 86, 224, 255),   // Xanh biển đậm
        Color::from_rgba(0, 152, 232, 255),  // Xanh da trời
        Color::from_rgba(0, 192, 198, 255),  // Xanh ngọc sáng
        Color::from_rgba(24, 122, 228, 255), // Chuyển mượt về xanh biển
    ];
    const BLUE_RED: [Color; 4] = [
        Color::from_rgba(228, 24, 36, 255),  // Đỏ máu
        Color::from_rgba(176, 44, 146, 255), // Pha tím mượt giữa đỏ & xanh
        Color::from_rgba(14, 108, 232, 255), // Xanh dương tươi
        Color::from_rgba(0, 162, 146, 255),  // Xanh lam lục
    ];

    match style {
        OptionTextStyle::Outlined => draw_outlined_title(ui, line, pos, size, fallback_color),
        OptionTextStyle::Solid => text(ui, line, pos, size, bold, fallback_color, 0),
        OptionTextStyle::RainbowWave => {
            draw_animated_wave_text(ui, line, pos, size, bold, &RAINBOW_7, 0.55, 0.055);
        }
        OptionTextStyle::RedPurpleWave => {
            draw_animated_wave_text(ui, line, pos, size, bold, &RED_PURPLE, 0.65, 0.08);
        }
        OptionTextStyle::OceanCyanWave => {
            draw_animated_wave_text(ui, line, pos, size, bold, &OCEAN_CYAN, 0.65, 0.08);
        }
        OptionTextStyle::BlueRedWave => {
            draw_animated_wave_text(ui, line, pos, size, bold, &BLUE_RED, 0.65, 0.07);
        }
        OptionTextStyle::Gold => {
            text(
                ui,
                line,
                pos + vec2(0.8, 0.8),
                size,
                bold,
                Color::from_rgba(112, 68, 0, 120),
                0,
            );
            text(
                ui,
                line,
                pos,
                size,
                bold,
                Color::from_rgba(228, 162, 0, 255),
                0,
            );
        }
        OptionTextStyle::TnsmGreen => {
            text(
                ui,
                line,
                pos,
                size,
                bold,
                Color::from_rgba(14, 158, 52, 255),
                0,
            );
        }
        OptionTextStyle::WhiteOutlined => {
            for (dx, dy) in [
                (-1.1, 0.0),
                (1.1, 0.0),
                (0.0, -1.1),
                (0.0, 1.1),
                (-0.85, -0.85),
                (0.85, -0.85),
                (-0.85, 0.85),
                (0.85, 0.85),
            ] {
                text(
                    ui,
                    line,
                    pos + vec2(dx, dy),
                    size,
                    bold,
                    Color::from_rgba(28, 24, 20, 235),
                    0,
                );
            }
            text(ui, line, pos, size, bold, WHITE, 0);
        }
        OptionTextStyle::SpecialAwakening => {
            draw_mythic_awakening_text(ui, line, pos, size);
        }
    }
}

pub(super) fn draw_item_popup(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    item: &ItemEntry,
    actions: &[String],
) -> Option<ContextMenuEvent> {
    draw_item_popup_aligned(ui, state, assets, net, item, actions, false)
}

pub(super) fn draw_item_popup_aligned(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    item: &ItemEntry,
    actions: &[String],
    align_right: bool,
) -> Option<ContextMenuEvent> {
    let template = state.item_templates.get(&item.template_id);
    let name = template.map_or_else(
        || format!("Vật phẩm #{}", item.template_id),
        |template| template.name.clone(),
    );
    let upgrade = option(item, 72).map_or(String::new(), |level| format!(" [+{level}]"));
    let hsd = hsd_suffix(item);
    let qty_suffix = if item.quantity > 1 {
        format!(" x{}", format_number_vi(item.quantity))
    } else {
        String::new()
    };
    let title_text = format!("{name}{upgrade}{hsd} [{}]{qty_suffix}", item.template_id);
    let title_color = match option(item, 41) {
        Some(2) => Color::from_rgba(95, 165, 255, 255),
        Some(3) => Color::from_rgba(255, 195, 42, 255),
        Some(4) => Color::from_rgba(255, 76, 66, 255),
        _ => Color::from_rgba(74, 214, 48, 255),
    };

    let brown = Color::from_rgba(74, 44, 12, 255);
    let red = Color::from_rgba(218, 28, 24, 255);
    let green = Color::from_rgba(22, 184, 38, 255);
    let mobile_compact = state.mod_config.mobile_mode;
    let desktop_unified = !mobile_compact
        && legacy_panels::unified_menu_ui::should_use_unified_menu(
            state.active_panel,
            state.mod_config.classic_menu,
        );
    let compact = mobile_compact;
    let detail_width = if mobile_compact {
        ContextMenuLayout::compact_item_detail_width(ui.view)
    } else if desktop_unified {
        ContextMenuLayout::desktop_item_detail_width(ui.view)
    } else {
        ContextMenuLayout::item_detail_width(ui.view)
    };
    let (
        title_fs,
        meta_fs,
        opt_fs,
        sub_opt_fs,
        special_fs,
        special_header_fs,
        row_step,
        detail_padding,
        icon_sz,
        delta_fs,
    ) = if mobile_compact {
        (
            13.5_f32, 11.2_f32, 12.0_f32, 10.8_f32, 14.8_f32, 9.8_f32, 16.5_f32, 9.0_f32, 26.0_f32,
            11.5_f32,
        )
    } else if desktop_unified {
        (
            17.5_f32, 14.2_f32, 15.2_f32, 13.2_f32, 18.8_f32, 11.6_f32, 22.0_f32, 12.0_f32,
            36.0_f32, 14.0_f32,
        )
    } else {
        (
            15.5_f32, 12.8_f32, 13.5_f32, 12.0_f32, 16.8_f32, 10.8_f32, 19.5_f32, 10.0_f32,
            30.0_f32, 13.0_f32,
        )
    };

    // Build rows: (text, font_size, bold, style, color, indent_x)
    let mut meta_lines: Vec<(String, f32, bool, OptionTextStyle, Color, f32)> = Vec::new();
    meta_lines.push((
        title_text,
        title_fs,
        true,
        OptionTextStyle::Outlined,
        title_color,
        0.0,
    ));

    // Power requirement from option 21 (billions) or template.power_required
    let power_opt_21 = option(item, 21)
        .filter(|&v| v > 0)
        .map(|v| i64::from(v) * 1_000_000_000);
    let power_req = power_opt_21.or_else(|| {
        template
            .filter(|t| t.power_required > 1)
            .map(|t| i64::from(t.power_required))
    });
    if let Some(req) = power_req {
        let unmet = state.player.power < req;
        meta_lines.push((
            format!("Sức mạnh yêu cầu: {}", format_power_requirement(req)),
            meta_fs,
            true,
            OptionTextStyle::Solid,
            if unmet { red } else { brown },
            0.0,
        ));
        if unmet {
            meta_lines.push((
                format!(
                    "Sức mạnh của bạn: {}",
                    format_power_requirement(state.player.power)
                ),
                meta_fs,
                true,
                OptionTextStyle::Solid,
                red,
                0.0,
            ));
        }
    }

    if let Some(tpl) = template {
        if let Some(planet_label) = match tpl.gender {
            0 => Some("Dành cho Trái Đất"),
            1 => Some("Dành cho Namếc"),
            2 => Some("Dành cho Xayda"),
            _ => None,
        } {
            let wrong_planet = tpl.gender != state.player.gender;
            meta_lines.push((
                planet_label.to_owned(),
                meta_fs,
                true,
                OptionTextStyle::Solid,
                if wrong_planet { red } else { brown },
                0.0,
            ));
        }
        if !tpl.description.trim().is_empty() {
            meta_lines.push((
                tpl.description.clone(),
                meta_fs,
                true,
                OptionTextStyle::Solid,
                brown,
                0.0,
            ));
        }
    }
    if let Some(spec) = crate::auto_items::timed_item_spec(item.template_id) {
        if crate::auto_items::is_auto_timed_active(state, item.template_id) {
            meta_lines.push((
                format!(
                    "● Đang bật Auto sử dụng (mỗi {} phút)",
                    spec.duration_secs / 60
                ),
                meta_fs,
                true,
                OptionTextStyle::Solid,
                green,
                0.0,
            ));
        }
    } else if crate::auto_items::is_auto_open_active(state, item.template_id) {
        meta_lines.push((
            "● Đang bật Auto mở liên tục".to_owned(),
            meta_fs,
            true,
            OptionTextStyle::Solid,
            green,
            0.0,
        ));
    }

    // Styled option rows (animated Rainbow/Red-Purple/Ocean-Cyan/Blue-Red, Gold, TNSM Green, White HSD/Lock)
    let active_equipment = if state.active_panel == ActivePanel::Pet
        && matches!(ui.panel_ui.pet.popup, Some(pet_ui::PetPopup::UnequipSlot(_)))
    {
        &state.pet.equipment
    } else {
        &state.player.equipment
    };
    let inactive_gray = Color::from_rgba(148, 148, 154, 255);
    let equipped = template.and_then(|template| {
        active_equipment.iter().flatten().find(|equipped| {
            state
                .item_templates
                .get(&equipped.template_id)
                .is_some_and(|other| other.item_type == template.item_type)
        })
    });
    let mut special_awakening_lines: Vec<String> = Vec::new();
    let mut normal_option_lines: Vec<(String, f32, bool, OptionTextStyle, Color, f32)> = Vec::new();
    for value in &item.options {
        if matches!(value.option_id, 21 | 72 | 102 | 107) {
            continue;
        }
        let formatted = state.format_option(value);
        if is_special_awakening_option(value.option_id, &formatted) {
            special_awakening_lines.push(formatted);
            continue;
        }
        if value.option_id == crate::state::VAN_HON_PHIEN_PROGRESS_OPTION_ID {
            let (active, progress_style, detail_line) =
                van_hon_phien_progress_detail(active_equipment, value.param);
            let (line_style, line_color) = if active {
                (progress_style, green)
            } else {
                (OptionTextStyle::Solid, inactive_gray)
            };
            normal_option_lines.push((formatted, opt_fs, true, line_style, line_color, 10.0));
            let detail_style = if !active {
                OptionTextStyle::Solid
            } else if value.param >= crate::state::VAN_HON_PHIEN_MAX_SOULS {
                OptionTextStyle::RainbowWave
            } else {
                OptionTextStyle::OceanCyanWave
            };
            normal_option_lines.push((
                detail_line,
                sub_opt_fs,
                true,
                detail_style,
                if active { green } else { inactive_gray },
                14.0,
            ));
            continue;
        }
        let (style, color) =
            if is_inactive_set_bonus_option(active_equipment, value.option_id, &formatted) {
                (OptionTextStyle::Solid, inactive_gray)
            } else {
                let classified = classify_option_style(value.option_id, &formatted);
                if classified != OptionTextStyle::Solid {
                    (classified, green)
                } else {
                    let worse = equipped
                        .and_then(|equipped| {
                            equipped
                                .options
                                .iter()
                                .find(|other| other.option_id == value.option_id)
                        })
                        .is_some_and(|other| other.param > value.param);
                    (OptionTextStyle::Solid, if worse { red } else { green })
                }
            };
        normal_option_lines.push((formatted, opt_fs, true, style, color, 10.0));
    }

    let max_stars = usize::from(option(item, 107).unwrap_or(0)).min(36);
    let star_section_h = if max_stars > 0 {
        if compact {
            if max_stars > 7 { 46.0 } else { 30.0 }
        } else if max_stars > 7 {
            58.0
        } else {
            38.0
        }
    } else {
        0.0
    };

    enum PopupRow {
        TextLine {
            text: String,
            size: f32,
            bold: bool,
            style: OptionTextStyle,
            color: Color,
            indent: f32,
            height: f32,
        },
        SpecialAwakeningBlock {
            lines: Vec<String>,
            header_size: f32,
            header_h: f32,
            text_size: f32,
            line_step: f32,
            pad_x: f32,
            pad_y: f32,
            margin_top: f32,
            margin_bottom: f32,
            total_h: f32,
        },
    }
    impl PopupRow {
        fn height(&self) -> f32 {
            match self {
                Self::TextLine { height, .. } => *height,
                Self::SpecialAwakeningBlock { total_h, .. } => *total_h,
            }
        }
    }

    // Keep the first two lines clear of the icon and comparison badge.
    let mut popup_rows: Vec<PopupRow> = Vec::new();
    let content_width = detail_width - detail_padding * 2.0 - 8.0;
    for (raw, size, bold, style, color, indent) in meta_lines {
        let icon_margin = if popup_rows.len() < 2 { icon_sz + 16.0 } else { 0.0 };
        for line in lines(ui, &raw, content_width - indent - icon_margin, size, bold) {
            popup_rows.push(PopupRow::TextLine {
                text: line,
                size,
                bold,
                style,
                color,
                indent,
                height: row_step,
            });
        }
    }

    // Showcase Special Awakening lines right at the top of the stats section in a glowing mythic banner
    // (guaranteed clear below the top-right item icon!).
    let mut y_before_special: f32 = popup_rows.iter().map(PopupRow::height).sum();
    for raw in special_awakening_lines {
        let body = strip_special_awakening_prefix(&raw);
        let pad_x = if compact { 9.0 } else { 12.0 };
        let pad_y = if compact { 5.5 } else { 7.0 };
        let base_margin_top = if compact { 3.5 } else { 5.0 };
        let margin_top = (icon_sz + 4.0 - y_before_special).max(base_margin_top);
        let margin_bottom = if compact { 4.5 } else { 6.0 };
        let header_h = special_header_fs * 1.25;
        let special_line_step = special_fs * 1.32;
        let inner_w = (content_width - 4.0 - pad_x * 2.0).max(40.0);
        let wrapped = lines(ui, body, inner_w, special_fs, true);
        let line_count = wrapped.len().max(1) as f32;
        let banner_h = pad_y + header_h + 4.0 + line_count * special_line_step + pad_y;
        let total_h = margin_top + banner_h + margin_bottom;
        y_before_special += total_h;
        popup_rows.push(PopupRow::SpecialAwakeningBlock {
            lines: wrapped,
            header_size: special_header_fs,
            header_h,
            text_size: special_fs,
            line_step: special_line_step,
            pad_x,
            pad_y,
            margin_top,
            margin_bottom,
            total_h,
        });
    }

    for (raw, size, bold, style, color, indent) in normal_option_lines {
        let icon_margin = if popup_rows.len() < 2 { icon_sz + 16.0 } else { 0.0 };
        for line in lines(ui, &raw, content_width - indent - icon_margin, size, bold) {
            popup_rows.push(PopupRow::TextLine {
                text: line,
                size,
                bold,
                style,
                color,
                indent,
                height: row_step,
            });
        }
    }

    let length: f32 = popup_rows.iter().map(PopupRow::height).sum();
    let total_height = length + 22.0 + star_section_h;
    let menu = if let Some(anchor) = ui.panel_ui.context_menu.anchor_rect {
        if mobile_compact {
            ContextMenuLayout::anchored_compact(ui.view, anchor, actions.len(), total_height)
        } else if desktop_unified {
            ContextMenuLayout::anchored_desktop(ui.view, anchor, actions.len(), total_height)
        } else {
            ContextMenuLayout::anchored(ui.view, anchor, actions.len(), total_height)
        }
    } else if mobile_compact || desktop_unified {
        let anchor_x = if align_right {
            (ui.view.width - detail_width * 0.5 - 8.0).max(8.0)
        } else {
            (detail_width * 0.5 + 8.0).min(ui.view.width * 0.5)
        };
        let synthetic = Rect::new(anchor_x - 20.0, ui.panel_ui.context_menu.anchor_y - 24.0, 40.0, 24.0);
        if mobile_compact {
            ContextMenuLayout::anchored_compact(ui.view, synthetic, actions.len(), total_height)
        } else {
            ContextMenuLayout::anchored_desktop(ui.view, synthetic, actions.len(), total_height)
        }
    } else {
        let mut m = ContextMenuLayout::new(
            ui.view,
            ui.panel_ui.context_menu.anchor_y,
            actions.len(),
            total_height,
        );
        m.detail.w = detail_width;
        if align_right {
            m.detail.x = (ui.view.width - m.detail.w - 6.0).max(6.0);
            m.strip.x = (ui.view.width - m.strip.w - 6.0).max(0.0);
        }
        m
    };
    let open_t = ui.panel_ui.context_menu.open_progress();
    let ease = 1.0 - (1.0 - open_t).powi(3);
    let pop_dy = (1.0 - ease) * 14.0;
    let mut panel = menu.detail;
    panel.y += pop_dy;
    draw_white_rounded_card(panel);

    // Top-right item icon (inset 14px from right border so an overflow scrollbar at right-7.5px never touches it)
    let right_content_edge = panel.right() - 14.0;
    if let Some(template) = template {
        draw_ui_icon(
            ui,
            assets,
            net,
            template.icon_id,
            Rect::new(right_content_edge - icon_sz, panel.y + 7.0, icon_sz, icon_sz),
        );
    }

    // Stat comparison delta badge directly under top-right icon (`▲68000` / `▼1200`)
    if template.is_some_and(|template| template.item_type != 5) {
        if let Some(difference) = compare(state, item).filter(|value| *value != 0) {
            let delta_color = if difference > 0 { green } else { red };
            let label = difference.unsigned_abs().to_string();
            let text_right = right_content_edge;
            let badge_y = panel.y + icon_sz + 9.0;
            text(
                ui,
                &label,
                vec2(text_right, badge_y),
                delta_fs,
                true,
                delta_color,
                1,
            );
            let metrics = measure_text(
                &label,
                font(ui, true),
                FONT_RASTER_PX,
                ui.ui_font_scale(delta_fs, true),
            );
            draw_delta_arrow(
                vec2(text_right - metrics.width - 7.0, badge_y + delta_fs * 0.56),
                difference > 0,
                delta_color,
            );
        }
    }

    let area = Rect::new(
        panel.x + detail_padding,
        panel.y + 10.0,
        (panel.w - detail_padding * 2.0 - 4.0).max(40.0),
        (panel.h - 20.0 - star_section_h).max(24.0),
    );
    let detail_input = input(ui, false);
    ui.panel_ui.detail.update(area, length, false, detail_input);
    clip(ui, Some(area));
    let mut cursor_y = area.y - ui.panel_ui.detail.offset;
    for row in &popup_rows {
        let h = row.height();
        if cursor_y + h >= area.y && cursor_y <= area.bottom() {
            match row {
                PopupRow::TextLine {
                    text,
                    size,
                    bold,
                    style,
                    color,
                    indent,
                    ..
                } => {
                    let pos = vec2(area.x + *indent, cursor_y);
                    draw_styled_option_line(ui, text, pos, *size, *bold, *style, *color);
                }
                PopupRow::SpecialAwakeningBlock {
                    lines,
                    header_size,
                    header_h,
                    text_size,
                    line_step,
                    pad_x,
                    pad_y,
                    margin_top,
                    margin_bottom,
                    total_h,
                } => {
                    let banner = Rect::new(
                        area.x + 2.0,
                        cursor_y + *margin_top,
                        (area.w - 4.0).max(40.0),
                        (total_h - *margin_top - *margin_bottom).max(24.0),
                    );
                    draw_special_awakening_banner(
                        ui,
                        banner,
                        lines,
                        *header_size,
                        *header_h,
                        *text_size,
                        *line_step,
                        *pad_x,
                        *pad_y,
                    );
                }
            }
        }
        cursor_y += h;
    }
    clip(ui, None);
    if length > area.h + 1.0 {
        let rail = Rect::new(
            panel.x,
            area.y,
            (panel.w - 3.5).max(16.0),
            area.h,
        );
        scrollbar(ui, rail, ui.panel_ui.detail.offset, length, 1.0);
    }

    // Bottom divider line + centered glossy stars
    if max_stars > 0 {
        let divider_y = panel.bottom() - star_section_h + 2.0;
        draw_line(
            panel.x + 14.0,
            divider_y,
            panel.right() - 14.0,
            divider_y,
            1.6,
            BLACK,
        );
        let filled_stars = usize::from(option(item, 102).unwrap_or(0)).min(max_stars);
        let per_row = if max_stars > 7 {
            max_stars.div_ceil(2)
        } else {
            max_stars
        };
        let outer_r = if compact {
            if max_stars > 7 { 7.5 } else { 9.5 }
        } else if max_stars > 7 {
            9.5
        } else {
            11.5
        };
        let pitch = if compact {
            if max_stars > 7 { 19.0 } else { 23.0 }
        } else if max_stars > 7 {
            23.0
        } else {
            28.0
        };
        let (row1_off, row2_off) = if compact {
            (13.0, 33.0)
        } else {
            (17.0, 42.0)
        };
        for index in 0..max_stars {
            let (row_count, col, cy) = if max_stars <= 7 {
                (
                    max_stars,
                    index,
                    divider_y + (panel.bottom() - divider_y) * 0.5,
                )
            } else if index < per_row {
                (per_row, index, divider_y + row1_off)
            } else {
                (max_stars - per_row, index - per_row, divider_y + row2_off)
            };
            let row_w = (row_count.saturating_sub(1)) as f32 * pitch;
            let cx = panel.center().x - row_w * 0.5 + col as f32 * pitch;
            draw_glossy_star(vec2(cx, cy), outer_r, index < filled_stars, index >= 7);
        }
    }

    draw_context_actions(ui, assets, menu, actions)
}

fn close_detail(ui: &mut UiController, state: &mut GameState) {
    close_context(ui, state);
}

fn draw_slot_index(ui: &UiController, pos: Vec2, slot: usize) {
    let label = (slot + 1).to_string();
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        text(
            ui,
            &label,
            pos + vec2(dx, dy),
            11.0,
            true,
            Color::from_rgba(24, 18, 12, 220),
            0,
        );
    }
    text(ui, &label, pos, 11.0, true, WHITE, 0);
}

fn draw_outlined_tiny(ui: &UiController, label: &str, pos: Vec2, color: Color, align: u8) {
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        text(
            ui,
            label,
            pos + vec2(dx, dy),
            10.5,
            true,
            Color::from_rgba(20, 14, 10, 230),
            align,
        );
    }
    text(ui, label, pos, 10.5, true, color, align);
}

pub(super) const RICH_ITEM_ROW_HEIGHT: f32 = 46.0;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_rich_item_row(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    area: Rect,
    top: f32,
    item: Option<&ItemEntry>,
    equipped: bool,
    selected: bool,
    slot_index: Option<usize>,
    compare_against_player: bool,
) -> Rect {
    let bounds = Rect::new(area.x, top, area.w, RICH_ITEM_ROW_HEIGHT);
    let label = Rect::new(area.x + 72.0, top, area.w - 72.0, RICH_ITEM_ROW_HEIGHT);
    let icon = Rect::new(area.x, top, 68.0, RICH_ITEM_ROW_HEIGHT);
    draw_list_row_card(
        label,
        rgb(if selected {
            16383818
        } else if equipped {
            15196114
        } else {
            15723751
        }),
    );
    let slot_style = item.and_then(|entry| {
        if equipped {
            let slot = usize::from(entry.slot);
            let is_accessory = slot >= 5
                || unified_menu_ui::is_event_rainbow_item(entry)
                || state.item_templates.get(&entry.template_id).is_some_and(|tpl| {
                    unified_menu_ui::is_tiered_cosmetic_or_accessory_type(tpl.item_type)
                });
            if is_accessory {
                Some(unified_menu_ui::accessory_tier_style(entry))
            } else {
                let full_set = unified_menu_ui::has_full_activation_set(&state.player.equipment)
                    && state
                        .player
                        .equipment
                        .get(slot)
                        .and_then(Option::as_ref)
                        .is_some_and(|eq| eq.template_id == entry.template_id)
                    || (state.active_panel == ActivePanel::Pet
                        && unified_menu_ui::has_full_activation_set(&state.pet.equipment)
                        && state
                            .pet
                            .equipment
                            .get(slot)
                            .and_then(Option::as_ref)
                            .is_some_and(|eq| eq.template_id == entry.template_id));
                unified_menu_ui::equipped_slot_style(slot, entry, full_set)
            }
        } else {
            unified_menu_ui::vip_item_style(state, entry)
        }
    });
    let animate = !state.mod_config.reduce_effects;
    unified_menu_ui::draw_item_slot_box(icon, slot_style, false, selected, animate);
    let Some(item) = item else {
        if let Some(slot) = slot_index {
            draw_slot_index(ui, vec2(icon.x + 3.0, icon.y + 1.0), slot);
        }
        return bounds;
    };
    let template = state.item_templates.get(&item.template_id);
    if let Some(template) = template {
        draw_ui_icon(ui, assets, net, template.icon_id, icon);
    }
    unified_menu_ui::draw_item_slot_fx_overlay(icon, slot_style, animate);
    if let Some(slot) = slot_index {
        draw_slot_index(ui, vec2(icon.x + 3.0, icon.y + 1.0), slot);
    }
    let name = template.map_or_else(
        || format!("Vật phẩm #{}", item.template_id),
        |template| template.name.clone(),
    );
    let upgrade = option(item, 72).map_or(String::new(), |level| format!(" [+{level}]"));
    let hsd = hsd_suffix(item);
    let name_color = match option(item, 41) {
        Some(1) => rgb(5449989),
        Some(2) => rgb(6520319),
        Some(3) => rgb(16755200),
        Some(4) => rgb(16711680),
        _ => Color::from_rgba(68, 34, 10, 255),
    };
    clip(ui, Some(Rect::new(label.x, area.y, label.w, area.h)));
    text(
        ui,
        &format!("{name}{upgrade}{hsd}"),
        vec2(label.x + 8.0, top + 3.0),
        15.0,
        true,
        name_color,
        0,
    );
    // Show up to 2 primary options joined by ", " (skipping meta/HSD/star/power-req tags)
    let mut desc_parts: Vec<String> = Vec::with_capacity(2);
    for opt in &item.options {
        if matches!(opt.option_id, 21 | 63 | 64 | 65 | 72 | 93 | 102 | 107) {
            continue;
        }
        desc_parts.push(state.format_option(opt));
        if desc_parts.len() == 2 {
            break;
        }
    }
    let description = desc_parts.join(", ");
    let worse = compare_against_player
        && template.is_some_and(|template| template.item_type != 5)
        && compare(state, item).is_some_and(|value| value < 0);
    let option_blue = Color::from_rgba(24, 108, 224, 255);
    text(
        ui,
        &description,
        vec2(label.x + 8.0, top + 24.0),
        13.5,
        true,
        if worse { rgb(16742263) } else { option_blue },
        0,
    );
    if let Some(stars) = option(item, 107) {
        let star_label = stars.to_string();
        let star_pos = vec2(label.right() - 25.0, top + 2.0);
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            text(
                ui,
                &star_label,
                star_pos + vec2(dx, dy),
                14.5,
                true,
                Color::from_rgba(60, 28, 8, 230),
                1,
            );
        }
        text(
            ui,
            &star_label,
            star_pos,
            14.5,
            true,
            Color::from_rgba(255, 224, 42, 255),
            1,
        );
        draw_ui_texture(
            ui,
            assets,
            "mainImage/star",
            Rect::new(label.right() - 22.0, top + 4.0, 18.0, 16.0),
        );
    }
    let summary = special_stat_summary(state, item);
    if !summary.is_empty() {
        text(
            ui,
            &summary,
            vec2(label.right() - 6.0, top + 24.0),
            13.5,
            true,
            option_blue,
            1,
        );
    }
    clip(ui, Some(area));
    for id in [34, 35, 36] {
        if option(item, id).is_some() {
            for aura_name in [
                "mainImage/o_0",
                match id {
                    34 => "mainImage/o_1",
                    35 => "mainImage/o_2",
                    _ => "mainImage/o_3",
                },
            ] {
                if let Some(image) = assets.game_texture(aura_name) {
                    let size = vec2(image.texture.width(), image.texture.height())
                        * (2.0 / f32::from(image.zoom));
                    draw_texture_ex(
                        &image.texture,
                        icon.x,
                        icon.bottom() - size.y,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(size),
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }
    if item.quantity > 1 {
        text(
            ui,
            &format_number_vi(item.quantity),
            vec2(icon.right() - 2.0, icon.bottom() - 16.0),
            14.0,
            true,
            rgb(16776960),
            1,
        );
    }
    bounds
}

pub(super) fn draw_inventory(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let box_only = state.active_panel == ActivePanel::Box;
    let body = if box_only {
        0
    } else {
        state.player.equipment.len()
    };
    let bag = if box_only {
        state.player.box_items.len()
    } else {
        state.player.inventory.len()
    };
    let pages = inventory_pages(body, bag);
    ui.panel_ui.inventory_page = ui.panel_ui.inventory_page.min(pages - 1);
    if !box_only && state.mod_config.grid_inventory {
        draw_inventory_grid(ui, state, assets, net, layout);
        return;
    }
    let previous = ui.panel_ui.inventory_page;
    let modern =
        unified_menu_ui::should_use_unified_menu(state.active_panel, state.mod_config.classic_menu);
    if ui.input_enabled.get() && !modern {
        if is_key_pressed(KeyCode::Left) {
            ui.panel_ui.inventory_page = previous.saturating_sub(1);
        }
        if is_key_pressed(KeyCode::Right) {
            ui.panel_ui.inventory_page = (previous + 1).min(pages - 1);
        }
    }
    let page_width = layout.content.w / pages as f32;
    let page_y = layout.content.y - 2.0;
    for page in 0..pages {
        let rect = Rect::new(
            layout.content.x + page as f32 * page_width,
            page_y,
            page_width - 2.0,
            34.0,
        );
        let selected = page == ui.panel_ui.inventory_page;
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            rgb(if selected { 16383818 } else { 15723751 }),
        );
        if selected {
            draw_rectangle(rect.x, rect.bottom() - 5.0, rect.w, 5.0, rgb(13524492));
        }
        text(
            ui,
            &(page + 1).to_string(),
            vec2(rect.center().x, page_y + 5.0),
            15.0,
            false,
            rgb(5592405),
            2,
        );
        if ui.capture_pointer(rect) && is_mouse_button_pressed(MouseButton::Left) {
            ui.panel_ui.inventory_page = page;
        }
    }
    if previous != ui.panel_ui.inventory_page {
        ui.panel_ui.list = ScrollState::default();
        ui.panel_ui.item = None;
        ui.panel_ui.item_focus = None;
        state.item_dialog_open = false;
    }
    let page = ui.panel_ui.inventory_page;
    let rows = (body + bag)
        .saturating_sub(page * INVENTORY_PAGE_SIZE)
        .min(INVENTORY_PAGE_SIZE);
    let area = Rect::new(
        layout.content.x,
        layout.content.y + 34.0,
        layout.content.w,
        (layout.content.h - 34.0).max(48.0),
    );
    let length = rows as f32 * 48.0 + 6.0;
    let pointer_input = input(ui, false);
    let clicked = ui.panel_ui.list.update(area, length, false, pointer_input);
    let keyboard_items: Vec<_> = if modern {
        (0..rows)
            .filter(|&row| {
                inventory_slot(page, row, body, bag).is_some_and(|(container, slot)| {
                    items(state, container).get(slot).is_some_and(Option::is_some)
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let (keyboard_index, keyboard_activate) = if modern {
        ui.panel_ui.unified.keyboard_rows(pages + keyboard_items.len())
    } else {
        (None, false)
    };
    if let Some(index) = keyboard_index.filter(|&index| index < pages) {
        let rect = Rect::new(
            layout.content.x + index as f32 * page_width,
            page_y,
            page_width - 2.0,
            34.0,
        );
        unified_menu_ui::draw_keyboard_focus(rect);
        if keyboard_activate && page != index {
            ui.panel_ui.inventory_page = index;
            ui.panel_ui.list = ScrollState::default();
            return;
        }
    }
    let keyboard_row = keyboard_index
        .and_then(|index| index.checked_sub(pages))
        .and_then(|index| keyboard_items.get(index))
        .copied();
    if let Some(row) = keyboard_row {
        unified_menu_ui::reveal_keyboard_row(
            &mut ui.panel_ui.list,
            6.0 + row as f32 * 48.0,
            46.0,
            area.h,
            length,
        );
    }
    clip(ui, Some(area));
    for row in 0..rows {
        let Some((mut container, slot)) = inventory_slot(page, row, body, bag) else {
            continue;
        };
        if box_only {
            container = ItemContainer::Box;
        }
        let item = items(state, container).get(slot).and_then(Option::as_ref);
        let top = area.y + 6.0 + row as f32 * 48.0 - ui.panel_ui.list.offset;
        let bounds = Rect::new(area.x, top, area.w, 46.0);
        if !bounds.overlaps(&area) {
            continue;
        }
        let equipped = container == ItemContainer::Equipment;
        let selected = ui
            .panel_ui
            .item
            .is_some_and(|selected| selected.container == container && selected.slot == slot)
            || ui.panel_ui.item_focus == Some((container, slot));
        let row_bounds = draw_rich_item_row(
            ui,
            state,
            assets,
            net,
            area,
            top,
            item,
            equipped,
            selected,
            (!equipped).then_some(slot),
            !equipped,
        );
        if let Some(item) = item {
            if keyboard_row == Some(row) {
                unified_menu_ui::draw_keyboard_focus(row_bounds);
            }
            if clicked.is_some_and(|point| row_bounds.contains(point))
                || (keyboard_activate && keyboard_row == Some(row))
            {
                ui.panel_ui.item_focus = Some((container, slot));
                ui.panel_ui.item = Some(ItemSelection {
                    container,
                    slot,
                    template_id: item.template_id,
                });
                ui.panel_ui.item_align_right = false;
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open_rect(row_bounds);
                state.item_dialog_open = true;
            }
        }
    }
    clip(ui, None);
    if let Some(image) = assets.game_texture("mainImage/myTexture2dmobHP") {
        let zoom = f32::from(image.zoom);
        for (up, position) in [
            (true, vec2(area.right() - 24.0, area.y + 6.0)),
            (false, vec2(area.right() - 24.0, area.bottom() - 16.0)),
        ] {
            if (up && ui.panel_ui.list.offset > 48.0)
                || (!up && ui.panel_ui.list.offset < (length - area.h).max(0.0))
            {
                draw_texture_ex(
                    &image.texture,
                    position.x,
                    position.y,
                    WHITE,
                    DrawTextureParams {
                        source: Some(Rect::new(0.0, 0.0, 9.0 * zoom, 6.0 * zoom)),
                        dest_size: Some(vec2(18.0, 12.0)),
                        flip_y: up,
                        ..Default::default()
                    },
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_grid_bag_cell(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    cell: Rect,
    item: Option<&ItemEntry>,
    slot: usize,
    selected: bool,
) {
    let vip_style = item.and_then(|entry| unified_menu_ui::vip_item_style(state, entry));
    let animate = !state.mod_config.reduce_effects;
    unified_menu_ui::draw_item_slot_box(cell, vip_style, false, selected, animate);
    if let Some(item) = item {
        if let Some(template) = state.item_templates.get(&item.template_id) {
            let icon_pad = 3.0;
            draw_ui_icon(
                ui,
                assets,
                net,
                template.icon_id,
                Rect::new(
                    cell.x + icon_pad,
                    cell.y + icon_pad,
                    (cell.w - icon_pad * 2.0).max(8.0),
                    (cell.h - icon_pad * 2.0).max(8.0),
                ),
            );
        }
        unified_menu_ui::draw_item_slot_fx_overlay(cell, vip_style, animate);
        if let Some(badge) = hsd_compact_badge(item) {
            draw_outlined_tiny(
                ui,
                &badge,
                vec2(cell.right() - 2.0, cell.y + 1.0),
                Color::from_rgba(255, 118, 92, 255),
                1,
            );
        }
        if item.quantity > 1 {
            draw_outlined_tiny(
                ui,
                &format_number_vi(item.quantity),
                vec2(cell.right() - 2.0, cell.bottom() - 13.0),
                Color::from_rgba(255, 232, 64, 255),
                1,
            );
        }
    }
    draw_slot_index(ui, vec2(cell.x + 3.0, cell.y + 1.0), slot);
}

/// Port of `Panel.cs:6665-6860` (`paintInventory_Luoi`): equipped rows on top + 5-column bag grid.
fn draw_inventory_grid(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let area = layout.content;
    let body = state.player.equipment.len();
    let bag = state.player.inventory.len();
    let columns = 5usize;
    let bag_rows = bag.div_ceil(columns);
    let row_h = 48.0;
    let cell_w = area.w / columns as f32;
    let cell_h = 48.0;
    let length = body as f32 * row_h + bag_rows as f32 * cell_h + 12.0;
    let pointer_input = input(ui, false);
    let clicked = ui.panel_ui.list.update(area, length, false, pointer_input);

    let (keyboard_item, keyboard_activate) =
        if unified_menu_ui::should_use_unified_menu(state.active_panel, state.mod_config.classic_menu)
        {
            let slots: Vec<_> = state.player.equipment.iter().enumerate()
                .filter(|(_, item)| item.is_some())
                .map(|(slot, _)| (ItemContainer::Equipment, slot))
                .chain(state.player.inventory.iter().enumerate()
                    .filter(|(_, item)| item.is_some())
                    .map(|(slot, _)| (ItemContainer::Bag, slot)))
                .collect();
            let (index, activate) = ui.panel_ui.unified.keyboard_rows(slots.len());
            (index.and_then(|index| slots.get(index).copied()), activate)
        } else {
            (None, false)
        };
    if let Some((container, slot)) = keyboard_item {
        let (top, height) = if container == ItemContainer::Equipment {
            (4.0 + slot as f32 * row_h, row_h)
        } else {
            (8.0 + body as f32 * row_h + (slot / columns) as f32 * cell_h, cell_h)
        };
        unified_menu_ui::reveal_keyboard_row(&mut ui.panel_ui.list, top, height, area.h, length);
    }
    clip(ui, Some(area));
    // 1. Equipped body rows (exact C# Panel.cs:6677-6829)
    for slot in 0..body {
        let top = area.y + 4.0 + slot as f32 * row_h - ui.panel_ui.list.offset;
        let bounds = Rect::new(area.x, top, area.w, 46.0);
        if !bounds.overlaps(&area) {
            continue;
        }
        let item = state.player.equipment.get(slot).and_then(Option::as_ref);
        let selected = ui
            .panel_ui
            .item
            .is_some_and(|sel| sel.container == ItemContainer::Equipment && sel.slot == slot)
            || ui.panel_ui.item_focus == Some((ItemContainer::Equipment, slot));
        let row_bounds = draw_rich_item_row(
            ui, state, assets, net, area, top, item, true, selected, None, false,
        );
        if let Some(item) = item {
            let focused = keyboard_item == Some((ItemContainer::Equipment, slot));
            if focused {
                unified_menu_ui::draw_keyboard_focus(row_bounds);
            }
            if clicked.is_some_and(|point| row_bounds.contains(point)) || (keyboard_activate && focused) {
                ui.panel_ui.item_focus = Some((ItemContainer::Equipment, slot));
                ui.panel_ui.item = Some(ItemSelection {
                    container: ItemContainer::Equipment,
                    slot,
                    template_id: item.template_id,
                });
                ui.panel_ui.item_align_right = false;
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open_rect(row_bounds);
                state.item_dialog_open = true;
            }
        }
    }

    // 2. 5-column bag grid (exact C# Panel.cs:6830-6860)
    let bag_top = area.y + 4.0 + body as f32 * row_h + 4.0;
    for slot in 0..bag {
        let row = slot / columns;
        let col = slot % columns;
        let cell = Rect::new(
            area.x + col as f32 * cell_w + 1.0,
            bag_top + row as f32 * cell_h - ui.panel_ui.list.offset,
            cell_w - 2.0,
            cell_h - 2.0,
        );
        if !cell.overlaps(&area) {
            continue;
        }
        let item = state.player.inventory.get(slot).and_then(Option::as_ref);
        let selected = ui
            .panel_ui
            .item
            .is_some_and(|sel| sel.container == ItemContainer::Bag && sel.slot == slot)
            || ui.panel_ui.item_focus == Some((ItemContainer::Bag, slot));
        draw_grid_bag_cell(ui, state, assets, net, cell, item, slot, selected);
        if let Some(item) = item {
            let focused = keyboard_item == Some((ItemContainer::Bag, slot));
            if focused {
                unified_menu_ui::draw_keyboard_focus(cell);
            }
            if clicked.is_some_and(|point| cell.contains(point)) || (keyboard_activate && focused) {
                ui.panel_ui.item_focus = Some((ItemContainer::Bag, slot));
                ui.panel_ui.item = Some(ItemSelection {
                    container: ItemContainer::Bag,
                    slot,
                    template_id: item.template_id,
                });
                ui.panel_ui.item_align_right = false;
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open_rect(cell);
                state.item_dialog_open = true;
            }
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, 1.0);
}

/// Left panel of the Dual-Panel Chest UI (`ActivePanel::Box`, exact C# `Panel.cs:setTypeBox`).
/// Automatically respects `state.mod_config.grid_inventory` (5-column Grid vs rich List).
pub(super) fn draw_box_left(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let dual = pet_ui::dual_panel_enabled(ui.view);
    if !dual && ui.panel_ui.box_narrow_tab == 1 {
        draw_box_equipment_and_bag(ui, state, assets, net, layout.content, layout.unit, false);
        return;
    }

    let area = layout.content;
    let unit = layout.unit;
    let box_len = state.player.box_items.len();
    let grid_mode = state.mod_config.grid_inventory;
    let columns = 5usize;
    let row_h = 48.0 * unit;
    let cell_w = area.w / columns as f32;
    let cell_h = 48.0 * unit;

    let length = if grid_mode {
        let rows = box_len.div_ceil(columns).max(1);
        rows as f32 * cell_h + 12.0 * unit
    } else {
        box_len.max(7) as f32 * row_h + 8.0 * unit
    };

    let ptr_input = input(ui, false);
    let clicked = ui.panel_ui.list.update(area, length, false, ptr_input);
    clip(ui, Some(area));

    if grid_mode {
        for slot in 0..box_len {
            let row = slot / columns;
            let col = slot % columns;
            let cell = Rect::new(
                area.x + col as f32 * cell_w + 1.0,
                area.y + 4.0 * unit + row as f32 * cell_h - ui.panel_ui.list.offset,
                cell_w - 2.0,
                cell_h - 2.0,
            );
            if !cell.overlaps(&area) {
                continue;
            }
            let item = state.player.box_items.get(slot).and_then(Option::as_ref);
            let selected = ui
                .panel_ui
                .item
                .is_some_and(|sel| sel.container == ItemContainer::Box && sel.slot == slot)
                || ui.panel_ui.item_focus == Some((ItemContainer::Box, slot));
            draw_grid_bag_cell(ui, state, assets, net, cell, item, slot, selected);
            if let Some(item) = item {
                if clicked.is_some_and(|point| cell.contains(point)) {
                    ui.panel_ui.item_focus = Some((ItemContainer::Box, slot));
                    ui.panel_ui.item = Some(ItemSelection {
                        container: ItemContainer::Box,
                        slot,
                        template_id: item.template_id,
                    });
                    ui.panel_ui.item_align_right = false;
                    ui.panel_ui.detail = ScrollState::default();
                    ui.panel_ui.context_menu.open_rect(cell);
                    state.item_dialog_open = true;
                }
            }
        }
    } else {
        let total_rows = box_len.max(7);
        for slot in 0..total_rows {
            let top = area.y + 4.0 * unit + slot as f32 * row_h - ui.panel_ui.list.offset;
            let bounds = Rect::new(area.x, top, area.w, 46.0);
            if !bounds.overlaps(&area) {
                continue;
            }
            let item = state.player.box_items.get(slot).and_then(Option::as_ref);
            let selected = ui
                .panel_ui
                .item
                .is_some_and(|sel| sel.container == ItemContainer::Box && sel.slot == slot)
                || ui.panel_ui.item_focus == Some((ItemContainer::Box, slot));
            let row_bounds = draw_rich_item_row(
                ui, state, assets, net, area, top, item, false, selected, None, true,
            );
            if let Some(item) = item {
                if clicked.is_some_and(|point| row_bounds.contains(point)) {
                    ui.panel_ui.item_focus = Some((ItemContainer::Box, slot));
                    ui.panel_ui.item = Some(ItemSelection {
                        container: ItemContainer::Box,
                        slot,
                        template_id: item.template_id,
                    });
                    ui.panel_ui.item_align_right = false;
                    ui.panel_ui.detail = ScrollState::default();
                    ui.panel_ui.context_menu.open_rect(row_bounds);
                    state.item_dialog_open = true;
                }
            }
        }
    }

    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
}

/// Shared equipment + bag body used by the Right Chest/Shop panel (`align_right = true`)
/// and narrow-screen Chest/Shop inventory tab (`align_right = false`). Respects `grid_inventory`.
pub(super) fn draw_box_equipment_and_bag(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    content: Rect,
    unit: f32,
    align_right: bool,
) {
    let equip_len = state.player.equipment.len();
    let bag_len = state.player.inventory.len();
    let grid_mode = state.mod_config.grid_inventory;
    let columns = 5usize;
    let row_h = 48.0 * unit;
    let cell_w = content.w / columns as f32;
    let cell_h = 48.0 * unit;
    let length = if grid_mode {
        let bag_rows = bag_len.div_ceil(columns);
        equip_len as f32 * row_h + bag_rows as f32 * cell_h + 14.0 * unit
    } else {
        (equip_len + bag_len).max(7) as f32 * row_h + 8.0 * unit
    };

    let ptr_input = input(ui, false);
    let (click, offset) = if align_right {
        let c = ui
            .panel_ui
            .box_right_list
            .update(content, length, false, ptr_input);
        (c, ui.panel_ui.box_right_list.offset)
    } else {
        let c = ui.panel_ui.list.update(content, length, false, ptr_input);
        (c, ui.panel_ui.list.offset)
    };

    clip(ui, Some(content));

    // 1. Equipped body rows
    for slot in 0..equip_len {
        let top = content.y + 4.0 * unit + slot as f32 * row_h - offset;
        let row = Rect::new(content.x, top, content.w, 46.0);
        if !row.overlaps(&content) {
            continue;
        }
        let item = state.player.equipment.get(slot).and_then(Option::as_ref);
        let selected = ui
            .panel_ui
            .item
            .is_some_and(|sel| sel.container == ItemContainer::Equipment && sel.slot == slot)
            || ui.panel_ui.item_focus == Some((ItemContainer::Equipment, slot));
        let row_bounds = draw_rich_item_row(
            ui, state, assets, net, content, top, item, true, selected, None, false,
        );
        if let Some(item) = item {
            if click.is_some_and(|point| row_bounds.contains(point)) {
                ui.panel_ui.item_focus = Some((ItemContainer::Equipment, slot));
                ui.panel_ui.shop = None;
                ui.panel_ui.item = Some(ItemSelection {
                    container: ItemContainer::Equipment,
                    slot,
                    template_id: item.template_id,
                });
                ui.panel_ui.item_align_right = align_right;
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open_rect(row_bounds);
                state.item_dialog_open = true;
            }
        }
    }

    // 2. Bag items (5-column Grid when `grid_inventory`, else List)
    if grid_mode {
        let bag_top = content.y + 4.0 * unit + equip_len as f32 * row_h + 4.0 * unit;
        for bag_slot in 0..bag_len {
            let r = bag_slot / columns;
            let c = bag_slot % columns;
            let cell = Rect::new(
                content.x + c as f32 * cell_w + 1.0,
                bag_top + r as f32 * cell_h - offset,
                cell_w - 2.0,
                cell_h - 2.0,
            );
            if !cell.overlaps(&content) {
                continue;
            }
            let item = state
                .player
                .inventory
                .get(bag_slot)
                .and_then(Option::as_ref);
            let selected = ui
                .panel_ui
                .item
                .is_some_and(|sel| sel.container == ItemContainer::Bag && sel.slot == bag_slot)
                || ui.panel_ui.item_focus == Some((ItemContainer::Bag, bag_slot));
            draw_grid_bag_cell(ui, state, assets, net, cell, item, bag_slot, selected);
            if let Some(item) = item {
                if click.is_some_and(|point| cell.contains(point)) {
                    ui.panel_ui.item_focus = Some((ItemContainer::Bag, bag_slot));
                    ui.panel_ui.shop = None;
                    ui.panel_ui.item = Some(ItemSelection {
                        container: ItemContainer::Bag,
                        slot: bag_slot,
                        template_id: item.template_id,
                    });
                    ui.panel_ui.item_align_right = align_right;
                    ui.panel_ui.detail = ScrollState::default();
                    ui.panel_ui.context_menu.open_rect(cell);
                    state.item_dialog_open = true;
                }
            }
        }
    } else {
        let total_bag_rows = (equip_len + bag_len).max(7).saturating_sub(equip_len);
        for bag_slot in 0..total_bag_rows {
            let row_idx = equip_len + bag_slot;
            let top = content.y + 4.0 * unit + row_idx as f32 * row_h - offset;
            let row = Rect::new(content.x, top, content.w, 46.0);
            if !row.overlaps(&content) {
                continue;
            }
            let item = state
                .player
                .inventory
                .get(bag_slot)
                .and_then(Option::as_ref);
            let selected = ui
                .panel_ui
                .item
                .is_some_and(|sel| sel.container == ItemContainer::Bag && sel.slot == bag_slot)
                || ui.panel_ui.item_focus == Some((ItemContainer::Bag, bag_slot));
            let row_bounds = draw_rich_item_row(
                ui,
                state,
                assets,
                net,
                content,
                top,
                item,
                false,
                selected,
                (bag_slot < bag_len).then_some(bag_slot),
                true,
            );
            if let Some(item) = item {
                if click.is_some_and(|point| row_bounds.contains(point)) {
                    ui.panel_ui.item_focus = Some((ItemContainer::Bag, bag_slot));
                    ui.panel_ui.shop = None;
                    ui.panel_ui.item = Some(ItemSelection {
                        container: ItemContainer::Bag,
                        slot: bag_slot,
                        template_id: item.template_id,
                    });
                    ui.panel_ui.item_align_right = align_right;
                    ui.panel_ui.detail = ScrollState::default();
                    ui.panel_ui.context_menu.open_rect(row_bounds);
                    state.item_dialog_open = true;
                }
            }
        }
    }

    clip(ui, None);
    scroll_arrows(ui, assets, content, offset, length, unit);
}

/// Right-side `"Trang bị"` dual panel paired with `ActivePanel::Box` (exact C# `Panel.cs:setTypeBodyOnly`).
pub(super) fn draw_box_right_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    bounds: Rect,
) {
    let unit = 1.0_f32;
    let footer_h = 30.0 * unit;
    let header = Rect::new(bounds.x + 2.0, 0.0, bounds.w - 4.0, 100.0);
    let subheader = Rect::new(bounds.x + 3.0, 100.0, bounds.w - 6.0, 56.0);
    let footer = Rect::new(
        bounds.x + 3.0,
        bounds.h - footer_h,
        bounds.w - 6.0,
        footer_h,
    );
    let content = Rect::new(
        bounds.x + 4.0,
        160.0,
        bounds.w - 8.0,
        (footer.y - 162.0).max(48.0),
    );

    draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, BORDER);
    draw_rectangle(bounds.x + 3.0, 0.0, bounds.w - 6.0, bounds.h - 3.0, LIST);
    draw_rectangle(header.x, header.y, header.w, header.h, HEADER);

    clip(ui, Some(header));
    if let Some(avatar) = state.head_avatars.get(&state.effective_player_head()).copied() {
        portrait(
            ui,
            assets,
            net,
            avatar,
            Rect::new(bounds.x + 2.0, 0.0, 100.0, 100.0),
            true,
        );
    }
    let left = bounds.x + 116.0;
    clip(
        ui,
        Some(Rect::new(left, 0.0, bounds.right() - left - 6.0, 100.0)),
    );
    text(
        ui,
        &state.player.name,
        vec2(left, 6.0),
        18.0,
        true,
        WHITE,
        0,
    );
    text(ui, "Thể lực", vec2(left, 29.0), 15.0, true, YELLOW, 0);
    let bar_x = left + 70.0;
    let bar_w = (bounds.right() - bar_x - 16.0).clamp(64.0, 122.0);
    let bar_rect = Rect::new(bar_x, 33.0, bar_w, 12.0);
    draw_ui_texture(ui, assets, "mainImage/myTexture2dMPLost", bar_rect);
    let stamina_ratio = if state.player.max_stamina > 0 {
        (f32::from(state.player.stamina) / f32::from(state.player.max_stamina)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if let Some(mp_tex) = assets
        .game_texture("mainImage/myTexture2dMP")
        .filter(|_| stamina_ratio > 0.0)
    {
        draw_texture_ex(
            &mp_tex.texture,
            bar_rect.x,
            bar_rect.y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(
                    0.0,
                    0.0,
                    mp_tex.texture.width() * stamina_ratio,
                    mp_tex.texture.height(),
                )),
                dest_size: Some(vec2(bar_rect.w * stamina_ratio, bar_rect.h)),
                ..Default::default()
            },
        );
    }
    let level_text = state.player_level_text();
    let power_y = if !level_text.is_empty() {
        text(ui, &level_text, vec2(left, 52.0), 15.0, true, YELLOW, 0);
        74.0
    } else {
        54.0
    };
    text(
        ui,
        &format!("Sức mạnh: {}", format_number_vi(state.player.power)),
        vec2(left, power_y),
        15.0,
        true,
        YELLOW,
        0,
    );
    clip(ui, None);

    draw_rectangle(
        subheader.x,
        subheader.y,
        subheader.w,
        subheader.h,
        rgb(15196114),
    );
    text(
        ui,
        "Trang bị",
        vec2(subheader.center().x, subheader.y + 18.0),
        20.0,
        true,
        Color::from_rgba(62, 34, 14, 255),
        2,
    );
    draw_rectangle(
        content.x,
        content.y - 4.0,
        content.w,
        2.0,
        Color::from_rgba(183, 102, 32, 255),
    );

    draw_box_equipment_and_bag(ui, state, assets, net, content, unit, true);
    draw_currency_footer(ui, state, assets, footer, unit);
    ui.capture_pointer(bounds);
}

#[cfg(test)]
mod van_hon_phien_tooltip_tests {
    use super::*;

    fn make_item(slot: usize, template_id: i16) -> ItemEntry {
        ItemEntry {
            slot,
            template_id,
            quantity: 1,
            info: String::new(),
            content: String::new(),
            options: Vec::new(),
        }
    }

    #[test]
    fn van_hon_phien_progress_dims_without_vuong_lam_and_lights_up_with_combo() {
        let mut equipment = vec![None; 9];
        equipment[8] = Some(make_item(8, crate::state::VAN_HON_PHIEN_BANNER_TEMPLATE_ID));

        let (active, style, detail) = van_hon_phien_progress_detail(&equipment, 3_250);
        assert!(!active);
        assert_eq!(style, OptionTextStyle::Solid);
        assert!(detail.contains("CT Vương Lâm"));

        equipment[5] = Some(make_item(5, crate::state::VAN_HON_PHIEN_COSTUME_TEMPLATE_ID));
        let (active, style, detail) = van_hon_phien_progress_detail(&equipment, 3_250);
        assert!(active);
        assert_eq!(style, OptionTextStyle::RedPurpleWave);
        assert!(detail.contains("Bậc 3/10"));
        assert!(detail.contains("+24% HP/KI/SĐ"));

        let (active, style, detail) = van_hon_phien_progress_detail(&equipment, 10_000);
        assert!(active);
        assert_eq!(style, OptionTextStyle::RainbowWave);
        assert!(detail.contains("MAX 1 VẠN HỒN"));
        assert!(detail.contains("+45% HP/KI/SĐ"));
    }
}
