//! Training page. The existing skill UI still handles every action and confirmation.
use super::illustrated_pages::*;
use super::menu_art::{BLUE, BROWN, Desk, GREEN, ORANGE, RED, SAND, box_at, shade};
use super::*;
use crate::state::{SKILL_SHORTCUT_LABELS, SkillTemplate};

pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    rect: Rect,
    u: f32,
) {
    let mut d = Desk {
        ui,
        assets,
        net,
        origin: rect.point(),
        u,
    };
    stage(&mut d, state, true);
    let p = &state.player;
    d.well(box_at(11., 181., SIDE - 22., 126.));
    for (i, (title, v, max, paint)) in [
        ("HP", p.hp, p.max_hp, RED),
        ("KI", p.mp, p.max_mp, BLUE),
        (
            "Thể lực",
            i64::from(p.stamina),
            i64::from(p.max_stamina),
            GREEN,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 200. + 37. * i as f32;
        d.label(title, 23., y, 16., 64., paint.0, 0);
        d.label(
            &pet_ui::format_pet_resource(v, max),
            269.,
            y,
            16.,
            173.,
            BROWN,
            1,
        );
        meter(
            &d,
            box_at(23., y + 11., 246., 11.),
            v as f32 / max.max(1) as f32,
            paint,
        );
    }
    let tabs = [
        (SKILLS_SUBTABS[0], 12185),
        (SKILLS_SUBTABS[1], 2754),
        (SKILLS_SUBTABS[2], 7477),
        (SKILLS_SUBTABS[3], 5428),
    ];
    let current = d.ui.panel_ui.unified.skills_subtab.min(tabs.len() - 1);
    if let Some(next) = navigation(&mut d, &tabs, current, 316., 66.)
        && next != current
    {
        d.ui.panel_ui.unified.skills_subtab = next;
        d.ui.panel_ui.list = ScrollState::default();
        d.ui.panel_ui.skill_row = None;
    }
    match d.ui.panel_ui.unified.skills_subtab {
        0 => training(&mut d, state),
        1 => abilities(&mut d, state),
        CHARACTER_SKILLS_SUBTAB => {
            d.ui.panel_ui
                .unified
                .maybe_request_detailed_stats(false, d.net);
            character(&mut d, state);
        }
        _ => overview(&mut d, state),
    }
}

fn training(d: &mut Desk<'_>, state: &mut GameState) {
    let p = &state.player;
    stat_tile(
        d,
        box_at(X, 19., 286., 82.),
        12182,
        "Tiềm năng",
        &format_number_vi(p.potential),
        SKY,
    );
    stat_tile(
        d,
        box_at(X + 297., 19., 201., 82.),
        9402,
        "Xếp hạng",
        &if p.rank > 0 {
            format!("Top {}", format_number_vi(i64::from(p.rank)))
        } else {
            "Chưa xếp hạng".into()
        },
        RUST,
    );
    stat_tile(
        d,
        box_at(X + 509., 19., 203., 82.),
        13032,
        "Năng động",
        &format_number_vi(i64::from(p.activity_points)),
        LEAF,
    );
    heading(d, 419, "Nâng chỉ số", 132., END);
    let (focus, pressed) = d.ui.panel_ui.unified.keyboard_rows(5);
    let mut clicked = None;
    for (i, icon) in STAT_ICON_IDS.into_iter().enumerate() {
        let idx = i as u8;
        let a = box_at(X, 159. + i as f32 * 85., W, 77.);
        let r = d.r(a);
        let hover = d.ui.capture_pointer(r);
        let y = a.center().y;
        let cost = skill_ui::stat_cost(state, idx, 1);
        let running = state.auto_stat.is_some_and(|s| s.index == idx);
        let enough = p.potential >= cost;
        d.well(a);
        if hover {
            d.fill(inset(a, 3.), 7., 0xffe8af);
        }
        framed_icon(d, icon, X + 42., y, 58., true);
        let suffix = if idx == 4 { "%" } else { "" };
        let base = crate::stat_upgrade::value(state, idx);
        let value = format!("{}{suffix}", format_number_vi(base));
        d.label(
            &format!("{} gốc", skill_ui::stat_name(idx)),
            X + 85.,
            y - 14.,
            18.,
            210.,
            0x87522b,
            0,
        );
        d.label(&value, X + 85., y + 12., 24., 208., BROWN, 0);
        let dx = X + 317.;
        d.line(dx - 15., y - 22., dx - 15., y + 22., 1.5, 0xe2c08d);
        d.icon(12182, dx + 10., y, 26.);
        let text = if running {
            "Đang tự cộng".to_owned()
        } else {
            format!("{} tiềm năng", format_number_vi(cost))
        };
        d.label(
            &text,
            dx + 34.,
            y,
            19.,
            213.,
            if running {
                LEAF
            } else if enough {
                SKY
            } else {
                0xb5371d
            },
            0,
        );
        let btn = box_at(END - 133., y - 24., 117., 49.);
        let gain = skill_ui::stat_gain(state, idx);
        let paint = if running {
            GREEN
        } else if enough {
            ORANGE
        } else {
            SAND
        };
        d.button_face(btn, paint, hover);
        d.button_text(btn, &format!("+{gain}{suffix}"), paint, 23.);
        if focus == Some(i) {
            draw_keyboard_focus(r);
        }
        if d.ui.pointer_tapped(r) || (pressed && focus == Some(i)) {
            clicked = Some((i, r.bottom()));
        }
    }
    if let Some((n, y)) = clicked {
        skill_ui::activate_skill_row(d.ui, state, d.net, n, y);
    }
}

fn intrinsic(d: &mut Desk<'_>, state: &GameState, y: f32, focused: bool) -> bool {
    let a = box_at(X, y, W, 71.);
    let r = d.r(a);
    let hover = d.ui.capture_pointer(r);
    let p = &state.player;
    d.fill(a, 9., 0xb7751c);
    d.fill(inset(a, 1.7), 8., 0xfffbcd);
    shade(
        d.r(inset(a, 3.4)),
        7. * d.u,
        rgb(0xfff2bd),
        rgb(if hover { 0xffc75b } else { 0xffdc86 }),
    );
    let desc = p.intrinsic_description.trim();
    let inactive =
        desc.is_empty() || desc.starts_with("Chưa kích hoạt") || desc.starts_with("Chưa mở");
    d.icon(
        if !inactive && p.intrinsic_icon > 0 {
            p.intrinsic_icon
        } else {
            12231
        },
        X + 40.,
        y + 35.,
        48.,
    );
    let full = if inactive {
        "Chưa kích hoạt".to_owned()
    } else {
        desc.replace('\n', "  ").replace('\r', "")
    };
    d.label("Nội tại", X + 79., y + 20., 21., 280., CHESTNUT, 0);
    d.label(&full, X + 79., y + 47., 18., 480., BROWN, 0);
    let btn = box_at(END - 134., y + 13., 118., 46.);
    d.button_face(btn, ORANGE, hover);
    d.button_text(btn, "Chi tiết", ORANGE, 19.);
    if focused {
        draw_keyboard_focus(r);
    }
    d.ui.pointer_tapped(r)
}

fn abilities(d: &mut Desk<'_>, state: &mut GameState) {
    let templates = skill_ui::templates(state);
    let total = templates.len();
    let n = templates
        .iter()
        .filter(|t| skill_ui::learned(state, t).is_some())
        .count();
    let shortcuts = state.player.skill_shortcut_templates();
    heading(d, 419, "Kĩ năng", 32., END - 160.);
    d.label(
        &format!("Đã học {n} / {total}"),
        END,
        32.,
        21.,
        149.,
        LEAF,
        1,
    );
    let (focus, pressed) = d.ui.panel_ui.unified.keyboard_rows(total + 1);
    let mut open = None;
    if intrinsic(d, state, 59., focus == Some(0)) || (pressed && focus == Some(0)) {
        open = Some((5, d.p(X, 130.).y));
    }
    let area = d.r(box_at(X, 139., W + 9., 351.));
    let stride = 118.;
    let length = ((total.div_ceil(3) as f32 * stride - 3.).max(0.)) * d.u;
    let ev = input(d.ui, false);
    let tap = d.ui.panel_ui.list.update(area, length, false, ev);
    if let Some(i) = focus.filter(|&i| i > 0) {
        reveal_keyboard_row(
            &mut d.ui.panel_ui.list,
            ((i - 1) / 3) as f32 * stride * d.u,
            110. * d.u,
            area.h,
            length,
        );
    }
    let off = d.ui.panel_ui.list.offset;
    clip(d.ui, Some(area));
    for (i, t) in templates.iter().enumerate() {
        let a = box_at(
            X + 241. * (i % 3) as f32,
            140. + (i / 3) as f32 * stride - off / d.u,
            230.,
            109.,
        );
        let r = d.r(a);
        if !r.overlaps(&area) {
            continue;
        }
        let key = shortcuts.iter().position(|slot| *slot == Some(t.id));
        let hover = area.contains(d.ui.pointer()) && d.ui.capture_pointer(r);
        ability(
            d,
            state,
            t,
            a,
            key,
            hover || d.ui.panel_ui.skill_row == Some(i + 6),
        );
        if focus == Some(i + 1) {
            draw_keyboard_focus(r);
        }
        if tap.is_some_and(|pt| r.contains(pt)) || (pressed && focus == Some(i + 1)) {
            open = Some((i + 6, r.bottom().min(area.bottom())));
        }
    }
    clip(d.ui, None);
    scrollbar(d.ui, area, off, length, d.u);
    rule(d, X, 497., END);
    d.label("Phím tắt", X + 2., 538., 20., 97., CHESTNUT, 0);
    for (i, id) in shortcuts.iter().enumerate() {
        let x = X + 134. + i as f32 * 61.;
        let a = box_at(x - 26., 511., 52., 52.);
        let skill = id.and_then(|id| templates.iter().enumerate().find(|(_, t)| t.id == id));
        if let Some((k, tpl)) = skill {
            framed_icon(d, tpl.icon_id, x, 537., 52., true);
            if d.ui.pointer_tapped(d.r(a)) {
                open = Some((k + 6, d.r(a).y));
            }
        } else {
            d.fill(a, 7., 0xb78849);
            d.fill(inset(a, 1.6), 6., 0xe1bb82);
            d.fill(inset(a, 3.5), 5., 0xecc993);
        }
        let y = if skill.is_some() { 560. } else { 537. };
        if skill.is_some() {
            badge(
                d,
                box_at(x - 11., y - 10., 22., 21.),
                SKILL_SHORTCUT_LABELS[i],
                0x653307,
                0xffffff,
            );
        } else {
            d.label(SKILL_SHORTCUT_LABELS[i], x, y, 19., 43., 0x905d2e, 2);
        }
    }
    if let Some((idx, y)) = open {
        skill_ui::activate_skill_row(d.ui, state, d.net, idx, y);
    }
}

fn ability(
    d: &mut Desk<'_>,
    state: &GameState,
    t: &SkillTemplate,
    a: Rect,
    key: Option<usize>,
    hover: bool,
) {
    let learned = skill_ui::learned(state, t);
    let lit = learned.is_some();
    let x = a.x;
    let y = a.y;
    d.fill(
        a,
        9.,
        if hover {
            0xc95e0b
        } else if lit {
            0x4186a7
        } else {
            0xbb905e
        },
    );
    d.fill(inset(a, 1.6), 8., 0xfffbee);
    d.fill(
        inset(a, 3.),
        7.,
        if hover {
            0xffe39e
        } else if lit {
            0xe4f8ff
        } else {
            0xfff2d6
        },
    );
    framed_icon(d, t.icon_id, x + 39., y + 36., 54., lit);
    d.label(
        &t.name,
        x + 75.,
        y + 23.,
        18.,
        145.,
        if lit { SKY } else { BROWN },
        0,
    );
    if let Some(s) = learned {
        d.label(
            &format!("Cấp {} / {}", s.point, t.max_point),
            x + 75.,
            y + 49.,
            16.,
            102.,
            LEAF,
            0,
        );
        if let Some(n) = key {
            badge(
                d,
                box_at(x + 188., y + 37., 28., 23.),
                SKILL_SHORTCUT_LABELS[n],
                0x296ca2,
                0xffffff,
            );
        }
        let max = i16::from(s.point) >= i16::from(t.max_point);
        let meta = if t.skill_type == 4 && !max {
            skill_ui::skill_summary(t, learned)
        } else {
            format!(
                "KI {}{}   •   Hồi {}s",
                s.mana_use,
                if t.mana_use_type == 1 { "%" } else { "" },
                skill_ui::cooldown(s.cooldown_ms.min(i32::MAX as u64) as i32)
            )
        };
        d.label(&meta, x + 13., y + 75., 15.5, 204., 0x4e4741, 0);
        if t.skill_type == 4 && !max {
            meter(
                d,
                box_at(x + 13., y + 91., 204., 10.),
                f32::from(s.cur_exp) / 1000.,
                GREEN,
            );
        } else {
            d.label(
                &skill_ui::skill_summary(t, learned),
                x + 13.,
                y + 94.,
                15.,
                204.,
                LEAF,
                0,
            );
        }
    } else {
        d.label("Chưa học", x + 75., y + 49., 16., 148., 0x926436, 0);
        rule(d, x + 12., y + 70., a.right() - 12.);
        let req = if t.skill_type == 4 {
            "Học tại Whis".to_owned()
        } else {
            skill_ui::next_level(t, None).map_or_else(
                || "Gặp Sư phụ để học".into(),
                |n| format!("Cần {} tiềm năng", skill_ui::amount(n.power_required)),
            )
        };
        d.label(&req, x + 13., y + 88., 16., 204., 0x804311, 0);
    }
}

fn character(d: &mut Desk<'_>, state: &mut GameState) {
    let p = &state.player;
    heading(d, 419, "Thông tin nhân vật", 32., END);
    let world = match p.gender {
        0 => "Trái Đất",
        1 => "Namếc",
        _ => "Xayda",
    };
    d.well(box_at(X, 58., W, 60.));
    d.icon(7477, X + 34., 88., 40.);
    d.label(&p.name, X + 66., 88., 22., 255., SKY, 0);
    d.label("Hành tinh", X + 386., 88., 18., 122., 0x85522b, 0);
    d.label(world, END - 20., 88., 21., 172., BROWN, 1);
    wallet(d, state, 127.);
    let (focus, pressed) = d.ui.panel_ui.unified.keyboard_rows(1);
    let click = intrinsic(d, state, 211., focus.is_some());
    heading(d, 420, "Chỉ số chiến đấu", 312., END);
    let mut rows: Vec<_> = state
        .detailed_stat_rows(0)
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    if rows.is_empty() {
        rows = vec![
            ("HP".into(), format_number_vi(p.max_hp)),
            ("KI".into(), format_number_vi(p.max_mp)),
            ("Sức đánh".into(), format_number_vi(p.damage)),
            ("Giáp".into(), format_number_vi(p.defense)),
            ("Chí mạng".into(), format!("{}%", p.critical)),
            (
                "ST chí mạng".into(),
                format!("{}%", compute_crit_damage_percent(&p.equipment)),
            ),
        ];
    }
    d.well(box_at(X, 337., W, 237.));
    let area = d.r(box_at(X + 5., 344., W - 10., 222.));
    let row_h = 44.4;
    let len = rows.len().div_ceil(2) as f32 * row_h * d.u;
    let ev = input(d.ui, false);
    d.ui.panel_ui.list.update(area, len, false, ev);
    let off = d.ui.panel_ui.list.offset;
    clip(d.ui, Some(area));
    for (i, (label, value)) in rows.iter().enumerate() {
        let x = X + 22. + 347. * (i % 2) as f32;
        let y = 344. + ((i / 2) as f32 + 0.5) * row_h - off / d.u;
        if !(317.0..595.).contains(&y) {
            continue;
        }
        if i >= 2 {
            rule(d, x - 5., y - row_h * 0.5, x + 318.);
        }
        d.label(label, x, y, 18.5, 175., BROWN, 0);
        d.label(value, x + 313., y, 19., 136., SKY, 1);
    }
    clip(d.ui, None);
    d.line(X + W * 0.5, 349., X + W * 0.5, 562., 1.3, 0xd7ae78);
    scrollbar(d.ui, area, off, len, d.u);
    if click || pressed {
        skill_ui::activate_skill_row(d.ui, state, d.net, 5, d.p(X, 282.).y);
    }
}

fn overview(d: &mut Desk<'_>, state: &GameState) {
    let p = &state.player;
    heading(d, 419, "Hồ sơ chiến binh", 34., END);
    d.well(box_at(X, 61., W, 191.));
    let level = state.player_level_text();
    for (i, (icon, name, val, color)) in [
        (7477, "Nhân vật", p.name.clone(), SKY),
        (
            9399,
            "Cấp sức mạnh",
            if level.trim().is_empty() {
                "Chưa có dữ liệu".to_owned()
            } else {
                level
            },
            BROWN,
        ),
        (2754, "Sức mạnh", format_number_vi(p.power), RUST),
        (12182, "Tiềm năng", format_number_vi(p.potential), SKY),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 86. + i as f32 * 47.;
        if i > 0 {
            rule(d, X + 15., y - 24., END - 15.);
        }
        d.icon(icon, X + 35., y, 34.);
        d.label(name, X + 66., y, 20., 193., BROWN, 0);
        d.label(&val, END - 23., y, 21., 427., color, 1);
    }
    heading(d, 420, "Tài sản", 282., END);
    wallet(d, state, 310.);
    heading(d, 421, "Vị trí hiện tại", 415., END);
    d.well(box_at(X, 441., W, 132.));
    for (i, (icon, caption, value)) in [
        (
            5428,
            "Bản đồ",
            format!("{}  ·  Khu {}", state.map.map_name, state.map.zone_id),
        ),
        (
            11493,
            "Máy chủ",
            crate::login::server_name(state).to_string(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 475. + i as f32 * 63.;
        d.icon(icon, X + 38., y, 40.);
        d.label(caption, X + 72., y, 20., 165., BROWN, 0);
        d.label(&value, END - 22., y, 21., 438., SKY, 1);
    }
    rule(d, X + 17., 506., END - 17.);
}
