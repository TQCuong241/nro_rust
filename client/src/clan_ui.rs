use super::*;
use crate::clock::Instant;
use std::time::Duration;

const CLAN_ROW_HEIGHT: f32 = 52.0;
const CLAN_OPT_BG: u32 = 15723751;
const CLAN_OPT_SEL: u32 = 16383818;
const CLAN_ICON_BG: u32 = 9993045;
const CLAN_ICON_SEL: u32 = 9541120;
const CLAN_BLUE: u32 = 0x1e4ea8;
const CLAN_RED: u32 = 0xc81e1e;
const CLAN_GREEN_ROLE: u32 = 0x1b7a2c;

#[derive(Default)]
pub(in crate::render) struct ClanPanelUi {
    pub sub_tab: usize, // 0: Tin nhắn, 1: Thành viên
    next_refresh: Option<Instant>,
    pub selected_clan_id: Option<i32>,
    pub detail_clan: Option<crate::state::ClanSummary>,
    pub viewing_other_clan: Option<crate::state::ClanSummary>,
    pub confirm_leave: bool,
    pub chat_open: bool,
    pub chat_input: String,
    pub chat_focused: bool,
    pub editing_slogan: bool,
    pub slogan_input: String,
    pub choosing_flag: bool,
    pub search_bar_open: bool,
    pub search_query: String,
    pub search_focused: bool,
    pub creating_clan: bool,
    pub create_name: String,
    pub create_name_focused: bool,
    kick_confirm_focused: bool,
    pub selected_flag: Option<u8>,
}

impl ClanPanelUi {
    pub(super) fn clear_text_focus(&mut self) {
        self.chat_focused = false;
        self.search_focused = false;
        self.create_name_focused = false;
        self.editing_slogan = false;
    }

    pub(super) fn reset(&mut self) {
        self.sub_tab = 0;
        self.next_refresh = None;
        self.selected_clan_id = None;
        self.detail_clan = None;
        self.viewing_other_clan = None;
        self.confirm_leave = false;
        self.chat_open = false;
        self.chat_focused = false;
        self.editing_slogan = false;
        self.choosing_flag = false;
        self.search_bar_open = false;
        self.search_focused = false;
        self.creating_clan = false;
        self.create_name_focused = false;
    }

    pub(super) fn force_refresh(&mut self) {
        self.next_refresh = None;
    }

    fn maybe_refresh(&mut self, state: &GameState, net: &mut NetworkSession, now: Instant) {
        if self.next_refresh.is_some_and(|next| now < next) {
            return;
        }
        self.next_refresh = Some(now + Duration::from_secs(3));
        if state.player.clan_id > 0 {
            let _ = net.send(build_request_clan(-1));
        } else if let Ok(packet) = build_search_clan("") {
            let _ = net.send(packet);
        }
    }
}

fn role_label(role: i8) -> &'static str {
    match role {
        0 => "Bang chủ",
        1 => "Phó bang",
        _ => "Thành viên",
    }
}

fn role_color(role: i8) -> Color {
    match role {
        0 => rgb(CLAN_RED),
        1 => rgb(CLAN_GREEN_ROLE),
        _ => GREEN_INK,
    }
}

fn draw_clan_option_btn_visual(
    ui: &UiController,
    rect: Rect,
    label: &str,
    selected: bool,
    unit: f32,
) -> bool {
    let hovered = ui.capture_pointer(rect);
    let bg = if selected || hovered {
        CLAN_OPT_SEL
    } else {
        CLAN_OPT_BG
    };
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, rgb(bg));
    let parts: Vec<&str> = label.lines().collect();
    let line_h = 21.0 * unit;
    let total_h = parts.len() as f32 * line_h;
    let start_y = rect.y + ((rect.h - total_h) * 0.5).max(2.0 * unit);
    for (idx, part) in parts.iter().enumerate() {
        text(
            ui,
            part,
            vec2(rect.center().x, start_y + idx as f32 * line_h),
            17.0 * unit,
            selected,
            rgb(5592405),
            2,
        );
    }
    hovered
}

fn draw_clan_option_btn(
    ui: &UiController,
    rect: Rect,
    label: &str,
    selected: bool,
    unit: f32,
) -> bool {
    let hovered = draw_clan_option_btn_visual(ui, rect, label, selected, unit);
    hovered && is_mouse_button_released(MouseButton::Left)
}

fn draw_clan_info_bar(ui: &UiController, rect: Rect, caption: &str, unit: f32) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h - 2.0 * unit, rgb(15196114));
    text(
        ui,
        caption,
        vec2(rect.center().x, rect.y + (rect.h - 18.0 * unit) * 0.45),
        19.0 * unit,
        true,
        INK,
        2,
    );
}

fn draw_clan_flag_icon(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    img_id: u8,
    rect: Rect,
    unit: f32,
) {
    if let Some(icon_id) = state
        .clan
        .clan_images
        .get(&img_id)
        .and_then(|icons| icons.first().copied())
        .filter(|&id| id > 0)
    {
        draw_ui_icon(ui, assets, net, icon_id, rect);
        return;
    }
    if state.clan.requested_clan_images.insert(img_id) {
        let _ = net.send(crate::protocol::build_request_clan_image(img_id));
    }
    text(
        ui,
        &format!("#{img_id}"),
        vec2(rect.center().x, rect.y + 13.0 * unit),
        15.0 * unit,
        true,
        WHITE,
        2,
    );
}

fn draw_member_head(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    member: &crate::state::ClanMember,
    rect: Rect,
) {
    if member.head_icon >= 0 {
        draw_ui_icon(ui, assets, net, member.head_icon, rect);
        return;
    }
    let part_icon = usize::try_from(member.head)
        .ok()
        .and_then(|idx| assets.parts.get(idx))
        .and_then(|part| part.images.first())
        .map(|img| img.id)
        .filter(|&id| id > 0);
    if let Some(icon_id) = part_icon {
        draw_ui_icon(ui, assets, net, icon_id, rect);
    }
}

fn poll_text_input(enabled: bool, buf: &mut String, max_len: usize) -> bool {
    if !enabled {
        return false;
    }
    while let Some(ch) = get_char_pressed() {
        if ch == crate::text_edit::IME_BACKSPACE_CHAR {
            buf.pop();
        } else if !ch.is_control() && buf.chars().count() < max_len {
            buf.push(ch);
        }
    }
    if is_key_pressed(KeyCode::Backspace) {
        buf.pop();
    }
    is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter)
}

pub(super) fn draw_clan_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    ui.panel_ui.clan.maybe_refresh(state, net, Instant::now());

    if let Some(invite) = state.clan.pending_invite.clone() {
        draw_clan_invite_banner(ui, state, net, layout, &invite);
        return;
    }

    if state.clan.my_clan.is_some() {
        ui.panel_ui.clan.creating_clan = false;
        ui.panel_ui.clan.create_name_focused = false;
        draw_my_clan(ui, state, assets, net, layout);
    } else if ui.panel_ui.clan.creating_clan {
        draw_create_clan(ui, state, assets, net, layout);
    } else {
        draw_clan_search(ui, state, assets, net, layout);
    }
}

fn draw_clan_invite_banner(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
    layout: SidebarLayout,
    invite: &crate::state::ClanInvite,
) {
    let unit = layout.unit;
    let area = layout.content;
    draw_rectangle(area.x, area.y, area.w, 130.0 * unit, rgb(15196114));
    text(
        ui,
        "Lời mời vào bang",
        vec2(area.x + 12.0 * unit, area.y + 10.0 * unit),
        19.0 * unit,
        true,
        INK,
        0,
    );
    text(
        ui,
        &invite.text,
        vec2(area.x + 12.0 * unit, area.y + 38.0 * unit),
        16.0 * unit,
        false,
        GREEN_INK,
        0,
    );
    let half = (area.w - 36.0 * unit) * 0.5;
    let accept = Rect::new(
        area.x + 12.0 * unit,
        area.y + 84.0 * unit,
        half,
        32.0 * unit,
    );
    let decline = Rect::new(accept.right() + 12.0 * unit, accept.y, half, accept.h);
    draw_rectangle(accept.x, accept.y, accept.w, accept.h, rgb(0x2d5a2e));
    text(
        ui,
        "Đồng ý",
        vec2(accept.center().x, accept.y + 6.0 * unit),
        17.0 * unit,
        true,
        WHITE,
        2,
    );
    draw_rectangle(decline.x, decline.y, decline.w, decline.h, rgb(0x6b2d2d));
    text(
        ui,
        "Từ chối",
        vec2(decline.center().x, decline.y + 6.0 * unit),
        17.0 * unit,
        true,
        WHITE,
        2,
    );
    if ui.capture_pointer(accept) && is_mouse_button_released(MouseButton::Left) {
        if net.send(build_clan_invite(1, 0, invite.clan_id, invite.code)) {
            state.clan.pending_invite = None;
        }
    } else if ui.capture_pointer(decline) && is_mouse_button_released(MouseButton::Left) {
        let _ = net.send(build_clan_invite(2, 0, invite.clan_id, invite.code));
        state.clan.pending_invite = None;
    }
}

pub(in crate::render) fn submit_clan_creation(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
) -> bool {
    let panel = &mut ui.panel_ui.clan;
    let name = panel.create_name.trim();
    if name.is_empty() {
        return false;
    }
    let flag_id = panel
        .selected_flag
        .or_else(|| state.clan.flag_options.first().map(|f| f.id))
        .unwrap_or(0);
    let Ok(packet) = build_get_clan_flags(2, flag_id as i8, name) else {
        return false;
    };
    if net.send(packet) {
        panel.creating_clan = false;
        panel.create_name_focused = false;
        crate::mobile_touch::dismiss_os_keyboard(state);
        true
    } else {
        false
    }
}

fn draw_create_clan(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let area = layout.content;
    let classic = state.mod_config.classic_menu;
    let field_h = if classic { 30.0 } else { 40.0 } * unit;
    let mut name_x = area.x;
    if classic {
        let back_btn = Rect::new(area.x, area.y, 82.0 * unit, field_h);
        draw_rectangle(
            back_btn.x,
            back_btn.y,
            back_btn.w,
            back_btn.h,
            rgb(0x6c5942),
        );
        text(
            ui,
            "Quay lại",
            vec2(back_btn.center().x, back_btn.y + 6.0 * unit),
            16.0 * unit,
            true,
            WHITE,
            2,
        );
        if ui.pointer_tapped(back_btn) {
            ui.panel_ui.clan.creating_clan = false;
            ui.panel_ui.clan.create_name_focused = false;
            crate::mobile_touch::dismiss_os_keyboard(state);
            return;
        }
        name_x = back_btn.right() + 6.0 * unit;
    }

    let submit_w = if classic { 62.0 } else { 94.0 } * unit;
    let name_box = Rect::new(
        name_x,
        area.y,
        area.right() - name_x - submit_w - 4.0 * unit,
        field_h,
    );
    let submit_btn = Rect::new(name_box.right() + 4.0 * unit, area.y, submit_w, field_h);
    draw_rectangle(name_box.x, name_box.y, name_box.w, name_box.h, WHITE);
    if ui.pointer_tapped(name_box) {
        ui.panel_ui.clan.clear_text_focus();
        ui.panel_ui.clan.create_name_focused = true;
        if state.mod_config.mobile_mode {
            crate::mobile_touch::reopen_os_keyboard(state);
        }
    }
    draw_rectangle_lines(
        name_box.x,
        name_box.y,
        name_box.w,
        name_box.h,
        if ui.panel_ui.clan.create_name_focused {
            2.5
        } else {
            1.5
        },
        BORDER,
    );
    let text_active =
        ui.input_enabled.get() && !state.chat_input_open && ui.panel_ui.clan.create_name_focused;
    let submitted = poll_text_input(text_active, &mut ui.panel_ui.clan.create_name, 24);
    let display_name = if ui.panel_ui.clan.create_name.is_empty() {
        "Nhập tên bang..."
    } else {
        ui.panel_ui.clan.create_name.as_str()
    };
    text(
        ui,
        display_name,
        vec2(name_box.x + 6.0 * unit, name_box.center().y - 9.0 * unit),
        16.0 * unit,
        false,
        INK,
        0,
    );
    let clicked_submit = if classic {
        draw_rectangle(
            submit_btn.x,
            submit_btn.y,
            submit_btn.w,
            submit_btn.h,
            rgb(0x2d5a2e),
        );
        text(
            ui,
            "Tạo",
            vec2(submit_btn.center().x, submit_btn.y + 6.0 * unit),
            16.0 * unit,
            true,
            WHITE,
            2,
        );
        ui.pointer_tapped(submit_btn)
    } else {
        draw_clan_game_btn(ui, submit_btn, "Tạo bang", NroBtnKind::Green, unit)
    };
    if (submitted || clicked_submit) && submit_clan_creation(ui, state, net) {
        return;
    }

    let list_top = field_h + 6.0 * unit;
    let list_area = Rect::new(
        area.x,
        area.y + list_top,
        area.w,
        (area.h - list_top).max(40.0),
    );
    if state.clan.flag_options.is_empty() {
        text(
            ui,
            "Đang tải danh sách biểu tượng bang...",
            vec2(list_area.x + 10.0 * unit, list_area.y + 10.0 * unit),
            16.0 * unit,
            false,
            INK,
            0,
        );
        return;
    }
    let row_height = CLAN_ROW_HEIGHT * unit;
    let length = state.clan.flag_options.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(list_area, length, false, ptr_input);
    clip(ui, Some(list_area));
    for (index, flag) in state.clan.flag_options.iter().enumerate() {
        let row = Rect::new(
            list_area.x,
            list_area.y + index as f32 * row_height - ui.panel_ui.list.offset,
            list_area.w,
            row_height,
        );
        if !row.overlaps(&list_area) {
            continue;
        }
        let selected = ui.panel_ui.clan.selected_flag == Some(flag.id);
        draw_list_row_card(
            Rect::new(row.x, row.y, row.w, row.h - 2.0 * unit),
            if selected { SELECTED } else { rgb(15196114) },
        );
        text(
            ui,
            &format!("#{} {}", flag.id, flag.name),
            vec2(row.x + 10.0 * unit, row.y + 4.0 * unit),
            17.0 * unit,
            true,
            INK,
            0,
        );
        text(
            ui,
            &format!(
                "Vàng: {} | Ngọc: {}",
                format_number_vi(i64::from(flag.gold)),
                format_number_vi(i64::from(flag.gems))
            ),
            vec2(row.x + 10.0 * unit, row.y + 24.0 * unit),
            15.0 * unit,
            false,
            GREEN_INK,
            0,
        );
        if click.is_some_and(|p| row.contains(p)) {
            ui.panel_ui.clan.selected_flag = Some(flag.id);
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, list_area, ui.panel_ui.list.offset, length, unit);
}

fn draw_clan_search(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let classic = state.mod_config.classic_menu;
    let mut cur_y = layout.content.y;
    if classic {
        let bar_h = 46.0 * unit;
        draw_rectangle(
            layout.content.x,
            cur_y,
            layout.content.w,
            bar_h + 2.0 * unit,
            rgb(13811887),
        );
        let tab_w = 72.0 * unit;
        let start_x = layout.content.center().x - tab_w - unit;
        let find_btn = Rect::new(start_x, cur_y, tab_w, bar_h);
        let create_btn = Rect::new(find_btn.right() + 2.0 * unit, cur_y, tab_w, bar_h);
        if draw_clan_option_btn(
            ui,
            find_btn,
            "Tìm\nbang",
            ui.panel_ui.clan.search_bar_open,
            unit,
        ) {
            ui.panel_ui.clan.viewing_other_clan = None;
            ui.panel_ui.clan.search_bar_open = !ui.panel_ui.clan.search_bar_open;
            ui.panel_ui.clan.search_focused = ui.panel_ui.clan.search_bar_open;
        } else if draw_clan_option_btn(ui, create_btn, "Lập\nbang", false, unit) {
            ui.panel_ui.clan.creating_clan = true;
            ui.panel_ui.clan.clear_text_focus();
            crate::mobile_touch::dismiss_os_keyboard(state);
            ui.panel_ui.clan.search_bar_open = false;
            ui.panel_ui.clan.viewing_other_clan = None;
            if let Ok(packet) = build_get_clan_flags(1, 0, "") {
                let _ = net.send(packet);
            }
            return;
        }
        cur_y += bar_h + 2.0 * unit;
    }

    if ui.panel_ui.clan.search_bar_open {
        let field_h = if classic { 28.0 } else { 40.0 } * unit;
        let button_w = if classic { 56.0 } else { 94.0 } * unit;
        let search_box = Rect::new(
            layout.content.x,
            cur_y,
            layout.content.w - button_w - 2.0 * unit,
            field_h,
        );
        let go_btn = Rect::new(search_box.right() + 2.0 * unit, cur_y, button_w, field_h);
        draw_rectangle(
            search_box.x,
            search_box.y,
            search_box.w,
            search_box.h,
            WHITE,
        );
        draw_rectangle_lines(
            search_box.x,
            search_box.y,
            search_box.w,
            search_box.h,
            if ui.panel_ui.clan.search_focused {
                2.0
            } else {
                1.0
            },
            BORDER,
        );
        let hovered = ui.capture_pointer(search_box);
        let focus_search = if classic {
            hovered && is_mouse_button_released(MouseButton::Left)
        } else {
            ui.pointer_tapped(search_box)
        };
        if focus_search {
            ui.panel_ui.clan.search_focused = true;
        }
        let enter_search = if ui.panel_ui.clan.search_focused {
            poll_text_input(
                ui.input_enabled.get() && !state.chat_input_open,
                &mut ui.panel_ui.clan.search_query,
                24,
            )
        } else {
            false
        };
        let search_txt = if ui.panel_ui.clan.search_query.is_empty() {
            "Nhập tên bang cần tìm..."
        } else {
            ui.panel_ui.clan.search_query.as_str()
        };
        text(
            ui,
            search_txt,
            vec2(
                search_box.x + 6.0 * unit,
                search_box.center().y - 9.0 * unit,
            ),
            15.0 * unit,
            false,
            INK,
            0,
        );
        let clicked_search = if classic {
            draw_clan_option_btn(ui, go_btn, "Tìm", false, unit)
        } else {
            draw_clan_game_btn(ui, go_btn, "Tìm", NroBtnKind::Orange, unit)
        };
        if clicked_search || enter_search {
            let query = ui.panel_ui.clan.search_query.trim().to_owned();
            if let Ok(packet) = build_search_clan(&query) {
                let _ = net.send(packet);
            }
            ui.panel_ui.clan.search_bar_open = false;
            ui.panel_ui.clan.search_focused = false;
        }
        cur_y += field_h + 2.0 * unit;
    }

    // Viewing another clan's member list (`Panel.cs:9702` -> `view_clan_member`)
    if let Some(target_clan) = ui.panel_ui.clan.viewing_other_clan.clone() {
        let info_rect = Rect::new(layout.content.x, cur_y, layout.content.w, 28.0 * unit);
        draw_clan_info_bar(
            ui,
            info_rect,
            &format!("← Thành viên {}", target_clan.name),
            unit,
        );
        if ui.capture_pointer(info_rect) && is_mouse_button_released(MouseButton::Left) {
            ui.panel_ui.clan.viewing_other_clan = None;
            ui.panel_ui.list = ScrollState::default();
            return;
        }
        let list_y = cur_y + 29.0 * unit;
        let list_area = Rect::new(
            layout.content.x,
            list_y,
            layout.content.w,
            (layout.content.bottom() - list_y).max(40.0),
        );
        if state.clan.viewed_members.is_empty() {
            text(
                ui,
                "Đang tải danh sách thành viên...",
                vec2(list_area.center().x, list_area.y + 18.0 * unit),
                16.0 * unit,
                false,
                GREEN_INK,
                2,
            );
            return;
        }
        let row_height = CLAN_ROW_HEIGHT * unit;
        let icon_w = 40.0 * unit;
        let length = state.clan.viewed_members.len() as f32 * row_height;
        let ptr_input = input(ui, false);
        let _ = ui.panel_ui.list.update(list_area, length, false, ptr_input);
        clip(ui, Some(list_area));
        for (index, member) in state.clan.viewed_members.iter().enumerate() {
            let row = Rect::new(
                list_area.x,
                list_area.y + index as f32 * row_height - ui.panel_ui.list.offset,
                list_area.w,
                row_height,
            );
            if !row.overlaps(&list_area) {
                continue;
            }
            let h = row.h - 2.0 * unit;
            draw_rectangle(row.x, row.y, icon_w, h, rgb(CLAN_ICON_BG));
            draw_list_row_card(
                Rect::new(row.x + icon_w, row.y, row.w - icon_w, h),
                rgb(15196114),
            );
            draw_member_head(
                ui,
                assets,
                net,
                member,
                Rect::new(
                    row.x + 3.0 * unit,
                    row.y + 4.0 * unit,
                    34.0 * unit,
                    34.0 * unit,
                ),
            );
            text(
                ui,
                &member.name,
                vec2(row.x + icon_w + 6.0 * unit, row.y + 4.0 * unit),
                16.0 * unit,
                true,
                role_color(member.role),
                0,
            );
            text(
                ui,
                &format!("Sức mạnh: {}", member.power_text),
                vec2(row.x + icon_w + 6.0 * unit, row.y + 24.0 * unit),
                14.0 * unit,
                false,
                rgb(CLAN_BLUE),
                0,
            );
            draw_ui_icon(
                ui,
                assets,
                net,
                7223,
                Rect::new(
                    row.right() - 22.0 * unit,
                    row.y + 4.0 * unit,
                    16.0 * unit,
                    16.0 * unit,
                ),
            );
            text(
                ui,
                &member.clan_point.to_string(),
                vec2(row.right() - 26.0 * unit, row.y + 5.0 * unit),
                14.0 * unit,
                false,
                rgb(CLAN_BLUE),
                1,
            );
        }
        clip(ui, None);
        scroll_arrows(ui, assets, list_area, ui.panel_ui.list.offset, length, unit);
        return;
    }

    // Row 1: "Danh sách bang" — same ITEM_HEIGHT as C# rows (Panel.cs:6054-6061, 9686-9688)
    let info_rect = Rect::new(layout.content.x, cur_y, layout.content.w, 48.0 * unit);
    draw_clan_info_bar(ui, info_rect, "Danh sách bang", unit);
    if ui.capture_pointer(info_rect) && is_mouse_button_released(MouseButton::Left) {
        if let Ok(packet) = build_search_clan("") {
            let _ = net.send(packet);
        }
    }

    let list_y = cur_y + 48.0 * unit;
    let list_area = Rect::new(
        layout.content.x,
        list_y,
        layout.content.w,
        (layout.content.bottom() - list_y).max(40.0),
    );
    if state.clan.search_results.is_empty() {
        let msg = state
            .clan
            .search_report
            .clone()
            .unwrap_or_else(|| "Đang tải danh sách bang...".to_owned());
        text(
            ui,
            &msg,
            vec2(list_area.center().x, list_area.y + 18.0 * unit),
            16.0 * unit,
            false,
            GREEN_INK,
            2,
        );
        return;
    }

    let row_height = CLAN_ROW_HEIGHT * unit;
    let icon_w = 48.0 * unit;
    let length = state.clan.search_results.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(list_area, length, false, ptr_input);
    let results = state.clan.search_results.clone();
    clip(ui, Some(list_area));
    for (index, clan) in results.iter().enumerate() {
        let row = Rect::new(
            list_area.x,
            list_area.y + index as f32 * row_height - ui.panel_ui.list.offset,
            list_area.w,
            row_height,
        );
        if !row.overlaps(&list_area) {
            continue;
        }
        let selected = ui.panel_ui.clan.selected_clan_id == Some(clan.id);
        let h = row.h - 2.0 * unit;
        let icon_rect = Rect::new(row.x, row.y, icon_w, h);
        draw_rectangle(
            icon_rect.x,
            icon_rect.y,
            icon_rect.w,
            icon_rect.h,
            rgb(if selected {
                CLAN_ICON_SEL
            } else {
                CLAN_ICON_BG
            }),
        );
        draw_list_row_card(
            Rect::new(row.x + icon_w, row.y, row.w - icon_w, h),
            rgb(if selected { CLAN_OPT_SEL } else { 15196114 }),
        );
        draw_clan_flag_icon(ui, state, assets, net, clan.img_id, icon_rect, unit);
        let name_display = if clan.name.chars().count() > 23 {
            format!("{}...", clan.name.chars().take(23).collect::<String>())
        } else {
            clan.name.clone()
        };
        text(
            ui,
            &name_display,
            vec2(row.x + icon_w + 8.0 * unit, row.y + 4.0 * unit),
            18.0 * unit,
            true,
            GREEN_INK,
            0,
        );
        if !clan.slogan.trim().is_empty() {
            text(
                ui,
                &clan.slogan,
                vec2(row.x + icon_w + 8.0 * unit, row.y + 24.0 * unit),
                15.0 * unit,
                false,
                rgb(CLAN_BLUE),
                0,
            );
        }
        text(
            ui,
            &format!("{}/{}", clan.curr_member, clan.max_member),
            vec2(row.right() - 8.0 * unit, row.y + 4.0 * unit),
            18.0 * unit,
            true,
            GREEN_INK,
            1,
        );
        if click.is_some_and(|point| row.contains(point)) {
            ui.panel_ui.clan.selected_clan_id = Some(clan.id);
            ui.panel_ui.clan.detail_clan = Some(clan.clone());
            ui.panel_ui.detail = ScrollState::default();
            ui.panel_ui.context_menu.open(row.bottom());
            state.item_dialog_open = true;
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, list_area, ui.panel_ui.list.offset, length, unit);
}

/// Port of `Panel.cs:1772-1802` (`addClanDetail`) + `Panel.cs:9700-9705`:
/// side white detail popup with Clan flag icon, info, and "Xin vào bang" / "Xem thành viên" actions.
pub(super) fn draw_clan_detail(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let Some(clan) = ui.panel_ui.clan.detail_clan.clone() else {
        return;
    };
    let actions = ["Xin vào\nbang".to_owned(), "Xem\nthành viên".to_owned()];
    let mut rows: Vec<(String, bool, Color)> = vec![(clan.name.clone(), true, INK)];
    if !clan.slogan.trim().is_empty() {
        for line in lines(ui, &clan.slogan, 280.0, 16.0, true) {
            rows.push((line, true, rgb(CLAN_BLUE)));
        }
    }
    rows.push(("--".to_owned(), false, BLACK));
    rows.push((
        format!("Bang chủ: {}", clan.leader_name),
        true,
        rgb(CLAN_RED),
    ));
    rows.push((
        format!("Điểm thành tích: {}", clan.power_text),
        true,
        rgb(CLAN_GREEN_ROLE),
    ));
    rows.push((
        format!("Thành viên: {}/{}", clan.curr_member, clan.max_member),
        false,
        GREEN_INK,
    ));

    let menu = ContextMenuLayout::new(
        ui.view,
        ui.panel_ui.context_menu.anchor_y,
        actions.len(),
        rows.len() as f32 * 24.0 + 36.0,
    );
    let panel = menu.detail;
    native_dialog(assets, panel, 1.0);
    let icon_rect = Rect::new(panel.x + 8.0, panel.y + 8.0, 38.0, 38.0);
    draw_clan_flag_icon(ui, state, assets, net, clan.img_id, icon_rect, 1.0);

    let area = Rect::new(
        panel.x + 12.0,
        panel.y + 10.0,
        panel.w - 24.0,
        panel.h - 20.0,
    );
    for (index, (line, bold, color)) in rows.iter().enumerate() {
        let top = area.y + index as f32 * 24.0;
        if line == "--" {
            draw_rectangle(area.x + 10.0, top + 11.0, area.w - 20.0, 2.0, BLACK);
        } else {
            text(
                ui,
                line,
                vec2(panel.center().x, top),
                if *bold { 17.0 } else { 15.0 },
                *bold,
                *color,
                2,
            );
        }
    }
    match draw_context_actions(ui, assets, menu, &actions) {
        Some(ContextMenuEvent::Action(0)) => {
            let _ = net.send(build_clan_ask_join(clan.id));
            ui.panel_ui.clan.detail_clan = None;
            state.item_dialog_open = false;
        }
        Some(ContextMenuEvent::Action(1)) => {
            let _ = net.send(build_clan_member_list(clan.id));
            ui.panel_ui.clan.viewing_other_clan = Some(clan);
            ui.panel_ui.clan.detail_clan = None;
            ui.panel_ui.list = ScrollState::default();
            state.item_dialog_open = false;
        }
        Some(ContextMenuEvent::Dismiss) => {
            ui.panel_ui.clan.detail_clan = None;
            state.item_dialog_open = false;
        }
        _ => {}
    }
}

fn clan_message_text(msg: &crate::state::ClanMessageEntry) -> String {
    match msg.msg_type {
        0 => msg.text.clone(),
        1 => format!("Xin đậu ({}/{})", msg.receive, msg.max_cap),
        2 => "Xin vào bang hội".to_owned(),
        _ => String::new(),
    }
}

fn draw_my_clan(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let Some(clan) = state.clan.my_clan.clone() else {
        return;
    };
    let unit = layout.unit;
    let bar_h = 30.0 * unit;

    // Exact C# Panel.cs:3522-3564 `clansOption` strip
    let options: Vec<(&str, u8)> = if ui.panel_ui.clan.sub_tab == 0 {
        if clan.members.len() > 1 {
            vec![("Chat bang", 0), ("Xin đậu", 1), ("Thành viên", 2)]
        } else {
            vec![("Chat bang", 0), ("Thành viên", 2)]
        }
    } else if clan.my_role > 0 {
        vec![("Tin nhắn", 3), ("Rời bang", 4)]
    } else if clan.members.len() > 1 {
        vec![
            ("Tin nhắn", 3),
            ("Rời bang", 4),
            ("Khẩu hiệu", 5),
            ("Biểu tượng", 6),
        ]
    } else {
        vec![("Tin nhắn", 3), ("Khẩu hiệu", 5), ("Biểu tượng", 6)]
    };

    let btn_w = layout.content.w / options.len() as f32;
    for (idx, (label, action)) in options.into_iter().enumerate() {
        let btn = Rect::new(
            layout.content.x + idx as f32 * btn_w,
            layout.content.y,
            btn_w - 2.0 * unit,
            bar_h,
        );
        let active = (action == 0 && ui.panel_ui.clan.chat_open)
            || (action == 4 && ui.panel_ui.clan.confirm_leave)
            || (action == 5 && ui.panel_ui.clan.editing_slogan)
            || (action == 6 && ui.panel_ui.clan.choosing_flag);
        if draw_clan_option_btn(ui, btn, label, active, unit) {
            match action {
                0 => {
                    ui.panel_ui.clan.chat_open = !ui.panel_ui.clan.chat_open;
                    ui.panel_ui.clan.chat_focused = ui.panel_ui.clan.chat_open;
                }
                1 => {
                    let _ = net.send(build_clan_ask_pea());
                }
                2 => {
                    ui.panel_ui.clan.sub_tab = 1;
                    ui.panel_ui.clan.chat_open = false;
                    ui.panel_ui.clan.chat_focused = false;
                    ui.panel_ui.list = ScrollState::default();
                }
                3 => {
                    ui.panel_ui.clan.sub_tab = 0;
                    ui.panel_ui.clan.confirm_leave = false;
                    ui.panel_ui.clan.editing_slogan = false;
                    ui.panel_ui.clan.choosing_flag = false;
                    ui.panel_ui.list = ScrollState::default();
                }
                4 => {
                    ui.panel_ui.clan.confirm_leave = !ui.panel_ui.clan.confirm_leave;
                    ui.panel_ui.clan.editing_slogan = false;
                    ui.panel_ui.clan.choosing_flag = false;
                }
                5 => {
                    ui.panel_ui.clan.editing_slogan = !ui.panel_ui.clan.editing_slogan;
                    ui.panel_ui.clan.confirm_leave = false;
                    ui.panel_ui.clan.choosing_flag = false;
                    if ui.panel_ui.clan.editing_slogan {
                        ui.panel_ui.clan.slogan_input = clan.slogan.clone();
                    }
                }
                6 => {
                    ui.panel_ui.clan.choosing_flag = !ui.panel_ui.clan.choosing_flag;
                    ui.panel_ui.clan.confirm_leave = false;
                    ui.panel_ui.clan.editing_slogan = false;
                    if ui.panel_ui.clan.choosing_flag {
                        if let Ok(packet) = build_get_clan_flags(3, 0, "") {
                            let _ = net.send(packet);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let info_y = layout.content.y + bar_h + 2.0 * unit;
    let info_title = if ui.panel_ui.clan.sub_tab == 0 {
        "Tin nhắn".to_owned()
    } else {
        format!("Thành viên {}", clan.name)
    };
    draw_clan_info_bar(
        ui,
        Rect::new(layout.content.x, info_y, layout.content.w, 26.0 * unit),
        &info_title,
        unit,
    );

    let area = Rect::new(
        layout.content.x,
        info_y + 28.0 * unit,
        layout.content.w,
        (layout.content.bottom() - (info_y + 28.0 * unit)).max(40.0),
    );

    if ui.panel_ui.clan.sub_tab == 0 {
        let mut list_top = area.y;
        if ui.panel_ui.clan.chat_open {
            let chat_box = Rect::new(area.x, area.y, area.w - 64.0 * unit, 28.0 * unit);
            let send_btn = Rect::new(
                chat_box.right() + 4.0 * unit,
                area.y,
                60.0 * unit,
                28.0 * unit,
            );
            draw_rectangle(chat_box.x, chat_box.y, chat_box.w, chat_box.h, WHITE);
            draw_rectangle_lines(
                chat_box.x,
                chat_box.y,
                chat_box.w,
                chat_box.h,
                if ui.panel_ui.clan.chat_focused {
                    2.0
                } else {
                    1.0
                },
                BORDER,
            );
            if ui.capture_pointer(chat_box) && is_mouse_button_released(MouseButton::Left) {
                ui.panel_ui.clan.chat_focused = true;
            }
            let enter_send = if ui.panel_ui.clan.chat_focused {
                poll_text_input(
                    ui.input_enabled.get() && !state.chat_input_open,
                    &mut ui.panel_ui.clan.chat_input,
                    80,
                )
            } else {
                false
            };
            let placeholder = if ui.panel_ui.clan.chat_input.is_empty() {
                "Nhập tin nhắn bang..."
            } else {
                ui.panel_ui.clan.chat_input.as_str()
            };
            text(
                ui,
                placeholder,
                vec2(chat_box.x + 6.0 * unit, chat_box.y + 5.0 * unit),
                15.0 * unit,
                false,
                INK,
                0,
            );
            let clicked_send = draw_clan_option_btn(ui, send_btn, "Gửi", false, unit);
            if enter_send || clicked_send {
                if !ui.panel_ui.clan.chat_input.trim().is_empty() {
                    let msg_text = ui.panel_ui.clan.chat_input.trim().to_owned();
                    if let Ok(packet) = build_clan_chat(&msg_text) {
                        if net.send(packet) {
                            ui.panel_ui.clan.chat_input.clear();
                        }
                    }
                }
                if state.mod_config.mobile_mode {
                    // Close the soft keyboard after sending while keeping the Clan menu open.
                    ui.panel_ui.clan.chat_focused = false;
                }
            }
            list_top += 32.0 * unit;
        }

        let msg_area = Rect::new(
            area.x,
            list_top,
            area.w,
            (area.bottom() - list_top).max(40.0),
        );
        if clan.messages.is_empty() {
            text(
                ui,
                "Chưa có tin nhắn bang hội",
                vec2(msg_area.center().x, msg_area.y + 24.0 * unit),
                16.0 * unit,
                false,
                GREEN_INK,
                2,
            );
            return;
        }
        let body_size = 15.0 * unit;
        let line_h = 17.0 * unit;
        let mut length = 0.0;
        let rows: Vec<_> = clan
            .messages
            .iter()
            .map(|msg| {
                let body = clan_message_text(msg);
                let reserved = match msg.msg_type {
                    1 if msg.player_id != state.player.id && msg.receive < msg.max_cap => 70.0,
                    2 if clan.my_role <= 1 => 104.0,
                    _ => 0.0,
                };
                let lines = crate::login::wrap_native_text(
                    &body,
                    (msg_area.w - (16.0 + reserved) * unit).max(body_size),
                    |line| width(ui, line, body_size, false),
                );
                let row_height =
                    ((32.0 * unit) + lines.len() as f32 * line_h).max(CLAN_ROW_HEIGHT * unit);
                let y = length;
                length += row_height;
                (msg, lines, y, row_height)
            })
            .collect();
        let ptr_input = input(ui, false);
        let click = ui.panel_ui.list.update(msg_area, length, false, ptr_input);
        clip(ui, Some(msg_area));
        for (msg, lines, y, row_height) in rows {
            let row = Rect::new(
                msg_area.x,
                msg_area.y + y - ui.panel_ui.list.offset,
                msg_area.w,
                row_height,
            );
            if !row.overlaps(&msg_area) {
                continue;
            }
            draw_rectangle(row.x, row.y, row.w, row.h - 2.0 * unit, rgb(15196114));
            let header_text = if msg.msg_type == 2 {
                format!("{} • Xin vào bang", msg.player_name)
            } else {
                format!("{} ({})", msg.player_name, role_label(msg.role))
            };
            let header_color = if msg.msg_type == 2 {
                Color::from_rgba(182, 86, 12, 255)
            } else {
                role_color(msg.role)
            };
            text(
                ui,
                &header_text,
                vec2(row.x + 8.0 * unit, row.y + 4.0 * unit),
                16.0 * unit,
                true,
                header_color,
                0,
            );
            for (index, line) in lines.iter().enumerate() {
                text(
                    ui,
                    line,
                    vec2(
                        row.x + 8.0 * unit,
                        row.y + 24.0 * unit + index as f32 * line_h,
                    ),
                    body_size,
                    false,
                    GREEN_INK,
                    0,
                );
            }
            if msg.msg_type == 1 && msg.player_id != state.player.id && msg.receive < msg.max_cap {
                let donate_btn = Rect::new(
                    row.right() - 70.0 * unit,
                    row.y + 9.0 * unit,
                    64.0 * unit,
                    28.0 * unit,
                );
                let _ = draw_clan_option_btn_visual(ui, donate_btn, "Cho đậu", false, unit);
                if click.is_some_and(|p| donate_btn.contains(p)) {
                    let _ = net.send(build_clan_donate(msg.id));
                }
            } else if msg.msg_type == 2 && clan.my_role <= 1 {
                let ok_btn = Rect::new(
                    row.right() - 104.0 * unit,
                    row.y + 9.0 * unit,
                    48.0 * unit,
                    28.0 * unit,
                );
                let no_btn = Rect::new(
                    row.right() - 52.0 * unit,
                    row.y + 9.0 * unit,
                    48.0 * unit,
                    28.0 * unit,
                );
                let _ = draw_clan_option_btn_visual(ui, ok_btn, "Nhận", false, unit);
                let _ = draw_clan_option_btn_visual(ui, no_btn, "Hủy", false, unit);
                if click.is_some_and(|p| ok_btn.contains(p)) {
                    let _ = net.send(build_clan_join_decision(msg.id, 0));
                } else if click.is_some_and(|p| no_btn.contains(p)) {
                    let _ = net.send(build_clan_join_decision(msg.id, 1));
                }
            }
        }
        clip(ui, None);
        scroll_arrows(ui, assets, msg_area, ui.panel_ui.list.offset, length, unit);
        return;
    }

    // Member view (`sub_tab == 1`) with inline Leave / Slogan / Flag controls matching C#
    let mut list_top = area.y;
    if ui.panel_ui.clan.confirm_leave {
        let half = (area.w - 6.0 * unit) * 0.5;
        let yes = Rect::new(area.x, list_top, half, 28.0 * unit);
        let no = Rect::new(yes.right() + 6.0 * unit, list_top, half, 28.0 * unit);
        if draw_clan_option_btn(ui, yes, "Xác nhận rời bang", true, unit) {
            let _ = net.send(build_clan_leave());
            ui.panel_ui.clan.confirm_leave = false;
        } else if draw_clan_option_btn(ui, no, "Hủy", false, unit) {
            ui.panel_ui.clan.confirm_leave = false;
        }
        list_top += 32.0 * unit;
    } else if ui.panel_ui.clan.editing_slogan {
        let box_rect = Rect::new(area.x, list_top, area.w - 64.0 * unit, 28.0 * unit);
        let save_btn = Rect::new(
            box_rect.right() + 4.0 * unit,
            list_top,
            60.0 * unit,
            28.0 * unit,
        );
        draw_rectangle(box_rect.x, box_rect.y, box_rect.w, box_rect.h, WHITE);
        draw_rectangle_lines(box_rect.x, box_rect.y, box_rect.w, box_rect.h, 1.5, BORDER);
        let submitted = poll_text_input(
            ui.input_enabled.get() && !state.chat_input_open,
            &mut ui.panel_ui.clan.slogan_input,
            40,
        );
        text(
            ui,
            if ui.panel_ui.clan.slogan_input.is_empty() {
                "Nhập khẩu hiệu..."
            } else {
                ui.panel_ui.clan.slogan_input.as_str()
            },
            vec2(box_rect.x + 6.0 * unit, box_rect.y + 5.0 * unit),
            15.0 * unit,
            false,
            INK,
            0,
        );
        if submitted || draw_clan_option_btn(ui, save_btn, "Lưu", false, unit) {
            if let Ok(packet) =
                build_get_clan_flags(4, clan.img_id as i8, ui.panel_ui.clan.slogan_input.trim())
            {
                let _ = net.send(packet);
            }
            ui.panel_ui.clan.editing_slogan = false;
        }
        list_top += 32.0 * unit;
    } else if ui.panel_ui.clan.choosing_flag {
        let flags = state.clan.flag_options.clone();
        let flag_area = Rect::new(
            area.x,
            list_top,
            area.w,
            (area.bottom() - list_top).max(40.0),
        );
        let row_height = CLAN_ROW_HEIGHT * unit;
        let icon_w = 40.0 * unit;
        let length = flags.len() as f32 * row_height;
        let ptr_input = input(ui, false);
        let click = ui.panel_ui.list.update(flag_area, length, false, ptr_input);
        clip(ui, Some(flag_area));
        for (index, flag) in flags.iter().enumerate() {
            let row = Rect::new(
                flag_area.x,
                flag_area.y + index as f32 * row_height - ui.panel_ui.list.offset,
                flag_area.w,
                row_height,
            );
            if !row.overlaps(&flag_area) {
                continue;
            }
            let h = row.h - 2.0 * unit;
            let icon_rect = Rect::new(row.x, row.y, icon_w, h);
            draw_rectangle(
                icon_rect.x,
                icon_rect.y,
                icon_rect.w,
                icon_rect.h,
                rgb(CLAN_ICON_BG),
            );
            draw_list_row_card(
                Rect::new(row.x + icon_w, row.y, row.w - icon_w, h),
                rgb(15196114),
            );
            draw_clan_flag_icon(ui, state, assets, net, flag.id, icon_rect, unit);
            text(
                ui,
                &flag.name,
                vec2(row.x + icon_w + 6.0 * unit, row.y + 4.0 * unit),
                16.0 * unit,
                true,
                INK,
                0,
            );
            text(
                ui,
                &format!(
                    "Vàng: {} | Ngọc: {}",
                    format_number_vi(i64::from(flag.gold)),
                    format_number_vi(i64::from(flag.gems))
                ),
                vec2(row.x + icon_w + 6.0 * unit, row.y + 24.0 * unit),
                14.0 * unit,
                false,
                GREEN_INK,
                0,
            );
            if click.is_some_and(|p| row.contains(p)) {
                if let Ok(packet) = build_get_clan_flags(4, flag.id as i8, &clan.slogan) {
                    let _ = net.send(packet);
                }
                ui.panel_ui.clan.choosing_flag = false;
            }
        }
        clip(ui, None);
        scroll_arrows(ui, assets, flag_area, ui.panel_ui.list.offset, length, unit);
        return;
    }

    let member_area = Rect::new(
        area.x,
        list_top,
        area.w,
        (area.bottom() - list_top).max(40.0),
    );
    let row_height = CLAN_ROW_HEIGHT * unit;
    let icon_w = 40.0 * unit;
    let length = clan.members.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let click = ui
        .panel_ui
        .list
        .update(member_area, length, false, ptr_input);
    let mut remote_action = None;
    clip(ui, Some(member_area));
    for (index, member) in clan.members.iter().enumerate() {
        let row = Rect::new(
            member_area.x,
            member_area.y + index as f32 * row_height - ui.panel_ui.list.offset,
            member_area.w,
            row_height,
        );
        if !row.overlaps(&member_area) {
            continue;
        }
        let h = row.h - 2.0 * unit;
        draw_rectangle(row.x, row.y, icon_w, h, rgb(CLAN_ICON_BG));
        draw_rectangle(row.x + icon_w, row.y, row.w - icon_w, h, rgb(15196114));
        draw_member_head(
            ui,
            assets,
            net,
            member,
            Rect::new(
                row.x + 3.0 * unit,
                row.y + 4.0 * unit,
                34.0 * unit,
                34.0 * unit,
            ),
        );
        text(
            ui,
            &member.name,
            vec2(row.x + icon_w + 6.0 * unit, row.y + 4.0 * unit),
            16.0 * unit,
            true,
            role_color(member.role),
            0,
        );
        text(
            ui,
            &format!("Sức mạnh: {}", member.power_text),
            vec2(row.x + icon_w + 6.0 * unit, row.y + 24.0 * unit),
            14.0 * unit,
            false,
            rgb(CLAN_BLUE),
            0,
        );
        draw_ui_icon(
            ui,
            assets,
            net,
            7223,
            Rect::new(
                row.right() - 22.0 * unit,
                row.y + 4.0 * unit,
                16.0 * unit,
                16.0 * unit,
            ),
        );
        text(
            ui,
            &member.clan_point.to_string(),
            vec2(row.right() - 26.0 * unit, row.y + 5.0 * unit),
            14.0 * unit,
            false,
            rgb(CLAN_BLUE),
            1,
        );
        if clan.my_role == 0 && member.id != state.player.id {
            let kick_btn = Rect::new(
                row.right() - 48.0 * unit,
                row.y + 22.0 * unit,
                44.0 * unit,
                22.0 * unit,
            );
            let role_btn = Rect::new(
                kick_btn.x - 50.0 * unit,
                row.y + 22.0 * unit,
                46.0 * unit,
                22.0 * unit,
            );
            let next_role = if member.role == 1 { 2 } else { 1 };
            let role_txt = if member.role == 1 { "Hạ" } else { "Phó" };
            let _ = draw_clan_option_btn_visual(ui, role_btn, role_txt, false, unit);
            let _ = draw_clan_option_btn_visual(ui, kick_btn, "Đuổi", false, unit);
            if click.is_some()
                && kick_btn
                    .intersect(member_area)
                    .is_some_and(|rect| ui.pointer_tapped(rect))
            {
                ui.panel_ui.clan.kick_confirm_focused = false;
                state.clan.pending_kick_member = Some(member.id);
            } else if click.is_some_and(|p| role_btn.contains(p)) {
                remote_action = Some((member.id, next_role));
            }
        }
    }
    clip(ui, None);
    scroll_arrows(
        ui,
        assets,
        member_area,
        ui.panel_ui.list.offset,
        length,
        unit,
    );
    if let Some((member_id, role)) = remote_action {
        let _ = net.send(build_clan_remote(member_id, role));
    }
}

/// Computes normalized clan EXP bar fill ratio in `0.0..=1.0`.
pub(super) fn clan_exp_ratio(clan: &crate::state::ClanInfo) -> f32 {
    if clan.next_level_exp > 0 {
        (clan.clan_point.max(0) as f32 / clan.next_level_exp as f32).clamp(0.0, 1.0)
    } else if clan.next_level_exp == 0 {
        1.0
    } else {
        0.0
    }
}

fn format_clan_power(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(v) = trimmed.parse::<i64>() {
        if v >= 1_000_000_000 {
            let whole = v / 1_000_000_000;
            let frac = (v % 1_000_000_000) / 10_000_000;
            if frac == 0 {
                format!("{} Tỉ", format_number_vi(whole))
            } else if frac % 10 == 0 {
                format!("{},{} Tỉ", format_number_vi(whole), frac / 10)
            } else {
                format!("{},{frac:02} Tỉ", format_number_vi(whole))
            }
        } else {
            format_number_vi(v)
        }
    } else {
        trimmed.to_owned()
    }
}

fn unified_clan_unit(card: Rect, menu_unit: f32) -> f32 {
    // Give the clan its own readable scale while keeping room for the composers and lists.
    (menu_unit * 1.22)
        .clamp(0.92, 1.4)
        .min(card.w / 480.0)
        .min(card.h / 380.0)
}

fn draw_clan_game_btn(
    ui: &UiController,
    rect: Rect,
    label: &str,
    kind: NroBtnKind,
    unit: f32,
) -> bool {
    let hovered = ui.capture_pointer(rect);
    let fs = (17.0 * unit).min(rect.h * 0.54);
    ui.draw_nro_game_button(rect, label, fs, kind, hovered);
    ui.pointer_tapped(rect)
}

pub(super) fn draw_clan_kick_confirmation(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
) {
    let Some(member_id) = state.clan.pending_kick_member else {
        return;
    };
    let member = state
        .clan
        .my_clan
        .as_ref()
        .filter(|clan| clan.my_role == 0)
        .and_then(|clan| {
            clan.members
                .iter()
                .find(|member| member.id == member_id && member.id != state.player.id)
        });
    let Some(member) = member else {
        state.clan.pending_kick_member = None;
        return;
    };
    let unit = (ui.view.height / 480.0).clamp(0.8, 1.3);
    let w = (460.0 * unit).min(ui.view.width - 24.0);
    let name_and_role = format!("{} ({})", member.name, role_label(member.role));
    let lines = crate::login::wrap_native_text(&name_and_role, w - 32.0 * unit, |line| {
        width(ui, line, 17.0 * unit, false)
    });
    let line_h = 21.0 * unit;
    let h = 117.0 * unit + lines.len() as f32 * line_h;
    let popup = Rect::new((ui.view.width - w) * 0.5, (ui.view.height - h) * 0.5, w, h);
    let screen = ui.full_screen_rect();
    draw_rectangle(
        screen.x,
        screen.y,
        screen.w,
        screen.h,
        Color::from_rgba(8, 12, 22, 138),
    );
    rounded(popup, 9.0 * unit, rgb(0x852f20));
    rounded(
        Rect::new(popup.x + 2.0, popup.y + 2.0, popup.w - 4.0, popup.h - 4.0),
        7.0 * unit,
        rgb(0xfff2d6),
    );
    text(
        ui,
        "Đuổi thành viên khỏi bang?",
        vec2(popup.center().x, popup.y + 14.0 * unit),
        20.0 * unit,
        true,
        INK,
        2,
    );
    for (index, line) in lines.iter().enumerate() {
        text(
            ui,
            line,
            vec2(
                popup.center().x,
                popup.y + 47.0 * unit + index as f32 * line_h,
            ),
            17.0 * unit,
            false,
            INK,
            2,
        );
    }
    let btn_w = (popup.w - 50.0 * unit) * 0.5;
    let cancel = Rect::new(
        popup.x + 16.0 * unit,
        popup.bottom() - 64.0 * unit,
        btn_w,
        48.0 * unit,
    );
    let confirm = Rect::new(cancel.right() + 18.0 * unit, cancel.y, btn_w, cancel.h);
    if ui.input_enabled.get() {
        let focus = &mut ui.panel_ui.clan.kick_confirm_focused;
        if is_key_pressed(KeyCode::Tab) {
            *focus = !*focus;
        } else if is_key_pressed(KeyCode::Left) {
            *focus = false;
        } else if is_key_pressed(KeyCode::Right) {
            *focus = true;
        }
    }
    let on_confirm = ui.panel_ui.clan.kick_confirm_focused;
    let cancelled = draw_clan_game_btn(ui, cancel, "Hủy", NroBtnKind::Wood, unit);
    let confirmed = draw_clan_game_btn(ui, confirm, "Đuổi", NroBtnKind::Red, unit);
    let focus_rect = if on_confirm { confirm } else { cancel };
    draw_rectangle_lines(
        focus_rect.x - 2.0,
        focus_rect.y - 2.0,
        focus_rect.w + 4.0,
        focus_rect.h + 4.0,
        2.0,
        rgb(0x633715),
    );
    let enter = ui.input_enabled.get()
        && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter));
    if cancelled
        || (enter && !on_confirm)
        || (ui.input_enabled.get() && is_key_pressed(KeyCode::Escape))
    {
        state.clan.pending_kick_member = None;
    } else if confirmed || (enter && on_confirm) {
        state.clan.pending_kick_member = None;
        if !net.send(build_clan_remote(member_id, -1)) {
            state.push_info_toast("Chưa kết nối máy chủ. Thành viên vẫn ở trong bang.".to_owned());
        }
    }
}

/// Rich unified-menu Bang Hội panel showing complete Clan overview (Flag, Name, Level, EXP bar,
/// Power, Leader, Slogan, Member count) plus Chat Bang (with inline input), Thành Viên (with
/// power, clan points, donated/received beans, role badges & leader actions), and Quản Lý.
#[allow(clippy::too_many_lines)]
pub(super) fn draw_unified_clan_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    card: Rect,
    menu_unit: f32,
) {
    let unit = unified_clan_unit(card, menu_unit);
    ui.panel_ui.clan.maybe_refresh(state, net, Instant::now());

    // Pending invite takes priority with a clear accept/decline card
    if let Some(invite) = state.clan.pending_invite.clone() {
        let (_, cy) =
            unified_menu_ui::draw_subtab_bar_pub(ui, card, unit, &["Lời Mời Vào Bang"], 0);
        let area = Rect::new(
            card.x + 8.0 * unit,
            cy,
            card.w - 16.0 * unit,
            (card.bottom() - cy - 8.0 * unit).max(80.0),
        );
        let sub = SidebarLayout {
            bounds: card,
            header: Rect::default(),
            tabs: [Rect::default(); 5],
            content: area,
            footer: Rect::default(),
            close: Rect::default(),
            unit,
        };
        draw_clan_invite_banner(ui, state, net, sub, &invite);
        return;
    }

    // Not in a clan yet -> clean Tìm Bang | Lập Bang sub-tabs
    let Some(clan) = state.clan.my_clan.clone() else {
        let sub_idx = usize::from(ui.panel_ui.clan.creating_clan);
        let (clicked, cy) = unified_menu_ui::draw_subtab_bar_pub(
            ui,
            card,
            unit,
            &["Tìm Bang", "Lập Bang"],
            sub_idx,
        );
        if let Some(next) = clicked {
            ui.panel_ui.clan.creating_clan = next == 1;
            ui.panel_ui.clan.clear_text_focus();
            crate::mobile_touch::dismiss_os_keyboard(state);
            ui.panel_ui.clan.viewing_other_clan = None;
            ui.panel_ui.list = ScrollState::default();
            if next == 1 {
                if let Ok(packet) = build_get_clan_flags(1, 0, "") {
                    let _ = net.send(packet);
                }
            } else {
                ui.panel_ui.clan.search_bar_open = true;
            }
        }
        if !ui.panel_ui.clan.creating_clan {
            ui.panel_ui.clan.search_bar_open = true;
        }
        let area = Rect::new(
            card.x + 8.0 * unit,
            cy,
            card.w - 16.0 * unit,
            (card.bottom() - cy - 8.0 * unit).max(80.0),
        );
        let sub = SidebarLayout {
            bounds: card,
            header: Rect::default(),
            tabs: [Rect::default(); 5],
            content: area,
            footer: Rect::default(),
            close: Rect::default(),
            unit,
        };
        if ui.panel_ui.clan.creating_clan {
            draw_create_clan(ui, state, assets, net, sub);
        } else {
            draw_clan_search(ui, state, assets, net, sub);
        }
        return;
    };

    ui.panel_ui.clan.creating_clan = false;
    ui.panel_ui.clan.create_name_focused = false;
    let can_approve = clan.my_role <= 1;
    let pending_reqs = clan.messages.iter().filter(|m| m.msg_type == 2).count();
    let max_sub = if can_approve { 4 } else { 3 };
    let mut active_sub = ui.panel_ui.clan.sub_tab.min(max_sub);
    let member_tab_lbl = format!("Thành viên ({}/{})", clan.curr_member, clan.max_member);
    let approve_tab_lbl = if pending_reqs > 0 {
        format!("Duyệt đơn ({pending_reqs})")
    } else {
        "Duyệt đơn".to_owned()
    };
    let sub_labels_owned: Vec<&str> = if can_approve {
        vec![
            "Chat",
            "Buff Bang",
            member_tab_lbl.as_str(),
            approve_tab_lbl.as_str(),
            "Quản Lý",
        ]
    } else {
        vec!["Chat", "Buff Bang", member_tab_lbl.as_str(), "Quản Lý"]
    };
    let (clicked_sub, cy) =
        unified_menu_ui::draw_subtab_bar_pub(ui, card, unit, &sub_labels_owned, active_sub);
    if let Some(next) = clicked_sub {
        active_sub = next;
        ui.panel_ui.clan.sub_tab = next;
        ui.panel_ui.clan.chat_focused = false;
        ui.panel_ui.clan.editing_slogan = false;
        ui.panel_ui.clan.confirm_leave = false;
        ui.panel_ui.list = ScrollState::default();
        let manage_idx = if can_approve { 4 } else { 3 };
        if next == manage_idx && clan.my_role == 0 && ui.panel_ui.clan.slogan_input.is_empty() {
            ui.panel_ui.clan.slogan_input = clan.slogan.clone();
        }
    }
    // tab_kind: 0=Chat, 4=Buff Bang, 1=Thành viên, 2=Duyệt đơn, 3=Quản Lý
    let tab_kind = match (can_approve, active_sub) {
        (_, 0) => 0,
        (_, 1) => 4,
        (_, 2) => 1,
        (true, 3) => 2,
        _ => 3,
    };

    let pad = 8.0 * unit;
    let body_x = card.x + pad;
    let body_w = card.w - pad * 2.0;

    // 1. Clean, concise NRO-native Clan Overview Header Card
    let has_slogan = !clan.slogan.trim().is_empty();
    let hdr_h = if has_slogan {
        122.0 * unit
    } else {
        102.0 * unit
    };
    let hdr = Rect::new(body_x, cy, body_w, hdr_h);
    rounded(hdr, 8.0 * unit, Color::from_rgba(128, 76, 26, 255));
    rounded(
        Rect::new(hdr.x + 1.5, hdr.y + 1.5, hdr.w - 3.0, hdr.h - 3.0),
        6.5 * unit,
        Color::from_rgba(252, 238, 212, 255),
    );

    // Left emblem box + Lv badge
    let emblem_sz = 50.0 * unit;
    let emblem_rect = Rect::new(hdr.x + 8.0 * unit, hdr.y + 6.0 * unit, emblem_sz, emblem_sz);
    rounded(emblem_rect, 6.0 * unit, Color::from_rgba(104, 62, 18, 255));
    rounded(
        Rect::new(
            emblem_rect.x + 2.0,
            emblem_rect.y + 2.0,
            emblem_rect.w - 4.0,
            emblem_rect.h - 4.0,
        ),
        4.5 * unit,
        rgb(CLAN_ICON_BG),
    );
    draw_clan_flag_icon(
        ui,
        state,
        assets,
        net,
        clan.img_id,
        Rect::new(
            emblem_rect.x + 3.0,
            emblem_rect.y + 3.0,
            emblem_rect.w - 6.0,
            emblem_rect.h - 6.0,
        ),
        unit,
    );
    let lv_pill = Rect::new(
        emblem_rect.x,
        emblem_rect.bottom() + 3.0 * unit,
        emblem_sz,
        20.0 * unit,
    );
    ui.draw_nro_game_button(
        lv_pill,
        &format!("Lv.{}", clan.level),
        14.0 * unit,
        NroBtnKind::Orange,
        false,
    );

    // Right column inside Clan Overview Header
    let info_x = emblem_rect.right() + 10.0 * unit;
    let info_w = hdr.right() - info_x - 8.0 * unit;
    let title_fs = 21.0 * unit;
    let meta_fs = 16.0 * unit;

    // Line 1: Clan Name + warm NRO Role badge on right
    let role_badge_w = (104.0 * unit).min(info_w * 0.34);
    let role_badge = Rect::new(
        hdr.right() - 8.0 * unit - role_badge_w,
        hdr.y + 5.0 * unit,
        role_badge_w,
        24.0 * unit,
    );
    let role_kind = if clan.my_role == 0 {
        NroBtnKind::Red
    } else if clan.my_role == 1 {
        NroBtnKind::Green
    } else {
        NroBtnKind::Wood
    };
    ui.draw_nro_game_button(
        role_badge,
        role_label(clan.my_role),
        14.0 * unit,
        role_kind,
        false,
    );
    text(
        ui,
        &clan.name,
        vec2(info_x, hdr.y + 6.0 * unit),
        title_fs,
        true,
        Color::from_rgba(62, 28, 6, 255),
        0,
    );

    // Line 2: Compact Leader + formatted Power
    let line2_y = hdr.y + 31.0 * unit;
    text(
        ui,
        &format!(
            "BC: {}  •  SM: {}",
            clan.leader_name,
            format_clan_power(&clan.power_text)
        ),
        vec2(info_x, line2_y),
        meta_fs,
        true,
        Color::from_rgba(136, 66, 16, 255),
        0,
    );

    // Line 3: Compact glossy NRO EXP bar
    let bar_y = hdr.y + 53.0 * unit;
    let bar_h = 23.0 * unit;
    let exp_rect = Rect::new(info_x, bar_y, info_w, bar_h);
    rounded(exp_rect, 5.0 * unit, Color::from_rgba(116, 74, 28, 255));
    let exp_inner = Rect::new(
        exp_rect.x + 1.5,
        exp_rect.y + 1.5,
        exp_rect.w - 3.0,
        exp_rect.h - 3.0,
    );
    rounded(exp_inner, 4.0 * unit, Color::from_rgba(232, 214, 184, 255));
    let ratio = clan_exp_ratio(&clan);
    if ratio > 0.005 {
        let fill_w = (exp_inner.w * ratio).max(6.0);
        rounded(
            Rect::new(exp_inner.x, exp_inner.y, fill_w, exp_inner.h),
            4.0 * unit,
            Color::from_rgba(82, 192, 92, 255),
        );
    }
    let exp_lbl = format!("EXP: {}", clan.experience_progress());
    text(
        ui,
        &exp_lbl,
        vec2(
            exp_rect.center().x,
            exp_rect.y + (exp_rect.h - 14.0 * unit) * 0.42,
        ),
        14.6 * unit,
        true,
        Color::from_rgba(44, 24, 6, 255),
        2,
    );

    // Line 4: Concise active Buff summary + next level preview
    let buff_summary_y = bar_y + bar_h + 4.0 * unit;
    text(
        ui,
        &clan_header_buff_summary(clan.level),
        vec2(info_x, buff_summary_y),
        14.2 * unit,
        true,
        Color::from_rgba(24, 112, 34, 255),
        0,
    );

    // Line 5: Slogan (only when actually set)
    if has_slogan {
        text(
            ui,
            &format!("\"{}\"", clan.slogan.trim()),
            vec2(info_x, buff_summary_y + 18.0 * unit),
            14.5 * unit,
            false,
            Color::from_rgba(116, 68, 24, 255),
            0,
        );
    }

    // 2. Dynamic body area below Clan Overview Header
    let content_top = hdr.bottom() + 7.0 * unit;
    let content = Rect::new(
        body_x,
        content_top,
        body_w,
        (card.bottom() - content_top - 8.0 * unit).max(0.0),
    );

    match tab_kind {
        4 => {
            draw_clan_buff_tab(ui, assets, content, &clan, unit);
        }
        0 => {
            // --- TAB 0: CHAT BANG ---
            let action_h = 40.0 * unit;
            let ask_w = (112.0 * unit).min(content.w * 0.36);
            let ask_btn = Rect::new(content.x, content.y, ask_w, action_h);
            if draw_clan_game_btn(ui, ask_btn, "Xin đậu", NroBtnKind::Orange, unit) {
                let _ = net.send(build_clan_ask_pea());
            }
            let refresh_w = (112.0 * unit).min(content.w * 0.30);
            let refresh_btn =
                Rect::new(ask_btn.right() + 6.0 * unit, content.y, refresh_w, action_h);
            if draw_clan_game_btn(ui, refresh_btn, "Làm mới", NroBtnKind::Wood, unit) {
                let _ = net.send(build_request_clan(-1));
            }
            if !clan.messages.is_empty() {
                text(
                    ui,
                    &format!("{} tin", clan.messages.len()),
                    vec2(
                        content.right() - 4.0,
                        content.y + (action_h - 12.0 * unit) * 0.45,
                    ),
                    15.2 * unit,
                    true,
                    Color::from_rgba(116, 76, 36, 255),
                    1,
                );
            }

            // Always-visible bottom chat input bar
            let input_h = 44.0 * unit;
            let send_w = 86.0 * unit;
            let input_y = content.bottom() - input_h;
            let chat_box = Rect::new(content.x, input_y, content.w - send_w - 6.0 * unit, input_h);
            let send_btn = Rect::new(chat_box.right() + 6.0 * unit, input_y, send_w, input_h);

            let mut feed_top = content.y + action_h + 6.0 * unit;
            if can_approve && pending_reqs > 0 {
                let alert_h = 40.0 * unit;
                let alert_rect = Rect::new(content.x, feed_top, content.w, alert_h);
                rounded(alert_rect, 6.0 * unit, Color::from_rgba(186, 102, 24, 255));
                rounded(
                    Rect::new(
                        alert_rect.x + 1.2,
                        alert_rect.y + 1.2,
                        alert_rect.w - 2.4,
                        alert_rect.h - 2.4,
                    ),
                    4.8 * unit,
                    Color::from_rgba(255, 238, 198, 255),
                );
                let go_w = 86.0 * unit;
                let go_btn = Rect::new(
                    alert_rect.right() - go_w - 4.0 * unit,
                    alert_rect.y + 3.0 * unit,
                    go_w,
                    alert_h - 6.0 * unit,
                );
                text(
                    ui,
                    &format!("Có {pending_reqs} đơn xin vào bang"),
                    vec2(
                        alert_rect.x + 8.0 * unit,
                        alert_rect.y + (alert_h - 12.5 * unit) * 0.45,
                    ),
                    15.9 * unit,
                    true,
                    Color::from_rgba(146, 58, 8, 255),
                    0,
                );
                if draw_clan_game_btn(ui, go_btn, "Xem", NroBtnKind::Orange, unit) {
                    ui.panel_ui.clan.sub_tab = 2;
                    ui.panel_ui.list = ScrollState::default();
                }
                feed_top = alert_rect.bottom() + 5.0 * unit;
            }

            let msg_area = Rect::new(
                content.x,
                feed_top,
                content.w,
                (input_y - feed_top - 6.0 * unit).max(0.0),
            );
            rounded(msg_area, 7.0 * unit, Color::from_rgba(242, 226, 198, 255));

            if clan.messages.is_empty() {
                text(
                    ui,
                    "Chưa có tin nhắn",
                    vec2(msg_area.center().x, msg_area.center().y - 6.0 * unit),
                    17.1 * unit,
                    true,
                    Color::from_rgba(128, 86, 42, 255),
                    2,
                );
            } else {
                let body_size = 16.3 * unit;
                let line_h = 19.0 * unit;
                let mut length = 0.0;
                let rows: Vec<_> = clan
                    .messages
                    .iter()
                    .map(|msg| {
                        let body = clan_message_text(msg);
                        let reserved = match msg.msg_type {
                            1 if msg.player_id != state.player.id && msg.receive < msg.max_cap => {
                                104.0
                            }
                            2 if can_approve => 158.0,
                            _ => 0.0,
                        };
                        let lines = crate::login::wrap_native_text(
                            &body,
                            (msg_area.w - (24.0 + reserved) * unit).max(body_size),
                            |line| width(ui, line, body_size, false),
                        );
                        let row_height =
                            (38.0 * unit + lines.len() as f32 * line_h).max(60.0 * unit);
                        let y = length;
                        length += row_height;
                        (msg, lines, y, row_height)
                    })
                    .collect();
                let ptr_input = input(ui, false);
                let click = ui.panel_ui.list.update(msg_area, length, false, ptr_input);
                clip(ui, Some(msg_area));
                for (msg, lines, y, row_height) in rows {
                    let row = Rect::new(
                        msg_area.x + 4.0,
                        msg_area.y + 4.0 + y - ui.panel_ui.list.offset,
                        msg_area.w - 8.0,
                        row_height - 4.0,
                    );
                    if !row.overlaps(&msg_area) {
                        continue;
                    }
                    let row_fill = if msg.msg_type == 2 {
                        Color::from_rgba(255, 240, 210, 255)
                    } else {
                        Color::from_rgba(255, 248, 232, 255)
                    };
                    rounded(row, 6.0 * unit, row_fill);
                    let header_lbl = if msg.msg_type == 2 {
                        format!("{} • Xin vào bang", msg.player_name)
                    } else {
                        format!("{} ({})", msg.player_name, role_label(msg.role))
                    };
                    let header_col = if msg.msg_type == 2 {
                        Color::from_rgba(178, 76, 8, 255)
                    } else {
                        role_color(msg.role)
                    };
                    text(
                        ui,
                        &header_lbl,
                        vec2(row.x + 8.0 * unit, row.y + 4.0 * unit),
                        16.5 * unit,
                        true,
                        header_col,
                        0,
                    );
                    for (index, line) in lines.iter().enumerate() {
                        text(
                            ui,
                            line,
                            vec2(
                                row.x + 8.0 * unit,
                                row.y + 28.0 * unit + index as f32 * line_h,
                            ),
                            body_size,
                            false,
                            Color::from_rgba(48, 30, 12, 255),
                            0,
                        );
                    }
                    if msg.msg_type == 1
                        && msg.player_id != state.player.id
                        && msg.receive < msg.max_cap
                    {
                        let donate_btn = Rect::new(
                            row.right() - 104.0 * unit,
                            row.y + (row.h - 39.0 * unit) * 0.5,
                            96.0 * unit,
                            39.0 * unit,
                        );
                        let _ =
                            draw_clan_game_btn(ui, donate_btn, "Cho đậu", NroBtnKind::Green, unit);
                        if click.is_some_and(|p| donate_btn.contains(p)) {
                            let _ = net.send(build_clan_donate(msg.id));
                        }
                    } else if msg.msg_type == 2 && can_approve {
                        let ok_btn = Rect::new(
                            row.right() - 158.0 * unit,
                            row.y + (row.h - 39.0 * unit) * 0.5,
                            72.0 * unit,
                            39.0 * unit,
                        );
                        let no_btn = Rect::new(
                            row.right() - 80.0 * unit,
                            row.y + (row.h - 39.0 * unit) * 0.5,
                            72.0 * unit,
                            39.0 * unit,
                        );
                        let _ = draw_clan_game_btn(ui, ok_btn, "Nhận", NroBtnKind::Green, unit);
                        let _ = draw_clan_game_btn(ui, no_btn, "Hủy", NroBtnKind::Red, unit);
                        if click.is_some_and(|p| ok_btn.contains(p)) {
                            let _ = net.send(build_clan_join_decision(msg.id, 0));
                        } else if click.is_some_and(|p| no_btn.contains(p)) {
                            let _ = net.send(build_clan_join_decision(msg.id, 1));
                        }
                    }
                }
                clip(ui, None);
                scroll_arrows(ui, assets, msg_area, ui.panel_ui.list.offset, length, unit);
            }

            // Draw inline chat input box
            let box_border = if ui.panel_ui.clan.chat_focused {
                Color::from_rgba(216, 108, 20, 255)
            } else {
                Color::from_rgba(142, 94, 42, 255)
            };
            rounded(chat_box, 6.0 * unit, box_border);
            rounded(
                Rect::new(
                    chat_box.x + 1.5,
                    chat_box.y + 1.5,
                    chat_box.w - 3.0,
                    chat_box.h - 3.0,
                ),
                4.5 * unit,
                Color::from_rgba(255, 251, 242, 255),
            );
            if is_mouse_button_released(MouseButton::Left) {
                let ptr = input(ui, false).pointer;
                if chat_box.contains(ptr) {
                    ui.panel_ui.clan.chat_focused = true;
                    crate::mobile_touch::reopen_os_keyboard(state);
                } else if !send_btn.contains(ptr)
                    && !crate::mobile_touch::pointer_in_android_ime_bar(
                        ui.view.width,
                        state.mobile_touch.os_keyboard_open,
                        ptr,
                    )
                {
                    ui.panel_ui.clan.chat_focused = false;
                }
            }
            let _ = ui.capture_pointer(chat_box);
            let enter_send = if ui.panel_ui.clan.chat_focused {
                poll_text_input(
                    ui.input_enabled.get() && !state.chat_input_open,
                    &mut ui.panel_ui.clan.chat_input,
                    80,
                )
            } else {
                false
            };
            let display_txt = if ui.panel_ui.clan.chat_input.is_empty() {
                if ui.panel_ui.clan.chat_focused {
                    "|"
                } else {
                    "Nhập tin nhắn..."
                }
            } else {
                ui.panel_ui.clan.chat_input.as_str()
            };
            let input_col = if ui.panel_ui.clan.chat_input.is_empty() {
                Color::from_rgba(148, 122, 92, 255)
            } else {
                INK
            };
            text(
                ui,
                display_txt,
                vec2(
                    chat_box.x + 8.0 * unit,
                    chat_box.y + (chat_box.h - 13.0 * unit) * 0.44,
                ),
                16.5 * unit,
                false,
                input_col,
                0,
            );
            let clicked_send = draw_clan_game_btn(ui, send_btn, "Gửi", NroBtnKind::Orange, unit);
            if enter_send || clicked_send {
                if !ui.panel_ui.clan.chat_input.trim().is_empty() {
                    let msg_text = ui.panel_ui.clan.chat_input.trim().to_owned();
                    if let Ok(packet) = build_clan_chat(&msg_text) {
                        if net.send(packet) {
                            ui.panel_ui.clan.chat_input.clear();
                        }
                    }
                }
                if state.mod_config.mobile_mode {
                    // Close the soft keyboard after sending while keeping the Clan menu open.
                    ui.panel_ui.clan.chat_focused = false;
                }
            }
        }
        1 => {
            // --- TAB 1: THÀNH VIÊN ---
            let member_area = content;
            if clan.members.is_empty() {
                text(
                    ui,
                    "Đang tải thành viên...",
                    vec2(member_area.center().x, member_area.y + 28.0 * unit),
                    17.8 * unit,
                    true,
                    GREEN_INK,
                    2,
                );
                return;
            }
            let row_height = 82.0 * unit;
            let icon_w = 58.4 * unit;
            let length = clan.members.len() as f32 * row_height;
            let ptr_input = input(ui, false);
            let click = ui
                .panel_ui
                .list
                .update(member_area, length, false, ptr_input);
            let mut remote_action = None;
            clip(ui, Some(member_area));
            for (index, member) in clan.members.iter().enumerate() {
                let row = Rect::new(
                    member_area.x,
                    member_area.y + index as f32 * row_height - ui.panel_ui.list.offset,
                    member_area.w,
                    row_height - 5.0 * unit,
                );
                if !row.overlaps(&member_area) {
                    continue;
                }
                let is_self = member.id == state.player.id;
                let border_c = if is_self {
                    Color::from_rgba(62, 136, 46, 255)
                } else {
                    Color::from_rgba(164, 118, 62, 255)
                };
                let fill_c = if is_self {
                    Color::from_rgba(232, 248, 222, 255)
                } else {
                    Color::from_rgba(255, 246, 226, 255)
                };
                rounded(row, 7.0 * unit, border_c);
                rounded(
                    Rect::new(row.x + 1.2, row.y + 1.2, row.w - 2.4, row.h - 2.4),
                    5.8 * unit,
                    fill_c,
                );

                // Member portrait box
                let avatar_rect = Rect::new(
                    row.x + 5.0 * unit,
                    row.y + 5.0 * unit,
                    icon_w - 6.0 * unit,
                    row.h - 10.0 * unit,
                );
                rounded(avatar_rect, 5.0 * unit, rgb(CLAN_ICON_BG));
                draw_member_head(ui, assets, net, member, avatar_rect);

                let tx = avatar_rect.right() + 8.0 * unit;
                let name_label = if is_self {
                    format!("{} (Bạn) • {}", member.name, role_label(member.role))
                } else {
                    format!("{} • {}", member.name, role_label(member.role))
                };
                text(
                    ui,
                    &name_label,
                    vec2(tx, row.y + 5.0 * unit),
                    17.5 * unit,
                    true,
                    role_color(member.role),
                    0,
                );
                text(
                    ui,
                    &format!("SM: {}", format_clan_power(&member.power_text)),
                    vec2(tx, row.y + 28.0 * unit),
                    15.2 * unit,
                    true,
                    Color::from_rgba(136, 68, 16, 255),
                    0,
                );
                text(
                    ui,
                    &format!(
                        "Cho: {} • Nhận: {} • Điểm: {}",
                        member.donate, member.receive_donate, member.cur_clan_point
                    ),
                    vec2(tx, row.y + 49.0 * unit),
                    14.2 * unit,
                    false,
                    Color::from_rgba(110, 74, 34, 255),
                    0,
                );

                // Top-right Clan Point badge
                draw_ui_icon(
                    ui,
                    assets,
                    net,
                    7223,
                    Rect::new(
                        row.right() - 22.0 * unit,
                        row.y + 5.0 * unit,
                        16.0 * unit,
                        16.0 * unit,
                    ),
                );
                text(
                    ui,
                    &member.clan_point.to_string(),
                    vec2(row.right() - 25.0 * unit, row.y + 6.0 * unit),
                    16.0 * unit,
                    true,
                    Color::from_rgba(148, 66, 16, 255),
                    1,
                );

                // Leader controls (Promote/Demote + Kick)
                if clan.my_role == 0 && !is_self {
                    let kick_btn = Rect::new(
                        row.right() - 78.0 * unit,
                        row.bottom() - 57.0 * unit,
                        72.0 * unit,
                        50.0 * unit,
                    );
                    let role_btn =
                        Rect::new(kick_btn.x - 88.0 * unit, kick_btn.y, kick_btn.w, kick_btn.h);
                    let next_role = if member.role == 1 { 2 } else { 1 };
                    let role_txt = if member.role == 1 { "Hạ" } else { "Phó" };
                    let _ = draw_clan_game_btn(ui, role_btn, role_txt, NroBtnKind::Orange, unit);
                    let kick_hovered = ui.capture_pointer(kick_btn);
                    ui.draw_nro_game_button(
                        kick_btn,
                        "Đuổi",
                        17.0 * unit,
                        NroBtnKind::Red,
                        kick_hovered,
                    );
                    if click.is_some()
                        && kick_btn
                            .intersect(member_area)
                            .is_some_and(|rect| ui.pointer_tapped(rect))
                    {
                        ui.panel_ui.clan.kick_confirm_focused = false;
                        state.clan.pending_kick_member = Some(member.id);
                    } else if click.is_some_and(|p| role_btn.contains(p)) {
                        remote_action = Some((member.id, next_role));
                    }
                }
            }
            clip(ui, None);
            scroll_arrows(
                ui,
                assets,
                member_area,
                ui.panel_ui.list.offset,
                length,
                unit,
            );
            if let Some((member_id, role)) = remote_action {
                let _ = net.send(build_clan_remote(member_id, role));
            }
        }
        2 => {
            // --- TAB 2: DUYỆT ĐƠN XIN VÀO BANG ---
            let action_h = 40.0 * unit;
            let refresh_w = (112.0 * unit).min(content.w * 0.32);
            let refresh_btn =
                Rect::new(content.right() - refresh_w, content.y, refresh_w, action_h);
            if draw_clan_game_btn(ui, refresh_btn, "Làm mới", NroBtnKind::Wood, unit) {
                let _ = net.send(build_request_clan(-1));
            }
            text(
                ui,
                &format!("Đơn chờ duyệt: {pending_reqs}"),
                vec2(content.x + 2.0, content.y + (action_h - 13.0 * unit) * 0.45),
                16.5 * unit,
                true,
                Color::from_rgba(128, 70, 16, 255),
                0,
            );

            let req_area = Rect::new(
                content.x,
                content.y + action_h + 6.0 * unit,
                content.w,
                (content.h - action_h - 6.0 * unit).max(0.0),
            );
            rounded(req_area, 7.0 * unit, Color::from_rgba(242, 226, 198, 255));

            let requests: Vec<_> = clan
                .messages
                .iter()
                .filter(|m| m.msg_type == 2)
                .cloned()
                .collect();
            if requests.is_empty() {
                text(
                    ui,
                    "Chưa có đơn xin vào",
                    vec2(req_area.center().x, req_area.center().y - 6.0 * unit),
                    17.1 * unit,
                    true,
                    Color::from_rgba(128, 86, 42, 255),
                    2,
                );
            } else {
                let row_height = 64.0 * unit;
                let length = requests.len() as f32 * row_height;
                let ptr_input = input(ui, false);
                let click = ui.panel_ui.list.update(req_area, length, false, ptr_input);
                let mut decision: Option<(i32, i8)> = None;
                clip(ui, Some(req_area));
                for (index, req) in requests.iter().enumerate() {
                    let row = Rect::new(
                        req_area.x + 5.0,
                        req_area.y + 5.0 + index as f32 * row_height - ui.panel_ui.list.offset,
                        req_area.w - 10.0,
                        row_height - 6.0,
                    );
                    if !row.overlaps(&req_area) {
                        continue;
                    }
                    rounded(row, 7.0 * unit, Color::from_rgba(176, 114, 42, 255));
                    rounded(
                        Rect::new(row.x + 1.2, row.y + 1.2, row.w - 2.4, row.h - 2.4),
                        5.8 * unit,
                        Color::from_rgba(255, 248, 232, 255),
                    );
                    text(
                        ui,
                        &req.player_name,
                        vec2(row.x + 10.0 * unit, row.y + 7.0 * unit),
                        17.8 * unit,
                        true,
                        Color::from_rgba(164, 58, 10, 255),
                        0,
                    );
                    text(
                        ui,
                        "Xin vào bang",
                        vec2(row.x + 10.0 * unit, row.y + 26.0 * unit),
                        15.5 * unit,
                        false,
                        Color::from_rgba(88, 56, 24, 255),
                        0,
                    );
                    let no_w = 90.0 * unit;
                    let ok_w = 90.0 * unit;
                    let btn_h = 40.0 * unit;
                    let btn_y = row.y + (row.h - btn_h) * 0.5;
                    let no_btn = Rect::new(row.right() - no_w - 8.0 * unit, btn_y, no_w, btn_h);
                    let ok_btn = Rect::new(no_btn.x - ok_w - 6.0 * unit, btn_y, ok_w, btn_h);
                    let _ = draw_clan_game_btn(ui, ok_btn, "Nhận", NroBtnKind::Green, unit);
                    let _ = draw_clan_game_btn(ui, no_btn, "Từ chối", NroBtnKind::Red, unit);
                    if click.is_some_and(|p| ok_btn.contains(p)) {
                        decision = Some((req.id, 0));
                    } else if click.is_some_and(|p| no_btn.contains(p)) {
                        decision = Some((req.id, 1));
                    }
                }
                clip(ui, None);
                scroll_arrows(ui, assets, req_area, ui.panel_ui.list.offset, length, unit);
                if let Some((msg_id, action)) = decision {
                    let _ = net.send(build_clan_join_decision(msg_id, action));
                }
            }
        }
        _ => {
            // --- TAB 3: QUẢN LÝ BANG HỘI ---
            let mut cur_y = content.y;
            let btn_h = 42.0 * unit;

            if clan.my_role == 0 {
                // Leader Slogan Editor Card
                let card_h = 76.0 * unit;
                let slogan_card = Rect::new(content.x, cur_y, content.w, card_h);
                rounded(slogan_card, 7.0 * unit, Color::from_rgba(164, 114, 52, 255));
                rounded(
                    Rect::new(
                        slogan_card.x + 1.2,
                        slogan_card.y + 1.2,
                        slogan_card.w - 2.4,
                        slogan_card.h - 2.4,
                    ),
                    5.8 * unit,
                    Color::from_rgba(248, 232, 204, 255),
                );
                text(
                    ui,
                    "Khẩu hiệu bang",
                    vec2(slogan_card.x + 10.0 * unit, slogan_card.y + 6.0 * unit),
                    15.5 * unit,
                    true,
                    Color::from_rgba(136, 66, 16, 255),
                    0,
                );
                let save_w = 86.0 * unit;
                let box_rect = Rect::new(
                    slogan_card.x + 10.0 * unit,
                    slogan_card.y + 26.0 * unit,
                    slogan_card.w - save_w - 26.0 * unit,
                    btn_h,
                );
                let save_btn = Rect::new(box_rect.right() + 6.0 * unit, box_rect.y, save_w, btn_h);
                rounded(
                    box_rect,
                    5.0 * unit,
                    if ui.panel_ui.clan.editing_slogan {
                        Color::from_rgba(216, 108, 20, 255)
                    } else {
                        Color::from_rgba(142, 94, 42, 255)
                    },
                );
                rounded(
                    Rect::new(
                        box_rect.x + 1.5,
                        box_rect.y + 1.5,
                        box_rect.w - 3.0,
                        box_rect.h - 3.0,
                    ),
                    4.0 * unit,
                    Color::from_rgba(255, 251, 242, 255),
                );
                if ui.capture_pointer(box_rect) && is_mouse_button_released(MouseButton::Left) {
                    ui.panel_ui.clan.editing_slogan = true;
                }
                let submitted = if ui.panel_ui.clan.editing_slogan {
                    poll_text_input(
                        ui.input_enabled.get() && !state.chat_input_open,
                        &mut ui.panel_ui.clan.slogan_input,
                        40,
                    )
                } else {
                    false
                };
                text(
                    ui,
                    if ui.panel_ui.clan.slogan_input.is_empty() {
                        "Nhập khẩu hiệu..."
                    } else {
                        ui.panel_ui.clan.slogan_input.as_str()
                    },
                    vec2(
                        box_rect.x + 8.0 * unit,
                        box_rect.y + (box_rect.h - 13.0 * unit) * 0.44,
                    ),
                    16.5 * unit,
                    false,
                    INK,
                    0,
                );
                if submitted || draw_clan_game_btn(ui, save_btn, "Lưu", NroBtnKind::Green, unit) {
                    if let Ok(packet) = build_get_clan_flags(
                        4,
                        clan.img_id as i8,
                        ui.panel_ui.clan.slogan_input.trim(),
                    ) {
                        let _ = net.send(packet);
                    }
                    ui.panel_ui.clan.editing_slogan = false;
                }
                cur_y = slogan_card.bottom() + 8.0 * unit;

                // Leader Change Clan Emblem button
                let flag_btn = Rect::new(content.x, cur_y, content.w, btn_h);
                if draw_clan_game_btn(
                    ui,
                    flag_btn,
                    if ui.panel_ui.clan.choosing_flag {
                        "Đóng chọn cờ"
                    } else {
                        "Đổi cờ bang"
                    },
                    NroBtnKind::Orange,
                    unit,
                ) {
                    ui.panel_ui.clan.choosing_flag = !ui.panel_ui.clan.choosing_flag;
                    ui.panel_ui.clan.confirm_leave = false;
                    if ui.panel_ui.clan.choosing_flag {
                        if let Ok(packet) = build_get_clan_flags(3, 0, "") {
                            let _ = net.send(packet);
                        }
                    }
                }
                cur_y = flag_btn.bottom() + 8.0 * unit;

                if ui.panel_ui.clan.choosing_flag {
                    let flags = state.clan.flag_options.clone();
                    let flag_area = Rect::new(
                        content.x,
                        cur_y,
                        content.w,
                        (content.bottom() - cur_y - btn_h - 8.0 * unit).max(0.0),
                    );
                    let row_height = 60.0 * unit;
                    let icon_w = 48.0 * unit;
                    let length = flags.len() as f32 * row_height;
                    let ptr_input = input(ui, false);
                    let click = ui.panel_ui.list.update(flag_area, length, false, ptr_input);
                    clip(ui, Some(flag_area));
                    for (index, flag) in flags.iter().enumerate() {
                        let row = Rect::new(
                            flag_area.x,
                            flag_area.y + index as f32 * row_height - ui.panel_ui.list.offset,
                            flag_area.w,
                            row_height - 4.0 * unit,
                        );
                        if !row.overlaps(&flag_area) {
                            continue;
                        }
                        rounded(row, 6.0 * unit, Color::from_rgba(255, 248, 232, 255));
                        let icon_rect = Rect::new(row.x + 3.0, row.y + 3.0, icon_w, row.h - 6.0);
                        rounded(icon_rect, 4.0 * unit, rgb(CLAN_ICON_BG));
                        draw_clan_flag_icon(ui, state, assets, net, flag.id, icon_rect, unit);
                        text(
                            ui,
                            &flag.name,
                            vec2(icon_rect.right() + 8.0 * unit, row.y + 5.0 * unit),
                            17.1 * unit,
                            true,
                            INK,
                            0,
                        );
                        text(
                            ui,
                            &format!(
                                "Vàng: {}  |  Ngọc: {}",
                                format_number_vi(i64::from(flag.gold)),
                                format_number_vi(i64::from(flag.gems))
                            ),
                            vec2(icon_rect.right() + 8.0 * unit, row.y + 23.0 * unit),
                            15.2 * unit,
                            false,
                            GREEN_INK,
                            0,
                        );
                        if click.is_some_and(|p| row.contains(p)) {
                            if let Ok(packet) = build_get_clan_flags(4, flag.id as i8, &clan.slogan)
                            {
                                let _ = net.send(packet);
                            }
                            ui.panel_ui.clan.choosing_flag = false;
                        }
                    }
                    clip(ui, None);
                    scroll_arrows(ui, assets, flag_area, ui.panel_ui.list.offset, length, unit);
                    cur_y = flag_area.bottom() + 8.0 * unit;
                }
            } else {
                let info_card = Rect::new(content.x, cur_y, content.w, 46.0 * unit);
                rounded(info_card, 7.0 * unit, Color::from_rgba(244, 228, 200, 255));
                text(
                    ui,
                    "Chỉ Bang chủ được chỉnh sửa.",
                    vec2(info_card.center().x, info_card.y + 15.0 * unit),
                    15.9 * unit,
                    false,
                    Color::from_rgba(118, 82, 44, 255),
                    2,
                );
                cur_y = info_card.bottom() + 10.0 * unit;
            }

            // Leave Clan section
            let can_leave = clan.my_role > 0 || clan.members.len() > 1;
            if can_leave {
                if ui.panel_ui.clan.confirm_leave {
                    let half = (content.w - 8.0 * unit) * 0.5;
                    if draw_clan_game_btn(
                        ui,
                        Rect::new(content.x, cur_y, half, btn_h),
                        "Xác nhận rời",
                        NroBtnKind::Red,
                        unit,
                    ) {
                        let _ = net.send(build_clan_leave());
                        ui.panel_ui.clan.confirm_leave = false;
                    }
                    if draw_clan_game_btn(
                        ui,
                        Rect::new(content.x + half + 8.0 * unit, cur_y, half, btn_h),
                        "Hủy",
                        NroBtnKind::Wood,
                        unit,
                    ) {
                        ui.panel_ui.clan.confirm_leave = false;
                    }
                } else if draw_clan_game_btn(
                    ui,
                    Rect::new(content.x, cur_y, content.w, btn_h),
                    "Rời bang",
                    NroBtnKind::Red,
                    unit,
                ) {
                    ui.panel_ui.clan.confirm_leave = true;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ClanLevelBuff {
    level: u8,
    threshold: i32,
    max_members: u8,
    attack_pct: u16,
    hp_pct: u16,
    mp_pct: u16,
    crit_chance: u16,
    crit_dmg_pct: u16,
    hp_leech: u16,
    mp_leech: u16,
    gold_mult: u16,
    luck_pct: u16,
}

const CLAN_LEVEL_THRESHOLDS: [i32; 9] = [10, 20, 40, 80, 160, 320, 640, 1_280, 2_560];

fn clan_level_buff(level: i8) -> ClanLevelBuff {
    let lv = level.clamp(0, 9) as u8;
    let pct = match lv {
        1 | 2 => 5,
        3..=5 => 10,
        6 => 15,
        7 => 20,
        8 => 25,
        9 => 35,
        _ => 0,
    };
    let threshold = if lv == 0 {
        0
    } else {
        CLAN_LEVEL_THRESHOLDS[usize::from(lv - 1)]
    };
    ClanLevelBuff {
        level: lv,
        threshold,
        max_members: 10 + lv,
        attack_pct: pct,
        hp_pct: if lv >= 2 { pct } else { 0 },
        mp_pct: if lv >= 2 { pct } else { 0 },
        crit_chance: if lv >= 4 { 5 } else { 0 },
        crit_dmg_pct: if lv >= 6 { pct } else { 0 },
        hp_leech: if lv >= 5 { 5 } else { 0 },
        mp_leech: if lv >= 5 { 5 } else { 0 },
        gold_mult: match lv {
            7 | 8 => 2,
            9 => 3,
            _ => 1,
        },
        luck_pct: if lv >= 9 { 100 } else { 0 },
    }
}

fn format_clan_buff_compact(b: ClanLevelBuff) -> String {
    if b.level == 0 {
        return "Chưa có buff (lên Lv.1: SĐ +5%)".to_owned();
    }
    let mut parts = Vec::new();
    if b.hp_pct > 0 && b.hp_pct == b.attack_pct && b.mp_pct == b.attack_pct {
        parts.push(format!("SĐ/HP/KI +{}%", b.attack_pct));
    } else if b.attack_pct > 0 {
        parts.push(format!("SĐ +{}%", b.attack_pct));
    }
    if b.crit_chance > 0 {
        parts.push(format!("CM +{}%", b.crit_chance));
    }
    if b.crit_dmg_pct > 0 {
        parts.push(format!("SĐCM +{}%", b.crit_dmg_pct));
    }
    if b.hp_leech > 0 {
        parts.push(format!("Hút {}%", b.hp_leech));
    }
    if b.gold_mult > 1 {
        parts.push(format!("Vàng x{}", b.gold_mult));
    }
    if b.luck_pct > 0 {
        parts.push(format!("May mắn +{}%", b.luck_pct));
    }
    parts.join(", ")
}

fn clan_header_buff_summary(level: i8) -> String {
    let cur = clan_level_buff(level);
    format!("Buff Lv.{}: {}", cur.level, format_clan_buff_compact(cur))
}

fn draw_clan_buff_tab(
    ui: &mut UiController,
    assets: &mut AssetStore,
    area: Rect,
    clan: &crate::state::ClanInfo,
    unit: f32,
) {
    let cur = clan_level_buff(clan.level);
    let next_opt = (cur.level < 9).then(|| clan_level_buff((cur.level + 1) as i8));
    let line_h = 20.0 * unit;
    let card_pad = 8.0 * unit;
    let gap = 7.0 * unit;

    let cur_card_h = 30.0 * unit + line_h * 5.0 + card_pad;
    let next_card_h = if next_opt.is_some() {
        30.0 * unit + line_h * 6.0 + card_pad
    } else {
        44.0 * unit
    };
    let row_h = 24.0 * unit;
    let table_card_h = 30.0 * unit + row_h * 9.0 + card_pad;
    let total_h = cur_card_h + gap + next_card_h + gap + table_card_h + 6.0 * unit;

    let ptr_input = input(ui, false);
    let _ = ui.panel_ui.list.update(area, total_h, false, ptr_input);
    clip(ui, Some(area));
    let mut y = area.y - ui.panel_ui.list.offset;

    // --- CARD 1: ĐANG BUFF (CẤP HIỆN TẠI) ---
    let cur_rect = Rect::new(area.x, y, area.w, cur_card_h);
    rounded(cur_rect, 7.0 * unit, Color::from_rgba(44, 128, 56, 255));
    rounded(
        Rect::new(cur_rect.x + 1.5, cur_rect.y + 1.5, cur_rect.w - 3.0, cur_rect.h - 3.0),
        5.5 * unit,
        Color::from_rgba(238, 250, 236, 255),
    );
    text(
        ui,
        &format!("Đang buff — Bang Cấp {}/9", cur.level),
        vec2(cur_rect.x + 10.0 * unit, cur_rect.y + 6.0 * unit),
        16.2 * unit,
        true,
        Color::from_rgba(22, 102, 34, 255),
        0,
    );
    let cur_lines = [
        format!("• Sức đánh: +{}%   • HP: +{}%   • KI: +{}%", cur.attack_pct, cur.hp_pct, cur.mp_pct),
        format!("• Chí mạng: +{}%   • SĐ chí mạng: +{}%", cur.crit_chance, cur.crit_dmg_pct),
        format!("• Hút HP: +{}%   • Hút KI: +{}%", cur.hp_leech, cur.mp_leech),
        format!("• Vàng quái: x{}   • May mắn: +{}%", cur.gold_mult, cur.luck_pct),
        format!("• Thành viên tối đa: {}/{}", clan.curr_member, cur.max_members),
    ];
    for (idx, line) in cur_lines.iter().enumerate() {
        text(
            ui,
            line,
            vec2(cur_rect.x + 10.0 * unit, cur_rect.y + 28.0 * unit + idx as f32 * line_h),
            14.5 * unit,
            false,
            Color::from_rgba(38, 44, 34, 255),
            0,
        );
    }
    y = cur_rect.bottom() + gap;

    // --- CARD 2: CẤP TIẾP THEO ---
    let next_rect = Rect::new(area.x, y, area.w, next_card_h);
    rounded(next_rect, 7.0 * unit, Color::from_rgba(186, 108, 22, 255));
    rounded(
        Rect::new(next_rect.x + 1.5, next_rect.y + 1.5, next_rect.w - 3.0, next_rect.h - 3.0),
        5.5 * unit,
        Color::from_rgba(255, 246, 226, 255),
    );
    if let Some(next) = next_opt {
        let target_pts = if clan.next_level_exp > 0 {
            clan.next_level_exp
        } else {
            next.threshold
        };
        let missing = target_pts.saturating_sub(clan.clan_point).max(0);
        text(
            ui,
            &format!("Cấp tiếp theo: Cấp {} (cần {} điểm, thiếu {})", next.level, target_pts, missing),
            vec2(next_rect.x + 10.0 * unit, next_rect.y + 6.0 * unit),
            15.6 * unit,
            true,
            Color::from_rgba(156, 70, 10, 255),
            0,
        );
        let fmt_delta = |label: &str, old_v: u16, new_v: u16, suffix: &str| -> String {
            if new_v > old_v {
                format!("{label}: +{new_v}{suffix} (+{})", new_v - old_v)
            } else {
                format!("{label}: +{new_v}{suffix}")
            }
        };
        let next_lines = [
            (
                format!(
                    "• {}  • {}  • {}",
                    fmt_delta("SĐ", cur.attack_pct, next.attack_pct, "%"),
                    fmt_delta("HP", cur.hp_pct, next.hp_pct, "%"),
                    fmt_delta("KI", cur.mp_pct, next.mp_pct, "%"),
                ),
                next.attack_pct > cur.attack_pct || next.hp_pct > cur.hp_pct,
            ),
            (
                format!(
                    "• {}  • {}",
                    fmt_delta("Chí mạng", cur.crit_chance, next.crit_chance, "%"),
                    fmt_delta("SĐ CM", cur.crit_dmg_pct, next.crit_dmg_pct, "%"),
                ),
                next.crit_chance > cur.crit_chance || next.crit_dmg_pct > cur.crit_dmg_pct,
            ),
            (
                format!(
                    "• {}  • {}",
                    fmt_delta("Hút HP", cur.hp_leech, next.hp_leech, "%"),
                    fmt_delta("Hút KI", cur.mp_leech, next.mp_leech, "%"),
                ),
                next.hp_leech > cur.hp_leech,
            ),
            (
                format!(
                    "• Vàng quái: x{}{}  • {}",
                    next.gold_mult,
                    if next.gold_mult > cur.gold_mult { " (Tăng!)" } else { "" },
                    fmt_delta("May mắn", cur.luck_pct, next.luck_pct, "%"),
                ),
                next.gold_mult > cur.gold_mult || next.luck_pct > cur.luck_pct,
            ),
            (
                format!("• Slot thành viên: {} (+1 chỗ)", next.max_members),
                true,
            ),
            (
                "• Cách tăng cấp: Đánh boss bang hoặc hạ 1.000 quái (+1 điểm)".to_owned(),
                false,
            ),
        ];
        for (idx, (line, upgraded)) in next_lines.iter().enumerate() {
            let color = if *upgraded {
                Color::from_rgba(20, 118, 34, 255)
            } else {
                Color::from_rgba(92, 62, 34, 255)
            };
            text(
                ui,
                line,
                vec2(next_rect.x + 10.0 * unit, next_rect.y + 28.0 * unit + idx as f32 * line_h),
                14.2 * unit,
                *upgraded,
                color,
                0,
            );
        }
    } else {
        text(
            ui,
            "Bang hội đã đạt Cấp tối đa (Lv.9) — mở khóa toàn bộ Buff!",
            vec2(next_rect.center().x, next_rect.y + 13.0 * unit),
            15.2 * unit,
            true,
            Color::from_rgba(156, 70, 10, 255),
            2,
        );
    }
    y = next_rect.bottom() + gap;

    // --- CARD 3: LỘ TRÌNH BUFF LV.1 -> LV.9 ---
    let tbl_rect = Rect::new(area.x, y, area.w, table_card_h);
    rounded(tbl_rect, 7.0 * unit, Color::from_rgba(148, 102, 48, 255));
    rounded(
        Rect::new(tbl_rect.x + 1.5, tbl_rect.y + 1.5, tbl_rect.w - 3.0, tbl_rect.h - 3.0),
        5.5 * unit,
        Color::from_rgba(250, 238, 214, 255),
    );
    text(
        ui,
        "Lộ trình Buff Bang Hội (Lv.1 → Lv.9)",
        vec2(tbl_rect.x + 10.0 * unit, tbl_rect.y + 6.0 * unit),
        15.6 * unit,
        true,
        Color::from_rgba(104, 52, 12, 255),
        0,
    );
    for lv in 1..=9_i8 {
        let b = clan_level_buff(lv);
        let ry = tbl_rect.y + 28.0 * unit + (lv - 1) as f32 * row_h;
        let row_rect = Rect::new(tbl_rect.x + 6.0 * unit, ry, tbl_rect.w - 12.0 * unit, row_h - 2.0 * unit);
        let is_current = lv as u8 == cur.level;
        let is_next = lv as u8 == cur.level + 1;
        if is_current {
            rounded(row_rect, 4.0 * unit, Color::from_rgba(206, 240, 204, 255));
        } else if is_next {
            rounded(row_rect, 4.0 * unit, Color::from_rgba(255, 234, 192, 255));
        }
        let prefix = if is_current {
            format!("★ Lv.{lv} ({}đ): ", b.threshold)
        } else if is_next {
            format!("▶ Lv.{lv} ({}đ): ", b.threshold)
        } else {
            format!("  Lv.{lv} ({}đ): ", b.threshold)
        };
        let row_color = if is_current {
            Color::from_rgba(18, 102, 28, 255)
        } else if is_next {
            Color::from_rgba(156, 70, 10, 255)
        } else {
            Color::from_rgba(74, 52, 28, 255)
        };
        text(
            ui,
            &format!("{prefix}{}", format_clan_buff_compact(b)),
            vec2(row_rect.x + 6.0 * unit, row_rect.y + 4.0 * unit),
            13.6 * unit,
            is_current || is_next,
            row_color,
            0,
        );
    }

    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, total_h, unit);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clan_power_formats_large_numeric_strings_compactly() {
        assert_eq!(format_clan_power("3833645910"), "3,83 Tỉ");
        assert_eq!(format_clan_power("950000"), "950.000");
        assert_eq!(format_clan_power("41,2 Tỉ"), "41,2 Tỉ");
    }

    #[test]
    fn clan_level_buffs_match_server_progression() {
        let lv1 = clan_level_buff(1);
        assert_eq!((lv1.attack_pct, lv1.hp_pct, lv1.threshold), (5, 0, 10));
        let lv6 = clan_level_buff(6);
        assert_eq!((lv6.attack_pct, lv6.crit_chance, lv6.crit_dmg_pct, lv6.hp_leech), (15, 5, 15, 5));
        let lv9 = clan_level_buff(9);
        assert_eq!((lv9.attack_pct, lv9.gold_mult, lv9.luck_pct, lv9.threshold), (35, 3, 100, 2_560));
    }
}
