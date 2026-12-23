use super::{
    inventory_ui::{compare, option, special_stat_summary},
    *,
};
use crate::view::UiView;
#[path = "crystal_ui.rs"]
mod crystal_ui;

const PANEL_WIDTH: f32 = 240.0;
const ROW_HEIGHT: f32 = 24.0;
const PAGE_SIZE: usize = 20;

#[derive(Default)]
pub(super) struct CombinePanelUi {
    bag_tab: bool,
    page: usize,
    bag_scroll: ScrollState,
    staged_scroll: ScrollState,
    focused_row: Option<usize>,
    pointer_choice: Option<CombineChoice>,
    popup: Option<ItemPopup>,
    popup_opened_at: Option<crate::clock::Instant>,
    popup_scroll: ScrollState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ItemLocation {
    Bag(usize),
    Equipped(usize),
    Staged(i8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CombineChoice {
    Item(ItemLocation),
    Upgrade,
    Clear,
    Popup(ItemLocation),
}

impl ItemLocation {
    fn item(self, state: &GameState) -> Option<&ItemEntry> {
        match self {
            Self::Bag(slot) => state.player.inventory.get(slot)?,
            Self::Equipped(slot) => state.player.equipment.get(slot)?,
            Self::Staged(slot) => state.player.inventory.get(usize::try_from(slot).ok()?)?,
        }
        .as_ref()
        .filter(|item| item.quantity > 0)
    }
}

#[derive(Clone, Copy)]
struct ItemPopup {
    item: ItemLocation,
    template_id: i16,
    panel: Rect,
    anchor_y: f32,
}

#[derive(Clone, Copy, Debug)]
struct CombineLayout {
    left: Rect,
    right: Option<Rect>,
    scale: f32,
}

impl CombineLayout {
    fn new(view: UiView) -> Self {
        let mut left = SidebarLayout::new(view).bounds;
        left.w = left.w.min(view.width);
        Self {
            left,
            right: pet_ui::right_panel_bounds(view),
            scale: (left.w / PANEL_WIDTH).min(view.height / 136.0),
        }
    }
}

fn close_button_rect(layout: CombineLayout) -> Rect {
    let left_edge = layout.left.right();
    if layout.right.is_some_and(|right| right.x - left_edge >= 42.0) {
        Rect::new(left_edge + 6.0, 8.0, 34.0, 34.0)
    } else {
        let size = 17.0 * layout.scale;
        Rect::new(left_edge - size - 4.0 * layout.scale, 4.0 * layout.scale, size, size)
    }
}

pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    if state.combine.forge.mode.is_some() && state.mod_config.advanced.upgrade.is_none() {
        crystal_ui::draw(ui, state, assets, net);
        return;
    }
    state.combine.selected_bag_slots.retain(|&slot| {
        usize::try_from(slot)
            .ok()
            .and_then(|slot| state.player.inventory.get(slot))
            .and_then(Option::as_ref)
            .is_some_and(|item| item.quantity > 0)
    });
    let layout = CombineLayout::new(ui.view);
    let close = close_button_rect(layout);
    let input_before = ui.input_enabled.get();
    let pointer = input(ui, false);
    let popup_before = ui.panel_ui.combine.popup;
    let inside = layout.left.contains(pointer.pointer) || close.contains(pointer.pointer)
        || layout
            .right
            .is_some_and(|right| right.contains(pointer.pointer));
    ui.pointer_captured.set(true);
    if popup_before.is_none() && ui.panel_ui.dismiss_outside(inside, pointer) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return;
    }
    ui.input_enabled.set(input_before && popup_before.is_none());
    let unit = layout.scale;
    let dual = layout.right.is_some();
    let tabs = !dual;
    if tabs && ui.input_enabled.get() && is_key_pressed(KeyCode::Tab) {
        ui.panel_ui.combine.bag_tab = !ui.panel_ui.combine.bag_tab;
        ui.panel_ui.combine.pointer_choice = None;
    }
    let mut bag_left = tabs && ui.panel_ui.combine.bag_tab;
    draw_panel_frame(
        ui,
        state,
        assets,
        net,
        layout.left,
        unit,
        bag_left,
        layout.left.contains(close.center()),
    );
    if tabs {
        let tab_w = 56.0 * unit;
        let tab_gap = 6.0 * unit;
        let total_w = tab_w * 2.0 + tab_gap;
        let start_x = layout.left.center().x - total_w * 0.5;
        for (index, label) in ["Kết\nhợp", "Hành\nTrang"].into_iter().enumerate() {
            let button = Rect::new(
                start_x + index as f32 * (tab_w + tab_gap),
                52.5 * unit,
                tab_w,
                22.0 * unit,
            );
            if tab_button(
                ui,
                assets,
                button,
                label,
                bag_left == (index == 1),
                unit * 0.44,
            ) {
                if bag_left != (index == 1) {
                    ui.panel_ui.combine.pointer_choice = None;
                }
                bag_left = index == 1;
                ui.panel_ui.combine.bag_tab = bag_left;
            }
        }
    } else {
        draw_heading(ui, layout.left, unit, "Nâng cấp");
    }
    if bag_left {
        draw_inventory(ui, state, assets, net, layout.left, unit);
    } else {
        draw_staged_items(ui, state, assets, net, layout.left, unit);
    }
    if let Some(right) = layout.right {
        draw_panel_frame(ui, state, assets, net, right, unit, true, false);
        draw_heading(ui, right, unit, "Trang bị");
        draw_inventory(ui, state, assets, net, right, unit);
    }
    if close_button(ui, assets, close) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
    }
    ui.input_enabled.set(input_before);
    if let Some(popup) = popup_before {
        draw_item_menu(ui, state, assets, net, popup, unit);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_panel_frame(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    panel: Rect,
    unit: f32,
    inventory: bool,
    has_close_btn: bool,
) {
    // Outer frame + warm parchment body
    draw_rectangle(panel.x, panel.y, panel.w, panel.h, rgb(6702080));
    draw_rectangle(
        panel.x + unit,
        unit,
        panel.w - 2.0 * unit,
        panel.h - 2.0 * unit,
        rgb(14338484),
    );
    // Dark wood top header band (y: 1..50 * unit)
    draw_rectangle(
        panel.x + unit,
        unit,
        panel.w - 2.0 * unit,
        49.0 * unit,
        rgb(9993045),
    );
    // Subtle lighter heading band (y: 50..78 * unit)
    draw_rectangle(
        panel.x + unit,
        50.0 * unit,
        panel.w - 2.0 * unit,
        28.0 * unit,
        rgb(15196114),
    );
    draw_rectangle(
        panel.x + unit,
        50.0 * unit,
        panel.w - 2.0 * unit,
        unit,
        rgb(6702080),
    );
    draw_rectangle(
        panel.x + unit,
        78.0 * unit,
        panel.w - 2.0 * unit,
        unit,
        rgb(13524492),
    );
    let avatar = if inventory {
        state
            .head_avatars
            .get(&state.player.head)
            .copied()
            .unwrap_or(state.player.head)
    } else {
        state
            .map
            .npcs
            .iter()
            .find(|npc| i16::from(npc.template_id) == state.combine.npc_id)
            .map_or(1410, |npc| npc.avatar)
    };
    let portrait_box = Rect::new(panel.x + 4.0 * unit, 4.0 * unit, 42.0 * unit, 43.0 * unit);
    draw_rectangle(
        portrait_box.x,
        portrait_box.y,
        portrait_box.w,
        portrait_box.h,
        Color::from_rgba(52, 34, 20, 140),
    );
    draw_rectangle_lines(
        portrait_box.x,
        portrait_box.y,
        portrait_box.w,
        portrait_box.h,
        unit * 0.75,
        rgb(13524492),
    );
    portrait(
        ui,
        assets,
        net,
        avatar,
        Rect::new(
            portrait_box.x + 2.0 * unit,
            portrait_box.y + 2.0 * unit,
            portrait_box.w - 4.0 * unit,
            portrait_box.h - 4.0 * unit,
        ),
        true,
    );

    let text_left = portrait_box.right() + 6.0 * unit;
    let right_reserve = if has_close_btn { 25.0 * unit } else { 6.0 * unit };
    let text_right = (panel.right() - right_reserve).max(text_left + 20.0 * unit);
    let text_w = text_right - text_left;
    let header_clip = Rect::new(text_left, 2.0 * unit, text_w, 47.0 * unit);
    clip(ui, Some(header_clip));
    if inventory {
        let p = &state.player;
        let stats = [
            format!(
                "HP: {} / {}",
                format_number_vi(p.hp),
                format_number_vi(p.max_hp)
            ),
            format!(
                "KI: {} / {}",
                format_number_vi(p.mp),
                format_number_vi(p.max_mp)
            ),
            format!("SĐ: {}", format_number_vi(p.damage)),
            format!(
                "Giáp: {} • CM: {}%",
                format_number_vi(p.defense),
                p.critical
            ),
        ];
        for (index, label) in stats.iter().enumerate() {
            text(
                ui,
                label,
                vec2(text_left, (4.0 + index as f32 * 11.2) * unit),
                7.6 * unit,
                false,
                YELLOW,
                0,
            );
        }
    } else {
        let description = lines(ui, &state.combine.top_text, text_w, 7.8 * unit, false);
        let visible = description.len().min(3);
        let line_step = 12.5 * unit;
        let block_h = visible as f32 * line_step;
        let start_y = (25.5 * unit - block_h * 0.5).max(4.0 * unit);
        let center_x = text_left + text_w * 0.5;
        for (index, line) in description.iter().take(visible).enumerate() {
            text(
                ui,
                line,
                vec2(center_x, start_y + index as f32 * line_step),
                7.8 * unit,
                false,
                WHITE,
                2,
            );
        }
    }
    clip(ui, None);
    draw_balance(ui, state, assets, panel, unit);
}

fn draw_balance(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    panel: Rect,
    unit: f32,
) {
    let bar_h = 16.0 * unit;
    let y = panel.bottom() - bar_h;
    draw_rectangle(
        panel.x + unit,
        y,
        panel.w - 2.0 * unit,
        bar_h - unit,
        rgb(11837316),
    );
    draw_rectangle(panel.x + unit, y, panel.w - 2.0 * unit, unit, rgb(13524492));

    let inner_x = panel.x + 4.0 * unit;
    let col_w = (panel.w - 8.0 * unit) / 3.0;
    for (idx, (sprite, value, w, h)) in [
        ("mainImage/myTexture2dimgMoney", state.player.gold, 13.0, 10.0),
        ("mainImage/myTexture2dimgDiamond", state.player.gems, 11.0, 9.5),
        ("mainImage/luongkhoa", state.player.ruby, 11.0, 9.5),
    ]
    .into_iter()
    .enumerate()
    {
        let col_x = inner_x + idx as f32 * col_w;
        let col_rect = Rect::new(col_x, y + unit, col_w - 2.0 * unit, bar_h - 2.0 * unit);
        clip(ui, Some(col_rect));
        let icon_w = w * unit;
        let icon_h = h * unit;
        draw_ui_texture(
            ui,
            assets,
            sprite,
            Rect::new(
                col_x + 2.0 * unit,
                y + (bar_h - icon_h) * 0.5,
                icon_w,
                icon_h,
            ),
        );
        text(
            ui,
            &native_money(value),
            vec2(col_x + icon_w + 4.5 * unit, y + 3.8 * unit),
            7.4 * unit,
            false,
            YELLOW,
            0,
        );
        clip(ui, None);
    }
}

fn draw_heading(ui: &UiController, panel: Rect, unit: f32, caption: &str) {
    text(
        ui,
        caption,
        vec2(panel.center().x, 59.5 * unit),
        8.6 * unit,
        true,
        INK,
        2,
    );
}

fn content(panel: Rect, unit: f32, inventory: bool) -> Rect {
    let top = if inventory { 104.0 } else { 80.0 } * unit;
    Rect::new(
        panel.x + 2.0 * unit,
        top,
        panel.w - 4.0 * unit,
        (panel.h - top - 17.0 * unit).max(20.0 * unit),
    )
}

fn open_item_menu(
    ui: &mut UiController,
    state: &GameState,
    item: ItemLocation,
    panel: Rect,
    row: Rect,
) {
    if let Some(selected) = item.item(state) {
        ui.panel_ui.combine.popup = Some(ItemPopup {
            item,
            template_id: selected.template_id,
            panel,
            anchor_y: row.bottom(),
        });
        ui.panel_ui.combine.popup_opened_at = Some(crate::clock::Instant::now());
        ui.panel_ui.combine.popup_scroll = ScrollState::default();
        ui.panel_ui.combine.pointer_choice = None;
    }
}

fn draw_staged_items(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    panel: Rect,
    unit: f32,
) {
    let full_area = content(panel, unit, false);
    let count = state.combine.selected_bag_slots.len();
    let row_h = ROW_HEIGHT * unit;
    if count == 0 {
        let info = lines(
            ui,
            &state.combine.info_text,
            full_area.w - 16.0 * unit,
            8.0 * unit,
            true,
        );
        let line_step = 13.5 * unit;
        let has_result = state.combine.last_result.is_some();
        let total_h = info.len() as f32 * line_step + if has_result { 24.0 * unit } else { 0.0 };
        let top = (full_area.center().y - total_h * 0.5).max(full_area.y + 8.0 * unit);
        for (row, line) in info.iter().enumerate() {
            text(
                ui,
                line,
                vec2(full_area.center().x, top + row as f32 * line_step),
                8.0 * unit,
                true,
                INK,
                2,
            );
        }
        if let Some(result) = &state.combine.last_result {
            let banner_y = top + info.len() as f32 * line_step + 8.0 * unit;
            let banner_w = (full_area.w - 20.0 * unit).max(80.0 * unit);
            let banner = Rect::new(
                full_area.center().x - banner_w * 0.5,
                banner_y,
                banner_w,
                18.0 * unit,
            );
            let success = result.to_lowercase().contains("thành công");
            rounded(
                banner,
                4.0 * unit,
                if success {
                    Color::from_rgba(32, 118, 56, 220)
                } else {
                    Color::from_rgba(156, 46, 36, 220)
                },
            );
            text(
                ui,
                result,
                vec2(banner.center().x, banner.y + 4.5 * unit),
                7.8 * unit,
                true,
                WHITE,
                2,
            );
        }
        if let Some(task) = state.mod_config.advanced.upgrade.clone() {
            let stop_w = 108.0 * unit;
            let stop_h = 24.0 * unit;
            let stop_y = (full_area.bottom() - stop_h - 10.0 * unit).max(full_area.y + 40.0 * unit);
            let stop_btn = Rect::new(full_area.center().x - stop_w * 0.5, stop_y, stop_w, stop_h);
            text(
                ui,
                &format!("Auto đập → {}★ (lần {})", task.target_stars, task.attempts),
                vec2(full_area.center().x, stop_y - 14.0 * unit),
                7.6 * unit,
                true,
                GREEN_INK,
                2,
            );
            let hovered = ui.capture_pointer(stop_btn);
            let pressing = hovered && is_mouse_button_down(MouseButton::Left);
            ui.draw_nro_game_button(
                stop_btn,
                "Dừng Auto đập",
                (8.5 * unit).clamp(11.5, 14.5),
                NroBtnKind::Red,
                pressing,
            );
            if ui.pointer_tapped(stop_btn) {
                state.mod_config.advanced.upgrade = None;
                state.push_info_toast("Đã dừng Auto Đập Đồ".to_owned());
            }
        }
        return;
    }

    // Dedicated pinned bottom action bar so "Nâng cấp" & "Bỏ hết" are always centered & reachable.
    let footer_h = 34.0 * unit;
    let list_area = Rect::new(
        full_area.x,
        full_area.y,
        full_area.w,
        (full_area.h - footer_h).max(row_h),
    );
    let footer = Rect::new(
        full_area.x,
        list_area.bottom(),
        full_area.w,
        (full_area.bottom() - list_area.bottom()).max(0.0),
    );

    let length = count as f32 * row_h;
    let can_interact = ui.input_enabled.get();
    let focus = ui.panel_ui.combine.focused_row.get_or_insert(0);
    *focus = (*focus).min(count);
    if can_interact {
        let previous = *focus;
        if is_key_pressed(KeyCode::Up) {
            *focus = focus.saturating_sub(1);
        } else if is_key_pressed(KeyCode::Down) {
            *focus = (*focus + 1).min(count);
        }
        if previous != *focus && *focus < count {
            let offset = ui.panel_ui.combine.staged_scroll.offset;
            let row_top = *focus as f32 * row_h;
            let visible = (row_top + row_h - list_area.h).max(0.0);
            ui.panel_ui
                .combine
                .staged_scroll
                .set_offset(offset.max(visible).min(row_top));
        }
        if previous != *focus {
            ui.panel_ui.combine.pointer_choice = None;
        }
    }
    let focused = *focus;
    let bag_focused = matches!(ui.panel_ui.combine.pointer_choice,
        Some(CombineChoice::Item(ItemLocation::Bag(_) | ItemLocation::Equipped(_))));
    let confirm = can_interact && !bag_focused && enter_pressed();
    let clear_focused = ui.panel_ui.combine.pointer_choice == Some(CombineChoice::Clear);
    let pointer = input(ui, false);
    let click = ui
        .panel_ui
        .combine
        .staged_scroll
        .update(list_area, length, false, pointer);
    let offset = ui.panel_ui.combine.staged_scroll.offset;
    let mut picked = None;
    clip(ui, Some(list_area));
    for (index, &slot) in state.combine.selected_bag_slots.iter().enumerate() {
        let row = Rect::new(
            list_area.x,
            list_area.y + index as f32 * row_h - offset,
            list_area.w,
            row_h,
        );
        if !row.overlaps(&list_area) {
            continue;
        }
        let highlighted = (!state.mod_config.mobile_mode && !bag_focused && !clear_focused && focused == index)
            || (row.contains(pointer.pointer) && pointer.down);
        let location = ItemLocation::Staged(slot);
        draw_row(ui, state, assets, net, row, location, unit, highlighted);
        let selected = if click.is_some_and(|point| row.contains(point)) {
            ui.panel_ui.combine.focused_row = Some(index);
            ui.panel_ui.combine.pointer_choice = Some(CombineChoice::Item(location));
            true
        } else {
            confirm && !clear_focused && focused == index
        };
        if selected {
            picked = Some((index, location, row));
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, list_area, offset, length, unit * 0.5);

    // Draw pinned footer bar with centered "Nâng cấp" + "Auto đập" + "Bỏ hết" buttons
    draw_rectangle(footer.x, footer.y, footer.w, unit, rgb(13524492));
    draw_rectangle(
        footer.x,
        footer.y + unit,
        footer.w,
        (footer.h - unit).max(0.0),
        rgb(15196114),
    );
    let btn_h = 22.0 * unit;
    let gap = 4.0 * unit;
    let upgrade_w = 68.0 * unit;
    let auto_w = 72.0 * unit;
    let clear_w = 48.0 * unit;
    let total_btn_w = upgrade_w + auto_w + clear_w + gap * 2.0;
    let start_x = footer.center().x - total_btn_w * 0.5;
    let btn_y = footer.center().y - btn_h * 0.5;
    let upgrade_btn = Rect::new(start_x, btn_y, upgrade_w, btn_h);
    let auto_btn = Rect::new(upgrade_btn.right() + gap, btn_y, auto_w, btn_h);
    let clear_btn = Rect::new(auto_btn.right() + gap, btn_y, clear_w, btn_h);

    let upgrade_hovered = ui.capture_pointer(upgrade_btn);
    let upgrade_pressed = (!bag_focused && !clear_focused && focused == count)
        || (upgrade_hovered && pointer.down);
    ui.draw_nro_game_button(
        upgrade_btn,
        "Nâng cấp",
        (8.0 * unit).clamp(11.0, 14.0),
        if upgrade_pressed {
            NroBtnKind::Green
        } else {
            NroBtnKind::Orange
        },
        upgrade_pressed,
    );

    let auto_running = state.mod_config.advanced.upgrade.is_some();
    let auto_hovered = ui.capture_pointer(auto_btn);
    let auto_pressed = auto_hovered && pointer.down;
    ui.draw_nro_game_button(
        auto_btn,
        if auto_running { "Dừng Auto" } else { "Auto đập" },
        (8.0 * unit).clamp(11.0, 14.0),
        if auto_running {
            NroBtnKind::Red
        } else {
            NroBtnKind::Green
        },
        auto_pressed,
    );

    let clear_hovered = ui.capture_pointer(clear_btn);
    let clear_pressed = clear_focused || (clear_hovered && pointer.down);
    ui.draw_nro_game_button(
        clear_btn,
        "Bỏ hết",
        (7.8 * unit).clamp(10.5, 13.5),
        NroBtnKind::Red,
        clear_pressed,
    );

    let upgrade_clicked = can_interact && upgrade_hovered && pointer.released;
    let auto_clicked = can_interact && auto_hovered && pointer.released;
    let clear_clicked = can_interact && clear_hovered && pointer.released;
    let upgrade = upgrade_clicked || (confirm && !clear_focused && focused == count);
    let clear_all = clear_clicked || (confirm && clear_focused);

    if let Some((index, location, row)) = picked {
        ui.panel_ui.combine.focused_row = Some(index);
        open_item_menu(ui, state, location, panel, row);
    }
    if auto_clicked {
        if auto_running {
            state.mod_config.advanced.upgrade = None;
            state.push_info_toast("Đã dừng Auto Đập Đồ".to_owned());
        } else {
            open_auto_upgrade_prompt(state);
        }
    } else if clear_all {
        state.combine.selected_bag_slots.clear();
        ui.panel_ui.combine.focused_row = None;
        ui.panel_ui.combine.pointer_choice = None;
    } else if upgrade {
        if net.send(crate::protocol::build_combine(
            1,
            &state.combine.selected_bag_slots,
        )) {
            ui.panel_ui.combine.pointer_choice = None;
        }
    }
}

fn open_auto_upgrade_prompt(state: &mut GameState) {
    let staged: Vec<(usize, &ItemEntry)> = state
        .combine
        .selected_bag_slots
        .iter()
        .filter_map(|&s| {
            let idx = usize::try_from(s).ok()?;
            let item = state.player.inventory.get(idx)?.as_ref()?;
            (item.quantity > 0).then_some((idx, item))
        })
        .collect();
    let Some(&(first_slot, first_item)) = staged.first() else {
        state.push_info_toast("Hãy đưa trang bị vào bảng Kết hợp trước!".to_owned());
        return;
    };
    let equip_entry = staged
        .iter()
        .find(|(_, item)| {
            state
                .item_templates
                .get(&item.template_id)
                .is_some_and(|tpl| tpl.item_type <= 4)
        })
        .copied()
        .unwrap_or((first_slot, first_item));
    let (target_slot, target_item) = equip_entry;
    let spl_entry = staged
        .iter()
        .find(|&&(slot, _)| slot != target_slot)
        .copied();
    let (kind, spl_template_id, default_stars, label) = if let Some((_, spl_item)) = spl_entry {
        let holes = option(target_item, 107).unwrap_or(7).clamp(1, 12);
        (
            crate::advanced_utils::AutoUpgradeKind::InsertSpl,
            spl_item.template_id,
            holes.to_string(),
            "Số sao SPL mục tiêu (1 - 12)".to_owned(),
        )
    } else {
        (
            crate::advanced_utils::AutoUpgradeKind::Crystalize,
            0,
            "8".to_owned(),
            "Số sao pha lê mục tiêu (1 - 12)".to_owned(),
        )
    };
    let item_name = state
        .item_templates
        .get(&target_item.template_id)
        .map_or_else(
            || format!("Vật phẩm #{}", target_item.template_id),
            |tpl| tpl.name.clone(),
        );
    state.typed_input = Some(crate::state::TypedInputForm {
        title: format!("Auto đập: {item_name}"),
        fields: vec![crate::state::TypedInputField {
            label,
            kind: 0,
            value: default_stars,
        }],
        active_field: 0,
        submit_action: crate::state::TypedInputAction::AutoUpgradeCombine {
            kind,
            target_slot,
            spl_template_id,
            item_name,
        },
    });
    crate::mobile_touch::reopen_os_keyboard(state);
}

fn enter_pressed() -> bool {
    is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)
}

fn inventory_location(index: usize, equipment_len: usize) -> ItemLocation {
    if index < equipment_len {
        ItemLocation::Equipped(index)
    } else {
        ItemLocation::Bag(index - equipment_len)
    }
}

fn draw_inventory(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    panel: Rect,
    unit: f32,
) {
    if state.mod_config.grid_inventory {
        draw_inventory_grid(ui, state, assets, net, panel, unit);
        return;
    }
    let equipped = state.player.equipment.len();
    let slot_count = equipped + state.player.inventory.len();
    let page_count = slot_count.div_ceil(PAGE_SIZE).max(1);
    ui.panel_ui.combine.page = ui.panel_ui.combine.page.min(page_count - 1);
    let tab_w = (panel.w - 4.0 * unit) / page_count as f32;
    for page in 0..page_count {
        let tab = Rect::new(
            panel.x + 2.0 * unit + page as f32 * tab_w,
            80.0 * unit,
            (tab_w - unit).max(12.0 * unit),
            21.0 * unit,
        );
        let active = page == ui.panel_ui.combine.page;
        draw_rectangle(
            tab.x,
            tab.y,
            tab.w,
            tab.h,
            rgb(if active { 16383818 } else { 15723751 }),
        );
        if active {
            draw_rectangle(
                tab.x,
                tab.bottom() - 3.0 * unit,
                tab.w,
                3.0 * unit,
                rgb(13524492),
            );
        }
        text(
            ui,
            &(page + 1).to_string(),
            vec2(tab.center().x, tab.center().y - 4.5 * unit),
            8.0 * unit,
            active,
            if active { INK } else { rgb(5592405) },
            2,
        );
        ui.capture_pointer(tab);
        if !active && ui.pointer_tapped(tab) {
            ui.panel_ui.combine.page = page;
            ui.panel_ui.combine.bag_scroll = ScrollState::default();
            ui.panel_ui.combine.pointer_choice = None;
        }
    }
    let start = ui.panel_ui.combine.page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(slot_count);
    let area = content(panel, unit, true);
    let row_h = ROW_HEIGHT * unit;
    let pointer = input(ui, false);
    let click =
        ui.panel_ui
            .combine
            .bag_scroll
            .update(area, (end - start) as f32 * row_h, false, pointer);
    let offset = ui.panel_ui.combine.bag_scroll.offset;
    let enter = ui.input_enabled.get() && enter_pressed();
    let mut picked = None;
    clip(ui, Some(area));
    for (index, slot) in (start..end).enumerate() {
        let row = Rect::new(
            area.x,
            area.y + index as f32 * row_h - offset,
            area.w,
            row_h,
        );
        if !row.overlaps(&area) {
            continue;
        }
        let location = inventory_location(slot, equipped);
        let choice = CombineChoice::Item(location);
        let selected = ui.panel_ui.combine.pointer_choice == Some(choice);
        draw_row(
            ui,
            state,
            assets,
            net,
            row,
            location,
            unit,
            selected || (row.contains(pointer.pointer) && pointer.down),
        );
        if location.item(state).is_none() {
            continue;
        }
        let clicked = click.is_some_and(|point| row.contains(point));
        if clicked || (enter && selected) {
            ui.panel_ui.combine.pointer_choice = Some(choice);
            picked = Some((location, row));
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, offset, (end - start) as f32 * row_h, unit * 0.5);
    if let Some((location, row)) = picked {
        open_item_menu(ui, state, location, panel, row);
    }
}

fn draw_inventory_grid(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    panel: Rect,
    unit: f32,
) {
    let area = content(panel, unit, false);
    let equip_len = state.player.equipment.len();
    let bag_len = state.player.inventory.len();
    let row_h = ROW_HEIGHT * unit;
    let columns = 5usize;
    let bag_rows = bag_len.div_ceil(columns);
    let cell_w = area.w / columns as f32;
    let cell_h = cell_w.clamp(38.0, 50.0);
    let length = equip_len as f32 * row_h + bag_rows as f32 * cell_h + 10.0 * unit;
    let pointer = input(ui, false);
    let click = ui
        .panel_ui
        .combine
        .bag_scroll
        .update(area, length, false, pointer);
    let offset = ui.panel_ui.combine.bag_scroll.offset;
    let mut picked = None;
    clip(ui, Some(area));

    // 1. Equipped body rows on top (same structure as Inventory / Box / Pet Grid)
    for slot in 0..equip_len {
        let row = Rect::new(area.x, area.y + slot as f32 * row_h - offset, area.w, row_h);
        if !row.overlaps(&area) {
            continue;
        }
        let location = ItemLocation::Equipped(slot);
        let choice = CombineChoice::Item(location);
        let selected = ui.panel_ui.combine.pointer_choice == Some(choice);
        draw_row(
            ui,
            state,
            assets,
            net,
            row,
            location,
            unit,
            selected || (row.contains(pointer.pointer) && pointer.down),
        );
        if location.item(state).is_some() && click.is_some_and(|point| row.contains(point)) {
            ui.panel_ui.combine.pointer_choice = Some(choice);
            picked = Some((location, row));
        }
    }

    // 2. 5-column bag grid synced with Inventory / Box / Pet Grid
    let bag_top = area.y + equip_len as f32 * row_h + 4.0 * unit;
    for slot in 0..bag_len {
        let r = slot / columns;
        let c = slot % columns;
        let cell = Rect::new(
            area.x + c as f32 * cell_w + 1.0,
            bag_top + r as f32 * cell_h - offset,
            cell_w - 2.0,
            cell_h - 2.0,
        );
        if !cell.overlaps(&area) {
            continue;
        }
        let item = state.player.inventory.get(slot).and_then(Option::as_ref);
        let location = ItemLocation::Bag(slot);
        let choice = CombineChoice::Item(location);
        let staged = i8::try_from(slot)
            .ok()
            .is_some_and(|s| state.combine.selected_bag_slots.contains(&s));
        let selected = ui.panel_ui.combine.pointer_choice == Some(choice)
            || (cell.contains(pointer.pointer) && pointer.down);
        inventory_ui::draw_grid_bag_cell(ui, state, assets, net, cell, item, slot, selected);
        if staged {
            draw_rectangle_lines(
                cell.x + 1.0,
                cell.y + 1.0,
                cell.w - 2.0,
                cell.h - 2.0,
                2.0,
                Color::from_rgba(96, 242, 134, 245),
            );
            text(
                ui,
                "✓",
                vec2(cell.right() - 3.0, cell.y + 1.0),
                12.0,
                true,
                Color::from_rgba(120, 255, 150, 255),
                1,
            );
        }
        if item.is_some() && click.is_some_and(|point| cell.contains(point)) {
            ui.panel_ui.combine.pointer_choice = Some(choice);
            picked = Some((location, cell));
        }
    }

    clip(ui, None);
    scroll_arrows(ui, assets, area, offset, length, unit * 0.5);
    if let Some((location, rect)) = picked {
        open_item_menu(ui, state, location, panel, rect);
    }
}

fn draw_row(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    row: Rect,
    location: ItemLocation,
    unit: f32,
    highlighted: bool,
) {
    let bag = matches!(location, ItemLocation::Bag(_));
    let chosen = match location {
        ItemLocation::Bag(slot) => i8::try_from(slot)
            .ok()
            .is_some_and(|slot| state.combine.selected_bag_slots.contains(&slot)),
        _ => false,
    };
    let h = (row.h - unit).max(1.0);
    let icon = Rect::new(row.x, row.y, 32.0 * unit, h);
    let label = icon.right() + 2.0 * unit;
    let name_bg = if highlighted {
        16383818
    } else if bag {
        15723751
    } else {
        15196114
    };
    let slot_bg = match (chosen, highlighted, bag) {
        (true, true, _) => 7040779,
        (true, false, _) => 6047789,
        (false, true, _) => 9541120,
        (false, false, true) => 11837316,
        (false, false, false) => 9993045,
    };
    draw_rectangle(label, row.y, (row.right() - label).max(0.0), h, rgb(name_bg));
    draw_rectangle(icon.x, icon.y, icon.w, icon.h, rgb(slot_bg));
    if chosen {
        draw_rectangle_lines(
            icon.x,
            icon.y,
            icon.w,
            icon.h,
            unit,
            Color::from_rgba(128, 255, 160, 235),
        );
    }
    let Some(item) = location.item(state) else {
        return;
    };
    let template = state.item_templates.get(&item.template_id);
    if let Some(template) = template {
        let size = 19.5 * unit;
        draw_ui_icon(
            ui,
            assets,
            net,
            template.icon_id,
            Rect::new(
                icon.center().x - size * 0.5,
                icon.center().y - size * 0.5,
                size,
                size,
            ),
        );
    }
    if item.quantity > 1 {
        text(
            ui,
            &item.quantity.to_string(),
            vec2(icon.right() - 1.5 * unit, icon.bottom() - 8.5 * unit),
            7.2 * unit,
            true,
            YELLOW,
            1,
        );
    }
    let name = template.map_or_else(
        || format!("Vật phẩm #{}", item.template_id),
        |tpl| tpl.name.clone(),
    );
    let name = if let Some(level) = option(item, 72) {
        format!("{name} [+{level}]")
    } else {
        name
    };
    let name_color = match option(item, 41) {
        Some(2) => rgb(6520319),
        Some(3) => rgb(16755200),
        Some(4) => rgb(16711680),
        _ => rgb(21285),
    };

    // Right-align star count + star icon flush to the right edge of the row (no mid-row floating).
    let stars = option(item, 107);
    let embedded = option(item, 102);
    let name_x = label + 4.5 * unit;
    let right_pad = 4.0 * unit;
    let star_reserve = if let Some(holes) = stars {
        let star_label = match embedded {
            Some(filled) if filled > 0 => format!("{filled}/{holes}"),
            _ => holes.to_string(),
        };
        let star_icon_w = 8.5 * unit;
        let star_icon_h = 8.0 * unit;
        let icon_x = row.right() - right_pad - star_icon_w;
        draw_ui_texture(
            ui,
            assets,
            "mainImage/star",
            Rect::new(icon_x, row.y + 2.4 * unit, star_icon_w, star_icon_h),
        );
        let num_x = icon_x - 2.0 * unit;
        text(
            ui,
            &star_label,
            vec2(num_x, row.y + 1.4 * unit),
            7.8 * unit,
            true,
            rgb(16711680),
            1,
        );
        star_icon_w + width(ui, &star_label, 7.8 * unit, true) + 8.0 * unit
    } else {
        right_pad
    };

    let name_width = (row.right() - name_x - star_reserve).max(20.0 * unit);
    let name_line = lines(ui, &name, name_width, 7.8 * unit, false);
    if let Some(line) = name_line.first() {
        text(
            ui,
            line,
            vec2(name_x, row.y + 1.8 * unit),
            7.8 * unit,
            false,
            name_color,
            0,
        );
    }

    let bonuses = special_stat_summary(state, item);
    let bonus_reserve = if !bonuses.is_empty() {
        text(
            ui,
            &bonuses,
            vec2(row.right() - right_pad, row.y + 12.6 * unit),
            6.8 * unit,
            false,
            rgb(16711680),
            1,
        );
        width(ui, &bonuses, 6.8 * unit, false) + 8.0 * unit
    } else {
        right_pad
    };

    if let Some(entry) = item
        .options
        .first()
        .filter(|opt| !matches!(opt.option_id, 102 | 107))
    {
        let text_color = if template.is_some_and(|t| t.item_type != 5)
            && compare(state, item).is_some_and(|value| value < 0)
        {
            rgb(16711680)
        } else {
            rgb(16500)
        };
        let opt_max_w = (row.right() - name_x - bonus_reserve).max(20.0 * unit);
        let opt_text = state.format_option(entry);
        let opt_line = lines(ui, &opt_text, opt_max_w, 7.2 * unit, false);
        if let Some(first_opt) = opt_line.first() {
            text(
                ui,
                first_opt,
                vec2(name_x, row.y + 12.2 * unit),
                7.2 * unit,
                false,
                text_color,
                0,
            );
        }
    }
}

fn draw_item_menu(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    popup: ItemPopup,
    unit: f32,
) {
    let Some(item) = popup
        .item
        .item(state)
        .filter(|item| item.template_id == popup.template_id)
    else {
        ui.panel_ui.combine.popup = None;
        return;
    };
    let template = state.item_templates.get(&item.template_id);
    let name = template.map_or_else(
        || format!("Vật phẩm #{}", item.template_id),
        |tpl| tpl.name.clone(),
    );
    let detail_w = (popup.panel.w - 14.0 * unit).clamp(168.0 * unit, 224.0 * unit);
    let text_w = detail_w - 14.0 * unit;
    let title_lines = lines(ui, &name, text_w - 26.0 * unit, 8.2 * unit, true);

    enum CombineDetailRow {
        Normal {
            line: String,
            color: Color,
            height: f32,
        },
        Special {
            lines: Vec<String>,
            header_size: f32,
            header_h: f32,
            text_size: f32,
            line_step: f32,
            pad_x: f32,
            pad_y: f32,
            margin_y: f32,
            total_h: f32,
        },
    }
    impl CombineDetailRow {
        fn height(&self) -> f32 {
            match self {
                Self::Normal { height, .. } => *height,
                Self::Special { total_h, .. } => *total_h,
            }
        }
    }

    let row_h = 11.5 * unit;
    let mut detail: Vec<CombineDetailRow> = Vec::new();
    let mut normal_opts = Vec::new();
    for opt in item
        .options
        .iter()
        .filter(|opt| !matches!(opt.option_id, 102 | 107))
    {
        let formatted = state.format_option(opt);
        if inventory_ui::is_special_awakening_option(opt.option_id, &formatted) {
            let body = inventory_ui::strip_special_awakening_prefix(&formatted);
            let special_fs = 10.0 * unit;
            let header_fs = 6.8 * unit;
            let header_h = header_fs * 1.25;
            let special_step = special_fs * 1.30;
            let pad_x = 6.0 * unit;
            let pad_y = 4.0 * unit;
            let margin_y = 3.0 * unit;
            let inner_w = (text_w - 4.0 - pad_x * 2.0).max(24.0 * unit);
            let wrapped = lines(ui, body, inner_w, special_fs, true);
            let banner_h =
                pad_y + header_h + 4.0 + wrapped.len().max(1) as f32 * special_step + pad_y;
            detail.push(CombineDetailRow::Special {
                lines: wrapped,
                header_size: header_fs,
                header_h,
                text_size: special_fs,
                line_step: special_step,
                pad_x,
                pad_y,
                margin_y,
                total_h: banner_h + margin_y * 2.0,
            });
        } else {
            normal_opts.push(formatted);
        }
    }
    for formatted in normal_opts {
        detail.extend(
            lines(ui, &formatted, text_w, 7.8 * unit, false)
                .into_iter()
                .map(|line| CombineDetailRow::Normal {
                    line,
                    color: rgb(16500),
                    height: row_h,
                }),
        );
    }
    if let Some(holes) = option(item, 107) {
        let embedded = option(item, 102).unwrap_or(0);
        detail.push(CombineDetailRow::Normal {
            line: format!("Sao pha lê: {embedded}/{holes}"),
            color: rgb(21285),
            height: row_h,
        });
    }

    let title_row_h = 11.5 * unit;
    let header_h = (title_lines.len().max(1) as f32 * title_row_h).max(22.0 * unit) + 6.0 * unit;
    let detail_content_h: f32 = detail.iter().map(CombineDetailRow::height).sum();
    let btn_h = 56.0 * unit;
    let btn_gap = 6.0 * unit;
    let max_detail_h = (ui.view.height - btn_h - btn_gap - 24.0 * unit).max(48.0 * unit);
    let detail_h = (header_h + detail_content_h + 14.0 * unit).min(max_detail_h);

    let total_h = detail_h + btn_gap + btn_h;
    let detail_x = (popup.panel.center().x - detail_w * 0.5)
        .clamp(4.0 * unit, (ui.view.width - detail_w - 4.0 * unit).max(4.0 * unit));
    let desired_top = popup.anchor_y - detail_h;
    let panel_top = desired_top.clamp(
        8.0 * unit,
        (ui.view.height - total_h - 8.0 * unit).max(8.0 * unit),
    );
    let panel = Rect::new(detail_x, panel_top, detail_w, detail_h);
    native_dialog(assets, panel, unit);

    // Fixed non-scrolling popup header (item title on left + icon on right — never overlaps options!)
    let header_x = panel.x + 7.0 * unit;
    let header_y = panel.y + 7.0 * unit;
    for (idx, line) in title_lines.iter().enumerate() {
        text(
            ui,
            line,
            vec2(header_x, header_y + idx as f32 * title_row_h),
            8.2 * unit,
            true,
            rgb(21285),
            0,
        );
    }
    if let Some(tpl) = template {
        let icon_sz = 20.0 * unit;
        draw_ui_icon(
            ui,
            assets,
            net,
            tpl.icon_id,
            Rect::new(
                panel.right() - 7.0 * unit - icon_sz,
                header_y,
                icon_sz,
                icon_sz,
            ),
        );
    }
    let sep_y = panel.y + header_h + 2.0 * unit;
    draw_rectangle(
        panel.x + 6.0 * unit,
        sep_y,
        panel.w - 12.0 * unit,
        unit * 0.75,
        rgb(13524492),
    );

    let scroll_area = Rect::new(
        panel.x + 7.0 * unit,
        sep_y + 3.0 * unit,
        panel.w - 14.0 * unit,
        (panel.bottom() - sep_y - 9.0 * unit).max(12.0 * unit),
    );
    let pointer = input(ui, false);
    ui.panel_ui.combine.popup_scroll.update(
        scroll_area,
        detail_content_h,
        false,
        pointer,
    );
    let offset = ui.panel_ui.combine.popup_scroll.offset;
    clip(ui, Some(scroll_area));
    let mut cursor_y = scroll_area.y - offset;
    for row in &detail {
        let h = row.height();
        if cursor_y + h >= scroll_area.y && cursor_y <= scroll_area.bottom() {
            match row {
                CombineDetailRow::Normal { line, color, .. } => {
                    text(
                        ui,
                        line,
                        vec2(scroll_area.x, cursor_y),
                        7.8 * unit,
                        false,
                        *color,
                        0,
                    );
                }
                CombineDetailRow::Special {
                    lines,
                    header_size,
                    header_h,
                    text_size,
                    line_step,
                    pad_x,
                    pad_y,
                    margin_y,
                    total_h,
                } => {
                    let banner = Rect::new(
                        scroll_area.x + 2.0,
                        cursor_y + *margin_y,
                        (scroll_area.w - 4.0).max(24.0 * unit),
                        (total_h - *margin_y * 2.0).max(18.0 * unit),
                    );
                    inventory_ui::draw_special_awakening_banner(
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

    // Classic square NRO menu button directly beneath the detail dialog (matches Image 2 style, never stretched flat)
    let btn_w = (72.0 * unit).min(detail_w);
    let button = Rect::new(
        panel.center().x - btn_w * 0.5,
        panel.bottom() + btn_gap,
        btn_w,
        btn_h,
    );
    let pointed = ui.capture_pointer(button);
    let pressing = pointed && pointer.down;
    let ready_for_click = ui
        .panel_ui
        .combine
        .popup_opened_at
        .is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(300));
    let caption = match popup.item {
        ItemLocation::Bag(_) => "Đưa vào\nkết hợp",
        ItemLocation::Equipped(_) | ItemLocation::Staged(_) => "Lấy ra",
    };
    let tex = if pressing {
        "mainImage/myTexture2dbtMenu2"
    } else {
        "mainImage/myTexture2dbtMenu1"
    };
    if !draw_ui_texture(ui, assets, tex, button) {
        rounded(button, 8.0 * unit, BORDER);
        rounded(
            Rect::new(
                button.x + 2.0 * unit,
                button.y + 2.0 * unit,
                button.w - 4.0 * unit,
                button.h - 4.0 * unit,
            ),
            6.5 * unit,
            if pressing {
                Color::from_rgba(92, 198, 92, 255)
            } else {
                Color::from_rgba(221, 156, 43, 255)
            },
        );
    }
    let btn_font = font(ui, true);
    let mut size = (10.5 * unit).clamp(13.0, 17.5);
    let mut wrapped = lines_with_font(caption, button.w - 10.0 * unit, size, btn_font);
    while wrapped.len() as f32 * size * 1.15 > button.h - 10.0 * unit && size > 10.5 {
        size -= 0.75;
        wrapped = lines_with_font(caption, button.w - 10.0 * unit, size, btn_font);
    }
    let line_h = size * 1.15;
    let top = button.center().y - wrapped.len() as f32 * line_h * 0.5 + 1.0;
    for (idx, line) in wrapped.iter().enumerate() {
        text_with_font(
            ui,
            line,
            vec2(button.center().x, top + idx as f32 * line_h),
            size,
            btn_font,
            if pressing { GREEN_INK } else { INK },
            2,
        );
    }
    let pointer_activate = ui.input_enabled.get() && ready_for_click && pointed && pointer.released;
    let key_activate = ui.input_enabled.get()
        && ready_for_click
        && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter));
    if pointer_activate || key_activate {
        match popup.item {
            ItemLocation::Bag(slot) => stage_item(state, slot, popup.template_id),
            ItemLocation::Staged(slot) => state
                .combine
                .selected_bag_slots
                .retain(|&selected| selected != slot),
            ItemLocation::Equipped(slot) => {
                if let Ok(slot) = i8::try_from(slot) {
                    net.send(crate::protocol::build_transfer_item(5, slot));
                }
            }
        }
        ui.panel_ui.combine.popup = None;
        ui.panel_ui.combine.popup_opened_at = None;
        ui.panel_ui.combine.pointer_choice = None;
        ui.panel_ui.suppress_outside_click();
    } else if (pointer.released
        && !button.contains(pointer.pointer)
        && !panel.contains(pointer.pointer))
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        ui.panel_ui.combine.popup = None;
        ui.panel_ui.combine.popup_opened_at = None;
        ui.panel_ui.combine.pointer_choice = None;
        ui.panel_ui.suppress_outside_click();
    }
}

fn stage_item(state: &mut GameState, slot: usize, template_id: i16) {
    let Ok(index) = i8::try_from(slot) else {
        return;
    };
    if !ItemLocation::Bag(slot)
        .item(state)
        .is_some_and(|item| item.template_id == template_id)
    {
        return;
    }
    if state.combine.selected_bag_slots.iter().any(|&slot| {
        ItemLocation::Staged(slot)
            .item(state)
            .is_some_and(|item| item.template_id == template_id)
    }) {
        state.modal_notice = Some("Đã có vật phẩm này".to_owned());
    } else {
        state.combine.selected_bag_slots.push(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combine_layout_matches_csharp_sidebar_threshold() {
        let wide = CombineLayout::new(UiView::new(1024.0, 600.0));
        assert_eq!(wide.left.w, 350.0);
        assert_eq!(wide.right.unwrap().w, 350.0);
        assert_eq!(wide.right.unwrap().x, 674.0);

        let narrow = CombineLayout::new(UiView {
            width: 680.0,
            height: 480.0,
            scale: 1.0,
        });
        assert!(narrow.right.is_none());
        assert_eq!(inventory_location(12, 13), ItemLocation::Equipped(12));
        assert_eq!(inventory_location(13, 13), ItemLocation::Bag(0));
    }

    #[test]
    fn combine_layout_scales_cleanly_on_android_phones() {
        for (pw, ph) in [(1600.0, 720.0), (1920.0, 1080.0), (2400.0, 1080.0), (3200.0, 1440.0)] {
            let ui_scale = UiView::android_auto_ui_scale(pw, ph);
            let view = UiView::with_scale(pw, ph, ui_scale);
            let layout = CombineLayout::new(view);
            let right = layout.right.expect("landscape phone should show dual combine panels");
            assert_eq!(layout.left.w, 350.0);
            assert_eq!(right.w, 350.0);
            assert!(layout.scale >= 1.45, "mobile combine scale too small: {}", layout.scale);
            assert!(layout.left.right() <= right.x - 16.0);
            assert!(right.right() <= view.width + 0.5);
            let close = close_button_rect(layout);
            assert!(close.x >= layout.left.right() - 40.0 && close.y >= 0.0);
        }
    }

    #[test]
    fn combine_inventory_action_moves_the_real_bag_slot_and_rejects_duplicates() {
        let mut state = GameState::new("offline".to_owned(), 0);
        state.player.inventory.resize(20, None);
        for slot in [8, 17] {
            state.player.inventory[slot] = Some(ItemEntry {
                template_id: 152,
                slot,
                quantity: 1,
                ..Default::default()
            });
        }
        stage_item(&mut state, 8, 152);
        stage_item(&mut state, 17, 152);
        stage_item(&mut state, 18, 152);
        assert_eq!(state.combine.selected_bag_slots, [8]);
        assert!(state.modal_notice.is_some());
        assert!(state.player.inventory[8].is_some());
    }
}
