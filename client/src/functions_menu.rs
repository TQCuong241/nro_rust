//! Utility launcher. All entries go through the same handlers as the classic panel.
use super::illustrated_pages::*;
use super::menu_art::{BLUE, BROWN, Desk, GOLD, GREEN, ORANGE, RED, box_at, shade};
use super::*;
use FunctionAction as Action;
use FunctionsSubmenu as Section;

const NAV: [Section; 4] = [
    Section::Root,
    Section::GameInfo,
    Section::Account,
    Section::Option,
];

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
    stage(&mut d, state, false);
    d.icon(5428, 35., 217., 33.);
    d.label(
        &format!("{}  ·  Khu {}", state.map.map_name, state.map.zone_id),
        60.,
        217.,
        18.,
        210.,
        CHESTNUT,
        0,
    );
    rule(&d, 17., 241., SIDE - 17.);
    let section = d.ui.panel_ui.functions_submenu;
    let active = NAV.iter().position(|&s| s == section).unwrap_or(0);
    let mut next = navigation(
        &mut d,
        &[
            ("Tiện ích", 11493),
            ("Thông báo", 434),
            ("Tài khoản", 7477),
            ("Cấu hình", 10200),
        ],
        active,
        251.,
        64.,
    )
    .filter(|&i| i != active)
    .map(|i| {
        if i == 0 {
            Action::BackToRoot
        } else {
            Action::OpenSubmenu(NAV[i])
        }
    });
    let entries = functions_submenu_entries(section, state, d.assets);
    let mut items: Vec<_> = entries
        .into_iter()
        .filter(|(_, _, a)| {
            !matches!(
                a,
                Action::OpenSubmenu(_) | Action::BackToRoot | Action::ChangeAccount
            )
        })
        .collect();
    let num = if section == Section::GameInfo {
        0
    } else {
        items.len()
    };
    let keys = if section == Section::GameInfo {
        items.len()
    } else {
        num
    };
    let (focus, activate) = d.ui.panel_ui.unified.keyboard_rows(keys + 1);
    let leave = box_at(14., 523., 264., 55.);
    let over = d.ui.capture_pointer(d.r(leave));
    d.button_face(leave, RED, over);
    d.icon(12845, 52., 549., 34.);
    d.button_text(box_at(73., 523., 188., 55.), "Đổi tài khoản", RED, 21.);
    let leave_rect = d.r(leave);
    if focus == Some(keys) {
        draw_keyboard_focus(leave_rect);
    }
    if d.ui.pointer_tapped(leave_rect) || (focus == Some(keys) && activate) {
        next = Some(Action::ChangeAccount);
    }
    match section {
        Section::Root => {
            heading(&mut d, 419, "Truy cập nhanh", 34., END);
            heading(&mut d, 420, "Hoạt động", 303., END);
        }
        Section::GameInfo => notices(&mut d, &items, focus),
        Section::Account => heading(&mut d, 419, "Tài khoản", 35., END),
        Section::Option => heading(&mut d, 419, "Cấu hình", 35., END),
    }
    if num > 0 {
        for (i, (label, _, action)) in items.drain(..).enumerate() {
            let a = if section == Section::Root {
                if i < 3 {
                    box_at(X + 241. * i as f32, 63., 230., 205.)
                } else {
                    let n = i - 3;
                    let wide = num == 6 && n == 2;
                    box_at(
                        X + 362. * (n % 2) as f32,
                        334. + (n / 2) as f32 * 126.,
                        if wide { W } else { 350. },
                        113.,
                    )
                }
            } else {
                box_at(X, 69. + i as f32 * 103., W, 93.)
            };
            let r = d.r(a);
            let over = d.ui.capture_pointer(r);
            if section == Section::Root && i < 3 {
                feature(&mut d, a, &label, i, over);
            } else if section == Section::Root {
                activity(&mut d, state, a, &label, action, over);
            } else {
                item(&mut d, state, a, &label, action, over);
            }
            if focus == Some(i) {
                draw_keyboard_focus(r);
            }
            if d.ui.pointer_tapped(r) || (focus == Some(i) && activate) {
                next = Some(action);
            }
        }
    }
    if let Some(action) = next {
        if matches!(action, Action::BackToRoot | Action::OpenSubmenu(_)) {
            d.ui.panel_ui.unified.keyboard.activate = false;
            if let Some((ROWS, _)) = d.ui.panel_ui.unified.keyboard.focus {
                d.ui.panel_ui.unified.keyboard.focus = Some((ROWS, 0));
            }
        }
        perform_function(d.ui, state, d.assets, d.net, action);
    }
}

fn sparkle(d: &Desk<'_>, x: f32, y: f32, size: f32) {
    let pt = d.p(x, y);
    for (w, h) in [(1., 0.23), (0.23, 1.)] {
        let x = vec2(size * d.u * w, 0.);
        let y = vec2(0., size * d.u * h);
        draw_triangle(pt - y, pt + x, pt + y, rgb(0xfff9ce));
        draw_triangle(pt - y, pt - x, pt + y, rgb(0xfff9ce));
    }
}

fn feature(d: &mut Desk<'_>, a: Rect, title: &str, i: usize, over: bool) {
    let (id, paint) = [(11493, BLUE), (12834, GREEN), (12180, ORANGE)][i];
    let x = a.x;
    let y = a.y;
    let mid = a.center().x;
    d.fill(a, 11., paint.0);
    d.fill(inset(a, 2.2), 8., 0xfffada);
    let frame = box_at(x + 4., y + 4., a.w - 8., a.h - 51.);
    clip(d.ui, Some(d.r(frame)));
    match i {
        0 => {
            d.layer("bg/b24", box_at(x, y - 12., 230., 169.));
            d.layer("bg/b02", box_at(x - 34., y + 89., 310., 88.));
        }
        1 => {
            d.layer("bg/b43", box_at(x, y, 230., 160.));
            d.layer("bg/b42", box_at(x - 4., y + 81., 245., 96.));
        }
        _ => {
            d.layer("bg/b83", box_at(x, y, 230., 158.));
            d.layer("bg/b82", box_at(x - 25., y + 84., 292., 95.));
        }
    }
    let origin = d.p(mid, y + 79.);
    for j in 0..14 {
        let angle = j as f32 * std::f32::consts::TAU / 14.;
        let outer = |off: f32| origin + Vec2::from_angle(angle + off) * 178. * d.u;
        draw_triangle(
            origin,
            outer(-0.093),
            outer(0.093),
            Color::from_rgba(255, 254, 214, 52),
        );
    }
    for (r, alpha) in [(68., 25), (60., 45), (53., 66)] {
        draw_circle(
            origin.x,
            origin.y,
            r * d.u,
            Color::from_rgba(255, 253, 190, alpha),
        );
    }
    let pos = d.p(mid, y + 137.);
    draw_ellipse(
        pos.x,
        pos.y,
        54. * d.u,
        7. * d.u,
        0.,
        Color::new(0.19, 0.1, 0.05, 0.26),
    );
    launcher(d, i, id, mid, y + 78., if over { 126. } else { 117. });
    for (ox, oy, r) in [
        (42., 45., 10.),
        (47., 102., 6.),
        (173., 28., 7.),
        (186., 76., 11.),
        (161., 125., 6.),
    ] {
        sparkle(d, x + ox, y + oy, r);
    }
    clip(d.ui, None);
    let btn = box_at(x + 1., a.bottom() - 55., a.w - 2., 54.);
    d.button_face(btn, paint, over);
    d.button_text(btn, title, paint, 23.);
}

fn activity(
    d: &mut Desk<'_>,
    state: &GameState,
    a: Rect,
    label: &str,
    action: Action,
    hover: bool,
) {
    let (id, blurb, ink) = match action {
        Action::OpenPanel(ActivePanel::Pet) => (9388, "Xem trạng thái".to_owned(), 0x9c3456),
        Action::OpenPanel(ActivePanel::CombatFlag) => {
            (2326, "Chọn cờ chiến đấu".to_owned(), 0x9b4711)
        }
        Action::ChangeZone => (2274, format!("Đang ở khu {}", state.map.zone_id), SKY),
        _ => (11743, "Trò chuyện toàn máy chủ".to_owned(), LEAF),
    };
    let y = a.center().y;
    d.well(a);
    if hover {
        d.fill(inset(a, 3.), 7., 0xffdfa3);
    }
    d.icon(id, a.x + 52., y, 61.);
    d.label(label, a.x + 99., y - 14., 22., a.w - 130., BROWN, 0);
    d.label(&blurb, a.x + 99., y + 16., 17.5, a.w - 135., ink, 0);
    arrow(d, a.right() - 22., y, 0xaf6a29);
}

fn item(d: &mut Desk<'_>, s: &GameState, a: Rect, caption: &str, action: Action, hover: bool) {
    let (id, label, hint, on) = match action {
        Action::OpenPanel(ActivePanel::CharacterStats) => {
            (7477, caption, "Chỉ số và nội tại", None)
        }
        Action::OpenPanel(ActivePanel::Friends) => (11047, caption, "Xem danh sách bạn bè", None),
        Action::OpenPanel(ActivePanel::Enemies) => (10710, caption, "Xem danh sách đối thủ", None),
        Action::OpenPanel(ActivePanel::LootHistory) => (12846, caption, "Vật phẩm đã nhặt", None),
        Action::OpenPanel(ActivePanel::PacketLog) => {
            (11570, caption, "Xem hoạt động kết nối", None)
        }
        Action::ToggleSound => (
            3781,
            "Âm thanh",
            "Âm thanh trong game",
            Some(s.sound.enabled),
        ),
        Action::ToggleLowGraphics => (
            13032,
            "Đồ họa thấp",
            "Giảm hiệu ứng hiển thị",
            Some(d.assets.low_graphics),
        ),
        Action::ToggleMobileMode => (
            10200,
            "Chế độ cảm ứng",
            "Hiện các nút điều khiển trên màn hình",
            Some(s.mod_config.mobile_mode),
        ),
        Action::ToggleClassicMenu => (
            11569,
            "Menu cổ điển",
            "Dùng giao diện menu đời cũ",
            Some(s.mod_config.classic_menu),
        ),
        Action::OpenPanel(ActivePanel::Xmap) => (5428, caption, "Chọn điểm đến trên bản đồ", None),
        _ => (11493, caption, "", None),
    };
    let y = a.center().y;
    d.well(a);
    if hover {
        d.fill(inset(a, 3.), 7., 0xffe8ad);
    }
    d.icon(id, a.x + 52., y, 56.);
    d.label(label, a.x + 103., y - 13., 23., 440., BROWN, 0);
    d.label(hint, a.x + 103., y + 15., 17.5, 437., 0x81542b, 0);
    if let Some(yes) = on {
        let rect = box_at(END - 129., y - 20., 102., 40.);
        let (edge, top, bottom) = if yes {
            (0x295c15, 0x3c962b, 0x6dcc3e)
        } else {
            (0x895735, 0xb48c65, 0xdbbb94)
        };
        d.fill(rect, 20., edge);
        shade(d.r(inset(rect, 1.8)), 19. * d.u, rgb(top), rgb(bottom));
        let cx = if yes {
            rect.right() - 21.
        } else {
            rect.x + 21.
        };
        d.circle(cx, y, 17.5, edge);
        d.circle(cx, y - 0.5, 16.5, 0xfffcf0);
        d.label(
            if yes { "Bật" } else { "Tắt" },
            if yes {
                rect.x + 32.
            } else {
                rect.right() - 32.
            },
            y,
            18.,
            47.,
            if yes { 0xffffff } else { 0x593315 },
            2,
        );
    } else {
        let btn = box_at(END - 130., y - 23., 104., 48.);
        d.button_face(
            btn,
            if action == Action::OpenPanel(ActivePanel::Xmap) {
                ORANGE
            } else {
                GOLD
            },
            hover,
        );
        d.button_text(
            btn,
            "Mở",
            if action == Action::OpenPanel(ActivePanel::Xmap) {
                ORANGE
            } else {
                GOLD
            },
            20.,
        );
    }
}

fn notices(d: &mut Desk<'_>, entries: &[(String, Color, Action)], focus: Option<usize>) {
    heading(d, 419, "Thông báo", 35., END);
    let area = d.r(box_at(X, 66., W + 9., 511.));
    let mut n = 0.;
    let mut rows = Vec::new();
    for (v, _, _) in entries {
        let wrapped = lines(d.ui, v, (W - 107.) * d.u, 19. * d.u, true);
        let h = (wrapped.len() as f32 * 25. + 27.).max(67.);
        rows.push((n, h, wrapped));
        n += h + 9.;
    }
    let ev = input(d.ui, false);
    let length = n * d.u;
    d.ui.panel_ui.list.update(area, length, false, ev);
    if let Some((top, h, _)) = focus.and_then(|n| rows.get(n)) {
        d.ui.panel_ui
            .list
            .reveal(*top * d.u, *h * d.u, area.h, length);
    }
    let off = d.ui.panel_ui.list.offset;
    clip(d.ui, Some(area));
    for (i, (top, h, wrapped)) in rows.iter().enumerate() {
        let y = 66. + top - off / d.u;
        if y + h < 66. || y > 577. {
            continue;
        }
        let a = box_at(X, y, W, *h);
        d.well(a);
        if focus == Some(i) {
            draw_keyboard_focus(d.r(a));
        }
        if i == 0 {
            d.fill(inset(a, 3.), 7., 0xffe39a);
        }
        d.icon(if i == 0 { 434 } else { 11570 }, X + 39., a.center().y, 40.);
        for (j, line) in wrapped.iter().enumerate() {
            d.label(
                line,
                X + 78.,
                a.center().y + (j as f32 - (wrapped.len() - 1) as f32 * 0.5) * 25.,
                19.,
                W - 107.,
                BROWN,
                0,
            );
        }
    }
    clip(d.ui, None);
    scrollbar(d.ui, area, off, length, d.u);
}
