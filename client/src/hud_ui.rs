use super::*;
use crate::state::{SKILL_SHORTCUT_COUNT, SKILL_SHORTCUT_LABELS};

struct HudLayout {
    profile: Rect,
    menu: Rect,
    beans: Rect,
    porata: Rect,
    slots: [Rect; SKILL_SHORTCUT_COUNT],
    mobile_skill_page_btn: Option<Rect>,
}

impl HudLayout {
    fn new(view: UiView, mobile_mode: bool) -> Self {
        let (profile, menu, beans, porata, slots, mobile_skill_page_btn) = if mobile_mode {
            let rects = crate::mobile_touch::mobile_hud_rects(view.width, view.height);
            // Synchronize the 5-slot mobile skill bar directly with `mobile_hud_rects`
            // so it stays centered strictly beneath the 8 circular shortcuts [A F E G N I - =].
            // Skill page switching (1-5 / 6-0) is handled by the circular [S] button on the right.
            let slots = std::array::from_fn(|index| rects.skill_slots[index % 5]);
            (
                Rect::new(0.0, 0.0, 262.0, 70.0),
                Rect::new(0.0, 72.0, 64.0, 94.0),
                rects.beans,
                Rect::new(
                    rects.beans.x + 4.0,
                    rects.beans_hit.y - 52.0,
                    44.0,
                    44.0,
                ),
                slots,
                None,
            )
        } else {
            let slots = std::array::from_fn(|index| {
                Rect::new(
                    32.0 + (index % 5) as f32 * 80.0,
                    view.height - 82.0 - (index / 5) as f32 * 64.0,
                    56.0,
                    56.0,
                )
            });
            (
                Rect::new(0.0, 0.0, 309.0, 82.0),
                Rect::new(0.0, 88.0, 72.0, 132.0),
                Rect::new(view.width - 90.0, view.height - 102.0, 80.0, 80.0),
                Rect::new(view.width - 72.0, view.height - 154.0, 44.0, 44.0),
                slots,
                None,
            )
        };
        Self {
            profile,
            menu,
            beans,
            porata,
            slots,
            mobile_skill_page_btn,
        }
    }
}

fn format_vn_clock_at(unix_secs: u64) -> String {
    // Vietnam local time (ICT = UTC+7), pure Rust with Howard Hinnant's civil-from-days algorithm.
    let local_secs = unix_secs.saturating_add(7 * 3600);
    let secs_of_day = local_secs % 86_400;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    let z = (local_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    format!("{hour:02}:{minute:02}:{second:02} {day:02}/{month:02}/{year:04}")
}

fn format_vn_clock_now() -> String {
    format_vn_clock_at(crate::clock::unix_time().as_secs())
}

fn draw_hud_outlined(
    ui: &UiController,
    value: &str,
    position: Vec2,
    size: f32,
    color: Color,
    outline: Color,
    centered: bool,
) {
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] {
        text(ui, value, position + vec2(dx, dy), size, outline, centered);
    }
    text(ui, value, position, size, color, centered);
}

fn draw_mobile_brand_title(ui: &UiController, left_limit: f32, right_limit: f32) {
    let avail_w = right_limit - left_limit;
    if avail_w < 130.0 {
        return;
    }
    let title = "NGỌC RỒNG CHILL";
    let font = ui.legacy_fonts[1]
        .as_ref()
        .map(|(font, _)| font)
        .or(ui.font.as_ref());
    let mut size = 25.0_f32;
    while size > 15.0
        && measure_text(title, font, FONT_RASTER_PX, ui.ui_font_scale(size, true)).width
            > avail_w - 12.0
    {
        size -= 1.0;
    }
    let cx = (left_limit + right_limit) * 0.5;
    let y = 10.0;
    let dark_outline = Color::from_rgba(68, 22, 4, 240);
    let warm_glow = Color::from_rgba(218, 92, 12, 235);
    // Bold warm NRO orange-gold stylized outline matching the reference header placement
    for (dx, dy) in [
        (-2.0, 0.0),
        (2.0, 0.0),
        (0.0, -2.0),
        (0.0, 2.0),
        (-1.5, -1.5),
        (1.5, -1.5),
        (-1.5, 1.5),
        (1.5, 1.5),
        (0.0, 3.0),
    ] {
        text(ui, title, vec2(cx + dx, y + dy), size, dark_outline, true);
    }
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
        text(ui, title, vec2(cx + dx, y + dy), size, warm_glow, true);
    }
    text(
        ui,
        title,
        vec2(cx, y),
        size,
        Color::from_rgba(255, 206, 62, 255),
        true,
    );
}

pub(super) fn text(
    ui: &UiController,
    value: &str,
    position: Vec2,
    size: f32,
    color: Color,
    centered: bool,
) {
    let density = ui.text_density.get();
    let font = ui.legacy_fonts[1]
        .as_ref()
        .map(|(font, _)| font)
        .or(ui.font.as_ref());
    let scale = ui.ui_font_scale(size, true);
    let offset_x = if centered {
        -measure_text(value, font, FONT_RASTER_PX, scale).width * 0.5
    } else {
        0.0
    };
    let baseline = ui.font_baseline(true, scale);
    let point = snap_to_pixel(position + vec2(offset_x, baseline), density);
    draw_text_ex(
        value,
        point.x,
        point.y,
        TextParams {
            font,
            font_size: FONT_RASTER_PX,
            font_scale: scale,
            color,
            ..Default::default()
        },
    );
}

fn target_text(state: &GameState) -> (String, Option<String>) {
    if state.map.waypoints.iter().any(|waypoint| {
        waypoint.is_enter
            && crate::map_transition::reached(&state.map, waypoint, state.player.x, state.player.y)
    }) {
        return ("Đi vào".to_owned(), None);
    }
    if let Some(mob) = state
        .target
        .mob_index
        .and_then(|index| state.map.mobs.iter().find(|mob| mob.index == index))
    {
        let name = state
            .mob_templates
            .iter()
            .find(|template| template.id == mob.template_id)
            .map_or_else(|| "Mục tiêu".to_owned(), |template| template.name.clone());
        return (
            name,
            (mob.template_id != 0).then(|| format_number_vi(mob.hp)),
        );
    }
    if let Some(npc) = state
        .target
        .npc_index
        .and_then(|index| state.map.npcs.iter().find(|npc| npc.index == index))
    {
        let name = state
            .npc_templates
            .iter()
            .find(|template| template.id == npc.template_id)
            .map_or_else(|| "NPC".to_owned(), |template| template.name.clone());
        let detail = (npc.template_id == 4)
            .then(|| {
                state
                    .magic_tree
                    .as_ref()
                    .map(|tree| format!("{}/{}", tree.current_peas, tree.max_peas))
            })
            .flatten();
        return (name, detail);
    }
    if let Some(player) = state
        .target
        .player_id
        .and_then(|id| state.remote_players.get(&id))
    {
        return (player.name.clone(), Some(format_number_vi(player.hp)));
    }
    (
        state.player.name.clone(),
        Some(format_number_vi(state.player.power)),
    )
}

fn profile(ui: &UiController, state: &GameState, assets: &mut AssetStore, bounds: Rect) {
    draw_ui_texture(ui, assets, "mainImage/myTexture2dpanel", bounds);
    let sx = bounds.w / 309.0;
    let sy = bounds.h / 82.0;
    let (name, detail) = target_text(state);
    let color = Color::from_rgba(0, 85, 37, 255);
    let max_name_w = 146.0 * sx;
    for (value, top) in [(Some(name), 20.0 * sy), (detail, 46.0 * sy)] {
        if let Some(value) = value {
            let mut value: String = value.chars().take(32).collect();
            let font = ui.legacy_fonts[1]
                .as_ref()
                .map(|(font, _)| font)
                .or(ui.font.as_ref());
            let mut size = (19.0 * sy).clamp(13.0, 19.0);
            while size > 11.0
                && measure_text(&value, font, FONT_RASTER_PX, ui.ui_font_scale(size, true)).width
                    > max_name_w
            {
                size -= 1.0;
            }
            while measure_text(&value, font, FONT_RASTER_PX, ui.ui_font_scale(size, true)).width
                > max_name_w
            {
                value.pop();
            }
            text(ui, &value, vec2(80.0 * sx, top), size, color, true);
        }
    }
    let show_bar_numbers = state.mod_config.mobile_mode;
    for (texture, value, maximum, bar_bounds, is_hp) in [
        (
            "mainImage/myTexture2dHP",
            state.player.hp,
            state.player.max_hp,
            Rect::new(166.0 * sx, 10.0 * sy, 132.0 * sx, 20.0 * sy),
            true,
        ),
        (
            "mainImage/myTexture2dMP",
            state.player.mp,
            state.player.max_mp,
            Rect::new(166.0 * sx, 40.0 * sy, 118.0 * sx, 12.0 * sy),
            false,
        ),
    ] {
        let fraction = if maximum > 0 {
            (value as f64 / maximum as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        if let Some(image) = assets.game_texture(texture).filter(|_| fraction > 0.0) {
            draw_texture_ex(
                &image.texture,
                bar_bounds.x,
                bar_bounds.y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(
                        0.0,
                        0.0,
                        image.texture.width() * fraction,
                        image.texture.height(),
                    )),
                    dest_size: Some(vec2(bar_bounds.w * fraction, bar_bounds.h)),
                    ..Default::default()
                },
            );
        }
        if show_bar_numbers {
            let num_str = if value.unsigned_abs() >= 100_000_000 {
                format_compact_hp(value)
            } else {
                format_number_vi(value)
            };
            let fs = if is_hp { 12.0 } else { 10.5 };
            let text_y = bar_bounds.y + (bar_bounds.h - fs) * 0.5 - 1.0;
            let text_col = if is_hp {
                WHITE
            } else {
                Color::from_rgba(240, 255, 195, 255)
            };
            draw_hud_outlined(
                ui,
                &num_str,
                vec2(bar_bounds.center().x, text_y),
                fs,
                text_col,
                Color::from_rgba(24, 14, 10, 220),
                true,
            );
        }
    }
}

fn skills(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    layout: &HudLayout,
) {
    let mobile = state.mod_config.mobile_mode;
    let (start_idx, end_idx) = if mobile {
        if state.mobile_touch.skill_page % 2 == 0 {
            (0, 5)
        } else {
            (5, SKILL_SHORTCUT_COUNT)
        }
    } else {
        (0, SKILL_SHORTCUT_COUNT)
    };
    for index in start_idx..end_idx {
        let bounds = layout.slots[index];
        let skill_index = state.player.skill_shortcut(index);
        let selected = skill_index == Some(state.player.selected_skill);
        draw_ui_texture(
            ui,
            assets,
            if selected {
                "mainImage/myTexture2dskill2"
            } else {
                "mainImage/myTexture2dskill"
            },
            bounds,
        );
        if mobile && selected {
            draw_rectangle_lines(
                bounds.x - 1.0,
                bounds.y - 1.0,
                bounds.w + 2.0,
                bounds.h + 2.0,
                2.0,
                Color::from_rgba(255, 214, 62, 245),
            );
        }
        if let Some(skill) = skill_index.and_then(|index| state.player.skills.get(index)) {
            let inset = if mobile { 5.0 } else { 8.0 };
            let icon_sz = (bounds.w - inset * 2.0).max(20.0);
            draw_ui_icon(
                ui,
                assets,
                net,
                skill.icon_id,
                Rect::new(bounds.x + inset, bounds.y + inset, icon_sz, icon_sz),
            );
            let mut on_cooldown = false;
            if let Some(last_used) = skill.last_used {
                let elapsed = last_used.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                if elapsed < skill.cooldown_ms {
                    on_cooldown = true;
                    let rem_ms = skill.cooldown_ms - elapsed;
                    let remaining = 1.0 - elapsed as f32 / skill.cooldown_ms.max(1) as f32;
                    let cd_inset = if mobile { 4.0 } else { 6.0 };
                    let cd_sz = (bounds.w - cd_inset * 2.0).max(16.0);
                    draw_rectangle(
                        bounds.x + cd_inset,
                        bounds.y + cd_inset,
                        cd_sz,
                        cd_sz * remaining,
                        Color::from_rgba(20, 20, 20, 165),
                    );
                    let cd_label = if rem_ms < 1000 {
                        format!("0.{}", (rem_ms / 100).max(1))
                    } else {
                        rem_ms.div_ceil(1000).to_string()
                    };
                    text(
                        ui,
                        &cd_label,
                        vec2(bounds.center().x + 1.0, bounds.y + bounds.h * 0.30 + 1.0),
                        if mobile { 12.5 } else { 14.0 },
                        Color::from_rgba(12, 12, 12, 230),
                        true,
                    );
                    text(
                        ui,
                        &cd_label,
                        vec2(bounds.center().x, bounds.y + bounds.h * 0.30),
                        if mobile { 12.5 } else { 14.0 },
                        WHITE,
                        true,
                    );
                }
            }
            if !on_cooldown && skill.mana_use > 0 {
                let (_, mana_cost) = crate::gameplay::skill_mana_type_and_cost(state, skill);
                if mana_cost > 0 && state.player.mp < mana_cost {
                    let cd_inset = if mobile { 4.0 } else { 6.0 };
                    let cd_sz = (bounds.w - cd_inset * 2.0).max(16.0);
                    draw_rectangle(
                        bounds.x + cd_inset,
                        bounds.y + cd_inset,
                        cd_sz,
                        cd_sz,
                        Color::from_rgba(18, 48, 112, 135),
                    );
                    text(
                        ui,
                        "KI",
                        vec2(bounds.center().x, bounds.y + bounds.h * 0.34),
                        if mobile { 11.5 } else { 13.0 },
                        Color::from_rgba(160, 228, 255, 240),
                        true,
                    );
                }
            }
        }
        if mobile {
            // Compact corner badge inside slot so nothing protrudes above/below the single row
            let num_pos = vec2(bounds.x + 5.0, bounds.y + 2.0);
            text(
                ui,
                SKILL_SHORTCUT_LABELS[index],
                num_pos + vec2(1.0, 1.0),
                11.0,
                Color::from_rgba(45, 22, 6, 235),
                false,
            );
            text(ui, SKILL_SHORTCUT_LABELS[index], num_pos, 11.0, WHITE, false);
        } else {
            let top = if index < 5 {
                bounds.bottom() + 4.0
            } else {
                bounds.y - 20.0
            };
            text(
                ui,
                SKILL_SHORTCUT_LABELS[index],
                vec2(bounds.center().x, top + 1.0),
                19.0,
                Color::from_rgba(70, 45, 25, 255),
                true,
            );
            text(
                ui,
                SKILL_SHORTCUT_LABELS[index],
                vec2(bounds.center().x, top),
                19.0,
                WHITE,
                true,
            );
        }
        let activated = if mobile {
            let (_, tapped) = crate::mobile_touch::non_analog_tap_in_rect(ui, state, bounds, false);
            if tapped {
                ui.capture_all_pointer();
            }
            tapped
        } else {
            ui.capture_pointer(bounds) && is_mouse_button_pressed(MouseButton::Left)
        };
        if activated {
            select_skill_shortcut(state, net, index);
        }
    }
    if mobile {
        if let Some(page_btn) = layout.mobile_skill_page_btn {
            let hovered = ui.capture_pointer(page_btn);
            let page_label = if state.mobile_touch.skill_page % 2 == 0 {
                "6-0"
            } else {
                "1-5"
            };
            crate::mobile_touch::draw_nro_orange_button(
                ui,
                page_btn,
                page_label,
                11.5,
                hovered && is_mouse_button_down(MouseButton::Left),
            );
            if hovered && is_mouse_button_released(MouseButton::Left) {
                state.mobile_touch.skill_page = (state.mobile_touch.skill_page + 1) % 2;
            }
        }
    }
}

pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let layout = HudLayout::new(ui.view, state.mod_config.mobile_mode);
    let show_combat_hud = state.active_panel == ActivePanel::None;
    // Low-HP pulsing red screen vignette when player HP < 20% and alive
    if !state.player.dead
        && !state.mod_config.reduce_effects
        && state.player.max_hp > 0
        && (i128::from(state.player.hp.max(0)) * 100) / i128::from(state.player.max_hp) < 20
    {
        let pulse = 0.55 + 0.45 * ((state.tick as f32 * 0.14).sin().abs());
        let alpha = 0.34 * pulse;
        let edge = 18.0;
        let tint = Color::new(0.88, 0.08, 0.08, alpha);
        let screen = ui.full_screen_rect();
        draw_rectangle(screen.x, screen.y, screen.w, edge, tint);
        draw_rectangle(screen.x, screen.bottom() - edge, screen.w, edge, tint);
        draw_rectangle(screen.x, screen.y + edge, edge, screen.h - edge * 2.0, tint);
        draw_rectangle(
            screen.right() - edge,
            screen.y + edge,
            edge,
            screen.h - edge * 2.0,
            tint,
        );
    }
    let mobile_rects = state
        .mod_config
        .mobile_mode
        .then(|| crate::mobile_touch::mobile_hud_rects(ui.view.width, ui.view.height));
    if show_combat_hud {
        profile(ui, state, assets, layout.profile);
        let profile_tapped = if state.mod_config.mobile_mode {
            let (_, tapped) =
                crate::mobile_touch::non_analog_tap_in_rect(ui, state, layout.profile, false);
            if tapped {
                ui.capture_all_pointer();
            }
            tapped
        } else {
            ui.capture_pointer(layout.profile) && is_mouse_button_pressed(MouseButton::Left)
        };
        if profile_tapped {
            toggle_panel(state, net, ActivePanel::Inventory);
        }
        if state.mod_config.mobile_mode {
            // Crisp FPS & Ping line directly underneath the KI bar (matching reference mobile HUD)
            let ping_text = match net.ping_ms() {
                Some(ms) => format!("{ms} ms"),
                None => "-- ms".to_owned(),
            };
            let fps_line = format!("FPS: {:.0} - {ping_text}", ui.fps_value);
            draw_hud_outlined(
                ui,
                &fps_line,
                vec2(142.0, 56.0),
                11.5,
                Color::from_rgba(240, 62, 36, 255),
                Color::from_rgba(24, 10, 6, 200),
                false,
            );
        } else {
            draw_ui_texture(
                ui,
                assets,
                "mainImage/12+",
                Rect::new(320.0, 12.0, 32.0, 32.0),
            );
        }
    }
    if show_combat_hud && !state.mod_config.mobile_mode {
        let notice_x = 358.0;
        for (line, caption) in [
            "Chơi quá 180 phút một ngày",
            "sẽ ảnh hưởng xấu đến sức khỏe.",
        ]
        .into_iter()
        .enumerate()
        {
            let y = 9.0 + line as f32 * 20.0;
            text(
                ui,
                caption,
                vec2(notice_x + 1.0, y + 1.0),
                16.0,
                Color::from_rgba(16, 20, 28, 175),
                false,
            );
            text(
                ui,
                caption,
                vec2(notice_x, y),
                16.0,
                Color::from_rgba(255, 255, 255, 230),
                false,
            );
        }
    }
    let mut mobile_left_y = 76.0_f32;
    if show_combat_hud {
        if state.mod_config.mobile_mode {
            // Classic NRO orange left-edge triangle button tucked below Profile so players
            // can open Inventory / 8-tab Menu with one thumb tap from the left edge.
            let menu_visual = Rect::new(2.0, 78.0, 52.0, 76.0);
            if !draw_ui_texture(ui, assets, "mainImage/myTexture2dmenu", menu_visual) {
                let m = menu_visual;
                let mid_y = m.center().y;
                draw_triangle(
                    vec2(m.x, m.y),
                    vec2(m.right(), mid_y),
                    vec2(m.x, m.bottom()),
                    Color::from_rgba(52, 60, 56, 225),
                );
                draw_triangle(
                    vec2(m.x + 2.0, m.y + 8.0),
                    vec2(m.right() - 5.0, mid_y),
                    vec2(m.x + 2.0, m.bottom() - 8.0),
                    Color::from_rgba(242, 102, 16, 255),
                );
                draw_triangle(
                    vec2(m.x + 2.0, m.y + 12.0),
                    vec2(m.right() - 9.0, mid_y),
                    vec2(m.x + 2.0, mid_y),
                    Color::from_rgba(255, 168, 64, 255),
                );
                draw_triangle_lines(
                    vec2(m.x + 2.0, m.y + 8.0),
                    vec2(m.right() - 5.0, mid_y),
                    vec2(m.x + 2.0, m.bottom() - 8.0),
                    2.0,
                    Color::from_rgba(45, 18, 5, 255),
                );
            }
            if ui.is_input_enabled()
                && crate::mobile_touch::non_analog_tap_in_rect(ui, state, layout.menu, false).1
            {
                ui.capture_all_pointer();
                toggle_panel(state, net, ActivePanel::Inventory);
            }

            // Left info stack sits to the right of the menu hitbox:
            // 1) Active buff icons (item_times) -> 2) text_times -> 3) Map: ... -> 4) Time: ...
            let left_col_x = layout.menu.right() + 4.0;
            let mut info_y = 74.0_f32;
            if !state.item_times.is_empty() {
                for (idx, entry) in state.item_times.iter().enumerate() {
                    let cx = left_col_x + 17.0 + idx as f32 * 44.0;
                    let cy = info_y + 17.0;
                    draw_ui_icon(
                        ui,
                        assets,
                        net,
                        entry.icon_id,
                        Rect::new(cx - 17.0, cy - 17.0, 34.0, 34.0),
                    );
                    let label = entry.label();
                    draw_hud_outlined(
                        ui,
                        &label,
                        vec2(cx, cy + 18.0),
                        12.0,
                        Color::from_rgba(255, 224, 92, 255),
                        Color::from_rgba(32, 16, 4, 235),
                        true,
                    );
                }
                info_y += 54.0;
            }
            let max_left_y = mobile_rects
                .map_or(ui.view.height - 210.0, |r| r.map_buttons[0].y - 10.0);
            for entry in &state.text_times {
                if info_y + 16.0 > max_left_y {
                    break;
                }
                let rem = entry.remaining_secs();
                let caption: std::borrow::Cow<'_, str> = if rem < 0 {
                    std::borrow::Cow::Borrowed(&entry.text)
                } else {
                    std::borrow::Cow::Owned(format!(
                        "{} {:02}:{:02}",
                        entry.text,
                        rem / 60,
                        rem % 60
                    ))
                };
                draw_hud_outlined(
                    ui,
                    &caption,
                    vec2(left_col_x, info_y),
                    13.0,
                    WHITE,
                    Color::from_rgba(18, 12, 8, 225),
                    false,
                );
                info_y += 18.0;
            }
            // Map info line: `Map: Vách núi Kakarot [44-0-355-432]` (tapping opens ZoneList)
            if info_y + 16.0 <= max_left_y {
                let map_line = format!(
                    "Map: {} [{}-{}-{}-{}]",
                    state.map.map_name,
                    state.map.map_id,
                    state.map.zone_id,
                    state.player.x,
                    state.player.y
                );
                draw_hud_outlined(
                    ui,
                    &map_line,
                    vec2(left_col_x, info_y),
                    13.0,
                    WHITE,
                    Color::from_rgba(18, 12, 8, 230),
                    false,
                );
                let map_hit = Rect::new(left_col_x, info_y - 2.0, 260.0, 18.0);
                let (_, map_tapped) =
                    crate::mobile_touch::non_analog_tap_in_rect(ui, state, map_hit, true);
                if map_tapped {
                    ui.capture_all_pointer();
                    toggle_panel(state, net, ActivePanel::ZoneList);
                }
                info_y += 18.0;
            }
            // Live real-time clock line: `Time: 09:23:38 11/12/2026`
            if info_y + 16.0 <= max_left_y {
                let time_line = format!("Time: {}", format_vn_clock_now());
                draw_hud_outlined(
                    ui,
                    &time_line,
                    vec2(left_col_x, info_y),
                    13.0,
                    WHITE,
                    Color::from_rgba(18, 12, 8, 230),
                    false,
                );
                info_y += 18.0;
            }
            mobile_left_y = info_y + 2.0;
        } else {
            // Ảnh 5: Classic C# orange left-edge triangle button to open Inventory (`Hành trang`).
            let menu_visual = Rect::new(layout.menu.x, 108.0, 34.0, 72.0);
            if !draw_ui_texture(ui, assets, "mainImage/myTexture2dmenu", menu_visual) {
                // Pixel-faithful fallback matching `myTexture2dmenu.png` dark gray rounded bezel + glossy orange triangle
                let m = menu_visual;
                let mid_y = m.center().y;
                draw_triangle(
                    vec2(m.x, m.y),
                    vec2(m.right(), mid_y),
                    vec2(m.x, m.bottom()),
                    Color::from_rgba(52, 60, 56, 225),
                );
                draw_triangle(
                    vec2(m.x + 2.0, m.y + 9.0),
                    vec2(m.right() - 6.0, mid_y),
                    vec2(m.x + 2.0, m.bottom() - 9.0),
                    Color::from_rgba(242, 102, 16, 255),
                );
                draw_triangle(
                    vec2(m.x + 2.0, m.y + 13.0),
                    vec2(m.right() - 10.0, mid_y),
                    vec2(m.x + 2.0, mid_y),
                    Color::from_rgba(255, 168, 64, 255),
                );
                draw_triangle_lines(
                    vec2(m.x + 2.0, m.y + 9.0),
                    vec2(m.right() - 6.0, mid_y),
                    vec2(m.x + 2.0, m.bottom() - 9.0),
                    2.0,
                    Color::from_rgba(45, 18, 5, 255),
                );
            }
            if ui.capture_pointer(layout.menu) && is_mouse_button_pressed(MouseButton::Left) {
                toggle_panel(state, net, ActivePanel::Inventory);
            }
            // C# GameScr.cs:5927-5934 & ItemTime.cs:135-145 — active item timers next to menu arrow
            for (idx, entry) in state.item_times.iter().enumerate() {
                let cx = menu_visual.right() + 28.0 + idx as f32 * 48.0;
                let cy = 112.0;
                draw_ui_icon(
                    ui,
                    assets,
                    net,
                    entry.icon_id,
                    Rect::new(cx - 21.0, cy - 21.0, 42.0, 42.0),
                );
                let label = entry.label();
                text(
                    ui,
                    &label,
                    vec2(cx + 1.0, cy + 25.0),
                    16.0,
                    Color::from_rgba(45, 25, 10, 240),
                    true,
                );
                text(ui, &label, vec2(cx, cy + 24.0), 16.0, WHITE, true);
            }
            let text_base_y = if state.item_times.is_empty() {
                96.0
            } else {
                164.0
            };
            for (idx, entry) in state.text_times.iter().enumerate() {
                let rem = entry.remaining_secs();
                let caption: std::borrow::Cow<'_, str> = if rem < 0 {
                    std::borrow::Cow::Borrowed(&entry.text)
                } else {
                    std::borrow::Cow::Owned(format!(
                        "{} {:02}:{:02}",
                        entry.text,
                        rem / 60,
                        rem % 60
                    ))
                };
                let y = text_base_y + idx as f32 * 20.0;
                text(
                    ui,
                    &caption,
                    vec2(37.0, y + 1.0),
                    14.0,
                    Color::from_rgba(30, 20, 10, 230),
                    false,
                );
                text(ui, &caption, vec2(36.0, y), 14.0, WHITE, false);
            }
        }
    }
    // C# VuDang.cs:635-659 — Active Mod status lines on left HUD (only when no modal panel is open,
    // positioned below item/text timers and bounded above the PC skill bar so nothing overlaps).
    let timers_bottom = if state.item_times.is_empty() {
        96.0
    } else {
        164.0
    } + state.text_times.len() as f32 * 20.0
        + 6.0;
    let mut mod_status_y = (ui.view.height / 3.0 + 20.0).max(timers_bottom);
    let skill_row_top = ui.view.height - 82.0 - 64.0 - 24.0;
    let xmap_label = state
        .mod_config
        .xmap_target
        .map(|id| format!("Xmap -> {} ({id})", crate::xmap::map_name_for_id(state, id)));
    let tan_sat_label = if state.mod_config.dich_chuyen_pem {
        "Tàn sát quái (Dịch chuyển): ON"
    } else if state.mod_config.pick_mob.vuot_dia_hinh {
        "Tàn sát quái (Đi bộ - VĐH): ON"
    } else {
        "Tàn sát quái (Đi bộ): ON"
    };
    if state.mod_config.mobile_mode {
        // Position compact active Mod/Xmap/Farm strip dynamically BELOW Map/Time and strictly
        // ABOVE the [J][K][L] row so nothing ever overlaps buffs or map-switch buttons.
        let max_pill_y = mobile_rects
            .map_or(ui.view.height - 220.0, |r| r.map_buttons[0].y - 26.0);
        let mut active_tags: Vec<String> = Vec::new();
        if let Some(label) = &xmap_label {
            active_tags.push(label.clone());
        }
        if state.mod_config.auto_attack {
            active_tags.push("Tàn sát".to_owned());
        } else if state.mod_config.auto_ak {
            active_tags.push("Tự đánh".to_owned());
        }
        if state.mod_config.lock_position {
            active_tags.push("Khóa vị trí".to_owned());
        }
        if state.mod_config.auto_goback {
            active_tags.push("Goback".to_owned());
        }
        if state.mod_config.auto_empty_zone {
            active_tags.push("Khu vắng".to_owned());
        }
        if !state.mod_config.auto_timed_uses.is_empty() {
            active_tags.push(format!("Auto SD ({})", state.mod_config.auto_timed_uses.len()));
        }
        if !state.mod_config.auto_open_items.is_empty() {
            active_tags.push(format!("Auto Mở ({})", state.mod_config.auto_open_items.len()));
        }
        if state.mod_config.auto_discard_non_skh {
            active_tags.push(if state.mod_config.auto_discard_god_items {
                "Vứt đồ+TL".to_owned()
            } else {
                "Vứt đồ".to_owned()
            });
        }
        let mut pill_y = mobile_left_y;
        if show_combat_hud && !active_tags.is_empty() && pill_y <= max_pill_y {
            let summary = active_tags.join(" • ");
            let pill_w = (summary.chars().count() as f32 * 7.0 + 18.0).clamp(90.0, 260.0);
            let pill = Rect::new(42.0, pill_y, pill_w, 21.0);
            draw_rectangle(
                pill.x,
                pill.y,
                pill.w,
                pill.h,
                Color::from_rgba(74, 34, 10, 205),
            );
            draw_rectangle_lines(
                pill.x,
                pill.y,
                pill.w,
                pill.h,
                1.2,
                Color::from_rgba(255, 206, 102, 225),
            );
            text(
                ui,
                &summary,
                vec2(pill.x + 8.0, pill.y + 3.0),
                12.0,
                Color::from_rgba(255, 238, 170, 255),
                false,
            );
            pill_y += 24.0;
        }
        if show_combat_hud
            && state.mod_config.show_farm_hud
            && state.farm_stats.mobs_killed > 0
            && pill_y <= max_pill_y
        {
            let farm_line = format!(
                "Farm: {} | +{}/h TNSM",
                state.farm_stats.mobs_killed,
                format_compact_vi(state.farm_stats.power_per_hour()),
            );
            let fw = (farm_line.chars().count() as f32 * 6.8 + 16.0).clamp(110.0, 230.0);
            draw_rectangle(42.0, pill_y, fw, 20.0, Color::from_rgba(74, 34, 10, 195));
            draw_rectangle_lines(
                42.0,
                pill_y,
                fw,
                20.0,
                1.0,
                Color::from_rgba(255, 206, 102, 205),
            );
            text(
                ui,
                &farm_line,
                vec2(48.0, pill_y + 2.0),
                11.5,
                Color::from_rgba(255, 234, 150, 255),
                false,
            );
        }
    } else if show_combat_hud {
        let auto_sd_label = format!("Auto Sử Dụng ({}): ON", state.mod_config.auto_timed_uses.len());
        let auto_open_label = format!("Auto Mở ({}): ON", state.mod_config.auto_open_items.len());
        let discard_label = if state.mod_config.auto_discard_god_items {
            "Vứt đồ không KH (+Thần Linh): ON"
        } else {
            "Vứt đồ không KH: ON"
        };
        let active_lines: Vec<(&str, Color)> = [
            (state.mod_config.auto_ak, "Tự Động Đánh: ON"),
            (state.mod_config.auto_attack, tan_sat_label),
            (state.mod_config.auto_skill_rotation, "Auto Xoay Chiêu: ON"),
            (state.mod_config.auto_pick, "Auto Nhặt: ON"),
            (
                state.mod_config.auto_revive || state.mod_config.auto_revive_mode > 0,
                "Auto Hồi Sinh: ON",
            ),
            (state.mod_config.auto_dodge_boss, "Auto Né Boss: ON"),
            (state.mod_config.cross_terrain, "Xuyên tường: ON"),
            (state.mod_config.lock_position, "Khóa vị trí: ON"),
            (state.mod_config.auto_goback, "Auto Goback 24/24: ON"),
            (state.mod_config.auto_empty_zone, "Auto Đổi Khu Vắng: ON"),
            (state.mod_config.show_boss_line, "Kẻ đường Boss: ON"),
            (!state.mod_config.auto_timed_uses.is_empty(), auto_sd_label.as_str()),
            (!state.mod_config.auto_open_items.is_empty(), auto_open_label.as_str()),
            (state.mod_config.auto_discard_non_skh, discard_label),
        ]
        .into_iter()
        .filter(|(enabled, _)| *enabled)
        .map(|(_, label)| (label, Color::from_rgba(255, 240, 120, 255)))
        .collect();
        let farm_reserve = if state.mod_config.show_farm_hud {
            28.0
        } else {
            0.0
        };
        let xmap_reserve = if xmap_label.is_some() { 22.0 } else { 0.0 };
        let max_lines_bottom = (skill_row_top - farm_reserve - xmap_reserve).max(mod_status_y);
        let max_visible = ((max_lines_bottom - mod_status_y) / 20.0).floor().max(0.0) as usize;
        let overflow = active_lines.len().saturating_sub(max_visible);
        let draw_count = if overflow > 0 {
            max_visible.saturating_sub(1)
        } else {
            active_lines.len()
        };
        for &(label, color) in active_lines.iter().take(draw_count) {
            text(
                ui,
                label,
                vec2(41.0, mod_status_y + 1.0),
                14.0,
                Color::from_rgba(20, 20, 20, 210),
                false,
            );
            text(ui, label, vec2(40.0, mod_status_y), 14.0, color, false);
            mod_status_y += 20.0;
        }
        if overflow > 0 {
            let more = format!("+{} tính năng mod đang bật (F6)", overflow + 1);
            text(
                ui,
                &more,
                vec2(41.0, mod_status_y + 1.0),
                13.5,
                Color::from_rgba(20, 20, 20, 210),
                false,
            );
            text(
                ui,
                &more,
                vec2(40.0, mod_status_y),
                13.5,
                Color::from_rgba(255, 224, 140, 240),
                false,
            );
            mod_status_y += 20.0;
        }
        if let Some(label) = &xmap_label {
            text(
                ui,
                label,
                vec2(41.0, mod_status_y + 1.0),
                14.0,
                Color::from_rgba(20, 20, 20, 210),
                false,
            );
            text(
                ui,
                label,
                vec2(40.0, mod_status_y),
                14.0,
                Color::from_rgba(120, 255, 190, 255),
                false,
            );
            mod_status_y += 20.0;
        }
        // Compact Farm Session Mini-HUD below active mod lines (PC)
        if state.mod_config.show_farm_hud && mod_status_y + 22.0 <= skill_row_top {
            let farm_line = format!(
                "Farm: {} quái | +{}/h TNSM | +{}/h Vàng",
                state.farm_stats.mobs_killed,
                format_compact_vi(state.farm_stats.power_per_hour()),
                format_compact_vi(state.farm_stats.gold_per_hour()),
            );
            draw_rectangle(
                36.0,
                mod_status_y - 2.0,
                304.0,
                22.0,
                Color::from_rgba(14, 28, 22, 185),
            );
            draw_rectangle_lines(
                36.0,
                mod_status_y - 2.0,
                304.0,
                22.0,
                1.0,
                Color::from_rgba(80, 195, 130, 165),
            );
            text(
                ui,
                &farm_line,
                vec2(42.0, mod_status_y + 1.0),
                13.0,
                Color::from_rgba(155, 255, 185, 255),
                false,
            );
        }
    }
    // Top-right HUD:
    // - Mobile: sleek round orange Chat button in the far top-right corner (Map/Coords live on the left,
    //   Mod/Zone/Xmap live in the circular shortcuts — matching the reference mobile layout).
    // - PC: classic brown Map + teal X-Y Coords bar + Chat + MOD button.
    let right_bar_w = 248.0_f32.min((ui.view.width * 0.34).max(180.0));
    let mobile_chat_rect = Rect::new(ui.view.width - 58.0, 6.0, 50.0, 50.0);
    if show_combat_hud {
        if state.mod_config.mobile_mode {
            let chat = mobile_chat_rect;
            let (chat_pressed, chat_tapped) =
                crate::mobile_touch::non_analog_tap_in_rect(ui, state, chat, true);
            if chat_pressed || chat_tapped {
                ui.capture_all_pointer();
            }
            let drew_chat = draw_ui_texture(
                ui,
                assets,
                if chat_pressed {
                    "mainImage/myTexture2dchat2"
                } else {
                    "mainImage/myTexture2dchat"
                },
                chat,
            );
            if !drew_chat {
                let c = chat.center();
                let r = chat.w * 0.5;
                draw_circle(c.x, c.y + 1.5, r, Color::from_rgba(32, 14, 4, 115));
                draw_circle(c.x, c.y, r, Color::from_rgba(72, 28, 6, 245));
                draw_circle(
                    c.x,
                    c.y,
                    r - 2.0,
                    if chat_pressed {
                        Color::from_rgba(255, 148, 32, 255)
                    } else {
                        Color::from_rgba(232, 98, 18, 245)
                    },
                );
                draw_circle(
                    c.x,
                    c.y - r * 0.16,
                    (r - 2.0) * 0.72,
                    Color::from_rgba(255, 188, 88, 120),
                );
                draw_rectangle(c.x - 11.0, c.y - 9.0, 22.0, 14.0, WHITE);
                draw_triangle(
                    vec2(c.x - 5.0, c.y + 5.0),
                    vec2(c.x + 2.0, c.y + 5.0),
                    vec2(c.x - 7.0, c.y + 11.0),
                    WHITE,
                );
                text(
                    ui,
                    "R",
                    vec2(c.x, c.y - 8.0),
                    11.0,
                    Color::from_rgba(216, 86, 12, 255),
                    true,
                );
            }
            if chat_tapped {
                if state.chat_input_open {
                    state.close_chat();
                } else {
                    state.open_chat(crate::state::ChatChannel::Zone);
                }
            }
        } else {
            let bar_x = ui.view.width - right_bar_w;
            let map_bar = Rect::new(bar_x, 0.0, right_bar_w, 26.0);
            draw_rectangle(
                map_bar.x,
                map_bar.y,
                map_bar.w,
                map_bar.h,
                Color::from_rgba(116, 86, 48, 232),
            );
            draw_line(
                map_bar.x,
                map_bar.y,
                map_bar.x,
                map_bar.bottom(),
                1.5,
                Color::from_rgba(54, 34, 14, 255),
            );
            draw_line(
                map_bar.x,
                map_bar.bottom(),
                map_bar.right(),
                map_bar.bottom(),
                1.5,
                Color::from_rgba(54, 34, 14, 255),
            );
            let raw_map_caption = format!(
                "{} ({} - {})",
                state.map.map_name, state.map.map_id, state.map.zone_id
            );
            // Generous hit area for `(i)` so tapping it doesn't accidentally open ZoneList.
            let info_hit = Rect::new(map_bar.right() - 34.0, map_bar.y, 34.0, map_bar.h);
            let map_text_max_w = (info_hit.x - map_bar.x - 10.0).max(60.0);
            let map_caption = {
                let font = ui.legacy_fonts[1]
                    .as_ref()
                    .map(|(font, _)| font)
                    .or(ui.font.as_ref());
                let scale = ui.ui_font_scale(14.5, true);
                if measure_text(&raw_map_caption, font, FONT_RASTER_PX, scale).width
                    <= map_text_max_w
                {
                    raw_map_caption
                } else {
                    let mut trimmed = raw_map_caption;
                    while !trimmed.is_empty()
                        && measure_text(&format!("{trimmed}…"), font, FONT_RASTER_PX, scale).width
                            > map_text_max_w
                    {
                        trimmed.pop();
                    }
                    format!("{trimmed}…")
                }
            };
            let map_center_x = map_bar.x + (info_hit.x - map_bar.x) * 0.5;
            text(
                ui,
                &map_caption,
                vec2(map_center_x + 1.0, 5.0),
                14.5,
                Color::from_rgba(32, 18, 6, 220),
                true,
            );
            text(
                ui,
                &map_caption,
                vec2(map_center_x, 4.0),
                14.5,
                Color::from_rgba(255, 236, 92, 255),
                true,
            );
            // `(i)` info toggle icon on right edge of map header (toggles right-side Boss + Zone list)
            let info_center = info_hit.center();
            let info_hovered = ui.capture_pointer(info_hit);
            draw_circle(
                info_center.x,
                info_center.y,
                9.5,
                if info_hovered {
                    Color::from_rgba(255, 255, 255, 78)
                } else {
                    Color::from_rgba(0, 0, 0, 96)
                },
            );
            draw_circle_lines(info_center.x, info_center.y, 9.5, 1.5, WHITE);
            text(
                ui,
                "i",
                vec2(info_center.x, info_center.y - 7.5),
                13.0,
                WHITE,
                true,
            );
            let zone_hit = Rect::new(map_bar.x, map_bar.y, info_hit.x - map_bar.x, map_bar.h);
            if info_hovered && is_mouse_button_released(MouseButton::Left) {
                let next_visible =
                    !(state.mod_config.show_boss_notify || state.mod_config.show_zone_chars);
                state.mod_config.show_boss_notify = next_visible;
                state.mod_config.show_zone_chars = next_visible;
            } else if ui.capture_pointer(zone_hit) && is_mouse_button_released(MouseButton::Left) {
                toggle_panel(state, net, ActivePanel::ZoneList);
            }

            // Row 2: High-contrast dark-teal X-Y coordinate bar
            let xy_bar = Rect::new(bar_x, 26.0, right_bar_w, 22.0);
            draw_rectangle(
                xy_bar.x,
                xy_bar.y,
                xy_bar.w,
                xy_bar.h,
                Color::from_rgba(28, 72, 68, 188),
            );
            let xy_caption = format!("X-Y: {}-{}", state.player.x, state.player.y);
            text(
                ui,
                &xy_caption,
                vec2(xy_bar.center().x + 1.0, xy_bar.y + 4.0),
                13.5,
                Color::from_rgba(18, 36, 30, 220),
                true,
            );
            text(
                ui,
                &xy_caption,
                vec2(xy_bar.center().x, xy_bar.y + 3.0),
                13.5,
                Color::from_rgba(255, 240, 96, 255),
                true,
            );

            // Orange round Chat icon directly below the X-Y bar on the right edge
            let chat = Rect::new(ui.view.width - 54.0, 52.0, 46.0, 46.0);
            let chat_hovered = ui.capture_pointer(chat);
            let chat_pressed = chat_hovered && is_mouse_button_down(MouseButton::Left);
            let pc_tex = if chat_pressed { "pc/chat2" } else { "pc/chat" };
            let drew_chat = draw_ui_texture(ui, assets, pc_tex, chat)
                || draw_ui_texture(
                    ui,
                    assets,
                    if chat_pressed {
                        "mainImage/myTexture2dchat2"
                    } else {
                        "mainImage/myTexture2dchat"
                    },
                    chat,
                );
            if !drew_chat {
                let c = chat.center();
                draw_circle(c.x, c.y, 22.0, Color::from_rgba(120, 34, 8, 255));
                draw_circle(
                    c.x,
                    c.y,
                    20.0,
                    if chat_hovered {
                        Color::from_rgba(250, 122, 34, 255)
                    } else {
                        Color::from_rgba(228, 86, 24, 255)
                    },
                );
                draw_rectangle(c.x - 10.0, c.y - 8.0, 20.0, 13.0, WHITE);
                draw_triangle(
                    vec2(c.x - 4.0, c.y + 5.0),
                    vec2(c.x + 2.0, c.y + 5.0),
                    vec2(c.x - 6.0, c.y + 10.0),
                    WHITE,
                );
            }
            if chat_hovered && is_mouse_button_released(MouseButton::Left) {
                if state.chat_input_open {
                    state.close_chat();
                } else {
                    state.open_chat(crate::state::ChatChannel::Zone);
                }
            } else if chat_hovered && is_mouse_button_released(MouseButton::Right) {
                toggle_panel(state, net, ActivePanel::WorldChat);
            }

            // Quick-access "MOD" button right next to the Chat icon — glossy NRO orange-gold style
            let mod_btn = Rect::new(chat.x - 52.0, chat.y + 4.0, 44.0, 38.0);
            let mod_hovered = ui.capture_pointer(mod_btn);
            let any_auto = state.mod_config.any_auto_active() || state.auto_stat.is_some();
            crate::mobile_touch::draw_nro_orange_button(
                ui,
                mod_btn,
                "MOD",
                13.0,
                mod_hovered && is_mouse_button_down(MouseButton::Left),
            );
            if any_auto {
                draw_circle(
                    mod_btn.right() - 6.0,
                    mod_btn.y + 6.0,
                    3.5,
                    Color::from_rgba(80, 255, 130, 255),
                );
                draw_circle_lines(
                    mod_btn.right() - 6.0,
                    mod_btn.y + 6.0,
                    3.5,
                    1.0,
                    Color::from_rgba(24, 68, 24, 255),
                );
            }
            if mod_hovered && is_mouse_button_released(MouseButton::Left) {
                toggle_panel(state, net, ActivePanel::ModSettings);
            } else if mod_hovered && is_mouse_button_released(MouseButton::Right) {
                toggle_panel(state, net, ActivePanel::Xmap);
            }
        }
    }
    if show_combat_hud && !state.player.dead {
        let porata = layout.porata;
        let usable = ui.is_input_enabled() && crate::input::can_use_porata(state);
        let (pressed, tapped) = if usable {
            crate::mobile_touch::non_analog_tap_in_rect(
                ui,
                state,
                porata,
                !state.mod_config.mobile_mode,
            )
        } else {
            (false, false)
        };
        crate::mobile_touch::draw_orange_circle_button(ui, porata, "", 13.0, false, pressed);
        draw_ui_icon(
            ui,
            assets,
            net,
            crate::input::porata_icon_id(state),
            Rect::new(
                porata.x + 5.0,
                porata.y + 5.0,
                porata.w - 10.0,
                porata.h - 10.0,
            ),
        );
        if state.mod_config.mobile_mode && (!usable || !crate::input::has_porata(state)) {
            draw_circle(
                porata.center().x,
                porata.center().y,
                porata.w * 0.48,
                Color::from_rgba(34, 28, 21, 145),
            );
        }
        if state.mod_config.mobile_mode && pressed {
            let label = if crate::input::has_porata(state) {
                "Bông tai Porata"
            } else {
                "Thiếu bông tai"
            };
            draw_hud_outlined(
                ui,
                label,
                vec2(porata.center().x - 45.0, porata.y - 19.0),
                12.0,
                WHITE,
                Color::from_rgba(36, 17, 7, 220),
                true,
            );
        }
        if tapped {
            crate::input::use_porata(state, net);
        }

        let beans = layout.beans;
        let back_w = (beans.w * 0.55).round();
        let back_h = (beans.h * 0.50).round();
        draw_rectangle(
            beans.center().x - back_w * 0.5,
            beans.center().y - back_h * 0.5,
            back_w,
            back_h,
            WHITE,
        );
        let pressed = if state.mod_config.mobile_mode {
            let (held, _) = crate::mobile_touch::non_analog_tap_in_rect(
                ui,
                state,
                mobile_rects.map_or(beans, |r| r.beans_hit),
                false,
            );
            held
        } else {
            ui.capture_pointer(beans) && is_mouse_button_down(MouseButton::Left)
        };
        draw_ui_texture(
            ui,
            assets,
            if pressed {
                "mainImage/myTexture2dPea1"
            } else {
                "mainImage/myTexture2dPea0"
            },
            beans,
        );
        text(
            ui,
            &crate::gameplay::senzu_bean_count(state).to_string(),
            vec2(beans.center().x, beans.y + beans.h * 0.35),
            (beans.w * 0.24).clamp(13.0, 18.0),
            Color::from_rgba(255, 70, 70, 255),
            true,
        );
        if (!state.mod_config.mobile_mode || touches().is_empty())
            && ui.capture_pointer(beans)
            && is_mouse_button_pressed(MouseButton::Left)
        {
            use_senzu_bean(state, net);
        }
    }
    if !state.player.dead {
        state.dead_menu_open = false;
    } else if show_combat_hud {
        draw_dead_revive_ui(ui, state, assets, net);
    }
    if let Some(bar) = &state.event_bar {
        let w = 180.0;
        let x = (ui.view.width - w) * 0.5;
        let y = 12.0;
        let ratio = (f32::from(bar.current) / f32::from(bar.maximum.max(1))).clamp(0.0, 1.0);
        draw_rectangle(x, y, w, 20.0, Color::from_rgba(0, 0, 0, 165));
        draw_rectangle(x + 2.0, y + 2.0, (w - 4.0) * ratio, 16.0, ORANGE);
        text(
            ui,
            &format!("{}: {}/{}", bar.label, bar.current, bar.maximum),
            vec2(x + w * 0.5, y + 2.0),
            13.0,
            WHITE,
            true,
        );
    }
    let now = crate::clock::Instant::now();
    draw_info_guide(ui, state, assets, net);
    if !net.is_connected() && state.server_host != "offline" && state.modal_notice.is_none() {
        let w = 320.0;
        let h = 112.0;
        let modal = Rect::new((ui.view.width - w) * 0.5, (ui.view.height - h) * 0.5, w, h);
        ui.capture_pointer(modal);
        draw_rectangle(
            modal.x,
            modal.y,
            modal.w,
            modal.h,
            Color::from_rgba(24, 24, 24, 235),
        );
        draw_rectangle_lines(modal.x, modal.y, modal.w, modal.h, 2.0, YELLOW);
        text(
            ui,
            "Mất kết nối máy chủ",
            vec2(modal.center().x, modal.y + 18.0),
            16.0,
            YELLOW,
            true,
        );
        let btn = Rect::new(modal.center().x - 86.0, modal.y + 56.0, 172.0, 34.0);
        if ui.button(
            btn,
            "Quay lại đăng nhập",
            Color::from_rgba(160, 65, 35, 255),
        ) {
            state.screen = ScreenMode::Login;
            state.active_panel = ActivePanel::None;
            state.map.is_loading = false;
        }
    }
    // 1. Exact C# `GameScr.info2` (`Info.cs:91-208`, `InfoMe.cs:202-312`):
    // Top-right World Chat / Private Chat popup with sender portrait, yellow/green name,
    // wrapped white text, and countdown progress bar.
    let mut boss_list_top = if state.mod_config.mobile_mode {
        66.0_f32
    } else {
        84.0_f32
    };
    let mut mobile_brand_right = mobile_chat_rect.x - 8.0;
    if show_combat_hud && state.mod_config.show_world_chat {
        loop {
            let Some(front) = state.world_chat_queue.front() else {
                state.world_chat_active_started_at = None;
                break;
            };
            let started = *state.world_chat_active_started_at.get_or_insert(now);
            let elapsed = now.duration_since(started).as_secs_f32();
            if elapsed >= front.duration_secs {
                state.world_chat_queue.pop_front();
                state.world_chat_active_started_at =
                    (!state.world_chat_queue.is_empty()).then_some(now);
            } else {
                break;
            }
        }
        if let Some(msg) = state.world_chat_queue.front().cloned() {
            let started = state
                .world_chat_active_started_at
                .unwrap_or(msg.received_at);
            let elapsed = now.duration_since(started).as_secs_f32();
            let remain_ratio = (1.0 - elapsed / msg.duration_secs.max(0.5)).clamp(0.0, 1.0);
            let card_w = if state.mod_config.mobile_mode {
                258.0_f32.min((mobile_chat_rect.x - layout.profile.right() - 16.0).max(150.0))
            } else {
                286.0_f32.min((ui.view.width - 110.0).max(160.0))
            };
            let text_w = (card_w - 60.0).max(80.0);
            let body_scale = ui.ui_font_scale(13.5, true);
            let body_font = ui.legacy_fonts[1]
                .as_ref()
                .map(|(font, _)| font)
                .or(ui.font.as_ref());
            let mut wrapped: Vec<String> = Vec::new();
            let mut current = String::new();
            for word in msg.text.split_whitespace() {
                let candidate = if current.is_empty() {
                    word.to_owned()
                } else {
                    format!("{current} {word}")
                };
                if !current.is_empty()
                    && measure_text(&candidate, body_font, FONT_RASTER_PX, body_scale).width
                        > text_w
                {
                    wrapped.push(std::mem::take(&mut current));
                    current.push_str(word);
                } else {
                    current = candidate;
                }
            }
            if !current.is_empty() {
                wrapped.push(current);
            }
            if wrapped.is_empty() {
                wrapped.push(String::new());
            }
            let max_lines = if state.mod_config.mobile_mode {
                2usize
            } else {
                4usize
            };
            if wrapped.len() > max_lines {
                wrapped.truncate(max_lines);
                if let Some(last) = wrapped.last_mut() {
                    last.push_str("...");
                }
            }
            let card_h = (28.0 + wrapped.len() as f32 * 17.0 + 10.0).max(56.0);
            let card_x = if state.mod_config.mobile_mode {
                (mobile_chat_rect.x - card_w - 8.0).max(layout.profile.right() + 6.0)
            } else {
                (ui.view.width - right_bar_w - card_w - 8.0).max(8.0)
            };
            let card_y = if state.mod_config.mobile_mode { 2.0 } else { 6.0 };
            let card = Rect::new(card_x, card_y, card_w, card_h);
            mobile_brand_right = card.x - 8.0;
            // C# `mSystem.paintPopUp2`: dark translucent card
            draw_rectangle(
                card.x,
                card.y,
                card.w,
                card.h,
                Color::from_rgba(0, 0, 0, 182),
            );
            draw_rectangle_lines(
                card.x,
                card.y,
                card.w,
                card.h,
                1.0,
                Color::from_rgba(90, 90, 90, 140),
            );
            // Sender head portrait (`headICON` if >= 0 else `head_avatars[head]`)
            let icon_id = if msg.head_icon >= 0 {
                Some(msg.head_icon)
            } else {
                state.head_avatars.get(&msg.head).copied()
            };
            let portrait_rect = Rect::new(card.x + 6.0, card.y + (card.h - 42.0) * 0.5, 40.0, 40.0);
            if let Some(icon_id) = icon_id {
                draw_ui_icon(ui, assets, net, icon_id, portrait_rect);
            }
            // Sender name: yellow bold for World Chat (`isChatServer`), green bold for Private Chat
            let name_color = if msg.is_private {
                Color::from_rgba(88, 240, 102, 255)
            } else {
                Color::from_rgba(255, 232, 65, 255)
            };
            let text_x = card.x + 52.0;
            text(
                ui,
                &msg.sender,
                vec2(text_x + 1.0, card.y + 6.0),
                14.5,
                Color::from_rgba(0, 0, 0, 220),
                false,
            );
            text(
                ui,
                &msg.sender,
                vec2(text_x, card.y + 5.0),
                14.5,
                name_color,
                false,
            );
            for (line_idx, line) in wrapped.iter().enumerate() {
                let ly = card.y + 24.0 + line_idx as f32 * 17.0;
                text(ui, line, vec2(text_x, ly), 13.5, WHITE, false);
            }
            // Bottom countdown progress bar (warm orange-gold on mobile, cyan on PC)
            let bar_h = 3.0;
            let bar_y = card.bottom() - bar_h;
            draw_rectangle(
                card.x,
                bar_y,
                card.w,
                bar_h,
                Color::from_rgba(68, 34, 17, 230),
            );
            draw_rectangle(
                card.x,
                bar_y,
                card.w * remain_ratio,
                bar_h,
                if state.mod_config.mobile_mode {
                    Color::from_rgba(255, 162, 34, 255)
                } else {
                    Color::from_rgba(0, 170, 238, 255)
                },
            );
            if state.mod_config.mobile_mode {
                let (_, tapped) = crate::mobile_touch::non_analog_tap_in_rect(ui, state, card, true);
                if tapped {
                    ui.capture_all_pointer();
                    toggle_panel(state, net, ActivePanel::WorldChat);
                }
                boss_list_top = card.bottom() + 8.0;
            } else {
                // Hint/action strip directly below card — NRO orange game button (PC)
                let chat_btn = Rect::new(card.right() - 56.0, card.bottom() + 2.0, 56.0, 22.0);
                let chat_hov = ui.capture_pointer(chat_btn);
                crate::mobile_touch::draw_nro_orange_button(
                    ui,
                    chat_btn,
                    "Chat (Y)",
                    11.0,
                    chat_hov && is_mouse_button_down(MouseButton::Left),
                );
                if chat_hov && is_mouse_button_released(MouseButton::Left) {
                    let channel = if msg.is_private && msg.player_id > 0 {
                        crate::state::ChatChannel::Private(msg.player_id)
                    } else {
                        crate::state::ChatChannel::Global
                    };
                    state.open_chat(channel);
                } else if ui.capture_pointer(card) && is_mouse_button_released(MouseButton::Left) {
                    toggle_panel(state, net, ActivePanel::WorldChat);
                }
                boss_list_top = 104.0;
            }
        }
    }
    if show_combat_hud && state.mod_config.mobile_mode && state.event_bar.is_none() {
        // Stylized golden-orange "NGỌC RỒNG CHILL" header centered cleanly in the open top span
        draw_mobile_brand_title(ui, layout.profile.right() + 6.0, mobile_brand_right);
    }
    let min_boss_top = if state.mod_config.mobile_mode {
        66.0
    } else if state.mod_config.show_fps {
        126.0
    } else {
        104.0
    };
    boss_list_top = boss_list_top.max(min_boss_top);
    if let Some(inviter) = crate::trade::visible_invite(state) {
        boss_list_top = legacy_panels::draw_trade_invite(ui, state, assets, net, inviter, boss_list_top);
    }

    // 2. Ảnh 4 — Lịch sử xuất hiện Boss (`ShowBoss`) with bright green right-arrow & click-to-Xmap!
    let mut zone_list_top = boss_list_top;
    if show_combat_hud && state.mod_config.show_boss_notify && !state.boss_notifications.is_empty()
    {
        let mut clicked_map: Option<Option<i32>> = None;
        let boss_scale = ui.ui_font_scale(13.5, true);
        let boss_font = ui.legacy_fonts[1]
            .as_ref()
            .map(|(font, _)| font)
            .or(ui.font.as_ref());
        let cur_map_lower = state.map.map_name.trim().to_lowercase();
        for (idx, boss) in state.boss_notifications.iter().enumerate() {
            let secs = now.duration_since(boss.spawned_at).as_secs();
            let elapsed_str = if secs < 60 {
                format!("{secs}s")
            } else {
                format!("{}m", secs / 60)
            };
            let line = format!("{} - {} - {}", boss.boss_name, boss.map_name, elapsed_str);
            let line_w = measure_text(&line, boss_font, FONT_RASTER_PX, boss_scale).width;
            let y = boss_list_top + idx as f32 * 21.0;
            let arrow_x = ui.view.width - 22.0;
            let row_x = (arrow_x - 6.0 - line_w).max(8.0);
            let same_map =
                !cur_map_lower.is_empty() && cur_map_lower == boss.map_name.trim().to_lowercase();
            let boss_in_zone = same_map
                && state
                    .remote_players
                    .values()
                    .any(|p| p.name.trim().eq_ignore_ascii_case(boss.boss_name.trim()));
            let color = if boss_in_zone {
                Color::from_rgba(255, 36, 36, 255)
            } else if same_map {
                Color::from_rgba(255, 92, 82, 255)
            } else {
                Color::from_rgba(255, 240, 72, 255)
            };
            text(
                ui,
                &line,
                vec2(row_x + 1.0, y + 2.0),
                13.5,
                Color::from_rgba(0, 0, 0, 235),
                false,
            );
            text(ui, &line, vec2(row_x, y + 1.0), 13.5, color, false);
            // Bright green right-pointing arrow (`➜`) matching Ảnh 4
            let cy = y + 9.5;
            draw_rectangle(
                arrow_x,
                cy - 3.0,
                8.0,
                6.0,
                Color::from_rgba(28, 224, 54, 255),
            );
            draw_triangle(
                vec2(arrow_x + 7.0, cy - 6.5),
                vec2(arrow_x + 15.0, cy),
                vec2(arrow_x + 7.0, cy + 6.5),
                Color::from_rgba(28, 224, 54, 255),
            );
            let hit_rect = Rect::new(row_x - 4.0, y, ui.view.width - row_x, 20.0);
            if ui.capture_pointer(hit_rect) && is_mouse_button_released(MouseButton::Left) {
                let resolved_id = boss.map_id.or_else(|| {
                    let target_lower = boss.map_name.trim().to_lowercase();
                    state
                        .map_names
                        .iter()
                        .position(|name| name.trim().to_lowercase() == target_lower)
                        .map(|id| id as i32)
                });
                clicked_map = Some(resolved_id);
            }
            zone_list_top = y + 24.0;
        }
        if let Some(maybe_map_id) = clicked_map {
            if state.mod_config.xmap_target.is_some() {
                crate::xmap::finish_xmap(state, Some("Đã hủy Xmap".to_owned()));
            } else if let Some(map_id) = maybe_map_id {
                crate::xmap::start_xmap(state, net, map_id);
            } else {
                state.push_info_toast("Không tìm thấy ID bản đồ của Boss.".to_owned());
            }
        }
    }

    // 2b. Ảnh 4 — Danh sách Người chơi + Boss trong khu (right-aligned translucent rows)
    if show_combat_hud && state.mod_config.show_zone_chars {
        let mut clicked_target: Option<(i32, i16, i16)> = None;
        {
            let mut zone_entries: Vec<(i32, bool, i8, &str, i64, i64, i16, i16)> = state
                .remote_players
                .values()
                .filter(|p| p.max_hp > 0 && !p.name.trim().is_empty() && !p.is_pet_actor())
                .map(|p| {
                    let is_boss = p.is_boss_actor();
                    (
                        p.id,
                        is_boss,
                        p.gender,
                        p.name.as_str(),
                        p.hp,
                        p.max_hp,
                        p.x,
                        p.y,
                    )
                })
                .collect();
            zone_entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.3.cmp(b.3)));
            let list_w = if state.mod_config.mobile_mode {
                248.0_f32.min((ui.view.width * 0.34).max(190.0))
            } else {
                276.0_f32.min((ui.view.width * 0.36).max(200.0))
            };
            let list_x = ui.view.width - list_w - 6.0;
            let row_h = if state.mod_config.mobile_mode {
                18.0_f32
            } else {
                20.0_f32
            };
            // On mobile, clamp strictly ABOVE the [M, C] circular buttons so rows NEVER overlap them.
            let list_bottom_limit = mobile_rects
                .map_or(ui.view.height - 120.0, |r| r.quick_buttons[0].y - 8.0);
            let max_rows = (((list_bottom_limit - zone_list_top).max(0.0) / row_h).floor()
                as usize)
                .min(if state.mod_config.mobile_mode { 6 } else { 8 });
            let row_font = ui.legacy_fonts[1]
                .as_ref()
                .map(|(font, _)| font)
                .or(ui.font.as_ref());
            let row_fs = if state.mod_config.mobile_mode {
                11.8
            } else {
                12.5
            };
            let row_scale = ui.ui_font_scale(row_fs, true);
            for (idx, (id, is_boss, gender, name, hp, max_hp, px, py)) in
                zone_entries.into_iter().take(max_rows).enumerate()
            {
                let y = zone_list_top + idx as f32 * row_h;
                let row_rect = Rect::new(list_x, y, list_w, row_h - 1.5);
                let targeted = state.target.player_id == Some(id);
                draw_rectangle(
                    row_rect.x,
                    row_rect.y,
                    row_rect.w,
                    row_rect.h,
                    if targeted {
                        Color::from_rgba(164, 128, 48, 175)
                    } else if is_boss {
                        Color::from_rgba(138, 42, 42, 165)
                    } else if state.mod_config.mobile_mode {
                        Color::from_rgba(64, 80, 62, 136)
                    } else {
                        Color::from_rgba(92, 128, 148, 138)
                    },
                );
                let race = if is_boss {
                    "BOSS"
                } else {
                    match gender {
                        0 => "TĐ",
                        1 => "NM",
                        2 => "XD",
                        _ => "?",
                    }
                };
                let prefix = format!("{}. {race}: {name} [", idx + 1);
                let hp_text = format_number_vi(hp);
                let max_text = format!("/{}]", format_compact_hp(max_hp));
                let name_color = if is_boss {
                    Color::from_rgba(255, 232, 72, 255)
                } else {
                    Color::from_rgba(244, 248, 252, 255)
                };
                let start_x = row_rect.x + 5.0;
                text(
                    ui,
                    &prefix,
                    vec2(start_x + 1.0, y + 2.5),
                    row_fs,
                    Color::from_rgba(0, 0, 0, 215),
                    false,
                );
                text(ui, &prefix, vec2(start_x, y + 1.5), row_fs, name_color, false);
                let prefix_w = measure_text(&prefix, row_font, FONT_RASTER_PX, row_scale).width;
                let hp_x = start_x + prefix_w;
                text(
                    ui,
                    &hp_text,
                    vec2(hp_x + 1.0, y + 2.5),
                    row_fs,
                    Color::from_rgba(0, 0, 0, 215),
                    false,
                );
                text(
                    ui,
                    &hp_text,
                    vec2(hp_x, y + 1.5),
                    row_fs,
                    Color::from_rgba(245, 42, 42, 255),
                    false,
                );
                let hp_w = measure_text(&hp_text, row_font, FONT_RASTER_PX, row_scale).width;
                let max_x = hp_x + hp_w;
                text(
                    ui,
                    &max_text,
                    vec2(max_x + 1.0, y + 2.5),
                    row_fs,
                    Color::from_rgba(0, 0, 0, 215),
                    false,
                );
                text(ui, &max_text, vec2(max_x, y + 1.5), row_fs, name_color, false);
                let tapped = if state.mod_config.mobile_mode {
                    let (_, t) =
                        crate::mobile_touch::non_analog_tap_in_rect(ui, state, row_rect, true);
                    if t {
                        ui.capture_all_pointer();
                    }
                    t
                } else {
                    ui.capture_pointer(row_rect) && is_mouse_button_released(MouseButton::Left)
                };
                if tapped {
                    clicked_target = Some((id, px, py));
                }
            }
        }
        if let Some((id, px, py)) = clicked_target {
            if state.target.player_id == Some(id) {
                crate::gameplay::teleport_to(state, net, px, py);
            } else {
                state.target = Default::default();
                state.target.player_id = Some(id);
            }
        }
    }

    if show_combat_hud && !state.player.dead {
        skills(ui, state, assets, net, &layout);
        crate::mobile_touch::draw_mobile_combat_controls(ui, state, assets, net);
    } else {
        state.mobile_touch.reset_controls();
    }

    // 3. Exact C# `GameScr.paintChatVip` / `updateChatVip` (`GameScr.cs:8003-8035`):
    // Full-width bottom scrolling marquee banner for `cmd 93` Boss & Server announcements!
    if let Some(front_vip) = state.chat_vip_queue.front().cloned() {
        let bar_h = 26.0;
        let screen = ui.full_screen_rect();
        let bar_y = ui.view.height - bar_h;
        draw_rectangle(
            screen.x,
            bar_y,
            screen.w,
            bar_h,
            Color::from_rgba(0, 0, 0, 175),
        );
        let vip_scale = ui.ui_font_scale(15.0, true);
        let vip_font = ui.legacy_fonts[1]
            .as_ref()
            .map(|(font, _)| font)
            .or(ui.font.as_ref());
        let text_w = measure_text(&front_vip, vip_font, FONT_RASTER_PX, vip_scale).width;
        if state.chat_vip_x > ui.view.width + 4.0 {
            state.chat_vip_x = ui.view.width;
        }
        let x = state.chat_vip_x;
        let y = bar_y + 4.0;
        text(
            ui,
            &front_vip,
            vec2(x + 1.0, y + 1.0),
            15.0,
            Color::from_rgba(0, 0, 0, 235),
            false,
        );
        text(
            ui,
            &front_vip,
            vec2(x, y),
            15.0,
            Color::from_rgba(255, 232, 65, 255),
            false,
        );
        state.chat_vip_x -= get_frame_time().clamp(0.0, 0.05) * 125.0;
        if state.chat_vip_x < -text_w - 24.0 {
            state.chat_vip_queue.pop_front();
            state.chat_vip_x = ui.view.width;
        }
    }

    draw_log_and_chat_bar(ui, state, assets, net, ui.view.width, ui.view.height);
}

fn format_compact_hp(value: i64) -> String {
    let abs = value.unsigned_abs();
    if abs >= 1_000_000_000 {
        let whole = value / 1_000_000_000;
        let frac = (abs % 1_000_000_000) / 100_000_000;
        if frac == 0 {
            format!("{whole}B")
        } else {
            format!("{whole},{frac}B")
        }
    } else if abs >= 1_000_000 {
        let whole = value / 1_000_000;
        let frac = (abs % 1_000_000) / 100_000;
        if frac == 0 {
            format!("{whole}M")
        } else {
            format!("{whole},{frac}M")
        }
    } else if abs >= 1_000 {
        format!("{}K", value / 1_000)
    } else {
        value.to_string()
    }
}

/// Exact port of C# `GameScr.cs:2908` (`cmdDead = "Kiệt sức"`) + `GameScr.actDead` (`GameScr.cs:7360-7367`):
/// Bottom-center `"Kiệt sức"` native button that opens the 3 orange C# menu buttons:
/// `"Chờ"`, `"Về nhà"`, and `"Hồi sinh\nngay\n(1 ngọc)"`.
fn draw_dead_revive_ui(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    if !state.dead_menu_open {
        let btn_w = 148.0;
        let btn_h = 46.0;
        let btn = Rect::new(
            (ui.view.width - btn_w) * 0.5,
            ui.view.height - btn_h - 32.0,
            btn_w,
            btn_h,
        );
        let hovered = ui.capture_pointer(btn);
        let tex = if hovered {
            "mainImage/myTexture2dbtnlf"
        } else {
            "mainImage/myTexture2dbtnl"
        };
        if !draw_ui_texture(ui, assets, tex, btn) {
            draw_rectangle(
                btn.x,
                btn.y,
                btn.w,
                btn.h,
                if hovered {
                    Color::from_rgba(240, 152, 42, 255)
                } else {
                    Color::from_rgba(214, 118, 28, 255)
                },
            );
            draw_rectangle_lines(
                btn.x,
                btn.y,
                btn.w,
                btn.h,
                2.0,
                Color::from_rgba(78, 38, 12, 255),
            );
        }
        text(
            ui,
            "Kiệt sức",
            vec2(btn.center().x + 1.0, btn.y + 13.0),
            17.0,
            Color::from_rgba(255, 232, 180, 210),
            true,
        );
        text(
            ui,
            "Kiệt sức",
            vec2(btn.center().x, btn.y + 12.0),
            17.0,
            Color::from_rgba(74, 34, 10, 255),
            true,
        );
        if hovered && is_mouse_button_released(MouseButton::Left) {
            state.dead_menu_open = true;
        }
        return;
    }

    // 3 native C# orange square menu buttons centered at bottom (`Menu.startAt(myVector, 3)`)
    let labels = ["Chờ", "Về nhà", "Hồi sinh\nngay\n(1 ngọc)"];
    let btn_size = 116.0;
    let gap = 10.0;
    let total_w = labels.len() as f32 * btn_size + (labels.len() - 1) as f32 * gap;
    let start_x = ((ui.view.width - total_w) * 0.5).max(8.0);
    let y = ui.view.height - btn_size - 32.0;
    let strip = Rect::new(start_x, y, total_w, btn_size);
    let mut clicked_idx = None;
    for (idx, caption) in labels.iter().enumerate() {
        let rect = Rect::new(
            start_x + idx as f32 * (btn_size + gap),
            y,
            btn_size,
            btn_size,
        );
        let hovered = ui.capture_pointer(rect);
        let tex = if hovered {
            "mainImage/myTexture2dbtMenu2"
        } else {
            "mainImage/myTexture2dbtMenu1"
        };
        if !draw_ui_texture(ui, assets, tex, rect) {
            draw_rectangle(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                if hovered {
                    Color::from_rgba(244, 156, 46, 255)
                } else {
                    Color::from_rgba(218, 122, 32, 255)
                },
            );
            draw_rectangle_lines(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                2.0,
                Color::from_rgba(78, 38, 12, 255),
            );
        }
        let lines_vec: Vec<&str> = caption.split('\n').collect();
        let line_h = 22.0;
        let block_h = lines_vec.len() as f32 * line_h;
        for (li, line) in lines_vec.iter().enumerate() {
            let ly = rect.center().y - block_h * 0.5 + li as f32 * line_h + 2.0;
            text(
                ui,
                line,
                vec2(rect.center().x + 1.0, ly + 1.0),
                17.0,
                Color::from_rgba(255, 232, 180, 180),
                true,
            );
            text(
                ui,
                line,
                vec2(rect.center().x, ly),
                17.0,
                Color::from_rgba(74, 34, 10, 255),
                true,
            );
        }
        if hovered && is_mouse_button_released(MouseButton::Left) {
            clicked_idx = Some(idx);
        }
    }
    if let Some(idx) = clicked_idx {
        state.dead_menu_open = false;
        match idx {
            0 => {} // "Chờ"
            1 => {
                let _ = net.send(crate::protocol::build_return_home());
            }
            2 => {
                let _ = net.send(build_revive());
            }
            _ => {}
        }
    } else if ui.is_input_enabled()
        && is_mouse_button_pressed(MouseButton::Left)
        && !strip.contains(ui.pointer())
    {
        ui.capture_all_pointer();
        state.dead_menu_open = false;
    }
}

fn draw_white_speech_bubble(rect: Rect) {
    let r = 8.0_f32.min(rect.w * 0.25).min(rect.h * 0.25);
    // Subtle drop shadow
    draw_rectangle(
        rect.x + 2.0,
        rect.y + 2.0,
        rect.w,
        rect.h,
        Color::from_rgba(0, 0, 0, 65),
    );
    // Pure white rounded body (exact C# `PopUp.paintPopUp(..., 16777215, false)`)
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
    let border = Color::from_rgba(52, 40, 28, 235);
    let stroke = 1.6;
    draw_line(rect.x + r, rect.y, rect.right() - r, rect.y, stroke, border);
    draw_line(
        rect.x + r,
        rect.bottom(),
        rect.right() - r,
        rect.bottom(),
        stroke,
        border,
    );
    draw_line(
        rect.x,
        rect.y + r,
        rect.x,
        rect.bottom() - r,
        stroke,
        border,
    );
    draw_line(
        rect.right(),
        rect.y + r,
        rect.right(),
        rect.bottom() - r,
        stroke,
        border,
    );
    let arcs = [
        (std::f32::consts::PI, std::f32::consts::FRAC_PI_2 * 3.0),
        (std::f32::consts::FRAC_PI_2 * 3.0, std::f32::consts::TAU),
        (0.0, std::f32::consts::FRAC_PI_2),
        (std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
    ];
    for (c, (a0, a1)) in corners.iter().zip(arcs) {
        let steps = 5usize;
        for s in 0..steps {
            let t0 = a0 + (a1 - a0) * (s as f32 / steps as f32);
            let t1 = a0 + (a1 - a0) * ((s + 1) as f32 / steps as f32);
            draw_line(
                c.x + t0.cos() * r,
                c.y + t0.sin() * r,
                c.x + t1.cos() * r,
                c.y + t1.sin() * r,
                stroke,
                border,
            );
        }
    }
}

fn parse_info_guide_line(raw: &str, current_color: &mut i32) -> (String, Color, bool) {
    let mut text_out = raw;
    if let Some(rest) = raw.strip_prefix('|') {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() >= 2 {
            if let Ok(code) = parts[0].parse::<i32>() {
                *current_color = code;
                text_out = if parts.len() >= 3 && parts[1].parse::<i32>().is_ok() {
                    parts[2]
                } else {
                    parts[1]
                };
            }
        }
    }
    let (color, bold) = match *current_color {
        0 => (Color::from_rgba(32, 24, 18, 255), true),
        1 => (Color::from_rgba(18, 138, 36, 255), true),
        2 => (Color::from_rgba(24, 96, 212, 255), true),
        3 => (Color::from_rgba(210, 32, 26, 255), false),
        4 => (Color::from_rgba(24, 148, 42, 255), false),
        5 => (Color::from_rgba(24, 108, 224, 255), false),
        7 => (Color::from_rgba(215, 28, 22, 255), true),
        _ => (Color::from_rgba(32, 24, 18, 255), false),
    };
    (text_out.to_owned(), color, bold)
}

/// Exact port of C# `InfoMe.update` + `InfoMe.paint` + `Info.paint` (`InfoMe.cs:79-350`, `Info.cs:69-155`):
/// Flying companion (Puar / Namek bird / Saiyan robot) swooping down from the top of the screen
/// beside the player with a white speech bubble and flapping wings, then flying smoothly back up.
fn draw_info_guide(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    if !state.info_guide.is_visible() {
        return;
    }
    let dt = get_frame_time().clamp(0.0, 0.05);
    let viewport = viewport_pixels();
    let world_view = WorldView::for_platform(viewport.x, viewport.y, assets.zoom_level);
    let player_screen = vec2(
        (f32::from(state.player.x) - state.camera_x) * world_view.scale,
        (f32::from(state.player.y) - state.camera_y) * world_view.scale,
    );
    let player_ui = ui.screen_to_ui(player_screen);

    // Prepare wrapped lines for the current speech bubble
    let mut bubble_lines: Vec<(String, Color, bool)> = Vec::new();
    let bubble_max_w = 248.0_f32.min((ui.view.width - 40.0).max(120.0));
    let text_max_w = bubble_max_w - 22.0;
    let font_size = 13.5_f32;
    let regular_font = ui.legacy_fonts[0]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let bold_font = ui.legacy_fonts[1]
        .as_ref()
        .map(|(f, _)| f)
        .or(ui.font.as_ref());
    let mut widest_line = 96.0_f32;

    if let Some(active_raw) = state.info_guide.active_text.clone() {
        let mut color_code = -1_i32;
        for paragraph in active_raw.replace('\r', "").split('\n') {
            let (clean, color, bold) = parse_info_guide_line(paragraph, &mut color_code);
            let f = if bold { bold_font } else { regular_font };
            let scale = ui.ui_font_scale(font_size, bold);
            let mut line = String::new();
            for word in clean.split_whitespace() {
                let candidate = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                let w = measure_text(&candidate, f, FONT_RASTER_PX, scale).width;
                if !line.is_empty() && w > text_max_w {
                    let lw = measure_text(&line, f, FONT_RASTER_PX, scale).width;
                    widest_line = widest_line.max(lw);
                    bubble_lines.push((std::mem::take(&mut line), color, bold));
                    line.push_str(word);
                } else {
                    line = candidate;
                }
            }
            if !line.is_empty() {
                let lw = measure_text(&line, f, FONT_RASTER_PX, scale).width;
                widest_line = widest_line.max(lw);
                bubble_lines.push((line, color, bold));
            }
        }
    }
    let bubble_w = (widest_line + 24.0).clamp(112.0, bubble_max_w);
    let line_step = 18.0_f32;
    let bubble_h = (bubble_lines.len().max(1) as f32 * line_step + 14.0).max(32.0);

    // Update C# `InfoMe` flight physics, wing-flapping & message queue
    let guide = &mut state.info_guide;
    guide.frame_timer += dt;
    if guide.frame_timer >= 0.15 {
        guide.frame_timer -= 0.15;
        guide.frame = 1 - guide.frame;
    }
    guide.bob_timer += dt;

    if guide.needs_spawn_pos {
        guide.needs_spawn_pos = false;
        let side_offset = if state.player.dir == 1 { -44.0 } else { 44.0 };
        guide.cmx = (player_ui.x + side_offset).clamp(40.0, (ui.view.width - 40.0).max(40.0));
        guide.cmy = -22.0;
    }

    if !guide.is_done {
        let side_offset = if state.player.dir == 1 { -46.0 } else { 46.0 };
        let min_x = (bubble_w * 0.5 + 10.0).min(ui.view.width * 0.5);
        let max_x = (ui.view.width - bubble_w * 0.5 - 10.0).max(min_x);
        guide.cmto_x = (player_ui.x + side_offset).clamp(min_x, max_x);
        let min_y = (bubble_h + 44.0).min(ui.view.height * 0.5);
        let max_y = (ui.view.height - 80.0).max(min_y);
        guide.cmto_y = (player_ui.y - 78.0).clamp(min_y, max_y);
        guide.dir = if guide.cmx > player_ui.x { -1 } else { 1 };

        guide.active_elapsed += dt;
        if guide.active_elapsed >= guide.active_duration {
            if let Some((next_msg, is_task)) = guide.queue.pop_front() {
                guide.active_duration = crate::state::InfoGuideState::duration_for(&next_msg, is_task);
                guide.active_text = Some(next_msg);
                guide.active_is_task = is_task;
                guide.active_elapsed = 0.0;
            } else {
                guide.is_done = true;
                guide.active_is_task = false;
                guide.active_text = None;
                guide.cmto_y = -64.0;
            }
        }
    } else {
        guide.cmto_y = -64.0;
    }

    // Smooth C# spring flight (`cmvy = (cmtoY - cmy) << 2; cmy += cmdy >> 4`)
    let follow = 1.0 - (-9.5 * dt).exp();
    guide.cmx += (guide.cmto_x - guide.cmx) * follow;
    guide.cmy += (guide.cmto_y - guide.cmy) * follow;
    if guide.is_done && guide.cmy <= -46.0 {
        guide.cmy = -60.0;
        return;
    }

    let cx = guide.cmx;
    let bob = if ((guide.bob_timer * 6.0) as i32) % 2 == 0 {
        0.0
    } else {
        2.0
    };
    let cy = guide.cmy + bob;
    let dir = guide.dir;
    let frame = guide.frame;
    let show_bubble = !guide.is_done && !bubble_lines.is_empty();

    // 1. Draw the white speech bubble + pointer tail above the flying companion
    if show_bubble {
        let bx = (cx - bubble_w * 0.5).clamp(8.0, (ui.view.width - bubble_w - 8.0).max(8.0));
        let by = (cy - 28.0 - bubble_h).max(6.0);
        let bubble = Rect::new(bx, by, bubble_w, bubble_h);
        draw_white_speech_bubble(bubble);

        // Pointer triangle (`mainImage/myTexture2dgocnhon` or crisp white-with-border fallback)
        let tip_x = cx.clamp(bubble.x + 14.0, bubble.right() - 14.0);
        let tail_y = bubble.bottom() - 1.0;
        if let Some(img) = assets.game_texture("mainImage/myTexture2dgocnhon") {
            let size =
                vec2(img.texture.width(), img.texture.height()) * (2.0 / f32::from(img.zoom));
            draw_texture_ex(
                &img.texture,
                tip_x - size.x * 0.5,
                tail_y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(size),
                    flip_x: dir != 1,
                    ..Default::default()
                },
            );
        } else {
            let p1 = vec2(tip_x - 6.0, tail_y);
            let p2 = vec2(tip_x + 6.0, tail_y);
            let p3 = vec2(tip_x + if dir == 1 { -3.0 } else { 3.0 }, tail_y + 10.0);
            draw_triangle(p1, p2, p3, WHITE);
            let border = Color::from_rgba(52, 40, 28, 235);
            draw_line(p1.x, p1.y, p3.x, p3.y, 1.5, border);
            draw_line(p2.x, p2.y, p3.x, p3.y, 1.5, border);
        }

        for (idx, (line, color, bold)) in bubble_lines.iter().enumerate() {
            let f = if *bold { bold_font } else { regular_font };
            let scale = ui.ui_font_scale(font_size, *bold);
            let metrics = measure_text(line, f, FONT_RASTER_PX, scale);
            let baseline = measure_text("Adg", f, FONT_RASTER_PX, scale).offset_y;
            let lx = bubble.center().x - metrics.width * 0.5;
            let ly = bubble.y + 7.0 + idx as f32 * line_step + baseline;
            let pos = snap_to_pixel(vec2(lx, ly), ui.view.scale);
            draw_text_ex(
                line,
                pos.x,
                pos.y,
                TextParams {
                    font: f,
                    font_size: FONT_RASTER_PX,
                    font_scale: scale,
                    color: *color,
                    ..Default::default()
                },
            );
        }
    }

    // 2. Draw the flapping guide sprite (`state.info_guide_sprites[frame]`) centered at `(cx, cy)`
    let frame_idx = frame.min(1);
    let sprite_id = {
        let configured = state.info_guide_sprites[frame_idx];
        if configured > 0 {
            configured
        } else {
            match state.player.gender {
                0 => [281, 361][frame_idx],
                1 => [512, 513][frame_idx],
                _ => [514, 515][frame_idx],
            }
        }
    };
    if sprite_id > 0 {
        if let Some(image) = assets.get_or_load_small_image(sprite_id) {
            let size = vec2(image.width, image.height) * 2.0;
            let pos = snap_to_pixel(vec2(cx - size.x * 0.5, cy - size.y * 0.5), ui.view.scale);
            draw_texture_ex(
                &image.texture,
                pos.x,
                pos.y,
                WHITE,
                DrawTextureParams {
                    source: Some(image.source),
                    dest_size: Some(size),
                    flip_x: dir != 1,
                    ..Default::default()
                },
            );
        } else if assets.take_missing_icon_request(i32::from(sprite_id)) {
            net.send(build_request_icon(i32::from(sprite_id)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_has_five_columns_with_keys_one_to_five_below_six_to_zero() {
        let layout = HudLayout::new(UiView::new(1024.0, 600.0), false);
        assert_eq!(layout.slots[0], Rect::new(32.0, 518.0, 56.0, 56.0));
        assert_eq!(layout.slots[4].x, 352.0);
        assert_eq!(layout.slots[5], Rect::new(32.0, 454.0, 56.0, 56.0));
        assert_eq!(layout.slots[9].x, 352.0);
        assert_eq!(SKILL_SHORTCUT_LABELS[9], "0");
        assert_eq!(layout.menu, Rect::new(0.0, 88.0, 72.0, 132.0));
        assert_eq!(layout.beans, Rect::new(934.0, 498.0, 80.0, 80.0));
    }

    #[test]
    fn native_hud_hitboxes_stay_separate_inside_small_and_large_viewports() {
        for (width, height) in [
            (640.0, 360.0),
            (800.0, 450.0),
            (1024.0, 600.0),
            (1920.0, 1080.0),
        ] {
            for preference in [0.75, 1.0, 2.0] {
                let view = UiView::with_scale(width, height, preference);
                let layout = HudLayout::new(view, false);
                for bounds in
                    layout
                        .slots
                        .into_iter()
                        .chain([layout.beans, layout.porata, layout.menu, layout.profile])
                {
                    assert!(bounds.x >= 0.0 && bounds.y >= 0.0);
                    assert!(bounds.right() <= view.width && bounds.bottom() <= view.height);
                }
                for (index, slot) in layout.slots.iter().enumerate() {
                    assert!(!slot.overlaps(&layout.beans));
                    assert!(!slot.overlaps(&layout.porata));
                    for other in &layout.slots[index + 1..] {
                        assert!(!slot.overlaps(other));
                    }
                }
                assert!(!layout.porata.overlaps(&layout.beans));
                assert!(!layout.menu.overlaps(&layout.profile));
            }
        }
    }

    #[test]
    fn mobile_hud_slots_stay_clear_of_analog_buttons_and_gesture_bar() {
        for (pw, ph) in [
            (640.0, 480.0),
            (800.0, 480.0),
            (1080.0, 1920.0),
            (1600.0, 720.0),
            (1920.0, 1080.0),
            (2340.0, 1080.0),
            (2400.0, 1080.0),
            (3200.0, 1440.0),
        ] {
            let scale = UiView::android_auto_ui_scale(pw, ph);
            let view = UiView::with_scale(pw, ph, scale);
            let layout = HudLayout::new(view, true);
            let mobile = crate::mobile_touch::mobile_hud_rects(view.width, view.height);
            let analog_box = Rect::new(
                mobile.analog_rest.x - crate::mobile_touch::ANALOG_RADIUS,
                mobile.analog_rest.y - crate::mobile_touch::ANALOG_RADIUS,
                crate::mobile_touch::ANALOG_RADIUS * 2.0,
                crate::mobile_touch::ANALOG_RADIUS * 2.0,
            );
            assert!(layout.mobile_skill_page_btn.is_none());
            assert!(!layout.menu.overlaps(&layout.profile));
            assert!(layout.menu.contains(vec2(60.0, 120.0)));
            assert!(layout.porata.x >= 0.0 && layout.porata.y >= 0.0);
            assert!(layout.porata.right() <= view.width && layout.porata.bottom() <= view.height);
            for other in mobile
                .quick_buttons
                .into_iter()
                .chain(mobile.center_shortcuts)
                .chain(mobile.map_buttons)
                .chain([
                    mobile.analog_zone,
                    mobile.fire_hit,
                    mobile.focus_hit,
                    mobile.beans_hit,
                ])
            {
                assert!(!layout.porata.overlaps(&other), "{pw}x{ph}: {other:?}");
            }
            for slot in layout.slots {
                assert!(slot.x >= 0.0 && slot.right() <= view.width);
                assert!(
                    slot.y >= view.height - 65.0,
                    "1-row mobile skill bar should stay low to avoid covering NPCs"
                );
                assert!(slot.bottom() <= view.height - 10.0);
                assert!(!slot.overlaps(&analog_box));
                assert!(!slot.overlaps(&mobile.fire));
                assert!(!slot.overlaps(&mobile.focus));
                assert!(!slot.overlaps(&mobile.beans));
                assert!(!slot.overlaps(&layout.porata));
                for q in mobile.quick_buttons {
                    assert!(!slot.overlaps(&q));
                }
                for m in mobile.map_buttons {
                    assert!(!slot.overlaps(&m));
                }
                for c in mobile.center_shortcuts {
                    assert!(!slot.overlaps(&c));
                    assert!(c.bottom() < slot.y);
                }
            }
        }
    }

    #[test]
    fn vn_clock_formats_utc_plus_7_correctly() {
        // 2026-12-11 02:23:38 UTC == 2026-12-11 09:23:38 ICT (UTC+7)
        assert_eq!(format_vn_clock_at(1_796_955_818), "09:23:38 11/12/2026");
    }

    #[test]
    fn profile_uses_focused_npc_and_authoritative_tree_count() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.name = "CuongBro".to_owned();
        state.player.power = 50_000_000;
        assert_eq!(
            target_text(&state),
            ("CuongBro".to_owned(), Some("50.000.000".to_owned()))
        );
        state.map.npcs.push(crate::state::NpcEntity {
            index: 7,
            template_id: 4,
            ..Default::default()
        });
        state.npc_templates.push(crate::state::NpcTemplate {
            id: 4,
            name: "Đậu thần".to_owned(),
            ..Default::default()
        });
        state.target.npc_index = Some(7);
        let mut tree = crate::magic_tree::MagicTree::default();
        tree.current_peas = 5;
        tree.max_peas = 5;
        state.magic_tree = Some(tree);
        assert_eq!(
            target_text(&state),
            ("Đậu thần".to_owned(), Some("5/5".to_owned()))
        );
    }

    #[test]
    fn boss_notification_and_world_chat_match_csharp_controller_rules() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.map_names = vec![
            "Làng Aru".to_owned(),
            "Đồi hoa cúc".to_owned(),
            "Thung lũng tre".to_owned(),
            "Rừng nấm".to_owned(),
            "Rừng xương".to_owned(),
            "Đảo Kame".to_owned(),
        ];
        let mut assets = AssetStore::discover(2);
        let (mut net, _) = NetworkSession::local();

        // cmd 93 Boss broadcast -> bottom chatVip marquee + right-side ShowBoss list (max 5)
        for i in 0..6 {
            let mut w = nro_protocol::MessageWriter::new();
            w.write_utf(&format!(
                "BOSS Fide {i} vừa xuất hiện tại Đảo Kame khu vực 2"
            ))
            .unwrap();
            let msg = w.into_message(93);
            crate::controller::dispatch_server_message(&mut state, &mut assets, &mut net, &msg);
        }
        assert_eq!(state.boss_notifications.len(), 5);
        assert_eq!(state.boss_notifications[0].boss_name, "Fide 1");
        assert_eq!(state.boss_notifications[4].boss_name, "Fide 5");
        assert_eq!(state.boss_notifications[4].map_name, "Đảo Kame");
        assert_eq!(state.boss_notifications[4].map_id, Some(5));
        assert_eq!(state.chat_vip_queue.len(), 6);

        // cmd 92 World Chat -> preserves head, head_icon, is_private and queues info2 popup
        let mut w = nro_protocol::MessageWriter::new();
        w.write_utf("CuongPro").unwrap();
        w.write_utf("|5|Bán cải trang Goku SSJ Blue").unwrap();
        w.write_i32(10002);
        w.write_i16(412);
        w.write_i16(9001);
        w.write_i16(57);
        w.write_i16(0);
        w.write_i16(58);
        w.write_i8(0); // 0 => World Chat (`isChatServer = true`)
        let msg = w.into_message(92);
        crate::controller::dispatch_server_message(&mut state, &mut assets, &mut net, &msg);
        assert_eq!(state.global_chat_feed.len(), 1);
        let msg = state.world_chat_queue.front().unwrap();
        assert_eq!(msg.sender, "CuongPro");
        assert_eq!(msg.text, "Bán cải trang Goku SSJ Blue");
        assert_eq!(msg.player_id, 10002);
        assert_eq!(msg.head, 412);
        assert_eq!(msg.head_icon, 9001);
        assert!(!msg.is_private);
    }

    #[test]
    fn info_guide_enqueues_deduplicates_and_parses_csharp_color_codes() {
        let mut guide = crate::state::InfoGuideState::default();
        assert!(!guide.is_visible());
        guide.enqueue("Bạn nhận được 1 Thỏi vàng".to_owned());
        assert!(guide.is_visible());
        assert!(!guide.is_done);
        assert!(guide.needs_spawn_pos);
        assert_eq!(
            guide.active_text.as_deref(),
            Some("Bạn nhận được 1 Thỏi vàng")
        );
        // Consecutive duplicate ignored
        guide.enqueue("Bạn nhận được 1 Thỏi vàng".to_owned());
        assert!(guide.queue.is_empty());
        // Different notice queued
        guide.enqueue("Bạn nhận được Đậu thần".to_owned());
        assert_eq!(guide.queue.len(), 1);

        let mut code = -1;
        let (text1, _, bold1) = parse_info_guide_line("|1|Nhận được 500 vàng", &mut code);
        assert_eq!(text1, "Nhận được 500 vàng");
        assert!(bold1);
        assert_eq!(code, 1);
        let (text2, _, bold2) = parse_info_guide_line("|7|2|Hành trang đã đầy", &mut code);
        assert_eq!(text2, "Hành trang đã đầy");
        assert!(bold2);
        assert_eq!(code, 7);
    }
}
