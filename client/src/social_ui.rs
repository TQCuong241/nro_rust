use super::unified_menu_ui::{
    CARD_BG_TOP, DIVIDER_ORANGE, FRAME_BG_BOT, FRAME_BG_TOP, FRAME_BORDER, INK_ACTIVE_GREEN,
    INK_DARK, TAB_ACTIVE_BOT, TAB_ACTIVE_BORDER, TAB_ACTIVE_TOP, TAB_INACTIVE_BOT,
    TAB_INACTIVE_BORDER, TAB_INACTIVE_TOP, draw_parchment_box,
};
use super::*;
use crate::text_edit::search_key as capsule_search_key;

const SOCIAL_ROW_HEIGHT: f32 = 48.0;

pub(super) fn draw_friends(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let bar_h = 34.0 * unit;
    let refresh = Rect::new(
        layout.content.x,
        layout.content.y,
        layout.content.w,
        bar_h - 4.0 * unit,
    );
    draw_rectangle(refresh.x, refresh.y, refresh.w, refresh.h, rgb(0x3a6c8e));
    text(
        ui,
        "Tải danh sách bạn bè",
        vec2(refresh.center().x, refresh.y + 6.0 * unit),
        15.0 * unit,
        true,
        WHITE,
        2,
    );
    if ui.pointer_tapped(refresh) {
        let _ = net.send(build_friend(0, -1));
    }
    let area = Rect::new(
        layout.content.x,
        layout.content.y + bar_h,
        layout.content.w,
        (layout.content.h - bar_h).max(40.0),
    );
    if state.friends.is_empty() {
        text(
            ui,
            "Danh sách bạn bè trống.",
            vec2(area.x + 12.0 * unit, area.y + 12.0 * unit),
            15.0 * unit,
            false,
            INK,
            0,
        );
        return;
    }
    let row_height = SOCIAL_ROW_HEIGHT * unit;
    let length = state.friends.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, ptr_input);
    let mut remove_id = None;
    clip(ui, Some(area));
    for (idx, friend) in state.friends.iter().enumerate() {
        let row = Rect::new(
            area.x,
            area.y + idx as f32 * row_height - ui.panel_ui.list.offset,
            area.w,
            row_height,
        );
        if !row.overlaps(&area) {
            continue;
        }
        draw_rectangle(row.x, row.y, row.w, row.h - 2.0 * unit, rgb(15196114));
        let status = if friend.online { "Online" } else { "Offline" };
        text(
            ui,
            &format!("{} ({status})", friend.name),
            vec2(row.x + 10.0 * unit, row.y + 4.0 * unit),
            15.0 * unit,
            true,
            if friend.online { GREEN_INK } else { INK },
            0,
        );
        text(
            ui,
            &format!("Sức mạnh: {}", friend.power_text),
            vec2(row.x + 10.0 * unit, row.y + 24.0 * unit),
            13.0 * unit,
            false,
            INK,
            0,
        );
        let del = Rect::new(
            row.right() - 62.0 * unit,
            row.y + 8.0 * unit,
            56.0 * unit,
            30.0 * unit,
        );
        draw_rectangle(del.x, del.y, del.w, del.h, rgb(0x6b2d2d));
        text(
            ui,
            "Xóa",
            vec2(del.center().x, del.y + 6.0 * unit),
            13.0 * unit,
            true,
            WHITE,
            2,
        );
        if click.is_some_and(|p| del.contains(p)) {
            remove_id = Some(friend.id);
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
    if let Some(id) = remove_id {
        let _ = net.send(build_friend(2, id));
    }
}

pub(super) fn draw_enemies(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let bar_h = 34.0 * unit;
    let refresh = Rect::new(
        layout.content.x,
        layout.content.y,
        layout.content.w,
        bar_h - 4.0 * unit,
    );
    draw_rectangle(refresh.x, refresh.y, refresh.w, refresh.h, rgb(0x7a2b2b));
    text(
        ui,
        "Tải danh sách kẻ thù",
        vec2(refresh.center().x, refresh.y + 6.0 * unit),
        15.0 * unit,
        true,
        WHITE,
        2,
    );
    if ui.pointer_tapped(refresh) {
        let _ = net.send(build_enemy(0, -1));
    }
    let area = Rect::new(
        layout.content.x,
        layout.content.y + bar_h,
        layout.content.w,
        (layout.content.h - bar_h).max(40.0),
    );
    if state.enemies.is_empty() {
        text(
            ui,
            "Danh sách kẻ thù trống.",
            vec2(area.x + 12.0 * unit, area.y + 12.0 * unit),
            15.0 * unit,
            false,
            INK,
            0,
        );
        return;
    }
    let row_height = SOCIAL_ROW_HEIGHT * unit;
    let length = state.enemies.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, ptr_input);
    let mut action_req = None;
    clip(ui, Some(area));
    for (idx, enemy) in state.enemies.iter().enumerate() {
        let row = Rect::new(
            area.x,
            area.y + idx as f32 * row_height - ui.panel_ui.list.offset,
            area.w,
            row_height,
        );
        if !row.overlaps(&area) {
            continue;
        }
        draw_rectangle(row.x, row.y, row.w, row.h - 2.0 * unit, rgb(15196114));
        let status = if enemy.online { "Online" } else { "Offline" };
        text(
            ui,
            &format!("{} ({status})", enemy.name),
            vec2(row.x + 10.0 * unit, row.y + 4.0 * unit),
            15.0 * unit,
            true,
            INK,
            0,
        );
        text(
            ui,
            &format!("Sức mạnh: {}", enemy.power_text),
            vec2(row.x + 10.0 * unit, row.y + 24.0 * unit),
            13.0 * unit,
            false,
            GREEN_INK,
            0,
        );
        let revenge = Rect::new(
            row.right() - 120.0 * unit,
            row.y + 8.0 * unit,
            62.0 * unit,
            30.0 * unit,
        );
        let del = Rect::new(
            row.right() - 54.0 * unit,
            row.y + 8.0 * unit,
            48.0 * unit,
            30.0 * unit,
        );
        draw_rectangle(revenge.x, revenge.y, revenge.w, revenge.h, rgb(0x8a4b1f));
        text(
            ui,
            "Trả thù",
            vec2(revenge.center().x, revenge.y + 6.0 * unit),
            12.0 * unit,
            true,
            WHITE,
            2,
        );
        draw_rectangle(del.x, del.y, del.w, del.h, rgb(0x6b2d2d));
        text(
            ui,
            "Xóa",
            vec2(del.center().x, del.y + 6.0 * unit),
            12.0 * unit,
            true,
            WHITE,
            2,
        );
        if click.is_some_and(|p| revenge.contains(p)) {
            action_req = Some((1, enemy.id));
        } else if click.is_some_and(|p| del.contains(p)) {
            action_req = Some((2, enemy.id));
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
    if let Some((act, id)) = action_req {
        let _ = net.send(build_enemy(act, id));
    }
}

fn capsule_group(planet_name: &str, _map_name: &str) -> usize {
    // "Về chỗ cũ" is a shortcut, not a separate planet.
    match capsule_search_key(planet_name).trim() {
        "trai dat" | "earth" => 1,
        "namec" | "namek" => 2,
        "xayda" | "saiyan" => 3,
        _ => 4,
    }
}

fn capsule_planet_accent(group: usize) -> Color {
    match group {
        1 => Color::from_rgba(114, 141, 55, 255),
        2 => Color::from_rgba(60, 126, 96, 255),
        3 => Color::from_rgba(181, 97, 45, 255),
        _ => Color::from_rgba(138, 108, 77, 255),
    }
}

pub(super) fn fit_label<'a>(
    ui: &UiController,
    value: &'a str,
    size: f32,
    bold: bool,
    max_width: f32,
) -> std::borrow::Cow<'a, str> {
    if width(ui, value, size, bold) <= max_width {
        return std::borrow::Cow::Borrowed(value);
    }
    let max_width = (max_width - width(ui, "…", size, bold)).max(0.0);
    let end = value
        .char_indices()
        .map(|(i, _)| i)
        .take_while(|&i| width(ui, &value[..i], size, bold) <= max_width)
        .last()
        .unwrap_or(0);
    std::borrow::Cow::Owned(format!("{}…", &value[..end]))
}

/// Modern standalone Capsule Corp Teleport Hub (`ActivePanel::CapsuleMap`).
/// Replaces the cramped legacy beige sidebar with a centered, luminous Capsule Corp
/// star-map card featuring planet filter pills, vector planet emblems, a 2-column
/// destination grid, mechanical 1–9 keycaps, and 1-click Home / Previous quick jumps.
#[allow(clippy::too_many_lines)]
#[cfg(test)]
#[test]
fn capsule_search_ignores_vietnamese_accents_and_case() {
    assert_eq!(capsule_search_key("ĐẢO KAME"), "dao kame");
    assert_eq!(capsule_search_key("La\u{300}ng Namếc"), "lang namec");
}

#[cfg(test)]
#[test]
fn capsule_shortcuts_keep_their_destination_planet() {
    assert_eq!(capsule_group("Trái Đất", "Làng Aru"), 1);
    assert_eq!(capsule_group("Namếc", "Về chỗ cũ: Làng Mori"), 2);
    assert_eq!(capsule_group("Xayda", "Về nhà"), 3);
    assert_eq!(capsule_group("Hành tinh Bill", "Về chỗ cũ: Hành tinh Bill"), 4);
}

const CAPSULE_ACTION: Color = Color::from_rgba(240, 152, 67, 255);
const CAPSULE_ACTION_HOVER: Color = Color::from_rgba(249, 175, 92, 255);
const CAPSULE_MUTED_INK: Color = Color::from_rgba(97, 70, 42, 255);

pub(super) fn draw_capsule_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) -> bool {
    if state.active_panel != ActivePanel::CapsuleMap {
        return false;
    }
    ui.panel_ui.enter(ActivePanel::CapsuleMap);

    const SHORTCUTS: [(KeyCode, &str); 9] = [
        (KeyCode::Key1, "1"),
        (KeyCode::Key2, "2"),
        (KeyCode::Key3, "3"),
        (KeyCode::Key4, "4"),
        (KeyCode::Key5, "5"),
        (KeyCode::Key6, "6"),
        (KeyCode::Key7, "7"),
        (KeyCode::Key8, "8"),
        (KeyCode::Key9, "9"),
    ];

    let view = ui.view;
    let max_w = (view.width - 42.0).max(320.0);
    let max_h = (view.height - 32.0).max(290.0);
    let w = (view.width * 0.68).clamp(500.0_f32.min(max_w), max_w.min(820.0));
    let h = (view.height * 0.84).clamp(385.0_f32.min(max_h), max_h.min(600.0));
    let unit = (h / 500.0).clamp(0.76, 1.18);
    let outer = Rect::new(
        ((view.width - w) * 0.5).max(8.0),
        ((view.height - h) * 0.5).max(8.0),
        w,
        h,
    );

    let close_sz = (30.0 * unit).clamp(24.0, 34.0);
    let close_rect = if outer.right() + close_sz + 4.0 <= view.width {
        Rect::new(outer.right() + 3.0, outer.y + 4.0, close_sz, close_sz)
    } else {
        Rect::new(
            outer.right() - close_sz - 7.0,
            outer.y + 7.0,
            close_sz,
            close_sz,
        )
    };

    ui.pointer_captured.set(true);
    let pointer_input = input(ui, false);
    let inside =
        outer.contains(pointer_input.pointer) || close_rect.contains(pointer_input.pointer);
    if ui.panel_ui.dismiss_outside(inside, pointer_input) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return true;
    }

    let screen = ui.full_screen_rect();
    draw_rectangle(screen.x, screen.y, screen.w, screen.h, Color::from_rgba(37, 24, 12, 112));
    rounded(
        Rect::new(outer.x + 4.0, outer.y + 6.0, outer.w, outer.h),
        13.0,
        Color::from_rgba(50, 24, 5, 104),
    );
    draw_parchment_box(outer, 12.0, FRAME_BORDER, FRAME_BG_TOP, FRAME_BG_BOT);
    let inner = Rect::new(outer.x + 3.0, outer.y + 3.0, outer.w - 6.0, outer.h - 6.0);
    ui.capture_pointer(outer);

    if close_button(ui, assets, close_rect) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return true;
    }

    let header_h = (68.0 * unit).clamp(56.0, 80.0);
    let header = Rect::new(inner.x + 7.0, inner.y + 7.0, inner.w - 14.0, header_h);
    draw_parchment_box(header, 8.0, FRAME_BORDER, CARD_BG_TOP, TAB_INACTIVE_TOP);
    draw_line(
        header.x + 8.0,
        header.bottom() - 3.0,
        header.right() - 8.0,
        header.bottom() - 3.0,
        1.5 * unit,
        DIVIDER_ORANGE,
    );

    let tx = header.x + 15.0 * unit;
    let right_badge_w = if !state.mod_config.mobile_mode && !state.capsule_maps.is_empty() {
        (146.0 * unit).min(header.w * 0.30)
    } else {
        (92.0 * unit).min(header.w * 0.24)
    };
    let title_max_w = (header.right() - right_badge_w - tx - 10.0).max(120.0);
    let title_sz = (17.5 * unit).clamp(14.5, 20.5);
    let title_txt = fit_label(ui, "DỊCH CHUYỂN CAPSULE", title_sz, true, title_max_w);
    text(
        ui,
        &title_txt,
        vec2(tx, header.y + 12.0 * unit),
        title_sz,
        true,
        INK_DARK,
        0,
    );

    let map_name_raw = state.map.map_name.trim();
    let loc_label = if map_name_raw.is_empty() {
        "Chọn điểm đến để dịch chuyển tức thì".to_owned()
    } else {
        format!("Đang ở: {map_name_raw}")
    };
    let loc_sz = (13.0 * unit).clamp(11.5, 14.5);
    let loc_pill_h = (24.0 * unit).clamp(21.0, 27.0);
    let loc_text_fit = fit_label(ui, &loc_label, loc_sz, false, title_max_w - 24.0);
    let loc_pill_w = (width(ui, &loc_text_fit, loc_sz, false) + 28.0 * unit).min(title_max_w);
    let loc_pill = Rect::new(tx, header.y + header_h - loc_pill_h - 11.0 * unit, loc_pill_w, loc_pill_h);
    rounded(loc_pill, loc_pill_h * 0.5, LIST);
    draw_circle(
        loc_pill.x + 11.0 * unit,
        loc_pill.center().y,
        4.2 * unit,
        TAB_ACTIVE_BORDER,
    );
    text(
        ui,
        &loc_text_fit,
        vec2(loc_pill.x + 20.0 * unit, loc_pill.y + (loc_pill_h - loc_sz) * 0.40),
        loc_sz,
        false,
        INK_DARK,
        0,
    );

    let badge_x = header.right() - right_badge_w - 8.0 * unit;
    let count_pill = Rect::new(badge_x, header.y + 12.0 * unit, right_badge_w, 24.0 * unit);
    let count_txt = format!("{} điểm dịch chuyển", state.capsule_maps.len());
    let count_sz = (12.0 * unit).clamp(10.5, 13.5);
    let count_fit = fit_label(ui, &count_txt, count_sz, true, count_pill.w - 10.0);
    text(
        ui,
        &count_fit,
        vec2(count_pill.center().x, count_pill.y + (count_pill.h - count_sz) * 0.40),
        count_sz,
        true,
        INK_DARK,
        2,
    );
    if !state.mod_config.mobile_mode && !state.capsule_maps.is_empty() {
        let hint_pill = Rect::new(
            badge_x,
            count_pill.bottom() + 6.0 * unit,
            right_badge_w,
            22.0 * unit,
        );
        let hint_sz = (11.5 * unit).clamp(10.0, 12.5);
        text(
            ui,
            "Phím 1–9 bay nhanh",
            vec2(hint_pill.center().x, hint_pill.y + (hint_pill.h - hint_sz) * 0.40),
            hint_sz,
            false,
            CAPSULE_MUTED_INK,
            2,
        );
    }

    let mut group_counts = [0usize; 5];
    group_counts[0] = state.capsule_maps.len();
    for dest in &state.capsule_maps {
        let g = capsule_group(&dest.planet_name, &dest.map_name);
        if g < group_counts.len() {
            group_counts[g] += 1;
        }
    }

    let tab_bar_y = header.bottom() + 8.0 * unit;
    let tab_h = (32.0 * unit).clamp(28.0, 36.0);
    let tab_gap = 6.0 * unit;
    let tab_w = (header.w - tab_gap * 4.0) / 5.0;
    let captions = ["Tất cả", "Trái Đất", "Namếc", "Xayda", "Khác"];
    let tab_sz = (12.8 * unit).clamp(11.0, 14.5);

    for (index, caption) in captions.into_iter().enumerate() {
        let rect = Rect::new(
            header.x + index as f32 * (tab_w + tab_gap),
            tab_bar_y,
            tab_w,
            tab_h,
        );
        let selected = ui.panel_ui.capsule_filter == index;
        let hovered = ui.capture_pointer(rect);
        if selected {
            draw_parchment_box(rect, 6.0, TAB_ACTIVE_BORDER, TAB_ACTIVE_TOP, TAB_ACTIVE_BOT);
        } else {
            let fill = if hovered { TAB_INACTIVE_TOP } else { TAB_INACTIVE_BOT };
            draw_parchment_box(rect, 6.0, TAB_INACTIVE_BORDER, TAB_INACTIVE_TOP, fill);
        }

        let count = group_counts[index];
        let full_label = format!("{caption} ({count})");
        let label = if width(ui, &full_label, tab_sz, selected) <= rect.w - 14.0 {
            full_label
        } else {
            caption.to_owned()
        };
        if index > 0 && rect.w >= 84.0 {
            let dot_x = rect.x + 9.0 * unit;
            draw_circle(
                dot_x,
                rect.center().y,
                3.5 * unit,
                if selected { TAB_ACTIVE_BORDER } else { capsule_planet_accent(index) },
            );
        }
        text(
            ui,
            &label,
            vec2(
                rect.center().x + if index > 0 && rect.w >= 84.0 { 4.0 * unit } else { 0.0 },
                rect.y + (rect.h - tab_sz) * 0.42,
            ),
            tab_sz,
            selected,
            if selected { INK_ACTIVE_GREEN } else { INK_DARK },
            2,
        );
        if !selected && ui.pointer_tapped(rect) {
            ui.panel_ui.capsule_filter = index;
            ui.panel_ui.list = ScrollState::default();
        }
    }

    let search = Rect::new(
        header.x,
        tab_bar_y + tab_h + 8.0 * unit,
        header.w,
        (34.0 * unit).clamp(26.0, 38.0),
    );
    let clear = Rect::new(search.right() - search.h, search.y, search.h, search.h);
    let pointer = ui.pointer();
    let keyboard_enabled = ui.input_enabled.get() && !state.chat_input_open;
    let mut search_changed = false;
    if keyboard_enabled && is_mouse_button_pressed(MouseButton::Left) {
        ui.panel_ui.capsule_search_focused = search.contains(pointer);
        if clear.contains(pointer) && !ui.panel_ui.capsule_query.is_empty() {
            ui.panel_ui.capsule_query.clear();
            search_changed = true;
        }
    }
    if keyboard_enabled && ui.panel_ui.capsule_search_focused {
        let query = &mut ui.panel_ui.capsule_query;
        while let Some(ch) = get_char_pressed() {
            if ch == crate::text_edit::IME_BACKSPACE_CHAR {
                search_changed |= query.pop().is_some();
            } else if !ch.is_control() && query.chars().count() < 60 {
                query.push(ch);
                search_changed = true;
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            search_changed |= query.pop().is_some();
        }
    }
    if search_changed {
        ui.panel_ui.list = ScrollState::default();
    }
    rounded(search, 6.0, CARD_BG_TOP);
    let search_border = if ui.panel_ui.capsule_search_focused {
        DIVIDER_ORANGE
    } else {
        BORDER
    };
    draw_rectangle_lines(search.x, search.y, search.w, search.h, 1.0, search_border);
    let query = &ui.panel_ui.capsule_query;
    let query_size = (17.0 * unit).clamp(13.0, 18.0);
    let search_text = if query.is_empty() { "Tìm tên bản đồ…" } else { query };
    let search_text = fit_label(ui, search_text, query_size, false, search.w - search.h - 20.0);
    text(ui, &search_text, vec2(search.x + 10.0, search.y + (search.h - query_size) * 0.5),
        query_size, false, INK_DARK, 0);
    if !query.is_empty() {
        text(ui, "×", vec2(clear.center().x, clear.y + (clear.h - query_size) * 0.5),
            query_size, true, INK_DARK, 2);
    }
    let query = capsule_search_key(query);
    let footer_h = (40.0 * unit).clamp(34.0, 46.0);
    let footer = Rect::new(
        inner.x + 7.0,
        inner.bottom() - footer_h - 6.0,
        inner.w - 14.0,
        footer_h,
    );
    let area = Rect::new(
        header.x,
        search.bottom() + 8.0 * unit,
        header.w,
        (footer.y - (search.bottom() + 15.0 * unit)).max(60.0),
    );
    rounded(area, 10.0, LIST);
    draw_rectangle_lines(
        area.x + 0.5,
        area.y + 0.5,
        area.w - 1.0,
        area.h - 1.0,
        1.0,
        SEPARATOR,
    );

    let filter = ui.panel_ui.capsule_filter;
    let destinations: Vec<_> = state
        .capsule_maps
        .iter()
        .enumerate()
        .filter(|(_, dest)| {
            (filter == 0 || capsule_group(&dest.planet_name, &dest.map_name) == filter)
                && query.split_whitespace().all(|word| {
                    capsule_search_key(&dest.map_name).contains(word)
                        || capsule_search_key(&dest.planet_name).contains(word)
                })
        })
        .collect();

    let mut chosen = None;
    if keyboard_enabled && !ui.panel_ui.capsule_search_focused {
        chosen = SHORTCUTS
            .iter()
            .zip(&destinations)
            .find(|((key, _), _)| is_key_pressed(*key))
            .map(|(_, (packet_index, _))| *packet_index);
    } else if keyboard_enabled
        && destinations.len() == 1
        && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter))
    {
        chosen = Some(destinations[0].0);
    }

    let grid_pad = 8.0 * unit;
    let scroll_bar_w = 6.0 * unit;
    let inner_area = Rect::new(
        area.x + grid_pad,
        area.y + grid_pad,
        (area.w - grid_pad * 2.0 - scroll_bar_w - 4.0).max(120.0),
        (area.h - grid_pad * 2.0).max(40.0),
    );

    if destinations.is_empty() {
        let msg = if state.capsule_maps.is_empty() {
            "Chưa có điểm dịch chuyển nào."
        } else if !query.trim().is_empty() {
            "Không tìm thấy bản đồ."
        } else {
            "Không có điểm đến nào trong hành tinh này."
        };
        text(
            ui,
            msg,
            vec2(area.center().x, area.center().y - 8.0),
            (14.5 * unit).clamp(12.5, 16.0),
            false,
            CAPSULE_MUTED_INK,
            2,
        );
    } else {
        let cols: usize = if inner_area.w >= 430.0 { 2 } else { 1 };
        let col_gap = 8.0 * unit;
        let row_gap = 7.0 * unit;
        let card_w = (inner_area.w - col_gap * (cols as f32 - 1.0)) / cols as f32;
        let card_h = (58.0 * unit).clamp(50.0, 68.0);
        let rows = destinations.len().div_ceil(cols);
        let content_h = (rows as f32) * (card_h + row_gap) - row_gap;

        let click = ui
            .panel_ui
            .list
            .update(inner_area, content_h.max(0.0), false, pointer_input);
        let current_map = state.map.map_name.trim().to_lowercase();

        clip(ui, Some(Rect::new(area.x + 2.0, area.y + 3.0, area.w - 4.0, area.h - 6.0)));
        for (index, (packet_index, dest)) in destinations.iter().enumerate() {
            let col = index % cols;
            let row = index / cols;
            let card = Rect::new(
                inner_area.x + col as f32 * (card_w + col_gap),
                inner_area.y + row as f32 * (card_h + row_gap) - ui.panel_ui.list.offset,
                card_w,
                card_h,
            );
            if card.bottom() < area.y || card.y > area.bottom() {
                continue;
            }
            let hovered = inner_area.contains(ui.pointer())
                && card.contains(ui.pointer())
                && ui.input_enabled.get();
            let map_lower = dest.map_name.trim().to_lowercase();
            let is_current = !current_map.is_empty() && current_map == map_lower;
            let is_home = map_lower == "về nhà" || map_lower.starts_with("nhà ");
            let is_previous = map_lower.contains("chỗ cũ");
            let group = capsule_group(&dest.planet_name, &dest.map_name);
            let accent = capsule_planet_accent(group);

            // Card drop shadow + raised card body
            rounded(
                Rect::new(card.x + 1.0, card.y + 2.0, card.w, card.h),
                9.5,
                Color::from_rgba(101, 61, 27, if hovered { 37 } else { 21 }),
            );
            let border_col = if is_current {
                TAB_ACTIVE_BORDER
            } else if hovered {
                DIVIDER_ORANGE
            } else {
                SEPARATOR
            };
            rounded(card, 9.5, border_col);
            let ci = Rect::new(
                card.x + if hovered || is_current { 1.6 } else { 1.0 },
                card.y + if hovered || is_current { 1.6 } else { 1.0 },
                card.w - if hovered || is_current { 3.2 } else { 2.0 },
                card.h - if hovered || is_current { 3.2 } else { 2.0 },
            );
            let fill = if is_current {
                TAB_ACTIVE_TOP
            } else if hovered {
                TAB_INACTIVE_BOT
            } else {
                CARD_BG_TOP
            };
            rounded(ci, 8.2, fill);

            // Left planet color accent bar
            rounded(
                Rect::new(ci.x + 3.0, ci.y + 7.0, 3.8 * unit, ci.h - 14.0),
                2.0,
                if is_current {
                    TAB_ACTIVE_BORDER
                } else {
                    accent
                },
            );

            // Right Action Area (Keycap 1-9 or BAY > pill)
            let key = SHORTCUTS
                .get(index)
                .filter(|_| !state.mod_config.mobile_mode);
            let right_reserved = if hovered {
                54.0 * unit
            } else if key.is_some() {
                36.0 * unit
            } else {
                12.0 * unit
            };

            let text_x = ci.x + 16.0 * unit;
            let text_w = (ci.right() - text_x - right_reserved - 6.0).max(60.0);

            // Title
            let name_sz = (17.0 * unit).clamp(14.0, 19.0);
            let title = fit_label(ui, &dest.map_name, name_sz, true, text_w);
            text(
                ui,
                &title,
                vec2(text_x, ci.y + 7.5 * unit),
                name_sz,
                true,
                if is_current {
                    INK_ACTIVE_GREEN
                } else {
                    INK_DARK
                },
                0,
            );

            // Subtitle Planet Tag Pill + Current Location Badge
            let tag_y = ci.y + 29.0 * unit;
            let tag_h = (18.5 * unit).clamp(16.0, 21.0);
            let tag_sz = (13.0 * unit).clamp(11.0, 14.0);
            let raw_planet = dest.planet_name.trim();
            let planet_tag = if !raw_planet.is_empty() {
                raw_planet
            } else if is_previous {
                "Điểm trở về"
            } else if is_home {
                "Nhà riêng"
            } else {
                "Khác"
            };
            let tag_fit = fit_label(ui, planet_tag, tag_sz, false, text_w - 14.0);
            let tag_w = (width(ui, &tag_fit, tag_sz, false) + 12.0 * unit).min(text_w);
            let tag_rect = Rect::new(text_x, tag_y, tag_w, tag_h);
            rounded(tag_rect, tag_h * 0.5, if is_current { TAB_ACTIVE_BOT } else { LIST });
            text(
                ui,
                &tag_fit,
                vec2(tag_rect.center().x, tag_rect.y + (tag_h - tag_sz) * 0.40),
                tag_sz,
                false,
                INK_DARK,
                2,
            );

            if is_current {
                let cur_x = tag_rect.right() + 5.0 * unit;
                let cur_avail = ci.right() - cur_x - right_reserved - 4.0;
                let cur_txt = "Đang ở đây";
                let cur_w = width(ui, cur_txt, tag_sz, true) + 12.0 * unit;
                if cur_avail >= cur_w {
                    let cur_r = Rect::new(cur_x, tag_y, cur_w, tag_h);
                    rounded(cur_r, tag_h * 0.5, TAB_ACTIVE_BORDER);
                    text(
                        ui,
                        cur_txt,
                        vec2(cur_r.center().x, cur_r.y + (tag_h - tag_sz) * 0.40),
                        tag_sz,
                        true,
                        WHITE,
                        2,
                    );
                }
            }

            // Right Action Indicator: Hover "BAY >" pill OR crisp 3D Keycap [1..9]
            if hovered {
                let go_w = (46.0 * unit).clamp(40.0, 54.0);
                let go_h = (25.0 * unit).clamp(22.0, 28.0);
                let go_r = Rect::new(
                    ci.right() - go_w - 8.0 * unit,
                    ci.center().y - go_h * 0.5,
                    go_w,
                    go_h,
                );
                draw_parchment_box(go_r, 6.0, FRAME_BORDER, FRAME_BG_TOP, CAPSULE_ACTION);
                let go_sz = (11.5 * unit).clamp(10.5, 13.0);
                text(
                    ui,
                    "BAY >",
                    vec2(go_r.center().x, go_r.y + (go_h - go_sz) * 0.40),
                    go_sz,
                    true,
                    INK_DARK,
                    2,
                );
            } else if let Some((_, key_label)) = key {
                let cap_sz = (24.0 * unit).clamp(20.0, 27.0);
                let cap = Rect::new(
                    ci.right() - cap_sz - 9.0 * unit,
                    ci.center().y - cap_sz * 0.5,
                    cap_sz,
                    cap_sz,
                );
                // 3D mechanical keycap shadow + cap top
                rounded(
                    Rect::new(cap.x, cap.y + 2.0, cap.w, cap.h),
                    6.0,
                    SEPARATOR,
                );
                rounded(cap, 6.0, TAB_INACTIVE_TOP);
                draw_rectangle_lines(
                    cap.x + 0.5,
                    cap.y + 0.5,
                    cap.w - 1.0,
                    cap.h - 1.0,
                    1.0,
                    SEPARATOR,
                );
                let kfs = (12.5 * unit).clamp(11.0, 14.0);
                text(
                    ui,
                    key_label,
                    vec2(cap.center().x, cap.y + (cap.h - kfs) * 0.40),
                    kfs,
                    true,
                    INK_DARK,
                    2,
                );
            }

            if click.is_some_and(|point| card.contains(point)) {
                chosen = Some(*packet_index);
            }
        }
        clip(ui, None);

        // Modern slim scrollbar on right edge of destination viewport
        let max_scroll = (content_h - inner_area.h).max(0.0);
        if max_scroll > 1.0 {
            let track = Rect::new(
                area.right() - scroll_bar_w - 5.0,
                area.y + 8.0,
                scroll_bar_w,
                area.h - 16.0,
            );
            rounded(track, scroll_bar_w * 0.5, SEPARATOR);
            let ratio = (inner_area.h / content_h).clamp(0.16, 1.0);
            let thumb_h = (track.h * ratio).max(24.0);
            let progress = (ui.panel_ui.list.offset / max_scroll).clamp(0.0, 1.0);
            let thumb = Rect::new(
                track.x,
                track.y + progress * (track.h - thumb_h),
                track.w,
                thumb_h,
            );
            rounded(thumb, scroll_bar_w * 0.5, DIVIDER_ORANGE);
        }
    }

    draw_parchment_box(footer, 7.0, BORDER, TAB_INACTIVE_TOP, TAB_INACTIVE_BOT);

    // Currencies on left (Gold, Green Gems, Ruby)
    let cur_items = [
        ("mainImage/myTexture2dimgMoney", state.player.gold, Color::from_rgba(176, 114, 14, 255)),
        ("mainImage/myTexture2dimgDiamond", state.player.gems, Color::from_rgba(22, 132, 68, 255)),
        ("mainImage/luongkhoa", state.player.ruby, Color::from_rgba(196, 36, 74, 255)),
    ];
    let mut cx = footer.x + 10.0 * unit;
    let cur_sz = (12.8 * unit).clamp(11.0, 14.2);
    for (tex, amount, col) in cur_items {
        let icon_r = Rect::new(cx, footer.center().y - 9.0 * unit, 20.0 * unit, 18.0 * unit);
        let _ = draw_ui_texture(ui, assets, tex, icon_r);
        let txt = native_money(amount);
        text(
            ui,
            &txt,
            vec2(icon_r.right() + 5.0 * unit, footer.y + (footer.h - cur_sz) * 0.42),
            cur_sz,
            true,
            col,
            0,
        );
        cx = icon_r.right() + width(ui, &txt, cur_sz, true) + 18.0 * unit;
    }

    // 1-Click Quick Jump Buttons on right ("Về nhà" & "Về chỗ cũ")
    let home_idx = state
        .capsule_maps
        .iter()
        .position(|d| d.map_name.trim().eq_ignore_ascii_case("về nhà"));
    let prev_idx = state
        .capsule_maps
        .iter()
        .position(|d| d.map_name.to_lowercase().contains("chỗ cũ"));

    let mut rx = footer.right() - 8.0 * unit;
    let q_h = (26.0 * unit).clamp(22.0, 30.0);
    let q_sz = (12.0 * unit).clamp(10.5, 13.5);
    for (opt_idx, label) in [(prev_idx, "Về chỗ cũ"), (home_idx, "Về nhà")] {
        let Some(packet_index) = opt_idx else { continue };
        let btn_w = (width(ui, label, q_sz, true) + 22.0 * unit).clamp(72.0, 124.0);
        if rx - btn_w < cx + 6.0 {
            continue;
        }
        let btn = Rect::new(rx - btn_w, footer.center().y - q_h * 0.5, btn_w, q_h);
        let hov = ui.capture_pointer(btn);
        let fill = if hov { CAPSULE_ACTION_HOVER } else { CAPSULE_ACTION };
        draw_parchment_box(btn, 7.0, FRAME_BORDER, FRAME_BG_TOP, fill);
        text(
            ui,
            label,
            vec2(btn.center().x, btn.y + (q_h - q_sz) * 0.40),
            q_sz,
            true,
            INK_DARK,
            2,
        );
        if hov && is_mouse_button_pressed(MouseButton::Left) {
            chosen = Some(packet_index);
        }
        rx = btn.x - 6.0 * unit;
    }

    if let Some(index) = chosen.and_then(|index| i8::try_from(index).ok()) {
        if net.send(build_choose_capsule_map(index)) {
            state.active_panel = ActivePanel::None;
            ui.panel_ui.closed();
        }
    }
    true
}

pub(super) fn draw_capsule_header(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    header: Rect,
) {
    let map_art = match state.map.planet_id {
        0 => Some("img/map0"),
        1 => Some("img/map1"),
        2 => Some("img/map2"),
        _ => None,
    };
    let illustrated = map_art.is_some_and(|art| {
        let rect = Rect::new(header.x + 9.0, header.y + 7.0, 80.0, 70.0);
        if !draw_ui_texture(ui, assets, art, rect) {
            return false;
        }
        draw_rectangle_lines(
            rect.x - 1.0,
            rect.y - 1.0,
            rect.w + 2.0,
            rect.h + 2.0,
            2.0,
            BORDER,
        );
        true
    });
    if !illustrated {
        draw_ui_texture(
            ui,
            assets,
            "mainImage/baycapsule",
            Rect::new(header.x + 20.0, header.y + 13.0, 58.0, 58.0),
        );
    }
    let left = header.x + 101.0;
    let map_name = state.map.map_name.trim();
    let title_y = if map_name.is_empty() { 24.0 } else { 12.0 };
    text(
        ui,
        "Dịch chuyển Capsule",
        vec2(left, header.y + title_y),
        18.0,
        true,
        WHITE,
        0,
    );
    if !map_name.is_empty() {
        let location = format!("Đang ở {map_name}");
        let label = fit_label(ui, &location, 14.0, false, header.right() - left - 8.0);
        text(
            ui,
            &label,
            vec2(left, header.y + 37.0),
            14.0,
            false,
            rgb(0xffedcc),
            0,
        );
    }
    if !state.mod_config.mobile_mode && !state.capsule_maps.is_empty() {
        text(
            ui,
            "Phím 1–9 để bay nhanh",
            vec2(left, header.y + 58.0),
            12.0,
            false,
            rgb(0xffedcc),
            0,
        );
    }
}

pub(super) fn draw_capsule_tabs(ui: &mut UiController, layout: SidebarLayout) {
    let captions = ["Tất cả", "Trái Đất", "Namếc", "Xayda", "Khác"];
    for (index, (rect, caption)) in layout.tabs.into_iter().zip(captions).enumerate() {
        let selected = ui.panel_ui.capsule_filter == index;
        let hovered = ui.capture_pointer(rect);
        let fill = if selected {
            rgb(0xdce7be)
        } else if hovered {
            rgb(0xfff0d4)
        } else {
            rgb(0xe9d7b8)
        };
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
        draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, SEPARATOR);
        if selected {
            draw_rectangle(rect.x, rect.bottom() - 2.0, rect.w, 2.0, rgb(0x627a3d));
        }
        text(
            ui,
            caption,
            vec2(rect.center().x, rect.y + 8.0),
            14.0,
            selected,
            if selected { GREEN_INK } else { rgb(0x553c27) },
            2,
        );
        if hovered && !selected && is_mouse_button_pressed(MouseButton::Left) {
            ui.panel_ui.capsule_filter = index;
            ui.panel_ui.list = ScrollState::default();
        }
    }
}

pub(super) fn draw_capsule_map(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    const SHORTCUTS: [(KeyCode, &str); 9] = [
        (KeyCode::Key1, "1"),
        (KeyCode::Key2, "2"),
        (KeyCode::Key3, "3"),
        (KeyCode::Key4, "4"),
        (KeyCode::Key5, "5"),
        (KeyCode::Key6, "6"),
        (KeyCode::Key7, "7"),
        (KeyCode::Key8, "8"),
        (KeyCode::Key9, "9"),
    ];
    let area = layout.content;
    let filter = ui.panel_ui.capsule_filter;
    let destinations: Vec<_> = state
        .capsule_maps
        .iter()
        .enumerate()
        .filter(|(_, dest)| {
            filter == 0 || capsule_group(&dest.planet_name, &dest.map_name) == filter
        })
        .collect();

    if destinations.is_empty() {
        text(
            ui,
            if state.capsule_maps.is_empty() {
                "Chưa có điểm dịch chuyển."
            } else {
                "Không có điểm đến ở mục này."
            },
            vec2(area.x + 10.0, area.y + 12.0),
            14.0,
            false,
            INK,
            0,
        );
        return;
    }

    let mut chosen = None;
    if ui.input_enabled.get() && !state.chat_input_open {
        chosen = SHORTCUTS
            .iter()
            .zip(&destinations)
            .find(|((key, _), _)| is_key_pressed(*key))
            .map(|(_, (packet_index, _))| *packet_index);
    }

    let row_height = 42.0;
    let length = destinations.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, ptr_input);
    let current_map = state.map.map_name.trim().to_lowercase();
    clip(ui, Some(area));
    for (index, (packet_index, dest)) in destinations.into_iter().enumerate() {
        let row = Rect::new(
            area.x,
            area.y + index as f32 * row_height - ui.panel_ui.list.offset,
            area.w,
            row_height,
        );
        if !row.overlaps(&area) {
            continue;
        }
        let hovered =
            area.contains(ui.pointer()) && row.contains(ui.pointer()) && ui.input_enabled.get();
        let is_current =
            !current_map.is_empty() && current_map == dest.map_name.trim().to_lowercase();
        let fill = if is_current {
            rgb(0xe3eacb)
        } else if hovered {
            rgb(0xffefd3)
        } else {
            rgb(15196114)
        };
        draw_rectangle(row.x, row.y, row.w, row.h, fill);
        draw_rectangle(row.x, row.bottom() - 1.0, row.w, 1.0, SEPARATOR);

        let left = row.x + 10.0;
        let key = SHORTCUTS
            .get(index)
            .filter(|_| !state.mod_config.mobile_mode);
        let name_width = row.right() - left - if key.is_some() { 34.0 } else { 10.0 };
        let title = fit_label(ui, &dest.map_name, 15.5, true, name_width);
        text(
            ui,
            &title,
            vec2(
                left,
                row.y
                    + if dest.planet_name.is_empty() {
                        10.0
                    } else {
                        4.0
                    },
            ),
            15.5,
            true,
            if is_current { GREEN_INK } else { rgb(0x244d69) },
            0,
        );
        if !dest.planet_name.is_empty() {
            let planet = fit_label(ui, &dest.planet_name, 12.5, false, name_width);
            text(
                ui,
                &planet,
                vec2(left, row.y + 23.0),
                12.5,
                false,
                rgb(0x695947),
                0,
            );
        }
        if let Some((_, label)) = key {
            text(
                ui,
                label,
                vec2(row.right() - 13.0, row.y + 12.0),
                13.0,
                false,
                rgb(0x695947),
                1,
            );
        }
        if click.is_some_and(|point| row.contains(point)) {
            chosen = Some(packet_index);
        }
    }
    clip(ui, None);
    scroll_arrows(
        ui,
        assets,
        area,
        ui.panel_ui.list.offset,
        length,
        layout.unit,
    );
    if let Some(index) = chosen.and_then(|index| i8::try_from(index).ok()) {
        if net.send(build_choose_capsule_map(index)) {
            state.active_panel = ActivePanel::None;
        }
    }
}

/// Parses `(current/target)` progress from an achievement description string (e.g. `"Đạt cấp 5 (1/5)"`).
fn parse_achievement_progress(info2: &str) -> Option<f32> {
    let open = info2.rfind('(')?;
    let rest = &info2[open + 1..];
    let close = rest.find(')')?;
    let inside = &rest[..close];
    let (left, right) = inside.split_once('/')?;
    let cur: f64 = left.trim().replace(['.', ','], "").parse().ok()?;
    let max: f64 = right.trim().replace(['.', ','], "").parse().ok()?;
    if max <= 0.0 {
        return None;
    }
    Some((cur / max).clamp(0.0, 1.0) as f32)
}

/// Dedicated standalone Bò Mộng Thành Tích window (`ActivePanel::Achievements`),
/// completely separated from the personal 8-tab character menu.
#[allow(clippy::too_many_lines)]
pub(super) fn draw_bo_mong_panel(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) -> bool {
    if state.active_panel != ActivePanel::Achievements {
        return false;
    }

    let view = ui.view;
    let max_w = (view.width - 44.0).max(320.0);
    let max_h = (view.height - 28.0).max(280.0);
    let w = (view.width * 0.62).clamp(480.0_f32.min(max_w), max_w.min(760.0));
    let h = (view.height * 0.82).clamp(380.0_f32.min(max_h), max_h.min(620.0));
    let unit = (h / 500.0).clamp(0.76, 1.2);
    let outer = Rect::new(
        ((view.width - w) * 0.5).max(8.0),
        ((view.height - h) * 0.5).max(8.0),
        w,
        h,
    );

    let close_sz = (28.0 * unit).clamp(24.0, 34.0);
    let close_rect = if outer.right() + close_sz + 4.0 <= view.width {
        Rect::new(outer.right() + 2.0, outer.y + 4.0, close_sz, close_sz)
    } else {
        Rect::new(
            outer.right() - close_sz - 6.0,
            outer.y + 6.0,
            close_sz,
            close_sz,
        )
    };

    ui.pointer_captured.set(true);
    let pointer_input = input(ui, false);
    let inside =
        outer.contains(pointer_input.pointer) || close_rect.contains(pointer_input.pointer);
    if ui.panel_ui.dismiss_outside(inside, pointer_input) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return true;
    }

    // Drop shadow + distinct royal-bronze Bò Mộng outer frame
    rounded(
        Rect::new(outer.x + 3.0, outer.y + 4.0, outer.w, outer.h),
        13.0,
        Color::from_rgba(0, 0, 0, 78),
    );
    rounded(outer, 12.0, Color::from_rgba(86, 42, 12, 255));
    let inner = Rect::new(outer.x + 2.5, outer.y + 2.5, outer.w - 5.0, outer.h - 5.0);
    rounded(inner, 10.0, Color::from_rgba(252, 241, 218, 255));
    ui.capture_pointer(outer);

    // External Orange-Red `[X]` Close Button
    let close_hover = ui.capture_pointer(close_rect);
    rounded(close_rect, 6.0, Color::from_rgba(86, 42, 12, 255));
    let ci = Rect::new(
        close_rect.x + 2.0,
        close_rect.y + 2.0,
        close_rect.w - 4.0,
        close_rect.h - 4.0,
    );
    rounded(
        ci,
        4.5,
        if close_hover {
            Color::from_rgba(248, 108, 36, 255)
        } else {
            Color::from_rgba(224, 82, 22, 255)
        },
    );
    let cfs = (close_rect.h * 0.64).clamp(13.0, 21.0);
    text(
        ui,
        "X",
        vec2(
            close_rect.center().x,
            close_rect.y + (close_rect.h - cfs) * 0.42,
        ),
        cfs,
        true,
        WHITE,
        2,
    );
    if close_hover && is_mouse_button_pressed(MouseButton::Left) {
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return true;
    }

    // === BÒ MỘNG HEADER BANNER (Warm bronze-gold, Bò Mộng portrait 1142, NO personal menu tabs!) ===
    let header_h = (82.0 * unit).clamp(68.0, 96.0);
    let header = Rect::new(inner.x + 6.0, inner.y + 6.0, inner.w - 12.0, header_h);
    rounded(header, 9.0, Color::from_rgba(128, 66, 20, 255));
    let hi = Rect::new(
        header.x + 1.5,
        header.y + 1.5,
        header.w - 3.0,
        header.h - 3.0,
    );
    rounded(hi, 7.5, Color::from_rgba(168, 92, 32, 255));
    rounded(
        Rect::new(hi.x, hi.y, hi.w, hi.h * 0.5),
        7.5,
        Color::from_rgba(196, 114, 42, 255),
    );

    // Bò Mộng Avatar (icon 1142) in gold emblem frame
    let av_sz = (header_h - 14.0).clamp(52.0, 76.0);
    let av_box = Rect::new(
        header.x + 10.0,
        header.y + (header_h - av_sz) * 0.5,
        av_sz,
        av_sz,
    );
    rounded(av_box, 9.0, Color::from_rgba(248, 204, 88, 255));
    let av_in = Rect::new(
        av_box.x + 2.0,
        av_box.y + 2.0,
        av_box.w - 4.0,
        av_box.h - 4.0,
    );
    rounded(av_in, 7.0, Color::from_rgba(255, 246, 224, 255));
    portrait(ui, assets, net, 1142, av_in, true);

    let total = state.achievements.len();
    let done_count = state
        .achievements
        .iter()
        .filter(|a| a.finished || a.received)
        .count();
    let claimable_count = state
        .achievements
        .iter()
        .filter(|a| a.finished && !a.received)
        .count();
    let total_gems: i64 = state
        .achievements
        .iter()
        .map(|a| i64::from(a.money.max(0)))
        .sum();

    let tx = av_box.right() + 12.0 * unit;
    text(
        ui,
        "BÒ MỘNG — NHIỆM VỤ THÀNH TÍCH",
        vec2(tx, header.y + 10.0 * unit),
        (16.5 * unit).clamp(13.5, 19.0),
        true,
        Color::from_rgba(255, 244, 176, 255),
        0,
    );
    text(
        ui,
        "Cần cù bù siêng năng! Hoàn thành mốc để tích lũy thưởng Ngọc.",
        vec2(tx, header.y + 33.0 * unit),
        (12.2 * unit).clamp(10.5, 14.0),
        false,
        Color::from_rgba(255, 238, 212, 245),
        0,
    );

    // Compact header stat pills
    let pill_y = header.bottom() - 24.0 * unit;
    let pill_h = (19.0 * unit).clamp(17.0, 22.0);
    let mut px = tx;
    for (lbl, bg) in [
        (
            format!("Hoàn thành: {done_count}/{total}"),
            Color::from_rgba(40, 148, 66, 255),
        ),
        (
            format!("Chờ nhận: {claimable_count}"),
            Color::from_rgba(222, 118, 20, 255),
        ),
        (
            format!("Tổng thưởng: +{total_gems} ngọc"),
            Color::from_rgba(34, 116, 208, 255),
        ),
    ] {
        let fs = (11.2 * unit).clamp(10.0, 12.5);
        let pw = width(ui, &lbl, fs, true) + 14.0;
        if px + pw > header.right() - 8.0 {
            break;
        }
        let pr = Rect::new(px, pill_y, pw, pill_h);
        rounded(pr, pill_h * 0.45, bg);
        text(
            ui,
            &lbl,
            vec2(pr.center().x, pr.y + (pill_h - fs) * 0.4),
            fs,
            true,
            WHITE,
            2,
        );
        px += pw + 6.0;
    }

    // === 4 DEDICATED BÒ MỘNG FILTER TABS ===
    let tab_y = header.bottom() + 8.0 * unit;
    let tab_h = (30.0 * unit).clamp(25.0, 34.0);
    let tab_gap = 6.0 * unit;
    let filter_labels = ["Tất Cả", "Hoàn Thành", "Đang Làm", "Đã Nhận"];
    let tab_w = (inner.w - 16.0 - tab_gap * 3.0) / 4.0;
    let active_filter = ui.panel_ui.bo_mong_tab.min(3);
    for (idx, lbl) in filter_labels.iter().enumerate() {
        let tr = Rect::new(
            inner.x + 8.0 + idx as f32 * (tab_w + tab_gap),
            tab_y,
            tab_w,
            tab_h,
        );
        let hov = ui.capture_pointer(tr);
        let is_act = idx == active_filter;
        rounded(
            tr,
            7.0,
            if is_act {
                Color::from_rgba(148, 72, 18, 255)
            } else {
                Color::from_rgba(196, 162, 118, 255)
            },
        );
        rounded(
            Rect::new(tr.x + 1.5, tr.y + 1.5, tr.w - 3.0, tr.h - 3.0),
            5.5,
            if is_act {
                Color::from_rgba(246, 174, 62, 255)
            } else if hov {
                Color::from_rgba(255, 248, 232, 255)
            } else {
                Color::from_rgba(244, 230, 202, 255)
            },
        );
        let fs = (12.8 * unit).clamp(11.0, 14.2);
        text(
            ui,
            lbl,
            vec2(tr.center().x, tr.y + (tab_h - fs) * 0.42),
            fs,
            true,
            if is_act {
                Color::from_rgba(68, 28, 4, 255)
            } else {
                Color::from_rgba(92, 54, 22, 255)
            },
            2,
        );
        if !is_act && ui.pointer_tapped(tr) {
            ui.panel_ui.bo_mong_tab = idx;
            ui.panel_ui.list = ScrollState::default();
        }
    }

    // === ACHIEVEMENTS LIST AREA ===
    let footer_h = (32.0 * unit).clamp(26.0, 36.0);
    let list_area = Rect::new(
        inner.x + 8.0,
        tab_y + tab_h + 8.0 * unit,
        inner.w - 16.0,
        (inner.bottom() - (tab_y + tab_h + 8.0 * unit) - footer_h - 6.0).max(80.0),
    );

    let filtered: Vec<(usize, &crate::state::AchievementEntry)> = state
        .achievements
        .iter()
        .enumerate()
        .filter(|(_, item)| match active_filter {
            1 => item.finished && !item.received,
            2 => !item.finished && !item.received,
            3 => item.received,
            _ => true,
        })
        .collect();

    if filtered.is_empty() {
        rounded(list_area, 8.0, Color::from_rgba(255, 249, 238, 255));
        let empty_msg = match active_filter {
            1 => "Chưa có thành tích nào đang chờ nhận thưởng.",
            2 => "Tuyệt vời! Bạn không còn thành tích nào đang dang dở.",
            3 => "Bạn chưa nhận thưởng thành tích nào.",
            _ => "Chưa có dữ liệu thành tích từ Bò Mộng.",
        };
        text(
            ui,
            empty_msg,
            vec2(list_area.center().x, list_area.center().y - 10.0),
            (14.0 * unit).clamp(12.0, 15.5),
            true,
            Color::from_rgba(122, 86, 52, 255),
            2,
        );
    } else {
        let card_h = (64.0 * unit).clamp(54.0, 72.0);
        let card_gap = 6.0 * unit;
        let stride = card_h + card_gap;
        let length = filtered.len() as f32 * stride + 4.0;
        let _ = ui
            .panel_ui
            .list
            .update(list_area, length, false, pointer_input);
        clip(ui, Some(list_area));

        for (display_idx, (orig_idx, item)) in filtered.iter().enumerate() {
            let top = list_area.y + display_idx as f32 * stride - ui.panel_ui.list.offset;
            let card = Rect::new(list_area.x, top, list_area.w, card_h);
            if !card.overlaps(&list_area) {
                continue;
            }
            let hovered =
                list_area.contains(pointer_input.pointer) && card.contains(pointer_input.pointer);

            // Soft drop shadow + clean white/tinted achievement card
            rounded(
                Rect::new(card.x + 1.0, card.y + 2.0, card.w - 1.0, card.h),
                9.0,
                Color::from_rgba(86, 48, 16, 28),
            );
            let border = if item.received {
                Color::from_rgba(202, 178, 134, 255)
            } else if item.finished {
                Color::from_rgba(44, 164, 72, 255)
            } else {
                Color::from_rgba(198, 178, 150, 255)
            };
            let bg = if item.received {
                Color::from_rgba(248, 243, 232, 255)
            } else if item.finished {
                if hovered {
                    Color::from_rgba(236, 252, 240, 255)
                } else {
                    Color::from_rgba(244, 255, 246, 255)
                }
            } else if hovered {
                Color::from_rgba(255, 252, 244, 255)
            } else {
                WHITE
            };
            rounded(card, 9.0, border);
            rounded(
                Rect::new(card.x + 1.6, card.y + 1.6, card.w - 3.2, card.h - 3.2),
                7.5,
                bg,
            );

            // Left emblem circle with index number
            let badge_sz = (36.0 * unit).clamp(30.0, 42.0);
            let badge_cx = card.x + 10.0 + badge_sz * 0.5;
            let badge_cy = card.center().y;
            let emblem_bg = if item.received {
                Color::from_rgba(216, 156, 48, 255)
            } else if item.finished {
                Color::from_rgba(38, 166, 70, 255)
            } else {
                Color::from_rgba(156, 134, 110, 255)
            };
            draw_circle(badge_cx, badge_cy, badge_sz * 0.5, emblem_bg);
            draw_circle(
                badge_cx,
                badge_cy,
                badge_sz * 0.42,
                Color::new(
                    emblem_bg.r * 0.85,
                    emblem_bg.g * 0.85,
                    emblem_bg.b * 0.85,
                    0.45,
                ),
            );
            let num_fs = (14.0 * unit).clamp(12.0, 16.0);
            text(
                ui,
                &format!("{}", orig_idx + 1),
                vec2(badge_cx, badge_cy - num_fs * 0.54),
                num_fs,
                true,
                WHITE,
                2,
            );

            // Right reward gem pill + status badge
            let right_x = card.right() - 10.0;
            let rew_lbl = format!("+{} Ngọc", format_number_vi(i64::from(item.money)));
            let rew_fs = (11.5 * unit).clamp(10.0, 13.0);
            let rew_w = (width(ui, &rew_lbl, rew_fs, true) + 14.0).max(66.0);
            let rew_h = (20.0 * unit).clamp(17.0, 23.0);
            let rew_r = Rect::new(right_x - rew_w, card.y + 8.0 * unit, rew_w, rew_h);
            rounded(rew_r, rew_h * 0.45, Color::from_rgba(22, 148, 132, 255));
            text(
                ui,
                &rew_lbl,
                vec2(rew_r.center().x, rew_r.y + (rew_h - rew_fs) * 0.42),
                rew_fs,
                true,
                WHITE,
                2,
            );

            let (st_lbl, st_bg) = if item.received {
                ("ĐÃ NHẬN", Color::from_rgba(182, 132, 52, 255))
            } else if item.finished {
                ("HOÀN THÀNH", Color::from_rgba(34, 162, 68, 255))
            } else {
                ("ĐANG LÀM", Color::from_rgba(164, 148, 132, 255))
            };
            let st_fs = (10.5 * unit).clamp(9.5, 11.8);
            let st_w = (width(ui, st_lbl, st_fs, true) + 14.0).max(rew_w);
            let st_h = (19.0 * unit).clamp(16.0, 21.0);
            let st_r = Rect::new(right_x - st_w, rew_r.bottom() + 5.0 * unit, st_w, st_h);
            rounded(st_r, st_h * 0.45, st_bg);
            text(
                ui,
                st_lbl,
                vec2(st_r.center().x, st_r.y + (st_h - st_fs) * 0.42),
                st_fs,
                true,
                WHITE,
                2,
            );

            // Center title, description, and progress bar
            let content_x = card.x + 18.0 + badge_sz;
            let content_w = (st_r.x.min(rew_r.x) - content_x - 10.0).max(80.0);
            let title_fs = (14.0 * unit).clamp(12.0, 15.5);
            let desc_fs = (12.0 * unit).clamp(10.5, 13.5);
            clip(
                ui,
                Some(Rect::new(
                    content_x,
                    list_area.y.max(card.y),
                    content_w,
                    list_area.bottom().min(card.bottom()) - list_area.y.max(card.y),
                )),
            );
            text(
                ui,
                &item.info1,
                vec2(content_x, card.y + 7.0 * unit),
                title_fs,
                true,
                Color::from_rgba(62, 32, 10, 255),
                0,
            );
            text(
                ui,
                &item.info2,
                vec2(content_x, card.y + 27.0 * unit),
                desc_fs,
                false,
                Color::from_rgba(32, 118, 52, 255),
                0,
            );
            let ratio = if item.finished || item.received {
                1.0
            } else {
                parse_achievement_progress(&item.info2).unwrap_or(0.0)
            };
            let bar = Rect::new(
                content_x,
                card.bottom() - 12.0 * unit,
                content_w.min(260.0),
                6.5,
            );
            rounded(bar, 3.2, Color::from_rgba(226, 218, 206, 255));
            if ratio > 0.005 {
                rounded(
                    Rect::new(bar.x, bar.y, (bar.w * ratio).max(6.5).min(bar.w), bar.h),
                    3.2,
                    if item.finished || item.received {
                        Color::from_rgba(38, 174, 76, 255)
                    } else {
                        Color::from_rgba(54, 132, 232, 255)
                    },
                );
            }
            clip(ui, Some(list_area));
        }
        clip(ui, None);
        scroll_arrows(ui, assets, list_area, ui.panel_ui.list.offset, length, unit);
    }

    // === CLEAN FOOTER BAR (Gem balance + Close hint) ===
    let footer = Rect::new(
        inner.x + 8.0,
        inner.bottom() - footer_h - 4.0,
        inner.w - 16.0,
        footer_h,
    );
    rounded(footer, 7.0, Color::from_rgba(238, 222, 192, 255));
    let f_fs = (12.8 * unit).clamp(11.0, 14.0);
    text(
        ui,
        &format!(
            "Ngọc xanh hiện có: {}  •  Hồng ngọc: {}",
            format_number_vi(state.player.gems),
            format_number_vi(state.player.ruby)
        ),
        vec2(footer.x + 10.0, footer.y + (footer_h - f_fs) * 0.44),
        f_fs,
        true,
        Color::from_rgba(78, 42, 14, 255),
        0,
    );
    text(
        ui,
        "Bấm [X] hoặc ra ngoài để đóng",
        vec2(footer.right() - 10.0, footer.y + (footer_h - f_fs) * 0.44),
        (11.2 * unit).clamp(10.0, 12.5),
        false,
        Color::from_rgba(128, 86, 48, 255),
        1,
    );

    true
}

#[allow(dead_code)]
pub(super) fn draw_achievements(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let area = layout.content;
    if state.achievements.is_empty() {
        text(
            ui,
            "Chưa có thành tích.",
            vec2(area.x + 12.0 * unit, area.y + 12.0 * unit),
            15.0 * unit,
            false,
            INK,
            0,
        );
        return;
    }
    let row_height = SOCIAL_ROW_HEIGHT * unit;
    let length = state.achievements.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let _ = ui.panel_ui.list.update(area, length, false, ptr_input);
    clip(ui, Some(area));
    for (idx, item) in state.achievements.iter().enumerate() {
        let row = Rect::new(
            area.x,
            area.y + idx as f32 * row_height - ui.panel_ui.list.offset,
            area.w,
            row_height,
        );
        if !row.overlaps(&area) {
            continue;
        }
        draw_rectangle(row.x, row.y, row.w, row.h - 2.0 * unit, rgb(15196114));
        let status = if item.received {
            "Đã nhận"
        } else if item.finished {
            "Hoàn thành"
        } else {
            "Chưa xong"
        };
        text(
            ui,
            &format!("{} ({status})", item.info1),
            vec2(row.x + 10.0 * unit, row.y + 4.0 * unit),
            14.0 * unit,
            true,
            INK,
            0,
        );
        text(
            ui,
            &format!("{} | +{} ngọc", item.info2, item.money),
            vec2(row.x + 10.0 * unit, row.y + 24.0 * unit),
            12.0 * unit,
            false,
            GREEN_INK,
            0,
        );
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
}

pub(super) fn draw_combat_flag(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let area = layout.content;
    if state.combat_flags.is_empty() {
        text(
            ui,
            "Chưa có danh sách cờ PK.",
            vec2(area.x + 12.0 * unit, area.y + 12.0 * unit),
            14.0 * unit,
            false,
            INK,
            0,
        );
        return;
    }
    let row_height = (52.0 * unit).max(34.0);
    let length = state.combat_flags.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let pending = ui.panel_ui.combat_flag_row;
    let click = if pending.is_none() {
        ui.panel_ui.list.update(area, length, false, ptr_input)
    } else {
        None
    };
    let mut chosen = None;
    clip(ui, Some(area));
    for (idx, flag) in state.combat_flags.iter().enumerate() {
        let row = Rect::new(
            area.x,
            area.y + idx as f32 * row_height - ui.panel_ui.list.offset,
            area.w,
            row_height,
        );
        if !row.overlaps(&area) {
            continue;
        }
        let active = state.player.flag == flag.index;
        let selected = pending.is_some_and(|(index, _)| index == flag.index);
        draw_rectangle(
            row.x,
            row.y,
            row.w,
            row.h - 2.0 * unit,
            if selected { rgb(16383818) } else { rgb(15196114) },
        );
        let icon_col = Rect::new(row.x, row.y, 44.0 * unit, row.h - 2.0 * unit);
        draw_rectangle(icon_col.x, icon_col.y, icon_col.w, icon_col.h,
            if selected { rgb(9541120) } else { rgb(9993045) });
        let tpl = state.item_templates.get(&flag.template_id);
        let icon_id = state
            .combat_flag_icons
            .get(&flag.index)
            .copied()
            .or_else(|| tpl.map(|t| t.icon_id))
            .unwrap_or(0);
        if icon_id > 0 {
            draw_ui_icon(
                ui,
                assets,
                net,
                icon_id,
                Rect::new(
                    row.x + 6.0 * unit,
                    row.y + 6.0 * unit,
                    34.0 * unit,
                    34.0 * unit,
                ),
            );
        }
        let mut title = if flag.index == 0 {
            "Tháo cờ (Không PK)".to_owned()
        } else {
            tpl.map_or_else(|| format!("Cờ #{}", flag.index), |t| t.name.clone())
        };
        if active {
            title.push_str(" ✓");
        }
        text(
            ui,
            &title,
            vec2(row.x + 48.0 * unit, row.y + 6.0 * unit),
            (17.0 * unit).max(12.0),
            true,
            if active { GREEN_INK } else { INK },
            0,
        );
        if let Some(opt) = flag.options.first().filter(|opt| !matches!(opt.option_id, 102 | 107)) {
            let formatted = state.format_option(opt);
            text(
                ui,
                &formatted,
                vec2(row.x + 48.0 * unit, row.y + 24.0 * unit),
                (14.0 * unit).max(10.0),
                false,
                rgb(0x214d8b),
                0,
            );
        }
        if click.is_some_and(|p| row.contains(p)) {
            chosen = Some((flag.index, row.bottom()));
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
    if let Some(choice) = chosen {
        ui.panel_ui.combat_flag_row = Some(choice);
    }
    if let Some((flag, anchor_y)) = pending {
        let height = (45.0 * unit).max(32.0);
        let width = (area.w - 12.0).min(250.0);
        let popup = Rect::new(area.x + 6.0, anchor_y.min(area.bottom() - height - 3.0), width, height);
        let gap = 4.0;
        let half = (width - 3.0 * gap) * 0.5;
        rounded(popup, 5.0, rgb(0x744e26));
        let apply = Rect::new(popup.x + gap, popup.y + gap, half, height - 2.0 * gap);
        let back = Rect::new(apply.right() + gap, apply.y, half, apply.h);
        let apply_hover = ui.capture_pointer(apply);
        let back_hover = ui.capture_pointer(back);
        ui.draw_nro_game_button(apply, if flag == 0 { "Tắt cờ" } else { "Đổi cờ" }, 15.0, NroBtnKind::Orange, apply_hover);
        ui.draw_nro_game_button(back, "Quay lại", 15.0, NroBtnKind::Wood, back_hover);
        if ui.pointer_tapped(apply) {
            let _ = net.send(crate::protocol::build_choose_combat_flag(flag));
            ui.panel_ui.combat_flag_row = None;
        } else if ui.pointer_tapped(back) {
            ui.panel_ui.combat_flag_row = None;
        }
    }
}

pub(super) fn draw_player_menu(
    ui: &mut UiController,
    state: &mut GameState,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let Some(menu) = state.player_menu.clone() else {
        text(
            ui,
            "Chưa chọn người chơi.",
            vec2(
                layout.content.x + 12.0 * unit,
                layout.content.y + 12.0 * unit,
            ),
            14.0 * unit,
            false,
            INK,
            0,
        );
        return;
    };
    let name = state
        .remote_players
        .get(&menu.player_id)
        .map_or_else(|| format!("ID #{}", menu.player_id), |p| p.name.clone());
    let header = Rect::new(
        layout.content.x,
        layout.content.y,
        layout.content.w,
        72.0 * unit,
    );
    draw_rectangle(header.x, header.y, header.w, header.h, rgb(15196114));
    text(
        ui,
        &name,
        vec2(header.x + 10.0 * unit, header.y + 8.0 * unit),
        16.0 * unit,
        true,
        INK,
        0,
    );
    text(
        ui,
        &format!(
            "Sức mạnh: {} ({})",
            format_compact_vi(menu.power),
            menu.caption
        ),
        vec2(header.x + 10.0 * unit, header.y + 34.0 * unit),
        13.0 * unit,
        false,
        GREEN_INK,
        0,
    );

    let actions = [
        ("Giao dịch", 0u8),
        ("Kết bạn", 1u8),
        ("Mời vào bang", 2u8),
        ("Chat riêng", 3u8),
    ];
    let mut y = header.bottom() + 8.0 * unit;
    for (label, kind) in actions {
        let btn = Rect::new(layout.content.x, y, layout.content.w, 36.0 * unit);
        draw_rectangle(btn.x, btn.y, btn.w, btn.h, rgb(0x3a6c8e));
        text(
            ui,
            label,
            vec2(btn.center().x, btn.y + 8.0 * unit),
            15.0 * unit,
            true,
            WHITE,
            2,
        );
        if ui.pointer_tapped(btn) {
            match kind {
                0 => {
                    crate::trade::invite(state, net, menu.player_id);
                }
                1 => {
                    let _ = net.send(build_friend(1, menu.player_id));
                }
                2 => {
                    let _ = net.send(crate::protocol::build_clan_invite(0, menu.player_id, 0, 0));
                }
                3 => {
                    state.open_chat(crate::state::ChatChannel::Private(menu.player_id));
                    state.active_panel = ActivePanel::None;
                }
                _ => {}
            }
        }
        y += 42.0 * unit;
    }
}

pub(super) fn draw_loot_history(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let bar_h = 32.0 * unit;
    let clear_btn = Rect::new(
        layout.content.x,
        layout.content.y,
        layout.content.w,
        bar_h - 4.0 * unit,
    );
    draw_rectangle(
        clear_btn.x,
        clear_btn.y,
        clear_btn.w,
        clear_btn.h,
        rgb(15723751),
    );
    draw_rectangle_lines(
        clear_btn.x,
        clear_btn.y,
        clear_btn.w,
        clear_btn.h,
        1.0,
        BORDER,
    );
    text(
        ui,
        &format!("Lịch sử nhặt đồ ({}) - Xóa", state.loot_history.len()),
        vec2(clear_btn.center().x, clear_btn.y + 5.0 * unit),
        14.0 * unit,
        true,
        INK,
        2,
    );
    if ui.pointer_tapped(clear_btn) {
        state.loot_history.clear();
    }
    let area = Rect::new(
        layout.content.x,
        layout.content.y + bar_h,
        layout.content.w,
        (layout.content.h - bar_h).max(40.0),
    );
    if state.loot_history.is_empty() {
        text(
            ui,
            "Chưa nhặt vật phẩm nào.",
            vec2(area.x + 12.0 * unit, area.y + 12.0 * unit),
            14.0 * unit,
            false,
            INK,
            0,
        );
        return;
    }
    let row_height = SOCIAL_ROW_HEIGHT * unit;
    let length = state.loot_history.len() as f32 * row_height;
    let ptr_input = input(ui, false);
    let _ = ui.panel_ui.list.update(area, length, false, ptr_input);
    clip(ui, Some(area));
    for (idx, entry) in state.loot_history.iter().rev().enumerate() {
        let row = Rect::new(
            area.x,
            area.y + idx as f32 * row_height - ui.panel_ui.list.offset,
            area.w,
            row_height,
        );
        if !row.overlaps(&area) {
            continue;
        }
        draw_rectangle(row.x, row.y, 40.0 * unit, row.h - 2.0 * unit, rgb(9993045));
        draw_rectangle(
            row.x + 40.0 * unit,
            row.y,
            row.w - 40.0 * unit,
            row.h - 2.0 * unit,
            rgb(15196114),
        );
        if entry.icon_id > 0 {
            draw_ui_icon(
                ui,
                assets,
                net,
                entry.icon_id,
                Rect::new(
                    row.x + 3.0 * unit,
                    row.y + 4.0 * unit,
                    34.0 * unit,
                    34.0 * unit,
                ),
            );
        }
        text(
            ui,
            &entry.name,
            vec2(row.x + 46.0 * unit, row.y + 4.0 * unit),
            14.0 * unit,
            true,
            GREEN_INK,
            0,
        );
        if !entry.detail.is_empty() {
            text(
                ui,
                &entry.detail,
                vec2(row.x + 46.0 * unit, row.y + 24.0 * unit),
                12.0 * unit,
                false,
                INK,
                0,
            );
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);
}

/// Port of C# `Panel.paintLogChat` (`Panel.cs:5777-5833`): World Chat & Private Chat log panel.
pub(super) fn draw_world_chat(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: SidebarLayout,
) {
    let unit = layout.unit;
    let area = layout.content;
    let row_height = 50.0 * unit;
    let count = state.global_chat_feed.len();
    let total_rows = count + 1;
    let length = total_rows as f32 * row_height + 6.0;
    let ptr_input = input(ui, false);
    let click = ui.panel_ui.list.update(area, length, false, ptr_input);

    let mut reply_target: Option<crate::state::ChatChannel> = None;
    let mut toggled_view = false;

    clip(ui, Some(area));
    // Row 0: Toggle World Chat banner + quick "Chat TG" button (exact C# `Panel.cs:5796-5804`)
    let top0 = area.y + 4.0 - ui.panel_ui.list.offset;
    let row0 = Rect::new(area.x, top0, area.w, row_height - 2.0 * unit);
    if row0.overlaps(&area) {
        draw_list_row_card(row0, rgb(15196114));
        let toggle_label = if state.mod_config.show_world_chat {
            "Kênh chat thế giới: Đang bật"
        } else {
            "Kênh chat thế giới: Đang tắt"
        };
        text(
            ui,
            toggle_label,
            vec2(row0.x + 10.0 * unit, row0.y + 15.0 * unit),
            13.5 * unit,
            true,
            INK,
            0,
        );
        let toggle_btn = Rect::new(
            row0.right() - 134.0 * unit,
            row0.y + 8.0 * unit,
            56.0 * unit,
            32.0 * unit,
        );
        let chat_btn = Rect::new(
            row0.right() - 72.0 * unit,
            row0.y + 8.0 * unit,
            66.0 * unit,
            32.0 * unit,
        );
        draw_rectangle(
            toggle_btn.x,
            toggle_btn.y,
            toggle_btn.w,
            toggle_btn.h,
            if state.mod_config.show_world_chat {
                Color::from_rgba(165, 58, 42, 240)
            } else {
                Color::from_rgba(42, 138, 66, 240)
            },
        );
        text(
            ui,
            if state.mod_config.show_world_chat {
                "Tắt"
            } else {
                "Bật"
            },
            vec2(toggle_btn.center().x, toggle_btn.y + 8.0 * unit),
            14.0 * unit,
            true,
            WHITE,
            2,
        );
        draw_rectangle(
            chat_btn.x,
            chat_btn.y,
            chat_btn.w,
            chat_btn.h,
            Color::from_rgba(32, 112, 198, 240),
        );
        text(
            ui,
            "Chat TG",
            vec2(chat_btn.center().x, chat_btn.y + 8.0 * unit),
            14.0 * unit,
            true,
            WHITE,
            2,
        );
        if click.is_some_and(|p| toggle_btn.contains(p)) {
            toggled_view = true;
        } else if click.is_some_and(|p| chat_btn.contains(p)) {
            reply_target = Some(crate::state::ChatChannel::Global);
        }
    }

    if count == 0 {
        text(
            ui,
            "Chưa có tin nhắn thế giới nào.",
            vec2(area.center().x, area.y + 88.0 * unit),
            15.0 * unit,
            true,
            GREEN_INK,
            2,
        );
    } else {
        for (idx, msg) in state.global_chat_feed.iter().rev().enumerate() {
            let row_top = area.y + 4.0 + (idx + 1) as f32 * row_height - ui.panel_ui.list.offset;
            let row = Rect::new(area.x, row_top, area.w, row_height - 2.0 * unit);
            if !row.overlaps(&area) {
                continue;
            }
            let hovered = row.contains(ui.pointer()) && ui.input_enabled.get();
            let icon_rect = Rect::new(row.x, row.y, 48.0 * unit, row.h);
            let body_rect = Rect::new(row.x + 52.0 * unit, row.y, row.w - 52.0 * unit, row.h);
            rounded(icon_rect, 4.0, rgb(if hovered { 9541120 } else { 9993045 }));
            draw_list_row_card(body_rect, rgb(if hovered { 16383818 } else { 15196114 }));
            let icon_id = if msg.head_icon >= 0 {
                Some(msg.head_icon)
            } else {
                state.head_avatars.get(&msg.head).copied()
            };
            if let Some(icon_id) = icon_id {
                draw_ui_icon(ui, assets, net, icon_id, icon_rect);
            }
            let header = if msg.is_private {
                format!("{} (Riêng)", msg.sender)
            } else {
                msg.sender.clone()
            };
            text(
                ui,
                &header,
                vec2(body_rect.x + 8.0 * unit, body_rect.y + 4.0 * unit),
                14.5 * unit,
                true,
                GREEN_INK,
                0,
            );
            // Exact C# `Panel.cs:5823-5830`: red for World Chat (`isChatServer`), blue for Private Chat
            let msg_color = if msg.is_private {
                Color::from_rgba(24, 108, 224, 255)
            } else {
                Color::from_rgba(198, 36, 28, 255)
            };
            text(
                ui,
                &msg.text,
                vec2(body_rect.x + 8.0 * unit, body_rect.y + 24.0 * unit),
                13.5 * unit,
                false,
                msg_color,
                0,
            );
            if click.is_some_and(|p| row.contains(p)) {
                reply_target = Some(if msg.player_id > 0 {
                    crate::state::ChatChannel::Private(msg.player_id)
                } else {
                    crate::state::ChatChannel::Global
                });
            }
        }
    }
    clip(ui, None);
    scroll_arrows(ui, assets, area, ui.panel_ui.list.offset, length, unit);

    if toggled_view {
        state.mod_config.show_world_chat = !state.mod_config.show_world_chat;
        if !state.mod_config.show_world_chat {
            state.world_chat_queue.clear();
            state.world_chat_active_started_at = None;
        }
    }
    if let Some(channel) = reply_target {
        state.open_chat(channel);
        state.active_panel = ActivePanel::None;
    }
}
