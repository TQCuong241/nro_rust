//! Main mission page. A task update is the only source of objective and reward data.
use super::menu_art::{BROWN, Desk, ORANGE, box_at, shade};
use super::*;
use crate::state::TaskInfo;

const SIDE: f32 = 392.;
const PAGE: f32 = SIDE + 12.;
const START: f32 = PAGE + 22.;
const END: f32 = 1034.;
const SPAN: f32 = END - START;
const CHESTNUT: u32 = 0x733306;
const LEAF: u32 = 0x29641c;

fn target_id(state: &GameState, title: &str) -> Option<(u8, bool)> {
    let text = title.to_lowercase();
    state
        .mob_templates
        .iter()
        .filter(|m| {
            let name = m.name.trim();
            name.chars().count() >= 4 && text.ends_with(&name.to_lowercase())
        })
        .max_by_key(|m| m.name.len())
        .map(|m| (m.id, m.mob_type == 4))
}

fn draw_target(d: &mut Desk<'_>, id: u8, flying: bool, tick: u64) -> bool {
    let foot = d.p(277., if flying { 132. } else { 173. });
    let shadow = d.p(277., 174.);
    let Some(s) = d.assets.get_or_load_mob(id) else {
        if d.assets.take_missing_mob_request(id) {
            let _ = d.net.send(build_request_mob_template(id));
        }
        return false;
    };
    let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for part in s.data.frames.iter().take(2).flatten() {
        if let Some(rect) = s.data.region(part.image_id) {
            let (x, y) = part.offset(rect, true);
            l = l.min(x);
            t = t.min(y);
            r = r.max(x + f32::from(rect.width));
            b = b.max(y + f32::from(rect.height));
        }
    }
    if !(r > l && b > t) {
        return false;
    }
    let scale = d.u * (114. / (b - t)).min(149. / (r - l)).min(2.7);
    let frame = ((tick / 12) % 2) as usize;
    draw_ellipse(
        shadow.x,
        shadow.y,
        37. * d.u,
        6. * d.u,
        0.,
        Color::new(0.16, 0.12, 0.03, 0.31),
    );
    draw_composite_sprite(
        s,
        frame.min(s.data.frames.len().saturating_sub(1)),
        foot.x - (l + r) * scale * 0.5,
        foot.y - b * scale,
        scale,
        true,
    )
    .is_some()
}

fn panorama(d: &mut Desk<'_>, state: &GameState, objective: &str) {
    let outer = box_at(11., 11., SIDE - 22., 190.);
    d.fill(outer, 6., 0x733b13);
    clip(d.ui, Some(d.r(inset(outer, 2.))));
    d.layer("bg/b24", box_at(9., -12., 374., 206.));
    d.layer("bg/b02", box_at(-20., 21., 438., 122.));
    d.layer("bg/b31", box_at(10., 79., 372., 94.));
    d.layer("bg/b30", box_at(-405., -199., 1175., 433.));
    let target = target_id(state, objective);
    let has_mob = target.is_some_and(|(id, fly)| draw_target(d, id, fly, state.simulation_tick));
    let c = &state.player;
    let (l, r, t, b) = character_sprite_logical_bounds(d.assets, c.head, c.body, c.leg)
        .unwrap_or((-14., 14., -42., 0.));
    let scale = d.u
        * (125. / (b - t).max(1.))
            .min(126. / (r - l).max(1.))
            .min(3.1);
    let pos = d.p(105., 177.);
    draw_ellipse(
        pos.x,
        pos.y,
        42. * d.u,
        6. * d.u,
        0.,
        Color::new(0.16, 0.12, 0.03, 0.35),
    );
    draw_character_sprite_scaled(
        d.assets,
        d.net,
        pos.x - (l + r) * scale * 0.5,
        pos.y - b * scale,
        scale,
        1,
        ((state.simulation_tick / 14) % 2) as usize,
        c.head,
        c.body,
        c.leg,
    );
    if !has_mob {
        let tag = box_at(191., 66., 164., 75.);
        draw_rounded_solid_mesh(d.r(tag), 9. * d.u, Color::from_rgba(28, 34, 36, 195));
        d.label(&c.name, 273., 86., 23., 146., 0xffec79, 2);
        d.line(205., 104., 341., 104., 1.2, 0xb0b9a0);
        d.label(
            &format!("SM  {}", format_compact_vi(c.power)),
            273.,
            122.,
            18.,
            146.,
            0xffffff,
            2,
        );
    }
    clip(d.ui, None);
}

fn rule(d: &Desk<'_>, x: f32, y: f32, end: f32) {
    d.line(x, y + 1.6, end, y + 1.6, 1.5, 0xfff7dc);
    d.line(x, y, end, y, 1.5, 0xd49b57);
}

fn marker(d: &Desk<'_>, x: f32, y: f32, idx: usize, current: usize) {
    if idx < current {
        d.circle(x, y, 17., 0x32541a);
        d.circle(x, y, 15., 0xa2e965);
        d.circle(x, y + 1., 14., 0x4baa2e);
        d.line(x - 8., y - 1., x - 2., y + 6., 4., 0xffffff);
        d.line(x - 3.4, y + 6., x + 8., y - 6.5, 4., 0xffffff);
    } else if idx == current {
        d.circle(x, y, 19., 0x823609);
        d.circle(x, y, 17., 0xfff7c6);
        d.circle(x, y, 15., 0xffc01e);
        d.circle(x, y + 1.4, 13.6, 0xfc830e);
        d.label("!", x, y + 1.2, 25., 22., 0x8d3401, 2);
        d.label("!", x, y - 0.6, 25., 22., 0xffffff, 2);
    } else {
        d.circle(x, y, 16.5, 0xac804c);
        d.circle(x, y, 15., 0xffedc5);
        d.circle(x, y + 0.6, 14., 0xe4bd84);
        d.circle(x, y - 3., 6.4, 0x895624);
        d.circle(x, y - 3., 3.6, 0xe4bd84);
        d.fill(box_at(x - 8., y - 2.5, 16., 11.), 2.3, 0x895624);
        d.circle(x, y + 2.5, 1.8, 0xffeabd);
    }
}

fn journey(d: &mut Desk<'_>, task: &TaskInfo, idx: usize, changed: bool) {
    let count = task.sub_names.len();
    d.icon(1031, 39., 231., 34.);
    d.label("Hành trình", 65., 230., 24., 184., CHESTNUT, 0);
    d.label(
        &format!("Bước {} / {count}", (idx + 1).min(count)),
        365.,
        231.,
        19.,
        115.,
        0x8e440b,
        1,
    );
    rule(d, 18., 255., 374.);
    let area = d.r(box_at(11., 264., SIDE - 22., 314.));
    let unit = d.u;
    let step = (310. / count.clamp(4, 6) as f32).max(if count > 6 { 61. } else { 50. });
    let mut total = 0.;
    let mut rows = Vec::new();
    for (i, name) in task.sub_names.iter().enumerate() {
        let hidden = format!("Bước {}", i + 1);
        let title = if i >= idx { &hidden } else { name };
        let label = lines(d.ui, title, 276. * unit, 19. * unit, true);
        let height = step.max(24. * label.len() as f32 + 20.);
        rows.push((label, total, height));
        total += height;
    }
    let ev = input(d.ui, false);
    let scroll = &mut d.ui.panel_ui.list;
    if changed {
        let center = rows
            .get(idx.min(count.saturating_sub(1)))
            .map_or(0., |(_, y, h)| y + h * 0.5);
        scroll
            .set_offset((center * unit - area.h * 0.5).clamp(0., (total * unit - area.h).max(0.)));
    }
    scroll.update(area, total * unit, false, ev);
    let offset = scroll.offset;
    let base = 264. - offset / unit;
    clip(d.ui, Some(area));
    let x = 44.;
    for (i, (label, top, h)) in rows.iter().enumerate() {
        let y = base + top + h * 0.5;
        if y + *h < 264. || y - *h > 578. {
            continue;
        }
        if i + 1 < count {
            d.line(
                x,
                y,
                x,
                base + rows[i + 1].1 + rows[i + 1].2 * 0.5,
                4.,
                if i < idx { 0x64943c } else { 0xc39961 },
            );
        }
        if i == idx {
            let a = box_at(16., base + top + 3., 352., h - 6.);
            d.fill(a, 10., 0xb9600e);
            d.fill(inset(a, 1.8), 8., 0xfffbca);
            shade(d.r(inset(a, 3.5)), 7. * unit, rgb(0xfff7cf), rgb(0xffd371));
        }
        if i == idx {
            d.label("Đang làm", 342., y, 18., 147., 0x9f4109, 1);
        }
        marker(d, x, y, i, idx);
        for (j, line) in label.iter().enumerate() {
            let color = if i < idx {
                LEAF
            } else if i == idx {
                0x883703
            } else {
                0x88623c
            };
            d.label(
                line,
                74.,
                y + (j as f32 - (label.len() - 1) as f32 * 0.5) * 24.,
                19.,
                278.,
                color,
                0,
            );
        }
    }
    clip(d.ui, None);
    scrollbar(d.ui, area, offset, total * unit, unit);
}

// Only promote recognized reward lines. Unrecognized text stays in the guide.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Bonus {
    Power(i64),
    Potential(i64),
}
fn bonus(s: &str) -> Option<Bonus> {
    let s = s.strip_prefix("Thưởng ")?;
    let (amount, kind) = if let Some(n) = s.strip_suffix(" sức mạnh") {
        (n, Bonus::Power as fn(i64) -> Bonus)
    } else {
        (
            s.strip_suffix(" tiềm năng")?,
            Bonus::Potential as fn(i64) -> Bonus,
        )
    };
    let mut parts = amount.split_whitespace();
    let n = parts.next()?.parse::<i64>().ok()?;
    let scale = match parts.next() {
        None => 1,
        Some("k" | "K") => 1000,
        Some("Tr" | "tr") => 1_000_000,
        _ => return None,
    };
    if n < 0 || parts.next().is_some() {
        return None;
    }
    Some(kind(n.checked_mul(scale)?))
}
fn guide(task: &TaskInfo, idx: usize) -> (Vec<String>, Vec<Bonus>) {
    let mut paragraphs = Vec::<String>::new();
    let mut rewards = Vec::new();
    let active = task.sub_names.get(idx).map(|s| s.trim()).unwrap_or("");
    if let Some(hint) = task
        .sub_contents
        .get(idx)
        .map(|s| s.trim_start_matches('#').trim())
        && !hint.is_empty()
        && hint != active
        && !task.detail.contains(hint)
    {
        paragraphs.push(hint.into());
    }
    for s in task.detail.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(b) = bonus(s)
            && rewards.len() < 2
        {
            rewards.push(b);
        } else if s != "Chi tiết nhiệm vụ" && s != "Gợi ý:" {
            if let Some(last) = paragraphs.last_mut()
                && (s.chars().next().is_some_and(char::is_lowercase)
                    || last == "Tiêu diệt"
                    || last.ends_with("tiêu diệt"))
            {
                last.push(' ');
                last.push_str(s);
            } else {
                paragraphs.push(s.to_string());
            }
        }
    }
    for p in &mut paragraphs {
        *p = p
            .trim_end_matches(',')
            .replace("ông ông ", "ông ")
            .replace("Ông ông ", "Ông ");
    }
    (paragraphs, rewards)
}

fn heading(d: &mut Desk<'_>, icon: i16, y: f32, caption: &str) {
    d.icon(icon, START + 17., y, 32.);
    d.label(caption, START + 43., y, 23., SPAN - 54., CHESTNUT, 0);
    let x = START + 58. + width_with_font(caption, 23. * d.u, font(d.ui, true)) / d.u;
    if x < END - 8. {
        rule(d, x, y + 1., END - 3.);
        d.circle(END - 3., y + 1., 3., 0xc18545);
    }
}

fn objective(d: &mut Desk<'_>, name: &str, count: i16, total: i16, tight: bool) {
    let numeric = total > 1;
    let center = if tight {
        115.
    } else if numeric {
        142.
    } else {
        153.
    };
    let label_y = if tight { 94. } else { 112. };
    let tracked = count.max(0).min(total.max(0));
    let cr = if tight {
        box_at(START, 70., SPAN, 122.)
    } else {
        box_at(START, 82., SPAN, 151.)
    };
    d.well(cr);
    d.icon(12834, START + 35., label_y, 31.);
    d.label(
        "Mục tiêu hiện tại",
        START + 60.,
        label_y,
        20.,
        SPAN - 196.,
        0x964206,
        0,
    );
    if numeric {
        let count_text = format!(
            "{} / {}",
            format_number_vi(i64::from(tracked)),
            format_number_vi(i64::from(total))
        );
        d.label(&count_text, END - 22., label_y, 22., 171., LEAF, 1);
        let bar = box_at(START + 21., cr.bottom() - 41., SPAN - 42., 23.);
        d.fill(bar, 12., 0x75441b);
        d.fill(inset(bar, 2.), 10., 0xd3ac78);
        d.fill(inset(bar, 3.5), 9., 0xe8cc9d);
        let mut fill = inset(bar, 2.3);
        fill.w *= f32::from(tracked) / f32::from(total);
        if fill.w > 0.3 {
            shade(d.r(fill), 9. * d.u, rgb(0x9fe237), rgb(0x389f21));
            if fill.w > 8. {
                shade(
                    d.r(box_at(fill.x + 2., fill.y + 1., fill.w - 4., 7.)),
                    4. * d.u,
                    rgb(0xdafa7a),
                    rgb(0x92dc38),
                );
            }
        }
        let point = fill.right().clamp(bar.x + 12., bar.right() - 12.);
        d.icon(419, point, bar.center().y, 33.);
    }
    let rows = if tight {
        vec![name.to_owned()]
    } else {
        lines(d.ui, name, (SPAN - 43.) * d.u, 26. * d.u, true)
    };
    if rows.len() <= 2 {
        for (i, s) in rows.iter().enumerate() {
            let y = center + 15. + (i as f32 - (rows.len() - 1) as f32 * 0.5) * 27.;
            d.label(s, START + 21., y, 26., SPAN - 43., BROWN, 0);
        }
    } else {
        d.label(name, START + 21., center + 15., 26., SPAN - 43., BROWN, 0);
    }
}

fn notes(
    d: &mut Desk<'_>,
    paragraphs: &[String],
    rewards: &[Bonus],
    title: &str,
    name: &str,
    count: i16,
    total: i16,
) {
    let mut rows = Vec::new();
    for p in paragraphs {
        // Let short overflow fit on a single line, otherwise wrap at full size.
        let max_width = (SPAN - 50.) * d.u;
        let wrap_at = if width_with_font(p, 17.5 * d.u, font(d.ui, true)) <= max_width {
            17.5
        } else {
            19.
        };
        for (n, line) in lines(d.ui, p, max_width, wrap_at * d.u, true)
            .into_iter()
            .enumerate()
        {
            rows.push((n == 0, line, p == name));
        }
    }
    let tight = rows.len() > 4 && !rewards.is_empty();
    let ty = if tight { 37. } else { 44. };
    d.icon(5428, START + 31., ty - 1., if tight { 49. } else { 54. });
    d.label(title, START + 73., ty + 2., 32., SPAN - 81., 0xfff9dc, 0);
    d.label(title, START + 73., ty, 32., SPAN - 81., CHESTNUT, 0);
    objective(d, name, count, total, tight);
    if !rows.is_empty() {
        let head_y = if tight { 217. } else { 263. };
        heading(d, 12185, head_y, "Hướng dẫn");
        let top = head_y + 21.;
        let (line_h, shown) = if rewards.is_empty() {
            (27., 8.)
        } else if tight {
            (23., 6.)
        } else if rows.len() == 4 {
            (23., 4.)
        } else {
            (28., 3.)
        };
        let area = d.r(box_at(START + 1., top, SPAN - 2., line_h * shown));
        let length = line_h * rows.len() as f32 * d.u;
        let ev = input(d.ui, false);
        d.ui.panel_ui.detail.update(area, length, false, ev);
        let off = d.ui.panel_ui.detail.offset;
        clip(d.ui, Some(area));
        for (i, (first, row, current)) in rows.iter().enumerate() {
            let y = top + line_h * (i as f32 + 0.5) + 1. - off / d.u;
            if *first {
                let pt = d.p(START + 16., y);
                draw_poly(
                    pt.x,
                    pt.y,
                    4,
                    4.7 * d.u,
                    0.,
                    rgb(if *current { 0x4b932b } else { 0xbf7326 }),
                );
            }
            d.label(
                row,
                START + 33.,
                y,
                19.,
                SPAN - 50.,
                if *current { LEAF } else { 0x563616 },
                0,
            );
        }
        clip(d.ui, None);
        scrollbar(d.ui, area, off, length, d.u);
    }
    if rewards.is_empty() {
        return;
    }
    heading(d, 12846, 397., "Phần thưởng");
    let width = (SPAN + 12.) / rewards.len() as f32 - 12.;
    for (i, &bonus) in rewards.iter().enumerate() {
        let (id, value, caption, ink) = match bonus {
            Bonus::Power(n) => (2754, n, "Sức mạnh", 0xa23312),
            Bonus::Potential(n) => (12182, n, "Tiềm năng", 0x0d588e),
        };
        let x = START + i as f32 * (width + 12.);
        d.well(box_at(x, 422., width, 72.));
        d.icon(id, x + 40., 458., 50.);
        d.label(caption, x + 80., 443., 17.5, width - 90., BROWN, 0);
        d.label(
            &format!("+{}", format_number_vi(value)),
            x + 80.,
            470.,
            24.,
            width - 90.,
            ink,
            0,
        );
    }
}

fn footer(d: &mut Desk<'_>, place: Option<&str>) -> bool {
    rule(d, START, 510., END);
    let x = if place.is_some() {
        END - 200.
    } else {
        (START + END - 200.) * 0.5
    };
    if let Some(name) = place {
        let px = START + 22.;
        for (radius, y, c) in [(17., 541., 0x842911), (14.8, 541., 0xf34821)] {
            let delta = radius * 0.83;
            draw_triangle(
                d.p(px - delta, y + radius * 0.5),
                d.p(px + delta, y + radius * 0.5),
                d.p(px, y + radius * 1.73),
                rgb(c),
            );
            d.circle(px, y, radius, c);
        }
        d.circle(px, 541., 8., 0x9a2c10);
        d.circle(px, 541., 6.3, 0xffedb3);
        d.label("Điểm đến", START + 54., 536., 17., SPAN - 279., 0x91501a, 0);
        d.label(name, START + 54., 561., 23., SPAN - 279., BROWN, 0);
    }
    let btn = box_at(x, 523., 200., 57.);
    let r = d.r(btn);
    let over = d.ui.capture_pointer(r);
    d.button_face(btn, ORANGE, over);
    d.icon(5428, x + 46., 550., 39.);
    d.button_text(box_at(x + 71., 523., 104., 57.), "Bản đồ", ORANGE, 24.);
    let (focus, pressed) = d.ui.panel_ui.unified.keyboard_rows(1);
    if focus.is_some() {
        draw_keyboard_focus(r);
    }
    d.ui.pointer_tapped(r) || pressed
}

pub(super) fn draw(
    ui: &mut UiController,
    state: &mut GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    card: Rect,
    u: f32,
) {
    let mut d = Desk {
        ui,
        assets,
        net,
        origin: card.point(),
        u,
    };
    d.panel(box_at(0., 0., SIDE, 594.), 0xf3d09a);
    d.panel(box_at(PAGE, 0., 1056. - PAGE, 594.), 0xffe6b9);
    let task = state.task.as_ref();
    let key = task.map(|t| (t.task_id, t.index, u.to_bits()));
    let changed = d.ui.panel_ui.unified.quest_focus != key;
    if changed {
        d.ui.panel_ui.unified.quest_focus = key;
        d.ui.panel_ui.detail = ScrollState::default();
    }
    let idx = task.map_or(0, |t| t.index.max(0) as usize);
    let name = task
        .and_then(|t| t.sub_names.get(idx))
        .map_or("", |s| s.trim());
    let title = task.map_or("", |t| crate::controller::strip_task_id_suffix(&t.name));
    panorama(&mut d, state, name);
    let mut place = None;
    if let Some(t) = task.filter(|_| !name.is_empty() && name != "...") {
        journey(&mut d, t, idx, changed);
        let (mut paragraphs, rewards) = guide(t, idx);
        if paragraphs.is_empty() && rewards.is_empty() && t.sub_names.len() > 1 {
            let left = t.sub_names.len().saturating_sub(idx + 1);
            paragraphs.push(if left > 0 {
                format!("Hoàn thành bước này để mở bước {}.", idx + 2)
            } else {
                "Đây là bước cuối của nhiệm vụ.".into()
            });
        }
        notes(
            &mut d,
            &paragraphs,
            &rewards,
            title,
            name,
            t.count,
            t.sub_counts.get(idx).copied().unwrap_or_default(),
        );
        place = t
            .sub_maps
            .get(idx)
            .filter(|&&m| m >= 0)
            .map(|&m| crate::xmap::map_name_for_id(state, i32::from(m)));
    } else {
        d.icon(1031, SIDE * 0.5, 354., 68.);
        d.label("Hành trình", SIDE * 0.5, 421., 26., SIDE - 46., CHESTNUT, 2);
        let center = (START + END) * 0.5;
        d.icon(5428, center, 201., 112.);
        d.label(
            if title.is_empty() {
                "Chưa có nhiệm vụ"
            } else {
                title
            },
            center,
            306.,
            29.,
            SPAN - 42.,
            CHESTNUT,
            2,
        );
        if let Some(t) = task
            && t.detail.trim() != title
        {
            d.label(t.detail.trim(), center, 350., 19., SPAN - 34., BROWN, 2);
        }
    }
    if footer(&mut d, place.as_deref()) {
        state.active_panel = ActivePanel::Xmap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amounts_from_server_keep_units() {
        assert_eq!(bonus("Thưởng 500 sức mạnh"), Some(Bonus::Power(500)));
        assert_eq!(bonus("Thưởng 8 k tiềm năng"), Some(Bonus::Potential(8000)));
        assert_eq!(bonus("Thưởng 10 Tr sức mạnh"), Some(Bonus::Power(10000000)));
        for s in [
            "Thưởng 1 K sức mạnh khác",
            "Thưởng 2 tỷ sức mạnh",
            "Thưởng -1 tiềm năng",
            "Thưởng 9223372036854775807 Tr sức mạnh",
        ] {
            assert_eq!(bonus(s), None);
        }
    }
    #[test]
    fn no_inferred_rewards_or_duplicate_hint() {
        let task = TaskInfo {
            sub_names: vec!["Đến làng".into()],
            sub_contents: vec!["#Đến làng".into()],
            detail: "Thưởng vật phẩm mới\r\nThưởng 100 sức mạnh\r\nHọc được kỹ năng bay".into(),
            ..Default::default()
        };
        let (notes, rewards) = guide(&task, 0);
        assert_eq!(notes, ["Thưởng vật phẩm mới", "Học được kỹ năng bay"]);
        assert_eq!(rewards, [Bonus::Power(100)]);
        let empty = TaskInfo {
            detail: "Chi tiết nhiệm vụ".into(),
            ..Default::default()
        };
        assert_eq!(guide(&empty, 9), (vec![], vec![]));
    }
    #[test]
    fn long_instructions_survive_wrapping() {
        let task=TaskInfo{detail:"Hãy quay về báo cáo với ông ông Gohan\r\nTiêu diệt\r\nBulon tại Đảo Bulông\r\nThưởng 1 Tr tiềm năng".into(),..Default::default()};
        let (notes, rewards) = guide(&task, 0);
        assert_eq!(
            notes,
            [
                "Hãy quay về báo cáo với ông Gohan",
                "Tiêu diệt Bulon tại Đảo Bulông"
            ]
        );
        assert_eq!(rewards, [Bonus::Potential(1000000)]);
    }
}
