//! Character, navigation and section ornaments shared by training and utilities.
use super::menu_art::{BROWN, Desk, ORANGE, Paint, box_at, shade};
use super::*;
pub(super) const SIDE: f32 = 292.;
pub(super) const PAGE: f32 = 304.;
pub(super) const X: f32 = 324.;
pub(super) const END: f32 = 1036.;
pub(super) const W: f32 = END - X;
pub(super) const CHESTNUT: u32 = 0x753405;
pub(super) const LEAF: u32 = 0x257421;
pub(super) const SKY: u32 = 0x105b99;
pub(super) const RUST: u32 = 0xa03b0a;

pub(super) fn rule(d: &Desk<'_>, x: f32, y: f32, end: f32) {
    d.line(x, y + 1.6, end, y + 1.6, 1.5, 0xfff8d9);
    d.line(x, y, end, y, 1.5, 0xd49b57);
}
pub(super) fn heading(d: &mut Desk<'_>, id: i16, caption: &str, y: f32, end: f32) {
    d.icon(id, X + 16., y, 29.);
    d.label(caption, X + 40., y, 24., end - X - 49., CHESTNUT, 0);
    let from = X + 55. + width_with_font(caption, 24. * d.u, font(d.ui, true)) / d.u;
    if from < end - 8. {
        rule(d, from, y + 1., end - 3.);
        d.circle(end - 3., y + 1., 3., 0xbf8040);
    }
}
pub(super) fn meter(d: &Desk<'_>, a: Rect, ratio: f32, paint: Paint) {
    d.fill(a, 9., 0x6d401c);
    d.fill(inset(a, 1.5), 8., 0xd1aa72);
    d.fill(inset(a, 3.3), 7., 0xe9c998);
    let mut b = inset(a, 1.8);
    b.w *= ratio.clamp(0., 1.);
    if b.w > 0.1 {
        shade(d.r(b), 8. * d.u, rgb(paint.1), rgb(paint.2));
        if b.w > 6. {
            shade(
                d.r(box_at(b.x + 2., b.y + 0.6, b.w - 4., b.h * 0.46)),
                4. * d.u,
                Color::new(1., 1., 1., 0.5),
                Color::new(1., 1., 1., 0.03),
            );
        }
    }
}
pub(super) fn arrow(d: &Desk<'_>, x: f32, y: f32, color: u32) {
    d.line(x - 4., y - 6., x + 2., y + 1., 3.5, color);
    d.line(x - 4., y + 6., x + 2., y - 1., 3.5, color);
}

pub(super) fn stage(d: &mut Desk<'_>, state: &GameState, training: bool) {
    d.panel(box_at(0., 0., SIDE, 594.), 0xf3d09a);
    d.panel(box_at(PAGE, 0., 1056. - PAGE, 594.), 0xffe6b9);
    let h = if training { 163. } else { 182. };
    let scene = box_at(10., 10., SIDE - 20., h);
    d.fill(scene, 6., 0x713610);
    clip(d.ui, Some(d.r(inset(scene, 2.))));
    if training {
        d.layer("bg/b24", box_at(10., -23., 273., 180.));
        d.layer("bg/b02", box_at(-36., 27., 352., 109.));
        d.layer("bg/b00", box_at(-36., 77., 352., 132.));
        d.layer("bg/b30", box_at(-298., -227., 890., 429.));
    } else {
        d.layer("bg/b24", box_at(10., -12., 273., 133.));
        d.layer("bg/b22", box_at(10., 101., 273., 83.));
        d.layer("bg/b21", box_at(10., 91., 273., 66.));
        d.layer("bg/b20", box_at(10., 111., 273., 148.));
        d.layer("bg/b11", box_at(-135., -11., 198., 177.));
    }
    let p = &state.player;
    let (l, r, t, b) = character_sprite_logical_bounds(d.assets, p.head, p.body, p.leg)
        .unwrap_or((-12., 12., -40., 0.));
    let scale = d.u
        * ((h - 42.) / (b - t).max(1.))
            .min(109. / (r - l).max(1.))
            .min(3.1);
    let feet = d.p(76., h - 10.);
    draw_ellipse(
        feet.x,
        feet.y,
        36. * d.u,
        5. * d.u,
        0.,
        Color::new(0.17, 0.08, 0.02, 0.4),
    );
    draw_character_sprite_scaled(
        d.assets,
        d.net,
        feet.x - (l + r) * scale * 0.5,
        feet.y - b * scale,
        scale,
        1,
        ((state.simulation_tick / 14) % 2) as usize,
        p.head,
        p.body,
        p.leg,
    );
    let y = 10. + h * 0.5;
    draw_rounded_solid_mesh(
        d.r(box_at(123., y - 38., 148., 76.)),
        9. * d.u,
        Color::from_rgba(27, 34, 40, 199),
    );
    d.label(&p.name, 197., y - 17., 22.5, 136., 0xffee82, 2);
    d.line(136., y + 2., 258., y + 2., 1., 0xbac4a1);
    d.label(
        &format!("SM  {}", format_compact_vi(p.power)),
        197.,
        y + 19.,
        17.,
        135.,
        0xffffff,
        2,
    );
    clip(d.ui, None);
}

pub(super) fn navigation(
    d: &mut Desk<'_>,
    entries: &[(&str, i16)],
    active: usize,
    top: f32,
    stride: f32,
) -> Option<usize> {
    let mut pending = None;
    let kb = &mut d.ui.panel_ui.unified.keyboard;
    let focused = kb.register(SUBTABS, entries.len(), active);
    let activate = kb.activate;
    for (i, &(name, id)) in entries.iter().enumerate() {
        let a = box_at(12., top + i as f32 * stride, SIDE - 24., stride - 6.);
        let r = d.r(a);
        let over = d.ui.capture_pointer(r);
        let selected = active == i;
        let y = a.center().y - 1.;
        if selected {
            d.button_face(a, ORANGE, over);
        } else if over {
            d.fill(a, 8., 0xffe9bd);
        }
        if i + 1 < entries.len() && !selected && active != i + 1 {
            rule(d, 22., a.bottom() + 2., SIDE - 22.);
        }
        match id {
            11493 => launcher(d, 0, id, 47., y, 40.),
            10200 => launcher(d, 3, id, 47., y, 40.),
            _ => d.icon(id, 47., y, 38.),
        }
        if selected {
            d.label(name, 82., y + 1.8, 22., 161., 0x9a3603, 0);
        }
        d.label(
            name,
            82.,
            y,
            22.,
            161.,
            if selected { 0xffffff } else { BROWN },
            0,
        );
        arrow(d, SIDE - 34., y, if selected { 0xffffff } else { 0xb57835 });
        if focused == Some(i) {
            draw_keyboard_focus(r);
        }
        if d.ui.pointer_tapped(r) || (activate && focused == Some(i)) {
            pending = Some(i);
        }
    }
    pending
}

pub(super) fn stat_tile(
    d: &mut Desk<'_>,
    a: Rect,
    icon: i16,
    title: &str,
    value: &str,
    color: u32,
) {
    d.well(a);
    let sz = (a.h - 23.).clamp(27., 48.);
    let mid = a.center().y;
    let left = a.x + sz + 25.;
    d.icon(icon, a.x + sz * 0.5 + 13., mid, sz);
    d.label(
        title,
        left,
        mid - 14.,
        17.,
        a.right() - left - 9.,
        0x88512a,
        0,
    );
    d.label(value, left, mid + 11., 23., a.right() - left - 9., color, 0);
}
pub(super) fn wallet(d: &mut Desk<'_>, state: &GameState, y: f32) {
    let c = &state.player;
    for (i, (icon, title, val, ink)) in [
        (930, "Vàng", c.gold, 0x994400),
        (1420, "Ngọc xanh", c.gems, LEAF),
        (10204, "Hồng ngọc", c.ruby, 0xb52657),
    ]
    .into_iter()
    .enumerate()
    {
        stat_tile(
            d,
            box_at(X + 241. * i as f32, y, 230., 74.),
            icon,
            title,
            &format_number_vi(val),
            ink,
        );
    }
}
pub(super) fn badge(d: &Desk<'_>, a: Rect, label: &str, bg: u32, fg: u32) {
    d.fill(a, a.h * 0.42, bg);
    d.label(label, a.center().x, a.center().y, 16., a.w - 9., fg, 2);
}
pub(super) fn framed_icon(d: &mut Desk<'_>, id: i16, x: f32, y: f32, size: f32, lit: bool) {
    let a = box_at(x - size * 0.5, y - size * 0.5, size, size);
    d.fill(a, 8., if lit { 0x913c06 } else { 0x916a3f });
    shade(
        d.r(inset(a, 1.8)),
        6. * d.u,
        rgb(if lit { 0xffef8f } else { 0xffebbf }),
        rgb(if lit { 0xfa861a } else { 0xc79560 }),
    );
    d.fill(inset(a, 4.), 4., if lit { 0xaa510e } else { 0x846449 });
    d.icon(id, x, y, size - 9.);
}

pub(super) fn launcher(d: &mut Desk<'_>, index: usize, fallback: i16, x: f32, y: f32, size: f32) {
    if let Some(tex) = d.assets.game_texture("mod/launchers") {
        let dst = d.r(box_at(x - size * 0.5, y - size * 0.5, size, size));
        draw_texture_ex(
            &tex.texture,
            dst.x,
            dst.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(dst.size()),
                source: Some(box_at(index as f32 * 192., 0., 192., 192.)),
                ..Default::default()
            },
        );
    } else {
        d.icon(fallback, x, y, size);
    }
}
