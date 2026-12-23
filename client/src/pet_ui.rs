use super::*;
use crate::clock::Instant;
use std::time::Duration;

const PET_SKILL_ROW_HEIGHT: f32 = 62.0;
const RIGHT_PANEL_WIDTH: f32 = 350.0;
const DUAL_PANEL_MIN_WIDTH: f32 = 720.0;

/// Exact C# `Panel.cs:249-255` item transfer action codes (cmd `-40`).
const TRANSFER_BAG_BODY: i8 = 4;
const TRANSFER_BODY_BAG: i8 = 5;
const TRANSFER_BAG_PET: i8 = 6;
const TRANSFER_PET_BAG: i8 = 7;

/// Exact C# `Panel.cs` base stat icon IDs (same as Master's Skills/Potential panel).
const STAT_ICON_IDS: [i16; 5] = [567, 569, 568, 721, 719];

pub(super) const PET_STATUS_STANDARD: [&str; 5] =
    ["Đi theo", "Bảo vệ", "Tấn công", "Về nhà", "Hợp thể"];

pub(super) const PET_STATUS_NAMEK: [&str; 6] = [
    "Đi theo",
    "Bảo vệ",
    "Tấn công",
    "Về nhà",
    "Hợp thể",
    "Hợp thể vĩnh viễn",
];

pub(super) fn dual_panel_enabled(view: UiView) -> bool {
    view.width >= DUAL_PANEL_MIN_WIDTH
}

pub(super) fn right_panel_bounds(view: UiView) -> Option<Rect> {
    dual_panel_enabled(view).then(|| {
        Rect::new(
            view.width - RIGHT_PANEL_WIDTH,
            0.0,
            RIGHT_PANEL_WIDTH,
            view.height,
        )
    })
}

fn pet_content_rect(layout: SidebarLayout) -> Rect {
    Rect::new(
        layout.content.x,
        layout.content.y,
        layout.content.w,
        (layout.bounds.bottom() - layout.content.y - 4.0 * layout.unit).max(48.0),
    )
}

fn rich_item_row_pitch(unit: f32) -> f32 {
    let min_pitch = inventory_ui::RICH_ITEM_ROW_HEIGHT + 2.0;
    (min_pitch * unit).max(min_pitch)
}

pub(super) fn format_pet_resource(current: i64, maximum: i64) -> String {
    format!("{}/{}", format_number_vi(current), format_number_vi(maximum))
}

/// Port of `Panel.setTypePetMain` (`Panel.cs:1391-1413`).
pub(super) fn status_labels(player_gender: i8) -> &'static [&'static str] {
    if player_gender == 1 {
        &PET_STATUS_NAMEK
    } else {
        &PET_STATUS_STANDARD
    }
}

pub(super) fn current_status_name(status: i8) -> &'static str {
    usize::try_from(status)
        .ok()
        .and_then(|index| PET_STATUS_NAMEK.get(index).copied())
        .unwrap_or("Chưa xác định")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PetPopup {
    UnequipSlot(usize),
    EquipBagSlot(usize),
    MasterEquipmentSlot(usize),
    ConfirmPermanentFusion,
}

#[derive(Default)]
pub(super) struct PetPanelUi {
    pub active_tab: usize,
    pub right_list: ScrollState,
    pub popup_align_right: bool,
    next_info_request: Option<Instant>,
    pub popup: Option<PetPopup>,
    pub focused_choice: Option<PetPopup>,
    pub focused_status: Option<usize>,
}

impl PetPanelUi {
    pub(super) fn reset(&mut self) {
        self.active_tab = 0;
        self.right_list = ScrollState::default();
        self.popup_align_right = false;
        self.next_info_request = None;
        self.popup = None;
        self.focused_choice = None;
        self.focused_status = None;
    }

    pub(super) fn has_popup(&self) -> bool {
        self.popup.is_some()
    }

    /// Port of `Service.petInfo()` 1-second coalesce (`Service.cs:2839-2858`).
    pub(super) fn request_pet_info(&mut self, net: &mut NetworkSession, now: Instant) -> bool {
        if self.next_info_request.is_some_and(|next| now < next) {
            return false;
        }
        self.next_info_request = Some(now + Duration::from_secs(1));
        net.send(build_pet_info())
    }
}

pub(super) fn draw_stamina_bar(
    ui: &UiController,
    assets: &mut AssetStore,
    rect: Rect,
    stamina: i16,
    max_stamina: i16,
) {
    let ratio = if max_stamina > 0 {
        (f32::from(stamina) / f32::from(max_stamina)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let drew_bg = draw_ui_texture(ui, assets, "mainImage/myTexture2dMPLost", rect);
    if !drew_bg {
        rounded(rect, 4.0, Color::from_rgba(32, 36, 48, 230));
    }
    if ratio > 0.0 {
        if let Some(mp_tex) = assets.game_texture("mainImage/myTexture2dMP") {
            draw_texture_ex(
                &mp_tex.texture,
                rect.x,
                rect.y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(
                        0.0,
                        0.0,
                        mp_tex.texture.width() * ratio,
                        mp_tex.texture.height(),
                    )),
                    dest_size: Some(vec2(rect.w * ratio, rect.h)),
                    ..Default::default()
                },
            );
        } else {
            rounded(
                Rect::new(rect.x, rect.y, rect.w * ratio, rect.h),
                4.0,
                Color::from_rgba(48, 174, 245, 255),
            );
        }
    }
}

pub(super) fn draw_header(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    layout: SidebarLayout,
    left: f32,
) {
    let unit = layout.unit;
    if !state.pet.loaded {
        text(
            ui,
            "Đệ tử",
            vec2(left, 14.0 * unit),
            19.0 * unit,
            true,
            WHITE,
            0,
        );
        text(
            ui,
            "Đang tải thông tin đệ tử...",
            vec2(left, 42.0 * unit),
            15.0 * unit,
            false,
            YELLOW,
            0,
        );
        return;
    }
    let status_name = current_status_name(state.pet.status);
    let lines = [
        format!("Sức mạnh: {}", format_number_vi(state.pet.power)),
        state.pet.level_text.clone(),
        format!("Trạng thái: {status_name}"),
        format!("HP: {}", format_pet_resource(state.pet.hp, state.pet.max_hp)),
        format!("KI: {}", format_pet_resource(state.pet.mp, state.pet.max_mp)),
    ];
    let font_size = 14.0 * unit;
    let face = font(ui, true);
    for (index, line) in lines.iter().enumerate() {
        let y = (3.0 + index as f32 * 16.0) * unit;
        let right = if y < layout.close.bottom() {
            layout.close.x
        } else {
            layout.header.right()
        };
        let max_width = right - left - 4.0 * unit;
        let natural_width = width_with_font(line, font_size, face);
        let size = font_size * (max_width / natural_width.max(1.0)).min(1.0);
        text_with_font(ui, line, vec2(left, y), size, face, YELLOW, 0);
    }
    if state.pet.max_stamina > 0 {
        text(
            ui,
            "Thể lực",
            vec2(left, 83.0 * unit),
            font_size,
            true,
            YELLOW,
            0,
        );
        let bar_x = left + 74.0 * unit;
        let bar_y = 85.0 * unit;
        let bar_w = (layout.bounds.w - bar_x - 38.0 * unit).clamp(64.0 * unit, 118.0 * unit);
        let bar_h = 12.0 * unit;
        draw_stamina_bar(
            ui,
            assets,
            Rect::new(bar_x, bar_y, bar_w, bar_h),
            state.pet.stamina,
            state.pet.max_stamina,
        );
    }
}

pub(super) fn draw_tabs(ui: &mut UiController, assets: &mut AssetStore, layout: SidebarLayout) {
    let unit = layout.unit;
    let dual = dual_panel_enabled(ui.view);
    let labels: &[&str] = if dual {
        &["Đệ\nTử", "Trạng\nThái", "Kỹ\nNăng"]
    } else {
        &["Đệ\nTử", "Trạng\nThái", "Kỹ\nNăng", "Hành\nTrang"]
    };
    if ui.panel_ui.pet.active_tab >= labels.len() {
        ui.panel_ui.pet.active_tab = 0;
    }
    let tab_y = layout.tabs[0].y;
    let tab_h = layout.tabs[0].h;
    if dual {
        let tab_w = 78.0 * unit;
        let gap = 4.0 * unit;
        let total_w = labels.len() as f32 * tab_w + (labels.len().saturating_sub(1)) as f32 * gap;
        let start_x = layout.content.x + (layout.content.w - total_w) * 0.5;
        for (index, caption) in labels.iter().enumerate() {
            let rect = Rect::new(start_x + index as f32 * (tab_w + gap), tab_y, tab_w, tab_h);
            let selected = ui.panel_ui.pet.active_tab == index;
            if tab_button(ui, assets, rect, caption, selected, unit) && !selected {
                ui.panel_ui.pet.active_tab = index;
                ui.panel_ui.pet.popup = None;
                ui.panel_ui.pet.focused_choice = None;
                ui.panel_ui.pet.focused_status = None;
                ui.panel_ui.list = ScrollState::default();
            }
        }
    } else {
        let tab_w = layout.content.w / labels.len() as f32;
        for (index, caption) in labels.iter().enumerate() {
            let rect = Rect::new(layout.content.x + index as f32 * tab_w, tab_y, tab_w, tab_h);
            let selected = ui.panel_ui.pet.active_tab == index;
            if tab_button(ui, assets, rect, caption, selected, unit) && !selected {
                ui.panel_ui.pet.active_tab = index;
                ui.panel_ui.pet.popup = None;
                ui.panel_ui.pet.focused_choice = None;
                ui.panel_ui.pet.focused_status = None;
                ui.panel_ui.list = ScrollState::default();
            }
        }
    }
}

pub(super) fn draw_content(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    ui.panel_ui.pet.request_pet_info(net, Instant::now());
    if !state.player.have_pet {
        draw_text_list(ui, layout, &[("Bạn chưa có đệ tử.".to_owned(), true, INK)]);
        return;
    }
    if !state.pet.loaded {
        draw_text_list(
            ui,
            layout,
            &[(
                "Đang tải dữ liệu đệ tử từ máy chủ...".to_owned(),
                false,
                INK,
            )],
        );
        return;
    }
    match ui.panel_ui.pet.active_tab {
        0 => draw_pet_equipment(ui, state, assets, net, layout),
        1 => draw_pet_status(ui, state, assets, net, layout),
        2 => draw_pet_skills(ui, state, assets, net, layout),
        _ => draw_pet_bag_for_equip(ui, state, assets, net, layout),
    }
}

/// Tab 0 (`Đệ Tử`): Pet equipment slots followed directly by Pet Skills 1..4 (`Chiêu 1..4`).
fn draw_pet_equipment(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let area = pet_content_rect(layout);
    let unit = layout.unit;
    let row_height = rich_item_row_pitch(unit);
    let equip_slots = state.pet.equipment.len().max(6);
    let skill_count = state.pet.skills.len();
    let skill_header_h = if skill_count > 0 { 30.0 * unit } else { 0.0 };
    let skills_h = skill_count as f32 * PET_SKILL_ROW_HEIGHT * unit;
    let length = equip_slots as f32 * row_height + skill_header_h + skills_h + 12.0;

    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, ptr_input);
    clip(ui, Some(area));

    // 1. Pet equipment slots
    for slot in 0..equip_slots {
        let top = area.y + 4.0 + slot as f32 * row_height - ui.panel_ui.list.offset;
        let row = Rect::new(area.x, top, area.w, inventory_ui::RICH_ITEM_ROW_HEIGHT);
        if !row.overlaps(&area) {
            continue;
        }
        let item = state.pet.equipment.get(slot).and_then(Option::as_ref);
        let choice = PetPopup::UnequipSlot(slot);
        let selected = ui.panel_ui.pet.popup == Some(choice)
            || ui.panel_ui.pet.focused_choice == Some(choice);
        let bounds = inventory_ui::draw_rich_item_row(
            ui, state, assets, net, area, top, item, true, selected, None, false,
        );
        if item.is_some() && click.is_some_and(|point| bounds.contains(point)) {
            ui.panel_ui.pet.focused_choice = Some(choice);
            ui.panel_ui.pet.popup = Some(choice);
            ui.panel_ui.pet.popup_align_right = false;
            ui.panel_ui.detail = ScrollState::default();
            ui.panel_ui.context_menu.open_rect(bounds);
            state.item_dialog_open = true;
        }
    }

    // 2. Pet Skills 1..4 right below equipment inside the `Đệ Tử` tab
    if skill_count > 0 {
        let header_top = area.y + 6.0 + equip_slots as f32 * row_height - ui.panel_ui.list.offset;
        let header_rect = Rect::new(area.x, header_top, area.w, 26.0 * unit);
        if header_rect.overlaps(&area) {
            rounded(header_rect, 4.0, Color::from_rgba(222, 200, 168, 255));
            draw_line(
                header_rect.x,
                header_rect.bottom(),
                header_rect.right(),
                header_rect.bottom(),
                1.5,
                Color::from_rgba(183, 102, 32, 235),
            );
            text(
                ui,
                "Kỹ năng đệ tử",
                vec2(header_rect.center().x, header_rect.y + 5.0 * unit),
                14.5 * unit,
                true,
                Color::from_rgba(78, 40, 14, 255),
                2,
            );
        }

        let skills_start_y = header_top + skill_header_h;
        for (index, slot) in state.pet.skills.iter().enumerate() {
            let top = skills_start_y + index as f32 * PET_SKILL_ROW_HEIGHT * unit;
            let row_bounds = Rect::new(area.x, top, area.w, 56.0 * unit);
            if !row_bounds.overlaps(&area) {
                continue;
            }
            let frame = Rect::new(area.x + 2.0, top, 56.0 * unit, 56.0 * unit);
            let icon_rect = Rect::new(
                frame.x + 4.0 * unit,
                frame.y + 4.0 * unit,
                48.0 * unit,
                48.0 * unit,
            );
            let label = Rect::new(
                frame.right() + 4.0 * unit,
                top,
                area.w - frame.w - 6.0 * unit,
                56.0 * unit,
            );
            draw_list_row_card(label, rgb(15196114));
            if !draw_ui_texture(ui, assets, "mainImage/myTexture2dskill", frame) {
                rounded(frame, 6.0, Color::from_rgba(195, 92, 28, 255));
            }
            match slot {
                PetSkillSlot::Learned { skill_id } => {
                    if let Some((_, name, icon_id, level)) = state.skill_levels_by_id.get(skill_id)
                    {
                        draw_ui_icon(ui, assets, net, *icon_id, icon_rect);
                        text(
                            ui,
                            &format!("Chiêu {}: {name}", index + 1),
                            vec2(label.x + 8.0 * unit, label.y + 6.0 * unit),
                            15.5 * unit,
                            true,
                            rgb(0x4a6ee0),
                            0,
                        );
                        text(
                            ui,
                            &format!("Cấp {}", level.point),
                            vec2(label.right() - 8.0 * unit, label.y + 7.0 * unit),
                            13.0 * unit,
                            true,
                            Color::from_rgba(198, 86, 22, 255),
                            1,
                        );
                        text(
                            ui,
                            &format!("Sát thương: {} | KI: {}", level.damage, level.mana_use),
                            vec2(label.x + 8.0 * unit, label.y + 30.0 * unit),
                            13.5 * unit,
                            true,
                            GREEN_INK,
                            0,
                        );
                    } else {
                        text(
                            ui,
                            &format!("Chiêu {}: Skill #{skill_id}", index + 1),
                            vec2(label.x + 8.0 * unit, label.y + 6.0 * unit),
                            15.0 * unit,
                            true,
                            rgb(0x4a6ee0),
                            0,
                        );
                        text(
                            ui,
                            "Đã học",
                            vec2(label.x + 8.0 * unit, label.y + 30.0 * unit),
                            13.5 * unit,
                            true,
                            GREEN_INK,
                            0,
                        );
                    }
                }
                PetSkillSlot::Locked { unlock_text } => {
                    rounded(icon_rect, 5.0, Color::from_rgba(68, 56, 46, 220));
                    text(
                        ui,
                        "?",
                        vec2(icon_rect.center().x, icon_rect.y + 12.0 * unit),
                        22.0 * unit,
                        true,
                        Color::from_rgba(220, 195, 145, 230),
                        2,
                    );
                    text(
                        ui,
                        &format!("Chiêu {} (Chưa mở)", index + 1),
                        vec2(label.x + 8.0 * unit, label.y + 6.0 * unit),
                        15.0 * unit,
                        true,
                        Color::from_rgba(115, 76, 42, 255),
                        0,
                    );
                    text(
                        ui,
                        unlock_text,
                        vec2(label.x + 8.0 * unit, label.y + 30.0 * unit),
                        13.0 * unit,
                        true,
                        Color::from_rgba(176, 62, 26, 255),
                        0,
                    );
                }
            }
        }
    }

    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
}

fn draw_pet_bag_for_equip(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let area = pet_content_rect(layout);
    let unit = layout.unit;
    let bag_len = state.player.inventory.len();
    if bag_len == 0 {
        draw_text_list(ui, layout, &[("Hành trang trống.".to_owned(), false, INK)]);
        return;
    }
    if state.mod_config.grid_inventory {
        let columns = 5usize;
        let bag_rows = bag_len.div_ceil(columns);
        let cell_w = area.w / columns as f32;
        let cell_h = 48.0 * unit;
        let length = bag_rows as f32 * cell_h + 10.0;
        let ptr_input = input(ui, false);
        let click = ui.panel_ui.list.update(area, length, false, ptr_input);
        clip(ui, Some(area));
        for slot in 0..bag_len {
            let row = slot / columns;
            let col = slot % columns;
            let cell = Rect::new(
                area.x + col as f32 * cell_w + 1.0,
                area.y + 4.0 + row as f32 * cell_h - ui.panel_ui.list.offset,
                cell_w - 2.0,
                cell_h - 2.0,
            );
            if !cell.overlaps(&area) {
                continue;
            }
            let item = state.player.inventory.get(slot).and_then(Option::as_ref);
            let choice = PetPopup::EquipBagSlot(slot);
            let selected = ui.panel_ui.pet.popup == Some(choice)
                || ui.panel_ui.pet.focused_choice == Some(choice);
            inventory_ui::draw_grid_bag_cell(ui, state, assets, net, cell, item, slot, selected);
            if item.is_some() && click.is_some_and(|point| cell.contains(point)) {
                ui.panel_ui.pet.focused_choice = Some(choice);
                ui.panel_ui.pet.popup = Some(choice);
                ui.panel_ui.pet.popup_align_right = false;
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open_rect(cell);
                state.item_dialog_open = true;
            }
        }
        clip(ui, None);
        scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
        return;
    }

    let row_height = rich_item_row_pitch(unit);
    let length = bag_len as f32 * row_height + 6.0;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, ptr_input);
    clip(ui, Some(area));
    for slot in 0..bag_len {
        let top = area.y + 4.0 + slot as f32 * row_height - ui.panel_ui.list.offset;
        let row = Rect::new(area.x, top, area.w, inventory_ui::RICH_ITEM_ROW_HEIGHT);
        if !row.overlaps(&area) {
            continue;
        }
        let item = state.player.inventory.get(slot).and_then(Option::as_ref);
        let choice = PetPopup::EquipBagSlot(slot);
        let selected = ui.panel_ui.pet.popup == Some(choice)
            || ui.panel_ui.pet.focused_choice == Some(choice);
        let bounds = inventory_ui::draw_rich_item_row(
            ui,
            state,
            assets,
            net,
            area,
            top,
            item,
            false,
            selected,
            Some(slot),
            true,
        );
        if item.is_some() && click.is_some_and(|point| bounds.contains(point)) {
            ui.panel_ui.pet.focused_choice = Some(choice);
            ui.panel_ui.pet.popup = Some(choice);
            ui.panel_ui.pet.popup_align_right = false;
            ui.panel_ui.detail = ScrollState::default();
            ui.panel_ui.context_menu.open_rect(bounds);
            state.item_dialog_open = true;
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
}

/// Port of C# `GameCanvas.panel2.setTypeBodyOnly()` (`Panel.cs:1052-1058`, `9425`):
/// Right-docked Master panel showing Master header, centered `"Trang bị"` bar, and
/// Master's equipped items followed by Master's bag (respecting Grid / List mode!).
pub(super) fn draw_master_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    bounds: Rect,
) {
    let unit = 1.0_f32;
    let header = Rect::new(bounds.x + 2.0, 0.0, bounds.w - 4.0, 100.0);
    let subheader = Rect::new(bounds.x + 3.0, 100.0, bounds.w - 6.0, 56.0);
    let content = Rect::new(
        bounds.x + 4.0,
        160.0,
        bounds.w - 8.0,
        (bounds.h - 164.0).max(48.0),
    );

    draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, BORDER);
    draw_rectangle(bounds.x + 3.0, 0.0, bounds.w - 6.0, bounds.h - 3.0, LIST);
    draw_rectangle(header.x, header.y, header.w, header.h, HEADER);

    clip(ui, Some(header));
    if let Some(avatar) = state.head_avatars.get(&state.player.head).copied() {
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
    let max_width = (bounds.right() - left - 6.0).max(1.0);
    clip(ui, Some(Rect::new(left, header.y, max_width, header.h)));
    let player = &state.player;
    let lines = [
        (player.name.clone(), WHITE),
        (state.player_level_text(), YELLOW),
        (format!("Sức mạnh: {}", format_number_vi(player.power)), YELLOW),
        (format!("HP: {}", format_pet_resource(player.hp, player.max_hp)), YELLOW),
        (format!("KI: {}", format_pet_resource(player.mp, player.max_mp)), YELLOW),
        (
            format!(
                "Thể lực: {}",
                format_pet_resource(i64::from(player.stamina), i64::from(player.max_stamina)),
            ),
            YELLOW,
        ),
    ];
    let face = font(ui, true);
    let mut y = header.y + 2.0;
    for (line, color) in lines.iter().filter(|(line, _)| !line.is_empty()) {
        let width = width_with_font(line, 14.0, face);
        let size = 14.0 * (max_width / width.max(1.0)).min(1.0);
        text_with_font(ui, line, vec2(left, y), size, face, *color, 0);
        y += 15.0;
    }
    draw_stamina_bar(
        ui,
        assets,
        Rect::new(left, y, max_width.min(122.0), 7.0),
        player.stamina,
        player.max_stamina,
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

    let equip_len = state.player.equipment.len();
    let bag_len = state.player.inventory.len();
    let row_height = rich_item_row_pitch(unit);
    let grid_mode = state.mod_config.grid_inventory;
    let columns = 5usize;
    let cell_w = content.w / columns as f32;
    let cell_h = 48.0 * unit;
    let length = if grid_mode {
        let bag_rows = bag_len.div_ceil(columns);
        equip_len as f32 * row_height + bag_rows as f32 * cell_h + 14.0
    } else {
        (equip_len + bag_len).max(7) as f32 * row_height + 6.0
    };
    let ptr_input = input(ui, false);
    let click = ui
        .panel_ui
        .pet
        .right_list
        .update(content, length, false, ptr_input);
    clip(ui, Some(content));

    // 1. Master equipped items (rich rows)
    for slot in 0..equip_len {
        let top = content.y + 4.0 + slot as f32 * row_height - ui.panel_ui.pet.right_list.offset;
        let row = Rect::new(content.x, top, content.w, inventory_ui::RICH_ITEM_ROW_HEIGHT);
        if !row.overlaps(&content) {
            continue;
        }
        let item = state.player.equipment.get(slot).and_then(Option::as_ref);
        let choice = PetPopup::MasterEquipmentSlot(slot);
        let selected = ui.panel_ui.pet.popup == Some(choice)
            || ui.panel_ui.pet.focused_choice == Some(choice);
        let row_bounds = inventory_ui::draw_rich_item_row(
            ui, state, assets, net, content, top, item, true, selected, None, false,
        );
        if item.is_some() && click.is_some_and(|point| row_bounds.contains(point)) {
            ui.panel_ui.pet.focused_choice = Some(choice);
            ui.panel_ui.pet.popup = Some(choice);
            ui.panel_ui.pet.popup_align_right = true;
            ui.panel_ui.detail = ScrollState::default();
            ui.panel_ui.context_menu.open_rect(row_bounds);
            state.item_dialog_open = true;
        }
    }

    // 2. Master bag items (5-column Grid when `grid_inventory`, else List)
    if grid_mode {
        let bag_top = content.y + 4.0 + equip_len as f32 * row_height + 4.0;
        for bag_slot in 0..bag_len {
            let r = bag_slot / columns;
            let c = bag_slot % columns;
            let cell = Rect::new(
                content.x + c as f32 * cell_w + 1.0,
                bag_top + r as f32 * cell_h - ui.panel_ui.pet.right_list.offset,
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
            let choice = PetPopup::EquipBagSlot(bag_slot);
            let selected = ui.panel_ui.pet.popup == Some(choice)
                || ui.panel_ui.pet.focused_choice == Some(choice);
            inventory_ui::draw_grid_bag_cell(
                ui, state, assets, net, cell, item, bag_slot, selected,
            );
            if item.is_some() && click.is_some_and(|point| cell.contains(point)) {
                ui.panel_ui.pet.focused_choice = Some(choice);
                ui.panel_ui.pet.popup = Some(choice);
                ui.panel_ui.pet.popup_align_right = true;
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open_rect(cell);
                state.item_dialog_open = true;
            }
        }
    } else {
        let total_bag_rows = (equip_len + bag_len).max(7).saturating_sub(equip_len);
        for bag_slot in 0..total_bag_rows {
            let row_idx = equip_len + bag_slot;
            let top =
                content.y + 4.0 + row_idx as f32 * row_height - ui.panel_ui.pet.right_list.offset;
            let row = Rect::new(content.x, top, content.w, inventory_ui::RICH_ITEM_ROW_HEIGHT);
            if !row.overlaps(&content) {
                continue;
            }
            let item = state
                .player
                .inventory
                .get(bag_slot)
                .and_then(Option::as_ref);
            let choice = PetPopup::EquipBagSlot(bag_slot);
            let selected = ui.panel_ui.pet.popup == Some(choice)
                || ui.panel_ui.pet.focused_choice == Some(choice);
            let row_bounds = inventory_ui::draw_rich_item_row(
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
            if item.is_some() && click.is_some_and(|point| row_bounds.contains(point)) {
                ui.panel_ui.pet.focused_choice = Some(choice);
                ui.panel_ui.pet.popup = Some(choice);
                ui.panel_ui.pet.popup_align_right = true;
                ui.panel_ui.detail = ScrollState::default();
                ui.panel_ui.context_menu.open_rect(row_bounds);
                state.item_dialog_open = true;
            }
        }
    }
    clip(ui, None);
    scroll_arrows(
        ui,
        assets,
        content,
        ui.panel_ui.pet.right_list.offset,
        length,
        unit,
    );
    ui.capture_pointer(bounds);
}

/// Read-only base stats. The disciple spends its own potential on the server.
fn draw_pet_skills(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let area = pet_content_rect(layout);
    let unit = layout.unit;
    let row_height = (PET_SKILL_ROW_HEIGHT * unit).max(33.0);
    let banner_h = (64.0 * unit).max(38.0);
    let font = (23.0 * unit).clamp(12.0, 25.0);
    let rows = [
        ("HP gốc", state.pet.base_hp, ""),
        ("KI gốc", state.pet.base_mp, ""),
        ("Sức đánh gốc", state.pet.base_damage, ""),
        ("Giáp gốc", state.pet.base_defense, ""),
        ("Chí mạng gốc", i64::from(state.pet.base_critical), "%"),
    ];
    let length = banner_h + rows.len() as f32 * row_height + 4.0;
    let ptr_input = input(ui, false);
    ui.panel_ui.list.update(area, length, false, ptr_input);
    clip(ui, Some(area));
    let top = area.y - ui.panel_ui.list.offset;
    let banner = Rect::new(area.x + 2.0, top, area.w - 4.0, banner_h - 4.0);
    rounded(banner, 6.0, rgb(0x744e26));
    text(ui, "Đệ tử tự cộng chỉ số", vec2(banner.center().x, banner.y + (banner.h - font) * 0.5), font, true, WHITE, 2);
    for (index, (label, value, suffix)) in rows.into_iter().enumerate() {
        let row = Rect::new(area.x, top + banner_h + index as f32 * row_height, area.w, row_height - 2.0);
        if !row.overlaps(&area) {
            continue;
        }
        draw_list_row_card(row, rgb(15196114));
        let icon_size = row.h - 8.0;
        draw_ui_icon(ui, assets, net, STAT_ICON_IDS[index], Rect::new(row.x + 4.0, row.y + 4.0, icon_size, icon_size));
        text(
            ui, &format!("{label}: {}{suffix}", format_number_vi(value)),
            vec2(row.x + icon_size + 14.0, row.y + (row.h - font) * 0.5),
            font, true, INK, 0,
        );
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
}

fn draw_pet_status(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let area = pet_content_rect(layout);
    let unit = layout.unit;
    let labels = status_labels(state.player.gender);
    let total_rows = labels.len() + 1;
    let row_height = (61.0 * unit).max(32.0);
    let font = (23.0 * unit).clamp(13.0, 25.0);
    let header = (48.0 * unit).max(27.0);
    let length = header + total_rows as f32 * row_height;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, ptr_input);
    let (keyboard_row, keyboard_activate) =
        if unified_menu_ui::should_use_unified_menu(state.active_panel, state.mod_config.classic_menu) {
            ui.panel_ui.unified.keyboard_rows(total_rows)
        } else {
            (None, false)
        };
    if let Some(row) = keyboard_row {
        unified_menu_ui::reveal_keyboard_row(
            &mut ui.panel_ui.list,
            header + row as f32 * row_height,
            row_height,
            area.h,
            length,
        );
    }
    clip(ui, Some(area));
    let top = area.y - ui.panel_ui.list.offset;
    let status = current_status_name(state.pet.status);
    let banner = Rect::new(area.x, top, area.w, header - 4.0);
    rounded(banner, 5.0, rgb(0x744e26));
    text(ui, &format!("Hiện tại: {status}"), vec2(banner.center().x, top + (banner.h - font) * 0.5), font, true, WHITE, 2);
    for (index, label) in labels.iter().enumerate() {
        let row = Rect::new(
            area.x,
            top + header + index as f32 * row_height,
            area.w,
            row_height - 2.0 * unit,
        );
        if !row.overlaps(&area) {
            continue;
        }
        let active = i8::try_from(index).ok() == Some(state.pet.status);
        let focused = ui.panel_ui.pet.focused_status == Some(index);
        draw_list_row_card(
            row,
            if active {
                SELECTED
            } else if focused {
                rgb(16383818)
            } else {
                rgb(15196114)
            },
        );
        let caption = if active {
            format!("{label}  ✓")
        } else {
            (*label).to_owned()
        };
        text(
            ui,
            &caption,
            vec2(row.x + 12.0, row.y + (row.h - font) * 0.5),
            font,
            true,
            INK,
            0,
        );
        if keyboard_row == Some(index) {
            unified_menu_ui::draw_keyboard_focus(row);
        }
        if click.is_some_and(|point| row.contains(point)) || (keyboard_activate && keyboard_row == Some(index)) {
            ui.panel_ui.pet.focused_status = Some(index);
            if index == 5 {
                // Port of `Panel.doFirePetStatus` (`Panel.cs:8638-8641`): Yes/No confirmation for permanent fusion.
                ui.panel_ui.pet.popup = Some(PetPopup::ConfirmPermanentFusion);
                ui.panel_ui.pet.popup_align_right = false;
                state.item_dialog_open = true;
            } else if let Ok(status_byte) = i8::try_from(index) {
                let _ = net.send(build_pet_status(status_byte));
            }
        }
    }
    // Admin Disciple Transform toggle (status code 6: Broly Chibi <-> Normal form)
    let transform_idx = labels.len();
    let transform_row = Rect::new(
        area.x,
        top + header + transform_idx as f32 * row_height,
        area.w,
        row_height - 2.0 * unit,
    );
    if transform_row.overlaps(&area) {
        let focused = ui.panel_ui.pet.focused_status == Some(transform_idx);
        draw_list_row_card(
            transform_row,
            if focused {
                rgb(16383818)
            } else {
                rgb(0xf6dfad)
            },
        );
        let broly_active = state.pet.head == 2355;
        let transform_caption = if broly_active {
            "Biến hình (Đang: Broly Chibi → Bình thường)"
        } else {
            "Biến hình (Đệ Admin: Broly Chibi / Bình thường)"
        };
        text(
            ui,
            transform_caption,
            vec2(transform_row.x + 12.0, transform_row.y + (transform_row.h - font) * 0.5),
            (font * 0.92).max(12.0),
            true,
            Color::from_rgba(120, 48, 8, 255),
            0,
        );
        if keyboard_row == Some(transform_idx) {
            unified_menu_ui::draw_keyboard_focus(transform_row);
        }
        if click.is_some_and(|point| transform_row.contains(point))
            || (keyboard_activate && keyboard_row == Some(transform_idx))
        {
            ui.panel_ui.pet.focused_status = Some(transform_idx);
            let _ = net.send(build_pet_status(6));
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
}

pub(super) fn draw_item_detail(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let Some(popup_kind) = ui.panel_ui.pet.popup else {
        return;
    };
    let align_right = ui.panel_ui.pet.popup_align_right && dual_panel_enabled(ui.view);
    match popup_kind {
        PetPopup::UnequipSlot(slot) => {
            let Some(item) = state
                .pet
                .equipment
                .get(slot)
                .and_then(Option::as_ref)
                .cloned()
            else {
                ui.panel_ui.pet.popup = None;
                state.item_dialog_open = false;
                return;
            };
            let actions = vec!["Bỏ ra".to_owned()];
            match inventory_ui::draw_item_popup_aligned(
                ui,
                state,
                assets,
                net,
                &item,
                &actions,
                align_right,
            ) {
                Some(ContextMenuEvent::Action(0)) => {
                    if let Ok(slot_i8) = i8::try_from(slot) {
                        if net.send(build_transfer_item(TRANSFER_PET_BAG, slot_i8)) {
                            ui.panel_ui.pet.popup = None;
                            state.item_dialog_open = false;
                        }
                    }
                }
                Some(ContextMenuEvent::Dismiss) => {
                    ui.panel_ui.pet.popup = None;
                    state.item_dialog_open = false;
                }
                _ => {}
            }
            return;
        }
        PetPopup::EquipBagSlot(slot) => {
            let Some(item) = state
                .player
                .inventory
                .get(slot)
                .and_then(Option::as_ref)
                .cloned()
            else {
                ui.panel_ui.pet.popup = None;
                state.item_dialog_open = false;
                return;
            };
            let actions = vec!["Mặc cho\nđệ".to_owned(), "Sử dụng".to_owned()];
            match inventory_ui::draw_item_popup_aligned(
                ui,
                state,
                assets,
                net,
                &item,
                &actions,
                align_right,
            ) {
                Some(ContextMenuEvent::Action(0)) => {
                    if let Ok(slot_i8) = i8::try_from(slot) {
                        if net.send(build_transfer_item(TRANSFER_BAG_PET, slot_i8)) {
                            ui.panel_ui.pet.popup = None;
                            state.item_dialog_open = false;
                        }
                    }
                }
                Some(ContextMenuEvent::Action(1)) => {
                    if let Ok(slot_i8) = i8::try_from(slot) {
                        if net.send(build_transfer_item(TRANSFER_BAG_BODY, slot_i8)) {
                            ui.panel_ui.pet.popup = None;
                            state.item_dialog_open = false;
                        }
                    }
                }
                Some(ContextMenuEvent::Dismiss) => {
                    ui.panel_ui.pet.popup = None;
                    state.item_dialog_open = false;
                }
                _ => {}
            }
            return;
        }
        PetPopup::MasterEquipmentSlot(slot) => {
            let Some(item) = state
                .player
                .equipment
                .get(slot)
                .and_then(Option::as_ref)
                .cloned()
            else {
                ui.panel_ui.pet.popup = None;
                state.item_dialog_open = false;
                return;
            };
            let actions = vec!["Lấy ra".to_owned()];
            match inventory_ui::draw_item_popup_aligned(
                ui,
                state,
                assets,
                net,
                &item,
                &actions,
                align_right,
            ) {
                Some(ContextMenuEvent::Action(0)) => {
                    if let Ok(slot_i8) = i8::try_from(slot) {
                        if net.send(build_transfer_item(TRANSFER_BODY_BAG, slot_i8)) {
                            ui.panel_ui.pet.popup = None;
                            state.item_dialog_open = false;
                        }
                    }
                }
                Some(ContextMenuEvent::Dismiss) => {
                    ui.panel_ui.pet.popup = None;
                    state.item_dialog_open = false;
                }
                _ => {}
            }
            return;
        }
        PetPopup::ConfirmPermanentFusion => {}
    }

    let layout = SidebarLayout::new(ui.view);
    let box_w = 290.0 * layout.unit;
    let box_h = 150.0 * layout.unit;
    let popup = Rect::new(
        (layout.bounds.right() + 12.0).min(ui.view.width - box_w - 8.0),
        layout.content.y + 18.0 * layout.unit,
        box_w,
        box_h,
    );
    let ptr_input = input(ui, false);
    if ui
        .panel_ui
        .dismiss_outside(popup.contains(ptr_input.pointer), ptr_input)
    {
        ui.panel_ui.pet.popup = None;
        state.item_dialog_open = false;
        return;
    }
    ui.capture_pointer(popup);
    // Clean white rounded card with 2px black border matching our Item Detail card
    rounded(
        Rect::new(popup.x + 3.0, popup.y + 3.0, popup.w, popup.h),
        10.0,
        Color::from_rgba(0, 0, 0, 60),
    );
    rounded(popup, 10.0, WHITE);
    draw_rectangle_lines(popup.x, popup.y, popup.w, popup.h, 2.0, BLACK);

    match popup_kind {
        PetPopup::ConfirmPermanentFusion => {
            text(
                ui,
                "Hợp thể vĩnh viễn?",
                vec2(popup.center().x, popup.y + 16.0),
                16.5 * layout.unit,
                true,
                Color::from_rgba(198, 36, 28, 255),
                2,
            );
            text(
                ui,
                "Đệ tử sẽ hợp thể vĩnh viễn.",
                vec2(popup.center().x, popup.y + 48.0),
                14.5 * layout.unit,
                true,
                Color::from_rgba(74, 44, 12, 255),
                2,
            );
            let half = (popup.w - 40.0 * layout.unit) * 0.5;
            let yes = Rect::new(
                popup.x + 16.0 * layout.unit,
                popup.bottom() - 46.0 * layout.unit,
                half,
                34.0 * layout.unit,
            );
            let no = Rect::new(yes.right() + 8.0 * layout.unit, yes.y, half, yes.h);
            rounded(yes, 6.0, Color::from_rgba(192, 46, 38, 255));
            text(
                ui,
                "Đồng ý",
                vec2(yes.center().x, yes.y + 7.0 * layout.unit),
                15.0 * layout.unit,
                true,
                WHITE,
                2,
            );
            rounded(no, 6.0, Color::from_rgba(95, 95, 95, 255));
            text(
                ui,
                "Hủy",
                vec2(no.center().x, no.y + 7.0 * layout.unit),
                15.0 * layout.unit,
                true,
                WHITE,
                2,
            );
            if ui.pointer_tapped(yes) {
                let _ = net.send(build_pet_status(5));
                ui.panel_ui.pet.popup = None;
                state.item_dialog_open = false;
            } else if ui.pointer_tapped(no) {
                ui.panel_ui.pet.popup = None;
                state.item_dialog_open = false;
            }
        }
        PetPopup::UnequipSlot(_) | PetPopup::EquipBagSlot(_) | PetPopup::MasterEquipmentSlot(_) => {
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pet_equipment_rows_fit_at_small_menu_scales() {
        for unit in [0.4, 0.68, 1.0, 1.2] {
            let row_height = inventory_ui::RICH_ITEM_ROW_HEIGHT;
            let stride = rich_item_row_pitch(unit);
            assert!(stride >= row_height + 2.0);
        }
    }

    #[test]
    fn pet_resource_formats_current_and_maximum_with_dot_separators() {
        assert_eq!(format_pet_resource(100_000, 250_000), "100.000/250.000");
        assert_eq!(format_pet_resource(0, 623_464), "0/623.464");
    }

    #[test]
    fn pet_status_list_matches_csharp_race_rules() {
        assert_eq!(status_labels(0).len(), 5);
        assert_eq!(status_labels(2).len(), 5);
        assert_eq!(status_labels(1).len(), 6);
        assert_eq!(status_labels(1)[5], "Hợp thể vĩnh viễn");
    }

    #[test]
    fn pet_dual_panel_geometry_matches_csharp_width_rule() {
        let wide = UiView::new(1024.0, 600.0);
        assert!(dual_panel_enabled(wide));
        let right = right_panel_bounds(wide).unwrap();
        assert_eq!(right.x, 1024.0 - 350.0);
        assert_eq!(right.w, 350.0);
        assert_eq!(right.h, 600.0);

        let narrow = UiView {
            scale: 1.0,
            width: 640.0,
            height: 480.0,
        };
        assert!(!dual_panel_enabled(narrow));
        assert!(right_panel_bounds(narrow).is_none());
    }

    #[test]
    fn pet_info_request_coalesces_for_one_second_like_csharp_service() {
        let (mut net, sent) = NetworkSession::local();
        let mut pet_ui = PetPanelUi::default();
        let start = Instant::now();
        assert!(pet_ui.request_pet_info(&mut net, start));
        assert_eq!(sent.try_recv().unwrap(), build_pet_info());
        assert!(!pet_ui.request_pet_info(&mut net, start + Duration::from_millis(999)));
        assert!(sent.try_recv().is_err());
        assert!(pet_ui.request_pet_info(&mut net, start + Duration::from_secs(1)));
        assert_eq!(sent.try_recv().unwrap(), build_pet_info());
    }

}
