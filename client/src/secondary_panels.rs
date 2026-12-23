use super::*;
use crate::state::ShopOffer;

#[cfg(test)]
#[path = "secondary_panel_ui_tests.rs"]
mod tests;

const ROW_HEIGHT: f32 = 48.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct ShopSelection {
    tab: usize,
    slot: usize,
    template_id: i16,
    shop_type: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ShopActionKind {
    Standard,
    AutoBuyPrompt,
    StopAutoBuy,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ShopAction {
    caption: String,
    purchase_type: i8,
    item_id: i16,
    kind: ShopActionKind,
}

fn shop_actions(shop_type: u8, slot: usize, offer: &ShopOffer) -> Vec<ShopAction> {
    if offer.template_id < 0 {
        return Vec::new();
    }
    let mut actions = Vec::new();
    let mut add = |caption: String, purchase_type, item_id| {
        actions.push(ShopAction {
            caption,
            purchase_type,
            item_id,
            kind: ShopActionKind::Standard,
        });
    };
    if shop_type == 2 {
        if offer.is_own {
            add("Hủy / Nhận lại".to_owned(), 101, offer.listing_id);
            add("Nhận tiền".to_owned(), 102, offer.listing_id);
            add("Lên top".to_owned(), 105, offer.listing_id);
        } else {
            add("Mua ký gửi".to_owned(), 103, offer.listing_id);
        }
    } else if shop_type == 3 {
        if offer.special_cost > 0 {
            add(
                format!("Mua bằng\n{}", format_number_vi(offer.special_cost)),
                3,
                offer.template_id,
            );
        }
    } else if shop_type == 4 {
        if let Ok(slot) = i16::try_from(slot) {
            for (caption, purchase_type) in [("Nhận", 0), ("Xóa", 1), ("Nhận tất", 2)] {
                add(caption.to_owned(), purchase_type, slot);
            }
        }
    } else if matches!(shop_type, 0 | 1 | 8) {
        let item_id = if shop_type == 8 {
            let Ok(slot) = i16::try_from(slot) else {
                return actions;
            };
            slot
        } else {
            offer.template_id
        };
        if offer.gold_cost == 0 && offer.gem_cost == 0 {
            if offer.potential_cost > 0 {
                add(
                    format!("Học với\n{}\ntiềm năng", format_number_vi(offer.potential_cost)),
                    3,
                    item_id,
                );
            } else {
                add("Nhận\nMiễn phí".to_owned(), 0, item_id);
            }
        } else {
            if offer.gold_cost > 0 {
                add(
                    format!("Mua 1 món\n{} vàng", format_number_vi(offer.gold_cost)),
                    0,
                    item_id,
                );
            }
            if offer.gem_cost > 0 {
                add(
                    format!("Mua 1 món\n{} ngọc", format_number_vi(offer.gem_cost)),
                    1,
                    item_id,
                );
            }
        }
    }
    actions
}

fn shop_menu_actions(
    shop_type: u8,
    slot: usize,
    offer: &ShopOffer,
    auto_buy_active: bool,
) -> Vec<ShopAction> {
    let mut actions = shop_actions(shop_type, slot, offer);
    if matches!(shop_type, 0 | 1 | 3 | 8) && offer.template_id >= 0 && offer.potential_cost == 0 {
        if auto_buy_active {
            actions.push(ShopAction {
                caption: "Dừng\nAuto mua".to_owned(),
                purchase_type: 0,
                item_id: offer.template_id,
                kind: ShopActionKind::StopAutoBuy,
            });
        } else {
            let buy_options: Vec<(i8, i16)> = actions
                .iter()
                .filter(|a| a.kind == ShopActionKind::Standard && matches!(a.purchase_type, 0 | 1 | 3))
                .map(|a| (a.purchase_type, a.item_id))
                .collect();
            if buy_options.len() == 1 {
                let (purchase_type, item_id) = buy_options[0];
                actions.push(ShopAction {
                    caption: "Auto\nmua".to_owned(),
                    purchase_type,
                    item_id,
                    kind: ShopActionKind::AutoBuyPrompt,
                });
            } else {
                for (purchase_type, item_id) in buy_options {
                    let suffix = match purchase_type {
                        0 => "vàng",
                        1 => "ngọc",
                        _ => "đặc biệt",
                    };
                    actions.push(ShopAction {
                        caption: format!("Auto mua\n({suffix})"),
                        purchase_type,
                        item_id,
                        kind: ShopActionKind::AutoBuyPrompt,
                    });
                }
            }
        }
    }
    actions
}

pub(super) fn inspect_shop_offer(
    ui: &mut UiController,
    state: &mut GameState,
    tab: usize,
    slot: usize,
) -> bool {
    let Some(shop) = state.shop.as_ref() else {
        return false;
    };
    let Some(offer) = shop
        .tabs
        .get(tab)
        .and_then(|tab| tab.offers.get(slot))
        .cloned()
    else {
        return false;
    };
    if offer.template_id < 0 {
        return false;
    }
    let selection = ShopSelection {
        tab,
        slot,
        template_id: offer.template_id,
        shop_type: shop.shop_type,
    };
    state.active_panel = ActivePanel::Shop;
    ui.panel_ui.enter(ActivePanel::Shop);
    if state
        .shop
        .as_ref()
        .is_some_and(|shop| shop.active_tab != tab)
    {
        change_shop_tab(ui, state, tab);
    }
    state.shop.as_mut().unwrap().selected_offer = Some(slot);
    // Exact C# `Panel.cs:8960`: temporarily apply the shop item's appearance directly
    // onto the live player character until the shop closes.
    state.apply_shop_preview(&offer);
    ui.panel_ui.item = None;
    ui.panel_ui.shop = Some(selection);
    ui.panel_ui.detail = ScrollState::default();
    let layout = SidebarLayout::new(ui.view);
    let row_y = layout.content.y + slot as f32 * ROW_HEIGHT - ui.panel_ui.list.offset;
    ui.panel_ui.context_menu.open_rect(Rect::new(
        layout.content.x,
        row_y,
        layout.content.w,
        ROW_HEIGHT,
    ));
    state.item_dialog_open = true;
    true
}

fn change_shop_tab(ui: &mut UiController, state: &mut GameState, tab: usize) {
    let Some(shop) = state.shop.as_mut() else {
        return;
    };
    let dual = pet_ui::dual_panel_enabled(ui.view);
    let total_tabs = if dual {
        shop.tabs.len()
    } else {
        shop.tabs.len() + 1
    };
    if tab >= total_tabs || tab == shop.active_tab {
        return;
    }
    ui.panel_ui.shop_offsets.resize(total_tabs, 0.0);
    if let Some(offset) = ui.panel_ui.shop_offsets.get_mut(shop.active_tab) {
        *offset = ui.panel_ui.list.offset;
    }
    shop.active_tab = tab;
    shop.selected_offer = None;
    ui.panel_ui.shop_pointer_choice = None;
    ui.panel_ui.list.set_offset(ui.panel_ui.shop_offsets[tab]);
    close_context(ui, state);
}

pub(super) fn draw_tabs(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    layout: SidebarLayout,
) {
    let dual = pet_ui::dual_panel_enabled(ui.view);
    if state.active_panel == ActivePanel::Shop && dual {
        if let Some(shop) = state.shop.as_mut() {
            if !shop.tabs.is_empty() && shop.active_tab >= shop.tabs.len() {
                shop.active_tab = 0;
                shop.selected_offer = None;
            }
        }
    }
    let captions: Vec<_> = if state.active_panel == ActivePanel::ZoneList {
        vec!["Chọn\nkhu vực".to_owned()]
    } else {
        state.shop.as_ref().map_or_else(Vec::new, |shop| {
            let mut names: Vec<String> = shop.tabs.iter().map(|tab| tab.name.clone()).collect();
            // Exact C# Panel.cs: only append "Hành Trang" tab on narrow screens where right panel2 is absent
            if !dual {
                names.push("Hành trang".to_owned());
            }
            names
        })
    };
    let selected = state.shop.as_ref().map_or(0, |shop| shop.active_tab);
    let area = Rect::new(4.0, 104.0, layout.bounds.w - 8.0, layout.tabs[0].h);
    let mut length = 0.0;
    let tabs: Vec<_> = captions
        .iter()
        .map(|caption| {
            let label_width = caption
                .lines()
                .map(|line| width(ui, line, 16.0, false))
                .fold(0.0, f32::max);
            let step = (label_width + 20.0).clamp(80.0, area.w * 0.82);
            let tab = (length, step);
            length += step;
            tab
        })
        .collect();
    let mut activate = None;
    if state.active_panel == ActivePanel::Shop && ui.input_enabled.get() && !tabs.is_empty() {
        let delta = i32::from(is_key_pressed(KeyCode::Right)) - i32::from(is_key_pressed(KeyCode::Left));
        if delta != 0 {
            let index = (selected as i32 + delta).rem_euclid(tabs.len() as i32) as usize;
            let (start, step) = tabs[index];
            ui.panel_ui.tabs.reveal(start, step, area.w, length);
            activate = Some(index);
        }
    }
    let tab_input = input(ui, true);
    let click = ui.panel_ui.tabs.update(area, length, true, tab_input);
    let left = area.x + ((area.w - length) * 0.5).max(0.0) - ui.panel_ui.tabs.offset;
    clip(ui, Some(area));
    for (index, (caption, (start, step))) in captions.iter().zip(tabs).enumerate() {
        let rect = Rect::new(left + start, area.y, step - 2.0, area.h - 3.0);
        if !rect.overlaps(&area) {
            continue;
        }
        draw_tab(
            ui,
            assets,
            rect,
            caption,
            state.active_panel == ActivePanel::ZoneList || index == selected,
            1.0,
        );
        let hit_left = rect.x.max(area.x);
        let hit_width = rect.right().min(area.right()) - hit_left;
        let hit = Rect::new(hit_left, rect.y, hit_width, rect.h);
        if click.is_some_and(|point| hit.contains(point)) && ui.pointer_tapped(hit) {
            activate = Some(index);
        }
    }
    clip(ui, None);
    if length > area.w {
        let thumb_width = area.w * area.w / length;
        let y = area.bottom() - 2.0;
        draw_rectangle(area.x, y, area.w, 2.0, SEPARATOR);
        draw_rectangle(
            area.x + ui.panel_ui.tabs.offset * area.w / length,
            y,
            thumb_width,
            2.0,
            HEADER,
        );
    }
    if state.active_panel == ActivePanel::Shop {
        if let Some(index) = activate {
            change_shop_tab(ui, state, index);
        }
    }
}

fn row_at(area: Rect, index: usize, offset: f32) -> Rect {
    Rect::new(
        area.x,
        area.y + index as f32 * ROW_HEIGHT - offset,
        area.w,
        ROW_HEIGHT - 2.0,
    )
}

fn navigate_row(
    current: Option<usize>,
    count: usize,
    delta: i32,
    edge: Option<bool>,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    if let Some(last) = edge {
        return Some(if last { count - 1 } else { 0 });
    }
    if delta == 0 {
        return current.filter(|index| *index < count);
    }
    let current = current.map_or(if delta > 0 { -1 } else { count as i64 }, |index| {
        index.min(count - 1) as i64
    });
    Some((current + i64::from(delta)).clamp(0, count as i64 - 1) as usize)
}

fn keyboard_list(
    ui: &mut UiController,
    current: Option<usize>,
    count: usize,
    area: Rect,
) -> (Option<usize>, bool) {
    if !ui.input_enabled.get() {
        return (current, false);
    }
    let page = (area.h / ROW_HEIGHT).floor().max(1.0) as i32;
    let delta = i32::from(is_key_pressed(KeyCode::Down)) - i32::from(is_key_pressed(KeyCode::Up))
        + page
            * (i32::from(is_key_pressed(KeyCode::PageDown))
                - i32::from(is_key_pressed(KeyCode::PageUp)));
    let edge = if is_key_pressed(KeyCode::Home) {
        Some(false)
    } else if is_key_pressed(KeyCode::End) {
        Some(true)
    } else {
        None
    };
    let selected = navigate_row(current, count, delta, edge);
    if selected != current {
        if let Some(index) = selected {
            let top = index as f32 * ROW_HEIGHT;
            let offset = ui.panel_ui.list.offset;
            if top < offset {
                ui.panel_ui.list.set_offset(top);
            } else if top + ROW_HEIGHT > offset + area.h {
                ui.panel_ui.list.set_offset(top + ROW_HEIGHT - area.h);
            }
        }
    }
    (
        selected,
        selected.is_some() && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)),
    )
}

fn change_zone(state: &mut GameState, net: &mut NetworkSession, index: usize) -> bool {
    let Some(zone) = state.zones.get(index) else {
        return false;
    };
    if state.player.hp <= 0 || state.map.is_loading {
        return false;
    }
    if !net.send(build_change_zone(zone.zone_id as i8)) {
        state.push_log("Chưa gửi được yêu cầu đổi khu: mất kết nối.");
        return false;
    }
    state.active_panel = ActivePanel::None;
    true
}

pub(super) fn draw_zones(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let area = layout.content;
    if let Some(request) = state.zone_list_request {
        if request.is_waiting() {
            draw_list_status(ui, area, "Đang tải danh sách khu…");
        } else {
            draw_list_status(ui, area, "Chưa tải được danh sách khu.");
            let retry = Rect::new(area.center().x - 60.0, area.y + 46.0, 120.0, 34.0);
            if ui.button(retry, "Thử lại", rgb(0x9a581e)) {
                request_zone_list_for_menu(state, net);
            }
        }
        return;
    }
    if state.zones.is_empty() {
        draw_list_status(ui, area, "Hiện chưa có khu vực.");
        return;
    }
    let length = state.zones.len() as f32 * ROW_HEIGHT;
    let list_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, list_input);
    let (selected, fire) = keyboard_list(ui, ui.panel_ui.zone_row, state.zones.len(), area);
    ui.panel_ui.zone_row = selected;
    let mut activate = if fire { selected } else { None };
    clip(ui, Some(area));
    for (index, zone) in state.zones.iter().enumerate() {
        let row = row_at(area, index, ui.panel_ui.list.offset);
        if !row.overlaps(&area) {
            continue;
        }
        draw_list_row_card(
            Rect::new(row.x + 72.0, row.y, row.w - 72.0, row.h),
            rgb(if selected == Some(index) {
                16383818
            } else {
                15196114
            }),
        );
        draw_rectangle(
            row.x,
            row.y,
            68.0,
            row.h,
            rgb(match zone.status {
                0 => 43520,
                1 => 14743570,
                _ => 14155776,
            }),
        );
        text(
            ui,
            &zone.zone_id.to_string(),
            vec2(row.x + 34.0, row.y + 12.0),
            16.0,
            false,
            rgb(if zone.status == 1 { 5592405 } else { 16776960 }),
            2,
        );
        text(
            ui,
            &format!("{}/{}", zone.current_players, zone.max_players),
            vec2(row.x + 82.0, row.y + 12.0),
            16.0,
            false,
            GREEN_INK,
            0,
        );
        if let Some(ranks) = &zone.ranks {
            for (rank_index, (name, rank)) in ranks.iter().enumerate() {
                text(
                    ui,
                    &format!("{name}(Top {rank})"),
                    vec2(row.right() - 4.0, row.y + 2.0 + rank_index as f32 * 20.0),
                    16.0,
                    false,
                    rgb(5592405),
                    1,
                );
            }
        }
        if click.is_some_and(|point| row.contains(point)) {
            ui.panel_ui.zone_row = Some(index);
            activate = Some(index);
        }
    }
    clip(ui, None);
    scrollbar(ui, area, ui.panel_ui.list.offset, length, 1.0);
    if let Some(index) = activate {
        ui.panel_ui.zone_row = Some(index);
        ui.panel_ui.zone_pointer_choice = None;
        change_zone(state, net, index);
    }
}

fn draw_list_status(ui: &UiController, area: Rect, notice: &str) {
    text(ui, notice, vec2(area.center().x, area.y + 18.0), 16.0, true, INK, 2);
}

pub(super) fn draw_shop(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let Some(shop) = state.shop.as_ref() else {
        draw_list_status(ui, layout.content, "Đang chờ dữ liệu cửa hàng…");
        return;
    };
    if !pet_ui::dual_panel_enabled(ui.view) && shop.active_tab == shop.tabs.len() {
        inventory_ui::draw_box_equipment_and_bag(
            ui,
            state,
            assets,
            net,
            layout.content,
            layout.unit,
            false,
        );
        return;
    }
    let Some(tab) = shop.tabs.get(shop.active_tab) else {
        draw_list_status(ui, layout.content, "Cửa hàng hiện chưa có mặt hàng.");
        return;
    };
    let mut area = layout.content;
    if shop.shop_type == 2 && tab.page_count > 1 && shop.active_tab < 4 {
        let cur_page = state
            .consignment_pages
            .get(shop.active_tab)
            .copied()
            .unwrap_or(0);
        let max_page = tab.page_count;
        let tab_idx = shop.active_tab as i8;
        let bar_h = 30.0 * layout.unit;
        let prev = Rect::new(
            area.x,
            area.y,
            64.0 * layout.unit,
            bar_h - 2.0 * layout.unit,
        );
        let next = Rect::new(
            area.right() - 64.0 * layout.unit,
            area.y,
            64.0 * layout.unit,
            bar_h - 2.0 * layout.unit,
        );
        draw_rectangle(prev.x, prev.y, prev.w, prev.h, rgb(0x6c5942));
        text(
            ui,
            "< Trước",
            vec2(prev.center().x, prev.y + 5.0 * layout.unit),
            13.0 * layout.unit,
            true,
            WHITE,
            2,
        );
        draw_rectangle(next.x, next.y, next.w, next.h, rgb(0x6c5942));
        text(
            ui,
            "Sau >",
            vec2(next.center().x, next.y + 5.0 * layout.unit),
            13.0 * layout.unit,
            true,
            WHITE,
            2,
        );
        text(
            ui,
            &format!("Trang {}/{}", cur_page + 1, max_page),
            vec2(area.center().x, area.y + 5.0 * layout.unit),
            14.0 * layout.unit,
            true,
            INK,
            2,
        );
        if ui.pointer_tapped(prev) && cur_page > 0 {
            let _ = net.send(build_consignment_page(tab_idx, (cur_page - 1) as i8));
        } else if ui.pointer_tapped(next)
            && cur_page + 1 < max_page
        {
            let _ = net.send(build_consignment_page(tab_idx, (cur_page + 1) as i8));
        }
        area = Rect::new(area.x, area.y + bar_h, area.w, (area.h - bar_h).max(40.0));
    }
    if tab.offers.is_empty() {
        draw_list_status(ui, area, "Mục này hiện chưa có mặt hàng.");
        return;
    }
    let length = tab.offers.len() as f32 * ROW_HEIGHT;
    let list_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, list_input);
    let (mut selected, fire) = keyboard_list(ui, shop.selected_offer, tab.offers.len(), area);
    let active_tab = state.shop.as_ref().unwrap().active_tab;
    let shop = state.shop.as_ref().unwrap();
    let tab = &shop.tabs[shop.active_tab];
    let mut activate = if fire { selected } else { None };
    clip(ui, Some(area));
    for (index, offer) in tab.offers.iter().enumerate() {
        let row = row_at(area, index, ui.panel_ui.list.offset);
        if !row.overlaps(&area) {
            continue;
        }
        let highlighted = selected == Some(index);
        draw_rectangle(
            row.x,
            row.y,
            48.0,
            row.h,
            rgb(if highlighted { 9541120 } else { 9993045 }),
        );
        draw_list_row_card(
            Rect::new(row.x + 52.0, row.y, row.w - 52.0, row.h),
            rgb(if highlighted { 16383818 } else { 15196114 }),
        );
        if offer.template_id < 0 {
            continue;
        }
        let template = state.item_templates.get(&offer.template_id);
        let name = template.map_or_else(
            || format!("Vật phẩm #{}", offer.template_id),
            |template| template.name.clone(),
        );
        if let Some(template) = template {
            draw_ui_icon(
                ui,
                assets,
                net,
                template.icon_id,
                Rect::new(row.x + 4.0, row.y + 3.0, 40.0, 40.0),
            );
        }
        let upgrade = offer
            .options
            .iter()
            .find(|value| value.option_id == 72)
            .map_or(String::new(), |value| format!(" [+{}]", value.param));
        let label = Rect::new(row.x + 52.0, row.y, row.w - 52.0, row.h);
        clip(
            ui,
            Some(Rect::new(
                label.x,
                row.y.max(area.y),
                label.w,
                row.bottom().min(area.bottom()) - row.y.max(area.y),
            )),
        );
        text(
            ui,
            &format!("{name}{upgrade}"),
            vec2(label.x + 10.0, row.y + 3.0),
            15.5,
            true,
            Color::from_rgba(68, 34, 10, 255),
            0,
        );
        if let Some(value) = offer
            .options
            .first()
            .filter(|value| !matches!(value.option_id, 102 | 107))
        {
            text(
                ui,
                &state.format_option(value),
                vec2(label.x + 10.0, row.y + 23.0),
                14.5,
                true,
                rgb(0x1866D6),
                0,
            );
        }
        let prices: Vec<_> = if shop.shop_type == 3 {
            vec![(offer.special_cost, None, Some(offer.icon_id))]
        } else {
            [
                (offer.gold_cost, Some("mainImage/myTexture2dimgMoney"), None),
                (
                    offer.gem_cost,
                    Some("mainImage/myTexture2dimgDiamond"),
                    None,
                ),
            ]
            .into_iter()
            .filter(|price| price.0 > 0)
            .collect()
        };
        for (price_index, (amount, image, icon_id)) in prices.iter().enumerate() {
            let top = row.y + price_index as f32 * 22.0;
            draw_rectangle(
                row.right() - 114.0,
                top,
                114.0,
                22.0,
                rgb(if highlighted { 16383818 } else { 15196114 }),
            );
            if let Some(image) = image {
                draw_ui_texture(
                    ui,
                    assets,
                    image,
                    Rect::new(row.right() - 26.0, top + 4.0, 20.0, 18.0),
                );
            }
            if let Some(icon_id) = icon_id {
                draw_ui_icon(
                    ui,
                    assets,
                    net,
                    *icon_id,
                    Rect::new(row.right() - 28.0, top, 24.0, 24.0),
                );
            }
            let price_color = if shop.shop_type == 3 {
                0x234f90
            } else if *image == Some("mainImage/myTexture2dimgDiamond") {
                0x006433
            } else {
                0x754c00
            };
            text(
                ui,
                &native_money(*amount),
                vec2(row.right() - 32.0, top + 2.0),
                16.0,
                true,
                rgb(price_color),
                1,
            );
        }
        clip(ui, Some(area));
        if offer.quantity > 1 {
            text(
                ui,
                &format_number_vi(offer.quantity),
                vec2(row.x + 48.0, row.y + 26.0),
                16.0,
                false,
                YELLOW,
                1,
            );
        }
        if offer.is_new && state.tick % 10 > 5 {
            draw_ui_texture(
                ui,
                assets,
                "mainImage/new",
                Rect::new(row.x + 6.0, row.y + 30.0, 36.0, 16.0),
            );
        }
        if click.is_some_and(|point| row.contains(point)) {
            selected = Some(index);
            ui.panel_ui.shop_pointer_choice = Some((active_tab, index));
            activate = Some(index);
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, 1.0);
    state.shop.as_mut().unwrap().selected_offer = selected;
    if let Some(slot) = activate {
        let tab = state.shop.as_ref().unwrap().active_tab;
        inspect_shop_offer(ui, state, tab, slot);
    }
}

fn buy_selected(
    state: &mut GameState,
    net: &mut NetworkSession,
    selected: ShopSelection,
    action_index: usize,
) -> bool {
    let offer = state
        .shop
        .as_ref()
        .filter(|shop| shop.shop_type == selected.shop_type && shop.active_tab == selected.tab)
        .and_then(|shop| shop.tabs.get(selected.tab))
        .and_then(|tab| tab.offers.get(selected.slot))
        .filter(|offer| offer.template_id == selected.template_id);
    let Some(offer) = offer.cloned() else {
        return false;
    };
    let auto_buy_active = state.mod_config.auto_buy.is_some();
    let actions = shop_menu_actions(selected.shop_type, selected.slot, &offer, auto_buy_active);
    let Some(action) = actions.get(action_index) else {
        return false;
    };
    match action.kind {
        ShopActionKind::StopAutoBuy => {
            crate::auto_items::stop_auto_buy(state, Some("Đã dừng Auto mua"));
            return true;
        }
        ShopActionKind::AutoBuyPrompt => {
            let item_name = state
                .item_templates
                .get(&offer.template_id)
                .map_or_else(
                    || format!("Vật phẩm #{}", offer.template_id),
                    |tpl| tpl.name.clone(),
                );
            state.typed_input = Some(crate::state::TypedInputForm {
                title: format!("Auto mua: {item_name}"),
                fields: vec![crate::state::TypedInputField {
                    label: "Nhập số lượng mua (1 - 9999)".to_owned(),
                    kind: 0,
                    value: "10".to_owned(),
                }],
                active_field: 0,
                submit_action: crate::state::TypedInputAction::AutoBuyShop {
                    purchase_type: action.purchase_type,
                    item_id: action.item_id,
                    item_name,
                },
            });
            crate::mobile_touch::reopen_os_keyboard(state);
            return true;
        }
        ShopActionKind::Standard => {}
    }
    let packet = match action.purchase_type {
        101 => build_consignment_claim(1, action.item_id),
        102 => build_consignment_claim(2, action.item_id),
        103 => build_consignment_buy(action.item_id),
        105 => build_consignment_bump(action.item_id),
        _ => build_buy_shop_item(action.purchase_type, action.item_id),
    };
    if !net.send(packet) {
        state.push_log("Chưa gửi được yêu cầu mua: mất kết nối.");
        return false;
    }
    true
}

pub(super) fn draw_shop_detail(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    if state.pending_sale.is_some() {
        draw_sale_confirmation(ui, state, net);
        return;
    }
    if state.consignment_draft.is_some() {
        draw_consignment_draft(ui, state, net);
        return;
    }
    if ui.panel_ui.item.is_some() {
        inventory_ui::draw_item_detail(ui, state, assets, net);
        return;
    }
    let Some(selected) = ui.panel_ui.shop else {
        return;
    };
    let offer = state
        .shop
        .as_ref()
        .filter(|shop| shop.shop_type == selected.shop_type && shop.active_tab == selected.tab)
        .and_then(|shop| shop.tabs.get(selected.tab))
        .and_then(|tab| tab.offers.get(selected.slot))
        .filter(|offer| offer.template_id == selected.template_id)
        .cloned();
    let Some(offer) = offer else {
        close_context(ui, state);
        return;
    };
    let actions = shop_menu_actions(
        selected.shop_type,
        selected.slot,
        &offer,
        state.mod_config.auto_buy.is_some(),
    );
    let captions: Vec<_> = actions
        .iter()
        .map(|action| action.caption.clone())
        .collect();
    let item = ItemEntry {
        template_id: offer.template_id,
        quantity: offer.quantity,
        options: offer.options.clone(),
        ..Default::default()
    };
    match inventory_ui::draw_item_popup(ui, state, assets, net, &item, &captions) {
        Some(ContextMenuEvent::Dismiss) => close_context(ui, state),
        Some(ContextMenuEvent::Action(index)) => {
            if buy_selected(state, net, selected, index) {
                close_context(ui, state);
            }
        }
        _ => {}
    }
}

fn draw_consignment_draft(ui: &mut UiController, state: &mut GameState, net: &mut NetworkSession) {
    let Some(mut draft) = state.consignment_draft.take() else {
        return;
    };
    let layout = SidebarLayout::new(ui.view);
    let u = layout.unit;
    let box_w = 300.0 * u;
    let box_h = 228.0 * u;
    let popup_x = if pet_ui::dual_panel_enabled(ui.view) {
        (ui.view.width - box_w) * 0.5
    } else {
        (layout.bounds.right() + 8.0).min(ui.view.width - box_w - 8.0)
    };
    let popup = Rect::new(popup_x, layout.content.y + 12.0 * u, box_w, box_h);
    ui.capture_pointer(popup);
    draw_rectangle(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        Color::from_rgba(24, 24, 24, 240),
    );
    draw_rectangle_lines(popup.x, popup.y, popup.w, popup.h, 2.0, rgb(0x9f8a4e));
    text(
        ui,
        &format!("Ký gửi: {}", draft.item_name),
        popup.point() + vec2(12.0 * u, 10.0 * u),
        15.0 * u,
        true,
        YELLOW,
        0,
    );
    let half = (popup.w - 32.0 * u) * 0.5;
    let gold_btn = Rect::new(popup.x + 12.0 * u, popup.y + 38.0 * u, half, 26.0 * u);
    let gem_btn = Rect::new(gold_btn.right() + 8.0 * u, gold_btn.y, half, 26.0 * u);
    draw_rectangle(
        gold_btn.x,
        gold_btn.y,
        gold_btn.w,
        gold_btn.h,
        if draft.money_type == 0 {
            rgb(0x2d5a2e)
        } else {
            rgb(0x4a4a4a)
        },
    );
    text(
        ui,
        "Bán bằng Vàng",
        vec2(gold_btn.center().x, gold_btn.y + 4.0 * u),
        13.0 * u,
        true,
        WHITE,
        2,
    );
    draw_rectangle(
        gem_btn.x,
        gem_btn.y,
        gem_btn.w,
        gem_btn.h,
        if draft.money_type == 1 {
            rgb(0x2d5a2e)
        } else {
            rgb(0x4a4a4a)
        },
    );
    text(
        ui,
        "Bán bằng Ngọc",
        vec2(gem_btn.center().x, gem_btn.y + 4.0 * u),
        13.0 * u,
        true,
        WHITE,
        2,
    );
    if ui.pointer_tapped(gold_btn) {
        draft.money_type = 0;
    } else if ui.pointer_tapped(gem_btn) {
        draft.money_type = 1;
    }
    let kb_active = ui.input_enabled.get() && !state.chat_input_open;
    if kb_active && is_key_pressed(KeyCode::Tab) {
        draft.active_field = 1 - draft.active_field;
    }
    for (idx, (label, buf)) in [
        ("Giá bán:", &mut draft.price_text),
        (
            &format!("Số lượng (1..{}):", draft.max_qty),
            &mut draft.qty_text,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let fy = popup.y + (72.0 + idx as f32 * 52.0) * u;
        text(
            ui,
            label,
            vec2(popup.x + 12.0 * u, fy),
            13.0 * u,
            false,
            WHITE,
            0,
        );
        let rect = Rect::new(
            popup.x + 12.0 * u,
            fy + 18.0 * u,
            popup.w - 24.0 * u,
            26.0 * u,
        );
        if ui.capture_pointer(rect) && is_mouse_button_pressed(MouseButton::Left) {
            draft.active_field = idx;
        }
        let focused = draft.active_field == idx;
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, WHITE);
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if focused { 2.0 } else { 1.0 },
            if focused { YELLOW } else { BORDER },
        );
        if focused && kb_active {
            while let Some(ch) = get_char_pressed() {
                if ch == crate::text_edit::IME_BACKSPACE_CHAR {
                    buf.pop();
                } else if ch.is_ascii_digit() && buf.len() < 12 {
                    buf.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                buf.pop();
            }
        }
        let shown = if focused {
            format!("{buf}_")
        } else {
            buf.clone()
        };
        text(
            ui,
            &shown,
            vec2(rect.x + 6.0 * u, rect.y + 4.0 * u),
            13.0 * u,
            false,
            INK,
            0,
        );
    }
    let yes = Rect::new(
        popup.x + 12.0 * u,
        popup.bottom() - 38.0 * u,
        half,
        28.0 * u,
    );
    let no = Rect::new(yes.right() + 8.0 * u, yes.y, half, 28.0 * u);
    draw_rectangle(yes.x, yes.y, yes.w, yes.h, rgb(0x2d5a2e));
    text(
        ui,
        "Đăng bán",
        vec2(yes.center().x, yes.y + 5.0 * u),
        14.0 * u,
        true,
        WHITE,
        2,
    );
    draw_rectangle(no.x, no.y, no.w, no.h, rgb(0x6b2d2d));
    text(
        ui,
        "Hủy",
        vec2(no.center().x, no.y + 5.0 * u),
        14.0 * u,
        true,
        WHITE,
        2,
    );
    let submit = (ui.pointer_tapped(yes))
        || (kb_active && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)));
    let cancel = (ui.pointer_tapped(no))
        || (kb_active && is_key_pressed(KeyCode::Escape));
    if submit {
        let price = draft.price_text.parse::<i64>().unwrap_or(0);
        let qty = draft
            .qty_text
            .parse::<i32>()
            .unwrap_or(1)
            .clamp(1, draft.max_qty.max(1));
        if price > 0 {
            let _ = net.send(crate::protocol::build_consignment_list(
                draft.slot,
                draft.money_type,
                price,
                qty,
            ));
        } else {
            state.push_info_toast("Giá bán phải lớn hơn 0.".to_owned());
            state.consignment_draft = Some(draft);
        }
    } else if !cancel {
        state.consignment_draft = Some(draft);
    }
}

fn draw_sale_confirmation(ui: &mut UiController, state: &mut GameState, net: &mut NetworkSession) {
    let Some(pending) = state.pending_sale.clone() else {
        return;
    };
    let layout = SidebarLayout::new(ui.view);
    let box_w = 290.0 * layout.unit;
    let box_h = 150.0 * layout.unit;
    let popup_x = if pet_ui::dual_panel_enabled(ui.view) {
        (ui.view.width - box_w) * 0.5
    } else {
        (layout.bounds.right() + 8.0).min(ui.view.width - box_w - 8.0)
    };
    let popup = Rect::new(popup_x, layout.content.y + 12.0 * layout.unit, box_w, box_h);
    ui.capture_pointer(popup);
    draw_rectangle(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        Color::from_rgba(24, 24, 24, 240),
    );
    draw_rectangle_lines(popup.x, popup.y, popup.w, popup.h, 2.0, rgb(0x9f8a4e));
    text(
        ui,
        "Xác nhận bán",
        popup.point() + vec2(12.0 * layout.unit, 10.0 * layout.unit),
        16.0 * layout.unit,
        true,
        YELLOW,
        0,
    );
    let wrapped = lines(
        ui,
        &pending.info,
        popup.w - 24.0 * layout.unit,
        14.0 * layout.unit,
        false,
    );
    for (idx, line) in wrapped.iter().take(3).enumerate() {
        text(
            ui,
            line,
            popup.point() + vec2(12.0 * layout.unit, (36.0 + idx as f32 * 18.0) * layout.unit),
            14.0 * layout.unit,
            false,
            WHITE,
            0,
        );
    }
    let half = (popup.w - 40.0 * layout.unit) * 0.5;
    let yes = Rect::new(
        popup.x + 16.0 * layout.unit,
        popup.bottom() - 40.0 * layout.unit,
        half,
        28.0 * layout.unit,
    );
    let no = Rect::new(yes.right() + 8.0 * layout.unit, yes.y, half, yes.h);
    draw_rectangle(yes.x, yes.y, yes.w, yes.h, rgb(0x2d5a2e));
    text(
        ui,
        "Đồng ý",
        vec2(yes.center().x, yes.y + 4.0 * layout.unit),
        15.0 * layout.unit,
        true,
        WHITE,
        2,
    );
    draw_rectangle(no.x, no.y, no.w, no.h, rgb(0x6b2d2d));
    text(
        ui,
        "Hủy",
        vec2(no.center().x, no.y + 4.0 * layout.unit),
        15.0 * layout.unit,
        true,
        WHITE,
        2,
    );
    let kb_active = ui.input_enabled.get() && !state.chat_input_open;
    if (ui.pointer_tapped(yes))
        || (kb_active && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)))
    {
        // Port of `Panel.cs:10669` -> `Service.gI().saleItem(1, type, id)` (confirm sell).
        if net.send(build_sale_item(1, pending.item_type, pending.slot)) {
            state.pending_sale = None;
        }
    } else if (ui.pointer_tapped(no))
        || (kb_active && is_key_pressed(KeyCode::Escape))
    {
        state.pending_sale = None;
    }
}
