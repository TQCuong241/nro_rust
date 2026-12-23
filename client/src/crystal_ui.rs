//! Crystal forge for Bà Hạt Mít. The confirmation and target picker are drawn
//! in the right pane, so returning to the gear never involves reopening an NPC.
use super::*;
use crate::{
    auto_items::{item_spl_stars, item_star_slots, item_upgrade_level},
    crystal_forge::{self as forge, Mode, Phase},
    state::format_number_vi as number,
};
use NroBtnKind::{Green, Orange, Red, Wood};

struct Board<'a> {
    ui: &'a UiController,
    base: Vec2,
    k: f32,
}
impl Board<'_> {
    fn point(&self, x: f32, y: f32) -> Vec2 {
        self.base + vec2(x, y) * self.k
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let p = self.point(x, y);
        Rect::new(p.x, p.y, w * self.k, h * self.k)
    }
    fn card(&self, r: Rect, edge: u32, fill: u32, rad: f32) {
        rounded(r, rad * self.k, rgb(edge));
        let t = 2. * self.k;
        rounded(
            Rect::new(r.x + t, r.y + t, r.w - 2. * t, r.h - 2. * t),
            (rad - 2.) * self.k,
            rgb(fill),
        );
    }
    fn line(&self, x: f32, y: f32, size: f32, label: &str, color: Color, a: u8, w: f32) {
        let scale = (w * self.k / width(self.ui, label, size * self.k, true).max(0.1)).min(1.);
        text(
            self.ui,
            label,
            self.point(x, y),
            size * self.k * scale,
            true,
            color,
            a,
        );
    }
    fn mid(&self, x: f32, y: f32, size: f32, label: &str, color: Color, w: f32) {
        self.line(x, y, size, label, color, 2, w);
    }
    fn wrap(&self, y: f32, size: f32, label: &str, color: Color, count: usize) {
        for (i, s) in lines(self.ui, label, 456. * self.k, size * self.k, true)
            .iter()
            .take(count)
            .enumerate()
        {
            self.mid(582., y + (size + 3.) * i as f32, size, s, color, 462.);
        }
    }
    fn button(&self, r: Rect, label: &str, kind: NroBtnKind, enabled: bool) -> bool {
        let down = enabled && self.ui.capture_pointer(r) && input(self.ui, false).down;
        self.ui
            .draw_nro_game_button(r, label, (r.h * 0.46).min(16. * self.k), kind, down);
        if !enabled {
            rounded(r, 5. * self.k, Color::from_rgba(75, 45, 26, 92));
        }
        enabled && self.ui.pointer_tapped(r)
    }
    fn star(&self, x: f32, y: f32, r: f32, fill: Color) {
        let center = self.point(x, y);
        for (radius, c) in [(r + 1.5, rgb(0x452058)), (r, fill)] {
            let v = |i: i32| {
                let a = std::f32::consts::PI * (i as f32 / 5. - 0.5);
                center
                    + vec2(a.cos(), a.sin()) * radius * self.k * if i % 2 == 0 { 1. } else { 0.5 }
            };
            for i in 0..10 {
                draw_triangle(center, v(i), v(i + 1), c);
            }
        }
    }
    fn stage(
        &self,
        icon: Option<i16>,
        material: Option<(i16, i64)>,
        holes: u8,
        filled: u8,
        mode: Mode,
        assets: &mut AssetStore,
        net: &mut NetworkSession,
    ) {
        self.card(self.rect(342., 112., 480., 139.), 0x351d43, 0x422654, 12.);
        let center = self.point(582., 163.);
        let t = get_time() as f32;
        for i in 0..12 {
            draw_circle(
                center.x,
                center.y,
                (51. - 3. * i as f32) * self.k,
                Color::from_rgba(244, 119, 181, 20),
            );
        }
        for i in 0..29 {
            let (x, y) = (354. + (i * 73 % 451) as f32, 123. + (i * 37 % 109) as f32);
            if (x - 582.).abs() > 65. && (y < 132. || y > 202. || (x - 582.).abs() > 212.) {
                let d = (1.6 + 0.9 * (t * 2. + i as f32).sin()) * self.k;
                let c = self.point(x, y);
                draw_line(c.x - d, c.y, c.x + d, c.y, self.k, rgb(0xffedbb));
                draw_line(c.x, c.y - d, c.x, c.y + d, self.k, rgb(0xffedbb));
            }
        }
        for dir in [-1., 1.] {
            let angle = (dir * t * 0.28).rem_euclid(std::f32::consts::TAU);
            let v = |i: i32| {
                let a = angle + i as f32 * std::f32::consts::TAU / 6.;
                center + vec2(a.cos(), a.sin()) * 42. * self.k
            };
            for i in 0..6 {
                let (a, b) = (v(i), v(i + 1));
                draw_line(a.x, a.y, b.x, b.y, self.k, rgb(0xffcc74));
            }
        }
        draw_circle_lines(
            center.x,
            center.y,
            44. * self.k,
            2.5 * self.k,
            rgb(0xffdb87),
        );
        if let Some(id) = icon {
            if let Some(img) = assets.get_or_load_small_image(id) {
                let size = vec2(img.width, img.height);
                let size = size * (54. * self.k / size.x.max(size.y).max(1.));
                let pos = center - size * 0.5;
                draw_texture_ex(
                    &img.texture,
                    pos.x,
                    pos.y,
                    WHITE,
                    DrawTextureParams {
                        source: Some(img.source),
                        dest_size: Some(size),
                        ..Default::default()
                    },
                );
            } else {
                draw_ui_icon(self.ui, assets, net, id, self.rect(554., 135., 56., 56.));
            }
        } else {
            self.mid(582., 146., 26., "+", WHITE, 60.);
        }
        self.mid(
            433.,
            141.,
            14.,
            if mode == Mode::Drill {
                "Số lỗ đã mở"
            } else {
                "Đã ép"
            },
            rgb(0xffe1bf),
            146.,
        );
        self.mid(
            433.,
            163.,
            21.,
            &if mode == Mode::Drill {
                format!("{holes} lỗ")
            } else {
                format!("{filled} / {holes}")
            },
            WHITE,
            140.,
        );
        if mode == Mode::Insert {
            self.card(self.rect(703., 128., 58., 56.), 0xffcc84, 0x291c43, 9.);
            if let Some((id, qty)) = material {
                draw_ui_icon(self.ui, assets, net, id, self.rect(711., 134., 42., 42.));
                self.mid(732., 186., 14., &format!("Còn {qty} viên"), WHITE, 138.);
            } else {
                self.mid(732., 139., 26., "+", WHITE, 44.);
                self.mid(732., 186., 13., "Chọn nguyên liệu", WHITE, 150.);
            }
        } else {
            self.mid(732., 141., 14., "Đang trống", rgb(0xffe1bf), 145.);
            self.mid(
                732.,
                163.,
                21.,
                &format!("{} lỗ", holes.saturating_sub(filled)),
                WHITE,
                140.,
            );
        }
        if holes == 0 {
            self.mid(582., 218., 14., "Chưa có lỗ sao", rgb(0xffdab3), 400.);
        } else {
            let n = holes.min(12);
            for i in 0..n {
                self.star(
                    582. + (f32::from(i) - f32::from(n - 1) * 0.5) * 29.,
                    228.,
                    12.,
                    if i < filled {
                        rgb(0xffcc28)
                    } else {
                        rgb(0xc2b3e2)
                    },
                );
            }
        }
    }
}

fn send(state: &mut GameState, net: &mut NetworkSession, packet: Option<nro_protocol::Message>) {
    if packet.is_some_and(|msg| !net.send(msg)) {
        state
            .combine
            .forge
            .reset("Không gửi được yêu cầu. Hãy kiểm tra kết nối.".into());
    }
}
fn gear_name(state: &GameState, slot: i8) -> String {
    let Some(it) = forge::item(state, slot) else {
        return String::new();
    };
    let Some(t) = state.item_templates.get(&it.template_id) else {
        return String::new();
    };
    let lv = item_upgrade_level(it);
    if lv > 0 {
        format!("{} +{lv}", t.name)
    } else {
        t.name.clone()
    }
}
fn inventory(
    b: &Board,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    mode: Mode,
    ready: bool,
) {
    let mat = state.combine.forge.material_tab;
    let valid: Vec<i8> = state
        .player
        .inventory
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| {
            if forge::suitable(state, entry.as_ref()?, mat) {
                i8::try_from(i).ok()
            } else {
                None
            }
        })
        .collect();
    const PAGE: usize = 8;
    let pages = valid.len().div_ceil(PAGE).max(1);
    let page = state.combine.forge.page.min(pages - 1);
    state.combine.forge.page = page;
    b.line(29., 78., 18., "Hành trang", rgb(0x5a2b16), 0, 175.);
    b.line(
        302.,
        80.,
        14.,
        &format!("{} món", valid.len()),
        rgb(0x94441e),
        1,
        92.,
    );
    if mode == Mode::Insert {
        for (i, label) in ["Trang bị", "Nguyên liệu"].iter().enumerate() {
            if b.button(
                b.rect(27. + i as f32 * 141., 108., 135., 33.),
                label,
                if (i == 1) == mat { Green } else { Wood },
                ready,
            ) {
                state.combine.forge.material_tab = i == 1;
                state.combine.forge.page = 0;
                return;
            }
        }
    } else {
        b.mid(
            165.,
            112.,
            14.,
            "Chọn trang bị để mở thêm lỗ",
            rgb(0x995128),
            274.,
        );
    }
    if valid.is_empty() {
        b.mid(
            165.,
            251.,
            14.,
            if mat {
                "Chưa có nguyên liệu trong túi"
            } else {
                "Chưa có trang bị trong túi"
            },
            rgb(0xa54d20),
            260.,
        );
    }
    for (idx, &slot) in valid.iter().skip(page * PAGE).take(PAGE).enumerate() {
        let x = 27. + (idx % 2) as f32 * 141.;
        let y = 149. + (idx / 2) as f32 * 64.;
        let r = b.rect(x, y, 135., 59.);
        let selected = state.combine.selected_bag_slots.contains(&slot);
        let hover = ready && b.ui.capture_pointer(r);
        let (edge, fill) = if selected {
            (0x4c9029, 0xdff79e)
        } else if hover {
            (0xd56919, 0xffde86)
        } else {
            (0xda9952, 0xffedc3)
        };
        b.card(r, edge, fill, 7.);
        let it = forge::item(state, slot).unwrap();
        draw_ui_icon(
            b.ui,
            assets,
            net,
            state.item_templates[&it.template_id].icon_id,
            b.rect(x + 5., y + 5., 34., 32.),
        );
        let stats = if mat {
            format!("x{}", it.quantity)
        } else {
            format!("{} / {} sao", item_spl_stars(it), item_star_slots(it))
        };
        b.mid(
            x + 85.,
            y + 10.,
            14.,
            &stats,
            if selected { GREEN_INK } else { rgb(0x9b4921) },
            86.,
        );
        b.mid(
            x + 67.5,
            y + 36.,
            13.,
            &gear_name(state, slot),
            rgb(0x492410),
            126.,
        );
        if ready && b.ui.pointer_tapped(r) {
            let slots = &mut state.combine.selected_bag_slots;
            if mat && slots.is_empty() {
                state.combine.forge.status = "Chọn trang bị trước khi chọn nguyên liệu.".into();
                state.combine.forge.material_tab = false;
            } else {
                if mat {
                    slots.truncate(1);
                    slots.push(slot);
                } else {
                    slots.clear();
                    slots.push(slot);
                    state.combine.forge.material_tab = mode == Mode::Insert;
                }
                state.combine.forge.status.clear();
            }
            if mat != state.combine.forge.material_tab {
                state.combine.forge.page = 0;
            }
            return;
        }
    }
    b.mid(
        165.,
        421.,
        15.,
        &format!("Trang {} / {}", page + 1, pages),
        rgb(0x763c20),
        145.,
    );
    if b.button(b.rect(27., 413., 59., 35.), "<", Wood, ready && page > 0) {
        state.combine.forge.page -= 1;
    }
    if b.button(
        b.rect(244., 413., 59., 35.),
        ">",
        Wood,
        ready && page + 1 < pages,
    ) {
        state.combine.forge.page += 1;
    }
}
pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
) {
    let Some(mode) = state.combine.forge.mode else {
        return;
    };
    let insert = mode == Mode::Insert;
    let k = (ui.view.width / 860.).min(ui.view.height / 482.);
    let b = Board {
        ui,
        base: vec2(
            (ui.view.width - 850. * k) * 0.5,
            (ui.view.height - 474. * k) * 0.5,
        ),
        k,
    };
    ui.pointer_captured.set(true);
    let ink = rgb(0x5b2e1a);
    let brown = rgb(0x984620);
    let ready = matches!(state.combine.forge.phase, Phase::Ready);
    if ready {
        let gear = state
            .combine
            .selected_bag_slots
            .first()
            .and_then(|&i| forge::item(state, i));
        if !gear.is_some_and(|it| forge::suitable(state, it, false)) {
            state.combine.selected_bag_slots.clear();
        }
        if state.combine.selected_bag_slots.len() > 1
            && !forge::item(state, state.combine.selected_bag_slots[1])
                .is_some_and(|it| forge::suitable(state, it, true))
        {
            state.combine.selected_bag_slots.truncate(1);
            state.combine.forge.material_tab = insert;
        }
    }
    draw_rectangle(
        0.,
        0.,
        ui.view.width,
        ui.view.height,
        Color::from_rgba(22, 10, 28, 147),
    );
    b.card(b.rect(0., 0., 850., 474.), 0x52250e, 0xd88530, 17.);
    b.card(b.rect(5., 5., 840., 464.), 0x96501d, 0xffe7a4, 13.);
    b.card(b.rect(13., 12., 824., 48.), 0x984011, 0xe4690c, 9.);
    rounded(b.rect(16., 15., 818., 19.), 5. * k, rgb(0xf98e1b));
    draw_ui_icon(ui, assets, net, 1410, b.rect(23., 14., 43., 43.));
    b.line(72., 20., 22., "Bà Hạt Mít", WHITE, 0, 155.);
    let totals = format!(
        "{} vàng    •    {} ngọc    •    {} hồng ngọc",
        number(state.player.gold),
        number(state.player.gems),
        number(state.player.ruby)
    );
    b.card(b.rect(240., 19., 543., 34.), 0xa6440c, 0x9c430d, 14.);
    b.mid(511., 26., 15., &totals, WHITE, 523.);
    if b.button(b.rect(791., 17., 38., 38.), "X", Red, ready) {
        state.combine = Default::default();
        state.active_panel = ActivePanel::None;
        ui.panel_ui.closed();
        return;
    }
    b.card(b.rect(13., 67., 303., 393.), 0xb06125, 0xfff0ce, 12.);
    b.card(b.rect(327., 67., 510., 393.), 0xb06125, 0xfff2d6, 12.);
    inventory(&b, state, assets, net, mode, ready);
    let slots = &state.combine.selected_bag_slots;
    let equip = slots.first().and_then(|&i| forge::item(state, i));
    let icon = |it: &ItemEntry| state.item_templates.get(&it.template_id).map(|t| t.icon_id);
    let material = slots
        .get(1)
        .and_then(|&i| forge::item(state, i))
        .and_then(|it| Some((icon(it)?, it.quantity)));
    let name = slots
        .first()
        .map(|&i| gear_name(state, i))
        .unwrap_or_else(|| "Chưa chọn món".into());
    b.line(344., 78., 20., mode.title(), ink, 0, 208.);
    b.line(821., 82., 15., &name, brown, 1, 252.);
    let holes = equip.map_or(0, item_star_slots);
    let filled = equip.map_or(0, item_spl_stars);
    let current = if insert { filled } else { holes };
    b.stage(
        equip.and_then(icon),
        material,
        holes,
        filled,
        mode,
        assets,
        net,
    );
    let unit = if insert { "sao" } else { "lỗ" };
    let auto = if insert { "Auto ép" } else { "Auto đập" };
    let action = if insert { "Ép sao" } else { "Đập sao" };
    let f = &state.combine.forge;
    let status = &f.status;
    let busy = f.target.is_some();
    // The paid action occupies the same space as the preview button. A double
    // tap on the latter must never confirm a purchase.
    let confirm_enabled = f.prompt_at.is_none_or(|at| at.elapsed().as_millis() >= 320);
    match &f.phase {
        Phase::Ready => {
            let result = forge::validate(state);
            b.card(b.rect(342., 263., 480., 54.), 0xe5b36d, 0xffe0aa, 8.);
            if insert {
                let gem_name = slots
                    .get(1)
                    .map(|&i| gear_name(state, i))
                    .unwrap_or_else(|| "Chọn nguyên liệu".into());
                b.line(355., 279., 16., &gem_name, ink, 0, 291.);
                b.line(
                    808.,
                    279.,
                    15.,
                    &format!("Còn {} lỗ trống", holes.saturating_sub(filled)),
                    GREEN_INK,
                    1,
                    145.,
                );
            } else {
                b.mid(
                    582.,
                    279.,
                    17.,
                    &if equip.is_some() {
                        format!(
                            "Hiện có {holes} lỗ     •     Mở lỗ thứ {}",
                            holes.saturating_add(1)
                        )
                    } else {
                        "Chọn món muốn đập sao".into()
                    },
                    ink,
                    439.,
                );
            }
            draw_ui_icon(ui, assets, net, 1410, b.rect(346., 332., 48., 48.));
            let label = if !status.is_empty() {
                status.as_str()
            } else if let Err(reason) = result {
                reason
            } else if insert {
                "Ép từng viên hoặc chọn Auto ép. Chỉ dùng nguyên liệu ở ô đã chọn."
            } else {
                "Chọn Đập sao để xem tỉ lệ và phí. Chọn Auto đập để đặt số lỗ mong muốn."
            };
            for (i, s) in lines(ui, label, 406. * k, 14. * k, true)
                .iter()
                .take(3)
                .enumerate()
            {
                b.line(
                    403.,
                    330. + i as f32 * 18.,
                    14.,
                    s,
                    if status.starts_with("Đạt mốc") || status.contains("thành công!") {
                        GREEN_INK
                    } else {
                        brown
                    },
                    0,
                    406.,
                );
            }
            if b.button(
                b.rect(342., 399., 115., 45.),
                "Bỏ chọn",
                Wood,
                !slots.is_empty(),
            ) {
                state.combine.selected_bag_slots.clear();
                state.combine.forge.status.clear();
                state.combine.forge.material_tab = false;
                state.combine.forge.page = 0;
                return;
            }
            let one = b.button(
                b.rect(467., 399., 166., 45.),
                action,
                Orange,
                result.is_ok(),
            );
            let batch = b.button(b.rect(643., 399., 179., 45.), auto, Green, result.is_ok());
            if one || batch {
                let msg = forge::preview(state, batch);
                send(state, net, msg);
            }
            return;
        }
        Phase::Manual => {
            b.mid(
                582.,
                266.,
                18.,
                &format!(
                    "{} thứ {}",
                    if insert { "Ép sao" } else { "Mở lỗ" },
                    current.saturating_add(1)
                ),
                ink,
                460.,
            );
            b.wrap(298., 15., &f.cost, brown, 3);
            b.mid(
                582.,
                356.,
                14.,
                if insert {
                    "Mỗi lần ép dùng 1 viên."
                } else {
                    "Phí tính mỗi lần thử. Dừng ngay khi mở được lỗ."
                },
                ink,
                460.,
            );
            if b.button(b.rect(342., 399., 102., 45.), "Quay lại", Wood, true) {
                state.combine.forge.reset(String::new());
                return;
            }
            let mut choice = None;
            if insert {
                if b.button(
                    b.rect(454., 399., 368., 45.),
                    "Ép 1 viên",
                    Orange,
                    confirm_enabled,
                ) {
                    choice = Some(0);
                }
            } else {
                for (i, label) in ["1 lần", "10 lần", "100 lần"].iter().enumerate() {
                    if b.button(
                        b.rect(454. + i as f32 * 126., 399., 116., 45.),
                        label,
                        Orange,
                        confirm_enabled,
                    ) {
                        choice = Some(2 - i as i8);
                    }
                }
            }
            if let Some(choice) = choice {
                let msg = forge::manual(state, choice);
                send(state, net, msg);
            }
        }
        Phase::Targets(targets) if !busy => {
            let mut goal = f.selected_goal.unwrap_or(targets[0].0);
            b.mid(
                582.,
                259.,
                16.,
                &format!("{auto} đến {goal} {unit}"),
                ink,
                460.,
            );
            let w = (480. / targets.len() as f32).min(78.);
            for (i, &(star, _)) in targets.iter().enumerate() {
                let x = 582. - w * targets.len() as f32 / 2. + i as f32 * w;
                if b.button(
                    b.rect(x + 2., 286., w - 4., 38.),
                    &star.to_string(),
                    if goal == star { Green } else { Wood },
                    true,
                ) {
                    goal = star;
                }
            }
            b.mid(
                582.,
                330.,
                14.,
                &format!("Lượt kế • {}", f.cost),
                brown,
                468.,
            );
            b.wrap(353.,13.,if insert{"Dùng ngọc, hồng ngọc và ô nguyên liệu đã chọn. Dừng khi đạt mốc hoặc thiếu tài nguyên."}
                else{"Mỗi lỗ có thể cần nhiều lần thử và dùng hết vàng hoặc ngọc. Chỉ dừng được giữa hai lỗ."},ink,2);
            state.combine.forge.selected_goal = Some(goal);
            if b.button(b.rect(342., 399., 156., 45.), "Quay lại", Wood, true) {
                state.combine.forge.reset(String::new());
                return;
            }
            if b.button(
                b.rect(507., 399., 315., 45.),
                &format!("Bắt đầu • {goal} {unit}"),
                Green,
                confirm_enabled,
            ) {
                forge::choose_goal(state, goal);
            }
        }
        _ => {
            let stopping = f.cancelling || matches!(f.phase, Phase::Applying { stop: true, .. });
            let applying = matches!(f.phase, Phase::Applying { .. });
            let title = if let Some(goal) = f.target {
                format!("{auto}  •  {current} / {goal} {unit}")
            } else if applying {
                "Đang xử lý...".into()
            } else {
                "Đang nhận thông tin...".into()
            };
            b.mid(582., 267., 19., &title, ink, 456.);
            let bar = b.rect(353., 303., 458., 14.);
            rounded(bar, 6. * k, rgb(0xd8b98b));
            let progress = if let Some(goal) = f.target {
                current as f32 / goal.max(1) as f32
            } else {
                0.5
            };
            if progress > 0. {
                rounded(
                    Rect::new(bar.x, bar.y, bar.w * progress.min(1.), bar.h),
                    6. * k,
                    rgb(0x7cb62b),
                );
            }
            b.wrap(
                337.,
                14.,
                if stopping {
                    "Sẽ dừng sau lượt đã gửi."
                } else if !status.is_empty() {
                    status
                } else if busy {
                    "Bảng tự hiện lại khi Auto kết thúc."
                } else {
                    "Đang chờ Bà Hạt Mít..."
                },
                brown,
                3,
            );
            if b.button(
                b.rect(455., 399., 254., 45.),
                if busy {
                    "Dừng Auto"
                } else if applying {
                    "Vui lòng chờ"
                } else {
                    "Hủy"
                },
                Red,
                !stopping && (!applying || busy),
            ) {
                forge::stop(state);
                return;
            }
        }
    }
    let msg = forge::step(state);
    send(state, net, msg);
}
