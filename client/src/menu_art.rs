//! Shared artwork for illustrated pages in the unified menu.
use super::*;

pub(super) struct Desk<'a> {
    pub(super) ui: &'a mut UiController,
    pub(super) assets: &'a mut AssetStore,
    pub(super) net: &'a mut NetworkSession,
    pub(super) origin: Vec2,
    pub(super) u: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Paint(
    pub(super) u32,
    pub(super) u32,
    pub(super) u32,
    pub(super) u32,
);
pub(super) const GOLD: Paint = Paint(0x853b0d, 0xffdc69, 0xff9e25, 0xc9580e);
pub(super) const ORANGE: Paint = Paint(0x893208, 0xffb74b, 0xf57c1d, 0xbe4809);
pub(super) const GREEN: Paint = Paint(0x275623, 0x9ce751, 0x49ae32, 0x267122);
pub(super) const BLUE: Paint = Paint(0x174a70, 0x77d9ff, 0x32a5eb, 0x17669c);
pub(super) const RED: Paint = Paint(0x802518, 0xff8562, 0xe04528, 0xb12517);
pub(super) const SAND: Paint = Paint(0x94511d, 0xfff7d6, 0xffda98, 0xd69751);

pub(super) fn shade(r: Rect, rad: f32, a: Color, b: Color) {
    let r0 = rad.min(r.w * 0.5).min(r.h * 0.5);
    let mut vertices = Vec::with_capacity(29);
    let mut indices = Vec::with_capacity(84);
    vertices.push(Vertex::new(
        r.center().x,
        r.center().y,
        0.,
        0.,
        0.,
        lerp_color(a, b, 0.5),
    ));
    let corners = [
        (r.right() - r0, r.y + r0),
        (r.right() - r0, r.bottom() - r0),
        (r.x + r0, r.bottom() - r0),
        (r.x + r0, r.y + r0),
    ];
    for (j, (cx, cy)) in corners.into_iter().enumerate() {
        for i in 0..=6 {
            let angle = (j as f32 - 1. + i as f32 / 6.) * std::f32::consts::FRAC_PI_2;
            let y = cy + angle.sin() * r0;
            let k = vertices.len() as u16;
            vertices.push(Vertex::new(
                cx + angle.cos() * r0,
                y,
                0.,
                0.,
                0.,
                lerp_color(a, b, (y - r.y) / r.h),
            ));
            indices.extend([0, k, k % 28 + 1]);
        }
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

pub(super) fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, w, h)
}
pub(super) const BROWN: u32 = 0x512b10;
pub(super) const INSET: u32 = 0xfff3d8;

impl Desk<'_> {
    pub(super) fn p(&self, x: f32, y: f32) -> Vec2 {
        self.origin + vec2(x, y) * self.u
    }
    pub(super) fn r(&self, a: Rect) -> Rect {
        let p = self.p(a.x, a.y);
        Rect::new(p.x, p.y, a.w * self.u, a.h * self.u)
    }
    pub(super) fn label(
        &self,
        t: &str,
        x: f32,
        y: f32,
        size: f32,
        max_w: f32,
        color: u32,
        align: u8,
    ) {
        let fs = (size * self.u).min(
            size * self.u * max_w * self.u
                / width_with_font(t, size * self.u, font(self.ui, true)).max(0.01),
        );
        text_with_font(
            self.ui,
            t,
            self.p(x, y) - vec2(0., 0.55 * fs),
            fs,
            font(self.ui, true),
            rgb(color),
            align,
        )
    }
    pub(super) fn line(&self, x: f32, y: f32, x2: f32, y2: f32, width: f32, color: u32) {
        let a = self.p(x, y);
        let b = self.p(x2, y2);
        draw_line(a.x, a.y, b.x, b.y, (width * self.u).max(1.), rgb(color));
    }
    pub(super) fn fill(&self, a: Rect, rad: f32, c: u32) {
        rounded(self.r(a), rad * self.u, rgb(c));
    }
    pub(super) fn circle(&self, x: f32, y: f32, r: f32, c: u32) {
        let p = self.p(x, y);
        draw_circle(p.x, p.y, r * self.u, rgb(c));
    }
    pub(super) fn icon(&mut self, id: i16, x: f32, y: f32, sz: f32) {
        let r = self.r(box_at(x - sz * 0.5, y - sz * 0.5, sz, sz));
        const ICONS: &[i16] = &[
            419, 420, 421, 12834, 12846, 5428, 12185, 11493, 930, 17517, 13032, 2754, 2274, 4656,
            7852, 9432, 12845, 2755, 4812, 8935, 2295, 1031, 1088, 2326, 9650, 12953, 9973, 11793,
            1706, 11743, 1021, 12182, 934, 1695, 9406, 10716, 6983, 567, 569, 568, 721, 719, 9402,
            12180, 7477, 434, 3781, 10200, 10204, 1420, 11047, 9399, 9388, 11570, 11569, 11563,
            9404, 10710, 11568, 3896, 17518, 10892, 12231, 11565,
        ];
        if let Some(k) = ICONS.iter().position(|i| *i == id)
            && let Some(img) = self.assets.game_texture("mod/icons")
        {
            draw_texture_ex(
                &img.texture,
                r.x,
                r.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(r.size()),
                    source: Some(box_at(
                        (k % 8) as f32 * 96. + 3.,
                        (k / 8) as f32 * 96. + 3.,
                        90.,
                        90.,
                    )),
                    ..Default::default()
                },
            );
        } else {
            portrait(self.ui, self.assets, self.net, id, r, false);
        }
    }
    pub(super) fn layer(&mut self, name: &str, a: Rect) {
        if let Some(img) = self.assets.game_texture(&format!("mod/{name}")) {
            let r = self.r(a);
            draw_texture_ex(
                &img.texture,
                r.x,
                r.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(r.size()),
                    ..Default::default()
                },
            );
        }
    }
    pub(super) fn panel(&self, a: Rect, tint: u32) {
        self.fill(a, 11., 0x643407);
        self.fill(inset(a, 2.6), 9., 0xd79752);
        self.fill(inset(a, 4.), 8., 0xfff8e4);
        self.fill(inset(a, 6.), 7., tint);
    }
    pub(super) fn well(&self, a: Rect) {
        self.fill(a, 9., 0xd2a167);
        self.fill(inset(a, 1.6), 7.5, 0xfffdf3);
        self.fill(inset(a, 3.), 6.5, INSET);
    }
    pub(super) fn button_face(&self, a: Rect, paint: Paint, over: bool) {
        let Paint(edge, hi, base, low) = paint;
        let k = if over { 0.14 } else { 0. };
        let u = self.u;
        self.fill(a, 9., edge);
        self.fill(inset(a, 2.), 7., low);
        let f = box_at(a.x + 2., a.y + 2., a.w - 4., a.h - 7.);
        shade(
            self.r(f),
            7. * u,
            lerp_color(rgb(hi), WHITE, k),
            lerp_color(rgb(base), WHITE, k),
        );
        let top = box_at(f.x + 2., f.y + 1., f.w - 4., f.h * 0.44);
        shade(
            self.r(top),
            5. * u,
            Color::new(1., 1., 0.96, 0.38),
            Color::new(1., 1., 0.96, 0.02),
        );
        self.line(
            a.x + 10.,
            a.y + 3.,
            a.right() - 10.,
            a.y + 3.,
            1.3,
            0xffefb5,
        );
    }
    pub(super) fn button_text(&self, a: Rect, t: &str, paint: Paint, sz: f32) {
        let y = a.center().y - 1.8;
        let x = a.center().x;
        let dark = paint.0 == SAND.0 || paint.0 == GOLD.0;
        self.label(
            t,
            x,
            y + 1.6,
            sz,
            a.w - 8.,
            if dark { 0xfff3c2 } else { paint.0 },
            2,
        );
        self.label(
            t,
            x,
            y,
            sz,
            a.w - 8.,
            if dark { BROWN } else { 0xfffdf1 },
            2,
        );
    }
}
