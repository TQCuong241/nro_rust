//! Trading has its own two-column layout. A pending invite is only a HUD control.
use super::*;
use crate::{fleet_automation::is_item_server_tradeable, trade};

#[derive(Default, Clone, Copy, PartialEq)]
enum Dialog {
    #[default]
    None,
    Bag,
    Gold,
    Item(usize, bool),   // inventory slot, editing an existing selection
    Detail(bool, usize), // local column, row
    Cancel,
}

#[derive(Default)]
pub(super) struct TradeUi {
    dialog: Dialog,
    columns: [ScrollState; 2],
    reveal_selection: bool,
    bag: ScrollState,
    details: ScrollState,
    replace_number: bool,
    locked_at: Option<crate::clock::Instant>,
    error: &'static str,
}

fn inset(r: Rect, d: f32) -> Rect {
    Rect::new(r.x + d, r.y + d, r.w - 2. * d, r.h - 2. * d)
}
fn card(r: Rect, radius: f32, edge: f32, border: u32, fill: u32) {
    rounded(r, radius, rgb(border));
    rounded(inset(r, edge), radius - edge, rgb(fill));
}
fn gloss(r: Rect, radius: f32, top: u32, bottom: u32) {
    rounded(r, radius, rgb(bottom));
    rounded(
        Rect::new(r.x, r.y, r.w, r.h * 0.5 + radius * 0.45),
        radius * 0.65,
        rgb(top),
    );
    draw_rectangle(r.x, r.center().y, r.w, radius * 0.5, rgb(bottom));
    draw_line(
        r.x + radius,
        r.y + 1.,
        r.right() - radius,
        r.y + 1.,
        2.,
        Color::new(1., 1., 1., 0.48),
    );
}
fn frame(r: Rect) {
    rounded(Rect::new(r.x, r.y + 5., r.w, r.h), 24., rgb(0x40200f));
    card(r, 24., 4., 0x572708, 0xec942f);
    card(inset(r, 8.), 16., 3., 0x9b501b, 0xffe8ac);
}
fn trade_font(ui: &UiController, bold: bool) -> Option<&Font> {
    ui.panel_ui.trade_fonts[usize::from(bold)]
        .get_or_init(|| {
            let bytes: &[u8] = if bold {
                include_bytes!("../assets/fonts/Inter-Bold.ttf")
            } else {
                include_bytes!("../assets/fonts/Inter-Medium.ttf")
            };
            let mut font = macroquad::text::load_ttf_font_from_bytes(bytes).ok()?;
            font.set_filter(FilterMode::Linear);
            Some(Font::new(font))
        })
        .as_ref()
        .or_else(|| font(ui, bold))
}
fn width(ui: &UiController, value: &str, size: f32, bold: bool) -> f32 {
    width_with_font(value, size, trade_font(ui, bold))
}
fn label(ui: &UiController, s: &str, r: Rect, size: f32, bold: bool, color: u32, align: u8) {
    if s.is_empty() || r.w <= 0. {
        return;
    }
    let w = width(ui, s, size, bold);
    let numeric = s
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '×'));
    let f = if w > r.w {
        (size * r.w / w).max(if numeric { 0. } else { size * 0.78 })
    } else {
        size
    };
    let mut shortened = String::new();
    let s = if !numeric && w * f / size > r.w + 0.5 {
        let space = r.w - width(ui, "…", f, bold);
        for ch in s.chars() {
            shortened.push(ch);
            if width(ui, &shortened, f, bold) > space {
                shortened.pop();
                break;
            }
        }
        shortened.push('…');
        &shortened
    } else {
        s
    };
    let actual = width(ui, s, f, bold);
    let x = match align {
        1 => r.right() - actual,
        2 => r.center().x - actual * 0.5,
        _ => r.x,
    };
    let pos = snap_to_pixel(vec2(x, r.center().y + f * 0.36), ui.view.scale);
    draw_text_ex(
        s,
        pos.x,
        pos.y,
        TextParams {
            font: trade_font(ui, bold),
            font_size: FONT_RASTER_PX,
            font_scale: f / f32::from(FONT_RASTER_PX),
            color: rgb(color),
        },
    );
}
fn symbol(kind: &str, c: Vec2, s: f32, color: Color) {
    let p = |x: f32, y: f32| c + vec2(x, y) * s;
    let line = |a: Vec2, b: Vec2| {
        let t = (s * 0.13).max(1.55);
        draw_line(a.x, a.y, b.x, b.y, t, color);
        draw_circle(a.x, a.y, t * 0.5, color);
        draw_circle(b.x, b.y, t * 0.5, color);
    };
    match kind {
        "x" => {
            line(p(-0.29, -0.29), p(0.29, 0.29));
            line(p(0.29, -0.29), p(-0.29, 0.29))
        }
        "ok" => {
            line(p(-0.36, 0.), p(-0.1, 0.25));
            line(p(-0.1, 0.25), p(0.36, -0.28))
        }
        "plus" => {
            line(p(0., -0.34), p(0., 0.34));
            line(p(-0.34, 0.), p(0.34, 0.))
        }
        "next" => {
            line(p(-0.14, -0.28), p(0.14, 0.));
            line(p(0.14, 0.), p(-0.14, 0.28))
        }
        "swap" => {
            for d in [-1., 1.] {
                line(p(-0.38 * d, -0.21 * d), p(0.38 * d, -0.21 * d));
                line(p(0.38 * d, -0.21 * d), p(0.18 * d, -0.4 * d));
                line(p(0.38 * d, -0.21 * d), p(0.18 * d, -0.02 * d));
            }
        }
        "edit" => {
            line(p(-0.3, 0.3), p(0.23, -0.23));
            line(p(-0.19, 0.31), p(0.32, -0.2));
            line(p(0.32, -0.32), p(0.39, -0.25));
            line(p(0.1, 0.31), p(0.36, 0.31));
        }
        "lock" | "open" => {
            let x = if kind == "open" { 0.17 } else { 0. };
            draw_circle_lines(
                c.x + x * s,
                c.y - s * 0.13,
                0.215 * s,
                (0.15 * s).max(2.),
                color,
            );
            rounded(
                Rect::new(c.x - s * 0.34, c.y - s * 0.08, 0.68 * s, 0.51 * s),
                s * 0.09,
                color,
            );
        }
        _ => {}
    }
}
#[derive(Clone, Copy)]
enum Style {
    Normal,
    Green,
    Red,
    Off,
}

fn face_button(r: Rect, style: Style) {
    let (edge, top, bottom) = match style {
        Style::Green => (0x276516, 0x83d842, 0x53b62a),
        Style::Red => (0x87250a, 0xff7243, 0xdb3918),
        Style::Normal => (0x8b4614, 0xffe6ae, 0xffca74),
        Style::Off => (0x81735e, 0xcabea5, 0xaea18a),
    };
    let radius = (r.h * 0.24).min(14.);
    rounded(Rect::new(r.x, r.y + 2., r.w, r.h), radius, rgb(edge));
    rounded(r, radius, rgb(edge));
    gloss(inset(r, 2.5), radius - 2.5, top, bottom);
}
fn button(ui: &UiController, r: Rect, style: Style, icon: &str, name: &str) -> bool {
    face_button(r, style);
    let color = if matches!(style, Style::Normal) {
        0x773b11
    } else {
        0xffffff
    };
    let size = (r.h * 0.4).min(21.);
    let mut area = inset(r, 5.);
    if !icon.is_empty() {
        let w = if name.is_empty() {
            0.
        } else {
            (width(ui, name, size, true) + 8.).min(r.w - 2. * size)
        };
        let pos = vec2(r.center().x - w * 0.5, r.center().y);
        symbol(icon, pos, (r.h * 0.59).min(27.), rgb(color));
        if !name.is_empty() {
            area.x = pos.x + size * 0.95;
            area.w = w;
        }
    }
    if !name.is_empty() {
        if !matches!(style, Style::Normal) {
            label(
                ui,
                name,
                Rect::new(area.x, area.y + 1.5, area.w, area.h),
                size,
                true,
                0x5d512e,
                2,
            );
        }
        label(ui, name, area, size, true, color, 2);
    }
    !matches!(style, Style::Off) && ui.pointer_tapped(r)
}

fn sprite(ui: &UiController, assets: &mut AssetStore, net: &mut NetworkSession, id: i16, r: Rect) {
    if id < 0 {
        return;
    }
    if let Some(image) = assets.get_or_load_small_image(id) {
        let native = vec2(image.width, image.height);
        let size = native * (r.w / native.x).min(r.h / native.y);
        let pos = snap_to_pixel(r.center() - size * 0.5, ui.view.scale);
        draw_texture_ex(
            &image.texture,
            pos.x,
            pos.y,
            WHITE,
            DrawTextureParams {
                source: Some(inset(image.source, 0.35)),
                dest_size: Some(size),
                ..Default::default()
            },
        );
    } else if assets.take_missing_icon_request(i32::from(id)) {
        net.send(build_request_icon(i32::from(id)));
    }
}
fn avatar(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    id: Option<i32>,
    c: Vec2,
    d: f32,
) {
    let head = match id {
        None => Some(state.effective_player_head()),
        Some(id) => state.remote_players.get(&id).map(|p| p.head),
    };
    let icon = head
        .and_then(|h| state.head_avatars.get(&h))
        .copied()
        .filter(|i| *i >= 0);
    draw_circle(
        c.x,
        c.y,
        d * 0.5,
        rgb(if id.is_none() { 0x9d4e15 } else { 0x176579 }),
    );
    draw_circle(
        c.x,
        c.y,
        d * 0.5 - 2.,
        rgb(if id.is_none() { 0xfff3d7 } else { 0xd6f6fc }),
    );
    let r = Rect::new(c.x - d * 0.54, c.y - d * 0.57, d * 1.08, d * 1.04);
    if let Some(icon) = icon {
        sprite(ui, assets, net, icon, r)
    } else {
        symbol("swap", c, d * 0.64, rgb(0x8d410b))
    }
}

pub(in crate::render) fn draw_trade_invite(
    ui: &UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    id: i32,
    top: f32,
) -> f32 {
    let portrait = ui.view.width < ui.view.height;
    let compact = portrait || ui.view.height <= 540.;
    let scale = if portrait {
        (ui.view.width / 390.).clamp(1., 2.1)
    } else {
        1.
    };
    let d = scale * if compact { 40. } else { 44. };
    let name = trade::player_name(state, id);
    let name_w = width(ui, &name, 16., true).clamp(if compact { 103. } else { 116. }, 160.);
    let w = d * 3. + (name_w + 42.) * scale;
    let r = Rect::new(
        ui.view.width - w - 10. * scale,
        top + 2.,
        w,
        d + 18. * scale,
    );
    ui.capture_pointer(r);
    rounded(Rect::new(r.x, r.y + 2., r.w, r.h), 14., rgb(0x54250b));
    card(r, 14., 2., 0x602e0e, 0xef9b34);
    rounded(inset(r, 4.), 10., rgb(0xffebbb));
    avatar(
        ui,
        state,
        assets,
        net,
        Some(id),
        vec2(r.x + 10. * scale + d / 2., r.center().y),
        d,
    );
    let msg = Rect::new(
        r.x + d + 18. * scale,
        r.center().y - 20. * scale,
        name_w * scale,
        21. * scale,
    );
    label(ui, &name, msg, 16.5 * scale, true, 0x095f78, 0);
    label(
        ui,
        "mời bạn giao dịch",
        Rect::new(msg.x, msg.bottom(), msg.w, 17. * scale),
        13. * scale,
        false,
        0x5a3212,
        0,
    );
    let yes = Rect::new(r.right() - d - 9. * scale, r.y + 8. * scale, d, d);
    let no = Rect::new(yes.x - d - 8. * scale, yes.y, d, d);
    for (b, style, icon) in [(no, Style::Red, "x"), (yes, Style::Green, "ok")] {
        face_button(b, style);
        symbol(icon, b.center(), d * 0.58, WHITE);
    }
    // Ignore the release of a gesture that was already in progress on arrival.
    if state
        .trade
        .invite_received_at
        .is_none_or(|at| at.elapsed().as_millis() >= 180)
    {
        if crate::mobile_touch::non_analog_tap_in_rect(ui, state, no, true).1 {
            trade::cancel(state, net)
        } else if crate::mobile_touch::non_analog_tap_in_rect(ui, state, yes, true).1 {
            trade::accept_invite(state, net)
        }
    }
    r.bottom() + 8.
}

fn heading(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    r: Rect,
    title: &str,
    gold: Option<i64>,
) -> bool {
    rounded(r, 12., rgb(0x93420d));
    gloss(inset(r, 3.), 9., 0xffa324, 0xe67510);
    let d = (r.h * 0.65).min(46.);
    let x = Rect::new(r.right() - d - 10., r.center().y - d * 0.5 - 1., d, d);
    let mut left = r.x + 15.;
    let mut right = x.x - 8.;
    let small = r.w < 500.;
    if let Some(gold) = gold {
        let size = if small { 26. } else { 47. };
        sprite(
            ui,
            assets,
            net,
            422,
            Rect::new(left, r.center().y - size * 0.5, size, size),
        );
        left += size + if small { 5. } else { 14. };
        let balance = format_number_vi(gold);
        let w = if small {
            (width(ui, &balance, 13., true) + 36.).min(r.w * 0.45)
        } else {
            width(ui, &balance, 21., true) + 192.
        };
        let fund = Rect::new(right - w, r.y + r.h * 0.19, w, r.h * 0.62);
        rounded(fund, fund.h * 0.5, rgb(0xa3460a));
        let coin = if small { 18. } else { 30. };
        sprite(
            ui,
            assets,
            net,
            930,
            Rect::new(fund.x + 8., fund.center().y - coin / 2., coin, coin),
        );
        if !small {
            label(
                ui,
                "Vàng của bạn",
                Rect::new(fund.x + 48., fund.y, 125., fund.h),
                17.,
                true,
                0xfff0c5,
                0,
            );
        }
        label(
            ui,
            &balance,
            Rect::new(fund.x + coin + 12., fund.y, w - coin - 20., fund.h),
            if small { 13. } else { 21. },
            true,
            0xfff9e2,
            1,
        );
        right = fund.x - 6.;
    }
    let mut area = Rect::new(left, r.y, right - left, r.h);
    let size = if small {
        19.
    } else if gold.is_some() {
        34.
    } else {
        26.
    };
    area.y += 2.;
    label(ui, title, area, size, true, 0x933d0a, 0);
    area.y -= 2.;
    label(ui, title, area, size, true, 0xfffbea, 0);
    button(ui, x, Style::Red, "x", "")
}

fn show_item(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    item: &ItemEntry,
    r: Rect,
) {
    let Some(template) = state.item_templates.get(&item.template_id) else {
        return;
    };
    let (edge, bg) = match template.item_type {
        0..=4 => (0x9667c5, 0xf1dfff),
        12 | 27 => (0xd09943, 0xffe7aa),
        30 | 31 => (0xdc8072, 0xffcfc4),
        _ => (0x5a9bcc, 0xd3ecff),
    };
    card(r, r.w * 0.19, 2., edge, bg);
    sprite(ui, assets, net, template.icon_id, inset(r, r.w * 0.1));
}
fn item_name(state: &GameState, item: &ItemEntry) -> String {
    let mut s = state.item_templates.get(&item.template_id).map_or_else(
        || format!("Vật phẩm #{}", item.template_id),
        |t| t.name.clone(),
    );
    if let Some(o) = item
        .options
        .iter()
        .find(|o| o.option_id == 72 && o.param > 0)
    {
        s.push_str(&format!(" [+{}]", o.param));
    }
    s
}
fn stat(state: &GameState, opt: &crate::state::ItemOptionValue) -> String {
    let s = state.format_option(opt);
    if let Some((key, num)) = s.split_once('+') {
        if let Ok(n) = num.trim().parse::<i64>() {
            return format!("{} +{}", key.trim_end(), format_number_vi(n));
        }
        return format!("{} +{}", key.trim_end(), num.trim_start());
    }
    s
}
fn offered_item(state: &GameState, mine: bool, index: usize) -> Option<&ItemEntry> {
    if mine {
        state
            .trade
            .my_items
            .iter()
            .chain(&state.trade.draft_items)
            .nth(index)
            .map(|(_, item)| item)
    } else {
        state.trade.partner_items.get(index)
    }
}
fn item_row(
    ui: &UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    r: Rect,
    item: &ItemEntry,
    peer: bool,
    bag: bool,
) {
    let small = r.w < 240.;
    let tint = if peer { 0x08647c } else { 0x973d0c };
    let (line, bg) = if peer {
        (0x91cbd2, 0xf8fffe)
    } else {
        (0xe9b66b, 0xfffaec)
    };
    card(r, if small { 9. } else { 12. }, 2., line, bg);
    let title = item_name(state, item);
    let q = format!("×{}", format_number_vi(item.quantity));
    let info = if bag {
        format!("Trong túi {q}")
    } else if let Some(opt) = item.options.iter().find(|o| o.option_id != 72) {
        stat(state, opt)
    } else {
        state
            .item_templates
            .get(&item.template_id)
            .map(|t| t.description.lines().next().unwrap_or_default().to_owned())
            .filter(|t| !t.is_empty() && t != "VPSK")
            .unwrap_or_else(|| "Xem chi tiết".to_owned())
    };
    let ink = if !bag && !item.options.is_empty() {
        0x207033
    } else {
        0x795139
    };
    if small {
        let icon = Rect::new(r.x + 8., r.y + 6., 36., 36.);
        show_item(ui, state, assets, net, item, icon);
        label(
            ui,
            &q,
            Rect::new(icon.right() + 3., icon.y, r.w - 56., icon.h),
            15.,
            true,
            tint,
            2,
        );
        label(
            ui,
            &title,
            Rect::new(r.x + 5., r.y + 43., r.w - 10., 21.),
            13.5,
            true,
            0x472916,
            2,
        );
        label(
            ui,
            &info,
            Rect::new(r.x + 5., r.y + 64., r.w - 10., 16.),
            12.,
            false,
            ink,
            2,
        );
        return;
    }
    let d = (r.h - 18.).min(56.);
    let icon = Rect::new(r.x + 10., r.center().y - d / 2., d, d);
    show_item(ui, state, assets, net, item, icon);
    let mut right = r.right() - 30.;
    if !bag {
        let w = width(ui, &q, 20., true).min(r.w * 0.45);
        label(
            ui,
            &q,
            Rect::new(right - w, r.y, w, r.h),
            20.,
            true,
            tint,
            1,
        );
        right -= w + 9.;
    }
    let name = Rect::new(
        icon.right() + 11.,
        r.center().y - 24.,
        right - icon.right() - 11.,
        25.,
    );
    label(
        ui,
        &title,
        name,
        if bag { 17. } else { 20. },
        true,
        0x472916,
        0,
    );
    label(
        ui,
        &info,
        Rect::new(name.x, name.bottom() + 2., name.w, 20.),
        if bag { 15. } else { 16. },
        !bag,
        ink,
        0,
    );
    symbol("next", vec2(r.right() - 16., r.center().y), 17., rgb(tint));
}

fn column(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    r: Rect,
    mine: bool,
    phone: bool,
) -> Dialog {
    let t = &state.trade;
    let (edge, wash, paper, tone, band) = if mine {
        (0xb0661a, 0xffdf99, 0xfff3d7, 0x973d0c, 0xffc664)
    } else {
        (0x287887, 0xc2f0f8, 0xeffbf8, 0x08647c, 0x83d6e5)
    };
    let name = if mine {
        &state.player.name
    } else {
        &t.partner_name
    };
    let locked = if mine { t.my_locked } else { t.partner_locked };
    let edit = mine && trade::manual_editable(state);
    let hidden = !mine && !locked;
    let mut choice = Dialog::None;
    let p = if phone { 6. } else { 13. };
    let short = phone && r.h < 510.;
    let header_h = if short {
        66.
    } else if phone {
        126.
    } else {
        88.
    };
    card(r, 15., 2.5, edge, paper);
    let header = Rect::new(r.x + 2.5, r.y + 2.5, r.w - 5., header_h);
    rounded(header, 12., rgb(wash));
    let (a, b) = (rgb(wash), rgb(band));
    let step = (header.h - 12.) / 32.;
    for i in 0..32 {
        let f = (i + 1) as f32 / 32.;
        draw_rectangle(
            header.x,
            header.y + 12. + step * i as f32,
            header.w,
            step,
            Color::new(
                a.r + (b.r - a.r) * f,
                a.g + (b.g - a.g) * f,
                a.b + (b.b - a.b) * f,
                1.,
            ),
        );
    }
    draw_rectangle(header.x, header.bottom() - 2., header.w, 2., rgb(edge));
    let status = if mine && t.my_confirmed {
        "Đã xác nhận"
    } else if locked {
        "Đã khóa"
    } else {
        "Đang chọn"
    };
    let font_size = if phone { 12. } else { 16. };
    let bw = width(ui, status, font_size, true) + if phone { 41. } else { 50. };
    let badge = if phone {
        Rect::new(r.center().x - bw / 2., header.bottom() - 34., bw, 26.)
    } else {
        Rect::new(r.right() - p - bw, header.center().y - 18., bw, 36.)
    };
    let id = if mine { None } else { t.partner_id };
    if phone {
        if !short {
            avatar(
                ui,
                state,
                assets,
                net,
                id,
                vec2(r.center().x, header.y + 31.),
                46.,
            )
        }
        label(
            ui,
            name,
            Rect::new(header.x + 6., badge.y - 31., header.w - 12., 28.),
            18.,
            true,
            tone,
            2,
        );
    } else {
        avatar(
            ui,
            state,
            assets,
            net,
            id,
            vec2(r.x + 48., header.center().y),
            64.,
        );
        label(
            ui,
            name,
            Rect::new(r.x + 92., header.y, badge.x - r.x - 99., header.h),
            26.,
            true,
            tone,
            0,
        );
    }
    let (stroke, bgf, fg) = if locked {
        (0x44954a, 0xdff8c4, 0x1c6522)
    } else {
        (0xcb7618, 0xfff1bf, 0x86400d)
    };
    card(badge, badge.h * 0.5, 1.5, stroke, bgf);
    symbol(
        if locked { "lock" } else { "open" },
        vec2(badge.x + badge.h * 0.56, badge.center().y),
        font_size * 1.16,
        rgb(fg),
    );
    label(
        ui,
        status,
        Rect::new(badge.x + badge.h, badge.y, badge.w - badge.h - 7., badge.h),
        font_size,
        true,
        fg,
        0,
    );
    let wallet = Rect::new(
        r.x + p,
        header.bottom(),
        r.w - 2. * p,
        if short { 54. } else { 64. },
    );
    let gold = if hidden {
        "—".to_owned()
    } else {
        format_number_vi(if mine { t.my_gold } else { t.partner_gold })
    };
    let d = if phone { 21. } else { 36. };
    let c = if phone {
        vec2(r.center().x - 44., wallet.y + 16.)
    } else {
        vec2(wallet.x + 25., wallet.center().y)
    };
    sprite(
        ui,
        assets,
        net,
        930,
        Rect::new(c.x - d / 2., c.y - d / 2., d, d),
    );
    let cap = Rect::new(
        c.x + d * 0.7,
        c.y - 13.,
        if phone { 74. } else { 100. },
        26.,
    );
    label(
        ui,
        if mine { "Vàng đưa" } else { "Vàng nhận" },
        cap,
        if phone { 13. } else { 17. },
        true,
        tone,
        0,
    );
    let right = wallet.right() - if edit { 49. } else { 5. };
    let amount = if phone {
        Rect::new(wallet.x, wallet.y + 27., wallet.w, wallet.h - 30.)
    } else {
        Rect::new(cap.right(), wallet.y, right - cap.right(), wallet.h)
    };
    label(
        ui,
        &gold,
        amount,
        if phone { 16. } else { 23. },
        true,
        0x57310f,
        if phone { 2 } else { 1 },
    );
    if edit {
        let d = if phone { 21. } else { 34. };
        let pen = Rect::new(wallet.right() - d - 3., c.y - d / 2., d, d);
        card(pen, 6., 1.5, 0xc78531, 0xffdf8a);
        symbol("edit", pen.center(), d * 0.66, rgb(0x8d410b));
        if ui.pointer_tapped(wallet) {
            choice = Dialog::Gold
        }
    }
    draw_line(
        wallet.x,
        wallet.bottom(),
        wallet.right(),
        wallet.bottom(),
        2.,
        rgb(if mine { 0xe9b66b } else { 0x91cbd2 }),
    );
    let mut bottom = r.bottom() - p;
    if edit {
        let h = if phone { 45. } else { 55. };
        let add = Rect::new(wallet.x, bottom - h, wallet.w, h);
        card(add, 11., 2., 0xbd741b, 0xffedbc);
        for y in [add.y, add.bottom() - 2.] {
            let mut x = add.x + 14.;
            while x < add.right() - 18. {
                draw_rectangle(x, y, 5., 2., rgb(0xffedbc));
                x += 14.;
            }
        }
        let fs = if phone { 13. } else { 19. };
        let w = width(ui, "Thêm vật phẩm", fs, true);
        let left = add.center().x - (w + fs * 1.5) * 0.5;
        symbol(
            "plus",
            vec2(left + fs * 0.5, add.center().y),
            fs * 1.2,
            rgb(0x83400e),
        );
        label(
            ui,
            "Thêm vật phẩm",
            Rect::new(left + fs * 1.5, add.y, w + 1., add.h),
            fs,
            true,
            0x83400e,
            0,
        );
        if ui.pointer_tapped(add) {
            choice = Dialog::Bag
        }
        bottom = add.y - 6.;
    }
    let area = Rect::new(
        wallet.x,
        wallet.bottom() + 6.,
        wallet.w,
        bottom - wallet.bottom() - 6.,
    );
    let count = if mine {
        t.draft_items.len() + t.my_items.len()
    } else {
        t.partner_items.len()
    };
    if hidden || count == 0 {
        let msg = if hidden {
            format!("Chờ {} khóa giao dịch", t.partner_name)
        } else {
            "Chưa có vật phẩm".to_owned()
        };
        let fs = if phone { 14. } else { 18. };
        let rows = lines(ui, &msg, area.w - 18., fs, true);
        for (i, s) in rows.iter().enumerate() {
            label(
                ui,
                s,
                Rect::new(
                    area.x,
                    area.center().y + (i as f32 - rows.len() as f32 * 0.5) * fs * 1.5,
                    area.w,
                    fs * 1.5,
                ),
                fs,
                true,
                tone,
                2,
            )
        }
        return choice;
    }
    let step = if phone {
        90.
    } else if edit && count >= 3 {
        area.h / 3.
    } else {
        (area.h / 3.).clamp(82., 91.)
    };
    let len = count as f32 * step;
    let ptr = input(ui, false);
    let reveal = mine && std::mem::take(&mut ui.panel_ui.trade.reveal_selection);
    let scroll = &mut ui.panel_ui.trade.columns[usize::from(!mine)];
    if reveal {
        scroll.reveal(len - step, step, area.h, len);
    }
    let click = scroll.update(area, len, false, ptr);
    let offset = scroll.offset;
    clip(ui, Some(area));
    for i in 0..count {
        let row = Rect::new(
            area.x,
            area.y + step * i as f32 - offset + 2.,
            area.w - if len > area.h + 0.5 { 7. } else { 0. },
            step - 6.,
        );
        if !area.overlaps(&row) {
            continue;
        }
        if let Some(item) = offered_item(state, mine, i) {
            item_row(ui, state, assets, net, row, item, !mine, false);
            if click.is_some_and(|p| row.contains(p)) {
                choice = if edit {
                    Dialog::Item(t.draft_items[i].0 as usize, true)
                } else {
                    Dialog::Detail(mine, i)
                }
            }
        }
    }
    clip(ui, None);
    scrollbar(ui, area, offset, len, 1.);
    choice
}

fn open(ui: &mut UiController, state: &mut GameState, dialog: Dialog) {
    let panel = &mut ui.panel_ui;
    panel.trade.dialog = dialog;
    panel.trade.details = Default::default();
    panel.trade_amount_focused = false;
    panel.trade_amount_input.clear();
    panel.trade_item_slot = None;
    panel.trade.error = "";
    panel.trade.replace_number = true;
    match dialog {
        Dialog::Item(slot, edit) => {
            panel.trade_item_slot = Some(slot);
            let n = if edit {
                state
                    .trade
                    .draft_items
                    .iter()
                    .find(|(i, _)| *i as usize == slot)
                    .map_or(1, |(_, item)| item.quantity)
            } else {
                1
            };
            panel.trade_amount_input = n.to_string();
        }
        Dialog::Gold => panel.trade_amount_input = state.trade.my_gold.to_string(),
        _ => {}
    }
    if state.mobile_touch.os_keyboard_open {
        crate::mobile_touch::dismiss_os_keyboard(state)
    }
}
fn back(ui: &mut UiController, state: &mut GameState) {
    let next = match ui.panel_ui.trade.dialog {
        Dialog::None => Dialog::Cancel,
        Dialog::Item(_, false) => Dialog::Bag,
        _ => Dialog::None,
    };
    open(ui, state, next)
}
fn popup(
    ui: &UiController,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    title: &str,
    w: f32,
    h: f32,
) -> (Rect, bool) {
    draw_rectangle(
        0.,
        0.,
        ui.view.width,
        ui.view.height,
        Color::new(0.07, 0.06, 0.13, 0.63),
    );
    let w = w.min(ui.view.width - 16.);
    let h = h.min(ui.view.height - 24.);
    let r = Rect::new((ui.view.width - w) / 2., (ui.view.height - h) / 2., w, h);
    frame(r);
    let inside = inset(r, 17.);
    let top = Rect::new(
        inside.x,
        inside.y,
        inside.w,
        if w < 500. { 51. } else { 62. },
    );
    let x = heading(ui, assets, net, top, title, None);
    (
        Rect::new(
            inside.x,
            top.bottom() + 10.,
            inside.w,
            inside.bottom() - top.bottom() - 10.,
        ),
        x,
    )
}
fn footer(r: Rect) -> (Rect, Rect) {
    let w = (r.w - 12.) * 0.5;
    let a = Rect::new(r.x, r.bottom() - 54., w, 50.);
    (a, Rect::new(a.right() + 12., a.y, a.w, a.h))
}
fn bag(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let (r, x) = popup(ui, assets, net, "Chọn vật phẩm", 668., 610.);
    let area = Rect::new(r.x, r.y, r.w, r.h - 65.);
    let items: Vec<_> = state
        .player
        .inventory
        .iter()
        .enumerate()
        .take(128)
        .filter_map(|(slot, v)| {
            let item = v.as_ref()?;
            (is_item_server_tradeable(item, state)
                && !state
                    .trade
                    .draft_items
                    .iter()
                    .any(|(s, _)| *s as usize == slot))
            .then_some((slot, item))
        })
        .collect();
    let n: usize = if r.w < 500. { 1 } else { 2 };
    let len = items.len().div_ceil(n) as f32 * 78.;
    let ptr = input(ui, false);
    let scroll = &mut ui.panel_ui.trade.bag;
    let click = scroll.update(area, len, false, ptr);
    let offset = scroll.offset;
    let mut pick = None;
    let w = (area.w - 6.) / n as f32;
    clip(ui, Some(area));
    if items.is_empty() {
        label(
            ui,
            "Không còn vật phẩm có thể giao dịch",
            area,
            17.,
            true,
            0x73401d,
            2,
        )
    }
    for (i, (slot, item)) in items.iter().enumerate() {
        let row = Rect::new(
            area.x + (i % n) as f32 * w,
            area.y + (i / n) as f32 * 78. - offset,
            w - 6.,
            72.,
        );
        if !row.overlaps(&area) {
            continue;
        }
        item_row(ui, state, assets, net, row, item, false, true);
        if click.is_some_and(|p| row.contains(p)) {
            pick = Some(*slot)
        }
    }
    clip(ui, None);
    scrollbar(ui, area, offset, len, 1.);
    if button(
        ui,
        Rect::new(r.x, r.bottom() - 54., r.w, 50.),
        Style::Normal,
        "",
        "Quay lại",
    ) || x
    {
        back(ui, state);
    } else if let Some(slot) = pick {
        open(ui, state, Dialog::Item(slot, false))
    }
}

fn number(ui: &mut UiController, state: &mut GameState, r: Rect, min: i64, max: i64) {
    let d = if r.w < 400. { 38. } else { 47. };
    let less = Rect::new(r.x, r.y, d, r.h);
    let all = Rect::new(r.right() - d * 1.9, r.y, d * 1.9, r.h);
    let more = Rect::new(all.x - 7. - d, r.y, d, r.h);
    let field = Rect::new(less.right() + 6., r.y, more.x - less.right() - 12., r.h);
    if ui.pointer_tapped(field) {
        ui.panel_ui.trade_amount_focused = true;
        ui.panel_ui.trade.replace_number = true;
        crate::mobile_touch::reopen_os_keyboard(state);
    }
    if ui.panel_ui.trade_amount_focused && ui.input_enabled.get() {
        let panel = &mut ui.panel_ui;
        while let Some(ch) = get_char_pressed() {
            if ch == crate::text_edit::IME_BACKSPACE_CHAR {
                panel.trade_amount_input.pop();
            } else if ch.is_ascii_digit() {
                if panel.trade.replace_number || panel.trade_amount_input == "0" {
                    panel.trade_amount_input.clear()
                }
                if panel.trade_amount_input.len() < 19 {
                    panel.trade_amount_input.push(ch)
                }
            } else {
                continue;
            }
            panel.trade.replace_number = false;
            panel.trade.error = "";
        }
        if is_key_pressed(KeyCode::Backspace) {
            panel.trade_amount_input.pop();
            panel.trade.replace_number = false;
            panel.trade.error = ""
        }
    }
    let current = ui.panel_ui.trade_amount_input.parse::<i64>().unwrap_or(min);
    let step = if min == 0 { 100_000 } else { 1 };
    let change = if button(ui, less, Style::Normal, "", "−") {
        Some(current.saturating_sub(step))
    } else if button(ui, more, Style::Normal, "plus", "") {
        Some(current.saturating_add(step))
    } else if button(ui, all, Style::Normal, "", "Tất cả") {
        Some(max)
    } else {
        None
    };
    if let Some(v) = change {
        ui.panel_ui.trade_amount_input = v.clamp(min, max).to_string();
        ui.panel_ui.trade.error = "";
        ui.panel_ui.trade.replace_number = true;
    }
    let focused = ui.panel_ui.trade_amount_focused;
    card(
        field,
        10.,
        2.,
        if focused { 0x327422 } else { 0xb56b23 },
        0xffffff,
    );
    let raw = &ui.panel_ui.trade_amount_input;
    let value = raw
        .parse()
        .map(format_number_vi)
        .unwrap_or_else(|_| raw.clone());
    let f = ((field.w - 8.) * 22. / width(ui, &value, 22., true).max(1.)).min(22.);
    label(ui, &value, inset(field, 3.), f, true, 0x4f2c0d, 2);
    if focused && state.tick % 60 < 35 {
        let x = field.center().x + width(ui, &value, f, true) * 0.5 + 1.;
        draw_line(x, field.y + 10., x, field.bottom() - 10., 2., rgb(0x327422))
    }
}
fn details(
    ui: &mut UiController,
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    item: Option<&ItemEntry>,
    r: Rect,
) {
    let mut desc = Vec::new();
    let title = if let Some(item) = item {
        if let Some(t) = state.item_templates.get(&item.template_id) {
            desc.extend(
                lines(ui, &t.description, r.w - 40., 16., false)
                    .into_iter()
                    .filter(|s| !s.is_empty()),
            );
        }
        for opt in &item.options {
            desc.extend(lines(ui, &stat(state, opt), r.w - 40., 16., false));
        }
        item_name(state, item)
    } else {
        "Vàng giao dịch".to_owned()
    };
    let length = 132. + desc.len() as f32 * 23.;
    let ptr = input(ui, false);
    ui.panel_ui.trade.details.update(r, length, false, ptr);
    let off = ui.panel_ui.trade.details.offset;
    let y = r.y - off + (r.h - length).max(0.) / 2.;
    clip(ui, Some(r));
    let icon = Rect::new(r.center().x - 38., y + 10., 76., 76.);
    if let Some(it) = item {
        show_item(ui, state, assets, net, it, icon)
    } else {
        card(icon, 13., 2., 0xd09943, 0xffe7aa);
        sprite(ui, assets, net, 930, inset(icon, 7.))
    }
    label(
        ui,
        &title,
        Rect::new(r.x + 10., y + 91., r.w - 20., 34.),
        23.,
        true,
        0x472916,
        2,
    );
    for (i, line) in desc.iter().enumerate() {
        label(
            ui,
            line,
            Rect::new(r.x + 12., y + 126. + i as f32 * 23., r.w - 24., 23.),
            16.,
            false,
            0x236329,
            2,
        )
    }
    clip(ui, None);
    scrollbar(ui, r, off, length, 1.);
}

fn dialog(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    mode: Dialog,
) {
    let (title, item, amount, edit, readonly) = match mode {
        Dialog::Bag => return bag(ui, state, assets, net),
        Dialog::Cancel => {
            let (r, x) = popup(ui, assets, net, "Hủy giao dịch?", 535., 297.);
            let (a, b) = footer(r);
            let inner = Rect::new(r.x, r.y, r.w, r.h - 68.);
            card(inner, 13., 2., 0xbf782f, 0xfff4d7);
            for (i, s) in [
                "Vàng và vật phẩm đã chọn",
                "sẽ được giữ lại trong hành trang.",
            ]
            .iter()
            .enumerate()
            {
                label(
                    ui,
                    s,
                    Rect::new(
                        r.x + 5.,
                        inner.center().y - 29. + i as f32 * 29.,
                        r.w - 10.,
                        29.,
                    ),
                    18.,
                    false,
                    0x4d2b19,
                    2,
                );
            }
            if x || button(ui, a, Style::Normal, "", "Quay lại") {
                back(ui, state);
                return;
            }
            if button(ui, b, Style::Red, "", "Hủy giao dịch") {
                trade::cancel(state, net)
            }
            return;
        }
        Dialog::Gold => (
            "Đưa vàng".to_owned(),
            None,
            state.player.gold.max(0),
            false,
            false,
        ),
        Dialog::Item(slot, edit) => {
            let Some(item) = state
                .player
                .inventory
                .get(slot)
                .and_then(Option::as_ref)
                .filter(|it| it.quantity > 0)
            else {
                if edit {
                    trade::select_item(state, slot, 0);
                }
                open(ui, state, Dialog::None);
                return;
            };
            (
                (if edit {
                    "Sửa vật phẩm"
                } else {
                    "Thêm vật phẩm"
                })
                .to_owned(),
                Some(item.clone()),
                item.quantity,
                edit,
                false,
            )
        }
        Dialog::Detail(mine, index) => {
            let Some(item) = offered_item(state, mine, index) else {
                back(ui, state);
                return;
            };
            let owner = if mine {
                &state.player.name
            } else {
                &state.trade.partner_name
            };
            (
                format!("Vật phẩm của {owner}"),
                Some(item.clone()),
                item.quantity,
                false,
                true,
            )
        }
        Dialog::None => return,
    };
    let gold = item.is_none();
    let field = !readonly && (gold || amount > 1);
    let (r, x) = popup(
        ui,
        assets,
        net,
        &title,
        546.,
        if gold { 457. } else { 540. },
    );
    let (a, b) = footer(r);
    let inner = Rect::new(r.x, r.y, r.w, r.h - 66.);
    card(inner, 14., 2., 0xbf782f, 0xfff4d7);
    let error = !ui.panel_ui.trade.error.is_empty();
    let mut bottom = inner.bottom() - 12.;
    if error {
        bottom -= 27.;
        label(
            ui,
            ui.panel_ui.trade.error,
            Rect::new(inner.x + 5., bottom, inner.w - 10., 27.),
            16.,
            true,
            0xa32919,
            2,
        );
    }
    if field {
        bottom -= 52.;
        number(
            ui,
            state,
            Rect::new(inner.x + 12., bottom, inner.w - 24., 48.),
            if gold { 0 } else { 1 },
            amount,
        );
    }
    bottom -= 39.;
    let caption = if gold {
        "Số dư "
    } else if readonly {
        "Số lượng ×"
    } else {
        "Trong túi ×"
    };
    label(
        ui,
        &format!("{caption}{}", format_number_vi(amount)),
        Rect::new(inner.x + 8., bottom, inner.w - 16., 37.),
        19.,
        true,
        0x7b4926,
        2,
    );
    details(
        ui,
        state,
        assets,
        net,
        item.as_ref(),
        Rect::new(
            inner.x + 5.,
            inner.y + 6.,
            inner.w - 10.,
            bottom - inner.y - 6.,
        ),
    );
    if readonly {
        if x || button(ui, Rect::new(a.x, a.y, r.w, a.h), Style::Normal, "", "Đóng") {
            back(ui, state)
        }
        return;
    }
    let left = button(
        ui,
        a,
        if edit { Style::Red } else { Style::Normal },
        "",
        if edit { "Bỏ món" } else { "Quay lại" },
    );
    let submit = button(
        ui,
        b,
        Style::Green,
        "ok",
        if gold {
            "Đưa vàng"
        } else if edit {
            "Lưu"
        } else {
            "Đưa đồ"
        },
    );
    if x || left && !edit {
        back(ui, state);
        return;
    }
    if !submit && !left {
        return;
    }
    let result = if left {
        trade::select_item(state, ui.panel_ui.trade_item_slot.unwrap(), 0)
    } else {
        let Ok(n) = ui.panel_ui.trade_amount_input.parse::<i64>() else {
            ui.panel_ui.trade.error = "Hãy nhập số hợp lệ";
            return;
        };
        if n > amount || (!gold && n < 1) {
            ui.panel_ui.trade.error = "Số lượng không hợp lệ hoặc vượt số dư";
            return;
        }
        if let Some(slot) = ui.panel_ui.trade_item_slot {
            trade::select_item(state, slot, n)
        } else {
            trade::offer_gold(state, net, n)
        }
    };
    if result {
        ui.panel_ui.trade.reveal_selection = matches!(mode, Dialog::Item(_, false));
        open(ui, state, Dialog::None)
    } else {
        ui.panel_ui.trade.error = if gold {
            "Không gửi được số vàng, hãy thử lại"
        } else {
            "Kiểm tra lại vật phẩm trong hành trang"
        }
    }
}

fn layout(view: UiView) -> (UiView, Rect, bool) {
    let phone = view.width < view.height;
    let (w, h, s) = if phone {
        let s = (view.width / 390.).min(view.height / 650.);
        (390., (view.height / s - 16.).min(815.), s)
    } else {
        (
            1060.,
            642.,
            (view.width / 1084.).min(view.height / 666.).min(1.17),
        )
    };
    let canvas = UiView {
        width: view.width / s,
        height: view.height / s,
        scale: view.scale * s,
    };
    (
        canvas,
        Rect::new((canvas.width - w) / 2., (canvas.height - h) / 2., w, h),
        phone,
    )
}
pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    if state.trade.partner_id.is_none() {
        trade::clear(state);
        return;
    }
    ui.pointer_captured.set(true);
    let old = ui.view;
    let (canvas, r, phone) = layout(old);
    ui.view = canvas;
    ui.set_camera();
    if std::mem::take(&mut state.trade.back_requested) {
        if ui.panel_ui.trade_amount_focused {
            ui.panel_ui.trade_amount_focused = false;
            crate::mobile_touch::dismiss_os_keyboard(state);
        } else {
            back(ui, state)
        }
    }
    if !trade::manual_editable(state)
        && matches!(
            ui.panel_ui.trade.dialog,
            Dialog::Item(..) | Dialog::Bag | Dialog::Gold
        )
    {
        open(ui, state, Dialog::None);
    }
    let mode = ui.panel_ui.trade.dialog;
    let enabled = ui.input_enabled.get();
    ui.input_enabled.set(enabled && mode == Dialog::None);
    draw_rectangle(
        0.,
        0.,
        canvas.width,
        canvas.height,
        Color::new(0.03, 0.07, 0.13, 0.42),
    );
    frame(r);
    let inner = inset(r, if phone { 13. } else { 20. });
    let top = Rect::new(inner.x, inner.y, inner.w, if phone { 51. } else { 73. });
    let close = heading(ui, assets, net, top, "Giao dịch", Some(state.player.gold));
    let h = if phone { 46. } else { 58. };
    let y = inner.bottom() - h - 5.;
    let bottom = if phone { y - 34. } else { y - 14. };
    let gap = if phone { 6. } else { 23. };
    let start = top.bottom() + if phone { 8. } else { 14. };
    let left = Rect::new(inner.x, start, (inner.w - gap) / 2., bottom - start);
    let right = Rect::new(left.right() + gap, start, left.w, left.h);
    let mine = column(ui, state, assets, net, left, true, phone);
    let peer = column(ui, state, assets, net, right, false, phone);
    let c = vec2(
        r.center().x,
        if phone {
            left.y + 39.
        } else {
            left.y + left.h * 0.54
        },
    );
    let rad = if phone { 16. } else { 27. };
    draw_circle(c.x, c.y, rad + 3., rgb(0xffe9ac));
    draw_circle(c.x, c.y + 1., rad, rgb(0x87390e));
    draw_circle(c.x, c.y, rad - 2., rgb(0xffd76b));
    draw_circle(c.x, c.y, rad - 5., rgb(0xf1840e));
    symbol("swap", c, rad * 1.15, WHITE);
    let t = &state.trade;
    let auto = state.mod_config.auto_trade_task.is_some();
    let (action, icon, note) = if auto {
        ("Tự động", "", "Đang giao dịch tự động.".to_owned())
    } else if t.my_confirmed {
        (
            "Đã xác nhận",
            "",
            "Đang chờ đối phương xác nhận.".to_owned(),
        )
    } else if t.can_confirm() {
        (
            "Xác nhận",
            "ok",
            "Kiểm tra vàng và đồ hai bên trước khi xác nhận.".to_owned(),
        )
    } else if t.my_locked {
        (
            "Đang chờ",
            "lock",
            format!("Đang chờ {} khóa giao dịch.", t.partner_name),
        )
    } else {
        (
            "Khóa giao dịch",
            "lock",
            "Sau khi khóa, bạn không thể thay đổi vàng và đồ.".to_owned(),
        )
    };
    let main_w = if phone { inner.w * 0.68 } else { 244. };
    let main = Rect::new(inner.right() - main_w, y, main_w, h);
    let cancel_w = if phone { inner.w - main_w - 9. } else { 143. };
    let cancel = Rect::new(
        inner.x
            + if phone {
                0.
            } else {
                main.x - inner.x - cancel_w - 14.
            },
        y,
        cancel_w,
        h,
    );
    let info = if phone {
        Rect::new(inner.x, bottom, inner.w, y - bottom)
    } else {
        Rect::new(inner.x + 7., y, cancel.x - inner.x - 16., h)
    };
    let d = if phone { 7. } else { 12. };
    let pos = vec2(info.x + d, info.center().y);
    draw_circle_lines(pos.x, pos.y, d, if phone { 2. } else { 4. }, rgb(0x995319));
    label(
        ui,
        "i",
        Rect::new(pos.x - d, pos.y - d, d * 2., d * 2.),
        d * 1.35,
        true,
        0x995319,
        2,
    );
    label(
        ui,
        &note,
        Rect::new(info.x + 3. * d, info.y, info.w - 3. * d, info.h),
        if phone { 12.5 } else { 17. },
        false,
        0x73401d,
        0,
    );
    let stop = button(ui, cancel, Style::Normal, "", "Hủy");
    let go = button(
        ui,
        main,
        if !auto && (t.can_edit() || t.can_confirm()) {
            Style::Green
        } else {
            Style::Off
        },
        icon,
        action,
    );
    ui.input_enabled.set(enabled);
    if mode != Dialog::None {
        dialog(ui, state, assets, net, mode)
    } else if close || stop {
        open(ui, state, Dialog::Cancel)
    } else if mine != Dialog::None {
        open(ui, state, mine)
    } else if peer != Dialog::None {
        open(ui, state, peer)
    } else if go {
        if state.trade.can_confirm() {
            if ui
                .panel_ui
                .trade
                .locked_at
                .is_none_or(|at| at.elapsed().as_millis() >= 500)
            {
                trade::confirm(state, net);
            }
        } else if trade::lock_manual(state, net) {
            ui.panel_ui.trade.locked_at = Some(crate::clock::Instant::now());
            ui.panel_ui.trade.columns = Default::default()
        }
    }
    ui.view = old;
    ui.set_camera();
}
