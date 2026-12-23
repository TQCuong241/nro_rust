use super::{social_ui::fit_label, unified_menu_ui::*, *};
use crate::{clock::Instant, state::BossRadarLocation, text_edit::search_key};
use nro_protocol::{Command, Message};
use std::{collections::HashMap, time::Duration};

const MUTED: Color = Color::from_rgba(107, 78, 50, 255);
const ROW_LIGHT: Color = Color::from_rgba(255, 246, 224, 255);
const REFRESH_SECS: u64 = 10;

#[derive(Default)]
pub(super) struct Search {
    pub(super) query: String,
    pub(super) focused: bool,
    filter: usize,
    selected: String,
    pressed: Option<usize>,
    snapshot: Option<Instant>,
    next_respawn: Option<u32>,
    groups: Vec<Group>,
}

struct Group {
    name: String,
    portrait: Option<i16>,
    live: Vec<MapRow>,
    timers: Vec<(u32, usize)>,
    live_count: usize,
}

struct MapRow {
    map: String,
    variant: String,
    zones: Vec<(i16, bool)>,
}

fn group_locations(rows: &[BossRadarLocation], filter: usize, query: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut positions = HashMap::new();
    let mut maps = HashMap::new();
    let key = search_key(query);
    for (index, loc) in rows.iter().enumerate() {
        if (filter == 1 && loc.respawn_secs.is_some())
            || (filter == 2 && loc.respawn_secs.is_none())
            || !key.split_whitespace().all(|w| {
                if let Ok(z) = w.parse::<i16>() {
                    loc.zone == z || loc.search_key.split_whitespace().any(|part| part == w)
                } else {
                    loc.search_key.contains(w)
                }
            })
        {
            continue;
        }
        let i = *positions.entry(loc.boss.as_str()).or_insert_with(|| {
            groups.push(Group {
                name: loc.boss.clone(),
                portrait: None,
                live: Vec::new(),
                timers: Vec::new(),
                live_count: 0,
            });
            groups.len() - 1
        });
        let group = &mut groups[i];
        // Prefer the regular form in a mixed group. Filtering for a single
        // form (e.g. Super Broly) keeps that form's actual portrait.
        if loc.portrait.is_some()
            && (group.portrait.is_none()
                || (loc.respawn_secs.is_none()
                    && (loc.variants.is_empty() || loc.variants.contains("Tiểu đội trưởng"))))
        {
            group.portrait = loc.portrait;
        }
        if let Some(secs) = loc.respawn_secs {
            group.timers.push((secs, index));
            continue;
        }
        // Broly forms share a single map row. Highlight upgraded forms on their zone chips.
        let super_form = loc.boss == "Broly" && loc.variants.eq_ignore_ascii_case("Super Broly");
        let variant = if super_form { "" } else { &loc.variants };
        let row = *maps
            .entry((i, loc.map.as_str(), variant))
            .or_insert_with(|| {
                group.live.push(MapRow {
                    map: loc.map.clone(),
                    variant: variant.to_owned(),
                    zones: Vec::new(),
                });
                group.live.len() - 1
            });
        group.live[row].zones.push((loc.zone, super_form));
    }
    for group in &mut groups {
        group.timers.sort_unstable();
        for row in &mut group.live {
            row.zones.sort_unstable();
            row.zones.dedup();
            group.live_count += row.zones.len();
        }
    }
    if filter == 2 {
        groups.sort_by_key(|g| g.timers[0].0);
    }
    groups
}

fn countdown(secs: u32, elapsed: u64) -> String {
    let left = u64::from(secs).saturating_sub(elapsed);
    match left {
        0 => "Chờ xác nhận".to_owned(),
        1..=3599 => format!("{:02}:{:02}", left / 60, left % 60),
        _ => format!("{}:{:02}:{:02}", left / 3600, (left / 60) % 60, left % 60),
    }
}

fn timer_icon(center: Vec2, size: f32) {
    draw_circle(center.x, center.y, size * 0.43, rgb(0x9c5014));
    draw_circle(center.x, center.y, size * 0.36, rgb(0xfffbec));
    draw_line(
        center.x,
        center.y + 1.,
        center.x,
        center.y - size * 0.24,
        2.2,
        rgb(0x723208),
    );
    draw_line(
        center.x - 0.5,
        center.y,
        center.x + size * 0.19,
        center.y + size * 0.1,
        2.2,
        rgb(0x723208),
    );
    draw_circle(center.x, center.y, 1.8, rgb(0xe37216));
}

fn label(ui: &UiController, value: &str, r: Rect, size: f32, color: Color, center: bool) {
    let value = fit_label(ui, value, size, true, r.w.max(1.));
    text(
        ui,
        &value,
        vec2(
            if center { r.center().x } else { r.x },
            r.center().y - size * 0.57,
        ),
        size,
        true,
        color,
        if center { 2 } else { 0 },
    );
}

fn control(
    ui: &mut UiController,
    r: Rect,
    value: &str,
    id: usize,
    active: bool,
    input: ScrollInput,
) -> bool {
    let hover = r.contains(input.pointer);
    let (edge, top, bot, fg) = match id {
        3 => (0x17568d, 0x91ddff, 0x37a9e2, 0x103e68),
        4 => (0x952c0d, 0xff855e, 0xe34424, 0xffffff),
        _ if active => (0x9f490a, 0xffc666, 0xfa8424, 0x542405),
        _ => (0xb47a39, 0xfff9e4, 0xffe1a9, 0x673608),
    };
    draw_parchment_box(
        r,
        6.,
        rgb(edge),
        rgb(top),
        rgb(if hover { top } else { bot }),
    );
    label(
        ui,
        value,
        Rect::new(r.x + 4., r.y, r.w - 8., r.h),
        if id == 4 { 18. } else { 14. },
        rgb(fg),
        true,
    );
    let search = &mut ui.panel_ui.boss_radar_search;
    if input.pressed && hover {
        search.pressed = Some(id);
    }
    if input.released && search.pressed == Some(id) {
        search.pressed = None;
        return hover;
    }
    false
}

fn bar(area: Rect, length: f32, offset: f32) {
    if length > area.h && area.h > 0. {
        let thumb = (area.h * area.h / length).max(14.).min(area.h);
        let y = area.y + (area.h - thumb) * offset / (length - area.h);
        rounded(
            Rect::new(area.right() - 4., area.y, 4., area.h),
            2.,
            rgb(0xe7c18c),
        );
        rounded(
            Rect::new(area.right() - 4., y, 4., thumb),
            2.,
            rgb(0xd87521),
        );
    }
}

pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let entered = ui.panel_ui.boss_radar_search.snapshot.is_none();
    if entered {
        ui.panel_ui.boss_radar_search = Search {
            focused: !state.mod_config.mobile_mode,
            ..Default::default()
        };
    }
    let w = (ui.view.width - 20.).min(846.);
    let h = (ui.view.height - 18.).min(525.);
    let panel = Rect::new((ui.view.width - w) / 2., (ui.view.height - h) / 2., w, h);
    let small = w < 650. || h < 402.;
    let pad = if small { 8. } else { 13. };
    let input = input(ui, false);
    ui.pointer_captured.set(true);
    if ui
        .panel_ui
        .dismiss_outside(panel.contains(input.pointer), input)
    {
        state.active_panel = ActivePanel::None;
        return;
    }
    let screen = ui.full_screen_rect();
    draw_rectangle(
        screen.x,
        screen.y,
        screen.w,
        screen.h,
        Color::from_rgba(21, 14, 5, 124),
    );
    draw_parchment_box(panel, 12., FRAME_BORDER, FRAME_BG_TOP, FRAME_BG_BOT);
    let x = panel.x + pad;
    let y = panel.y + pad;
    let right = panel.right() - pad;
    let head_h = if small { 31. } else { 39. };
    let close = Rect::new(right - 33., y, 33., head_h);
    let refresh = Rect::new(close.x - 95., y, 88., head_h);
    let age = state
        .boss_radar_received
        .map_or(0, |at| at.elapsed().as_secs());
    let pending = state
        .boss_radar_pending
        .is_some_and(|at| at.elapsed() < Duration::from_secs(4));
    let timeout = state.boss_radar_pending.is_some() && !pending;
    let due = ui
        .panel_ui
        .boss_radar_search
        .next_respawn
        .is_some_and(|sec| u64::from(sec) <= age);
    // Template 1765 is the actual boss detector item.
    let detector = state
        .item_templates
        .get(&1765)
        .map_or(14777, |item| item.icon_id);
    draw_ui_icon(
        ui,
        assets,
        net,
        detector,
        Rect::new(x + 2., y, head_h, head_h),
    );
    label(
        ui,
        "MÁY DÒ BOSS",
        Rect::new(x + head_h + 9., y, refresh.x - x - head_h - 14., head_h),
        if small { 17. } else { 21. },
        rgb(0x703507),
        false,
    );
    if control(ui, close, "X", 4, false, input) {
        state.active_panel = ActivePanel::None;
        return;
    }
    let manual = control(
        ui,
        refresh,
        if pending {
            "Đang dò…"
        } else {
            "Làm mới"
        },
        3,
        false,
        input,
    );
    let auto = state.boss_radar_pending.is_none() && (age >= REFRESH_SECS || (due && age >= 1));
    if !pending
        && (manual || auto)
        && net.is_connected()
        && net.send(Message::new(Command::BOSS_RADAR.0, Vec::new()))
    {
        state.boss_radar_pending = Some(Instant::now());
    }
    let tools_y = y + head_h + if small { 6. } else { 10. };
    let tools_h = if small { 31. } else { 35. };
    let search = Rect::new(x, tools_y, (w * 0.38).min(320.), tools_h);
    let clear = Rect::new(search.right() - search.h, search.y, search.h, search.h);
    let mut changed = edit_search(ui, search, clear, input);
    let mut at = search.right() + 7.;
    let tab_w = (right - at - 10.) / 3.;
    for (i, title) in ["Tất cả", "Đang sống", "Chờ hồi"].into_iter().enumerate() {
        let r = Rect::new(at, tools_y, tab_w, tools_h);
        let on = i == ui.panel_ui.boss_radar_search.filter;
        if control(ui, r, title, i, on, input) && !on {
            ui.panel_ui.boss_radar_search.filter = i;
            changed = true;
        }
        at += tab_w + 5.;
    }
    if changed {
        ui.panel_ui.list = ScrollState::default();
        ui.panel_ui.detail = ScrollState::default();
    }
    let search_state = &mut ui.panel_ui.boss_radar_search;
    if changed || entered || search_state.snapshot != state.boss_radar_received {
        search_state.groups = group_locations(
            &state.boss_radar_locations,
            search_state.filter,
            &search_state.query,
        );
        search_state.snapshot = state.boss_radar_received;
        search_state.next_respawn = state
            .boss_radar_locations
            .iter()
            .filter_map(|l| l.respawn_secs)
            .min();
        if !search_state
            .groups
            .iter()
            .any(|g| g.name == search_state.selected)
        {
            search_state.selected = search_state
                .groups
                .first()
                .map(|g| g.name.clone())
                .unwrap_or_default();
            ui.panel_ui.detail = ScrollState::default();
            ui.panel_ui.list = ScrollState::default();
        }
    }
    let top = tools_y + tools_h + if small { 6. } else { 10. };
    let bottom = panel.bottom() - if small { 28. } else { 35. };
    let left = Rect::new(x, top, (w * 0.30).min(245.), (bottom - top).max(1.));
    let info_x = left.right() + if small { 6. } else { 10. };
    let info = Rect::new(info_x, top, right - info_x, left.h);
    let groups = &ui.panel_ui.boss_radar_search.groups;
    let n = groups.len();
    // Avoid leaving half a row visible on the common landscape sizes.
    let desired = if small {
        43.
    } else if n >= 8 {
        48.
    } else {
        52.
    };
    let slots = ((left.h + 5.) / desired).round().max(1.);
    let row_h =
        ((left.h + 5.) / slots).clamp(if small { 40. } else { 46. }, if small { 49. } else { 58. });
    let length = (n as f32 * row_h - 5.).max(0.);
    let click = ui.panel_ui.list.update(left, length, false, input);
    let offset = ui.panel_ui.list.offset;
    let mut select = None;
    clip(ui, Some(left));
    for (i, g) in groups.iter().enumerate() {
        let row = Rect::new(
            x,
            top + i as f32 * row_h - offset,
            left.w - if length > left.h { 8. } else { 0. },
            row_h - 5.,
        );
        if row.bottom() < top || row.y > bottom {
            continue;
        }
        if click.is_some_and(|p| row.contains(p)) {
            select = Some(g.name.clone());
        }
        let selected = g.name == ui.panel_ui.boss_radar_search.selected;
        let (edge, a, z) = if selected {
            (0xad5308, 0xffcc70, 0xff922b)
        } else if row.contains(input.pointer) {
            (0xbc7828, 0xfff7d5, 0xffdf96)
        } else {
            (0xd4a565, 0xfffaeb, 0xffedcd)
        };
        draw_parchment_box(row, 7., rgb(edge), rgb(a), rgb(z));
        let ix = if row.w >= 145. {
            if small { 30. } else { 36. }
        } else {
            0.
        };
        if ix > 0. {
            let r = Rect::new(row.x + 7., row.center().y - ix * 0.5, ix, ix);
            if let Some(id) = g.portrait {
                draw_ui_icon(ui, assets, net, id, r);
            } else {
                // Legacy snapshots may have no portrait. Never substitute another boss.
                rounded(r, 6., rgb(0xffdfa2));
                label(
                    ui,
                    &g.name.chars().take(1).collect::<String>(),
                    r,
                    16.,
                    MUTED,
                    true,
                );
            }
        }
        let tx = row.x + ix + if ix > 0. { 14. } else { 6. };
        let tw = row.right() - tx - 6.;
        label(
            ui,
            &g.name,
            Rect::new(tx, row.y + 2., tw, row.h * 0.5),
            if small { 14. } else { 16. },
            rgb(0x542503),
            false,
        );
        let timer = g.timers.first().map(|(s, _)| {
            if age >= u64::from(*s) {
                countdown(*s, age)
            } else {
                format!("Hồi sau {}", countdown(*s, age))
            }
        });
        let note = match (g.live_count, timer) {
            (0, Some(time)) => time,
            (n, Some(time)) => format!("{n} khu  ·  {time}"),
            (n, None) => format!("Có mặt ở {n} khu"),
        };
        label(
            ui,
            &note,
            Rect::new(tx, row.center().y - 1., tw, row.h * 0.5 - 2.),
            if small { 11. } else { 12.5 },
            rgb(if selected {
                0x663004
            } else if g.live_count > 0 {
                0x227431
            } else {
                0xb34709
            }),
            false,
        );
    }
    clip(ui, None);
    bar(left, length, offset);
    if let Some(name) = select {
        ui.panel_ui.boss_radar_search.selected = name;
        ui.panel_ui.detail = ScrollState::default();
    }
    draw_parchment_box(info, 8., rgb(0xb87e39), rgb(0xfff8e6), rgb(0xffefce));
    let selected = &ui.panel_ui.boss_radar_search;
    if let Some(group) = selected.groups.iter().find(|g| g.name == selected.selected) {
        let mut scroll = std::mem::take(&mut ui.panel_ui.detail);
        details(ui, state, group, info, small, age, &mut scroll, input);
        ui.panel_ui.detail = scroll;
    } else {
        let msg = if !selected.query.is_empty() {
            "Không tìm thấy kết quả."
        } else if selected.filter == 2 && !state.boss_radar_timers_supported {
            "Máy chủ chưa hỗ trợ lịch hồi."
        } else if selected.filter == 2 {
            "Chưa có lịch hồi sinh."
        } else {
            "Chưa có Boss xuất hiện."
        };
        label(ui, msg, info, 15., MUTED, true);
    }
    let foot = Rect::new(x + 1., bottom + 2., w * 0.41, if small { 22. } else { 26. });
    label(ui, &format!("{n} nhóm Boss"), foot, 12.5, MUTED, false);
    let status = if timeout {
        "Chưa nhận phản hồi · Bấm Làm mới".to_owned()
    } else if pending {
        "Đang cập nhật…".to_owned()
    } else {
        format!("Làm mới sau {} giây", REFRESH_SECS.saturating_sub(age))
    };
    let sw = width(ui, &status, 12., true).min(w * 0.5);
    label(
        ui,
        &status,
        Rect::new(right - sw - 3., foot.y, sw + 3., foot.h),
        12.,
        MUTED,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn details(
    ui: &UiController,
    state: &GameState,
    group: &Group,
    area: Rect,
    small: bool,
    age: u64,
    scroll: &mut ScrollState,
    input: ScrollInput,
) {
    let pad = if small { 6. } else { 10. };
    let head = if small { 32. } else { 43. };
    let name_w = area.w * 0.45;
    let has_super = group
        .live
        .iter()
        .any(|r| r.zones.iter().any(|&(_, super_form)| super_form));
    let title = if has_super {
        format!("{}  ·  {} khu", group.name, group.live_count)
    } else {
        group.name.clone()
    };
    label(
        ui,
        &title,
        Rect::new(area.x + pad + 4., area.y, name_w - pad - 6., head),
        if small { 16. } else { 19. },
        rgb(0x682d0b),
        false,
    );
    let x = area.x + name_w;
    let legend = Rect::new(x, area.y, area.right() - x - pad, head);
    if has_super {
        let cw = legend.w / 2.;
        for (i, (word, bg, ink)) in [
            ("Broly", 0xbbe998, 0x215713),
            ("Super Broly", 0xffce69, 0x783400),
        ]
        .into_iter()
        .enumerate()
        {
            let chip = Rect::new(x + i as f32 * cw, legend.y + 6., cw - 3., head - 12.);
            rounded(chip, 5., rgb(bg));
            label(
                ui,
                word,
                chip,
                if small { 11. } else { 13. },
                rgb(ink),
                true,
            );
        }
    } else {
        let caption = match (group.live_count, group.timers.len()) {
            (0, n) => format!("{n} lịch hồi sinh"),
            (n, 0) => format!("Có mặt ở {n} khu"),
            (n, m) => format!("{n} khu có Boss  ·  {m} chờ hồi"),
        };
        label(
            ui,
            &caption,
            legend,
            if small { 12. } else { 14. },
            MUTED,
            true,
        );
    }
    draw_rectangle(
        area.x + pad,
        area.y + head - 1.,
        area.w - 2. * pad,
        1.,
        rgb(0xe9c18c),
    );
    let inner = Rect::new(
        area.x + pad,
        area.y + head + 4.,
        area.w - 2. * pad,
        (area.h - head - pad - 4.).max(1.),
    );
    let rw = inner.w - 8.;
    // At desktop width the standard fourteen Broly maps fit in seven rows.
    // Keep full-width rows for narrow screens, long variants or crowded maps.
    let paired = rw >= 488.
        && group.live.len() >= 7
        && group.live.iter().all(|row| {
            row.variant.is_empty()
                && row.zones.len() <= 4
                && width(ui, &row.map, 14., true) < (rw - 6.) * 0.5 - 124.
        });
    let row_w = if paired { (rw - 6.) * 0.5 } else { rw };
    let pitch = if paired {
        27.
    } else if small {
        26.
    } else {
        34.
    };
    let line_h = if paired {
        24.
    } else if small {
        22.
    } else {
        27.
    };
    let map_w = if paired {
        row_w - 112.
    } else {
        (row_w * 0.39).min(220.)
    };
    let cols = if paired {
        4
    } else {
        (((row_w - map_w - 5.) / pitch).floor() as usize).max(1)
    };
    let text_size = if small { 12. } else { 14. };
    let gap = if small { 3. } else { 4. };
    let timer_h = if paired {
        38.
    } else if small {
        31.
    } else {
        40.
    };
    let subtitle = if small { 11. } else { 12. };
    let mut layout = Vec::with_capacity(group.live.len());
    let mut length = 0.;
    for (i, row) in group.live.iter().enumerate() {
        let detail = if row.variant.is_empty() {
            Vec::new()
        } else {
            lines(ui, &row.variant, rw - 20., subtitle, true)
        };
        let h = line_h * row.zones.len().div_ceil(cols) as f32
            + if small || paired { 6. } else { 9. }
            + detail.len() as f32 * (subtitle + 3.);
        layout.push((h, detail));
        if !paired || i % 2 == 0 {
            length += h + gap;
        }
    }
    let timer_height = |i: usize| {
        timer_h
            + if state.boss_radar_locations[i].variants.is_empty() {
                0.
            } else {
                subtitle + 3.
            }
    };
    for &(_, index) in &group.timers {
        length += timer_height(index) + gap;
    }
    length = (length - gap).max(0.);
    scroll.update(inner, length, false, input);
    let mut y = inner.y - scroll.offset;
    clip(ui, Some(inner));
    // Keep active maps near the top even when many instances are on cooldown.
    let split = group.timers.len().min(2);
    for (pass, timers) in [&group.timers[..split], &group.timers[split..]]
        .into_iter()
        .enumerate()
    {
        for &(seconds, index) in timers {
            let loc = &state.boss_radar_locations[index];
            let r = Rect::new(inner.x, y, rw, timer_height(index));
            y += r.h + gap;
            if !r.overlaps(&inner) {
                continue;
            }
            rounded(r, 5., rgb(0xffe1ad));
            let icon = if small { 21. } else { 28. };
            timer_icon(vec2(r.x + icon * 0.5 + 6., r.y + timer_h * 0.5), icon);
            let clock_w = if small { 78. } else { 105. };
            let zone_w = if small { 49. } else { 64. };
            let cursor = r.right() - clock_w - zone_w - 5.;
            let caption_x = r.x + icon + 12.;
            label(
                ui,
                &loc.map,
                Rect::new(caption_x, r.y, cursor - caption_x - 3., timer_h),
                text_size,
                rgb(0x65330b),
                false,
            );
            label(
                ui,
                &format!("Khu {}", loc.zone),
                Rect::new(cursor, r.y, zone_w, timer_h),
                text_size,
                rgb(0x85470b),
                true,
            );
            let cr = Rect::new(cursor + zone_w, r.y + 4., clock_w, timer_h - 8.);
            rounded(cr, 5., rgb(0xfff5da));
            let value = countdown(seconds, age);
            label(
                ui,
                &value,
                cr,
                if value.starts_with('C') {
                    subtitle
                } else {
                    text_size + 2.
                },
                rgb(0xb1330c),
                true,
            );
            if !loc.variants.is_empty() {
                label(
                    ui,
                    &loc.variants,
                    Rect::new(
                        caption_x,
                        r.y + timer_h - 4.,
                        r.w - icon - 18.,
                        subtitle + 3.,
                    ),
                    subtitle,
                    MUTED,
                    false,
                );
            }
        }
        if pass != 0 {
            break;
        }
        for (i, (row, (height, detail))) in group.live.iter().zip(&layout).enumerate() {
            let second = paired && i % 2 == 1;
            let x = if second {
                inner.x + row_w + 6.
            } else {
                inner.x
            };
            let r = Rect::new(x, y, row_w, *height);
            if !paired || second || i + 1 == layout.len() {
                y += height + gap;
            }
            if !r.overlaps(&inner) {
                continue;
            }
            rounded(
                r,
                5.,
                rgb(if (if paired { i / 2 } else { i }) % 2 == 0 {
                    0xf6e5c4
                } else {
                    0xfff9e9
                }),
            );
            let main_h = *height - detail.len() as f32 * (subtitle + 3.);
            label(
                ui,
                &row.map,
                Rect::new(r.x + 9., r.y, map_w - 12., main_h),
                text_size,
                rgb(0x4b2a0e),
                false,
            );
            for (j, &(zone, super_form)) in row.zones.iter().enumerate() {
                let chip = Rect::new(
                    r.x + map_w + (j % cols) as f32 * pitch,
                    r.y + if small || paired { 4. } else { 6. } + (j / cols) as f32 * line_h,
                    pitch - 4.,
                    line_h - 3.,
                );
                let (bg, ink) = if super_form {
                    (0xffce69, 0x783400)
                } else {
                    (0xbbe998, 0x215713)
                };
                rounded(chip, 5., rgb(bg));
                label(ui, &zone.to_string(), chip, text_size, rgb(ink), true);
            }
            for (n, line) in detail.iter().enumerate() {
                label(
                    ui,
                    line,
                    Rect::new(
                        r.x + 9.,
                        r.y + main_h - 3. + n as f32 * (subtitle + 3.),
                        rw - 18.,
                        subtitle + 3.,
                    ),
                    subtitle,
                    MUTED,
                    false,
                );
            }
        }
    }
    clip(ui, None);
    bar(inner, length, scroll.offset);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(
        boss: &str,
        map: &str,
        zone: i16,
        variants: &str,
        secs: Option<u32>,
    ) -> BossRadarLocation {
        BossRadarLocation {
            portrait: None,
            boss: boss.into(),
            map: map.into(),
            zone,
            variants: variants.into(),
            respawn_secs: secs,
            search_key: search_key(&format!("{boss} {map} {variants} khu {zone}")),
        }
    }

    #[test]
    fn boss_radar_compacts_broly_maps_preserving_zones_and_forms() {
        let mut rows = Vec::new();
        for name in [
            "Đồi hoa cúc",
            "Đông Karin",
            "Làng Kakarot",
            "Rừng Bamboo",
            "Thung lũng tre",
            "Vách núi đen",
        ] {
            for z in [5, 2, 0, 1, 8, 4, 14, 12] {
                rows.push(location(
                    "Broly",
                    name,
                    z,
                    if z == 1 || z == 5 { "Super Broly" } else { "" },
                    None,
                ));
            }
        }
        rows.push(rows[0].clone());
        rows.push(location("Broly", "Làng Kakarot", 7, "", Some(12)));
        let groups = group_locations(&rows, 0, "");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].live_count, 48);
        assert_eq!(groups[0].live.len(), 6);
        assert_eq!(groups[0].timers.len(), 1);
        assert_eq!(groups[0].live[0].zones[1], (1, true));
        assert_eq!(groups[0].live[0].zones[2], (2, false));
        let found = group_locations(&rows, 1, "dong karin khu 1");
        assert_eq!(found[0].live[0].zones, [(1, true)]);
        assert_eq!(group_locations(&rows, 1, "super")[0].live_count, 12);
        assert_eq!(group_locations(&rows, 2, "lang")[0].live_count, 0);
        rows.push(location("Broly", "Làng Kakarot", 8, "Broly đặc biệt", None));
        assert_eq!(
            group_locations(&rows, 1, "dac biet")[0].live[0].variant,
            "Broly đặc biệt"
        );
    }

    #[test]
    fn boss_radar_mixed_forms_use_the_matching_portrait_after_filtering() {
        let mut rows = [
            location("Broly", "Rừng đá", 0, "Super Broly", None),
            location("Broly", "Rừng đá", 1, "", None),
            location("Broly", "Rừng đá", 2, "Super Broly", Some(60)),
        ];
        rows[0].portrait = Some(2924);
        rows[1].portrait = Some(2893);
        rows[2].portrait = Some(2924);
        assert_eq!(group_locations(&rows, 0, "")[0].portrait, Some(2893));
        assert_eq!(group_locations(&rows, 0, "super")[0].portrait, Some(2924));
        assert_eq!(group_locations(&rows, 2, "")[0].portrait, Some(2924));
    }

    #[test]
    fn boss_radar_waiting_tab_orders_soonest_and_never_assumes_life() {
        let rows = [
            location("Fide", "Núi khỉ đỏ", 3, "", Some(120)),
            location("Broly", "Đông Karin", 0, "", Some(300)),
            location("Broly", "Đông Karin", 1, "", Some(11)),
            location("Rambo", "Đồi cây Fide", 0, "", None),
        ];
        let waiting = group_locations(&rows, 2, "");
        assert_eq!(waiting.len(), 2);
        assert_eq!(waiting[0].name, "Broly");
        assert_eq!(waiting[0].timers, [(11, 2), (300, 1)]);
        assert_eq!(group_locations(&rows, 1, "")[0].name, "Rambo");
        assert_eq!(countdown(3670, 9), "1:01:01");
        assert_eq!(countdown(65, 6), "00:59");
        assert_eq!(countdown(4, 4), "Chờ xác nhận");
        assert_eq!(countdown(4, 300), "Chờ xác nhận");
    }
}

fn edit_search(ui: &mut UiController, rect: Rect, clear: Rect, input: ScrollInput) -> bool {
    let search = &mut ui.panel_ui.boss_radar_search;
    let mut changed = false;
    if input.pressed {
        search.focused = rect.contains(input.pointer);
        if clear.contains(input.pointer) && !search.query.is_empty() {
            search.query.clear();
            changed = true;
        }
    }
    if ui.input_enabled.get() && search.focused {
        while let Some(ch) = get_char_pressed() {
            if ch == crate::text_edit::IME_BACKSPACE_CHAR {
                changed |= search.query.pop().is_some();
            } else if !ch.is_control() && search.query.chars().count() < 80 {
                search.query.push(ch);
                changed = true;
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            changed |= search.query.pop().is_some();
        }
    }
    let focused = search.focused;
    let query = search.query.clone();
    let edge = if focused {
        DIVIDER_ORANGE
    } else {
        TAB_INACTIVE_BORDER
    };
    draw_parchment_box(rect, 6.0, edge, CARD_BG_TOP, ROW_LIGHT);
    let label = if query.is_empty() {
        "Tìm tên boss hoặc bản đồ…"
    } else {
        &query
    };
    let label = fit_label(ui, label, 14.0, false, rect.w - rect.h - 15.0);
    text(
        ui,
        &label,
        vec2(rect.x + 10.0, rect.y + 7.0),
        14.0,
        false,
        if query.is_empty() { MUTED } else { INK_DARK },
        0,
    );
    if !query.is_empty() {
        text(
            ui,
            "×",
            vec2(clear.center().x, clear.y + 6.0),
            15.0,
            true,
            MUTED,
            2,
        );
    }
    changed
}
